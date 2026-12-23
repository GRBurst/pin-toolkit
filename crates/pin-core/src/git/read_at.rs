//! A file of a local repository, read from its git objects at a ref (V
//! §5.3, D641): never the working tree or the index (VD57). No type here
//! names the git library (D642).

#[cfg(all(feature = "local", any(test, feature = "test-support")))]
use std::collections::BTreeSet;
#[cfg(feature = "local")]
use std::path::{Path, PathBuf};

#[cfg(feature = "local")]
use super::{NoGitDirs, git_dirs};

/// The most bytes a blob read may hold: the Files API's cap (VD54).
pub const BLOB_CAP: u64 = 1 << 20;
/// The most bytes a tree object may hold (D645).
pub const TREE_CAP: u64 = 8 << 20;
/// The most components of a file path (D645).
pub const MAX_COMPONENTS: usize = 64;
/// The most symbolic refs followed from `refs/remotes/origin/HEAD` (D644).
pub const SYMREF_DEPTH: usize = 5;
/// The most bytes a tag or commit object may hold (D663).
pub const HEADER_CAP: u64 = 1 << 20;
/// The most tag objects peeled to a commit (D663).
pub const PEEL_DEPTH: usize = 5;

/// A file found at a ref, not read yet (D641).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// The ref it was found at (e.g. `refs/tags/v1`), or the commit SHA.
    pub refname: String,
    /// 40-hex, as `blob`.
    pub commit: String,
    pub blob: String,
    pub size: u64,
}

/// What a repository does not have: the next source is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    NoCheckout,
    NoRef,
    /// Also an entry that is not a regular file (D645).
    NoFile,
}

/// Why a repository cannot be read at all (VD50, D643).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    Reftable,
    Sha256,
    /// `promisor`: the repository is a partial clone.
    LacksObject {
        promisor: bool,
    },
    Open,
}

/// Why no text was read. `NotFound` and `Unusable` go on to the next
/// source; the others end the want, as on the API path (D645).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitReadError {
    NotFound(Miss),
    Unusable(Unusable),
    TooLarge,
    NotUtf8,
}

/// A repository opened for reading its objects (D642).
#[cfg(feature = "local")]
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e2a.T3
pub struct Repo {
    repo: gix::ThreadSafeRepository,
    /// The git dir opened: `.git`, or the one a `.git` file names.
    git_dir: PathBuf,
    /// A partial clone: objects may be missing (D643).
    promisor: bool,
}

/// Opens the checkout at `dir`: exactly the git dir [`git_dirs`] names (no
/// upward search, `dir` itself is never taken for a git dir). Whose it is, is
/// the caller's to check first (D648). Isolated: only the repository's own
/// config is read, no include, environment, user or system file. Replace refs
/// are off, so an id names the object that is read (D664); an object larger
/// than [`TREE_CAP`] is not allocated (D663).
#[cfg(feature = "local")]
pub fn open(dir: &Path) -> Result<Repo, GitReadError> {
    const OPEN: GitReadError = GitReadError::Unusable(Unusable::Open);
    let git_dir = match git_dirs(dir, |_| true) {
        Ok(dirs) => dirs.git_dir,
        Err(NoGitDirs::Missing) => return Err(GitReadError::NotFound(Miss::NoCheckout)),
        Err(NoGitDirs::Refused(_) | NoGitDirs::CommonDirInGitDir) => return Err(OPEN),
    };
    let options = gix::open::Options::isolated()
        .open_path_as_is(true)
        .config_overrides([
            "core.useReplaceRefs=false".to_owned(),
            format!("gitoxide.objects.allocLimit={TREE_CAP}"),
        ]);
    let repo = gix::ThreadSafeRepository::open_opts(&git_dir, options).map_err(|_| OPEN)?;
    let promisor = has_promisor(repo.to_thread_local().config_snapshot().plumbing());
    Ok(Repo {
        repo,
        git_dir,
        promisor,
    })
}

/// `extensions.partialClone` is set, or a remote has `promisor = true`.
#[cfg(feature = "local")]
fn has_promisor(config: &gix::config::File) -> bool {
    let remotes = config.sections_by_name("remote").into_iter().flatten();
    config.string("extensions.partialClone").is_some()
        || remotes
            .filter_map(|remote| remote.value_implicit("promisor"))
            // A key without a value is true.
            .any(|v| v.is_none_or(|v| gix::config::Boolean::try_from(v).is_ok_and(|b| b.0)))
}

#[cfg(all(feature = "local", any(test, feature = "test-support")))]
impl Repo {
    /// The files its configuration was read from (D664).
    pub fn config_files(&self) -> Vec<PathBuf> {
        let repo = self.repo.to_thread_local();
        let sections = repo.config_snapshot();
        let paths = sections.plumbing().sections();
        let paths: BTreeSet<_> = paths.filter_map(|s| s.meta().path.clone()).collect();
        paths.into_iter().collect()
    }
}

#[cfg(all(test, feature = "local"))]
mod tests {
    use super::*;

    const NO_CHECKOUT: Option<GitReadError> = Some(GitReadError::NotFound(Miss::NoCheckout));
    const OPEN: Option<GitReadError> = Some(GitReadError::Unusable(Unusable::Open));

    /// A fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn tmp(tag: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("read-at-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An empty repository at `dir`, made without the user's git config.
    fn init(dir: &Path, kind: gix::create::Kind) {
        let options = gix::open::Options::isolated();
        gix::ThreadSafeRepository::init_opts(dir, kind, Default::default(), options).unwrap();
    }

    /// A checkout in a fresh scratch dir, `config` added to its own.
    fn checkout(tag: &str, config: &str) -> PathBuf {
        use std::io::Write;
        let root = tmp(tag);
        init(&root, gix::create::Kind::WithWorktree);
        let own = root.join(".git/config");
        let mut own = std::fs::File::options().append(true).open(own).unwrap();
        own.write_all(config.as_bytes()).unwrap();
        root
    }

    /// D642: the folder's own `.git` and nothing else; a folder below a
    /// checkout is none, and neither is its git dir.
    #[test]
    fn open_exact_dir_only() {
        let root = checkout("exact", "");
        std::fs::create_dir_all(root.join("sub/deep")).unwrap();
        let repo = open(&root).unwrap();
        assert_eq!(repo.git_dir, root.join(".git"));
        assert_eq!(repo.repo.refs.git_dir(), root.join(".git"));
        for folder in ["sub", "sub/deep", ".git"] {
            assert_eq!(open(&root.join(folder)).err(), NO_CHECKOUT, "{folder}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A folder without a `.git` is no checkout, also when the folder itself
    /// is a (bare) git dir (review L4).
    #[test]
    fn open_no_git_entry() {
        let root = tmp("no-git");
        std::fs::create_dir_all(root.join("empty")).unwrap();
        init(&root.join("bare"), gix::create::Kind::Bare);
        for folder in ["empty", "bare", "absent"] {
            assert_eq!(open(&root.join(folder)).err(), NO_CHECKOUT, "{folder}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A `.git` that is there but cannot be used: refused by `git_dirs`
    /// (D665), or not a repository.
    #[test]
    fn open_error_is_unusable() {
        let root = checkout("error", "");
        std::fs::write(root.join(".git/commondir"), "../../other/.git\n").unwrap();
        std::fs::create_dir_all(root.join("dir/.git")).unwrap();
        std::fs::create_dir_all(root.join("large")).unwrap();
        let large = "x".repeat(crate::git::GIT_FILE_CAP as usize + 1);
        std::fs::write(root.join("large/.git"), large).unwrap();
        for folder in ["", "dir", "large"] {
            assert_eq!(open(&root.join(folder)).err(), OPEN, "{folder:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// D664: only the repository's own config file is read; its includes,
    /// the user's and the system's are not.
    #[test]
    fn open_isolated_config_files_only() {
        let root = tmp("isolated");
        let (always, here) = (root.join("always.inc"), root.join("here.inc"));
        for file in [&always, &here] {
            std::fs::write(file, "[core]\n\tsshCommand = included\n").unwrap();
        }
        let config = format!(
            "[include]\n\tpath = {}\n[includeIf \"gitdir:{}/\"]\n\tpath = {}\n",
            always.display(),
            root.display(),
            here.display()
        );
        let root = root.join("repo");
        init(&root, gix::create::Kind::WithWorktree);
        let own = root.join(".git/config");
        let text = std::fs::read_to_string(&own).unwrap() + &config;
        std::fs::write(&own, text).unwrap();
        assert_eq!(open(&root).unwrap().config_files(), [own]);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    /// D664: no environment variable, no other config or attributes file.
    #[test]
    fn open_permissions_isolated() {
        let root = checkout("permissions", "");
        let repo = open(&root).unwrap().repo.to_thread_local();
        let want = gix::open::Permissions::isolated();
        assert_eq!(repo.open_options().permissions, want);
        let _ = std::fs::remove_dir_all(root);
    }

    /// D663, D664: our settings win over the repository's.
    #[test]
    fn open_overrides_win() {
        let config = "[core]\n\tuseReplaceRefs = true\n[gitoxide \"objects\"]\n\tallocLimit = 0\n";
        let root = checkout("overrides", config);
        let repo = open(&root).unwrap().repo.to_thread_local();
        let config = repo.config_snapshot();
        assert_eq!(config.boolean("core.useReplaceRefs"), Some(false));
        let limit = config.integer("gitoxide.objects.allocLimit");
        assert_eq!(limit, Some(TREE_CAP as i64));
        let _ = std::fs::remove_dir_all(root);
    }

    /// D643: a partial clone is one with a promisor remote.
    #[test]
    fn open_records_promisor() {
        for (tag, config, want) in [
            ("none", "[remote \"origin\"]\n\turl = u\n", false),
            ("off", "[remote \"origin\"]\n\tpromisor = false\n", false),
            (
                "on",
                "[remote \"a\"]\n\turl = u\n[remote \"b\"]\n\tpromisor = true\n",
                true,
            ),
            ("bare-key", "[remote \"origin\"]\n\tpromisor\n", true),
            ("extension", "[extensions]\n\tpartialClone = origin\n", true),
        ] {
            let root = checkout(&format!("promisor-{tag}"), config);
            assert_eq!(open(&root).unwrap().promisor, want, "{tag}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

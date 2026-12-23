//! A file of a local repository, read from its git objects at a ref (V
//! §5.3, D641): never the working tree or the index (VD57). No type here
//! names the git library (D642).

#[cfg(all(feature = "local", any(test, feature = "test-support")))]
use std::collections::BTreeSet;
#[cfg(feature = "local")]
use std::path::{Path, PathBuf};

#[cfg(feature = "local")]
use gix::{
    ObjectId,
    objs::Kind,
    refs::{FullNameRef, Target, file::loose},
};

#[cfg(feature = "local")]
use super::{NoGitDirs, entry, git_dirs, git_file_ok, is_commit_sha, read_capped};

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

#[cfg(feature = "local")]
const OPEN: GitReadError = GitReadError::Unusable(Unusable::Open);
#[cfg(feature = "local")]
const NO_REF: GitReadError = GitReadError::NotFound(Miss::NoRef);

/// A repository opened for reading its objects (D642).
#[cfg(feature = "local")]
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e2a.T3
pub struct Repo {
    repo: gix::ThreadSafeRepository,
    /// The git dir opened: `.git`, or the one a `.git` file names.
    git_dir: PathBuf,
    /// Where its shared refs are: `git_dir`, or a worktree's common dir.
    common: PathBuf,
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
    let dirs = match git_dirs(dir, |_| true) {
        Ok(dirs) => dirs,
        Err(NoGitDirs::Missing) => return Err(GitReadError::NotFound(Miss::NoCheckout)),
        Err(NoGitDirs::Refused(_) | NoGitDirs::CommonDirInGitDir) => return Err(OPEN),
    };
    let options = gix::open::Options::isolated()
        .open_path_as_is(true)
        .config_overrides([
            "core.useReplaceRefs=false".to_owned(),
            format!("gitoxide.objects.allocLimit={TREE_CAP}"),
        ]);
    let repo = gix::ThreadSafeRepository::open_opts(&dirs.git_dir, options).map_err(|_| OPEN)?;
    let promisor = has_promisor(repo.to_thread_local().config_snapshot().plumbing());
    Ok(Repo {
        repo,
        common: dirs.common.unwrap_or_else(|| dirs.git_dir.clone()),
        git_dir: dirs.git_dir,
        promisor,
    })
}

/// Finds the file `path` at `git_ref` in `r` (VD50): nothing of the working
/// tree, and no blob is read.
#[cfg(feature = "local")]
pub fn locate(r: &Repo, git_ref: Option<&str>, path: &str) -> Result<Located, GitReadError> {
    let _ = path; // build-up: V1e2a.T5
    let (refname, commit) = r.commit_at(git_ref)?;
    Ok(Located {
        refname,
        commit: commit.to_string(),
        blob: String::new(),
        size: 0,
    })
}

/// `git_ref` can name a tag or a branch (D644). The rest of git's rules for
/// names (`~`, `:`, `//`, …) are `gix`'s to check, in [`Repo::target`].
#[cfg(feature = "local")]
fn is_ref_name(git_ref: &str) -> bool {
    !git_ref.is_empty()
        && git_ref.len() <= 255
        && git_ref != "HEAD"
        && !git_ref.starts_with(['-', '/'])
        && !git_ref.contains("..")
        && !git_ref.contains(|c: char| c.is_ascii_control())
}

#[cfg(feature = "local")]
impl Repo {
    /// The commit `git_ref` names, and the ref or SHA it was found at, in
    /// VD50's order; without one, the remote's default branch.
    fn commit_at(&self, git_ref: Option<&str>) -> Result<(String, ObjectId), GitReadError> {
        let folders = ["refs/tags", "refs/remotes/origin", "refs/heads"];
        let names = match git_ref {
            None => vec!["refs/remotes/origin/HEAD".to_owned()],
            Some(r) if is_ref_name(r) => folders.map(|f| format!("{f}/{r}")).into(),
            Some(_) => return Err(NO_REF),
        };
        let objects = self.repo.to_thread_local();
        for name in names {
            if let Some(id) = self.ref_id(&name)? {
                return Ok((name, peel(&objects, id)?));
            }
        }
        let sha = git_ref.filter(|r| is_commit_sha(r)).ok_or(NO_REF)?;
        let id = ObjectId::from_hex(sha.as_bytes()).map_err(|_| NO_REF)?;
        if !objects.has_object(id) {
            return Err(NO_REF);
        }
        Ok((sha.to_owned(), peel(&objects, id)?))
    }

    /// The object the ref `name` holds, through at most [`SYMREF_DEPTH`]
    /// symbolic refs; one that leads to no object is no ref, as in git.
    fn ref_id(&self, name: &str) -> Result<Option<ObjectId>, GitReadError> {
        let mut held = self.target(name)?;
        for _ in 0..SYMREF_DEPTH {
            let Some(Target::Symbolic(next)) = &held else {
                break;
            };
            held = self.target(&next.as_bstr().to_string())?;
        }
        Ok(held.and_then(|t| t.try_id().map(ToOwned::to_owned)))
    }

    /// What the ref of exactly this full name holds: its own file, else its
    /// line in `packed-refs`. The file is read here, not by `gix`, which would
    /// block on a FIFO (D663) and look in more places, some of them named by
    /// the repository's config.
    fn target(&self, name: &str) -> Result<Option<Target>, GitReadError> {
        // `HEAD` and the like are the checkout's own state.
        let full = <&FullNameRef>::try_from(name).ok();
        let Some(full) = full.filter(|_| name.starts_with("refs/")) else {
            return Ok(None);
        };
        let file = self.common.join(name);
        // A folder holds refs below this name (`v1/x`) and is none itself.
        if entry(&file).map_err(|_| OPEN)?.is_some_and(|m| !m.is_dir()) {
            git_file_ok(&file).map_err(|_| OPEN)?;
            let text = read_capped(&file).ok().flatten().ok_or(OPEN)?;
            let kind = gix::hash::Kind::Sha1;
            let held = loose::Reference::try_from_path(full.to_owned(), text.as_bytes(), kind);
            return held.map(|r| Some(r.target)).map_err(|_| OPEN);
        }
        let packed = self.repo.refs.cached_packed_buffer().map_err(|_| OPEN)?;
        let Some(packed) = packed else {
            return Ok(None);
        };
        let held = packed.try_find(name).map_err(|_| OPEN)?;
        Ok(held.map(|r| Target::Object(r.target())))
    }
}

/// The commit `id` is, or as a tag names through at most [`PEEL_DEPTH`] tag
/// objects. Each object's size is checked before it is decoded (D663).
#[cfg(feature = "local")]
fn peel(objects: &gix::Repository, mut id: ObjectId) -> Result<ObjectId, GitReadError> {
    for _ in 0..=PEEL_DEPTH {
        let header = objects.find_header(id).map_err(|_| OPEN)?;
        match header.kind() {
            Kind::Commit | Kind::Tag if header.size() > HEADER_CAP => return Err(OPEN),
            Kind::Commit => return Ok(id),
            Kind::Tag => {
                let tag = objects.find_tag(id).map_err(|_| OPEN)?;
                id = tag.target_id().map_err(|_| OPEN)?.detach();
            }
            Kind::Tree | Kind::Blob => return Err(NO_REF),
        }
    }
    Err(NO_REF)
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
            assert_eq!(open(&root.join(folder)).err(), Some(OPEN), "{folder:?}");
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

/// [`locate`] over repositories of the fixture builder (T4).
#[cfg(all(test, feature = "local", feature = "test-support", feature = "yaml"))]
mod locate_tests {
    use super::*;
    use crate::test_support::repo::{Mode, Repo as Fixture};

    /// In every commit made here.
    const FILE: &str = "ci/a.yml";

    /// A repository in a fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn fixture(tag: &str) -> Fixture {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("locate-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Fixture::init(&dir.join("main"))
    }

    fn cleanup(f: Fixture) {
        let _ = std::fs::remove_dir_all(f.root().parent().unwrap());
    }

    /// Commits of their own, each with [`FILE`].
    fn commits<const N: usize>(f: &Fixture) -> [String; N] {
        std::array::from_fn(|n| f.commit(&[(FILE, &format!("n: {n}\n"))]))
    }

    type Found = Result<(String, String), GitReadError>;

    /// The ref and commit [`FILE`] of the checkout `dir` is found at.
    fn at(dir: &Path, git_ref: Option<&str>) -> Found {
        locate(&open(dir)?, git_ref, FILE).map(|l| (l.refname, l.commit))
    }

    fn found(refname: &str, commit: &str) -> Found {
        Ok((refname.to_owned(), commit.to_owned()))
    }

    /// VD50: a tag and branches of one name.
    #[test]
    fn locate_tag_before_branch() {
        let f = fixture("tag-first");
        let [tag, remote, head] = commits(&f);
        f.tag("v1", &tag);
        f.remote_ref("v1", &remote);
        f.branch("v1", &head);
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &tag));
        cleanup(f);
    }

    /// VD50: the branch as last fetched, not the user's own.
    #[test]
    fn locate_remote_before_head() {
        let f = fixture("remote-first");
        let [remote, head, only_head] = commits(&f);
        f.remote_ref("group/x", &remote);
        f.branch("group/x", &head);
        f.branch("mine", &only_head);
        let root = f.root();
        let want = found("refs/remotes/origin/group/x", &remote);
        assert_eq!(at(root, Some("group/x")), want);
        assert_eq!(at(root, Some("mine")), found("refs/heads/mine", &only_head));
        cleanup(f);
    }

    /// VD50: a full SHA is a commit, unless a ref has that name.
    #[test]
    fn locate_sha_last() {
        let f = fixture("sha-last");
        let [named, plain, head] = commits(&f);
        f.branch(&named, &head);
        let root = f.root();
        let want = found(&format!("refs/heads/{named}"), &head);
        assert_eq!(at(root, Some(&named)), want);
        assert_eq!(at(root, Some(&plain)), found(&plain, &plain));
        // Not in this checkout: the next source may have it.
        assert_eq!(at(root, Some(&"0".repeat(40))), Err(NO_REF));
        cleanup(f);
    }

    /// D644: a name or a full SHA, nothing git would compute.
    #[test]
    fn locate_revspec_refused() {
        let f = fixture("revspec");
        let [first, second] = commits(&f);
        f.branch("main", &second);
        f.remote_ref("main", &second);
        f.origin_head("refs/remotes/origin/main");
        let upper = first.to_uppercase();
        for git_ref in [
            "main~1",
            "main^",
            "main^{commit}",
            "main:ci/a.yml",
            "main@{0}",
            "HEAD",
            "@",
            "origin/main",
            "refs/heads/main",
            &first[..8],
            &upper,
            "",
        ] {
            assert_eq!(at(f.root(), Some(git_ref)), Err(NO_REF), "{git_ref:?}");
        }
        assert!(at(f.root(), Some("main")).is_ok());
        cleanup(f);
    }

    /// D644: ref text comes from any repository; it names nothing outside
    /// `refs/`, and nothing git would take for an option.
    #[test]
    fn locate_ref_traversal_refused() {
        let f = fixture("traversal");
        let [c] = commits(&f);
        f.ref_file("outside", &format!("{c}\n"));
        f.tag("-x", &c);
        f.tag("a/b", &c);
        let long = |n: usize| format!("{}/{}", "a".repeat(100), "b".repeat(n - 101));
        for n in [255, 256] {
            f.tag(&long(n), &c);
        }
        #[cfg(unix)]
        f.tag("a\nb", &c);
        let absolute = f.git_dir().join("outside");
        for git_ref in [
            "../../outside",
            "../../config",
            "a/../a/b",
            "a/./b",
            "/a/b",
            "a//b",
            "a/b/",
            absolute.to_str().unwrap(),
            "-x",
            "a\nb",
            "a\0b",
            "\u{7f}",
            ".",
            "..",
            &long(256),
            &"x".repeat(5000),
        ] {
            assert_eq!(at(f.root(), Some(git_ref)), Err(NO_REF), "{git_ref:?}");
        }
        assert!(at(f.root(), Some("a/b")).is_ok());
        assert!(at(f.root(), Some(&long(255))).is_ok());
        cleanup(f);
    }

    /// Property (VD50): whichever of the four are there, the first in order
    /// wins, and `refname` names it.
    #[test]
    fn locate_ref_order() {
        let f = fixture("order");
        // Each subset has a name of its own: the SHA of a commit, which is
        // there when the subset has the SHA.
        let cases: Vec<_> = (0..16_u8)
            .map(|set| {
                let [name, tag, remote, head] = commits(&f);
                let mut want = Vec::new();
                if set & 1 != 0 {
                    f.tag(&name, &tag);
                    want.push(found(&format!("refs/tags/{name}"), &tag));
                }
                if set & 2 != 0 {
                    f.remote_ref(&name, &remote);
                    want.push(found(&format!("refs/remotes/origin/{name}"), &remote));
                }
                if set & 4 != 0 {
                    f.branch(&name, &head);
                    want.push(found(&format!("refs/heads/{name}"), &head));
                }
                if set & 8 != 0 {
                    want.push(found(&name, &name));
                } else {
                    f.remove_object(&name);
                }
                (set, name, want.into_iter().next().unwrap_or(Err(NO_REF)))
            })
            .collect();
        for (set, name, want) in cases {
            assert_eq!(at(f.root(), Some(&name)), want, "{set:04b}");
        }
        cleanup(f);
    }

    /// A folder of refs is no ref: tags `v1/x` beside a branch `v1`.
    #[test]
    fn locate_ref_folder_is_no_ref() {
        let f = fixture("folder");
        let [tag, head] = commits(&f);
        f.tag("v1/x", &tag);
        f.branch("v1", &head);
        assert_eq!(at(f.root(), Some("v1")), found("refs/heads/v1", &head));
        assert_eq!(at(f.root(), Some("v1/x/y")), Err(NO_REF));
        cleanup(f);
    }

    /// Only the exact name is looked up, whatever the repository's config
    /// says: `gix` would try more places, and move all refs to a namespace.
    #[test]
    fn locate_exact_name_only() {
        let f = fixture("exact");
        let [c, other] = commits(&f);
        f.tag("v1", &c);
        f.config("gitoxide.core.refsNamespace", "ns");
        for name in [
            "refs/namespaces/ns/refs/tags/v1",
            "tags/refs/tags/v2",
            "refs/tags/refs/tags/v2",
            "remotes/refs/tags/v2/HEAD",
        ] {
            f.ref_file(name, &format!("{other}\n"));
        }
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &c));
        assert_eq!(at(f.root(), Some("v2")), Err(NO_REF));
        cleanup(f);
    }

    /// A ref that is there but cannot be read never falls through to a later
    /// one (D663).
    #[test]
    fn locate_broken_ref_is_unusable() {
        let f = fixture("broken");
        let [c] = commits(&f);
        for (name, content) in [
            ("empty", String::new()),
            ("text", "no id\n".to_owned()),
            ("short", c[..39].to_owned()),
            ("large", " ".repeat(crate::git::GIT_FILE_CAP as usize + 1)),
        ] {
            f.branch(name, &c);
            f.ref_file(&format!("refs/tags/{name}"), &content);
            assert_eq!(at(f.root(), Some(name)), Err(OPEN), "{name}");
        }
        cleanup(f);
    }

    /// D644: no ref is the remote's default branch, as last fetched; not the
    /// branch checked out here.
    #[test]
    fn locate_origin_head() {
        let f = fixture("origin-head");
        let [remote, local] = commits(&f);
        let name = "refs/remotes/origin/HEAD";
        f.branch("main", &local);
        assert_eq!(at(f.root(), None), Err(NO_REF));
        f.origin_head("refs/remotes/origin/main");
        assert_eq!(at(f.root(), None), Err(NO_REF), "its branch is gone");
        f.remote_ref("main", &remote);
        assert_eq!(at(f.root(), None), found(name, &remote));
        f.ref_file(name, &format!("{local}\n"));
        assert_eq!(at(f.root(), None), found(name, &local), "not symbolic");
        cleanup(f);
    }

    /// D644: at most [`SYMREF_DEPTH`] symbolic refs, so a loop ends; none
    /// leads out of `refs/`.
    #[test]
    fn locate_symref_loop_no_ref() {
        let f = fixture("symref-loop");
        let [c] = commits(&f);
        let origin = |name: &str| format!("refs/remotes/origin/{name}");
        f.origin_head(&origin("HEAD"));
        assert_eq!(at(f.root(), None), Err(NO_REF), "itself");
        f.origin_head(&origin("a"));
        f.symref(&origin("a"), &origin("HEAD"));
        assert_eq!(at(f.root(), None), Err(NO_REF), "a pair");
        // HEAD -> 4 -> … -> 1 -> 0: five symbolic refs, then six.
        f.remote_ref("0", &c);
        for n in 1..=SYMREF_DEPTH {
            f.symref(&origin(&n.to_string()), &origin(&(n - 1).to_string()));
        }
        f.origin_head(&origin(&(SYMREF_DEPTH - 1).to_string()));
        assert_eq!(at(f.root(), None), found(&origin("HEAD"), &c));
        f.origin_head(&origin(&SYMREF_DEPTH.to_string()));
        assert_eq!(at(f.root(), None), Err(NO_REF), "one too many");
        f.branch("main", &c);
        f.origin_head("HEAD");
        assert_eq!(at(f.root(), None), Err(NO_REF), "the checkout's HEAD");
        cleanup(f);
    }

    /// D644: an annotated tag, and a tag of a tag, is the commit below it.
    #[test]
    fn locate_annotated_tag_peeled() {
        let f = fixture("annotated");
        let [c, head] = commits(&f);
        let tag = f.annotated_tag("v1", &c);
        f.annotated_tag("v1-signed", &tag);
        f.branch("v1", &head);
        for name in ["v1", "v1-signed"] {
            let want = found(&format!("refs/tags/{name}"), &c);
            assert_eq!(at(f.root(), Some(name)), want);
        }
        assert_eq!(at(f.root(), Some(&tag)), found(&tag, &c), "by its SHA");
        cleanup(f);
    }

    /// D644: a tag of a file or a folder names no commit; the branch of that
    /// name is not taken for it.
    #[test]
    fn locate_tag_of_blob_no_ref() {
        let f = fixture("tag-of-blob");
        let [c] = commits(&f);
        let blob = f.blob("b");
        let tree = f.tree(&[]);
        for (name, id) in [("blob", &blob), ("tree", &tree)] {
            let noted = format!("{name}-noted");
            f.tag(name, id);
            f.annotated_tag(&noted, id);
            for name in [name, &noted] {
                f.branch(name, &c);
                assert_eq!(at(f.root(), Some(name)), Err(NO_REF), "{name}");
            }
            assert_eq!(at(f.root(), Some(id)), Err(NO_REF), "{name} by its SHA");
        }
        cleanup(f);
    }

    /// D663: at most [`PEEL_DEPTH`] tag objects.
    #[test]
    fn locate_tag_chain_depth() {
        let f = fixture("tag-chain");
        let [c] = commits(&f);
        let mut id = c.clone();
        for n in 1..=PEEL_DEPTH + 1 {
            id = f.annotated_tag(&n.to_string(), &id);
        }
        let last = PEEL_DEPTH.to_string();
        let want = found(&format!("refs/tags/{last}"), &c);
        assert_eq!(at(f.root(), Some(&last)), want);
        let deeper = (PEEL_DEPTH + 1).to_string();
        assert_eq!(at(f.root(), Some(&deeper)), Err(NO_REF));
        cleanup(f);
    }

    /// Refs of a clone or after `git gc` are in `packed-refs`: the same order,
    /// and a ref's own file is newer than its packed line.
    #[test]
    fn locate_packed_refs() {
        let f = fixture("packed");
        let [tag, remote, head, moved] = commits(&f);
        f.tag("v1", &tag);
        f.annotated_tag("v2", &tag);
        f.remote_ref("main", &remote);
        f.remote_ref("next", &remote);
        f.origin_head("refs/remotes/origin/main");
        f.pack_refs();
        f.branch("v1", &head);
        f.remote_ref("next", &moved);
        for (git_ref, name, commit) in [
            (Some("v1"), "refs/tags/v1", &tag),
            (Some("v2"), "refs/tags/v2", &tag),
            (Some("main"), "refs/remotes/origin/main", &remote),
            (Some("next"), "refs/remotes/origin/next", &moved),
            (None, "refs/remotes/origin/HEAD", &remote),
        ] {
            assert_eq!(at(f.root(), git_ref), found(name, commit), "{git_ref:?}");
        }
        assert_eq!(at(f.root(), Some("v3")), Err(NO_REF));
        cleanup(f);
    }

    /// A linked worktree has its main checkout's refs, loose and packed; a
    /// ref in its own git dir is not one git would read.
    #[test]
    fn locate_worktree_commondir() {
        let f = fixture("worktree");
        let [packed, loose, own] = commits(&f);
        f.remote_ref("main", &packed);
        f.origin_head("refs/remotes/origin/main");
        f.pack_refs();
        f.tag("v1", &loose);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        f.ref_file("worktrees/wt/refs/tags/v1", &format!("{own}\n"));
        f.ref_file("worktrees/wt/refs/tags/v2", &format!("{own}\n"));
        assert_eq!(at(&wt, Some("v1")), found("refs/tags/v1", &loose));
        assert_eq!(at(&wt, Some("v2")), Err(NO_REF));
        assert_eq!(at(&wt, None), found("refs/remotes/origin/HEAD", &packed));
        cleanup(f);
    }

    /// D663: a commit or tag object over [`HEADER_CAP`] is refused by its
    /// header. Both are well formed: only the cap refuses them.
    #[test]
    fn hostile_huge_commit_header() {
        let f = fixture("huge-commit");
        let [c] = commits(&f);
        let who = "a <a@example.com> 1700000000 +0000";
        let tree = f.tree(&[(FILE, Mode::File, &f.blob("n: 0\n"))]);
        let object = |kind: &str, head: String, size: usize| {
            let text = head.clone() + &"x".repeat(size - head.len());
            f.raw_object(kind, text.as_bytes())
        };
        let commit = |size| {
            let head = format!("tree {tree}\nauthor {who}\ncommitter {who}\n\n");
            object("commit", head, size)
        };
        let tag = |size| {
            let head = format!("object {c}\ntype commit\ntag t\ntagger {who}\n\n");
            object("tag", head, size)
        };
        let cap = HEADER_CAP as usize;
        let full = commit(cap);
        f.tag("commit-full", &full);
        f.tag("commit-over", &commit(cap + 1));
        f.tag("commit-huge", &commit(2 << 20));
        f.tag("tag-full", &tag(cap));
        f.tag("tag-over", &tag(cap + 1));
        for (name, want) in [
            ("commit-full", found("refs/tags/commit-full", &full)),
            ("commit-over", Err(OPEN)),
            ("commit-huge", Err(OPEN)),
            ("tag-full", found("refs/tags/tag-full", &c)),
            ("tag-over", Err(OPEN)),
        ] {
            assert_eq!(at(f.root(), Some(name)), want, "{name}");
        }
        cleanup(f);
    }

    /// [`at`] on a thread of its own, so that a read that blocks fails the
    /// test after 10 s and does not hang it.
    #[cfg(unix)]
    fn at_in_time(dir: &Path, git_ref: &'static str) -> Found {
        let (dir, (tx, rx)) = (dir.to_owned(), std::sync::mpsc::channel());
        std::thread::spawn(move || tx.send(at(&dir, Some(git_ref))));
        let time = std::time::Duration::from_secs(10);
        rx.recv_timeout(time).expect("locate hangs")
    }

    /// D663: a FIFO as a ref is refused, not opened; so is a link, also one to
    /// a good ref.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_ref_no_hang() {
        let f = fixture("fifo-ref");
        let [c] = commits(&f);
        for name in ["v1", "v2", "v3"] {
            f.branch(name, &c);
        }
        // Not a place where the tag `v3` could be.
        f.ref_file("tags/refs/tags/x", "");
        for (fifo, name, want) in [
            ("refs/tags/v1", "v1", Err(OPEN)),
            ("tags/refs/tags/v3", "v3", found("refs/heads/v3", &c)),
        ] {
            let path = f.git_dir().join(fifo);
            let made = std::process::Command::new("mkfifo").arg(path).status();
            if !made.is_ok_and(|s| s.success()) {
                eprintln!("skipped: no mkfifo");
                break;
            }
            assert_eq!(at_in_time(f.root(), name), want, "{fifo}");
        }
        let link = f.git_dir().join("refs/tags/v2");
        std::os::unix::fs::symlink("../heads/v2", link).unwrap();
        assert_eq!(at_in_time(f.root(), "v2"), Err(OPEN));
        cleanup(f);
    }
}

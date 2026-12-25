use std::path::{Path, PathBuf};

use crate::registry_host::HostName;

pub mod read_at;

/// 40-hex lowercase commit SHA (M3 constraint 7): already pinned, accepted
/// as-is without an API call. Shared by the GitLab client and the plugin
/// policy (and, later, github-actions).
pub fn is_commit_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The tail of a ref-not-found error (`{project}:{ref} not found (no tag or
/// branch)`, the GitLab client); the plugin recognises it to explain a
/// comment-derived version (M4b-3, D85).
pub const REF_NOT_FOUND: &str = "not found (no tag or branch)";

/// One tag of a GitLab project's tag list (M4b-2, `GitLabClient::tags`):
/// its name, the commit SHA it points at (`commit.id`) and its creation
/// time (`created_at`, unix seconds; `None` for a lightweight tag or an
/// unparseable date) and its commit's date (`commit.committed_date`, the
/// `pin.release-age-undated = commit-date` fallback, M4b-3 D84; `None` when
/// null, missing or unparseable). Here, not in the crate-private `gitlab`
/// module (D38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub commit: String,
    pub created_unix: Option<i64>,
    pub committed_unix: Option<i64>,
}

/// A parsed origin remote (V VD24): host (lowercased, `:443` dropped),
/// port and project path as written. Userinfo and query are never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

/// The host, port and path of a remote URL: `http(s)://[userinfo@]host[:port]/path`,
/// `ssh://[user@]host[:port]/path` (port dropped) or scp-like
/// `[user@]host:path` (split at the first `:`, as git does; `None` when the
/// path holds an `@`). The URL is cut
/// at the first `?` or `#`; the userinfo ends at the last `@` before the
/// host. `None` for local paths, other schemes and an empty host or path.
pub fn parse_remote_url(url: &str) -> Option<Remote> {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let (authority, path, keep_port) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let keep_port = match scheme {
                "http" | "https" => true,
                "ssh" => false,
                _ => return None,
            };
            let (authority, path) = rest.split_once('/')?;
            (authority, path, keep_port)
        }
        // scp form like git: `[user@]host` before the first `:` (none when a
        // `/` comes first: a local path), the path after it (Lane A review L2).
        // A path with `@` is refused: git reads `user:pass@host:path` as host
        // `user`, so the path could carry a password.
        None => {
            let (authority, path) = url.split_once(':')?;
            if authority.contains('/') || path.contains('@') {
                return None;
            }
            (authority, path, false)
        }
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let name = HostName::parse(host)?;
    let path = path.strip_prefix('/').unwrap_or(path);
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!path.is_empty()).then(|| Remote {
        host: name.host().to_string(),
        port: name.port().filter(|_| keep_port),
        path: path.to_string(),
    })
}

/// Why the origin of a repository was not read (T38 M2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The caller's `trusted` refused a git directory it comes through.
    Untrusted,
    /// A git file of it (`.git`, `commondir`, `config`) is not a regular
    /// file (a FIFO, a device; T38 L2).
    NotRegular,
    /// A git file of it is larger than [`GIT_FILE_CAP`] (T38 L2).
    TooLarge,
}

impl Refused {
    /// Why, for a warning (no path, no value; T40 M1).
    pub fn reason(self) -> &'static str {
        match self {
            Self::Untrusted => "its git directory is not owned by you or root",
            Self::NotRegular => "a git file (.git, commondir or config) is not a regular file",
            Self::TooLarge => "a git file (.git, commondir or config) is larger than 1 MiB",
        }
    }
}

/// The most bytes a git file read for the origin may hold (T38 L2).
pub const GIT_FILE_CAP: u64 = 1 << 20;

/// The `origin` remote of the repository at `root` (V VD24), read from the
/// git config files only (no `git` call): `.git/config`, or for a worktree
/// the common dir behind the `.git` file's `gitdir:` (absolute or relative
/// to `root`) and its `commondir`. No `include`/`insteadOf` handling.
/// Every git directory it comes through (the `.git` entry; behind a `.git`
/// file also the gitdir and the common dir) must be accepted by `trusted`,
/// checked before any file of it is read: else [`Refused::Untrusted`]
/// (T38 M2, T40 L1, D182, like git's `safe.directory`). Each git file is
/// read capped (`read_capped`, T38 L2). No config file: `Ok(None)`, nothing
/// refused.
pub fn origin(root: &Path, trusted: impl Fn(&Path) -> bool) -> Result<Option<Remote>, Refused> {
    let Some(config) = config_path(root, &trusted)? else {
        return Ok(None);
    };
    if !config.exists() {
        return Ok(None);
    }
    let text = read_capped(&config)?;
    Ok(text.and_then(|t| parse_remote_url(&origin_url(&t)?)))
}

/// `Ok` when `trusted` accepts the git directory `dir`.
fn accept(trusted: &impl Fn(&Path) -> bool, dir: &Path) -> Result<(), Refused> {
    trusted(dir).then_some(()).ok_or(Refused::Untrusted)
}

/// The config file of the git directories `root` comes through: `.git`; or
/// the `.git` file's [`linked_git_dirs`]: the common dir, else the gitdir.
/// A directory is [`accept`]ed before its files are read (a `.git`
/// directory without a config file is not asked about).
fn config_path(root: &Path, trusted: &impl Fn(&Path) -> bool) -> Result<Option<PathBuf>, Refused> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        let config = dot_git.join("config");
        if !config.exists() {
            return Ok(None);
        }
        accept(trusted, &dot_git)?;
        return Ok(Some(config));
    }
    Ok(linked_git_dirs(root, trusted)?.map(|l| l.common.unwrap_or(l.gitdir).join("config")))
}

/// The git directories behind a `.git` *file* (a linked worktree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    /// The directory the `.git` file's `gitdir:` names.
    pub gitdir: PathBuf,
    /// The gitdir's `commondir` resolved against the gitdir; `None` without
    /// one (e.g. a submodule).
    pub common: Option<PathBuf>,
}

/// The git directories of `root`'s `.git` file: the `gitdir:` it names
/// (absolute or relative to `root`) and that dir's `commondir`. `Ok(None)`
/// when `.git` is a directory, missing, or names no existing gitdir. Every
/// directory it comes through (the `.git` entry, the gitdir, the common
/// dir) must be accepted by `trusted` before its files are read, else
/// [`Refused::Untrusted`] (D182); each git file is read capped.
pub fn linked_git_dirs(
    root: &Path,
    trusted: impl Fn(&Path) -> bool,
) -> Result<Option<Linked>, Refused> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() || !dot_git.exists() {
        return Ok(None);
    }
    accept(&trusted, &dot_git)?;
    let Some(text) = read_capped(&dot_git)? else {
        return Ok(None);
    };
    let first = text.lines().next().and_then(|l| l.strip_prefix("gitdir:"));
    let Some(gitdir) = first.map(|g| root.join(g.trim())) else {
        return Ok(None);
    };
    if !gitdir.is_dir() {
        return Ok(None);
    }
    accept(&trusted, &gitdir)?;
    let Some(common) = read_capped(&gitdir.join("commondir"))? else {
        return Ok(Some(Linked {
            gitdir,
            common: None,
        }));
    };
    // As git, and `gix`: a leading blank is part of the path (D667).
    let common = gitdir.join(common.trim_end());
    accept(&trusted, &common)?;
    Ok(Some(Linked {
        gitdir,
        common: Some(common),
    }))
}

/// The git directories of a checkout (D665).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitDirs {
    pub git_dir: PathBuf,
    /// The common dir of a linked worktree.
    pub common: Option<PathBuf>,
}

/// Why a folder gives no [`GitDirs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoGitDirs {
    /// No checkout: no `.git`, or a `.git` file naming no existing gitdir.
    Missing,
    Refused(Refused),
    /// A `.git` directory with a `commondir`: git follows it, we do not.
    CommonDirInGitDir,
}

/// The git directories of the checkout at `root` (no upward search): its
/// `.git` directory, or those behind its `.git` file ([`linked_git_dirs`]).
/// Each is accepted by `trusted` before anything in it is looked at (D182).
pub fn git_dirs(root: &Path, trusted: impl Fn(&Path) -> bool) -> Result<GitDirs, NoGitDirs> {
    let git_dir = root.join(".git");
    if !git_dir.is_dir() {
        let linked = linked_git_dirs(root, trusted).map_err(NoGitDirs::Refused)?;
        return linked.ok_or(NoGitDirs::Missing).map(|l| GitDirs {
            git_dir: l.gitdir,
            common: l.common,
        });
    }
    accept(&trusted, &git_dir).map_err(NoGitDirs::Refused)?;
    match entry(&git_dir.join("commondir")) {
        Ok(None) => Ok(GitDirs {
            git_dir,
            common: None,
        }),
        _ => Err(NoGitDirs::CommonDirInGitDir),
    }
}

/// The metadata of the entry `path` itself (a link is not followed);
/// `Ok(None)`: there is none.
fn entry(path: &Path) -> std::io::Result<Option<std::fs::Metadata>> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `Ok` when a plain blocking read of the git file `path` is safe (D663):
/// there is none, or it is a regular file (not a link) of at most `cap`
/// bytes. An entry that cannot be looked at is refused.
#[cfg(any(test, feature = "local"))]
pub(crate) fn git_file_ok(path: &Path, cap: u64) -> Result<(), Refused> {
    match entry(path) {
        Ok(None) => Ok(()),
        Ok(Some(m)) => regular(&m, cap),
        Err(_) => Err(Refused::NotRegular),
    }
}

/// `Ok` for a regular file of at most `cap` bytes.
fn regular(m: &std::fs::Metadata, cap: u64) -> Result<(), Refused> {
    if !m.is_file() {
        Err(Refused::NotRegular)
    } else if m.len() > cap {
        Err(Refused::TooLarge)
    } else {
        Ok(())
    }
}

/// The text of the git file `path` through one open handle whose own
/// metadata (`fstat`) shows a regular file of at most [`GIT_FILE_CAP`]
/// bytes, read through a cap (T38 L2). A path that is not a regular file
/// (a FIFO, a device, also behind a symlink) is refused before the open,
/// and the open does not block ([`open_git_file`]). Missing, unreadable or not UTF-8:
/// `Ok(None)`, as before.
fn read_capped(path: &Path) -> Result<Option<String>, Refused> {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(None);
    };
    regular(&meta, GIT_FILE_CAP)?;
    let Some(file) = open_git_file(path) else {
        return Ok(None);
    };
    let Ok(meta) = file.metadata() else {
        return Ok(None);
    };
    regular(&meta, GIT_FILE_CAP)?;
    let mut bytes = Vec::new();
    if file.take(GIT_FILE_CAP + 1).read_to_end(&mut bytes).is_err() {
        return Ok(None);
    }
    if bytes.len() as u64 > GIT_FILE_CAP {
        return Err(Refused::TooLarge);
    }
    Ok(String::from_utf8(bytes).ok())
}

/// One read-only handle on the git file `path`, opened non-blocking: a FIFO
/// swapped in after the type check does not block (T22 L2). Links are
/// followed, as git does in `$GIT_DIR`; a tty never becomes the controlling
/// terminal (T26 N1). `None`: missing or unreadable.
#[cfg(unix)]
fn open_git_file(path: &Path) -> Option<std::fs::File> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let fd = rustix::fs::open(path, flags, Mode::empty()).ok()?;
    Some(std::fs::File::from(fd))
}

/// [`open_git_file`] off Unix (no FIFOs in the tree).
#[cfg(not(unix))]
fn open_git_file(path: &Path) -> Option<std::fs::File> {
    std::fs::File::open(path).ok()
}

/// The first `url` of the `[remote "origin"]` section (key case-insensitive,
/// value trimmed and unquoted).
fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            in_origin = is_origin_header(header);
        } else if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            return Some(value.to_string());
        }
    }
    None
}

/// `remote "origin"]` (section name case-insensitive, subsection exact).
fn is_origin_header(header: &str) -> bool {
    header
        .trim_end()
        .strip_suffix(']')
        .and_then(|h| h.split_once(char::is_whitespace))
        .is_some_and(|(section, sub)| {
            section.eq_ignore_ascii_case("remote") && sub.trim() == "\"origin\""
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_commit_sha_table() {
        let sha = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
        assert!(is_commit_sha(sha));
        assert!(!is_commit_sha(&sha.to_uppercase()));
        assert!(!is_commit_sha(&sha[..39]));
        assert!(!is_commit_sha(&format!("{sha}0")));
        assert!(!is_commit_sha(&format!("g{}", &sha[1..])));
        assert!(!is_commit_sha(""));
    }

    fn remote(host: &str, port: Option<u16>, path: &str) -> Option<Remote> {
        Some(Remote {
            host: host.into(),
            port,
            path: path.into(),
        })
    }

    /// §G.5.
    #[test]
    fn remote_url_forms() {
        for (url, want) in [
            (
                "https://gitlab.example.com/Group/App.git",
                remote("gitlab.example.com", None, "Group/App"),
            ),
            (
                "https://u:tok@GitLab.example.com:8443/g/a",
                remote("gitlab.example.com", Some(8443), "g/a"),
            ),
            (
                "https://gitlab.example.com:443/g/a",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "https://gitlab.example.com/g/a.git?private_token=tok#x",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "https://a@b@gitlab.example.com/g/a",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "ssh://git@gitlab.example.com:2222/g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "git@gitlab.example.com:g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "http://gitlab.example.com/g/sub/a/",
                remote("gitlab.example.com", None, "g/sub/a"),
            ),
            ("", None),
            ("/srv/g/a", None),
            ("file:///srv/g/a", None),
            ("https://gitlab.example.com/", None),
            ("https://u@/g/a", None),
            ("git://gitlab.example.com/g/a", None),
            ("/srv/u@gitlab.example.com:g/a", None),
            // scp form like git (Lane A review L2): split at the first `:`,
            // the user ends at the last `@` before it.
            (
                "a@b@gitlab.example.com:g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            // An `@` in an scp path is refused (orchestrator decision): git
            // reads `user:pass@host:path` as host `user`, path `pass@…`, so
            // such a path could carry a password.
            ("git@gitlab.example.com:g/a@x.example:b", None),
            ("gitlab.example.com:g/a@1.0", None),
            ("u:p@gitlab.example.com:g/a.git", None),
        ] {
            assert_eq!(parse_remote_url(url), want, "{url:?}");
        }
        // Property: no password (or other userinfo/query) text ends up in
        // any field, whether the URL parses or not.
        for url in [
            "seekrituser:seekrittok@gitlab.example.com:g/a.git",
            "git@gitlab.example.com:seekrituser:seekrittok@g/a.git",
            "seekrituser:seekrittok@seekrituser@gitlab.example.com:g/a",
            "ssh://seekrituser:seekrittok@gitlab.example.com/g/a",
            "http://seekrituser:seekrittok@gitlab.example.com/g/a",
        ] {
            let shown = format!("{:?}", parse_remote_url(url));
            assert!(
                !shown.contains("seekrituser") && !shown.contains("seekrittok"),
                "{url} -> {shown}"
            );
        }
        // Property: userinfo and query values never reach the parsed remote.
        for url in [
            "https://seekrituser:seekrittok@gitlab.example.com/g/a.git",
            "https://seekrituser:seekrittok@gitlab.example.com:8443/g/a",
            "https://x@seekrituser:seekrittok@gitlab.example.com/g/a",
            "ssh://seekrituser:seekrittok@gitlab.example.com:2222/g/a.git",
            "seekrituser@gitlab.example.com:g/a.git",
            "seekrituser@seekrituser@gitlab.example.com:g/a.git",
            "https://gitlab.example.com/g/a.git?private_token=seekrittok",
            "https://gitlab.example.com/g/a?private_token=seekrittok#seekrituser",
            "https://seekrituser:seekrittok@gitlab.example.com/g/a?private_token=seekrittok",
        ] {
            let r = parse_remote_url(url).unwrap_or_else(|| panic!("{url} parses"));
            let shown = format!("{r:?}");
            assert!(
                !shown.contains("seekrituser") && !shown.contains("seekrittok"),
                "{url} -> {shown}"
            );
        }
    }

    /// A fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn tmp(tag: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("git-origin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    const ORIGIN: &str = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://gitlab.example.com/Group/App.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";

    /// [`super::origin`] with every directory trusted.
    fn origin(root: &Path) -> Option<Remote> {
        super::origin(root, |_| true).ok().flatten()
    }

    #[test]
    fn origin_reads_git_config() {
        let want = remote("gitlab.example.com", None, "Group/App");

        let plain = tmp("plain");
        write(&plain.join(".git/config"), ORIGIN);
        assert_eq!(origin(&plain), want);

        let upstream = tmp("upstream");
        write(
            &upstream.join(".git/config"),
            "[remote \"upstream\"]\n\turl = https://gitlab.example.com/g/a.git\n",
        );
        assert_eq!(origin(&upstream), None);

        let quoted = tmp("quoted");
        write(
            &quoted.join(".git/config"),
            "[Remote \"origin\"]\n\tURL = \"https://gitlab.example.com/Group/App.git\"\n",
        );
        assert_eq!(origin(&quoted), want);

        let relative = tmp("worktree-relative");
        write(&relative.join("main/.git/config"), ORIGIN);
        write(
            &relative.join("main/.git/worktrees/wt/commondir"),
            "../..\n",
        );
        write(
            &relative.join("wt/.git"),
            "gitdir: ../main/.git/worktrees/wt\n",
        );
        assert_eq!(origin(&relative.join("wt")), want);

        let absolute = tmp("worktree-absolute");
        write(&absolute.join("main/.git/config"), ORIGIN);
        write(
            &absolute.join("main/.git/worktrees/wt/commondir"),
            "../..\n",
        );
        let gitdir = absolute.join("main/.git/worktrees/wt");
        write(
            &absolute.join("wt/.git"),
            &format!("gitdir: {}\n", gitdir.display()),
        );
        assert_eq!(origin(&absolute.join("wt")), want);

        // A submodule: `gitdir:` without `commondir` is the config dir.
        let submodule = tmp("submodule");
        write(&submodule.join(".git/modules/sub/config"), ORIGIN);
        write(&submodule.join("sub/.git"), "gitdir: ../.git/modules/sub\n");
        assert_eq!(origin(&submodule.join("sub")), want);

        // The subsection name is case-sensitive: `"Origin"` is another remote.
        let cased = tmp("cased");
        write(
            &cased.join(".git/config"),
            "[remote \"Origin\"]\n\turl = https://gitlab.example.com/g/a.git\n",
        );
        assert_eq!(origin(&cased), None);

        let none = tmp("none");
        assert_eq!(origin(&none), None);

        for dir in [
            plain, upstream, quoted, relative, absolute, submodule, cased, none,
        ] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// T38 M2 (D182, like git's `safe.directory`): the origin is read only
    /// when `trusted` accepts the `.git` entry and, behind a `.git` file,
    /// its gitdir and common dir; a `.git` without a config file has no
    /// origin to refuse.
    #[test]
    fn origin_needs_trusted_git_dirs() {
        use std::cell::RefCell;
        let want = remote("gitlab.example.com", None, "Group/App");
        let checked = |root: &Path| {
            let seen = RefCell::new(vec![]);
            let found = super::origin(root, |d| {
                seen.borrow_mut().push(d.to_path_buf());
                true
            });
            (found, seen.into_inner())
        };
        let plain = tmp("trust-plain");
        write(&plain.join(".git/config"), ORIGIN);
        assert_eq!(super::origin(&plain, |_| false), Err(Refused::Untrusted));
        assert_eq!(
            checked(&plain),
            (Ok(want.clone()), vec![plain.join(".git")])
        );

        let wt = tmp("trust-worktree");
        write(&wt.join("main/.git/config"), ORIGIN);
        write(&wt.join("main/.git/worktrees/wt/commondir"), "../..\n");
        write(&wt.join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n");
        let root = wt.join("wt");
        let gitdir = root.join("../main/.git/worktrees/wt");
        let dirs = vec![root.join(".git"), gitdir.clone(), gitdir.join("../..")];
        assert_eq!(checked(&root), (Ok(want), dirs.clone()));
        for refused in &dirs {
            let read = super::origin(&root, |d| d != refused);
            assert_eq!(read, Err(Refused::Untrusted), "{}", refused.display());
        }

        let empty = tmp("trust-empty");
        std::fs::create_dir_all(empty.join(".git")).unwrap();
        assert_eq!(super::origin(&empty, |_| false), Ok(None));
        for dir in [plain, wt, empty] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// T40 L1 (final review): a git directory `trusted` refuses has none of
    /// its files read, not even to be refused for their kind or size: the
    /// `.git` pointer file, then `commondir` of the gitdir. The seam sees
    /// each directory once, in order, and the run stops at the refused one.
    #[test]
    fn untrusted_git_dirs_are_not_read() {
        use std::cell::RefCell;
        let big = "x".repeat(GIT_FILE_CAP as usize + 1);
        let read_until_refused = |root: &Path, refused: &Path| {
            let seen = RefCell::new(vec![]);
            let found = super::origin(root, |d| {
                seen.borrow_mut().push(d.to_path_buf());
                d != refused
            });
            (found, seen.into_inner())
        };

        let pointer = tmp("untrusted-pointer");
        write(&pointer.join(".git"), &big);
        let dot_git = pointer.join(".git");
        let (found, seen) = read_until_refused(&pointer, &dot_git);
        assert_eq!(found, Err(Refused::Untrusted));
        assert_eq!(seen, vec![dot_git]);

        let wt = tmp("untrusted-gitdir");
        write(&wt.join("main/.git/worktrees/wt/commondir"), &big);
        write(&wt.join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n");
        let root = wt.join("wt");
        let gitdir = root.join("../main/.git/worktrees/wt");
        let (found, seen) = read_until_refused(&root, &gitdir);
        assert_eq!(found, Err(Refused::Untrusted));
        assert_eq!(seen, vec![root.join(".git"), gitdir.clone()]);
        // Trusted, the same oversized commondir is what stops the read.
        assert_eq!(super::origin(&root, |_| true), Err(Refused::TooLarge));

        // A FIFO under a refused directory would block an open.
        #[cfg(unix)]
        {
            let commondir = gitdir.join("commondir");
            std::fs::remove_file(&commondir).unwrap();
            let made = std::process::Command::new("mkfifo")
                .arg(&commondir)
                .status();
            if made.is_ok_and(|s| s.success()) {
                let (found, _) = read_until_refused(&root, &gitdir);
                assert_eq!(found, Err(Refused::Untrusted));
            } else {
                eprintln!("skipped: no mkfifo");
            }
        }
        for dir in [pointer, wt] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// T22 L2: opening a git file never blocks, also on a FIFO swapped in
    /// after the type check (the walk reaches it at every `.git` file level).
    #[cfg(unix)]
    #[test]
    fn git_file_open_does_not_block_on_fifo() {
        let fifo = tmp("fifo-open").join("commondir");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("skipped: no mkfifo");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let path = fifo.clone();
        std::thread::spawn(move || {
            let file = open_git_file(&path);
            let _ = tx.send(file.and_then(|f| f.metadata().ok()).map(|m| m.is_file()));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(5));
        if got.is_err() {
            // Release the blocked open: a writer completes it.
            let _ = std::fs::OpenOptions::new().write(true).open(&fifo);
        }
        assert_eq!(got, Ok(Some(false)), "opened at once, not a regular file");
        assert_eq!(read_capped(&fifo), Err(Refused::NotRegular));
        let _ = std::fs::remove_dir_all(fifo.parent().unwrap());
    }

    /// T38 L2: every git file of the origin read (`.git` file, `commondir`,
    /// `config`) is one regular file of at most [`GIT_FILE_CAP`] bytes; a
    /// device or FIFO is refused without blocking, a larger file too; a
    /// symlink to a regular file still reads.
    #[cfg(unix)]
    #[test]
    fn origin_reads_capped_regular_files() {
        let want = remote("gitlab.example.com", None, "Group/App");
        let read = |root: &Path| super::origin(root, |_| true);
        let big = format!("{ORIGIN}#{}\n", "x".repeat(GIT_FILE_CAP as usize));

        let large = tmp("cap-config");
        write(&large.join(".git/config"), &big);
        assert_eq!(read(&large), Err(Refused::TooLarge));
        write(&large.join(".git/config"), &big[..GIT_FILE_CAP as usize]);
        assert_eq!(read(&large), Ok(want.clone()));

        let device = tmp("cap-device");
        std::fs::create_dir_all(device.join(".git")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", device.join(".git/config")).unwrap();
        assert_eq!(read(&device), Err(Refused::NotRegular));

        let linked = tmp("cap-linked");
        write(&linked.join("real-config"), ORIGIN);
        std::fs::create_dir_all(linked.join(".git")).unwrap();
        std::os::unix::fs::symlink(linked.join("real-config"), linked.join(".git/config")).unwrap();
        assert_eq!(read(&linked), Ok(want.clone()));

        let wt = tmp("cap-worktree");
        write(&wt.join("main/.git/config"), ORIGIN);
        write(&wt.join("main/.git/worktrees/wt/commondir"), "../..\n");
        let pointer = format!(
            "gitdir: ../main/.git/worktrees/wt\n#{}",
            "x".repeat(1 << 20)
        );
        write(&wt.join("wt/.git"), &pointer);
        assert_eq!(read(&wt.join("wt")), Err(Refused::TooLarge));
        write(&wt.join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n");
        assert_eq!(read(&wt.join("wt")), Ok(want));

        // A FIFO would block an open for reading until a writer comes.
        let fifo = tmp("cap-fifo");
        std::fs::create_dir_all(fifo.join(".git")).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(fifo.join(".git/config"))
            .status();
        if made.is_ok_and(|s| s.success()) {
            assert_eq!(read(&fifo), Err(Refused::NotRegular));
            std::fs::remove_file(wt.join("main/.git/worktrees/wt/commondir")).unwrap();
            let status = std::process::Command::new("mkfifo")
                .arg(wt.join("main/.git/worktrees/wt/commondir"))
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(read(&wt.join("wt")), Err(Refused::NotRegular));
        } else {
            eprintln!("skipped: no mkfifo");
        }
        for dir in [large, device, linked, wt, fifo] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// [`git_dirs`] with every directory trusted.
    fn dirs(root: &Path) -> Result<GitDirs, NoGitDirs> {
        git_dirs(root, |_| true)
    }

    /// D665: a `.git` directory is the git dir itself.
    #[test]
    fn git_dirs_dot_git_dir() {
        let root = tmp("dirs-plain");
        write(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        let git_dir = root.join(".git");
        let want = GitDirs {
            git_dir,
            common: None,
        };
        assert_eq!(dirs(&root), Ok(want));
        let _ = std::fs::remove_dir_all(root);
    }

    /// D665: a `.git` file names the git dir (a submodule's has no common
    /// dir, a worktree's has one).
    #[test]
    fn git_dirs_worktree_file() {
        let root = tmp("dirs-worktree");
        write(&root.join("main/.git/worktrees/wt/commondir"), "../..\n");
        write(&root.join("main/.git/modules/sub/HEAD"), "");
        write(&root.join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n");
        write(&root.join("sub/.git"), "gitdir: ../main/.git/modules/sub\n");
        let git_dir = root.join("wt/../main/.git/worktrees/wt");
        let want = GitDirs {
            common: Some(git_dir.join("../..")),
            git_dir,
        };
        assert_eq!(dirs(&root.join("wt")), Ok(want));
        let want = GitDirs {
            git_dir: root.join("sub/../main/.git/modules/sub"),
            common: None,
        };
        assert_eq!(dirs(&root.join("sub")), Ok(want));
        let _ = std::fs::remove_dir_all(root);
    }

    /// D667: `commondir` is trimmed at its end only, as git does; a leading
    /// blank is part of the path.
    #[test]
    fn commondir_trimmed_at_its_end() {
        let root = tmp("commondir-trim");
        write(&root.join("wt/.git"), "gitdir: ../own\n");
        let own = root.join("wt/../own");
        for (text, want) in [
            ("../main/.git \t\r\n", "../main/.git"),
            (" ../main/.git\n", " ../main/.git"),
            (" /main/.git\n", " /main/.git"),
        ] {
            write(&own.join("commondir"), text);
            let common = dirs(&root.join("wt")).unwrap().common;
            assert_eq!(common, Some(own.join(want)), "{text:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// No checkout: no `.git` (the parent's is not searched), or a `.git`
    /// file that names no existing gitdir.
    #[test]
    fn git_dirs_missing() {
        let root = tmp("dirs-missing");
        write(&root.join(".git/HEAD"), "");
        write(&root.join("sub/a"), "");
        write(&root.join("gone/.git"), "gitdir: ../nowhere\n");
        write(&root.join("text/.git"), "no pointer\n");
        for folder in ["sub", "gone", "text", "absent"] {
            let got = dirs(&root.join(folder));
            assert_eq!(got, Err(NoGitDirs::Missing), "{folder}");
        }
        assert!(dirs(&root).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    /// D182: every directory of the answer was accepted by `trusted`; a
    /// refused one ends it before a file in it is read.
    #[test]
    fn git_dirs_untrusted() {
        let root = tmp("dirs-untrusted");
        let untrusted = Err(NoGitDirs::Refused(Refused::Untrusted));
        write(&root.join("plain/.git/HEAD"), "");
        // Not trusted comes first: the `commondir` is not looked at.
        write(&root.join("odd/.git/commondir"), "../..\n");
        for folder in ["plain", "odd"] {
            assert_eq!(git_dirs(&root.join(folder), |_| false), untrusted);
        }
        write(&root.join("main/.git/worktrees/wt/commondir"), "../..\n");
        write(&root.join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n");
        let wt = root.join("wt");
        let gitdir = wt.join("../main/.git/worktrees/wt");
        for refused in [wt.join(".git"), gitdir.clone(), gitdir.join("../..")] {
            let got = git_dirs(&wt, |d| d != refused);
            assert_eq!(got, untrusted, "{}", refused.display());
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// D665: git follows a `commondir` in a `.git` directory to objects and
    /// config nothing checked; whatever it is, the checkout is refused.
    #[test]
    fn hostile_commondir_in_git_dir() {
        let root = tmp("dirs-commondir");
        let refused = Err(NoGitDirs::CommonDirInGitDir);
        write(&root.join("other/.git/config"), ORIGIN);
        write(&root.join("file/.git/commondir"), "../../other/.git\n");
        write(&root.join("empty/.git/commondir"), "");
        std::fs::create_dir_all(root.join("dir/.git/commondir")).unwrap();
        for folder in ["file", "empty", "dir"] {
            assert_eq!(dirs(&root.join(folder)), refused, "{folder}");
        }
        #[cfg(unix)]
        {
            std::fs::create_dir_all(root.join("link/.git")).unwrap();
            let link = root.join("link/.git/commondir");
            std::os::unix::fs::symlink("nowhere", link).unwrap();
            assert_eq!(dirs(&root.join("link")), refused, "dangling link");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// D663: a git file is absent or a regular file of at most the cap's
    /// bytes; a link is not followed, a FIFO not opened.
    #[test]
    fn git_file_ok_forms() {
        let root = tmp("file-ok");
        let cap = GIT_FILE_CAP as usize;
        write(&root.join("regular"), "ref: refs/heads/main\n");
        write(&root.join("full"), &"x".repeat(cap));
        write(&root.join("large"), &"x".repeat(cap + 1));
        for (name, want) in [
            ("absent", Ok(())),
            ("absent/below", Ok(())),
            // `refs/tags/v1/x` beside a tag `v1`: no such ref.
            ("regular/below", Ok(())),
            ("regular", Ok(())),
            ("full", Ok(())),
            ("large", Err(Refused::TooLarge)),
            (".", Err(Refused::NotRegular)),
        ] {
            assert_eq!(git_file_ok(&root.join(name), GIT_FILE_CAP), want, "{name}");
        }
        #[cfg(unix)]
        {
            for (name, target) in [
                ("link", "regular"),
                ("dangling", "nowhere"),
                ("zero", "/dev/zero"),
            ] {
                std::os::unix::fs::symlink(target, root.join(name)).unwrap();
                let got = git_file_ok(&root.join(name), GIT_FILE_CAP);
                assert_eq!(got, Err(Refused::NotRegular), "{name}");
            }
            let fifo = root.join("fifo");
            let made = std::process::Command::new("mkfifo").arg(&fifo).status();
            if made.is_ok_and(|s| s.success()) {
                let got = git_file_ok(&fifo, GIT_FILE_CAP);
                assert_eq!(got, Err(Refused::NotRegular));
            } else {
                eprintln!("skipped: no mkfifo");
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

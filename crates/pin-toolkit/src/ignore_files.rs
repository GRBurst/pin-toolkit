//! Decision 7 (D381): the ignore files of a walk, read safely. An in-repo
//! `.gitignore`, `.ignore` or `info/exclude` that is a symlink, a FIFO or
//! device, unreadable or larger than 1 MiB is not read: it counts as absent
//! and the run warns. Precedence and git conditions follow the `ignore` crate
//! as the walk used it before. One module for `walk.rs` and `FsFiles`;
//! no plugin is known here.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

/// The largest ignore file a walk reads (review M5).
pub(crate) const IGNORE_MAX: u64 = 1 << 20;

/// The text of the ignore file `path`, read without blocking and capped
/// (D381): `Ok(None)` when absent; `Err(reason)` when refused. A link is
/// refused unless `follow` (git does not follow an in-tree link; the host's
/// own files above the repository may be links). Bytes that are not UTF-8
/// are decoded lossily: git matches bytes, every valid line applies.
pub(crate) fn read_ignore(path: &Path, follow: bool) -> Result<Option<String>, &'static str> {
    let Some(file) = open(path, follow)? else {
        return Ok(None);
    };
    let meta = file.metadata().map_err(|_| UNREADABLE)?;
    if !meta.is_file() {
        return Err(NOT_REGULAR);
    }
    if meta.len() > IGNORE_MAX {
        return Err(TOO_LARGE);
    }
    let mut bytes = Vec::new();
    let read = file.take(IGNORE_MAX + 1).read_to_end(&mut bytes);
    read.map_err(|_| UNREADABLE)?;
    if bytes.len() as u64 > IGNORE_MAX {
        return Err(TOO_LARGE); // grown since the fstat
    }
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

const LINK: &str = "a symbolic link";
const TOO_LARGE: &str = "larger than 1 MiB";
const NOT_REGULAR: &str = "not a regular file";
const UNREADABLE: &str = "not readable";
const UNTRUSTED: &str = "gitdir not trusted";

/// The key of a repository level's `info/exclude` among its files.
const EXCLUDE: &str = "info/exclude";

/// One handle on `path` that does not block (a FIFO without writer), never
/// becomes a controlling terminal (T26 N1) and, unless `follow`, does not
/// follow a link; `Ok(None)` when absent.
#[cfg(unix)]
fn open(path: &Path, follow: bool) -> Result<Option<File>, &'static str> {
    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;
    let link = if follow {
        OFlags::empty()
    } else {
        OFlags::NOFOLLOW
    };
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC | link;
    match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(fd) => Ok(Some(File::from(fd))),
        Err(Errno::NOENT | Errno::NOTDIR) => Ok(None),
        Err(Errno::LOOP) if !follow => Err(LINK),
        Err(_) => Err(UNREADABLE),
    }
}

/// [`open`] off Unix: the type checked before the open (a race remains, §J).
#[cfg(not(unix))]
fn open(path: &Path, follow: bool) -> Result<Option<File>, &'static str> {
    match (path.symlink_metadata(), path.metadata()) {
        (Ok(link), _) if link.file_type().is_symlink() && !follow => Err(LINK),
        (Ok(_), Ok(meta)) if !meta.is_file() => Err(NOT_REGULAR),
        (Ok(_), Ok(_)) => File::open(path).map(Some).map_err(|_| UNREADABLE),
        _ => Ok(None),
    }
}

/// An ignore file the walk did not read, and why (D381): it counts as absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotRead {
    pub path: PathBuf,
    pub reason: &'static str,
}

/// Where git's global excludes file is (§F.5).
pub(crate) enum GlobalExcludes {
    /// The host's `core.excludesFile` (git's default when unset).
    FromGitConfig,
    /// This file (test seam).
    #[cfg(test)]
    At(PathBuf),
    Off,
}

/// Which ignore files a walk reads (§F.5).
pub(crate) struct IgnoreOpts {
    /// The per-directory files: walk `[".ignore", ".gitignore"]`, FsFiles
    /// `[".gitignore"]`.
    pub names: &'static [&'static str],
    /// `.gitignore`, `info/exclude` and the global excludes only when true and
    /// some level is a repository level (the crate's `require_git`).
    pub git: bool,
    /// No level above it (test seam; `None` = up to `/`).
    pub ceiling: Option<PathBuf>,
    /// Whether a git directory behind a `.git` file may be read (D182):
    /// `config::git_dir_trusted` in the run.
    pub trusted: fn(&Path) -> bool,
    pub global: GlobalExcludes,
}

/// The ignore files of one walk below `root`, each read once (D381).
pub(crate) struct IgnoreSet {
    o: IgnoreOpts,
    root: PathBuf,
    /// The canonical root and its ancestors (the crate's `parents`), each
    /// with whether a link there is followed: above the git root only.
    canon: PathBuf,
    parents: Vec<(PathBuf, bool)>,
    /// Per directory: a repository level.
    repo: Mutex<HashMap<PathBuf, bool>>,
    /// Per (directory, name); `None` = absent, refused or unbuildable.
    files: Memo<(PathBuf, &'static str)>,
    /// Git's global excludes, read once; `None` = off, absent or refused.
    global: OnceLock<Option<Gitignore>>,
    not_read: Mutex<Vec<NotRead>>,
    errors: Mutex<Vec<ignore::Error>>,
}

impl IgnoreSet {
    pub(crate) fn new(root: &Path, o: IgnoreOpts) -> Self {
        let canon = root.canonicalize().unwrap_or_default();
        // L1 (T26): links are followed above the git root, which a checkout
        // cannot plant (it can commit a `.jj`); else above a jj-only root.
        let up = || canon.ancestors();
        let own = (up().position(holds_git)).or_else(|| up().position(holds_repo));
        let own = own.map_or(1, |i| i + 1);
        let below = |d: &Path| o.ceiling.as_ref().is_none_or(|c| d.starts_with(c));
        let parents = canon.ancestors().enumerate().skip(1);
        let parents = parents.take_while(|(_, d)| below(d));
        let parents = parents.map(|(i, d)| (d.to_path_buf(), i >= own)).collect();
        Self {
            o,
            root: root.to_path_buf(),
            canon,
            parents,
            repo: Mutex::default(),
            files: Mutex::default(),
            global: OnceLock::new(),
            not_read: Mutex::default(),
            errors: Mutex::default(),
        }
    }

    /// The matchers held (M2, T26).
    #[cfg(test)]
    fn live(&self) -> usize {
        lock(&self.files).values().filter(|m| m.is_some()).count()
    }

    /// The files not read, in the order met.
    pub(crate) fn not_read(&self) -> Vec<NotRead> {
        lock(&self.not_read).clone()
    }

    /// The invalid lines (path and line number), as the crate reports them.
    pub(crate) fn errors(&self) -> Vec<ignore::Error> {
        lock(&self.errors).clone()
    }

    /// Whether a walk skips `path` (an entry below the root), as the
    /// `ignore` crate's `matched_ignore` decides it.
    /// Levels: the entry's directory and its ancestors up to the root, then
    /// the root's (`parents`). Per kind across levels, deepest first: the
    /// first `.ignore` match; else the first `.gitignore` match, else the
    /// first `info/exclude` match, both up to the first repository level;
    /// else the global excludes. A whitelist match (`!x`) keeps the entry.
    pub(crate) fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        self.evict(path);
        let up = path.ancestors().skip(1);
        let inside = up.take_while(|d| d.starts_with(&self.root));
        let mut levels: Vec<Level> = inside.map(|d| (d, path, false)).collect();
        let abs = path.strip_prefix(&self.root).map(|r| self.canon.join(r));
        if let Ok(abs) = &abs {
            let above = self.parents.iter();
            levels.extend(above.map(|(d, follow)| (d.as_path(), abs.as_path(), *follow)));
        }
        let any_git = self.o.git && levels.iter().any(|&(d, ..)| self.is_repo(d));
        let (mut saw_git, mut by_ignore) = (false, Match::None);
        let (mut by_git, mut by_exclude) = (Match::None, Match::None);
        for &level in &levels {
            if by_ignore.is_none() {
                by_ignore = self.matched(level, ".ignore", is_dir);
            }
            if any_git && !saw_git && by_git.is_none() {
                by_git = self.matched(level, ".gitignore", is_dir);
            }
            if any_git && !saw_git && by_exclude.is_none() {
                by_exclude = self.matched(level, EXCLUDE, is_dir);
            }
            saw_git = saw_git || (any_git && self.is_repo(level.0));
        }
        let global = any_git.then(|| self.global()).flatten();
        let by_global = global.map_or(Match::None, |g| g.matched(path, is_dir).map(|_| ()));
        by_ignore
            .or(by_git)
            .or(by_exclude)
            .or(by_global)
            .is_ignore()
    }

    /// Git's global excludes, read once, a link followed (Home Manager),
    /// bounded; rooted at the process cwd as the crate's `build_with_cwd`.
    /// Invalid lines are dropped silently, as the crate does.
    fn global(&self) -> Option<&Gitignore> {
        let read = || {
            let path = match &self.o.global {
                GlobalExcludes::FromGitConfig => ignore::gitignore::gitconfig_excludes_path()?,
                #[cfg(test)]
                GlobalExcludes::At(path) => path.clone(),
                GlobalExcludes::Off => return None,
            };
            let cwd = std::env::current_dir().ok()?;
            self.parse(&cwd, &path, true, &mut Vec::new())
        };
        self.global.get_or_init(read).as_ref()
    }

    /// How the file `name` of `level` matches; none when `name` is not read.
    fn matched(&self, (dir, at, follow): Level, name: &'static str, is_dir: bool) -> Match<()> {
        let read = name == EXCLUDE || self.o.names.contains(&name);
        let m = read.then(|| self.matcher(dir, name, follow)).flatten();
        m.map_or(Match::None, |m| m.matched(at, is_dir).map(|_| ()))
    }

    fn is_repo(&self, dir: &Path) -> bool {
        let mut repo = lock(&self.repo);
        *repo
            .entry(dir.to_path_buf())
            .or_insert_with(|| holds_repo(dir))
    }

    /// M2 (T26): drops the matchers of the directories below the root that
    /// `path` is not in. The walk is depth-first: it never comes back to a
    /// directory it left, so at most the levels of one path stay.
    fn evict(&self, path: &Path) {
        let keep = |dir: &Path| !dir.starts_with(&self.root) || path.starts_with(dir);
        lock(&self.files).retain(|(dir, _), _| keep(dir));
        lock(&self.repo).retain(|dir, _| keep(dir)); // N2 (T30)
    }

    /// The repository levels remembered (N2, T30).
    #[cfg(test)]
    fn live_repo(&self) -> usize {
        lock(&self.repo).len()
    }

    /// The matcher of the ignore file `name` in `dir`, read once.
    fn matcher(&self, dir: &Path, name: &'static str, follow: bool) -> Option<Arc<Gitignore>> {
        let mut files = lock(&self.files);
        let key = (dir.to_path_buf(), name);
        let built = || match name {
            EXCLUDE => self.build(dir, &self.exclude_path(dir)?, false),
            _ => self.build(dir, &dir.join(name), follow),
        };
        files
            .entry(key)
            .or_insert_with(|| built().map(Arc::new))
            .clone()
    }

    /// The `info/exclude` of the level `dir`, as the crate's
    /// `resolve_git_commondir`: behind a `.git` directory, or the common dir
    /// of a `.git` file's gitdir (none without `commondir`, a submodule).
    /// A gitdir is read only when trusted (D182), also a `.git` link's
    /// target directory (T22 L3); a refusal is listed.
    fn exclude_path(&self, dir: &Path) -> Option<PathBuf> {
        use pin_core::git::Refused;
        let dot_git = dir.join(".git");
        let reason = if !dot_git.is_dir() {
            match pin_core::git::linked_git_dirs(dir, self.o.trusted) {
                Ok(linked) => return Some(linked?.common?.join(EXCLUDE)),
                Err(Refused::Untrusted) => UNTRUSTED,
                Err(Refused::NotRegular) => NOT_REGULAR,
                Err(Refused::TooLarge) => TOO_LARGE,
            }
        } else if self.dir_readable(&dot_git) {
            return Some(dot_git.join(EXCLUDE));
        } else {
            UNTRUSTED
        };
        let path = dot_git;
        lock(&self.not_read).push(NotRead { path, reason });
        None
    }

    /// A `.git` directory is read as it is (plan decision 1); a `.git` link
    /// to a directory is a gitdir elsewhere, read only when its target is
    /// trusted (D182, T22 L3).
    fn dir_readable(&self, dot_git: &Path) -> bool {
        let linked = dot_git.symlink_metadata().is_ok_and(|m| m.is_symlink());
        !linked || dot_git.canonicalize().is_ok_and(|t| (self.o.trusted)(&t))
    }

    /// A matcher rooted at `dir` from the lines of the file `path`, a BOM
    /// stripped from line 1 (as the crate); `None` when absent or refused.
    /// Its invalid lines go to `errors()`.
    fn build(&self, dir: &Path, path: &Path, follow: bool) -> Option<Gitignore> {
        let mut errors = Vec::new();
        let built = self.parse(dir, path, follow, &mut errors);
        // L1 (T26): a followed file lies outside the repository: its lines
        // are not echoed (as the global excludes).
        if !follow {
            lock(&self.errors).extend(errors);
        }
        built
    }

    /// [`Self::build`] with the invalid lines pushed to `errors`.
    fn parse(
        &self,
        dir: &Path,
        path: &Path,
        follow: bool,
        errors: &mut Vec<ignore::Error>,
    ) -> Option<Gitignore> {
        use ignore::Error as E;
        let text = read_ignore(path, follow).unwrap_or_else(|reason| {
            let path = path.to_path_buf();
            lock(&self.not_read).push(NotRead { path, reason });
            None
        })?;
        let mut builder = GitignoreBuilder::new(dir);
        let from = Some(path.to_path_buf());
        for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let Err(err) = builder.add_line(from.clone(), line) else {
                continue;
            };
            let err = Box::new(E::WithLineNumber {
                line: i as u64 + 1,
                err: Box::new(err),
            });
            errors.push(E::WithPath {
                path: path.to_path_buf(),
                err,
            });
        }
        builder.build().map_err(|err| errors.push(err)).ok()
    }
}

/// One level of [`IgnoreSet::ignored`]: the directory whose files apply,
/// the path matched against them, whether a link there is followed.
type Level<'a> = (&'a Path, &'a Path, bool);

/// `dir` is a repository level: it holds a `.git` (a directory or a file,
/// a link followed) or a `.jj`, as the crate's markers.
fn holds_repo(dir: &Path) -> bool {
    holds_git(dir) || dir.join(".jj").exists()
}

/// `dir` holds a `.git` (a directory or a file, a link followed).
fn holds_git(dir: &Path) -> bool {
    dir.join(".git").metadata().is_ok()
}

/// Matchers built once per key; `None` = absent, refused or unbuildable.
type Memo<K> = Mutex<HashMap<K, Option<Arc<Gitignore>>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The §G.2 trees and the `ignore` crate's listing with `walk.rs`'s options
/// at `$B`: the oracle of decision 7 (D381; plan review M2), shared with the
/// `walk.rs` and `project_files.rs` tests, with their FIFO and watchdog
/// helpers.
#[cfg(test)]
pub(crate) mod oracle {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A tree: its entries (a name ending in `/` is a directory; `{abs}` in
    /// a text is the tree's scratch root) and the walk root within it.
    pub(crate) struct Tree {
        pub n: usize,
        pub walk: &'static str,
        pub entries: &'static [(&'static str, &'static str)],
    }

    const GIT: (&str, &str) = (".git/", "");

    /// Trees (1)–(13); (14)–(26) are the same walked with `gitignore = false`.
    pub(crate) fn trees() -> Vec<Tree> {
        let t = |n, walk, entries| Tree { n, walk, entries };
        vec![
            t(
                1,
                "",
                &[
                    GIT,
                    (".gitignore", "*.yml\n!keep.yml\n"),
                    ("a.yml", ""),
                    ("keep.yml", ""),
                    ("d/b.yml", ""),
                    ("d/keep.yml", ""),
                    ("x.txt", ""),
                ],
            ),
            t(
                2,
                "",
                &[
                    GIT,
                    (".gitignore", "/top.yml\n"),
                    ("top.yml", ""),
                    ("d/top.yml", ""),
                ],
            ),
            t(
                3,
                "",
                &[
                    GIT,
                    (".gitignore", "build/\n"),
                    ("build/a.yml", ""),
                    ("d/build/b.yml", ""),
                    ("x/build", ""),
                ],
            ),
            t(
                4,
                "",
                &[
                    GIT,
                    ("a/.gitignore", "*.yml\n"),
                    ("a/b/.gitignore", "!x.yml\n"),
                    ("a/y.yml", ""),
                    ("a/b/x.yml", ""),
                    ("a/b/y.yml", ""),
                    ("z.yml", ""),
                ],
            ),
            t(
                5,
                "",
                &[
                    GIT,
                    (".ignore", "x.yml\n"),
                    (".gitignore", "!x.yml\n"),
                    ("x.yml", ""),
                    ("y.yml", ""),
                ],
            ),
            t(
                6,
                "",
                &[
                    GIT,
                    (".ignore", "x.yml\n"),
                    ("a/.gitignore", "!x.yml\n"),
                    ("a/x.yml", ""),
                    ("a/y.yml", ""),
                ],
            ),
            t(
                7,
                "",
                &[
                    GIT,
                    (".git/info/exclude", "secret.yml\n"),
                    ("secret.yml", ""),
                    ("d/secret.yml", ""),
                    ("a.yml", ""),
                ],
            ),
            t(
                8,
                "",
                &[
                    GIT,
                    (".gitignore", "*.log\nsecret.yml\n"),
                    ("secret.yml", ""),
                    ("sub/.git/", ""),
                    ("sub/.gitignore", "other.yml\n"),
                    ("sub/secret.yml", ""),
                    ("sub/other.yml", ""),
                    ("sub/a.log", ""),
                ],
            ),
            t(
                9,
                "wt",
                &[
                    ("main/.git/info/exclude", "secret.yml\n"),
                    ("main/.git/worktrees/wt/commondir", "../..\n"),
                    ("wt/.git", "gitdir: {abs}/main/.git/worktrees/wt\n"),
                    ("wt/secret.yml", ""),
                    ("wt/a.yml", ""),
                ],
            ),
            t(
                10,
                "",
                &[
                    GIT,
                    (".gitignore", "secret.yml\n"),
                    ("secret.yml", ""),
                    ("sub/.git", "gitdir: {abs}/mods/sub\n"),
                    ("mods/sub/info/exclude", "secret.yml\n"),
                    ("sub/secret.yml", ""),
                    ("sub/a.yml", ""),
                ],
            ),
            t(
                11,
                "sub",
                &[
                    GIT,
                    (".gitignore", "ignored.yml\n/sub/anchored.yml\n"),
                    ("sub/ignored.yml", ""),
                    ("sub/a.yml", ""),
                    ("sub/anchored.yml", ""),
                    ("sub/d/ignored.yml", ""),
                    ("sub/d/anchored.yml", ""),
                ],
            ),
            t(
                12,
                "",
                &[
                    GIT,
                    (".gitignore", "\u{feff}*.yml\r\n!keep.yml\r\n"),
                    ("a.yml", ""),
                    ("keep.yml", ""),
                    ("x.txt", ""),
                ],
            ),
            t(
                13,
                "",
                &[
                    GIT,
                    (".gitignore", "secret.yml\n"),
                    ("secret.yml", ""),
                    ("sub/.jj/", ""),
                    ("sub/secret.yml", ""),
                    ("sub/a.yml", ""),
                ],
            ),
        ]
    }

    static SEQ: AtomicUsize = AtomicUsize::new(0);

    /// Writes `tree` to a fresh `$CARGO_MANIFEST_DIR/.tmp/oracle-<n>-<pid>-<seq>/`
    /// (never /tmp); its walk root.
    pub(crate) fn build(tree: &Tree) -> PathBuf {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let name = format!("oracle-{}-{}-{seq}", tree.n, std::process::id());
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&base);
        for (entry, text) in tree.entries {
            let path = base.join(entry);
            if entry.ends_with('/') {
                std::fs::create_dir_all(&path).unwrap();
                continue;
            }
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text.replace("{abs}", base.to_str().unwrap())).unwrap();
        }
        match tree.walk {
            "" => base,
            walk => base.join(walk),
        }
    }

    /// The files the crate lists below `root` with `walk.rs`'s options at
    /// `$B`, relative to `root`.
    pub(crate) fn crate_listing(root: &Path, gitignore: bool) -> BTreeSet<PathBuf> {
        let walk = ignore::WalkBuilder::new(root)
            .git_ignore(gitignore)
            .git_global(gitignore)
            .git_exclude(gitignore)
            .hidden(false)
            .filter_entry(|e| e.file_name() != ".git")
            .build();
        files(root, walk)
    }

    #[cfg(unix)]
    pub(crate) fn mkfifo(path: &Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo {path:?}");
    }

    /// `f()` on its own thread, failing the test after 5 s (a blocked open).
    pub(crate) fn within_5s<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("returned within 5 s")
    }

    /// The regular files of `walk`, relative to `root`.
    pub(crate) fn files(root: &Path, walk: ignore::Walk) -> BTreeSet<PathBuf> {
        let files = walk
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_some_and(|t| t.is_file()));
        files
            .map(|e| e.path().strip_prefix(root).unwrap().to_path_buf())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oracle::{mkfifo, within_5s};
    use std::collections::BTreeSet;

    fn opts(git: bool) -> IgnoreOpts {
        let names = &[".ignore", ".gitignore"];
        IgnoreOpts {
            names,
            git,
            ceiling: None,
            trusted: |_| true,
            global: GlobalExcludes::Off,
        }
    }

    /// A repository root `<scratch>/root` with `a.yml` and `b.txt`, and the
    /// scratch directory beside it.
    fn repo_with_files(name: &str) -> (PathBuf, PathBuf) {
        let dir = scratch(name);
        let root = dir.join("root");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("a.yml"), "").unwrap();
        std::fs::write(root.join("b.txt"), "").unwrap();
        (dir, root)
    }

    #[cfg(unix)]
    #[test]
    fn global_excludes_symlink_followed() {
        let (dir, root) = repo_with_files("global-link");
        std::fs::write(dir.join("global"), "*.yml\n").unwrap();
        std::os::unix::fs::symlink(dir.join("global"), dir.join("link")).unwrap();
        let o = IgnoreOpts {
            global: GlobalExcludes::At(dir.join("link")),
            ..opts(true)
        };
        let s = IgnoreSet::new(&root, o);
        assert!(s.ignored(&root.join("a.yml"), false), "link followed");
        assert!(!s.ignored(&root.join("b.txt"), false));
        assert_eq!(s.not_read(), vec![]);
    }

    #[cfg(unix)]
    #[test]
    fn global_excludes_fifo_warns() {
        let (dir, root) = repo_with_files("global-fifo");
        let path = dir.join("fifo");
        mkfifo(&path);
        let global = GlobalExcludes::At(path.clone());
        let (kept, not_read) = within_5s(move || {
            let s = IgnoreSet::new(
                &root,
                IgnoreOpts {
                    global,
                    ..opts(true)
                },
            );
            (!s.ignored(&root.join("a.yml"), false), s.not_read())
        });
        assert!(kept, "absent");
        let reason = "not a regular file";
        assert_eq!(not_read, vec![NotRead { path, reason }]);
    }

    #[test]
    fn global_excludes_only_in_a_repository() {
        let (dir, root) = repo_with_files("global-outside");
        std::fs::remove_dir(root.join(".git")).unwrap();
        std::fs::write(dir.join("global"), "*.yml\n").unwrap();
        let o = IgnoreOpts {
            global: GlobalExcludes::At(dir.join("global")),
            ceiling: Some(root.clone()),
            ..opts(true)
        };
        assert_eq!(kept(&root, o), rels(&["a.yml", "b.txt"]));
    }

    /// Tree (9) with a relative `gitdir:`: git resolves it against the
    /// `.git` file's directory, the crate against the process cwd (D381
    /// deviation; not an oracle tree, §G.2).
    #[test]
    fn relative_gitdir_resolves_against_git_file() {
        let mut t = oracle::trees().into_iter().find(|t| t.n == 9).unwrap();
        t.entries = &[
            ("main/.git/info/exclude", "secret.yml\n"),
            ("main/.git/worktrees/wt/commondir", "../..\n"),
            ("wt/.git", "gitdir: ../main/.git/worktrees/wt\n"),
            ("wt/secret.yml", ""),
            ("wt/a.yml", ""),
        ];
        let root = oracle::build(&t);
        assert_eq!(kept(&root, opts(true)), rels(&["a.yml"]), "git's rule");
        let crate_listing = oracle::crate_listing(&root, true);
        assert!(
            crate_listing.contains(Path::new("secret.yml")),
            "the crate's cwd rule"
        );
    }

    fn set(root: &Path) -> IgnoreSet {
        IgnoreSet::new(root, opts(true))
    }

    /// The files a walk keeps below `root` with the crate's readers off and
    /// `IgnoreSet` deciding (as `walk.rs` from V1d2a.T11 on).
    fn kept(root: &Path, o: IgnoreOpts) -> BTreeSet<PathBuf> {
        let set = Arc::new(IgnoreSet::new(root, o));
        let keep = move |e: &ignore::DirEntry| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            e.file_name() != ".git" && !set.ignored(e.path(), is_dir)
        };
        let mut walk = ignore::WalkBuilder::new(root);
        walk.standard_filters(false).filter_entry(keep);
        oracle::files(root, walk.build())
    }

    fn tree(n: usize) -> PathBuf {
        oracle::build(oracle::trees().iter().find(|t| t.n == n).unwrap())
    }

    fn rels(names: &[&str]) -> BTreeSet<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn oracle_equals_walkbuilder_on_safe_trees() {
        for t in &oracle::trees() {
            for git in [true, false] {
                let root = oracle::build(t);
                let crate_listing = oracle::crate_listing(&root, git);
                let n = t.n + if git { 0 } else { 13 };
                let o = IgnoreOpts {
                    global: GlobalExcludes::FromGitConfig,
                    ..opts(git)
                };
                assert_eq!(kept(&root, o), crate_listing, "tree ({n})");
            }
        }
    }

    #[test]
    fn info_exclude_through_git_file() {
        let root = tree(9);
        assert_eq!(kept(&root, opts(true)), rels(&["a.yml"]), "common exclude");
    }

    #[test]
    fn untrusted_gitdir_exclude_not_read() {
        let root = tree(9);
        let s = IgnoreSet::new(
            &root,
            IgnoreOpts {
                trusted: |_| false,
                ..opts(true)
            },
        );
        assert!(!s.ignored(&root.join("secret.yml"), false), "kept");
        assert!(!s.ignored(&root.join("a.yml"), false));
        let path = root.join(".git");
        let reason = "gitdir not trusted";
        assert_eq!(s.not_read(), vec![NotRead { path, reason }]);
    }

    /// T22 L3 (D182): a `.git` link to a directory is a gitdir elsewhere:
    /// its `info/exclude` is read only when the link's target is trusted.
    #[cfg(unix)]
    #[test]
    fn linked_dot_git_dir_needs_trust() {
        let dir = scratch("linked-dot-git");
        let root = dir.join("root");
        std::fs::create_dir_all(dir.join("gitdir/info")).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(dir.join("gitdir/info/exclude"), "secret.yml\n").unwrap();
        std::fs::write(root.join("secret.yml"), "").unwrap();
        std::os::unix::fs::symlink(dir.join("gitdir"), root.join(".git")).unwrap();
        let with = |trusted: fn(&Path) -> bool| {
            let o = IgnoreOpts {
                trusted,
                ..opts(true)
            };
            IgnoreSet::new(&root, o)
        };
        let refused = with(|_| false);
        assert!(
            !refused.ignored(&root.join("secret.yml"), false),
            "not read"
        );
        let (path, reason) = (root.join(".git"), "gitdir not trusted");
        assert_eq!(refused.not_read(), vec![NotRead { path, reason }]);
        let target = with(|p| p.ends_with("gitdir"));
        assert!(target.ignored(&root.join("secret.yml"), false), "read");
        assert_eq!(target.not_read(), vec![]);
    }

    #[cfg(unix)]
    #[test]
    fn linked_info_exclude_not_read() {
        let root = scratch("linked-exclude");
        std::fs::create_dir_all(root.join(".git/info")).unwrap();
        std::fs::write(root.join("target"), "secret.yml\n").unwrap();
        let path = root.join(".git/info/exclude");
        std::os::unix::fs::symlink(root.join("target"), &path).unwrap();
        let s = set(&root);
        assert!(!s.ignored(&root.join("secret.yml"), false), "absent");
        let reason = "a symbolic link";
        assert_eq!(s.not_read(), vec![NotRead { path, reason }]);
    }

    #[test]
    fn ignore_overrides_gitignore_across_levels() {
        let root = tree(6);
        let s = set(&root);
        assert!(
            s.ignored(&root.join("a/x.yml"), false),
            "root .ignore over a/.gitignore"
        );
        assert!(!s.ignored(&root.join("a/y.yml"), false));
    }

    #[test]
    fn deeper_negation_wins() {
        let root = tree(4);
        let s = set(&root);
        assert!(
            !s.ignored(&root.join("a/b/x.yml"), false),
            "a/b's !x.yml wins"
        );
        assert!(
            s.ignored(&root.join("a/b/y.yml"), false),
            "a's *.yml applies below"
        );
    }

    #[test]
    fn outside_repo_reads_only_dot_ignore() {
        let root = scratch("outside-repo");
        std::fs::write(root.join(".gitignore"), "a.yml\n").unwrap();
        std::fs::write(root.join(".ignore"), "b.yml\n").unwrap();
        std::fs::write(root.join("a.yml"), "").unwrap();
        std::fs::write(root.join("b.yml"), "").unwrap();
        let o = IgnoreOpts {
            ceiling: Some(root.clone()),
            ..opts(true)
        };
        assert_eq!(kept(&root, o), rels(&[".gitignore", ".ignore", "a.yml"]));
    }

    fn is_ignored(m: &Option<Arc<Gitignore>>, path: &Path) -> bool {
        m.as_ref()
            .is_some_and(|m| m.matched(path, false).is_ignore())
    }

    fn is_whitelisted(m: &Option<Arc<Gitignore>>, path: &Path) -> bool {
        m.as_ref()
            .is_some_and(|m| m.matched(path, false).is_whitelist())
    }

    #[test]
    fn dir_matcher_reads_lines() {
        let dir = scratch("dir-matcher");
        std::fs::write(dir.join(".gitignore"), "*.yml\n!keep.yml\n").unwrap();
        let m = set(&dir).matcher(&dir, ".gitignore", false);
        assert!(is_ignored(&m, &dir.join("a.yml")), "line 1 applies");
        assert!(is_whitelisted(&m, &dir.join("keep.yml")), "line 2 applies");
    }

    #[test]
    fn invalid_line_reported_with_number() {
        let dir = scratch("invalid-line");
        let path = dir.join(".gitignore");
        std::fs::write(&path, "a.yml\n[z-a]\nb.yml\n").unwrap();
        let s = set(&dir);
        let m = s.matcher(&dir, ".gitignore", false);
        assert!(is_ignored(&m, &dir.join("a.yml")) && is_ignored(&m, &dir.join("b.yml")));
        let errors = s.errors();
        let [ignore::Error::WithPath { path: at, err }] = errors.as_slice() else {
            panic!("one error with its path: {errors:?}");
        };
        let ignore::Error::WithLineNumber { line, err } = &**err else {
            panic!("with its line: {err:?}");
        };
        assert_eq!((at, *line), (&path, 2));
        assert!(matches!(**err, ignore::Error::Glob { .. }), "{err:?}");
    }

    #[test]
    fn refused_file_is_absent_and_listed() {
        let dir = scratch("refused-listed");
        let path = dir.join(".ignore");
        let mut huge = b"*.yml\n".to_vec();
        huge.resize((IGNORE_MAX + 1) as usize, b'#');
        std::fs::write(&path, huge).unwrap();
        let s = set(&dir);
        assert!(s.matcher(&dir, ".ignore", false).is_none(), "absent");
        let reason = "larger than 1 MiB";
        assert_eq!(s.not_read(), vec![NotRead { path, reason }]);
    }

    #[test]
    fn matcher_memoised_per_dir() {
        let dir = scratch("memo");
        std::fs::write(dir.join(".gitignore"), "*.yml\n").unwrap();
        let s = set(&dir);
        let first = s.matcher(&dir, ".gitignore", false);
        let second = s.matcher(&dir, ".gitignore", false);
        assert!(is_ignored(&first, &dir.join("a.yml")), "read");
        let same = first.zip(second).is_some_and(|(a, b)| Arc::ptr_eq(&a, &b));
        assert!(
            same,
            "two lookups, one read: the second is the memo's matcher"
        );
    }

    /// L1 (T26): a `.jj` the repository commits at the walked root does not
    /// move the follow boundary: `repo/.ignore`, a link, is refused; a
    /// followed file above the repository has its invalid lines kept quiet.
    #[cfg(unix)]
    #[test]
    fn jj_marker_does_not_enable_follow() {
        let dir = scratch("jj-follow");
        let (repo, sub) = (dir.join("repo"), dir.join("repo/sub"));
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(sub.join(".jj")).unwrap();
        std::fs::write(sub.join("a.yml"), "").unwrap();
        std::fs::write(dir.join("outside"), "*.yml\nline-two-{unclosed\n").unwrap();
        std::os::unix::fs::symlink("../outside", repo.join(".ignore")).unwrap();
        let s = set(&sub);
        assert!(
            !s.ignored(&sub.join("a.yml"), false),
            "the link is not followed"
        );
        let path = repo.canonicalize().unwrap().join(".ignore");
        let reason = "a symbolic link";
        assert_eq!(s.not_read(), vec![NotRead { path, reason }]);
        std::os::unix::fs::symlink("outside", dir.join(".ignore")).unwrap();
        let s = set(&sub);
        assert!(
            s.ignored(&sub.join("a.yml"), false),
            "above the repository: followed"
        );
        assert!(s.errors().is_empty(), "{:?}", s.errors());
    }

    /// M2 (T26): a depth-first walk keeps only the matchers of the current
    /// entry's levels, not one per directory met: 50 siblings, each with a
    /// `.gitignore`.
    #[test]
    fn ignore_memo_bounded_by_depth() {
        let (_, root) = repo_with_files("memo-depth");
        let dirs: Vec<PathBuf> = (0..50).map(|i| root.join(format!("d{i}"))).collect();
        for d in &dirs {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join(".gitignore"), "*.tmp\n").unwrap();
        }
        let s = set(&root);
        let (mut peak, mut levels) = (0, 0);
        for d in &dirs {
            assert!(!s.ignored(d, true) && s.ignored(&d.join("x.tmp"), false));
            peak = peak.max(s.live());
            levels = levels.max(s.live_repo());
        }
        assert!(peak <= 2 + 2, "{peak} matchers alive at depth 2");
        // N2 (T30): the repository levels follow the matchers (the ancestors
        // above the root stay).
        assert!(
            levels <= s.parents.len() + 2 + 2,
            "{levels} levels remembered"
        );
    }

    #[test]
    fn bom_and_crlf_stripped() {
        let dir = scratch("bom-crlf");
        std::fs::write(dir.join(".gitignore"), "\u{feff}*.yml\r\n!keep.yml\r\n").unwrap();
        let m = set(&dir).matcher(&dir, ".gitignore", false);
        assert!(is_ignored(&m, &dir.join("a.yml")), "BOM stripped");
        assert!(is_whitelisted(&m, &dir.join("keep.yml")), "CR stripped");
    }

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/ign-<name>-<pid>/` (never /tmp).
    pub(super) fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("ign-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_regular() {
        let dir = scratch("reads-regular");
        std::fs::write(dir.join(".gitignore"), "*.yml\n").unwrap();
        assert_eq!(
            read_ignore(&dir.join(".gitignore"), false),
            Ok(Some("*.yml\n".into()))
        );
    }

    #[test]
    fn absent_is_none() {
        let dir = scratch("absent");
        assert_eq!(read_ignore(&dir.join(".gitignore"), false), Ok(None));
        assert_eq!(read_ignore(&dir.join("no/.gitignore"), true), Ok(None));
    }

    #[test]
    fn non_utf8_decoded_lossily() {
        let dir = scratch("non-utf8");
        std::fs::write(dir.join(".gitignore"), b"a.yml\n\xff.yml\nb.yml\n").unwrap();
        let text = read_ignore(&dir.join(".gitignore"), false)
            .unwrap()
            .unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!((lines.len(), lines[0], lines[2]), (3, "a.yml", "b.yml"));
    }

    #[cfg(unix)]
    #[test]
    fn link_refused_unless_followed() {
        let dir = scratch("link");
        std::fs::write(dir.join("target"), "*.yml\n").unwrap();
        std::os::unix::fs::symlink(dir.join("target"), dir.join(".gitignore")).unwrap();
        assert_eq!(
            read_ignore(&dir.join(".gitignore"), false),
            Err("a symbolic link")
        );
        assert_eq!(
            read_ignore(&dir.join(".gitignore"), true),
            Ok(Some("*.yml\n".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn fifo_refused_without_blocking() {
        let dir = scratch("fifo");
        mkfifo(&dir.join(".ignore"));
        let path = dir.join(".ignore");
        assert_eq!(
            within_5s(move || read_ignore(&path, false)),
            Err("not a regular file")
        );
    }

    #[test]
    fn huge_refused() {
        let dir = scratch("huge");
        std::fs::write(
            dir.join(".gitignore"),
            vec![b'#'; (IGNORE_MAX + 1) as usize],
        )
        .unwrap();
        assert_eq!(
            read_ignore(&dir.join(".gitignore"), false),
            Err("larger than 1 MiB")
        );
    }

    #[test]
    fn exactly_one_mib_read() {
        let dir = scratch("one-mib");
        std::fs::write(dir.join(".gitignore"), vec![b'#'; IGNORE_MAX as usize]).unwrap();
        let text = read_ignore(&dir.join(".gitignore"), false).unwrap();
        assert_eq!(text.map(|t| t.len() as u64), Some(IGNORE_MAX));
    }
}

//! Decision 7 (D381): the ignore files of a walk, read safely. An in-repo
//! `.gitignore`, `.ignore` or `info/exclude` that is a symlink, a FIFO or
//! device, unreadable or larger than 1 MiB is not read: it counts as absent
//! and the run warns. Precedence and git conditions follow the `ignore` crate
//! as the walk used it before. One module for `walk.rs` and `FsFiles`;
//! no plugin is known here.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d2a.T11

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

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

/// One handle on `path` that does not block (a FIFO without writer) and,
/// unless `follow`, does not follow a link; `Ok(None)` when absent.
#[cfg(unix)]
fn open(path: &Path, follow: bool) -> Result<Option<File>, &'static str> {
    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;
    let link = if follow {
        OFlags::empty()
    } else {
        OFlags::NOFOLLOW
    };
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | link;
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

/// Which ignore files a walk reads (§F.5).
pub(crate) struct IgnoreOpts {
    /// The per-directory files: walk `[".ignore", ".gitignore"]`, FsFiles
    /// `[".gitignore"]`.
    #[cfg_attr(test, allow(dead_code))] // build-up: V1d2a.T10a
    pub names: &'static [&'static str],
}

/// The ignore files of one walk below `root`, each read once (D381).
pub(crate) struct IgnoreSet {
    #[cfg_attr(test, allow(dead_code))] // build-up: V1d2a.T10a
    o: IgnoreOpts,
    #[cfg_attr(test, allow(dead_code))] // build-up: V1d2a.T10a
    root: PathBuf,
    /// Per (directory, name); `None` = absent, refused or unbuildable.
    files: Memo<(PathBuf, &'static str)>,
    not_read: Mutex<Vec<NotRead>>,
    errors: Mutex<Vec<ignore::Error>>,
}

impl IgnoreSet {
    pub(crate) fn new(root: &Path, o: IgnoreOpts) -> Self {
        Self {
            o,
            root: root.to_path_buf(),
            files: Mutex::default(),
            not_read: Mutex::default(),
            errors: Mutex::default(),
        }
    }

    /// The files not read, in the order met.
    pub(crate) fn not_read(&self) -> Vec<NotRead> {
        lock(&self.not_read).clone()
    }

    /// The invalid lines (path and line number), as the crate reports them.
    pub(crate) fn errors(&self) -> Vec<ignore::Error> {
        lock(&self.errors).clone()
    }

    /// The matcher of the ignore file `name` in `dir`, read once.
    fn matcher(&self, dir: &Path, name: &'static str, follow: bool) -> Option<Arc<Gitignore>> {
        let mut files = lock(&self.files);
        let key = (dir.to_path_buf(), name);
        let built = || self.build(dir, &dir.join(name), follow).map(Arc::new);
        files.entry(key).or_insert_with(built).clone()
    }

    /// A matcher rooted at `dir` from the lines of the file `path`, a BOM
    /// stripped from line 1 (as the crate); `None` when absent or refused.
    fn build(&self, dir: &Path, path: &Path, follow: bool) -> Option<Gitignore> {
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
            lock(&self.errors).push(E::WithPath {
                path: path.to_path_buf(),
                err,
            });
        }
        builder
            .build()
            .map_err(|err| lock(&self.errors).push(err))
            .ok()
    }
}

/// Matchers built once per key; `None` = absent, refused or unbuildable.
type Memo<K> = Mutex<HashMap<K, Option<Arc<Gitignore>>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn set(root: &Path) -> IgnoreSet {
        let names = &[".ignore", ".gitignore"];
        IgnoreSet::new(root, IgnoreOpts { names })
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

    #[cfg(unix)]
    pub(super) fn mkfifo(path: &Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo {path:?}");
    }

    /// `f()` on its own thread, failing the test after 5 s (a blocked open).
    pub(super) fn within_5s<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(Duration::from_secs(5))
            .expect("returned within 5 s")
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

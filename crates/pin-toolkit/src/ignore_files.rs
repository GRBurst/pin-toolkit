//! Decision 7 (D381): the ignore files of a walk, read safely. An in-repo
//! `.gitignore`, `.ignore` or `info/exclude` that is a symlink, a FIFO or
//! device, unreadable or larger than 1 MiB is not read: it counts as absent
//! and the run warns. Precedence and git conditions follow the `ignore` crate
//! as the walk used it before. One module for `walk.rs` and `FsFiles`;
//! no plugin is known here.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d2a.T11

use std::fs::File;
use std::io::Read;
use std::path::Path;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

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

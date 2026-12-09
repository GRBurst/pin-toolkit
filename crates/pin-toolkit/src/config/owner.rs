//! Opening a project root's `.pin-toolkit.toml` (D178, D178a; M-G's P §6.4
//! opener, MG.T0a): where the owner check applies the file is never read
//! through a symbolic link (the owner of a link's root-owned target would
//! pass, D182), and no root file blocks the run (a FIFO without writer).
//! A refused file is the project's config error (D520, MG.T0b).

use std::io;
use std::path::Path;

/// Why a project root's config file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Neither the current user's nor root's (D178, D182).
    NotOwned,
    /// A symbolic link where the owner check applies (D178a).
    Symlink,
    /// Not a regular file: a FIFO, a directory, a device (D178a).
    NotRegular,
}

/// The type of a config entry as the owner check sees it (P §6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Regular,
    Symlink,
    /// A FIFO, a directory, a device.
    Other,
}

/// The owner check's decision on one entry (P §6.4, D520).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Read,
    Refuse(Refusal),
}

/// Whether an entry of `kind` owned by `owner` is read (D520): only a
/// regular file owned by the current user or root.
// build-up: MG.T13 (the stub reads every entry)
pub fn verdict(_kind: EntryKind, _owner: super::Owner) -> Verdict {
    Verdict::Read
}

/// What [`open_config`] found at a path.
#[derive(Debug)]
pub enum Opened {
    /// Nothing there.
    Absent,
    /// There, but not to be read.
    Refused(Refusal),
    /// A regular file, open for reading; its owner is checked on this
    /// handle (D182).
    File(std::fs::File),
}

/// Opens the config file `path` without blocking and, when `checked` (the
/// owner check applies, `owner_checked` in `config`), without following a
/// symbolic link (D178a). The type is taken from the open handle
/// (`fstat`), so the file checked is the file read.
#[cfg(unix)]
pub fn open_config(path: &Path, checked: bool) -> io::Result<Opened> {
    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    if checked {
        flags |= OFlags::NOFOLLOW;
    }
    let file = match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(fd) => std::fs::File::from(fd),
        Err(Errno::NOENT) => return Ok(Opened::Absent),
        Err(Errno::LOOP) if checked => return Ok(Opened::Refused(Refusal::Symlink)),
        Err(e) => return Err(e.into()),
    };
    if !file.metadata()?.is_file() {
        return Ok(Opened::Refused(Refusal::NotRegular));
    }
    Ok(Opened::File(file))
}

/// [`open_config`] off Unix: opened as before D178a (no owner check
/// there either).
#[cfg(not(unix))]
pub fn open_config(path: &Path, _checked: bool) -> io::Result<Opened> {
    match std::fs::File::open(path) {
        Ok(file) => Ok(Opened::File(file)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Opened::Absent),
        Err(e) => Err(e),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/`.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn kind(o: &Opened) -> String {
        match o {
            Opened::Absent => "absent".into(),
            Opened::Refused(r) => format!("{r:?}"),
            Opened::File(_) => "file".into(),
        }
    }

    /// D178a (MG.T0a): a symbolic link is refused where the owner check
    /// applies and followed elsewhere; a FIFO and a directory are refused
    /// at every root, without blocking; a missing file is absent.
    #[test]
    fn open_config_refuses_symlink_and_fifo() {
        use rustix::fs::{CWD, FileType, Mode, mknodat};
        let dir = scratch("owner-open");
        std::fs::write(dir.join("real.toml"), "version = 1\n").unwrap();
        std::os::unix::fs::symlink("real.toml", dir.join("link.toml")).unwrap();
        let fifo = dir.join("fifo.toml");
        mknodat(CWD, &fifo, FileType::Fifo, Mode::from_raw_mode(0o600), 0).unwrap();
        std::fs::create_dir(dir.join("dir.toml")).unwrap();
        let rows = [
            ("real.toml", true, "file"),
            ("real.toml", false, "file"),
            ("link.toml", true, "Symlink"),
            ("link.toml", false, "file"),
            ("fifo.toml", true, "NotRegular"),
            ("fifo.toml", false, "NotRegular"),
            ("dir.toml", true, "NotRegular"),
            ("dir.toml", false, "NotRegular"),
            ("missing.toml", true, "absent"),
            ("missing.toml", false, "absent"),
        ];
        for (name, checked, want) in rows {
            let got = open_config(&dir.join(name), checked).unwrap();
            assert_eq!(kind(&got), want, "{name} checked={checked}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

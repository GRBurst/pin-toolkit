//! Opening a project root's `.pin-toolkit.toml` (D178, D178a; M-G's P §6.4
//! opener, MG.T0a): where the owner check applies the file is never read
//! through a symbolic link (the owner of a link's root-owned target would
//! pass, D182), and no root file blocks the run (a FIFO without writer).
//! A refused file is the project's config error (D520, MG.T0b). MG.T13
//! hardens the opener (D539, D595): no link in any component of a
//! checked path (`openat2`), no device node opened; [`verdict`] is the
//! one owner predicate (P §6.4).

use std::io;
#[cfg(unix)]
use std::os::fd::OwnedFd;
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
// build-up: MG.T15 (load_project combines the opener and the owner)
pub fn verdict(kind: EntryKind, owner: super::Owner) -> Verdict {
    match kind {
        EntryKind::Symlink => Verdict::Refuse(Refusal::Symlink),
        EntryKind::Other => Verdict::Refuse(Refusal::NotRegular),
        EntryKind::Regular if owner.trusted() => Verdict::Read,
        EntryKind::Regular => Verdict::Refuse(Refusal::NotOwned),
    }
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
/// owner check applies, `owner_checked` in `config`), through no symbolic
/// link in any component (D178a, D539, D595). The caller passes the
/// canonical path (MG.T15, T16: the root canonicalised once), so a link
/// in it was swapped in after the canonicalisation. The type is looked at
/// before the open, so a device node is never opened, and decided on the
/// open handle (`fstat`), so the file checked is the file read.
#[cfg(unix)]
pub fn open_config(path: &Path, checked: bool) -> io::Result<Opened> {
    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;
    let seen = if checked {
        std::fs::symlink_metadata(path)
    } else {
        std::fs::metadata(path)
    };
    match seen {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Opened::Absent),
        Err(e) => return Err(e),
        Ok(m) if m.file_type().is_symlink() => return Ok(Opened::Refused(Refusal::Symlink)),
        Ok(m) if !m.is_file() => return Ok(Opened::Refused(Refusal::NotRegular)),
        Ok(_) => {}
    }
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    let opened = if checked {
        open_no_symlinks(path, flags | OFlags::NOFOLLOW)
    } else {
        rustix::fs::open(path, flags, Mode::empty())
    };
    let file = match opened {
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

/// `path` opened through no symbolic link in any component: on Linux
/// `openat2` with `RESOLVE_NO_SYMLINKS` (D539); where the kernel lacks it
/// (ENOSYS before Linux 5.6, EPERM from a seccomp filter) and off Linux
/// [`open_canonical`].
#[cfg(unix)]
fn open_no_symlinks(path: &Path, flags: rustix::fs::OFlags) -> rustix::io::Result<OwnedFd> {
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{CWD, Mode, ResolveFlags, openat2};
        use rustix::io::Errno;
        match openat2(CWD, path, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS) {
            Err(Errno::NOSYS | Errno::PERM) => {}
            opened => return opened,
        }
    }
    open_canonical(path, flags)
}

/// `path` opened if its folder is its own canonical form (no link in it,
/// D595; `ELOOP` otherwise) and `flags` hold `O_NOFOLLOW` for the last
/// component: [`open_no_symlinks`] without `openat2`, open to the race
/// between the two steps that `openat2` closes.
#[cfg(unix)]
fn open_canonical(path: &Path, flags: rustix::fs::OFlags) -> rustix::io::Result<OwnedFd> {
    use rustix::io::Errno;
    let errno = |e: io::Error| Errno::from_io_error(&e).unwrap_or(Errno::IO);
    let full = std::path::absolute(path).map_err(errno)?;
    let folder = full.parent().unwrap_or(&full);
    if std::fs::canonicalize(folder).map_err(errno)? != folder {
        return Err(Errno::LOOP);
    }
    rustix::fs::open(path, flags, rustix::fs::Mode::empty())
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

    /// PT-G4's unit (P §6.4, D520): one predicate for every owner-checked
    /// file; only a regular file owned by the current user or root is read.
    #[test]
    fn owner_check() {
        use super::super::Owner;
        let kinds = [EntryKind::Regular, EntryKind::Symlink, EntryKind::Other];
        for kind in kinds {
            for owner in [Owner::CurrentUser, Owner::Root, Owner::Other] {
                let want = match (kind, owner) {
                    (EntryKind::Symlink, _) => Verdict::Refuse(Refusal::Symlink),
                    (EntryKind::Other, _) => Verdict::Refuse(Refusal::NotRegular),
                    (EntryKind::Regular, Owner::Other) => Verdict::Refuse(Refusal::NotOwned),
                    (EntryKind::Regular, _) => Verdict::Read,
                };
                assert_eq!(verdict(kind, owner), want, "{kind:?} {owner:?}");
            }
        }
    }

    /// D539, D595: a checked open follows no symbolic link in any
    /// component, so a folder swapped for a link after the caller
    /// canonicalised the path is refused; an unchecked open follows links.
    /// The fallback for kernels without `openat2` (ENOSYS, EPERM) refuses
    /// the same paths.
    #[test]
    fn open_config_refuses_symlinked_parent() {
        let dir = scratch("owner-parent").canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("G/sub")).unwrap();
        std::fs::write(dir.join("G/.pin-toolkit.toml"), "version = 1\n").unwrap();
        std::fs::write(dir.join("G/sub/.pin-toolkit.toml"), "version = 1\n").unwrap();
        std::os::unix::fs::symlink("G", dir.join("G2")).unwrap();
        std::os::unix::fs::symlink(".", dir.join("here")).unwrap();
        let rows = [
            ("G/.pin-toolkit.toml", true, "file"),
            ("G/sub/.pin-toolkit.toml", true, "file"),
            ("G2/.pin-toolkit.toml", true, "Symlink"),
            ("G2/sub/.pin-toolkit.toml", true, "Symlink"),
            ("here/G/.pin-toolkit.toml", true, "Symlink"),
            ("G2/.pin-toolkit.toml", false, "file"),
            ("G2/sub/.pin-toolkit.toml", false, "file"),
            ("G2/missing.toml", true, "absent"),
        ];
        for (name, checked, want) in rows {
            let got = open_config(&dir.join(name), checked).unwrap();
            assert_eq!(kind(&got), want, "{name} checked={checked}");
        }
        let fallback = |name: &str| {
            let flags = rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NOFOLLOW;
            match open_canonical(&dir.join(name), flags) {
                Ok(_) => "file",
                Err(rustix::io::Errno::LOOP) => "Symlink",
                Err(e) => panic!("{name}: {e}"),
            }
        };
        assert_eq!(fallback("G/sub/.pin-toolkit.toml"), "file");
        assert_eq!(fallback("G2/sub/.pin-toolkit.toml"), "Symlink");
        assert_eq!(fallback("here/G/.pin-toolkit.toml"), "Symlink");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D539 (review L4): the type is known before the open, so a device
    /// node is never opened; through a link, unchecked, it is no regular
    /// file; checked, the link itself is refused.
    #[test]
    fn open_config_prechecks_type() {
        let dir = scratch("owner-precheck");
        std::os::unix::fs::symlink("/dev/null", dir.join("null.toml")).unwrap();
        let rows = [
            (dir.join("null.toml"), false, "NotRegular"),
            (dir.join("null.toml"), true, "Symlink"),
            (PathBuf::from("/dev/null"), false, "NotRegular"),
            (PathBuf::from("/dev/null"), true, "NotRegular"),
        ];
        for (path, checked, want) in rows {
            let got = open_config(&path, checked).unwrap();
            assert_eq!(kind(&got), want, "{} checked={checked}", path.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

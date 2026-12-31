//! `ProjectFiles` over the filesystem (V §5.3; D357): the run files as the
//! pin-core file table holds them (never read here), other files read once on
//! demand, confined to the project root and capped.
#![cfg(unix)]

use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use ignore::{DirEntry, WalkBuilder};
use pin_core::files::{Globbed, ProjectFile, ProjectFiles, include_glob};
use pin_core::origin::FileId;
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;

use crate::ignore_files::{GlobalExcludes, IgnoreOpts, IgnoreSet, NotRead};

/// Reads of non-run files per `FsFiles` (D357).
const MAX_READ_FILES: usize = 1000;
/// Bytes of one non-run file.
const MAX_FILE_BYTES: u64 = 4 << 20;
/// Bytes of non-run text per `FsFiles` (review M2).
const MAX_TOTAL_BYTES: u64 = 64 << 20;
/// Entries of the `glob` walk, directories included (review M2).
const MAX_LISTED: usize = 200_000;

/// What a hostile repository may make `FsFiles` read (D357).
#[derive(Clone, Copy)]
struct Caps {
    files: usize,
    bytes: u64,
    total: u64,
    listed: usize,
}

const CAPS: Caps = Caps {
    files: MAX_READ_FILES,
    bytes: MAX_FILE_BYTES,
    total: MAX_TOTAL_BYTES,
    listed: MAX_LISTED,
};

/// Slots of the arena's first chunk; chunk `i` holds `CHUNK << i` slots.
const CHUNK: usize = 64;
/// Enough chunks for every `u32` id.
const CHUNKS: usize = 27;

/// The project's files on disk (D357): the run files exactly as the pin-core
/// file table holds them (ids = table indices, texts as read or as planned),
/// never read here; any other file is read once, on its first `get`.
pub(crate) struct FsFiles {
    root: PathBuf,
    run: Vec<ProjectFile>,
    /// rel and id → index in `run` (the first of a repeat, review L3).
    run_by_rel: HashMap<String, usize>,
    run_by_id: HashMap<FileId, usize>,
    /// `(dev, ino)` → run file (metadata only, never a read): one physical
    /// file has one id, hard links included (D291, review L4).
    run_inodes: HashMap<(u64, u64), usize>,
    /// The first id of a file read here: the file table's first free id,
    /// after every run file's id (review M2).
    base: u32,
    /// rel → arena slot of a file read here; the bytes read here.
    reads: Mutex<Reads>,
    arena: Arena,
    /// The `glob` listing, walked once, and whether it is complete (M-4).
    listing: OnceLock<(Vec<String>, bool)>,
    /// The ignore files that listing did not read (D381).
    not_read: OnceLock<Vec<NotRead>>,
    caps: Caps,
}

impl FsFiles {
    /// `first_free`: the pin-core file table's length. Run ids are global
    /// table indices (all projects), so a file read here never takes one.
    pub(crate) fn new(root: &Path, run: Vec<ProjectFile>, first_free: u32) -> io::Result<Self> {
        Self::with_caps(root, run, first_free, CAPS)
    }

    fn with_caps(
        root: &Path,
        run: Vec<ProjectFile>,
        first_free: u32,
        caps: Caps,
    ) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let inode = |(i, f): (usize, &ProjectFile)| {
            let m = std::fs::metadata(root.join(&f.rel)).ok()?;
            Some(((m.dev(), m.ino()), i))
        };
        let run_inodes = run.iter().enumerate().filter_map(inode).collect();
        let after_run = run.iter().map(|f| f.id.0 + 1).max().unwrap_or(0);
        let base = first_free.max(after_run);
        let (mut run_by_rel, mut run_by_id) = (HashMap::new(), HashMap::new());
        for (i, f) in run.iter().enumerate() {
            run_by_rel.entry(f.rel.clone()).or_insert(i);
            run_by_id.entry(f.id).or_insert(i);
        }
        Ok(Self {
            root,
            run,
            run_by_rel,
            run_by_id,
            run_inodes,
            base,
            reads: Mutex::default(),
            arena: Arena::default(),
            listing: OnceLock::new(),
            not_read: OnceLock::new(),
            caps,
        })
    }

    /// Whether `inner` (canonical, below the root) lies in `.git` or in a
    /// nested repository (a directory below the root holding a `.git`
    /// entry, review M1): GitLab cannot include it, and a runner's
    /// `.git/config` may hold the job token.
    fn in_other_repo(&self, inner: &Path) -> bool {
        let dirs = inner
            .ancestors()
            .skip(1)
            .filter(|d| !d.as_os_str().is_empty());
        inner.iter().any(|c| c.eq_ignore_ascii_case(".git"))
            || dirs
                .map(|d| self.root.join(d).join(".git"))
                .any(|g| g.symlink_metadata().is_ok())
    }

    /// The files below the root as GitLab sees them, sorted: walk.rs's walk
    /// (git ignores, hidden files kept, links kept as entries, not followed:
    /// GitLab's tree holds them, review L3) without `.ignore`
    /// files (not git semantics), `.git` and nested repositories (review
    /// M1), and `false` when incomplete (M-4, T45): an entry could not be
    /// read; or, with no files, the walk passed `caps.listed` entries,
    /// directories included (review M2, R-6). An unsafe `.gitignore`
    /// counts as absent and is recorded in `not_read` (D382).
    fn list(&self) -> (Vec<String>, bool) {
        let set = Arc::new(IgnoreSet::new(
            &self.root,
            IgnoreOpts {
                names: &[".gitignore"],
                git: true,
                ceiling: None,
                trusted: crate::config::git_dir_trusted,
                global: GlobalExcludes::FromGitConfig,
            },
        ));
        let keep = Arc::clone(&set);
        // Sequential and depth-first: `IgnoreSet` evicts by it (T26 M2).
        let walk = WalkBuilder::new(&self.root)
            .standard_filters(false)
            .filter_entry(move |e| {
                let skip = e.file_name().eq_ignore_ascii_case(".git") || nested_repo(e);
                let dir = e.file_type().is_some_and(|t| t.is_dir());
                !skip && !keep.ignored(e.path(), dir)
            })
            .build();
        let (files, complete) = self.walked(walk);
        let _ = self.not_read.set(set.not_read());
        (files, complete)
    }

    /// The files and links of `walk` as sorted rels, and whether complete.
    fn walked(&self, walk: ignore::Walk) -> (Vec<String>, bool) {
        let (mut files, mut complete) = (Vec::new(), true);
        for (n, entry) in walk.enumerate() {
            if n >= self.caps.listed {
                return (Vec::new(), false);
            }
            let Ok(e) = entry else {
                complete = false;
                continue;
            };
            if e.file_type().is_some_and(|t| t.is_file() || t.is_symlink()) {
                // A non-UTF-8 name is listed lossily: a glob may match it,
                // and `get` refuses it (review L3).
                let rel = e.path().strip_prefix(&self.root).ok();
                files.extend(rel.map(|r| r.to_string_lossy().into_owned()));
            }
        }
        files.sort();
        (files, complete)
    }

    /// The ignore files the `glob` listing did not read (D381): each counts
    /// as absent.
    pub(crate) fn not_read(&self) -> Vec<NotRead> {
        self.not_read.get().cloned().unwrap_or_default()
    }

    /// The text of the checked file `rel` within the byte caps, `total`
    /// counting the bytes read here; `None` = swapped since the check.
    fn read(&self, rel: &str, meta: &Metadata, total: &mut u64) -> Option<Text> {
        let caps = self.caps;
        let file = match open_checked(&self.root, rel, (meta.dev(), meta.ino())) {
            Ok(file) => file?,
            Err(e) => return Some(Err(e.to_string())),
        };
        Some(match read_capped(file, caps.bytes) {
            Ok(text) if *total + text.len() as u64 > caps.total => Err(format!(
                "more than {} read in one project",
                size(caps.total)
            )),
            Ok(text) => {
                *total += text.len() as u64;
                Ok(Arc::from(text))
            }
            Err(Capped::Over) => Err(format!("{rel} is larger than {}", size(caps.bytes))),
            Err(Capped::Io(e)) => Err(e.to_string()),
        })
    }
}

/// Whether `e` is a directory below the root that holds a `.git` entry.
fn nested_repo(e: &DirEntry) -> bool {
    let dir = e.depth() > 0 && e.file_type().is_some_and(|t| t.is_dir());
    dir && e.path().join(".git").symlink_metadata().is_ok()
}

/// A file's text or the reason it has none ([`ProjectFile::text`]).
type Text = Result<Arc<str>, String>;

/// rel → arena slot of each file read here; the bytes they hold.
#[derive(Default)]
struct Reads {
    slots: HashMap<String, usize>,
    total: u64,
}

impl ProjectFiles for FsFiles {
    fn run_files(&self) -> &[ProjectFile] {
        &self.run
    }

    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        if let Some(&i) = self.run_by_rel.get(rel) {
            return self.run.get(i);
        }
        let unclean =
            |seg: &str| matches!(seg, "" | "." | "..") || seg.eq_ignore_ascii_case(".git");
        if rel.split('/').any(unclean) {
            return None;
        }
        let mut reads = self.reads.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&k) = reads.slots.get(rel) {
            return self.arena.get(k);
        }
        let path = self.root.join(rel);
        // GitLab follows no symlink: a rel through a link is refused, so the
        // include is unfollowable (review L3, D357).
        if path.canonicalize().ok()? != path || self.in_other_repo(Path::new(rel)) {
            return None;
        }
        let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
        if let Some(&i) = self.run_inodes.get(&(meta.dev(), meta.ino())) {
            return self.run.get(i);
        }
        let reads = &mut *reads;
        let k = reads.slots.len();
        let text = if k < self.caps.files {
            self.read(rel, &meta, &mut reads.total)?
        } else {
            let files = self.caps.files;
            Err(format!("more than {files} files read in one project"))
        };
        let id = FileId(self.base.checked_add(u32::try_from(k).ok()?)?);
        reads.slots.insert(rel.to_owned(), k);
        let file = ProjectFile {
            id,
            rel: rel.to_owned(),
            display: rel.to_owned(),
            in_run: false,
            text,
            external: None,
        };
        Some(self.arena.put(k, file))
    }

    fn glob(&self, pattern: &str) -> Globbed {
        let Some(re) = include_glob(pattern) else {
            return Globbed::default();
        };
        let (listing, complete) = self.listing.get_or_init(|| self.list());
        let rels = listing.iter().filter(|rel| re.is_match(rel)).cloned();
        Globbed {
            rels: rels.collect(),
            scanned: listing.len(),
            incomplete: !complete,
        }
    }

    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        match id.0.checked_sub(self.base) {
            Some(k) => self.arena.get(k as usize),
            None => self.run_by_id.get(&id).and_then(|&i| self.run.get(i)),
        }
    }
}

/// Opens the checked regular file `rel` (clean segments) below `root` one
/// segment at a time, following no symlink on the way (review L1) and not
/// blocking, and accepts it only when its own metadata (fstat) is a regular
/// file with the checked `(dev, ino)`: `Ok(None)` = swapped between the
/// check and the open (review M2).
fn open_checked(root: &Path, rel: &str, expected: (u64, u64)) -> io::Result<Option<File>> {
    let (dirs, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let at_dir = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let Some(mut dir) = swapped(rustix::fs::open(root, at_dir, Mode::empty()))? else {
        return Ok(None);
    };
    for seg in dirs.split('/').filter(|seg| !seg.is_empty()) {
        let Some(next) = swapped(rustix::fs::openat(&dir, seg, at_dir, Mode::empty()))? else {
            return Ok(None);
        };
        dir = next;
    }
    let flags =
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let Some(fd) = swapped(rustix::fs::openat(&dir, name, flags, Mode::empty()))? else {
        return Ok(None);
    };
    let file = File::from(fd);
    let m = file.metadata()?;
    Ok((m.is_file() && (m.dev(), m.ino()) == expected).then_some(file))
}

/// `Ok(None)` for an open a swap explains: a link (`ELOOP`), a missing
/// entry, a file in place of a directory.
fn swapped(opened: rustix::io::Result<OwnedFd>) -> io::Result<Option<OwnedFd>> {
    match opened {
        Ok(fd) => Ok(Some(fd)),
        Err(Errno::LOOP | Errno::NOENT | Errno::NOTDIR) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Why [`read_capped`] gave no text.
enum Capped {
    Over,
    Io(io::Error),
}

/// The text of `r` when it holds at most `cap` bytes; never reads more than
/// `cap + 1` bytes, so a huge file is never loaded (review L10).
fn read_capped(r: impl Read, cap: u64) -> Result<String, Capped> {
    let mut bytes = Vec::new();
    let read = r.take(cap.saturating_add(1)).read_to_end(&mut bytes);
    read.map_err(Capped::Io)?;
    if bytes.len() as u64 > cap {
        return Err(Capped::Over);
    }
    // std's UTF-8 error, as the pin-core file table reports it.
    io::read_to_string(bytes.as_slice()).map_err(Capped::Io)
}

/// `n` bytes in a message: `4 MiB` for whole MiB, else `16 bytes`.
fn size(n: u64) -> String {
    match n >> 20 {
        mib if mib > 0 && n.is_multiple_of(1 << 20) => format!("{mib} MiB"),
        _ => format!("{n} bytes"),
    }
}

/// Append-only storage of the files read here: a stable `&ProjectFile` from
/// `&self` without `unsafe` (D357). A chunk is allocated on its first use.
struct Arena([OnceLock<Box<[OnceLock<ProjectFile>]>>; CHUNKS]);

impl Default for Arena {
    fn default() -> Self {
        Self([const { OnceLock::new() }; CHUNKS])
    }
}

impl Arena {
    /// The chunk and the offset of slot `k`.
    fn locate(k: usize) -> (usize, usize) {
        let i = (k / CHUNK + 1).ilog2() as usize;
        (i, k - CHUNK * ((1 << i) - 1))
    }

    fn put(&self, k: usize, file: ProjectFile) -> &ProjectFile {
        let (i, j) = Self::locate(k);
        let chunk = self.0[i].get_or_init(|| (0..CHUNK << i).map(|_| OnceLock::new()).collect());
        chunk[j].get_or_init(|| file)
    }

    fn get(&self, k: usize) -> Option<&ProjectFile> {
        let (i, j) = Self::locate(k);
        self.0.get(i)?.get()?.get(j)?.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project root `root/` holding `.git/` (else the ignore walk reads the
    /// host repository's `.gitignore`, review L11) in a fresh
    /// `$CARGO_MANIFEST_DIR/.tmp/fs-<name>-<pid>/`, which holds what lies
    /// outside the root and is removed when dropped.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root/.git")).unwrap();
        Scratch(dir.join("root"))
    }

    fn symlink(root: &Path, rel: &str, target: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, p).unwrap();
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// A run file as the pin-core table holds it.
    fn run_file(id: u32, rel: &str, text: &str) -> ProjectFile {
        ProjectFile {
            id: FileId(id),
            rel: rel.to_owned(),
            display: rel.to_owned(),
            in_run: true,
            text: Ok(Arc::from(text)),
            external: None,
        }
    }

    fn text(f: &ProjectFile) -> &str {
        f.text.as_deref().unwrap()
    }

    #[test]
    fn fs_never_reads_run_files() {
        let s = scratch("never-reads-run");
        write(&s.0, "a.yml", "on disk\n");
        let fs = FsFiles::new(&s.0, vec![run_file(0, "a.yml", "planned\n")], 0).unwrap();
        write(&s.0, "a.yml", "changed\n");
        let run = &fs.run_files()[0];
        assert_eq!((text(run), run.in_run), ("planned\n", true));
        let got = fs.get("a.yml").expect("the run file is served");
        assert!(std::ptr::eq(got, run), "get serves the run file itself");
        let by_id = fs.file(FileId(0)).expect("file(0) is the run file");
        assert!(std::ptr::eq(by_id, run), "file serves the run file itself");
    }

    #[test]
    fn fs_get_reads_once() {
        let s = scratch("get-reads-once");
        write(&s.0, "ci/c.yml", "one\n");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let first = fs.get("ci/c.yml").expect("ci/c.yml is served");
        assert_eq!((text(first), first.in_run), ("one\n", false));
        write(&s.0, "ci/c.yml", "two\n");
        let second = fs.get("ci/c.yml").unwrap();
        assert!(std::ptr::eq(first, second), "one file, one reference");
        assert_eq!(text(second), "one\n", "not re-read");
    }

    #[test]
    fn fs_get_missing_none() {
        let s = scratch("get-missing");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert!(fs.get("missing.yml").is_none());
        assert!(fs.get("ci/missing.yml").is_none());
    }

    #[test]
    fn fs_unreadable_is_err() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            println!("note: fs_unreadable_is_err skipped (root reads mode 000)");
            return;
        }
        let s = scratch("unreadable");
        write(&s.0, "u.yml", "secret\n");
        let mode = std::fs::Permissions::from_mode(0o000);
        std::fs::set_permissions(s.0.join("u.yml"), mode).unwrap();
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let f = fs.get("u.yml").expect("an unreadable file is an Err file");
        assert!(f.text.is_err(), "{:?}", f.text);
    }

    /// Run files are looked up by rel and by id in constant time (review L3).
    #[test]
    fn run_file_lookup_is_not_quadratic() {
        let s = scratch("lookup");
        let run: Vec<_> = (0..50_000u32)
            .map(|i| run_file(i, &format!("r{i}.yml"), ""))
            .collect();
        let fs = FsFiles::new(&s.0, run, 0).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = (0..50_000u32).all(|i| {
                let by_rel = fs.get(&format!("r{i}.yml")).map(|f| f.id);
                by_rel == Some(FileId(i)) && fs.file(FileId(i)).map(|f| f.id) == by_rel
            });
            tx.send(found)
        });
        let done = rx.recv_timeout(std::time::Duration::from_secs(1));
        assert_eq!(done, Ok(true), "50 000 lookups within 1 s");
    }

    /// Two run files with the table's ids and two files read here.
    fn four(s: &Scratch) -> FsFiles {
        for rel in ["a.yml", "b.yml", "c.yml", "d/e.yml"] {
            write(&s.0, rel, rel);
        }
        let run = vec![run_file(0, "a.yml", "a"), run_file(1, "b.yml", "b")];
        FsFiles::new(&s.0, run, 0).unwrap()
    }

    #[test]
    fn fs_ids_unique() {
        let s = scratch("ids-unique");
        let fs = four(&s);
        let ids: std::collections::BTreeSet<FileId> = ["a.yml", "b.yml", "c.yml", "d/e.yml"]
            .iter()
            .map(|rel| fs.get(rel).expect(rel).id)
            .collect();
        assert_eq!(ids.len(), 4, "{ids:?}");
    }

    #[test]
    fn fs_file_by_id() {
        let s = scratch("file-by-id");
        let fs = four(&s);
        let got: Vec<&ProjectFile> = ["c.yml", "d/e.yml"]
            .iter()
            .filter_map(|r| fs.get(r))
            .collect();
        assert_eq!(got.len(), 2, "both files are served");
        for f in fs.run_files().iter().chain(got) {
            let same = fs.file(f.id).is_some_and(|g| std::ptr::eq(g, f));
            assert!(same, "file({:?}) is {}", f.id, f.rel);
        }
        assert!(fs.file(FileId(4)).is_none(), "an id never given out");
        assert!(fs.file(FileId(99)).is_none(), "an id never given out");
    }

    /// Run ids are global file-table indices (all projects): a file read
    /// here gets an id from the table's first free one (review M2).
    #[test]
    fn fs_ids_from_first_free() {
        let s = scratch("ids-first-free");
        write(&s.0, "c.yml", "c");
        let run = vec![run_file(3, "a.yml", "a"), run_file(4, "b.yml", "b")];
        let fs = FsFiles::new(&s.0, run, 7).unwrap();
        assert_eq!(fs.get("c.yml").map(|f| f.id), Some(FileId(7)));
        assert!(fs.file(FileId(5)).is_none(), "another project's run file");
        let fs = FsFiles::new(&s.0, vec![run_file(9, "a.yml", "a")], 7).unwrap();
        assert_eq!(
            fs.get("c.yml").map(|f| f.id),
            Some(FileId(10)),
            "after run ids"
        );
    }

    #[test]
    fn fs_refuses_dotdot() {
        let s = scratch("refuses-dotdot");
        write(&s.0, "a.yml", "a");
        write(&s.0, "ci/c.yml", "c");
        write(&s.0, "../outside.yml", "secret");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        for rel in ["../outside.yml", "ci/../a.yml", "ci/../../outside.yml"] {
            assert!(fs.get(rel).is_none(), "{rel}");
        }
        for rel in ["./a.yml", "ci/./c.yml", "ci//c.yml", "", "ci/"] {
            assert!(fs.get(rel).is_none(), "{rel:?}");
        }
        assert!(fs.get("ci/c.yml").is_some(), "a clean rel is served");
    }

    #[test]
    fn fs_refuses_absolute() {
        let s = scratch("refuses-absolute");
        write(&s.0, "a.yml", "a");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let abs = s.0.canonicalize().unwrap().join("a.yml");
        assert!(fs.get(abs.to_str().unwrap()).is_none(), "{abs:?}");
        assert!(fs.get("/a.yml").is_none());
    }

    #[test]
    fn fs_refuses_symlink_out() {
        let s = scratch("refuses-symlink-out");
        write(&s.0, "../outside.yml", "secret");
        symlink(&s.0, "ci/x.yml", "../../outside.yml");
        symlink(&s.0, "up", "..");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert!(fs.get("ci/x.yml").is_none(), "a file link out of the root");
        assert!(fs.get("up/outside.yml").is_none(), "a directory link out");
    }

    /// GitLab does not follow symlinks in includes (review L3, D357).
    #[test]
    fn fs_refuses_symlink_in() {
        let s = scratch("refuses-symlink-in");
        write(&s.0, "a.yml", "inside\n");
        write(&s.0, "real/b.yml", "inside\n");
        symlink(&s.0, "ci/l.yml", "../a.yml");
        symlink(&s.0, "dir", "real");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert!(fs.get("ci/l.yml").is_none(), "a file link in the root");
        assert!(fs.get("dir/b.yml").is_none(), "a directory link");
        assert!(fs.get("real/b.yml").is_some(), "the target itself");
    }

    #[test]
    fn fs_refuses_dot_git() {
        let s = scratch("refuses-dot-git");
        write(
            &s.0,
            ".git/config",
            "url = https://gitlab-ci-token:secret@x",
        );
        symlink(&s.0, "ci/c.yml", "../.git/config");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert!(fs.get(".git/config").is_none(), ".git/config");
        assert!(fs.get("ci/c.yml").is_none(), "a link into .git");
    }

    #[test]
    fn fs_refuses_nested_repo() {
        let s = scratch("refuses-nested-repo");
        write(&s.0, "sub/.git/HEAD", "ref: refs/heads/main");
        write(&s.0, "sub/ci.yml", "x");
        write(&s.0, "sub/deep/ci.yml", "x");
        write(&s.0, "wt/.git", "gitdir: ../elsewhere");
        write(&s.0, "wt/ci.yml", "x");
        write(&s.0, "ok/ci.yml", "x");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        for rel in ["sub/ci.yml", "sub/deep/ci.yml", "wt/ci.yml"] {
            assert!(fs.get(rel).is_none(), "{rel} is in a nested repository");
        }
        assert!(fs.get("ok/ci.yml").is_some(), "a plain directory");
    }

    #[test]
    fn fs_symlink_to_run_file_refused() {
        let s = scratch("symlink-to-run-file");
        write(&s.0, "a.yml", "on disk\n");
        symlink(&s.0, "alias.yml", "a.yml");
        let fs = FsFiles::new(&s.0, vec![run_file(0, "a.yml", "planned\n")], 0).unwrap();
        assert!(fs.get("alias.yml").is_none(), "review L3");
    }

    /// The table merges hard links (D291): one physical file, one id
    /// (review L4).
    #[test]
    fn fs_hard_link_to_run_file_is_run_file() {
        let s = scratch("hard-link-to-run-file");
        write(&s.0, "a.yml", "on disk\n");
        std::fs::hard_link(s.0.join("a.yml"), s.0.join("h.yml")).unwrap();
        let fs = FsFiles::new(&s.0, vec![run_file(0, "a.yml", "planned\n")], 0).unwrap();
        let f = fs.get("h.yml").expect("the hard link is served");
        assert!(std::ptr::eq(f, &fs.run_files()[0]), "{f:?}");
    }

    /// `get(rel)` in a thread: `None` when it returns within a second
    /// (a blocking open fails the test instead of hanging it, review L10).
    fn get_within_1s(fs: FsFiles, rel: &'static str) -> Option<bool> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(fs.get(rel).is_some()));
        rx.recv_timeout(std::time::Duration::from_secs(1)).ok()
    }

    fn mkfifo(path: &Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo {path:?}");
    }

    fn dev_ino(path: &Path) -> (u64, u64) {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(path).unwrap();
        (m.dev(), m.ino())
    }

    #[test]
    fn fs_refuses_fifo() {
        let s = scratch("refuses-fifo");
        mkfifo(&s.0.join("p.yml"));
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(get_within_1s(fs, "p.yml"), Some(false), "returned, None");
    }

    #[test]
    fn fs_refuses_dir() {
        let s = scratch("refuses-dir");
        write(&s.0, "ci/c.yml", "c");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert!(fs.get("ci").is_none(), "a directory");
    }

    #[test]
    fn fs_swap_refused() {
        let s = scratch("swap-refused");
        write(&s.0, "a.yml", "a");
        write(&s.0, "b.yml", "b");
        let (a, b) = (s.0.join("a.yml"), s.0.join("b.yml"));
        assert!(
            open_checked(&s.0, "a.yml", dev_ino(&a)).unwrap().is_some(),
            "the checked file"
        );
        assert!(
            open_checked(&s.0, "a.yml", dev_ino(&b)).unwrap().is_none(),
            "another file"
        );
    }

    /// A directory on the way swapped to a link after the check is not
    /// followed: the open goes one segment at a time (review L1).
    #[test]
    fn open_beneath_refuses_symlinked_dir() {
        let s = scratch("open-beneath");
        let out = s.0.parent().unwrap().join("out");
        write(&out, "x.yml", "outside");
        std::os::unix::fs::symlink(&out, s.0.join("sub")).unwrap();
        let target = dev_ino(&out.join("x.yml"));
        assert!(open_checked(&s.0, "sub/x.yml", target).unwrap().is_none());
        write(&s.0, "d/e/x.yml", "inside");
        let inside = dev_ino(&s.0.join("d/e/x.yml"));
        assert!(open_checked(&s.0, "d/e/x.yml", inside).unwrap().is_some());
    }

    #[test]
    fn fs_open_flags_effective() {
        let s = scratch("open-flags");
        write(&s.0, "a.yml", "a");
        symlink(&s.0, "l.yml", "a.yml");
        let target = dev_ino(&s.0.join("a.yml"));
        let link = open_checked(&s.0, "l.yml", target).unwrap();
        assert!(link.is_none(), "O_NOFOLLOW: the link is not followed");
        let fifo = s.0.join("p.yml");
        mkfifo(&fifo);
        let expected = dev_ino(&fifo);
        let (tx, rx) = std::sync::mpsc::channel();
        let root = s.0.clone();
        let open = move || open_checked(&root, "p.yml", expected).ok().flatten();
        std::thread::spawn(move || tx.send(open().is_some()));
        let opened = rx.recv_timeout(std::time::Duration::from_secs(1)).ok();
        assert_eq!(opened, Some(false), "O_NONBLOCK: returned at once, refused");
    }

    fn err(f: &ProjectFile) -> &str {
        f.text.as_ref().unwrap_err()
    }

    const SIXTEEN: &str = "sixteen  bytes.\n";

    #[test]
    fn fs_read_cap() {
        let s = scratch("read-cap");
        for rel in ["a.yml", "c.yml", "d.yml"] {
            write(&s.0, rel, SIXTEEN);
        }
        write(&s.0, "big.yml", "seventeen bytes.\n");
        let caps = Caps {
            files: 3,
            bytes: 16,
            ..CAPS
        };
        let run = vec![run_file(0, "r.yml", "run\n")];
        let fs = FsFiles::with_caps(&s.0, run, 0, caps).unwrap();
        assert!(fs.get("r.yml").is_some() && fs.get("no.yml").is_none());
        assert_eq!(text(fs.get("a.yml").unwrap()), SIXTEEN, "at the byte cap");
        let big = fs.get("big.yml").unwrap();
        assert_eq!(err(big), "big.yml is larger than 16 bytes");
        assert_eq!(text(fs.get("c.yml").unwrap()), SIXTEEN, "the third read");
        let fourth = fs.get("d.yml").expect("past the cap: Some with Err");
        assert_eq!(err(fourth), "more than 3 files read in one project");
        assert_eq!(text(fs.get("a.yml").unwrap()), SIXTEEN, "cached, no read");
    }

    #[test]
    fn fs_total_cap() {
        let s = scratch("total-cap");
        for rel in ["a.yml", "b.yml", "c.yml"] {
            write(&s.0, rel, SIXTEEN);
        }
        let caps = Caps { total: 40, ..CAPS };
        let fs = FsFiles::with_caps(&s.0, Vec::new(), 0, caps).unwrap();
        assert_eq!(text(fs.get("a.yml").unwrap()), SIXTEEN);
        assert_eq!(text(fs.get("b.yml").unwrap()), SIXTEEN);
        let third = fs.get("c.yml").unwrap();
        assert_eq!(err(third), "more than 40 bytes read in one project");
    }

    #[test]
    fn fs_caps_default() {
        let s = scratch("caps-default");
        let caps = FsFiles::new(&s.0, Vec::new(), 0).unwrap().caps;
        let texts = (caps.files, size(caps.bytes), size(caps.total));
        assert_eq!(texts, (1000, "4 MiB".into(), "64 MiB".into()));
    }

    /// A reader that counts the bytes it returns and panics past
    /// `17 + 8192`, so an unbounded read fails at once instead of looping.
    struct Counting<R>(R, usize);

    impl<R: Read> Read for Counting<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1 += n;
            assert!(self.1 <= 17 + 8192, "read past cap");
            Ok(n)
        }
    }

    #[test]
    fn read_capped_never_reads_past_cap() {
        let mut r = Counting(io::repeat(b'a'), 0);
        assert!(matches!(read_capped(&mut r, 16), Err(Capped::Over)));
        assert!(r.1 <= 17, "returned {} bytes", r.1);
        let exact = read_capped(&b"sixteen  bytes.\n"[..], 16);
        assert_eq!(exact.ok().as_deref(), Some(SIXTEEN), "at the cap");
    }

    #[test]
    fn fs_glob_sorted_skips_gitignored() {
        let s = scratch("glob-gitignored");
        for rel in ["z.yml", "a.yml", "ci/b.yml", ".h.yml", "ign.yml"] {
            write(&s.0, rel, "x");
        }
        write(&s.0, ".gitignore", "ign.yml\n");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let want = [".h.yml", "a.yml", "ci/b.yml", "z.yml"];
        assert_eq!(fs.glob("**/*.yml").rels, want, "sorted, hidden kept");
    }

    /// A glob lists what GitLab's tree holds: a symlink (GitLab reads its
    /// target path, not the file) and a non-UTF-8 name, which `get` then
    /// refuses: the include is unfollowable (review L3).
    #[test]
    fn fs_glob_keeps_symlinks_and_non_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let s = scratch("glob-symlinks");
        write(&s.0, "ci/a.yml", "x");
        symlink(&s.0, "ci/l.yml", "a.yml");
        let name = std::ffi::OsStr::from_bytes(b"\xff.yml");
        // APFS refuses a name that is not UTF-8, so macOS has none to list.
        let non_utf8 = cfg!(not(target_vendor = "apple"));
        if non_utf8 {
            std::fs::write(s.0.join("ci").join(name), "x").unwrap();
        }
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let mut want = vec!["ci/a.yml", "ci/l.yml"];
        want.extend(non_utf8.then_some("ci/\u{FFFD}.yml"));
        assert_eq!(fs.glob("ci/*.yml").rels, want);
        assert!(fs.get("ci/l.yml").is_none());
        assert!(fs.get("ci/\u{FFFD}.yml").is_none());
    }

    #[test]
    fn fs_glob_star_stays_in_dir() {
        let s = scratch("glob-star");
        write(&s.0, "ci/a.yml", "x");
        write(&s.0, "ci/d/e.yml", "x");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(fs.glob("ci/*.yml").rels, ["ci/a.yml"]);
    }

    #[test]
    fn fs_glob_double_star() {
        let s = scratch("glob-double-star");
        for rel in ["ci/a.yml", "ci/d/e.yml", "ci/d/f/g.yml", "other/x.yml"] {
            write(&s.0, rel, "x");
        }
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        let want = ["ci/a.yml", "ci/d/e.yml", "ci/d/f/g.yml"];
        assert_eq!(fs.glob("ci/**/*.yml").rels, want);
        assert_eq!(fs.glob("ci/**").rels, want);
    }

    #[test]
    fn fs_glob_lists_once() {
        let s = scratch("glob-lists-once");
        write(&s.0, "a.yml", "x");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(fs.glob("*.yml").rels, ["a.yml"]);
        write(&s.0, "b.yml", "x");
        assert_eq!(fs.glob("*.yml").rels, ["a.yml"], "the first listing");
    }

    #[test]
    fn fs_glob_skips_nested_repo() {
        let s = scratch("glob-nested-repo");
        write(&s.0, ".git/c.yml", "x");
        write(&s.0, "sub/.git/HEAD", "ref: refs/heads/main");
        write(&s.0, "sub/x.yml", "x");
        write(&s.0, "wt/.git", "gitdir: ../elsewhere");
        write(&s.0, "wt/y.yml", "x");
        write(&s.0, "ok/z.yml", "x");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(fs.glob("**/*.yml").rels, ["ok/z.yml"]);
    }

    #[test]
    fn fs_glob_ignores_dot_ignore() {
        let s = scratch("glob-dot-ignore");
        write(&s.0, "x.yml", "x");
        write(&s.0, ".ignore", "x.yml\n");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(fs.glob("*.yml").rels, ["x.yml"], "git semantics only");
    }

    #[test]
    fn fs_glob_truncated_matches_nothing() {
        let s = scratch("glob-truncated");
        write(&s.0, "a/x.yml", "x");
        write(&s.0, "b/y.yml", "x");
        let fs = FsFiles::new(&s.0, Vec::new(), 0).unwrap();
        assert_eq!(fs.glob("**/*.yml").rels, ["a/x.yml", "b/y.yml"]);
        let caps = Caps { listed: 2, ..CAPS };
        let fs = FsFiles::with_caps(&s.0, Vec::new(), 0, caps).unwrap();
        assert!(
            fs.glob("**/*.yml").rels.is_empty(),
            "two files, more entries"
        );
    }

    /// M-4 (T45): an unreadable directory makes the listing incomplete; the
    /// cap too.
    #[test]
    fn fs_glob_reports_incomplete() {
        use std::os::unix::fs::PermissionsExt;
        let s = scratch("glob-incomplete");
        write(&s.0, "a.yml", "x");
        write(&s.0, "locked/b.yml", "x");
        let locked = s.0.join("locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let readable = std::fs::read_dir(&locked).is_ok(); // root reads it anyway
        let got = FsFiles::new(&s.0, Vec::new(), 0).unwrap().glob("**/*.yml");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(readable || got.incomplete, "{got:?}");
        let caps = Caps { listed: 2, ..CAPS };
        let fs = FsFiles::with_caps(&s.0, Vec::new(), 0, caps).unwrap();
        assert!(fs.glob("**/*.yml").incomplete, "the cap");
        assert!(
            !FsFiles::new(&s.0, Vec::new(), 0)
                .unwrap()
                .glob("*.yml")
                .incomplete
        );
    }

    /// `glob("**/*.yml")` on its own thread (a blocking read fails the test
    /// instead of hanging it): the rels, whether incomplete, the files not
    /// read.
    fn globbed_within_5s(fs: FsFiles) -> (Vec<String>, bool, Vec<NotRead>) {
        crate::ignore_files::oracle::within_5s(move || {
            let got = fs.glob("**/*.yml");
            (got.rels, got.incomplete, fs.not_read())
        })
    }

    /// D382 (R-6): an ignore file that is a FIFO, a link or larger than
    /// 1 MiB is not read: it counts as absent, the listing stays complete
    /// and `not_read()` names it.
    #[test]
    fn fs_glob_reads_around_unsafe_gitignore() {
        for (at, n) in [("", 0), ("sub/", 0), ("", 1), ("sub/", 1), ("sub/", 2)] {
            let s = scratch(&format!("glob-unsafe-ignore-{n}-{}", at.len()));
            write(&s.0, "a.yml", "x");
            write(&s.0, "sub/x.yml", "x");
            write(&s.0, "pats", "x.yml\n");
            let gi = s.0.canonicalize().unwrap().join(at).join(".gitignore");
            let reason = match n {
                0 => {
                    mkfifo(&gi);
                    "not a regular file"
                }
                1 => {
                    std::os::unix::fs::symlink(s.0.join("pats"), &gi).unwrap();
                    "a symbolic link"
                }
                _ => {
                    std::fs::write(&gi, "# ".repeat(1 << 19) + "\nx.yml\n").unwrap();
                    "larger than 1 MiB"
                }
            };
            let got = globbed_within_5s(FsFiles::new(&s.0, Vec::new(), 0).unwrap());
            let not_read = vec![NotRead {
                path: gi.clone(),
                reason,
            }];
            let want = (
                vec!["a.yml".to_string(), "sub/x.yml".into()],
                false,
                not_read,
            );
            assert_eq!(got, want, "{gi:?}");
        }
        // The walk reads the ignore files up to the git root too.
        let s = scratch("glob-unsafe-ignore-up");
        write(&s.0, "sub/x.yml", "x");
        let gi = s.0.canonicalize().unwrap().join(".gitignore");
        mkfifo(&gi);
        let got = globbed_within_5s(FsFiles::new(&s.0.join("sub"), Vec::new(), 0).unwrap());
        let not_read = vec![NotRead {
            path: gi,
            reason: "not a regular file",
        }];
        assert_eq!(got, (vec!["x.yml".to_string()], false, not_read));
    }

    /// Guard (R-6): past `caps.listed` entries the listing is empty and
    /// incomplete.
    #[test]
    fn fs_glob_listing_cap_marks_incomplete() {
        let s = scratch("glob-listing-cap");
        for k in 0..5 {
            write(&s.0, &format!("f{k}.yml"), "x");
        }
        let caps = Caps { listed: 3, ..CAPS };
        let fs = FsFiles::with_caps(&s.0, Vec::new(), 0, caps).unwrap();
        let got = fs.glob("*.yml");
        assert!(got.rels.is_empty() && got.incomplete, "{got:?}");
    }

    /// Guard (M-4): an unreadable directory makes the listing incomplete;
    /// the other files are listed.
    #[test]
    fn fs_glob_unreadable_dir_marks_incomplete() {
        use std::os::unix::fs::PermissionsExt;
        let s = scratch("glob-unreadable-dir");
        write(&s.0, "a.yml", "x");
        write(&s.0, "locked/b.yml", "x");
        let locked = s.0.join("locked");
        let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m));
        mode(0o000).unwrap();
        let readable = std::fs::read_dir(&locked).is_ok(); // root reads it anyway
        let got = FsFiles::new(&s.0, Vec::new(), 0).unwrap().glob("**/*.yml");
        mode(0o755).unwrap();
        assert!(readable || got.incomplete, "{got:?}");
        assert_eq!(got.rels.first().map(String::as_str), Some("a.yml"));
    }

    /// Guard (plan review M2): on every §G.2 tree walked with git ignores
    /// and without a `.ignore` file, `list()` lists what the crate's walk
    /// listed with `list()`'s options at `$B`.
    #[test]
    fn fs_glob_oracle_trees() {
        use crate::ignore_files::oracle;
        let dot_ignore = |t: &&oracle::Tree| {
            t.entries
                .iter()
                .any(|(e, _)| e.ends_with("/.ignore") || *e == ".ignore")
        };
        for t in oracle::trees().iter().filter(|t| !dot_ignore(t)) {
            let fs = FsFiles::new(&oracle::build(t), Vec::new(), 0).unwrap();
            let (rels, complete) = fs.list();
            assert_eq!(rels, crate_list(&fs.root), "tree ({})", t.n);
            assert!(complete && fs.not_read().is_empty(), "tree ({})", t.n);
        }
    }

    /// The rels `list()` listed below `root` at `$B` (the crate's walk).
    fn crate_list(root: &Path) -> Vec<String> {
        let walk = WalkBuilder::new(root)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .hidden(false)
            .ignore(false)
            .filter_entry(|e| !e.file_name().eq_ignore_ascii_case(".git") && !nested_repo(e))
            .build();
        let listed = walk.filter_map(Result::ok);
        let files = listed.filter(|e| e.file_type().is_some_and(|t| t.is_file() || t.is_symlink()));
        let rel = |e: DirEntry| {
            e.path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        let mut rels: Vec<String> = files.map(rel).collect();
        rels.sort();
        rels
    }

    /// The contract (D358) over one scratch root: each build writes the
    /// entries (ignored ones named by `.gitignore`) and a fresh `FsFiles`
    /// gets the run entries as the file table holds them (ids = indices).
    #[test]
    fn fs_files_contract() {
        let s = scratch("files-contract");
        pin_core::test_support::files_contract(|entries| {
            let mut gitignore = String::new();
            for e in entries {
                write(&s.0, e.rel, e.text);
                if e.ignored {
                    gitignore += &format!("{}\n", e.rel);
                }
            }
            write(&s.0, ".gitignore", &gitignore);
            let run = entries.iter().filter(|e| e.run).enumerate();
            let run = run
                .map(|(i, e)| run_file(i as u32, e.rel, e.text))
                .collect();
            FsFiles::new(&s.0, run, 0).unwrap()
        });
    }

    #[test]
    fn fs_files_is_sync() {
        fn assert_sync<T: Sync>() {}
        assert_sync::<FsFiles>();
    }

    fn repo_file(k: usize) -> ProjectFile {
        ProjectFile {
            id: FileId(k as u32),
            rel: format!("f{k}.yml"),
            display: format!("f{k}.yml"),
            in_run: false,
            text: Err(String::new()),
            external: None,
        }
    }

    #[test]
    fn arena_locate_chunk_bounds() {
        let cases = [(0, (0, 0)), (63, (0, 63)), (64, (1, 0)), (191, (1, 127))];
        for (k, want) in cases.into_iter().chain([(192, (2, 0)), (447, (2, 255))]) {
            assert_eq!(Arena::locate(k), want, "slot {k}");
        }
        let (last, _) = Arena::locate(u32::MAX as usize);
        assert!(last < CHUNKS, "every u32 id has a chunk: {last}");
    }

    #[test]
    fn arena_refs_are_stable() {
        let arena = Arena::default();
        let refs: Vec<&ProjectFile> = (0..300).map(|k| arena.put(k, repo_file(k))).collect();
        for (k, f) in refs.into_iter().enumerate() {
            assert_eq!(f.id, FileId(k as u32), "slot {k}");
            let same = arena.get(k).is_some_and(|g| std::ptr::eq(g, f));
            assert!(same, "get({k}) is the file put there");
        }
        assert!(arena.get(300).is_none(), "an unset slot");
        assert!(arena.get(100_000).is_none(), "a chunk never used");
    }
}

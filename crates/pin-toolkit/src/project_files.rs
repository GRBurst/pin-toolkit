//! `ProjectFiles` over the filesystem (V §5.3; D357): the run files as the
//! pin-core file table holds them (never read here), other files read once on
//! demand, confined to the project root and capped.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2

use std::io;
use std::path::Path;
use std::sync::OnceLock;

use pin_core::files::{ProjectFile, ProjectFiles};
use pin_core::origin::FileId;

/// Slots of the arena's first chunk; chunk `i` holds `CHUNK << i` slots.
const CHUNK: usize = 64;
/// Enough chunks for every `u32` id.
const CHUNKS: usize = 27;

/// The project's files on disk (D357): the run files exactly as the pin-core
/// file table holds them (ids = table indices, texts as read or as planned),
/// never read here; any other file is read once, on its first `get`.
pub(crate) struct FsFiles {
    run: Vec<ProjectFile>,
    /// The first id of a file read here: after every run file's id.
    base: u32,
    arena: Arena,
}

impl FsFiles {
    pub(crate) fn new(_root: &Path, run: Vec<ProjectFile>) -> io::Result<Self> {
        let base = run.iter().map(|f| f.id.0 + 1).max().unwrap_or(0);
        Ok(Self {
            run,
            base,
            arena: Arena::default(),
        })
    }
}

impl ProjectFiles for FsFiles {
    fn run_files(&self) -> &[ProjectFile] {
        &self.run
    }

    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        self.run.iter().find(|f| f.rel == rel)
    }

    fn glob(&self, _pattern: &str) -> Vec<String> {
        Vec::new()
    }

    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        match id.0.checked_sub(self.base) {
            Some(k) => self.arena.get(k as usize),
            None => self.run.iter().find(|f| f.id == id),
        }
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
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/fs-<name>-<pid>/` holding `.git/`
    /// (else the ignore walk reads the host repository's `.gitignore`, review
    /// L11), removed when dropped.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        Scratch(dir)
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
        }
    }

    fn text(f: &ProjectFile) -> &str {
        f.text.as_deref().unwrap()
    }

    #[test]
    fn fs_never_reads_run_files() {
        let s = scratch("never-reads-run");
        write(&s.0, "a.yml", "on disk\n");
        let fs = FsFiles::new(&s.0, vec![run_file(0, "a.yml", "planned\n")]).unwrap();
        write(&s.0, "a.yml", "changed\n");
        let run = &fs.run_files()[0];
        assert_eq!((text(run), run.in_run), ("planned\n", true));
        let got = fs.get("a.yml").expect("the run file is served");
        assert!(std::ptr::eq(got, run), "get serves the run file itself");
        let by_id = fs.file(FileId(0)).expect("file(0) is the run file");
        assert!(std::ptr::eq(by_id, run), "file serves the run file itself");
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

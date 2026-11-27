//! `ProjectFiles` over the filesystem (V §5.3; D357): the run files as the
//! pin-core file table holds them (never read here), other files read once on
//! demand, confined to the project root and capped.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2

use std::sync::OnceLock;

use pin_core::files::ProjectFile;

/// Slots of the arena's first chunk; chunk `i` holds `CHUNK << i` slots.
const CHUNK: usize = 64;
/// Enough chunks for every `u32` id.
const CHUNKS: usize = 27;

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
    use pin_core::origin::FileId;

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

//! Git repositories for tests (D659): built in process with `gix`, never by
//! a `git` binary, and without the user's git config. Ids are 40-hex text;
//! no type here names the git library (D642). Refs and config are written as
//! files, so a test can also write what git would refuse.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gix::objs::Write;

/// What a tree entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    File,
    Exec,
    Link,
    Submodule,
    Tree,
}

impl Mode {
    fn octal(self) -> &'static str {
        match self {
            Mode::File => "100644",
            Mode::Exec => "100755",
            Mode::Link => "120000",
            Mode::Submodule => "160000",
            Mode::Tree => "40000",
        }
    }
}

/// Author, committer and tagger.
const WHO: &str = "Test <test@example.com>";

/// A checkout under construction.
pub struct Repo {
    repo: gix::Repository,
    root: PathBuf,
    /// Commits made: each gets its own time, so no two share an id.
    commits: Cell<u32>,
}

impl Repo {
    /// An empty checkout at `dir` (an absolute path; made if missing).
    pub fn init(dir: &Path) -> Repo {
        // Not compressed: a test's large objects cost seconds.
        let options = gix::open::Options::isolated().config_overrides(["core.looseCompression=0"]);
        let kind = gix::create::Kind::WithWorktree;
        let made = gix::ThreadSafeRepository::init_opts(dir, kind, Default::default(), options);
        Repo {
            repo: made.unwrap().to_thread_local(),
            root: dir.to_owned(),
            commits: Cell::new(0),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn git_dir(&self) -> PathBuf {
        self.root.join(".git")
    }

    /// An object of `kind` (`blob`, `tree`, `commit`, `tag`) with these bytes,
    /// valid or not, of any size. Its id.
    pub fn raw_object(&self, kind: &str, bytes: &[u8]) -> String {
        let kind = gix::objs::Kind::from_bytes(kind.as_bytes()).unwrap();
        self.repo
            .objects
            .write_buf(kind, bytes)
            .unwrap()
            .to_string()
    }

    pub fn blob(&self, bytes: impl AsRef<[u8]>) -> String {
        self.raw_object("blob", bytes.as_ref())
    }

    /// The tree of these `(path, mode, id)`; a path with `/` makes the trees
    /// above it.
    pub fn tree(&self, entries: &[(&str, Mode, &str)]) -> String {
        // git's order: a tree sorts as if its name ended in `/`.
        let mut rows = BTreeMap::new();
        let mut below: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &(path, mode, id) in entries {
            if let Some((dir, rest)) = path.split_once('/') {
                below.entry(dir).or_default().push((rest, mode, id));
            } else if mode == Mode::Tree {
                rows.insert(format!("{path}/"), (mode, id.to_owned()));
            } else {
                rows.insert(path.to_owned(), (mode, id.to_owned()));
            }
        }
        for (dir, entries) in below {
            rows.insert(format!("{dir}/"), (Mode::Tree, self.tree(&entries)));
        }
        let mut bytes = Vec::new();
        for (name, (mode, id)) in rows {
            let name = name.trim_end_matches('/');
            bytes.extend(format!("{} {name}\0", mode.octal()).bytes());
            bytes.extend(object_id(&id).as_bytes());
        }
        self.raw_object("tree", &bytes)
    }

    /// A commit of `tree`, without a ref.
    pub fn commit_tree(&self, tree: &str) -> String {
        let n = self.commits.replace(self.commits.get() + 1);
        let who = format!("{WHO} {} +0000", 1_700_000_000 + n);
        let text = format!("tree {tree}\nauthor {who}\ncommitter {who}\n\nc{n}\n");
        self.raw_object("commit", text.as_bytes())
    }

    /// A commit of these `(path, text)` files, without a ref.
    pub fn commit(&self, files: &[(&str, &str)]) -> String {
        let blobs = files.iter().map(|(path, text)| (path, self.blob(text)));
        let blobs: Vec<_> = blobs.collect();
        let entries = blobs.iter().map(|(path, id)| (**path, Mode::File, &**id));
        self.commit_tree(&self.tree(&entries.collect::<Vec<_>>()))
    }

    /// The file of the ref `name` (`refs/…`, `HEAD`) with this content.
    pub fn ref_file(&self, name: &str, content: &str) {
        write(&self.git_dir().join(name), content);
    }

    /// The symbolic ref `name` -> `target`, both full names.
    pub fn symref(&self, name: &str, target: &str) {
        self.ref_file(name, &format!("ref: {target}\n"));
    }

    /// The lightweight tag `name` at any object.
    pub fn tag(&self, name: &str, target: &str) {
        self.ref_file(&format!("refs/tags/{name}"), &format!("{target}\n"));
    }

    /// The annotated tag `name` of any object, also of a tag. The id of the
    /// tag object.
    pub fn annotated_tag(&self, name: &str, target: &str) -> String {
        let kind = self.repo.find_header(object_id(target)).unwrap().kind();
        let who = format!("{WHO} 1700000000 +0000");
        let text = format!("object {target}\ntype {kind}\ntag {name}\ntagger {who}\n\n{name}\n");
        let id = self.raw_object("tag", text.as_bytes());
        self.tag(name, &id);
        id
    }

    pub fn branch(&self, name: &str, commit: &str) {
        self.ref_file(&format!("refs/heads/{name}"), &format!("{commit}\n"));
    }

    /// The remote-tracking branch `origin/<name>`.
    pub fn remote_ref(&self, name: &str, commit: &str) {
        let name = format!("refs/remotes/origin/{name}");
        self.ref_file(&name, &format!("{commit}\n"));
    }

    /// `refs/remotes/origin/HEAD` -> the full name `target`.
    pub fn origin_head(&self, target: &str) {
        self.symref("refs/remotes/origin/HEAD", target);
    }

    /// Reads of `from` give `to` where replace refs are on (D664).
    pub fn replace(&self, from: &str, to: &str) {
        self.ref_file(&format!("refs/replace/{from}"), &format!("{to}\n"));
    }

    /// Moves every ref that names an object to `packed-refs`, as `git
    /// pack-refs --all`; symbolic refs stay files.
    pub fn pack_refs(&self) {
        let repo = reopened(&self.git_dir());
        let mut packed = "# pack-refs with: peeled fully-peeled sorted \n".to_owned();
        for found in repo.references().unwrap().all().unwrap() {
            let mut found = found.unwrap();
            let Some(id) = found.try_id().map(|id| id.to_string()) else {
                continue;
            };
            let name = found.name().as_bstr().to_string();
            packed += &format!("{id} {name}\n");
            let peeled = found.peel_to_id().unwrap().to_string();
            if peeled != id {
                packed += &format!("^{peeled}\n");
            }
            let _ = fs::remove_file(self.git_dir().join(name));
        }
        write(&self.git_dir().join("packed-refs"), &packed);
    }

    /// Appends `value` for `key` (`section.key`, `section.sub.key`) to the
    /// repository's config.
    pub fn config(&self, key: &str, value: &str) {
        let (section, key) = key.rsplit_once('.').unwrap();
        let section = match section.split_once('.') {
            Some((section, sub)) => format!("{section} \"{sub}\""),
            None => section.to_owned(),
        };
        let value = value.replace('\\', "\\\\").replace('"', "\\\"");
        let file = self.git_dir().join("config");
        let text = fs::read_to_string(&file).unwrap();
        write(
            &file,
            &format!("{text}[{section}]\n\t{key} = \"{value}\"\n"),
        );
    }

    pub fn origin(&self, url: &str) {
        self.config("remote.origin.url", url);
    }

    /// Deletes a loose object, as if it had never been fetched.
    pub fn remove_object(&self, id: &str) {
        let (dir, file) = id.split_at(2);
        fs::remove_file(self.git_dir().join("objects").join(dir).join(file)).unwrap();
    }

    /// Cuts the file of the loose object `id` after its header.
    pub fn cut_object(&self, id: &str) {
        let (dir, file) = id.split_at(2);
        let file = self.git_dir().join("objects").join(dir).join(file);
        let bytes = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        fs::write(file, &bytes[..bytes.len() - 10]).unwrap();
    }

    /// Puts the loose object `other` in the place of `id`, which it is not.
    pub fn forge_object(&self, id: &str, other: &str) {
        let file = |id: &str| self.git_dir().join("objects").join(&id[..2]).join(&id[2..]);
        let bytes = fs::read(file(other)).unwrap();
        let _ = fs::remove_file(file(id));
        fs::create_dir_all(file(id).parent().unwrap()).unwrap();
        fs::write(file(id), bytes).unwrap();
    }

    /// Moves these loose objects to the pack `pack-<name>`: whole, or as the
    /// delta of a base (`(id, Some(base))`) that is one of them, too. Where
    /// each is in it, ids in order, for [`Repo::multi_pack_index`].
    pub fn pack(&self, name: &str, objects: &[(&str, Option<&str>)]) -> Vec<(String, u32)> {
        self.pack_padded(name, objects, 0)
    }

    /// [`Repo::pack`], each object after `blocks` empty blocks, which decode
    /// to nothing.
    pub fn pack_padded(
        &self,
        name: &str,
        objects: &[(&str, Option<&str>)],
        blocks: usize,
    ) -> Vec<(String, u32)> {
        let found = |id: &str| self.repo.find_object(object_id(id)).unwrap().detach();
        let mut pack = b"PACK\0\0\0\x02".to_vec();
        pack.extend((objects.len() as u32).to_be_bytes());
        let mut at = Vec::new();
        for &(id, base) in objects {
            at.push((id.to_owned(), pack.len() as u32));
            let object = found(id);
            let kind = match object.kind {
                _ if base.is_some() => 7,
                gix::objs::Kind::Commit => 1,
                gix::objs::Kind::Tree => 2,
                gix::objs::Kind::Blob => 3,
                gix::objs::Kind::Tag => 4,
            };
            let bytes = match base {
                Some(base) => delta(&found(base).data, &object.data),
                None => object.data,
            };
            // The kind and the low bits of the size, then 7 bits a byte.
            let more = |left: usize| if left > 0 { 0x80 } else { 0 };
            let mut left = bytes.len() >> 4;
            pack.push(more(left) | kind << 4 | (bytes.len() & 15) as u8);
            while left > 0 {
                pack.push(more(left >> 7) | (left & 127) as u8);
                left >>= 7;
            }
            if let Some(base) = base {
                pack.extend(object_id(base).as_bytes());
            }
            pack.extend(stored(&bytes, blocks));
        }
        // Checksums are left out here and below: no reader looks at them.
        pack.extend([0; 20]);
        at.sort();
        let first = |id: &str| u8::from_str_radix(&id[..2], 16).unwrap();
        let below = |n: u8| at.iter().filter(|(id, _)| first(id) <= n).count() as u32;
        let mut index = b"\xfftOc\0\0\0\x02".to_vec();
        index.extend((0..=255).flat_map(|n| below(n).to_be_bytes()));
        index.extend(
            at.iter()
                .flat_map(|(id, _)| object_id(id).as_bytes().to_vec()),
        );
        index.extend(vec![0; 4 * at.len()]);
        index.extend(at.iter().flat_map(|(_, offset)| offset.to_be_bytes()));
        index.extend([0; 40]);
        let folder = self.git_dir().join("objects/pack");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("pack-{name}.pack")), pack).unwrap();
        fs::write(folder.join(format!("pack-{name}.idx")), index).unwrap();
        objects.iter().for_each(|(id, _)| self.remove_object(id));
        at
    }

    /// A multi-pack index that finds these `(id, offset)`, ids in order, in
    /// `pack` (its file name with `.idx`, from the folder of the packs).
    pub fn multi_pack_index(&self, pack: &str, objects: &[(&str, u32)]) {
        let names = pack.len() + 1;
        let mut packs = pack.as_bytes().to_vec();
        packs.resize(names.next_multiple_of(4), 0);
        let ids: Vec<_> = objects.iter().map(|(id, _)| object_id(id)).collect();
        let below = |first: u8| ids.iter().filter(|id| id.first_byte() <= first).count() as u32;
        let fan = (0..=255).flat_map(|first| below(first).to_be_bytes());
        let at = |offset: u32| [[0; 4], offset.to_be_bytes()].concat();
        let chunks: [(&[u8; 4], Vec<u8>); 4] = [
            (b"PNAM", packs),
            (b"OIDF", fan.collect()),
            (
                b"OIDL",
                ids.iter().flat_map(|id| id.as_bytes().to_vec()).collect(),
            ),
            (b"OOFF", objects.iter().flat_map(|&(_, o)| at(o)).collect()),
        ];
        let mut bytes = b"MIDX\x01\x01\x04\0\0\0\0\x01".to_vec();
        let mut start = (bytes.len() + (chunks.len() + 1) * 12) as u64;
        for (id, chunk) in &chunks {
            bytes.extend([&id[..], &start.to_be_bytes()].concat());
            start += chunk.len() as u64;
        }
        bytes.extend([&[0; 4][..], &start.to_be_bytes()].concat());
        chunks.iter().for_each(|(_, chunk)| bytes.extend(chunk));
        // The checksum, which no reader looks at.
        bytes.extend([0; 20]);
        let file = self.git_dir().join("objects/pack/multi-pack-index");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    /// A linked worktree at `dir`, as `git worktree add` makes it.
    pub fn worktree(&self, dir: &Path) {
        let own = self
            .git_dir()
            .join("worktrees")
            .join(dir.file_name().unwrap());
        write(&dir.join(".git"), &format!("gitdir: {}\n", own.display()));
        write(&own.join("HEAD"), "ref: refs/heads/main\n");
        write(&own.join("commondir"), "../..\n");
        // Without it `gix` takes the git dir for no worktree.
        write(
            &own.join("gitdir"),
            &format!("{}\n", dir.join(".git").display()),
        );
    }

    /// A file of the working tree, not committed.
    pub fn working_file(&self, path: &str, text: &str) {
        write(&self.root.join(path), text);
    }
}

/// What makes `to` from `from` in a pack: the start they share, copied, and
/// the rest, as new bytes.
fn delta(from: &[u8], to: &[u8]) -> Vec<u8> {
    let size = |mut n: usize| {
        let mut bytes = Vec::new();
        while n > 127 {
            bytes.push(0x80 | (n & 127) as u8);
            n >>= 7;
        }
        bytes.push(n as u8);
        bytes
    };
    let mut out = [size(from.len()), size(to.len())].concat();
    let same = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    for start in (0..same).step_by(0xffff) {
        let len = (same - start).min(0xffff) as u16;
        // Four bytes of offset, two of length.
        out.push(0x80 | 0x3f);
        out.extend((start as u32).to_le_bytes());
        out.extend(len.to_le_bytes());
    }
    for new in to[same..].chunks(127) {
        out.push(new.len() as u8);
        out.extend(new);
    }
    out
}

/// `bytes` as a zlib stream that does not compress, after `empty` blocks of
/// none.
fn stored(bytes: &[u8], empty: usize) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.extend([0, 0, 0, 0xff, 0xff].repeat(empty));
    for block in bytes.chunks(0xffff) {
        let len = block.len() as u16;
        out.push(0);
        out.extend([len.to_le_bytes(), (!len).to_le_bytes()].concat());
        out.extend(block);
    }
    out.extend([1, 0, 0, 0xff, 0xff]);
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

fn object_id(hex: &str) -> gix::ObjectId {
    gix::ObjectId::from_hex(hex.as_bytes()).unwrap()
}

/// The repository as a reader sees it now, not through a builder's handle.
fn reopened(git_dir: &Path) -> gix::Repository {
    let options = gix::open::Options::isolated().open_path_as_is(true);
    gix::open_opts(git_dir, options).unwrap()
}

/// Writes a file and the folders above it.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{self, read_at};

    /// A repository in a fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn scratch(tag: &str) -> Repo {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("repo-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Repo::init(&dir.join("main"))
    }

    fn cleanup(r: Repo) {
        let _ = fs::remove_dir_all(r.root.parent().unwrap());
    }

    /// `(name, mode, id)` of the entries of the tree `id`, in stored order.
    fn entries(repo: &gix::Repository, id: gix::ObjectId) -> Vec<(String, String, String)> {
        let tree = repo.find_tree(id).unwrap();
        let entries = tree.iter().map(|e| {
            let e = e.unwrap();
            let mode = format!("{:o}", e.mode().value());
            (e.filename().to_string(), mode, e.object_id().to_string())
        });
        entries.collect()
    }

    /// A built commit is read back with `gix`: its tree, nested trees and
    /// file bytes; two commits of the same files are two objects.
    #[test]
    fn builder_round_trip() {
        let r = scratch("round-trip");
        let files = [("ci/a.yml", "a: 1\n"), ("b.yml", "b: 2\n"), ("ci/d/e", "")];
        let commit = r.commit(&files);
        assert_ne!(r.commit(&files), commit);
        let repo = reopened(&r.git_dir());
        let tree = repo
            .find_commit(object_id(&commit))
            .unwrap()
            .tree_id()
            .unwrap();
        for (path, text) in files {
            let mut at = tree.detach();
            for name in path.split('/') {
                let below = entries(&repo, at);
                let entry = below.iter().find(|e| e.0 == name).unwrap();
                at = object_id(&entry.2);
            }
            assert_eq!(repo.find_blob(at).unwrap().data, text.as_bytes(), "{path}");
        }
        cleanup(r);
    }

    /// A packed object is read as the loose one was, whole or as a delta of
    /// another one, and through a multi-pack index.
    #[test]
    fn builder_pack() {
        let r = scratch("pack");
        let texts = [
            "x".repeat(200_000),
            "x".repeat(70_000) + &"y".repeat(300),
            "z".into(),
        ];
        let ids = texts.each_ref().map(|text| r.blob(text));
        let commit = r.commit(&[("a", "a")]);
        let at = r.pack(
            "1",
            &[
                (&ids[0], None),
                (&ids[1], Some(&ids[0])),
                (&ids[2], Some(&ids[1])),
                (&commit, None),
            ],
        );
        let check = || {
            let repo = reopened(&r.git_dir());
            for (id, text) in ids.iter().zip(&texts) {
                assert!(repo.find_blob(object_id(id)).unwrap().data == text.as_bytes());
            }
            assert!(repo.find_commit(object_id(&commit)).is_ok());
            repo.find_header(object_id(&ids[2])).unwrap().num_deltas()
        };
        assert_eq!(check(), Some(2));
        let at: Vec<_> = at.iter().map(|(id, offset)| (&**id, *offset)).collect();
        r.multi_pack_index("pack-1.idx", &at);
        fs::remove_file(r.git_dir().join("objects/pack/pack-1.idx")).unwrap();
        assert_eq!(check(), Some(2));
        cleanup(r);
    }

    /// Entries keep their mode and stand in git's order (a tree `a` sorts as
    /// `a/`, after `a.b`), else a reader would miss names.
    #[test]
    fn builder_tree_modes_and_order() {
        let r = scratch("modes");
        let (blob, commit) = (r.blob("x"), r.commit(&[]));
        let below = r.tree(&[("f", Mode::File, &blob)]);
        let tree = r.tree(&[
            ("a/f", Mode::File, &blob),
            ("z", Mode::Tree, &below),
            ("run", Mode::Exec, &blob),
            ("link", Mode::Link, &blob),
            ("mod", Mode::Submodule, &commit),
            ("a.b", Mode::File, &blob),
        ]);
        let got = entries(&reopened(&r.git_dir()), object_id(&tree));
        let want = [
            ("a.b", "100644", &blob),
            ("a", "40000", &below),
            ("link", "120000", &blob),
            ("mod", "160000", &commit),
            ("run", "100755", &blob),
            ("z", "40000", &below),
        ];
        let want = want.map(|(n, m, i)| (n.to_owned(), m.to_owned(), i.clone()));
        assert_eq!(got, want);
        cleanup(r);
    }

    /// Every ref form, as files and packed: `gix` finds the same.
    #[test]
    fn builder_refs_loose_and_packed() {
        let r = scratch("refs");
        let [c1, c2, c3] = [(); 3].map(|()| r.commit(&[("a", "a")]));
        r.tag("light", &c1);
        let inner = r.annotated_tag("noted", &c2);
        let outer = r.annotated_tag("outer", &inner);
        r.branch("group/x", &c1);
        r.remote_ref("main", &c3);
        r.origin_head("refs/remotes/origin/main");
        r.replace(&c1, &c2);
        let want = BTreeMap::from([
            ("refs/heads/group/x".to_owned(), (c1.clone(), c1.clone())),
            (
                "refs/remotes/origin/HEAD".to_owned(),
                (c3.clone(), c3.clone()),
            ),
            ("refs/remotes/origin/main".to_owned(), (c3.clone(), c3)),
            (format!("refs/replace/{c1}"), (c2.clone(), c2.clone())),
            ("refs/tags/light".to_owned(), (c1.clone(), c1)),
            ("refs/tags/noted".to_owned(), (inner, c2.clone())),
            ("refs/tags/outer".to_owned(), (outer, c2)),
        ]);
        // Each ref's object, and that object peeled.
        let refs = || {
            let repo = reopened(&r.git_dir());
            let all = repo.references().unwrap();
            let all = all.all().unwrap().map(|found| {
                let mut found = found.unwrap();
                let name = found.name().as_bstr().to_string();
                let mut direct = found.clone();
                while direct.try_id().is_none() {
                    direct = direct.follow().unwrap().unwrap();
                }
                let peeled = found.peel_to_id().unwrap().to_string();
                (name, (direct.id().to_string(), peeled))
            });
            all.collect::<BTreeMap<_, _>>()
        };
        assert_eq!(refs(), want);
        assert!(!r.git_dir().join("packed-refs").exists());
        r.pack_refs();
        assert_eq!(refs(), want);
        assert!(!r.git_dir().join("refs/tags/light").exists());
        let packed = fs::read_to_string(r.git_dir().join("packed-refs")).unwrap();
        assert_eq!(packed.matches("refs/").count(), 6, "{packed}");
        cleanup(r);
    }

    /// An object of any bytes is stored; a removed one is gone.
    #[test]
    fn builder_objects_raw_and_removed() {
        let r = scratch("objects");
        let large = vec![b'x'; 2 << 20];
        let (raw, blob) = (r.raw_object("commit", &large), r.blob("gone"));
        r.remove_object(&blob);
        let repo = reopened(&r.git_dir());
        let header = repo.find_header(object_id(&raw)).unwrap();
        assert_eq!(
            (header.kind(), header.size()),
            (gix::objs::Kind::Commit, 2 << 20)
        );
        assert!(repo.try_find_header(object_id(&blob)).unwrap().is_none());
        cleanup(r);
    }

    /// Our own readers accept a built repository: its origin, its config
    /// (values as written) and a linked worktree of it.
    #[test]
    fn builder_config_and_worktree() {
        let r = scratch("worktree");
        r.origin("https://gitlab.example.com/teama/ci-lib.git");
        r.config("remote.a.b.fetch", "a \"b\" \\ #c");
        r.config("core.sshCommand", "run");
        r.working_file("sub/new.yml", "n: 1\n");
        let wt = r.root().with_file_name("wt");
        r.worktree(&wt);
        for dir in [r.root(), &wt] {
            assert!(read_at::open(dir).is_ok(), "{}", dir.display());
            let origin = git::origin(dir, |_| true).unwrap().unwrap();
            assert_eq!(origin.path, "teama/ci-lib");
        }
        let repo = reopened(&r.git_dir());
        let config = repo.config_snapshot();
        let fetch = config.string("remote.a.b.fetch").unwrap();
        assert_eq!(fetch.to_string(), "a \"b\" \\ #c");
        assert_eq!(config.string("core.sshCommand").unwrap().to_string(), "run");
        let new = fs::read_to_string(r.root().join("sub/new.yml")).unwrap();
        assert_eq!(new, "n: 1\n");
        cleanup(r);
    }
}

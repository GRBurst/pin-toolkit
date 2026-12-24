//! A file of a local repository, read from its git objects at a ref (V
//! §5.3, D641): never the working tree or the index (VD57). No type here
//! names the git library (D642).

#[cfg(feature = "local")]
use std::cell::RefCell;
#[cfg(feature = "local")]
use std::collections::BTreeSet;
#[cfg(feature = "local")]
use std::path::{Path, PathBuf};
#[cfg(feature = "local")]
use std::sync::Arc;
use std::time::Duration;
#[cfg(feature = "local")]
use std::time::Instant;

#[cfg(feature = "local")]
use gix::{
    ObjectId,
    objs::{Kind, tree::EntryMode},
    odb::alternate,
    refs::{FullNameRef, Target, file::loose},
};

#[cfg(feature = "local")]
use super::{GIT_FILE_CAP, NoGitDirs, entry, git_dirs, git_file_ok, is_commit_sha, read_capped};

/// The most bytes a blob read may hold: the Files API's cap (VD54).
pub const BLOB_CAP: u64 = 1 << 20;
/// The most bytes a tree object may hold (D645).
pub const TREE_CAP: u64 = 8 << 20;
/// The most components of a file path (D645).
pub const MAX_COMPONENTS: usize = 64;
/// The most symbolic refs followed from `refs/remotes/origin/HEAD` (D644).
pub const SYMREF_DEPTH: usize = 5;
/// The most bytes a tag or commit object may hold (D663).
pub const HEADER_CAP: u64 = 1 << 20;
/// The most bytes `packed-refs` may hold (D668): some 250 000 refs.
pub const PACKED_REFS_CAP: u64 = 16 << 20;
/// The most bytes that one run decodes to find files (D697): some 5 s of
/// work, enough for hundreds of lookups in wide folders. An object costs the
/// buffer it is decoded in, and [`OBJECT_COST`].
pub const LOOKUP_CAP: u64 = 1 << 30;
/// The most time one run spends on finding and reading files in local copies
/// (D700): far more than [`LOOKUP_CAP`] takes, for what that does not see,
/// such as empty blocks in a compressed object.
pub const WORK_TIME: Duration = Duration::from_secs(60);
/// What looking at an object costs before it is decoded, and each delta
/// before it in its chain: a block read (D696).
pub const OBJECT_COST: u64 = 4096;
/// The most deltas in a chain: git writes none longer (D696).
pub const DELTAS_MAX: u32 = 4095;
/// The largest buffer `gix` may decode an object in (D696): twice the largest
/// object of its delta chain, and the deltas.
pub const DECODE_CAP: u64 = 64 << 20;
/// The most tag objects peeled to a commit (D663).
pub const PEEL_DEPTH: usize = 5;

/// A file found at a ref, not read yet (D641).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// The ref it was found at (e.g. `refs/tags/v1`), or the commit SHA.
    pub refname: String,
    /// 40-hex, as `blob`.
    pub commit: String,
    pub blob: String,
    pub size: u64,
}

/// What a repository does not have: the next source is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    NoCheckout,
    NoRef,
    /// Also an entry that is not a regular file (D645).
    NoFile,
}

/// Why a repository cannot be read at all (VD50, D643).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    Reftable,
    Sha256,
    /// `promisor`: the repository is a partial clone.
    LacksObject {
        promisor: bool,
    },
    Open,
    /// Not the repository's fault: the run's [`LOOKUP_CAP`] or [`WORK_TIME`]
    /// is used up.
    Spent,
}

/// Why no text was read. `NotFound` and `Unusable` go on to the next
/// source; the others end the want, as on the API path (D645).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitReadError {
    NotFound(Miss),
    Unusable(Unusable),
    TooLarge,
    NotUtf8,
}

#[cfg(feature = "local")]
const OPEN: GitReadError = GitReadError::Unusable(Unusable::Open);
#[cfg(feature = "local")]
const SPENT: GitReadError = GitReadError::Unusable(Unusable::Spent);
#[cfg(feature = "local")]
const NO_REF: GitReadError = GitReadError::NotFound(Miss::NoRef);
#[cfg(feature = "local")]
const NO_FILE: GitReadError = GitReadError::NotFound(Miss::NoFile);

/// The files of a git dir that `gix` reads whole, blocking and through links,
/// and the most bytes each may hold.
#[cfg(feature = "local")]
const FIXED_FILES: [(&str, u64); 5] = [
    ("HEAD", GIT_FILE_CAP),
    ("config", GIT_FILE_CAP),
    ("config.worktree", GIT_FILE_CAP),
    ("gitdir", GIT_FILE_CAP),
    ("packed-refs", PACKED_REFS_CAP),
];

/// The most alternates in a chain (as git) and in all (D667).
#[cfg(feature = "local")]
const ALTERNATES_DEPTH: usize = 5;
#[cfg(feature = "local")]
const ALTERNATES_MAX: usize = 32;

/// A repository opened for reading its objects (D642).
#[cfg(feature = "local")]
pub struct Repo {
    repo: gix::ThreadSafeRepository,
    /// Where its shared refs are: its git dir, or a worktree's common dir.
    common: PathBuf,
    /// A partial clone: objects may be missing (D643).
    promisor: bool,
    /// The objects that could not be decoded, or were others (D702).
    broken: RefCell<BTreeSet<ObjectId>>,
}

/// Opens the checkout at `dir`: exactly the git dir [`git_dirs`] names (no
/// upward search, `dir` itself is never taken for a git dir). Whose it is, is
/// the caller's to check first (D648). Isolated: only the repository's own
/// config is read, no include, environment, user or system file. Replace refs
/// are off, and what is read has the id asked for (D664); decoding an object
/// takes at most [`DECODE_CAP`] (D696); packs are found by their own indices
/// only (D699). Before `gix` reads anything, the `FIXED_FILES` and the
/// alternates are checked, and the config for [`extensions`].
#[cfg(feature = "local")]
pub fn open(dir: &Path) -> Result<Repo, GitReadError> {
    let dirs = match git_dirs(dir, |_| true) {
        Ok(dirs) => dirs,
        Err(NoGitDirs::Missing) => return Err(GitReadError::NotFound(Miss::NoCheckout)),
        Err(NoGitDirs::Refused(_) | NoGitDirs::CommonDirInGitDir) => return Err(OPEN),
    };
    let common = dirs.common.as_deref().unwrap_or(&dirs.git_dir);
    for dir in [&dirs.git_dir, common] {
        for (file, cap) in FIXED_FILES {
            git_file_ok(&dir.join(file), cap).map_err(|_| OPEN)?;
        }
    }
    alternates_ok(&common.join("objects"))?;
    let config = git_text(&common.join("config"))?.unwrap_or_default();
    if let Some(why) = extensions(&config) {
        return Err(GitReadError::Unusable(why));
    }
    let options = gix::open::Options::isolated()
        .open_path_as_is(true)
        .config_overrides([
            "core.useReplaceRefs=false".to_owned(),
            // `gix` opens a pack that this index names without a look at it,
            // which blocks on a FIFO; each pack has an index of its own, too.
            "core.multiPackIndex=false".to_owned(),
            format!("gitoxide.objects.allocLimit={DECODE_CAP}"),
        ]);
    let repo = gix::ThreadSafeRepository::open_opts(&dirs.git_dir, options).map_err(|_| OPEN)?;
    let opened = repo.to_thread_local();
    // `gix` reads `commondir` itself: it must be the folder whose owner the
    // caller could check (D667).
    let real = |dir: &Path| dir.canonicalize().map_err(|_| OPEN);
    if real(opened.common_dir())? != real(common)? {
        return Err(OPEN);
    }
    let promisor = has_promisor(opened.config_snapshot().plumbing());
    Ok(Repo {
        repo,
        common: dirs.common.unwrap_or(dirs.git_dir),
        promisor,
        broken: RefCell::default(),
    })
}

/// Why a repository with this `config` text cannot be read: git's extensions
/// that `gix` would misread or refuse without naming them (D643).
#[cfg(feature = "local")]
pub fn extensions(config: &str) -> Option<Unusable> {
    let Ok(config) = gix::config::File::try_from(config) else {
        return Some(Unusable::Open);
    };
    let refs = config.string_implicit("extensions.refStorage");
    let objects = config.string("extensions.objectFormat");
    if refs.is_some_and(|v| v.is_none_or(|v| v != "files")) {
        Some(Unusable::Reftable)
    } else if objects.is_some_and(|v| v == "sha256") {
        Some(Unusable::Sha256)
    } else {
        None
    }
}

/// Checks each `info/alternates` that `gix` reads from the folder `objects`
/// on: they name more such folders, relative ones from `objects` (D667).
#[cfg(feature = "local")]
fn alternates_ok(objects: &Path) -> Result<(), GitReadError> {
    let mut folders = vec![objects.to_owned()];
    let mut left = ALTERNATES_MAX;
    for _ in 0..=ALTERNATES_DEPTH {
        let mut next = Vec::new();
        for folder in folders {
            let text = git_text(&folder.join("info/alternates"))?.unwrap_or_default();
            next.extend(alternate::parse(text.as_bytes()).map_err(|_| OPEN)?);
        }
        if next.is_empty() {
            return Ok(());
        }
        left = left.checked_sub(next.len()).ok_or(OPEN)?;
        folders = next.iter().map(|path| objects.join(path)).collect();
    }
    Err(OPEN)
}

/// The text of the git file `path`; `None`: there is none. One that
/// [`git_file_ok`] refuses, or that is no text, makes the repository unusable.
#[cfg(feature = "local")]
fn git_text(path: &Path) -> Result<Option<String>, GitReadError> {
    if entry(path).map_err(|_| OPEN)?.is_none() {
        return Ok(None);
    }
    git_file_ok(path, GIT_FILE_CAP).map_err(|_| OPEN)?;
    let text = read_capped(path).ok().flatten();
    text.map(Some).ok_or(OPEN)
}

/// What finding and reading files in local copies took a run so far (D697,
/// D700).
#[cfg(feature = "local")]
#[derive(Clone, Copy, Debug)]
pub struct Work {
    /// What the lookups decoded: at most [`LOOKUP_CAP`].
    pub bytes: u64,
    /// The time of the lookups and the reads.
    pub time: Duration,
    /// From this `time` on nothing is looked for or read: [`WORK_TIME`].
    pub limit: Duration,
    /// Until when `time` is counted.
    until: Instant,
}

#[cfg(feature = "local")]
impl Default for Work {
    fn default() -> Self {
        Self {
            bytes: 0,
            time: Duration::ZERO,
            limit: WORK_TIME,
            until: Instant::now(),
        }
    }
}

#[cfg(feature = "local")]
impl Work {
    fn pay(&mut self, bytes: u64) {
        self.bytes = LOOKUP_CAP.min(self.bytes + bytes);
    }

    /// `read`, if there is time left, and its time counted.
    fn timed<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, GitReadError>,
    ) -> Result<T, GitReadError> {
        self.until = Instant::now();
        self.in_time()?;
        let done = read(self);
        let _ = self.in_time();
        done
    }

    /// Counts the time until now; `Err`: none is left.
    fn in_time(&mut self) -> Result<(), GitReadError> {
        let now = Instant::now();
        self.time += now - self.until;
        self.until = now;
        if self.time < self.limit {
            Ok(())
        } else {
            Err(SPENT)
        }
    }
}

/// [`locate_within`] limits of its own.
#[cfg(feature = "local")]
pub fn locate(r: &Repo, git_ref: Option<&str>, path: &str) -> Result<Located, GitReadError> {
    locate_within(r, git_ref, path, &mut Work::default())
}

/// Finds the file `path` at `git_ref` in `r` (VD50): nothing of the working
/// tree, and no blob is read. Each folder's size is checked before it is
/// decoded (D645). `work` counts what the run's lookups decoded: one that
/// would pass [`LOOKUP_CAP`] ends them, this one and all later ones (D697),
/// and so does one for which no time is left (D700).
#[cfg(feature = "local")]
pub fn locate_within(
    r: &Repo,
    git_ref: Option<&str>,
    path: &str,
    work: &mut Work,
) -> Result<Located, GitReadError> {
    if work.bytes >= LOOKUP_CAP {
        return Err(SPENT);
    }
    work.timed(|work| r.find(git_ref, path, work))
}

/// The file name and the folders above it of a path from the repository's
/// root, with or without a leading `/`; `None`: no path of a file (D645).
#[cfg(feature = "local")]
fn names(path: &str) -> Option<(&str, Vec<&str>)> {
    let path = path.strip_prefix('/').unwrap_or(path);
    let mut names: Vec<_> = path.split('/').take(MAX_COMPONENTS + 1).collect();
    let good = names.iter().all(|name| !matches!(*name, "" | "." | ".."));
    if !good || names.len() > MAX_COMPONENTS {
        return None;
    }
    names.pop().map(|file| (file, names))
}

/// [`blob_within`] a limit of its own.
#[cfg(feature = "local")]
pub fn blob(r: &Repo, l: &Located) -> Result<Arc<str>, GitReadError> {
    blob_within(r, l, &mut Work::default())
}

/// The text of a file found by [`locate`] in the same repository. Only its
/// time counts as `work` (D700): what was found before the lookups' bytes
/// were used up stays readable (D697).
#[cfg(feature = "local")]
pub fn blob_within(r: &Repo, l: &Located, work: &mut Work) -> Result<Arc<str>, GitReadError> {
    let mut own = Work { bytes: 0, ..*work };
    let text = own.timed(|work| r.text(l, work));
    work.time = own.time;
    text
}

/// The commit and the text of the file `path` at `git_ref` in the checkout
/// `dir`: [`open`], [`locate`], [`blob`].
#[cfg(feature = "local")]
pub fn read_at(
    dir: &Path,
    git_ref: Option<&str>,
    path: &str,
) -> Result<(String, Arc<str>), GitReadError> {
    let r = open(dir)?;
    let l = locate(&r, git_ref, path)?;
    let text = blob(&r, &l)?;
    Ok((l.commit, text))
}

/// `git_ref` can name a tag or a branch (D644). The rest of git's rules for
/// names (`~`, `:`, `//`, …) are `gix`'s to check, in [`Repo::target`].
#[cfg(feature = "local")]
fn is_ref_name(git_ref: &str) -> bool {
    !git_ref.is_empty()
        && git_ref.len() <= 255
        && git_ref != "HEAD"
        && !git_ref.starts_with(['-', '/'])
        && !git_ref.contains("..")
        && !git_ref.contains(|c: char| c.is_ascii_control())
}

#[cfg(feature = "local")]
impl Repo {
    /// [`locate_within`], once there is something left.
    fn find(
        &self,
        git_ref: Option<&str>,
        path: &str,
        work: &mut Work,
    ) -> Result<Located, GitReadError> {
        let (refname, commit) = self.commit_at(git_ref, work)?;
        let (file, folders) = names(path).ok_or(NO_FILE)?;
        let objects = self.objects();
        let found = self.object(&objects, commit, Kind::Commit, work)?;
        let found = found.try_into_commit().map_err(|_| OPEN)?;
        let mut tree = found.tree_id().map_err(|_| OPEN)?.detach();
        for folder in folders {
            tree = self.child(&objects, tree, folder, EntryMode::is_tree, work)?;
        }
        let blob = self.child(&objects, tree, file, EntryMode::is_blob, work)?;
        Ok(Located {
            refname,
            commit: commit.to_string(),
            blob: blob.to_string(),
            size: self.blob_size(&objects, blob, work)?,
        })
    }

    /// [`blob_within`], once there is time left.
    fn text(&self, l: &Located, work: &mut Work) -> Result<Arc<str>, GitReadError> {
        let id = ObjectId::from_hex(l.blob.as_bytes()).map_err(|_| OPEN)?;
        let objects = self.objects();
        self.blob_size(&objects, id, work)?;
        let blob = self.genuine(&objects, id, work)?;
        let text = std::str::from_utf8(&blob.data);
        text.map(Arc::from).map_err(|_| GitReadError::NotUtf8)
    }

    /// The commit `git_ref` names, and the ref or SHA it was found at, in
    /// VD50's order; without one, the remote's default branch.
    fn commit_at(
        &self,
        git_ref: Option<&str>,
        work: &mut Work,
    ) -> Result<(String, ObjectId), GitReadError> {
        let folders = ["refs/tags", "refs/remotes/origin", "refs/heads"];
        let names = match git_ref {
            None => vec!["refs/remotes/origin/HEAD".to_owned()],
            Some(r) if is_ref_name(r) => folders.map(|f| format!("{f}/{r}")).into(),
            Some(_) => return Err(NO_REF),
        };
        let objects = self.objects();
        for name in names {
            if let Some(id) = self.ref_id(&name)? {
                return Ok((name, self.peel(&objects, id, work)?));
            }
        }
        let sha = git_ref.filter(|r| is_commit_sha(r)).ok_or(NO_REF)?;
        let id = ObjectId::from_hex(sha.as_bytes()).map_err(|_| NO_REF)?;
        if !objects.has_object(id) {
            return Err(NO_REF);
        }
        Ok((sha.to_owned(), self.peel(&objects, id, work)?))
    }

    /// The object the ref `name` holds, through at most [`SYMREF_DEPTH`]
    /// symbolic refs; one that leads to no object is no ref, as in git.
    fn ref_id(&self, name: &str) -> Result<Option<ObjectId>, GitReadError> {
        let mut held = self.target(name)?;
        for _ in 0..SYMREF_DEPTH {
            let Some(Target::Symbolic(next)) = &held else {
                break;
            };
            held = self.target(&next.as_bstr().to_string())?;
        }
        Ok(held.and_then(|t| t.try_id().map(ToOwned::to_owned)))
    }

    /// What the ref of exactly this full name holds: its own file, else its
    /// line in `packed-refs`. The file is read here, not by `gix`, which would
    /// block on a FIFO (D663) and look in more places, some of them named by
    /// the repository's config.
    fn target(&self, name: &str) -> Result<Option<Target>, GitReadError> {
        // `HEAD` and the like are the checkout's own state.
        let full = <&FullNameRef>::try_from(name).ok();
        let Some(full) = full.filter(|_| name.starts_with("refs/")) else {
            return Ok(None);
        };
        let file = self.common.join(name);
        // A folder holds refs below this name (`v1/x`) and is none itself.
        let is_dir = file.symlink_metadata().is_ok_and(|m| m.is_dir());
        if !is_dir && let Some(text) = git_text(&file)? {
            let kind = gix::hash::Kind::Sha1;
            let held = loose::Reference::try_from_path(full.to_owned(), text.as_bytes(), kind);
            return held.map(|r| Some(r.target)).map_err(|_| OPEN);
        }
        let packed = self.repo.refs.cached_packed_buffer().map_err(|_| OPEN)?;
        let Some(packed) = packed else {
            return Ok(None);
        };
        let held = packed.try_find(name).map_err(|_| OPEN)?;
        Ok(held.map(|r| Target::Object(r.target())))
    }

    /// The commit `id` is, or as a tag names through at most [`PEEL_DEPTH`]
    /// tag objects. Each object's size is checked before it is decoded (D663).
    fn peel(
        &self,
        objects: &gix::Repository,
        mut id: ObjectId,
        work: &mut Work,
    ) -> Result<ObjectId, GitReadError> {
        for _ in 0..=PEEL_DEPTH {
            let (kind, size) = self.header(objects, id, work)?;
            match kind {
                Kind::Commit | Kind::Tag if size > HEADER_CAP => return Err(OPEN),
                Kind::Commit => return Ok(id),
                Kind::Tag => {
                    let tag = self.object(objects, id, Kind::Tag, work)?;
                    let tag = tag.try_into_tag().map_err(|_| OPEN)?;
                    id = tag.target_id().map_err(|_| OPEN)?.detach();
                }
                Kind::Tree | Kind::Blob => return Err(NO_REF),
            }
        }
        Err(NO_REF)
    }

    /// The object of the entry `name` in the tree `tree`, if it `is` what it
    /// must be: a link or a submodule never is (D645).
    fn child(
        &self,
        objects: &gix::Repository,
        tree: ObjectId,
        name: &str,
        is: fn(&EntryMode) -> bool,
        work: &mut Work,
    ) -> Result<ObjectId, GitReadError> {
        let tree = self.object(objects, tree, Kind::Tree, work)?;
        let tree = tree.try_into_tree().map_err(|_| OPEN)?;
        let entries = tree.decode().map_err(|_| OPEN)?.entries;
        let entry = entries.iter().find(|e| e.filename == name);
        let entry = entry.filter(|e| is(&e.mode)).ok_or(NO_FILE)?;
        Ok(entry.oid.to_owned())
    }

    /// A handle for reading objects, each in a buffer of its own.
    fn objects(&self) -> gix::Repository {
        self.repo.to_thread_local().without_freelist()
    }

    /// The tag, commit or tree `id`, if it is of this `kind`. Its size is
    /// checked before it is decoded, also against what is left of
    /// [`LOOKUP_CAP`] (D697).
    fn object<'r>(
        &self,
        objects: &'r gix::Repository,
        id: ObjectId,
        kind: Kind,
        work: &mut Work,
    ) -> Result<gix::Object<'r>, GitReadError> {
        let cap = if kind == Kind::Tree {
            TREE_CAP
        } else {
            HEADER_CAP
        };
        let (found, size) = self.header(objects, id, work)?;
        if found != kind || size > cap {
            return Err(OPEN);
        }
        if size > LOOKUP_CAP - work.bytes {
            work.bytes = LOOKUP_CAP;
            return Err(SPENT);
        }
        self.genuine(objects, id, work)
    }

    /// The object `id`, decoded, if its bytes have this id: `gix` does not
    /// check it, and another user can own the objects behind an alternate
    /// (D664). Its buffer is paid for, which a delta base can make much larger
    /// than the object; one that cannot be decoded costs the largest (D696),
    /// and is not tried again (D702).
    fn genuine<'r>(
        &self,
        objects: &'r gix::Repository,
        id: ObjectId,
        work: &mut Work,
    ) -> Result<gix::Object<'r>, GitReadError> {
        if self.broken.borrow().contains(&id) {
            return Err(OPEN);
        }
        work.in_time()?;
        let found = objects.find_object(id).ok();
        let buffer = found.as_ref().map(|o| o.data.capacity() as u64);
        work.pay(buffer.unwrap_or(DECODE_CAP));
        let good = found.filter(|found| {
            let data = gix::objs::Data::new(&found.data, found.kind, id.kind());
            data.verify_checksum(&id).is_ok()
        });
        good.ok_or_else(|| {
            self.broken.borrow_mut().insert(id);
            OPEN
        })
    }

    /// The size of the blob `id`, at most [`BLOB_CAP`].
    fn blob_size(
        &self,
        objects: &gix::Repository,
        id: ObjectId,
        work: &mut Work,
    ) -> Result<u64, GitReadError> {
        match self.header(objects, id, work)? {
            (Kind::Blob, size) if size > BLOB_CAP => Err(GitReadError::TooLarge),
            (Kind::Blob, size) => Ok(size),
            _ => Err(OPEN),
        }
    }

    /// The kind and size of the object `id`, which is not decoded; its delta
    /// chain is walked, and paid for.
    fn header(
        &self,
        objects: &gix::Repository,
        id: ObjectId,
        work: &mut Work,
    ) -> Result<(Kind, u64), GitReadError> {
        work.in_time()?;
        let promisor = self.promisor;
        let header = objects.try_find_header(id).map_err(|_| OPEN)?;
        let lacks = GitReadError::Unusable(Unusable::LacksObject { promisor });
        let header = header.ok_or(lacks)?;
        let deltas = header.num_deltas().unwrap_or_default();
        work.pay(OBJECT_COST * (1 + u64::from(deltas)));
        if deltas > DELTAS_MAX {
            return Err(OPEN);
        }
        Ok((header.kind(), header.size()))
    }
}

/// `extensions.partialClone` is set, or a remote has `promisor = true`.
#[cfg(feature = "local")]
fn has_promisor(config: &gix::config::File) -> bool {
    let remotes = config.sections_by_name("remote").into_iter().flatten();
    config.string("extensions.partialClone").is_some()
        || remotes
            .filter_map(|remote| remote.value_implicit("promisor"))
            // A key without a value is true.
            .any(|v| v.is_none_or(|v| gix::config::Boolean::try_from(v).is_ok_and(|b| b.0)))
}

#[cfg(all(feature = "local", any(test, feature = "test-support")))]
impl Repo {
    /// The files its configuration was read from (D664).
    pub fn config_files(&self) -> Vec<PathBuf> {
        let repo = self.repo.to_thread_local();
        let sections = repo.config_snapshot();
        let paths = sections.plumbing().sections();
        let paths: BTreeSet<_> = paths.filter_map(|s| s.meta().path.clone()).collect();
        paths.into_iter().collect()
    }
}

#[cfg(all(test, feature = "local"))]
mod tests {
    use super::*;

    const NO_CHECKOUT: Option<GitReadError> = Some(GitReadError::NotFound(Miss::NoCheckout));
    /// A fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn tmp(tag: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("read-at-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An empty repository at `dir`, made without the user's git config.
    fn init(dir: &Path, kind: gix::create::Kind) {
        let options = gix::open::Options::isolated();
        gix::ThreadSafeRepository::init_opts(dir, kind, Default::default(), options).unwrap();
    }

    /// A checkout in a fresh scratch dir, `config` added to its own.
    fn checkout(tag: &str, config: &str) -> PathBuf {
        use std::io::Write;
        let root = tmp(tag);
        init(&root, gix::create::Kind::WithWorktree);
        let own = root.join(".git/config");
        let mut own = std::fs::File::options().append(true).open(own).unwrap();
        own.write_all(config.as_bytes()).unwrap();
        root
    }

    /// D642: the folder's own `.git` and nothing else; a folder below a
    /// checkout is none, and neither is its git dir.
    #[test]
    fn open_exact_dir_only() {
        let root = checkout("exact", "");
        std::fs::create_dir_all(root.join("sub/deep")).unwrap();
        let repo = open(&root).unwrap();
        assert_eq!(repo.repo.refs.git_dir(), root.join(".git"));
        for folder in ["sub", "sub/deep", ".git"] {
            assert_eq!(open(&root.join(folder)).err(), NO_CHECKOUT, "{folder}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A folder without a `.git` is no checkout, also when the folder itself
    /// is a (bare) git dir (review L4).
    #[test]
    fn open_no_git_entry() {
        let root = tmp("no-git");
        std::fs::create_dir_all(root.join("empty")).unwrap();
        init(&root.join("bare"), gix::create::Kind::Bare);
        for folder in ["empty", "bare", "absent"] {
            assert_eq!(open(&root.join(folder)).err(), NO_CHECKOUT, "{folder}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A `.git` that is there but cannot be used: refused by `git_dirs`
    /// (D665), or not a repository.
    #[test]
    fn open_error_is_unusable() {
        let root = checkout("error", "");
        std::fs::write(root.join(".git/commondir"), "../../other/.git\n").unwrap();
        std::fs::create_dir_all(root.join("dir/.git")).unwrap();
        std::fs::create_dir_all(root.join("large")).unwrap();
        let large = "x".repeat(crate::git::GIT_FILE_CAP as usize + 1);
        std::fs::write(root.join("large/.git"), large).unwrap();
        for folder in ["", "dir", "large"] {
            assert_eq!(open(&root.join(folder)).err(), Some(OPEN), "{folder:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// D664: only the repository's own config file is read; its includes,
    /// the user's and the system's are not.
    #[test]
    fn open_isolated_config_files_only() {
        let root = tmp("isolated");
        let (always, here) = (root.join("always.inc"), root.join("here.inc"));
        for file in [&always, &here] {
            std::fs::write(file, "[core]\n\tsshCommand = included\n").unwrap();
        }
        let config = format!(
            "[include]\n\tpath = {}\n[includeIf \"gitdir:{}/\"]\n\tpath = {}\n",
            always.display(),
            root.display(),
            here.display()
        );
        let root = root.join("repo");
        init(&root, gix::create::Kind::WithWorktree);
        let own = root.join(".git/config");
        let text = std::fs::read_to_string(&own).unwrap() + &config;
        std::fs::write(&own, text).unwrap();
        assert_eq!(open(&root).unwrap().config_files(), [own]);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    /// D664: no environment variable, no other config or attributes file.
    #[test]
    fn open_permissions_isolated() {
        let root = checkout("permissions", "");
        let repo = open(&root).unwrap().repo.to_thread_local();
        let want = gix::open::Permissions::isolated();
        assert_eq!(repo.open_options().permissions, want);
        let _ = std::fs::remove_dir_all(root);
    }

    /// D663, D664: our settings win over the repository's.
    #[test]
    fn open_overrides_win() {
        let config = "[core]\n\tuseReplaceRefs = true\n[gitoxide \"objects\"]\n\tallocLimit = 0\n";
        let root = checkout("overrides", config);
        let repo = open(&root).unwrap().repo.to_thread_local();
        let config = repo.config_snapshot();
        assert_eq!(config.boolean("core.useReplaceRefs"), Some(false));
        let limit = config.integer("gitoxide.objects.allocLimit");
        assert_eq!(limit, Some(64 << 20));
        let _ = std::fs::remove_dir_all(root);
    }

    /// D643: `config` is read as git does: names in any case, values exact, the
    /// last one counts, a section with a subsection is another one.
    #[test]
    fn extensions_detected() {
        let (reftable, sha256) = (Some(Unusable::Reftable), Some(Unusable::Sha256));
        for (config, want) in [
            ("", None),
            ("[core]\n\trepositoryformatversion = 0\n", None),
            ("[extensions]\n\trefStorage = files\n", None),
            ("[extensions]\n\tobjectFormat = sha1\n", None),
            ("[extensions]\n\tnoop = 1\n\tworktreeConfig\n", None),
            ("[extensions]\n\trefStorage = reftable\n", reftable),
            ("[EXTENSIONS]\nREFSTORAGE=reftable", reftable),
            ("[extensions] refstorage = \"reftable\" ; x\n", reftable),
            ("[extensions]\n\trefStorage = ref\\\ntable\n", reftable),
            // Whatever comes after them, and a key without a value.
            ("[extensions]\n\trefStorage = other\n", reftable),
            ("[extensions]\n\trefStorage\n", reftable),
            ("[extensions]\n\tobjectFormat = sha256\n", sha256),
            ("[Extensions]\n\tObjectFormat = \"sha256\" # x\n", sha256),
            (
                "[extensions]\n\trefStorage = files\n[core]\n[extensions]\n\trefStorage = reftable\n",
                reftable,
            ),
            (
                "[extensions]\n\trefStorage = reftable\n\trefStorage = files\n",
                None,
            ),
            ("# [extensions]\n#\trefStorage = reftable\n", None),
            ("[extensions]\n\t; objectFormat = sha256\n", None),
            ("[core]\n\trefStorage = reftable\n", None),
            ("[extensions \"x\"]\n\trefStorage = reftable\n", None),
            (
                "[core]\n\tx = \"[extensions]\\n refStorage = reftable\"\n",
                None,
            ),
            ("[extensions\n\trefStorage = files\n", Some(Unusable::Open)),
        ] {
            assert_eq!(extensions(config), want, "{config:?}");
        }
    }

    /// D643: a partial clone is one with a promisor remote.
    #[test]
    fn open_records_promisor() {
        for (tag, config, want) in [
            ("none", "[remote \"origin\"]\n\turl = u\n", false),
            ("off", "[remote \"origin\"]\n\tpromisor = false\n", false),
            (
                "on",
                "[remote \"a\"]\n\turl = u\n[remote \"b\"]\n\tpromisor = true\n",
                true,
            ),
            ("bare-key", "[remote \"origin\"]\n\tpromisor\n", true),
            ("extension", "[extensions]\n\tpartialClone = origin\n", true),
        ] {
            let root = checkout(&format!("promisor-{tag}"), config);
            assert_eq!(open(&root).unwrap().promisor, want, "{tag}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// [`locate`] over repositories of the fixture builder (T4).
#[cfg(all(test, feature = "local", feature = "test-support", feature = "yaml"))]
mod locate_tests {
    use super::*;
    use crate::test_support::repo::{Mode, Repo as Fixture};

    /// In every commit made here.
    const FILE: &str = "ci/a.yml";

    /// A repository in a fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn fixture(tag: &str) -> Fixture {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("locate-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Fixture::init(&dir.join("main"))
    }

    fn cleanup(f: Fixture) {
        let _ = std::fs::remove_dir_all(f.root().parent().unwrap());
    }

    /// [`locate_within`] what is left of the count `used`, in any time.
    fn counted(
        r: &Repo,
        git_ref: Option<&str>,
        path: &str,
        used: &mut u64,
    ) -> Result<Located, GitReadError> {
        let mut work = Work {
            bytes: *used,
            ..Work::default()
        };
        let found = locate_within(r, git_ref, path, &mut work);
        *used = work.bytes;
        found
    }

    /// Commits of their own, each with [`FILE`].
    fn commits<const N: usize>(f: &Fixture) -> [String; N] {
        std::array::from_fn(|n| f.commit(&[(FILE, &format!("n: {n}\n"))]))
    }

    type Found = Result<(String, String), GitReadError>;

    /// The ref and commit [`FILE`] of the checkout `dir` is found at.
    fn at(dir: &Path, git_ref: Option<&str>) -> Found {
        locate(&open(dir)?, git_ref, FILE).map(|l| (l.refname, l.commit))
    }

    fn found(refname: &str, commit: &str) -> Found {
        Ok((refname.to_owned(), commit.to_owned()))
    }

    /// VD50: a tag and branches of one name.
    #[test]
    fn locate_tag_before_branch() {
        let f = fixture("tag-first");
        let [tag, remote, head] = commits(&f);
        f.tag("v1", &tag);
        f.remote_ref("v1", &remote);
        f.branch("v1", &head);
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &tag));
        cleanup(f);
    }

    /// VD50: the branch as last fetched, not the user's own.
    #[test]
    fn locate_remote_before_head() {
        let f = fixture("remote-first");
        let [remote, head, only_head] = commits(&f);
        f.remote_ref("group/x", &remote);
        f.branch("group/x", &head);
        f.branch("mine", &only_head);
        let root = f.root();
        let want = found("refs/remotes/origin/group/x", &remote);
        assert_eq!(at(root, Some("group/x")), want);
        assert_eq!(at(root, Some("mine")), found("refs/heads/mine", &only_head));
        cleanup(f);
    }

    /// VD50: a full SHA is a commit, unless a ref has that name.
    #[test]
    fn locate_sha_last() {
        let f = fixture("sha-last");
        let [named, plain, head] = commits(&f);
        f.branch(&named, &head);
        let root = f.root();
        let want = found(&format!("refs/heads/{named}"), &head);
        assert_eq!(at(root, Some(&named)), want);
        assert_eq!(at(root, Some(&plain)), found(&plain, &plain));
        // Not in this checkout: the next source may have it.
        assert_eq!(at(root, Some(&"0".repeat(40))), Err(NO_REF));
        cleanup(f);
    }

    /// D644: a name or a full SHA, nothing git would compute.
    #[test]
    fn locate_revspec_refused() {
        let f = fixture("revspec");
        let [first, second] = commits(&f);
        f.branch("main", &second);
        f.remote_ref("main", &second);
        f.origin_head("refs/remotes/origin/main");
        let upper = first.to_uppercase();
        for git_ref in [
            "main~1",
            "main^",
            "main^{commit}",
            "main:ci/a.yml",
            "main@{0}",
            "HEAD",
            "@",
            "origin/main",
            "refs/heads/main",
            &first[..8],
            &upper,
            "",
        ] {
            assert_eq!(at(f.root(), Some(git_ref)), Err(NO_REF), "{git_ref:?}");
        }
        assert!(at(f.root(), Some("main")).is_ok());
        cleanup(f);
    }

    /// D644: ref text comes from any repository; it names nothing outside
    /// `refs/`, and nothing git would take for an option.
    #[test]
    fn locate_ref_traversal_refused() {
        let f = fixture("traversal");
        let [c] = commits(&f);
        f.ref_file("outside", &format!("{c}\n"));
        f.tag("-x", &c);
        f.tag("a/b", &c);
        let long = |n: usize| format!("{}/{}", "a".repeat(100), "b".repeat(n - 101));
        for n in [255, 256] {
            f.tag(&long(n), &c);
        }
        #[cfg(unix)]
        f.tag("a\nb", &c);
        let absolute = f.git_dir().join("outside");
        for git_ref in [
            "../../outside",
            "../../config",
            "a/../a/b",
            "a/./b",
            "/a/b",
            "a//b",
            "a/b/",
            absolute.to_str().unwrap(),
            "-x",
            "a\nb",
            "a\0b",
            "\u{7f}",
            ".",
            "..",
            &long(256),
            &"x".repeat(5000),
        ] {
            assert_eq!(at(f.root(), Some(git_ref)), Err(NO_REF), "{git_ref:?}");
        }
        assert!(at(f.root(), Some("a/b")).is_ok());
        assert!(at(f.root(), Some(&long(255))).is_ok());
        cleanup(f);
    }

    /// Property (VD50): whichever of the four are there, the first in order
    /// wins, and `refname` names it.
    #[test]
    fn locate_ref_order() {
        let f = fixture("order");
        // Each subset has a name of its own: the SHA of a commit, which is
        // there when the subset has the SHA.
        let cases: Vec<_> = (0..16_u8)
            .map(|set| {
                let [name, tag, remote, head] = commits(&f);
                let mut want = Vec::new();
                if set & 1 != 0 {
                    f.tag(&name, &tag);
                    want.push(found(&format!("refs/tags/{name}"), &tag));
                }
                if set & 2 != 0 {
                    f.remote_ref(&name, &remote);
                    want.push(found(&format!("refs/remotes/origin/{name}"), &remote));
                }
                if set & 4 != 0 {
                    f.branch(&name, &head);
                    want.push(found(&format!("refs/heads/{name}"), &head));
                }
                if set & 8 != 0 {
                    want.push(found(&name, &name));
                } else {
                    f.remove_object(&name);
                }
                (set, name, want.into_iter().next().unwrap_or(Err(NO_REF)))
            })
            .collect();
        for (set, name, want) in cases {
            assert_eq!(at(f.root(), Some(&name)), want, "{set:04b}");
        }
        cleanup(f);
    }

    /// A folder of refs is no ref: tags `v1/x` beside a branch `v1`.
    #[test]
    fn locate_ref_folder_is_no_ref() {
        let f = fixture("folder");
        let [tag, head] = commits(&f);
        f.tag("v1/x", &tag);
        f.branch("v1", &head);
        assert_eq!(at(f.root(), Some("v1")), found("refs/heads/v1", &head));
        assert_eq!(at(f.root(), Some("v1/x/y")), Err(NO_REF));
        cleanup(f);
    }

    /// Only the exact name is looked up, whatever the repository's config
    /// says: `gix` would try more places, and move all refs to a namespace.
    #[test]
    fn locate_exact_name_only() {
        let f = fixture("exact");
        let [c, other] = commits(&f);
        f.tag("v1", &c);
        f.config("gitoxide.core.refsNamespace", "ns");
        for name in [
            "refs/namespaces/ns/refs/tags/v1",
            "tags/refs/tags/v2",
            "refs/tags/refs/tags/v2",
            "remotes/refs/tags/v2/HEAD",
        ] {
            f.ref_file(name, &format!("{other}\n"));
        }
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &c));
        assert_eq!(at(f.root(), Some("v2")), Err(NO_REF));
        cleanup(f);
    }

    /// A ref that is there but cannot be read never falls through to a later
    /// one (D663).
    #[test]
    fn locate_broken_ref_is_unusable() {
        let f = fixture("broken");
        let [c] = commits(&f);
        for (name, content) in [
            ("empty", String::new()),
            ("text", "no id\n".to_owned()),
            ("short", c[..39].to_owned()),
            ("large", " ".repeat(crate::git::GIT_FILE_CAP as usize + 1)),
        ] {
            f.branch(name, &c);
            f.ref_file(&format!("refs/tags/{name}"), &content);
            assert_eq!(at(f.root(), Some(name)), Err(OPEN), "{name}");
        }
        cleanup(f);
    }

    /// D644: no ref is the remote's default branch, as last fetched; not the
    /// branch checked out here.
    #[test]
    fn locate_origin_head() {
        let f = fixture("origin-head");
        let [remote, local] = commits(&f);
        let name = "refs/remotes/origin/HEAD";
        f.branch("main", &local);
        assert_eq!(at(f.root(), None), Err(NO_REF));
        f.origin_head("refs/remotes/origin/main");
        assert_eq!(at(f.root(), None), Err(NO_REF), "its branch is gone");
        f.remote_ref("main", &remote);
        assert_eq!(at(f.root(), None), found(name, &remote));
        f.ref_file(name, &format!("{local}\n"));
        assert_eq!(at(f.root(), None), found(name, &local), "not symbolic");
        cleanup(f);
    }

    /// D644: at most [`SYMREF_DEPTH`] symbolic refs, so a loop ends; none
    /// leads out of `refs/`.
    #[test]
    fn locate_symref_loop_no_ref() {
        let f = fixture("symref-loop");
        let [c] = commits(&f);
        let origin = |name: &str| format!("refs/remotes/origin/{name}");
        f.origin_head(&origin("HEAD"));
        assert_eq!(at(f.root(), None), Err(NO_REF), "itself");
        f.origin_head(&origin("a"));
        f.symref(&origin("a"), &origin("HEAD"));
        assert_eq!(at(f.root(), None), Err(NO_REF), "a pair");
        // HEAD -> 4 -> … -> 1 -> 0: five symbolic refs, then six.
        f.remote_ref("0", &c);
        for n in 1..=SYMREF_DEPTH {
            f.symref(&origin(&n.to_string()), &origin(&(n - 1).to_string()));
        }
        f.origin_head(&origin(&(SYMREF_DEPTH - 1).to_string()));
        assert_eq!(at(f.root(), None), found(&origin("HEAD"), &c));
        f.origin_head(&origin(&SYMREF_DEPTH.to_string()));
        assert_eq!(at(f.root(), None), Err(NO_REF), "one too many");
        f.branch("main", &c);
        f.origin_head("HEAD");
        assert_eq!(at(f.root(), None), Err(NO_REF), "the checkout's HEAD");
        cleanup(f);
    }

    /// D644: an annotated tag, and a tag of a tag, is the commit below it.
    #[test]
    fn locate_annotated_tag_peeled() {
        let f = fixture("annotated");
        let [c, head] = commits(&f);
        let tag = f.annotated_tag("v1", &c);
        f.annotated_tag("v1-signed", &tag);
        f.branch("v1", &head);
        for name in ["v1", "v1-signed"] {
            let want = found(&format!("refs/tags/{name}"), &c);
            assert_eq!(at(f.root(), Some(name)), want);
        }
        assert_eq!(at(f.root(), Some(&tag)), found(&tag, &c), "by its SHA");
        cleanup(f);
    }

    /// D644: a tag of a file or a folder names no commit; the branch of that
    /// name is not taken for it.
    #[test]
    fn locate_tag_of_blob_no_ref() {
        let f = fixture("tag-of-blob");
        let [c] = commits(&f);
        let blob = f.blob("b");
        let tree = f.tree(&[]);
        for (name, id) in [("blob", &blob), ("tree", &tree)] {
            let noted = format!("{name}-noted");
            f.tag(name, id);
            f.annotated_tag(&noted, id);
            for name in [name, &noted] {
                f.branch(name, &c);
                assert_eq!(at(f.root(), Some(name)), Err(NO_REF), "{name}");
            }
            assert_eq!(at(f.root(), Some(id)), Err(NO_REF), "{name} by its SHA");
        }
        cleanup(f);
    }

    /// D663: at most [`PEEL_DEPTH`] tag objects.
    #[test]
    fn locate_tag_chain_depth() {
        let f = fixture("tag-chain");
        let [c] = commits(&f);
        let mut id = c.clone();
        for n in 1..=PEEL_DEPTH + 1 {
            id = f.annotated_tag(&n.to_string(), &id);
        }
        let last = PEEL_DEPTH.to_string();
        let want = found(&format!("refs/tags/{last}"), &c);
        assert_eq!(at(f.root(), Some(&last)), want);
        let deeper = (PEEL_DEPTH + 1).to_string();
        assert_eq!(at(f.root(), Some(&deeper)), Err(NO_REF));
        cleanup(f);
    }

    /// Refs of a clone or after `git gc` are in `packed-refs`: the same order,
    /// and a ref's own file is newer than its packed line.
    #[test]
    fn locate_packed_refs() {
        let f = fixture("packed");
        let [tag, remote, head, moved] = commits(&f);
        f.tag("v1", &tag);
        f.annotated_tag("v2", &tag);
        f.remote_ref("main", &remote);
        f.remote_ref("next", &remote);
        f.origin_head("refs/remotes/origin/main");
        f.pack_refs();
        f.branch("v1", &head);
        f.remote_ref("next", &moved);
        for (git_ref, name, commit) in [
            (Some("v1"), "refs/tags/v1", &tag),
            (Some("v2"), "refs/tags/v2", &tag),
            (Some("main"), "refs/remotes/origin/main", &remote),
            (Some("next"), "refs/remotes/origin/next", &moved),
            (None, "refs/remotes/origin/HEAD", &remote),
        ] {
            assert_eq!(at(f.root(), git_ref), found(name, commit), "{git_ref:?}");
        }
        assert_eq!(at(f.root(), Some("v3")), Err(NO_REF));
        cleanup(f);
    }

    /// A linked worktree has its main checkout's refs, loose and packed; a
    /// ref in its own git dir is not one git would read.
    #[test]
    fn locate_worktree_commondir() {
        let f = fixture("worktree");
        let [packed, loose, own] = commits(&f);
        f.remote_ref("main", &packed);
        f.origin_head("refs/remotes/origin/main");
        f.pack_refs();
        f.tag("v1", &loose);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        f.ref_file("worktrees/wt/refs/tags/v1", &format!("{own}\n"));
        f.ref_file("worktrees/wt/refs/tags/v2", &format!("{own}\n"));
        assert_eq!(at(&wt, Some("v1")), found("refs/tags/v1", &loose));
        assert_eq!(at(&wt, Some("v2")), Err(NO_REF));
        assert_eq!(at(&wt, None), found("refs/remotes/origin/HEAD", &packed));
        cleanup(f);
    }

    /// D663: a commit or tag object over [`HEADER_CAP`] is refused by its
    /// header. Both are well formed: only the cap refuses them.
    #[test]
    fn hostile_huge_commit_header() {
        let f = fixture("huge-commit");
        let [c] = commits(&f);
        let who = "a <a@example.com> 1700000000 +0000";
        let tree = f.tree(&[(FILE, Mode::File, &f.blob("n: 0\n"))]);
        let object = |kind: &str, head: String, size: usize| {
            let text = head.clone() + &"x".repeat(size - head.len());
            f.raw_object(kind, text.as_bytes())
        };
        let commit = |size| {
            let head = format!("tree {tree}\nauthor {who}\ncommitter {who}\n\n");
            object("commit", head, size)
        };
        let tag = |size| {
            let head = format!("object {c}\ntype commit\ntag t\ntagger {who}\n\n");
            object("tag", head, size)
        };
        let cap = HEADER_CAP as usize;
        let full = commit(cap);
        f.tag("commit-full", &full);
        f.tag("commit-over", &commit(cap + 1));
        f.tag("commit-huge", &commit(2 << 20));
        f.tag("tag-full", &tag(cap));
        f.tag("tag-over", &tag(cap + 1));
        for (name, want) in [
            ("commit-full", found("refs/tags/commit-full", &full)),
            ("commit-over", Err(OPEN)),
            ("commit-huge", Err(OPEN)),
            ("tag-full", found("refs/tags/tag-full", &c)),
            ("tag-over", Err(OPEN)),
        ] {
            assert_eq!(at(f.root(), Some(name)), want, "{name}");
        }
        cleanup(f);
    }

    /// Runs `read` on a thread of its own, so that one that blocks fails the
    /// test after 10 s and does not hang it.
    fn in_time<T: Send + 'static>(read: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(read()));
        let time = std::time::Duration::from_secs(10);
        rx.recv_timeout(time).expect("locate hangs")
    }

    /// [`at`], [`in_time`].
    fn at_in_time(dir: &Path, git_ref: &'static str) -> Found {
        let dir = dir.to_owned();
        in_time(move || at(&dir, Some(git_ref)))
    }

    /// Makes a FIFO at `path`; `false`: this system has no `mkfifo`.
    #[cfg(unix)]
    fn fifo(path: &Path) -> bool {
        let made = std::process::Command::new("mkfifo").arg(path).status();
        let made = made.is_ok_and(|s| s.success());
        if !made {
            eprintln!("skipped: no mkfifo");
        }
        made
    }

    /// D663: a FIFO as a ref is refused, not opened; so is a link, also one to
    /// a good ref.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_ref_no_hang() {
        let f = fixture("fifo-ref");
        let [c] = commits(&f);
        for name in ["v1", "v2", "v3"] {
            f.branch(name, &c);
        }
        // Not a place where the tag `v3` could be.
        f.ref_file("tags/refs/tags/x", "");
        for (fifo, name, want) in [
            ("refs/tags/v1", "v1", Err(OPEN)),
            ("tags/refs/tags/v3", "v3", found("refs/heads/v3", &c)),
        ] {
            if !self::fifo(&f.git_dir().join(fifo)) {
                break;
            }
            assert_eq!(at_in_time(f.root(), name), want, "{fifo}");
        }
        let link = f.git_dir().join("refs/tags/v2");
        std::os::unix::fs::symlink("../heads/v2", link).unwrap();
        assert_eq!(at_in_time(f.root(), "v2"), Err(OPEN));
        cleanup(f);
    }

    fn lacks(promisor: bool) -> Found {
        let why = Unusable::LacksObject { promisor };
        Err(GitReadError::Unusable(why))
    }

    /// D643: a repository whose refs are in a reftable has no ref where `gix`
    /// looks: it would find none and say so.
    #[test]
    fn unusable_reftable() {
        let f = fixture("reftable");
        f.config("core.repositoryFormatVersion", "1");
        f.config("extensions.refStorage", "reftable");
        // As git writes it, for a git that does not know the extension.
        f.ref_file("HEAD", "ref: refs/heads/.invalid\n");
        let want = Err(GitReadError::Unusable(Unusable::Reftable));
        assert_eq!(at(f.root(), Some("v1")), want);
        cleanup(f);
    }

    #[test]
    fn unusable_sha256() {
        let f = fixture("sha256");
        f.config("core.repositoryFormatVersion", "1");
        f.config("extensions.objectFormat", "sha256");
        let want = Err(GitReadError::Unusable(Unusable::Sha256));
        assert_eq!(at(f.root(), Some("v1")), want);
        cleanup(f);
    }

    /// A linked worktree has the config of its common dir; a `config` in its
    /// own git dir is not one git would read.
    #[test]
    fn unusable_worktree_common_config() {
        let f = fixture("worktree-config");
        let [c] = commits(&f);
        f.tag("v1", &c);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        let own = "[extensions]\n\tobjectFormat = sha256\n";
        f.ref_file("worktrees/wt/config", own);
        assert_eq!(at(&wt, Some("v1")), found("refs/tags/v1", &c));
        f.config("core.repositoryFormatVersion", "1");
        f.config("extensions.refStorage", "reftable");
        let want = Err(GitReadError::Unusable(Unusable::Reftable));
        assert_eq!(at(&wt, Some("v1")), want);
        cleanup(f);
    }

    /// S42: a partial clone has the ref but not every object.
    #[test]
    fn unusable_missing_blob_partial() {
        for (tag, key, value) in [
            ("promisor", "remote.origin.promisor", "true"),
            ("extension", "extensions.partialClone", "origin"),
        ] {
            let f = fixture(&format!("partial-{tag}"));
            f.config(key, value);
            let blob = f.blob("b");
            f.annotated_tag("noted", &blob);
            f.remove_object(&blob);
            assert_eq!(at(f.root(), Some("noted")), lacks(true), "{tag}");
            // As `--filter=blob:none` and `--filter=tree:0` leave it.
            let file = f.blob("n: 0\n");
            let tree = f.tree(&[(FILE, Mode::File, &file)]);
            f.tag("v1", &f.commit_tree(&tree));
            assert!(at(f.root(), Some("v1")).is_ok());
            for id in [&file, &tree] {
                f.remove_object(id);
                assert_eq!(at(f.root(), Some("v1")), lacks(true), "{tag} {id}");
            }
            cleanup(f);
        }
    }

    /// The same without a promisor remote: a damaged checkout.
    #[test]
    fn unusable_missing_commit_not_partial() {
        let f = fixture("missing-commit");
        let [c, tagged] = commits(&f);
        f.tag("v1", &c);
        f.branch("v1", &tagged);
        let tag = f.annotated_tag("v2", &tagged);
        for id in [&c, &tag] {
            f.remove_object(id);
        }
        for name in ["v1", "v2"] {
            assert_eq!(at(f.root(), Some(name)), lacks(false), "{name}");
        }
        cleanup(f);
    }

    /// D663: a git file that is a link is not read, whatever it leads to:
    /// `gix` would read `/dev/zero` until the memory is full. The link to a
    /// good file comes first, so that the test never does this itself.
    #[cfg(unix)]
    #[test]
    fn hostile_dev_zero_packed_refs() {
        let f = fixture("dev-zero");
        let [c] = commits(&f);
        f.tag("v1", &c);
        f.pack_refs();
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &c));
        let packed = f.git_dir().join("packed-refs");
        std::fs::rename(&packed, packed.with_extension("good")).unwrap();
        for target in ["packed-refs.good", "/dev/zero"] {
            let _ = std::fs::remove_file(&packed);
            std::os::unix::fs::symlink(target, &packed).unwrap();
            assert_eq!(at_in_time(f.root(), "v1"), Err(OPEN), "{target}");
        }
        cleanup(f);
    }

    /// D663: a FIFO in the place of a git file is refused, not opened: in the
    /// checkout's own git dir and in the common dir of a linked worktree.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_head() {
        let f = fixture("fifo-head");
        let [c] = commits(&f);
        f.tag("v1", &c);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        let shared = [f.root(), &wt];
        for (file, seen_by) in [
            ("HEAD", &shared[..]),
            ("config", &shared),
            ("packed-refs", &shared),
            ("objects/info/alternates", &shared),
            ("worktrees/wt/HEAD", &shared[1..]),
        ] {
            let path = f.git_dir().join(file);
            let kept = std::fs::read(&path).ok();
            let _ = std::fs::remove_file(&path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            if !fifo(&path) {
                break;
            }
            for dir in seen_by {
                let dir_name = dir.file_name().unwrap();
                assert_eq!(at_in_time(dir, "v1"), Err(OPEN), "{file} {dir_name:?}");
            }
            std::fs::remove_file(&path).unwrap();
            if let Some(kept) = kept {
                std::fs::write(&path, kept).unwrap();
            }
        }
        for dir in shared {
            assert_eq!(at(dir, Some("v1")), found("refs/tags/v1", &c));
        }
        cleanup(f);
    }

    /// D667: `config.worktree`, which `gix` reads where the config asks for it.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_config_worktree() {
        let f = fixture("fifo-config-worktree");
        let [c] = commits(&f);
        f.tag("v1", &c);
        f.config("extensions.worktreeConfig", "true");
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &c));
        if fifo(&f.git_dir().join("config.worktree")) {
            assert_eq!(at_in_time(f.root(), "v1"), Err(OPEN));
        }
        cleanup(f);
    }

    /// D667: `gitdir`, by which `gix` knows the git dir of a linked worktree.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_worktree_gitdir() {
        let f = fixture("fifo-gitdir");
        let [c] = commits(&f);
        f.tag("v1", &c);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        assert_eq!(at(&wt, Some("v1")), found("refs/tags/v1", &c));
        let gitdir = f.git_dir().join("worktrees/wt/gitdir");
        std::fs::remove_file(&gitdir).unwrap();
        if fifo(&gitdir) {
            assert_eq!(at_in_time(&wt, "v1"), Err(OPEN));
        }
        cleanup(f);
    }

    /// D667, D665: the common dir `gix` opens is the one [`git_dirs`] shows
    /// the caller, whose owner was checked; also where the two could read
    /// `commondir` differently.
    #[test]
    fn open_commondir_no_divergence() {
        let f = fixture("commondir");
        let [c] = commits(&f);
        f.tag("v1", &c);
        let wt = f.root().with_file_name("wt");
        f.worktree(&wt);
        let own = f.git_dir().join("worktrees/wt");
        let main = f.git_dir().to_str().unwrap().to_owned();
        // As git reads ` /…/main/.git`: a path in the worktree's git dir.
        let other = own.join(" ").join(f.root().strip_prefix("/").unwrap());
        let other = Fixture::init(&other);
        let hidden = other.commit(&[(FILE, "hidden: 1\n")]);
        other.tag("v1", &hidden);
        for (text, want) in [
            (format!("{main} \t\r\n"), &c),
            (format!(" {main}\n"), &hidden),
        ] {
            f.ref_file("worktrees/wt/commondir", &text);
            let shown = git_dirs(&wt, |_| true).unwrap().common.unwrap();
            let opened = open(&wt).unwrap().repo.to_thread_local();
            let real = |p: &Path| p.canonicalize().ok();
            assert_eq!(real(opened.common_dir()), real(&shown), "{text:?}");
            assert_eq!(at(&wt, Some("v1")), found("refs/tags/v1", want), "{text:?}");
        }
        // Not UTF-8: no common dir for us, one for `gix`.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            let name = std::ffi::OsStr::from_bytes(b"c\xff");
            std::fs::rename(other.git_dir(), own.join(name)).unwrap();
            std::fs::write(own.join("commondir"), name.as_bytes()).unwrap();
            assert_eq!(open(&wt).err(), Some(OPEN));
        }
        cleanup(f);
    }

    /// Fixtures beside `f`, each with the objects of the next one as its
    /// alternate; `f` is the first. The commit is in the last one only.
    fn alternates_chain(f: &Fixture, len: usize) -> (Vec<Fixture>, String) {
        let dir = |n: usize| f.root().with_file_name(format!("{len}-{n}"));
        let chain: Vec<_> = (1..=len).map(|n| Fixture::init(&dir(n))).collect();
        let [c] = commits(&chain[len - 1]);
        for (from, to) in std::iter::once(f).chain(&chain).zip(&chain) {
            let objects = to.git_dir().join("objects");
            let text = format!("{}\n", objects.display());
            from.ref_file("objects/info/alternates", &text);
        }
        f.tag("v1", &c);
        (chain, c)
    }

    /// D667: a checkout with another one's objects (`git clone --shared`).
    #[test]
    fn alternates_single() {
        let f = fixture("alternates");
        let (chain, c) = alternates_chain(&f, 1);
        let objects = chain[0].git_dir().join("objects");
        for text in [
            format!("{}\n", objects.display()),
            format!("# x\n\n\"{}\"", objects.display()),
            "../../../1-1/.git/objects".to_owned(),
        ] {
            f.ref_file("objects/info/alternates", &text);
            assert_eq!(
                at(f.root(), Some("v1")),
                found("refs/tags/v1", &c),
                "{text}"
            );
        }
        cleanup(f);
    }

    /// D667: the alternates of an alternate are checked like the checkout's.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_alternates_chain() {
        let f = fixture("fifo-alternates");
        let (chain, _) = alternates_chain(&f, 2);
        let last = chain[1].git_dir().join("objects");
        // `gix` takes a relative path from the checkout's own folder, also in
        // the file of another one.
        let relative = f.git_dir().join("objects/x");
        for (folder, name) in [(&last, last.to_str().unwrap()), (&relative, "x")] {
            chain[0].ref_file("objects/info/alternates", name);
            std::fs::create_dir_all(folder.join("info")).unwrap();
            if fifo(&folder.join("info/alternates")) {
                assert_eq!(at_in_time(f.root(), "v1"), Err(OPEN), "{name}");
            }
        }
        cleanup(f);
    }

    /// Security review 1, L1 (D699): a FIFO in place of a pack or of a loose
    /// object is not opened, in the checkout's own objects and in another
    /// one's; a multi-pack index can also name a pack outside its folder.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_pack() {
        let lost = "1".repeat(40);
        for (tag, pack) in [("own", "pack-1.idx"), ("outside", "../../x/pack-1.idx")] {
            for behind in [false, true] {
                let f = fixture(&format!("fifo-pack-{tag}-{behind}"));
                let (chain, _) = alternates_chain(&f, 1);
                let holder = if behind { &chain[0] } else { &f };
                holder.multi_pack_index(pack, &[(&lost, 12)]);
                let fifo = holder.git_dir().join("objects/pack").join(pack);
                std::fs::create_dir_all(holder.git_dir().join("x")).unwrap();
                f.tag("v1", &lost);
                if self::fifo(&fifo.with_extension("pack")) {
                    assert_eq!(at_in_time(f.root(), "v1"), lacks(false), "{tag} {behind}");
                }
                cleanup(f);
            }
        }
    }

    /// The same for a pack or an index found in the folder: `gix` takes
    /// regular files only.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_pack_without_multi_pack_index() {
        for ending in ["pack", "idx"] {
            let f = fixture(&format!("fifo-{ending}"));
            let c = f.commit(&[(FILE, "a: 1\n")]);
            f.tag("v1", &c);
            f.pack("1", &[(&c, None)]);
            assert!(read_v1(f.root()).is_ok());
            let file = f.git_dir().join("objects/pack/pack-1");
            std::fs::remove_file(file.with_extension(ending)).unwrap();
            if fifo(&file.with_extension(ending)) {
                assert_eq!(at_in_time(f.root(), "v1"), lacks(false), "{ending}");
            }
            cleanup(f);
        }
    }

    /// The same for a loose object: `gix` takes a regular file only.
    #[cfg(unix)]
    #[test]
    fn hostile_fifo_loose_object() {
        let lost = "1".repeat(40);
        for behind in [false, true] {
            let f = fixture(&format!("fifo-loose-{behind}"));
            let (chain, _) = alternates_chain(&f, 1);
            let holder = if behind { &chain[0] } else { &f };
            let folder = holder.git_dir().join("objects/11");
            std::fs::create_dir_all(&folder).unwrap();
            f.tag("v1", &lost);
            if fifo(&folder.join(&lost[2..])) {
                assert_eq!(at_in_time(f.root(), "v1"), lacks(false), "{behind}");
            }
            cleanup(f);
        }
    }

    /// Security review 1, L2 (D664): an object with another one's bytes is
    /// refused, whichever of the four it is, in the checkout's own objects and
    /// in another one's (`git clone --reference`).
    #[test]
    fn forged_object_refused() {
        for behind in [false, true] {
            for what in ["tag", "commit", "tree", "blob"] {
                let f = fixture(&format!("forged-{what}-{behind}"));
                let (chain, _) = alternates_chain(&f, 1);
                let holder = if behind { &chain[0] } else { &f };
                let chain_of = |text: &str| {
                    let blob = holder.blob(text);
                    let tree = holder.tree(&[(FILE, Mode::File, &blob)]);
                    let commit = holder.commit_tree(&tree);
                    let tag = holder.annotated_tag(&text[..1], &commit);
                    [
                        ("tag", tag),
                        ("commit", commit),
                        ("tree", tree),
                        ("blob", blob),
                    ]
                };
                let (good, bad) = (chain_of("good: 1\n"), chain_of("bad: 2\n"));
                f.tag("v1", &good[0].1);
                assert_eq!(&*read_v1(f.root()).unwrap().1, "good: 1\n");
                let id = |of: &[(&str, String); 4]| {
                    let found = of.iter().find(|(kind, _)| *kind == what);
                    found.unwrap().1.clone()
                };
                holder.forge_object(&id(&good), &id(&bad));
                assert_eq!(read_v1(f.root()), Err(OPEN), "{what} {behind}");
                cleanup(f);
            }
        }
    }

    /// D667: at most [`ALTERNATES_DEPTH`] alternates in a chain, so a loop
    /// ends, and [`ALTERNATES_MAX`] in all.
    #[test]
    fn hostile_alternates_excess() {
        let f = fixture("alternates-excess");
        let (chain, c) = alternates_chain(&f, ALTERNATES_DEPTH);
        let v1 = found("refs/tags/v1", &c);
        assert_eq!(at(f.root(), Some("v1")), v1);
        let objects = |f: &Fixture| format!("{}\n", f.git_dir().join("objects").display());
        let last = &chain[ALTERNATES_DEPTH - 1];
        last.ref_file("objects/info/alternates", &objects(&f));
        assert_eq!(at_in_time(f.root(), "v1"), Err(OPEN), "a loop");
        alternates_chain(&f, ALTERNATES_DEPTH + 1);
        assert_eq!(at(f.root(), Some("v1")), Err(OPEN), "one too deep");
        let many = |n| objects(last).repeat(n);
        last.ref_file("objects/info/alternates", "");
        f.tag("v1", &c);
        f.ref_file("objects/info/alternates", &many(ALTERNATES_MAX));
        assert_eq!(at(f.root(), Some("v1")), v1);
        f.ref_file("objects/info/alternates", &many(ALTERNATES_MAX + 1));
        assert_eq!(at(f.root(), Some("v1")), Err(OPEN), "one too many");
        cleanup(f);
    }

    /// Where the file `path` at the tag `v1` is: its blob and size.
    fn blob_at(f: &Fixture, path: &str) -> Result<(String, u64), GitReadError> {
        locate(&open(f.root())?, Some("v1"), path).map(|l| (l.blob, l.size))
    }

    /// D645: a path is names below the root, at most [`MAX_COMPONENTS`]. The
    /// tree has an entry for each of the refused ones, as only a hostile
    /// repository can: a plain walk would find them.
    #[test]
    fn locate_path_components() {
        let f = fixture("path");
        let file = f.blob("a: 1\n");
        let deep = |n: usize| format!("{}f", "d/".repeat(n - 1));
        let ci = f.tree(&[
            ("a.yml", Mode::File, &file),
            ("", Mode::File, &file),
            ("./a.yml", Mode::File, &file),
            ("../ci/a.yml", Mode::File, &file),
            ("/a.yml", Mode::File, &file),
        ]);
        let tree = f.tree(&[
            ("ci", Mode::Tree, &ci),
            ("", Mode::File, &file),
            ("/ci/a.yml", Mode::File, &file),
            ("./ci/a.yml", Mode::File, &file),
            ("../ci/a.yml", Mode::File, &file),
            ("run", Mode::Exec, &file),
            (&deep(MAX_COMPONENTS), Mode::File, &file),
            (
                &deep(MAX_COMPONENTS + 1).replacen('d', "e", 1),
                Mode::File,
                &file,
            ),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        for path in [
            "ci/a.yml",
            "/ci/a.yml",
            "run",
            &deep(MAX_COMPONENTS),
            &format!("/{}", deep(MAX_COMPONENTS)),
        ] {
            assert_eq!(blob_at(&f, path), Ok((file.clone(), 5)), "{path:?}");
        }
        for path in [
            "",
            "/",
            "//ci/a.yml",
            "ci//a.yml",
            "ci/a.yml/",
            "ci/",
            "./ci/a.yml",
            "../ci/a.yml",
            "ci/./a.yml",
            "ci/../ci/a.yml",
            &deep(MAX_COMPONENTS + 1).replacen('d', "e", 1),
            // Not there: names are exact, and a file has nothing below it.
            "a.yml",
            "ci/b.yml",
            "CI/a.yml",
            "ci/a",
            "ci/a.yml/x",
            "ci\\a.yml",
        ] {
            assert_eq!(blob_at(&f, path), Err(NO_FILE), "{path:?}");
        }
        cleanup(f);
    }

    /// D645, S4: a link is no file and leads to none, also as a folder.
    #[test]
    fn locate_symlink_entry_refused() {
        let f = fixture("tree-link");
        let (file, to_file, to_ci) = (f.blob("a: 1\n"), f.blob("ci/a.yml"), f.blob("ci"));
        let tree = f.tree(&[
            (FILE, Mode::File, &file),
            ("b.yml", Mode::Link, &to_file),
            ("dir", Mode::Link, &to_ci),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        assert_eq!(blob_at(&f, FILE), Ok((file, 5)));
        for path in ["b.yml", "dir/a.yml", "dir"] {
            assert_eq!(blob_at(&f, path), Err(NO_FILE), "{path}");
        }
        cleanup(f);
    }

    /// D645: a submodule is a commit of another repository, whether or not
    /// this one has an object of its id.
    #[test]
    fn locate_submodule_entry_refused() {
        let f = fixture("submodule");
        let [here] = commits(&f);
        let elsewhere = "1".repeat(40);
        let tree = f.tree(&[
            ("mod", Mode::Submodule, &here),
            ("other", Mode::Submodule, &elsewhere),
            (FILE, Mode::File, &f.blob("a: 1\n")),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        for path in ["mod", "other", "mod/ci/a.yml", "other/ci/a.yml"] {
            assert_eq!(blob_at(&f, path), Err(NO_FILE), "{path}");
        }
        assert!(blob_at(&f, FILE).is_ok());
        cleanup(f);
    }

    #[test]
    fn locate_tree_entry_refused() {
        let f = fixture("tree-entry");
        f.tag("v1", &f.commit(&[("ci/sub/a.yml", "a: 1\n")]));
        for path in ["ci", "ci/sub", "/ci"] {
            assert_eq!(blob_at(&f, path), Err(NO_FILE), "{path}");
        }
        assert!(blob_at(&f, "ci/sub/a.yml").is_ok());
        cleanup(f);
    }

    /// An entry whose object is of another kind than its mode says, or whose
    /// tree is cut off: a broken repository, not a missing file.
    #[test]
    fn locate_broken_tree_is_unusable() {
        let f = fixture("broken-tree");
        let (file, dir) = (f.blob("a: 1\n"), f.commit(&[]));
        let cut = f.raw_object("tree", b"100644 a.yml\0short");
        let tree = f.tree(&[
            ("commit.yml", Mode::File, &dir),
            ("file", Mode::Tree, &file),
            ("cut", Mode::Tree, &cut),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        for path in ["commit.yml", "file/a.yml", "cut/a.yml"] {
            assert_eq!(blob_at(&f, path), Err(OPEN), "{path}");
        }
        cleanup(f);
    }

    /// D645, VD54: a file over [`BLOB_CAP`] is refused by its header, also one
    /// over the cap of a folder.
    #[test]
    fn locate_blob_cap_by_header() {
        let f = fixture("blob-cap");
        let blobs = [BLOB_CAP, BLOB_CAP + 1, TREE_CAP + 1].map(|n| f.blob("x".repeat(n as usize)));
        let [full, over, huge] = &blobs;
        let tree = f.tree(&[
            ("full", Mode::File, full),
            ("over", Mode::File, over),
            ("huge", Mode::File, huge),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        assert_eq!(blob_at(&f, "full"), Ok((full.clone(), BLOB_CAP)));
        assert_eq!(blob_at(&f, "over"), Err(GitReadError::TooLarge));
        assert_eq!(blob_at(&f, "huge"), Err(GitReadError::TooLarge));
        // By its header: nothing of its size was decoded (security review 2).
        let mut used = 0;
        let found = counted(&open(f.root()).unwrap(), Some("v1"), "huge", &mut used);
        assert_eq!(found, Err(GitReadError::TooLarge));
        assert!(used < 10 * OBJECT_COST, "{used}");
        cleanup(f);
    }

    /// D645: a folder over [`TREE_CAP`] is not decoded.
    #[test]
    fn locate_tree_cap() {
        let f = fixture("tree-cap");
        let file = f.blob("a: 1\n");
        // One more entry than fits: 7 + 24 + 1 + 20 bytes each.
        let rows = TREE_CAP as usize / 52 + 1;
        let id = gix::ObjectId::from_hex(file.as_bytes()).unwrap();
        let mut bytes = Vec::new();
        for n in 0..rows {
            bytes.extend(format!("100644 {n:024}\0").bytes());
            bytes.extend(id.as_bytes());
        }
        let over = f.raw_object("tree", &bytes);
        let fits = f.raw_object("tree", &bytes[52..]);
        let tree = f.tree(&[("fits", Mode::Tree, &fits), ("over", Mode::Tree, &over)]);
        f.tag("v1", &f.commit_tree(&tree));
        let last = format!("{:024}", rows - 1);
        assert_eq!(blob_at(&f, &format!("fits/{last}")), Ok((file, 5)));
        assert_eq!(blob_at(&f, &format!("over/{last}")), Err(OPEN));
        cleanup(f);
    }

    /// Security review 1, L3 (D696): `gix` decodes a packed object in one
    /// buffer that also holds its delta bases: a file is read whatever git
    /// packed it next to, and so is the largest folder; with a multi-pack
    /// index, too (D699).
    #[test]
    fn blob_with_large_delta_base() {
        let f = fixture("large-base");
        let [blob, base] = [600_000, 5_300_000].map(|n| f.blob("x".repeat(n)));
        let row = |n: u64| [format!("100644 {n:024}\0").as_bytes(), &[7; 20]].concat();
        let rows = |from: u64| (from..TREE_CAP / 52).flat_map(row).collect::<Vec<_>>();
        let [wide, like] = [0, 1].map(|from| f.raw_object("tree", &rows(from)));
        let tree = f.tree(&[(FILE, Mode::File, &blob), ("wide", Mode::Tree, &wide)]);
        f.tag("v1", &f.commit_tree(&tree));
        let packed = [
            (&*base, None),
            (&*blob, Some(&*base)),
            (&*like, None),
            (&*wide, Some(&*like)),
        ];
        let at = f.pack("1", &packed);
        for _ in 0..2 {
            assert_eq!(read_v1(f.root()).map(|(_, text)| text.len()), Ok(600_000));
            assert_eq!(blob_at(&f, "wide/gone"), Err(NO_FILE));
            let at: Vec<_> = at.iter().map(|(id, offset)| (&**id, *offset)).collect();
            f.multi_pack_index("pack-1.idx", &at);
        }
        cleanup(f);
    }

    /// D696: what a lookup costs a run is what it makes `gix` do: a block for
    /// each object and each delta, and the buffer it is decoded in.
    #[test]
    fn locate_work_counts_deltas() {
        let f = fixture("work-deltas");
        let blob = f.blob("a: 1\n");
        let row = |n: usize| [format!("100644 {n:024}\0").as_bytes(), &[7; 20]].concat();
        let base = f.raw_object("tree", &(0..10_000).flat_map(row).collect::<Vec<_>>());
        let tree = f.tree(&[(FILE, Mode::File, &blob)]);
        f.tag("v1", &f.commit_tree(&tree));
        let cost = || {
            let mut used = 0;
            let found = counted(&open(f.root()).unwrap(), Some("v1"), FILE, &mut used);
            assert_eq!(found.map(|l| l.blob), Ok(blob.clone()));
            used
        };
        // The commit, the folder and the file.
        let loose = cost();
        assert!((3 * 4096..8 * 4096).contains(&loose), "{loose}");
        f.pack("1", &[(&base, None), (&tree, Some(&base))]);
        let packed = cost();
        assert!(
            (1_040_000..1_050_000).contains(&(packed - loose)),
            "{packed}"
        );
        cleanup(f);
    }

    /// D696: an object that cannot be decoded, or is another one, costs a run
    /// as much as it can have made `gix` do.
    #[test]
    fn locate_work_counts_failures() {
        let f = fixture("work-failures");
        let trees = ["a", "b"].map(|text| f.tree(&[(FILE, Mode::File, &f.blob(text))]));
        f.tag("v1", &f.commit_tree(&trees[0]));
        let cost = || {
            let mut used = 0;
            let found = counted(&open(f.root()).unwrap(), Some("v1"), FILE, &mut used);
            assert_eq!(found, Err(OPEN));
            used
        };
        f.forge_object(&trees[0], &trees[1]);
        assert!(cost() < 5 * OBJECT_COST);
        f.cut_object(&trees[0]);
        assert!((DECODE_CAP..DECODE_CAP + 5 * OBJECT_COST).contains(&cost()));
        cleanup(f);
    }

    /// D702 (security review 2, F3): an object that cannot be decoded, or is
    /// another one, is tried and paid for once, however many files are looked
    /// for below it: one damaged checkout leaves the count to the others.
    #[test]
    fn damaged_object_paid_once() {
        let f = fixture("paid-once");
        for (tag, most) in [("forged", 4 << 20), ("cut", 2 * DECODE_CAP)] {
            // Folders of 1 MB: more than 20 lookups pay for the rest.
            let [tree, other] = [tag, "other"].map(|name| {
                let row = |n| [format!("100644 {name}{n:020}\0").as_bytes(), &[7; 20]].concat();
                f.raw_object("tree", &(0..20_000).flat_map(row).collect::<Vec<_>>())
            });
            f.tag(tag, &f.commit_tree(&tree));
            match tag {
                "cut" => f.cut_object(&tree),
                _ => f.forge_object(&tree, &other),
            }
            let r = open(f.root()).unwrap();
            let mut used = 0;
            for n in 0..20 {
                let found = counted(&r, Some(tag), &format!("f{n}.yml"), &mut used);
                assert_eq!(found, Err(OPEN), "{tag} {n}");
            }
            assert!(used < most, "{tag}: {used}");
        }
        cleanup(f);
    }

    /// D696: a delta chain longer than git writes one is not decoded.
    #[test]
    fn hostile_delta_chain() {
        let f = fixture("chain");
        let ids: Vec<_> = (0..=4096).map(|n| f.blob(format!("n: {n}\n"))).collect();
        let bases = std::iter::once(None).chain(ids.iter().map(|id| Some(&**id)));
        let chain: Vec<_> = ids.iter().map(|id| &**id).zip(bases).collect();
        let tree = f.tree(&[
            ("last", Mode::File, &ids[4095]),
            ("over", Mode::File, &ids[4096]),
        ]);
        f.tag("v1", &f.commit_tree(&tree));
        f.pack("1", &chain);
        assert_eq!(blob_at(&f, "last").map(|(id, _)| id), Ok(ids[4095].clone()));
        assert_eq!(blob_at(&f, "over"), Err(OPEN));
        cleanup(f);
    }

    /// D697: lookups that find nothing cost a run at most [`LOOKUP_CAP`],
    /// each paying for the tags, commits and folders it decodes; then none is
    /// made, also of a file that is there.
    #[test]
    fn locate_work_bounded() {
        let f = fixture("work");
        let wide: Vec<_> = (0..1000).map(|n| format!("ci/x/{n:040}")).collect();
        let mut files: Vec<_> = wide.iter().map(|path| (&**path, "")).collect();
        files.push((FILE, "a: 1\n"));
        f.annotated_tag("v1", &f.commit(&files));
        let r = open(f.root()).unwrap();
        let find = |path: &str, used: &mut u64| {
            let found = counted(&r, Some("v1"), path, used);
            found.map(|l| l.size)
        };
        let mut one = 0;
        assert_eq!(find("ci/x/gone", &mut one), Err(NO_FILE));
        // The entries of `ci/x`, a mode, a name and an id each, and what
        // seven looks at an object cost.
        let objects = one - 7 * OBJECT_COST;
        assert!((68_000..70_000).contains(&objects), "{one}");
        let mut used = LOOKUP_CAP - 3 * one;
        for (n, want) in [NO_FILE, NO_FILE, NO_FILE, SPENT, SPENT].iter().enumerate() {
            assert_eq!(find(&format!("ci/x/gone{n}"), &mut used), Err(*want), "{n}");
            assert!(used <= LOOKUP_CAP, "{n}");
        }
        assert_eq!(find(FILE, &mut used), Err(SPENT));
        assert_eq!(find(FILE, &mut 0), Ok(5));
        // One that does not fit ends the lookups, smaller ones included.
        let mut used = LOOKUP_CAP - one + 1000;
        assert_eq!(find("ci/x/gone", &mut used), Err(SPENT));
        assert_eq!(find(FILE, &mut used), Err(SPENT));
        cleanup(f);
    }

    /// D700 (security review 2, F1): a compressed object may hold any number
    /// of empty blocks, which the count does not see: the time of the lookups
    /// and the reads is limited, too, within a lookup as well.
    #[test]
    fn locate_time_bounded() {
        let f = fixture("work-time");
        let tree = f.tree(&[(FILE, Mode::File, &f.blob("a: 1\n"))]);
        f.tag("v1", &f.commit_tree(&tree));
        f.pack_padded("1", &[(&tree, None)], 1 << 20);
        let r = open(f.root()).unwrap();
        let find = |work: &mut Work| locate_within(&r, Some("v1"), FILE, work);
        let mut work = Work::default();
        let l = find(&mut work).expect("in time");
        assert_eq!(blob_within(&r, &l, &mut work), Ok("a: 1\n".into()));
        assert!(work.bytes < 10 * OBJECT_COST, "{work:?}");
        // The folder's 5 MB take longer than this; what comes after them is
        // not looked at.
        let limit = Duration::from_millis(1);
        let mut short = Work {
            limit,
            ..Work::default()
        };
        assert_eq!(find(&mut short), Err(SPENT), "{short:?}");
        work.limit = work.time;
        let before = work.bytes;
        assert_eq!(find(&mut work), Err(SPENT));
        assert_eq!(blob_within(&r, &l, &mut work), Err(SPENT));
        assert_eq!(work.bytes, before, "nothing was decoded");
        cleanup(f);
    }

    /// `blob` does not rely on `locate` having looked: the [`Located`] may be
    /// of another repository, or made up.
    #[test]
    fn blob_checks_again() {
        let f = fixture("blob-again");
        let full = "x".repeat(BLOB_CAP as usize);
        f.tag("v1", &f.commit(&[(FILE, &full)]));
        let r = open(f.root()).unwrap();
        let l = locate(&r, Some("v1"), FILE).unwrap();
        let len = |l: &Located| blob(&r, l).map(|text| text.len());
        assert_eq!(len(&l), Ok(BLOB_CAP as usize));
        let lacks = GitReadError::Unusable(Unusable::LacksObject { promisor: false });
        for (id, want) in [
            (f.blob(full + "x"), GitReadError::TooLarge),
            (l.commit.clone(), OPEN),
            ("1".repeat(40), lacks),
            ("x".to_owned(), OPEN),
        ] {
            let l = Located {
                blob: id,
                ..l.clone()
            };
            assert_eq!(len(&l), Err(want), "{}", l.blob);
        }
        cleanup(f);
    }

    /// VD54: the text as committed, or none.
    #[test]
    fn blob_not_utf8() {
        let f = fixture("utf8");
        let texts: [(&[u8], _); 4] = [
            (b"a: \xc3\xa9\r\n", Ok("a: \u{e9}\r\n".into())),
            (b"", Ok("".into())),
            (b"a: \xe9\n", Err(GitReadError::NotUtf8)),
            (b"a: \xc3", Err(GitReadError::NotUtf8)),
        ];
        for (n, (bytes, want)) in texts.into_iter().enumerate() {
            let tree = f.tree(&[(FILE, Mode::File, &f.blob(bytes))]);
            let commit = f.commit_tree(&tree);
            f.tag(&n.to_string(), &commit);
            let got = read_at(f.root(), Some(&n.to_string()), FILE);
            assert_eq!(got, want.map(|text| (commit, text)), "{bytes:?}");
        }
        cleanup(f);
    }

    /// Property (VD57, S1): whatever the working tree and the index hold, a
    /// read gives what is committed at the ref.
    #[test]
    fn read_at_ignores_working_tree() {
        type Edit = fn(&Path);
        let edits: [(&str, Edit); 5] = [
            ("untouched", |_| {}),
            ("edited", |p| std::fs::write(p, "edited: 1\n").unwrap()),
            ("emptied", |p| std::fs::write(p, "").unwrap()),
            ("deleted", |p| std::fs::remove_file(p).unwrap()),
            ("a folder", |p| {
                std::fs::remove_file(p).unwrap();
                std::fs::create_dir(p).unwrap();
            }),
        ];
        // None, no index at all, an empty one (its checksum is not looked at).
        let empty = [&b"DIRC\0\0\0\x02\0\0\0\0"[..], &[0; 20]].concat();
        for (n, index) in [None, Some(b"x".to_vec()), Some(empty)].iter().enumerate() {
            for (edit, make) in edits {
                let f = fixture(&format!("tree-{n}"));
                let old = f.commit(&[(FILE, "old: 1\n")]);
                let new = f.commit(&[(FILE, "new: 1\n"), ("ci/b.yml", "")]);
                f.tag("old", &old);
                f.branch("main", &new);
                for path in [FILE, "ci/b.yml", "ci/new.yml"] {
                    f.working_file(path, "checked: out\n");
                    make(&f.root().join(path));
                }
                if let Some(index) = index {
                    std::fs::write(f.git_dir().join("index"), index).unwrap();
                }
                for (git_ref, path, want) in [
                    ("old", FILE, Ok((old.clone(), "old: 1\n".into()))),
                    ("main", FILE, Ok((new.clone(), "new: 1\n".into()))),
                    ("main", "ci/b.yml", Ok((new.clone(), "".into()))),
                    ("old", "ci/b.yml", Err(NO_FILE)),
                    ("main", "ci/new.yml", Err(NO_FILE)),
                ] {
                    let got = read_at(f.root(), Some(git_ref), path);
                    assert_eq!(got, want, "{edit}, index {n}: {git_ref} {path}");
                }
                cleanup(f);
            }
        }
    }

    /// [`read_at`] of [`FILE`] at the tag `v1`, [`in_time`].
    fn read_v1(dir: &Path) -> Result<(String, Arc<str>), GitReadError> {
        let dir = dir.to_owned();
        in_time(move || read_at(&dir, Some("v1"), FILE))
    }

    /// S8: no program that the repository names is run: by its config, as a
    /// hook, or for a file's attributes.
    #[cfg(unix)]
    #[test]
    fn hostile_config_runs_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture("runs-nothing");
        let canary = f.root().with_file_name("canary");
        let script = f.root().with_file_name("run.sh");
        let program = |path: &Path| {
            let text = format!("#!/bin/sh\necho run > '{}'\n", canary.display());
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
            std::fs::set_permissions(path, PermissionsExt::from_mode(0o755)).unwrap();
        };
        program(&script);
        // The script does what the test looks for.
        let made = std::process::Command::new("sh").arg(&script).status();
        assert!(made.unwrap().success());
        std::fs::remove_file(&canary).expect("the script writes the canary");

        let run = script.to_str().unwrap();
        let hooks = f.root().with_file_name("hooks");
        for (key, value) in [
            ("core.fsmonitor", run),
            ("core.hooksPath", hooks.to_str().unwrap()),
            ("core.sshCommand", run),
            ("core.gitProxy", run),
            ("core.askPass", run),
            ("core.pager", run),
            ("core.editor", run),
            ("credential.helper", run),
            ("filter.evil.process", run),
            ("filter.evil.smudge", run),
            ("filter.evil.clean", run),
            ("diff.evil.textconv", run),
            ("diff.evil.command", run),
            ("diff.external", run),
            ("uploadpack.packObjectsHook", run),
            ("remote.origin.uploadpack", run),
            ("remote.origin.promisor", "true"),
            ("alias.config", &format!("!{run}")),
        ] {
            f.config(key, value);
        }
        for folder in [&hooks, &f.git_dir().join("hooks")] {
            for hook in [
                "post-checkout",
                "reference-transaction",
                "post-index-change",
            ] {
                program(&folder.join(hook));
            }
        }
        let attributes = "* filter=evil diff=evil\n";
        f.ref_file("info/attributes", attributes);
        f.working_file(".gitattributes", attributes);
        let c = f.commit(&[(FILE, "a: 1\n"), (".gitattributes", attributes)]);
        f.tag("v1", &c);
        assert_eq!(read_v1(f.root()), Ok((c, "a: 1\n".into())));
        // An object that is not here is not fetched either.
        f.remove_object(&f.blob("a: 1\n"));
        let lacks = GitReadError::Unusable(Unusable::LacksObject { promisor: true });
        assert_eq!(read_v1(f.root()), Err(lacks));
        assert!(!canary.exists());
        cleanup(f);
    }

    /// D664: a file that the config includes is not read: neither for our
    /// check of the extensions nor by `gix`.
    #[test]
    fn hostile_include_not_followed() {
        let f = fixture("include");
        let [c] = commits(&f);
        f.tag("v1", &c);
        let other = f.root().with_file_name("other.inc");
        std::fs::write(&other, "[extensions]\n\trefStorage = reftable\n").unwrap();
        let other = other.to_str().unwrap();
        f.config("include.path", other);
        f.config("includeIf.gitdir:/.path", other);
        assert_eq!(at(f.root(), Some("v1")), found("refs/tags/v1", &c));
        let files = open(f.root()).unwrap().config_files();
        assert_eq!(files, [f.git_dir().join("config")]);
        cleanup(f);
    }

    /// D664: an id is the object that is read, whatever `refs/replace/` puts
    /// in its place.
    #[test]
    fn replace_refs_ignored() {
        let f = fixture("replace");
        let blobs = ["one: 1\n", "two: 2\n"].map(|text| f.blob(text));
        let trees = blobs.each_ref().map(|b| f.tree(&[(FILE, Mode::File, b)]));
        let commits = trees.each_ref().map(|t| f.commit_tree(t));
        f.tag("v1", &commits[0]);
        f.config("core.useReplaceRefs", "true");
        for [from, to] in [commits.clone(), trees, blobs.clone()] {
            f.replace(&from, &to);
            let l = locate(&open(f.root()).unwrap(), Some("v1"), FILE).unwrap();
            assert_eq!([&l.commit, &l.blob], [&commits[0], &blobs[0]]);
            let want = Ok((commits[0].clone(), "one: 1\n".into()));
            assert_eq!(read_v1(f.root()), want);
        }
        cleanup(f);
    }

    /// D667: alternates that lead in a circle end; those that lead out of the
    /// repository add objects and nothing else.
    #[test]
    fn hostile_alternates_bounded() {
        let f = fixture("alternates-hostile");
        let c = f.commit(&[(FILE, "a: 1\n")]);
        f.tag("v1", &c);
        let good = Ok((c.clone(), "a: 1\n".into()));
        let other = Fixture::init(&f.root().with_file_name("other"));
        let objects = |f: &Fixture| f.git_dir().join("objects").display().to_string();
        let file = "objects/info/alternates";
        other.ref_file(file, &objects(&f));
        for (text, want) in [
            // Folders with no objects, one of them not there.
            ("/\n..\n/nowhere\n".to_owned(), good.clone()),
            (objects(&f), Err(OPEN)),
            (".".to_owned(), Err(OPEN)),
            (objects(&other), Err(OPEN)),
        ] {
            f.ref_file(file, &text);
            assert_eq!(read_v1(f.root()), want, "{text:?}");
        }
        // The other one's objects are here now; its refs are not.
        f.ref_file(file, &objects(&other));
        other.ref_file(file, "");
        let theirs = other.commit(&[(FILE, "theirs: 1\n")]);
        other.tag("theirs", &theirs);
        assert_eq!(read_v1(f.root()), good);
        f.tag("v1", &theirs);
        assert_eq!(read_v1(f.root()), Ok((theirs, "theirs: 1\n".into())));
        assert_eq!(at(f.root(), Some("theirs")), Err(NO_REF));
        cleanup(f);
    }

    /// D668: `packed-refs` has a cap of its own, for a repository of many
    /// tags: one over 2 MiB is read, one over the cap is not.
    #[test]
    fn hostile_huge_packed_refs() {
        let f = fixture("huge-packed");
        let c = f.commit(&[(FILE, "a: 1\n")]);
        let good = Ok((c.clone(), "a: 1\n".into()));
        for (n, over, want) in [
            (40_000, 2 << 20, good),
            (300_000, PACKED_REFS_CAP, Err(OPEN)),
        ] {
            let rows = (0..n).map(|n| format!("{c} refs/tags/t{n:06}\n"));
            let rows = rows.chain([format!("{c} refs/tags/v1\n")]);
            let head = "# pack-refs with: peeled fully-peeled sorted \n";
            let text = head.to_owned() + &rows.collect::<String>();
            assert!(text.len() as u64 > over, "{n}");
            f.ref_file("packed-refs", &text);
            assert_eq!(read_v1(f.root()), want, "{n}");
        }
        cleanup(f);
    }

    /// D645: a path of more than [`MAX_COMPONENTS`] names is refused before
    /// any folder is looked at: here even the first one is missing.
    #[test]
    fn hostile_deep_trees() {
        let f = fixture("deep");
        let deep = |n: usize| format!("{}f", "d/".repeat(n - 1));
        let path = deep(MAX_COMPONENTS + 1);
        let tree = f.tree(&[(&path, Mode::File, &f.blob(""))]);
        f.tag("v1", &f.commit_tree(&tree));
        assert_eq!(blob_at(&f, &path), Err(NO_FILE));
        f.remove_object(&tree);
        assert_eq!(blob_at(&f, &path), Err(NO_FILE));
        let lacks = GitReadError::Unusable(Unusable::LacksObject { promisor: false });
        assert_eq!(blob_at(&f, &deep(MAX_COMPONENTS)), Err(lacks));
        cleanup(f);
    }
}

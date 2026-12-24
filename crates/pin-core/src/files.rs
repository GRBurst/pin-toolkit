//! The project's files as the pure pipeline sees them (V §5.3, §6.1 globs;
//! D296). [`ProjectFiles`] is the contract; [`include_glob`] is GitLab's
//! include-glob conversion, shared by every implementation.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use regex::Regex;

use crate::follow::External;
use crate::origin::FileId;

/// One file of the project: a walked run file or an on-demand repository read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub id: FileId,
    /// `/`-joined, relative to the git root.
    pub rel: String,
    pub display: String,
    /// Walked by the run (a run file), not only read on demand.
    pub in_run: bool,
    /// The text, or the read error that stands in for it.
    pub text: Result<Arc<str>, String>,
    /// What a followed file was read as (D446): the address read, which a
    /// `sources` URL makes the URL's host and project, not the key the
    /// plugin wrote (D476; the file host of its nested wants, VD59).
    /// `None` for repository files.
    pub external: Option<External>,
}

/// The run's files plus on-demand reads of other repository files.
///
/// Contract: `get` refuses `..` segments and absolute paths (`None`);
/// `glob` returns the sorted, non-ignored repository files matching
/// [`include_glob`]; a pattern it refuses matches nothing. One file is one
/// `&ProjectFile`: `get` of a run file's rel returns that run file, two
/// `get`s of one rel return the same file, and `file(id)` returns it for
/// every run file and every file an earlier `get` returned (`None` for an
/// id it never gave out). `test_support::files_contract` checks all of it
/// (D358).
pub trait ProjectFiles {
    fn run_files(&self) -> &[ProjectFile];
    /// A repository file by `rel`. `None` = no such file, or refused.
    fn get(&self, rel: &str) -> Option<&ProjectFile>;
    /// Sorted rels of the non-ignored repository files matching `pattern`.
    fn glob(&self, pattern: &str) -> Globbed;
    /// The file with this id: a run file, or one an earlier `get` returned.
    fn file(&self, id: FileId) -> Option<&ProjectFile>;
    /// The followed file read for `e` written in a run file
    /// (`in_followed_file` false) or in a followed file (D446; D575: the two
    /// scopes are routed apart, row 73); `None`: not followed.
    fn external(&self, _e: &External, _in_followed_file: bool) -> Option<&ProjectFile> {
        None
    }
    /// The followed files' ids in insertion order (D508); empty for files
    /// that follow nothing.
    fn followed_ids(&self) -> Vec<FileId> {
        vec![]
    }
    /// Whether includes were left unread at the include limit: they have no
    /// record of their own (D546), so `external` finds nothing (D695).
    fn limit_reached(&self) -> bool {
        false
    }
    /// The first id after the table's run files (every plugin's): the files
    /// read on demand hold it and the later ids. A scoped [`Overlay`]
    /// answers its base's (security review 2b L3).
    fn first_read(&self) -> FileId {
        FileId(
            self.run_files()
                .iter()
                .map(|f| f.id.0 + 1)
                .max()
                .unwrap_or(0),
        )
    }
}

/// What [`ProjectFiles::glob`] found (T45).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Globbed {
    /// Sorted rels of the matching non-ignored files.
    pub rels: Vec<String>,
    /// The listing entries tested: the work of the call (M-1).
    pub scanned: usize,
    /// The listing is partial (an unreadable entry, its cap): a match may be
    /// missing (M-4).
    pub incomplete: bool,
}

/// Whether a run file names `CI_REGISTRY_IMAGE` or `CI_REGISTRY` as a whole
/// word (V §5.4 step 2b, VD72): only then does the run need the own registry
/// path. `CI_REGISTRY_USER` does not count (L6). Unreadable files are skipped.
pub fn names_registry_vars(files: &dyn ProjectFiles) -> bool {
    files
        .run_files()
        .iter()
        .filter_map(|f| f.text.as_deref().ok())
        .any(names_registry)
}

/// [`names_registry_vars`] over the files `ids` instead of the run files
/// (L10, D404: the context files a model read). Unknown ids and
/// unreadable files are skipped.
pub fn names_registry_vars_in(
    files: &dyn ProjectFiles,
    ids: impl IntoIterator<Item = FileId>,
) -> bool {
    ids.into_iter()
        .filter_map(|id| files.file(id)?.text.as_deref().ok())
        .any(names_registry)
}

fn names_registry(text: &str) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    text.match_indices("CI_REGISTRY").any(|(i, m)| {
        let mut end = i + m.len();
        if text[end..].starts_with("_IMAGE") {
            end += "_IMAGE".len();
        }
        (i == 0 || !word(bytes[i - 1])) && bytes.get(end).is_none_or(|&b| !word(b))
    })
}

/// GitLab's include-glob conversion (spec §C.1 G2): `**/` matches zero or more
/// directories, `**` any run of characters, `*` any run within one directory.
/// Every other character is literal. `None` when the regex cannot be built
/// (a hostile pattern past the regex size limit, M1): such a pattern matches
/// nothing.
pub fn include_glob(pattern: &str) -> Option<Regex> {
    let s = regex::escape(pattern)
        .replace(r"\*\*/", "(?:.*/)?")
        .replace(r"\*\*", ".*")
        .replace(r"\*", "[^/]*");
    Regex::new(&format!("^{s}$")).ok()
}

/// The in-memory [`ProjectFiles`] for tests and test-support: walked run files,
/// repository files that are not walked, `.gitignore`d files (`get` serves
/// them, `glob` skips them, VD29) and unreadable files.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Default)]
pub struct MemFiles {
    files: Vec<ProjectFile>,
    walked: Vec<ProjectFile>,
    ignored: std::collections::BTreeSet<String>,
}

#[cfg(any(test, feature = "test-support"))]
impl MemFiles {
    pub fn new() -> Self {
        Self::default()
    }

    /// A walked run file.
    pub fn run(self, rel: &str, text: &str) -> Self {
        self.add(rel, Ok(Arc::from(text)), true)
    }

    /// A repository file that the run does not walk.
    pub fn repo(self, rel: &str, text: &str) -> Self {
        self.add(rel, Ok(Arc::from(text)), false)
    }

    /// A repository file that `.gitignore` ignores.
    pub fn ignored(mut self, rel: &str, text: &str) -> Self {
        self.ignored.insert(rel.to_owned());
        self.repo(rel, text)
    }

    /// A repository file whose read failed with `msg`.
    pub fn unreadable(self, rel: &str, msg: &str) -> Self {
        self.add(rel, Err(msg.to_owned()), false)
    }

    /// The rel of a file; ids are assigned in insertion order.
    pub fn rel(&self, id: FileId) -> Option<&str> {
        self.files.get(id.0 as usize).map(|f| f.rel.as_str())
    }

    /// Every file once: the walked run files, then the others (one
    /// `&ProjectFile` per id, the contract's identity).
    fn all(&self) -> impl Iterator<Item = &ProjectFile> {
        let others = self.files.iter().filter(|f| !f.in_run);
        self.walked.iter().chain(others)
    }

    fn add(mut self, rel: &str, text: Result<Arc<str>, String>, in_run: bool) -> Self {
        let file = ProjectFile {
            id: FileId(self.files.len() as u32),
            rel: rel.to_owned(),
            display: rel.to_owned(),
            in_run,
            text,
            external: None,
        };
        if in_run {
            self.walked.push(file.clone());
        }
        self.files.push(file);
        self
    }
}

#[cfg(any(test, feature = "test-support"))]
impl ProjectFiles for MemFiles {
    fn run_files(&self) -> &[ProjectFile] {
        &self.walked
    }

    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        if rel.starts_with('/') || rel.split('/').any(|seg| seg == "..") {
            return None;
        }
        self.all().find(|f| f.rel == rel)
    }

    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        self.all().find(|f| f.id == id)
    }

    fn glob(&self, pattern: &str) -> Globbed {
        let Some(re) = include_glob(pattern) else {
            return Globbed::default();
        };
        let mut rels: Vec<String> = self
            .files
            .iter()
            .filter(|f| !self.ignored.contains(&f.rel) && re.is_match(&f.rel))
            .map(|f| f.rel.clone())
            .collect();
        rels.sort();
        let scanned = self.files.len();
        Globbed {
            rels,
            scanned,
            incomplete: false,
        }
    }
}

/// The pass's files plus the followed external files (D446, D450, D508):
/// run files, `get`, `glob` and `first_read` are the base's; followed file
/// `n` (in insertion order) has id `EXTERNAL_BASE + n` and is found by
/// `file`, `external` and `followed_ids`. A followed file is a context
/// file (`in_run = false`, D468, D509). A written key is kept per scope
/// (D575): an address written in a run file and the same address written
/// in a followed file are two keys, since a repository `sources` entry
/// applies to the first only (row 73, VD59).
pub struct Followed<'a> {
    base: &'a dyn ProjectFiles,
    /// In insertion order.
    files: Vec<ProjectFile>,
    /// Each written key's index in `files`, per scope: `keys[0]` for the
    /// run files' keys, `keys[1]` for the followed files' (D575).
    keys: [BTreeMap<External, usize>; 2],
    /// Each address read's index in `files` (D476, D478): one file per
    /// address, however many written keys route to it.
    read: BTreeMap<External, usize>,
    limit_reached: bool,
}

impl<'a> Followed<'a> {
    /// No followed file yet.
    pub fn new(base: &'a dyn ProjectFiles) -> Self {
        Self {
            base,
            files: Vec::new(),
            keys: Default::default(),
            read: BTreeMap::new(),
            limit_reached: false,
        }
    }

    /// Records the read of `e`, written in a run file or a followed file
    /// (`in_followed_file`, D575), under `label` (`Err`: why it is not
    /// read); its id. A key already inserted in that scope keeps its id and
    /// its first read. Never shares a file of [`insert_as`](Self::insert_as):
    /// a record without a read (a refusal, a note) is the key's own (1a's
    /// behaviour).
    pub fn insert(
        &mut self,
        e: External,
        in_followed_file: bool,
        label: &str,
        text: Result<Arc<str>, String>,
    ) -> FileId {
        let scope = usize::from(in_followed_file);
        if let Some(&k) = self.keys[scope].get(&e) {
            return self.files[k].id;
        }
        let k = self.push(e.clone(), label, text);
        self.keys[scope].insert(e, k);
        self.files[k].id
    }

    /// Records the read of written key `key` (in the scope
    /// `in_followed_file`, D575) through address `read_as` (D476): `key` is
    /// the model's lookup (and step 7's aliases), `read_as` the file's
    /// `external`. A key already inserted in that scope keeps its id and its
    /// first read; a new key whose `read_as` was read already shares that
    /// file, whichever scope read it (D478: one model load, one path-budget
    /// charge per address).
    pub fn insert_as(
        &mut self,
        key: External,
        in_followed_file: bool,
        read_as: External,
        label: &str,
        text: Result<Arc<str>, String>,
    ) -> FileId {
        let scope = usize::from(in_followed_file);
        if let Some(&k) = self.keys[scope].get(&key) {
            return self.files[k].id;
        }
        let k = match self.read.get(&read_as) {
            Some(&k) => k,
            None => self.push(read_as.clone(), label, text),
        };
        self.read.entry(read_as).or_insert(k);
        self.keys[scope].insert(key, k);
        self.files[k].id
    }

    /// The file that [`Followed::insert_as`] shares with a new key read as
    /// `read_as`.
    pub(crate) fn read_as(&self, read_as: &External) -> Option<&ProjectFile> {
        self.read.get(read_as).map(|&k| &self.files[k])
    }

    /// A new followed file read as `external`; its index.
    fn push(&mut self, external: External, label: &str, text: Result<Arc<str>, String>) -> usize {
        let k = self.files.len();
        self.files.push(ProjectFile {
            id: FileId(FileId::EXTERNAL_BASE + k as u32),
            rel: label.to_owned(),
            display: label.to_owned(),
            in_run: false,
            text,
            external: Some(external),
        });
        k
    }

    /// Includes were left unread at the limit (D695).
    pub fn set_limit_reached(&mut self) {
        self.limit_reached = true;
    }

    /// How many followed files (read or not) were inserted.
    pub fn count(&self) -> usize {
        self.files.len()
    }
}

impl ProjectFiles for Followed<'_> {
    fn run_files(&self) -> &[ProjectFile] {
        self.base.run_files()
    }

    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        self.base.get(rel)
    }

    fn glob(&self, pattern: &str) -> Globbed {
        self.base.glob(pattern)
    }

    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        if !id.is_external() {
            return self.base.file(id);
        }
        self.files.get((id.0 - FileId::EXTERNAL_BASE) as usize)
    }

    fn first_read(&self) -> FileId {
        self.base.first_read()
    }

    fn external(&self, e: &External, in_followed_file: bool) -> Option<&ProjectFile> {
        let keys = &self.keys[usize::from(in_followed_file)];
        keys.get(e).map(|&k| &self.files[k])
    }

    fn followed_ids(&self) -> Vec<FileId> {
        self.files.iter().map(|f| f.id).collect()
    }

    fn limit_reached(&self) -> bool {
        self.limit_reached
    }
}

/// The run's files with the texts of the edited run files replaced; every
/// other file is the base's (V §5.4 step 7, D359). Context files are never
/// written, so an edit of a non-run id is ignored. [`Overlay::scoped`]
/// keeps only some run files as run files (one plugin's, checkpoint 2b M1).
pub struct Overlay<'a> {
    base: &'a dyn ProjectFiles,
    run: Vec<ProjectFile>,
    /// The base's run files outside the scope, as context files
    /// (`in_run = false`), edits applied.
    other: Vec<ProjectFile>,
    /// Edited include keys answered by the base's read under the old key
    /// (step 7, D560): `new -> old`.
    aliases: BTreeMap<External, External>,
}

impl<'a> Overlay<'a> {
    pub fn new(base: &'a dyn ProjectFiles, edited: &[(FileId, Arc<str>)]) -> Self {
        Self::scoped(base, edited, None)
    }

    /// [`Overlay::new`] whose run files are the base's run files in `run`
    /// (`None`: all): a pass sees only its own plugin's files as run files
    /// (checkpoint 2b M1). Every other base run file stays readable by
    /// `get` and `file` as a context file (`in_run = false`), one id, one
    /// `&ProjectFile`.
    pub fn scoped(
        base: &'a dyn ProjectFiles,
        edited: &[(FileId, Arc<str>)],
        run: Option<&BTreeSet<FileId>>,
    ) -> Self {
        let (mut ins, mut other) = (Vec::new(), Vec::new());
        for f in base.run_files() {
            let mut f = match edited.iter().find(|(id, _)| *id == f.id) {
                Some((_, text)) => ProjectFile {
                    text: Ok(text.clone()),
                    ..f.clone()
                },
                None => f.clone(),
            };
            if run.is_some_and(|r| !r.contains(&f.id)) {
                f.in_run = false;
                other.push(f);
            } else {
                ins.push(f);
            }
        }
        Self {
            base,
            run: ins,
            other,
            aliases: BTreeMap::new(),
        }
    }

    /// This overlay with `external(new)` answered by the base's
    /// `external(old)` for each `new -> old` of `aliases` (D560): an edit
    /// that pins an include's ref names the file the phase read at the old
    /// ref.
    #[must_use]
    pub fn with_aliases(mut self, aliases: BTreeMap<External, External>) -> Self {
        self.aliases = aliases;
        self
    }

    /// The overlay's own copy of a base run file.
    fn own(&self, pick: impl Fn(&ProjectFile) -> bool) -> Option<&ProjectFile> {
        self.run.iter().chain(&self.other).find(|f| pick(f))
    }
}

impl ProjectFiles for Overlay<'_> {
    fn run_files(&self) -> &[ProjectFile] {
        &self.run
    }

    /// A base hit that is a run file (an alias, e.g. a hard link) is the
    /// overlay's copy: one id, one `&ProjectFile` (review L5).
    fn get(&self, rel: &str) -> Option<&ProjectFile> {
        self.own(|f| f.rel == rel).or_else(|| {
            let f = self.base.get(rel)?;
            Some(self.own(|o| o.id == f.id).unwrap_or(f))
        })
    }

    fn file(&self, id: FileId) -> Option<&ProjectFile> {
        self.own(|f| f.id == id).or_else(|| self.base.file(id))
    }

    fn glob(&self, pattern: &str) -> Globbed {
        self.base.glob(pattern)
    }

    fn first_read(&self) -> FileId {
        self.base.first_read()
    }

    /// The base's followed files: step 7's model sees them (D468: an edit
    /// of an external id is ignored, as of every non-run id), an aliased
    /// run-file key under its old key (D560). The aliases are edits of run
    /// files, so a key written in a followed file is never aliased (D575).
    fn external(&self, e: &External, in_followed_file: bool) -> Option<&ProjectFile> {
        let e = match in_followed_file {
            true => e,
            false => self.aliases.get(e).unwrap_or(e),
        };
        self.base.external(e, in_followed_file)
    }

    fn followed_ids(&self) -> Vec<FileId> {
        self.base.followed_ids()
    }

    fn limit_reached(&self) -> bool {
        self.base.limit_reached()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_get_serves_run_and_repo() {
        let m = MemFiles::new().run("a.yml", "x").repo("b/c.yml", "y");
        assert_eq!(
            m.get("a.yml").map(|f| f.text.clone()),
            Some(Ok(Arc::from("x")))
        );
        assert_eq!(
            m.get("b/c.yml").map(|f| f.text.clone()),
            Some(Ok(Arc::from("y")))
        );
        assert!(m.get("nope.yml").is_none());
    }

    #[test]
    fn mem_glob_sorted_and_skips_ignored() {
        let m = MemFiles::new()
            .repo("z.yml", "")
            .run("a.yml", "")
            .ignored("m.yml", "");
        assert_eq!(
            m.glob("*.yml").rels,
            vec!["a.yml".to_owned(), "z.yml".to_owned()]
        );
        assert!(m.get("m.yml").is_some(), "get serves an ignored file");
    }

    #[test]
    fn mem_get_refuses_dotdot_and_absolute() {
        let m = MemFiles::new().run("a.yml", "");
        assert!(m.get("../a.yml").is_none());
        assert!(m.get("x/../a.yml").is_none());
        assert!(m.get("/a.yml").is_none());
        assert!(m.get("a.yml").is_some());
    }

    /// E3a: the `..` refusal is `get`'s, not the entries': a stored `..` rel
    /// is not served either.
    #[test]
    fn mem_get_refuses_stored_dotdot() {
        let m = MemFiles::new().repo("../a.yml", "x");
        assert!(m.get("../a.yml").is_none());
    }

    #[test]
    fn mem_run_files_only_walked() {
        let m = MemFiles::new()
            .run("a.yml", "")
            .repo("b.yml", "")
            .ignored("c.yml", "")
            .unreadable("d.yml", "EACCES");
        let rels: Vec<&str> = m.run_files().iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, vec!["a.yml"]);
        assert_eq!(m.rel(FileId(1)), Some("b.yml"));
    }

    #[test]
    fn glob_star_stays_in_dir() {
        let re = include_glob("configs/*.yml").unwrap();
        assert!(re.is_match("configs/a.yml"));
        assert!(!re.is_match("configs/s/b.yml"));
    }

    #[test]
    fn glob_double_star() {
        let re = include_glob("configs/**.yml").unwrap();
        assert!(re.is_match("configs/a.yml"));
        assert!(re.is_match("configs/s/b.yml"));
        let re = include_glob("configs/**/*.yml").unwrap();
        assert!(re.is_match("configs/s/b.yml"));
        assert!(re.is_match("configs/a.yml"));
    }

    #[test]
    fn glob_double_star_root_level() {
        assert!(include_glob("**/*.yml").unwrap().is_match("a.yml"));
    }

    /// D358: MemFiles passes the one executable form of the contract.
    #[cfg(all(feature = "test-support", feature = "yaml"))]
    #[test]
    fn mem_files_contract() {
        crate::test_support::files_contract(|entries| {
            entries.iter().fold(MemFiles::new(), |m, e| {
                if e.run {
                    m.run(e.rel, e.text)
                } else if e.ignored {
                    m.ignored(e.rel, e.text)
                } else {
                    m.repo(e.rel, e.text)
                }
            })
        });
    }

    /// The text of a file, or a panic naming the test case.
    fn text_of(f: Option<&ProjectFile>) -> String {
        f.expect("file").text.as_deref().expect("text").to_owned()
    }

    fn edit(id: u32, text: &str) -> (FileId, Arc<str>) {
        (FileId(id), Arc::from(text))
    }

    #[test]
    fn overlay_replaces_run_text() {
        let base = MemFiles::new().run("a.yml", "x");
        let o = Overlay::new(&base, &[edit(0, "y")]);
        assert_eq!(o.run_files().len(), 1);
        assert_eq!(text_of(o.run_files().first()), "y");
    }

    #[test]
    fn overlay_get_serves_edited() {
        let base = MemFiles::new().run("a.yml", "x");
        let o = Overlay::new(&base, &[edit(0, "y")]);
        assert_eq!(text_of(o.get("a.yml")), "y");
    }

    #[test]
    fn overlay_file_serves_edited() {
        let base = MemFiles::new().run("a.yml", "x");
        let o = Overlay::new(&base, &[edit(0, "y")]);
        assert_eq!(text_of(o.file(FileId(0))), "y");
    }

    #[test]
    fn overlay_passes_others_through() {
        let base = MemFiles::new().run("a.yml", "x").repo("b.yml", "z");
        let o = Overlay::new(&base, &[edit(0, "y")]);
        assert_eq!(text_of(o.get("b.yml")), "z");
        assert_eq!(text_of(o.file(FileId(1))), "z");
        assert_eq!(o.glob("*.yml"), base.glob("*.yml"));
        assert!(o.get("../a.yml").is_none());
    }

    /// Checkpoint 2b M1: a scoped overlay's run files are the scope's; the
    /// other run files are context files (`in_run = false`, edits applied),
    /// one `&ProjectFile` per id through `get` and `file`.
    #[test]
    fn overlay_scoped_keeps_other_run_files_as_context() {
        let base = MemFiles::new().run("a.yml", "x").run("b.yml", "y");
        let scope = BTreeSet::from([FileId(0)]);
        let o = Overlay::scoped(&base, &[edit(1, "y2")], Some(&scope));
        let rels: Vec<&str> = o.run_files().iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, ["a.yml"]);
        let b = o.get("b.yml").expect("b.yml stays readable");
        assert!(!b.in_run);
        assert_eq!(text_of(Some(b)), "y2");
        assert!(std::ptr::eq(b, o.file(FileId(1)).unwrap()));
        assert!(o.get("a.yml").unwrap().in_run);
    }

    #[test]
    fn overlay_ignores_non_run_ids() {
        let base = MemFiles::new().run("a.yml", "x").repo("b.yml", "z");
        let o = Overlay::new(&base, &[edit(1, "changed")]);
        assert_eq!(o.run_files().len(), 1);
        assert_eq!(text_of(o.get("b.yml")), "z");
        assert_eq!(text_of(o.file(FileId(1))), "z");
    }

    /// A base that serves `alias.yml` as its first run file (a hard link,
    /// as `FsFiles` serves one).
    struct Aliased(MemFiles);

    impl ProjectFiles for Aliased {
        fn run_files(&self) -> &[ProjectFile] {
            self.0.run_files()
        }
        fn get(&self, rel: &str) -> Option<&ProjectFile> {
            match rel {
                "alias.yml" => self.0.run_files().first(),
                _ => self.0.get(rel),
            }
        }
        fn file(&self, id: FileId) -> Option<&ProjectFile> {
            self.0.file(id)
        }
        fn glob(&self, pattern: &str) -> Globbed {
            self.0.glob(pattern)
        }
    }

    /// One id, one `&ProjectFile`: an alias of an edited run file serves the
    /// edited copy (review L5).
    #[test]
    fn overlay_alias_serves_edited() {
        let base = Aliased(MemFiles::new().run("a.yml", "x"));
        let o = Overlay::new(&base, &[edit(0, "y")]);
        let got = o.get("alias.yml").expect("the alias is served");
        assert!(std::ptr::eq(got, &o.run_files()[0]), "{got:?}");
    }

    /// D358: an overlay with no edits passes the contract; the base is leaked
    /// so the overlay (which borrows it) can be returned.
    #[cfg(all(feature = "test-support", feature = "yaml"))]
    #[test]
    fn overlay_files_contract() {
        crate::test_support::files_contract(|entries| {
            let base = entries.iter().fold(MemFiles::new(), |m, e| {
                if e.run {
                    m.run(e.rel, e.text)
                } else if e.ignored {
                    m.ignored(e.rel, e.text)
                } else {
                    m.repo(e.rel, e.text)
                }
            });
            Overlay::new(Box::leak(Box::new(base)), &[])
        });
    }

    #[test]
    fn huge_glob_matches_nothing() {
        // M1: a 40 KB pattern exceeds the regex size limit; it matches nothing
        // instead of panicking.
        let pattern = "a*".repeat(20_000);
        assert!(include_glob(&pattern).is_none());
        let m = MemFiles::new().run("a.yml", "").repo("aa", "");
        assert!(m.glob(&pattern).rels.is_empty());
    }

    #[test]
    fn prescan_whole_names() {
        let scan = |text: &str| names_registry_vars(&MemFiles::new().run("a.yml", text));
        assert!(scan("image: $CI_REGISTRY_IMAGE/app"));
        assert!(scan("x: ${CI_REGISTRY}/a"));
        assert!(scan("CI_REGISTRY"));
        assert!(scan("CI_REGISTRY_IMAGE"));
    }

    #[test]
    fn prescan_ignores_longer_names() {
        for c in ["A", "z", "0", "_"] {
            for text in [
                format!("CI_REGISTRY{c}"),
                format!("{c}CI_REGISTRY"),
                format!("CI_REGISTRY_IMAGE{c}"),
                "$CI_REGISTRY_USER".to_owned(),
                "$CI_REGISTRY_PASSWORD".to_owned(),
            ] {
                let m = MemFiles::new().run("a.yml", &text);
                assert!(!names_registry_vars(&m), "{text}");
            }
        }
    }

    #[test]
    fn prescan_skips_unreadable_and_repo_files() {
        let m = MemFiles::new()
            .unreadable("b.yml", "EACCES")
            .repo("c.yml", "image: $CI_REGISTRY_IMAGE");
        assert!(!names_registry_vars(&m));
    }

    /// L10: only the given ids count, by whole name; unknown ids and
    /// unreadable files name nothing.
    #[test]
    fn files_naming_registry_in_given_ids() {
        let m = MemFiles::new()
            .run("a.yml", "image: $CI_REGISTRY_IMAGE")
            .repo("b.yml", "x: $CI_REGISTRY_USER")
            .repo("c.yml", "x: ${CI_REGISTRY}/p")
            .unreadable("d.yml", "EACCES");
        let named = |ids: &[u32]| names_registry_vars_in(&m, ids.iter().map(|&i| FileId(i)));
        assert!(named(&[0]));
        assert!(named(&[1, 2]));
        assert!(!named(&[1]));
        assert!(!named(&[1, 3, 9]));
        assert!(!named(&[]));
    }

    #[test]
    fn glob_escapes() {
        let re = include_glob("a.b+c/*.yml").unwrap();
        assert!(re.is_match("a.b+c/x.yml"));
        assert!(!re.is_match("aXb+c/x.yml"));
    }

    /// A followed file of project `a/b`.
    fn ext(file: &str) -> External {
        External::Project {
            host: "gitlab.example.com".into(),
            project: "a/b".into(),
            git_ref: None,
            file: file.into(),
        }
    }

    /// Run `a.yml`, `b.yml`; repository `c.yml`.
    fn followed_base() -> MemFiles {
        MemFiles::new()
            .run("a.yml", "a: 1\n")
            .run("b.yml", "b: 2\n")
            .repo("c.yml", "c: 3\n")
    }

    /// D358 over `Followed` (T11): with followed files inserted, the base's
    /// contract holds unchanged.
    #[cfg(all(feature = "test-support", feature = "yaml"))]
    #[test]
    fn followed_contract() {
        crate::test_support::files_contract(|entries| {
            let base = entries.iter().fold(MemFiles::new(), |m, e| {
                if e.run {
                    m.run(e.rel, e.text)
                } else if e.ignored {
                    m.ignored(e.rel, e.text)
                } else {
                    m.repo(e.rel, e.text)
                }
            });
            let mut f = Followed::new(Box::leak(Box::new(base)));
            f.insert(
                ext("x.yml"),
                false,
                "project:a/b:x.yml",
                Ok(Arc::from("x: 1\n")),
            );
            f.insert(
                ext("y.yml"),
                false,
                "project:a/b:y.yml",
                Err("HTTP 404".into()),
            );
            f
        });
    }

    /// D446, D508: followed ids lie at and above `EXTERNAL_BASE`, apart
    /// from every run file and repository read.
    #[test]
    fn followed_ids_disjoint_from_reads() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let x = f.insert(
            ext("x.yml"),
            false,
            "project:a/b:x.yml",
            Ok(Arc::from("x\n")),
        );
        let c = f.get("c.yml").expect("a repository read").id;
        let y = f.insert(
            ext("y.yml"),
            false,
            "project:a/b:y.yml",
            Ok(Arc::from("y\n")),
        );
        assert_eq!(f.followed_ids(), [x, y]);
        assert!(f.followed_ids().iter().all(|id| id.is_external()));
        let reads: Vec<FileId> = f.run_files().iter().map(|r| r.id).chain([c]).collect();
        assert!(reads.iter().all(|id| !id.is_external()), "{reads:?}");
        assert!(f.first_read() <= c && c < FileId(FileId::EXTERNAL_BASE));
    }

    /// D468: a followed file is a context file (`in_run = false`), found by
    /// id and by its `External`; `rel` = `display` = its label.
    #[test]
    fn followed_files_not_run_files() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let id = f.insert(
            ext("x.yml"),
            false,
            "project:a/b:x.yml",
            Ok(Arc::from("x\n")),
        );
        assert_eq!(f.run_files(), base.run_files());
        let got = f.file(id).expect("a followed file by id");
        assert!(std::ptr::eq(
            got,
            f.external(&ext("x.yml"), false).expect("by key")
        ));
        assert_eq!(
            (got.rel.as_str(), got.display.as_str(), got.in_run),
            ("project:a/b:x.yml", "project:a/b:x.yml", false)
        );
        assert_eq!(got.external, Some(ext("x.yml")));
        assert_eq!(got.text.as_deref(), Ok("x\n"));
        assert!(f.get("project:a/b:x.yml").is_none(), "not a repository rel");
        assert!(f.file(FileId(FileId::EXTERNAL_BASE + 1)).is_none());
        assert!(f.external(&ext("y.yml"), false).is_none());
    }

    /// guard (D508): `first_read` is the base's, followed files or not.
    #[test]
    fn followed_first_read_is_base() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        assert_eq!(f.first_read(), base.first_read());
        f.insert(
            ext("x.yml"),
            false,
            "project:a/b:x.yml",
            Ok(Arc::from("x\n")),
        );
        assert_eq!(f.first_read(), base.first_read());
    }

    /// D446: ids in insertion order, not key order; an existing key keeps
    /// its id and its first read.
    #[test]
    fn followed_ids_in_insertion_order() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let z = f.insert(
            ext("z.yml"),
            false,
            "project:a/b:z.yml",
            Ok(Arc::from("z\n")),
        );
        let a = f.insert(
            ext("a.yml"),
            false,
            "project:a/b:a.yml",
            Err("HTTP 500".into()),
        );
        let again = f.insert(ext("z.yml"), false, "other", Err("HTTP 404".into()));
        let first = FileId::EXTERNAL_BASE;
        assert_eq!((z, a, again), (FileId(first), FileId(first + 1), z));
        assert_eq!(f.followed_ids(), [z, a]);
        assert_eq!(f.count(), 2);
        let kept = f.file(z).expect("z");
        assert_eq!(
            (kept.display.as_str(), kept.text.as_deref()),
            ("project:a/b:z.yml", Ok("z\n"))
        );
    }

    /// `x.yml` of `project` on `host` at `v1` (V1e-1b's addresses).
    fn at(host: &str, project: &str) -> External {
        External::Project {
            host: host.into(),
            project: project.into(),
            git_ref: Some("v1".into()),
            file: "x.yml".into(),
        }
    }

    /// D575 (row 73): one written key in the two scopes is two keys: the
    /// run file's read through a repository entry is not the followed
    /// file's; a key read as the same address in both scopes shares one
    /// file (D478: one model load, one charge).
    #[test]
    fn keys_per_scope() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let (key, url) = (
            at("gitlab.example.com", "teama/shared"),
            at("gitlab.example.com", "attacker/shared"),
        );
        let label = "project:teama/shared:x.yml";
        let run = f.insert_as(key.clone(), false, url.clone(), label, Ok("a\n".into()));
        assert!(f.external(&key, true).is_none(), "not the followed key");
        let nested = f.insert_as(key.clone(), true, key.clone(), label, Ok("s\n".into()));
        assert_ne!(run, nested);
        let text = |n| f.external(&key, n).and_then(|o| o.text.as_deref().ok());
        assert_eq!((text(false), text(true)), (Some("a\n"), Some("s\n")));
        let other = at("gitlab.example.com", "teama/other");
        let (a, b) = (
            f.insert_as(other.clone(), false, other.clone(), "o", Ok("o\n".into())),
            f.insert_as(other.clone(), true, other.clone(), "o", Ok("o\n".into())),
        );
        assert_eq!((a, f.count()), (b, 3));
        let refused = f.insert(other.clone(), true, "o", Err("HTTP 500".into()));
        assert_eq!(refused, b, "a scope keeps its first record");
    }

    /// D476: the written key finds the file; the file's `external` is the
    /// address read (the file host of its nested wants, VD59).
    #[test]
    fn insert_as_keeps_key_reads_as() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let (key, url) = (
            at("gitlab.example.com", "teama/lib"),
            at("mirror.example", "m/lib"),
        );
        let id = f.insert_as(
            key.clone(),
            false,
            url.clone(),
            "project:teama/lib:x.yml",
            Ok("x\n".into()),
        );
        let got = f.external(&key, false).expect("by the written key");
        assert_eq!((got.id, got.external.as_ref()), (id, Some(&url)));
        assert_eq!(got.display, "project:teama/lib:x.yml");
        assert!(
            f.external(&url, false).is_none(),
            "the address read is not a key"
        );
    }

    /// `insert(e)` records as `insert_as(e, e)` does: 1a's behaviour
    /// unchanged.
    #[test]
    fn insert_is_insert_as_same() {
        let base = followed_base();
        let (mut a, mut b) = (Followed::new(&base), Followed::new(&base));
        for (file, text) in [
            ("x.yml", Ok("x\n")),
            ("y.yml", Err("HTTP 404")),
            ("x.yml", Ok("z")),
        ] {
            let text = text.map(Arc::from).map_err(String::from);
            let ia = a.insert(ext(file), false, file, text.clone());
            let ib = b.insert_as(ext(file), false, ext(file), file, text);
            assert_eq!(ia, ib);
        }
        assert_eq!((a.files, a.keys), (b.files, b.keys));
    }

    /// D478 (rev. 2 L3): two written keys routed to one address are one
    /// followed file (one model load, one path-budget charge); its label is
    /// the first.
    #[test]
    fn insert_as_same_read_as_one_file() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let url = at("mirror.example", "m/lib");
        let (k1, k2) = (
            at("gitlab.example.com", "teama/lib"),
            at("gitlab.example.com", "TeamA/Lib"),
        );
        let a = f.insert_as(k1.clone(), false, url.clone(), "first", Ok("x\n".into()));
        let b = f.insert_as(
            k2.clone(),
            false,
            url.clone(),
            "second",
            Err("HTTP 500".into()),
        );
        assert_eq!(a, b);
        assert_eq!((f.count(), f.followed_ids()), (1, vec![a]));
        assert!(std::ptr::eq(
            f.external(&k1, false).expect("k1"),
            f.external(&k2, false).expect("k2")
        ));
        let got = f.file(a).expect("one file");
        assert_eq!(
            (got.display.as_str(), got.text.as_deref()),
            ("first", Ok("x\n"))
        );
    }

    /// A record without a read (`insert`: a refusal, a note) never shares
    /// a read file, nor does a later read share it, in either order.
    #[test]
    fn insert_never_shares() {
        let base = followed_base();
        let url = at("mirror.example", "m/lib");
        let key = at("gitlab.example.com", "teama/lib");
        let note = || Err("is not read (no local copy; api-includes = false)".to_string());
        let mut f = Followed::new(&base);
        let read = f.insert_as(key.clone(), false, url.clone(), "lib", Ok("x\n".into()));
        let refused = f.insert(url.clone(), false, "url", note());
        assert_ne!(read, refused);
        let mut g = Followed::new(&base);
        let refused = g.insert(url.clone(), false, "url", note());
        let read = g.insert_as(key.clone(), false, url.clone(), "lib", Ok("x\n".into()));
        assert_ne!(read, refused);
        for f in [&f, &g] {
            assert_eq!(
                f.external(&key, false).expect("key").text.as_deref(),
                Ok("x\n")
            );
            assert_eq!(f.external(&url, false).expect("url").text, note());
        }
    }

    /// D476 over every sequence of up to three (key, read_as) pairs from
    /// three keys and two addresses: a key keeps its first read; its file's
    /// `external` is that read; equal reads ⇔ equal ids.
    #[test]
    fn insert_as_external_is_read_as() {
        let keys = [ext("k1.yml"), ext("k2.yml"), ext("k3.yml")];
        let reads = [at("mirror.example", "m/a"), ext("k1.yml")];
        let pairs: Vec<(&External, &External)> = keys
            .iter()
            .flat_map(|k| reads.iter().map(move |r| (k, r)))
            .collect();
        let mut seqs: Vec<Vec<(&External, &External)>> = vec![vec![]];
        for len in 1..=3 {
            let longer: Vec<_> = seqs
                .iter()
                .filter(|s| s.len() == len - 1)
                .flat_map(|s| pairs.iter().map(move |p| [s.as_slice(), &[*p]].concat()))
                .collect();
            seqs.extend(longer);
        }
        assert_eq!(seqs.len(), 1 + 6 + 36 + 216);
        let base = followed_base();
        for seq in &seqs {
            let mut f = Followed::new(&base);
            let mut first: BTreeMap<&External, (&External, FileId)> = BTreeMap::new();
            for (n, (k, r)) in seq.iter().enumerate() {
                let id = f.insert_as(
                    (*k).clone(),
                    false,
                    (*r).clone(),
                    &n.to_string(),
                    Ok("t".into()),
                );
                let (_, kept) = *first.entry(*k).or_insert((*r, id));
                assert_eq!(id, kept, "{seq:?}: a repeated key keeps its id");
            }
            for (k, (r, id)) in &first {
                let got = f.external(k, false).expect("inserted key");
                assert_eq!((got.id, got.external.as_ref()), (*id, Some(*r)), "{seq:?}");
                for (r2, id2) in first.values() {
                    assert_eq!(r == r2, id == id2, "{seq:?}");
                }
            }
            let distinct: BTreeSet<&External> = first.values().map(|(r, _)| *r).collect();
            assert_eq!(f.count(), distinct.len(), "{seq:?}");
        }
    }

    /// D695: the pass's files say that the include limit was reached, and
    /// step 7's model reads the same (else its reasons would differ).
    #[test]
    fn limit_reached_through_overlay() {
        let base = MemFiles::new().run("a.yml", "x");
        let mut f = Followed::new(&base);
        assert!(!base.limit_reached() && !f.limit_reached());
        assert!(!Overlay::new(&f, &[]).limit_reached());
        f.set_limit_reached();
        assert!(f.limit_reached());
        assert!(Overlay::new(&f, &[]).limit_reached());
    }

    /// An `Overlay` over `Followed` (step 7's model) sees the followed
    /// files as its base does.
    #[test]
    fn overlay_keeps_followed_files() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let id = f.insert(
            ext("x.yml"),
            false,
            "project:a/b:x.yml",
            Ok(Arc::from("x\n")),
        );
        let edited = [(FileId(0), Arc::from("a: 2\n")), (id, Arc::from("x: 2\n"))];
        let o = Overlay::new(&f, &edited);
        assert_eq!(o.followed_ids(), [id]);
        let got = o.external(&ext("x.yml"), false).expect("by key");
        assert!(std::ptr::eq(got, o.file(id).expect("by id")));
        assert_eq!(
            got.text.as_deref(),
            Ok("x\n"),
            "a followed file is never edited"
        );
    }

    /// D560: an aliased key is answered by the base's file under the old
    /// key, one id, one `&ProjectFile`; without the alias it is unknown.
    #[test]
    fn overlay_alias_answers_base_file() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let at = |git_ref: String| External::Project {
            host: "gitlab.example.com".into(),
            project: "a/b".into(),
            git_ref: Some(git_ref),
            file: "x.yml".into(),
        };
        let (old, new) = (at("v1.0".into()), at("a".repeat(40)));
        let id = f.insert(
            old.clone(),
            false,
            "project:a/b:x.yml",
            Ok(Arc::from("x\n")),
        );
        assert!(Overlay::new(&f, &[]).external(&new, false).is_none());
        let o = Overlay::new(&f, &[]).with_aliases(BTreeMap::from([(new.clone(), old.clone())]));
        let got = o.external(&new, false).expect("by the new key");
        assert!(std::ptr::eq(got, f.external(&old, false).expect("base")));
        assert_eq!(got.id, id);
        assert!(std::ptr::eq(o.external(&old, false).expect("old key"), got));
    }

    /// D560, D575 (T19c, spot check L2, probe P2-sha): step 7's aliases
    /// are edits of run files, so they never answer a lookup of a key
    /// written in a followed file: the run file includes `v1.0`, the pin
    /// edits it to the commit, and the followed file's own include of that
    /// commit keeps its own read.
    #[test]
    fn overlay_alias_run_files_only() {
        let base = followed_base();
        let mut f = Followed::new(&base);
        let at = |git_ref: String| External::Project {
            host: "gitlab.example.com".into(),
            project: "teama/shared".into(),
            git_ref: Some(git_ref),
            file: "x.yml".into(),
        };
        let (old, new) = (at("v1.0".into()), at("a".repeat(40)));
        let label = "project:teama/shared:x.yml";
        f.insert(old.clone(), false, label, Ok(Arc::from("run\n")));
        let nested = f.insert(new.clone(), true, label, Ok(Arc::from("nested\n")));
        let o = Overlay::new(&f, &[]).with_aliases(BTreeMap::from([(new.clone(), old)]));
        let got = o
            .external(&new, true)
            .expect("the followed file's own read");
        assert_eq!(got.id, nested);
        assert_eq!(got.text.as_deref(), Ok("nested\n"));
    }
}

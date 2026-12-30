//! The memoised file loader (V §5.3 "read once, cached", VD43; D300).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use pin_core::files::{Globbed, ProjectFile, ProjectFiles};
use pin_core::follow::External;
use pin_core::origin::FileId;
use pin_core::plugin::ImagePaths;

use super::budget;
use super::entries::{EntryUse, entry_uses};
use super::include::config_doc;
use super::occur::{Seg, alias_facts, reference_facts};
use super::uses::{declared_images, file_targets};
use super::value::{LineEnds, Scalar, Value, file_value_checked, too_deep_msg};

/// One loaded file: its text, the configuration and what else later steps read
/// from its tree (D629).
#[derive(Debug)]
pub(crate) struct FileModel {
    pub id: FileId,
    pub rel: String,
    pub display: String,
    // L6: read by V1d (run-time names, FS claims), not by V1b or V1c.
    #[allow(dead_code)] // V1d: the run-time and claim paths read it
    pub in_run: bool,
    pub text: Arc<str>,
    pub config_index: Option<usize>,
    pub config: Option<Value>,
    pub facts: Facts,
}

/// A `!reference` tag of a file, at a path its readers may start at (D629).
#[derive(Debug)]
pub(crate) struct RefTag {
    /// The offset of the tag in the file.
    pub at: usize,
    /// Where it is read, its job key blanked (`occur::open`), or an item of a
    /// list where no use can be below it.
    pub path: Vec<Seg<'static>>,
    pub args: Rc<[String]>,
}

/// What later steps read from a file's YAML tree, taken while it is alive
/// (D629).
#[derive(Debug, Default)]
pub(crate) struct Facts {
    /// [`file_targets`].
    pub targets: Vec<(&'static str, bool, Rc<Scalar>)>,
    /// [`declared_images`].
    pub declared: Vec<usize>,
    /// (document, its include entries) of the documents GitLab does not read
    /// (D630): every one but the configuration.
    /// Their `EntryUse::entry` addresses are stale once the file is read (the
    /// maps are gone): never match them against another map.
    pub others: Vec<(usize, Vec<EntryUse>)>,
    /// [`alias_facts`].
    pub alias_reads: Vec<(usize, usize)>,
    /// [`reference_facts`]: also where an alias copies a tag to.
    pub tags: Vec<RefTag>,
    /// [`reference_facts`]: each tag once, at its own place.
    pub own_tags: Vec<Rc<[String]>>,
}

/// Why a file did not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LoadError {
    NotFound,
    Read(String),
    Parse(String),
    /// A followed file past what the path budget has left (D567).
    TooLarge,
}

/// Loads each repository file once (`load` is memoised per rel).
pub(crate) struct Loader<'f> {
    files: &'f dyn ProjectFiles,
    cache: HashMap<String, Result<Rc<FileModel>, LoadError>>,
    /// The followed files, by id: each is parsed once (M4, D463).
    followed: HashMap<FileId, Result<Rc<FileModel>, LoadError>>,
    /// Every loaded model, by id.
    by_id: HashMap<FileId, Rc<FileModel>>,
    /// The `glob` answers, per pattern (M-1, T45).
    globs: HashMap<String, Rc<Globbed>>,
    /// `follow`, `api-includes` (D456) and `api-sources` (D483): what an
    /// include nothing records says.
    follow: bool,
    api_includes: bool,
    api_sources: bool,
    /// What the path budget has left (D567): the walks of one model's files
    /// share [`pin_core::yaml::MAX_PATH_BYTES`] of key paths. It bounds the
    /// parsing; each tree is dropped when its file is read (D629).
    paths: usize,
    /// `image-paths`: which other values of a file are targets (V1c, D334).
    image_paths: ImagePaths,
}

/// D573: a run file that crosses the project's shared path budget (D567),
/// not its own: the paths of the project's files together exceed it.
pub(crate) const PROJECT_PATHS_TOO_LARGE: &str =
    "too large: the key paths of this project's files exceed 256 MiB";

/// D573: the error of a run file past the path budget when `left` was
/// left for it: scan's own text only when nothing was taken before (the
/// file alone is too large), else the shared budget's.
fn run_paths_too_large(left: usize) -> &'static str {
    if left < pin_core::yaml::MAX_PATH_BYTES {
        PROJECT_PATHS_TOO_LARGE
    } else {
        pin_core::yaml::PATHS_TOO_LARGE
    }
}

impl<'f> Loader<'f> {
    pub(crate) fn new(files: &'f dyn ProjectFiles) -> Self {
        Loader {
            files,
            cache: HashMap::new(),
            followed: HashMap::new(),
            by_id: HashMap::new(),
            globs: HashMap::new(),
            follow: true,
            api_includes: false,
            api_sources: false,
            paths: pin_core::yaml::MAX_PATH_BYTES,
            image_paths: ImagePaths::default(),
        }
    }

    /// Sets `image-paths`; the default is none.
    pub(crate) fn with_image_paths(mut self, image_paths: &ImagePaths) -> Self {
        self.image_paths = image_paths.clone();
        self
    }

    /// Sets `follow`, `api-includes` (D456) and `api-sources` (D483); the
    /// defaults are on, off and off.
    pub(crate) fn with_follow(
        mut self,
        follow: bool,
        api_includes: bool,
        api_sources: bool,
    ) -> Self {
        self.follow = follow;
        self.api_includes = api_includes;
        self.api_sources = api_sources;
        self
    }

    pub(crate) fn follows(&self) -> bool {
        self.follow
    }

    pub(crate) fn api_includes(&self) -> bool {
        self.api_includes
    }

    pub(crate) fn api_sources(&self) -> bool {
        self.api_sources
    }

    /// Whether the follow phase left includes unread at its limit (D695).
    pub(crate) fn limit_reached(&self) -> bool {
        self.files.limit_reached()
    }

    /// The tail the follow phase stored for the last of `alts` (written in
    /// a followed file or not, D575) it recorded unread (D459: the first
    /// alternative a 404 sent on is overridden by the next one's answer).
    pub(crate) fn unread_tail(&self, alts: &[External], in_followed_file: bool) -> Option<String> {
        let unread = |e| {
            let file = self.files.external(e, in_followed_file)?;
            file.text.as_ref().err().cloned()
        };
        alts.iter().filter_map(unread).last()
    }

    /// The files `pattern` matches, globbed once per evaluation; the first
    /// call spends by the listing it tests (M-1, T45).
    pub(crate) fn glob(&mut self, pattern: &str) -> Rc<Globbed> {
        if let Some(hit) = self.globs.get(pattern) {
            return Rc::clone(hit);
        }
        let found = Rc::new(self.files.glob(pattern));
        budget::spend(found.scanned.div_ceil(budget::ENTRIES_PER_UNIT));
        self.globs.insert(pattern.to_owned(), Rc::clone(&found));
        found
    }

    pub(crate) fn load(&mut self, rel: &str) -> Result<Rc<FileModel>, LoadError> {
        if let Some(hit) = self.cache.get(rel) {
            return hit.clone();
        }
        // M2 (T43): past the budget no file is parsed (nor cached).
        if budget::over() {
            return Err(LoadError::Read(budget::OVER.into()));
        }
        let loaded = self.files.get(rel).ok_or(LoadError::NotFound);
        let loaded = loaded.and_then(|f| self.read(f));
        if let Ok(m) = &loaded {
            self.by_id.insert(m.id, Rc::clone(m));
        }
        self.cache.insert(rel.to_owned(), loaded.clone());
        loaded
    }

    /// The first of `alts` (written in a followed file or not, D575) the
    /// follow phase read (`Ok`), loaded like a local include (D463); `None`:
    /// none was read. Parsed once per file (M4).
    pub(crate) fn load_followed(
        &mut self,
        alts: &[External],
        in_followed_file: bool,
    ) -> Option<Result<Rc<FileModel>, LoadError>> {
        let files = self.files;
        let file = (alts.iter())
            .filter_map(|e| files.external(e, in_followed_file))
            .find(|f| f.text.is_ok())?;
        if let Some(hit) = self.followed.get(&file.id) {
            return Some(hit.clone());
        }
        if budget::over() {
            return Some(Err(LoadError::Read(budget::OVER.into())));
        }
        let loaded = self.read(file);
        if let Ok(m) = &loaded {
            self.by_id.insert(m.id, Rc::clone(m));
        }
        self.followed.insert(file.id, loaded.clone());
        Some(loaded)
    }

    /// The loaded file `id` (`None`: not loaded).
    pub(crate) fn model(&self, id: FileId) -> Option<Rc<FileModel>> {
        self.by_id.get(&id).cloned()
    }

    /// The external `id` was read from, for a followed file.
    pub(crate) fn origin(&self, id: FileId) -> Option<External> {
        self.files.file(id)?.external.clone()
    }

    /// The rel of a file this loader has loaded (`None` otherwise).
    pub(crate) fn rel_of(&self, id: FileId) -> Option<String> {
        self.model(id).map(|m| m.rel.clone())
    }

    fn read(&mut self, file: &ProjectFile) -> Result<Rc<FileModel>, LoadError> {
        let text = file.text.clone().map_err(LoadError::Read)?;
        // M2 (T43): parsed only when the budget holds the worst case of its
        // bytes (GitLab reads at most 2 MiB per file; T30 M1).
        if !budget::reserve(budget::file_units(text.len())) {
            return Err(LoadError::Read(budget::OVER.into()));
        }
        // VD62, D510: a followed file's error names the line and key path,
        // never the parser's message (it may quote the text). D567: past the
        // shared path budget a run file has scan's error, a followed file is
        // too large (D573: a run file says whether the shared budget was).
        let left = self.paths;
        let docs = pin_core::yaml::tree_within(&text, &mut self.paths).map_err(|e| {
            match (&file.external, e.msg.as_str()) {
                (Some(_), pin_core::yaml::PATHS_TOO_LARGE) => LoadError::TooLarge,
                (Some(_), _) => LoadError::Parse(crate::yaml_error(&text, e.line)),
                (None, pin_core::yaml::PATHS_TOO_LARGE) => {
                    LoadError::Parse(run_paths_too_large(left).into())
                }
                (None, _) => LoadError::Parse(e.msg),
            }
        })?;
        let config_index = config_doc(&docs);
        let ends = LineEnds::new(&text, &docs);
        let value = |i| file_value_checked(file.id, &file.display, &text, &docs, i, &ends);
        // D549: a value nested past the cap through aliases is a parse error.
        let config = match config_index {
            Some(i) => value(i).map_err(|(_, line)| match file.external {
                Some(_) => LoadError::Parse(crate::yaml_error(&text, Some(line))),
                None => LoadError::Parse(too_deep_msg()),
            })?,
            None => None,
        };
        let (id, display, paths) = (file.id, &file.display, &self.image_paths);
        let others = (0..docs.len()).filter(|&i| Some(i) != config_index);
        let (tags, own_tags) = reference_facts(&docs);
        let facts = Facts {
            targets: file_targets(id, display, &text, &docs, paths),
            declared: declared_images(id, display, &text, &docs, paths),
            others: others
                .filter_map(|i| {
                    let entries = entry_uses(&value(i).unwrap_or_else(|(v, _)| v)?);
                    (!entries.is_empty()).then_some((i, entries))
                })
                .collect(),
            alias_reads: alias_facts(&text, &docs),
            tags,
            own_tags,
        };
        Ok(Rc::new(FileModel {
            id: file.id,
            rel: file.rel.clone(),
            display: file.display.clone(),
            in_run: file.in_run,
            text,
            config_index,
            config,
            facts,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::merge::merge_pipeline;
    use crate::pipeline::uses::{declared_images, file_targets};
    use crate::pipeline::{Inputs, parity_shapes};
    use crate::vars::Computed;
    use pin_core::files::{Followed, MemFiles};
    use pin_core::yaml::Doc;

    /// The tree of `m` parsed again, as `read` parsed it.
    fn tree_of(m: &FileModel) -> Vec<Doc> {
        let mut paths = pin_core::yaml::MAX_PATH_BYTES;
        pin_core::yaml::tree_within(&m.text, &mut paths).expect("it parsed before")
    }

    /// `f` on every file the pipelines of each §G.1 shape load, with the
    /// shape's `image-paths`.
    fn parity_models(mut f: impl FnMut(&str, &FileModel, &ImagePaths)) {
        let computed = Computed::new().with("CI_SERVER_FQDN", Ok("gitlab.example.com".into()));
        let inputs = Inputs::new(computed);
        for s in parity_shapes::shapes() {
            let paths = ImagePaths::parse_all(s.image_paths.iter().copied()).expect("paths");
            let models = s.read(|files| {
                let mut l = Loader::new(files).with_image_paths(&paths);
                for file in files.run_files() {
                    let root = l.load(&file.rel).expect("a run file of a shape loads");
                    merge_pipeline(&mut l, &root, &inputs.computed, inputs.no_match);
                }
                l.by_id.values().cloned().collect::<Vec<_>>()
            });
            // The followed shape reaches its followed file.
            assert!(s.name != "followed" || models.iter().any(|m| m.id.is_external()));
            models.iter().for_each(|m| f(s.name, m, &paths));
        }
    }

    /// D629: the targets and declared images taken when a file is read are
    /// what the walk of its tree finds.
    #[test]
    fn facts_targets_equal_the_walk() {
        parity_models(|shape, m, paths| {
            let docs = tree_of(m);
            let (id, display, text) = (m.id, &m.display, &m.text);
            let targets = file_targets(id, display, text, &docs, paths);
            let declared = declared_images(id, display, text, &docs, paths);
            assert_eq!(
                format!("{:?}", (&m.facts.targets, &m.facts.declared)),
                format!("{:?}", (&targets, &declared)),
                "{shape} {display}"
            );
        });
    }

    /// D629: the alias reads taken when a file is read are what the walk of
    /// its tree finds.
    #[test]
    fn alias_facts_equal_the_walk() {
        parity_models(|shape, m, _| {
            let walked = alias_facts(&m.text, &tree_of(m));
            assert_eq!(m.facts.alias_reads, walked, "{shape} {}", m.display);
        });
    }

    /// D629: the `!reference` tags taken when a file is read are what the walk
    /// of its tree finds.
    #[test]
    fn reference_facts_equal_the_walk() {
        parity_models(|shape, m, _| {
            let walked = reference_facts(&tree_of(m));
            assert_eq!(
                format!("{:?}", (&m.facts.tags, &m.facts.own_tags)),
                format!("{walked:?}"),
                "{shape} {}",
                m.display
            );
        });
    }

    /// V1e1d.T21b: aliases are followed for the `!reference` facts only in a
    /// document that writes one; a tag reached through an alias is still found
    /// at that place, and another tag is not one.
    #[test]
    fn reference_facts_skip_edges() {
        use crate::pipeline::occur::Seg;
        use crate::pipeline::value::steps;
        let parse = |text: &str| pin_core::yaml::tree(text).expect("valid YAML");
        // No `!reference`: no alias walk is entered, whatever else is tagged.
        let docs = parse(".x: &x !other [.a, b]\nj: {image: *x}\n---\nk: &k {a: *x}\nl: *k\n");
        steps::budget(0);
        let (tags, own) = reference_facts(&docs);
        steps::budget(usize::MAX);
        assert!(tags.is_empty() && own.is_empty(), "{tags:?} {own:?}");
        // The tag is written away from any use, which only an alias reaches:
        // directly, through `<<:`, and in the document after one without a tag.
        let used = [Seg::Key(""), Seg::Key("image")];
        for text in [
            ".x: &x !reference [.a, b]\nj: {image: *x}\n",
            ".x: &x {image: !reference [.a, b]}\nj: {<<: *x}\n",
            "j: {image: a}\n---\n.x: &x !reference [.a, b]\nk: {image: *x}\n",
        ] {
            let (tags, own) = reference_facts(&parse(text));
            assert_eq!(own.len(), 1, "{text}");
            assert!(tags.iter().any(|t| t.path == used), "{text}: {tags:?}");
        }
    }

    /// V1e1d.T23a: what tells where a comment may stand is computed once per
    /// file, not once per document: 2 000 documents cost a bounded number of
    /// token probes each.
    #[test]
    fn many_documents_cost_linear_probes() {
        use crate::pipeline::value::steps;
        let n = 2_000;
        let text = format!("a: {{image: b}}\n{}", "---\ncomponent: $A\n".repeat(n));
        let files = MemFiles::new().run("a.yml", &text);
        steps::probes(8 * n);
        let m = Loader::new(&files).load("a.yml").expect("it loads");
        steps::probes(usize::MAX);
        assert_eq!(m.facts.others.len(), n);
    }

    #[test]
    fn load_memoises() {
        let files = MemFiles::new().run("a.yml", "job: {}\n");
        let mut l = Loader::new(&files);
        let (x, y) = (l.load("a.yml").unwrap(), l.load("a.yml").unwrap());
        assert!(Rc::ptr_eq(&x, &y));
        assert_eq!((x.rel.as_str(), x.in_run), ("a.yml", true));
    }

    #[test]
    fn load_followed_parses_once() {
        // M4: a followed file is read as `Ok` text, parsed once and cached;
        // the first alternative the phase read wins; an unread one is `None`.
        let base = MemFiles::new().run("a.yml", "job: {}\n");
        let e = |file: &str| External::Project {
            host: "h".into(),
            project: "g/p".into(),
            git_ref: None,
            file: file.into(),
        };
        let mut files = Followed::new(&base);
        files.insert(e("one.yml"), false, "g/p:one.yml", Err("not read".into()));
        let id = files.insert(e("two.yml"), false, "g/p:two.yml", Ok("job: {}\n".into()));
        let mut l = Loader::new(&files);
        let alts = [e("one.yml"), e("two.yml")];
        let (x, y) = (l.load_followed(&alts, false), l.load_followed(&alts, false));
        let (x, y) = (x.unwrap().unwrap(), y.unwrap().unwrap());
        assert!(Rc::ptr_eq(&x, &y));
        assert_eq!((x.id, x.rel.as_str(), x.in_run), (id, "g/p:two.yml", false));
        assert_eq!(l.model(id).map(|m| m.id), Some(id));
        assert!(
            l.load_followed(&[e("one.yml"), e("none.yml")], false)
                .is_none()
        );
    }

    /// D567 (final review H2): the files of one model share the path
    /// budget in load order: a run file past what is left is too large, a
    /// followed file is `TooLarge`; neither takes from the budget. T46h
    /// (D573): a run file that crosses the shared budget, not its own, says
    /// so (`PROJECT_PATHS_TOO_LARGE`); alone it has scan's error.
    #[test]
    fn loads_share_the_path_budget() {
        let text = "job:\n  script: [a, b]\n";
        let mut one = pin_core::yaml::MAX_PATH_BYTES;
        pin_core::yaml::tree_within(text, &mut one).unwrap();
        let one = pin_core::yaml::MAX_PATH_BYTES - one;
        let base = MemFiles::new()
            .run("a.yml", text)
            .run("b.yml", text)
            .run("c.yml", text);
        let e = External::Project {
            host: "h".into(),
            project: "g/p".into(),
            git_ref: None,
            file: "f.yml".into(),
        };
        let mut files = Followed::new(&base);
        files.insert(e.clone(), false, "g/p:f.yml", Ok(text.into()));
        let mut l = Loader::new(&files);
        l.paths = 2 * one;
        assert!(l.load("a.yml").is_ok());
        assert!(matches!(
            l.load_followed(std::slice::from_ref(&e), false),
            Some(Ok(_))
        ));
        let too_large = LoadError::Parse(PROJECT_PATHS_TOO_LARGE.into());
        assert_eq!(l.load("b.yml").unwrap_err(), too_large);
        assert_eq!(
            PROJECT_PATHS_TOO_LARGE,
            "too large: the key paths of this project's files exceed 256 MiB"
        );
        let max = pin_core::yaml::MAX_PATH_BYTES;
        assert_eq!(run_paths_too_large(max), pin_core::yaml::PATHS_TOO_LARGE);
        assert_eq!(run_paths_too_large(max - 1), PROJECT_PATHS_TOO_LARGE);
        let mut l = Loader::new(&files);
        l.paths = 2 * one;
        assert!(l.load("a.yml").is_ok() && l.load("b.yml").is_ok());
        let refused = l.load_followed(std::slice::from_ref(&e), false);
        assert_eq!(refused.unwrap().unwrap_err(), LoadError::TooLarge);
        assert_eq!(l.paths, 0);
    }

    /// T34e (D498; S9): a followed file whose walk retries past a tab
    /// charges the bytes it parsed to the shared path budget, so the files
    /// past the budget are `TooLarge`. The ms-level twin of the e2e
    /// `tab_retries_share_the_budget` (release-only: it parses 256 MiB).
    #[test]
    fn tab_retries_share_the_path_budget() {
        let max = pin_core::yaml::MAX_PATH_BYTES;
        let mut text = format!("v: \"{}\"\n", "a".repeat(64 << 10));
        for k in 1..=20 {
            text.push_str(&format!("k{k}:\tx\n"));
        }
        let mut one = max;
        pin_core::yaml::tree_within(&text, &mut one).unwrap();
        let one = max - one;
        // the retry walk charges the text it parsed (D498), not a literal
        assert!(one >= 64 << 10, "charge {one}");
        let base = MemFiles::new().run("a.yml", "job: {}\n");
        let e = |file: &str| External::Project {
            host: "h".into(),
            project: "g/p".into(),
            git_ref: None,
            file: file.into(),
        };
        let mut files = Followed::new(&base);
        for n in 0..3 {
            let rel = format!("g/p:f{n}.yml");
            files.insert(
                e(&format!("f{n}.yml")),
                false,
                &rel,
                Ok(text.clone().into()),
            );
        }
        let mut l = Loader::new(&files);
        l.paths = 2 * one + 1;
        for n in 0..2 {
            let alt = [e(&format!("f{n}.yml"))];
            assert!(matches!(l.load_followed(&alt, false), Some(Ok(_))), "f{n}");
        }
        let third = l.load_followed(&[e("f2.yml")], false);
        assert_eq!(third.unwrap().unwrap_err(), LoadError::TooLarge);
    }

    #[test]
    fn load_errors() {
        let files = MemFiles::new()
            .unreadable("unreadable", "EACCES")
            .repo("bad.yml", "a: [\n");
        let mut l = Loader::new(&files);
        assert_eq!(l.load("missing.yml").unwrap_err(), LoadError::NotFound);
        assert_eq!(
            l.load("unreadable").unwrap_err(),
            LoadError::Read("EACCES".into())
        );
        assert!(matches!(l.load("bad.yml"), Err(LoadError::Parse(_))));
    }

    #[test]
    fn load_stops_past_budget() {
        // T43 M2: a parsed file spends by its nodes, and past the budget no
        // file is parsed or cached.
        let items = "a,".repeat(100);
        let files = MemFiles::new()
            .run("a.yml", &format!("x: [{items}]\n"))
            .run("b.yml", "job: {}\n");
        let mut l = Loader::new(&files);
        let node = budget::node_units();
        let m = budget::Meter::start(250 * node);
        assert!(l.load("a.yml").is_ok());
        assert!(
            !budget::reserve(150 * node + 1),
            "102 nodes spent 102 × {node} units"
        );
        let refused = LoadError::Read(budget::OVER.into());
        assert_eq!(l.load("b.yml").unwrap_err(), refused);
        drop(m);
        assert!(l.load("b.yml").is_ok(), "not cached");
    }

    #[test]
    fn load_refuses_file_over_room() {
        // T43 M2: a file is parsed only when the budget can hold its worst
        // case (2 units per byte); else it is refused and the budget is spent.
        let files = MemFiles::new().run("a.yml", &format!("x: [{}]\n", "a,".repeat(30)));
        let mut l = Loader::new(&files);
        let _m = budget::Meter::start(100);
        let refused = LoadError::Read(budget::OVER.into());
        assert_eq!(l.load("a.yml").unwrap_err(), refused);
        assert!(budget::over());
    }

    #[test]
    fn load_header_config() {
        let files = MemFiles::new().repo("h.yml", "spec: {}\n---\njob: {}\n");
        let m = Loader::new(&files).load("h.yml").unwrap();
        assert_eq!(m.config_index, Some(1));
        assert!(matches!(&m.config, Some(Value::Map(c)) if c.get("job").is_some()));
    }
}

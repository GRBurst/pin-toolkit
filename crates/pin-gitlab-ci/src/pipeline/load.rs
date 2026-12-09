//! The memoised file loader (V §5.3 "read once, cached", VD43; D300).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use pin_core::files::{Globbed, ProjectFiles};
use pin_core::follow::External;
use pin_core::origin::FileId;
use pin_core::yaml::Doc;

use super::budget;
use super::include::config_doc;
use super::value::{Value, file_value};

/// One loaded file: its text, every document and the configuration document.
#[derive(Debug)]
pub(crate) struct FileModel {
    pub id: FileId,
    pub rel: String,
    pub display: String,
    // L6: read by V1d (run-time names, FS claims), not by V1b or V1c.
    #[allow(dead_code)] // V1d: the run-time and claim paths read it
    pub in_run: bool,
    pub text: Arc<str>,
    pub docs: Vec<Doc>,
    pub config_index: Option<usize>,
    pub config: Option<Value>,
}

/// Why a file did not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LoadError {
    NotFound,
    Read(String),
    Parse(String),
}

/// Loads each repository file once (`load` is memoised per rel).
pub(crate) struct Loader<'f> {
    files: &'f dyn ProjectFiles,
    cache: HashMap<String, Result<Rc<FileModel>, LoadError>>,
    /// The `glob` answers, per pattern (M-1, T45).
    globs: HashMap<String, Rc<Globbed>>,
    /// `follow` and `api-includes` (D456): what an include nothing records
    /// says.
    follow: bool,
    api_includes: bool,
}

impl<'f> Loader<'f> {
    pub(crate) fn new(files: &'f dyn ProjectFiles) -> Self {
        Loader {
            files,
            cache: HashMap::new(),
            globs: HashMap::new(),
            follow: true,
            api_includes: false,
        }
    }

    /// Sets `follow` and `api-includes` (D456); the defaults are on and off.
    pub(crate) fn with_follow(mut self, follow: bool, api_includes: bool) -> Self {
        self.follow = follow;
        self.api_includes = api_includes;
        self
    }

    pub(crate) fn follows(&self) -> bool {
        self.follow
    }

    pub(crate) fn api_includes(&self) -> bool {
        self.api_includes
    }

    /// The tail the follow phase stored for the last of `alts` it recorded
    /// unread (D459: the first alternative a 404 sent on is overridden by
    /// the next one's answer).
    pub(crate) fn unread_tail(&self, alts: &[External]) -> Option<String> {
        let unread = |e| self.files.external(e)?.text.as_ref().err().cloned();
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
        let loaded = self.read(rel);
        self.cache.insert(rel.to_owned(), loaded.clone());
        loaded
    }

    /// The rel of a file this loader has loaded (`None` otherwise).
    pub(crate) fn rel_of(&self, id: FileId) -> Option<String> {
        self.cache.values().find_map(|r| match r {
            Ok(f) if f.id == id => Some(f.rel.clone()),
            _ => None,
        })
    }

    fn read(&self, rel: &str) -> Result<Rc<FileModel>, LoadError> {
        let file = self.files.get(rel).ok_or(LoadError::NotFound)?;
        let text = file.text.clone().map_err(LoadError::Read)?;
        // M2 (T43): parsed only when the budget holds the worst case of its
        // bytes (GitLab reads at most 2 MiB per file; T30 M1).
        if !budget::reserve(budget::file_units(text.len())) {
            return Err(LoadError::Read(budget::OVER.into()));
        }
        let docs = pin_core::yaml::tree(&text).map_err(|e| LoadError::Parse(e.msg))?;
        let config_index = config_doc(&docs);
        let config = config_index.and_then(|i| file_value(file.id, &text, &docs, i));
        Ok(Rc::new(FileModel {
            id: file.id,
            rel: file.rel.clone(),
            display: file.display.clone(),
            in_run: file.in_run,
            text,
            docs,
            config_index,
            config,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::files::MemFiles;

    #[test]
    fn load_memoises() {
        let files = MemFiles::new().run("a.yml", "job: {}\n");
        let mut l = Loader::new(&files);
        let (x, y) = (l.load("a.yml").unwrap(), l.load("a.yml").unwrap());
        assert!(Rc::ptr_eq(&x, &y));
        assert_eq!((x.rel.as_str(), x.in_run), ("a.yml", true));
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

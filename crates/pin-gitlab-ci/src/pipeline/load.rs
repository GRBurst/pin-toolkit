//! The memoised file loader (V §5.3 "read once, cached", VD43; D300).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use pin_core::files::ProjectFiles;
use pin_core::origin::FileId;
use pin_core::yaml::Doc;

use super::include::config_doc;
use super::value::{Value, file_value};

/// One loaded file: its text, every document and the configuration document.
#[derive(Debug)]
pub(crate) struct FileModel {
    pub id: FileId,
    pub rel: String,
    pub display: String,
    // L6: read by V1c (run-time names) and V1d (FS claims), not by V1b.
    #[allow(dead_code)] // V1c/V1d: the run-time and claim paths read it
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
}

impl<'f> Loader<'f> {
    pub(crate) fn new(files: &'f dyn ProjectFiles) -> Self {
        Loader {
            files,
            cache: HashMap::new(),
        }
    }

    pub(crate) fn load(&mut self, rel: &str) -> Result<Rc<FileModel>, LoadError> {
        if let Some(hit) = self.cache.get(rel) {
            return hit.clone();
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
    fn load_header_config() {
        let files = MemFiles::new().repo("h.yml", "spec: {}\n---\njob: {}\n");
        let m = Loader::new(&files).load("h.yml").unwrap();
        assert_eq!(m.config_index, Some(1));
        assert!(matches!(&m.config, Some(Value::Map(c)) if c.get("job").is_some()));
    }
}

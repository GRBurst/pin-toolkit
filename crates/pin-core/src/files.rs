//! The project's files as the pure pipeline sees them (V §5.3, §6.1 globs;
//! D296). [`ProjectFiles`] is the contract; [`include_glob`] is GitLab's
//! include-glob conversion, shared by every implementation.

use std::sync::Arc;

use regex::Regex;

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
}

/// The run's files plus on-demand reads of other repository files.
///
/// Contract: `get` refuses `..` segments and absolute paths (`None`);
/// `glob` returns the sorted, non-ignored repository files matching
/// [`include_glob`].
pub trait ProjectFiles {
    fn run_files(&self) -> &[ProjectFile];
    /// A repository file by `rel`. `None` = no such file, or refused.
    fn get(&self, rel: &str) -> Option<&ProjectFile>;
    /// Sorted rels of the non-ignored repository files matching `pattern`.
    fn glob(&self, pattern: &str) -> Vec<String>;
}

/// GitLab's include-glob conversion ([G2]): `**/` matches zero or more
/// directories, `**` any run of characters, `*` any run within one directory.
/// Every other character is literal.
pub fn include_glob(pattern: &str) -> Regex {
    let s = regex::escape(pattern)
        .replace(r"\*\*/", "(?:.*/)?")
        .replace(r"\*\*", ".*")
        .replace(r"\*", "[^/]*");
    Regex::new(&format!("^{s}$")).expect("escaped pattern")
}

#[cfg(test)]
mod tests {
    use super::include_glob;

    #[test]
    fn glob_star_stays_in_dir() {
        let re = include_glob("configs/*.yml");
        assert!(re.is_match("configs/a.yml"));
        assert!(!re.is_match("configs/s/b.yml"));
    }

    #[test]
    fn glob_double_star() {
        let re = include_glob("configs/**.yml");
        assert!(re.is_match("configs/a.yml"));
        assert!(re.is_match("configs/s/b.yml"));
        let re = include_glob("configs/**/*.yml");
        assert!(re.is_match("configs/s/b.yml"));
        assert!(re.is_match("configs/a.yml"));
    }

    #[test]
    fn glob_double_star_root_level() {
        assert!(include_glob("**/*.yml").is_match("a.yml"));
    }

    #[test]
    fn glob_escapes() {
        assert!(include_glob("a.b+c/*.yml").is_match("a.b+c/x.yml"));
        assert!(!include_glob("a.b+c/*.yml").is_match("aXb+c/x.yml"));
    }
}

//! Group configs (P §6.1, M-G): the `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project root that is no repository of its
//! own. [`chain`] finds a project's group folders and files from a
//! [`Probe`] of the filesystem; [`resolve_trusted`] turns `trusted-groups`
//! into canonical folders below `$HOME`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Fatal;

/// The name of a group file (as a repository file, D525).
pub const FILE: &str = ".pin-toolkit.toml";

/// What [`chain`] needs of one project.
#[derive(Debug, Clone, Copy)]
pub struct ChainInput<'a> {
    /// The canonical project root.
    pub root: &'a Path,
    /// The canonical absolute `$HOME`, never `/` (D538).
    pub home: Option<&'a Path>,
    /// The canonical `trusted-groups` (`[]` when no global file was read).
    pub trusted: &'a [PathBuf],
    pub ci: bool,
    /// The global config was named (`--global-config`, env; D522).
    pub named_global: bool,
    /// `group-config-in-ci` (PD44).
    pub opt_in: bool,
}

/// The filesystem as [`chain`] sees it.
pub trait Probe {
    /// `dir/.git` exists (a folder or a file).
    fn git(&self, dir: &Path) -> bool;
    /// `dir/.pin-toolkit.toml` exists (a symbolic link included).
    fn file(&self, dir: &Path) -> bool;
}

/// A project's group folders and files (D518).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chain {
    /// The folders meeting conditions 1–4 and 6, outermost first, with or
    /// without a file.
    pub dirs: Vec<PathBuf>,
    /// `dir/FILE` of the `dirs` with a file, outermost first.
    pub files: Vec<PathBuf>,
    /// PD46: `root/FILE` as the innermost group layer of a loose root.
    pub loose: Option<PathBuf>,
    /// The files not applied, for the run's messages.
    pub skipped: Vec<(PathBuf, Skip)>,
}

/// Why a group file is not applied (D528).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Untrusted,
    Ci,
}

/// The group chain of one project (§F.4).
// build-up: MG.T10, MG.T11 (the stub finds no group)
pub fn chain(_input: &ChainInput<'_>, _probe: &impl Probe) -> Chain {
    Chain::default()
}

/// `dir` meets conditions 2–4 of a group folder (D530).
// build-up: MG.T11
pub fn is_group_dir(_dir: &Path, _home: &Path, _trusted: &[PathBuf], _probe: &impl Probe) -> bool {
    false
}

/// The canonical absolute `$HOME` of `vars`, `None` for a relative,
/// missing or `/` home (D538).
// build-up: MG.T11
pub fn canonical_home(_vars: &BTreeMap<String, String>) -> Option<PathBuf> {
    None
}

/// The canonical `trusted-groups` entries, each strictly below `home`;
/// `global` names the global file in the error (D519).
// build-up: MG.T12
pub fn resolve_trusted(
    _entries: &[String],
    _home: Option<&Path>,
    _global: &str,
) -> Result<Vec<PathBuf>, Fatal> {
    Ok(Vec::new())
}

/// The real filesystem.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsProbe;

// build-up: MG.T11 (the stub sees nothing)
impl Probe for FsProbe {
    fn git(&self, _dir: &Path) -> bool {
        false
    }

    fn file(&self, _dir: &Path) -> bool {
        false
    }
}

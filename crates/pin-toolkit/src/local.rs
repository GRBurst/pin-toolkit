//! The local copies of a run (D640, D647, V1e-2a): checkouts that may serve
//! the files of a followed project, found and qualified here because the
//! owner check and the cwd are the toolkit's; pin-core routes and reads.
#![allow(dead_code)] // build-up: V1e2a.T2

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::follow::LocalCopies;
use pin_core::policy::ProjectPath;

use crate::Process;
use crate::config::EffSources;

/// A checkout found without a `sources` entry.
pub(crate) struct Candidate {
    root: PathBuf,
    /// The host (`host_key` form) and path of its origin.
    origin: Option<(String, ProjectPath)>,
    owned: bool,
    /// `root` for messages, relative to the cwd.
    shown: String,
}

/// The run's repositories, looked at once per run.
#[derive(Default)]
pub(crate) struct RunCandidates(Vec<Candidate>);

/// The checkouts directly in each listed group folder, each folder scanned
/// once per run (D606).
#[derive(Default)]
pub(crate) struct GroupScan(RefCell<BTreeMap<PathBuf, Vec<Candidate>>>);

/// The local copies of one project's run: the verdicts on its trusted
/// `sources` paths, the run's repositories and the children of its
/// `group_dirs`; `listed` are the run's `trusted-groups` folders.
pub(crate) fn copies(
    p: &Process,
    run: &RunCandidates,
    scan: &GroupScan,
    group_dirs: &[PathBuf],
    listed: &[PathBuf],
    s: &EffSources,
    home: Option<&Path>,
) -> LocalCopies {
    let _ = (p, run, scan, group_dirs, listed, s, home);
    LocalCopies::default()
}

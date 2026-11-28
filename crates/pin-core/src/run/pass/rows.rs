//! Steps 9–10 of the pass (V §5.4, §8; D401–D403): one row per group at
//! its edit site, skipped and failed rows per use site, orphans, and the
//! order of a file's rows. Lane W.

use std::collections::BTreeMap;

use crate::origin::{FileId, Project};
use crate::plugin::ProjectFiles;

use super::{GroupPlan, Merged, PassOut, Planned, UseState};

/// Steps 9–10 (D401–D403; §F.13): the rows of every run file (per-file,
/// group, skip and failed rows, ordered by line and column) and the
/// orphans. Stub: the per-file rows only.
pub(crate) fn assemble<T>(
    _project: &Project<T>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    m: Merged,
    _files: &dyn ProjectFiles,
) -> PassOut {
    PassOut {
        files: m.per_file,
        orphans: Vec::new(),
    }
}

/// One `skipped` row per distinct (use site, reason) for every `Err` use
/// in a run file (delta review H1; `exceeded_reason(c)` when the model
/// exceeded, B.T5b). Stub: none.
pub(crate) fn failed<T>(
    _project: &Project<T>,
    _files: &dyn ProjectFiles,
) -> BTreeMap<FileId, Vec<Planned>> {
    BTreeMap::new()
}

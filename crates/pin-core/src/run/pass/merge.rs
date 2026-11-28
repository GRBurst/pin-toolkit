//! Step 8 of the pass (V §5.4; D400): group splices merged with the
//! per-file findings (one edit per scalar, touching splices conflict,
//! refused edit sites and non-run files never written, definitions read by
//! unpinned uses not pinned per file), then the write guards of
//! `plan_file` over the merged set, before the post-check. Lane M.

use std::collections::{BTreeMap, BTreeSet};

use crate::origin::{FileId, Project};
use crate::plugin::{ProjectFiles, ScanError};

use super::{GroupPlan, Merged, Planned, Routed, UseState};

/// Step 8 (D400; §F.12): the per-file findings and the routed groups as
/// one splice set, `def_pins(…, ∅)` included. Stub: both kept as given.
pub(crate) fn merge<T>(
    per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    routed: Vec<Routed>,
    _groups: &[GroupPlan],
    _project: &Project<T>,
    _states: &[UseState],
    _files: &dyn ProjectFiles,
) -> Merged {
    Merged { routed, per_file }
}

/// Q1 of §L.3 (D378, D400): a per-file pin at a definition read by a use
/// outside a passing group (failed, dropped, `off`, a group without
/// splices, or a group in `failed`) is dropped. Stub: nothing dropped.
pub(crate) fn def_pins<T>(
    _m: &mut Merged,
    _project: &Project<T>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    _failed: &BTreeSet<usize>,
) {
}

/// The write guards (`run::guard`) over every run file's merged findings,
/// before the post-check; a mark on a group drops the whole group (B.T11c,
/// delta review H4). Stub: nothing marked.
pub(crate) fn guard(_m: &mut Merged, _files: &dyn ProjectFiles) {}

//! Step 6 of the pass (V §5.4, §5.5; D398): the representative's plan
//! routed through every use of its group to the edit site, and the
//! comment written at the version part's scalar. Lane T.

use crate::origin::{Plan, Project};
use crate::plugin::ProjectFiles;

use super::{GroupPlan, Routed};

/// Step 6 (D398; §F.12): one `Routed` per resolved group; `plans` holds
/// `(group index, the representative's plan)`. Stub: no group routed.
pub(crate) fn edits<T>(
    _project: &Project<T>,
    _groups: &[GroupPlan],
    _plans: Vec<(usize, Plan)>,
    _files: &dyn ProjectFiles,
) -> Vec<Routed> {
    Vec::new()
}

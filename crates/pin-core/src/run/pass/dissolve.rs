//! Step 4a of the pass (V §5.4 step 4a, §5.9; D413–D416): groups whose
//! every outcome is a resolve-anyway case enabled for their variable are
//! dissolved into site groups, one per use site, checked as literal
//! groups. Lane C (T6–T10).

use crate::origin::Project;
use crate::plugin::{Plugin, ProjectFiles};
use crate::run::Ctx;

use super::{GroupPlan, UseState};

/// Step 4a (§F.2): `groups` with the dissolved ones flagged and one site
/// group per formed site appended (C1, C2). Async: a site group's literal
/// decisions come from `Ctx::decide_at` (C7).
pub(crate) async fn step4a<P: Plugin>(
    _p: &P,
    _ctx: &Ctx,
    _project: &Project<P::Target>,
    _states: &[UseState],
    _parsed: &[Option<P::Parsed>],
    groups: Vec<GroupPlan>,
    _files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    groups
}

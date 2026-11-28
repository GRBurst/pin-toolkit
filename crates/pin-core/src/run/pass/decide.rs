//! Steps 3–5 of the pass (V §5.4; D396; VD9, VD10, VD38, VD47, M4): drop
//! the uses policy turns off or ignores, parse each use once, decide it with
//! its group's class, then the share check and the leak guard per group.
//! Lane P.

use crate::origin::Project;
use crate::plugin::{Plugin, ProjectEnv, ProjectFiles, Selection};
use crate::run::Ctx;

use super::{GroupPlan, UseState};

/// Step 3 (D396; §F.11): the state of every use of `project` (in use
/// order) and its parse (`None`: dropped, failed or not parsed).
/// Stub: every use `UseState::default()`, nothing parsed.
pub(crate) async fn uses<P: Plugin>(
    _p: &P,
    _ctx: &Ctx,
    project: &Project<P::Target>,
    _env: &ProjectEnv,
    _sel: &Selection,
) -> (Vec<UseState>, Vec<Option<P::Parsed>>) {
    let states = project.uses.iter().map(|_| UseState::default()).collect();
    let parsed = project.uses.iter().map(|_| None).collect();
    (states, parsed)
}

/// Steps 4–4b (D396; VD38, VD47; §F.11): the groups of the surviving uses
/// with their outcomes, row and representative (a representative's parse
/// error is `states[rep].parse_err`). Stub: no group.
pub(crate) fn check<T>(
    _project: &Project<T>,
    _states: &[UseState],
    _files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    Vec::new()
}

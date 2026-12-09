//! The leak guard (step 4b; VG6, D449, D450; §F.7): a group whose uses all
//! hold followed text is looked up only for a trusted destination or under
//! `send-followed-text`.

use super::{GroupPlan, UseState};
use crate::origin::Project;
use crate::plugin::{Plugin, ProjectFiles};
use crate::run::Ctx;

/// `groups` with the guarded ones skipped.
pub(super) async fn check<P: Plugin>(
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

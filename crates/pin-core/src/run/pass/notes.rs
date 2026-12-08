//! The A3 notes (VD68, row 86; D422): the variables a use reads that were
//! not resolved because the use was not looked up. Lane N (T19, T20).

use crate::origin::Project;
use crate::plugin::{Plugin, ProjectFiles};
use crate::report::VarNote;

use super::{GroupPlan, UseState};

/// One note per (site, name, reason), sorted (C5, §F.7).
pub(crate) fn notes<P: Plugin>(
    _p: &P,
    _project: &Project<P::Target>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    _files: &dyn ProjectFiles,
) -> Vec<VarNote> {
    Vec::new()
}

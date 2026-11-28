//! The project pass (V §5.4 steps 3–10 without 4a; D392): one plugin's
//! project model turned into rows and edits for every run file of a
//! round. The driver [`plan`] runs the steps of its modules: `prescan`
//! (step 2b), `decide` (steps 3–5), `route` (step 6), `merge` (step 8 and
//! the write guards), `post` (step 7) and `rows` (steps 9–10). The types
//! here are the vocabulary the steps share (§F.10 of the V1d-2 plan).

// Every step is a stub until its lane fills it, and an item unused in one
// lane's tests is used in another's: the pass is checked whole once it
// is enabled.
#![allow(dead_code)] // build-up: V1d2b.T21

use std::collections::BTreeMap;

use crate::edit::Splice;
use crate::origin::{Exceeded, FileId, Plan};
use crate::plugin::{Finding, Plugin, ProjectEnv, ProjectFiles, ScanError, Selection};
use crate::policy::{Decision, Location};
use crate::report::{Skip, VarKeys};
use crate::run::Ctx;
use crate::share::{Group, Outcome, Seen};

mod decide;
#[cfg(test)]
pub(crate) mod fake;
mod merge;
mod post;
mod prescan;
mod route;
mod rows;

/// One plugin's pass over one project in one round (D392, D394).
pub struct PassIn<'a> {
    /// The run files (the round's texts, D291) and on-demand reads.
    pub files: &'a dyn ProjectFiles,
    pub env: &'a ProjectEnv,
    pub sel: &'a Selection,
    /// Resolutions in flight for the whole pass, files and groups
    /// together (VD15; `0` behaves as `1`).
    pub concurrency: usize,
}

/// What a pass planned (D392, D403).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassOut {
    /// Every run file of the round: its rows, or why it does not scan.
    pub files: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    /// The orphan definitions the pass pinned (display path, 1-based
    /// line; VD61).
    pub orphans: Vec<(String, usize)>,
}

/// One row as the pass plans it: the finding (its edits included), the
/// variable keys of its row (V §8) and the column that orders rows of one
/// line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub finding: Finding,
    pub var: Option<VarKeys>,
    /// 0-based byte column of the row's token in its line.
    pub col: usize,
}

impl Planned {
    /// A per-file finding: no variable keys, column 0.
    pub fn plain(finding: Finding) -> Self {
        Self {
            finding,
            var: None,
            col: 0,
        }
    }
}

/// What step 3 decided about one use (D396).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct UseState {
    pub seen: Seen,
    /// The decision for the use's group class (M4); kept for step 5.
    pub decision: Option<Decision>,
    pub location: Option<Location>,
    /// `parse_use`'s refusal (the representative's skips its group).
    pub parse_err: Option<Skip>,
}

/// One group after the share check (D396).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupPlan {
    pub group: Group,
    /// Every sharing outcome, in VD38 order.
    pub outcomes: Vec<Outcome>,
    /// The group's row when it is not resolved (the first outcome, a
    /// parse error, ...).
    pub row: Option<Skip>,
    /// The use resolved for the group (step 5); `None`: not resolved.
    pub rep: Option<usize>,
}

/// One resolved group after routing (D398).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Routed {
    /// Index into the pass's `GroupPlan`s.
    pub group: usize,
    pub plan: Plan,
    /// The group's splices (value edits and its comment insertion).
    pub splices: Vec<(FileId, Splice)>,
    /// The group's row when routing refused it (its splices are empty).
    pub row: Option<Skip>,
}

/// The pass's splice set from step 8 on (Q2 of §L.3): the routed groups
/// and every run file's per-file findings, which the write guards, the
/// post-check and the rows see together.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Merged {
    pub routed: Vec<Routed>,
    pub per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
}

/// The one source of the exceeded texts (T26 F5, T30 M2; wording §L.1c
/// Q1). Rows of an exceeded first model: `skipped (<this>)` (B.T5b); of an
/// exceeded post-check model: `unresolved (internal: <this>)` (B.T10).
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d2b.T5b
pub(crate) fn exceeded_reason(c: Exceeded) -> &'static str {
    match c {
        Exceeded::Budget => "the project model exceeds its limit (raise limits.project-units)",
        Exceeded::ScanCut => {
            "the project model exceeds its scan limit (raise limits.project-units)"
        }
    }
}

/// The pass of plugin `p` over one project (V §5.4, D392): `None` when
/// `p` has no project model; the caller then plans every file alone.
pub(crate) async fn plan<P: Plugin>(_p: &P, _ctx: &Ctx, _i: PassIn<'_>) -> Option<PassOut> {
    None
}

/// Test-only step budget of the pass's walks (§K R3), as pin-gitlab-ci's
/// `pipeline::value::steps`: every walk ticks once per step, and a walk
/// that ticks more often than the budget allows panics.
#[cfg(test)]
pub(crate) mod steps {
    use std::cell::Cell;

    thread_local!(static LEFT: Cell<usize> = const { Cell::new(usize::MAX) });

    /// Allows `n` more steps on this thread.
    pub(crate) fn budget(n: usize) {
        LEFT.with(|c| c.set(n));
    }

    /// One step of a walk.
    pub(crate) fn tick() {
        LEFT.with(|c| {
            let n = c.get();
            assert!(n > 0, "step budget exhausted: the walk is not linear");
            c.set(n - 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guard (T26 F5, T30 M2): each cause has its own text, and both name
    /// the setting that raises the limit.
    #[test]
    fn exceeded_reason_names_the_cause() {
        let budget = exceeded_reason(Exceeded::Budget);
        let scan = exceeded_reason(Exceeded::ScanCut);
        assert_ne!(budget, scan);
        for text in [budget, scan] {
            assert!(text.contains("limits.project-units"), "{text}");
        }
    }
}

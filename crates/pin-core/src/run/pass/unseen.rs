//! Case E, `unseen-include` (V §5.4 step 4a, §5.9; D488–D494): a use whose
//! only failure is an include that was not read is lent the composition the
//! plugin saw (`Failed.as_seen`) as an `Ok` value for the grouping steps
//! (`lend`, before step 3), and gets its failure back unless a pin holds it
//! (`settle`, right after the leak guard). Scaffold (T3): `lend` lends
//! nothing, `settle` changes nothing; T9 and T11 fill them.

use std::collections::{BTreeMap, BTreeSet};

use super::GroupPlan;
use crate::origin::{Composed, Failed, Project};
use crate::report::Skip;
use crate::run::Ctx;

/// The uses lent their `as_seen` composition, by use index, with the
/// failure they had (D488).
#[derive(Debug, Default)]
pub(super) struct Lent {
    uses: BTreeMap<usize, Failed>,
}

impl Lent {
    /// Each lent use with its VD5 reason (D490: `Seen.unseen`).
    pub(super) fn reasons(&self) -> impl Iterator<Item = (usize, &Skip)> {
        self.uses.iter().map(|(&u, f)| (u, &f.reason))
    }
}

/// Lends every use of `project` whose failure carries `as_seen` and whose
/// names case E enables (D488, D489). Stub: lends nothing.
pub(super) fn lend<T>(_ctx: &Ctx, _project: &mut Project<T>) -> Lent {
    Lent::default()
}

/// Gives every lent use that no pin holds its failure back (D492–D494).
/// Stub: nothing.
pub(super) fn settle<T>(_project: &mut Project<T>, _groups: &mut [GroupPlan], _lent: Lent) {}

/// The names of every variable `c` reads, at any depth (D489). Stub: none.
#[allow(dead_code)] // build-up: V1e1c.T3 (a test uses it from T9)
pub(super) fn names<T>(_project: &Project<T>, _c: &Composed) -> BTreeSet<String> {
    BTreeSet::new()
}

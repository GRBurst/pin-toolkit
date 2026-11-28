//! Step 7 of the pass (V §5.4; D397, D399; VD16): every planned splice
//! applied, the model built again over the edited files, and a file whose
//! edits change another reference loses its edits. Lane T.

use std::collections::BTreeSet;

use crate::origin::Project;
use crate::plugin::{Plugin, ProjectEnv};

use super::{Merged, PassIn};

/// Step 7 (D397, D399; §F.12): the post-check of every planned splice in
/// the files a use reads, with a second round after `drop_pins` (bound to
/// `merge::def_pins` by the driver). Stub: `m` unchanged, no second model.
pub(crate) fn check<P: Plugin>(
    _p: &P,
    _i: &PassIn<'_>,
    _env: &ProjectEnv,
    _first: &Project<P::Target>,
    m: Merged,
    _drop_pins: &dyn Fn(&mut Merged, &BTreeSet<usize>),
) -> Merged {
    m
}

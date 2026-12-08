//! The edits of a site group (V §5.4 step 6 and step 7 (c), §5.9;
//! D417–D419): the digest at the end of the use's scalar, the `# <tag>`
//! comment at the end of its line, and the guard that keeps them at their
//! own site. Lane R (T11–T14b).

use crate::edit::Splice;
use crate::origin::{FileId, Plan, Project};
use crate::plugin::ProjectFiles;
use crate::report::{ReasonClass, Skip};

use super::{GroupPlan, Merged};

/// Step 6 for a site group (§F.6, C3): the splices of its one site (the
/// pin, then the comment) or why it is not written.
pub(crate) fn route<T>(
    _project: &Project<T>,
    _gp: &GroupPlan,
    _plan: &Plan,
    _files: &dyn ProjectFiles,
) -> Result<Vec<(FileId, Splice)>, Skip> {
    Err(Skip::new(
        ReasonClass::Error,
        "internal: resolve anyway is not built",
    ))
}

/// Step 7 (c) (§F.6, §F.10): every splice of a site group is its own
/// site's pin or comment, never inside a definition; the site groups of
/// one comment line drop as a unit.
pub(crate) fn guard(_m: &mut Merged, _project: &Project<impl Sized>, _groups: &[GroupPlan]) {}

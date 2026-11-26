//! The pure GitLab pipeline model (V §6.1 local part, §6.2; D294-D317): which
//! files form which pipeline, how they merge, and how `extends`, `!reference`
//! and `default:` shape each job. Reads go through `ProjectFiles`; nothing
//! here does I/O or is wired into a run (D295).
// D314: the lane pieces are `pub(crate)` and stay unused until `evaluate` calls
// them (T25 removes this line).
#![cfg_attr(not(test), allow(dead_code))]

pub(crate) mod include;
pub(crate) mod load;
pub(crate) mod merge;
pub(crate) mod roots;
pub(crate) mod structure;
pub(crate) mod uses;
pub(crate) mod value;

use pin_core::origin::FileId;

/// Why a file is the root of a pipeline (V §6.1 Roots, VD3, VD4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    /// `.gitlab-ci.yml`.
    Main,
    /// The local target of a `trigger: include:` of an evaluated job.
    Child,
    /// A walked file that no include reaches.
    Orphan,
    /// The lowest path of a walked include cycle that no root reaches.
    Cycle,
}

/// One pipeline root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub file: FileId,
    pub rel: String,
    pub kind: RootKind,
}

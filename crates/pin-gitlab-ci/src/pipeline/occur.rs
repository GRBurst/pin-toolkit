//! Occurrences (V §6.7): every read of a definition that is not a target
//! use, including definitions read outside a pulled reference (VD36) and
//! names forwarded to other pipelines (VD19). Bounded (D366).

/// Where a trigger job's `trigger:` leads (§F.9, D365, D371): the child
/// pipeline read, a child that cannot be read and why, or a downstream
/// project (not followed in this version).
#[allow(dead_code)] // build-up: V1d1.T38b (no test uses it before T25)
pub(super) enum Child {
    Read(String),
    Unread { path: String, cause: String },
    Downstream(String),
}

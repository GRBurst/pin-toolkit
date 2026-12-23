//! A file of a local repository, read from its git objects at a ref (V
//! §5.3, D641): never the working tree or the index (VD57). No type here
//! names the git library (D642).

/// The most bytes a blob read may hold: the Files API's cap (VD54).
pub const BLOB_CAP: u64 = 1 << 20;
/// The most bytes a tree object may hold (D645).
pub const TREE_CAP: u64 = 8 << 20;
/// The most components of a file path (D645).
pub const MAX_COMPONENTS: usize = 64;
/// The most symbolic refs followed from `refs/remotes/origin/HEAD` (D644).
pub const SYMREF_DEPTH: usize = 5;
/// The most bytes a tag or commit object may hold (D663).
pub const HEADER_CAP: u64 = 1 << 20;
/// The most tag objects peeled to a commit (D663).
pub const PEEL_DEPTH: usize = 5;

/// A file found at a ref, not read yet (D641).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// The ref it was found at (e.g. `refs/tags/v1`), or the commit SHA.
    pub refname: String,
    /// 40-hex, as `blob`.
    pub commit: String,
    pub blob: String,
    pub size: u64,
}

/// What a repository does not have: the next source is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    NoCheckout,
    NoRef,
    /// Also an entry that is not a regular file (D645).
    NoFile,
}

/// Why a repository cannot be read at all (VD50, D643).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    Reftable,
    Sha256,
    /// `promisor`: the repository is a partial clone.
    LacksObject {
        promisor: bool,
    },
    Open,
}

/// Why no text was read. `NotFound` and `Unusable` go on to the next
/// source; the others end the want, as on the API path (D645).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitReadError {
    NotFound(Miss),
    Unusable(Unusable),
    TooLarge,
    NotUtf8,
}

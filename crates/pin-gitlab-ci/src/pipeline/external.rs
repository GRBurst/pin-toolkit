//! The external includes of a pipeline (V §6.1, VD46, VD51, VD55, VD59;
//! D458, D506): what `GitLabCi::externals` asks pin-core's follow phase to
//! read.

use pin_core::files::ProjectFiles;
use pin_core::follow::{Scope, Want};
use pin_core::plugin::ProjectEnv;

/// The wants of `scope`: the run files' includes (`Scope::Run`), or only
/// the includes of the followed files `Scope::Followed` names.
pub(crate) fn wants(_files: &dyn ProjectFiles, _env: &ProjectEnv, _scope: Scope<'_>) -> Vec<Want> {
    vec![]
}

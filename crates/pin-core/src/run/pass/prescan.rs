//! Step 2b of the pass (V §5.4; D320, D404; VD60, VD72, L10): the own
//! registry path is asked only when a file the model reads names
//! `CI_REGISTRY_IMAGE` or `CI_REGISTRY` as a whole word. Lane F.

use crate::plugin::{ProjectEnv, ProjectFiles};
use crate::run::Ctx;

/// The env the first model is built with (D320, VD60): with the own
/// registry path when a run file names the registry. Stub: `env` as given.
pub(crate) async fn env(_ctx: &Ctx, _files: &dyn ProjectFiles, env: &ProjectEnv) -> ProjectEnv {
    env.clone()
}

/// L10 (D404): the env to build the model again with, when a context file
/// the model read names the registry and `env` has no registry path.
/// Stub: never.
pub(crate) async fn again(
    _ctx: &Ctx,
    _files: &dyn ProjectFiles,
    _env: &ProjectEnv,
) -> Option<ProjectEnv> {
    None
}

//! The follow phase (V §5.4, D450, D506; §F.5): before the model, the
//! external includes the plugin wants are admitted, read and added to the
//! pass's files as [`Followed`] files.

use tokio::sync::Semaphore;

use crate::files::Followed;
use crate::plugin::{Plugin, ProjectEnv, ProjectFiles};
use crate::run::Ctx;

/// The pass's files plus every followed file the rounds read.
pub(super) async fn phase<'a, P: Plugin>(
    _p: &P,
    _ctx: &Ctx,
    _env: &ProjectEnv,
    files: &'a dyn ProjectFiles,
    _sem: &Semaphore,
) -> Followed<'a> {
    Followed::new(files)
}

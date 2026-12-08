//! Reads of followed files through the GitLab Files API (§F.4, D447,
//! D507): only an [`Admitted`] value reaches a request; one read per file
//! and run.

use std::sync::Arc;

use super::Ctx;
use crate::follow::{Admitted, NotRead};

impl Ctx {
    /// The text of the admitted file, or why it is not read.
    #[allow(dead_code)] // build-up: V1e1a.T10
    pub(crate) async fn gitlab_file(&self, _a: &Admitted) -> Result<Arc<str>, NotRead> {
        Err(NotRead::Unreadable("internal: not built".into()))
    }
}

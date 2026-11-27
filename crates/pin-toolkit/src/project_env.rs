//! The [`pin_core::plugin::ProjectEnv`] of a run (D391): GitLab hosts in
//! config order (D339), the primary host from the GitLab environment, the
//! origin from the git remote and the model's budget from
//! `limits.project-units`. The toolkit owns the config; pin-core stays
//! generic.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2b

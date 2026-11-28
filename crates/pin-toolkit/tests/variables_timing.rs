//! CI variables at the binary level (V1d-2b): the time a run with the
//! project pass takes on a large config (D408).
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

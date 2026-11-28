//! Adversarial tests at the binary level (V1d-2b Lane X2): wrong-digest
//! routes through `extends:`, templates, conditional includes and the
//! merge of group and per-file edits. Every test writes its shape (§G.1
//! of the V1d-2 plan) with `support::run_pass_repo`, checks the exact
//! bytes of every file, `support::assert_no_wrong_digest` (D407) and the
//! exit code, and keeps the control job `ctl` pinned.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

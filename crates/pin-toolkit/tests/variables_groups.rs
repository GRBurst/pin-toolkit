//! CI variables at the binary level (V1d-2b): groups and policy. A pinned
//! definition and its uses (S1, S3, S8, …), the rows of a group (`variable`,
//! `uses`, the human suffix), skipped groups and their reasons.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

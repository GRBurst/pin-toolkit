//! CI variables at the binary level (V1d-2b): where values come from.
//! Sources (includes, components, the own registry), the registry pre-scan,
//! orphan files and the warnings of files the pass could not read.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

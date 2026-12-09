//! Group configs in CI (P §6.1, §6.5, PD44, M-G): the default global file
//! is not read, group files apply only with a named global config that
//! opts in (`group-config-in-ci`). Kept apart from `group_config.rs` so its
//! env (`CI` set) never leaks into the non-CI cases.

mod support;

//! Decision 7 (D381): the ignore files of a walk, read safely. An in-repo
//! `.gitignore`, `.ignore` or `info/exclude` that is a symlink, a FIFO or
//! device, unreadable or larger than 1 MiB is not read: it counts as absent
//! and the run warns. Precedence and git conditions follow the `ignore` crate
//! as the walk used it before. One module for `walk.rs` and `FsFiles`;
//! no plugin is known here.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d2a.T11

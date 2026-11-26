//! `ProjectFiles` over the filesystem (V §5.3): run files read up front,
//! other files once on demand, confined to the project root and capped.
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d-2

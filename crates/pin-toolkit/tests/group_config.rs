//! Group configs (P §6.1–§6.5, M-G): `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project, outside CI. The scratch home
//! comes from `support::home_tree`, the run's env from `support::home_env`.

mod support;

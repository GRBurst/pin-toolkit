//! The classic Helm repository: its URL, index and client (M8b).

#[allow(dead_code)] // until the client uses it (T11)
mod index;
mod url;

pub use url::{RepoUrl, RepoUrlError};

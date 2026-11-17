//! Network policy shared by the registry and GitLab clients (D64, D71).
//! M3r holds only the HTTP client builder and its redirect policy
//! (`http`); the retry core follows in M3a.

#[cfg(any(feature = "oci", feature = "gitlab"))]
pub(crate) mod http;

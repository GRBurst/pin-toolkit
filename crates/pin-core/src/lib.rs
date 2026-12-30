pub mod ci;
pub mod diag;
pub mod edit;
pub mod files;
pub mod follow;
pub mod git;
#[cfg(feature = "helm-repo")]
pub mod helmrepo;
// D38 (review M3): the raw GitLab client only under `test-support`.
#[cfg(all(feature = "gitlab", feature = "test-support"))]
#[doc(hidden)]
pub mod gitlab;
#[cfg(all(feature = "gitlab", not(feature = "test-support")))]
pub(crate) mod gitlab;
pub mod keys;
pub mod moved;
pub mod net;
pub mod oci;
pub mod origin;
pub mod plugin;
pub mod policy;
pub mod registry_host;
pub mod report;
pub mod run;
pub(crate) mod secret;
pub mod share;
pub mod term;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod test_clock;
#[cfg(all(feature = "test-support", feature = "yaml"))]
#[doc(hidden)]
pub mod test_support;
pub mod text;
pub mod ver;
#[cfg(feature = "yaml")]
pub mod yaml;

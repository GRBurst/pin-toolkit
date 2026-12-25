pub mod chart;
#[cfg(feature = "oci")]
mod chart_decide;
#[cfg(feature = "oci")]
pub(crate) mod creds;
#[cfg(feature = "oci")]
mod decide;
pub mod image_ref;
// D38 (review M3): the raw registry client is reachable from outside the
// crate only under `test-support` (dev-dependencies); plugins resolve
// through `Ctx`.
#[cfg(all(feature = "oci", feature = "test-support"))]
#[doc(hidden)]
pub mod registry;
#[cfg(all(feature = "oci", not(feature = "test-support")))]
pub(crate) mod registry;
pub mod splice;

pub use chart::ChartRef;
#[cfg(feature = "oci")]
pub use chart_decide::{ChartDecision, decide_chart, decide_chart_pin, decide_chart_range};
#[cfg(feature = "oci")]
pub use decide::{ImageDecision, decide_image, pin_inline_image, plan_image, plan_image_recorded};
pub use image_ref::ImageRef;
#[cfg(all(feature = "oci", feature = "test-support"))]
#[doc(hidden)]
pub use registry::RegistryClient;
#[cfg(feature = "oci")]
pub use registry::{RegError, manifest_digest};
pub use splice::{splice_update, splice_value};

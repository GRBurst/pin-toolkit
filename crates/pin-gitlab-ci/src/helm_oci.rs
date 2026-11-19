//! Policy of `helm-oci` targets (C5): reference identity and resolution.
//! Stub until M7.T20.

use pin_core::plugin::{Finding, Source};
use pin_core::report::{Notice, Status};
use pin_core::run::Ctx;

use crate::HELM_OCI;
use crate::discover::PinTarget;

/// The `ignore` key and `reference` of a chart: the value (T20 makes it
/// canonical).
pub(crate) fn reference(value: &str, _version: Option<&str>) -> String {
    value.to_string()
}

pub(crate) async fn resolve(_ctx: &Ctx, src: &Source<'_>, t: &PinTarget) -> Finding {
    Finding {
        line: t.line(),
        kind: HELM_OCI,
        reference: t.value().to_string(),
        old: src.text[t.start()..t.end()].to_string(),
        new: None,
        status: Status::Unresolved,
        reason: Some("todo".to_string()),
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
}

//! Policy of `helm-oci` targets (C5, D90–D97): reference identity and the
//! no-request outcomes. Resolution is wired in M7.T21.

use pin_core::oci::ChartRef;
use pin_core::oci::chart::{is_helm_exact, version_of};
use pin_core::plugin::{Finding, Source};
use pin_core::report::Status;
use pin_core::run::Ctx;

use crate::HELM_OCI;
use crate::discover::PinTarget;
use crate::policy::{base, with};

/// The `reference` and `ignore` key of a chart: `oci://host/repo[:version]`
/// with the version from `--version` or the ref tag (D95); the value as
/// written when it does not parse.
pub(crate) fn reference(value: &str, version: Option<&str>) -> String {
    match ChartRef::parse(value) {
        Ok(c) => c.canonical(version.or(c.tag.as_deref()).map(version_of).as_deref()),
        Err(_) => value.to_string(),
    }
}

fn templated(s: &str) -> bool {
    s.contains(['$', '`'])
}

/// A helm chart target → its row (§F.10). Outcomes that need no request
/// come first, in the order of the behaviour table.
pub(crate) async fn resolve(_ctx: &Ctx, src: &Source<'_>, t: &PinTarget) -> Finding {
    let mut f = base(src, t, HELM_OCI);
    let PinTarget::HelmOci {
        value,
        version,
        devel,
        skip,
        ..
    } = t
    else {
        return with(f, Status::Unresolved, Some("not a helm target".into()));
    };
    let ver = version.as_ref().map(|v| v.value.as_str());
    f.reference = reference(value, ver);
    let skipped = |f: Finding, why: String| with(f, Status::Skipped, Some(why));
    if let Some(why) = skip {
        return skipped(f, why.clone());
    }
    if templated(value) || ver.is_some_and(templated) {
        return skipped(f, "templated reference".into());
    }
    let Ok(c) = ChartRef::parse(value) else {
        return skipped(f, "unparseable reference".into());
    };
    if let (Some(tag), Some(v)) = (c.tag.as_deref(), ver)
        && tag != v
    {
        return skipped(f, format!("chart tag {tag} and --version {v} differ"));
    }
    if *devel && c.tag.is_none() && ver.is_none() && c.digest.is_none() {
        return skipped(f, "--devel without --version".into());
    }
    let wanted = ver.map(str::to_string).or(c.tag.as_deref().map(version_of));
    if let Some(v) = wanted.filter(|v| !is_helm_exact(v)) {
        return skipped(f, format!("version range {v}"));
    }
    with(f, Status::Unresolved, Some("todo".into()))
}

//! Policy of `helm-oci` targets (C5, D90–D97): reference identity and the
//! no-request outcomes, then `decide_chart` and the edits.

use pin_core::edit::{Splice, requote};
use pin_core::oci::chart::{is_helm_exact, tag_of, version_of};
use pin_core::oci::{ChartDecision, ChartRef, decide_chart};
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
pub(crate) async fn resolve(ctx: &Ctx, src: &Source<'_>, t: &PinTarget) -> Finding {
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
    let tag = c.tag.clone().or(ver.map(tag_of));
    match decide_chart(ctx, &c, tag.as_deref()).await {
        Err(e) => with(f, Status::Unresolved, Some(e)),
        Ok(ChartDecision::Current) => with(f, Status::Ok, None),
        Ok(ChartDecision::Skip(why)) => skipped(f, why),
        Ok(ChartDecision::Pin { tag, digest, .. }) => {
            let new = ChartRef {
                tag: tag.or(c.tag.clone()),
                digest: Some(digest),
                ..c
            };
            written(f, src, t, &new, Status::Pinned, None)
        }
        Ok(ChartDecision::Update {
            version: p, digest, ..
        }) => {
            let new = ChartRef {
                tag: c.tag.as_ref().map(|_| tag_of(&p)),
                digest: Some(digest),
                ..c
            };
            let old = ver.unwrap_or_default().to_string();
            written(f, src, t, &new, Status::Updated, ver.map(|_| (old, p)))
        }
    }
}

/// `f` written: the chart word → `new` (quotes kept); on an update the
/// `--version` token → the new version, with reason `--version {old} ->
/// {new}`. Edits are sorted by start. An update needing a `--version` token
/// that has no span is `skipped`.
fn written(
    mut f: Finding,
    src: &Source<'_>,
    t: &PinTarget,
    new: &ChartRef,
    status: Status,
    version: Option<(String, String)>,
) -> Finding {
    let PinTarget::HelmOci {
        start,
        end,
        version: tok,
        ..
    } = t
    else {
        return with(f, Status::Unresolved, Some("not a helm target".into()));
    };
    let chart = requote(&src.text[*start..*end], &new.to_string());
    let mut edits = vec![Splice::replace(*start, *end, chart.clone())];
    if let Some((old, p)) = version {
        let Some((vs, ve)) = tok.as_ref().and_then(|v| v.span) else {
            return with(f, Status::Skipped, Some("--version not editable".into()));
        };
        edits.push(Splice::replace(vs, ve, requote(&src.text[vs..ve], &p)));
        f.reason = Some(format!("--version {old} -> {p}"));
    }
    edits.sort_by_key(|e| e.start);
    f.status = status;
    f.edits = edits;
    f.new = Some(chart);
    f
}

//! Helm chart policy in core (C5, M7): the decision for one `oci://` chart
//! reference. Resolvers are reached only through the `Ctx` entry points
//! (D38). Component model of M4b-3 `decide_ref` (charts are bumped when
//! pinned, D94), not `decide_image`.

use crate::oci::ChartRef;
use crate::oci::chart::{chart_versions, highest_stable, tag_of};
use crate::oci::registry::RegError;
use crate::report::Notice;
use crate::run::Ctx;

/// What to do with one chart reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartDecision {
    /// Already pinned to the current digest.
    Current,
    /// Pin; `tag` = `Some(t)` only for a tagless reference (write `:t`).
    /// `note` = the M4b-3 moved-tag reason and notice (T23).
    Pin {
        tag: Option<String>,
        digest: String,
        note: Option<(String, Notice)>,
    },
    /// Bump to `version` (no `+`, so the tag is the version). `note` = the
    /// `bumped` text and notice when bumping away from a moved tag (T23).
    Update {
        version: String,
        digest: String,
        note: Option<(String, Notice)>,
    },
    /// Leave unchanged, with a reason.
    Skip(String),
}

/// The inner message of a registry error (no `unresolved:` prefix).
fn inner(e: RegError) -> String {
    match e {
        RegError::Unresolved(m) | RegError::Network(m) => m,
    }
}

/// Decide the chart `c`. `tag` = the OCI tag to resolve (the reference tag
/// verbatim, or `tag_of(--version)`), `None` = tagless. Precondition (the
/// caller): no `$`, no range, tag and `--version` agree. `Err` is the exact
/// `unresolved` reason: digest errors report the inner message, tag-list
/// errors read `tag list: {e}`.
pub async fn decide_chart(
    ctx: &Ctx,
    c: &ChartRef,
    tag: Option<&str>,
) -> Result<ChartDecision, String> {
    let Some(tag) = tag else {
        return tagless(ctx, c).await;
    };
    let digest = ctx.oci_chart_digest(c, tag).await.map_err(inner)?;
    if c.digest.as_deref() == Some(digest.as_str()) {
        return Ok(ChartDecision::Current);
    }
    // A pinned digest that differs is a moved tag: re-pin (T23 adds the verdict).
    Ok(ChartDecision::Pin {
        tag: None,
        digest,
        note: None,
    })
}

/// No version at all: a digest-only reference is current (nothing to verify,
/// no request); otherwise pin the highest stable version of the tag list.
async fn tagless(ctx: &Ctx, c: &ChartRef) -> Result<ChartDecision, String> {
    if c.digest.is_some() {
        return Ok(ChartDecision::Current);
    }
    let tags = ctx
        .oci_tags(&c.image_ref(None))
        .await
        .map_err(|e| format!("tag list: {e}"))?;
    let version = highest_stable(&chart_versions(&tags))
        .ok_or_else(|| format!("no stable version of {} in the tag list", c.repo))?;
    let tag = tag_of(&version);
    let digest = ctx.oci_chart_digest(c, &tag).await.map_err(inner)?;
    Ok(ChartDecision::Pin {
        tag: Some(tag),
        digest,
        note: None,
    })
}

//! Helm chart policy in core (C5, M7): the decision for one `oci://` chart
//! reference. Resolvers are reached only through the `Ctx` entry points
//! (D38). Component model of M4b-3 `decide_ref` (charts are bumped when
//! pinned, D94), not `decide_image`.

use crate::moved::{Move, MoveClass, MoveFamily, Verdict};
use crate::oci::ChartRef;
use crate::oci::chart::{chart_versions, highest_stable, stable_versions, tag_of, version_of};
use crate::oci::registry::RegError;
use crate::policy::{Decision, Style};
use crate::report::{Notice, ReasonClass, Skip};
use crate::run::{AgePolicy, Ctx};
use crate::ver::docker;
use crate::ver::semver::{Constraint, Dated, highest_match};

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
    /// Leave unchanged, with a reason and its class.
    Skip(Skip),
}

/// The inner message of a registry error (no `unresolved:` prefix).
fn inner(e: RegError) -> String {
    match e {
        RegError::Unresolved(m) | RegError::Network(m) => m,
    }
}

/// A registry error as an `error`-class skip (C4).
fn reg_error(e: RegError) -> Skip {
    Skip::new(ReasonClass::Error, inner(e))
}

/// Decide the chart `c` under `d` (its update settings; `style = off` →
/// `Skip("pinning off by {rule}")`, no request). `tag` = the OCI tag to
/// resolve (the reference tag verbatim, or `tag_of(--version)`), `None` =
/// tagless. Precondition (the caller): no `$`, no range, tag and `--version`
/// agree. `Err` is the exact
/// `unresolved` reason: digest errors report the inner message, tag-list
/// errors read `tag list: {e}`.
pub async fn decide_chart(
    ctx: &Ctx,
    c: &ChartRef,
    tag: Option<&str>,
    d: &Decision,
) -> Result<ChartDecision, Skip> {
    decide_with(ctx, c, tag, d, true).await
}

/// As `decide_chart`, but never a bump: the pin of the current version, with
/// the same moved-tag verdict. Used when `--update` cannot edit `--version`
/// (L1), so the row is pinned as without `--update`.
pub async fn decide_chart_pin(
    ctx: &Ctx,
    c: &ChartRef,
    tag: Option<&str>,
    d: &Decision,
) -> Result<ChartDecision, Skip> {
    decide_with(ctx, c, tag, d, false).await
}

async fn decide_with(
    ctx: &Ctx,
    c: &ChartRef,
    tag: Option<&str>,
    d: &Decision,
    may_bump: bool,
) -> Result<ChartDecision, Skip> {
    if d.style == Style::Off {
        return Ok(ChartDecision::Skip(Skip::new(
            ReasonClass::Off,
            format!("pinning off by {}", d.rule),
        )));
    }
    let Some(tag) = tag else {
        return tagless(ctx, c).await;
    };
    let digest = ctx.oci_chart_digest(c, tag).await.map_err(reg_error)?;
    // A pinned digest that differs is a moved tag (M4b-3, D96): image
    // family, class from the version core before `+`, rules match the
    // canonical reference.
    let version = version_of(tag);
    let full_ref = c.canonical(Some(&version));
    let core = version.split('+').next().unwrap_or_default();
    let mv = c
        .digest
        .as_deref()
        .filter(|old| *old != digest)
        .map(|old| Move {
            family: MoveFamily::Image,
            class: MoveClass::of(Some(core)),
            full_ref: &full_ref,
            version: &version,
            old,
            new: &digest,
        });
    if may_bump && d.update.enabled && docker::parse(&version).is_some() {
        let tags = tag_list(ctx, c).await?;
        let cands = stable_versions(&chart_versions(&tags));
        if let Some(p) = docker::pick_latest_stable(&version, &cands, d.update.allow_major)
            && p != version
        {
            // Charts carry no dates: a guard that needs them blocks the bump
            // (the non-Hub image rule). An age block never hides a moved tag:
            // a stale digest falls through to the re-pin below.
            let age_blocked = d.update.min_age_days > 0 && d.update.unknown_age == AgePolicy::Block;
            if !age_blocked {
                // A bump away from a moved tag: blocked when its action is
                // block (D82 as amended), else noted.
                let note = mv
                    .as_ref()
                    .map(|m| ctx.moved.bumped(m, &p))
                    .transpose()
                    .map_err(|e| Skip::new(ReasonClass::Moved, e))?;
                let digest = ctx
                    .oci_chart_digest(c, &tag_of(&p))
                    .await
                    .map_err(reg_error)?;
                return Ok(ChartDecision::Update {
                    version: p,
                    digest,
                    note,
                });
            }
            if mv.is_none() {
                return Ok(ChartDecision::Skip(Skip::new(
                    ReasonClass::Policy,
                    format!(
                        "release age unknown ({}; {} = block)",
                        c.host,
                        crate::keys::name::PIN_RELEASE_AGE_UNKNOWN
                    ),
                )));
            }
        }
    }
    let note = match mv.as_ref().map(|m| ctx.moved.verdict(m)) {
        None if c.digest.is_some() => return Ok(ChartDecision::Current),
        None => None,
        Some(Verdict::Block(t)) => return Err(Skip::new(ReasonClass::Moved, t)),
        Some(Verdict::Repin { reason, notice }) => Some((reason, notice)),
    };
    Ok(ChartDecision::Pin {
        tag: None,
        digest,
        note,
    })
}

/// Pin of a version range (C5, M8b): the highest version of the chart's tag
/// list that satisfies `range`, and its digest. The caller has checked the
/// policy (`style`). `Err` is the `unresolved` reason.
pub async fn decide_chart_range(
    ctx: &Ctx,
    c: &ChartRef,
    range: &Constraint,
) -> Result<(String, String), Skip> {
    let versions: Vec<_> = chart_versions(&tag_list(ctx, c).await?)
        .into_iter()
        .map(|v| (v, None))
        .collect();
    let version = highest_match(range, &Dated::list(&versions))
        .map(|v| v.as_str().to_string())
        .ok_or_else(|| {
            Skip::new(
                ReasonClass::Error,
                format!("no version of {} matches {}", c.repo, range.as_str()),
            )
        })?;
    let digest = ctx
        .oci_chart_digest(c, &tag_of(&version))
        .await
        .map_err(reg_error)?;
    Ok((version, digest))
}

/// The tag list of the chart's repository.
async fn tag_list(ctx: &Ctx, c: &ChartRef) -> Result<Vec<String>, Skip> {
    ctx.oci_tags(&c.image_ref(None))
        .await
        .map_err(|e| Skip::new(ReasonClass::Error, format!("tag list: {e}")))
}

/// No version at all: a digest-only reference is current (nothing to verify,
/// no request); otherwise pin the highest stable version of the tag list.
async fn tagless(ctx: &Ctx, c: &ChartRef) -> Result<ChartDecision, Skip> {
    if c.digest.is_some() {
        return Ok(ChartDecision::Current);
    }
    let tags = tag_list(ctx, c).await?;
    let version = highest_stable(&chart_versions(&tags)).ok_or_else(|| {
        Skip::new(
            ReasonClass::Error,
            format!("no stable version of {} in the tag list", c.repo),
        )
    })?;
    let tag = tag_of(&version);
    let digest = ctx.oci_chart_digest(c, &tag).await.map_err(reg_error)?;
    Ok(ChartDecision::Pin {
        tag: Some(tag),
        digest,
        note: None,
    })
}

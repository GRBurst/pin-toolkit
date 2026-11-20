//! Image policy in core (spec §6.2): today's `resolve_image` as a decision
//! plus the inline-image finding. Resolvers are reached only through the
//! `Ctx` entry points (D38), so every error text is today's.

use crate::edit::Splice;
use crate::moved::{Move, MoveClass, MoveFamily, Verdict};
use crate::oci::registry::RegError;
use crate::oci::splice::has_escape;
use crate::oci::{ImageRef, splice_update, splice_value};
use crate::plugin::{Finding, Source};
use crate::policy::{Decision, Location, Style, Where};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::{AgePolicy, Ctx};
use crate::ver::age::is_old_enough;
use crate::ver::docker as versioning;

/// What to do with one image reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageDecision {
    /// Already pinned to the current digest.
    Current,
    /// Pin the current tag's digest.
    Pin { digest: String },
    /// A pinned digest moved (M4b-3): re-pin to `digest`, reporting
    /// `reason` with `notice` (a blocked move is an `Err`).
    Repin {
        digest: String,
        reason: String,
        notice: Notice,
    },
    /// Bump to `tag` and pin its digest (`--update`).
    Update { tag: String, digest: String },
    /// Leave unchanged, with a reason and its class.
    Skip(Skip),
}

/// The inner message of a registry error (no `unresolved:` prefix).
fn inner(e: RegError) -> String {
    match e {
        RegError::Unresolved(m) | RegError::Network(m) => m,
    }
}

/// A registry error as an `error`-class skip (I4).
fn reg_error(e: RegError) -> Skip {
    Skip::new(ReasonClass::Error, inner(e))
}

/// Decide `r` (M1 pin, M2 update, M4b-1 release-age guard) under the
/// update settings of `d` (P §8.9; `style = off` → `Skip("pinning off by
/// {rule}")`, no request — like `decide_chart`, Lane A review L3). `Err` is
/// the exact `unresolved` reason: digest errors report the inner message,
/// tag-list errors read `tag list: {e}`, Hub API errors start `hub api:`.
pub async fn decide_image(ctx: &Ctx, r: &ImageRef, d: &Decision) -> Result<ImageDecision, Skip> {
    if d.style == Style::Off {
        return Ok(ImageDecision::Skip(Skip::new(
            ReasonClass::Off,
            format!("pinning off by {}", d.rule),
        )));
    }
    let digest = ctx.oci_digest(r).await.map_err(reg_error)?;
    if r.digest.as_deref() == Some(digest.as_str()) {
        return Ok(ImageDecision::Current);
    }
    // M4b-3 (D80): a pinned digest that differs has moved; pinned refs are
    // never bumped, so the verdict decides (block → unresolved).
    if let Some(old) = r.digest.as_deref() {
        let full = r.canonical();
        let m = Move {
            family: MoveFamily::Image,
            class: MoveClass::of(r.tag.as_deref()),
            full_ref: &full,
            version: r.effective_tag(),
            old,
            new: &digest,
        };
        return match ctx.moved.verdict(&m) {
            Verdict::Block(reason) => Err(Skip::new(ReasonClass::Moved, reason)),
            Verdict::Repin { reason, notice } => Ok(ImageDecision::Repin {
                digest,
                reason,
                notice,
            }),
        };
    }
    if d.update.enabled && r.digest.is_none() {
        // Pinned refs never reach here (re-pin only); only non-empty,
        // versioned tags bump — tagless and non-semver tags fall through to
        // the M1 pin path.
        if let Some(tag) = r.tag.as_deref()
            && !tag.is_empty()
            && versioning::parse(tag).is_some()
        {
            let tags = ctx
                .oci_tags(r)
                .await
                .map_err(|e| Skip::new(ReasonClass::Error, format!("tag list: {e}")))?;
            let allow_major = d.update.allow_major;
            let candidate = versioning::pick_latest_stable(tag, &tags, allow_major);
            // M4b-1 release-age guard (R3-R6): active iff `min_age_days > 0`
            // AND (the ref is docker.io OR `pin.release-age-unknown = block`,
            // §6.8) — otherwise every other host stays pure M2.
            // Double-pick: the unfiltered M2 candidate vs the candidate
            // picked from the tags old enough; a tag missing from the Hub
            // timestamp map is NOT old enough (timestamp-required parity).
            let guard = d.update.min_age_days > 0
                && (r.is_docker_hub() || d.update.unknown_age == AgePolicy::Block);
            let new_tag = if guard && !r.is_docker_hub() {
                // No timestamps outside docker.io (no request): the age of
                // an update candidate is unknown, so `block` skips it; no
                // candidate → the M2 no-update path (pin).
                match candidate {
                    Some(c) if c != tag => {
                        return Ok(ImageDecision::Skip(Skip::new(
                            ReasonClass::Policy,
                            format!(
                                "release age unknown ({}; {} = block)",
                                r.host_str(),
                                crate::keys::name::PIN_RELEASE_AGE_UNKNOWN
                            ),
                        )));
                    }
                    _ => None,
                }
            } else if guard {
                let stamps = ctx.oci_tag_times(r).await.map_err(|e| {
                    // tag_timestamps already prefixes its own errors with
                    // "hub api:"; the bare network message gets the prefix
                    // here (plan constraint 5).
                    let msg = inner(e);
                    let text = if msg.starts_with("hub api:") {
                        msg
                    } else {
                        format!("hub api: {msg}")
                    };
                    Skip::new(ReasonClass::Error, text)
                })?;
                let now = ctx.now_unix;
                let days = u64::from(d.update.min_age_days);
                let tags_age: Vec<String> = tags
                    .iter()
                    .filter(|t| {
                        stamps
                            .get(t.as_str())
                            .is_some_and(|ts| is_old_enough(*ts, now, days))
                    })
                    .cloned()
                    .collect();
                let age_candidate = versioning::pick_latest_stable(tag, &tags_age, allow_major);
                let too_young = || {
                    ImageDecision::Skip(Skip::new(
                        ReasonClass::Policy,
                        format!("release age: no candidate ≥ {days}d"),
                    ))
                };
                match (candidate, age_candidate) {
                    // R5: unfiltered candidates existed but none is old
                    // enough → skip; the ref stays byte-identical, exit 0.
                    (Some(c), None) if c != tag => return Ok(too_young()),
                    (Some(c), Some(s)) if c != tag && s == tag => return Ok(too_young()),
                    // An old-enough candidate exists → update to IT.
                    (Some(_), Some(a)) if a != tag => Some(a),
                    // No unfiltered candidate: the M2 no-update path (pin).
                    _ => None,
                }
            } else {
                candidate
            };
            if let Some(new_tag) = new_tag
                && new_tag != tag
            {
                let mut bumped = r.clone();
                bumped.tag = Some(new_tag.clone());
                let digest = ctx.oci_digest(&bumped).await.map_err(reg_error)?;
                return Ok(ImageDecision::Update {
                    tag: new_tag,
                    digest,
                });
            }
        }
    }
    // Reached only for unpinned refs (the update branch requires no digest).
    Ok(ImageDecision::Pin { digest })
}

/// The finding for an inline image reference `value` of `plugin`'s `kind`
/// whose token (as written, quotes included) is `text[start..end]` on
/// 0-based `line`: unparseable, under a `style = off` decision (`pinning off
/// by {rule}`, D208), or a double-quoted token with a `\` escape (`escaped
/// characters`: the splice edits the bytes, the decision is about the
/// decoded value; T20 review M3) → skipped without touching a resolver;
/// otherwise [`decide_image`] mapped to one quote-preserving replacement
/// (a splice error → `unresolved (internal: …)`).
#[allow(clippy::too_many_arguments)]
pub async fn pin_inline_image(
    ctx: &Ctx,
    plugin: &str,
    src: &Source<'_>,
    line: usize,
    start: usize,
    end: usize,
    value: &str,
    kind: &'static str,
) -> Finding {
    let token = &src.text[start..end];
    let mut f = Finding {
        line,
        kind,
        reference: value.to_string(),
        old: token.to_string(),
        new: None,
        status: Status::Unresolved,
        reason: None,
        reason_class: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    };
    let r = match ImageRef::parse(value) {
        Ok(r) => r,
        Err(_) => {
            return f.skipped(Skip::new(ReasonClass::Policy, "unparseable reference"));
        }
    };
    // D208: the policy first, once the location is known.
    let d = ctx
        .decide_at(
            (&src.display, line),
            plugin,
            kind,
            Where::Literal,
            Some(&Location::image(&r)),
        )
        .await;
    if d.style == Style::Off {
        return f.skipped(Skip::new(
            ReasonClass::Off,
            format!("pinning off by {}", d.rule),
        ));
    }
    if has_escape(token) {
        return f.skipped(Skip::new(ReasonClass::Policy, "escaped characters"));
    }
    let (status, new_token) = match decide_image(ctx, &r, &d).await {
        Ok(ImageDecision::Current) => (Status::Ok, None),
        Ok(ImageDecision::Pin { digest }) => {
            (Status::Pinned, Some(splice_value(token, &r, &digest)))
        }
        Ok(ImageDecision::Repin {
            digest,
            reason,
            notice,
        }) => {
            f.reason = Some(reason);
            f.notice = notice;
            (Status::Pinned, Some(splice_value(token, &r, &digest)))
        }
        Ok(ImageDecision::Update { tag, digest }) => {
            (Status::Updated, Some(splice_update(token, &tag, &digest)))
        }
        Ok(ImageDecision::Skip(s)) => return f.skipped(s),
        Err(s) => return f.unresolved(s),
    };
    f.status = status;
    match new_token {
        Some(Ok(t)) => {
            f.edits = vec![Splice::replace(start, end, t.clone())];
            f.new = Some(t);
        }
        Some(Err(internal)) => {
            f.notice = Notice::Plain;
            return f.unresolved(Skip::new(ReasonClass::Error, internal.to_string()));
        }
        None => {}
    }
    f
}

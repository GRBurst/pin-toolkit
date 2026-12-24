//! Image policy in core (spec §6.2): today's `resolve_image` as a decision
//! plus the inline-image finding. Resolvers are reached only through the
//! `Ctx` entry points (D38), so every error text is today's.

use std::ops::Range;

use crate::edit::Splice;
use crate::moved::{Move, MoveClass, MoveFamily, Verdict};
use crate::oci::chart::tag_ok;
use crate::oci::registry::RegError;
use crate::oci::splice::has_escape;
use crate::oci::{ImageRef, splice_update, splice_value};
use crate::origin::{Plan, TextEdit};
use crate::plugin::{Finding, Source};
use crate::policy::{Decision, Location, Style, Where};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::{AgePolicy, Ctx, UpdatePolicy};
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
            f.reason = Some(reason.into());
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

/// What to do with the image reference `r` written as `composed` (its
/// unquoted value) under `d`: [`decide_image`] mapped to text edits of
/// `composed` (V §5.2; the project pass routes them to the scalars). A pin
/// inserts `@{digest}` at the end; a re-pin replaces the digest after the
/// last `@` and keeps its reason and notice; an update replaces the tag
/// (after the last `:` that follows the last `/`) with `{tag}@{digest}`.
/// The digest is the one `decide_image` returned, never text of the value.
pub async fn plan_image(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan {
    plan_image_recorded(ctx, r, d, composed, None).await
}

/// [`plan_image`] given the tag the use records after its pin (D420; V
/// §5.7, S62). A recorded tag (one tag token) that differs from the
/// composed tag ([`ImageRef::effective_tag`], `latest` when untagged) makes
/// the pinned digest another tag's (`plan_bumped`) only when it is the
/// tag the digest was taken for: `repo:<recorded>` serves the held digest
/// today and the composed tag does not (D427, T26h), and the composed tag,
/// the comment it writes, is one tag token (D78, T26e); else the moved-tag
/// guard decides, and a comment naming another version of the image is
/// corrected with the digest (D620); a composed tag already serving the
/// held digest is `ok`, or `pinned` with the same digest when its comment
/// names such a version (D622). The check proves the record serves the digest
/// today, not that the digest was taken for it (T26g, residual risk: a
/// hand-written alias comment re-pins as a fresh pin of the composed tag).
/// An equal record leaves the guard to decide; `--accept-moved` then
/// writes the comment.
pub async fn plan_image_recorded(
    ctx: &Ctx,
    r: &ImageRef,
    d: &Decision,
    composed: &str,
    recorded: Option<&str>,
) -> Plan {
    let tag = r.effective_tag();
    let recorded = recorded.filter(|w| tag_ok(w));
    // Under `off` nothing is looked up (D208, R5).
    let on = d.style != Style::Off;
    let differs = recorded.filter(|w| on && *w != tag && tag_ok(tag));
    if let (Some(held), Some(w)) = (r.digest.as_deref(), differs)
        && !taken_for(ctx, r, tag, held).await
        && taken_for(ctx, r, w, held).await
    {
        return plan_bumped(ctx, r, d, composed).await;
    }
    // D620: the record names another version than the pin; any other word
    // may be a note.
    let wrong = async || match differs.filter(|w| version_word(w)) {
        Some(w) => digest_at(ctx, r, w).await.map(|_| w),
        None => None,
    };
    let accepted = recorded == Some(tag) && ctx.moved.spec().accept;
    let len = composed.len();
    match decide_image(ctx, r, d).await {
        Ok(ImageDecision::Current) => match (wrong().await, r.digest.as_deref()) {
            (Some(w), Some(held)) => relabelled(composed, w, tag, held),
            _ => Plan::new(Status::Ok),
        },
        Ok(ImageDecision::Pin { digest }) => edited(Status::Pinned, len..len, format!("@{digest}")),
        Ok(ImageDecision::Repin {
            digest,
            reason,
            notice,
        }) => match composed.rfind('@') {
            Some(at) => Plan {
                reason: Some(Skip::new(ReasonClass::Moved, reason)),
                notice,
                comment: (accepted || wrong().await.is_some()).then(|| tag.to_string()),
                ..edited(Status::Pinned, at + 1..len, digest)
            },
            None => internal(NO_SEPARATOR),
        },
        Ok(ImageDecision::Update { tag, digest }) => match tag_start(composed) {
            Some(at) => edited(Status::Updated, at..len, format!("{tag}@{digest}")),
            None => internal(NO_TAG),
        },
        Ok(ImageDecision::Skip(s)) => Plan::skipped(s),
        Err(s) => Plan::unresolved(s),
    }
}

/// D427: `held` is the digest of `r`'s repository at tag `w` today (one
/// more request, on a differing record only); an error is no.
async fn taken_for(ctx: &Ctx, r: &ImageRef, w: &str, held: &str) -> bool {
    digest_at(ctx, r, w).await.as_deref() == Some(held)
}

/// The digest `r`'s repository serves at tag `w` today; an error is none.
async fn digest_at(ctx: &Ctx, r: &ImageRef, w: &str) -> Option<String> {
    let recorded = ImageRef {
        tag: Some(w.to_string()),
        digest: None,
        ..r.clone()
    };
    ctx.oci_digest(&recorded).await.ok()
}

/// D620: `w` reads as a version (`1.0`, `v2`), not as a word.
fn version_word(w: &str) -> bool {
    let w = w.strip_prefix('v').unwrap_or(w);
    w.starts_with(|c: char| c.is_ascii_digit())
}

/// D620, D622: the pin of `composed` is right but its comment names `old`:
/// the digest `held` is written again with the comment `tag`, and the row
/// says so (old and new token are equal).
fn relabelled(composed: &str, old: &str, tag: &str, held: &str) -> Plan {
    let Some(at) = composed.rfind('@') else {
        return internal(NO_SEPARATOR);
    };
    let text = format!("tag comment {old} corrected to {tag}, same digest");
    Plan {
        comment: Some(tag.to_string()),
        reason: Some(Skip::new(ReasonClass::Policy, text)),
        ..edited(Status::Pinned, at + 1..composed.len(), held.to_string())
    }
}

/// S62 (D420): the pin `r` holds the digest of the tag it records, not of
/// its composed tag, so it is decided as unpinned, never bumped (VD13), and
/// re-pinned after the last `@` with the composed tag as its comment: a
/// normal pin, never a moved verdict.
async fn plan_bumped(ctx: &Ctx, r: &ImageRef, d: &Decision, composed: &str) -> Plan {
    let unpinned = ImageRef {
        digest: None,
        ..r.clone()
    };
    let update = UpdatePolicy {
        enabled: false,
        ..d.update.clone()
    };
    let d = Decision {
        update,
        ..d.clone()
    };
    match decide_image(ctx, &unpinned, &d).await {
        Ok(ImageDecision::Pin { digest }) => match composed.rfind('@') {
            Some(at) => Plan {
                comment: Some(r.effective_tag().to_string()),
                ..edited(Status::Pinned, at + 1..composed.len(), digest)
            },
            None => internal(NO_SEPARATOR),
        },
        Ok(ImageDecision::Skip(s)) => Plan::skipped(s),
        Err(s) => Plan::unresolved(s),
        Ok(ImageDecision::Current | ImageDecision::Repin { .. } | ImageDecision::Update { .. }) => {
            internal(NOT_A_PIN)
        }
    }
}

/// A value that disagrees with the reference parsed from it (no `@` to
/// replace, no tag to bump).
const NO_SEPARATOR: &str = "internal: no digest separator in the value";
const NO_TAG: &str = "internal: no tag in the value";
/// An unpinned reference without `--update` decided other than pinned.
const NOT_A_PIN: &str = "internal: the unpinned reference was not pinned";

fn edited(status: Status, range: Range<usize>, with: String) -> Plan {
    Plan {
        edits: vec![TextEdit { range, with }],
        ..Plan::new(status)
    }
}

fn internal(text: &'static str) -> Plan {
    Plan::unresolved(Skip::new(ReasonClass::Error, text))
}

/// Where the tag starts: after the last `:` that follows the last `/`.
fn tag_start(value: &str) -> Option<usize> {
    let name = value.rfind('/').map_or(0, |slash| slash + 1);
    value[name..].rfind(':').map(|colon| name + colon + 1)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};
    use std::path::Path;

    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::moved::{MoveAction, MovedPolicy, MovedSpec};
    use crate::oci::registry::RegistryClient;
    use crate::policy::{BaseSettings, Policy};
    use crate::run::{ResolverEnv, UpdatePolicy};

    const D1: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const D2: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
    const OFF_RULE: &str = "pin.rules[0] in repo";

    async fn head(s: &MockServer, repo_tag: &str, status: u16, digest: Option<&str>) {
        let (repo, tag) = repo_tag.rsplit_once(':').unwrap();
        let mut resp = ResponseTemplate::new(status);
        if let Some(d) = digest {
            resp = resp.insert_header("docker-content-digest", d);
        }
        Mock::given(method("HEAD"))
            .and(path(format!("/v2/{repo}/manifests/{tag}")))
            .respond_with(resp)
            .mount(s)
            .await;
    }

    async fn tags(s: &MockServer, repo: &str, tags: &[&str]) {
        Mock::given(method("GET"))
            .and(path(format!("/v2/{repo}/tags/list")))
            .and(query_param("n", "1000"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": tags })),
            )
            .mount(s)
            .await;
    }

    /// alpine 3.20 / 3.20.1 / latest → D1, 3.24 → D2; ghcr.io `org/app` 1.0
    /// → D1, 1.1 → D2; `mystery:1.0` → 404.
    async fn server() -> MockServer {
        let s = MockServer::start().await;
        for t in ["3.20", "3.20.1", "latest"] {
            head(&s, &format!("library/alpine:{t}"), 200, Some(D1)).await;
        }
        head(&s, "library/alpine:3.24", 200, Some(D2)).await;
        head(&s, "library/mystery:1.0", 404, None).await;
        head(&s, "org/app:1.0", 200, Some(D1)).await;
        head(&s, "org/app:1.1", 200, Some(D2)).await;
        tags(&s, "library/alpine", &["3.16", "3.20", "3.24"]).await;
        tags(&s, "org/app", &["1.0", "1.1"]).await;
        s
    }

    fn ctx(s: &MockServer) -> Ctx {
        let client = RegistryClient::new(
            Default::default(),
            HashMap::from([
                ("docker.io".to_string(), s.uri()),
                ("ghcr.io".to_string(), s.uri()),
            ]),
        );
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_oci(Ok(client))
    }

    fn update_on() -> UpdatePolicy {
        UpdatePolicy {
            enabled: true,
            ..UpdatePolicy::for_tests()
        }
    }

    fn decision(style: Style, update: UpdatePolicy) -> Decision {
        Decision {
            style,
            update,
            rule: OFF_RULE.into(),
        }
    }

    /// The edits applied to `value`, end first (so earlier offsets hold).
    fn apply(value: &str, plan: &Plan) -> String {
        let mut out = value.to_string();
        let mut edits: Vec<&TextEdit> = plan.edits.iter().collect();
        edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
        for e in edits {
            out.replace_range(e.range.clone(), &e.with);
        }
        out
    }

    fn unquoted(token: &str) -> &str {
        token.trim_matches(['"', '\''])
    }

    fn moved() -> String {
        format!("sha256:{}", "0".repeat(64))
    }

    /// `ctx(s)` deciding `d` for every reference (no rules), so the per-file
    /// path takes the decision the plan is given.
    fn ctx_deciding(s: &MockServer, d: &Decision) -> Ctx {
        let base = BaseSettings {
            style: d.style,
            update: d.update.clone(),
        };
        ctx(s).with_policy(Policy::new(base, Vec::new(), Default::default()))
    }

    /// The per-file finding and the plan for `token` (as written, quotes
    /// included) under `d`.
    async fn both(s: &MockServer, token: &str, d: &Decision) -> (Finding, Plan) {
        let value = unquoted(token);
        let text = format!("image: {token}\n");
        let f = pin_inline_image(
            &ctx_deciding(s, d),
            "gitlab-ci",
            &Source::new(Path::new("a.yml"), &text),
            0,
            7,
            7 + token.len(),
            value,
            "image",
        )
        .await;
        let r = ImageRef::parse(value).unwrap();
        (f, plan_image(&ctx_deciding(s, d), &r, d, value).await)
    }

    /// Applying the plan's edits to the unquoted value gives the token the
    /// per-file path writes, with the same status, reason and notice, for
    /// every case of `oci_decide.rs`: pin, tagless, current, quiet and warn
    /// re-pins, update, quoted, registry error.
    #[tokio::test]
    async fn plan_image_matches_inline() {
        let s = server().await;
        let z = moved();
        let cases = [
            ("alpine:3.20".to_string(), false),
            ("alpine".to_string(), false),
            ("\"alpine:3.20\"".to_string(), false),
            (format!("alpine:3.20@{D1}"), false),
            (format!("alpine:3.20@{z}"), false),
            (format!("alpine:3.20.1@{z}"), false),
            (format!("alpine@{z}"), false),
            ("alpine:3.20".to_string(), true),
            ("'alpine:3.20'".to_string(), true),
            ("ghcr.io/org/app:1.0".to_string(), true),
            ("mystery:1.0".to_string(), false),
        ];
        for (token, update) in cases {
            let update = if update {
                update_on()
            } else {
                UpdatePolicy::for_tests()
            };
            let d = decision(Style::Digest, update);
            let (f, plan) = both(&s, &token, &d).await;
            let what = format!("{token} (update {})", d.update.enabled);
            let want = f.new.as_deref().map_or(unquoted(&token), unquoted);
            assert_eq!(apply(unquoted(&token), &plan), want, "{what}");
            assert_eq!(plan.status, f.status, "{what}");
            assert_eq!(
                plan.reason.as_ref().map(|r| &*r.text),
                f.reason.as_deref(),
                "{what}"
            );
            assert_eq!(plan.notice, f.notice, "{what}");
            assert_eq!(plan.comment, None, "{what}");
            if matches!(f.status, Status::Skipped | Status::Unresolved) {
                assert_eq!(plan.reason.map(|r| r.class), f.reason_class, "{what}");
            }
        }
    }

    #[tokio::test]
    async fn plan_image_pins_at_the_end() {
        let s = server().await;
        let r = ImageRef::parse("alpine:3.20").unwrap();
        let d = decision(Style::Digest, UpdatePolicy::for_tests());
        let plan = plan_image(&ctx(&s), &r, &d, "alpine:3.20").await;
        assert_eq!(plan.status, Status::Pinned);
        assert_eq!(
            plan.edits,
            [TextEdit {
                range: 11..11,
                with: format!("@{D1}")
            }]
        );
    }

    #[tokio::test]
    async fn plan_image_update_edits_tag_range() {
        let s = server().await;
        let d = decision(Style::Digest, update_on());
        for (value, range, with) in [
            ("alpine:3.20", 7..11, format!("3.24@{D2}")),
            ("ghcr.io/org/app:1.0", 16..19, format!("1.1@{D2}")),
        ] {
            let r = ImageRef::parse(value).unwrap();
            let plan = plan_image(&ctx(&s), &r, &d, value).await;
            assert_eq!(plan.status, Status::Updated, "{value}");
            assert_eq!(plan.edits, [TextEdit { range, with }], "{value}");
        }
    }

    #[tokio::test]
    async fn plan_image_repin_replaces_the_digest() {
        let s = server().await;
        let value = format!("alpine:3.20@{}", moved());
        let r = ImageRef::parse(&value).unwrap();
        let d = decision(Style::Digest, UpdatePolicy::for_tests());
        let plan = plan_image(&ctx(&s), &r, &d, &value).await;
        assert_eq!(plan.status, Status::Pinned);
        assert_eq!(
            plan.edits,
            [TextEdit {
                range: 12..value.len(),
                with: D1.to_string()
            }]
        );
        assert_eq!(plan.notice, Notice::Quiet);
        let reason = plan.reason.expect("the move's reason is kept");
        assert_eq!(reason.class, ReasonClass::Moved);
        assert!(
            reason.text.starts_with("tag moved: 3.20 was "),
            "{reason:?}"
        );
    }

    /// Under `style = off` the plan is `skipped` and no resolver is built.
    #[tokio::test]
    async fn plan_image_off_is_skipped() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        let r = ImageRef::parse("alpine:3.20").unwrap();
        let d = decision(Style::Off, UpdatePolicy::for_tests());
        let plan = plan_image(&ctx, &r, &d, "alpine:3.20").await;
        assert_eq!(plan.status, Status::Skipped);
        assert_eq!(
            plan.reason,
            Some(Skip::new(
                ReasonClass::Off,
                format!("pinning off by {OFF_RULE}")
            ))
        );
        assert!(plan.edits.is_empty());
        assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    }

    /// A value that disagrees with the reference parsed from it (no `@`
    /// to replace) is an internal error, never a wrong edit.
    #[tokio::test]
    async fn plan_image_value_without_separator_is_internal() {
        let s = server().await;
        let r = ImageRef::parse(&format!("alpine:3.20@{}", moved())).unwrap();
        let d = decision(Style::Digest, UpdatePolicy::for_tests());
        let plan = plan_image(&ctx(&s), &r, &d, "alpine:3.20").await;
        assert_eq!(plan.status, Status::Unresolved);
        assert!(plan.edits.is_empty());
        let reason = plan.reason.expect("a reason");
        assert_eq!(reason.class, ReasonClass::Error);
        assert!(reason.text.starts_with("internal: "), "{reason:?}");
    }

    // ---- the recorded tag (D420; V §5.7, S62, row 87) ----

    /// [`server`] plus ghcr.io `org/app` 2.4.1 and `latest` → D1, 2.5.0 → D2.
    async fn server_recorded() -> MockServer {
        let s = server().await;
        head(&s, "org/app:2.4.1", 200, Some(D1)).await;
        head(&s, "org/app:latest", 200, Some(D1)).await;
        head(&s, "org/app:2.5.0", 200, Some(D2)).await;
        s
    }

    /// The moved-tag guard at `block` for every class; `accept` =
    /// `--accept-moved`.
    fn blocking(accept: bool) -> MovedPolicy {
        MovedPolicy::compile(MovedSpec {
            image_exact: MoveAction::Block,
            floating: MoveAction::Block,
            accept,
            ..MovedSpec::for_tests()
        })
        .expect("no rules")
    }

    /// The plan of `value` (no `--update`) given the tag its use records.
    async fn recorded_plan(ctx: &Ctx, value: &str, recorded: Option<&str>) -> Plan {
        let r = ImageRef::parse(value).unwrap();
        let d = decision(Style::Digest, UpdatePolicy::for_tests());
        plan_image_recorded(ctx, &r, &d, value, recorded).await
    }

    /// `2.5.0` pinned to the digest of `2.4.1` (D1), the old tag recorded.
    fn bumped() -> String {
        format!("ghcr.io/org/app:2.5.0@{D1}")
    }

    /// S62: the composed tag `2.5.0` differs from the recorded `2.4.1`, so
    /// the old digest belongs to another tag: a fresh pin of `2.5.0` after
    /// the `@` and its comment, no moved reason, no warning.
    #[tokio::test]
    async fn recorded_tag_differs_repins_with_comment() {
        let s = server_recorded().await;
        let value = bumped();
        let plan = recorded_plan(&ctx(&s), &value, Some("2.4.1")).await;
        assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
        let range = value.len() - D1.len()..value.len();
        let with = D2.to_string();
        assert_eq!(plan.edits, [TextEdit { range, with }]);
        assert_eq!(plan.comment.as_deref(), Some("2.5.0"));
        assert_eq!((plan.reason, plan.notice), (None, Notice::Plain));
    }

    /// S62 under `image-exact = "block"`: a bump never meets the guard,
    /// which blocks the same pin without its record.
    #[tokio::test]
    async fn recorded_tag_differs_repins_under_block() {
        let s = server_recorded().await;
        let ctx = ctx(&s).with_moved(blocking(false));
        let value = bumped();
        let unrecorded = recorded_plan(&ctx, &value, None).await;
        assert_eq!(unrecorded.status, Status::Unresolved);
        let plan = recorded_plan(&ctx, &value, Some("2.4.1")).await;
        assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
        assert_eq!(plan.comment.as_deref(), Some("2.5.0"));
        assert_eq!(plan.reason, None);
    }

    /// Row 87: the recorded tag equals the composed one and the digest
    /// moved → the guard's verdict (default `warn`, and `block`), exactly
    /// as without the record.
    #[tokio::test]
    async fn recorded_tag_equal_keeps_moved_verdict() {
        let s = server_recorded().await;
        let value = bumped();
        for ctx in [ctx(&s), ctx(&s).with_moved(blocking(false))] {
            let plan = recorded_plan(&ctx, &value, Some("2.5.0")).await;
            assert_eq!(plan, recorded_plan(&ctx, &value, None).await);
            assert_eq!(plan.reason.map(|r| r.class), Some(ReasonClass::Moved));
        }
    }

    /// Plan review M2: an untagged reference composes the tag `latest`, so
    /// a recorded `latest` is the same tag: the guard decides (no re-pin on
    /// every run). Held `D2` (`latest` moved on) is the moved verdict; held
    /// `D1` (`latest` serves it, which D427 verifies) must not be taken for
    /// a bump either: were `latest` compared with the raw (absent) tag, the
    /// record would differ and re-pin.
    #[tokio::test]
    async fn recorded_tag_latest_equals_untagged() {
        let s = server_recorded().await;
        for held in [D2, D1] {
            let value = format!("ghcr.io/org/app@{held}");
            let plan = recorded_plan(&ctx(&s), &value, Some("latest")).await;
            assert_eq!(plan, recorded_plan(&ctx(&s), &value, None).await, "{held}");
            assert_eq!(plan.comment, None, "{held}");
        }
    }

    /// A record that is not one tag token (tag grammar) is no record.
    #[tokio::test]
    async fn recorded_tag_not_one_word_keeps_verdict() {
        let s = server_recorded().await;
        let value = bumped();
        let want = recorded_plan(&ctx(&s), &value, None).await;
        let long = "1".repeat(129);
        for w in ["", "2.4.1 x", "a#b", ".2.4.1", long.as_str()] {
            let plan = recorded_plan(&ctx(&s), &value, Some(w)).await;
            assert_eq!(plan, want, "{w:?}");
        }
    }

    /// S62 variant: `--accept-moved` with the tag recorded writes the
    /// comment of the accepted re-pin; without a record nothing changes
    /// (`plan_image`).
    #[tokio::test]
    async fn accepted_move_writes_comment() {
        let s = server_recorded().await;
        let ctx = ctx(&s).with_moved(blocking(true));
        let value = bumped();
        let plan = recorded_plan(&ctx, &value, Some("2.5.0")).await;
        assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
        assert_eq!(plan.comment.as_deref(), Some("2.5.0"));
        assert_eq!(plan.notice, Notice::Warn);
        assert_eq!(plan.reason.map(|r| r.class), Some(ReasonClass::Moved));
        assert_eq!(recorded_plan(&ctx, &value, None).await.comment, None);
    }

    /// T26e (checkpoint 3 L4; D78): a composed tag outside the tag grammar
    /// (`ImageRef` checks only its charset) is never written as the re-pin
    /// comment: the verified record does not bump it, the guard decides as
    /// without the record.
    #[tokio::test]
    async fn bump_comment_is_a_valid_tag() {
        let s = server_recorded().await;
        let long = "5".repeat(129);
        for tag in ["-5.0", ".5.0", long.as_str()] {
            head(&s, &format!("org/app:{tag}"), 200, Some(D2)).await;
            let value = format!("ghcr.io/org/app:{tag}@{D1}");
            let ctx = ctx(&s).with_moved(blocking(false));
            let plan = recorded_plan(&ctx, &value, Some("2.4.1")).await;
            assert_eq!(plan, recorded_plan(&ctx, &value, None).await, "{tag}");
            assert_eq!(plan.comment, None, "{tag}");
        }
    }

    /// T26h (spot check L-a; S3): the composed tag already serves the held
    /// digest, so a record naming an alias of it (`latest` serves it too)
    /// is no bump: `ok`, nothing written, the user's comment stays.
    #[tokio::test]
    async fn composed_tag_serving_the_held_digest_is_ok() {
        let s = server_recorded().await;
        let value = format!("ghcr.io/org/app:2.4.1@{D1}");
        for ctx in [ctx(&s), ctx(&s).with_moved(blocking(false))] {
            let plan = recorded_plan(&ctx, &value, Some("latest")).await;
            assert_eq!(plan, Plan::new(Status::Ok));
        }
    }

    // ---- a stale version comment (D620, D622; S71) ----

    /// The relabel of `value` (composed tag `2.4.1`, which serves the held
    /// `D1`) from the record `old`: the held digest again, the comment the
    /// composed tag, the row naming both.
    fn assert_relabelled(plan: &Plan, value: &str, old: &str) {
        assert_eq!(plan.status, Status::Pinned, "{old}: {:?}", plan.reason);
        let range = value.len() - D1.len()..value.len();
        let with = D1.to_string();
        assert_eq!(plan.edits, [TextEdit { range, with }], "{old}");
        assert_eq!(plan.comment.as_deref(), Some("2.4.1"), "{old}");
        let text = format!("tag comment {old} corrected to 2.4.1, same digest");
        assert_eq!(plan.reason, Some(Skip::new(ReasonClass::Policy, text)));
        assert_eq!(plan.notice, Notice::Plain, "{old}");
    }

    /// S71 (D620): the held digest is the composed tag's, the comment names
    /// another version of the image (`2.4.2`, another digest): corrected
    /// under `warn` and `block`.
    #[tokio::test]
    async fn current_pin_with_other_version_comment_is_relabelled() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4.2", 200, Some(D2)).await;
        let value = format!("ghcr.io/org/app:2.4.1@{D1}");
        for ctx in [ctx(&s), ctx(&s).with_moved(blocking(false))] {
            let plan = recorded_plan(&ctx, &value, Some("2.4.2")).await;
            assert_relabelled(&plan, &value, "2.4.2");
        }
    }

    /// S71 (D620): the comment names another version that serves the held
    /// digest too (a retag `2.4` → `2.4.1`): corrected, so a later bump of
    /// `2.4` cannot raise a false alarm.
    #[tokio::test]
    async fn current_pin_with_retag_comment_is_relabelled() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4", 200, Some(D1)).await;
        let value = format!("ghcr.io/org/app:2.4.1@{D1}");
        let plan = recorded_plan(&ctx(&s), &value, Some("2.4")).await;
        assert_relabelled(&plan, &value, "2.4");
    }

    /// D620 (H5): the digest moved and the comment names another version
    /// (neither `2.4.2` nor `2.5.0` serves the held one): the re-pin
    /// writes the right comment at once, with the move's reason and notice
    /// as without a record, so the next run has nothing to correct.
    #[tokio::test]
    async fn moved_repin_corrects_the_comment() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4.2", 200, Some(D2)).await;
        let value = format!("ghcr.io/org/app:2.5.0@{}", moved());
        let with = |action, accept| {
            MovedPolicy::compile(MovedSpec {
                image_exact: action,
                accept,
                ..MovedSpec::for_tests()
            })
            .expect("no rules")
        };
        for (action, accept) in [
            (MoveAction::Warn, false),
            (MoveAction::Quiet, false),
            (MoveAction::Block, true),
        ] {
            let ctx = ctx(&s).with_moved(with(action, accept));
            let plan = recorded_plan(&ctx, &value, Some("2.4.2")).await;
            assert_eq!(plan.comment.as_deref(), Some("2.5.0"), "{action:?}");
            let bare = recorded_plan(&ctx, &value, None).await;
            assert_eq!(plan.status, Status::Pinned, "{action:?}");
            assert_eq!(
                plan,
                Plan {
                    comment: plan.comment.clone(),
                    ..bare
                }
            );
            let next = apply(&value, &plan);
            let again = recorded_plan(&ctx, &next, plan.comment.as_deref()).await;
            assert_eq!(again, Plan::new(Status::Ok), "{action:?}");
        }
    }

    /// D620: a word that is no version may be a note, also when it is a
    /// tag of the image (`latest` serves the held digest, `stable`
    /// another): `ok`, and no request asks for the word.
    #[tokio::test]
    async fn current_pin_with_word_comment_is_ok() {
        let s = server_recorded().await;
        head(&s, "org/app:stable", 200, Some(D2)).await;
        let value = format!("ghcr.io/org/app:2.4.1@{D1}");
        for w in ["latest", "stable", "approved", "v", "vlatest"] {
            let plan = recorded_plan(&ctx(&s), &value, Some(w)).await;
            assert_eq!(plan, Plan::new(Status::Ok), "{w}");
        }
        let asked = s.received_requests().await.expect("recording is on");
        let paths: BTreeSet<&str> = asked.iter().map(|r| r.url.path()).collect();
        assert_eq!(paths, BTreeSet::from(["/v2/org/app/manifests/2.4.1"]));
    }

    /// D620: a version the repository does not serve is not known to be a
    /// wrong record: `ok`.
    #[tokio::test]
    async fn current_pin_with_unknown_version_is_ok() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4.9", 404, None).await;
        let value = format!("ghcr.io/org/app:2.4.1@{D1}");
        let plan = recorded_plan(&ctx(&s), &value, Some("2.4.9")).await;
        assert_eq!(plan, Plan::new(Status::Ok));
    }

    /// D620 (R5): `style = off` decides first: no request, no relabel, for
    /// a stale version comment on a right and on a moved pin.
    #[tokio::test]
    async fn off_decision_never_relabels() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4.2", 200, Some(D2)).await;
        let d = decision(Style::Off, UpdatePolicy::for_tests());
        for tag in ["2.4.1", "2.5.0"] {
            let value = format!("ghcr.io/org/app:{tag}@{D1}");
            let r = ImageRef::parse(&value).unwrap();
            let plan = plan_image_recorded(&ctx(&s), &r, &d, &value, Some("2.4.2")).await;
            let off = Skip::new(ReasonClass::Off, format!("pinning off by {OFF_RULE}"));
            assert_eq!(plan, Plan::skipped(off), "{tag}");
        }
        let asked = s.received_requests().await.expect("recording is on");
        assert_eq!(asked.len(), 0, "{asked:?}");
    }

    /// D427 (checkpoint 3 H1): a differing record whose tag does not serve
    /// the held digest today (`approved`: 404; `2.4.2`: another digest) is
    /// no bump: the guard's verdict as without the record, under `warn`
    /// and `block`. D620: a re-pin corrects the version `2.4.2`; the word
    /// is user text, kept also by an accepted move.
    #[tokio::test]
    async fn recorded_tag_unverified_keeps_moved_verdict() {
        let s = server_recorded().await;
        head(&s, "org/app:2.4.2", 200, Some(D2)).await;
        let value = bumped();
        for (w, corrected) in [("approved", None), ("2.4.2", Some("2.5.0"))] {
            for ctx in [ctx(&s), ctx(&s).with_moved(blocking(false))] {
                let plan = recorded_plan(&ctx, &value, Some(w)).await;
                let bare = recorded_plan(&ctx, &value, None).await;
                let comment = corrected.filter(|_| bare.status == Status::Pinned);
                assert_eq!(plan.comment.as_deref(), comment, "{w}");
                assert_eq!(
                    plan,
                    Plan {
                        comment: plan.comment.clone(),
                        ..bare
                    }
                );
                assert_eq!(plan.reason.map(|r| r.class), Some(ReasonClass::Moved));
            }
            let ctx = ctx(&s).with_moved(blocking(true));
            let plan = recorded_plan(&ctx, &value, Some(w)).await;
            assert_eq!(plan.status, Status::Pinned, "{w}: {:?}", plan.reason);
            assert_eq!(plan.comment.as_deref(), corrected, "{w}");
        }
    }
}

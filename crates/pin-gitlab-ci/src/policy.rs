//! gitlab-ci policy for components and includes (spec §6.2): skip rules and
//! host gate first (no client is built before it is needed), then
//! resolution through `Ctx::gitlab_resolve` only (D38).

use std::ops::Range;

use pin_core::edit::{Splice, comment_insert, requote, version_comment};
use pin_core::git::is_commit_sha;
use pin_core::moved::{Move, MoveClass, MoveFamily, MovedPolicy, Verdict};
use pin_core::origin::{Plan, TextEdit};
use pin_core::plugin::{Finding, Source};
use pin_core::policy::{Decision, Location, Style, Where};
use pin_core::report::{Notice, ReasonClass, Skip, Status};
use pin_core::run::{Ctx, Undated, UpdatePolicy};
use pin_core::ver::age::{Pick, fill_dates, merge_release_dates, pick_dated, wants_release_dates};
use pin_core::ver::docker;

use crate::discover::{ComponentParts, PinTarget};
use crate::{COMPONENT, ID, INCLUDE};

/// A component version GitLab resolves via the CI/CD Catalog at pipeline
/// time (M3 constraint 8): starts with `~`, contains an `.x` wildcard, or
/// is a PARTIAL numeric version — all components digits but fewer than 3
/// dot-separated components (`1`, `1.0`). Full versions — including full
/// numeric semvers like `1.0.0` — are concrete tag names and resolve via
/// the tag endpoint, not the catalog.
pub(crate) fn is_catalog_managed(version: &str) -> bool {
    if version.starts_with('~') || version.contains(".x") {
        return true;
    }
    let parts: Vec<&str> = version.split('.').collect();
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && parts.len() < 3
}

/// A component whose host segment is a CI variable (`$CI_SERVER_FQDN/…`,
/// `${CI_SERVER_HOST}/…`): reported, never resolved or mapped (G1, D73;
/// variable resolution V1 owns the alias).
/// A value without `/` (`$X`) has no host segment (review L2).
fn templated_host(value: &str) -> bool {
    value.split_once('/').is_some_and(|(h, _)| h.contains('$'))
}

/// The finding skeleton for `t`: `reference` is the discovered value, `old`
/// the token as written.
pub(crate) fn base(src: &Source<'_>, t: &PinTarget, kind: &'static str) -> Finding {
    Finding {
        line: t.line(),
        kind,
        reference: t.value().to_string(),
        old: src.text[t.start()..t.end()].to_string(),
        new: None,
        // Placeholder: every policy path sets the real status.
        status: Status::Unresolved,
        reason: None,
        reason_class: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
}

/// The outcomes a `with` or `written` row can take (D238): a skip or an
/// unresolved row is built by `Finding::skipped`/`unresolved` with its
/// class, so the type checker keeps `Skipped`/`Unresolved` out of here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Done {
    Ok,
    Pinned,
    Updated,
}

impl From<Done> for Status {
    fn from(d: Done) -> Status {
        match d {
            Done::Ok => Status::Ok,
            Done::Pinned => Status::Pinned,
            Done::Updated => Status::Updated,
        }
    }
}

pub(crate) fn with(mut f: Finding, status: Done, reason: Option<String>) -> Finding {
    f.status = status.into();
    f.reason = reason.map(Into::into);
    f
}

/// The version a target stands for (M4b-2): the token, or — for a token
/// that is already a commit SHA — its line's version comment (spec D75).
struct Current<'a> {
    /// The tag or branch to resolve.
    version: &'a str,
    /// The SHA token when the target is already pinned.
    pinned: Option<&'a str>,
    /// The byte range of the version comment item (pinned only).
    comment: Option<Range<usize>>,
}

/// [`Current`] of `t` with token `token` (the version part). `None` =
/// nothing to decide: `ok`, no request (a SHA without a usable version
/// comment: none, prose, a list, a shared line, no safe comment place, or a
/// comment that is itself a SHA, templated or catalog-managed).
fn current<'a>(src: &'a Source<'_>, t: &PinTarget, token: &'a str) -> Option<Current<'a>> {
    if !is_commit_sha(token) {
        return Some(Current {
            version: token,
            pinned: None,
            comment: None,
        });
    }
    if !t.comment_ok() || t.shared_line() {
        return None;
    }
    let r = version_comment(src.text, &src.lines, t.line(), t.end())?;
    let v = &src.text[r.clone()];
    usable_comment(v).then_some(Current {
        version: v,
        pinned: Some(token),
        comment: Some(r),
    })
}

/// A version comment after a commit names a version to decide: not itself
/// a commit, templated or catalog-managed.
fn usable_comment(v: &str) -> bool {
    !is_commit_sha(v) && !v.contains('$') && !is_catalog_managed(v)
}

/// [`Current`] of a plan's `token` (M1): a commit is read with the tag its
/// use records (`recorded`, D355) as [`current`] reads the version comment.
fn use_current<'a>(token: &'a str, recorded: Option<&'a str>) -> Option<Current<'a>> {
    if !is_commit_sha(token) {
        return Some(Current {
            version: token,
            pinned: None,
            comment: None,
        });
    }
    let version = recorded.filter(|v| usable_comment(v))?;
    Some(Current {
        version,
        pinned: Some(token),
        comment: None,
    })
}

/// What a component/include target becomes.
enum RefDecision {
    /// Already pinned to the resolved SHA.
    Current,
    /// (Re-)pin to `sha`; `note` = a moved-tag reason and its notice.
    Pin {
        sha: String,
        note: Option<(String, Notice)>,
    },
    /// `--update`: bump to tag `version` at `sha` (from the tag list);
    /// `note` = the moved-tag notice when the current tag had moved (D82).
    Update {
        version: String,
        sha: String,
        note: Option<(String, Notice)>,
    },
    /// `--update` blocked (release age): `skipped (<reason>)`.
    Skip(Skip),
}

/// A lookup failure `e` with `prefix` in front of its text (the class is
/// the lookup's, D218).
fn prefixed(s: Skip, prefix: &str) -> Skip {
    Skip::new(s.class, format!("{prefix}{}", s.text))
}

/// Q3 (D85): a comment-derived version that does not exist names the
/// comment; every other error is passed through unchanged.
fn comment_hint(e: String, cur: &Current<'_>) -> String {
    if cur.pinned.is_some() && e.ends_with(pin_core::git::REF_NOT_FOUND) {
        format!(
            "{e} — the comment \"# {}\" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line",
            cur.version
        )
    } else {
        e
    }
}

/// Resolve `cur.version` on GitLab `host` (`None` = primary); under
/// `pin.update` a version-like `cur.version` is bumped over the tag list
/// with the image rules and the release-age guard (spec D76, D77). A pinned
/// SHA whose version now resolves elsewhere has moved (M4b-3, D80): `moved`
/// decides on `{full}@{version}` (block → `Err`, else a re-pin with a
/// note); a bump away from a moved tag is [`MovedPolicy::bumped`]: blocked
/// (`Err`, the verdict's text) when the move's action is block (final
/// review M1), else it carries the move; a bump blocked by the release age
/// falls back to the move's verdict (D82). Tag dates (D83, D84): with the guard on and
/// `pin.release-age-releases`, the project's release list (memoised) dates each
/// tag with a release as the later of the two dates (T13 review M1); with
/// `pin.release-age-undated = commit-date` a still-undated tag takes its commit
/// date; a failing release list is `Err("releases: …")`. The release list
/// is asked only when a newer candidate exists (final review L2). The policies are parameters (not `ctx.update`/`ctx.moved`) so a
/// per-target policy can be passed later.
async fn decide_ref(
    ctx: &Ctx,
    update: &UpdatePolicy,
    moved: &MovedPolicy,
    host: Option<&str>,
    project: &str,
    full: &str,
    cur: &Current<'_>,
) -> Result<RefDecision, Skip> {
    let sha = ctx
        .gitlab_resolve(host, project, cur.version)
        .await
        .map_err(|e| {
            let s = ctx.lookup_failure(host, e);
            Skip::new(s.class, comment_hint(s.text.into_owned(), cur))
        })?;
    let full_ref = format!("{full}@{}", cur.version);
    let mv = cur.pinned.filter(|p| *p != sha).map(|old| Move {
        family: MoveFamily::Git,
        class: MoveClass::of(Some(cur.version)),
        full_ref: &full_ref,
        version: cur.version,
        old,
        new: &sha,
    });
    if update.enabled && docker::parse(cur.version).is_some() {
        let tags = ctx
            .gitlab_tags(host, project)
            .await
            .map_err(|e| prefixed(ctx.lookup_failure(host, e), "tag list: "))?;
        let mut dated: Vec<(String, Option<i64>)> = tags
            .iter()
            .map(|t| (t.name.clone(), t.created_unix))
            .collect();
        // Dates only matter with a newer candidate (`pick_dated` keeps the
        // current otherwise): without one the release list is not asked,
        // so its failure cannot fail the row (final review L2).
        let names: Vec<String> = tags.iter().map(|t| t.name.clone()).collect();
        let newer = docker::pick_latest_stable(cur.version, &names, update.allow_major)
            .is_some_and(|c| c != cur.version);
        // D83 (T13 review M1): a release dates its tag as the later of the
        // two; D84: a still-undated tag by its commit date (opt-in).
        if newer && wants_release_dates(update) {
            let rel = ctx
                .gitlab_releases(host, project)
                .await
                .map_err(|e| prefixed(ctx.lookup_failure(host, e), "releases: "))?;
            merge_release_dates(&mut dated, |n| rel.get(n).copied());
        }
        if update.min_age_days > 0 && update.undated == Undated::CommitDate {
            // `dated` is `tags` in order: positional (final review L3).
            fill_dates(&mut dated, tags.iter().map(|t| t.committed_unix));
        }
        let label = host.unwrap_or(ctx.gitlab_primary());
        match pick_dated(cur.version, &dated, update, ctx.now_unix, label) {
            Pick::To(version) => {
                // `version` comes from `tags`, so the lookup succeeds; were
                // the invariant ever broken, an error, never an empty SHA
                // (review H1/N1).
                let sha = tags
                    .iter()
                    .find(|t| t.name == version)
                    .map(|t| t.commit.clone())
                    .ok_or_else(|| {
                        Skip::new(
                            ReasonClass::Error,
                            format!("tag list: no commit for {version}"),
                        )
                    })?;
                let note = mv
                    .as_ref()
                    .map(|m| moved.bumped(m, &version))
                    .transpose()
                    .map_err(|e| Skip::new(ReasonClass::Moved, e))?;
                return Ok(RefDecision::Update { version, sha, note });
            }
            // A moved current blocked by the release age: the move decides.
            Pick::Blocked(r) if mv.is_none() => {
                return Ok(RefDecision::Skip(Skip::new(ReasonClass::Policy, r)));
            }
            Pick::Blocked(_) | Pick::Keep => {}
        }
    }
    Ok(match mv {
        None if cur.pinned == Some(sha.as_str()) => RefDecision::Current,
        None => RefDecision::Pin { sha, note: None },
        Some(m) => match moved.verdict(&m) {
            Verdict::Block(reason) => return Err(Skip::new(ReasonClass::Moved, reason)),
            Verdict::Repin { reason, notice } => RefDecision::Pin {
                sha: m.new.to_string(),
                note: Some((reason, notice)),
            },
        },
    })
}

/// `f` written: the token → `new_value` (re-quoted like the token); the
/// comment: `  # {version}` appended at the line end for an unpinned token
/// (also after an existing comment: M3 constraint 4; M4b-2, G1 review M2),
/// the comment item replaced for an updated pinned one, nothing for a
/// re-pin. A needed comment edit without a safe place (the line break is
/// inside another scalar, review M2) makes the finding `skipped`: nothing
/// is written. `note` (a moved-tag reason, M4b-3) sets reason and notice.
#[allow(clippy::too_many_arguments)]
fn written(
    mut f: Finding,
    src: &Source<'_>,
    t: &PinTarget,
    cur: &Current<'_>,
    new_value: &str,
    status: Done,
    version: &str,
    note: Option<(String, Notice)>,
) -> Finding {
    let comment = match &cur.comment {
        Some(r) if status == Done::Updated => Some(Splice::replace(r.start, r.end, version)),
        Some(_) => None,
        None => comment_insert(&src.lines, t.line(), t.end(), version),
    };
    if comment.is_some() && !t.comment_ok() {
        return f.skipped(Skip::new(ReasonClass::Policy, "no safe place for comment"));
    }
    let new_token = requote(&src.text[t.start()..t.end()], new_value);
    f.status = status.into();
    f.edits = std::iter::once(Splice::replace(t.start(), t.end(), new_token.clone()))
        .chain(comment)
        .collect();
    f.new = Some(new_token);
    if let Some((reason, notice)) = note {
        f.reason = Some(reason.into());
        f.notice = notice;
    }
    f
}

/// A target that cannot be spliced (block or multi-line scalar): reported
/// `skipped (<reason>)`, no edit and no resolver. `kind`/`reason` are the
/// fields of the `Unsupported` target `t` (review N5).
pub(crate) fn unsupported(
    src: &Source<'_>,
    t: &PinTarget,
    kind: &'static str,
    reason: &'static str,
) -> Finding {
    base(src, t, kind).skipped(Skip::new(ReasonClass::Policy, reason))
}

/// The policy's decision for a `kind` reference to `project` on `host`
/// (`None`: the primary GitLab host; a GitLab-project location, D205).
async fn decide(
    ctx: &Ctx,
    at: (&str, usize),
    kind: &str,
    host: Option<&str>,
    project: &str,
) -> Decision {
    let loc = Location::project(host.unwrap_or(ctx.gitlab_primary()), project);
    ctx.decide_at(at, ID, kind, Where::Literal, Some(&loc))
        .await
}

/// The reason of a row under a `style = off` decision (D208).
fn off_reason(d: &Decision) -> String {
    format!("pinning off by {}", d.rule)
}

/// A component target → `@<sha>` (M3 Task 4 rules): unparseable, off by
/// the policy (D208), host not enabled ([`Ctx::gitlab_enabled`], review
/// L9), already a SHA, or catalog-managed → no resolve. `parts` is the field of the `Component`
/// target `t` (review N5).
pub(crate) async fn resolve_component(
    ctx: &Ctx,
    src: &Source<'_>,
    t: &PinTarget,
    parts: Option<&ComponentParts>,
) -> Finding {
    let f = base(src, t, COMPONENT);
    let Some(parts) = parts else {
        let reason = if templated_host(t.value()) {
            "templated host"
        } else {
            "unparseable reference"
        };
        return f.skipped(Skip::new(ReasonClass::Policy, reason));
    };
    // D208: the policy first, once host and project are known.
    let d = decide(
        ctx,
        (&src.display, t.line()),
        COMPONENT,
        Some(&parts.host),
        &parts.project,
    )
    .await;
    if let Some(skip) = component_gate(ctx, parts, &d) {
        return f.skipped(skip);
    }
    let Some(cur) = current(src, t, &parts.version) else {
        return with(f, Done::Ok, None);
    };
    if cur.pinned.is_none() && is_catalog_managed(cur.version) {
        return f.skipped(Skip::new(ReasonClass::Policy, "catalog-managed version"));
    }
    let full = full_name(parts);
    let at = |sha: &str| format!("{full}@{sha}");
    let d = decide_ref(
        ctx,
        &d.update,
        &ctx.moved,
        Some(&parts.host),
        &parts.project,
        &full,
        &cur,
    );
    match d.await {
        Err(e) => f.unresolved(e),
        Ok(RefDecision::Current) => with(f, Done::Ok, None),
        Ok(RefDecision::Skip(s)) => f.skipped(s),
        Ok(RefDecision::Pin { sha, note }) => {
            written(f, src, t, &cur, &at(&sha), Done::Pinned, cur.version, note)
        }
        Ok(RefDecision::Update { version, sha, note }) => {
            written(f, src, t, &cur, &at(&sha), Done::Updated, &version, note)
        }
    }
}

/// `host/project/name`, the component without its version.
fn full_name(parts: &ComponentParts) -> String {
    format!("{}/{}/{}", parts.host, parts.project, parts.name)
}

/// The skip a component gets before any request: off by the decision
/// (D208); a host `gitlab-hosts` does not enable (D219: the allow-list is a
/// trust gate); a `$` after the host (`…@$CI_COMMIT_SHA`, `$[[ inputs.v ]]`:
/// no request, like `include: ref: $X`, G1 review M1).
fn component_gate(ctx: &Ctx, parts: &ComponentParts, d: &Decision) -> Option<Skip> {
    if d.style == Style::Off {
        return Some(Skip::new(ReasonClass::Off, off_reason(d)));
    }
    if !ctx.gitlab_enabled(&parts.host) {
        let reason = format!("host not enabled: {}", parts.host);
        return Some(Skip::new(ReasonClass::Trust, reason));
    }
    let templated = [&parts.project, &parts.name, &parts.version]
        .iter()
        .any(|p| p.contains('$'));
    templated.then(|| Skip::new(ReasonClass::Policy, "templated reference"))
}

/// The plan that writes `sha` over `range` of the composed value and records
/// `comment` after the scalar; `note` = a moved tag's reason and notice.
fn pin_plan(
    status: Status,
    range: Range<usize>,
    sha: String,
    comment: Option<&str>,
    note: Option<(String, Notice)>,
) -> Plan {
    let (reason, notice) = match note {
        Some((text, notice)) => (Some(Skip::new(ReasonClass::Moved, text)), notice),
        None => (None, Notice::Plain),
    };
    Plan {
        status,
        reason,
        edits: vec![TextEdit { range, with: sha }],
        comment: comment.map(str::to_string),
        notice,
    }
}

/// The plan for the component `parts` under `d` (D390): the gate, then
/// [`decide_ref`] on `parts.host`. A computed host (`$CI_SERVER_FQDN`) is
/// the host GitLab uses, so it meets the same host gate and the same
/// credential, looked up by host, as a literal one (N8). The edit replaces
/// the version at the end of the composed `host/project/name@version` with
/// the commit; `comment` is the tag. A commit as version is decided by the
/// tag the use records (`recorded`, D355) as the per-file path decides its
/// version comment (M4b-2, M4b-3, `--update`; M1); without one it is `ok`.
pub(crate) async fn component_plan(
    ctx: &Ctx,
    parts: &ComponentParts,
    d: &Decision,
    recorded: Option<&str>,
) -> Plan {
    if let Some(skip) = component_gate(ctx, parts, d) {
        return Plan::skipped(skip);
    }
    let Some(cur) = use_current(&parts.version, recorded) else {
        return Plan::new(Status::Ok);
    };
    if cur.pinned.is_none() && is_catalog_managed(cur.version) {
        let skip = Skip::new(ReasonClass::Policy, "catalog-managed version");
        return Plan::skipped(skip);
    }
    let full = full_name(parts);
    let host = Some(parts.host.as_str());
    let decided = decide_ref(
        ctx,
        &d.update,
        &ctx.moved,
        host,
        &parts.project,
        &full,
        &cur,
    );
    let at = full.len() + 1;
    ref_outcome(decided.await, at..at + parts.version.len(), &cur)
}

/// The plan of a decided reference: `range` of the composed value (the
/// version, the `ref`) takes the commit, the comment records the tag
/// (`cur.version` unless the use records it already, or the tag an update
/// moves to), as [`written`] does.
fn ref_outcome(decided: Result<RefDecision, Skip>, range: Range<usize>, cur: &Current) -> Plan {
    let version = cur.pinned.is_none().then_some(cur.version);
    match decided {
        Err(e) => Plan::unresolved(e),
        Ok(RefDecision::Current) => Plan::new(Status::Ok),
        Ok(RefDecision::Skip(s)) => Plan::skipped(s),
        Ok(RefDecision::Pin { sha, note }) => pin_plan(Status::Pinned, range, sha, version, note),
        Ok(RefDecision::Update {
            version: tag,
            sha,
            note,
        }) => pin_plan(Status::Updated, range, sha, Some(&tag), note),
    }
}

/// A classic-include `ref:` target → commit SHA on the primary GitLab host
/// (M3 Task 4 rules): off by the policy (D208), already a SHA or templated
/// → no resolve. `project` is
/// the field of the `IncludeRef` target `t` (review N5).
pub(crate) async fn resolve_include(
    ctx: &Ctx,
    src: &Source<'_>,
    t: &PinTarget,
    project: &str,
) -> Finding {
    let f = base(src, t, INCLUDE);
    let d = decide(ctx, (&src.display, t.line()), INCLUDE, None, project).await;
    if d.style == Style::Off {
        return f.skipped(Skip::new(ReasonClass::Off, off_reason(&d)));
    }
    // L1 (T35c): another entry's project reads this `ref` through an alias.
    if let PinTarget::IncludeRef {
        alias_read: Some(l),
        ..
    } = t
    {
        let why = format!(
            "the reference is also read through an alias at {}:{}",
            src.display,
            l + 1
        );
        return f.skipped(Skip::new(ReasonClass::Policy, why));
    }
    let Some(cur) = current(src, t, t.value()) else {
        return with(f, Done::Ok, None);
    };
    if cur.pinned.is_none() && cur.version.contains('$') {
        return f.skipped(Skip::new(ReasonClass::Policy, "templated reference"));
    }
    let full = format!("{}/{project}", ctx.gitlab_primary());
    match decide_ref(ctx, &d.update, &ctx.moved, None, project, &full, &cur).await {
        Err(e) => f.unresolved(e),
        Ok(RefDecision::Current) => with(f, Done::Ok, None),
        Ok(RefDecision::Skip(s)) => f.skipped(s),
        Ok(RefDecision::Pin { sha, note }) => {
            written(f, src, t, &cur, &sha, Done::Pinned, cur.version, note)
        }
        Ok(RefDecision::Update { version, sha, note }) => {
            written(f, src, t, &cur, &sha, Done::Updated, &version, note)
        }
    }
}

/// The plan for the include of `project`@`reference` on `host` under `d`
/// (D390): the edit replaces the `ref` scalar, the end of the composed
/// `project@ref`, with the commit; `comment` is the ref. A commit as ref is
/// decided like a component's (`recorded`, M1), a `$` in the ref `skipped`
/// without a request.
pub(crate) async fn include_plan(
    ctx: &Ctx,
    (host, project, reference): (&str, &str, &str),
    d: &Decision,
    recorded: Option<&str>,
) -> Plan {
    if d.style == Style::Off {
        return Plan::skipped(Skip::new(ReasonClass::Off, off_reason(d)));
    }
    let Some(cur) = use_current(reference, recorded) else {
        return Plan::new(Status::Ok);
    };
    if cur.pinned.is_none() && reference.contains('$') {
        let skip = Skip::new(ReasonClass::Policy, "templated reference");
        return Plan::skipped(skip);
    }
    let full = format!("{host}/{project}");
    let decided = decide_ref(ctx, &d.update, &ctx.moved, Some(host), project, &full, &cur);
    let at = project.len() + 1;
    ref_outcome(decided.await, at..at + reference.len(), &cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_catalog_managed_table() {
        // Tilde, wildcard and PARTIAL numeric versions (fewer than 3
        // dot-separated components) are catalog-managed; full versions —
        // including full numeric semvers like `1.0.0` — resolve as tags.
        assert!(is_catalog_managed("~latest"));
        assert!(is_catalog_managed("1.0.x"));
        assert!(is_catalog_managed("1"));
        assert!(is_catalog_managed("1.0"));
        assert!(is_catalog_managed("2024"));
        assert!(!is_catalog_managed("1.0.0"));
        assert!(!is_catalog_managed("v1.0.0"));
        assert!(!is_catalog_managed("1.2.3.4"));
        assert!(!is_catalog_managed("rc1"));
    }

    #[test]
    fn templated_host_table() {
        for v in [
            "$CI_SERVER_FQDN/g/p/c@1.0.0",
            "$CI_SERVER_HOST/g/p/c@1",
            "${CI_SERVER_FQDN}/g/p/c@1.0.0",
        ] {
            assert!(templated_host(v), "{v}");
        }
        for v in [
            "gitlab.com/$G/c",
            "gitlab.com/g/p/c@$V",
            "gitlab.com/g/p/c",
            "$X",
            "",
        ] {
            assert!(!templated_host(v), "{v}");
        }
    }
}

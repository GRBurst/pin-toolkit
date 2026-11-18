//! gitlab-ci policy for components and includes (spec §6.2): skip rules and
//! host gate first (no client is built before it is needed), then
//! resolution through `Ctx::gitlab_resolve` only (D38).

use pin_core::edit::{Splice, comment_insert, requote};
use pin_core::git::is_commit_sha;
use pin_core::plugin::{Finding, Source};
use pin_core::report::Status;
use pin_core::run::Ctx;

use crate::discover::{ComponentParts, PinTarget};
use crate::{COMPONENT, INCLUDE};

/// A component version GitLab resolves via the CI/CD Catalog at pipeline
/// time (M3 constraint 8): starts with `~`, contains an `.x` wildcard, or
/// is a PARTIAL numeric version — all components digits but fewer than 3
/// dot-separated components (`1`, `1.0`). Full versions — including full
/// numeric semvers like `1.0.0` — are concrete tag names and resolve via
/// the tag endpoint, not the catalog.
fn is_catalog_managed(version: &str) -> bool {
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
fn base(src: &Source<'_>, t: &PinTarget, kind: &'static str) -> Finding {
    Finding {
        line: t.line(),
        kind,
        reference: t.value().to_string(),
        old: src.text[t.start()..t.end()].to_string(),
        new: None,
        // Placeholder: every policy path sets the real status.
        status: Status::Unresolved,
        reason: None,
        edits: Vec::new(),
        follow_up: None,
    }
}

fn with(mut f: Finding, status: Status, reason: Option<String>) -> Finding {
    f.status = status;
    f.reason = reason;
    f
}

/// `f` pinned to `new_value` (re-quoted like the token), plus the trailing
/// `  # {orig}` comment at the line end, also after an existing comment
/// (M3 constraint 4; M4b-2, G1 review M2).
/// A comment that has no safe place (the line break is inside another
/// scalar, review M2) makes the finding `skipped`: nothing is written.
fn pinned(mut f: Finding, src: &Source<'_>, t: &PinTarget, new_value: &str, orig: &str) -> Finding {
    let comment = comment_insert(&src.lines, t.line(), t.end(), orig);
    if comment.is_some() && !t.comment_ok() {
        return with(f, Status::Skipped, Some("no safe place for comment".into()));
    }
    let new_token = requote(&src.text[t.start()..t.end()], new_value);
    f.status = Status::Pinned;
    f.edits = std::iter::once(Splice::replace(t.start(), t.end(), new_token.clone()))
        .chain(comment)
        .collect();
    f.new = Some(new_token);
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
    with(base(src, t, kind), Status::Skipped, Some(reason.into()))
}

/// A component target → `@<sha>` (M3 Task 4 rules): unparseable, host not
/// enabled ([`Ctx::gitlab_enabled`], review L9), already a SHA, or
/// catalog-managed → no resolve. `parts` is the field of the `Component`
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
        return with(f, Status::Skipped, Some(reason.into()));
    };
    if !ctx.gitlab_enabled(&parts.host) {
        let reason = format!("host not enabled: {}", parts.host);
        return with(f, Status::Skipped, Some(reason));
    }
    // A `$` after a literal host (`…@$CI_COMMIT_SHA`, `$[[ inputs.v ]]`):
    // no request, like `include: ref: $X` (G1 review M1).
    if [&parts.project, &parts.name, &parts.version]
        .iter()
        .any(|p| p.contains('$'))
    {
        return with(f, Status::Skipped, Some("templated reference".into()));
    }
    if is_commit_sha(&parts.version) {
        return with(f, Status::Ok, None);
    }
    if is_catalog_managed(&parts.version) {
        return with(f, Status::Skipped, Some("catalog-managed version".into()));
    }
    match ctx
        .gitlab_resolve(Some(&parts.host), &parts.project, &parts.version)
        .await
    {
        Err(e) => with(f, Status::Unresolved, Some(e)),
        Ok(sha) => {
            let new_value = format!("{}/{}/{}@{}", parts.host, parts.project, parts.name, sha);
            pinned(f, src, t, &new_value, &parts.version)
        }
    }
}

/// A classic-include `ref:` target → commit SHA on the primary GitLab host
/// (M3 Task 4 rules): already a SHA or templated → no resolve. `project` is
/// the field of the `IncludeRef` target `t` (review N5).
pub(crate) async fn resolve_include(
    ctx: &Ctx,
    src: &Source<'_>,
    t: &PinTarget,
    project: &str,
) -> Finding {
    let value = t.value();
    let f = base(src, t, INCLUDE);
    if is_commit_sha(value) {
        return with(f, Status::Ok, None);
    }
    if value.contains('$') {
        return with(f, Status::Skipped, Some("templated reference".into()));
    }
    match ctx.gitlab_resolve(None, project, value).await {
        Err(e) => with(f, Status::Unresolved, Some(e)),
        Ok(sha) => pinned(f, src, t, &sha, value),
    }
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

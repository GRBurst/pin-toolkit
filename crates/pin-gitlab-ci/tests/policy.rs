//! The gitlab-ci plugin under the pinning policy (M-C.T13/T14; P §8.3,
//! §8.5, D205, D208).

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use pin_core::plugin::{DynPlugin, Finding, KindSet, Selection};
use pin_core::policy::{
    BaseSettings, Policy, RegistryPrefix, Rule, Settings, Style, Trust, What, Where, Whose,
};
use pin_core::report::Status;
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use pin_gitlab_ci::{GitlabCi, KINDS};

const OFF_LABEL: &str = "pin.rules[0] in repo";
const OFF_REASON: &str = "pinning off by pin.rules[0] in repo";

/// A rule `style = off` with the given selectors, labelled [`OFF_LABEL`].
fn off_rule(what: Option<&str>, where_: Option<Where>, whose: Option<Whose>) -> Rule {
    Rule {
        what: what.map(|w| What::parse(w).unwrap()),
        where_,
        whose,
        set: Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        },
        key: (0, 1, 1, 0),
        label: OFF_LABEL.into(),
    }
}

/// Base `style = digest`, no update; `rules` under `trust`.
fn policy(rules: Vec<Rule>, trust: Trust) -> Policy {
    let base = BaseSettings {
        style: Style::Digest,
        update: UpdatePolicy::for_tests(),
    };
    Policy::new(base, rules, Arc::new(trust))
}

/// Every finding of `text` (every kind on).
async fn plan(ctx: &Ctx, text: &str) -> Vec<Finding> {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    GitlabCi
        .plan(ctx, Path::new(".gitlab-ci.yml"), text, &sel, 4)
        .await
        .expect("the CI file parses")
}

/// The registry paths the fake was asked for.
async fn registry_paths(f: &Fakes) -> Vec<String> {
    let reqs = f.registry.received_requests().await.unwrap_or_default();
    reqs.iter().map(|r| r.url.path().to_string()).collect()
}

/// PT-C13 (helm-oci): a third-party chart under an off rule is `skipped`
/// with the rule's label and never asked for; an own chart (trust
/// registries) is still pinned.
#[tokio::test]
async fn helm_oci_off_rule_row() {
    let fakes = start_fakes().await;
    let trust = Trust {
        registries: vec![RegistryPrefix::parse_entry("ghcr.io/org/charts/app").unwrap()],
        ..Trust::default()
    };
    let rule = off_rule(Some("gitlab-ci:helm-oci"), None, Some(Whose::ThirdParty));
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_oci(Ok(registry_client(&fakes)))
    .with_policy(policy(vec![rule], trust));
    let text = "a:\n  script:\n    - helm pull oci://ghcr.io/org/charts/app --version 1.0.0\n\
                b:\n  script:\n    - helm pull oci://ghcr.io/org/charts/lib --version 0.1.0\n";
    let found = plan(&ctx, text).await;
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.reference.as_str(), f.status, f.reason.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("oci://ghcr.io/org/charts/app:1.0.0", Status::Pinned, None),
            (
                "oci://ghcr.io/org/charts/lib:0.1.0",
                Status::Skipped,
                Some(OFF_REASON)
            ),
        ]
    );
    assert!(found[1].edits.is_empty() && found[1].new.is_none());
    let paths = registry_paths(&fakes).await;
    assert!(
        paths.iter().all(|p| !p.contains("org/charts/lib")),
        "{paths:?}"
    );
}

/// The GitLab API paths the fake was asked for.
async fn gitlab_paths(f: &Fakes) -> Vec<String> {
    let reqs = f.gitlab.received_requests().await.unwrap_or_default();
    reqs.iter().map(|r| r.url.path().to_string()).collect()
}

/// PT-C13 (components, D208): an off rule makes a component row `skipped`
/// with the rule's label before any request, an already-SHA one too (not
/// `ok`), and one on a host that is not enabled (the off check comes before
/// `host not enabled`, review L5).
#[tokio::test]
async fn component_off_rule_row() {
    let fakes = start_fakes().await;
    let rule = off_rule(Some("gitlab-ci:component"), None, None);
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)))
    .with_policy(policy(vec![rule], Trust::default()));
    let sha = "a".repeat(40);
    let text = format!(
        "include:\n  - component: gitlab.com/x/y@1.0.0\n  - component: gitlab.com/x/y@{sha}\n\
         \x20 - component: gitlab.other.example/x/y@1.0\n"
    );
    let found = plan(&ctx, &text).await;
    assert_eq!(found.len(), 3, "{found:?}");
    for f in &found {
        assert_eq!(
            (f.kind, f.status, f.reason.as_deref()),
            ("component", Status::Skipped, Some(OFF_REASON)),
            "{}",
            f.reference
        );
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
    }
    let paths = gitlab_paths(&fakes).await;
    assert!(paths.is_empty(), "{paths:?}");
}

/// PT-C13 (includes, D208): a third-party off rule on the `include` kind
/// (so the kind stays scanned) makes an include row `skipped` with the
/// rule's label before any request, an already-SHA `ref:` too (not `ok`).
#[tokio::test]
async fn include_off_rule_row() {
    let fakes = start_fakes().await;
    let rule = off_rule(Some("gitlab-ci:include"), None, Some(Whose::ThirdParty));
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.example.com", Ok(gitlab_client(&fakes)))
    .with_policy(policy(vec![rule], Trust::default()));
    let sha = "a".repeat(40);
    let text = format!(
        "include:\n  - project: g/lib\n    ref: 1.0.0\n  - project: g/lib\n    ref: {sha}\n"
    );
    let found = plan(&ctx, &text).await;
    assert_eq!(found.len(), 2, "{found:?}");
    for f in &found {
        assert_eq!(
            (f.kind, f.status, f.reason.as_deref()),
            ("include", Status::Skipped, Some(OFF_REASON)),
            "{}",
            f.reference
        );
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
    }
    let paths = gitlab_paths(&fakes).await;
    assert!(paths.is_empty(), "{paths:?}");
}

/// PT-C20 (components, P §8.3 l.1127–1129; D191 amended by Lane A review
/// M3): a `pin.own` entry makes a component own, so a third-party off rule
/// leaves it pinned; a component outside the entry is skipped.
#[tokio::test]
async fn component_pin_own_is_own() {
    let fakes = start_fakes().await;
    let trust = Trust {
        own_extra: vec![RegistryPrefix::parse_entry("gitlab.com/x").unwrap()],
        ..Trust::default()
    };
    let rule = off_rule(None, None, Some(Whose::ThirdParty));
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)))
    .with_policy(policy(vec![rule], trust));
    let text =
        "include:\n  - component: gitlab.com/X/y/c@1.0.0\n  - component: gitlab.com/z/y/c@1.0.0\n";
    let found = plan(&ctx, text).await;
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.reference.as_str(), f.status, f.reason.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("gitlab.com/X/y/c@1.0.0", Status::Pinned, None),
            ("gitlab.com/z/y/c@1.0.0", Status::Skipped, Some(OFF_REASON)),
        ]
    );
}

/// PT-C19 (P §8.3, D193): gitlab.com is never "ours" by server, even when
/// `gitlab_server` names it: a component there is third-party and skipped
/// by a third-party off rule (Lane A review L1, orchestrator decision).
#[tokio::test]
async fn shared_saas_server_is_third_party() {
    let fakes = start_fakes().await;
    let trust = Trust {
        gitlab_server: Some(("gitlab.com".into(), None)),
        ..Trust::default()
    };
    let rule = off_rule(None, None, Some(Whose::ThirdParty));
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)))
    .with_policy(policy(vec![rule], trust));
    let found = plan(&ctx, "include:\n  - component: gitlab.com/x/y/c@1.0.0\n").await;
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.status, f.reason.as_deref()))
        .collect();
    assert_eq!(rows, [(Status::Skipped, Some(OFF_REASON))]);
    let paths = gitlab_paths(&fakes).await;
    assert!(paths.is_empty(), "{paths:?}");
}

/// PT-C19 (D193, D205): an include is a project on the primary GitLab host,
/// ours by `gitlab_server`, so a third-party off rule leaves it pinned; a
/// component on another host is third-party and skipped.
#[tokio::test]
async fn include_whose_by_server() {
    let fakes = start_fakes().await;
    let trust = Trust {
        gitlab_server: Some(("gitlab.example.com".into(), None)),
        ..Trust::default()
    };
    let rule = off_rule(None, None, Some(Whose::ThirdParty));
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.example.com", Ok(gitlab_client(&fakes)))
    .with_policy(policy(vec![rule], trust));
    let text = "include:\n  - project: g/lib\n    ref: 1.0.0\n  - component: gitlab.com/x/y@1.0\n";
    let found = plan(&ctx, text).await;
    let row = |kind: &str| {
        let f = found.iter().find(|f| f.kind == kind);
        f.map(|f| (f.status, f.reason.as_deref()))
    };
    assert_eq!(row("include"), Some((Status::Pinned, None)), "{found:?}");
    assert_eq!(
        row("component"),
        Some((Status::Skipped, Some(OFF_REASON))),
        "{found:?}"
    );
}

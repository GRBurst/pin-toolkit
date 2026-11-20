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
        update: UpdatePolicy::default(),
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
    let ctx = Ctx::new(Default::default(), 0, ResolverEnv::default())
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

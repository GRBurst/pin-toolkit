//! `GitlabCi::resolve_use`: the plan of one project-model use (V §5.3, D389,
//! D390): images through `oci::plan_image`, components (a computed host
//! trusted like a literal one, N8) and includes. The decision comes from the
//! caller; the plan's ranges are in composed-text coordinates.

mod common;

use std::collections::HashMap;

use common::*;
use pin_core::files::MemFiles;
use pin_core::oci::RegistryClient;
use pin_core::origin::{Plan, TextEdit};
use pin_core::plugin::{KindSet, Plugin, ProjectEnv, Selection};
use pin_core::policy::{Decision, Style};
use pin_core::report::Status;
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use pin_gitlab_ci::{GitlabCi, KINDS};

const RULE: &str = "pin.rules[0] in repo";

fn env() -> ProjectEnv {
    ProjectEnv {
        gitlab_primary: "gitlab.example.com".to_string(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".to_string()],
        ..ProjectEnv::default()
    }
}

fn decision(style: Style, update: UpdatePolicy) -> Decision {
    Decision {
        style,
        update,
        rule: RULE.into(),
    }
}

fn digest_decision() -> Decision {
    decision(Style::Digest, UpdatePolicy::for_tests())
}

/// The plan for the first use of the run file `text`, under `d` on `ctx`.
async fn plan_first(ctx: &Ctx, text: &str, d: &Decision) -> Plan {
    let files = MemFiles::new().run(".gitlab-ci.yml", text);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let model = GitlabCi.project(&files, &env(), &sel).expect("a model");
    let u = &model.uses[0];
    let composed = u.value.as_ref().expect("a composed value").text();
    let parsed = GitlabCi.parse_use(u, &composed, &env()).expect("parses");
    GitlabCi.resolve_use(ctx, u, &parsed, d).await
}

/// A registry client for `reg.example.com`, `docker.io` and `ghcr.io`, all
/// answered by the fake registry.
fn ctx_with_registry(f: &Fakes) -> Ctx {
    let hosts = ["docker.io", "ghcr.io", "reg.example.com"];
    let client = RegistryClient::new(
        Default::default(),
        hosts
            .iter()
            .map(|h| (h.to_string(), f.registry.uri()))
            .collect::<HashMap<_, _>>(),
    );
    Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_oci(Ok(client))
}

fn digest_of(repo: &str, reference: &str) -> String {
    format!("sha256:{}", fake_hex(&format!("{repo}:{reference}"), 64))
}

#[tokio::test]
async fn resolve_use_pins_image() {
    let fakes = start_fakes().await;
    let text = "variables:\n  TAG: \"1.2.0\"\njob:\n  image: reg.example.com/app:$TAG\n";
    let plan = plan_first(&ctx_with_registry(&fakes), text, &digest_decision()).await;
    let end = "reg.example.com/app:1.2.0".len();
    assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
    assert_eq!(
        plan.edits,
        [TextEdit {
            range: end..end,
            with: format!("@{}", digest_of("app", "1.2.0")),
        }]
    );
    assert_eq!(plan.comment, None);
}

#[tokio::test]
async fn resolve_use_update_moves_tag() {
    let fakes = start_fakes().await;
    let text = "variables:\n  TAG: \"3.20\"\njob:\n  image: alpine:$TAG\n";
    let update = UpdatePolicy {
        enabled: true,
        ..UpdatePolicy::for_tests()
    };
    let d = decision(Style::Digest, update);
    let plan = plan_first(&ctx_with_registry(&fakes), text, &d).await;
    assert_eq!(plan.status, Status::Updated, "{:?}", plan.reason);
    assert_eq!(
        plan.edits,
        [TextEdit {
            range: 7..11,
            with: format!("3.24@{}", digest_of("library/alpine", "3.24")),
        }]
    );
}

#[tokio::test]
async fn resolve_use_off_skips_without_request() {
    let fakes = start_fakes().await;
    let text = "variables:\n  TAG: \"1.2.0\"\njob:\n  image: reg.example.com/app:$TAG\n";
    let d = decision(Style::Off, UpdatePolicy::for_tests());
    let plan = plan_first(&ctx_with_registry(&fakes), text, &d).await;
    assert_eq!(plan.status, Status::Skipped);
    assert_eq!(
        plan.reason.map(|r| r.text),
        Some(format!("pinning off by {RULE}"))
    );
    assert!(plan.edits.is_empty());
    let seen = fakes.registry.received_requests().await.unwrap_or_default();
    assert!(seen.is_empty(), "{seen:?}");
}

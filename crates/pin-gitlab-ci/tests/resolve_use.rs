//! `GitlabCi::resolve_use`: the plan of one project-model use (V §5.3, D389,
//! D390): images through `oci::plan_image`, components (a computed host
//! trusted like a literal one, N8) and includes. The decision comes from the
//! caller; the plan's ranges are in composed-text coordinates.

mod common;

use std::collections::HashMap;

use std::path::Path;

use common::*;
use pin_core::files::MemFiles;
use pin_core::git::Remote;
use pin_core::oci::RegistryClient;
use pin_core::origin::{Leaf, Plan, TextEdit};
use pin_core::plugin::{DynPlugin, Finding, KindSet, Plugin, ProjectEnv, Selection};
use pin_core::policy::{Decision, Style};
use pin_core::report::{Notice, ReasonClass, Status};
use pin_core::run::{Ctx, GitlabEnv, ResolverEnv, UpdatePolicy};
use pin_gitlab_ci::{GitlabCi, KINDS};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const RULE: &str = "pin.rules[0] in repo";

fn env() -> ProjectEnv {
    ProjectEnv {
        gitlab_primary: "gitlab.example.com".to_string(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".to_string()],
        origin: Some(Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "Group/Proj".into(),
        }),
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

/// The plan for the first use of the run file `text`, under `d` on `ctx`,
/// with the tag the use records (D355).
async fn plan_first(ctx: &Ctx, text: &str, d: &Decision) -> Plan {
    let files = MemFiles::new().run(".gitlab-ci.yml", text);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let model = GitlabCi.project(&files, &env(), &sel).expect("a model");
    let u = &model.uses[0];
    let composed = u.value.as_ref().expect("a composed value").text();
    let parsed = GitlabCi.parse_use(u, &composed, &env()).expect("parses");
    GitlabCi
        .resolve_use(ctx, u, &parsed, d, u.recorded_tag(text))
        .await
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
        plan.reason.map(|r| r.text.into_owned()),
        Some(format!("pinning off by {RULE}"))
    );
    assert!(plan.edits.is_empty());
    let seen = fakes.registry.received_requests().await.unwrap_or_default();
    assert!(seen.is_empty(), "{seen:?}");
}

// ---- the recorded tag of an image (D420; S62; plan review M2) ----

/// The plan for the first use of `text` and the tag the pass reads for it
/// (`run/pass.rs` `recorded_tag`: the comment after the scalar of its
/// literal tail leaf); the plan is given that tag when `recorded`.
async fn plan_tail_recorded(ctx: &Ctx, text: &str, recorded: bool) -> (Plan, Option<String>) {
    let files = MemFiles::new().run(".gitlab-ci.yml", text);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let model = GitlabCi.project(&files, &env(), &sel).expect("a model");
    let u = &model.uses[0];
    let c = u.value.as_ref().expect("a composed value");
    let parsed = GitlabCi.parse_use(u, &c.text(), &env()).expect("parses");
    let tag = match c.tail() {
        Some(Leaf::Literal { at, .. }) => at.recorded_tag(text),
        _ => None,
    };
    let given = tag.filter(|_| recorded);
    let plan = GitlabCi
        .resolve_use(ctx, u, &parsed, &digest_decision(), given)
        .await;
    (plan, tag.map(str::to_string))
}

/// `text`'s first use records `0.9` or `1.0` and decides as without it:
/// today's moved verdict, no comment.
async fn assert_recorded_ignored(f: &Fakes, text: &str) {
    let (plan, tag) = plan_tail_recorded(&ctx_with_registry(f), text, true).await;
    assert!(
        matches!(tag.as_deref(), Some("0.9" | "1.0")),
        "{text}: {tag:?}"
    );
    let (want, _) = plan_tail_recorded(&ctx_with_registry(f), text, false).await;
    assert_eq!(plan, want, "{text}");
    let class = plan.reason.as_ref().map(|r| r.class);
    assert_eq!(class, Some(ReasonClass::Moved), "{text}");
    assert_eq!(plan.comment, None, "{text}");
}

/// S62: the anyway-pin shape (the tail leaf is the use's own scalar, the
/// tag read through `TAG`) after a bump: a fresh pin of `2.5.0` and its
/// comment, no moved reason. The held digest is `2.4.1`'s, which the
/// registry still serves (D427: the record is verified).
#[tokio::test]
async fn resolve_use_image_recorded_tag_repins() {
    let fakes = start_fakes().await;
    let old = digest_of("app", "2.4.1");
    let text = format!(
        "variables:\n  TAG: \"2.5.0\"\njob:\n  image: reg.example.com/app:$TAG@{old}  # 2.4.1\n"
    );
    let (plan, _) = plan_tail_recorded(&ctx_with_registry(&fakes), &text, true).await;
    assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
    let at = "reg.example.com/app:2.5.0@".len();
    let range = at..at + old.len();
    let with = digest_of("app", "2.5.0");
    assert_eq!(plan.edits, [TextEdit { range, with }]);
    assert_eq!(plan.comment.as_deref(), Some("2.5.0"));
    assert_eq!((plan.reason, plan.notice), (None, Notice::Plain));
}

/// The tag lies in the tail leaf: a pinned definition read by `image:
/// $IMG`, a use whose own scalar holds the tag (`$REG/app:1.0@…`) or is
/// untagged (`$REG/app@…`: `latest` is no text outside it): the comment is
/// not a recorded tag (M2). (`$`-free images are per-file targets, no uses.)
#[tokio::test]
async fn resolve_use_image_tag_in_tail_ignores_recorded() {
    let fakes = start_fakes().await;
    // The held digest is the record's (`0.9`), which D427 verifies: only
    // the shape (the tag in the tail leaf) keeps the moved verdict.
    let old = digest_of("app", "0.9");
    for text in [
        format!(
            "variables:\n  IMG: \"reg.example.com/app:1.0@{old}\"  # 0.9\njob:\n  image: $IMG\n"
        ),
        format!("variables:\n  REG: reg.example.com\njob:\n  image: $REG/app:1.0@{old}  # 0.9\n"),
        format!("variables:\n  REG: reg.example.com\njob:\n  image: $REG/app@{old}  # 0.9\n"),
    ] {
        assert_recorded_ignored(&fakes, &text).await;
    }
}

/// M2: a hand-written definition tail (`IMG: reg/app:$TAG@sha256:…  # 1.0`
/// read by `image: $IMG`) is not the anyway-pin shape: a bumped `TAG`
/// keeps the moved verdict.
#[tokio::test]
async fn resolve_use_definition_tail_ignores_recorded() {
    let fakes = start_fakes().await;
    // The held digest is the record's (`1.0`), which D427 verifies.
    let old = digest_of("app", "1.0");
    let text = format!(
        "variables:\n  TAG: \"2.0\"\n  IMG: reg.example.com/app:$TAG@{old}  # 1.0\njob:\n  image: $IMG\n"
    );
    assert_recorded_ignored(&fakes, &text).await;
}

// ---- components (N8, D390) ----

const COMPONENT: &str = "include:\n  - component: $CI_SERVER_FQDN/g/p/name@1.2.0\n";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const TOKEN: &str = "secret";

/// The version range of `gitlab.example.com/g/p/name@1.2.0`.
fn version_range() -> std::ops::Range<usize> {
    let head = "gitlab.example.com/g/p/name@".len();
    head..head + "1.2.0".len()
}

/// A GitLab API that answers only with the token configured for
/// `gitlab.example.com`: `g/p`'s tag 1.2.0 resolves to [`SHA`]; no other
/// request is answered (404).
async fn token_gitlab() -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/projects/g%2Fp/repository/tags/1.2.0"))
        .and(header("PRIVATE-TOKEN", TOKEN))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"commit": {"id": SHA}})),
        )
        .mount(&s)
        .await;
    s
}

/// A run whose GitLab hosts are `primary` and `hosts`, all served by `api`;
/// `bound` is the token configured for `gitlab.example.com`.
fn ctx_gitlab(api: &MockServer, primary: &str, hosts: &[&str], bound: bool) -> Ctx {
    let mut gitlab = GitlabEnv {
        primary: primary.into(),
        hosts: hosts.iter().map(|h| h.to_string()).collect(),
        ..GitlabEnv::default()
    };
    if bound {
        gitlab
            .bound
            .insert("gitlab.example.com".into(), TOKEN.into());
    }
    let mut env = ResolverEnv {
        gitlab,
        ..ResolverEnv::default()
    };
    for host in [primary].into_iter().chain(hosts.iter().copied()) {
        env.base_urls.gitlab.insert(host.into(), api.uri());
    }
    Ctx::new(UpdatePolicy::for_tests(), 0, env)
}

/// N8: the computed host `$CI_SERVER_FQDN` is the host GitLab uses, so the
/// lookup goes to it with the credential configured for it.
#[tokio::test]
async fn computed_host_component_uses_host_credentials() {
    let api = token_gitlab().await;
    let ctx = ctx_gitlab(&api, "gitlab.com", &["gitlab.example.com"], true);
    let plan = plan_first(&ctx, COMPONENT, &digest_decision()).await;
    assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
    assert_eq!(
        plan.edits,
        [TextEdit {
            range: version_range(),
            with: SHA.to_string(),
        }]
    );
    assert_eq!(plan.comment.as_deref(), Some("1.2.0"));
    let seen = api.received_requests().await.unwrap_or_default();
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|r| r.headers.get("PRIVATE-TOKEN").is_some_and(|t| t == TOKEN)),
        "{seen:?}"
    );
}

/// The host gate (`gitlab-hosts`) judges the computed host like the literal
/// one: the same reason text and class, no request.
#[tokio::test]
async fn computed_host_not_in_gitlab_hosts_skipped_like_literal() {
    let api = token_gitlab().await;
    let ctx = ctx_gitlab(&api, "gitlab.com", &[], true);
    let plan = plan_first(&ctx, COMPONENT, &digest_decision()).await;
    let literal = "include:\n  - component: gitlab.example.com/g/p/name@1.2.0\n";
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let found = GitlabCi
        .plan(&ctx, Path::new(".gitlab-ci.yml"), literal, &sel, 1)
        .await
        .expect("the CI file parses");
    assert_eq!(found[0].status, Status::Skipped);
    assert_eq!(plan.status, Status::Skipped);
    let reason = plan.reason.expect("a reason");
    assert_eq!(Some(&*reason.text), found[0].reason.as_deref());
    assert_eq!(Some(reason.class), found[0].reason_class);
    assert_eq!(reason.class, ReasonClass::Trust);
    assert!(api.received_requests().await.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn component_off_skipped_without_request() {
    let api = token_gitlab().await;
    let ctx = ctx_gitlab(&api, "gitlab.com", &["gitlab.example.com"], true);
    let d = decision(Style::Off, UpdatePolicy::for_tests());
    let plan = plan_first(&ctx, COMPONENT, &d).await;
    assert_eq!(plan.status, Status::Skipped);
    let reason = plan.reason.expect("a reason");
    assert_eq!(reason.class, ReasonClass::Off);
    assert_eq!(reason.text, format!("pinning off by {RULE}"));
    assert!(plan.edits.is_empty() && plan.comment.is_none());
    assert!(api.received_requests().await.unwrap_or_default().is_empty());
}

/// `--update`: the version range takes the commit of the newer tag and the
/// comment names that tag.
#[tokio::test]
async fn component_update_bumps_version_and_comment() {
    let fakes = start_fakes().await;
    let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
        .with_gitlab("gitlab.example.com", Ok(gitlab_client(&fakes)));
    let update = UpdatePolicy {
        enabled: true,
        ..UpdatePolicy::for_tests()
    };
    let text = "include:\n  - component: $CI_SERVER_FQDN/g/p/name@1.0.0\n";
    let plan = plan_first(&ctx, text, &decision(Style::Digest, update)).await;
    assert_eq!(plan.status, Status::Updated, "{:?}", plan.reason);
    let head = "gitlab.example.com/g/p/name@".len();
    assert_eq!(
        plan.edits,
        [TextEdit {
            range: head..head + "1.0.0".len(),
            with: fake_hex("g%2Fp@1.2.0", 40),
        }]
    );
    assert_eq!(plan.comment.as_deref(), Some("1.2.0"));
}

// ---- includes (D390; V §5.5) ----

const INCLUDE: &str =
    "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1.2.3\n    file: ci.yml\n";

fn ctx_primary(f: &Fakes) -> Ctx {
    Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
        .with_gitlab("gitlab.example.com", Ok(gitlab_client(f)))
}

/// V §5.5: the `ref` scalar takes the commit; the tag stays in a comment.
#[tokio::test]
async fn resolve_use_pins_include_ref() {
    let fakes = start_fakes().await;
    let plan = plan_first(&ctx_primary(&fakes), INCLUDE, &digest_decision()).await;
    assert_eq!(plan.status, Status::Pinned, "{:?}", plan.reason);
    let head = "Group/shared@".len();
    assert_eq!(
        plan.edits,
        [TextEdit {
            range: head..head + "v1.2.3".len(),
            with: fake_hex("Group%2Fshared@v1.2.3", 40),
        }]
    );
    assert_eq!(plan.comment.as_deref(), Some("v1.2.3"));
}

#[tokio::test]
async fn include_off_skipped() {
    let fakes = start_fakes().await;
    let d = decision(Style::Off, UpdatePolicy::for_tests());
    let plan = plan_first(&ctx_primary(&fakes), INCLUDE, &d).await;
    assert_eq!(plan.status, Status::Skipped);
    let reason = plan.reason.expect("a reason");
    assert_eq!(reason.class, ReasonClass::Off);
    assert_eq!(reason.text, format!("pinning off by {RULE}"));
    assert!(plan.edits.is_empty() && plan.comment.is_none());
    let seen = fakes.gitlab.received_requests().await.unwrap_or_default();
    assert!(seen.is_empty(), "{seen:?}");
}

/// A `ref` that is already a commit has nothing to decide: `ok`, no request.
#[tokio::test]
async fn include_commit_ref_is_ok_without_request() {
    let fakes = start_fakes().await;
    let text = format!("include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: {SHA}\n");
    let plan = plan_first(&ctx_primary(&fakes), &text, &digest_decision()).await;
    assert_eq!(plan.status, Status::Ok, "{:?}", plan.reason);
    assert!(plan.edits.is_empty() && plan.comment.is_none());
    let seen = fakes.gitlab.received_requests().await.unwrap_or_default();
    assert!(seen.is_empty(), "{seen:?}");
}

// ---- a commit as version: the recorded tag decides (M1; M4b-2, M4b-3) ----

/// A commit no fake answers: a tag recorded beside it has moved.
const SHA0: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// The commit the fake GitLab answers for project `p` (URL-encoded) at `r`.
fn commit(p: &str, r: &str) -> String {
    fake_hex(&format!("{p}@{r}"), 40)
}

/// A fresh run on primary `gitlab.example.com` (fresh memos, so each path
/// asks for itself); `update` = `--update`.
fn ctx_on(f: &Fakes, update: bool) -> (Ctx, Decision) {
    let update = UpdatePolicy {
        enabled: update,
        ..UpdatePolicy::for_tests()
    };
    let mut env = ResolverEnv::default();
    env.gitlab.primary = "gitlab.example.com".into();
    let ctx =
        Ctx::new(update.clone(), 0, env).with_gitlab("gitlab.example.com", Ok(gitlab_client(f)));
    (ctx, decision(Style::Digest, update))
}

async fn asked(f: &Fakes) -> usize {
    f.gitlab.received_requests().await.unwrap_or_default().len()
}

/// `text` with the computed parts written out (the per-file twin: the
/// per-file path skips a `$` host).
fn literal(text: &str) -> String {
    text.replace("$CI_SERVER_FQDN", "gitlab.example.com")
        .replace("$CI_PROJECT_NAMESPACE", "Group")
}

/// The per-file finding of the first target of `text`'s [`literal`] twin and
/// the plan of `text`'s first use given the tag the use records (as the pass
/// passes it, D355), each with the number of requests it made.
async fn both_paths(f: &Fakes, text: &str, update: bool) -> ((Finding, usize), (Plan, usize)) {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let (ctx, _) = ctx_on(f, update);
    let before = asked(f).await;
    let found = GitlabCi
        .plan(&ctx, Path::new(".gitlab-ci.yml"), &literal(text), &sel, 1)
        .await
        .expect("the CI file parses");
    let per_file = asked(f).await - before;
    let (ctx, d) = ctx_on(f, update);
    let plan = plan_first(&ctx, text, &d).await;
    let by_use = asked(f).await - before - per_file;
    ((found[0].clone(), per_file), (plan, by_use))
}

/// Both paths agree on status, reason, notice, the commit written, whether
/// the comment changes and the requests made; the status is `want`.
async fn assert_parity(f: &Fakes, text: &str, update: bool, want: Status) {
    let ((found, per_file), (plan, by_use)) = both_paths(f, text, update).await;
    assert_eq!(found.status, want, "{text:?}: {:?}", found.reason);
    assert_eq!(plan.status, want, "{text:?}: {:?}", plan.reason);
    let reason = plan.reason.as_ref().map(|r| &*r.text);
    assert_eq!(reason, found.reason.as_deref(), "{text:?}");
    assert_eq!(plan.notice, found.notice, "{text:?}");
    let written = plan.edits.first().map(|e| e.with.as_str());
    assert_eq!(written.is_some(), found.new.is_some(), "{text:?}");
    if let (Some(w), Some(new)) = (written, &found.new) {
        assert!(new.ends_with(w), "{text:?}: {new} vs {w}");
    }
    let comment_edit = found.edits.len() > 1;
    assert_eq!(plan.comment.is_some(), comment_edit, "{text:?}");
    assert_eq!(by_use, per_file, "{text:?}: requests");
}

/// M1: a component pinned to a commit with a recorded tag is decided like
/// the per-file path: the tag still at the commit → `ok` after one request;
/// a branch now elsewhere → re-pinned to the branch's commit (M4b-2); an
/// exact tag now elsewhere → blocked as moved (M4b-3).
#[tokio::test]
async fn component_commit_with_recorded_tag_matches_per_file() {
    let fakes = start_fakes().await;
    let head = "include:\n  - component: $CI_SERVER_FQDN/g/p/name@";
    let at = commit("g%2Fp", "1.0.0");
    for (tail, want) in [
        (format!("{at}  # 1.0.0\n"), Status::Ok),
        (format!("{SHA0}  # main\n"), Status::Pinned),
        (format!("{SHA0}  # 1.0.0\n"), Status::Unresolved),
    ] {
        assert_parity(&fakes, &format!("{head}{tail}"), false, want).await;
    }
}

/// M1: `--update` bumps a commit-pinned component to the newer tag's commit
/// and the comment to that tag, like the per-file path.
#[tokio::test]
async fn component_commit_update_bumps() {
    let fakes = start_fakes().await;
    let at = commit("g%2Fp", "1.0.0");
    let text = format!("include:\n  - component: $CI_SERVER_FQDN/g/p/name@{at}  # 1.0.0\n");
    assert_parity(&fakes, &text, true, Status::Updated).await;
    let (ctx, d) = ctx_on(&fakes, true);
    let plan = plan_first(&ctx, &text, &d).await;
    assert_eq!(plan.edits[0].with, commit("g%2Fp", "1.2.0"));
    assert_eq!(plan.comment.as_deref(), Some("1.2.0"));
}

/// M1: the same for an include `ref:` pinned to a commit.
#[tokio::test]
async fn include_commit_with_recorded_tag_matches_per_file() {
    let fakes = start_fakes().await;
    let head = "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: ";
    let at = commit("Group%2Fshared", "v1.2.3");
    for (tail, want) in [
        (format!("{at}  # v1.2.3\n"), Status::Ok),
        (format!("{SHA0}  # main\n"), Status::Pinned),
        (format!("{SHA0}  # v1.2.3\n"), Status::Unresolved),
    ] {
        let text = format!("{head}{tail}    file: ci.yml\n");
        assert_parity(&fakes, &text, false, want).await;
    }
}

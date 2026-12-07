//! `oci::decide_image` / `pin_inline_image` (M5c C8): today's image policy in
//! core, reached only through the `Ctx` entry points (D38).

use std::collections::HashMap;
use std::path::Path;

use pin_core::edit::Splice;
use pin_core::moved::{MoveAction, MovedPolicy, MovedSpec, RuleSpec, short_id};
use std::sync::Arc;

use pin_core::oci::{self, ImageDecision, ImageRef, RegistryClient, pin_inline_image};
use pin_core::plugin::Source;
use pin_core::policy::{
    BaseSettings, Decision, Location, Policy, RegistryPrefix, Rule, Settings, Style, Trust, Where,
    Whose,
};
use pin_core::report::{Notice, ReasonClass, Skip, Status};
use pin_core::run::{AgePolicy, Ctx, ResolverEnv, UpdatePolicy};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const D1: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const D2: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";

fn head(repo_tag: &str, status: u16, digest: Option<&str>) -> Mock {
    let (repo, tag) = repo_tag.rsplit_once(':').unwrap();
    let mut resp = ResponseTemplate::new(status);
    if let Some(d) = digest {
        resp = resp.insert_header("docker-content-digest", d);
    }
    Mock::given(method("HEAD"))
        .and(path(format!("/v2/{repo}/manifests/{tag}")))
        .respond_with(resp)
}

fn tag_list(repo: &str, tags: &[&str]) -> Mock {
    Mock::given(method("GET"))
        .and(path(format!("/v2/{repo}/tags/list")))
        .and(query_param("n", "1000"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": tags})))
}

/// alpine 3.20 → D1, 3.24 → D2 (tags 3.16/3.20/3.24); mystery:1.0 → 404.
async fn mock_server() -> MockServer {
    let s = MockServer::start().await;
    head("library/alpine:3.20", 200, Some(D1)).mount(&s).await;
    head("library/alpine:3.24", 200, Some(D2)).mount(&s).await;
    head("library/mystery:1.0", 404, None).mount(&s).await;
    tag_list("library/alpine", &["3.16", "3.20", "3.24"])
        .mount(&s)
        .await;
    s
}

fn ctx(s: &MockServer, update: UpdatePolicy) -> Ctx {
    let client = RegistryClient::new(
        Default::default(),
        HashMap::from([
            ("docker.io".to_string(), s.uri()),
            ("ghcr.io".to_string(), s.uri()),
        ]),
    );
    Ctx::new(update, 0, ResolverEnv::default()).with_oci(Ok(client))
}

fn update_on() -> UpdatePolicy {
    UpdatePolicy {
        enabled: true,
        ..UpdatePolicy::for_tests()
    }
}

fn parse(s: &str) -> ImageRef {
    ImageRef::parse(s).unwrap()
}

/// `oci::decide_image` under the decision `ctx` takes for `r` as a
/// gitlab-ci image (M-C.T12: the policy's update settings, not `ctx.update`).
async fn decide_image(ctx: &Ctx, r: &ImageRef) -> Result<ImageDecision, Skip> {
    let d = ctx
        .decide(
            "gitlab-ci",
            "image",
            Where::Literal,
            Some(&Location::image(r)),
        )
        .await;
    oci::decide_image(ctx, r, &d).await
}

/// A rule `whose = third-party` setting `set`.
fn third_party_rule(set: Settings, label: &str) -> Rule {
    Rule {
        what: None,
        where_: None,
        whose: Some(Whose::ThirdParty),
        set,
        key: (0, 1, 0, 0),
        label: label.into(),
    }
}

/// `base.update = update`, `rules`, trust registries `registries`.
fn pin_policy(update: UpdatePolicy, rules: Vec<Rule>, registries: &[&str]) -> Policy {
    let trust = Trust {
        registries: registries
            .iter()
            .map(|e| RegistryPrefix::parse_entry(e).unwrap())
            .collect(),
        ..Trust::default()
    };
    let base = BaseSettings {
        style: Style::Digest,
        update,
    };
    Policy::new(base, rules, Arc::new(trust))
}

/// Lane A review L3: the pub decision itself skips under `style = off`
/// (defence in depth for a caller that forgets the D208 early check), with
/// no registry request.
#[tokio::test]
async fn decide_image_off_skips_without_request() {
    let s = mock_server().await;
    let d = Decision {
        style: Style::Off,
        update: update_on(),
        rule: "pin.rules[0] in repo".into(),
    };
    let ctx = ctx(&s, update_on());
    let got = oci::decide_image(&ctx, &parse("alpine:3.20"), &d).await;
    assert_eq!(
        got,
        Ok(ImageDecision::Skip(Skip::new(
            ReasonClass::Off,
            "pinning off by pin.rules[0] in repo",
        )))
    );
    let reqs = s.received_requests().await.unwrap();
    assert!(reqs.is_empty(), "{reqs:?}");
}

#[tokio::test]
async fn decide_pin_unpinned() {
    let s = mock_server().await;
    let d = decide_image(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &parse("alpine:3.20"),
    )
    .await;
    assert_eq!(
        d,
        Ok(ImageDecision::Pin {
            digest: D1.to_string()
        })
    );
}

#[tokio::test]
async fn decide_current_when_digest_matches() {
    let s = mock_server().await;
    let r = parse(&format!("alpine:3.20@{D1}"));
    let d = decide_image(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &r).await;
    assert_eq!(d, Ok(ImageDecision::Current));
}

#[tokio::test]
async fn decide_update_bumps_to_latest_stable() {
    let s = mock_server().await;
    let d = decide_image(&ctx(&s, update_on()), &parse("alpine:3.20")).await;
    assert_eq!(
        d,
        Ok(ImageDecision::Update {
            tag: "3.24".to_string(),
            digest: D2.to_string()
        })
    );
}

#[tokio::test]
async fn decide_tag_list_error_is_prefixed() {
    let s = MockServer::start().await;
    head("library/alpine:3.20", 200, Some(D1)).mount(&s).await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&s)
        .await;
    let d = decide_image(&ctx(&s, update_on()), &parse("alpine:3.20")).await;
    let err = d.unwrap_err();
    assert!(err.text.starts_with("tag list: "), "{err:?}");
    assert_eq!(err.class, ReasonClass::Error);
}

#[tokio::test]
async fn decide_digest_error_is_inner_message() {
    let s = mock_server().await;
    let d = decide_image(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &parse("mystery:1.0"),
    )
    .await;
    assert_eq!(
        d,
        Err(Skip::new(
            ReasonClass::Error,
            "library/mystery:1.0 not found"
        ))
    );
}

#[tokio::test]
async fn inline_unparseable_builds_no_client() {
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    );
    let text = "image: ${X}:${Y}\n";
    let f = pin_inline_image(
        &ctx,
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), text),
        0,
        7,
        16,
        "${X}:${Y}",
        "image",
    )
    .await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("unparseable reference"));
    assert!(f.edits.is_empty());
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
}

/// T20 review M3: the splice works on the token as written, the decision
/// on the decoded value: a double-quoted token with a `\` escape is never
/// edited and asks no resolver.
#[tokio::test]
async fn inline_escaped_token_is_skipped() {
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    );
    let text = "image: \"alpine\\x3a3.20\"\n";
    let f = pin_inline_image(
        &ctx,
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), text),
        0,
        7,
        23,
        "alpine:3.20",
        "image",
    )
    .await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("escaped characters"));
    assert_eq!(f.old, "\"alpine\\x3a3.20\"");
    assert!(f.edits.is_empty() && f.new.is_none());
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
}

#[tokio::test]
async fn inline_pin_single_splice_keeps_quotes() {
    let s = mock_server().await;
    let text = "image: \"alpine:3.20\"\n";
    let f = pin_inline_image(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), text),
        0,
        7,
        20,
        "alpine:3.20",
        "service",
    )
    .await;
    let token = format!("\"alpine:3.20@{D1}\"");
    assert_eq!(f.status, Status::Pinned);
    assert_eq!(f.edits, [Splice::replace(7, 20, token.clone())]);
    assert_eq!(f.new, Some(token));
    assert_eq!(f.kind, "service");
    assert_eq!(f.old, "\"alpine:3.20\"");
    assert_eq!(f.reference, "alpine:3.20");
    assert_eq!(f.line, 0);
}

#[tokio::test]
async fn inline_construction_error_is_unresolved() {
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_oci(Err("ca: x".into()));
    let text = "image: alpine:3.20\n";
    let f = pin_inline_image(
        &ctx,
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), text),
        0,
        7,
        18,
        "alpine:3.20",
        "image",
    )
    .await;
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(f.reason.as_deref(), Some("ca: x"));
    assert!(f.edits.is_empty());
}

/// ghcr.io `org/img` (tags v1, v2: v1 → D1, v2 → D2), the update policy
/// `enabled`, `allow_major` (v1 → v2 is a major bump: without it there is
/// no candidate), `min_age_days = 7`, `unknown_age`, and a Hub API fake
/// that must never be asked (`.expect(0)`: tag times come only from the
/// Hub API).
async fn ghcr_update(
    unknown_age: AgePolicy,
    allow_major: bool,
) -> (Result<ImageDecision, Skip>, MockServer) {
    let s = MockServer::start().await;
    head("org/img:v1", 200, Some(D1)).mount(&s).await;
    head("org/img:v2", 200, Some(D2)).mount(&s).await;
    tag_list("org/img", &["v1", "v2"]).mount(&s).await;
    let hub = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&hub)
        .await;
    let client = RegistryClient::new(
        Default::default(),
        HashMap::from([("ghcr.io".to_string(), s.uri())]),
    )
    .with_hub_base(&hub.uri());
    let update = UpdatePolicy {
        enabled: true,
        allow_major,
        min_age_days: 7,
        unknown_age,
        ..UpdatePolicy::for_tests()
    };
    let ctx = Ctx::new(update, 0, ResolverEnv::default()).with_oci(Ok(client));
    let d = decide_image(&ctx, &parse("ghcr.io/org/img:v1")).await;
    (d, hub)
}

/// §6.8: `pin.release-age-unknown = block` — a non-docker.io host has no
/// timestamps, so an update is skipped with its own reason; no Hub or
/// tag-time request is made.
#[tokio::test]
async fn unknown_age_block_skips_non_hub_updates() {
    let (d, hub) = ghcr_update(AgePolicy::Block, true).await;
    assert_eq!(
        d,
        Ok(ImageDecision::Skip(Skip::new(
            ReasonClass::Policy,
            "release age unknown (ghcr.io; pin.release-age-unknown = block)",
        )))
    );
    hub.verify().await;
}

/// `allow` (the default) keeps today's no-op guard for non-docker.io hosts.
#[tokio::test]
async fn unknown_age_allow_keeps_todays_update() {
    let (d, hub) = ghcr_update(AgePolicy::Allow, true).await;
    assert_eq!(
        d,
        Ok(ImageDecision::Update {
            tag: "v2".to_string(),
            digest: D2.to_string()
        })
    );
    hub.verify().await;
}

/// Implementer deviation (6), M5d review-1 L3: `block` gates updates only;
/// without an update candidate the ref is pinned (the M2 no-update path)
/// and no Hub or tag-time request is made.
#[tokio::test]
async fn unknown_age_block_without_candidate_pins() {
    let (d, hub) = ghcr_update(AgePolicy::Block, false).await;
    assert_eq!(
        d,
        Ok(ImageDecision::Pin {
            digest: D1.to_string()
        })
    );
    hub.verify().await;
}

// ---- M4b-3 moved-tag guard (D80/D81) ----

/// A pinned digest that no tag resolves to.
fn z() -> String {
    format!("sha256:{}", "0".repeat(64))
}

/// `alpine` 3.20.1, 3.20 and latest all resolve to D1 (≠ Z): every
/// `alpine…@{Z}` has moved. A tag list is mounted so an update would find
/// a candidate (3.24) if a pinned ref were ever bumped.
async fn moved_server() -> MockServer {
    let s = mock_server().await;
    head("library/alpine:3.20.1", 200, Some(D1)).mount(&s).await;
    head("library/alpine:latest", 200, Some(D1)).mount(&s).await;
    s
}

fn policy(spec: MovedSpec) -> MovedPolicy {
    MovedPolicy::compile(spec).unwrap()
}

fn repin(reason: String, notice: Notice) -> Result<ImageDecision, Skip> {
    Ok(ImageDecision::Repin {
        digest: D1.to_string(),
        reason,
        notice,
    })
}

#[tokio::test]
async fn moved_image_exact_default_warns() {
    let s = moved_server().await;
    let r = parse(&format!("alpine:3.20.1@{}", z()));
    let d = decide_image(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &r).await;
    let reason = format!(
        "tag moved: 3.20.1 was sha256:000000000000, now {}; re-pinned (moved-tags.image-exact = warn)",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Warn));
}

#[tokio::test]
async fn moved_image_floating_default_is_quiet() {
    let s = moved_server().await;
    let r = parse(&format!("alpine:3.20@{}", z()));
    let d = decide_image(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &r).await;
    let reason = format!(
        "tag moved: 3.20 was sha256:000000000000, now {}; re-pinned (moved-tags.floating = quiet)",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Quiet));
}

#[tokio::test]
async fn moved_image_untagged_is_floating() {
    let s = moved_server().await;
    let r = parse(&format!("alpine@{}", z()));
    let d = decide_image(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &r).await;
    let reason = format!(
        "tag moved: latest was sha256:000000000000, now {}; re-pinned (moved-tags.floating = quiet)",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Quiet));
}

#[tokio::test]
async fn moved_image_block_is_unresolved() {
    let s = moved_server().await;
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_moved(policy(MovedSpec {
        image_exact: MoveAction::Block,
        ..MovedSpec::for_tests()
    }));
    let d = decide_image(&ctx, &parse(&format!("alpine:3.20.1@{}", z()))).await;
    assert_eq!(
        d,
        Err(Skip::new(
            ReasonClass::Moved,
            format!(
                "tag moved: 3.20.1 was sha256:000000000000, now {} — possible supply-chain attack; verify it, then re-run with --accept-moved",
                short_id(D1)
            ),
        ))
    );
}

#[tokio::test]
async fn moved_image_rule_first_match() {
    let s = moved_server().await;
    let rule = |p: &str, action| RuleSpec {
        pattern: p.to_string(),
        action,
    };
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_moved(policy(MovedSpec {
        rules: vec![
            rule(r"^docker\.io/library/alpine:", MoveAction::Quiet),
            rule(r"^docker\.io/", MoveAction::Block),
        ],
        ..MovedSpec::for_tests()
    }));
    let d = decide_image(&ctx, &parse(&format!("alpine:3.20.1@{}", z()))).await;
    let reason = format!(
        "tag moved: 3.20.1 was sha256:000000000000, now {}; re-pinned (moved-tags.rules[0])",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Quiet));
}

#[tokio::test]
async fn moved_image_accept_turns_block_into_warn() {
    let s = moved_server().await;
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_moved(policy(MovedSpec {
        image_exact: MoveAction::Block,
        accept: true,
        ..MovedSpec::for_tests()
    }));
    let d = decide_image(&ctx, &parse(&format!("alpine:3.20.1@{}", z()))).await;
    let reason = format!(
        "tag moved: 3.20.1 was sha256:000000000000, now {}; re-pinned (--accept-moved)",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Warn));
}

/// Pinned images are never bumped (D82): under `--update` a moved exact
/// image gets the default verdict and the tag list is never asked.
#[tokio::test]
async fn moved_image_pinned_never_bumped_under_update() {
    let s = moved_server().await;
    let r = parse(&format!("alpine:3.20.1@{}", z()));
    let d = decide_image(&ctx(&s, update_on()), &r).await;
    let reason = format!(
        "tag moved: 3.20.1 was sha256:000000000000, now {}; re-pinned (moved-tags.image-exact = warn)",
        short_id(D1)
    );
    assert_eq!(d, repin(reason, Notice::Warn));
    let reqs = s.received_requests().await.unwrap();
    assert!(
        reqs.iter().all(|q| !q.url.path().ends_with("/tags/list")),
        "{:?}",
        reqs.iter()
            .map(|q| q.url.path().to_string())
            .collect::<Vec<_>>()
    );
}

/// The inline finding of a quiet move: pinned, today's one-token re-pin
/// edit, the reason kept for JSON, notice quiet.
#[tokio::test]
async fn inline_moved_quiet_finding() {
    let s = moved_server().await;
    let value = format!("alpine:3.20@{}", z());
    let text = format!("image: {value}\n");
    let end = 7 + value.len();
    let f = pin_inline_image(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), &text),
        0,
        7,
        end,
        &value,
        "image",
    )
    .await;
    let token = format!("alpine:3.20@{D1}");
    assert_eq!(f.status, Status::Pinned);
    assert_eq!(f.edits, [Splice::replace(7, end, token.clone())]);
    assert_eq!(f.new, Some(token));
    assert_eq!(f.notice, Notice::Quiet);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "tag moved: 3.20 was sha256:000000000000, now {}; re-pinned (moved-tags.floating = quiet)",
            short_id(D1)
        ))
    );
}

/// PT-C13 (core, D208): a `style = off` rule makes the row `skipped` with
/// the rule's label before any lookup, an already pinned reference too.
#[tokio::test]
async fn off_rule_row() {
    let s = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&s)
        .await;
    let off = Settings {
        style: Some(Style::Off),
        ..Settings::NONE
    };
    let rules = vec![third_party_rule(off, "pin.rules[0] in repo")];
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_policy(pin_policy(
        pin_core::run::UpdatePolicy::for_tests(),
        rules,
        &[],
    ));
    let pinned = format!("alpine:3.20@{D1}");
    for value in ["alpine:3.20", pinned.as_str()] {
        let text = format!("image: {value}\n");
        let end = 7 + value.len();
        let f = pin_inline_image(
            &ctx,
            "gitlab-ci",
            &Source::new(Path::new("a.yml"), &text),
            0,
            7,
            end,
            value,
            "image",
        )
        .await;
        assert_eq!(f.status, Status::Skipped, "{value}: {:?}", f.reason);
        assert_eq!(
            f.reason.as_deref(),
            Some("pinning off by pin.rules[0] in repo")
        );
        assert!(f.edits.is_empty() && f.new.is_none(), "{value}");
    }
    s.verify().await;
}

/// PT-C4 (core): the update settings follow `whose` — an own image (trust
/// registries) updates to the newest tag, a third-party one under
/// `min-age-days = 7` is held exactly as today's age guard reports it.
#[tokio::test]
async fn whose_splits_update_policy_core() {
    let s = mock_server().await;
    head("app:1.0", 200, Some(D1)).mount(&s).await;
    head("app:1.1", 200, Some(D2)).mount(&s).await;
    tag_list("app", &["1.0", "1.1"]).mount(&s).await;
    let hub = MockServer::start().await;
    let results = serde_json::json!([
        {"name": "3.20", "tag_last_pushed": "2020-01-01T00:00:00Z"},
        {"name": "3.24", "tag_last_pushed": "2999-01-01T00:00:00Z"},
    ]);
    Mock::given(method("GET"))
        .and(path("/v2/repositories/library/alpine/tags"))
        .and(query_param("page_size", "100"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"count": 2, "next": null, "results": results})),
        )
        .mount(&hub)
        .await;
    let client = RegistryClient::new(
        Default::default(),
        HashMap::from([
            ("docker.io".to_string(), s.uri()),
            ("registry.example.com".to_string(), s.uri()),
        ]),
    )
    .with_hub_base(&hub.uri());
    let min_age = Settings {
        min_age_days: Some(7),
        ..Settings::NONE
    };
    let rules = vec![third_party_rule(min_age, "pin.rules[0] in repo")];
    let p = pin_policy(update_on(), rules, &["registry.example.com"]);
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        1_800_000_000,
        ResolverEnv::default(),
    )
    .with_oci(Ok(client))
    .with_policy(p);
    assert_eq!(
        decide_image(&ctx, &parse("registry.example.com/app:1.0")).await,
        Ok(ImageDecision::Update {
            tag: "1.1".to_string(),
            digest: D2.to_string()
        })
    );
    assert_eq!(
        decide_image(&ctx, &parse("alpine:3.20")).await,
        Ok(ImageDecision::Skip(Skip::new(
            ReasonClass::Policy,
            "release age: no candidate ≥ 7d",
        )))
    );
}

/// The class of an image decision's skip (`Err` or `Skip`).
fn class_of(d: Result<ImageDecision, Skip>) -> ReasonClass {
    match d {
        Ok(ImageDecision::Skip(s)) | Err(s) => s.class,
        other => panic!("not a skip: {other:?}"),
    }
}

/// VD56 / §D.2 I1–I5: each image skip carries its class.
#[tokio::test]
async fn image_reason_classes() {
    // I1: `style = off` → off (no request).
    let s = mock_server().await;
    let off = Decision {
        style: Style::Off,
        update: update_on(),
        rule: "pin.rules[0] in repo".into(),
    };
    let got = oci::decide_image(&ctx(&s, update_on()), &parse("alpine:3.20"), &off).await;
    assert_eq!(class_of(got), ReasonClass::Off);

    // I2: an unparseable inline reference → policy.
    let ctx0 = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
    let text = "image: ${X}:${Y}\n";
    let f = pin_inline_image(
        &ctx0,
        "gitlab-ci",
        &Source::new(Path::new("a.yml"), text),
        0,
        7,
        16,
        "${X}:${Y}",
        "image",
    )
    .await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason_class, Some(ReasonClass::Policy));

    // I4: a registry 404 on the digest → error.
    let d = decide_image(&ctx(&s, UpdatePolicy::for_tests()), &parse("mystery:1.0")).await;
    assert_eq!(class_of(d), ReasonClass::Error);

    // I3: release age unknown under `block` (no Hub request) → policy.
    let (d, _hub) = ghcr_update(AgePolicy::Block, true).await;
    assert_eq!(class_of(d), ReasonClass::Policy);

    // I5: a blocked moved exact tag → moved.
    let s = moved_server().await;
    let ctx = ctx(&s, UpdatePolicy::for_tests()).with_moved(policy(MovedSpec {
        image_exact: MoveAction::Block,
        ..MovedSpec::for_tests()
    }));
    let d = decide_image(&ctx, &parse(&format!("alpine:3.20.1@{}", z()))).await;
    assert_eq!(class_of(d), ReasonClass::Moved);
}

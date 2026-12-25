//! `oci::decide_chart` (M7, C5): the Helm chart decision in core, reached
//! only through the `Ctx` entry points (D38). Fake chart repos of plan §G.3
//! on a wiremock registry.

use std::collections::HashMap;

use pin_core::moved::{MoveAction, MovedPolicy, MovedSpec, RuleSpec, short_id};
use pin_core::oci::chart::{chart_versions, stable_versions, version_of};
use pin_core::oci::{self, ChartDecision, ChartRef, RegistryClient, manifest_digest};
use pin_core::policy::{Decision, Style, Subject, Where};
use pin_core::report::{Notice, ReasonClass, Skip};
use pin_core::run::{AgePolicy, Ctx, ResolverEnv, UpdatePolicy};
use pin_core::ver::docker;
use pin_core::ver::semver::Constraint;
use sha2::{Digest as _, Sha256};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const H: &str = "oci://ghcr.io/org/charts";

/// §G.3: `org/charts/app` (host ghcr.io).
const APP_TAGS: [&str; 9] = [
    "0.9.0",
    "1.0.0",
    "1.1.0",
    "1.2.0",
    "2.0.0",
    "1.3.0-rc.1",
    "v1.9.0",
    "latest",
    "1.1.1_build.5",
];

/// Deterministic 64 hex chars of `s` (distinct bodies per chart and tag).
fn fake_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// §G.3 `chart_manifest(n, r)`: exact bytes, no whitespace.
fn chart_manifest(n: &str, r: &str) -> String {
    format!(
        r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"application/vnd.cncf.helm.config.v1+json","digest":"sha256:{}","size":123}},"layers":[{{"mediaType":"application/vnd.cncf.helm.chart.content.v1.tar+gzip","digest":"sha256:{}","size":456}}]}}"#,
        fake_hex(&format!("cfg {n}:{r}")),
        fake_hex(&format!("layer {n}:{r}")),
    )
}

/// `D(n, r)`: the digest of the manifest the fake serves.
fn d(n: &str, r: &str) -> String {
    manifest_digest(chart_manifest(n, r).as_bytes())
}

fn zeros() -> String {
    format!("sha256:{}", "0".repeat(64))
}

/// Serve `org/charts/{n}`: every tag's manifest (GET, verbatim tag) and the
/// tag list.
async fn mount_repo(s: &MockServer, n: &str, tags: &[&str]) {
    for t in tags {
        Mock::given(method("GET"))
            .and(path(format!("/v2/org/charts/{n}/manifests/{t}")))
            .respond_with(ResponseTemplate::new(200).set_body_string(chart_manifest(n, t)))
            .mount(s)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(format!("/v2/org/charts/{n}/tags/list")))
        .and(query_param("n", "1000"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": tags})))
        .mount(s)
        .await;
}

async fn server() -> MockServer {
    let s = MockServer::start().await;
    mount_repo(&s, "app", &APP_TAGS).await;
    mount_repo(&s, "lib", &["0.1.0"]).await;
    mount_repo(&s, "nostable", &["1.0.0-rc.1", "latest"]).await;
    mount_hostile(&s).await;
    s
}

/// §G.3 `hostile` (plan review L7): only `1.0.0` and `2.0.0` are strict
/// semver. The tag list names the hostile texts; manifests exist for the
/// strict tags and `v9.9.9` (what a lenient filter would pick).
async fn mount_hostile(s: &MockServer) {
    let tags = [
        "1.0.0",
        "2.0.0",
        "v9.9.9",
        "9.9.9 #c",
        "9.9.9\n- x",
        "10.0.0'",
        "${X}",
    ];
    mount_repo(s, "hostile", &["1.0.0", "2.0.0", "v9.9.9"]).await;
    Mock::given(method("GET"))
        .and(path("/v2/org/charts/hostile/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": tags})))
        .with_priority(1)
        .mount(s)
        .await;
}

fn ctx(s: &MockServer, update: UpdatePolicy) -> Ctx {
    let client = RegistryClient::new(
        Default::default(),
        HashMap::from([("ghcr.io".to_string(), s.uri())]),
    );
    Ctx::new(update, 0, ResolverEnv::default()).with_oci(Ok(client))
}

/// `oci::decide_chart` under the decision of `ctx`'s policy for a
/// gitlab-ci helm-oci reference (M-C.T13).
async fn decide_chart(ctx: &Ctx, c: &ChartRef, tag: Option<&str>) -> Result<ChartDecision, Skip> {
    let subject = Subject {
        plugin: "gitlab-ci",
        kind: "helm-oci",
        where_: Where::Literal,
        whose: None,
    };
    oci::decide_chart(ctx, c, tag, &ctx.policy().decide(&subject)).await
}

/// The chart `H/{n}` with an optional ref tag and digest.
fn chart(n: &str, tag: Option<&str>, digest: Option<&str>) -> ChartRef {
    let tag = tag.map(|t| format!(":{t}")).unwrap_or_default();
    let digest = digest.map(|d| format!("@{d}")).unwrap_or_default();
    ChartRef::parse(&format!("{H}/{n}{tag}{digest}")).unwrap()
}

fn pin(tag: Option<&str>, digest: String) -> ChartDecision {
    ChartDecision::Pin {
        tag: tag.map(str::to_string),
        digest,
        note: None,
    }
}

async fn requested_paths(s: &MockServer) -> Vec<String> {
    let reqs = s.received_requests().await.unwrap();
    reqs.iter().map(|r| r.url.path().to_string()).collect()
}

/// Lane A review L3: both pub chart decisions skip under `style = off`
/// (defence in depth for a caller that forgets the D208 early check), with
/// no registry request.
#[tokio::test]
async fn decide_chart_off_skips_without_request() {
    let s = server().await;
    let d = Decision {
        style: Style::Off,
        update: update(true),
        rule: "pin.rules[0] in repo".into(),
    };
    let ctx = ctx(&s, update(true));
    let want = Ok(ChartDecision::Skip(Skip::new(
        ReasonClass::Off,
        "pinning off by pin.rules[0] in repo",
    )));
    for tag in [Some("1.0.0"), None] {
        let c = chart("app", tag, None);
        assert_eq!(oci::decide_chart(&ctx, &c, tag, &d).await, want, "{tag:?}");
        assert_eq!(
            oci::decide_chart_pin(&ctx, &c, tag, &d).await,
            want,
            "{tag:?}"
        );
    }
    assert_eq!(requested_paths(&s).await, Vec::<String>::new());
}

#[tokio::test]
async fn exact_tag_pins() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.0.0"),
    )
    .await;
    assert_eq!(got, Ok(pin(None, d("app", "1.0.0"))));
}

#[tokio::test]
async fn current_digest_is_current() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&d("app", "1.0.0")));
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.0.0"),
    )
    .await;
    assert_eq!(got, Ok(ChartDecision::Current));
}

/// A digest that is not the tag's current manifest is a moved tag: re-pin
/// (from T23 with the moved-tag note).
#[tokio::test]
async fn stale_digest_repins() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.0.0"),
    )
    .await;
    assert_eq!(got, Ok(moved_repin("app", "1.0.0", WARN, Notice::Warn)));
}

#[tokio::test]
async fn digest_only_is_current_without_request() {
    let s = server().await;
    let c = chart("lib", None, Some(&zeros()));
    let got = decide_chart(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &c, None).await;
    assert_eq!(got, Ok(ChartDecision::Current));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn tagless_pins_highest_stable() {
    let s = server().await;
    let c = chart("app", None, None);
    let got = decide_chart(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &c, None).await;
    assert_eq!(got, Ok(pin(Some("2.0.0"), d("app", "2.0.0"))));
}

#[tokio::test]
async fn tagless_without_stable_is_unresolved() {
    let s = server().await;
    let c = chart("nostable", None, None);
    let got = decide_chart(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &c, None).await;
    assert_eq!(
        got,
        Err(Skip::new(
            ReasonClass::Error,
            "no stable version of org/charts/nostable in the tag list"
        ))
    );
}

/// A `+` version is requested as the `_` tag (Helm's tag mapping).
#[tokio::test]
async fn build_metadata_tag_is_requested_with_underscore() {
    let s = server().await;
    let c = chart("app", Some("1.1.1_build.5"), None);
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.1.1_build.5"),
    )
    .await;
    assert_eq!(got, Ok(pin(None, d("app", "1.1.1_build.5"))));
    assert!(
        requested_paths(&s)
            .await
            .contains(&"/v2/org/charts/app/manifests/1.1.1_build.5".to_string())
    );
}

#[tokio::test]
async fn not_found_is_the_inner_text() {
    let s = server().await;
    let c = chart("app", Some("9.9.9"), None);
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("9.9.9"),
    )
    .await;
    assert_eq!(
        got,
        Err(Skip::new(
            ReasonClass::Error,
            "org/charts/app:9.9.9 not found"
        ))
    );
}

#[tokio::test]
async fn tag_list_error_is_prefixed() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/org/charts/app/tags/list"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&s)
        .await;
    let c = chart("app", None, None);
    let err = decide_chart(&ctx(&s, pin_core::run::UpdatePolicy::for_tests()), &c, None)
        .await
        .unwrap_err();
    assert!(err.text.starts_with("tag list: "), "{err:?}");
    assert_eq!(err.class, ReasonClass::Error);
}

#[tokio::test]
async fn update_off_never_lists_tags() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.0.0"),
    )
    .await;
    assert_eq!(got, Ok(pin(None, d("app", "1.0.0"))));
    let paths = requested_paths(&s).await;
    assert!(
        paths.iter().all(|p| !p.ends_with("/tags/list")),
        "{paths:?}"
    );
}

// ---- update branch (T8) ----

fn update(allow_major: bool) -> UpdatePolicy {
    UpdatePolicy {
        enabled: true,
        allow_major,
        ..UpdatePolicy::for_tests()
    }
}

fn aged(unknown: AgePolicy) -> UpdatePolicy {
    UpdatePolicy {
        min_age_days: 14,
        unknown_age: unknown,
        ..update(false)
    }
}

fn bump(n: &str, version: &str) -> ChartDecision {
    ChartDecision::Update {
        version: version.to_string(),
        digest: d(n, version),
        note: None,
    }
}

fn is_n_n_n(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// P11 (plan review L7): server text reaches a file only as `N.N.N` from
/// `stable_versions` or as a digest computed locally from the served body.
/// `resolved` = the OCI tag the caller asked for (the digest of a `Pin`
/// without a tag).
fn assert_written(n: &str, resolved: Option<&str>, got: &ChartDecision) {
    match got {
        ChartDecision::Pin { tag, digest, .. } => {
            if let Some(t) = tag {
                assert!(is_n_n_n(t), "{t}");
            }
            let served = tag.as_deref().or(resolved).expect("a pin names its tag");
            assert_eq!(*digest, d(n, served));
        }
        ChartDecision::Update {
            version, digest, ..
        } => {
            assert!(is_n_n_n(version), "{version}");
            assert_eq!(*digest, d(n, version));
        }
        ChartDecision::Current | ChartDecision::Skip(_) => {}
    }
}

/// §G.3 update table: (cur tag, allow_major, expected: `Some(version)` =
/// update, `None` = pin), and whether the tag list is requested.
#[tokio::test]
async fn update_table() {
    let rows: [(&str, bool, Option<&str>, bool); 14] = [
        ("0.9.0", false, None, true),
        ("0.9.0", true, Some("2.0.0"), true),
        ("1.0.0", false, Some("1.2.0"), true),
        ("1.1.0", false, Some("1.2.0"), true),
        ("1.2.0", false, None, true),
        ("1.2.0", true, Some("2.0.0"), true),
        ("2.0.0", false, None, true),
        ("2.0.0", true, None, true),
        ("1.3.0-rc.1", false, None, true),
        ("1.3.0-rc.1", true, None, true),
        ("1.1.1_build.5", false, None, false),
        ("1.1.1_build.5", true, None, false),
        ("latest", false, None, false),
        ("latest", true, None, false),
    ];
    for (cur, allow_major, want, lists) in rows {
        let s = server().await;
        let c = chart("app", Some(cur), None);
        let got = decide_chart(&ctx(&s, update(allow_major)), &c, Some(cur)).await;
        let expected = match want {
            Some(v) => bump("app", v),
            None => pin(None, d("app", cur)),
        };
        assert_eq!(got, Ok(expected), "{cur} allow_major={allow_major}");
        assert_written("app", Some(cur), got.as_ref().unwrap());
        let listed = requested_paths(&s)
            .await
            .iter()
            .any(|p| p.ends_with("/tags/list"));
        assert_eq!(listed, lists, "{cur}: tag list requested");
    }
}

/// P6: the decision is `pick_latest_stable` over `stable_versions(
/// chart_versions(tags))`, derived from `ver::docker` and the T3 functions.
#[tokio::test]
async fn update_matches_pick_latest_stable() {
    let all: Vec<String> = APP_TAGS.iter().map(|t| t.to_string()).collect();
    let cands = stable_versions(&chart_versions(&all));
    for tag in APP_TAGS {
        for allow_major in [false, true] {
            let cur = version_of(tag);
            let expected = match docker::parse(&cur) {
                None => pin(None, d("app", tag)),
                Some(_) => match docker::pick_latest_stable(&cur, &cands, allow_major) {
                    Some(p) if p != cur => bump("app", &p),
                    _ => pin(None, d("app", tag)),
                },
            };
            let s = server().await;
            let c = chart("app", Some(tag), None);
            let got = decide_chart(&ctx(&s, update(allow_major)), &c, Some(tag)).await;
            assert_eq!(got, Ok(expected), "{tag} allow_major={allow_major}");
        }
    }
}

/// D94: a pinned chart is bumped too (images never are).
#[tokio::test]
async fn update_bumps_a_pinned_chart() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&d("app", "1.0.0")));
    let got = decide_chart(&ctx(&s, update(false)), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(bump("app", "1.2.0")));
}

/// No timestamps for charts: `pin.release-age-unknown = block` skips the bump.
#[tokio::test]
async fn update_age_unknown_block_skips() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(&ctx(&s, aged(AgePolicy::Block)), &c, Some("1.0.0")).await;
    assert_eq!(
        got,
        Ok(ChartDecision::Skip(Skip::new(
            ReasonClass::Policy,
            "release age unknown (ghcr.io; pin.release-age-unknown = block)",
        )))
    );
}

#[tokio::test]
async fn update_age_unknown_allow_updates() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(&ctx(&s, aged(AgePolicy::Allow)), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(bump("app", "1.2.0")));
}

#[tokio::test]
async fn update_no_newer_repins() {
    let s = server().await;
    let c = chart("lib", Some("0.1.0"), None);
    let got = decide_chart(&ctx(&s, update(false)), &c, Some("0.1.0")).await;
    assert_eq!(got, Ok(pin(None, d("lib", "0.1.0"))));
}

#[tokio::test]
async fn update_build_metadata_current_is_not_bumped() {
    let s = server().await;
    let c = chart("app", Some("1.1.1_build.5"), None);
    let got = decide_chart(&ctx(&s, update(true)), &c, Some("1.1.1_build.5")).await;
    assert_eq!(got, Ok(pin(None, d("app", "1.1.1_build.5"))));
    let paths = requested_paths(&s).await;
    assert!(
        paths.iter().all(|p| !p.ends_with("/tags/list")),
        "{paths:?}"
    );
}

/// A stale pinned digest is a moved tag: an age block never hides it (plan
/// review M1, M4b-3 D82) - the re-pin happens, not the age skip.
#[tokio::test]
async fn update_age_blocked_stale_digest_repins() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let got = decide_chart(&ctx(&s, aged(AgePolicy::Block)), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(moved_repin("app", "1.0.0", WARN, Notice::Warn)));
}

/// L7: a hostile tag list never reaches a file except as a strict `N.N.N`.
#[tokio::test]
async fn hostile_tags_never_written() {
    let s = server().await;
    let tagless = chart("hostile", None, None);
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &tagless,
        None,
    )
    .await;
    assert_eq!(got, Ok(pin(Some("2.0.0"), d("hostile", "2.0.0"))));
    assert_written("hostile", None, got.as_ref().unwrap());

    let c = chart("hostile", Some("1.0.0"), None);
    let got = decide_chart(&ctx(&s, update(true)), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(bump("hostile", "2.0.0")));
    assert_written("hostile", Some("1.0.0"), got.as_ref().unwrap());
}

/// L1 (review M7): a tag that is not a tag (`/`, `?`, `..`, space, empty)
/// is refused before any request, memo or pin: it never reaches the path.
#[tokio::test]
async fn invalid_tag_is_refused_without_a_request() {
    let s = server().await;
    let c = chart("app", None, None);
    for t in [
        "1.0.0/../../hostile/manifests/1.0.0",
        "1.0.0?x=1",
        "..",
        "1 0",
        "",
    ] {
        let got = decide_chart(
            &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
            &c,
            Some(t),
        )
        .await;
        assert_eq!(
            got,
            Err(Skip::new(
                ReasonClass::Error,
                format!("invalid chart tag {t:?}")
            )),
            "{t:?} must be refused"
        );
    }
    assert!(requested_paths(&s).await.is_empty());
}

// --- T23: the M4b-3 moved-tag guard for charts (component model, D82) ---

fn moved(spec: MovedSpec) -> MovedPolicy {
    MovedPolicy::compile(spec).unwrap()
}

fn blocking() -> MovedSpec {
    MovedSpec {
        image_exact: MoveAction::Block,
        ..MovedSpec::for_tests()
    }
}

/// `tag moved: {v} was sha256:000000000000, now {short D(n, tag)}`.
fn moved_head(n: &str, tag: &str) -> String {
    format!(
        "tag moved: {} was sha256:000000000000, now {}",
        version_of(tag),
        short_id(&d(n, tag))
    )
}

fn moved_block(n: &str, tag: &str) -> Result<ChartDecision, Skip> {
    Err(Skip::new(
        ReasonClass::Moved,
        format!(
            "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
            moved_head(n, tag)
        ),
    ))
}

/// The re-pin of a moved `n:tag` with `; re-pinned ({src})`.
fn moved_repin(n: &str, tag: &str, src: &str, notice: Notice) -> ChartDecision {
    ChartDecision::Pin {
        tag: None,
        digest: d(n, tag),
        note: Some((format!("{}; re-pinned ({src})", moved_head(n, tag)), notice)),
    }
}

fn moved_bump(n: &str, from: &str, to: &str) -> ChartDecision {
    ChartDecision::Update {
        version: to.to_string(),
        digest: d(n, to),
        note: Some((
            format!("{}; updated to {to}", moved_head(n, from)),
            Notice::Warn,
        )),
    }
}

const WARN: &str = "moved-tags.image-exact = warn";

#[tokio::test]
async fn moved_chart_tag_warns_by_default() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.0.0"),
    )
    .await;
    assert_eq!(got, Ok(moved_repin("app", "1.0.0", WARN, Notice::Warn)));
}

#[tokio::test]
async fn moved_chart_tag_blocks_when_configured() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_moved(moved(blocking()));
    let got = decide_chart(&ctx, &c, Some("1.0.0")).await;
    assert_eq!(got, moved_block("app", "1.0.0"));
}

#[tokio::test]
async fn update_away_from_moved_chart_warns() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let got = decide_chart(&ctx(&s, update(false)), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(moved_bump("app", "1.0.0", "1.2.0")));
}

/// D82 as amended: a bump away from a moved tag whose action is block is
/// blocked too.
#[tokio::test]
async fn update_away_from_moved_chart_blocks() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let ctx = ctx(&s, update(false)).with_moved(moved(blocking()));
    let got = decide_chart(&ctx, &c, Some("1.0.0")).await;
    assert_eq!(got, moved_block("app", "1.0.0"));
}

#[tokio::test]
async fn update_away_from_moved_chart_accept_moved() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let spec = MovedSpec {
        accept: true,
        ..blocking()
    };
    let ctx = ctx(&s, update(false)).with_moved(moved(spec));
    let got = decide_chart(&ctx, &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(moved_bump("app", "1.0.0", "1.2.0")));
}

/// An age block never hides a moved tag: the move's verdict, never
/// `Skip("release age unknown …")`.
#[tokio::test]
async fn age_blocked_moved_chart_gets_verdict() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let warn = ctx(&s, aged(AgePolicy::Block));
    let got = decide_chart(&warn, &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(moved_repin("app", "1.0.0", WARN, Notice::Warn)));
    let block = ctx(&s, aged(AgePolicy::Block)).with_moved(moved(blocking()));
    let got = decide_chart(&block, &c, Some("1.0.0")).await;
    assert_eq!(got, moved_block("app", "1.0.0"));
}

/// The class comes from the version core before `+`: `1.1.1+build.5` is
/// exact, not floating.
#[tokio::test]
async fn moved_build_metadata_chart_is_exact() {
    let s = server().await;
    let c = chart("app", Some("1.1.1_build.5"), Some(&zeros()));
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("1.1.1_build.5"),
    )
    .await;
    assert_eq!(
        got,
        Ok(moved_repin("app", "1.1.1_build.5", WARN, Notice::Warn))
    );
}

/// Rules match the canonical reference `oci://{host}/{repo}:{version}`.
#[tokio::test]
async fn moved_chart_rule_matches_the_canonical_ref() {
    let s = server().await;
    let spec = MovedSpec {
        rules: vec![RuleSpec {
            pattern: r"^oci://ghcr\.io/org/charts/app:".to_string(),
            action: MoveAction::Block,
        }],
        ..MovedSpec::for_tests()
    };
    let ctx = ctx(&s, pin_core::run::UpdatePolicy::for_tests()).with_moved(moved(spec));
    let app = chart("app", Some("1.0.0"), Some(&zeros()));
    assert_eq!(
        decide_chart(&ctx, &app, Some("1.0.0")).await,
        moved_block("app", "1.0.0")
    );
    let lib = chart("lib", Some("0.1.0"), Some(&zeros()));
    assert_eq!(
        decide_chart(&ctx, &lib, Some("0.1.0")).await,
        Ok(moved_repin("lib", "0.1.0", WARN, Notice::Warn))
    );
}

#[tokio::test]
async fn floating_chart_tag_is_quiet() {
    let s = server().await;
    let c = chart("app", Some("latest"), Some(&zeros()));
    let got = decide_chart(
        &ctx(&s, pin_core::run::UpdatePolicy::for_tests()),
        &c,
        Some("latest"),
    )
    .await;
    assert_eq!(
        got,
        Ok(moved_repin(
            "app",
            "latest",
            "moved-tags.floating = quiet",
            Notice::Quiet
        ))
    );
}

fn skip_class(d: Result<ChartDecision, Skip>) -> ReasonClass {
    match d {
        Ok(ChartDecision::Skip(s)) | Err(s) => s.class,
        other => panic!("not a skip: {other:?}"),
    }
}

/// VD56 / §D.2 C1–C4: each chart skip carries its class.
#[tokio::test]
async fn chart_reason_classes() {
    let s = server().await;
    // C1: `style = off` → off (no request).
    let off = Decision {
        style: Style::Off,
        update: update(true),
        rule: "pin.rules[0] in repo".into(),
    };
    let c = chart("app", Some("1.0.0"), None);
    let got = oci::decide_chart(&ctx(&s, update(true)), &c, Some("1.0.0"), &off).await;
    assert_eq!(skip_class(got), ReasonClass::Off);
    // C4: a registry 404 on the chart digest → error.
    let got = decide_chart(
        &ctx(&s, UpdatePolicy::for_tests()),
        &chart("app", Some("9.9.9"), None),
        Some("9.9.9"),
    )
    .await;
    assert_eq!(skip_class(got), ReasonClass::Error);
    // C3: release age unknown under `block` → policy.
    let got = decide_chart(&ctx(&s, aged(AgePolicy::Block)), &c, Some("1.0.0")).await;
    assert_eq!(skip_class(got), ReasonClass::Policy);
    // C5: a blocked moved chart tag → moved.
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let ctx = ctx(&s, UpdatePolicy::for_tests()).with_moved(moved(blocking()));
    let got = decide_chart(&ctx, &c, Some("1.0.0")).await;
    assert_eq!(skip_class(got), ReasonClass::Moved);
}

// --- M8b: version ranges ---

async fn decide_range(s: &MockServer, n: &str, text: &str) -> Result<(String, String), Skip> {
    let range = Constraint::parse(text).unwrap();
    let ctx = ctx(s, UpdatePolicy::for_tests());
    oci::decide_chart_range(&ctx, &chart(n, None, None), &range).await
}

fn picked(version: &str, digest: String) -> Result<(String, String), Skip> {
    Ok((version.to_string(), digest))
}

/// Spec §14.1: a registry lists tags lexically, the pick is by version.
#[tokio::test]
async fn range_picks_highest_match_and_its_digest() {
    let s = MockServer::start().await;
    mount_repo(&s, "app", &["1.10.0", "1.2.0", "1.9.0"]).await;
    let got = decide_range(&s, "app", "^1").await;
    assert_eq!(got, picked("1.10.0", d("app", "1.10.0")));
    // neither the first nor the last listed match
    let got = decide_range(&s, "app", "<1.10").await;
    assert_eq!(got, picked("1.9.0", d("app", "1.9.0")));
}

#[tokio::test]
async fn range_with_build_metadata_requests_underscore() {
    let s = MockServer::start().await;
    mount_repo(&s, "app", &["1.2.0", "1.2.7_b1"]).await;
    let got = decide_range(&s, "app", "~1.2").await;
    assert_eq!(got, picked("1.2.7+b1", d("app", "1.2.7_b1")));
    let paths = requested_paths(&s).await;
    assert!(paths.contains(&"/v2/org/charts/app/manifests/1.2.7_b1".to_string()));
}

#[tokio::test]
async fn range_without_match_is_unresolved() {
    let s = server().await;
    let got = decide_range(&s, "app", "~9").await;
    assert_eq!(
        got,
        Err(Skip::new(
            ReasonClass::Error,
            "no version of org/charts/app matches ~9"
        ))
    );
    assert_eq!(requested_paths(&s).await, ["/v2/org/charts/app/tags/list"]);
}

#[tokio::test]
async fn range_tag_list_error_is_prefixed() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/org/charts/app/tags/list"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&s)
        .await;
    let err = decide_range(&s, "app", "^1").await.unwrap_err();
    assert!(err.text.starts_with("tag list: "), "{err:?}");
    assert_eq!(err.class, ReasonClass::Error);
}

/// Only Helm's `Tags()` view counts: strict semver.
#[tokio::test]
async fn range_ignores_non_semver_tags() {
    let s = MockServer::start().await;
    mount_repo(
        &s,
        "app",
        &["1.0.0", "v1.9.0", "1.5", "latest", "1.3.0-rc.1"],
    )
    .await;
    let got = decide_range(&s, "app", "^1").await;
    assert_eq!(got, picked("1.0.0", d("app", "1.0.0")));
}

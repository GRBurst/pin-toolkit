//! `oci::decide_chart` (M7, C5): the Helm chart decision in core, reached
//! only through the `Ctx` entry points (D38). Fake chart repos of plan §G.3
//! on a wiremock registry.

use std::collections::HashMap;

use pin_core::oci::{ChartDecision, ChartRef, RegistryClient, decide_chart, manifest_digest};
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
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
    s
}

fn ctx(s: &MockServer, update: UpdatePolicy) -> Ctx {
    let client = RegistryClient::new(
        Default::default(),
        HashMap::from([("ghcr.io".to_string(), s.uri())]),
    );
    Ctx::new(update, 0, ResolverEnv::default()).with_oci(Ok(client))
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

#[tokio::test]
async fn exact_tag_pins() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(pin(None, d("app", "1.0.0"))));
}

#[tokio::test]
async fn current_digest_is_current() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&d("app", "1.0.0")));
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(ChartDecision::Current));
}

/// A digest that is not the tag's current manifest is a moved tag: re-pin.
#[tokio::test]
async fn stale_digest_repins() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), Some(&zeros()));
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(pin(None, d("app", "1.0.0"))));
}

#[tokio::test]
async fn digest_only_is_current_without_request() {
    let s = server().await;
    let c = chart("lib", None, Some(&zeros()));
    let got = decide_chart(&ctx(&s, Default::default()), &c, None).await;
    assert_eq!(got, Ok(ChartDecision::Current));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn tagless_pins_highest_stable() {
    let s = server().await;
    let c = chart("app", None, None);
    let got = decide_chart(&ctx(&s, Default::default()), &c, None).await;
    assert_eq!(got, Ok(pin(Some("2.0.0"), d("app", "2.0.0"))));
}

#[tokio::test]
async fn tagless_without_stable_is_unresolved() {
    let s = server().await;
    let c = chart("nostable", None, None);
    let got = decide_chart(&ctx(&s, Default::default()), &c, None).await;
    assert_eq!(
        got,
        Err("no stable version of org/charts/nostable in the tag list".to_string())
    );
}

/// A `+` version is requested as the `_` tag (Helm's tag mapping).
#[tokio::test]
async fn build_metadata_tag_is_requested_with_underscore() {
    let s = server().await;
    let c = chart("app", Some("1.1.1_build.5"), None);
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("1.1.1_build.5")).await;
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
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("9.9.9")).await;
    assert_eq!(got, Err("org/charts/app:9.9.9 not found".to_string()));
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
    let err = decide_chart(&ctx(&s, Default::default()), &c, None)
        .await
        .unwrap_err();
    assert!(err.starts_with("tag list: "), "{err}");
}

#[tokio::test]
async fn update_off_never_lists_tags() {
    let s = server().await;
    let c = chart("app", Some("1.0.0"), None);
    let got = decide_chart(&ctx(&s, Default::default()), &c, Some("1.0.0")).await;
    assert_eq!(got, Ok(pin(None, d("app", "1.0.0"))));
    let paths = requested_paths(&s).await;
    assert!(
        paths.iter().all(|p| !p.ends_with("/tags/list")),
        "{paths:?}"
    );
}

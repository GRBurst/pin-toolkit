//! Per-run resolver memo in `Ctx` (spec §6.7, D19): one request per key
//! within a run, errors cached, concurrent identical lookups coalesced.
//! Responses are delayed so the concurrent calls overlap; the mocks'
//! `expect(n)` is verified when the server drops.

use std::collections::HashMap;
use std::time::Duration;

use pin_core::gitlab::GitLabClient;
use pin_core::oci::registry::{Creds, RegError, RegistryClient};
use pin_core::oci::{ChartRef, ImageRef, manifest_digest};
use pin_core::run::{Ctx, ResolverEnv};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
const DELAY: Duration = Duration::from_millis(100);

fn oci_ctx(server: &MockServer) -> Ctx {
    let client = RegistryClient::new(
        Creds::none(),
        HashMap::from([("docker.io".to_string(), server.uri())]),
    );
    Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_oci(Ok(client))
}

async fn mount_digest(server: &MockServer, tag: &str, code: u16, digest: &str) {
    Mock::given(method("HEAD"))
        .and(path(format!("/v2/library/alpine/manifests/{tag}")))
        .respond_with(
            ResponseTemplate::new(code)
                .insert_header("docker-content-digest", digest)
                .set_delay(DELAY),
        )
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn concurrent_digest_lookups_are_one_request() {
    let server = MockServer::start().await;
    mount_digest(&server, "3.20", 200, DIGEST).await;
    let ctx = oci_ctx(&server);
    let r = ImageRef::parse("alpine:3.20").unwrap();
    let (a, b) = tokio::join!(ctx.oci_digest(&r), ctx.oci_digest(&r));
    assert_eq!(a, Ok(DIGEST.to_string()));
    assert_eq!(b, Ok(DIGEST.to_string()));
}

#[tokio::test]
async fn failed_lookups_are_cached() {
    let server = MockServer::start().await;
    mount_digest(&server, "3.20", 404, DIGEST).await;
    let ctx = oci_ctx(&server);
    let r = ImageRef::parse("alpine:3.20").unwrap();
    let (a, b) = tokio::join!(ctx.oci_digest(&r), ctx.oci_digest(&r));
    let c = ctx.oci_digest(&r).await;
    assert!(a.is_err(), "{a:?}");
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[tokio::test]
async fn concurrent_gitlab_lookups_are_one_request() {
    let server = MockServer::start().await;
    for tag in ["v1", "v2"] {
        Mock::given(method("GET"))
            .and(path(format!("/projects/g%2Fp/repository/tags/{tag}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"commit": {"id": SHA}}))
                    .set_delay(DELAY),
            )
            .expect(1)
            .mount(&server)
            .await;
    }
    let client = GitLabClient::new(server.uri(), None, false);
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.com", Ok(client));
    let (a, b) = tokio::join!(
        ctx.gitlab_resolve(Some("gitlab.com"), "g/p", "v1"),
        ctx.gitlab_resolve(Some("gitlab.com"), "g/p", "v1")
    );
    assert_eq!(a, Ok(SHA.to_string()));
    assert_eq!(b, Ok(SHA.to_string()));
    assert_eq!(
        ctx.gitlab_resolve(Some("gitlab.com"), "g/p", "v2").await,
        Ok(SHA.to_string())
    );
}

/// Characterisation: different tags are different keys.
#[tokio::test]
async fn distinct_keys_are_not_shared() {
    let server = MockServer::start().await;
    mount_digest(&server, "3.20", 200, DIGEST).await;
    mount_digest(&server, "3.21", 200, OTHER).await;
    let ctx = oci_ctx(&server);
    let a = ImageRef::parse("alpine:3.20").unwrap();
    let b = ImageRef::parse("alpine:3.21").unwrap();
    let (da, db) = tokio::join!(ctx.oci_digest(&a), ctx.oci_digest(&b));
    assert_eq!(da, Ok(DIGEST.to_string()));
    assert_eq!(db, Ok(OTHER.to_string()));
}

/// Review M1: one repo path on two hosts is two keys with two answers (no
/// cache below the memo shares them); each is fetched once per run.
#[tokio::test]
async fn same_repo_on_two_hosts_is_two_lookups() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for (server, tags) in [(&a, ["1.0", "1.1"]), (&b, ["2.0", "2.1"])] {
        Mock::given(method("GET"))
            .and(path("/v2/org/app/tags/list"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": tags })),
            )
            .expect(1)
            .mount(server)
            .await;
    }
    let client = RegistryClient::new(
        Creds::none(),
        HashMap::from([
            ("a.example".to_string(), a.uri()),
            ("b.example".to_string(), b.uri()),
        ]),
    );
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_oci(Ok(client));
    let ra = ImageRef::parse("a.example/org/app:1.0").unwrap();
    let rb = ImageRef::parse("b.example/org/app:2.0").unwrap();
    let tags = |t: [&str; 2]| Ok(t.map(str::to_string).to_vec());
    assert_eq!(ctx.oci_tags(&ra).await, tags(["1.0", "1.1"]));
    assert_eq!(ctx.oci_tags(&rb).await, tags(["2.0", "2.1"]));
    assert_eq!(ctx.oci_tags(&ra).await, tags(["1.0", "1.1"]));
    a.verify().await;
    b.verify().await;
}

/// Implementer deviation (3), M5d review-1 L2: `None` means the primary
/// host, so `None` and the primary's name share one lookup.
#[tokio::test]
async fn primary_host_none_and_name_share_one_lookup() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/projects/g%2Fp/repository/tags/v1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"commit": {"id": SHA}}))
                .set_delay(DELAY),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = GitLabClient::new(server.uri(), None, false);
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_gitlab("gitlab.com", Ok(client));
    let (a, b) = tokio::join!(
        ctx.gitlab_resolve(None, "g/p", "v1"),
        ctx.gitlab_resolve(Some("gitlab.com"), "g/p", "v1")
    );
    assert_eq!(a, Ok(SHA.to_string()));
    assert_eq!(b, Ok(SHA.to_string()));
    server.verify().await;
}

// ---- oci_chart_digest (M7, C5): GET + helm config check, own memo ----

const HELM_MANIFEST: &str = r#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{"mediaType":"application/vnd.cncf.helm.config.v1+json","digest":"sha256:1111111111111111111111111111111111111111111111111111111111111111","size":123},"layers":[]}"#;

fn chart_ctx(server: &MockServer) -> Ctx {
    let client = RegistryClient::new(
        Creds::none(),
        HashMap::from([("ghcr.io".to_string(), server.uri())]),
    );
    Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    )
    .with_oci(Ok(client))
}

fn chart() -> ChartRef {
    ChartRef::parse("oci://ghcr.io/org/charts/app").unwrap()
}

/// A delayed chart manifest `GET` that must be requested exactly once.
async fn mount_chart(server: &MockServer, tag: &str, code: u16, body: &str) {
    Mock::given(method("GET"))
        .and(path(format!("/v2/org/charts/app/manifests/{tag}")))
        .respond_with(
            ResponseTemplate::new(code)
                .set_body_string(body)
                .set_delay(DELAY),
        )
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn oci_chart_digest_memoised_per_tag() {
    let server = MockServer::start().await;
    mount_chart(&server, "1.0.0", 200, HELM_MANIFEST).await;
    mount_chart(&server, "1.1.0", 200, HELM_MANIFEST).await;
    let ctx = chart_ctx(&server);
    let c = chart();
    let want = Ok(manifest_digest(HELM_MANIFEST.as_bytes()));
    let (a, b) = tokio::join!(
        ctx.oci_chart_digest(&c, "1.0.0"),
        ctx.oci_chart_digest(&c, "1.0.0")
    );
    assert_eq!(a, want);
    assert_eq!(b, want);
    assert_eq!(ctx.oci_chart_digest(&c, "1.1.0").await, want);
}

#[tokio::test]
async fn oci_chart_digest_error_cached() {
    let server = MockServer::start().await;
    mount_chart(&server, "9.9.9", 404, "").await;
    let ctx = chart_ctx(&server);
    let c = chart();
    let a = ctx.oci_chart_digest(&c, "9.9.9").await;
    let b = ctx.oci_chart_digest(&c, "9.9.9").await;
    assert_eq!(
        a,
        Err(RegError::Unresolved(
            "org/charts/app:9.9.9 not found".to_string()
        ))
    );
    assert_eq!(a, b);
}

/// The image memo for the same `(host, repo, tag)` does not answer a chart
/// call: one HEAD (image) and one GET (chart).
#[tokio::test]
async fn oci_chart_digest_separate_from_image_digest() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/org/charts/app/manifests/1.0.0"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&server)
        .await;
    mount_chart(&server, "1.0.0", 200, HELM_MANIFEST).await;
    let ctx = chart_ctx(&server);
    let image = ImageRef::parse("ghcr.io/org/charts/app:1.0.0").unwrap();
    assert_eq!(ctx.oci_digest(&image).await, Ok(DIGEST.to_string()));
    assert_eq!(
        ctx.oci_chart_digest(&chart(), "1.0.0").await,
        Ok(manifest_digest(HELM_MANIFEST.as_bytes()))
    );
}

//! D64 (M3a-2, M3b): 429/503 retry with FakeClock-recorded waits (no real
//! sleep), the per-host cooldown, and the debug lines.

use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use pin_core::net::{FakeClock, NetConfig, RetryPolicy};
use pin_core::oci::image_ref::ImageRef;
use pin_core::oci::registry::{Creds, HostCreds, RegistryClient};
use wiremock::matchers::{basic_auth, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MANIFEST: &str = "/v2/library/alpine/manifests/3.20";
/// 1994-11-06T08:49:37Z = `Sun, 06 Nov 1994 08:49:37 GMT`.
const T: u64 = 784_111_777;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn s(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn fake() -> Arc<FakeClock> {
    FakeClock::new(UNIX_EPOCH + s(T))
}

fn net(clock: &Arc<FakeClock>) -> NetConfig {
    NetConfig {
        clock: clock.clone(),
        ..NetConfig::default()
    }
}

fn client(server: &MockServer, cfg: NetConfig) -> RegistryClient {
    RegistryClient::new(
        Creds::none(),
        std::collections::HashMap::from([("docker.io".to_string(), server.uri())]),
    )
    .with_net(cfg)
}

fn alpine() -> ImageRef {
    ImageRef::parse("alpine:3.20").unwrap()
}

/// `n` responses of `first` on the manifest HEAD, then 200 with a digest.
async fn manifest_then_200(server: &MockServer, first: ResponseTemplate, n: u64) {
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(first)
        .up_to_n_times(n)
        .expect(n)
        .mount(server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(server)
        .await;
}

/// No test may sleep for real.
fn fast(start: Instant) {
    assert!(start.elapsed() < s(1), "took {:?}", start.elapsed());
}

#[tokio::test]
async fn retry_429_then_200_registry() {
    let start = Instant::now();
    let server = MockServer::start().await;
    manifest_then_200(&server, ResponseTemplate::new(429), 1).await;
    let clock = fake();
    assert_eq!(
        client(&server, net(&clock))
            .digest(&alpine())
            .await
            .unwrap(),
        DIGEST
    );
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

#[tokio::test]
async fn retry_after_seconds_honoured() {
    let start = Instant::now();
    let server = MockServer::start().await;
    manifest_then_200(
        &server,
        ResponseTemplate::new(429).insert_header("retry-after", "2"),
        1,
    )
    .await;
    let clock = fake();
    assert_eq!(
        client(&server, net(&clock))
            .digest(&alpine())
            .await
            .unwrap(),
        DIGEST
    );
    assert_eq!(clock.slept(), vec![s(2)]);
    fast(start);
}

#[tokio::test]
async fn retry_after_http_date_honoured() {
    let start = Instant::now();
    let server = MockServer::start().await;
    manifest_then_200(
        &server,
        ResponseTemplate::new(429).insert_header("retry-after", "Sun, 06 Nov 1994 08:49:40 GMT"),
        1,
    )
    .await;
    let clock = fake();
    assert_eq!(
        client(&server, net(&clock))
            .digest(&alpine())
            .await
            .unwrap(),
        DIGEST
    );
    assert_eq!(clock.slept(), vec![s(3)]);
    fast(start);
}

#[tokio::test]
async fn retry_503_then_200() {
    let start = Instant::now();
    let server = MockServer::start().await;
    manifest_then_200(&server, ResponseTemplate::new(503), 1).await;
    let clock = fake();
    assert_eq!(
        client(&server, net(&clock))
            .digest(&alpine())
            .await
            .unwrap(),
        DIGEST
    );
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

#[tokio::test]
async fn gives_up_after_4_attempts_with_existing_text() {
    let start = Instant::now();
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429))
        .expect(4)
        .mount(&server)
        .await;
    let clock = fake();
    let err = client(&server, net(&clock))
        .digest(&alpine())
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "network error: 429 Too Many Requests at /v2/library/alpine/manifests/3.20"
    );
    assert_eq!(clock.slept(), vec![ms(500), s(1), s(2)]);
    fast(start);
}

#[tokio::test]
async fn retry_after_over_cap_gives_up_at_once() {
    let start = Instant::now();
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "31"))
        .expect(1)
        .mount(&server)
        .await;
    let clock = fake();
    let err = client(&server, net(&clock))
        .digest(&alpine())
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "network error: 429 Too Many Requests at /v2/library/alpine/manifests/3.20"
    );
    assert!(clock.slept().is_empty(), "{:?}", clock.slept());
    fast(start);
}

#[tokio::test]
async fn budget_caps_total_wait() {
    let start = Instant::now();
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429))
        .expect(3)
        .mount(&server)
        .await;
    let clock = fake();
    let cfg = NetConfig {
        retry: RetryPolicy {
            budget: s(2),
            ..RetryPolicy::default()
        },
        ..net(&clock)
    };
    let err = client(&server, cfg).digest(&alpine()).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "network error: 429 Too Many Requests at /v2/library/alpine/manifests/3.20"
    );
    assert_eq!(clock.slept(), vec![ms(500), s(1)]);
    fast(start);
}

#[tokio::test]
async fn token_endpoint_retry_429() {
    let start = Instant::now();
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", "Bearer tok"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
                server.uri()
            ),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok"})))
        .expect(1)
        .mount(&server)
        .await;
    let clock = fake();
    assert_eq!(
        client(&server, net(&clock))
            .digest(&alpine())
            .await
            .unwrap(),
        DIGEST
    );
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

#[tokio::test]
async fn hub_api_retry_429_then_200() {
    let start = Instant::now();
    let server = MockServer::start().await;
    let tags = "/v2/repositories/library/alpine/tags";
    Mock::given(method("GET"))
        .and(path(tags))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(tags))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "next": null,
            "results": [{ "name": "3.20", "tag_last_pushed": "2020-01-01T00:00:00Z" }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let clock = fake();
    let c = RegistryClient::new(Creds::none(), std::collections::HashMap::new())
        .with_hub_base(&server.uri())
        .with_net(net(&clock));
    let m = c.tag_timestamps(&alpine()).await.unwrap();
    assert_eq!(m.get("3.20"), Some(&1_577_836_800));
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

/// JFrog-style Basic challenge: the credentialed retry gets 429, then 200.
#[tokio::test]
async fn basic_challenge_retry_429() {
    let start = Instant::now();
    let server = MockServer::start().await;
    let m = "/v2/docker-local/app/manifests/1";
    Mock::given(method("HEAD"))
        .and(path(m))
        .and(basic_auth("u", "p"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(m))
        .and(basic_auth("u", "p"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(m))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", r#"Basic realm="x""#),
        )
        .mount(&server)
        .await;
    let clock = fake();
    let creds = Creds::none().with_host(
        "jfrog.example",
        HostCreds::Basic {
            user: "u".to_string(),
            password: "p".to_string(),
        },
    );
    let c = RegistryClient::new(
        creds,
        std::collections::HashMap::from([("jfrog.example".to_string(), server.uri())]),
    )
    .with_net(net(&clock));
    let r = ImageRef::parse("jfrog.example/docker-local/app:1").unwrap();
    assert_eq!(c.digest(&r).await.unwrap(), DIGEST);
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

/// Guard: list_tags already sends through get_authed.
#[tokio::test]
async fn list_tags_retry_429() {
    let start = Instant::now();
    let server = MockServer::start().await;
    let tags = "/v2/library/alpine/tags/list";
    Mock::given(method("GET"))
        .and(path(tags))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(tags))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["1"]})))
        .expect(1)
        .mount(&server)
        .await;
    let clock = fake();
    let c = client(&server, net(&clock));
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["1"]);
    assert_eq!(clock.slept(), vec![ms(500)]);
    fast(start);
}

/// H5: sequential, so it is deterministic. A 429 + `Retry-After: 5` on
/// host H sets H's cooldown; the next request to H waits it out first,
/// another host:port does not.
#[tokio::test]
async fn cooldown_shared_per_host() {
    let start = Instant::now();
    let h = MockServer::start().await;
    let other = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "5"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&h)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(2)
        .mount(&h)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/v2/r/manifests/1"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&other)
        .await;
    let clock = fake();
    let c = RegistryClient::new(
        Creds::none(),
        std::collections::HashMap::from([
            ("docker.io".to_string(), h.uri()),
            ("other.example".to_string(), other.uri()),
        ]),
    )
    .with_net(net(&clock));
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    assert_eq!(clock.slept(), vec![s(5)]);
    clock.set_now(UNIX_EPOCH + s(T));
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    assert_eq!(clock.slept(), vec![s(5), s(5)], "B waits out H's cooldown");
    let r = ImageRef::parse("other.example/r:1").unwrap();
    assert_eq!(c.digest(&r).await.unwrap(), DIGEST);
    assert_eq!(
        clock.slept(),
        vec![s(5), s(5)],
        "another host does not wait"
    );
    fast(start);
}

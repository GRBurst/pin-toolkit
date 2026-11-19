//! D64 (M3a-2, M3b): 429/503 retry with FakeClock-recorded waits (no real
//! sleep), the per-host cooldown, and the debug lines.

use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use pin_core::net::{FakeClock, NetConfig, RetryPolicy, Trace};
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

/// Review L2: the cap is inclusive: `Retry-After: 30` is honoured (31
/// gives up, see retry_after_over_cap_gives_up_at_once).
#[tokio::test]
async fn retry_after_at_cap_honoured() {
    let start = Instant::now();
    let server = MockServer::start().await;
    manifest_then_200(
        &server,
        ResponseTemplate::new(429).insert_header("retry-after", "30"),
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
    assert_eq!(clock.slept(), vec![s(30)]);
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

/// O5/D111: `Net::send` applies `NetConfig::timeout` to every request: a
/// server that answers after 5 s fails the lookup after ≈ 20 ms (the 2 s
/// bound is the criterion; the client default is 30 s).
#[tokio::test]
async fn send_times_out_after_configured_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).set_delay(s(5)))
        .mount(&server)
        .await;
    let cfg = NetConfig {
        timeout: ms(20),
        retry: RetryPolicy {
            max_attempts: 1,
            ..RetryPolicy::default()
        },
        ..NetConfig::default()
    };
    let client = client(&server, cfg);
    let image = alpine();
    let err = tokio::time::timeout(s(2), client.digest(&image))
        .await
        .expect("the configured timeout was not applied")
        .unwrap_err();
    let text = err.to_string();
    assert!(text.starts_with("network error: "), "{text}");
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

/// Review L1: a give-up sets no cooldown, so a later request to the same
/// host is sent at once (Hub's `Retry-After: 3600` must not cost every
/// later lookup its wait budget).
#[tokio::test]
async fn give_up_sets_no_cooldown() {
    let start = Instant::now();
    // Over the Retry-After cap.
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "60"))
        .expect(2)
        .mount(&server)
        .await;
    let clock = fake();
    let c = client(&server, net(&clock));
    for _ in 0..2 {
        assert!(c.digest(&alpine()).await.is_err());
    }
    assert!(clock.slept().is_empty(), "{:?}", clock.slept());
    // After the last attempt.
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(429))
        .expect(8)
        .mount(&server)
        .await;
    let clock = fake();
    let c = client(&server, net(&clock));
    for _ in 0..2 {
        assert!(c.digest(&alpine()).await.is_err());
    }
    assert_eq!(
        clock.slept(),
        vec![ms(500), s(1), s(2), ms(500), s(1), s(2)]
    );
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

/// Review M4ab N5c: a 503 on the refresh-grant POST is retried with the
/// same form (the body is buffered), to the same URL.
#[tokio::test]
async fn refresh_post_retry_503_same_form() {
    use wiremock::matchers::body_string_contains;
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
    for (status, times) in [(503, Some(1)), (200, None)] {
        let mock = Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .and(body_string_contains("refresh_token=SECRET-VALUE-R"))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({"access_token": "tok"})),
            )
            .expect(1);
        let mock = match times {
            Some(n) => mock.up_to_n_times(n),
            None => mock,
        };
        mock.mount(&server).await;
    }
    let clock = fake();
    let creds = Creds::none().with_host(
        "docker.io",
        HostCreds::Refresh {
            token: "SECRET-VALUE-R".into(),
        },
    );
    let c = RegistryClient::new(
        creds,
        std::collections::HashMap::from([("docker.io".to_string(), server.uri())]),
    )
    .with_net(net(&clock));
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    let posts: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "POST")
        .collect();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0].url, posts[1].url);
    assert_eq!(posts[0].body, posts[1].body);
    assert_eq!(clock.slept().len(), 1);
    server.verify().await;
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

type Lines = Arc<std::sync::Mutex<Vec<String>>>;

/// A Trace that collects its lines in order.
fn collect() -> (Trace, Lines) {
    let lines: Lines = Arc::default();
    let sink = Arc::clone(&lines);
    (
        Trace::to(move |l| sink.lock().unwrap().push(l.to_string())),
        lines,
    )
}

fn taken(lines: &Lines) -> Vec<String> {
    lines.lock().unwrap().clone()
}

/// A Bearer challenge for alpine with the realm on `server`.
fn bearer_www(server: &MockServer) -> String {
    format!(
        r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
        server.uri()
    )
}

/// 401 -> token `tok` -> the authed HEAD answers `first` once, then 200.
async fn challenge_flow(server: &MockServer, token_body: serde_json::Value, auth: &str) {
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", auth))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", auth))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(server)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", bearer_www(server)),
        )
        .expect(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_body))
        .expect(1)
        .mount(server)
        .await;
}

/// D66: the http and retry lines of a 401 -> token -> 429 -> 200 flow, in
/// the exact design §5 formats (request URL, scope form-urlencoded as
/// reqwest sends it).
#[tokio::test]
async fn debug_lines_http_and_retry() {
    let start = Instant::now();
    let server = MockServer::start().await;
    challenge_flow(&server, serde_json::json!({"token": "tok"}), "Bearer tok").await;
    let clock = fake();
    let (trace, lines) = collect();
    let c = client(
        &server,
        NetConfig {
            trace,
            ..net(&clock)
        },
    );
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    let u = server.uri();
    let port = server.address().port();
    assert_eq!(
        taken(&lines),
        vec![
            format!(
                "http HEAD {u}{MANIFEST} -> 401 www-authenticate: {}",
                bearer_www(&server)
            ),
            // M4a-3: the token request looks the credentials up first.
            "creds docker.io/library/alpine: none (searched: T1 env)".to_string(),
            format!(
                "http GET {u}/token?service=registry.mock&scope=repository%3Alibrary%2Falpine%3Apull -> 200"
            ),
            format!("http HEAD {u}{MANIFEST} -> 429"),
            format!("retry 127.0.0.1:{port}: 429, attempt 2/4 in 0.5s (backoff)"),
            format!("http HEAD {u}{MANIFEST} -> 200"),
        ]
    );
    fast(start);
}

/// D66: the three give-up reasons.
#[tokio::test]
async fn debug_give_up_lines() {
    let start = Instant::now();
    let rows: [(ResponseTemplate, RetryPolicy, &str); 3] = [
        (
            ResponseTemplate::new(429).insert_header("retry-after", "60"),
            RetryPolicy::default(),
            "429, giving up (Retry-After 60s over the 30s cap)",
        ),
        (
            ResponseTemplate::new(503),
            RetryPolicy::default(),
            "503, giving up (4 attempts)",
        ),
        (
            ResponseTemplate::new(429),
            RetryPolicy {
                budget: s(2),
                ..RetryPolicy::default()
            },
            "429, giving up (2s wait budget spent)",
        ),
    ];
    for (resp, retry, want) in rows {
        let server = MockServer::start().await;
        Mock::given(method("HEAD"))
            .and(path(MANIFEST))
            .respond_with(resp)
            .mount(&server)
            .await;
        let clock = fake();
        let (trace, lines) = collect();
        let c = client(
            &server,
            NetConfig {
                trace,
                retry,
                ..net(&clock)
            },
        );
        assert!(c.digest(&alpine()).await.is_err());
        let port = server.address().port();
        assert_eq!(
            taken(&lines).last().unwrap(),
            &format!("retry 127.0.0.1:{port}: {want}")
        );
    }
    fast(start);
}

/// D66: the cooldown wait of the M3a-2.T3 flow has its line, before
/// request B's http line.
#[tokio::test]
async fn debug_cooldown_line() {
    let start = Instant::now();
    let h = MockServer::start().await;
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
    let clock = fake();
    let (trace, lines) = collect();
    let c = client(
        &h,
        NetConfig {
            trace,
            ..net(&clock)
        },
    );
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    clock.set_now(UNIX_EPOCH + s(T));
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    let (u, port) = (h.uri(), h.address().port());
    assert_eq!(
        taken(&lines),
        vec![
            format!("http HEAD {u}{MANIFEST} -> 429"),
            format!("retry 127.0.0.1:{port}: 429, attempt 2/4 in 5.0s (retry-after)"),
            format!("http HEAD {u}{MANIFEST} -> 200"),
            format!("cooldown 127.0.0.1:{port}: waiting 5.0s"),
            format!("http HEAD {u}{MANIFEST} -> 200"),
        ]
    );
    fast(start);
}

/// D66: no line carries a credential, a token body or a GitLab token.
#[tokio::test]
async fn debug_never_prints_credentials() {
    let start = Instant::now();
    let server = MockServer::start().await;
    challenge_flow(
        &server,
        serde_json::json!({"token": "tok-SECRET-VALUE-2"}),
        "Bearer tok-SECRET-VALUE-2",
    )
    .await;
    let clock = fake();
    let (trace, lines) = collect();
    let cfg = NetConfig {
        trace,
        ..net(&clock)
    };
    let c = RegistryClient::new(
        Creds::none().with_host(
            "docker.io",
            HostCreds::Basic {
                user: "u".to_string(),
                password: "pw-SECRET-VALUE-1".to_string(),
            },
        ),
        std::collections::HashMap::from([("docker.io".to_string(), server.uri())]),
    )
    .with_net(cfg.clone());
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
    #[cfg(feature = "gitlab")]
    {
        let gl = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/projects/g%2Fp/repository/tags/v1"))
            .and(header("private-token", "glpat-SECRET-VALUE-3"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"commit": {"id": "e3262fdd0914fa823210cdb79a8c421e2cef79d8"}}),
            ))
            .expect(1)
            .mount(&gl)
            .await;
        let g = pin_core::gitlab::GitLabClient::new(
            gl.uri(),
            Some("glpat-SECRET-VALUE-3".to_string()),
            false,
        )
        .with_net(cfg);
        g.resolve("g/p", "v1").await.unwrap();
        let gl_line = format!(
            "http GET {}/projects/g%2Fp/repository/tags/v1 -> 200",
            gl.uri()
        );
        assert!(taken(&lines).contains(&gl_line), "{:?}", taken(&lines));
    }
    let lines = taken(&lines);
    assert!(lines.len() >= 5, "{lines:?}");
    // base64("u:pw-SECRET-VALUE-1")
    for l in &lines {
        assert!(!l.contains("SECRET-VALUE"), "{l}");
        assert!(!l.contains("dTpwdy1TRUNSRVQtVkFMVUUtMQ"), "{l}");
    }
    fast(start);
}

/// D66: a transport error line names the redacted request URL and the
/// error without its URL (so no query value leaks through the error).
#[tokio::test]
async fn transport_error_line_has_no_url_query() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(r#"Bearer realm="http://127.0.0.1:{closed}/token?account=acct-Q",service="s",scope="x""#),
        ))
        .mount(&server)
        .await;
    let clock = fake();
    let (trace, lines) = collect();
    let c = client(
        &server,
        NetConfig {
            trace,
            ..net(&clock)
        },
    );
    assert!(c.digest(&alpine()).await.is_err());
    let lines = taken(&lines);
    let port = server.address().port();
    assert_eq!(
        lines[0],
        format!(
            r#"http HEAD http://127.0.0.1:{port}{MANIFEST} -> 401 www-authenticate: Bearer realm="http://127.0.0.1:{closed}/token?account=REDACTED",service="s",scope="x""#
        ),
        "the realm query follows the URL rule (stop-2 answer b)"
    );
    let last = lines.last().unwrap();
    let head = format!(
        "http GET http://127.0.0.1:{closed}/token?account=REDACTED&service=s&scope=x -> error: "
    );
    assert!(last.starts_with(&head), "{last}");
    let err = &last[head.len()..];
    assert!(
        !err.is_empty() && !err.contains("127.0.0.1") && !err.contains("acct-Q"),
        "{err}"
    );
}

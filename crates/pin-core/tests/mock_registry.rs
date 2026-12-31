use pin_core::oci::image_ref::ImageRef;
use pin_core::oci::registry::{Creds, HostCreds, RegError, RegistryClient};
use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
use wiremock::{Match, Mock, MockServer, Request, ResponseTemplate};

// wiremock 0.6.5 API adaptation (brief was written against a hypothetical API):
//  - `.and_path(p)` -> `.and(path(p))`
//  - `query(k, v)` -> `query_param(k, v)`
//  - `header_exists("authorization", false)` (no such 2-arg form in 0.6.5) -> the
//    NoAuthorization matcher below, same semantics: matches only when the
//    Authorization header is ABSENT.
struct NoAuthorization;

impl Match for NoAuthorization {
    fn matches(&self, request: &Request) -> bool {
        !request.headers.contains_key("authorization")
    }
}

const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn client(server: &MockServer, creds: Creds) -> RegistryClient {
    RegistryClient::new(
        creds,
        std::collections::HashMap::from([("docker.io".to_string(), server.uri())]),
    )
}

fn alpine() -> ImageRef {
    ImageRef::parse("alpine:3.20").unwrap()
}

async fn mount_alpine_digest(server: &MockServer, code: u16, with_auth: bool) {
    let mut m = Mock::given(method("HEAD")).and(path("/v2/library/alpine/manifests/3.20"));
    if with_auth {
        m = m.and(header("authorization", "Bearer tok123"));
    } else {
        m = m.and(NoAuthorization);
    }
    m.respond_with(ResponseTemplate::new(code).insert_header("docker-content-digest", DIGEST))
        .mount(server)
        .await;
}

#[tokio::test]
async fn anon_digest_from_header() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, false).await;
    let c = client(&server, Creds::none());
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
}

/// D723: the gzip feature that the helm repository client needs stays off
/// for every other client.
#[tokio::test]
async fn registry_sends_no_accept_encoding() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, false).await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["3.20"]})),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    c.digest(&alpine()).await.unwrap();
    c.list_tags(&alpine()).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for r in requests {
        assert!(!r.headers.contains_key("accept-encoding"), "{:?}", r.url);
    }
}

#[tokio::test]
async fn bearer_flow_on_401() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, true).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .mount(&server).await;
    let _token_calls = Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("service", "registry.mock"))
        .and(query_param("scope", "repository:library/alpine:pull"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
}

#[tokio::test]
async fn fetch_token_sends_basic() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, true).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .mount(&server).await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(header("authorization", "Basic dXNlcjpwYXNz")) // base64("user:pass")
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server)
        .await;
    let c = client(
        &server,
        Creds::none().with_host(
            "docker.io",
            HostCreds::Basic {
                user: "user".into(),
                password: "pass".into(),
            },
        ),
    );
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
}

/// A pre-issued Bearer token for the ref's host goes to the token endpoint
/// as `Authorization: Bearer {token}` (M4a T1).
#[tokio::test]
async fn fetch_token_sends_bearer() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, true).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(header("authorization", "Bearer ghp-atoken123"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server)
        .await;
    let c = client(
        &server,
        Creds::none().with_host(
            "docker.io",
            HostCreds::Bearer {
                token: "ghp-atoken123".into(),
            },
        ),
    );
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
}

/// No credentials for the ref's host -> the token request carries no
/// `Authorization` header at all (M4a T1).
#[tokio::test]
async fn fetch_token_anonymous() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, true).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(NoAuthorization)
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.digest(&alpine()).await.unwrap(), DIGEST);
}

#[tokio::test]
async fn token_is_cached_per_scope() {
    let server = MockServer::start().await;
    mount_alpine_digest(&server, 200, true).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server).await;
    let _tok = Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    let a = ImageRef::parse("alpine:3.20").unwrap();
    let b = ImageRef::parse("alpine:3.21").unwrap(); // different tag, same scope
    // (brief omission) the anonymous HEAD for the second tag must also 401 so the
    // client takes the cached-token path; wiremock answers unmatched requests with 404.
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.21"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
        ))
        .mount(&server).await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.21"))
        .and(header("authorization", "Bearer tok123"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&server)
        .await;
    assert_eq!(c.digest(&a).await.unwrap(), DIGEST);
    assert_eq!(c.digest(&b).await.unwrap(), DIGEST); // must reuse tok123, no 2nd /token
}

#[tokio::test]
async fn falls_back_to_body_sha256_when_header_missing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("hello", "application/octet-stream"))
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/alpine/manifests/3.20"))
        .respond_with(ResponseTemplate::new(200)) // no docker-content-digest header
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(
        c.digest(&alpine()).await.unwrap(),
        "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
}

#[tokio::test]
async fn list_tags_single_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["a", "b"]})),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a", "b"]);
}

#[tokio::test]
async fn list_tags_follows_link_next() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["a", "b"]}))
                .insert_header(
                    "link",
                    format!(
                        r#"<{}/v2/library/alpine/tags/list?last=b>; rel="next""#,
                        server.uri()
                    ),
                ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "b"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["c"]})))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a", "b", "c"]);
}

/// Docker Hub sends PATH-RELATIVE `Link` URLs (`</v2/...>; rel="next"`) for
/// tag-list pagination (repos with >1000 tags, e.g. `docker`); the follow-up
/// request must resolve them against the registry base.
#[tokio::test]
async fn list_tags_follows_relative_link_next() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["a", "b"]}))
                .insert_header(
                    "link",
                    r#"</v2/library/alpine/tags/list?last=b>; rel="next""#,
                ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "b"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["c"]})))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a", "b", "c"]);
}

/// Mounts `pages` tag-list pages: page 1 is `?n=1000`, page k>1 is
/// `?last=p{k-1}`; each page names the next one in `Link` except the last.
async fn mount_paged_tags(server: &MockServer, pages: u32) {
    for k in 1..=pages {
        let mut resp = ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({"tags": [format!("t{k}")]}));
        if k < pages {
            resp = resp.insert_header(
                "link",
                format!(
                    r#"<{}/v2/library/alpine/tags/list?last=p{k}>; rel="next""#,
                    server.uri()
                ),
            );
        }
        let mut m = Mock::given(method("GET")).and(path("/v2/library/alpine/tags/list"));
        m = if k == 1 {
            m.and(query_param("n", "1000"))
        } else {
            m.and(query_param("last", format!("p{}", k - 1).as_str()))
        };
        m.respond_with(resp).mount(server).await;
    }
}

#[tokio::test]
async fn list_tags_1000_pages_ok() {
    let server = MockServer::start().await;
    mount_paged_tags(&server, 1000).await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap().len(), 1000);
}

#[tokio::test]
async fn list_tags_1001_pages_is_an_error() {
    let server = MockServer::start().await;
    mount_paged_tags(&server, 1001).await;
    let c = client(&server, Creds::none());
    match c.list_tags(&alpine()).await.unwrap_err() {
        RegError::Unresolved(msg) => assert_eq!(
            msg,
            "tag list: more than 1000 pages (limits.tag-list-pages)"
        ),
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

#[tokio::test]
async fn list_tags_paging_loop_is_an_error() {
    let server = MockServer::start().await;
    // Page 1 names page 2 (`last=b`); page 2 names `last=b` again.
    let loop_url = format!("{}/v2/library/alpine/tags/list?last=b", server.uri());
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["a"]}))
                .insert_header("link", format!(r#"<{loop_url}>; rel="next""#)),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "b"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["b"]}))
                .insert_header("link", format!(r#"<{loop_url}>; rel="next""#)),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    match c.list_tags(&alpine()).await.unwrap_err() {
        RegError::Unresolved(msg) => {
            assert_eq!(msg, format!("tag list: paging loop at {loop_url}"));
        }
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

/// A tag-list body of exactly `len` bytes: a JSON object with one tag and
/// a padding string.
fn padded_tag_body(len: usize) -> Vec<u8> {
    let head = br#"{"tags":["a"],"pad":""#;
    let tail = br#""}"#;
    let mut body = head.to_vec();
    body.resize(len - tail.len(), b'x');
    body.extend_from_slice(tail);
    body
}

#[tokio::test]
async fn list_tags_body_at_32_mib_is_ok() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(padded_tag_body(32 * 1024 * 1024)))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a"]);
}

#[tokio::test]
async fn list_tags_body_over_32_mib_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(padded_tag_body(32 * 1024 * 1024 + 1)),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    match c.list_tags(&alpine()).await.unwrap_err() {
        RegError::Unresolved(msg) => assert_eq!(
            msg,
            "tag list: response larger than 32 MiB (limits.response-mib)"
        ),
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

#[tokio::test]
async fn list_tags_404() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/mystery/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    let err = c
        .list_tags(&ImageRef::parse("mystery:1.0").unwrap())
        .await
        .unwrap_err();
    match err {
        RegError::Unresolved(msg) => assert!(msg.contains("library/mystery not found")),
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

#[tokio::test]
async fn list_tags_bearer_flow() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                "Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"",
                server.uri()
            ),
        ))
        .mount(&server)
        .await;
    let _token = Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("service", "registry.mock"))
        .and(query_param("scope", "repository:library/alpine:pull"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
        )
        .expect(1) // wiremock 0.6: expect() is on Mock, after respond_with()
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .and(header("authorization", "Bearer tok123"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["a", "b"]})),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a", "b"]);
}

#[tokio::test]
async fn not_found_is_unresolved() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/library/mystery/manifests/1.0"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    let err = c
        .digest(&ImageRef::parse("mystery:1.0").unwrap())
        .await
        .unwrap_err();
    match err {
        RegError::Unresolved(msg) => assert!(msg.contains("library/mystery")),
        other => panic!("expected Unresolved, got {other:?}"),
    }
}

/// RTFACT-18971 (Artifactory virtual repositories): we ask
/// `/v2/docker-virtual/team/app/tags/list`, and the first page's `Link`
/// drops the repo-key prefix (`/v2/team/app/tags/list?last=x`). The next
/// page is rebuilt on our own list path with the link's `last`; the
/// prefix-less path itself is never requested.
#[tokio::test]
async fn list_tags_prefixless_link_is_rebuilt_on_our_path() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/docker-virtual/team/app/tags/list"))
        .and(query_param("n", "1000"))
        .and(query_param_is_missing("last"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["1.0"]}))
                .insert_header(
                    "link",
                    r#"</v2/team/app/tags/list?last=1.0&n=1000>; rel="next""#,
                ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/docker-virtual/team/app/tags/list"))
        .and(query_param("last", "1.0"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["2.0"]})),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    let r = ImageRef::parse("docker-virtual/team/app:2.0").unwrap();
    assert_eq!(c.list_tags(&r).await.unwrap(), vec!["1.0", "2.0"]);
    let asked: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|q| q.url.path().to_string())
        .collect();
    assert!(
        asked
            .iter()
            .all(|p| p == "/v2/docker-virtual/team/app/tags/list"),
        "{asked:?}"
    );
}

/// A same-path `Link` is followed exactly as it is written: an absolute
/// URL with its own query order and `n` (the request carries the link's
/// `n=2`, not our `n=1000`).
#[tokio::test]
async fn list_tags_same_path_link_is_followed_unchanged() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["a"]}))
                .insert_header(
                    "link",
                    format!(
                        r#"<{}/v2/library/alpine/tags/list?n=2&last=a>; rel="next""#,
                        server.uri()
                    ),
                ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "a"))
        .and(query_param("n", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["b"]})))
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    assert_eq!(c.list_tags(&alpine()).await.unwrap(), vec!["a", "b"]);
}

/// A prefix-less `Link` without `last` has nothing to rebuild from: it is
/// followed as it is written (today's behaviour).
#[tokio::test]
async fn list_tags_prefixless_link_without_last_is_followed_as_is() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/docker-virtual/team/app/tags/list"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["1.0"]}))
                .insert_header("link", r#"</v2/team/app/tags/list?n=1000>; rel="next""#),
        )
        .mount(&server)
        .await;
    let c = client(&server, Creds::none());
    let r = ImageRef::parse("docker-virtual/team/app:2.0").unwrap();
    assert!(c.list_tags(&r).await.is_err());
    let asked: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|q| q.url.path().to_string())
        .collect();
    assert_eq!(
        asked.last().map(String::as_str),
        Some("/v2/team/app/tags/list"),
        "{asked:?}"
    );
}

/// T13 review M2 (D78 for images): a `sha256:` header that is not exactly
/// 64 lowercase hex is an error, not a digest; nothing is fetched instead.
/// (CR/LF cannot travel in a header value; quotes and spaces can.)
#[tokio::test]
async fn malformed_digest_header_is_an_error() {
    let bad = [
        "sha256:0\", entrypoint: [\"sh\"], x: \"".to_string(),
        "sha256:abc".to_string(),
        format!("sha256:{}", "A".repeat(64)),
        format!("sha256:{}", "0".repeat(65)),
        format!("sha256:{} # x", "0".repeat(64)),
    ];
    for h in bad {
        let server = MockServer::start().await;
        Mock::given(method("HEAD"))
            .and(path("/v2/library/alpine/manifests/3.20"))
            .respond_with(
                ResponseTemplate::new(200).insert_header("docker-content-digest", h.as_str()),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw("hello", "application/octet-stream"),
            )
            .expect(0)
            .mount(&server)
            .await;
        let c = client(&server, Creds::none());
        match c.digest(&alpine()).await {
            Err(RegError::Unresolved(m)) => assert_eq!(
                m, "malformed Docker-Content-Digest at /v2/library/alpine/manifests/3.20",
                "{h}"
            ),
            other => panic!("{h}: {other:?}"),
        }
    }
}

// ---- chart_digest (M7, C5): the Helm chart manifest of an OCI registry ----

mod chart {
    use super::*;
    use pin_core::oci::{ChartRef, manifest_digest};
    use pin_core::run::Limits;
    use sha2::{Digest as _, Sha256};

    const HELM_CONFIG: &str = "application/vnd.cncf.helm.config.v1+json";
    const IMAGE_CONFIG: &str = "application/vnd.oci.image.config.v1+json";
    const CHART_PATH: &str = "/v2/org/charts/app/manifests/1.0.0";

    fn chart_client(server: &MockServer) -> RegistryClient {
        RegistryClient::new(
            Creds::none(),
            std::collections::HashMap::from([("ghcr.io".to_string(), server.uri())]),
        )
    }

    fn chart(tag: &str) -> ImageRef {
        ChartRef::parse("oci://ghcr.io/org/charts/app")
            .unwrap()
            .image_ref(Some(tag))
    }

    /// A chart manifest (G.3 shape) with the given config media type.
    fn manifest(config_media_type: &str) -> Vec<u8> {
        format!(
            r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"{config_media_type}","digest":"sha256:{}","size":123}},"layers":[]}}"#,
            "1".repeat(64)
        )
        .into_bytes()
    }

    /// The independent digest of `bytes` (not `manifest_digest`).
    fn sha256_of(bytes: &[u8]) -> String {
        let sum = Sha256::digest(bytes);
        format!(
            "sha256:{}",
            sum.iter().map(|b| format!("{b:02x}")).collect::<String>()
        )
    }

    async fn serve(server: &MockServer, body: Vec<u8>) {
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(server)
            .await;
    }

    /// The `Unresolved` text of resolving a chart whose manifest is `body`.
    async fn reason_of(body: Vec<u8>) -> String {
        let server = MockServer::start().await;
        serve(&server, body).await;
        match chart_client(&server).chart_digest(&chart("1.0.0")).await {
            Err(RegError::Unresolved(m)) => m,
            other => panic!("expected Unresolved, got {other:?}"),
        }
    }

    struct OciAccept;

    impl Match for OciAccept {
        fn matches(&self, request: &Request) -> bool {
            request
                .headers
                .get("accept")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|a| a.contains("application/vnd.oci.image.manifest.v1+json"))
        }
    }

    #[tokio::test]
    async fn chart_digest_is_sha256_of_the_body() {
        let server = MockServer::start().await;
        let body = manifest(HELM_CONFIG);
        serve(&server, body.clone()).await;
        let got = chart_client(&server).chart_digest(&chart("1.0.0")).await;
        assert_eq!(got.unwrap(), sha256_of(&body));
        assert_eq!(manifest_digest(&body), sha256_of(&body));
    }

    #[tokio::test]
    async fn chart_digest_sends_the_oci_accept() {
        let server = MockServer::start().await;
        let body = manifest(HELM_CONFIG);
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .and(OciAccept)
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body.clone()))
            .mount(&server)
            .await;
        let got = chart_client(&server).chart_digest(&chart("1.0.0")).await;
        assert_eq!(got.unwrap(), sha256_of(&body));
    }

    #[tokio::test]
    async fn chart_digest_rejects_an_image_config() {
        assert_eq!(
            reason_of(manifest(IMAGE_CONFIG)).await,
            "not a helm chart: config media type application/vnd.oci.image.config.v1+json"
        );
    }

    #[tokio::test]
    async fn chart_digest_rejects_an_index() {
        let index = br#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[]}"#;
        assert_eq!(
            reason_of(index.to_vec()).await,
            "not a helm chart: application/vnd.oci.image.index.v1+json"
        );
    }

    #[tokio::test]
    async fn chart_digest_rejects_non_json() {
        assert_eq!(
            reason_of(b"<html>not json</html>".to_vec()).await,
            "not a helm chart: manifest is not JSON"
        );
    }

    #[tokio::test]
    async fn chart_digest_header_must_agree() {
        let zero = format!("sha256:{}", "0".repeat(64));
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("docker-content-digest", zero.as_str())
                    .set_body_bytes(manifest(HELM_CONFIG)),
            )
            .mount(&server)
            .await;
        match chart_client(&server).chart_digest(&chart("1.0.0")).await {
            Err(RegError::Unresolved(m)) => assert_eq!(
                m,
                "manifest digest mismatch at /v2/org/charts/app/manifests/1.0.0"
            ),
            other => panic!("{other:?}"),
        }
        // A header that names the served bytes is accepted.
        let server = MockServer::start().await;
        let body = manifest(HELM_CONFIG);
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("docker-content-digest", sha256_of(&body).as_str())
                    .set_body_bytes(body.clone()),
            )
            .mount(&server)
            .await;
        let got = chart_client(&server).chart_digest(&chart("1.0.0")).await;
        assert_eq!(got.unwrap(), sha256_of(&body));
    }

    #[tokio::test]
    async fn chart_digest_not_found() {
        let server = MockServer::start().await; // every path answers 404
        match chart_client(&server).chart_digest(&chart("1.0.0")).await {
            Err(RegError::Unresolved(m)) => assert_eq!(m, "org/charts/app:1.0.0 not found"),
            other => panic!("{other:?}"),
        }
    }

    /// `bearer_flow_on_401` for the GET of a chart manifest.
    #[tokio::test]
    async fn chart_digest_bearer_flow_on_401() {
        let server = MockServer::start().await;
        let body = manifest(HELM_CONFIG);
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .and(header("authorization", "Bearer tok123"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body.clone()))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(CHART_PATH))
            .and(NoAuthorization)
            .respond_with(ResponseTemplate::new(401).insert_header(
                "www-authenticate",
                format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:org/charts/app:pull\"", server.uri()),
            ))
            .mount(&server)
            .await;
        let _token_calls = Mock::given(method("GET"))
            .and(path("/token"))
            .and(query_param("service", "registry.mock"))
            .and(query_param("scope", "repository:org/charts/app:pull"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok123"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let got = chart_client(&server).chart_digest(&chart("1.0.0")).await;
        assert_eq!(got.unwrap(), sha256_of(&body));
    }

    #[tokio::test]
    async fn chart_digest_body_cap() {
        let limits = Limits {
            response_mib: 1,
            ..Limits::default()
        };
        let mib = 1024 * 1024;
        // Valid JSON padded to exactly the cap is read; one byte more is not.
        let mut at_cap = manifest(HELM_CONFIG);
        at_cap.resize(mib, b' ');
        let server = MockServer::start().await;
        serve(&server, at_cap.clone()).await;
        let c = chart_client(&server).with_limits(limits);
        assert_eq!(
            c.chart_digest(&chart("1.0.0")).await.unwrap(),
            sha256_of(&at_cap)
        );
        let mut over = manifest(HELM_CONFIG);
        over.resize(mib + 1, b' ');
        let server = MockServer::start().await;
        serve(&server, over).await;
        let c = chart_client(&server).with_limits(limits);
        match c.chart_digest(&chart("1.0.0")).await {
            Err(RegError::Unresolved(m)) => assert_eq!(
                m,
                "manifest: response larger than 1 MiB (limits.response-mib)"
            ),
            other => panic!("{other:?}"),
        }
    }

    /// L7: registry text in a reason is clipped to 80 ASCII-graphic chars.
    #[tokio::test]
    async fn chart_digest_clips_registry_text() {
        let long = reason_of(manifest(&"a".repeat(200))).await;
        assert_eq!(
            long,
            format!("not a helm chart: config media type {}…", "a".repeat(80))
        );
        let escape = br#"{"schemaVersion":2,"mediaType":"x\u001b[31my"}"#;
        let esc = reason_of(escape.to_vec()).await;
        assert_eq!(esc, "not a helm chart: x?[31my");
        let wide = serde_json::json!({"mediaType": "é".repeat(200)}).to_string();
        let mut reasons = vec![long, esc, reason_of(wide.into_bytes()).await];
        reasons.push(reason_of(manifest("with space\u{7f}\u{200b}tab\\t")).await);
        for r in &reasons {
            assert!(r.chars().count() <= 120, "{r}");
            assert!(
                r.chars()
                    .all(|c| c.is_ascii_graphic() || c == ' ' || c == '…'),
                "{r:?}"
            );
        }
    }
}

/// L2 (review M7): each registry body read is capped by `limits.response_mib`
/// (the message names the path and the limit, as the tag list and the chart
/// manifest do). A body of 1 MiB + 1 byte fails at 1 MiB and is read at 2 MiB.
mod body_caps {
    use super::*;
    use pin_core::run::Limits;

    const MIB: usize = 1024 * 1024;

    fn capped(response_mib: u32) -> Limits {
        Limits {
            response_mib,
            ..Limits::default()
        }
    }

    /// A JSON object `{head}…"}` of exactly `MIB + 1` bytes.
    fn oversize_json(head: &str) -> String {
        format!("{head}{}\"}}", "x".repeat(MIB + 1 - head.len() - 2))
    }

    /// The image GET fallback: the HEAD has no `Docker-Content-Digest`, so the
    /// digest is the sha256 of the GET body, read under the cap.
    #[tokio::test]
    async fn image_get_fallback_body_is_capped() {
        let server = MockServer::start().await;
        Mock::given(method("HEAD"))
            .and(path("/v2/library/alpine/manifests/3.20"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/manifests/3.20"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'x'; MIB + 1]))
            .mount(&server)
            .await;
        let c = |mib| client(&server, Creds::none()).with_limits(capped(mib));
        match c(1).digest(&alpine()).await {
            Err(RegError::Unresolved(m)) => assert_eq!(
                m,
                "manifest: response larger than 1 MiB (limits.response-mib)"
            ),
            other => panic!("expected Unresolved, got {other:?}"),
        }
        assert!(c(2).digest(&alpine()).await.is_ok());
    }

    /// The Docker Hub tag-times API page (`hub api`).
    #[tokio::test]
    async fn hub_api_body_is_capped() {
        let server = MockServer::start().await;
        let body = oversize_json(r#"{"count":0,"next":null,"results":[],"pad":""#);
        Mock::given(method("GET"))
            .and(path("/v2/repositories/library/alpine/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let c = |mib| {
            RegistryClient::new(Creds::none(), std::collections::HashMap::new())
                .with_hub_base(&server.uri())
                .with_limits(capped(mib))
        };
        let r = alpine();
        match c(1).tag_timestamps(&r).await {
            Err(RegError::Unresolved(m)) => {
                assert_eq!(
                    m,
                    "hub api: response larger than 1 MiB (limits.response-mib)"
                )
            }
            other => panic!("expected Unresolved, got {other:?}"),
        }
        assert!(c(2).tag_timestamps(&r).await.is_ok());
    }

    /// The token endpoint body (after a Bearer challenge).
    #[tokio::test]
    async fn token_body_is_capped() {
        let server = MockServer::start().await;
        Mock::given(method("HEAD"))
            .and(path("/v2/library/alpine/manifests/3.20"))
            .and(NoAuthorization)
            .respond_with(ResponseTemplate::new(401).insert_header(
                "www-authenticate",
                format!("Bearer realm=\"{}/token\",service=\"registry.mock\",scope=\"repository:library/alpine:pull\"", server.uri()),
            ))
            .mount(&server)
            .await;
        let body = oversize_json(r#"{"token":""#);
        Mock::given(method("GET"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let c = |mib| client(&server, Creds::none()).with_limits(capped(mib));
        match c(1).digest(&alpine()).await {
            Err(RegError::Unresolved(m)) => assert_eq!(
                m,
                "token response: response larger than 1 MiB (limits.response-mib)"
            ),
            other => panic!("expected Unresolved, got {other:?}"),
        }
        // At 2 MiB the body is read; the token is then rejected by the
        // (unmounted) manifest GET, which is not a cap error.
        let got = format!("{:?}", c(2).digest(&alpine()).await);
        assert!(!got.contains("larger"), "{got}");
    }
}

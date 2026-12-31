//! D71 (M3r): credentials stay on their origin. Each test has its own
//! MockServers A and B; B mounts a catch-all `.expect(0)` where it must
//! stay untouched (verified when the server drops).

use pin_core::gitlab::GitLabClient;
use pin_core::oci::image_ref::ImageRef;
use pin_core::oci::registry::{Creds, HostCreds, RegistryClient};
use wiremock::matchers::{any, header, header_exists, method, path, query_param};
use wiremock::{Match, Mock, MockServer, Request, ResponseTemplate};

const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
const MANIFEST: &str = "/v2/library/alpine/manifests/3.20";

fn registry(a: &MockServer) -> RegistryClient {
    RegistryClient::new(
        Creds::none(),
        std::collections::HashMap::from([("docker.io".to_string(), a.uri())]),
    )
}

fn alpine() -> ImageRef {
    ImageRef::parse("alpine:3.20").unwrap()
}

/// B must never see a request.
async fn untouched(b: &MockServer) {
    Mock::given(any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(b)
        .await;
}

#[tokio::test]
async fn token_redirect_307_cross_origin_not_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    untouched(&b).await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
                a.uri()
            ),
        ))
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(307).insert_header("location", format!("{}/token", b.uri())),
        )
        .mount(&a)
        .await;
    let err = registry(&a).digest(&alpine()).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "unresolved: token endpoint returned 307 Temporary Redirect at {}/token: \
             redirect to {} refused (credentials stay on their origin)",
            a.uri(),
            b.uri()
        )
    );
}

#[tokio::test]
async fn gitlab_redirect_cross_origin_not_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    untouched(&b).await;
    let tag = "/projects/g%2Fp/repository/tags/v1";
    Mock::given(method("GET"))
        .and(path(tag))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", format!("{}{tag}", b.uri())),
        )
        .mount(&a)
        .await;
    let c = GitLabClient::new(a.uri(), Some("glpat-SECRET-VALUE-R".to_string()), false);
    let err = c.resolve("g/p", "v1").await.unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "gitlab api: 302 Found: redirect to {} refused (credentials stay on their origin)",
            b.uri()
        )
    );
}

/// M4b-3 T11 (D71): the release list follows no cross-origin redirect
/// either; the token stays on its origin.
#[tokio::test]
async fn gitlab_releases_redirect_cross_origin_not_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    untouched(&b).await;
    let releases = "/projects/g%2Fp/releases";
    Mock::given(method("GET"))
        .and(path(releases))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", format!("{}{releases}", b.uri())),
        )
        .mount(&a)
        .await;
    let c = GitLabClient::new(a.uri(), Some("glpat-SECRET-VALUE-R".to_string()), false);
    let err = c.releases("g/p").await.unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "gitlab api: 302 Found: redirect to {} refused (credentials stay on their origin)",
            b.uri()
        )
    );
}

/// Guard: a cross-origin 302 (bodiless GET/HEAD, `Authorization` stripped
/// by reqwest) is still followed by the registry client.
#[tokio::test]
async fn manifest_redirect_cross_origin_302_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", format!("{}{MANIFEST}", b.uri())),
        )
        .mount(&a)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&b)
        .await;
    assert_eq!(registry(&a).digest(&alpine()).await.unwrap(), DIGEST);
}

/// Guard: the GitLab client follows a same-origin redirect.
#[tokio::test]
async fn gitlab_redirect_same_origin_followed() {
    let a = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/projects/g%2Fp/repository/tags/v1"))
        .respond_with(ResponseTemplate::new(301).insert_header(
            "location",
            format!("{}/moved/projects/g%2Fp/repository/tags/v1", a.uri()),
        ))
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/moved/projects/g%2Fp/repository/tags/v1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"commit": {"id": SHA}})),
        )
        .expect(1)
        .mount(&a)
        .await;
    let c = GitLabClient::new(a.uri(), Some("glpat-SECRET-VALUE-R".to_string()), false);
    assert_eq!(c.resolve("g/p", "v1").await.unwrap(), SHA);
}

fn reg_r(a: &MockServer) -> (RegistryClient, ImageRef) {
    let c = RegistryClient::new(
        Creds::none(),
        std::collections::HashMap::from([("reg.example".to_string(), a.uri())]),
    );
    (c, ImageRef::parse("reg.example/r:1").unwrap())
}

#[tokio::test]
async fn list_tags_cross_origin_link_not_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    untouched(&b).await;
    Mock::given(method("GET"))
        .and(path("/v2/r/tags/list"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["1"]}))
                .insert_header(
                    "link",
                    format!(r#"<{}/v2/r/tags/list?last=1>; rel="next""#, b.uri()),
                ),
        )
        .mount(&a)
        .await;
    let (c, r) = reg_r(&a);
    let err = c.list_tags(&r).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "unresolved: r: tag list next page is on another origin"
    );
}

/// Guard: a Hub-style relative `Link` stays on the base origin and is
/// followed.
#[tokio::test]
async fn list_tags_relative_link_followed() {
    let a = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/r/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"tags": ["1"]}))
                .insert_header("link", r#"</v2/r/tags/list?last=1>; rel="next""#),
        )
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/r/tags/list"))
        .and(query_param("last", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["2"]})))
        .expect(1)
        .mount(&a)
        .await;
    let (c, r) = reg_r(&a);
    assert_eq!(c.list_tags(&r).await.unwrap(), vec!["1", "2"]);
}

/// An authenticated manifest HEAD (401 -> token -> `Bearer tok`) whose
/// retry A answers with a cross-origin `status` to B: followed, and B never
/// sees `Authorization` (reqwest strips it on a host or port change).
async fn authed_cross_origin_hop(status: u16) {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", "Bearer tok"))
        .respond_with(
            ResponseTemplate::new(status)
                .insert_header("location", format!("{}{MANIFEST}", b.uri())),
        )
        .expect(1)
        .mount(&a)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
                a.uri()
            ),
        ))
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok"})))
        .expect(1)
        .mount(&a)
        .await;
    Mock::given(header_exists("authorization"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&b)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&b)
        .await;
    assert_eq!(registry(&a).digest(&alpine()).await.unwrap(), DIGEST);
}

/// H1 (registry.k8s.io 307s manifests to `*-docker.pkg.dev`): a bodiless
/// request follows a cross-origin 307 without `Authorization`.
#[tokio::test]
async fn manifest_redirect_cross_origin_307_followed() {
    authed_cross_origin_hop(307).await;
}

/// L2: `Authorization` is gone after an allowed cross-origin 302 (pins
/// reqwest's header stripping against a dependency bump).
#[tokio::test]
async fn auth_stripped_on_cross_origin_302() {
    authed_cross_origin_hop(302).await;
}

/// H1: tags/list follows a cross-origin 307 too.
#[tokio::test]
async fn tags_redirect_cross_origin_307_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/r/tags/list"))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", format!("{}/v2/r/tags/list?n=1000", b.uri())),
        )
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/r/tags/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tags": ["1"]})))
        .expect(1)
        .mount(&b)
        .await;
    let (c, r) = reg_r(&a);
    assert_eq!(c.list_tags(&r).await.unwrap(), vec!["1"]);
}

/// A `reg.example` client on A with Basic credentials carrying a marker.
fn reg_secret(a: &MockServer) -> (RegistryClient, ImageRef) {
    let c = RegistryClient::new(
        Creds::none().with_host(
            "reg.example",
            HostCreds::Basic {
                user: "u".to_string(),
                password: "SECRET-VALUE-M1".to_string(),
            },
        ),
        std::collections::HashMap::from([("reg.example".to_string(), a.uri())]),
    );
    (c, ImageRef::parse("reg.example/r:1").unwrap())
}

/// A redirects `request_path` to B; B challenges with a realm on C.
async fn challenge_from_b(a: &MockServer, b: &MockServer, c: &MockServer, request_path: &str) {
    untouched(c).await;
    Mock::given(path(request_path))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{}{request_path}", b.uri())),
        )
        .mount(a)
        .await;
    Mock::given(path(request_path))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                r#"Bearer realm="{}/token",service="c",scope="repository:r:pull""#,
                c.uri()
            ),
        ))
        .expect(1)
        .mount(b)
        .await;
}

/// M1: a 401 from a redirect target never spends A's credentials on a
/// realm that the target chose (manifest HEAD path).
#[tokio::test]
async fn challenge_from_redirect_target_refused_digest() {
    let (a, b, c) = (
        MockServer::start().await,
        MockServer::start().await,
        MockServer::start().await,
    );
    challenge_from_b(&a, &b, &c, "/v2/r/manifests/1").await;
    let (client, r) = reg_secret(&a);
    let err = client.digest(&r).await.unwrap_err().to_string();
    assert_eq!(
        err,
        "unresolved: reg.example: challenge from another origin"
    );
    assert!(!err.contains("SECRET-VALUE"));
}

/// M1, the GET path (get_authed: tags/list, manifest GET).
#[tokio::test]
async fn challenge_from_redirect_target_refused_tags() {
    let (a, b, c) = (
        MockServer::start().await,
        MockServer::start().await,
        MockServer::start().await,
    );
    challenge_from_b(&a, &b, &c, "/v2/r/tags/list").await;
    let (client, r) = reg_secret(&a);
    let err = client.list_tags(&r).await.unwrap_err().to_string();
    assert_eq!(
        err,
        "unresolved: reg.example: challenge from another origin"
    );
    assert!(!err.contains("SECRET-VALUE"));
}

/// L3: a redirect the client did not follow says so (here the 11th hop of
/// a same-origin loop on the manifest HEAD).
#[tokio::test]
async fn refused_redirect_has_clear_text() {
    let a = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(302).insert_header("location", MANIFEST))
        .mount(&a)
        .await;
    let err = registry(&a).digest(&alpine()).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "network error: 302 Found at {MANIFEST}: redirect to {} refused (more than 10 redirects)",
            a.uri()
        )
    );
}

/// Matches a request that carries the refresh token anywhere: the
/// `refresh_token` field or the secret itself in the body, the query or a
/// header.
struct CarriesRefresh;

impl Match for CarriesRefresh {
    fn matches(&self, request: &Request) -> bool {
        let leaks =
            |text: &str| text.contains("refresh_token") || text.contains("SECRET-VALUE-ACR");
        leaks(&String::from_utf8_lossy(&request.body))
            || leaks(request.url.query().unwrap_or(""))
            || request
                .headers
                .values()
                .any(|v| leaks(&String::from_utf8_lossy(v.as_bytes())))
    }
}

/// Design §6.4 / §3a (guard, green at RED): the refresh token never
/// leaves the realm's origin. A cross-origin 307 from the realm is not
/// followed (B untouched); a cross-origin 302 is followed as a GET without
/// the body, so B never sees the token.
#[tokio::test]
async fn refresh_token_not_sent_across_redirect() {
    for status in [307, 302] {
        let a = MockServer::start().await;
        let b = MockServer::start().await;
        if status == 307 {
            untouched(&b).await;
        } else {
            Mock::given(CarriesRefresh)
                .respond_with(ResponseTemplate::new(500))
                .expect(0)
                .named("refresh token delivered to B")
                .mount(&b)
                .await;
            Mock::given(any())
                .respond_with(ResponseTemplate::new(404))
                .mount(&b)
                .await;
        }
        Mock::given(method("HEAD"))
            .and(path(MANIFEST))
            .respond_with(ResponseTemplate::new(401).insert_header(
                "www-authenticate",
                format!(
                    r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
                    a.uri()
                ),
            ))
            .mount(&a)
            .await;
        Mock::given(path("/token"))
            .respond_with(
                ResponseTemplate::new(status)
                    .insert_header("location", format!("{}/token", b.uri())),
            )
            .mount(&a)
            .await;
        let c = RegistryClient::new(
            Creds::none().with_host(
                "docker.io",
                HostCreds::Refresh {
                    token: "SECRET-VALUE-ACR".into(),
                },
            ),
            std::collections::HashMap::from([("docker.io".to_string(), a.uri())]),
        );
        assert!(c.digest(&alpine()).await.is_err(), "{status}");
        b.verify().await;
    }
}

/// Review M4ab N5d: a same-origin 307 on the refresh-grant POST is
/// followed with the form (the body is buffered) and the grant completes.
#[tokio::test]
async fn refresh_post_same_origin_307_completes() {
    use wiremock::matchers::body_string_contains;
    let a = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", "Bearer tok"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .expect(1)
        .mount(&a)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                r#"Bearer realm="{}/token",service="registry.mock",scope="repository:library/alpine:pull""#,
                a.uri()
            ),
        ))
        .mount(&a)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(307).insert_header("location", format!("{}/token2", a.uri())),
        )
        .expect(1)
        .mount(&a)
        .await;
    Mock::given(method("POST"))
        .and(path("/token2"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=SECRET-VALUE-ACR"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"access_token": "tok"})),
        )
        .expect(1)
        .mount(&a)
        .await;
    let c = RegistryClient::new(
        Creds::none().with_host(
            "docker.io",
            HostCreds::Refresh {
                token: "SECRET-VALUE-ACR".into(),
            },
        ),
        std::collections::HashMap::from([("docker.io".to_string(), a.uri())]),
    );
    assert_eq!(c.digest(&alpine()).await, Ok(DIGEST.to_string()));
    a.verify().await;
}

// Plan review M8b H1 (D761): once a request left its origin, no later hop
// carries its credential again.

/// Chains as server indices (0 = A, the login's origin) after the first
/// request to A.
const CHAINS: [&[usize]; 5] = [
    &[1, 1],       // A -> B -> B
    &[1, 0, 0],    // A -> B -> A -> A
    &[1, 2, 2],    // A -> B -> C -> C
    &[0, 1, 1],    // A -> A -> B -> B
    &[0, 1, 1, 1], // A -> A -> B -> B -> B
];

async fn three_servers() -> [MockServer; 3] {
    [
        MockServer::start().await,
        MockServer::start().await,
        MockServer::start().await,
    ]
}

/// The redirect to stop `i` of `chain`.
fn to_stop(servers: &[MockServer; 3], chain: &[usize], i: usize, status: u16) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .insert_header("location", format!("{}/h{i}", servers[chain[i]].uri()))
}

/// Stop `i` of `chain` answers `/h{i}` with a redirect to the next one;
/// the last is a manifest, a tag list and a token response in one.
async fn mount_chain(servers: &[MockServer; 3], chain: &[usize], status: u16) {
    for (i, at) in chain.iter().enumerate() {
        let answer = if i + 1 < chain.len() {
            to_stop(servers, chain, i + 1, status)
        } else {
            ResponseTemplate::new(200)
                .insert_header("docker-content-digest", DIGEST)
                .set_body_json(serde_json::json!({"tags": ["1"], "token": "tok"}))
        };
        Mock::given(path(format!("/h{i}")))
            .respond_with(answer)
            .mount(&servers[*at])
            .await;
    }
}

/// The requests to the stops of a chain, in order: `{stop} {method}`, plus
/// ` LOGIN` for one with a credential header or a body.
async fn stops(servers: &[MockServer; 3]) -> Vec<String> {
    let mut out = Vec::new();
    for s in servers {
        for r in s.received_requests().await.unwrap() {
            let Some(stop) = r.url.path().strip_prefix("/h") else {
                continue;
            };
            let login = ["authorization", "private-token", "job-token"]
                .iter()
                .any(|h| r.headers.contains_key(*h))
                || !r.body.is_empty();
            out.push(format!(
                "{stop} {}{}",
                r.method,
                if login { " LOGIN" } else { "" }
            ));
        }
    }
    out.sort();
    out
}

/// What [`stops`] must show: the login only on the stops before the chain
/// first leaves A.
fn login_until_left(chain: &[usize], method: &str) -> Vec<String> {
    let left = chain.iter().position(|at| *at != 0).unwrap();
    (0..chain.len())
        .map(|i| format!("{i} {method}{}", if i < left { " LOGIN" } else { "" }))
        .collect()
}

fn login(creds: HostCreds, a: &MockServer) -> (RegistryClient, ImageRef) {
    let c = RegistryClient::new(
        Creds::none().with_host("reg.example", creds),
        std::collections::HashMap::from([("reg.example".to_string(), a.uri())]),
    );
    (c, ImageRef::parse("reg.example/r:1").unwrap())
}

fn basic() -> HostCreds {
    HostCreds::Basic {
        user: "u".to_string(),
        password: "SECRET-VALUE-H1".to_string(),
    }
}

/// A answers `/v2/…` without `Authorization` by the 401 `challenge`, and
/// with it by `signed_in`.
async fn challenge(a: &MockServer, challenge: &str, signed_in: ResponseTemplate) {
    Mock::given(wiremock::matchers::path_regex("^/v2/"))
        .and(header_exists("authorization"))
        .respond_with(signed_in)
        .mount(a)
        .await;
    Mock::given(wiremock::matchers::path_regex("^/v2/"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", challenge))
        .mount(a)
        .await;
}

fn bearer_challenge(a: &MockServer) -> String {
    format!(
        r#"Bearer realm="{}/token",service="s",scope="repository:r:pull""#,
        a.uri()
    )
}

/// The registry client: manifest HEAD and tags GET, with a Bearer token
/// and with a Basic login. The chain itself is still followed.
#[tokio::test]
async fn registry_login_never_returns_after_leaving_its_origin() {
    for chain in CHAINS {
        for status in [301, 302, 303, 307, 308] {
            for scheme in ["Bearer", "Basic"] {
                for call in ["HEAD", "GET"] {
                    let what = format!("{chain:?} {status} {scheme} {call}");
                    let s = three_servers().await;
                    let www = if scheme == "Bearer" {
                        bearer_challenge(&s[0])
                    } else {
                        r#"Basic realm="r""#.to_string()
                    };
                    challenge(&s[0], &www, to_stop(&s, chain, 0, status)).await;
                    Mock::given(path("/token"))
                        .respond_with(
                            ResponseTemplate::new(200)
                                .set_body_json(serde_json::json!({"token": "tok"})),
                        )
                        .mount(&s[0])
                        .await;
                    mount_chain(&s, chain, status).await;
                    let (c, r) = login(basic(), &s[0]);
                    if call == "HEAD" {
                        assert_eq!(c.digest(&r).await, Ok(DIGEST.to_string()), "{what}");
                    } else {
                        assert_eq!(c.list_tags(&r).await, Ok(vec!["1".to_string()]), "{what}");
                    }
                    assert_eq!(stops(&s).await, login_until_left(chain, call), "{what}");
                    // The registry answers by `Accept`: every hop asks for the same.
                    let mut accepts = Vec::new();
                    for server in &s {
                        for r in server.received_requests().await.unwrap() {
                            if r.url.path() != "/token" {
                                accepts.push(r.headers.get("accept").cloned());
                            }
                        }
                    }
                    accepts.dedup();
                    assert_eq!(accepts.len(), 1, "{what}: {accepts:?}");
                }
            }
        }
    }
}

/// The token client: the password (Basic), a stored token (Bearer) and the
/// refresh-token form. Cross-origin it follows 301–303 only.
#[tokio::test]
async fn token_endpoint_login_never_returns_after_leaving_its_origin() {
    let bearer = HostCreds::Bearer {
        token: "SECRET-VALUE-H1".to_string(),
    };
    let refresh = HostCreds::Refresh {
        token: "SECRET-VALUE-H1".into(),
    };
    for chain in CHAINS {
        for status in [301, 302, 303] {
            for creds in [basic(), bearer.clone(), refresh.clone()] {
                let what = format!("{chain:?} {status} {creds:?}");
                let s = three_servers().await;
                let manifest =
                    ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST);
                challenge(&s[0], &bearer_challenge(&s[0]), manifest).await;
                Mock::given(path("/token"))
                    .respond_with(to_stop(&s, chain, 0, status))
                    .mount(&s[0])
                    .await;
                mount_chain(&s, chain, status).await;
                let want = if matches!(creds, HostCreds::Refresh { .. }) {
                    // POST -> GET without the form on the first redirect.
                    (0..chain.len()).map(|i| format!("{i} GET")).collect()
                } else {
                    login_until_left(chain, "GET")
                };
                let (c, r) = login(creds, &s[0]);
                assert_eq!(c.digest(&r).await, Ok(DIGEST.to_string()), "{what}");
                assert_eq!(stops(&s).await, want, "{what}");
            }
        }
    }
}

/// The GitLab client, `PRIVATE-TOKEN` and `JOB-TOKEN`: the chain ends
/// where it would leave A.
#[tokio::test]
async fn gitlab_token_never_leaves_its_origin_on_a_chain() {
    for chain in CHAINS {
        for status in [301, 302, 303, 307, 308] {
            for job_token in [false, true] {
                let what = format!("{chain:?} {status} job_token {job_token}");
                let s = three_servers().await;
                Mock::given(path("/projects/g%2Fp/releases"))
                    .respond_with(to_stop(&s, chain, 0, status))
                    .mount(&s[0])
                    .await;
                mount_chain(&s, chain, status).await;
                let token = Some("glpat-SECRET-VALUE-H1".to_string());
                let c = GitLabClient::new(s[0].uri(), token, job_token);
                let err = c.releases("g/p").await.unwrap_err().to_string();
                assert!(
                    err.ends_with("refused (credentials stay on their origin)"),
                    "{what}: {err}"
                );
                let mut want = login_until_left(chain, "GET");
                want.retain(|stop| stop.ends_with("LOGIN"));
                assert_eq!(stops(&s).await, want, "{what}");
            }
        }
    }
}

/// RUSTSEC-2026-0592: `Url::origin()` of url <= 2.5.8 recursed once per
/// `blob:` prefix, and the refusal text takes the origin of the server's
/// `Location`. A stack overflow aborts the whole process, so the lookup runs
/// in a child process (this test binary, this test only) on a small stack.
#[test]
fn deeply_nested_blob_redirect_is_refused() {
    const NAME: &str = "deeply_nested_blob_redirect_is_refused";
    const CHILD: &str = "PIN_TEST_NESTED_BLOB_CHILD";
    if std::env::var_os(CHILD).is_some() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(nested_blob_redirect());
            })
            .unwrap()
            .join()
            .unwrap();
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "child {}:\n{stdout}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

async fn nested_blob_redirect() {
    let a = MockServer::start().await;
    let location = format!("{}https://example.com/", "blob:".repeat(10_000));
    Mock::given(method("GET"))
        .and(path("/projects/g%2Fp/repository/tags/v1"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", location))
        .expect(1)
        .mount(&a)
        .await;
    let c = GitLabClient::new(a.uri(), None, false);
    let err = c.resolve("g/p", "v1").await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "gitlab api: 302 Found: redirect to null refused (credentials stay on their origin)"
    );
}

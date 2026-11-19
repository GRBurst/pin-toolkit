//! M4a Task 3 — challenge-driven registry auth against wiremock:
//! GHCR bearer-PAT, ECR-public anonymous, ACR identitytoken (refresh
//! token), JFrog Basic challenge, no-credentials fail-loud paths, and the
//! unchanged no-challenge 401 error.

use pin_core::oci::image_ref::ImageRef;
use pin_core::oci::registry::{Creds, HostCreds, RegistryClient};
use wiremock::matchers::{
    basic_auth, body_string_contains, header, header_exists, method, path, query_param,
};
use wiremock::{Match, Mock, MockServer, Request, ResponseTemplate};

// M1 lesson: wiremock 0.6.5 has no 2-arg header matcher — the NoAuthorization
// matcher below matches only when the Authorization header is ABSENT.
struct NoAuthorization;

impl Match for NoAuthorization {
    fn matches(&self, request: &Request) -> bool {
        !request.headers.contains_key("authorization")
    }
}

const D1: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
const D2: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
const D3: &str = "sha256:3333333333333333333333333333333333333333333333333333333333333333";
const D4: &str = "sha256:4444444444444444444444444444444444444444444444444444444444444444";

fn client_for(server: &MockServer, host: &str, creds: Creds) -> RegistryClient {
    RegistryClient::new(
        creds,
        std::collections::HashMap::from([(host.to_string(), server.uri())]),
    )
}

/// A fresh temp home dir with a `.docker/config.json` (M1 test pattern).
/// Unique per call: tests run in parallel threads of one process, so the
/// name carries a process-wide counter (a clock reading can repeat).
fn home_with_config(json: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let home = std::env::temp_dir().join(format!(
        "pin-ci-hosts-{}-{n}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(home.join(".docker")).unwrap();
    std::fs::write(home.join(".docker").join("config.json"), json).unwrap();
    home
}

#[tokio::test]
async fn ghcr_bearer_pat_flow() {
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="ghcr.io",scope="repository:org/img:pull""#,
        server.uri()
    );
    // Anonymous probe → 401 + ghcr-style challenge.
    Mock::given(method("HEAD"))
        .and(path("/v2/org/img/manifests/1.0"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    // Token request must carry the PAT as Bearer.
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(header("authorization", "Bearer pat-123"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": "ghcr-tok" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/v2/org/img/manifests/1.0"))
        .and(header("authorization", "Bearer ghcr-tok"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D1))
        .mount(&server)
        .await;
    let c = client_for(
        &server,
        "ghcr.io",
        Creds::none().with_host(
            "ghcr.io",
            HostCreds::Bearer {
                token: "pat-123".into(),
            },
        ),
    );
    let r = ImageRef::parse("ghcr.io/org/img:1.0").unwrap();
    assert_eq!(c.digest(&r).await.unwrap(), D1);
}

#[tokio::test]
async fn ecr_public_anon_flow() {
    let server = MockServer::start().await;
    // ECR public: realm with trailing slash, service public.ecr.aws, scope "aws".
    let challenge = format!(
        r#"Bearer realm="{}/token/",service="public.ecr.aws",scope="aws""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .and(path("/v2/nginx/nginx/manifests/latest"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    // Anonymous token request (NO Authorization header).
    Mock::given(method("GET"))
        .and(path("/token/"))
        .and(NoAuthorization)
        .and(query_param("service", "public.ecr.aws"))
        .and(query_param("scope", "aws"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": "ecr-anon" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/v2/nginx/nginx/manifests/latest"))
        .and(header("authorization", "Bearer ecr-anon"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D2))
        .mount(&server)
        .await;
    let c = client_for(&server, "public.ecr.aws", Creds::none());
    let r = ImageRef::parse("public.ecr.aws/nginx/nginx:latest").unwrap();
    assert_eq!(c.digest(&r).await.unwrap(), D2);
}

/// The exact `az acr login` entry (design §6.4): a placeholder `auth`
/// next to the identitytoken, which wins.
const ACR_ENTRY: &str = r#"{"auths":{"myreg.azurecr.io":{
    "auth":"MDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAwOg==",
    "identitytoken":"SECRET-VALUE-ACR"}}}"#;

/// Host `myreg.azurecr.io` (served by `server`) challenges `app` for a
/// Bearer token at `{server}/oauth2/token`.
async fn acr_challenge(server: &MockServer) {
    let challenge = format!(
        r#"Bearer realm="{}/oauth2/token",service="myreg.azurecr.io",scope="repository:app:pull""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .and(path("/v2/app/manifests/1"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(server)
        .await;
    // No GET fallback with a refresh token (design §6.4).
    Mock::given(method("GET"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .named("token GET with a refresh token")
        .mount(server)
        .await;
}

/// D70 (rewrites `gcp_identitytoken_flow`, which asserted the wrong
/// semantics): an identitytoken is an OAuth2 refresh token, exchanged by
/// a form POST to the realm; the access token goes on the retry.
#[tokio::test]
async fn identitytoken_refresh_flow() {
    let home = home_with_config(ACR_ENTRY);
    let server = MockServer::start().await;
    acr_challenge(&server).await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(NoAuthorization)
        .and(header("content-type", "application/x-www-form-urlencoded"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=SECRET-VALUE-ACR"))
        .and(body_string_contains("service=myreg.azurecr.io"))
        .and(body_string_contains("scope=repository%3Aapp%3Apull"))
        .and(body_string_contains("client_id=pin-toolkit"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "access_token": "acr-access" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/v2/app/manifests/1"))
        .and(header("authorization", "Bearer acr-access"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D3))
        .mount(&server)
        .await;
    let creds = Creds::load_from(Some(&home));
    assert_eq!(
        creds.for_host("myreg.azurecr.io"),
        Some(&HostCreds::Refresh {
            token: "SECRET-VALUE-ACR".into()
        })
    );
    let c = client_for(&server, "myreg.azurecr.io", creds);
    let r = ImageRef::parse("myreg.azurecr.io/app:1").unwrap();
    assert_eq!(c.digest(&r).await, Ok(D3.to_string()));
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);
}

/// Design §6.4: a denied refresh grant gives the existing denied text.
#[tokio::test]
async fn refresh_token_denied_text() {
    let home = home_with_config(ACR_ENTRY);
    let server = MockServer::start().await;
    acr_challenge(&server).await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.azurecr.io", Creds::load_from(Some(&home)));
    let r = ImageRef::parse("myreg.azurecr.io/app:1").unwrap();
    assert_eq!(
        c.digest(&r).await.unwrap_err().to_string(),
        "unresolved: myreg.azurecr.io: token denied — docker login myreg.azurecr.io"
    );
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);
}

/// Review M4ab L2: an expired or revoked refresh token comes back as
/// RFC 6749 §5.2 `400 invalid_grant`; with Refresh credentials that is
/// the denied text too (never the body). A 400 to a GET token request
/// keeps the status text.
#[tokio::test]
async fn refresh_grant_400_denied_text() {
    let home = home_with_config(ACR_ENTRY);
    let server = MockServer::start().await;
    acr_challenge(&server).await;
    Mock::given(method("POST"))
        .and(path("/oauth2/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
            "error_description": "SECRET-VALUE-BODY"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.azurecr.io", Creds::load_from(Some(&home)));
    let r = ImageRef::parse("myreg.azurecr.io/app:1").unwrap();
    assert_eq!(
        c.digest(&r).await.unwrap_err().to_string(),
        "unresolved: myreg.azurecr.io: token denied — docker login myreg.azurecr.io"
    );
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);

    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/oauth2/token",service="myreg.azurecr.io",scope="repository:app:pull""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/oauth2/token"))
        .respond_with(ResponseTemplate::new(400))
        .expect(1)
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.azurecr.io", Creds::none());
    let err = c.digest(&r).await.unwrap_err().to_string();
    assert!(
        err.starts_with("unresolved: token endpoint returned 400 Bad Request at "),
        "{err}"
    );
}

/// Design §6.4: a Basic challenge with Refresh credentials gives the
/// existing basic-login error; the refresh token is never sent.
#[tokio::test]
async fn refresh_creds_on_basic_challenge() {
    let home = home_with_config(ACR_ENTRY);
    let server = MockServer::start().await;
    Mock::given(header_exists("authorization"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .named("credentials sent on a Basic challenge")
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", r#"Basic realm="x""#),
        )
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.azurecr.io", Creds::load_from(Some(&home)));
    let r = ImageRef::parse("myreg.azurecr.io/app:1").unwrap();
    assert_eq!(
        c.digest(&r).await.unwrap_err().to_string(),
        "unresolved: myreg.azurecr.io: registry requires basic login — docker login myreg.azurecr.io"
    );
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn jfrog_basic_challenge() {
    let home = home_with_config(
        r#"{"auths":{"artifactory.example.com":{"username":"jenkins","password":"s3cret"}}}"#,
    );
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/docker/lib/alpine/manifests/3"))
        .and(NoAuthorization)
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("www-authenticate", r#"Basic realm="Artifactory Realm""#),
        )
        .mount(&server)
        .await;
    // No token round-trip: the manifest is retried directly with Basic.
    Mock::given(method("HEAD"))
        .and(path("/v2/docker/lib/alpine/manifests/3"))
        .and(header("authorization", "Basic amVua2luczpzM2NyZXQ="))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D4))
        .mount(&server)
        .await;
    let creds = Creds::load_from(Some(&home));
    let c = client_for(&server, "artifactory.example.com", creds);
    let r = ImageRef::parse("artifactory.example.com/docker/lib/alpine:3").unwrap();
    assert_eq!(c.digest(&r).await.unwrap(), D4);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn basic_challenge_no_creds() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/a/b/manifests/1"))
        .respond_with(
            ResponseTemplate::new(401)
                .insert_header("www-authenticate", r#"Basic realm="Artifactory Realm""#),
        )
        .mount(&server)
        .await;
    let c = client_for(&server, "artifactory.example.com", Creds::none());
    let r = ImageRef::parse("artifactory.example.com/a/b:1").unwrap();
    let err = c.digest(&r).await.unwrap_err().to_string();
    assert!(
        err.contains("artifactory.example.com: registry requires basic login")
            && err.contains("docker login artifactory.example.com"),
        "unexpected error: {err}"
    );
}

#[tokio::test]
async fn token_denied_no_creds() {
    // ghcr: token endpoint denies the anonymous request → hint names GITHUB_TOKEN.
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="ghcr.io",scope="repository:org/img:pull""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .and(path("/v2/org/img/manifests/1.0"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({ "errors": [{ "code": "DENIED" }] })),
        )
        .mount(&server)
        .await;
    let c = client_for(&server, "ghcr.io", Creds::none());
    let r = ImageRef::parse("ghcr.io/org/img:1.0").unwrap();
    let err = c.digest(&r).await.unwrap_err().to_string();
    assert!(
        err.contains("token denied") && err.contains("GITHUB_TOKEN"),
        "unexpected error: {err}"
    );

    // Generic host: the hint is the plain docker-login one.
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="myreg.example.com",scope="repository:a/b:pull""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .and(path("/v2/a/b/manifests/1"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.example.com", Creds::none());
    let r = ImageRef::parse("myreg.example.com/a/b:1").unwrap();
    let err = c.digest(&r).await.unwrap_err().to_string();
    assert!(
        err.contains("token denied") && err.contains("docker login myreg.example.com"),
        "unexpected error: {err}"
    );
}

/// An anonymous Bearer flow on host `h.test` whose token endpoint answers
/// `body`; the manifest answers only `Bearer x`.
async fn digest_with_token_body(body: serde_json::Value) -> Result<String, String> {
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="h.test",scope="repository:app:pull""#,
        server.uri()
    );
    Mock::given(method("HEAD"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(header("authorization", "Bearer x"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D1))
        .mount(&server)
        .await;
    let c = client_for(&server, "h.test", Creds::none());
    let r = ImageRef::parse("h.test/app:1").unwrap();
    c.digest(&r).await.map_err(|e| e.to_string())
}

/// Review M4ab L3: the first non-empty string of `access_token` (the
/// OAuth2 field, docker/distribution's preference) and `token`; a null or
/// empty field never shadows the other, and an empty token is never sent.
#[tokio::test]
async fn token_field_first_non_empty() {
    use serde_json::json;
    for body in [
        json!({ "token": null, "access_token": "x" }),
        json!({ "token": "", "access_token": "x" }),
        json!({ "access_token": "x", "token": "y" }),
        json!({ "access_token": "", "token": "x" }),
        json!({ "access_token": 1, "token": "x" }),
        json!({ "token": "x" }),
    ] {
        assert_eq!(
            digest_with_token_body(body.clone()).await,
            Ok(D1.to_string()),
            "{body}"
        );
    }
    let err = digest_with_token_body(json!({ "token": "", "access_token": "" }))
        .await
        .unwrap_err();
    assert!(
        err.starts_with("unresolved: token response has no token field: "),
        "{err}"
    );
}

#[tokio::test]
async fn no_challenge_401_unchanged() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/a/b/manifests/1"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let c = client_for(&server, "myreg.example.com", Creds::none());
    let r = ImageRef::parse("myreg.example.com/a/b:1").unwrap();
    let err = c.digest(&r).await.unwrap_err().to_string();
    // M1 error text, byte-identical.
    assert!(
        err.contains("401 without WWW-Authenticate at /v2/a/b/manifests/1"),
        "unexpected error: {err}"
    );
}

/// Review H1 (§7.3): a bearer token is bound to the registry host that
/// challenged for it. Host B challenges with the same `scope` as host A
/// (with `same_realm`, A's realm and service too); B never sees A's token,
/// and B's token request never carries A's login (B has none).
async fn token_stays_with_its_host(same_realm: bool) {
    const SCOPE: &str = "repository:org/private:pull";
    const MANIFEST: &str = "/v2/org/private/manifests/1";
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    let challenge = |realm: &MockServer| {
        format!(
            r#"Bearer realm="{}/token",service="reg.example",scope="{SCOPE}""#,
            realm.uri()
        )
    };
    let b_realm = if same_realm { &a } else { &b };
    // Mounted first, so it wins over every other mock of B.
    Mock::given(header("authorization", "Bearer tok-a"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .named("host A's token sent to host B")
        .mount(&b)
        .await;
    for (server, realm, token, digest) in [(&a, &a, "tok-a", D1), (&b, b_realm, "tok-b", D2)] {
        Mock::given(method("HEAD"))
            .and(path(MANIFEST))
            .and(NoAuthorization)
            .respond_with(
                ResponseTemplate::new(401).insert_header("www-authenticate", challenge(realm)),
            )
            .mount(server)
            .await;
        Mock::given(method("HEAD"))
            .and(path(MANIFEST))
            .and(header("authorization", format!("Bearer {token}").as_str()))
            .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", digest))
            .mount(server)
            .await;
    }
    // A's token: A's login. B's token: anonymous.
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("scope", SCOPE))
        .and(basic_auth("ua", "pa"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok-a"})),
        )
        .expect(1)
        .mount(&a)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(query_param("scope", SCOPE))
        .and(NoAuthorization)
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok-b"})),
        )
        .expect(1)
        .mount(b_realm)
        .await;
    let c = RegistryClient::new(
        Creds::none().with_host(
            "a.example",
            HostCreds::Basic {
                user: "ua".into(),
                password: "pa".into(),
            },
        ),
        std::collections::HashMap::from([
            ("a.example".to_string(), a.uri()),
            ("b.example".to_string(), b.uri()),
        ]),
    );
    let ra = ImageRef::parse("a.example/org/private:1").unwrap();
    let rb = ImageRef::parse("b.example/org/private:1").unwrap();
    assert_eq!(c.digest(&ra).await, Ok(D1.to_string()));
    assert_eq!(c.digest(&rb).await, Ok(D2.to_string()));
    a.verify().await;
    b.verify().await;
}

#[tokio::test]
async fn bearer_token_is_not_replayed_to_another_host() {
    token_stays_with_its_host(false).await;
}

#[tokio::test]
async fn identical_challenge_on_two_hosts_gets_two_tokens() {
    token_stays_with_its_host(true).await;
}

/// Design §6.2 (D69): host `repo.example` has repo-path logins for
/// `team-a` and `team-b`, and its registry challenges both repositories
/// with the same `scope="aws"`. Each repository gets the token its own
/// login obtained; a token is reused only with the credentials that
/// obtained it, so the token endpoint sees exactly 2 requests.
#[tokio::test]
async fn per_repo_creds_never_share_a_token() {
    let home = home_with_config(
        r#"{"auths":{
            "repo.example/team-a":{"username":"a","password":"pa"},
            "repo.example/team-b":{"username":"b","password":"pb"}}}"#,
    );
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="repo.example",scope="aws""#,
        server.uri()
    );
    for (repo, token, digest) in [("team-a", "TA", D1), ("team-b", "TB", D2)] {
        Mock::given(method("HEAD"))
            .and(path(format!("/v2/{repo}/app/manifests/1")))
            .and(header("authorization", format!("Bearer {token}").as_str()))
            .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", digest))
            .mount(&server)
            .await;
    }
    for (user, password, token) in [("a", "pa", "TA"), ("b", "pb", "TB")] {
        Mock::given(method("GET"))
            .and(path("/token"))
            .and(query_param("scope", "aws"))
            .and(basic_auth(user, password))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": token })),
            )
            .expect(1)
            .mount(&server)
            .await;
    }
    // Anything else (the anonymous probe, a wrong token): 401 + challenge.
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    let c = client_for(&server, "repo.example", Creds::load_from(Some(&home)));
    let ra = ImageRef::parse("repo.example/team-a/app:1").unwrap();
    let rb = ImageRef::parse("repo.example/team-b/app:1").unwrap();
    assert_eq!(c.digest(&ra).await, Ok(D1.to_string()));
    assert_eq!(c.digest(&rb).await, Ok(D2.to_string()));
    let token_requests = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == "/token")
        .count();
    assert_eq!(token_requests, 2);
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);
}

/// Review M4ab N5a: on one host with the same scope, an anonymous token
/// and one obtained with credentials are never shared, in either order:
/// 2 token requests, the anonymous one without Authorization.
#[tokio::test]
async fn anonymous_and_authenticated_never_share_a_token() {
    let home =
        home_with_config(r#"{"auths":{"repo.example/team-a":{"username":"a","password":"pa"}}}"#);
    for anonymous_first in [true, false] {
        let server = MockServer::start().await;
        let challenge = format!(
            r#"Bearer realm="{}/token",service="repo.example",scope="aws""#,
            server.uri()
        );
        for (repo, token, digest) in [("team-a", "TA", D1), ("team-b", "T0", D2)] {
            Mock::given(method("HEAD"))
                .and(path(format!("/v2/{repo}/app/manifests/1")))
                .and(header("authorization", format!("Bearer {token}").as_str()))
                .respond_with(
                    ResponseTemplate::new(200).insert_header("docker-content-digest", digest),
                )
                .mount(&server)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/token"))
            .and(basic_auth("a", "pa"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": "TA" })),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/token"))
            .and(NoAuthorization)
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": "T0" })),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("HEAD"))
            .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
            .mount(&server)
            .await;
        let c = client_for(&server, "repo.example", Creds::load_from(Some(&home)));
        let ra = ImageRef::parse("repo.example/team-a/app:1").unwrap();
        let rb = ImageRef::parse("repo.example/team-b/app:1").unwrap();
        if anonymous_first {
            assert_eq!(c.digest(&rb).await, Ok(D2.to_string()));
            assert_eq!(c.digest(&ra).await, Ok(D1.to_string()));
        } else {
            assert_eq!(c.digest(&ra).await, Ok(D1.to_string()));
            assert_eq!(c.digest(&rb).await, Ok(D2.to_string()));
        }
        server.verify().await;
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// JFrog-style Basic challenge, design §6.1: the repo-path entry
/// `H/docker-local` beats the host entry for `H/docker-local/app`.
#[tokio::test]
async fn basic_challenge_uses_repo_path_entry() {
    let home = home_with_config(
        r#"{"auths":{
            "jfrog.example":{"username":"host","password":"hp"},
            "jfrog.example/docker-local":{"username":"repo","password":"rp"}}}"#,
    );
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/docker-local/app/manifests/1"))
        .and(basic_auth("repo", "rp"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D4))
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", r#"Basic realm="x""#),
        )
        .mount(&server)
        .await;
    let c = client_for(&server, "jfrog.example", Creds::load_from(Some(&home)));
    let r = ImageRef::parse("jfrog.example/docker-local/app:1").unwrap();
    assert_eq!(c.digest(&r).await, Ok(D4.to_string()));
    let _ = std::fs::remove_dir_all(&home);
}

/// Design §6.1: a repo-path entry covers its own path only. `H/other/app`
/// and `H/docker-local2/app` (not on a segment boundary) get the host
/// entry; without a host entry they get the existing basic-login error.
#[tokio::test]
async fn repo_path_entry_not_used_for_sibling_repo() {
    for (with_host_entry, expected) in [
        (true, Ok(D4.to_string())),
        (
            false,
            Err(pin_core::oci::registry::RegError::Unresolved(
                "jfrog.example: registry requires basic login — docker login jfrog.example"
                    .to_string(),
            )),
        ),
    ] {
        let host_entry = if with_host_entry {
            r#""jfrog.example":{"username":"host","password":"hp"},"#
        } else {
            ""
        };
        let home = home_with_config(&format!(
            r#"{{"auths":{{{host_entry}
                "jfrog.example/docker-local":{{"username":"repo","password":"rp"}}}}}}"#
        ));
        let server = MockServer::start().await;
        Mock::given(basic_auth("repo", "rp"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .named("repo-path entry sent for a sibling repository")
            .mount(&server)
            .await;
        Mock::given(method("HEAD"))
            .and(basic_auth("host", "hp"))
            .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D4))
            .mount(&server)
            .await;
        Mock::given(method("HEAD"))
            .respond_with(
                ResponseTemplate::new(401).insert_header("www-authenticate", r#"Basic realm="x""#),
            )
            .mount(&server)
            .await;
        let c = client_for(&server, "jfrog.example", Creds::load_from(Some(&home)));
        for image in [
            "jfrog.example/other/app:1",
            "jfrog.example/docker-local2/app:1",
        ] {
            let r = ImageRef::parse(image).unwrap();
            assert_eq!(c.digest(&r).await, expected, "{image}");
        }
        server.verify().await;
        let _ = std::fs::remove_dir_all(&home);
    }
}

/// Design §6.5 end to end: `credsStore` answers a Basic challenge with the
/// server it got on stdin; the unchallenged host's `credHelpers` entry
/// never runs (a helper runs only after a challenge from its host).
#[cfg(unix)]
#[tokio::test]
async fn credsstore_helper_end_to_end() {
    use std::os::unix::fs::PermissionsExt;
    let home = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("registry-hosts-helper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(home.join(".docker")).unwrap();
    std::fs::write(
        home.join(".docker/config.json"),
        r#"{"credsStore":"store","credHelpers":{"quiet.example":"quiet"}}"#,
    )
    .unwrap();
    for (name, body) in [
        (
            "store",
            r#"s=$(cat); touch "$HOME/store-ran"; printf '{"Username":"%s","Secret":"hs"}' "$s""#,
        ),
        (
            "quiet",
            r#"touch "$HOME/quiet-ran"; printf '{"Username":"q","Secret":"qs"}'"#,
        ),
    ] {
        let path = bin.join(format!("docker-credential-{name}"));
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // PATH = the helper dir + the test process's absolute dirs (cat, touch).
    let tools = std::env::var("PATH").unwrap_or_default();
    let dirs = std::iter::once(bin.clone())
        .chain(std::env::split_paths(&tools).filter(|d| d.is_absolute()));
    let search = std::env::join_paths(dirs).unwrap().into_string().unwrap();
    let vars = std::collections::BTreeMap::from([
        ("HOME".to_string(), home.display().to_string()),
        ("PATH".to_string(), search),
    ]);
    let loc = pin_core::run::CredLocations::from_vars(&vars);
    let creds = Creds::load(Some(&home), &loc, |_| None);

    let challenged = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/team/app/manifests/1"))
        .and(basic_auth("helper.example", "hs"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D4))
        .mount(&challenged)
        .await;
    Mock::given(method("HEAD"))
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", r#"Basic realm="x""#),
        )
        .mount(&challenged)
        .await;
    let quiet = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/app/manifests/1"))
        .and(NoAuthorization)
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", D1))
        .mount(&quiet)
        .await;
    let c = RegistryClient::new(
        creds,
        std::collections::HashMap::from([
            ("helper.example".to_string(), challenged.uri()),
            ("quiet.example".to_string(), quiet.uri()),
        ]),
    );
    let r = ImageRef::parse("quiet.example/app:1").unwrap();
    assert_eq!(c.digest(&r).await, Ok(D1.to_string()));
    let r = ImageRef::parse("helper.example/team/app:1").unwrap();
    assert_eq!(c.digest(&r).await, Ok(D4.to_string()));
    assert!(home.join("store-ran").exists(), "the store never ran");
    assert!(
        !home.join("quiet-ran").exists(),
        "an unchallenged host's helper ran"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// N3 (review M7): a chart manifest GET is authenticated with the login of
/// its chart repository (`ghcr.io/org/charts`, a repo-path key), not an
/// unrelated host entry: the challenge is answered with that Basic login,
/// and the Bearer token it obtains is the one the manifest GET is retried with.
#[tokio::test]
async fn chart_manifest_uses_the_repo_scoped_login() {
    let home = home_with_config(
        r#"{"auths":{
            "ghcr.io/org/other":{"username":"o","password":"po"},
            "ghcr.io/org/charts":{"username":"c","password":"pc"}}}"#,
    );
    let server = MockServer::start().await;
    let challenge = format!(
        r#"Bearer realm="{}/token",service="ghcr.io",scope="repository:org/charts/app:pull""#,
        server.uri()
    );
    let manifest = format!(
        r#"{{"schemaVersion":2,"config":{{"mediaType":"application/vnd.cncf.helm.config.v1+json","digest":"sha256:{}","size":1}},"layers":[]}}"#,
        "1".repeat(64)
    );
    Mock::given(method("GET"))
        .and(path("/v2/org/charts/app/manifests/1.0.0"))
        .and(header("authorization", "Bearer TC"))
        .respond_with(ResponseTemplate::new(200).set_body_string(manifest))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .and(basic_auth("c", "pc"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "token": "TC" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    // Anything else (the anonymous probe, a wrong token): 401 + challenge.
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).insert_header("www-authenticate", &challenge))
        .mount(&server)
        .await;
    let c = client_for(&server, "ghcr.io", Creds::load_from(Some(&home)));
    let r = pin_core::oci::ChartRef::parse("oci://ghcr.io/org/charts/app:1.0.0")
        .unwrap()
        .image_ref(Some("1.0.0"));
    let got = c.chart_digest(&r).await;
    assert!(got.is_ok(), "{got:?}");
    server.verify().await;
    let _ = std::fs::remove_dir_all(&home);
}

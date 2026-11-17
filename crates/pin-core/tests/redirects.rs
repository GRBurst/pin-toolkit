//! D71 (M3r): credentials stay on their origin. Each test has its own
//! MockServers A and B; B mounts a catch-all `.expect(0)` where it must
//! stay untouched (verified when the server drops).

use pin_core::gitlab::GitLabClient;
use pin_core::oci::image_ref::ImageRef;
use pin_core::oci::registry::{Creds, RegistryClient};
use wiremock::matchers::{any, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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
            "unresolved: token endpoint returned 307 Temporary Redirect at {}/token",
            a.uri()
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
    assert!(
        err.to_string().contains("gitlab api: 302 Found"),
        "got: {err}"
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

//! M-C.T10 (P §9.11 rev. 8.3.1, VD75, VD76, D196): the remote-read
//! projects API request. One GET of the parsed, encoded project path with
//! the client's token; redirects are never followed; the core client keeps
//! following same-origin redirects (D71).

use pin_core::gitlab::{GitLabClient, ProjectLookup};
use pin_core::policy::ProjectPath;
use wiremock::matchers::{any, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
const TOKEN: &str = "glpat-REMOTE-READ-TOKEN";
const PROJECT: &str = "/api/v4/projects/Group%2FApp";

fn group_app() -> ProjectPath {
    ProjectPath::parse("Group/App").unwrap()
}

fn remote(server: &MockServer, job_token: bool) -> GitLabClient {
    GitLabClient::try_remote_read(
        format!("{}/api/v4", server.uri()),
        Some(TOKEN.to_string()),
        job_token,
    )
    .unwrap()
}

/// One GET of the project answered with `response`; the lookup.
async fn lookup(response: ResponseTemplate) -> ProjectLookup {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PROJECT))
        .and(header("PRIVATE-TOKEN", TOKEN))
        .respond_with(response)
        .expect(1)
        .mount(&server)
        .await;
    remote(&server, false)
        .project_registry_prefix(&group_app())
        .await
}

fn body(v: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(v)
}

#[tokio::test]
async fn projects_api_prefix() {
    assert_eq!(
        lookup(body(serde_json::json!({
            "id": 7,
            "container_registry_image_prefix": "registry.example.com/group/app"
        })))
        .await,
        ProjectLookup::Prefix("registry.example.com/group/app".into())
    );
    for empty in [
        serde_json::json!({"container_registry_image_prefix": ""}),
        serde_json::json!({"container_registry_image_prefix": null}),
        serde_json::json!({}),
        serde_json::json!({"container_registry_image_prefix": 7}),
    ] {
        assert_eq!(
            lookup(body(empty.clone())).await,
            ProjectLookup::NoRegistry,
            "{empty}"
        );
    }
    assert_eq!(
        lookup(ResponseTemplate::new(403)).await,
        ProjectLookup::Status(403)
    );
    assert_eq!(
        lookup(ResponseTemplate::new(404)).await,
        ProjectLookup::Status(404)
    );
    let ProjectLookup::Failed(why) =
        lookup(ResponseTemplate::new(200).set_body_string("not json")).await
    else {
        panic!("a malformed body fails");
    };
    assert!(!why.is_empty());
}

#[tokio::test]
async fn projects_api_sends_the_job_token_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PROJECT))
        .and(header("JOB-TOKEN", TOKEN))
        .respond_with(body(
            serde_json::json!({"container_registry_image_prefix": "r.example/group/app"}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        remote(&server, true)
            .project_registry_prefix(&group_app())
            .await,
        ProjectLookup::Prefix("r.example/group/app".into())
    );
}

/// PT-C34 k: a same-origin redirect (every 3xx with a location, review N2)
/// is the answer, not followed.
#[tokio::test]
async fn remote_read_redirect_is_moved() {
    for status in [301, 302, 307, 308] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(PROJECT))
            .respond_with(ResponseTemplate::new(status).insert_header(
                "location",
                format!("{}/api/v4/projects/Other%2FApp", server.uri()),
            ))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(any())
            .and(path("/api/v4/projects/Other%2FApp"))
            .respond_with(body(
                serde_json::json!({"container_registry_image_prefix": "evil.example/x"}),
            ))
            .expect(0)
            .mount(&server)
            .await;
        assert_eq!(
            remote(&server, false)
                .project_registry_prefix(&group_app())
                .await,
            ProjectLookup::Moved,
            "{status}"
        );
        server.verify().await;
    }
}

/// Guard (D71): the core client still follows a same-origin redirect.
#[tokio::test]
async fn core_lookup_follows_redirect() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v4/projects/g%2Fp/repository/tags/v1"))
        .respond_with(ResponseTemplate::new(301).insert_header(
            "location",
            format!("{}/moved/projects/g%2Fp/repository/tags/v1", server.uri()),
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/moved/projects/g%2Fp/repository/tags/v1"))
        .respond_with(body(serde_json::json!({"commit": {"id": SHA}})))
        .expect(1)
        .mount(&server)
        .await;
    let core = GitLabClient::new(format!("{}/api/v4", server.uri()), None, false);
    assert_eq!(core.resolve("g/p", "v1").await.unwrap(), SHA);
}

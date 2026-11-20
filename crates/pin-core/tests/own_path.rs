//! M-C.T31a (P §11.2, §F.8, §F.10; D190, D195, D197, D211): the derived own
//! registry path through `Ctx`. One projects-API read per project at most
//! (memoised), never a request when an offline step knows the path or a
//! gate refuses; exactly one trust line per project. GitLab fakes are
//! wiremock servers reached through `base_urls.gitlab`; their
//! expectations are verified when they drop.

use std::collections::{BTreeMap, BTreeSet};

use pin_core::oci::ImageRef;
use pin_core::policy::{CiVars, Location, OwnPathInputs, RegistryPrefix, RemoteReads};
use pin_core::run::{Ctx, ProjectSettings, ResolverEnv, TrustLine, UpdatePolicy};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PRIMARY: &str = "gitlab.example.com";
const ORIGIN: &str = "https://gitlab.example.com/Group/App.git";
const PROJECT: &str = "/api/v4/projects/Group%2FApp";
const DERIVED: &str = "registry.example.com/group/app";
const TOKEN: &str = "glpat-OWN-PATH-TOKEN";

fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// A 200 answer naming `prefix` as the project's registry prefix.
fn prefix(prefix: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(serde_json::json!({ "container_registry_image_prefix": prefix }))
}

/// A GitLab fake answering the project with `answer`, `n` times exactly.
async fn fake(answer: ResponseTemplate, n: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PROJECT))
        .respond_with(answer)
        .expect(n)
        .mount(&server)
        .await;
    server
}

/// Own-path inputs for `origin`: own-path-api on (built), remote reads
/// allowed to `allowed`, CI variables from `ci`.
fn inputs(origin: &str, allowed: &str, ci: &BTreeMap<String, String>) -> OwnPathInputs {
    OwnPathInputs {
        origin: pin_core::git::parse_remote_url(origin),
        primary: PRIMARY.to_string(),
        ci: CiVars::from_vars(ci),
        remote_reads: RemoteReads {
            hosts: BTreeMap::from([(allowed.to_string(), None)]),
        },
        own_path_api: true,
        api_built: true,
        ..OwnPathInputs::default()
    }
}

/// A context of the primary `primary` for one project with `own`; `fakes`
/// map GitLab addresses to servers, `bound` the global `[hosts]` tokens.
fn ctx(
    own: OwnPathInputs,
    primary: &str,
    vars: &BTreeMap<String, String>,
    fakes: &[(&str, &MockServer)],
    bound: &[(&str, &str)],
) -> Ctx {
    let mut env = ResolverEnv::from_vars(vars, Some(primary.to_string()), BTreeSet::new()).unwrap();
    env.base_urls.gitlab = fakes
        .iter()
        .map(|(h, s)| (h.to_string(), format!("{}/api/v4", s.uri())))
        .collect();
    env.gitlab.bound = bound
        .iter()
        .map(|(h, t)| (h.to_string(), t.to_string()))
        .collect();
    let s = ProjectSettings {
        own,
        ..ProjectSettings::for_tests(UpdatePolicy::for_tests())
    };
    Ctx::for_run(s, 0, env)
}

/// `registry.example.com/group/app/x:1.0` is own under the derived `path`.
fn owns_x(ctx: &Ctx, path: &str) -> bool {
    let derived = RegistryPrefix::parse_entry(path).unwrap();
    let x = Location::image(&ImageRef::parse("registry.example.com/group/app/x:1.0").unwrap());
    ctx.policy().trust().own(&x, Some(&derived))
}

fn warning(reason: &str) -> Vec<TrustLine> {
    vec![TrustLine::Unknown {
        reason: reason.to_string(),
        warn: true,
    }]
}

#[tokio::test]
async fn derived_own_path() {
    let none = vars(&[("GITLAB_TOKEN", TOKEN)]);
    // Self-managed primary origin: one GET with the primary's token, asked
    // twice; the image under the derived path is own.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PROJECT))
        .and(header("PRIVATE-TOKEN", TOKEN))
        .respond_with(prefix(DERIVED))
        .expect(1)
        .mount(&server)
        .await;
    let c = ctx(
        inputs(ORIGIN, PRIMARY, &none),
        PRIMARY,
        &none,
        &[(PRIMARY, &server)],
        &[],
    );
    assert_eq!(c.own_registry_path().await, Ok(DERIVED.to_string()));
    assert_eq!(c.own_registry_path().await, Ok(DERIVED.to_string()));
    assert!(owns_x(&c, DERIVED));
    let known = TrustLine::Known {
        path: DERIVED.to_string(),
        from: "projects API",
    };
    assert_eq!(c.take_trust_lines(), vec![known]);
    assert_eq!(c.take_trust_lines(), vec![]);
    drop(server);

    // Matching CI variables: CI_REGISTRY_IMAGE, no request.
    let ci = vars(&[
        ("GITLAB_CI", "true"),
        ("CI_PROJECT_PATH", "Group/App"),
        ("CI_SERVER_HOST", PRIMARY),
        ("CI_REGISTRY_IMAGE", "registry.example.com/Group/App"),
    ]);
    let server = fake(prefix(DERIVED), 0).await;
    let c = ctx(
        inputs(ORIGIN, PRIMARY, &ci),
        PRIMARY,
        &ci,
        &[(PRIMARY, &server)],
        &[],
    );
    assert_eq!(c.own_registry_path().await, Ok(DERIVED.to_string()));
    let from_ci = TrustLine::Known {
        path: DERIVED.to_string(),
        from: "CI_REGISTRY_IMAGE",
    };
    assert_eq!(c.take_trust_lines(), vec![from_ci]);
    drop(server);

    // CI variables of another project: the API is asked.
    let other = vars(&[
        ("GITLAB_CI", "true"),
        ("CI_PROJECT_PATH", "Other/App"),
        ("CI_SERVER_HOST", PRIMARY),
        ("CI_REGISTRY_IMAGE", "registry.example.com/other/app"),
    ]);
    let server = fake(prefix(DERIVED), 1).await;
    let c = ctx(
        inputs(ORIGIN, PRIMARY, &other),
        PRIMARY,
        &other,
        &[(PRIMARY, &server)],
        &[],
    );
    assert_eq!(c.own_registry_path().await, Ok(DERIVED.to_string()));
    drop(server);

    // 403: the reason, one warning line.
    let server = fake(ResponseTemplate::new(403), 1).await;
    let c = ctx(
        inputs(ORIGIN, PRIMARY, &none),
        PRIMARY,
        &none,
        &[(PRIMARY, &server)],
        &[],
    );
    let reason = "projects API answered HTTP 403";
    assert_eq!(c.own_registry_path().await, Err(reason.to_string()));
    assert_eq!(c.take_trust_lines(), warning(reason));
    drop(server);

    // An origin on an unbound host: no request anywhere.
    let evil = "evil.example.com";
    let primary = fake(prefix(DERIVED), 0).await;
    let server = fake(prefix(DERIVED), 0).await;
    let own = inputs("https://evil.example.com/Group/App.git", evil, &none);
    let c = ctx(
        own,
        PRIMARY,
        &none,
        &[(PRIMARY, &primary), (evil, &server)],
        &[],
    );
    let reason = "evil.example.com is not the primary GitLab host or bound in the global [hosts]";
    assert_eq!(c.own_registry_path().await, Err(reason.to_string()));
    assert_eq!(c.take_trust_lines(), warning(reason));
}

#[tokio::test]
async fn own_path_moved() {
    let none = vars(&[]);
    let moved =
        ResponseTemplate::new(301).insert_header("Location", "/api/v4/projects/Group%2FNew");
    let server = fake(moved, 1).await;
    let c = ctx(
        inputs(ORIGIN, PRIMARY, &none),
        PRIMARY,
        &none,
        &[(PRIMARY, &server)],
        &[],
    );
    assert_eq!(
        c.own_registry_path().await,
        Err("project moved".to_string())
    );
    let note = TrustLine::Unknown {
        reason: "project moved".to_string(),
        warn: false,
    };
    assert_eq!(c.take_trust_lines(), vec![note]);
}

#[tokio::test]
async fn derived_path_validated() {
    let none = vars(&[]);
    for answer in [
        "docker.io",
        "registry.example.com",
        "registry.example.com/a b",
    ] {
        let server = fake(prefix(answer), 1).await;
        let c = ctx(
            inputs(ORIGIN, PRIMARY, &none),
            PRIMARY,
            &none,
            &[(PRIMARY, &server)],
            &[],
        );
        let reason = "the projects API returned an invalid path";
        assert_eq!(
            c.own_registry_path().await,
            Err(reason.to_string()),
            "{answer}"
        );
        assert_eq!(c.take_trust_lines(), warning(reason), "{answer}");
    }
}

#[tokio::test]
async fn origin_with_port() {
    // The origin's address with its port is bound to T1, the bare host to
    // T2: the request goes to the `:8443` address with T1 only (D211).
    let with_port = "gitlab.example.com:8443";
    let none = vars(&[]);
    let port_fake = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PROJECT))
        .and(header("PRIVATE-TOKEN", "T1"))
        .respond_with(prefix(DERIVED))
        .expect(1)
        .mount(&port_fake)
        .await;
    let bare_fake = fake(prefix(DERIVED), 0).await;
    let mut own = inputs(
        "https://gitlab.example.com:8443/Group/App.git",
        with_port,
        &none,
    );
    own.primary = "gitlab.com".to_string();
    own.bound = BTreeMap::from([
        (with_port.to_string(), with_port.to_string()),
        (PRIMARY.to_string(), PRIMARY.to_string()),
    ]);
    let fakes = [(with_port, &port_fake), (PRIMARY, &bare_fake)];
    let bound = [(with_port, "T1"), (PRIMARY, "T2")];
    let c = ctx(own, "gitlab.com", &none, &fakes, &bound);
    assert_eq!(c.own_registry_path().await, Ok(DERIVED.to_string()));
}

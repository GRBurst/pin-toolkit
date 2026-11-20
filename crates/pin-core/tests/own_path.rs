//! M-C.T31a/T31b (P §11.2, §11.3, §F.8, §F.10; D190, D194, D195, D197,
//! D211): the derived own registry path through `Ctx`, `whose` and trusted
//! destinations. One projects-API read per project at most (memoised),
//! never a request when an offline step knows the path, a gate refuses, an
//! offline trust input matches or no rule needs `whose`; exactly one trust
//! line per project. GitLab fakes are wiremock servers reached through
//! `base_urls.gitlab`; their expectations are verified when they drop.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use pin_core::oci::ImageRef;
use pin_core::policy::{
    BaseSettings, CiVars, Location, OwnPathInputs, Policy, RegistryPrefix, RemoteReads, Rule,
    Settings, Style, Trust, What, Where, Whose,
};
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
    // T38 N1: a path on a public registry is no own registry path.
    for answer in ["docker.io/library/x", "registry.gitlab.com/g/p"] {
        let server = fake(prefix(answer), 1).await;
        let c = ctx(
            inputs(ORIGIN, PRIMARY, &none),
            PRIMARY,
            &none,
            &[(PRIMARY, &server)],
            &[],
        );
        let reason = "the projects API returned a public registry";
        let got = c.own_registry_path().await;
        assert_eq!(got, Err(reason.to_string()), "{answer}");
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

fn image(s: &str) -> Location {
    Location::image(&ImageRef::parse(s).unwrap())
}

fn entry(s: &str) -> RegistryPrefix {
    RegistryPrefix::parse_entry(s).unwrap()
}

/// A repo rule (rank 1) selecting `what` and `whose` with `set`.
fn rule(what: Option<&str>, whose: Option<Whose>, set: Settings) -> Rule {
    let what = what.map(|w| What::parse(w).unwrap());
    let n = u8::from(what.is_some()) + u8::from(whose.is_some());
    Rule {
        what,
        where_: None,
        whose,
        set,
        key: (1, n, 0, 0),
        label: "pin.rules[0] in repo".to_string(),
    }
}

fn off() -> Settings {
    Settings {
        style: Some(Style::Off),
        ..Settings::NONE
    }
}

fn policy(rules: Vec<Rule>, trust: Trust) -> Policy {
    let base = BaseSettings {
        style: Style::Digest,
        update: UpdatePolicy::for_tests(),
    };
    Policy::new(base, rules, Arc::new(trust))
}

/// A project on the primary whose own path needs the projects API.
fn asking(server: &MockServer) -> Ctx {
    let none = vars(&[]);
    ctx(
        inputs(ORIGIN, PRIMARY, &none),
        PRIMARY,
        &none,
        &[(PRIMARY, server)],
        &[],
    )
}

#[tokio::test]
async fn trusted_destination_excludes_pin_own() {
    // PT-C20 core: `pin.own` makes an image own, never a trusted
    // destination; trusted-registries and the derived path do both.
    let ci = vars(&[
        ("GITLAB_CI", "true"),
        ("CI_PROJECT_PATH", "Group/App"),
        ("CI_SERVER_HOST", PRIMARY),
        ("CI_REGISTRY_IMAGE", DERIVED),
    ]);
    let trust = Trust {
        registries: vec![entry("registry.example.com/trusted")],
        own_extra: vec![entry("registry.example.com/team")],
        ..Trust::default()
    };
    let c = ctx(inputs(ORIGIN, PRIMARY, &ci), PRIMARY, &ci, &[], &[])
        .with_policy(policy(vec![], trust));
    let team = image("registry.example.com/team/app:1.0");
    assert_eq!(c.whose(Some(&team)).await, Whose::Own);
    assert!(!c.trusted_destination(&team).await);
    for ours in [
        "registry.example.com/trusted/app:1.0",
        "registry.example.com/group/app/x:1.0",
    ] {
        assert_eq!(c.whose(Some(&image(ours))).await, Whose::Own, "{ours}");
        assert!(c.trusted_destination(&image(ours)).await, "{ours}");
    }
    let other = image("registry.example.com/other/app:1.0");
    assert_eq!(c.whose(Some(&other)).await, Whose::ThirdParty);
    assert!(!c.trusted_destination(&other).await);
}

#[tokio::test]
async fn ours_gitlab_server_core() {
    // PT-C19: a component on the project's (bound) GitLab server is own
    // and trusted; without that server, or on gitlab.com, neither.
    let none = vars(&[]);
    let component = Location::project(PRIMARY, "group/components");
    let server = Trust {
        gitlab_server: Some((PRIMARY.to_string(), None)),
        ..Trust::default()
    };
    let saas = Trust {
        gitlab_server: Some(("gitlab.com".to_string(), None)),
        ..Trust::default()
    };
    let cases = [
        (server, component.clone(), true),
        (Trust::default(), component, false),
        (
            saas,
            Location::project("gitlab.com", "group/components"),
            false,
        ),
    ];
    for (trust, l, ours) in cases {
        let c = ctx(OwnPathInputs::default(), PRIMARY, &none, &[], &[])
            .with_policy(policy(vec![], trust));
        let whose = if ours { Whose::Own } else { Whose::ThirdParty };
        assert_eq!(c.whose(Some(&l)).await, whose, "{l:?}");
        assert_eq!(c.trusted_destination(&l).await, ours, "{l:?}");
        assert_eq!(c.take_trust_lines(), vec![], "{l:?}");
    }
}

#[tokio::test]
async fn whose_offline_first() {
    // A trusted-registries or pin.own match never asks the projects API.
    let server = fake(prefix(DERIVED), 0).await;
    let trust = Trust {
        registries: vec![entry("registry.example.com/trusted")],
        own_extra: vec![entry("registry.example.com/team")],
        ..Trust::default()
    };
    let c = asking(&server).with_policy(policy(vec![], trust));
    let trusted = image("registry.example.com/trusted/app:1.0");
    assert_eq!(c.whose(Some(&trusted)).await, Whose::Own);
    assert!(c.trusted_destination(&trusted).await);
    let team = image("registry.example.com/team/app:1.0");
    assert_eq!(c.whose(Some(&team)).await, Whose::Own);
    assert_eq!(c.take_trust_lines(), vec![]);
}

#[tokio::test]
async fn no_whose_rule_no_request() {
    // D194, review M6: without a rule that needs `whose` for the decided
    // plugin/kind, no request and no trust line.
    let unmatched = image("registry.example.com/group/app/x:1.0");
    let update = Settings {
        update: Some(true),
        ..Settings::NONE
    };
    let rule_sets = [
        vec![rule(Some("gitlab-ci:include"), None, off())],
        vec![rule(Some("helm"), Some(Whose::Own), update)],
    ];
    for rules in rule_sets {
        let server = fake(prefix(DERIVED), 0).await;
        let c = asking(&server).with_policy(policy(rules, Trust::default()));
        let d = c
            .decide("gitlab-ci", "image", Where::Literal, Some(&unmatched))
            .await;
        assert_eq!(d.style, Style::Digest);
        assert_eq!(c.take_trust_lines(), vec![]);
    }
    // Control: a `whose` rule for the kind asks once; the image under the
    // derived path is own.
    let server = fake(prefix(DERIVED), 1).await;
    let rules = vec![rule(Some("gitlab-ci:image"), Some(Whose::Own), off())];
    let c = asking(&server).with_policy(policy(rules, Trust::default()));
    let d = c
        .decide("gitlab-ci", "image", Where::Literal, Some(&unmatched))
        .await;
    assert_eq!(d.style, Style::Off);
    assert_eq!(c.take_trust_lines().len(), 1);
}

//! D31 + D37 through the binary path (spec §7.3, §9 M5d gate, P-token):
//! env map → `fold` → `ResolverEnv::from_vars` → `auth_for` → the wire.
//! A = `gitlab.example.com`, B = `gitlab.com`, two wiremock servers reached
//! through `tune`. The include resolves on the primary host, the component
//! on its own host. Mocks that must never match are mounted first with
//! `expect(0)`; expectations are verified when the servers drop.
#![cfg(feature = "gitlab-ci")]

mod support;

use std::collections::BTreeMap;

use serde_json::json;
use support::{repo, run_tuned, write};
use wiremock::matchers::{header, header_exists, method, path_regex, query_param};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

const A: &str = "gitlab.example.com";
const B: &str = "gitlab.com";
const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
/// The branch lookups of `g/p@main` (include) and `g/q@main` (component)
/// after the tag lookups (wiremock's 404): a job token uses the list
/// endpoint (`?search=main`, exact name), every other client the
/// single-branch endpoint (`pin_core::gitlab`).
const SINGLE: &str = r"^/projects/g%2F[pq]/repository/branches/main$";
const LIST: &str = r"^/projects/g%2F[pq]/repository/branches$";

fn branch(job: bool) -> MockBuilder {
    if job {
        Mock::given(method("GET"))
            .and(path_regex(LIST))
            .and(query_param("search", "main"))
    } else {
        Mock::given(method("GET")).and(path_regex(SINGLE))
    }
}

fn ok(job: bool) -> ResponseTemplate {
    let commit = json!({"id": SHA});
    ResponseTemplate::new(200).set_body_json(if job {
        json!([{"name": "main", "commit": commit}])
    } else {
        json!({"commit": commit})
    })
}

/// A request carrying `name` must never arrive at `server`.
async fn forbid(server: &MockServer, name: &'static str) {
    Mock::given(method("GET"))
        .and(header_exists(name))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(server)
        .await;
}

/// Branch lookups at `server` succeed only with `name: value`, at least once.
async fn require(server: &MockServer, name: &'static str, value: &'static str) {
    let job = name == "JOB-TOKEN";
    branch(job)
        .and(header(name, value))
        .respond_with(ok(job))
        .expect(1..)
        .mount(server)
        .await;
}

/// Anonymous branch lookups at `server` succeed.
async fn allow(server: &MockServer) {
    branch(false).respond_with(ok(false)).mount(server).await;
}

/// A repo whose `.gitlab-ci.yml` has the include (primary) and a component
/// on `component_host`, `gitlab-hosts = [extra]`; runs `pin-toolkit {args}`
/// with `vars`, GitLab A and B on the mock servers; asserts both rows
/// pinned and exit 0.
async fn pin(
    name: &str,
    component_host: &str,
    extra: &str,
    args: &[&str],
    vars: &[(&str, &str)],
    a: &MockServer,
    b: &MockServer,
) -> std::path::PathBuf {
    let root = repo(name);
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{extra}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!(
            "include:\n  - project: g/p\n    ref: main\ncomponent: {component_host}/g/q/c@main\n"
        ),
    );
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &argv, vars, |env| env.base_urls.gitlab = bases).await;
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .ends_with("pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "both rows pinned: {}",
        out.stdout
    );
    root
}

#[tokio::test]
async fn ci_job_token_never_sent_to_another_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "JOB-TOKEN", "jt").await;
    forbid(&b, "JOB-TOKEN").await;
    allow(&b).await;
    let vars = [("CI_JOB_TOKEN", "jt"), ("CI_SERVER_HOST", A)];
    // Primary B (≠ the CI server A); the component lives on A.
    pin("cred-job", A, A, &["--gitlab-host", B], &vars, &a, &b).await;
}

#[tokio::test]
async fn gitlab_token_only_to_primary() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "pt").await;
    forbid(&b, "PRIVATE-TOKEN").await;
    allow(&b).await;
    let vars = [("GITLAB_TOKEN", "pt")];
    // Primary A; the component lives on B.
    pin("cred-private", B, B, &["--gitlab-host", A], &vars, &a, &b).await;
}

#[tokio::test]
async fn ci_server_host_is_default_primary() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "JOB-TOKEN", "jt").await;
    forbid(&b, "JOB-TOKEN").await;
    allow(&b).await;
    let vars = [("CI_SERVER_HOST", A), ("CI_JOB_TOKEN", "jt")];
    // No --gitlab-host / PIN_TOOLKIT_GITLAB_HOST: the primary is A (PR-M10);
    // the include goes there, the component to B, anonymously.
    pin("cred-default", B, B, &[], &vars, &a, &b).await;
}

/// M5d final M1: a `CI_SERVER_HOST` with userinfo would be the default
/// primary and the job token's host, and the request would go to the
/// userinfo-stripped host with both tokens. It is fatal (exit 2, stdout
/// empty) before any request, with or without an explicit primary; no
/// fallback to `gitlab.com`. The bad host's API base is a mock, so a
/// request would be seen.
#[tokio::test]
async fn invalid_ci_server_host_is_fatal_before_any_request() {
    const BAD: &str = "gitlab.com@127.0.0.1:9";
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(server)
            .await;
    }
    let root = repo("cred-bad-server-host");
    write(
        &root,
        ".gitlab-ci.yml",
        "include:\n  - project: g/p\n    ref: main\n",
    );
    let vars = [
        ("CI_SERVER_HOST", BAD),
        ("CI_JOB_TOKEN", "jt"),
        ("GITLAB_TOKEN", "pt"),
    ];
    for extra in [&[][..], &["--gitlab-host", B][..]] {
        let argv: Vec<&str> = std::iter::once("pin-toolkit")
            .chain(extra.iter().copied())
            .collect();
        let bases = BTreeMap::from([(BAD.to_string(), a.uri()), (B.to_string(), b.uri())]);
        let out = run_tuned(&root, &argv, &vars, |env| env.base_urls.gitlab = bases).await;
        assert_eq!(out.code, 2, "{argv:?} stderr: {}", out.stderr);
        assert_eq!(out.stdout, "", "{argv:?}");
        assert_eq!(
            out.stderr, "pin-toolkit: CI_SERVER_HOST: invalid GitLab host (expected name[:port])\n",
            "{argv:?}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        "include:\n  - project: g/p\n    ref: main\n",
        "file untouched"
    );
}

/// A global config under its own scratch dir binding `A` to `A_TOK` and `B`
/// to `B_TOK`; returns `XDG_CONFIG_HOME` (the file is
/// `<xdg>/pin-toolkit/config.toml`).
fn global_binding(name: &str) -> String {
    let xdg = repo(&format!("{name}-xdg"));
    let toml = format!(
        "version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\ntoken-env = \"A_TOK\"\n\
         [hosts.\"{B}\"]\nkind = \"gitlab\"\ntoken-env = \"B_TOK\"\n"
    );
    write(&xdg, "pin-toolkit/config.toml", &toml);
    xdg.to_str().unwrap().to_string()
}

/// Spec §7.3: a bound token goes as `PRIVATE-TOKEN` to its own host only; a
/// binding whose env var is empty stays anonymous. A is bound (`A_TOK=bt`),
/// B is bound to an empty variable and is the primary (no `GITLAB_TOKEN`).
#[tokio::test]
async fn bound_token_sent_only_to_bound_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "bt").await;
    forbid(&b, "PRIVATE-TOKEN").await;
    allow(&b).await;
    let xdg = global_binding("cred-bound");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("A_TOK", "bt"),
        ("B_TOK", ""),
    ];
    // Primary B (anonymous); the component lives on A, which resolves.
    pin("cred-bound", A, A, &["--gitlab-host", B], &vars, &a, &b).await;
}

/// The env binding wins over the bound token: `GITLAB_TOKEN` goes to the
/// primary even when the primary is bound too; the other bound host keeps
/// its own token.
#[tokio::test]
async fn bound_token_env_primary_token_wins() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "bt").await;
    require(&b, "PRIVATE-TOKEN", "pt").await;
    let xdg = global_binding("cred-bound-wins");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("GITLAB_TOKEN", "pt"),
        ("A_TOK", "bt"),
        ("B_TOK", "wrong"),
    ];
    pin(
        "cred-bound-wins",
        A,
        A,
        &["--gitlab-host", B],
        &vars,
        &a,
        &b,
    )
    .await;
}

/// A binding grants a credential, not a lookup (D45): a bound host that is
/// neither the primary nor in `gitlab-hosts` gets no request at all.
#[tokio::test]
async fn bound_token_host_is_not_added_to_the_resolve_set() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .and(header_exists("PRIVATE-TOKEN"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(server)
            .await;
    }
    allow(&b).await;
    let xdg = global_binding("cred-bound-set");
    let root = repo("cred-bound-set");
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {A}/g/q/c@main\n"),
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str()), ("A_TOK", "bt")];
    let argv = ["pin-toolkit", "--gitlab-host", B];
    let out = run_tuned(&root, &argv, &vars, |env| env.base_urls.gitlab = bases).await;
    assert_eq!(out.code, 0, "the run completed: stderr: {}", out.stderr);
    assert!(
        a.received_requests().await.unwrap().is_empty(),
        "no request to the bound host: {}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains(&format!("skipped (host not enabled: {A})")),
        "the component was skipped, not fetched: {}",
        out.stdout
    );
}

/// Review M4c L3 (security): with a relative `HOME`, a "global" config
/// planted in the scanned repository (`<cwd>/home/.config/pin-toolkit/`)
/// is never read, so it cannot bind `GITLAB_TOKEN` to the repository's own
/// host A: the component on A resolves anonymously and the token appears
/// nowhere.
#[tokio::test]
async fn relative_home_never_locates_the_global_config() {
    const SECRET: &str = "SECRET-VALUE-GL";
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        forbid(server, "PRIVATE-TOKEN").await;
    }
    allow(&a).await;
    let root = repo("cred-relative-home");
    write(
        &root,
        "home/.config/pin-toolkit/config.toml",
        &format!("version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\ntoken-env = \"GITLAB_TOKEN\"\n"),
    );
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{A}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {A}/g/q/c@main\n"),
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let vars = [("HOME", "home"), ("GITLAB_TOKEN", SECRET)];
    let argv = ["pin-toolkit", "--gitlab-host", B];
    let out = run_tuned(&root, &argv, &vars, |env| env.base_urls.gitlab = bases).await;
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .ends_with("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "the component resolved anonymously: {}",
        out.stdout
    );
    assert!(!out.stdout.contains(SECRET) && !out.stderr.contains(SECRET));
}

/// `GITLAB_URI` (a URL with a trailing slash) is the default primary: the
/// include goes to A with `GITLAB_TOKEN`; the component on B gets none.
#[tokio::test]
async fn gitlab_uri_is_primary_and_gets_the_token() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "pt").await;
    forbid(&b, "PRIVATE-TOKEN").await;
    allow(&b).await;
    let vars = [
        ("GITLAB_URI", "https://gitlab.example.com/"),
        ("GITLAB_TOKEN", "pt"),
    ];
    pin("cred-uri", B, B, &[], &vars, &a, &b).await;
}

/// D37: `GITLAB_URI` never binds `CI_JOB_TOKEN`; without `CI_SERVER_HOST` the
/// job token is sent nowhere, not even to the `GITLAB_URI` host.
#[tokio::test]
async fn gitlab_uri_never_gets_the_job_token() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        forbid(server, "JOB-TOKEN").await;
        allow(server).await;
    }
    let vars = [
        ("GITLAB_URI", "https://gitlab.example.com/"),
        ("CI_JOB_TOKEN", "jt"),
    ];
    pin("cred-uri-job", B, B, &[], &vars, &a, &b).await;
}

/// `--gitlab-host` beats `GITLAB_URI`: the include and `GITLAB_TOKEN` go to
/// B; the `GITLAB_URI` host A (the component's) is then a plain extra host.
#[tokio::test]
async fn gitlab_uri_loses_to_gitlab_host_arg() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&b, "PRIVATE-TOKEN", "pt").await;
    forbid(&a, "PRIVATE-TOKEN").await;
    allow(&a).await;
    let vars = [
        ("GITLAB_URI", "https://gitlab.example.com/"),
        ("GITLAB_TOKEN", "pt"),
    ];
    pin("cred-uri-arg", A, A, &["--gitlab-host", B], &vars, &a, &b).await;
}

/// An invalid `GITLAB_URI` is fatal (exit 2, stdout empty) before any request.
#[tokio::test]
async fn gitlab_uri_invalid_is_fatal_before_any_request() {
    const BAD: &str = "https://gitlab.example.com:notaport/x";
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(server)
            .await;
    }
    let root = repo("cred-uri-bad");
    write(
        &root,
        ".gitlab-ci.yml",
        "include:\n  - project: g/p\n    ref: main\n",
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let vars = [("GITLAB_URI", BAD), ("GITLAB_TOKEN", "pt")];
    let out = run_tuned(&root, &["pin-toolkit"], &vars, |env| {
        env.base_urls.gitlab = bases
    })
    .await;
    assert_eq!(out.code, 2, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "pin-toolkit: GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])\n"
    );
    for server in [&a, &b] {
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

/// Run the one-component repo `.gitlab-ci.yml` (`component` on `host`),
/// `gitlab-hosts = [host]`, primary A, with every lookup on `host` a 404;
/// returns (stdout, the `XDG_CONFIG_HOME` used).
async fn failing_component(name: &str, host: &str, args: &[&str]) -> (String, String) {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(server)
            .await;
    }
    let xdg = repo(&format!("{name}-xdg"));
    let xdg = xdg.to_str().unwrap().to_string();
    let root = repo(name);
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{host}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {host}/g/q/c@main\n"),
    );
    let argv: Vec<&str> = ["pin-toolkit", "--gitlab-host", A]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &argv, &[("XDG_CONFIG_HOME", &xdg)], |env| {
        env.base_urls.gitlab = bases;
        // `--no-config` skips the repo file, so the host is added here.
        env.gitlab.hosts.insert(host.to_string());
    })
    .await;
    (out.stdout, xdg)
}

/// D45 (spec §7.3): an unbound non-primary host's failed lookup names the
/// global config path (pin-core composes it; the toolkit passes the path).
#[tokio::test]
async fn untrusted_host_failure_names_the_global_config() {
    let (stdout, xdg) = failing_component("cred-untrusted", B, &[]).await;
    let want = format!(
        "unresolved ({B}: not trusted for credentials — bind it in {xdg}/pin-toolkit/config.toml)"
    );
    assert!(stdout.contains(&want), "want `{want}` in: {stdout}");
}

/// Under `--no-config` only the primary host is enabled (`gitlab-hosts`
/// is a repository key): a component on another host is skipped without a
/// request, so the D45 hint never applies. M-P.T8b (main's decision A)
/// replaced `untrusted_host_hint_survives_no_config`, whose host was
/// enabled through `tune` only, a state no real run reaches.
#[tokio::test]
async fn no_config_skips_a_non_primary_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .expect(0)
            .mount(server)
            .await;
    }
    let xdg = repo("cred-untrusted-nc-xdg");
    let xdg = xdg.to_str().unwrap().to_string();
    let root = repo("cred-untrusted-nc");
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{B}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {B}/g/q/c@main\n"),
    );
    let argv = ["pin-toolkit", "--gitlab-host", A, "--no-config"];
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &argv, &[("XDG_CONFIG_HOME", &xdg)], |env| {
        env.base_urls.gitlab = bases
    })
    .await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        out.stdout
            .contains(&format!("skipped (host not enabled: {B})")),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("not trusted for credentials"),
        "{}",
        out.stdout
    );
    for server in [&a, &b] {
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

/// A failure on the primary host is never rewritten (no D45 text).
#[tokio::test]
async fn untrusted_host_primary_failure_keeps_its_text() {
    let (stdout, _) = failing_component("cred-untrusted-primary", A, &[]).await;
    assert!(
        stdout.contains("unresolved (") && !stdout.contains("not trusted"),
        "stdout: {stdout}"
    );
}

// ---- G1 (C3b): the include form of a component follows the same credential
// rules. `pin_ci` / `failing_ci` are `pin` / `failing_component` with the
// `.gitlab-ci.yml` text as a parameter (planner's call: duplicated lines
// instead of a refactor of the helpers ten existing tests use).

async fn pin_ci(
    name: &str,
    ci_text: &str,
    extra: &str,
    args: &[&str],
    vars: &[(&str, &str)],
    a: &MockServer,
    b: &MockServer,
) {
    let both_pinned = "pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n";
    run_ci(name, ci_text, extra, args, vars, a, b, both_pinned).await;
}

/// [`pin_ci`] whose stdout ends with `summary` (exit 0).
#[allow(clippy::too_many_arguments)]
async fn run_ci(
    name: &str,
    ci_text: &str,
    extra: &str,
    args: &[&str],
    vars: &[(&str, &str)],
    a: &MockServer,
    b: &MockServer,
    summary: &str,
) {
    let root = repo(name);
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{extra}\"]\n"),
    );
    write(&root, ".gitlab-ci.yml", ci_text);
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &argv, vars, |env| env.base_urls.gitlab = bases).await;
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout.ends_with(summary),
        "want `{summary}`: {}",
        out.stdout
    );
}

async fn failing_ci(name: &str, ci_text: &str, host: &str, args: &[&str]) -> (String, String) {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    for server in [&a, &b] {
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(server)
            .await;
    }
    let xdg = repo(&format!("{name}-xdg"));
    let xdg = xdg.to_str().unwrap().to_string();
    let root = repo(name);
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{host}\"]\n"),
    );
    write(&root, ".gitlab-ci.yml", ci_text);
    let argv: Vec<&str> = ["pin-toolkit", "--gitlab-host", A]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &argv, &[("XDG_CONFIG_HOME", &xdg)], |env| {
        env.base_urls.gitlab = bases;
        // `--no-config` skips the repo file, so the host is added here.
        env.gitlab.hosts.insert(host.to_string());
    })
    .await;
    (out.stdout, xdg)
}

/// D37 for the include form (as `ci_job_token_never_sent_to_another_host`):
/// the job token goes only to `CI_SERVER_HOST`, where the component lives.
#[tokio::test]
async fn include_component_job_token_only_to_ci_server_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "JOB-TOKEN", "jt").await;
    forbid(&b, "JOB-TOKEN").await;
    allow(&b).await;
    let vars = [("CI_JOB_TOKEN", "jt"), ("CI_SERVER_HOST", A)];
    let ci = format!("include:\n  - project: g/p\n    ref: main\n  - component: {A}/g/q/c@main\n");
    pin_ci("cred-inc-job", &ci, A, &["--gitlab-host", B], &vars, &a, &b).await;
}

/// D45 for the include form (as `untrusted_host_failure_names_the_global_config`).
#[tokio::test]
async fn include_component_untrusted_host_names_the_global_config() {
    let ci = format!("include:\n  - component: {B}/g/q/c@main\n");
    let (stdout, xdg) = failing_ci("cred-inc-untrusted", &ci, B, &[]).await;
    let want = format!(
        "unresolved ({B}: not trusted for credentials — bind it in {xdg}/pin-toolkit/config.toml)"
    );
    assert!(stdout.contains(&want), "want `{want}` in: {stdout}");
}

// ---- M4b-2 (spec D76): the tag list of `--update` follows the same
// credential rules as the single-ref lookups (D37, D45; host gate first).

/// `GET /projects/{p}/repository/tags/{tag}` → `SHA`, and the tag list of
/// `p` → `[tag]` (the current version only: nothing to bump, so the row
/// stays `pinned`), each answered only with `header` when given.
async fn tag_and_list(server: &MockServer, p: &str, tag: &str, header_kv: Option<(&str, &str)>) {
    let single = Mock::given(method("GET"))
        .and(path_regex(format!("^/projects/{p}/repository/tags/{tag}$")));
    let list =
        Mock::given(method("GET")).and(path_regex(format!("^/projects/{p}/repository/tags$")));
    let (single, list) = match header_kv {
        Some((k, v)) => (single.and(header(k, v)), list.and(header(k, v))),
        None => (single, list),
    };
    single
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"commit": {"id": SHA}})))
        .expect(1..)
        .mount(server)
        .await;
    list.respond_with(
        ResponseTemplate::new(200)
            .insert_header("x-next-page", "")
            .set_body_json(json!([{"name": tag, "commit": {"id": SHA}, "created_at": null}])),
    )
    .expect(1..)
    .mount(server)
    .await;
}

/// D37 for the tag list: with `--update`, every request to A (the
/// `CI_SERVER_HOST`, where the component lives) carries `JOB-TOKEN: jt`,
/// the tag list included; B (primary, the include) never gets it.
#[tokio::test]
async fn update_tag_list_job_token_only_to_ci_server_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    forbid(&b, "JOB-TOKEN").await;
    tag_and_list(&a, "g%2Fq", "1.0.0", Some(("JOB-TOKEN", "jt"))).await;
    tag_and_list(&b, "g%2Fp", "v1.0.0", None).await;
    let vars = [("CI_JOB_TOKEN", "jt"), ("CI_SERVER_HOST", A)];
    let ci = format!("component: {A}/g/q/c@1.0.0\ninclude:\n  - project: g/p\n    ref: v1.0.0\n");
    let args = ["--gitlab-host", B, "--update"];
    pin_ci("cred-upd-job", &ci, A, &args, &vars, &a, &b).await;
    let got = a.received_requests().await.unwrap();
    assert!(
        got.iter()
            .any(|r| r.url.path() == "/projects/g%2Fq/repository/tags"),
        "tag list requested on A: {:?}",
        got.iter().map(|r| r.url.to_string()).collect::<Vec<_>>()
    );
    for r in &got {
        let jt = r.headers.get("JOB-TOKEN").map(|v| v.to_str().unwrap());
        assert_eq!(jt, Some("jt"), "{}", r.url);
    }
    let got = b.received_requests().await.unwrap();
    assert!(
        got.iter()
            .any(|r| r.url.path() == "/projects/g%2Fp/repository/tags")
    );
    assert!(got.iter().all(|r| !r.headers.contains_key("JOB-TOKEN")));
}

/// D45 for the tag list: on an unbound non-primary host the single tag
/// resolves, the list answers 401 → the row names the global config,
/// prefixed `tag list: `.
#[tokio::test]
async fn update_tag_list_untrusted_host_names_the_global_config() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    // Review L2: `GITLAB_TOKEN` is set (primary A) and never reaches B.
    forbid(&b, "PRIVATE-TOKEN").await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/projects/g%2Fq/repository/tags/1\.0\.0$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"commit": {"id": SHA}})))
        .expect(1)
        .mount(&b)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/projects/g%2Fq/repository/tags$"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&b)
        .await;
    let xdg = repo("cred-upd-untrusted-xdg");
    let xdg = xdg.to_str().unwrap().to_string();
    let root = repo("cred-upd-untrusted");
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{B}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {B}/g/q/c@1.0.0\n"),
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--gitlab-host", A, "--update"],
        &[("XDG_CONFIG_HOME", &xdg), ("GITLAB_TOKEN", "pt")],
        |env| env.base_urls.gitlab = bases,
    )
    .await;
    let got = b.received_requests().await.unwrap();
    assert_eq!(got.len(), 2, "single tag and list on B");
    assert!(got.iter().all(|r| !r.headers.contains_key("PRIVATE-TOKEN")));
    let want = format!(
        "unresolved (tag list: {B}: not trusted for credentials — bind it in {xdg}/pin-toolkit/config.toml)"
    );
    assert!(
        out.stdout.contains(&want),
        "want `{want}` in: {}",
        out.stdout
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(a.received_requests().await.unwrap().is_empty());
}

/// D45 for the tag list (review L2): a `[hosts]`-bound token goes as
/// `PRIVATE-TOKEN` to its own host's single tag and tag list (A, where the
/// component lives) and never to B (the anonymous primary, the include).
#[tokio::test]
async fn update_tag_list_bound_token_only_to_bound_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    forbid(&b, "PRIVATE-TOKEN").await;
    tag_and_list(&a, "g%2Fq", "1.0.0", Some(("PRIVATE-TOKEN", "bt"))).await;
    tag_and_list(&b, "g%2Fp", "v1.0.0", None).await;
    let xdg = global_binding("cred-upd-bound");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("A_TOK", "bt"),
        ("B_TOK", ""),
    ];
    let ci = format!("component: {A}/g/q/c@1.0.0\ninclude:\n  - project: g/p\n    ref: v1.0.0\n");
    let args = ["--gitlab-host", B, "--update"];
    pin_ci("cred-upd-bound", &ci, A, &args, &vars, &a, &b).await;
    let got = a.received_requests().await.unwrap();
    assert!(
        got.iter()
            .any(|r| r.url.path() == "/projects/g%2Fq/repository/tags"),
        "tag list requested on A"
    );
    for r in &got {
        let pt = r.headers.get("PRIVATE-TOKEN").map(|v| v.to_str().unwrap());
        assert_eq!(pt, Some("bt"), "{}", r.url);
    }
    let got = b.received_requests().await.unwrap();
    assert!(
        got.iter()
            .any(|r| r.url.path() == "/projects/g%2Fp/repository/tags")
    );
    assert!(got.iter().all(|r| !r.headers.contains_key("PRIVATE-TOKEN")));
}

/// Host gate first: a component on a host that is not enabled is skipped
/// under `--update` without any request (no single tag, no list).
#[tokio::test]
async fn update_skips_disabled_host_without_request() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    let root = repo("cred-upd-disabled");
    write(
        &root,
        ".gitlab-ci.yml",
        "component: other.example/g/p/c@1.0.0\n",
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(&root, &["pin-toolkit", "--update"], &[], |env| {
        env.base_urls.gitlab = bases
    })
    .await;
    assert!(
        out.stdout
            .contains("gitlab-ci:component  skipped (host not enabled: other.example)"),
        "{}",
        out.stdout
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    for server in [&a, &b] {
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

// ---- M4b-3 (spec D83): the release list of `--update --min-age-days N`
// follows the same credential rules as the tag list (D37, D45; host gate
// first), and is requested only when the guard asks for release dates
// (T13 review M1: update ∧ min_age_days > 0 ∧ pin.release-age-releases).

/// `GET /projects/{p}/repository/tags/{tag}` → `SHA`, the tag list of `p`
/// → `[tag, newer(tag)]` dated 2020 (a newer candidate, so the guard asks
/// for release dates, final review L2; `--update` bumps the row), and the
/// release list of `p` → `[]`; each answered only with `header` when given.
async fn tags_and_releases(
    server: &MockServer,
    p: &str,
    tag: &str,
    header_kv: Option<(&str, &str)>,
) {
    let single = Mock::given(method("GET"))
        .and(path_regex(format!("^/projects/{p}/repository/tags/{tag}$")));
    let list =
        Mock::given(method("GET")).and(path_regex(format!("^/projects/{p}/repository/tags$")));
    let releases = Mock::given(method("GET")).and(path_regex(format!("^/projects/{p}/releases$")));
    let (single, list, releases) = match header_kv {
        Some((k, v)) => (
            single.and(header(k, v)),
            list.and(header(k, v)),
            releases.and(header(k, v)),
        ),
        None => (single, list, releases),
    };
    single
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"commit": {"id": SHA}})))
        .mount(server)
        .await;
    list.respond_with(
        ResponseTemplate::new(200)
            .insert_header("x-next-page", "")
            .set_body_json(json!([
                {"name": tag, "commit": {"id": SHA}, "created_at": "2020-01-01T00:00:00Z"},
                {"name": newer(tag), "commit": {"id": SHA}, "created_at": "2020-01-01T00:00:00Z"},
            ])),
    )
    .mount(server)
    .await;
    releases
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-next-page", "")
                .set_body_json(json!([])),
        )
        .mount(server)
        .await;
}

/// The next patch of `tag` (`1.0.0` → `1.0.1`, `v1.0.0` → `v1.0.1`).
fn newer(tag: &str) -> String {
    let base = tag.strip_suffix('0').expect("a tag ending in 0");
    format!("{base}1")
}

/// Both rows of [`component_a_include_b`] bumped by `--update`.
const BOTH_UPDATED: &str = "pinned: 0, ok: 0, updated: 2, skipped: 0, unresolved: 0\n";

/// The release-list requests `server` received.
async fn release_requests(server: &MockServer) -> Vec<wiremock::Request> {
    server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.url.path().ends_with("/releases"))
        .collect()
}

/// The component on A (`1.0.0`) and the include on the primary B (`v1.0.0`).
fn component_a_include_b() -> String {
    format!("component: {A}/g/q/c@1.0.0\ninclude:\n  - project: g/p\n    ref: v1.0.0\n")
}

/// D37 for the release list: A (the `CI_SERVER_HOST`, where the component
/// lives) gets `JOB-TOKEN: jt` on its release list; B (primary, the
/// include) is asked too, never with the job token.
#[tokio::test]
async fn release_list_job_token_only_to_ci_server_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    forbid(&b, "JOB-TOKEN").await;
    tags_and_releases(&a, "g%2Fq", "1.0.0", Some(("JOB-TOKEN", "jt"))).await;
    tags_and_releases(&b, "g%2Fp", "v1.0.0", None).await;
    let vars = [("CI_JOB_TOKEN", "jt"), ("CI_SERVER_HOST", A)];
    let args = ["--gitlab-host", B, "--update", "--min-age-days", "14"];
    let ci = component_a_include_b();
    run_ci("cred-rel-job", &ci, A, &args, &vars, &a, &b, BOTH_UPDATED).await;
    let got = release_requests(&a).await;
    assert_eq!(got.len(), 1, "one release list on A (memoised)");
    assert_eq!(got[0].url.path(), "/projects/g%2Fq/releases");
    assert_eq!(
        got[0].headers.get("JOB-TOKEN").map(|v| v.to_str().unwrap()),
        Some("jt")
    );
    let got = release_requests(&b).await;
    assert_eq!(got.len(), 1, "one release list on B");
    assert_eq!(got[0].url.path(), "/projects/g%2Fp/releases");
    assert!(!got[0].headers.contains_key("JOB-TOKEN"));
}

/// D45 for the release list: on an unbound non-primary host the single
/// tag and the tag list answer, the release list answers 401 → the row
/// names the global config, prefixed `releases: `; `GITLAB_TOKEN` (the
/// primary A's) never reaches B.
#[tokio::test]
async fn release_list_untrusted_host_names_the_global_config() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    forbid(&b, "PRIVATE-TOKEN").await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/projects/g%2Fq/repository/tags/1\.0\.0$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"commit": {"id": SHA}})))
        .expect(1)
        .mount(&b)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/projects/g%2Fq/repository/tags$"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-next-page", "")
                .set_body_json(json!([
                    {"name": "1.0.0", "commit": {"id": SHA}, "created_at": null},
                    {"name": "1.0.1", "commit": {"id": SHA}, "created_at": null},
                ])),
        )
        .expect(1)
        .mount(&b)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/projects/g%2Fq/releases$"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&b)
        .await;
    let xdg = repo("cred-rel-untrusted-xdg");
    let xdg = xdg.to_str().unwrap().to_string();
    let root = repo("cred-rel-untrusted");
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{B}\"]\n"),
    );
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {B}/g/q/c@1.0.0\n"),
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(
        &root,
        &[
            "pin-toolkit",
            "--gitlab-host",
            A,
            "--update",
            "--min-age-days",
            "14",
        ],
        &[("XDG_CONFIG_HOME", &xdg), ("GITLAB_TOKEN", "pt")],
        |env| env.base_urls.gitlab = bases,
    )
    .await;
    let got = b.received_requests().await.unwrap();
    assert_eq!(got.len(), 3, "single tag, tag list and release list on B");
    assert!(got.iter().all(|r| !r.headers.contains_key("PRIVATE-TOKEN")));
    let want = format!(
        "unresolved (releases: {B}: not trusted for credentials — bind it in {xdg}/pin-toolkit/config.toml)"
    );
    assert!(
        out.stdout.contains(&want),
        "want `{want}` in: {}",
        out.stdout
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(a.received_requests().await.unwrap().is_empty());
}

/// D45 for the release list: a `[hosts]`-bound token goes as
/// `PRIVATE-TOKEN` to its own host's release list (A, the component's) and
/// never to B (the anonymous primary, the include).
#[tokio::test]
async fn release_list_bound_token_only_to_bound_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    forbid(&b, "PRIVATE-TOKEN").await;
    tags_and_releases(&a, "g%2Fq", "1.0.0", Some(("PRIVATE-TOKEN", "bt"))).await;
    tags_and_releases(&b, "g%2Fp", "v1.0.0", None).await;
    let xdg = global_binding("cred-rel-bound");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("A_TOK", "bt"),
        ("B_TOK", ""),
    ];
    let args = ["--gitlab-host", B, "--update", "--min-age-days", "14"];
    let ci = component_a_include_b();
    run_ci("cred-rel-bound", &ci, A, &args, &vars, &a, &b, BOTH_UPDATED).await;
    let got = release_requests(&a).await;
    assert_eq!(got.len(), 1, "one release list on A");
    assert_eq!(
        got[0]
            .headers
            .get("PRIVATE-TOKEN")
            .map(|v| v.to_str().unwrap()),
        Some("bt")
    );
    let got = release_requests(&b).await;
    assert_eq!(got.len(), 1, "one release list on B");
    assert!(!got[0].headers.contains_key("PRIVATE-TOKEN"));
}

/// A named run setting: flags and env variables.
type Setting = (
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

/// No release request unless the guard needs dates (D83, T13 review M1):
/// no `--update`, no `--min-age-days`, or `pin.release-age-releases = false`
/// → zero `/releases` requests on A and B, although a newer candidate
/// exists (the rows pin, or bump under `--update`).
#[tokio::test]
async fn release_list_not_requested_unless_needed() {
    let both_pinned = "pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n";
    let rows: [(Setting, &str); 3] = [
        (("no-update", &["--min-age-days", "14"], &[]), both_pinned),
        (("no-min-age", &["--update"], &[]), BOTH_UPDATED),
        (
            (
                "releases-off",
                &["--update", "--min-age-days", "14"],
                &[("PIN_TOOLKIT_RELEASE_AGE_RELEASES", "false")],
            ),
            BOTH_UPDATED,
        ),
    ];
    for ((name, flags, env), summary) in rows {
        let (a, b) = (MockServer::start().await, MockServer::start().await);
        tags_and_releases(&a, "g%2Fq", "1.0.0", None).await;
        tags_and_releases(&b, "g%2Fp", "v1.0.0", None).await;
        let args: Vec<&str> = ["--gitlab-host", B].iter().chain(flags).copied().collect();
        let ci = component_a_include_b();
        let name = format!("cred-rel-none-{name}");
        run_ci(&name, &ci, A, &args, env, &a, &b, summary).await;
        for server in [&a, &b] {
            assert!(release_requests(server).await.is_empty(), "{name}");
        }
    }
}

/// Host gate first: a component on a host that is not enabled is skipped
/// under `--update --min-age-days` without any request (no single tag, no
/// tag list, no release list).
#[tokio::test]
async fn release_list_skipped_for_disabled_host() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    let root = repo("cred-rel-disabled");
    write(
        &root,
        ".gitlab-ci.yml",
        "component: other.example/g/p/c@1.0.0\n",
    );
    let bases = BTreeMap::from([(A.to_string(), a.uri()), (B.to_string(), b.uri())]);
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--update", "--min-age-days", "14"],
        &[],
        |env| env.base_urls.gitlab = bases,
    )
    .await;
    assert!(
        out.stdout
            .contains("gitlab-ci:component  skipped (host not enabled: other.example)"),
        "{}",
        out.stdout
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    for server in [&a, &b] {
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

/// D99: host names are ASCII-case-insensitive. `CI_SERVER_HOST`,
/// `--gitlab-host`, `gitlab-hosts` and the component's host differ from A/B
/// only in case: the job token goes to A (the CI server) and never to B; the
/// file keeps its own spelling of the host.
#[tokio::test]
async fn host_case_variants_job_token() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "JOB-TOKEN", "jt").await;
    forbid(&b, "JOB-TOKEN").await;
    allow(&b).await;
    let vars = [
        ("CI_JOB_TOKEN", "jt"),
        ("CI_SERVER_HOST", "GitLab.Example.COM"),
    ];
    let args = ["--gitlab-host", "GitLab.COM"];
    let root = pin(
        "cred-case-job",
        "GITLAB.example.com",
        "Gitlab.Example.Com",
        &args,
        &vars,
        &a,
        &b,
    )
    .await;
    let text = std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap();
    assert!(
        text.contains(&format!("component: GITLAB.example.com/g/q/c@{SHA}")),
        "{text}"
    );
}

/// D99: a `[hosts]` key and `GITLAB_URI` in another case bind their
/// tokens to that host only: the bound token to A, `GITLAB_TOKEN` to the
/// primary B.
#[tokio::test]
async fn host_case_variants_bound_and_primary_tokens() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "bt").await;
    require(&b, "PRIVATE-TOKEN", "pt").await;
    let xdg = repo("cred-case-bound-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\n[hosts.\"GitLab.EXAMPLE.com\"]\nkind = \"gitlab\"\ntoken-env = \"A_TOK\"\n",
    );
    let vars = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("A_TOK", "bt"),
        ("GITLAB_URI", "https://GitLab.COM/"),
        ("GITLAB_TOKEN", "pt"),
    ];
    pin(
        "cred-case-bound",
        "gitlab.Example.com",
        A,
        &[],
        &vars,
        &a,
        &b,
    )
    .await;
}

/// D99: `PIN_TOOLKIT_GITLAB_HOST` in another case is the primary A:
/// `GITLAB_TOKEN` goes there and never to B.
#[tokio::test]
async fn host_case_variants_env_primary() {
    let (a, b) = (MockServer::start().await, MockServer::start().await);
    require(&a, "PRIVATE-TOKEN", "pt").await;
    forbid(&b, "PRIVATE-TOKEN").await;
    allow(&b).await;
    let vars = [
        ("PIN_TOOLKIT_GITLAB_HOST", "GITLAB.EXAMPLE.COM"),
        ("GITLAB_TOKEN", "pt"),
    ];
    pin("cred-case-env", B, B, &[], &vars, &a, &b).await;
}

/// D99: two `[hosts]` keys that differ only in case are one host bound
/// twice: exit 2 before any request, both keys named.
#[tokio::test]
async fn host_case_duplicate_binding_is_fatal() {
    let a = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&a)
        .await;
    let xdg = repo("cred-case-dup-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"A_TOK\"\n\
         [hosts.\"Gitlab.Example.Com\"]\nkind = \"gitlab\"\ntoken-env = \"B_TOK\"\n",
    );
    let root = repo("cred-case-dup");
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: {A}/g/q/c@main\n"),
    );
    let vars = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("A_TOK", "bt"),
        ("B_TOK", "x"),
    ];
    let bases = BTreeMap::from([(A.to_string(), a.uri())]);
    let argv = ["pin-toolkit", "--gitlab-host", A];
    let out = run_tuned(&root, &argv, &vars, |env| env.base_urls.gitlab = bases).await;
    assert_eq!(out.code, 2, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");
    // The path is shown relative to the cwd.
    assert!(
        out.stderr.starts_with("pin-toolkit: ")
            && out.stderr.lines().count() == 1
            && out.stderr.ends_with(
                "cred-case-dup-xdg-{pid}/pin-toolkit/config.toml: duplicate host in hosts: \
                 `Gitlab.Example.Com` and `gitlab.example.com` (host names are case-insensitive)\n"
                    .replace("{pid}", &std::process::id().to_string())
                    .as_str()
            ),
        "{}",
        out.stderr
    );
}

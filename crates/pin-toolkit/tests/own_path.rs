//! M-C (P §11.2, §11.4, §9.9, §9.11; D194, D197, D209, D211): the derived
//! own registry path end to end. At most one projects-API read per
//! project; its trust line goes to stderr (a warning, or a `-v` note)
//! after the moved-tag lines, never to stdout. The origin is a written
//! `.git/config`; GitLab and the registries are wiremock fakes, whose
//! expectations are verified when they drop.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{origin, repo, run_tuned, write};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const ORIGIN: &str = "https://gitlab.example.com/Group/App.git";
const PROJECT: &str = "/api/v4/projects/Group%2FApp";
const DERIVED: &str = "registry.example.com/group/app";
const IMAGE: &str = "image: registry.example.com/group/app/x:1.0\n";
const OWN_RULE: &str = "[[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
const PRIMARY: &str = "gitlab-host = \"gitlab.example.com\"\n";
const API_ON: &str = "own-path-api = true\n";

/// Manifests: a digest derived from `repo:ref`; tag lists: `1.0`, `1.1`.
fn registry_answer(req: &Request) -> ResponseTemplate {
    let rest = req.url.path().strip_prefix("/v2/").unwrap_or_default();
    if let Some((repo, reference)) = rest.split_once("/manifests/") {
        let hex = common::fake_hex(&format!("{repo}:{reference}"), 64);
        return ResponseTemplate::new(200)
            .insert_header("docker-content-digest", format!("sha256:{hex}"));
    }
    if rest.ends_with("/tags/list") {
        let tags = serde_json::json!({ "tags": ["1.0", "1.1"] });
        return ResponseTemplate::new(200).set_body_json(tags);
    }
    ResponseTemplate::new(404)
}

/// The registry fake of every registry host of these tests.
async fn registry() -> MockServer {
    let registry = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+$"))
        .respond_with(registry_answer)
        .mount(&registry)
        .await;
    registry
}

/// A 200 answer naming `prefix` as the project's registry prefix.
fn prefix(prefix: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(serde_json::json!({ "container_registry_image_prefix": prefix }))
}

/// A GitLab fake answering the projects API for `project` (encoded path)
/// with `answer`, exactly `n` times.
async fn projects(project: &str, answer: ResponseTemplate, n: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(project.to_string()))
        .respond_with(answer)
        .expect(n)
        .mount(&server)
        .await;
    server
}

/// A GitLab fake that must not be asked.
async fn silent() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path_regex(".*"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    server
}

/// Registries (and the Hub API) at `registry`; GitLab hosts at their fakes.
fn tune(registry: &MockServer, gitlab: &[(&str, &MockServer)]) -> impl FnOnce(&mut ResolverEnv) {
    let registry = registry.uri();
    let gitlab: Vec<(String, String)> = gitlab
        .iter()
        .map(|(h, s)| (h.to_string(), format!("{}/api/v4", s.uri())))
        .collect();
    move |env| {
        for host in [
            "docker.io",
            "registry.example.com",
            "registry.gitlab.example.com",
            "registry.gitlab.com",
        ] {
            env.base_urls.registry.insert(host.into(), registry.clone());
        }
        env.base_urls.hub = Some(registry);
        env.base_urls.gitlab.extend(gitlab);
    }
}

/// A scratch repo with `.gitlab-ci.yml` = `ci`, the repo config
/// `version = 1` + `config` and, when given, the origin `url`.
fn scratch(name: &str, ci: &str, config: &str, url: Option<&str>) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", ci);
    write(
        &root,
        ".pin-toolkit.toml",
        &format!("version = 1\n{config}"),
    );
    if let Some(url) = url {
        origin(&root, url);
    }
    root
}

/// A global config `version = 1` + `text`; returns its `XDG_CONFIG_HOME`.
fn global(name: &str, text: &str) -> String {
    let xdg = repo(&format!("{name}-xdg"));
    write(
        &xdg,
        "pin-toolkit/config.toml",
        &format!("version = 1\n{text}"),
    );
    xdg.to_str().unwrap().to_string()
}

async fn run(
    registry: &MockServer,
    gitlab: &[(&str, &MockServer)],
    root: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
) -> Output {
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = run_tuned(root, &args, vars, tune(registry, gitlab)).await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
    assert!(
        !out.stdout.contains("own registry path"),
        "stdout: {}",
        out.stdout
    );
    out
}

/// The stdout row of `line` of `.gitlab-ci.yml`.
fn row(stdout: &str, line: u32) -> &str {
    let prefix = format!(".gitlab-ci.yml:{line} ");
    stdout
        .lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no row {line} in {stdout}"))
}

/// `x` updated (own under the derived path) or only pinned.
fn updated(stdout: &str, line: u32) -> bool {
    let r = row(stdout, line);
    let up = r.contains("  updated  ") && r.contains("/group/app/x:1.1@sha256:");
    assert!(up || r.contains("  pinned  "), "{r}");
    up
}

fn note(rest: &str) -> String {
    format!("pin-toolkit: note: own registry path of .{rest}\n")
}

fn warning(reason: &str) -> String {
    format!(
        "pin-toolkit: warning: own registry path of . unknown ({reason}); only \
         trusted-registries count\n"
    )
}

/// PT-C12 e2e: the projects API of the primary names the own registry
/// path (one request); an image under it is own; `-v` names the source.
/// An HTTP error is one warning and the image third-party.
#[tokio::test]
async fn derived_own_path_run() {
    let reg = registry().await;
    let xdg = global("own-path-run", &[PRIMARY, API_ON].concat());
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let api = projects(PROJECT, prefix(DERIVED), 1).await;
    let root = scratch("own-path-run", IMAGE, OWN_RULE, Some(ORIGIN));
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &["-v"], &vars).await;
    assert!(updated(&out.stdout, 1), "{}", out.stdout);
    let want = note(&format!(": {DERIVED} (from projects API)"));
    assert_eq!(out.stderr, want);
    drop(api);
    let api = projects(PROJECT, ResponseTemplate::new(403), 1).await;
    let root = scratch("own-path-run-403", IMAGE, OWN_RULE, Some(ORIGIN));
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &[], &vars).await;
    assert!(!updated(&out.stdout, 1), "{}", out.stdout);
    assert_eq!(out.stderr, warning("projects API answered HTTP 403"));
}

/// PT-C22: without `own-path-api` no request; the reason is a `-v` note,
/// nothing at the default verbosity.
#[tokio::test]
async fn own_path_api_off_by_default() {
    let reg = registry().await;
    let api = silent().await;
    let xdg = global("own-path-off", PRIMARY);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let gitlab = [("gitlab.example.com", &api)];
    let root = scratch("own-path-off-v", IMAGE, OWN_RULE, Some(ORIGIN));
    let verbose = run(&reg, &gitlab, &root, &["-v"], &vars).await;
    assert_eq!(verbose.stderr, note(" unknown (own-path-api = false)"));
    assert!(!updated(&verbose.stdout, 1));
    let root = scratch("own-path-off", IMAGE, OWN_RULE, Some(ORIGIN));
    let plain = run(&reg, &gitlab, &root, &[], &vars).await;
    assert_eq!(plain.stderr, "");
    assert_eq!(plain.stdout, verbose.stdout);
}

/// PT-C22 layers: a repository's `own-path-api = true` is honoured (H13);
/// `PIN_TOOLKIT_OWN_PATH_API=false` beats it.
#[tokio::test]
async fn remote_switch_layers_run() {
    let reg = registry().await;
    let xdg = global("own-path-layers", PRIMARY);
    let config = [API_ON, OWN_RULE].concat();
    let api = projects(PROJECT, prefix(DERIVED), 1).await;
    let root = scratch("own-path-layers-repo", IMAGE, &config, Some(ORIGIN));
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &[], &vars).await;
    assert!(updated(&out.stdout, 1), "{}", out.stdout);
    drop(api);
    let api = silent().await;
    let root = scratch("own-path-layers-env", IMAGE, &config, Some(ORIGIN));
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PIN_TOOLKIT_OWN_PATH_API", "false"),
    ];
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &["-v"], &vars).await;
    assert!(!updated(&out.stdout, 1));
    assert_eq!(out.stderr, note(" unknown (own-path-api = false)"));
}

/// Review L3: the trust lines follow the moved-tag lines.
#[tokio::test]
async fn trust_lines_after_moved_lines() {
    let reg = registry().await;
    let api = silent().await;
    let xdg = global("own-path-order", PRIMARY);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let zero = "0".repeat(64);
    let ci = format!("a:\n  image: alpine:3.20@sha256:{zero}\nb:\n  {IMAGE}");
    let root = scratch("own-path-order", &ci, OWN_RULE, Some(ORIGIN));
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &["-v"], &vars).await;
    let lines: Vec<&str> = out.stderr.lines().collect();
    let moved = lines.iter().position(|l| l.contains("tag moved"));
    let trust = lines.iter().position(|l| l.contains("own registry path"));
    assert!(
        matches!((moved, trust), (Some(m), Some(t)) if m < t),
        "{}",
        out.stderr
    );
    assert_eq!(lines.len(), 2, "{}", out.stderr);
}

/// D194 (review M6): no `whose` rule, no derivation: no request and no
/// trust line, even with `own-path-api` and `-v`.
#[tokio::test]
async fn own_path_api_without_whose_rule() {
    let reg = registry().await;
    let api = silent().await;
    let xdg = global("own-path-no-whose", &[PRIMARY, API_ON].concat());
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let rule = "[[pin.rules]]\nwhat = \"gitlab-ci:include\"\nstyle = \"off\"\n";
    let root = scratch("own-path-no-whose", IMAGE, rule, Some(ORIGIN));
    let out = run(&reg, &[("gitlab.example.com", &api)], &root, &["-v"], &vars).await;
    assert!(!out.stderr.contains("own registry path"), "{}", out.stderr);
    assert!(row(&out.stdout, 1).contains("  pinned  "), "{}", out.stdout);
}

/// PT-C17 e2e + PT-C24 part (P §11.4, D209): `trust-gitlab-registry` on a
/// self-managed origin without a known own path is one warning per
/// project (two CI files); a global `[hosts]` registry gives it effect;
/// on gitlab.com it never has one (`-v` note).
#[tokio::test]
async fn trust_gitlab_registry_effects() {
    let reg = registry().await;
    let api = silent().await;
    let gitlab = [("gitlab.example.com", &api)];
    let on = "trust-gitlab-registry = true\n";
    let xdg = global("tgr-unknown", &[PRIMARY, on].concat());
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let root = scratch("tgr-unknown", IMAGE, OWN_RULE, Some(ORIGIN));
    write(&root, ".gitlab/ci/b.yml", IMAGE);
    let out = run(&reg, &gitlab, &root, &[], &vars).await;
    let want = "pin-toolkit: warning: project .: trust-gitlab-registry has no effect: the \
                own registry path is unknown (own-path-api = false; set registry in \
                [hosts.\"gitlab.example.com\"] of the global config)\n";
    assert_eq!(out.stderr, want);
    let hosts = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n\
                 registry = \"registry.gitlab.example.com\"\n";
    let xdg = global("tgr-registry", &[PRIMARY, on, hosts].concat());
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let ci = "image: registry.gitlab.example.com/other/x:1.0\n";
    let root = scratch("tgr-registry", ci, OWN_RULE, Some(ORIGIN));
    let out = run(&reg, &gitlab, &root, &[], &vars).await;
    assert_eq!(out.stderr, "");
    let r = row(&out.stdout, 1);
    assert!(
        r.contains("  updated  ") && r.contains("/other/x:1.1@sha256:"),
        "{r}"
    );
    let root = scratch(
        "tgr-com",
        IMAGE,
        OWN_RULE,
        Some("https://gitlab.com/Group/App.git"),
    );
    let out = run(&reg, &[], &root, &["-v"], &vars).await;
    let want = format!(
        "pin-toolkit: note: project .: trust-gitlab-registry has no effect on gitlab.com\n{}",
        note(": registry.gitlab.com/group/app (from gitlab.com)")
    );
    assert_eq!(out.stderr, want);
    let root = scratch(
        "tgr-com-plain",
        IMAGE,
        OWN_RULE,
        Some("https://gitlab.com/Group/App.git"),
    );
    assert_eq!(run(&reg, &[], &root, &[], &vars).await.stderr, "");
}

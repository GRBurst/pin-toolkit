//! CI variables at the binary level (V1d-2b): where values come from.
//! Sources (includes, components, the own registry), the registry pre-scan,
//! orphan files and the warnings of files the pass could not read.
#![cfg(all(unix, feature = "gitlab-ci"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Fakes, fake_hex, start_fakes};
use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{Scratch, fakes, origin, repo, run_tuned, scratch_repo, write};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The scratch repo of one run: its files, remote and configs.
#[derive(Default, Clone)]
struct Case<'a> {
    files: Vec<(&'a str, &'a str)>,
    /// Symlinks (name, target), made after the files.
    links: Vec<(&'a str, &'a str)>,
    origin: Option<&'a str>,
    /// The body of `.pin-toolkit.toml`, after `version = 1`.
    repo_config: Option<&'a str>,
    /// The body of the global config, after `version = 1`.
    global: Option<&'a str>,
    args: Vec<&'a str>,
    vars: Vec<(&'a str, &'a str)>,
}

/// What a run left behind.
struct Ran {
    out: Output,
    /// Every file of the case after the run.
    after: BTreeMap<String, String>,
    /// The paths the GitLab fake was asked for.
    asked: Vec<String>,
}

const PRIMARY: &str = "gitlab-host = \"gitlab.example.com\"\n";
const ORIGIN: &str = "https://gitlab.example.com/teama/app.git";
const REGISTRY_HOSTS: [&str; 5] = [
    "docker.io",
    "ghcr.io",
    "registry.example.com",
    "registry.example.com:5050",
    "registry.gitlab.com",
];

async fn go(c: &Case<'_>, f: &Fakes) -> Ran {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    let root = scratch_repo(&format!("sources-{n}"));
    for (rel, text) in &c.files {
        write(&root, rel, text);
    }
    for (name, target) in &c.links {
        std::os::unix::fs::symlink(target, Path::new(&*root).join(name)).unwrap();
    }
    if let Some(url) = c.origin {
        origin(&root, url);
    }
    if let Some(body) = c.repo_config {
        write(&root, ".pin-toolkit.toml", &format!("version = 1\n{body}"));
    }
    let mut vars = c.vars.clone();
    let xdg = c.global.map(|body| {
        let dir = repo(&format!("sources-xdg-{n}"));
        write(
            &dir,
            "pin-toolkit/config.toml",
            &format!("version = 1\n{body}"),
        );
        dir.to_str().unwrap().to_string()
    });
    if let Some(xdg) = &xdg {
        vars.push(("XDG_CONFIG_HOME", xdg));
    }
    let argv: Vec<&str> = ["pin-toolkit"].iter().chain(&c.args).copied().collect();
    let (reg, gl) = (f.registry.uri(), f.gitlab.uri());
    let tune = move |env: &mut ResolverEnv| {
        fakes(reg.clone(), gl.clone())(env);
        for host in REGISTRY_HOSTS {
            env.base_urls.registry.insert(host.into(), reg.clone());
        }
        env.base_urls.gitlab.insert("gitlab.example.com".into(), gl);
    };
    let out = run_tuned(&root, &argv, &vars, tune).await;
    let after = (c.files.iter())
        .map(|(rel, _)| (rel.to_string(), read(&root, rel)))
        .collect();
    let asked = (f.gitlab.received_requests().await.unwrap_or_default())
        .iter()
        .map(|r| r.url.path().to_string())
        .collect();
    if let Some(xdg) = xdg {
        std::fs::remove_dir_all(xdg).unwrap();
    }
    Ran { out, after, asked }
}

fn read(root: &Scratch, rel: &str) -> String {
    std::fs::read_to_string(Path::new(&**root).join(rel)).unwrap()
}

/// A GitLab fake answering the projects API of `project` (encoded path)
/// with `prefix`; anything else is 404.
async fn projects_api(project: &str, prefix: &str) -> MockServer {
    let server = MockServer::start().await;
    let body = serde_json::json!({ "container_registry_image_prefix": prefix });
    Mock::given(method("GET"))
        .and(path(format!("/projects/{project}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    server
}

fn rows(out: &Output) -> Vec<&str> {
    out.stdout
        .lines()
        .filter(|l| l.contains("  gitlab-ci:"))
        .collect()
}

/// The scratch repo of `files` at `origin`, the primary host
/// `gitlab.example.com` set by the global config.
fn at_primary<'a>(files: Vec<(&'a str, &'a str)>) -> Case<'a> {
    Case {
        files,
        origin: Some(ORIGIN),
        global: Some(PRIMARY),
        ..Case::default()
    }
}

/// The fakes of the pin-gitlab-ci harness: a registry digest and a
/// component commit derived from the name (`fake_hex`).
async fn harness() -> Fakes {
    start_fakes().await
}

/// The commit the harness's GitLab answers for `g/p` at tag `1.2.0`.
fn commit() -> String {
    fake_hex("g%2Fp@1.2.0", 40)
}

/// S6 (V §10): a name defined nowhere (settings, group, instance or
/// dotenv) skips at the use site, with the V1c text; nothing is written
/// (delta review H1: a failed use has a row).
#[tokio::test]
async fn s06_undefined_skipped() {
    let text = "a:\n  image: $DEV_MODEL_VERSION_IMAGE\n";
    let ran = go(
        &at_primary(vec![(".gitlab-ci.yml", text)]),
        &harness().await,
    )
    .await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let why = "$DEV_MODEL_VERSION_IMAGE is not defined in the CI files (a settings, group, \
               instance or run-time variable)";
    let want = format!(
        ".gitlab-ci.yml:2  gitlab-ci:image  skipped ({why})  \
         $DEV_MODEL_VERSION_IMAGE -> -  # $DEV_MODEL_VERSION_IMAGE"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], text);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
}

/// S8 (V §6.8 row 37, D409): a component at a computed host is pinned at
/// the use site and the variable text stays, in the include list and the
/// single-map form and as a root `component:`, for `$CI_SERVER_FQDN`,
/// `${CI_SERVER_FQDN}` and `$CI_SERVER_HOST`. G1's per-file `skipped
/// (templated host)` is gone.
#[tokio::test]
async fn s08_computed_host_component() {
    let f = harness().await;
    let sha = commit();
    let forms: [(&str, usize, &str); 3] = [
        (
            "include list",
            2,
            "include:\n  - component: HOST/g/p/c@1.2.0\n",
        ),
        (
            "include map",
            2,
            "include:\n  component: HOST/g/p/c@1.2.0\n",
        ),
        ("root", 1, "component: HOST/g/p/c@1.2.0\n"),
    ];
    for host in ["$CI_SERVER_FQDN", "${CI_SERVER_FQDN}", "$CI_SERVER_HOST"] {
        for (form, line, template) in forms {
            let text = template.replace("HOST", host);
            let ran = go(&at_primary(vec![(".gitlab-ci.yml", &text)]), &f).await;
            let label = format!("{form} {host}");
            assert_eq!(ran.out.code, 0, "{label}: {}", ran.out.stderr);
            assert_eq!(ran.out.stderr, "", "{label}");
            let (old, new) = (format!("{host}/g/p/c@1.2.0"), format!("{host}/g/p/c@{sha}"));
            let want = format!(
                ".gitlab-ci.yml:{line}  gitlab-ci:component  pinned  {old} -> {new}  \
                 # gitlab.example.com/g/p/c@1.2.0"
            );
            assert_eq!(
                rows(&ran.out),
                [want.as_str()],
                "{label}: {}",
                ran.out.stdout
            );
            let pinned = text.replace(&old, &format!("{new}  # 1.2.0"));
            assert_eq!(ran.after[".gitlab-ci.yml"], pinned, "{label}");
            assert!(!ran.out.stdout.contains("templated host"), "{label}");
        }
    }
}

/// S9 (row 38): `@$REF` with `REF` in `variables:` is skipped with GitLab's
/// reading (an include's variables are not the CI file's); the file stays.
#[tokio::test]
async fn s09_ref_variable_in_include() {
    let text = "variables:\n  REF: 1.2.0\ninclude:\n  - component: gitlab.com/g/p/c@$REF\n";
    let ran = go(
        &at_primary(vec![(".gitlab-ci.yml", text)]),
        &harness().await,
    )
    .await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let why = "$REF in include: (CI-file variables do not apply here; GitLab reads it as empty)";
    let want = format!(
        ".gitlab-ci.yml:4  gitlab-ci:component  skipped ({why})  \
         gitlab.com/g/p/c@$REF -> -  # gitlab.com/g/p/c@$REF"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], text);
}

/// A registry that answers, for each `repo:tag@sha256:<hex>` in `text`,
/// that digest, and 404 for any other reference: a file pinned by hand
/// stays `ok` under `--check`.
async fn registry_pinned_in(text: &str) -> MockServer {
    let text = text.to_string();
    let server = MockServer::start().await;
    let answer = move |req: &Request| {
        let rest = req.url.path().strip_prefix("/v2/").unwrap_or_default();
        let (repo, tag) = rest.split_once("/manifests/").unwrap_or_default();
        let digest = (text.split(&format!("{repo}:{tag}@")).nth(1)).and_then(|t| t.get(..71));
        match digest {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    };
    Mock::given(path_regex(r"^/v2/.+/manifests/.+$"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

/// S13 (V §10): this repository's `.gitlab-ci.yml` (`spec: inputs:` and
/// `$[[ inputs.release-tag … ]]`), copied into a scratch repo: the
/// interpolation row is skipped with its step-2 reason, the pinned images
/// are `ok`, and `--check` exits 0 with the file unchanged.
#[tokio::test]
async fn s13_this_repo_ci_file() {
    let text = include_str!("../../../.gitlab-ci.yml");
    let f = Fakes {
        registry: registry_pinned_in(text).await,
        gitlab: start_fakes().await.gitlab,
    };
    let case = Case {
        files: vec![(".gitlab-ci.yml", text)],
        args: vec!["--check"],
        ..Case::default()
    };
    let ran = go(&case, &f).await;
    assert_eq!(ran.out.code, 0, "{}{}", ran.out.stdout, ran.out.stderr);
    let skipped: Vec<&str> = (rows(&ran.out).into_iter())
        .filter(|r| r.contains("  skipped ("))
        .collect();
    assert_eq!(skipped.len(), 1, "{}", ran.out.stdout);
    let why =
        "skipped ($[[ inputs.release-tag | expand_vars | truncate(1,64) ]] interpolation (step 2))";
    assert!(skipped[0].contains(why), "{}", skipped[0]);
    let totals = ran.out.stdout.lines().last().unwrap_or_default();
    let (head, tail) = totals.split_once(", ok: ").expect(totals);
    assert_eq!(head, "pinned: 0", "{totals}");
    assert!(
        tail.ends_with(", updated: 0, skipped: 1, unresolved: 0"),
        "{totals}"
    );
    assert_eq!(ran.after[".gitlab-ci.yml"], text);
    assert_eq!(support::no_summary(&ran.out.stderr), "");
}

/// S26 (V §10): S1 and S8 with `GITLAB_CI` and other predefined values of
/// another project in the environment give the output of the run without
/// them: a local run does not read the job's variables.
#[tokio::test]
async fn s26_ci_env_equal_output() {
    let f = harness().await;
    let s1 = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\na:\n  image: $GO_IMAGE\n";
    let s8 = "include:\n  - component: $CI_SERVER_FQDN/g/p/c@1.2.0\n";
    let env = [
        ("GITLAB_CI", "true"),
        ("CI_REGISTRY", "registry.other.example.com"),
        ("CI_DEFAULT_BRANCH", "trunk"),
        ("CI_PROJECT_PATH", "other/proj"),
        ("CI_PROJECT_NAME", "proj"),
        ("CI_PROJECT_NAMESPACE", "other"),
        (
            "CI_PROJECT_URL",
            "https://gitlab.other.example.com/other/proj",
        ),
    ];
    for (name, text) in [("S1", s1), ("S8", s8)] {
        let plain = at_primary(vec![(".gitlab-ci.yml", text)]);
        let with = Case {
            vars: env.to_vec(),
            ..plain.clone()
        };
        let (a, b) = (go(&plain, &f).await, go(&with, &f).await);
        assert_eq!(a.out.code, 0, "{name}: {}", a.out.stderr);
        assert_ne!(a.after[".gitlab-ci.yml"], text, "{name}: pinned");
        assert_eq!(
            (&b.out.code, &b.out.stdout, &b.out.stderr, &b.after),
            (&a.out.code, &a.out.stdout, &a.out.stderr, &a.after),
            "{name}"
        );
    }
}

/// Row 36 (D331): a definition scalar with escapes is not spliced; the use
/// is skipped before any edit.
#[tokio::test]
async fn row36_escaped_definition_not_spliced() {
    let text = "variables:\n  IMG: \"alpine:3.2\\u0030\"\na:\n  image: $IMG\n";
    let ran = go(
        &at_primary(vec![(".gitlab-ci.yml", text)]),
        &harness().await,
    )
    .await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let want = ".gitlab-ci.yml:4  gitlab-ci:image  skipped (edit site has escapes)  \
                $IMG -> -  # $IMG";
    assert_eq!(rows(&ran.out), [want], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], text);
}

/// Row 37 (D409): root and include forms of a computed-host component, in
/// two files of one run, are both pinned at the use site; neither keeps
/// G1's `templated host` skip.
#[tokio::test]
async fn row37_component_computed_host_both_forms() {
    let sha = commit();
    let include = "include:\n  - component: $CI_SERVER_FQDN/g/p/c@1.2.0\n";
    let root = "component: $CI_SERVER_FQDN/g/p/c@1.2.0\n";
    let files = vec![(".gitlab-ci.yml", include), ("r.gitlab-ci.yml", root)];
    let ran = go(&at_primary(files), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let pinned = |t: &str| t.replace("@1.2.0", &format!("@{sha}  # 1.2.0"));
    assert_eq!(ran.after[".gitlab-ci.yml"], pinned(include));
    assert_eq!(ran.after["r.gitlab-ci.yml"], pinned(root));
    let found = rows(&ran.out);
    assert!(
        found.iter().all(|r| r.contains("  pinned  ")),
        "{}",
        ran.out.stdout
    );
    assert_eq!(found.len(), 2, "{}", ran.out.stdout);
    assert!(
        !ran.out.stdout.contains("templated host"),
        "{}",
        ran.out.stdout
    );
}

/// Row 38: `@$VAR` of an include component with `VAR` defined in YAML (here
/// in an included file) is skipped as in S9; nothing is written.
#[tokio::test]
async fn row38_component_ref_variable_defined_in_yaml() {
    let root = "include:\n  - local: vars.yml\n  - component: gitlab.com/g/p/c@$REF\n";
    let vars = "variables:\n  REF: 1.2.0\n";
    let files = vec![(".gitlab-ci.yml", root), ("vars.yml", vars)];
    let ran = go(&at_primary(files), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let why = "$REF in include: (CI-file variables do not apply here; GitLab reads it as empty)";
    let want = format!(
        ".gitlab-ci.yml:3  gitlab-ci:component  skipped ({why})  \
         gitlab.com/g/p/c@$REF -> -  # gitlab.com/g/p/c@$REF"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], root);
}

/// Row 44: a top-level variable forwarded to a child pipeline by
/// `trigger: include:` — the parent's definition is skipped (also used in
/// the trigger), the child's own use is skipped (forwarded from the parent).
#[tokio::test]
async fn row44_trigger_forwards_variable() {
    let parent = "variables:\n  GO_IMAGE: alpine:3.20\nbuild:\n  image: $GO_IMAGE\n\
                  parent:\n  trigger:\n    include:\n      - local: child.gitlab-ci.yml\n";
    let child = "job:\n  image: $GO_IMAGE\n";
    let files = vec![(".gitlab-ci.yml", parent), ("child.gitlab-ci.yml", child)];
    let ran = go(&at_primary(files), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let up = "skipped ($GO_IMAGE is also used at .gitlab-ci.yml:8 (forwarded to child pipeline \
              child.gitlab-ci.yml))  alpine:3.20 -> -  # alpine:3.20  ($GO_IMAGE used at .gitlab-ci.yml:4)";
    let down = "skipped ($GO_IMAGE is forwarded from the parent pipeline (not modelled))  \
                $GO_IMAGE -> -  # $GO_IMAGE";
    let want = [
        format!(".gitlab-ci.yml:2  gitlab-ci:image  {up}"),
        format!("child.gitlab-ci.yml:2  gitlab-ci:image  {down}"),
    ];
    assert_eq!(rows(&ran.out), want, "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], parent);
    assert_eq!(ran.after["child.gitlab-ci.yml"], child);
}

/// Row 51: a pushed reference (`PUSH_ARGS`' `--destination`) is never a
/// target, and the variable it reads is blocked by rule 2: one skipped row
/// at `TAG`, none for `PUSH_ARGS`, no edit.
#[tokio::test]
async fn row51_pushed_reference_is_never_a_target() {
    let text = "variables:\n  TAG: \"1.0\"\n  PUSH_ARGS: \"--destination reg.example.com/app:$TAG\"\n\
                a:\n  image: reg.example.com/app:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n";
    let ran = go(
        &at_primary(vec![(".gitlab-ci.yml", text)]),
        &harness().await,
    )
    .await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let want = ".gitlab-ci.yml:2  gitlab-ci:image  skipped ($TAG is also used at .gitlab-ci.yml:3 \
                ($PUSH_ARGS))  1.0 -> -  # reg.example.com/app:1.0  ($TAG used at .gitlab-ci.yml:5)";
    assert_eq!(rows(&ran.out), [want], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], text);
}

// ---- the own registry path (V1d2b.T31) ----

const TOOLS: &str = "a:\n  image: $CI_REGISTRY_IMAGE/tools:1.2\n";
const PREFIX: &str = "registry.example.com/teama/app";
const PROJECT: &str = "/projects/teama%2Fapp";
const NO_PATH: &str = "skipped ($CI_REGISTRY_IMAGE cannot be computed here (own registry path \
                       unknown (own-path-api = false)))";
/// A GitLab CI job of `teama/app` on the primary host.
const JOB: [(&str, &str); 5] = [
    ("CI", "true"),
    ("GITLAB_CI", "true"),
    ("CI_PROJECT_PATH", "teama/app"),
    ("CI_SERVER_HOST", "gitlab.example.com"),
    ("CI_REGISTRY_IMAGE", PREFIX),
];

/// The registry fake of the harness (a digest per `repo:ref`) and a projects
/// API answering `prefix` for `project`.
async fn with_api(project: &str, prefix: &str) -> Fakes {
    Fakes {
        registry: start_fakes().await.registry,
        gitlab: projects_api(project, prefix).await,
    }
}

/// The digest the harness's registry serves for `repo:ref` (no host).
fn digest(repo_ref: &str) -> String {
    format!("sha256:{}", fake_hex(repo_ref, 64))
}

/// The row of a `pinned` line-`line` use of `old` (`new` with its digest),
/// the reference as composed in the comment.
fn pinned_row(line: usize, old: &str, new: &str, composed: &str) -> String {
    format!(
        ".gitlab-ci.yml:{line}  gitlab-ci:image  pinned  {old} -> {old}@{d}  # {composed}",
        d = digest(new)
    )
}

/// S50 (V §10): `$CI_REGISTRY_IMAGE/tools:1.2` on the primary host with
/// `--own-path-api`: one projects API request, pinned at the use site, the
/// variable text kept.
#[tokio::test]
async fn s50_own_registry_api() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let case = Case {
        args: vec!["--own-path-api"],
        ..at_primary(vec![(".gitlab-ci.yml", TOOLS)])
    };
    let ran = go(&case, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let old = "$CI_REGISTRY_IMAGE/tools:1.2";
    let want = pinned_row(
        2,
        old,
        "teama/app/tools:1.2",
        "registry.example.com/teama/app/tools:1.2",
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    let pinned = format!("a:\n  image: {old}@{}\n", digest("teama/app/tools:1.2"));
    assert_eq!(ran.after[".gitlab-ci.yml"], pinned);
    assert_eq!(ran.asked, [PROJECT]);
    assert_eq!(support::no_summary(&ran.out.stderr), "");
}

/// S50's CI variant: the job's `CI_REGISTRY_IMAGE` (matching path and
/// host) gives the same output with no projects API request.
#[tokio::test]
async fn s50_ci_variant_no_request() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let local = Case {
        args: vec!["--own-path-api"],
        ..at_primary(vec![(".gitlab-ci.yml", TOOLS)])
    };
    let ci = Case {
        vars: JOB.to_vec(),
        ..local.clone()
    };
    let (a, b) = (
        go(&local, &f).await,
        go(&ci, &with_api("teama%2Fapp", PREFIX).await).await,
    );
    assert_eq!(a.asked, [PROJECT]);
    assert_eq!(b.asked, Vec::<String>::new(), "no request in CI");
    assert!(
        a.after[".gitlab-ci.yml"].contains("@sha256:"),
        "{}",
        a.out.stdout
    );
    assert_eq!(
        (&b.out.code, &b.out.stdout, &b.out.stderr, &b.after),
        (&a.out.code, &a.out.stdout, &a.out.stderr, &a.after)
    );
}

/// S50, origin on a host only the repository's `gitlab-hosts` adds: the
/// own path is unknown (no request to that host), one warning, the use is
/// skipped with its reason.
#[tokio::test]
async fn s50_repo_only_host_own_path_unknown() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let case = Case {
        files: vec![(".gitlab-ci.yml", TOOLS)],
        origin: Some(ORIGIN),
        repo_config: Some("[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n"),
        args: vec!["--own-path-api"],
        ..Case::default()
    };
    let ran = go(&case, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let reason = "gitlab.example.com is not the primary GitLab host or bound in the global [hosts]";
    let why = format!(
        "skipped ($CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown ({reason})))"
    );
    let want = format!(
        ".gitlab-ci.yml:2  gitlab-ci:image  {why}  $CI_REGISTRY_IMAGE/tools:1.2 -> -  \
         # $CI_REGISTRY_IMAGE/tools:1.2"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], TOOLS);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
    let warning = format!(
        "pin-toolkit: warning: own registry path of . unknown ({reason}); only \
         trusted-registries count\n"
    );
    assert_eq!(support::no_summary(&ran.out.stderr), warning);
}

/// S65 (row 85, VD67): without the switch a self-managed origin asks
/// nothing and skips with `own-path-api = false`; the reason is a `-v`
/// note, never the trust warning. On gitlab.com the path is derived
/// offline; in a CI job the job's value is used; neither asks the API.
#[tokio::test]
async fn s65_own_path_api_off() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let local = at_primary(vec![(".gitlab-ci.yml", TOOLS)]);
    let ran = go(&local, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let want = format!(
        ".gitlab-ci.yml:2  gitlab-ci:image  {NO_PATH}  $CI_REGISTRY_IMAGE/tools:1.2 -> -  \
         # $CI_REGISTRY_IMAGE/tools:1.2"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], TOOLS);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
    assert_eq!(support::no_summary(&ran.out.stderr), "", "no trust warning");

    let verbose = Case {
        args: vec!["-v"],
        ..local.clone()
    };
    let ran = go(&verbose, &f).await;
    let note = "pin-toolkit: note: own registry path of . unknown (own-path-api = false)\n";
    assert!(ran.out.stderr.contains(note), "{}", ran.out.stderr);
    assert!(
        !ran.out.stderr.contains("pin-toolkit: warning:"),
        "{}",
        ran.out.stderr
    );

    let com = Case {
        origin: Some("https://gitlab.com/teama/app.git"),
        global: None,
        ..local.clone()
    };
    let ran = go(&com, &f).await;
    let composed = "registry.gitlab.com/teama/app/tools:1.2";
    let want = pinned_row(
        2,
        "$CI_REGISTRY_IMAGE/tools:1.2",
        "teama/app/tools:1.2",
        composed,
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert_eq!(support::no_summary(&ran.out.stderr), "");
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);

    let ci = Case {
        vars: JOB.to_vec(),
        ..local
    };
    let ran = go(&ci, &f).await;
    let want = pinned_row(
        2,
        "$CI_REGISTRY_IMAGE/tools:1.2",
        "teama/app/tools:1.2",
        &format!("{PREFIX}/tools:1.2"),
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
}

// ---- S67: the global `registry` key (fixture `registry-key`) ----

const KEYED: &str =
    "a:\n  image: $CI_REGISTRY_IMAGE/tools:1.2\nb:\n  image: $CI_REGISTRY/teama/base:2.0\n";
const KEY_ORIGIN: &str = "https://gitlab.example.com/TeamA/App.git";
const KEYED_REGISTRY: &str = "registry.example.com:5050";

/// The global config of the fixture: the primary host with a `registry`.
fn registry_key() -> String {
    format!(
        "{PRIMARY}[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n\
         registry = \"{KEYED_REGISTRY}\"\n"
    )
}

fn keyed<'a>(global: Option<&'a str>) -> Case<'a> {
    Case {
        files: vec![(".gitlab-ci.yml", KEYED)],
        origin: Some(KEY_ORIGIN),
        global,
        ..Case::default()
    }
}

/// The two rows of [`KEYED`] when both uses are pinned under the registry
/// `host`.
fn keyed_rows(host: &str) -> [String; 2] {
    [
        pinned_row(
            2,
            "$CI_REGISTRY_IMAGE/tools:1.2",
            "teama/app/tools:1.2",
            &format!("{host}/teama/app/tools:1.2"),
        ),
        pinned_row(
            4,
            "$CI_REGISTRY/teama/base:2.0",
            "teama/base:2.0",
            &format!("{host}/teama/base:2.0"),
        ),
    ]
}

/// S67 (VD72, row 89): a global `[hosts]` `registry` names the own path
/// without a request: both uses are pinned at the use site, and the GitLab
/// fake's log is empty.
#[tokio::test]
async fn s67_registry_key_offline() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let global = registry_key();
    let ran = go(&keyed(Some(&global)), &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(
        rows(&ran.out),
        keyed_rows(KEYED_REGISTRY),
        "{}",
        ran.out.stdout
    );
    let pinned = KEYED
        .replace("1.2\n", &format!("1.2@{}\n", digest("teama/app/tools:1.2")))
        .replace("2.0\n", &format!("2.0@{}\n", digest("teama/base:2.0")));
    assert_eq!(ran.after[".gitlab-ci.yml"], pinned);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
}

/// S67 (a): no `registry` key: S65's skip, and `$CI_REGISTRY` on a
/// self-managed host cannot be computed.
#[tokio::test]
async fn s67a_no_registry_key() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let ran = go(&keyed(Some(PRIMARY)), &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let skip = "skipped ($CI_REGISTRY cannot be computed here (self-managed registry host))";
    let want = [
        format!(
            ".gitlab-ci.yml:2  gitlab-ci:image  {NO_PATH}  $CI_REGISTRY_IMAGE/tools:1.2 -> -  \
             # $CI_REGISTRY_IMAGE/tools:1.2"
        ),
        format!(
            ".gitlab-ci.yml:4  gitlab-ci:image  {skip}  $CI_REGISTRY/teama/base:2.0 -> -  \
             # $CI_REGISTRY/teama/base:2.0"
        ),
    ];
    assert_eq!(rows(&ran.out), want, "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], KEYED);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
}

/// S67 (c): in a CI job (no named global config) the key is not read; the
/// job's `CI_REGISTRY_IMAGE` gives the same path, so the rows equal the
/// local run's (VD72).
#[tokio::test]
async fn s67c_ci_job_value() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let global = registry_key();
    let local = go(&keyed(Some(&global)), &f).await;
    let job = [
        ("CI", "true"),
        ("GITLAB_CI", "true"),
        ("CI_PROJECT_PATH", "TeamA/App"),
        ("CI_SERVER_HOST", "gitlab.example.com"),
        ("CI_REGISTRY_IMAGE", "registry.example.com:5050/teama/app"),
    ];
    let ci = Case {
        vars: job.to_vec(),
        ..keyed(None)
    };
    let ran = go(&ci, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(
        rows(&ran.out),
        keyed_rows(KEYED_REGISTRY),
        "{}",
        ran.out.stdout
    );
    assert_eq!(rows(&ran.out), rows(&local.out));
    assert_eq!(ran.after, local.after);
    assert!(ran.asked.is_empty(), "{:?}", ran.asked);
}

/// S67 (d) (review r8 L6, VD72): files naming only `$CI_REGISTRY_USER` and
/// `$CI_REGISTRY_PASSWORD` do not need the own path: with `--own-path-api`
/// the pre-scan (whole names) asks nothing, and the rows equal the run
/// without the switch.
#[tokio::test]
async fn s67d_prescan_matches_whole_names_only() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let login = "a:\n  image: alpine:3.20\n  script:\n    - docker login -u \"$CI_REGISTRY_USER\" \
                 -p \"$CI_REGISTRY_PASSWORD\" registry.example.com:5050\n";
    let off = Case {
        files: vec![(".gitlab-ci.yml", login)],
        ..keyed(Some(PRIMARY))
    };
    let on = Case {
        args: vec!["--own-path-api"],
        ..off.clone()
    };
    let (a, b) = (go(&off, &f).await, go(&on, &f).await);
    assert!(b.asked.is_empty(), "the pre-scan asked: {:?}", b.asked);
    assert_eq!(rows(&b.out).len(), 1, "{}", b.out.stdout);
    assert_eq!((&b.out.stdout, &b.after), (&a.out.stdout, &a.after));
    assert_eq!(support::no_summary(&b.out.stderr), "");
}

/// L10 (D404): `CI_REGISTRY_IMAGE` only in an included context file (not a
/// run file): the pre-scan finds no name, the model reads the file, and the
/// pass asks once and evaluates again; the use is pinned.
#[tokio::test]
async fn l10_context_file_registry_one_request() {
    let f = with_api("teama%2Fapp", PREFIX).await;
    let root = "include:\n  - local: vars.yml\na:\n  image: $REG/tools:1.2\n";
    let context = "variables:\n  REG: $CI_REGISTRY_IMAGE\n";
    let case = Case {
        args: vec!["--own-path-api"],
        ..at_primary(vec![(".gitlab-ci.yml", root), ("vars.yml", context)])
    };
    let ran = go(&case, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let composed = format!("{PREFIX}/tools:1.2");
    let want = pinned_row(4, "$REG/tools:1.2", "teama/app/tools:1.2", &composed);
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    let pinned = root.replace("1.2\n", &format!("1.2@{}\n", digest("teama/app/tools:1.2")));
    assert_eq!(ran.after[".gitlab-ci.yml"], pinned);
    assert_eq!(ran.after["vars.yml"], context);
    assert_eq!(ran.asked, [PROJECT], "one request");
}

// ---- orphans (S51, row 72) ----

const ORPHAN_NOTE: &str = "pin-toolkit: summary: note: 1 variable pinned in files no pipeline \
     here includes; other projects that include them are not checked";
const GO_DEF: &str = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\ngo:\n  image: $GO_IMAGE\n";

/// A scratch repo whose only run file is the template `templates/go.yml`
/// that no pipeline includes (named on the command line: its name matches
/// no gitlab-ci glob).
fn orphan_template(extra: &[&'static str]) -> Case<'static> {
    Case {
        files: vec![("templates/go.yml", GO_DEF)],
        args: ["gitlab-ci", "templates/go.yml"]
            .iter()
            .chain(extra)
            .copied()
            .collect(),
        ..Case::default()
    }
}

/// S51 (VD61, row 72): an orphan template defines `GO_IMAGE` for its own
/// job: the definition is pinned, and the end-of-run block holds the note
/// naming the file and line, also when nothing else is summarised.
#[tokio::test]
async fn s51_orphan_note() {
    let ran = go(&orphan_template(&[]), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let d = digest("teamc/golang:1.26");
    let want = format!(
        "templates/go.yml:2  gitlab-ci:image  pinned  ghcr.io/teamc/golang:1.26 -> \
         ghcr.io/teamc/golang:1.26@{d}  # ghcr.io/teamc/golang:1.26  \
         ($GO_IMAGE used at templates/go.yml:4)"
    );
    assert_eq!(rows(&ran.out), [want.as_str()], "{}", ran.out.stdout);
    let pinned = GO_DEF.replace("1.26\n", &format!("1.26@{d}\n"));
    assert_eq!(ran.after["templates/go.yml"], pinned);
    let block = format!(
        "pin-toolkit: summary: 0 skipped, 0 unresolved, 0 warnings\n{ORPHAN_NOTE}: \
         templates/go.yml:2\n"
    );
    assert_eq!(ran.out.stderr, block);
}

/// S51: `variable` for 1 and `variables` for more, sites sorted.
#[tokio::test]
async fn s51_orphan_note_counts_variables() {
    let node = "variables:\n  NODE_IMAGE: ghcr.io/teamc/node:20\nnode:\n  image: $NODE_IMAGE\n";
    let files = vec![
        ("templates/go.gitlab-ci.yml", GO_DEF),
        ("templates/node.gitlab-ci.yml", node),
    ];
    let ran = go(
        &Case {
            files,
            ..Case::default()
        },
        &harness().await,
    )
    .await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    let note = ran.out.stderr.lines().last().unwrap_or_default();
    let want = "pin-toolkit: summary: note: 2 variables pinned in files no pipeline here includes; \
                other projects that include them are not checked: \
                templates/go.gitlab-ci.yml:2, templates/node.gitlab-ci.yml:2";
    assert_eq!(note, want, "{}", ran.out.stderr);
}

/// S51: `--no-summary` and `-q` print no note; the JSON report has no
/// orphan key and the note is no warning.
#[tokio::test]
async fn s51_orphan_note_switches_and_json() {
    let f = harness().await;
    for switch in ["--no-summary", "-q"] {
        let ran = go(&orphan_template(&[switch]), &f).await;
        assert_eq!(ran.out.code, 0, "{switch}: {}", ran.out.stderr);
        assert_eq!(ran.out.stderr, "", "{switch}");
        assert!(
            ran.after["templates/go.yml"].contains("@sha256:"),
            "{switch}: pinned"
        );
    }
    let ran = go(&orphan_template(&["--json"]), &f).await;
    let v: serde_json::Value = serde_json::from_str(&ran.out.stdout).expect(&ran.out.stdout);
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    let want = [
        "follow_ups",
        "plugins",
        "projects",
        "results",
        "schema_version",
        "summary",
        "warnings",
    ];
    assert_eq!(keys, want);
    assert_eq!(v["warnings"], serde_json::json!([]));
    assert!(ran.out.stderr.contains(ORPHAN_NOTE), "{}", ran.out.stderr);
}

// ---- strict-resolution at the binary (D348, D349) ----

/// An include glob that matches nothing, and a variable that needs the
/// pipeline's includes to resolve.
const GLOB_CI: &str = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\ninclude:\n  \
                       - local: \"ci/*.yml\"\na:\n  image: $GO_IMAGE\n";

fn glob_case<'a>() -> Case<'a> {
    Case {
        files: vec![(".gitlab-ci.yml", GLOB_CI)],
        ..Case::default()
    }
}

const BLOCKED: &str = ".gitlab-ci.yml:6  gitlab-ci:image  skipped (include ci/*.yml cannot be \
     followed (no file matches))  $GO_IMAGE -> -  # $GO_IMAGE";

fn resolved_row() -> String {
    format!(
        ".gitlab-ci.yml:2  gitlab-ci:image  pinned  ghcr.io/teamc/golang:1.26 -> \
         ghcr.io/teamc/golang:1.26@{}  # ghcr.io/teamc/golang:1.26  \
         ($GO_IMAGE used at .gitlab-ci.yml:6)",
        digest("teamc/golang:1.26")
    )
}

/// D348: strict by default: an include glob that matches nothing blocks the
/// pipeline's variable uses (GitLab would include nothing; the tool cannot
/// tell a typo from that), so the use is skipped and nothing is written.
#[tokio::test]
async fn strict_resolution_default_blocks_no_match_glob() {
    let ran = go(&glob_case(), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(rows(&ran.out), [BLOCKED], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], GLOB_CI);
    assert_eq!(support::no_summary(&ran.out.stderr), "");
}

/// D348: `--no-strict-resolution`, `PIN_TOOLKIT_STRICT_RESOLUTION=false` and
/// the repository's plugin key or global key resolve; each weakening is
/// named by one warning, and a repository's (B.T21b) names the file.
#[tokio::test]
async fn strict_resolution_off_resolves_with_one_warning() {
    let f = harness().await;
    let repo = "pin-toolkit: warning: .pin-toolkit.toml: strict-resolution = false (repository \
                config): an include glob that matches nothing includes nothing\n";
    let guard = "weakens strict-resolution below the defaults and config files\n";
    let cases: [(&str, Case, String); 4] = [
        (
            "flag",
            Case {
                args: vec!["--no-strict-resolution"],
                ..glob_case()
            },
            format!("pin-toolkit: warning: --no-strict-resolution {guard}"),
        ),
        (
            "env",
            Case {
                vars: vec![("PIN_TOOLKIT_STRICT_RESOLUTION", "false")],
                ..glob_case()
            },
            format!("pin-toolkit: warning: PIN_TOOLKIT_STRICT_RESOLUTION {guard}"),
        ),
        (
            "repo plugin key",
            Case {
                repo_config: Some("[plugins.gitlab-ci]\nstrict-resolution = false\n"),
                ..glob_case()
            },
            repo.to_string(),
        ),
        (
            "repo global key",
            Case {
                repo_config: Some("strict-resolution = false\n"),
                ..glob_case()
            },
            repo.to_string(),
        ),
    ];
    for (name, case, warning) in cases {
        let ran = go(&case, &f).await;
        assert_eq!(ran.out.code, 0, "{name}: {}", ran.out.stderr);
        assert_eq!(
            rows(&ran.out),
            [resolved_row()],
            "{name}: {}",
            ran.out.stdout
        );
        let pinned = GLOB_CI.replace("1.26\n", &format!("1.26@{}\n", digest("teamc/golang:1.26")));
        assert_eq!(ran.after[".gitlab-ci.yml"], pinned, "{name}");
        assert_eq!(support::no_summary(&ran.out.stderr), warning, "{name}");
    }
}

/// D349: the highest layer of `strict-resolution` and the plugin key
/// decides: the CLI's `--strict-resolution` beats the repository's plugin
/// key `false`, so the glob blocks again, and the repository is not the
/// one that chose, so no lenient warning.
#[tokio::test]
async fn strict_resolution_cli_beats_repo_plugin_key() {
    let case = Case {
        repo_config: Some("[plugins.gitlab-ci]\nstrict-resolution = false\n"),
        args: vec!["--strict-resolution"],
        ..glob_case()
    };
    let ran = go(&case, &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(rows(&ran.out), [BLOCKED], "{}", ran.out.stdout);
    assert_eq!(ran.after[".gitlab-ci.yml"], GLOB_CI);
    assert_eq!(support::no_summary(&ran.out.stderr), "");
}

// ---- the ignore files FsFiles did not read (D405, V1d2b.T32b) ----

/// An include glob (so `FsFiles` lists the repository) and a repository
/// whose `.gitignore` is a symlink: decision 7 reads no unsafe ignore file.
fn linked_gitignore<'a>(args: &[&'a str]) -> Case<'a> {
    Case {
        files: vec![
            (
                ".gitlab-ci.yml",
                "include:\n  - local: \"ci/*.yml\"\njob:\n  image: alpine:3.20\n",
            ),
            ("ci/a.yml", "x: 1\n"),
            ("ignore.txt", "*.log\n"),
        ],
        links: vec![(".gitignore", "ignore.txt")],
        args: args.to_vec(),
        ..Case::default()
    }
}

const UNSAFE_GITIGNORE: &str =
    "pin-toolkit: warning: .gitignore: ignore file not read (a symbolic link)\n";

/// D405: a run that names its file walks no directory, so only `FsFiles`
/// (listing the repository for the include glob) meets the unsafe
/// `.gitignore`: its `not_read()` is the run's warning, in stderr and in
/// the JSON `warnings`.
#[tokio::test]
async fn fs_not_read_reported() {
    let f = harness().await;
    let named = linked_gitignore(&["gitlab-ci", ".gitlab-ci.yml"]);
    let ran = go(&named, &f).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(support::no_summary(&ran.out.stderr), UNSAFE_GITIGNORE);
    let json = Case {
        args: [named.args.clone(), vec!["--json"]].concat(),
        ..named
    };
    let v: serde_json::Value = serde_json::from_str(&go(&json, &f).await.out.stdout).unwrap();
    let message = "ignore file not read (a symbolic link)";
    let want = serde_json::json!([{ "class": "config", "file": ".gitignore", "message": message }]);
    assert_eq!(v["warnings"], want);
}

/// Decision 7 through the pass: the walk and `FsFiles` both meet the same
/// symlinked `.gitignore`; the two issues are one (the shown path is the
/// same), so `settle` keeps exactly one line.
#[tokio::test]
async fn decision7_warning_once_through_pass() {
    let ran = go(&linked_gitignore(&[]), &harness().await).await;
    assert_eq!(ran.out.code, 0, "{}", ran.out.stderr);
    assert_eq!(support::no_summary(&ran.out.stderr), UNSAFE_GITIGNORE);
}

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
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The scratch repo of one run: its files, remote and configs.
#[derive(Default, Clone)]
struct Case<'a> {
    files: Vec<(&'a str, &'a str)>,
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

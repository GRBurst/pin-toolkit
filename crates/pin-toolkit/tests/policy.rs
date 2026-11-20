//! M-C (P §8): the `[pin]` base settings and `[[pin.rules]]` decide each
//! reference of a run end to end (closest layer first, then specificity;
//! `whose` from the trust inputs), against wiremock fakes.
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

/// The registry (`docker.io` and `registry.example.com`) and the Docker
/// Hub API of a run.
struct Fakes {
    registry: MockServer,
    hub: MockServer,
}

/// Manifests: a digest derived from `repo:ref`; tag lists: alpine
/// `3.20`, `3.24`, every other repository `1.0`, `1.1`.
fn registry_answer(req: &Request) -> ResponseTemplate {
    let rest = req.url.path().strip_prefix("/v2/").unwrap_or_default();
    if let Some((repo, reference)) = rest.split_once("/manifests/") {
        let hex = common::fake_hex(&format!("{repo}:{reference}"), 64);
        return ResponseTemplate::new(200)
            .insert_header("docker-content-digest", format!("sha256:{hex}"));
    }
    if let Some(repo) = rest.strip_suffix("/tags/list") {
        let tags = if repo == "library/alpine" {
            ["3.20", "3.24"]
        } else {
            ["1.0", "1.1"]
        };
        return ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": tags }));
    }
    ResponseTemplate::new(404)
}

/// Fakes where alpine `3.24` is younger than any `min-age-days`.
async fn start() -> Fakes {
    let registry = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+$"))
        .respond_with(registry_answer)
        .mount(&registry)
        .await;
    let hub = MockServer::start().await;
    let results = serde_json::json!([
        {"name": "3.20", "tag_last_pushed": common::TAG_OLD},
        {"name": "3.24", "tag_last_pushed": "2999-01-01T00:00:00Z"},
    ]);
    Mock::given(method("GET"))
        .and(path("/v2/repositories/library/alpine/tags"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"count": 2, "next": null, "results": results})),
        )
        .mount(&hub)
        .await;
    Fakes { registry, hub }
}

fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    let (registry, hub) = (f.registry.uri(), f.hub.uri());
    move |env| {
        for host in ["docker.io", "registry.example.com"] {
            env.base_urls.registry.insert(host.into(), registry.clone());
        }
        env.base_urls.hub = Some(hub);
    }
}

/// A scratch repo with `.gitlab-ci.yml` = `ci` and, when given, the repo
/// config `version = 1` + `config`.
fn scratch(name: &str, ci: &str, config: Option<&str>) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", ci);
    if let Some(config) = config {
        write(
            &root,
            ".pin-toolkit.toml",
            &format!("version = 1\n{config}"),
        );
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

async fn run(f: &Fakes, root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = run_tuned(root, &args, vars, tune(f)).await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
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

const OWN_AND_ALPINE: &str =
    "a:\n  image: registry.example.com/app:1.0\nb:\n  image: alpine:3.20\n";
const TRUSTED: &str = "trusted-registries = [\"registry.example.com\"]\n";

/// PT-C3: a repo `[pin] update = true` updates as `--update` does.
#[tokio::test]
async fn pin_update_base() {
    let f = start().await;
    let ci = "image: alpine:3.20\n";
    let by_file = scratch("policy-update-base", ci, Some("[pin]\nupdate = true\n"));
    let by_flag = scratch("policy-update-flag", ci, None);
    let file = run(&f, &by_file, &[], &[]).await;
    let flag = run(&f, &by_flag, &["--update"], &[]).await;
    assert!(
        row(&flag.stdout, 1).contains("  updated  "),
        "{}",
        flag.stdout
    );
    assert_eq!(file.stdout, flag.stdout);
    assert_eq!(file.stderr, flag.stderr);
}

/// PT-C4: the update settings follow `whose`: a trusted (own) image
/// updates, a third-party one under `min-age-days = 7` is held exactly as
/// `--min-age-days 7` holds it.
#[tokio::test]
async fn whose_splits_update_policy() {
    let f = start().await;
    let xdg = global("policy-whose", TRUSTED);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let rule = "[[pin.rules]]\nwhose = \"third-party\"\nmin-age-days = 7\n";
    let root = scratch("policy-whose", OWN_AND_ALPINE, Some(rule));
    let out = run(&f, &root, &["--update"], &vars).await;
    let own = row(&out.stdout, 2);
    assert!(own.contains("  updated  "), "{own}");
    assert!(
        own.contains("registry.example.com/app:1.1@sha256:"),
        "{own}"
    );
    let held = scratch("policy-whose-held", OWN_AND_ALPINE, None);
    let today = run(&f, &held, &["--update", "--min-age-days", "7"], &vars).await;
    assert_eq!(row(&out.stdout, 4), row(&today.stdout, 4));
    assert!(
        !row(&out.stdout, 4).contains("  updated  "),
        "{}",
        out.stdout
    );
}

/// PT-C6: the CLI base beats a repo rule (closest layer first): `--update`
/// updates an own image a repo rule says not to update.
#[tokio::test]
async fn cli_beats_files_run() {
    let f = start().await;
    let xdg = global("policy-cli-beats", TRUSTED);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let rule = "[[pin.rules]]\nwhose = \"own\"\nupdate = false\n";
    let root = scratch("policy-cli-beats", OWN_AND_ALPINE, Some(rule));
    let out = run(&f, &root, &["--update"], &vars).await;
    let own = row(&out.stdout, 2);
    assert!(own.contains("  updated  "), "{own}");
}

/// PT-C13: a rule `style = "off"` skips the reference with the rule's
/// label, before any lookup.
#[tokio::test]
async fn off_rule_row_run() {
    let f = start().await;
    let rule = "[[pin.rules]]\nwhose = \"third-party\"\nstyle = \"off\"\n";
    let root = scratch("policy-off", "image: alpine:3.20\n", Some(rule));
    let out = run(&f, &root, &[], &[]).await;
    let alpine = row(&out.stdout, 1);
    assert!(alpine.contains("skipped"), "{alpine}");
    assert!(
        alpine.contains("(pinning off by pin.rules[0] in repo)"),
        "{alpine}"
    );
    assert_eq!(f.registry.received_requests().await.unwrap().len(), 0);
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        "image: alpine:3.20\n"
    );
}

/// T40 M2 (D188 amended): a row names the rule by its index in the file,
/// not its place in the precedence order: the file's first rule (two
/// selectors) sorts after its second (one), and the row still says `[0]`.
#[tokio::test]
async fn row_label_is_the_file_index() {
    let f = start().await;
    let rules = "[[pin.rules]]\nwhat = \"gitlab-ci:image\"\nwhose = \"third-party\"\nstyle = \"off\"\n\
                 [[pin.rules]]\nwhose = \"own\"\nupdate = false\n";
    let root = scratch("policy-file-index", "image: alpine:3.20\n", Some(rules));
    let out = run(&f, &root, &[], &[]).await;
    let alpine = row(&out.stdout, 1);
    assert!(
        alpine.contains("(pinning off by pin.rules[0] in repo)"),
        "{alpine}"
    );
}

/// PT-C20: `pin.own` makes an image own (a `whose = "own"` rule applies)
/// without trusting it.
#[tokio::test]
async fn pin_own_is_own_not_trusted() {
    let f = start().await;
    let config = "[pin]\nown = [\"registry.example.com/team\"]\n\
                  [[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
    let ci = "image: registry.example.com/team/app:1.0\n";
    let root = scratch("policy-pin-own", ci, Some(config));
    let out = run(&f, &root, &[], &[]).await;
    let own = row(&out.stdout, 1);
    assert!(own.contains("  updated  "), "{own}");
    assert!(
        own.contains("registry.example.com/team/app:1.1@sha256:"),
        "{own}"
    );
}

const INCLUDE_AND_ALPINE: &str =
    "include:\n  - project: group/lib\n    ref: v1\n    file: /ci.yml\nimage: alpine:3.20\n";

/// [`run`] with the GitLab API of `gitlab.com` at `gitlab`.
async fn run_gitlab(f: &Fakes, gitlab: &MockServer, root: &Path, argv: &[&str]) -> Output {
    let (base, api) = (tune(f), gitlab.uri());
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = run_tuned(root, &args, &[], move |env| {
        base(env);
        env.base_urls.gitlab.insert("gitlab.com".into(), api);
    })
    .await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
    out
}

/// A GitLab fake that must not be asked.
async fn silent_gitlab() -> MockServer {
    let gitlab = MockServer::start().await;
    Mock::given(path_regex(".*"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&gitlab)
        .await;
    gitlab
}

/// PT-C2: a rule turning a whole kind off: the kind is not scanned (no
/// rows, no GitLab request) and `plugins` lists it off.
#[tokio::test]
async fn kind_off_by_rule() {
    let f = start().await;
    let gitlab = silent_gitlab().await;
    let rule = "[[pin.rules]]\nwhat = \"gitlab-ci:include\"\nstyle = \"off\"\n";
    let root = scratch("policy-kind-off", INCLUDE_AND_ALPINE, Some(rule));
    let out = run_gitlab(&f, &gitlab, &root, &[]).await;
    assert!(!out.stdout.contains("gitlab-ci:include"), "{}", out.stdout);
    assert!(
        row(&out.stdout, 5).contains("gitlab-ci:image"),
        "{}",
        out.stdout
    );
    let listing = run_gitlab(&f, &gitlab, &root, &["plugins"]).await;
    let include = pin_gitlab_ci::KINDS
        .iter()
        .find(|k| k.id == "include")
        .unwrap();
    let off = format!("\n  include: off — {}\n", include.help);
    assert!(listing.stdout.contains(&off), "{}", listing.stdout);
}

/// PT-C7: `--pin gitlab-ci:include=off` gives the rows of PT-C2.
#[tokio::test]
async fn pin_flag_off() {
    let f = start().await;
    let gitlab = silent_gitlab().await;
    let rule = "[[pin.rules]]\nwhat = \"gitlab-ci:include\"\nstyle = \"off\"\n";
    let by_rule = scratch("policy-pin-off-rule", INCLUDE_AND_ALPINE, Some(rule));
    let by_flag = scratch("policy-pin-off-flag", INCLUDE_AND_ALPINE, None);
    let rule_run = run_gitlab(&f, &gitlab, &by_rule, &[]).await;
    let flag_run = run_gitlab(&f, &gitlab, &by_flag, &["--pin", "gitlab-ci:include=off"]).await;
    assert!(
        !flag_run.stdout.contains("gitlab-ci:include"),
        "{}",
        flag_run.stdout
    );
    assert_eq!(flag_run.stdout, rule_run.stdout);
}

/// Rows of [`ours_gitlab_server_and_additions_run`]: `pin.rules[0]` turns
/// literal third-party references off, `pin.rules[1]` literal own ones
/// (no lookups; other `where`s stay on, so the kinds are still scanned).
const WHOSE_OFF: &str = "[[pin.rules]]\nwhose = \"third-party\"\nwhere = \"literal\"\n\
                         style = \"off\"\n[[pin.rules]]\nwhose = \"own\"\n\
                         where = \"literal\"\nstyle = \"off\"\n";

/// `"third-party"` or `"own"` by the rule that turned `line` off.
fn whose(stdout: &str, line: u32) -> &'static str {
    let r = row(stdout, line);
    if r.contains("(pinning off by pin.rules[0] in repo)") {
        "third-party"
    } else {
        assert!(r.contains("(pinning off by pin.rules[1] in repo)"), "{r}");
        "own"
    }
}

/// PT-C19 e2e (P §8.3, P5-5, P8.1-4): a component on the self-managed
/// primary (the origin server) is own, one on gitlab.com third-party;
/// `PIN_TOOLKIT_TRUSTED_REGISTRIES` and `--trusted-registry` add to the
/// global list. A repository's `gitlab-hosts` does not make its origin
/// server ours; a global `[hosts]` binding does.
#[tokio::test]
async fn ours_gitlab_server_and_additions_run() {
    let f = start().await;
    let gitlab = silent_gitlab().await;
    let primary = "gitlab-host = \"gitlab.example.com\"\n";
    let file = "trusted-registries = [\"t.example\"]\n";
    let xdg = global("policy-ours-primary", &[primary, file].concat());
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PIN_TOOLKIT_TRUSTED_REGISTRIES", "a.example,b.example"),
    ];
    let ci = "include:\n  - component: gitlab.example.com/g/p/c@1.0\n  \
              - component: gitlab.com/g/p/c@1.0\n\
              a:\n  image: a.example/x:1.0\nb:\n  image: b.example/x:1.0\n\
              c:\n  image: c.example/x:1.0\nd:\n  image: d.example/x:1.0\n\
              t:\n  image: t.example/x:1.0\n";
    let root = scratch("policy-ours-primary", ci, Some(WHOSE_OFF));
    origin(&root, "https://gitlab.example.com/g/app.git");
    let argv = ["--trusted-registry", "c.example"];
    let out = run_hosts(&f, &gitlab, &root, &argv, &vars).await;
    let got: Vec<_> = [2, 3, 5, 7, 9, 11, 13]
        .map(|l| whose(&out.stdout, l))
        .into();
    let (own, third) = ("own", "third-party");
    assert_eq!(got, [own, third, own, own, own, third, own]);
    let repo_hosts =
        format!("[plugins.gitlab-ci]\ngitlab-hosts = [\"git.other.example\"]\n{WHOSE_OFF}");
    let ci = "include:\n  - component: git.other.example/a/p/c@1.0\n";
    let bound = "[hosts.\"git.other.example\"]\nkind = \"gitlab\"\ntoken-env = \"OTHER_TOKEN\"\n";
    for (name, hosts, want) in [
        ("policy-ours-other", "", third),
        ("policy-ours-bound", bound, own),
    ] {
        let xdg = global(name, &[primary, hosts].concat());
        let vars = [("XDG_CONFIG_HOME", xdg.as_str()), ("OTHER_TOKEN", "ot")];
        let root = scratch(name, ci, Some(&repo_hosts));
        origin(&root, "https://git.other.example/a/p.git");
        let out = run_hosts(&f, &gitlab, &root, &[], &vars).await;
        assert_eq!(whose(&out.stdout, 2), want, "{name}");
    }
}

/// [`run`] with every GitLab host of [`ours_gitlab_server_and_additions_run`]
/// at `gitlab`.
async fn run_hosts(
    f: &Fakes,
    gitlab: &MockServer,
    root: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
) -> Output {
    let (base, api) = (tune(f), gitlab.uri());
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = run_tuned(root, &args, vars, move |env| {
        base(env);
        for host in ["gitlab.example.com", "gitlab.com", "git.other.example"] {
            env.base_urls.gitlab.insert(host.into(), api.clone());
        }
    })
    .await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
    out
}

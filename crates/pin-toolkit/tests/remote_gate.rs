//! M-R (P §9.10; D245, D250, D267, D272–D274): the remote-read gate end to
//! end. A repository's own `.pin-toolkit.toml` turns `own-path-api` on;
//! the gate decides, before any request, whether that applies. GitLab
//! and the registries are wiremock fakes; the projects-API fake counts
//! its requests (§G).
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{no_summary, origin, repo, run_tuned, write};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const ORIGIN: &str = "https://gitlab.example.com/group/app.git";
const ID_ORIGIN: &str = "gitlab.example.com/group/app";
const PROJECT: &str = "/api/v4/projects/group%2Fapp";
const DERIVED: &str = "registry.example.com/group/app";
const IMAGE: &str = "image: registry.example.com/group/app/x:1.0\n";
/// §G.1: the repository file that widens `own-path-api`.
const REPO: &str =
    "version = 1\nown-path-api = true\n[[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
/// §G.2: the global file's first lines.
const GLOBAL: &str = "version = 1\ngitlab-host = \"gitlab.example.com\"\n";
const DENY: &str = "[repo-remote-reads]\nmode = \"deny\"\n";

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

/// The registry fake and the GitLab fake whose projects API names
/// [`DERIVED`] as the registry prefix of `group/app`.
struct Fakes {
    registry: MockServer,
    gitlab: MockServer,
}

impl Fakes {
    async fn start() -> Self {
        let registry = MockServer::start().await;
        Mock::given(path_regex(r"^/v2/.+$"))
            .respond_with(registry_answer)
            .mount(&registry)
            .await;
        let gitlab = MockServer::start().await;
        let answer = serde_json::json!({ "container_registry_image_prefix": DERIVED });
        Mock::given(method("GET"))
            .and(path(PROJECT))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .mount(&gitlab)
            .await;
        Self { registry, gitlab }
    }

    /// Every request the GitLab fake received.
    async fn hits(&self) -> usize {
        self.gitlab
            .received_requests()
            .await
            .unwrap_or_default()
            .len()
    }

    fn tune(&self) -> impl FnOnce(&mut ResolverEnv) + use<> {
        let registry = self.registry.uri();
        let gitlab = format!("{}/api/v4", self.gitlab.uri());
        move |env| {
            env.base_urls
                .registry
                .insert("registry.example.com".into(), registry.clone());
            env.base_urls.hub = Some(registry);
            (env.base_urls.gitlab).insert("gitlab.example.com".into(), gitlab);
        }
    }
}

/// A scratch folder (with `.git`, so no walk-up leaves it) holding the
/// global config, the state and home directories, and the projects.
struct Scene {
    dir: PathBuf,
}

impl Scene {
    fn new(name: &str) -> Self {
        Self {
            dir: repo(&format!("gate-{name}")),
        }
    }

    /// The §G.1 repository at `rel`: CI file, repository file `config`,
    /// origin [`ORIGIN`].
    fn app_with(&self, rel: &str, config: &str) -> PathBuf {
        let root = self.dir.join(rel);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        write(&root, ".gitlab-ci.yml", IMAGE);
        write(&root, ".pin-toolkit.toml", config);
        origin(&root, ORIGIN);
        root
    }

    fn app(&self) -> PathBuf {
        self.app_with("app", REPO)
    }

    /// The global config [`GLOBAL`] + `text`.
    fn global(&self, text: &str) {
        write(
            &self.dir,
            "xdg/pin-toolkit/config.toml",
            &format!("{GLOBAL}{text}"),
        );
    }

    fn global_path(&self) -> String {
        let p = self.dir.join("xdg/pin-toolkit/config.toml");
        p.display().to_string()
    }

    fn vars(&self) -> Vec<(String, String)> {
        let at = |k: &str, rel: &str| (k.to_string(), self.dir.join(rel).display().to_string());
        vec![
            at("XDG_CONFIG_HOME", "xdg"),
            at("XDG_STATE_HOME", "state"),
            at("HOME", "home"),
        ]
    }
}

/// A `[[repo-remote-reads.{list}]]` block naming `root` and, when given,
/// `origin`.
fn entry(list: &str, root: &Path, origin: Option<&str>) -> String {
    let origin = origin
        .map(|o| format!("origin = '{o}'\n"))
        .unwrap_or_default();
    format!(
        "[[repo-remote-reads.{list}]]\nroot = '{}'\n{origin}",
        root.display()
    )
}

/// The run of `argv` in `cwd` with the scene's env and `extra`; the
/// GitLab fake's request count.
async fn run(s: &Scene, cwd: &Path, argv: &[&str], extra: &[(&str, &str)]) -> (Output, usize) {
    let fakes = Fakes::start().await;
    let mut vars = s.vars();
    vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = run_tuned(cwd, &args, &vars, fakes.tune()).await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
    let hits = fakes.hits().await;
    (out, hits)
}

/// The gate's line of project `display` with the outcome `rest`.
fn line(display: &str, rest: &str) -> String {
    format!(
        "project {display}: .pin-toolkit.toml turns on own-path-api for gitlab.example.com; {rest}"
    )
}

/// The gate lines of `stderr` (summary block dropped).
fn gate_lines(stderr: &str) -> Vec<String> {
    no_summary(stderr)
        .lines()
        .filter(|l| l.contains(" turns on "))
        .map(str::to_string)
        .collect()
}

fn note(display: &str, rest: &str) -> String {
    format!("pin-toolkit: note: {}", line(display, rest))
}

fn warning(display: &str, rest: &str) -> String {
    format!("pin-toolkit: warning: {}", line(display, rest))
}

fn deny_rest(global: &str) -> String {
    format!(
        "not applied (repo-remote-reads = deny; add the repository to [repo-remote-reads] \
         allow in {global} to allow it)"
    )
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stderr))
}

/// The JSON `warnings[]` entries of class `trust`, as messages.
fn trust_warnings(out: &Output) -> Vec<String> {
    let v = json(out);
    (v["warnings"].as_array().unwrap().iter())
        .filter(|w| w["class"] == "trust")
        .map(|w| w["message"].as_str().unwrap().to_string())
        .collect()
}

/// PT-C26 (§D 1): mode `allow` (the default) applies the widening; one
/// `-v` note names the switch and the host; the projects API is asked.
#[tokio::test]
async fn gate_mode_allow() {
    let s = Scene::new("allow");
    s.global("");
    let app = s.app();
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", "applied (repo-remote-reads = allow)");
    assert_eq!(gate_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(hits, 1);
    let (out, hits) = run(&s, &app, &[], &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 1);
}

/// PT-C26 (§D 2): global `mode = "deny"`: no request, one `trust`
/// warning naming the switch and the global path (also in JSON), and the
/// own-path line names `own-path-api = false` (plan review L10).
#[tokio::test]
async fn gate_global_deny() {
    let s = Scene::new("deny");
    s.global(DENY);
    let app = s.app();
    let want = warning(".", &deny_rest(&s.global_path()));
    let (out, hits) = run(&s, &app, &[], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [want.as_str()], "{}", out.stderr);
    assert_eq!(hits, 0);
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [want.as_str()]);
    let own = "pin-toolkit: note: own registry path of . unknown (own-path-api = false)";
    assert!(out.stderr.lines().any(|l| l == own), "{}", out.stderr);
    assert_eq!(hits, 0);
    let (out, hits) = run(&s, &app, &["--json"], &[]).await;
    let message = want.strip_prefix("pin-toolkit: warning: ").unwrap();
    assert_eq!(trust_warnings(&out), [message]);
    assert_eq!(hits, 0);
}

/// PT-C26 (§D 3; D250): an env `deny` beats a global `allow`; the CLI
/// beats the env.
#[tokio::test]
async fn gate_precedence() {
    let s = Scene::new("precedence");
    s.global("[repo-remote-reads]\nmode = \"allow\"\n");
    let app = s.app();
    let env_deny = [("PIN_TOOLKIT_REPO_REMOTE_READS", "deny")];
    let (out, hits) = run(&s, &app, &[], &env_deny).await;
    let rest = "not applied (repo-remote-reads = deny from PIN_TOOLKIT_REPO_REMOTE_READS)";
    assert_eq!(gate_lines(&out.stderr), [warning(".", rest)]);
    assert_eq!(hits, 0);
    let (out, hits) = run(&s, &app, &["--repo-remote-reads", "deny"], &[]).await;
    let rest = "not applied (repo-remote-reads = deny from --repo-remote-reads)";
    assert_eq!(gate_lines(&out.stderr), [warning(".", rest)]);
    assert_eq!(hits, 0);
    let argv = ["-v", "--repo-remote-reads", "allow"];
    let (out, hits) = run(&s, &app, &argv, &env_deny).await;
    let want = note(".", "applied (repo-remote-reads = allow)");
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 1);
}

/// PT-C26 (§D 5): what is never gated: a global `true` the repository
/// repeats, `--own-path-api`, a `--config` file, a repository `false`.
#[tokio::test]
async fn gate_not_gated() {
    let s = Scene::new("not-gated");
    s.global(&format!("own-path-api = true\n{DENY}"));
    let app = s.app();
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 1);
    s.global(DENY);
    let (out, hits) = run(&s, &app, &["-v", "--own-path-api"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 1);
    write(&s.dir, "named.toml", REPO);
    let named = s.dir.join("named.toml");
    let argv = ["-v", "--config", named.to_str().unwrap()];
    let (out, hits) = run(&s, &app, &argv, &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 1);
    s.global("own-path-api = true\n");
    let off = s.app_with("off", &REPO.replace("= true\n[", "= false\n["));
    let (out, hits) = run(&s, &off, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 0);
}

/// PT-C26 (§D 7, 19, 20; D272): global entries decide before the global
/// mode; an env `deny` beats an allow entry; an omitted origin fails
/// closed both ways.
#[tokio::test]
async fn gate_entries() {
    let s = Scene::new("entries");
    let app = s.app();
    let g = s.global_path();
    let allow = entry("allow", &app, Some(ID_ORIGIN));
    let deny = entry("deny", &app, Some(ID_ORIGIN));
    s.global(&format!("{DENY}{allow}"));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(
        gate_lines(&out.stderr),
        [note(".", &format!("applied (allowed in {g})"))]
    );
    assert_eq!(hits, 1);
    s.global(&deny);
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let denied = note(".", &format!("not applied (denied in {g})"));
    assert_eq!(gate_lines(&out.stderr), [denied.as_str()]);
    assert_eq!(hits, 0);
    s.global(&format!("{allow}{deny}"));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [denied.as_str()]);
    assert_eq!(hits, 0);
    s.global(&allow);
    let env_deny = [("PIN_TOOLKIT_REPO_REMOTE_READS", "deny")];
    let (out, hits) = run(&s, &app, &["-v"], &env_deny).await;
    let rest = "not applied (repo-remote-reads = deny from PIN_TOOLKIT_REPO_REMOTE_READS)";
    assert_eq!(gate_lines(&out.stderr), [warning(".", rest)]);
    assert_eq!(hits, 0);
    s.global(&entry("deny", &app, None));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [denied]);
    assert_eq!(hits, 0);
    s.global(&format!("{DENY}{}", entry("allow", &app, None)));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [warning(".", &deny_rest(&g))]);
    assert_eq!(hits, 0);
}

/// PT-C26 (§D 21; D267; plan review H1): entries name the project through
/// `link -> real` while the run's cwd is `real/app`.
#[cfg(unix)]
#[tokio::test]
async fn gate_entries_symlinked_root() {
    let s = Scene::new("symlinked");
    let app = s.app_with("real/app", REPO);
    std::os::unix::fs::symlink(s.dir.join("real"), s.dir.join("link")).unwrap();
    let linked = s.dir.join("link/app");
    let g = s.global_path();
    s.global(&entry("deny", &linked, Some(ID_ORIGIN)));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", &format!("not applied (denied in {g})"));
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 0);
    s.global(&format!(
        "{DENY}{}",
        entry("allow", &linked, Some(ID_ORIGIN))
    ));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", &format!("applied (allowed in {g})"));
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 1);
}

/// D273 (plan review L6): the line is escaped once, by the renderer: a
/// project directory whose name holds ESC shows `\u{1b}` on stderr (not
/// `\\u{1b}`) where the line names it (the project and its file), and the
/// JSON message holds the raw character.
#[tokio::test]
async fn gate_line_escaped_once() {
    let s = Scene::new("escaped");
    s.global(DENY);
    s.app_with("e\u{1b}sc", REPO);
    let (out, hits) = run(&s, &s.dir, &[], &[]).await;
    let rest = deny_rest(&s.global_path());
    let shown = r"e\u{1b}sc";
    let file = format!("{shown}/.pin-toolkit.toml");
    let want = format!(
        "pin-toolkit: warning: project {shown}: {file} turns on own-path-api for \
         gitlab.example.com; {rest}"
    );
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines, [want], "{}", out.stderr);
    assert!(!out.stderr.contains(r"\\u{1b}"), "{}", out.stderr);
    assert!(!out.stderr.contains('\u{1b}'));
    assert_eq!(hits, 0);
    let (out, _) = run(&s, &s.dir, &["--json"], &[]).await;
    let raw = "e\u{1b}sc";
    let want = format!(
        "project {raw}: {raw}/.pin-toolkit.toml turns on own-path-api for \
         gitlab.example.com; {rest}"
    );
    assert_eq!(trust_warnings(&out), [want], "{}", out.stdout);
    assert!(out.stdout.contains(r"e\u001bsc"), "{}", out.stdout);
}

/// P §9.10 What is gated (rev 8.1 L5): a global `[hosts]` `registry` for
/// the origin host gives the path (step 2b): no gate line, no request.
#[tokio::test]
async fn gate_step_2b() {
    let s = Scene::new("step-2b");
    let hosts = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n\
                 registry = \"registry.example.com\"\n";
    s.global(&format!("{DENY}{hosts}"));
    let app = s.app();
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
    assert_eq!(hits, 0);
}

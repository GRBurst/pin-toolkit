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
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{
    ScriptedTerminal, global_toml, home_env, home_tree, no_summary, origin, repo, run_group,
    run_term, run_term_store, run_tuned, state_file, write,
};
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

/// Extra env pairs of a run.
type Vars<'a> = &'a [(&'a str, &'a str)];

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
        Self::counted(Arc::default()).await
    }

    /// The fakes, each counting every request it answers in `count` as
    /// it arrives (I-PROMPT, F.25).
    async fn counted(count: Arc<AtomicUsize>) -> Self {
        let registry = MockServer::start().await;
        let seen = count.clone();
        Mock::given(path_regex(r"^/v2/.+$"))
            .respond_with(move |r: &Request| {
                seen.fetch_add(1, SeqCst);
                registry_answer(r)
            })
            .mount(&registry)
            .await;
        let gitlab = MockServer::start().await;
        let answer = serde_json::json!({ "container_registry_image_prefix": DERIVED });
        Mock::given(method("GET"))
            .and(path(PROJECT))
            .respond_with(move |_: &Request| {
                count.fetch_add(1, SeqCst);
                ResponseTemplate::new(200).set_body_json(answer.clone())
            })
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

impl Drop for Scene {
    /// M-R.T36 (N9): the folder goes when the test ends.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// M-R.T36 (N9): a scene's folder is removed when the test ends.
#[test]
fn scene_folder_is_removed() {
    let dir = {
        let s = Scene::new("scene-cleanup");
        assert!(s.dir.is_dir());
        s.dir.clone()
    };
    assert!(!dir.exists(), "{}", dir.display());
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
    run_with(s, cwd, argv, extra, None).await
}

/// [`run`] with the terminal `term` (`None`: not interactive).
async fn run_with(
    s: &Scene,
    cwd: &Path,
    argv: &[&str],
    extra: &[(&str, &str)],
    term: Option<&Arc<ScriptedTerminal>>,
) -> (Output, usize) {
    run_full(s, cwd, argv, extra, term, None).await
}

/// [`run_with`] with the store directory `store` (D255 seam, §G.6).
async fn run_full(
    s: &Scene,
    cwd: &Path,
    argv: &[&str],
    extra: &[(&str, &str)],
    term: Option<&Arc<ScriptedTerminal>>,
    store: Option<&Path>,
) -> (Output, usize) {
    let fakes = Fakes::start().await;
    let mut vars = s.vars();
    vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = match (term, store) {
        (Some(term), Some(store)) => {
            run_term_store(cwd, &args, &vars, term, fakes.tune(), store).await
        }
        (Some(term), None) => run_term(cwd, &args, &vars, term, fakes.tune()).await,
        (None, _) => run_tuned(cwd, &args, &vars, fakes.tune()).await,
    };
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

/// The scene's state file (`$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`).
fn state_path(s: &Scene) -> PathBuf {
    s.dir.join("state/pin-toolkit/remote-reads.toml")
}

/// The state file `version = 1` + `entries`.
fn state(s: &Scene, entries: &str) {
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        &format!("version = 1\n{entries}"),
    );
}

/// A remembered `never` for (`root`, `origin`).
fn never(root: &Path, origin: &str) -> String {
    format!(
        "[[repository]]\nroot = '{}'\norigin = '{origin}'\nanswer = \"never\"\n\
         date = \"2026-11-21\"\n",
        root.display()
    )
}

/// A remembered `always` covering the §G.1 request.
fn always(root: &Path) -> String {
    format!(
        "[[repository]]\nroot = '{}'\norigin = '{ID_ORIGIN}'\nanswer = \"always\"\n\
         reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n\
         date = \"2026-11-21\"\n",
        root.display()
    )
}

/// The bytes and mtime of `p`.
fn snapshot(p: &Path) -> (Vec<u8>, std::time::SystemTime) {
    let m = std::fs::symlink_metadata(p).unwrap();
    (std::fs::read(p).unwrap(), m.modified().unwrap())
}

/// The `config` warnings about the state file in `stderr`.
fn state_warnings(stderr: &str) -> Vec<String> {
    no_summary(stderr)
        .lines()
        .filter(|l| l.contains("remembered remote-read answers"))
        .map(str::to_string)
        .collect()
}

/// PT-C28 (§D 8; rev 8.1 M1; plan review L10): a remembered `never`
/// holds in every mode outside CI (a `-v` note naming the file, no
/// warning); a covering global `allow` entry still wins over it.
#[tokio::test]
async fn state_file_never_modes() {
    let s = Scene::new("never-modes");
    let app = s.app();
    state(&s, &never(&app, ID_ORIGIN));
    let denied = note(
        ".",
        &format!("not applied (denied in {})", state_path(&s).display()),
    );
    let mode = |m: &str| format!("[repo-remote-reads]\nmode = \"{m}\"\n");
    let env_allow = [("PIN_TOOLKIT_REPO_REMOTE_READS", "allow")];
    let cases: [(String, &[&str], Vars); 6] = [
        (String::new(), &["-v"], &[]),
        (String::new(), &["-v"], &env_allow),
        (mode("deny"), &["-v", "--repo-remote-reads", "allow"], &[]),
        (mode("ask"), &["-v"], &[]),
        (mode("ask-once"), &["-v"], &[]),
        (mode("deny"), &["-v"], &[]),
    ];
    for (global, argv, extra) in cases {
        s.global(&global);
        let (out, hits) = run(&s, &app, argv, extra).await;
        let case = format!("{global:?} {argv:?} {extra:?}");
        assert_eq!(gate_lines(&out.stderr), [denied.as_str()], "{case}");
        assert_eq!(hits, 0, "{case}");
    }
    s.global(&entry("allow", &app, Some(ID_ORIGIN)));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", &format!("applied (allowed in {})", s.global_path()));
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 1);
}

/// PT-C28 (§D 9; plan review L10): a covering `always` decides under
/// ask-once only; a global `deny` mode and a deny entry still win.
#[tokio::test]
async fn state_file_always() {
    let s = Scene::new("always");
    let app = s.app();
    state(&s, &always(&app));
    let g = s.global_path();
    s.global("[repo-remote-reads]\nmode = \"ask-once\"\n");
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let rest = format!("applied (allowed in {})", state_path(&s).display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &rest)]);
    assert_eq!(hits, 1);
    s.global("[repo-remote-reads]\nmode = \"ask\"\n");
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    let ask = "; not applied: no terminal to ask (repo-remote-reads = ask);";
    assert!(lines[0].starts_with("pin-toolkit: warning: ") && lines[0].contains(ask));
    assert_eq!(hits, 0);
    s.global(DENY);
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(gate_lines(&out.stderr), [warning(".", &deny_rest(&g))]);
    assert_eq!(hits, 0);
    s.global(&format!(
        "[repo-remote-reads]\nmode = \"ask-once\"\n{}",
        entry("deny", &app, Some(ID_ORIGIN))
    ));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", &format!("not applied (denied in {g})"));
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 0);
}

/// D267 (plan review H1): a hand-written `never` whose root names the
/// project through `link -> real` decides.
#[cfg(unix)]
#[tokio::test]
async fn state_file_symlinked_root() {
    let s = Scene::new("state-symlinked");
    let app = s.app_with("real/app", REPO);
    std::os::unix::fs::symlink(s.dir.join("real"), s.dir.join("link")).unwrap();
    state(&s, &never(&s.dir.join("link/app"), ID_ORIGIN));
    s.global("");
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let rest = format!("not applied (denied in {})", state_path(&s).display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &rest)]);
    assert_eq!(hits, 0);
}

/// PT-C28 (plan review L10): a relative `XDG_STATE_HOME` is ignored; the
/// state file is the one below `$HOME`.
#[tokio::test]
async fn state_file_relative_xdg() {
    let s = Scene::new("relative-xdg");
    let app = s.app();
    s.global("");
    state_file(
        &s.dir,
        "home/.local/state/pin-toolkit/remote-reads.toml",
        &format!("version = 1\n{}", never(&app, ID_ORIGIN)),
    );
    let extra = [("XDG_STATE_HOME", "rel/state")];
    let (out, hits) = run(&s, &app, &["-v"], &extra).await;
    let home = s
        .dir
        .join("home/.local/state/pin-toolkit/remote-reads.toml");
    let rest = format!("not applied (denied in {})", home.display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &rest)]);
    assert_eq!(hits, 0);
}

/// PT-C28: an entry for another root or another origin does not decide.
#[tokio::test]
async fn state_file_other_identity() {
    let s = Scene::new("other-identity");
    let app = s.app();
    s.global("");
    let other = format!(
        "{}{}",
        never(&s.dir.join("other"), ID_ORIGIN),
        never(&app, "gitlab.example.com/group/other")
    );
    state(&s, &other);
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = note(".", "applied (repo-remote-reads = allow)");
    assert_eq!(gate_lines(&out.stderr), [want]);
    assert_eq!(hits, 1);
}

/// §D 12 (D252): an unparsable file is ignored with one `config` warning
/// per run (read at most once, also with two projects), and is left as
/// it was.
#[tokio::test]
async fn state_file_unparsable() {
    let s = Scene::new("unparsable");
    let app = s.app();
    s.global("");
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "version = [\n",
    );
    let path = state_path(&s);
    let before = snapshot(&path);
    let prefix = format!(
        "pin-toolkit: warning: {}: remembered remote-read answers ignored (",
        path.display()
    );
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let warned = state_warnings(&out.stderr);
    assert_eq!(warned.len(), 1, "{}", out.stderr);
    assert!(warned[0].starts_with(&prefix), "{}", warned[0]);
    assert_eq!(hits, 1);
    let (out, _) = run(&s, &app, &["--json"], &[]).await;
    let v = json(&out);
    let config: Vec<&serde_json::Value> = (v["warnings"].as_array().unwrap().iter())
        .filter(|w| w["class"] == "config")
        .collect();
    assert_eq!(config.len(), 1, "{v}");
    s.app_with("b", REPO);
    let (out, _) = run(&s, &s.dir, &[], &[]).await;
    assert_eq!(state_warnings(&out.stderr).len(), 1, "{}", out.stderr);
    assert_eq!(snapshot(&path), before);
}

/// §D 12: a symbolic link is not followed: ignored with one warning.
#[cfg(unix)]
#[tokio::test]
async fn state_file_symlink() {
    let s = Scene::new("state-link");
    let app = s.app();
    s.global("");
    write(
        &s.dir,
        "elsewhere.toml",
        &format!("version = 1\n{}", never(&app, ID_ORIGIN)),
    );
    std::fs::create_dir_all(s.dir.join("state/pin-toolkit")).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = state_path(&s).parent().unwrap().to_path_buf();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::os::unix::fs::symlink(s.dir.join("elsewhere.toml"), state_path(&s)).unwrap();
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let want = format!(
        "pin-toolkit: warning: {}: remembered remote-read answers ignored (a symbolic link)",
        state_path(&s).display()
    );
    assert_eq!(state_warnings(&out.stderr), [want]);
    let applied = note(".", "applied (repo-remote-reads = allow)");
    assert_eq!(gate_lines(&out.stderr), [applied]);
    assert_eq!(hits, 1);
}

/// §D 14 (D243, D249): in CI the state file is not opened: no warning
/// on an unparsable one, which stays as it was.
#[tokio::test]
async fn state_file_ci() {
    let s = Scene::new("state-ci");
    let app = s.app();
    s.global("");
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "version = [\n",
    );
    let path = state_path(&s);
    let before = snapshot(&path);
    // PD44: CI reads the global config only when it is named.
    let named = [
        ("CI", "true"),
        ("PIN_TOOLKIT_GLOBAL_CONFIG", &s.global_path()),
    ];
    let (out, hits) = run(&s, &app, &["-v"], &named).await;
    assert_eq!(state_warnings(&out.stderr), Vec::<String>::new());
    let applied = note(".", "applied (repo-remote-reads = allow)");
    assert_eq!(gate_lines(&out.stderr), [applied]);
    assert_eq!(hits, 1);
    assert_eq!(snapshot(&path), before);
}

/// D249: the state file is read only when a decision needs it: a run
/// that widens nothing gives no warning on an unparsable one.
#[tokio::test]
async fn state_file_lazy() {
    let s = Scene::new("state-lazy");
    let app = s.app_with("app", "version = 1\n");
    s.global("");
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "version = [\n",
    );
    let (out, _) = run(&s, &app, &["-v"], &[]).await;
    assert_eq!(state_warnings(&out.stderr), Vec::<String>::new());
    assert_eq!(gate_lines(&out.stderr), Vec::<String>::new());
}

/// The no-terminal warning (rev 8.1) of the scene's project under `mode`.
fn no_terminal(s: &Scene, mode: &str) -> String {
    line(
        ".",
        &format!(
            "not applied: no terminal to ask (repo-remote-reads = {mode}); to allow this \
             repository, add a [[repo-remote-reads.allow]] entry for it to {}; to allow every \
             project for this run, set PIN_TOOLKIT_REPO_REMOTE_READS=allow or pass \
             --repo-remote-reads allow",
            s.global_path()
        ),
    )
}

/// PT-C27 non-interactive part (P §9.10 Interactive, R19; §D 10; D243,
/// D246): ask and ask-once with stdin not a terminal, stderr not a
/// terminal, both terminals in CI, neither: no prompt, one `trust`
/// warning (on stderr, in JSON `warnings[]`, also under `-q`, where only
/// JSON shows it: P §10.2 hides stderr warnings at `quiet`), no
/// request.
#[tokio::test]
async fn no_terminal_variants() {
    let s = Scene::new("no-terminal");
    let app = s.app();
    // PD44: CI reads the global config only when it is named.
    let global = s.global_path();
    let ci = [
        ("CI", "true"),
        ("PIN_TOOLKIT_GLOBAL_CONFIG", global.as_str()),
    ];
    let variants: [(&str, bool, bool, Vars); 4] = [
        ("stdin not a tty", false, true, &[]),
        ("stderr not a tty", true, false, &[]),
        ("both ttys in CI", true, true, &ci),
        ("neither a tty", false, false, &[]),
    ];
    for mode in ["ask", "ask-once"] {
        s.global(&format!("[repo-remote-reads]\nmode = \"{mode}\"\n"));
        let want = no_terminal(&s, mode);
        for (what, tty_in, tty_err, extra) in variants {
            for argv in [&[][..], &["--json"], &["-q"], &["-q", "--json"]] {
                let case = format!("{mode} {what} {argv:?}");
                let term = ScriptedTerminal::with(tty_in, tty_err, &["y", "a"]);
                let (out, hits) = run_with(&s, &app, argv, extra, Some(&term)).await;
                assert_eq!(term.transcript(), "", "{case}");
                assert_eq!(term.unread(), 2, "{case}");
                // P §10.2: `-q` hides stderr warnings; JSON is the same
                // at every level.
                let warned = format!("pin-toolkit: warning: {want}");
                let shown: &[&str] = if argv.contains(&"-q") {
                    &[]
                } else {
                    &[&warned]
                };
                assert_eq!(gate_lines(&out.stderr), shown, "{case}");
                if argv.contains(&"--json") {
                    assert_eq!(trust_warnings(&out), [want.as_str()], "{case}");
                }
                assert_eq!(hits, 0, "{case}");
            }
        }
    }
}

/// `[repo-remote-reads] mode = "{m}"`.
fn mode(m: &str) -> String {
    format!("[repo-remote-reads]\nmode = \"{m}\"\n")
}

/// The prompt's last line under ask-once and under ask (P §9.10 Prompt).
const ONCE: &str = "pin-toolkit: allow? [y]es this run, [a]lways, [n]o this run, ne[v]er \
                    (default: no): ";
const EACH: &str = "pin-toolkit: allow for this run? [y/N]: ";

/// The prompt's body for the scene's app at the canonical `root`, its host
/// marked `marker`.
fn prompt_body(root: &Path, marker: &str) -> String {
    format!(
        "pin-toolkit: repository . ({ID_ORIGIN} at {}) turns on remote reads in \
         .pin-toolkit.toml:\n\
         pin-toolkit:   own-path-api   ask the GitLab projects API for this project's \
         registry path\n\
         pin-toolkit: they may contact: gitlab.example.com ({marker})\n",
        root.display()
    )
}

/// PT-C27 y, n, x x x, end of input, ask (P §9.10 Prompt; D258, D261;
/// plan review L10): the prompt on the terminal, the answer's `-v` note,
/// the request only after `y`, and no state file after `y` or `n`.
#[tokio::test]
async fn prompt_answers() {
    let s = Scene::new("prompt-answers");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let yes = note(".", "applied (answered yes)");
    let declined = note(".", "not applied (declined at the prompt)");
    let token = [("GITLAB_TOKEN", "t0k")];
    let term = ScriptedTerminal::tty(&["y"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &token, Some(&term)).await;
    let body = prompt_body(&root, "with your token");
    assert_eq!(term.transcript(), format!("{body}{ONCE}"));
    assert_eq!(gate_lines(&out.stderr), [yes.as_str()], "{}", out.stderr);
    assert_eq!(hits, 1);
    assert!(!state_path(&s).exists());
    let body = prompt_body(&root, "anonymous");
    let term = ScriptedTerminal::tty(&["n"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), format!("{body}{ONCE}"));
    assert_eq!(gate_lines(&out.stderr), [declined.as_str()]);
    assert_eq!(hits, 0);
    assert!(!state_path(&s).exists());
    // `x x x x`: the last line three times more, then no.
    let term = ScriptedTerminal::tty(&["x", "x", "x", "x"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), format!("{body}{}", ONCE.repeat(4)));
    assert_eq!(term.unread(), 0);
    assert_eq!(gate_lines(&out.stderr), [declined.as_str()]);
    assert_eq!(hits, 0);
    // End of input: no (the line ended).
    let term = ScriptedTerminal::tty(&[]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), format!("{body}{ONCE}\n"));
    assert_eq!(gate_lines(&out.stderr), [declined.as_str()]);
    assert_eq!(hits, 0);
    // ask: `[y/N]`; `a` is no answer there and repeats the line.
    s.global(&mode("ask"));
    let term = ScriptedTerminal::tty(&["a", "y"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), format!("{body}{EACH}{EACH}"));
    assert_eq!(gate_lines(&out.stderr), [yes.as_str()]);
    assert_eq!(hits, 1);
    assert!(!state_path(&s).exists());
    // ask: a covering `always` does not decide; the prompt appears.
    state(&s, &always(&root));
    let before = snapshot(&state_path(&s));
    let term = ScriptedTerminal::tty(&["n"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), format!("{body}{EACH}"));
    assert_eq!(gate_lines(&out.stderr), [declined]);
    assert_eq!(hits, 0);
    assert_eq!(snapshot(&state_path(&s)), before);
}

/// P §9.10 Prompt, Layering (P8): the prompt goes to the terminal only;
/// no line of it reaches the run's stdout or stderr, at any level.
#[tokio::test]
async fn prompt_never_on_stdout() {
    let s = Scene::new("prompt-stdout");
    let app = s.app();
    s.global(&mode("ask-once"));
    for argv in [&["-v"][..], &["--json"], &["-q"], &["-v", "--json"]] {
        for answer in ["y", "n"] {
            let case = format!("{argv:?} {answer}");
            let term = ScriptedTerminal::tty(&[answer]);
            let (out, _) = run_with(&s, &app, argv, &[], Some(&term)).await;
            let transcript = term.transcript();
            assert!(transcript.contains("turns on remote reads"), "{case}");
            for l in transcript.lines().map(str::trim_end) {
                assert!(!out.stdout.contains(l), "{case}: {l}");
                assert!(!out.stderr.contains(l), "{case}: {l}");
            }
        }
    }
}

/// `v` without the gate's own `trust` warning (the one difference a
/// `deny` decision makes in JSON, §13.3).
fn without_gate_warning(mut v: serde_json::Value) -> serde_json::Value {
    let gate = |w: &serde_json::Value| {
        w["class"] == "trust"
            && w["message"]
                .as_str()
                .is_some_and(|m| m.contains(" turns on "))
    };
    if let Some(ws) = v["warnings"].as_array_mut() {
        ws.retain(|w| !gate(w));
    }
    v
}

/// The answers of `prompt_stdout_equals_decision` and the decision each
/// stands for, per mode. A row's replies are its words (`x x x` is three
/// unknown replies); the empty row is end of input.
const EQUAL_ROWS: &[(&str, &str, &str)] = &[
    ("ask", "y", "allow"),
    ("ask", "n", "deny"),
    ("ask-once", "y", "allow"),
    ("ask-once", "n", "deny"),
    ("ask-once", "a", "allow"),
    ("ask-once", "v", "deny"),
    ("ask", "x x x", "deny"),
    ("ask-once", "x x x", "deny"),
    ("ask", "", "deny"),
    ("ask-once", "", "deny"),
];

/// §13.3 stdout property (PT-C27): a prompted run's stdout and exit code
/// equal those of the run with the equivalent `--repo-remote-reads`,
/// human and JSON, but for the `deny` run's own warning in `warnings[]`.
#[tokio::test]
async fn prompt_stdout_equals_decision() {
    let s = Scene::new("prompt-equals");
    let app = s.app();
    for &(m, answer, decision) in EQUAL_ROWS {
        for json_on in [false, true] {
            let case = format!("{m} {answer} json={json_on}");
            let argv: &[&str] = if json_on { &["--json"] } else { &[] };
            s.global(&mode(m));
            let mut flag = vec!["--repo-remote-reads", decision];
            flag.extend_from_slice(argv);
            // Each run starts from the same CI file (a run updates it).
            write(&app, ".gitlab-ci.yml", IMAGE);
            let (decided, _) = run(&s, &app, &flag, &[]).await;
            write(&app, ".gitlab-ci.yml", IMAGE);
            let _ = std::fs::remove_file(state_path(&s));
            let replies: Vec<&str> = answer.split_whitespace().collect();
            let term = ScriptedTerminal::tty(&replies);
            let (prompted, _) = run_with(&s, &app, argv, &[], Some(&term)).await;
            assert!(!term.transcript().is_empty(), "{case}");
            assert_eq!(prompted.code, decided.code, "{case}");
            if json_on {
                let want = without_gate_warning(json(&decided));
                assert_eq!(json(&prompted), want, "{case}");
            } else {
                assert_eq!(prompted.stdout, decided.stdout, "{case}");
            }
        }
    }
}

/// I-PROMPT (D245; F.25): with two projects both prompted, no request of
/// the run (to either fake) precedes any prompt's answer.
#[tokio::test]
async fn prompt_before_any_request() {
    let s = Scene::new("prompt-first");
    s.app_with("a", REPO);
    s.app_with("b", REPO);
    s.global(&mode("ask"));
    let hits = Arc::new(AtomicUsize::new(0));
    let fakes = Fakes::counted(hits.clone()).await;
    let seen = hits.clone();
    let term = ScriptedTerminal::tty(&["y", "y"]).on_read(move || seen.load(SeqCst));
    let vars = s.vars();
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let out = run_term(&s.dir, &["pin-toolkit"], &vars, &term, fakes.tune()).await;
    assert!(out.code <= 1, "stderr: {}", out.stderr);
    assert_eq!(term.reads_seen(), [0, 0], "{}", term.transcript());
    assert!(hits.load(SeqCst) >= 1);
}

/// The terminal text after the prompt's last line (once): the hint.
fn after_prompt(transcript: &str) -> &str {
    transcript.split_once(ONCE).map_or("", |(_, rest)| rest)
}

/// The TOML hint of an answer for the scene's app at `root`: `block` is
/// the entry `state export` prints, without its root and origin lines.
fn toml_hint(s: &Scene, list: &str, root: &Path, lists: &str) -> String {
    let hint = "pin-toolkit: hint:";
    let mut out = format!(
        "{hint} to keep this answer in your configuration, append to {}:\n\
         {hint}   [[repo-remote-reads.{list}]]\n\
         {hint}   root = \"{}\"\n\
         {hint}   origin = \"{ID_ORIGIN}\"\n",
        s.global_path(),
        root.display()
    );
    for l in lists.lines() {
        out += &format!("{hint}   {l}\n");
    }
    out + &format!("{hint} `pin-toolkit state export` prints every remembered answer this way\n")
}

/// The `always` lists of the §G.1 request.
const ALWAYS_LISTS: &str = "reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n";

/// The state file's `date` value, checked to be `YYYY-MM-DD`.
fn state_date(text: &str) -> String {
    let date = (text.lines())
        .find_map(|l| l.strip_prefix("date = \""))
        .and_then(|d| d.strip_suffix('"'))
        .unwrap_or_else(|| panic!("no date: {text}"));
    let shape = date.char_indices().all(|(i, c)| match i {
        4 | 7 => c == '-',
        _ => c.is_ascii_digit(),
    });
    assert!(date.len() == 10 && shape, "{date}");
    date.to_string()
}

/// The state file of one remembered answer for the scene's app at `root`.
fn state_text(root: &Path, answer: &str, lists: &str, date: &str) -> String {
    format!(
        "# Written by pin-toolkit (repo-remote-reads mode = \"ask-once\").\n\
         # Delete an entry, or this file, to be asked again.\n\
         version = 1\n\n\
         [[repository]]\n\
         root = \"{}\"\n\
         origin = \"{ID_ORIGIN}\"\n\
         answer = \"{answer}\"\n\
         {lists}date = \"{date}\"\n",
        root.display()
    )
}

/// The state file's mode bits, its directory's, and the directory's
/// names (no temp file left).
#[cfg(unix)]
fn state_modes(s: &Scene) -> (u32, u32, Vec<String>) {
    use std::os::unix::fs::PermissionsExt;
    let path = state_path(s);
    let dir = path.parent().unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let mut names: Vec<String> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    (mode(&path), mode(dir), names)
}

/// PT-C27 `a` (P §9.10 Write, Hint; D253, D254): an `always` entry
/// with the request's reads and hosts and today's date, mode 0600 in a
/// 0700 directory, no temp file; the hint names the global path; the
/// global config is untouched; the next run is not asked and applies.
#[tokio::test]
async fn prompt_always_writes() {
    let s = Scene::new("prompt-always");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let global = PathBuf::from(s.global_path());
    let before = snapshot(&global);
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    let yes = note(".", "applied (answered yes)");
    assert_eq!(gate_lines(&out.stderr), [yes], "{}", out.stderr);
    assert_eq!(hits, 1);
    let text = std::fs::read_to_string(state_path(&s)).unwrap();
    let date = state_date(&text);
    assert_eq!(text, state_text(&root, "always", ALWAYS_LISTS, &date));
    #[cfg(unix)]
    assert_eq!(
        state_modes(&s),
        (0o600, 0o700, vec!["remote-reads.toml".to_string()])
    );
    let hint = toml_hint(&s, "allow", &root, ALWAYS_LISTS);
    assert_eq!(after_prompt(&term.transcript()), hint);
    assert_eq!(snapshot(&global), before);
    let term = ScriptedTerminal::tty(&[]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), "");
    let rest = format!("applied (allowed in {})", state_path(&s).display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &rest)]);
    assert_eq!(hits, 1);
}

/// PT-C27 `v` (P §9.10 Write, Hint): a `never` entry (no lists) and
/// the deny hint; the next run is not asked and not applied, also under
/// an env `allow`.
#[tokio::test]
async fn prompt_never_writes() {
    let s = Scene::new("prompt-never");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let global = PathBuf::from(s.global_path());
    let before = snapshot(&global);
    let term = ScriptedTerminal::tty(&["v"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    let declined = note(".", "not applied (declined at the prompt)");
    assert_eq!(gate_lines(&out.stderr), [declined], "{}", out.stderr);
    assert_eq!(hits, 0);
    let text = std::fs::read_to_string(state_path(&s)).unwrap();
    let date = state_date(&text);
    assert_eq!(text, state_text(&root, "never", "", &date));
    #[cfg(unix)]
    assert_eq!(state_modes(&s).0, 0o600);
    let hint = toml_hint(&s, "deny", &root, "");
    assert_eq!(after_prompt(&term.transcript()), hint);
    assert_eq!(snapshot(&global), before);
    let denied = note(
        ".",
        &format!("not applied (denied in {})", state_path(&s).display()),
    );
    let env_allow = [("PIN_TOOLKIT_REPO_REMOTE_READS", "allow")];
    for extra in [&[][..], &env_allow] {
        let term = ScriptedTerminal::tty(&["y"]);
        let (out, hits) = run_with(&s, &app, &["-v"], extra, Some(&term)).await;
        assert_eq!(term.transcript(), "", "{extra:?}");
        assert_eq!(gate_lines(&out.stderr), [denied.as_str()], "{extra:?}");
        assert_eq!(hits, 0, "{extra:?}");
    }
}

/// PT-C27, PT-C31 hint (P8-9, P8.1-8, PD60; D254, D255): the hint's
/// block is the entry `state export` prints, TOML that the global config
/// accepts as it is (appended, it allows the repository); with the
/// global config a link into the (fake) store, the hint is the Home
/// Manager module `state export --format nix` prints for the entry.
/// M-R.T31 (security review N6, D279): both compared with the real
/// `state export` output, without its two comment lines.
#[cfg(unix)]
#[tokio::test]
async fn prompt_hint_matches_export() {
    let s = Scene::new("prompt-hint");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let term = ScriptedTerminal::tty(&["a"]);
    run_with(&s, &app, &[], &[], Some(&term)).await;
    let transcript = term.transcript();
    let hint = after_prompt(&transcript);
    assert_eq!(hint, toml_hint(&s, "allow", &root, ALWAYS_LISTS));
    let block: String = (hint.lines())
        .filter_map(|l| l.strip_prefix("pin-toolkit: hint:   "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(block, export_body(&s, &app, "toml").await);
    std::fs::remove_file(state_path(&s)).unwrap();
    s.global(&format!("{}{block}", mode("deny")));
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let rest = format!("applied (allowed in {})", s.global_path());
    assert_eq!(
        gate_lines(&out.stderr),
        [note(".", &rest)],
        "{}",
        out.stderr
    );
    assert_eq!(hits, 1);
    // §G.6: the global config a link into a fake store.
    let store = s.dir.join("store");
    write(
        &store,
        "abc-config.toml",
        &format!("{GLOBAL}{}", mode("ask-once")),
    );
    let global = PathBuf::from(s.global_path());
    std::fs::remove_file(&global).unwrap();
    std::os::unix::fs::symlink(store.join("abc-config.toml"), &global).unwrap();
    std::fs::remove_file(state_path(&s)).ok();
    let before = snapshot(&store.join("abc-config.toml"));
    let term = ScriptedTerminal::tty(&["a"]);
    run_full(&s, &app, &[], &[], Some(&term), Some(&store)).await;
    let h = "pin-toolkit: hint:";
    let nix = format!(
        "{h} to keep this answer, save this Home Manager module as a file and add it to \
         `imports`:\n\
         {h}   {{\n\
         {h}     programs.pin-toolkit.settings.\"repo-remote-reads\".allow = [\n\
         {h}       {{ root = \"{}\"; origin = \"{ID_ORIGIN}\"; reads = [ \"own-path-api\" ]; \
         hosts = [ \"gitlab.example.com\" ]; }}\n\
         {h}     ];\n\
         {h}   }}\n\
         {h} `pin-toolkit state export --format nix` prints every remembered answer as one \
         module\n",
        root.display()
    );
    assert_eq!(after_prompt(&term.transcript()), nix);
    let module: String = (after_prompt(&term.transcript()).lines())
        .filter_map(|l| l.strip_prefix("pin-toolkit: hint:   "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(module, export_body(&s, &app, "nix").await);
    assert_eq!(snapshot(&store.join("abc-config.toml")), before);
}

/// `state export --format {format}` in `cwd` without its two comment
/// lines: the entries as the hint prints them.
async fn export_body(s: &Scene, cwd: &Path, format: &str) -> String {
    let (out, _) = run(s, cwd, &["state", "export", "--format", format], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    (out.stdout.lines().skip(2))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The `could not remember` warning (P §9.10 Write) for the scene's
/// state file with `error`.
fn not_remembered(s: &Scene, error: &str) -> String {
    format!(
        "pin-toolkit: warning: could not remember the answer in {} ({error}); it holds for \
         this run only",
        state_path(s).display()
    )
}

/// The `could not remember` warnings of `stderr`.
fn not_remembered_lines(stderr: &str) -> Vec<String> {
    no_summary(stderr)
        .lines()
        .filter(|l| l.contains("could not remember"))
        .map(str::to_string)
        .collect()
}

/// PT-C28 growth and shrink (§G.5; P11): an `always` whose hosts do not
/// hold the request's is asked again, and `a` replaces it; one whose
/// hosts hold more covers the request.
#[tokio::test]
async fn state_file_growth() {
    let s = Scene::new("growth");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let entry = |hosts: &str| {
        format!(
            "[[repository]]\nroot = '{}'\norigin = '{ID_ORIGIN}'\nanswer = \"always\"\n\
             reads = [\"own-path-api\"]\nhosts = [{hosts}]\ndate = \"2026-11-21\"\n",
            root.display()
        )
    };
    state(&s, &entry("\"other.example\""));
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    let body = prompt_body(&root, "anonymous");
    assert!(term.transcript().starts_with(&format!("{body}{ONCE}")));
    let yes = note(".", "applied (answered yes)");
    assert_eq!(gate_lines(&out.stderr), [yes], "{}", out.stderr);
    assert_eq!(hits, 1);
    let text = std::fs::read_to_string(state_path(&s)).unwrap();
    let date = state_date(&text);
    assert_eq!(text, state_text(&root, "always", ALWAYS_LISTS, &date));
    state(&s, &entry("\"gitlab.example.com\", \"other.example\""));
    let term = ScriptedTerminal::tty(&["n"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert_eq!(term.transcript(), "");
    let rest = format!("applied (allowed in {})", state_path(&s).display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &rest)]);
    assert_eq!(hits, 1);
}

/// Restores a directory's mode 0o755 when dropped (also on a panic).
#[cfg(unix)]
struct Writable(PathBuf);

#[cfg(unix)]
impl Drop for Writable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::Permissions::from_mode(0o755);
        let _ = std::fs::set_permissions(&self.0, mode);
    }
}

/// PT-C28 read-only (§D 13; D253): the state directory cannot be
/// written: the `could not remember` warning, applied this run, the hint
/// still shown, no file; the next run asks again.
#[cfg(unix)]
#[tokio::test]
async fn state_file_readonly() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scene::new("readonly");
    let app = s.app();
    let root = std::fs::canonicalize(&app).unwrap();
    s.global(&mode("ask-once"));
    let dir = state_path(&s).parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let _restore = Writable(dir.clone());
    if std::fs::File::create(dir.join("probe")).is_ok() {
        eprintln!("skipped: permissions do not apply (running as root?)");
        return;
    }
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    let yes = note(".", "applied (answered yes)");
    assert_eq!(gate_lines(&out.stderr), [yes], "{}", out.stderr);
    assert_eq!(hits, 1);
    let want = not_remembered(&s, "permission denied");
    assert_eq!(not_remembered_lines(&out.stderr), [want], "{}", out.stderr);
    assert!(!state_path(&s).exists());
    let hint = toml_hint(&s, "allow", &root, ALWAYS_LISTS);
    assert_eq!(after_prompt(&term.transcript()), hint);
    let term = ScriptedTerminal::tty(&["n"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert!(term.transcript().contains("turns on remote reads"));
    let declined = note(".", "not applied (declined at the prompt)");
    assert_eq!(gate_lines(&out.stderr), [declined]);
    assert_eq!(hits, 0);
}

/// PT-C28 unparsable + `a` (plan review M7; P13): the `ignored`
/// warning, the prompt, `a` applies this run with the `could not
/// remember` warning, and the file's bytes and mtime are unchanged.
#[tokio::test]
async fn state_file_unparsable_answer_a() {
    let s = Scene::new("unparsable-a");
    let app = s.app();
    s.global(&mode("ask-once"));
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "version = [\n",
    );
    let path = state_path(&s);
    let before = snapshot(&path);
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert!(term.transcript().contains("turns on remote reads"));
    let yes = note(".", "applied (answered yes)");
    assert_eq!(gate_lines(&out.stderr), [yes], "{}", out.stderr);
    assert_eq!(hits, 1);
    let ignored = format!(
        "pin-toolkit: warning: {}: remembered remote-read answers ignored (",
        path.display()
    );
    let warned = state_warnings(&out.stderr);
    assert_eq!(warned.len(), 1, "{}", out.stderr);
    assert!(warned[0].starts_with(&ignored), "{}", warned[0]);
    let want = not_remembered(&s, "ignored in this run");
    assert_eq!(not_remembered_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(snapshot(&path), before);
}

/// T28a (security review L2, D276): a state file another user could
/// edit is ignored like a foreign-owned one: a group- or other-writable
/// file, or any file in a group- or other-writable directory, gives one
/// warning naming the file and is left as it was; `a` in such a
/// directory holds for this run only and writes no file.
#[cfg(unix)]
#[tokio::test]
async fn state_file_writable_by_others() {
    use std::os::unix::fs::PermissionsExt;
    let chmod = |p: &Path, m: u32| {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    };
    let s = Scene::new("writable-by-others");
    let app = s.app();
    s.global("");
    state(&s, &never(&app, ID_ORIGIN));
    let path = state_path(&s);
    let dir = path.parent().unwrap().to_path_buf();
    let _restore = Writable(dir.clone());
    let ignored = |reason: &str| {
        format!(
            "pin-toolkit: warning: {}: remembered remote-read answers ignored ({reason})",
            path.display()
        )
    };
    let applied = note(".", "applied (repo-remote-reads = allow)");
    let cases = [
        (0o700, 0o666, "writable by group or others"),
        (0o700, 0o620, "writable by group or others"),
        (0o777, 0o600, "in a directory writable by group or others"),
        (0o775, 0o600, "in a directory writable by group or others"),
    ];
    for (d, f, reason) in cases {
        chmod(&dir, d);
        chmod(&path, f);
        let before = snapshot(&path);
        let (out, hits) = run(&s, &app, &["-v"], &[]).await;
        let case = format!("dir {d:o}, file {f:o}");
        assert_eq!(state_warnings(&out.stderr), [ignored(reason)], "{case}");
        assert_eq!(gate_lines(&out.stderr), [applied.as_str()], "{case}");
        assert_eq!(hits, 1, "{case}");
        assert_eq!(snapshot(&path), before, "{case}");
    }
    // The guard's own control: a 0o700 directory and a 0o600 file decide.
    chmod(&dir, 0o700);
    let (out, hits) = run(&s, &app, &["-v"], &[]).await;
    let denied = format!("not applied (denied in {})", path.display());
    assert_eq!(gate_lines(&out.stderr), [note(".", &denied)]);
    assert_eq!(hits, 0);
    // No file in a loose directory: `a` holds for this run only.
    std::fs::remove_file(&path).unwrap();
    chmod(&dir, 0o777);
    s.global(&mode("ask-once"));
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &app, &["-v"], &[], Some(&term)).await;
    assert!(term.transcript().contains("turns on remote reads"));
    let yes = note(".", "applied (answered yes)");
    assert_eq!(gate_lines(&out.stderr), [yes], "{}", out.stderr);
    assert_eq!(hits, 1);
    let loose = ignored("in a directory writable by group or others");
    assert_eq!(state_warnings(&out.stderr), [loose], "{}", out.stderr);
    let want = not_remembered(&s, "ignored in this run");
    assert_eq!(not_remembered_lines(&out.stderr), [want], "{}", out.stderr);
    assert!(!path.exists());
}

/// D274 (plan review L11; P42): a checkout whose root holds ESC has no
/// identity: the prompt shows the root escaped, `a` applies this run
/// with the `could not remember` warning, no state file, no hint.
#[tokio::test]
async fn prompt_no_identity() {
    let s = Scene::new("no-identity");
    s.global(&mode("ask-once"));
    let app = s.app_with("e\u{1b}sc", REPO);
    let root = std::fs::canonicalize(&app).unwrap();
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, hits) = run_with(&s, &s.dir, &["-v"], &[], Some(&term)).await;
    let shown = |t: &str| t.replace('\u{1b}', r"\u{1b}");
    let d = shown("e\u{1b}sc");
    let body = format!(
        "pin-toolkit: repository {d} ({ID_ORIGIN} at {}) turns on remote reads in \
         {d}/.pin-toolkit.toml:\n\
         pin-toolkit:   own-path-api   ask the GitLab projects API for this project's \
         registry path\n\
         pin-toolkit: they may contact: gitlab.example.com (anonymous)\n",
        shown(&root.display().to_string())
    );
    assert_eq!(term.transcript(), format!("{body}{ONCE}"));
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(
        lines[0].ends_with("; applied (answered yes)"),
        "{}",
        lines[0]
    );
    assert_eq!(hits, 1);
    let want = not_remembered(&s, "the root or origin cannot be stored");
    assert_eq!(not_remembered_lines(&out.stderr), [want], "{}", out.stderr);
    assert!(!state_path(&s).exists());
}

/// PT-C26 loose (D523, D590; P §9.10 rev. 8.1 M2): a trusted loose
/// root's own file is gated like a repository file — under `deny` its
/// `api-includes` and `api-sources` are not applied and the warning
/// names it; for the repository `r` below it lies in a folder
/// `trusted-groups` does not list, so it is gated there too (T35a D608,
/// T39a D609).
#[tokio::test]
async fn gate_loose_trusted_group() {
    let (_dir, home) = home_tree("gate-loose-group");
    let trusted = "trusted-groups = [\"~/projects\"]\n";
    let global = global_toml(&home, &format!("{GLOBAL}{trusted}{DENY}"));
    let x = home.join("projects/x");
    let file = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\napi-sources = true\n\
                [plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/x/y\"\n";
    write(&x, ".pin-toolkit.toml", file);
    write(&x, ".gitlab-ci.yml", IMAGE);
    std::fs::create_dir_all(x.join("r/.git")).unwrap();
    write(&x, "r/.gitlab-ci.yml", IMAGE);

    let fakes = Fakes::start().await;
    let vars = home_env(&home, "");
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let out = run_group(&x, &["pin-toolkit", "--check"], &vars, fakes.tune()).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = [".", "r"].map(|project| {
        format!(
            "pin-toolkit: warning: project {project}: .pin-toolkit.toml turns on api-includes, \
             api-sources for gitlab.example.com; {}",
            deny_rest(&global.display().to_string())
        )
    });
    assert_eq!(gate_lines(&out.stderr), want, "{}", out.stderr);
    assert_eq!(fakes.hits().await, 0, "{}", out.stderr);
}

/// The H1 probe's `x/.pin-toolkit.toml` (M-G checkpoint H1): two remote
/// switches, a trust key and a `sources` URL entry.
const LOOSE_X: &str = "version = 1\ntrusted-registries = [\"evil.example/x\"]\n\
                       [plugins.gitlab-ci]\napi-includes = true\napi-sources = true\n\
                       [plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/x/y\"\n";

/// H1's loose tree: `G` = `~/projects` trusted (global [`GLOBAL`],
/// `trusted-groups`, `extra`), `G/x` without `.git` holding `x_file` and
/// a CI file, `G/x/sub` with a CI file of its own. Returns `x` and the
/// global file.
fn loose_tree(home: &Path, extra: &str, x_file: &str) -> (PathBuf, PathBuf) {
    let trusted = "trusted-groups = [\"~/projects\"]\n";
    let global = global_toml(home, &format!("{GLOBAL}{trusted}{extra}"));
    let x = home.join("projects/x");
    write(&x, ".pin-toolkit.toml", x_file);
    write(&x, ".gitlab-ci.yml", IMAGE);
    write(&x, "sub/.gitlab-ci.yml", IMAGE);
    (x, global)
}

/// `pin-toolkit argv` in `cwd` with `home`'s env (not CI), the fakes'
/// GitLab request count.
async fn run_home(cwd: &Path, argv: &[&str], home: &Path) -> (Output, usize) {
    let vars = home_env(home, "");
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let fakes = Fakes::start().await;
    let out = run_group(cwd, &args, &vars, fakes.tune()).await;
    let hits = fakes.hits().await;
    (out, hits)
}

/// The `config show --origin` lines of the H1 probe file's keys.
fn probe_keys(stdout: &str) -> Vec<String> {
    let keys = [
        "trusted-registries",
        "api-includes",
        "api-sources",
        "sources.",
    ];
    (stdout.lines())
        .filter(|l| keys.iter().any(|k| l.contains(k)))
        .map(str::to_string)
        .collect()
}

/// H1 (M-G checkpoint; D601, P §6.1 and §9.10 changed 2026-12-09): run
/// from the subfolder `x/sub` of a loose tree below the trusted `G`,
/// `x/.pin-toolkit.toml` lies strictly below the innermost trusted folder
/// and is treated exactly like the loose root's own file (PD46, D523):
/// gated (one `deny` line naming it, no read), its `sources` entry in the
/// repository slot (`# repo`), its trust key applied as from `x`. Its
/// `config show` lines equal those of the run from `x`; an explicit path
/// from a sibling folder gates it too.
#[tokio::test]
async fn gate_loose_subfolder() {
    let (_dir, home) = home_tree("gate-loose-sub");
    let (x, global) = loose_tree(&home, DENY, LOOSE_X);
    let sub = x.join("sub");
    let rest = deny_rest(&global.display().to_string());
    let (out, hits) = run_home(&sub, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = format!(
        "pin-toolkit: warning: project .: ../.pin-toolkit.toml turns on api-includes, \
         api-sources for gitlab.example.com; {rest}"
    );
    assert_eq!(gate_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);

    // `pin-toolkit ../x/sub` from a sibling: the walked folder is the root.
    let y = home.join("projects/y");
    std::fs::create_dir_all(&y).unwrap();
    let (out, hits) = run_home(&y, &["--check", "../x/sub"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    let on = "../x/.pin-toolkit.toml turns on api-includes, api-sources for gitlab.example.com";
    assert!(lines[0].contains(on), "{}", lines[0]);
    assert!(lines[0].ends_with(&rest), "{}", lines[0]);
    assert_eq!(hits, 0, "{}", out.stderr);

    // One file, one behaviour, whichever folder the run starts in.
    let show = ["config", "show", "--origin"];
    let (from_x, _) = run_home(&x, &show, &home).await;
    let (from_sub, _) = run_home(&sub, &show, &home).await;
    assert_eq!(from_sub.code, 0, "{}", from_sub.stderr);
    let keys = probe_keys(&from_sub.stdout);
    assert_eq!(keys, probe_keys(&from_x.stdout), "{}", from_sub.stdout);
    let repo = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # repo"#;
    let trust = r#"trusted-registries = ["evil.example/x"]  # group"#;
    for line in [repo, trust] {
        assert!(
            keys.iter().any(|k| k == line),
            "{line}: {}",
            from_sub.stdout
        );
    }
}

/// H1 (D601, D593): a local `sources` path in `x/.pin-toolkit.toml` is
/// S27's config error for the loose project run from `x/sub`, as from `x`.
#[tokio::test]
async fn gate_loose_subfolder_s27() {
    let (_dir, home) = home_tree("gate-loose-sub-s27");
    let local = "version = 1\n[plugins.gitlab-ci.sources]\n\"x/y\" = \"../../.config/glab-cli\"\n";
    let (x, _) = loose_tree(&home, DENY, local);
    for (cwd, file) in [
        (x.join("sub"), "../.pin-toolkit.toml"),
        (x, ".pin-toolkit.toml"),
    ] {
        let (out, hits) = run_home(&cwd, &["--check"], &home).await;
        assert_eq!(out.code, 2, "{file}: {}", out.stderr);
        let s27 = format!(
            "{file}: plugins.gitlab-ci.sources.\"x/y\": local paths in \
             [plugins.gitlab-ci.sources] are allowed only"
        );
        assert!(out.stderr.contains(&s27), "{file}: {}", out.stderr);
        assert_eq!(hits, 0, "{file}: {}", out.stderr);
    }
}

/// H1 (D601, D602): `x/sub`'s own file and `x/.pin-toolkit.toml` are both
/// the loose project's own files: one gate line names both (names only),
/// v₋ drops both, and in the repository slot the nearer entry wins.
#[tokio::test]
async fn gate_loose_subfolder_two_files() {
    let (_dir, home) = home_tree("gate-loose-sub-two");
    let outer = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n\
                 [plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/outer/y\"\n";
    let (x, global) = loose_tree(&home, DENY, outer);
    let sub = x.join("sub");
    let inner = "version = 1\n[plugins.gitlab-ci]\napi-sources = true\n\
                 [plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/inner/y\"\n";
    write(&sub, ".pin-toolkit.toml", inner);
    let (out, hits) = run_home(&sub, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = format!(
        "pin-toolkit: warning: project .: ../.pin-toolkit.toml, .pin-toolkit.toml turns on \
         api-includes, api-sources for gitlab.example.com; {}",
        deny_rest(&global.display().to_string())
    );
    assert_eq!(gate_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);
    let (out, _) = run_home(&sub, &["config", "show", "--origin"], &home).await;
    let want = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/inner/y"  # repo"#;
    let sources: Vec<&str> = (out.stdout.lines())
        .filter(|l| l.contains("sources."))
        .collect();
    assert_eq!(sources, [want], "{}", out.stdout);
}

/// H1, GAP 2 of the M-G sweep (PD46, D523, D609): run from the loose
/// root `x` itself, its own file (not listed, no `.git`) is gated with
/// the one `deny` line naming `.pin-toolkit.toml`, no read, and its keys
/// apply as the loose layer: `sources` entry `# repo`, trust key `# group`
/// (the same lines as from `x/sub`, see `gate_loose_subfolder`).
#[tokio::test]
async fn gate_loose_root_itself() {
    let (_dir, home) = home_tree("gate-loose-root");
    let (x, global) = loose_tree(&home, DENY, LOOSE_X);
    let (out, hits) = run_home(&x, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = format!(
        "pin-toolkit: warning: project .: .pin-toolkit.toml turns on api-includes, \
         api-sources for gitlab.example.com; {}",
        deny_rest(&global.display().to_string())
    );
    assert_eq!(gate_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);
    let (out, _) = run_home(&x, &["config", "show", "--origin"], &home).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let keys = probe_keys(&out.stdout);
    let repo = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # repo"#;
    let trust = r#"trusted-registries = ["evil.example/x"]  # group"#;
    for line in [repo, trust] {
        assert!(keys.iter().any(|k| k == line), "{line}: {}", out.stdout);
    }
}

/// H1 boundaries (D601, T35a D608, T39a D609): a file at a listed
/// folder stays a trusted group layer (not gated, `sources` in the
/// trusted slot), for a loose root and a repository alike.
#[tokio::test]
async fn gate_loose_subfolder_boundaries() {
    let (_dir, home) = home_tree("gate-loose-sub-bounds");
    let show = ["config", "show", "--origin"];
    let group = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # group"#;
    let not_gated = async |cwd: &Path, what: &str| {
        let (out, _) = run_home(cwd, &["--check"], &home).await;
        assert!(out.code <= 1, "{what}: {}", out.stderr);
        assert_eq!(
            gate_lines(&out.stderr),
            Vec::<String>::new(),
            "{what}: {}",
            out.stderr
        );
        let (out, _) = run_home(cwd, &show, &home).await;
        assert!(
            out.stdout.lines().any(|l| l == group),
            "{what}: {}",
            out.stdout
        );
    };
    // The file at `G` itself, run from `x/sub` (x has none).
    let (x, _) = loose_tree(&home, DENY, "version = 1\n");
    write(&home.join("projects"), ".pin-toolkit.toml", LOOSE_X);
    not_gated(&x.join("sub"), "file at G").await;
    // `x` listed itself: its file is at a listed folder.
    write(&home.join("projects"), ".pin-toolkit.toml", "version = 1\n");
    write(&x, ".pin-toolkit.toml", LOOSE_X);
    let both = "trusted-groups = [\"~/projects\", \"~/projects/x\"]\n";
    global_toml(&home, &format!("{GLOBAL}{both}{DENY}"));
    not_gated(&x.join("sub"), "x listed").await;
    // A repository below `x`, `x` listed: x's file is at a listed
    // folder (gated with only `G` listed: T35a).
    let r = x.join("r");
    std::fs::create_dir_all(r.join(".git")).unwrap();
    write(&r, ".gitlab-ci.yml", IMAGE);
    not_gated(&r, "repository below, x listed").await;
}

/// T35a (D608, D601 amended, owner: option B): a `.git` entry does not
/// lift H1's protection. For a repository too, every chain file strictly
/// below the innermost `trusted-groups` entry is treated like a loose
/// project's own file: gated (one line naming it, no request), its
/// `sources` in the repository slot (`# repo`). The review's sp1 (an
/// empty `.git` file at `x/sub`, from `x/sub` and from the archive top
/// `x`: one file, one treatment) and sp2 (a `.git` folder at `x/mid`, run
/// from `x/mid/sub`).
#[tokio::test]
async fn gate_repo_below_innermost() {
    let (_dir, home) = home_tree("gate-repo-below");
    let (x, global) = loose_tree(&home, DENY, LOOSE_X);
    let rest = deny_rest(&global.display().to_string());
    let on = "turns on api-includes, api-sources for gitlab.example.com";
    let line = |project: &str, file: &str| {
        format!("pin-toolkit: warning: project {project}: {file} {on}; {rest}")
    };
    let sub = x.join("sub");
    std::fs::write(sub.join(".git"), "").unwrap();
    let (out, hits) = run_home(&sub, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = [line(".", "../.pin-toolkit.toml")];
    assert_eq!(gate_lines(&out.stderr), want, "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);
    let (out, _) = run_home(&sub, &["config", "show", "--origin"], &home).await;
    let repo = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # repo"#;
    let keys = probe_keys(&out.stdout);
    assert!(keys.iter().any(|k| k == repo), "{}", out.stdout);

    let (out, hits) = run_home(&x, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = [
        line(".", ".pin-toolkit.toml"),
        line("sub", ".pin-toolkit.toml"),
    ];
    assert_eq!(gate_lines(&out.stderr), want, "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);

    std::fs::remove_file(sub.join(".git")).unwrap();
    write(&x, "mid/sub/.gitlab-ci.yml", IMAGE);
    std::fs::create_dir(x.join("mid/.git")).unwrap();
    let (out, hits) = run_home(&x.join("mid/sub"), &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = [line("..", "../../.pin-toolkit.toml")];
    assert_eq!(gate_lines(&out.stderr), want, "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);
}

/// T39a (D609, D608 refined, owner's option B: "list each group folder
/// you want trusted"): a group file is trusted only where its own folder
/// is listed. With the nested entries `~/projects` and `~/projects/x/sub`
/// the unlisted `x/.pin-toolkit.toml` is the project's own file from `x`
/// and from `x/sub` alike (the final review's fp1): gated (one line
/// naming it, no request), `sources` in the repository slot (`# repo`),
/// the same `config show` lines; for the repository `x/sub/r` too.
#[tokio::test]
async fn gate_nested_entries() {
    let (_dir, home) = home_tree("gate-nested-entries");
    let (x, _) = loose_tree(&home, DENY, LOOSE_X);
    let nested = "trusted-groups = [\"~/projects\", \"~/projects/x/sub\"]\n";
    let global = global_toml(&home, &format!("{GLOBAL}{nested}{DENY}"));
    let rest = deny_rest(&global.display().to_string());
    let line = |file: &str| {
        format!(
            "pin-toolkit: warning: project .: {file} turns on api-includes, api-sources \
             for gitlab.example.com; {rest}"
        )
    };
    let sub = x.join("sub");
    let show = ["config", "show", "--origin"];
    let (from_x, _) = run_home(&x, &show, &home).await;
    let (from_sub, _) = run_home(&sub, &show, &home).await;
    assert_eq!(from_sub.code, 0, "{}", from_sub.stderr);
    let keys = probe_keys(&from_sub.stdout);
    assert_eq!(keys, probe_keys(&from_x.stdout), "{}", from_sub.stdout);
    let repo = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # repo"#;
    assert!(keys.iter().any(|k| k == repo), "{}", from_sub.stdout);
    let r = sub.join("r");
    for (cwd, file) in [
        (&x, ".pin-toolkit.toml"),
        (&sub, "../.pin-toolkit.toml"),
        (&r, "../../.pin-toolkit.toml"),
    ] {
        if cwd == &r {
            std::fs::create_dir_all(r.join(".git")).unwrap();
            write(&r, ".gitlab-ci.yml", IMAGE);
        }
        let (out, hits) = run_home(cwd, &["--check"], &home).await;
        assert!(out.code <= 1, "{file}: {}", out.stderr);
        assert_eq!(
            gate_lines(&out.stderr),
            [line(file)],
            "{file}: {}",
            out.stderr
        );
        assert_eq!(hits, 0, "{file}: {}", out.stderr);
    }
}

/// T35a (D608): the review's sp8. `x/sub` is a nested repository with an
/// origin, and x's file widens `own-path-api` with a `whose` rule: under
/// `deny` it is gated (a line naming it, no projects-API request), from
/// `x/sub` and from the archive top `x`.
#[tokio::test]
async fn gate_nested_repo_own_path_api() {
    let (_dir, home) = home_tree("gate-nested-repo");
    let (x, global) = loose_tree(&home, DENY, REPO);
    let sub = x.join("sub");
    std::fs::create_dir_all(sub.join(".git")).unwrap();
    origin(&sub, ORIGIN);
    let rest = deny_rest(&global.display().to_string());
    for (cwd, project, file) in [
        (&sub, ".", "../.pin-toolkit.toml"),
        (&x, "sub", ".pin-toolkit.toml"),
    ] {
        let (out, hits) = run_home(cwd, &["--check"], &home).await;
        assert!(out.code <= 1, "{project}: {}", out.stderr);
        let want = format!(
            "pin-toolkit: warning: project {project}: {file} turns on own-path-api for \
             gitlab.example.com; {rest}"
        );
        let lines = gate_lines(&out.stderr);
        assert!(lines.contains(&want), "{project}: {}", out.stderr);
        assert_eq!(hits, 0, "{project}: {}", out.stderr);
    }
}

/// T35a (D608): a client folder's file below the only listed folder
/// `~/projects` is gated for the repository `clientA/r`; listing
/// `~/projects/clientA` as well trusts it (not gated, `# group`).
#[tokio::test]
async fn gate_client_folder_file() {
    let (_dir, home) = home_tree("gate-client-folder");
    let client = home.join("projects/clientA");
    write(&client, ".pin-toolkit.toml", LOOSE_X);
    let r = client.join("r");
    std::fs::create_dir_all(r.join(".git")).unwrap();
    write(&r, ".gitlab-ci.yml", IMAGE);
    let show = ["config", "show", "--origin"];
    let sources = |slot: &str| {
        format!(r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # {slot}"#)
    };
    let one = "trusted-groups = [\"~/projects\"]\n";
    let global = global_toml(&home, &format!("{GLOBAL}{one}{DENY}"));
    let (out, hits) = run_home(&r, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let want = format!(
        "pin-toolkit: warning: project .: ../.pin-toolkit.toml turns on api-includes, \
         api-sources for gitlab.example.com; {}",
        deny_rest(&global.display().to_string())
    );
    assert_eq!(gate_lines(&out.stderr), [want], "{}", out.stderr);
    assert_eq!(hits, 0, "{}", out.stderr);
    let (out, _) = run_home(&r, &show, &home).await;
    assert!(
        probe_keys(&out.stdout).contains(&sources("repo")),
        "{}",
        out.stdout
    );

    let both = "trusted-groups = [\"~/projects\", \"~/projects/clientA\"]\n";
    global_toml(&home, &format!("{GLOBAL}{both}{DENY}"));
    let (out, _) = run_home(&r, &["--check"], &home).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let none = Vec::<String>::new();
    assert_eq!(gate_lines(&out.stderr), none, "{}", out.stderr);
    let (out, _) = run_home(&r, &show, &home).await;
    assert!(
        probe_keys(&out.stdout).contains(&sources("group")),
        "{}",
        out.stdout
    );
}

/// T35c (D605, D523 amended): listing the loose root `x` itself in
/// `trusted-groups` trusts its file: an ordinary group layer (not gated,
/// `sources` in the trusted slot), whichever folder the run starts in —
/// `x`, `x/sub` or the explicit path `../x` from a sibling.
#[tokio::test]
async fn gate_loose_root_listed() {
    let (_dir, home) = home_tree("gate-loose-listed");
    let (x, _) = loose_tree(&home, DENY, LOOSE_X);
    let both = "trusted-groups = [\"~/projects\", \"~/projects/x\"]\n";
    global_toml(&home, &format!("{GLOBAL}{both}{DENY}"));
    let y = home.join("projects/y");
    std::fs::create_dir_all(&y).unwrap();
    for (cwd, args) in [(&x, &[][..]), (&x.join("sub"), &[]), (&y, &["../x"])] {
        let argv = [&["--check"][..], args].concat();
        let (out, hits) = run_home(cwd, &argv, &home).await;
        assert!(out.code <= 1, "{cwd:?}: {}", out.stderr);
        let none = Vec::<String>::new();
        assert_eq!(gate_lines(&out.stderr), none, "{cwd:?}: {}", out.stderr);
        assert_eq!(hits, 0, "{cwd:?}: {}", out.stderr);
    }
    let show = ["config", "show", "--origin"];
    let (from_x, _) = run_home(&x, &show, &home).await;
    let (from_sub, _) = run_home(&x.join("sub"), &show, &home).await;
    assert_eq!(from_x.code, 0, "{}", from_x.stderr);
    let keys = probe_keys(&from_x.stdout);
    assert_eq!(keys, probe_keys(&from_sub.stdout), "{}", from_x.stdout);
    let group = r#"plugins.gitlab-ci.sources."x/y" = "https://gitlab.example.com/x/y"  # group"#;
    assert!(keys.iter().any(|k| k == group), "{}", from_x.stdout);
}

/// The `-v` D233 notes of `stderr` (`project {display}: group …; repo …`).
fn project_notes(stderr: &str) -> Vec<String> {
    (stderr.lines())
        .filter(|l| l.contains(": group ") && l.contains("; repo "))
        .map(str::to_string)
        .collect()
}

/// T35b (D604): one `.git` predicate. A dangling `.git` symlink is a
/// `.git` entry for the walk, the owner check and the group chain alike,
/// exactly like a `.git` folder or file: the project is the folder holding
/// it, from below it (`x/mid/sub`) and from above it (`x`).
#[cfg(unix)]
#[tokio::test]
async fn dangling_git_link_is_a_repository() {
    let (_dir, home) = home_tree("dangling-git");
    let (x, _) = loose_tree(&home, DENY, LOOSE_X);
    write(&x, "mid/sub/.gitlab-ci.yml", IMAGE);
    let (deep, mid) = (x.join("mid/sub"), x.join("mid"));
    let notes = async |cwd: &Path| {
        let (out, _) = run_home(cwd, &["-v", "--check"], &home).await;
        assert!(out.code <= 1, "{}", out.stderr);
        (project_notes(&out.stderr), out.stderr)
    };
    std::os::unix::fs::symlink("nonexistent", mid.join(".git")).unwrap();
    let (link_deep, err) = notes(&deep).await;
    let want = "pin-toolkit: note: project ..: group ../../.pin-toolkit.toml; repo none";
    assert_eq!(link_deep, [want], "{err}");
    let (link_x, _) = notes(&x).await;
    std::fs::remove_file(mid.join(".git")).unwrap();
    std::fs::create_dir(mid.join(".git")).unwrap();
    assert_eq!(notes(&deep).await.0, link_deep, "as a .git folder");
    let (dir_x, err) = notes(&x).await;
    assert_eq!(link_x, dir_x, "from x, as a .git folder");
    assert!(dir_x.iter().any(|n| n.contains("project mid: ")), "{err}");
}

/// H1 (D601; P §9.10 Prompt, Write): under `ask-once` the loose project
/// run from `x/sub` is asked about `x/.pin-toolkit.toml` as
/// `(root, no origin)`, and `a` writes the state-file entry keyed like a
/// loose root: the canonical `x/sub` with `origin = ""`. The global file
/// is unchanged.
#[tokio::test]
async fn gate_loose_subfolder_prompt() {
    let (_dir, home) = home_tree("gate-loose-sub-prompt");
    let on = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n";
    let (x, global) = loose_tree(&home, &mode("ask-once"), on);
    let sub = x.join("sub");
    let before = snapshot(&global);
    let vars = home_env(&home, "");
    let term = ScriptedTerminal::tty(&["a"]);
    let fakes = Fakes::start().await;
    let p = pin_toolkit::Process {
        args: ["pin-toolkit", "-v", "--check"].map(Into::into).to_vec(),
        env: vars.into_iter().collect(),
        cwd: sub.clone(),
        git_ceiling: Some(support::ceiling()),
        owner_check: None,
        terminal: Some(term.clone()),
        store_dir: None,
    };
    let out = pin_toolkit::execute(p, fakes.tune()).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let root = std::fs::canonicalize(&sub).unwrap();
    let asked = format!(
        "repository . ({}, no origin) turns on remote reads in ../.pin-toolkit.toml:",
        root.display()
    );
    assert!(term.transcript().contains(&asked), "{}", term.transcript());
    let state = home.join(".local/state/pin-toolkit/remote-reads.toml");
    let text = std::fs::read_to_string(&state).unwrap_or_default();
    assert!(text.contains(&root.display().to_string()), "{text}");
    assert!(text.contains("origin = \"\""), "{text}");
    assert!(text.contains("api-includes"), "{text}");
    assert_eq!(snapshot(&global), before);
}

/// `pin-toolkit -v --check` in `cwd` with `home`'s env and `term` (M-G.T34),
/// the fakes' GitLab request count.
async fn run_prompted(
    cwd: &Path,
    home: &Path,
    term: Option<&Arc<ScriptedTerminal>>,
) -> (Output, usize) {
    let fakes = Fakes::start().await;
    let p = pin_toolkit::Process {
        args: ["pin-toolkit", "-v", "--check"].map(Into::into).to_vec(),
        env: home_env(home, "").into_iter().collect(),
        cwd: cwd.to_path_buf(),
        git_ceiling: Some(support::ceiling()),
        owner_check: None,
        terminal: term.map(|t| t.clone() as Arc<dyn pin_toolkit::terminal::Terminal>),
        store_dir: None,
    };
    let out = pin_toolkit::execute(p, fakes.tune()).await;
    (out, fakes.hits().await)
}

/// PT-C26 loose ask-once (M-G.T34; D523, D590; P §9.10 Prompt, Write; review
/// M6): a trusted loose root's own file is gated like a repository file, so
/// under `ask-once` the project is asked as `(root, no origin)`; `a` is
/// written to the state file under `$XDG_STATE_HOME` as an entry for the
/// canonical loose root with `origin = ""`, never to the global file.
#[tokio::test]
async fn gate_loose_trusted_prompt() {
    let (_dir, home) = home_tree("gate-loose-prompt");
    let on = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n";
    let (x, global) = loose_tree(&home, &mode("ask-once"), on);
    let before = snapshot(&global);
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, _) = run_prompted(&x, &home, Some(&term)).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let root = std::fs::canonicalize(&x).unwrap();
    let asked = format!(
        "repository . ({}, no origin) turns on remote reads in .pin-toolkit.toml:",
        root.display()
    );
    assert!(term.transcript().contains(&asked), "{}", term.transcript());
    assert!(term.transcript().contains(ONCE), "{}", term.transcript());
    assert_eq!(term.unread(), 0);
    let line = "pin-toolkit: note: project .: .pin-toolkit.toml turns on api-includes for \
                gitlab.example.com; applied (answered yes)";
    assert_eq!(gate_lines(&out.stderr), [line], "{}", out.stderr);
    let state = home.join(".local/state/pin-toolkit/remote-reads.toml");
    let text = std::fs::read_to_string(&state).unwrap_or_default();
    let key = format!("root = \"{}\"", root.display());
    for want in [
        key.as_str(),
        "origin = \"\"",
        "answer = \"always\"",
        "api-includes",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert_eq!(snapshot(&global), before, "the global file is unchanged");
}

/// M-G.T34 (T22f subfolder variant of `gate_loose_trusted_prompt`): the
/// answer `a` given from `x/sub` is remembered for the canonical `x/sub`
/// (origin `""`); a second run from there without a terminal is not asked
/// and applies the remembered answer; the same run from `x` (another root,
/// no entry) is not covered and, with no terminal, is not applied.
#[tokio::test]
async fn gate_loose_trusted_prompt_remembered() {
    let (_dir, home) = home_tree("gate-loose-prompt-sub");
    let on = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n";
    let (x, global) = loose_tree(&home, &mode("ask-once"), on);
    let sub = x.join("sub");
    let before = snapshot(&global);
    let term = ScriptedTerminal::tty(&["a"]);
    let (out, _) = run_prompted(&sub, &home, Some(&term)).await;
    assert!(out.code <= 1, "{}", out.stderr);
    assert!(
        term.transcript().contains("no origin"),
        "{}",
        term.transcript()
    );
    let state = home.join(".local/state/pin-toolkit/remote-reads.toml");
    let text = std::fs::read_to_string(&state).unwrap_or_default();
    let key = format!(
        "root = \"{}\"",
        std::fs::canonicalize(&sub).unwrap().display()
    );
    assert!(text.contains(&key), "{key}: {text}");
    assert!(text.contains("origin = \"\""), "{text}");
    let remembered = snapshot(&state);

    let (out, _) = run_prompted(&sub, &home, None).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    let allowed = format!("applied (allowed in {})", state.display());
    assert!(lines[0].ends_with(&allowed), "{}", lines[0]);
    assert_eq!(snapshot(&state), remembered, "state file not rewritten");

    let (out, hits) = run_prompted(&x, &home, None).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(lines[0].contains("not applied"), "{}", lines[0]);
    assert_eq!(hits, 0, "{}", out.stderr);
    assert_eq!(snapshot(&global), before, "the global file is unchanged");
}

/// A trusted group `~/projects` (global config: [`GLOBAL`], `trusted-groups`,
/// `extra`) holding `group_file`, and the repository `app` below it with
/// origin [`ORIGIN`], a CI file and `repo_file` (M-G).
fn group_scene(home: &Path, extra: &str, group_file: &str, repo_file: &str) -> (PathBuf, PathBuf) {
    let trusted = "trusted-groups = [\"~/projects\"]\n";
    let global = global_toml(home, &format!("{GLOBAL}{trusted}{extra}"));
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", group_file);
    let app = g.join("app");
    std::fs::create_dir_all(app.join(".git")).unwrap();
    write(&app, ".gitlab-ci.yml", IMAGE);
    write(&app, ".pin-toolkit.toml", repo_file);
    origin(&app, ORIGIN);
    (app, global)
}

/// Every path the GitLab fake received.
async fn paths(fakes: &Fakes) -> Vec<String> {
    let seen = fakes.gitlab.received_requests().await.unwrap_or_default();
    seen.iter().map(|r| r.url.path().to_string()).collect()
}

/// PT-C26 trusted group (M-G.T33; D590, P §9.10): a trusted group's file is
/// trusted like the global: `api-includes`, `api-sources` and
/// `own-path-api` set there are not gated under `mode = "deny"` (no gate
/// line, the reads are made), whereas the same switches in the repository's
/// own file are denied.
#[tokio::test]
async fn gate_trusted_group_not_gated() {
    let (_dir, home) = home_tree("gate-trusted-group");
    // Top-level key first, then the rule that needs the own path.
    let file = "version = 1\nown-path-api = true\n[[pin.rules]]\nwhose = \"own\"\n\
                update = true\n[plugins.gitlab-ci]\napi-includes = true\napi-sources = true\n\
                gitlab-hosts = [\"gitlab.example.com\"]\n[plugins.gitlab-ci.sources]\n\
                \"team/lib\" = \"https://gitlab.example.com/team/lib\"\n";
    let (app, global) = group_scene(&home, DENY, file, "version = 1\n");
    let vars = home_env(&home, "");
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();

    let fakes = Fakes::start().await;
    let out = run_group(&app, &["pin-toolkit", "-v", "--check"], &vars, fakes.tune()).await;
    assert!(out.code <= 1, "{}", out.stderr);
    assert_eq!(
        gate_lines(&out.stderr),
        Vec::<String>::new(),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("not applied"), "{}", out.stderr);
    // The own path is read (own-path-api).
    assert_eq!(paths(&fakes).await, [PROJECT], "{}", out.stderr);
    // api-sources applies: the group's `sources` entry is not passed over.
    assert!(!out.stderr.contains("sources entry"), "{}", out.stderr);

    // Control: the same switches in the repository's own file are gated.
    write(&app, ".pin-toolkit.toml", file);
    write(&home.join("projects"), ".pin-toolkit.toml", "version = 1\n");
    let fakes = Fakes::start().await;
    let out = run_group(&app, &["pin-toolkit", "--check"], &vars, fakes.tune()).await;
    assert!(out.code <= 1, "{}", out.stderr);
    let lines = gate_lines(&out.stderr);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    let on = "turns on own-path-api, api-includes, api-sources for gitlab.example.com";
    assert!(lines[0].contains(on), "{}", lines[0]);
    assert!(
        lines[0].contains(&deny_rest(&global.display().to_string())),
        "{}",
        lines[0]
    );
    assert_eq!(fakes.hits().await, 0, "{}", out.stderr);
}

/// PT-C26 (M-G.T33; P §9.10, D524): `[repo-remote-reads]` in a group file is
/// a config error naming the key and the layer (a group cannot loosen the
/// gate), whatever the mode; no remote read is made.
#[tokio::test]
async fn gate_group_rejects_repo_remote_reads() {
    let (_dir, home) = home_tree("gate-group-rejects");
    let (app, _) = group_scene(&home, "", "version = 1\n", REPO);
    let vars = home_env(&home, "");
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let want = "pin-toolkit: ../.pin-toolkit.toml: `repo-remote-reads` is a personal setting; it is \
                not allowed in a group config (a repository cannot loosen its own gate; see \
                README \"Remote reads\")";
    for mode in ["allow", "deny"] {
        let text = format!("version = 1\n[repo-remote-reads]\nmode = \"{mode}\"\n");
        write(&home.join("projects"), ".pin-toolkit.toml", &text);
        let fakes = Fakes::start().await;
        let out = run_group(&app, &["pin-toolkit", "--check"], &vars, fakes.tune()).await;
        assert_eq!(out.code, 2, "{mode}: {}", out.stderr);
        assert!(out.stderr.contains(want), "{mode}: {}", out.stderr);
        assert_eq!(fakes.hits().await, 0, "{mode}: {}", out.stderr);
    }
}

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

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{ScriptedTerminal, no_summary, origin, repo, run_term, run_tuned, write};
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
    let fakes = Fakes::start().await;
    let mut vars = s.vars();
    vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    let out = match term {
        Some(term) => run_term(cwd, &args, &vars, term, fakes.tune()).await,
        None => run_tuned(cwd, &args, &vars, fakes.tune()).await,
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
    write(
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
    write(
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
    write(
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
    write(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "version = [\n",
    );
    let path = state_path(&s);
    let before = snapshot(&path);
    let (out, hits) = run(&s, &app, &["-v"], &[("CI", "true")]).await;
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
    write(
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
    let ci = [("CI", "true")];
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

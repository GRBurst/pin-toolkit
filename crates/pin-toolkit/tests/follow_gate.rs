//! A3 (V1e1a.T37–T40; `docs/plans/v1e1a-follow-api.md` §E, §G.3): the
//! remote-read gate and the hosts a followed read may go to, through the
//! binary. One wiremock stands for every host: GitLab host `H` is served
//! under `/gl/H`, registry host `H` under `/h/H`, so the request log names
//! the host each request went to. Every run calls `assert_no_marker`
//! (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_toolkit::{Process, execute};
use support::{Run, Scratch, ScriptedTerminal, assert_no_marker, ceiling, group, origin, write};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The GitLab hosts the stub serves (`/gl/{host}`).
const GITLAB_HOSTS: [&str; 5] = [
    "gitlab.com",
    "gitlab.example.com",
    "other.example.com",
    "gitlab.other.example",
    "tenant.gitlab-dedicated.com",
];

/// The registry hosts the stub serves (`/h/{host}`).
const REGISTRY_HOSTS: [&str; 4] = [
    "docker.io",
    "registry.example.com",
    "evil.example.com",
    "example.com",
];

/// What the stub answers for a Files API read of (host, project, file).
#[derive(Clone, Copy)]
enum Body {
    /// 200 with the text.
    Text(&'static str),
}

/// A followed file the stub serves: (host, project, file, answer).
type Served = (&'static str, &'static str, &'static str, Body);

/// The stub: registries answer a digest per manifest; GitLab answers a
/// served file, a tag's commit for every `/repository/tags/{t}` (a 301
/// for projects in `moved_tags`), and 404 for everything else.
struct Stub {
    served: Vec<Served>,
    moved_tags: Vec<&'static str>,
}

/// A 40-hex commit derived from `seed`.
fn hex40(seed: &str) -> String {
    let d = manifest_digest(seed.as_bytes());
    d.strip_prefix("sha256:").unwrap()[..40].to_string()
}

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        if let Some(rest) = path.strip_prefix("/h/") {
            return match rest.split_once("/manifests/") {
                Some(_) => ResponseTemplate::new(200)
                    .insert_header("docker-content-digest", manifest_digest(rest.as_bytes())),
                None => ResponseTemplate::new(404),
            };
        }
        let Some((host, api)) = path.strip_prefix("/gl/").and_then(|r| r.split_once('/')) else {
            return ResponseTemplate::new(404);
        };
        let Some(rest) = api.strip_prefix("projects/") else {
            return ResponseTemplate::new(404);
        };
        if let Some((project, tag)) = rest.split_once("/repository/tags/") {
            let project = project.replace("%2F", "/");
            if self.moved_tags.contains(&project.as_str()) {
                let to = format!("/gl/{host}/projects/123/repository/tags/{tag}");
                return ResponseTemplate::new(301).insert_header("Location", to);
            }
            let commit =
                serde_json::json!({ "commit": { "id": hex40(&format!("{project}@{tag}")) } });
            return ResponseTemplate::new(200).set_body_json(commit);
        }
        let file = rest
            .strip_suffix("/raw")
            .and_then(|r| r.split_once("/repository/files/"))
            .and_then(|(project, file)| {
                let (project, file) = (project.replace("%2F", "/"), file.replace("%2F", "/"));
                (self.served.iter()).find(|s| s.0 == host && s.1 == project && s.2 == file)
            });
        match file.map(|s| s.3) {
            Some(Body::Text(t)) => ResponseTemplate::new(200).set_body_string(t),
            None => ResponseTemplate::new(404),
        }
    }
}

/// A scene: a scratch folder (no `.git`; runs stop `.git` lookups at
/// [`ceiling`]) holding the project `app`, the global config (`xdg`), the
/// state (`state`) and HOME (`home`).
struct Scene {
    dir: Scratch,
}

impl Scene {
    fn new(name: &str) -> Self {
        Self {
            dir: Scratch(group(&format!("gate-{name}"))),
        }
    }

    fn app(&self) -> std::path::PathBuf {
        self.dir.join("app")
    }

    /// Writes `files` into `app`.
    fn files(&self, files: &[(&str, &str)]) {
        for (rel, text) in files {
            write(&self.app(), rel, text);
        }
    }

    /// Makes `app` a git checkout with the origin `url`.
    fn git(&self, url: &str) {
        std::fs::create_dir_all(self.app().join(".git")).unwrap();
        origin(&self.app(), url);
    }

    /// The global config file's text (none when never called).
    fn global(&self, text: &str) {
        write(&self.dir, "xdg/pin-toolkit/config.toml", text);
    }

    fn global_path(&self) -> String {
        self.dir
            .join("xdg/pin-toolkit/config.toml")
            .display()
            .to_string()
    }

    fn state_path(&self) -> std::path::PathBuf {
        self.dir.join("state/pin-toolkit/remote-reads.toml")
    }
}

/// Extra env pairs of a run.
type Vars<'a> = &'a [(&'a str, &'a str)];

/// A run's inputs beyond the scene.
#[derive(Default)]
struct Opts<'a> {
    argv: &'a [&'a str],
    vars: Vars<'a>,
    served: &'a [Served],
    moved_tags: &'a [&'static str],
    term: Option<&'a Arc<ScriptedTerminal>>,
}

/// A run and every request the stub saw.
struct Ran {
    run: Run,
}

impl Ran {
    fn stdout(&self) -> &str {
        &self.run.out.stdout
    }

    fn stderr(&self) -> &str {
        &self.run.out.stderr
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_str(self.stdout()).unwrap_or_else(|e| panic!("{e}: {}", self.stderr()))
    }
}

/// Runs `pin-toolkit {argv}` in the scene's `app` against the stub, with
/// HOME and the XDG dirs in the scene and `vars`; asserts no marker.
async fn run(s: &Scene, o: Opts<'_>) -> Ran {
    let server = MockServer::start().await;
    let stub = Stub {
        served: o.served.to_vec(),
        moved_tags: o.moved_tags.to_vec(),
    };
    Mock::given(wiremock::matchers::any())
        .respond_with(stub)
        .mount(&server)
        .await;
    let uri = server.uri();
    let tune = {
        let uri = uri.clone();
        move |env: &mut ResolverEnv| {
            for host in REGISTRY_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
            env.base_urls.hub = Some(format!("{uri}/hub"));
            for host in GITLAB_HOSTS {
                let base = format!("{uri}/gl/{host}");
                env.base_urls.gitlab.insert(host.to_string(), base);
            }
        }
    };
    let at = |rel: &str| s.dir.join(rel).display().to_string();
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    env.insert("HOME".into(), at("home"));
    env.insert("XDG_CONFIG_HOME".into(), at("xdg"));
    env.insert("XDG_STATE_HOME".into(), at("state"));
    for (k, v) in o.vars {
        env.insert(k.to_string(), v.to_string());
    }
    let mut args = vec!["pin-toolkit".into()];
    args.extend(o.argv.iter().map(std::ffi::OsString::from));
    let p = Process {
        args,
        env,
        cwd: s.app(),
        git_ceiling: Some(ceiling()),
        owner_check: None,
        terminal: o
            .term
            .map(|t| t.clone() as Arc<dyn pin_toolkit::terminal::Terminal>),
        store_dir: None,
    };
    let out = execute(p, tune).await;
    let received = server.received_requests().await.unwrap();
    let mut requests: Vec<String> = (received.iter())
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect();
    requests.sort();
    let mut files = BTreeMap::new();
    collect(&s.dir, &s.dir, &mut files);
    let run = Run {
        out,
        requests,
        files_api: Vec::new(),
        files,
    };
    assert_no_marker(&run);
    Ran { run }
}

/// Every file below `dir` (`.git` left out): relative path → text.
fn collect(base: &Path, dir: &Path, into: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries {
        let p = e.unwrap().path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != ".git") {
                collect(base, &p, into);
            }
        } else {
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into();
            into.insert(rel, text);
        }
    }
}

/// The lines of `stderr` holding `needle`.
fn lines_with(stderr: &str, needle: &str) -> Vec<String> {
    (stderr.lines())
        .filter(|l| l.contains(needle))
        .map(str::to_string)
        .collect()
}

/// The JSON `warnings[]` messages of class `class`.
fn warnings_of(v: &serde_json::Value, class: &str) -> Vec<String> {
    (v["warnings"].as_array().unwrap().iter())
        .filter(|w| w["class"] == class)
        .map(|w| w["message"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// T37: S68 (row 92): a switch only the repository file turns on passes the
// gate (VD71, P §9.10); the pass sees it after the gate
// ---------------------------------------------------------------------------

const S22_APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const S22_BUILD: &str = include_str!("fixtures/follow-api/gitlab/teama/ci-lib/build.yml");
static S22_LIB: [Served; 1] = [(
    "gitlab.example.com",
    "teama/ci-lib",
    "build.yml",
    Body::Text(S22_BUILD),
)];
const S22_READ: &str =
    "GET /gl/gitlab.example.com/projects/teama%2Fci-lib/repository/files/build.yml/raw";
/// S21's row (the file read).
const S21_ROW: &str = ".gitlab-ci.yml:5  gitlab-ci:image  skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))  1.0 -> -  # registry.example.com/teama/app:1.0  ($TAG used at .gitlab-ci.yml:7)\n";
/// S22's default row (the switch off).
const S22_OFF_ROW: &str = ".gitlab-ci.yml:7  gitlab-ci:image  skipped (include teama/ci-lib:build.yml is not read (no local copy; api-includes = false))  registry.example.com/teama/app:$TAG -> -  # registry.example.com/teama/app:$TAG\n";
const REPO_ON: &str = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n";
const REPO_OFF: &str = "version = 1\n";
const PRIMARY: &str = "version = 1\ngitlab-host = \"gitlab.example.com\"\n";
const ORIGIN: &str = "https://gitlab.example.com/group/app.git";

/// The gate's line for the scene's project, with the outcome `rest`.
fn gate_line(rest: &str) -> String {
    format!("project .: .pin-toolkit.toml turns on api-includes for gitlab.example.com; {rest}")
}

/// S68's scene: S22's files, repository file `repo`, origin [`ORIGIN`],
/// global file [`PRIMARY`] + `global`.
fn s68_scene(name: &str, repo: &str, global: &str) -> Scene {
    let s = Scene::new(name);
    s.files(&[(".gitlab-ci.yml", S22_APP), (".pin-toolkit.toml", repo)]);
    s.git(ORIGIN);
    s.global(&format!("{PRIMARY}{global}"));
    s
}

/// The JSON of a run without `warnings[]`.
fn rows_json(r: &Ran) -> serde_json::Value {
    let mut v = r.json();
    v.as_object_mut().unwrap().remove("warnings");
    v
}

/// S68: `api-includes = true` only in the repository file. `allow` (the
/// default) applies it: S22's request and row, one `-v` note. `deny`
/// (flag) and `ask` (env, no terminal) do not: no request, one `trust`
/// warning, and human stdout and JSON (warnings aside) equal the run
/// without the repository key.
#[tokio::test]
async fn s68_repo_only_switch_gated() {
    let s = s68_scene("s68", REPO_ON, "");
    let off = s68_scene("s68-off", REPO_OFF, "");
    fn o<'a>(argv: &'a [&'a str]) -> Opts<'a> {
        Opts {
            argv,
            served: &S22_LIB,
            ..Opts::default()
        }
    }
    // allow (default)
    let r = run(&s, o(&["-v"])).await;
    let applied = format!(
        "pin-toolkit: note: {}",
        gate_line("applied (repo-remote-reads = allow)")
    );
    assert_eq!(
        lines_with(r.stderr(), " turns on "),
        [applied],
        "{}",
        r.stderr()
    );
    assert_eq!(r.run.requests, [S22_READ]);
    assert!(r.stdout().contains(S21_ROW), "{}", r.stdout());
    assert!(!r.stderr().contains("warning: "), "{}", r.stderr());
    let r = run(&s, o(&["--json"])).await;
    assert_eq!(r.run.requests, [S22_READ]);
    assert_eq!(r.json()["warnings"], serde_json::json!([]));
    // the run without the repository key
    let base_human = run(&off, o(&["-v"])).await;
    let base_json = run(&off, o(&["--json"])).await;
    assert!(
        base_human.run.requests.is_empty(),
        "{:?}",
        base_human.run.requests
    );
    assert!(
        base_human.stdout().contains(S22_OFF_ROW),
        "{}",
        base_human.stdout()
    );
    let ask_text = gate_line(&format!(
        "not applied: no terminal to ask (repo-remote-reads = ask); to allow this repository, \
         add a [[repo-remote-reads.allow]] entry for it to {}; to allow every project for this \
         run, set PIN_TOOLKIT_REPO_REMOTE_READS=allow or pass --repo-remote-reads allow",
        s.global_path()
    ));
    let deny_text = gate_line("not applied (repo-remote-reads = deny from --repo-remote-reads)");
    let variants: [(&str, &[&str], Vars, &str); 2] = [
        ("deny", &["--repo-remote-reads", "deny"], &[], &deny_text),
        (
            "ask",
            &[],
            &[("PIN_TOOLKIT_REPO_REMOTE_READS", "ask")],
            &ask_text,
        ),
    ];
    for (what, flags, vars, text) in variants {
        let argv = [&["-v"][..], flags].concat();
        let r = run(&s, Opts { vars, ..o(&argv) }).await;
        assert!(r.run.requests.is_empty(), "{what}: {:?}", r.run.requests);
        let warned = format!("pin-toolkit: warning: {text}");
        assert_eq!(
            lines_with(r.stderr(), "warning: "),
            [warned],
            "{what}: {}",
            r.stderr()
        );
        assert_eq!(r.stdout(), base_human.stdout(), "{what}");
        let argv = [&["--json"][..], flags].concat();
        let r = run(&s, Opts { vars, ..o(&argv) }).await;
        assert!(
            r.run.requests.is_empty(),
            "{what} json: {:?}",
            r.run.requests
        );
        assert_eq!(warnings_of(&r.json(), "trust"), [text], "{what}");
        assert_eq!(r.json()["warnings"].as_array().unwrap().len(), 1, "{what}");
        assert_eq!(rows_json(&r), rows_json(&base_json), "{what}");
    }
}

/// D268 end to end: a loose project (no `.git`, no origin) whose own
/// `.pin-toolkit.toml` turns `api-includes` on is asked about as
/// `(root, no origin)`; `a` applies it (one Files API read) and remembers
/// it with `origin = ""`, so the next run applies it without asking.
#[tokio::test]
async fn s68_loose_project_prompt() {
    let s = Scene::new("s68-loose");
    s.files(&[(".gitlab-ci.yml", S22_APP), (".pin-toolkit.toml", REPO_ON)]);
    s.global(&format!(
        "{PRIMARY}[repo-remote-reads]\nmode = \"ask-once\"\n"
    ));
    let term = ScriptedTerminal::tty(&["a"]);
    let o = |term| Opts {
        argv: &["-v"],
        served: &S22_LIB,
        term,
        ..Opts::default()
    };
    let r = run(&s, o(Some(&term))).await;
    let root = std::fs::canonicalize(s.app()).unwrap();
    let shown = format!("({}, no origin)", root.display());
    assert!(term.transcript().contains(&shown), "{}", term.transcript());
    assert!(
        term.transcript().contains("api-includes"),
        "{}",
        term.transcript()
    );
    let yes = format!("pin-toolkit: note: {}", gate_line("applied (answered yes)"));
    assert_eq!(
        lines_with(r.stderr(), " turns on "),
        [yes],
        "{}",
        r.stderr()
    );
    assert_eq!(r.run.requests, [S22_READ]);
    assert!(r.stdout().contains(S21_ROW), "{}", r.stdout());
    let state = std::fs::read_to_string(s.state_path()).unwrap();
    assert!(state.contains("origin = \"\""), "{state}");
    assert!(state.contains(&format!("{}", root.display())), "{state}");
    assert!(state.contains("api-includes"), "{state}");
    // remembered: no terminal, still applied
    let r = run(&s, o(None)).await;
    assert_eq!(r.run.requests, [S22_READ], "{}", r.stderr());
    assert!(!r.stderr().contains("warning: "), "{}", r.stderr());
}

/// D274 (V1e-1 revisits the origin case): an origin outside the identity
/// form (`group/a b`) leaves the project without identity: the prompt is
/// shown, `a` applies this run only with the `could not remember`
/// warning, and nothing is written.
#[tokio::test]
async fn s68_origin_outside_identity() {
    let s = Scene::new("s68-odd-origin");
    s.files(&[(".gitlab-ci.yml", S22_APP), (".pin-toolkit.toml", REPO_ON)]);
    s.git("https://gitlab.example.com/group/a b.git");
    s.global(&format!(
        "{PRIMARY}[repo-remote-reads]\nmode = \"ask-once\"\n"
    ));
    let term = ScriptedTerminal::tty(&["a"]);
    let r = run(
        &s,
        Opts {
            argv: &["-v"],
            served: &S22_LIB,
            term: Some(&term),
            ..Opts::default()
        },
    )
    .await;
    assert!(
        term.transcript().contains("turns on remote reads"),
        "{}",
        term.transcript()
    );
    let yes = format!("pin-toolkit: note: {}", gate_line("applied (answered yes)"));
    assert_eq!(
        lines_with(r.stderr(), " turns on "),
        [yes],
        "{}",
        r.stderr()
    );
    assert_eq!(r.run.requests, [S22_READ]);
    let not_remembered = format!(
        "pin-toolkit: warning: could not remember the answer in {} (the root or origin cannot \
         be stored); it holds for this run only",
        s.state_path().display()
    );
    let got = lines_with(r.stderr(), "could not remember");
    assert_eq!(got, [not_remembered], "{}", r.stderr());
    assert!(!s.state_path().exists());
}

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
    /// 301 to `Location` (same origin, as GitLab answers a moved project).
    Moved(&'static str),
}

/// A followed file the stub serves: (host, project, file, answer).
type Served = (&'static str, &'static str, &'static str, Body);

/// The stub: registries answer a digest per manifest; GitLab answers a
/// served file, a tag's commit for every `/repository/tags/{t}` (a 301
/// for projects in `moved_tags`), and 404 for everything else.
struct Stub {
    served: Vec<Served>,
    moved_tags: Vec<&'static str>,
    /// Tag lists for `--update`: every GitLab project lists v1.1 and
    /// v1.0, every repository lists `1`.
    tag_lists: bool,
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
            if self.tag_lists && rest.ends_with("/tags/list") {
                let list = serde_json::json!({ "name": "library/golang", "tags": ["1"] });
                return ResponseTemplate::new(200).set_body_json(list);
            }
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
        if let Some(project) = rest
            .strip_suffix("/repository/tags")
            .filter(|_| self.tag_lists)
        {
            let project = project.replace("%2F", "/");
            let tag = |t: &str| serde_json::json!({ "name": t, "commit": { "id": hex40(&format!("{project}@{t}")) } });
            return ResponseTemplate::new(200).set_body_json(vec![tag("v1.1"), tag("v1.0")]);
        }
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
            Some(Body::Moved(to)) => ResponseTemplate::new(301).insert_header("Location", to),
            None => ResponseTemplate::new(404),
        }
    }
}

/// One request the stub saw.
#[derive(Clone, Debug)]
struct Seen {
    /// `METHOD path` (query left out).
    line: String,
    /// The `PRIVATE-TOKEN` header, if any.
    token: Option<String>,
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
    tag_lists: bool,
    term: Option<&'a Arc<ScriptedTerminal>>,
}

/// A run and every request the stub saw.
struct Ran {
    run: Run,
    seen: Vec<Seen>,
}

impl Ran {
    /// The sorted `METHOD path` lines of `host`'s requests (GitLab or
    /// registry).
    fn at(&self, host: &str) -> Vec<String> {
        let (gl, reg) = (format!(" /gl/{host}/"), format!(" /h/{host}/"));
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| s.line.contains(&gl) || s.line.contains(&reg))
            .map(|s| s.line.clone())
            .collect();
        v.sort();
        v
    }

    /// The Files API reads sent to GitLab host `host`.
    fn files_api(&self, host: &str) -> Vec<String> {
        let at = format!(" /gl/{host}/");
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| s.line.contains(&at) && s.line.contains("/repository/files/"))
            .map(|s| s.line.clone())
            .collect();
        v.sort();
        v
    }

    /// The `PRIVATE-TOKEN` of every Files API read to `host`.
    fn tokens(&self, host: &str) -> Vec<Option<String>> {
        let at = format!(" /gl/{host}/");
        (self.seen.iter())
            .filter(|s| s.line.contains(&at) && s.line.contains("/repository/files/"))
            .map(|s| s.token.clone())
            .collect()
    }

    /// Every request that is not a Files API read (the core lookups).
    fn core(&self) -> Vec<String> {
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| !s.line.contains("/repository/files/"))
            .map(|s| s.line.clone())
            .collect();
        v.sort();
        v
    }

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
        tag_lists: o.tag_lists,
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
    let seen = (received.iter())
        .map(|r| Seen {
            line: format!("{} {}", r.method, r.url.path()),
            token: (r.headers.get("PRIVATE-TOKEN")).map(|v| v.to_str().unwrap().to_string()),
        })
        .collect();
    Ran { run, seen }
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
    assert_no_marker(&r.run);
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
    assert_no_marker(&r.run);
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
    assert_no_marker(&r.run);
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

// ---------------------------------------------------------------------------
// T38: S69 (a)–(c) (VD71, P §9.11): a remote read goes only to a host
// allowed for remote reads; the core lookups are unchanged
// ---------------------------------------------------------------------------

const RRH_APP: &str = include_str!("fixtures/remote-read-hosts/.gitlab-ci.yml");
const RRH_REPO: &str = include_str!("fixtures/remote-read-hosts/.pin-toolkit.toml");
const RRH_GO: &str = include_str!("fixtures/remote-read-hosts/gitlab/acme/go/templates/build.yml");
static RRH_SERVED: [Served; 2] = [
    (
        "gitlab.example.com",
        "teama/ci-lib",
        "build.yml",
        Body::Text(S22_BUILD),
    ),
    (
        "gitlab.com",
        "acme/go",
        "templates/build.yml",
        Body::Text(RRH_GO),
    ),
];
/// S69's global file: primary `gitlab.example.com`, `api-includes` on.
const S69_GLOBAL: &str =
    "version = 1\ngitlab-host = \"gitlab.example.com\"\n[plugins.gitlab-ci]\napi-includes = true\n";
const COM_ON: &str = "[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
const COM_OFF: &str = "[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\nremote-reads = false\n";
const PRIMARY_OFF: &str =
    "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = false\n";
const PRIMARY_ON: &str = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
const COMPONENT: &str = "gitlab.com/acme/go/build@v1.0";
const LIB_READ: &str =
    "GET /gl/gitlab.example.com/projects/teama%2Fci-lib/repository/files/build.yml/raw";
const GO_READ: &str =
    "GET /gl/gitlab.com/projects/acme%2Fgo/repository/files/templates%2Fbuild.yml/raw";
/// The component's ref resolution (a core lookup).
const GO_TAG: &str = "GET /gl/gitlab.com/projects/acme%2Fgo/repository/tags/v1.0";

/// S69's scene with the global extra `extra`.
fn s69_scene(name: &str, extra: &str) -> Scene {
    let s = Scene::new(name);
    s.files(&[(".gitlab-ci.yml", RRH_APP), (".pin-toolkit.toml", RRH_REPO)]);
    s.git(ORIGIN);
    s.global(&format!("{S69_GLOBAL}{extra}"));
    s
}

/// A run of S69's scene; `GITLAB_TOKEN` is set, so a request that may
/// carry the primary's token shows it.
async fn s69(s: &Scene, argv: &[&str]) -> Ran {
    let o = Opts {
        argv,
        served: &RRH_SERVED,
        vars: &[("GITLAB_TOKEN", "tok")],
        ..Opts::default()
    };
    run(s, o).await
}

/// The component row pinned by its ref resolution.
fn component_pinned(line: u32) -> String {
    let sha = hex40("acme/go@v1.0");
    format!(
        ".gitlab-ci.yml:{line}  gitlab-ci:component  pinned  {COMPONENT} -> \
         gitlab.com/acme/go/build@{sha}  # {COMPONENT}\n"
    )
}

/// A variable row of the fixture skipped because `label` is not read
/// for `why`.
fn not_read_row(line: u32, written: &str, label: &str, why: &str) -> String {
    format!(
        ".gitlab-ci.yml:{line}  gitlab-ci:image  skipped (include {label} is not read (no local \
         copy; {why}))  {written} -> -  # {written}\n"
    )
}

const APP_IMAGE: &str = "registry.example.com/teama/app:$TAG";
const GO_IMAGE: &str = "golang:$GO_VERSION";

/// Asserts the `follow`-class reason `reason` reaches the user only as
/// `-v` notes: no warning, and in JSON each skipped row has class
/// `follow`.
async fn notes_only_verbose(s: &Scene, reason: &str) {
    let quiet = s69(s, &[]).await;
    assert!(!quiet.stderr().contains(reason), "{}", quiet.stderr());
    let verbose = s69(s, &["-v"]).await;
    let notes = lines_with(verbose.stderr(), reason);
    assert!(!notes.is_empty(), "{}", verbose.stderr());
    assert!(
        notes.iter().all(|l| l.starts_with("pin-toolkit: note: ")),
        "{notes:?}"
    );
    assert!(
        !verbose.stderr().contains("warning: "),
        "{}",
        verbose.stderr()
    );
    let json = s69(s, &["--json"]).await.json();
    assert_eq!(json["warnings"], serde_json::json!([]));
    let skipped: Vec<_> = (json["results"].as_array().unwrap().iter())
        .filter(|r| r["status"] == "skipped")
        .collect();
    assert!(!skipped.is_empty());
    for r in skipped {
        assert_eq!(r["reason_class"], "follow", "{r}");
        assert!(r["reason"].as_str().unwrap().contains(reason), "{r}");
    }
}

/// S69 (a): `gitlab.com` is in the resolve set (`gitlab-hosts`) but has no
/// `[hosts]` entry: one Files API read to the primary, none to
/// `gitlab.com`; every variable use of the pipeline is skipped for the
/// component (`remote reads to gitlab.com are not allowed`), `-v` notes of
/// class `follow`, no warning; the component's ref resolution is made and
/// it is pinned.
#[tokio::test]
async fn s69_a_host_not_allowed() {
    let s = s69_scene("s69a", "");
    let r = s69(&s, &["-v", "--check"]).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.example.com"), [LIB_READ]);
    assert_eq!(r.files_api("gitlab.com"), Vec::<String>::new());
    assert_eq!(r.at("gitlab.com"), [GO_TAG]);
    let why = "remote reads to gitlab.com are not allowed";
    let want = [
        component_pinned(4),
        not_read_row(8, APP_IMAGE, COMPONENT, why),
        not_read_row(10, GO_IMAGE, COMPONENT, why),
    ]
    .concat();
    assert!(r.stdout().starts_with(&want), "{}", r.stdout());
    notes_only_verbose(&s, why).await;
}

/// S69 (b): `[hosts."gitlab.com"] remote-reads = true` (no `token-env`):
/// the component's file is read from `gitlab.com` without `PRIVATE-TOKEN`
/// (the primary's read carries it); both files read, so `$TAG` is S21's
/// row and `$GO_VERSION` is defined in the read-only component. The
/// component's own row: `s69b_component_pin_with_read` (gap G4).
#[tokio::test]
async fn s69_b_hosts_entry_allows() {
    let s = s69_scene("s69b", COM_ON);
    let r = s69(&s, &["-v", "--check"]).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.example.com"), [LIB_READ]);
    assert_eq!(r.files_api("gitlab.com"), [GO_READ]);
    assert_eq!(r.tokens("gitlab.com"), [None]);
    assert_eq!(r.tokens("gitlab.example.com"), [Some("tok".to_string())]);
    assert_eq!(r.at("gitlab.com"), [GO_READ, GO_TAG]);
    let tag = ".gitlab-ci.yml:6  gitlab-ci:image  skipped ($TAG is also used at \
               teama/ci-lib:build.yml:7 (script))  1.0 -> -  # registry.example.com/teama/app:1.0  \
               ($TAG used at .gitlab-ci.yml:8)\n";
    let go = format!(
        ".gitlab-ci.yml:10  gitlab-ci:image  skipped ($GO_VERSION is defined in {COMPONENT}, an \
         external include (read only))  {GO_IMAGE} -> -  # {GO_IMAGE}\n"
    );
    assert!(r.stdout().contains(tag), "{}", r.stdout());
    assert!(r.stdout().contains(&go), "{}", r.stdout());
    assert!(!r.stderr().contains("warning: "), "{}", r.stderr());
}

/// Gap G4 (found in T38): with the component's file read, its own row must
/// stay pinned, as in S69 (a) ("rows as with both files read"). Red at
/// the time of writing: `unresolved (internal: edit changes another
/// reference)` (step 7's second model sees `@<sha>`, whose file was never
/// read). Fixed by D560 (T29q).
#[tokio::test]
async fn s69b_component_pin_with_read() {
    let s = s69_scene("s69b-pin", COM_ON);
    let r = s69(&s, &["-v", "--check"]).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.com"), [GO_READ]);
    assert!(
        r.stdout().starts_with(&component_pinned(4)),
        "{}",
        r.stdout()
    );
}

/// Gap G4, minimal: one followed component on the primary, and a run-file
/// definition read by an image. Both the component and the run-file
/// image row must be pinned (red: both `unresolved (internal: edit
/// changes another reference)`).
#[tokio::test]
async fn s69b_component_pin_minimal() {
    static GO: [Served; 1] = [(
        "gitlab.example.com",
        "acme/go",
        "templates/build.yml",
        Body::Text("variables:\n  GO_VERSION: \"1.26\"\n  UNUSED: \"glpat-secret::never-sent\"\n"),
    )];
    let s = Scene::new("g4-minimal");
    let ci = "include:\n  - component: gitlab.example.com/acme/go/build@v1.0\nvariables:\n  \
              GO_VERSION: \"1\"\ngo:\n  image: golang:$GO_VERSION\n";
    s.files(&[(".gitlab-ci.yml", ci)]);
    let argv = [
        "-v",
        "--check",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let o = Opts {
        argv: &argv,
        served: &GO,
        ..Opts::default()
    };
    let r = run(&s, o).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.example.com").len(), 1, "{:?}", r.seen);
    let sha = hex40("acme/go@v1.0");
    let digest = manifest_digest(b"docker.io/v2/library/golang/manifests/1");
    let want = format!(
        ".gitlab-ci.yml:2  gitlab-ci:component  pinned  gitlab.example.com/acme/go/build@v1.0 -> \
         gitlab.example.com/acme/go/build@{sha}  # gitlab.example.com/acme/go/build@v1.0\n\
         .gitlab-ci.yml:4  gitlab-ci:image  pinned  1 -> 1@{digest}  # golang:1  ($GO_VERSION \
         used at .gitlab-ci.yml:6)\n"
    );
    assert!(r.stdout().starts_with(&want), "{}", r.stdout());
}

/// Gap G4 (D560), `project:` + `ref:`: the followed include's ref pin and
/// the run-file image row are both pinned (red: both `unresolved
/// (internal: edit changes another reference)`).
#[tokio::test]
async fn s69b_project_ref_pin_minimal() {
    static GO: [Served; 1] = [(
        "gitlab.example.com",
        "acme/go",
        "templates/build.yml",
        Body::Text("variables:\n  GO_VERSION: \"1.26\"\n  UNUSED: \"glpat-secret::never-sent\"\n"),
    )];
    let s = Scene::new("g4-project-ref");
    let ci = "include:\n  - project: acme/go\n    ref: v1.0\n    file: templates/build.yml\n\
              variables:\n  GO_VERSION: \"1\"\ngo:\n  image: golang:$GO_VERSION\n";
    s.files(&[(".gitlab-ci.yml", ci)]);
    let argv = [
        "-v",
        "--check",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let o = Opts {
        argv: &argv,
        served: &GO,
        ..Opts::default()
    };
    let r = run(&s, o).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.example.com").len(), 1, "{:?}", r.seen);
    let sha = hex40("acme/go@v1.0");
    let digest = manifest_digest(b"docker.io/v2/library/golang/manifests/1");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  pinned  v1.0 -> {sha}");
    let image = format!(
        ".gitlab-ci.yml:6  gitlab-ci:image  pinned  1 -> 1@{digest}  # golang:1  ($GO_VERSION \
         used at .gitlab-ci.yml:8)\n"
    );
    assert!(r.stdout().contains(&include), "{}", r.stdout());
    assert!(r.stdout().contains(&image), "{}", r.stdout());
}

/// T46c (D568, final M1): `--update` bumps the read include v1.0 to
/// v1.1, which this run never read. The include's update is written; the
/// image use that read v1.0's file is skipped and names the update,
/// never pinned from v1.0's text and never `internal: edit changes
/// another reference` (red: the image `pinned`, checked against v1.0).
#[tokio::test]
async fn include_update_skips_uses_of_the_old_read() {
    static GO: [Served; 1] = [(
        "gitlab.example.com",
        "acme/go",
        "templates/build.yml",
        Body::Text(".go:\n  script: [go build]\n"),
    )];
    let s = Scene::new("t46c-update");
    let ci = "include:\n  - project: acme/go\n    ref: v1.0\n    file: templates/build.yml\n\
              variables:\n  GO_VERSION: \"1\"\ngo:\n  extends: .go\n  image: golang:$GO_VERSION\n";
    s.files(&[(".gitlab-ci.yml", ci)]);
    let argv = [
        "-v",
        "--update",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let o = Opts {
        argv: &argv,
        served: &GO,
        tag_lists: true,
        ..Opts::default()
    };
    let r = run(&s, o).await;
    assert_eq!(r.files_api("gitlab.example.com").len(), 1, "{:?}", r.seen);
    let sha = hex40("acme/go@v1.1");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  updated  v1.0 -> {sha}");
    let why = "skipped (include acme/go@v1.0:templates/build.yml is updated to v1.1, which was \
               not read in this run; run again)";
    let out = r.stdout();
    assert!(out.contains(&include), "{out}");
    let image: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("gitlab-ci:image"))
        .collect();
    assert_eq!(image.len(), 1, "{out}");
    assert!(image[0].contains(why), "{out}");
    assert!(!out.contains("internal:"), "{out}");
    let written = &r.run.files["app/.gitlab-ci.yml"];
    assert!(
        written.contains(&format!("ref: {sha}  # v1.1")),
        "{written}"
    );
    assert!(written.contains("GO_VERSION: \"1\"\n"), "{written}");
}

/// T46e (D570, spot check F1): a read include already pinned to a commit
/// whose tag moved (`ref: <old>  # v1.0`, `moved-tags.floating = quiet`)
/// is re-pinned to the tag's new commit without `--update`. That commit
/// was not read in this run: the re-pin is written, the image use that
/// read the old commit's file is skipped and names the re-pin, never
/// pinned from the old text (red: the image `pinned`, step 7 aliased the
/// new commit to the old read).
#[tokio::test]
async fn include_repin_skips_uses_of_the_old_read() {
    static GO: [Served; 1] = [(
        "gitlab.example.com",
        "acme/go",
        "templates/build.yml",
        Body::Text(".go:\n  script: [go build]\n"),
    )];
    let s = Scene::new("t46e-repin");
    let old = hex40("acme/go@old");
    let ci = format!(
        "include:\n  - project: acme/go\n    ref: {old}  # v1.0\n    file: templates/build.yml\n\
         variables:\n  GO_VERSION: \"1\"\ngo:\n  extends: .go\n  image: golang:$GO_VERSION\n"
    );
    s.files(&[(".gitlab-ci.yml", &ci)]);
    let argv = [
        "-v",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let o = Opts {
        argv: &argv,
        served: &GO,
        ..Opts::default()
    };
    let r = run(&s, o).await;
    assert_eq!(r.files_api("gitlab.example.com").len(), 1, "{:?}", r.seen);
    let new = hex40("acme/go@v1.0");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  pinned  {old} -> {new}");
    let why = format!(
        "skipped (include acme/go@{old}:templates/build.yml is re-pinned to {}, which was not \
         read in this run; run again)",
        &new[..12]
    );
    let out = r.stdout();
    assert!(out.contains(&include), "{out}");
    let image: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("gitlab-ci:image"))
        .collect();
    assert_eq!(image.len(), 1, "{out}");
    assert!(image[0].contains(&why), "{out}");
    assert!(!out.contains("internal:"), "{out}");
    let written = &r.run.files["app/.gitlab-ci.yml"];
    assert!(
        written.contains(&format!("ref: {new}  # v1.0")),
        "{written}"
    );
    assert!(written.contains("GO_VERSION: \"1\"\n"), "{written}");
}

/// S69 (c): (a) plus `[hosts."gitlab.example.com"] remote-reads = false`:
/// no Files API request at all; the project include is not read for its
/// host either (the first unread include names the skip).
#[tokio::test]
async fn s69_c_primary_refused() {
    let s = s69_scene("s69c", PRIMARY_OFF);
    let r = s69(&s, &["-v", "--check"]).await;
    assert_no_marker(&r.run);
    let all_reads: Vec<_> = r
        .seen
        .iter()
        .filter(|x| x.line.contains("/repository/files/"))
        .collect();
    assert!(all_reads.is_empty(), "{all_reads:?}");
    let why = "remote reads to gitlab.example.com are not allowed";
    let lib = "teama/ci-lib:build.yml";
    let want = [
        component_pinned(4),
        not_read_row(8, APP_IMAGE, lib, why),
        not_read_row(10, GO_IMAGE, lib, why),
    ]
    .concat();
    assert!(r.stdout().starts_with(&want), "{}", r.stdout());
    notes_only_verbose(&s, why).await;
}

/// Property (VD71, P §9.11): over every combination of `[hosts]` entries
/// for the primary and for `gitlab.com` (in the resolve set throughout),
/// the hosts that get a Files API read are exactly the allowed ones (the
/// primary unless its entry says `remote-reads = false`, plus every host
/// with `remote-reads = true`); being in `gitlab-hosts` allows nothing; and
/// the core lookups are the same in every combination.
#[tokio::test]
async fn resolution_hosts_allowed() {
    let mut core: Option<Vec<String>> = None;
    for (com, com_allowed) in [("", false), (COM_ON, true), (COM_OFF, false)] {
        for (primary, primary_allowed) in [("", true), (PRIMARY_ON, true), (PRIMARY_OFF, false)] {
            let case = format!("{com:?} {primary:?}");
            let name = format!("rha-{}-{}", com.len(), primary.len());
            let s = s69_scene(&name, &format!("{com}{primary}"));
            let r = s69(&s, &["--check"]).await;
            assert_no_marker(&r.run);
            assert!(r.run.out.code <= 1, "{case}: {}", r.stderr());
            let mut read: Vec<&str> = Vec::new();
            for host in GITLAB_HOSTS {
                if !r.files_api(host).is_empty() {
                    read.push(host);
                }
            }
            let mut allowed = Vec::new();
            if com_allowed {
                allowed.push("gitlab.com");
            }
            if primary_allowed {
                allowed.push("gitlab.example.com");
            }
            assert_eq!(read, allowed, "{case}");
            match &core {
                None => core = Some(r.core()),
                Some(c) => assert_eq!(&r.core(), c, "{case}"),
            }
        }
    }
    assert_eq!(core.unwrap(), [GO_TAG]);
}

// ---------------------------------------------------------------------------
// T39: S70 (a)–(f) (row 91; PD69, PD70) and PT-C34 (k), (l) (PD71, VD75,
// VD76): the shared SaaS primary, `remote-read-paths`, redirects and
// project paths
// ---------------------------------------------------------------------------

const SP_APP: &str = include_str!("fixtures/shared-primary/.gitlab-ci.yml");
const SP_TOOLS: &str = include_str!("fixtures/shared-primary/tools.gitlab-ci.yml");
const SP_REPO: &str = include_str!("fixtures/shared-primary/.pin-toolkit.toml");
const SP_X: &str = include_str!("fixtures/shared-primary/gitlab/acme/ci-lib/x.yml");
const SP_Y: &str = include_str!("fixtures/shared-primary/gitlab/other/tools/y.yml");
const SP_EVIL: &str = "include:\n  - project: acme-evil/x\n    file: z.yml\ne:\n  image: registry.example.com/acme/e:$E_TAG\n";
const A_IMAGE: &str = "registry.example.com/acme/a:$A_TAG";
const B_IMAGE: &str = "registry.example.com/other/b:$B_TAG";
const ALLOW: &str = "version = 1\n[repo-remote-reads]\nmode = \"allow\"\n";
const PATHS: &str = "remote-read-paths = [\"acme/\"]\n";
const TENANT: &str = "tenant.gitlab-dedicated.com";

/// The files `served` on every GitLab host.
fn sp_served() -> Vec<Served> {
    let mut v = Vec::new();
    for host in GITLAB_HOSTS {
        v.push((host, "acme/ci-lib", "x.yml", Body::Text(SP_X)));
        v.push((host, "other/tools", "y.yml", Body::Text(SP_Y)));
        let evil = "variables:\n  E_TAG: \"glpat-secret::evil\"\n";
        v.push((host, "acme-evil/x", "z.yml", Body::Text(evil)));
    }
    v
}

/// S70's scene: origin on `host`, the repository file turning
/// `api-includes` on, `files` beside the fixture's two pipelines, and the
/// global file `global` (none when `None`).
fn s70_scene(name: &str, host: &str, files: &[(&str, &str)], global: Option<&str>) -> Scene {
    let s = Scene::new(name);
    s.files(&[
        (".gitlab-ci.yml", SP_APP),
        ("tools.gitlab-ci.yml", SP_TOOLS),
        (".pin-toolkit.toml", SP_REPO),
    ]);
    s.files(files);
    s.git(&format!("https://{host}/acme/app.git"));
    if let Some(g) = global {
        s.global(g);
    }
    s
}

async fn s70(s: &Scene, argv: &[&str], vars: Vars<'_>) -> Ran {
    let served = sp_served();
    run(
        s,
        Opts {
            argv,
            vars,
            served: &served,
            ..Opts::default()
        },
    )
    .await
}

/// A row of image `written` at line 5 of `file`, skipped for `reason`.
fn row5(file: &str, written: &str, reason: &str) -> String {
    format!("{file}:5  gitlab-ci:image  skipped ({reason})  {written} -> -  # {written}\n")
}

fn not_read(label: &str, why: &str) -> String {
    format!("include {label} is not read (no local copy; {why})")
}

fn read_only(var: &str, label: &str) -> String {
    format!("${var} is defined in {label}, an external include (read only)")
}

const ACME: &str = "acme/ci-lib:x.yml";
const OTHER: &str = "other/tools:y.yml";
const NOT_ALLOWED: &str = "remote reads to gitlab.com are not allowed";

/// The Files API reads of `host` for (acme/ci-lib, other/tools).
fn sp_reads(host: &str) -> [String; 2] {
    [
        format!("GET /gl/{host}/projects/acme%2Fci-lib/repository/files/x.yml/raw"),
        format!("GET /gl/{host}/projects/other%2Ftools/repository/files/y.yml/raw"),
    ]
}

/// No Files API read anywhere, the two pipelines skipped as not allowed,
/// `-v` notes only and no warning (S70 (a), (e)).
fn assert_shared_refused(r: &Ran, what: &str) {
    let reads: Vec<_> = (r.seen.iter())
        .filter(|x| x.line.contains("/repository/files/"))
        .collect();
    assert!(reads.is_empty(), "{what}: {reads:?}");
    let a = row5(".gitlab-ci.yml", A_IMAGE, &not_read(ACME, NOT_ALLOWED));
    let b = row5(
        "tools.gitlab-ci.yml",
        B_IMAGE,
        &not_read(OTHER, NOT_ALLOWED),
    );
    assert!(r.stdout().contains(&a), "{what}: {}", r.stdout());
    assert!(r.stdout().contains(&b), "{what}: {}", r.stdout());
    assert!(!r.stderr().contains("warning: "), "{what}: {}", r.stderr());
    let notes = lines_with(r.stderr(), NOT_ALLOWED);
    assert_eq!(notes.len(), 2, "{what}: {}", r.stderr());
    assert!(notes.iter().all(|l| l.starts_with("pin-toolkit: note: ")));
}

/// S70 (a), (e): the primary is `gitlab.com` (no `CI_SERVER_HOST`, no
/// `GITLAB_URI`; then a CI job on `gitlab.com` with no named global
/// config): no request; each use skipped `… remote reads to gitlab.com
/// are not allowed`, `-v` notes of class `follow`, no warning.
#[tokio::test]
async fn s70_a_e_shared_primary_refused() {
    let s = s70_scene("s70a", "gitlab.com", &[], Some(ALLOW));
    let r = s70(&s, &["-v", "--check"], &[]).await;
    assert_no_marker(&r.run);
    assert_shared_refused(&r, "(a)");
    let quiet = s70(&s, &["--check"], &[]).await;
    assert!(!quiet.stderr().contains(NOT_ALLOWED), "{}", quiet.stderr());
    let json = s70(&s, &["--json"], &[]).await.json();
    assert_eq!(json["warnings"], serde_json::json!([]));
    for row in json["results"].as_array().unwrap() {
        assert_eq!(row["reason_class"], "follow", "{row}");
    }
    let s = s70_scene("s70e", "gitlab.com", &[], None);
    let ci = [("CI", "true"), ("CI_SERVER_HOST", "gitlab.com")];
    let r = s70(&s, &["-v", "--check"], &ci).await;
    assert_shared_refused(&r, "(e)");
}

/// S70 (b): `[hosts."gitlab.com"] remote-reads = true`: one anonymous
/// read per include from `gitlab.com` (no token configured: `GITLAB_TOKEN`
/// would be the primary's, D40), both rows as with the files read.
#[tokio::test]
async fn s70_b_entry_allows_shared_primary() {
    let g = format!("{ALLOW}{COM_ON}");
    let s = s70_scene("s70b", "gitlab.com", &[], Some(&g));
    let r = s70(&s, &["-v", "--check"], &[]).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api("gitlab.com"), sp_reads("gitlab.com"));
    assert_eq!(r.tokens("gitlab.com"), [None, None]);
    let a = row5(".gitlab-ci.yml", A_IMAGE, &read_only("A_TAG", ACME));
    let b = row5("tools.gitlab-ci.yml", B_IMAGE, &read_only("B_TAG", OTHER));
    assert!(r.stdout().contains(&a), "{}", r.stdout());
    assert!(r.stdout().contains(&b), "{}", r.stdout());
    assert!(!r.stderr().contains("warning: "), "{}", r.stderr());
}

/// S70 (c), (f): (b) plus `remote-read-paths = ["acme/"]`: `acme/ci-lib`
/// is read; `other/tools` and `acme-evil/x` (whole-segment match, VD75)
/// are not, each `… not allowed for <path>`.
#[tokio::test]
async fn s70_c_f_remote_read_paths() {
    let g = format!("{ALLOW}{COM_ON}{PATHS}");
    let evil = [("evil.gitlab-ci.yml", SP_EVIL)];
    let s = s70_scene("s70c", "gitlab.com", &evil, Some(&g));
    let r = s70(&s, &["-v", "--check"], &[]).await;
    assert_no_marker(&r.run);
    let [acme, _] = sp_reads("gitlab.com");
    assert_eq!(r.files_api("gitlab.com"), [acme]);
    let a = row5(".gitlab-ci.yml", A_IMAGE, &read_only("A_TAG", ACME));
    let for_other = format!("{NOT_ALLOWED} for other/tools");
    let b = row5("tools.gitlab-ci.yml", B_IMAGE, &not_read(OTHER, &for_other));
    let for_evil = format!("{NOT_ALLOWED} for acme-evil/x");
    let e_image = "registry.example.com/acme/e:$E_TAG";
    let e = row5(
        "evil.gitlab-ci.yml",
        e_image,
        &not_read("acme-evil/x:z.yml", &for_evil),
    );
    for want in [a, b, e] {
        assert!(r.stdout().contains(&want), "{want}\n{}", r.stdout());
    }
    assert!(!r.stderr().contains("warning: "), "{}", r.stderr());
    assert!(
        !r.run.requests.iter().any(|l| l.contains("evil")),
        "{:?}",
        r.run.requests
    );
}

/// S70 (d): a GitLab Dedicated primary (`GITLAB_URI`) keeps the default:
/// both includes are read from the tenant host, none from `gitlab.com`.
#[tokio::test]
async fn s70_d_dedicated_primary_allowed() {
    let s = s70_scene("s70d", TENANT, &[], Some(ALLOW));
    let uri = format!("https://{TENANT}");
    let r = s70(&s, &["-v", "--check"], &[("GITLAB_URI", uri.as_str())]).await;
    assert_no_marker(&r.run);
    assert_eq!(r.files_api(TENANT), sp_reads(TENANT), "{}", r.stderr());
    assert_eq!(r.files_api("gitlab.com"), Vec::<String>::new());
    let a = row5(".gitlab-ci.yml", A_IMAGE, &read_only("A_TAG", ACME));
    assert!(r.stdout().contains(&a), "{}", r.stdout());
}

/// PT-C34 (k) (PD71, VD76): the Files API answers `acme/ci-lib` with a
/// same-origin 301 (under (c) and under (b)): exactly one request, the
/// redirect not followed, the include `… (no local copy; project moved)`
/// as a `-v` note of class `follow`, no warning. Control (D71): the ref
/// resolution of a pinned `component:` answered with a same-origin 301 is
/// followed and the component is pinned (a run with `--no-api-includes`
/// in the same scene: with the switch on, the component's own file would
/// be read too (VD55 per project, D552), and its pin would hit gap G4).
#[tokio::test]
async fn ptc34_k_redirect_not_followed() {
    let moved = "/gl/gitlab.com/projects/123/repository/files/x.yml/raw";
    let served: Vec<Served> = (sp_served().into_iter())
        .map(|s| match s {
            ("gitlab.com", "acme/ci-lib", f, _) => {
                ("gitlab.com", "acme/ci-lib", f, Body::Moved(moved))
            }
            s => s,
        })
        .collect();
    let comp = [(
        "comp.gitlab-ci.yml",
        "include:\n  - component: gitlab.com/acme/comp/c@v1.0\n",
    )];
    for (what, paths) in [("(c)", PATHS), ("(b)", "")] {
        let g = format!("{ALLOW}{COM_ON}{paths}");
        let s = s70_scene(&format!("k{}", paths.len()), "gitlab.com", &[], Some(&g));
        let o = Opts {
            argv: &["-v", "--check"],
            served: &served,
            moved_tags: &["acme/comp"],
            ..Opts::default()
        };
        let r = run(&s, o).await;
        assert_no_marker(&r.run);
        let [acme, _] = sp_reads("gitlab.com");
        let acme_reads: Vec<_> = (r.files_api("gitlab.com").into_iter())
            .filter(|l| l.contains("acme%2Fci-lib") || l.contains("/projects/123/repository/files"))
            .collect();
        assert_eq!(acme_reads, [acme], "{what}");
        let a = row5(".gitlab-ci.yml", A_IMAGE, &not_read(ACME, "project moved"));
        assert!(r.stdout().contains(&a), "{what}: {}", r.stdout());
        let notes = lines_with(r.stderr(), "project moved");
        assert_eq!(notes.len(), 1, "{what}: {}", r.stderr());
        assert!(notes[0].starts_with("pin-toolkit: note: "), "{what}");
        assert!(!r.stderr().contains("warning: "), "{what}: {}", r.stderr());
        assert!(
            !r.run.requests.iter().any(|l| l.contains("/projects/123/")),
            "{what}"
        );
        // the control: the core lookup follows the same-origin 301
        s.files(&comp);
        let o = Opts {
            argv: &["-v", "--check", "--no-api-includes"],
            served: &served,
            moved_tags: &["acme/comp"],
            ..Opts::default()
        };
        let r = run(&s, o).await;
        let tags = [
            "GET /gl/gitlab.com/projects/123/repository/tags/v1.0",
            "GET /gl/gitlab.com/projects/acme%2Fcomp/repository/tags/v1.0",
        ];
        let seen: Vec<_> = r
            .at("gitlab.com")
            .into_iter()
            .filter(|l| l.contains("/tags/"))
            .collect();
        assert_eq!(seen, tags, "{what}");
        let sha = hex40("123@v1.0");
        let pinned = format!(
            "comp.gitlab-ci.yml:2  gitlab-ci:component  pinned  gitlab.com/acme/comp/c@v1.0 -> \
             gitlab.com/acme/comp/c@{sha}  # gitlab.com/acme/comp/c@v1.0\n"
        );
        assert!(r.stdout().contains(&pinned), "{what}: {}", r.stdout());
    }
}

/// PT-C34 (l) (VD75): project paths that are not plain segments
/// (`..`, `.`, empty, percent-encoded) are not read, under (c) and (b):
/// no request for any (the log holds no `evil` path and no read built
/// from a normalised path), each `… (no local copy; invalid project
/// path)` as a `-v` note of class `follow`.
#[tokio::test]
async fn ptc34_l_invalid_project_paths() {
    const BAD: [&str; 5] = [
        "acme/../evil/x",
        "acme/./x",
        "acme//x",
        "acme/%2E%2E/evil/x",
        "acme/%2Fevil",
    ];
    let files: Vec<(String, String)> = (BAD.iter().enumerate())
        .map(|(i, p)| {
            let ci = format!(
                "include:\n  - project: '{p}'\n    file: x.yml\nj:\n  image: registry.example.com/acme/j{i}:$L_TAG\n"
            );
            (format!("l{i}.gitlab-ci.yml"), ci)
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    for (what, paths) in [("(c)", PATHS), ("(b)", "")] {
        let g = format!("{ALLOW}{COM_ON}{paths}");
        let s = s70_scene(&format!("l{}", paths.len()), "gitlab.com", &files, Some(&g));
        let r = s70(&s, &["-v", "--check"], &[]).await;
        assert_no_marker(&r.run);
        let reads = r.files_api("gitlab.com");
        let [acme, other] = sp_reads("gitlab.com");
        let want: Vec<String> = if paths.is_empty() {
            vec![acme, other]
        } else {
            vec![acme]
        };
        assert_eq!(
            reads, want,
            "{what}: only the fixture's own includes are read"
        );
        assert!(
            !r.run.requests.iter().any(|l| l.contains("evil")),
            "{what}: {:?}",
            r.run.requests
        );
        for (i, p) in BAD.iter().enumerate() {
            let image = format!("registry.example.com/acme/j{i}:$L_TAG");
            let label = format!("{p}:x.yml");
            let row = row5(
                &format!("l{i}.gitlab-ci.yml"),
                &image,
                &not_read(&label, "invalid project path"),
            );
            assert!(r.stdout().contains(&row), "{what} {p}: {}", r.stdout());
        }
        let notes = lines_with(r.stderr(), "invalid project path");
        assert_eq!(notes.len(), BAD.len(), "{what}: {}", r.stderr());
        assert!(
            notes.iter().all(|l| l.starts_with("pin-toolkit: note: ")),
            "{what}"
        );
        assert!(!r.stderr().contains("warning: "), "{what}: {}", r.stderr());
    }
}

// ---------------------------------------------------------------------------
// T40: row 70 (S47's half without sources; VD59): the addresses a followed
// file names go only to its file host; S11: a nested label is escaped
// ---------------------------------------------------------------------------

const FH_APP: &str = include_str!("fixtures/file-host-nested/.gitlab-ci.yml");
const FH_REPO: &str = include_str!("fixtures/file-host-nested/.pin-toolkit.toml");
const FH_LIB: &str =
    include_str!("fixtures/file-host-nested/gitlab/teama/ci-lib/templates/lib.yml");
const FH_SHARED: &str = include_str!("fixtures/file-host-nested/gitlab/teama/shared/shared.yml");
/// The file host: allowed for remote reads, in the resolve set.
const FH_HOST: &str = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
const NESTED: &str = "other.example.com/g/p/n@1.0";

/// `lib` as `teama/ci-lib`'s template on the file host, `teama/shared`
/// on every GitLab host (so a request to the wrong host would be served).
fn fh_served(lib: &'static str) -> Vec<Served> {
    let mut v = vec![(
        "gitlab.example.com",
        "teama/ci-lib",
        "templates/lib.yml",
        Body::Text(lib),
    )];
    for host in GITLAB_HOSTS {
        v.push((host, "teama/shared", "shared.yml", Body::Text(FH_SHARED)));
    }
    v
}

/// The scene: the run's server is `primary`, not the file host
/// `gitlab.example.com` the run file's component is read from.
fn fh_scene(name: &str, primary: &str, extra: &str) -> Scene {
    let s = Scene::new(name);
    s.files(&[(".gitlab-ci.yml", FH_APP), (".pin-toolkit.toml", FH_REPO)]);
    s.git(&format!("https://{primary}/group/app.git"));
    s.global(&format!(
        "version = 1\ngitlab-host = \"{primary}\"\n[plugins.gitlab-ci]\napi-includes = true\n\
         {FH_HOST}{extra}"
    ));
    s
}

async fn fh(s: &Scene, argv: &[&str], lib: &'static str) -> Ran {
    let served = fh_served(lib);
    run(
        s,
        Opts {
            argv,
            served: &served,
            ..Opts::default()
        },
    )
    .await
}

/// Row 70 (VD59): the followed `teama/ci-lib` template (file host
/// `gitlab.example.com`; the run's server is `gitlab.other.example`) names
/// `project: teama/shared` and `component: other.example.com/g/p/n@1.0`.
/// The nested project is read from the file host only; the component is
/// unreadable with one warning (`its host is not the host of the file
/// that names it`), the pipeline's use is skipped, and nothing reaches
/// `other.example.com` or the run's server's Files API.
#[tokio::test]
async fn row70_nested_addresses_use_file_host() {
    let s = fh_scene("row70", "gitlab.other.example", "");
    let r = fh(&s, &["-v", "--check"], FH_LIB).await;
    assert_no_marker(&r.run);
    let shared =
        "GET /gl/gitlab.example.com/projects/teama%2Fshared/repository/files/shared.yml/raw";
    let lib = "GET /gl/gitlab.example.com/projects/teama%2Fci-lib/repository/files/templates%2Flib.yml/raw";
    assert_eq!(r.files_api("gitlab.example.com"), [lib, shared]);
    assert_eq!(r.at("other.example.com"), Vec::<String>::new());
    assert_eq!(r.files_api("gitlab.other.example"), Vec::<String>::new());
    let why = format!(
        "include {NESTED} could not be read (its host is not the host of the file that names it)"
    );
    let warned = format!("pin-toolkit: warning: {why}");
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [warned],
        "{}",
        r.stderr()
    );
    let row = format!(
        ".gitlab-ci.yml:4  gitlab-ci:image  skipped ({why})  \
         registry.example.com/teama/app:$SHARED_TAG -> -  # registry.example.com/teama/app:$SHARED_TAG\n"
    );
    assert!(r.stdout().contains(&row), "{}", r.stdout());
}

/// Property (VD59): over run servers that differ from the file host (a
/// self-managed one, and `gitlab.com` allowed for remote reads), every
/// request for an address written in the followed file (`teama/shared`,
/// `g/p`) goes to the file host `gitlab.example.com`, and there is one.
#[tokio::test]
async fn file_host_property() {
    let com = "[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
    for (primary, extra) in [("gitlab.other.example", ""), ("gitlab.com", com)] {
        let s = fh_scene(&format!("fhp-{}", primary.len()), primary, extra);
        let r = fh(&s, &["--check"], FH_LIB).await;
        assert_no_marker(&r.run);
        let nested: Vec<&Seen> = (r.seen.iter())
            .filter(|x| x.line.contains("teama%2Fshared") || x.line.contains("/g%2Fp"))
            .collect();
        assert!(!nested.is_empty(), "{primary}: {:?}", r.seen);
        for x in nested {
            assert!(
                x.line.starts_with("GET /gl/gitlab.example.com/"),
                "{primary}: {x:?}"
            );
        }
    }
}

/// S11 (review L5): a nested include label holding a control character
/// prints escaped (`term::escape`) in rows, notes and warnings; no raw ESC
/// byte reaches stdout or stderr (human and JSON).
#[tokio::test]
async fn row70_nested_label_escaped() {
    const LIB: &str = "include:\n  - project: \"teama/x\\e[31m\"\n    file: x.yml\n  - component: \
                       \"other.example.com/g/p/n\\e[31m@1.0\"\nvariables:\n  UNUSED: \
                       \"glpat-secret::never-sent\"\n";
    let s = fh_scene("row70-esc", "gitlab.other.example", "");
    let shown = pin_core::term::escape("teama/x\u{1b}[31m").into_owned();
    assert_ne!(shown, "teama/x\u{1b}[31m");
    let comp = pin_core::term::escape("other.example.com/g/p/n\u{1b}[31m@1.0").into_owned();
    let reason = format!("include {shown}:x.yml is not read (no local copy; invalid project path)");
    let warned = format!(
        "pin-toolkit: warning: include {comp} could not be read (its host is not the host of \
         the file that names it)"
    );
    for argv in [&["-v", "--check"][..], &["--json", "--check"]] {
        let r = fh(&s, argv, LIB).await;
        assert_no_marker(&r.run);
        for (what, text) in [("stdout", r.stdout()), ("stderr", r.stderr())] {
            assert!(!text.contains('\u{1b}'), "{argv:?} {what}: raw ESC\n{text}");
        }
        assert!(r.files_api("gitlab.example.com").len() == 1, "{:?}", r.seen);
        if argv[0] == "-v" {
            let row = format!(".gitlab-ci.yml:4  gitlab-ci:image  skipped ({reason})  ");
            assert!(r.stdout().contains(&row), "{}", r.stdout());
            let note =
                format!("pin-toolkit: note: .gitlab-ci.yml:4: $SHARED_TAG not resolved ({reason})");
            assert_eq!(
                lines_with(r.stderr(), "not resolved"),
                [note],
                "{}",
                r.stderr()
            );
            assert_eq!(
                lines_with(r.stderr(), "warning: "),
                [warned.as_str()],
                "{}",
                r.stderr()
            );
        }
    }
}

/// V1e1c.T17a (checkpoint M1, D568 with D614): S60's case E run file plus a
/// read include `acme/go@v1.0` that `--update` moves to v1.1. The E uses do
/// not read acme/go, so `app` and `lit` stay pinned at their sites and the
/// include row is `updated` (red: both `skipped (include acme/go@v1.0:… is
/// updated to v1.1, which was not read in this run; run again)`).
#[tokio::test]
async fn e_pins_survive_unread_include_update() {
    static GO: [Served; 1] = [(
        "gitlab.example.com",
        "acme/go",
        "templates/build.yml",
        Body::Text(".go:\n  script: [go build]\n"),
    )];
    let s = Scene::new("t17a-e-update");
    let ci = "include:\n  - template: Security/SAST.gitlab-ci.yml\n  - project: acme/go\n    \
              ref: v1.0\n    file: templates/build.yml\nvariables:\n  \
              REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.0\"\n  T2: \"2.0\"\n\
              app:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$T2\nlit:\n  \
              image: $REG/lit:1.0\n";
    let repo = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"REG|TAG\"\n";
    s.files(&[(".gitlab-ci.yml", ci), (".pin-toolkit.toml", repo)]);
    s.global(
        "version = 1\ntrusted-registries = [\"registry.example.com/teama-docker-dev-local\"]\n",
    );
    let argv = [
        "-v",
        "--update",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let o = Opts {
        argv: &argv,
        served: &GO,
        tag_lists: true,
        ..Opts::default()
    };
    let r = run(&s, o).await;
    let out = r.stdout();
    let sha = hex40("acme/go@v1.1");
    let h = "registry.example.com/teama-docker-dev-local";
    let digest = |name: &str| {
        let path = format!("registry.example.com/v2/teama-docker-dev-local/{name}/manifests/1.0");
        manifest_digest(path.as_bytes())
    };
    let (d_a, d_l) = (digest("app"), digest("lit"));
    let rows: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with(".gitlab-ci.yml:"))
        .collect();
    let want = [
        format!(".gitlab-ci.yml:4  gitlab-ci:include  updated  v1.0 -> {sha}  # v1.0"),
        format!(
            ".gitlab-ci.yml:11  gitlab-ci:image  pinned  $REG/app:$TAG -> $REG/app:$TAG@{d_a}  \
             # {h}/app:1.0  (resolved anyway: unseen-include; $REG, $TAG)"
        ),
        ".gitlab-ci.yml:13  gitlab-ci:image  skipped (include template:Security/SAST.gitlab-ci.yml \
         is not followed in this version)  $REG/tool:$T2 -> -  # $REG/tool:$T2"
            .to_string(),
        format!(
            ".gitlab-ci.yml:15  gitlab-ci:image  pinned  $REG/lit:1.0 -> $REG/lit:1.0@{d_l}  \
             # {h}/lit:1.0  (resolved anyway: unseen-include; $REG)"
        ),
    ];
    assert_eq!(
        rows,
        want.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert!(!out.contains("which was not read in this run"), "{out}");
    let written = &r.run.files["app/.gitlab-ci.yml"];
    assert!(
        written.contains(&format!("ref: {sha}  # v1.1")),
        "{written}"
    );
    assert!(
        written.contains(&format!("image: $REG/app:$TAG@{d_a}  # 1.0\n")),
        "{written}"
    );
    assert!(
        written.contains(&format!("image: $REG/lit:1.0@{d_l}\n")),
        "{written}"
    );
}

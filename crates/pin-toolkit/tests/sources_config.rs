//! V1e1b.T27–T30 (`docs/plans/v1e1b-sources-urls.md` §G.1, §G.2; S27, S9,
//! VD74, PT-C22, row 83, the gate, D480): the configuration side of
//! `sources` entries. One wiremock stands for every host: GitLab host `H`
//! is served under `/gl/H`, registry host `H` under `/h/H`, so the request
//! log names the host each request went to. Every run calls
//! `assert_no_marker` (D502, §G.1b) on the run's output and on every file
//! the run left, the config files the scene wrote excluded (they hold the
//! marker in the values VD74 refuses).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_toolkit::{Process, execute};
use support::{Run, Scratch, ScriptedTerminal, assert_no_marker, ceiling, group, origin, write};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The GitLab hosts the stub serves (`/gl/{host}`).
const GITLAB_HOSTS: [&str; 4] = [
    "gitlab.com",
    "gitlab.example.com",
    "other.example.com",
    "gitlab.other.example",
];

/// The registry hosts the stub serves (`/h/{host}`).
const REGISTRY_HOSTS: [&str; 2] = ["registry.example.com", "example.com"];

/// The run's primary GitLab host (`PIN_TOOLKIT_GITLAB_HOST`).
const PRIMARY: &str = "gitlab.other.example";
/// The `sources` URL host of `teama/ci-lib`.
const FILE_HOST: &str = "gitlab.example.com";

const APP: &str = include_str!("fixtures/sources-url/.gitlab-ci.yml");
const LIB: &str = include_str!("fixtures/sources-url/gitlab/teama/ci-lib/templates/lib.yml");
const X: &str = include_str!("fixtures/sources-url/gitlab/teama/shared/x.yml");

/// A followed file the stub serves: (host, project, file, text).
type Served = (&'static str, &'static str, &'static str, &'static str);

/// The served files: `teama/ci-lib`'s lib on the file host only; `x.yml`
/// on every GitLab host, so a request to a wrong host would be answered.
fn served() -> Vec<Served> {
    let mut v = vec![(FILE_HOST, "teama/ci-lib", "templates/lib.yml", LIB)];
    for host in GITLAB_HOSTS {
        v.push((host, "teama/shared", "x.yml", X));
    }
    v
}

/// A 40-hex commit derived from `seed` (the tag lookups' answer).
fn hex40(seed: &str) -> String {
    let d = manifest_digest(seed.as_bytes());
    d.strip_prefix("sha256:").unwrap()[..40].to_string()
}

/// The stub: registries answer a digest per manifest; GitLab answers a
/// served file and 404 for everything else.
struct Stub(Vec<Served>);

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
        if let Some((project, tag)) = api
            .strip_prefix("projects/")
            .and_then(|r| r.split_once("/repository/tags/"))
        {
            let commit = hex40(&format!("{}@{tag}", project.replace("%2F", "/")));
            let body = serde_json::json!({ "commit": { "id": commit } });
            return ResponseTemplate::new(200).set_body_json(body);
        }
        let file = api
            .strip_prefix("projects/")
            .and_then(|r| r.strip_suffix("/raw"))
            .and_then(|r| r.split_once("/repository/files/"))
            .and_then(|(project, file)| {
                let (project, file) = (project.replace("%2F", "/"), file.replace("%2F", "/"));
                self.0
                    .iter()
                    .find(|s| s.0 == host && s.1 == project && s.2 == file)
            });
        match file {
            Some(s) => ResponseTemplate::new(200).set_body_string(s.3),
            None => ResponseTemplate::new(404),
        }
    }
}

/// One request the stub saw.
#[derive(Clone, Debug)]
struct Seen {
    /// `METHOD path` (query left out).
    line: String,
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

/// A scene: a scratch folder holding the projects, the global config
/// (`xdg`), the state (`state`) and HOME (`home`). `inputs` are the config
/// files the scene wrote: they hold the marker in the values VD74 refuses,
/// so `assert_no_marker` does not look at them.
struct Scene {
    dir: Scratch,
    cwd: PathBuf,
    inputs: Vec<String>,
}

impl Scene {
    /// A scene whose runs start in `app`.
    fn new(name: &str) -> Self {
        let dir = Scratch(group(&format!("sources-config-{name}")));
        let cwd = dir.join("app");
        Self {
            dir,
            cwd,
            inputs: Vec::new(),
        }
    }

    /// Writes `text` to `rel` below the scene.
    fn put(&mut self, rel: &str, text: &str) {
        write(&self.dir, rel, text);
        self.inputs.push(rel.to_string());
    }

    /// The scene's global config file: `version = 1` and `global`.
    fn global(&mut self, global: &str) {
        self.put(
            "xdg/pin-toolkit/config.toml",
            &format!("version = 1\n{global}"),
        );
    }

    /// The project `rel` below the scene: `ci` as its pipeline, `repo` as
    /// its `.pin-toolkit.toml`, origin on the primary.
    fn project(&mut self, rel: &str, ci: &str, repo: &str) {
        self.put(&format!("{rel}/.gitlab-ci.yml"), ci);
        self.put(&format!("{rel}/.pin-toolkit.toml"), repo);
        let root = self.dir.join(rel);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        origin(&root, &format!("https://{PRIMARY}/group/app.git"));
    }

    /// The fixture `sources-url` app with `repo` and `global`.
    fn url(name: &str, repo: &str, global: &str) -> Self {
        let mut s = Self::new(name);
        s.project("app", APP, repo);
        s.global(global);
        s
    }
}

/// A run's inputs beyond the scene.
#[derive(Default)]
struct Opts<'a> {
    argv: &'a [&'a str],
    /// More env pairs.
    vars: &'a [(&'a str, &'a str)],
    /// Files the stub serves beyond [`served`] (`None`: only those).
    extra_files: Vec<Served>,
    /// More GitLab hosts the stub serves (and logs) under `/gl/{host}`, so a
    /// request to one shows in the log instead of reaching the network.
    hosts: &'a [&'a str],
    /// A scripted terminal, if the run has one.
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

    /// Every Files API read the stub saw, whatever the host.
    fn all_files_api(&self) -> Vec<String> {
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| s.line.contains("/repository/files/"))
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

    fn code(&self) -> u8 {
        self.run.out.code
    }
}

/// Runs `pin-toolkit {argv}` in the scene's `cwd` against the stub, with
/// HOME and the XDG dirs in the scene and the primary from the env; asserts
/// no marker.
async fn run(s: &Scene, o: Opts<'_>) -> Ran {
    let mut files = served();
    files.extend(o.extra_files.iter().copied());
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(Stub(files))
        .mount(&server)
        .await;
    let uri = server.uri();
    let more: Vec<String> = o.hosts.iter().map(|h| h.to_string()).collect();
    let tune = move |env: &mut ResolverEnv| {
        for host in REGISTRY_HOSTS {
            let base = format!("{uri}/h/{host}");
            env.base_urls.registry.insert(host.to_string(), base);
        }
        env.base_urls.hub = Some(format!("{uri}/hub"));
        for host in GITLAB_HOSTS.iter().map(|h| h.to_string()).chain(more) {
            let base = format!("{uri}/gl/{host}");
            env.base_urls.gitlab.insert(host, base);
        }
    };
    let at = |rel: &str| s.dir.join(rel).display().to_string();
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    env.insert("HOME".into(), at("home"));
    env.insert("XDG_CONFIG_HOME".into(), at("xdg"));
    env.insert("XDG_STATE_HOME".into(), at("state"));
    env.insert("PIN_TOOLKIT_GITLAB_HOST".into(), PRIMARY.into());
    for (k, v) in o.vars {
        env.insert(k.to_string(), v.to_string());
    }
    let mut args = vec!["pin-toolkit".into()];
    args.extend(o.argv.iter().map(std::ffi::OsString::from));
    let p = Process {
        args,
        env,
        cwd: s.cwd.clone(),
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
    let mut left = BTreeMap::new();
    collect(&s.dir, &s.dir, &mut left);
    for rel in &s.inputs {
        left.remove(rel);
    }
    let run = Run {
        out,
        requests,
        files_api: Vec::new(),
        files: left,
    };
    assert_no_marker(&run);
    let seen = (received.iter())
        .map(|r| Seen {
            line: format!("{} {}", r.method, r.url.path()),
        })
        .collect();
    Ran { run, seen }
}

/// The lines of `stderr` holding `needle`.
fn lines_with(stderr: &str, needle: &str) -> Vec<String> {
    (stderr.lines())
        .filter(|l| l.contains(needle))
        .map(str::to_string)
        .collect()
}

// ---------------------------------------------------------------------------
// T27: S27, S9
// ---------------------------------------------------------------------------

const BAD_CI: &str = include_str!("fixtures/sources-a3-s27/bad/.gitlab-ci.yml");
const BAD_REPO: &str = include_str!("fixtures/sources-a3-s27/bad/.pin-toolkit.toml");
const GOOD_CI: &str = include_str!("fixtures/sources-a3-s27/good/.gitlab-ci.yml");
/// A file no run may open: the local path of the repository entry, and the
/// global one of T30, point at a folder holding it. Its text is the canary
/// no output may hold.
const CANARY_FILE: &str = include_str!("fixtures/sources-a3-local/glab-cli/config.yml");
const CANARY_CI: &str = include_str!("fixtures/sources-a3-local/glab-cli/templates/lib.yml");
const CANARY: &str = "a3-canary-not-read";

/// S27 (VD48, S9): in a group run of two repositories, the one whose
/// `.pin-toolkit.toml` maps `"x/y"` to a local path gets the config error
/// naming its file and the key, S27's text; its files are not processed;
/// the run ends 2; the other repository is processed; nothing under
/// `../../.config` is read (its canary appears nowhere).
#[tokio::test]
async fn s27_repo_local_path_config_error() {
    let mut s = Scene::new("s27");
    s.cwd = s.dir.join("work");
    s.project("work/bad", BAD_CI, BAD_REPO);
    s.project("work/good", GOOD_CI, "version = 1\n");
    s.put(".config/glab-cli/config.yml", CANARY_FILE);
    s.put(".config/glab-cli/templates/lib.yml", CANARY_CI);
    let r = run(
        &s,
        Opts {
            argv: &["-v", "--check", "--api-sources", "--api-includes"],
            ..Opts::default()
        },
    )
    .await;
    // S27's text, once, naming the file and the key.
    let want = "pin-toolkit: bad/.pin-toolkit.toml: plugins.gitlab-ci.sources.\"x/y\": \
                local paths in [plugins.gitlab-ci.sources] are allowed only in the global \
                config or a trusted group config";
    assert_eq!(lines_with(r.stderr(), "x/y"), [want], "{}", r.stderr());
    assert_eq!(r.code(), 2, "{}", r.stderr());
    // `bad` is not processed: no row, no read, nothing about its image.
    assert!(!r.stdout().contains("teama/bad"), "{}", r.stdout());
    assert!(!r.stdout().contains("bad/.gitlab-ci.yml"), "{}", r.stdout());
    let bad = "project bad: pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0";
    assert!(r.stdout().contains(bad), "{}", r.stdout());
    assert!(r.all_files_api().is_empty(), "{:?}", r.seen);
    assert!(
        r.at("registry.example.com")
            .iter()
            .all(|l| !l.contains("teama/bad"))
    );
    // `good` is processed.
    let row =
        "good/.gitlab-ci.yml:2  gitlab-ci:image  pinned  registry.example.com/teama/good:1.0 ->";
    assert!(r.stdout().contains(row), "{}", r.stdout());
    assert_eq!(r.at("registry.example.com").len(), 1, "{:?}", r.seen);
    // The folder the local path names is never read.
    for text in [r.stdout(), r.stderr()] {
        assert!(!text.contains(CANARY), "{text}");
        assert!(!text.contains("glab-cli"), "{text}");
    }
}

// ---------------------------------------------------------------------------
// T28: VD74 (S8)
// ---------------------------------------------------------------------------

/// The refused URL forms of T13 (value, what the message says). Every value
/// carries the marker in the part that is refused: userinfo, query,
/// fragment, scheme, path or host.
const REFUSED: [(&str, &str); 14] = [
    (
        "https://oauth2:glpat-secret@gitlab.example.com/a/b",
        "must not contain credentials",
    ),
    (
        "https://gitlab.example.com/a/b?private_token=glpat-secret",
        "must not contain a query or fragment",
    ),
    (
        "https://gitlab.example.com/a/b#glpat-secret",
        "must not contain a query or fragment",
    ),
    ("http://gitlab.example.com/glpat-secret/b", "must use https"),
    ("ssh://gitlab.example.com/glpat-secret/b", "must use https"),
    (
        "https://gitlab.example.com/glpat-secret/b.git",
        "must name a project path (no .git suffix)",
    ),
    (
        "https://glpat-secret.example.com/",
        "must name a project path (no .git suffix)",
    ),
    (
        "https://gitlab.example.com/acme/../glpat-secret",
        "has an invalid project path",
    ),
    (
        "https://gitlab.example.com/acme%2Fglpat-secret",
        "has an invalid project path",
    ),
    (
        "https://gitlab.example.com/glpat-secret",
        "has an invalid project path",
    ),
    (
        "https://gitlab.example.com/a/glpat-secret/",
        "has an invalid project path",
    ),
    ("https://glpat secret/a/b", "has an invalid host"),
    (
        "https://glpat-secret.example.com./a/b",
        "has an invalid host",
    ),
    ("https:///glpat-secret/b", "has an invalid host"),
];

/// VD74 (S8): each refused form of T13 in the repository file and in the
/// global file: exit 2, the message names the file (the layer) and the key
/// with T13's text, and neither the value nor the marker it carries is in
/// any output.
#[tokio::test]
async fn vd74_url_never_echoed() {
    for (i, (value, what)) in REFUSED.iter().enumerate() {
        let table = format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{value}\"\n");
        for layer in ["repository", "global"] {
            let name = format!("vd74-{layer}-{i}");
            let repo = match layer {
                "repository" => format!("version = 1\n{table}"),
                _ => "version = 1\n".to_string(),
            };
            let global = if layer == "global" {
                table.as_str()
            } else {
                ""
            };
            let s = Scene::url(&name, &repo, global);
            let r = run(
                &s,
                Opts {
                    argv: &["-v", "--check", "--api-sources"],
                    ..Opts::default()
                },
            )
            .await;
            // The file as the message shows it (relative to the run's cwd).
            let file = match layer {
                "repository" => ".pin-toolkit.toml",
                _ => "../xdg/pin-toolkit/config.toml",
            };
            let want = format!(
                "pin-toolkit: {file}: plugins.gitlab-ci.sources.\"teama/ci-lib\": a sources URL {what}"
            );
            let got = lines_with(r.stderr(), "plugins.gitlab-ci.sources");
            assert_eq!(got, [want], "{layer}: {value}: {}", r.stderr());
            assert_eq!(r.code(), 2, "{layer}: {value}");
            // A repository's error fails its project (a zero summary), the
            // global one the run (nothing on stdout).
            let out = match layer {
                "repository" => "pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n",
                _ => "",
            };
            assert_eq!(r.stdout(), out, "{layer}: {value}");
            let host = value.split("://").nth(1).unwrap_or("");
            for text in [r.stdout(), r.stderr()] {
                assert!(!text.contains(value), "{layer}: {value}");
                assert!(!text.contains("glpat"), "{layer}: {value}");
                assert!(host.is_empty() || !text.contains(host), "{layer}: {value}");
            }
            assert!(r.seen.is_empty(), "{layer}: {value}: {:?}", r.seen);
        }
    }
}

/// A GitLab host block (kind `gitlab`) for `host` with `reads` and
/// `extra` lines.
fn host_block(host: &str, reads: bool, extra: &str) -> String {
    format!("[hosts.\"{host}\"]\nkind = \"gitlab\"\nremote-reads = {reads}\n{extra}")
}

/// The repository file with the entry `"teama/ci-lib" = <url>` and the
/// repository's `gitlab-hosts` (the URL's host).
fn repo_url(url: &str) -> String {
    format!(
        "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{FILE_HOST}\"]\n\
         [plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{url}\"\n"
    )
}

/// [`repo_url`] with `api-sources = true` in the repository file.
fn repo_url_on(url: &str) -> String {
    let table = "[plugins.gitlab-ci.sources]\n";
    repo_url(url).replace(table, &format!("api-sources = true\n{table}"))
}

/// The host no resolve set holds (VD44).
const UNKNOWN: &str = "unknown.example.org";

/// VD74: every `sources entry` note (and warning) at `-v` names the entry
/// (key and layer) and at most the host of the reason, never the URL or
/// the local path: the entries' paths carry the marker, so `run` also
/// catches a leak. One scene per reason of D475/D576/VD44.
#[tokio::test]
async fn vd74_notes_name_entry_only() {
    let url = format!("https://{FILE_HOST}/teama/glpat-secret-lib");
    let on = host_block(FILE_HOST, true, "");
    let all = ["-v", "--check", "--api-sources", "--api-includes"];
    let local = "/glpat-secret-dir/glab-cli";
    let global_entry =
        |value: &str| format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{value}\"\n{on}");
    // (name, repository file, global file, argv, what a line must say)
    let scenes: [(&str, String, String, &[&str], &str); 7] = [
        (
            "off",
            repo_url(&url),
            on.clone(),
            &["-v", "--check"],
            "sources entry teama/ci-lib (repository config) is not used (api-sources = false)",
        ),
        (
            "off-global",
            "version = 1\n".into(),
            global_entry(&url),
            &["-v", "--check"],
            "sources entry teama/ci-lib (global config) is not used (api-sources = false)",
        ),
        (
            "host-off",
            repo_url(&url),
            host_block(FILE_HOST, false, ""),
            &all,
            "sources entry teama/ci-lib (repository config) is not used (remote reads to gitlab.example.com are not allowed)",
        ),
        (
            "prefix",
            repo_url(&url),
            host_block(FILE_HOST, true, "remote-read-paths = [\"zzz\"]\n"),
            &all,
            "sources entry teama/ci-lib (repository config) is not used (the URL's project is outside the host's remote-read-paths)",
        ),
        (
            "unknown-host",
            repo_url(&format!("https://{UNKNOWN}/teama/glpat-secret-lib")),
            host_block(UNKNOWN, true, ""),
            &all[..3],
            "sources entry teama/ci-lib (repository config): host not enabled: unknown.example.org",
        ),
        (
            "local",
            "version = 1\n".into(),
            global_entry(local),
            &all,
            "sources entry teama/ci-lib (global config) is not used (local paths are not read in this version)",
        ),
        (
            "read",
            repo_url(&url),
            on.clone(),
            &all,
            "could not be read (HTTP 404",
        ),
    ];
    for (name, repo, global, argv, say) in scenes {
        let s = Scene::url(&format!("vd74-notes-{name}"), &repo, &global);
        let r = run(
            &s,
            Opts {
                argv,
                hosts: &[UNKNOWN],
                ..Opts::default()
            },
        )
        .await;
        let said = r.stderr().lines().any(|l| l.contains(say));
        assert!(said, "{name}: {say}\n{}", r.stderr());
        for text in [r.stdout(), r.stderr()] {
            for part in ["://", "glpat", "secret-lib", "glab-cli", "secret-dir"] {
                assert!(!text.contains(part), "{name}: {part}\n{text}");
            }
            assert!(!text.contains(&format!("{FILE_HOST}/teama")), "{name}");
            assert!(!text.contains(&format!("{UNKNOWN}/")), "{name}");
        }
        assert_eq!(r.at(UNKNOWN), Vec::<String>::new(), "{name}: {:?}", r.seen);
    }
}

/// VD74, D485: `config show` is the one place a `sources` value is
/// printed: the repository's URL as `https://<host>/<project>` (the host
/// in its `host_key` form, the key as written), the global local path as
/// written, each with its layer; a note never is (the same entries under
/// `-v` print no value).
#[tokio::test]
async fn vd74_config_show_shows_value() {
    let repo = "version = 1\n[plugins.gitlab-ci.sources]\n\
                \"TeamA/Ci-Lib\" = \"https://GitLab.Example.com:443/teama/ci-lib\"\n";
    let global = "[plugins.gitlab-ci.sources]\n\"teama/web\" = \"/srv/ci/web\"\n";
    let s = Scene::url("vd74-show", repo, global);
    let r = run(
        &s,
        Opts {
            argv: &["config", "show", "--origin"],
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(r.code(), 0, "{}", r.stderr());
    let want = [
        r#"plugins.gitlab-ci.sources."TeamA/Ci-Lib" = "https://gitlab.example.com/teama/ci-lib"  # repo"#,
        r#"plugins.gitlab-ci.sources."teama/web" = "/srv/ci/web"  # global"#,
    ];
    let got = lines_with(r.stdout(), "plugins.gitlab-ci.sources.");
    assert_eq!(got, want, "{}", r.stdout());
    assert!(r.seen.is_empty(), "{:?}", r.seen);
    // The same entries under a run: the notes hold neither value.
    let r = run(
        &s,
        Opts {
            argv: &["-v", "--check", "--api-sources"],
            ..Opts::default()
        },
    )
    .await;
    for text in [r.stdout(), r.stderr()] {
        for part in ["://", "/srv/ci", "gitlab.example.com/teama"] {
            assert!(!text.contains(part), "{part}\n{text}");
        }
    }
}

// ---------------------------------------------------------------------------
// T29: PT-C22 (`api-sources`), row 83, the gate (S4, S11)
// ---------------------------------------------------------------------------

/// The URL of the file host's `teama/ci-lib`.
fn file_host_url() -> String {
    format!("https://{FILE_HOST}/teama/ci-lib")
}

/// The Files API read of `project` / `file` on GitLab host `host`.
fn read_of(host: &str, project: &str, file: &str) -> String {
    format!(
        "GET /gl/{host}/projects/{}/repository/files/{}/raw",
        project.replace('/', "%2F"),
        file.replace('/', "%2F")
    )
}

/// The lib's read on `host`.
fn lib_read(host: &str) -> String {
    read_of(host, "teama/ci-lib", "templates/lib.yml")
}

/// PT-C22: `plugins.gitlab-ci.api-sources` is `false  # default` for
/// `config show`, in a CI job too (an entry alone does not turn it on).
#[tokio::test]
async fn ptc22_api_sources_show() {
    let repo = repo_url(&file_host_url());
    let s = Scene::url("ptc22", &repo, &host_block(FILE_HOST, true, ""));
    let ci = [("CI", "true"), ("GITLAB_CI", "true")];
    for vars in [&[][..], &ci[..]] {
        let r = run(
            &s,
            Opts {
                argv: &["config", "show", "--origin"],
                vars,
                ..Opts::default()
            },
        )
        .await;
        assert_eq!(r.code(), 0, "{}", r.stderr());
        let got = lines_with(r.stdout(), "plugins.gitlab-ci.api-sources");
        let want = ["plugins.gitlab-ci.api-sources = false  # default"];
        assert_eq!(got, want, "{vars:?}\n{}", r.stdout());
    }
}

/// MG.T3c (D594; V1e-1b final review L2): in a group run of two
/// repositories with the same passed-over URL entry, each project gets its
/// note, named by the project (V1e-1b gave one note per run).
#[tokio::test]
async fn passed_over_note_per_project() {
    let mut s = Scene::new("note-per-project");
    s.cwd = s.dir.join("work");
    let repo = repo_url(&file_host_url());
    s.project("work/a", APP, &repo);
    s.project("work/b", APP, &repo);
    s.global(&host_block(FILE_HOST, true, ""));
    let r = run(
        &s,
        Opts {
            argv: &["-v", "--check"],
            ..Opts::default()
        },
    )
    .await;
    let note = |p: &str| {
        format!(
            "pin-toolkit: note: project {p}: sources entry teama/ci-lib (repository config) \
             is not used (api-sources = false)"
        )
    };
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note("a"), note("b")],
        "{}",
        r.stderr()
    );
    assert_eq!(r.all_files_api(), Vec::<String>::new(), "{:?}", r.seen);
}

/// Row 83 (S4, unit equivalent of S64): with `api-sources` off (the
/// default) a repository's URL entry is passed over with the note
/// `… is not used (api-sources = false)`: no request to the URL host, none
/// at all without `api-includes`; with `--api-includes` the include is read
/// from its own host (the primary). The control: `--api-sources` reads the
/// URL.
#[tokio::test]
async fn row83_api_sources_off_passed_over() {
    let repo = repo_url(&file_host_url());
    let s = Scene::url("row83", &repo, &host_block(FILE_HOST, true, ""));
    let note = "pin-toolkit: note: sources entry teama/ci-lib (repository config) is not used (api-sources = false)";
    let on_primary = vec![(PRIMARY, "teama/ci-lib", "templates/lib.yml", LIB)];
    let go = |argv: &'static [&'static str]| {
        let files = on_primary.clone();
        let s = &s;
        async move {
            run(
                s,
                Opts {
                    argv,
                    extra_files: files,
                    ..Opts::default()
                },
            )
            .await
        }
    };
    // Nothing is read: no include switch, no URL switch.
    let r = go(&["-v", "--check"]).await;
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note],
        "{}",
        r.stderr()
    );
    assert_eq!(r.all_files_api(), Vec::<String>::new(), "{:?}", r.seen);
    assert_eq!(r.at(FILE_HOST), Vec::<String>::new(), "{:?}", r.seen);
    // `--api-includes`: the primary's read, never the URL host's.
    let r = go(&["-v", "--check", "--api-includes"]).await;
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note],
        "{}",
        r.stderr()
    );
    assert_eq!(r.at(FILE_HOST), Vec::<String>::new(), "{:?}", r.seen);
    let reads = r.all_files_api();
    assert!(reads.contains(&lib_read(PRIMARY)), "{reads:?}");
    assert!(
        reads
            .iter()
            .all(|l| !l.contains(&format!("/gl/{FILE_HOST}/")))
    );
    // The only warning: the lib's nested component on another host (VD59).
    let nested = "pin-toolkit: warning: include other.example.com/g/p/n@1.0 could not be read \
                  (its host is not the host of the file that names it)";
    assert_eq!(lines_with(r.stderr(), "warning: "), [nested]);
    // The control: the switch on reads the URL host.
    let r = go(&["-v", "--check", "--api-sources"]).await;
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        Vec::<String>::new()
    );
    assert!(
        r.all_files_api().contains(&lib_read(FILE_HOST)),
        "{:?}",
        r.seen
    );
}

/// The gate's line for the scene's project, with the outcome `rest`.
fn gate_line(rest: &str) -> String {
    format!("project .: .pin-toolkit.toml turns on api-sources for {FILE_HOST}; {rest}")
}

/// A scene whose repository file turns `api-sources` on (S11): the global
/// config allows reads from the URL host; `global` is added to it.
fn gate_scene(name: &str, global: &str) -> Scene {
    let on = host_block(FILE_HOST, true, "");
    Scene::url(
        name,
        &repo_url_on(&file_host_url()),
        &format!("{global}{on}"),
    )
}

/// The JSON of a run without `warnings[]`.
fn rows_json(r: &Ran) -> serde_json::Value {
    let mut v: serde_json::Value =
        serde_json::from_str(r.stdout()).unwrap_or_else(|e| panic!("{e}: {}", r.stderr()));
    v.as_object_mut().unwrap().remove("warnings");
    v
}

/// S11, VD71: `api-sources = true` only in the repository file is gated.
/// Allowed (the default) it applies: the URL host is read. `--repo-remote-reads
/// deny`: not applied, one warning, no request to the URL host, and the
/// rows (human and JSON, warnings aside) equal the run with
/// `PIN_TOOLKIT_API_SOURCES=false`.
#[tokio::test]
async fn gate_repo_api_sources_deny() {
    let s = gate_scene("gate-deny", "");
    let base = ["--check", "--api-includes"];
    let with = |extra: &[&'static str], json: bool| {
        let mut v: Vec<&str> = base.to_vec();
        v.extend(extra);
        v.push(if json { "--json" } else { "-v" });
        v
    };
    let run_with = |argv: Vec<&'static str>, vars: &'static [(&'static str, &'static str)]| {
        let s = &s;
        async move {
            run(
                s,
                Opts {
                    argv: &argv,
                    vars,
                    ..Opts::default()
                },
            )
            .await
        }
    };
    // allow (the default): applied, the URL host is read.
    let r = run_with(with(&[], false), &[]).await;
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
    assert!(
        r.all_files_api().contains(&lib_read(FILE_HOST)),
        "{:?}",
        r.seen
    );
    // The run the deny must equal: the switch off by env.
    let off: &[(&str, &str)] = &[("PIN_TOOLKIT_API_SOURCES", "false")];
    let base_human = run_with(with(&[], false), off).await;
    let base_json = run_with(with(&[], true), off).await;
    assert_eq!(base_human.at(FILE_HOST), Vec::<String>::new());
    let deny = ["--repo-remote-reads", "deny"];
    let r = run_with(with(&deny, false), &[]).await;
    assert_eq!(r.at(FILE_HOST), Vec::<String>::new(), "{:?}", r.seen);
    let text = gate_line("not applied (repo-remote-reads = deny from --repo-remote-reads)");
    let warned = format!("pin-toolkit: warning: {text}");
    assert_eq!(
        lines_with(r.stderr(), " turns on "),
        [warned],
        "{}",
        r.stderr()
    );
    assert_eq!(r.stdout(), base_human.stdout());
    let json = run_with(with(&deny, true), &[]).await;
    assert_eq!(json.at(FILE_HOST), Vec::<String>::new(), "{:?}", json.seen);
    assert_eq!(rows_json(&json), rows_json(&base_json));
}

/// S11, VD71, M2: a repository's `api-sources = true` under
/// `repo-remote-reads = ask-once` asks, the prompt line naming `api-sources`
/// (`read "sources" URL entries`) and the URL host it may contact. `n`:
/// not applied, no request to the URL host. `y`: applied, the URL is read.
#[tokio::test]
async fn gate_repo_api_sources_prompt() {
    let global = "[repo-remote-reads]\nmode = \"ask-once\"\n";
    for (reply, applied) in [("n", false), ("y", true)] {
        let s = gate_scene(&format!("gate-prompt-{reply}"), global);
        let term = ScriptedTerminal::tty(&[reply]);
        let r = run(
            &s,
            Opts {
                argv: &["-v", "--check", "--api-includes"],
                term: Some(&term),
                ..Opts::default()
            },
        )
        .await;
        let said = term.transcript();
        let line = "pin-toolkit:   api-sources    read \"sources\" URL entries\n";
        assert!(said.contains(line), "{said}");
        let hosts = format!("pin-toolkit: they may contact: {FILE_HOST} (anonymous)\n");
        assert!(said.contains(&hosts), "{said}");
        assert!(!said.contains("api-includes"), "{said}");
        let outcome = if applied {
            "applied (answered yes)"
        } else {
            "not applied (declined at the prompt)"
        };
        let note = format!("pin-toolkit: note: {}", gate_line(outcome));
        assert_eq!(
            lines_with(r.stderr(), " turns on "),
            [note],
            "{reply}: {}",
            r.stderr()
        );
        let read = r.all_files_api().contains(&lib_read(FILE_HOST));
        assert_eq!(read, applied, "{reply}: {:?}", r.seen);
    }
}

// ---------------------------------------------------------------------------
// T30: a global local path until V1e-2 (D480; S9)
// ---------------------------------------------------------------------------

/// D480, S9: the global config's local path is accepted and noted at `-v`
/// (`… is not used (local paths are not read in this version)`, before the
/// switch's own reason), and the next source decides: the primary's read
/// with `--api-includes`, no read without it. The path names a folder that
/// holds the lib itself and a canary: nothing under it is opened (the
/// canary is in no output, no pipeline row comes from it).
#[tokio::test]
async fn global_local_path_noted_not_read() {
    let mut s = Scene::new("local");
    s.project("app", APP, "version = 1\n");
    s.put("local/glab-cli/config.yml", CANARY_FILE);
    s.put("local/glab-cli/templates/lib.yml", CANARY_CI);
    let path = s.dir.join("local/glab-cli").display().to_string();
    let entry = format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{path}\"\n");
    s.global(&entry);
    let note = "pin-toolkit: note: sources entry teama/ci-lib (global config) is not used \
                (local paths are not read in this version)";
    let go = |argv: &'static [&'static str]| {
        let s = &s;
        async move {
            let on_primary = vec![(PRIMARY, "teama/ci-lib", "templates/lib.yml", LIB)];
            let o = Opts {
                argv,
                extra_files: on_primary,
                ..Opts::default()
            };
            run(s, o).await
        }
    };
    let quiet = |r: &Ran| {
        for text in [r.stdout(), r.stderr()] {
            assert!(!text.contains(CANARY), "{text}");
            assert!(!text.contains(&path), "{text}");
        }
        assert_eq!(r.at(FILE_HOST), Vec::<String>::new(), "{:?}", r.seen);
        let seen: Vec<_> = r.seen.iter().filter(|q| q.line.contains(CANARY)).collect();
        assert!(seen.is_empty(), "{seen:?}");
    };
    // Every switch off: the local path's note, not `api-sources = false`.
    let r = go(&["-v", "--check", "--api-sources"]).await;
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note],
        "{}",
        r.stderr()
    );
    quiet(&r);
    let why = "include teama/ci-lib@v1.0:templates/lib.yml is not read \
               (no local copy; api-includes = false)";
    assert!(r.stdout().contains(why), "{}", r.stdout());
    assert_eq!(r.all_files_api(), Vec::<String>::new(), "{:?}", r.seen);
    // `--api-includes`: the next source (the primary) decides.
    let r = go(&["-v", "--check", "--api-sources", "--api-includes"]).await;
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note],
        "{}",
        r.stderr()
    );
    quiet(&r);
    let reads = r.all_files_api();
    assert!(reads.contains(&lib_read(PRIMARY)), "{reads:?}");
    assert!(!r.stdout().contains("skipped (include teama/ci-lib"));
    let nested = "pin-toolkit: warning: include other.example.com/g/p/n@1.0 could not be read \
                  (its host is not the host of the file that names it)";
    assert_eq!(lines_with(r.stderr(), "warning: "), [nested]);
}

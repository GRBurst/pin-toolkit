//! V1e1b.T24–T26 (`docs/plans/v1e1b-sources-urls.md` §G, §E; VD47, VD62,
//! VD59, VD76; D502, D547, D566): the leak guard, the credentials and the
//! redirects of a `sources` URL read, through the binary. One wiremock
//! stands for every host: GitLab host `H` is served under `/gl/H`, registry
//! host `H` under `/h/H`, so the request log names the host each request
//! went to. Every run calls `assert_no_marker` (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::Path;

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_toolkit::{Process, execute};
use support::{MARKER, Run, Scratch, assert_no_marker, ceiling, group, origin, write};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The GitLab hosts the stub serves (`/gl/{host}`).
const GITLAB_HOSTS: [&str; 6] = [
    "gitlab.com",
    "gitlab.example.com",
    "mirror.example.com",
    "gitlab.other.example",
    "evil.example.com",
    "moved.example.com",
];

/// The registry hosts the stub serves (`/h/{host}`); the marker host is
/// served so a lookup of it (the opt-in) is logged, never sent to the net.
const REGISTRY_HOSTS: [&str; 7] = [
    "registry.example.com",
    "evil.example.com",
    "example.com",
    "glpat-secret.example.com",
    "glpat-secret.example.com:443",
    "glpat-secret.example.com.",
    "glpat-secret.example.com.:443",
];

/// The run's primary GitLab host (`PIN_TOOLKIT_GITLAB_HOST`).
const PRIMARY: &str = "gitlab.other.example";
/// The `sources` URL host of `teama/ci-lib` (its file host).
const FILE_HOST: &str = "gitlab.example.com";

/// A followed file the stub serves: (host, project, file, text).
type Served = (String, String, String, String);

/// What a request carried: `METHOD path`, and its credential headers.
#[derive(Clone, Debug)]
struct Seen {
    line: String,
    private: Option<String>,
    job: Option<String>,
}

/// The stub: registries answer a digest per manifest and two tags per
/// repository; GitLab answers a served file, a 301 for a moved project and
/// 401/404 otherwise. The requests it saw are the server's log.
struct Stub {
    served: Vec<Served>,
    /// (host, project) pairs whose reads answer `301` to `moved.example.com`.
    moved: Vec<(String, String)>,
    /// Hosts that answer `401` to a read without a token.
    need_token: Vec<String>,
    /// The base URI of the server (the redirect target's).
    uri: String,
}

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        if let Some(rest) = path.strip_prefix("/h/") {
            if let Some((_, repo_tags)) = rest.split_once("/v2/")
                && repo_tags.ends_with("/tags/list")
            {
                let body = serde_json::json!({ "name": "x", "tags": ["1.0", "1.1"] });
                return ResponseTemplate::new(200).set_body_json(body);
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
        if let Some((project, tag)) = api
            .strip_prefix("projects/")
            .and_then(|r| r.split_once("/repository/tags/"))
        {
            let commit = hex40(&format!("{}@{tag}", project.replace("%2F", "/")));
            let body = serde_json::json!({ "commit": { "id": commit } });
            return ResponseTemplate::new(200).set_body_json(body);
        }
        let Some((project, file)) = api
            .strip_prefix("projects/")
            .and_then(|r| r.strip_suffix("/raw"))
            .and_then(|r| r.split_once("/repository/files/"))
            .map(|(p, f)| (p.replace("%2F", "/"), f.replace("%2F", "/")))
        else {
            return ResponseTemplate::new(404);
        };
        if self.moved.iter().any(|(h, p)| h == host && *p == project) {
            let to = format!("{}/gl/moved.example.com/projects/new/raw", self.uri);
            return ResponseTemplate::new(301).insert_header("location", to.as_str());
        }
        let has = |n: &str| req.headers.get(n).is_some();
        if self.need_token.iter().any(|h| h == host) && !has("private-token") && !has("job-token") {
            return ResponseTemplate::new(401);
        }
        if file == "boom.yml" {
            // An error body that holds the marker: it must reach no output.
            return ResponseTemplate::new(500).set_body_string(format!("{} error body", MARKER));
        }
        let found = (self.served.iter()).find(|s| s.0 == host && s.1 == project && s.2 == file);
        match found {
            Some(s) => ResponseTemplate::new(200).set_body_string(s.3.as_str()),
            None => ResponseTemplate::new(404),
        }
    }
}

/// A 40-hex commit derived from `seed` (the tag lookups' answer).
fn hex40(seed: &str) -> String {
    let d = manifest_digest(seed.as_bytes());
    d.strip_prefix("sha256:").unwrap()[..40].to_string()
}

/// A scene: a scratch folder holding the project `app` and the global
/// config (`xdg`), the state (`state`) and HOME (`home`).
struct Scene {
    dir: Scratch,
}

impl Scene {
    /// A project `app` with `files` (rel, text), the origin on the primary
    /// and `global` (after `version = 1`) as the global config.
    fn new(name: &str, files: &[(String, String)], global: &str) -> Self {
        let s = Self {
            dir: Scratch(group(&format!("sources-guard-{name}"))),
        };
        for (rel, text) in files {
            write(&s.app(), rel, text);
        }
        std::fs::create_dir_all(s.app().join(".git")).unwrap();
        origin(&s.app(), &format!("https://{PRIMARY}/group/app.git"));
        let config = format!("version = 1\n{global}");
        write(&s.dir, "xdg/pin-toolkit/config.toml", &config);
        s
    }

    fn app(&self) -> std::path::PathBuf {
        self.dir.join("app")
    }
}

/// What a run adds to the scene.
#[derive(Default)]
struct Opts<'a> {
    argv: &'a [&'a str],
    /// Env pairs beside HOME, the XDG dirs and the primary.
    vars: &'a [(&'a str, &'a str)],
    moved: &'a [(&'a str, &'a str)],
    need_token: &'a [&'a str],
}

/// A run and every request the stub saw.
struct Ran {
    run: Run,
    seen: Vec<Seen>,
}

impl Ran {
    /// The `METHOD path` lines of the requests to GitLab host `host`.
    fn gitlab(&self, host: &str) -> Vec<&Seen> {
        let at = format!(" /gl/{host}/");
        self.seen.iter().filter(|s| s.line.contains(&at)).collect()
    }

    /// The Files API reads, whatever the host.
    fn files_api(&self) -> Vec<&Seen> {
        let files = |s: &&Seen| s.line.contains("/repository/files/");
        self.seen.iter().filter(files).collect()
    }

    fn stdout(&self) -> &str {
        &self.run.out.stdout
    }

    fn stderr(&self) -> &str {
        &self.run.out.stderr
    }
}

/// Runs `pin-toolkit {argv}` in the scene's `app` against the stub, HOME
/// and the XDG dirs in the scene, the primary from the env, and `files` the
/// served followed files; asserts no marker unless `sent` (the run may
/// carry the marker out: the opt-in, §G.1b).
async fn run(s: &Scene, served: Vec<Served>, o: Opts<'_>) -> Ran {
    let server = MockServer::start().await;
    let uri = server.uri();
    let stub = Stub {
        served,
        moved: (o.moved.iter())
            .map(|(h, p)| (h.to_string(), p.to_string()))
            .collect(),
        need_token: o.need_token.iter().map(|h| h.to_string()).collect(),
        uri: uri.clone(),
    };
    Mock::given(wiremock::matchers::any())
        .respond_with(stub)
        .mount(&server)
        .await;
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
    env.insert("PIN_TOOLKIT_GITLAB_HOST".into(), PRIMARY.into());
    env.extend(o.vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let mut args = vec!["pin-toolkit".into()];
    args.extend(o.argv.iter().map(std::ffi::OsString::from));
    let p = Process {
        args,
        env,
        cwd: s.app(),
        git_ceiling: Some(ceiling()),
        owner_check: None,
        terminal: None,
        store_dir: None,
    };
    let out = execute(p, tune).await;
    let received = server.received_requests().await.unwrap();
    let header = |r: &Request, n: &str| {
        let v = r.headers.get(n)?;
        Some(v.to_str().unwrap_or_default().to_string())
    };
    let seen: Vec<Seen> = (received.iter())
        .map(|r| Seen {
            line: format!("{} {}", r.method, r.url.path()),
            private: header(r, "private-token"),
            job: header(r, "job-token"),
        })
        .collect();
    let mut requests: Vec<String> = seen.iter().map(|s| s.line.clone()).collect();
    requests.sort();
    let mut files = BTreeMap::new();
    collect(&s.dir, &s.dir, &mut files);
    let run = Run {
        out,
        requests,
        files_api: Vec::new(),
        files,
    };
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

/// The lines of `text` holding `needle`.
fn lines_with(text: &str, needle: &str) -> Vec<String> {
    (text.lines())
        .filter(|l| l.contains(needle))
        .map(str::to_string)
        .collect()
}

/// The GitLab host block that lets the global config read from `host`.
fn host_on(host: &str) -> String {
    format!("[hosts.\"{host}\"]\nkind = \"gitlab\"\nremote-reads = true\n")
}

/// A fixture of `tests/fixtures/<name>`: its run files (rel, text) and,
/// from `gitlab/<group>/<project>/<file>`, the followed files, served on
/// `host`.
struct Fixture {
    files: Vec<(String, String)>,
    served: Vec<Served>,
}

impl Fixture {
    fn load(name: &str, host: &str) -> Self {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    let rel = p.strip_prefix(base).unwrap().display().to_string();
                    out.push((rel, std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let mut all = Vec::new();
        walk(&base, &base, &mut all);
        all.sort();
        let (mut files, mut served) = (Vec::new(), Vec::new());
        for (rel, text) in all {
            match rel.strip_prefix("gitlab/") {
                Some(rest) => {
                    let mut it = rest.splitn(3, '/');
                    let (g, p, f) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
                    served.push((host.to_string(), format!("{g}/{p}"), f.to_string(), text));
                }
                None => files.push((rel, text)),
            }
        }
        Fixture { files, served }
    }
}

// ---------------------------------------------------------------------------
// T24: no marker in any sink through a URL (VD47, VD62; D502, D566)
// ---------------------------------------------------------------------------

/// How many `pin-toolkit: warning: <text>` lines the run's stderr holds.
fn count(r: &Ran, text: &str) -> usize {
    r.stderr().matches(&format!("warning: {text}")).count()
}

/// The followed text of `fx`: the pieces (`[A-Za-z0-9_.-]`, 4 or more
/// characters, a leading YAML tag dropped) of every value in a followed
/// file that no run file holds (as 1a's `followed_text`).
fn followed_text(fx: &Fixture) -> Vec<String> {
    let piece = regex::Regex::new(r"[A-Za-z0-9_.-]{4,}").unwrap();
    let mut out: Vec<String> = Vec::new();
    for (_, _, _, text) in &fx.served {
        for line in text.lines() {
            let Some((_, value)) = line.split_once(": ") else {
                continue;
            };
            let value = value.trim();
            let value = match value.strip_prefix('!') {
                Some(tagged) => tagged.split_once(' ').map_or("", |(_, v)| v),
                None => value,
            };
            for p in piece.find_iter(value).map(|m| m.as_str()) {
                let in_run = fx.files.iter().any(|(_, t)| t.contains(p));
                if !in_run && !out.iter().any(|o| o == p) {
                    out.push(p.to_string());
                }
            }
        }
    }
    out
}

/// Every sink of a run: stdout (JSON included), stderr, every file written
/// and every request line, as (name, text).
fn sinks(r: &Ran) -> Vec<(String, String)> {
    let mut v = vec![
        ("stdout".to_string(), r.stdout().to_string()),
        ("stderr".to_string(), r.stderr().to_string()),
    ];
    v.extend(
        r.run
            .files
            .iter()
            .map(|(k, t)| (format!("file {k}"), t.clone())),
    );
    v.extend(
        r.seen
            .iter()
            .map(|s| (format!("request {}", s.line), s.line.clone())),
    );
    v
}

/// The marker in any case or host spelling.
fn secret(text: &str) -> bool {
    text.to_ascii_lowercase().contains("glpat")
}

/// The output modes of T24 (VD47, VD62): default, `-v`, `--debug`, `--json`,
/// `--check`, `--update`.
const MODES: [&[&str]; 6] = [
    &[],
    &["-v"],
    &["-v", "--debug"],
    &["--json"],
    &["--check"],
    &["--update"],
];

/// T24 (VD47, VD62; D502, D566): `follow-markers`' texts read through a
/// `sources` URL (markers in values, variable names, image hosts spelled
/// `:443`, upper case, trailing dot; a nested `local:`; a 500 whose body
/// holds the marker) are guarded in every sink, in every output mode, with
/// and without `--api-includes`. Opt-in off: no sink holds the marker in any
/// spelling and no request carries it. Opt-in on (VG6: shown ⇒ sent): a
/// request carries it only as a registry lookup, a followed piece shows only
/// if a request carried it, and one L5 warning.
#[tokio::test]
async fn guard_sources_markers_every_sink() {
    let fx = Fixture::load("sources-a2-markers", FILE_HOST);
    let followed = followed_text(&fx);
    assert!(followed.iter().any(|t| t == MARKER), "{followed:?}");
    let sited =
        regex::Regex::new(r"(?m)^pin-toolkit: note: (\S+?):\d+: \$\w+ not resolved").unwrap();
    let mut sent_runs = 0;
    for on in [false, true] {
        for includes in [false, true] {
            for mode in MODES {
                let mut argv = vec!["--api-sources"];
                argv.extend(includes.then_some("--api-includes"));
                argv.extend(on.then_some("--send-followed-text"));
                argv.extend(mode);
                let s = Scene::new("markers", &fx.files, &host_on(FILE_HOST));
                let r = run(
                    &s,
                    fx.served.clone(),
                    Opts {
                        argv: &argv,
                        ..Opts::default()
                    },
                )
                .await;
                let what = format!("{argv:?}");
                assert!(!r.stderr().contains("panicked"), "{what}: {}", r.stderr());
                assert!(r.run.out.code <= 1, "{what}: {}", r.stderr());
                // The URL read happened, on the URL host only.
                assert!(!r.files_api().is_empty(), "{what}: {:?}", r.seen);
                assert!(r.gitlab(PRIMARY).is_empty(), "{what}: {:?}", r.seen);
                // D564: a note is sited in a run file, never at a followed
                // file's label (a URL-read file is not a run file).
                for c in sited.captures_iter(r.stderr()) {
                    let site = c.get(1).unwrap().as_str();
                    assert!(
                        fx.files.iter().any(|(rel, _)| rel == site),
                        "{what}: {site}"
                    );
                }
                // A URL or path carries no marker, whatever the opt-in.
                for q in r.seen.iter().filter(|q| q.line.contains(" /gl/")) {
                    assert!(!secret(&q.line), "{what}: {}", q.line);
                }
                let sent = r.seen.iter().any(|q| secret(&q.line));
                if !on {
                    assert!(!sent, "{what}: {:?}", r.seen);
                    assert_no_marker(&r.run);
                    for (name, text) in sinks(&r) {
                        assert!(!secret(&text), "{what}: {name} holds a marker:\n{text}");
                    }
                    assert_eq!(count(&r, "send-followed-text is on: "), 0, "{what}");
                } else {
                    sent_runs += usize::from(sent);
                    let all = format!("{}{}", r.stdout(), r.stderr());
                    assert!(!all.contains("error sending request"), "{what}: {all}");
                    for q in r.seen.iter().filter(|q| secret(&q.line)) {
                        assert!(q.line.contains(" /h/"), "{what}: {}", q.line);
                    }
                    // VG6: a followed piece is shown only if a request carried it.
                    for (name, text) in sinks(&r) {
                        for t in &followed {
                            let carried = r.seen.iter().any(|q| q.line.contains(t.as_str()));
                            assert!(
                                carried || !text.contains(t.as_str()),
                                "{what}: {t} shown in {name}, never sent:\n{text}"
                            );
                        }
                    }
                    if !sent {
                        assert_no_marker(&r.run);
                    }
                    let l5 = count(&r, "send-followed-text is on: ");
                    assert_eq!(l5, 1, "{what}: {}", r.stderr());
                }
            }
        }
    }
    assert!(sent_runs > 0, "no run carried the marker out");
}

/// A marker leaves in some run with the opt-in; the property above is not
/// vacuous.
#[tokio::test]
async fn guard_sources_opt_in_sends_marker() {
    let fx = Fixture::load("sources-a2-markers", FILE_HOST);
    let s = Scene::new("optin", &fx.files, &host_on(FILE_HOST));
    let argv = ["--api-sources", "--send-followed-text", "--check"];
    let r = run(
        &s,
        fx.served,
        Opts {
            argv: &argv,
            ..Opts::default()
        },
    )
    .await;
    let lookups = (r.seen.iter())
        .filter(|q| secret(&q.line) && q.line.starts_with("HEAD /h/"))
        .count();
    assert!(lookups >= 3, "{:?}", r.seen);
}

/// The 500 whose body holds the marker is `could not be read (HTTP 500)`:
/// the body reaches no sink (an error text).
#[tokio::test]
async fn guard_sources_error_body_not_echoed() {
    let fx = Fixture::load("sources-a2-markers", FILE_HOST);
    let s = Scene::new("boom", &fx.files, &host_on(FILE_HOST));
    let argv = ["--api-sources", "--api-includes", "-v", "--debug", "--json"];
    let r = run(
        &s,
        fx.served,
        Opts {
            argv: &argv,
            ..Opts::default()
        },
    )
    .await;
    let want = "include teama/ci-lib:boom.yml could not be read (HTTP 500)";
    assert!(r.stderr().contains(want), "{}", r.stderr());
    assert!(r.stdout().contains(want), "{}", r.stdout());
    for (name, text) in sinks(&r) {
        assert!(!secret(&text), "{name} holds a marker:\n{text}");
    }
}

/// Every string of a JSON value.
fn strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// VD62, D475, D650 (T24): a passed-over `sources` entry's note or warning
/// names the entry's key as the config writes it, never the spelling of the
/// followed want (`project: TEAMA/LIB` of a followed file, matched by the
/// global key `teamA/lib`): on stderr and in JSON; both for a URL whose host
/// is not allowed and for a local path that is no checkout.
#[tokio::test]
async fn guard_sources_note_no_followed_spelling() {
    let run_file = "include:\n  - project: teama/ci-lib\n    file: spelled.yml\n\
                    app:\n  image: registry.example.com/app:$T\n";
    let spelled = "include:\n  - project: TEAMA/LIB\n    file: x.yml\n";
    let repo = "version = 1\n[plugins.gitlab-ci]\n\
                gitlab-hosts = [\"gitlab.example.com\", \"evil.example.com\"]\n\
                [plugins.gitlab-ci.sources]\n\
                \"teama/ci-lib\" = \"https://gitlab.example.com/teama/ci-lib\"\n";
    let files = vec![
        (".gitlab-ci.yml".to_string(), run_file.to_string()),
        (".pin-toolkit.toml".to_string(), repo.to_string()),
    ];
    let served = vec![(
        FILE_HOST.to_string(),
        "teama/ci-lib".to_string(),
        "spelled.yml".to_string(),
        spelled.to_string(),
    )];
    let cases = [
        (
            "https://evil.example.com/teama/lib",
            "note: sources entry teamA/lib (global config) is not used \
             (remote reads to evil.example.com are not allowed)",
        ),
        (
            "some/local",
            "warning: sources entry teamA/lib (global config): not a checkout of teamA/lib",
        ),
    ];
    for (value, said) in cases {
        let global = format!(
            "{}[hosts.\"evil.example.com\"]\nkind = \"gitlab\"\n\
             [plugins.gitlab-ci.sources]\n\"teamA/lib\" = \"{value}\"\n",
            host_on(FILE_HOST)
        );
        for mode in [&["-v"][..], &["--json", "-v"]] {
            let s = Scene::new("spelling", &files, &global);
            let mut argv = vec!["--api-sources", "--api-includes"];
            argv.extend(mode);
            let r = run(
                &s,
                served.clone(),
                Opts {
                    argv: &argv,
                    ..Opts::default()
                },
            )
            .await;
            let what = format!("{value} {mode:?}");
            assert_no_marker(&r.run);
            // The followed file was read, and its nested want reached the entry.
            assert_eq!(r.files_api().len(), 2, "{what}: {:?}", r.seen);
            assert_eq!(
                lines_with(r.stderr(), "sources entry"),
                [format!("pin-toolkit: {said}")],
                "{what}: {}",
                r.stderr()
            );
            if mode.contains(&"--json") {
                let json: serde_json::Value = serde_json::from_str(r.stdout()).unwrap();
                let mut all = Vec::new();
                strings(&json, &mut all);
                let of_entry =
                    |t: &&String| t.contains("is not used") || t.contains("not a checkout");
                let notes: Vec<_> = all.iter().filter(of_entry).collect();
                assert!(
                    notes.iter().all(|t| !t.contains("TEAMA")),
                    "{what}: {notes:?}"
                );
            }
        }
    }
}

/// §D 7, rev. 2 L8 (T24): a nested `local:` of a URL-read file is labelled
/// with the **URL** project (`teama/ci-lib:ci/inner.yml`, the origin is the
/// address read), never with the include host or a path of the primary: in
/// the row, the note and the JSON, with and without `--api-includes`; the
/// label is config text and holds no marker.
#[tokio::test]
async fn guard_sources_nested_local_label() {
    let fx = Fixture::load("sources-a2-markers", FILE_HOST);
    let label = regex::Regex::new(r"([^\s(\\\x22]+):ci/inner\.yml").unwrap();
    for includes in [false, true] {
        for mode in [&["-v"][..], &["--json", "-v"]] {
            let s = Scene::new("label", &fx.files, &host_on(FILE_HOST));
            let mut argv = vec!["--api-sources"];
            argv.extend(includes.then_some("--api-includes"));
            argv.extend(mode);
            let r = run(
                &s,
                fx.served.clone(),
                Opts {
                    argv: &argv,
                    ..Opts::default()
                },
            )
            .await;
            let what = format!("{argv:?}");
            assert_no_marker(&r.run);
            let inner = "/projects/teama%2Fci-lib/repository/files/ci%2Finner.yml/raw";
            let reads = r
                .gitlab(FILE_HOST)
                .into_iter()
                .filter(|q| q.line.ends_with(inner));
            assert_eq!(reads.count(), 1, "{what}: {:?}", r.seen);
            assert!(r.gitlab(PRIMARY).is_empty(), "{what}: {:?}", r.seen);
            let all = format!("{}{}", r.stdout(), r.stderr());
            let labels: Vec<&str> = label
                .captures_iter(&all)
                .map(|c| c.get(1).unwrap().as_str())
                .collect();
            assert!(!labels.is_empty(), "{what}: {all}");
            assert!(
                labels.iter().all(|l| *l == "teama/ci-lib"),
                "{what}: {labels:?}"
            );
            assert!(!all.contains(PRIMARY), "{what}: {all}");
            let want = "text from teama/ci-lib:ci/inner.yml would be sent to evil.example.com";
            assert!(all.contains(want), "{what}: {all}");
        }
    }
}

// ---------------------------------------------------------------------------
// T25: credentials per host (D31, D37, D45, D547; VD59)
// ---------------------------------------------------------------------------

/// The URL host of the credential scenes: a non-primary host with its own
/// bound token; the primary has another.
const MIRROR: &str = "mirror.example.com";
const PRIMARY_TOKEN: &str = "tok-primary-AAA";
const MIRROR_TOKEN: &str = "tok-mirror-BBB";
const JOB_TOKEN: &str = "tok-job-CCC";

/// The run file: `teama/ci-lib` through its entry, `teama/plain` through
/// the primary (no entry).
const CREDS_APP: &str = "include:
  - project: teama/ci-lib
    ref: v1.0
    file: templates/lib.yml
  - project: teama/plain
    file: p.yml
app:
  image: registry.example.com/teama/app:$A.$B.$C
";

/// The files of the credential scenes: the lib and its nested file on
/// `url_host`, the plain include on the primary.
fn creds_served(url_host: &str) -> Vec<Served> {
    let file = |h: &str, p: &str, f: &str, t: &str| {
        (h.to_string(), p.to_string(), f.to_string(), t.to_string())
    };
    vec![
        file(
            url_host,
            "teama/ci-lib",
            "templates/lib.yml",
            "include:\n  - project: teama/shared\n    file: x.yml\nvariables:\n  A: \"1\"\n",
        ),
        file(
            url_host,
            "teama/shared",
            "x.yml",
            "variables:\n  B: \"2\"\n",
        ),
        file(PRIMARY, "teama/plain", "p.yml", "variables:\n  C: \"3\"\n"),
    ]
}

/// The scene: `teama/ci-lib` mapped to `url_host`; the global config lets
/// the primary and `url_host` be read, `url_host` bound to `MIRROR_TOKEN`
/// (`token_env`, if any).
fn creds_scene(name: &str, url_host: &str, token_env: bool) -> Scene {
    let repo = format!(
        "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{url_host}\"]\n\
         [plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://{url_host}/teama/ci-lib\"\n"
    );
    let files = vec![
        (".gitlab-ci.yml".to_string(), CREDS_APP.to_string()),
        (".pin-toolkit.toml".to_string(), repo),
    ];
    let mut global = host_on(PRIMARY);
    if url_host != PRIMARY {
        global += &host_on(url_host);
        if token_env {
            global += "token-env = \"MIRROR_TOKEN\"\n";
        }
    }
    Scene::new(name, &files, &global)
}

/// Every Files API read as (host, `PRIVATE-TOKEN`, `JOB-TOKEN`), sorted
/// (`gitlab.other.example` before `mirror.example.com`).
fn reads(r: &Ran) -> Vec<(String, Option<String>, Option<String>)> {
    let mut v: Vec<_> = (r.files_api().into_iter())
        .map(|q| {
            let host = q
                .line
                .split(" /gl/")
                .nth(1)
                .and_then(|t| t.split('/').next());
            (
                host.unwrap_or_default().to_string(),
                q.private.clone(),
                q.job.clone(),
            )
        })
        .collect();
    v.sort();
    v
}

/// No token value reaches stdout, stderr, a written file or a request line.
fn assert_no_token(what: &str, r: &Ran, tokens: &[&str]) {
    for (name, text) in sinks(r) {
        for t in tokens {
            assert!(!text.contains(t), "{what}: {t} in {name}:\n{text}");
        }
    }
}

const CREDS_ARGV: [&str; 5] = [
    "-v",
    "--debug",
    "--check",
    "--api-sources",
    "--api-includes",
];

/// D547, S5: with the primary's `GITLAB_TOKEN` and a token bound to the URL
/// host, the URL host's reads (the lib and its nested file) carry the URL
/// host's token and the primary's include its own: a token bound to the
/// include host is never sent to the URL host, nor the URL host's to the
/// primary.
#[tokio::test]
async fn sources_token_bound_to_url_host_only() {
    let s = creds_scene("tok-bound", MIRROR, true);
    let vars = [
        ("GITLAB_TOKEN", PRIMARY_TOKEN),
        ("MIRROR_TOKEN", MIRROR_TOKEN),
    ];
    let o = Opts {
        argv: &CREDS_ARGV,
        vars: &vars,
        ..Opts::default()
    };
    let r = run(&s, creds_served(MIRROR), o).await;
    assert_no_marker(&r.run);
    let (m, p) = (MIRROR.to_string(), PRIMARY.to_string());
    let (mt, pt) = (
        Some(MIRROR_TOKEN.to_string()),
        Some(PRIMARY_TOKEN.to_string()),
    );
    assert_eq!(
        reads(&r),
        [(p, pt, None), (m.clone(), mt.clone(), None), (m, mt, None)],
        "{:?}",
        r.seen
    );
    assert_no_token("bound", &r, &[PRIMARY_TOKEN, MIRROR_TOKEN]);
    // The same, the mirror unbound: its reads are anonymous, the primary's
    // token does not follow the URL.
    let s = creds_scene("tok-unbound", MIRROR, false);
    let o = Opts {
        argv: &CREDS_ARGV,
        vars: &vars[..1],
        ..Opts::default()
    };
    let r = run(&s, creds_served(MIRROR), o).await;
    let anon = |h: &str| (h.to_string(), None, None);
    let pt = Some(PRIMARY_TOKEN.to_string());
    let got = reads(&r);
    assert_eq!(
        got,
        [(PRIMARY.to_string(), pt, None), anon(MIRROR), anon(MIRROR)],
        "{:?}",
        r.seen
    );
    assert_no_token("unbound", &r, &[PRIMARY_TOKEN]);
}

/// D31, D547: `GITLAB_TOKEN` is the primary host's: through an entry whose
/// URL host is the primary it is sent; through one whose URL host is
/// another host it is not (no binding, no token).
#[tokio::test]
async fn sources_gitlab_token_primary_only() {
    let vars = [("GITLAB_TOKEN", PRIMARY_TOKEN)];
    let o = || Opts {
        argv: &CREDS_ARGV,
        vars: &vars,
        ..Opts::default()
    };
    let s = creds_scene("tok-prim-url", PRIMARY, false);
    let r = run(&s, creds_served(PRIMARY), o()).await;
    let pt = Some(PRIMARY_TOKEN.to_string());
    let want = (PRIMARY.to_string(), pt, None);
    assert_eq!(
        reads(&r),
        [want.clone(), want.clone(), want],
        "{:?}",
        r.seen
    );
    assert_no_token("primary url", &r, &[PRIMARY_TOKEN]);
    let s = creds_scene("tok-other-url", MIRROR, false);
    let r = run(&s, creds_served(MIRROR), o()).await;
    for (host, private, job) in reads(&r) {
        assert_eq!(private.is_some(), host == PRIMARY, "{host}: {:?}", r.seen);
        assert_eq!(job, None, "{host}");
    }
    assert_no_token("other url", &r, &[PRIMARY_TOKEN]);
}

/// D37, D45: `CI_JOB_TOKEN` (`JOB-TOKEN`) is sent only to the CI host: a
/// URL host that is the CI host gets it, any other URL host gets none.
#[tokio::test]
async fn sources_job_token_ci_host_only() {
    let at = |ci: &str| -> [(&str, String); 2] {
        [
            ("CI_JOB_TOKEN", JOB_TOKEN.to_string()),
            ("CI_SERVER_HOST", ci.to_string()),
        ]
    };
    for (ci, to_mirror) in [(MIRROR, true), ("ci.other.example", false)] {
        let pairs = at(ci);
        let vars: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let s = creds_scene("tok-job", MIRROR, false);
        let o = Opts {
            argv: &CREDS_ARGV,
            vars: &vars,
            ..Opts::default()
        };
        let r = run(&s, creds_served(MIRROR), o).await;
        let got = reads(&r);
        assert_eq!(got.len(), 3, "{ci}: {:?}", r.seen);
        for (host, private, job) in got {
            let want = (host == MIRROR && to_mirror).then(|| JOB_TOKEN.to_string());
            assert_eq!(job, want, "{ci}: {host}: {:?}", r.seen);
            assert_eq!(private, None, "{ci}: {host}");
        }
        assert_no_token(ci, &r, &[JOB_TOKEN]);
    }
}

/// D453: a 401 from a URL host without a binding carries the hint that
/// names the global config (`bind it in <path>`), not the URL; the warning
/// holds neither the URL host nor a token.
#[tokio::test]
async fn sources_anonymous_hint() {
    let s = creds_scene("tok-hint", MIRROR, false);
    let vars = [("GITLAB_TOKEN", PRIMARY_TOKEN)];
    let o = Opts {
        argv: &CREDS_ARGV,
        vars: &vars,
        need_token: &[MIRROR],
        ..Opts::default()
    };
    let r = run(&s, creds_served(MIRROR), o).await;
    let config = s
        .dir
        .join("xdg/pin-toolkit/config.toml")
        .display()
        .to_string();
    let warn = format!(
        "pin-toolkit: warning: include teama/ci-lib@v1.0:templates/lib.yml could not be read (HTTP 401; bind it in {config})"
    );
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [warn],
        "{}",
        r.stderr()
    );
    let seen = r.gitlab(MIRROR);
    assert_eq!(seen.len(), 1, "{:?}", r.seen);
    assert_eq!(
        (seen[0].private.as_deref(), seen[0].job.as_deref()),
        (None, None)
    );
    let hint = lines_with(r.stderr(), "bind it in");
    assert!(hint.iter().all(|l| !l.contains(MIRROR)), "{hint:?}");
    assert_no_token("hint", &r, &[PRIMARY_TOKEN]);
}

// ---------------------------------------------------------------------------
// T26: redirects (PD71, VD76, D474 rev. 2, row 91)
// ---------------------------------------------------------------------------

/// The run file of the redirect scenes: its variable comes from the lib.
const MOVED_APP: &str = "include:
  - project: teama/ci-lib
    ref: v1.0
    file: templates/lib.yml
app:
  image: registry.example.com/teama/app:$A
";

/// The `moved` scene: `teama/ci-lib` mapped to `MIRROR`, whose reads answer
/// `301` (to `moved.example.com`); the primary may or may not serve the lib.
fn moved_scene(name: &str) -> Scene {
    let repo = format!(
        "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{MIRROR}\"]\n\
         [plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://{MIRROR}/teama/ci-lib\"\n"
    );
    let files = vec![
        (".gitlab-ci.yml".to_string(), MOVED_APP.to_string()),
        (".pin-toolkit.toml".to_string(), repo),
    ];
    Scene::new(name, &files, &(host_on(PRIMARY) + &host_on(MIRROR)))
}

/// The lib on `host` (the primary: the include host that decides).
fn lib_on(host: &str) -> Vec<Served> {
    let text = "variables:\n  A: \"1\"\n";
    let lib = (host.to_string(), "teama/ci-lib".to_string());
    vec![(
        lib.0,
        lib.1,
        "templates/lib.yml".to_string(),
        text.to_string(),
    )]
}

/// The URL host's read: its 301 passes the entry over (row 91's
/// `project moved`), no redirect is followed (the target host gets no
/// request, and no output names it) and the include goes to the next
/// source: with `--api-includes` the include host is asked, once, and
/// decides; without it row 82's note and no second request.
#[tokio::test]
async fn sources_url_301_project_moved() {
    let moved = [(MIRROR, "teama/ci-lib")];
    let note = "pin-toolkit: note: sources entry teama/ci-lib (repository config) is not used (project moved)";
    let row82 = "include teama/ci-lib@v1.0:templates/lib.yml is not read (no local copy; api-includes = false)";
    let url_read = format!(
        "GET /gl/{MIRROR}/projects/teama%2Fci-lib/repository/files/templates%2Flib.yml/raw"
    );
    let own_read = format!(
        "GET /gl/{PRIMARY}/projects/teama%2Fci-lib/repository/files/templates%2Flib.yml/raw"
    );
    // (the lib is served by the include host, whether it is asked or not)
    for (includes, served, reads) in [
        (false, lib_on(PRIMARY), vec![url_read.clone()]),
        (
            true,
            lib_on(PRIMARY),
            vec![own_read.clone(), url_read.clone()],
        ),
        (true, vec![], vec![own_read.clone(), url_read.clone()]),
    ] {
        let s = moved_scene("301");
        let mut argv = vec!["-v", "--debug", "--check", "--api-sources"];
        argv.extend(includes.then_some("--api-includes"));
        let o = Opts {
            argv: &argv,
            moved: &moved,
            ..Opts::default()
        };
        let decides = served.is_empty();
        let r = run(&s, served, o).await;
        let what = format!("includes={includes} decides={decides}");
        assert_no_marker(&r.run);
        let mut got: Vec<String> = r.files_api().iter().map(|q| q.line.clone()).collect();
        got.sort();
        let mut want = reads.clone();
        want.sort();
        assert_eq!(got, want, "{what}: {:?}", r.seen);
        // The redirect target is never asked, never printed.
        assert!(
            r.gitlab("moved.example.com").is_empty(),
            "{what}: {:?}",
            r.seen
        );
        for (name, text) in sinks(&r) {
            assert!(
                !text.contains("moved.example.com"),
                "{what}: {name}:\n{text}"
            );
        }
        assert_eq!(
            lines_with(r.stderr(), "sources entry"),
            [note],
            "{what}: {}",
            r.stderr()
        );
        let redirected = lines_with(r.stderr(), "-> 301");
        assert_eq!(redirected.len(), 1, "{what}: {}", r.stderr());
        let warnings = lines_with(r.stderr(), "warning: ");
        if !includes {
            // Row 82's note, no warning, no second request.
            assert!(r.stderr().contains(row82), "{what}: {}", r.stderr());
            assert_eq!(warnings, Vec::<String>::new(), "{what}");
        } else if decides {
            // The include host decides: its 404 is the include's warning.
            assert_eq!(warnings.len(), 1, "{what}: {}", r.stderr());
            assert!(
                warnings[0]
                    .contains("teama/ci-lib@v1.0:templates/lib.yml could not be read (HTTP 404"),
                "{what}: {warnings:?}"
            );
        } else {
            // The include host serves the lib: it is read, nothing to warn.
            assert_eq!(warnings, Vec::<String>::new(), "{what}: {}", r.stderr());
            assert!(!r.stderr().contains("could not be read"), "{what}");
            let read = "$A is defined in teama/ci-lib@v1.0:templates/lib.yml, an external include (read only)";
            assert!(r.stdout().contains(read), "{what}: {}", r.stdout());
        }
    }
}

//! V1e1b.T31–T33 (`docs/plans/v1e1b-sources-urls.md` §G.1, §G.2; S10, S12,
//! D478, D484, D560, D568, D570, VD45, VD54): a `sources` URL read through
//! step 7 (pin, update, re-pin) and the limits at the binary. One wiremock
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
use support::{Run, Scratch, assert_no_marker, ceiling, group, origin, write};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The GitLab hosts the stub serves (`/gl/{host}`).
const GITLAB_HOSTS: [&str; 3] = [
    "gitlab.example.com",
    "gitlab.other.example",
    "evil.example.com",
];

/// The registry hosts the stub serves (`/h/{host}`).
const REGISTRY_HOSTS: [&str; 2] = ["registry.example.com", "example.com"];

/// The run's primary GitLab host (`PIN_TOOLKIT_GITLAB_HOST`): the server the
/// run's own includes are read from.
const PRIMARY: &str = "gitlab.other.example";
/// The `sources` URL host of `teama/ci-lib` (its file host).
const FILE_HOST: &str = "gitlab.example.com";

/// The marker rides in a value no lookup sends (§G.1b).
const UNUSED: &str = "variables:\n  UNUSED: \"glpat-secret::never-sent\"\n";

const APP: &str = include_str!("fixtures/sources-a4-ref/.gitlab-ci.yml");
const REPO: &str = include_str!("fixtures/sources-a4-ref/.pin-toolkit.toml");
const LIB: &str = include_str!("fixtures/sources-a4-ref/gitlab/teama/ci-lib/templates/lib.yml");
const X: &str = include_str!("fixtures/sources-a4-ref/gitlab/teama/shared/x.yml");

/// A followed file the stub serves.
#[derive(Clone)]
struct Served {
    host: String,
    project: String,
    file: String,
    text: String,
}

fn serve(host: &str, project: &str, file: &str, text: &str) -> Served {
    Served {
        host: host.into(),
        project: project.into(),
        file: file.into(),
        text: text.into(),
    }
}

/// The served files of the fixture: the lib on the file host only; `x.yml`
/// on every GitLab host, so a request to a wrong host would be answered.
fn served() -> Vec<Served> {
    let mut v = vec![serve(FILE_HOST, "teama/ci-lib", "templates/lib.yml", LIB)];
    for host in GITLAB_HOSTS {
        v.push(serve(host, "teama/shared", "x.yml", X));
    }
    v
}

/// A 40-hex commit derived from `seed` (the tag lookups' answer).
fn hex40(seed: &str) -> String {
    let d = manifest_digest(seed.as_bytes());
    d.strip_prefix("sha256:").unwrap()[..40].to_string()
}

/// The stub: registries answer a digest per manifest; GitLab answers a
/// served file, a tag's commit, a project's tag list (`--update`: v1.1,
/// v1.0) and 404 for everything else.
struct Stub(Vec<Served>);

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        if let Some(rest) = path.strip_prefix("/h/") {
            if rest.ends_with("/tags/list") {
                let list = serde_json::json!({ "name": "teama/app", "tags": ["1.0"] });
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
        if let Some(project) = rest.strip_suffix("/repository/tags") {
            let project = project.replace("%2F", "/");
            let tag = |t: &str| {
                let commit = hex40(&format!("{project}@{t}"));
                serde_json::json!({ "name": t, "commit": { "id": commit } })
            };
            return ResponseTemplate::new(200).set_body_json(vec![tag("v1.1"), tag("v1.0")]);
        }
        if let Some((project, tag)) = rest.split_once("/repository/tags/") {
            let commit = hex40(&format!("{}@{tag}", project.replace("%2F", "/")));
            let body = serde_json::json!({ "commit": { "id": commit } });
            return ResponseTemplate::new(200).set_body_json(body);
        }
        let file = rest
            .strip_suffix("/raw")
            .and_then(|r| r.split_once("/repository/files/"))
            .and_then(|(project, file)| {
                let (project, file) = (project.replace("%2F", "/"), file.replace("%2F", "/"));
                (self.0.iter()).find(|s| s.host == host && s.project == project && s.file == file)
            });
        match file {
            Some(s) => ResponseTemplate::new(200).set_body_string(s.text.clone()),
            None => ResponseTemplate::new(404),
        }
    }
}

/// A scene: a scratch folder holding the project `app` and the global
/// config (`xdg`), the state (`state`) and HOME (`home`).
struct Scene {
    dir: Scratch,
}

impl Scene {
    fn app(&self) -> std::path::PathBuf {
        self.dir.join("app")
    }

    /// A project `app` with `ci` as its run file, `repo` as its
    /// `.pin-toolkit.toml` and `global` as the global config; the origin is
    /// the primary's.
    fn new(name: &str, ci: &str, repo: &str, global: &str) -> Self {
        let s = Self {
            dir: Scratch(group(&format!("sources-post-{name}"))),
        };
        write(&s.app(), ".gitlab-ci.yml", ci);
        write(&s.app(), ".pin-toolkit.toml", repo);
        std::fs::create_dir_all(s.app().join(".git")).unwrap();
        origin(&s.app(), &format!("https://{PRIMARY}/group/app.git"));
        write(
            &s.dir,
            "xdg/pin-toolkit/config.toml",
            &format!("version = 1\n{global}"),
        );
        s
    }

    /// The fixture's scene: `ci` as the run file, the repository `sources`
    /// entry for `teama/ci-lib`, the file host allowed.
    fn url(name: &str, ci: &str) -> Self {
        Self::new(name, ci, REPO, &host_on(FILE_HOST))
    }
}

/// One request the stub saw.
#[derive(Clone, Debug)]
struct Seen {
    /// `METHOD path` (query left out).
    line: String,
    /// `path?query`.
    full: String,
}

/// A run and every request the stub saw.
struct Ran {
    run: Run,
    seen: Vec<Seen>,
}

impl Ran {
    /// The sorted `METHOD path?query` lines of every request.
    fn log(&self) -> Vec<String> {
        let mut v: Vec<String> = (self.seen.iter()).map(|s| s.full.clone()).collect();
        v.sort();
        v
    }

    /// The sorted Files API reads sent to GitLab host `host` (query left out).
    fn files_api(&self, host: &str) -> Vec<String> {
        let at = format!(" /gl/{host}/");
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| s.line.contains(&at) && s.line.contains("/repository/files/"))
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

    /// The run file after the run.
    fn ci(&self) -> &str {
        &self.run.files["app/.gitlab-ci.yml"]
    }
}

/// Runs `pin-toolkit {argv}` in the scene's `app` against the stub, with
/// HOME and the XDG dirs in the scene and the primary from the env; asserts
/// no marker.
async fn run(s: &Scene, served: Vec<Served>, argv: &[&str]) -> Ran {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(Stub(served))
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
    env.insert("PIN_TOOLKIT_GITLAB_HOST".into(), PRIMARY.into());
    let mut args = vec!["pin-toolkit".into()];
    args.extend(argv.iter().map(std::ffi::OsString::from));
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
            full: match r.url.query() {
                Some(q) => format!("{} {}?{q}", r.method, r.url.path()),
                None => format!("{} {}", r.method, r.url.path()),
            },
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

/// The GitLab host block that lets the global config read from `host`.
fn host_on(host: &str) -> String {
    format!("[hosts.\"{host}\"]\nkind = \"gitlab\"\nremote-reads = true\n")
}

/// The Files API read of `project` / `file` (both as in the request path)
/// on GitLab host `host`.
fn read_of(host: &str, project: &str, file: &str) -> String {
    format!(
        "GET /gl/{host}/projects/{}/repository/files/{}/raw",
        project.replace('/', "%2F"),
        file.replace('/', "%2F")
    )
}

/// The lib's own read on the file host, and `x.yml` (nested) on it too.
fn lib_read() -> String {
    read_of(FILE_HOST, "teama/ci-lib", "templates/lib.yml")
}

fn x_read() -> String {
    read_of(FILE_HOST, "teama/shared", "x.yml")
}

const BOTH: [&str; 3] = ["-v", "--api-sources", "--api-includes"];

// ---------------------------------------------------------------------------
// T31: a pin through a URL (D560, D484)
// ---------------------------------------------------------------------------

/// The commit `ref` of `teama/ci-lib` resolves to (the stub's answer).
fn lib_commit(tag: &str) -> String {
    hex40(&format!("teama/ci-lib@{tag}"))
}

/// The registry digest the stub answers for the run's image.
fn image_digest() -> String {
    manifest_digest(b"registry.example.com/v2/teama/app/manifests/1.0")
}

/// The run file's pinned image row at `line` (`$var` used at line `used`).
fn image_pinned(line: usize, var: &str, used: usize) -> String {
    format!(
        ".gitlab-ci.yml:{line}  gitlab-ci:image  pinned  1.0 -> 1.0@{}  # \
         registry.example.com/teama/app:1.0  (${var} used at .gitlab-ci.yml:{used})",
        image_digest()
    )
}

/// D560, D484, S12: a `project: teama/ci-lib, ref: v1.0` include read
/// through its `sources` URL is pinned `ref: <sha>  # v1.0` and the post-check
/// (step 7) finds it read: the run file's `extends: .lib` (defined in the
/// URL's file and in the `teama/shared` file it names) and the image resolve
/// and are pinned. Step 7 makes no request: the request log of the writing
/// run equals that of the same run with `--check` (which ends after step 2b
/// and the lookups), the Files API reads are the lib at `v1.0` and the
/// nested `x.yml` at `HEAD`, both on the file host and none at the commit.
#[tokio::test]
async fn sources_pin_aliases_url_read() {
    let argv: Vec<&str> = BOTH.iter().copied().chain(["--check"]).collect();
    let checked = run(&Scene::url("pin-check", APP), served(), &argv).await;
    let s = Scene::url("pin-write", APP);
    let r = run(&s, served(), &BOTH).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    let sha = lib_commit("v1.0");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  pinned  v1.0 -> {sha}  # v1.0");
    let out = r.stdout();
    assert!(out.starts_with(&include), "{out}");
    assert!(out.contains(&image_pinned(6, "SHARED_TAG", 9)), "{out}");
    assert!(!r.run.out.stderr.contains("internal:"), "{}", r.stderr());
    assert_eq!(lines_with(r.stderr(), "warning: "), Vec::<String>::new());
    let want = format!(
        "include:\n  - project: teama/ci-lib\n    ref: {sha}  # v1.0\n    file: templates/lib.yml\n"
    );
    assert!(r.ci().starts_with(&want), "{}", r.ci());
    assert!(r.ci().contains("  extends: .lib\n"), "{}", r.ci());
    // Step 7 asks nothing: the writing run's log is the checking run's.
    assert_eq!(checked.ci(), APP, "--check writes nothing");
    assert_eq!(r.log(), checked.log());
    // The reads: the URL's file at its ref, the nested one on the file host.
    let reads = [
        format!("{}?ref=v1.0", lib_read()),
        format!("{}?ref=HEAD", x_read()),
    ];
    let files: Vec<String> = r
        .log()
        .into_iter()
        .filter(|l| l.contains("/files/"))
        .collect();
    assert_eq!(files, reads, "{:?}", r.log());
    assert_eq!(r.all_files_api(), [lib_read(), x_read()]);
    assert_eq!(r.files_api(FILE_HOST), [lib_read(), x_read()]);
    assert!(
        !files.iter().any(|l| l.contains(&sha)),
        "no read at the commit"
    );
}

// ---------------------------------------------------------------------------
// T32: update and re-pin through a URL (D568, D570)
// ---------------------------------------------------------------------------

/// The run file's image row of the update / re-pin runs: `extends: .lib`
/// read the old include's file, so its group is skipped (D568, D570).
fn image_row(r: &Ran) -> Vec<&str> {
    (r.stdout().lines())
        .filter(|l| l.contains("gitlab-ci:image"))
        .collect()
}

/// D568: `--update` moves the include `v1.0` → `v1.1`, a version this run
/// never read (the URL read was of `v1.0`). The include's update is
/// written; the image use whose `extends: .lib` read `v1.0`'s file is
/// skipped naming the update, never pinned from the old text, never
/// `internal: …`; no request for `v1.1`'s file (the Files API reads are
/// those of `v1.0` and the nested `x.yml`, on the file host).
#[tokio::test]
async fn sources_update_skips_old_read() {
    let s = Scene::url("update", APP);
    let argv = ["-v", "--update", "--api-sources", "--api-includes"];
    let r = run(&s, served(), &argv).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    let sha = lib_commit("v1.1");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  updated  v1.0 -> {sha}");
    let why = "skipped (include teama/ci-lib@v1.0:templates/lib.yml is updated to v1.1, which was \
               not read in this run; run again)";
    let out = r.stdout();
    assert!(out.contains(&include), "{out}");
    let image = image_row(&r);
    assert_eq!(image.len(), 1, "{out}");
    assert!(image[0].contains(why), "{out}");
    assert!(!out.contains("internal:") && !r.stderr().contains("internal:"));
    let written = r.ci();
    assert!(
        written.contains(&format!("ref: {sha}  # v1.1")),
        "{written}"
    );
    assert!(written.contains("SHARED_TAG: \"1.0\"\n"), "{written}");
    assert_eq!(r.all_files_api(), [lib_read(), x_read()], "{:?}", r.log());
    let files: Vec<String> = r
        .log()
        .into_iter()
        .filter(|l| l.contains("/files/"))
        .collect();
    assert_eq!(
        files,
        [
            format!("{}?ref=v1.0", lib_read()),
            format!("{}?ref=HEAD", x_read())
        ]
    );
    assert!(
        !r.log().iter().any(|l| l.contains("ref=v1.1")),
        "{:?}",
        r.log()
    );
}

/// D570: the include already is a commit whose tag moved (`ref: <old>
/// # v1.0`, `moved-tags.floating = quiet`): the re-pin to the tag's new
/// commit is written without `--update`, the image use that read the old
/// commit's file is skipped naming the re-pin, never pinned from the old
/// text; the only read of the lib is at the old commit.
#[tokio::test]
async fn sources_repin_skips_old_read() {
    let old = lib_commit("old");
    let ci = APP.replace("ref: v1.0", &format!("ref: {old}  # v1.0"));
    assert_ne!(ci, APP);
    let s = Scene::url("repin", &ci);
    let r = run(&s, served(), &BOTH).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    let new = lib_commit("v1.0");
    let include = format!(".gitlab-ci.yml:3  gitlab-ci:include  pinned  {old} -> {new}");
    let why = format!(
        "skipped (include teama/ci-lib@{old}:templates/lib.yml is re-pinned to {}, which was not \
         read in this run; run again)",
        &new[..12]
    );
    let out = r.stdout();
    assert!(out.contains(&include), "{out}");
    let image = image_row(&r);
    assert_eq!(image.len(), 1, "{out}");
    assert!(image[0].contains(&why), "{out}");
    assert!(!out.contains("internal:") && !r.stderr().contains("internal:"));
    let written = r.ci();
    assert!(
        written.contains(&format!("ref: {new}  # v1.0")),
        "{written}"
    );
    assert!(written.contains("SHARED_TAG: \"1.0\"\n"), "{written}");
    let files: Vec<String> = r
        .log()
        .into_iter()
        .filter(|l| l.contains("/files/"))
        .collect();
    assert_eq!(
        files,
        [
            format!("{}?ref={old}", lib_read()),
            format!("{}?ref=HEAD", x_read())
        ]
    );
    assert!(!r.log().iter().any(|l| l.contains(&format!("ref={new}"))));
}

// ---------------------------------------------------------------------------
// T33: limits at the binary (D478, VD45, VD54, S10)
// ---------------------------------------------------------------------------

/// The followed body of a leaf file `name`.
fn leaf(name: &str) -> String {
    format!(
        "{UNUSED}job-{}:\n  script:\n    - echo {name}\n",
        name.trim_end_matches(".yml")
    )
}

/// `f001.yml`, … : the file of include `i` (1-based).
fn nth(i: usize) -> String {
    format!("f{i:03}.yml")
}

/// The run file with `includes` (the text of its `include:` entries).
fn ci_with(includes: &str) -> String {
    format!(
        "include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: registry.example.com/teama/app:$TAG\n"
    )
}

/// VD45, D478, S10: 160 includes, the odd ones `teama/ci-lib` (a `sources`
/// URL, read on the file host), the even ones `teamb/lib` (read on the
/// primary): both routes draw on one budget of 150 Files API requests, the
/// first 150 in include order are read (75 per host), and one warning names
/// the first of the ten left, the 151st (a budget per route would read all
/// 160 and warn of none).
#[tokio::test(flavor = "multi_thread")]
async fn sources_limit_shared() {
    let (mut includes, mut files) = (String::new(), Vec::new());
    for i in 1..=160 {
        let (host, project) = match i % 2 {
            1 => (FILE_HOST, "teama/ci-lib"),
            _ => (PRIMARY, "teamb/lib"),
        };
        includes.push_str(&format!("  - project: {project}\n    file: {}\n", nth(i)));
        files.push(serve(host, project, &nth(i), &leaf(&nth(i))));
    }
    let s = Scene::url("limit-shared", &ci_with(&includes));
    let r = run(&s, files, &BOTH).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    assert_eq!(r.all_files_api().len(), 150, "{}", r.all_files_api().len());
    assert_eq!(r.files_api(FILE_HOST).len(), 75);
    assert_eq!(r.files_api(PRIMARY).len(), 75);
    assert!(r.files_api("evil.example.com").is_empty());
    let read: Vec<String> = (1..=150)
        .map(|i| match i % 2 {
            1 => read_of(FILE_HOST, "teama/ci-lib", &nth(i)),
            _ => read_of(PRIMARY, "teamb/lib", &nth(i)),
        })
        .collect();
    let mut want = read;
    want.sort();
    assert_eq!(r.all_files_api(), want);
    let first = "teama/ci-lib:f151.yml";
    let summary = format!(
        "pin-toolkit: warning: include limit 150 reached: 10 include(s) not read, first {first}"
    );
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [summary],
        "{}",
        r.stderr()
    );
}

/// 1 MiB of flow text: `depth` sequences around `first` and `1`s (the
/// followed file that is past the path budget by itself, D558).
fn deep_flow(depth: usize, first: &str) -> String {
    let ones = "1,".repeat(((1 << 20) - 2 * depth - first.len() - 1) / 2);
    format!("{}{first},{ones}1{}", "[".repeat(depth), "]".repeat(depth))
}

/// VD54, D567: a file read through a `sources` URL whose key paths pass the
/// project's path budget by itself is `could not be read (too large)`: one
/// warning, one request for it, and the run goes on (exit 0).
#[tokio::test]
async fn sources_url_file_too_large() {
    let ci = ci_with("  - project: teama/ci-lib\n    file: deep.yml\n");
    let text = deep_flow(100, support::MARKER);
    let files = vec![serve(FILE_HOST, "teama/ci-lib", "deep.yml", &text)];
    let s = Scene::url("too-large", &ci);
    let r = run(&s, files, &BOTH).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    assert_eq!(
        r.all_files_api(),
        [read_of(FILE_HOST, "teama/ci-lib", "deep.yml")]
    );
    let warning =
        "pin-toolkit: warning: include teama/ci-lib:deep.yml could not be read (too large)";
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [warning],
        "{}",
        r.stderr()
    );
}

/// A followed file whose key paths take `items` of the path budget: `.x0`
/// nests 100 flow mappings around a sequence of `items` ones (≈ 0.96 % of
/// the budget per 1 000 items).
fn path_heavy(items: usize) -> String {
    format!(
        "{UNUSED}.x0:\n  script: [echo]\n  v: {}[{}1]{}\n",
        "{a: ".repeat(100),
        "1,".repeat(items - 1),
        "}".repeat(100)
    )
}

/// 62 500 items: ≈ 60 % of the path budget (256 MiB) in one file.
const SIXTY_PERCENT: usize = 62_500;

/// D478, rev. 2 L3: includes `project: teama/ci-lib` and `project:
/// TeamA/CI-Lib` (one `sources` entry, keys matched ASCII-case-insensitively)
/// name one URL address. The file takes ≈ 60 % of the path budget, so a
/// second charge would be `too large`: the address is one followed file,
/// one request, one charge, both includes resolve (the run file's `extends:
/// .x0` and its image are pinned) and nothing is `too large`. Control: the
/// same text at a second address (`g.yml`) is `too large`, so 60 % is what
/// the test says it is.
#[tokio::test]
async fn sources_two_keys_one_url_file() {
    let text = path_heavy(SIXTY_PERCENT);
    let big = serve(FILE_HOST, "teama/ci-lib", "big.yml", &text);
    let two = "  - project: teama/ci-lib\n    file: big.yml\n  - project: TeamA/CI-Lib\n    \
               file: big.yml\n";
    let ci = ci_with(two).replace("app:\n", "app:\n  extends: .x0\n");
    let s = Scene::url("two-keys", &ci);
    let r = run(&s, vec![big.clone()], &BOTH).await;
    assert_eq!(r.run.out.code, 0, "{}", r.stderr());
    assert_eq!(
        r.all_files_api(),
        [read_of(FILE_HOST, "teama/ci-lib", "big.yml")]
    );
    assert_eq!(lines_with(r.stderr(), "warning: "), Vec::<String>::new());
    assert!(!r.stderr().contains("too large"), "{}", r.stderr());
    assert!(!r.stdout().contains("too large"), "{}", r.stdout());
    assert!(
        r.stdout().contains(&image_pinned(7, "TAG", 10)),
        "{}",
        r.stdout()
    );
    // The control: a second address of the same weight does not fit.
    let g = serve(FILE_HOST, "teama/ci-lib", "g.yml", &text);
    let both = "  - project: teama/ci-lib\n    file: big.yml\n  - project: teama/ci-lib\n    \
                file: g.yml\n";
    let ci = ci_with(both).replace("app:\n", "app:\n  extends: .x0\n");
    let s = Scene::url("two-addresses", &ci);
    let r = run(&s, vec![big, g], &BOTH).await;
    let warning = "pin-toolkit: warning: include teama/ci-lib:g.yml could not be read (too large)";
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [warning],
        "{}",
        r.stderr()
    );
}

/// GOLD1 (R4, VD66) in a test body: the fixture's `sources` table with every
/// switch at its default changes nothing a keys-off run shows. `follow_base`'s
/// corpora run the keys-off view (`base_view`, D442) of a run with no
/// `sources` entry; here the same run, with and without the table, prints the
/// same stdout (`-v` and `--json`) and stderr and sends the same requests,
/// none of them a Files API read; the one difference is the note that names
/// the unused entry (`sources entry <key> (<layer> config) is not used
/// (api-sources = false)`, in `-v`).
#[tokio::test]
async fn sources_limit_default_is_base() {
    let bare: String = REPO.lines().take(3).map(|l| format!("{l}\n")).collect();
    assert!(!bare.contains("sources"), "{bare}");
    for format in ["-v", "--json"] {
        let with = Scene::url("gold1-with", APP);
        let with = run(&with, served(), &[format]).await;
        let without = Scene::new("gold1-without", APP, &bare, &host_on(FILE_HOST));
        let without = run(&without, served(), &[format]).await;
        assert_eq!(with.run.out.code, without.run.out.code, "{format}");
        assert_eq!(with.stdout(), without.stdout(), "{format}");
        let note = "pin-toolkit: note: sources entry teama/ci-lib (repository config) is not used \
                    (api-sources = false)\n";
        let seen = with.stderr().replace(note, "");
        assert_eq!(seen, without.stderr(), "{format}");
        assert_eq!(seen != with.stderr(), format == "-v", "{}", with.stderr());
        assert_eq!(with.log(), without.log(), "{format}");
        assert!(with.all_files_api().is_empty(), "{:?}", with.log());
        assert!(with.stdout().contains("not read"), "{}", with.stdout());
    }
}

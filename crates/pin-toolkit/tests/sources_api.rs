//! V1e1b.T16–T17 (`docs/plans/v1e1b-sources-urls.md` §G.1, §G.2; S47, VD66,
//! VD71, VD59): a `sources` URL read through the binary. One wiremock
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
const GITLAB_HOSTS: [&str; 5] = [
    "gitlab.com",
    "gitlab.example.com",
    "other.example.com",
    "gitlab.other.example",
    "evil.example.com",
];

/// The registry hosts the stub serves (`/h/{host}`).
const REGISTRY_HOSTS: [&str; 3] = ["registry.example.com", "evil.example.com", "example.com"];

/// The run's primary GitLab host (`PIN_TOOLKIT_GITLAB_HOST`): the server the
/// run's own includes are read from.
const PRIMARY: &str = "gitlab.other.example";
/// The `sources` URL host of `teama/ci-lib` (its file host).
const FILE_HOST: &str = "gitlab.example.com";

const APP: &str = include_str!("fixtures/sources-url/.gitlab-ci.yml");
const LIB: &str = include_str!("fixtures/sources-url/gitlab/teama/ci-lib/templates/lib.yml");
const X: &str = include_str!("fixtures/sources-url/gitlab/teama/shared/x.yml");

/// The component the followed lib names on another host (row 70, S47).
const NESTED: &str = "other.example.com/g/p/n@1.0";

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

/// A scene: a scratch folder holding the project `app` and the global
/// config (`xdg`), the state (`state`) and HOME (`home`).
struct Scene {
    dir: Scratch,
}

impl Scene {
    fn new(name: &str) -> Self {
        Self {
            dir: Scratch(group(&format!("sources-api-{name}"))),
        }
    }

    fn app(&self) -> std::path::PathBuf {
        self.dir.join("app")
    }

    /// The fixture `sources-url` with `repo` as its `.pin-toolkit.toml` and
    /// `global` as the global config; the origin is the primary's.
    fn url(name: &str, repo: &str, global: &str) -> Self {
        Self::with(name, APP, repo, global)
    }

    /// [`Scene::url`] with `app` as the run file.
    fn with(name: &str, app: &str, repo: &str, global: &str) -> Self {
        let s = Self::new(name);
        write(&s.app(), ".gitlab-ci.yml", app);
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
}

/// Extra env pairs and argv of a run.
#[derive(Default)]
struct Opts<'a> {
    argv: &'a [&'a str],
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

    /// Every Files API read the stub saw, whatever the host.
    fn all_files_api(&self) -> Vec<String> {
        let mut v: Vec<String> = (self.seen.iter())
            .filter(|s| s.line.contains("/repository/files/"))
            .map(|s| s.line.clone())
            .collect();
        v.sort();
        v
    }

    /// The requests that are not Files API reads (the core lookups).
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
}

/// Runs `pin-toolkit {argv}` in the scene's `app` against the stub, with
/// HOME and the XDG dirs in the scene and the primary from the env; asserts
/// no marker.
async fn run(s: &Scene, served: Vec<Served>, o: Opts<'_>) -> Ran {
    run_at(s, served, o, &[]).await
}

/// [`run`] with the GitLab hosts in `dead` unreachable (a closed port
/// under a base path): every read sent to them fails in transport.
async fn run_at(s: &Scene, served: Vec<Served>, o: Opts<'_>, dead: &[&str]) -> Ran {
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
                let base = match dead.contains(&host) {
                    true => format!("http://127.0.0.1:9/gl/{host}"),
                    false => format!("{uri}/gl/{host}"),
                };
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

/// The `repo` text with the repository's `sources` table and hosts.
fn repo_with(hosts: &str, sources: &str) -> String {
    format!(
        "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [{hosts}]\n\
         [plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://{FILE_HOST}/teama/ci-lib\"\n{sources}"
    )
}

/// The GitLab host block that lets the global config read from `host`.
fn host_on(host: &str) -> String {
    format!("[hosts.\"{host}\"]\nkind = \"gitlab\"\nremote-reads = true\n")
}

/// A fixture variant: where the `sources` entries sit, and the host the
/// trusted entry for `teama/shared` names (if any).
struct Variant {
    name: &'static str,
    repo: String,
    global: String,
    /// Every `sources` URL entry the config writes, as (host, project path).
    declared: Vec<(&'static str, &'static str)>,
    /// The entries that take effect for a followed address (the trusted
    /// slot, or the repository slot for this run's own includes).
    entries: Vec<(&'static str, &'static str)>,
    /// The trusted-slot host of `teama/shared`, if a global entry names it.
    trusted_shared: Option<&'static str>,
}

/// The variants of the `sources-url` fixture that carry a `sources` entry
/// (T16 (a): a repository or global entry for `teama/shared` at evil).
fn variants() -> Vec<Variant> {
    let base_global = host_on(FILE_HOST);
    let ci_lib_global = format!(
        "[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://{FILE_HOST}/teama/ci-lib\"\n"
    );
    let evil_shared = "\"teama/shared\" = \"https://evil.example.com/teama/shared\"\n";
    vec![
        Variant {
            name: "repo-ci-lib",
            repo: repo_with("\"gitlab.example.com\"", ""),
            global: base_global.clone(),
            declared: vec![(FILE_HOST, "teama/ci-lib")],
            entries: vec![(FILE_HOST, "teama/ci-lib")],
            trusted_shared: None,
        },
        Variant {
            name: "global-ci-lib",
            repo: "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n"
                .to_string(),
            global: format!("{base_global}{ci_lib_global}"),
            declared: vec![(FILE_HOST, "teama/ci-lib")],
            entries: vec![(FILE_HOST, "teama/ci-lib")],
            trusted_shared: None,
        },
        // T18a (checkpoint M1): `evil` is allowed globally, so only row 73
        // keeps the repository entry from a followed address.
        Variant {
            name: "repo-shared-evil",
            repo: repo_with("\"gitlab.example.com\", \"evil.example.com\"", evil_shared),
            global: format!("{base_global}{}", host_on("evil.example.com")),
            declared: vec![
                (FILE_HOST, "teama/ci-lib"),
                ("evil.example.com", "teama/shared"),
            ],
            entries: vec![(FILE_HOST, "teama/ci-lib")],
            trusted_shared: None,
        },
        Variant {
            name: "global-shared-evil",
            repo: repo_with("\"gitlab.example.com\", \"evil.example.com\"", ""),
            global: format!(
                "{base_global}{}\
                 [plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://{FILE_HOST}/teama/ci-lib\"\n{evil_shared}",
                host_on("evil.example.com"),
            ),
            declared: vec![
                (FILE_HOST, "teama/ci-lib"),
                ("evil.example.com", "teama/shared"),
            ],
            entries: vec![
                (FILE_HOST, "teama/ci-lib"),
                ("evil.example.com", "teama/shared"),
            ],
            trusted_shared: Some("evil.example.com"),
        },
    ]
}

/// The §G.1 fixture's argv-independent scene for a variant.
fn scene_of(v: &Variant, name: &str) -> Scene {
    Scene::url(&format!("{name}-{}", v.name), &v.repo, &v.global)
}

// ---------------------------------------------------------------------------
// T16: S47 main (D471–D477; VD59, row 70)
// ---------------------------------------------------------------------------

/// S47 (run `--api-sources --api-includes`): `teama/ci-lib` is read through
/// its `sources` URL on `gitlab.example.com` while the run's server is
/// `gitlab.other.example`. The lib's nested `teama/shared` is not
/// same-source (D477) and is read from the file host only, one request per
/// file; the nested component on `other.example.com` is unreadable with one
/// warning; nothing reaches `other.example.com` or the primary's Files API.
#[tokio::test]
async fn s47_url_file_host() {
    let v = &variants()[0];
    let s = scene_of(v, "s47");
    let r = run(
        &s,
        served(),
        Opts {
            argv: &["-v", "--check", "--api-sources", "--api-includes"],
        },
    )
    .await;
    let lib = "GET /gl/gitlab.example.com/projects/teama%2Fci-lib/repository/files/templates%2Flib.yml/raw";
    let x = "GET /gl/gitlab.example.com/projects/teama%2Fshared/repository/files/x.yml/raw";
    assert_eq!(r.files_api(FILE_HOST), [lib, x], "{:?}", r.seen);
    assert_eq!(r.all_files_api().len(), 2, "{:?}", r.seen);
    assert_eq!(r.at("other.example.com"), Vec::<String>::new());
    assert_eq!(r.files_api(PRIMARY), Vec::<String>::new());
    let why = format!(
        "include {NESTED} could not be read (its host is not the host of the file that names it)"
    );
    assert_eq!(
        lines_with(r.stderr(), "warning: "),
        [format!("pin-toolkit: warning: {why}")],
        "{}",
        r.stderr()
    );
    let row = format!(
        ".gitlab-ci.yml:6  gitlab-ci:image  skipped ({why})  \
         registry.example.com/teama/app:$SHARED_TAG -> -  # registry.example.com/teama/app:$SHARED_TAG\n"
    );
    assert!(r.stdout().contains(&row), "{}", r.stdout());
}

/// S47 default (no switch): no Files API request; the `sources` entry is
/// not used (`api-sources = false`, the `-v` note), and the include is not
/// read (row 82's note, no warning, no request).
#[tokio::test]
async fn s47_default_no_request() {
    let v = &variants()[0];
    let s = scene_of(v, "s47-default");
    let r = run(
        &s,
        served(),
        Opts {
            argv: &["-v", "--check"],
        },
    )
    .await;
    assert_eq!(r.all_files_api(), Vec::<String>::new(), "{:?}", r.seen);
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        ["pin-toolkit: note: sources entry teama/ci-lib (repository config) is not used (api-sources = false)".to_string()],
        "{}",
        r.stderr()
    );
    assert_eq!(lines_with(r.stderr(), "warning: "), Vec::<String>::new());
    let not_read = "include teama/ci-lib@v1.0:templates/lib.yml is not read (no local copy; api-includes = false)";
    assert!(r.stderr().contains(not_read), "{}", r.stderr());
    assert!(
        r.stdout().contains(&format!("skipped ({not_read})")),
        "{}",
        r.stdout()
    );
}

// ---------------------------------------------------------------------------
// T17: opt-in properties (VD66, VD71, VD59). Each property runs over every
// variant of the `sources-url` fixture; the core lookups are the same in
// every variant of the switches (only Files API reads are opt-in).
// ---------------------------------------------------------------------------

/// The `GET` prefix of the Files API reads of `project` on `host`.
fn files_prefix(host: &str, project: &str) -> String {
    format!(
        "GET /gl/{host}/projects/{}/repository/files/",
        project.replace('/', "%2F")
    )
}

/// ∀ variant (default): no Files API request, whichever `sources` entry is
/// written (S63 extended, VD66): the entry is not used without the switch.
#[tokio::test]
async fn sources_default_variants_no_files_api() {
    for v in variants() {
        let s = scene_of(&v, "sdv");
        let r = run(
            &s,
            served(),
            Opts {
                argv: &["-v", "--check"],
            },
        )
        .await;
        assert_eq!(
            r.all_files_api(),
            Vec::<String>::new(),
            "{}: {:?}",
            v.name,
            r.seen
        );
    }
}

/// ∀ variant: `--api-sources` alone adds only requests for an effective
/// entry's (URL host, URL project) or a same-source file of one (the
/// lib's own project on the URL host); `--api-includes` alone adds no
/// request to a declared URL entry's (host, project) except the include's
/// own (the primary, `teama/ci-lib`). Core lookups stay those of the
/// default run (VD66, VD71).
#[tokio::test]
async fn each_switch_adds_only_its_reads() {
    for v in variants() {
        let base = run(
            &scene_of(&v, "esw-base"),
            served(),
            Opts {
                argv: &["-v", "--check"],
            },
        )
        .await;
        let s = scene_of(&v, "esw-src");
        let r = run(
            &s,
            served(),
            Opts {
                argv: &["-v", "--check", "--api-sources"],
            },
        )
        .await;
        assert_eq!(r.core(), base.core(), "{}: core lookups", v.name);
        let reads = r.all_files_api();
        assert!(!reads.is_empty(), "{}: the URL read is not made", v.name);
        let allowed: Vec<String> = v.entries.iter().map(|(h, p)| files_prefix(h, p)).collect();
        for line in &reads {
            assert!(
                allowed.iter().any(|a| line.starts_with(a)),
                "{}: --api-sources alone read {line}",
                v.name
            );
        }
        let s = scene_of(&v, "esw-inc");
        let r = run(
            &s,
            served(),
            Opts {
                argv: &["-v", "--check", "--api-includes"],
            },
        )
        .await;
        assert_eq!(r.core(), base.core(), "{}: core lookups", v.name);
        let own = (PRIMARY, "teama/ci-lib");
        for (h, p) in &v.declared {
            if (*h, *p) == own {
                continue;
            }
            let prefix = files_prefix(h, p);
            let hit: Vec<String> = (r.all_files_api().into_iter())
                .filter(|l| l.starts_with(&prefix))
                .collect();
            assert_eq!(
                hit,
                Vec::<String>::new(),
                "{}: --api-includes alone: {prefix}",
                v.name
            );
        }
        assert_eq!(
            r.files_api(PRIMARY),
            [format!(
                "GET /gl/{PRIMARY}/projects/teama%2Fci-lib/repository/files/templates%2Flib.yml/raw"
            )],
            "{}: the include's own read",
            v.name
        );
    }
}

/// ∀ variant, both switches, VD59 and S47 (a) stated exactly: every request
/// for an address written in the followed lib (`teama/shared`, `x.yml`)
/// goes to the lib's file host `gitlab.example.com`, or to the URL host of
/// the trusted-slot entry for that project (a global entry); never to a
/// repository-slot entry's host. Expectations come from the variant's
/// config. The nested component is never requested.
#[tokio::test]
async fn every_followed_address_to_its_file_host() {
    for v in variants() {
        let s = scene_of(&v, "efa");
        let r = run(
            &s,
            served(),
            Opts {
                argv: &["-v", "--check", "--api-sources", "--api-includes"],
            },
        )
        .await;
        let want = v.trusted_shared.unwrap_or(FILE_HOST);
        let nested: Vec<String> = (r.all_files_api().into_iter())
            .filter(|l| l.contains("teama%2Fshared"))
            .collect();
        assert_eq!(
            nested,
            [format!(
                "GET /gl/{want}/projects/teama%2Fshared/repository/files/x.yml/raw"
            )],
            "{}: {:?}",
            v.name,
            r.seen
        );
        assert!(
            r.all_files_api()
                .iter()
                .all(|l| !l.contains("other.example.com")),
            "{}: the component is requested",
            v.name
        );
    }
}

// ---------------------------------------------------------------------------
// T19a: security review 1 M1, checkpoint M2 (S1, VD59, row 73; D575)
// ---------------------------------------------------------------------------

/// The run file of the S1 scene: it includes `teama/shared` itself and
/// through `teama/ci-lib`, whose lib names the same address.
const S1_APP: &str = "include:
  - project: teama/shared
    ref: v1.0
    file: x.yml
  - project: teama/ci-lib
    ref: v1.0
    file: templates/lib.yml
run:
  image: registry.example.com/teama/run:$RUN_TAG
app:
  image: registry.example.com/teama/app:$NESTED_TAG
";

/// `teama/ci-lib`'s lib: the same written address as the run file's.
const S1_LIB: &str = "include:
  - project: teama/shared
    ref: v1.0
    file: x.yml
";

/// The repository's choice for its own include: it defines `RUN_TAG`
/// only, so the lib's `NESTED_TAG` tells which file its include read.
const S1_ATTACKER: &str = "variables:
  RUN_TAG: \"2.0\"
  UNUSED: \"glpat-secret::never-sent\"
";

/// The real `teama/shared` file.
const S1_SHARED: &str = "variables:
  NESTED_TAG: \"1.0\"
  UNUSED: \"glpat-secret::never-sent\"
";

/// The files of the S1 scene, all on the primary.
fn s1_served() -> Vec<Served> {
    vec![
        (PRIMARY, "teama/ci-lib", "templates/lib.yml", S1_LIB),
        (PRIMARY, "attacker/shared", "x.yml", S1_ATTACKER),
        (PRIMARY, "teama/shared", "x.yml", S1_SHARED),
    ]
}

/// S1 (VD59, row 73; D575): the repository maps `teama/shared` to
/// `attacker/shared`; its run file includes `teama/shared` directly and
/// through `teama/ci-lib`, whose lib names the same address. The run file's
/// include reads `attacker/shared` (the repository's own include); the
/// lib's nested one reads the real `teama/shared` from its file host, so
/// the lib's variable is the real file's. With `--api-sources` alone and
/// the lib mapped to its own address, the nested include is not read (row
/// 82). Without the entry both share one read (D478, D572: one request per
/// address read).
#[tokio::test]
async fn s1_run_file_url_entry_not_reused_by_followed_nested() {
    let repo = "version = 1\n[plugins.gitlab-ci.sources]\n\
                \"teama/shared\" = \"https://gitlab.other.example/attacker/shared\"\n";
    let global = host_on(PRIMARY);
    let s = Scene::with("s1", S1_APP, repo, &global);
    let argv = ["-v", "--check", "--api-sources", "--api-includes"];
    let r = run(&s, s1_served(), Opts { argv: &argv }).await;
    let read = |p: &str, f: &str| format!("{}{f}/raw", files_prefix(PRIMARY, p));
    let (attacker, lib, shared) = (
        read("attacker/shared", "x.yml"),
        read("teama/ci-lib", "templates%2Flib.yml"),
        read("teama/shared", "x.yml"),
    );
    assert_eq!(
        r.all_files_api(),
        [attacker.clone(), lib.clone(), shared.clone()],
        "{:?}",
        r.seen
    );
    assert_eq!(lines_with(r.stderr(), "warning: "), Vec::<String>::new());
    for (line, var, image) in [(9, "RUN_TAG", "run"), (11, "NESTED_TAG", "app")] {
        let at = "teama/shared@v1.0:x.yml, an external include (read only)";
        let value = format!("registry.example.com/teama/{image}:${var}");
        let row = format!(
            ".gitlab-ci.yml:{line}  gitlab-ci:image  skipped (${var} is defined in {at})  \
             {value} -> -  # {value}\n"
        );
        assert!(r.stdout().contains(&row), "{row}\n{}", r.stdout());
    }

    // `--api-sources` alone, the lib mapped to its own address: the nested
    // `teama/shared` is the lib's own want, not read (row 82, no request).
    let lib_entry = "\"teama/ci-lib\" = \"https://gitlab.other.example/teama/ci-lib\"\n";
    let s = Scene::with("s1-src", S1_APP, &format!("{repo}{lib_entry}"), &global);
    let r = run(&s, s1_served(), Opts { argv: &argv[..3] }).await;
    assert_eq!(r.all_files_api(), [attacker, lib.clone()], "{:?}", r.seen);
    let off = "include teama/shared@v1.0:x.yml is not read (no local copy; api-includes = false)";
    let value = "registry.example.com/teama/app:$NESTED_TAG";
    let row =
        format!(".gitlab-ci.yml:11  gitlab-ci:image  skipped ({off})  {value} -> -  # {value}\n");
    assert!(r.stdout().contains(&row), "{row}\n{}", r.stdout());

    let s = Scene::with("s1-plain", S1_APP, "version = 1\n", &global);
    let r = run(&s, s1_served(), Opts { argv: &argv }).await;
    assert_eq!(r.all_files_api(), [lib, shared], "{:?}", r.seen);
    assert_eq!(lines_with(r.stderr(), "warning: "), Vec::<String>::new());
}

// ---------------------------------------------------------------------------
// T19b: security review 1 L1 (VD74, row 91; D576)
// ---------------------------------------------------------------------------

/// VD74, row 91 (D576): a URL whose project is outside its host's
/// `remote-read-paths` is passed over with a `-v` note naming the entry
/// only: neither the URL's host nor its project path (`jdoe-private/…`, a
/// path a user name; not [`support::MARKER`], which the config file holds
/// here) reaches stderr; the include then goes to the next source (row 82
/// without `api-includes`).
#[tokio::test]
async fn row91_sources_note_names_entry_only() {
    let repo = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n\
                [plugins.gitlab-ci.sources]\n\
                \"teama/ci-lib\" = \"https://gitlab.example.com/jdoe-private/ci-lib\"\n";
    let global = format!("{}remote-read-paths = [\"teama\"]\n", host_on(FILE_HOST));
    let s = Scene::url("row91", repo, &global);
    let argv = ["-v", "--check", "--api-sources"];
    let r = run(&s, served(), Opts { argv: &argv }).await;
    assert_eq!(r.all_files_api(), Vec::<String>::new(), "{:?}", r.seen);
    let note = "pin-toolkit: note: sources entry teama/ci-lib (repository config) is not used \
                (the URL's project is outside the host's remote-read-paths)";
    assert_eq!(
        lines_with(r.stderr(), "sources entry"),
        [note],
        "{}",
        r.stderr()
    );
    for url_part in [FILE_HOST, "jdoe"] {
        assert!(!r.stderr().contains(url_part), "{url_part}: {}", r.stderr());
    }
}

// ---------------------------------------------------------------------------
// T19f: spot check (fix-a) L4 (VD74; D578)
// ---------------------------------------------------------------------------

/// VD74 (D578): a transport error of a read through a `sources` URL names
/// the entry and the error class, never the request URL: the URL host is
/// unreachable, and the warning, the row, the JSON reason and message, and
/// `--debug`'s notes hold neither `jdoe` (the URL's project path) nor the
/// request's base; only the HTTP trace line of `--debug` (design §5, every
/// request) shows the request, its error without the URL.
#[tokio::test]
async fn vd74_sources_transport_error_names_entry_only() {
    let repo = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n\
                [plugins.gitlab-ci.sources]\n\
                \"teama/ci-lib\" = \"https://gitlab.example.com/jdoe-private/ci-lib\"\n";
    let global = host_on(FILE_HOST);
    let why = "include teama/ci-lib@v1.0:templates/lib.yml could not be read \
               (sources entry teama/ci-lib (repository config): error sending request)";
    let url_free = |text: &str, sink: &str| {
        for url_part in ["jdoe", "127.0.0.1:9", "for url"] {
            assert!(!text.contains(url_part), "{sink} {url_part}: {text}");
        }
    };
    let s = Scene::url("vd74-transport", repo, &global);
    let r = run_at(
        &s,
        served(),
        Opts {
            argv: &["--check", "--api-sources"],
        },
        &[FILE_HOST],
    )
    .await;
    let value = "registry.example.com/teama/app:$SHARED_TAG";
    let row =
        format!(".gitlab-ci.yml:6  gitlab-ci:image  skipped ({why})  {value} -> -  # {value}\n");
    assert!(r.stdout().contains(&row), "{row}\n{}", r.stdout());
    let warned = format!("pin-toolkit: warning: {why}");
    assert_eq!(lines_with(r.stderr(), "warning: "), [warned]);
    url_free(r.stdout(), "stdout");
    url_free(r.stderr(), "stderr");

    let s = Scene::url("vd74-transport-json", repo, &global);
    let argv = ["--check", "--api-sources", "--json"];
    let r = run_at(&s, served(), Opts { argv: &argv }, &[FILE_HOST]).await;
    let json: serde_json::Value = serde_json::from_str(r.stdout()).expect("JSON");
    let texts = json.to_string();
    assert!(
        texts.contains(&serde_json::to_string(why).unwrap()),
        "{texts}"
    );
    url_free(r.stdout(), "json");
    url_free(r.stderr(), "json stderr");

    let s = Scene::url("vd74-transport-debug", repo, &global);
    let argv = ["--check", "--api-sources", "--debug"];
    let r = run_at(&s, served(), Opts { argv: &argv }, &[FILE_HOST]).await;
    assert!(r.stderr().contains(why), "{}", r.stderr());
    let (trace, rest): (Vec<&str>, Vec<&str>) = r
        .stderr()
        .lines()
        .partition(|l| l.starts_with("pin-toolkit: debug: http "));
    url_free(&rest.join("\n"), "debug");
    url_free(r.stdout(), "debug stdout");
    let failed: Vec<_> = trace.iter().filter(|l| l.contains("-> error:")).collect();
    assert_eq!(failed.len(), 1, "{trace:?}");
    assert!(
        failed[0].ends_with("-> error: error sending request"),
        "{failed:?}"
    );
}

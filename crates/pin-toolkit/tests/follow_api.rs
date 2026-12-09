//! A1 (V1e1a.T27, T28; `docs/plans/v1e1a-follow-api.md` §G): the follow
//! over the GitLab Files API through the binary, against a wiremock GitLab.
//! Every run calls `assert_no_marker` (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::Path;

use pin_core::run::ResolverEnv;
use support::{
    Run, STUB_GITLAB, STUB_HOSTS, Scratch, Served, assert_no_marker, digest_of, group, run_group,
    run_stub, write,
};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// S22's pipeline: the app defines `TAG`, `build.yml` of `teama/ci-lib`
/// reads it.
const APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const BUILD: &str = include_str!("fixtures/follow-api/gitlab/teama/ci-lib/build.yml");
static LIB: [Served; 1] = [("teama/ci-lib", "build.yml", BUILD)];

/// S21's row for `app`'s `$TAG`.
const S21_ROW: &str = ".gitlab-ci.yml:5  gitlab-ci:image  skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))  1.0 -> -  # registry.example.com/teama/app:1.0  ($TAG used at .gitlab-ci.yml:7)\n";
const FILES_API: &str = "/gitlab/projects/teama%2Fci-lib/repository/files/build.yml/raw?ref=HEAD";

async fn s22(name: &str, flags: &[&str]) -> Run {
    let argv: Vec<&str> = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"]
        .iter()
        .chain(flags)
        .copied()
        .collect();
    let run = run_stub(name, &[(".gitlab-ci.yml", APP)], &[], &LIB, &argv).await;
    assert_no_marker(&run);
    run
}

/// S22: `--api-includes` reads `build.yml` once (`ref=HEAD`) and the row is
/// S21's.
#[tokio::test]
async fn s22_api_includes_reads_once() {
    let run = s22("s22-api", &["--api-includes"]).await;
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(run.files_api, [FILES_API]);
    assert_eq!(run.requests.len(), 1, "{:?}", run.requests);
    assert!(run.out.stdout.contains(S21_ROW), "{}", run.out.stdout);
}

// ---------------------------------------------------------------------------
// T28: the switch is the only thing that makes a request (D442; S63, VD66)
// ---------------------------------------------------------------------------

const VERBOSE_CI: &str = include_str!("fixtures/verbose-notes/.gitlab-ci.yml");
const VERBOSE_REMOTE: &str = include_str!("fixtures/verbose-notes/remote.gitlab-ci.yml");
const VERBOSE_UNREAD: &str = include_str!("fixtures/verbose-notes/ci/unread.yml");
const DRIFT_VARIABLES: &str = include_str!("fixtures/drift/ci-variables.yml");
const DRIFT_COMPONENT: &str = include_str!("fixtures/drift/ci-variables-component.yml");
const VARIABLES_OFF: &str = "version = 1\n[pin]\nrules = [{ where = \"variable\", style = \"off\" }, { where = \"variable-part\", style = \"off\" }]\n";
/// S39: an external include, no `$` target, no run-file definition.
const S39: &str = "include:\n  - project: teama/ci-lib\n    file: build.yml\napp:\n  image: registry.example.com/teama/app:1.0\n";
/// S40: a template include and a `$` target.
const S40: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\napp:\n  image: $REG/x\n";
/// S44: `GO_IMAGE` defined, the reader in the included file.
const S44: &str = "include:\n  - project: teama/ci-templates\n    file: go.yml\nvariables:\n  GO_IMAGE: registry.example.com/teamc/golang:1.26\n";
/// S28: the tag's variable comes from the included file.
const S28: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\napp:\n  image: evil.example.com/x:$T-1\n";
const COMPONENT_LATEST: &str = "include:\n  - component: gitlab.com/g/p/c@~latest\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";
const REMOTE: &str = "include:\n  - remote: https://example.com/ci/remote.yml\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";

/// A §G.1 corpus: the files (rel, text) and the project folders given a
/// `.git`; `golden` is the corpus of `follow_base__<golden>_*.snap` whose
/// request log BASE froze for the same files.
struct Corpus {
    name: &'static str,
    golden: &'static str,
    files: &'static [(&'static str, &'static str)],
    repos: &'static [&'static str],
}

const fn corpus(name: &'static str, files: &'static [(&str, &str)]) -> Corpus {
    Corpus {
        name,
        golden: name,
        files,
        repos: &[],
    }
}

/// `follow_base.rs`'s corpora, and the E2E fixture (S22's files: BASE's
/// `s22` log is its golden).
const CORPORA: &[Corpus] = &[
    corpus(
        "verbose_notes",
        &[
            (".gitlab-ci.yml", VERBOSE_CI),
            ("remote.gitlab-ci.yml", VERBOSE_REMOTE),
            ("ci/unread.yml", VERBOSE_UNREAD),
        ],
    ),
    Corpus {
        repos: &["p3", "p4", "p5"],
        ..corpus(
            "drift",
            &[
                ("p3/.gitlab-ci.yml", DRIFT_VARIABLES),
                ("p4/.gitlab-ci.yml", DRIFT_VARIABLES),
                ("p4/.pin-toolkit.toml", VARIABLES_OFF),
                ("p5/.gitlab-ci.yml", DRIFT_COMPONENT),
            ],
        )
    },
    corpus("s22", &[(".gitlab-ci.yml", APP)]),
    corpus("s39", &[(".gitlab-ci.yml", S39)]),
    corpus("s40", &[(".gitlab-ci.yml", S40)]),
    corpus("s44", &[(".gitlab-ci.yml", S44)]),
    corpus("s28", &[(".gitlab-ci.yml", S28)]),
    corpus("component_latest", &[(".gitlab-ci.yml", COMPONENT_LATEST)]),
    corpus("remote", &[(".gitlab-ci.yml", REMOTE)]),
    Corpus {
        name: "follow_api",
        golden: "s22",
        ..corpus("s22", &[(".gitlab-ci.yml", APP)])
    },
];

/// The `requests:` section of BASE's golden of `corpus` in `mode`
/// (`default` or `no_variables`, human).
fn golden_requests(corpus: &str, mode: &str) -> Vec<String> {
    let file = format!("tests/snapshots/follow_base__{corpus}_{mode}_human.snap");
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    let (_, log) = text.rsplit_once("\nrequests:\n").unwrap();
    log.lines()
        .map(|l| l.strip_prefix("- ").unwrap().to_string())
        .collect()
}

/// `argv` of `-v` and `flags`.
fn verbose<'a>(flags: &[&'a str]) -> Vec<&'a str> {
    ["pin-toolkit", "-v"].iter().chain(flags).copied().collect()
}

/// Guard (D442; S63, VD66): with no key a run makes the requests BASE made
/// (`follow_base`'s frozen log, both modes) and none to the Files API, on
/// every corpus.
#[tokio::test]
async fn default_run_no_files_api_request() {
    let golden = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"));
    let mut frozen: Vec<String> = golden
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix("_default_human.snap").map(str::to_string))
        .filter_map(|n| n.strip_prefix("follow_base__").map(str::to_string))
        .collect();
    let mut covered: Vec<String> = CORPORA.iter().map(|c| c.golden.to_string()).collect();
    frozen.sort();
    covered.sort();
    covered.dedup();
    assert_eq!(covered, frozen, "a frozen corpus is missing here");
    // `allowed`: a primary host that reads remotely by default, so that only
    // the switch stands between the run and the Files API (`gitlab.com` is
    // refused anyway, P §9.11).
    let allowed = ["--gitlab-host", "gitlab.example.com"];
    for c in CORPORA {
        for (mode, flag) in [("default", None), ("no_variables", Some("--no-variables"))] {
            for (host, hosts) in [("default-host", &[][..]), ("allowed-host", &allowed[..])] {
                let flags = [hosts, flag.as_slice()].concat();
                let name = format!("def-{}-{mode}-{host}", c.name);
                let run = run_stub(&name, c.files, c.repos, &LIB, &verbose(&flags)).await;
                assert_no_marker(&run);
                let what = format!("{} {mode} {host}", c.name);
                // An explicit host also makes BASE's component lookups
                // (`/repository/tags`); those and the Files API aside, the
                // log is BASE's.
                let own = |r: &&String| hosts.is_empty() || !r.contains(" /gitlab/");
                let log: Vec<_> = run.requests.iter().filter(own).collect();
                let base = golden_requests(c.golden, mode);
                assert_eq!(log, base.iter().collect::<Vec<_>>(), "{what}");
                assert!(run.files_api.is_empty(), "{what}: {:?}", run.files_api);
            }
        }
    }
}

/// `--api-includes` adds Files API requests and nothing else: every
/// request of the default run is still made, every other one is a Files
/// API read. Nothing is served, so each read is a 404 (row 43b): a read
/// that resolves a variable would add registry requests legitimately.
#[tokio::test]
async fn switch_adds_only_its_kind() {
    let host = ["--gitlab-host", "gitlab.example.com"];
    let mut added = 0;
    for c in CORPORA {
        let (n, files, repos) = (c.name, c.files, c.repos);
        let off = run_stub(&format!("sw-off-{n}"), files, repos, &[], &verbose(&host)).await;
        let on_flags = [&host[..], &["--api-includes"]].concat();
        let on = run_stub(
            &format!("sw-on-{n}"),
            files,
            repos,
            &[],
            &verbose(&on_flags),
        )
        .await;
        assert_no_marker(&off);
        assert_no_marker(&on);
        assert!(off.files_api.is_empty(), "{}: {:?}", c.name, off.files_api);
        let mut rest = on.requests.clone();
        for r in &off.requests {
            let at = rest.iter().position(|x| x == r);
            rest.remove(at.unwrap_or_else(|| panic!("{}: `{r}` is no longer made", c.name)));
        }
        assert!(
            rest.iter().all(|r| r.contains("/repository/files/")),
            "{}: {rest:?}",
            c.name
        );
        added += rest.len();
    }
    assert!(added > 0, "the switch added no request anywhere");
}

// ---------------------------------------------------------------------------
// D550 (T30.H1, T29.H3): model reasons built from followed nodes are
// value-free; placements for T34b's `follow-markers` set
// ---------------------------------------------------------------------------

/// `a` reads `$A`, which `vars.yml` of `teama/ci-lib` defines; `f` reads
/// the run file's `$TAG`.
const MARKER_APP: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\nvariables:\n  TAG: \"1\"\na:\n  image: evil.example.com/a:$A-1\nf:\n  image: evil.example.com/f:$TAG\n";

/// One `vars.yml` per placement, each failing the pipeline or `$A` alone.
macro_rules! lib {
    ($name:ident, $body:expr) => {
        static $name: [Served; 1] = [("teama/ci-lib", "vars.yml", $body)];
    };
}
lib!(M_DOLLAR, "variables:\n  A: \"${glpat-secret:-x}\"\n");
lib!(M_STEP2, "variables:\n  A: \"x$[[ glpat-secret ]]\"\n");
lib!(M_REF_SCALAR, "variables:\n  A: !reference glpat-secret\n");
lib!(
    M_REF_SEQ,
    "variables:\n  A: !reference [.glpat-secret, k]\n"
);
lib!(
    M_EXTENDS,
    "variables:\n  A: \"1\"\n.t:\n  extends: .glpat-secret\n"
);
lib!(
    M_TRIGGER,
    "variables:\n  A: \"1\"\nbridge:\n  trigger:\n    project: glpat-secret/x\n"
);

/// A typed ref cannot hold the marker; `followed_include_ref_typed_value_free`
/// (pin-gitlab-ci) covers that placement.
#[tokio::test]
async fn model_reasons_no_marker() {
    let at = "teama/ci-lib:vars.yml";
    let cases: [(&'static [Served], String); 6] = [
        (&M_DOLLAR, format!("unsupported expansion at {at}:2")),
        (&M_STEP2, format!("$[[ ]] interpolation at {at}:2 (step 2)")),
        (&M_REF_SCALAR, format!("!reference at {at}:2 is not valid")),
        (&M_REF_SEQ, format!("!reference at {at}:2 not found")),
        (
            &M_EXTENDS,
            format!("extends: entry at {at}:4 is not defined"),
        ),
        (
            &M_TRIGGER,
            format!("$TAG is also used at {at}:5 (forwarded to a downstream project"),
        ),
    ];
    for (i, (served, want)) in cases.iter().enumerate() {
        for out in ["-v", "--json"] {
            let argv = [
                "pin-toolkit",
                out,
                "--gitlab-host",
                "gitlab.example.com",
                "--api-includes",
            ];
            let files = [(".gitlab-ci.yml", MARKER_APP)];
            let run = run_stub(&format!("marker-{i}{out}"), &files, &[], served, &argv).await;
            assert_no_marker(&run);
            let all = format!("{}{}", run.out.stdout, run.out.stderr);
            assert!(all.contains(want.as_str()), "{out}: want {want}\n{all}");
        }
    }
}

/// The run file's head for D556's shapes: `f` reads `$TAG`, which `bridge`
/// forwards.
const TRIGGER_HEAD: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\nvariables:\n  TAG: \"1\"\nf:\n  image: evil.example.com/f:$TAG\n";

lib!(M_TRIG_B, ".b:\n  trigger:\n    project: glpat-secret/x\n");
lib!(M_TRIG_P, ".b:\n  p: glpat-secret/y\n");
lib!(M_TRIG_I, ".b:\n  p: ci/glpat-secret-z.yml\n");
lib!(M_TRIG_V, "variables:\n  CHILD: glpat-secret-w\n");

/// D556 (spot check 1a, H1): a run-file trigger whose printed project or
/// child path comes from followed text (through `extends`, `!reference` or
/// a followed variable) is described value-free, although the trigger map's
/// first scalar is the run file's.
#[tokio::test]
async fn trigger_text_followed_no_marker() {
    let down = "(forwarded to a downstream project (not followed in this version))";
    let child = "(forwarded to a child pipeline, which cannot be read)";
    let cases: [(&'static [Served], &str, &str); 4] = [
        (
            &M_TRIG_B,
            ".a:\n  trigger:\n    strategy: depend\nbridge:\n  extends: [.a, .b]\n",
            down,
        ),
        (
            &M_TRIG_P,
            "bridge:\n  trigger:\n    strategy: depend\n    project: !reference [.b, p]\n",
            down,
        ),
        (
            &M_TRIG_I,
            "bridge:\n  trigger:\n    strategy: depend\n    include: !reference [.b, p]\n",
            child,
        ),
        (
            &M_TRIG_V,
            "bridge:\n  trigger:\n    include: ci/$CHILD.yml\n",
            child,
        ),
    ];
    for (i, (served, tail, want)) in cases.iter().enumerate() {
        let app = format!("{TRIGGER_HEAD}{tail}");
        for out in ["-v", "--json"] {
            let argv = [
                "pin-toolkit",
                out,
                "--gitlab-host",
                "gitlab.example.com",
                "--api-includes",
            ];
            let files = [(".gitlab-ci.yml", app.as_str())];
            let run = run_stub(&format!("trig-{i}{out}"), &files, &[], served, &argv).await;
            assert_no_marker(&run);
            let all = format!("{}{}", run.out.stdout, run.out.stderr);
            let used = "$TAG is also used at .gitlab-ci.yml:";
            assert!(all.contains(used), "{i}{out}: want {used}\n{all}");
            assert!(all.contains(want), "{i}{out}: want {want}\n{all}");
        }
    }
}

// ---------------------------------------------------------------------------
// A stub that also sees credentials (T31: S23's hints depend on them)
// ---------------------------------------------------------------------------

/// What a hostile GitLab answers an unserved read with: the marker must
/// reach no output (D502).
const NOT_FOUND_BODY: &str = "glpat-secret::404 body";

/// The answer to a tag lookup: the commit the tag points at.
const TAG_BODY: &str = r#"{"commit":{"id":"0123456789abcdef0123456789abcdef01234567"}}"#;

/// A Files API request the stub saw.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    /// `path?query`.
    url: String,
    private_token: Option<String>,
    job_token: Option<String>,
}

/// [`support::run_stub`]'s stub with a 404 body that holds the marker.
struct Stub(&'static [Served]);

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let digest = path.strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(digest_of(&format!("{host}/{repo}:{tag}")))
        });
        let file = path
            .strip_prefix("/gitlab/projects/")
            .and_then(|rest| rest.strip_suffix("/raw"))
            .and_then(|rest| rest.split_once("/repository/files/"))
            .and_then(|(project, file)| {
                let (project, file) = (project.replace("%2F", "/"), file.replace("%2F", "/"));
                self.0.iter().find(|s| s.0 == project && s.1 == file)
            });
        let tag = path.contains("/repository/tags/");
        match (digest, file) {
            (Some(d), _) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            (_, Some(s)) => ResponseTemplate::new(200).set_body_string(s.2),
            // A component's ref lookup (`GET .../repository/tags/<tag>`).
            _ if tag => ResponseTemplate::new(200).set_body_string(TAG_BODY),
            _ => ResponseTemplate::new(404).set_body_string(NOT_FOUND_BODY),
        }
    }
}

fn read_files(base: &Path, dir: &Path, into: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != ".git") {
                read_files(base, &p, into);
            }
        } else {
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned();
            into.insert(rel, text);
        }
    }
}

/// [`run_stub`] with `vars` added to the env and `global` written as the
/// global config; also the credentials of every Files API request.
async fn run_with(
    name: &str,
    files: &[(&str, &str)],
    global: Option<&str>,
    vars: &[(&str, &str)],
    served: &'static [Served],
    argv: &[&str],
) -> (Run, Vec<Seen>) {
    let root = Scratch(group(&format!("stub-{name}")));
    let home = Scratch(group(&format!("stub-home-{name}")));
    for (rel, text) in files {
        write(&root, rel, text);
    }
    let h = home.to_str().unwrap();
    let (config, state) = (format!("{h}/config"), format!("{h}/state"));
    if let Some(text) = global {
        write(&home, "config/pin-toolkit/config.toml", text);
    }
    let mut env = vec![
        ("HOME", h),
        ("XDG_CONFIG_HOME", config.as_str()),
        ("XDG_STATE_HOME", state.as_str()),
    ];
    env.extend_from_slice(vars);
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(Stub(served))
        .mount(&server)
        .await;
    let uri = server.uri();
    let tune = move |env: &mut ResolverEnv| {
        for host in STUB_HOSTS {
            let base = format!("{uri}/h/{host}");
            env.base_urls.registry.insert(host.to_string(), base);
        }
        env.base_urls.hub = Some(format!("{uri}/hub"));
        for host in STUB_GITLAB {
            env.base_urls
                .gitlab
                .insert(host.to_string(), format!("{uri}/gitlab"));
        }
    };
    let out = run_group(&root, argv, &env, tune).await;
    let received = server.received_requests().await.unwrap();
    let header = |r: &Request, n: &str| r.headers.get(n).map(|v| v.to_str().unwrap().to_string());
    let mut requests: Vec<String> = (received.iter())
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect();
    requests.sort();
    let mut seen: Vec<Seen> = (received.iter())
        .filter(|r| r.url.path().contains("/repository/files/"))
        .map(|r| Seen {
            url: format!("{}?{}", r.url.path(), r.url.query().unwrap_or_default()),
            private_token: header(r, "PRIVATE-TOKEN"),
            job_token: header(r, "JOB-TOKEN"),
        })
        .collect();
    seen.sort_by(|a, b| a.url.cmp(&b.url));
    let files_api = seen.iter().map(|s| s.url.clone()).collect();
    let mut written = BTreeMap::new();
    for dir in [&*root, &*home] {
        read_files(dir, dir, &mut written);
    }
    let run = Run {
        out,
        requests,
        files_api,
        files: written,
    };
    (run, seen)
}

/// The lines of `stderr` after `prefix`.
fn lines_after<'a>(stderr: &'a str, prefix: &str) -> Vec<&'a str> {
    stderr
        .lines()
        .filter_map(|l| l.strip_prefix(prefix))
        .collect()
}

const WARNING: &str = "pin-toolkit: warning: ";
const NOTE: &str = "pin-toolkit: note: ";
const SUMMARY: &str = "pin-toolkit: summary: ";

// ---------------------------------------------------------------------------
// T31 (S22 default, S63, S23; rows 43b, 82)
// ---------------------------------------------------------------------------

const IMAGE: &str = "registry.example.com/teama/app:$TAG";
/// Row 82's text for `teama/ci-lib:build.yml`.
const NOT_READ: &str =
    "include teama/ci-lib:build.yml is not read (no local copy; api-includes = false)";
const SKIPPED_FOLLOW: &str = "follow: 1 skipped (an include could not be read, is not followed, or needs a remote read that is off): ";

/// The row of `app`'s `image:` at `line`, skipped for `reason`.
fn skipped_row(line: usize, reason: &str) -> String {
    format!(".gitlab-ci.yml:{line}  gitlab-ci:image  skipped ({reason})  {IMAGE} -> -  # {IMAGE}")
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

/// S22 default and S63: no switch, no request; row 82 on every variable use
/// of the pipeline, one `-v` note, no warning, the summary under `follow`.
#[tokio::test]
async fn s22_default_row_82_no_request() {
    let run = s22("s22-def", &[]).await;
    let (out, err) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{err}");
    assert!(run.requests.is_empty(), "{:?}", run.requests);
    assert!(run.files_api.is_empty(), "{:?}", run.files_api);
    assert!(has_line(out, &skipped_row(7, NOT_READ)), "{out}");
    let counts = "pinned: 0, ok: 0, updated: 0, skipped: 1, unresolved: 0";
    assert!(has_line(out, counts), "{out}");
    // One `-v` note for the include, and no warning.
    let notes = lines_after(err, NOTE);
    let named: Vec<_> = notes.iter().filter(|n| n.contains(NOT_READ)).collect();
    assert_eq!(named.len(), 1, "{err}");
    assert_eq!(
        *named[0],
        format!(".gitlab-ci.yml:5: $TAG not resolved ({NOT_READ})")
    );
    assert!(lines_after(err, WARNING).is_empty(), "{err}");
    let summary = lines_after(err, SUMMARY);
    assert_eq!(summary[0], "1 skipped, 0 unresolved, 0 warnings");
    assert_eq!(summary[1], format!("{SKIPPED_FOLLOW}.gitlab-ci.yml:7"));
}

/// S63: without `-v` the note is gone; the row stays.
#[tokio::test]
async fn s22_default_quiet_keeps_row() {
    let argv = ["pin-toolkit", "--gitlab-host", "gitlab.example.com"];
    let run = run_stub("s22-quiet", &[(".gitlab-ci.yml", APP)], &[], &LIB, &argv).await;
    assert_no_marker(&run);
    assert!(run.requests.is_empty(), "{:?}", run.requests);
    assert!(
        has_line(&run.out.stdout, &skipped_row(7, NOT_READ)),
        "{}",
        run.out.stdout
    );
    assert!(
        lines_after(&run.out.stderr, NOTE).is_empty(),
        "{}",
        run.out.stderr
    );
    assert!(
        lines_after(&run.out.stderr, WARNING).is_empty(),
        "{}",
        run.out.stderr
    );
}

const UNBOUND: &str = include_str!("fixtures/follow-unreadable/.gitlab-ci.yml");
const UNKNOWN_HOST: &str = include_str!("fixtures/follow-unreadable/unknown-host.gitlab-ci.yml");
const LATEST: &str = include_str!("fixtures/follow-unreadable/latest.gitlab-ci.yml");
const GLOBAL_BOUND: &str =
    "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"GL_TOKEN\"\n";
const LIT: &str = "registry.example.com/teama/lit:2.0";
const BUILD_YML: &str = "teama/ci-lib:build.yml";
const API: &str = "/gitlab/projects/teama%2Fci-lib/repository/files/build.yml/raw?ref=HEAD";

/// The global config path the run `name` of [`run_with`] prints in D45's hint.
fn global_path(name: &str) -> String {
    let home = support::ceiling().join(format!("stub-home-{name}-{}", std::process::id()));
    format!("{}/config/pin-toolkit/config.toml", home.display())
}

/// S23's postconditions of an `--api-includes` run of `ci` (whose `lit` job
/// has no variable): exit 0; `skipped` rows skipped, the `$TAG` use at `line` among them, row 43b, with
/// `reason` (`include <label> could not be read (<why>)`); exactly one
/// warning with that text and one note; a reference without a variable
/// pinned as without the include, and nothing else written.
fn assert_unreadable(
    run: &Run,
    ci: &str,
    line: usize,
    skipped: usize,
    reason: &str,
    exact_row: bool,
) {
    let (out, err) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{err}");
    let row = skipped_row(line, reason);
    // The row and the note cut a long path of D45's hint with an ellipsis.
    let shown = if exact_row {
        reason
    } else {
        reason.split_inclusive("bind it in ").next().unwrap()
    };
    if exact_row {
        assert!(has_line(out, &row), "want {row}\n{out}");
    } else {
        // The row cuts a long path of D45's hint with an ellipsis.
        let (head, _) = row.split_once("bind it in ").unwrap();
        let head = format!("{head}bind it in ");
        let found = out.lines().any(|l| l.starts_with(&head));
        assert!(found, "want {head}\n{out}");
    }
    assert!(
        out.contains(&format!("skipped: {skipped}, unresolved: 0")),
        "{out}"
    );
    assert_eq!(lines_after(err, WARNING), [reason], "{err}");
    let notes: Vec<_> = lines_after(err, NOTE)
        .into_iter()
        .filter(|n| n.contains("$TAG"))
        .collect();
    assert_eq!(notes.len(), 1, "{err}");
    assert!(notes[0].contains(shown), "{err}");
    assert!(
        lines_after(err, SUMMARY)[0].ends_with(", 1 warning"),
        "{err}"
    );
    let lit_row = out
        .lines()
        .find(|l| l.contains(&format!("{LIT} ->")))
        .expect("lit row");
    assert!(lit_row.contains("  pinned  "), "{lit_row}");
    let pinned = ci.replace(LIT, &format!("{LIT}@{}", digest_of(LIT)));
    assert_eq!(run.files[".gitlab-ci.yml"], pinned);
}

const ARGV: [&str; 5] = [
    "pin-toolkit",
    "-v",
    "--gitlab-host",
    "gitlab.example.com",
    "--api-includes",
];

/// S23, 404 without a credential: D45's hint names the global config.
#[tokio::test]
async fn s23_404_unbound() {
    let name = "s23-unbound";
    let ci = &[(".gitlab-ci.yml", UNBOUND)];
    let (run, seen) = run_with(name, ci, None, &[], &[], &ARGV).await;
    assert_no_marker(&run);
    let why = format!("HTTP 404; bind it in {}", global_path(name));
    let reason = format!("include {BUILD_YML} could not be read ({why})");
    assert_unreadable(&run, UNBOUND, 7, 1, &reason, false);
    assert_eq!(
        seen,
        [Seen {
            url: API.into(),
            private_token: None,
            job_token: None
        }]
    );
    assert_eq!(
        run.requests.len(),
        2,
        "one read and the pin of `lit`: {:?}",
        run.requests
    );
}

/// S23, 404 with the host's token bound: the same skip, no hint.
#[tokio::test]
async fn s23_404_bound() {
    let ci = &[(".gitlab-ci.yml", UNBOUND)];
    let vars = [("GL_TOKEN", "bound-token")];
    let (run, seen) = run_with("s23-bound", ci, Some(GLOBAL_BOUND), &vars, &[], &ARGV).await;
    assert_no_marker(&run);
    let reason = format!("include {BUILD_YML} could not be read (HTTP 404)");
    assert_unreadable(&run, UNBOUND, 7, 1, &reason, true);
    let token = Some("bound-token".to_string());
    assert_eq!(
        seen,
        [Seen {
            url: API.into(),
            private_token: token,
            job_token: None
        }]
    );
}

/// S23, 404 with `CI_JOB_TOKEN` only: the job-token hint.
#[tokio::test]
async fn s23_404_job_token() {
    let ci = &[(".gitlab-ci.yml", UNBOUND)];
    let vars = [
        ("CI_JOB_TOKEN", "jt"),
        ("CI_SERVER_HOST", "gitlab.example.com"),
    ];
    let (run, seen) = run_with("s23-job", ci, None, &vars, &[], &ARGV).await;
    assert_no_marker(&run);
    let hint = "the job token reads only public, internal or allowlisted projects";
    let reason = format!("include {BUILD_YML} could not be read (HTTP 404; {hint})");
    assert_unreadable(&run, UNBOUND, 7, 1, &reason, true);
    assert_eq!(
        seen,
        [Seen {
            url: API.into(),
            private_token: None,
            job_token: Some("jt".into())
        }]
    );
}

/// S23, a component on a host that is not enabled: no request.
#[tokio::test]
async fn s23_unknown_host() {
    let ci = &[(".gitlab-ci.yml", UNKNOWN_HOST)];
    let (run, seen) = run_with("s23-host", ci, None, &[], &[], &ARGV).await;
    assert_no_marker(&run);
    let label = "other.example.com/g/p/n@1.2.0";
    let reason = format!("include {label} could not be read (host not enabled: other.example.com)");
    assert_unreadable(&run, UNKNOWN_HOST, 6, 2, &reason, true);
    assert!(seen.is_empty(), "{seen:?}");
}

/// S23, `~latest`: a catalog version is no ref; no request.
#[tokio::test]
async fn s23_latest() {
    let ci = &[(".gitlab-ci.yml", LATEST)];
    let (run, seen) = run_with("s23-latest", ci, None, &[], &[], &ARGV).await;
    assert_no_marker(&run);
    let label = "gitlab.example.com/g/p/c@~latest";
    let reason =
        format!("include {label} could not be read (~latest is a catalog version, not a ref)");
    assert_unreadable(&run, LATEST, 6, 2, &reason, true);
    assert!(seen.is_empty(), "{seen:?}");
}

// ---------------------------------------------------------------------------
// T32 (S24, S39, S40; rows 43c, 63)
// ---------------------------------------------------------------------------

const FOLLOW_OFF: &str = include_str!("fixtures/follow-off/.gitlab-ci.yml");
const FOLLOW_OFF_KEY: &str = include_str!("fixtures/follow-off/.pin-toolkit.toml");
const NO_DOLLAR: &str = include_str!("fixtures/no-dollar-no-fetch/.gitlab-ci.yml");
const TEMPLATE: &str = include_str!("fixtures/template-include/.gitlab-ci.yml");
const REMOTE_INCLUDE: &str = include_str!("fixtures/template-include/remote.gitlab-ci.yml");

/// `stderr` without the note that names the layers a project's settings came
/// from (`repo .pin-toolkit.toml` or `repo none`): the one line the way of
/// switching `follow` off may change.
fn without_layers(stderr: &str) -> String {
    let notes = |l: &&str| !l.starts_with("pin-toolkit: note: project ");
    stderr.lines().filter(notes).collect::<Vec<_>>().join("\n")
}

/// `stdout` with the report's `projects[].repo_file` (which names the file
/// the key was in) removed, parsed when it is JSON.
fn same_stdout(run: &Run) -> String {
    let Ok(mut json) = serde_json::from_str::<serde_json::Value>(&run.out.stdout) else {
        return run.out.stdout.clone();
    };
    for project in json["projects"].as_array_mut().unwrap() {
        project.as_object_mut().unwrap().remove("repo_file");
    }
    json.to_string()
}

/// S24 (row 43c): `follow = false` by key, by `PIN_TOOLKIT_FOLLOW=false` and
/// by `--no-follow` give equal output, no request and no warning, also with
/// `--api-includes`.
#[tokio::test]
async fn s24_follow_off_three_ways_equal() {
    let reason = format!("include {BUILD_YML} is not followed (follow = false)");
    for (api, format) in [
        (false, "-v"),
        (true, "-v"),
        (false, "--json"),
        (true, "--json"),
    ] {
        let mut base = vec!["pin-toolkit", format, "--gitlab-host", "gitlab.example.com"];
        if api {
            base.push("--api-includes");
        }
        let plain: &[(&str, &str)] = &[(".gitlab-ci.yml", FOLLOW_OFF)];
        let keyed: &[(&str, &str)] = &[
            (".gitlab-ci.yml", FOLLOW_OFF),
            (".pin-toolkit.toml", FOLLOW_OFF_KEY),
        ];
        let flag = [&base[..], &["--no-follow"]].concat();
        let ways = [
            ("key", keyed, base.clone(), &[][..]),
            (
                "env",
                plain,
                base.clone(),
                &[("PIN_TOOLKIT_FOLLOW", "false")][..],
            ),
            ("flag", plain, flag, &[][..]),
        ];
        let mut runs = vec![];
        for (way, files, argv, vars) in ways {
            let name = format!("s24-{way}-{api}{format}");
            let (run, seen) = run_with(&name, files, None, vars, &LIB, &argv).await;
            assert_no_marker(&run);
            let what = format!("{way} api={api} {format}");
            assert_eq!(run.out.code, 0, "{what}: {}", run.out.stderr);
            assert!(
                seen.is_empty() && run.requests.is_empty(),
                "{what}: {:?}",
                run.requests
            );
            assert!(
                lines_after(&run.out.stderr, WARNING).is_empty(),
                "{what}: {}",
                run.out.stderr
            );
            assert_eq!(run.files[".gitlab-ci.yml"], FOLLOW_OFF, "{what}");
            if format == "-v" {
                assert!(
                    has_line(&run.out.stdout, &skipped_row(7, &reason)),
                    "{what}\n{}",
                    run.out.stdout
                );
                let summary = lines_after(&run.out.stderr, SUMMARY);
                assert_eq!(summary[0], "1 skipped, 0 unresolved, 0 warnings", "{what}");
            } else {
                let json: serde_json::Value = serde_json::from_str(&run.out.stdout).unwrap();
                assert!(
                    json["warnings"].as_array().is_none_or(Vec::is_empty),
                    "{what}"
                );
                assert!(
                    run.out.stdout.contains(&reason),
                    "{what}\n{}",
                    run.out.stdout
                );
            }
            runs.push((way, run));
        }
        for (way, run) in &runs[1..] {
            let first = &runs[0].1;
            let what = format!("{way} vs key, api={api} {format}");
            assert_eq!(same_stdout(run), same_stdout(first), "{what}");
            let (a, b) = (&run.out.stderr, &first.out.stderr);
            assert_eq!(without_layers(a), without_layers(b), "{what}");
        }
    }
}

/// S39 (VD55): with `--api-includes`, a pipeline with an external include, no
/// `$` target and no run-file definition fetches nothing and reads as without
/// following: the output of the run without the switch.
#[tokio::test]
async fn s39_no_dollar_no_fetch() {
    let files = [(".gitlab-ci.yml", NO_DOLLAR)];
    let mut runs = vec![];
    for (name, flags) in [("s39-off", &[][..]), ("s39-on", &["--api-includes"][..])] {
        let argv = [
            &["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"][..],
            flags,
        ]
        .concat();
        let (run, seen) = run_with(name, &files, None, &[], &LIB, &argv).await;
        assert_no_marker(&run);
        assert_eq!(run.out.code, 0, "{}", run.out.stderr);
        assert!(seen.is_empty(), "{name}: {seen:?}");
        assert_eq!(
            run.requests,
            ["HEAD /h/registry.example.com/v2/teama/app/manifests/1.0"]
        );
        assert!(
            lines_after(&run.out.stderr, WARNING).is_empty(),
            "{}",
            run.out.stderr
        );
        assert!(
            run.out
                .stdout
                .contains("  pinned  registry.example.com/teama/app:1.0 -> "),
            "{}",
            run.out.stdout
        );
        runs.push(run);
    }
    assert_eq!(runs[0].out.stdout, runs[1].out.stdout);
    assert_eq!(runs[0].out.stderr, runs[1].out.stderr);
}

/// S40 (row 63): a `template:` or `remote:` include is not followed whatever
/// the switch: D301's row on every variable use, one warning with S40's text,
/// no request.
#[tokio::test]
async fn s40_template_include_warns_once() {
    let cases = [
        (
            "template",
            TEMPLATE,
            4,
            "template:Security/SAST.gitlab-ci.yml",
        ),
        (
            "remote",
            REMOTE_INCLUDE,
            6,
            "remote:https://example.com/ci/remote.yml",
        ),
    ];
    for (kind, ci, line, label) in cases {
        let reason = format!("include {label} is not followed in this version");
        let warning = format!("{reason}; variable uses of this pipeline are skipped");
        for (api, format) in [(false, "-v"), (true, "-v"), (true, "--json")] {
            let mut argv = vec!["pin-toolkit", format, "--gitlab-host", "gitlab.example.com"];
            if api {
                argv.push("--api-includes");
            }
            let name = format!("s40-{kind}-{api}{format}");
            let (run, seen) =
                run_with(&name, &[(".gitlab-ci.yml", ci)], None, &[], &LIB, &argv).await;
            let what = format!("{kind} api={api} {format}");
            assert_eq!(run.out.code, 0, "{what}: {}", run.out.stderr);
            assert!(
                seen.is_empty() && run.requests.is_empty(),
                "{what}: {:?}",
                run.requests
            );
            if format == "--json" {
                let json: serde_json::Value = serde_json::from_str(&run.out.stdout).unwrap();
                let warnings = json["warnings"].as_array().unwrap();
                let ours: Vec<_> = warnings
                    .iter()
                    .filter(|w| w["message"] == warning)
                    .collect();
                assert_eq!(ours.len(), 1, "{what}\n{}", run.out.stdout);
                assert_eq!(ours[0]["class"], "follow", "{what}");
                assert!(run.out.stdout.contains(&reason), "{what}");
                continue;
            }
            let (out, err) = (&run.out.stdout, &run.out.stderr);
            let row = format!("skipped ({reason})");
            let rows: Vec<_> = out.lines().filter(|l| l.contains(&row)).collect();
            assert_eq!(rows.len(), 1, "{what}\n{out}");
            assert!(
                rows[0].starts_with(&format!(".gitlab-ci.yml:{line}  gitlab-ci:image  ")),
                "{what}\n{out}"
            );
            assert_eq!(
                lines_after(err, WARNING),
                [warning.as_str()],
                "{what}\n{err}"
            );
            assert_eq!(
                lines_after(err, SUMMARY)[0],
                "1 skipped, 0 unresolved, 1 warning",
                "{what}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// T33 (S43 API, S44, S34, row 45b; rows 45b, 64, 68; VD56, D503)
// ---------------------------------------------------------------------------

const BOMB: &str = include_str!("fixtures/follow-budget/gitlab/teama/ci-lib/bomb.yml");
const FINE: &str = include_str!("fixtures/follow-budget/gitlab/teama/ci-lib/fine.yml");
const BUDGET_CI: &str = include_str!("fixtures/follow-budget/.gitlab-ci.yml");
const BUDGET_FINE_CI: &str = include_str!("fixtures/follow-budget/fine.gitlab-ci.yml");
static BUDGET: [Served; 2] = [
    ("teama/ci-lib", "bomb.yml", BOMB),
    ("teama/ci-lib", "fine.yml", FINE),
];

/// S43 (API variant, VD54): a followed file whose alias expansion is over the
/// node budget is unreadable (`too large`) though it is a few hundred bytes:
/// its pipeline's variable uses are skipped, one warning.
#[tokio::test]
async fn s43_alias_bomb_too_large() {
    assert!(BOMB.len() < 1 << 10, "the file is under the byte cap");
    let files = [(".gitlab-ci.yml", BUDGET_CI)];
    let (run, seen) = run_with("s43-bomb", &files, None, &[], &BUDGET, &ARGV).await;
    assert_no_marker(&run);
    let reason = "include teama/ci-lib:bomb.yml could not be read (too large)";
    assert_unreadable(&run, BUDGET_CI, 7, 1, reason, true);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].url.contains("/files/bomb.yml/raw"), "{seen:?}");
}

/// Control for S43: the same shape under the budget is read (the request is
/// made and the use is not skipped).
#[tokio::test]
async fn s43_under_budget_is_read() {
    let files = [(".gitlab-ci.yml", BUDGET_FINE_CI)];
    let (run, seen) = run_with("s43-fine", &files, None, &[], &BUDGET, &ARGV).await;
    assert_no_marker(&run);
    let (out, err) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{err}");
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].url.contains("/files/fine.yml/raw"), "{seen:?}");
    assert!(lines_after(err, WARNING).is_empty(), "{err}");
    assert!(out.contains("skipped: 0"), "{out}");
    let digest = digest_of("registry.example.com/teama/app:1.0");
    let row = format!(
        ".gitlab-ci.yml:5  gitlab-ci:image  pinned  1.0 -> 1.0@{digest}  # registry.example.com/teama/app:1.0  ($TAG used at .gitlab-ci.yml:7)"
    );
    assert!(has_line(out, &row), "{out}");
}

const S44_CI: &str = include_str!("fixtures/shared-template-consumer-var/.gitlab-ci.yml");
const S44_GO: &str =
    include_str!("fixtures/shared-template-consumer-var/gitlab/teama/ci-templates/go.yml");
static S44_SERVED: [Served; 1] = [("teama/ci-templates", "go.yml", S44_GO)];
const GO_IMAGE: &str = "registry.example.com/teamc-docker-virtual/golang:1.26";

/// S44 (row 68, VD56): the shared template reads the consumer's variable and
/// no target of the run holds a `$`; with `--api-includes` the include is
/// fetched once, `GO_IMAGE` is pinned at its definition, and the use sited in
/// the followed file is listed as external.
#[tokio::test]
async fn s44_api_includes_pins_at_definition() {
    let files = [(".gitlab-ci.yml", S44_CI)];
    let pinned = format!("{GO_IMAGE}@{}", digest_of(GO_IMAGE));
    let (run, seen) = run_with("s44-on", &files, None, &[], &S44_SERVED, &ARGV).await;
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(
        seen[0].url,
        "/gitlab/projects/teama%2Fci-templates/repository/files/go.yml/raw?ref=HEAD"
    );
    let row = format!(
        ".gitlab-ci.yml:5  gitlab-ci:image  pinned  {GO_IMAGE} -> {pinned}  # teama/ci-templates:go.yml:3  ($GO_IMAGE used at teama/ci-templates:go.yml:3)"
    );
    assert!(has_line(&run.out.stdout, &row), "{}", run.out.stdout);
    assert_eq!(
        run.files[".gitlab-ci.yml"],
        S44_CI.replace(GO_IMAGE, &pinned)
    );
    assert!(
        lines_after(&run.out.stderr, WARNING).is_empty(),
        "{}",
        run.out.stderr
    );
    // JSON: the same single result, its use external.
    let argv = [&ARGV[..], &["--json"]].concat();
    let (json, _) = run_with("s44-json", &files, None, &[], &S44_SERVED, &argv).await;
    assert_no_marker(&json);
    let report: serde_json::Value = serde_json::from_str(&json.out.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "{}", json.out.stdout);
    let (result, uses) = (&results[0], &results[0]["uses"]);
    assert_eq!(
        (&result["status"], &result["variable"]),
        (&"pinned".into(), &"GO_IMAGE".into())
    );
    let one_use =
        serde_json::json!([{"file": "teama/ci-templates:go.yml", "line": 3, "external": true}]);
    assert_eq!(uses, &one_use, "{}", json.out.stdout);
}

/// S44, default: no request, no row (`GO_IMAGE` has no use the run can see,
/// so it is never written), no warning.
#[tokio::test]
async fn s44_default_no_request_no_row() {
    let files = [(".gitlab-ci.yml", S44_CI)];
    let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    let (run, seen) = run_with("s44-off", &files, None, &[], &S44_SERVED, &argv).await;
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert!(
        seen.is_empty() && run.requests.is_empty(),
        "{:?}",
        run.requests
    );
    assert!(
        !run.out.stdout.contains("gitlab-ci:image"),
        "{}",
        run.out.stdout
    );
    assert!(
        run.out
            .stdout
            .contains("pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0")
    );
    assert_eq!(run.files[".gitlab-ci.yml"], S44_CI);
    assert!(
        lines_after(&run.out.stderr, WARNING).is_empty(),
        "{}",
        run.out.stderr
    );
}

/// S44, default: the spec's `verbose` note for the include (V S44, rev. 6:
/// "the `verbose` note `include teama/ci-templates:go.yml is not read (no
/// local copy; api-includes = false)`"). `GO_IMAGE` has no use the run can
/// see, so no variable note carries it: the include's own note (D563).
#[tokio::test]
async fn s44_default_notes_unread_include() {
    let files = [(".gitlab-ci.yml", S44_CI)];
    let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    let (run, _) = run_with("s44-note", &files, None, &[], &S44_SERVED, &argv).await;
    assert_no_marker(&run);
    let note =
        "include teama/ci-templates:go.yml is not read (no local copy; api-includes = false)";
    let notes = lines_after(&run.out.stderr, NOTE);
    assert_eq!(
        notes.iter().filter(|n| n.contains(note)).count(),
        1,
        "{}",
        run.out.stderr
    );
}

/// D563 with a use: the variable note (VD68) carries the include's text,
/// so no second note names it (D447), and no warning.
#[tokio::test]
async fn s44_default_with_use_one_note() {
    let ci = format!("{S44_CI}app:\n  image: $GO_IMAGE\n");
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    let (run, _) = run_with("s44-use", &files, None, &[], &S44_SERVED, &argv).await;
    assert_no_marker(&run);
    let text =
        "include teama/ci-templates:go.yml is not read (no local copy; api-includes = false)";
    let notes = lines_after(&run.out.stderr, NOTE);
    let err = &run.out.stderr;
    assert_eq!(
        notes.iter().filter(|n| n.contains(text)).count(),
        1,
        "{err}"
    );
    assert!(notes.iter().all(|n| !n.starts_with("include ")), "{err}");
    assert!(lines_after(err, WARNING).is_empty(), "{err}");
}

/// D563, nested: an include written in a followed file and not read for a
/// note reason gets no include note; its label is followed text no
/// request carried (VD62).
#[tokio::test]
async fn s44_nested_unread_include_no_note() {
    let go: &'static str =
        format!("include:\n  - project: \"t/x y\"\n    file: a.yml\n{S44_GO}").leak();
    let served: &'static [Served] = Vec::leak(vec![("teama/ci-templates", "go.yml", go)]);
    let files = [(".gitlab-ci.yml", S44_CI)];
    let (run, _) = run_with("s44-nested", &files, None, &[], served, &ARGV).await;
    assert_no_marker(&run);
    let err = &run.out.stderr;
    assert!(!err.contains("t/x y"), "{err}");
    assert!(
        lines_after(err, NOTE)
            .iter()
            .all(|n| !n.starts_with("include ")),
        "{err}"
    );
}

const S34_CI: &str = include_str!("fixtures/include-entry-exempt/.gitlab-ci.yml");
const COMPONENT: &str = "$CI_SERVER_FQDN/g/p/n";
const TAG_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// S34 (row 64, VD5): a component include entry in a pipeline with an
/// unreadable external include is pinned as without the include; the
/// pipeline's variable uses (the image) are skipped.
#[tokio::test]
async fn s34_include_entry_pinned_image_uses_skipped() {
    let files = [(".gitlab-ci.yml", S34_CI)];
    for (name, flags) in [("s34-on", &ARGV[..]), ("s34-off", &ARGV[..4])] {
        let (run, _) = run_with(name, &files, None, &[], &[], flags).await;
        assert_no_marker(&run);
        let (out, err) = (&run.out.stdout, &run.out.stderr);
        assert_eq!(run.out.code, 0, "{name}: {err}");
        let row = format!(
            ".gitlab-ci.yml:2  gitlab-ci:component  pinned  {COMPONENT}@1.2.0 -> {COMPONENT}@{TAG_SHA}  # gitlab.example.com/g/p/n@1.2.0"
        );
        assert!(has_line(out, &row), "{name}\n{out}");
        let image = out.lines().find(|l| l.contains("gitlab-ci:image")).unwrap();
        let skipped = format!("  skipped (include {COMPONENT}@1.2.0 ");
        assert!(image.contains(&skipped), "{name}: {image}");
        assert!(
            out.contains("pinned: 1, ok: 0, updated: 0, skipped: 1, unresolved: 0"),
            "{name}\n{out}"
        );
        let expect = S34_CI.replace("@1.2.0", &format!("@{TAG_SHA}  # 1.2.0"));
        assert_eq!(run.files[".gitlab-ci.yml"], expect, "{name}");
    }
}

const AW_CI: &str = include_str!("fixtures/anyway-followed/.gitlab-ci.yml");
const AW_REPO: &str = include_str!("fixtures/anyway-followed/.pin-toolkit.toml");
const AW_GLOBAL: &str = include_str!("fixtures/anyway-followed/global-config.toml");
const AW_TAG: &str = include_str!("fixtures/anyway-followed/gitlab/teama/ci-lib/tag.yml");
static AW_SERVED: [Served; 1] = [("teama/ci-lib", "tag.yml", AW_TAG)];

/// Row 45b (D503): `TAG` is defined in a followed file, `outside-run-match`
/// names it and its registry is trusted: the use is skipped (class
/// `outside`), never pinned; nothing is written, no registry is asked and
/// the result is no `resolved_anyway`.
#[tokio::test]
async fn row45b_followed_definition_skipped() {
    let files = [(".gitlab-ci.yml", AW_CI), (".pin-toolkit.toml", AW_REPO)];
    let reason = "$TAG is defined in teama/ci-lib:tag.yml, an external include (read only)";
    let (run, seen) = run_with("row45b", &files, Some(AW_GLOBAL), &[], &AW_SERVED, &ARGV).await;
    assert_no_marker(&run);
    let (out, err) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{err}");
    let target = "registry.example.com/teama-docker-dev-local/app:$TAG";
    let row =
        format!(".gitlab-ci.yml:5  gitlab-ci:image  skipped ({reason})  {target} -> -  # {target}");
    assert!(has_line(out, &row), "{out}");
    assert_eq!(seen.len(), 1, "only the include is read: {seen:?}");
    assert_eq!(
        run.requests.len(),
        1,
        "no registry request: {:?}",
        run.requests
    );
    assert_eq!(run.files[".gitlab-ci.yml"], AW_CI);
    assert!(lines_after(err, WARNING).is_empty(), "{err}");
    let outside =
        "outside: 1 skipped (the definition is not in this run's files): .gitlab-ci.yml:5";
    assert!(lines_after(err, SUMMARY).contains(&outside), "{err}");
    let argv = [&ARGV[..], &["--json"]].concat();
    let (json, _) = run_with(
        "row45b-json",
        &files,
        Some(AW_GLOBAL),
        &[],
        &AW_SERVED,
        &argv,
    )
    .await;
    assert_no_marker(&json);
    let report: serde_json::Value = serde_json::from_str(&json.out.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "{}", json.out.stdout);
    assert_eq!(results[0]["status"], "skipped");
    assert_eq!(results[0]["reason"], reason);
    assert_eq!(results[0]["reason_class"], "outside");
    assert!(
        !json.out.stdout.contains("resolved_anyway"),
        "{}",
        json.out.stdout
    );
}

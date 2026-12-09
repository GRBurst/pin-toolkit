//! A1 (V1e1a.T27, T28; `docs/plans/v1e1a-follow-api.md` §G): the follow
//! over the GitLab Files API through the binary, against a wiremock GitLab.
//! Every run calls `assert_no_marker` (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::path::Path;

use support::{Run, Served, assert_no_marker, run_stub};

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

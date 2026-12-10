//! V1e1c.T23–T26: case D (rows 45b, 79; D491, D612), its upstream re-pin, S61 (c)
//! and the not-cases for D and E, the guard and the markers (S1–S4; security
//! review T18c, T18d).
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{MARKER, Run, Served, StubOpts, assert_no_marker, digest_of, run_stub_with};

const H: &str = "registry.example.com/teama-docker-dev-local";
static NONE: [Served; 0] = [];

/// The D fixture's files (`anyway-followed-d`: `followed-definition-match = "TAG"`,
/// the trusted registry, `tag.yml` with `TAG: "1.0"` and the marker in an unread key).
const D_REPO: &str = include_str!("fixtures/anyway-followed-d/.pin-toolkit.toml");
const D_GLOBAL: &str = include_str!("fixtures/anyway-followed-d/global-config.toml");
const D_CI: &str = include_str!("fixtures/anyway-followed-d/.gitlab-ci.yml");
const D_TAG: &str = include_str!("fixtures/anyway-followed-d/gitlab/teama/ci-lib/tag.yml");
static D_SERVED: [Served; 1] = [("teama/ci-lib", "tag.yml", D_TAG)];

/// The "two uses" fixture: the same followed `TAG` read by two jobs.
const TWO_CI: &str = include_str!("fixtures/anyway-d-two/.gitlab-ci.yml");

/// The D612 fixture: `TAG` read as two artifacts (`app`, `tool`).
const CONFLICT_REPO: &str = include_str!("fixtures/anyway-followed-conflict/.pin-toolkit.toml");
const CONFLICT_CI: &str = include_str!("fixtures/anyway-followed-conflict/.gitlab-ci.yml");

/// The row-45b fixture: `outside-run-match = "TAG"` (C's key), D off.
const ANYWAY_REPO: &str = include_str!("fixtures/anyway-followed/.pin-toolkit.toml");
const ANYWAY_CI: &str = include_str!("fixtures/anyway-followed/.gitlab-ci.yml");

/// S44's shape (`shared-template-consumer-var`): `GO_IMAGE` defined in the run
/// file, read by the followed `go.yml`.
const S44_CI: &str = include_str!("fixtures/shared-template-consumer-var/.gitlab-ci.yml");
const S44_GO: &str =
    include_str!("fixtures/shared-template-consumer-var/gitlab/teama/ci-templates/go.yml");
static S44_SERVED: [Served; 1] = [("teama/ci-templates", "go.yml", S44_GO)];

/// The not-cases fixture: a frozen `TAG` (conditional local include), a
/// `parallel:matrix` name, a `rules:variables` name and a name nothing defines.
const NOTCASES_CI: &str = include_str!("fixtures/anyway-d-notcases/.gitlab-ci.yml");
const NOTCASES_FROZEN: &str = include_str!("fixtures/anyway-d-notcases/frozen.yml");

/// The guard fixture: `REG` from a served include, a second include that answers 404.
const GUARD_CI: &str = include_str!("fixtures/anyway-d-guard/.gitlab-ci.yml");
const GUARD_REPO: &str = include_str!("fixtures/anyway-d-guard/.pin-toolkit.toml");
const GUARD_VARS: &str = include_str!("fixtures/anyway-d-guard/gitlab/teama/ci-lib/vars.yml");
static GUARD_SERVED: [Served; 1] = [("teama/ci-lib", "vars.yml", GUARD_VARS)];

/// E for every name (the blanket key) and no other key.
const E_ALL: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \".*\"\n";

/// `-v`, `--api-includes`: the followed files are read over the API.
const VERBOSE_API: [&str; 5] = [
    "pin-toolkit",
    "-v",
    "--gitlab-host",
    "gitlab.example.com",
    "--api-includes",
];

/// One run with the D502 helper checks ([`assert_no_marker`]) on top.
async fn run_with(
    name: &str,
    files: &[(&str, &str)],
    global: Option<&str>,
    served: &'static [Served],
    argv: &[&str],
) -> Run {
    let run = run_raw(name, files, global, served, argv).await;
    assert_no_marker(&run);
    run
}

async fn run_raw(
    name: &str,
    files: &[(&str, &str)],
    global: Option<&str>,
    served: &'static [Served],
    argv: &[&str],
) -> Run {
    let opts = StubOpts {
        global,
        ..StubOpts::default()
    };
    run_stub_with(name, files, &[], served, argv, &opts).await
}

/// Every sink of `run` (stdout, stderr, each file it holds, each request the
/// registry and GitLab stubs receive) is checked on its own, so a failure
/// names the sink that leaked `needle`.
fn assert_sinks_free_of(name: &str, run: &Run, needle: &str) {
    assert!(
        !run.out.stdout.contains(needle),
        "{name}: stdout:\n{}",
        run.out.stdout
    );
    assert!(
        !run.out.stderr.contains(needle),
        "{name}: stderr:\n{}",
        run.out.stderr
    );
    for (rel, text) in &run.files {
        assert!(!text.contains(needle), "{name}: file {rel}:\n{text}");
    }
    for r in &run.requests {
        assert!(!r.contains(needle), "{name}: request {r}");
    }
}

/// The `-v` rows of a stdout: the lines that start with the run file's name.
fn rows_of(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with(".gitlab-ci.yml:"))
        .collect()
}

/// The registry requests of a run (the stub serves registries under `/h/`).
fn registry_requests(run: &Run) -> Vec<&String> {
    run.requests.iter().filter(|r| r.contains(" /h/")).collect()
}

/// D on for `TAG`: two uses of the followed `TAG` are pinned at their sites
/// (case D, D491); the suffix names `$TAG` only; one lookup per reference.
#[tokio::test]
async fn d_two_uses_pinned() {
    let files = [(".gitlab-ci.yml", TWO_CI), (".pin-toolkit.toml", D_REPO)];
    let run = run_with("d-two", &files, Some(D_GLOBAL), &D_SERVED, &VERBOSE_API).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let d = digest_of(&format!("{H}/app:1.0"));
    let row = |line: usize| {
        format!(
            ".gitlab-ci.yml:{line}  gitlab-ci:image  pinned  {H}/app:$TAG -> {H}/app:$TAG@{d}  # {H}/app:1.0  (resolved anyway: followed-definition; $TAG)"
        )
    };
    assert_eq!(rows_of(out), [row(5).as_str(), row(7).as_str()], "{out}");
    let pinned = TWO_CI.replace("app:$TAG\n", &format!("app:$TAG@{d}  # 1.0\n"));
    assert_eq!(run.files[".gitlab-ci.yml"], pinned);
    assert!(
        run.files.keys().all(|k| !k.ends_with("tag.yml")),
        "{:?}",
        run.files.keys()
    );
    let lookup =
        "HEAD /h/registry.example.com/v2/teama-docker-dev-local/app/manifests/1.0".to_string();
    assert!(
        registry_requests(&run).iter().all(|r| **r == lookup),
        "{:?}",
        run.requests
    );

    let argv = [
        "pin-toolkit",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
        "--json",
    ];
    let json = run_with("d-two-json", &files, Some(D_GLOBAL), &D_SERVED, &argv).await;
    let report: serde_json::Value = serde_json::from_str(&json.out.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    let anyway: Vec<_> = results
        .iter()
        .map(|r| r["resolved_anyway"].clone())
        .collect();
    let want = serde_json::json!(["followed-definition"]);
    assert_eq!(anyway, [want.clone(), want], "{}", json.out.stdout);
}

/// D off, C's key on (`outside-run-match = "TAG"`): the followed definition
/// keeps row 45b (D503); nothing is pinned.
#[tokio::test]
async fn d_off_outside_run_keeps_row_45b() {
    let files = [
        (".gitlab-ci.yml", ANYWAY_CI),
        (".pin-toolkit.toml", ANYWAY_REPO),
    ];
    let run = run_with("d-off-45b", &files, Some(D_GLOBAL), &D_SERVED, &VERBOSE_API).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let row = ".gitlab-ci.yml:5  gitlab-ci:image  skipped ($TAG is defined in teama/ci-lib:tag.yml, an external include (read only))  registry.example.com/teama-docker-dev-local/app:$TAG -> -  # registry.example.com/teama-docker-dev-local/app:$TAG";
    assert_eq!(rows_of(out), [row], "{out}");
    assert_eq!(run.files[".gitlab-ci.yml"], ANYWAY_CI);
}

/// D612 (D off, A on for a name defined in a followed file): row 45b's skip
/// replaces the conflict; exit 0, nothing written.
#[tokio::test]
async fn d_off_a_on_names_followed_definition() {
    let files = [
        (".gitlab-ci.yml", CONFLICT_CI),
        (".pin-toolkit.toml", CONFLICT_REPO),
    ];
    let run = run_with(
        "d-off-a-on",
        &files,
        Some(D_GLOBAL),
        &D_SERVED,
        &VERBOSE_API,
    )
    .await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let why = "skipped ($TAG is defined in teama/ci-lib:tag.yml, an external include (read only))";
    // One row: the group's row at its first site (line 5); the `tool` use
    // (line 7) gets none.
    let rows = rows_of(out);
    assert_eq!(rows.len(), 1, "{out}");
    assert!(rows[0].starts_with(".gitlab-ci.yml:5  "), "{out}");
    assert!(rows[0].contains(why), "{out}");
    assert_eq!(run.files[".gitlab-ci.yml"], CONFLICT_CI);
}

/// Upstream change (V §5.9 case D): after a pin at `TAG: "1.0"`, the served
/// file says `1.1`: `--check` exits 1 and changes nothing; a run re-pins the
/// digest and the comment; the file pinned at `1.0` checks `ok` again while
/// `1.0` is served.
#[tokio::test]
async fn d_upstream_change_repins() {
    let files = [(".gitlab-ci.yml", D_CI), (".pin-toolkit.toml", D_REPO)];
    let first = run_with("d-up-pin", &files, Some(D_GLOBAL), &D_SERVED, &VERBOSE_API).await;
    assert_eq!(first.out.code, 0, "{}", first.out.stdout);
    let pinned = first.files[".gitlab-ci.yml"].clone();
    let (d10, d11) = (
        digest_of(&format!("{H}/app:1.0")),
        digest_of(&format!("{H}/app:1.1")),
    );
    assert!(
        pinned.contains(&format!("app:$TAG@{d10}  # 1.0")),
        "{pinned}"
    );

    let t11: &'static str = D_TAG.replace("\"1.0\"", "\"1.1\"").leak();
    let served11: &'static [Served] = Box::leak(Box::new([("teama/ci-lib", "tag.yml", t11)]));
    let mut argv11 = VERBOSE_API.to_vec();
    argv11.push("--check");
    let files_pinned = [
        (".gitlab-ci.yml", pinned.as_str()),
        (".pin-toolkit.toml", D_REPO),
    ];

    let stale = run_with(
        "d-up-check",
        &files_pinned,
        Some(D_GLOBAL),
        served11,
        &argv11,
    )
    .await;
    assert_eq!(
        stale.out.code, 1,
        "{}{}",
        stale.out.stdout, stale.out.stderr
    );
    assert_eq!(stale.files[".gitlab-ci.yml"], pinned);

    let repin = run_with(
        "d-up-repin",
        &files_pinned,
        Some(D_GLOBAL),
        served11,
        &VERBOSE_API,
    )
    .await;
    assert_eq!(
        repin.out.code, 0,
        "{}{}",
        repin.out.stdout, repin.out.stderr
    );
    let after = repin.files[".gitlab-ci.yml"].clone();
    assert!(after.contains(&format!("app:$TAG@{d11}  # 1.1")), "{after}");
    assert!(!after.contains(&d10), "{after}");

    let fresh = [
        (".gitlab-ci.yml", after.as_str()),
        (".pin-toolkit.toml", D_REPO),
    ];
    let ok11 = run_with("d-up-ok11", &fresh, Some(D_GLOBAL), served11, &argv11).await;
    assert_eq!(ok11.out.code, 0, "{}{}", ok11.out.stdout, ok11.out.stderr);

    let mut argv10 = VERBOSE_API.to_vec();
    argv10.push("--check");
    let ok10 = run_with(
        "d-up-ok10",
        &files_pinned,
        Some(D_GLOBAL),
        &D_SERVED,
        &argv10,
    )
    .await;
    assert_eq!(ok10.out.code, 0, "{}{}", ok10.out.stdout, ok10.out.stderr);
    assert_eq!(ok10.files[".gitlab-ci.yml"], pinned);
}

/// S61 (c): S44's shape with its file read and `other-readers = true` (the
/// only use is in a followed file): nothing written, the rows as without the
/// setting.
#[tokio::test]
async fn s61c_followed_use_only() {
    let other = "version = 1\n[pin.resolve-anyway]\nother-readers = true\n";
    let on_files = [(".gitlab-ci.yml", S44_CI), (".pin-toolkit.toml", other)];
    let off_files = [(".gitlab-ci.yml", S44_CI)];
    let on = run_with("s61c-on", &on_files, None, &S44_SERVED, &VERBOSE_API).await;
    let off = run_with("s61c-off", &off_files, None, &S44_SERVED, &VERBOSE_API).await;
    assert_eq!(on.out.code, off.out.code, "{}", on.out.stdout);
    assert_eq!(
        rows_of(&on.out.stdout),
        rows_of(&off.out.stdout),
        "{}",
        on.out.stdout
    );
    // Case D writes nothing of its own: the run file is what the setting-less
    // run writes (the S44 default pin), and the followed file is never written.
    assert_eq!(on.files[".gitlab-ci.yml"], off.files[".gitlab-ci.yml"]);
    assert!(
        !on.files.keys().any(|k| k.ends_with("go.yml")),
        "{:?}",
        on.files.keys()
    );
    assert_eq!(on.requests, off.requests);
}

/// Not cases (V §5.9): a frozen definition (conditional include), a
/// `parallel:matrix` name, a `rules:variables` name and a run-time name never
/// join E: the rows and the files are those with E off.
#[tokio::test]
async fn s61_e_never_joins() {
    let off_files = [
        (".gitlab-ci.yml", NOTCASES_CI),
        ("frozen.yml", NOTCASES_FROZEN),
    ];
    let on_files = [
        (".gitlab-ci.yml", NOTCASES_CI),
        ("frozen.yml", NOTCASES_FROZEN),
        (".pin-toolkit.toml", E_ALL),
    ];
    let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    let off = run_with("s61-e-off", &off_files, None, &NONE, &argv).await;
    let on = run_with("s61-e-on", &on_files, None, &NONE, &argv).await;
    assert_eq!(on.out.code, off.out.code, "{}", on.out.stdout);
    assert_eq!(
        rows_of(&on.out.stdout),
        rows_of(&off.out.stdout),
        "{}",
        on.out.stdout
    );
    assert!(
        !on.out.stdout.contains("resolved anyway"),
        "{}",
        on.out.stdout
    );
    assert_eq!(on.files[".gitlab-ci.yml"], NOTCASES_CI);
    assert!(registry_requests(&on).is_empty(), "{:?}", on.requests);
}

/// S4 (security T18c): the marker sits in a followed value that a use reads
/// (`TAG`), the S59 (b) shape (no trusted registry, so no lookup). No sink
/// holds it: stdout, stderr (`--debug`), files, JSON and the requests.
#[tokio::test]
async fn s4_marker_in_read_value_never_leaves() {
    let tag = format!("variables:\n  TAG: \"1.0-{MARKER}\"\n");
    let served: &'static [Served] = Box::leak(Box::new([(
        "teama/ci-lib",
        "tag.yml",
        tag.leak() as &'static str,
    )]));
    let files = [(".gitlab-ci.yml", D_CI), (".pin-toolkit.toml", D_REPO)];
    let base = [
        "pin-toolkit",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    for (name, extra) in [
        ("s4-default", &[][..]),
        ("s4-v", &["-v"][..]),
        ("s4-json", &["--json"][..]),
        ("s4-debug", &["--debug"][..]),
        ("s4-check", &["--check"][..]),
    ] {
        let mut argv = base.to_vec();
        argv.extend_from_slice(extra);
        let run = run_raw(name, &files, None, served, &argv).await;
        assert_sinks_free_of(name, &run, MARKER);
        assert_eq!(run.files[".gitlab-ci.yml"], D_CI, "{name}");
    }
}

/// S59 (b) variant (security T26): `TAG` is `never-sent-tag` and the registry
/// is not trusted: the string reaches no request and no output.
#[tokio::test]
async fn guard_s59b_text_not_sent() {
    let tag: &'static str = D_TAG.replace("\"1.0\"", "\"never-sent-tag\"").leak();
    let served: &'static [Served] = Box::leak(Box::new([("teama/ci-lib", "tag.yml", tag)]));
    let files = [(".gitlab-ci.yml", D_CI), (".pin-toolkit.toml", D_REPO)];
    let base = [
        "pin-toolkit",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    for (name, extra) in [("s59b-v", &["-v"][..]), ("s59b-json", &["--json"][..])] {
        let mut argv = base.to_vec();
        argv.extend_from_slice(extra);
        let run = run_raw(name, &files, None, served, &argv).await;
        assert_eq!(
            run.out.code, 0,
            "{name}: {}{}",
            run.out.stdout, run.out.stderr
        );
        assert_sinks_free_of(name, &run, "never-sent-tag");
        if extra == ["-v"] {
            assert!(
                run.out.stdout.contains("leak guard"),
                "{name}: {}",
                run.out.stdout
            );
        }
        assert!(
            registry_requests(&run).is_empty(),
            "{name}: {:?}",
            run.requests
        );
    }
}

/// `guard_e_no_request` (S1 for E, plan review M5): `REG` comes from a served
/// include, the second include is unread (404, `could not be read`), `TAG` is
/// in the run file, `unseen-include-match = "REG|TAG"`, no trusted registry:
/// the site group of `app` is refused by the guard (row 61) with no lookup;
/// the D492 group of `lit` keeps only its VD5 row (N2, T18d: the rows below
/// are as the code gives them).
#[tokio::test]
async fn guard_e_no_request() {
    let files = [
        (".gitlab-ci.yml", GUARD_CI),
        (".pin-toolkit.toml", GUARD_REPO),
    ];
    let run = run_with("guard-e", &files, None, &GUARD_SERVED, &VERBOSE_API).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    assert!(registry_requests(&run).is_empty(), "{:?}", run.requests);
    assert_eq!(run.files[".gitlab-ci.yml"], GUARD_CI);
    // Row 61 at the site group's use (its lent loan is kept `Ok`, so no VD5
    // row); the D492 group `lit` shows its VD5 row only (N2). The host is
    // followed text, so the row names it as `a host named in …`.
    let rows = rows_of(out);
    assert_eq!(rows.len(), 2, "{out}");
    let app = ".gitlab-ci.yml:9  gitlab-ci:image  skipped (text from teama/ci-lib:vars.yml would be sent to a host named in teama/ci-lib:vars.yml, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway))  $REG/app:$TAG -> -  # $REG/app:$TAG";
    assert_eq!(rows[0], app, "{out}");
    assert!(
        rows[1].starts_with(".gitlab-ci.yml:11  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml could not be read (HTTP 404; "),
        "{out}"
    );
}

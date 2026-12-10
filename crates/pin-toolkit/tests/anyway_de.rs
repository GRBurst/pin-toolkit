//! V1e1c.T15–T16: cases D and E end to end (rows 79, 80; S59, S60; D487–D494).
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{Run, Served, StubOpts, assert_no_marker, digest_of, run_stub_with};

const H: &str = "registry.example.com/teama-docker-dev-local";
const UNSEEN_CI: &str = include_str!("fixtures/anyway-unseen/.gitlab-ci.yml");
const UNSEEN_GLOBAL: &str = include_str!("fixtures/anyway-unseen/global-config.toml");
const UNSEEN_REPO: &str = include_str!("fixtures/anyway-unseen/.pin-toolkit.toml");
static NONE: [Served; 0] = [];

/// S60 with a `template:` include (row 63) in place of the project include.
const TEMPLATE_CI: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\nvariables:\n  REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.0\"\n  T2: \"2.0\"\napp:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$T2\nlit:\n  image: $REG/lit:1.0\n";

/// One S60 run: the E-on repo config (`unseen-include-match = "REG|TAG"`),
/// the global config (trusted registry), `-v` and `flags`.
async fn run_e(name: &str, ci: &str, flags: &[&str], json: bool) -> Run {
    let files = [(".gitlab-ci.yml", ci), (".pin-toolkit.toml", UNSEEN_REPO)];
    let opts = StubOpts {
        global: Some(UNSEEN_GLOBAL),
        ..StubOpts::default()
    };
    let mut argv = vec!["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    argv.extend_from_slice(flags);
    if json {
        argv.push("--json");
    }
    let run = run_stub_with(name, &files, &[], &NONE, &argv, &opts).await;
    assert_no_marker(&run);
    run
}

/// The S60 expectations for one variant: the app and `lit` (D492) pinned at
/// their sites, the tool's VD5 row, exact row set, the run file changed only
/// on the two pinned lines.
struct Want {
    ci: &'static str,
    flags: &'static [&'static str],
    app: usize,
    tool: usize,
    lit: usize,
    tool_reason: &'static str,
}

async fn check_s60(name: &str, want: &Want) {
    let run = run_e(name, want.ci, want.flags, false).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let (d_a, d_l) = (
        digest_of(&format!("{H}/app:1.0")),
        digest_of(&format!("{H}/lit:1.0")),
    );
    let rows = [
        format!(
            ".gitlab-ci.yml:{}  gitlab-ci:image  pinned  $REG/app:$TAG -> $REG/app:$TAG@{d_a}  # {H}/app:1.0  (resolved anyway: unseen-include; $REG, $TAG)",
            want.app
        ),
        format!(
            ".gitlab-ci.yml:{}  gitlab-ci:image  skipped ({})  $REG/tool:$T2 -> -  # $REG/tool:$T2",
            want.tool, want.tool_reason
        ),
        format!(
            ".gitlab-ci.yml:{}  gitlab-ci:image  pinned  $REG/lit:1.0 -> $REG/lit:1.0@{d_l}  # {H}/lit:1.0  (resolved anyway: unseen-include; $REG)",
            want.lit
        ),
    ];
    let got = rows_of(out);
    assert_eq!(
        got,
        rows.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert!(
        out.contains("pinned: 2, ok: 0, updated: 0, skipped: 1, unresolved: 0"),
        "{out}"
    );
    let after = run.files[".gitlab-ci.yml"].as_str();
    let before: Vec<&str> = want.ci.lines().collect();
    let now: Vec<&str> = after.lines().collect();
    assert_eq!(now.len(), before.len(), "{after}");
    for (i, (b, a)) in before.iter().zip(&now).enumerate() {
        let n = i + 1;
        if n == want.app {
            assert_eq!(
                *a,
                format!("  image: $REG/app:$TAG@{d_a}  # 1.0"),
                "{after}"
            );
        } else if n == want.lit {
            // A literal tag at the site: no tag comment (BA's use-site pin).
            assert_eq!(*a, format!("  image: $REG/lit:1.0@{d_l}"), "{after}");
        } else {
            assert_eq!(a, b, "line {n} changed:\n{after}");
        }
    }
}

/// The `-v` rows of a stdout: the lines that start with the file name.
fn rows_of(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with(".gitlab-ci.yml:"))
        .collect()
}

/// S60 main (row 80; D487–D494): `unseen-include-match` pins the app at its
/// site and `lit` (no definition, D492) too; the tool keeps its VD5 row.
#[tokio::test]
async fn s60_unseen_include_pinned_at_use_site() {
    let want = Want {
        ci: UNSEEN_CI,
        flags: &[],
        app: 9,
        tool: 11,
        lit: 13,
        tool_reason: "include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false)",
    };
    check_s60("s60-main", &want).await;
    let json = run_e("s60-main-json", UNSEEN_CI, &[], true).await;
    let report: serde_json::Value = serde_json::from_str(&json.out.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    let anyway: Vec<_> = results
        .iter()
        .map(|r| {
            (
                r["line"].clone(),
                r["status"].clone(),
                r["resolved_anyway"].clone(),
            )
        })
        .collect();
    let pinned = serde_json::json!(["unseen-include"]);
    assert_eq!(anyway[0].2, pinned, "{}", json.out.stdout);
    assert_eq!(anyway[2].2, pinned, "{}", json.out.stdout);
}

/// S60 `follow = false` (`--no-follow`): the same pins; the tool's row names
/// `follow = false`.
#[tokio::test]
async fn s60_follow_false() {
    let want = Want {
        ci: UNSEEN_CI,
        flags: &["--no-follow"],
        app: 9,
        tool: 11,
        lit: 13,
        tool_reason: "include teama/ci-lib:lib.yml is not followed (follow = false)",
    };
    check_s60("s60-follow-false", &want).await;
}

/// S60 `template:` include (row 63): the same pins; the tool's row names the
/// template.
#[tokio::test]
async fn s60_template() {
    let want = Want {
        ci: TEMPLATE_CI,
        flags: &[],
        app: 8,
        tool: 10,
        lit: 12,
        tool_reason: "include template:Security/SAST.gitlab-ci.yml is not followed in this version",
    };
    check_s60("s60-template", &want).await;
}

const D_CI: &str = include_str!("fixtures/anyway-followed-d/.gitlab-ci.yml");
const D_REPO: &str = include_str!("fixtures/anyway-followed-d/.pin-toolkit.toml");
const D_GLOBAL: &str = include_str!("fixtures/anyway-followed-d/global-config.toml");
const D_TAG: &str = include_str!("fixtures/anyway-followed-d/gitlab/teama/ci-lib/tag.yml");
static D_SERVED: [Served; 1] = [("teama/ci-lib", "tag.yml", D_TAG)];

/// One S59 run (`--api-includes`, `-v`): D on for `TAG`, the global config
/// `global` (`None`: no `trusted-registries`).
async fn run_d(name: &str, global: Option<&str>) -> Run {
    let files = [(".gitlab-ci.yml", D_CI), (".pin-toolkit.toml", D_REPO)];
    let opts = StubOpts {
        global,
        ..StubOpts::default()
    };
    let argv = [
        "pin-toolkit",
        "-v",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let run = run_stub_with(name, &files, &[], &D_SERVED, &argv, &opts).await;
    assert_no_marker(&run);
    run
}

/// The registry requests of a run (the stub serves registries under `/h/`).
fn registry_requests(run: &Run) -> Vec<&String> {
    run.requests.iter().filter(|r| r.contains(" /h/")).collect()
}

/// S59 (a), row 79 (D491): `followed-definition-match = "TAG"` and a trusted
/// registry pin the app at its use site; the followed `tag.yml` is not
/// written; one registry lookup.
#[tokio::test]
async fn s59a_followed_definition_pinned_at_use_site() {
    let run = run_d("s59a", Some(D_GLOBAL)).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let d = digest_of(&format!("{H}/app:1.0"));
    let row = format!(
        ".gitlab-ci.yml:5  gitlab-ci:image  pinned  {H}/app:$TAG -> {H}/app:$TAG@{d}  # {H}/app:1.0  (resolved anyway: followed-definition; $TAG)"
    );
    assert_eq!(rows_of(out), [row.as_str()], "{out}");
    let pinned = D_CI.replace("app:$TAG", &format!("app:$TAG@{d}  # 1.0"));
    assert_eq!(run.files[".gitlab-ci.yml"], pinned);
    assert!(
        run.files.keys().all(|k| !k.ends_with("tag.yml")),
        "{:?}",
        run.files.keys()
    );
    let lookup =
        "HEAD /h/registry.example.com/v2/teama-docker-dev-local/app/manifests/1.0".to_string();
    assert_eq!(registry_requests(&run), [&lookup], "{:?}", run.requests);
}

/// S59 (b): without `trusted-registries` the leak guard refuses before any
/// lookup (row 61); the registry stub receives no request.
#[tokio::test]
async fn guard_s59b_no_request() {
    let run = run_d("s59b", None).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    assert!(registry_requests(&run).is_empty(), "{:?}", run.requests);
    let why = "text from teama/ci-lib:tag.yml would be sent to registry.example.com, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway)";
    let row = format!(
        ".gitlab-ci.yml:5  gitlab-ci:image  skipped ({why})  {H}/app:$TAG -> -  # {H}/app:$TAG"
    );
    assert_eq!(rows_of(out), [row.as_str()], "{out}");
    assert_eq!(run.files[".gitlab-ci.yml"], D_CI);
}

/// D615 (V1e1c.T17b, checkpoint M2): gitlab-ci makes no use of a `$`-less
/// image (`uses.rs` keeps scalars holding `$`), so a literal-only token
/// behind the unread include is never VD5 and never lent: under a regex
/// key and under the blanket key alike it is an ordinary per-file pin with
/// no `resolved anyway` suffix. The name-less loan D615 guards
/// (`unseen::lend_literal_only`) is reachable only through a plugin that
/// fails such a use; this locks the gitlab-ci shape.
#[tokio::test]
async fn e_literal_only_token_is_an_ordinary_pin() {
    let ci = format!("{UNSEEN_CI}plain:\n  image: {H}/plain:1.0\n");
    let d = digest_of(&format!("{H}/plain:1.0"));
    let pinned = format!(
        ".gitlab-ci.yml:15  gitlab-ci:image  pinned  {H}/plain:1.0 -> {H}/plain:1.0@{d}  # {H}/plain:1.0"
    );
    let blanket = "version = 1\n[pin.resolve-anyway]\nunseen-include = true\n";
    for (name, repo) in [("e-literal-regex", UNSEEN_REPO), ("e-literal-all", blanket)] {
        let files = [(".gitlab-ci.yml", ci.as_str()), (".pin-toolkit.toml", repo)];
        let opts = StubOpts {
            global: Some(UNSEEN_GLOBAL),
            ..StubOpts::default()
        };
        let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
        let run = run_stub_with(name, &files, &[], &NONE, &argv, &opts).await;
        assert_no_marker(&run);
        let out = &run.out.stdout;
        let rows = rows_of(out);
        assert_eq!(rows.len(), 4, "{name}: {out}");
        assert!(
            rows[2].contains("$REG/lit:1.0 -> $REG/lit:1.0@"),
            "{name}: {out}"
        );
        assert_eq!(rows[3], pinned, "{name}: {out}");
    }
}

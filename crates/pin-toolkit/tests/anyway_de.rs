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

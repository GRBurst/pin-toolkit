//! V1e1a.T29a (checkpoint H1, security M1): the follow phase's warnings
//! reach the run's diagnostics through the binary: stderr, the JSON
//! `warnings`, and the summary count (D447, D467, D504, D505, D544).
//! Every run calls `assert_no_marker` (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use serde_json::{Value, json};
use support::{Run, assert_no_marker, run_stub};

const WARNING: &str = "pin-toolkit: warning: ";
const SUMMARY: &str = "pin-toolkit: summary: ";
const HOST: [&str; 2] = ["--gitlab-host", "gitlab.example.com"];

/// S40: a template include and a `$` target.
const S40: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\napp:\n  image: $REG/x\n";
const S40_WARNING: &str = "include template:Security/SAST.gitlab-ci.yml is not followed in this version; variable uses of this pipeline are skipped";
/// S22's pipeline shape: one project include, a `$` target.
const ONE: &str = "include:\n  - project: teama/ci-lib\n    file: build.yml\napp:\n  image: registry.example.com/teama/app:$TAG\n";
const NOT_FOUND: &str = "include teama/ci-lib:build.yml could not be read (HTTP 404";

/// `argv` of `-v` (or `--json`) and `flags`.
fn argv<'a>(json: bool, flags: &[&'a str]) -> Vec<&'a str> {
    let format = if json { "--json" } else { "-v" };
    ["pin-toolkit", format]
        .iter()
        .chain(flags)
        .copied()
        .collect()
}

/// The warning lines of a human run's stderr (prefix stripped).
fn warnings(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter_map(|l| l.strip_prefix(WARNING))
        .collect()
}

/// The `<W>` of the summary header `<S> skipped, <U> unresolved, <W>
/// warning(s)`.
fn header_count(stderr: &str) -> usize {
    let line = stderr
        .lines()
        .find_map(|l| l.strip_prefix(SUMMARY)?.split_once(" unresolved, "))
        .unwrap_or_else(|| panic!("no summary header:\n{stderr}"));
    let w = line.1.split(' ').next().unwrap();
    w.parse().unwrap()
}

/// The JSON report's `warnings` messages of class `follow`.
fn json_follow(run: &Run) -> Vec<String> {
    let v: Value = serde_json::from_str(&run.out.stdout).unwrap();
    let ws = v["warnings"].as_array().cloned().unwrap_or_default();
    ws.iter()
        .filter(|w| w["class"] == json!("follow"))
        .map(|w| w["message"].as_str().unwrap().to_string())
        .collect()
}

async fn run(name: &str, files: &[(&str, &str)], argv: &[&str]) -> Run {
    let run = run_stub(name, files, &[], &[], argv).await;
    assert_no_marker(&run);
    run
}

/// S40 through the binary: one warning on stderr, counted in the header,
/// and one `follow` entry in the JSON `warnings` (D467).
#[tokio::test]
async fn s40_warning_reaches_the_user() {
    let files = [(".gitlab-ci.yml", S40)];
    let human = run("w-s40-h", &files, &argv(false, &[])).await;
    let ws = warnings(&human.out.stderr);
    assert_eq!(
        ws.iter().filter(|w| **w == S40_WARNING).count(),
        1,
        "{}",
        human.out.stderr
    );
    assert_eq!(
        header_count(&human.out.stderr),
        ws.len(),
        "{}",
        human.out.stderr
    );
    let json = run("w-s40-j", &files, &argv(true, &[])).await;
    assert_eq!(json_follow(&json), [S40_WARNING], "{}", json.out.stdout);
}

/// A 404 under `--api-includes`: one `could not be read (HTTP 404 …)`
/// warning on stderr and in the JSON `warnings` (row 43b, D447).
#[tokio::test]
async fn not_found_include_warns_once() {
    let files = [(".gitlab-ci.yml", ONE)];
    let flags = [&HOST[..], &["--api-includes"]].concat();
    let human = run("w-404-h", &files, &argv(false, &flags)).await;
    assert_eq!(human.files_api.len(), 1, "{:?}", human.files_api);
    let ws = warnings(&human.out.stderr);
    let hits: Vec<_> = ws.iter().filter(|w| w.starts_with(NOT_FOUND)).collect();
    assert_eq!(hits.len(), 1, "{}", human.out.stderr);
    assert_eq!(
        header_count(&human.out.stderr),
        ws.len(),
        "{}",
        human.out.stderr
    );
    let json = run("w-404-j", &files, &argv(true, &flags)).await;
    let follow = json_follow(&json);
    assert_eq!(follow.len(), 1, "{follow:?}");
    assert!(follow[0].starts_with(NOT_FOUND), "{follow:?}");
}

/// 151 project includes, none served: 150 requests, 50 distinct 404
/// warnings, then the limit summary (D504) and the overflow summary
/// (100 more, D505), each once, all counted in the header and present in
/// the JSON `warnings`.
#[tokio::test]
async fn include_limit_summaries_reach_the_user() {
    let mut ci = String::from("include:\n");
    for i in 0..151 {
        ci += &format!("  - project: teama/ci-lib\n    file: f{i:03}.yml\n");
    }
    ci += "app:\n  image: registry.example.com/teama/app:$TAG\n";
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let flags = [&HOST[..], &["--api-includes"]].concat();
    let limit = "include limit 150 reached: 1 include(s) not read, first teama/ci-lib:f150.yml";
    let overflow = "100 more follow warning(s) not shown; each skipped use names its include";
    let human = run("w-limit-h", &files, &argv(false, &flags)).await;
    assert_eq!(human.files_api.len(), 150);
    let ws = warnings(&human.out.stderr);
    let unread = ws
        .iter()
        .filter(|w| w.contains(" could not be read (HTTP 404"));
    assert_eq!(unread.count(), 50, "{}", human.out.stderr);
    assert_eq!(ws.iter().filter(|w| **w == limit).count(), 1, "{ws:#?}");
    assert_eq!(ws.iter().filter(|w| **w == overflow).count(), 1, "{ws:#?}");
    assert_eq!(
        header_count(&human.out.stderr),
        ws.len(),
        "{}",
        human.out.stderr
    );
    let json = run("w-limit-j", &files, &argv(true, &flags)).await;
    let follow = json_follow(&json);
    assert_eq!(follow.len(), 52, "{follow:#?}");
    assert!(follow.iter().any(|w| w == limit), "{follow:#?}");
    assert!(follow.iter().any(|w| w == overflow), "{follow:#?}");
}

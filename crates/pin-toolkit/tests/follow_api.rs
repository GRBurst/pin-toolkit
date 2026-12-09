//! A1 (V1e1a.T27, T28; `docs/plans/v1e1a-follow-api.md` §G): the follow
//! over the GitLab Files API through the binary, against a wiremock GitLab.
//! Every run calls `assert_no_marker` (D502, §G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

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

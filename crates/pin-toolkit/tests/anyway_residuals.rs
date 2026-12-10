//! V1e1c.T27–T30: the residuals end to end (N3, spot N2, X1, tab retries,
//! `<local>`); each test's red is a planted revert of its production task.
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{ANYWAY_ALL, Run, Served, StubOpts, assert_no_marker, run_stub_with};

static NONE: [Served; 0] = [];

/// One `-v` run of `ci` under a repo config of `version = 1` and `keys`,
/// with `flags` added; the marker rule (§G.1b) holds on every sink.
async fn run_with(name: &str, ci: &str, keys: &str, flags: &[&str]) -> Run {
    let repo = format!("version = 1\n{keys}");
    let files = [(".gitlab-ci.yml", ci), (".pin-toolkit.toml", repo.as_str())];
    let mut argv = vec!["pin-toolkit", "-v"];
    argv.extend_from_slice(flags);
    let run = run_stub_with(name, &files, &[], &NONE, &argv, &StubOpts::default()).await;
    assert_no_marker(&run);
    run
}

/// The `-v` rows of a stdout: the lines that start with the file name.
fn rows_of(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with(".gitlab-ci.yml:"))
        .collect()
}

/// F1 (d)'s shape (H-1) with `TAG` read for two artifacts: the anchored
/// `image` is read again by `services: [*img]` (an alias: no editable
/// position), and job `b` reads `TAG` for another image.
const N3_CI: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: &img reg.example.com/app:$TAG\n  services: [*img]\nb:\n  image: reg.example.com/worker:$TAG\n";

/// N3 (D495; plan review M6): with `different-artifacts` on, the site
/// fixpoint clears `TAG`'s group because the use at line 4 cannot be
/// resolved. Its row names that site (`<file>:<line>`), not the conflict it
/// had at step 4; the status is the conflict's (`unresolved`), so the exit
/// code stays 1, run and `--check` alike (S13), and nothing is written.
#[tokio::test]
async fn n3_row_names_site() {
    for flags in [&[][..], &["--check"][..]] {
        let run = run_with("res-n3", N3_CI, ANYWAY_ALL, flags).await;
        let out = &run.out.stdout;
        assert_eq!(run.out.code, 1, "{flags:?}\n{out}{}", run.out.stderr);
        let rows = [
            ".gitlab-ci.yml:2  gitlab-ci:image  unresolved (resolved anyway needs every use at .gitlab-ci.yml:4 to be resolved anyway)  1.0 -> -  # reg.example.com/app:1.0  ($TAG used at .gitlab-ci.yml:4, .gitlab-ci.yml:7)",
            ".gitlab-ci.yml:4  gitlab-ci:service  skipped (no editable position: the value comes from an anchor or !reference)  reg.example.com/app:$TAG -> -  # reg.example.com/app:$TAG",
        ];
        assert_eq!(rows_of(out), rows, "{flags:?}\n{out}");
        assert!(
            out.contains("pinned: 0, ok: 0, updated: 0, skipped: 1, unresolved: 1"),
            "{out}"
        );
        assert!(!out.contains("different artifacts"), "{out}");
        assert_eq!(run.files[".gitlab-ci.yml"], N3_CI, "nothing written");
    }
}

/// Spot N2 (D496; P3): a flow list with an escaped image first and a plain
/// one second, both reading `$T`; A–C on. The first is refused (`edit site
/// has escapes`), so the line stays as it was, and the follower's row says
/// why it was not written instead of repeating the first's text.
const N2_CI: &str = "variables:\n  T: \"3.12\"\nj:\n  services: [\"docker.io/library/\\x61lpine:$T\", docker.io/library/python:$T]\n";

#[tokio::test]
async fn n2_follower_row() {
    let run = run_with("res-n2", N2_CI, ANYWAY_ALL, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let rows = [
        ".gitlab-ci.yml:4  gitlab-ci:service  skipped (edit site has escapes)  \"docker.io/library/\\x61lpine:$T\" -> -  # docker.io/library/alpine:3.12",
        ".gitlab-ci.yml:4  gitlab-ci:service  skipped (not written: another image on this line is refused (edit site has escapes))  docker.io/library/python:$T -> -  # docker.io/library/python:3.12",
    ];
    assert_eq!(rows_of(out), rows, "{out}");
    assert!(
        out.contains("pinned: 0, ok: 0, updated: 0, skipped: 2, unresolved: 0"),
        "{out}"
    );
    assert_eq!(
        run.files[".gitlab-ci.yml"], N2_CI,
        "the line is byte-identical"
    );
}

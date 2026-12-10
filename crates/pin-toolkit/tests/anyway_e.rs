//! V1e1c.T19–T22: case E variants end to end (S60 script-reader, artifacts
//! and tail variants; S62's rerun; E opt-in and bounded; S60, S7, D492, D615).
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{Run, StubOpts, assert_no_marker, digest_of, run_stub_with};

const H: &str = "registry.example.com/teama-docker-dev-local";
const UNSEEN_GLOBAL: &str = include_str!("fixtures/anyway-unseen/global-config.toml");
static NONE: [support::Served; 0] = [];

/// S5's shape (V rev. 7 M2): `APP_VERSION` is read by an image and by a
/// `script:` line (`docker push`), behind an unread include.
const SCRIPT_CI: &str = "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  APP_VERSION: \"2.4.1\"\napp:\n  image: registry.example.com/teama-docker-dev-local/app:$APP_VERSION\n  script:\n    - docker push registry.example.com/teama-docker-dev-local/app:$APP_VERSION-$CI_COMMIT_TAG\n";
/// The E key only: the script reader stays a conflict (`other-readers` off).
const SCRIPT_E: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"APP_VERSION\"\n";
/// The E key and `other-readers-match` for the same name.
const SCRIPT_E_OTHER: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"APP_VERSION\"\nother-readers-match = \"APP_VERSION\"\n";

/// One run of `ci` under the repo config `repo` (`-v`, the trusted-registry
/// global config), with `flags` added.
async fn run_with(name: &str, ci: &str, repo: &str, flags: &[&str]) -> Run {
    let files = [(".gitlab-ci.yml", ci), (".pin-toolkit.toml", repo)];
    let opts = StubOpts {
        global: Some(UNSEEN_GLOBAL),
        ..StubOpts::default()
    };
    let mut argv = vec!["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
    argv.extend_from_slice(flags);
    let run = run_stub_with(name, &files, &[], &NONE, &argv, &opts).await;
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

/// S60 script-reader variant (V rev. 7 M2): the unread include makes
/// `APP_VERSION` a case E name, but its `script:` reader keeps the
/// definition's group a conflict unless `other-readers-match` names it too.
/// Without it the definition row says `also used` (the fallback row, T12),
/// nothing is written, and the image keeps its VD5 row; with it the image
/// is pinned at its site and the script line stays as it was.
#[tokio::test]
async fn s60_script_reader_variant() {
    let run = run_with("s60-script-e", SCRIPT_CI, SCRIPT_E, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let first = [
        ".gitlab-ci.yml:5  gitlab-ci:image  skipped ($APP_VERSION is also used at .gitlab-ci.yml:9 (script))  2.4.1 -> -  # 2.4.1  ($APP_VERSION used at .gitlab-ci.yml:7)",
        ".gitlab-ci.yml:7  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false))  registry.example.com/teama-docker-dev-local/app:$APP_VERSION -> -  # registry.example.com/teama-docker-dev-local/app:$APP_VERSION",
    ];
    assert_eq!(rows_of(out), first, "{out}");
    assert!(
        out.contains("pinned: 0, ok: 0, updated: 0, skipped: 2, unresolved: 0"),
        "{out}"
    );
    assert_eq!(run.files[".gitlab-ci.yml"], SCRIPT_CI, "nothing written");

    let run = run_with("s60-script-both", SCRIPT_CI, SCRIPT_E_OTHER, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let d = digest_of(&format!("{H}/app:2.4.1"));
    let pinned = format!(
        ".gitlab-ci.yml:7  gitlab-ci:image  pinned  {H}/app:$APP_VERSION -> {H}/app:$APP_VERSION@{d}  # {H}/app:2.4.1  (resolved anyway: other-readers, unseen-include; $APP_VERSION)"
    );
    assert_eq!(rows_of(out), [pinned.as_str()], "{out}");
    assert!(
        out.contains("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0"),
        "{out}"
    );
    let want = SCRIPT_CI.replace(
        "app:$APP_VERSION\n",
        &format!("app:$APP_VERSION@{d}  # 2.4.1\n"),
    );
    assert_eq!(run.files[".gitlab-ci.yml"], want, "{out}");
}

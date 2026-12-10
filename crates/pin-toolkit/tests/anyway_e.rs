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
const SCRIPT_E: &str =
    "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"APP_VERSION\"\n";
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

/// S60's different-artifacts shape: `TAG` for two artifacts, an unread include.
const ARTIFACTS_CI: &str = "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.0\"\napp:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$TAG\n";
/// The E key only (its names: `REG`, `TAG`).
const ARTIFACTS_E: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"REG|TAG\"\n";
/// The A and E keys.
const ARTIFACTS_AE: &str = "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts-match = \"TAG\"\nunseen-include-match = \"REG|TAG\"\n";
/// The E key for `TAG` alone: `T2` is not enabled.
const TAIL_E: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"TAG\"\n";

/// S60 different-artifacts variant (V §5.9): `TAG` names two artifacts behind
/// an unread include. E alone keeps the conflict (`unresolved`, exit 1; the
/// uses keep their VD5 rows); with `different-artifacts` on too both uses are
/// pinned at their sites.
#[tokio::test]
async fn s60_artifacts_variant() {
    let run = run_with("s60-art-e", ARTIFACTS_CI, ARTIFACTS_E, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 1, "{out}{}", run.out.stderr);
    let conflict = ".gitlab-ci.yml:6  gitlab-ci:image  unresolved ($TAG is used for different artifacts: $REG/app:$TAG (.gitlab-ci.yml:8), $REG/tool:$TAG (.gitlab-ci.yml:10))  1.0 -> -  # 1.0  ($TAG used at .gitlab-ci.yml:8, .gitlab-ci.yml:10)";
    let vd5 = |line: usize, img: &str| {
        format!(
            ".gitlab-ci.yml:{line}  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false))  {img} -> -  # {img}"
        )
    };
    let rows = [
        conflict.to_string(),
        vd5(8, "$REG/app:$TAG"),
        vd5(10, "$REG/tool:$TAG"),
    ];
    assert_eq!(
        rows_of(out),
        rows.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert!(
        out.contains("pinned: 0, ok: 0, updated: 0, skipped: 2, unresolved: 1"),
        "{out}"
    );
    assert_eq!(run.files[".gitlab-ci.yml"], ARTIFACTS_CI, "nothing written");

    let run = run_with("s60-art-ae", ARTIFACTS_CI, ARTIFACTS_AE, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let (d_a, d_t) = (
        digest_of(&format!("{H}/app:1.0")),
        digest_of(&format!("{H}/tool:1.0")),
    );
    let pinned = |line: usize, art: &str, d: &str| {
        format!(
            ".gitlab-ci.yml:{line}  gitlab-ci:image  pinned  {art} -> {art}@{d}  # {H}/{}:1.0  (resolved anyway: different-artifacts, unseen-include; $REG, $TAG)",
            art.split('/').nth(1).unwrap().split(':').next().unwrap()
        )
    };
    let rows = [
        pinned(8, "$REG/app:$TAG", &d_a),
        pinned(10, "$REG/tool:$TAG", &d_t),
    ];
    assert_eq!(
        rows_of(out),
        rows.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert!(
        out.contains("pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0"),
        "{out}"
    );
    let want = ARTIFACTS_CI
        .replace("app:$TAG\n", &format!("app:$TAG@{d_a}  # 1.0\n"))
        .replace("tool:$TAG\n", &format!("tool:$TAG@{d_t}  # 1.0\n"));
    assert_eq!(run.files[".gitlab-ci.yml"], want, "{out}");
}

/// S60 digest variant (T20): `TAG` holds a digest (`pin_tag` `None`) and
/// every outcome is on: the conflict stays the step-4 row, exit 1, nothing
/// written.
#[tokio::test]
async fn s60_artifacts_digest_variant() {
    let d = digest_of(&format!("{H}/app:1.0"));
    let held = ARTIFACTS_CI.replace("TAG: \"1.0\"", &format!("TAG: \"1.0@{d}\""));
    let all = "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts = true\nother-readers = true\noutside-run = true\nunseen-include = true\n";
    let run = run_with("s60-art-digest", &held, all, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 1, "{out}{}", run.out.stderr);
    let row = format!(
        ".gitlab-ci.yml:6  gitlab-ci:image  unresolved ($TAG is used for different artifacts: $REG/app:$TAG (.gitlab-ci.yml:8), $REG/tool:$TAG (.gitlab-ci.yml:10))  1.0@{d} -> -  # 1.0@{d}  ($TAG used at .gitlab-ci.yml:8, .gitlab-ci.yml:10)"
    );
    assert_eq!(rows_of(out)[0], row, "{out}");
    assert_eq!(run.files[".gitlab-ci.yml"], held, "nothing written");
}

/// S60 tail variant (§O O2; plan review L7): `$T2/lib:$TAG` with `T2` at the
/// registry stub's host and path. `TAG` is the only enabled name, `T2` is
/// not, so the use stays VD5 and no registry request is made.
#[tokio::test]
async fn s60_tail_variant() {
    let ci = format!(
        "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  T2: \"{H}\"\n  TAG: \"1.0\"\nlib:\n  image: $T2/lib:$TAG\n"
    );
    let run = run_with("s60-tail", &ci, TAIL_E, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let row = format!(
        ".gitlab-ci.yml:8  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false))  $T2/lib:$TAG -> -  # $T2/lib:$TAG"
    );
    assert_eq!(rows_of(out), [row.as_str()], "{out}");
    assert!(
        run.requests.iter().all(|r| !r.contains(" /h/")),
        "{:?}",
        run.requests
    );
    assert_eq!(run.files[".gitlab-ci.yml"], ci, "nothing written");
}

/// S60's fixture behind `files`, E on for `REG|TAG` (the S60 repo config).
const UNSEEN_CI: &str = include_str!("fixtures/anyway-unseen/.gitlab-ci.yml");
const E_REPO: &str = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"REG|TAG\"\n";

/// S62's shape for case E (V rev. 7 R6-2, H1, L1): a pinned use-site literal
/// is maintained by later runs. Run 2 on the pinned file writes nothing and
/// reports `ok` with the suffix; `TAG` moved to 1.1 makes `--check` exit 1,
/// and a run re-pins the digest and the comment (no moved-tag reason); with E
/// off again the VD5 row shows, no request is made and the digest stays.
#[tokio::test]
async fn e_rerun_maintains_pin() {
    let r1 = run_with("e-rerun-1", UNSEEN_CI, E_REPO, &[]).await;
    assert_eq!(r1.out.code, 0, "{}", r1.out.stdout);
    let pinned = r1.files[".gitlab-ci.yml"].clone();
    let (d_a, d_l) = (
        digest_of(&format!("{H}/app:1.0")),
        digest_of(&format!("{H}/lit:1.0")),
    );
    let rerun = format!(
        "ok  $REG/app:$TAG@{d_a} -> -  # {H}/app:1.0@{d_a}  (resolved anyway: unseen-include; $REG, $TAG)"
    );
    let r2 = run_with("e-rerun-2", &pinned, E_REPO, &[]).await;
    let out = &r2.out.stdout;
    assert_eq!(r2.out.code, 0, "{out}{}", r2.out.stderr);
    let rows = [
        format!(".gitlab-ci.yml:9  gitlab-ci:image  {rerun}"),
        ".gitlab-ci.yml:11  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false))  $REG/tool:$T2 -> -  # $REG/tool:$T2".to_string(),
        format!(".gitlab-ci.yml:13  gitlab-ci:image  ok  $REG/lit:1.0@{d_l} -> -  # {H}/lit:1.0@{d_l}  (resolved anyway: unseen-include; $REG)"),
    ];
    assert_eq!(
        rows_of(out),
        rows.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert!(
        out.contains("pinned: 0, ok: 2, updated: 0, skipped: 1, unresolved: 0"),
        "{out}"
    );
    assert_eq!(
        r2.files[".gitlab-ci.yml"], pinned,
        "a second run writes nothing"
    );

    let bumped = pinned.replace("TAG: \"1.0\"", "TAG: \"1.1\"");
    let r3 = run_with("e-rerun-3", &bumped, E_REPO, &["--check"]).await;
    assert_eq!(r3.out.code, 1, "{}", r3.out.stdout);
    let r4 = run_with("e-rerun-4", &bumped, E_REPO, &[]).await;
    let out = &r4.out.stdout;
    assert_eq!(r4.out.code, 0, "{out}{}", r4.out.stderr);
    let d_1 = digest_of(&format!("{H}/app:1.1"));
    let row = format!(
        ".gitlab-ci.yml:9  gitlab-ci:image  pinned  $REG/app:$TAG@{d_a} -> $REG/app:$TAG@{d_1}  # "
    );
    let first = rows_of(out)[0];
    assert!(first.starts_with(&row), "{out}");
    assert!(
        first.ends_with("  (resolved anyway: unseen-include; $REG, $TAG)"),
        "{out}"
    );
    assert!(!out.contains("moved"), "{out}");
    let want = bumped.replace(
        &format!("app:$TAG@{d_a}  # 1.0"),
        &format!("app:$TAG@{d_1}  # 1.1"),
    );
    assert_eq!(r4.files[".gitlab-ci.yml"], want, "{out}");

    let after = r4.files[".gitlab-ci.yml"].clone();
    let r5 = run_with("e-rerun-5", &after, "version = 1\n", &[]).await;
    let out = &r5.out.stdout;
    assert_eq!(r5.out.code, 0, "{out}{}", r5.out.stderr);
    assert!(
        r5.requests.iter().all(|r| !r.contains(" /h/")),
        "{:?}",
        r5.requests
    );
    assert_eq!(r5.files[".gitlab-ci.yml"], after, "the digest stays");
    let app = rows_of(out)[0];
    assert!(
        app.starts_with(
            ".gitlab-ci.yml:9  gitlab-ci:image  skipped (include teama/ci-lib:lib.yml is not read"
        ),
        "{out}"
    );
    assert!(app.contains(&format!("$REG/app:$TAG@{d_1}")), "{out}");
}

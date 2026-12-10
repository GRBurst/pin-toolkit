//! V1e1c.T19–T22: case E variants end to end (S60 script-reader, artifacts
//! and tail variants; S62's rerun; E opt-in and bounded; S60, S7, D492, D615).
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{
    ANYWAY_ALL, Run, StubOpts, assert_no_marker, ceiling, digest_of, run_pass_repo, run_stub_with,
};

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

// ---- T22 corpora (copied from variables_anyway.rs: CORPORA and their Corpus)

/// A §G.1 corpus: its files (`{H}` stands for [`H`]) and the paths the run
/// names after `gitlab-ci` (empty: the whole repository).
struct Corpus {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    paths: &'static [&'static str],
}

const CI: &str = ".gitlab-ci.yml";
/// `{H}` in a corpus stands for this repository path.
const H: &str = "registry.example.com/teama-docker-dev-local";

/// S55: one variable, two artifacts on one flow line (case A).
const S55: Corpus = Corpus {
    name: "s55",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services: [{H}/api:$SVC_VERSION, {H}/worker:$SVC_VERSION]\n",
    )],
    paths: &[],
};
/// S55 as a block sequence: one comment per line.
const S55_BLOCK: Corpus = Corpus {
    name: "s55_block",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services:\n    - {H}/api:$SVC_VERSION\n    - {H}/worker:$SVC_VERSION\n",
    )],
    paths: &[],
};
/// S55 with two variables of different tags on one flow line.
const S55_AB: Corpus = Corpus {
    name: "s55_ab",
    files: &[(
        CI,
        "variables:\n  A: \"2.4.1\"\n  B: \"2.5.0\"\njob:\n  services: [{H}/api:$A, {H}/worker:$B]\n",
    )],
    paths: &[],
};
/// S56 (S5's shape): the image and a script push read `APP_VERSION` (case B).
const S56: Corpus = Corpus {
    name: "s56",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\n  script:\n    - docker push {H}/app:$APP_VERSION-$CI_COMMIT_TAG\n",
    )],
    paths: &[],
};
/// S18: `PUSH_ARGS` reads `$TAG` and a script reads `PUSH_ARGS`.
const S18: Corpus = Corpus {
    name: "s18",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n",
    )],
    paths: &[],
};
/// S19: `TC_IMAGE` reads `$TAG` and nothing reads `TC_IMAGE`.
const S19: Corpus = Corpus {
    name: "s19",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n",
    )],
    paths: &[],
};
/// S20: a sibling use that cannot be resolved (`$CI_COMMIT_TAG`).
const S20: Corpus = Corpus {
    name: "s20",
    files: &[(
        CI,
        "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-$CI_COMMIT_TAG\nb:\n  image: {H}/app:$V\n",
    )],
    paths: &[],
};
/// S35: `TAG` read by an image and by a service switched off by a rule.
const S35: Corpus = Corpus {
    name: "s35",
    files: &[
        (
            CI,
            "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\n  services:\n    - {H}/app:$TAG\n",
        ),
        (
            ".pin-toolkit.toml",
            "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:service\"\nstyle = \"off\"\n",
        ),
    ],
    paths: &[],
};
/// S57 (S37): `APP_VERSION` forwarded to the downstream project `teama/b`.
const S57: Corpus = Corpus {
    name: "s57",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n",
    )],
    paths: &[],
};
/// S38: S57 with a downstream branch that cannot be read.
const S38: Corpus = Corpus {
    name: "s38",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n    branch: feature\n",
    )],
    paths: &[],
};
/// S58 (S12): `TAG` is defined in a file outside the run (case C).
const S58: Corpus = Corpus {
    name: "s58",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S25: two artifacts and a definition outside the run (cases A and C).
const S25: Corpus = Corpus {
    name: "s25",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\nworker:\n  image: {H}/worker:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S61 (a): a template use, jobs that set `TAG` differently (rule 4).
const S61A: Corpus = Corpus {
    name: "s61a",
    files: &[(
        CI,
        ".tpl:\n  image: {H}/app:$TAG-alpine\na:\n  extends: .tpl\n  variables:\n    TAG: \"1.0\"\nb:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// S61 (b): `TAG` frozen by a conditional include (row 42).
const S61B: Corpus = Corpus {
    name: "s61b",
    files: &[
        (
            CI,
            "include:\n  - base.yml\n  - local: over.yml\n    rules:\n      - if: $X\njob:\n  image: {H}/app:$TAG\n",
        ),
        ("base.yml", "variables:\n  TAG: \"1.0\"\n"),
        ("over.yml", "variables:\n  TAG: \"2.0\"\n"),
    ],
    paths: &[],
};
/// S61 (c) (S44's run file): the only use is in a project include that is
/// not read.
const S61C: Corpus = Corpus {
    name: "s61c",
    files: &[(
        CI,
        "variables:\n  GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26\ninclude:\n  - project: teama/ci-templates\n    file: go.yml\n",
    )],
    paths: &[],
};
/// S61 (d): the definition already holds a digest; a script reads it.
const S61D: Corpus = Corpus {
    name: "s61d",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0@sha256:1111111111111111111111111111111111111111111111111111111111111111\"\na:\n  image: {H}/app:$TAG\n  script:\n    - echo $TAG\n",
    )],
    paths: &[],
};
/// S61 (e): a template extended by two jobs, one `TAG`, a script reader.
const S61E: Corpus = Corpus {
    name: "s61e",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n",
    )],
    paths: &[],
};
/// S61 (f): S61 (e) with job `b` overriding `TAG`.
const S61F: Corpus = Corpus {
    name: "s61f",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// The §G.3 lane control: `CTL_TAG` read by two artifacts (case A).
const CTL: Corpus = Corpus {
    name: "ctl",
    files: &[(
        CI,
        "variables:\n  CTL_TAG: \"1.0\"\nctl-a:\n  image: reg.example.com/ctl-a:$CTL_TAG\nctl-b:\n  image: reg.example.com/ctl-b:$CTL_TAG\n",
    )],
    paths: &[],
};

/// Every §G.1 corpus with a keys-off golden. Not S62's later-run input (it
/// changes by design, the opt-in exception), not S66 (T33's fixture) and
/// not S61F_BOTH (one test's variant of S61F).
const CORPORA: [Corpus; 19] = [
    S55, S55_BLOCK, S55_AB, S56, S18, S19, S20, S35, S57, S38, S58, S25, S61A, S61B, S61C, S61D,
    S61E, S61F, CTL,
];

/// The E key for every name, as a config line.
const E_LINE: &str = "unseen-include-match = \".*\"\n";

/// The modes every corpus runs in (as `variables_anyway.rs`).
const MODES: [(&str, &[&str]); 2] = [("default", &[]), ("no_variables", &["--no-variables"])];

/// `corpus`'s files with `{H}` expanded.
fn files_of(corpus: &Corpus) -> Vec<(&'static str, String)> {
    (corpus.files.iter())
        .map(|(rel, text)| (*rel, text.replace("{H}", H)))
        .collect()
}

/// `corpus` run (`gitlab-ci`, `extra`) with `table` appended to its
/// repository config: the exit code, stdout, stderr and every own file after
/// the run, as one text (the `redacted` scratch roots).
fn corpus_text(corpus: &Corpus, table: &str, extra: &[&str]) -> String {
    let mut files = files_of(corpus);
    match files
        .iter_mut()
        .find(|(rel, _)| *rel == ".pin-toolkit.toml")
    {
        Some((_, text)) => text.push_str(table),
        None => files.push((".pin-toolkit.toml", format!("version = 1\n{table}"))),
    }
    let before: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let args: Vec<&str> = std::iter::once("gitlab-ci")
        .chain(corpus.paths.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    let (out, after) = run_pass_repo(&before, &args);
    let mut text = format!(
        "exit {}\n--- stdout\n{}--- stderr\n{}",
        out.code, out.stdout, out.stderr
    );
    for (rel, now) in &after {
        if before.iter().any(|(b, _)| b == rel) {
            text.push_str(&format!("=== {rel}\n{now}"));
        }
    }
    redacted(&text)
}

/// The scratch roots of [`corpus_text`] as `<root>`.
fn redacted(text: &str) -> String {
    let at = regex::escape(&ceiling().to_string_lossy());
    let root = regex::Regex::new(&format!(r"{at}/pass-\d+-\d+")).unwrap();
    root.replace_all(text, "<root>").into_owned()
}

/// The `--json` variant of an extra argument list.
fn with_json<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    extra.iter().copied().chain(["--json"]).collect()
}

/// (i) (V1e1c.T22, plan review M1): on every §G.1 corpus (none has an unread
/// include) `unseen-include-match = ".*"` changes nothing: the same exit,
/// stdout, stderr, JSON and files as the same run without it, in both modes.
#[test]
fn e_off_changes_nothing() {
    let on = format!("{ANYWAY_ALL}{E_LINE}");
    for corpus in &CORPORA {
        for (mode, extra) in MODES {
            for extra in [extra.to_vec(), with_json(extra)] {
                let off = corpus_text(corpus, ANYWAY_ALL, &extra);
                // The `.pin-toolkit.toml` echo differs by the E line alone.
                let lent = corpus_text(corpus, &on, &extra).replace(E_LINE, "");
                assert_eq!(lent, off, "{} {mode} {extra:?}", corpus.name);
            }
        }
    }
}

/// (ii) E names `TAG` only: the S60 fixture's `lit` (`$REG/lit:1.0`, reads
/// `REG` alone) and `app` (reads `REG` too) keep their VD5 rows; nothing is
/// written and no registry request is made.
#[tokio::test]
async fn e_off_tag_only_keeps_vd5() {
    let repo = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \"TAG\"\n";
    let run = run_with("e-tag-only", UNSEEN_CI, repo, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let vd5 = "include teama/ci-lib:lib.yml is not read (no local copy; api-includes = false)";
    let rows = [
        format!(
            ".gitlab-ci.yml:9  gitlab-ci:image  skipped ({vd5})  $REG/app:$TAG -> -  # $REG/app:$TAG"
        ),
        format!(
            ".gitlab-ci.yml:11  gitlab-ci:image  skipped ({vd5})  $REG/tool:$T2 -> -  # $REG/tool:$T2"
        ),
        format!(
            ".gitlab-ci.yml:13  gitlab-ci:image  skipped ({vd5})  $REG/lit:1.0 -> -  # $REG/lit:1.0"
        ),
    ];
    assert_eq!(
        rows_of(out),
        rows.iter().map(String::as_str).collect::<Vec<_>>(),
        "{out}"
    );
    assert_eq!(run.files[".gitlab-ci.yml"], UNSEEN_CI, "nothing written");
    assert!(
        run.requests.iter().all(|r| !r.contains(" /h/")),
        "{:?}",
        run.requests
    );
}

/// S7 (VD66; §G.2): a run file whose `V16` doubles 16 times (2^16 leaves,
/// shared definitions), 100 globals read by 40 jobs of 20 script lines (the
/// `occdense` load), an unread include and E on for every name. The model
/// exceeds `limits.project-units` (its minimum, 100000): the image's row is
/// the exceeded reason, nothing is lent, pinned or looked up.
#[tokio::test]
async fn e_alias_bomb_bounded() {
    let mut ci = String::from(
        "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  V0: x\n",
    );
    for i in 1..=16usize {
        ci.push_str(&format!("  V{i}: \"$V{p}$V{p}\"\n", p = i - 1));
    }
    for k in 0..100 {
        ci.push_str(&format!("  W{k}: v\n"));
    }
    let reads: String = (0..100).map(|k| format!("$W{k} ")).collect();
    for j in 0..40 {
        ci.push_str(&format!("job{j}:\n  script:\n"));
        for _ in 0..20 {
            ci.push_str(&format!("    - \"{reads}\"\n"));
        }
    }
    ci.push_str("job:\n  image: $V16/app:1.0\n");
    let repo = "version = 1\n[pin.resolve-anyway]\nunseen-include-match = \".*\"\n";
    let run = run_with("e-bomb", &ci, repo, &["--project-units", "100000"]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let exceeded = "skipped (the project model exceeds its limit (raise limits.project-units))  $V16/app:1.0 -> -";
    let rows = rows_of(out);
    assert!(rows.iter().any(|r| r.contains(exceeded)), "{out}");
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("pinned") || r.contains("resolved anyway")),
        "{out}"
    );
    assert_eq!(run.files[".gitlab-ci.yml"], ci, "nothing written");
    assert!(
        run.requests.iter().all(|r| !r.contains(" /h/")),
        "{:?}",
        run.requests
    );
}

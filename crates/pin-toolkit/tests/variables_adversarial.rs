//! Adversarial tests at the binary level (V1d-2b Lane X1): wrong-digest
//! routes through aliases, `!reference`, `parallel: matrix` and includes.
//! Every test writes its shape (§G.1 of the V1d-2 plan) into a scratch
//! repo with `support::run_pass_repo`, checks the exact bytes of every file,
//! `support::assert_no_wrong_digest` (D407) and the exit code, and keeps
//! the control job `ctl` pinned. Also the unit tests of those helpers
//! (V1d2b.T1b).
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;

use pin_toolkit::Output;
use support::{assert_no_wrong_digest, check_no_wrong_digest, digest_of, run_pass_repo};

const APP: &str = "reg.example.com/app:1.0";
const LIB: &str = "reg.example.com/lib:1.0";
const CI: &str = ".gitlab-ci.yml";

/// The control job (delta review M2), appended to every `.gitlab-ci.yml`:
/// a job-scoped `variable`-class group that only the pass pins, at its
/// definition. With the pass off its line stays as written.
const CTL: &str =
    "ctl:\n  variables:\n    CTL_IMAGE: reg.example.com/ctl:1.0\n  image: $CTL_IMAGE\n";
const CTL_IMAGE: &str = "reg.example.com/ctl:1.0";

/// One run of a shape: the files before (`.gitlab-ci.yml` with [`CTL`]),
/// the output and the files after.
struct Ran {
    before: BTreeMap<String, String>,
    out: Output,
    after: BTreeMap<String, String>,
}

/// `text` with the control job when `file` is the CI file.
fn with_ctl(file: &str, text: &str) -> String {
    match file {
        CI => format!("{text}{CTL}"),
        _ => text.to_string(),
    }
}

/// Writes `files` (`.gitlab-ci.yml` gains [`CTL`]) and runs
/// `pin-toolkit <args…>` over them (`support::run_pass_repo`).
fn run_shape(files: &[(&str, &str)], args: &[&str]) -> Ran {
    let owned: Vec<(&str, String)> = (files.iter()).map(|(f, t)| (*f, with_ctl(f, t))).collect();
    let given: Vec<(&str, &str)> = owned.iter().map(|(f, t)| (*f, t.as_str())).collect();
    let (out, after) = run_pass_repo(&given, args);
    let before = (owned.into_iter())
        .map(|(f, t)| (f.to_string(), t))
        .collect();
    Ran { before, out, after }
}

impl Ran {
    /// D407 and the exact bytes: (2) every changed line is one of
    /// `readers` (author-derived: every job reading it, with its composed
    /// reference) or the control line, (1) every file equals `want` (files
    /// not named unchanged; `.gitlab-ci.yml` given without the control job,
    /// whose `CTL_IMAGE` line must be pinned), (3) the exit code.
    fn expect(&self, want: &[(&str, &str)], readers: &[(&str, usize, &[&str])], code: u8) {
        let ctl: &[&str] = &[CTL_IMAGE];
        let at = self.before[CI]
            .lines()
            .position(|l| l.contains("CTL_IMAGE: "));
        let mut all = readers.to_vec();
        all.push((CI, at.expect("the control job") + 1, ctl));
        let mut expected = self.before.clone();
        for (f, t) in want {
            expected.insert(f.to_string(), with_ctl(f, t));
        }
        let line = format!("CTL_IMAGE: {CTL_IMAGE}\n");
        let pinned = format!("CTL_IMAGE: {CTL_IMAGE}@{}\n", digest_of(CTL_IMAGE));
        let ci = expected.get_mut(CI).unwrap();
        *ci = ci.replace(&line, &pinned);
        let (stdout, stderr) = (&self.out.stdout, &self.out.stderr);
        assert_no_wrong_digest(&self.before, &self.after, &all);
        assert_eq!(self.after, expected, "stdout:\n{stdout}\nstderr:\n{stderr}");
        assert_eq!(self.out.code, code, "stdout:\n{stdout}\nstderr:\n{stderr}");
    }

    /// Some row at `at` (`<file>:<line>`) starts `<at>  <head>`, and no
    /// row there is `pinned` or `updated`.
    fn row(&self, at: &str, head: &str) {
        let stdout = &self.out.stdout;
        let rows: Vec<&str> = (stdout.lines())
            .filter(|l| l.starts_with(&format!("{at}  ")))
            .collect();
        let want = format!("{at}  {head}");
        assert!(
            rows.iter().any(|r| r.starts_with(&want)),
            "no row {want:?}:\n{stdout}"
        );
        let written = |r: &&&str| r.contains("  pinned  ") || r.contains("  updated  ");
        assert!(
            !rows.iter().any(|r| written(&r)),
            "written at {at}:\n{stdout}"
        );
    }
}

fn files(text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(".gitlab-ci.yml".to_string(), text.to_string())])
}

/// `a: {image: APP}` with `APP` pinned to `digest`.
fn pinned(digest: &str) -> BTreeMap<String, String> {
    files(&format!("a:\n  image: {APP}@{digest}\n"))
}

#[test]
fn assert_no_wrong_digest_rejects_foreign_digest() {
    let before = files(&format!("a:\n  image: {APP}\n"));
    let foreign = pinned(&digest_of("reg.example.com/lib:1.0"));
    let err = check_no_wrong_digest(&before, &foreign, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("is not the digest of")));
    let other_host = pinned(&digest_of("r2.example.com/app:1.0"));
    let err = check_no_wrong_digest(&before, &other_host, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err(), "the host is part of the reference");
    let two = check_no_wrong_digest(
        &before,
        &pinned(&digest_of(APP)),
        &[(".gitlab-ci.yml", 2, &[APP, "reg.example.com/lib:1.0"])],
    );
    assert!(two.is_err_and(|e| e.contains("is read as")));
}

#[test]
fn assert_no_wrong_digest_rejects_unlisted_change() {
    let before = files(&format!("a:\n  image: {APP}\n"));
    let after = pinned(&digest_of(APP));
    let err = check_no_wrong_digest(&before, &after, &[(".gitlab-ci.yml", 1, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("is not listed")));
    let grown = files(&format!("a:\n  image: {APP}\n\n"));
    assert!(check_no_wrong_digest(&before, &grown, &[]).is_err());
    let undigested = files(&format!("a:\n  image: {APP}  # x\n"));
    let err = check_no_wrong_digest(&before, &undigested, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("without a digest")));
}

#[test]
fn assert_no_wrong_digest_accepts_listed_pin() {
    let before = files(&format!("a:\n  image: {APP}\nb:\n  image: {APP}\n"));
    let d = digest_of(APP);
    let after = files(&format!("a:\n  image: {APP}@{d}\nb:\n  image: {APP}\n"));
    let readers: &[(&str, usize, &[&str])] = &[(".gitlab-ci.yml", 2, &[APP, APP])];
    assert_eq!(check_no_wrong_digest(&before, &after, readers), Ok(()));
    assert_eq!(check_no_wrong_digest(&before, &before, &[]), Ok(()));
}

/// The fake of `run_pass_repo` serves `digest_of` per host: a literal
/// image of each of two hosts gets its own digest (today's per-file path).
#[test]
fn run_pass_repo_serves_digest_of() {
    let text = "a:\n  image: r1.example.com/app:1.0\nb:\n  image: r2.example.com/app:1.0\n";
    let (out, after) = run_pass_repo(&[(".gitlab-ci.yml", text)], &["gitlab-ci"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let (r1, r2) = ("r1.example.com/app:1.0", "r2.example.com/app:1.0");
    assert_ne!(digest_of(r1), digest_of(r2));
    let want = format!(
        "a:\n  image: {r1}@{}\nb:\n  image: {r2}@{}\n",
        digest_of(r1),
        digest_of(r2)
    );
    assert_eq!(after[".gitlab-ci.yml"], want);
    let readers: &[(&str, usize, &[&str])] =
        &[(".gitlab-ci.yml", 2, &[r1]), (".gitlab-ci.yml", 4, &[r2])];
    assert_eq!(check_no_wrong_digest(&files(text), &after, readers), Ok(()));
}

// V1d2b.T22: aliases (D407).

/// W1 (V1d-1): one anchored scalar read through two variables by two
/// artifacts. Pinning `A` would give `lib` the `app` digest.
#[test]
fn adv_w1_alias_shared_definition() {
    let text = "variables:\n  A: &v \"1.0\"\n  B: *v\na:\n  image: reg.example.com/app:$A\nb:\n  image: reg.example.com/lib:$B\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    ran.expect(&[(CI, text)], &[(CI, 2, &[APP, LIB])], 1);
    let why = "unresolved ($A is used for different artifacts: reg.example.com/app:$A (.gitlab-ci.yml:5), reg.example.com/lib:$B (.gitlab-ci.yml:7))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// W2 (V1d-1): the anchored image is also read by a script through the
/// alias `B`: `A` is skipped, not pinned.
#[test]
fn adv_w2_alias_read_by_script() {
    let text = "variables:\n  A: &v reg.example.com/app:1.0\n  B: *v\na:\n  image: $A\nb:\n  script:\n    - echo $B\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    ran.expect(&[(CI, text)], &[(CI, 2, &[APP, "script of b: echo $B"])], 0);
    let why = "skipped ($B is also used at .gitlab-ci.yml:8 (script))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// W3b/W4 (V1d-1): the anchored `IMG` is aliased into `b`'s services,
/// where `b`'s own `REG` composes `r2…`; `a` reads `r1…`.
#[test]
fn adv_w3b_services_alias_other_scope() {
    let text = "variables:\n  REG: r1.example.com\n  IMG: &img \"$REG/app:1.0\"\na:\n  image: $IMG\nb:\n  variables:\n    REG: r2.example.com\n  services:\n    - *img\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["r1.example.com/app:1.0", "r2.example.com/app:1.0"];
    ran.expect(&[(CI, text)], &[(CI, 3, r)], 0);
    let why = "skipped (the reference is also used in job b, which cannot be resolved (no editable position: the value comes from an anchor or !reference))";
    ran.row(".gitlab-ci.yml:3", &format!("gitlab-ci:image  {why}"));
}

/// W3c (V1d-1): the template's anchored image is `IMG`'s value (read by
/// `a` with the global `REG`) and `c`'s image through `extends` (with
/// `c`'s `REG`).
#[test]
fn adv_w3c_template_alias_extends_override() {
    let text = "a:\n  image: $IMG\n.tpl:\n  image: &img \"$REG/app:1.0\"\nvariables:\n  REG: r1.example.com\n  IMG: *img\nc:\n  extends: .tpl\n  variables:\n    REG: r2.example.com\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["r1.example.com/app:1.0", "r2.example.com/app:1.0"];
    ran.expect(&[(CI, text)], &[(CI, 4, r)], 0);
    let why = "skipped (the reference is also used in job c, which cannot be resolved (the reference is also read through an alias at .gitlab-ci.yml:7))";
    ran.row(".gitlab-ci.yml:4", &format!("gitlab-ci:image  {why}"));
}

/// T45 PI (V1d-1): `a`'s use site is anchored and aliased into `b`'s
/// matrix, read by `b`'s script: an edit at `a` changes `b` too, so `a`'s
/// use is blocked (V1d2a.T5's mark).
#[test]
fn adv_pi_alias_of_use_site() {
    let text = "variables:\n  REG: r1.example.com\na:\n  image: &i \"$REG/app:1.0\"\nb:\n  parallel:\n    matrix:\n      - IMG:\n          - *i\n  script:\n    - docker pull $IMG\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["r1.example.com/app:1.0", "script of b: docker pull $IMG"];
    ran.expect(&[(CI, text)], &[(CI, 4, r)], 0);
    let why = "skipped (the reference is also read through an alias at .gitlab-ci.yml:9)";
    ran.row(".gitlab-ci.yml:4", &format!("gitlab-ci:image  {why}"));
}

// V1d2b.T23a: aliases in H-1's readers (D407; plan review M5).

/// `variables: {TAG: &t "1.0"}` and `a: {image: reg/app:$TAG}`: the head
/// of the H-1 shapes (T45 H-1), `TAG`'s scalar at line 2.
const H1_HEAD: &str = "variables:\n  TAG: &t \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n";

/// H-1 PA (V1d-1 T45): `TAG`'s anchored scalar is a matrix value of `b`,
/// whose image composes `lib`: pinning `TAG` gives `lib` the `app` digest.
#[test]
fn adv_h1_matrix_alias_of_definition() {
    let text = format!(
        "{H1_HEAD}b:\n  parallel:\n    matrix:\n      - VER:\n          - *t\n  image: reg.example.com/lib:$VER\n"
    );
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, LIB])], 0);
    let why = "skipped ($TAG is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// H-1 PB (V1d-1 T45): the alias is a `rules:variables` value of `b`.
#[test]
fn adv_h1_rules_variables_alias() {
    let text = format!(
        "{H1_HEAD}b:\n  rules:\n    - if: $X\n      variables:\n        VER: *t\n  image: reg.example.com/lib:$VER\n"
    );
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, LIB])], 0);
    let why = "skipped ($TAG is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// H-1 PC (V1d-1 final review l.74): the alias is a script line of `b`.
#[test]
fn adv_h1_script_alias() {
    let text = format!("{H1_HEAD}b:\n  script:\n    - *t\n");
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, "script of b: 1.0"])], 0);
    let why = "skipped ($TAG is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// H-1 PG (V1d-1 T45): the alias is a service's `variables` value (the
/// service container's environment); the service's own literal image is
/// pinned per file.
#[test]
fn adv_h1_services_variables_alias() {
    let text = format!(
        "{H1_HEAD}b:\n  script:\n    - x\n  services:\n    - name: reg.example.com/db:2.0\n      variables:\n        DB_TAG: *t\n"
    );
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    let db = "reg.example.com/db:2.0";
    let want = text.replace(db, &format!("{db}@{}", digest_of(db)));
    let readers: &[(&str, usize, &[&str])] = &[
        (CI, 2, &[APP, "service variable DB_TAG of b"]),
        (CI, 9, &[db]),
    ];
    ran.expect(&[(CI, &want)], readers, 0);
    let why = "skipped ($TAG is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// H-1 PH (V1d-1 T45): the alias is an include input, interpolated into
/// the included file's image (`lib`).
#[test]
fn adv_h1_include_inputs_alias() {
    let text = format!("{H1_HEAD}include:\n  - local: t.yml\n    inputs:\n      ver: *t\n");
    let t =
        "spec:\n  inputs:\n    ver:\n---\nlib:\n  image: reg.example.com/lib:$[[ inputs.ver ]]\n";
    let ran = run_shape(&[(CI, &text), ("t.yml", t)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, LIB])], 0);
    let why = "skipped ($TAG is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// H-1 realistic (V1d-1 T45): one Python version anchored for the matrix
/// of `test` (`python:3.12-slim`) and `build`'s image (`python:3.12`).
#[test]
fn adv_h1_realistic_python_matrix() {
    let text = "variables:\n  PY: &py \"3.12\"\ntest:\n  parallel:\n    matrix:\n      - V:\n          - *py\n          - \"3.11\"\n  image: python:$V-slim\nbuild:\n  image: python:$PY\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["python:3.12", "python:3.12-slim"];
    ran.expect(&[(CI, text)], &[(CI, 2, r)], 0);
    let why = "skipped ($PY is also used at ";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

// V1d2b.T23b: `!reference` and matrix (D407; plan review M5, M6).

/// W5 (V1d-1): `.vars`'s `A` is `a`'s `B` through `!reference` (read as
/// `lib`) and `c`'s `A` through `extends` (read as `app`).
#[test]
fn adv_w5_reference_variable() {
    let text = ".vars:\n  variables:\n    A: \"1.0\"\na:\n  variables:\n    B: !reference [.vars, variables, A]\n  image: reg.example.com/lib:$B\nc:\n  extends: .vars\n  image: reg.example.com/app:$A\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    ran.expect(&[(CI, text)], &[(CI, 3, &[LIB, APP])], 1);
    ran.row(".gitlab-ci.yml:3", "gitlab-ci:image  unresolved ");
}

/// `variables: {TAG: "1.0"}` and `a: {image: reg/app:$TAG}`: the head of
/// the `!reference` shapes, `TAG`'s scalar at line 2.
const REF_HEAD: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n";

/// H-1 PC2 (V1d-1 T45): a script line is `!reference [variables, TAG]`.
#[test]
fn adv_h1_script_reference() {
    let text = format!("{REF_HEAD}b:\n  script:\n    - !reference [variables, TAG]\n");
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, "script of b: 1.0"])], 0);
    ran.row(
        ".gitlab-ci.yml:2",
        "gitlab-ci:image  skipped ($TAG is also used at ",
    );
}

/// H-1 PC3 (V1d-1 final review l.75): `b`'s matrix value is
/// `!reference [variables, TAG]`, composed into `lib`.
#[test]
fn adv_h1_matrix_reference() {
    let text = format!(
        "{REF_HEAD}b:\n  parallel:\n    matrix:\n      - VER: !reference [variables, TAG]\n  image: reg.example.com/lib:$VER\n"
    );
    let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
    ran.expect(&[(CI, &text)], &[(CI, 2, &[APP, LIB])], 0);
    ran.row(
        ".gitlab-ci.yml:2",
        "gitlab-ci:image  skipped ($TAG is also used at ",
    );
}

/// PI-r (§G.1, M6; twin of V1d2a.T5's `reference_of_use_site_blocks`):
/// `b`'s script is `a`'s image through `!reference`, where `b`'s own `REG`
/// composes `r2…`: `a`'s use is blocked.
#[test]
fn adv_pi_reference_of_use_site() {
    let text = "variables:\n  REG: r1.example.com\na:\n  image: \"$REG/app:1.0\"\nb:\n  variables:\n    REG: r2.example.com\n  script:\n    - !reference [a, image]\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["r1.example.com/app:1.0", "r2.example.com/app:1.0"];
    ran.expect(&[(CI, text)], &[(CI, 4, r)], 0);
    ran.row(".gitlab-ci.yml:4", "gitlab-ci:image  skipped (");
}

/// Rule 4 (row 35b): one use site, the template's image, read by `a`
/// (`TAG` 1.0) and by each job of `b`'s matrix (`TAG` 2.0).
#[test]
fn adv_rule4_matrix_per_job() {
    let text = ".tpl:\n  image: reg.example.com/app:$TAG-alpine\na:\n  extends: .tpl\n  variables:\n    TAG: \"1.0\"\nb:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n  parallel:\n    matrix:\n      - ARCH: [amd64, arm64]\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &[
        "reg.example.com/app:1.0-alpine",
        "reg.example.com/app:2.0-alpine",
    ];
    let one: &[&str] = &["reg.example.com/app:1.0-alpine"];
    let two: &[&str] = &["reg.example.com/app:2.0-alpine"];
    ran.expect(&[(CI, text)], &[(CI, 2, r), (CI, 6, one), (CI, 10, two)], 1);
    ran.row(
        ".gitlab-ci.yml:2",
        "gitlab-ci:image  unresolved (resolves to different artifacts per job: ",
    );
}

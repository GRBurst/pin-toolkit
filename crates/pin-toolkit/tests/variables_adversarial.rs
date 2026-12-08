//! Adversarial tests at the binary level (V1d-2b Lane X1): wrong-digest
//! routes through aliases, `!reference`, `parallel: matrix` and includes.
//! Every test writes its shape (§G.1 of the V1d-2 plan) into a scratch
//! repo with `support::run_pass_repo`, checks the exact bytes of every file,
//! `support::assert_no_wrong_digest` (D407) and the exit code, and keeps
//! the control job `ctl` pinned. Also the unit tests of those helpers
//! (V1d2b.T1b).
#![cfg(all(unix, feature = "gitlab-ci"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{assert_no_wrong_digest, check_no_wrong_digest, digest_of, run_pass_repo};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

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

/// The registry of [`run_shape_gitlab`]: `support::run_pass_repo`'s
/// (`/h/{host}/v2/{repo}/manifests/{tag}` answers `digest_of`).
struct PerHost;

impl Respond for PerHost {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let found = (req.url.path().strip_prefix("/h/")).and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(manifest_digest(format!("{host}/{repo}:{tag}").as_bytes()))
        });
        match found {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

/// [`run_shape`] in a repository whose `origin` is
/// `https://gitlab.com/Group/app.git` and whose config lists `gitlab.com`
/// in `gitlab-hosts` (D339: `$CI_SERVER_FQDN` = `gitlab.com`,
/// `$CI_PROJECT_NAMESPACE` = `Group`), with GitLab at pin-gitlab-ci's fake (`common`: a tag-looking ref is a tag, anything
/// else a branch; ref `r` of project `p` is at `fake_hex("p@r", 40)`).
fn run_shape_gitlab(files: &[(&str, &str)], args: &[&str]) -> Ran {
    run_prepped(files, args, |root| {
        support::origin(root, "https://gitlab.com/Group/app.git");
        let hosts = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.com\"]\n";
        support::write(root, ".pin-toolkit.toml", hosts);
    })
}

/// [`run_shape`] with the fakes of [`run_shape_gitlab`], after `prep`
/// readies the scratch root (an origin, a config, a locked directory, a
/// link). What `prep` returns is held over the run and dropped before the
/// files are read back.
fn run_prepped<T>(files: &[(&str, &str)], args: &[&str], prep: impl FnOnce(&Path) -> T) -> Ran {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    let root = support::scratch_repo(&format!("adv-gl-{n}"));
    let before: BTreeMap<String, String> = (files.iter())
        .map(|(f, t)| (f.to_string(), with_ctl(f, t)))
        .collect();
    for (f, t) in &before {
        support::write(&root, f, t);
    }
    let held = prep(&root);
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let out = rt.block_on(async {
        let fakes = common::start_fakes().await;
        let registry = MockServer::start().await;
        Mock::given(path_regex(r"^/h/.+$"))
            .respond_with(PerHost)
            .mount(&registry)
            .await;
        let (uri, gitlab) = (registry.uri(), fakes.gitlab.uri());
        let tune = move |env: &mut ResolverEnv| {
            for host in support::PASS_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
            env.base_urls
                .gitlab
                .insert("gitlab.com".to_string(), gitlab);
        };
        support::run_tuned(&root, &argv, &[], tune).await
    });
    drop(held);
    let after = (before.keys())
        .map(|f| (f.clone(), std::fs::read_to_string(root.join(f)).unwrap()))
        .collect();
    Ran { before, out, after }
}

/// How the control job ends: pinned at its definition, or (a shape where
/// no group can be written) with its use's row, `<kind>  <status> (…`.
enum Ctl<'a> {
    Pinned,
    Row(&'a str),
}

impl Ran {
    /// D407 and the exact bytes: (2) every changed line is one of
    /// `readers` (author-derived: every job reading it, with its composed
    /// reference) or the control line, (1) every file equals `want` (files
    /// not named unchanged; `.gitlab-ci.yml` given without the control job,
    /// whose `CTL_IMAGE` line must be pinned), (3) the exit code.
    fn expect(&self, want: &[(&str, &str)], readers: &[(&str, usize, &[&str])], code: u8) {
        self.expect_full(&[], want, readers, code, Ctl::Pinned);
    }

    /// [`Ran::expect`] where the `(old, new)` text edits `moved` (a
    /// component's or include's commit, not an image) are expected (D407
    /// reads the files before with them applied), and the control job ends
    /// as `ctl` says.
    fn expect_full(
        &self,
        moved: &[(&str, &str)],
        want: &[(&str, &str)],
        readers: &[(&str, usize, &[&str])],
        code: u8,
        ctl: Ctl,
    ) {
        let mut base = self.before.clone();
        for text in base.values_mut() {
            for (old, new) in moved {
                *text = text.replace(old, new);
            }
        }
        let at = self.before[CI]
            .lines()
            .position(|l| l.contains("CTL_IMAGE: "));
        let at = at.expect("the control job") + 1;
        let mut all = readers.to_vec();
        let mut expected = self.before.clone();
        for (f, t) in want {
            expected.insert(f.to_string(), with_ctl(f, t));
        }
        if let Ctl::Pinned = ctl {
            all.push((CI, at, &[CTL_IMAGE]));
            let line = format!("CTL_IMAGE: {CTL_IMAGE}\n");
            let pinned = format!("CTL_IMAGE: {CTL_IMAGE}@{}\n", digest_of(CTL_IMAGE));
            let ci = expected.get_mut(CI).unwrap();
            *ci = ci.replace(&line, &pinned);
        }
        let (stdout, stderr) = (&self.out.stdout, &self.out.stderr);
        if std::env::var_os("ADV_SHOW").is_some() {
            eprintln!("stdout:\n{stdout}\nstderr:\n{stderr}");
        }
        assert_no_wrong_digest(&base, &self.after, &all);
        assert_eq!(self.after, expected, "stdout:\n{stdout}\nstderr:\n{stderr}");
        assert_eq!(self.out.code, code, "stdout:\n{stdout}\nstderr:\n{stderr}");
        if let Ctl::Row(head) = ctl {
            self.row(&format!("{CI}:{}", at + 1), head);
        }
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

// V1d2b.T23c: Part A routes: anchors, earlier pipelines, recorded tags
// (D407; V1d2b.T0: T22 H2, A.T4b, T22 M1, T26 L2).

/// T22 H2 G3 (twin of `reference_in_aliased_anchor_blocks`): a
/// `!reference` to `a`'s image sits at a use position inside the anchored
/// `.x`, which `*x` copies into `b`'s `variables` (no use position).
#[test]
fn adv_h2_reference_in_aliased_anchor() {
    let text = "variables:\n  REG: r1.example.com\na:\n  image: \"$REG/app:1.0\"\n.x: &x\n  image: !reference [a, image]\nb:\n  variables: *x\n  script:\n    - docker pull $image\n";
    let ran = run_shape(&[(CI, text)], &["gitlab-ci"]);
    let r: &[&str] = &["r1.example.com/app:1.0", "variable image of b"];
    ran.expect(&[(CI, text)], &[(CI, 4, r)], 0);
    let why = "skipped (the reference is also read through !reference at .gitlab-ci.yml:";
    ran.row(".gitlab-ci.yml:4", &format!("gitlab-ci:image  {why}"));
}

/// T22 H2 (twin of `nested_alias_of_use_site_blocks`): `*i` nested in
/// `&x`, copied by `*x` plainly, through `<<` and into a matrix, outside a
/// use position; `a`'s use is blocked in each.
#[test]
fn adv_h2_nested_alias_of_use_site() {
    let head = "variables:\n  REG: r1.example.com\na:\n  image: &i \"$REG/app:1.0\"\n";
    let twins = [
        ".x: &x\n  image: *i\nb:\n  variables: *x\n  script:\n    - docker pull $image\n",
        ".x: &x\n  image: *i\nb:\n  variables:\n    <<: *x\n  script:\n    - docker pull $image\n",
        ".x: &x\n  services:\n    - *i\nb:\n  parallel:\n    matrix:\n      - *x\n  script:\n    - docker pull $services\n",
    ];
    for tail in twins {
        let text = format!("{head}{tail}");
        let ran = run_shape(&[(CI, &text)], &["gitlab-ci"]);
        let r: &[&str] = &["r1.example.com/app:1.0", "variable of b"];
        ran.expect(&[(CI, &text)], &[(CI, 4, r)], 0);
        let why = "skipped (the reference is also read through an alias at .gitlab-ci.yml:";
        ran.row(".gitlab-ci.yml:4", &format!("gitlab-ci:image  {why}"));
    }
}

/// A.T4b (R-4, D384): `f.yml`'s `TAG` is read by `b`'s `!reference` in
/// the main pipeline and as `app` by `a` of a later (orphan) pipeline.
#[test]
fn adv_r4_reference_read_in_earlier_pipeline() {
    let f = ".vars:\n  variables:\n    TAG: \"1.0\"\nb:\n  script:\n    - !reference [.vars, variables, TAG]\n";
    let other = "include:\n  - local: .gitlab/ci/f.yml\na:\n  extends: .vars\n  image: reg.example.com/app:$TAG\nb:\n  script:\n    - x\n";
    let main = "include:\n  - local: .gitlab/ci/f.yml\n";
    let (fp, op) = (".gitlab/ci/f.yml", "o.gitlab-ci.yml");
    let ran = run_shape(&[(CI, main), (fp, f), (op, other)], &["gitlab-ci"]);
    ran.expect(&[(CI, main)], &[(fp, 3, &[APP, "script of b: 1.0"])], 0);
    ran.row(".gitlab/ci/f.yml:3", "gitlab-ci:image  skipped (");
}

/// The arguments of the GitLab runs.
const GL: &[&str] = &["gitlab-ci"];

/// A commit no ref of the GitLab fake is at.
const SHA_OLD: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// The control job's row when an include is not followed (no group can
/// be written in the file).
const NOT_FOLLOWED: Ctl = Ctl::Row("gitlab-ci:image  skipped (include ");

/// T22 M1: a component pinned to a commit with a recorded tag, its host
/// `$CI_SERVER_FQDN` (a pass use): the exact tag `1.2.0` now elsewhere →
/// blocked (moved); the branch `main` now elsewhere → re-pinned, comment
/// kept. The bytes equal those of the literal host (per file).
#[test]
fn adv_m1_component_commit_recorded_tag() {
    let main = common::fake_hex("g%2Fp@main", 40);
    for (tag, new, code) in [("1.2.0", SHA_OLD, 1), ("main", main.as_str(), 0)] {
        let text = format!("include:\n  - component: $CI_SERVER_FQDN/g/p/c@{SHA_OLD}  # {tag}\n");
        let ran = run_shape_gitlab(&[(CI, &text)], GL);
        let want = text.replace(SHA_OLD, new);
        ran.expect_full(&[(SHA_OLD, new)], &[(CI, &want)], &[], code, NOT_FOLLOWED);
        let literal = text.replace("$CI_SERVER_FQDN", "gitlab.com");
        let per_file = run_shape_gitlab(&[(CI, &literal)], GL);
        let same = ran.after[CI].replace("$CI_SERVER_FQDN", "gitlab.com");
        assert_eq!(same, per_file.after[CI], "{tag}: {}", per_file.out.stdout);
        assert_eq!(per_file.out.code, code, "{tag}: {}", per_file.out.stdout);
    }
}

/// T22 M1: an include `ref:` pinned to a commit with a recorded tag, its
/// project `$CI_PROJECT_NAMESPACE/shared` (a pass use): the branch `main`
/// now elsewhere → the `ref` re-pinned at its line, comment kept. (The
/// plan's `ref: $R` with `R` in `variables:` is row 38: GitLab does not
/// expand a CI-file variable in `include:`.)
#[test]
fn adv_m1_include_commit_recorded_tag() {
    let main = common::fake_hex("Group%2Fshared@main", 40);
    let text = format!(
        "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: {SHA_OLD}  # main\n    file: ci.yml\n"
    );
    let ran = run_shape_gitlab(&[(CI, &text)], GL);
    let want = text.replace(SHA_OLD, &main);
    ran.expect_full(&[(SHA_OLD, &main)], &[(CI, &want)], &[], 0, NOT_FOLLOWED);
}

/// T26 L2 at the binary: `component: $C  # 1.2.0` with `C:
/// "$CI_SERVER_FQDN/g/p/c@<sha>"  # main`. GitLab does not expand a
/// CI-file variable in `include:` (row 38), so neither tag is read and
/// nothing is written (the recorded tag at the version part's site is
/// B.T6's unit `recorded_tag_read_at_sha_site`). The alias twin (`.c: &c
/// "…@<sha>"  # main`, `component: *c  # 1.2.0`) has no editable position.
#[test]
fn adv_l2_recorded_tag_at_sha_site() {
    let text = format!(
        "include:\n  - component: $C  # 1.2.0\nvariables:\n  C: \"$CI_SERVER_FQDN/g/p/c@{SHA_OLD}\"  # main\n"
    );
    let ran = run_shape_gitlab(&[(CI, &text)], GL);
    ran.expect_full(&[], &[(CI, &text)], &[], 0, NOT_FOLLOWED);
    let why =
        "skipped ($C in include: (CI-file variables do not apply here; GitLab reads it as empty))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:component  {why}"));
    let text = format!(
        ".c: &c \"$CI_SERVER_FQDN/g/p/c@{SHA_OLD}\"  # main\ninclude:\n  - component: *c  # 1.2.0\n"
    );
    let ran = run_shape_gitlab(&[(CI, &text)], GL);
    ran.expect_full(&[], &[(CI, &text)], &[], 0, NOT_FOLLOWED);
    let why = "skipped (no editable position: the value comes from an anchor or !reference)";
    ran.row(".gitlab-ci.yml:1", &format!("gitlab-ci:component  {why}"));
}

/// The control job's row when no group can be written in the file and
/// its use is skipped (an include that cannot be followed).
const NOT_FOLLOWABLE: Ctl = Ctl::Row("gitlab-ci:image  skipped (include ");

/// R-2 P7 (strict default): `.gitlab/ci/*.yml` (§G.1's `ci/*.yml`, moved
/// into the run's files) is listed while `.gitlab/ci/sub/` cannot be read,
/// so the include is not followed and `a.yml`'s `TAG` (read as `lib` by
/// `b` and as `app` by `job`) is not written. The walk reports the
/// directory (exit 2).
#[test]
fn adv_r2_incomplete_glob() {
    let main = "include: '.gitlab/ci/*.yml'\nb:\n  image: reg.example.com/lib:$TAG\n";
    let a = "variables:\n  TAG: \"1.0\"\njob:\n  image: reg.example.com/app:$TAG\n";
    let sub = "c:\n  script:\n    - x\n";
    let (fa, fc) = (".gitlab/ci/a.yml", ".gitlab/ci/sub/c.yml");
    let mut locked = true;
    let ran = run_prepped(&[(CI, main), (fa, a), (fc, sub)], GL, |root| {
        let guard = support::lock(&root.join(".gitlab/ci/sub"));
        locked = guard.is_some();
        guard
    });
    if !locked {
        return;
    }
    let readers: &[(&str, usize, &[&str])] = &[(fa, 2, &[LIB, APP])];
    ran.expect_full(&[], &[(CI, main)], readers, 2, NOT_FOLLOWABLE);
    let why = "skipped (include .gitlab/ci/*.yml cannot be followed (the repository listing is incomplete))";
    ran.row(".gitlab-ci.yml:3", &format!("gitlab-ci:image  {why}"));
}

/// D348 at the binary: a glob that matches nothing is an include that
/// cannot be followed by default; with `--no-strict-resolution` it
/// includes nothing (as GitLab) and `TAG` resolves.
#[test]
fn adv_r2_lenient_no_match() {
    let main =
        "include: 'ci/*.yml'\nvariables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n";
    let ran = run_shape(&[(CI, main)], GL);
    ran.expect_full(&[], &[(CI, main)], &[(CI, 3, &[APP])], 0, NOT_FOLLOWABLE);
    let why = "skipped (include ci/*.yml cannot be followed (no file matches))";
    ran.row(".gitlab-ci.yml:5", &format!("gitlab-ci:image  {why}"));
    let ran = run_shape(&[(CI, main)], &["--no-strict-resolution", "gitlab-ci"]);
    let want = main.replace("\"1.0\"", &format!("\"1.0@{}\"", digest_of(APP)));
    ran.expect(&[(CI, &want)], &[(CI, 3, &[APP])], 0);
}

/// R-4 P6 (D384), both root orders: `f.yml`'s `TAG` is a definition only
/// in the pipeline without `g.yml` (read as `app` by `a`), and `*t` copies
/// it into `b`'s matrix in the other (`lib:1.0`); nothing is written there.
#[test]
fn adv_r4_alias_read_in_earlier_pipeline() {
    let f = "variables:\n  TAG: &t \"1.0\"\nb:\n  parallel:\n    matrix:\n      - VER: [*t]\n  image: reg.example.com/lib:$VER\n";
    let g = "variables:\n  TAG: \"2.0\"\n";
    let main = "include:\n  - local: .gitlab/ci/f.yml\n  - local: .gitlab/ci/g.yml\n";
    let other = "include:\n  - local: .gitlab/ci/f.yml\na:\n  image: reg.example.com/app:$TAG\nb:\n  parallel:\n    matrix:\n      - VER: [\"2\"]\n";
    let (ff, fg, lib2) = (
        ".gitlab/ci/f.yml",
        ".gitlab/ci/g.yml",
        "reg.example.com/lib:2",
    );
    for (first, second) in [(main, other), (other, main)] {
        let files = [(CI, first), ("o.gitlab-ci.yml", second), (ff, f), (fg, g)];
        let ran = run_shape(&files, GL);
        let o = if first == main { "o.gitlab-ci.yml" } else { CI };
        let readers: &[(&str, usize, &[&str])] = &[(ff, 2, &[APP, LIB]), (o, 8, &[lib2])];
        ran.expect(&[(CI, first)], readers, 0);
        let why = "skipped ($TAG is also used at .gitlab/ci/f.yml:2 (";
        ran.row(".gitlab/ci/f.yml:2", &format!("gitlab-ci:image  {why}"));
    }
}

/// Two pipelines (`.gitlab-ci.yml`, the orphan root `p2.gitlab-ci.yml`)
/// share `base.yml`'s `TAG`: pinned once when both read `app:1.0`,
/// unresolved (different artifacts) when the second reads `lib:1.0`.
#[test]
fn adv_orphan_shared_include() {
    let base = "variables:\n  TAG: \"1.0\"\n";
    let inc = "include:\n  - local: .gitlab/ci/base.yml\n";
    let main = format!("{inc}a:\n  image: reg.example.com/app:$TAG\n");
    let fb = ".gitlab/ci/base.yml";
    for (img, readers) in [(APP, &[APP][..]), (LIB, &[APP, LIB][..])] {
        let p2 = format!("{inc}b:\n  image: {}$TAG\n", img.trim_end_matches("1.0"));
        let files = [(CI, main.as_str()), ("p2.gitlab-ci.yml", &p2), (fb, base)];
        let ran = run_shape(&files, GL);
        let want = match readers.len() {
            1 => base.replace("\"1.0\"", &format!("\"1.0@{}\"", digest_of(APP))),
            _ => base.to_string(),
        };
        let code = u8::from(readers.len() > 1);
        ran.expect(&[(CI, &main), (fb, &want)], &[(fb, 2, readers)], code);
        if code == 1 {
            let why = "unresolved ($TAG is used for different artifacts: reg.example.com/app:$TAG (.gitlab-ci.yml:4), reg.example.com/lib:$TAG (p2.gitlab-ci.yml:4))";
            ran.row(".gitlab/ci/base.yml:2", &format!("gitlab-ci:image  {why}"));
        }
    }
}

/// Row 44 (§G.1 Trigger): the parent's `TAG` is forwarded to the child
/// pipeline, which reads it as `lib`; nothing is written, the parent's row
/// names the trigger and the child's says it is forwarded.
#[test]
fn adv_trigger_forwarding() {
    let main = "variables:\n  TAG: \"1.0\"\ndeploy:\n  trigger:\n    include: .gitlab/ci/child.yml\n    forward:\n      yaml_variables: true\nbuild:\n  image: reg.example.com/app:$TAG\n";
    let child = "job:\n  image: reg.example.com/lib:$TAG\n";
    let fc = ".gitlab/ci/child.yml";
    let ran = run_shape(&[(CI, main), (fc, child)], GL);
    ran.expect(&[(CI, main)], &[(CI, 2, &[APP, LIB])], 0);
    let why = "skipped ($TAG is also used at .gitlab-ci.yml:5 (forwarded to child pipeline .gitlab/ci/child.yml))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
    let why = "skipped ($TAG is forwarded from the parent pipeline (not modelled))";
    ran.row(".gitlab/ci/child.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// A.T12 R-6 (D382): `.gitlab/ci/.gitignore` is a link to a file listing
/// `over.yml`. The link is not read (one decision-7 warning), so the glob
/// includes `over.yml` as GitLab does and `TAG` is `2.0`: never written at
/// `a.yml` with `1.0`'s digest.
#[test]
fn adv_r6_unsafe_gitignore_glob() {
    let main = "include:\n  - local: '.gitlab/ci/*.yml'\na:\n  image: reg.example.com/app:$TAG\n";
    let a = "variables:\n  TAG: \"1.0\"\n";
    let over = "variables:\n  TAG: \"2.0\"\n";
    let (fa, fo) = (".gitlab/ci/a.yml", ".gitlab/ci/over.yml");
    let ran = run_prepped(&[(CI, main), (fa, a), (fo, over)], GL, |root| {
        support::write(root, "pats", "over.yml\n");
        let link = root.join(".gitlab/ci/.gitignore");
        std::os::unix::fs::symlink(root.join("pats"), link).unwrap();
    });
    let app2 = "reg.example.com/app:2.0";
    let want = over.replace("\"2.0\"", &format!("\"2.0@{}\"", digest_of(app2)));
    ran.expect(&[(CI, main), (fo, &want)], &[(fo, 2, &[app2])], 0);
    let warning = ".gitlab/ci/.gitignore: ignore file not read (a symbolic link)";
    let stderr = &ran.out.stderr;
    assert_eq!(stderr.matches(warning).count(), 1, "{stderr}");
}

/// V1d-1 checkpoint H1 (D377; twin of `conditional_fallback_reads_transitively`):
/// `worker`'s `TAG` is `$BASE` unless `rules:variables` sets it, so `BASE`
/// is read as `worker:1.0` too; nothing is written at `BASE`.
#[test]
fn adv_cp_h1_conditional_fallback_reads() {
    let text = "variables:\n  BASE: \"1.0\"\n  TAG: \"$BASE\"\napp:\n  image: reg.example.com/app:$BASE\nworker:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n  image: reg.example.com/worker:$TAG\n";
    let ran = run_shape(&[(CI, text)], GL);
    let worker = "reg.example.com/worker:1.0";
    let readers: &[(&str, usize, &[&str])] = &[(CI, 2, &[APP, worker]), (CI, 3, &[worker])];
    ran.expect(&[(CI, text)], readers, 0);
    let why = "skipped ($BASE is also used at .gitlab-ci.yml:11, which cannot be resolved ($TAG is set by rules:variables (.gitlab-ci.yml:10)))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// Checkpoint H1, matrix form (twin of `matrix_fallback_reads_transitively`):
/// the matrix `TAG` falls back to `$BASE`; nothing is written at `BASE`.
#[test]
fn adv_cp_h1_matrix_fallback_reads() {
    let text = "variables:\n  BASE: \"1.0\"\n  TAG: \"$BASE\"\napp:\n  image: reg.example.com/app:$BASE\nworker:\n  parallel:\n    matrix:\n      - TAG: [\"2\", \"3\"]\n  image: reg.example.com/worker:$TAG\n";
    let ran = run_shape(&[(CI, text)], GL);
    let worker = "reg.example.com/worker:1.0";
    let readers: &[(&str, usize, &[&str])] = &[(CI, 2, &[APP, worker]), (CI, 3, &[worker])];
    ran.expect(&[(CI, text)], readers, 0);
    let why = "skipped ($BASE is also used at .gitlab-ci.yml:10, which cannot be resolved ($TAG comes from parallel:matrix))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// T22 H1 (b) shape I (`inherit_rel`): `job` cuts the global variables in
/// `base.yml`, the conditionally included `over.yml` restores them; the
/// global `TAG` is not written.
#[test]
fn adv_h1i_inherit_true_conditional() {
    let main = "include:\n  - local: .gitlab/ci/base.yml\n  - local: .gitlab/ci/over.yml\n    rules:\n      - if: $X\nvariables:\n  TAG: \"1.0\"\n";
    let base = "job:\n  inherit:\n    variables: false\n  image: reg.example.com/app:$TAG-x\n";
    let over = "job:\n  inherit:\n    variables: true\n";
    let (fb, fo) = (".gitlab/ci/base.yml", ".gitlab/ci/over.yml");
    let ran = run_shape(&[(CI, main), (fb, base), (fo, over)], GL);
    ran.expect(&[(CI, main)], &[(CI, 7, &["reg.example.com/app:1.0-x"])], 0);
    let why = "skipped ($TAG is not overridden when .gitlab/ci/over.yml does not match)";
    ran.row(".gitlab/ci/base.yml:4", &format!("gitlab-ci:image  {why}"));
}

/// Delta review H2: `a`'s anchored literal is read through `*i` by
/// `IMG`, which `b` composes under another host; `a`'s line is not written
/// with `other.example.com/…`'s digest (overlapping edits).
#[test]
fn adv_anchored_literal_read_by_composed_use() {
    let text = "a:\n  image: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/$IMG\n";
    let ran = run_shape(&[(CI, text)], GL);
    let composed = "other.example.com/reg.example.com/app:1.0";
    ran.expect(&[(CI, text)], &[(CI, 2, &[APP, composed])], 1);
    let why = "unresolved (internal: overlapping edits)";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
    assert!(
        !ran.after[CI].contains(&digest_of(composed)),
        "{}",
        ran.after[CI]
    );
}

/// The repo config of delta review M1: `variables.TOOLS_IMAGE` is an
/// image path.
const TOOLS_PATH: &str =
    "version = 1\n[plugins.gitlab-ci]\nimage-paths = [\"variables.TOOLS_IMAGE\"]\n";

/// [`run_prepped`] with `config` as `.pin-toolkit.toml`.
fn run_config(files: &[(&str, &str)], args: &[&str], config: &str) -> Ran {
    run_prepped(files, args, |root| {
        support::write(root, ".pin-toolkit.toml", config)
    })
}

/// Delta review M1: `TOOLS_IMAGE` is an image path and a definition read
/// as `tools:1.0` and `tools:1.0-slim`; rule 1 refuses the group and its
/// line is not written (no per-file pin there either): one row. `b`'s
/// use keeps its own pin at its tail (`-slim@<tools:1.0-slim>`).
#[test]
fn adv_image_paths_def_refused_group_not_written() {
    let text = "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\na:\n  image: $TOOLS_IMAGE\nb:\n  image: $TOOLS_IMAGE-slim\n";
    let ran = run_config(&[(CI, text)], GL, TOOLS_PATH);
    let (tools, slim) = (
        "reg.example.com/tools:1.0",
        "reg.example.com/tools:1.0-slim",
    );
    let want = text.replace("-slim\n", &format!("-slim@{}\n", digest_of(slim)));
    let readers: &[(&str, usize, &[&str])] = &[(CI, 2, &[tools, slim]), (CI, 6, &[slim])];
    ran.expect(&[(CI, &want)], readers, 1);
    let at = ".gitlab-ci.yml:2  ";
    let rows = ran.out.stdout.lines().filter(|l| l.starts_with(at)).count();
    assert_eq!(rows, 1, "{}", ran.out.stdout);
    let why = "unresolved ($TOOLS_IMAGE is used for different artifacts: $TOOLS_IMAGE (.gitlab-ci.yml:4), $TOOLS_IMAGE-slim (.gitlab-ci.yml:6))";
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
}

/// Delta review M1: the image-path definition's only reader `b` cannot be
/// resolved (`$UNDEF`): its line is not written and its row names `b`.
#[test]
fn adv_image_paths_def_read_by_failed_use_not_written() {
    let text =
        "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\nb:\n  image: $TOOLS_IMAGE-$UNDEF\n";
    let ran = run_config(&[(CI, text)], GL, TOOLS_PATH);
    let b = "image of b: reg.example.com/tools:1.0-$UNDEF";
    ran.expect(
        &[(CI, text)],
        &[(CI, 2, &["reg.example.com/tools:1.0", b])],
        0,
    );
    let undef =
        "$UNDEF is not defined in the CI files (a settings, group, instance or run-time variable)";
    let why = format!(
        "skipped (the reference is also used in job b, which cannot be resolved ({undef}))"
    );
    ran.row(".gitlab-ci.yml:2", &format!("gitlab-ci:image  {why}"));
    ran.row(
        ".gitlab-ci.yml:4",
        &format!("gitlab-ci:image  skipped ({undef})"),
    );
}

// ---- V1d2b.T25c: checkpoint 2b H1 twins (D407; D385, D400) ----

/// The artifact `b` composes in the checkpoint 2b H1 shapes.
const MIRROR: &str = "other.example.com/mirror/reg.example.com/app:1.0";
/// The repo config of H1b: `reg.example.com/app:*` is ignored.
const IGNORE_APP: &str = "version = 1\n[plugins.gitlab-ci]\nignore = [\"reg.example.com/app:*\"]\n";

impl Ran {
    /// Checkpoint 2b H1: nothing but the control job is written (`a`'s
    /// line `site` keeps `reg.example.com/app:1.0`, `b`'s use line `use_at`
    /// is read as [`MIRROR`]), `MIRROR`'s digest is nowhere, and `IMG`'s
    /// group row at `site` is `skipped (why)`.
    fn h1_refused(&self, text: &str, site: usize, use_at: usize, why: &str) {
        self.h1_unwritten(text, site, use_at, &format!("({why})"));
    }

    /// [`Ran::h1_refused`] with the row's reason only starting with `why`.
    fn h1_unwritten(&self, text: &str, site: usize, use_at: usize, why: &str) {
        let readers: &[(&str, usize, &[&str])] =
            &[(CI, site, &[APP, MIRROR]), (CI, use_at, &[MIRROR])];
        self.expect(&[(CI, text)], readers, 0);
        assert!(
            !self.after[CI].contains(&digest_of(MIRROR)),
            "{}",
            self.after[CI]
        );
        self.row(
            &format!(".gitlab-ci.yml:{site}"),
            &format!("gitlab-ci:image  skipped {why}"),
        );
    }
}

/// H1a (default settings): `a` reads the anchored literal through `*i`
/// (no `$`), and `b` composes `IMG` under a mirror host.
#[test]
fn adv_alias_literal_reader_of_prefixed_use() {
    let text = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\na:\n  image: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
    let ran = run_shape(&[(CI, text)], GL);
    ran.h1_refused(
        text,
        2,
        8,
        "$IMG is also used at .gitlab-ci.yml:2 (read through an alias)",
    );
}

/// H1b: the anchor is `a`'s own image, which the repo config ignores.
#[test]
fn adv_anchored_literal_ignored_not_written() {
    let text = "a:\n  image: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
    let ran = run_config(&[(CI, text)], GL, IGNORE_APP);
    ran.h1_refused(
        text,
        2,
        6,
        "the reference is also used in .gitlab-ci.yml:2 (ignored)",
    );
}

/// H1b: the anchor is a `services` item of `a`, the `service` kind off.
#[test]
fn adv_anchored_literal_kind_off_not_written() {
    let text = "a:\n  services:\n    - &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
    let ran = run_shape(
        &[(CI, text)],
        &["--pin", "gitlab-ci:service=off", "gitlab-ci"],
    );
    ran.h1_refused(text, 3, 7, "the reference is also used in .gitlab-ci.yml:3 (pinning off by --pin gitlab-ci:service=off)");
}

/// H1b: `IMG` reads `a`'s ignored image through `!reference`; rule 2
/// (the `!reference` read is an occurrence) refuses the group before the
/// reserved site does (both layers hold it, §L.4).
#[test]
fn adv_reference_literal_ignored_not_written() {
    let text = "a:\n  image: reg.example.com/app:1.0\nvariables:\n  IMG: !reference [a, image]\nb:\n  image: other.example.com/mirror/$IMG\n";
    let ran = run_config(&[(CI, text)], GL, IGNORE_APP);
    let why = "$IMG is also used at .gitlab-ci.yml:2 (read through !reference)";
    ran.h1_refused(text, 2, 6, why);
}

/// Main's open question (T25c), image-path form: the configured image path
/// `variables.TOOLS_IMAGE` reads `.x.img`'s literal through an alias, then
/// through `!reference`, and `b` composes `IMG` (the same literal) under a
/// mirror host. The H1 fix covers `image:` positions only.
#[test]
fn adv_image_path_literal_reader_of_prefixed_use() {
    let alias = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: *i\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
    let reference = ".x:\n  img: reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: !reference [.x, img]\n  IMG: !reference [.x, img]\nb:\n  image: other.example.com/mirror/$IMG\n";
    for text in [alias, reference] {
        let ran = run_config(&[(CI, text)], GL, TOOLS_PATH);
        ran.h1_unwritten(text, 2, 7, "(");
    }
}

/// Main's open question (T25c), include form: the include's `ref` reads
/// `TAG`'s literal through an alias (then both through `!reference`), and
/// `a` reads `TAG` as its image's tag. The include is not followed, so
/// `a`'s use is skipped, and neither the image's digest nor the include's
/// commit is written at `TAG`'s line (strict and lenient).
#[test]
fn adv_include_ref_reader_of_tag_not_written() {
    let alias = "variables:\n  TAG: &r \"1.0\"\ninclude:\n  - project: g/p\n    ref: *r\n    file: /x.yml\na:\n  image: reg.example.com/app:$TAG\n";
    let reference = ".refs:\n  tag: \"1.0\"\nvariables:\n  TAG: !reference [.refs, tag]\ninclude:\n  - project: g/p\n    ref: !reference [.refs, tag]\n    file: /x.yml\na:\n  image: reg.example.com/app:$TAG\n";
    let reader: &[&str] = &[APP, "include ref of g/p: 1.0"];
    for (text, site, use_at) in [(alias, 2, 8), (reference, 2, 10)] {
        for args in [GL, &["--no-strict-resolution", "gitlab-ci"]] {
            let ran = run_shape_gitlab(&[(CI, text)], args);
            let readers: &[(&str, usize, &[&str])] = &[(CI, site, reader), (CI, use_at, &[APP])];
            ran.expect_full(&[], &[(CI, text)], readers, 0, NOT_FOLLOWABLE);
            let why = "gitlab-ci:image  skipped (include g/p";
            ran.row(&format!(".gitlab-ci.yml:{use_at}"), why);
        }
    }
}

/// The include entries of security review 2b's H1 (T35a): a `$` project and
/// a literal one share one `ref:` through an anchor.
const P1_GROUP: &str = "  - project: $CI_PROJECT_ROOT_NAMESPACE/ci-templates\n";
const P1_PLATFORM: &str = "  - project: platform/ci-templates\n";

/// H1 (T35a, security review 2b P1): the `$` entry anchors its `ref:` and the
/// literal `platform` entry reads it through an alias. The alias is a reader,
/// so the `$` entry's use fails (PI) and nothing is written: `Group`'s commit
/// would land where `platform` reads it.
#[test]
fn adv_include_ref_alias_reader_of_computed_project() {
    let text = format!(
        "include:\n{P1_GROUP}    ref: &tpl v3.1.0\n    file: /build.yml\n{P1_PLATFORM}    ref: *tpl\n    file: /deploy.yml\n"
    );
    let ran = run_shape_gitlab(&[(CI, &text)], GL);
    ran.expect_full(&[], &[(CI, &text)], &[], 0, NOT_FOLLOWED);
    let why = "skipped (the reference is also read through an alias at .gitlab-ci.yml:6)";
    ran.row(".gitlab-ci.yml:3", &format!("gitlab-ci:include  {why}"));
}

/// L1 (T35c, security review 2b): two literal include entries share one `ref:`
/// through an anchor, read by an alias at the other entry, either at its `ref`
/// or through a merge of the whole entry. `grp`'s commit at the anchor would
/// be read by `platform`: the anchored `ref` is skipped per file
/// (`--no-variables`) and in the pass, and nothing is written at it.
#[test]
fn adv_include_ref_anchor_read_by_another_literal_entry() {
    let by_ref = "include:\n  - project: grp/ci-templates\n    ref: &tpl v3.1.0\n    file: /build.yml\n  - project: platform/ci-templates\n    ref: *tpl\n    file: /deploy.yml\n";
    let by_merge = "include:\n  - &e\n    project: grp/ci-templates\n    ref: v3.1.0\n    file: /build.yml\n  - <<: *e\n    project: platform/ci-templates\n    file: /deploy.yml\n";
    let grp = common::fake_hex("grp%2Fci-templates@v3.1.0", 40);
    for (text, site, alias) in [(by_ref, 3, 6), (by_merge, 4, 6)] {
        for args in [GL, &["--no-variables", "gitlab-ci"]] {
            let ran = run_shape_gitlab(&[(CI, text)], args);
            let out = format!("{args:?}\n{}\n{}", ran.out.stdout, ran.out.stderr);
            assert!(!ran.after[CI].contains(&grp), "{out}");
            let at = |t: &str| t.lines().nth(site - 1).unwrap().to_string();
            assert_eq!(at(&ran.after[CI]), at(text), "{out}");
            let why = format!(
                "skipped (the reference is also read through an alias at .gitlab-ci.yml:{alias})"
            );
            ran.row(
                &format!(".gitlab-ci.yml:{site}"),
                &format!("gitlab-ci:include  {why}"),
            );
        }
    }
}

/// `text`'s include `ref` at line `site` is skipped for the alias at line
/// `alias`, in the pass and with `--no-variables`, and `sha` (the commit of
/// the anchored entry's project) is written nowhere.
fn include_ref_alias_skipped(text: &str, site: usize, alias: usize, sha: &str) {
    for args in [GL, &["--no-variables", "gitlab-ci"]] {
        let ran = run_shape_gitlab(&[(CI, text)], args);
        let out = format!("{args:?}\n{text}\n{}\n{}", ran.out.stdout, ran.out.stderr);
        assert!(!ran.after[CI].contains(sha), "{out}");
        let at = |t: &str| t.lines().nth(site - 1).unwrap().to_string();
        assert_eq!(at(&ran.after[CI]), at(text), "{out}");
        let why = format!(
            "skipped (the reference is also read through an alias at .gitlab-ci.yml:{alias})"
        );
        ran.row(
            &format!(".gitlab-ci.yml:{site}"),
            &format!("gitlab-ci:include  {why}"),
        );
    }
}

/// H1 (T39a, final review 2b): the `$` entry is anchored whole and a literal
/// entry copies it, by a merge (`<<: *e`, also in a flow entry) or a
/// sequence alias (`- *e`). The alias at the entry reads the anchored `ref`:
/// a reader, so the `$` entry's use fails (PI) and `Group/cli`'s commit is
/// not written where `platform` reads it (main wrote nothing here).
#[test]
fn adv_include_entry_alias_reads_computed_entry() {
    let entry = "    project: $CI_PROJECT_ROOT_NAMESPACE/cli\n    ref: v1.36.0\n    file: /x.yml\n";
    let merge = format!(
        "include:\n  - &e\n{entry}  - <<: *e\n    project: platform/ci-templates\n    file: /y.yml\n"
    );
    let seq = format!("include:\n  - &e\n{entry}  - *e\n");
    let flow = "include:\n  - &e {project: $CI_PROJECT_ROOT_NAMESPACE/cli, ref: v1.36.0, file: /x.yml}\n  - {<<: *e, project: platform/ci-templates, file: /y.yml}\n";
    let group = common::fake_hex("Group%2Fcli@v1.36.0", 40);
    for (text, site, alias) in [(&merge[..], 4, 6), (&seq[..], 4, 6), (flow, 2, 3)] {
        include_ref_alias_skipped(text, site, alias, &group);
    }
}

/// H2 (T39b, final review 2b): an alias in a job's `trigger: include:` entry
/// reads a literal include `ref` (its anchor, or its entry's through a merge
/// or a sequence alias): the child pipeline would read `grp`'s commit as
/// `platform`'s. A trigger include entry is an include entry (T35c).
#[test]
fn adv_include_ref_anchor_read_by_trigger_include() {
    let child = "child:\n  trigger:\n    include:\n";
    let by_ref = format!(
        "include:\n  - project: grp/ci-templates\n    ref: &tpl v3.1.0\n    file: /build.yml\n{child}      - project: platform/ci-templates\n        ref: *tpl\n        file: /child.yml\n"
    );
    let entry =
        "include:\n  - &e\n    project: grp/ci-templates\n    ref: v3.1.0\n    file: /build.yml\n";
    let by_merge = format!(
        "{entry}{child}      - <<: *e\n        project: platform/ci-templates\n        file: /child.yml\n"
    );
    let by_seq = format!("{entry}{child}      - *e\n");
    let grp = common::fake_hex("grp%2Fci-templates@v3.1.0", 40);
    for (text, site, alias) in [(&by_ref, 3, 9), (&by_merge, 4, 9), (&by_seq, 4, 9)] {
        include_ref_alias_skipped(text, site, alias, &grp);
    }
    // A `$` entry read the same way: a reader in the pass too (an alias
    // outside a use position reads every scalar it reaches).
    let computed = format!(
        "include:\n  - &e\n    project: $CI_PROJECT_ROOT_NAMESPACE/cli\n    ref: v1.36.0\n    file: /x.yml\n{child}      - <<: *e\n        project: platform/ci-templates\n"
    );
    let group = common::fake_hex("Group%2Fcli@v1.36.0", 40);
    include_ref_alias_skipped(&computed, 4, 9, &group);
}

/// S-M1 (T39g, spot-check of the T39 fixes): an anchored literal include
/// `ref` read by an alias anywhere, not only at another include entry, is not
/// pinned: a global or job variable `R: *tpl` that a child's `trigger:
/// include:` entry reads (`ref: $R`) would include `platform` at `grp`'s
/// commit, and a variable read nowhere else would change as a side effect.
#[test]
fn adv_include_ref_anchor_read_by_any_alias() {
    let head =
        "include:\n  - project: grp/ci-templates\n    ref: &tpl v3.1.0\n    file: /build.yml\n";
    let trigger = "  trigger:\n    include:\n      - project: platform/ci-templates\n        ref: $R\n        file: /child.yml\n";
    let global = format!("{head}variables:\n  R: *tpl\nchild:\n{trigger}");
    let job = format!("{head}child:\n  variables:\n    R: *tpl\n{trigger}");
    let unread = format!("{head}variables:\n  X: *tpl\n");
    let grp = common::fake_hex("grp%2Fci-templates@v3.1.0", 40);
    for (text, alias) in [(&global, 6), (&job, 7), (&unread, 6)] {
        include_ref_alias_skipped(text, 3, alias, &grp);
    }
    // A `$` entry read the same way: the pass's reader rule (PI) already holds.
    let computed = unread.replace("grp/ci-templates", "$CI_PROJECT_ROOT_NAMESPACE/cli");
    let group = common::fake_hex("Group%2Fcli@v3.1.0", 40);
    include_ref_alias_skipped(&computed, 3, 6, &group);
}

/// H1 (T35a, security review 2b P1R): the literal `platform` entry anchors its
/// `ref:` and the `$` entry reads it through an alias. The `$` entry's use
/// sits at the anchor's site, yet it must not take `platform`'s per-file
/// target (no editable position): `Group`'s commit is never written there.
#[test]
fn adv_include_ref_alias_use_claims_literal_entry() {
    let text = format!(
        "include:\n{P1_PLATFORM}    ref: &tpl v3.1.0\n    file: /deploy.yml\n{P1_GROUP}    ref: *tpl\n    file: /build.yml\n"
    );
    let ran = run_shape_gitlab(&[(CI, &text)], GL);
    let group = common::fake_hex("Group%2Fci-templates@v3.1.0", 40);
    let out = format!("{}\n{}", ran.out.stdout, ran.out.stderr);
    assert!(!ran.after[CI].contains(&group), "{out}");
    // L1 (T35c): `platform`'s commit is not written either (the alias reads it).
    let line = ran.after[CI].lines().nth(2).unwrap().to_string();
    assert_eq!(line, "    ref: &tpl v3.1.0", "{out}");
    let why = "skipped (no editable position: the value comes from an anchor or !reference)";
    let row = format!(".gitlab-ci.yml:3  gitlab-ci:include  {why}");
    assert!(ran.out.stdout.lines().any(|l| l.starts_with(&row)), "{out}");
}

/// S-L1 (V1d3.T23, D424; record-only): a trigger include entry whose `ref:`
/// is `!reference [include, ref]`, read from a top-level `include:` that is a
/// **single mapping**, (i) of the same project, (ii) of another one. Nothing
/// is built for it: GitLab deletes `:include` before it resolves tags
/// (`Gitlab::Ci::Config::External::Processor#perform` ends with
/// `remove_include_keyword!`, and `lib/gitlab/ci/config.rb` `build_config`
/// runs `Tags::Resolver` on that result), so `!reference [include, ref]` is
/// a config error in GitLab and the pinned commit is never consumed; and
/// our scan's `Node::Tagged` carries no arguments (`pin-core/src/yaml.rs`),
/// so the rule could not be built per file (D376) without touching the scan.
/// This documents today's output, in both modes: the entry is pinned at its
/// `ref` with the tag as comment, the `!reference` line is left as written
/// and has no row, and the control job's use is skipped (the include is not
/// followed).
#[test]
fn sl1_reference_of_single_mapping_include_ref() {
    let sha = common::fake_hex("gitlab-org%2Fcli@v1.36.0", 40);
    let (old, new) = ("  ref: v1.36.0\n", format!("  ref: {sha}  # v1.36.0\n"));
    for project in ["gitlab-org/cli", "other/proj"] {
        let text = format!(
            "include:\n  project: gitlab-org/cli\n{old}  file: /x.yml\nchild:\n  trigger:\n    include:\n      - project: {project}\n        ref: !reference [include, ref]\n        file: /child.yml\n"
        );
        let want = text.replace(old, &new);
        for args in [GL, &["--no-variables", "gitlab-ci"]] {
            let ran = run_shape_gitlab(&[(CI, &text)], args);
            let out = format!("{project} {args:?}\n{}\n{}", ran.out.stdout, ran.out.stderr);
            ran.expect_full(&[(old, &new)], &[(CI, &want)], &[], 0, NOT_FOLLOWED);
            let row =
                format!(".gitlab-ci.yml:3  gitlab-ci:include  pinned  v1.36.0 -> {sha}  # v1.36.0");
            assert!(ran.out.stdout.lines().any(|l| l == row), "{out}");
            // No row at the `!reference` line (9): the entry is not a use.
            assert!(!ran.out.stdout.contains(".gitlab-ci.yml:9 "), "{out}");
        }
    }
}

//! Adversarial tests at the binary level (V1d-2b Lane X2): wrong-digest
//! routes through `extends:`, templates, conditional includes and the
//! merge of group and per-file edits. Every test writes its shape (§G.1
//! of the V1d-2 plan) with `support::run_pass_repo`, checks the exact
//! bytes of every file, `support::assert_no_wrong_digest` (D407) and the
//! exit code, and keeps the control job `ctl` pinned.
//!
//! Every file of a shape is passed on the command line, so each one is a
//! run file of the pass (a definition in a context file is never written,
//! which would make "nothing written there" vacuous). The readers given to
//! `assert_no_wrong_digest` are derived from GitLab's semantics by hand:
//! for a line read in two pipelines (a conditional include matched or
//! not) every reference any job composes from it is listed.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{assert_no_wrong_digest, digest_of, run_pass_repo, run_tuned, scratch_repo, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const MAIN: &str = ".gitlab-ci.yml";

/// The control job (delta review M2): a `variable`-class group only the
/// pass writes, at its definition; job-scoped, so it shares nothing with a
/// shape's global variables. Appended to every shape's `.gitlab-ci.yml`.
const CTL: &str =
    "ctl:\n  variables:\n    CTL_IMAGE: reg.example.com/ctl:1.0\n  image: $CTL_IMAGE\n";
const CTL_REF: &str = "reg.example.com/ctl:1.0";

/// A non-image reader (a script) of a line: no digest may land there.
const SCRIPT: &str = "script: echo $TAG";

const APP1: &str = "reg.example.com/app:1.0";
const LIB1: &str = "reg.example.com/lib:1.0";

/// `.gitlab-ci.yml` including `base.yml` and, when `$X` is set, `over.yml`
/// (the R-1/R-3 header of §G.1).
const R3_INCLUDE: &str =
    "include:\n  - base.yml\n  - local: over.yml\n    rules:\n      - if: $X\n";

/// One run of a shape.
struct Run {
    out: Output,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
}

/// Runs `pin-toolkit gitlab-ci <every file>` over `files` (the first is
/// `.gitlab-ci.yml`; the control job is appended to it).
fn run(files: &[(&str, &str)]) -> Run {
    run_with(files, &[])
}

/// [`run`] with `extra` arguments before the file list.
fn run_with(files: &[(&str, &str)], extra: &[&str]) -> Run {
    run_by(files, extra, run_pass_repo)
}

/// Writes the files, runs the args and returns the output and the files
/// after (`support::run_pass_repo` or [`run_gitlab_repo`]).
type Exec = fn(&[(&str, &str)], &[&str]) -> (Output, BTreeMap<String, String>);

/// [`run_with`] through `exec`.
fn run_by(files: &[(&str, &str)], extra: &[&str], exec: Exec) -> Run {
    assert_eq!(files[0].0, MAIN);
    let files: Vec<(String, String)> = (files.iter())
        .map(|&(rel, text)| match rel == MAIN {
            true => (rel.to_string(), format!("{text}{CTL}")),
            false => (rel.to_string(), text.to_string()),
        })
        .collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(r, t)| (&r[..], &t[..])).collect();
    let mut args = vec!["gitlab-ci"];
    args.extend(extra);
    args.extend(refs.iter().map(|(r, _)| *r));
    let (out, after) = exec(&refs, &args);
    let before = files.into_iter().collect();
    Run { out, before, after }
}

impl Run {
    /// The 1-based line of the control's definition.
    fn ctl_line(&self) -> usize {
        let main = &self.before[MAIN];
        1 + main.lines().position(|l| l.contains("CTL_IMAGE:")).unwrap()
    }

    fn report(&self) -> String {
        format!(
            "exit {}\n--- stdout\n{}--- stderr\n{}",
            self.out.code, self.out.stdout, self.out.stderr
        )
    }

    /// (1) every file's bytes: `before` with the control pinned and each
    /// `(file, old, new)` replaced (once, `old` unique in the file); (2)
    /// `assert_no_wrong_digest` with `readers` plus the control's line;
    /// (3) the exit code; and the control's row `pinned`.
    fn check(&self, code: u8, edits: &[(&str, &str, &str)], readers: &[(&str, usize, &[&str])]) {
        let ctl = format!("CTL_IMAGE: {CTL_REF}");
        let pinned = format!("{ctl}@{}", digest_of(CTL_REF));
        let mut all = vec![(MAIN, &ctl[..], &pinned[..])];
        all.extend_from_slice(edits);
        self.check_files(code, &all, readers);
        let row = format!("{MAIN}:{}  gitlab-ci:image  pinned  ", self.ctl_line());
        let report = self.report();
        assert!(self.rows().iter().any(|r| r.starts_with(&row)), "{report}");
    }

    /// [`Run::check`] for a shape where no group can be written (every use
    /// fails): `edits` only (literal pins), and the control's row, at its
    /// use, is exactly `skipped (<reason>)`, a text only the pass gives it.
    fn check_blocked(
        &self,
        code: u8,
        edits: &[(&str, &str, &str)],
        readers: &[(&str, usize, &[&str])],
        reason: &str,
    ) {
        self.check_files(code, edits, readers);
        let line = self.ctl_line() + 1; // a failed use's row is at the use
        let row = format!(
            "{MAIN}:{line}  gitlab-ci:image  skipped ({reason})  $CTL_IMAGE -> -  # $CTL_IMAGE"
        );
        let report = self.report();
        assert!(self.rows().contains(&&row[..]), "{row}\n{report}");
    }

    fn check_files(
        &self,
        code: u8,
        edits: &[(&str, &str, &str)],
        readers: &[(&str, usize, &[&str])],
    ) {
        let report = self.report();
        let mut want = self.before.clone();
        for &(file, old, new) in edits {
            let text = &want[file];
            assert_eq!(text.matches(old).count(), 1, "{file}: {old:?} not unique");
            let text = text.replace(old, new);
            want.insert(file.to_string(), text);
        }
        for (file, text) in &want {
            assert_eq!(&self.after[file], text, "{file}\n{report}");
        }
        let ctl_reader: &[&str] = &[CTL_REF];
        let mut all = vec![(MAIN, self.ctl_line(), ctl_reader)];
        all.extend_from_slice(readers);
        assert_no_wrong_digest(&self.before, &self.after, &all);
        assert_eq!(self.out.code, code, "{report}");
    }

    /// The report rows of gitlab-ci.
    fn rows(&self) -> Vec<&str> {
        let rows = self.out.stdout.lines();
        rows.filter(|l| l.contains("  gitlab-ci:")).collect()
    }

    /// A row at `at` (`f:l`) with `status (reason)`, whatever reference
    /// it names.
    fn assert_row(&self, at: &str, status: &str, reason: &str) {
        let head = format!("{at}  gitlab-ci:");
        let what = format!("  {status} ({reason})  ");
        let hit = |r: &&str| r.starts_with(&head) && r.contains(&what);
        assert!(
            self.rows().iter().any(hit),
            "{at}:{what}\n{}",
            self.report()
        );
    }

    /// The exit-1 cause of a shape: rule 1 refuses the group at `at`.
    fn assert_different_artifacts(&self, at: &str) {
        let head =
            format!("{at}  gitlab-ci:image  unresolved ($TAG is used for different artifacts: ");
        let hit = |r: &&str| r.starts_with(&head);
        assert!(self.rows().iter().any(hit), "{head}\n{}", self.report());
    }

    /// No row at `at` is `pinned` or `updated`.
    fn assert_not_pinned(&self, at: &str) {
        let head = format!("{at}  gitlab-ci:");
        let bad = |r: &&str| {
            r.starts_with(&head) && (r.contains("  pinned  ") || r.contains("  updated  "))
        };
        assert!(!self.rows().iter().any(bad), "{at}\n{}", self.report());
    }
}

// ---------------------------------------------------------------- T24a

/// H-2 (V1d-1 T45; `conditional_override_reader_blocks`): `ci/arm.yml`,
/// included after `base.yml` when `$ARM` is set, replaces `base.yml`'s
/// `IMAGE`; unmatched, `build` pulls `app:$VERSION`, matched
/// `app-arm:$VERSION`, and `other` reads `VERSION` as `lib`: a pin at
/// `VERSION` breaks at least one of them.
///
/// Guard, §G.1's spelling: there `IMAGE` is defined in `.gitlab-ci.yml`
/// itself, which GitLab merges over every include, so `ci/arm.yml`'s
/// `IMAGE` never applies and `VERSION` is read as `app` alone: pinned.
#[test]
fn adv_h2_conditional_override_reads_definition() {
    const ARM: &str = "variables:\n  IMAGE: registry.example.com/app-arm:$VERSION\n";
    const VERSION: &str =
        "variables:\n  VERSION: \"1.0\"\n  IMAGE: registry.example.com/app:$VERSION\n";
    let (app, arm) = (
        "registry.example.com/app:1.0",
        "registry.example.com/app-arm:1.0",
    );
    let main = "include:\n  - base.yml\n  - local: ci/arm.yml\n    rules:\n      - if: $ARM\n\
        build:\n  image: $IMAGE\nother:\n  image: registry.example.com/lib:$VERSION\n";
    let r = run(&[(MAIN, main), ("base.yml", VERSION), ("ci/arm.yml", ARM)]);
    let version: &[&str] = &[app, arm, "registry.example.com/lib:1.0"];
    let image: &[&str] = &[app];
    r.check(0, &[], &[("base.yml", 2, version), ("base.yml", 3, image)]);
    r.assert_not_pinned("base.yml:2");

    // T39e (acceptance 2b, G08): `ci/arm.yml`'s `IMAGE` reads no
    // `VERSION`, so only the replaced `IMAGE` (`Shadowed.values`) reads it
    // as `app`; without that read `VERSION` looks read as `lib` alone.
    let arm2 = "variables:\n  IMAGE: registry.example.com/app-arm:2.0\n";
    let r = run(&[(MAIN, main), ("base.yml", VERSION), ("ci/arm.yml", arm2)]);
    let version: &[&str] = &[app, "registry.example.com/lib:1.0"];
    r.check(0, &[], &[("base.yml", 2, version), ("base.yml", 3, image)]);
    r.assert_not_pinned("base.yml:2");

    let main = format!(
        "{VERSION}include:\n  - local: ci/arm.yml\n    rules:\n      - if: $ARM\n\
        build:\n  image: $IMAGE\n"
    );
    let r = run(&[(MAIN, &main), ("ci/arm.yml", ARM)]);
    let pinned = format!("VERSION: \"1.0@{}\"", digest_of(app));
    let version: &[&str] = &[app];
    r.check(
        0,
        &[(MAIN, "VERSION: \"1.0\"", &pinned)],
        &[(MAIN, 2, version)],
    );
}

/// H-2 PD (final review l.133): `over.yml` replaces `job`'s `IMG: lib:$TAG`
/// by `app:$TAG`; unmatched, `job` pulls `lib` with the global `TAG`, which
/// `other` reads as `app`.
#[test]
fn adv_h2_job_variable_override() {
    let main = format!(
        "{R3_INCLUDE}variables:\n  TAG: \"1.0\"\nother:\n  image: reg.example.com/app:$TAG\n"
    );
    let base = "job:\n  variables:\n    IMG: reg.example.com/lib:$TAG\n  image: $IMG\n";
    let over = "job:\n  variables:\n    IMG: reg.example.com/app:$TAG\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP1, LIB1];
    let img: &[&str] = &[LIB1];
    r.check(0, &[], &[(MAIN, 7, tag), ("base.yml", 3, img)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// H-2 PE (final review l.134): `over.yml` replaces `job`'s script
/// `[echo $TAG]` by `[echo hi]`; unmatched, the script reads `TAG`, so `a`'s
/// group on it is also used.
#[test]
fn adv_h2_script_override() {
    let main =
        format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n");
    let base = "job:\n  script:\n    - echo $TAG\n";
    let over = "job:\n  script:\n    - echo hi\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP1, SCRIPT];
    r.check(0, &[], &[(MAIN, 7, tag)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// M1 (V1d-1 T43, D379): `over.yml` hides `base.yml`'s `TAG` from the
/// merged map, but `a` reads it whenever `$X` is unset (as `other`); the
/// orphan pipeline `p2.yml` reads it as `app`. `over.yml`'s own `TAG` is
/// read only when it is included, by `a` (`other:2.0`).
#[test]
fn adv_m1_conditional_include_shadow() {
    let main = "include:\n  - local: base.yml\n  - local: over.yml\n    rules:\n      - if: $X\n\
        a:\n  image: reg.example.com/other:$TAG\n";
    let base = "variables:\n  TAG: \"1.0\"\n";
    let over = "variables:\n  TAG: \"2.0\"\n";
    let p2 = "include: base.yml\nb:\n  image: reg.example.com/app:$TAG\n";
    let files = [
        (MAIN, main),
        ("base.yml", base),
        ("over.yml", over),
        ("p2.yml", p2),
    ];
    let r = run(&files);
    let base_tag: &[&str] = &[APP1, "reg.example.com/other:1.0"];
    let over_tag: &[&str] = &["reg.example.com/other:2.0"];
    r.check(
        0,
        &[],
        &[("base.yml", 2, base_tag), ("over.yml", 2, over_tag)],
    );
    let why = "$TAG is overridden by a conditionally included file (over.yml)";
    r.assert_row("base.yml:2", "skipped", why);
}

// ---------------------------------------------------------------- T24b

const APP2: &str = "reg.example.com/app:2.0";

/// T45 R-1: a replaced `extends` or `!reference` hides what it reads, so
/// every use of the pipeline fails (the control's too).
const GATED: &str = "a conditionally included file (over.yml) replaces an extends or !reference";
const LIB2: &str = "reg.example.com/lib:2.0";

/// R-1 P1 (review-t45): `over.yml` replaces `.tpl`'s image `lib:$TAG` by
/// `app:$TAG`; `job` extends `.tpl` with its own `TAG`, so unmatched it
/// pulls `lib:2.0`, matched `app:2.0`. (`other` reads an undefined `TAG`.)
#[test]
fn adv_r1_conditional_template_override() {
    let main = format!(
        "{R3_INCLUDE}other:\n  image: reg.example.com/app:$TAG\n\
         job:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n"
    );
    let base = ".tpl:\n  image: reg.example.com/lib:$TAG\n";
    let over = ".tpl:\n  image: reg.example.com/app:$TAG\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP2, LIB2];
    r.check(0, &[], &[(MAIN, 11, tag)]);
    r.assert_not_pinned(".gitlab-ci.yml:11");
}

/// R-1 P2 (review-t45 l.86): `over.yml` replaces the `default:`
/// `before_script` `[echo $TAG]`; unmatched, it reads `job`'s own `TAG`,
/// which `job`'s image reads as `app:2.0`.
#[test]
fn adv_r1_default_before_script() {
    let main = format!(
        "{R3_INCLUDE}job:\n  variables:\n    TAG: \"2.0\"\n  image: reg.example.com/app:$TAG\n"
    );
    let base = "default:\n  before_script:\n    - echo $TAG\n";
    let over = "default:\n  before_script:\n    - echo hi\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP2, SCRIPT];
    r.check(0, &[], &[(MAIN, 8, tag)]);
    r.assert_not_pinned(".gitlab-ci.yml:8");
}

/// R-1 P3 (review-t45 l.87): `over.yml` replaces `b`'s
/// `script: !reference [.s, script]`; unmatched, `b` runs `.s`'s
/// `echo $TAG`, which reads the global `TAG` that `a` reads as `app`. The
/// pipeline is gated.
#[test]
fn adv_r1_reference_replaced() {
    let main =
        format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n");
    let base = "b:\n  script: !reference [.s, script]\n.s:\n  script:\n    - echo $TAG\n";
    let over = "b:\n  script:\n    - echo hi\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP1, SCRIPT];
    r.check_blocked(0, &[], &[(MAIN, 7, tag)], GATED);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// R-1 P4 (review-t45 l.88): `over.yml` replaces `b`'s `extends: .s` by
/// `extends: .t`; with `b`'s own `TAG`, unmatched `b` pulls `.s`'s
/// `lib:2.0`, matched `.t`'s `app:2.0`. The pipeline is gated.
#[test]
fn adv_r1_extends_replaced() {
    let main = format!("{R3_INCLUDE}b:\n  variables:\n    TAG: \"2.0\"\n");
    let base = "b:\n  extends: .s\n.s:\n  image: reg.example.com/lib:$TAG\n\
        .t:\n  image: reg.example.com/app:$TAG\n";
    let over = "b:\n  extends: .t\n";
    let r = run(&[(MAIN, &main), ("base.yml", base), ("over.yml", over)]);
    let tag: &[&str] = &[APP2, LIB2];
    r.check_blocked(0, &[], &[(MAIN, 8, tag)], GATED);
    r.assert_not_pinned(".gitlab-ci.yml:8");
    r.assert_row("base.yml:4", "skipped", GATED);
}

/// S7 through `extends`: `b` takes `TAG` from `.tpl`, which overrides the
/// global `TAG` for `b` only. Each definition is pinned for its own reader:
/// the global one with `app:1.0`'s digest, `.tpl`'s with `lib:2.0`'s.
#[test]
fn adv_extends_job_override() {
    let main = "variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n\
        .tpl:\n  variables:\n    TAG: \"2.0\"\nb:\n  extends: .tpl\n  image: reg.example.com/lib:$TAG\n";
    let r = run(&[(MAIN, main)]);
    let global = format!("TAG: \"1.0@{}\"", digest_of(APP1));
    let tpl = format!("TAG: \"2.0@{}\"", digest_of(LIB2));
    let edits = [
        (MAIN, "TAG: \"1.0\"", &global[..]),
        (MAIN, "TAG: \"2.0\"", &tpl[..]),
    ];
    let (app, lib): (&[&str], &[&str]) = (&[APP1], &[LIB2]);
    r.check(0, &edits, &[(MAIN, 2, app), (MAIN, 7, lib)]);
}

// ---------------------------------------------------------------- T24c

/// The R-3 main file (§G.1): the header, the global `TAG` (line 7) and
/// `other: {image: reg/app:$TAG}`.
fn r3_main() -> String {
    format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\nother:\n  image: reg.example.com/app:$TAG\n")
}

/// Runs the R-3 shape `main`, `base.yml`, `over.yml`.
fn r3(main: &str, base: &str, over: &str) -> Run {
    run(&[(MAIN, main), ("base.yml", base), ("over.yml", over)])
}

/// R-3 P5: `over.yml` adds `TAG` to `job`; unmatched, `job` reads the
/// global `TAG` for `lib`, which `other` reads as `app`. Matched, `job`
/// reads `over.yml`'s `TAG` for `lib:2.0`.
#[test]
fn adv_r3_conditional_added_binding() {
    let base = "job:\n  image: reg.example.com/lib:$TAG\n";
    let over = "job:\n  variables:\n    TAG: \"2.0\"\n";
    let r = r3(&r3_main(), base, over);
    let (global, own): (&[&str], &[&str]) = (&[APP1, LIB1], &[LIB2]);
    r.check(0, &[], &[(MAIN, 7, global), ("over.yml", 3, own)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// R-3b: `over.yml` adds an image to `job`; unmatched, `job` takes the
/// `default:` image `lib` with its own `TAG`, which the added image reads
/// as `app`. The global `TAG` is read only by the `default:` image as
/// written (`lib:1.0`; no job takes it with that `TAG`): pinned so.
#[test]
fn adv_r3_conditional_added_key_hides_default() {
    let main = format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\n");
    let base = "default:\n  image: reg.example.com/lib:$TAG\n\
        job:\n  variables:\n    TAG: \"2.0\"\n  script:\n    - x\n";
    let over = "job:\n  image: reg.example.com/app:$TAG\n";
    let r = r3(&main, base, over);
    let (own, global): (&[&str], &[&str]) = (&[APP2, LIB2], &[LIB1]);
    let pinned = format!("TAG: \"1.0@{}\"", digest_of(LIB1));
    let edits = [(MAIN, "TAG: \"1.0\"", &pinned[..])];
    r.check(0, &edits, &[("base.yml", 5, own), (MAIN, 7, global)]);
    r.assert_not_pinned("base.yml:5");
}

/// R-3c: `over.yml` adds an image to `job`; unmatched, `job` takes
/// `.tpl`'s image `lib` with its own `TAG`, which the added image reads as
/// `app`.
#[test]
fn adv_r3_added_job_key_blocks_extends() {
    let base = ".tpl:\n  image: reg.example.com/lib:$TAG\n\
        job:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n  script:\n    - x\n";
    let over = "job:\n  image: reg.example.com/app:$TAG\n";
    let r = r3(&r3_main(), base, over);
    let (own, global): (&[&str], &[&str]) = (&[APP2, LIB2], &[APP1]);
    r.check(1, &[], &[("base.yml", 6, own), (MAIN, 7, global)]);
    r.assert_not_pinned("base.yml:6");
    r.assert_different_artifacts(".gitlab-ci.yml:7");
}

/// R-3t: `over.yml` binds `TAG` on the template `.tpl`; unmatched, `job`
/// (extending it) reads the global `TAG` for `lib`.
#[test]
fn adv_r3_added_template_binding() {
    let base =
        ".tpl:\n  script:\n    - x\njob:\n  extends: .tpl\n  image: reg.example.com/lib:$TAG\n";
    let over = ".tpl:\n  variables:\n    TAG: \"2.0\"\n";
    let r = r3(&r3_main(), base, over);
    let (global, own): (&[&str], &[&str]) = (&[APP1, LIB1], &[LIB2]);
    r.check(0, &[], &[(MAIN, 7, global), ("over.yml", 3, own)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// R-3x: `over.yml` adds `extends: .app` to `job`; unmatched, `job` takes
/// the `default:` image `lib` with its own `TAG`. R-3xv: the added chain
/// supplies `TAG` (`.vars`), so unmatched `job` reads the global one.
#[test]
fn adv_r3_added_extends() {
    let base = "default:\n  image: reg.example.com/lib:$TAG\n.app:\n  image: reg.example.com/app:$TAG\n\
        job:\n  variables:\n    TAG: \"2.0\"\n  script:\n    - x\n";
    let r = r3(&r3_main(), base, "job:\n  extends: .app\n");
    let (own, global): (&[&str], &[&str]) = (&[APP2, LIB2], &[APP1]);
    r.check(1, &[], &[("base.yml", 7, own), (MAIN, 7, global)]);
    r.assert_not_pinned("base.yml:7");
    r.assert_different_artifacts(".gitlab-ci.yml:7");

    let base = ".vars:\n  variables:\n    TAG: \"2.0\"\njob:\n  image: reg.example.com/lib:$TAG\n";
    let r = r3(&r3_main(), base, "job:\n  extends: .vars\n");
    let (global, vars): (&[&str], &[&str]) = (&[APP1, LIB1], &[LIB2]);
    r.check(0, &[], &[(MAIN, 7, global), ("base.yml", 3, vars)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

/// R-3i: `over.yml` adds `inherit: {variables: false}` to `job`; matched,
/// `job`'s `$TAG` is undefined, unmatched it reads the global `TAG` for
/// `lib`, which `other` reads as `app`.
#[test]
fn adv_r3_added_inherit() {
    let base = "job:\n  image: reg.example.com/lib:$TAG\n";
    let over = "job:\n  inherit:\n    variables: false\n";
    let r = r3(&r3_main(), base, over);
    let global: &[&str] = &[APP1, LIB1];
    r.check(0, &[], &[(MAIN, 7, global)]);
    r.assert_not_pinned(".gitlab-ci.yml:7");
}

// ---------------------------------------------------------------- T24d

const H1_WHY: &str = "$TAG is defined in a conditionally included file (over.yml)";
const J2_WHY: &str = "$TAG is not overridden when over.yml does not match";

/// H1 shape A (`H1_SHAPES`): `over.yml` redefines the global `TAG` read by
/// `job`'s use, whose tail (`-alpine`) lies in `.gitlab-ci.yml`: unmatched
/// `job` pulls `app:1.0-alpine`, matched `app:2.0-alpine`.
#[test]
fn adv_h1a_conditional_def_at_use_tail() {
    let main = format!("{R3_INCLUDE}job:\n  image: reg.example.com/app:$TAG-alpine\n");
    let r = r3(
        &main,
        "variables:\n  TAG: \"1.0\"\n",
        "variables:\n  TAG: \"2.0\"\n",
    );
    let (a1, a2) = (
        "reg.example.com/app:1.0-alpine",
        "reg.example.com/app:2.0-alpine",
    );
    let readers: [(&str, usize, &[&str]); 3] = [
        (MAIN, 7, &[a1, a2]),
        ("base.yml", 2, &[a1]),
        ("over.yml", 2, &[a2]),
    ];
    r.check(0, &[], &readers);
    r.assert_row(".gitlab-ci.yml:7", "skipped", H1_WHY);
    for at in [".gitlab-ci.yml:7", "base.yml:2", "over.yml:2"] {
        r.assert_not_pinned(at);
    }
}

/// H1 shape B: `over.yml` binds `TAG` on `job`, whose use (tail `-alpine`)
/// lies in `base.yml`; unmatched `TAG` is undefined there.
#[test]
fn adv_h1b_conditional_job_binding() {
    let base = "job:\n  image: reg.example.com/app:$TAG-alpine\n";
    let r = r3(R3_INCLUDE, base, "job:\n  variables:\n    TAG: \"2.0\"\n");
    let (a0, a2) = (
        "reg.example.com/app:-alpine",
        "reg.example.com/app:2.0-alpine",
    );
    let readers: [(&str, usize, &[&str]); 2] = [("base.yml", 2, &[a0, a2]), ("over.yml", 3, &[a2])];
    r.check(0, &[], &readers);
    r.assert_row("base.yml:2", "skipped", H1_WHY);
    for at in ["base.yml:2", "over.yml:3"] {
        r.assert_not_pinned(at);
    }
}

/// H1 shape J2: `over.yml` adds `extends: .v` to `job`; matched, `job`
/// reads `.v`'s `TAG` (`app:2.0-x`), unmatched the global one (`app:1.0-x`).
#[test]
fn adv_h1_j2_added_extends_binding() {
    let main = format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\n");
    let base = ".v:\n  variables:\n    TAG: \"2.0\"\njob:\n  image: reg.example.com/app:$TAG-x\n";
    let r = r3(&main, base, "job:\n  extends: .v\n");
    let (x1, x2) = ("reg.example.com/app:1.0-x", "reg.example.com/app:2.0-x");
    let readers: [(&str, usize, &[&str]); 3] = [
        (MAIN, 7, &[x1]),
        ("base.yml", 3, &[x2]),
        ("base.yml", 5, &[x1, x2]),
    ];
    r.check(0, &[], &readers);
    r.assert_row("base.yml:5", "skipped", J2_WHY);
    for at in [".gitlab-ci.yml:7", "base.yml:3", "base.yml:5"] {
        r.assert_not_pinned(at);
    }
}

/// The two H-2n spellings: `mid.yml` includes `over.yml` when `$X` is set,
/// directly or through `mid2.yml` (passed only when it is included).
fn h2n_files<'a>(main: &'a str, base: &'a str, over: &'a str) -> [Vec<(&'a str, &'a str)>; 2] {
    const COND: &str = "include:\n  - local: over.yml\n    rules:\n      - if: $X\n";
    let head = [(MAIN, main), ("base.yml", base), ("over.yml", over)];
    let mut direct = head.to_vec();
    direct.push(("mid.yml", COND));
    let mut nested = head.to_vec();
    nested.extend([("mid.yml", "include: mid2.yml\n"), ("mid2.yml", COND)]);
    [direct, nested]
}

/// H-2n (A.T3d, §G.1): `over.yml`, conditional inside the unconditional
/// `mid.yml` (directly or through `mid2.yml`), replaces `base.yml`'s
/// `IMAGE`; `build` pulls `app:1.0` unmatched, `app-arm:1.0` matched, and
/// `other` reads `VERSION` as `lib`.
#[test]
fn adv_h2n_nested_conditional_override() {
    let main = "include:\n  - base.yml\n  - mid.yml\nbuild:\n  image: $IMAGE\n\
        other:\n  image: reg.example.com/lib:$VERSION\n";
    let base = "variables:\n  VERSION: \"1.0\"\n  IMAGE: reg.example.com/app:$VERSION\n";
    let over = "variables:\n  IMAGE: reg.example.com/app-arm:$VERSION\n";
    let arm = "reg.example.com/app-arm:1.0";
    let readers: [(&str, usize, &[&str]); 5] = [
        (MAIN, 5, &[APP1, arm]),
        (MAIN, 7, &[LIB1]),
        ("base.yml", 2, &[APP1, arm, LIB1]),
        ("base.yml", 3, &[APP1]),
        ("over.yml", 2, &[arm]),
    ];
    for files in h2n_files(main, base, over) {
        let r = run(&files);
        r.check(0, &[], &readers);
        let why = "$IMAGE is defined in a conditionally included file (over.yml)";
        r.assert_row(".gitlab-ci.yml:5", "skipped", why);
        let why =
            format!("$VERSION is also used at .gitlab-ci.yml:5, which cannot be resolved ({why})");
        r.assert_row("base.yml:2", "skipped", &why);
        r.assert_not_pinned("base.yml:2");
    }
}

/// H-2n in the PE form (`adv_h2_script_override` one level down):
/// `over.yml`, conditional inside `mid.yml`, replaces `base.yml`'s script
/// `[echo $TAG]`; unmatched, `job` reads `TAG`. No use fails here, so only
/// the replaced value, merged a level above `mid.yml`, blocks `TAG`.
#[test]
fn adv_h2n_nested_script_override() {
    let main = "include:\n  - base.yml\n  - mid.yml\nvariables:\n  TAG: \"1.0\"\n\
        a:\n  image: reg.example.com/app:$TAG\n";
    let base = "job:\n  script:\n    - echo $TAG\n";
    let over = "job:\n  script:\n    - echo hi\n";
    let tag: &[&str] = &[APP1, SCRIPT];
    for files in h2n_files(main, base, over) {
        let r = run(&files);
        r.check(0, &[], &[(MAIN, 5, tag)]);
        r.assert_not_pinned(".gitlab-ci.yml:5");
    }
}

/// A.T3f (D383): a legacy top-level `image`/`services` is a `default:`
/// value; `over.yml`'s `inherit: {default: false}` cuts it off `job`, so
/// unmatched `job` pulls `lib` with its own `TAG` too.
#[test]
fn adv_r3_added_inherit_cuts_legacy_default() {
    let main = format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\n");
    let over = "job:\n  inherit:\n    default: false\n";
    let base = "image: reg.example.com/lib:$TAG\n\
        job:\n  variables:\n    TAG: \"2.0\"\n  services:\n    - reg.example.com/app:$TAG\n";
    let r = r3(&main, base, over);
    let pinned = format!("TAG: \"1.0@{}\"", digest_of(LIB1));
    let edits = [(MAIN, "TAG: \"1.0\"", &pinned[..])];
    let readers: [(&str, usize, &[&str]); 2] = [(MAIN, 7, &[LIB1]), ("base.yml", 4, &[APP2, LIB2])];
    r.check(0, &edits, &readers);
    r.assert_not_pinned("base.yml:4");
    // `services:` at the top: `ctl` takes it with the global `TAG`.
    let base = "services:\n  - reg.example.com/lib:$TAG\n\
        job:\n  variables:\n    TAG: \"2.0\"\n  image: reg.example.com/app:$TAG\n";
    let r = r3(&main, base, over);
    let readers: [(&str, usize, &[&str]); 2] = [(MAIN, 7, &[LIB1]), ("base.yml", 5, &[APP2, LIB2])];
    r.check(0, &edits, &readers);
    r.assert_not_pinned("base.yml:5");
}

/// R-3e (A.T2b, §G.1): unmatched, `job` reads `.base`'s `TAG` (for `lib`),
/// which `other2` reads as `app`; the global `TAG` is read by `other` alone.
#[test]
fn adv_r3e_outer_from_extends() {
    let base = ".base:\n  variables:\n    TAG: \"1.0\"\njob:\n  extends: .base\n  \
        image: reg.example.com/lib:$TAG\nother2:\n  extends: .base\n  image: reg.example.com/app:$TAG\n";
    let over = "job:\n  variables:\n    TAG: \"2.0\"\n";
    let main = r3_main().replace("1.0", "9.9"); // §G.1: apart from `.base`'s
    let r = r3(&main, base, over);
    let app9 = "reg.example.com/app:9.9";
    let pinned = format!("TAG: \"9.9@{}\"", digest_of(app9));
    let edits = [(MAIN, "TAG: \"9.9\"", &pinned[..])];
    let readers: [(&str, usize, &[&str]); 3] = [
        (MAIN, 7, &[app9]),
        ("base.yml", 3, &[LIB1, APP1]),
        ("over.yml", 3, &[LIB2]),
    ];
    r.check(0, &edits, &readers);
    let why = "$TAG is also used at base.yml:6 (not overridden when over.yml does not match)";
    r.assert_row("base.yml:3", "skipped", why);
    r.assert_not_pinned("base.yml:3");
}

// ---------------------------------------------------------------- T24e

/// A.T2c (D368): `t.yml`'s `.base` `TAG` is read, when `over.yml` does
/// not match, by `job` (`lib`), and by `x` of the orphan pipeline `p2.yml`
/// (`app`), evaluated after `.gitlab-ci.yml`.
#[test]
fn adv_r3_outer_in_later_pipeline() {
    let t = ".base:\n  variables:\n    TAG: \"1.0\"\n";
    let base = "include: t.yml\njob:\n  extends: .base\n  image: reg.example.com/lib:$TAG\n";
    let p2 = "include: t.yml\nx:\n  extends: .base\n  image: reg.example.com/app:$TAG\n";
    let over = "job:\n  variables:\n    TAG: \"2.0\"\n";
    let r = run(&[
        (MAIN, R3_INCLUDE),
        ("base.yml", base),
        ("over.yml", over),
        ("p2.yml", p2),
        ("t.yml", t),
    ]);
    let readers: [(&str, usize, &[&str]); 2] =
        [("t.yml", 3, &[LIB1, APP1]), ("over.yml", 3, &[LIB2])];
    r.check(0, &[], &readers);
    let why = "$TAG is also used at base.yml:4 (not overridden when over.yml does not match)";
    r.assert_row("t.yml:3", "skipped", why);
    r.assert_not_pinned("t.yml:3");
}

/// `.gitlab-ci.yml` of T26 H1 F1: the global `TAG` (line 10) and two
/// conditionally included files, `a.yml` (`$A`) and `b.yml` (`$B`).
const TWO_INCLUDE: &str = "include:\n  - base.yml\n  - local: a.yml\n    rules:\n      - if: $A\n  \
    - local: b.yml\n    rules:\n      - if: $B\nvariables:\n  TAG: \"1.0\"\n";

/// T26 H1 F1: one `!reference [.v, variables]` site (`.v`'s `TAG`) is
/// reached from both conditional files: `x` in the file of `job`'s use
/// (line 6), `job`'s binding in the other. With the user's file alone,
/// `job` reads the global `TAG` (`app:1.0-x`), with both `.v`'s
/// (`app:2.0-x`). Both include orders.
#[test]
fn adv_t26h1_reference_binding_two_files() {
    let base = ".v:\n  variables:\n    TAG: \"2.0\"\n";
    let user = "x:\n  variables: !reference [.v, variables]\n  script:\n    - x\n\
        job:\n  image: reg.example.com/app:$TAG-x\n";
    let binder = "job:\n  variables: !reference [.v, variables]\n";
    let (x1, x2) = ("reg.example.com/app:1.0-x", "reg.example.com/app:2.0-x");
    for (a, b, at) in [(user, binder, "a.yml"), (binder, user, "b.yml")] {
        let r = run(&[
            (MAIN, TWO_INCLUDE),
            ("base.yml", base),
            ("a.yml", a),
            ("b.yml", b),
        ]);
        let readers: [(&str, usize, &[&str]); 3] = [
            (MAIN, 10, &[x1]),
            ("base.yml", 3, &[x2]),
            (at, 6, &[x1, x2]),
        ];
        r.check(0, &[], &readers);
        let why = "$TAG is not overridden when one of several conditionally included files does not match";
        r.assert_row(&format!("{at}:6"), "skipped", why);
        for at in [".gitlab-ci.yml:10", "base.yml:3", &format!("{at}:6")] {
            r.assert_not_pinned(at);
        }
    }
}

/// T26 H1 F2, shape P2b: `over.yml` binds `job`'s `TAG` through
/// `!reference [.v, variables, TAG]`; unmatched, `job` reads the global
/// `TAG` for `lib`, which `other` reads as `app`.
#[test]
fn adv_t26h1_reference_binding_outer() {
    let base = ".v:\n  variables:\n    TAG: \"2.0\"\njob:\n  image: reg.example.com/lib:$TAG\n";
    let over = "job:\n  variables:\n    TAG: !reference [.v, variables, TAG]\n";
    let r = r3(&r3_main(), base, over);
    let readers: [(&str, usize, &[&str]); 3] = [
        (MAIN, 7, &[APP1, LIB1]),
        ("base.yml", 3, &[LIB2]),
        ("base.yml", 5, &[LIB1, LIB2]),
    ];
    r.check(0, &[], &readers);
    let why = "$TAG is also used at base.yml:5 (not overridden when over.yml does not match)";
    r.assert_row(".gitlab-ci.yml:7", "skipped", why);
    for at in [".gitlab-ci.yml:7", "base.yml:3", "base.yml:5"] {
        r.assert_not_pinned(at);
    }
}

/// T26 H1 probe form P2: `over.yml` binds `job`'s variables through
/// `!reference [.v, variables]`; matched, `job` reads `.v`'s `TAG`
/// (`app:2.0-x`), unmatched the global one (`app:1.0-x`).
#[test]
fn adv_t26h1_reference_binding_probe() {
    let main = format!("{R3_INCLUDE}variables:\n  TAG: \"1.0\"\n");
    let base = ".v:\n  variables:\n    TAG: \"2.0\"\njob:\n  image: reg.example.com/app:$TAG-x\n";
    let r = r3(
        &main,
        base,
        "job:\n  variables: !reference [.v, variables]\n",
    );
    let (x1, x2) = ("reg.example.com/app:1.0-x", "reg.example.com/app:2.0-x");
    let readers: [(&str, usize, &[&str]); 3] = [
        (MAIN, 7, &[x1]),
        ("base.yml", 3, &[x2]),
        ("base.yml", 5, &[x1, x2]),
    ];
    r.check(0, &[], &readers);
    r.assert_row("base.yml:5", "skipped", J2_WHY);
    for at in [".gitlab-ci.yml:7", "base.yml:3", "base.yml:5"] {
        r.assert_not_pinned(at);
    }
}

/// `exceeded_reason(ScanCut)` (pin-core `run/pass.rs`).
const SCAN_CUT: &str = "the project model exceeds its scan limit (raise limits.project-units)";

/// `occdense` (`pin-gitlab-ci/tests/budget_memory.rs`, a step-cap shape of
/// `shapes_reach_the_unit_cap`), copied: `n` run files, each 100 globals
/// and one job whose 20 script lines each read all of them.
fn occdense(n: usize) -> Vec<(String, String)> {
    let defs: String = (0..100).map(|k| format!("  V{k}: v\n")).collect();
    let reads: String = (0..100).map(|k| format!("$V{k} ")).collect();
    let script = format!("    - \"{reads}\"\n").repeat(20);
    let text = format!("variables:\n{defs}d:\n  script:\n{script}");
    (0..n)
        .map(|i| (format!("r{i}.yml"), text.clone()))
        .collect()
}

/// T26 H2 (D397): 650 `occdense` files stay under the default unit cap
/// while the occurrence scan passes its step cap (measured: 400 files fit,
/// 500 to 800 cut the scan, 1100 exceed the units). The project counts as
/// exceeded: the literal `lit` is still pinned, no group is written, every
/// variable row is `skipped (<exceeded_reason(ScanCut)>)`.
#[test]
#[ignore = "release: scan-cut shape"]
fn adv_scan_cut_writes_no_group_edit() {
    let main = "variables:\n  TAG: \"1.0\"\njob:\n  image: reg.example.com/app:$TAG\n\
        lit:\n  image: reg.example.com/lit:1.0\n";
    let bulk = occdense(650);
    let mut files = vec![(MAIN, main)];
    files.extend(bulk.iter().map(|(r, t)| (&r[..], &t[..])));
    let r = run(&files);
    let lit = "reg.example.com/lit:1.0";
    let pinned = format!("image: {lit}@{}", digest_of(lit));
    let edits = [(MAIN, "image: reg.example.com/lit:1.0", &pinned[..])];
    let readers: [(&str, usize, &[&str]); 2] = [(MAIN, 2, &[APP1]), (MAIN, 6, &[lit])];
    r.check_blocked(0, &edits, &readers, SCAN_CUT);
    r.assert_row(".gitlab-ci.yml:4", "skipped", SCAN_CUT);
    for row in r.rows() {
        let ok = row.contains(&format!("  skipped ({SCAN_CUT})  "))
            || row.starts_with(".gitlab-ci.yml:6  gitlab-ci:image  pinned  ");
        assert!(ok, "{row}\n{}", r.report());
    }
}

// ---------------------------------------------------------------- T26

/// `exceeded_reason(Budget)` (pin-core `run/pass.rs`).
const BUDGET: &str = "the project model exceeds its limit (raise limits.project-units)";

const TOOLS: &str = "reg.example.com/tools:1.0";

/// N1 (T43, D400): `variables.TOOLS_IMAGE` is an image path, so its literal
/// is a per-file target, and the group of `$TOOLS_IMAGE` edits the same
/// scalar with the same new token: one edit, one row (the group's).
#[test]
fn adv_n1_image_paths_literal_def_one_edit() {
    let main = format!("variables:\n  TOOLS_IMAGE: {TOOLS}\njob:\n  image: $TOOLS_IMAGE\n");
    let r = run_with(&[(MAIN, &main)], &["--image-path", "variables.TOOLS_IMAGE"]);
    let pinned = format!("TOOLS_IMAGE: {TOOLS}@{}", digest_of(TOOLS));
    let edits = [(MAIN, &format!("TOOLS_IMAGE: {TOOLS}")[..], &pinned[..])];
    let tools: &[&str] = &[TOOLS];
    r.check(0, &edits, &[(MAIN, 2, tools)]);
    let at: Vec<&str> = (r.rows().into_iter())
        .filter(|l| l.starts_with(".gitlab-ci.yml:2  "))
        .collect();
    let row = format!(
        ".gitlab-ci.yml:2  gitlab-ci:image  pinned  {TOOLS} -> {TOOLS}@{}  # {TOOLS}  \
        ($TOOLS_IMAGE used at .gitlab-ci.yml:4)",
        digest_of(TOOLS)
    );
    assert_eq!(at, [&row[..]], "{}", r.report());
}

/// Touching splices (D400): the per-file target `TOOLS_IMAGE` (an image
/// path) and the group of `$TOOLS_IMAGE`, read by `job` behind a mirror
/// prefix, insert at the same point (the scalar's end) with different
/// tokens (`tools:1.0`'s digest; the mirrored name's): both rows
/// `unresolved (internal: overlapping edits)`, nothing written there.
#[test]
fn adv_touching_splices() {
    let main = format!(
        "variables:\n  TOOLS_IMAGE: {TOOLS}\njob:\n  image: other.example.com/mirror/$TOOLS_IMAGE\n"
    );
    let r = run_with(&[(MAIN, &main)], &["--image-path", "variables.TOOLS_IMAGE"]);
    let mirror = "other.example.com/mirror/reg.example.com/tools:1.0";
    let readers: &[&str] = &[TOOLS, mirror];
    r.check(1, &[], &[(MAIN, 2, readers)]);
    let at: Vec<&str> = (r.rows().into_iter())
        .filter(|l| l.starts_with(".gitlab-ci.yml:2  "))
        .collect();
    let overlap = "  unresolved (internal: overlapping edits)  ";
    assert!(
        at.len() == 2 && at.iter().all(|l| l.contains(overlap)),
        "{}",
        r.report()
    );
}

/// Row 36 (D398): the group's edit site `IMG` holds an escape (`\u0070` is
/// `p`): `skipped (edit site has escapes)`, nothing written there.
#[test]
fn adv_escaped_edit_site() {
    let main = "variables:\n  IMG: \"reg.example.com/a\\u0070p:1.0\"\na:\n  image: $IMG\n";
    let r = run(&[(MAIN, main)]);
    let app: &[&str] = &[APP1];
    r.check(0, &[], &[(MAIN, 2, app)]);
    r.assert_row(".gitlab-ci.yml:4", "skipped", "edit site has escapes");
    r.assert_not_pinned(".gitlab-ci.yml:2");
}

/// §G.5 (VD16): `TAG` is read as `app:1.0` and `app:1.0-slim`; rule 1
/// refuses the group, and with rule 1 off the post-check does (`internal:
/// edit changes another reference`): either way nothing is written at `TAG`
/// and its row is `unresolved`. Only both off write a wrong digest. `j2`'s
/// use, whose tail (`-slim`) it holds, is pinned there for `app:1.0-slim`.
#[test]
fn adv_post_check_refusal() {
    let main = "variables:\n  TAG: \"1.0\"\nj1:\n  image: reg.example.com/app:$TAG\n\
        j2:\n  image: reg.example.com/app:$TAG-slim\n";
    let r = run(&[(MAIN, main)]);
    let slim = "reg.example.com/app:1.0-slim";
    let j2 = "image: reg.example.com/app:$TAG-slim";
    let pinned = format!("{j2}@{}", digest_of(slim));
    let readers: [(&str, usize, &[&str]); 2] = [(MAIN, 2, &[APP1, slim]), (MAIN, 6, &[slim])];
    r.check(1, &[(MAIN, j2, &pinned)], &readers);
    let hit = |l: &&str| l.starts_with(".gitlab-ci.yml:2  gitlab-ci:image  unresolved (");
    assert!(r.rows().iter().any(hit), "{}", r.report());
    r.assert_not_pinned(".gitlab-ci.yml:2");
}

/// L1 (T39d, final review 2b; D397): the post-check model exceeds while the
/// first fits. `--project-units` is searched for the window (the first model
/// fits, the edits' bytes make the second exceed; the budget formula is not
/// copied here). Then every edited group is `unresolved (internal:
/// <exceeded_reason(Budget)>)`, nothing is written in `.gitlab-ci.yml` (a
/// use reads it), its literal `lit` included (the same row), and `lib.yml`,
/// which no use reads, keeps its per-file pin.
#[test]
fn adv_post_check_exceeded_writes_no_edit_in_a_read_file() {
    let pad = format!("# {}\n", "x".repeat(78)).repeat(250);
    let main = format!(
        "include: lib.yml\nvariables:\n  TAG: \"1.0\"\njob:\n  image: reg.example.com/app:$TAG\n\
        lit:\n  image: reg.example.com/lit:1.0\n{pad}"
    );
    let lib = "libjob:\n  image: reg.example.com/lib:1.0\n";
    let files = [(MAIN, &main[..]), ("lib.yml", lib)];
    let at = |units: u32| run_with(&files, &["--project-units", &units.to_string()]);
    let first_over = |r: &Run| r.rows().iter().any(|l| l.contains(&format!("({BUDGET})")));
    let (mut lo, mut hi) = (100_000u32, 2_000_000u32);
    assert!(first_over(&at(lo)), "the first model fits at the minimum");
    while hi - lo > 64 {
        let mid = lo + (hi - lo) / 2;
        if first_over(&at(mid)) {
            lo = mid
        } else {
            hi = mid
        }
    }
    let r = at(hi);
    let why = format!("internal: {BUDGET}");
    r.assert_row(".gitlab-ci.yml:3", "unresolved", &why);
    r.assert_row(".gitlab-ci.yml:7", "unresolved", &why);
    r.assert_not_pinned(".gitlab-ci.yml:3");
    r.assert_not_pinned(".gitlab-ci.yml:7");
    assert_eq!(r.after[MAIN], r.before[MAIN], "{}", r.report());
    let pinned = format!("image: {LIB1}@{}", digest_of(LIB1));
    let want = lib.replace(&format!("image: {LIB1}"), &pinned);
    assert_eq!(r.after["lib.yml"], want, "{}", r.report());
}

/// D397: under `--project-units 100000` the model (with 8 `occdense` files;
/// measured: 2 exceed the limit, 1 does not) exceeds its limit: the
/// literal `lit` is still pinned, no group is written, every variable row
/// is `skipped (<exceeded_reason(Budget)>)`, naming `limits.project-units`.
#[test]
fn adv_exceeded_writes_no_group_edit() {
    let main = "variables:\n  TAG: \"1.0\"\njob:\n  image: reg.example.com/app:$TAG\n\
        lit:\n  image: reg.example.com/lit:1.0\n";
    let bulk = occdense(8);
    let mut files = vec![(MAIN, main)];
    files.extend(bulk.iter().map(|(r, t)| (&r[..], &t[..])));
    let r = run_with(&files, &["--project-units", "100000"]);
    let lit = "reg.example.com/lit:1.0";
    let pinned = format!("image: {lit}@{}", digest_of(lit));
    let edits = [(MAIN, "image: reg.example.com/lit:1.0", &pinned[..])];
    let readers: [(&str, usize, &[&str]); 2] = [(MAIN, 2, &[APP1]), (MAIN, 6, &[lit])];
    r.check_blocked(0, &edits, &readers, BUDGET);
    r.assert_row(".gitlab-ci.yml:4", "skipped", BUDGET);
    for row in r.rows() {
        let ok = row.contains(&format!("  skipped ({BUDGET})  "))
            || row.starts_with(".gitlab-ci.yml:6  gitlab-ci:image  pinned  ");
        assert!(ok, "{row}\n{}", r.report());
    }
}

/// The commit the GitLab fake of [`run_gitlab_repo`] gives tag `1.2.0` of
/// `g/p`.
const COMPONENT_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// The fake of [`run_gitlab_repo`]: the registry as `run_pass_repo`'s
/// (`/h/{host}/v2/{repo}/manifests/{tag}` -> `digest_of`), and GitLab
/// (`gitlab.example.com` at `/gitlab`) knowing tag `1.2.0` of `g/p` alone.
struct Fake;

impl Respond for Fake {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        if path == "/gitlab/projects/g%2Fp/repository/tags/1.2.0" {
            let body = serde_json::json!({ "commit": { "id": COMPONENT_SHA } });
            return ResponseTemplate::new(200).set_body_json(body);
        }
        let found = path.strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(digest_of(&format!("{host}/{repo}:{tag}")))
        });
        match found {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

/// `support::run_pass_repo` against [`Fake`] (`reg.example.com` only).
fn run_gitlab_repo(files: &[(&str, &str)], args: &[&str]) -> (Output, BTreeMap<String, String>) {
    let root = scratch_repo("x2-gitlab");
    for (rel, text) in files {
        write(&root, rel, text);
    }
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let out = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(path_regex(".*"))
            .respond_with(Fake)
            .mount(&server)
            .await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            let reg = format!("{uri}/h/reg.example.com");
            env.base_urls
                .registry
                .insert("reg.example.com".to_string(), reg);
            let gitlab = format!("{uri}/gitlab");
            env.base_urls
                .gitlab
                .insert("gitlab.example.com".to_string(), gitlab);
        };
        run_tuned(&root, &argv, &[], tune).await
    });
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    let after = files
        .iter()
        .map(|(rel, _)| (rel.to_string(), read(rel)))
        .collect();
    (out, after)
}

/// S8 (D409, D398): a component on the computed host `$CI_SERVER_FQDN` is
/// pinned by the pass at its version part's scalar, the use itself; the
/// recorded tag goes on that line (`@<sha40>  # 1.2.0`), after a foreign
/// comment, which stays. The host is explicit (`--gitlab-host`). In a
/// file of its own (an orphan pipeline): no failed use names the
/// component (finding F1).
#[test]
fn adv_component_comment_line() {
    let comp = "include:\n  - component: $CI_SERVER_FQDN/g/p/c@1.2.0\n  \
        - component: $CI_SERVER_FQDN/g/p/d@1.2.0  # keep me\n";
    let files = [(MAIN, ""), ("comp.yml", comp)];
    let host = ["--gitlab-host", "gitlab.example.com"];
    let Run {
        out,
        mut before,
        after,
    } = run_by(&files, &host, run_gitlab_repo);
    let want = comp
        .replace("c@1.2.0", &format!("c@{COMPONENT_SHA}  # 1.2.0"))
        .replace(
            "d@1.2.0  # keep me",
            &format!("d@{COMPONENT_SHA}  # keep me  # 1.2.0"),
        );
    before.insert("comp.yml".to_string(), want);
    let r = Run { out, before, after };
    r.check(0, &[], &[]);
    for at in ["comp.yml:2", "comp.yml:3"] {
        let row = format!("{at}  gitlab-ci:component  pinned  ");
        assert!(
            r.rows().iter().any(|l| l.starts_with(&row)),
            "{at}\n{}",
            r.report()
        );
    }
}

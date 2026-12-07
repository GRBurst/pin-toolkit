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

use pin_toolkit::Output;
use support::{assert_no_wrong_digest, digest_of, run_pass_repo};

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
    let (out, after) = run_pass_repo(&refs, &args);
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
        let report = self.report();
        let mut want = self.before.clone();
        let ctl = format!("CTL_IMAGE: {CTL_REF}");
        let pinned = format!("{ctl}@{}", digest_of(CTL_REF));
        want.insert(MAIN.to_string(), self.before[MAIN].replace(&ctl, &pinned));
        for &(file, old, new) in edits {
            let text = &want[file];
            assert_eq!(text.matches(old).count(), 1, "{file}: {old:?} not unique");
            let text = text.replace(old, new);
            want.insert(file.to_string(), text);
        }
        for (file, text) in &want {
            assert_eq!(&self.after[file], text, "{file}\n{report}");
        }
        let line = self.ctl_line();
        let ctl_reader: &[&str] = &[CTL_REF];
        let mut all = vec![(MAIN, line, ctl_reader)];
        all.extend_from_slice(readers);
        assert_no_wrong_digest(&self.before, &self.after, &all);
        assert_eq!(self.out.code, code, "{report}");
        let row = format!("{MAIN}:{line}  gitlab-ci:image  pinned  ");
        assert!(self.rows().iter().any(|r| r.starts_with(&row)), "{report}");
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

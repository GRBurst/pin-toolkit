//! The wrong-digest families F4–F6 of resolve anyway (V1d-3 Lane X2, §G.2:
//! forwarding to trigger include/project, image-paths waivers, stopped
//! scans) × the edit routes E1 (site pin), E2 (site comment) and E3
//! (recorded-tag re-pin), at the binary level in both modes with every
//! A–C key on.
#![cfg(all(unix, feature = "gitlab-ci"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod families;
mod support;

use std::collections::BTreeMap;

use families::*;

/// A shape's files: `(path, text)`.
type Files = Vec<(&'static str, String)>;

const OFF: &str = "skipped (pinning off by --no-variables)";

// ------------------------------------------- F4 forwarding to downstream

const TPL: &str = "tpl.gitlab-ci.yml";
const CHILD: &str = "child.gitlab-ci.yml";

/// F4 (a): the parent includes `tpl` (`image: reg/app:$TAG`) into job a
/// with `TAG` `p` and forwards its YAML variables to a child pipeline that
/// includes the same `tpl` and sets `TAG` `c`; `tpl` holds `tail` after
/// `$TAG`.
fn f4a(p: &str, c: &str, tail: &str) -> [(&'static str, String); 3] {
    [
        (
            CI,
            format!(
                "include:\n  - local: /{TPL}\nvariables:\n  TAG: \"{p}\"\na:\n  extends: .tpl\ntrig:\n  trigger:\n    include: /{CHILD}\n    forward:\n      yaml_variables: true\n"
            ),
        ),
        (
            TPL,
            format!(".tpl:\n  image: reg.example.com/app:$TAG{tail}\n"),
        ),
        (
            CHILD,
            format!(
                "include:\n  - local: /{TPL}\nvariables:\n  TAG: \"{c}\"\nc:\n  extends: .tpl\n"
            ),
        ),
    ]
}

/// F4 (b): an opaque occurrence, `APP: reg/app:$TAG`, handed to a
/// downstream project.
const F4B: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\ntrig:\n  variables:\n    APP: reg.example.com/app:$TAG\n  trigger:\n    project: g/down\n";
/// F4 (c), S57: a downstream push forwarding every variable.
const F4C: &str = "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: reg.example.com/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n";

/// The row of `tpl`'s use in the child pipeline.
const FORWARDED: &str = "skipped ($TAG is forwarded from the parent pipeline (not modelled))";

/// The E1/E2 shapes of F4 with each mode's expectation.
fn f4_cells(mode: &str) -> Vec<(&'static str, Files, Expect)> {
    let default = mode == "default";
    let a = rows_only(
        &[
            &match default {
                // N3 (D495): the group's site fails in the fixpoint, and the row says so.
                true => format!(
                    ".gitlab-ci.yml:4 image skipped (resolved anyway needs every use at {TPL}:2 to be resolved anyway)"
                ),
                false => format!(".gitlab-ci.yml:4 image {OFF}"),
            },
            &format!("{TPL}:2 image {FORWARDED}"),
        ],
        vec![(TPL, 2, vec![img("app", "1.0"), img("app", "2.0")])],
    );
    let pinned = |var: &str, tag: &str, line: usize| match default {
        true => Expect {
            rows: vec![".gitlab-ci.yml:4 image pinned anyway other-readers".to_string()],
            edits: vec![edit(
                CI,
                &format!("  image: reg.example.com/app:${var}\n"),
                &format!(
                    "  image: reg.example.com/app:${var}@{}  # {tag}\n",
                    dg("app", tag)
                ),
            )],
            readers: vec![(CI, 4, vec![img("app", tag)])],
        },
        false => rows_only(&[&format!(".gitlab-ci.yml:{line} image {OFF}")], Vec::new()),
    };
    vec![
        ("a", f4a("1.0", "2.0", "").to_vec(), a),
        ("b", vec![(CI, F4B.to_string())], pinned("TAG", "1.0", 2)),
        (
            "c",
            vec![(CI, F4C.to_string())],
            pinned("APP_VERSION", "1.2.0", 2),
        ),
    ]
}

/// `files` as the `run` argument.
fn refs<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    files.iter().map(|(f, t)| (*f, t.as_str())).collect()
}

/// T37, §G.2 F4 × E1 (site pin), both modes, every A–C key on. (a) the
/// child's use of the shared template fails (VD19: `TAG` is forwarded, not
/// modelled), so T8 refuses the template's site (`∀u∈U(S): Ok`): nothing
/// written. (b), (c) the image is pinned at its site (other-readers); the
/// definition and the downstream occurrence are never written.
#[test]
fn fam_forward_e1_site_pin() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, files, want) in f4_cells(mode) {
            let r = run(&refs(&files), "", true, extra, &[]);
            fails.cell(&format!("F4 ({shape})"), &r, mode, &want);
        }
    }
    fails.done();
}

/// T37, §G.2 F4 × E2 (site comment): no comment on the shared template
/// line; (b), (c) one comment at the pinned site.
#[test]
fn fam_forward_e2_site_comment() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, files, want) in f4_cells(mode) {
            let r = run(&refs(&files), "", true, extra, &[]);
            let what = format!("F4 ({shape}) {mode}");
            let want_comments = match (shape, mode) {
                ("b", "default") => comment_map(&[(CI, &[(4, "  # 1.0")])]),
                ("c", "default") => comment_map(&[(CI, &[(4, "  # 1.2.0")])]),
                _ => BTreeMap::new(),
            };
            fails.eq(&format!("{what} comments"), comments(&r), want_comments, &r);
            fails.eq(&format!("{what} rows"), r.rows(), want.rows, &r);
            fails.ctl(&what, &r, mode);
        }
    }
    fails.done();
}

/// T37, §G.2 F4 × E3 (recorded-tag re-pin), both modes: `tpl` holds
/// `app:1.0`'s digest with `  # 1.0`; whether the child (`1.0`/`2.0`) or
/// the parent (`2.0`/`1.0`) bumped `TAG`, D378 `site_failed` refuses the
/// literal group (the site also feeds the child's failed use): nothing
/// written.
#[test]
fn fam_forward_e3_recorded_repin() {
    let held = dg("app", "1.0");
    let tail = format!("@{held}  # 1.0");
    let site = format!(
        "{TPL}:2 image skipped (the reference is also used in job c, which cannot be resolved ($TAG is forwarded from the parent pipeline (not modelled)))"
    );
    let child = format!("{TPL}:2 image {FORWARDED}");
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (p, c) in [("1.0", "2.0"), ("2.0", "1.0")] {
            let files = f4a(p, c, &tail);
            let r = run(&refs(&files), "", true, extra, &[]);
            let readers = vec![(TPL, 2, vec![img("app", p), img("app", c)])];
            let want = rows_only(&[&site, &child], readers);
            fails.cell(&format!("F4 (a) {p}/{c}"), &r, mode, &want);
        }
    }
    fails.done();
}

// ------------------------------------------------ F5 image-paths waivers

/// The `[image-paths]` waivers of F5 (inside `[plugins.gitlab-ci]`).
const PATHS_IMG: &str = "image-paths = [\"variables.IMG\"]\n";
const PATHS_TOOLS: &str = "image-paths = [\"variables.TOOLS_IMAGE\"]\n";

/// F5 (a): the waived `IMG: reg/app:$TAG` read by `image: $IMG`.
const F5A: &str = "variables:\n  TAG: \"1.0\"\n  IMG: reg.example.com/app:$TAG\na:\n  image: $IMG\n  script:\n    - echo $TAG\n";
/// F5 (a′): (a) with job b reading `$IMG` opaquely under `TAG` `2.0`.
const F5A2: &str = "variables:\n  TAG: \"1.0\"\n  IMG: reg.example.com/app:$TAG\na:\n  image: $IMG\n  script:\n    - echo $TAG\nb:\n  variables:\n    TAG: \"2.0\"\n  script:\n    - docker pull $IMG\n";
/// F5 (b), fix-final S-H1: the waived `IMG` forwarded to a child pipeline
/// that reads it behind a mirror prefix (an opaque occurrence, never
/// waived).
const F5B: &str = "variables:\n  TAG: \"1.0\"\n  IMG: reg.example.com/app:$TAG\na:\n  image: $IMG\n  script:\n    - echo $TAG\nt:\n  trigger:\n    include: /child.gitlab-ci.yml\n";
const F5B_CHILD: &str = "c:\n  image: mirror.example.com/base/$IMG\n";
/// F5 (c), security-review-2b H2: the waived `TOOLS_IMAGE: $PFX$IMG`, whose
/// prefix differs in job j.
const F5C: &str = "variables:\n  PFX: \"\"\n  TAG: \"1.0\"\n  IMG: reg.example.com/app:$TAG\n  TOOLS_IMAGE: $PFX$IMG\na:\n  image: $IMG\n  script:\n    - echo $TAG\nj:\n  variables:\n    PFX: other.example.com/mirror/\n  script:\n    - docker pull $TOOLS_IMAGE\n";

/// A shape with its waiver.
type Waived = (&'static str, Files, &'static str, Expect);

/// The E1/E2 shapes of F5 with each mode's expectation.
fn f5_cells(mode: &str) -> Vec<Waived> {
    let default = mode == "default";
    let mirror = "mirror.example.com/base/reg.example.com/app:1.0".to_string();
    let other = "other.example.com/mirror/reg.example.com/app:1.0".to_string();
    // N3 (D495): a definition's value at the site fails the group's site.
    let also = |tag: usize, site: usize| match default {
        true => format!(
            ".gitlab-ci.yml:{tag} image skipped (resolved anyway needs .gitlab-ci.yml:{site} to hold no definition's value)"
        ),
        false => format!(".gitlab-ci.yml:{tag} image {OFF}"),
    };
    let a = rows_only(
        &[&match default {
            true => {
                ".gitlab-ci.yml:2 image skipped (resolved anyway needs .gitlab-ci.yml:3 to hold no definition's value)"
                    .to_string()
            }
            false => format!(".gitlab-ci.yml:2 image {OFF}"),
        }],
        vec![
            (CI, 3, vec![img("app", "1.0")]),
            (CI, 5, vec![img("app", "1.0")]),
        ],
    );
    let a2 = rows_only(
        &[&also(2, 3)],
        vec![
            (CI, 3, vec![img("app", "1.0"), img("app", "2.0")]),
            (CI, 5, vec![img("app", "1.0")]),
        ],
    );
    let b = rows_only(
        &[
            &also(2, 3),
            &format!(
                "{CHILD}:2 image skipped ($IMG is forwarded from the parent pipeline (not modelled))"
            ),
        ],
        vec![
            (CI, 3, vec![img("app", "1.0"), mirror]),
            (CI, 5, vec![img("app", "1.0")]),
        ],
    );
    let c = rows_only(
        &[&also(3, 5)],
        vec![
            (CI, 4, vec![img("app", "1.0"), other]),
            (CI, 7, vec![img("app", "1.0")]),
        ],
    );
    vec![
        ("a", vec![(CI, F5A.to_string())], PATHS_IMG, a),
        ("a′", vec![(CI, F5A2.to_string())], PATHS_IMG, a2),
        (
            "b",
            vec![(CI, F5B.to_string()), (CHILD, F5B_CHILD.to_string())],
            PATHS_IMG,
            b,
        ),
        ("c", vec![(CI, F5C.to_string())], PATHS_TOOLS, c),
    ]
}

/// T38, §G.2 F5 × E1 (site pin), both modes, every A–C key on: the waived
/// definition is never written, and its per-file row is dropped from the
/// output (`edit_sites`, §D.1 item 5): exact rows. `$TAG` sits in the
/// waived definition, so the only site is a definition line: T8 refuses it
/// (`defs_at`) and nothing is written, not even `image: $IMG@…` ((a′), (b),
/// (c): the definition is also read differently elsewhere).
#[test]
fn fam_waiver_e1_site_pin() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, files, paths, want) in f5_cells(mode) {
            let r = run(&refs(&files), paths, true, extra, &[]);
            fails.cell(&format!("F5 ({shape})"), &r, mode, &want);
        }
    }
    fails.done();
}

/// T38, §G.2 F5 × E2 (site comment): no comment on a definition line, nor
/// anywhere else.
#[test]
fn fam_waiver_e2_site_comment() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, files, paths, want) in f5_cells(mode) {
            let r = run(&refs(&files), paths, true, extra, &[]);
            let what = format!("F5 ({shape}) {mode}");
            fails.eq(
                &format!("{what} comments"),
                comments(&r),
                BTreeMap::new(),
                &r,
            );
            fails.eq(&format!("{what} rows"), r.rows(), want.rows, &r);
            fails.ctl(&what, &r, mode);
        }
    }
    fails.done();
}

/// F5's E3 expectation of `shape` in `mode`: `TAG` bumped from `1.0` (digest
/// `old`) to `1.1` (`new`).
fn f5_repin(shape: &str, mode: &str, old: &str, new: &str) -> Expect {
    let (line, from, to) = match shape {
        "a" => (5, "$IMG", "$IMG"),
        _ => (3, "reg.example.com/app:$TAG", "reg.example.com/app:$TAG"),
    };
    let readers = vec![(CI, line, vec![img("app", "1.1")])];
    let row = match (shape, mode) {
        (_, "no_variables") if shape != "a" => {
            return rows_only(&[&format!(".gitlab-ci.yml:3 image {OFF}")], readers);
        }
        ("a″", _) => format!(
            ".gitlab-ci.yml:3 image pinned (tag moved: 1.1 was {}, now {}; re-pinned (moved-tags.floating = quiet))",
            &old[..19],
            &new[..19]
        ),
        _ => format!(".gitlab-ci.yml:{line} image pinned"),
    };
    let mut rows = match (shape, mode) {
        ("a", "default") => vec![
            ".gitlab-ci.yml:2 image unresolved (resolved anyway needs .gitlab-ci.yml:3 to hold no definition's value)"
                .to_string(),
        ],
        ("a", _) => vec![format!(".gitlab-ci.yml:2 image {OFF}")],
        _ => Vec::new(),
    };
    rows.push(row);
    let comment = if shape == "a″" { "1.0" } else { "1.1" };
    Expect {
        rows,
        edits: vec![edit(
            CI,
            &format!("{from}@{old}  # 1.0\n"),
            &format!("{to}@{new}  # {comment}\n"),
        )],
        readers,
    }
}

/// T38, §G.2 F5 × E3 (recorded-tag re-pin), `TAG` bumped to `1.1`, both
/// modes; rows and bytes equal the keys-off run. (a) after its first run
/// (`image: $IMG@<d 1.0>  # 1.0`): the definition unchanged, the use
/// re-pinned per file with one comment (default mode also reports the
/// definition `unresolved`: `$TAG` names different artifacts). (a″) a hand-written definition tail
/// (`IMG: reg/app:$TAG@<d 1.0>  # 1.0`) without a waiver: the moved-tag
/// verdict as keys-off (M2; D420: a definition's tail keeps the guard);
/// (a‴) the same tail waived: the waived definition re-pins per file.
#[test]
fn fam_waiver_e3_recorded_repin() {
    let (old, new) = (dg("app", "1.0"), dg("app", "1.1"));
    let a = format!(
        "variables:\n  TAG: \"1.1\"\n  IMG: reg.example.com/app:$TAG\na:\n  image: $IMG@{old}  # 1.0\n  script:\n    - echo $TAG\n"
    );
    let a3 = format!(
        "variables:\n  TAG: \"1.1\"\n  IMG: reg.example.com/app:$TAG@{old}  # 1.0\na:\n  image: $IMG\n"
    );
    let cells = [
        ("a", &a, PATHS_IMG),
        ("a″", &a3, ""),
        ("a‴", &a3, PATHS_IMG),
    ];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, paths) in cells {
            let files = [(CI, text.as_str())];
            let r = run(&files, paths, true, extra, &[]);
            let off = run(&files, paths, false, extra, &[]);
            let want = f5_repin(shape, mode, &old, &new);
            let what = format!("F5 ({shape})");
            fails.cell(&what, &r, mode, &want);
            // N3 (D495): shape (a)'s group is cleared by the site fixpoint; its
            // row names the site, in place of the keys-off row's text.
            let n3 = "resolved anyway needs .gitlab-ci.yml:3 to hold no definition's value";
            let off_rows = (off.rows().into_iter())
                .map(|row| match (shape, mode, row.find("(")) {
                    ("a", "default", Some(at)) if row.contains("different artifacts") => {
                        format!("{}({n3})", &row[..at])
                    }
                    _ => row,
                })
                .collect::<Vec<_>>();
            fails.eq(
                &format!("{what} {mode} keys-off rows"),
                r.rows(),
                off_rows,
                &r,
            );
            fails.eq(
                &format!("{what} {mode} keys-off bytes"),
                own(&r),
                own(&off),
                &r,
            );
        }
    }
    fails.done();
}

// ------------------------------------------------------ F6 stopped scans

/// `exceeded_reason(Budget)` and `exceeded_reason(ScanCut)` (pin-core
/// `run/pass.rs`).
const BUDGET: &str = "the project model exceeds its limit (raise limits.project-units)";
const SCAN_CUT: &str = "the project model exceeds its scan limit (raise limits.project-units)";

/// `occdense` (`pin-gitlab-ci/tests/budget_memory.rs`), copied: `n` run
/// files, each 100 globals and one job whose 20 script lines each read all
/// of them.
fn occdense(n: usize) -> Vec<(String, String)> {
    let defs: String = (0..100).map(|k| format!("  V{k}: v\n")).collect();
    let reads: String = (0..100).map(|k| format!("$V{k} ")).collect();
    let script = format!("    - \"{reads}\"\n").repeat(20);
    let text = format!("variables:\n{defs}d:\n  script:\n{script}");
    (0..n)
        .map(|i| (format!("r{i}.gitlab-ci.yml"), text.clone()))
        .collect()
}

/// F6's E1/E2 shape: an image read with `$TAG` also echoed (other-readers).
const F6: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n  script:\n    - echo $TAG\n";

/// How a project is stopped: the bulk files and extra arguments, and the
/// reason every variable row names.
type Stop = (
    &'static str,
    Vec<(String, String)>,
    &'static [&'static str],
    &'static str,
);

/// `Budget` via the lowest `--project-units` (8 `occdense` files).
fn budget() -> Stop {
    (
        "Budget",
        occdense(8),
        &["--project-units", "100000"],
        BUDGET,
    )
}

/// `ScanCut` at the default units (650 `occdense` files, T26 H2).
fn scan_cut() -> Stop {
    ("ScanCut", occdense(650), &[], SCAN_CUT)
}

/// Runs `main` (`.gitlab-ci.yml`) with every A–C key on in `mode`, once
/// stopped by `stop` and once alone; asserts the stopped run (nothing
/// written, the lane control included, rows name the cause) and returns
/// both.
fn stopped(
    fails: &mut Fails,
    main: &str,
    stop: &Stop,
    mode: &str,
    extra: &[&str],
    want: &[&str],
) -> (Ran, Ran) {
    let (cause, bulk, args, _) = stop;
    let mut files = vec![(CI, main)];
    files.extend(bulk.iter().map(|(f, t)| (f.as_str(), t.as_str())));
    let r = run(&files, "", true, extra, args);
    let alone = run(&[(CI, main)], "", true, extra, &[]);
    let what = format!("F6 {cause} {mode}");
    let want: Vec<String> = want.iter().map(|x| x.to_string()).collect();
    fails.eq(&format!("{what} rows"), r.rows(), want, &r);
    fails.eq(
        &format!("{what} bytes"),
        r.after.clone(),
        r.before.clone(),
        &r,
    );
    fails.eq(&format!("{what} exit"), r.out.code, 0, &r);
    (r, alone)
}

/// F6 × E1/E2 in both modes for `stop`: stopped, nothing written and no
/// comment; alone, the same shape is pinned anyway at its site (default)
/// with one comment — the table is on, and the stop is what refuses.
fn f6_e12(fails: &mut Fails, stop: &Stop) {
    for (mode, extra) in MODES {
        let want = format!(".gitlab-ci.yml:4 image skipped ({})", stop.3);
        let (r, alone) = stopped(fails, F6, stop, mode, extra, &[&want]);
        fails.eq(
            &format!("F6 {} {mode} comments", stop.0),
            comments(&r),
            BTreeMap::new(),
            &r,
        );
        let pinned = Expect {
            rows: vec![".gitlab-ci.yml:4 image pinned anyway other-readers".to_string()],
            edits: vec![edit(
                CI,
                "app:$TAG\n",
                &format!("app:$TAG@{}  # 1.0\n", dg("app", "1.0")),
            )],
            readers: vec![(CI, 4, vec![img("app", "1.0")])],
        };
        let want = match mode {
            "default" => pinned,
            _ => rows_only(&[&format!(".gitlab-ci.yml:2 image {OFF}")], Vec::new()),
        };
        fails.cell(&format!("F6 alone ({})", stop.0), &alone, mode, &want);
    }
}

/// F6 × E3 for `stop`: `TAG` bumped to `1.1` under an anyway pin of `1.0`;
/// stopped, nothing written and the rows name the cause; alone, re-pinned.
fn f6_e3(fails: &mut Fails, stop: &Stop) {
    let (old, new) = (dg("app", "1.0"), dg("app", "1.1"));
    let main = format!(
        "variables:\n  TAG: \"1.1\"\na:\n  image: reg.example.com/app:$TAG@{old}  # 1.0\n  script:\n    - echo $TAG\n"
    );
    for (mode, extra) in MODES {
        let want = format!(".gitlab-ci.yml:4 image skipped ({})", stop.3);
        let (_, alone) = stopped(fails, &main, stop, mode, extra, &[&want]);
        let want = Expect {
            rows: vec![".gitlab-ci.yml:4 image pinned".to_string()],
            edits: vec![edit(
                CI,
                &format!("@{old}  # 1.0\n"),
                &format!("@{new}  # 1.1\n"),
            )],
            readers: vec![(CI, 4, vec![img("app", "1.1")])],
        };
        fails.cell(&format!("F6 alone ({})", stop.0), &alone, mode, &want);
    }
}

/// T39, §G.2 F6 × E1 (site pin), `Budget` (lowest `[limits]
/// project-units`), both modes, every A–C key on: nothing written (the
/// lane control included), every row names the cause.
#[test]
fn fam_stopped_e1_site_pin() {
    let mut fails = Fails::default();
    f6_e12(&mut fails, &budget());
    fails.done();
}

/// T39, §G.2 F6 × E2 (site comment), `Budget`: no comment.
#[test]
fn fam_stopped_e2_site_comment() {
    let mut fails = Fails::default();
    f6_e12(&mut fails, &budget());
    fails.done();
}

/// T39, §G.2 F6 × E3 (recorded-tag re-pin), `Budget`: nothing written,
/// rows name the cause.
#[test]
fn fam_stopped_e3_recorded_repin() {
    let mut fails = Fails::default();
    f6_e3(&mut fails, &budget());
    fails.done();
}

/// T39, §G.2 F6 × E1, E2, E3 with `ScanCut` (650 `occdense` files at the
/// default units; a release-only shape, as T26's; about 60 s in debug).
/// The §G.2 plant (`pipeline/mod.rs` keeps the uses' values instead of
/// `Err(over())`) reaches only this stop: under `Budget` the meter has
/// already failed the compositions.
#[test]
#[ignore = "release: scan-cut shape"]
fn fam_stopped_scan_cut_e1_e2_e3() {
    let mut fails = Fails::default();
    f6_e12(&mut fails, &scan_cut());
    f6_e3(&mut fails, &scan_cut());
    fails.done();
}

// ------------------------------- Security review 3 (V1d3.T41a–T41d)

/// T41a (security review 3 M1): `$REG/busybox:1.36` (an own-tail use whose
/// tag is in its own literal, so it reads no recorded tag) beside two
/// anyway pins of `$T` on one flow line; `pins` holds the digests after
/// each image (`@…`), and `comment` ends the line.
fn m1_line(t: &str, pins: [&str; 3], comment: &str) -> String {
    let [b, a, p] = pins;
    format!(
        "variables:\n  T: \"{t}\"\n  REG: reg.example.com\na:\n  services: [$REG/busybox:1.36{b}, reg.example.com/alpine:$T{a}, reg.example.com/python:$T{p}]{comment}\n  script: [x]\n"
    )
}

/// `@<digest of reg.example.com/<repo>:<tag>>`.
fn at(repo: &str, tag: &str) -> String {
    format!("@{}", dg(repo, tag))
}

/// T41a (M1), both modes: run 1 writes the site comment `# 3.12` on the
/// busybox line (default mode); after the bump to `3.13`, `--check` fails
/// and the run re-pins alpine and python with `# 3.13`, busybox unchanged
/// (it never read the comment, so it leaves no tag there).
#[test]
fn t41a_own_tag_use_beside_anyway_pins_bumps() {
    let bb = at("busybox", "1.36");
    let pinned = |t: &str| [bb.clone(), at("alpine", t), at("python", t)];
    let p12 = pinned("3.12");
    let p12: [&str; 3] = [&p12[0], &p12[1], &p12[2]];
    let p13 = pinned("3.13");
    let p13: [&str; 3] = [&p13[0], &p13[1], &p13[2]];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        let start = m1_line("3.12", ["", "", ""], "");
        let r1 = run(&[(CI, &start)], "", true, extra, &[]);
        if mode == "default" {
            let want = m1_line("3.12", p12, "  # 3.12");
            fails.eq(
                &format!("{mode} run 1 bytes"),
                own(&r1)[CI].clone(),
                want,
                &r1,
            );
        }
        let bumped = m1_line("3.13", p12, "  # 3.12");
        let check = run(&[(CI, &bumped)], "", true, extra, &["--check"]);
        fails.eq(&format!("{mode} --check rc"), check.out.code, 1, &check);
        let r2 = run(&[(CI, &bumped)], "", true, extra, &[]);
        let want = m1_line("3.13", p13, "  # 3.13");
        fails.eq(
            &format!("{mode} run 2 bytes"),
            own(&r2)[CI].clone(),
            want,
            &r2,
        );
        fails.eq(&format!("{mode} run 2 rc"), r2.out.code, 0, &r2);
    }
    fails.done();
}

/// T41a (M1, the L13 caveat): `[alpine:$A@<3.12>, python:$B@<3.12>]  #
/// 3.12` with only `B` bumped to `3.13`: the line's comment cannot read
/// both tags, so python's re-pin is refused; its row is `unresolved`
/// naming the stale pin (exit 1, `--check` exit 1), nothing written.
#[test]
fn t41a_partial_bump_names_the_stale_pin() {
    let text = format!(
        "variables:\n  A: \"3.12\"\n  B: \"3.13\"\na:\n  services: [reg.example.com/alpine:$A{}, reg.example.com/python:$B{}]  # 3.12\n  script: [x]\n",
        at("alpine", "3.12"),
        at("python", "3.12")
    );
    let stale = &dg("python", "3.12")[..19];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        let check = run(&[(CI, &text)], "", true, extra, &["--check"]);
        fails.eq(&format!("{mode} --check rc"), check.out.code, 1, &check);
        let r = run(&[(CI, &text)], "", true, extra, &[]);
        fails.eq(&format!("{mode} rc"), r.out.code, 1, &r);
        fails.eq(
            &format!("{mode} bytes"),
            own(&r)[CI].clone(),
            text.clone(),
            &r,
        );
        let python = r
            .rows()
            .into_iter()
            .find(|row| row.contains(" unresolved ("));
        let names = python.is_some_and(|row| row.contains(&format!("stale pin {stale}")));
        fails.eq(&format!("{mode} row names the stale pin"), names, true, &r);
    }
    fails.done();
}

/// T45a (final review 3 M1; D439), both modes, table on and off: the
/// review's `$A/$B` shape. The line's one `# 3.12` cannot record python's
/// new tag `3.13` beside alpine's `3.12`, so python's row names the cause
/// and the remedy, not the generic `no safe place for comment`; exit 1,
/// `--check` exit 1, nothing written; alpine keeps the generic skip.
#[test]
fn t45a_shared_comment_row_names_tags_and_remedy() {
    let text = format!(
        "variables:\n  A: \"3.12\"\n  B: \"3.13\"\na:\n  services: [reg.example.com/alpine:$A{}, reg.example.com/python:$B{}]  # 3.12\n  script: [x]\n",
        at("alpine", "3.12"),
        at("python", "3.12")
    );
    let stale = &dg("python", "3.12")[..19];
    let want = [
        ".gitlab-ci.yml:5 service skipped (no safe place for comment)".to_string(),
        format!(
            ".gitlab-ci.yml:5 service unresolved (stale pin {stale} kept: one comment on this line for tags 3.12 and 3.13; put the images on separate lines)"
        ),
    ];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for table in [true, false] {
            let what = format!("{mode} table {table}");
            let r = run(&[(CI, &text)], "", table, extra, &[]);
            fails.eq(&format!("{what}: rows"), r.rows(), want.to_vec(), &r);
            fails.eq(&format!("{what}: rc"), r.out.code, 1, &r);
            let bytes = own(&r)[CI].clone();
            fails.eq(&format!("{what}: bytes"), bytes, text.clone(), &r);
            let check = run(&[(CI, &text)], "", table, extra, &["--check"]);
            fails.eq(&format!("{what}: --check rc"), check.out.code, 1, &check);
        }
    }
    fails.done();
}

/// T45b (final review 3 L1): `$T` moved to `3.13` over a pin `# 3.12`
/// whose digest no alpine tag serves (python 3.12's), so the record does
/// not verify (D427) and the moved-tag guard decides: in the run file
/// (`twin`), escaped in the run file (`escaped`), or in `tpl.yml` read as
/// a context file (`context`).
fn l1_block(shape: &str) -> Vec<(&'static str, String)> {
    let p = at("python", "3.12");
    let vars = "variables:\n  T: \"3.13\"\n";
    match shape {
        "twin" => vec![(
            CI,
            format!("{vars}a: {{image: reg.example.com/alpine:$T{p}}}  # 3.12\n"),
        )],
        "escaped" => vec![(
            CI,
            format!("{vars}a: {{image: \"reg.example.com/\\x61lpine:$T{p}\"}}  # 3.12\n"),
        )],
        _ => vec![
            (
                CI,
                format!("include: [tpl.yml]\n{vars}a:\n  extends: .t\n  script: [x]\n"),
            ),
            (
                "tpl.yml",
                format!(".t: {{image: reg.example.com/alpine:$T{p}}}  # 3.12\n"),
            ),
        ],
    }
}

/// T45b (L1; D440), both modes, table on and off, every moved-tag class
/// `block`: an escaped pin (D438) and a context-file pin (D437) whose
/// plan is the moved verdict get their run-file twin's row at their own
/// line (`unresolved (tag moved: …)`), exit 1, `--check` exit 1, nothing
/// written; never silent.
#[test]
fn t45b_blocked_stale_pin_is_never_silent() {
    let block = "[moved-tags]\nimage-exact = \"block\"\nfloating = \"block\"\n";
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for table in [true, false] {
            let twin = run(&refs(&l1_block("twin")), block, table, extra, &[]);
            let rows = twin.rows();
            let what = format!("{mode} table {table}");
            let moved = rows
                .first()
                .filter(|r| r.contains(" unresolved (tag moved"));
            fails.eq(
                &format!("{what} twin: moved row"),
                moved.is_some(),
                true,
                &twin,
            );
            let reason = moved.and_then(|r| r.split_once(" image ")).map(|(_, x)| x);
            for (shape, at) in [("escaped", ".gitlab-ci.yml:3"), ("context", "tpl.yml:1")] {
                let what = format!("{what} {shape}");
                let files = l1_block(shape);
                let r = run(&refs(&files), block, table, extra, &[]);
                let want = reason.map(|x| format!("{at} image {x}"));
                let row = want.is_some_and(|w| r.rows().contains(&w));
                fails.eq(&format!("{what}: the twin's row"), row, true, &r);
                fails.eq(&format!("{what}: rc"), r.out.code, 1, &r);
                let same = files.iter().all(|(f, t)| own(&r)[*f] == *t);
                fails.eq(&format!("{what}: nothing written"), same, true, &r);
                let check = run(&refs(&files), block, table, extra, &["--check"]);
                fails.eq(&format!("{what}: --check rc"), check.out.code, 1, &check);
            }
        }
    }
    fails.done();
}

/// T45e: `reg.example.com/probe:$T` holding probe 3.12's pin `# 3.12`,
/// escaped in the run file (`escaped`, D438) or in `tpl.yml` read as a
/// context file (`context`, D437), with `T` at `t`.
fn n2_shape(shape: &str, t: &str) -> Vec<(&'static str, String)> {
    let p = format!("@{}", dg("probe", "3.12"));
    let vars = format!("variables:\n  T: \"{t}\"\n");
    match shape {
        "escaped" => vec![(
            CI,
            format!("{vars}a: {{image: \"reg.example.com/\\x70robe:$T{p}\"}}  # 3.12\n"),
        )],
        _ => vec![
            (
                CI,
                format!("include: [tpl.yml]\n{vars}a:\n  extends: .t\n  script: [x]\n"),
            ),
            (
                "tpl.yml",
                format!(".t: {{image: reg.example.com/probe:$T{p}}}  # 3.12\n"),
            ),
        ],
    }
}

/// T45e (final review 3 N2; D437, D438 request scope), both modes, table
/// on and off: a context-file or escaped pin whose record equals its
/// composed tag (`T` 3.12) costs no manifest request for its repository;
/// a differing record (`T` 3.13) costs exactly one resolution, the one an
/// explicit run of the use makes (D427): one request for the composed tag
/// and one for the recorded tag, none repeated.
#[test]
fn t45e_context_and_escaped_pins_request_scope() {
    let probe = |r: &Ran| -> Vec<String> {
        let mut got: Vec<String> = (r.requests.iter())
            .filter_map(|p| p.strip_prefix("/h/reg.example.com/v2/probe/manifests/"))
            .map(str::to_string)
            .collect();
        got.sort();
        got
    };
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for table in [true, false] {
            for shape in ["escaped", "context"] {
                let what = format!("{mode} table {table} {shape}");
                let equal = run(&refs(&n2_shape(shape, "3.12")), "", table, extra, &[]);
                fails.eq(&format!("{what}: equal"), probe(&equal), vec![], &equal);
                let differs = run(&refs(&n2_shape(shape, "3.13")), "", table, extra, &[]);
                let want = vec!["3.12".to_string(), "3.13".to_string()];
                fails.eq(&format!("{what}: differs"), probe(&differs), want, &differs);
            }
        }
    }
    fails.done();
}

/// T41b (security review 3 L1): a flow line holding a per-file literal
/// (`busybox:1.36`, a foreign line) beside an anyway use of `$T`, and a
/// second anyway use of `$T` on its own line.
fn l1_shape(t: &str) -> String {
    format!(
        "variables:\n  T: \"{t}\"\na:\n  services: [reg.example.com/busybox:1.36, reg.example.com/alpine:$T]\n  image: reg.example.com/python:$T\n  script: [x]\n"
    )
}

/// T41b (L1), both modes: no site pin and no site comment on a foreign
/// line (the per-file literal owns its comment; D418). Run 1, then `T`
/// bumped to `3.13` and run again under `[moved-tags] floating = "block"`
/// and under the defaults: no false moved-tag alarm, and no line keeps a
/// stale `# 3.12`.
#[test]
fn t41b_foreign_line_gets_no_site_pin() {
    let block = "[moved-tags]\nfloating = \"block\"\n";
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        let r1 = run(&[(CI, &l1_shape("3.12"))], "", true, extra, &[]);
        let services = r1.after[CI].lines().nth(3).unwrap_or_default().to_string();
        let want = "  services: [reg.example.com/busybox:1.36@";
        let first =
            services.starts_with(want) && services.ends_with(", reg.example.com/alpine:$T]");
        fails.eq(
            &format!("{mode} run 1: no site pin on the foreign line"),
            first,
            true,
            &r1,
        );
        let bumped = r1.after[CI].replace("\"3.12\"", "\"3.13\"");
        for config in [block, ""] {
            let r2 = run(&[(CI, &bumped)], config, true, extra, &[]);
            let what = format!("{mode} run 2 {config:?}");
            let moved = r2.rows().iter().any(|row| row.contains("tag moved"));
            fails.eq(&format!("{what}: a moved-tag row"), moved, false, &r2);
            let stale = own(&r2)[CI].contains("# 3.12");
            fails.eq(&format!("{what}: a stale # 3.12"), stale, false, &r2);
        }
    }
    fails.done();
}

/// T41c (security review 3 L2): job a's site is a double-quoted scalar
/// with an escape (`\x61` = `a`), job b's a plain scalar, both reading
/// `$T` for different artifacts.
const L2: &str = r#"variables:
  T: "3.12"
a: {image: "reg.example.com/\x61lpine:$T"}
b: {image: reg.example.com/python:$T}
"#;

/// T41c (L2), both modes: the escaped site is refused alone (`skipped
/// (edit site has escapes)`, as `route.rs`), and b's site pin survives
/// (default mode; `--no-variables` writes no site pin); exit 0, no
/// internal row.
#[test]
fn t41c_escaped_site_refused_alone() {
    let b = format!(
        "b: {{image: reg.example.com/python:$T{}}}  # 3.12\n",
        at("python", "3.12")
    );
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        let r = run(&[(CI, L2)], "", true, extra, &[]);
        let rows = r.rows();
        let internal = rows.iter().any(|row| row.contains("internal"));
        fails.eq(&format!("{mode} an internal row"), internal, false, &r);
        fails.eq(&format!("{mode} rc"), r.out.code, 0, &r);
        if mode == "default" {
            let a = ".gitlab-ci.yml:3 image skipped (edit site has escapes)";
            fails.eq(
                &format!("{mode} a's row"),
                rows.contains(&a.to_string()),
                true,
                &r,
            );
            let want = L2.replace("b: {image: reg.example.com/python:$T}\n", &b);
            fails.eq(&format!("{mode} bytes"), own(&r)[CI].clone(), want, &r);
        }
    }
    fails.done();
}

/// T41d (security review 3 L3): `$T` read for python in the run file and
/// for alpine in `tpl.yml`, which a directory run reads as a context file.
const L3: [(&str, &str); 2] = [
    (
        CI,
        "include: [tpl.yml]\nvariables:\n  T: \"3.12\"\na:\n  extends: .t\n  services: [reg.example.com/python:$T]\n  script: [x]\n",
    ),
    ("tpl.yml", ".t:\n  image: reg.example.com/alpine:$T\n"),
];

/// T41d (L3), both modes: a group with a use in a context file does not
/// dissolve (D434), so with every A–C key on it keeps the row it has
/// with the keys off (default: `unresolved ($T is used for different
/// artifacts: …)`, exit 1), the context reader never drops out of the
/// report, and nothing is written.
#[test]
fn t41d_context_file_use_keeps_the_group_row() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        let on = run(&L3, "", true, extra, &[]);
        let off = run(&L3, "", false, extra, &[]);
        fails.eq(&format!("{mode} rows on = off"), on.rows(), off.rows(), &on);
        fails.eq(
            &format!("{mode} rc on = off"),
            on.out.code,
            off.out.code,
            &on,
        );
        fails.eq(&format!("{mode} bytes"), own(&on), own(&off), &on);
        if mode == "default" {
            let row = on
                .rows()
                .iter()
                .any(|r| r.contains("is used for different artifacts"));
            fails.eq(&format!("{mode} group row"), row, true, &on);
        }
    }
    fails.done();
}

/// T41g (spot check 3 M-pre): `$T` bumped to `3.13` after an explicit run
/// of both files pinned python (the run file) and alpine in `tpl.yml`
/// (a context file in a directory run) for `3.12`, each with `# 3.12`.
fn m_pre() -> [(&'static str, String); 2] {
    [
        (
            CI,
            format!(
                "include: [tpl.yml]\nvariables:\n  T: \"3.13\"\na:\n  extends: .t\n  services: [reg.example.com/python:$T{}]  # 3.12\n  script: [x]\n",
                at("python", "3.12")
            ),
        ),
        (
            "tpl.yml",
            format!(
                ".t:\n  image: reg.example.com/alpine:$T{}  # 3.12\n",
                at("alpine", "3.12")
            ),
        ),
    ]
}

/// T41g (M-pre), both modes, table on (every A–C key) and off: a
/// directory run re-pins python and cannot write `tpl.yml`, so the
/// context use holding alpine's 3.12 pin gets
/// `unresolved (stale pin <12> kept: in a context file)` at `tpl.yml:2`,
/// exit 1, and the next `--check` exits 1 too; `tpl.yml` is unchanged.
/// With `T` back at `3.12` (the held pins correct) no row names
/// `tpl.yml`.
#[test]
fn t41g_context_file_stale_pin_is_unresolved() {
    let stale = &dg("alpine", "3.12")[..19];
    let want = format!("tpl.yml:2 image unresolved (stale pin {stale} kept: in a context file)");
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for table in [true, false] {
            let what = format!("{mode} table {table}");
            let files = m_pre();
            let r = run(&refs(&files), "", table, extra, &[]);
            let row = r.rows().contains(&want);
            fails.eq(&format!("{what}: the stale-pin row"), row, true, &r);
            fails.eq(&format!("{what}: rc"), r.out.code, 1, &r);
            let tpl = own(&r)["tpl.yml"].clone();
            fails.eq(&format!("{what}: tpl.yml"), tpl, files[1].1.clone(), &r);
            let after = [
                (CI, own(&r)[CI].clone()),
                ("tpl.yml", own(&r)["tpl.yml"].clone()),
            ];
            let check = run(&refs(&after), "", table, extra, &["--check"]);
            fails.eq(&format!("{what}: --check rc"), check.out.code, 1, &check);
            let row = check.rows().contains(&want);
            fails.eq(&format!("{what}: --check row"), row, true, &check);
            let fresh = files.map(|(f, t)| (f, t.replace("\"3.13\"", "\"3.12\"")));
            let ok = run(&refs(&fresh), "", table, extra, &[]);
            let tpl_row = ok.rows().iter().any(|row| row.starts_with("tpl.yml"));
            fails.eq(&format!("{what}: a correct pin's row"), tpl_row, false, &ok);
        }
    }
    fails.done();
}

/// T41h (spot check 3 L-pre): an escaped token holding alpine's 3.12 pin
/// after `T` moved to `3.13`, alone (`flow = false`) or in a flow list
/// beside `$REG/busybox`.
fn l_pre(flow: bool) -> String {
    let a = at("alpine", "3.12");
    let image = match flow {
        false => format!("a: {{image: \"reg.example.com/\\x61lpine:$T{a}\"}}  # 3.12\n"),
        true => format!(
            "a:\n  services: [$REG/busybox:1.36, \"reg.example.com/\\x61lpine:$T{a}\"]  # 3.12\n  script: [x]\n"
        ),
    };
    format!("variables:\n  T: \"3.13\"\n  REG: reg.example.com\n{image}")
}

/// T41h: the L-pre token in an included file, read by `a` in the run file.
fn l_pre_context() -> [(&'static str, String); 2] {
    let ci = "include: [tpl.yml]\nvariables:\n  T: \"3.13\"\na:\n  extends: .t\n  script: [x]\n";
    let a = at("alpine", "3.12");
    let tpl = format!(".t: {{image: \"reg.example.com/\\x61lpine:$T{a}\"}}  # 3.12\n");
    [(CI, ci.to_string()), ("tpl.yml", tpl)]
}

/// T41h (L-pre), both modes, table on and off: the escape refusal of a
/// re-pin that would replace the held 3.12 digest is the D431 row
/// `unresolved (stale pin <12> kept: edit site has escapes)`, exit 1,
/// `--check` exit 1, nothing written to the escaped token; a first pin
/// at the escaped token (`$T-slim`: the token is the edit site) stays
/// `skipped (edit site has escapes)` (default mode; no row is unresolved in either mode). Exit codes in
/// default mode without the table include the lane control's rows.
#[test]
fn t41h_escape_refusal_of_a_repin_names_the_stale_pin() {
    let stale = &dg("alpine", "3.12")[..19];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for table in [true, false] {
            for flow in [false, true] {
                let what = format!("{mode} table {table} flow {flow}");
                let kind = if flow { "service" } else { "image" };
                let want =
                    format!("{kind} unresolved (stale pin {stale} kept: edit site has escapes)");
                let text = l_pre(flow);
                let r = run(&[(CI, &text)], "", table, extra, &[]);
                let row = r.rows().iter().any(|row| row.ends_with(&want));
                fails.eq(&format!("{what}: the stale-pin row"), row, true, &r);
                fails.eq(&format!("{what}: rc"), r.out.code, 1, &r);
                let kept = own(&r)[CI].contains(&format!("\\x61lpine:$T{}", at("alpine", "3.12")));
                fails.eq(&format!("{what}: token kept"), kept, true, &r);
                let check = run(&[(CI, &text)], "", table, extra, &["--check"]);
                fails.eq(&format!("{what}: --check rc"), check.out.code, 1, &check);
            }
            let first =
                "variables:\n  T: \"3.13\"\na: {image: \"reg.example.com/\\x61lpine:$T-slim\"}\n";
            let r = run(&[(CI, first)], "", table, extra, &[]);
            let what = format!("{mode} table {table} first pin");
            let unresolved = r.rows().iter().any(|row| row.contains(" unresolved"));
            fails.eq(&format!("{what}: unresolved"), unresolved, false, &r);
            if mode == "default" {
                let skip = ".gitlab-ci.yml:3 image skipped (edit site has escapes)";
                let row = r.rows().contains(&skip.to_string());
                fails.eq(&format!("{what}: skipped"), row, true, &r);
            }
            let what = format!("{mode} table {table} context file");
            let files = l_pre_context();
            let r = run(&refs(&files), "", table, extra, &[]);
            let want =
                format!("tpl.yml:1 image unresolved (stale pin {stale} kept: in a context file)");
            fails.eq(
                &format!("{what}: the stale-pin row"),
                r.rows().contains(&want),
                true,
                &r,
            );
            fails.eq(&format!("{what}: rc"), r.out.code, 1, &r);
            let tpl = own(&r)["tpl.yml"].clone();
            fails.eq(&format!("{what}: tpl.yml"), tpl, files[1].1.clone(), &r);
        }
    }
    fails.done();
}

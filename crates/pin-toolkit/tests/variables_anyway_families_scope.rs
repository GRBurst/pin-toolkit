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
                true => ".gitlab-ci.yml:4 image skipped ($TAG is also used at .gitlab-ci.yml:9 (forwarded to child pipeline child.gitlab-ci.yml))".to_string(),
                false => format!(".gitlab-ci.yml:4 image {OFF}"),
            },
            &format!("{TPL}:2 image {FORWARDED}"),
        ],
        vec![(TPL, 2, vec![img("app", "1.0"), img("app", "2.0")])],
    );
    let pinned = |var: &str, tag: &str, line: usize| match default {
        true => Expect {
            rows: vec![format!(
                ".gitlab-ci.yml:4 image pinned anyway other-readers"
            )],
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

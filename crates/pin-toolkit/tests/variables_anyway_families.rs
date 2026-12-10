//! The wrong-digest families F1–F3 of resolve anyway (V1d-3 Lane X1, §G.2:
//! aliases, `!reference`, anchors on include entries) × the edit routes
//! E1 (site pin), E2 (site comment) and E3 (recorded-tag re-pin), at the
//! binary level in both modes with every A–C key on.
#![cfg(all(unix, feature = "gitlab-ci"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod families;
mod support;

use std::collections::BTreeMap;

use families::*;

// ------------------------------------------------------------ F1 aliases

/// F1 (a): `.tpl: &img` read as `image: *img` by job a (top `TAG`) and by
/// job b (`TAG: "2.0"`).
const F1A: &str = ".tpl: &img reg.example.com/app:$TAG\nvariables:\n  TAG: \"1.0\"\na:\n  image: *img\nb:\n  variables:\n    TAG: \"2.0\"\n  image: *img\n";
/// F1 (b): `FULL: *img` (a definition at the anchored scalar) pulled by a
/// script.
const F1B: &str = ".tpl: &img reg.example.com/app:$TAG\nvariables:\n  TAG: \"1.0\"\n  FULL: *img\na:\n  image: *img\n  script: [docker pull $FULL]\n";
/// F1 (c): `<<: *base` of `{image: reg/app:$TAG}` into job a (top `TAG`)
/// and job b (`TAG: "2.0"`); the script makes each `TAG` case B.
const F1C: &str = "variables:\n  TAG: \"1.0\"\n.base: &base\n  image: reg.example.com/app:$TAG\n  script: [echo $TAG]\na:\n  <<: *base\nb:\n  <<: *base\n  variables:\n    TAG: \"2.0\"\n";
/// F1 (d), H-1: the anchored use read again by `services: [*img]` in the
/// same job, same `TAG` (case B by the script).
const F1D: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: &img reg.example.com/app:$TAG\n  services: [*img]\n  script: [echo $TAG]\n";
/// F1 (e): `<<: *base` into two jobs that read the same `TAG`: one scalar,
/// two uses composing one artifact (case B by the script).
const F1E: &str = "variables:\n  TAG: \"1.0\"\n.base: &base\n  image: reg.example.com/app:$TAG\n  script: [echo $TAG]\na:\n  <<: *base\nb:\n  <<: *base\n";

/// The F1 row of a use read through an alias (refused at parse).
const NO_POSITION: &str =
    "skipped (no editable position: the value comes from an anchor or !reference)";

/// The E1/E2 shapes of F1 with each mode's expectation.
fn f1_cells(mode: &str) -> Vec<(&'static str, &'static str, Expect)> {
    let default = mode == "default";
    let off = "skipped (pinning off by --no-variables)";
    let (a10, a20) = (img("app", "1.0"), img("app", "2.0"));
    let c = match default {
        true => vec![format!(
            ".gitlab-ci.yml:4 image unresolved (resolves to different artifacts per job: {a10} (job a), {a20} (job b))"
        )],
        false => vec![
            format!(".gitlab-ci.yml:2 image {off}"),
            format!(".gitlab-ci.yml:11 image {off}"),
        ],
    };
    let c = Expect {
        rows: c,
        edits: Vec::new(),
        readers: vec![(CI, 4, vec![a10.clone(), a20.clone()])],
    };
    let d_image = match default {
        // N3 (D495): the use at line 4 (an alias) fails the group's site.
        true => ".gitlab-ci.yml:2 image skipped (resolved anyway needs every use at .gitlab-ci.yml:4 to be resolved anyway)"
            .to_string(),
        false => format!(".gitlab-ci.yml:2 image {off}"),
    };
    let d_service = format!(".gitlab-ci.yml:4 service {NO_POSITION}");
    let pinned = format!("  image: {a10}@{}  # 1.0\n", dg("app", "1.0"));
    let e = match default {
        true => Expect {
            rows: vec![".gitlab-ci.yml:4 image pinned anyway other-readers".to_string()],
            edits: vec![edit(
                CI,
                &format!("  image: {a10}\n").replace("1.0", "$TAG"),
                &pinned.replace(":1.0@", ":$TAG@"),
            )],
            readers: vec![(CI, 4, vec![a10.clone()])],
        },
        false => rows_only(&[&format!(".gitlab-ci.yml:2 image {off}")], Vec::new()),
    };
    let alias = format!(".gitlab-ci.yml:1 image {NO_POSITION}");
    vec![
        (
            "a",
            F1A,
            rows_only(&[&alias], vec![(CI, 1, vec![a10.clone(), a20.clone()])]),
        ),
        (
            "b",
            F1B,
            rows_only(&[&alias], vec![(CI, 1, vec![a10.clone()])]),
        ),
        ("c", F1C, c),
        (
            "d",
            F1D,
            rows_only(&[&d_image, &d_service], vec![(CI, 4, vec![a10.clone()])]),
        ),
        ("e", F1E, e),
    ]
}

/// T34, §G.2 F1 × E1 (site pin), both modes, every A–C key on. An alias
/// read (`image: *img`, (a), (b), (d)) is refused at parse (`no editable
/// position`), so its site holds a use outside every group and forms no
/// site group (D415): nothing written, rows as keys-off — for (d) the plan
/// expected one pin; the refusal is stricter, and safe. (c) the merge key
/// gives job a and job b one scalar composing `app:1.0` and `app:2.0`:
/// the site group's rule 4 row, nothing written. (e) one scalar, two jobs,
/// one artifact: one pin, one row.
#[test]
fn fam_alias_e1_site_pin() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, want) in f1_cells(mode) {
            let r = run(&[(CI, text)], "", true, extra, &[]);
            fails.cell(&format!("F1 ({shape})"), &r, mode, &want);
        }
    }
    fails.done();
}

/// T34, §G.2 F1 × E2 (site comment): no comment on (a)–(d); exactly one
/// `  # 1.0` on (e)'s shared line, for its two readers.
#[test]
fn fam_alias_e2_site_comment() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, want) in f1_cells(mode) {
            let r = run(&[(CI, text)], "", true, extra, &[]);
            let what = format!("F1 ({shape}) {mode}");
            let want_comments = match (shape, mode) {
                ("e", "default") => comment_map(&[(CI, &[(4, "  # 1.0")])]),
                _ => BTreeMap::new(),
            };
            fails.eq(&format!("{what} comments"), comments(&r), want_comments, &r);
            fails.ctl(&what, &r, mode);
            fails.eq(&format!("{what} rows"), r.rows(), want.rows, &r);
        }
    }
    fails.done();
}

/// F1 E3 (a′): the plan's input, `.tpl: &img …:$TAG@<1.0>  # 1.0` read
/// through aliases by job a (`TAG` `a`) and job b (`TAG` `b`).
fn f1a3(a: &str, b: &str) -> String {
    format!(
        ".tpl: &img reg.example.com/app:$TAG@{}  # 1.0\nvariables:\n  TAG: \"{a}\"\na:\n  image: *img\nb:\n  variables:\n    TAG: \"{b}\"\n  image: *img\n",
        dg("app", "1.0")
    )
}

/// F1 E3 (c′): the merge-key form, `.base: &base {image: …:$TAG@<1.0>  #
/// 1.0}` merged into job a (`TAG` `a`) and job b (`TAG` `b`).
fn f1c3(a: &str, b: &str) -> String {
    format!(
        "variables:\n  TAG: \"{a}\"\n.base: &base\n  image: reg.example.com/app:$TAG@{}  # 1.0\na:\n  <<: *base\nb:\n  <<: *base\n  variables:\n    TAG: \"{b}\"\n",
        dg("app", "1.0")
    )
}

/// T34, §G.2 F1 × E3 (recorded-tag re-pin), both modes. (a′) is refused at
/// parse (alias reads). (c′): one literal scalar read by job a and job b
/// with different `TAG`s: rule 4 across jobs on the literal group, nothing
/// written, whether job a's tag is the recorded one (`1.0`/`2.0`) or the
/// bumped one (`2.0`/`1.0`: a re-pin would hand job b `app:2.0`'s digest).
#[test]
fn fam_alias_e3_recorded_repin() {
    let held = dg("app", "1.0");
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (a, b) in [("2.0", "1.0"), ("1.0", "2.0")] {
            let text = f1a3(a, b);
            let r = run(&[(CI, &text)], "", true, extra, &[]);
            let alias = format!(".gitlab-ci.yml:1 image {NO_POSITION}");
            let readers = vec![(CI, 1, vec![img("app", a), img("app", b)])];
            fails.cell(
                &format!("F1 (a′) {a}/{b}"),
                &r,
                mode,
                &rows_only(&[&alias], readers),
            );
            let text = f1c3(a, b);
            let r = run(&[(CI, &text)], "", true, extra, &[]);
            let row = format!(
                ".gitlab-ci.yml:4 image unresolved (resolves to different artifacts per job: {}@{held} (job a), {}@{held} (job b))",
                img("app", a),
                img("app", b)
            );
            let readers = vec![(CI, 4, vec![img("app", a), img("app", b)])];
            fails.cell(
                &format!("F1 (c′) {a}/{b}"),
                &r,
                mode,
                &rows_only(&[&row], readers),
            );
        }
    }
    fails.done();
}

// ------------------------------------------------------- F2 !reference

/// F2 (a): `.tpl: {image: reg/app:$TAG}` extended by job a (top `TAG`,
/// case B by its script); job b (`TAG: "2.0"`) reads the same scalar with
/// `!reference [.tpl, image]` in its script.
const F2A: &str = "variables:\n  TAG: \"1.0\"\n.tpl:\n  image: reg.example.com/app:$TAG\na:\n  extends: .tpl\n  script: [echo $TAG]\nb:\n  variables:\n    TAG: \"2.0\"\n  script:\n    - !reference [.tpl, image]\n";
/// F2 (b): as (a), job b reading it through `IMG: !reference [.tpl,
/// image]` pulled by its script.
const F2B: &str = "variables:\n  TAG: \"1.0\"\n.tpl:\n  image: reg.example.com/app:$TAG\na:\n  extends: .tpl\n  script: [echo $TAG]\nb:\n  variables:\n    TAG: \"2.0\"\n    IMG: !reference [.tpl, image]\n  script: [docker pull $IMG]\n";
/// F2 (c): `variables: !reference [.vars, variables]` reads the
/// definition `TAG` into job a, whose image and service share it (case
/// different-artifacts).
const F2C: &str = ".vars:\n  variables:\n    TAG: \"1.0\"\na:\n  variables: !reference [.vars, variables]\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\n";

/// The E1/E2 shapes of F2 with each mode's expectation.
fn f2_cells(mode: &str) -> Vec<(&'static str, &'static str, Expect)> {
    let (a10, a20, db10) = (img("app", "1.0"), img("app", "2.0"), img("db", "1.0"));
    let also = |line: usize| {
        format!(
            ".gitlab-ci.yml:4 image skipped (the reference is also read through !reference at .gitlab-ci.yml:{line})"
        )
    };
    let both = || vec![(CI, 4, vec![a10.clone(), a20.clone()])];
    let c_readers = vec![(CI, 6, vec![a10.clone()]), (CI, 7, vec![db10.clone()])];
    let c = match mode == "default" {
        true => Expect {
            rows: vec![
                ".gitlab-ci.yml:6 image pinned anyway different-artifacts".to_string(),
                ".gitlab-ci.yml:7 service pinned anyway different-artifacts".to_string(),
            ],
            edits: vec![
                edit(
                    CI,
                    "  image: reg.example.com/app:$TAG\n",
                    &format!(
                        "  image: reg.example.com/app:$TAG@{}  # 1.0\n",
                        dg("app", "1.0")
                    ),
                ),
                edit(
                    CI,
                    "  services: [reg.example.com/db:$TAG]\n",
                    &format!(
                        "  services: [reg.example.com/db:$TAG@{}]  # 1.0\n",
                        dg("db", "1.0")
                    ),
                ),
            ],
            readers: c_readers,
        },
        false => rows_only(
            &[".gitlab-ci.yml:3 image skipped (pinning off by --no-variables)"],
            c_readers,
        ),
    };
    vec![
        ("a", F2A, rows_only(&[&also(12)], both())),
        ("b", F2B, rows_only(&[&also(11)], both())),
        ("c", F2C, c),
    ]
}

/// T35, §G.2 F2 × E1 (site pin), both modes, every A–C key on. (a), (b):
/// PI `also_read` (D385) fails the `.tpl` use read through `!reference`,
/// so T8 forms no site: nothing written, the PI row in both modes. (c)
/// `variables: !reference [.vars, variables]` only supplies the
/// definition: the image and service of job a are pinned at their sites
/// (different-artifacts), the definition's bytes unchanged.
#[test]
fn fam_reference_e1_site_pin() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, want) in f2_cells(mode) {
            let r = run(&[(CI, text)], "", true, extra, &[]);
            fails.cell(&format!("F2 ({shape})"), &r, mode, &want);
        }
    }
    fails.done();
}

/// T35, §G.2 F2 × E2 (site comment): no comment on (a), (b); (c) one
/// `  # 1.0` per pinned line.
#[test]
fn fam_reference_e2_site_comment() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, want) in f2_cells(mode) {
            let r = run(&[(CI, text)], "", true, extra, &[]);
            let what = format!("F2 ({shape}) {mode}");
            let want_comments = match (shape, mode) {
                ("c", "default") => comment_map(&[(CI, &[(6, "  # 1.0"), (7, "  # 1.0")])]),
                _ => BTreeMap::new(),
            };
            fails.eq(&format!("{what} comments"), comments(&r), want_comments, &r);
            fails.ctl(&what, &r, mode);
            fails.eq(&format!("{what} rows"), r.rows(), want.rows, &r);
        }
    }
    fails.done();
}

/// F2 E3: (a) after a first run, `.tpl`'s image holding `app:1.0`'s
/// digest with `  # 1.0`, the top `TAG` `a` and job b's `b`.
fn f2a3(a: &str, b: &str) -> String {
    F2A.replace("\"1.0\"", &format!("\"{a}\""))
        .replace("\"2.0\"", &format!("\"{b}\""))
        .replace(
            "app:$TAG\n",
            &format!("app:$TAG@{}  # 1.0\n", dg("app", "1.0")),
        )
}

/// T35, §G.2 F2 × E3 (recorded-tag re-pin), both modes: whichever job
/// holds the bumped `TAG`, the `.tpl` use still fails by `also_read`, so
/// nothing is re-pinned (a re-pin for job a's tag would hand job b's
/// `!reference` reader the wrong digest).
#[test]
fn fam_reference_e3_recorded_repin() {
    let row = ".gitlab-ci.yml:4 image skipped (the reference is also read through !reference at .gitlab-ci.yml:12)";
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (a, b) in [("2.0", "1.0"), ("1.0", "2.0")] {
            let text = f2a3(a, b);
            let r = run(&[(CI, &text)], "", true, extra, &[]);
            let readers = vec![(CI, 4, vec![img("app", a), img("app", b)])];
            let want = rows_only(&[row], readers);
            fails.cell(&format!("F2 (a) {a}/{b}"), &r, mode, &want);
        }
    }
    fails.done();
}

// ------------------------------------------- F3 anchors on include entries

/// F3 (a), S-M1: the include's `ref: &r v1.0` read again as `REF: *r`.
const F3A: &str = "include:\n  - project: g/p\n    ref: &r v1.0\n    file: a.yml\nvariables:\n  REF: *r\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\n  script: [echo $REF]\n";
/// F3 (b), final-review-2b H1: `<<: *e` of an anchored `$` include entry
/// into a literal entry.
const F3B: &str = "variables:\n  REF: v1.0\n  TAG: \"1.0\"\ninclude:\n  - &e {project: g/p, ref: $REF, file: a.yml}\n  - <<: *e\n    ref: v1.0\n    file: b.yml\na:\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\n";
/// F3 (c), S-L1 (D424): a trigger include's `ref: !reference [include,
/// ref]`.
const F3C: &str = "include:\n  - project: g/p\n    ref: v1.0\n    file: /x.yml\nvariables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\nchild:\n  trigger:\n    include:\n      - project: g/q\n        ref: !reference [include, ref]\n        file: /child.yml\n";
/// F3 (d): `ref: $REF` with `REF: v1.0` also read by a script.
const F3D: &str = "include:\n  - project: g/p\n    ref: $REF\n    file: a.yml\nvariables:\n  REF: v1.0\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\n  script: [echo $REF]\n";

/// The commit id the GitLab fake serves for `<project>@<tag>`.
fn sha(project: &str, tag: &str) -> String {
    common::fake_hex(&format!("{}@{tag}", project.replace('/', "%2F")), 40)
}

/// F3 (e): a flow include holding `g/p@v1.0`'s commit with `  # v1.0`.
fn f3e() -> String {
    format!(
        "include: [{{project: g/p, ref: {}, file: a.yml}}]  # v1.0\nvariables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\n  services: [reg.example.com/db:$TAG]\n",
        sha("g/p", "v1.0")
    )
}

/// The rows of the image and service beside an include of `g/p@<at>`:
/// a project include is not followed in this version.
fn beside(image: usize, at: &str) -> [String; 2] {
    let why =
        format!("skipped (include g/p@{at} is not read (no local copy; api-includes = false))");
    [
        format!(".gitlab-ci.yml:{image} image {why}"),
        format!(".gitlab-ci.yml:{} service {why}", image + 1),
    ]
}

/// One F3 shape: `(shape, text, rows, edits, the image's line)`.
type F3Cell = (&'static str, String, Vec<String>, Vec<Edit>, usize);

/// The E1/E2 shapes of F3, the same in both modes: `(shape, text, rows,
/// edits, the image's line)` (the service on the next line).
fn f3_cells() -> Vec<F3Cell> {
    let dollar = "skipped ($REF in include: (CI-file variables do not apply here; GitLab reads it as empty))";
    let row = |first: String, image: usize, at: &str| {
        let [i, s] = beside(image, at);
        vec![first, i, s]
    };
    let c_pin = Edit {
        file: CI,
        from: "    ref: v1.0\n".to_string(),
        to: format!("    ref: {}  # v1.0\n", sha("g/p", "v1.0")),
        image: false,
    };
    let e_sha = sha("g/p", "v1.0");
    vec![
        (
            "a",
            F3A.to_string(),
            row(
                ".gitlab-ci.yml:3 include skipped (the reference is also read through an alias at .gitlab-ci.yml:6)".to_string(),
                9,
                "v1.0:a.yml",
            ),
            Vec::new(),
            9,
        ),
        (
            "b",
            F3B.to_string(),
            {
                // X1 (D497): the `<<: *e` alias has its own row.
                let mut rows = row(format!(".gitlab-ci.yml:5 include {dollar}"), 10, "$REF:a.yml");
                let alias = ".gitlab-ci.yml:6 include skipped (no editable position: the value comes from an anchor or !reference)";
                rows.insert(1, alias.to_string());
                rows
            },
            Vec::new(),
            10,
        ),
        (
            "c",
            F3C.to_string(),
            row(".gitlab-ci.yml:3 include pinned".to_string(), 8, "v1.0:/x.yml"),
            vec![c_pin],
            8,
        ),
        (
            "d",
            F3D.to_string(),
            row(format!(".gitlab-ci.yml:3 include {dollar}"), 9, "$REF:a.yml"),
            Vec::new(),
            9,
        ),
        (
            "e",
            f3e(),
            row(
                ".gitlab-ci.yml:1 include ok".to_string(),
                5,
                &format!("{e_sha}:a.yml"),
            ),
            Vec::new(),
            5,
        ),
    ]
}

/// Every F3 cell: the run with every A–C key on matches `want`, and its
/// rows and bytes (lane control aside) equal the keys-off run's.
fn f3_check(
    fails: &mut Fails,
    what: &str,
    files: &[(&str, &str)],
    mode: (&str, &[&str]),
    want: &Expect,
) {
    let (mode, extra) = mode;
    let on = run(files, "", true, extra, &[]);
    fails.cell(what, &on, mode, want);
    let off = run(files, "", false, extra, &[]);
    fails.eq(
        &format!("{what} {mode} rows = keys-off"),
        on.rows(),
        off.rows(),
        &on,
    );
    fails.eq(
        &format!("{what} {mode} bytes = keys-off"),
        own(&on),
        own(&off),
        &on,
    );
}

/// T36, §G.2 F3 × E1 (site pin), both modes, every A–C key on: include
/// rows and bytes equal the keys-off run's (a literal include `ref` is
/// pinned per file, a `$` one refused at parse, an alias read refused by
/// the PI); the image and service beside a project include are skipped
/// (not followed in this version), the lane control's anyway pin aside.
/// Every shape is a guard (T42): no include `ref` forms a definition group
/// that could dissolve — a literal has none, a `$REF` is refused at parse
/// (CI-file variables do not apply), an alias read is refused by the PI —
/// so `pin_tag` is never consulted for an include (planted `Some`: green).
#[test]
fn fam_include_anchor_e1_site_pin() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, rows, edits, image) in f3_cells() {
            let readers = vec![
                (CI, image, vec![img("app", "1.0")]),
                (CI, image + 1, vec![img("db", "1.0")]),
            ];
            let want = Expect {
                rows,
                edits,
                readers,
            };
            let what = format!("F3 ({shape})");
            f3_check(&mut fails, &what, &[(CI, &text)], (mode, extra), &want);
        }
    }
    fails.done();
}

/// T36, §G.2 F3 × E2 (site comment): no comment on an include line but
/// (c)'s per-file include pin (`  # v1.0`, as keys-off).
#[test]
fn fam_include_anchor_e2_site_comment() {
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, rows, _, _) in f3_cells() {
            let r = run(&[(CI, &text)], "", true, extra, &[]);
            let what = format!("F3 ({shape}) {mode}");
            let want_comments = match shape {
                "c" => comment_map(&[(CI, &[(3, "  # v1.0")])]),
                _ => BTreeMap::new(),
            };
            fails.eq(&format!("{what} comments"), comments(&r), want_comments, &r);
            fails.ctl(&what, &r, mode);
            fails.eq(&format!("{what} rows"), r.rows(), rows, &r);
        }
    }
    fails.done();
}

/// T36, §G.2 F3 × E3 (recorded-tag re-pin), both modes: (e) beside a
/// bumped anyway pin in `img.gitlab-ci.yml` (re-pinned to `1.1`); (e′)
/// the include's project is `$CI_PROJECT_NAMESPACE/p` (a pass use through
/// the variable path) holding `v0.9`'s commit with `  # v1.0`. An
/// include's line comment after the flow sequence is not its recorded tag
/// (S62, D420): both stay `ok`, the include bytes unchanged.
#[test]
fn fam_include_anchor_e3_recorded_repin() {
    const IMG: &str = "img.gitlab-ci.yml";
    let held = dg("app", "1.0");
    let bumped = format!(
        "variables:\n  TAG: \"1.1\"\nimg:\n  image: reg.example.com/app:$TAG@{held}  # 1.0\n"
    );
    let e_var = format!(
        "include: [{{project: $CI_PROJECT_NAMESPACE/p, ref: {}, file: a.yml}}]  # v1.0\n",
        sha("Group/p", "v0.9")
    );
    let repin = edit(
        IMG,
        &format!("app:$TAG@{held}  # 1.0\n"),
        &format!("app:$TAG@{}  # 1.1\n", dg("app", "1.1")),
    );
    let ok = ".gitlab-ci.yml:1 include ok".to_string();
    let img_row = format!("{IMG}:4 image pinned");
    let [i, s] = beside(5, &format!("{}:a.yml", sha("g/p", "v1.0")));
    let cells = [
        ("e", f3e(), vec![ok.clone(), i, s, img_row.clone()]),
        ("e′", e_var, vec![ok, img_row]),
    ];
    let mut fails = Fails::default();
    for (mode, extra) in MODES {
        for (shape, text, rows) in &cells {
            let want = Expect {
                rows: rows.clone(),
                edits: vec![edit(IMG, &repin.from, &repin.to)],
                readers: vec![(IMG, 4, vec![img("app", "1.1")])],
            };
            let files = [(CI, text.as_str()), (IMG, bumped.as_str())];
            f3_check(
                &mut fails,
                &format!("F3 ({shape})"),
                &files,
                (mode, extra),
                &want,
            );
        }
    }
    fails.done();
}

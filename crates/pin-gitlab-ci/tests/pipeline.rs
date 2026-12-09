//! Pipeline-unit cases of V1b (V §6.8, §G.2): inline `MemFiles`, rendered to
//! lines (D310, §F.10). Each use is `ok <text> @ <tail>` or `skip (<class>) <reason>`.

use std::collections::BTreeMap;

use pin_core::files::{MemFiles, ProjectFiles};
use pin_core::git::Remote;
use pin_core::origin::{Leaf, Part};
use pin_core::plugin::ImagePaths;
use pin_core::policy::{OwnPath, OwnPathInputs, derive_own_path};
use pin_core::registry_host::HostName;
use pin_gitlab_ci::discover::{PinTarget, discover, discover_with};
use pin_gitlab_ci::pipeline::{Evaluated, Inputs, NoMatch, evaluate};
use pin_gitlab_ci::predefined::{self, Facts};
use pin_gitlab_ci::vars::Computed;

/// One line per use, in project order (§F.10).
fn render(files: &MemFiles, e: &Evaluated) -> Vec<String> {
    e.project
        .uses
        .iter()
        .map(|u| {
            // §G.2 writes the kind in lower case (`job build image:`).
            let kind = u.kind.to_lowercase();
            let at = format!("{}:{}", files.rel(u.at.file).unwrap(), u.at.line + 1);
            match &u.value {
                Ok(c) => {
                    let tail = match c.tail() {
                        Some(Leaf::Literal { at, .. }) => {
                            format!("{}:{}", files.rel(at.file).unwrap(), at.line + 1)
                        }
                        Some(Leaf::Computed { name, .. }) => format!("computed {name}"),
                        None => "none".to_string(),
                    };
                    format!("{at} {} {kind}: ok {} @ {tail}", u.context, c.text())
                }
                Err(f) => format!(
                    "{at} {} {kind}: skip ({}) {}",
                    u.context,
                    f.reason.class.as_str(),
                    f.reason.text
                ),
            }
        })
        .collect()
}

fn eval(files: &MemFiles) -> Evaluated {
    evaluate(files, &Inputs::default())
}

/// One line per definition that is frozen (§F.10): `name rel:line (class) text`.
fn frozen(files: &MemFiles, e: &Evaluated) -> Vec<String> {
    e.project
        .defs
        .iter()
        .filter_map(|d| {
            d.frozen.as_ref().map(|f| {
                format!(
                    "{} {}:{} ({}) {}",
                    d.name,
                    files.rel(d.at.file).unwrap(),
                    d.at.line + 1,
                    f.class.as_str(),
                    f.text
                )
            })
        })
        .collect()
}

/// The roots in order, as `(rel, Kind)`.
fn roots(files: &MemFiles, e: &Evaluated) -> Vec<String> {
    e.roots
        .iter()
        .map(|r| format!("({}, {:?})", files.rel(r.file).unwrap(), r.kind))
        .collect()
}

/// `check` with the run-time values of `Computed` (row 40).
fn check_with(files: MemFiles, computed: Computed, expected: &[String]) {
    let e = evaluate(&files, &Inputs::new(computed));
    assert_eq!(render(&files, &e), expected);
}

/// Renders the uses of `files` and compares them with `expected`.
fn check(files: MemFiles, expected: &[String]) {
    assert_eq!(render(&files, &eval(&files)), expected);
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// The text of R15 (rows 7, 26): an undefined name in the CI files.
fn r15(name: &str) -> String {
    format!(
        "${name} is not defined in the CI files (a settings, group, instance or run-time variable)"
    )
}

/// A single-file pipeline `.gitlab-ci.yml`.
fn one(text: &str) -> MemFiles {
    MemFiles::new().run(".gitlab-ci.yml", text)
}

#[test]
fn row01_top_level_definition_job_use() {
    check(
        one("variables:\n  GO_IMAGE: golang:1.22\nbuild:\n  image: $GO_IMAGE\n"),
        &lines(&[".gitlab-ci.yml:4 job build image: ok golang:1.22 @ .gitlab-ci.yml:2"]),
    );
}

#[test]
fn row02_already_pinned_variable() {
    let digest = "a".repeat(64);
    let text = format!(
        "variables:\n  E2E_IMAGE: \"reg.example.com/e2e:1.0@sha256:{digest}\"\ne2e:\n  image: ${{E2E_IMAGE}}\n"
    );
    check(
        one(&text),
        &lines(&[&format!(
            ".gitlab-ci.yml:4 job e2e image: ok reg.example.com/e2e:1.0@sha256:{digest} @ .gitlab-ci.yml:2"
        )]),
    );
}

#[test]
fn row03_job_shadows_top_level() {
    check(
        one(
            "variables:\n  TAG: \"1\"\na:\n  image: app:$TAG\nb:\n  variables:\n    TAG: \"2\"\n  image: app:$TAG\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:4 job a image: ok app:1 @ .gitlab-ci.yml:2",
            ".gitlab-ci.yml:8 job b image: ok app:2 @ .gitlab-ci.yml:7",
        ]),
    );
}

#[test]
fn row04_definition_in_local_include() {
    let a = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include: .gitlab/ci/vars.yml\nbuild:\n  image: $IMG\n",
        )
        .run(".gitlab/ci/vars.yml", "variables:\n  IMG: alpine:3.20\n");
    check(
        a,
        &lines(&[".gitlab-ci.yml:3 job build image: ok alpine:3.20 @ .gitlab/ci/vars.yml:2"]),
    );
    let b = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include:\n  - local: /.gitlab/ci/jobs.yml\nvariables:\n  IMG: alpine:3.20\n",
        )
        .run(".gitlab/ci/jobs.yml", "build:\n  image: $IMG\n");
    check(
        b,
        &lines(&[".gitlab/ci/jobs.yml:2 job build image: ok alpine:3.20 @ .gitlab-ci.yml:4"]),
    );
}

#[test]
fn row05_later_include_and_root_win() {
    let files = || {
        MemFiles::new()
            .repo("a.yml", "variables:\n  X: a:1\n")
            .repo("b.yml", "variables:\n  X: b:1\n")
    };
    check(
        files().run(
            ".gitlab-ci.yml",
            "include: [a.yml, b.yml]\nj:\n  image: $X\n",
        ),
        &lines(&[".gitlab-ci.yml:3 job j image: ok b:1 @ b.yml:2"]),
    );
    check(
        files().run(
            ".gitlab-ci.yml",
            "include: [a.yml, b.yml]\nj:\n  image: $X\nvariables:\n  X: root:1\n",
        ),
        &lines(&[".gitlab-ci.yml:3 job j image: ok root:1 @ .gitlab-ci.yml:5"]),
    );
}

#[test]
fn row06_extends_chain() {
    check(
        one(".base:\n  variables:\n    IMG: alpine:3\nbuild:\n  extends: .base\n  image: $IMG\n"),
        &lines(&[".gitlab-ci.yml:6 job build image: ok alpine:3 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn row07_variables_null_drops_base() {
    let job = ".base:\n  variables:\n    IMG: base:1\nbuild:\n  extends: .base\n  variables: null\n  image: $IMG\n";
    check(
        one(&format!("variables:\n  IMG: global:1\n{job}")),
        &lines(&[".gitlab-ci.yml:9 job build image: ok global:1 @ .gitlab-ci.yml:2"]),
    );
    check(
        one(job),
        &[format!(
            ".gitlab-ci.yml:7 job build image: skip (unknown-value) {}",
            r15("IMG")
        )],
    );
}

#[test]
fn row08_reference_variable() {
    check(
        one(
            ".vars:\n  variables:\n    IMG: alpine:3\nbuild:\n  variables:\n    IMG: !reference [.vars, variables, IMG]\n  image: $IMG\n",
        ),
        &lines(&[".gitlab-ci.yml:7 job build image: ok alpine:3 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn row08_reference_after_extends() {
    // The target `.b.variables` exists only after `extends`: GitLab resolves
    // `!reference` after `extends` (D305), so the reference finds `.a`'s value.
    check(
        one(
            ".a:\n  variables:\n    IMG: a:1\n.b:\n  extends: .a\nbuild:\n  variables:\n    IMG: !reference [.b, variables, IMG]\n  image: $IMG\n",
        ),
        &lines(&[".gitlab-ci.yml:9 job build image: ok a:1 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn row09_anchor_merge_key() {
    check(
        one(".defaults: &d\n  variables:\n    IMG: alpine:3\nbuild:\n  <<: *d\n  image: $IMG\n"),
        &lines(&[".gitlab-ci.yml:6 job build image: ok alpine:3 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn row10_default_image() {
    check(
        one(
            "default:\n  image: $IMG\nvariables:\n  IMG: base:1\na:\n  script: [x]\nb:\n  variables:\n    IMG: other:2\n  script: [x]\nc:\n  image: own:1\n  script: [x]\nd:\n  inherit:\n    default: false\n  script: [x]\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:2 job a image: ok base:1 @ .gitlab-ci.yml:4",
            ".gitlab-ci.yml:2 job b image: ok other:2 @ .gitlab-ci.yml:9",
        ]),
    );
}

#[test]
fn row11_chain_tail() {
    check(
        one(
            "variables:\n  REG: reg.example.com\n  TAG: \"1.2\"\n  IMG: \"$REG/app:$TAG\"\nbuild:\n  image: $IMG\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:6 job build image: ok reg.example.com/app:1.2 @ .gitlab-ci.yml:3",
        ]),
    );
}

#[test]
fn row12_use_site_literal() {
    check(
        one("variables:\n  REG: reg.example.com\nbuild:\n  image: $REG/app:1.2\n"),
        &lines(&[
            ".gitlab-ci.yml:4 job build image: ok reg.example.com/app:1.2 @ .gitlab-ci.yml:4",
        ]),
    );
}

#[test]
fn row20_cycle() {
    check(
        one("variables:\n  A: $B\n  B: $A\nbuild:\n  image: $A\n"),
        &lines(&[".gitlab-ci.yml:5 job build image: skip (policy) variable cycle: $A -> $B -> $A"]),
    );
}

#[test]
fn row26_inherit_variables() {
    check(
        one(
            "variables:\n  IMG: g:1\na:\n  inherit:\n    variables: false\n  image: $IMG\nb:\n  inherit:\n    variables: [TAG]\n  image: $IMG\nc:\n  inherit:\n    variables: [IMG]\n  image: $IMG\n",
        ),
        &[
            format!(
                ".gitlab-ci.yml:6 job a image: skip (unknown-value) {}",
                r15("IMG")
            ),
            format!(
                ".gitlab-ci.yml:10 job b image: skip (unknown-value) {}",
                r15("IMG")
            ),
            ".gitlab-ci.yml:14 job c image: ok g:1 @ .gitlab-ci.yml:2".to_string(),
        ],
    );
}

#[test]
fn row27_empty_job_variables() {
    check(
        one("variables:\n  IMG: g:1\nbuild:\n  variables: {}\n  image: $IMG\n"),
        &lines(&[
            ".gitlab-ci.yml:5 job build image: skip (unknown-value) job build has variables: {} (GitLab's docs and source disagree)",
        ]),
    );
}

#[test]
fn row28_extends_errors() {
    // (a) an unknown base
    check(
        one("variables:\n  X: x:1\nj1:\n  extends: .nope\n  image: $X\n"),
        &lines(&[".gitlab-ci.yml:5 job j1 image: skip (policy) extends: .nope is not defined"]),
    );
    // (b) a circular chain, found in the job's own bases
    check(
        one(
            "variables:\n  X: x:1\n.a:\n  extends: .b\n.b:\n  extends: .a\nj2:\n  extends: .a\n  image: $X\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:9 job j2 image: skip (policy) extends: circular dependency (.a -> .b -> .a)",
        ]),
    );
    // (c) a base that is not a mapping
    check(
        one("variables:\n  X: x:1\n.s: plain\nj3:\n  extends: .s\n  image: $X\n"),
        &lines(&[".gitlab-ci.yml:6 job j3 image: skip (policy) extends: .s is not a mapping"]),
    );
    // (e) the whole pipeline: an error in an unused hidden template (D315)
    check(
        one("variables:\n  X: x:1\n.bad:\n  extends: .none\nbuild:\n  image: $X\n"),
        &lines(&[".gitlab-ci.yml:6 job build image: skip (policy) extends: .none is not defined"]),
    );
}

/// (d) M2, bases first: `.l1` extends `.l2` … up to `.l{n}`, which defines
/// the variable; `j` extends `.l1`. Eleven hops are fine, twelve are too deep.
#[test]
fn row28_nesting_eleven_ok_twelve_too_deep() {
    let chain = |n: usize| {
        let mut text = String::from("variables:\n  X: x:1\n");
        for k in 1..=n {
            if k == n {
                text.push_str(&format!(".l{k}:\n  variables:\n    Y: y:1\n"));
            } else {
                text.push_str(&format!(".l{k}:\n  extends: .l{}\n", k + 1));
            }
        }
        text.push_str("j:\n  extends: .l1\n  image: $X\n");
        one(&text)
    };
    let ok = render(&chain(11), &eval(&chain(11)));
    assert_eq!(ok.len(), 1);
    assert!(
        ok[0].ends_with(" job j image: ok x:1 @ .gitlab-ci.yml:2"),
        "{ok:?}"
    );
    let deep = render(&chain(12), &eval(&chain(12)));
    assert_eq!(deep.len(), 1);
    assert!(
        deep[0].ends_with(
            " job j image: skip (policy) extends: nesting too deep (more than 11 levels)"
        ),
        "{deep:?}"
    );
}

#[test]
fn row29_unknown_reference() {
    check(
        one(
            "variables:\n  X: x:1\nbuild:\n  variables:\n    IMG: !reference [.nope, variables, IMG]\n  image: $IMG\nother:\n  image: $X\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:6 job build image: skip (policy) !reference: [.nope, variables, IMG] not found",
            ".gitlab-ci.yml:8 job other image: skip (policy) !reference: [.nope, variables, IMG] not found",
        ]),
    );
}

/// M3: the first `!reference` failure is found before `default:` is copied
/// into jobs. `job1` gets the broken default image; GitLab reports `.nope`.
#[test]
fn default_failure_does_not_precede_job_failure() {
    check(
        one(
            "variables:\n  X: x:1\njob1:\n  script: [x]\njob2:\n  image: !reference [.nope]\n  script: [x]\njob3:\n  image: $X\n  script: [x]\ndefault:\n  image: !reference [.missing]\n",
        ),
        &lines(&[".gitlab-ci.yml:9 job job3 image: skip (policy) !reference: [.nope] not found"]),
    );
}

#[test]
fn row40_include_path_variable() {
    let files = || {
        MemFiles::new()
            .run(
                ".gitlab-ci.yml",
                "include:\n  - local: $CI_PROJECT_NAME.yml\nbuild:\n  image: $X\n",
            )
            .repo("proj.yml", "variables:\n  X: x:1\n")
    };
    check_with(
        files(),
        Computed::new().with("CI_PROJECT_NAME", Ok("proj".into())),
        &lines(&[".gitlab-ci.yml:4 job build image: ok x:1 @ proj.yml:2"]),
    );
    check_with(
        files(),
        Computed::new(),
        &lines(&[
            ".gitlab-ci.yml:4 job build image: skip (follow) include $CI_PROJECT_NAME.yml cannot be followed ($CI_PROJECT_NAME in include: (a settings or trigger variable))",
        ]),
    );
    check(
        MemFiles::new()
            .repo("proj.yml", "variables:\n  X: x:1\n")
            .run(".gitlab-ci.yml", "include:\n  - local: $CI_PROJECT_NAME.yml\nbuild:\n  image: $X\nvariables:\n  CI_PROJECT_NAME: proj\n"),
        &lines(&[".gitlab-ci.yml:4 job build image: skip (follow) include $CI_PROJECT_NAME.yml cannot be followed ($CI_PROJECT_NAME in include: (CI-file variables do not apply here; GitLab reads it as empty))"]),
    );
}

#[test]
fn row41_unfollowable_include() {
    let skip = |why: &str| {
        lines(&[&format!(
            ".gitlab-ci.yml:5 job build image: skip (follow) {why}"
        )])
    };
    check(
        one("include: missing.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n"),
        &skip("include missing.yml cannot be followed (not found)"),
    );
    check(
        one("include: ../x.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n"),
        &skip("include ../x.yml cannot be followed (outside the repository)"),
    );
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include: bad.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n",
        )
        .repo("bad.yml", "a: [\n");
    let got = render(&files, &eval(&files));
    assert_eq!(got.len(), 1);
    assert!(
        got[0].starts_with(
            ".gitlab-ci.yml:5 job build image: skip (follow) include bad.yml cannot be followed ("
        ),
        "{got:?}"
    );
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include: a.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n",
        )
        .repo("a.yml", "include: .gitlab-ci.yml\n");
    check(
        files,
        &skip("include .gitlab-ci.yml cannot be followed (include cycle)"),
    );
}

#[test]
fn row42_conditional_include_frozen() {
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include:\n  - local: c.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH == \"main\"\nbuild:\n  image: $X\n",
        )
        .repo("c.yml", "variables:\n  X: a:1\n");
    let e = eval(&files);
    assert_eq!(
        render(&files, &e),
        lines(&[".gitlab-ci.yml:6 job build image: ok a:1 @ c.yml:2"])
    );
    assert_eq!(
        frozen(&files, &e),
        lines(&["X c.yml:2 (frozen) $X is defined in a conditionally included file (c.yml)"])
    );
    // nested: the conditional entry reaches d.yml through c.yml (D302)
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include:\n  - local: c.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH == \"main\"\nbuild:\n  image: $X\n",
        )
        .repo("c.yml", "include: d.yml\n")
        .repo("d.yml", "variables:\n  X: a:1\n");
    let e = eval(&files);
    assert_eq!(
        frozen(&files, &e),
        lines(&["X d.yml:2 (frozen) $X is defined in a conditionally included file (d.yml)"])
    );
}

#[test]
fn row46_orphan_defined() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "build:\n  script: [x]\n")
        .run(
            "templates/t.yml",
            "variables:\n  IMG: alpine:3\nlint:\n  image: $IMG\n",
        );
    let e = eval(&files);
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(templates/t.yml, Orphan)"])
    );
    assert_eq!(
        render(&files, &e),
        lines(&["templates/t.yml:4 job lint image: ok alpine:3 @ templates/t.yml:2"])
    );
}

#[test]
fn row47_orphan_undefined() {
    let files = MemFiles::new().run("templates/u.yml", "lint:\n  image: $NOPE\n");
    assert_eq!(
        render(&files, &eval(&files)),
        lines(&[
            "templates/u.yml:2 job lint image: skip (unknown-value) $NOPE is not defined in templates/u.yml or its includes (no file in this repository includes templates/u.yml)"
        ])
    );
}

#[test]
fn external_include_not_followed() {
    check(
        one(
            "include:\n  - template: Auto-DevOps.gitlab-ci.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:6 job build image: skip (follow) include template:Auto-DevOps.gitlab-ci.yml is not followed in this version",
        ]),
    );
    check(
        one(
            "include:\n  - component: gitlab.com/g/p/c@1.0\nvariables:\n  X: a:1\nbuild:\n  image: $X\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:6 job build image: skip (follow) include gitlab.com/g/p/c@1.0 is not read (no local copy; api-includes = false)",
        ]),
    );
}

#[test]
fn child_pipeline_is_root() {
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "variables:\n  OTHER: x:1\ntrigger-child:\n  trigger:\n    include: child.yml\n",
        )
        .run(
            "child.yml",
            "variables:\n  IMG: child:1\nbuild:\n  image: $IMG\n",
        );
    let e = eval(&files);
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(child.yml, Child)"])
    );
    assert_eq!(
        render(&files, &e),
        lines(&["child.yml:4 job build image: ok child:1 @ child.yml:2"])
    );
}

#[test]
fn roots_order_and_kinds() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "build:\n  script: [x]\n")
        .run("b.yml", "b:\n  script: [x]\n")
        .run("a.yml", "a:\n  script: [x]\n")
        .run("c.yml", "include: d.yml\n")
        .run("d.yml", "include: c.yml\n");
    assert_eq!(
        roots(&files, &eval(&files)),
        lines(&[
            "(.gitlab-ci.yml, Main)",
            "(a.yml, Orphan)",
            "(b.yml, Orphan)",
            "(c.yml, Cycle)",
        ])
    );
}

#[test]
fn child_of_orphan_is_child() {
    // L9: `a-child.yml` sorts before the Orphan `z-parent.yml` that triggers it.
    let files = MemFiles::new()
        .run(
            "z-parent.yml",
            "build:\n  trigger:\n    include: a-child.yml\n",
        )
        .run("a-child.yml", "job:\n  script: [x]\n");
    assert_eq!(
        roots(&files, &eval(&files)),
        lines(&["(z-parent.yml, Orphan)", "(a-child.yml, Child)"])
    );
}

#[test]
fn trigger_cycle_still_evaluated() {
    // L1 (final review): roots whose only triggers come from each other (or
    // from themselves) are still evaluated, as Children (D303), after the rest.
    let own = MemFiles::new().run(
        "a.yml",
        "variables:\n  X: a:1\nt:\n  trigger:\n    include: a.yml\nbuild:\n  image: $X\n",
    );
    let e = eval(&own);
    assert_eq!(roots(&own, &e), lines(&["(a.yml, Child)"]));
    // D365: `a.yml` forwards its top-level `X` to itself, so its own `X` is
    // forwarded from the parent pipeline.
    assert_eq!(
        render(&own, &e),
        lines(&[&format!(
            "a.yml:7 job build image: skip (policy) {}",
            forwarded_text("X")
        )])
    );
    let mutual = MemFiles::new()
        .run(".gitlab-ci.yml", "main:\n  script: [x]\n")
        .run(
            "a.yml",
            "t:\n  trigger:\n    include: b.yml\nvariables:\n  X: a:1\nbuild:\n  image: $X\n",
        )
        .run(
            "b.yml",
            "t:\n  trigger:\n    include: a.yml\nlint:\n  image: $Y\n",
        );
    let e = eval(&mutual);
    assert_eq!(
        roots(&mutual, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(a.yml, Child)", "(b.yml, Child)"])
    );
    assert_eq!(
        render(&mutual, &e),
        lines(&[
            "a.yml:7 job build image: ok a:1 @ a.yml:5",
            &format!("b.yml:5 job lint image: skip (unknown-value) {}", r15("Y")),
        ])
    );
}

#[test]
fn vd3_main_not_run() {
    // §8 (VD3, D367): a `.gitlab-ci.yml` that is not a run file is still a root
    // and its variables reach the run file it includes; it gives no use itself.
    let files = MemFiles::new()
        .repo(
            ".gitlab-ci.yml",
            "variables:\n  X: a:1\ninclude: ci/build.yml\n",
        )
        .run("ci/build.yml", "build:\n  image: $X\n");
    check(
        files,
        &lines(&["ci/build.yml:2 job build image: ok a:1 @ .gitlab-ci.yml:2"]),
    );
}

#[test]
fn no_run_file_pipeline_has_no_uses() {
    // D367: the `.gitlab-ci.yml` pipeline has no run file, so it gives no use;
    // the other pipeline is unaffected. Both are still roots.
    let files = MemFiles::new()
        .repo(".gitlab-ci.yml", "build:\n  image: $X\n")
        .run("a.yml", "variables:\n  Y: b:2\nbuild:\n  image: $Y\n");
    let e = eval(&files);
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(a.yml, Orphan)"])
    );
    assert_eq!(
        render(&files, &e),
        lines(&["a.yml:4 job build image: ok b:2 @ a.yml:2"])
    );
}

#[test]
fn run_file_in_include_counts() {
    // guard (D367): the unit is the pipeline: a root that is not a run file but
    // includes one keeps its uses, those in its own file too.
    let files = MemFiles::new()
        .repo(
            ".gitlab-ci.yml",
            "variables:\n  X: a:1\ninclude: b.yml\nroot:\n  image: $X\n",
        )
        .run("b.yml", "build:\n  image: $X\n");
    check(
        files,
        &lines(&[
            "b.yml:2 job build image: ok a:1 @ .gitlab-ci.yml:2",
            ".gitlab-ci.yml:5 job root image: ok a:1 @ .gitlab-ci.yml:2",
        ]),
    );
}

#[test]
fn hidden_template_own_scope() {
    check(
        one(
            "variables:\n  IMG: g:1\n.tpl:\n  image: $IMG\n.own:\n  variables:\n    IMG: own:1\n  image: $IMG\n",
        ),
        &lines(&[
            ".gitlab-ci.yml:4 hidden job .tpl image: ok g:1 @ .gitlab-ci.yml:2",
            ".gitlab-ci.yml:8 hidden job .own image: ok own:1 @ .gitlab-ci.yml:7",
        ]),
    );
}

#[test]
fn shadowed_include_site_own_scope() {
    // `build` is overridden by the root: the include's `$IMG` is not the job's
    // use, and reads its own top-level key's scope (VD12).
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include: a.yml\nvariables:\n  IMG: g:1\nbuild:\n  image: other:1\n",
        )
        .run("a.yml", "build:\n  image: $IMG\n");
    check(
        files,
        &lines(&["a.yml:2 job build image: ok g:1 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn other_document_not_read() {
    check(
        one("build:\n  script: [x]\n---\nother:\n  image: $IMG\n"),
        &lines(&[
            ".gitlab-ci.yml:5 document 2 image: skip (policy) document 2 of .gitlab-ci.yml is not read by GitLab",
        ]),
    );
}

/// The text of a file of `files`.
fn text_of(files: &MemFiles, rel: &str) -> String {
    files.get(rel).unwrap().text.clone().unwrap().to_string()
}

/// P-claim (V §5.4): every fixture, walked as its own file, gives each
/// `$`-bearing image or services target of `discover` a use at the same site.
/// The inline input adds what the fixtures lack: hidden (dot) keys.
#[test]
fn claim_covers_every_dollar_target() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut checked = 0;
    let mut inputs = vec![(
        "inline-hidden.yml".to_string(),
        "variables:\n  IMG: a:1\n.tpl:\n  image: $IMG\n  services:\n    - name: $IMG\njob:\n  script: [x]\n".to_string(),
    )];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.file_name().unwrap().to_str().unwrap().to_string();
        inputs.push((rel, std::fs::read_to_string(&path).unwrap()));
    }
    for (rel, text) in inputs {
        let Ok(targets) = discover(&text) else {
            continue;
        };
        let files = MemFiles::new().run(&rel, &text);
        let e = eval(&files);
        for t in targets {
            let PinTarget::Image {
                line, start, value, ..
            } = t
            else {
                continue;
            };
            if !value.contains('$') {
                continue;
            }
            checked += 1;
            let covered = e.project.uses.iter().any(|u| {
                files.rel(u.at.file) == Some(rel.as_str())
                    && u.at.line == line
                    && u.at.span.start == start
            });
            assert!(covered, "{rel}:{} ({value}) has no use", line + 1);
        }
    }
    assert!(checked > 0, "the fixtures have $ targets");
}

/// P-site (V §5.2): every verbatim literal leaf of every use is its own bytes.
#[test]
fn literal_leaves_are_verbatim() {
    fn check_parts(files: &MemFiles, parts: &[Part], n: &mut usize) {
        for p in parts {
            match p {
                Part::Literal { at, range, text } => {
                    if let Some(v) = &at.verbatim {
                        let src = text_of(files, files.rel(at.file).unwrap());
                        assert_eq!(&src[v.clone()][range.clone()], text.as_str());
                        *n += 1;
                    }
                }
                Part::Var { parts, .. } => check_parts(files, parts, n),
                Part::Computed { .. } => {}
            }
        }
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut n = 0;
    let mut inputs = vec![(
        "inline.yml".to_string(),
        "variables:\n  IMG: alpine:3\nbuild:\n  image: \"reg/$IMG\"\n".to_string(),
    )];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.file_name().unwrap().to_str().unwrap().to_string();
        inputs.push((rel, std::fs::read_to_string(&path).unwrap()));
    }
    for (rel, text) in inputs {
        let files = MemFiles::new().run(&rel, &text);
        for u in eval(&files).project.uses {
            if let Ok(c) = &u.value {
                check_parts(&files, &c.parts, &mut n);
            }
        }
    }
    assert!(n > 0);
}

/// A YAML alias DAG of `depth` levels: `.l0` holds the `leaf` line and `.l<k>`
/// is `{a: *l<k-1>, b: *l<k-1>}`, so `.l<depth>` has 2^depth paths.
fn alias_dag(depth: usize, leaf: &str) -> String {
    let mut s = format!(".l0: &l0\n  {leaf}\n");
    for k in 1..=depth {
        s += &format!(".l{k}: &l{k}\n  a: *l{}\n  b: *l{}\n", k - 1, k - 1);
    }
    s
}

/// §K R4 (H1): a 40-level alias DAG (2^40 paths) is evaluated in linear time,
/// unused, merged by `extends`, merged across two includes, and with a failing
/// `!reference` under every path. Without the memos this test does not finish.
#[test]
fn hostile_alias_dag_is_linear() {
    let dag = alias_dag(40, "x: y");
    let job = "variables:\n  X: a:1\nbuild:\n  image: $X\n";
    let unused = one(&format!("{dag}{job}"));
    let extends = one(&format!(
        "{dag}.base:\n  v: *l40\n{job}  extends: .base\n  v: *l40\n"
    ));
    let includes = MemFiles::new()
        .run(".gitlab-ci.yml", &format!("include: [a.yml, b.yml]\n{job}"))
        .repo("a.yml", &dag)
        .repo("b.yml", &dag);
    for (case, files) in [
        ("unused", unused),
        ("extends", extends),
        ("includes", includes),
    ] {
        let text = text_of(&files, ".gitlab-ci.yml");
        let line = |s: &str| text.lines().position(|l| l.ends_with(s)).unwrap() + 1;
        assert_eq!(
            render(&files, &eval(&files)),
            lines(&[&format!(
                ".gitlab-ci.yml:{} job build image: ok a:1 @ .gitlab-ci.yml:{}",
                line("image: $X"),
                line("X: a:1")
            )]),
            "{case}"
        );
    }
    let failing = one(&format!("{}{job}", alias_dag(40, "x: !reference [.nope]")));
    assert_eq!(
        render(&failing, &eval(&failing)),
        lines(&[".gitlab-ci.yml:126 job build image: skip (policy) !reference: [.nope] not found"])
    );
}

/// D318: `b` hidden keys on each of 10 levels, each referencing all `b` keys
/// of the next level, which does not exist on level 10: b^10 failing chains.
fn reference_fan_out(b: usize) -> String {
    let mut t = String::new();
    for i in 0..10 {
        for j in 0..b {
            t += &format!(".n{i}x{j}:\n");
            for k in 0..b {
                t += &format!("  r{k}: !reference [.n{}x{k}]\n", i + 1);
            }
        }
    }
    t
}

/// D318: 6^10 failing `!reference` chains in 420 lines stop at the step cap;
/// the pipeline is skipped with its first failure in GitLab's order (D315).
/// Without the cap this test does not finish.
#[test]
fn hostile_reference_fan_out_is_bounded() {
    let files = one(&format!(
        "{}variables:\n  X: a:1\nbuild:\n  image: $X\n",
        reference_fan_out(6)
    ));
    assert_eq!(
        render(&files, &eval(&files)),
        lines(&[
            ".gitlab-ci.yml:424 job build image: skip (policy) !reference: [.n10x0] not found"
        ])
    );
}

// ---- V1c (§G.2): predefined values, definition forms, precedence, include entries ----

/// §G.1's `facts()`: origin `gitlab.example.com/Group/Proj`, explicit primary.
fn facts() -> Facts {
    Facts {
        origin: Some(Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "Group/Proj".into(),
        }),
        gitlab_primary: "gitlab.example.com".into(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".into()],
        registry_image: Some(Ok("registry.example.com/group/proj".into())),
    }
}

/// `F` of §G.2: the computed values of `f` (`predefined::computed`).
fn with_facts(f: &Facts) -> Computed {
    predefined::computed(f)
}

/// `facts()` with another `registry_image`.
fn facts_with_image(image: Result<&str, &str>) -> Facts {
    Facts {
        registry_image: Some(image.map(str::to_owned).map_err(str::to_owned)),
        ..facts()
    }
}

/// `registry_image` as M-C derives it (`run.rs` `own_registry_path`, M4): the
/// origin of `facts()`, a global `[hosts]` entry for `gitlab.example.com` with
/// `registry` (or none), `own-path-api = false`.
fn derived_image(registry: Option<&str>) -> Result<String, String> {
    let mut registry_of = BTreeMap::new();
    if let Some(r) = registry {
        registry_of.insert(
            "gitlab.example.com".to_string(),
            HostName::parse(r).unwrap(),
        );
    }
    let inputs = OwnPathInputs {
        origin: facts().origin,
        primary: "gitlab.example.com".into(),
        registry_of,
        own_path_api: false,
        ..OwnPathInputs::default()
    };
    match derive_own_path(&inputs) {
        OwnPath::Known { prefix, .. } => Ok(prefix.to_string()),
        OwnPath::Unknown { reason, .. } => Err(reason),
        OwnPath::Ask { .. } => Err("own registry path needs the API".to_string()),
    }
}

/// `$CI_REGISTRY_IMAGE`'s skip text for an unknown own registry path.
fn image_unknown(reason: &str) -> String {
    format!(
        ".gitlab-ci.yml:2 job build image: skip (unknown-value) $CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown ({reason}))"
    )
}

#[test]
fn row13_computed_tail() {
    check_with(
        one("build:\n  image: $CI_REGISTRY_IMAGE\n"),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: skip (policy) the reference ends in $CI_REGISTRY_IMAGE (computed; nothing to edit)",
        ]),
    );
}

#[test]
fn row14_run_time() {
    check_with(
        one(
            "variables:\n  APP_VERSION: \"1.0\"\nbuild:\n  image: r.example.com/app:$APP_VERSION-$CI_COMMIT_TAG\n",
        ),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:4 job build image: skip (unknown-value) $CI_COMMIT_TAG is set at run time",
        ]),
    );
}

#[test]
fn row15_undefined() {
    check_with(
        one("build:\n  image: r.example.com/app:$NOPE\n"),
        with_facts(&facts()),
        &[format!(
            ".gitlab-ci.yml:2 job build image: skip (unknown-value) {}",
            r15("NOPE")
        )],
    );
}

#[test]
fn row67_registry_image_known() {
    check_with(
        one("build:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n"),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: ok registry.example.com/group/proj/app:1.2 @ .gitlab-ci.yml:2",
        ]),
    );
}

#[test]
fn row67_registry_image_unknown() {
    let reason = "gitlab.example.com is not the primary GitLab host or bound in the global [hosts]";
    check_with(
        one("build:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n"),
        with_facts(&facts_with_image(Err(reason))),
        &[image_unknown(reason)],
    );
}

#[test]
fn row85_own_path_api_off() {
    let image = derived_image(None);
    assert_eq!(image, Err("own-path-api = false".to_string()));
    let f = Facts {
        registry_image: Some(image),
        ..facts()
    };
    check_with(
        one("build:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n"),
        with_facts(&f),
        &[image_unknown("own-path-api = false")],
    );
}

#[test]
fn row89_hosts_registry() {
    let image = derived_image(Some("registry.example.com"));
    assert_eq!(image, Ok("registry.example.com/group/proj".to_string()));
    let f = Facts {
        registry_image: Some(image),
        ..facts()
    };
    check_with(
        one("build:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n"),
        with_facts(&f),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: ok registry.example.com/group/proj/app:1.2 @ .gitlab-ci.yml:2",
        ]),
    );
}

#[test]
fn row90_ci_registry() {
    check_with(
        one("build:\n  image: $CI_REGISTRY/group/proj/app:1.2\n"),
        with_facts(&facts_with_image(Ok(
            "registry.example.com:5050/group/proj",
        ))),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: ok registry.example.com:5050/group/proj/app:1.2 @ .gitlab-ci.yml:2",
        ]),
    );
}

#[test]
fn row90_ci_registry_unknown() {
    check_with(
        one("build:\n  image: $CI_REGISTRY/group/proj/app:1.2\n"),
        with_facts(&facts_with_image(Err("own-path-api = false"))),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: skip (unknown-value) $CI_REGISTRY cannot be computed here (self-managed registry host)",
        ]),
    );
}

/// `check` and `frozen` with `Computed::new()` (§G.2 group B).
fn check_frozen(files: MemFiles, expected: &[&str], frozen_lines: &[&str]) {
    let e = eval(&files);
    assert_eq!(render(&files, &e), lines(expected));
    assert_eq!(frozen(&files, &e), lines(frozen_lines));
}

#[test]
fn row21_expand_false_dollar() {
    check(
        one("variables:\n  X:\n    value: \"r/a$Y\"\n    expand: false\nbuild:\n  image: $X:1\n"),
        &lines(&[
            ".gitlab-ci.yml:6 job build image: skip (policy) $X has expand: false and contains $",
        ]),
    );
}

#[test]
fn row22_expand_false_literal() {
    // The `value:` scalar (line 3) is the tail site.
    check(
        one(
            "variables:\n  X:\n    value: \"r.example.com/app:1.2\"\n    expand: false\nbuild:\n  image: $X\n",
        ),
        &lines(&[".gitlab-ci.yml:6 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:3"]),
    );
}

#[test]
fn row23_options_frozen() {
    check_frozen(
        one(
            "variables:\n  X:\n    value: \"r.example.com/app:1.2\"\n    options: [\"r.example.com/app:1.2\", \"r.example.com/app:1.3\"]\nbuild:\n  image: $X\n",
        ),
        &[".gitlab-ci.yml:6 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:3"],
        &["X .gitlab-ci.yml:3 (frozen) $X has options: (the value must stay one of them)"],
    );
}

#[test]
fn row33_typed_scalar() {
    let file = |v: &str| {
        one(&format!(
            "variables:\n  GO_VERSION: {v}\nbuild:\n  image: golang:$GO_VERSION\n"
        ))
    };
    check(
        file("1.20"),
        &lines(&[
            ".gitlab-ci.yml:4 job build image: skip (policy) unquoted 1.20 is read by GitLab as 1.2 (quote it)",
        ]),
    );
    check(
        file("\"1.20\""),
        &lines(&[".gitlab-ci.yml:4 job build image: ok golang:1.20 @ .gitlab-ci.yml:2"]),
    );
    check(
        file("1.26"),
        &lines(&[".gitlab-ci.yml:4 job build image: ok golang:1.26 @ .gitlab-ci.yml:2"]),
    );
}

#[test]
fn row34_block_frozen() {
    let frozen_text = "(frozen) $IMG is defined by a block or multi-line scalar";
    // A `>-` block (site: its content line): ok and frozen; its one-line
    // content is verbatim (W dev2).
    check_frozen(
        one("variables:\n  IMG: >-\n    r.example.com/app:1.2\nbuild:\n  image: $IMG\n"),
        &[".gitlab-ci.yml:5 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:3"],
        &[&format!("IMG .gitlab-ci.yml:3 {frozen_text}")],
    );
    // T28 L2: a multi-line double-quoted value with an escaped line break is
    // frozen and not verbatim, so only the frozen exemption keeps it ok.
    check_frozen(
        one("variables:\n  IMG: \"r.example.com/app:\\\n    1.2\"\nbuild:\n  image: $IMG\n"),
        &[".gitlab-ci.yml:5 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:2"],
        &[&format!("IMG .gitlab-ci.yml:2 {frozen_text}")],
    );
}

#[test]
fn row35_no_string_value() {
    check(
        one("variables:\n  X: [a]\nbuild:\n  image: $X\n"),
        &lines(&[".gitlab-ci.yml:4 job build image: skip (unknown-value) $X has no string value"]),
    );
}

#[test]
fn row36_escapes() {
    check(
        one("variables:\n  X: \"r.example.com/a\\u0070p:1.2\"\nbuild:\n  image: $X\n"),
        &lines(&[".gitlab-ci.yml:4 job build image: skip (policy) edit site has escapes"]),
    );
}

/// `.gitlab-ci.yml:<line> job build image: <rest>` (§G.2 group C).
fn build_image(line: usize, rest: &str) -> Vec<String> {
    vec![format!(".gitlab-ci.yml:{line} job build image: {rest}")]
}

/// Row 25's text for a `rules:variables` value at `line`.
fn rules_text(line: usize) -> String {
    format!("skip (unknown-value) $TAG is set by rules:variables (.gitlab-ci.yml:{line})")
}

const WORKFLOW_TAG: &str = "workflow:\n  rules:\n    - variables:\n        TAG: \"w\"\n";
const MATRIX_TEXT: &str = "skip (policy) $GO comes from parallel:matrix";

#[test]
fn row24_matrix() {
    check(
        one(
            "build:\n  parallel:\n    matrix:\n      - GO: [\"1.25\", \"1.26\"]\n  image: \"golang:$GO\"\n",
        ),
        &build_image(5, MATRIX_TEXT),
    );
}

#[test]
fn row25_rules_variables() {
    check(
        one(
            "variables:\n  TAG: \"1\"\nbuild:\n  rules:\n    - if: '$CI_COMMIT_TAG'\n      variables:\n        TAG: \"2\"\n  image: r.example.com/app:$TAG\n",
        ),
        &build_image(8, &rules_text(7)),
    );
}

#[test]
fn row25_workflow_rules_variables() {
    check(
        one(&format!(
            "variables:\n  TAG: \"1\"\n{WORKFLOW_TAG}build:\n  image: r.example.com/app:$TAG\n"
        )),
        &build_image(8, &rules_text(6)),
    );
}

#[test]
fn n4_job_variables_beat_workflow() {
    check(
        one(&format!(
            "variables:\n  TAG: \"1\"\n{WORKFLOW_TAG}build:\n  variables:\n    TAG: \"2\"\n  image: r.example.com/app:$TAG\n"
        )),
        &build_image(10, "ok r.example.com/app:2 @ .gitlab-ci.yml:9"),
    );
}

#[test]
fn n4_rules_beat_job() {
    check(
        one(
            "variables:\n  TAG: \"1\"\nbuild:\n  variables:\n    TAG: \"2\"\n  rules:\n    - if: '$CI_COMMIT_TAG'\n      variables:\n        TAG: \"3\"\n  image: r.example.com/app:$TAG\n",
        ),
        &build_image(10, &rules_text(9)),
    );
}

#[test]
fn n4_inherit_false_drops_workflow() {
    check(
        one(&format!(
            "variables:\n  TAG: \"1\"\n{WORKFLOW_TAG}build:\n  inherit:\n    variables: false\n  image: r.example.com/app:$TAG\n"
        )),
        &build_image(10, &format!("skip (unknown-value) {}", r15("TAG"))),
    );
}

#[test]
fn n4_matrix_beats_job() {
    check(
        one(
            "build:\n  variables:\n    GO: \"1\"\n  parallel:\n    matrix:\n      - GO: [\"1.25\", \"1.26\"]\n  image: \"golang:$GO\"\n",
        ),
        &build_image(7, MATRIX_TEXT),
    );
}

#[test]
fn n4_rules_reference_flattened() {
    // H1: `!reference` nests the shared list inside `build`'s `rules:`.
    check(
        one(
            "variables:\n  TAG: \"1\"\n.rules:\n  rules:\n    - if: '$CI_COMMIT_TAG'\n      variables:\n        TAG: \"2\"\nbuild:\n  rules:\n    - !reference [.rules, rules]\n  image: r.example.com/app:$TAG\n",
        ),
        &build_image(11, &rules_text(7)),
    );
}

#[test]
fn row30_unsupported() {
    check(
        one("build:\n  image: r.example.com/app:${X:-y}\n"),
        &lines(&[".gitlab-ci.yml:2 job build image: skip (policy) unsupported expansion ${X:-y}"]),
    );
}

#[test]
fn row31_dollar_dollar() {
    check(
        one("build:\n  image: r.example.com/app:$$X\n"),
        &lines(&[".gitlab-ci.yml:2 job build image: skip (policy) $$ escape (not modelled)"]),
    );
}

#[test]
fn row32_interpolation() {
    check(
        one("build:\n  image: r.example.com/app:$[[ inputs.v ]]\n"),
        &lines(&[
            ".gitlab-ci.yml:2 job build image: skip (policy) $[[ inputs.v ]] interpolation (step 2)",
        ]),
    );
}

/// A pipeline whose include `entry` is not followed, with two image uses.
fn include_then_uses(entry: &str) -> MemFiles {
    one(&format!(
        "include: {entry}\nvariables:\n  V: \"1.2\"\nbuild:\n  image: r.example.com/app:$V\ntest:\n  image: r.example.com/test:$V\n"
    ))
}

#[test]
fn row31_include_path() {
    // Final L2: the include path gets row 31's text inside the follow wrapper.
    let text = "skip (follow) include ci/$$x.yml cannot be followed ($$ escape (not modelled))";
    check(
        include_then_uses("'ci/$$x.yml'"),
        &[
            format!(".gitlab-ci.yml:5 job build image: {text}"),
            format!(".gitlab-ci.yml:7 job test image: {text}"),
        ],
    );
}

#[test]
fn include_path_run_time() {
    let text = "skip (follow) include ci/$CI_COMMIT_REF_NAME.yml cannot be followed ($CI_COMMIT_REF_NAME is set at run time)";
    check_with(
        include_then_uses("'ci/$CI_COMMIT_REF_NAME.yml'"),
        with_facts(&facts()),
        &[
            format!(".gitlab-ci.yml:5 job build image: {text}"),
            format!(".gitlab-ci.yml:7 job test image: {text}"),
        ],
    );
}

const L5_A: &str = "a:\n  image: r.example.com/a:$V\n";

/// L5: `.gitlab-ci.yml` includes `ci/$CI_PROJECT_NAME/*.yml` in `form`.
fn l5_main(form: &str) -> String {
    format!("variables:\n  V: \"1.2\"\ninclude: {form}\nbuild:\n  image: r.example.com/app:$V\n")
}

fn l5_computed() -> Computed {
    Computed::new().with("CI_PROJECT_NAME", Ok("proj".into()))
}

#[test]
fn l5_map_local_glob_literal() {
    // M2, D345: the map form takes the glob literally, so it matches nothing.
    let main = l5_main("[{local: 'ci/$CI_PROJECT_NAME/*.yml'}]");
    let skip = ".gitlab-ci.yml:5 job build image: skip (follow) include ci/$CI_PROJECT_NAME/*.yml cannot be followed (no file matches)";
    check_with(
        MemFiles::new()
            .run(".gitlab-ci.yml", &main)
            .repo("ci/proj/a.yml", L5_A),
        l5_computed(),
        &lines(&[skip]),
    );
    // With `ci/proj/a.yml` also a run file, it stays its own root (T19).
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", &main)
        .run("ci/proj/a.yml", L5_A);
    let e = evaluate(&files, &Inputs::new(l5_computed()));
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(ci/proj/a.yml, Orphan)"])
    );
}

#[test]
fn l5_string_local_glob_expands() {
    // Guard: the string form expands first, so `a.yml`'s use is present.
    check_with(
        MemFiles::new()
            .run(".gitlab-ci.yml", &l5_main("'ci/$CI_PROJECT_NAME/*.yml'"))
            .repo("ci/proj/a.yml", L5_A),
        l5_computed(),
        &lines(&[
            "ci/proj/a.yml:2 job a image: ok r.example.com/a:1.2 @ .gitlab-ci.yml:2",
            ".gitlab-ci.yml:5 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:2",
        ]),
    );
}

const COMPONENT_AT_FQDN: &str = "$CI_SERVER_FQDN/g/p/name@1.2.0";

#[test]
fn row37_component_computed_host() {
    let ok = "ok gitlab.example.com/g/p/name@1.2.0";
    check_with(
        one(&format!("include:\n  - component: {COMPONENT_AT_FQDN}\n")),
        with_facts(&facts()),
        &[format!(
            ".gitlab-ci.yml:2 key include component: {ok} @ .gitlab-ci.yml:2"
        )],
    );
    check_with(
        one(&format!("component: {COMPONENT_AT_FQDN}\n")),
        with_facts(&facts()),
        &[format!(
            ".gitlab-ci.yml:1 key component component: {ok} @ .gitlab-ci.yml:1"
        )],
    );
    // The host's port is part of the FQDN.
    let f = Facts {
        gitlab_hosts: vec!["gitlab.example.com:8443".into()],
        ..facts()
    };
    check_with(
        one(&format!("include:\n  - component: {COMPONENT_AT_FQDN}\n")),
        with_facts(&f),
        &lines(&[
            ".gitlab-ci.yml:2 key include component: ok gitlab.example.com:8443/g/p/name@1.2.0 @ .gitlab-ci.yml:2",
        ]),
    );
}

#[test]
fn row37_component_host_unknown() {
    let f = Facts {
        gitlab_explicit: false,
        gitlab_hosts: Vec::new(),
        ..facts()
    };
    check_with(
        one(&format!("include:\n  - component: {COMPONENT_AT_FQDN}\n")),
        with_facts(&f),
        &lines(&[
            ".gitlab-ci.yml:2 key include component: skip (unknown-value) $CI_SERVER_FQDN cannot be computed here (GitLab host not configured)",
        ]),
    );
}

#[test]
fn row38_component_ci_file_variable() {
    check_with(
        one(
            "variables:\n  V: \"1.2.0\"\ninclude:\n  - component: gitlab.example.com/g/p/name@$V\n",
        ),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:4 key include component: skip (policy) $V in include: (CI-file variables do not apply here; GitLab reads it as empty)",
        ]),
    );
}

#[test]
fn row38_component_settings_variable() {
    check_with(
        one(
            "variables:\n  V: \"1.2.0\"\ninclude:\n  - component: gitlab.example.com/g/p/name@$W\n",
        ),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:4 key include component: skip (unknown-value) $W in include: (a settings or trigger variable)",
        ]),
    );
}

#[test]
fn row39_project_ref() {
    check_with(
        one(
            "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1.2.3\n    file: ci.yml\n",
        ),
        with_facts(&facts()),
        &lines(&[
            ".gitlab-ci.yml:3 key include include: ok Group/shared@v1.2.3 @ .gitlab-ci.yml:3",
        ]),
    );
}

#[test]
fn row48_image_paths_inputs() {
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "variables:\n  REG: r.example.com\ninclude:\n  - local: a.yml\n    inputs:\n      image: \"$REG/app:1.2\"\n",
        )
        .repo("a.yml", "x:\n  script: [true]\n");
    let inputs = Inputs {
        image_paths: ImagePaths::parse_all(["include.*.inputs.image"]).unwrap(),
        ..Inputs::new(with_facts(&facts()))
    };
    let e = evaluate(&files, &inputs);
    assert_eq!(
        render(&files, &e),
        lines(&[".gitlab-ci.yml:6 key include image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:6"])
    );
}

/// The fixtures and `inline` inputs, as `(rel, text)`.
fn claim_inputs(inline: &[(&str, &str)]) -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut inputs: Vec<(String, String)> = inline
        .iter()
        .map(|(r, t)| (r.to_string(), t.to_string()))
        .collect();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.file_name().unwrap().to_str().unwrap().to_string();
        inputs.push((rel, std::fs::read_to_string(&path).unwrap()));
    }
    inputs
}

/// P-claim for include entries (M3): every `$`-bearing component and
/// project/ref target of `discover` has a use at the same file and line.
#[test]
fn claim_covers_include_targets() {
    let inline = [
        (
            "inline-root-component.yml",
            "component: $CI_SERVER_FQDN/g/p/c@1.0\n",
        ),
        (
            "inline-include-entries.yml",
            "include:\n  - component: $CI_SERVER_FQDN/g/p/d@1.0\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1\n    file: ci.yml\n  - project: g/other\n    ref: v$V\n    file: ci.yml\n",
        ),
    ];
    let mut checked = 0;
    for (rel, text) in claim_inputs(&inline) {
        let Ok(targets) = discover(&text) else {
            continue;
        };
        let files = MemFiles::new().run(&rel, &text);
        let e = eval(&files);
        for t in targets {
            let (line, value) = match t {
                PinTarget::Component { line, value, .. } if value.contains('$') => (line, value),
                PinTarget::IncludeRef {
                    line,
                    value,
                    project,
                    ..
                } if value.contains('$') || project.contains('$') => (line, value),
                _ => continue,
            };
            checked += 1;
            let covered = e
                .project
                .uses
                .iter()
                .any(|u| files.rel(u.at.file) == Some(rel.as_str()) && u.at.line == line);
            assert!(covered, "{rel}:{} ({value}) has no use", line + 1);
        }
    }
    assert!(
        checked >= 4,
        "the inputs have $ include targets ({checked})"
    );
}

/// P-claim for `image-paths` (M1, D340): the explicit uses are exactly the
/// `$`-bearing image-paths targets of `discover_with`.
#[test]
fn claim_matches_image_paths() {
    let extra = ImagePaths::parse_all([
        "include.*.*",
        "include.*.inputs.image",
        "component",
        "*.image",
        "*.script.*",
        "spec.inputs.*.default",
    ])
    .unwrap();
    let inline = [
        (
            "inline-image-paths.yml",
            "variables:\n  REG: r.example.com\ninclude:\n  - local: a.yml\n    inputs:\n      image: \"$REG/app:1.2\"\n  - component: $CI_SERVER_FQDN/g/p/c@1.0\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1\n    file: ci.yml\nbuild:\n  image: $REG/b:1\n  script:\n    - helm install x oci://$REG/chart --version 1.0\n    - echo $REG/c:1\n",
        ),
        (
            "inline-spec.yml",
            "spec:\n  inputs:\n    image:\n      default: $REG/d:1\n---\ncomponent: $CI_SERVER_FQDN/g/p/c@1.0\n",
        ),
    ];
    let inputs = Inputs {
        image_paths: extra.clone(),
        ..Inputs::default()
    };
    let mut checked = 0;
    for (rel, text) in claim_inputs(&inline) {
        let (Ok(with), Ok(without)) = (discover_with(&text, &extra), discover(&text)) else {
            continue;
        };
        // The explicit targets: images that only `extra` gives.
        let explicit: Vec<(usize, usize, String)> = with
            .iter()
            .filter_map(|t| match t {
                PinTarget::Image {
                    line, start, value, ..
                } if !without
                    .iter()
                    .any(|w| (w.line(), w.start()) == (*line, *start)) =>
                {
                    Some((*line, *start, value.clone()))
                }
                _ => None,
            })
            .collect();
        let files = MemFiles::new().run(&rel, &text);
        let e = evaluate(&files, &inputs);
        let uses: Vec<(usize, usize)> = e
            .project
            .uses
            .iter()
            .filter(|u| u.explicit && files.rel(u.at.file) == Some(rel.as_str()))
            .map(|u| (u.at.line, u.at.span.start))
            .collect();
        for (line, start, value) in explicit.iter().filter(|(_, _, v)| v.contains('$')) {
            checked += 1;
            assert!(
                uses.contains(&(*line, *start)),
                "{rel}:{} ({value}) has no explicit use",
                line + 1
            );
        }
        for (line, start) in uses {
            assert!(
                explicit.iter().any(|(l, s, _)| (*l, *s) == (line, start)),
                "{rel}:{} is an explicit use where discover gives another target",
                line + 1
            );
        }
    }
    assert!(
        checked >= 3,
        "the inputs have $ image-paths targets ({checked})"
    );
}

/// L9 (T27, D369): job uses spell their kind with the crate's consts, as
/// discover, the include entries and the image-paths uses do.
#[test]
fn job_kinds_are_consts() {
    let files = one(
        "variables:\n  I: a:1\njob:\n  image: $I\n  services: [$I]\nother:\n  image:\n    name: $I\n",
    );
    let e = eval(&files);
    assert_eq!(e.project.uses.len(), 3);
    let ids: Vec<&str> = pin_gitlab_ci::KINDS.iter().map(|k| k.id).collect();
    for u in &e.project.uses {
        assert!(ids.contains(&u.kind), "kind {:?} is not a KINDS id", u.kind);
    }
}

/// The rendered uses of two orphan roots that include one `vars.yml` (row 42
/// shape), `plain` plainly and `conditional` under `rules:`; the file names
/// are replaced by their role, so the two root orders can be compared.
fn tail_check_roles(plain: &str, conditional: &str) -> Vec<String> {
    let files = MemFiles::new()
        .run(plain, "include: vars.yml\nbuild:\n  image: $X\n")
        .run(
            conditional,
            "include:\n  - local: vars.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH == \"main\"\nbuild:\n  image: $X\n",
        )
        .repo("vars.yml", "variables:\n  X: \"a\\u0031\"\n");
    let mut out = render(&files, &eval(&files));
    for line in &mut out {
        *line = line.replace(plain, "PLAIN").replace(conditional, "COND");
    }
    out.sort();
    out
}

/// T28 L3 (D368): `tail_check` sees the final definitions, so a definition
/// that a later pipeline freezes (row 42) gives one outcome for every use, in
/// either root order. `X: "a\u0031"` is not written verbatim: only the frozen
/// exemption keeps its use `Ok`.
#[test]
fn tail_check_root_order_independent() {
    let a_first = tail_check_roles("a.yml", "b.yml");
    let b_first = tail_check_roles("b.yml", "a.yml");
    assert_eq!(a_first, b_first);
    assert_eq!(
        a_first,
        lines(&[
            "COND:6 job build image: ok a1 @ vars.yml:2",
            "PLAIN:3 job build image: ok a1 @ vars.yml:2",
        ])
    );
}

/// The orphan files of `e.project`, as sorted rels (VD61, D375).
fn orphans(files: &MemFiles, e: &Evaluated) -> Vec<String> {
    let rels: Vec<String> = e
        .project
        .orphans
        .iter()
        .map(|id| files.rel(*id).unwrap().to_string())
        .collect();
    assert!(rels.is_sorted());
    rels
}

/// T29b (D375): the files an orphan root includes are orphan files too.
#[test]
fn orphans_include_their_includes() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "main:\n  script: [x]\n")
        .run(
            "templates/go.yml",
            "include: templates/vars.yml\ngo:\n  image: $X\n",
        )
        .run("templates/vars.yml", "variables:\n  X: a:1\n");
    let e = eval(&files);
    assert_eq!(
        orphans(&files, &e),
        lines(&["templates/go.yml", "templates/vars.yml"])
    );
}

/// T29b: a file that a Main, Child or Cycle pipeline also includes is no orphan.
#[test]
fn orphans_exclude_files_shared_with_main() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "include: common.yml\n")
        .run("common.yml", "variables:\n  X: a:1\n")
        .run("o.yml", "include: common.yml\n");
    let e = eval(&files);
    assert_eq!(orphans(&files, &e), lines(&["o.yml"]));
    // a file shared with a Child pipeline
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "t:\n  trigger:\n    include: child.yml\n")
        .run("child.yml", "include: common.yml\n")
        .run("common.yml", "variables:\n  X: a:1\n")
        .run("o.yml", "include: common.yml\n");
    let e = eval(&files);
    assert_eq!(orphans(&files, &e), lines(&["o.yml"]));
}

/// Guard (green at RED): no orphan root, no orphan file.
#[test]
fn orphans_empty_without_orphan_roots() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "include: a.yml\n")
        .run("a.yml", "variables:\n  X: a:1\n");
    assert!(eval(&files).project.orphans.is_empty());
}

/// `Inputs` with the include no-match mode `no_match` (T30, D348).
fn with_no_match(no_match: NoMatch) -> Inputs {
    Inputs {
        no_match,
        ..Inputs::default()
    }
}

/// The two uses of `include_then_uses(entry)` under `no_match`.
fn no_match_uses(entry: &str, no_match: NoMatch) -> Vec<String> {
    let files = include_then_uses(entry);
    render(&files, &evaluate(&files, &with_no_match(no_match)))
}

/// The plain glob and the map-form `$` glob (D335): the two no-match paths.
const NO_MATCH_ENTRIES: [(&str, &str); 2] = [
    ("'ci/*.yml'", "ci/*.yml"),
    ("[{local: 'ci/$V/*.yml'}]", "ci/$V/*.yml"),
];

/// T30 (D348): in `GitLab` mode a glob include with no match includes nothing:
/// the pipeline is complete and its uses compose.
#[test]
fn no_match_gitlab_includes_nothing() {
    for (entry, _) in NO_MATCH_ENTRIES {
        assert_eq!(
            no_match_uses(entry, NoMatch::GitLab),
            lines(&[
                ".gitlab-ci.yml:5 job build image: ok r.example.com/app:1.2 @ .gitlab-ci.yml:3",
                ".gitlab-ci.yml:7 job test image: ok r.example.com/test:1.2 @ .gitlab-ci.yml:3",
            ]),
            "{entry}"
        );
    }
}

/// Guard (green at RED, D300): `Strict` is the default and keeps the row text.
#[test]
fn no_match_strict_default() {
    assert_eq!(NoMatch::default(), NoMatch::Strict);
    for (entry, label) in NO_MATCH_ENTRIES {
        let text = format!("skip (follow) include {label} cannot be followed (no file matches)");
        let expected = [
            format!(".gitlab-ci.yml:5 job build image: {text}"),
            format!(".gitlab-ci.yml:7 job test image: {text}"),
        ];
        assert_eq!(no_match_uses(entry, NoMatch::Strict), expected, "{entry}");
        let files = include_then_uses(entry);
        assert_eq!(render(&files, &eval(&files)), expected, "{entry}");
    }
}

/// Guard (D348): a missing exact `local:` file is an error in both modes; only
/// the glob's "no match" is lenient.
#[test]
fn no_match_gitlab_exact_local_still_fails() {
    let text = "skip (follow) include ci/missing.yml cannot be followed (not found)";
    for mode in [NoMatch::Strict, NoMatch::GitLab] {
        for entry in ["ci/missing.yml", "[{local: ci/missing.yml}]"] {
            assert_eq!(
                no_match_uses(entry, mode),
                [
                    format!(".gitlab-ci.yml:5 job build image: {text}"),
                    format!(".gitlab-ci.yml:7 job test image: {text}"),
                ],
                "{entry} in {mode:?}"
            );
        }
    }
}

/// The rendered use of an include entry whose project is `$CI_PROJECT_NAMESPACE/shared`.
fn ref_use(reference: &str) -> Vec<String> {
    let text = format!(
        "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: {reference}\n    file: ci.yml\n"
    );
    let files = one(&text);
    let e = evaluate(&files, &Inputs::new(with_facts(&facts())));
    render(&files, &e)
}

/// N5 (D370): a plain `ref:` that Psych types to another text is not pinned.
#[test]
fn typed_ref_skipped() {
    assert_eq!(
        ref_use("1.20"),
        lines(&[
            ".gitlab-ci.yml:3 key include include: skip (policy) the ref 1.20 is read by GitLab as 1.2; quote it"
        ])
    );
}

/// Guard (green at RED): a quoted `ref:` is the string as written.
#[test]
fn quoted_ref_ok() {
    assert_eq!(
        ref_use("\"1.20\""),
        lines(&[".gitlab-ci.yml:3 key include include: ok Group/shared@1.20 @ .gitlab-ci.yml:3"])
    );
}

/// Guard (green at RED): a plain `ref:` that is a string is read as written.
#[test]
fn plain_ref_string_ok() {
    assert_eq!(
        ref_use("v1.2"),
        lines(&[".gitlab-ci.yml:3 key include include: ok Group/shared@v1.2 @ .gitlab-ci.yml:3"])
    );
}

/// Per use, in project order: the failure text (or `ok`) and the definitions
/// the failure holds (`Failed.defs`), as `name rel:line`.
fn failed_defs(files: &MemFiles, e: &Evaluated) -> Vec<(String, Vec<String>)> {
    let name_of = |id| {
        let d = e.project.defs.iter().find(|d| d.id == id).unwrap();
        format!(
            "{} {}:{}",
            d.name,
            files.rel(d.at.file).unwrap(),
            d.at.line + 1
        )
    };
    e.project
        .uses
        .iter()
        .map(|u| match &u.value {
            Ok(_) => ("ok".to_string(), Vec::new()),
            Err(f) => (
                f.reason.text.to_string(),
                f.defs.iter().map(|d| name_of(*d)).collect(),
            ),
        })
        .collect()
}

/// T32a (D377): a conditional binding keeps the definition it shadows: a use
/// that hits it reads the shadowed one whenever the rule does not match.
#[test]
fn conditional_use_blocks_fallback_def() {
    let files = one(
        "variables:\n  TAG: \"1\"\na:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n  image: worker:$TAG\nb:\n  image: app:$TAG\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [
            (
                "$TAG is set by rules:variables (.gitlab-ci.yml:7)".to_string(),
                lines(&["TAG .gitlab-ci.yml:2"])
            ),
            ("ok".to_string(), Vec::new()),
        ]
    );
}

#[test]
fn matrix_use_blocks_fallback_def() {
    let files = one(
        "variables:\n  TAG: \"1\"\na:\n  parallel:\n    matrix:\n      - TAG: [\"2\", \"3\"]\n  image: worker:$TAG\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [(
            "$TAG comes from parallel:matrix".to_string(),
            lines(&["TAG .gitlab-ci.yml:2"])
        )]
    );
}

/// T37 H1 (D377): what the shadowed definition reads is read as well, so a
/// definition reached through the fallback is blocked too.
#[test]
fn conditional_fallback_reads_transitively() {
    let files = one(
        "variables:\n  BASE: \"1.0\"\n  TAG: \"$BASE\"\napp:\n  image: app:$BASE\nworker:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n  image: worker:$TAG\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [
            ("ok".to_string(), Vec::new()),
            (
                "$TAG is set by rules:variables (.gitlab-ci.yml:10)".to_string(),
                lines(&["BASE .gitlab-ci.yml:2", "TAG .gitlab-ci.yml:3"])
            ),
        ]
    );
}

#[test]
fn matrix_fallback_reads_transitively() {
    let files = one(
        "variables:\n  BASE: \"1.0\"\n  TAG: \"$BASE\"\na:\n  parallel:\n    matrix:\n      - TAG: [\"2\", \"3\"]\n  image: worker:$TAG\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [(
            "$TAG comes from parallel:matrix".to_string(),
            lines(&["BASE .gitlab-ci.yml:2", "TAG .gitlab-ci.yml:3"])
        )]
    );
}

#[test]
fn workflow_rules_fallback() {
    let text = "workflow:\n  rules:\n    - if: $CI_COMMIT_BRANCH\n      variables:\n        TAG: \"2\"\nvariables:\n  TAG: \"1\"\na:\n  image: app:$TAG\n";
    let files = one(text);
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [(
            "$TAG is set by rules:variables (.gitlab-ci.yml:5)".to_string(),
            lines(&["TAG .gitlab-ci.yml:7"])
        )]
    );
    // a job that does not inherit the globals has no fallback either
    let files = one(&format!(
        "{text}b:\n  inherit:\n    variables: false\n  image: app:$TAG\n"
    ));
    let got = failed_defs(&files, &eval(&files));
    assert_eq!(got[1], (r15("TAG"), Vec::new()));
}

/// An `Unreadable` over an `Unreadable` keeps the fallback below both: the
/// matrix and the rules set `TAG`, the global definition stays read.
#[test]
fn rules_over_matrix_keep_fallback() {
    let files = one(
        "variables:\n  TAG: \"1\"\na:\n  parallel:\n    matrix:\n      - TAG: [\"2\"]\n  rules:\n    - if: $X\n      variables:\n        TAG: \"3\"\n  image: w:$TAG\n",
    );
    let got = failed_defs(&files, &eval(&files));
    assert_eq!(got[0].1, lines(&["TAG .gitlab-ci.yml:2"]));
}

/// A job's own `variables:` beat the workflow's: no stale fallback.
#[test]
fn job_variable_drops_workflow_fallback() {
    let files = one(
        "workflow:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\nvariables:\n  TAG: \"1\"\na:\n  variables:\n    TAG: \"3\"\n  image: app:$TAG\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [("ok".to_string(), Vec::new())]
    );
}

/// Guard (green at RED): a rules name with nothing below it has no fallback.
#[test]
fn rules_without_shadow_no_fallback() {
    let files = one(
        "a:\n  rules:\n    - if: $X\n      variables:\n        NEW: \"2\"\n  image: worker:$NEW\n",
    );
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [(
            "$NEW is set by rules:variables (.gitlab-ci.yml:5)".to_string(),
            Vec::new()
        )]
    );
}

/// The reason of a name that the parent pipeline forwards (D365, §6.3).
fn forwarded_text(name: &str) -> String {
    format!("${name} is forwarded from the parent pipeline (not modelled)")
}

/// `.gitlab-ci.yml` with `main_extra` that triggers `child.yml` through job `t`
/// (`trigger_extra` inside the `trigger:` map, `job_extra` in the job), and the
/// child file `child`.
fn row44_files(main_vars: &str, trigger_extra: &str, job_extra: &str, child: &str) -> MemFiles {
    let main =
        format!("{main_vars}t:\n{job_extra}  trigger:\n    include: child.yml\n{trigger_extra}");
    MemFiles::new()
        .run(".gitlab-ci.yml", &main)
        .run("child.yml", child)
}

const ROW44_CHILD: &str = "variables:\n  TAG: c\nbuild:\n  image: app:$TAG\n";

/// T32b (VD19, row 44 child side): a name the parent forwards is not the
/// child's own definition; the own one is the fallback (D377).
#[test]
fn row44_child_use_forwarded() {
    let files = row44_files("variables:\n  TAG: p\n", "", "", ROW44_CHILD);
    assert_eq!(
        failed_defs(&files, &eval(&files)),
        [(forwarded_text("TAG"), lines(&["TAG child.yml:2"]))]
    );
    // the trigger job's own variables are forwarded too
    let files = row44_files("", "", "  variables:\n    TAG: j\n", ROW44_CHILD);
    assert_eq!(
        failed_defs(&files, &eval(&files))[0].0,
        forwarded_text("TAG")
    );
}

/// Every trigger job that reaches the child adds its names, whatever the order.
#[test]
fn row44_union_of_triggers() {
    for other in ["a.yml", "z.yml"] {
        let child = "variables:\n  C: c\nbuild:\n  image: $A/$B/$C\n";
        let files = row44_files("variables:\n  A: a\n", "", "", child).run(
            other,
            "variables:\n  B: b\nt:\n  trigger:\n    include: child.yml\n",
        );
        let e = eval(&files);
        let got = render(&files, &e);
        let skip = format!("skip (policy) {}", forwarded_text("A"));
        assert_eq!(
            got.iter()
                .filter(|l| l.contains("child.yml"))
                .collect::<Vec<_>>(),
            [&format!("child.yml:4 job build image: {skip}")],
            "{other}"
        );
        // $B too: the first failure is `$A`, both definitions are read
        let swapped = child.replace("$A/$B/$C", "$B/$A");
        let files = row44_files("variables:\n  A: a\n", "", "", &swapped).run(
            other,
            "variables:\n  B: b\nt:\n  trigger:\n    include: child.yml\n",
        );
        let got = render(&files, &eval(&files));
        let skip = format!("skip (policy) {}", forwarded_text("B"));
        assert!(
            got.contains(&format!("child.yml:4 job build image: {skip}")),
            "{other}: {got:?}"
        );
    }
}

/// Guard (green at RED): a child name that the parent does not forward.
#[test]
fn row44_not_forwarded_ok() {
    let files = row44_files("variables:\n  OTHER: p\n", "", "", ROW44_CHILD);
    check(
        files,
        &lines(&["child.yml:4 job build image: ok app:c @ child.yml:2"]),
    );
}

/// `inherit: variables: false` on the trigger job forwards its own variables only.
#[test]
fn row44_inherit_false_forwards_job_variables_only() {
    let job = "  inherit:\n    variables: false\n  variables:\n    JOB: j\n";
    let child =
        "variables:\n  TAG: c\n  JOB: c\nbuild:\n  image: app:$TAG\nlint:\n  image: app:$JOB\n";
    let files = row44_files("variables:\n  TAG: p\n", "", job, child);
    check(
        files,
        &[
            "child.yml:5 job build image: ok app:c @ child.yml:2".to_string(),
            format!(
                "child.yml:7 job lint image: skip (policy) {}",
                forwarded_text("JOB")
            ),
        ],
    );
}

/// E34 (D365): a forwarded name is above the child's own global variables: a
/// global-scope use of the child (its `include:` input) reads the forwarded name.
#[test]
fn forwarded_name_overlays_globals() {
    let child = "variables:\n  TAG: c\ninclude:\n  - local: a.yml\n    inputs:\n      image: \"app:$TAG\"\n";
    let files = row44_files("variables:\n  TAG: p\n", "", "", child).repo("a.yml", "job: {}\n");
    let inputs = Inputs {
        image_paths: ImagePaths::parse_all(["include.*.inputs.image"]).unwrap(),
        ..Inputs::default()
    };
    let e = evaluate(&files, &inputs);
    assert_eq!(
        render(&files, &e),
        lines(&[&format!(
            "child.yml:6 key include image: skip (policy) {}",
            forwarded_text("TAG")
        )])
    );
}

/// `forward: {yaml_variables: false}` forwards nothing.
#[test]
fn forwarded_off() {
    let off = "    forward:\n      yaml_variables: false\n";
    let files = row44_files("variables:\n  TAG: p\n", off, "", ROW44_CHILD);
    check(
        files,
        &lines(&["child.yml:4 job build image: ok app:c @ child.yml:2"]),
    );
}

/// T33b (L3, D371): a trigger path with `$` is composed in the trigger job's
/// scope, in the L9 pre-loop and in the main loop alike, so the file it names
/// is a Child although it sorts before its parent; the names forwarded to it
/// are keyed by the composed path too.
#[test]
fn l3_trigger_path_composed() {
    let files = MemFiles::new()
        .run(
            "z-parent.yml",
            "variables:\n  ENV: prod\n  TAG: p\nbuild:\n  trigger:\n    include: child-$ENV.yml\n",
        )
        .run("child-prod.yml", "job:\n  image: app:$TAG\n");
    let e = eval(&files);
    assert_eq!(
        roots(&files, &e),
        lines(&["(z-parent.yml, Orphan)", "(child-prod.yml, Child)"])
    );
    assert_eq!(
        render(&files, &e),
        lines(&[&format!(
            "child-prod.yml:2 job job image: skip (policy) {}",
            forwarded_text("TAG")
        )])
    );
}

/// Run-time paths are unread: no child; a file of that very name stays an
/// Orphan (row 47).
#[test]
fn l3_trigger_path_runtime_unread() {
    let name = "child-$CI_COMMIT_REF_NAME.yml";
    let main = format!("build:\n  trigger:\n    include: {name}\n");
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", &main)
        .run(name, "job:\n  image: $X\n");
    let e = evaluate(&files, &Inputs::new(Computed::new().with_run_time()));
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", &format!("({name}, Orphan)")])
    );
}

/// A list of paths is still one child per path (V1b), each composed.
#[test]
fn l3_trigger_path_list_composed() {
    let files = MemFiles::new()
        .run(
            "z-parent.yml",
            "variables:\n  ENV: prod\nbuild:\n  trigger:\n    include:\n      - child-$ENV.yml\n      - local: other.yml\n",
        )
        .run("child-prod.yml", "job: {script: [x]}\n")
        .run("other.yml", "job: {script: [x]}\n");
    assert_eq!(
        roots(&files, &eval(&files)),
        lines(&[
            "(z-parent.yml, Orphan)",
            "(child-prod.yml, Child)",
            "(other.yml, Child)"
        ])
    );
}

/// T34 (checkpoint N, D372; GitLab `master` 24fba8d2): `variables:` is extended
/// like a job (`extendable.rb` visits every top-level key; `entry/variables.rb`
/// accepts any key), so `$A` of the base composes; the merged map keeps the key
/// `extends`, which GitLab reads as a variable.
#[test]
fn n_variables_extends_merged() {
    check(
        one(
            ".vars:\n  A: \"1\"\nvariables:\n  extends: .vars\n  B: \"2\"\njob:\n  image: app:$A-$B\n",
        ),
        &lines(&[".gitlab-ci.yml:7 job job image: ok app:1-2 @ .gitlab-ci.yml:5"]),
    );
}

/// Any other keyword map with `extends` is a pipeline error (`entry/root.rb`,
/// `default.rb`, `workflow.rb` validate `allowed_keys`): the safe side.
#[test]
fn n_default_extends_error() {
    for key in ["default", "workflow"] {
        let text = format!(
            ".d:\n  image: x\n{key}:\n  extends: .d\nvariables:\n  X: a:1\njob:\n  image: $X\n"
        );
        check(
            one(&text),
            &lines(&[&format!(
                ".gitlab-ci.yml:8 job job image: skip (policy) {key}: extends is not allowed in this keyword"
            )]),
        );
    }
}

/// An `extends:` list entry that is no job name is a pipeline error (GitLab:
/// `nil.to_s` is `''`, an unknown key); it used to be dropped silently.
#[test]
fn n_extends_null_entry_error() {
    let bad = "variables:\n  X: a:1\n.a:\n  variables:\n    Y: b\njob:\n  extends: [.a, null]\n  image: $X\n";
    check(
        one(bad),
        &lines(&[
            ".gitlab-ci.yml:8 job job image: skip (policy) extends: entry 2 is not a job name",
        ]),
    );
    for entry in ["''", "[.a]", "{k: v}"] {
        let text = bad.replace("null", entry);
        let got = render(&one(&text), &eval(&one(&text)));
        assert_eq!(
            got,
            lines(&[
                ".gitlab-ci.yml:8 job job image: skip (policy) extends: entry 2 is not a job name"
            ]),
            "{entry}"
        );
    }
}

/// Guard (green at RED): string and list-of-names `extends` are as before.
#[test]
fn n_extends_string_ok() {
    let base = ".a:\n  variables:\n    Y: b\n.c:\n  variables:\n    Z: c\n";
    for extends in [".a", "[.a, .c]"] {
        let text = format!("{base}job:\n  extends: {extends}\n  image: app:$Y\n");
        check(
            one(&text),
            &lines(&[".gitlab-ci.yml:9 job job image: ok app:b @ .gitlab-ci.yml:3"]),
        );
    }
}

/// One line per occurrence of the project (§6.7), sorted:
/// `<name> <def file>:<line> <- <file>:<line> (<what>)`, lines 1-based.
fn occurrence_lines(files: &MemFiles, e: &Evaluated) -> Vec<String> {
    let mut rows: Vec<String> = e
        .project
        .occurrences
        .iter()
        .map(|o| {
            let d = &e.project.defs[o.def.0 as usize];
            format!(
                "{} {}:{} <- {}:{} ({})",
                d.name,
                files.rel(d.at.file).unwrap(),
                d.at.line + 1,
                files.rel(o.at.file).unwrap(),
                o.at.line + 1,
                o.what
            )
        })
        .collect();
    rows.sort();
    rows
}

/// T38b (row 17, Ex1): `APP_VERSION` feeds a pulled image and a push in a
/// script; the script read is an occurrence, the image is the use.
#[test]
fn row17_occurrence_at_push() {
    let text = "variables:\n  APP_VERSION: \"1.2\"\nbuild:\n  image: app:$APP_VERSION\n  script:\n    - docker push reg/app:$APP_VERSION\n";
    let files = one(text);
    assert_eq!(
        occurrence_lines(&files, &eval(&files)),
        lines(&["APP_VERSION .gitlab-ci.yml:2 <- .gitlab-ci.yml:6 (script)"])
    );
}

/// T38b (row 44, parent side): a forwarded top-level definition is read at
/// the trigger; the child's own use of the name is blocked by T32b.
#[test]
fn row44_parent_occurrence() {
    let files = row44_files("variables:\n  TAG: p\n", "", "", ROW44_CHILD);
    assert_eq!(
        occurrence_lines(&files, &eval(&files)),
        lines(&[
            "TAG .gitlab-ci.yml:2 <- .gitlab-ci.yml:5 (forwarded to child pipeline child.yml)"
        ])
    );
}

/// T38b (L4): a child the trigger names but that cannot be read still blocks
/// the parent's definitions, and the occurrence names the cause.
#[test]
fn l4_parent_occurrence_names_cause() {
    let main = "variables:\n  TAG: p\nt:\n  trigger:\n    include: missing.yml\n";
    let files = one(main);
    assert_eq!(
        occurrence_lines(&files, &eval(&files)),
        lines(&[
            "TAG .gitlab-ci.yml:2 <- .gitlab-ci.yml:5 (forwarded to child pipeline missing.yml, which cannot be read (not found))"
        ])
    );
    let main = "variables:\n  TAG: p\nt:\n  trigger:\n    include: child-$CI_COMMIT_REF_NAME.yml\n";
    let files = one(main);
    let e = evaluate(&files, &Inputs::new(Computed::new().with_run_time()));
    assert_eq!(
        occurrence_lines(&files, &e),
        lines(&[
            "TAG .gitlab-ci.yml:2 <- .gitlab-ci.yml:5 (forwarded to child pipeline child-$CI_COMMIT_REF_NAME.yml, which cannot be read ($CI_COMMIT_REF_NAME is set at run time))"
        ])
    );
}

/// T38b (D367): a pipeline none of whose files is a run file gives no
/// occurrences (its definitions are never written); the parent's forwarding
/// occurrence stays.
#[test]
fn occurrences_only_from_run_pipelines() {
    let child = "variables:\n  TAG: c\nbuild:\n  script:\n    - echo $TAG\n";
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "variables:\n  TAG: p\nt:\n  trigger:\n    include: child.yml\n",
        )
        .repo("child.yml", child);
    assert_eq!(
        occurrence_lines(&files, &eval(&files)),
        lines(&[
            "TAG .gitlab-ci.yml:2 <- .gitlab-ci.yml:5 (forwarded to child pipeline child.yml)"
        ])
    );
}

/// T38b (D377 end to end): job `a` sets `TAG` under a rule, so its script
/// reads the global `TAG` whenever the rule does not match.
#[test]
fn conditional_reads_fallback_wired() {
    let text = "variables:\n  TAG: g\na:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n  script:\n    - echo $TAG\n";
    let files = one(text);
    assert_eq!(
        occurrence_lines(&files, &eval(&files)),
        lines(&["TAG .gitlab-ci.yml:2 <- .gitlab-ci.yml:9 (script)"])
    );
}

/// T38b (VD36, D364): `F` is read by a target use of pipeline A; pipeline B
/// reads nothing, but a closure per pipeline would call `F` env-only there.
/// One closure after the loop sees both.
#[test]
fn vd36_across_pipelines() {
    let files = MemFiles::new()
        .run(
            ".gitlab-ci.yml",
            "include: [shared.yml]\njob:\n  image: $F\n",
        )
        .run("shared.yml", "variables:\n  G: x\n  F: \"$G:1\"\n")
        .run("z.yml", "include: [shared.yml]\nother:\n  script: [echo]\n");
    let e = eval(&files);
    assert_eq!(
        roots(&files, &e),
        lines(&["(.gitlab-ci.yml, Main)", "(z.yml, Orphan)"])
    );
    assert_eq!(occurrence_lines(&files, &e), Vec::<String>::new());
}

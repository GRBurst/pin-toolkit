//! External includes over `MemFiles` + `Followed` (V1e-1a; V §6.1, §6.8 rows
//! 43–43c, 63, 82; D442, D457, D463, D467): the reasons the model gives
//! (T15), the wants (T16, T17), merged followed files (T18), nested includes
//! (T19), the node budget (T20) and value-free errors (T21).

use pin_core::files::{Followed, MemFiles, ProjectFiles};
use pin_core::follow::{External, Refusal, Scope, Want};
use pin_core::origin::FileId;
use pin_core::plugin::{Plugin, ProjectEnv};
use pin_gitlab_ci::GitlabCi;
use pin_gitlab_ci::pipeline::{Inputs, evaluate};
use pin_gitlab_ci::vars::Computed;

/// The §6.5 server the run's `project:` includes are addressed to.
const SERVER: &str = "gitlab.example.com";

/// Default inputs (follow on, `api-includes` off) with a known server.
fn inputs() -> Inputs {
    Inputs::new(Computed::new().with("CI_SERVER_FQDN", Ok(SERVER.into())))
}

/// One line per use, in project order: `<label>:<line> <context> <kind>: ok
/// <text>` or `skip (<class>) <reason>`; a followed file's label is its
/// display (VD42).
fn rows(files: &dyn ProjectFiles, inputs: &Inputs) -> Vec<String> {
    let e = evaluate(files, inputs);
    e.project
        .uses
        .iter()
        .map(|u| {
            let at = format!(
                "{}:{}",
                files.file(u.at.file).expect("a known file").display,
                u.at.line + 1
            );
            let kind = u.kind.to_lowercase();
            match &u.value {
                Ok(c) => format!("{at} {} {kind}: ok {}", u.context, c.text()),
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

/// A run file whose `build` job reads `$TAG` after the `include:` entry.
fn app(entry: &str) -> MemFiles {
    let text = format!("include:\n{entry}variables:\n  TAG: \"1\"\nbuild:\n  image: app:$TAG\n");
    MemFiles::new().run(".gitlab-ci.yml", &text)
}

/// The use line of `app`'s `build` job when the pipeline is skipped for `why`.
fn skipped(line: usize, why: &str) -> String {
    format!(".gitlab-ci.yml:{line} job build image: skip (follow) {why}")
}

const PROJECT: &str = "  - project: teama/ci-lib\n    file: build.yml\n";
const COMPONENT: &str = "  - component: gitlab.example.com/g/p/c@1.0.0\n";
const REMOTE: &str = "  - remote: https://example.com/x.yml\n";
const TEMPLATE: &str = "  - template: Security/SAST.gitlab-ci.yml\n";

fn project(file: &str, git_ref: Option<&str>) -> External {
    External::Project {
        host: SERVER.into(),
        project: "teama/ci-lib".into(),
        git_ref: git_ref.map(Into::into),
        file: file.into(),
    }
}

fn template(name: &str) -> External {
    External::Project {
        host: SERVER.into(),
        project: "g/p".into(),
        git_ref: Some("1.0.0".into()),
        file: name.into(),
    }
}

#[test]
fn default_reason_row_82() {
    // `api-includes` off (the default): row 82 for `project:` and `component:`.
    let off = "is not read (no local copy; api-includes = false)";
    let files = app(PROJECT);
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(7, &format!("include teama/ci-lib:build.yml {off}"))]
    );
    let files = app(COMPONENT);
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(
            6,
            &format!("include gitlab.example.com/g/p/c@1.0.0 {off}")
        )]
    );
}

#[test]
fn follow_off_reason_row_43c() {
    // `follow = false` (D457): every external kind, whatever the switch.
    for (entry, label) in [
        (PROJECT, "teama/ci-lib:build.yml"),
        (COMPONENT, "gitlab.example.com/g/p/c@1.0.0"),
        (REMOTE, "remote:https://example.com/x.yml"),
        (TEMPLATE, "template:Security/SAST.gitlab-ci.yml"),
    ] {
        let files = app(entry);
        let line = 5 + entry.lines().count();
        for api_includes in [false, true] {
            let inputs = Inputs {
                follow: false,
                api_includes,
                ..inputs()
            };
            assert_eq!(
                rows(&files, &inputs),
                [skipped(
                    line,
                    &format!("include {label} is not followed (follow = false)")
                )],
                "{label}, api-includes {api_includes}"
            );
        }
    }
}

#[test]
fn template_keeps_d301() {
    // VD51: `remote:` and `template:` keep BA's text whatever the switch
    // (the S40 warning is the phase's).
    for (entry, label) in [
        (REMOTE, "remote:https://example.com/x.yml"),
        (TEMPLATE, "template:Security/SAST.gitlab-ci.yml"),
    ] {
        let files = app(entry);
        let line = 5 + entry.lines().count();
        for api_includes in [false, true] {
            let inputs = Inputs {
                api_includes,
                ..inputs()
            };
            assert_eq!(
                rows(&files, &inputs),
                [skipped(
                    line,
                    &format!("include {label} is not followed in this version")
                )],
                "{label}, api-includes {api_includes}"
            );
        }
    }
}

#[test]
fn phase_tail_rendered() {
    // The tail the phase stored is rendered as `include <label> <tail>`.
    let base = app(PROJECT);
    let mut files = Followed::new(&base);
    let tail = "is not read (no local copy; remote reads to gitlab.example.com are not allowed)";
    files.insert(
        project("build.yml", None),
        "teama/ci-lib:build.yml",
        Err(tail.into()),
    );
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(
            7,
            &format!("include teama/ci-lib:build.yml {tail}")
        )]
    );
    // A component: the last recorded alternative's tail (the first said 404).
    let base = app(COMPONENT);
    let mut files = Followed::new(&base);
    let label = "gitlab.example.com/g/p/c@1.0.0";
    let a = "could not be read (HTTP 404)";
    let b = "could not be read (HTTP 403)";
    files.insert(template("templates/c.yml"), label, Err(a.into()));
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(6, &format!("include {label} {a}"))]
    );
    files.insert(template("templates/c/template.yml"), label, Err(b.into()));
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(6, &format!("include {label} {b}"))]
    );
}

#[test]
fn unrecorded_with_switch_on_says_limit() {
    // D513: with the switch on, nothing recorded is the include limit,
    // never the `api-includes = false` text.
    let inputs = Inputs {
        api_includes: true,
        ..inputs()
    };
    for (entry, label, line) in [
        (PROJECT, "teama/ci-lib:build.yml", 7),
        (COMPONENT, "gitlab.example.com/g/p/c@1.0.0", 6),
    ] {
        let files = app(entry);
        assert_eq!(
            rows(&files, &inputs),
            [skipped(
                line,
                &format!("include {label} could not be read (include limit 150 reached)")
            )]
        );
    }
}

// --- wants (T16: Scope::Run) ---

/// The run's env: the primary is the §6.5 server (`SERVER`).
fn env() -> ProjectEnv {
    ProjectEnv {
        gitlab_primary: SERVER.into(),
        gitlab_explicit: true,
        ..ProjectEnv::default()
    }
}

/// The wants of the run files, `Scope::Run`.
fn wants_of(files: &dyn ProjectFiles) -> Vec<Want> {
    GitlabCi.externals(files, &env(), Scope::Run)
}

/// `(label, alternatives)` of every want.
fn alts(wants: &[Want]) -> Vec<(String, Vec<External>)> {
    wants
        .iter()
        .map(|w| (w.label.clone(), w.alternatives.clone()))
        .collect()
}

fn unreadable(why: &str) -> Vec<External> {
    vec![External::Refused(Refusal::Unreadable(why.into()))]
}

#[test]
fn wants_project_file_list_no_ref() {
    // One want per file; no `ref:` reads at `HEAD` (D465); the host is the
    // §6.5 server.
    let files = app("  - project: teama/ci-lib\n    file: [a.yml, b/./c.yml]\n");
    let got = wants_of(&files);
    let key = |file: &str| {
        vec![External::Project {
            host: SERVER.into(),
            project: "teama/ci-lib".into(),
            git_ref: None,
            file: file.into(),
        }]
    };
    assert_eq!(
        alts(&got),
        [
            ("teama/ci-lib:a.yml".to_owned(), key("a.yml")),
            ("teama/ci-lib:b/./c.yml".to_owned(), key("b/c.yml")),
        ]
    );
    assert!(got.iter().all(|w| !w.in_followed_file));
    // With a ref: the label names it and the read is at it.
    let files = app("  - project: teama/ci-lib\n    ref: v1\n    file: a.yml\n");
    let got = wants_of(&files);
    assert_eq!(got[0].label, "teama/ci-lib@v1:a.yml");
    assert_eq!(got[0].alternatives, [project("a.yml", Some("v1"))]);
}

#[test]
fn wants_component_two_paths() {
    // `templates/<n>.yml`, then `templates/<n>/template.yml`, at the version,
    // on the reference's own host (D459, VD46).
    let files = app("  - component: other.example.com/g/sub/p/c@1.0.0\n");
    let got = wants_of(&files);
    let at = |file: &str| External::Project {
        host: "other.example.com".into(),
        project: "g/sub/p".into(),
        git_ref: Some("1.0.0".into()),
        file: file.into(),
    };
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].label, "other.example.com/g/sub/p/c@1.0.0");
    assert_eq!(
        got[0].alternatives,
        [at("templates/c.yml"), at("templates/c/template.yml")]
    );
}

#[test]
fn wants_catalog_version_refused() {
    // VD46: a catalog version is not a ref.
    for v in ["~latest", "1", "1.0"] {
        let files = app(&format!("  - component: {SERVER}/g/p/c@{v}\n"));
        assert_eq!(
            alts(&wants_of(&files)),
            [(
                format!("{SERVER}/g/p/c@{v}"),
                unreadable(&format!("{v} is a catalog version, not a ref"))
            )]
        );
    }
    // A reference that is not literal, and a path outside the project.
    let files = app("  - component: $CI_SERVER_FQDN/g/p/c@1.0.0\n");
    let why = "its address is not literal (it uses a variable)";
    assert_eq!(wants_of(&files)[0].alternatives, unreadable(why));
    let files = app("  - project: teama/ci-lib\n    file: ../x.yml\n");
    assert_eq!(
        wants_of(&files)[0].alternatives,
        unreadable("outside the repository")
    );
}

#[test]
fn wants_remote_template_not_followed() {
    let files = app(&format!("{REMOTE}{TEMPLATE}"));
    let not_followed = vec![External::Refused(Refusal::NotFollowed)];
    assert_eq!(
        alts(&wants_of(&files)),
        [
            (
                "remote:https://example.com/x.yml".to_owned(),
                not_followed.clone()
            ),
            (
                "template:Security/SAST.gitlab-ci.yml".to_owned(),
                not_followed
            ),
        ]
    );
}

#[test]
fn wants_sorted_deterministic() {
    // By (file id, entry offset); local includes are no want.
    let one = "include:\n  - local: l.yml\n  - project: g/b\n    file: z.yml\n  - component: h.example.com/g/p/c@1.2.3\nvariables:\n  X: \"1\"\n";
    let two = "include:\n  - project: g/a\n    file: y.yml\nvariables:\n  X: \"1\"\n";
    let files = MemFiles::new().run("b.yml", one).run("a.yml", two);
    let got = wants_of(&files);
    let order: Vec<&str> = got.iter().map(|w| w.label.as_str()).collect();
    assert_eq!(
        order,
        ["g/b:z.yml", "h.example.com/g/p/c@1.2.3", "g/a:y.yml"]
    );
    assert_eq!(got[0].pos, (FileId(0), one.find("g/b").unwrap()));
    assert_eq!(got[1].pos, (FileId(0), one.find("h.example.com").unwrap()));
    assert_eq!(got[2].pos, (FileId(1), two.find("g/a").unwrap()));
    assert_eq!(alts(&wants_of(&files)), alts(&got), "deterministic");
}

#[test]
fn wants_need_dollar_or_run_definition() {
    // VD55 (D458): fetch only for a project with a target use containing `$`
    // or a variable definition in a run file.
    let include = "include:\n  - project: teama/ci-templates\n    file: go.yml\n";
    let run = |body: &str| MemFiles::new().run(".gitlab-ci.yml", &format!("{include}{body}"));
    // S39: neither -> nothing is fetched (not even for `remote:`/`template:`).
    let none = "build:\n  image: alpine:3\n  script: [echo hi]\n";
    assert_eq!(wants_of(&run(none)), []);
    let s40 = format!("include:\n{TEMPLATE}{none}");
    assert_eq!(wants_of(&MemFiles::new().run(".gitlab-ci.yml", &s40)), []);
    // S44: a definition in a run file (no `$` use) -> a want.
    let defined = "variables:\n  GO_IMAGE: golang:1.22\nbuild:\n  image: alpine:3\n";
    assert_eq!(wants_of(&run(defined)).len(), 1);
    let job_defined = "build:\n  variables:\n    A: b\n  image: alpine:3\n";
    assert_eq!(wants_of(&run(job_defined)).len(), 1);
    // A `$` target use only -> a want.
    assert_eq!(wants_of(&run("build:\n  image: app:$TAG\n")).len(), 1);
    // `$` in a script or an empty `variables:` is neither.
    let script = "variables: {}\nbuild:\n  image: alpine:3\n  script: [echo $HOME]\n";
    assert_eq!(wants_of(&run(script)), []);
    // The definition may sit in another run file than the include.
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", &format!("{include}{none}"))
        .run("other.yml", "variables:\n  X: y\n");
    assert_eq!(wants_of(&files).len(), 1);
}

//! External includes over `MemFiles` + `Followed` (V1e-1a; V §6.1, §6.8 rows
//! 43–43c, 63, 82; D442, D457, D463, D467): the reasons the model gives
//! (T15), the wants (T16, T17), merged followed files (T18), nested includes
//! (T19), the node budget (T20) and value-free errors (T21).

use pin_core::files::{Followed, MemFiles, ProjectFiles};
use pin_core::follow::{External, OTHER_HOST, PATTERN, Refusal, Scope, Want};
use pin_core::origin::FileId;
use pin_core::plugin::{KindSet, Plugin, ProjectEnv, Selection};
use pin_core::share::{Reach, Scene, Seen, check, groups};
use pin_gitlab_ci::pipeline::{Inputs, evaluate};
use pin_gitlab_ci::vars::Computed;
use pin_gitlab_ci::{GitlabCi, KINDS};

/// `GitlabCi::external_ok` with the whole path budget left (D567).
fn external_ok(text: &str) -> Result<(), String> {
    let mut paths = pin_core::yaml::MAX_PATH_BYTES;
    GitlabCi.external_ok(text, &mut paths)
}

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
        false,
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
    files.insert(template("templates/c.yml"), false, label, Err(a.into()));
    assert_eq!(
        rows(&files, &inputs()),
        [skipped(6, &format!("include {label} {a}"))]
    );
    files.insert(
        template("templates/c/template.yml"),
        false,
        label,
        Err(b.into()),
    );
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

#[test]
fn unrecorded_with_api_sources_is_limit() {
    // D483: `api-sources` alone admits an include through a sources entry,
    // so nothing recorded is the include limit, never row 82's text.
    let inputs = Inputs {
        api_sources: true,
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

#[test]
fn unrecorded_both_off_is_not_read_off() {
    // D483: row 82's text only when both switches are off.
    let off = "is not read (no local copy; api-includes = false)";
    let inputs = Inputs {
        api_includes: false,
        api_sources: false,
        ..inputs()
    };
    for (entry, label, line) in [
        (PROJECT, "teama/ci-lib:build.yml", 7),
        (COMPONENT, "gitlab.example.com/g/p/c@1.0.0", 6),
    ] {
        let files = app(entry);
        assert_eq!(
            rows(&files, &inputs),
            [skipped(line, &format!("include {label} {off}"))]
        );
    }
}

#[test]
fn unrecorded_past_limit_is_limit_whatever_the_switches() {
    // D695: reads of local copies need no switch and take slots, so with
    // both switches off nothing recorded is the include limit once the
    // follow phase reached it, never row 82's text.
    for (entry, label, line) in [
        (PROJECT, "teama/ci-lib:build.yml", 7),
        (COMPONENT, "gitlab.example.com/g/p/c@1.0.0", 6),
    ] {
        let base = app(entry);
        let mut files = Followed::new(&base);
        files.set_limit_reached();
        assert_eq!(
            rows(&files, &inputs()),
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

// --- followed files merged (T18) ---

/// `files` with `file` of the library followed as `text`, labelled as the
/// phase labels it (`<project>:<file>`): one file per address, found by
/// its key written in a run file and in a followed file (D575).
fn followed<'a>(base: &'a MemFiles, reads: &[(&str, &str)]) -> Followed<'a> {
    let mut files = Followed::new(base);
    for (file, text) in reads {
        let (label, e) = (format!("teama/ci-lib:{file}"), project(file, None));
        for nested in [false, true] {
            files.insert_as(e.clone(), nested, e.clone(), &label, Ok((*text).into()));
        }
    }
    files
}

/// The share check's reasons per group of `files`' project model, as
/// `(f:l of the edit site, reasons)` (the harness of tests/project_model.rs).
fn reasons(files: &dyn ProjectFiles) -> Vec<(String, Vec<String>)> {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let p = GitlabCi.project(files, &env(), &sel).expect("a model");
    let seen: Vec<Seen> = (p.uses.iter())
        .map(|u| {
            let parsed = u.value.as_ref().ok();
            let parsed = parsed.and_then(|c| GitlabCi.parse_use(u, &c.text(), &env()).ok());
            let artifact = parsed.and_then(|x| GitlabCi.artifact(&x));
            Seen {
                artifact,
                ..Seen::default()
            }
        })
        .collect();
    let display = |id| {
        files
            .file(id)
            .map(|f| f.display.clone())
            .unwrap_or_default()
    };
    let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
    let scene = Scene {
        project: &p,
        seen: &seen,
        in_run: &in_run,
        display: &display,
    };
    let reach = Reach::new(&p);
    let at = |s: &pin_core::origin::Site| format!("{}:{}", display(s.file), s.line + 1);
    (groups(&p, &seen).iter())
        .map(|g| {
            let texts = check(&scene, &reach, g);
            let texts = texts.iter().map(|o| o.skip().text.to_string());
            (at(&g.site), texts.collect())
        })
        .collect()
}

#[test]
fn followed_reader_blocks() {
    // S21/S22: the followed file's script pushes the run file's image
    // (`$TAG`, line 7): the definition is skipped, naming the followed file
    // by its label.
    let image = "registry.example.com/teama-docker-dev-local/app";
    let main =
        format!("include:\n{PROJECT}variables:\n  TAG: \"1.2.0\"\nbuild:\n  image: {image}:$TAG\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &main);
    let lib = format!(
        "# the library\nlint:\n  stage: test\n  image: lint:1\n  script:\n    - echo hi\n    - docker push {image}:$TAG\n"
    );
    let files = followed(&base, &[("build.yml", &lib)]);
    let why = "$TAG is also used at teama/ci-lib:build.yml:7 (script)";
    assert_eq!(
        reasons(&files),
        [(".gitlab-ci.yml:5".to_string(), vec![why.to_string()])]
    );
    // Guard: a followed file that never reads `$TAG` blocks nothing.
    let echo = "lint:\n  script:\n    - echo hi\n";
    let files = followed(&base, &[("build.yml", echo)]);
    assert_eq!(reasons(&files), [(".gitlab-ci.yml:5".to_string(), vec![])]);
}

#[test]
fn followed_definition_merged_later_wins() {
    // Each include merges after its nested ones, later wins, the root last.
    let a = "variables:\n  TAG: a\n";
    let b = "variables:\n  TAG: b\n";
    let two = "  - project: teama/ci-lib\n    file: [a.yml, b.yml]\n";
    let text = format!("include:\n{two}build:\n  image: app:$TAG\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &text);
    let files = followed(&base, &[("a.yml", a), ("b.yml", b)]);
    let used = |files: &dyn ProjectFiles| {
        let e = evaluate(files, &inputs());
        e.project
            .uses
            .iter()
            .filter_map(|u| u.value.as_ref().ok())
            .map(|c| c.text())
            .collect::<Vec<_>>()
    };
    assert_eq!(used(&files), ["app:b"]);
    // The root's own definition is merged last.
    let root = format!("include:\n{two}variables:\n  TAG: root\nbuild:\n  image: app:$TAG\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &root);
    let files = followed(&base, &[("a.yml", a), ("b.yml", b)]);
    assert_eq!(used(&files), ["app:root"]);
}

#[test]
fn followed_nested_looked_up_in_followed_scope() {
    // D575 (T19d, spot check N1): the merge looks a followed file's include
    // up under the followed-file scope (`origin.is_some()`), a run file's
    // under the run-file scope: the same address read differently in each
    // scope gives the nested include its own file.
    let main = format!("include:\n{PROJECT}build:\n  image: app:$TAG\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &main);
    let mut files = Followed::new(&base);
    let lib = "include:\n  - local: x.yml\n";
    let (build, x) = (project("build.yml", None), project("x.yml", None));
    let label = "teama/ci-lib:build.yml";
    files.insert(build, false, label, Ok(lib.into()));
    let label = "teama/ci-lib:x.yml";
    files.insert(
        x.clone(),
        false,
        label,
        Ok("variables:\n  TAG: run\n".into()),
    );
    files.insert(x, true, label, Ok("variables:\n  TAG: nested\n".into()));
    let e = evaluate(&files, &inputs());
    let used: Vec<_> = (e.project.uses.iter())
        .filter_map(|u| u.value.as_ref().ok().map(|c| c.text()))
        .collect();
    assert_eq!(used, ["app:nested"]);
}

#[test]
fn followed_sites_external_ids() {
    // A use in a followed file sits on the external id and names the label
    // and the line (VD42, VD62).
    let lib = "variables:\n  VER: \"2\"\nlint:\n  image: lint:$VER\n";
    let base = app(PROJECT);
    let files = followed(&base, &[("build.yml", lib)]);
    let e = evaluate(&files, &inputs());
    let at: Vec<_> = e
        .project
        .uses
        .iter()
        .filter(|u| u.at.file.is_external())
        .collect();
    assert_eq!(at.len(), 1, "one use in the followed file");
    assert_eq!(
        files.file(at[0].at.file).unwrap().display,
        "teama/ci-lib:build.yml"
    );
    assert_eq!(at[0].at.line, 3);
    assert_eq!(
        at[0].value.as_ref().map(|c| c.text()).ok().as_deref(),
        Some("lint:2")
    );
}

#[test]
fn followed_nested_merged_before_includer() {
    // A followed file's `local:` include is a file of its project and ref,
    // merged before the file's own configuration (D445); a cycle through
    // followed files is recorded, not walked.
    let main = format!("include:\n{PROJECT}build:\n  image: app:$TAG\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &main);
    let outer = "include:\n  - local: ci/vars.yml\nvariables:\n  TAG: outer\n";
    let inner = "include:\n  - local: build.yml\nvariables:\n  TAG: inner\nother: {}\n";
    let used = |files: &dyn ProjectFiles| {
        let e = evaluate(files, &inputs());
        let all = e.project.uses.iter();
        all.filter_map(|u| u.value.as_ref().ok().map(|c| c.text()))
            .collect::<Vec<_>>()
    };
    // Not read: the pipeline is skipped.
    let files = followed(&base, &[("build.yml", outer)]);
    assert!(used(&files).is_empty());
    // Read: the includer's own TAG wins; the cycle back to build.yml is
    // recorded as the skip reason of the pipeline's uses.
    let files = followed(&base, &[("build.yml", outer), ("ci/vars.yml", inner)]);
    let rows = rows(&files, &inputs());
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(
        rows[0].contains("include teama/ci-lib:build.yml"),
        "{rows:?}"
    );
    // Without the cycle the nested file is merged first.
    let inner = "variables:\n  TAG: inner\nother: {}\n";
    let files = followed(&base, &[("build.yml", outer), ("ci/vars.yml", inner)]);
    assert_eq!(used(&files), ["app:outer"]);
}

// --- nested includes of followed files (T19) ---

/// The host of the followed files that are not the run's server.
const OTHER: &str = "git.other.example";

fn at(host: &str, project: &str, git_ref: Option<&str>, file: &str) -> External {
    External::Project {
        host: host.into(),
        project: project.into(),
        git_ref: git_ref.map(Into::into),
        file: file.into(),
    }
}

/// The nested wants of one followed file read as `origin` with `text`.
fn nested(origin: External, text: &str) -> (FileId, Vec<Want>) {
    let base = MemFiles::new().run(".gitlab-ci.yml", "job: {}\n");
    let mut files = Followed::new(&base);
    let id = files.insert(origin, false, "lib:file.yml", Ok(text.into()));
    (
        id,
        GitlabCi.externals(&files, &env(), Scope::Followed(&[id])),
    )
}

#[test]
fn nested_local_same_project_ref() {
    // D445: `local:` of a followed file is a file of its project and ref.
    let text = "include:\n  - local: ci/a.yml\n  - local: /b/./c.yml\n";
    let (id, wants) = nested(project("build.yml", Some("v2")), text);
    let on = |file: &str| vec![at(SERVER, "teama/ci-lib", Some("v2"), file)];
    assert_eq!(
        alts(&wants),
        [
            ("teama/ci-lib@v2:ci/a.yml".to_string(), on("ci/a.yml")),
            ("teama/ci-lib@v2:b/c.yml".to_string(), on("b/c.yml")),
        ]
    );
    assert!(wants.iter().all(|w| w.in_followed_file && w.pos.0 == id));
    // A ref-less file (HEAD) stays ref-less.
    let (_, wants) = nested(project("build.yml", None), "include: ci/a.yml\n");
    assert_eq!(wants[0].alternatives, [project("ci/a.yml", None)]);
}

#[test]
fn nested_project_uses_file_host() {
    // S6: a nested address is asked of the host of the file that names it,
    // never of the run's server.
    let text = "include:\n  - project: g/other\n    ref: main\n    file: x.yml\n";
    let (_, wants) = nested(at(OTHER, "g/lib", Some("v1"), "build.yml"), text);
    assert_eq!(
        alts(&wants),
        [(
            "g/other@main:x.yml".to_string(),
            vec![at(OTHER, "g/other", Some("main"), "x.yml")]
        )]
    );
    // A component of the file's own host is read there.
    let text = format!("include:\n  - component: {OTHER}/g/p/c@1.0.0\n");
    let (_, wants) = nested(at(OTHER, "g/lib", None, "build.yml"), &text);
    let on = |f: &str| at(OTHER, "g/p", Some("1.0.0"), f);
    assert_eq!(
        wants[0].alternatives,
        [on("templates/c.yml"), on("templates/c/template.yml")]
    );
}

#[test]
fn nested_component_other_host_refused() {
    let text = format!("include:\n  - component: {SERVER}/g/p/c@1.0.0\n");
    let (_, wants) = nested(at(OTHER, "g/lib", None, "build.yml"), &text);
    assert_eq!(wants[0].alternatives, unreadable(OTHER_HOST));
    // `remote:` and `template:` are never followed, nested or not.
    let text = "include:\n  - remote: https://example.com/x.yml\n  - template: A.yml\n";
    let (_, wants) = nested(project("build.yml", None), text);
    let not_followed = vec![External::Refused(Refusal::NotFollowed)];
    assert_eq!(wants.len(), 2);
    assert!(wants.iter().all(|w| w.alternatives == not_followed));
}

#[test]
fn nested_local_pattern_refused() {
    // D513: a path with a wildcard or a variable is not read.
    let text = "include:\n  - local: '*.yml'\n  - local: $DIR/a.yml\n  - local: 'ci/**/*.yml'\n    rules:\n      - if: $X\n";
    let (_, wants) = nested(project("build.yml", None), text);
    assert_eq!(wants.len(), 3);
    assert!(wants.iter().all(|w| w.alternatives == unreadable(PATTERN)));
}

#[test]
fn nested_scope_parses_only_given_ids() {
    // Only the files `Scope::Followed` names are read, each once; a run
    // file, an unknown id and a file that was not read are skipped.
    let base = MemFiles::new().run(".gitlab-ci.yml", "include: local.yml\n");
    let mut files = Followed::new(&base);
    let text = |file: &str| format!("include:\n  - local: {file}\n");
    let a = files.insert(project("a.yml", None), false, "a", Ok(text("x.yml").into()));
    let b = files.insert(project("b.yml", None), false, "b", Ok(text("y.yml").into()));
    let c = files.insert(project("c.yml", None), false, "c", Err("not read".into()));
    let run = base.run_files()[0].id;
    let ask = |ids: &[FileId]| {
        let wants = GitlabCi.externals(&files, &env(), Scope::Followed(ids));
        wants.iter().map(|w| w.label.clone()).collect::<Vec<_>>()
    };
    assert_eq!(ask(&[a]), ["teama/ci-lib:x.yml"]);
    assert_eq!(
        ask(&[b, a, a]),
        ["teama/ci-lib:x.yml", "teama/ci-lib:y.yml"]
    );
    assert!(ask(&[c, run, FileId(FileId::EXTERNAL_BASE + 9)]).is_empty());
    assert!(ask(&[]).is_empty());
}

// --- node budget and YAML errors (T20) ---

/// A YAML alias DAG of `depth` levels: `.l<k>` is `{a: *l<k-1>, b: *l<k-1>}`.
fn alias_bomb(depth: usize) -> String {
    let mut text = String::from(".l0: &l0\n  leaf: 1\n");
    for k in 1..=depth {
        let prev = k - 1;
        text += &format!(".l{k}: &l{k}\n  a: *l{prev}\n  b: *l{prev}\n");
    }
    text
}

#[test]
fn external_ok_alias_bomb_too_large() {
    // D460, VD54: the nodes after alias and merge-key expansion are counted,
    // not the bytes: 25 lines expand to 2^20 nodes.
    assert_eq!(external_ok(&alias_bomb(20)), Err("too large".into()));
    // A merge key reads its anchor as an alias does.
    let text = format!("{}job:\n  <<: *l20\n", alias_bomb(20));
    assert_eq!(external_ok(&text), Err("too large".into()));
    // More than 1 MiB of text, whatever it holds.
    let big = format!("# {}\njob: {{}}\n", "x".repeat(1 << 20));
    assert_eq!(external_ok(&big), Err("too large".into()));
}

#[test]
fn external_ok_small_file() {
    // Guard: a pipeline file, an alias and a merge key are fine.
    let text = "include: local.yml\n.base: &base\n  image: a:1\nbuild:\n  <<: *base\n  script:\n    - echo hi\n";
    assert_eq!(external_ok(text), Ok(()));
    assert_eq!(external_ok(&alias_bomb(10)), Ok(()));
    assert_eq!(external_ok(""), Ok(()));
}

#[test]
fn external_ok_yaml_error_value_free() {
    // D510, VD62: the error names the line and the keys above it, never the
    // parser's message (it may quote the text) nor the line's own text.
    let text = "build:\n  variables:\n    T: glpat-secret:: z: w\n  other: 1\n";
    let err = external_ok(text).unwrap_err();
    assert_eq!(err, "invalid YAML at line 3, under build.variables");
    assert!(!err.contains("glpat-secret"), "{err}");
    // A sequence item's own keys are no ancestors; a top-level error has no path.
    let text = "a:\n  - x: 1\n    y: glpat-secret:: z: w\n";
    assert_eq!(
        external_ok(text),
        Err("invalid YAML at line 3, under a".into())
    );
    let text = "a: 1\nglpat-secret:: z: w\n";
    assert_eq!(external_ok(text), Err("invalid YAML at line 2".into()));
}

// --- values never quoted from followed files (T21) ---

#[test]
fn parse_use_error_no_followed_value() {
    // S28 variant, VD62: the composed reference holds followed text and does
    // not parse; the skip never carries that text.
    let main = format!("include:\n{PROJECT}build:\n  image: evil.example.com/x:$T-1\n");
    let base = MemFiles::new().run(".gitlab-ci.yml", &main);
    let files = followed(
        &base,
        &[("build.yml", "variables:\n  T: \"glpat-secret::\"\n")],
    );
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let p = GitlabCi.project(&files, &env(), &sel).expect("a model");
    let [u] = &p.uses[..] else { panic!("one use") };
    let text = u.value.as_ref().expect("composed").text();
    assert!(text.contains("glpat-secret::"), "premise: {text}");
    let err = GitlabCi.parse_use(u, &text, &env()).unwrap_err();
    assert!(!err.text.contains("glpat-secret"), "{}", err.text);
    // A run file's use keeps BA's text.
    let text = "variables:\n  T: \"x::\"\nbuild:\n  image: evil.example.com/x:$T-1\n";
    let run = MemFiles::new().run(".gitlab-ci.yml", text);
    let p = GitlabCi.project(&run, &env(), &sel).expect("a model");
    let text = p.uses[0].value.as_ref().expect("composed").text();
    let err = GitlabCi.parse_use(&p.uses[0], &text, &env()).unwrap_err();
    assert_eq!(err.text, "unparseable reference");
}

#[test]
fn followed_yaml_error_names_label_line() {
    // Defensive (`external_ok` rejects such a file first): a followed file
    // whose syntax error reaches the loader is named by label, line and key
    // path, never by the parser's message or the line.
    let lib = "lint:\n  variables:\n    T: glpat-secret:: z: w\n";
    let base = app(PROJECT);
    let files = followed(&base, &[("build.yml", lib)]);
    let why = "include teama/ci-lib:build.yml cannot be followed (invalid YAML at line 3, under lint.variables)";
    assert_eq!(rows(&files, &inputs()), [skipped(7, why)]);
    // A run file's include keeps BA's text: the parser's message.
    let base = app("  - local: bad.yml\n").repo("bad.yml", "a: [\n");
    let rows = rows(&base, &inputs());
    assert!(
        rows[0].contains("include bad.yml cannot be followed (invalid YAML: "),
        "{rows:?}"
    );
}

// --- followed text in model reasons (T30.H1, T29.H3; D550) ---

/// The include of `teama/ci-lib:vars.yml`.
const VARS: &str = "  - project: teama/ci-lib\n    file: vars.yml\n";

/// The rows of `run` with `teama/ci-lib:vars.yml` followed as `vars`.
fn vars_rows(run: &str, vars: &str) -> Vec<String> {
    let base = MemFiles::new().run(".gitlab-ci.yml", run);
    let files = followed(&base, &[("vars.yml", vars)]);
    rows(&files, &inputs())
}

#[test]
fn followed_model_reasons_value_free() {
    // VD62 (S7): a reason the model builds from a followed node names the
    // label, the line and the kind of problem, never the followed text.
    let run = format!("include:\n{VARS}app:\n  image: evil.example.com/x:$T-1\n");
    let at = "teama/ci-lib:vars.yml:2";
    let at3 = "teama/ci-lib:vars.yml:3";
    let cases = [
        // `${…}` and `$[[ … ]]` forms the lexer does not model.
        (
            "variables:\n  T: \"${glpat-secret::x:-y}\"\n",
            format!("unsupported expansion at {at}"),
        ),
        (
            "variables:\n  T: \"a$[[ glpat-secret:: ]]\"\n",
            format!("$[[ ]] interpolation at {at} (step 2)"),
        ),
        // `!reference` not followed by a sequence, and a missing target.
        (
            "variables:\n  T: !reference glpat-secret\n",
            format!("!reference at {at} is not valid"),
        ),
        (
            "variables:\n  T: !reference [.glpat-secret::, k]\n",
            format!("!reference at {at} not found"),
        ),
        // A plain scalar GitLab reads as another type (row 33).
        (
            "variables:\n  T: 0123\n",
            format!("unquoted value at {at} is read by GitLab as another text (quote it)"),
        ),
        (
            "variables:\n  T:\n    value: 0123\n",
            format!("unquoted value at {at3} is read by GitLab as another text (quote it)"),
        ),
        // An `extends:` base that is not defined.
        (
            ".tmpl:\n  extends: .glpat-secret\n",
            format!("extends: entry at {at} is not defined"),
        ),
        // A name no CI file defines, used only in the followed file (D562).
        (
            "variables:\n  T: \"$glpat_secret\"\n",
            format!(
                "the variable at {at} is not defined in the CI files (a settings, group, \
                 instance or run-time variable)"
            ),
        ),
    ];
    for (vars, why) in cases {
        let rows = vars_rows(&run, vars);
        let all = rows.join("\n");
        assert!(
            !all.contains("glpat") && !all.contains("0123"),
            "{vars}: {all}"
        );
        assert!(
            rows.iter().any(|r| r.ends_with(&why)),
            "{vars}: want {why}\n{all}"
        );
    }
    // A run file keeps BA's texts (OPT0).
    let run_texts = [
        ("T: \"${X::x:-y}\"", "unsupported expansion ${X::x:-y}"),
        ("T: \"a$[[ X ]]\"", "$[[ X ]] interpolation (step 2)"),
        ("T: !reference x", "!reference: x is not valid"),
        ("T: !reference [.x, k]", "!reference: [.x, k] not found"),
        (
            "T: 0123",
            "unquoted 0123 is read by GitLab as 83 (quote it)",
        ),
    ];
    for (def, why) in run_texts {
        let text = format!("variables:\n  {def}\napp:\n  image: evil.example.com/x:$T-1\n");
        let rows = rows(&MemFiles::new().run(".gitlab-ci.yml", &text), &inputs());
        assert!(rows.iter().any(|r| r.ends_with(why)), "{def}: {rows:?}");
    }
    let text = ".tmpl:\n  extends: .nope\napp:\n  image: evil.example.com/x:$T-1\n";
    let rows = rows(&MemFiles::new().run(".gitlab-ci.yml", text), &inputs());
    assert!(
        rows.iter()
            .any(|r| r.ends_with("extends: .nope is not defined")),
        "{rows:?}"
    );
}

#[test]
fn followed_include_ref_typed_value_free() {
    // VD62: the typed `ref:` of a nested include in a followed file (a use
    // sited there) names the label and line, not the ref.
    let vars = "include:\n  - project: $CI_SERVER_FQDN/p\n    ref: 1.20\n    file: a.yml\n";
    let got = vars_rows(&format!("include:\n{VARS}"), vars);
    let why = "the ref at teama/ci-lib:vars.yml:3 is read by GitLab as another text; quote it";
    assert!(got.iter().any(|r| r.ends_with(why)), "{got:?}");
    // A run file keeps BA's text.
    let rows = rows(&MemFiles::new().run(".gitlab-ci.yml", vars), &inputs());
    let why = "the ref 1.20 is read by GitLab as 1.2; quote it";
    assert!(rows.iter().any(|r| r.ends_with(why)), "{rows:?}");
}

#[test]
fn followed_trigger_description_value_free() {
    // VD62 rev. 5: an occurrence description of a trigger job in a followed
    // file names neither its child path nor its downstream project.
    let main = "include:\n  - project: teama/ci-lib\n    file: build.yml\nvariables:\n  TAG: \"1\"\nbuild:\n  image: registry.example.com/x:$TAG\n";
    let base = MemFiles::new().run(".gitlab-ci.yml", main);
    let cases = [
        (
            "bridge:\n  trigger:\n    project: glpat-secret/x\n",
            "forwarded to a downstream project (not followed in this version)",
        ),
        (
            "bridge:\n  trigger:\n    include: glpat-secret.yml\n",
            "forwarded to a child pipeline, which cannot be read",
        ),
    ];
    for (lib, what) in cases {
        let files = followed(&base, &[("build.yml", lib)]);
        let why = format!("$TAG is also used at teama/ci-lib:build.yml:3 ({what})");
        assert_eq!(
            reasons(&files),
            [(".gitlab-ci.yml:5".to_string(), vec![why])]
        );
    }
    // A run file keeps BA's description.
    let text = "variables:\n  TAG: \"1\"\nbuild:\n  image: registry.example.com/x:$TAG\nbridge:\n  trigger:\n    project: g/x\n";
    let run = MemFiles::new().run(".gitlab-ci.yml", text);
    let why = "$TAG is also used at .gitlab-ci.yml:7 (forwarded to downstream g/x (not followed in this version))";
    assert_eq!(
        reasons(&run),
        [(".gitlab-ci.yml:2".to_string(), vec![why.to_string()])]
    );
}

#[test]
fn nested_component_host_normalised() {
    // Review L4 (D554; VD59): the nested component's host is compared in
    // `host_key` form, so a case or `:443` variant of the file's own host is
    // read there, on the file's host; another host stays refused.
    let on = |f: &str| at(OTHER, "g/p", Some("1.0.0"), f);
    for host in ["Git.Other.Example", "git.other.example:443"] {
        let text = format!("include:\n  - component: {host}/g/p/c@1.0.0\n");
        let (_, wants) = nested(at(OTHER, "g/lib", None, "build.yml"), &text);
        assert_eq!(
            wants[0].alternatives,
            [on("templates/c.yml"), on("templates/c/template.yml")],
            "{host}"
        );
    }
    let text = "include:\n  - component: git.other.example:8443/g/p/c@1.0.0\n";
    let (_, wants) = nested(at(OTHER, "g/lib", None, "build.yml"), text);
    assert_eq!(wants[0].alternatives, unreadable(OTHER_HOST));
}

#[test]
fn wants_ref_variable_refused() {
    // Review L1: a `ref:` holding `$` makes the address not literal,
    // like a `$` in `project:` or `file:`.
    let entry = "  - project: teama/ci-lib\n    ref: $REF\n    file: build.yml\n";
    let wants = wants_of(&app(entry));
    assert_eq!(wants.len(), 1);
    let [External::Refused(Refusal::Unreadable(why))] = &wants[0].alternatives[..] else {
        panic!("{:?}", wants[0].alternatives)
    };
    assert!(why.contains("not literal"), "{why}");
}

#[test]
fn vd55_per_project_superset() {
    // Review M4 (D552): VD55 is computed over the project's run files, so a
    // project fetches every pipeline's includes once any pipeline meets it:
    // never fewer reads than per pipeline (no reader is missed).
    let quiet = "include:\n  - project: teama/ci-lib\n    file: a.yml\nbuild:\n  image: alpine:3\n";
    let dollar = "include:\n  - project: teama/ci-lib\n    file: b.yml\nlint:\n  image: app:$TAG\n";
    let labels = |files: &MemFiles| -> Vec<String> {
        wants_of(files).iter().map(|w| w.label.clone()).collect()
    };
    // Each pipeline alone: the quiet one wants nothing (S39), the other one.
    let alone = MemFiles::new().run(".gitlab-ci.yml", quiet);
    assert_eq!(labels(&alone), Vec::<String>::new());
    let alone = MemFiles::new().run(".gitlab-ci.yml", dollar);
    assert_eq!(labels(&alone), ["teama/ci-lib:b.yml"]);
    // Both in one project: the quiet pipeline's include is wanted too.
    let both = MemFiles::new()
        .run(".gitlab-ci.yml", quiet)
        .run("ci/other.yml", dollar);
    assert_eq!(labels(&both), ["teama/ci-lib:a.yml", "teama/ci-lib:b.yml"]);
    // A child pipeline with neither: wanted when its parent defines a name
    // the trigger forwards (VD55's downstream clause, S45).
    let parent = "variables:\n  X: x\nbridge:\n  trigger:\n    include: child.yml\n";
    let child = "include:\n  - project: teama/ci-lib\n    file: c.yml\nbuild:\n  image: alpine:3\n";
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", parent)
        .run("child.yml", child);
    assert_eq!(labels(&files), ["teama/ci-lib:c.yml"]);
}

/// V1e1a.T46b (D567): a usable followed file takes its paths' bytes from
/// the project's path budget. T46f (D571): past what is left it is `too
/// large` and its walk, cut there, took all of it; an invalid one takes at
/// least its size.
#[test]
fn external_ok_takes_from_shared_paths() {
    let text = "job:\n  script: [a, b]\n";
    let mut left = pin_core::yaml::MAX_PATH_BYTES;
    assert_eq!(GitlabCi.external_ok(text, &mut left), Ok(()));
    let one = pin_core::yaml::MAX_PATH_BYTES - left;
    assert!(one > 0);
    let mut left = one - 1;
    assert_eq!(
        GitlabCi.external_ok(text, &mut left),
        Err("too large".into())
    );
    assert_eq!(left, 0);
    let mut left = one;
    assert!(GitlabCi.external_ok("a: [\n", &mut left).is_err());
    assert_eq!(left, one - "a: [\n".len());
    let mut left = one;
    assert_eq!(GitlabCi.external_ok(text, &mut left), Ok(()));
    assert_eq!(left, 0);
}

/// Five levels of ten aliases each: a small tree whose expansion holds
/// about 10^6 nodes, past `FOLLOWED_NODES`.
fn laughs() -> String {
    let mut text = "l0: &l0 [1, 1, 1, 1, 1, 1, 1, 1, 1, 1]\n".to_string();
    for k in 1..6 {
        let items = vec![format!("*l{}", k - 1); 10].join(", ");
        text.push_str(&format!("l{k}: &l{k} [{items}]\n"));
    }
    text
}

/// V1e1a.T46i (review M1, D574): a followed file whose tab retries end in a
/// YAML error pays every walk they repeated, bounded by what is left in
/// total: with ten walks' worth left, 41 walks spend it, and the next file
/// is `too large` at once (before: each walk bounded alone, only the size
/// taken).
#[test]
fn external_ok_tab_retries_pay() {
    let deep = format!(
        "v: {}{}1{}\n",
        "[".repeat(8),
        "1,".repeat(999),
        "]".repeat(8)
    );
    let mut left = pin_core::yaml::MAX_PATH_BYTES;
    GitlabCi.external_ok(&deep, &mut left).unwrap();
    let one = pin_core::yaml::MAX_PATH_BYTES - left;
    let tabs: String = (0..40).map(|i| format!("k{i}:\tx\n")).collect();
    let hostile = format!("{deep}{tabs}]\n");
    let mut left = 10 * one;
    let too_large = Err("too large".into());
    assert_eq!(GitlabCi.external_ok(&hostile, &mut left), too_large);
    assert_eq!(left, 0);
    assert_eq!(GitlabCi.external_ok(&deep, &mut left), too_large);
}

/// V1e1a.T46f (spot check F2, D571): a followed file refused after its walk
/// (here the node cap after alias expansion) still takes what its paths
/// hold, so N such files cost one budget of walking, not N: once the
/// budget is spent, the next file's walk is cut at its first path and it
/// is `too large` at once (before: nothing taken, every file walked whole).
#[test]
fn external_ok_refused_files_pay() {
    let bomb = laughs();
    let mut left = pin_core::yaml::MAX_PATH_BYTES;
    assert_eq!(
        GitlabCi.external_ok(&bomb, &mut left),
        Err("too large".into())
    );
    let one = pin_core::yaml::MAX_PATH_BYTES - left;
    assert!(one > 0, "a refused walk takes what it built");
    let mut left = 2 * one + one / 2;
    for want in [one / 2 + one, one / 2, 0, 0] {
        assert_eq!(
            GitlabCi.external_ok(&bomb, &mut left),
            Err("too large".into())
        );
        assert_eq!(left, want);
    }
}

// --- `Failed.as_seen`, case E (V1e-1c T5; D487, D610; V §5.2, §5.4 step 4a) ---

/// `inputs()` with case E on (`unseen_include`, D610).
fn e_on() -> Inputs {
    Inputs {
        unseen_include: true,
        ..inputs()
    }
}

/// The text of `as_seen` of every failed use of `files`' model, in project
/// order (`None`: the use has none).
fn as_seen_of(files: &dyn ProjectFiles, inputs: &Inputs) -> Vec<Option<String>> {
    let e = evaluate(files, inputs);
    let failed = e.project.uses.iter().filter_map(|u| u.value.as_ref().err());
    failed
        .map(|f| f.as_seen.as_ref().map(pin_core::origin::Composed::text))
        .collect()
}

/// A run file: `head` (the `include:` entries and settings), `TAG`'s
/// definition and the `build` job reading `app:$TAG`.
fn shaped(head: &str, tag: &str, job: &str) -> MemFiles {
    let text = format!("{head}variables:\n  TAG: {tag}\nbuild:\n{job}  image: app:$TAG\n");
    MemFiles::new().run(".gitlab-ci.yml", &text)
}

/// A followed `build.yml` whose key paths exceed the shared budget: depth
/// 200, 100 000 values (D567; an alias DAG is one node per alias).
fn too_large() -> String {
    let open = "k: {".repeat(199);
    format!("{open}k: [{}]{}", "1,".repeat(100_000), "}".repeat(199))
}

#[test]
fn as_seen_set_for_unread_external_only() {
    let some = |got: Vec<Option<String>>, row: &str| {
        assert_eq!(got, [Some("app:1".to_owned())], "{row}");
    };
    let none = |got: Vec<Option<String>>, row: &str| assert_eq!(got, [None], "{row}");
    let unread = "include:\n  - project: teama/ci-lib\n    file: build.yml\n";
    let pipe = "include:\n  - template: Security/SAST.gitlab-ci.yml\n";
    // The reasons the plugin sets it for (rows 43b, 43c, 63, 82).
    some(as_seen_of(&shaped(unread, "\"1\"", ""), &e_on()), "unread");
    let off = Inputs {
        follow: false,
        ..e_on()
    };
    some(
        as_seen_of(&shaped(unread, "\"1\"", ""), &off),
        "follow = false",
    );
    some(as_seen_of(&shaped(pipe, "\"1\"", ""), &e_on()), "template");
    let base = shaped(unread, "\"1\"", "");
    let mut files = Followed::new(&base);
    let (e, label) = (project("build.yml", None), "teama/ci-lib:build.yml");
    files.insert(e, false, label, Ok(too_large().into()));
    some(as_seen_of(&files, &e_on()), "too large");
    // What it is never set for (S61: E never joins).
    let local = "include:\n  - local: nope.yml\n";
    none(as_seen_of(&shaped(local, "\"1\"", ""), &e_on()), "local");
    let both = format!("{unread}{}", &local["include:\n".len()..]);
    none(
        as_seen_of(&shaped(&both, "\"1\"", ""), &e_on()),
        "local too",
    );
    let broken = "  extends: .nowhere\n";
    none(
        as_seen_of(&shaped(unread, "\"1\"", broken), &e_on()),
        "extends",
    );
    let matrix = "  parallel:\n    matrix:\n      - TAG: [a, b]\n";
    none(
        as_seen_of(&shaped(unread, "\"1\"", matrix), &e_on()),
        "matrix",
    );
    let rules = "  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n";
    none(
        as_seen_of(&shaped(unread, "\"1\"", rules), &e_on()),
        "rules",
    );
    let text = format!(
        "{unread}  - local: cond.yml\n    rules:\n      - if: $X\nbuild:\n  image: app:$TAG\n"
    );
    let files = MemFiles::new().run(".gitlab-ci.yml", &text);
    let files = files.repo("cond.yml", "variables:\n  TAG: \"1\"\n");
    none(as_seen_of(&files, &e_on()), "frozen (conditional include)");
    let escapes = "\"a\\x62\"";
    none(as_seen_of(&shaped(unread, escapes, ""), &e_on()), "escapes");
    // A computed tail: `$CI_REGISTRY_IMAGE` ends the reference.
    let text = format!("{unread}build:\n  image: $CI_REGISTRY_IMAGE\n");
    let computed = Computed::new()
        .with("CI_SERVER_FQDN", Ok(SERVER.into()))
        .with("CI_REGISTRY_IMAGE", Ok("r.example.com/g/p".into()));
    let with = Inputs {
        unseen_include: true,
        ..Inputs::new(computed)
    };
    let files = MemFiles::new().run(".gitlab-ci.yml", &text);
    none(as_seen_of(&files, &with), "computed tail");
    // Every row again with E off: none (D610).
    let rows = [
        shaped(unread, "\"1\"", ""),
        shaped(pipe, "\"1\"", ""),
        shaped(local, "\"1\"", ""),
    ];
    for files in &rows {
        none(as_seen_of(files, &inputs()), "E off");
    }
    let follow_off = Inputs {
        follow: false,
        ..inputs()
    };
    none(as_seen_of(&rows[0], &follow_off), "E off, follow = false");
}

/// The text bytes `wants` hold: labels, addresses and refusals.
fn held(wants: &[Want]) -> usize {
    let one = |e: &External| match e {
        External::Project {
            host,
            project,
            git_ref,
            file,
        } => host.len() + project.len() + git_ref.as_ref().map_or(0, String::len) + file.len(),
        External::Refused(Refusal::Unreadable(why)) => why.len(),
        External::Refused(Refusal::NotFollowed) => 0,
    };
    (wants.iter())
        .map(|w| w.label.len() + w.alternatives.iter().map(one).sum::<usize>())
        .sum()
}

const TOO_LONG: &str = "its address is too long";

#[test]
fn externals_long_address_refused() {
    // Security review 1, M3 (D698): one long text aliased into every include
    // is not copied per include, in a run file and in a followed one.
    let entries = |entry: &str| -> String { (0..150).map(|_| format!("  - {entry}\n")).collect() };
    let long = "r".repeat(500 * 1024);
    for (entry, refused) in [
        ("{project: x/y, ref: *r, file: f.yml}", true),
        ("{project: x/y, file: *r}", true),
        ("{project: x/y, file: [a.yml, *r]}", true),
        ("{project: *r, file: f.yml}", true),
        ("{component: *r}", true),
        ("{remote: *r}", false),
        ("{template: *r}", false),
    ] {
        let text = format!(".r: &r \"{long}\"\ninclude:\n{}", entries(entry));
        let run = wants_of(&MemFiles::new().run(
            ".gitlab-ci.yml",
            &format!("{text}variables:\n  TAG: \"1\"\n"),
        ));
        let (_, followed) = nested(project("build.yml", None), &text);
        for wants in [run, followed] {
            assert!(wants.len() >= 150, "{entry}: {}", wants.len());
            assert!(held(&wants) < 1 << 20, "{entry}: {} bytes", held(&wants));
            let last = &wants[wants.len() - 1].alternatives;
            assert_eq!(*last == unreadable(TOO_LONG), refused, "{entry}: {last:?}");
        }
    }
    // A nested `local:` is an address, too.
    let text = format!(".r: &r \"{long}\"\ninclude:\n{}", entries("{local: *r}"));
    let (_, wants) = nested(project("build.yml", None), &text);
    assert!(held(&wants) < 1 << 20, "{} bytes", held(&wants));
    assert_eq!(wants[149].alternatives, unreadable(TOO_LONG));
}

#[test]
fn externals_alias_list_bounded() {
    // Security review 2, F2 (D701): one name aliased into a long list takes
    // no memory per alias, in one followed file and in several of a round.
    let text = |i: usize| {
        let name = "f".repeat(1020);
        let list = "*f,".repeat(90_000);
        format!("# {i}\n.f: &f \"{name}\"\ninclude:\n  project: x/y\n  file: [{list}]\n")
    };
    let base = MemFiles::new().run(".gitlab-ci.yml", "job: {}\n");
    for n in [1, 4] {
        let mut files = Followed::new(&base);
        let mut ids = Vec::new();
        for i in 0..n {
            let file = project(&format!("b{i}.yml"), None);
            ids.push(files.insert(file, false, "b", Ok(text(i).into())));
        }
        let wants = GitlabCi.externals(&files, &env(), Scope::Followed(&ids));
        assert!(held(&wants) < n << 20, "{n}: {} bytes", held(&wants));
        for id in ids {
            // More than the phase decides, so that it says that some are cut.
            let of = wants.iter().filter(|w| w.pos.0 == id).count();
            assert_eq!(of, 152, "{n}");
        }
    }
}

#[test]
fn externals_followed_list_cut() {
    // D701: of a followed file the first 152 includes that stand for a read,
    // whatever list holds them: the phase counts them, and must see that there
    // are more than it decides. Of a run file all.
    let names: Vec<_> = (0..200).map(|i| format!("f{i:03}.yml")).collect();
    let list = names.join(", ");
    let (head, tail) = (names[..100].join(", "), names[100..].join(", "));
    for text in [
        format!("include: {{project: a/b, file: [{list}]}}\n"),
        format!(
            "include: [{{project: a/b, file: [{head}]}}, null, {{project: a/b, file: [{tail}]}}]\n"
        ),
        // Entries of no valid form are no includes.
        format!("include: [{{}}, {{ref: x}}, {{project: a/b, file: [{list}]}}]\n"),
    ] {
        let labels = |wants: Vec<Want>| -> Vec<_> {
            let all = wants.into_iter();
            all.map(|w| w.label.replace("a/b:", "")).collect()
        };
        let run = format!("{text}variables:\n  TAG: \"1\"\n");
        let run = wants_of(&MemFiles::new().run(".gitlab-ci.yml", &run));
        assert_eq!(labels(run), names, "{text}");
        let (_, followed) = nested(project("build.yml", None), &text);
        assert_eq!(labels(followed), names[..152], "{text}");
    }
}

#[test]
fn externals_address_limits() {
    // D698: a host, project or ref of 255 bytes and a file of 1024 are read,
    // one byte more is refused; the label of a refused one is cut.
    let entry = |project: usize, git_ref: usize, file: usize| {
        let n = |n: usize| "n".repeat(n);
        let (p, r, f) = (n(project), n(git_ref), n(file));
        wants_of(&app(&format!(
            "  - project: {p}\n    ref: {r}\n    file: {f}\n"
        )))
        .remove(0)
    };
    let max = entry(255, 255, 1024);
    assert!(
        matches!(&max.alternatives[..], [External::Project { file, .. }] if file.len() == 1024),
        "{:?}",
        max.alternatives
    );
    assert_eq!(max.label.len(), 255 + 1 + 255 + 1 + 1024);
    for (p, r, f) in [(256, 9, 9), (9, 256, 9), (9, 9, 1025)] {
        let w = entry(p, r, f);
        assert_eq!(w.alternatives, unreadable(TOO_LONG), "{p} {r} {f}");
        assert!(w.label.ends_with('…') && w.label.len() < 700, "{}", w.label);
    }
    // A component: its version is a ref.
    let component = |n: usize| {
        let v = "1".repeat(n);
        let files = app(&format!("  - component: {SERVER}/g/p/c@{v}\n"));
        wants_of(&files).remove(0).alternatives
    };
    assert_ne!(component(255), unreadable(TOO_LONG));
    assert_eq!(component(256), unreadable(TOO_LONG));
}

#[test]
fn long_local_include_is_the_reason() {
    // D698: a run file's own `local:` over the limit names no file; the
    // reason says so whatever the switches, with the path cut.
    let entry = format!("  - local: {}.yml\n", "n".repeat(2000));
    let files = app(&entry);
    assert_eq!(wants_of(&files), []);
    for follow in [true, false] {
        let mut inputs = inputs();
        inputs.follow = follow;
        let got = rows(&files, &inputs);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains(&format!("({TOO_LONG})")), "{got:?}");
    }
}

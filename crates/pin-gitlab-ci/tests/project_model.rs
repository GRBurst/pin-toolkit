//! The project model through the plugin (V §5.3, §5.4 step 2; D373): the claim
//! join over the fixture corpus (T39b) and the model-level acceptance of
//! V1d-1 (T40-T42).

use std::path::Path;

use pin_core::files::{MemFiles, ProjectFiles};
use pin_core::git::Remote;
use pin_core::origin::{Class, Project, Use};
use pin_core::plugin::{ImagePaths, KindSet, Plugin, ProjectEnv, Selection};
use pin_core::report::ReasonClass;
use pin_core::share::{Group, Reach, Scene, Seen, check, groups};
use pin_gitlab_ci::discover::{PinTarget, discover_with};
use pin_gitlab_ci::pipeline::{Inputs, evaluate};
use pin_gitlab_ci::{GitlabCi, KINDS};

/// §G.1's `facts()` as a `ProjectEnv`: origin `gitlab.example.com/Group/Proj`,
/// an explicit primary host, a registry image.
fn env() -> ProjectEnv {
    ProjectEnv {
        gitlab_primary: "gitlab.example.com".to_string(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".to_string()],
        origin: Some(Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "Group/Proj".into(),
        }),
        registry_image: Some(Ok("registry.example.com/group/proj".to_string())),
        ..ProjectEnv::default()
    }
}

fn selection(image_paths: &ImagePaths) -> Selection {
    Selection {
        image_paths: image_paths.clone(),
        ..Selection::from(KindSet::defaults(&KINDS))
    }
}

fn model(files: &MemFiles, image_paths: &ImagePaths) -> Project<PinTarget> {
    let p = GitlabCi.project(files, &env(), &selection(image_paths));
    p.expect("gitlab-ci has a project model")
}

#[test]
fn project_is_some() {
    let files = MemFiles::new().run(".gitlab-ci.yml", "job:\n  image: $I\n");
    assert_eq!(model(&files, &ImagePaths::default()).uses.len(), 1);
}

#[test]
fn orphans_passed_through() {
    let files = MemFiles::new()
        .run(".gitlab-ci.yml", "main:\n  script: [x]\n")
        .run(
            "templates/go.yml",
            "include: templates/vars.yml\ngo:\n  image: $X\n",
        )
        .run("templates/vars.yml", "variables:\n  X: a:1\n");
    let p = model(&files, &ImagePaths::default());
    let ev = evaluate(&files, &Inputs::default());
    assert_eq!(p.orphans.len(), 2);
    assert_eq!(p.orphans, ev.project.orphans);
}

/// The fixtures (each its own run file, as `claim_inputs` reads them) with no
/// `image-paths`, and the inline inputs with theirs, as `(rel, text, paths)`.
fn corpus() -> Vec<(String, String, ImagePaths)> {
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
        // Review L2: document 2 is not read by GitLab, its targets are still claimed.
        (
            "inline-doc2.yml",
            "build:\n  image: a:1\n---\ninclude:\n  - component: $CI_SERVER_FQDN/g/p/c@1.0\ncomponent: $CI_SERVER_FQDN/g/p/d@1.0\n",
        ),
    ];
    let mut out: Vec<_> = inline
        .iter()
        .map(|(r, t)| (r.to_string(), t.to_string(), extra.clone()))
        .collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.file_name().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        out.push((rel, text, ImagePaths::default()));
    }
    out
}

/// The targets the claim covers (D376): a `$` in the value (an include's
/// `project` too); helm charts and literal targets stay per-file.
fn selected(t: &PinTarget) -> bool {
    match t {
        PinTarget::Image { value, .. }
        | PinTarget::Unsupported { value, .. }
        | PinTarget::Component { value, .. } => value.contains('$'),
        PinTarget::IncludeRef { value, project, .. } => {
            value.contains('$') || project.contains('$')
        }
        PinTarget::HelmOci { .. } => false,
    }
}

/// Every `(rel, selected target starts, model)` of the corpus whose file a
/// pipeline reaches.
fn modelled() -> Vec<(String, Vec<usize>, Project<PinTarget>, MemFiles)> {
    let mut out = Vec::new();
    for (rel, text, paths) in corpus() {
        let Ok(targets) = discover_with(&text, &paths) else {
            continue;
        };
        let files = MemFiles::new().run(&rel, &text);
        let inputs = Inputs {
            image_paths: paths.clone(),
            ..Inputs::default()
        };
        if evaluate(&files, &inputs).roots.is_empty() {
            continue;
        }
        let starts = targets.iter().filter(|t| selected(t)).map(|t| t.start());
        out.push((rel, starts.collect(), model(&files, &paths), files));
    }
    out
}

#[test]
fn every_dollar_target_claimed() {
    let mut checked = 0;
    for (rel, starts, p, files) in modelled() {
        let id = files.run_files()[0].id;
        for start in starts {
            checked += 1;
            assert!(
                p.claimed.contains(&(id, start)),
                "{rel}@{start} is not claimed"
            );
        }
    }
    assert!(checked >= 10, "the corpus has $ targets ({checked})");
}

/// Guard (green at RED): literal targets are never claimed (D376).
#[test]
fn no_claim_without_dollar() {
    for (rel, starts, p, files) in modelled() {
        let id = files.run_files()[0].id;
        for (file, start) in &p.claimed {
            assert_eq!(*file, id);
            assert!(
                starts.contains(start),
                "{rel}@{start} is claimed, not selected"
            );
        }
    }
}

/// T40 (N6, D374): GitLab reads the last of a repeated key (Psych), discover
/// the first: the entry's targets are claimed and its use fails.
#[test]
fn n6_duplicate_ref_claimed_and_skipped() {
    let cases = [
        // (text, the file's targets inside the entry)
        (
            "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v0\n    ref: v1\n    file: ci.yml\n",
            vec!["v0"],
        ),
        (
            "include:\n  - component: $CI_SERVER_FQDN/g/p/c@1\n    component: $CI_SERVER_FQDN/g/p/d@1\n",
            vec!["$CI_SERVER_FQDN/g/p/c@1", "$CI_SERVER_FQDN/g/p/d@1"],
        ),
    ];
    for (text, inside) in cases {
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let p = model(&files, &ImagePaths::default());
        let id = files.run_files()[0].id;
        let [u] = &p.uses[..] else {
            panic!("one use: {:?}", p.uses.len());
        };
        let f = u.value.as_ref().expect_err("the use fails");
        assert_eq!(f.reason.text, "the include entry has duplicate keys");
        assert_eq!(f.reason.class, ReasonClass::Policy);
        for value in inside {
            let start = text.find(value).unwrap();
            assert!(p.claimed.contains(&(id, start)), "{value} is not claimed");
        }
    }
}

/// Guard (green at RED): an entry with single keys joins and is claimed.
#[test]
fn n6_single_keys_join() {
    let text =
        "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1\n    file: ci.yml\n";
    let files = MemFiles::new().run(".gitlab-ci.yml", text);
    let p = model(&files, &ImagePaths::default());
    let id = files.run_files()[0].id;
    let [u] = &p.uses[..] else {
        panic!("one use");
    };
    assert_eq!(u.value.as_ref().unwrap().text(), "Group/shared@v1");
    assert_eq!(p.claimed.len(), 1);
    assert!(p.claimed.contains(&(id, text.find("v1").unwrap())));
}

/// The model, its groups and what the share check says about each (V1d-1's
/// acceptance, T41/T42; §G.2).
struct Analysis {
    project: Project<PinTarget>,
    groups: Vec<Group>,
    /// `(f:l of the group's edit site, reason of each outcome)`, then the
    /// uses that failed, as `(f:l of the use, [reason])`.
    rows: Vec<(String, Vec<String>)>,
}

/// `off` names the rule that switches a use off (VD35); no policy exists in
/// V1d-1, so nothing else is dropped.
fn analyse(files: &MemFiles, off: impl Fn(&Use<PinTarget>) -> Option<&'static str>) -> Analysis {
    let env = env();
    let p = model(files, &ImagePaths::default());
    let seen: Vec<Seen> = (p.uses.iter())
        .map(|u| {
            let parsed = u.value.as_ref().ok();
            let parsed = parsed.and_then(|c| GitlabCi.parse_use(u, &c.text(), &env).ok());
            Seen {
                artifact: parsed.and_then(|x| GitlabCi.artifact(&x)),
                off: off(u).map(str::to_owned),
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
    let at = |s: &pin_core::origin::Site| format!("{}:{}", display(s.file), s.line + 1);
    let scene = Scene {
        project: &p,
        seen: &seen,
        in_run: &in_run,
        display: &display,
    };
    let reach = Reach::new(&p);
    let gs = groups(&p, &seen);
    let mut rows: Vec<(String, Vec<String>)> = gs
        .iter()
        .map(|g| {
            let texts = check(&scene, &reach, g);
            (
                at(&g.site),
                texts.iter().map(|o| o.skip().text.to_string()).collect(),
            )
        })
        .collect();
    let failed = p
        .uses
        .iter()
        .filter_map(|u| Some((u, u.value.as_ref().err()?)));
    rows.extend(failed.map(|(u, f)| (at(&u.at), vec![f.reason.text.to_string()])));
    Analysis {
        project: p,
        groups: gs,
        rows,
    }
}

fn run_one(text: &str) -> MemFiles {
    MemFiles::new().run(".gitlab-ci.yml", text)
}

fn no_off(_: &Use<PinTarget>) -> Option<&'static str> {
    None
}

/// The rows of `text` as `(site, reasons)` literals.
fn rows(files: &MemFiles) -> Vec<(String, Vec<String>)> {
    analyse(files, no_off).rows
}

fn row(site: &str, reasons: &[&str]) -> (String, Vec<String>) {
    (
        site.to_string(),
        reasons.iter().map(|r| r.to_string()).collect(),
    )
}

const GO: &str = "registry.example.com/teamc-docker-virtual/golang:1.26";
const APP: &str = "registry.example.com/teama-docker-dev-local/app";

/// S1: two jobs, one in a local include, read one `GO_IMAGE`: one group at the
/// definition holding both uses.
#[test]
fn s1_one_group_two_sites() {
    let main = format!(
        "variables:\n  GO_IMAGE: {GO}\ninclude:\n  - local: ci/build.yml\njob1:\n  image: $GO_IMAGE\n"
    );
    let files = run_one(&main).run("ci/build.yml", "job2:\n  image: $GO_IMAGE\n");
    let a = analyse(&files, no_off);
    assert_eq!(a.rows, [row(".gitlab-ci.yml:2", &[])]);
    assert_eq!(a.groups.len(), 1);
    assert_eq!(a.groups[0].uses.len(), 2);
    assert_eq!(a.project.uses.len(), 2);
}

/// S3: the definition holds a part of the reference: class `variable-part`.
#[test]
fn s3_variable_part_at_tag() {
    let text = format!("variables:\n  TAG: \"1.2.0\"\njob:\n  image: {APP}:$TAG\n");
    let a = analyse(&run_one(&text), no_off);
    assert_eq!(a.rows, [row(".gitlab-ci.yml:2", &[])]);
    assert_eq!(a.groups[0].class, Class::VariablePart);
}

/// S7: a job's own definition is pinned for that job, the top-level one for
/// the other jobs.
#[test]
fn s7_job_override_two_groups() {
    let text = "variables:\n  GO_IMAGE: reg.example.com/g/golang:1.26\na:\n  image: $GO_IMAGE\nb:\n  variables:\n    GO_IMAGE: reg.example.com/g/golang:1.25\n  image: $GO_IMAGE\nc:\n  image: $GO_IMAGE\n";
    let a = analyse(&run_one(text), no_off);
    assert_eq!(
        a.rows,
        [row(".gitlab-ci.yml:2", &[]), row(".gitlab-ci.yml:7", &[])]
    );
    let uses: Vec<usize> = a.groups.iter().map(|g| g.uses.len()).collect();
    assert_eq!(uses, [2, 1]);
}

/// S10: `IMG` is part of the reference (VD36): the group is at `TAG`, with no
/// reader to block it.
#[test]
fn s10_img_part_of_reference() {
    let text = "variables:\n  REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.2.0\"\n  IMG: \"$REG/app:$TAG\"\njob:\n  image: $IMG\n";
    let a = analyse(&run_one(text), no_off);
    assert_eq!(a.rows, [row(".gitlab-ci.yml:3", &[])]);
    assert_eq!(a.groups[0].class, Class::VariablePart);
}

/// S12: the definition sits in a file the run does not walk.
#[test]
fn s12_context_definition() {
    let files = run_one("include:\n  - local: ctx.yml\njob:\n  image: $X\n")
        .repo("ctx.yml", "variables:\n  X: registry.example.com/app:1\n");
    assert_eq!(
        rows(&files),
        [row(
            "ctx.yml:2",
            &["$X is defined in ctx.yml, which is not in this run's files"]
        )]
    );
}

/// Row 19: five jobs read one `GO_IMAGE`: one group, five uses.
#[test]
fn row19_five_uses_one_group() {
    let jobs: String = (1..=5)
        .map(|i| format!("j{i}:\n  image: $GO_IMAGE\n"))
        .collect();
    let files = run_one(&format!("variables:\n  GO_IMAGE: {GO}\n{jobs}"));
    let a = analyse(&files, no_off);
    assert_eq!(a.rows, [row(".gitlab-ci.yml:2", &[])]);
    assert_eq!(a.groups[0].uses.len(), 5);
}

/// The two artifacts of S4/S25: `app` and `worker` of one registry path.
fn two_artifacts(defs: &str) -> String {
    format!(
        "{defs}app:\n  image: {APP}:$TAG\nworker:\n  image: registry.example.com/teama-docker-dev-local/worker:$TAG\n"
    )
}

/// Rule 1's entries are the references as written, one per artifact.
const CONFLICT: &str = "$TAG is used for different artifacts: \
    registry.example.com/teama-docker-dev-local/app:$TAG (.gitlab-ci.yml:4), \
    registry.example.com/teama-docker-dev-local/worker:$TAG (.gitlab-ci.yml:6)";

/// S4: one `TAG` for two artifacts: a conflict at the definition.
#[test]
fn s4_conflict_text() {
    let files = run_one(&two_artifacts("variables:\n  TAG: \"1.2.0\"\n"));
    assert_eq!(rows(&files), [row(".gitlab-ci.yml:2", &[CONFLICT])]);
}

/// S5 (Ex1 shape): the image's `APP_VERSION` is read by a push in a script.
#[test]
fn s5_also_used_script() {
    let text = format!(
        "variables:\n  APP_VERSION: \"1.2.0\"\nbuild:\n  image: {APP}:$APP_VERSION\n  script:\n    - docker push {APP}:$APP_VERSION\n"
    );
    assert_eq!(
        rows(&run_one(&text)),
        [row(
            ".gitlab-ci.yml:2",
            &["$APP_VERSION is also used at .gitlab-ci.yml:6 (script)"]
        )]
    );
}

/// S18: a definition that reads `$TAG` and that a script reads is a reader.
#[test]
fn s18_push_args() {
    let text = format!(
        "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {APP}:$TAG\"\nbuild:\n  image: {APP}:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n"
    );
    assert_eq!(
        rows(&run_one(&text)),
        [row(
            ".gitlab-ci.yml:2",
            &["$TAG is also used at .gitlab-ci.yml:3 ($PUSH_ARGS)"]
        )]
    );
}

/// S19: a definition that reads `$TAG` and that nothing reads is read through
/// the environment.
#[test]
fn s19_env_only() {
    let text = format!(
        "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{APP}:$TAG\"\nbuild:\n  image: {APP}:$TAG\n"
    );
    assert_eq!(
        rows(&run_one(&text)),
        [row(
            ".gitlab-ci.yml:2",
            &[
                "$TAG is also used at .gitlab-ci.yml:3 ($TC_IMAGE, read only through the environment)"
            ]
        )]
    );
}

/// S20: a use that cannot be composed still blocks the definitions it reached.
#[test]
fn s20_cannot_be_resolved() {
    let text =
        "variables:\n  V: \"1\"\na:\n  image: reg/app:$V-$CI_COMMIT_TAG\nb:\n  image: reg/app:$V\n";
    let run_time = "$CI_COMMIT_TAG is set at run time";
    assert_eq!(
        rows(&run_one(text)),
        [
            row(
                ".gitlab-ci.yml:2",
                &[&format!(
                    "$V is also used at .gitlab-ci.yml:4, which cannot be resolved ({run_time})"
                )]
            ),
            row(".gitlab-ci.yml:4", &[run_time]),
        ]
    );
}

/// S25: the conflict comes before the context skip (VD38).
#[test]
fn s25_conflict_before_context() {
    let main = "include:\n  - local: ctx.yml\n";
    let files = run_one(&two_artifacts(main)).repo("ctx.yml", "variables:\n  TAG: \"1.2.0\"\n");
    let context = "$TAG is defined in ctx.yml, which is not in this run's files";
    assert_eq!(rows(&files), [row("ctx.yml:2", &[CONFLICT, context])]);
}

/// Row 35b: one use site read by two jobs with different `TAG`s: rule 4.
#[test]
fn row35b_per_job() {
    let text = "\
.tpl:\n  image: registry.example.com/g/app:$TAG-alpine\n\
a:\n  extends: .tpl\n  variables:\n    TAG: \"1\"\n\
b:\n  extends: .tpl\n  variables:\n    TAG: \"2\"\n";
    assert_eq!(
        rows(&run_one(text)),
        [row(
            ".gitlab-ci.yml:2",
            &["resolves to different artifacts per job: \
               registry.example.com/g/app:1-alpine (job a), \
               registry.example.com/g/app:2-alpine (job b)"]
        )]
    );
}

/// Row 44: the parent's `TAG` is read at the trigger, the child's own use is
/// blocked.
#[test]
fn row44_both_sides() {
    let main =
        "variables:\n  TAG: p\nbuild:\n  image: app:$TAG\nt:\n  trigger:\n    include: child.yml\n";
    let child = "variables:\n  TAG: c\nbuild:\n  image: app:$TAG\n";
    let files = run_one(main).run("child.yml", child);
    assert_eq!(
        rows(&files),
        [
            row(
                ".gitlab-ci.yml:2",
                &["$TAG is also used at .gitlab-ci.yml:7 (forwarded to child pipeline child.yml)"]
            ),
            row(
                "child.yml:4",
                &["$TAG is forwarded from the parent pipeline (not modelled)"]
            ),
        ]
    );
}

/// Row 65 (S35): a service use switched off by a rule, the image use not.
#[test]
fn row65_mixed_off() {
    let text = format!(
        "variables:\n  TAG: \"1.2.0\"\njob:\n  image: {APP}:$TAG\n  services:\n    - {APP}-db:$TAG\n"
    );
    let off =
        |u: &Use<PinTarget>| (u.kind == pin_gitlab_ci::SERVICE).then_some("pin.rules[0] in repo");
    let a = analyse(&run_one(&text), off);
    assert_eq!(
        a.rows,
        [row(
            ".gitlab-ci.yml:2",
            &["$TAG is also used at .gitlab-ci.yml:6 (pinning off by pin.rules[0] in repo)"]
        )]
    );
}

/// H1 (T43): the rows of the groups whose edit site lies on line `line` of
/// `.gitlab-ci.yml` (1-based), which must each carry an outcome.
fn assert_site_blocked(text: &str, line: usize) {
    let a = analyse(&run_one(text), no_off);
    let at = format!(".gitlab-ci.yml:{line}");
    let site: Vec<_> = a.rows[..a.groups.len()]
        .iter()
        .filter(|(s, _)| *s == at)
        .collect();
    assert!(!site.is_empty(), "a group at {at}: {:?}", a.rows);
    assert!(
        site.iter().all(|(_, reasons)| !reasons.is_empty()),
        "pinned at {at}: {:?}",
        a.rows
    );
}

/// H1 W1: an alias gives the scalar a second name; both names' readers are
/// compared (rule 1).
#[test]
fn h1_alias_two_names_conflict() {
    let text = "variables: {A: &v \"1.0\", B: *v}\n\
        a: {image: reg.example.com/app:$A}\n\
        b: {image: reg.example.com/lib:$B}\n";
    assert_site_blocked(text, 1);
}

/// H1 W2: the alias name is read by a script (rule 2 over every name).
#[test]
fn h1_alias_name_read_by_script_blocks() {
    let text = "variables: {A: &v reg.example.com/app:1.0, B: *v}\n\
        a: {image: $A}\n\
        b: {script: [echo $B]}\n";
    assert_site_blocked(text, 1);
}

/// H1 W3c: the definition's reader comes first in file order; the use on the
/// definition's own scalar (another registry) is compared too.
#[test]
fn h1_def_first_cosited_use_compared() {
    let text = "a: {image: $IMG}\n\
        .tpl: {image: &img \"$REG/app:1.0\"}\n\
        variables: {REG: r1.example.com, IMG: *img}\n\
        c: {extends: .tpl, variables: {REG: r2.example.com}}\n";
    assert_site_blocked(text, 2);
}

/// H1 W3 in the other file order: the outcome does not depend on it.
#[test]
fn h1_cosited_use_first_compared() {
    let text = ".tpl: {image: &img \"$REG/app:1.0\"}\n\
        a: {image: $IMG}\n\
        variables: {REG: r1.example.com, IMG: *img}\n\
        c: {extends: .tpl, variables: {REG: r2.example.com}}\n";
    assert_site_blocked(text, 1);
}

/// H1 W3b/W4: a use on the definition's scalar that fails (no per-file
/// target there) blocks the definition's group.
#[test]
fn h1_failed_use_at_def_site_blocks() {
    for reuse in ["image: *img", "services: [*img]"] {
        let text = format!(
            "variables: {{REG: r1.example.com, IMG: &img \"$REG/app:1.0\"}}\n\
            a: {{image: $IMG}}\n\
            b: {{variables: {{REG: r2.example.com}}, {reuse}}}\n"
        );
        assert_site_blocked(&text, 1);
    }
}

/// H1 W5: `!reference` copies A's scalar into B; both names are compared.
#[test]
fn h1_reference_shares_scalar() {
    let text = ".vars: {variables: {A: \"1.0\"}}\n\
        a: {variables: {B: !reference [.vars, variables, A]}, image: reg.example.com/lib:$B}\n\
        c: {extends: .vars, image: reg.example.com/app:$A}\n";
    assert_site_blocked(text, 1);
}

/// M3 (T43): a value that reaches a job through an anchor has no editable
/// position at its site; the use is a policy skip with a plain text, never an
/// internal error.
#[test]
fn anchored_services_list_is_policy_skip() {
    let texts = [
        "variables: {PG: \"16\"}\n.svc: &svc [pg:$PG]\njob: {services: *svc}\n",
        ".images: {app: &app \"app:$TAG\"}\njob: {variables: {TAG: \"1\"}, image: *app}\n",
        "a: {image: &img \"app:$TAG\", variables: {TAG: \"1\"}}\nb: {services: [*img]}\n",
    ];
    for text in texts {
        let p = model(&run_one(text), &ImagePaths::default());
        let failed: Vec<_> = p
            .uses
            .iter()
            .filter_map(|u| u.value.as_ref().err())
            .collect();
        assert!(!failed.is_empty(), "{text}: a use without a position");
        for f in failed {
            assert_eq!(f.reason.class, ReasonClass::Policy, "{text}");
            assert_eq!(
                f.reason.text,
                "no editable position: the value comes from an anchor or !reference"
            );
        }
    }
}

/// M1 (T43, D379): a conditional include hides `base.yml`'s `TAG` from the
/// merged map, but job `a` reads it whenever the rule does not match; the
/// orphan `p2.yml` must not pin it for another artifact.
#[test]
fn conditional_include_shadow_blocks_base_def() {
    let main = "include: [{local: base.yml}, {local: over.yml, rules: [{if: $X}]}]\n\
        a: {image: reg.example.com/other:$TAG}\n";
    let files = run_one(main)
        .run("base.yml", "variables: {TAG: \"1.0\"}\n")
        .run("over.yml", "variables: {TAG: \"2.0\"}\n")
        .run(
            "p2.yml",
            "include: base.yml\nb: {image: reg.example.com/app:$TAG}\n",
        );
    let base: Vec<_> = rows(&files)
        .into_iter()
        .filter(|(at, _)| at == "base.yml:1")
        .collect();
    assert_eq!(
        base,
        [row(
            "base.yml:1",
            &["$TAG is overridden by a conditionally included file (over.yml)"]
        )]
    );
}

/// M4 (T43): a long name from the file, read by one failing use, is copied
/// into the reason of every group the use blocks; each reason stays short.
#[test]
fn reason_bytes_bounded() {
    let long = "L".repeat(3000);
    let n = 20;
    let defs: String = (0..n).map(|i| format!("  V{i}: \"{i}\"\n")).collect();
    let reads: String = (0..n).map(|i| format!("$V{i}")).collect();
    let jobs: String = (0..n)
        .map(|i| format!("j{i}: {{image: reg.example.com/app:$V{i}}}\n"))
        .collect();
    let text = format!(
        "variables:\n{defs}fail:\n  rules:\n    - variables:\n        ? {long}\n        : x\n  \
         image: \"reg.example.com/app:${long}{reads}\"\n{jobs}"
    );
    let rows = rows(&run_one(&text));
    assert!(rows.len() > n, "{} rows", rows.len());
    for (at, reasons) in rows {
        for reason in reasons {
            assert!(reason.len() <= 1024, "{at}: {} bytes", reason.len());
        }
    }
}

/// H-1 (T45): the definition `TAG: &t "1.0"` of line 1, whose scalar reaches
/// another field through an alias or `!reference` (`reader`, line 3).
fn alias_reader(reader: &str) -> String {
    format!(
        "variables: {{TAG: &t \"1.0\"}}\n\
        a: {{image: reg.example.com/app:$TAG}}\n\
        {reader}\n"
    )
}

/// H-1 (T45): a matrix value aliasing the definition's scalar reads it.
#[test]
fn alias_read_by_matrix_blocks() {
    let b = "b: {parallel: {matrix: [{VER: [*t]}]}, image: reg.example.com/lib:$VER}";
    assert_site_blocked(&alias_reader(b), 1);
}

/// H-1 (T45): a `rules:variables` value aliasing the definition's scalar.
#[test]
fn alias_read_by_rules_variables_blocks() {
    let b = "b: {rules: [{if: $X, variables: {VER: *t}}], image: reg.example.com/lib:$VER}";
    assert_site_blocked(&alias_reader(b), 1);
}

/// H-1 (T45): a service's `variables:` value aliasing the definition's scalar.
#[test]
fn alias_read_by_services_variables_blocks() {
    let b = "b: {services: [{name: reg.example.com/db:1, variables: {V: *t}}], script: [x]}";
    assert_site_blocked(&alias_reader(b), 1);
}

/// H-1 (T45): a script line that is a `!reference` of the definition.
#[test]
fn reference_read_by_script_blocks() {
    let b = "b: {script: [!reference [variables, TAG]]}";
    assert_site_blocked(&alias_reader(b), 1);
}

/// H-1 (T45): an include input aliasing the definition's scalar.
#[test]
fn alias_read_by_include_inputs_blocks() {
    let main = alias_reader("include: [{local: x.yml, inputs: {v: *t}}]");
    let x = "spec:\n  inputs:\n    v:\n---\nx: {image: \"reg.example.com/lib:$[[ inputs.v ]]\"}\n";
    let a = analyse(&run_one(&main).run("x.yml", x), no_off);
    let site: Vec<_> = (a.rows.iter())
        .filter(|(s, _)| s == ".gitlab-ci.yml:1")
        .collect();
    assert!(
        !site.is_empty() && site.iter().all(|(_, r)| !r.is_empty()),
        "{:?}",
        a.rows
    );
}

/// H-1 (T45) control: an alias between definitions (W1, one artifact) and the
/// definition's own `variables:` entry are no occurrence; the group is pinned.
#[test]
fn alias_between_definitions_stays_pinned() {
    let text = "variables: {A: &v \"1.0\", B: *v}\n\
        a: {image: reg.example.com/app:$A}\n\
        b: {variables: {C: *v}, image: reg.example.com/app:$C}\n";
    let rows = rows(&run_one(text));
    let site: Vec<_> = (rows.iter())
        .filter(|(s, _)| s == ".gitlab-ci.yml:1")
        .collect();
    assert!(
        !site.is_empty() && site.iter().all(|(_, r)| r.is_empty()),
        "{rows:?}"
    );
}

/// H-2 (T45): `over.yml`, included after `base.yml` when `$X` is set,
/// replaces a value of `base.yml`; the group at `at` must carry an outcome,
/// since the replaced value reads its definition when the rule does not match.
fn assert_override_blocks(main: &str, base: &str, over: &str, at: &str) {
    let main = format!("{main}include: [base.yml, {{local: over.yml, rules: [{{if: $X}}]}}]\n");
    let files = run_one(&main).run("base.yml", base).run("over.yml", over);
    let rows = rows(&files);
    let site: Vec<_> = (rows.iter()).filter(|(s, _)| s == at).collect();
    assert!(
        !site.is_empty() && site.iter().all(|(_, r)| !r.is_empty()),
        "{rows:?}"
    );
}

/// H-2 (T45): the replaced `IMAGE` reads `VERSION`; with `$X` unset, `build`
/// pulls `app:1.0`, which `VERSION`'s pin (app-arm's digest) would break.
/// H1 (T22): the use that reads the replacing value fails itself; `other`
/// keeps a group on the definition it reads.
#[test]
fn conditional_override_reader_blocks() {
    let base = "variables: {VERSION: \"1.0\", IMAGE: \"reg.example.com/app:$VERSION\"}\n";
    let over = "variables: {IMAGE: \"reg.example.com/app-arm:$VERSION\"}\n";
    let main = "build: {image: $IMAGE}\nother: {image: reg.example.com/lib:$VERSION}\n";
    assert_override_blocks(main, base, over, "base.yml:1");
    // PD: a job variable replaced the same way.
    let main = "variables: {TAG: \"1.0\"}\nother: {image: reg.example.com/lib:$TAG}\n";
    let base = "b: {variables: {IMG: \"reg.example.com/lib:$TAG\"}, image: $IMG}\n";
    let over = "b: {variables: {IMG: \"reg.example.com/app:$TAG\"}}\n";
    assert_override_blocks(main, base, over, ".gitlab-ci.yml:1");
}

/// H-2 (T45, PE): a replaced script (a sequence) still reads `TAG`.
#[test]
fn conditional_override_script_reader_blocks() {
    let main = "variables: {TAG: \"1.0\"}\na: {image: reg.example.com/app:$TAG}\n";
    let (base, over) = ("b: {script: [echo $TAG]}\n", "b: {script: [echo hi]}\n");
    assert_override_blocks(main, base, over, ".gitlab-ci.yml:1");
}

/// T45 review R-1 (P1): a replaced template value is read in the scope of the
/// jobs that extend it; the job's own `TAG` must be blocked.
#[test]
fn conditional_template_override_blocks_job_var() {
    let main = "other: {image: reg.example.com/app:$TAG}\n\
        job: {extends: .tpl, variables: {TAG: \"2.0\"}}\n";
    let base = ".tpl: {image: reg.example.com/lib:$TAG}\n";
    let over = ".tpl: {image: reg.example.com/app:$TAG}\n";
    assert_override_blocks(main, base, over, ".gitlab-ci.yml:2");
}

/// T45 review R-1/R-5: a replaced job value is read in the job's own scope.
#[test]
fn conditional_job_override_reads_job_scope() {
    let main = "b: {variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG}\n";
    let (base, over) = ("b: {script: [echo $TAG]}\n", "b: {script: [echo hi]}\n");
    assert_override_blocks(main, base, over, ".gitlab-ci.yml:1");
}

/// T45 review R-1 (P3): a replaced `!reference` names nothing itself; it is
/// taken to read every variable in scope.
#[test]
fn conditional_reference_override_blocks() {
    let main = "variables: {TAG: \"1.0\"}\na: {image: reg.example.com/app:$TAG}\n";
    let base = "b: {script: !reference [.s, script]}\n.s: {script: [echo $TAG]}\n";
    let main = format!("{main}include: [base.yml, {{local: over.yml, rules: [{{if: $X}}]}}]\n");
    let files = run_one(&main)
        .run("base.yml", base)
        .run("over.yml", "b: {script: [echo hi]}\n");
    // The pipeline is gated: `a` fails, so no group at line 1 is pinned.
    let rows = rows(&files);
    let pinned = |(s, r): &&(String, Vec<String>)| s == ".gitlab-ci.yml:1" && r.is_empty();
    assert!(!rows.iter().any(|r| pinned(&r)), "{rows:?}");
    let p = model(&files, &ImagePaths::default());
    assert!(!p.uses.is_empty() && p.uses.iter().all(|u| u.value.is_err()));
}

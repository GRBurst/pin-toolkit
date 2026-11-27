//! The project model through the plugin (V §5.3, §5.4 step 2; D373): the claim
//! join over the fixture corpus (T39b) and the model-level acceptance of
//! V1d-1 (T40-T42).

use std::path::Path;

use pin_core::files::{MemFiles, ProjectFiles};
use pin_core::git::Remote;
use pin_core::origin::Project;
use pin_core::plugin::{ImagePaths, KindSet, Plugin, ProjectEnv, Selection};
use pin_core::report::ReasonClass;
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

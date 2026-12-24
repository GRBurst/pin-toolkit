//! The model's before-evidence (V1e-1d lane M, PARITY): every fixture and
//! every §G.1 shape through `GitlabCi.project`, one line each with the counts
//! of the project model and an FNV-1a of its `Debug` text. The snapshot is
//! taken on the code of V1e-1d's base; lane M's commits must keep it.
mod common;

use common::fixtures;
use pin_core::files::{Followed, MemFiles, ProjectFiles};
use pin_core::follow::External;
use pin_core::git::Remote;
use pin_core::origin::Project;
use pin_core::plugin::{ImagePaths, KindSet, Plugin, ProjectEnv, Selection};
use pin_gitlab_ci::discover::PinTarget;
use pin_gitlab_ci::{GitlabCi, KINDS};

/// The project env of `project_model.rs` (§G.1 `facts()`).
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

fn model(files: &dyn ProjectFiles, image_paths: &[&str]) -> Project<PinTarget> {
    let sel = Selection {
        image_paths: ImagePaths::parse_all(image_paths.iter().copied()).expect("image paths"),
        ..Selection::from(KindSet::defaults(&KINDS))
    };
    GitlabCi
        .project(files, &env(), &sel)
        .expect("gitlab-ci has a project model")
}

/// FNV-1a (64 bit) of `bytes`.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// One parity line: `name uses defs occurrences claimed declared exceeded <hash>`.
fn line(name: &str, p: &Project<PinTarget>) -> String {
    let hash = fnv1a(format!("{p:?}").as_bytes());
    format!(
        "{name} {} {} {} {} {} {:?} {hash:016x}",
        p.uses.len(),
        p.defs.len(),
        p.occurrences.len(),
        p.claimed.len(),
        p.declared.len(),
        p.exceeded,
    )
}

/// The §G.1 shapes, inline (also in `pipeline/mod.rs` `spend_table`). Images
/// read `$TAG`, so the shapes exercise uses (a literal image is no use).
fn shapes() -> Vec<(&'static str, MemFiles, Vec<&'static str>)> {
    let tag = "variables:\n  TAG: \"1.0\"\n";
    let deep_alias = {
        let mut t = String::from("a0: &a0 [x]\n");
        for k in 1..=12 {
            t += &format!("a{k}: &a{k} [*a{}, *a{}]\n", k - 1, k - 1);
        }
        format!("{tag}{t}job:\n  image: reg/x:$TAG\n  script: *a12\n")
    };
    let merge = |n: usize| {
        let keys: String = (0..n).map(|i| format!("  k{i}: v\n")).collect();
        let text = format!("{tag}.a: &a\n{keys}j:\n  <<: *a\n  image: reg/x:$TAG\n  script: [x]\n");
        MemFiles::new().run(".gitlab-ci.yml", &text)
    };
    vec![
        (
            "spec_two_docs",
            MemFiles::new().run(
                ".gitlab-ci.yml",
                "spec:\n  inputs:\n    tag:\n      default: 1.0\n---\nvariables:\n  TAG: $[[ inputs.tag ]]\njob:\n  image: reg/a:$TAG\n  script: [x]\n",
            ),
            vec![],
        ),
        (
            "two_pipelines",
            MemFiles::new()
                .run(".gitlab-ci.yml", &format!("{tag}include: ci/two.yml\njob: {{image: reg/a:$TAG, script: [x]}}\n"))
                .run("ci/two.yml", "a: {image: $I, script: [x]}\n---\nb: {image: reg/b:$TAG, script: [y]}\n"),
            vec![],
        ),
        (
            "unread_component",
            MemFiles::new().run(
                ".gitlab-ci.yml",
                &format!("{tag}job: {{image: reg/a:$TAG, script: [x]}}\n---\ncomponent: $X/tpl@1.0\n"),
            ),
            vec![],
        ),
        (
            "image_paths",
            MemFiles::new()
                .run(".gitlab-ci.yml", &format!("{tag}job: {{image: reg/a:$TAG, script: [x]}}\n"))
                .run("images/base.yml", "images:\n  base: reg/base:$TAG\n"),
            vec!["images.*"],
        ),
        ("alias_dag12", MemFiles::new().run(".gitlab-ci.yml", &deep_alias), vec![]),
        (
            "anchored_include",
            MemFiles::new()
                .run(
                    ".gitlab-ci.yml",
                    &format!("{tag}include:\n  - &inc\n    local: ci/a.yml\n  - <<: *inc\n    rules: [{{if: $CI_COMMIT_BRANCH}}]\n"),
                )
                .run("ci/a.yml", "job: {image: reg/a:$TAG, script: [x]}\n"),
            vec![],
        ),
        (
            "reference_positions",
            MemFiles::new().run(
                ".gitlab-ci.yml",
                &format!("{tag}.base:\n  script: [echo a]\n  image: reg/base:$TAG\nsrc: &b !reference [.base, image]\njob1:\n  image: !reference [.base, image]\n  script: !reference [.base, script]\njob2:\n  image: *b\n  script:\n    - !reference [.base, script]\n"),
            ),
            vec![],
        ),
        (
            "reference_conditional",
            MemFiles::new()
                .run(
                    ".gitlab-ci.yml",
                    &format!("{tag}include:\n  - local: ci/c.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH\n"),
                )
                .run(
                    "ci/c.yml",
                    ".base:\n  image: reg/base:$TAG\njob:\n  image: !reference [.base, image]\n  script: [x]\n",
                ),
            vec![],
        ),
        (
            "three_runs",
            MemFiles::new()
                .run(
                    "r0.yml",
                    "include:\n  - local: shared/a.yml\n  - local: shared/b.yml\njob0: {image: reg/r0:$TAG, script: [x]}\n",
                )
                .run("r1.yml", "include:\n  - local: shared/a.yml\njob1: {image: reg/r1:$TAG, script: [x]}\n")
                .run("r2.yml", "variables: {TAG: \"2.0\"}\njob2: {image: reg/r2:$TAG, script: [x]}\n")
                .run("shared/a.yml", "shared_a: {image: reg/a:$TAG, script: [x]}\n")
                .run("shared/b.yml", "shared_b: {image: reg/b:$TAG, script: [x]}\n"),
            vec![],
        ),
        ("merge_9", merge(9), vec![]),
        ("merge_8", merge(8), vec![]),
    ]
}

#[test]
fn model_parity() {
    let mut lines = Vec::new();
    for fx in fixtures() {
        let files = MemFiles::new().run(".gitlab-ci.yml", &fx.text);
        lines.push(line(&fx.stem, &model(&files, &[])));
    }
    for (name, files, paths) in shapes() {
        lines.push(line(name, &model(&files, &paths)));
    }
    let base = MemFiles::new().run(
        ".gitlab-ci.yml",
        "include:\n  - project: g/p\n    file: one.yml\njob: {image: reg/a:1.0, script: [x]}\n",
    );
    let mut followed = Followed::new(&base);
    followed.insert(
        External::Project {
            host: "h".into(),
            project: "g/p".into(),
            git_ref: None,
            file: "one.yml".into(),
        },
        false,
        "g/p:one.yml",
        Ok("job2: {image: reg/b:1.0, script: [y]}\n".into()),
    );
    lines.push(line("followed", &model(&followed, &[])));
    insta::assert_snapshot!(lines.join("\n") + "\n");
}

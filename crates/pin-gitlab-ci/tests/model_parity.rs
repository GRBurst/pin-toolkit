//! The model's before-evidence (V1e-1d lane M, PARITY): every fixture and
//! every §G.1 shape through `GitlabCi.project`, one line each with the counts
//! of the project model and an FNV-1a of its `Debug` text. The snapshot is
//! taken on the code of V1e-1d's base; lane M's commits must keep it.
mod common;
#[path = "common/shapes.rs"]
mod shapes;

use common::fixtures;
use pin_core::files::{MemFiles, ProjectFiles};
use pin_core::git::Remote;
use pin_core::origin::{Project, Site};
use pin_core::plugin::{ImagePaths, KindSet, Plugin, ProjectEnv, Selection};
use pin_gitlab_ci::discover::PinTarget;
use pin_gitlab_ci::{GitlabCi, KINDS};
use shapes::shapes;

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

/// What a shape's name promises, in the order of the model: every use as
/// `<file>:<line> <context> = <value | (reason)>`, every occurrence as
/// `<file>:<line> $<name> in <what>`, every declared image as `<file>
/// declares <text>`.
fn facts(files: &dyn ProjectFiles, p: &Project<PinTarget>) -> Vec<String> {
    let file = |id| files.file(id).expect("a file of the shape");
    let at = |s: &Site| format!("{}:{}", file(s.file).display, s.line + 1);
    let uses = p.uses.iter().map(|u| {
        let value = match &u.value {
            Ok(c) => c.text(),
            Err(f) => format!("({})", f.reason.text),
        };
        format!("{} {} = {value}", at(&u.at), u.context)
    });
    let occurrences = p.occurrences.iter().map(|o| {
        let def = p.defs.iter().find(|d| d.id == o.def).expect("its def");
        format!("{} ${} in {}", at(&o.at), def.name, o.what)
    });
    let declared = p.declared.iter().map(|&(id, start)| {
        let text = file(id).text.as_ref().expect("a readable file");
        let line = text[start..].lines().next().unwrap_or_default();
        format!("{} declares {line}", file(id).display)
    });
    uses.chain(occurrences).chain(declared).collect()
}

/// The `facts` of each shape.
fn want(shape: &str) -> &'static [&'static str] {
    match shape {
        "spec_two_docs" => &[
            ".gitlab-ci.yml:10 job job = ($[[ inputs.tag ]] interpolation (step 2))",
            ".gitlab-ci.yml:11 job job = reg/b:2.0",
        ],
        // `a` twice, once per root with its own `$I`; document 2 in both.
        "two_pipelines" => &[
            "ci/two.yml:1 job a = reg/one:1.0",
            ".gitlab-ci.yml:5 job job = reg/a:1.0",
            "ci/two.yml:3 document 2 = (document 2 of ci/two.yml is not read by GitLab)",
            "ci/two.yml:5 key include = (document 2 of ci/two.yml is not read by GitLab)",
            "ci/two.yml:1 job a = reg/other:2.0",
            "ci/two.yml:3 document 2 = (document 2 of ci/two.yml is not read by GitLab)",
            "ci/two.yml:5 key include = (document 2 of ci/two.yml is not read by GitLab)",
        ],
        "unread_component" => &[
            ".gitlab-ci.yml:3 job job = reg/a:1.0",
            ".gitlab-ci.yml:5 key component = (document 2 of .gitlab-ci.yml is not read by GitLab)",
        ],
        // One `$` target and one declared literal.
        "image_paths" => &[
            ".gitlab-ci.yml:3 job job = reg/a:1.0",
            "images/base.yml:3 job images = reg/base:3.0",
            "images/base.yml declares reg/lit:1.0",
        ],
        "alias_dag12" => &[
            ".gitlab-ci.yml:17 job job = reg/x:1.0",
            ".gitlab-ci.yml:3 $TAG in a0",
            ".gitlab-ci.yml:3 $TAG in a1",
            ".gitlab-ci.yml:3 $TAG in a2",
            ".gitlab-ci.yml:3 $TAG in a3",
            ".gitlab-ci.yml:3 $TAG in a4",
            ".gitlab-ci.yml:3 $TAG in a5",
            ".gitlab-ci.yml:3 $TAG in a6",
            ".gitlab-ci.yml:3 $TAG in a7",
            ".gitlab-ci.yml:3 $TAG in a8",
            ".gitlab-ci.yml:3 $TAG in a9",
            ".gitlab-ci.yml:3 $TAG in a10",
            ".gitlab-ci.yml:3 $TAG in a11",
            ".gitlab-ci.yml:3 $TAG in a12",
            ".gitlab-ci.yml:3 $TAG in script",
        ],
        // The first of two aliases names the line.
        "alias_read" => &[
            ".gitlab-ci.yml:4 job job = (the reference is also read through an alias at .gitlab-ci.yml:8)",
            ".gitlab-ci.yml:4 $TAG in script",
        ],
        // The composable component fails: `<<: *e` reads it too.
        "alias_entry" => &[
            ".gitlab-ci.yml:5 key include = (the reference is also read through an alias at .gitlab-ci.yml:6)",
        ],
        "anchored_include" => &[
            "ci/a.yml:1 job job = reg/a:1.0",
            "ci/a.yml:1 $TAG in overridden by ci/a.yml",
        ],
        // Read at `src` (no use), below the alias `*b`, and at a use only (`job3`).
        "reference_positions" => &[
            ".gitlab-ci.yml:5 job job1 = (the reference is also read through !reference at .gitlab-ci.yml:8)",
            ".gitlab-ci.yml:5 job job2 = (the reference is also read through !reference at .gitlab-ci.yml:8)",
            ".gitlab-ci.yml:7 job job3 = reg/use:1.0",
            ".gitlab-ci.yml:5 $TAG in src",
            ".gitlab-ci.yml:4 $TAG in script",
        ],
        "reference_conditional" => &[
            "ci/c.yml:2 job job = (the reference is also read through !reference at ci/c.yml:7)",
            "ci/c.yml:2 $TAG in k",
        ],
        "three_runs" => &[
            "shared/a.yml:1 job shared_a = reg/a:0.1",
            "shared/b.yml:1 job shared_b = reg/b:0.1",
            "r0.yml:5 job job0 = reg/r0:0.1",
            "shared/a.yml:1 job shared_a = reg/a:1.1",
            "r1.yml:4 job job1 = reg/r1:1.1",
            "r2.yml:2 job job2 = reg/r2:2.0",
        ],
        // `j` keeps the merged keys' order; `image` and `k2` are its own.
        "merge_9" => &[
            ".gitlab-ci.yml:14 job j = reg/x:1.0",
            ".gitlab-ci.yml:4 hidden job .a = reg/a:1.0",
            ".gitlab-ci.yml:5 $TAG in k1",
            ".gitlab-ci.yml:15 $TAG in k2",
            ".gitlab-ci.yml:7 $TAG in k3",
            ".gitlab-ci.yml:8 $TAG in k4",
            ".gitlab-ci.yml:9 $TAG in k5",
            ".gitlab-ci.yml:10 $TAG in k6",
            ".gitlab-ci.yml:11 $TAG in k7",
        ],
        "merge_8" => &[
            ".gitlab-ci.yml:13 job j = reg/x:1.0",
            ".gitlab-ci.yml:4 hidden job .a = reg/a:1.0",
            ".gitlab-ci.yml:5 $TAG in k1",
            ".gitlab-ci.yml:14 $TAG in k2",
            ".gitlab-ci.yml:7 $TAG in k3",
            ".gitlab-ci.yml:8 $TAG in k4",
            ".gitlab-ci.yml:9 $TAG in k5",
            ".gitlab-ci.yml:10 $TAG in k6",
        ],
        // `$TAG` of the run file reaches the followed one; its aliases are read.
        "followed" => &[
            "g/p:one.yml:2 job job2 = reg/b:1.0",
            ".gitlab-ci.yml:6 job job = reg/a:1.0",
            "g/p:one.yml:1 hidden job .t = (the reference is also read through an alias at g/p:one.yml:2)",
            "g/p:one.yml:1 $TAG in script",
        ],
        _ => panic!("no facts for {shape}"),
    }
}

/// The snapshot below holds hashes: this says that each shape reaches the
/// code it is there for.
#[test]
fn shapes_exercise_their_names() {
    for s in shapes() {
        let got = s.read(|files| facts(files, &model(files, &s.image_paths)));
        assert_eq!(got, want(s.name), "{}", s.name);
    }
}

#[test]
fn model_parity() {
    let mut lines = Vec::new();
    for fx in fixtures() {
        let files = MemFiles::new().run(".gitlab-ci.yml", &fx.text);
        lines.push(line(&fx.stem, &model(&files, &[])));
    }
    for s in shapes() {
        lines.push(line(s.name, &s.read(|f| model(f, &s.image_paths))));
    }
    insta::assert_snapshot!(lines.join("\n") + "\n");
}

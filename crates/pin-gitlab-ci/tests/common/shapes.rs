//! The §G.1 parity shapes (V1e-1d T1), one text for both captures:
//! `tests/model_parity.rs` (the model) and `src/pipeline/mod.rs`
//! `spend_table` (its budget units). Images read `$TAG`: a literal image is
//! no use.

use pin_core::files::{Followed, MemFiles, ProjectFiles};
use pin_core::follow::External;

const MAIN: &str = ".gitlab-ci.yml";
const TAG: &str = "variables:\n  TAG: \"1.0\"\n";

pub struct Shape {
    pub name: &'static str,
    pub image_paths: Vec<&'static str>,
    files: MemFiles,
    /// The text the follow phase read for `one.yml` of the project `g/p`.
    followed: Option<&'static str>,
}

impl Shape {
    fn new(name: &'static str, files: MemFiles) -> Self {
        Shape {
            name,
            image_paths: Vec::new(),
            files,
            followed: None,
        }
    }

    /// One run file: `TAG` and `text`.
    fn main(name: &'static str, text: &str) -> Self {
        Self::new(name, MemFiles::new().run(MAIN, &format!("{TAG}{text}")))
    }

    /// `f` on the shape's files, the followed one included.
    pub fn read<R>(&self, f: impl FnOnce(&dyn ProjectFiles) -> R) -> R {
        let Some(text) = self.followed else {
            return f(&self.files);
        };
        let mut files = Followed::new(&self.files);
        let one = External::Project {
            host: "gitlab.example.com".into(),
            project: "g/p".into(),
            git_ref: None,
            file: "one.yml".into(),
        };
        files.insert(one, false, "g/p:one.yml", Ok(text.into()));
        f(&files)
    }
}

pub fn shapes() -> Vec<Shape> {
    vec![
        Shape::new(
            "spec_two_docs",
            MemFiles::new().run(
                MAIN,
                "spec:\n  inputs:\n    tag:\n      default: 1.0\n---\nvariables:\n  TAG: $[[ inputs.tag ]]\n  B: \"2.0\"\njob:\n  image: reg/a:$TAG\n  services: [reg/b:$B]\n  script: [x]\n",
            ),
        ),
        // `ci/two.yml` is read by both roots, its second document by none.
        Shape::new(
            "two_pipelines",
            MemFiles::new()
                .run(
                    MAIN,
                    &format!("{TAG}  I: reg/one:1.0\ninclude: ci/two.yml\njob: {{image: reg/a:$TAG, script: [x]}}\n"),
                )
                .run("other.yml", "variables:\n  I: reg/other:2.0\ninclude: ci/two.yml\n")
                .run(
                    "ci/two.yml",
                    "a: {image: $I, script: [x]}\n---\nb: {image: reg/b:$TAG, script: [y]}\ninclude:\n  - component: $X/tpl@1.0\n",
                ),
        ),
        Shape::main(
            "unread_component",
            "job: {image: reg/a:$TAG, script: [x]}\n---\ncomponent: $X/tpl@1.0\n",
        ),
        Shape {
            image_paths: vec!["images.*"],
            ..Shape::new(
                "image_paths",
                MemFiles::new()
                    .run(MAIN, &format!("{TAG}job: {{image: reg/a:$TAG, script: [x]}}\n"))
                    .run("images/base.yml", "variables: {TAG: \"3.0\"}\nimages:\n  base: reg/base:$TAG\n  lit: reg/lit:1.0\n"),
            )
        },
        Shape::main("alias_dag12", &alias_dag12()),
        Shape::main(
            "alias_read",
            "job:\n  image: &i reg/x:$TAG\n  script: [x]\nother:\n  script:\n    - *i\n    - *i\n",
        ),
        // An alias at an include entry reads its anchor's `component`.
        Shape::main(
            "alias_entry",
            "include:\n  - &e\n    component: $CI_SERVER_FQDN/g/p/c@1.0\n  - <<: *e\n    inputs: {a: b}\n",
        ),
        Shape::new(
            "anchored_include",
            MemFiles::new()
                .run(
                    MAIN,
                    &format!("{TAG}include:\n  - &inc\n    local: ci/a.yml\n  - <<: *inc\n    rules: [{{if: $CI_COMMIT_BRANCH}}]\n"),
                )
                .run("ci/a.yml", "job: {image: reg/a:$TAG, script: [x]}\n"),
        ),
        Shape::main(
            "reference_positions",
            ".base:\n  script: [echo $TAG]\n  image: reg/base:$TAG\n.use:\n  image: reg/use:$TAG\nsrc: &b !reference [.base, image]\njob1:\n  image: !reference [.base, image]\n  script: !reference [.base, script]\njob2:\n  image: *b\n  script:\n    - !reference [.base, script]\njob3:\n  image: !reference [.use, image]\n  script: [x]\n",
        ),
        // The tag below `&s` is one tag of the file at two paths.
        Shape::new(
            "reference_conditional",
            MemFiles::new()
                .run(
                    MAIN,
                    &format!("{TAG}include:\n  - local: ci/c.yml\n    rules:\n      - if: $CI_COMMIT_BRANCH\n"),
                )
                .run(
                    "ci/c.yml",
                    ".base:\n  image: reg/base:$TAG\njob:\n  image: !reference [.base, image]\n  script: [x]\nsrc: &s\n  k: !reference [.base, image]\ncopy: *s\n",
                ),
        ),
        Shape::new(
            "three_runs",
            MemFiles::new()
                .run(
                    "r0.yml",
                    "variables: {TAG: \"0.1\"}\ninclude:\n  - local: shared/a.yml\n  - local: shared/b.yml\njob0: {image: reg/r0:$TAG, script: [x]}\n",
                )
                .run("r1.yml", "variables: {TAG: \"1.1\"}\ninclude:\n  - local: shared/a.yml\njob1: {image: reg/r1:$TAG, script: [x]}\n")
                .run("r2.yml", "variables: {TAG: \"2.0\"}\njob2: {image: reg/r2:$TAG, script: [x]}\n")
                .run("shared/a.yml", "shared_a: {image: reg/a:$TAG, script: [x]}\n")
                .run("shared/b.yml", "shared_b: {image: reg/b:$TAG, script: [x]}\n"),
        ),
        Shape::main("merge_9", &merge(9)),
        Shape::main("merge_8", &merge(8)),
        Shape {
            followed: Some(".t: {image: &t reg/t:$TAG}\njob2: {image: reg/b:$TAG, script: [*t]}\n"),
            ..Shape::main(
                "followed",
                "include:\n  - project: g/p\n    file: one.yml\njob: {image: reg/a:$TAG, script: [x]}\n",
            )
        },
    ]
}

/// A script that reads one `$TAG` line over 2^12 alias paths.
fn alias_dag12() -> String {
    let levels: String = (1..=12)
        .map(|k| format!("a{k}: &a{k} [*a{0}, *a{0}]\n", k - 1))
        .collect();
    format!("a0: &a0 [echo $TAG]\n{levels}job:\n  image: reg/x:$TAG\n  script: *a12\n")
}

/// `j` of `n` keys: `.a` merged into it, two of its keys overridden.
fn merge(n: usize) -> String {
    let keys: String = (1..n - 1).map(|i| format!("  k{i}: a{i} $TAG\n")).collect();
    format!(
        ".a: &a\n  image: reg/a:$TAG\n{keys}j:\n  <<: *a\n  image: reg/x:$TAG\n  k2: own $TAG\n  script: [x]\n"
    )
}

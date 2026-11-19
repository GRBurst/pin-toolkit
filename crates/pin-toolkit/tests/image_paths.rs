//! `image-paths` end to end (M5b, design §4): a component's spec default
//! is pinned only when the repo file or `--image-path` lists it.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::{Fakes, fake_hex, start_fakes};
use support::{fakes, repo, run_tuned, write};

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// A component template: the spec header with an image input, then a job.
const TEMPLATE: &str =
    "spec:\n  inputs:\n    image:\n      default: alpine:3.20\n---\njob:\n  image: alpine:3.20\n";

fn pinned() -> String {
    format!("alpine:3.20@sha256:{}", fake_hex("library/alpine:3.20", 64))
}

#[tokio::test]
async fn component_default_pinned_via_repo_key() {
    let f = start_fakes().await;
    let root = repo("image-paths-repo-key");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nfiles = [\"templates/*.yml\"]\nimage-paths = [\"spec.inputs.image.default\"]\n",
    );
    write(&root, "templates/x.yml", TEMPLATE);
    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let p = pinned();
    assert_eq!(
        std::fs::read_to_string(root.join("templates/x.yml")).unwrap(),
        format!("spec:\n  inputs:\n    image:\n      default: {p}\n---\njob:\n  image: {p}\n")
    );
}

#[tokio::test]
async fn component_default_pinned_via_flag() {
    let f = start_fakes().await;
    let root = repo("image-paths-flag");
    write(&root, ".gitlab-ci.yml", TEMPLATE);
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--image-path", "spec.inputs.image.default"],
        &[],
        tune(&f),
    )
    .await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let p = pinned();
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        format!("spec:\n  inputs:\n    image:\n      default: {p}\n---\njob:\n  image: {p}\n")
    );
}

#[tokio::test]
async fn component_default_untouched_by_default() {
    let f = start_fakes().await;
    let root = repo("image-paths-default");
    write(&root, ".gitlab-ci.yml", TEMPLATE);
    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let p = pinned();
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        format!(
            "spec:\n  inputs:\n    image:\n      default: alpine:3.20\n---\njob:\n  image: {p}\n"
        )
    );
}

#[tokio::test]
async fn image_path_invalid_exit_2() {
    let f = start_fakes().await;
    let root = repo("image-paths-invalid");
    write(&root, ".gitlab-ci.yml", TEMPLATE);
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--image-path", "im*ge"],
        &[],
        tune(&f),
    )
    .await;
    assert_eq!(out.code, 2);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "pin-toolkit: --image-path: invalid path at index 0: \"*\" must be a whole segment\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        TEMPLATE,
        "nothing is rewritten"
    );
}

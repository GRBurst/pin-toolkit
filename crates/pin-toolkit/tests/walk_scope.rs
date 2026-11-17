//! Walk scope (M1, design §1): without PATHS a run walks the current
//! directory; `--repo-root` walks the git root and takes no PATHS.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::{Fakes, start_fakes};
use support::{fakes, repo, run_tuned, write};

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// `.gitlab-ci.yml` at the root and in `ci/`, both pinnable.
fn two_files(name: &str) -> std::path::PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    write(&root, "ci/.gitlab-ci.yml", "image: alpine:3.20\n");
    root
}

#[tokio::test]
async fn subdir_run_walks_only_the_subdir() {
    let f = start_fakes().await;
    let root = two_files("walk-scope-subdir");
    let cwd = root.join("ci");
    let out = run_tuned(&cwd, &["pin-toolkit", "--dry-run"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(!out.stdout.contains("../"), "{}", out.stdout);
    assert!(
        out.stdout.starts_with(".gitlab-ci.yml:1  "),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .ends_with("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "{}",
        out.stdout
    );
}

#[tokio::test]
async fn repo_root_flag_walks_the_repo() {
    let f = start_fakes().await;
    let root = two_files("walk-scope-repo-root");
    let cwd = root.join("ci");
    let out = run_tuned(
        &cwd,
        &["pin-toolkit", "--repo-root", "--dry-run"],
        &[],
        tune(&f),
    )
    .await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        out.stdout.starts_with("../.gitlab-ci.yml:1  "),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("\n.gitlab-ci.yml:1  "),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .ends_with("pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "{}",
        out.stdout
    );
}

#[tokio::test]
async fn repo_root_with_paths_is_usage_error() {
    let f = start_fakes().await;
    let root = two_files("walk-scope-usage");
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--repo-root", ".gitlab-ci.yml"],
        &[],
        tune(&f),
    )
    .await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)\n"
    );
    assert_eq!(out.stdout, "");
}

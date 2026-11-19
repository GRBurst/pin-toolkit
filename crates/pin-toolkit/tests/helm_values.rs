//! The helm plugin through `execute` (spec §4 H2/H3, M8a): values files
//! walked next to the gitlab-ci files, against the fakes of the
//! pin-gitlab-ci harness.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::{Fakes, fake_hex, start_fakes};
use support::{fakes, repo, run_tuned, write};

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// The fake digest of the Docker Hub image `repo:tag`.
fn hub_digest(repo: &str, tag: &str) -> String {
    format!("sha256:{}", fake_hex(&format!("library/{repo}:{tag}"), 64))
}

/// T16: helm is built and on by default: a walked `charts/a/values.yaml`
/// gets one `helm:values-image` row and is pinned.
#[tokio::test]
async fn helm_runs_on_walked_values_file() {
    let f = start_fakes().await;
    let root = repo("helm-walked");
    write(&root, "charts/a/values.yaml", "image: nginx:1.25\n");
    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stderr, "");
    let pinned = format!("nginx:1.25@{}", hub_digest("nginx", "1.25"));
    assert_eq!(
        std::fs::read_to_string(root.join("charts/a/values.yaml")).unwrap(),
        format!("image: {pinned}\n")
    );
    let rows: Vec<&str> = out
        .stdout
        .lines()
        .filter(|l| l.contains("  helm:values-image  "))
        .collect();
    assert_eq!(rows.len(), 1, "stdout: {}", out.stdout);
    assert!(
        rows[0].starts_with("charts/a/values.yaml:1  helm:values-image  pinned  nginx:1.25 -> "),
        "stdout: {}",
        out.stdout
    );
}

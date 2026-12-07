//! CI variables at the binary level (V1d-2b): groups and policy. A pinned
//! definition and its uses (S1, S3, S8, …), the rows of a group (`variable`,
//! `uses`, the human suffix), skipped groups and their reasons.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use support::{digest_of, run_pass_repo};

/// V1d2b.T21 (S1 minimal): the binary runs the project pass. Two uses of
/// one image variable pin its definition once, as one row; the use sites
/// keep their bytes.
#[test]
fn pass_enabled_pins_definition() {
    let text = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";
    let (out, after) = run_pass_repo(&[(".gitlab-ci.yml", text)], &["gitlab-ci"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let old = "ghcr.io/teamc/golang:1.26";
    let pinned = format!("{old}@{}", digest_of(old));
    assert_eq!(after[".gitlab-ci.yml"], text.replace(old, &pinned));
    let rows: Vec<&str> = (out.stdout.lines())
        .filter(|l| l.contains("  gitlab-ci:"))
        .collect();
    assert_eq!(rows.len(), 1, "{}", out.stdout);
    let suffix = "  ($GO_IMAGE used at .gitlab-ci.yml:4, .gitlab-ci.yml:6)";
    assert!(
        rows[0].starts_with(".gitlab-ci.yml:2  gitlab-ci:image  pinned  ")
            && rows[0].ends_with(suffix),
        "{}",
        out.stdout
    );
}

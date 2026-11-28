//! Adversarial tests at the binary level (V1d-2b Lane X1): wrong-digest
//! routes through aliases, `!reference`, `parallel: matrix` and includes.
//! Every test writes its shape (§G.1 of the V1d-2 plan) into a scratch
//! repo with `support::run_pass_repo`, checks the exact bytes of every file,
//! `support::assert_no_wrong_digest` (D407) and the exit code, and keeps
//! the control job `ctl` pinned. Also the unit tests of those helpers
//! (V1d2b.T1b).
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;

use support::{check_no_wrong_digest, digest_of, run_pass_repo};

const APP: &str = "reg.example.com/app:1.0";

fn files(text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(".gitlab-ci.yml".to_string(), text.to_string())])
}

/// `a: {image: APP}` with `APP` pinned to `digest`.
fn pinned(digest: &str) -> BTreeMap<String, String> {
    files(&format!("a:\n  image: {APP}@{digest}\n"))
}

#[test]
fn assert_no_wrong_digest_rejects_foreign_digest() {
    let before = files(&format!("a:\n  image: {APP}\n"));
    let foreign = pinned(&digest_of("reg.example.com/lib:1.0"));
    let err = check_no_wrong_digest(&before, &foreign, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("is not the digest of")));
    let other_host = pinned(&digest_of("r2.example.com/app:1.0"));
    let err = check_no_wrong_digest(&before, &other_host, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err(), "the host is part of the reference");
    let two = check_no_wrong_digest(
        &before,
        &pinned(&digest_of(APP)),
        &[(".gitlab-ci.yml", 2, &[APP, "reg.example.com/lib:1.0"])],
    );
    assert!(two.is_err_and(|e| e.contains("is read as")));
}

#[test]
fn assert_no_wrong_digest_rejects_unlisted_change() {
    let before = files(&format!("a:\n  image: {APP}\n"));
    let after = pinned(&digest_of(APP));
    let err = check_no_wrong_digest(&before, &after, &[(".gitlab-ci.yml", 1, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("is not listed")));
    let grown = files(&format!("a:\n  image: {APP}\n\n"));
    assert!(check_no_wrong_digest(&before, &grown, &[]).is_err());
    let undigested = files(&format!("a:\n  image: {APP}  # x\n"));
    let err = check_no_wrong_digest(&before, &undigested, &[(".gitlab-ci.yml", 2, &[APP])]);
    assert!(err.is_err_and(|e| e.contains("without a digest")));
}

#[test]
fn assert_no_wrong_digest_accepts_listed_pin() {
    let before = files(&format!("a:\n  image: {APP}\nb:\n  image: {APP}\n"));
    let d = digest_of(APP);
    let after = files(&format!("a:\n  image: {APP}@{d}\nb:\n  image: {APP}\n"));
    let readers: &[(&str, usize, &[&str])] = &[(".gitlab-ci.yml", 2, &[APP, APP])];
    assert_eq!(check_no_wrong_digest(&before, &after, readers), Ok(()));
    assert_eq!(check_no_wrong_digest(&before, &before, &[]), Ok(()));
}

/// The fake of `run_pass_repo` serves `digest_of` per host: a literal
/// image of each of two hosts gets its own digest (today's per-file path).
#[test]
fn run_pass_repo_serves_digest_of() {
    let text = "a:\n  image: r1.example.com/app:1.0\nb:\n  image: r2.example.com/app:1.0\n";
    let (out, after) = run_pass_repo(&[(".gitlab-ci.yml", text)], &["gitlab-ci"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let (r1, r2) = ("r1.example.com/app:1.0", "r2.example.com/app:1.0");
    assert_ne!(digest_of(r1), digest_of(r2));
    let want = format!(
        "a:\n  image: {r1}@{}\nb:\n  image: {r2}@{}\n",
        digest_of(r1),
        digest_of(r2)
    );
    assert_eq!(after[".gitlab-ci.yml"], want);
    let readers: &[(&str, usize, &[&str])] =
        &[(".gitlab-ci.yml", 2, &[r1]), (".gitlab-ci.yml", 4, &[r2])];
    assert_eq!(check_no_wrong_digest(&files(text), &after, readers), Ok(()));
}

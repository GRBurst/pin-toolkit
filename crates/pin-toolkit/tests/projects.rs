//! Projects (P §5, M-P): every git repository the walk finds is its own
//! project with its own `.pin-toolkit.toml` and globs relative to its own
//! root. Loose folders come from `support::group` and `run_group` (the
//! `git_ceiling` test seam, D162).

mod support;

use support::{group, repo, run_group, run_in, write};

/// PT-P12 seam: with the ceiling, a folder inside this repository is loose
/// and its own `.pin-toolkit.toml` is the repo file (without the seam the
/// root would be this repository's worktree).
#[tokio::test]
async fn ceiling_makes_a_loose_folder() {
    let g = group("proj-loose-show");
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\ngitignore = false\n",
    );
    let out = run_group(&g, &["pin-toolkit", "config", "show"], &[], |_| {}).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert!(
        out.stdout
            .contains("# config.repo-file = \".pin-toolkit.toml\""),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("walk.gitignore = false"),
        "{}",
        out.stdout
    );
}

/// D162, review L3: the real process carries no seam.
#[test]
fn from_os_has_no_seams() {
    let p = pin_toolkit::Process::from_os().unwrap();
    assert!(p.git_ceiling.is_none());
}

/// D162, review L3: `GIT_CEILING_DIRECTORIES` does not reach the seam.
#[tokio::test]
async fn ceiling_env_var_is_ignored() {
    let r = repo("proj-ceiling-env");
    write(
        &r,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\ngitignore = false\n",
    );
    std::fs::create_dir_all(r.join("sub")).unwrap();
    let cwd = r.join("sub");
    let argv = ["pin-toolkit", "config", "show"];
    let plain = run_in(&cwd, &argv, &[]).await;
    let ceiled = run_in(
        &cwd,
        &argv,
        &[("GIT_CEILING_DIRECTORIES", r.to_str().unwrap())],
    )
    .await;
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert!(
        plain.stdout.contains("walk.gitignore = false"),
        "{}",
        plain.stdout
    );
    assert_eq!(ceiled.stdout, plain.stdout);
}

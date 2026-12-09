//! Checkpoint-review fixes for group configs (M-G, T22a–T22e): the
//! messages of `--no-config` and `--config` (L2), the trusted-folder
//! lenient warning (L3) and the `trusted-groups` error texts (N1). Scratch
//! homes and runs come from `support`, as in `group_config.rs`.
#![cfg(feature = "gitlab-ci")]

mod support;

use std::path::{Path, PathBuf};

use pin_toolkit::Output;
use support::{global_toml, home_env, home_tree, run_group, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A global config trusting `~/projects` (G).
const TRUSTED: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n";

/// A repository at `dir` (`.git`) whose CI file uses `image`.
fn repo_at(dir: &Path, image: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(dir, ".gitlab-ci.yml", &format!("image: {image}\n"));
    dir.to_path_buf()
}

/// `pin-toolkit argv` in `cwd` with `home` as `$HOME` (`CI` empty, plus
/// `extra`), Docker Hub answered by a fake.
async fn run(cwd: &Path, argv: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    let server = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+/manifests/.+$"))
        .respond_with(ResponseTemplate::new(200).insert_header(
            "docker-content-digest",
            "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ))
        .mount(&server)
        .await;
    let mut vars = home_env(home, "");
    vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut all = vec!["pin-toolkit"];
    all.extend_from_slice(argv);
    run_group(
        cwd,
        &all,
        &pairs,
        support::fakes(server.uri(), server.uri()),
    )
    .await
}

/// T22b (L2, D537, K D131): `--no-config` drops the trusted group file
/// of the project; the warning names its count and its shown path.
#[tokio::test]
async fn no_config_names_dropped_group_files() {
    let (_dir, home) = home_tree("cp-no-config");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nstyle = \"off\"\n",
    );
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["--no-config"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("--no-config bypasses 1 group config file: ../.pin-toolkit.toml"),
        "{}",
        out.stderr
    );
}

/// T22b: `--config` with a named file drops the group file the same way.
#[tokio::test]
async fn config_names_dropped_group_files() {
    let (_dir, home) = home_tree("cp-config");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nstyle = \"off\"\n",
    );
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(&a, "alt.toml", "version = 1\n");

    let out = run(&a, &["--config", "alt.toml"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("--config bypasses 1 group config file: ../.pin-toolkit.toml"),
        "{}",
        out.stderr
    );
}

/// T22b: no group file, nothing dropped, no bypass line for groups.
#[tokio::test]
async fn no_group_file_no_group_bypass_line() {
    let (_dir, home) = home_tree("cp-no-group");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["--no-config"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("group config"), "{}", out.stderr);
}

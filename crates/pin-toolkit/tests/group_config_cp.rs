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

/// T22b (L2, D537, D597 amended): `--no-config` reads no global file, so
/// it names no group file: the trusted folder's file is not dropped, the
/// run prints no group warning.
#[tokio::test]
async fn no_config_names_no_group_files() {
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
    assert!(!out.stderr.contains("group config"), "{}", out.stderr);
}

/// D597 amended: `--no-config` does not touch the global file. Unreadable
/// (mode 000), it causes neither an error nor a warning.
#[cfg(unix)]
#[tokio::test]
async fn no_config_does_not_read_global_file() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, home) = home_tree("cp-no-config-unreadable");
    let global = global_toml(&home, TRUSTED);
    std::fs::set_permissions(&global, std::fs::Permissions::from_mode(0o000)).unwrap();
    let g = home.join("projects");
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nstyle = \"off\"\n",
    );
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["--no-config"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.is_empty(), "{}", out.stderr);
}

/// T22b: `--config` with a named file drops the group file; the global
/// file is read there, so the warning names it.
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

/// T22c (L3, D592, V1d-2a Q2): a trusted loose root's own file is the
/// repository layer, so its `strict-resolution = false` gets the once-per-run
/// lenient warning a repository file gets, naming the file as shown.
#[tokio::test]
async fn loose_root_lenient_strict_warns() {
    let (_dir, home) = home_tree("cp-loose-lenient");
    global_toml(&home, TRUSTED);
    let x = home.join("projects").join("x");
    std::fs::create_dir_all(&x).unwrap();
    write(&x, ".gitlab-ci.yml", "image: alpine:3.19\n");
    write(
        &x,
        ".pin-toolkit.toml",
        "version = 1\nstrict-resolution = false\n",
    );

    let out = run(&x, &["--dry-run"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let line = "pin-toolkit: warning: .pin-toolkit.toml: strict-resolution = false (repository \
                config): an include glob that matches nothing includes nothing\n";
    assert!(out.stderr.contains(line), "{}", out.stderr);
}

/// T22d (N1, K echo rule): a `trusted-groups` entry that is not a folder
/// below `$HOME` is named by its key and index; its value is not echoed.
#[tokio::test]
async fn trusted_groups_error_names_index_not_value() {
    let (_dir, home) = home_tree("cp-n1-run");
    global_toml(
        &home,
        "version = 1\ntrusted-groups = [\"/etc/s3cr3t-cp\"]\n",
    );
    let repo = repo_at(&home.join("repo"), "alpine:3.19");

    let out = run(&repo, &[], &home, &[]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("trusted-groups[0] must be a folder below $HOME"),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("s3cr3t"), "{}", out.stderr);
}

/// T22d: the form check (`global::parse`) names the key and index too.
#[tokio::test]
async fn trusted_groups_form_error_names_index_not_value() {
    let (_dir, home) = home_tree("cp-n1-form");
    global_toml(
        &home,
        "version = 1\ntrusted-groups = [\"~/ok\", \"relative/cp-x\"]\n",
    );
    let repo = repo_at(&home.join("repo"), "alpine:3.19");

    let out = run(&repo, &[], &home, &[]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("trusted-groups[1] must be a folder below $HOME"),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("cp-x"), "{}", out.stderr);
}

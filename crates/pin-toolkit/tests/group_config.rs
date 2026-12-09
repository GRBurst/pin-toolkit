//! Group configs (P §6.1–§6.5, M-G): `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project, outside CI. The scratch home
//! comes from `support::home_tree`, the run's env from `support::home_env`.

mod support;

use std::path::{Path, PathBuf};

use pin_toolkit::Output;
use support::{global_toml, home_env, home_tree, run_group, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A global config trusting `~/projects` (G).
const TRUSTED: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n";
/// A group or repository file setting `pin.style`.
fn style(s: &str) -> String {
    format!("version = 1\n[pin]\nstyle = \"{s}\"\n")
}

/// The digest the registry fake serves for every manifest.
const DIGEST: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// A repository at `dir` (`.git`) whose CI file uses `image`.
fn repo_at(dir: &Path, image: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(dir, ".gitlab-ci.yml", &format!("image: {image}\n"));
    dir.to_path_buf()
}

fn ci_file(root: &Path) -> String {
    std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap()
}

/// `pin-toolkit argv` in `cwd` with `home` as `$HOME` (`CI` empty, plus
/// `extra`), `.git` lookups stopped at the scratch root (loose folders
/// stay loose), Docker Hub answered by a fake serving [`DIGEST`].
async fn run(cwd: &Path, argv: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    let server = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+/manifests/.+$"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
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

/// PT-G1 (P §6.1, §6.2): a trusted group's file applies to every
/// repository below it; a repository's own file overrides it.
#[tokio::test]
async fn group_applies_repo_overrides() {
    let (_dir, home) = home_tree("group-applies");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(&a, ".pin-toolkit.toml", &style("digest"));
    let b = repo_at(&g.join("b"), "node:20");

    let out = run(&g, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        format!("image: alpine:3.19@{DIGEST}\n"),
        "{}",
        out.stderr
    );
    assert_eq!(ci_file(&b), "image: node:20\n", "{}", out.stderr);

    let out = run(&b, &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let s = &out.stdout;
    assert!(s.contains("pin.style = \"off\"  # group\n"), "{s}");
    let files = "# config.group-files = [\"../.pin-toolkit.toml\"]  # group\n";
    assert!(s.contains(files), "{s}");
    let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
    assert!(
        out.stdout.contains("pin.style = \"digest\"  # repo\n"),
        "{}",
        out.stdout
    );
}

/// D595: a repository reached through a symbolic link to its parent
/// folder (`link -> home/projects`), by an explicit path or as the cwd,
/// still gets its group's file: the root is canonicalised once and the
/// group file opened beneath the canonical folders (no link refused).
#[cfg(unix)]
#[tokio::test]
async fn group_config_through_symlinked_parent() {
    let (dir, home) = home_tree("group-symlinked-parent");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let b = repo_at(&g.join("b"), "node:20");
    let link = dir.join("link");
    std::os::unix::fs::symlink(&g, &link).unwrap();

    let out = run(&dir, &["link/b/.gitlab-ci.yml"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("symbolic link"), "{}", out.stderr);
    assert_eq!(ci_file(&b), "image: node:20\n", "{}", out.stderr);

    let out = run(&link.join("b"), &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("pin.style = \"off\"  # group\n"),
        "{}",
        out.stdout
    );
}

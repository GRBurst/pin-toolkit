//! Opt-in live smoke of the real binary (real Docker Hub, T30). Gate:
//! `PIN_CI_LIVE=1 cargo test -p pin-toolkit --test live`. Without the env
//! var it prints a notice and passes without doing anything.
#![cfg(feature = "gitlab-ci")]

mod support;

use std::path::Path;
use std::process::{Command, Output};

/// `pin-toolkit args…` in `cwd` with an empty environment (`HOME` = `cwd`,
/// so no machine credential or `PIN_TOOLKIT_*` setting takes part).
fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pin-toolkit"))
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("HOME", cwd)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `image: alpine:3.20@sha256:<64 hex>\n` — C1 pins inline, without a
/// trailing comment (PR-M8).
fn is_pinned_alpine(file: &str) -> bool {
    file.strip_prefix("image: alpine:3.20@sha256:")
        .and_then(|rest| rest.strip_suffix('\n'))
        .is_some_and(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

#[test]
fn live_pins_public_image() {
    if std::env::var("PIN_CI_LIVE").is_err() {
        eprintln!("SKIP live (set PIN_CI_LIVE=1)");
        return;
    }
    let root = support::repo("live-pin");
    support::write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = run(&root, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {stdout}\nstderr: {}",
        text(&out.stderr)
    );
    let file = std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap();
    assert!(is_pinned_alpine(&file), "{file:?}");
    let row = stdout.lines().next().unwrap_or_default();
    assert!(
        row.starts_with(".gitlab-ci.yml:1  gitlab-ci:image  pinned  alpine:3.20 -> ")
            && row.ends_with("  # alpine:3.20"),
        "{stdout}"
    );

    let out = run(&root, &["--check"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "--check after the pin: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        file
    );
}

/// M7 (C5): a public OCI chart in a script line is pinned
/// `…/argo-cd@sha256:<64 hex> --version 5.43.0`; `--check` then exits 0.
#[test]
fn live_pins_public_chart() {
    if std::env::var("PIN_CI_LIVE").is_err() {
        eprintln!("SKIP live (set PIN_CI_LIVE=1)");
        return;
    }
    let root = support::repo("live-chart");
    let chart = "oci://ghcr.io/argoproj/argo-helm/argo-cd";
    support::write(
        &root,
        ".gitlab-ci.yml",
        &format!("script:\n  - helm template a {chart} --version 5.43.0\n"),
    );
    let out = run(&root, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let file = std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap();
    let pinned = file
        .strip_prefix(&format!("script:\n  - helm template a {chart}@sha256:"))
        .and_then(|rest| rest.strip_suffix(" --version 5.43.0\n"))
        .is_some_and(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        });
    assert!(pinned, "{file:?}");

    let out = run(&root, &["--check"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "--check after the pin: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        file
    );
}

/// M8a (H3): a values file's image map without a digest key is pinned
/// `tag: "3.20@sha256:<64 hex>"` (`values.tag-digest` default); `--check`
/// then exits 0.
#[cfg(feature = "helm")]
#[test]
fn live_helm_values_pin() {
    if std::env::var("PIN_CI_LIVE").is_err() {
        eprintln!("SKIP live (set PIN_CI_LIVE=1)");
        return;
    }
    let root = support::repo("live-helm-values");
    let head = "image:\n  repository: library/alpine\n";
    support::write(&root, "values.yaml", &format!("{head}  tag: \"3.20\"\n"));
    let out = run(&root, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let file = std::fs::read_to_string(root.join("values.yaml")).unwrap();
    let pinned = file
        .strip_prefix(&format!("{head}  tag: \"3.20@sha256:"))
        .and_then(|rest| rest.strip_suffix("\"\n"))
        .is_some_and(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        });
    assert!(pinned, "{file:?}");

    let out = run(&root, &["--check"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "--check after the pin: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("values.yaml")).unwrap(),
        file
    );
}

/// V1e1a.T42: `--api-includes` reads one file of a real GitLab project
/// through the Files API. Opt-in and not gating: runs only with
/// `PIN_CI_LIVE=1` and `PIN_CI_LIVE_GITLAB_PROJECT=<group>/<project>` (a
/// project whose files an anonymous request can read); optional
/// `PIN_CI_LIVE_GITLAB_HOST` (default `gitlab.com`) and
/// `PIN_CI_LIVE_GITLAB_FILE` (default `.gitlab-ci.yml`). The global config
/// allows remote reads for the project's top-level group only.
#[test]
#[ignore = "live: PIN_CI_LIVE=1 and PIN_CI_LIVE_GITLAB_PROJECT"]
fn live_follow_api() {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if var("PIN_CI_LIVE").is_none() {
        eprintln!("SKIP live (set PIN_CI_LIVE=1)");
        return;
    }
    let Some(project) = var("PIN_CI_LIVE_GITLAB_PROJECT") else {
        eprintln!("SKIP live (set PIN_CI_LIVE_GITLAB_PROJECT=<group>/<project>)");
        return;
    };
    let host = var("PIN_CI_LIVE_GITLAB_HOST").unwrap_or_else(|| "gitlab.com".into());
    let file = var("PIN_CI_LIVE_GITLAB_FILE").unwrap_or_else(|| ".gitlab-ci.yml".into());
    let group = project.split('/').next().unwrap_or_default();
    let root = support::repo("live-follow-api");
    support::write(
        &root,
        ".config/pin-toolkit/config.toml",
        &format!(
            "version = 1\n[hosts.\"{host}\"]\nkind = \"gitlab\"\nremote-read-paths = [\"{group}/\"]\n"
        ),
    );
    // A `gitlab.com` primary is not "explicit" (D40): the include's server
    // (`$CI_SERVER_FQDN`) comes from the origin remote, a listed GitLab host.
    support::origin(&root, &format!("https://{host}/{project}.git"));
    let hosts = format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{host}\"]\n");
    support::write(&root, ".pin-toolkit.toml", &hosts);
    let ci = format!(
        "include:\n  - project: {project}\n    file: {file}\nvariables:\n  TAG: \"3.20\"\napp:\n  image: alpine:$TAG\n"
    );
    support::write(&root, ".gitlab-ci.yml", &ci);
    let argv = [
        "-v",
        "--dry-run",
        "--gitlab-host",
        host.as_str(),
        "--api-includes",
    ];
    let out = run(&root, &argv);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    // The file was read: nothing says that include was not (D442, row 82).
    // Its own nested includes may well be refused, so only its label counts.
    let all = format!("{stdout}{stderr}");
    let label = format!("include {project}:{file} ");
    for bad in [
        "could not be read",
        "is not read",
        "is not followed",
        "cannot be followed",
    ] {
        assert!(!all.contains(&format!("{label}{bad}")), "{bad}: {all}");
    }
    // ...and the run file's `$TAG` has its row, pinned or skipped because
    // the followed file also reads it (S21).
    let row = stdout.lines().find(|l| l.contains("gitlab-ci:image"));
    let row = row.unwrap_or_else(|| panic!("no image row: {all}"));
    assert!(
        row.starts_with(".gitlab-ci.yml:") && row.contains("alpine:$TAG"),
        "{row}"
    );
}

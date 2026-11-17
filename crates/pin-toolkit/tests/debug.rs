//! `--debug` / `PIN_TOOLKIT_DEBUG` end to end (M5a, design §5): debug
//! lines go to stderr only, first and prefixed, and never carry a secret.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Fakes, start_fakes};
use pin_toolkit::{Output, Process, main_with};
use support::{args, fakes, repo, run_tuned, write};

const PREFIX: &str = "pin-toolkit: debug: ";
const DEBUG: &str = "PIN_TOOLKIT_DEBUG";

/// A scratch repo with one image reference.
fn one_image(name: &str) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", "job:\n  image: alpine:3.20\n");
    root
}

/// A reference whose registry refuses the connection at once (no fakes,
/// no network): one `http HEAD … -> error: …` line.
const REFUSED: &str = "job:\n  image: 127.0.0.1:1/x:1\n";
const REFUSED_LINE: &str =
    "pin-toolkit: debug: http HEAD https://127.0.0.1:1/v2/x/manifests/1 -> error: ";

/// `pin-toolkit --dry-run {extra}` in `root` against the fakes.
async fn dry(f: &Fakes, root: &Path, extra: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut argv = vec!["pin-toolkit", "--dry-run"];
    argv.extend(extra);
    run_tuned(root, &argv, vars, fakes(f.registry.uri(), f.gitlab.uri())).await
}

#[tokio::test]
async fn debug_off_by_default() {
    let f = start_fakes().await;
    let root = one_image("debug-off");
    for vars in [&[][..], &[(DEBUG, "0")], &[(DEBUG, "")]] {
        let out = dry(&f, &root, &[], vars).await;
        assert_eq!(out.code, 0, "{vars:?}: {}", out.stderr);
        assert!(!out.stderr.contains("debug:"), "{vars:?}: {}", out.stderr);
    }
}

#[tokio::test]
async fn debug_flag_prints_http_lines() {
    let f = start_fakes().await;
    let root = one_image("debug-flag");
    let out = dry(&f, &root, &["--debug"], &[("PIN_TOOLKIT_FOO", "1")]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains(&format!("{PREFIX}http HEAD ")),
        "{}",
        out.stderr
    );
    // Collected lines come first, before the other stderr lines.
    assert!(out.stderr.starts_with(PREFIX), "{}", out.stderr);
    assert!(
        out.stderr
            .ends_with("pin-toolkit: ignoring unknown environment variable PIN_TOOLKIT_FOO\n"),
        "{}",
        out.stderr
    );
    let mut lines = out.stderr.lines();
    lines.next_back();
    assert!(lines.all(|l| l.starts_with(PREFIX)), "{}", out.stderr);
}

#[tokio::test]
async fn debug_env_equals_flag() {
    let f = start_fakes().await;
    let root = one_image("debug-env");
    let flag = dry(&f, &root, &["--debug"], &[]).await;
    assert!(flag.stderr.contains("http HEAD "), "{}", flag.stderr);
    for v in ["1", "true"] {
        let env = dry(&f, &root, &[], &[(DEBUG, v)]).await;
        assert_eq!(env, flag, "{DEBUG}={v}");
    }
}

#[tokio::test]
async fn debug_bad_env_exit_2() {
    let f = start_fakes().await;
    let root = one_image("debug-bad-env");
    let out = dry(&f, &root, &[], &[(DEBUG, "maybe")]).await;
    assert_eq!(
        out,
        Output {
            stdout: String::new(),
            stderr: format!(
                "pin-toolkit: {DEBUG}: expected a boolean (1/0, true/false, yes/no, on/off), got \"maybe\"\n"
            ),
            code: 2,
        }
    );
}

#[tokio::test]
async fn stdout_identical_with_debug() {
    let f = start_fakes().await;
    let root = one_image("debug-stdout");
    for extra in [&[][..], &["--json"]] {
        let plain = dry(&f, &root, extra, &[]).await;
        let mut argv = extra.to_vec();
        argv.push("--debug");
        let debug = dry(&f, &root, &argv, &[]).await;
        assert!(!plain.stdout.is_empty(), "{extra:?}");
        assert_eq!(debug.stdout, plain.stdout, "{extra:?}");
        assert_eq!(debug.code, plain.code, "{extra:?}");
    }
    // Not a configuration field: `config show` is unchanged.
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let plain = run_tuned(&root, &show, &[], |_| {}).await;
    let debug = run_tuned(
        &root,
        &[&show[..], &["--debug"]].concat(),
        &[(DEBUG, "1")],
        |_| {},
    )
    .await;
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert_eq!(debug, plain);
}

/// The binary streams the lines (`DebugOut::Live`): each reaches its
/// stderr exactly once, none reaches stdout.
#[test]
fn binary_streams_debug_to_stderr() {
    let root = repo("debug-binary");
    write(&root, ".gitlab-ci.yml", REFUSED);
    let out = Command::new(env!("CARGO_BIN_EXE_pin-toolkit"))
        .args(["--dry-run", "--debug"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(stdout.contains("unresolved"), "{stdout}");
    assert!(!stdout.contains("debug:"), "{stdout}");
    assert_eq!(stderr.matches(REFUSED_LINE).count(), 1, "{stderr}");
}

/// `main_with` writes the lines itself, as they occur: its `Output` holds
/// none of them.
#[test]
fn main_with_writes_lines_live() {
    let root = repo("debug-main-with");
    write(&root, ".gitlab-ci.yml", REFUSED);
    let out = main_with(Process {
        args: args(&["pin-toolkit", "--dry-run", "--debug"]),
        env: Default::default(),
        cwd: root,
    });
    assert!(out.stdout.contains("unresolved"), "{}", out.stdout);
    assert!(!out.stderr.contains("debug:"), "{}", out.stderr);
}

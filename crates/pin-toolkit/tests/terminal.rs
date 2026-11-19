//! Review M5 P1 (security): repository content never reaches the terminal
//! with a raw control or bidi character. The human report, the per-file
//! error lines, walk warnings and fatal errors escape them visibly
//! (`\u{1b}`); the JSON report keeps serde's escaping.
#![cfg(feature = "gitlab-ci")]

mod support;

use pin_toolkit::Output;
use support::{repo, run_in, write};

/// An OSC title write (ESC ] 0 ; … BEL) in a YAML double-quoted scalar.
const EVIL: &str = "job:\n  image: \"evil\\e]0;PWNED\\a.example/x:1\"\n";

/// No raw ESC, BEL, CR or bidi override on either stream.
fn assert_no_raw_controls(out: &Output) {
    for (name, text) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
        for c in ['\x1b', '\x07', '\r', '\u{202e}'] {
            assert!(!text.contains(c), "{name} has raw {c:?}: {text:?}");
        }
    }
}

#[tokio::test]
async fn report_and_errors_escape_repository_controls() {
    let root = repo("terminal-report");
    write(&root, ".gitlab/ci/e\x1b]0;F\x07.yml", EVIL);
    write(&root, ".gitlab/ci/bad\u{202e}.yml", "job: [\n");
    write(&root, ".gitignore", "w\x1b]0;W\x07[z-a]\n");
    let out = run_in(&root, &["pin-toolkit", "--dry-run"], &[]).await;
    assert_no_raw_controls(&out);
    for want in [
        ".gitlab/ci/e\\u{1b}]0;F\\u{7}.yml:2  gitlab-ci:image  ",
        "# evil\\u{1b}]0;PWNED\\u{7}.example/x:1\n",
    ] {
        assert!(out.stdout.contains(want), "{want}: {}", out.stdout);
    }
    for want in [
        "pin-toolkit: .gitlab/ci/bad\\u{202e}.yml:",
        "pin-toolkit: warning: .gitignore:1: ",
        "w\\u{1b}]0;W\\u{7}[z-a]",
    ] {
        assert!(out.stderr.contains(want), "{want}: {}", out.stderr);
    }
    // One line per file error, warning and row: no forged lines.
    assert!(
        out.stderr.lines().all(|l| l.starts_with("pin-toolkit: ")),
        "{}",
        out.stderr
    );

    // The JSON report is unchanged: serde escapes the values itself.
    let json = run_in(&root, &["pin-toolkit", "--dry-run", "--json"], &[]).await;
    assert!(
        json.stdout
            .contains(r#""reference": "evil\u001b]0;PWNED\u0007.example/x:1""#),
        "{}",
        json.stdout
    );
}

/// A repo file's error is its project's (P §5.8, PD5): stdout carries the
/// empty report, stderr the escaped error.
#[tokio::test]
async fn fatal_errors_escape_repository_controls() {
    for (tag, toml) in [
        (
            "value",
            "version = 1\n[plugins.gitlab-ci]\nimage-paths = [\"a\\u001B]0;x\\u0007 b\"]\n",
        ),
        ("syntax", "version = 1\nx = \"\x1b]0;T\x07\"\n"),
    ] {
        let root = repo(&format!("terminal-fatal-{tag}"));
        write(&root, ".gitlab-ci.yml", "job:\n  image: alpine:3.20\n");
        write(&root, ".pin-toolkit.toml", toml);
        let out = run_in(&root, &["pin-toolkit", "--dry-run"], &[]).await;
        assert_eq!(out.code, 2, "{tag}: {}", out.stderr);
        assert_eq!(
            out.stdout, "pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n",
            "{tag}"
        );
        assert_no_raw_controls(&out);
        // D124 / decision 17: neither a TOML error nor a rejected value
        // echoes the file's text, so the control text is absent.
        assert!(!out.stderr.contains("]0;"), "{tag}: {}", out.stderr);
    }
}

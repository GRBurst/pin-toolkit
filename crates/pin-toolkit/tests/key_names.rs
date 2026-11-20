//! Old-name guard (plan K, §D.6, D118): the renamed config keys and
//! environment variables must not survive in production sources, in the
//! nix modules or in README.md. Test modules and `tests/` are not scanned:
//! they assert that the old names are rejected.

use std::fs;
use std::path::{Path, PathBuf};

/// Patterns for production Rust sources and, in full, for `nix/*.nix`.
const SRC: &[&str] = &[
    "release_age.",
    "[release_age]",
    "moved_tags.",
    "[moved_tags]",
    "[update]",
    "`update.enabled`",
    "\"update.enabled",
    "`update.major`",
    "\"update.major",
    "\"release-age.",
    "PIN_TOOLKIT_MOVED_GIT",
    "PIN_TOOLKIT_MOVED_IMAGE",
    "PIN_TOOLKIT_MOVED_FLOATING",
    "PIN_TOOLKIT_MOVED_*",
    // `tag-digest` is a key again (M8a, D142); `oci-digest` stays gone (M8c).
    "oci-digest",
    // The per-kind switches are gone (M-C.T33); `--pin` and `[[pin.rules]]`
    // replace them (M-C.T39).
    "--kind",
    "kinds = {",
];

/// Extra patterns for the documentation-like files (nix, README.md).
const DOCS: &[&str] = &[
    "release-age.",
    "git_exact",
    "image_exact",
    "min_days",
    "update.enabled",
    "update.major",
    "\"release_age\"",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.extension().is_some_and(|e| e == ext) {
            out.push(p);
        }
    }
}

/// `file:line: pattern` for each pattern in `patterns` found in the lines
/// of `text` before the first line equal to `stop` (all of it for `None`).
fn hits(name: &str, text: &str, stop: Option<&str>, patterns: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if stop == Some(line) {
            break;
        }
        for p in patterns {
            if line.contains(p) {
                found.push(format!("{name}:{}: {p}", i + 1));
            }
        }
    }
    found
}

/// Every hit in `crates/*/src/**/*.rs` (up to the first column-0
/// `#[cfg(test)]`), `nix/*.nix` and `README.md` (whole files); counts of
/// the Rust, nix and README files read.
fn scan(root: &Path) -> (Vec<String>, usize, usize, usize) {
    let mut found = Vec::new();
    let mut src = Vec::new();
    let mut crates: Vec<_> = fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    crates.sort();
    for dir in &crates {
        files(dir, "rs", &mut src);
    }
    for p in &src {
        let text = fs::read_to_string(p).unwrap();
        let name = p.strip_prefix(root).unwrap().display().to_string();
        found.extend(hits(&name, &text, Some("#[cfg(test)]"), SRC));
    }
    let mut nix = Vec::new();
    files(&root.join("nix"), "nix", &mut nix);
    let both: Vec<&str> = SRC.iter().chain(DOCS).copied().collect();
    for p in &nix {
        let text = fs::read_to_string(p).unwrap();
        let name = p.strip_prefix(root).unwrap().display().to_string();
        found.extend(hits(&name, &text, None, &both));
    }
    let mut readme = 0;
    if let Ok(text) = fs::read_to_string(root.join("README.md")) {
        readme += 1;
        found.extend(hits("README.md", &text, None, &both));
    }
    (found, src.len(), nix.len(), readme)
}

#[test]
fn no_old_key_names() {
    let (found, src, nix, readme) = scan(&workspace());
    assert!(src >= 1, "no Rust source read: the guard is vacuous");
    assert!(nix >= 1, "no nix file read: the guard is vacuous");
    assert_eq!(readme, 1, "README.md not read: the guard is vacuous");
    assert!(
        found.is_empty(),
        "old key names left (docs/plans/k-config-consolidation.md §D.6):\n{}",
        found.join("\n")
    );
}

#[test]
fn guard_cuts_at_the_first_column_zero_cfg_test_only() {
    let text = "a\n    #[cfg(test)]\nrelease_age.x\n#[cfg(test)]\nrelease_age.y\n";
    assert_eq!(
        hits("f", text, Some("#[cfg(test)]"), SRC),
        ["f:3: release_age."]
    );
}

//! PT-D1 (P §7.3, D160): the README block between `<!-- defaults:begin -->`
//! and `<!-- defaults:end -->` (under "`config show`") is exactly what
//! `pin-toolkit config show` prints with no configuration file and an empty
//! environment, in the default build. A changed default (`defaults.rs`, a
//! `pin_core::keys` row) or a new key fails here until the block is updated.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

const README: &str = "../../README.md";
const BEGIN: &str = "<!-- defaults:begin -->";
const END: &str = "<!-- defaults:end -->";

/// The README text between the markers without the fence lines.
fn block() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(README);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let start = text.find(BEGIN).expect("README: no defaults block") + BEGIN.len();
    let len = text[start..].find(END).expect("README: no defaults block");
    let inner = text[start..start + len].trim_matches('\n');
    let body = inner
        .strip_prefix("```toml\n")
        .and_then(|b| b.strip_suffix("```"))
        .unwrap_or_else(|| panic!("README: the defaults block is no ```toml fence:\n{inner}"));
    body.to_string()
}

#[tokio::test]
async fn readme_defaults_block_equals_config_show() {
    let root = support::repo("readme-defaults-block");
    let out = support::run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "config show");
    let block = block();
    assert!(
        block == out.stdout,
        "README defaults block differs from `config show`\n--- README ---\n{block}--- got ---\n{}",
        out.stdout
    );
}

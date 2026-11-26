//! V1a.T8 (§10 "spans equal scan's for every scalar"; §E P-tree): `yaml::tree`
//! agrees with `yaml::scan` over every fixture of this crate.

use std::path::Path;

use pin_core::test_support::tree_matches_scan;

#[test]
fn tree_matches_scan_over_fixtures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    // crlf, multidoc and update have no template.
    tree_matches_scan(&dir, 8, 3);
}

//! V1a.T8 (§10 "spans equal scan's for every scalar"; §E P-tree): `yaml::tree`
//! agrees with `yaml::scan` over every fixture of this crate.

use std::ops::Range;
use std::path::{Path, PathBuf};

use pin_core::yaml::{Node, ScalarRef, ScanOpts, Tree, scan, tree};

/// Every Map and Seq id of a tree, pre-order.
fn collection_ids(t: &Tree, out: &mut Vec<usize>) {
    match t {
        Tree::Map { id, entries, .. } => {
            out.push(*id);
            entries.iter().for_each(|e| collection_ids(&e.value, out));
        }
        Tree::Seq { id, items, .. } => {
            out.push(*id);
            items.iter().for_each(|i| collection_ids(i, out));
        }
        Tree::Scalar(_) | Tree::Alias { .. } | Tree::Tagged { .. } => {}
    }
}

/// Every key of a tree whose token is plain (not quoted): its text is its token.
fn plain_keys_match_tokens(t: &Tree, text: &str) {
    match t {
        Tree::Map { entries, .. } => {
            for e in entries {
                if let Some(k) = &e.key.text {
                    let raw = &text[e.key.span.clone()];
                    if !raw.starts_with(['\'', '"']) {
                        assert_eq!(raw, k, "key {k:?} at {:?}", e.key.span);
                    }
                }
                plain_keys_match_tokens(&e.value, text);
            }
        }
        Tree::Seq { items, .. } => items.iter().for_each(|i| plain_keys_match_tokens(i, text)),
        Tree::Scalar(_) | Tree::Alias { .. } | Tree::Tagged { .. } => {}
    }
}

fn fixture_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files
}

const MIN_FILES: usize = 20;
const MIN_OK: usize = 21; // every gitlab-ci fixture scans (fixture_snapshots pins them)

#[test]
fn tree_matches_scan_over_fixtures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let files = fixture_files(&dir);
    assert!(files.len() >= MIN_FILES, "fixtures: {}", files.len());
    let mut ok = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        let name = f.display();
        let want = scan(&text, ScanOpts::default());
        let got = tree(&text);
        let Ok(nodes) = want else {
            assert_eq!(got.err(), want.err(), "{name}");
            continue;
        };
        ok += 1;
        let docs = got.unwrap_or_else(|e| panic!("{name}: tree failed: {e:?}"));
        let roots: Vec<&Tree> = docs.iter().filter_map(|d| d.root.as_ref()).collect();
        let want_scalars: Vec<&ScalarRef> = nodes
            .iter()
            .filter_map(|n| match n {
                Node::Scalar(r) => Some(r),
                _ => None,
            })
            .collect();
        let got_scalars: Vec<&ScalarRef> = roots.iter().flat_map(|t| t.scalars()).collect();
        assert_eq!(got_scalars, want_scalars, "{name}: scalars");
        let want_aliases: Vec<(usize, Range<usize>)> = nodes
            .iter()
            .filter_map(|n| match n {
                Node::Alias { id, span, .. } => Some((*id, span.clone())),
                _ => None,
            })
            .collect();
        let got_aliases: Vec<(usize, Range<usize>)> =
            roots.iter().flat_map(|t| t.aliases()).collect();
        assert_eq!(got_aliases, want_aliases, "{name}: aliases");
        let mut ids = Vec::new();
        roots.iter().for_each(|t| collection_ids(t, &mut ids));
        for s in &got_scalars {
            assert!(
                s.parent == 0 || ids.contains(&s.parent),
                "{name}: parent {} of {:?}",
                s.parent,
                s.path
            );
        }
        roots.iter().for_each(|t| plain_keys_match_tokens(t, &text));
    }
    assert!(ok >= MIN_OK, "{ok} of {} fixtures are Ok", files.len());
}

//! Shared test code: the crates' `tree_parity` tests (V1a.T8, V1b.T5;
//! D312), the `yaml::tree` / `yaml::scan` agreement over a fixtures
//! directory; and the `ProjectFiles` contract every implementation runs
//! (D358). `repo`: git repositories built in process (D659).

#[cfg(feature = "local")]
pub mod repo;

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::files::{ProjectFile, ProjectFiles};
use crate::origin::FileId;
use crate::yaml::{Node, ScalarRef, ScanOpts, Tree, scan, tree};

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

/// `yaml::tree` agrees with `yaml::scan` over every file of `dir`: at least
/// `min_files` files, and at least `min_ok` of them scan.
pub fn tree_matches_scan(dir: &Path, min_files: usize, min_ok: usize) {
    let files = fixture_files(dir);
    assert!(files.len() >= min_files, "fixtures: {}", files.len());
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
    assert!(ok >= min_ok, "{ok} of {} fixtures are Ok", files.len());
}

/// One file of the [`files_contract`] project (§F.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub rel: &'static str,
    pub text: &'static str,
    /// A run file: walked by the run.
    pub run: bool,
    /// Ignored by `.gitignore`: `get` serves it, `glob` skips it (VD29).
    pub ignored: bool,
}

const fn entry(rel: &'static str, text: &'static str, run: bool, ignored: bool) -> Entry {
    Entry {
        rel,
        text,
        run,
        ignored,
    }
}

/// Run `a.yml`, `ci/b.yml`; repository `ci/c.yml`, `ci/d/e.yml`, `x.yml`;
/// ignored `ci/ign.yml`.
const ENTRIES: [Entry; 6] = [
    entry("a.yml", "a: 1\n", true, false),
    entry("ci/b.yml", "b: 2\n", true, false),
    entry("ci/c.yml", "c: 3\n", false, false),
    entry("ci/d/e.yml", "e: 4\n", false, false),
    entry("x.yml", "x: 5\n", false, false),
    entry("ci/ign.yml", "i: 6\n", false, true),
];

/// The [`ProjectFiles`] contract (its trait doc) as one executable check
/// (D358): `build` makes the implementation under test over the entries,
/// once per case.
pub fn files_contract<F: ProjectFiles>(build: impl Fn(&[Entry]) -> F) {
    run_files_in_order(&build(&ENTRIES));
    get_serves_files(&build(&ENTRIES));
    get_refuses(&build(&ENTRIES));
    get_is_stable(&build(&ENTRIES));
    glob_matches(&build(&ENTRIES));
    file_by_id(&build(&ENTRIES));
}

fn text_of(f: &ProjectFile) -> &str {
    f.text.as_deref().expect("a contract file is readable")
}

/// Case 1: the run entries in order, each `in_run`, ids distinct.
fn run_files_in_order(files: &impl ProjectFiles) {
    let run: Vec<(&str, &str, bool)> = files
        .run_files()
        .iter()
        .map(|f| (f.rel.as_str(), text_of(f), f.in_run))
        .collect();
    let want: Vec<(&str, &str, bool)> = ENTRIES
        .iter()
        .filter(|e| e.run)
        .map(|e| (e.rel, e.text, true))
        .collect();
    assert_eq!(run, want, "case 1: run_files");
    let ids: std::collections::BTreeSet<FileId> = files.run_files().iter().map(|f| f.id).collect();
    assert_eq!(ids.len(), want.len(), "case 1: run file ids are distinct");
}

/// Case 2: a repository file is served with its text, not `in_run`; a run
/// file's rel serves that run file.
fn get_serves_files(files: &impl ProjectFiles) {
    let c = files.get("ci/c.yml").expect("case 2: ci/c.yml is served");
    assert_eq!(
        (text_of(c), c.in_run),
        ("c: 3\n", false),
        "case 2: ci/c.yml"
    );
    let a = files.get("a.yml").expect("case 2: a.yml is served");
    assert!(
        std::ptr::eq(a, &files.run_files()[0]),
        "case 2: get(\"a.yml\") is the run file"
    );
}

/// Case 3: `..`, absolute and missing paths are refused.
fn get_refuses(files: &impl ProjectFiles) {
    for rel in ["../x.yml", "/a.yml", "ci/../a.yml", "missing.yml"] {
        assert!(files.get(rel).is_none(), "case 3: get({rel:?}) is refused");
    }
}

/// Case 4: two `get`s of one rel return the same file.
fn get_is_stable(files: &impl ProjectFiles) {
    for e in &ENTRIES {
        let (first, second) = (files.get(e.rel), files.get(e.rel));
        let same = first.zip(second).is_some_and(|(a, b)| std::ptr::eq(a, b));
        assert!(same, "case 4: get({:?}) twice is one file", e.rel);
    }
}

/// Case 5: sorted, non-ignored matches; a refused pattern matches nothing.
fn glob_matches(files: &impl ProjectFiles) {
    let cases: [(&str, &[&str]); 3] = [
        ("ci/*.yml", &["ci/b.yml", "ci/c.yml"]),
        ("ci/**/*.yml", &["ci/b.yml", "ci/c.yml", "ci/d/e.yml"]),
        ("**/x.yml", &["x.yml"]),
    ];
    for (pattern, want) in cases {
        assert_eq!(files.glob(pattern).rels, want, "case 5: glob({pattern:?})");
    }
    let refused = "a*".repeat(20_000);
    assert!(
        files.glob(&refused).rels.is_empty(),
        "case 5: a refused pattern"
    );
}

/// Case 6: `file(id)` is the run file or the file a `get` returned; an
/// id never given out is `None`.
fn file_by_id(files: &impl ProjectFiles) {
    let got: Vec<&ProjectFile> = ENTRIES.iter().filter_map(|e| files.get(e.rel)).collect();
    let known: Vec<&ProjectFile> = files.run_files().iter().chain(got).collect();
    for f in &known {
        let same = files.file(f.id).is_some_and(|g| std::ptr::eq(g, *f));
        assert!(same, "case 6: file({:?}) is {}", f.id, f.rel);
    }
    let unknown = FileId(known.iter().map(|f| f.id.0).max().unwrap_or(0) + 1);
    assert!(files.file(unknown).is_none(), "case 6: file({unknown:?})");
}

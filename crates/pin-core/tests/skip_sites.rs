//! D238 (VD56, plan review M4): the writes the type checker cannot see
//! (`Finding.status` is a pub field) happen only in the two class
//! constructors and `run::unresolve`. A scan of the production sources.

use std::fs;
use std::path::{Path, PathBuf};

const WRITES: [&str; 3] = [
    "status = Status::Skipped",
    "status = Status::Unresolved",
    "status: Status::Skipped",
];

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// The lines outside column-0 `#[cfg(test)]` items: such an item runs from
/// its line to the next column-0 `}` (a block) or `;` line (`mod x;`).
fn production(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line != "#[cfg(test)]" {
            out.push(line);
            continue;
        }
        for item in lines.by_ref() {
            if item == "}"
                || (item.starts_with(|c: char| !c.is_whitespace()) && item.ends_with(';'))
            {
                break;
            }
        }
    }
    out
}

#[test]
fn status_writes_use_constructors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let mut crates = 0;
    let mut hits: Vec<(String, String)> = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    for d in dirs {
        let src = d.join("src");
        if !src.is_dir() {
            continue;
        }
        crates += 1;
        let mut files = Vec::new();
        rs_files(&src, &mut files);
        for f in files {
            let text = fs::read_to_string(&f).unwrap();
            let rel = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            for line in production(&text) {
                if WRITES.iter().any(|w| line.contains(w)) {
                    hits.push((rel.clone(), line.trim().to_string()));
                }
            }
        }
    }
    assert!(crates >= 3, "scanned {crates} crates");
    assert_eq!(
        hits.iter().map(|h| h.0.as_str()).collect::<Vec<_>>(),
        [
            "crates/pin-core/src/plugin.rs",
            "crates/pin-core/src/plugin.rs",
            "crates/pin-core/src/run.rs",
        ],
        "{hits:?}"
    );
}

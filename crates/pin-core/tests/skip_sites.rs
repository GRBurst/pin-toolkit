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

/// Any mention at all (mid review L1): a tuple or an indirect write such as
/// `let (status, ..) = match .. { .. => (Status::Skipped, ..) }` shows here.
const MENTIONS: [&str; 2] = ["Status::Skipped", "Status::Unresolved"];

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

/// The lines outside column-0 `#[cfg(test)]` items: a following `mod x;`
/// (or any one-line item ending in `;`) is that line alone, a block runs to
/// the next line that is exactly `}`. (A column-0 `";` ending a multi-line
/// string inside the block must not end the skip.)
fn production(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line != "#[cfg(test)]" {
            out.push(line);
            continue;
        }
        if lines.next().is_some_and(|item| !item.ends_with(';')) {
            for item in lines.by_ref() {
                if item == "}" {
                    break;
                }
            }
        }
    }
    out
}

/// The production lines of every `crates/*/src/**/*.rs` containing one of
/// `needles`, as (file relative to the workspace, trimmed line), and the
/// number of crates scanned.
fn scan(needles: &[&str]) -> (usize, Vec<(String, String)>) {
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
                if needles.iter().any(|w| line.contains(w)) {
                    hits.push((rel.clone(), line.trim().to_string()));
                }
            }
        }
    }
    (crates, hits)
}

#[test]
fn status_writes_use_constructors() {
    let (crates, hits) = scan(&WRITES);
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

/// Mid review L1: the exact list of production lines that mention
/// `Status::Skipped` or `Status::Unresolved` at all, so a write the literal
/// patterns above miss (a tuple, a `match` arm, an alias) turns this red
/// until the list is reviewed. Each entry is a reading, a class constructor
/// or a skeleton placeholder (D238); a new mention must be one of those.
#[test]
fn status_mentions_are_the_known_ones() {
    let (crates, hits) = scan(&MENTIONS);
    assert!(crates >= 3, "scanned {crates} crates");
    let got: Vec<(&str, &str)> = hits.iter().map(|(f, l)| (f.as_str(), l.as_str())).collect();
    assert_eq!(got, KNOWN_MENTIONS, "{got:#?}");
}

const KNOWN_MENTIONS: [(&str, &str); 20] = [
    // read: the summary counts
    (
        "crates/pin-core/src/diag.rs",
        r#"Status::Skipped => (1, 0),"#,
    ),
    // read: the summary counts
    (
        "crates/pin-core/src/diag.rs",
        r#"Status::Unresolved => (0, 1),"#,
    ),
    // skeleton placeholder
    (
        "crates/pin-core/src/oci/decide.rs",
        r#"status: Status::Unresolved,"#,
    ),
    // Plan::skipped
    (
        "crates/pin-core/src/origin.rs",
        r#"..Plan::new(Status::Skipped)"#,
    ),
    // Plan::unresolved
    (
        "crates/pin-core/src/origin.rs",
        r#"..Plan::new(Status::Unresolved)"#,
    ),
    // Finding::skipped
    (
        "crates/pin-core/src/plugin.rs",
        r#"self.status = Status::Skipped;"#,
    ),
    // Finding::unresolved
    (
        "crates/pin-core/src/plugin.rs",
        r#"self.status = Status::Unresolved;"#,
    ),
    // skeleton placeholder: the `Plugin::resolve_use` default (D350, a `Plan`)
    (
        "crates/pin-core/src/plugin.rs",
        r#"status: Status::Unresolved,"#,
    ),
    // read: Status::as_str
    (
        "crates/pin-core/src/report.rs",
        r#"Status::Skipped => "skipped","#,
    ),
    // read: Status::as_str
    (
        "crates/pin-core/src/report.rs",
        r#"Status::Unresolved => "unresolved","#,
    ),
    // read: the totals
    (
        "crates/pin-core/src/report.rs",
        r#"Status::Skipped => self.skipped += 1,"#,
    ),
    // read: the totals
    (
        "crates/pin-core/src/report.rs",
        r#"Status::Unresolved => self.unresolved += 1,"#,
    ),
    // read: an edit-less finding's status becomes its group's (checkpoint 2b L2)
    (
        "crates/pin-core/src/run/pass/merge.rs",
        r#"(false, Some((Status::Skipped, why)), Some(k)) => stop_group(&mut m.routed[k], &why),"#,
    ),
    // read: which per-file findings keep their scalar as written (L2)
    (
        "crates/pin-core/src/run/pass/merge.rs",
        r#"let problem = matches!(f.status, Status::Skipped | Status::Unresolved);"#,
    ),
    // read: an unresolved plan of a pin the pass cannot write gives its row (D440)
    (
        "crates/pin-core/src/run/pass/stale.rs",
        r#"let unresolved = plan.status == Status::Unresolved;"#,
    ),
    // read: the pin_file invariant
    (
        "crates/pin-core/src/run.rs",
        r#"matches!(f.status, Status::Skipped | Status::Unresolved),"#,
    ),
    // unresolve
    (
        "crates/pin-core/src/run.rs",
        r#"f.status = Status::Unresolved;"#,
    ),
    // skeleton placeholder
    (
        "crates/pin-gitlab-ci/src/policy.rs",
        r#"status: Status::Unresolved,"#,
    ),
    // skeleton placeholder
    (
        "crates/pin-helm/src/lib.rs",
        r#"status: Status::Unresolved,"#,
    ),
    // read: the quiet filter
    (
        "crates/pin-toolkit/src/lib.rs",
        r#"report.render_human_rows(|r| !matches!(r.status, Status::Ok | Status::Skipped))"#,
    ),
];

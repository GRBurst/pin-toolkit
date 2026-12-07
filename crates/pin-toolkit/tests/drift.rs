//! V1a zero-drift harness (V §15.1 row 7: VG4, S14, S15; D280, D289): the
//! toolkit's output over a composite corpus, recorded at BASE (M-R.T37)
//! before any V1a production change. Never re-accept these snapshots at a
//! V1a/V1b code state (plan "Re-baselining").
//!
//! V1b.T1 (D311) re-recorded it compactly at BASE: a changed corpus file is
//! stored as a line diff against its input, `-v` as a line diff over the
//! non-verbose record, and `--check` is asserted equal to `--dry-run`
//! instead of snapshotted. Every diff is applied back in the test, so no
//! byte of the old record is lost.
//!
//! The corpus is two projects in one loose group folder: gitlab-ci and
//! helm files interleaved in walk order, a parse-error file, a read-error
//! file and one hard-linked helm file. Registries and GitLab are the fakes
//! of the pin-gitlab-ci harness. Accept with `INSTA_UPDATE=always`, review
//! with `git diff`.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeSet;

use common::{Fakes, redact, start_fakes, visible};
use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use serde_json::Value;
use support::{Scratch, fakes, group, run_group};

const CI_E2E: &[u8] = include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-e2e.yml");
const CI_ANCHORS: &[u8] = include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-anchors.yml");
const CI_UPDATE: &[u8] = include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-update.yml");
const MAPS: &[u8] = include_bytes!("../../pin-helm/tests/fixtures/maps.yaml");
const STRINGS: &[u8] = include_bytes!("../../pin-helm/tests/fixtures/strings.yaml");

/// The corpus files in walk (sorted) order (§G.1). `p1/d` is the parse
/// error, `p1/e` the read error (invalid UTF-8); the `clean` variant has
/// neither.
const FULL: &[(&str, &[u8])] = &[
    ("p1/.gitlab-ci.yml", CI_E2E),
    ("p1/a/values.yaml", MAPS),
    ("p1/b/ci.gitlab-ci.yml", CI_ANCHORS),
    ("p1/c/values.yaml", STRINGS),
    ("p1/d/broken.gitlab-ci.yml", b"a: [\n"),
    ("p1/e/bad.gitlab-ci.yml", b"image: \xff\n"),
    ("p2/.gitlab-ci.yml", CI_UPDATE),
    ("p2/values.yaml", MAPS),
];

/// The hard link (D291): `p2/z/values.yaml` is a second name of
/// `p2/values.yaml`, in both variants.
const LINK: &str = "p2/z/values.yaml";
const LINK_TARGET: &str = "p2/values.yaml";

/// Drift corpus 2 (D406, §G.6): `p3` has the CI variables file with the
/// pass on; `p4` is the same file with both `variable` rules off in its
/// `.pin-toolkit.toml` (S16, the rule class); `p5` is the component with a
/// computed host, alone in its file.
const VARIABLES: &[u8] = include_bytes!("fixtures/drift/ci-variables.yml");
const COMPONENT: &[u8] = include_bytes!("fixtures/drift/ci-variables-component.yml");
const VARIABLES_OFF: &[u8] = b"version = 1\n[pin]\nrules = [{ where = \"variable\", style = \"off\" }, { where = \"variable-part\", style = \"off\" }]\n";

/// One fresh copy of the corpus under a scratch group folder, with the
/// scratch HOME and XDG dirs in a separate group folder (never inside the
/// corpus). Both folders are removed on drop.
struct Corpus {
    root: Scratch,
    home: Scratch,
    /// Every corpus file (hard link included) with its original bytes,
    /// sorted by name.
    files: Vec<(String, Vec<u8>)>,
}

impl Corpus {
    fn new(tag: &str, clean: bool) -> Corpus {
        let root = Scratch(group(&format!("drift-{tag}")));
        let home = Scratch(group(&format!("drift-home-{tag}")));
        for p in ["p1", "p2"] {
            std::fs::create_dir_all(root.join(p).join(".git")).unwrap();
        }
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for (rel, bytes) in FULL {
            if clean && (rel.starts_with("p1/d/") || rel.starts_with("p1/e/")) {
                continue;
            }
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            files.push((rel.to_string(), bytes.to_vec()));
        }
        let link = root.join(LINK);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::fs::hard_link(root.join(LINK_TARGET), &link).unwrap();
        files.push((LINK.to_string(), MAPS.to_vec()));
        files.sort();
        Corpus { root, home, files }
    }

    /// Corpus 2 (D406): one fresh copy of `p3`, `p4` and `p5` under a scratch group.
    fn variables(tag: &str) -> Corpus {
        let root = Scratch(group(&format!("drift-{tag}")));
        let home = Scratch(group(&format!("drift-home-{tag}")));
        type Files = &'static [(&'static str, &'static [u8])];
        let projects: [(&str, Files); 3] = [
            ("p3", &[("p3/.gitlab-ci.yml", VARIABLES)]),
            (
                "p4",
                &[
                    ("p4/.gitlab-ci.yml", VARIABLES),
                    ("p4/.pin-toolkit.toml", VARIABLES_OFF),
                ],
            ),
            ("p5", &[("p5/.gitlab-ci.yml", COMPONENT)]),
        ];
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for (p, rels) in projects {
            std::fs::create_dir_all(root.join(p).join(".git")).unwrap();
            for (rel, bytes) in rels {
                let path = root.join(rel);
                std::fs::write(&path, bytes).unwrap();
                files.push((rel.to_string(), bytes.to_vec()));
            }
        }
        files.sort();
        Corpus { root, home, files }
    }

    /// The env map: HOME, XDG_CONFIG_HOME and XDG_STATE_HOME point at the
    /// drift-home group, so no machine config or state reaches a run.
    fn vars(&self) -> Vec<(String, String)> {
        let home = self.home.to_str().unwrap();
        vec![
            ("HOME".to_string(), home.to_string()),
            ("XDG_CONFIG_HOME".to_string(), format!("{home}/config")),
            ("XDG_STATE_HOME".to_string(), format!("{home}/state")),
        ]
    }

    /// `pin-toolkit {flags}` from the group root against the fakes `f`.
    async fn run(&self, f: &Fakes, flags: &[&str]) -> Output {
        let argv: Vec<&str> = ["pin-toolkit"].iter().chain(flags).copied().collect();
        let vars = self.vars();
        let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        run_group(&self.root, &argv, &vars, tune(f)).await
    }

    /// The current bytes of `rel`.
    fn read(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.root.join(rel)).unwrap()
    }

    /// `[ROOT]` for the corpus group, `[HOME]` for the drift-home group,
    /// then `[CRATE]` for the crate dir, which both groups lie under:
    /// longest first. Ports are redacted too (plan review L-d).
    fn redact(&self, s: &str) -> String {
        let s = redact(s);
        let s = s.replace(self.root.to_str().unwrap(), "[ROOT]");
        let s = s.replace(self.home.to_str().unwrap(), "[HOME]");
        s.replace(env!("CARGO_MANIFEST_DIR"), "[CRATE]")
    }

    /// exit code, stdout, stderr, then one line per corpus file (sorted):
    /// `<rel>: unchanged`, or `<rel>: changed` and the line diff of its
    /// visible text, corpus input to now. `name` is the record, for the
    /// assertion messages.
    fn record(&self, name: &str, out: &Output) -> String {
        let mut s = format!("exit: {}\n", out.code);
        s.push_str(&format!("--- stdout ---\n{}\n", self.redact(&out.stdout)));
        s.push_str(&format!("--- stderr ---\n{}\n", self.redact(&out.stderr)));
        s.push_str("--- files ---\n");
        for (rel, before) in &self.files {
            let now = self.read(rel);
            if &now == before {
                s.push_str(&format!("{rel}: unchanged\n"));
            } else {
                let shown = |b: &[u8]| visible(&String::from_utf8_lossy(b));
                let d = diff_of(&format!("{name}, {rel}"), &shown(before), &shown(&now));
                s.push_str(&format!("{rel}: changed\n{d}"));
            }
        }
        s
    }
}

/// The most lines a record may gain or lose (N2): a bigger step is a
/// regression, reported before any diff is computed.
const MAX_LINE_DELTA: usize = 200;

/// `line_diff(a, b)` of the record `name` (N2): the line counts are
/// compared before the diff is computed, and `apply_diff` must give back
/// `b` (the lossless self-check).
fn diff_of(name: &str, a: &str, b: &str) -> String {
    let (n, m) = (a.lines().count(), b.lines().count());
    assert!(
        n.abs_diff(m) <= MAX_LINE_DELTA,
        "{name}: {n} lines became {m}"
    );
    let d = line_diff(a, b);
    assert!(
        apply_diff(a, &d) == b,
        "{name}: apply_diff(line_diff) is not the new text"
    );
    d
}

/// A line diff (Myers) of `a` to `b`, split at `\n`: one line per edit in
/// edit order, `-<i>:<sp><line of a>` or `+<j>:<sp><line of b>` (1-based;
/// `<sp>` is a space, left out for an empty line). `""` when `a == b`.
fn line_diff(a: &str, b: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    let (n, m) = (a.len() as isize, b.len() as isize);
    let off = n + m;
    // `v[k + off]` = the furthest x on diagonal k (x - y); one copy per round d.
    let mut v = vec![0isize; 2 * off as usize + 2];
    let mut trace = Vec::new();
    // True when diagonal k extends from k + 1 (an insertion), else from k - 1.
    let down = |v: &[isize], d: isize, k: isize| {
        let i = (k + off) as usize;
        k == -d || (k != d && v[i - 1] < v[i + 1])
    };
    'search: for d in 0..=off {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let i = (k + off) as usize;
            let mut x = if down(&v, d, k) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                (x, y) = (x + 1, y + 1);
            }
            v[i] = x;
            if x >= n && y >= m {
                break 'search;
            }
        }
    }
    let sp = |l: &str| {
        if l.is_empty() {
            String::new()
        } else {
            format!(" {l}")
        }
    };
    let (mut x, mut y, mut ops) = (n, m, Vec::new());
    for (d, v) in trace.iter().enumerate().rev() {
        let (d, k) = (d as isize, x - y);
        let pk = if down(v, d, k) { k + 1 } else { k - 1 };
        let px = v[(pk + off) as usize];
        let py = px - pk;
        while x > px && y > py {
            (x, y) = (x - 1, y - 1);
        }
        if d > 0 {
            if x == px {
                y -= 1;
                ops.push(format!("+{}:{}\n", y + 1, sp(b[y as usize])));
            } else {
                x -= 1;
                ops.push(format!("-{}:{}\n", x + 1, sp(a[x as usize])));
            }
        }
    }
    ops.reverse();
    ops.concat()
}

/// The inverse of `line_diff`: `apply_diff(a, &line_diff(a, b)) == b`.
fn apply_diff(a: &str, d: &str) -> String {
    let a: Vec<&str> = a.split('\n').collect();
    let (mut out, mut next) = (Vec::new(), 0);
    for op in d.split_terminator('\n') {
        let (number, line) = op[1..]
            .split_once(':')
            .expect("an edit line is `<sign><n>:…`");
        let n: usize = number.parse().expect("an edit line numbers its line");
        let line = line.strip_prefix(' ').unwrap_or(line);
        if op.starts_with('-') {
            out.extend_from_slice(&a[next..n - 1]);
            next = n;
        } else {
            while out.len() < n - 1 {
                out.push(a[next]);
                next += 1;
            }
            out.push(line);
        }
    }
    out.extend_from_slice(&a[next..]);
    out.join("\n")
}

/// The resolvers of a run, pointed at `f` (also `quay.io`, which the
/// pin-helm fixtures name; as helm_values.rs).
fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
    move |env| {
        env.base_urls
            .registry
            .insert("quay.io".to_string(), registry.clone());
        fakes(registry, gitlab)(env)
    }
}

/// The JSON report of `out`.
fn json(out: &Output) -> Value {
    serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", out.stdout, out.stderr))
}

/// The `results` rows of a JSON report.
fn rows(v: &Value) -> &Vec<Value> {
    v["results"].as_array().unwrap()
}

/// The record of both variants of the corpus for `flags`, one fresh copy
/// each.
async fn text(f: &Fakes, name: &str, flags: &[&str]) -> String {
    let mut text = String::new();
    for (variant, clean) in [("full", false), ("clean", true)] {
        let c = Corpus::new(&format!("main-{variant}"), clean);
        let out = c.run(f, flags).await;
        text.push_str(&format!(
            "=== {variant} ===\n{}\n",
            c.record(&format!("{name} {variant}"), &out)
        ));
    }
    text
}

/// S14, VG4 (compact, D311): every mode × format × verbosity over both
/// variants. The non-verbose text of pin, update and dry-run is a snapshot
/// (6), the verbose text a snapshot of its line diff over it (6). `--check`
/// is asserted equal to `--dry-run`, byte for byte, in all four. A run
/// starts from a fresh copy of the corpus.
#[tokio::test]
async fn drift_over_composite_corpus() {
    let f = start_fakes().await;
    let modes = [
        ("pin", None),
        ("update", Some("--update")),
        ("dry-run", Some("--dry-run")),
        ("check", Some("--check")),
    ];
    let formats = [("human", None), ("json", Some("--json"))];
    let verbosities = [("v0", None), ("v1", Some("-v"))];
    let mut dry_run: Vec<(String, String)> = Vec::new();
    for (mode, mode_flag) in modes {
        for (format, format_flag) in formats {
            let mut texts = Vec::new();
            for (verbosity, verbosity_flag) in verbosities {
                let name = format!("{mode}__{format}__{verbosity}");
                let flags: Vec<&str> = [mode_flag, format_flag, verbosity_flag]
                    .into_iter()
                    .flatten()
                    .collect();
                texts.push((name.clone(), text(&f, &name, &flags).await));
            }
            if mode == "check" {
                for (name, t) in &texts {
                    let dry = name.replacen("check", "dry-run", 1);
                    let (_, d) = dry_run.iter().find(|(n, _)| *n == dry).unwrap();
                    assert!(t == d, "{name}: --check differs from {dry}");
                }
                continue;
            }
            let [(n0, v0), (n1, v1)] = &texts[..] else {
                unreachable!()
            };
            insta::assert_snapshot!(n0.clone(), v0);
            let d = diff_of(&format!("{n1} over {n0}"), v0, v1);
            insta::assert_snapshot!(format!("{mode}__{format}__v1_diff"), d);
            if mode == "dry-run" {
                dry_run.extend(texts);
            }
        }
    }
}

/// D289: the policy decisions of `--debug`, as a sorted multiset at
/// `--concurrency 1`; the trace order may follow the plugin passes.
#[tokio::test]
async fn drift_debug_policy_lines() {
    let f = start_fakes().await;
    let c = Corpus::new("debug", false);
    let out = c.run(&f, &["--debug", "--concurrency", "1"]).await;
    insta::assert_snapshot!("debug_policy", policy_lines(&c, &out));
    // corpus 2 (D406): the pass's decision lines, one per use and group
    let v = Corpus::variables("debug-variables");
    let out = v.run(&f, &["--debug", "--concurrency", "1"]).await;
    insta::assert_snapshot!("debug_policy_variables", policy_lines(&v, &out));
}

/// The sorted `policy` trace lines of `out`, paths redacted.
fn policy_lines(c: &Corpus, out: &Output) -> String {
    let mut lines: Vec<String> = out
        .stderr
        .lines()
        .filter(|l| l.starts_with("pin-toolkit: debug: policy "))
        .map(|l| c.redact(l))
        .collect();
    assert!(!lines.is_empty(), "no policy lines: {}", out.stderr);
    lines.sort();
    lines.join("\n")
}

/// D406, §G.6: corpus 2 (CI variables) in each writing mode and its dry
/// run, human and JSON, with the files' bytes; `--check` is asserted equal
/// to `--dry-run`. A run starts from a fresh copy.
#[tokio::test]
async fn drift_variables_corpus() {
    let f = start_fakes().await;
    let modes = [
        ("pin", None),
        ("update", Some("--update")),
        ("dry-run", Some("--dry-run")),
        ("check", Some("--check")),
    ];
    let formats = [("human", None), ("json", Some("--json"))];
    let mut dry_run: Vec<(String, String)> = Vec::new();
    for (mode, mode_flag) in modes {
        for (format, format_flag) in formats {
            let name = format!("variables__{mode}__{format}");
            let flags: Vec<&str> = [mode_flag, format_flag].into_iter().flatten().collect();
            let c = Corpus::variables(&name);
            let out = c.run(&f, &flags).await;
            let text = c.record(&name, &out);
            if mode == "check" {
                let dry = name.replacen("check", "dry-run", 1);
                let (_, d) = dry_run.iter().find(|(n, _)| *n == dry).unwrap();
                // --check exits 1 where the dry run would edit (the pins
                // are pending); the rest of the record is the dry run's
                let (code, body) = text.split_once('\n').unwrap();
                let (dry_code, dry_body) = d.split_once('\n').unwrap();
                assert!(
                    (code, dry_code) == ("exit: 1", "exit: 0") && body == dry_body,
                    "{name}: --check differs from {dry}"
                );
                continue;
            }
            insta::assert_snapshot!(name.clone(), text.clone());
            if mode == "dry-run" {
                dry_run.push((name, text));
            }
        }
    }
}

/// Corpus guard: within project p1 the plugins interleave in file order
/// (gitlab-ci, helm, gitlab-ci, …), so the passes really reorder
/// resolution and the debug trace. It does not guard the route-order
/// merge: `Report::absorb` re-sorts rows by display path (§D.2).
#[tokio::test]
async fn plugins_interleave() {
    let f = start_fakes().await;
    let c = Corpus::new("interleave", false);
    let out = c.run(&f, &["--json"]).await;
    let v = json(&out);
    let mut ids: Vec<&str> = rows(&v)
        .iter()
        .filter(|r| r["file"].as_str().unwrap().starts_with("p1/"))
        .map(|r| r["plugin"].as_str().unwrap())
        .collect();
    ids.dedup();
    assert!(
        ids.windows(3).any(|w| w[0] == w[2] && w[0] != w[1]),
        "p1's plugin ids in row order: {ids:?}"
    );
}

/// Guard: the fakes really resolve the corpus: across the clean variant's
/// pin and `--update` runs, each plugin has a `pinned` and an `updated` row.
#[tokio::test]
async fn corpus_resolves() {
    let f = start_fakes().await;
    let mut seen: Vec<(String, String)> = Vec::new();
    for (tag, flags) in [
        ("pin", vec!["--json"]),
        ("update", vec!["--update", "--json"]),
    ] {
        let c = Corpus::new(&format!("resolves-{tag}"), true);
        let v = json(&c.run(&f, &flags).await);
        for r in rows(&v) {
            let key = |k: &str| r[k].as_str().unwrap().to_string();
            seen.push((key("plugin"), key("status")));
        }
    }
    for plugin in ["gitlab-ci", "helm"] {
        for status in ["pinned", "updated"] {
            assert!(
                seen.contains(&(plugin.to_string(), status.to_string())),
                "no {plugin} row is {status}"
            );
        }
    }
}

/// The `(file, line, reference)` of every `unresolved` row of a JSON report.
fn unresolved(v: &Value) -> BTreeSet<(String, u64, String)> {
    rows(v)
        .iter()
        .filter(|r| r["status"] == "unresolved")
        .map(|r| {
            let text = |k: &str| r[k].as_str().unwrap().to_string();
            (text("file"), r["line"].as_u64().unwrap(), text("reference"))
        })
        .collect()
}

/// S15 (D293): a second run of the same flags over the pinned clean corpus
/// edits nothing. Every file keeps its bytes, no row is `pinned` or
/// `updated`, and each row is `ok` or `skipped`, or `unresolved` with the
/// same `(file, line, reference)` unresolved in run 1 (run 1 decides what
/// the fakes can resolve).
#[tokio::test]
async fn second_run_is_a_fixpoint() {
    let f = start_fakes().await;
    for (tag, flags) in [
        ("pin", vec!["--json"]),
        ("update", vec!["--update", "--json"]),
    ] {
        let c = Corpus::new(&format!("fixpoint-{tag}"), true);
        let first = json(&c.run(&f, &flags).await);
        assert!(
            rows(&first).iter().any(|r| r["status"] == "pinned"),
            "{tag}: run 1 pinned nothing, so run 2 proves nothing"
        );
        let after_first: Vec<Vec<u8>> = c.files.iter().map(|(rel, _)| c.read(rel)).collect();
        let second = json(&c.run(&f, &flags).await);
        for ((rel, _), bytes) in c.files.iter().zip(&after_first) {
            assert!(&c.read(rel) == bytes, "{tag}: the second run changed {rel}");
        }
        let before = unresolved(&first);
        for r in rows(&second) {
            let status = r["status"].as_str().unwrap();
            assert!(
                !matches!(status, "pinned" | "updated"),
                "{tag}: the second run {status}: {r}"
            );
            let key = (
                r["file"].as_str().unwrap().to_string(),
                r["line"].as_u64().unwrap(),
                r["reference"].as_str().unwrap().to_string(),
            );
            assert!(
                matches!(status, "ok" | "skipped")
                    || status == "unresolved" && before.contains(&key),
                "{tag}: the second run's row is neither settled nor unresolved before: {r}"
            );
        }
    }
}

/// `apply_diff` inverts `line_diff`; equal texts have an empty diff.
#[test]
fn line_diff_roundtrip() {
    let pairs = [
        ("", ""),
        ("a\nb", "a\nb"),
        ("a\nb\nc", "a\nc"),
        ("a", "a\nb"),
        ("x\ny", "y\nz"),
        ("a\n", "a"),
        ("", "x"),
    ];
    for (a, b) in pairs {
        let d = line_diff(a, b);
        assert_eq!(apply_diff(a, &d), b, "{a:?} -> {b:?} via {d:?}");
        assert_eq!(a == b, d.is_empty(), "{a:?} -> {b:?} via {d:?}");
    }
}

/// The edit lines: a changed line is a removal, then an insertion.
#[test]
fn line_diff_format() {
    assert_eq!(line_diff("a\nb\nc", "a\nB\nc"), "-2: b\n+2: B\n");
}

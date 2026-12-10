//! V1e1c.T27–T30: the residuals end to end (N3, spot N2, X1, tab retries,
//! `<local>`); each test's red is a planted revert of its production task.
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{ANYWAY_ALL, Run, Served, StubOpts, assert_no_marker, run_stub_with};

use std::collections::BTreeSet;

static NONE: [Served; 0] = [];

/// One `-v` run of `ci` under a repo config of `version = 1` and `keys`,
/// with `flags` added; the marker rule (§G.1b) holds on every sink.
async fn run_with(name: &str, ci: &str, keys: &str, flags: &[&str]) -> Run {
    let repo = format!("version = 1\n{keys}");
    let files = [(".gitlab-ci.yml", ci), (".pin-toolkit.toml", repo.as_str())];
    let mut argv = vec!["pin-toolkit", "-v"];
    argv.extend_from_slice(flags);
    let run = run_stub_with(name, &files, &[], &NONE, &argv, &StubOpts::default()).await;
    assert_no_marker(&run);
    run
}

/// The `-v` rows of a stdout: the lines that start with the file name.
fn rows_of(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with(".gitlab-ci.yml:"))
        .collect()
}

/// F1 (d)'s shape (H-1) with `TAG` read for two artifacts: the anchored
/// `image` is read again by `services: [*img]` (an alias: no editable
/// position), and job `b` reads `TAG` for another image.
const N3_CI: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: &img reg.example.com/app:$TAG\n  services: [*img]\nb:\n  image: reg.example.com/worker:$TAG\n";

/// N3 (D495; plan review M6): with `different-artifacts` on, the site
/// fixpoint clears `TAG`'s group because the use at line 4 cannot be
/// resolved. Its row names that site (`<file>:<line>`), not the conflict it
/// had at step 4; the status is the conflict's (`unresolved`), so the exit
/// code stays 1, run and `--check` alike (S13), and nothing is written.
#[tokio::test]
async fn n3_row_names_site() {
    for flags in [&[][..], &["--check"][..]] {
        let run = run_with("res-n3", N3_CI, ANYWAY_ALL, flags).await;
        let out = &run.out.stdout;
        assert_eq!(run.out.code, 1, "{flags:?}\n{out}{}", run.out.stderr);
        let rows = [
            ".gitlab-ci.yml:2  gitlab-ci:image  unresolved (resolved anyway needs every use at .gitlab-ci.yml:4 to be resolved anyway)  1.0 -> -  # reg.example.com/app:1.0  ($TAG used at .gitlab-ci.yml:4, .gitlab-ci.yml:7)",
            ".gitlab-ci.yml:4  gitlab-ci:service  skipped (no editable position: the value comes from an anchor or !reference)  reg.example.com/app:$TAG -> -  # reg.example.com/app:$TAG",
        ];
        assert_eq!(rows_of(out), rows, "{flags:?}\n{out}");
        assert!(
            out.contains("pinned: 0, ok: 0, updated: 0, skipped: 1, unresolved: 1"),
            "{out}"
        );
        assert!(!out.contains("different artifacts"), "{out}");
        assert_eq!(run.files[".gitlab-ci.yml"], N3_CI, "nothing written");
    }
}

/// Spot N2 (D496; P3): a flow list with an escaped image first and a plain
/// one second, both reading `$T`; A–C on. The first is refused (`edit site
/// has escapes`), so the line stays as it was, and the follower's row says
/// why it was not written instead of repeating the first's text.
const N2_CI: &str = "variables:\n  T: \"3.12\"\nj:\n  services: [\"docker.io/library/\\x61lpine:$T\", docker.io/library/python:$T]\n";

#[tokio::test]
async fn n2_follower_row() {
    let run = run_with("res-n2", N2_CI, ANYWAY_ALL, &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let rows = [
        ".gitlab-ci.yml:4  gitlab-ci:service  skipped (edit site has escapes)  \"docker.io/library/\\x61lpine:$T\" -> -  # docker.io/library/alpine:3.12",
        ".gitlab-ci.yml:4  gitlab-ci:service  skipped (not written: another image on this line is refused (edit site has escapes))  docker.io/library/python:$T -> -  # docker.io/library/python:3.12",
    ];
    assert_eq!(rows_of(out), rows, "{out}");
    assert!(
        out.contains("pinned: 0, ok: 0, updated: 0, skipped: 2, unresolved: 0"),
        "{out}"
    );
    assert_eq!(
        run.files[".gitlab-ci.yml"], N2_CI,
        "the line is byte-identical"
    );
}

/// The row of an alias at an include position (X1, D497): constant text,
/// the alias token as its reference, never the anchored value (S8).
fn alias_row(line: usize, kind: &str, token: &str) -> String {
    format!(
        ".gitlab-ci.yml:{line}  gitlab-ci:{kind}  skipped (no editable position: the value comes from an anchor or !reference)  {token} -> -  # {token}"
    )
}

/// The run file after an X1 run differs from the input only by the
/// pinned image on its last line.
fn assert_only_image_pinned(before: &str, after: &str) {
    let (b, a): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    assert_eq!(a.len(), b.len(), "{after}");
    let last = b.len() - 1;
    assert_eq!(a[..last], b[..last], "{after}");
    assert!(
        a[last].starts_with(&format!("{}@sha256:", b[last])),
        "{after}"
    );
}

const IMAGE: &str = "app:\n  image: reg.example.com/app:1.0\n";

/// X1 (D497; P1's shapes): every alias at an include entry — `ref: *v`
/// (anchor in `variables:`), two entries aliasing one `ref`, `- *e` twice,
/// `<<: *e` inside an entry, `component: *c` — has its own row on its
/// alias line, nothing at the include is written, and no row carries the
/// anchored value. An anchor that a row of BA's already reports keeps it.
#[tokio::test]
async fn x1_aliased_ref_has_row() {
    let cases: [(&str, String, Vec<String>); 5] = [
        (
            "ref: *v",
            "variables:\n  v: &v x1-anchored-ref\ninclude:\n  - project: g/p\n    file: a.yml\n    ref: *v\n".into(),
            vec![alias_row(6, "include", "*v")],
        ),
        (
            "two entries aliasing one ref",
            "include:\n  - project: g/p\n    file: a.yml\n    ref: &r x1-anchored-ref\n  - project: g/q\n    file: b.yml\n    ref: *r\n  - project: g/s\n    file: c.yml\n    ref: *r\n".into(),
            vec![
                ".gitlab-ci.yml:4  gitlab-ci:include  skipped (the reference is also read through an alias at .gitlab-ci.yml:7)  x1-anchored-ref -> -  # x1-anchored-ref".into(),
                alias_row(7, "include", "*r"),
                alias_row(10, "include", "*r"),
            ],
        ),
        (
            "- *e twice",
            "include:\n  - &e {project: g/p, file: a.yml}\n  - *e\n  - *e\n".into(),
            vec![alias_row(3, "include", "*e"), alias_row(4, "include", "*e")],
        ),
        (
            "<<: *e",
            "include:\n  - &e {project: g/p, file: a.yml}\n  - <<: *e\n    ref: dev\n".into(),
            vec![alias_row(3, "include", "*e")],
        ),
        (
            "component: *c",
            "variables:\n  c: &c gitlab.com/g/p/c@x1-anchored\ninclude:\n  - component: *c\n".into(),
            vec![alias_row(4, "component", "*c")],
        ),
    ];
    for (what, head, want) in cases {
        let ci = format!("{head}{IMAGE}");
        let run = run_with("res-x1", &ci, "", &[]).await;
        let out = &run.out.stdout;
        assert_eq!(run.out.code, 0, "{what}\n{out}{}", run.out.stderr);
        let rows = rows_of(out);
        let (image, includes) = rows.split_last().expect("rows");
        assert!(image.contains("gitlab-ci:image  pinned"), "{what}\n{out}");
        assert_eq!(includes, want, "{what}\n{out}");
        assert!(
            (includes.iter())
                .all(|r| !r.contains("x1-anchored") || r.contains("also read through")),
            "{what}: the anchored value is in a row\n{out}"
        );
        assert_only_image_pinned(&ci, &run.files[".gitlab-ci.yml"]);
    }
}

/// X1's `$` variant (`&v $REF`, `ref: *v`): the alias row, and BA's row of
/// the Borrowed use at the anchor (kept, D497), plus its note.
#[tokio::test]
async fn x1_dollar_anchor_keeps_both_rows() {
    let ci = format!(
        "variables:\n  v: &v $REF\ninclude:\n  - project: g/p\n    file: a.yml\n    ref: *v\n{IMAGE}"
    );
    let run = run_with("res-x1-dollar", &ci, "", &[]).await;
    let out = &run.out.stdout;
    assert_eq!(run.out.code, 0, "{out}{}", run.out.stderr);
    let rows = rows_of(out);
    let anchor = ".gitlab-ci.yml:2  gitlab-ci:include  skipped (no editable position: the value comes from an anchor or !reference)  $REF -> -  # $REF";
    assert_eq!(
        rows[..2],
        [anchor.to_string(), alias_row(6, "include", "*v")],
        "{out}"
    );
    assert!(rows[2].contains("gitlab-ci:image  pinned"), "{out}");
    assert!(
        run.out.stderr.contains(
            "note: .gitlab-ci.yml:2: $REF not resolved (no editable position: the value comes from an anchor or !reference)"
        ),
        "{}",
        run.out.stderr
    );
    assert_only_image_pinned(&ci, &run.files[".gitlab-ci.yml"]);
}

/// T29 (G.1): 40 followed files, each a 960 KiB quoted scalar (under the
/// 1 MiB cap of a followed file) and `TABS` `kN:<tab>x` lines.
const FILES: usize = 40;
const SCALAR: usize = 960 << 10;
const TABS: usize = 20;

fn tabbed_body() -> String {
    let mut text = format!("v: \"{}\"\n", "a".repeat(SCALAR));
    for k in 1..=TABS {
        text.push_str(&format!("k{k}:\tx\n"));
    }
    text
}

/// The followed files `teama/ci-lib:f0.yml` … (one leaked body, shared).
fn served_files(body: String) -> &'static [Served] {
    let body: &'static str = Box::leak(body.into_boxed_str());
    let served: Vec<Served> = (0..FILES)
        .map(|n| {
            let file: &'static str = Box::leak(format!("f{n}.yml").into_boxed_str());
            ("teama/ci-lib", file, body)
        })
        .collect();
    Box::leak(served.into_boxed_slice())
}

/// Tab retries across followed files (D498; S9): each failed walk of a
/// file pays the text it parsed, from the budget the project's files share
/// (D567, D574), so the files past it are `too large` — their count is
/// derived: n = ⌊(budget left after the run file) / c⌋, `c` the charge of
/// one such file measured with `yaml::tree_within`, not a literal. Each
/// file is read once (one Files API request); the wall time is §J's.
#[tokio::test]
#[ignore = "release"]
async fn tab_retries_share_the_budget() {
    use pin_core::yaml::{MAX_PATH_BYTES, tree_within};
    let body = tabbed_body();
    let mut ci = String::from("include:\n");
    for n in 0..FILES {
        ci.push_str(&format!("  - project: teama/ci-lib\n    file: f{n}.yml\n"));
    }
    ci.push_str("app:\n  image: reg.example.com/app:$TAG\n");
    let image_line = ci.lines().count();

    let mut one = MAX_PATH_BYTES;
    tree_within(&body, &mut one).expect("a file alone parses");
    let charge = MAX_PATH_BYTES - one;
    let mut after_run = MAX_PATH_BYTES;
    tree_within(&ci, &mut after_run).expect("the run file parses");
    let n = after_run / charge;
    // the retries pay the text they parse: every failed walk stops at a
    // tab, past the scalar (BA: 6 040 path bytes per file, T0 P7)
    assert!(charge >= TABS * SCALAR, "charge {charge} per file");
    assert!((1..FILES).contains(&n), "n = {n}: the budget must bite");

    let files = [(".gitlab-ci.yml", ci.as_str())];
    let argv = [
        "pin-toolkit",
        "-v",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    let served = served_files(body);
    let run = run_stub_with("res-tab", &files, &[], served, &argv, &StubOpts::default()).await;
    assert_no_marker(&run);
    let (out, err) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{out}{err}");
    let too_large =
        |k: usize| format!("include teama/ci-lib:f{k}.yml could not be read (too large)");
    let row = format!(
        ".gitlab-ci.yml:{image_line}  gitlab-ci:image  skipped ({})  reg.example.com/app:$TAG -> -  # reg.example.com/app:$TAG",
        too_large(n)
    );
    assert_eq!(rows_of(out), [row.as_str()], "n = {n}\n{out}");
    for k in 0..FILES {
        let warned = err.contains(&format!("warning: {}", too_large(k)));
        assert_eq!(warned, k >= n, "f{k}.yml (n = {n})\n{err}");
    }
    assert!(
        err.contains(&format!("{} warnings", FILES - n)),
        "n = {n}\n{err}"
    );
    let mut once = run.files_api.clone();
    once.dedup();
    assert_eq!(
        (once.len(), run.files_api.len()),
        (FILES, FILES),
        "each file once"
    );
}

// ---------------------------------------------------------------- T30

const VERBOSE_CI: &str = include_str!("fixtures/verbose-notes/.gitlab-ci.yml");
const VERBOSE_REMOTE: &str = include_str!("fixtures/verbose-notes/remote.gitlab-ci.yml");
const VERBOSE_UNREAD: &str = include_str!("fixtures/verbose-notes/ci/unread.yml");
const DRIFT_VARIABLES: &str = include_str!("fixtures/drift/ci-variables.yml");
const DRIFT_COMPONENT: &str = include_str!("fixtures/drift/ci-variables-component.yml");
const VARIABLES_OFF: &str = "version = 1\n[pin]\nrules = [{ where = \"variable\", style = \"off\" }, { where = \"variable-part\", style = \"off\" }]\n";
const APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const S39: &str = "include:\n  - project: teama/ci-lib\n    file: build.yml\napp:\n  image: registry.example.com/teama/app:1.0\n";
const S40: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\napp:\n  image: $REG/x\n";
const S44: &str = "include:\n  - project: teama/ci-templates\n    file: go.yml\nvariables:\n  GO_IMAGE: registry.example.com/teamc/golang:1.26\n";
const S28: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\napp:\n  image: evil.example.com/x:$T-1\n";
const COMPONENT_LATEST: &str = "include:\n  - component: gitlab.com/g/p/c@~latest\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";
const REMOTE: &str = "include:\n  - remote: https://example.com/ci/remote.yml\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";
const UNSEEN_CI: &str = include_str!("fixtures/anyway-unseen/.gitlab-ci.yml");
const UNSEEN_REPO: &str = include_str!("fixtures/anyway-unseen/.pin-toolkit.toml");
const UNSEEN_GLOBAL: &str = include_str!("fixtures/anyway-unseen/global-config.toml");

/// `follow_api.rs`'s `CORPORA` (its names and files) and the S60 fixture:
/// (name, files, project folders).
type Corpus = (
    &'static str,
    Vec<(&'static str, &'static str)>,
    Vec<&'static str>,
);

fn corpora() -> Vec<Corpus> {
    vec![
        (
            "verbose_notes",
            vec![
                (".gitlab-ci.yml", VERBOSE_CI),
                ("remote.gitlab-ci.yml", VERBOSE_REMOTE),
                ("ci/unread.yml", VERBOSE_UNREAD),
            ],
            vec![],
        ),
        (
            "drift",
            vec![
                ("p3/.gitlab-ci.yml", DRIFT_VARIABLES),
                ("p4/.gitlab-ci.yml", DRIFT_VARIABLES),
                ("p4/.pin-toolkit.toml", VARIABLES_OFF),
                ("p5/.gitlab-ci.yml", DRIFT_COMPONENT),
            ],
            vec!["p3", "p4", "p5"],
        ),
        ("s22", vec![(".gitlab-ci.yml", APP)], vec![]),
        ("s39", vec![(".gitlab-ci.yml", S39)], vec![]),
        ("s40", vec![(".gitlab-ci.yml", S40)], vec![]),
        ("s44", vec![(".gitlab-ci.yml", S44)], vec![]),
        ("s28", vec![(".gitlab-ci.yml", S28)], vec![]),
        (
            "component_latest",
            vec![(".gitlab-ci.yml", COMPONENT_LATEST)],
            vec![],
        ),
        ("remote", vec![(".gitlab-ci.yml", REMOTE)], vec![]),
        (
            "s60",
            vec![
                (".gitlab-ci.yml", UNSEEN_CI),
                (".pin-toolkit.toml", UNSEEN_REPO),
            ],
            vec![],
        ),
    ]
}

/// One run of a corpus (`-v`, `extra` flags, the S60 global config unless
/// `global` says otherwise); every text the run printed.
async fn corpus_run(c: &Corpus, extra: &[&str], global: &str) -> String {
    let (name, files, repos) = c;
    let mut argv = vec!["pin-toolkit", "-v"];
    argv.extend_from_slice(extra);
    let opts = StubOpts {
        global: Some(global),
        ..StubOpts::default()
    };
    let run = run_stub_with(
        &format!("res-local-{name}"),
        files,
        repos,
        &NONE,
        &argv,
        &opts,
    )
    .await;
    assert_no_marker(&run);
    format!("{}\n{}", run.out.stdout, run.out.stderr)
}

/// Every `is not read (<local>; <remote>)` reason in `text`.
fn not_read_reasons(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r"is not read \(([^()]+)\)").unwrap();
    re.captures_iter(text).map(|c| c[1].to_string()).collect()
}

/// `<local>` (V §6.1 L2, D500, D511): no local source is read in this
/// version, so every `… is not read (<why>)` — row, note or JSON reason —
/// says `no local copy; ` and then its remote part; and a `sources` entry
/// that is a local path adds the note `local paths are not read in this
/// version`. Over every corpus of `follow_api.rs` and the S60 fixture, with
/// the switch off, with remote reads off for the host, and as JSON.
#[tokio::test]
async fn local_reason_is_no_local_copy() {
    let host = ["--gitlab-host", "gitlab.example.com"];
    let with_api = ["--gitlab-host", "gitlab.example.com", "--api-includes"];
    let no_reads =
        "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = false\n";
    let all = corpora();
    let mut texts = Vec::new();
    for c in &all {
        texts.push((c.0, corpus_run(c, &host, UNSEEN_GLOBAL).await));
    }
    for c in all.iter().filter(|c| matches!(c.0, "s22" | "s39")) {
        texts.push((c.0, corpus_run(c, &with_api, no_reads).await));
    }
    for c in all.iter().filter(|c| matches!(c.0, "s22" | "s60")) {
        let mut flags = host.to_vec();
        flags.push("--json");
        texts.push((c.0, corpus_run(c, &flags, UNSEEN_GLOBAL).await));
    }
    let mut remote_parts = BTreeSet::new();
    for (name, text) in &texts {
        for why in not_read_reasons(text) {
            let Some(rest) = why.strip_prefix("no local copy; ") else {
                panic!("{name}: `is not read ({why})` has no `no local copy; `\n{text}");
            };
            assert!(!rest.is_empty(), "{name}: {why}");
            remote_parts.insert(rest.to_string());
        }
    }
    // not vacuous: the switch's reason and a host's reason are both seen
    assert!(
        remote_parts.contains("api-includes = false"),
        "{remote_parts:?}"
    );
    assert!(
        remote_parts.contains("remote reads to gitlab.example.com are not allowed"),
        "{remote_parts:?}"
    );
    let json: Vec<_> = texts
        .iter()
        .filter(|(_, t)| t.trim_start().starts_with('{'))
        .collect();
    assert!(
        json.iter()
            .all(|(_, t)| t.contains("no local copy; ") || !t.contains("is not read")),
        "JSON reasons"
    );

    let s22 = all.iter().find(|c| c.0 == "s22").unwrap();
    let local = "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"/some/local\"\n";
    let flags = [
        "--gitlab-host",
        "gitlab.example.com",
        "--api-sources",
        "--api-includes",
    ];
    let text = corpus_run(s22, &flags, local).await;
    let note = "sources entry teama/ci-lib (global config) is not used (local paths are not read in this version)";
    assert!(text.contains(note), "{text}");
}

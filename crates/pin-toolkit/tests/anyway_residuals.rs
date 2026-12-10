//! V1e1c.T27–T30: the residuals end to end (N3, spot N2, X1, tab retries,
//! `<local>`); each test's red is a planted revert of its production task.
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{ANYWAY_ALL, Run, Served, StubOpts, assert_no_marker, run_stub_with};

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

//! M4b-3 (spec §6.10, D80–D82): the moved-tag guard end to end through
//! `execute`, against the fakes of the pin-gitlab-ci harness. One file
//! holds every source and class (plan §G.6) plus two unmoved images (an
//! `ok` pin and a fresh pin), so the JSON marker property has rows on
//! both sides.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};

use common::{Fakes, fake_hex, start_fakes};
use pin_core::moved::short_id;
use pin_core::run::ResolverEnv;
use support::{fakes, no_summary, repo, run_tuned, write};

const SHA0: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// The moved lines of [`text`] (1-based).
const MOVED: [u64; 5] = [2, 4, 6, 7, 10];

fn z() -> String {
    format!("sha256:{}", "0".repeat(64))
}

/// The digest the fake registry answers for `library/alpine:{tag}`.
fn d(tag: &str) -> String {
    format!("sha256:{}", fake_hex(&format!("library/alpine:{tag}"), 64))
}

/// S(p, r): the commit the fake GitLab answers for project `p`
/// (URL-encoded) and ref `r`.
fn s(p: &str, r: &str) -> String {
    fake_hex(&format!("{p}@{r}"), 40)
}

fn text() -> String {
    let z = z();
    format!(
        "exact:\n  image: alpine:3.20.1@{z}\n\
         floating:\n  image: alpine:3.20@{z}\n\
         untagged:\n  image: alpine@{z}\n\
         component: gitlab.com/g/p/c@{SHA0}  # 1.1.0\n\
         include:\n  - project: g/p\n    ref: {SHA0}  # main\n\
         ok:\n  image: alpine:3.20@{}\n\
         fresh:\n  image: alpine:3.16\n",
        d("3.20")
    )
}

/// `tag moved: {v} was {old}, now {new}` (short ids).
fn head(v: &str, old: &str, new: &str) -> String {
    format!(
        "tag moved: {v} was {}, now {}",
        short_id(old),
        short_id(new)
    )
}

fn repinned(v: &str, old: &str, new: &str, source: &str) -> String {
    format!("{}; re-pinned ({source})", head(v, old, new))
}

fn blocked(v: &str, old: &str, new: &str) -> String {
    format!(
        "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
        head(v, old, new)
    )
}

/// The reasons of the five moved lines under `(image_exact, floating)`
/// sources (`git` for the component's verdict text).
struct Reasons {
    l2: String,
    l4: String,
    l6: String,
    l7: String,
    l10: String,
}

fn reasons(image_exact: &str, floating: &str, l7: String) -> Reasons {
    let z = z();
    Reasons {
        l2: repinned("3.20.1", &z, &d("3.20.1"), image_exact),
        l4: repinned("3.20", &z, &d("3.20"), floating),
        l6: repinned("latest", &z, &d("latest"), floating),
        l7,
        l10: repinned("main", SHA0, &s("g%2Fp", "main"), floating),
    }
}

fn default_reasons() -> Reasons {
    reasons(
        "moved-tags.image-exact = warn",
        "moved-tags.floating = quiet",
        blocked("1.1.0", SHA0, &s("g%2Fp", "1.1.0")),
    )
}

fn warning(line: u64, reason: &str) -> String {
    format!("pin-toolkit: warning: .gitlab-ci.yml:{line}: {reason}\n")
}

fn note(line: u64, reason: &str) -> String {
    format!("pin-toolkit: note: .gitlab-ci.yml:{line}: {reason}\n")
}

/// The file after a default run: every moved line re-pinned except the
/// blocked component, the fresh image pinned.
fn repinned_text(component: &str) -> String {
    format!(
        "exact:\n  image: alpine:3.20.1@{}\n\
         floating:\n  image: alpine:3.20@{}\n\
         untagged:\n  image: alpine@{}\n\
         component: gitlab.com/g/p/c@{component}  # 1.1.0\n\
         include:\n  - project: g/p\n    ref: {}  # main\n\
         ok:\n  image: alpine:3.20@{}\n\
         fresh:\n  image: alpine:3.16@{}\n",
        d("3.20.1"),
        d("3.20"),
        d("latest"),
        s("g%2Fp", "main"),
        d("3.20"),
        d("3.16"),
    )
}

fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// A scratch repo `name` holding [`text`] (and `config` as its repo file).
fn scratch(name: &str, config: Option<&str>) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", &text());
    if let Some(c) = config {
        write(&root, ".pin-toolkit.toml", c);
    }
    root
}

fn read(root: &Path) -> String {
    std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap()
}

async fn run(f: &Fakes, root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> pin_toolkit::Output {
    let argv: Vec<&str> = ["pin-toolkit"].iter().chain(argv).copied().collect();
    run_tuned(root, &argv, vars, tune(f)).await
}

fn json(out: &pin_toolkit::Output) -> serde_json::Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stderr))
}

/// The human row of `line` (the text before its `  # reference` tail is
/// enough to check the status part).
fn human_row(stdout: &str, line: u64) -> &str {
    let prefix = format!(".gitlab-ci.yml:{line}  ");
    stdout
        .lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no row on line {line}:\n{stdout}"))
}

fn json_row(v: &serde_json::Value, line: u64) -> &serde_json::Value {
    let all = v["results"].as_array().expect("results array");
    let mut it = all.iter().filter(|r| r["line"] == line);
    let r = it.next().unwrap_or_else(|| panic!("no row on line {line}"));
    assert!(it.next().is_none(), "two rows on line {line}");
    r
}

/// No configuration (D80): the exact image warns (one stderr warning), the
/// floating and untagged images and the branch include refresh quietly (no
/// reason in the human row, nothing on stderr), the exact component is
/// blocked (`unresolved`, its line untouched, exit 1).
#[tokio::test]
async fn defaults_per_source_and_class() {
    let f = start_fakes().await;
    let root = scratch("moved-defaults", None);
    let out = run(&f, &root, &[], &[]).await;
    let r = default_reasons();
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(
        no_summary(&out.stderr),
        warning(2, &r.l2),
        "exactly one warning"
    );
    assert!(
        human_row(&out.stdout, 2).contains(&format!("  pinned ({})  ", r.l2)),
        "{}",
        out.stdout
    );
    for line in [4, 6, 10, 14] {
        let row = human_row(&out.stdout, line);
        assert!(row.contains("  pinned  "), "{row}");
        assert!(!row.contains("tag moved"), "quiet: no reason shown: {row}");
    }
    assert!(
        human_row(&out.stdout, 7).contains(&format!("  unresolved ({})  ", r.l7)),
        "{}",
        out.stdout
    );
    assert!(human_row(&out.stdout, 12).contains("  ok  "));
    assert_eq!(read(&root), repinned_text(SHA0));
}

/// T21 (D81, D221, D228): a warn-level move is a warning (class moved,
/// file and line) printed after the run's error lines; at `-q` only the
/// error line stays.
#[tokio::test]
async fn moved_warning_in_tail() {
    let f = start_fakes().await;
    let r = default_reasons();
    let error = "pin-toolkit: a.gitlab-ci.yml:1: invalid YAML: mapping values are not \
                 allowed in this context\n";
    let scratch = |name: &str| {
        let root = scratch(name, None);
        write(&root, "a.gitlab-ci.yml", "a: b: c\n");
        root
    };
    let out = run(&f, &scratch("moved-tail"), &[], &[]).await;
    assert_eq!(out.code, 2, "{}{}", out.stdout, out.stderr);
    let stderr = no_summary(&out.stderr);
    assert_eq!(stderr, format!("{error}{}", warning(2, &r.l2)));
    let out = run(&f, &scratch("moved-tail-quiet"), &["-q"], &[]).await;
    assert_eq!(out.code, 2, "{}{}", out.stdout, out.stderr);
    assert_eq!(out.stderr, error, "-q: the error line only");
}

/// A named run setting: flags and env variables.
type Setting = (
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

/// P-json-marker: ∀ settings, ∀ `--json` rows: `reason` starts with
/// `tag moved: ` ⇔ the row's line is moved.
#[tokio::test]
async fn json_reason_marks_every_move() {
    let f = start_fakes().await;
    let settings: [Setting; 4] = [
        ("default", &[], &[]),
        ("accept", &["--accept-moved"], &[]),
        (
            "float-warn",
            &[],
            &[("PIN_TOOLKIT_MOVED_TAGS_FLOATING", "warn")],
        ),
        (
            "image-block",
            &[],
            &[("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "block")],
        ),
    ];
    for (name, flags, vars) in settings {
        let root = scratch(&format!("moved-json-{name}"), None);
        let argv: Vec<&str> = ["--json"].iter().chain(flags).copied().collect();
        let out = run(&f, &root, &argv, vars).await;
        let v = json(&out);
        let rows = v["results"].as_array().unwrap();
        assert_eq!(rows.len(), 7, "{name}: {}", out.stdout);
        for r in rows {
            let line = r["line"].as_u64().unwrap();
            let marked = r["reason"]
                .as_str()
                .is_some_and(|x| x.starts_with("tag moved: "));
            assert_eq!(marked, MOVED.contains(&line), "{name}: line {line}: {r}");
        }
    }
}

/// `--check` (D80): the blocked component and the would-be re-pins exit 1;
/// nothing is written.
#[tokio::test]
async fn check_exits_1_and_writes_nothing() {
    let f = start_fakes().await;
    let root = scratch("moved-check", None);
    let out = run(&f, &root, &["--check", "--json"], &[]).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    let v = json(&out);
    assert_eq!(json_row(&v, 7)["status"], "unresolved");
    for line in [2, 4, 6, 10] {
        assert_eq!(json_row(&v, line)["status"], "pinned", "line {line}");
    }
    assert_eq!(read(&root), text());
    let out = run(&f, &root, &["--check"], &[]).await;
    assert_eq!(out.code, 1);
    assert_eq!(read(&root), text());
}

/// `-v` (D81): the three quiet moves as notes, then the warning; the env
/// spelling gives the same stderr; stdout never depends on verbosity.
#[tokio::test]
async fn verbose_prints_quiet_notes() {
    let f = start_fakes().await;
    let r = default_reasons();
    let plain = run(&f, &scratch("moved-verbose-plain", None), &[], &[]).await;
    let verbose = run(&f, &scratch("moved-verbose-flag", None), &["-v"], &[]).await;
    let env = run(
        &f,
        &scratch("moved-verbose-env", None),
        &[],
        &[("PIN_TOOLKIT_VERBOSITY", "verbose")],
    )
    .await;
    // M-O.T22 (D233, J1 R-ORDER): the project note, file-less, comes first.
    let project = "pin-toolkit: note: project .: group none; repo none\n".to_string();
    let want = [
        project,
        note(4, &r.l4),
        note(6, &r.l6),
        note(10, &r.l10),
        warning(2, &r.l2),
    ]
    .concat();
    assert_eq!(no_summary(&verbose.stderr), want);
    assert_eq!(no_summary(&env.stderr), want);
    assert_eq!(no_summary(&plain.stderr), warning(2, &r.l2));
    assert_eq!(verbose.stdout, plain.stdout, "stdout independent of -v");
    assert_eq!(env.stdout, plain.stdout);
    assert_eq!((verbose.code, env.code, plain.code), (1, 1, 1));
    // --json as well (final review N5): the notes go to stderr only.
    let json = run(&f, &scratch("moved-verbose-json", None), &["--json"], &[]).await;
    let json_v = run(
        &f,
        &scratch("moved-verbose-json-v", None),
        &["--json", "-v"],
        &[],
    )
    .await;
    assert!(json.stdout.contains("tag moved: "), "{}", json.stdout);
    assert_eq!(
        json_v.stdout, json.stdout,
        "--json stdout independent of -v"
    );
    assert_eq!(no_summary(&json_v.stderr), want);
    assert_eq!(no_summary(&json.stderr), warning(2, &r.l2));
    assert_eq!((json.code, json_v.code), (1, 1));
}

/// `--accept-moved` (D81): the blocked component is re-pinned with a
/// warning naming the flag (exit 0); a `--check` afterwards is clean.
#[tokio::test]
async fn accept_moved_repairs_then_check_is_clean() {
    let f = start_fakes().await;
    let root = scratch("moved-accept", None);
    let new = s("g%2Fp", "1.1.0");
    let r = reasons(
        "moved-tags.image-exact = warn",
        "moved-tags.floating = quiet",
        repinned("1.1.0", SHA0, &new, "--accept-moved"),
    );
    let out = run(&f, &root, &["--accept-moved"], &[]).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(
        no_summary(&out.stderr),
        [ACCEPT_WEAKENS, &warning(2, &r.l2), &warning(7, &r.l7)].concat()
    );
    assert!(
        human_row(&out.stdout, 7).contains(&format!("  pinned ({})  ", r.l7)),
        "{}",
        out.stdout
    );
    assert_eq!(read(&root), repinned_text(&new));

    let out = run(&f, &root, &["--check", "--json"], &[]).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(out.stderr, "");
    let v = json(&out);
    for row in v["results"].as_array().unwrap() {
        assert_eq!(row["status"], "ok", "{row}");
    }
    assert_eq!(read(&root), repinned_text(&new));
}

/// D81: the first matching rule decides; the class default applies only
/// without a match (images match neither rule).
#[tokio::test]
async fn rules_first_match_wins_end_to_end() {
    let f = start_fakes().await;
    let config = "version = 1\n[moved-tags]\nrules = [\n  \
                  { match = '^gitlab\\.com/g/p/c@', action = \"quiet\" },\n  \
                  { match = '^gitlab\\.com/', action = \"block\" },\n]\n";
    let root = scratch("moved-rules", Some(config));
    let out = run(&f, &root, &["--json"], &[]).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    let v = json(&out);
    let new = s("g%2Fp", "1.1.0");
    assert_eq!(json_row(&v, 7)["status"], "pinned");
    assert_eq!(
        json_row(&v, 7)["reason"],
        repinned("1.1.0", SHA0, &new, "moved-tags.rules[0]")
    );
    assert_eq!(json_row(&v, 10)["status"], "unresolved");
    assert_eq!(
        json_row(&v, 10)["reason"],
        blocked("main", SHA0, &s("g%2Fp", "main"))
    );
    let r = default_reasons();
    assert_eq!(json_row(&v, 2)["reason"], r.l2.as_str());
    assert_eq!(json_row(&v, 4)["reason"], r.l4.as_str());
    assert_eq!(
        no_summary(&out.stderr),
        warning(2, &r.l2),
        "the quiet rule prints nothing"
    );
    let want = repinned_text(&new).replace(
        &format!("ref: {}  # main", s("g%2Fp", "main")),
        &format!("ref: {SHA0}  # main"),
    );
    assert_eq!(read(&root), want);
}

/// The env layer overrides the class defaults (D81).
#[tokio::test]
async fn env_overrides_class_defaults() {
    let f = start_fakes().await;
    let r = default_reasons();

    let root = scratch("moved-env-image-block", None);
    let vars = [("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "block")];
    let out = run(&f, &root, &[], &vars).await;
    assert_eq!(out.code, 1);
    assert_eq!(no_summary(&out.stderr), "", "blocked rows are no warnings");
    let l2 = blocked("3.20.1", &z(), &d("3.20.1"));
    assert!(
        human_row(&out.stdout, 2).contains(&format!("  unresolved ({l2})  ")),
        "{}",
        out.stdout
    );
    assert!(read(&root).starts_with(&format!("exact:\n  image: alpine:3.20.1@{}\n", z())));

    let root = scratch("moved-env-float-warn", None);
    let vars = [("PIN_TOOLKIT_MOVED_TAGS_FLOATING", "warn")];
    let out = run(&f, &root, &[], &vars).await;
    let w = reasons(
        "moved-tags.image-exact = warn",
        "moved-tags.floating = warn",
        r.l7.clone(),
    );
    assert_eq!(
        no_summary(&out.stderr),
        [
            warning(2, &w.l2),
            warning(4, &w.l4),
            warning(6, &w.l6),
            warning(10, &w.l10),
        ]
        .concat()
    );
    assert_eq!(read(&root), repinned_text(SHA0));
}

/// An invalid rule regex is the repo file's error, before the run (exit 2,
/// stdout carries the empty report; P §5.8, PD5).
#[tokio::test]
async fn bad_rule_regex_is_fatal() {
    let f = start_fakes().await;
    let config = "version = 1\n[moved-tags]\nrules = [{ match = '(', action = \"warn\" }]\n";
    let root = scratch("moved-bad-regex", Some(config));
    let out = run(&f, &root, &[], &[]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (
            2,
            "pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n",
            "pin-toolkit: .pin-toolkit.toml: moved-tags.rules[0].match: invalid regex: \
             unclosed group\n"
        )
    );
    assert_eq!(read(&root), text());
}

// ── Final review M1 (orchestrator, D82): the tj-actions case under --update ──

/// The attacker's commit: every tag of `g/tj` points here.
const X: &str = "bad0bad0bad0bad0bad0bad0bad0bad0bad0bad0";

/// A GitLab whose project `g%2Ftj` has `tags` (name, `created_at`), every
/// one at [`X`]: single tags, the tag list (one page) and an empty release
/// list. Everything else 404s.
struct TjGitLab {
    tags: Vec<(&'static str, &'static str)>,
}

impl wiremock::Respond for TjGitLab {
    fn respond(&self, req: &wiremock::Request) -> wiremock::ResponseTemplate {
        use wiremock::ResponseTemplate;
        let parts: Vec<&str> = req.url.path().split('/').collect();
        let page = |items: serde_json::Value| {
            ResponseTemplate::new(200)
                .insert_header("x-next-page", "")
                .set_body_json(items)
        };
        match parts[..] {
            [_, "projects", "g%2Ftj", "repository", "tags"] => page(
                self.tags
                    .iter()
                    .map(|(name, created)| {
                        serde_json::json!({
                            "name": name,
                            "commit": { "id": X, "committed_date": common::TAG_OLD },
                            "created_at": created,
                        })
                    })
                    .collect(),
            ),
            [_, "projects", "g%2Ftj", "repository", "tags", t]
                if self.tags.iter().any(|(n, _)| *n == t) =>
            {
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "commit": { "id": X } }))
            }
            [_, "projects", "g%2Ftj", "releases"] => page(serde_json::json!([])),
            _ => ResponseTemplate::new(404),
        }
    }
}

/// Runs `argv` over `component: gitlab.com/g/tj/c@{SHA0}  # 1.1.0` in a
/// fresh repo `name` against a [`TjGitLab`] with `tags`; returns the output
/// and the file afterwards.
async fn tj_run(
    name: &str,
    tags: Vec<(&'static str, &'static str)>,
    argv: &[&str],
) -> (pin_toolkit::Output, String) {
    let f = start_fakes().await;
    let gitlab = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(TjGitLab { tags })
        .mount(&gitlab)
        .await;
    let root = repo(name);
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("component: gitlab.com/g/tj/c@{SHA0}  # 1.1.0\n"),
    );
    let argv: Vec<&str> = ["pin-toolkit"].iter().chain(argv).copied().collect();
    let out = run_tuned(&root, &argv, &[], fakes(f.registry.uri(), gitlab.uri())).await;
    (out, read(&root))
}

/// tj-actions/changed-files (March 2025): every tag re-pointed to `X`.
/// `--update` would bump 1.1.0 → 1.2.0, also `X`: blocked like the re-pin
/// (`unresolved`, exit 1, nothing written); `--accept-moved` lets it
/// through with one warning.
#[tokio::test]
async fn update_blocks_when_every_tag_moved() {
    let tags = vec![("1.1.0", common::TAG_OLD), ("1.2.0", common::TAG_OLD)];
    let before = format!("component: gitlab.com/g/tj/c@{SHA0}  # 1.1.0\n");
    let (out, after) = tj_run("moved-tj-update", tags.clone(), &["--update"]).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert!(
        human_row(&out.stdout, 1)
            .contains(&format!("  unresolved ({})  ", blocked("1.1.0", SHA0, X))),
        "{}",
        out.stdout
    );
    assert_eq!(no_summary(&out.stderr), "");
    assert_eq!(after, before);

    let (out, after) = tj_run("moved-tj-accept", tags, &["--update", "--accept-moved"]).await;
    let reason = format!("{}; updated to 1.2.0", head("1.1.0", SHA0, X));
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert!(
        human_row(&out.stdout, 1).contains(&format!("  updated ({reason})  ")),
        "{}",
        out.stdout
    );
    assert!(
        out.stderr.ends_with(&format!(
            "pin-toolkit: warning: .gitlab-ci.yml:1: {reason}\n"
        )),
        "{}",
        out.stderr
    );
    assert_eq!(
        after,
        format!("component: gitlab.com/g/tj/c@{X}  # 1.2.0\n")
    );
}

/// PT-V14 (P §10.6, VD56; D217, D228): the classes of a moved tag. A
/// blocked move (git: the exact component; image under `image-exact =
/// "block"`) is `unresolved (tag moved: …)` of `reason_class` `moved`, the
/// first summary line with its hint, exit 1. A warned or accepted move is
/// `pinned`, with no `reason_class`, and one `warnings[]` entry of class
/// `moved`. JSON and exit code are the same at every level.
#[tokio::test]
async fn moved_tag_classes() {
    let f = start_fakes().await;
    let r = default_reasons();
    // Default: git blocks (row 7), the image warns (row 2).
    let out = run(&f, &scratch("moved-classes", None), &["--json"], &[]).await;
    let v = json(&out);
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(json_row(&v, 7)["status"], "unresolved");
    assert_eq!(json_row(&v, 7)["reason_class"], "moved");
    assert_eq!(json_row(&v, 2)["status"], "pinned");
    assert!(json_row(&v, 2).get("reason_class").is_none(), "{v}");
    let warned = serde_json::json!([{
        "class": "moved", "file": ".gitlab-ci.yml", "line": 2, "message": r.l2,
    }]);
    assert_eq!(
        v["warnings"], warned,
        "one moved warning, the blocked row is none"
    );
    // The summary: the `moved` line first, with the hint and the site.
    let root = scratch("moved-classes-human", None);
    write(&root, ".gitlab-ci.yml", &(text() + "late:\n  image: $Z\n"));
    let out = run(&f, &root, &[], &[]).await;
    let lines: Vec<&str> = out.stderr.lines().collect();
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert_eq!(
        lines[0],
        "pin-toolkit: summary: 1 skipped, 1 unresolved, 1 warning"
    );
    let hint = "a pinned tag now points to another digest or commit: possible supply-chain \
                attack; verify the move, then re-run with --accept-moved";
    let moved = format!("pin-toolkit: summary: moved: 1 unresolved ({hint}): .gitlab-ci.yml:7");
    assert_eq!(lines[1], moved, "{}", out.stderr);
    assert!(
        lines[2].starts_with("pin-toolkit: summary: policy: "),
        "{}",
        out.stderr
    );
    // The image under `image-exact = "block"` is blocked like git.
    let config = "version = 1\n[moved-tags]\nimage-exact = \"block\"\n";
    let out = run(
        &f,
        &scratch("moved-classes-image", Some(config)),
        &["--json"],
        &[],
    )
    .await;
    let v = json(&out);
    assert_eq!(json_row(&v, 2)["status"], "unresolved");
    assert_eq!(json_row(&v, 2)["reason_class"], "moved");
    assert_eq!(
        v["warnings"],
        serde_json::json!([]),
        "blocked rows are no warnings"
    );
    // `--accept-moved`: the component is pinned, no class, one moved warning.
    let tags = vec![("1.1.0", common::TAG_OLD)];
    let (out, _) = tj_run(
        "moved-classes-accept",
        tags.clone(),
        &["--accept-moved", "--json"],
    )
    .await;
    let v = json(&out);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(json_row(&v, 1)["status"], "pinned");
    assert!(json_row(&v, 1).get("reason_class").is_none(), "{v}");
    let classes: Vec<&str> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["class"].as_str().unwrap())
        .collect();
    assert_eq!(classes.iter().filter(|c| **c == "moved").count(), 1, "{v}");
    assert!(
        classes.iter().all(|c| matches!(*c, "moved" | "config")),
        "{v}"
    );
    let (out, _) = tj_run("moved-classes-block", tags, &["--json"]).await;
    let v = json(&out);
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(json_row(&v, 1)["reason_class"], "moved");
    // JSON and exit code do not depend on the level.
    let mut seen: Vec<(u8, String)> = Vec::new();
    for (i, flags) in [&["-q"][..], &[], &["-v"], &["--debug"]]
        .into_iter()
        .enumerate()
    {
        let root = scratch(&format!("moved-classes-level-{i}"), None);
        let argv: Vec<&str> = ["--json", "--dry-run"]
            .iter()
            .chain(flags)
            .copied()
            .collect();
        let out = run(&f, &root, &argv, &[]).await;
        seen.push((out.code, out.stdout));
    }
    assert!(
        seen.iter().all(|s| *s == seen[0]),
        "levels differ: {:?}",
        seen.iter().map(|s| s.0).collect::<Vec<_>>()
    );
}

/// The new-tag variant: 1.1.0 re-pointed and a fresh 1.3.0 at `X` with a
/// forged (old) tagger date and no release, so `--min-age-days 14` lets it
/// pass: the bump is still blocked; `--accept-moved` updates to 1.3.0.
#[tokio::test]
async fn update_blocks_bump_to_a_new_tag() {
    let tags = vec![("1.1.0", common::TAG_OLD), ("1.3.0", common::TAG_OLD)];
    let before = format!("component: gitlab.com/g/tj/c@{SHA0}  # 1.1.0\n");
    let aged = ["--update", "--min-age-days", "14"];
    let (out, after) = tj_run("moved-tj-new", tags.clone(), &aged).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert!(
        human_row(&out.stdout, 1)
            .contains(&format!("  unresolved ({})  ", blocked("1.1.0", SHA0, X))),
        "{}",
        out.stdout
    );
    assert_eq!(after, before);

    let accepted: Vec<&str> = aged.iter().copied().chain(["--accept-moved"]).collect();
    let (out, after) = tj_run("moved-tj-new-accept", tags, &accepted).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let reason = format!("{}; updated to 1.3.0", head("1.1.0", SHA0, X));
    assert!(
        human_row(&out.stdout, 1).contains(&format!("  updated ({reason})  ")),
        "{}",
        out.stdout
    );
    assert_eq!(
        after,
        format!("component: gitlab.com/g/tj/c@{X}  # 1.3.0\n")
    );
}

// ── Final review L1, decision 21 (a): env/CLI values that weaken the guard warn ──

/// The stderr line of `--accept-moved`.
const ACCEPT_WEAKENS: &str = "pin-toolkit: warning: --accept-moved weakens moved-tags.accept below the defaults and config files\n";

/// The stderr line of a source (env variable or flag) that sets `key`
/// weaker than the defaults and config files produce (no value named).
fn env_weakens(var: &str, key: &str) -> String {
    format!("pin-toolkit: warning: {var} weakens {key} below the defaults and config files\n")
}

/// One warning per key whose env variable or CLI flag sets an action
/// weaker than the defaults + repository file, before the run's own
/// lines; none for an equal or stronger value, none for the (reviewed)
/// repository file; stdout and JSON never carry it.
#[tokio::test]
async fn weakening_env_or_cli_warns() {
    let f = start_fakes().await;
    let git = env_weakens("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "moved-tags.git-exact");
    let image = env_weakens(
        "PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT",
        "moved-tags.image-exact",
    );
    type Row = (
        &'static str,
        &'static [&'static str],
        &'static [(&'static str, &'static str)],
        Option<&'static str>,
        Vec<String>,
    );
    let rows: Vec<Row> = vec![
        ("none", &[], &[], None, vec![]),
        (
            "git-warn",
            &[],
            &[("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "warn")],
            None,
            vec![git.clone()],
        ),
        (
            "git-quiet-image-quiet",
            &[],
            &[
                ("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "quiet"),
                ("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "quiet"),
            ],
            None,
            vec![git.clone(), image.clone()],
        ),
        (
            "equal-or-stronger",
            &[],
            &[
                ("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "block"),
                ("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "block"),
                ("PIN_TOOLKIT_MOVED_TAGS_FLOATING", "quiet"),
            ],
            None,
            vec![],
        ),
        (
            "accept",
            &["--accept-moved"],
            &[],
            None,
            vec![ACCEPT_WEAKENS.to_string()],
        ),
        (
            "accept-and-env",
            &["--accept-moved"],
            &[("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "warn")],
            None,
            vec![ACCEPT_WEAKENS.to_string(), git],
        ),
        (
            "repo-file",
            &[],
            &[],
            Some("version = 1\n[moved-tags]\ngit-exact = \"quiet\"\nimage-exact = \"quiet\"\n"),
            vec![],
        ),
        (
            "env-below-repo",
            &[],
            &[("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "warn")],
            Some("version = 1\n[moved-tags]\nimage-exact = \"block\"\n"),
            vec![image],
        ),
        (
            "env-above-repo",
            &[],
            &[("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "warn")],
            Some("version = 1\n[moved-tags]\ngit-exact = \"quiet\"\n"),
            vec![],
        ),
    ];
    for (name, flags, vars, config, want) in rows {
        for json in [false, true] {
            let root = scratch(&format!("moved-weakens-{name}-{json}"), config);
            let mut argv: Vec<&str> = flags.to_vec();
            if json {
                argv.push("--json");
            }
            let out = run(&f, &root, &argv, vars).await;
            let got: Vec<&str> = out
                .stderr
                .split_inclusive('\n')
                .filter(|l| l.contains(" weakens "))
                .collect();
            assert_eq!(got, want, "{name} json={json}: {}", out.stderr);
            assert!(
                no_summary(&out.stderr).starts_with(&want.concat()),
                "{name} json={json}: first on stderr: {}",
                out.stderr
            );
            // T25 (D220): a `--json` run lists the warning in `warnings[]`,
            // never in a row; the human stdout never names it.
            let shown = if json {
                self::json(&out)["results"].to_string()
            } else {
                out.stdout.clone()
            };
            assert!(!shown.contains("weakens"), "{name} json={json}");
        }
    }
}

/// Final review L1 (D131): `PIN_TOOLKIT_CONFIG`, `--config` or
/// `--no-config` bypassing an existing `<root>/.pin-toolkit.toml` is named
/// once on stderr with the source and the file, plus the guard keys the
/// replacement (or no file) sets weaker than the committed file — names
/// only; never on stdout.
#[tokio::test]
async fn bypassing_the_repo_file_warns() {
    let f = start_fakes().await;
    const COMMITTED: &str =
        "version = 1\n[moved-tags]\ngit-exact = \"block\"\nimage-exact = \"block\"\n";
    let weakens = |src: &str| {
        format!(
            "pin-toolkit: warning: {src} bypasses .pin-toolkit.toml and weakens \
             moved-tags.image-exact\n"
        )
    };
    type Row = (
        &'static str,
        Option<&'static str>,
        &'static [&'static str],
        &'static [(&'static str, &'static str)],
        Vec<String>,
    );
    let rows: Vec<Row> = vec![
        ("committed-only", Some(COMMITTED), &[], &[], vec![]),
        (
            "env-weak",
            Some(COMMITTED),
            &[],
            &[("PIN_TOOLKIT_CONFIG", "weak.toml")],
            vec![weakens("PIN_TOOLKIT_CONFIG")],
        ),
        (
            "flag-weak",
            Some(COMMITTED),
            &["--config", "weak.toml"],
            &[("PIN_TOOLKIT_CONFIG", "strong.toml")],
            vec![weakens("--config")],
        ),
        (
            "no-config",
            Some(COMMITTED),
            &["--no-config"],
            &[("PIN_TOOLKIT_CONFIG", "strong.toml")],
            vec![weakens("--no-config")],
        ),
        (
            "flag-strong",
            Some(COMMITTED),
            &["--config", "strong.toml"],
            &[],
            vec!["pin-toolkit: warning: --config bypasses .pin-toolkit.toml\n".into()],
        ),
        (
            "flag-names-the-committed-file",
            Some(COMMITTED),
            &["--config", ".pin-toolkit.toml"],
            &[],
            vec![],
        ),
        (
            "no-committed-file",
            None,
            &["--config", "weak.toml"],
            &[],
            vec![],
        ),
    ];
    for (name, committed, flags, vars, want) in rows {
        let root = scratch(&format!("repo-bypass-{name}"), committed);
        write(&root, "weak.toml", "version = 1\n");
        write(
            &root,
            "strong.toml",
            "version = 1\n[moved-tags]\nimage-exact = \"block\"\nfloating = \"block\"\n",
        );
        let out = run(&f, &root, flags, vars).await;
        let got: Vec<&str> = out
            .stderr
            .split_inclusive('\n')
            .filter(|l| l.contains(" bypasses "))
            .collect();
        assert_eq!(got, want, "{name}: {}", out.stderr);
        assert!(!out.stdout.contains("bypasses"), "{name}");
    }
}

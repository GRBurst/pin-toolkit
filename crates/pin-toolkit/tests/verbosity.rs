//! M-O (PT-V5, PT-C13): the JSON rows carry `reason_class` on skipped and
//! unresolved rows only. The stdout, the rows' other keys and the exit code
//! of a run are not changed by the class (D217, D220).
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::*;
use serde_json::Value;
use support::{fakes, group, no_summary, repo, run_group, run_tuned, write};

/// The ten classes of P §10.2 / D217, as JSON values.
const CLASSES: [&str; 10] = [
    "moved",
    "trust",
    "follow",
    "error",
    "shared",
    "outside",
    "unknown-value",
    "frozen",
    "policy",
    "off",
];

/// The row keys of the JSON report (P §10.4; `reason_class` after `reason`).
const ROW_KEYS: [&str; 10] = [
    "plugin",
    "kind",
    "file",
    "line",
    "reference",
    "old",
    "new",
    "status",
    "reason",
    "reason_class",
];

/// `pin-toolkit gitlab-ci --json [--update] {name}` in `dir`: the parsed
/// stdout.
async fn json_of(f: &Fakes, dir: &std::path::Path, name: &str, update: bool) -> Value {
    let mut argv = vec!["pin-toolkit", "gitlab-ci", "--concurrency", "4", "--json"];
    if update {
        argv.push("--update");
    }
    argv.push(name);
    let out = run_tuned(dir, &argv, &[], fakes(f.registry.uri(), f.gitlab.uri())).await;
    serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{name}: stdout is not JSON ({e}): {:?}", out.stdout))
}

/// PT-V5 (D217, D220): every fixture, pin and update: `reason_class` is
/// present iff the row is skipped or unresolved, its value is one of the
/// ten classes, and no other row key appears.
#[tokio::test]
async fn json_reason_class() {
    let f = start_fakes().await;
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let file = scratch_copy(&fx, m, "verbosity-json");
            let dir = file.parent().unwrap().to_path_buf();
            std::fs::create_dir_all(dir.join(".git")).unwrap();
            let name = file.file_name().unwrap().to_str().unwrap();
            let json = json_of(&f, &dir, name, matches!(m, Mode::Update)).await;
            for row in json["results"].as_array().unwrap() {
                let id = format!("{}/{}: {row}", fx.stem, m.tag());
                let skip = matches!(row["status"].as_str(), Some("skipped" | "unresolved"));
                match row.get("reason_class") {
                    Some(c) => {
                        assert!(skip, "{id}");
                        let c = c.as_str().unwrap();
                        assert!(CLASSES.contains(&c), "{id}");
                    }
                    None => assert!(!skip, "{id}"),
                }
                for k in row.as_object().unwrap().keys() {
                    assert!(ROW_KEYS.contains(&k.as_str()), "{id}: key {k}");
                }
            }
            std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
        }
    }
}

/// PT-C13 (D217): a third-party component under a `style = "off"` rule is a
/// skipped row of class `off`.
#[tokio::test]
async fn component_off_is_class_off() {
    let f = start_fakes().await;
    let root = repo("verbosity-component-off");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:component\"\nwhose = \"third-party\"\nstyle = \"off\"\n",
    );
    write(
        &root,
        ".gitlab-ci.yml",
        "include:\n  - component: gitlab.com/g/p/name@1.0.0\n",
    );
    let json = json_of(&f, &root, ".gitlab-ci.yml", false).await;
    let rows = json["results"].as_array().unwrap();
    assert!(
        rows.iter().any(|r| r["kind"] == "component"
            && r["status"] == "skipped"
            && r["reason_class"] == "off"),
        "{rows:?}"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// PT-V3 (P §10.2, D233): `-v` notes each collected project and the repo
/// file it reads (`none` without one); group files arrive with M-G. The
/// notes are sorted, absent at default, and `verbosity = "verbose"` in the
/// global file equals `-v`.
#[tokio::test]
async fn verbose_notes() {
    let g = group("verbosity-project-notes");
    std::fs::create_dir_all(g.join("sub/.git")).unwrap();
    write(&g, ".pin-toolkit.toml", "version = 1\n");
    write(&g, "sub/.gitlab-ci.yml", "image: $X\n");
    let want = "pin-toolkit: note: project .: group none; repo .pin-toolkit.toml\n\
                pin-toolkit: note: project sub: group none; repo none\n";
    let argv = ["pin-toolkit", "--dry-run"];
    let out = run_group(&g, &argv, &[], |_| {}).await;
    assert_eq!(
        (out.code, no_summary(&out.stderr).as_str()),
        (0, ""),
        "default: no notes"
    );
    let out = run_group(&g, &["pin-toolkit", "--dry-run", "-v"], &[], |_| {}).await;
    assert_eq!(
        (out.code, no_summary(&out.stderr).as_str()),
        (0, want),
        "-v"
    );
    let xdg = repo("verbosity-project-notes-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\nverbosity = \"verbose\"\n",
    );
    let vars = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
    let out = run_group(&g, &argv, &vars, |_| {}).await;
    let stderr = no_summary(&out.stderr);
    assert_eq!((out.code, stderr.as_str()), (0, want), "global verbose");
}

/// PT-V2 (PD27, D224): `-q` hides the `ok` and `skipped` rows of the human
/// report and nothing else: the totals line is the default run's, the
/// stderr is the error lines only (no warning), the exit code and the JSON
/// stdout are the default run's.
#[tokio::test]
async fn quiet_filters() {
    let f = start_fakes().await;
    let fx = fixtures().into_iter().find(|x| x.stem == "ci-components");
    let file = scratch_copy(&fx.unwrap(), Mode::Pin, "verbosity-quiet");
    let dir = file.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    let vars = [("PIN_TOOLKIT_NOPE", "1")];
    let run = |extra: &'static [&'static str]| {
        let mut argv = vec![
            "pin-toolkit",
            "gitlab-ci",
            "--dry-run",
            "--concurrency",
            "4",
        ];
        argv.extend(extra);
        argv.push(name);
        let (dir, vars, tune) = (&dir, &vars, fakes(f.registry.uri(), f.gitlab.uri()));
        async move { run_tuned(dir, &argv, vars, tune).await }
    };
    let (default, quiet) = (run(&[]).await, run(&["-q"]).await);
    let hidden = |l: &&str| l.contains("  ok  ") || l.contains("  skipped (");
    assert_eq!(
        default.stdout.lines().filter(hidden).count(),
        2,
        "{default:?}"
    );
    let want: Vec<&str> = default.stdout.lines().filter(|l| !hidden(l)).collect();
    assert_eq!(
        want.len(),
        6,
        "4 pinned, 1 unresolved, the totals: {want:?}"
    );
    assert_eq!(quiet.stdout.lines().collect::<Vec<_>>(), want);
    assert_eq!(quiet.stdout.lines().last(), default.stdout.lines().last());
    assert_eq!(quiet.code, default.code);
    assert_eq!(quiet.code, 1, "an unresolved row: exit 1");
    assert_eq!(quiet.stderr, "", "quiet: error lines only");
    assert!(
        default
            .stderr
            .contains("warning: ignoring unknown environment variable"),
        "{}",
        default.stderr
    );
    let (json, json_quiet) = (run(&["--json"]).await, run(&["--json", "-q"]).await);
    assert_eq!(json_quiet.stdout, json.stdout);
    assert!(
        json.stdout.contains("\"skipped\""),
        "the JSON keeps every row"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `pin-toolkit --json --dry-run {extra}` in `dir` against the fakes: the
/// run and its parsed stdout.
async fn json_run(
    f: &Fakes,
    dir: &std::path::Path,
    extra: &[&str],
    vars: &[(&str, &str)],
) -> (pin_toolkit::Output, Value) {
    let mut argv = vec!["pin-toolkit", "--json", "--dry-run"];
    argv.extend(extra);
    let out = run_tuned(dir, &argv, vars, fakes(f.registry.uri(), f.gitlab.uri())).await;
    let v = serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {out:?}"));
    (out, v)
}

/// A CI file with one exact image whose pinned digest is not the registry's
/// today (a warn-level move, D80: line 2) and no network need otherwise.
const MOVED_TEXT: &str = "exact:\n  image: alpine:3.20.1@sha256:0000000000000000000000000000000000000000000000000000000000000000\n";

/// PT-V5 (P §10.4, D220, D236, D237): `warnings` holds every settled
/// warning and never a note, one entry per class of source: an unknown env
/// variable (config), a warn-level move (moved, file and line), a plugin
/// named by `--only` whose `run` is false (config, decided after the run),
/// an invalid `.gitignore` pattern (config, structured file and line).
#[tokio::test]
async fn json_warnings() {
    let f = start_fakes().await;
    let root = repo("verbosity-warn-env");
    write(&root, ".gitlab-ci.yml", "image: $X\n");
    let (_, v) = json_run(&f, &root, &[], &[("PIN_TOOLKIT_NOPE", "1")]).await;
    let want = serde_json::json!([{
        "class": "config",
        "message": "ignoring unknown environment variable PIN_TOOLKIT_NOPE",
    }]);
    assert_eq!(v["warnings"], want, "{v}");

    let moved = repo("verbosity-warn-moved");
    write(&moved, ".gitlab-ci.yml", MOVED_TEXT);
    let (out, v) = json_run(&f, &moved, &[], &[]).await;
    let w = v["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{v}");
    assert_eq!(
        (&w[0]["class"], &w[0]["file"], &w[0]["line"]),
        (&"moved".into(), &".gitlab-ci.yml".into(), &2.into()),
        "{v}"
    );
    let message = w[0]["message"].as_str().unwrap();
    assert!(message.starts_with("tag moved: 3.20.1 was "), "{message}");
    assert!(message.contains("re-pinned (moved-tags.image-exact = warn)"));
    assert!(
        out.stderr
            .contains(&format!("warning: .gitlab-ci.yml:2: {message}"))
    );

    let off = group("verbosity-warn-named-off");
    write(
        &off,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nrun = false\n",
    );
    let argv = ["pin-toolkit", "--json", "--dry-run", "--only", "gitlab-ci"];
    let out = run_group(&off, &argv, &[], |_| {}).await;
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    let want = serde_json::json!([{
        "class": "config",
        "message": "plugin gitlab-ci is named by --only/PIN_TOOLKIT_ONLY but \
                    plugins.gitlab-ci.run = false: nothing ran for it",
    }]);
    assert_eq!(v["warnings"], want, "{v}");

    let ignore = repo("verbosity-warn-gitignore");
    write(&ignore, ".gitlab-ci.yml", "image: $X\n");
    write(&ignore, ".gitignore", "target/\n[z-a]\n");
    let (_, v) = json_run(&f, &ignore, &[], &[]).await;
    let w = v["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{v}");
    assert_eq!(
        (&w[0]["class"], &w[0]["file"], &w[0]["line"]),
        (&"config".into(), &".gitignore".into(), &2.into()),
        "{v}"
    );
    let message = w[0]["message"].as_str().unwrap();
    assert!(message.contains("'[z-a]'"), "{message}");
    assert!(
        !message.starts_with(".gitignore"),
        "no location prefix: {message}"
    );

    // Notes never reach the JSON: `-v` prints the project note, the
    // `warnings` key stays an empty array.
    let verbose = repo("verbosity-warn-notes");
    write(&verbose, ".pin-toolkit.toml", "version = 1\n");
    write(&verbose, ".gitlab-ci.yml", "image: $X\n");
    let (out, v) = json_run(&f, &verbose, &["-v"], &[]).await;
    assert!(
        out.stderr.contains("pin-toolkit: note: project ."),
        "{}",
        out.stderr
    );
    assert_eq!(v["warnings"], serde_json::json!([]), "{v}");
    for d in [root, moved, off, ignore, verbose] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// PT-V5 (PA4, D220): the `--json` stdout is the same at every level and
/// summary setting, over three fixtures, one of them with a warning.
#[tokio::test]
async fn json_ignores_level() {
    let f = start_fakes().await;
    let mut cases: Vec<(String, std::path::PathBuf)> = Vec::new();
    for stem in ["ci-pipeline", "ci-components"] {
        let fx = fixtures().into_iter().find(|x| x.stem == stem).unwrap();
        let file = scratch_copy(&fx, Mode::Pin, "verbosity-levels");
        std::fs::create_dir_all(file.parent().unwrap().join(".git")).unwrap();
        cases.push((fx.name.clone(), file.parent().unwrap().to_path_buf()));
    }
    let moved = repo("verbosity-levels-moved");
    write(&moved, ".gitlab-ci.yml", MOVED_TEXT);
    cases.push((".gitlab-ci.yml".into(), moved));
    let flags: [&[&str]; 5] = [&[], &["-q"], &["-v"], &["--debug"], &["--no-summary"]];
    for (name, dir) in &cases {
        let (base, v) = json_run(&f, dir, &["gitlab-ci", name], &[]).await;
        assert!(v["warnings"].is_array(), "{name}: {v}");
        let warned = usize::from(name == ".gitlab-ci.yml");
        assert_eq!(v["warnings"].as_array().unwrap().len(), warned, "{name}");
        for extra in flags {
            let mut args = extra.to_vec();
            args.extend(["gitlab-ci", name]);
            let (out, _) = json_run(&f, dir, &args, &[]).await;
            let got = (out.code, &out.stdout);
            assert_eq!(got, (base.code, &base.stdout), "{name} {extra:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// R-SUMMARY (D240): `no_summary` drops the lines starting
/// `pin-toolkit: summary: ` and nothing else; a text without one is equal.
#[test]
fn no_summary_drops_only_summary_lines() {
    let mixed = "pin-toolkit: a.yml:1: e\n\
                 pin-toolkit: summary: 1 skipped, 0 unresolved, 1 warning\n\
                 pin-toolkit: summary: policy: 1 skipped (x): a.yml:1\n\
                 pin-toolkit: warning: w\n\
                 not pin-toolkit: summary: inside\n\
                 pin-toolkit: summary:no space\n\
                 last without newline";
    let want = "pin-toolkit: a.yml:1: e\n\
                pin-toolkit: warning: w\n\
                not pin-toolkit: summary: inside\n\
                pin-toolkit: summary:no space\n\
                last without newline";
    assert_eq!(no_summary(mixed), want);
    for plain in ["", "pin-toolkit: warning: w\n", "a\n\nb", want] {
        assert_eq!(no_summary(plain), plain);
    }
}

/// §G.3 fixture: a skipped `off` component (rule), a skipped `policy`
/// include (templated reference), an unresolved `error` image (the fake
/// registry answers 404 for `mystery`) and a pinned image.
fn summary_repo(name: &str) -> std::path::PathBuf {
    let root = repo(name);
    let rule =
        "[[pin.rules]]\nwhat = \"gitlab-ci:component\"\nwhose = \"third-party\"\nstyle = \"off\"\n";
    write(&root, ".pin-toolkit.toml", &format!("version = 1\n{rule}"));
    let ci = "include:\n  - component: gitlab.com/g/p/name@1.0.0\n  - project: g/p\n    ref: $CI_COMMIT_REF_NAME\n\
              broken:\n  image: mystery:1.0\nfine:\n  image: alpine:3.20\n";
    write(&root, ".gitlab-ci.yml", ci);
    root
}

/// `pin-toolkit --dry-run {extra}` in `dir` against the fakes.
async fn dry_run(
    f: &Fakes,
    dir: &std::path::Path,
    extra: &[&str],
    vars: &[(&str, &str)],
) -> pin_toolkit::Output {
    let mut argv = vec!["pin-toolkit", "--dry-run"];
    argv.extend(extra);
    run_tuned(dir, &argv, vars, fakes(f.registry.uri(), f.gitlab.uri())).await
}

const NOPE: [(&str, &str); 1] = [("PIN_TOOLKIT_NOPE", "1")];
const NOPE_WARNING: &str =
    "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n";

/// PT-V9 end to end (P §10.6, D221–D223): the block on stderr after the
/// error lines: header, one line per class in summary order (`error`,
/// `policy`, `off`; `off` without sites), then the warning, last.
#[tokio::test]
async fn summary_e2e() {
    let f = start_fakes().await;
    let root = summary_repo("verbosity-summary-e2e");
    let out = dry_run(&f, &root, &[], &NOPE).await;
    assert_eq!(out.code, 1, "an unresolved row: {}", out.stdout);
    let lines: Vec<&str> = out.stderr.lines().collect();
    assert!(lines[0].starts_with("pin-toolkit: summary: 2 skipped, 1 unresolved, 1 warning"));
    let classes: Vec<&str> = lines[1..4].iter().map(|l| &l[..30.min(l.len())]).collect();
    assert!(
        lines[1].starts_with("pin-toolkit: summary: error: "),
        "{classes:?}"
    );
    assert!(
        lines[2].starts_with("pin-toolkit: summary: policy: "),
        "{classes:?}"
    );
    assert!(
        lines[3].starts_with("pin-toolkit: summary: off: "),
        "{classes:?}"
    );
    assert!(
        !lines[3].contains(".gitlab-ci.yml:"),
        "off has no sites: {}",
        lines[3]
    );
    assert_eq!(out.stderr.lines().last(), NOPE_WARNING.lines().next());
    insta::assert_snapshot!("summary_e2e", redact(&out.stderr));
    std::fs::remove_dir_all(root).unwrap();
}

/// PT-V10 (D226, PD64): `--no-summary`, `PIN_TOOLKIT_SUMMARY=false` and a
/// global `summary = false` print no `summary:` line; the warning is
/// printed once, after the error lines, with the switch on or off.
#[tokio::test]
async fn summary_switch() {
    let f = start_fakes().await;
    let root = summary_repo("verbosity-summary-switch");
    write(&root, "bad.gitlab-ci.yml", "a: b: c\n");
    let error = "pin-toolkit: bad.gitlab-ci.yml:1: invalid YAML: mapping values are not \
                 allowed in this context\n";
    let xdg = repo("verbosity-summary-switch-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\nsummary = false\n",
    );
    let xdg_dir = xdg.to_str().unwrap();
    let env_off = [("PIN_TOOLKIT_NOPE", "1"), ("PIN_TOOLKIT_SUMMARY", "false")];
    let global_off = [("PIN_TOOLKIT_NOPE", "1"), ("XDG_CONFIG_HOME", xdg_dir)];
    let off = [
        dry_run(&f, &root, &["--no-summary"], &NOPE).await,
        dry_run(&f, &root, &[], &env_off).await,
        dry_run(&f, &root, &[], &global_off).await,
    ];
    for out in off {
        assert_eq!(out.code, 2, "{}", out.stderr);
        assert_eq!(out.stderr, format!("{error}{NOPE_WARNING}"));
    }
    // On again (a flag over the global file): the block, the warning once,
    // last, after the error line.
    let on = dry_run(&f, &root, &["--summary"], &global_off).await;
    assert!(on.stderr.starts_with(error), "{}", on.stderr);
    assert!(
        on.stderr.contains("pin-toolkit: summary: "),
        "{}",
        on.stderr
    );
    assert!(on.stderr.ends_with(NOPE_WARNING), "{}", on.stderr);
    assert_eq!(on.stderr.matches(NOPE_WARNING).count(), 1, "{}", on.stderr);
    assert_eq!(
        support::no_summary(&on.stderr),
        format!("{error}{NOPE_WARNING}")
    );
    for d in [root, xdg] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// PT-V12 (D19, D222): five sites of one class: three and `, … +2 more` at
/// default, all five at `-v`; a run with only pinned/ok rows and no warning
/// prints no block.
#[tokio::test]
async fn summary_verbose_and_empty() {
    let f = start_fakes().await;
    let root = repo("verbosity-summary-sites");
    let ci: String = (1..=5)
        .map(|i| format!("j{i}:\n  image: $X{i}\n"))
        .collect();
    write(&root, ".gitlab-ci.yml", &ci);
    let class =
        "pin-toolkit: summary: policy: 5 skipped (the tool's rules leave this reference alone): ";
    let default = dry_run(&f, &root, &[], &[]).await;
    let want = format!("{class}.gitlab-ci.yml:2, .gitlab-ci.yml:4, .gitlab-ci.yml:6, … +2 more\n");
    assert!(default.stderr.contains(&want), "{}", default.stderr);
    let verbose = dry_run(&f, &root, &["-v"], &[]).await;
    let sites = (1..=5).map(|i| format!(".gitlab-ci.yml:{}", 2 * i));
    let want = format!("{class}{}\n", sites.collect::<Vec<_>>().join(", "));
    assert!(verbose.stderr.contains(&want), "{}", verbose.stderr);
    assert!(!verbose.stderr.contains("more"), "{}", verbose.stderr);
    let clean = repo("verbosity-summary-empty");
    write(&clean, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = dry_run(&f, &clean, &[], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    for d in [root, clean] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// PT-V2 part (PD27): `-q` prints no block, whatever the rows and warnings.
#[tokio::test]
async fn summary_quiet() {
    let f = start_fakes().await;
    let root = summary_repo("verbosity-summary-quiet");
    let quiet = dry_run(&f, &root, &["-q"], &NOPE).await;
    assert_eq!(
        (quiet.code, quiet.stderr.as_str()),
        (1, ""),
        "{}",
        quiet.stdout
    );
    let default = dry_run(&f, &root, &[], &NOPE).await;
    assert!(
        default.stderr.contains("pin-toolkit: summary: "),
        "{}",
        default.stderr
    );
    std::fs::remove_dir_all(root).unwrap();
}

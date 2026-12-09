//! M-O (PT-V5, PT-C13): the JSON rows carry `reason_class` on skipped and
//! unresolved rows only. The stdout, the rows' other keys and the exit code
//! of a run are not changed by the class (D217, D220).
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::*;
use serde_json::Value;
use support::{
    ANYWAY_ALL, fakes, group, no_summary, repo, run_group, run_pass_repo, run_tuned, write,
};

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
                pin-toolkit: note: project sub: group none; repo none\n\
                pin-toolkit: note: sub/.gitlab-ci.yml:1: $X not resolved ($X is not defined in \
                the CI files (a settings, group, instance or run-time variable))\n";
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
    std::fs::remove_dir_all(g).unwrap();
    std::fs::remove_dir_all(xdg).unwrap();
}

/// The lines of `stderr` that note a variable (VD68), in order, whatever
/// their label.
fn var_note_lines(stderr: &str) -> Vec<&str> {
    let notes = stderr.lines().filter(|l| l.contains(" not resolved ("));
    notes.collect()
}

/// T25 (VD68, PT-V13, row 86): one note `<file>:<line>: $NAME not
/// resolved (<reason>)` per site and name, sorted, at `-v`, `--debug` and
/// `verbosity = "verbose"` only; the default and quiet stderr hold none,
/// and the JSON stdout is equal at every level.
#[tokio::test]
async fn variable_notes_at_verbose() {
    let root = repo("verbosity-var-notes");
    let ci = "b:\n  image: $B\na:\n  image: $A\nc:\n  image: $A\n";
    write(&root, ".gitlab-ci.yml", ci);
    let xdg = repo("verbosity-var-notes-xdg");
    let global = "version = 1\nverbosity = \"verbose\"\n";
    write(&xdg, "pin-toolkit/config.toml", global);
    let verbose = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
    let note = |line: usize, name: &str| {
        format!(
            "pin-toolkit: note: .gitlab-ci.yml:{line}: ${name} not resolved (${name} is not \
             defined in the CI files (a settings, group, instance or run-time variable))"
        )
    };
    let want = [note(2, "B"), note(4, "A")];
    // (flags, the global `verbosity = "verbose"`, noted)
    let levels: [(&[&str], bool, bool); 5] = [
        (&[], false, false),
        (&["-q"], false, false),
        (&["-v"], false, true),
        (&["--debug"], false, true),
        (&[], true, true),
    ];
    let mut json = Vec::new();
    for (flags, global, noted) in levels {
        let vars: &[(&str, &str)] = if global { &verbose } else { &[] };
        let notes: &[String] = if noted { &want } else { &[] };
        let argv: Vec<&str> = ["pin-toolkit", "--dry-run"]
            .iter()
            .chain(flags)
            .copied()
            .collect();
        let out = run_group(&root, &argv, vars, |_| {}).await;
        assert_eq!(
            var_note_lines(&out.stderr),
            notes,
            "{flags:?}: {}",
            out.stderr
        );
        let argv: Vec<&str> = argv.into_iter().chain(["--json"]).collect();
        json.push(run_group(&root, &argv, vars, |_| {}).await.stdout);
    }
    assert!(json.windows(2).all(|w| w[0] == w[1]), "{json:?}");
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(xdg).unwrap();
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

/// §G.3 fixture: a skipped `off` component (rule), a skipped
/// `unknown-value` include (`$CI_COMMIT_REF_NAME`, V1d2b.T21), an unresolved `error` image (the fake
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
/// `unknown-value`, `off`; `off` without sites), then the warning, last.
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
        lines[2].starts_with("pin-toolkit: summary: unknown-value: "),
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
        "pin-toolkit: summary: unknown-value: 5 skipped (the value is not known before run time): ";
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

/// One run of the acceptance grid (T27): `pin-toolkit [sub] --concurrency 1
/// --dry-run [--json] {flags} [file]` in `dir` with the env `vars`.
struct Case {
    name: &'static str,
    dir: std::path::PathBuf,
    sub: Option<&'static str>,
    file: Option<String>,
    vars: Vec<(&'static str, &'static str)>,
}

/// The tune of the grid: Docker Hub and GHCR (the gitlab-ci fixtures) and
/// quay.io (the helm maps fixture) at the registry fake, GitLab at its fake.
fn grid_tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
    move |env| {
        let quay = registry.clone();
        env.base_urls.registry.insert("quay.io".to_string(), quay);
        fakes(registry, gitlab)(env)
    }
}

impl Case {
    async fn run(&self, f: &Fakes, flags: &[&str], json: bool) -> pin_toolkit::Output {
        let mut argv = vec!["pin-toolkit"];
        argv.extend(self.sub);
        argv.extend(["--concurrency", "1", "--dry-run"]);
        argv.extend(json.then_some("--json"));
        argv.extend(flags);
        argv.extend(self.file.as_deref());
        run_tuned(&self.dir, &argv, &self.vars, grid_tune(f)).await
    }
}

/// The grid cases: two gitlab-ci fixtures, a run with three warnings (an
/// unknown variable, an unbuilt plugin table, a warn-level move) and, with
/// the helm plugin, the maps fixture (moved warnings too).
fn grid(tag: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, stem) in [("pipeline", "ci-pipeline"), ("components", "ci-components")] {
        let fx = fixtures().into_iter().find(|x| x.stem == stem).unwrap();
        let file = scratch_copy(&fx, Mode::Pin, &format!("verbosity-grid-{tag}"));
        std::fs::create_dir_all(file.parent().unwrap().join(".git")).unwrap();
        cases.push(Case {
            name,
            dir: file.parent().unwrap().to_path_buf(),
            sub: Some("gitlab-ci"),
            file: Some(fx.name),
            vars: vec![],
        });
    }
    let warned = repo(&format!("verbosity-grid-{tag}-warned"));
    write(&warned, ".gitlab-ci.yml", MOVED_TEXT);
    write(
        &warned,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.github-actions]\nrun = true\n",
    );
    cases.push(Case {
        name: "warned",
        dir: warned,
        sub: None,
        file: None,
        vars: NOPE.to_vec(),
    });
    #[cfg(feature = "helm")]
    {
        let maps = repo(&format!("verbosity-grid-{tag}-helm"));
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(src.join("../pin-helm/tests/fixtures/maps.yaml"));
        write(&maps, "maps.yaml", &text.unwrap());
        cases.push(Case {
            name: "helm-maps",
            dir: maps,
            sub: Some("helm"),
            file: Some("maps.yaml".into()),
            vars: vec![],
        });
    }
    cases
}

fn cleanup(cases: Vec<Case>) {
    for c in cases {
        std::fs::remove_dir_all(c.dir).unwrap();
    }
}

/// The output levels of P §10.1 as flags.
const LEVELS: [(&str, &[&str]); 4] = [
    ("quiet", &["-q"]),
    ("default", &[]),
    ("verbose", &["-v"]),
    ("debug", &["--debug"]),
];

/// The tune that maps `registry.example.com` to the registry fake.
fn example_tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    let registry = f.registry.uri();
    move |env| {
        let host = "registry.example.com".to_string();
        env.base_urls.registry.insert(host, registry);
    }
}

/// PT-V1 (P §10.2, §10.4; D221, D227, D228): one run with an unknown env
/// variable (config), a table for an unbuilt plugin (config) and a `whose`
/// rule with no origin remote (trust): each warning once, `warning:` prefix,
/// inside the summary block, in the JSON `warnings` with its class.
#[tokio::test]
async fn default_prints_warnings() {
    let f = start_fakes().await;
    let root = repo("verbosity-default-warnings");
    let config = "version = 1\n[plugins.github-actions]\nrun = true\n\
                  [[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
    write(&root, ".pin-toolkit.toml", config);
    let ci = "image: registry.example.com/group/app/x:1.0\n";
    write(&root, ".gitlab-ci.yml", ci);
    let argv = ["pin-toolkit", "--dry-run"];
    let out = run_tuned(&root, &argv, &NOPE, example_tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let want = [
        NOPE_WARNING,
        "pin-toolkit: warning: own registry path of . unknown (no origin remote); \
         only trusted-registries count\n",
        "pin-toolkit: warning: skipped (plugin github-actions not in this build)\n",
    ];
    let header = "pin-toolkit: summary: 0 skipped, 0 unresolved, 3 warnings\n";
    assert_eq!(out.stderr, format!("{header}{}", want.concat()));
    for w in want {
        assert_eq!(out.stderr.matches(w).count(), 1, "{w}");
    }
    let argv = ["pin-toolkit", "--dry-run", "--json"];
    let out = run_tuned(&root, &argv, &NOPE, example_tune(&f)).await;
    let json: Value = serde_json::from_str(&out.stdout).unwrap();
    let got: Vec<(&str, &str)> = json["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| (w["class"].as_str().unwrap(), w["message"].as_str().unwrap()))
        .collect();
    let text = |i: usize| {
        want[i]
            .strip_prefix("pin-toolkit: warning: ")
            .unwrap()
            .trim_end()
    };
    let expect = [("config", text(0)), ("trust", text(1)), ("config", text(2))];
    assert_eq!(got, expect, "{json}");
    std::fs::remove_dir_all(root).unwrap();
}

/// PT-V4 (P §10.2, D232, D234): `--debug` prints one `policy` line per
/// image, with the display path (never the scratch directory) and the
/// decision; the stdout is the default run's.
#[tokio::test]
async fn debug_policy_lines() {
    let f = start_fakes().await;
    let root = repo("verbosity-debug-policy");
    write(
        &root,
        ".gitlab-ci.yml",
        "a:\n  image: alpine:3.20\nb:\n  image: ghcr.io/org/img:v1\n",
    );
    let argv = ["pin-toolkit", "--dry-run", "--concurrency", "1"];
    let plain = run_tuned(&root, &argv, &[], grid_tune(&f)).await;
    let debug = [&argv[..], &["--debug"]].concat();
    let out = run_tuned(&root, &debug, &[], grid_tune(&f)).await;
    assert_eq!(out.stdout, plain.stdout, "stdout is the default run's");
    let policy: Vec<&str> = out
        .stderr
        .lines()
        .filter(|l| l.starts_with("pin-toolkit: debug: policy "))
        .collect();
    let tail = "where=literal whose=- -> style=digest update=off major=off min-age-days=0 (";
    let line = |n: usize, kind: &str| {
        format!("pin-toolkit: debug: policy .gitlab-ci.yml:{n} gitlab-ci:{kind} {tail}")
    };
    assert_eq!(policy.len(), 2, "{}", out.stderr);
    assert!(policy[0].starts_with(&line(2, "image")), "{}", policy[0]);
    assert!(policy[1].starts_with(&line(4, "image")), "{}", policy[1]);
    let dir = root.to_str().unwrap();
    assert!(
        !out.stderr.contains(dir),
        "no absolute path: {}",
        out.stderr
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// PT-V5, PT-V6 (PD30, PA4; D220): over every grid case, level and summary
/// setting the exit code and the `--json` stdout are the default run's.
#[tokio::test]
async fn levels_keep_exit_and_json() {
    let f = start_fakes().await;
    let cases = grid("levels");
    for c in &cases {
        let base = c.run(&f, &[], true).await;
        serde_json::from_str::<Value>(&base.stdout).unwrap();
        for (level, flags) in LEVELS {
            for summary in ["--summary", "--no-summary"] {
                let args = [flags, &[summary]].concat();
                let out = c.run(&f, &args, true).await;
                let id = format!("{} {level} {summary}", c.name);
                assert_eq!(out.code, base.code, "{id}");
                assert_eq!(out.stdout, base.stdout, "{id}");
            }
        }
    }
    cleanup(cases);
}

/// The `pin-toolkit: warning: ` lines of `stderr`, summary lines dropped.
fn warning_lines(stderr: &str) -> Vec<String> {
    support::no_summary(stderr)
        .split_inclusive('\n')
        .filter(|l| l.starts_with("pin-toolkit: warning: "))
        .map(str::to_string)
        .collect()
}

/// The JSON `warnings` of `stdout` rendered as the stderr lines they stand
/// for (`diag::line`).
fn json_warning_lines(stdout: &str) -> Vec<String> {
    use pin_core::diag::{Diagnostic, Severity, WarnClass, line};
    let v: Value = serde_json::from_str(stdout).unwrap();
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            line(&Diagnostic {
                severity: Severity::Warning,
                class: WarnClass::Config,
                file: w["file"].as_str().map(str::to_string),
                line: w["line"].as_u64().map(|l| l as usize),
                message: w["message"].as_str().unwrap().to_string(),
            })
        })
        .collect()
}

/// M3 / D237, a bijection: ∀ grid run with `--json` at level ≥ default the
/// warning lines of stderr are the JSON `warnings` rendered by `diag::line`,
/// as sequences (no stderr-only warning, no JSON-only one); at `-q` stderr
/// has none, the JSON keeps them.
#[tokio::test]
async fn warnings_match_stderr() {
    let f = start_fakes().await;
    let cases = grid("match");
    let mut total = 0;
    for c in &cases {
        for (level, flags) in LEVELS {
            for summary in ["--summary", "--no-summary"] {
                let args = [flags, &[summary]].concat();
                let out = c.run(&f, &args, true).await;
                let id = format!("{} {level} {summary}", c.name);
                let json = json_warning_lines(&out.stdout);
                if level == "quiet" {
                    assert_eq!(warning_lines(&out.stderr), Vec::<String>::new(), "{id}");
                } else {
                    assert_eq!(warning_lines(&out.stderr), json, "{id}: {}", out.stderr);
                    total += json.len();
                }
            }
        }
    }
    assert!(total >= 12, "the grid has warnings to compare: {total}");
    cleanup(cases);
}

/// `stderr` without the summary lines and the debug lines (their order is
/// the requests', not the summary's).
fn without_debug(stderr: &str) -> String {
    support::no_summary(stderr)
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("pin-toolkit: debug: "))
        .collect()
}

/// D226, R-SUMMARY: ∀ grid run, the stderr with the summary on, minus its
/// summary lines, is the stderr of the `--no-summary` run.
#[tokio::test]
async fn summary_off_equals_stripped() {
    let f = start_fakes().await;
    let cases = grid("off");
    let mut blocks = 0;
    for c in &cases {
        for (level, flags) in LEVELS {
            let off = [flags, &["--no-summary"]].concat();
            let (on, off) = (c.run(&f, flags, false).await, c.run(&f, &off, false).await);
            let id = format!("{} {level}", c.name);
            assert_eq!(
                without_debug(&on.stderr),
                without_debug(&off.stderr),
                "{id}"
            );
            assert!(!off.stderr.contains("pin-toolkit: summary: "), "{id}");
            blocks += on.stderr.matches("pin-toolkit: summary: ").count();
        }
    }
    assert!(blocks > 0, "some run prints a block");
    cleanup(cases);
}

/// PD26 (plan review L3): `--debug` overrides a global `verbosity = "quiet"`:
/// the warning and the `-v`-only note (the D209 gitlab.com note) are printed,
/// and stdout keeps its skipped rows (not the quiet filter); without debug
/// the same run prints neither. The fixture reaches no policy decision, so
/// no `debug:` line is asserted (`debug_policy_lines` covers those).
#[tokio::test]
async fn debug_overrides_quiet() {
    let root = repo("verbosity-debug-quiet");
    support::origin(&root, "https://gitlab.com/Group/App.git");
    let rule = "version = 1\n[[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
    write(&root, ".pin-toolkit.toml", rule);
    write(&root, ".gitlab-ci.yml", "image: $X\n");
    let xdg = repo("verbosity-debug-quiet-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\nverbosity = \"quiet\"\n",
    );
    let vars = |debug: &'static str| {
        let mut v = vec![("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
        v.extend([
            ("PIN_TOOLKIT_NOPE", "1"),
            ("PIN_TOOLKIT_TRUST_GITLAB_REGISTRY", "true"),
        ]);
        v.extend((!debug.is_empty()).then_some(("PIN_TOOLKIT_DEBUG", debug)));
        v
    };
    let argv = ["pin-toolkit", "--dry-run"];
    let quiet = support::run_in(&root, &argv, &vars("")).await;
    assert_eq!(quiet.stderr, "", "quiet: nothing on stderr");
    let skipped_row = "  skipped (";
    assert!(!quiet.stdout.contains(skipped_row), "{}", quiet.stdout);
    let out = support::run_in(&root, &argv, &vars("1")).await;
    let note = "pin-toolkit: note: project .: trust-gitlab-registry has no effect on gitlab.com\n";
    assert!(out.stderr.contains(note), "{}", out.stderr);
    assert!(out.stderr.contains(NOPE_WARNING), "{}", out.stderr);
    assert!(
        out.stdout.contains(skipped_row),
        "default rows: {}",
        out.stdout
    );
    let default = support::run_in(&root, &argv, &[("XDG_CONFIG_HOME", "/nonexistent")]).await;
    assert_eq!(out.stdout, default.stdout, "stdout as default");
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(xdg).unwrap();
}

/// The `verbose-notes` fixture (S66, row 86): the run file, a second
/// pipeline (`remote.gitlab-ci.yml`, an orphan root) with the include it
/// does not follow, and that include's file (`ci/unread.yml`, read by no
/// run here). The unread include is not in `.gitlab-ci.yml`'s pipeline, so
/// VD5 (row 82) skips only `$REG/app:$T`.
const VERBOSE_CI: &str = include_str!("fixtures/verbose-notes/.gitlab-ci.yml");
const VERBOSE_REMOTE: &str = include_str!("fixtures/verbose-notes/remote.gitlab-ci.yml");
const VERBOSE_UNREAD: &str = include_str!("fixtures/verbose-notes/ci/unread.yml");

/// The A3 note lines of `stderr` (VD68: `pin-toolkit: note: <file>:<line>:
/// $NAME not resolved (<reason>)`), in order.
fn notes_of(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|l| l.contains(": note: ") && l.contains(" not resolved ("))
        .map(str::to_string)
        .collect()
}

/// S66 (row 86, VD68; D422): at `-v`, `--debug` and `verbosity = "verbose"`
/// (global file) every variable found but not resolved gets one note per
/// (site, name, reason) with its reason; `GO_IMAGE` is pinned and gets
/// none; the default stderr has none; the global level equals `-v`; stdout
/// and JSON equal across levels.
#[tokio::test]
async fn s66_row86_verbose_notes() {
    let f = start_fakes().await;
    let g = group("verbosity-s66");
    write(&g, ".gitlab-ci.yml", VERBOSE_CI);
    write(&g, "remote.gitlab-ci.yml", VERBOSE_REMOTE);
    write(&g, "ci/unread.yml", VERBOSE_UNREAD);
    let argv = ["pin-toolkit", "--dry-run"];
    let dflt = run_group(&g, &argv, &[], example_tune(&f)).await;
    assert!(notes_of(&dflt.stderr).is_empty(), "{}", dflt.stderr);
    let go = ".gitlab-ci.yml:2  gitlab-ci:image  pinned  ";
    let pinned = dflt.stdout.lines().any(|l| l.starts_with(go));
    assert!(pinned, "GO_IMAGE pinned: {}", dflt.stdout);
    let verbose = run_group(&g, &[&argv[..], &["-v"]].concat(), &[], example_tune(&f)).await;
    let debug = run_group(
        &g,
        &[&argv[..], &["--debug"]].concat(),
        &[],
        example_tune(&f),
    )
    .await;
    let notes = notes_of(&verbose.stderr);
    let include =
        "include teama/shared-ci:ci/unread.yml is not read (no local copy; api-includes = false)";
    let artifacts = "$TAG is used for different artifacts: \
                     registry.example.com/teama-docker-dev-local/tools:$TAG (.gitlab-ci.yml:10), \
                     registry.example.com/teama-docker-dev-local/app:$TAG (.gitlab-ci.yml:18)";
    let undefined = "$DEV_MODEL_VERSION_IMAGE is not defined in the CI files \
                     (a settings, group, instance or run-time variable)";
    let want = [
        (
            ".gitlab-ci.yml:3",
            "APP_VERSION",
            "$APP_VERSION is also used at .gitlab-ci.yml:8 (script)",
        ),
        (".gitlab-ci.yml:4", "TAG", artifacts),
        (".gitlab-ci.yml:6", "DEV_MODEL_VERSION_IMAGE", undefined),
        (
            ".gitlab-ci.yml:20",
            "CI_COMMIT_TAG",
            "$CI_COMMIT_TAG is set at run time",
        ),
        ("remote.gitlab-ci.yml:7", "REG", include),
        ("remote.gitlab-ci.yml:7", "T", include),
    ]
    .map(|(at, name, reason)| format!("pin-toolkit: note: {at}: ${name} not resolved ({reason})"));
    assert_eq!(notes, want, "{}", verbose.stderr);
    assert!(!verbose.stderr.contains("$GO_IMAGE"), "{}", verbose.stderr);
    assert_eq!(notes_of(&debug.stderr), want);
    assert_eq!(verbose.stdout, dflt.stdout);
    let json = run_group(
        &g,
        &[&argv[..], &["--json"]].concat(),
        &[],
        example_tune(&f),
    )
    .await;
    let json_v = run_group(
        &g,
        &[&argv[..], &["--json", "-v"]].concat(),
        &[],
        example_tune(&f),
    )
    .await;
    assert_eq!(json.stdout, json_v.stdout);

    let xdg = repo("verbosity-s66-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\nverbosity = \"verbose\"\n",
    );
    let vars = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
    let global = run_group(&g, &argv, &vars, example_tune(&f)).await;
    assert_eq!(no_summary(&global.stderr), no_summary(&verbose.stderr));
    std::fs::remove_dir_all(g).unwrap();
    std::fs::remove_dir_all(xdg).unwrap();
}

/// S66 (row 86; the resolved name): with `ANYWAY_ALL`, `TAG` (two artifacts,
/// resolved anyway and pinned) gets no note at `-v`; the undefined `$UNDEF`
/// still does.
#[test]
fn s66_anyway_names_get_no_note() {
    let ci = "variables:\n  TAG: \"1.2.0\"\na:\n  image: reg.example.com/app:$TAG\nb:\n  image: reg.example.com/tool:$TAG\nc:\n  image: reg.example.com/x:$UNDEF\n";
    let files = [
        (".gitlab-ci.yml", ci.to_string()),
        (".pin-toolkit.toml", format!("version = 1\n{ANYWAY_ALL}")),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let (out, _) = run_pass_repo(&files, &["gitlab-ci", "-v"]);
    let notes = notes_of(&out.stderr);
    assert_eq!(notes.len(), 1, "{}", out.stderr);
    assert!(notes[0].contains(":8: $UNDEF not resolved ("), "{notes:?}");
    assert!(!out.stderr.contains("$TAG not resolved"), "{}", out.stderr);
}

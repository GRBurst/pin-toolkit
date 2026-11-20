//! M-O (PT-V5, PT-C13): the JSON rows carry `reason_class` on skipped and
//! unresolved rows only. The stdout, the rows' other keys and the exit code
//! of a run are not changed by the class (D217, D220).
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use common::*;
use serde_json::Value;
use support::{fakes, group, repo, run_group, run_tuned, write};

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
        (out.code, out.stderr.as_str()),
        (0, ""),
        "default: no notes"
    );
    let out = run_group(&g, &["pin-toolkit", "--dry-run", "-v"], &[], |_| {}).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, want), "-v");
    let xdg = repo("verbosity-project-notes-xdg");
    write(
        &xdg,
        "pin-toolkit/config.toml",
        "version = 1\nverbosity = \"verbose\"\n",
    );
    let vars = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
    let out = run_group(&g, &argv, &vars, |_| {}).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, want), "global verbose");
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

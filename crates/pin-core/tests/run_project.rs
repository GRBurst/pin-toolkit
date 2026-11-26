//! `run::run_project` over routes (V §5.4 steps 1, 8, 9; D284, D285, R4):
//! rows and errors come back in route order, a file error is recorded
//! under its plugin and the other files continue, a failed write replaces
//! the file's rows, follow-ups are collected once.

use std::path::{Path, PathBuf};

use pin_core::edit::{Splice, apply};
use pin_core::plugin::{
    Finding, KindSet, KindSpec, Plugin, PluginMeta, ScanError, Selection, Source,
};
use pin_core::report::{ErrorEntry, Notice, Status};
use pin_core::run::{Ctx, ResolverEnv, Route, RunOptions, run_project};

static KINDS: [KindSpec; 1] = [KindSpec { id: "x", help: "" }];

/// Every file yields `findings` (one target each), or `scan_error`.
struct Fake {
    id: &'static str,
    findings: Vec<Finding>,
    scan_error: Option<ScanError>,
}

impl PluginMeta for Fake {
    fn id(&self) -> &'static str {
        self.id
    }
    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }
}

impl Plugin for Fake {
    type Target = usize;

    fn scan(&self, _path: &Path, _text: &str, _on: &KindSet) -> Result<Vec<usize>, ScanError> {
        match &self.scan_error {
            Some(e) => Err(e.clone()),
            None => Ok((0..self.findings.len()).collect()),
        }
    }

    async fn resolve(&self, _ctx: &Ctx, _src: &Source<'_>, t: &usize) -> Finding {
        self.findings[*t].clone()
    }
}

const TEXT: &str = "image: abcdefgh\nnext: line\n";

fn pinned(follow_up: Option<&str>) -> Finding {
    Finding {
        line: 0,
        kind: "x",
        reference: "abcdefgh".into(),
        old: "abcdefgh".into(),
        new: Some("pinned".into()),
        status: Status::Pinned,
        reason: None,
        reason_class: None,
        edits: vec![Splice::replace(7, 15, "pinned")],
        follow_up: follow_up.map(String::from),
        notice: Notice::Plain,
    }
}

fn fake(id: &'static str, findings: Vec<Finding>) -> Fake {
    Fake {
        id,
        findings,
        scan_error: None,
    }
}

/// The run context from production constructors only (this target runs
/// without `test-support`): digest style, today's update defaults, no
/// rules, the default moved-tag guard (M-C.T30: no `Default` policies).
fn ctx() -> Ctx {
    use pin_core::moved::{
        DEFAULT_FLOATING, DEFAULT_GIT_EXACT, DEFAULT_IMAGE_EXACT, MovedPolicy, MovedSpec,
    };
    use pin_core::policy::{BaseSettings, OwnPathInputs, Policy, Style};
    use pin_core::run::{AgePolicy, ProjectSettings, Undated, UpdatePolicy};
    let update = UpdatePolicy {
        enabled: false,
        allow_major: false,
        min_age_days: 0,
        unknown_age: AgePolicy::Allow,
        releases: true,
        undated: Undated::Unknown,
    };
    let base = BaseSettings {
        style: Style::Digest,
        update,
    };
    let moved = MovedSpec {
        git_exact: DEFAULT_GIT_EXACT,
        image_exact: DEFAULT_IMAGE_EXACT,
        floating: DEFAULT_FLOATING,
        rules: Vec::new(),
        accept: false,
    };
    let s = ProjectSettings {
        policy: std::sync::Arc::new(Policy::new(base, Vec::new(), Default::default())),
        moved: MovedPolicy::compile(moved).expect("no rules"),
        hosts: Default::default(),
        own: OwnPathInputs::default(),
    };
    Ctx::for_run(s, 0, ResolverEnv::default())
}

fn opts() -> RunOptions {
    RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    }
}

/// A fresh `.tmp/run-project-{test}-{pid}/` with `files` (name, text).
fn scratch(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(format!(".tmp/run-project-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

fn route<'a>(p: &'a Fake, sel: &'a Selection, path: PathBuf, display: &str) -> Route<'a> {
    Route {
        plugin: p,
        sel,
        path,
        display: display.into(),
    }
}

fn files(report: &pin_core::report::Report) -> Vec<&str> {
    report.results.iter().map(|r| r.file.as_str()).collect()
}

/// §6.3 (run_routes.rs restated): a file that cannot be read is an error
/// entry under its plugin; the next file is still pinned and written.
#[tokio::test]
async fn project_continues_after_file_error() {
    let dir = scratch("continue", &[("b.yml", TEXT)]);
    let p = fake("fa", vec![pinned(None)]);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let a = dir.join("a.yml");
    let read_msg = std::fs::read_to_string(&a).unwrap_err().to_string();
    let routes = [
        route(&p, &sel, a, "a-display"),
        route(&p, &sel, dir.join("b.yml"), "b-display"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(report.results.len(), 1);
    assert_eq!(report.results[0].file, "b-display");
    assert_eq!(report.results[0].status, Status::Pinned);
    assert_eq!(
        std::fs::read_to_string(dir.join("b.yml")).unwrap(),
        apply(TEXT, &p.findings[0].edits)
    );
    assert_eq!(
        report.plugins["fa"].errors,
        [ErrorEntry {
            file: "a-display".into(),
            line: None,
            message: read_msg,
        }]
    );
    assert_eq!(report.plugins["fa"].summary.pinned, 1);
    assert_eq!(report.exit_code(false), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// §6.9: a parse error keeps its line; the message has no path; the file is
/// untouched.
#[tokio::test]
async fn project_parse_error_has_line() {
    let dir = scratch("parse", &[("a.yml", TEXT)]);
    let p = Fake {
        id: "fa",
        findings: vec![],
        scan_error: Some(ScanError {
            line: Some(3),
            msg: "invalid YAML: x".into(),
        }),
    };
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [route(&p, &sel, dir.join("a.yml"), "a-display")];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert!(report.results.is_empty());
    assert_eq!(
        report.plugins["fa"].errors,
        [ErrorEntry {
            file: "a-display".into(),
            line: Some(3),
            message: "invalid YAML: x".into(),
        }]
    );
    assert_eq!(std::fs::read_to_string(dir.join("a.yml")).unwrap(), TEXT);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Rows carry the route's display path (not the I/O path); a plugin with
/// routed files has an entry.
#[tokio::test]
async fn project_rows_use_display_path() {
    let dir = scratch("display", &[("x.yml", TEXT), ("y.yml", TEXT)]);
    let p = fake("fa", vec![pinned(None)]);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&p, &sel, dir.join("x.yml"), "shown/x.yml"),
        route(&p, &sel, dir.join("y.yml"), "../y.yml"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(files(&report), ["shown/x.yml", "../y.yml"]);
    assert_eq!(
        report
            .plugins
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["fa"]
    );
    assert_eq!(report.exit_code(false), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same follow-up from two files is reported once.
#[tokio::test]
async fn project_collects_follow_ups() {
    let dir = scratch("follow", &[("a.yml", TEXT), ("b.yml", TEXT)]);
    let p = fake(
        "fa",
        vec![pinned(Some("helm dependency update charts/app"))],
    );
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&p, &sel, dir.join("a.yml"), "a.yml"),
        route(&p, &sel, dir.join("b.yml"), "b.yml"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(report.results.len(), 2);
    assert_eq!(report.follow_ups, ["helm dependency update charts/app"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// P-order (§5.4 step 9): the plugin passes plan `fa:x, fa:z` then `fb:y`,
/// but the rows come back in route order.
#[tokio::test]
async fn project_rows_in_route_order() {
    let dir = scratch("order", &[("x", TEXT), ("y", TEXT), ("z", TEXT)]);
    let (fa, fb) = (
        fake("fa", vec![pinned(None)]),
        fake("fb", vec![pinned(None)]),
    );
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("x"), "x"),
        route(&fb, &sel, dir.join("y"), "y"),
        route(&fa, &sel, dir.join("z"), "z"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(files(&report), ["x", "y", "z"]);
    let plugins: Vec<_> = report.results.iter().map(|r| r.plugin).collect();
    assert_eq!(plugins, ["fa", "fb", "fa"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// R4: every file error is recorded under its own plugin, in route order
/// within the plugin, whichever pass it came from. fa fails to read x and
/// to parse z; fb fails to read y (the second pass).
#[tokio::test]
async fn project_errors_in_route_order() {
    let dir = scratch("errors", &[("z", TEXT)]);
    let fa = Fake {
        id: "fa",
        findings: vec![],
        scan_error: Some(ScanError {
            line: Some(2),
            msg: "invalid YAML: z".into(),
        }),
    };
    let fb = fake("fb", vec![pinned(None)]);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let read_msg = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .unwrap_err()
            .to_string()
    };
    let routes = [
        route(&fa, &sel, dir.join("x"), "x"),
        route(&fb, &sel, dir.join("y"), "y"),
        route(&fa, &sel, dir.join("z"), "z"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(
        report.plugins["fa"].errors,
        [
            ErrorEntry {
                file: "x".into(),
                line: None,
                message: read_msg("x"),
            },
            ErrorEntry {
                file: "z".into(),
                line: Some(2),
                message: "invalid YAML: z".into(),
            },
        ]
    );
    assert_eq!(
        report.plugins["fb"].errors,
        [ErrorEntry {
            file: "y".into(),
            line: None,
            message: read_msg("y"),
        }]
    );
    assert!(report.results.is_empty());
    assert_eq!(report.exit_code(false), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A failed write is a `Write` entry under the plugin and replaces the
/// file's rows; the other files of the pass keep theirs (as `run` does).
#[cfg(unix)]
#[tokio::test]
async fn project_write_error_replaces_rows() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("write", &[("x", TEXT), ("y", TEXT), ("z", TEXT)]);
    let y = dir.join("y");
    std::fs::set_permissions(&y, std::fs::Permissions::from_mode(0o444)).unwrap();
    let write_msg = match std::fs::OpenOptions::new().write(true).open(&y) {
        Ok(_) => return, // root writes through 0o444: nothing to test
        Err(e) => e.to_string(),
    };
    let p = fake("fa", vec![pinned(None)]);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&p, &sel, dir.join("x"), "x"),
        route(&p, &sel, y, "y"),
        route(&p, &sel, dir.join("z"), "z"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(files(&report), ["x", "z"]);
    assert_eq!(
        report.plugins["fa"].errors,
        [ErrorEntry {
            file: "y".into(),
            line: None,
            message: write_msg,
        }]
    );
    assert_eq!(report.plugins["fa"].summary.pinned, 2);
    let pinned_text = apply(TEXT, &p.findings[0].edits);
    assert_eq!(std::fs::read_to_string(dir.join("x")).unwrap(), pinned_text);
    assert_eq!(std::fs::read_to_string(dir.join("y")).unwrap(), TEXT);
    assert_eq!(std::fs::read_to_string(dir.join("z")).unwrap(), pinned_text);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn project_without_routes() {
    let report = run_project(&[], &ctx(), opts()).await;

    assert!(report.results.is_empty());
    assert!(report.plugins.is_empty());
    assert!(report.follow_ups.is_empty());
    assert!(report.ran.is_empty());
    assert_eq!(report.exit_code(false), 0);
}

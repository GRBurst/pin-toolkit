//! `run::run_project` over routes (V §5.4 steps 1, 8, 9; D284, D285, R4):
//! rows and errors come back in route order, a file error is recorded
//! under its plugin and the other files continue, a failed write replaces
//! the file's rows, follow-ups are collected once.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pin_core::edit::{Splice, apply};
use pin_core::plugin::{
    DynPlugin, Finding, KindSet, KindSpec, Plugin, PluginMeta, ScanError, Selection, Source,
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

fn route<'a>(p: &'a dyn DynPlugin, sel: &'a Selection, path: PathBuf, display: &str) -> Route<'a> {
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

/// Text-aware fake (§G.4): one target per line that starts with `{key}: `,
/// in (line, start) order. `resolve` logs `{id}:{display}` (and, with
/// `yields`, `done {id}:{display}` after one `yield_now`), then runs
/// `hook(display)`. A value that ends with `@pinned` is `ok`; any other
/// value is pinned by inserting `@pinned` at its end.
struct Lines {
    id: &'static str,
    key: &'static str,
    log: Log,
    yields: bool,
    hook: Option<Hook>,
}

type Log = Arc<Mutex<Vec<String>>>;
/// Called with the display path of each resolved file.
type Hook = Box<dyn Fn(&str)>;

fn lines(id: &'static str, key: &'static str, log: &Log) -> Lines {
    Lines {
        id,
        key,
        log: log.clone(),
        yields: false,
        hook: None,
    }
}

impl PluginMeta for Lines {
    fn id(&self) -> &'static str {
        self.id
    }
    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }
}

impl Plugin for Lines {
    /// (line, value start, value end).
    type Target = (usize, usize, usize);

    fn scan(
        &self,
        _path: &Path,
        text: &str,
        _on: &KindSet,
    ) -> Result<Vec<Self::Target>, ScanError> {
        let prefix = format!("{}: ", self.key);
        let mut at = 0;
        let mut targets = Vec::new();
        for (line, l) in text.split_inclusive('\n').enumerate() {
            if l.starts_with(&prefix) {
                targets.push((line, at + prefix.len(), at + l.trim_end_matches('\n').len()));
            }
            at += l.len();
        }
        Ok(targets)
    }

    async fn resolve(&self, _ctx: &Ctx, src: &Source<'_>, t: &Self::Target) -> Finding {
        let (line, start, end) = *t;
        let entry = format!("{}:{}", self.id, src.display);
        self.log.lock().unwrap().push(entry.clone());
        if let Some(hook) = &self.hook {
            hook(&src.display);
        }
        if self.yields {
            tokio::task::yield_now().await;
            self.log.lock().unwrap().push(format!("done {entry}"));
        }
        let value = &src.text[start..end];
        let ok = value.ends_with("@pinned");
        Finding {
            line,
            kind: "x",
            reference: value.into(),
            old: value.into(),
            new: (!ok).then(|| format!("{value}@pinned")),
            status: if ok { Status::Ok } else { Status::Pinned },
            reason: None,
            reason_class: None,
            edits: if ok {
                vec![]
            } else {
                vec![Splice::replace(end, end, "@pinned")]
            },
            follow_up: None,
            notice: Notice::Plain,
        }
    }
}

fn log() -> Log {
    Arc::default()
}

fn entries(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// §5.4 step 2: one pass per plugin in first-route order, so `[fa:x, fb:y,
/// fa:z]` resolves x, z, then y.
#[tokio::test]
async fn passes_group_by_plugin() {
    let dir = scratch(
        "passes",
        &[
            ("x", "image: a\n"),
            ("y", "image: b\n"),
            ("z", "image: c\n"),
        ],
    );
    let log = log();
    let (fa, fb) = (lines("fa", "image", &log), lines("fb", "image", &log));
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("x"), "x"),
        route(&fb, &sel, dir.join("y"), "y"),
        route(&fa, &sel, dir.join("z"), "z"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(entries(&log), ["fa:x", "fa:z", "fb:y"]);
    assert_eq!(files(&report), ["x", "y", "z"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// VD43: every routed file is read before any resolution. fa's resolve of x
/// overwrites y; fb still plans y's original text, and its edit lands on it.
#[tokio::test]
async fn reads_before_any_resolution() {
    let dir = scratch("reads", &[("x", "image: a\n"), ("y", "image: b\n")]);
    let log = log();
    let y = dir.join("y");
    let mut fa = lines("fa", "image", &log);
    fa.hook = Some(Box::new(move |display| {
        if display == "x" {
            std::fs::write(&y, "nothing\n").unwrap();
        }
    }));
    let fb = lines("fb", "image", &log);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("x"), "x"),
        route(&fb, &sel, dir.join("y"), "y"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(files(&report), ["x", "y"]);
    assert_eq!(report.results[1].status, Status::Pinned);
    assert_eq!(read(&dir, "y"), "image: b@pinned\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// §5.4 step 8: a pass plans all its files before it writes any. While fa
/// resolves z, x (planned earlier in the pass) is still the original on
/// disk.
#[tokio::test]
async fn writes_after_the_pass_plans() {
    let dir = scratch(
        "writes",
        &[
            ("x", "image: a\n"),
            ("y", "image: b\n"),
            ("z", "image: c\n"),
        ],
    );
    let log = log();
    let seen: Arc<Mutex<Vec<bool>>> = Arc::default();
    let (x, seen_in) = (dir.join("x"), seen.clone());
    let mut fa = lines("fa", "image", &log);
    fa.hook = Some(Box::new(move |display| {
        if display == "z" {
            let on_disk = std::fs::read_to_string(&x).unwrap();
            seen_in.lock().unwrap().push(on_disk == "image: a\n");
        }
    }));
    let fb = lines("fb", "image", &log);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("x"), "x"),
        route(&fb, &sel, dir.join("y"), "y"),
        route(&fa, &sel, dir.join("z"), "z"),
    ];
    run_project(&routes, &ctx(), opts()).await;

    assert_eq!(*seen.lock().unwrap(), [true]);
    assert_eq!(read(&dir, "x"), "image: a@pinned\n");
    assert_eq!(read(&dir, "z"), "image: c@pinned\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// D286: `--concurrency` bounds the resolutions of one file; the files of a
/// pass are planned one after the other. Two targets of one file overlap
/// (concurrency 2); the second file's first resolve enters only after the
/// first file's last one is done.
#[tokio::test]
async fn concurrency_stays_per_file() {
    let two = "image: a\nimage: b\n";
    let dir = scratch("concurrency", &[("p", two), ("q", two)]);
    let log = log();
    let mut fa = lines("fa", "image", &log);
    fa.yields = true;
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("p"), "p"),
        route(&fa, &sel, dir.join("q"), "q"),
    ];
    let o = RunOptions {
        concurrency: 2,
        ..opts()
    };
    run_project(&routes, &ctx(), o).await;

    let log = entries(&log);
    let at = |entry: &str| log.iter().position(|e| e == entry).unwrap();
    let last = |entry: &str| log.iter().rposition(|e| e == entry).unwrap();
    assert_eq!(log.len(), 8);
    assert!(
        last("fa:p") < at("done fa:p"),
        "p's targets overlap: {log:?}"
    );
    assert!(last("done fa:p") < at("fa:q"), "q waits for p: {log:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `link.yml` as a second name of `a.yml` (D291): an explicit symlink, or a
/// hard link.
#[cfg(unix)]
fn alias_of(dir: &Path, target: &str, hard: bool) {
    let link = dir.join("link.yml");
    if hard {
        std::fs::hard_link(dir.join(target), link).unwrap();
    } else {
        std::os::unix::fs::symlink(target, link).unwrap();
    }
}

/// `(plugin, file, status)` per row.
#[cfg(unix)]
fn row_states(report: &pin_core::report::Report) -> Vec<(&str, &str, Status)> {
    report
        .results
        .iter()
        .map(|r| (r.plugin, r.file.as_str(), r.status))
        .collect()
}

/// D291: one file under two names of one plugin. BASE reads the second name
/// after the first name's write, so it reports `ok`; the resolve log holds
/// both names.
#[cfg(unix)]
async fn alias_rows_match_base(test: &str, hard: bool) {
    let dir = scratch(test, &[("a.yml", "image: a\n")]);
    alias_of(&dir, "a.yml", hard);
    let log = log();
    let fa = lines("fa", "image", &log);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("a.yml"), "a.yml"),
        route(&fa, &sel, dir.join("link.yml"), "link.yml"),
    ];
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(
        row_states(&report),
        [
            ("fa", "a.yml", Status::Pinned),
            ("fa", "link.yml", Status::Ok)
        ]
    );
    assert_eq!(read(&dir, "a.yml"), "image: a@pinned\n");
    assert_eq!(entries(&log), ["fa:a.yml", "fa:link.yml"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn alias_symlink_rows_match_base() {
    alias_rows_match_base("alias-symlink", false).await;
}

#[cfg(unix)]
#[tokio::test]
async fn alias_hard_link_rows_match_base() {
    alias_rows_match_base("alias-hard", true).await;
}

/// D292: one file under two names of two plugins. Both plugins' pins land,
/// whether the pass order equals the route order (`[fa:x, fb:link]`) or not
/// (`[fa:w, fb:x, fa:link]`: fa plans `link` before fb plans `x`); each
/// plugin's rows are BASE's, since fa edits the `image` line and fb the
/// `chart` line.
#[cfg(unix)]
#[tokio::test]
async fn alias_cross_plugin_keeps_both_pins() {
    let both = "image: a\nchart: b\n";
    let sel: Selection = KindSet::defaults(&KINDS).into();
    for (test, order) in [("alias-cross-1", 1), ("alias-cross-2", 2)] {
        let dir = scratch(test, &[("x.yml", both), ("w.yml", "image: w\n")]);
        alias_of(&dir, "x.yml", false);
        let log = log();
        let (fa, fb) = (lines("fa", "image", &log), lines("fb", "chart", &log));
        let (x, w, link) = (dir.join("x.yml"), dir.join("w.yml"), dir.join("link.yml"));
        let (routes, want) = if order == 1 {
            (
                vec![
                    route(&fa, &sel, x, "x.yml"),
                    route(&fb, &sel, link, "link.yml"),
                ],
                vec![
                    ("fa", "x.yml", Status::Pinned),
                    ("fb", "link.yml", Status::Pinned),
                ],
            )
        } else {
            (
                vec![
                    route(&fa, &sel, w, "w.yml"),
                    route(&fb, &sel, x, "x.yml"),
                    route(&fa, &sel, link, "link.yml"),
                ],
                vec![
                    ("fa", "w.yml", Status::Pinned),
                    ("fb", "x.yml", Status::Pinned),
                    ("fa", "link.yml", Status::Pinned),
                ],
            )
        };
        let report = run_project(&routes, &ctx(), opts()).await;

        assert_eq!(row_states(&report), want, "{test}");
        assert_eq!(
            read(&dir, "x.yml"),
            "image: a@pinned\nchart: b@pinned\n",
            "{test}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// D291: a dry run writes nothing, so the second name plans on the same
/// bytes as the first (BASE re-read the unchanged file): both rows `pinned`.
#[cfg(unix)]
#[tokio::test]
async fn alias_dry_run_plans_on_disk_bytes() {
    let dir = scratch("alias-dry", &[("a.yml", "image: a\n")]);
    alias_of(&dir, "a.yml", false);
    let log = log();
    let fa = lines("fa", "image", &log);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = [
        route(&fa, &sel, dir.join("a.yml"), "a.yml"),
        route(&fa, &sel, dir.join("link.yml"), "link.yml"),
    ];
    let o = RunOptions {
        dry_run: true,
        ..opts()
    };
    let report = run_project(&routes, &ctx(), o).await;

    assert_eq!(
        row_states(&report),
        [
            ("fa", "a.yml", Status::Pinned),
            ("fa", "link.yml", Status::Pinned)
        ]
    );
    assert_eq!(read(&dir, "a.yml"), "image: a\n");
    let _ = std::fs::remove_dir_all(&dir);
}

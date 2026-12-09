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
    type Parsed = ();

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
        name: None,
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

/// A scratch directory, removed on drop, also when the test fails (N3).
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fresh `.tmp/run-project-{test}-{pid}/` with `files` (name, text).
fn scratch(test: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = PathBuf::from(format!(".tmp/run-project-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    Scratch(dir)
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

/// §6.3: a file that cannot be read is an error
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
}

/// T26 N4 (V1d2b.T34): the report holds its rows without spare capacity,
/// whatever the number of routes (a dense run file has ~1.4 M rows; a
/// doubling on the next file's rows kept ~370 MB unused).
#[tokio::test]
async fn project_rows_hold_no_spare_capacity() {
    let dir = scratch("capacity", &[("x", TEXT), ("y", TEXT), ("z", TEXT)]);
    let fa = fake("fa", vec![pinned(None)]);
    let sel: Selection = KindSet::defaults(&KINDS).into();
    let routes = ["x", "y", "z"].map(|f| route(&fa, &sel, dir.join(f), f));
    let report = run_project(&routes, &ctx(), opts()).await;

    assert_eq!(report.results.len(), 3);
    assert_eq!(report.results.capacity(), report.results.len());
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
/// in (line, start) order (`named`: one target, the line whose key is the
/// file's stem, so each name of an aliased file pins its own line). `resolve` logs `{id}:{display}` (and, with
/// `yields`, `done {id}:{display}` after one `yield_now`), then runs
/// `hook(display)`. A value that ends with `@pinned` is `ok`; any other
/// value is pinned by inserting `@pinned` at its end.
struct Lines {
    id: &'static str,
    key: &'static str,
    log: Log,
    named: bool,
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
        named: false,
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
    type Parsed = ();

    fn scan(&self, path: &Path, text: &str, _on: &KindSet) -> Result<Vec<Self::Target>, ScanError> {
        let key = match (self.named, path.file_stem().and_then(|s| s.to_str())) {
            (true, Some(stem)) => stem,
            _ => self.key,
        };
        let prefix = format!("{key}: ");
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
}

/// Over a table of route lists: `run_project` on the Unix identity equals
/// the path-only identity where no file has two names (L1); the corpora with
/// links keep their own asserts (D287: the legacy `run` that compared them
/// is deleted, D423).
#[cfg(feature = "test-support")]
mod oracle {
    use super::*;
    use pin_core::report::Report;
    use pin_core::run::run_project_path_identity;

    /// Which driver a comparison runs: `run_project` on the Unix identity, or
    /// `run_project` on the path-only identity (L1).
    #[derive(Clone, Copy)]
    enum Driver {
        Project,
        PathOnly,
    }

    /// One route list over a fresh twin of `files`. Plugin keys: `fa`, `fb`
    /// (the `Lines` fakes on `image` and `chart`), `fn` (`Lines`, one line
    /// per name), `p1` (pins), `up` (updates), `ov` (overlapping edits),
    /// `iv` (an invalid edit), `pe` (a parse error).
    #[cfg_attr(not(unix), allow(dead_code))]
    struct Case {
        name: &'static str,
        files: &'static [(&'static str, &'static [u8])],
        /// (name, target, hard link): a second name of a file (D291).
        links: &'static [(&'static str, &'static str, bool)],
        perms: &'static [(&'static str, u32)],
        /// (plugin key, file): the display path is the file's name.
        routes: &'static [(&'static str, &'static str)],
        /// A write error is expected: the case runs under {write} only, and
        /// not when the first read-only file is writable (root).
        write_error: bool,
        /// A corpus with links that no `alias_*` test holds: what it must
        /// produce (D287).
        want: Option<Want>,
    }

    /// Written: the rows `(plugin, file, status)` and the text of every
    /// name (the names are one file).
    #[cfg_attr(not(unix), allow(dead_code))]
    struct Want {
        rows: &'static [(&'static str, &'static str, Status)],
        text: &'static str,
    }

    fn case(
        name: &'static str,
        files: &'static [(&'static str, &'static [u8])],
        routes: &'static [(&'static str, &'static str)],
    ) -> Case {
        Case {
            name,
            files,
            links: &[],
            perms: &[],
            routes,
            write_error: false,
            want: None,
        }
    }

    fn updated() -> Finding {
        Finding {
            status: Status::Updated,
            new: Some("newer".into()),
            edits: vec![Splice::replace(7, 15, "newer")],
            ..pinned(None)
        }
    }

    fn plugin(key: &str, log: &Log) -> Box<dyn DynPlugin> {
        let edit = |line, start, end| Finding {
            line,
            edits: vec![Splice::replace(start, end, "zz")],
            ..pinned(None)
        };
        match key {
            "fa" => Box::new(lines("fa", "image", log)),
            "fb" => Box::new(lines("fb", "chart", log)),
            "fn" => Box::new(Lines {
                named: true,
                ..lines("fn", "image", log)
            }),
            "p1" => Box::new(fake("p1", vec![pinned(None)])),
            "up" => Box::new(fake("up", vec![updated()])),
            "ov" => Box::new(fake("ov", vec![edit(0, 7, 15), edit(1, 10, 12)])),
            "iv" => Box::new(fake("iv", vec![edit(0, 100, 200)])),
            "pe" => Box::new(Fake {
                id: "pe",
                findings: vec![],
                scan_error: Some(ScanError {
                    line: Some(2),
                    msg: "invalid YAML: x".into(),
                }),
            }),
            _ => unreachable!("plugin key {key}"),
        }
    }

    /// The bytes of every named file (`None`: unreadable or missing).
    type Bytes = Vec<Option<Vec<u8>>>;

    /// Builds the case in a fresh scratch dir, runs one driver over it and
    /// returns what it produced: the report, the files' bytes and the sorted
    /// resolve log.
    async fn drive(
        c: &Case,
        tag: &str,
        o: RunOptions,
        driver: Driver,
    ) -> (Report, Bytes, Vec<String>) {
        let dir = scratch(&format!("oracle-{}-{tag}", c.name), &[]);
        for (name, bytes) in c.files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (name, target, hard) in c.links {
                let (to, from) = (dir.join(name), dir.join(target));
                if *hard {
                    std::fs::hard_link(from, to).unwrap();
                } else {
                    std::os::unix::fs::symlink(target, to).unwrap();
                }
            }
            for (name, mode) in c.perms {
                let perms = std::fs::Permissions::from_mode(*mode);
                std::fs::set_permissions(dir.join(name), perms).unwrap();
            }
        }
        let log = log();
        let mut plugins: Vec<(&str, Box<dyn DynPlugin>)> = Vec::new();
        for (key, _) in c.routes {
            if !plugins.iter().any(|(k, _)| k == key) {
                plugins.push((key, plugin(key, &log)));
            }
        }
        let sel: Selection = KindSet::defaults(&KINDS).into();
        let routes: Vec<_> = c
            .routes
            .iter()
            .map(|(key, file)| {
                let (_, p) = plugins.iter().find(|(k, _)| k == key).unwrap();
                route(p.as_ref(), &sel, dir.join(file), file)
            })
            .collect();
        let report = match driver {
            Driver::Project => run_project(&routes, &ctx(), o).await,
            Driver::PathOnly => run_project_path_identity(&routes, &ctx(), o).await,
        };
        let names = c
            .files
            .iter()
            .map(|f| f.0)
            .chain(c.links.iter().map(|l| l.0));
        let bytes = names.map(|n| std::fs::read(dir.join(n)).ok()).collect();
        let mut seen = entries(&log);
        seen.sort();
        (report, bytes, seen)
    }

    const TWO: &[u8] = b"image: a\nchart: b\n";
    const TEXT_B: &[u8] = TEXT.as_bytes();

    fn cases() -> Vec<Case> {
        vec![
            case(
                "pinned-and-updated",
                &[("x", TEXT_B), ("y", TEXT_B), ("z", TEXT_B)],
                &[("p1", "x"), ("up", "y"), ("p1", "z")],
            ),
            case(
                "grouped",
                &[("x", TEXT_B), ("y", TEXT_B), ("z", TEXT_B)],
                &[("p1", "x"), ("p1", "z"), ("up", "y")],
            ),
            case(
                "read-error",
                &[("x", TEXT_B), ("bad", b"image: \xff\n")],
                &[("p1", "missing"), ("up", "bad"), ("p1", "x")],
            ),
            case(
                "parse-error",
                &[("x", TEXT_B), ("y", TEXT_B), ("z", TEXT_B)],
                &[("pe", "x"), ("p1", "y"), ("pe", "z")],
            ),
            case(
                "overlap",
                &[("x", TEXT_B), ("y", TEXT_B)],
                &[("ov", "x"), ("p1", "y")],
            ),
            case(
                "invalid-edit",
                &[("x", TEXT_B), ("y", TEXT_B)],
                &[("iv", "x"), ("up", "y")],
            ),
            case(
                "same-path-twice",
                &[("x", TEXT_B), ("y", TEXT_B)],
                &[("p1", "x"), ("up", "y"), ("up", "x")],
            ),
            case(
                "lines-interleaved",
                &[("x", TWO), ("y", TWO), ("z", TWO)],
                &[("fa", "x"), ("fb", "y"), ("fa", "z"), ("fb", "x")],
            ),
        ]
    }

    /// Unix: a write error, and one file under several names (D291, D292;
    /// the lists of T16a, the T17 review's L3 and §D.3).
    #[cfg(unix)]
    fn unix_cases() -> Vec<Case> {
        const A: &[(&str, &[u8])] = &[("a.yml", b"image: a\n")];
        const X: &[(&str, &[u8])] = &[("x.yml", TWO)];
        const SYM: &[(&str, &str, bool)] = &[("link.yml", "a.yml", false)];
        let alias = |name, links, routes| Case {
            links,
            ..case(name, A, routes)
        };
        vec![
            Case {
                perms: &[("ro", 0o444)],
                write_error: true,
                ..case(
                    "write-error",
                    &[("x", TEXT_B), ("ro", TEXT_B), ("z", TEXT_B)],
                    &[("p1", "x"), ("p1", "ro"), ("p1", "z")],
                )
            },
            alias("symlink", SYM, &[("fa", "a.yml"), ("fa", "link.yml")]),
            alias(
                "hard-link",
                &[("link.yml", "a.yml", true)],
                &[("fa", "a.yml"), ("fa", "link.yml")],
            ),
            Case {
                want: Some(Want {
                    rows: &[
                        ("fa", "link.yml", Status::Pinned),
                        ("fa", "a.yml", Status::Ok),
                    ],
                    text: "image: a@pinned\n",
                }),
                ..alias("link-first", SYM, &[("fa", "link.yml"), ("fa", "a.yml")])
            },
            Case {
                links: &[("link.yml", "x.yml", false)],
                ..case("cross-plugin", X, &[("fa", "x.yml"), ("fb", "link.yml")])
            },
            Case {
                links: &[("link.yml", "x.yml", false)],
                files: &[("w.yml", b"image: w\n"), ("x.yml", TWO)],
                ..case(
                    "cross-plugin-pass-order",
                    X,
                    &[("fa", "w.yml"), ("fb", "x.yml"), ("fa", "link.yml")],
                )
            },
            // Round k >= 2 (T17 review L3): three names of one file.
            Case {
                want: Some(Want {
                    rows: &[
                        ("fa", "a.yml", Status::Pinned),
                        ("fa", "l1.yml", Status::Ok),
                        ("fa", "l2.yml", Status::Ok),
                    ],
                    text: "image: a@pinned\n",
                }),
                ..alias(
                    "three-names",
                    &[("l1.yml", "a.yml", false), ("l2.yml", "a.yml", true)],
                    &[("fa", "a.yml"), ("fa", "l1.yml"), ("fa", "l2.yml")],
                )
            },
            // Each name pins its own line: a name that planned on stale
            // bytes would erase an earlier name's pin.
            Case {
                files: &[("a.yml", b"a: 1\nl1: 2\nl2: 3\n")],
                links: &[("l1.yml", "a.yml", false), ("l2.yml", "a.yml", true)],
                want: Some(Want {
                    rows: &[
                        ("fn", "a.yml", Status::Pinned),
                        ("fn", "l1.yml", Status::Pinned),
                        ("fn", "l2.yml", Status::Pinned),
                    ],
                    text: "a: 1@pinned\nl1: 2@pinned\nl2: 3@pinned\n",
                }),
                ..case(
                    "three-names-own-lines",
                    A,
                    &[("fn", "a.yml"), ("fn", "l1.yml"), ("fn", "l2.yml")],
                )
            },
            // §D.3: a symlink and a hard link of one file, two plugins.
            Case {
                links: &[("l.yml", "a.yml", false), ("m.yml", "a.yml", true)],
                files: &[("a.yml", TWO)],
                want: Some(Want {
                    rows: &[
                        ("fa", "a.yml", Status::Pinned),
                        ("fa", "l.yml", Status::Ok),
                        ("fb", "m.yml", Status::Pinned),
                    ],
                    text: "image: a@pinned\nchart: b@pinned\n",
                }),
                ..case(
                    "d3",
                    A,
                    &[("fa", "a.yml"), ("fa", "l.yml"), ("fb", "m.yml")],
                )
            },
            // A shared read error: one unreadable file under two plugins.
            Case {
                perms: &[("a.yml", 0o000)],
                ..alias(
                    "shared-read-error",
                    SYM,
                    &[("fa", "a.yml"), ("fb", "link.yml")],
                )
            },
        ]
    }

    fn show(bytes: &Bytes) -> String {
        let text =
            |b: &Option<Vec<u8>>| b.as_ref().map(|b| String::from_utf8_lossy(b).into_owned());
        format!("{:?}", bytes.iter().map(text).collect::<Vec<_>>())
    }

    /// L1: where a corpus has no links, `run_project` on the path-only
    /// identity equals `run_project` on the Unix identity. (The legacy `run`
    /// that every corpus was once compared with is gone, D287/D423: a case's
    /// own results are asserted by the named tests above; a corpus with links
    /// has no path-only twin, see [`project_alias_corpora_keep_their_asserts`].)
    #[tokio::test]
    async fn project_matches_path_only_identity() {
        let mut all = cases();
        #[cfg(unix)]
        all.extend(unix_cases());
        all.retain(|c| c.links.is_empty());
        let (mut compared, mut failures) = (0, Vec::new());
        for c in &all {
            if c.write_error && !read_only_holds(c) {
                continue; // root writes through 0o444: nothing to compare
            }
            let modes = [(false, false), (true, false), (false, true)];
            for (dry_run, check) in modes.into_iter().take(if c.write_error { 1 } else { 3 }) {
                let o = RunOptions {
                    dry_run,
                    check,
                    ..opts()
                };
                let project = drive(c, "project", o, Driver::Project).await;
                let path_only = drive(c, "path-only", o, Driver::PathOnly).await;
                let label = format!("{} (dry_run {dry_run}, check {check})", c.name);
                let mut differ = |what: &str, path_only: String, project: String| {
                    if path_only != project {
                        failures.push(format!(
                            "{what}: {label}\n  path-only: {path_only}\n  project:   {project}"
                        ));
                    }
                };
                let (a, b) = (format!("{:?}", path_only.0), format!("{:?}", project.0));
                differ("report", a, b);
                differ("bytes", show(&path_only.1), show(&project.1));
                differ("resolve log", path_only.2.join(","), project.2.join(","));
                compared += 1;
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert!(compared >= 3 * (all.len() - 1), "{compared} comparisons");
    }

    /// D287: the legacy `run` was also the oracle of the corpora with links
    /// (a second name of a file plans on the bytes the first name wrote). A
    /// path-only run cannot stand in (it treats the names as two files), so
    /// each of these corpora keeps its own asserts: `symlink`, `hard-link`,
    /// `cross-plugin` and `cross-plugin-pass-order` in `alias_*` above, the
    /// others here. Written: the rows and the bytes of every name; dry run:
    /// every name plans on the disk bytes (all `pinned`, nothing written).
    #[cfg(unix)]
    #[tokio::test]
    async fn project_alias_corpora_keep_their_asserts() {
        let all = unix_cases();
        let wanted: Vec<_> = all.iter().filter(|c| c.want.is_some()).collect();
        let names: Vec<_> = wanted.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            ["link-first", "three-names", "three-names-own-lines", "d3"]
        );
        for c in wanted {
            let want = c.want.as_ref().unwrap();
            let (report, bytes, _) = drive(c, "alias-write", opts(), Driver::Project).await;
            assert_eq!(row_states(&report), want.rows, "{}: rows", c.name);
            let text = Some(want.text.as_bytes().to_vec());
            assert!(
                bytes.iter().all(|b| *b == text),
                "{}: {}",
                c.name,
                show(&bytes)
            );

            let dry = RunOptions {
                dry_run: true,
                ..opts()
            };
            let (report, bytes, _) = drive(c, "alias-dry", dry, Driver::Project).await;
            let rows = row_states(&report);
            assert!(
                rows.iter().all(|r| r.2 == Status::Pinned),
                "{}: {rows:?}",
                c.name
            );
            assert_eq!(rows.len(), want.rows.len(), "{}: dry rows", c.name);
            let before = Some(c.files[0].1.to_vec());
            assert!(bytes.iter().all(|b| *b == before), "{}: dry bytes", c.name);
        }
    }

    /// D287: one unreadable file under two names of two plugins: each
    /// plugin's error names its own route, no row, nothing resolved.
    #[cfg(unix)]
    #[tokio::test]
    async fn project_shared_read_error_names_each_route() {
        let all = unix_cases();
        let c = all.iter().find(|c| c.name == "shared-read-error").unwrap();
        let probe = scratch("oracle-shared-read-probe", &[("p", "")]);
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o000);
            std::fs::set_permissions(probe.join("p"), perms).unwrap();
        }
        if std::fs::read(probe.join("p")).is_ok() {
            return; // root reads through 0o000: no read error to see
        }
        let (report, _, log) = drive(c, "shared-read", opts(), Driver::Project).await;
        let errors: Vec<_> = report
            .plugins
            .iter()
            .map(|(id, p)| {
                (
                    id.as_str(),
                    p.errors.iter().map(|e| e.file.as_str()).collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(errors, [("fa", vec!["a.yml"]), ("fb", vec!["link.yml"])]);
        assert!(report.results.is_empty(), "{:?}", report.results);
        assert!(log.is_empty(), "nothing resolved: {log:?}");
    }

    /// Whether the case's first read-only file really refuses a write.
    fn read_only_holds(c: &Case) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = scratch(&format!("oracle-{}-probe", c.name), &[]);
            let (name, mode) = c.perms[0];
            std::fs::write(dir.join(name), "").unwrap();
            let perms = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(dir.join(name), perms).unwrap();
            let refused = std::fs::OpenOptions::new()
                .write(true)
                .open(dir.join(name))
                .is_err();
            return refused;
        }
        #[allow(unreachable_code)]
        false
    }
}

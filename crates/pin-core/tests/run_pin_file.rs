//! `run::pin_file` with a fake plugin (M5c C6): bounded join, row order,
//! overlap rule, write rules and per-file errors.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pin_core::edit::{Splice, apply};
use pin_core::plugin::{
    Finding, ImagePaths, KindSet, KindSpec, Plugin, PluginMeta, RefPatterns, ScanError, Selection,
    Source,
};
use pin_core::report::{Notice, ReasonClass, Status};
use pin_core::run::{Ctx, FileError, ResolverEnv, RunOptions, pin_file};

static KINDS: [KindSpec; 1] = [KindSpec { id: "x", help: "" }];

struct Fake {
    findings: Vec<Finding>,
    scan_error: Option<ScanError>,
    in_flight: Cell<usize>,
    max_in_flight: Cell<usize>,
    resolved: Cell<usize>,
}

impl Fake {
    fn new(findings: Vec<Finding>) -> Self {
        Self {
            findings,
            scan_error: None,
            in_flight: Cell::new(0),
            max_in_flight: Cell::new(0),
            resolved: Cell::new(0),
        }
    }
}

impl PluginMeta for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }
    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }
}

impl Plugin for Fake {
    type Target = usize;
    type Parsed = ();

    fn scan(&self, _path: &Path, _text: &str, on: &KindSet) -> Result<Vec<usize>, ScanError> {
        if let Some(e) = &self.scan_error {
            return Err(e.clone());
        }
        Ok((0..self.findings.len())
            .filter(|_| on.contains("x"))
            .collect())
    }

    fn ignore_key(&self, t: &usize) -> Option<String> {
        Some(format!("r{t}"))
    }

    async fn resolve(&self, _ctx: &Ctx, _src: &Source<'_>, t: &usize) -> Finding {
        self.resolved.set(self.resolved.get() + 1);
        self.in_flight.set(self.in_flight.get() + 1);
        self.max_in_flight
            .set(self.max_in_flight.get().max(self.in_flight.get()));
        for _ in 0..3 {
            tokio::task::yield_now().await;
        }
        self.in_flight.set(self.in_flight.get() - 1);
        self.findings[*t].clone()
    }
}

/// M2: a plugin that overrides `scan_selected` and records the image paths
/// it was handed. Its `scan` finds nothing, so a plan that skips the
/// override yields no rows.
struct Spy {
    seen: std::cell::RefCell<Option<ImagePaths>>,
}

impl PluginMeta for Spy {
    fn id(&self) -> &'static str {
        "spy"
    }
    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }
}

impl Plugin for Spy {
    type Target = usize;
    type Parsed = ();

    fn scan(&self, _path: &Path, _text: &str, _on: &KindSet) -> Result<Vec<usize>, ScanError> {
        Ok(vec![])
    }

    fn scan_selected(
        &self,
        _path: &Path,
        _text: &str,
        sel: &Selection,
    ) -> Result<Vec<usize>, ScanError> {
        *self.seen.borrow_mut() = Some(sel.image_paths.clone());
        Ok(vec![0])
    }

    async fn resolve(&self, _ctx: &Ctx, _src: &Source<'_>, _t: &usize) -> Finding {
        finding(0, Status::Ok, vec![])
    }
}

fn finding(line: usize, status: Status, edits: Vec<Splice>) -> Finding {
    Finding {
        line,
        kind: "x",
        reference: format!("ref{line}"),
        old: "old".into(),
        new: (!edits.is_empty()).then(|| "new".to_string()),
        status,
        reason: None,
        reason_class: matches!(status, Status::Skipped | Status::Unresolved)
            .then_some(ReasonClass::Policy),
        edits,
        follow_up: None,
        notice: Notice::Plain,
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

fn opts(concurrency: usize) -> RunOptions {
    RunOptions {
        dry_run: false,
        check: false,
        concurrency,
    }
}

fn on() -> Selection {
    KindSet::defaults(&KINDS).into()
}

/// Write `text` to `.tmp/run-pin-file-{test}-{pid}/f.yml` (fresh dir).
fn scratch(test: &str, text: &str) -> PathBuf {
    let dir = PathBuf::from(format!(".tmp/run-pin-file-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("f.yml");
    std::fs::write(&p, text).unwrap();
    p
}

fn cleanup(p: &Path) {
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

const TEXT: &str = "image: abcdefgh\nnext: line\n";

#[tokio::test]
async fn rows_sorted_one_based_with_plugin_and_kind() {
    let p = scratch("rows", TEXT);
    let fake = Fake::new(vec![
        finding(3, Status::Ok, vec![]),
        finding(0, Status::Ok, vec![]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(rows.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 4]);
    assert_eq!(rows[0].reference, "ref0");
    assert!(rows.iter().all(|r| r.plugin == "fake" && r.kind == "x"));
    assert!(rows.iter().all(|r| r.file == p.display().to_string()));
    cleanup(&p);
}

#[tokio::test]
async fn writes_only_when_edits() {
    let p = scratch("writes", TEXT);
    let stamp = UNIX_EPOCH + Duration::from_secs(1000);
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    let mtime = |p: &Path| -> SystemTime { std::fs::metadata(p).unwrap().modified().unwrap() };

    let none = Fake::new(vec![finding(0, Status::Ok, vec![])]);
    pin_file(&none, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), TEXT);
    assert_eq!(mtime(&p), stamp);

    let edits = vec![Splice::replace(7, 15, "pinned")];
    let one = Fake::new(vec![finding(0, Status::Pinned, edits.clone())]);
    pin_file(&one, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), apply(TEXT, &edits));
    cleanup(&p);
}

#[tokio::test]
async fn dry_run_and_check_never_write() {
    for (dry_run, check) in [(true, false), (false, true)] {
        let p = scratch(&format!("nowrite-{dry_run}"), TEXT);
        let fake = Fake::new(vec![finding(
            0,
            Status::Pinned,
            vec![Splice::replace(7, 15, "pinned")],
        )]);
        let o = RunOptions {
            dry_run,
            check,
            concurrency: 4,
        };
        let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &o)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            TEXT,
            "dry_run={dry_run} check={check}"
        );
        assert_eq!(rows[0].status, Status::Pinned);
        cleanup(&p);
    }
}

/// H2 (D234): the rows carry the display path the caller gives, not the
/// path that was read.
#[tokio::test]
async fn pin_file_rows_use_display() {
    let p = scratch("display", TEXT);
    let fake = Fake::new(vec![
        finding(0, Status::Pinned, vec![Splice::replace(7, 15, "pinned")]),
        finding(1, Status::Ok, vec![]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, "x.yml", &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.file == "x.yml"), "{rows:?}");
    cleanup(&p);
}

#[tokio::test]
async fn partial_write_keeps_other_edits() {
    let p = scratch("partial", TEXT);
    let mut bad = finding(1, Status::Unresolved, vec![]);
    bad.reason = Some("not found".into());
    let edits = vec![Splice::replace(7, 15, "pinned")];
    let fake = Fake::new(vec![finding(0, Status::Pinned, edits.clone()), bad]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), apply(TEXT, &edits));
    assert_eq!(rows[1].status, Status::Unresolved);
    cleanup(&p);
}

#[tokio::test]
async fn overlapping_edits_mark_both_unresolved() {
    let p = scratch("overlap", TEXT);
    let fake = Fake::new(vec![
        finding(0, Status::Pinned, vec![Splice::replace(5, 10, "aaaaa")]),
        finding(0, Status::Pinned, vec![Splice::replace(8, 12, "bbbb")]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    for r in &rows {
        assert_eq!(r.status, Status::Unresolved);
        assert_eq!(r.reason.as_deref(), Some("internal: overlapping edits"));
        assert_eq!(r.new, None);
    }
    assert_eq!(std::fs::read_to_string(&p).unwrap(), TEXT);
    cleanup(&p);

    // An insertion at the end of a replacement is adjacent, not overlapping.
    let p = scratch("adjacent", TEXT);
    let edits = vec![Splice::replace(5, 10, "aaaaa"), Splice::insert(10, "  # c")];
    let fake = Fake::new(vec![
        finding(0, Status::Pinned, vec![edits[0].clone()]),
        finding(0, Status::Pinned, vec![edits[1].clone()]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert!(rows.iter().all(|r| r.status == Status::Pinned));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), apply(TEXT, &edits));
    cleanup(&p);
}

/// VD56: the internal overlap rows carry the `error` class.
#[tokio::test]
async fn internal_rows_are_error_class() {
    let p = scratch("overlap-class", TEXT);
    let fake = Fake::new(vec![
        finding(0, Status::Pinned, vec![Splice::replace(5, 10, "aaaaa")]),
        finding(0, Status::Pinned, vec![Splice::replace(8, 12, "bbbb")]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    for r in &rows {
        assert_eq!(r.status, Status::Unresolved);
        assert_eq!(r.reason_class, Some(ReasonClass::Error));
    }
    cleanup(&p);
}

/// Mid review N1 (D238): the `reason_class` invariant is checked before the
/// file is written, so a plugin that skips without a class panics (debug
/// builds) while the file is still as it was, its other edits unwritten.
#[cfg(debug_assertions)]
#[test]
fn classless_skip_panics_before_the_write() {
    let p = scratch("classless", TEXT);
    let edits = vec![Splice::replace(7, 15, "pinned")];
    let mut bad = finding(1, Status::Skipped, vec![]);
    bad.reason_class = None;
    let fake = Fake::new(vec![finding(0, Status::Pinned, edits), bad]);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let run = || rt.block_on(pin_file(&fake, &ctx(), &p, "f.yml", &on(), &opts(4)));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    assert!(result.is_err(), "the invariant did not fire");
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        TEXT,
        "nothing written"
    );
    cleanup(&p);
}

/// M5d review-1 L6: an overlapping finding loses its follow-up with its
/// edits (nothing was written for it to follow up).
#[tokio::test]
async fn overlap_drops_follow_up() {
    let p = scratch("overlap-follow-up", TEXT);
    let mut a = finding(0, Status::Pinned, vec![Splice::replace(5, 10, "aaaaa")]);
    a.follow_up = Some("helm dependency update".into());
    let b = finding(0, Status::Pinned, vec![Splice::replace(8, 12, "bbbb")]);
    let rows = pin_file(
        &Fake::new(vec![a, b]),
        &ctx(),
        &p,
        &p.display().to_string(),
        &on(),
        &opts(4),
    )
    .await
    .unwrap();
    for r in &rows {
        assert_eq!(r.status, Status::Unresolved);
        assert_eq!(r.follow_up, None);
    }
    cleanup(&p);
}

/// M4b-3: the finding's notice reaches the row; an overlap row's internal
/// reason is plain again (never hidden as quiet).
#[tokio::test]
async fn pin_file_keeps_notice() {
    let p = scratch("notice", TEXT);
    let mut warn = finding(0, Status::Pinned, vec![Splice::replace(7, 15, "pinned00")]);
    warn.reason = Some("tag moved: x".into());
    warn.notice = Notice::Warn;
    let mut quiet = finding(1, Status::Ok, vec![]);
    quiet.reason = Some("tag moved: y".into());
    quiet.notice = Notice::Quiet;
    let rows = pin_file(
        &Fake::new(vec![warn, quiet]),
        &ctx(),
        &p,
        &p.display().to_string(),
        &on(),
        &opts(4),
    )
    .await
    .unwrap();
    assert_eq!(rows[0].notice, Notice::Warn);
    assert_eq!(rows[1].notice, Notice::Quiet);
    cleanup(&p);

    let p = scratch("notice-overlap", TEXT);
    let mut a = finding(0, Status::Pinned, vec![Splice::replace(5, 10, "aaaaa")]);
    a.notice = Notice::Quiet;
    let b = finding(0, Status::Pinned, vec![Splice::replace(8, 12, "bbbb")]);
    let rows = pin_file(
        &Fake::new(vec![a, b]),
        &ctx(),
        &p,
        &p.display().to_string(),
        &on(),
        &opts(4),
    )
    .await
    .unwrap();
    assert!(rows.iter().all(|r| r.notice == Notice::Plain), "{rows:?}");
    cleanup(&p);
}

#[tokio::test]
async fn read_error_is_file_error_with_path() {
    let p = PathBuf::from(format!(
        ".tmp/run-pin-file-missing-{}/absent.yml",
        std::process::id()
    ));
    let fake = Fake::new(vec![]);
    let err = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap_err();
    let path = p.display().to_string();
    assert!(
        matches!(&err, FileError::Read { path: ep, .. } if *ep == path),
        "{err:?}"
    );
    assert!(err.to_string().starts_with(&path), "{err}");
}

#[tokio::test]
async fn plan_bounds_concurrency() {
    let p = scratch("bound", TEXT);
    let fake = Fake::new((0..5).map(|_| finding(0, Status::Ok, vec![])).collect());
    pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(2))
        .await
        .unwrap();
    assert_eq!(fake.max_in_flight.get(), 2);
    cleanup(&p);
}

#[tokio::test]
async fn plan_concurrency_zero_is_one() {
    let p = scratch("zero", TEXT);
    let fake = Fake::new((0..3).map(|_| finding(0, Status::Ok, vec![])).collect());
    pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(0))
        .await
        .unwrap();
    assert_eq!(fake.max_in_flight.get(), 1);
    cleanup(&p);
}

#[tokio::test]
async fn scan_error_is_file_error_and_no_write() {
    let p = scratch("scanerr", TEXT);
    let mut fake = Fake::new(vec![finding(
        0,
        Status::Pinned,
        vec![Splice::replace(7, 15, "pinned")],
    )]);
    fake.scan_error = Some(ScanError {
        line: Some(3),
        msg: "bad yaml".into(),
    });
    let err = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap_err();
    let path = p.display().to_string();
    assert_eq!(
        err,
        FileError::Parse {
            path: path.clone(),
            line: Some(3),
            msg: "bad yaml".into()
        }
    );
    assert_eq!(err.to_string(), format!("{path}:3: bad yaml"));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), TEXT);
    assert_eq!(fake.max_in_flight.get(), 0);
    cleanup(&p);
}

/// Review L1 (Y-D12): the combined trailing comment lists originals in byte
/// order of their replacements, whatever order the plugin found them in;
/// rows keep finding order.
#[tokio::test]
async fn combined_comment_in_byte_order() {
    let text = "k: [p, q]\n";
    let p = scratch("comment-order", text);
    let named = |name: &str, edits: Vec<Splice>| {
        let mut f = finding(0, Status::Pinned, edits);
        f.reference = name.into();
        f.old = name.into();
        f
    };
    let fake = Fake::new(vec![
        named(
            "q",
            vec![Splice::replace(7, 8, "Q"), Splice::insert(9, "  # q")],
        ),
        named(
            "p",
            vec![Splice::replace(4, 5, "P"), Splice::insert(9, "  # p")],
        ),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "k: [P, Q]  # p, q\n");
    assert_eq!(rows[0].reference, "q");
    assert_eq!(rows[1].reference, "p");
    cleanup(&p);
}

/// Review L7: an insertion strictly inside another finding's replacement is
/// an overlap (either finding order); both become `unresolved`, nothing is
/// written.
#[tokio::test]
async fn insertion_inside_other_replacement_marks_both_unresolved() {
    let text = "abcdefghij\n";
    let replace = Splice::replace(2, 6, "X");
    let insert = Splice::insert(4, "  # y");
    for (n, order) in [[&replace, &insert], [&insert, &replace]]
        .into_iter()
        .enumerate()
    {
        let p = scratch(&format!("insert-inside-{n}"), text);
        let fake = Fake::new(
            order
                .into_iter()
                .map(|s| finding(0, Status::Pinned, vec![s.clone()]))
                .collect(),
        );
        let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
            .await
            .unwrap();
        for r in &rows {
            assert_eq!(r.status, Status::Unresolved, "order {n}");
            assert_eq!(r.reason.as_deref(), Some("internal: overlapping edits"));
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        cleanup(&p);
    }
}

/// Review L7: findings that overlap each other are marked, an independent
/// finding next to them is still written.
#[tokio::test]
async fn independent_finding_written_next_to_overlap() {
    let text = "abcdefghij\n";
    let p = scratch("independent", text);
    let fake = Fake::new(vec![
        finding(0, Status::Pinned, vec![Splice::replace(0, 3, "A")]),
        finding(0, Status::Pinned, vec![Splice::replace(2, 5, "B")]),
        finding(0, Status::Pinned, vec![Splice::replace(7, 9, "C")]),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    let statuses: Vec<_> = rows.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [Status::Unresolved, Status::Unresolved, Status::Pinned]
    );
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "abcdefgCj\n");
    cleanup(&p);
}

/// Review L2: only edits of `pinned`/`updated` findings are written; a
/// stray edit on a skipped finding is dropped and cannot mark a real pin
/// as overlapping (the stray edit `8..10` lies inside the pin `7..15`,
/// M5d review-1 L1).
#[tokio::test]
async fn non_pinned_edits_are_not_written() {
    let p = scratch("non-pinned", TEXT);
    let pin = vec![Splice::replace(7, 15, "pinned")];
    let fake = Fake::new(vec![
        finding(0, Status::Skipped, vec![Splice::replace(8, 10, "Z")]),
        finding(1, Status::Pinned, pin.clone()),
    ]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), apply(TEXT, &pin));
    assert_eq!(rows[0].status, Status::Skipped);
    assert_eq!(rows[0].old, "old");
    assert_eq!(rows[1].status, Status::Pinned);
    cleanup(&p);
}

/// §7.1 `ignore` (T-D17, P-ignore): a target whose key matches a pattern
/// has no row and is never resolved; the other rows are unchanged.
#[tokio::test]
async fn ignored_targets_have_no_row_and_no_resolve() {
    let p = scratch("ignore", TEXT);
    let findings = vec![
        finding(0, Status::Ok, vec![]),
        finding(1, Status::Ok, vec![]),
        finding(2, Status::Ok, vec![]),
    ];
    let all = Fake::new(findings.clone());
    let want: Vec<_> = pin_file(&all, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.reference != "ref1")
        .collect();

    let fake = Fake::new(findings);
    let sel = Selection {
        kinds: KindSet::defaults(&KINDS),
        ignore: RefPatterns::new(["r1".to_string()]),
        image_paths: ImagePaths::default(),
        tag_digest: true,
        strict: true,
        aliases: Default::default(),
    };
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &sel, &opts(4))
        .await
        .unwrap();
    assert_eq!(rows, want);
    assert_eq!(rows.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 3]);
    assert_eq!(fake.resolved.get(), 3 - 1);
    cleanup(&p);
}

/// M2: `plan` hands the whole Selection to `scan_selected`; a plugin that
/// does not override it still gets the kinds through `scan`.
#[tokio::test]
async fn plan_passes_selection_to_scan_selected() {
    use pin_core::plugin::DynPlugin;
    let p = scratch("scansel", TEXT);
    let paths = ImagePaths::parse_all(["spec.inputs.image.default"]).unwrap();
    let sel = Selection {
        kinds: KindSet::defaults(&KINDS),
        ignore: RefPatterns::default(),
        image_paths: paths.clone(),
        tag_digest: true,
        strict: true,
        aliases: Default::default(),
    };
    let spy = Spy {
        seen: std::cell::RefCell::new(None),
    };
    let rows = spy.plan(&ctx(), &p, TEXT, &sel, 1).await.unwrap();
    assert_eq!(rows.len(), 1, "scan_selected's target is planned");
    assert_eq!(*spy.seen.borrow(), Some(paths));

    let fake = Fake::new(vec![finding(0, Status::Ok, vec![])]);
    let off = Selection {
        kinds: KindSet::default(),
        ignore: RefPatterns::default(),
        image_paths: ImagePaths::default(),
        tag_digest: true,
        strict: true,
        aliases: Default::default(),
    };
    assert!(
        fake.plan(&ctx(), &p, TEXT, &off, 1)
            .await
            .unwrap()
            .is_empty()
    );
    cleanup(&p);
}

const INVALID: &str = "internal: invalid edit";
const OVERLAP: &str = "internal: overlapping edits";

/// A pinned finding on `line` with `edits`, a follow-up and a warn notice:
/// what a rejected finding must lose.
fn loaded_finding(line: usize, edits: Vec<Splice>) -> Finding {
    let mut f = finding(line, Status::Pinned, edits);
    f.follow_up = Some("helm dependency update".into());
    f.notice = Notice::Warn;
    f
}

fn assert_rejected(r: &pin_core::report::Row, reason: &str, what: &str) {
    assert_eq!(r.status, Status::Unresolved, "{what}");
    assert_eq!(r.reason.as_deref(), Some(reason), "{what}");
    assert_eq!(r.new, None, "{what}");
    assert_eq!(r.follow_up, None, "{what}");
    assert_eq!(r.notice, Notice::Plain, "{what}");
}

/// §14.1 "Before M8", D147: a finding whose own splice is out of bounds,
/// reversed or off a char boundary is `unresolved`, never applied (no panic
/// in `apply`, in debug or release); the file stays as it was.
#[tokio::test]
async fn invalid_edit_bounds_unresolved() {
    let text = "äb: cdef\nnext: line\n"; // `ä` is bytes 0..2
    let len = text.len();
    let rows = [
        ("start > end", Splice::replace(6, 3, "x")),
        ("end = len + 1", Splice::replace(4, len + 1, "x")),
        ("start past len", Splice::insert(len + 5, "x")),
        ("start inside a char", Splice::replace(1, 4, "x")),
        ("end inside a char", Splice::replace(0, 1, "x")),
    ];
    for (n, (what, edit)) in rows.into_iter().enumerate() {
        let p = scratch(&format!("invalid-{n}"), text);
        let fake = Fake::new(vec![loaded_finding(0, vec![edit])]);
        let out = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
            .await
            .unwrap();
        assert_eq!(out.len(), 1, "{what}");
        assert_rejected(&out[0], INVALID, what);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "{what}");
        cleanup(&p);
    }
}

/// D147: two of a finding's OWN splices that overlap are rejected like two
/// findings' (the same reason).
#[tokio::test]
async fn self_overlap_unresolved() {
    let p = scratch("self-overlap", TEXT);
    let fake = Fake::new(vec![loaded_finding(
        0,
        vec![Splice::replace(0, 4, "aaaa"), Splice::replace(2, 6, "bbbb")],
    )]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_rejected(&rows[0], OVERLAP, "0..4 and 2..6");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), TEXT);
    cleanup(&p);

    // An insertion strictly inside the finding's own replacement overlaps too.
    let p = scratch("self-overlap-insert", TEXT);
    let fake = Fake::new(vec![loaded_finding(
        0,
        vec![Splice::replace(0, 6, "aaaa"), Splice::insert(3, "  # c")],
    )]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_rejected(&rows[0], OVERLAP, "insert inside own replacement");
    cleanup(&p);
}

/// Fixed-seed LCG (no external rng): the next value in `0..n`.
fn next(state: &mut u64, n: usize) -> usize {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 33) as usize) % n
}

/// D147 property: ∀ file with one invalid and one valid finding (either
/// order, the invalid splice overlapping the valid one or not), the written
/// file is `apply(text, valid.edits)`: the invalid finding neither panics
/// the write nor takes its neighbour down.
#[tokio::test]
async fn valid_neighbours_still_written() {
    let alphabet = ['a', 'b', 'ä', 'é', ' ', '\n', ':'];
    let mut seed = 0x5eed_u64;
    for case in 0..120 {
        let chars = 12 + next(&mut seed, 30);
        let text: String = (0..chars)
            .map(|_| alphabet[next(&mut seed, alphabet.len())])
            .collect();
        let bounds: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .collect();
        let (a, b) = (next(&mut seed, bounds.len()), next(&mut seed, bounds.len()));
        let valid = Splice::replace(bounds[a.min(b)], bounds[a.max(b)], "V");
        // an invalid splice that lies over the valid one half of the time
        let lo = valid.start.saturating_sub(next(&mut seed, 2));
        let invalid = match case % 3 {
            0 => Splice::replace(valid.end + 1, valid.start, "x"),
            1 => Splice::replace(lo, text.len() + 1 + next(&mut seed, 3), "x"),
            _ => match text.char_indices().find(|(_, c)| c.len_utf8() > 1) {
                Some((i, _)) => Splice::replace(i + 1, i + 1, "x"),
                None => Splice::replace(text.len() + 2, text.len() + 2, "x"),
            },
        };
        let (bad_line, good_line) = if case % 2 == 0 { (0, 1) } else { (1, 0) };
        let p = scratch(&format!("neighbours-{case}"), &text);
        let fake = Fake::new(vec![
            finding(bad_line, Status::Pinned, vec![invalid.clone()]),
            finding(good_line, Status::Pinned, vec![valid.clone()]),
        ]);
        let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
            .await
            .unwrap();
        let by_line = |l: usize| rows.iter().find(|r| r.line == l + 1).unwrap();
        assert_rejected(
            by_line(bad_line),
            INVALID,
            &format!("case {case}: {invalid:?}"),
        );
        assert_eq!(by_line(good_line).status, Status::Pinned, "case {case}");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            apply(&text, &[valid]),
            "case {case}: {text:?} {invalid:?}"
        );
        cleanup(&p);
    }
}

/// Guard (green at RED): two insertions at one offset of one finding are not
/// an overlap (`overlaps` is false for two empty splices); both are written
/// in the given order.
#[tokio::test]
async fn two_inserts_same_offset_allowed() {
    let p = scratch("two-inserts", TEXT);
    let edits = vec![Splice::insert(7, "A"), Splice::insert(7, "B")];
    let fake = Fake::new(vec![loaded_finding(0, edits.clone())]);
    let rows = pin_file(&fake, &ctx(), &p, &p.display().to_string(), &on(), &opts(4))
        .await
        .unwrap();
    assert_eq!(rows[0].status, Status::Pinned);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), apply(TEXT, &edits));
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        "image: ABabcdefgh\nnext: line\n"
    );
    cleanup(&p);
}

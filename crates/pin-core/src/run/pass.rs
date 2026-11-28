//! The project pass (V §5.4 steps 3–10 without 4a; D392): one plugin's
//! project model turned into rows and edits for every run file of a
//! round. The driver [`plan`] runs the steps of its modules: `prescan`
//! (step 2b), `decide` (steps 3–5), `route` (step 6), `merge` (step 8 and
//! the write guards), `post` (step 7) and `rows` (steps 9–10). The types
//! here are the vocabulary the steps share (§F.10 of the V1d-2 plan).

// Every step is a stub until its lane fills it, and an item unused in one
// lane's tests is used in another's: the pass is checked whole once it
// is enabled.
#![allow(dead_code)] // build-up: V1d2b.T21

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use tokio::sync::Semaphore;

use crate::edit::Splice;
use crate::files::ProjectFile;
use crate::origin::{Exceeded, FileId, Plan, Project};
use crate::plugin::{
    Finding, Plugin, ProjectEnv, ProjectFiles, ScanError, Selection, Source, join_all,
};
use crate::policy::{Decision, Location};
use crate::report::{ReasonClass, Skip, Status, VarKeys};
use crate::run::Ctx;
use crate::share::{Group, Outcome, Seen};

mod decide;
#[cfg(test)]
pub(crate) mod fake;
mod merge;
mod post;
mod prescan;
mod route;
mod rows;

/// One plugin's pass over one project in one round (D392, D394).
pub struct PassIn<'a> {
    /// The run files (the round's texts, D291) and on-demand reads.
    pub files: &'a dyn ProjectFiles,
    pub env: &'a ProjectEnv,
    pub sel: &'a Selection,
    /// Resolutions in flight for the whole pass, files and groups
    /// together (VD15; `0` behaves as `1`).
    pub concurrency: usize,
}

/// What a pass planned (D392, D403).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassOut {
    /// Every run file of the round: its rows, or why it does not scan.
    pub files: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    /// The orphan definitions the pass pinned (display path, 1-based
    /// line; VD61).
    pub orphans: Vec<(String, usize)>,
}

/// One row as the pass plans it: the finding (its edits included), the
/// variable keys of its row (V §8) and the column that orders rows of one
/// line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub finding: Finding,
    pub var: Option<VarKeys>,
    /// 0-based byte column of the row's token in its line.
    pub col: usize,
}

impl Planned {
    /// A per-file finding: no variable keys, column 0.
    pub fn plain(finding: Finding) -> Self {
        Self {
            finding,
            var: None,
            col: 0,
        }
    }
}

/// What step 3 decided about one use (D396).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct UseState {
    pub seen: Seen,
    /// The decision for the use's group class (M4); kept for step 5.
    pub decision: Option<Decision>,
    pub location: Option<Location>,
    /// `parse_use`'s refusal (the representative's skips its group).
    pub parse_err: Option<Skip>,
}

/// One group after the share check (D396).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupPlan {
    pub group: Group,
    /// Every sharing outcome, in VD38 order.
    pub outcomes: Vec<Outcome>,
    /// The group's row when it is not resolved (the first outcome, a
    /// parse error, ...).
    pub row: Option<Skip>,
    /// The use resolved for the group (step 5); `None`: not resolved.
    pub rep: Option<usize>,
}

/// One resolved group after routing (D398).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Routed {
    /// Index into the pass's `GroupPlan`s.
    pub group: usize,
    pub plan: Plan,
    /// The group's splices (value edits and its comment insertion).
    pub splices: Vec<(FileId, Splice)>,
    /// The group's row when routing refused it (its splices are empty).
    pub row: Option<Skip>,
}

/// The pass's splice set from step 8 on (Q2 of §L.3): the routed groups
/// and every run file's per-file findings, which the write guards, the
/// post-check and the rows see together.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Merged {
    pub routed: Vec<Routed>,
    pub per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
}

impl Merged {
    /// What file `id` gets written from, for `run::guard` and
    /// `run::apply_edits`: its per-file findings (in `per_file` order), then
    /// one synthetic finding per routed group with splices in `id` (in
    /// `routed` order): status and reason as planned, those splices as its
    /// edits, line 0. A mark on the k-th synthetic finding is a mark on the
    /// k-th such group.
    pub(crate) fn file_findings(&self, id: FileId) -> Vec<Finding> {
        let mut out: Vec<Finding> = match self.per_file.get(&id) {
            Some(Ok(rows)) => rows.iter().map(|p| p.finding.clone()).collect(),
            _ => Vec::new(),
        };
        for r in &self.routed {
            let edits: Vec<Splice> = (r.splices.iter())
                .filter(|(f, _)| *f == id)
                .map(|(_, s)| s.clone())
                .collect();
            if !edits.is_empty() {
                out.push(group_finding(&r.plan, edits));
            }
        }
        out
    }

    /// A failed check blocks `files` (B.T9a, B.T10): every finding with
    /// edits there becomes `unresolved (<reason>)` without them, and every
    /// group with a splice there loses all its splices (a group is written
    /// whole or not at all) with the same reason as its row and plan.
    pub(crate) fn block(&mut self, files: &BTreeSet<FileId>, reason: &str) {
        let why = Skip::new(ReasonClass::Error, reason);
        for (_, rows) in self
            .per_file
            .iter_mut()
            .filter(|(id, _)| files.contains(id))
        {
            for p in rows.iter_mut().flatten() {
                if !p.finding.edits.is_empty() {
                    super::unresolve(&mut p.finding, why.clone());
                }
            }
        }
        for r in &mut self.routed {
            if r.splices.iter().any(|(f, _)| files.contains(f)) {
                r.splices.clear();
                r.plan = Plan::unresolved(why.clone());
                r.row = Some(why.clone());
            }
        }
    }
}

/// A group's splices in one file as a finding, so the per-file guards
/// judge them: status, reason and notice as `plan` has them, the reason
/// class only on a status that is not ok/pinned/updated (as
/// `Finding::skipped`/`unresolved` set it).
fn group_finding(plan: &Plan, edits: Vec<Splice>) -> Finding {
    let problem = !matches!(plan.status, Status::Ok | Status::Pinned | Status::Updated);
    Finding {
        line: 0,
        kind: "",
        reference: String::new(),
        old: String::new(),
        new: None,
        status: plan.status,
        reason: plan.reason.as_ref().map(|s| s.text.clone()),
        reason_class: plan.reason.as_ref().filter(|_| problem).map(|s| s.class),
        edits,
        follow_up: None,
        notice: plan.notice,
    }
}

/// The one source of the exceeded texts (T26 F5, T30 M2; wording §L.1c
/// Q1). Rows of an exceeded first model: `skipped (<this>)` (B.T5b); of an
/// exceeded post-check model: `unresolved (internal: <this>)` (B.T10).
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d2b.T5b
pub(crate) fn exceeded_reason(c: Exceeded) -> &'static str {
    match c {
        Exceeded::Budget => "the project model exceeds its limit (raise limits.project-units)",
        Exceeded::ScanCut => {
            "the project model exceeds its scan limit (raise limits.project-units)"
        }
    }
}

/// The pass of plugin `p` over one project (V §5.4, D392): `None` when
/// `p` has no project model; the caller then plans every file alone.
pub(crate) async fn plan<P: Plugin>(p: &P, ctx: &Ctx, i: PassIn<'_>) -> Option<PassOut> {
    let env = prescan::env(ctx, i.files, i.env).await;
    let mut project = p.project(i.files, &env, i.sel)?;
    let env = match prescan::again(ctx, i.files, &env).await {
        Some(e) => {
            project = rebuild(p, i.files, &e, i.sel, project)?;
            e
        }
        None => env,
    };
    let (states, _parsed) = decide::uses(p, ctx, &project, &env, i.sel, i.files).await;
    let groups = decide::check(&project, &states, i.files);
    let sem = Semaphore::new(i.concurrency.max(1)); // VD15
    let per_file = per_file(p, ctx, &i, &project.claimed, &sem).await;
    let routed = route::edits(&project, &groups, Vec::new(), i.files);
    let mut m = merge::merge(per_file, routed, &groups, &project, &states, i.files);
    merge::guard(&mut m, i.files);
    let drop_pins = |m: &mut Merged, failed: &BTreeSet<usize>| {
        merge::def_pins(m, &project, &states, &groups, failed)
    };
    let m = post::check(p, &i, &env, &project, m, &drop_pins);
    Some(rows::assemble(&project, &states, &groups, m, i.files))
}

/// The L10 re-evaluation (D404): the model again with `env`. Takes the
/// first model by value and drops it before building, so one model is
/// alive during the rebuild (plan review H3c).
fn rebuild<P: Plugin>(
    p: &P,
    files: &dyn ProjectFiles,
    env: &ProjectEnv,
    sel: &Selection,
    first: Project<P::Target>,
) -> Option<Project<P::Target>> {
    drop(first);
    p.project(files, env, sel)
}

/// Step 5 for the targets the model did not claim (V §5.4 step 2, D373):
/// every run file's selected targets, minus the ignored and the claimed,
/// resolved one by one, at most `sem`'s permits in flight across all files
/// (VD15). A file that does not scan is its own `Err`.
async fn per_file<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    i: &PassIn<'_>,
    claimed: &BTreeSet<(FileId, usize)>,
    sem: &Semaphore,
) -> BTreeMap<FileId, Result<Vec<Planned>, ScanError>> {
    let mut out = BTreeMap::new();
    let mut scanned = Vec::new();
    for f in i.files.run_files() {
        match scan(p, f, i.sel, claimed) {
            Ok(s) => {
                out.insert(f.id, Ok(Vec::new()));
                scanned.push((f.id, s));
            }
            Err(e) => {
                out.insert(f.id, Err(e));
            }
        }
    }
    let targets = scanned
        .iter()
        .flat_map(|(id, (src, ts))| ts.iter().map(move |t| (*id, src, t)));
    let futures: Vec<_> = targets
        .map(|(id, src, t)| async move {
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            let finding = p.resolve(ctx, src, t).await;
            (
                id,
                Planned {
                    finding,
                    var: None,
                    col: column(p, src, t),
                },
            )
        })
        .collect();
    for (id, planned) in join_all(futures).await {
        if let Some(Ok(rows)) = out.get_mut(&id) {
            rows.push(planned);
        }
    }
    out
}

/// The targets of one run file that are planned per file, with the
/// file's [`Source`]: scanned with the whole selection, without the ones
/// `sel.ignore` matches and the ones the model claimed (D373).
fn scan<'f, P: Plugin>(
    p: &P,
    f: &'f ProjectFile,
    sel: &Selection,
    claimed: &BTreeSet<(FileId, usize)>,
) -> Result<(Source<'f>, Vec<P::Target>), ScanError> {
    let text = f.text.as_deref().map_err(|e| ScanError {
        line: None,
        msg: e.clone(),
    })?;
    let path = Path::new(&f.rel);
    let mut targets = p.scan_selected(path, text, sel)?;
    targets.retain(|t| {
        let ignored = p.ignore_key(t).is_some_and(|k| sel.ignore.matches(&k));
        let claim = p
            .target_start(t)
            .is_some_and(|s| claimed.contains(&(f.id, s)));
        !ignored && !claim
    });
    Ok((Source::shown(path, &f.display, text), targets))
}

/// The 0-based byte column of a target's token in its line (0 when the
/// plugin gives no start).
fn column<P: Plugin>(p: &P, src: &Source<'_>, t: &P::Target) -> usize {
    let Some(start) = p.target_start(t) else {
        return 0;
    };
    let line_start = src.lines.line_start(src.lines.line_of(start));
    start - line_start.unwrap_or(0).min(start)
}

/// Test-only step budget of the pass's walks (§K R3), as pin-gitlab-ci's
/// `pipeline::value::steps`: every walk ticks once per step, and a walk
/// that ticks more often than the budget allows panics.
#[cfg(test)]
pub(crate) mod steps {
    use std::cell::Cell;

    thread_local!(static LEFT: Cell<usize> = const { Cell::new(usize::MAX) });

    /// Allows `n` more steps on this thread.
    pub(crate) fn budget(n: usize) {
        LEFT.with(|c| c.set(n));
    }

    /// One step of a walk.
    pub(crate) fn tick() {
        LEFT.with(|c| {
            let n = c.get();
            assert!(n > 0, "step budget exhausted: the walk is not linear");
            c.set(n - 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guard (T26 F5, T30 M2): each cause has its own text, and both name
    /// the setting that raises the limit.
    #[test]
    fn exceeded_reason_names_the_cause() {
        let budget = exceeded_reason(Exceeded::Budget);
        let scan = exceeded_reason(Exceeded::ScanCut);
        assert_ne!(budget, scan);
        for text in [budget, scan] {
            assert!(text.contains("limits.project-units"), "{text}");
        }
    }

    const BLOCKED: &str = "internal: edit changes another reference";

    fn splice(start: usize, text: &str) -> Splice {
        Splice {
            start,
            end: start,
            text: text.to_string(),
        }
    }

    /// A per-file pin at line `line` inserting `text` at `at`.
    fn pin(line: usize, at: usize, text: &str) -> Planned {
        Planned::plain(Finding {
            line,
            kind: "image",
            reference: format!("ref{line}"),
            old: String::new(),
            new: Some(text.to_string()),
            status: Status::Pinned,
            reason: None,
            reason_class: None,
            edits: vec![splice(at, text)],
            follow_up: None,
            notice: crate::report::Notice::Plain,
        })
    }

    fn group(group: usize, splices: Vec<(FileId, Splice)>) -> Routed {
        Routed {
            group,
            plan: Plan::new(Status::Pinned),
            splices,
            row: None,
        }
    }

    /// Files 1 and 2 with a per-file pin each; group 0 has splices in both
    /// files, group 1 only in file 2.
    fn merged() -> Merged {
        let (f1, f2) = (FileId(1), FileId(2));
        let per_file = BTreeMap::from([
            (f1, Ok(vec![pin(0, 1, "@p1")])),
            (f2, Ok(vec![pin(1, P2.0, P2.1)])),
        ]);
        let routed = vec![
            group(0, vec![(f1, splice(5, "@g1")), (f2, splice(G2.0, G2.1))]),
            group(1, vec![(f2, splice(H2.0, H2.1))]),
        ];
        Merged { routed, per_file }
    }

    /// Q2 of §L.3: the guards and the write see a file's per-file findings
    /// and its group splices together, groups after per-file, in order.
    #[test]
    fn file_findings_include_group_splices() {
        let m = merged();
        let one = m.file_findings(FileId(1));
        assert_eq!(one.len(), 2, "{one:?}");
        assert_eq!(one[0], m.per_file[&FileId(1)].as_ref().unwrap()[0].finding);
        assert_eq!(one[1].status, Status::Pinned);
        assert_eq!(one[1].edits, vec![splice(5, "@g1")]);
        let two = edits_of(&m.file_findings(FileId(2)));
        assert_eq!(two, [P2, G2, H2].map(|(at, t)| vec![splice(at, t)]));
        assert!(m.file_findings(FileId(3)).is_empty());
        // The one write path applies both kinds of splice.
        assert_eq!(
            crate::run::apply_edits("0123456789", &one),
            "0@p11234@g156789"
        );
    }

    const P2: (usize, &str) = (9, "@p2");
    const G2: (usize, &str) = (2, "@g2");
    const H2: (usize, &str) = (4, "@h2");

    fn edits_of(findings: &[Finding]) -> Vec<Vec<Splice>> {
        findings.iter().map(|f| f.edits.clone()).collect()
    }

    /// A group is written whole or not at all: blocking file 1 drops
    /// group 0's splice in file 2 too; file 2's per-file pin and group 1
    /// stay.
    #[test]
    fn block_drops_whole_file_and_whole_group() {
        let mut m = merged();
        m.block(&BTreeSet::from([FileId(1)]), BLOCKED);
        let one = &m.per_file[&FileId(1)].as_ref().unwrap()[0].finding;
        assert_eq!(one.status, Status::Unresolved);
        assert_eq!(one.reason.as_deref(), Some(BLOCKED));
        assert_eq!(one.reason_class, Some(ReasonClass::Error));
        assert!(one.edits.is_empty());
        let g0 = &m.routed[0];
        assert!(g0.splices.is_empty(), "{g0:?}");
        assert_eq!(g0.row, Some(Skip::new(ReasonClass::Error, BLOCKED)));
        assert_eq!(g0.plan.status, Status::Unresolved);
        assert_eq!(m.routed[1], merged().routed[1]);
        assert_eq!(m.per_file[&FileId(2)], merged().per_file[&FileId(2)]);
        let two = edits_of(&m.file_findings(FileId(2)));
        assert_eq!(two, [P2, H2].map(|(at, t)| vec![splice(at, t)]));
        assert!(
            m.file_findings(FileId(1))
                .iter()
                .all(|f| f.edits.is_empty())
        );
    }
}

/// The driver [`plan`] on the fake plugin of `fake.rs`, over `MemFiles`
/// (V1d2b.T3, T6).
#[cfg(test)]
mod driver {
    use super::fake::{FakeModel, FakeTarget, Model, sel};
    use super::*;
    use crate::files::MemFiles;
    use crate::run::{ResolverEnv, UpdatePolicy};
    use std::sync::atomic::Ordering;

    fn ctx() -> Ctx {
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
    }

    /// The pass of `fake` over `files` with `concurrency` resolutions.
    async fn run(fake: &FakeModel, files: &MemFiles, concurrency: usize) -> Option<PassOut> {
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files,
            env: &env,
            sel: &sel,
            concurrency,
        };
        plan(fake, &ctx(), i).await
    }

    /// `n` per-file targets (`image: app<k>:1`), one per line.
    fn images(n: usize) -> String {
        (0..n).map(|k| format!("image: app{k}:1\n")).collect()
    }

    /// The rows of file `id`.
    fn rows(out: &PassOut, id: u32) -> &Vec<Planned> {
        out.files[&FileId(id)].as_ref().expect("the file scans")
    }

    /// A model with a use of `token` (the `n`-th `image: ` token of `ci.yml`
    /// is claimed through it).
    fn claiming(files: &MemFiles, token: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let at = m.site("ci.yml", token);
        let lit = m.lit(&at);
        m.use_ok("image", at, "job", vec![lit]);
        m.build()
    }

    /// Guard: a plugin without a project model has no pass.
    #[tokio::test]
    async fn project_none_is_none() {
        let files = MemFiles::new().run("ci.yml", "image: a:1\n");
        assert_eq!(run(&FakeModel::new(vec![]), &files, 4).await, None);
    }

    /// D373: a target whose `(file, start)` the model claimed is not
    /// planned per file; the others are.
    #[tokio::test]
    async fn claimed_targets_not_resolved() {
        let files = MemFiles::new().run("ci.yml", "image: $V\nimage: b:2\n");
        let fake = FakeModel::new(vec![claiming(&files, "$V")]);
        let out = run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve, 1);
        let rows = rows(&out, 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].finding.old, "b:2");
        assert_eq!(rows[0].finding.line, 1);
    }

    /// Unclaimed targets of every run file are resolved per file, rows in
    /// target order, each with its token's column.
    #[tokio::test]
    async fn unclaimed_targets_resolved_per_file() {
        let files = MemFiles::new()
            .run("a.yml", "job:\n  image: a:1\n  x: {image: b:2}\n")
            .run("b.yml", "image: c:3\n");
        let fake = FakeModel::new(vec![Project::default()]);
        let out = run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve, 3);
        let a = rows(&out, 0);
        let seen: Vec<_> = a
            .iter()
            .map(|p| (p.finding.old.as_str(), p.finding.line, p.col))
            .collect();
        assert_eq!(seen, [("a:1", 1, 9), ("b:2", 2, 13)]);
        assert!(a.iter().all(|p| p.var.is_none()));
        assert_eq!(rows(&out, 1)[0].finding.old, "c:3");
        assert_eq!(rows(&out, 1)[0].col, 7);
        assert!(out.orphans.is_empty());
    }

    /// `sel.ignore` drops a target before it is resolved (D41).
    #[tokio::test]
    async fn ignored_targets_not_resolved() {
        let files = MemFiles::new().run("ci.yml", "image: a:1\nimage: b:2\n");
        let fake = FakeModel::new(vec![Project::default()]);
        let (env, mut sel) = (ProjectEnv::default(), sel());
        sel.ignore = crate::plugin::RefPatterns::new(["a:*".to_string()]);
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 4,
        };
        let out = plan(&fake, &ctx(), i).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve, 1);
        assert_eq!(rows(&out, 0)[0].finding.old, "b:2");
    }

    /// VD15: one semaphore for the whole pass, not one per file: 3 files of
    /// 4 targets, concurrency 2 → at most 2 in flight (and 2 are reached).
    #[tokio::test]
    async fn one_semaphore_per_plugin_pass() {
        let files = MemFiles::new()
            .run("a.yml", &images(4))
            .run("b.yml", &images(4))
            .run("c.yml", &images(4));
        let fake = FakeModel::new(vec![Project::default()]);
        let out = run(&fake, &files, 2).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve, 12);
        assert_eq!(fake.max_in_flight(), 2);
        assert_eq!(out.files.len(), 3);
        assert_eq!(fake.in_flight.load(Ordering::SeqCst), 0);
    }

    /// A file that does not scan is that file's `Err`; the others are
    /// planned.
    #[tokio::test]
    async fn scan_error_is_file_error() {
        let files = MemFiles::new()
            .run("a.yml", "image: a:1\n!bad\n")
            .run("b.yml", "image: b:2\n");
        let fake = FakeModel::new(vec![Project::default()]);
        let out = run(&fake, &files, 4).await.expect("a pass");
        let err = out.files[&FileId(0)].as_ref().unwrap_err();
        assert_eq!(err.line, Some(2));
        assert_eq!(rows(&out, 1).len(), 1);
    }

    /// H3c (D404): `rebuild` drops the first model before it builds the
    /// second: at the second `project()` entry no model is alive.
    #[test]
    fn rebuild_drops_first_model() {
        let files = MemFiles::new().run("ci.yml", "image: a:1\n");
        let fake = FakeModel::new(vec![claiming(&files, "a:1")]);
        let (env, sel) = (ProjectEnv::default(), sel());
        let first = fake.project(&files, &env, &sel).expect("a model");
        assert_eq!(fake.live.load(Ordering::SeqCst), 1);
        let second = rebuild(&fake, &files, &env, &sel, first).expect("a model");
        assert_eq!(*fake.live_at_entry.lock().unwrap(), [0, 0]);
        assert_eq!(fake.live.load(Ordering::SeqCst), 1);
        assert_eq!(second.uses.len(), 1);
    }
}

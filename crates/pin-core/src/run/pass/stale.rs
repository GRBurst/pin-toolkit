//! The stale-pin rule (D431, D437, D438): a held digest the pass knows no
//! longer serves its composed tag is never kept silently. Its row is
//! `unresolved (stale pin <sha256:12 hex> kept: <why>)` (exit 1, `--check`
//! exit 1), whether the line comment cannot hold one tag (D431), routing
//! refuses the re-pin or the model refused its edit site (D438), or the
//! use sits in a context file (D437). A plan the pass cannot write that
//! is `unresolved` itself (the moved verdict under `block`) gives that row
//! instead, as the use's run-file twin gets (D440).

use std::collections::BTreeMap;

use tokio::sync::Semaphore;

use crate::files::ProjectFile;
use crate::moved::short_id;
use crate::origin::{Failed, Plan, Project, Use};
use crate::plugin::{Finding, Plugin, ProjectEnv, ProjectFiles, join_all};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::Ctx;

use super::decide::{decide_use, where_of};
use super::{Planned, UseState, recorded_tag};

/// The reason of a context-file use whose held pin is stale (D437).
pub(super) const IN_CONTEXT: &str = "in a context file";

/// The row of a held digest kept for `why` (D431).
pub(super) fn stale_pin(held: &str, why: &str) -> Skip {
    let text = format!("stale pin {} kept: {why}", short_id(held));
    Skip::new(ReasonClass::Policy, text)
}

/// D431: the held digest `plan` replaces in `u`'s value (`sha256:…`, as a
/// re-pin or a bump writes it), else `None` (a first pin replaces none).
pub(super) fn replaced_pin<T>(u: &Use<T>, plan: &Plan) -> Option<String> {
    let text = u.value.as_ref().ok()?.text();
    let mut old = plan.edits.iter().filter_map(|e| text.get(e.range.clone()));
    let held = old.find_map(|o| o.find("sha256:").map(|i| &o[i..]))?;
    Some(held.to_string())
}

/// The held digest a writing plan (pinned or updated) of `u` replaces
/// ([`replaced_pin`]); `None` for any other plan.
pub(super) fn held<T>(u: &Use<T>, plan: &Plan) -> Option<String> {
    let writes = matches!(plan.status, Status::Pinned | Status::Updated);
    writes.then(|| replaced_pin(u, plan)).flatten()
}

/// How a use the pass cannot write keeps its pin.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kept {
    /// Its plan replaces this held digest: `stale pin <12> kept: <why>`.
    Held(String),
    /// Its plan is `unresolved` with this reason (the moved verdict under
    /// `block`, a registry error): the row its run-file twin gets (D440).
    Plan(Skip),
}

/// D440 (final review 3 L1): what `plan` says about `u`'s pin when the
/// pass cannot write it: the held digest it would replace ([`held`]), or
/// an `unresolved` plan's own reason, so a stricter `moved-tags` setting
/// never makes the stale pin silent; `None` for any other plan.
pub(super) fn kept<T>(u: &Use<T>, plan: Plan) -> Option<Kept> {
    if let Some(held) = held(u, &plan) {
        return Some(Kept::Held(held));
    }
    let unresolved = plan.status == Status::Unresolved;
    plan.reason.filter(|_| unresolved).map(Kept::Plan)
}

/// The row reason of `kept` for a pin kept for `why`.
pub(super) fn kept_row(kept: &Kept, why: &str) -> Skip {
    match kept {
        Kept::Held(held) => stale_pin(held, why),
        Kept::Plan(s) => s.clone(),
    }
}

/// D437 (spot check 3 M-pre): the rows of the uses in context files whose
/// held pin is stale, as (display, row). Such a use is never written and
/// has no group row (its own scalar is its edit site, outside the run). A
/// use the pass decided (not dropped, not off) that consumes its record
/// (`Plugin::reads_record`) and records a tag its value no longer composes
/// (`Plugin::record_differs`, no request) is resolved through the plugin's
/// own path (`resolve_use`, the run's memo, under `sem`); when that plan
/// would replace the held digest, the row is `unresolved (stale pin <12>
/// kept: in a context file)`; an `unresolved` plan gives its own row
/// (D440). A use whose record equals its composed tag
/// costs no request and gets no row (a moved tag there stays unchecked,
/// as every pin in a context file).
pub(super) async fn context_rows<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    states: &[UseState],
    parsed: &[Option<P::Parsed>],
    files: &dyn ProjectFiles,
    sem: &Semaphore,
) -> Vec<(String, Planned)> {
    let candidates = project.uses.iter().enumerate().filter_map(|(i, u)| {
        let file = files.file(u.at.file).filter(|f| !f.in_run)?;
        let s = states.get(i)?;
        if s.seen.dropped.is_some() || s.seen.off.is_some() {
            return None;
        }
        let (x, d) = parsed.get(i)?.as_ref().zip(s.decision.as_ref())?;
        let (recorded, _) = recorded_tag(u, files, p.recorded_on_line(x))?;
        let differs = p.reads_record(u, x) && p.record_differs(u, x, recorded);
        differs.then_some((u, x, d, recorded, file))
    });
    let futures: Vec<_> = candidates
        .map(|(u, x, d, recorded, file)| async move {
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            let plan = p.resolve_use(ctx, u, x, d, Some(recorded)).await;
            context_row(u, file, &kept(u, plan)?)
        })
        .collect();
    let mut rows: Vec<(String, Planned)> = join_all(futures).await.into_iter().flatten().collect();
    rows.sort_by(|(a, x), (b, y)| (a, x.finding.line, x.col).cmp(&(b, y.finding.line, y.col)));
    rows
}

/// The D437 row of context-file use `u` (in `file`) keeping its pin.
fn context_row<T>(u: &Use<T>, file: &ProjectFile, kept: &Kept) -> Option<(String, Planned)> {
    let text = file.text.as_deref().ok()?;
    let range = u.at.verbatim.clone().unwrap_or_else(|| u.at.span.clone());
    let written = text.get(range).unwrap_or_default().to_string();
    let start = u.at.span.start.min(text.len());
    let col = start - text[..start].rfind('\n').map_or(0, |n| n + 1);
    let finding = Finding {
        line: u.at.line,
        kind: u.kind,
        reference: u.value.as_ref().map(|c| c.text()).unwrap_or_default(),
        old: written,
        new: None,
        status: Status::Ok,
        reason: None,
        reason_class: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
    .unresolved(kept_row(kept, IN_CONTEXT));
    let var = None;
    Some((file.display.clone(), Planned { finding, var, col }))
}

/// What D438 found among the failed uses: how each in a run file keeps its
/// pin, by use index (its `skipped` row becomes the stale-pin row, or the
/// plan's own `unresolved` row, D440), and the D437 rows of those in
/// context files.
#[derive(Debug, Default)]
pub(super) struct FailedStale {
    pub(super) run: BTreeMap<usize, Kept>,
    pub(super) context: Vec<(String, Planned)>,
}

/// D438 (spot check 3 L-pre): a use whose value the model refused for a
/// policy reason (an escaped edit site, D331) but composed (`as_seen`)
/// is checked as [`context_rows`] checks a context pin, on the value as
/// seen: when it consumes its record and records a tag other than its
/// composed one (no request), it is decided and resolved through
/// `resolve_use` (the run's memo, under `sem`); a plan that would replace
/// the held digest makes its row `unresolved (stale pin <12> kept:
/// <reason>)` in a run file and D437's in a context file; an `unresolved`
/// plan gives its own row (D440). Dropped uses
/// and an exceeded model are left alone. Each candidate's value is lent
/// its `as_seen` for the check and restored before returning.
pub(super) async fn failed<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &mut Project<P::Target>,
    states: &[UseState],
    env: &ProjectEnv,
    files: &dyn ProjectFiles,
    sem: &Semaphore,
) -> FailedStale {
    if project.exceeded.is_some() {
        return FailedStale::default();
    }
    let mut lent: Vec<(usize, Failed)> = Vec::new();
    for (i, u) in project.uses.iter_mut().enumerate() {
        let kept = states.get(i).is_some_and(|s| s.seen.dropped.is_none());
        let seen = match &u.value {
            Err(f) if kept && f.reason.class == ReasonClass::Policy => f.as_seen.clone(),
            _ => None,
        };
        if let Some(c) = seen
            && let Err(f) = std::mem::replace(&mut u.value, Ok(c))
        {
            lent.push((i, f));
        }
    }
    let seen: &Project<P::Target> = project;
    let futures: Vec<_> = (lent.iter())
        .map(|&(i, _)| async move {
            let u = &seen.uses[i];
            let c = u.value.as_ref().ok()?;
            let x = p.parse_use(u, &c.text(), env).ok()?;
            let (recorded, _) = recorded_tag(u, files, p.recorded_on_line(&x))?;
            if !(p.reads_record(u, &x) && p.record_differs(u, &x, recorded)) {
                return None;
            }
            let mut state = states.get(i)?.clone();
            state.location = p.location(&x);
            decide_use(p, ctx, u, where_of(c.class()?), &mut state, files).await;
            let d = state
                .decision
                .as_ref()
                .filter(|_| state.seen.off.is_none())?;
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            let plan = p.resolve_use(ctx, u, &x, d, Some(recorded)).await;
            Some((i, kept(u, plan)?))
        })
        .collect();
    let found: Vec<(usize, Kept)> = join_all(futures).await.into_iter().flatten().collect();
    let mut out = FailedStale::default();
    for (i, kept) in found {
        let u = &project.uses[i];
        match files.file(u.at.file) {
            Some(f) if !f.in_run => out.context.extend(context_row(u, f, &kept)),
            _ => {
                out.run.insert(i, kept);
            }
        }
    }
    for (i, f) in lent {
        project.uses[i].value = Err(f);
    }
    out
}

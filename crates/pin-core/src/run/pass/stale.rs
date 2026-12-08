//! The stale-pin rule (D431, D437, D438): a held digest the pass knows no
//! longer serves its composed tag is never kept silently. Its row is
//! `unresolved (stale pin <sha256:12 hex> kept: <why>)` (exit 1, `--check`
//! exit 1), whether the line comment cannot hold one tag (D431), routing
//! refuses the re-pin (D438) or the use sits in a context file (D437).

use tokio::sync::Semaphore;

use crate::moved::short_id;
use crate::origin::{Plan, Project, Use};
use crate::plugin::{Finding, Plugin, ProjectFiles, join_all};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::Ctx;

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

/// D437 (spot check 3 M-pre): the rows of the uses in context files whose
/// held pin is stale, as (display, row). Such a use is never written and
/// has no group row (its own scalar is its edit site, outside the run). A
/// use the pass decided (not dropped, not off) that consumes its record
/// (`Plugin::reads_record`) and records a tag its value no longer composes
/// (`Plugin::record_differs`, no request) is resolved through the plugin's
/// own path (`resolve_use`, the run's memo, under `sem`); when that plan
/// would replace the held digest, the row is `unresolved (stale pin <12>
/// kept: in a context file)`. A use whose record equals its composed tag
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
            let held = held(u, &plan)?;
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
            .unresolved(stale_pin(&held, IN_CONTEXT));
            let var = None;
            Some((file.display.clone(), Planned { finding, var, col }))
        })
        .collect();
    let mut rows: Vec<(String, Planned)> = join_all(futures).await.into_iter().flatten().collect();
    rows.sort_by(|(a, x), (b, y)| (a, x.finding.line, x.col).cmp(&(b, y.finding.line, y.col)));
    rows
}

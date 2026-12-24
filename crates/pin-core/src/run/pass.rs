//! The project pass (V §5.4 steps 3–10; D392): one plugin's project model
//! turned into rows and edits for every run file of a round. The driver
//! [`plan`] runs the steps of its modules: `prescan` (step 2b), `decide`
//! (steps 3–5), `dissolve` (step 4a), `notes` (VD68), `route` (step 6;
//! `site_edit` for site groups), `merge` (step 8 and the write guards),
//! `site_edit::guard` and `post` (step 7) and `rows` (steps 9–10). The
//! types here are the vocabulary the steps share (§F.10 of the V1d-2
//! plan).

use std::collections::{BTreeMap, BTreeSet};
use std::future::{Future, poll_fn};
use std::path::Path;
use std::pin::pin;
use std::task::Poll;

use tokio::sync::Semaphore;

use crate::edit::{Splice, tag_token};
use crate::files::{Followed, ProjectFile};
use crate::origin::{CROSSES, Exceeded, FileId, Leaf, Plan, Project, TextEdit, Use};
use crate::plugin::{
    Finding, KindSet, Plugin, ProjectEnv, ProjectFiles, ScanError, Selection, Source, join_all,
};
use crate::policy::anyway::AnywayCase;
use crate::policy::{Decision, Location};
use crate::report::{ReasonClass, Skip, Status, VarKeys, VarNote};
use crate::run::{Ctx, UpdatePolicy};
use crate::share::{Group, Outcome, Seen};

mod decide;
mod dissolve;
#[cfg(test)]
pub(crate) mod fake;
mod follow;
mod guard;
mod line_record;
mod merge;
mod notes;
mod post;
mod prescan;
mod route;
mod rows;
mod site_edit;
mod stale;
mod unseen;

use line_record::{LinePlace, Lines};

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
    /// The A3 notes (VD68), sorted and deduped (C5).
    pub notes: Vec<VarNote>,
    /// Rows at uses in context files, as (display, row), sorted: a held
    /// pin there that is stale (D437). Such a file is never written.
    pub context: Vec<(String, Planned)>,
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
    /// Per outcome: the resolve-anyway case it is (V §5.9), `None` for an
    /// outcome no case covers; filled by step 4 (T6).
    pub cases: Vec<Option<AnywayCase>>,
    /// Non-empty: a site group (C1), pinned anyway for these cases, A–E
    /// order.
    pub anyway: Vec<AnywayCase>,
    /// The variable names its resolved-anyway row lists, sorted, deduped,
    /// without `$`: a site group's (C1, D493), or with `unseen` the names
    /// its lent uses read (D492).
    pub names: Vec<String>,
    /// An ordinary group (no `anyway`) that `settle` keeps holding a lent
    /// use (D492): routed as an ordinary group, its row resolved anyway as
    /// case E.
    pub unseen: bool,
    /// Dissolved into site groups by step 4a: no row, no rep (C2).
    pub dissolved: bool,
    /// A site group's own decision (C7): step 5 resolves with it instead
    /// of its representative's.
    pub decision: Option<Decision>,
    /// A site group's comment tag (C3).
    pub tag: Option<String>,
}

impl GroupPlan {
    /// `group` with no outcome, row or representative and no
    /// resolve-anyway state (C1, C2).
    pub(crate) fn new(group: Group) -> Self {
        Self {
            group,
            outcomes: Vec::new(),
            row: None,
            rep: None,
            cases: Vec::new(),
            anyway: Vec::new(),
            names: Vec::new(),
            unseen: false,
            dissolved: false,
            decision: None,
            tag: None,
        }
    }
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
        let why = Skip::new(ReasonClass::Error, reason.to_string());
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
    let (env, files) = (i.env, i.files);
    let phase = async |sem: &Semaphore| follow::phase(p, ctx, env, files, sem).await;
    over(p, ctx, i, phase).await
}

/// [`plan`] with the follow phase `phase` (§F.2): the phase runs first,
/// under the pass's semaphore, and every later step sees its files.
async fn over<'a, P: Plugin>(
    p: &P,
    ctx: &Ctx,
    i: PassIn<'a>,
    phase: impl AsyncFnOnce(&Semaphore) -> Followed<'a>,
) -> Option<PassOut> {
    let sem = Semaphore::new(i.concurrency.max(1)); // VD15
    let followed = phase(&sem).await;
    let i = PassIn {
        files: &followed,
        env: i.env,
        sel: i.sel,
        concurrency: i.concurrency,
    };
    let env = prescan::env(ctx, i.files, i.env).await;
    let mut project = p.project(i.files, &env, i.sel)?;
    let env = match prescan::again(ctx, i.files, &env).await {
        Some(e) => {
            project = rebuild(p, i.files, &e, i.sel, project)?;
            e
        }
        None => env,
    };
    let lent = unseen::lend(ctx, &mut project); // D488
    let (mut states, parsed) = decide::uses(p, ctx, &project, &env, i.sel, i.files).await;
    for (u, skip) in lent.reasons() {
        states[u].seen.unseen = Some(skip.clone()); // D490
    }
    let groups = decide::check(&project, &states, i.files);
    let groups = dissolve::step4a(p, ctx, &project, &states, &parsed, groups, i.files).await;
    let mut groups = guard::check(p, ctx, &project, &states, &parsed, groups, i.files).await;
    let held = unseen::settle(&mut project, &mut groups, lent); // D488
    let notes = notes::notes(p, &project, &states, &groups, i.files); // VD68
    follow::unread_notes(p, ctx, i.env, &followed, &notes); // D563
    let scans = scans(p, ctx, &i, &project.claimed);
    let foreign = foreign_lines(p, &scans);
    let lines = Lines::new(p, &project, i.files); // D624: before the run
    let ((per_file, reserved), plans) = both(
        per_file(p, ctx, scans, &sem),
        resolve(
            p, ctx, &project, &states, &parsed, &groups, i.files, &lines, &foreign, &sem,
        ),
    )
    .await;
    let mut context =
        stale::context_rows(p, ctx, &project, &states, &parsed, i.files, &lines, &sem).await;
    let failed = stale::failed(p, ctx, &mut project, &states, &env, i.files, &lines, &sem).await;
    context.extend(failed.context);
    let routed = route::edits(&project, &groups, plans, i.files, &foreign);
    let mut m = merge::merge(
        per_file, &reserved, routed, &groups, &project, &states, i.files,
    );
    merge::guard(&mut m, i.files);
    site_edit::guard(&mut m, &project, &groups, i.files); // step 7 (c)
    let drop_pins = |m: &mut Merged, failed: &BTreeSet<usize>| {
        merge::def_pins(m, &project, &states, &groups, failed)
    };
    // L1 (checkpoint 2b): a group's members are its uses, not its leaves;
    // a dissolved group's uses belong to its site groups.
    let member = |k: usize, g: usize| {
        (groups.get(g)).is_some_and(|p| !p.dissolved && p.group.uses.contains(&k))
    };
    let m = post::check(p, &i, &env, &project, m, (&member, &held), &drop_pins); // D614
    let out = rows::assemble(&project, &states, &groups, m, i.files, &failed.run);
    Some(PassOut {
        notes,
        context,
        ..out
    })
}

/// Step 5 for the groups (V §5.4 step 5, D389, D395): one `resolve_use` per
/// group with a representative, under `sem` like the per-file targets
/// (VD15); `(group index, the representative's plan)`, the tokens of one
/// line comment settled ([`one_line_tag`]). A group with a share
/// outcome has no representative and is not resolved (step 4a, resolving
/// anyway, is V1d-3). On a `foreign` line ([`foreign_lines`]) the line
/// comment is a per-file target's: no use records its tag there or
/// writes one (T26a, D427).
#[allow(clippy::too_many_arguments)]
async fn resolve<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    states: &[UseState],
    parsed: &[Option<P::Parsed>],
    groups: &[GroupPlan],
    files: &dyn ProjectFiles,
    lines: &Lines<'_>,
    foreign: &BTreeSet<(FileId, usize)>,
    sem: &Semaphore,
) -> Vec<(usize, Plan)> {
    let reps = groups.iter().enumerate();
    let futures: Vec<_> = reps
        .filter_map(|(g, plan)| Some((g, plan.rep?)))
        .map(|(g, rep)| async move {
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            let u = &project.uses[rep];
            // C7: a site group's own decision, else its representative's.
            let d = groups[g]
                .decision
                .as_ref()
                .or(states[rep].decision.as_ref());
            let Some((x, d)) = parsed[rep].as_ref().zip(d) else {
                let why = Skip::new(ReasonClass::Error, "internal: the use is not decided");
                return ((g, Plan::unresolved(why)), None);
            };
            let on = p.recorded_on_line(x);
            let lent = on && on_foreign_line(u, files, foreign);
            let (recorded, on_line) = match lent {
                true => (None, None),
                false => recorded_tag(u, files, on.then_some(lines)).unzip(),
            };
            // D431 (security review 3 M1): only a use that consumes the
            // record leaves a tag in the line comment.
            let reads = p.reads_record(u, x);
            let on_line = on_line.flatten().zip(recorded).filter(|_| reads);
            // D439: the composed tag, echoed only as one tag token (D78).
            let composed = p.composed_tag(x).filter(|t| tag_token(t));
            let read = |plan: &Plan| {
                let held = stale::replaced_pin(u, plan);
                on_line.map(|(at, r)| (at, r, held, composed.clone()))
            };
            let own = |mut plan: Plan| {
                plan.comment = plan.comment.filter(|_| !lent);
                plan
            };
            let planned = own(p.resolve_use(ctx, u, x, d, recorded).await);
            if !crosses(project, &groups[g], &planned) {
                let read = read(&planned);
                return ((g, planned), read);
            }
            // Row 50 (VD13): the update is not offered; the current tag is
            // pinned, as without `--update`.
            let update = UpdatePolicy {
                enabled: false,
                ..d.update.clone()
            };
            let d = Decision {
                update,
                ..d.clone()
            };
            let plan = own(p.resolve_use(ctx, u, x, &d, recorded).await);
            let read = read(&plan);
            ((g, plan), read)
        })
        .collect();
    let (mut plans, on_line): (Vec<_>, Vec<_>) = join_all(futures).await.into_iter().unzip();
    one_line_tag(&mut plans, &on_line, lines);
    plans
}

/// A use's read of its line comment: where, the recorded tag, the held
/// digest its plan replaces ([`stale::replaced_pin`]), and the tag it
/// composes (`Plugin::composed_tag`, a tag token, D439).
type LineRead<'f> = (LinePlace, &'f str, Option<String>, Option<String>);

/// §L L13 (T24b): the tokens reading one line comment as their tag must
/// leave it one tag, the comment a plan writes or else the recorded one;
/// when they would not, each that decided is refused (`skipped (no safe
/// place for comment)`), so nothing on the line is written. D431
/// (security review 3 M1): a refused plan that replaces a held digest (a
/// bump or a moved re-pin) leaves a pin its tag no longer serves, so its
/// row is `unresolved (stale pin <digest> kept: no safe place for
/// comment)` (exit 1), never a quiet skip. D439 (final review 3 M1):
/// when the readers compose different tags, that row names them and the
/// remedy ([`shared_comment`]). A list (D624) is read but not written yet:
/// any change on its line is refused so (build-up: V1e1d.T7, until T10).
fn one_line_tag(
    plans: &mut [(usize, Plan)],
    on_line: &[Option<LineRead<'_>>],
    records: &Lines<'_>,
) {
    type Line<'a> = (Vec<usize>, BTreeSet<String>, BTreeSet<Option<&'a str>>);
    let mut lines: BTreeMap<LinePlace, Line<'_>> = BTreeMap::new();
    let mut written_to: BTreeSet<LinePlace> = BTreeSet::new();
    for (k, read) in on_line.iter().enumerate() {
        let Some((at, recorded, _, composed)) = read else {
            continue;
        };
        let plan = &plans[k].1;
        let writes = matches!(plan.status, Status::Pinned | Status::Updated);
        let written = plan.comment.as_deref().filter(|_| writes);
        let left = written.unwrap_or(recorded);
        let (members, tags, composes) = lines.entry(*at).or_default();
        members.push(k);
        tags.insert(left.to_string());
        composes.insert(composed.as_deref());
        if writes {
            written_to.insert(*at);
        }
    }
    let shared = lines.into_iter().filter(|(at, (_, tags, _))| {
        written_to.contains(at) && (tags.len() > 1 || records.is_list(at))
    });
    for (_, (members, _, composes)) in shared {
        let why = shared_comment(&composes);
        for k in members {
            let plan = &mut plans[k].1;
            let stale = on_line[k]
                .as_ref()
                .and_then(|(_, _, held, _)| held.as_deref());
            match stale {
                Some(held) if matches!(plan.status, Status::Pinned | Status::Updated) => {
                    *plan = Plan::unresolved(stale::stale_pin(held, &why));
                }
                _ if matches!(plan.status, Status::Ok | Status::Pinned | Status::Updated) => {
                    *plan = Plan::skipped(Skip::new(ReasonClass::Policy, site_edit::NO_COMMENT));
                }
                _ => {}
            }
        }
    }
}

/// D439 (final review 3 M1): why a stale pin on a shared line comment is
/// kept. When the line's readers compose different tags, each known (a tag
/// token, D78), the row names them and the remedy: `one comment on this
/// line for tags 3.12 and 3.13; put the images on separate lines`; else
/// the generic `no safe place for comment`. Nothing else is echoed.
fn shared_comment(composes: &BTreeSet<Option<&str>>) -> String {
    let tags: Option<Vec<&str>> = composes.iter().copied().collect();
    match tags.as_deref() {
        Some([init @ .., last]) if !init.is_empty() => format!(
            "one comment on this line for tags {} and {last}; put the images on separate lines",
            init.join(", ")
        ),
        _ => site_edit::NO_COMMENT.to_string(),
    }
}

/// Whether `plan` is an update whose tag range crosses parts of the value
/// of a use of group `g` (row 50, VD13: `app:$V-alpine`). Only a tag that
/// lies wholly in one leaf is updated.
fn crosses<T>(project: &Project<T>, g: &GroupPlan, plan: &Plan) -> bool {
    let crossing = |u: &Use<T>, e: &TextEdit| match &u.value {
        Ok(c) => c.splice(e.range.clone(), &e.with) == Err(CROSSES.to_string()),
        Err(_) => false,
    };
    let mut uses = g.group.uses.iter().map(|&k| &project.uses[k]);
    plan.status == Status::Updated && uses.any(|u| plan.edits.iter().any(|e| crossing(u, e)))
}

/// The tag a use records at the site of its version part, not at the use
/// (T26 L2; D355): the composed tail leaf, when it is a literal, with the
/// comment after its scalar (the pinned definition's, or the use's own
/// token). A computed or missing tail records none; neither does a flow
/// include, whose comment follows `}` and not the token (§J). `on_line`
/// (when the plugin's `recorded_on_line`; S62, D420) reads the comment
/// ending the line also past more flow content, a list by the token's
/// position (D624), and says which line it was.
fn recorded_tag<'f, T>(
    u: &Use<T>,
    files: &'f dyn ProjectFiles,
    on_line: Option<&Lines<'f>>,
) -> Option<(&'f str, Option<LinePlace>)> {
    let Leaf::Literal { at, .. } = u.value.as_ref().ok()?.tail()? else {
        return None;
    };
    if let Some(lines) = on_line {
        return Some((lines.recorded(at)?, lines.place(at)));
    }
    let text = files.file(at.file)?.text.as_deref().ok()?;
    at.recorded_tag(text).map(|tag| (tag, None))
}

/// H1 (T26a, D427): whether the line ending `u`'s tail token holds a
/// per-file target ([`foreign_lines`]), whose comment the line's is.
fn on_foreign_line<T>(
    u: &Use<T>,
    files: &dyn ProjectFiles,
    foreign: &BTreeSet<(FileId, usize)>,
) -> bool {
    let tail = u.value.as_ref().ok().and_then(|c| c.tail());
    let Some(Leaf::Literal { at, .. }) = tail else {
        return false;
    };
    let text = files.file(at.file).and_then(|f| f.text.as_deref().ok());
    text.is_some_and(|text| foreign.contains(&(at.file, line_end(text, at.span.end))))
}

/// H1 (T26a, D427; checkpoint 3 P11): the lines of the run files that
/// hold a target the model did not claim (planned per file, or filtered
/// out), as (file, offset of the line end): a comment there belongs to
/// that token, never to a use beside it.
fn foreign_lines<P: Plugin>(p: &P, scans: &Scans<'_, P::Target>) -> BTreeSet<(FileId, usize)> {
    let (_, reserved, scanned) = scans;
    let mut out = BTreeSet::new();
    for (id, (src, ts)) in scanned {
        let starts = ts.iter().filter_map(|t| p.target_start(t));
        let filtered = reserved.get(id).into_iter().flatten().map(|(s, _)| *s);
        out.extend(starts.chain(filtered).map(|s| (*id, line_end(src.text, s))));
    }
    out
}

/// The offset of the end of the line holding offset `at` of `text`.
fn line_end(text: &str, at: usize) -> usize {
    let rest = text.get(at..).unwrap_or_default();
    at + rest.find(['\n', '\r']).unwrap_or(rest.len())
}

/// Drives `a` and `b` together on the current task until both are done
/// (the crate's own `join_all` pattern; no new dependency).
async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let (mut a, mut b) = (pin!(a), pin!(b));
    let (mut ra, mut rb) = (None, None);
    poll_fn(|cx| {
        if ra.is_none()
            && let Poll::Ready(v) = a.as_mut().poll(cx)
        {
            ra = Some(v);
        }
        if rb.is_none()
            && let Poll::Ready(v) = b.as_mut().poll(cx)
        {
            rb = Some(v);
        }
        if ra.is_some() && rb.is_some() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    (
        ra.expect("a completed future has a result"),
        rb.expect("a completed future has a result"),
    )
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

/// The starts of the targets a run file's per-file scan filtered out
/// (`ignore`, a kind off), each with its drop text (`ignored`, `pinning off
/// by <rule>`): still read as written, so no group may write there
/// (checkpoint 2b H1b; `merge::edit_sites`).
pub(crate) type Reserved = BTreeMap<FileId, Vec<(usize, String)>>;

/// Step 5 for the targets the model did not claim (V §5.4 step 2, D373):
/// every run file's selected targets, minus the ignored and the claimed,
/// resolved one by one, at most `sem`'s permits in flight across all files
/// (VD15). A file that does not scan is its own `Err`. Also the targets
/// filtered out, by file ([`Reserved`]).
async fn per_file<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    scans: Scans<'_, P::Target>,
    sem: &Semaphore,
) -> (BTreeMap<FileId, Result<Vec<Planned>, ScanError>>, Reserved) {
    let (mut out, reserved, scanned) = scans;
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
    (out, reserved)
}

/// Every run file's per-file scan ([`scan`]): its rows (empty, or the
/// scan error), the filtered starts, and each scanned file's source and
/// targets.
type Scans<'f, T> = (
    BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    Reserved,
    Vec<(FileId, (Source<'f>, Vec<T>))>,
);

fn scans<'f, P: Plugin>(
    p: &P,
    ctx: &Ctx,
    i: &PassIn<'f>,
    claimed: &BTreeSet<(FileId, usize)>,
) -> Scans<'f, P::Target> {
    let mut out = BTreeMap::new();
    let mut reserved = Reserved::new();
    let mut scanned = Vec::new();
    for f in i.files.run_files() {
        match scan(p, ctx, f, i.sel, claimed) {
            Ok((src, ts, filtered)) => {
                out.insert(f.id, Ok(Vec::new()));
                if !filtered.is_empty() {
                    reserved.insert(f.id, filtered);
                }
                scanned.push((f.id, (src, ts)));
            }
            Err(e) => {
                out.insert(f.id, Err(e));
            }
        }
    }
    (out, reserved, scanned)
}

/// One run file's per-file scan: its [`Source`], the targets planned per
/// file (scanned with the whole selection, without the ones `sel.ignore`
/// matches and the ones the model claimed, D373), and the starts of the
/// unclaimed targets filtered out by `ignore` or by a kind that is off,
/// with their drop texts (H1b).
#[allow(clippy::type_complexity)]
fn scan<'f, P: Plugin>(
    p: &P,
    ctx: &Ctx,
    f: &'f ProjectFile,
    sel: &Selection,
    claimed: &BTreeSet<(FileId, usize)>,
) -> Result<(Source<'f>, Vec<P::Target>, Vec<(usize, String)>), ScanError> {
    let text = f.text.as_deref().map_err(|e| ScanError {
        line: None,
        msg: e.clone(),
    })?;
    let path = Path::new(&f.rel);
    let unclaimed = |s: &usize| !claimed.contains(&(f.id, *s));
    let mut filtered = Vec::new();
    for kind in p.kinds().iter().filter(|k| !sel.kinds.contains(k.id)) {
        let mut only = KindSet::default();
        only.set(kind.id, true);
        let only = Selection {
            kinds: only,
            ..sel.clone()
        };
        let why = match decide::kind_off(p, ctx, kind.id) {
            Some(rule) => format!("pinning off by {rule}"),
            None => format!("kind {} not selected", kind.id),
        };
        let off = p.scan_selected(path, text, &only).unwrap_or_default();
        let starts = off.iter().filter_map(|t| p.target_start(t));
        filtered.extend(starts.filter(unclaimed).map(|s| (s, why.clone())));
    }
    let mut targets = p.scan_selected(path, text, sel)?;
    targets.retain(|t| {
        let ignored = p.ignore_key(t).is_some_and(|k| sel.ignore.matches(&k));
        let start = p.target_start(t);
        let claim = start.is_some_and(|s| !unclaimed(&s));
        if let Some(s) = start.filter(|_| ignored && !claim) {
            filtered.push((s, "ignored".to_string()));
        }
        !ignored && !claim
    });
    Ok((Source::shown(path, &f.display, text), targets, filtered))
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

    /// D439: the shared-comment reason names every composed tag, sorted;
    /// one unknown or a single tag keeps the generic text.
    #[test]
    fn shared_comment_names_composed_tags() {
        let of = |t: &[Option<&'static str>]| shared_comment(&t.iter().copied().collect());
        let fix = "; put the images on separate lines";
        let two = format!("one comment on this line for tags 3.12 and 3.13{fix}");
        assert_eq!(of(&[Some("3.13"), Some("3.12")]), two);
        let three = format!("one comment on this line for tags 1, 2 and 3{fix}");
        assert_eq!(of(&[Some("3"), Some("1"), Some("2")]), three);
        assert_eq!(of(&[Some("3.12"), None]), site_edit::NO_COMMENT);
        assert_eq!(of(&[Some("3.12")]), site_edit::NO_COMMENT);
    }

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
    use super::fake::{FakeModel, FakeTarget, Model, computed, fake_digest, sel, var};
    use super::*;
    use crate::files::MemFiles;
    use crate::follow::{External, Scope, Want};
    use crate::origin::Part;
    use crate::run::{ResolverEnv, UpdatePolicy};
    use std::sync::Arc;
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
    /// planned per file; the others are. The claimed target's row is its
    /// group's (resolved through `resolve_use`); the second model reads the
    /// written bytes, so the post-check passes.
    #[tokio::test]
    async fn claimed_targets_not_resolved() {
        let files = MemFiles::new().run("ci.yml", "image: $V\nimage: b:2\n");
        let group = format!("$V@{}", fake_digest("$V"));
        let pin = format!("b:2@{}", fake_digest("b:2"));
        let written = MemFiles::new().run("ci.yml", &format!("image: {group}\nimage: {pin}\n"));
        let fake = FakeModel::new(vec![claiming(&files, "$V"), claiming(&written, &group)]);
        let out = run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve, 1);
        assert_eq!(fake.calls.get().resolve_use, 1);
        let seen: Vec<_> = rows(&out, 0)
            .iter()
            .map(|p| {
                (
                    p.finding.line,
                    p.finding.old.as_str(),
                    p.finding.status,
                    p.finding.new.as_deref(),
                )
            })
            .collect();
        let want = [
            (0, "$V", Status::Pinned, Some(group.as_str())),
            (1, "b:2", Status::Pinned, Some(pin.as_str())),
        ];
        assert_eq!(seen, want);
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

    /// The sha a pinned component or include records.
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    /// `n` uses of `$IMG` (defined as `reg.example.com/app:1`), one per
    /// `image: $IMG` line of the text `shared_text(n)`.
    fn shared_text(n: usize) -> String {
        let jobs = "j:\n  image: $IMG\n".repeat(n);
        format!("variables:\n  IMG: reg.example.com/app:1\n{jobs}")
    }

    fn shared(files: &MemFiles, n: usize) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("ci.yml", "reg.example.com/app:1");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        for k in 0..n {
            let at = m.site_nth("ci.yml", "$IMG", k);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        m.build()
    }

    /// Row 19 (D389): five uses of one definition are one group, resolved
    /// once through its representative, the first use.
    #[tokio::test]
    async fn one_resolve_per_group() {
        let files = MemFiles::new().run("ci.yml", &shared_text(5));
        let fake = FakeModel::new(vec![shared(&files, 5)]);
        run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve_use, 1);
        let asked = fake.asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, 0);
        // The plugin parsed each use once (step 3) and the pass no more.
        assert_eq!(fake.calls.get().parse_use, 5);
    }

    /// One want of `project:a/b:x.yml`.
    fn one_want() -> Want {
        let e = External::Project {
            host: "gitlab.example.com".into(),
            project: "a/b".into(),
            git_ref: None,
            file: "x.yml".into(),
        };
        Want {
            label: "project:a/b:x.yml".into(),
            alternatives: vec![e],
            in_followed_file: false,
            pos: (FileId(0), 0),
        }
    }

    /// §F.2 (D450): the phase runs before the model, so the model sees the
    /// followed files (a phase double reads every first alternative).
    #[tokio::test]
    async fn pass_model_sees_followed_files() {
        let files = MemFiles::new().run("ci.yml", &shared_text(2));
        let fake = FakeModel::new(vec![shared(&files, 2)]).wants(vec![one_want()]);
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 4,
        };
        let (fake_ref, base): (&FakeModel, &dyn ProjectFiles) = (&fake, &files);
        let phase = async |_: &Semaphore| {
            let mut f = Followed::new(base);
            for w in fake_ref.externals(&f, &env, Scope::Run) {
                f.insert(
                    w.alternatives[0].clone(),
                    false,
                    &w.label,
                    Ok(Arc::from("x: 1\n")),
                );
            }
            f
        };
        over(&fake, &ctx(), i, phase).await.expect("a pass");
        // The first model (step 3); step 7's model is over an `Overlay`.
        assert_eq!(fake.followed_seen.lock().unwrap().first(), Some(&1));
    }

    /// guard: a plugin without wants gets BA's pass (the phase adds
    /// nothing; `Followed` delegates every lookup to the base).
    #[tokio::test]
    async fn pass_unchanged_without_wants() {
        let files = MemFiles::new()
            .run("ci.yml", &shared_text(3))
            .run("b.yml", "image: c:3\n");
        let base = FakeModel::new(vec![shared(&files, 3)]);
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 4,
        };
        let files_ref: &dyn ProjectFiles = &files;
        let identity = async |_: &Semaphore| Followed::new(files_ref);
        let want = over(&base, &ctx(), i, identity).await;
        let fake = FakeModel::new(vec![shared(&files, 3)]);
        let got = run(&fake, &files, 4).await;
        assert!(want.is_some());
        assert_eq!(got, want);
        assert_eq!(fake.calls.get(), base.calls.get());
        assert!(fake.followed_seen.lock().unwrap().iter().all(|&n| n == 0));
    }

    /// VD63: the plugin is asked for the host the representative's
    /// `location` names.
    #[tokio::test]
    async fn vd63_request_host_is_location() {
        let files = MemFiles::new().run("ci.yml", &shared_text(2));
        let fake = FakeModel::new(vec![shared(&files, 2)]);
        run(&fake, &files, 4).await.expect("a pass");
        let (_, _, asked) = fake.asked.lock().unwrap()[0].clone();
        let parsed = fake.parse_use(
            &shared(&files, 2).uses[0],
            "reg.example.com/app:1",
            &ProjectEnv::default(),
        );
        let location = fake.location(&parsed.unwrap()).expect("a location");
        assert_eq!(asked.host, "reg.example.com");
        assert_eq!(asked, location);
    }

    /// A plugin that records the decision `resolve_use` gets; `update` is
    /// its plan while the decision allows updates.
    struct Spy {
        inner: FakeModel,
        asked: std::sync::Mutex<Vec<(usize, crate::policy::Decision)>>,
        update: Option<Plan>,
    }

    impl crate::plugin::PluginMeta for Spy {
        fn id(&self) -> &'static str {
            self.inner.id()
        }
        fn kinds(&self) -> &'static [crate::plugin::KindSpec] {
            self.inner.kinds()
        }
    }

    impl Plugin for Spy {
        type Target = FakeTarget;
        type Parsed = super::fake::FakeParsed;
        fn scan(
            &self,
            path: &Path,
            text: &str,
            on: &crate::plugin::KindSet,
        ) -> Result<Vec<FakeTarget>, ScanError> {
            self.inner.scan(path, text, on)
        }
        fn target_start(&self, t: &FakeTarget) -> Option<usize> {
            self.inner.target_start(t)
        }
        async fn resolve(
            &self,
            ctx: &Ctx,
            src: &crate::plugin::Source<'_>,
            t: &FakeTarget,
        ) -> Finding {
            self.inner.resolve(ctx, src, t).await
        }
        fn project(
            &self,
            files: &dyn ProjectFiles,
            env: &ProjectEnv,
            sel: &Selection,
        ) -> Option<Project<FakeTarget>> {
            self.inner.project(files, env, sel)
        }
        fn parse_use(
            &self,
            u: &Use<FakeTarget>,
            text: &str,
            env: &ProjectEnv,
        ) -> Result<Self::Parsed, crate::report::Skip> {
            self.inner.parse_use(u, text, env)
        }
        fn location(&self, p: &Self::Parsed) -> Option<crate::policy::Location> {
            self.inner.location(p)
        }
        async fn resolve_use(
            &self,
            ctx: &Ctx,
            u: &Use<FakeTarget>,
            p: &Self::Parsed,
            d: &crate::policy::Decision,
            recorded: Option<&str>,
        ) -> Plan {
            self.asked.lock().unwrap().push((u.target.index, d.clone()));
            match &self.update {
                Some(plan) if d.update.enabled => plan.clone(),
                _ => self.inner.resolve_use(ctx, u, p, d, recorded).await,
            }
        }
    }

    /// D389: the plugin gets the decision made for the representative with
    /// its group's class (a rule for `variable` sets `min-age-days`).
    #[tokio::test]
    async fn resolve_gets_representative_decision() {
        use crate::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, Where};
        let files = MemFiles::new().run("ci.yml", &shared_text(3));
        let spy = Spy {
            inner: FakeModel::new(vec![shared(&files, 3)]),
            asked: Default::default(),
            update: None,
        };
        let rule = Rule {
            what: None,
            where_: Some(Where::Variable),
            whose: None,
            set: Settings {
                min_age_days: Some(7),
                ..Settings::NONE
            },
            key: (0, 0, 0, 0),
            label: "pin.rules[0] in repo".into(),
        };
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        let policy = Policy::new(base, vec![rule], std::sync::Arc::new(Trust::default()));
        let ctx = ctx().with_policy(policy);
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 4,
        };
        plan(&spy, &ctx, i).await.expect("a pass");
        let asked = spy.asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, 0);
        let want = ctx.decide("fake", "image", Where::Variable, None).await;
        assert_eq!(want.update.min_age_days, 7);
        assert_eq!(asked[0].1, want);
    }

    /// C7 (plan review H2): step 5 resolves a group with its own decision
    /// when it has one (a site group's literal, update-off decision), not
    /// with its representative's state.
    #[tokio::test]
    async fn resolve_takes_group_decision() {
        let files = MemFiles::new().run("ci.yml", &shared_text(1));
        let project = shared(&files, 1);
        let spy = Spy {
            inner: FakeModel::new(vec![]),
            asked: Default::default(),
            update: None,
        };
        let ctx = ctx();
        let base = ctx
            .decide("fake", "image", crate::policy::Where::Variable, None)
            .await;
        let with = |enabled: bool, rule: &str| Decision {
            update: UpdatePolicy {
                enabled,
                ..base.update.clone()
            },
            rule: rule.into(),
            ..base.clone()
        };
        let (state, own) = (with(true, "variable"), with(false, "literal"));
        let states = [UseState {
            decision: Some(state),
            ..UseState::default()
        }];
        let text = "reg.example.com/app:1";
        let x = spy.parse_use(&project.uses[0], text, &ProjectEnv::default());
        let group = crate::share::groups(&project, &[Seen::default()]).remove(0);
        let gp = GroupPlan {
            rep: Some(0),
            decision: Some(own.clone()),
            ..GroupPlan::new(group)
        };
        let (parsed, sem) = ([Some(x.unwrap())], Semaphore::new(1));
        resolve(
            &spy,
            &ctx,
            &project,
            &states,
            &parsed,
            &[gp],
            &files,
            &Lines::new(&spy, &project, &files),
            &BTreeSet::new(),
            &sem,
        )
        .await;
        assert_eq!(*spy.asked.lock().unwrap(), [(0, own)]);
    }

    const SPAN: &str = "variables:\n  V: \"1.0\"\nb:\n  image: reg.example.com/app:$V-alpine\n";

    /// `b: reg.example.com/app:$V-alpine<pin>` over `files`: the tag spans
    /// `$V` and the literal tail at the use site (row 50).
    fn span(files: &MemFiles, pin: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let v_at = m.site("ci.yml", "\"1.0\"");
        let v = m.lit(&v_at);
        let d = m.def("V", v_at, "global");
        let tail = format!("-alpine{pin}");
        let token = format!("reg.example.com/app:$V{tail}");
        let at = m.site("ci.yml", &token);
        let lit = |range: std::ops::Range<usize>, text: &str| Part::Literal {
            at: at.clone(),
            range,
            text: text.to_string(),
        };
        let head = lit(0..20, "reg.example.com/app:");
        let parts = vec![head, var(d, vec![v]), lit(22..token.len(), &tail)];
        m.use_ok("image", at.clone(), "b", parts);
        m.build()
    }

    /// F2 (row 50, VD13): an update whose tag range crosses parts of the
    /// value is not offered: the group is resolved again without update
    /// and the current tag pinned at the use site, with no reason.
    #[tokio::test]
    async fn update_crossing_parts_pins_only() {
        let files = MemFiles::new().run("ci.yml", SPAN);
        let pin = format!("@{}", fake_digest("reg.example.com/app:1.0-alpine"));
        let written = SPAN.replace("-alpine", &format!("-alpine{pin}"));
        let edited = MemFiles::new().run("ci.yml", &written);
        let update = Plan {
            edits: vec![crate::origin::TextEdit {
                range: 20..30,
                with: "1.1-alpine".to_string(),
            }],
            ..Plan::new(Status::Updated)
        };
        let spy = Spy {
            inner: FakeModel::new(vec![span(&files, ""), span(&edited, &pin)]),
            asked: Default::default(),
            update: Some(update),
        };
        let update = UpdatePolicy {
            enabled: true,
            ..UpdatePolicy::for_tests()
        };
        let ctx = Ctx::new(update, 0, ResolverEnv::default());
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        let out = plan(&spy, &ctx, i).await.expect("a pass");
        let asked = spy.asked.lock().unwrap().clone();
        let enabled: Vec<_> = asked.iter().map(|(_, d)| d.update.enabled).collect();
        assert_eq!(enabled, [true, false]);
        let row = &rows(&out, 0)[..];
        assert_eq!(row.len(), 1, "{row:?}");
        let f = &row[0].finding;
        assert_eq!(
            (f.line, f.status, &f.reason),
            (3, Status::Pinned, &None),
            "{f:?}"
        );
        assert_eq!(spy.inner.seen.lock().unwrap()[1][&FileId(0)], written);
    }

    /// VD15: the groups and the per-file targets share one bound: three
    /// groups and six targets with concurrency 2 → at most 2 in flight.
    #[tokio::test]
    async fn groups_and_targets_share_the_bound() {
        let defs =
            "variables:\n  A: r.example.com/a:1\n  B: r.example.com/b:1\n  C: r.example.com/c:1\n";
        let jobs = "j:\n  image: $A\n  image: $B\n  image: $C\n";
        let files = MemFiles::new()
            .run("ci.yml", &format!("{defs}{jobs}"))
            .run("b.yml", &images(6));
        let mut m = Model::over(&files);
        for (name, token, var_token) in [
            ("A", "r.example.com/a:1", "$A"),
            ("B", "r.example.com/b:1", "$B"),
            ("C", "r.example.com/c:1", "$C"),
        ] {
            let def_at = m.site("ci.yml", token);
            let lit = m.lit(&def_at);
            let d = m.def(name, def_at, "global");
            let at = m.site("ci.yml", var_token);
            m.use_ok("image", at, "job", vec![var(d, vec![lit])]);
        }
        let fake = FakeModel::new(vec![m.build()]);
        run(&fake, &files, 2).await.expect("a pass");
        let calls = fake.calls.get();
        assert_eq!((calls.resolve_use, calls.resolve), (3, 6));
        assert_eq!(fake.max_in_flight(), 2);
    }

    /// V1d3.T24 (plan review H1; D416, D419, C1): the pass-level twin of
    /// `post_check_accepts_site_group_pin`. S55 through `plan` with case A
    /// on: the two uses of `SVC_VERSION` on one flow line dissolve into two
    /// site groups, each sited at its representative's token (C1, else
    /// `site_edit::guard` refuses it); their pins and the one coalesced
    /// `  # 2.4.1` survive steps 7–8 (the second model composes the written
    /// pins), and both rows are pinned with the case's key.
    #[tokio::test]
    async fn pass_site_group_pin_survives_post_check() {
        use super::site_edit::tests::uses_model;
        use crate::policy::anyway::{AnywayCase, AnywaySettings};
        use crate::policy::{BaseSettings, Policy, Style};
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::DifferentArtifacts as usize].0 = true;
        let anyway = AnywaySettings::new(spec).expect("valid settings");
        let policy = Policy::new(base, Vec::new(), Default::default()).with_anyway(anyway);
        let ctx = ctx().with_policy(policy);
        let line = |api: &str, worker: &str, end: &str| {
            let (v, s) = (
                "variables:\n  SVC_VERSION: \"2.4.1\"\n",
                "job:\n  services: ",
            );
            format!("{v}{s}[reg/api:$SVC_VERSION{api}, reg/worker:$SVC_VERSION{worker}]{end}\n")
        };
        let pin = |app: &str| format!("@{}", fake_digest(&format!("reg/{app}:2.4.1")));
        let (text, written) = (
            line("", "", ""),
            line(&pin("api"), &pin("worker"), "  # 2.4.1"),
        );
        let (files, edited) = (
            MemFiles::new().run("ci.yml", &text),
            MemFiles::new().run("ci.yml", &written),
        );
        let defs = [("SVC_VERSION", "\"2.4.1\"")];
        let tokens = |api: &str, worker: &str| {
            [
                format!("reg/api:$SVC_VERSION{api}"),
                format!("reg/worker:$SVC_VERSION{worker}"),
            ]
        };
        let model = |files: &MemFiles, [a, w]: [String; 2]| uses_model(files, &defs, &[&a, &w]);
        let fake = FakeModel::new(vec![
            model(&files, tokens("", "")),
            model(&edited, tokens(&pin("api"), &pin("worker"))),
        ]);
        let i = PassIn {
            files: &files,
            env: &ProjectEnv::default(),
            sel: &sel(),
            concurrency: 4,
        };
        let out = plan(&fake, &ctx, i).await.expect("a pass");
        let rows = rows(&out, 0);
        let findings: Vec<Finding> = rows.iter().map(|p| p.finding.clone()).collect();
        assert_eq!(crate::run::apply_edits(&text, &findings), written);
        let seen: Vec<_> = (rows.iter())
            .map(|p| {
                let keys = p.var.as_ref().map(|v| v.resolved_anyway.clone());
                (p.finding.status, p.finding.reason.clone(), keys)
            })
            .collect();
        let want = (Status::Pinned, None, Some(vec!["different-artifacts"]));
        assert_eq!(seen, [want.clone(), want], "{rows:#?}");
        assert_eq!(
            fake.calls.get().project,
            2,
            "the post-check rebuilt the model"
        );
    }

    /// A group with a share outcome is not resolved (row 57; step 4a,
    /// resolving anyway, is V1d-3).
    #[tokio::test]
    async fn group_with_outcome_not_resolved() {
        let files = MemFiles::new().run("ci.yml", &shared_text(2));
        let mut p = shared(&files, 2);
        p.defs[0].frozen = Some(crate::report::Skip::new(
            crate::report::ReasonClass::UnknownValue,
            "$IMG is set at run time",
        ));
        let fake = FakeModel::new(vec![p]);
        run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.calls.get().resolve_use, 0);
    }

    /// The recorded tag is read at the site of the version part (T26 L2):
    /// the pinned definition's, not the use's.
    #[tokio::test]
    async fn recorded_tag_read_at_sha_site() {
        let host = "h.example.com/g/p/c";
        // `component: $C  # v2` with `C: "<host>@<sha>"  # v1`.
        let text =
            format!("variables:\n  C: \"{host}@{SHA}\"  # v1\njob:\n  component: $C  # v2\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", &format!("\"{host}@{SHA}\""));
        let lit = m.lit(&def_at);
        let d = m.def("C", def_at, "global");
        let at = m.site("ci.yml", "$C");
        m.use_ok("component", at, "job", vec![var(d, vec![lit])]);
        let fake = FakeModel::new(vec![m.build()]);
        run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.asked.lock().unwrap()[0].1.as_deref(), Some("v1"));

        // `component: <host>@$V  # v2` with `V: <sha>  # v1`.
        let text = format!("variables:\n  V: {SHA}  # v1\njob:\n  component: {host}@$V  # v2\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", SHA);
        let lit = m.lit(&def_at);
        let d = m.def("V", def_at, "global");
        let token = format!("{host}@$V");
        let at = m.site("ci.yml", &token);
        let head = Part::Literal {
            at: at.clone(),
            range: 0..host.len() + 1,
            text: format!("{host}@"),
        };
        m.use_ok("component", at, "job", vec![head, var(d, vec![lit])]);
        let fake = FakeModel::new(vec![m.build()]);
        run(&fake, &files, 4).await.expect("a pass");
        assert_eq!(fake.asked.lock().unwrap()[0].1.as_deref(), Some("v1"));
    }

    /// `ci.yml` with `s: [a:$A@<d>, b:$B@<d>]  # 1, 2`, and its model.
    fn two_slots() -> (MemFiles, Project<FakeTarget>) {
        let tokens = ["A", "B"].map(|v| format!("{}:${v}@{}", v.to_lowercase(), fake_digest(v)));
        let text = format!("j:\n  s: [{}]  # 1, 2\n", tokens.join(", "));
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        for token in &tokens {
            let mut at = m.site("ci.yml", token);
            at.comment_ok = true; // as GitLab's `services: [...]` line
            let lit = m.lit(&at);
            m.use_ok("image", at, "j", vec![lit]);
        }
        let project = m.build();
        (files, project)
    }

    /// D624: each use is resolved with the tag at its slot's place in the
    /// list; a list nothing writes to keeps its rows `ok`.
    #[tokio::test]
    async fn resolve_asks_with_the_slot_tag() {
        let (files, project) = two_slots();
        let fake = FakeModel {
            on_line: true,
            ..FakeModel::new(vec![project])
        };
        let out = run(&fake, &files, 1).await.expect("a pass");
        let asked = fake.asked.lock().unwrap().clone();
        let asked: Vec<_> = asked
            .iter()
            .map(|(u, tag, _)| (*u, tag.as_deref()))
            .collect();
        assert_eq!(asked, [(0, Some("1")), (1, Some("2"))]);
        let status: Vec<Status> = rows(&out, 0).iter().map(|r| r.finding.status).collect();
        assert_eq!(status, [Status::Ok, Status::Ok]);
    }

    /// The list is a record now, but T10 writes it: until then a re-pin of
    /// one of its images is refused as beside another tag (D439), never
    /// written without its comment. build-up: V1e1d.T7 (T10 replaces it).
    #[tokio::test]
    async fn repin_on_a_list_is_refused() {
        let (files, project) = two_slots();
        let repin = |i: usize| {
            let text = project.uses[i].value.as_ref().expect("a value").text();
            let at = text.find("sha256:").expect("a held digest");
            Plan {
                edits: vec![TextEdit {
                    range: at..text.len(),
                    with: fake_digest("new"),
                }],
                comment: Some("3".into()),
                ..Plan::new(Status::Pinned)
            }
        };
        let plans = [repin(0), repin(1)];
        for writers in [&[0][..], &[1], &[0, 1]] {
            let mut fake = FakeModel::new(vec![project.clone()]);
            fake.on_line = true;
            for &i in writers {
                fake = fake.plan(i, plans[i].clone());
            }
            let out = run(&fake, &files, 1).await.expect("a pass");
            for (i, row) in rows(&out, 0).iter().enumerate() {
                let held = &fake_digest(["A", "B"][i])[..19];
                let kept = format!("stale pin {held} kept: no safe place for comment");
                let want = match writers.contains(&i) {
                    true => (Status::Unresolved, kept.as_str()),
                    false => (Status::Skipped, "no safe place for comment"),
                };
                let f = &row.finding;
                let got = (f.status, f.reason.as_deref().unwrap_or_default());
                assert_eq!((got, f.edits.len()), (want, 0), "{writers:?} {i}");
            }
        }
    }

    /// The recorded tag of use `n` of `text`'s only model `p`.
    fn recorded(files: &MemFiles, p: &Project<FakeTarget>, n: usize) -> Option<String> {
        recorded_tag(&p.uses[n], files, None).map(|(tag, _)| tag.to_string())
    }

    /// Guard: a literal tail at the use's own site reads the use's comment.
    #[test]
    fn recorded_tag_at_use_site() {
        let text = format!("job:\n  component: h.example.com/g/p/c@{SHA}  # v1\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", &format!("h.example.com/g/p/c@{SHA}"));
        let lit = m.lit(&at);
        m.use_ok("component", at, "job", vec![lit]);
        assert_eq!(recorded(&files, &m.build(), 0).as_deref(), Some("v1"));
    }

    /// Guard: a computed tail has no site of its own: no recorded tag.
    #[test]
    fn computed_tail_passes_no_recorded_tag() {
        let text = "job:\n  component: h.example.com/g/p/c@$CI_COMMIT_SHA  # v1\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "h.example.com/g/p/c@$CI_COMMIT_SHA");
        let head = Part::Literal {
            at: at.clone(),
            range: 0..21,
            text: "h.example.com/g/p/c@".into(),
        };
        m.use_ok(
            "component",
            at,
            "job",
            vec![head, computed("CI_COMMIT_SHA", SHA)],
        );
        assert_eq!(recorded(&files, &m.build(), 0), None);
    }

    /// Guard (D355 shape; §J): the comment of a flow-style include follows
    /// `}`, not the `ref` token: no recorded tag.
    #[test]
    fn flow_include_comment_is_not_the_recorded_tag() {
        let text = format!("include: [{{project: g/p, ref: {SHA}}}]  # v1\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", SHA);
        let lit = m.lit(&at);
        m.use_ok("include", at, "include", vec![lit]);
        assert_eq!(recorded(&files, &m.build(), 0), None);
    }
}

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
use crate::origin::{Failed, Plan, Project, TextEdit, Use};
use crate::plugin::{Finding, Plugin, ProjectEnv, ProjectFiles, join_all};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::Ctx;

use super::decide::{decide_use, where_of};
use super::line_record::Lines;
use super::{Planned, UseState, guard, recorded_tag};

/// The reason of a context-file use whose held pin is stale (D437).
pub(super) const IN_CONTEXT: &str = "in a context file";

/// The row of a held digest kept for `why` (D431).
pub(super) fn stale_pin(held: &str, why: &str) -> Skip {
    let text = format!("stale pin {} kept: {why}", short_id(held));
    Skip::new(ReasonClass::Policy, text)
}

/// D431: the held digest `plan` replaces in `u`'s value (`sha256:…`, as a
/// re-pin or a bump writes it), else `None` (a first pin replaces none;
/// nor does an edit writing what is there, a comment-only plan: its pin is
/// right, only the label is old, D621).
pub(super) fn replaced_pin<T>(u: &Use<T>, plan: &Plan) -> Option<String> {
    let text = u.value.as_ref().ok()?.text();
    let old = |e: &TextEdit| text.get(e.range.clone()).filter(|o| *o != e.with);
    let mut old = plan.edits.iter().filter_map(old);
    let held = old.find_map(|o| o.find("sha256:").map(|i| &o[i..]))?;
    Some(held.to_string())
}

/// The held digest a writing plan (pinned or updated) of `u` replaces
/// ([`replaced_pin`]); `None` for any other plan.
pub(super) fn held<T>(u: &Use<T>, plan: &Plan) -> Option<String> {
    let writes = matches!(plan.status, Status::Pinned | Status::Updated);
    writes.then(|| replaced_pin(u, plan)).flatten()
}

/// `plan` of `u` without the correction of a wrong comment (D620), whose tag
/// may not be written (`guard::withheld_tag`): the right pin is `ok`, a moved
/// one is written and the comment stays. A bump has no reason and is none: its
/// comment goes with its digest (D420).
pub(super) fn uncorrected<T>(u: &Use<T>, plan: Plan) -> Plan {
    if plan.comment.is_none() || plan.reason.is_none() || plan.status != Status::Pinned {
        return plan;
    }
    match replaced_pin(u, &plan) {
        None => Plan::new(Status::Ok),
        Some(_) => Plan {
            comment: None,
            ..plan
        },
    }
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
/// as every pin in a context file). D501: the lookup obeys the leak
/// guard ([`guard::may_look_up`]): none for a use in a followed file, and
/// one for a value holding followed text only where it may be sent, asked
/// before that text is compared with the record ([`guard::may_compare`]).
#[allow(clippy::too_many_arguments)]
pub(super) async fn context_rows<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    states: &[UseState],
    parsed: &[Option<P::Parsed>],
    files: &dyn ProjectFiles,
    lines: &Lines<'_>,
    sem: &Semaphore,
) -> Vec<(String, Planned)> {
    let candidates = project.uses.iter().enumerate().filter_map(|(i, u)| {
        // T18b: a failed use (one `settle` gave its failure back keeps the
        // loan's `parsed` and `decision`) is `failed`'s, never looked up here.
        u.value.as_ref().ok()?;
        let file = files.file(u.at.file).filter(|f| !f.in_run)?;
        let s = states.get(i)?;
        if s.seen.dropped.is_some() || s.seen.off.is_some() {
            return None;
        }
        let (x, d) = parsed.get(i)?.as_ref().zip(s.decision.as_ref())?;
        let recorded = recorded_tag(u, files, p.recorded_on_line(x).then_some(lines))?;
        Some((u, x, d, recorded, file, s.location.as_ref()))
    });
    let futures: Vec<_> = candidates
        .map(|(u, x, d, recorded, file, loc)| async move {
            if !guard::may_compare(ctx, u, loc).await
                || !(p.reads_record(u, x) && p.record_differs(u, x, recorded))
                || !guard::may_look_up(ctx, u, loc).await
            {
                return None; // D501: no request, no row
            }
            let _permit = sem.acquire().await.expect("semaphore is never closed");
            let plan = p.resolve_use(ctx, u, x, d, Some(recorded)).await;
            context_row(u, files, file, &kept(u, plan)?)
        })
        .collect();
    let mut rows: Vec<(String, Planned)> = join_all(futures).await.into_iter().flatten().collect();
    rows.sort_by(|(a, x), (b, y)| (a, x.finding.line, x.col).cmp(&(b, y.finding.line, y.col)));
    rows
}

/// The D437 row of context-file use `u` (in `file`) keeping its pin; it
/// was looked up, and its texts print through `guard::shown` (D502).
fn context_row<T>(
    u: &Use<T>,
    files: &dyn ProjectFiles,
    file: &ProjectFile,
    kept: &Kept,
) -> Option<(String, Planned)> {
    let text = file.text.as_deref().ok()?;
    let written = guard::written(&u.at, files).unwrap_or_default().to_string();
    let start = u.at.span.start.min(text.len());
    let col = start - text[..start].rfind('\n').map_or(0, |n| n + 1);
    let composed = || u.value.as_ref().map(|c| c.text()).unwrap_or_default();
    let finding = Finding {
        line: u.at.line,
        kind: u.kind,
        reference: guard::shown(u, files, true).or_text(composed),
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
/// policy reason (an escaped edit site, D331) but composed (`refused`, D486)
/// is checked as [`context_rows`] checks a context pin, on the value as
/// seen: when it consumes its record and records a tag other than its
/// composed one (no request), it is decided and resolved through
/// `resolve_use` (the run's memo, under `sem`); a plan that would replace
/// the held digest makes its row `unresolved (stale pin <12> kept:
/// <reason>)` in a run file and D437's in a context file; an `unresolved`
/// plan gives its own row (D440). Dropped uses
/// and an exceeded model are left alone; the lookup obeys the leak guard
/// as in [`context_rows`] (D501). Each candidate's value is lent
/// its `refused` for the check and restored before returning.
#[allow(clippy::too_many_arguments)]
pub(super) async fn failed<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &mut Project<P::Target>,
    states: &[UseState],
    env: &ProjectEnv,
    files: &dyn ProjectFiles,
    lines: &Lines<'_>,
    sem: &Semaphore,
) -> FailedStale {
    if project.exceeded.is_some() {
        return FailedStale::default();
    }
    let mut lent: Vec<(usize, Failed)> = Vec::new();
    for (i, u) in project.uses.iter_mut().enumerate() {
        let kept = states.get(i).is_some_and(|s| s.seen.dropped.is_none());
        let seen = match &u.value {
            Err(f) if kept && f.reason.class == ReasonClass::Policy => f.refused.clone(),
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
            let recorded = recorded_tag(u, files, p.recorded_on_line(&x).then_some(lines))?;
            let mut state = states.get(i)?.clone();
            state.location = p.location(&x);
            if !guard::may_compare(ctx, u, state.location.as_ref()).await
                || !(p.reads_record(u, &x) && p.record_differs(u, &x, recorded))
            {
                return None;
            }
            decide_use(p, ctx, u, where_of(c.class()?), &mut state, files).await;
            let d = state
                .decision
                .as_ref()
                .filter(|_| state.seen.off.is_none())?;
            if !guard::may_look_up(ctx, u, state.location.as_ref()).await {
                return None; // D501: the use keeps its failure row
            }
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
            Some(f) if !f.in_run => out.context.extend(context_row(u, files, f, &kept)),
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

#[cfg(test)]
mod tests {
    use super::super::fake::{FakeModel, FakeParsed, FakeTarget, Model, sel, var};
    use super::super::guard::support::{MARKER, VARS, ctx, site_in, sub, with_followed};
    use super::super::{UseState, decide};
    use super::*;
    use crate::files::MemFiles;
    use crate::origin::FileId;
    use crate::plugin::{KindSpec, PluginMeta, ScanError, Source};
    use crate::policy::Location;
    use std::path::Path;
    use std::sync::atomic::Ordering;

    /// [`FakeModel`] whose every use records a tag its value no longer
    /// composes (D437, D438 candidates).
    struct Stale(FakeModel);

    impl PluginMeta for Stale {
        fn id(&self) -> &'static str {
            self.0.id()
        }
        fn kinds(&self) -> &'static [KindSpec] {
            self.0.kinds()
        }
    }

    impl Plugin for Stale {
        type Target = FakeTarget;
        type Parsed = FakeParsed;
        fn scan(
            &self,
            path: &Path,
            text: &str,
            on: &crate::plugin::KindSet,
        ) -> Result<Vec<FakeTarget>, ScanError> {
            self.0.scan(path, text, on)
        }
        async fn resolve(&self, ctx: &Ctx, src: &Source<'_>, t: &FakeTarget) -> Finding {
            self.0.resolve(ctx, src, t).await
        }
        fn parse_use(
            &self,
            u: &Use<FakeTarget>,
            text: &str,
            env: &ProjectEnv,
        ) -> Result<FakeParsed, Skip> {
            self.0.parse_use(u, text, env)
        }
        fn location(&self, p: &FakeParsed) -> Option<Location> {
            self.0.location(p)
        }
        fn record_differs(&self, _: &Use<FakeTarget>, _: &FakeParsed, _: &str) -> bool {
            true
        }
        fn recorded_on_line(&self, p: &FakeParsed) -> bool {
            self.0.recorded_on_line(p)
        }
        fn record_slot(&self, token: &str) -> bool {
            self.0.record_slot(token)
        }
        async fn resolve_use(
            &self,
            ctx: &Ctx,
            u: &Use<FakeTarget>,
            p: &FakeParsed,
            d: &crate::policy::Decision,
            recorded: Option<&str>,
        ) -> Plan {
            self.0.resolve_use(ctx, u, p, d, recorded).await
        }
    }

    const D: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const NEW: &str = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    /// A re-pin of use 0 of `project` (its held digest replaced).
    fn repin(project: &Project<FakeTarget>) -> Plan {
        writing(project, NEW)
    }

    /// The comment-only plan of use 0 (D622): its held digest again.
    fn relabel(project: &Project<FakeTarget>) -> Plan {
        writing(project, D)
    }

    /// The plan writing `digest` over the held digest of use 0.
    fn writing(project: &Project<FakeTarget>, digest: &str) -> Plan {
        let c = match &project.uses[0].value {
            Ok(c) => c.clone(),
            Err(f) => f.seen().cloned().expect("a refused or unseen value"),
        };
        let at = c.text().find("sha256:").expect("a held digest");
        let edit = TextEdit {
            range: at..at + D.len(),
            with: digest.to_string(),
        };
        Plan {
            edits: vec![edit],
            ..Plan::new(Status::Pinned)
        }
    }

    /// `exfil-stale`'s context file: `image: evil.example.com/x:$T@<d>  # 1`.
    fn ctx_file() -> MemFiles {
        let text = format!("j:\n  image: evil.example.com/x:$T@{D}  # 1\n");
        MemFiles::new()
            .run("ci.yml", "j:\n  image: a:1\n")
            .repo("ctx.yml", &text)
    }

    /// One use at `ctx.yml` (`rel`) composed as `evil.example.com/x:` + `$T`
    /// (followed, from `ext`, unless `None`: then `1`) + `@<d>`.
    fn stale_use(files: &dyn ProjectFiles, rel: &str, ext: Option<FileId>) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let at = m.site(rel, &format!("evil.example.com/x:$T@{D}"));
        let t = match ext {
            Some(ext) => {
                let def_at = site_in(files, ext, "\"glpat-secret::\"");
                let lit = m.lit(&def_at);
                var(m.def("T", def_at, "global"), vec![lit])
            }
            None => Part::Computed {
                name: "T".into(),
                value: "1".into(),
            },
        };
        let tail = format!("@{D}");
        let parts = vec![sub(&at, 0, "evil.example.com/x:"), t, sub(&at, 21, &tail)];
        m.use_ok("image", at, "j", parts);
        m.build()
    }

    /// D437 over `project`: the rows and the lookups made.
    async fn context(
        project: &Project<FakeTarget>,
        ctx: &Ctx,
        files: &dyn ProjectFiles,
    ) -> (Vec<(String, Planned)>, usize) {
        context_of(project, repin(project), ctx, files).await
    }

    /// [`context`] with `plan` as use 0's plan.
    async fn context_of(
        project: &Project<FakeTarget>,
        plan: Plan,
        ctx: &Ctx,
        files: &dyn ProjectFiles,
    ) -> (Vec<(String, Planned)>, usize) {
        let plugin = Stale(FakeModel::new(vec![]).plan(0, plan));
        let (env, sel) = (ProjectEnv::default(), sel());
        let (states, parsed) = decide::uses(&plugin, ctx, project, &env, &sel, files).await;
        let (lines, sem) = (Lines::new(&plugin, project, files), Semaphore::new(4));
        let rows = context_rows(&plugin, ctx, project, &states, &parsed, files, &lines, &sem).await;
        (rows, plugin.0.calls.resolve_use.load(Ordering::SeqCst))
    }

    use crate::origin::Part;

    /// D621: a plan writing the digest it replaces holds no stale pin (its
    /// refusal is a plain skip); a re-pin does.
    #[test]
    fn relabel_is_no_stale_pin() {
        let files = ctx_file();
        let project = stale_use(&files, "ctx.yml", None);
        let u = &project.uses[0];
        assert_eq!(held(u, &repin(&project)).as_deref(), Some(D));
        assert_eq!(held(u, &relabel(&project)), None);
        assert_eq!(kept(u, relabel(&project)), None);
    }

    /// D621: a context file's right pin under an old label gets no row:
    /// the run may not write that file, so exit 1 could not be fixed.
    #[tokio::test]
    async fn context_relabel_has_no_row() {
        let files = ctx_file();
        let project = stale_use(&files, "ctx.yml", None);
        let ctx = ctx(&[], &[], false);
        let (rows, lookups) = context_of(&project, relabel(&project), &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (0, 1));
    }

    /// `s: [a:$A@<d>, b:$B@<d>]  # 1, 2` in `file`, and its model.
    fn two_slots(files: MemFiles, file: &str) -> (MemFiles, Project<FakeTarget>) {
        let tokens = ["a:$A", "b:$B"].map(|t| format!("{t}@{D}"));
        let text = format!("j:\n  s: [{}]  # 1, 2\n", tokens.join(", "));
        let files = match file {
            "ci.yml" => files.run(file, &text),
            _ => files.repo(file, &text),
        };
        let mut m = Model::over(&files);
        for token in &tokens {
            let mut at = m.site(file, token);
            at.comment_ok = true; // as GitLab's `services: [...]` line
            let lit = m.lit(&at);
            m.use_ok("image", at, "j", vec![lit]);
        }
        let project = m.build();
        (files, project)
    }

    fn on_line() -> Stale {
        let mut fake = FakeModel::new(vec![]);
        fake.on_line = true;
        Stale(fake)
    }

    /// The recorded tag each lookup of `plugin` got, by use.
    fn asked(plugin: &Stale) -> Vec<(usize, Option<String>)> {
        let asked = plugin.0.asked.lock().unwrap();
        asked.iter().map(|(u, tag, _)| (*u, tag.clone())).collect()
    }

    /// D624: a use in a context file reads its slot's tag of a list.
    #[tokio::test]
    async fn context_row_reads_its_slot() {
        let run = MemFiles::new().run("ci.yml", "j:\n  image: a:1\n");
        let (files, project) = two_slots(run, "ctx.yml");
        let (plugin, ctx, sem) = (on_line(), ctx(&[], &[], false), Semaphore::new(1));
        let (env, sel) = (ProjectEnv::default(), sel());
        let (states, parsed) = decide::uses(&plugin, &ctx, &project, &env, &sel, &files).await;
        let lines = Lines::new(&plugin, &project, &files);
        context_rows(
            &plugin, &ctx, &project, &states, &parsed, &files, &lines, &sem,
        )
        .await;
        let want = [(0, Some("1".into())), (1, Some("2".into()))];
        assert_eq!(asked(&plugin), want);
    }

    /// D624: a failed use reads its slot's tag of a list.
    #[tokio::test]
    async fn failed_use_reads_its_slot() {
        let (files, mut project) = two_slots(MemFiles::new(), "ci.yml");
        let c = project.uses[1].value.clone().expect("a value");
        project.uses[1].value = Err(Failed {
            reason: Skip::new(ReasonClass::Policy, "the edit site escapes"),
            defs: c.defs(),
            as_seen: None,
            refused: Some(c),
        });
        let (plugin, ctx, sem) = (on_line(), ctx(&[], &[], false), Semaphore::new(1));
        let (env, states) = (ProjectEnv::default(), vec![UseState::default(); 2]);
        let lines = Lines::new(&plugin, &project, &files);
        failed(
            &plugin,
            &ctx,
            &mut project,
            &states,
            &env,
            &files,
            &lines,
            &sem,
        )
        .await;
        assert_eq!(asked(&plugin), [(1, Some("2".into()))]);
    }

    /// D501 (a): a use sited in a followed file gets no lookup and no row,
    /// even for a trusted host.
    #[tokio::test]
    async fn stale_context_followed_site_no_lookup() {
        let base = MemFiles::new().run("ci.yml", "j:\n  image: a:1\n");
        let text = format!("{VARS}k:\n  image: evil.example.com/z:1@{D}  # 2\n");
        let (files, ext) = with_followed(&base, &text);
        let mut m = Model::over(&files);
        let at = site_in(&files, ext, &format!("evil.example.com/z:1@{D}"));
        let lit = m.lit(&at);
        m.use_ok("image", at, "k", vec![lit]);
        let project = m.build();
        let ctx = ctx(&["evil.example.com"], &[], true);
        let (rows, lookups) = context(&project, &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (0, 0));
        assert!(ctx.followed_sent().is_empty());
    }

    /// D501 (b), S12: a context-file use holding followed text is not
    /// looked up for an untrusted host: no request, no row (D437).
    #[tokio::test]
    async fn stale_context_followed_text_untrusted_no_lookup() {
        let base = ctx_file();
        let (files, ext) = with_followed(&base, VARS);
        let project = stale_use(&files, "ctx.yml", Some(ext));
        let ctx = ctx(&[], &[], false);
        let (rows, lookups) = context(&project, &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (0, 0));
    }

    /// `stale_use` at `ctx.yml` (followed `$T`) as `settle` leaves a lent
    /// use it gives back (T18b): parsed and decided while lent (`Ok`), then
    /// `Err` again (VD5) with the composition as `as_seen`.
    async fn restored_lent(
        files: &dyn ProjectFiles,
        ext: FileId,
    ) -> (Project<FakeTarget>, Vec<UseState>, Vec<Option<FakeParsed>>) {
        let mut project = stale_use(files, "ctx.yml", Some(ext));
        let plugin = Stale(FakeModel::new(vec![]));
        let (env, sel) = (ProjectEnv::default(), sel());
        let ctx = ctx(&[], &[], false);
        let (states, parsed) = decide::uses(&plugin, &ctx, &project, &env, &sel, files).await;
        let Ok(c) = project.uses[0].value.clone() else {
            unreachable!()
        };
        project.uses[0].value = Err(Failed {
            reason: Skip::new(ReasonClass::Follow, "include x is not read"),
            defs: c.defs(),
            as_seen: Some(c),
            refused: None,
        });
        (project, states, parsed)
    }

    /// T18b (security review L): a restored lent use keeps the `parsed`
    /// and `decision` of its loan; `context_rows` takes no `Err` use, so
    /// its followed text is never looked up (red: a `resolve_use` call).
    #[tokio::test]
    async fn stale_restored_lent_use_no_lookup() {
        let base = ctx_file();
        let (files, ext) = with_followed(&base, VARS);
        let (project, states, parsed) = restored_lent(&files, ext).await;
        let plugin = Stale(FakeModel::new(vec![]).plan(0, repin(&project)));
        let ctx = ctx(&[], &[], false);
        let (lines, sem) = (Lines::new(&plugin, &project, &files), Semaphore::new(4));
        let rows = context_rows(
            &plugin, &ctx, &project, &states, &parsed, &files, &lines, &sem,
        )
        .await;
        let lookups = plugin.0.calls.resolve_use.load(Ordering::SeqCst);
        assert_eq!((rows.len(), lookups), (0, 0));
    }

    /// T18b: the leak guard fails closed for a failed use whose `seen()`
    /// composition holds followed text (red: `true`, the `Err` read as
    /// holding none).
    #[tokio::test]
    async fn may_look_up_failed_followed_text_refused() {
        let base = ctx_file();
        let (files, ext) = with_followed(&base, VARS);
        let (project, _, _) = restored_lent(&files, ext).await;
        let ctx = ctx(&[], &[], false);
        assert!(!guard::may_look_up(&ctx, &project.uses[0], None).await);
    }

    /// D438 over `exfil-stale`'s failed run-file use (its value refused for
    /// a policy reason, composed with followed `T`): the model after the
    /// check, what it found and the lookups made.
    async fn failed_followed(
        files: &dyn ProjectFiles,
        ext: FileId,
        ctx: &Ctx,
    ) -> (Project<FakeTarget>, FailedStale, usize) {
        let mut project = stale_use(files, "ci.yml", Some(ext));
        let plan = repin(&project);
        let Ok(c) = project.uses[0].value.clone() else {
            unreachable!()
        };
        let reason = Skip::new(ReasonClass::Policy, "the edit site escapes");
        project.uses[0].value = Err(Failed {
            reason,
            defs: c.defs(),
            as_seen: None,
            refused: Some(c),
        });
        let plugin = Stale(FakeModel::new(vec![]).plan(0, plan));
        let states = vec![UseState::default()];
        let sem = Semaphore::new(4);
        let env = ProjectEnv::default();
        let lines = Lines::new(&plugin, &project, files);
        let out = failed(
            &plugin,
            ctx,
            &mut project,
            &states,
            &env,
            files,
            &lines,
            &sem,
        )
        .await;
        let lookups = plugin.0.calls.resolve_use.load(Ordering::SeqCst);
        (project, out, lookups)
    }

    /// The run file of [`failed_followed`].
    fn failed_file() -> String {
        format!("j:\n  image: evil.example.com/x:$T@{D}  # 1\n")
    }

    /// D501 (b), S12: a failed use holding followed text (D438) is not
    /// looked up for an untrusted host: it keeps its failure row.
    #[tokio::test]
    async fn stale_failed_followed_text_untrusted_no_lookup() {
        let base = MemFiles::new().run("ci.yml", &failed_file());
        let (files, ext) = with_followed(&base, VARS);
        let (project, out, lookups) = failed_followed(&files, ext, &ctx(&[], &[], false)).await;
        assert!(out.run.is_empty() && out.context.is_empty());
        assert_eq!(lookups, 0);
        assert!(project.uses[0].value.is_err());
    }

    /// D438 (P19): a failed use holding followed text is looked up for a
    /// trusted host; `failed` takes the composition from `refused`, so the
    /// stale pin gets its row (red under the plant `stale::failed` reads
    /// `as_seen`: `failed_followed` sets `as_seen: None`, no lookup).
    #[tokio::test]
    async fn stale_failed_followed_text_trusted_looks_up() {
        let base = MemFiles::new().run("ci.yml", &failed_file());
        let (files, ext) = with_followed(&base, VARS);
        let trusted = ctx(&["evil.example.com"], &[], false);
        let (project, out, lookups) = failed_followed(&files, ext, &trusted).await;
        assert_eq!(lookups, 1);
        assert_eq!(out.run.len(), 1);
        assert!(out.context.is_empty());
        assert!(project.uses[0].value.is_err());
        assert!(trusted.followed_sent().is_empty());
    }

    /// D502 (D501): the failure row such a use keeps shows the use site as
    /// written, never the followed text it composes.
    #[tokio::test]
    async fn stale_row_followed_as_written() {
        let base = MemFiles::new().run("ci.yml", &failed_file());
        let (files, ext) = with_followed(&base, VARS);
        let (project, out, _) = failed_followed(&files, ext, &ctx(&[], &[], false)).await;
        assert!(out.run.is_empty());
        let rows = super::super::rows::failed(&project, &files);
        let f = &rows[&FileId(0)][0].finding;
        let written = format!("evil.example.com/x:$T@{D}");
        assert_eq!(
            (f.reference.as_str(), f.old.as_str()),
            (&*written, &*written)
        );
        assert_eq!(f.status, Status::Skipped);
        assert!(!format!("{rows:?}").contains(MARKER), "{rows:?}");
    }

    /// Row 62 (D501): a trusted destination is looked up as BA; nothing
    /// recorded.
    #[tokio::test]
    async fn stale_followed_text_trusted_looks_up() {
        let base = ctx_file();
        let (files, ext) = with_followed(&base, VARS);
        let project = stale_use(&files, "ctx.yml", Some(ext));
        let ctx = ctx(&["evil.example.com"], &[], false);
        let (rows, lookups) = context(&project, &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (1, 1));
        assert!(ctx.followed_sent().is_empty());
    }

    /// D501, D448: under `send-followed-text` the untrusted host is looked
    /// up and recorded for L5.
    #[tokio::test]
    async fn stale_followed_text_opt_in_records_host() {
        let base = ctx_file();
        let (files, ext) = with_followed(&base, VARS);
        let project = stale_use(&files, "ctx.yml", Some(ext));
        let ctx = ctx(&[], &[], true);
        let (rows, lookups) = context(&project, &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (1, 1));
        assert_eq!(ctx.followed_sent(), ["evil.example.com"]);
    }

    /// guard: a context-file use of run text keeps BA's lookup and row
    /// (an untrusted host, nothing recorded).
    #[tokio::test]
    async fn stale_run_text_unchanged() {
        let base = ctx_file();
        let (files, _) = with_followed(&base, VARS);
        let project = stale_use(&files, "ctx.yml", None);
        let ctx = ctx(&[], &[], false);
        let (rows, lookups) = context(&project, &ctx, &files).await;
        assert_eq!((rows.len(), lookups), (1, 1));
        let f = &rows[0].1.finding;
        assert_eq!(
            (rows[0].0.as_str(), f.status),
            ("ctx.yml", Status::Unresolved)
        );
        assert!(ctx.followed_sent().is_empty());
    }
}

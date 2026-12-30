//! Step 6 of the pass (V §5.4, §5.5; D398): the representative's plan
//! routed through every use of its group to the edit site, and the
//! comment written at the version part's scalar. Lane T.

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::{Splice, comment_insert, tag_token, version_comment};
use crate::git::is_commit_sha;
use crate::origin::{FileId, Plan, Project, Site, TextEdit, Use};
use crate::plugin::{Plugin, ProjectFiles};
use crate::report::{ReasonClass, Skip, Status};
use crate::text::LineIndex;

use super::line_record::{Line, LinePlace, Lines, Said, Slot, Unit, after};
use super::merge::{in_file, token_after};
use super::site_edit::{NO_COMMENT, ONE_TAG};
use super::{GroupPlan, Routed, guard, site_edit, stale};

/// Step 6 (D398; §F.12): one `Routed` per resolved group; `plans` holds
/// `(group index, the representative's plan)`. A plan that writes is
/// routed through every use of its group, its comment written at the
/// edit site; a refusal sets the row and plan and keeps no splice (a
/// re-pin's policy refusal names the stale pin, D438). The comments of
/// one line are settled last ([`Settle::per_line`]), which also says whose
/// tags share one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edits<P: Plugin>(
    p: &P,
    project: &Project<P::Target>,
    parsed: &[Option<P::Parsed>],
    groups: &[GroupPlan],
    plans: Vec<(usize, Plan)>,
    files: &dyn ProjectFiles,
    records: &Lines<'_>,
    foreign: &BTreeSet<(FileId, usize)>,
) -> (Vec<Routed>, Vec<Unit>) {
    let mut lines = BTreeMap::new();
    let one = |(group, plan): (usize, Plan)| {
        let gp = &groups[group];
        let routed = match gp.anyway.is_empty() {
            true => route(project, gp, &plan, files, records, &mut lines),
            // A site group (C1, C3): the pin and its tag; an `Error` refusal
            // is internal.
            false => (site_edit::route(project, gp, &plan, files, foreign))
                .map(|s| match s {
                    Some((pin, tag)) => (vec![pin], Some(Comment::Tag(tag))),
                    None => (Vec::new(), None),
                })
                .map_err(|s| match s.class {
                    ReasonClass::Error => Refusal::Internal(s),
                    _ => Refusal::Skip(s),
                }),
        };
        let (splices, comment) = match routed {
            Ok(routed) => routed,
            Err(why) => return (refused(project, groups, group, &plan, why), None),
        };
        debug_assert!(
            (splices.iter()).all(|(f, _)| files.file(*f).is_some_and(|f| f.in_run)),
            "a resolved group edits a context file"
        );
        let row = None;
        let r = Routed {
            group,
            plan,
            splices,
            row,
        };
        (r, comment)
    };
    let mut out: Vec<Commented> = plans.into_iter().map(one).collect();
    let pass = Settle {
        p,
        project,
        parsed,
        groups,
        files,
        records,
    };
    let units = pass.per_line(&mut out);
    (out.into_iter().map(|(r, _)| r).collect(), units)
}

/// What a group writes at the end of its line (§F.6): a comment of its own
/// (a component, an include, a re-pin without a record on its line), or its
/// tag in the line's record.
#[derive(Clone, Debug, PartialEq)]
enum Comment {
    Own(Splice),
    Tag(String),
}

/// A routed group and what it writes at the end of its line.
type Commented = (Routed, Option<Comment>);

/// A group's splices, an own comment among them, and what it writes at the
/// end of its line.
type Written = (Vec<(FileId, Splice)>, Option<Comment>);

/// What settles the comments of the lines the routed groups write.
struct Settle<'a, P: Plugin> {
    p: &'a P,
    project: &'a Project<P::Target>,
    parsed: &'a [Option<P::Parsed>],
    groups: &'a [GroupPlan],
    files: &'a dyn ProjectFiles,
    records: &'a Lines<'a>,
}

impl<P: Plugin> Settle<'_, P> {
    /// The comments of one line (D418, D625, D626; S55 H1, S72–S75), keyed
    /// by the edit site's line. Equal replacements of one recorded comment
    /// by groups that own it (components) collapse to one, different ones
    /// are each refused. The tags of re-pins and first pins (site groups)
    /// make one comment, written once, whole ([`Settle::comment`]; the first
    /// writer holds it); where it has no safe place they are refused, as is
    /// a first pin whose own token has none. First pins that cannot join, or
    /// that N2 drops beside a refused one, stop no re-pin. The groups whose
    /// tags make one planned comment are the units.
    fn per_line(&self, out: &mut [Commented]) -> Vec<Unit> {
        let mut of_use = vec![None; self.project.uses.len()];
        let mut lines: BTreeMap<LinePlace, Vec<usize>> = BTreeMap::new();
        for (k, (r, c)) in out.iter().enumerate() {
            let group = &self.groups[r.group].group;
            group.uses.iter().for_each(|&i| of_use[i] = Some(k));
            if c.is_some() || self.is_site(r) {
                let place = (group.site.file, group.site.line);
                lines.entry(place).or_default().push(k);
            }
        }
        let mut units = Vec::new();
        for members in lines.into_values() {
            let owns = |k: &usize| matches!(out[*k].1, Some(Comment::Own(_)));
            let (own, tags): (Vec<usize>, Vec<usize>) = members.into_iter().partition(owns);
            self.own_comments(out, &own);
            units.extend(self.tags(out, &tags, !own.is_empty(), &of_use));
        }
        units
    }

    /// The comments groups own on one line: equal replacements collapse to
    /// the first's, different ones are refused.
    fn own_comments(&self, out: &mut [Commented], members: &[usize]) {
        let replaces = |k: &usize| matches!(&out[*k].1, Some(Comment::Own(s)) if s.start < s.end);
        let members: Vec<usize> = members.iter().copied().filter(replaces).collect();
        match members.windows(2).all(|w| out[w[0]].1 == out[w[1]].1) {
            true => members.iter().skip(1).for_each(|&k| drop_own(&mut out[k])),
            false => self.refuse(out, &members, NO_COMMENT),
        }
    }

    /// The tags of one line's re-pins and first pins as its one comment, no
    /// place for it when it is `owned`; `members` holds the refused first
    /// pins too. Whose tags share the comment, when it is edited.
    fn tags(
        &self,
        out: &mut [Commented],
        members: &[usize],
        owned: bool,
        of_use: &[Option<usize>],
    ) -> Option<Unit> {
        let site = |r: &Routed| &self.groups[r.group].group.site;
        let has_place = |k: &usize| {
            let site = site(&out[*k].0);
            text_of(self.files, site.file).is_some_and(|text| site_edit::has_place(site, text))
        };
        let tags = members.iter().copied().filter(|&k| out[k].1.is_some());
        let (tags, none): (Vec<usize>, Vec<usize>) = tags.partition(has_place);
        self.refuse(out, &none, NO_COMMENT);
        let settled = |out: &[Commented], tags: &[usize]| {
            let &first = tags.first().filter(|_| !owned)?;
            let site = site(&out[first].0);
            let (splice, unit) = self.comment(site, out, of_use)?;
            Some((first, splice.map(|s| ((site.file, s), unit))))
        };
        let mut all = settled(out, &tags);
        let pin = |k: &usize| self.is_site(&out[*k].0);
        let (pins, repins): (Vec<usize>, Vec<usize>) = tags.iter().partition(|k| pin(k));
        let refused = members.iter().any(|k| pin(k) && out[*k].0.row.is_some());
        if !pins.is_empty() && !repins.is_empty() && (refused || all.is_none()) {
            self.refuse(out, &pins, NO_COMMENT);
            all = settled(out, &repins);
        }
        let Some((first, planned)) = all else {
            self.refuse(out, &pins, NO_COMMENT);
            // A re-pin's tag goes into a record: only one tag over several
            // images may not be known for one of them (D625, D636).
            self.refuse(out, &repins, if owned { NO_COMMENT } else { ONE_TAG });
            return None;
        };
        let (splice, unit) = planned?;
        out[first].0.splices.push(splice);
        (unit.len() > 1).then_some(unit)
    }

    /// `r` is a site group's (C1): a first pin, resolved anyway.
    fn is_site(&self, r: &Routed) -> bool {
        !self.groups[r.group].anyway.is_empty()
    }

    /// The splice of the comment on `site`'s line once `out` is written
    /// (no splice: it says so already): in place of its record, else at
    /// the line's end by `site_edit::comment`'s rules. `None`: a slot's tag
    /// is not known, or a comment there is no record of the slots (a note).
    /// With the groups whose tags it names.
    fn comment(
        &self,
        site: &Site,
        out: &[Commented],
        of_use: &[Option<usize>],
    ) -> Option<(Option<Splice>, Unit)> {
        let line = self.records.line(site)?;
        let text = text_of(self.files, site.file)?;
        let (tags, unit) = self.after(line, out, of_use)?;
        let Some(tags) = tags else {
            return Some((None, unit));
        };
        let splice = match &line.said {
            Said::Record { body, .. } => {
                let same = text.get(body.clone())? == tags;
                (!same).then(|| Splice::replace(body.start, body.end, tags))
            }
            Said::Note if !line.slots.is_empty() => return None,
            Said::Nothing | Said::Note => site_edit::comment(site, text, &tags).ok()?,
        };
        Some((splice, unit))
    }

    /// What the comment of `line` says once `out` is written (D625), of tag
    /// tokens only (D78). Its slots are those its tokens then are, so a pin
    /// this run adds counts. With the groups that write and whose tag it
    /// takes from what they write, not from the record. No tags: they are the
    /// same slots, and what is written for each is what it records, so the
    /// comment stays, whatever the others' tags are (D636).
    fn after(
        &self,
        line: &Line<'_>,
        out: &[Commented],
        of_use: &[Option<usize>],
    ) -> Option<(Option<String>, Unit)> {
        // D637: followed text of a use that was not looked up (the leak
        // guard) is not known, else the row would tell whether the comment
        // names it.
        let followed = |i: usize| {
            let value = self.project.uses[i].value.as_ref();
            value.is_ok_and(|c| guard::followed(c).is_some())
        };
        let followed_tag = |i: usize, tag: &Option<String>| {
            let value = self.project.uses[i].value.as_ref().ok();
            let in_tag = value.zip(tag.as_deref());
            in_tag.is_some_and(|(c, tag)| !guard::followed_in_tag(c, tag).is_empty())
        };
        let composed = |i: usize| {
            self.project.uses[i].value.as_ref().ok()?;
            if of_use[i].is_none() && followed(i) {
                return None;
            }
            self.p.composed_tag(self.parsed.get(i)?.as_ref()?)
        };
        let composed: Vec<_> = line.uses.iter().map(|&i| composed(i)).collect();
        let mut slots: BTreeMap<usize, Slot<'_>> = BTreeMap::new();
        let mut unit = Unit::new();
        for (&i, composed) in line.uses.iter().zip(&composed) {
            #[cfg(test)]
            super::steps::tick();
            let at = &self.project.uses[i].at;
            let routed = of_use[i].map(|k| &out[k]);
            let edits = routed.iter().flat_map(|(r, _)| in_file(r, at.file));
            let token = token_after(text_of(self.files, at.file)?, &at.span, edits)?;
            if !self.p.record_slot(&token) {
                continue;
            }
            let old = line.slots.binary_search(&at.span.start).is_ok();
            let right = |r: &Routed| {
                r.row.is_none() && matches!(r.plan.status, Status::Ok | Status::Pinned)
            };
            let slot = Slot {
                old,
                write: routed.and_then(|(_, c)| match c {
                    Some(Comment::Tag(tag)) => Some(&**tag),
                    _ => None,
                }),
                item: self.records.recorded(at).filter(|_| old),
                composed: composed.as_deref(),
                // D637: nor is it written beside the image it belongs to.
                current: routed.is_some_and(|(r, _)| right(r)) && !followed_tag(i, composed),
            };
            let writer = routed.filter(|(r, _)| !r.splices.is_empty());
            let writer = writer.filter(|_| slot.write.is_some() || slot.item.is_none());
            unit.extend(writer.map(|(r, _)| r.group));
            // A token jobs share is one slot: what they agree on.
            let shared = slots.entry(at.span.start).or_insert(slot);
            shared.write = shared.write.or(slot.write);
            shared.composed = shared.composed.filter(|_| shared.composed == slot.composed);
            shared.current &= slot.current;
        }
        let kept = |s: &Slot<'_>| s.write.is_none_or(|tag| s.item == Some(tag));
        if slots.keys().eq(&line.slots) && slots.values().all(kept) {
            return Some((None, Unit::new()));
        }
        let slots: Vec<Slot<'_>> = slots.into_values().collect();
        let single = matches!(&line.said, Said::Record { items, .. } if items.len() == 1);
        let tags = after(&slots, single)?;
        (tags.split(", ").all(tag_token)).then_some((Some(tags), unit))
    }

    /// The groups `members` have no place for their comment (`why`): none of
    /// them writes.
    fn refuse(&self, out: &mut [Commented], members: &[usize], why: &'static str) {
        for &k in members {
            let (r, c) = &mut out[k];
            let why = Refusal::Skip(Skip::new(ReasonClass::Policy, why));
            *r = refused(self.project, self.groups, r.group, &r.plan, why);
            *c = None;
        }
    }
}

/// `r` leaves the comment it owns to another group writing the same one.
fn drop_own((r, c): &mut Commented) {
    if let Some(Comment::Own(own)) = c {
        r.splices.retain(|(_, s)| s != own);
    }
}

fn no_place() -> Skip {
    Skip::new(ReasonClass::Policy, site_edit::NO_COMMENT)
}

/// Group `group` refused `why` instead of writing `plan`. D438 (spot check 3
/// L-pre, D431's rule): a policy refusal of a plan that replaces a held
/// digest (`stale::held` of the representative: a bump or a moved re-pin)
/// keeps a pin its tag no longer serves, so it is `unresolved (stale pin
/// <12> kept: <why>)`, never a quiet skip; a first pin's stays `skipped`.
fn refused<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    group: usize,
    plan: &Plan,
    why: Refusal,
) -> Routed {
    let held = groups[group]
        .rep
        .and_then(|i| stale::held(&project.uses[i], plan));
    let (plan, row) = match (why, held) {
        (Refusal::Skip(s), Some(held)) => {
            let s = stale::stale_pin(&held, &s.text);
            (Plan::unresolved(s.clone()), s)
        }
        (Refusal::Skip(s), None) => (Plan::skipped(s.clone()), s),
        (Refusal::Internal(s), _) => (Plan::unresolved(s.clone()), s),
    };
    let splices = Vec::new();
    Routed {
        group,
        plan,
        splices,
        row: Some(row),
    }
}

/// Why a group's plan is not written: a policy skip or an internal error.
enum Refusal {
    Skip(Skip),
    Internal(Skip),
}

fn internal(text: &str) -> Refusal {
    Refusal::Internal(Skip::new(ReasonClass::Error, format!("internal: {text}")))
}

/// The splices of `plan` for group `g`: the same for every use, else
/// `internal: uses route differently` (V §5.4 step 6); with its own comment
/// splice among them, or the tag it writes in the line's record.
fn route<T>(
    project: &Project<T>,
    g: &GroupPlan,
    plan: &Plan,
    files: &dyn ProjectFiles,
    records: &Lines<'_>,
    lines: &mut BTreeMap<FileId, LineIndex>,
) -> Result<Written, Refusal> {
    let writes = matches!(plan.status, Status::Pinned | Status::Updated);
    if !writes || plan.edits.is_empty() && plan.comment.is_none() {
        return Ok((Vec::new(), None));
    }
    let site = &g.group.site;
    let text = text_of(files, site.file);
    let token = text.and_then(|t| t.get(site.span.clone()));
    if token.is_some_and(has_escape) {
        let s = Skip::new(ReasonClass::Policy, ESCAPES);
        return Err(Refusal::Skip(s));
    }
    let mut first: Option<Vec<(FileId, Splice)>> = None;
    for &i in &g.group.uses {
        let splices = use_splices(&project.uses[i], &plan.edits, files)?;
        match &first {
            None => first = Some(splices),
            Some(f) if *f == splices => {}
            Some(_) => return Err(internal("uses route differently")),
        }
    }
    let (mut splices, mut written) = (first.unwrap_or_default(), None);
    if let Some(t) = &plan.comment {
        let old = recorded(project, g, &plan.edits, records);
        let shared = shares_line(project, site);
        let lines = text.map(|text| {
            (
                text,
                &*lines
                    .entry(site.file)
                    .or_insert_with(|| LineIndex::new(text)),
            )
        });
        written = comment(site, lines, t, old, shared)?;
        if let Some(Comment::Own(c)) = &written {
            splices.push((site.file, c.clone()));
        }
    }
    Ok((splices, written))
}

/// Another use's token ends on `site`'s line (T26c).
fn shares_line<T>(project: &Project<T>, site: &Site) -> bool {
    (project.uses.iter().map(|u| &u.at))
        .any(|at| at.file == site.file && at.line == site.line && at.span != site.span)
}

/// What a re-pin replaces whose tag a comment records.
#[derive(Clone, Copy, PartialEq)]
enum Old {
    Commit,
    /// A digest; `record`: its line's comment is a record (D624).
    Digest {
        record: bool,
    },
}

/// Whether the comment after the version part is the tag `edits` re-pin
/// (gitlab-ci `policy.rs` `current`): they replace a commit, or a digest
/// at the group's own site whose tail is the use's own scalar (an anyway
/// pin, D420, S62); after any other token it is user text (`None`).
fn recorded<T>(
    project: &Project<T>,
    g: &GroupPlan,
    edits: &[TextEdit],
    records: &Lines<'_>,
) -> Option<Old> {
    let u = g.rep.map(|i| &project.uses[i])?;
    let c = u.value.as_ref().ok()?;
    let text = c.text();
    let replaces = |is: &dyn Fn(&str) -> bool| {
        let old = |e: &TextEdit| text.get(e.range.clone());
        edits.iter().any(|e| old(e).is_some_and(is))
    };
    if replaces(&is_commit_sha) {
        return Some(Old::Commit);
    }
    let digest = replaces(&|old| old.starts_with("sha256:"));
    let line = records.line(&u.at).map(|line| &line.said);
    let record = matches!(line, Some(Said::Record { .. }));
    (digest && u.own_tail() && u.at == g.group.site).then_some(Old::Digest { record })
}

/// The edit writing `t` on the line of the edit site, the composed tail
/// leaf (the site the recorded tag is read at), by the per-file rule
/// (gitlab-ci `policy.rs` `written`), so both paths write the same bytes:
/// the version comment there is replaced when it is the tag of the commit
/// re-pinned (`old`; `None` when it already reads `t`: no splice), a
/// digest's tag goes into the line's record; else `  # t` is appended, also
/// after a foreign comment (user text is never dropped). An `old` without
/// a record on a line another use's token shares (`shared`) gets none
/// (T26c). Not `trailing_comment`: it refuses every line that holds a `#`.
fn comment(
    site: &Site,
    text: Option<(&str, &LineIndex)>,
    t: &str,
    old: Option<Old>,
    shared: bool,
) -> Result<Option<Comment>, Refusal> {
    let (line, end) = (site.line, site.span.end);
    let no_place = || Refusal::Skip(no_place());
    let (text, lines) = text.filter(|_| site.comment_ok).ok_or_else(no_place)?;
    let recorded = version_comment(text, lines, line, end);
    match (old, recorded) {
        (Some(Old::Digest { record: true }), _) => Ok(Some(Comment::Tag(t.to_string()))),
        (Some(Old::Commit), Some(r)) if text[r.clone()] == *t => Ok(None),
        (Some(Old::Commit), Some(r)) => Ok(Some(Comment::Own(Splice::replace(r.start, r.end, t)))),
        // T26c (checkpoint 3 L1): an anyway pin's first comment would
        // become the other token's recorded tag too.
        (Some(_), _) if shared => Ok(None),
        _ => comment_insert(lines, line, end, t)
            .map(|c| Some(Comment::Own(c)))
            .ok_or_else(no_place),
    }
}

/// `edits` through one use: `Composed::splice`, or `Use::splice_end` for an
/// insertion at the end of a value whose tail is the use's own token.
fn use_splices<T>(
    u: &Use<T>,
    edits: &[TextEdit],
    files: &dyn ProjectFiles,
) -> Result<Vec<(FileId, Splice)>, Refusal> {
    let Ok(c) = &u.value else {
        return Err(internal("the use has no value"));
    };
    let len = c.text().len();
    let own_tail = u.own_tail();
    let one = |e: &TextEdit| {
        if own_tail && e.range == (len..len) {
            let text = text_of(files, u.at.file).unwrap_or_default();
            u.splice_end(text, &e.with)
        } else {
            c.splice(e.range.clone(), &e.with)
        }
    };
    edits
        .iter()
        .map(|e| one(e).map_err(|err| internal(&err)))
        .collect()
}

fn text_of(files: &dyn ProjectFiles, id: FileId) -> Option<&str> {
    files.file(id)?.text.as_deref().ok()
}

/// The row of an edit site whose bytes may differ from its value (row 36).
pub(super) const ESCAPES: &str = "edit site has escapes";

/// A quoted token whose value may differ from its bytes: a `\` in double
/// quotes, a `''` in single quotes (row 36).
pub(super) fn has_escape(token: &str) -> bool {
    let inner = token.get(1..token.len().saturating_sub(1)).unwrap_or("");
    match token.as_bytes().first() {
        Some(b'"') => inner.contains('\\'),
        Some(b'\'') => inner.contains("''"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Splice, apply};
    use crate::files::MemFiles;
    use crate::origin::{Failed, FileId, Part, TextEdit};
    use crate::plugin::ProjectEnv;
    use crate::report::{ReasonClass, Skip, Status};
    use crate::run::pass::Merged;
    use crate::run::pass::fake::{FakeModel, FakeTarget, Model, fake_digest, pin_plan, var};
    use crate::run::pass::site_edit::tests::{site_group_at, uses_model};
    use crate::run::pass::steps;
    use crate::share::{self, Seen};

    /// [`super::edits`] with the fake's parse of every use and the records
    /// of `files`.
    fn edits(
        project: &Project<FakeTarget>,
        groups: &[GroupPlan],
        plans: Vec<(usize, Plan)>,
        files: &MemFiles,
        foreign: &BTreeSet<(FileId, usize)>,
    ) -> Vec<Routed> {
        with_units(project, groups, plans, files, foreign).0
    }

    /// [`edits`] with the units it found.
    fn with_units(
        project: &Project<FakeTarget>,
        groups: &[GroupPlan],
        plans: Vec<(usize, Plan)>,
        files: &MemFiles,
        foreign: &BTreeSet<(FileId, usize)>,
    ) -> (Vec<Routed>, Vec<Unit>) {
        let (p, env) = (FakeModel::default(), ProjectEnv::default());
        let parse = |u: &Use<FakeTarget>| p.parse_use(u, &u.value.as_ref().ok()?.text(), &env).ok();
        let parsed: Vec<_> = project.uses.iter().map(parse).collect();
        let records = Lines::new(&p, project, files);
        super::edits(
            &p, project, &parsed, groups, plans, files, &records, foreign,
        )
    }

    /// The groups of `p` as step 5 leaves them: every group resolved by its
    /// first use, no outcome.
    fn groups_of(p: &Project<FakeTarget>) -> Vec<GroupPlan> {
        let seen = vec![Seen::default(); p.uses.len()];
        let groups = share::groups(p, &seen).into_iter();
        let plan = |group: share::Group| GroupPlan {
            rep: group.uses.first().copied(),
            ..GroupPlan::new(group)
        };
        groups.map(plan).collect()
    }

    /// Routes `plan` for the only group of `p`.
    fn route_one(p: &Project<FakeTarget>, files: &MemFiles, plan: Plan) -> Routed {
        let groups = groups_of(p);
        assert_eq!(groups.len(), 1, "{groups:?}");
        let mut routed = edits(p, &groups, vec![(0, plan)], files, &BTreeSet::new());
        assert_eq!(routed.len(), 1, "one Routed per resolved group");
        routed.remove(0)
    }

    /// `ci.yml` after the routed splices.
    fn written(files: &MemFiles, r: &Routed) -> String {
        let text = files.get("ci.yml").unwrap().text.as_deref().unwrap();
        assert!(r.splices.iter().all(|(f, _)| *f == FileId(0)));
        let splices: Vec<Splice> = r.splices.iter().map(|(_, s)| s.clone()).collect();
        apply(text, &splices)
    }

    fn assert_refused(r: &Routed, class: ReasonClass, text: &str) {
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.row, Some(Skip::new(class, text.to_string())), "{r:?}");
        assert_eq!(r.plan.reason, r.row);
    }

    const S1: &str =
        "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";

    /// S1: two uses of `GO_IMAGE` route the pin to one splice at the
    /// definition.
    #[test]
    fn uses_route_to_same_splice() {
        let files = MemFiles::new().run("ci.yml", S1);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        for n in 0..2 {
            let at = m.site_nth("ci.yml", "$GO_IMAGE", n);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        let p = m.build();
        let r = route_one(&p, &files, pin_plan("golang:1.22"));
        assert_eq!(r.row, None);
        assert_eq!(r.splices.len(), 1, "{:?}", r.splices);
        let pin = format!("golang:1.22@{}", fake_digest("golang:1.22"));
        assert_eq!(written(&files, &r), S1.replacen("golang:1.22", &pin, 1));
    }

    const TAG: &str = "variables:\n  TAG: \"1.0\"\na:\n  image: reg.example.com/app:$TAG\nb:\n  image: registry.example.com/app:$TAG\n";

    /// Uses of one edit site whose prefixes differ: the representative's
    /// insertion at its end lands elsewhere in the other use.
    #[test]
    fn differing_routes_internal() {
        let files = MemFiles::new().run("ci.yml", TAG);
        let mut m = Model::over(&files);
        let tag_at = m.site("ci.yml", "\"1.0\"");
        let tag = m.lit(&tag_at);
        let d = m.def("TAG", tag_at, "global");
        for prefix in ["reg.example.com/app:", "registry.example.com/app:"] {
            let at = m.site("ci.yml", &format!("{prefix}$TAG"));
            let head = Part::Literal {
                at: at.clone(),
                range: 0..prefix.len(),
                text: prefix.to_string(),
            };
            m.use_ok("image", at, "job", vec![head, var(d, vec![tag.clone()])]);
        }
        let p = m.build();
        let r = route_one(&p, &files, pin_plan("reg.example.com/app:1.0"));
        let why = "internal: uses route differently";
        assert_refused(&r, ReasonClass::Error, why);
        assert_eq!(r.plan.status, Status::Unresolved);
    }

    /// A definition `IMG` written at `at` with the decoded value `value`,
    /// and one use `$IMG` of it.
    fn img_model(
        files: &MemFiles,
        token: &str,
        value: &str,
        verbatim: bool,
    ) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let mut at = m.site("ci.yml", token);
        if !verbatim {
            at.verbatim = None;
        }
        let lit = Part::Literal {
            at: at.clone(),
            range: 0..value.len(),
            text: value.to_string(),
        };
        let d = m.def("IMG", at, "global");
        let use_at = m.site("ci.yml", "$IMG");
        m.use_ok("image", use_at, "a", vec![var(d, vec![lit])]);
        m.build()
    }

    /// Row 36 (D331): an escape in the edit site's token is a policy skip,
    /// decided before any splice.
    #[test]
    fn edit_site_escape_row36() {
        let text = "variables:\n  IMG: \"reg.example.com/a\\u0070p:1.0\"\na:\n  image: $IMG\n";
        let files = MemFiles::new().run("ci.yml", text);
        let value = "reg.example.com/app:1.0";
        let p = img_model(&files, "\"reg.example.com/a\\u0070p:1.0\"", value, false);
        let r = route_one(&p, &files, pin_plan(value));
        assert_refused(&r, ReasonClass::Policy, "edit site has escapes");
        assert_eq!(r.plan.status, Status::Skipped);
    }

    /// A site that is not verbatim without an escape (a reader's error):
    /// `NOT_VERBATIM` stays an internal text.
    #[test]
    fn not_verbatim_is_internal() {
        let text = "variables:\n  IMG: reg.example.com/app:1.0\na:\n  image: $IMG\n";
        let files = MemFiles::new().run("ci.yml", text);
        let value = "reg.example.com/app:1.0";
        let p = img_model(&files, value, value, false);
        let r = route_one(&p, &files, pin_plan(value));
        let why = "internal: the value is not written verbatim";
        assert_refused(&r, ReasonClass::Error, why);
        assert_eq!(r.plan.status, Status::Unresolved);
    }

    const ONE_TAG: &str = "variables:\n  TAG: \"1.0\"\nb:\n  image: reg.example.com/app:$TAG\n";

    /// VD13: `--update` on `app:$TAG` edits `TAG`'s scalar (the tail leaf),
    /// inside its quotes.
    #[test]
    fn tag_edit_in_tail_leaf() {
        let files = MemFiles::new().run("ci.yml", ONE_TAG);
        let mut m = Model::over(&files);
        let tag_at = m.site("ci.yml", "\"1.0\"");
        let tag = m.lit(&tag_at);
        let d = m.def("TAG", tag_at, "global");
        let prefix = "reg.example.com/app:";
        let at = m.site("ci.yml", "reg.example.com/app:$TAG");
        let head = Part::Literal {
            at: at.clone(),
            range: 0..prefix.len(),
            text: prefix.to_string(),
        };
        m.use_ok("image", at, "b", vec![head, var(d, vec![tag])]);
        let p = m.build();
        let new = format!("1.1@{}", fake_digest("reg.example.com/app:1.1"));
        let plan = Plan {
            edits: vec![TextEdit {
                range: 20..23,
                with: new.clone(),
            }],
            ..Plan::new(Status::Updated)
        };
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = ONE_TAG.replace("\"1.0\"", &format!("\"{new}\""));
        assert_eq!(written(&files, &r), want);
    }

    const SPAN: &str = "variables:\n  V: \"1.0\"\nb:\n  image: reg.example.com/app:$V-alpine\n";

    /// Row 50 (VD13): a tag spanning parts (`app:$V-alpine`) is pinned at the
    /// end of the use's own token, never written across the parts. An update
    /// across them does not reach route: the driver resolves the group again
    /// without update (`pass::crosses`, F2); route refuses one only as an
    /// internal guard.
    #[test]
    fn tag_spanning_parts_pins_not_updates() {
        let files = MemFiles::new().run("ci.yml", SPAN);
        let mut m = Model::over(&files);
        let v_at = m.site("ci.yml", "\"1.0\"");
        let v = m.lit(&v_at);
        let d = m.def("V", v_at, "global");
        let token = "reg.example.com/app:$V-alpine";
        let at = m.site("ci.yml", token);
        let (head, tail) = ("reg.example.com/app:", "-alpine");
        let lit = |range: std::ops::Range<usize>, text: &str| Part::Literal {
            at: at.clone(),
            range,
            text: text.to_string(),
        };
        let parts = vec![lit(0..20, head), var(d, vec![v]), lit(22..29, tail)];
        m.use_ok("image", at, "b", parts);
        let p = m.build();
        let composed = "reg.example.com/app:1.0-alpine";
        let r = route_one(&p, &files, pin_plan(composed));
        assert_eq!(r.row, None);
        let pinned = format!("{token}@{}", fake_digest(composed));
        assert_eq!(written(&files, &r), SPAN.replace(token, &pinned));
        // Guard: an update of the tag across the parts is never written.
        let update = Plan {
            edits: vec![TextEdit {
                range: 20..30,
                with: "1.1-alpine".to_string(),
            }],
            ..Plan::new(Status::Updated)
        };
        let r = route_one(&p, &files, update);
        let why = "internal: the range crosses parts of the value";
        assert_refused(&r, ReasonClass::Error, why);
    }

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    const SHA_NEW: &str = "fedcba9876543210fedcba9876543210fedcba98";

    /// A plan replacing `range` of the composed value with `with`, recording
    /// `comment`.
    fn sha_plan(
        status: Status,
        range: std::ops::Range<usize>,
        with: &str,
        comment: Option<&str>,
    ) -> Plan {
        let with = with.to_string();
        Plan {
            edits: vec![TextEdit { range, with }],
            comment: comment.map(str::to_string),
            ..Plan::new(status)
        }
    }

    /// One use at `use_token` whose whole value is the scalar `tail` (its
    /// own token when equal).
    fn tail_model(files: &MemFiles, use_token: &str, tail: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let tail_at = m.site("ci.yml", tail);
        let lit = m.lit(&tail_at);
        let at = m.site("ci.yml", use_token);
        m.use_ok("include", at, "include", vec![lit]);
        m.build()
    }

    const S8: &str = "variables:\n  VERSION: 1.2.0\na:\n  include:\n    - component: gitlab.example.com/g/p/c@$VERSION\n";

    /// S8: the comment goes on the line of the version part's scalar (the
    /// definition `VERSION`), not on the use's line.
    #[test]
    fn component_comment_at_edit_line() {
        let files = MemFiles::new().run("ci.yml", S8);
        let mut m = Model::over(&files);
        let v_at = m.site("ci.yml", "1.2.0");
        let v = m.lit(&v_at);
        let d = m.def("VERSION", v_at, "global");
        let head = "gitlab.example.com/g/p/c@";
        let at = m.site("ci.yml", "gitlab.example.com/g/p/c@$VERSION");
        let lit = Part::Literal {
            at: at.clone(),
            range: 0..head.len(),
            text: head.to_string(),
        };
        m.use_ok("component", at, "include", vec![lit, var(d, vec![v])]);
        let p = m.build();
        let plan = sha_plan(Status::Pinned, 25..30, SHA, Some("1.2.0"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = S8.replace("VERSION: 1.2.0", &format!("VERSION: {SHA}  # 1.2.0"));
        assert_eq!(written(&files, &r), want);
    }

    const REF: &str = "include:\n  - project: g/p\n    ref: v1.2.3\n    file: ci.yml\n";

    /// An include's `ref` records its tag on its own line.
    #[test]
    fn include_ref_comment() {
        let files = MemFiles::new().run("ci.yml", REF);
        let p = tail_model(&files, "g/p", "v1.2.3");
        let plan = sha_plan(Status::Pinned, 0..6, SHA, Some("v1.2.3"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = REF.replace("ref: v1.2.3", &format!("ref: {SHA}  # v1.2.3"));
        assert_eq!(written(&files, &r), want);
    }

    /// A comment needed on a flow mapping's line: the group is skipped and
    /// keeps no edit (as the per-file rule).
    #[test]
    fn no_safe_place_for_comment() {
        let text = "include: [{project: g/p, ref: v1.2.3}]\n";
        let files = MemFiles::new().run("ci.yml", text);
        let p = tail_model(&files, "g/p", "v1.2.3");
        let plan = sha_plan(Status::Pinned, 0..6, SHA, Some("v1.2.3"));
        let r = route_one(&p, &files, plan);
        assert_refused(&r, ReasonClass::Policy, "no safe place for comment");
        assert_eq!(r.plan.status, Status::Skipped);
    }

    /// The component pinned at `sha` recording `1.2.0`.
    fn pinned_component(sha: &str) -> String {
        format!("a:\n  component: gitlab.example.com/g/p/c@{sha}  # 1.2.0\n")
    }

    /// `--update` of a recorded tag: the comment item is replaced, no
    /// second `#` (not `trailing_comment`, which refuses the line).
    #[test]
    fn update_replaces_recorded_tag_at_edit_site() {
        let text = pinned_component(SHA);
        let files = MemFiles::new().run("ci.yml", &text);
        let token = format!("gitlab.example.com/g/p/c@{SHA}");
        let p = tail_model(&files, &token, &token);
        let plan = sha_plan(Status::Updated, 25..65, SHA_NEW, Some("1.3.0"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = format!("a:\n  component: gitlab.example.com/g/p/c@{SHA_NEW}  # 1.3.0\n");
        assert_eq!(written(&files, &r), want);
    }

    /// Guard: a re-pin (no plan comment) keeps the recorded comment and
    /// adds no comment splice.
    #[test]
    fn repin_keeps_recorded_comment() {
        let text = pinned_component(SHA);
        let files = MemFiles::new().run("ci.yml", &text);
        let token = format!("gitlab.example.com/g/p/c@{SHA}");
        let p = tail_model(&files, &token, &token);
        let r = route_one(&p, &files, sha_plan(Status::Pinned, 25..65, SHA_NEW, None));
        assert_eq!(r.splices.len(), 1, "{:?}", r.splices);
        assert_eq!(written(&files, &r), pinned_component(SHA_NEW));
    }

    /// A foreign comment stays; the version is appended after it, as the
    /// per-file path writes it.
    #[test]
    fn comment_appended_after_foreign_comment() {
        let text = "include:\n  - project: g/p\n    ref: v1.2.3  # keep me\n";
        let files = MemFiles::new().run("ci.yml", text);
        let p = tail_model(&files, "g/p", "v1.2.3");
        let plan = sha_plan(Status::Pinned, 0..6, SHA, Some("v1.2.3"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = format!("include:\n  - project: g/p\n    ref: {SHA}  # keep me  # v1.2.3\n");
        assert_eq!(written(&files, &r), want);
    }

    /// Join B1: a one-word comment after an unpinned token is user text,
    /// not a recorded tag: kept, the version appended (as per file).
    #[test]
    fn one_word_comment_after_unpinned_token_kept() {
        let text = "include:\n  - project: g/p\n    ref: v1.2.3  # foo\n";
        let files = MemFiles::new().run("ci.yml", text);
        let p = tail_model(&files, "g/p", "v1.2.3");
        let plan = sha_plan(Status::Pinned, 0..6, SHA, Some("v1.2.3"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = format!("include:\n  - project: g/p\n    ref: {SHA}  # foo  # v1.2.3\n");
        assert_eq!(written(&files, &r), want);
    }

    const OLD: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    const NEW: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";

    /// S62's later run: `<line>` holds `reg.example.com/app:$TAG@<OLD>`, an
    /// anyway pin whose tail is the use's own scalar, `TAG` bumped to
    /// `2.5.0`; the plan re-pins the digest and records `2.5.0`.
    fn repin(line: &str, comment: Option<&str>) -> (MemFiles, Project<FakeTarget>, Plan) {
        let text = format!("variables:\n  TAG: \"2.5.0\"\na:\n{line}\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let tag_at = m.site("ci.yml", "\"2.5.0\"");
        let tag = m.lit(&tag_at);
        let d = m.def("TAG", tag_at, "global");
        let token = format!("reg.example.com/app:$TAG@{OLD}");
        let at = m.site("ci.yml", &token);
        let lit = |range: std::ops::Range<usize>| Part::Literal {
            at: at.clone(),
            range: range.clone(),
            text: token[range].to_string(),
        };
        let parts = vec![lit(0..20), var(d, vec![tag]), lit(24..token.len())];
        m.use_ok("image", at, "a", parts);
        let p = m.build();
        let plan = sha_plan(Status::Pinned, 26..97, NEW, comment);
        (files, p, plan)
    }

    /// D420, plan review H3: a digest re-pin at its own site replaces the
    /// tag it recorded there, never `# 2.4.1  # 2.5.0`.
    #[test]
    fn repin_replaces_recorded_comment() {
        for indent in ["  image: ", "  services:\n    - "] {
            let line = format!("{indent}reg.example.com/app:$TAG@{OLD}  # 2.4.1");
            let (files, p, plan) = repin(&line, Some("2.5.0"));
            let r = route_one(&p, &files, plan);
            assert_eq!(r.row, None);
            let out = written(&files, &r);
            let want = format!("{indent}reg.example.com/app:$TAG@{NEW}  # 2.5.0\n");
            assert!(out.ends_with(&want), "{out}");
            assert_eq!(out.matches("# 2.5.0").count(), 1, "{out}");
            assert!(!out.contains("2.4.1"), "{out}");
        }
    }

    /// `--accept-moved` with an equal comment: only the digest splice.
    #[test]
    fn repin_equal_comment_kept() {
        let line = format!("  image: reg.example.com/app:$TAG@{OLD}  # 2.5.0");
        let (files, p, plan) = repin(&line, Some("2.5.0"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.splices.len(), 1, "{:?}", r.splices);
        let want = format!("  image: reg.example.com/app:$TAG@{NEW}  # 2.5.0\n");
        assert!(written(&files, &r).ends_with(&want));
    }

    /// Guard: a foreign comment is user text: kept, the tag appended.
    #[test]
    fn repin_foreign_comment_appends() {
        let line = format!("  image: reg.example.com/app:$TAG@{OLD}  # keep me");
        let (files, p, plan) = repin(&line, Some("2.5.0"));
        let r = route_one(&p, &files, plan);
        let want = format!("  image: reg.example.com/app:$TAG@{NEW}  # keep me  # 2.5.0\n");
        assert!(written(&files, &r).ends_with(&want));
    }

    /// Guard: a commit re-pin replaces its recorded tag as before.
    #[test]
    fn commit_repin_replaces_as_before() {
        let text = pinned_component(SHA);
        let files = MemFiles::new().run("ci.yml", &text);
        let token = format!("gitlab.example.com/g/p/c@{SHA}");
        let p = tail_model(&files, &token, &token);
        let plan = sha_plan(Status::Pinned, 25..65, SHA_NEW, Some("1.3.0"));
        let r = route_one(&p, &files, plan);
        assert_eq!(r.row, None);
        let want = format!("a:\n  component: gitlab.example.com/g/p/c@{SHA_NEW}  # 1.3.0\n");
        assert_eq!(written(&files, &r), want);
    }

    const S55: &str = "variables:\n  SVC_VERSION: \"2.4.1\"\na:\n  services: [reg.example.com/api:$SVC_VERSION, reg.example.com/worker:$SVC_VERSION]\n";
    const API: &str = "reg.example.com/api:$SVC_VERSION";
    const WORKER: &str = "reg.example.com/worker:$SVC_VERSION";

    /// One site group per use of `p` (`tags[k]` for use `k`), routed with
    /// the default plans.
    fn route_sites(p: &Project<FakeTarget>, files: &MemFiles, tags: &[&str]) -> Vec<Routed> {
        let at = |(k, t): (usize, &&str)| site_group_at(p, k, Some(t));
        let groups: Vec<GroupPlan> = tags.iter().enumerate().map(at).collect();
        let text = |k: usize| p.uses[k].value.as_ref().unwrap().text();
        let plans = (0..tags.len()).map(|k| (k, pin_plan(&text(k)))).collect();
        edits(p, &groups, plans, files, &BTreeSet::new())
    }

    /// `ci.yml` with every routed splice applied.
    fn written_all(files: &MemFiles, routed: &[Routed]) -> String {
        let text = files.get("ci.yml").unwrap().text.as_deref().unwrap();
        let splices: Vec<Splice> = (routed.iter())
            .flat_map(|r| r.splices.iter().map(|(_, s)| s.clone()))
            .collect();
        apply(text, &splices)
    }

    fn assert_no_place(r: &Routed) {
        assert_refused(r, ReasonClass::Policy, "no safe place for comment");
        assert_eq!(r.plan.status, Status::Skipped);
    }

    /// S55 (H1): two site groups on one flow line with equal tags write one
    /// `  # 2.4.1`, held by the first.
    #[test]
    fn site_comments_coalesce_equal_tags() {
        let files = MemFiles::new().run("ci.yml", S55);
        let p = uses_model(&files, &[("SVC_VERSION", "\"2.4.1\"")], &[API, WORKER]);
        let r = route_sites(&p, &files, &["2.4.1", "2.4.1"]);
        assert!(r.iter().all(|r| r.row.is_none()), "{r:?}");
        let pin = |t: &str| format!("{t}@{}", fake_digest(&t.replace("$SVC_VERSION", "2.4.1")));
        let want = (S55.replace(API, &pin(API)))
            .replace(WORKER, &pin(WORKER))
            .replace("]\n", "]  # 2.4.1\n");
        assert_eq!(written_all(&files, &r), want);
        assert_eq!((r[0].splices.len(), r[1].splices.len()), (2, 1));
    }

    const AB: &str = "variables:\n  A: \"2.4.1\"\n  B: \"3.0.0\"\na:\n  services: [reg.example.com/api:$A, reg.example.com/worker:$B]\n";

    /// D626 (S72): different tags on one line: both pins and one list, in
    /// line order.
    #[test]
    fn site_comments_different_tags_make_a_list() {
        let files = MemFiles::new().run("ci.yml", AB);
        let defs = [("A", "\"2.4.1\""), ("B", "\"3.0.0\"")];
        let p = uses_model(
            &files,
            &defs,
            &["reg.example.com/api:$A", "reg.example.com/worker:$B"],
        );
        let r = route_sites(&p, &files, &["2.4.1", "3.0.0"]);
        assert_all_written(&r);
        let out = written_all(&files, &r);
        assert!(out.ends_with("]  # 2.4.1, 3.0.0\n"), "{out}");
        assert_eq!(out.matches("@sha256:").count(), 2, "{out}");
    }

    /// D626 (S75): a first pin joins the line's record at its place when
    /// every other slot's tag is known: its item is the tag it composes, or
    /// without a comment its pin is current.
    #[test]
    fn site_pin_joins_a_record() {
        let (new, ok) = (Is::First("3.0.0"), Is::Ok);
        let bump = Is::Repin(Some("2.5.0"));
        let same = Is::First("2.5.0");
        /// The images, the comment before, the images and the comment after.
        type Case<'a> = (&'a [(&'a str, Is)], &'a str, &'a str, &'a str);
        let table: [Case<'_>; 8] = [
            (
                &[("a:$V@", ok), ("b:$W", new)],
                "  # 2.5.0",
                "reg/a:$V@, reg/b:$W@+",
                "  # 2.5.0, 3.0.0",
            ),
            (
                &[("b:$W", new), ("a:$V@", ok)],
                "  # 2.5.0",
                "reg/b:$W@+, reg/a:$V@",
                "  # 3.0.0, 2.5.0",
            ),
            (
                &[("a:$V@", ok), ("b:$W", new), ("c:$W@", ok)],
                "  # 2.5.0, 3.0.0",
                "reg/a:$V@, reg/b:$W@+, reg/c:$W@",
                "  # 2.5.0, 3.0.0, 3.0.0",
            ),
            (
                &[("a:$V@", ok), ("b:$V", same)],
                "  # 2.5.0",
                "reg/a:$V@, reg/b:$V@+",
                "  # 2.5.0",
            ),
            (
                &[("a:$V@", ok), ("b:$W", new)],
                "",
                "reg/a:$V@, reg/b:$W@+",
                "  # 2.5.0, 3.0.0",
            ),
            (
                &[("a:$V@", Is::Blocked), ("b:$W", new)],
                "  # 2.5.0",
                "reg/a:$V@, reg/b:$W@+",
                "  # 2.5.0, 3.0.0",
            ),
            (
                &[("a:$V@", bump), ("b:$W", new)],
                "  # 2.4.1",
                "reg/a:$V@+, reg/b:$W@+",
                "  # 2.5.0, 3.0.0",
            ),
            (
                &[("b:$W", new), ("a:$V-x", Is::Pin)],
                "",
                "reg/b:$W@+, reg/a:$V-x@+",
                "  # 3.0.0, 2.5.0-x",
            ),
        ];
        for (images, before, after, comment) in table {
            let (r, out) = flow(images, before);
            assert!(
                r.iter()
                    .all(|r| r.row.is_none() || r.plan.status == Status::Unresolved)
            );
            assert_eq!(out, line(after, comment), "{before}");
        }
    }

    /// D625, D626: a first pin that cannot join the line's list, or that
    /// N2 drops with a refused one (an escaped token), stops no re-pin.
    #[test]
    fn first_pin_stops_no_repin() {
        let bump = ("a:$V@", Is::Repin(Some("2.5.0")));
        let new = ("b:$W", Is::First("3.0.0"));
        let (r, out) = flow(&[bump, ("c:$W@", Is::Blocked), new], "  # 2.4.1, 2.9.0");
        assert_all_written(&r[..1]);
        assert_no_place(&r[2]);
        let want = line("reg/a:$V@+, reg/c:$W@, reg/b:$W", "  # 2.5.0, 2.9.0");
        assert_eq!(out, want);
        let escaped = ("\\x61:$V", Is::Escaped("2.5.0"));
        let (r, out) = flow(&[bump, escaped, new], "  # 2.4.1");
        assert_all_written(&r[..1]);
        assert_refused(&r[1], ReasonClass::Policy, ESCAPES);
        assert_no_place(&r[2]);
        assert!(out.contains(&format!("a:$V@{NEW}, ")), "{out}");
        assert!(out.ends_with("reg.example.com/b:$W]  # 2.5.0"), "{out}");
    }

    /// D627: the units of `images` under `comment`, by index.
    fn units(images: &[(&str, Is)], comment: &str) -> Vec<Vec<usize>> {
        let units = flow_units(images, comment).units;
        units.into_iter().map(|u| u.into_iter().collect()).collect()
    }

    /// D627: the groups whose tags go into the line's planned comment are a
    /// unit: re-pins, first pins, and a pin whose composed tag it names; one
    /// alone, or a comment that is not edited, makes none.
    #[test]
    fn units_share_a_planned_comment() {
        let (a, b) = (Is::Repin(Some("2.5.0")), Is::Repin(Some("3.0.0")));
        let new = Is::First("3.0.0");
        let of = |images: &[(&str, Is)], comment| units(images, comment);
        assert_eq!(of(&[("a:$V@", a), ("b:$W@", b)], "  # 1"), [[0, 1]]);
        assert_eq!(of(&[("a:$V@", a), ("b:$W", new)], "  # 1"), [[0, 1]]);
        assert_eq!(of(&[("b:$W", new), ("a:$V-x", Is::Pin)], ""), [[0, 1]]);
        let none: [Vec<usize>; 0] = [];
        assert_eq!(of(&[("a:$V@", a), ("b:$W@", Is::Ok)], "  # 1, 3.0.0"), none);
        assert_eq!(of(&[("a:$V@", a), ("b:$V@", a)], "  # 2.5.0"), none);
    }

    /// D627: a re-pin that changes its digest only keeps its item, right
    /// with either digest: it is in no unit.
    #[test]
    fn digest_only_repin_is_in_no_unit() {
        let (a, b) = (Is::Repin(Some("2.5.0")), Is::Repin(Some("3.0.0")));
        let images = [("a:$V@", a), ("b:$W@", b), ("c:$W@", Is::Repin(None))];
        assert_eq!(units(&images, "  # 1, 2, 3.0.0"), [[0, 1]]);
    }

    /// D627: an image refused in routing (an escaped token) is known to the
    /// comment: it is in no unit and stops no re-pin of the line.
    #[test]
    fn routing_refusal_stops_no_repin() {
        let bump = Is::Repin(Some("2.5.0"));
        let escaped = ("\\x61:$W@", Is::Escaped("3.0.0"));
        let f = flow_units(
            &[("a:$V@", bump), escaped, ("b:$V@", bump)],
            "  # 1, 3.0.0, 2",
        );
        assert!(f.out.ends_with("]  # 2.5.0, 3.0.0, 2.5.0"), "{}", f.out);
        let per_file = BTreeMap::new();
        let routed = f.routed.clone();
        let mut m = Merged { routed, per_file };
        site_edit::whole(&mut m, &f.project, &f.groups, &f.units);
        assert_eq!(m.routed, f.routed);
        assert_refused(&m.routed[1], ReasonClass::Policy, ESCAPES);
    }

    /// The first pins of `images` (the last one) are refused beside
    /// `comment`, the line unchanged.
    fn assert_first_refused(images: &[(&str, Is)], comment: &str) {
        let (r, out) = flow(images, comment);
        assert_no_place(r.last().expect("a group"));
        let names: Vec<String> = images.iter().map(|(i, _)| format!("reg/{i}")).collect();
        assert_eq!(out, line(&names.join(", "), comment));
    }

    /// D626 (H3): no list where another slot's tag is not known: its use
    /// failed, or it holds a moved pin without a comment.
    #[test]
    fn site_pin_beside_unknown_slot_refused() {
        let new = ("b:$W", Is::First("3.0.0"));
        for comment in ["", "  # 2.5.0", "  # cache"] {
            assert_first_refused(&[("a:$V@", Is::Failed), new], comment);
        }
        assert_first_refused(&[("a:$V@", Is::Blocked), new], "");
        assert_first_refused(&[("a:$V@", Is::Blocked), new], "  # 2.4.1");
    }

    /// D624, D626: a comment that is no record of the slots, or not surely
    /// one, is never extended nor replaced.
    #[test]
    fn site_pin_beside_a_note_refused() {
        let new = ("b:$W", Is::First("3.0.0"));
        for is in [Is::Ok, Is::Blocked] {
            for comment in ["  # cache", "  # reviewed, ok", "  # keep me"] {
                assert_first_refused(&[("a:$V@", is), new], comment);
            }
        }
        // Not even one naming what the line would then hold (D624: it was
        // no record of the slots before the run).
        let (r, _) = flow(&[("a:$V@", Is::Ok), new], "  # 2.5.0, 3.0.0\n  ]");
        assert_no_place(&r[1]);
        for comment in ["  # do, not", "  # 3.0.0, 2.5.0", "  # cache"] {
            assert_first_refused(&[("a:$V", Is::First("2.5.0")), new], comment);
        }
    }

    /// A site-group comment on a line that also gets another group's
    /// comment: the site group is refused, the other kept.
    #[test]
    fn site_comment_beside_component_comment_refused() {
        let component = "gitlab.example.com/g/p/c@1.2.0";
        let text = format!(
            "variables:\n  TAG: \"2.4.1\"\na:\n  services: [reg.example.com/app:$TAG, {component}]\n"
        );
        let files = MemFiles::new().run("ci.yml", &text);
        let defs = [("TAG", "\"2.4.1\"")];
        let p = uses_model(&files, &defs, &["reg.example.com/app:$TAG", component]);
        let other = share::Group {
            site: p.uses[1].at.clone(),
            def: None,
            class: crate::origin::Class::Literal,
            uses: vec![1],
            mark: None,
        };
        let other = GroupPlan {
            rep: Some(1),
            ..GroupPlan::new(other)
        };
        let groups = vec![site_group_at(&p, 0, Some("2.4.1")), other];
        let plans = vec![
            (0, pin_plan("reg.example.com/app:2.4.1")),
            (1, sha_plan(Status::Pinned, 25..30, SHA, Some("1.2.0"))),
        ];
        let r = edits(&p, &groups, plans, &files, &BTreeSet::new());
        assert_no_place(&r[0]);
        assert_eq!((r[1].row.as_ref(), r[1].splices.len()), (None, 2), "{r:?}");
    }

    /// The flow line of S62's later run: `api` and `worker` hold anyway
    /// pins recording `2.4.1` in the line's one comment; `V` is `2.5.0`.
    fn flow_repins(comments: [&str; 2]) -> (MemFiles, Vec<Routed>) {
        let (api, worker) = (
            format!("reg.example.com/api:$V@{OLD}"),
            format!("reg.example.com/worker:$V@{OLD}"),
        );
        let text =
            format!("variables:\n  V: \"2.5.0\"\na:\n  services: [{api}, {worker}]  # 2.4.1\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let p = uses_model(&files, &[("V", "\"2.5.0\"")], &[&api, &worker]);
        let groups = groups_of(&p);
        let plans = vec![
            (0, sha_plan(Status::Pinned, 26..97, NEW, Some(comments[0]))),
            (1, sha_plan(Status::Pinned, 29..100, NEW, Some(comments[1]))),
        ];
        let r = edits(&p, &groups, plans, &files, &BTreeSet::new());
        (files, r)
    }

    /// Two re-pins replacing one comment with the same tag: one splice.
    #[test]
    fn repin_comments_equal_collapse() {
        let (files, r) = flow_repins(["2.5.0", "2.5.0"]);
        assert!(r.iter().all(|r| r.row.is_none()), "{r:?}");
        let n: usize = r.iter().map(|r| r.splices.len()).sum();
        assert_eq!(n, 3, "{r:?}");
        let out = written_all(&files, &r);
        assert!(out.ends_with(&format!("@{NEW}]  # 2.5.0\n")), "{out}");
        assert_eq!(out.matches(NEW).count(), 2, "{out}");
    }

    /// D625 (S73): re-pins of one line to different tags make its comment
    /// a list, in line order, held by one of them.
    #[test]
    fn repin_comments_different_make_a_list() {
        let (files, r) = flow_repins(["2.5.0", "2.6.0"]);
        assert!(r.iter().all(|r| r.row.is_none()), "{r:?}");
        let n: usize = r.iter().map(|r| r.splices.len()).sum();
        assert_eq!(n, 3, "{r:?}");
        let out = written_all(&files, &r);
        assert!(
            out.ends_with(&format!("@{NEW}]  # 2.5.0, 2.6.0\n")),
            "{out}"
        );
        assert_eq!(out.matches(NEW).count(), 2, "{out}");
    }

    /// How a use of [`flow`] was decided.
    #[derive(Clone, Copy)]
    enum Is {
        Ok,
        /// `unresolved` under a moved-tags `block`.
        Blocked,
        /// Re-pinned; the plan writes this tag, if any.
        Repin(Option<&'static str>),
        /// Pinned first, at its own site, with no comment (`$V-x`).
        Pin,
        /// Pinned first, anyway, with this tag.
        First(&'static str),
        /// [`Is::First`] in double quotes.
        Escaped(&'static str),
        /// Its value is not known in this run.
        Failed,
    }

    /// The line `  services: [<images>]<comment>` over `V` = 2.5.0 and `W`
    /// = 3.0.0 once its images are routed as decided; `@` ends one that
    /// held a pin ([`OLD`]) before the run; a `comment` ending in `]` closes
    /// the list on a line of its own.
    fn flow(images: &[(&str, Is)], comment: &str) -> (Vec<Routed>, String) {
        let f = flow_units(images, comment);
        (f.routed, f.out)
    }

    /// What [`flow`] routed: its model and groups, the units and the line.
    struct Flow {
        project: Project<FakeTarget>,
        groups: Vec<GroupPlan>,
        routed: Vec<Routed>,
        units: Vec<Unit>,
        out: String,
    }

    fn flow_units(images: &[(&str, Is)], comment: &str) -> Flow {
        let host = "reg.example.com/";
        let token = |(image, is): &(&str, Is)| {
            let token = format!("{host}{image}").replace('@', &format!("@{OLD}"));
            match is {
                Is::Escaped(_) => format!("\"{token}\""),
                _ => token,
            }
        };
        let tokens: Vec<String> = images.iter().map(token).collect();
        let close = if comment.ends_with(']') { "" } else { "]" };
        let text = format!(
            "variables:\n  V: \"2.5.0\"\n  W: \"3.0.0\"\na:\n  services: [{}{close}{comment}\n",
            tokens.join(", ")
        );
        let files = MemFiles::new().run("ci.yml", &text);
        let defs = [("V", "\"2.5.0\""), ("W", "\"3.0.0\"")];
        let mut p = uses_model(
            &files,
            &defs,
            &tokens.iter().map(|t| &**t).collect::<Vec<_>>(),
        );
        let (mut groups, mut plans) = (Vec::new(), Vec::new());
        for (k, (_, is)) in images.iter().enumerate() {
            let value = p.uses[k].value.as_ref().unwrap().text();
            let digest = value.find("sha256:").map_or(0..0, |at| at..value.len());
            let ordinary = GroupPlan {
                anyway: Vec::new(),
                ..site_group_at(&p, k, None)
            };
            let first = Plan {
                edits: vec![TextEdit {
                    range: value.len()..value.len(),
                    with: format!("@{NEW}"),
                }],
                ..Plan::new(Status::Pinned)
            };
            let moved = Skip::new(ReasonClass::Moved, "tag moved");
            let (group, plan) = match *is {
                Is::Ok => (ordinary, Plan::new(Status::Ok)),
                Is::Blocked => (ordinary, Plan::unresolved(moved)),
                Is::Repin(tag) => (ordinary, sha_plan(Status::Pinned, digest, NEW, tag)),
                Is::Pin => (ordinary, first),
                Is::First(tag) | Is::Escaped(tag) => (site_group_at(&p, k, Some(tag)), first),
                Is::Failed => {
                    p.uses[k].value = Err(Failed {
                        reason: moved,
                        defs: BTreeSet::new(),
                        as_seen: None,
                        refused: None,
                    });
                    continue;
                }
            };
            plans.push((groups.len(), plan));
            groups.push(group);
        }
        let (routed, units) = with_units(&p, &groups, plans, &files, &BTreeSet::new());
        let out = written_all(&files, &routed);
        Flow {
            project: p,
            groups,
            routed,
            units,
            out: out.lines().nth(4).unwrap().to_string(),
        }
    }

    /// The line [`flow`] writes: `@+` a pin of this run, `@` one kept.
    fn line(images: &str, comment: &str) -> String {
        let images = images.replace("reg/", "reg.example.com/");
        let images = images.replace("@+", &format!("@{NEW}"));
        let kept = |t: &str| t.strip_suffix('@').map(|t| format!("{t}@{OLD}"));
        let images = images.split(", ").map(|t| kept(t).unwrap_or(t.into()));
        let images = images.collect::<Vec<_>>().join(", ");
        format!("  services: [{images}]{comment}")
    }

    fn assert_all_written(r: &[Routed]) {
        assert!(r.iter().all(|r| r.row.is_none()), "{r:?}");
    }

    /// D625: a slot that writes nothing keeps its item, whatever its value
    /// composes; one item over all slots only when it is that slot's tag.
    #[test]
    fn repin_keeps_the_blocked_slots_tag() {
        let images = [
            ("api:$V@", Is::Repin(Some("2.5.0"))),
            ("x:$W@", Is::Blocked),
        ];
        for (before, after) in [
            ("  # 2.4.1, 2.9.0", "  # 2.5.0, 2.9.0"),
            ("  # 3.0.0", "  # 2.5.0, 3.0.0"),
        ] {
            let (r, out) = flow(&images, before);
            assert_all_written(&r[..1]);
            assert_eq!(out, line("reg/api:$V@+, reg/x:$W@", after));
        }
    }

    /// D625: when every slot has one tag again, the comment is one tag;
    /// one that says so already is no edit.
    #[test]
    fn repin_list_back_to_one_tag() {
        let bump = Is::Repin(Some("2.5.0"));
        let images = [
            ("api:$V@", bump),
            ("x:$V@", Is::Ok),
            ("busybox:1.36@", Is::Ok),
        ];
        let (r, out) = flow(&images, "  # 2.4.1, 2.5.0");
        assert_all_written(&r);
        let want = line("reg/api:$V@+, reg/x:$V@, reg/busybox:1.36@", "  # 2.5.0");
        assert_eq!(out, want);
        let (r, out) = flow(&images, "  # 2.5.0");
        assert_all_written(&r);
        assert_eq!((out, r[0].splices.len()), (want, 1));
    }

    /// D624: a comment that is no record of the line's slots is a note:
    /// never replaced. Alone on its line a re-pin appends its tag; beside
    /// other slots it writes none (T26c).
    #[test]
    fn repin_never_replaces_a_note() {
        let bump = Is::Repin(Some("2.5.0"));
        let (r, out) = flow(&[("api:$V@", bump)], "  # reviewed, ok");
        assert_all_written(&r);
        assert_eq!(out, line("reg/api:$V@+", "  # reviewed, ok  # 2.5.0"));
        let images = [("api:$V@", bump), ("x:$W@", Is::Ok), ("y:$W@", Is::Ok)];
        let (r, out) = flow(&images, "  # reviewed, ok");
        assert_all_written(&r);
        let want = line("reg/api:$V@+, reg/x:$W@, reg/y:$W@", "  # reviewed, ok");
        assert_eq!(out, want);
    }

    /// D625: one word over two images is no record of the one that writes
    /// nothing: the re-pin is refused, the line unchanged.
    #[test]
    fn repin_beside_a_word_is_refused() {
        let images = [("api:$V@", Is::Repin(Some("2.5.0"))), ("x:$W@", Is::Ok)];
        let (r, out) = flow(&images, "  # latest");
        let why = "stale pin sha256:111111111111 kept: no safe place for comment; \
                   write one tag per image in the comment";
        assert_refused(&r[0], ReasonClass::Policy, why);
        assert_eq!(r[0].plan.status, Status::Unresolved);
        assert_eq!(out, line("reg/api:$V@, reg/x:$W@", "  # latest"));
    }

    /// D636: a moved re-pin whose tag the line's comment already names
    /// writes no comment, so an image whose tag is not known stops it not.
    #[test]
    fn accept_beside_a_failed_slot_keeps_the_comment() {
        let same = Is::Repin(Some("2.5.0"));
        for before in ["  # 2.5.0", "  # 2.5.0, 9"] {
            let f = flow_units(&[("a:$V@", same), ("b:$V@", Is::Failed)], before);
            assert_all_written(&f.routed);
            assert_eq!(f.routed[0].splices.len(), 1, "{before}");
            assert_eq!(f.units, []);
            assert_eq!(f.out, line("reg/a:$V@+, reg/b:$V@", before));
        }
        // Not where a pin of this run takes a place on the line.
        let new = ("c:$V-x", Is::Pin);
        let (r, out) = flow(&[("a:$V@", same), ("b:$W@", Is::Ok), new], "  # 2.5.0");
        assert_eq!(r[0].plan.status, Status::Unresolved, "{r:?}");
        assert_eq!(out, line("reg/a:$V@, reg/b:$W@, reg/c:$V-x@+", "  # 2.5.0"));
    }

    /// D636: a re-pin refused for one tag that may not be every image's names
    /// the remedy, which works; a first pin refused with it keeps its row.
    #[test]
    fn repin_beside_an_unknown_tag_names_the_remedy() {
        let bump = ("a:$V@", Is::Repin(Some("2.5.0")));
        let failed = ("b:$V@", Is::Failed);
        let new = ("c:$W", Is::First("3.0.0"));
        let (r, out) = flow(&[bump, failed, new], "  # 2.4.1");
        let why = "stale pin sha256:111111111111 kept: no safe place for comment; \
                   write one tag per image in the comment";
        assert_refused(&r[0], ReasonClass::Policy, why);
        assert_eq!(r[0].plan.status, Status::Unresolved);
        assert_no_place(&r[1]);
        assert_eq!(out, line("reg/a:$V@, reg/b:$V@, reg/c:$W", "  # 2.4.1"));
        let (r, out) = flow(&[bump, failed], "  # 2.4.1, 2.4.1");
        assert_all_written(&r);
        assert_eq!(out, line("reg/a:$V@+, reg/b:$V@", "  # 2.5.0, 2.4.1"));
    }

    /// R6: settling a line costs a bounded number of steps per image.
    #[test]
    fn per_line_linear() {
        const N: usize = 300;
        let images: Vec<String> = (0..N).map(|k| format!("a{k}:$V@")).collect();
        let bump = Is::Repin(Some("2.5.0"));
        let images: Vec<(&str, Is)> = images.iter().map(|i| (&**i, bump)).collect();
        steps::budget(8 * N);
        let (r, out) = flow(&images, "  # 2.4.1");
        steps::budget(usize::MAX);
        assert_all_written(&r);
        assert!(out.ends_with("]  # 2.5.0"), "{out}");
    }

    /// A re-pin that writes no tag (its record is right) changes no
    /// comment, and its slot counts as current for the others.
    #[test]
    fn repin_without_a_tag_keeps_the_record() {
        let images = [
            ("api:$V@", Is::Repin(None)),
            ("x:$W@", Is::Repin(Some("3.0.0"))),
        ];
        let (r, out) = flow(&images, "  # 2.5.0");
        assert_all_written(&r);
        assert_eq!(out, line("reg/api:$V@+, reg/x:$W@+", "  # 2.5.0, 3.0.0"));
    }

    /// D438 (spot check 3 L-pre): a re-pin whose comment has no place is
    /// `unresolved` naming the held digest; the same refusal of a first pin
    /// stays `skipped`.
    #[test]
    fn refused_repin_names_the_stale_pin() {
        let line = format!("  image: reg.example.com/app:$TAG@{OLD}  # 2.4.1");
        let (files, p, plan) = repin(&line, Some("2.5.0"));
        let mut groups = groups_of(&p);
        groups[0].group.site.comment_ok = false;
        let r = edits(&p, &groups, vec![(0, plan)], &files, &BTreeSet::new());
        let why = "stale pin sha256:111111111111 kept: no safe place for comment";
        assert_refused(&r[0], ReasonClass::Policy, why);
        assert_eq!(r[0].plan.status, Status::Unresolved);
        let first = Plan {
            edits: vec![TextEdit {
                range: 97..97,
                with: "@x".to_string(),
            }],
            ..sha_plan(Status::Pinned, 26..97, NEW, Some("2.5.0"))
        };
        let r = edits(&p, &groups, vec![(0, first)], &files, &BTreeSet::new());
        assert_no_place(&r[0]);
    }
}

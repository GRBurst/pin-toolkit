//! Step 7 of the pass (V §5.4; D397, D399; VD16): every planned splice
//! applied, the model built again over the edited files, and a file whose
//! edits change another reference loses its edits. Lane T.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::edit::{Splice, coalesce_comments};
use crate::files::{Overlay, ProjectFiles};
use crate::follow::{External, Scope, Want};
use crate::git::is_commit_sha;
use crate::moved::short_id;
use crate::origin::{
    Composed, DefId, Definition, FileId, Leaf, Plan, Project, Site, TextEdit, Use,
};
use crate::plugin::{Plugin, ProjectEnv};
use crate::report::{ReasonClass, Skip, Status};
use crate::run::apply_edits;

use super::{Merged, PassIn, exceeded_reason};

/// The reason of every edit a failed post-check blocks (V §5.4 step 7).
const CHANGED: &str = "internal: edit changes another reference";

/// Whether use `k` of the first model is one of group `g`'s uses
/// (`GroupPlan.group.uses`; checkpoint 2b L1).
pub(crate) type Member<'a> = dyn Fn(usize, usize) -> bool + 'a;

/// Step 7 (D397, D399; §F.12): the post-check of every planned splice in
/// the files a use reads, with a second round after `drop_pins` (bound to
/// `merge::def_pins` by the driver). A use must compose to its group's
/// planned text only when `member` says it is one of the group's uses.
/// `lent`: the uses of `first` that hold a case E loan after `settle`
/// (D614): the second model fails them again (VD5), so they compare by
/// the composition the plugin saw.
pub(crate) fn check<P: Plugin>(
    p: &P,
    i: &PassIn<'_>,
    env: &ProjectEnv,
    first: &Project<P::Target>,
    mut m: Merged,
    (member, lent): (&Member<'_>, &BTreeSet<usize>),
    drop_pins: &dyn Fn(&mut Merged, &BTreeSet<usize>),
) -> Merged {
    // An exceeded first model has no `Ok` use and so no group; its literal
    // per-file pins stay without a second model (D397, M4a).
    if first.exceeded.is_some() {
        return m;
    }
    let files = read_files(first);
    let lent = lent.clone();
    let stale = updated(p, i, env, first, &mut m, &files, (member, &lent));
    if !stale.is_empty() {
        drop_pins(&mut m, &BTreeSet::new());
    }
    let read = Reads { files, stale, lent };
    let Err(blamed) = round(p, i, env, first, &mut m, &read, member) else {
        return m;
    };
    let failed = block(&mut m, &blamed);
    // Q1: the uses of the failed groups now read definitions outside a
    // passing group; then one more round over what remains (B.T10).
    drop_pins(&mut m, &failed);
    if round(p, i, env, first, &mut m, &read, member).is_err() {
        m.block(&read.files, CHANGED);
    }
    m
}

/// What every round checks: `R`, the files of every use's site and of the
/// definitions it reads, and the uses left out (D568).
struct Reads {
    files: BTreeSet<FileId>,
    /// The uses of the first model that read a file an include update
    /// replaces with one this run did not read.
    stale: BTreeSet<usize>,
    /// The uses of the first model holding a case E loan (D614).
    lent: BTreeSet<usize>,
}

/// The files of `read` with an edit, each with its text as written.
fn edited_files(i: &PassIn<'_>, m: &Merged, read: &BTreeSet<FileId>) -> Vec<(FileId, Arc<str>)> {
    (read.iter())
        .filter_map(|&id| {
            let findings = m.file_findings(id);
            if findings.iter().all(|f| f.edits.is_empty()) {
                return None;
            }
            let text = i.files.file(id)?.text.as_deref().ok()?;
            Some((id, Arc::from(apply_edits(text, &findings))))
        })
        .collect()
}

/// D568: an edit that updates a read run-file include to another version
/// makes GitLab read a file this run never read. The uses that read the
/// old version's file (those whose value changes with the include unread,
/// edits aside) are left out of the check, and every group of theirs that
/// writes is skipped, naming the update: never pinned from the old text.
/// The include's own edit stays. Those uses, by index; empty without such
/// an update (and then no model is built).
fn updated<P: Plugin>(
    p: &P,
    i: &PassIn<'_>,
    env: &ProjectEnv,
    first: &Project<P::Target>,
    m: &mut Merged,
    read: &BTreeSet<FileId>,
    (member, lent): (&Member<'_>, &BTreeSet<usize>),
) -> BTreeSet<usize> {
    let edited = edited_files(i, m, read);
    if edited.is_empty() {
        return BTreeSet::new();
    }
    let e: BTreeSet<FileId> = edited.iter().map(|(id, _)| *id).collect();
    let overlay = Overlay::new(i.files, &edited);
    let changes = rekeys_of(p, i.files, &overlay, env, &Splices::of(m, &e));
    let ups: Vec<(Rekey, String)> = (changes.into_iter())
        .filter_map(|r| moved_to(m, i.files, &r).map(|to| (r, to)))
        .collect();
    let Some((up, how)) = ups.first() else {
        return BTreeSet::new();
    };
    let unread = ups.iter().map(|(r, _)| (r.old.clone(), r.new.clone()));
    let unread = Overlay::new(i.files, &[]).with_aliases(unread.collect());
    let Some(without) = p.project(&unread, env, i.sel) else {
        return BTreeSet::new();
    };
    if without.exceeded.is_some() {
        return BTreeSet::new();
    }
    let out = stale_of(first, &without, lent);
    let why = Skip::new(ReasonClass::Follow, update_not_read(&up.label, how));
    for r in &mut m.routed {
        if !r.splices.is_empty() && out.iter().any(|&k| member(k, r.group)) {
            r.splices.clear();
            r.plan = Plan::skipped(why.clone());
            r.row = Some(why.clone());
        }
    }
    out
}

/// The `Ok` uses of `first` whose value changes in `without` (the model
/// with the moved includes unread, edits aside), by index (D568); a `lent`
/// use compares by `without`'s `as_seen` (D614, T17a).
fn stale_of<T>(
    first: &Project<T>,
    without: &Project<T>,
    lent: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    let mut by_key: BTreeMap<(FileId, usize), VecDeque<usize>> = BTreeMap::new();
    for (j, u) in without.uses.iter().enumerate() {
        by_key
            .entry((u.at.file, u.at.span.start))
            .or_default()
            .push_back(j);
    }
    let mut out = BTreeSet::new();
    for (k, u) in first.uses.iter().enumerate() {
        let got = by_key.get_mut(&(u.at.file, u.at.span.start));
        let got = got
            .and_then(VecDeque::pop_front)
            .map(|j| seen(&without.uses[j], lent.contains(&k)));
        if u.value.is_ok() && got != Some(composed(u)) {
            out.insert(k);
        }
    }
    out
}

/// D568, D570: the reason of a group whose uses read the old version of
/// include `label`, which an edit moves (`how`: `updated to <version>` or
/// `re-pinned to <short commit>`).
fn update_not_read(label: &str, how: &str) -> String {
    format!("include {label} is {how}, which was not read in this run; run again")
}

/// One round: the files of `read` with an edit (`E`) applied as they would
/// be written, the second model built over them and compared with `first`;
/// `Err`: the files to block, those the failing uses blame, or every file
/// of `E` for an unattributable one (B.T9b). An exceeded second model
/// blocks `E` with its cause (B.T10). The second model is dropped on
/// return, before another round builds one (M4b).
fn round<P: Plugin>(
    p: &P,
    i: &PassIn<'_>,
    env: &ProjectEnv,
    first: &Project<P::Target>,
    m: &mut Merged,
    read: &Reads,
    member: &Member<'_>,
) -> Result<(), BTreeSet<FileId>> {
    let edited = edited_files(i, m, &read.files);
    if edited.is_empty() {
        return Ok(());
    }
    let e: BTreeSet<FileId> = edited.iter().map(|(id, _)| *id).collect();
    let splices = Splices::of(m, &e);
    let overlay = Overlay::new(i.files, &edited);
    let aliases = rekeyed(p, i.files, &overlay, env, &splices, m);
    let second = p.project(&overlay.with_aliases(aliases), env, i.sel);
    if let Some(c) = second.as_ref().and_then(|s| s.exceeded) {
        m.block(&e, &format!("internal: {}", exceeded_reason(c)));
        return Ok(());
    }
    let blocked = match second {
        Some(second) => blocked(first, &second, m, &splices, &e, (member, read)),
        None => Some(e),
    };
    blocked.map_or(Ok(()), Err)
}

/// The run-file include keys a pure ref pin changed, each mapped to the
/// key the phase read it under (D560, D568): GitLab reads a ref pin
/// `@<sha>` as the file at the commit the old ref resolved to, the file
/// already read. An update to another version is no alias: its file was
/// not read (`updated`); nor is a re-pin of a ref that already was a
/// commit (D570). Empty when nothing was followed (keys off: no
/// walk).
fn rekeyed<P: Plugin>(
    p: &P,
    files: &dyn ProjectFiles,
    overlay: &Overlay<'_>,
    env: &ProjectEnv,
    sp: &Splices,
    m: &Merged,
) -> BTreeMap<External, External> {
    let changes = rekeys_of(p, files, overlay, env, sp).into_iter();
    let pins = changes.filter(|r| moved_to(m, files, r).is_none());
    pins.map(|r| (r.new, r.old)).collect()
}

/// The run-file include keys the edits of `overlay` change (`rekeys`).
fn rekeys_of<P: Plugin>(
    p: &P,
    files: &dyn ProjectFiles,
    overlay: &Overlay<'_>,
    env: &ProjectEnv,
    sp: &Splices,
) -> Vec<Rekey> {
    if !holds_followed_text(files) {
        return Vec::new();
    }
    let before = p.externals(files, env, Scope::Run);
    let after = p.externals(overlay, env, Scope::Run);
    rekeys(before, after, |id, at| sp.shift(id, at), files)
}

/// Whether a followed file holds text (T46d, final L1): an include only
/// recorded unread (keys off, the default, records every run-file one)
/// keys nothing, so step 7 walks no includes for it.
fn holds_followed_text(files: &dyn ProjectFiles) -> bool {
    (files.followed_ids().iter()).any(|&id| files.file(id).is_some_and(|f| f.text.is_ok()))
}

/// A run-file include key an edit changed (D560).
#[derive(Debug, Clone, PartialEq)]
struct Rekey {
    new: External,
    old: External,
    /// The include's label and position before the edits.
    label: String,
    pos: (FileId, usize),
}

/// Each want of `after` paired with a want of `before` at the same
/// include position (`shift`ed through the edits), alternative by
/// alternative: only a project include whose ref alone changed, whose new
/// key the base never saw and whose old key it did (read or recorded
/// unread). Followed files are never edited (D468), so their wants keep
/// their keys.
fn rekeys(
    before: Vec<Want>,
    after: Vec<Want>,
    shift: impl Fn(FileId, usize) -> usize,
    base: &dyn ProjectFiles,
) -> Vec<Rekey> {
    let mut olds: BTreeMap<(FileId, usize), VecDeque<Want>> = BTreeMap::new();
    for w in before {
        let (id, at) = w.pos;
        olds.entry((id, shift(id, at))).or_default().push_back(w);
    }
    let mut out = Vec::new();
    for w in after {
        let Some(old) = olds.get_mut(&w.pos).and_then(VecDeque::pop_front) else {
            continue;
        };
        for (n, o) in w.alternatives.into_iter().zip(old.alternatives) {
            if ref_only_changed(&n, &o)
                && base.external(&n, w.in_followed_file).is_none()
                && base.external(&o, w.in_followed_file).is_some()
            {
                let (label, pos) = (old.label.clone(), old.pos);
                out.push(Rekey {
                    new: n,
                    old: o,
                    label,
                    pos,
                });
            }
        }
    }
    out
}

/// D568, D570: `None` when the edit of `r` is a pure pin, so the new ref
/// is the commit the old one resolved to: the finding or group whose
/// splice first rewrites a scalar ending in the old ref to one ending in
/// the new one after the include's position pins a tag or branch name (a
/// group also records a version). An old ref that is already a commit is
/// never pinned, only re-pinned (a moved tag, D355: per-file findings and
/// groups alike), to a commit this run did not read. Else how it moves:
/// `re-pinned to <short commit>`, or `updated to <version>` (the recorded
/// one, or the new ref).
fn moved_to(m: &Merged, files: &dyn ProjectFiles, r: &Rekey) -> Option<String> {
    let git_ref = |e: &External| match e {
        External::Project { git_ref, .. } => git_ref.clone(),
        _ => None,
    };
    let (new, old) = (git_ref(&r.new).unwrap_or_default(), git_ref(&r.old));
    let repin = old.as_deref().is_some_and(is_commit_sha);
    let (id, at) = r.pos;
    let text = files.file(id).and_then(|f| f.text.as_deref().ok());
    // The ref is the end of the scalar the splice rewrites (`ref:` alone,
    // or a whole `component:` value).
    let was = |s: &Splice| text.and_then(|t| t.get(s.start..s.end));
    let rewrites = |s: &Splice| {
        let old = old.as_deref().filter(|o| !o.is_empty());
        s.start >= at
            && !new.is_empty()
            && s.text.ends_with(&new)
            && old.is_some_and(|o| was(s).is_some_and(|w| w.ends_with(o)))
    };
    // How an edit moves the ref; `None`: it pins (`named`: a group must
    // record a version, a per-file finding always has one).
    let how = |pinned: bool, named: bool, version: Option<&str>| {
        if pinned && repin {
            Some(format!("re-pinned to {}", short_id(&new)))
        } else if pinned && named {
            None
        } else {
            Some(format!("updated to {}", version.unwrap_or(&new)))
        }
    };
    // (start, how) of every edit rewriting the ref.
    let mut owners: Vec<(usize, Option<String>)> = Vec::new();
    for g in &m.routed {
        let (pinned, version) = (g.plan.status == Status::Pinned, g.plan.comment.as_deref());
        let hits = g.splices.iter().filter(|(f, s)| *f == id && rewrites(s));
        owners.extend(hits.map(|(_, s)| (s.start, how(pinned, version.is_some(), version))));
    }
    if let Some(Ok(rows)) = m.per_file.get(&id) {
        for f in rows.iter().map(|p| &p.finding) {
            let comment = f.edits.iter().find_map(|s| s.text.strip_prefix("  # "));
            let hits = f.edits.iter().filter(|s| rewrites(s));
            let pinned = f.status == Status::Pinned;
            owners.extend(hits.map(|s| (s.start, how(pinned, true, comment))));
        }
    }
    match owners.into_iter().min_by_key(|o| o.0) {
        Some((_, how)) => how,
        None => Some(format!("updated to {new}")),
    }
}

/// Same host, project and file; another ref.
fn ref_only_changed(n: &External, o: &External) -> bool {
    match (n, o) {
        (
            External::Project {
                host,
                project,
                git_ref,
                file,
            },
            External::Project {
                host: h,
                project: p,
                git_ref: r,
                file: f,
            },
        ) => host == h && project == p && file == f && git_ref != r,
        _ => false,
    }
}

/// Blocks `files` (`Merged::block`); the groups that lost their splices.
fn block(m: &mut Merged, files: &BTreeSet<FileId>) -> BTreeSet<usize> {
    let had: Vec<bool> = m.routed.iter().map(|r| !r.splices.is_empty()).collect();
    m.block(files, CHANGED);
    let lost = m.routed.iter().zip(had);
    let lost = lost.filter(|(r, had)| *had && r.splices.is_empty());
    lost.map(|(r, _)| r.group).collect()
}

/// The files the failing uses blame; `None`: no use fails.
fn blocked<T>(
    first: &Project<T>,
    second: &Project<T>,
    m: &Merged,
    sp: &Splices,
    e: &BTreeSet<FileId>,
    (member, read): (&Member<'_>, &Reads),
) -> Option<BTreeSet<FileId>> {
    let failing = changed(first, second, m, sp, member, read);
    let mut out = BTreeSet::new();
    for c in &failing {
        match blame(*c, first, second, sp) {
            Some(files) => out.extend(files),
            None => return Some(e.clone()),
        }
    }
    (!failing.is_empty()).then_some(out)
}

/// The files of the splices, group or per-file, inside the scalars a
/// failing use reads (B.T9b): its site and definitions, in the first model
/// or, for a new use, in the second. `None`: it reads no splice.
fn blame<T>(
    c: Changed,
    first: &Project<T>,
    second: &Project<T>,
    sp: &Splices,
) -> Option<BTreeSet<FileId>> {
    let (p, u, new) = match c {
        Changed::First(k) => (first, &first.uses[k], false),
        Changed::Second(j) => (second, &second.uses[j], true),
    };
    let old = |id, at| if new { sp.back(id, at) } else { at };
    let read = scalars(p, u).filter(|s| {
        let (start, end) = (old(s.file, s.span.start), old(s.file, s.span.end));
        sp.inside(s.file, start, end).next().is_some()
    });
    let files: BTreeSet<FileId> = read.map(|s| s.file).collect();
    (!files.is_empty()).then_some(files)
}

/// A use that fails the check: of the first model, or new in the second.
#[derive(Debug, Clone, Copy)]
enum Changed {
    First(usize),
    Second(usize),
}

/// The uses that fail (V §5.4 step 7): (a) a use of an edited group that
/// does not compose to its planned text; (b) any other use whose key, shifted
/// through the splices, composes differently, is missing, or is new. A
/// `stale` use is left out (D568); a `lent` one compares by the second
/// model's `as_seen` (D614).
fn changed<T>(
    first: &Project<T>,
    second: &Project<T>,
    m: &Merged,
    sp: &Splices,
    member: &Member<'_>,
    read: &Reads,
) -> Vec<Changed> {
    let mut by_key: BTreeMap<(FileId, usize), VecDeque<usize>> = BTreeMap::new();
    for (j, u) in second.uses.iter().enumerate() {
        tick();
        let key = (u.at.file, u.at.span.start);
        by_key.entry(key).or_default().push_back(j);
    }
    let mut out = Vec::new();
    for (k, u) in first.uses.iter().enumerate() {
        tick();
        let key = (u.at.file, sp.shift(u.at.file, u.at.span.start));
        let got = by_key.get_mut(&key).and_then(|q| q.pop_front());
        if read.stale.contains(&k) {
            continue;
        }
        let lent = read.lent.contains(&k);
        let got = got.map(|j| (&second.uses[j].context, seen(&second.uses[j], lent)));
        let want = expected(k, u, m, sp, member).map(|w| (&u.context, w));
        if want.is_none() || got != want {
            out.push(Changed::First(k));
        }
    }
    out.extend(by_key.into_values().flatten().map(Changed::Second));
    out
}

/// What use `k` (`u`) must compose to after the edits: its planned text
/// when it is one of an edited group's uses and its tail holds that
/// group's splice, or its tail holds none and its own site does (a site
/// group's pin, D419): the old text with the group's plan applied, else its
/// old value (L1: a use outside the group keeps it). `None`: the plan does
/// not apply.
fn expected<T>(
    k: usize,
    u: &Use<T>,
    m: &Merged,
    sp: &Splices,
    member: &Member<'_>,
) -> Option<Result<String, ()>> {
    let Ok(c) = &u.value else {
        return Some(composed(u));
    };
    let group = match c.tail() {
        Some(Leaf::Literal { at, .. }) => sp.group_in(at),
        _ => None,
    };
    let group = group.or_else(|| sp.group_in(&u.at));
    let group = group.filter(|&r| member(k, m.routed[r].group));

    match group {
        Some(r) => planned(&c.text(), &m.routed[r].plan.edits).map(Ok),
        None => Some(composed(u)),
    }
}

/// A use's value as compared: its text, or `Err` when it fails. A use that
/// fails before and after the edits is unchanged, whatever the reason's
/// text or class (F1, D399): it gets no edit, and `def_pins` already drops
/// the per-file pins at the definitions it reads.
fn composed<T>(u: &Use<T>) -> Result<String, ()> {
    u.value.as_ref().map(|c| c.text()).map_err(|_| ())
}

/// A second-model use as compared with use `k` of the first: a use lent
/// in the first (case E, D614) by the composition the plugin saw, as
/// `unseen::lend` gave it; else [`composed`].
fn seen<T>(u: &Use<T>, lent: bool) -> Result<String, ()> {
    match &u.value {
        Err(f) if lent => f.as_seen.as_ref().map(Composed::text).ok_or(()),
        _ => composed(u),
    }
}

/// `text` with `edits` applied (ranges of `text`, not overlapping).
fn planned(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut edits: Vec<&TextEdit> = edits.iter().collect();
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    let (mut out, mut at) = (String::new(), 0);
    for e in edits {
        out.push_str(text.get(at..e.range.start)?);
        out.push_str(&e.with);
        at = e.range.end;
    }
    out.push_str(text.get(at..)?);
    Some(out)
}

/// `R`: the files of every use's site and of the definitions it reads.
fn read_files<T>(p: &Project<T>) -> BTreeSet<FileId> {
    let mut out = BTreeSet::new();
    for u in &p.uses {
        tick();
        out.extend(scalars(p, u).map(|s| s.file));
    }
    out
}

/// The scalars `u` reads: its own site and its definitions' sites.
fn scalars<'p, T>(p: &'p Project<T>, u: &'p Use<T>) -> impl Iterator<Item = &'p Site> {
    let defs = match &u.value {
        Ok(c) => c.defs(),
        Err(f) => f.defs.clone(),
    };
    let defs = defs.into_iter().filter_map(|d| def_of(p, d));
    std::iter::once(&u.at).chain(defs.map(|d| &d.at))
}

fn def_of<T>(p: &Project<T>, id: DefId) -> Option<&Definition> {
    let direct = p.defs.get(id.0 as usize).filter(|d| d.id == id);
    direct.or_else(|| p.defs.iter().find(|d| d.id == id))
}

/// The splices of the edited files: as written (coalesced, sorted), for
/// shifting offsets, and each with its routed group (`None`: per-file),
/// for finding what a scalar holds.
struct Splices {
    files: BTreeMap<FileId, FileSplices>,
}

struct FileSplices {
    /// Written splices by start, with the length change of all before.
    written: Vec<(Splice, isize)>,
    /// Every splice's range and owner, by start.
    owned: Vec<(usize, usize, Option<usize>)>,
}

impl Splices {
    fn of(m: &Merged, e: &BTreeSet<FileId>) -> Self {
        let files = e.iter().map(|&id| (id, FileSplices::of(m, id))).collect();
        Self { files }
    }

    /// Offset `at` of file `id` after the splices that end at or before it.
    fn shift(&self, id: FileId, at: usize) -> usize {
        let Some(f) = self.files.get(&id) else {
            return at;
        };
        let n = f.written.partition_point(|(s, _)| s.end <= at);
        let before = n
            .checked_sub(1)
            .map_or(0, |k| f.written[k].1 + delta(&f.written[k].0));
        at.saturating_add_signed(before)
    }

    /// The inverse of [`Splices::shift`]: offset `at` of the edited file
    /// `id` in the original; inside an inserted text, the splice's start.
    fn back(&self, id: FileId, at: usize) -> usize {
        let Some(f) = self.files.get(&id) else {
            return at;
        };
        let new_end =
            |(s, before): &(Splice, isize)| (s.start + s.text.len()).saturating_add_signed(*before);
        let n = f.written.partition_point(|w| new_end(w) <= at);
        let before = n
            .checked_sub(1)
            .map_or(0, |k| f.written[k].1 + delta(&f.written[k].0));
        let old = at.saturating_add_signed(-before);
        f.written.get(n).map_or(old, |(s, _)| old.min(s.start))
    }

    /// The routed group with a splice inside `at` (its end included).
    fn group_in(&self, at: &Site) -> Option<usize> {
        self.inside(at.file, at.span.start, at.span.end)
            .find_map(|o| o)
    }

    /// The owners of the splices inside `start..=end` of file `id`.
    fn inside(
        &self,
        id: FileId,
        start: usize,
        end: usize,
    ) -> impl Iterator<Item = Option<usize>> + '_ {
        let owned = self.files.get(&id).map_or(&[][..], |f| &f.owned[..]);
        let from = owned.partition_point(|o| o.0 < start);
        let hits = owned[from..].iter().take_while(move |o| o.0 <= end);
        hits.filter(move |o| o.1 <= end).map(|o| o.2)
    }
}

impl FileSplices {
    fn of(m: &Merged, id: FileId) -> Self {
        let mut owned: Vec<(usize, usize, Option<usize>)> = Vec::new();
        let mut all: Vec<Splice> = Vec::new();
        if let Some(Ok(rows)) = m.per_file.get(&id) {
            for s in rows.iter().flat_map(|p| &p.finding.edits) {
                owned.push((s.start, s.end, None));
                all.push(s.clone());
            }
        }
        for (r, routed) in m.routed.iter().enumerate() {
            for (_, s) in routed.splices.iter().filter(|(f, _)| *f == id) {
                owned.push((s.start, s.end, Some(r)));
                all.push(s.clone());
            }
        }
        owned.sort();
        let mut sorted = coalesce_comments(all);
        sorted.sort_by_key(|s| (s.start, s.end));
        let mut sum = 0;
        let written = sorted
            .into_iter()
            .map(|s| {
                let before = sum;
                sum += delta(&s);
                (s, before)
            })
            .collect();
        Self { written, owned }
    }
}

/// The length change of one splice.
fn delta(s: &Splice) -> isize {
    s.text.len() as isize - (s.end - s.start) as isize
}

/// One step of a walk (the test-only budget of `pass::steps`, §K R3).
fn tick() {
    #[cfg(test)]
    super::steps::tick();
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Composed, Exceeded, FileId, Part, Plan};
    use crate::plugin::Finding;
    use crate::report::{Notice, ReasonClass, Skip, Status};
    use crate::run::pass::fake::{
        FakeModel, FakeTarget, Model, exceeded, fake_digest, pin_plan, sel, var,
    };
    use crate::run::pass::site_edit::tests::uses_model;
    use crate::run::pass::{Planned, Routed, UseState};

    const CHANGED: &str = "internal: edit changes another reference";

    /// Definition `name` at the scalar `token` of `rel` and a use
    /// `use_token` reading it whole; the use's index.
    fn def_use(m: &mut Model, rel: &str, name: &str, token: &str, use_token: &str) -> usize {
        let at = m.site(rel, token);
        let lit = m.lit(&at);
        let d = m.def(name, at, "global");
        let use_at = m.site(rel, use_token);
        m.use_ok("image", use_at, name, vec![var(d, vec![lit])])
    }

    /// Use `k` composed as the literal `text` at its own site.
    fn recompose(p: &mut Project<FakeTarget>, k: usize, text: &str) {
        let at = p.uses[k].at.clone();
        let text = text.to_string();
        let parts = vec![Part::Literal {
            at,
            range: 0..text.len(),
            text,
        }];
        p.uses[k].value = Ok(Composed { parts });
    }

    /// `token` of `text` with `@<fake digest of token>` appended (the n-th
    /// occurrence), and the insertion that does it.
    fn pinned(text: &str, token: &str) -> (String, Splice) {
        let at = text.find(token).unwrap() + token.len();
        let pin = format!("@{}", fake_digest(token));
        let mut out = text.to_string();
        out.insert_str(at, &pin);
        (out, Splice::insert(at, pin))
    }

    /// A per-file pin made by `s` (line 1).
    fn pin(s: Splice) -> Planned {
        Planned::plain(Finding {
            line: 1,
            kind: "image",
            reference: String::new(),
            old: String::new(),
            new: Some(s.text.clone()),
            status: Status::Pinned,
            reason: None,
            reason_class: None,
            edits: vec![s],
            follow_up: None,
            notice: Notice::Plain,
        })
    }

    /// Group `group` pinned by `plan` with `splices`.
    fn routed(group: usize, plan: Plan, splices: Vec<(FileId, Splice)>) -> Routed {
        Routed {
            group,
            plan,
            splices,
            row: None,
        }
    }

    fn merged(routed: Vec<Routed>, pins: Vec<(FileId, Planned)>) -> Merged {
        let mut per_file: BTreeMap<FileId, _> = BTreeMap::new();
        for (id, p) in pins {
            let rows: &mut Result<Vec<Planned>, _> = per_file.entry(id).or_insert(Ok(Vec::new()));
            rows.as_mut().unwrap().push(p);
        }
        Merged { routed, per_file }
    }

    /// The first model, built through the fake (it counts and lives).
    fn first_of(fake: &FakeModel, files: &dyn ProjectFiles) -> Project<FakeTarget> {
        fake.project(files, &ProjectEnv::default(), &sel()).unwrap()
    }

    fn run_with(
        fake: &FakeModel,
        files: &dyn ProjectFiles,
        first: &Project<FakeTarget>,
        m: Merged,
        drop_pins: &dyn Fn(&mut Merged, &BTreeSet<usize>),
    ) -> Merged {
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        check(
            fake,
            &i,
            &env,
            first,
            m,
            (&|_, _| true, &BTreeSet::new()),
            drop_pins,
        )
    }

    fn run(
        fake: &FakeModel,
        files: &dyn ProjectFiles,
        first: &Project<FakeTarget>,
        m: Merged,
    ) -> Merged {
        run_with(fake, files, first, m, &|_, _| {})
    }

    fn assert_blocked(r: &Routed) {
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.row, Some(Skip::new(ReasonClass::Error, CHANGED)));
    }

    fn assert_pin_blocked(m: &Merged, id: FileId) {
        let rows = m.per_file[&id].as_ref().unwrap();
        for p in rows {
            assert_eq!(p.finding.status, Status::Unresolved, "{p:?}");
            assert_eq!(p.finding.reason.as_deref(), Some(CHANGED));
            assert!(p.finding.edits.is_empty());
        }
    }

    const CI: &str = "variables:\n  GO_IMAGE: golang:1.22\n  OTHER: alpine:3.20\na:\n  image: $GO_IMAGE\nb:\n  image: $OTHER\n";

    /// `a: $GO_IMAGE` (use 0) and `b: $OTHER` (use 1) over `files`, the
    /// definitions written as `go` and `other`.
    fn two_uses(files: &MemFiles, go: &str, other: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        def_use(&mut m, "ci.yml", "GO_IMAGE", go, "$GO_IMAGE");
        def_use(&mut m, "ci.yml", "OTHER", other, "$OTHER");
        m.build()
    }

    /// `CI` with `GO_IMAGE` pinned, its fake second model, and the group.
    fn go_pinned() -> (MemFiles, Project<FakeTarget>, Routed) {
        let (text, s) = pinned(CI, "golang:1.22");
        let edited = MemFiles::new().run("ci.yml", &text);
        let go = format!("golang:1.22@{}", fake_digest("golang:1.22"));
        let second = two_uses(&edited, &go, "alpine:3.20");
        let group = routed(0, pin_plan("golang:1.22"), vec![(FileId(0), s)]);
        (edited, second, group)
    }

    /// Guard (M4a): nothing routed and no per-file edit in a file a use
    /// reads: no second model.
    #[test]
    fn no_edit_no_second_model() {
        let files = MemFiles::new().run("ci.yml", CI);
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let m = merged(Vec::new(), Vec::new());
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 1);
    }

    /// Guard (M4a): a per-file pin only in a file no use reads.
    #[test]
    fn per_file_pin_outside_read_files_no_second_model() {
        let other = "c:\n  image: busybox:1.36\n";
        let files = MemFiles::new().run("ci.yml", CI).run("other.yml", other);
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let (_, s) = pinned(other, "busybox:1.36");
        let m = merged(Vec::new(), vec![(FileId(1), pin(s))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 1);
    }

    /// A per-file pin in a file a use reads is checked (Q2): the second
    /// model sees it; the uses after it shift and stay unchanged.
    #[test]
    fn per_file_pin_in_read_file_is_checked() {
        let text = format!("c:\n  image: busybox:1.36\n{CI}");
        let files = MemFiles::new().run("ci.yml", &text);
        let (written, s) = pinned(&text, "busybox:1.36");
        let edited = MemFiles::new().run("ci.yml", &written);
        let first = two_uses(&files, "golang:1.22", "alpine:3.20");
        let fake = FakeModel::new(vec![first, two_uses(&edited, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let m = merged(Vec::new(), vec![(FileId(0), pin(s))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
        assert_eq!(fake.seen.lock().unwrap()[1][&FileId(0)], written);
    }

    const TWO_READERS: &str =
        "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";

    /// `a` and `b` (uses 0, 1) both reading `GO_IMAGE`, written as `go`.
    fn two_readers(files: &MemFiles, go: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let at = m.site("ci.yml", go);
        let lit = m.lit(&at);
        let d = m.def("GO_IMAGE", at, "global");
        for n in 0..2 {
            let use_at = m.site_nth("ci.yml", "$GO_IMAGE", n);
            m.use_ok("image", use_at, "GO_IMAGE", vec![var(d, vec![lit.clone()])]);
        }
        m.build()
    }

    /// Checkpoint 2b L1: use `b` reads group 0's splice but is not one of
    /// its uses (a dropped or `off` use the share check missed): it must
    /// keep its value, so the post-check fails it; membership comes from
    /// the group's uses, not from the tail leaf.
    #[test]
    fn use_outside_group_reading_its_splice_fails() {
        let files = MemFiles::new().run("ci.yml", TWO_READERS);
        let (written, s) = pinned(TWO_READERS, "golang:1.22");
        let edited = MemFiles::new().run("ci.yml", &written);
        let go = format!("golang:1.22@{}", fake_digest("golang:1.22"));
        let first = two_readers(&files, "golang:1.22");
        let fake = FakeModel::new(vec![first, two_readers(&edited, &go)]);
        let first = first_of(&fake, &files);
        let group = routed(0, pin_plan("golang:1.22"), vec![(FileId(0), s)]);
        let only_a = |k: usize, g: usize| g == 0 && k == 0;
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        let m = check(
            &fake,
            &i,
            &env,
            &first,
            merged(vec![group], vec![]),
            (&only_a, &BTreeSet::new()),
            &|_, _| {},
        );
        assert_blocked(&m.routed[0]);
    }

    const Q2: &str =
        "variables:\n  IMG: reg.example.com/app\n  TAG: \"1.0\"\nb:\n  image: $IMG:$TAG\n";

    /// `b: $IMG:$TAG` over `files`, `IMG` and `TAG` written as given.
    fn q2_model(files: &MemFiles, img: &str, tag: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let img_at = m.site("ci.yml", img);
        let img_lit = m.lit(&img_at);
        let i = m.def("IMG", img_at, "global");
        let tag_at = m.site("ci.yml", tag);
        let tag_lit = m.lit(&tag_at);
        let t = m.def("TAG", tag_at, "global");
        let at = m.site("ci.yml", "$IMG:$TAG");
        let colon = Part::Literal {
            at: at.clone(),
            range: 4..5,
            text: ":".to_string(),
        };
        let parts = vec![var(i, vec![img_lit]), colon, var(t, vec![tag_lit])];
        m.use_ok("image", at, "b", parts);
        m.build()
    }

    /// Q2 of §L.3: a per-file pin at `IMG` changes the composed text of the
    /// group `TAG`'s use; the post-check applies both kinds of splice and
    /// blocks the file.
    #[test]
    fn per_file_splice_changing_composed_use_fails() {
        let files = MemFiles::new().run("ci.yml", Q2);
        let (text, img_pin) = pinned(Q2, "reg.example.com/app");
        let tag_at = Q2.find("1.0").unwrap() + 3;
        let d2 = format!("@{}", fake_digest("reg.example.com/app:1.0"));
        let mut written = text.clone();
        written.insert_str(tag_at + img_pin.text.len(), &d2);
        let edited = MemFiles::new().run("ci.yml", &written);
        let img = format!("reg.example.com/app@{}", fake_digest("reg.example.com/app"));
        let tag = format!("\"1.0{d2}\"");
        let fake = FakeModel::new(vec![
            q2_model(&files, "reg.example.com/app", "\"1.0\""),
            q2_model(&edited, &img, &tag),
        ]);
        let first = first_of(&fake, &files);
        let group = routed(
            0,
            pin_plan("reg.example.com/app:1.0"),
            vec![(FileId(0), Splice::insert(tag_at, d2))],
        );
        let out = run(
            &fake,
            &files,
            &first,
            merged(vec![group], vec![(FileId(0), pin(img_pin))]),
        );
        assert_eq!(fake.seen.lock().unwrap()[1][&FileId(0)], written);
        assert_blocked(&out.routed[0]);
        assert_pin_blocked(&out, FileId(0));
    }

    const LENT: &str = "lit:\n  image: reg.example.com/lit:1.0\n";

    /// `lit: <token>` over `files`: lent (`Ok`, as after `unseen::settle`)
    /// or as the plugin builds it (VD5 with `as_seen`, case E).
    fn lent_model(files: &MemFiles, token: &str, lent: bool) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let at = m.site("ci.yml", token);
        let parts = vec![m.lit(&at)];
        if lent {
            m.use_ok("image", at, "lit", parts);
        } else {
            let vd5 = Skip::new(ReasonClass::Follow, "include x is not read");
            m.use_unseen("image", at, "lit", vd5, parts);
        }
        m.build()
    }

    /// The post-check of a case E pin with the first use lent (`held`), the
    /// second model failing it again (VD5).
    fn lent_check(held: BTreeSet<usize>) -> (Merged, Merged) {
        let token = "reg.example.com/lit:1.0";
        lent_check_seen(held, &format!("{token}@{}", fake_digest(token)))
    }

    /// [`lent_check`] with the second model's use composed (`as_seen`) as
    /// `now`, a token of the edited text.
    fn lent_check_seen(held: BTreeSet<usize>, now: &str) -> (Merged, Merged) {
        let files = MemFiles::new().run("ci.yml", LENT);
        let token = "reg.example.com/lit:1.0";
        let (text, s) = pinned(LENT, token);
        let edited = MemFiles::new().run("ci.yml", &text);
        let fake = FakeModel::new(vec![
            lent_model(&files, token, true),
            lent_model(&edited, now, false),
        ]);
        let first = first_of(&fake, &files);
        let m = merged(
            vec![routed(0, pin_plan(token), vec![(FileId(0), s)])],
            Vec::new(),
        );
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        let out = check(
            &fake,
            &i,
            &env,
            &first,
            m.clone(),
            (&|_, _| true, &held),
            &|_, _| {},
        );
        (m, out)
    }

    /// D614 (V1e1c.T15a): a use lent by case E and held by its pin is
    /// failed again by the second model (the include is still unread); it
    /// compares by the composition the plugin saw, so the pin is kept.
    #[test]
    fn lent_use_compares_as_seen() {
        let (m, out) = lent_check(BTreeSet::from([0]));
        assert_eq!(out, m);
    }

    /// T17c (checkpoint L1): a held lent use whose second-model `as_seen`
    /// is not the planned text (its composition changed) blocks the pin;
    /// skipping lent uses in `changed` would keep it.
    #[test]
    fn lent_use_changed_as_seen_is_blocked() {
        let (_, out) = lent_check_seen(BTreeSet::from([0]), "reg.example.com/lit");
        assert_blocked(&out.routed[0]);
    }

    /// D614: without the loan the same second model fails the use.
    #[test]
    fn unlent_use_failing_again_is_blocked() {
        let (_, out) = lent_check(BTreeSet::new());
        assert_blocked(&out.routed[0]);
    }

    /// T17a (D568 with D614): a use `settle` keeps lent is `Ok` in the
    /// first model and VD5 again in the model with the moved include
    /// unread; with its `as_seen` unchanged it does not read the moved
    /// include, so it is not stale.
    #[test]
    fn lent_use_unchanged_as_seen_is_not_stale() {
        let files = MemFiles::new().run("ci.yml", LENT);
        let token = "reg.example.com/lit:1.0";
        let first = lent_model(&files, token, true);
        let without = lent_model(&files, token, false);
        assert_eq!(
            stale_of(&first, &without, &BTreeSet::from([0])),
            BTreeSet::new()
        );
    }

    /// T17a: without the loan the same use fails again, so it is stale;
    /// a lent use whose `as_seen` changes (it reads the moved include) is
    /// stale too.
    #[test]
    fn unlent_or_changed_lent_use_stays_stale() {
        let files = MemFiles::new().run("ci.yml", LENT);
        let token = "reg.example.com/lit:1.0";
        let first = lent_model(&files, token, true);
        let without = lent_model(&files, token, false);
        assert_eq!(
            stale_of(&first, &without, &BTreeSet::new()),
            BTreeSet::from([0])
        );
        let mut changed = lent_model(&files, token, false);
        let at = changed.uses[0].at.clone();
        let Err(f) = &mut changed.uses[0].value else {
            panic!("lent_model(.., false) fails its use");
        };
        f.as_seen = Some(Composed {
            parts: vec![Part::Literal {
                at,
                range: 0..3,
                text: "new".to_string(),
            }],
        });
        assert_eq!(
            stale_of(&first, &changed, &BTreeSet::from([0])),
            BTreeSet::from([0])
        );
    }

    /// The edited group's use composes to its planned text; the other use
    /// is unchanged: every splice is kept.
    #[test]
    fn post_check_accepts_planned_text() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, second, group) = go_pinned();
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let m = merged(vec![group], Vec::new());
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
    }

    /// (b): a use outside every edited group composes differently.
    #[test]
    fn post_check_refuses_edit_changing_other_use() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, mut second, group) = go_pinned();
        recompose(&mut second, 1, "alpine:9.99");
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
        assert_eq!(out.routed[0].plan.status, Status::Unresolved);
    }

    /// V §5.4 step 7 (c), D419: a site group's pin at its use's own site:
    /// the use composes to its planned text, the digest included, and the
    /// group keeps its pin and its comment.
    #[test]
    fn post_check_accepts_site_group_pin() {
        let text = "variables:\n  TAG: \"2.4.1\"\na:\n  image: reg/app:$TAG\n";
        let defs = [("TAG", "\"2.4.1\"")];
        let files = MemFiles::new().run("ci.yml", text);
        let pin = format!("@{}", fake_digest("reg/app:2.4.1"));
        let at = text.find("$TAG\n").unwrap() + "$TAG".len();
        let splices = vec![
            Splice::insert(at, pin.clone()),
            Splice::insert(at, "  # 2.4.1"),
        ];
        let edited = MemFiles::new().run("ci.yml", &crate::edit::apply(text, &splices));
        let second = uses_model(&edited, &defs, &[&format!("reg/app:$TAG{pin}")]);
        assert_eq!(
            second.uses[0].value.as_ref().unwrap().text(),
            format!("reg/app:2.4.1{pin}")
        );
        let fake = FakeModel::new(vec![uses_model(&files, &defs, &["reg/app:$TAG"]), second]);
        let first = first_of(&fake, &files);
        let splices = splices.into_iter().map(|s| (FileId(0), s)).collect();
        let m = merged(
            vec![routed(0, pin_plan("reg/app:2.4.1"), splices)],
            Vec::new(),
        );
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
    }

    const FAILED: &str =
        "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\nb:\n  image: $IMG\n";

    /// `a: $GO_IMAGE` (use 0, `GO_IMAGE` written as `go`) and `b: $IMG`
    /// (use 1): failed with `b`'s reason, or composed as `b`'s text.
    fn failed_beside(files: &MemFiles, go: &str, b: Result<&str, Skip>) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        def_use(&mut m, "ci.yml", "GO_IMAGE", go, "$GO_IMAGE");
        let at = m.site("ci.yml", "$IMG");
        let reason = b.clone().err().unwrap_or(Skip::new(ReasonClass::Error, ""));
        m.use_err("image", at, "b", reason, &[]);
        let mut p = m.build();
        if let Ok(text) = b {
            recompose(&mut p, 1, text);
        }
        p
    }

    /// `FAILED` with `GO_IMAGE` pinned: the files, both models and the group.
    fn failed_case(
        before: Result<&str, Skip>,
        after: Result<&str, Skip>,
    ) -> (MemFiles, FakeModel, Routed) {
        let files = MemFiles::new().run("ci.yml", FAILED);
        let (text, s) = pinned(FAILED, "golang:1.22");
        let edited = MemFiles::new().run("ci.yml", &text);
        let go = format!("golang:1.22@{}", fake_digest("golang:1.22"));
        let fake = FakeModel::new(vec![
            failed_beside(&files, "golang:1.22", before),
            failed_beside(&edited, &go, after),
        ]);
        let group = routed(0, pin_plan("golang:1.22"), vec![(FileId(0), s)]);
        (files, fake, group)
    }

    /// F1 (D399 amended): a use that fails before and after the edits is
    /// unchanged, whatever its reason's text or class (an include ref the
    /// reason quotes was pinned); the group keeps its splices.
    #[test]
    fn failed_use_failing_otherwise_is_unchanged() {
        let before = Skip::new(ReasonClass::Follow, "include g/p@1.0.0 is not followed");
        let same_class = Skip::new(ReasonClass::Follow, "include g/p@6daf17a is not followed");
        let other_class = Skip::new(ReasonClass::Error, "another reason");
        for after in [same_class, other_class] {
            let (files, fake, group) = failed_case(Err(before.clone()), Err(after));
            let first = first_of(&fake, &files);
            let m = merged(vec![group], Vec::new());
            assert_eq!(run(&fake, &files, &first, m.clone()), m);
        }
    }

    /// F1 guard: an edit that makes a failed use resolve changes it.
    #[test]
    fn failed_use_resolving_is_changed() {
        let before = Skip::new(ReasonClass::Follow, "include g/p@1.0.0 is not followed");
        let (files, fake, group) = failed_case(Err(before), Ok("alpine:3.20"));
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
    }

    /// F1 guard: an edit that makes a resolved use fail changes it.
    #[test]
    fn resolved_use_failing_is_changed() {
        let after = Skip::new(ReasonClass::Follow, "include g/p@1.0.0 is not followed");
        let (files, fake, group) = failed_case(Ok("alpine:3.20"), Err(after));
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
    }

    /// (a): the edited group's use does not compose to its planned text
    /// (the splice wrote another digest than the plan).
    #[test]
    fn post_check_refuses_wrong_planned_text() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, mut second, mut group) = go_pinned();
        let wrong = format!("golang:1.22@{}", fake_digest("other"));
        recompose(&mut second, 0, &wrong);
        group.splices[0].1.text = format!("@{}", fake_digest("other"));
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
    }

    /// (b): a use missing from the second model, and a second-model use
    /// with no first-model counterpart, are changed uses.
    #[test]
    fn post_check_missing_or_new_use_is_changed() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (edited, mut missing, group) = go_pinned();
        missing.uses.truncate(1);
        let (_, mut new, _) = go_pinned();
        let mut extra = new.uses[1].clone();
        extra.at = Model::over(&edited).site("ci.yml", "alpine:3.20");
        new.uses.push(extra);
        for second in [missing, new] {
            let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
            let first = first_of(&fake, &files);
            let out = run(
                &fake,
                &files,
                &first,
                merged(vec![group.clone()], Vec::new()),
            );
            assert_blocked(&out.routed[0]);
        }
    }

    /// §K R3: the post-check's walks are linear in the uses.
    #[test]
    fn post_check_budget() {
        let n = 200;
        let mut text = String::from("variables:\n");
        text.extend((0..n).map(|k| format!("  V{k}: img{k}:1.0\n")));
        text.extend((0..n).map(|k| format!("j{k}:\n  image: $V{k}\n")));
        let model = |files: &MemFiles, first: &str| {
            let mut m = Model::over(files);
            def_use(&mut m, "ci.yml", "V0", first, "$V0\n");
            for k in 1..n {
                def_use(
                    &mut m,
                    "ci.yml",
                    &format!("V{k}"),
                    &format!("img{k}:1.0"),
                    &format!("$V{k}\n"),
                );
            }
            m.build()
        };
        let files = MemFiles::new().run("ci.yml", &text);
        let (written, s) = pinned(&text, "img0:1.0");
        let edited = MemFiles::new().run("ci.yml", &written);
        let pinned0 = format!("img0:1.0@{}", fake_digest("img0:1.0"));
        let fake = FakeModel::new(vec![model(&files, "img0:1.0"), model(&edited, &pinned0)]);
        let first = first_of(&fake, &files);
        let m = merged(
            vec![routed(0, pin_plan("img0:1.0"), vec![(FileId(0), s)])],
            Vec::new(),
        );
        super::super::steps::budget(4 * n);
        let out = run(&fake, &files, &first, m.clone());
        super::super::steps::budget(usize::MAX);
        assert_eq!(out, m);
    }

    const ONE: &str = "variables:\n  IMG1: reg.example.com/one:1.0\na:\n  image: $IMG1\nc:\n  image: $IMG1-slim\n";
    const TWO: &str = "variables:\n  IMG2: reg.example.com/two:1.0\nb:\n  image: $IMG2\nd:\n  image: busybox:1.36\n";
    const IMG1: &str = "reg.example.com/one:1.0";
    const IMG2: &str = "reg.example.com/two:1.0";

    fn one_two(one: &str, two: &str) -> MemFiles {
        MemFiles::new().run("one.yml", one).run("two.yml", two)
    }

    /// `token` with its fake pin appended.
    fn with_pin(token: &str) -> String {
        format!("{token}@{}", fake_digest(token))
    }

    /// `a: $IMG1`, `c: $IMG1-slim` (both in `one.yml`) and `b: $IMG2`
    /// (`two.yml`), the definitions written as given.
    fn one_two_model(files: &MemFiles, img1: &str, img2: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let at = m.site("one.yml", img1);
        let lit = m.lit(&at);
        let d1 = m.def("IMG1", at, "global");
        let a = m.site("one.yml", "$IMG1");
        m.use_ok("image", a, "a", vec![var(d1, vec![lit.clone()])]);
        let c = m.site("one.yml", "$IMG1-slim");
        let slim = Part::Literal {
            at: c.clone(),
            range: 5..10,
            text: "-slim".to_string(),
        };
        m.use_ok("image", c, "c", vec![var(d1, vec![lit]), slim]);
        def_use(&mut m, "two.yml", "IMG2", img2, "$IMG2");
        m.build()
    }

    /// B.T9b: `c` reads group 1's edit site and changes: only `one.yml` is
    /// blocked; group 2 and `two.yml`'s per-file pin keep their edits.
    #[test]
    fn post_check_blames_only_the_reading_file() {
        let files = one_two(ONE, TWO);
        let (one_w, s1) = pinned(ONE, IMG1);
        let (_, s2) = pinned(TWO, IMG2);
        let (_, sb) = pinned(TWO, "busybox:1.36");
        let two_w = crate::edit::apply(TWO, &[s2.clone(), sb.clone()]);
        let fake = FakeModel::new(vec![
            one_two_model(&files, IMG1, IMG2),
            one_two_model(&one_two(&one_w, &two_w), &with_pin(IMG1), &with_pin(IMG2)),
            one_two_model(&one_two(ONE, &two_w), IMG1, &with_pin(IMG2)),
        ]);
        let first = first_of(&fake, &files);
        let g1 = routed(0, pin_plan(IMG1), vec![(FileId(0), s1)]);
        let g2 = routed(1, pin_plan(IMG2), vec![(FileId(1), s2)]);
        let m = merged(vec![g1, g2], vec![(FileId(1), pin(sb))]);
        let out = run(&fake, &files, &first, m.clone());
        assert_blocked(&out.routed[0]);
        assert_eq!(out.routed[1], m.routed[1]);
        assert_eq!(out.per_file, m.per_file);
    }

    const ONE_E: &str =
        "variables:\n  IMG1: reg.example.com/one:1.0\na:\n  image: $IMG1\ne:\n  image: $BASE\n";
    const THREE: &str = "variables:\n  BASE: alpine:3.20\n";

    /// `a: $IMG1` and `e: $BASE` in `one.yml`, `BASE` defined in
    /// `three.yml`.
    fn base_model(files: &MemFiles, img1: &str, base: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        def_use(&mut m, "one.yml", "IMG1", img1, "$IMG1");
        let at = m.site("three.yml", base);
        let lit = m.lit(&at);
        let d = m.def("BASE", at, "global");
        let e = m.site("one.yml", "$BASE");
        m.use_ok("image", e, "e", vec![var(d, vec![lit])]);
        m.build()
    }

    /// B.T9b: the changed use `e` reads a per-file splice in `three.yml`:
    /// only that file is blocked, though `e` is written in `one.yml`,
    /// which holds group 1's edit.
    #[test]
    fn per_file_pin_blames_its_file() {
        let three =
            |one: &str, three: &str| MemFiles::new().run("one.yml", one).run("three.yml", three);
        let files = three(ONE_E, THREE);
        let (one_w, s1) = pinned(ONE_E, IMG1);
        let (three_w, sb) = pinned(THREE, "alpine:3.20");
        let fake = FakeModel::new(vec![
            base_model(&files, IMG1, "alpine:3.20"),
            base_model(
                &three(&one_w, &three_w),
                &with_pin(IMG1),
                &with_pin("alpine:3.20"),
            ),
            base_model(&three(&one_w, THREE), &with_pin(IMG1), "alpine:3.20"),
        ]);
        let first = first_of(&fake, &files);
        let g1 = routed(0, pin_plan(IMG1), vec![(FileId(0), s1)]);
        let m = merged(vec![g1], vec![(FileId(1), pin(sb))]);
        let out = run(&fake, &files, &first, m.clone());
        assert_eq!(out.routed, m.routed);
        assert_pin_blocked(&out, FileId(1));
    }

    /// B.T9b: a changed use that reads no edited scalar blames nobody:
    /// every file of `E` is blocked.
    #[test]
    fn unattributable_change_blocks_all() {
        let model = |files: &MemFiles, go: &str, img2: &str| {
            let mut m = Model::over(files);
            def_use(&mut m, "ci.yml", "GO_IMAGE", go, "$GO_IMAGE");
            def_use(&mut m, "ci.yml", "OTHER", "alpine:3.20", "$OTHER");
            def_use(&mut m, "two.yml", "IMG2", img2, "$IMG2");
            m.build()
        };
        let both = |ci: &str, two: &str| MemFiles::new().run("ci.yml", ci).run("two.yml", two);
        let files = both(CI, TWO);
        let (ci_w, s1) = pinned(CI, "golang:1.22");
        let (two_w, s2) = pinned(TWO, IMG2);
        let mut second = model(
            &both(&ci_w, &two_w),
            &with_pin("golang:1.22"),
            &with_pin(IMG2),
        );
        recompose(&mut second, 1, "alpine:9.99");
        let fake = FakeModel::new(vec![model(&files, "golang:1.22", IMG2), second]);
        let first = first_of(&fake, &files);
        let g1 = routed(0, pin_plan("golang:1.22"), vec![(FileId(0), s1)]);
        let g2 = routed(1, pin_plan(IMG2), vec![(FileId(1), s2)]);
        let out = run(&fake, &files, &first, merged(vec![g1, g2], Vec::new()));
        assert_blocked(&out.routed[0]);
        assert_blocked(&out.routed[1]);
    }

    /// Offsets through a pin of 2 bytes at 10: after it they move by 2,
    /// and back; inside the inserted text they map to its start.
    #[test]
    fn shift_and_back_round_trip() {
        let m = merged(Vec::new(), vec![(FileId(0), pin(Splice::insert(10, "@x")))]);
        let sp = Splices::of(&m, &BTreeSet::from([FileId(0)]));
        let id = FileId(0);
        assert_eq!([5, 10, 20].map(|at| sp.shift(id, at)), [5, 12, 22]);
        assert_eq!([5, 11, 12, 22].map(|at| sp.back(id, at)), [5, 10, 10, 20]);
        assert_eq!(sp.shift(FileId(1), 20), 20);
    }

    const OTHER_FILE: &str = "c:\n  image: alpine:3.20\n";

    /// The files of `post_check_blames_only_the_reading_file` plus
    /// `other.yml`, which no use reads, with a per-file pin; round 1 fails
    /// for group 0 (`c` changes); `round2` makes the model of round 2.
    fn rounds(
        round2: impl FnOnce(Project<FakeTarget>) -> Project<FakeTarget>,
    ) -> (MemFiles, FakeModel, Merged) {
        let files = one_two(ONE, TWO).run("other.yml", OTHER_FILE);
        let (one_w, s1) = pinned(ONE, IMG1);
        let (_, s2) = pinned(TWO, IMG2);
        let (_, sb) = pinned(TWO, "busybox:1.36");
        let (_, so) = pinned(OTHER_FILE, "alpine:3.20");
        let two_w = crate::edit::apply(TWO, &[s2.clone(), sb.clone()]);
        let fake = FakeModel::new(vec![
            one_two_model(&files, IMG1, IMG2),
            one_two_model(&one_two(&one_w, &two_w), &with_pin(IMG1), &with_pin(IMG2)),
            round2(one_two_model(&one_two(ONE, &two_w), IMG1, &with_pin(IMG2))),
        ]);
        let g1 = routed(0, pin_plan(IMG1), vec![(FileId(0), s1)]);
        let g2 = routed(1, pin_plan(IMG2), vec![(FileId(1), s2)]);
        let pins = vec![(FileId(1), pin(sb)), (FileId(2), pin(so))];
        (files, fake, merged(vec![g1, g2], pins))
    }

    /// B.T10: round 2 fails too: no edit in a file a use reads (groups and
    /// per-file pins); the pin in `other.yml` stays.
    #[test]
    fn second_failure_drops_all_project_edits() {
        let (files, fake, m) = rounds(|mut p| {
            recompose(&mut p, 2, "reg.example.com/two:9.9");
            p
        });
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, m.clone());
        assert_eq!(fake.calls.get().project, 3);
        assert_blocked(&out.routed[0]);
        assert_blocked(&out.routed[1]);
        assert_pin_blocked(&out, FileId(1));
        assert_eq!(out.per_file[&FileId(2)], m.per_file[&FileId(2)]);
    }

    /// B.T10: round 2 passes: the groups that did not fail keep their
    /// edits.
    #[test]
    fn second_round_keeps_good_groups() {
        let (files, fake, m) = rounds(|p| p);
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, m.clone());
        assert_eq!(fake.calls.get().project, 3);
        assert_blocked(&out.routed[0]);
        assert_eq!(out.routed[1], m.routed[1]);
        assert_eq!(out.per_file, m.per_file);
    }

    /// B.T10, Q1: before round 2, `drop_pins` gets exactly round 1's failed
    /// groups.
    #[test]
    fn round_two_calls_drop_pins_with_failed_groups() {
        let (files, fake, m) = rounds(|p| p);
        let first = first_of(&fake, &files);
        let calls = std::cell::RefCell::new(Vec::new());
        let record =
            |_: &mut Merged, failed: &BTreeSet<usize>| calls.borrow_mut().push(failed.clone());
        run_with(&fake, &files, &first, m, &record);
        assert_eq!(calls.into_inner(), [BTreeSet::from([0])]);
    }

    /// B.T10, M4b: round 1's model is dropped before round 2 builds one: at
    /// every `project()` entry at most one model (the first) is alive.
    #[test]
    fn round_two_drops_round_one_model() {
        let (files, fake, m) = rounds(|p| p);
        let first = first_of(&fake, &files);
        run(&fake, &files, &first, m);
        assert_eq!(*fake.live_at_entry.lock().unwrap(), [0, 1, 1]);
    }

    /// B.T10 (T26 F5, T30 M2): an exceeded post-check model verifies
    /// nothing: every group and per-file edit of `E` is unresolved with
    /// the cause's text; the pin in `other.yml` (outside `R`) stays.
    #[test]
    fn post_check_exceeded_unresolves_every_group() {
        for c in [Exceeded::Budget, Exceeded::ScanCut] {
            let files = one_two(ONE, TWO).run("other.yml", OTHER_FILE);
            let (_, fake, m) = rounds(|p| p);
            let mut models = fake.models.into_inner().unwrap();
            let second = models.remove(1).unwrap();
            models.insert(1, exceeded(second, c));
            let fake = FakeModel::new(models.into());
            let first = first_of(&fake, &files);
            let out = run(&fake, &files, &first, m.clone());
            let why = format!("internal: {}", exceeded_reason(c));
            for r in &out.routed {
                assert!(r.splices.is_empty(), "{r:?}");
                assert_eq!(r.row, Some(Skip::new(ReasonClass::Error, why.clone())));
            }
            let pin = &out.per_file[&FileId(1)].as_ref().unwrap()[0].finding;
            assert_eq!(
                (pin.status, pin.reason.as_deref()),
                (Status::Unresolved, Some(&why[..]))
            );
            assert_eq!(out.per_file[&FileId(2)], m.per_file[&FileId(2)]);
            assert_eq!(
                fake.calls.get().project,
                2,
                "no round after an exceeded model"
            );
        }
    }

    /// Guard (D397, M4a): an exceeded first model resolves no group (no
    /// `Ok` use), and its literal per-file pins stay without a second
    /// model.
    #[test]
    fn exceeded_model_resolves_no_group() {
        let files = one_two(ONE, TWO);
        let model = exceeded(one_two_model(&files, IMG1, IMG2), Exceeded::Budget);
        let states = vec![UseState::default(); model.uses.len()];
        let groups = super::super::decide::check(&model, &states, &files);
        assert!(groups.iter().all(|g| g.rep.is_none()), "{groups:?}");
        let fake = FakeModel::new(vec![model]);
        let first = first_of(&fake, &files);
        let (_, sb) = pinned(TWO, "busybox:1.36");
        let m = merged(Vec::new(), vec![(FileId(1), pin(sb))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 1);
    }

    /// Guard (D560; T46d, final L1): no followed file holds text, so step 7
    /// walks no includes; keys off (the default) records each run-file
    /// include unread (`NOT_READ_OFF`), which is not a followed text.
    #[test]
    fn keys_off_no_externals_walk() {
        let text = format!("c:\n  image: busybox:1.36\n{CI}");
        let run_files = MemFiles::new().run("ci.yml", &text);
        let mut files = crate::files::Followed::new(&run_files);
        let off = format!("is not read ({})", crate::follow::NOT_READ_OFF);
        files.insert(
            project("acme/go", "v1.0", "t.yml"),
            false,
            "acme/go:t.yml",
            Err(off),
        );
        let (written, s) = pinned(&text, "busybox:1.36");
        let edited = MemFiles::new().run("ci.yml", &written);
        let first = two_uses(&run_files, "golang:1.22", "alpine:3.20");
        let fake = FakeModel::new(vec![first, two_uses(&edited, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let m = merged(Vec::new(), vec![(FileId(0), pin(s))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
        assert!(fake.scopes.lock().unwrap().is_empty());
    }

    fn project(project: &str, git_ref: &str, file: &str) -> External {
        External::Project {
            host: "gitlab.example.com".into(),
            project: project.into(),
            git_ref: Some(git_ref.into()),
            file: file.into(),
        }
    }

    fn want(at: usize, alternatives: Vec<External>) -> Want {
        Want {
            label: String::new(),
            alternatives,
            in_followed_file: false,
            pos: (FileId(0), at),
        }
    }

    /// D560: a ref pin at the same include position (shifted by 5) maps
    /// to the key read; another project or file, a key the base already
    /// knows, an old key it never saw, or another position: no alias.
    #[test]
    fn aliases_only_ref_changes() {
        let sha = "a".repeat(40);
        let read = project("acme/go", "v1.0", "t.yml");
        let pinned = project("acme/go", &sha, "t.yml");
        let known = project("acme/x", "v2", "t.yml");
        let known_pinned = project("acme/x", &sha, "t.yml");
        let base_files = MemFiles::new().run("ci.yml", "");
        let mut base = crate::files::Followed::new(&base_files);
        for e in [&read, &known, &known_pinned] {
            base.insert(e.clone(), false, "l", Ok(Arc::from("x: 1\n")));
        }
        let before = vec![
            want(10, vec![read.clone()]),
            want(20, vec![read.clone()]),
            want(30, vec![read.clone()]),
            want(40, vec![known]),
            want(50, vec![project("acme/y", "v1", "t.yml")]),
            want(60, vec![read.clone()]),
        ];
        let after = vec![
            want(15, vec![pinned.clone()]),
            want(25, vec![project("acme/other", &sha, "t.yml")]),
            want(35, vec![project("acme/go", &sha, "u.yml")]),
            want(45, vec![known_pinned]),
            want(55, vec![project("acme/y", &sha, "t.yml")]),
            want(66, vec![project("acme/go", &"b".repeat(40), "t.yml")]),
        ];
        let got = rekeys(before, after, |_, at| at + 5, &base);
        let got: Vec<(External, External)> = got.into_iter().map(|r| (r.new, r.old)).collect();
        assert_eq!(got, [(pinned, read)]);
    }

    /// D568 (final M1): only a pure pin keeps the key read. The group
    /// or per-file finding whose splice rewrites the include's ref pins (a
    /// group records a version: `ref: v1.0` -> `@<sha>  # v1.0`); an update
    /// (`# v1.1`), a re-pin that keeps the comment (a moved tag), an edit
    /// before the include or none moves to a version this run did not read.
    #[test]
    fn moved_to_only_pure_pins() {
        let sha = "a".repeat(40);
        let text = "include:\n  - project: acme/go\n    ref: v1.0\n    file: t.yml\n";
        let files = MemFiles::new().run("ci.yml", text);
        let at = (text.find("v1.0").unwrap(), 4);
        let r = Rekey {
            new: project("acme/go", &sha, "t.yml"),
            old: project("acme/go", "v1.0", "t.yml"),
            label: "acme/go:t.yml".into(),
            pos: (FileId(0), text.find("project").unwrap()),
        };
        let moved = |g: Vec<Routed>| moved_to(&merged(g, Vec::new()), &files, &r);
        assert_eq!(
            moved(vec![group(Status::Pinned, Some("v1.0"), at, &sha)]),
            None
        );
        let to = |v: &str| Some(format!("updated to {v}"));
        let update = group(Status::Updated, Some("v1.1"), at, &sha);
        assert_eq!(moved(vec![update]), to("v1.1"));
        assert_eq!(moved(vec![group(Status::Pinned, None, at, &sha)]), to(&sha));
        assert_eq!(
            moved(vec![group(Status::Pinned, Some("v1.0"), (0, 4), &sha)]),
            to(&sha)
        );
        assert_eq!(moved(Vec::new()), to(&sha));
        let row = |status| per_file_row(status, at, &sha, Some("  # v1.0"));
        assert_eq!(moved_to(&row(Status::Pinned), &files, &r), None);
        let row = per_file_row(Status::Updated, at, &sha, Some("  # v1.1"));
        assert_eq!(moved_to(&row, &files, &r), to("v1.1"));
    }

    /// A group rewriting the ref at `at` (`len` bytes) to `sha`.
    fn group(
        status: Status,
        comment: Option<&str>,
        (at, len): (usize, usize),
        sha: &str,
    ) -> Routed {
        Routed {
            group: 0,
            plan: Plan {
                comment: comment.map(str::to_string),
                ..Plan::new(status)
            },
            splices: vec![(FileId(0), Splice::replace(at, at + len, sha.to_string()))],
            row: None,
        }
    }

    /// A per-file finding rewriting the ref at `at` (`len` bytes) to
    /// `sha`, with a comment edit after it when `comment` is set.
    fn per_file_row(
        status: Status,
        (at, len): (usize, usize),
        sha: &str,
        comment: Option<&str>,
    ) -> Merged {
        let end = at + len;
        let mut p = pin(Splice::replace(at, end, sha.to_string()));
        if let Some(c) = comment {
            p.finding
                .edits
                .push(Splice::replace(end, end, c.to_string()));
        }
        p.finding.status = status;
        merged(Vec::new(), vec![(FileId(0), p)])
    }

    /// D570 (spot check F1): an old ref that is already a commit (`ref:
    /// <sha>  # v1.0`) is never a pure pin: a pinned edit of it is the
    /// re-pin of a moved tag (per-file: no comment edit, the version kept;
    /// a group: none recorded), to a commit this run did not read. An
    /// update of it stays an update.
    #[test]
    fn moved_to_repin_of_commit_is_no_pin() {
        let (old, new) = ("4".repeat(40), "a".repeat(40));
        let text =
            format!("include:\n  - project: acme/go\n    ref: {old}  # v1.0\n    file: t.yml\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let at = (text.find(&old).unwrap(), 40);
        let r = Rekey {
            new: project("acme/go", &new, "t.yml"),
            old: project("acme/go", &old, "t.yml"),
            label: "acme/go:t.yml".into(),
            pos: (FileId(0), text.find("project").unwrap()),
        };
        let repinned = Some("re-pinned to aaaaaaaaaaaa".to_string());
        let row = per_file_row(Status::Pinned, at, &new, None);
        assert_eq!(moved_to(&row, &files, &r), repinned);
        let g = |status, comment| merged(vec![group(status, comment, at, &new)], Vec::new());
        assert_eq!(moved_to(&g(Status::Pinned, None), &files, &r), repinned);
        assert_eq!(
            moved_to(&g(Status::Pinned, Some("v1.0")), &files, &r),
            repinned
        );
        let up = Some("updated to v1.1".to_string());
        assert_eq!(moved_to(&g(Status::Updated, Some("v1.1")), &files, &r), up);
    }

    /// D627 with D568, through the pass: an include update leaves the uses
    /// that read its old version unwritten after the guard, so the re-pin
    /// sharing the line's comment waits too: only the include is edited.
    #[tokio::test]
    async fn updated_drop_takes_the_line() {
        let (sha, held) = ("a".repeat(40), fake_digest("held"));
        let images = [format!("a:$A@{held}"), format!("b:$B@{held}")];
        let list = images.join(", ");
        let head = "include:\n  - project: acme/go\n    ref: v1.0\n    file: t.yml\nj:\n";
        let text = format!("{head}  s: [{list}]  # 1, 1\n");
        let files = MemFiles::new().run("ci.yml", &text);
        // Use 0 is the include, uses 1 and 2 the images; `a` is what `$A@…`
        // reads.
        let model = |files: &MemFiles, git_ref: &str, a: Option<&str>| {
            let mut m = Model::over(files);
            let at = m.site("ci.yml", git_ref);
            let lit = m.lit(&at);
            m.use_ok("include", at, "include", vec![lit]);
            for token in &images {
                let at = Site {
                    comment_ok: true,
                    ..m.site("ci.yml", token)
                };
                let lit = m.lit(&at);
                m.use_ok("image", at, "j", vec![lit]);
            }
            let mut p = m.build();
            if let Some(a) = a {
                recompose(&mut p, 1, a);
            }
            p
        };
        let edited = text.replace("ref: v1.0", &format!("ref: {sha}  # v1.1"));
        let after = MemFiles::new().run("ci.yml", &edited);
        let models = vec![
            model(&files, "v1.0", None),
            model(&files, "v1.0", Some("a:unread")),
            model(&after, &sha, None),
        ];
        let update = Plan {
            edits: vec![TextEdit {
                range: 0..4,
                with: sha.clone(),
            }],
            comment: Some("v1.1".into()),
            ..Plan::new(Status::Updated)
        };
        let repin = |tag: &str| Plan {
            edits: vec![TextEdit {
                range: 5..76,
                with: fake_digest("new"),
            }],
            comment: Some(tag.into()),
            ..Plan::new(Status::Pinned)
        };
        let include = Want {
            label: "acme/go@v1.0:t.yml".into(),
            ..want(
                text.find("project").unwrap(),
                vec![project("acme/go", "v1.0", "t.yml")],
            )
        };
        let mut fake = FakeModel::new(models)
            .wants(vec![include])
            .plan(0, update)
            .plan(1, repin("2"))
            .plan(2, repin("3"));
        fake.on_line = true;
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        let phase = async |_: &tokio::sync::Semaphore| {
            let mut f = crate::files::Followed::new(&files);
            let read = project("acme/go", "v1.0", "t.yml");
            f.insert(read, false, "acme/go@v1.0:t.yml", Ok(Arc::from("x: 1\n")));
            f
        };
        let ctx = crate::run::Ctx::new(
            crate::run::UpdatePolicy::for_tests(),
            0,
            crate::run::ResolverEnv::default(),
        );
        let out = super::super::over(&fake, &ctx, i, phase)
            .await
            .expect("a pass");
        let rows = out.files[&FileId(0)].as_ref().expect("rows");
        let findings: Vec<Finding> = rows.iter().map(|r| r.finding.clone()).collect();
        assert_eq!(apply_edits(&text, &findings), edited, "{findings:#?}");
        let why = update_not_read("acme/go@v1.0:t.yml", "updated to v1.1");
        let unit = format!("not written: another image on this line is refused ({why})");
        let seen: Vec<_> = (findings.iter())
            .map(|f| (f.status, f.reason.as_deref().map(str::to_string)))
            .collect();
        let stale = format!("stale pin {} kept: {unit}", &held[..19]);
        let want = [
            (Status::Updated, None),
            (Status::Skipped, Some(why)),
            (Status::Unresolved, Some(stale)),
        ];
        assert_eq!(seen, want);
    }
}

//! Step 8 of the pass (V §5.4; D400): group splices merged with the
//! per-file findings (one edit per scalar, touching splices conflict,
//! refused edit sites and non-run files never written, definitions read by
//! unpinned uses not pinned per file), then the write guards of
//! `plan_file` over the merged set, before the post-check. Lane M.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::edit::Splice;
use crate::origin::{DefId, Definition, FileId, Plan, Project, Site};
use crate::plugin::{Finding, ProjectFiles, ScanError};
use crate::report::{ReasonClass, Skip, Status};
use crate::run::{self, INVALID, OVERLAP, overlaps, unresolve};
use crate::share::{NAME_MAX, Seen, TEXT_MAX, clip};

use super::{GroupPlan, Merged, Planned, Reserved, Routed, UseState};

/// The row of a group with a splice in a context file (delta review L1).
const OUTSIDE_RUN: &str = "internal: edit outside the run files";

/// The post-check's failure text (D399), for a group in `def_pins`'s
/// `failed` that has no row yet.
const BLOCKED: &str = "internal: edit changes another reference";

/// Step 8 (D400; §F.12): the per-file findings and the routed groups as
/// one splice set: no splice outside the run files, one edit per scalar,
/// no per-file pin at a definition an unpinned use reads, then touching
/// splices.
#[allow(clippy::too_many_arguments)]
pub(crate) fn merge<T>(
    per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    reserved: &Reserved,
    routed: Vec<Routed>,
    groups: &[GroupPlan],
    project: &Project<T>,
    states: &[UseState],
    files: &dyn ProjectFiles,
) -> Merged {
    let mut m = Merged { routed, per_file };
    outside_run(&mut m, files);
    edit_sites(&mut m, reserved, groups, files);
    def_pins(&mut m, project, states, groups, &BTreeSet::new());
    touching(&mut m);
    m
}

/// Delta review L1 (spec step 8: a context file is never written): a group
/// with a splice outside the run files is dropped whole, in release builds
/// too (`route::edits` only `debug_assert`s it).
fn outside_run(m: &mut Merged, files: &dyn ProjectFiles) {
    let why = Skip::new(ReasonClass::Error, OUTSIDE_RUN);
    let run = |id: &FileId| files.file(*id).is_some_and(|f| f.in_run);
    for r in &mut m.routed {
        if !r.splices.iter().all(|(id, _)| run(id)) {
            drop_group(r, &why);
        }
    }
}

/// A per-file finding on a group's edit site (D400): dropped with its
/// comment insertion when the group has no splices (refused, all-off,
/// skipped by route or failed in the post-check: its row names why; delta
/// review M1) or gives the scalar the same new token (T43 N1: one edit,
/// the group's row); else it and the group are
/// `unresolved (internal: overlapping edits)` (delta review H2). A target
/// the per-file scan filtered out at the edit site (`reserved`: ignored,
/// kind off) is read as written: the group writes nothing, `skipped` in
/// D378's wording (checkpoint 2b H1b). A per-file `skipped`/`unresolved`
/// finding without edits there is read as written too: the group writes
/// nothing and its row carries the finding's status and reason (L2).
fn edit_sites(m: &mut Merged, reserved: &Reserved, groups: &[GroupPlan], files: &dyn ProjectFiles) {
    for (g, plan) in groups.iter().enumerate() {
        let site = &plan.group.site;
        let held =
            (reserved.get(&site.file).into_iter().flatten()).find(|(s, _)| site.span.contains(s));
        if let Some((_, drop)) = held {
            let shown = files.file(site.file).map_or("", |f| f.display.as_str());
            let (shown, line) = (clip(shown, TEXT_MAX), site.line + 1);
            let text = format!("the reference is also used in {shown}:{line} ({drop})");
            let why = Skip::new(ReasonClass::Shared, text);
            for r in m
                .routed
                .iter_mut()
                .filter(|r| r.group == g && !r.splices.is_empty())
            {
                stop_group(r, &why);
            }
        }
        let text = files.file(site.file).and_then(|f| f.text.as_deref().ok());
        let k = m
            .routed
            .iter()
            .position(|r| r.group == g && !r.splices.is_empty());
        let (Some(text), Some(Ok(rows))) = (text, m.per_file.get_mut(&site.file)) else {
            continue;
        };
        let theirs = k.map(|k| token_after(text, &site.span, in_file(&m.routed[k], site.file)));
        let col = site.span.start - text[..site.span.start].rfind('\n').map_or(0, |i| i + 1);
        let at = |f: &Finding, c: usize| f.line == site.line && c == col || edits_in(f, site);
        let (mut clash, mut kept) = (false, None);
        rows.retain_mut(|p| {
            if !at(&p.finding, p.col) {
                return true;
            }
            let Some(theirs) = &theirs else {
                return false;
            };
            if let Some(why) = as_written(&p.finding) {
                kept.get_or_insert(why);
                return false;
            }
            let mine = token_after(text, &site.span, p.finding.edits.iter());
            let same = theirs.is_some() && *theirs == mine;
            if !same {
                unresolve(&mut p.finding, overlap());
                clash = true;
            }
            !same
        });
        match (clash, kept, k) {
            (true, _, Some(k)) => drop_group(&mut m.routed[k], &overlap()),
            (false, Some((Status::Skipped, why)), Some(k)) => stop_group(&mut m.routed[k], &why),
            (false, Some((_, why)), Some(k)) => drop_group(&mut m.routed[k], &why),
            _ => {}
        }
    }
}

/// Checkpoint 2b L2: a per-file `skipped` or `unresolved` finding without
/// edits keeps its scalar as written; its status and reason become the
/// group's one row (the finding itself is dropped).
fn as_written(f: &Finding) -> Option<(Status, Skip)> {
    let problem = matches!(f.status, Status::Skipped | Status::Unresolved);
    let class = f.reason_class.unwrap_or(ReasonClass::Error);
    let why = Skip::new(class, f.reason.clone().unwrap_or_default());
    (problem && f.edits.is_empty()).then_some((f.status, why))
}

/// L8: a group splice (value edit or comment insertion) and a per-file
/// splice that overlap (`run.rs` `overlaps`) or touch conflict: both
/// `unresolved (internal: overlapping edits)`, the group whole. Per-file
/// splices are never compared with each other, so their comment insertions
/// at one offset stay legal; comparing them one by one equals comparing
/// the `coalesce_comments` result, which keeps their offset.
fn touching(m: &mut Merged) {
    let mut hit = BTreeSet::new();
    for (&id, rows) in m.per_file.iter_mut() {
        for p in rows.iter_mut().flatten() {
            let mine = &p.finding.edits;
            let clashes: Vec<usize> = (m.routed.iter().enumerate())
                .filter(|(_, r)| {
                    in_file(r, id).any(|g| mine.iter().any(|s| overlaps(s, g) || touch(s, g)))
                })
                .map(|(k, _)| k)
                .collect();
            if !clashes.is_empty() {
                unresolve(&mut p.finding, overlap());
                hit.extend(clashes);
            }
        }
    }
    for k in hit {
        drop_group(&mut m.routed[k], &overlap());
    }
}

/// Same insertion point, or one ends where the other starts (§F.12).
fn touch(a: &Splice, b: &Splice) -> bool {
    a.start == b.start || a.end == b.start || b.end == a.start
}

/// The token at `span` after the value edits among `edits` (comment
/// insertions aside); `None` when one crosses the token's bounds.
fn token_after<'s>(
    text: &str,
    span: &Range<usize>,
    edits: impl Iterator<Item = &'s Splice>,
) -> Option<String> {
    let near = |s: &&Splice| !is_comment(s) && s.start <= span.end && span.start <= s.end;
    let mut inside: Vec<&Splice> = edits.filter(near).collect();
    inside.sort_by_key(|s| (s.start, s.end));
    let within = inside
        .iter()
        .all(|s| span.start <= s.start && s.end <= span.end);
    if !within || inside.windows(2).any(|w| w[0].end > w[1].start) {
        return None;
    }
    let mut token = text[span.clone()].to_string();
    for s in inside.iter().rev() {
        token.replace_range(s.start - span.start..s.end - span.start, &s.text);
    }
    Some(token)
}

/// A trailing-comment insertion (`edit.rs` `is_comment`, `"  # "`).
fn is_comment(s: &Splice) -> bool {
    s.start == s.end && s.text.starts_with("  # ")
}

/// Whether one of `f`'s value edits lies inside the token at `site`.
fn edits_in(f: &Finding, site: &Site) -> bool {
    let span = &site.span;
    let inside = |s: &Splice| !is_comment(s) && span.start <= s.start && s.end <= span.end;
    f.line == site.line && f.edits.iter().any(inside)
}

/// Group `r`'s splices in file `id`.
fn in_file(r: &Routed, id: FileId) -> impl Iterator<Item = &Splice> {
    r.splices
        .iter()
        .filter(move |(f, _)| *f == id)
        .map(|(_, s)| s)
}

/// A group is written whole or not at all: every splice dropped, `why` as
/// its plan and row.
fn drop_group(r: &mut Routed, why: &Skip) {
    r.splices.clear();
    r.plan = Plan::unresolved(why.clone());
    r.row = Some(why.clone());
}

/// A group that writes nothing for a policy reason: every splice dropped,
/// `skipped (<why>)` as its plan and row.
fn stop_group(r: &mut Routed, why: &Skip) {
    r.splices.clear();
    r.plan = Plan::skipped(why.clone());
    r.row = Some(why.clone());
}

fn overlap() -> Skip {
    Skip::new(ReasonClass::Error, OVERLAP)
}

/// Q1 of §L.3 (D378, D400): a per-file pin at a definition that is no
/// group's edit site becomes `skipped` in D378's wording, its edits and
/// comment insertion dropped, when a use reading the definition is outside
/// a group that passes: failed, dropped or `off`, of a group that writes
/// nothing and says why, or of a group in `failed` (the post-check's,
/// B.T10). The first such use names it: failed before dropped/`off` before
/// group, then project order. `merge` calls it with `failed = ∅`.
pub(crate) fn def_pins<T>(
    m: &mut Merged,
    project: &Project<T>,
    states: &[UseState],
    groups: &[GroupPlan],
    failed: &BTreeSet<usize>,
) {
    let sites: BTreeSet<_> = (groups.iter().map(|g| &g.group.site))
        .map(|s| (s.file, s.span.start))
        .collect();
    let pinned = |d: &&Definition| {
        let rows = m.per_file.get(&d.at.file).and_then(|r| r.as_ref().ok());
        let pin = rows.is_some_and(|r| r.iter().any(|p| edits_in(&p.finding, &d.at)));
        pin && !sites.contains(&(d.at.file, d.at.span.start))
    };
    let defs: Vec<&Definition> = project.defs.iter().filter(pinned).collect();
    if defs.is_empty() {
        return;
    }
    let reads: Vec<BTreeSet<DefId>> = (project.uses.iter())
        .map(|u| {
            u.value
                .as_ref()
                .map_or_else(|f| f.defs.clone(), |c| c.defs())
        })
        .collect();
    let group_of: BTreeMap<usize, usize> = (groups.iter().enumerate())
        .flat_map(|(g, p)| p.group.uses.iter().map(move |&i| (i, g)))
        .collect();
    let cannot = |r: &str| format!(", which cannot be resolved ({})", clip(r, TEXT_MAX));
    let outside = |i: usize| -> Option<(u8, String)> {
        let seen = states.get(i).map(|s| &s.seen);
        let off = |s: &Seen| s.off.as_ref().map(|r| format!("pinning off by {r}"));
        match (
            &project.uses[i].value,
            seen.and_then(|s| s.dropped.clone().or_else(|| off(s))),
        ) {
            (Err(f), _) => Some((0, cannot(&f.reason.text))),
            (Ok(_), Some(what)) => Some((1, format!(" ({})", clip(&what, TEXT_MAX)))),
            (Ok(_), None) => {
                refusal(&m.routed, groups, *group_of.get(&i)?, failed).map(|r| (2, cannot(&r)))
            }
        }
    };
    let mut drops = Vec::new();
    for d in defs {
        let first = (0..reads.len()).filter(|&i| reads[i].contains(&d.id));
        let first = first
            .filter_map(|i| Some((outside(i)?, i)))
            .min_by_key(|((r, _), i)| (*r, *i));
        if let Some(((_, why), i)) = first {
            let ctx = clip(&project.uses[i].context, NAME_MAX);
            let text = format!("the reference is also used in {ctx}{why}");
            drops.push((&d.at, Skip::new(ReasonClass::Shared, text)));
        }
    }
    for (at, why) in drops {
        let rows = m.per_file.get_mut(&at.file).into_iter().flatten().flatten();
        for p in rows.filter(|p| edits_in(&p.finding, at)) {
            unresolve(&mut p.finding, why.clone());
            p.finding = p.finding.clone().skipped(why.clone());
        }
    }
}

/// Why group `g` writes nothing (its row, or its plan's reason when that is
/// no pin), or the post-check's text when it is in `failed`; `None`: it
/// passes.
fn refusal(
    routed: &[Routed],
    groups: &[GroupPlan],
    g: usize,
    failed: &BTreeSet<usize>,
) -> Option<String> {
    let r = routed.iter().find(|r| r.group == g);
    let pin = |r: &&Routed| matches!(r.plan.status, Status::Ok | Status::Pinned | Status::Updated);
    let planned = r.filter(|r| !pin(r)).and_then(|r| r.plan.reason.as_ref());
    let row = r
        .and_then(|r| r.row.as_ref())
        .or(groups.get(g)?.row.as_ref());
    let why = row.or(planned).map(|s| s.text.to_string());
    why.or_else(|| failed.contains(&g).then(|| BLOCKED.to_string()))
}

/// The write guards (`run::guard`) over every file's merged findings,
/// before the post-check (B.T11c, delta review H4): a mark on a per-file
/// finding stays on it; a group whose synthetic finding is marked loses
/// every splice with that reason (written whole or not at all), and a
/// group that edits without being pinned or updated just loses its
/// splices. A file without text writes nothing.
pub(crate) fn guard(m: &mut Merged, files: &dyn ProjectFiles) {
    let ids: BTreeSet<FileId> = (m.per_file.keys().copied())
        .chain(
            m.routed
                .iter()
                .flat_map(|r| r.splices.iter().map(|(f, _)| *f)),
        )
        .collect();
    for id in ids {
        let mut all = m.file_findings(id);
        if all.iter().all(|f| f.edits.is_empty()) {
            continue;
        }
        let Some((Ok(text), display)) = files.file(id).map(|f| (&f.text, &f.display)) else {
            m.block(&BTreeSet::from([id]), INVALID);
            continue;
        };
        run::guard(&mut all, text, display);
        let mut all = all.into_iter();
        if let Some(Ok(rows)) = m.per_file.get_mut(&id) {
            for (p, f) in rows.iter_mut().zip(&mut all) {
                p.finding = f;
            }
        }
        let groups = m
            .routed
            .iter_mut()
            .filter(|r| in_file(r, id).next().is_some());
        for (r, f) in groups.zip(all) {
            if f.status != r.plan.status {
                let why = f.reason.unwrap_or_default();
                drop_group(r, &Skip::new(ReasonClass::Error, why));
            } else if f.edits.is_empty() {
                r.splices.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Class, Plan, Site};
    use crate::plugin::Finding;
    use crate::report::{Notice, ReasonClass, Skip, Status};
    use crate::run::pass::fake::{FakeTarget, Model, var};
    use crate::share::{Group, Seen};

    const OVERLAP: &str = "internal: overlapping edits";
    const D1: &str = "@sha256:d1";
    const D2: &str = "@sha256:d2";
    /// The one run file of every case.
    const CI: FileId = FileId(0);

    fn site(files: &MemFiles, token: &str) -> Site {
        Model::over(files).site("ci.yml", token)
    }

    fn line_end(text: &str, at: &Site) -> usize {
        text[at.span.end..]
            .find('\n')
            .map_or(text.len(), |i| at.span.end + i)
    }

    /// A per-file pin of the token at `at` (the whole token replaced by
    /// itself + `digest`, as `pin_inline_image`), its column as the pass
    /// sets it (B.T3), and `comment` inserted at the line end when given.
    fn pin(text: &str, at: &Site, digest: &str, comment: Option<&str>) -> Planned {
        let token = &text[at.span.clone()];
        let new = format!("{token}{digest}");
        let mut edits = vec![Splice::replace(at.span.start, at.span.end, new.clone())];
        if let Some(c) = comment {
            edits.push(Splice::insert(line_end(text, at), format!("  # {c}")));
        }
        let line_start = text[..at.span.start].rfind('\n').map_or(0, |i| i + 1);
        Planned {
            finding: Finding {
                line: at.line,
                kind: "image",
                reference: token.to_string(),
                old: token.to_string(),
                new: Some(new),
                status: Status::Pinned,
                reason: None,
                reason_class: None,
                edits,
                follow_up: None,
                notice: Notice::Plain,
            },
            var: None,
            col: at.span.start - line_start,
        }
    }

    /// A resolved group with its edit site at `site`.
    fn plan_at(site: Site, uses: Vec<usize>) -> GroupPlan {
        GroupPlan {
            rep: uses.first().copied(),
            group: Group {
                site,
                def: None,
                class: Class::Variable,
                uses,
                mark: None,
            },
            outcomes: vec![],
            row: None,
        }
    }

    fn routed(group: usize, splices: Vec<Splice>) -> Routed {
        Routed {
            group,
            plan: Plan::new(Status::Pinned),
            splices: splices.into_iter().map(|s| (CI, s)).collect(),
            row: None,
        }
    }

    /// `merge` over `ci.yml`'s per-file `rows`, with no model uses.
    fn run(files: &MemFiles, rows: Vec<Planned>, groups: &[GroupPlan], r: Vec<Routed>) -> Merged {
        let per_file = BTreeMap::from([(CI, Ok(rows))]);
        merge(
            per_file,
            &Reserved::new(),
            r,
            groups,
            &Project::<FakeTarget>::default(),
            &[],
            files,
        )
    }

    fn rows(m: &Merged) -> &[Planned] {
        m.per_file[&CI].as_ref().unwrap()
    }

    fn assert_marked(f: &Finding, why: &str) {
        assert_eq!(
            (f.status, f.reason.as_deref()),
            (Status::Unresolved, Some(why))
        );
        assert!(f.edits.is_empty(), "{f:?}");
    }

    /// A group is written whole or not at all.
    fn assert_dropped(r: &Routed, why: &str) {
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.row, Some(Skip::new(ReasonClass::Error, why.to_string())));
        assert_eq!(
            r.plan,
            Plan::unresolved(Skip::new(ReasonClass::Error, why.to_string()))
        );
    }

    const TOOLS: &str =
        "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\na:\n  image: $TOOLS_IMAGE\n";

    /// T43 N1: a per-file target and a group at one scalar with the same
    /// new token are one edit; the group row reports it.
    #[test]
    fn image_paths_literal_def_one_edit() {
        let files = MemFiles::new().run("ci.yml", TOOLS);
        let at = site(&files, "reg.example.com/tools:1.0");
        let group = routed(0, vec![Splice::insert(at.span.end, D1)]);
        let per_file = vec![pin(TOOLS, &at, D1, Some("1.0"))];
        let m = run(
            &files,
            per_file,
            &[plan_at(at, vec![0])],
            vec![group.clone()],
        );
        assert!(rows(&m).is_empty(), "{:?}", rows(&m));
        assert_eq!(m.routed, vec![group]);
        let out = crate::run::apply_edits(TOOLS, &m.file_findings(CI));
        assert_eq!(out.matches(D1).count(), 1, "{out}");
        assert!(!out.contains('#'), "{out}");
    }

    const ANCHORED: &str = "a:\n  image: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/$IMG\n";

    /// Delta review H2: `a`'s scalar is pinned per file as `reg…/app` and is
    /// the edit site of `b`'s group, which reads it as another artifact: a
    /// different new token, so neither writes it.
    #[test]
    fn per_file_target_other_artifact_at_edit_site_conflicts() {
        let files = MemFiles::new().run("ci.yml", ANCHORED);
        let at = site(&files, "reg.example.com/app:1.0");
        let group = routed(0, vec![Splice::insert(at.span.end, D2)]);
        let per_file = vec![pin(ANCHORED, &at, D1, None)];
        let m = run(&files, per_file, &[plan_at(at, vec![0])], vec![group]);
        assert_marked(&rows(&m)[0].finding, OVERLAP);
        assert_dropped(&m.routed[0], OVERLAP);
        assert!(m.file_findings(CI).iter().all(|f| f.edits.is_empty()));
    }

    /// Checkpoint 2b H1b: the per-file target at the edit site was filtered
    /// out (`ignore`, a kind off): no finding there, but it is read as
    /// written, so the group writes nothing and its row is `skipped` in
    /// D378's wording.
    #[test]
    fn reserved_edit_site_group_not_written() {
        let files = MemFiles::new().run("ci.yml", ANCHORED);
        let at = site(&files, "reg.example.com/app:1.0");
        let group = routed(0, vec![Splice::insert(at.span.end, D2)]);
        let reserved = Reserved::from([(CI, vec![(at.span.start, "ignored".to_string())])]);
        let per_file = BTreeMap::from([(CI, Ok(vec![]))]);
        let groups = [plan_at(at.clone(), vec![0])];
        let project = Project::<FakeTarget>::default();
        let m = merge(
            per_file,
            &reserved,
            vec![group],
            &groups,
            &project,
            &[],
            &files,
        );
        let r = &m.routed[0];
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.plan.status, Status::Skipped);
        let want = format!(
            "the reference is also used in ci.yml:{} (ignored)",
            at.line + 1
        );
        assert_eq!(r.row.as_ref().map(|s| &*s.text), Some(want.as_str()));
        assert!(m.file_findings(CI).iter().all(|f| f.edits.is_empty()));
    }

    /// Checkpoint 2b L2: a per-file finding without edits at a group's
    /// edit site (`skipped`, or `unresolved` after a registry error) keeps
    /// the scalar as written: the group writes nothing and its one row
    /// carries the finding's status and reason, not the internal overlap.
    #[test]
    fn edit_less_finding_at_edit_site_carries_its_reason() {
        let files = MemFiles::new().run("ci.yml", ANCHORED);
        let at = site(&files, "reg.example.com/app:1.0");
        let cases = [
            (
                Status::Skipped,
                Skip::new(ReasonClass::Off, "pinning off by pin: off"),
            ),
            (
                Status::Unresolved,
                Skip::new(ReasonClass::Error, "registry error: 503"),
            ),
        ];
        for (status, why) in cases {
            let group = routed(0, vec![Splice::insert(at.span.end, D2)]);
            let mut row = pin(ANCHORED, &at, D1, None);
            row.finding.edits.clear();
            row.finding.new = None;
            row.finding = match status {
                Status::Skipped => row.finding.skipped(why.clone()),
                _ => row.finding.unresolved(why.clone()),
            };
            let m = run(
                &files,
                vec![row],
                &[plan_at(at.clone(), vec![0])],
                vec![group],
            );
            assert!(rows(&m).is_empty(), "{:?}", rows(&m));
            let r = &m.routed[0];
            assert!(r.splices.is_empty(), "{r:?}");
            assert_eq!(r.plan.status, status);
            assert_eq!(r.row.as_ref(), Some(&why));
        }
    }

    const TWO: &str = "a:\n  image: reg.example.com/a:1\nb:\n  image: reg.example.com/b:1\n";

    /// L8: a group splice that starts where a per-file splice ends, or at
    /// its start, conflicts: both unresolved, the whole group dropped.
    #[test]
    fn touching_splices_conflict() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let (a, b) = (
            site(&files, "reg.example.com/a:1"),
            site(&files, "reg.example.com/b:1"),
        );
        let far = Splice::insert(b.span.end, D2);
        let after = routed(0, vec![Splice::insert(a.span.end, "x"), far]);
        let per_file = vec![pin(TWO, &a, D1, None)];
        let m = run(
            &files,
            per_file,
            &[plan_at(b.clone(), vec![0])],
            vec![after],
        );
        assert_marked(&rows(&m)[0].finding, OVERLAP);
        assert_dropped(&m.routed[0], OVERLAP);
        let before = routed(0, vec![Splice::insert(b.span.start, "x")]);
        let (kept, at_b) = (pin(TWO, &a, D1, None), pin(TWO, &b, D1, None));
        let groups = [plan_at(site(&files, "a:"), vec![0])];
        let m = run(&files, vec![kept.clone(), at_b], &groups, vec![before]);
        assert_eq!(rows(&m)[0], kept);
        assert_marked(&rows(&m)[1].finding, OVERLAP);
        assert_dropped(&m.routed[0], OVERLAP);
    }

    /// Disjoint, non-touching splices are kept as given.
    #[test]
    fn separate_splices_kept() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let (a, b) = (
            site(&files, "reg.example.com/a:1"),
            site(&files, "reg.example.com/b:1"),
        );
        let group = routed(0, vec![Splice::insert(b.span.end, D2)]);
        let per_file = vec![pin(TWO, &a, D1, Some("1"))];
        let m = run(
            &files,
            per_file.clone(),
            &[plan_at(b, vec![0])],
            vec![group.clone()],
        );
        assert_eq!((rows(&m), &m.routed), (&per_file[..], &vec![group]));
    }

    const FLOW: &str = "a: {image: reg.example.com/a:1, ref: v1}\n";

    /// L8: a group comment insertion and a per-file one at one offset
    /// conflict, although their value edits are apart.
    #[test]
    fn group_and_per_file_comment_at_one_offset_conflict() {
        let files = MemFiles::new().run("ci.yml", FLOW);
        let (a, v) = (site(&files, "reg.example.com/a:1"), site(&files, "v1"));
        let end = line_end(FLOW, &v);
        let value = Splice::replace(v.span.start, v.span.end, "0123abcd");
        let group = routed(0, vec![value, Splice::insert(end, "  # v1")]);
        let per_file = vec![pin(FLOW, &a, D1, Some("1"))];
        let m = run(&files, per_file, &[plan_at(v, vec![0])], vec![group]);
        assert_marked(&rows(&m)[0].finding, OVERLAP);
        assert_dropped(&m.routed[0], OVERLAP);
    }

    const PAIR: &str = "a: [reg.example.com/a:1, reg.example.com/b:1]\n";

    /// Guard (L8): per-file comment insertions at one offset stay legal and
    /// are written as one comment (`coalesce_comments`).
    #[test]
    fn per_file_comments_at_one_offset_still_coalesce() {
        let files = MemFiles::new().run("ci.yml", PAIR);
        let (a, b) = (
            site(&files, "reg.example.com/a:1"),
            site(&files, "reg.example.com/b:1"),
        );
        let per_file = vec![pin(PAIR, &a, D1, Some("1")), pin(PAIR, &b, D2, Some("2"))];
        let m = run(&files, per_file.clone(), &[], vec![]);
        assert_eq!(rows(&m), &per_file[..]);
        let out = crate::run::apply_edits(PAIR, &m.file_findings(CI));
        assert!(out.ends_with("]  # 1, 2\n"), "{out}");
    }

    const REFUSED: &str = "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\na:\n  image: $TOOLS_IMAGE\nb:\n  image: $TOOLS_IMAGE-slim\n";

    /// Delta review M1: rule 1 refuses `TOOLS_IMAGE`'s group, so its
    /// definition is not pinned per file either; the group's row stays.
    #[test]
    fn image_paths_def_refused_group_not_written() {
        let files = MemFiles::new().run("ci.yml", REFUSED);
        let at = site(&files, "reg.example.com/tools:1.0");
        let rule1 = Skip::new(ReasonClass::Shared, "$TOOLS_IMAGE is read as two artifacts");
        let refused = GroupPlan {
            row: Some(rule1),
            rep: None,
            ..plan_at(at.clone(), vec![0, 1])
        };
        let per_file = vec![pin(REFUSED, &at, D1, Some("1.0"))];
        let m = run(&files, per_file, &[refused], vec![]);
        assert!(rows(&m).is_empty(), "{:?}", rows(&m));
        assert!(m.routed.is_empty());
    }

    /// Delta review M1: a group that failed its check has no splices; the
    /// per-file pin at its edit site goes too.
    #[test]
    fn image_paths_def_post_check_failed_group_not_written() {
        let files = MemFiles::new().run("ci.yml", REFUSED);
        let at = site(&files, "reg.example.com/tools:1.0");
        let blocked = Skip::new(
            ReasonClass::Error,
            "internal: edit changes another reference",
        );
        let failed = Routed {
            plan: Plan::unresolved(blocked.clone()),
            row: Some(blocked),
            ..routed(0, vec![])
        };
        let per_file = vec![pin(REFUSED, &at, D1, None)];
        let m = run(
            &files,
            per_file,
            &[plan_at(at, vec![0])],
            vec![failed.clone()],
        );
        assert!(rows(&m).is_empty(), "{:?}", rows(&m));
        assert_eq!(m.routed, vec![failed]);
    }

    /// Delta review L1: a group splice in a context file is dropped in
    /// release builds too, with the group's other splices.
    #[test]
    fn context_file_splice_dropped_internal() {
        let files = MemFiles::new().run("ci.yml", TOOLS).repo("ctx.yml", TOOLS);
        let at = Model::over(&files).site("ctx.yml", "reg.example.com/tools:1.0");
        let mut group = routed(0, vec![Splice::insert(5, "x")]);
        group
            .splices
            .push((at.file, Splice::insert(at.span.end, D1)));
        let m = run(&files, vec![], &[plan_at(at, vec![0])], vec![group]);
        assert_dropped(&m.routed[0], "internal: edit outside the run files");
    }

    const FAILED: &str =
        "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\nb:\n  image: $TOOLS_IMAGE-$UNDEF\n";

    fn assert_skipped(f: &Finding, why: &str) {
        let got = (f.status, f.reason.as_deref(), f.reason_class);
        assert_eq!(got, (Status::Skipped, Some(why), Some(ReasonClass::Shared)));
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
    }

    /// Q1 of §L.3 (D378): the only reader of the pinned definition cannot
    /// be composed, so the definition is not pinned per file.
    #[test]
    fn def_pin_read_by_failed_use_dropped() {
        let files = MemFiles::new().run("ci.yml", FAILED);
        let mut model = Model::over(&files);
        let at = model.site("ci.yml", "reg.example.com/tools:1.0");
        let d = model.def("TOOLS_IMAGE", at.clone(), "global");
        let undef = Skip::new(ReasonClass::UnknownValue, "$UNDEF is not defined");
        let b = model.site("ci.yml", "$TOOLS_IMAGE-$UNDEF");
        model.use_err("image", b, "job b", undef, &[d]);
        let project = model.build();
        let per_file = BTreeMap::from([(CI, Ok(vec![pin(FAILED, &at, D1, Some("1.0"))]))]);
        let m = merge(
            per_file,
            &Reserved::new(),
            vec![],
            &[],
            &project,
            &[UseState::default()],
            &files,
        );
        let why =
            "the reference is also used in job b, which cannot be resolved ($UNDEF is not defined)";
        assert_skipped(&rows(&m)[0].finding, why);
    }

    const READERS: &str = "variables:\n  TOOLS_IMAGE: reg.example.com/tools:1.0\na:\n  image: $TOOLS_IMAGE-slim\nb:\n  image: $TOOLS_IMAGE-dev\n";

    /// `READERS` with jobs `a` and `b` reading `TOOLS_IMAGE`, the
    /// definition's site, a group per use (its edit site the use's), and a
    /// per-file pin of the definition.
    fn readers(files: &MemFiles) -> (Project<FakeTarget>, [GroupPlan; 2], Merged) {
        let mut model = Model::over(files);
        let at = model.site("ci.yml", "reg.example.com/tools:1.0");
        let lit = model.lit(&at);
        let d = model.def("TOOLS_IMAGE", at.clone(), "global");
        let (a, b) = (
            model.site("ci.yml", "$TOOLS_IMAGE-slim"),
            model.site("ci.yml", "$TOOLS_IMAGE-dev"),
        );
        model.use_ok("image", a.clone(), "job a", vec![var(d, vec![lit.clone()])]);
        model.use_ok("image", b.clone(), "job b", vec![var(d, vec![lit])]);
        let routed = vec![
            routed(0, vec![Splice::insert(a.span.end, D2)]),
            routed(1, vec![Splice::insert(b.span.end, D2)]),
        ];
        let per_file = BTreeMap::from([(CI, Ok(vec![pin(READERS, &at, D1, None)]))]);
        let groups = [plan_at(a, vec![0]), plan_at(b, vec![1])];
        (model.build(), groups, Merged { routed, per_file })
    }

    /// Q1 of §L.3 (D378): an `off` reader keeps the definition from being
    /// pinned per file; it names the row before a reader whose group is
    /// refused (dropped/`off` before unpinned group), whatever their order.
    #[test]
    fn def_pin_read_by_dropped_use_dropped() {
        let files = MemFiles::new().run("ci.yml", READERS);
        let (project, [a, b], mut m) = readers(&files);
        let conflict = Skip::new(ReasonClass::Shared, "$TOOLS_IMAGE is read as two artifacts");
        let off = Skip::new(ReasonClass::Off, "pinning off by pin.rules[0] in repo");
        let groups = [
            GroupPlan {
                row: Some(conflict),
                rep: None,
                ..a
            },
            GroupPlan {
                row: Some(off),
                rep: None,
                ..b
            },
        ];
        let seen = Seen {
            off: Some("pin.rules[0] in repo".into()),
            ..Seen::default()
        };
        let states = [
            UseState::default(),
            UseState {
                seen,
                ..UseState::default()
            },
        ];
        m.routed.clear();
        let m = merge(
            m.per_file,
            &Reserved::new(),
            m.routed,
            &groups,
            &project,
            &states,
            &files,
        );
        let why = "the reference is also used in job b (pinning off by pin.rules[0] in repo)";
        assert_skipped(&rows(&m)[0].finding, why);
    }

    /// Q1 of §L.3, B.T10: between post-check rounds, the uses of a group
    /// that failed count as outside a passing group.
    #[test]
    fn def_pin_read_by_post_check_failed_group_dropped() {
        let files = MemFiles::new().run("ci.yml", READERS);
        let (project, groups, mut m) = readers(&files);
        let states = [UseState::default(), UseState::default()];
        let before = m.clone();
        def_pins(&mut m, &project, &states, &groups, &BTreeSet::new());
        assert_eq!(m, before);
        def_pins(&mut m, &project, &states, &groups, &BTreeSet::from([1]));
        let why = "the reference is also used in job b, which cannot be resolved (internal: edit changes another reference)";
        assert_skipped(&rows(&m)[0].finding, why);
        assert_eq!(m.routed, before.routed);
    }

    /// Guard (Q1): a definition read only by uses of passing groups keeps
    /// its per-file pin (the post-check verifies it, B.T9a).
    #[test]
    fn def_pin_read_only_by_passing_groups_kept() {
        let files = MemFiles::new().run("ci.yml", READERS);
        let (project, groups, m) = readers(&files);
        let states = [UseState::default(), UseState::default()];
        let kept = merge(
            m.per_file.clone(),
            &Reserved::new(),
            m.routed.clone(),
            &groups,
            &project,
            &states,
            &files,
        );
        assert_eq!(kept, m);
    }

    fn merged(rows: Vec<Planned>, routed: Vec<Routed>) -> Merged {
        let per_file = BTreeMap::from([(CI, Ok(rows))]);
        Merged { routed, per_file }
    }

    /// A splice at the `$TOOLS_IMAGE` use of `TOOLS`.
    fn at_use(text: &str) -> Splice {
        let at = TOOLS.find("$TOOLS_IMAGE").unwrap();
        Splice::replace(at, at + "$TOOLS_IMAGE".len(), text)
    }

    /// D400 (review L2) through the pass: a finding that is not pinned or
    /// updated writes nothing, nor does a group that is not.
    #[test]
    fn pass_skipped_finding_edits_not_written() {
        let files = MemFiles::new().run("ci.yml", TOOLS);
        let at = site(&files, "reg.example.com/tools:1.0");
        let mut p = pin(TOOLS, &at, D1, None);
        p.finding = p.finding.skipped(Skip::new(ReasonClass::Error, "x"));
        let mut stray = routed(0, vec![at_use("y")]);
        stray.plan = Plan::new(Status::Ok);
        let mut m = merged(vec![p], vec![stray]);
        guard(&mut m, &files);
        let f = &rows(&m)[0].finding;
        assert!(f.edits.is_empty(), "{f:?}");
        assert_eq!(
            (f.status, f.reason.as_deref()),
            (Status::Skipped, Some("x"))
        );
        assert!(m.routed[0].splices.is_empty(), "{:?}", m.routed[0]);
        assert_eq!(
            (&m.routed[0].plan, &m.routed[0].row),
            (&Plan::new(Status::Ok), &None)
        );
    }

    /// D147 through the pass: a splice `apply` could not take is
    /// `unresolved`; a group with one loses every splice (written whole or
    /// not at all); a file without text writes nothing.
    #[test]
    fn pass_invalid_splice_unresolved() {
        const INVALID: &str = "internal: invalid edit";
        let files = MemFiles::new()
            .run("ci.yml", TOOLS)
            .unreadable("b.yml", "denied");
        let at = site(&files, "reg.example.com/tools:1.0");
        let mut bad = pin(TOOLS, &at, D1, None);
        bad.finding.edits = vec![Splice::replace(TOOLS.len(), TOOLS.len() + 1, "x")];
        let group = routed(0, vec![at_use("y"), Splice::replace(5, 4, "z")]);
        let mut m = merged(vec![bad], vec![group]);
        let lost = pin(TOOLS, &at, D2, None);
        m.per_file.insert(FileId(1), Ok(vec![lost]));
        guard(&mut m, &files);
        assert_marked(&rows(&m)[0].finding, INVALID);
        assert_dropped(&m.routed[0], INVALID);
        let lost = &m.per_file[&FileId(1)].as_ref().unwrap()[0].finding;
        assert_marked(lost, INVALID);
    }

    /// D147 through the pass: two per-file splices that overlap are both
    /// marked; a group clear of them keeps its splices.
    #[test]
    fn pass_per_file_overlap_marked() {
        let files = MemFiles::new().run("ci.yml", TOOLS);
        let at = site(&files, "reg.example.com/tools:1.0");
        let group = routed(0, vec![at_use("y")]);
        let both = vec![pin(TOOLS, &at, D1, None), pin(TOOLS, &at, D2, None)];
        let mut m = merged(both, vec![group.clone()]);
        guard(&mut m, &files);
        assert_marked(&rows(&m)[0].finding, OVERLAP);
        assert_marked(&rows(&m)[1].finding, OVERLAP);
        assert_eq!(m.routed, vec![group]);
    }
}

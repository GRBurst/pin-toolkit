//! Step 8 of the pass (V §5.4; D400): group splices merged with the
//! per-file findings (one edit per scalar, touching splices conflict,
//! refused edit sites and non-run files never written, definitions read by
//! unpinned uses not pinned per file), then the write guards of
//! `plan_file` over the merged set, before the post-check. Lane M.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::edit::Splice;
use crate::origin::{FileId, Plan, Project, Site};
use crate::plugin::{Finding, ProjectFiles, ScanError};
use crate::report::{ReasonClass, Skip};
use crate::run::{OVERLAP, unresolve};

use super::{GroupPlan, Merged, Planned, Routed, UseState};

/// Step 8 (D400; §F.12): the per-file findings and the routed groups as
/// one splice set: one edit per scalar.
pub(crate) fn merge<T>(
    per_file: BTreeMap<FileId, Result<Vec<Planned>, ScanError>>,
    routed: Vec<Routed>,
    groups: &[GroupPlan],
    _project: &Project<T>,
    _states: &[UseState],
    files: &dyn ProjectFiles,
) -> Merged {
    let mut m = Merged { routed, per_file };
    edit_sites(&mut m, groups, files);
    m
}

/// A per-file finding on a group's edit site (D400): dropped with its
/// comment insertion when it gives the scalar the group's new token (T43
/// N1: one edit, the group's row), else it and the group are
/// `unresolved (internal: overlapping edits)` (delta review H2).
fn edit_sites(m: &mut Merged, groups: &[GroupPlan], files: &dyn ProjectFiles) {
    for (g, plan) in groups.iter().enumerate() {
        let site = &plan.group.site;
        let text = files.file(site.file).and_then(|f| f.text.as_deref().ok());
        let k = m
            .routed
            .iter()
            .position(|r| r.group == g && !r.splices.is_empty());
        let (Some(text), Some(k), Some(Ok(rows))) = (text, k, m.per_file.get_mut(&site.file))
        else {
            continue;
        };
        let theirs = token_after(text, &site.span, in_file(&m.routed[k], site.file));
        let col = site.span.start - text[..site.span.start].rfind('\n').map_or(0, |i| i + 1);
        let at = |f: &Finding, c: usize| f.line == site.line && c == col || edits_in(f, site);
        let mut clash = false;
        rows.retain_mut(|p| {
            if !at(&p.finding, p.col) {
                return true;
            }
            let mine = token_after(text, &site.span, p.finding.edits.iter());
            let same = theirs.is_some() && theirs == mine;
            if !same {
                unresolve(&mut p.finding, overlap());
                clash = true;
            }
            !same
        });
        if clash {
            drop_group(&mut m.routed[k], &overlap());
        }
    }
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

fn overlap() -> Skip {
    Skip::new(ReasonClass::Error, OVERLAP)
}

/// Q1 of §L.3 (D378, D400): a per-file pin at a definition read by a use
/// outside a passing group (failed, dropped, `off`, a group without
/// splices, or a group in `failed`) is dropped. Stub: nothing dropped.
pub(crate) fn def_pins<T>(
    _m: &mut Merged,
    _project: &Project<T>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    _failed: &BTreeSet<usize>,
) {
}

/// The write guards (`run::guard`) over every run file's merged findings,
/// before the post-check; a mark on a group drops the whole group (B.T11c,
/// delta review H4). Stub: nothing marked.
pub(crate) fn guard(_m: &mut Merged, _files: &dyn ProjectFiles) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Class, Plan, Site};
    use crate::plugin::Finding;
    use crate::report::{Notice, ReasonClass, Skip, Status};
    use crate::run::pass::fake::{FakeTarget, Model};
    use crate::share::Group;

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
        assert_eq!(r.row, Some(Skip::new(ReasonClass::Error, why)));
        assert_eq!(r.plan, Plan::unresolved(Skip::new(ReasonClass::Error, why)));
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
}

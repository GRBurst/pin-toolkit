//! Step 6 of the pass (V §5.4, §5.5; D398): the representative's plan
//! routed through every use of its group to the edit site, and the
//! comment written at the version part's scalar. Lane T.

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::{Splice, comment_insert, version_comment};
use crate::git::is_commit_sha;
use crate::origin::{FileId, Plan, Project, Site, TextEdit, Use};
use crate::plugin::ProjectFiles;
use crate::report::{ReasonClass, Skip, Status};
use crate::text::LineIndex;

use super::{GroupPlan, Routed, site_edit, stale};

/// Step 6 (D398; §F.12): one `Routed` per resolved group; `plans` holds
/// `(group index, the representative's plan)`. A plan that writes is
/// routed through every use of its group, its comment written at the
/// edit site; a refusal sets the row and plan and keeps no splice (a
/// re-pin's policy refusal names the stale pin, D438). The comments of
/// one line are settled last ([`per_line`]).
pub(crate) fn edits<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    plans: Vec<(usize, Plan)>,
    files: &dyn ProjectFiles,
    foreign: &BTreeSet<(FileId, usize)>,
) -> Vec<Routed> {
    let mut lines = BTreeMap::new();
    let one = |(group, plan): (usize, Plan)| {
        let gp = &groups[group];
        let routed = match gp.anyway.is_empty() {
            true => route(project, gp, &plan, files, &mut lines),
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
    let out = plans.into_iter().map(one).collect();
    let mut out = in_place(project, groups, files, out);
    per_line(project, groups, &mut out);
    out.into_iter().map(|(r, _)| r).collect()
}

/// What a group writes at the end of its line (§F.6): a comment of its own
/// (a component, an include, a re-pin without a record on its line), or its
/// tag in the line's record.
enum Comment {
    Own(Splice),
    Tag(String),
}

/// A routed group with the comment splice it writes, if any.
type Commented = (Routed, Option<Splice>);

/// A group's splices, an own comment among them, and what it writes at the
/// end of its line.
type Written = (Vec<(FileId, Splice)>, Option<Comment>);

/// Each tag of `out` as a comment splice of its group: a site group's by
/// `site_edit::comment`'s rules (a refusal is the group's), a re-pin's in
/// place of its record, none when the record names it already.
fn in_place<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    files: &dyn ProjectFiles,
    out: Vec<(Routed, Option<Comment>)>,
) -> Vec<Commented> {
    let one = |(mut r, c): (Routed, Option<Comment>)| {
        let gp = &groups[r.group];
        let site = &gp.group.site;
        let tag = match c {
            None => return (r, None),
            Some(Comment::Own(s)) => return (r, Some(s)),
            Some(Comment::Tag(tag)) => tag,
        };
        let text = text_of(files, site.file).unwrap_or_default();
        let splice = match gp.anyway.is_empty() {
            true => Ok((site.line_tag(text))
                .filter(|at| text[at.clone()] != tag)
                .map(|at| Splice::replace(at.start, at.end, tag))),
            false => site_edit::comment(site, text, &tag),
        };
        match splice {
            Ok(splice) => {
                r.splices.extend(splice.clone().map(|s| (site.file, s)));
                (r, splice)
            }
            Err(why) => {
                let r = refused(project, groups, r.group, &r.plan, Refusal::Skip(why));
                (r, None)
            }
        }
    };
    out.into_iter().map(one).collect()
}

/// The comments of one line (D418; S55 H1, §L L13), keyed by the edit
/// site's line: the site groups of a line write one `  # <tag>` when their
/// tags are equal (the first holds it), else each is refused, as is every
/// site group on a line another group comments too; equal replacements of
/// one recorded comment collapse to one, different ones are each refused.
/// Never `coalesce_comments`' `# a, b`: a recorded tag stays one word.
fn per_line<T>(project: &Project<T>, groups: &[GroupPlan], out: &mut [Commented]) {
    let mut lines: BTreeMap<(FileId, usize), Vec<usize>> = BTreeMap::new();
    for (k, (r, c)) in out.iter().enumerate() {
        let site = &groups[r.group].group.site;
        if c.is_some() {
            lines.entry((site.file, site.line)).or_default().push(k);
        }
    }
    for members in lines.into_values() {
        let is_site = |k: &usize| !groups[out[*k].0.group].anyway.is_empty();
        let (sites, others): (Vec<usize>, Vec<usize>) = members.into_iter().partition(is_site);
        let refuse = !others.is_empty() || !same(out, &sites);
        settle(project, groups, out, &sites, refuse);
        let replaces = |k: &usize| out[*k].1.as_ref().is_some_and(|c| c.start < c.end);
        let replaces: Vec<usize> = others.into_iter().filter(replaces).collect();
        settle(project, groups, out, &replaces, !same(out, &replaces));
    }
}

fn same(out: &[Commented], members: &[usize]) -> bool {
    members.windows(2).all(|w| out[w[0]].1 == out[w[1]].1)
}

/// `members` write one comment: each is refused when `refuse`, else the
/// first keeps it and the others drop theirs.
fn settle<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    out: &mut [Commented],
    members: &[usize],
    refuse: bool,
) {
    for (n, &k) in members.iter().enumerate() {
        let (r, c) = &mut out[k];
        if refuse {
            *r = refused(project, groups, r.group, &r.plan, Refusal::Skip(no_place()));
        } else if n > 0 {
            r.splices.retain(|(_, s)| Some(s) != c.as_ref());
        }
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
        let old = recorded(project, g, &plan.edits);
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

/// What a re-pin replaces whose tag the line's comment records.
#[derive(Clone, Copy, PartialEq)]
enum Old {
    Commit,
    Digest,
}

/// Whether the comment after the version part is the tag `edits` re-pin
/// (gitlab-ci `policy.rs` `current`): they replace a commit, or a digest
/// at the group's own site whose tail is the use's own scalar (an anyway
/// pin, D420, S62); after any other token it is user text (`None`).
fn recorded<T>(project: &Project<T>, g: &GroupPlan, edits: &[TextEdit]) -> Option<Old> {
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
    (digest && u.own_tail() && u.at == g.group.site).then_some(Old::Digest)
}

/// The edit writing `t` on the line of the edit site, the composed tail
/// leaf (the site the recorded tag is read at), by the per-file rule
/// (gitlab-ci `policy.rs` `written`), so both paths write the same bytes:
/// the version comment there is replaced when it is the tag of what is
/// re-pinned (`old`; `None` when it already reads `t`: no splice), a
/// digest's as the line's record; else `  # t` is appended, also after a
/// foreign comment of one word (user text is never dropped). An `old`
/// without a comment on a line another use's token shares (`shared`) gets
/// none (T26c). Not `trailing_comment`: it refuses every line that holds a
/// `#`.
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
    match version_comment(text, lines, line, end) {
        Some(_) if old == Some(Old::Digest) => Ok(Some(Comment::Tag(t.to_string()))),
        Some(r) if old.is_some() && text[r.clone()] == *t => Ok(None),
        Some(r) if old.is_some() => Ok(Some(Comment::Own(Splice::replace(r.start, r.end, t)))),
        // T26c (checkpoint 3 L1): an anyway pin's first comment would
        // become the other token's recorded tag too.
        None if old.is_some() && shared => Ok(None),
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
    use crate::origin::{FileId, Part, TextEdit};
    use crate::report::{ReasonClass, Skip, Status};
    use crate::run::pass::fake::{FakeTarget, Model, fake_digest, pin_plan, var};
    use crate::run::pass::site_edit::tests::{site_group_at, uses_model};
    use crate::share::{self, Seen};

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

    /// S55 variant: different tags on one line: each site group refused,
    /// its pin dropped (never `# 2.4.1, 3.0.0`).
    #[test]
    fn site_comments_different_tags_refused() {
        let files = MemFiles::new().run("ci.yml", AB);
        let defs = [("A", "\"2.4.1\""), ("B", "\"3.0.0\"")];
        let p = uses_model(
            &files,
            &defs,
            &["reg.example.com/api:$A", "reg.example.com/worker:$B"],
        );
        let r = route_sites(&p, &files, &["2.4.1", "3.0.0"]);
        r.iter().for_each(assert_no_place);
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

    /// §L L13 caveat: one line tag shared by tokens of different composed
    /// tags: each re-pin refused, naming the digest it keeps (D438).
    #[test]
    fn repin_comments_different_refused() {
        let (_, r) = flow_repins(["2.5.0", "2.6.0"]);
        let why = "stale pin sha256:111111111111 kept: no safe place for comment";
        for r in &r {
            assert_refused(r, ReasonClass::Policy, why);
            assert_eq!(r.plan.status, Status::Unresolved);
        }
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

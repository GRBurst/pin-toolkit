//! The edits of a site group (V §5.4 step 6 and step 7 (c), §5.9;
//! D417–D419): the digest at the end of the use's scalar, the `# <tag>`
//! comment at the end of its line, and the guard that keeps them at their
//! own site. Lane R (T11–T14b).

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::{Splice, tag_token};
use crate::origin::{FileId, Plan, Project, Site};
use crate::plugin::ProjectFiles;
use crate::report::{ReasonClass, Skip, Status};

use super::line_record::{Unit, record};
use super::{GroupPlan, Merged, Routed, line_end, route, stale};

/// The pin of a site group and the tag its line's comment gets.
type Pin = ((FileId, Splice), String);

/// Step 6 for a site group (§F.6, C3; D417, D78): the pin of its one site
/// and its tag (`route::per_line` writes the line's comment, [`comment`]) or
/// why it is not written. A writing
/// plan must append one digest to the representative's value; the pin is
/// that digest at the end of the use's own scalar (`Use::splice_end`,
/// never `Composed::splice`, which writes the tail leaf: a definition).
/// A plan that writes nothing passes through (`None`). D432
/// (security review 3 L1): on a `foreign` line (a per-file target's,
/// `pass::foreign_lines`) the line comment is that target's, so the site
/// is refused (`skipped (no safe place for comment)`; D418: no pin
/// without its comment).
pub(crate) fn route<T>(
    project: &Project<T>,
    gp: &GroupPlan,
    plan: &Plan,
    files: &dyn ProjectFiles,
    foreign: &BTreeSet<(FileId, usize)>,
) -> Result<Option<Pin>, Skip> {
    if !matches!(plan.status, Status::Pinned | Status::Updated) {
        return Ok(None);
    }
    let rep = gp.rep.map(|i| &project.uses[i]);
    let len = rep
        .and_then(|u| u.value.as_ref().ok())
        .map(|c| c.text().len());
    let digest = match (plan.status, &plan.edits[..], len) {
        (Status::Pinned, [e], Some(len)) if e.range == (len..len) && digest_pin(&e.with) => &e.with,
        _ => return Err(internal("the plan is not a digest pin")),
    };
    let (Some(u), Some(tag)) = (rep, &gp.tag) else {
        return Err(internal("the site group has no tag"));
    };
    let text = files.file(u.at.file).and_then(|f| f.text.as_deref().ok());
    let text = text.ok_or_else(|| internal("the site's file is not readable"))?;
    if foreign.contains(&(u.at.file, line_end(text, u.at.span.end))) {
        return Err(Skip::new(ReasonClass::Policy, NO_COMMENT));
    }
    // D433 (security review 3 L2): `route.rs`'s row 36 refusal, so the
    // post-check never sees an edit inside an escaped scalar.
    if text.get(u.at.span.clone()).is_some_and(route::has_escape) {
        return Err(Skip::new(ReasonClass::Policy, route::ESCAPES));
    }
    let pin = u.splice_end(text, digest);
    let pin = pin.map_err(|e| Skip::new(ReasonClass::Policy, e))?;
    Ok(Some((pin, tag.clone())))
}

/// The row of a site group whose comment has no safe place (D418).
pub(crate) const NO_COMMENT: &str = "no safe place for comment";

/// The row of a re-pin whose line has one tag for several images, one of
/// which may have another (D625), with the remedy (D636).
pub(crate) const ONE_TAG: &str =
    "no safe place for comment; write one tag per image in the comment";

/// Whether the line of `site`'s token can hold its comment: it may follow
/// the token, which lies on one line.
pub(crate) fn has_place(site: &Site, text: &str) -> bool {
    let token = text.get(site.span.clone());
    site.comment_ok && token.is_some_and(|token| !token.contains(['\n', '\r']))
}

/// The site group's `  # <tag>` on the line of its scalar (§F.6; D418,
/// VD70, L12), `tag` one tag or the line's list of them (D626): after the
/// token, the rest of the line holds no `#` → the comment goes at the end
/// of the line's content (after a flow `]`); it is exactly `# <tag>` →
/// `None` (kept). Anything else, no [`has_place`] or a tag outside the tag
/// grammar (D78) → `skipped (no safe place for comment)`, and the site's
/// pin is dropped with it.
pub(crate) fn comment(site: &Site, text: &str, tag: &str) -> Result<Option<Splice>, Skip> {
    let refuse = || Skip::new(ReasonClass::Policy, NO_COMMENT);
    if !has_place(site, text) || !tag.split(", ").all(tag_token) {
        return Err(refuse());
    }
    let rest = &text[site.span.end..];
    let rest = rest[..rest.find('\n').unwrap_or(rest.len())].trim_end_matches([' ', '\t', '\r']);
    match rest.contains('#') {
        false => Ok(Some(Splice::insert(
            site.span.end + rest.len(),
            format!("  # {tag}"),
        ))),
        true if rest.trim_start_matches([' ', '\t']) == format!("# {tag}") => Ok(None),
        true => Err(refuse()),
    }
}

/// `@sha256:<64 lowercase hex>`, the only text a site pin writes (D78).
fn digest_pin(s: &str) -> bool {
    let hex = |h: &str| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    s.strip_prefix("@sha256:").is_some_and(hex)
}

fn internal(text: &str) -> Skip {
    Skip::new(ReasonClass::Error, format!("internal: {text}"))
}

/// N2 (D496): why a site group's pin is not written when another image on
/// its line is refused (the refused one's reason follows in brackets).
const UNIT: &str = "not written: another image on this line is refused";

/// The row of a site group the guard refuses (D419).
const CHANGED: &str = "internal: edit changes another reference";

/// Step 7 (c) (§F.6, §F.10; D419): every splice of a site group is its
/// own site's pin or comment, and none touches a definition's value;
/// else the group writes nothing and its row is `unresolved (internal:
/// edit changes another reference)`. The site groups of one comment line
/// then drop as a unit.
pub(crate) fn guard(
    m: &mut Merged,
    project: &Project<impl Sized>,
    groups: &[GroupPlan],
    files: &dyn ProjectFiles,
) {
    for r in &mut m.routed {
        let Some(gp) = site_of(groups, r.group) else {
            continue;
        };
        let own = (r.splices.iter()).all(|(f, s)| own_splice(project, gp, *f, s, files));
        if !own || r.splices.iter().any(|(f, s)| in_definition(project, *f, s)) {
            let why = Skip::new(ReasonClass::Error, CHANGED);
            refuse(r, Plan::unresolved(why.clone()), why);
        }
    }
    line_units(m, groups);
}

/// §F.10 (plan review M4): the site groups of one comment line drop as a
/// unit. T13 gives a line's coalesced `  # <tag>` to one of them; when one
/// was refused or dropped while another still writes, every member that
/// writes is dropped with the first refused one's status (routed order)
/// and a row that names the unit (N2, D496), so no digest stays without its
/// comment; a refused member keeps its own row. A site group that writes
/// nothing and was not refused (row `None`) is no member. The key is the
/// site's line, the line of its token's end for every site group that
/// writes (`comment` refuses a token spanning lines).
fn line_units(m: &mut Merged, groups: &[GroupPlan]) {
    let mut lines: BTreeMap<(FileId, usize), Vec<usize>> = BTreeMap::new();
    for (i, r) in m.routed.iter().enumerate() {
        if let Some(gp) = site_of(groups, r.group) {
            let at = &gp.group.site;
            lines.entry((at.file, at.line)).or_default().push(i);
        }
    }
    for members in lines.into_values() {
        together(m, &members, |_| None);
    }
}

/// D627: the groups of one unit (`route::edits`: their tags share a line's
/// planned comment) are written together or not at all, re-pins too: when
/// one lost its splices since, the others drop as [`line_units`] drops the
/// site groups of a line, a held digest named as stale (D438).
pub(crate) fn whole<T>(m: &mut Merged, project: &Project<T>, groups: &[GroupPlan], units: &[Unit]) {
    let routed = m.routed.iter().enumerate();
    let at: BTreeMap<usize, usize> = routed.map(|(i, r)| (r.group, i)).collect();
    let held = |r: &Routed| {
        let rep = groups[r.group].rep?;
        stale::held(&project.uses[rep], &r.plan)
    };
    for unit in units {
        let members: Vec<usize> = unit.iter().filter_map(|g| at.get(g).copied()).collect();
        together(m, &members, held);
    }
}

/// `members` (indexes into `m.routed`) write together: when one was refused
/// or dropped, the others that write are dropped with its status and a row
/// naming it (N2, D496), or as `stale pin … kept` where `held` gives the
/// digest the plan replaces. Of several the first counts that did not
/// itself drop with another.
fn together(m: &mut Merged, members: &[usize], held: impl Fn(&Routed) -> Option<String>) {
    let rows = members.iter().map(|&i| &m.routed[i]);
    let refused = |r: &Routed| r.splices.is_empty().then(|| r.row.clone()).flatten();
    let mut lost = (rows.clone()).filter_map(|r| Some((refused(r)?, r.plan.status)));
    let own = lost.clone().find(|(why, _)| !why.text.contains(UNIT));
    let first = own.or_else(|| lost.next());
    let writes = rows.clone().any(|r| !r.splices.is_empty());
    let Some((why, status)) = first.filter(|_| writes) else {
        return;
    };
    // D496 (N2): a member that writes says why it is not written; a
    // refused one keeps its own row and status.
    let row = Skip::new(why.class, format!("{UNIT} ({})", why.text));
    let plan = Plan {
        reason: Some(row.clone()),
        ..Plan::new(status)
    };
    for &i in members {
        let r = &mut m.routed[i];
        if r.splices.is_empty() {
            continue;
        }
        match held(r) {
            Some(held) => {
                let why = stale::stale_pin(&held, &row.text);
                refuse(r, Plan::unresolved(why.clone()), why);
            }
            None => refuse(r, plan.clone(), row.clone()),
        }
    }
}

/// Group `g` when it is a site group (C1).
fn site_of(groups: &[GroupPlan], g: usize) -> Option<&GroupPlan> {
    groups.get(g).filter(|gp| !gp.anyway.is_empty())
}

/// `r` writes nothing: no splice, `plan` (which says `why`), `why` its
/// row.
fn refuse(r: &mut Routed, plan: Plan, why: Skip) {
    r.splices.clear();
    r.plan = plan;
    r.row = Some(why);
}

/// A splice of site group `gp` in file `f` is its own (D417, D418): an
/// insertion of its digest pin at its representative's `splice_end`
/// offset (D436, security review 3 N2: nowhere else in the token), or the
/// tags of its line's comment ([`own_tags`]) after the token on its line:
/// inserted as `  # <tags>` (`comment` puts it at the end of the line's
/// content), or in place of exactly the record there (D628). T26f: no line
/// break in the file text between the token and the comment.
fn own_splice<T>(
    project: &Project<T>,
    gp: &GroupPlan,
    f: FileId,
    s: &Splice,
    files: &dyn ProjectFiles,
) -> bool {
    let site = &gp.group.site;
    let Some(text) = files.file(f).and_then(|x| x.text.as_deref().ok()) else {
        return false;
    };
    let rep = gp.rep.map(|i| &project.uses[i]);
    let end = || rep.and_then(|u| u.splice_end(text, &s.text).ok());
    let pin = || digest_pin(&s.text) && end().is_some_and(|(_, e)| e.start == s.start);
    // For the one comment of a line only: a scan per pin is not linear (R6).
    let rest = || {
        let rest = text.get(site.span.end..).unwrap_or_default();
        rest.split(['\n', '\r']).next().unwrap_or_default()
    };
    let on = |at: usize| {
        (site.span.end..=site.span.end + rest().len()).contains(&at) && on_line(project, site, at)
    };
    let inserted = || s.text.strip_prefix("  # ").is_some_and(|t| own_tags(gp, t));
    let replaced = || {
        let body = record(rest()).map(|r| r.body);
        let own = body.map(|b| site.span.end + b.start..site.span.end + b.end);
        own == Some(s.start..s.end) && own_tags(gp, &s.text)
    };
    f == site.file
        && match s.start == s.end {
            true => pin() || on(s.start) && inserted(),
            false => on(s.start) && replaced(),
        }
}

/// `tags`, a line comment as this run writes it, holds tag tokens only
/// (D78), the site group's own among them (D628).
fn own_tags(gp: &GroupPlan, tags: &str) -> bool {
    let own = |t: &str| gp.tag.as_deref() == Some(t);
    tags.split(", ").all(tag_token) && tags.split(", ").any(own)
}

/// Offset `at` past `site` is still on its line as far as the model sees:
/// inside no other token of the project and before every token of a later
/// line (`own_splice` also checks the file text).
fn on_line<T>(project: &Project<T>, site: &Site, at: usize) -> bool {
    let uses = project.uses.iter().map(|u| &u.at);
    let mut tokens = uses.chain(project.defs.iter().map(|d| &d.at));
    tokens.all(|t| {
        t.file != site.file
            || t.span == site.span
            || at < t.span.start
            || (at > t.span.end && t.line <= site.line)
    })
}

/// `s` touches the value of a definition: its range meets the token's
/// span taken as the closed interval `[start, end]` (plan review M3: an
/// insertion at the end of a plain scalar extends it).
fn in_definition<T>(project: &Project<T>, f: FileId, s: &Splice) -> bool {
    let meets = |d: &Site| d.file == f && s.start <= d.span.end && d.span.start <= s.end;
    project.defs.iter().any(|d| meets(&d.at))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::edit::apply;
    use crate::files::MemFiles;
    use crate::origin::{Class, Part, TextEdit};
    use crate::policy::anyway::AnywayCase;
    use crate::run::pass::fake::{FakeTarget, Model, fake_digest, pin_plan, var};
    use crate::share::Group;

    /// One use per token of `ci.yml` (use `k` at `tokens[k]`'s first
    /// occurrence) reading `defs` (`(name, token)`, each a whole literal)
    /// by `$NAME` or `${NAME}`, its other bytes literal at the use; every
    /// use site may hold a comment (the fake refuses one on a line with `{`
    /// or `[`, which `${NAME}` and S55's flow sequence have).
    pub(in crate::run::pass) fn uses_model(
        files: &MemFiles,
        defs: &[(&str, &str)],
        tokens: &[&str],
    ) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let defs: Vec<(&str, Part, crate::origin::DefId)> = (defs.iter())
            .map(|&(name, token)| {
                let at = m.site("ci.yml", token);
                let lit = m.lit(&at);
                (name, lit, m.def(name, at, "global"))
            })
            .collect();
        let name = regex::Regex::new(r"\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?").unwrap();
        for token in tokens {
            let at = Site {
                comment_ok: true,
                ..m.site("ci.yml", token)
            };
            let value = m.value(&at);
            let lit = |range: std::ops::Range<usize>| Part::Literal {
                at: at.clone(),
                range: range.clone(),
                text: value[range].to_string(),
            };
            let (mut parts, mut rest) = (Vec::new(), 0);
            for c in name.captures_iter(&value) {
                let whole = c.get(0).unwrap();
                if whole.start() > rest {
                    parts.push(lit(rest..whole.start()));
                }
                let (_, l, d) = defs.iter().find(|(n, ..)| *n == &c[1]).unwrap();
                parts.push(var(*d, vec![l.clone()]));
                rest = whole.end();
            }
            if rest < value.len() {
                parts.push(lit(rest..value.len()));
            }
            m.use_ok("image", at.clone(), "job", parts);
        }
        m.build()
    }

    /// [`uses_model`] of one use.
    fn model(files: &MemFiles, defs: &[(&str, &str)], token: &str) -> Project<FakeTarget> {
        uses_model(files, defs, &[token])
    }

    /// The site group of use `k` of `p` alone, tagged `tag`.
    pub(in crate::run::pass) fn site_group_at(
        p: &Project<FakeTarget>,
        k: usize,
        tag: Option<&str>,
    ) -> GroupPlan {
        let group = Group {
            site: p.uses[k].at.clone(),
            def: None,
            class: Class::Literal,
            uses: vec![k],
            mark: None,
        };
        GroupPlan {
            rep: Some(k),
            anyway: vec![AnywayCase::DifferentArtifacts],
            tag: tag.map(str::to_string),
            ..GroupPlan::new(group)
        }
    }

    /// The site group of every use of `p` (one site), tagged `tag`.
    fn site_group(p: &Project<FakeTarget>, tag: Option<&str>) -> GroupPlan {
        let mut gp = site_group_at(p, 0, tag);
        gp.group.uses = (0..p.uses.len()).collect();
        gp
    }

    /// The composed text of the site group's representative.
    fn composed(p: &Project<FakeTarget>) -> String {
        p.uses[0].value.as_ref().unwrap().text()
    }

    /// What step 6 writes for a site group alone on its line: its pin,
    /// then its comment, or neither.
    fn route(
        p: &Project<FakeTarget>,
        gp: &GroupPlan,
        plan: &Plan,
        files: &MemFiles,
        foreign: &BTreeSet<(FileId, usize)>,
    ) -> Out {
        let Some((pin, tag)) = super::route(p, gp, plan, files, foreign)? else {
            return Ok(Vec::new());
        };
        let site = &gp.group.site;
        let text = files.file(site.file).unwrap().text.as_deref().unwrap();
        let comment = comment(site, text, &tag)?.map(|c| (site.file, c));
        Ok([pin].into_iter().chain(comment).collect())
    }

    /// A T11 shape: `(file, definitions as (name, token), use token)`.
    type Shape = (String, Vec<(&'static str, &'static str)>, &'static str);

    /// What [`route`] returns.
    type Out = Result<Vec<(FileId, Splice)>, Skip>;

    /// The T11 shapes.
    fn shapes() -> Vec<Shape> {
        vec![
            (
                "variables:\n  TAG: \"2.4.1\"\na:\n  image: reg.example.com/app:$TAG\n".into(),
                vec![("TAG", "\"2.4.1\"")],
                "reg.example.com/app:$TAG",
            ),
            (
                "variables:\n  TAG: 2.4.1\na:\n  image: reg.example.com/app:$TAG\n".into(),
                vec![("TAG", "2.4.1")],
                "reg.example.com/app:$TAG",
            ),
            (
                "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\n".into(),
                vec![("GO_IMAGE", "golang:1.22")],
                "$GO_IMAGE",
            ),
            (
                "variables:\n  REG: reg.example.com\n  TAG: \"2.4.1\"\na:\n  image: \"${REG}/app:${TAG}\"\n".into(),
                vec![("REG", "reg.example.com"), ("TAG", "\"2.4.1\"")],
                "\"${REG}/app:${TAG}\"",
            ),
        ]
    }

    /// Routes the site group of the only use of `files`' `ci.yml` with the
    /// default plan of its composed text.
    fn route_shape(
        files: &MemFiles,
        defs: &[(&str, &str)],
        token: &str,
    ) -> (Project<FakeTarget>, Out) {
        let p = model(files, defs, token);
        let gp = site_group(&p, Some("2.4.1"));
        let out = route(&p, &gp, &pin_plan(&composed(&p)), files, &BTreeSet::new());
        (p, out)
    }

    /// VD65: the pin is the digest appended to the use's own scalar (inside
    /// its quotes), never at a definition.
    #[test]
    fn site_pin_lands_at_use_end() {
        for (text, defs, token) in shapes() {
            let files = MemFiles::new().run("ci.yml", &text);
            let (p, out) = route_shape(&files, &defs, token);
            let splices = out.unwrap_or_else(|e| panic!("{token}: {e:?}"));
            let (f, pin) = &splices[0];
            assert_eq!(*f, FileId(0));
            let d = fake_digest(&composed(&p));
            let want = match token.strip_suffix('"') {
                Some(open) => format!("{open}@{d}\""),
                None => format!("{token}@{d}"),
            };
            assert_eq!(
                apply(&text, std::slice::from_ref(pin)),
                text.replace(token, &want)
            );
        }
    }

    /// Row 88: a block scalar's end is a content line; `splice_end` refuses
    /// it and the site is skipped with that reason (class policy).
    #[test]
    fn site_pin_block_scalar_skipped() {
        let token = "|\n    reg.example.com/app:$TAG\n";
        let text = format!("variables:\n  TAG: \"2.4.1\"\na:\n  image: {token}");
        let files = MemFiles::new().run("ci.yml", &text);
        let (_, out) = route_shape(&files, &[("TAG", "\"2.4.1\"")], token);
        let why = Skip::new(ReasonClass::Policy, crate::origin::NOT_VERBATIM);
        assert_eq!(out, Err(why));
    }

    /// D78: a site group writes only a digest appended to its value; any
    /// other writing plan, or no tag, is internal.
    #[test]
    fn site_pin_refuses_non_digest_edit() {
        let (text, defs, token) = shapes().remove(0);
        let files = MemFiles::new().run("ci.yml", &text);
        let p = model(&files, &defs, token);
        let len = composed(&p).len();
        let digest = fake_digest("x");
        let plan = |status: Status, edits: Vec<(std::ops::Range<usize>, String)>| Plan {
            edits: (edits.into_iter())
                .map(|(range, with)| TextEdit { range, with })
                .collect(),
            ..Plan::new(status)
        };
        let pin = (len..len, format!("@{digest}"));
        let refused = [
            plan(Status::Updated, vec![(len - 5..len, "2.5.0".into())]),
            plan(Status::Updated, vec![pin.clone()]),
            plan(
                Status::Pinned,
                vec![(len - 5..len, format!("2.4.1@{digest}"))],
            ),
            plan(Status::Pinned, vec![(len..len, "@latest".into())]),
            plan(
                Status::Pinned,
                vec![(len..len, format!("@{}", digest.to_uppercase()))],
            ),
            plan(Status::Pinned, vec![(len..len, format!("@{digest}0"))]),
            plan(Status::Pinned, vec![(0..0, format!("@{digest}"))]),
            plan(Status::Pinned, vec![pin.clone(), pin.clone()]),
            plan(Status::Pinned, vec![]),
        ];
        for plan in refused {
            let out = route(
                &p,
                &site_group(&p, Some("2.4.1")),
                &plan,
                &files,
                &BTreeSet::new(),
            );
            let why = out.expect_err(&format!("{plan:?}"));
            assert_eq!(why.class, ReasonClass::Error, "{plan:?}");
            assert!(why.text.starts_with("internal: "), "{why:?}");
        }
        let untagged = route(
            &p,
            &site_group(&p, None),
            &pin_plan(&composed(&p)),
            &files,
            &BTreeSet::new(),
        );
        assert_eq!(untagged.map_err(|s| s.class), Err(ReasonClass::Error));
    }

    /// Guard: a plan that writes nothing (a registry refusal) passes through
    /// with no splice; its own row is the site group's.
    #[test]
    fn site_pin_passes_non_writing_plan() {
        let (text, defs, token) = shapes().remove(0);
        let files = MemFiles::new().run("ci.yml", &text);
        let p = model(&files, &defs, token);
        let down = Plan::unresolved(Skip::new(ReasonClass::Error, "registry down"));
        let trust = Plan::skipped(Skip::new(ReasonClass::Trust, "untrusted"));
        for plan in [down, trust, Plan::new(Status::Ok)] {
            let out = route(
                &p,
                &site_group(&p, Some("2.4.1")),
                &plan,
                &files,
                &BTreeSet::new(),
            );
            assert_eq!(out, Ok(Vec::new()), "{plan:?}");
        }
    }

    /// Property (D417, plan review M3): over every T11 shape, no splice of
    /// a site group lies inside a definition's value, its end included.
    #[test]
    fn site_pin_never_inside_a_definition() {
        for (text, defs, token) in shapes() {
            let files = MemFiles::new().run("ci.yml", &text);
            let (p, out) = route_shape(&files, &defs, token);
            let splices = out.unwrap_or_else(|e| panic!("{token}: {e:?}"));
            for (_, s) in &splices {
                for d in &p.defs {
                    let inside = |k: usize| d.at.span.start <= k && k <= d.at.span.end;
                    assert!(
                        !inside(s.start) && !inside(s.end),
                        "{token}: {s:?} in {d:?}"
                    );
                }
            }
        }
    }

    /// The site of `token` in `text` (`ci.yml`), `comment_ok` as given.
    fn site_in(files: &MemFiles, token: &str, comment_ok: bool) -> Site {
        let site = Model::over(files).site("ci.yml", token);
        Site { comment_ok, ..site }
    }

    /// `text` with `comment`'s splice for `token` applied; `None`: no
    /// splice; `Err`: refused.
    fn commented(text: &str, token: &str, ok: bool, tag: &str) -> Result<Option<String>, Skip> {
        let files = MemFiles::new().run("ci.yml", text);
        let c = comment(&site_in(&files, token, ok), text, tag)?;
        Ok(c.map(|s| apply(text, &[s])))
    }

    fn assert_no_comment(out: Result<Option<String>, Skip>) {
        assert_eq!(out, Err(Skip::new(ReasonClass::Policy, NO_COMMENT)));
    }

    const FLOW: &str = "a:\n  services: [reg.example.com/api:$V, reg.example.com/worker:$V]\n";

    /// VD65, L12: `  # <tag>` at the end of the line's content: after the
    /// token, after a flow `]`, before trailing blanks and a CR.
    #[test]
    fn site_comment_at_line_end() {
        let block = "a:\n  image: reg.example.com/app:$TAG\nb: 1\n";
        let want = "a:\n  image: reg.example.com/app:$TAG  # 2.4.1\nb: 1\n";
        let token = "reg.example.com/app:$TAG";
        assert_eq!(
            commented(block, token, true, "2.4.1"),
            Ok(Some(want.into()))
        );
        let want = FLOW.replace("$V]", "$V]  # 2.4.1");
        let first = "reg.example.com/api:$V";
        assert_eq!(commented(FLOW, first, true, "2.4.1"), Ok(Some(want)));
        let crlf = "a:\r\n  image: \"reg.example.com/app:$TAG\" \t\r\n";
        let want = "a:\r\n  image: \"reg.example.com/app:$TAG\"  # latest \t\r\n";
        let quoted = "\"reg.example.com/app:$TAG\"";
        assert_eq!(
            commented(crlf, quoted, true, "latest"),
            Ok(Some(want.into()))
        );
    }

    /// An existing comment equal to `# <tag>` is kept: no splice.
    #[test]
    fn site_comment_equal_kept() {
        let text = "a:\n  image: reg.example.com/app:$TAG   # 2.4.1\n";
        let token = "reg.example.com/app:$TAG";
        assert_eq!(commented(text, token, true, "2.4.1"), Ok(None));
    }

    /// H1: any other `#` after the token refuses (user text is never
    /// joined, a quoted `#` never guessed at).
    #[test]
    fn site_comment_foreign_refused() {
        let token = "reg.example.com/app:$TAG";
        for rest in [
            "  # 2.4.0",
            "  # keep me",
            "  #2.4.1",
            "  # 2.4.1 # x",
            " \"#\"",
        ] {
            let text = format!("a:\n  image: {token}{rest}\n");
            assert_no_comment(commented(&text, token, true, "2.4.1"));
        }
        let flow = FLOW.replace("$V]", "$V]  # 2.4.1");
        assert_no_comment(commented(&flow, "reg.example.com/api:$V", true, "2.4.1"));
    }

    /// D78: only a tag of the tag grammar is written.
    #[test]
    fn site_comment_tag_validated() {
        let text = "a:\n  image: reg.example.com/app:$TAG\n";
        let token = "reg.example.com/app:$TAG";
        let long = "a".repeat(129);
        for tag in ["a#b", "a b", long.as_str(), "", "-x", "a\nb: 1"] {
            assert_no_comment(commented(text, token, true, tag));
        }
        let ok = "a".repeat(128);
        assert!(matches!(commented(text, token, true, &ok), Ok(Some(_))));
    }

    /// `!comment_ok` (a line ending inside a multi-line token) refuses;
    /// so does a token spanning lines, whose last line is not its site's.
    #[test]
    fn site_comment_not_ok_refused() {
        let text = "a:\n  image: reg.example.com/app:$TAG\n";
        assert_no_comment(commented(text, "reg.example.com/app:$TAG", false, "2.4.1"));
        let text = "a:\n  image: \"reg.example.com/\n    app:$TAG\"\n";
        let token = "\"reg.example.com/\n    app:$TAG\"";
        assert_no_comment(commented(text, token, true, "2.4.1"));
    }

    /// A routed site group writes its pin, then its comment; a refused
    /// comment drops the pin with it.
    #[test]
    fn site_route_pin_then_comment() {
        let (text, defs, token) = shapes().remove(0);
        let files = MemFiles::new().run("ci.yml", &text);
        let (p, out) = route_shape(&files, &defs, token);
        let splices: Vec<Splice> = out.unwrap().into_iter().map(|(_, s)| s).collect();
        let d = fake_digest(&composed(&p));
        let want = text.replace(token, &format!("{token}@{d}  # 2.4.1"));
        assert_eq!(apply(&text, &splices), want);
        let foreign = text.replace(token, &format!("{token}  # keep me"));
        let files = MemFiles::new().run("ci.yml", &foreign);
        let (_, out) = route_shape(&files, &defs, token);
        assert_eq!(out, Err(Skip::new(ReasonClass::Policy, NO_COMMENT)));
    }

    /// The tag grammar here is `oci/chart.rs` `tag_ok`'s.
    #[cfg(feature = "oci")]
    #[test]
    fn tag_token_agrees_with_tag_ok() {
        let (max, over) = ("a".repeat(128), "a".repeat(129));
        let table = [
            "",
            "a",
            "latest",
            "2.4.1",
            "_x",
            "-x",
            ".x",
            "x-",
            "a#b",
            "a b",
            "a/b",
            "a:b",
            "a@b",
            "v1.0-rc_1",
            "ä",
            "a\n",
            &max,
            &over,
        ];
        for t in table {
            assert_eq!(tag_token(t), crate::oci::chart::tag_ok(t), "{t:?}");
        }
    }

    /// What [`guard`] leaves of `routed` over `groups` of `p`.
    fn guarded(
        files: &MemFiles,
        p: &Project<FakeTarget>,
        groups: &[GroupPlan],
        routed: Vec<Routed>,
    ) -> Vec<Routed> {
        let mut m = Merged {
            routed,
            per_file: std::collections::BTreeMap::new(),
        };
        guard(&mut m, p, groups, files);
        m.routed
    }

    /// Group `group` pinned with `splices` in `ci.yml`.
    fn writes(group: usize, splices: Vec<Splice>) -> Routed {
        let splices = splices.into_iter().map(|s| (FileId(0), s)).collect();
        Routed {
            group,
            plan: Plan::new(Status::Pinned),
            splices,
            row: None,
        }
    }

    /// The end of the first `token` of `text`.
    fn end_of(text: &str, token: &str) -> usize {
        text.find(token).unwrap() + token.len()
    }

    /// A digest pin inserted at `at`.
    fn pin_at(at: usize) -> Splice {
        Splice::insert(at, format!("@{}", fake_digest("x")))
    }

    fn assert_changed(r: &Routed) {
        let why = Skip::new(ReasonClass::Error, CHANGED);
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.row, Some(why.clone()));
        assert_eq!(r.plan, Plan::unresolved(why));
    }

    /// Guard: what `route` writes for a site group (its pin, then its
    /// comment) passes the guard unchanged, in every T11 shape.
    #[test]
    fn anyway_guard_keeps_own_pin_and_comment() {
        for (text, defs, token) in shapes() {
            let files = MemFiles::new().run("ci.yml", &text);
            let (p, out) = route_shape(&files, &defs, token);
            let gp = site_group(&p, Some("2.4.1"));
            let r = writes(0, out.unwrap().into_iter().map(|(_, s)| s).collect());
            assert_eq!(r.splices.len(), 2, "{token}");
            assert_eq!(
                guarded(&files, &p, &[gp], vec![r.clone()]),
                vec![r],
                "{token}"
            );
        }
    }

    /// (c): a site group's splice inside a definition drops the group's
    /// splices with `unresolved (internal: edit changes another
    /// reference)`; a group that is not a site group may write there.
    #[test]
    fn anyway_guard_refuses_definition_splice() {
        let (text, defs, token) = shapes().remove(0);
        let files = MemFiles::new().run("ci.yml", &text);
        let p = model(&files, &defs, token);
        let plain = GroupPlan {
            anyway: Vec::new(),
            ..site_group_at(&p, 0, None)
        };
        let groups = [site_group_at(&p, 0, Some("2.4.1")), plain];
        let value = text.find("2.4.1").unwrap();
        let own = pin_at(end_of(&text, token));
        for bad in [
            vec![Splice::replace(value, value + 5, "2.5.0")],
            vec![own.clone(), Splice::insert(value + 1, "@x")],
            vec![own, pin_at(value + 5)],
        ] {
            let out = guarded(
                &files,
                &p,
                &groups,
                vec![writes(0, bad.clone()), writes(1, bad.clone())],
            );
            assert_changed(&out[0]);
            assert_eq!(out[1], writes(1, bad));
        }
    }

    /// Plan review M3: a definition's value span is the closed interval
    /// `[start, end]`: an insertion at the end of the plain `TAG: 2.4.1`
    /// changes it, as the use's own pin (a site at that token) or as its
    /// comment.
    #[test]
    fn anyway_guard_refuses_append_at_plain_definition_end() {
        let text = "variables:\n  TAG: 2.4.1\n";
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &["2.4.1"]);
        let gp = site_group_at(&p, 0, Some("2.4.1"));
        let out = guarded(
            &files,
            &p,
            &[gp],
            vec![writes(0, vec![pin_at(end_of(text, "2.4.1"))])],
        );
        assert_changed(&out[0]);

        let text = "a:\n  image: reg.example.com/app:$TAG\nvariables:\n  TAG: 2.4.1\n";
        let token = "reg.example.com/app:$TAG";
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &[token]);
        let gp = site_group_at(&p, 0, Some("2.4.1"));
        let comment = Splice::insert(end_of(text, "TAG: 2.4.1"), "  # 2.4.1");
        let splices = vec![pin_at(end_of(text, token)), comment];
        assert_changed(&guarded(&files, &p, &[gp], vec![writes(0, splices)])[0]);
    }

    /// T41f (security review 3 N2, D436): the pin is the digest at
    /// `Use::splice_end`'s offset only; one inserted anywhere else inside
    /// the site's token (its start, inside `$TAG`) drops the group.
    #[test]
    fn anyway_guard_refuses_pin_inside_own_token() {
        let text = "variables:\n  TAG: 2.4.1\na:\n  image: reg.example.com/app:$TAG\n";
        let app = "reg.example.com/app:$TAG";
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &[app]);
        let gp = site_group_at(&p, 0, Some("2.4.1"));
        let own = end_of(text, app);
        let ok = writes(0, vec![pin_at(own)]);
        let kept = guarded(&files, &p, std::slice::from_ref(&gp), vec![ok.clone()]);
        assert_eq!(kept, vec![ok]);
        for at in [own - app.len(), own - 2] {
            let out = guarded(
                &files,
                &p,
                std::slice::from_ref(&gp),
                vec![writes(0, vec![pin_at(at)])],
            );
            assert_changed(&out[0]);
        }
    }

    /// (c): a splice that is neither the group's pin at its own site nor its
    /// own comment drops the group; the other site group keeps its pin.
    #[test]
    fn anyway_guard_refuses_foreign_site() {
        let text = "variables:\n  TAG: 2.4.1\na:\n  image: reg.example.com/app:$TAG\nb:\n  image: reg.example.com/lib:$TAG\n";
        let (app, lib) = ("reg.example.com/app:$TAG", "reg.example.com/lib:$TAG");
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &[app, lib]);
        let groups = [1, 0].map(|k| site_group_at(&p, k, Some("2.4.1")));
        let (own, theirs) = (end_of(text, app), end_of(text, lib));
        let comment = |tag: &str| Splice::insert(own, format!("  # {tag}"));
        for bad in [
            vec![pin_at(theirs)],
            vec![pin_at(own), Splice::insert(theirs, "  # 2.4.1")],
            vec![pin_at(own), comment("9.9.9")],
            vec![Splice::insert(own, "@latest")],
            vec![Splice::replace(own - 4, own, "@sha256:")],
        ] {
            let out = guarded(
                &files,
                &p,
                &groups,
                vec![writes(1, bad), writes(0, vec![pin_at(theirs)])],
            );
            assert_changed(&out[0]);
            assert_eq!(out[1], writes(0, vec![pin_at(theirs)]));
        }
        let mut elsewhere = writes(1, vec![pin_at(own)]);
        elsewhere.splices[0].0 = FileId(1);
        assert_changed(&guarded(&files, &p, &groups, vec![elsewhere])[0]);
    }

    /// T26f (checkpoint 3 L3): the comment check reads the file text: a
    /// site group's `  # <tag>` on the next line is refused even where that
    /// line holds no model token (`script: [x]`); on its own line it passes.
    #[test]
    fn anyway_guard_refuses_comment_on_next_line() {
        let text =
            "variables:\n  TAG: 2.4.1\na:\n  image: reg.example.com/app:$TAG\n  script: [x]\n";
        let token = "reg.example.com/app:$TAG";
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &[token]);
        let gp = [site_group_at(&p, 0, Some("2.4.1"))];
        let pin = pin_at(end_of(text, token));
        let comment = |at: usize| Splice::insert(at, "  # 2.4.1");
        let ok = writes(0, vec![pin.clone(), comment(end_of(text, token))]);
        assert_eq!(guarded(&files, &p, &gp, vec![ok.clone()]), vec![ok]);
        let bad = writes(0, vec![pin, comment(end_of(text, "[x]"))]);
        assert_changed(&guarded(&files, &p, &gp, vec![bad])[0]);
    }

    /// T26i: `\r` alone is a line break as well (`line_end`, `after_token`):
    /// a comment on the next line of a CR-only file is refused.
    #[test]
    fn anyway_guard_refuses_comment_after_cr() {
        let text =
            "variables:\r  TAG: 2.4.1\ra:\r  image: reg.example.com/app:$TAG\r  script: [x]\r";
        let token = "reg.example.com/app:$TAG";
        let files = MemFiles::new().run("ci.yml", text);
        let p = uses_model(&files, &[("TAG", "2.4.1")], &[token]);
        let gp = [site_group_at(&p, 0, Some("2.4.1"))];
        let pin = pin_at(end_of(text, token));
        let bad = writes(
            0,
            vec![pin, Splice::insert(end_of(text, "[x]"), "  # 2.4.1")],
        );
        assert_changed(&guarded(&files, &p, &gp, vec![bad])[0]);
    }

    /// The guard's verdict on site group 0 (tag `2.4.1`) of `svc:
    /// [reg/api:$V, reg/worker:$W]<comment>` writing its pin and `edit`'s
    /// splice, given the offset of the line's end and of its comment body.
    fn guarded_list(comment: &str, edit: &dyn Fn(usize, usize) -> Splice) -> Vec<Routed> {
        let line = format!("svc: [reg/api:$V, reg/worker:$W]{comment}\n");
        let text = format!("variables:\n  V: \"2.4.1\"\n  W: \"3.0.0\"\n{line}b: 1  # 1.0\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let defs = [("V", "\"2.4.1\""), ("W", "\"3.0.0\"")];
        let p = uses_model(&files, &defs, &["reg/api:$V", "reg/worker:$W"]);
        let gp = site_group_at(&p, 0, Some("2.4.1"));
        let end = end_of(&text, line.trim_end());
        let body = text.find("# ").map_or(end, |at| at + 2);
        let splices = vec![pin_at(end_of(&text, "reg/api:$V")), edit(end, body)];
        guarded(&files, &p, &[gp], vec![writes(0, splices)])
    }

    /// D628: a site group may write its line's whole list, at the line's
    /// end or in place of exactly the record there.
    #[test]
    fn anyway_guard_accepts_own_list() {
        let list = "2.4.1, 3.0.0";
        let insert = |end: usize, _: usize| Splice::insert(end, format!("  # {list}"));
        let replace = |end: usize, body: usize| Splice::replace(body, end, list);
        for out in [
            guarded_list("", &insert),
            guarded_list("  # 1.0", &replace),
            guarded_list("  # 1.0, 3.0.0", &replace),
        ] {
            assert_eq!((out[0].splices.len(), &out[0].row), (2, &None));
        }
    }

    /// D635 (security review 2 N2): the guard finds the record that `Lines`
    /// finds after the line's last token, also past a string with a ` #`
    /// between the group's own token and that one.
    #[test]
    fn anyway_guard_finds_the_record_past_a_string() {
        let line = "svc: [reg/api:$V, {alias: \"y # z\", name: reg/worker:$W}] # 1.0";
        let text = format!("variables:\n  V: \"2.4.1\"\n  W: \"3.0.0\"\n{line}\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let defs = [("V", "\"2.4.1\""), ("W", "\"3.0.0\"")];
        let p = uses_model(&files, &defs, &["reg/api:$V", "reg/worker:$W"]);
        let gp = site_group_at(&p, 0, Some("2.4.1"));
        let end = end_of(&text, line);
        let guarded = |start: usize, gp: &GroupPlan| {
            let list = Splice::replace(start, end, "2.4.1, 3.0.0");
            let splices = vec![pin_at(end_of(&text, "reg/api:$V")), list];
            guarded(
                &files,
                &p,
                std::slice::from_ref(gp),
                vec![writes(0, splices)],
            )
        };
        let out = guarded(end - "1.0".len(), &gp);
        assert_eq!((out[0].splices.len(), &out[0].row), (2, &None));
        // The string's bytes are not the record.
        let from = text.find("z\", name").expect("the string");
        assert_changed(&guarded(from, &gp)[0]);
    }

    /// D628, D78: a list without the group's tag, or with an item that is
    /// no tag token, is not its own.
    #[test]
    fn anyway_guard_refuses_list_without_own_tag() {
        for list in [
            "3.0.0, 4.0.0",
            "3.0.0",
            "2.4.1, a b",
            "2.4.1,",
            "2.4.1, 3.0.0\nx: 1",
            "",
        ] {
            let insert = |end: usize, _: usize| Splice::insert(end, format!("  # {list}"));
            assert_changed(&guarded_list("", &insert)[0]);
            let replace = |end: usize, body: usize| Splice::replace(body, end, list);
            assert_changed(&guarded_list("  # 1.0, 3.0.0", &replace)[0]);
        }
    }

    /// D628: nothing but the record's bytes is replaced: no part of it, no
    /// `#`, no user text, no other line's comment.
    #[test]
    fn anyway_guard_refuses_replacing_other_bytes() {
        let list = "2.4.1, 3.0.0";
        let at = |from: isize, to: isize| {
            move |end: usize, body: usize| {
                Splice::replace(
                    body.strict_add_signed(from),
                    end.strict_add_signed(to),
                    list,
                )
            }
        };
        let record = "  # 1.0, 3.0.0";
        for out in [
            guarded_list(record, &at(5, 0)),
            guarded_list(record, &at(0, -2)),
            guarded_list(record, &at(-2, 0)),
            guarded_list(record, &at(-5, 0)),
            guarded_list(record, &at(0, 1)),
            guarded_list("  # keep me", &at(0, 0)),
            guarded_list("  # keep, me too", &at(0, 0)),
            guarded_list("", &|end, _| Splice::replace(end + 9, end + 12, list)),
        ] {
            assert_changed(&out[0]);
        }
    }

    /// S55's flow line (site groups 0, 1) and a block line (site group 2).
    const LINES: &str =
        "variables:\n  V: \"2.4.1\"\nsvc: [reg/api:$V, reg/worker:$V]\nb:\n  image: reg/app:$V\n";

    /// [`LINES`]' site groups as T13 routes them: on the flow line, 0 holds
    /// the coalesced comment and 1 only its pin; 2 its pin and comment.
    fn lines() -> (MemFiles, Project<FakeTarget>, Vec<GroupPlan>, Vec<Routed>) {
        let files = MemFiles::new().run("ci.yml", LINES);
        let tokens = ["reg/api:$V", "reg/worker:$V", "reg/app:$V"];
        let p = uses_model(&files, &[("V", "\"2.4.1\"")], &tokens);
        let groups = (0..3)
            .map(|k| site_group_at(&p, k, Some("2.4.1")))
            .collect();
        let [api, worker, app] = tokens.map(|t| end_of(LINES, t));
        let comment = |at: usize| Splice::insert(at, "  # 2.4.1");
        let routed = vec![
            writes(0, vec![pin_at(api), comment(end_of(LINES, "$V]"))]),
            writes(1, vec![pin_at(worker)]),
            writes(2, vec![pin_at(app), comment(app)]),
        ];
        (files, p, groups, routed)
    }

    /// Routed group `group` that an earlier guard dropped: `plan` and `why`.
    fn dropped(group: usize, plan: fn(Skip) -> Plan, why: &Skip) -> Routed {
        Routed {
            group,
            plan: plan(why.clone()),
            splices: Vec::new(),
            row: Some(why.clone()),
        }
    }

    /// §F.10, plan review M4: the non-holder dropped by an overlap drops the
    /// holder of the line's comment, with the same row.
    #[test]
    fn line_unit_drops_comment_holder_with_partner() {
        let (files, p, groups, mut routed) = lines();
        let why = Skip::new(ReasonClass::Error, "internal: overlapping edits");
        routed[1] = dropped(1, Plan::unresolved, &why);
        let out = guarded(&files, &p, &groups, routed.clone());
        assert_eq!(out[0], dropped(0, Plan::unresolved, &unit_row(&why)));
        assert_eq!(out[1..], routed[1..]);
    }

    /// §F.10: the holder dropped drops its partner, as the holder's status.
    #[test]
    fn line_unit_drops_partner_with_holder() {
        let (files, p, groups, mut routed) = lines();
        let why = Skip::new(ReasonClass::Policy, "policy says no");
        routed[0] = dropped(0, Plan::skipped, &why);
        let out = guarded(&files, &p, &groups, routed.clone());
        assert_eq!(out[1], dropped(1, Plan::skipped, &unit_row(&why)));
        assert_eq!(out[0], routed[0]);
        assert_eq!(out[2], routed[2]);
    }

    /// The row of a member written by nobody because another image on its
    /// line was refused (N2, D496).
    fn unit_row(why: &Skip) -> Skip {
        Skip::new(why.class, format!("{UNIT} ({})", why.text))
    }

    /// N2 (D496, spot check 3): the member that writes learns that another
    /// image on its line is refused, and why, with the first refused one's
    /// class and status; it does not repeat that one's own text.
    #[test]
    fn n2_follower_row_names_unit() {
        let (files, p, groups, mut routed) = lines();
        let why = Skip::new(ReasonClass::Policy, "edit site has escapes");
        routed[1] = dropped(1, Plan::skipped, &why);
        let out = guarded(&files, &p, &groups, routed.clone());
        let row = unit_row(&why);
        assert_eq!(
            row.text,
            "not written: another image on this line is refused (edit site has escapes)"
        );
        assert_eq!(out[0], dropped(0, Plan::skipped, &row));
        assert_eq!(out[1], routed[1]);
        assert_eq!(out[2], routed[2], "another line");
    }

    /// [`lines`] whose use 1 is a re-pin of `reg/worker:$V@<held>` writing
    /// its new digest, in one unit with uses 0 and 2, first pins; what
    /// [`whole`] leaves once the members of `lost` dropped for its reasons.
    fn unit_after(lost: &[(usize, &Skip)]) -> Vec<Routed> {
        let held = format!("reg/worker:$V@{}", fake_digest("held"));
        let text = LINES.replace("reg/worker:$V", &held);
        let files = MemFiles::new().run("ci.yml", &text);
        let p = uses_model(
            &files,
            &[("V", "\"2.4.1\"")],
            &["reg/api:$V", &held, "reg/app:$V"],
        );
        let first = [0, 2].map(|k| site_group_at(&p, k, Some("2.4.1")));
        let repin = GroupPlan {
            anyway: Vec::new(),
            ..site_group_at(&p, 1, None)
        };
        let value = p.uses[1].value.as_ref().unwrap().text();
        let digest = value.find("sha256:").unwrap()..value.len();
        let edit = TextEdit {
            range: digest,
            with: fake_digest("new"),
        };
        let at = end_of(&text, &held);
        let new = Splice::replace(at - 71, at, fake_digest("new"));
        let pin = |k: usize, token: &str| writes(k, vec![pin_at(end_of(&text, token))]);
        let mut routed = vec![
            pin(0, "reg/api:$V"),
            writes(1, vec![new]),
            pin(2, "reg/app:$V"),
        ];
        routed[1].plan.edits = vec![edit];
        for (k, why) in lost {
            routed[*k] = dropped(*k, Plan::skipped, why);
        }
        let per_file = BTreeMap::new();
        let mut m = Merged { routed, per_file };
        let [a, b] = first;
        whole(&mut m, &p, &[a, repin, b], &[Unit::from([0, 1, 2])]);
        m.routed
    }

    /// D627: a re-pin that lost its splices takes the first pin of its unit
    /// with it, with N2's text and its status; it keeps its own row.
    #[test]
    fn unit_covers_repins() {
        let why = Skip::new(ReasonClass::Policy, "policy says no");
        let out = unit_after(&[(1, &why)]);
        assert_eq!(out[0], dropped(0, Plan::skipped, &unit_row(&why)));
        assert_eq!(out[2], dropped(2, Plan::skipped, &unit_row(&why)));
        assert_eq!(out[1], dropped(1, Plan::skipped, &why));
    }

    /// D627, D438: a re-pin dropped with its unit keeps a stale pin, and
    /// its row says so. One already dropped by N2 is not the reason.
    #[test]
    fn unit_repin_names_the_stale_pin() {
        let why = Skip::new(ReasonClass::Policy, "policy says no");
        let row = |why: &Skip| {
            let held = fake_digest("held");
            Skip::new(
                ReasonClass::Policy,
                format!("stale pin {} kept: {}", &held[..19], unit_row(why).text),
            )
        };
        let out = unit_after(&[(0, &why)]);
        assert_eq!(out[1], dropped(1, Plan::unresolved, &row(&why)));
        let out = unit_after(&[(0, &unit_row(&why)), (2, &why)]);
        assert_eq!(out[1], dropped(1, Plan::unresolved, &row(&why)));
    }

    /// N2: a refused member keeps its own row and status, however many
    /// members of the line are refused; the writer takes the first's status.
    #[test]
    fn n2_refused_member_keeps_own_row() {
        let text = "variables:\n  V: \"2.4.1\"\nsvc: [reg/api:$V, reg/worker:$V, reg/x:$V]\n";
        let files = MemFiles::new().run("ci.yml", text);
        let tokens = ["reg/api:$V", "reg/worker:$V", "reg/x:$V"];
        let p = uses_model(&files, &[("V", "\"2.4.1\"")], &tokens);
        let groups: Vec<_> = (0..3)
            .map(|k| site_group_at(&p, k, Some("2.4.1")))
            .collect();
        let first = Skip::new(ReasonClass::Policy, "edit site has escapes");
        let second = Skip::new(ReasonClass::Error, "internal: overlapping edits");
        let comment = Splice::insert(end_of(text, "$V]"), "  # 2.4.1");
        let routed = vec![
            writes(0, vec![pin_at(end_of(text, tokens[0])), comment]),
            dropped(1, Plan::skipped, &first),
            dropped(2, Plan::unresolved, &second),
        ];
        let out = guarded(&files, &p, &groups, routed.clone());
        assert_eq!(out[0], dropped(0, Plan::skipped, &unit_row(&first)));
        assert_eq!(out[1..], routed[1..]);
    }

    /// Guard: a line where every site group writes keeps them all; a drop on
    /// one line leaves the others; a site group that writes nothing and was
    /// not refused (row `None`) drops no partner.
    #[test]
    fn line_unit_keeps_other_lines() {
        let (files, p, groups, routed) = lines();
        assert_eq!(guarded(&files, &p, &groups, routed.clone()), routed);
        let mut one = routed.clone();
        one[2] = dropped(2, Plan::unresolved, &Skip::new(ReasonClass::Error, CHANGED));
        assert_eq!(guarded(&files, &p, &groups, one.clone()), one);
        let mut quiet = routed.clone();
        quiet[1] = Routed {
            plan: Plan::new(Status::Ok),
            ..writes(1, Vec::new())
        };
        assert_eq!(guarded(&files, &p, &groups, quiet.clone()), quiet);
    }
}

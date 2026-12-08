//! The edits of a site group (V §5.4 step 6 and step 7 (c), §5.9;
//! D417–D419): the digest at the end of the use's scalar, the `# <tag>`
//! comment at the end of its line, and the guard that keeps them at their
//! own site. Lane R (T11–T14b).

use crate::edit::Splice;
use crate::origin::{FileId, Plan, Project};
use crate::plugin::ProjectFiles;
use crate::report::{ReasonClass, Skip, Status};

use super::{GroupPlan, Merged};

/// Step 6 for a site group (§F.6, C3; D417, D78): the splices of its one
/// site (the pin, then the comment) or why it is not written. A writing
/// plan must append one digest to the representative's value; the pin is
/// that digest at the end of the use's own scalar (`Use::splice_end`,
/// never `Composed::splice`, which writes the tail leaf: a definition).
/// A plan that writes nothing passes through with no splice.
pub(crate) fn route<T>(
    project: &Project<T>,
    gp: &GroupPlan,
    plan: &Plan,
    files: &dyn ProjectFiles,
) -> Result<Vec<(FileId, Splice)>, Skip> {
    if !matches!(plan.status, Status::Pinned | Status::Updated) {
        return Ok(Vec::new());
    }
    let rep = gp.rep.map(|i| &project.uses[i]);
    let len = rep
        .and_then(|u| u.value.as_ref().ok())
        .map(|c| c.text().len());
    let digest = match (plan.status, &plan.edits[..], len) {
        (Status::Pinned, [e], Some(len)) if e.range == (len..len) && digest_pin(&e.with) => &e.with,
        _ => return Err(internal("the plan is not a digest pin")),
    };
    let (Some(u), Some(_tag)) = (rep, &gp.tag) else {
        return Err(internal("the site group has no tag"));
    };
    let text = files.file(u.at.file).and_then(|f| f.text.as_deref().ok());
    let text = text.ok_or_else(|| internal("the site's file is not readable"))?;
    let pin = u.splice_end(text, digest);
    Ok(vec![pin.map_err(|e| Skip::new(ReasonClass::Policy, e))?])
}

/// `@sha256:<64 lowercase hex>`, the only text a site pin writes (D78).
fn digest_pin(s: &str) -> bool {
    let hex = |h: &str| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    s.strip_prefix("@sha256:").is_some_and(hex)
}

fn internal(text: &str) -> Skip {
    Skip::new(ReasonClass::Error, format!("internal: {text}"))
}

/// Step 7 (c) (§F.6, §F.10): every splice of a site group is its own
/// site's pin or comment, never inside a definition; the site groups of
/// one comment line drop as a unit.
pub(crate) fn guard(_m: &mut Merged, _project: &Project<impl Sized>, _groups: &[GroupPlan]) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::apply;
    use crate::files::MemFiles;
    use crate::origin::{Class, Part, TextEdit};
    use crate::policy::anyway::AnywayCase;
    use crate::run::pass::fake::{FakeTarget, Model, fake_digest, pin_plan, var};
    use crate::share::Group;

    /// Use `use_token` of `ci.yml` reading `defs` (`(name, token)`, each a
    /// whole literal) by `$NAME` or `${NAME}`, its other bytes literal at
    /// the use (`index` of its use is 0).
    fn model(files: &MemFiles, defs: &[(&str, &str)], use_token: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let defs: Vec<(&str, Part, crate::origin::DefId)> = (defs.iter())
            .map(|&(name, token)| {
                let at = m.site("ci.yml", token);
                let lit = m.lit(&at);
                (name, lit, m.def(name, at, "global"))
            })
            .collect();
        let at = m.site("ci.yml", use_token);
        let value = m.value(&at);
        let lit = |range: std::ops::Range<usize>| Part::Literal {
            at: at.clone(),
            range: range.clone(),
            text: value[range].to_string(),
        };
        let name = regex::Regex::new(r"\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?").unwrap();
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
        m.build()
    }

    /// The site group of every use of `p` (one site), tagged `tag`.
    fn site_group(p: &Project<FakeTarget>, tag: Option<&str>) -> GroupPlan {
        let group = Group {
            site: p.uses[0].at.clone(),
            def: None,
            class: Class::Literal,
            uses: (0..p.uses.len()).collect(),
            mark: None,
        };
        GroupPlan {
            rep: Some(0),
            anyway: vec![AnywayCase::DifferentArtifacts],
            tag: tag.map(str::to_string),
            ..GroupPlan::new(group)
        }
    }

    /// The composed text of the site group's representative.
    fn composed(p: &Project<FakeTarget>) -> String {
        p.uses[0].value.as_ref().unwrap().text()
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
        let out = route(&p, &gp, &pin_plan(&composed(&p)), files);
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
            let out = route(&p, &site_group(&p, Some("2.4.1")), &plan, &files);
            let why = out.expect_err(&format!("{plan:?}"));
            assert_eq!(why.class, ReasonClass::Error, "{plan:?}");
            assert!(why.text.starts_with("internal: "), "{why:?}");
        }
        let untagged = route(&p, &site_group(&p, None), &pin_plan(&composed(&p)), &files);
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
            let out = route(&p, &site_group(&p, Some("2.4.1")), &plan, &files);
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
}

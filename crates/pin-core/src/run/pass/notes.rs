//! The A3 notes (VD68, row 86; D422): the variables a use reads that were
//! not resolved because the use was not looked up. Lane N (T19, T20).

#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d3.T19

use std::collections::{BTreeMap, BTreeSet};

use crate::origin::{DefId, Definition, Part, Project, Site};
use crate::plugin::{Plugin, ProjectFiles};
use crate::report::VarNote;

use super::{GroupPlan, UseState};

/// What the walk learnt per definition (§F.7, D422): a definition read by
/// many uses is walked once.
#[derive(Default)]
pub(crate) struct Memo {
    /// The definitions read through a definition, itself included.
    closure: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The names in a definition's value text, lexed once.
    names: BTreeMap<DefId, Vec<String>>,
}

impl Memo {
    /// Adds to `reads` every definition read through `def` (its value's
    /// composed `parts`), `def` included. One step per call; a definition
    /// seen before is answered from the memo.
    fn close(&mut self, def: DefId, parts: &[Part], reads: &mut BTreeSet<DefId>) {
        #[cfg(test)]
        super::steps::tick();
        if let Some(seen) = self.closure.get(&def) {
            reads.extend(seen.iter().copied());
            return;
        }
        let mut sub = BTreeSet::from([def]);
        for part in parts {
            if let Part::Var { def: inner, parts } = part {
                self.close(*inner, parts, &mut sub);
            }
        }
        reads.extend(sub.iter().copied());
        self.closure.insert(def, sub);
    }

    /// The names in `def`'s value text, lexed once.
    fn names<P: Plugin, T>(
        &mut self,
        p: &P,
        project: &Project<T>,
        files: &dyn ProjectFiles,
        def: DefId,
    ) -> Vec<String> {
        if let Some(names) = self.names.get(&def) {
            return names.clone();
        }
        let text = def_at(project, def).map(|d| token_text(files, &d.at));
        let names = p.names_in(&text.unwrap_or_default());
        self.names.insert(def, names.clone());
        names
    }
}

/// The text of `at`'s token as written (quotes included).
fn token_text(files: &dyn ProjectFiles, at: &Site) -> String {
    let range = at.verbatim.clone().unwrap_or_else(|| at.span.clone());
    let text = files.file(at.file).and_then(|f| f.text.as_deref().ok());
    text.and_then(|t| t.get(range))
        .unwrap_or_default()
        .to_string()
}

fn def_at<T>(project: &Project<T>, id: DefId) -> Option<&Definition> {
    let direct = project.defs.get(id.0 as usize).filter(|d| d.id == id);
    direct.or_else(|| project.defs.iter().find(|d| d.id == id))
}

/// The names of use `u` and the definitions they read (§F.7): the names
/// its token reads, then the names of each definition read through it,
/// paired with the definition of that name among those read (none when
/// it has no definition). One entry per (name, definition), sorted.
pub(crate) fn read<P: Plugin>(
    p: &P,
    project: &Project<P::Target>,
    files: &dyn ProjectFiles,
    u: usize,
    memo: &mut Memo,
) -> Vec<(String, Option<DefId>)> {
    let mut reads: BTreeSet<DefId> = BTreeSet::new();
    let parts: &[Part] = match &project.uses[u].value {
        Ok(c) => &c.parts,
        Err(f) => {
            reads.extend(f.defs.iter().copied());
            f.as_seen.as_ref().map_or(&[], |c| &c.parts)
        }
    };
    for part in parts {
        if let Part::Var { def, parts } = part {
            memo.close(*def, parts, &mut reads);
        }
    }
    let mut by_name: BTreeMap<String, Vec<DefId>> = BTreeMap::new();
    for &d in &reads {
        if let Some(def) = def_at(project, d) {
            by_name.entry(def.name.clone()).or_default().push(d);
        }
    }
    let mut names = p.names_in(&token_text(files, &project.uses[u].at));
    for &d in &reads {
        names.extend(memo.names(p, project, files, d));
    }
    let mut out: BTreeSet<(String, Option<DefId>)> = BTreeSet::new();
    for name in names {
        match by_name.get(&name) {
            Some(defs) => out.extend(defs.iter().map(|&d| (name.clone(), Some(d)))),
            None => {
                out.insert((name, None));
            }
        }
    }
    out.into_iter().collect()
}

/// One note per (site, name, reason), sorted (C5, §F.7).
pub(crate) fn notes<P: Plugin>(
    _p: &P,
    _project: &Project<P::Target>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    _files: &dyn ProjectFiles,
) -> Vec<VarNote> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::MemFiles;
    use crate::report::{ReasonClass, Skip};
    use crate::run::pass::fake::{FakeModel, FakeTarget, Model, var};
    use crate::run::pass::steps;

    /// `u`'s names and definitions, as the walk reads them.
    fn names_of(
        files: &MemFiles,
        p: &Project<FakeTarget>,
        u: usize,
    ) -> Vec<(String, Option<DefId>)> {
        read(&FakeModel::default(), p, files, u, &mut Memo::default())
    }

    /// `$APP` reads `APP` (`reg/app:$TAG`), which reads `TAG`: both names
    /// are read, each paired with its definition.
    #[test]
    fn names_read_direct_and_through_definitions() {
        let text = "variables:\n  TAG: \"2.4.1\"\n  APP: reg/app:$TAG\na:\n  image: $APP\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let tag_at = m.site("ci.yml", "\"2.4.1\"");
        let tag_lit = m.lit(&tag_at);
        let tag = m.def("TAG", tag_at, "global");
        let app_at = m.site("ci.yml", "reg/app:$TAG");
        let app = m.def("APP", app_at.clone(), "global");
        let app_parts = vec![
            Part::Literal {
                at: app_at,
                range: 0..8,
                text: "reg/app:".to_string(),
            },
            var(tag, vec![tag_lit]),
        ];
        let at = m.site("ci.yml", "$APP");
        let u = m.use_ok("image", at, "a", vec![var(app, app_parts)]);
        let p = m.build();
        let want = vec![
            ("APP".to_string(), Some(app)),
            ("TAG".to_string(), Some(tag)),
        ];
        assert_eq!(names_of(&files, &p, u), want);
    }

    /// A name read through two definitions of one name (a job override
    /// beside the global one) gives one entry per definition.
    #[test]
    fn names_read_one_entry_per_definition() {
        let text = "variables:\n  TAG: \"1.0\"\na:\n  TAG: \"2.0\"\n  image: $TAG\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let g_at = m.site("ci.yml", "\"1.0\"");
        let g_lit = m.lit(&g_at);
        let g = m.def("TAG", g_at, "global");
        let j_at = m.site("ci.yml", "\"2.0\"");
        let j_lit = m.lit(&j_at);
        let j = m.def("TAG", j_at, "a");
        let at = m.site("ci.yml", "$TAG");
        let u = m.use_ok(
            "image",
            at,
            "a",
            vec![var(g, vec![g_lit]), var(j, vec![j_lit])],
        );
        let p = m.build();
        let want = vec![("TAG".to_string(), Some(g)), ("TAG".to_string(), Some(j))];
        assert_eq!(names_of(&files, &p, u), want);
    }

    /// A name with no definition (the use failed on it) is read with none.
    #[test]
    fn names_read_undefined_has_no_definition() {
        let files = MemFiles::new().run("ci.yml", "a:\n  image: $NOPE\n");
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "$NOPE");
        let reason = Skip::new(ReasonClass::Error, "undefined");
        let u = m.use_err("image", at, "a", reason, &[]);
        let p = m.build();
        let want = vec![("NOPE".to_string(), None)];
        assert_eq!(names_of(&files, &p, u), want);
    }

    /// `A` reads `B` and `B` reads `A`: the walk ends, both names are read.
    #[test]
    fn names_read_cycle_terminates() {
        let text = "A: \"$B\"\nB: \"$A\"\nx:\n  image: $A\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let a_at = m.site("ci.yml", "\"$B\"");
        let a = m.def("A", a_at, "global");
        let b_at = m.site("ci.yml", "\"$A\"");
        let b = m.def("B", b_at, "global");
        let at = m.site_nth("ci.yml", "$A", 1);
        let reason = Skip::new(ReasonClass::Error, "cycle");
        let u = m.use_err("image", at, "x", reason, &[a, b]);
        let p = m.build();
        let want = vec![("A".to_string(), Some(a)), ("B".to_string(), Some(b))];
        assert_eq!(names_of(&files, &p, u), want);
    }

    /// Budget (plan review Low): N = 200 uses read `$V01`, a chain `V01`
    /// reads `V02` … `V49` reads `V50`. With the memo the walk takes one
    /// step per visited definition once plus one per use (≈ N + 50); a
    /// walk per use would take N · 50 steps and exhaust the budget.
    #[test]
    fn names_read_walk_bounded() {
        const N: usize = 200;
        let mut text = String::new();
        for i in 1..=50 {
            let value = if i < 50 {
                format!("\"$V{:02}\"", i + 1)
            } else {
                "\"end\"".to_string()
            };
            text.push_str(&format!("V{i:02}: {value}\n"));
        }
        for k in 0..N {
            text.push_str(&format!("j{k}:\n  image: $V01\n"));
        }
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let mut defs = Vec::new();
        for i in 1..=50 {
            let at = if i < 50 {
                m.site("ci.yml", &format!("\"$V{:02}\"", i + 1))
            } else {
                m.site("ci.yml", "\"end\"")
            };
            defs.push(m.def(&format!("V{i:02}"), at, "global"));
        }
        let end = m.site("ci.yml", "\"end\"");
        let mut q = vec![m.lit(&end)];
        for i in (1..50).rev() {
            q = vec![var(defs[i], q)];
        }
        let use_parts = vec![var(defs[0], q)];
        for k in 0..N {
            let at = m.site_nth("ci.yml", "$V01", k);
            m.use_ok("image", at, &format!("j{k}"), use_parts.clone());
        }
        let p = m.build();
        let mut memo = Memo::default();
        steps::budget(N + 50 + 10);
        let mut last = Vec::new();
        for u in 0..N {
            last = read(&FakeModel::default(), &p, &files, u, &mut memo);
        }
        assert!(
            last.contains(&("V50".to_string(), Some(defs[49]))),
            "{last:?}"
        );
    }
}

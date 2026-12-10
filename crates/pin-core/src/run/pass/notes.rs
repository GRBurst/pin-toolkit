//! The A3 notes (VD68, row 86; D422): the variables a use reads that were
//! not resolved because the use was not looked up. Lane N (T19, T20).

use std::collections::{BTreeMap, BTreeSet};

use crate::origin::{DefId, Definition, FileId, Part, Project, Site};
use crate::plugin::{Plugin, ProjectFiles};
use crate::report::{Skip, VarNote};

use super::{GroupPlan, UseState, exceeded_reason, guard};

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

/// The text of `at`'s token as written; none of a site in a followed
/// file, whose names no note shows (D502, `guard::written`).
fn token_text(files: &dyn ProjectFiles, at: &Site) -> String {
    guard::written(at, files).unwrap_or_default().to_string()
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
            f.seen().map_or(&[], |c| &c.parts)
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

/// The notes of the run (VD68, A3; §F.7): for every run-file use that was
/// not looked up (no group representative covers it), each name it reads
/// that is not resolved. A name read through a definition in a run file
/// is noted at that definition; any other name at the first use (project
/// order) that reads it. One note per (site, name, reason), sorted (C5).
pub(crate) fn notes<P: Plugin>(
    p: &P,
    project: &Project<P::Target>,
    states: &[UseState],
    groups: &[GroupPlan],
    files: &dyn ProjectFiles,
) -> Vec<VarNote> {
    let n = project.uses.len();
    let mut looked = vec![false; n];
    let mut row: Vec<Option<&Skip>> = vec![None; n];
    for g in groups {
        for &u in &g.group.uses {
            looked[u] |= g.rep.is_some();
            // D494: a restored lent use (`Err`) keeps its own VD5 reason.
            if !g.dissolved && row[u].is_none() && project.uses[u].value.is_ok() {
                row[u] = g.row.as_ref();
            }
        }
    }
    let mut memo = Memo::default();
    let mut first: BTreeMap<(FileId, String, Option<DefId>), (String, usize)> = BTreeMap::new();
    let mut out: BTreeSet<VarNote> = BTreeSet::new();
    for u in 0..n {
        #[cfg(test)]
        super::steps::tick();
        let at = &project.uses[u].at;
        let in_run = files.file(at.file).is_some_and(|f| f.in_run);
        if !in_run || looked[u] {
            continue;
        }
        let state = states.get(u);
        let reason = match (&project.uses[u].value, project.exceeded) {
            (Err(_), Some(c)) => Some(exceeded_reason(c).to_string()),
            (Err(f), None) => Some(f.reason.text.to_string()),
            (Ok(_), _) => state
                .and_then(|s| s.parse_err.as_ref())
                .or(row[u])
                .map(|r| r.text.to_string())
                .or_else(|| state.and_then(|s| s.seen.dropped.clone())),
        };
        let Some(reason) = reason else { continue };
        for (name, def) in read(p, project, files, u, &mut memo) {
            let site = def.and_then(|d| run_def_site(project, files, d));
            match site {
                Some((file, line)) => {
                    out.insert(VarNote {
                        file,
                        line,
                        name,
                        reason: reason.clone(),
                    });
                }
                None => {
                    // The name's site is its first use in this run file (a
                    // pipeline's own uses, D564); every reason of that
                    // file goes there.
                    let site = first
                        .entry((at.file, name.clone(), def))
                        .or_insert_with(|| {
                            let file = files.file(at.file).map(|f| f.display.clone());
                            (file.unwrap_or_default(), at.line + 1)
                        });
                    out.insert(VarNote {
                        file: site.0.clone(),
                        line: site.1,
                        name,
                        reason: reason.clone(),
                    });
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The display and 1-based line of definition `d`, when it is in a run file.
fn run_def_site<T>(
    project: &Project<T>,
    files: &dyn ProjectFiles,
    d: DefId,
) -> Option<(String, usize)> {
    let at = &def_at(project, d)?.at;
    let file = files.file(at.file).filter(|f| f.in_run)?;
    Some((file.display.clone(), at.line + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::MemFiles;
    use crate::report::{ReasonClass, Skip};
    use crate::run::pass::fake::{FakeModel, FakeTarget, Model, var};
    use crate::run::pass::steps;
    use crate::share::{Seen, groups};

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

    fn states_of(n: usize) -> Vec<UseState> {
        (0..n)
            .map(|_| UseState {
                seen: Seen::default(),
                decision: None,
                location: None,
                parse_err: None,
            })
            .collect()
    }

    /// The groups of `p` as the pass plans them: first use represents.
    fn groups_of(p: &Project<FakeTarget>, states: &[UseState]) -> Vec<GroupPlan> {
        let seen: Vec<Seen> = states.iter().map(|s| s.seen.clone()).collect();
        let plan = |g: crate::share::Group| GroupPlan {
            rep: g.uses.first().copied(),
            ..GroupPlan::new(g)
        };
        groups(p, &seen).into_iter().map(plan).collect()
    }

    fn run_notes(
        files: &MemFiles,
        p: &Project<FakeTarget>,
        states: &[UseState],
        groups: &[GroupPlan],
    ) -> Vec<VarNote> {
        notes(&FakeModel::default(), p, states, groups, files)
    }

    fn note(line: usize, name: &str, reason: &str) -> VarNote {
        VarNote {
            file: "ci.yml".to_string(),
            line,
            name: name.to_string(),
            reason: reason.to_string(),
        }
    }

    const APP_DEF: &str = "variables:\n  APP: \"1.0\"\na:\n  image: $APP\n";

    /// VD68: a run-file definition read by a use that was not looked up
    /// is noted at the definition's line, with the use's reason.
    #[test]
    fn notes_site_is_definition_in_run_file() {
        let files = MemFiles::new().run("ci.yml", APP_DEF);
        let mut m = Model::over(&files);
        let app = m.def("APP", m.site("ci.yml", "\"1.0\""), "global");
        let at = m.site("ci.yml", "$APP");
        let reason = Skip::new(ReasonClass::Error, "no pin");
        m.use_err("image", at, "a", reason, &[app]);
        let p = m.build();
        let states = states_of(1);
        let gs = groups_of(&p, &states);
        let want = vec![note(2, "APP", "no pin")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// D494: a lent use restored to its VD5 failure is noted with that
    /// reason, not with the row of the group that held it.
    #[test]
    fn notes_keep_vd5_for_restored() {
        let files = MemFiles::new().run("ci.yml", APP_DEF);
        let mut m = Model::over(&files);
        let app_at = m.site("ci.yml", "\"1.0\"");
        let lit = m.lit(&app_at);
        let app = m.def("APP", app_at.clone(), "global");
        let at = m.site("ci.yml", "$APP");
        let vd5 = Skip::new(ReasonClass::Follow, "include x is not read");
        let u = m.use_unseen("image", at, "a", vd5, vec![var(app, vec![lit])]);
        let p = m.build();
        let states = states_of(1);
        let group = crate::share::Group {
            site: app_at,
            def: Some(app),
            class: crate::origin::Class::Variable,
            uses: vec![u],
            mark: None,
        };
        let mut gp = GroupPlan::new(group);
        gp.row = Some(Skip::new(
            ReasonClass::Shared,
            "$APP is also used elsewhere",
        ));
        let want = vec![note(2, "APP", "include x is not read")];
        assert_eq!(run_notes(&files, &p, &states, &[gp]), want);
    }

    /// VD68: an undefined name is noted once, at the first use (project
    /// order) that reads it, with that use's reason.
    #[test]
    fn notes_undefined_name_at_first_use() {
        let text = "a:\n  image: $X\nb:\n  image: $X\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        for (n, reason) in ["r1", "r1"].into_iter().enumerate() {
            let at = m.site_nth("ci.yml", "$X", n);
            m.use_err("image", at, "a", Skip::new(ReasonClass::Error, reason), &[]);
        }
        let p = m.build();
        let states = states_of(2);
        let gs = groups_of(&p, &states);
        let want = vec![note(2, "X", "r1")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// T26d (checkpoint 3 L2; VD68 keyed by (site, name, reason)): a later
    /// use of a name defined outside the run with another reason gets its
    /// own note, at the name's site (the first use); the same reason again
    /// adds none.
    #[test]
    fn notes_undefined_name_every_reason() {
        let text = "a:\n  image: $X\nb:\n  image: $X\nc:\n  image: $X\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        for (n, reason) in ["r1", "r2", "r1"].into_iter().enumerate() {
            let at = m.site_nth("ci.yml", "$X", n);
            m.use_err("image", at, "a", Skip::new(ReasonClass::Error, reason), &[]);
        }
        let p = m.build();
        let states = states_of(3);
        let gs = groups_of(&p, &states);
        let want = vec![note(2, "X", "r1"), note(2, "X", "r2")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// G3 (D564): an undefined name read by uses in two run files is noted
    /// in each file, at that file's first use, with that file's reason; a
    /// reason never lands at another pipeline's use.
    #[test]
    fn notes_undefined_name_sited_per_run_file() {
        let files = MemFiles::new()
            .run("a.yml", "a:\n  image: $X\n")
            .run("b.yml", "# c\nb:\n  image: $X\n");
        let mut m = Model::over(&files);
        for (file, reason) in [("a.yml", "ra"), ("b.yml", "rb")] {
            let at = m.site(file, "$X");
            m.use_err("image", at, "a", Skip::new(ReasonClass::Error, reason), &[]);
        }
        let p = m.build();
        let states = states_of(2);
        let gs = groups_of(&p, &states);
        let at = |file: &str, line, reason: &str| VarNote {
            file: file.to_string(),
            line,
            name: "X".to_string(),
            reason: reason.to_string(),
        };
        let want = vec![at("a.yml", 2, "ra"), at("b.yml", 3, "rb")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// A use whose group has a representative is looked up: no note. The
    /// same use without one (its group's row) is noted.
    #[test]
    fn notes_none_when_looked_up() {
        let files = MemFiles::new().run("ci.yml", "a:\n  image: $X\n");
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "$X");
        let lit = m.lit(&at);
        m.use_ok("image", at, "a", vec![lit]);
        let p = m.build();
        let states = states_of(1);
        let mut gs = groups_of(&p, &states);
        assert!(run_notes(&files, &p, &states, &gs).is_empty());
        gs[0].rep = None;
        gs[0].row = Some(Skip::new(ReasonClass::Outside, "outside"));
        let want = vec![note(2, "X", "outside")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// One note per (site, name, reason): the same reason twice gives one
    /// note, another reason a second one.
    #[test]
    fn notes_deduped_per_site_name_reason() {
        let text = format!("{APP_DEF}  script: $APP\nb:\n  image: $APP\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let app = m.def("APP", m.site("ci.yml", "\"1.0\""), "global");
        for (n, reason) in ["r", "r", "s"].into_iter().enumerate() {
            let at = m.site_nth("ci.yml", "$APP", n);
            m.use_err(
                "image",
                at,
                "a",
                Skip::new(ReasonClass::Error, reason),
                &[app],
            );
        }
        let p = m.build();
        let states = states_of(3);
        let gs = groups_of(&p, &states);
        let want = vec![note(2, "APP", "r"), note(2, "APP", "s")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// L10: a use that is off (dropped by its rule) is noted too, with the
    /// reason it was dropped for.
    #[test]
    fn notes_off_use_noted() {
        let files = MemFiles::new().run("ci.yml", APP_DEF);
        let mut m = Model::over(&files);
        let app = m.def("APP", m.site("ci.yml", "\"1.0\""), "global");
        let at = m.site("ci.yml", "$APP");
        let lit = m.lit(&m.site("ci.yml", "\"1.0\""));
        m.use_ok("image", at, "a", vec![var(app, vec![lit])]);
        let p = m.build();
        let mut states = states_of(1);
        states[0].seen.dropped = Some("pinning off by rule".to_string());
        let gs = groups_of(&p, &states);
        let want = vec![note(2, "APP", "pinning off by rule")];
        assert_eq!(run_notes(&files, &p, &states, &gs), want);
    }

    /// The definition is in the run, its only reader is in a context file
    /// (not read): the note is never reached (not found).
    #[test]
    fn notes_unread_use_not_found() {
        let files = MemFiles::new()
            .run("ci.yml", "variables:\n  APP: \"1.0\"\n")
            .repo("ctx.yml", "a:\n  image: $APP\n");
        let mut m = Model::over(&files);
        let app = m.def("APP", m.site("ci.yml", "\"1.0\""), "global");
        let at = m.site("ctx.yml", "$APP");
        m.use_err("image", at, "a", Skip::new(ReasonClass::Error, "x"), &[app]);
        let p = m.build();
        let states = states_of(1);
        let gs = groups_of(&p, &states);
        assert!(run_notes(&files, &p, &states, &gs).is_empty());
    }

    use super::super::guard::support::{EXFIL, ctx, guarded, site_in, sub, with_followed};

    /// D502 (VD62, S7): a use the guard skipped is noted by the names
    /// written in run files only: no name lexed from a followed definition
    /// (`$glpat_secret` in `T`'s value) reaches a note.
    #[tokio::test]
    async fn notes_followed_no_marker() {
        let base = MemFiles::new().run("ci.yml", EXFIL);
        let (files, ext) = with_followed(&base, "T: \"$glpat_secret\"\n");
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "evil.example.com/x:$T-1");
        let def_at = site_in(&files, ext, "\"$glpat_secret\"");
        let lit = m.lit(&def_at);
        let t = m.def("T", def_at, "global");
        let parts = vec![
            sub(&at, 0, "evil.example.com/x:"),
            var(t, vec![lit]),
            sub(&at, 21, "-1"),
        ];
        m.use_ok("image", at, "j", parts);
        let fake = FakeModel::new(vec![m.build()]);
        let (p, states, gs) = guarded(&fake, &ctx(&[], &[], false), &files, |_| {}).await;
        assert_eq!(gs[0].rep, None, "the guard skips the group");
        let got = notes(&fake, &p, &states, &gs, &files);
        let names: Vec<&str> = got.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["T"], "{got:?}");
        assert!(!format!("{got:?}").contains("glpat"), "{got:?}");
    }
}

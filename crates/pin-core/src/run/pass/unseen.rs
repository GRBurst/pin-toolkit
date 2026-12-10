//! Case E, `unseen-include` (V §5.4 step 4a, §5.9; D488–D494): a use whose
//! only failure is an include that was not read is lent the composition the
//! plugin saw (`Failed.as_seen`) as an `Ok` value for the grouping steps
//! (`lend`, before step 3), and gets its failure back unless a pin holds it
//! (`settle`, right after the leak guard).

use std::collections::{BTreeMap, BTreeSet};

use super::GroupPlan;
#[cfg(test)]
use super::steps;
use crate::origin::{Composed, Failed, Part, Project};
use crate::policy::anyway::AnywayCase;
use crate::report::{ReasonClass, Skip};
use crate::run::Ctx;

/// The uses lent their `as_seen` composition, by use index, with the
/// failure they had (D488); its `as_seen` lives in the lent `Ok` until
/// `settle` moves it back (T18f).
#[derive(Debug, Default)]
pub(super) struct Lent {
    uses: BTreeMap<usize, Failed>,
}

impl Lent {
    /// Each lent use with its VD5 reason (D490: `Seen.unseen`).
    pub(super) fn reasons(&self) -> impl Iterator<Item = (usize, &Skip)> {
        self.uses.iter().map(|(&u, f)| (u, &f.reason))
    }
}

/// Lends every use of `project` whose failure carries `as_seen` and whose
/// names case E enables (D488, D489): its value becomes `Ok(as_seen)`. A
/// use that reads no name is lent only under the blanket key (D615).
pub(super) fn lend<T>(ctx: &Ctx, project: &mut Project<T>) -> Lent {
    let mut lent = Lent::default();
    if project.exceeded.is_some() {
        return lent;
    }
    for u in 0..project.uses.len() {
        let Err(f) = &project.uses[u].value else {
            continue;
        };
        let Some(c) = &f.as_seen else { continue };
        let case = AnywayCase::UnseenInclude;
        let read = names(project, c);
        let enabled = |n: &String| ctx.policy().anyway(case, n);
        if !read.iter().all(enabled) || (read.is_empty() && !ctx.policy().anyway_all(case)) {
            continue;
        }
        // T18f: the composition moves into `Ok`; `settle` moves it back.
        let value = &mut project.uses[u].value;
        if let Err(f) = value
            && let Some(c) = f.as_seen.take()
            && let Err(failed) = std::mem::replace(value, Ok(c))
        {
            lent.uses.insert(u, failed);
        }
    }
    lent
}

/// Row of a definition group that holds a lent use but still has a
/// representative: case E's outcome always makes a row, so it cannot occur.
const NO_GROUP: &str = "internal: case E use without its group";

/// Gives every lent use that no pin holds its failure back (D492–D494).
/// A lent use stays `Ok` iff a site group holds it (dissolved, pinned at
/// its site; the guard has run) or its group has no definition and a
/// representative (an ordinary use-site group, D492: the held pin is
/// maintained as a use-site literal). A site group's `names` gain the
/// names its lent uses read; so does an ordinary group's, which has no
/// `anyway` (it is routed as an ordinary group, not as a site group) and
/// is marked `unseen` (its row says case E).
/// The uses that stay lent (step 7 compares them by `as_seen`, D614).
pub(super) fn settle<T>(
    project: &mut Project<T>,
    groups: &mut [GroupPlan],
    lent: Lent,
) -> BTreeSet<usize> {
    let mut keep = BTreeSet::new();
    for g in groups.iter_mut() {
        let mine: Vec<usize> = (g.group.uses.iter().copied())
            .filter(|u| lent.uses.contains_key(u))
            .collect();
        if mine.is_empty() {
            continue;
        }
        let holds = match (!g.anyway.is_empty(), g.group.def.is_some()) {
            (true, _) => true,
            (false, true) => {
                // S2: only a site group looks a definition's lent use up.
                if g.rep.is_some() && !g.dissolved {
                    (g.rep, g.row) = (None, Some(Skip::new(ReasonClass::Error, NO_GROUP)));
                }
                false
            }
            (false, false) => g.rep.is_some(),
        };
        if !holds {
            continue;
        }
        g.unseen = g.anyway.is_empty();
        for &u in &mine {
            let read = project.uses[u].value.as_ref().ok();
            g.names
                .extend(read.map(|c| names(project, c)).into_iter().flatten());
        }
        g.names.sort();
        g.names.dedup();
        keep.extend(mine);
    }
    for (u, mut failed) in lent.uses {
        if !keep.contains(&u) {
            if let Ok(c) = &mut project.uses[u].value {
                failed.as_seen = Some(std::mem::take(c));
            }
            project.uses[u].value = Err(failed);
        }
    }
    keep
}

/// The names of every variable `c` reads, at any depth (D489): each
/// `Var` definition and each `Computed` name but the join's `@`. A
/// definition's parts are walked once per call (memo by `DefId`: one
/// composition, one scope), so a shared tree costs its distinct nodes.
pub(super) fn names<T>(project: &Project<T>, c: &Composed) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut walked = BTreeSet::new();
    let mut todo: Vec<&Part> = c.parts.iter().collect();
    while let Some(part) = todo.pop() {
        #[cfg(test)]
        steps::tick();
        match part {
            Part::Literal { .. } => {}
            Part::Var { def, parts } => {
                if let Some(d) = project.defs.get(def.0 as usize) {
                    out.insert(d.name.clone());
                }
                if walked.insert(*def) {
                    todo.extend(parts);
                }
            }
            Part::Computed { name, .. } => {
                if name != "@" {
                    out.insert(name.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::fake::{FakeTarget, Model, computed, var};
    use super::*;
    use crate::files::MemFiles;
    use crate::origin::Class;
    use crate::origin::{Exceeded, Part};
    use crate::policy::anyway::{AnywayCase, AnywaySettings};
    use crate::policy::{BaseSettings, Policy, Style, Trust};
    use crate::report::ReasonClass;
    use crate::run::{ResolverEnv, UpdatePolicy};
    use crate::share::Group;

    const CI: &str = "variables:\n  REG: registry.example.com/x\n  TAG: \"1.0\"\n  T2: \"2.0\"\n\
                      app:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$T2\n\
                      lib:\n  image: $T2/lib:$TAG\n";

    /// A context with case E as `(key, -match)`, the other keys off.
    fn ctx(all: bool, re: &str) -> Ctx {
        let mut spec = [(false, ""); 5];
        spec[AnywayCase::UnseenInclude as usize] = (all, re);
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        let anyway = AnywaySettings::new(spec).expect("valid settings");
        let policy = Policy::new(base, Vec::new(), Arc::new(Trust::default())).with_anyway(anyway);
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_policy(policy)
    }

    fn why() -> Skip {
        Skip::new(ReasonClass::Follow, "include x is not read")
    }

    /// The model of [`CI`]: uses 0 `$REG/app:$TAG`, 1 `$REG/tool:$T2`,
    /// 2 `$T2/lib:$TAG`, each an unseen use reading its variables.
    fn model(files: &MemFiles) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def = |m: &mut Model<'_>, name: &str, token: &str| {
            let at = m.site("ci.yml", token);
            let lit = m.lit(&at);
            let d = m.def(name, at, "global");
            var(d, vec![lit])
        };
        let reg = def(&mut m, "REG", "registry.example.com/x");
        let tag = def(&mut m, "TAG", "\"1.0\"");
        let t2 = def(&mut m, "T2", "\"2.0\"");
        for (token, parts) in [
            ("$REG/app:$TAG", vec![reg.clone(), tag.clone()]),
            ("$REG/tool:$T2", vec![reg, t2.clone()]),
            ("$T2/lib:$TAG", vec![t2, tag]),
        ] {
            let at = m.site("ci.yml", token);
            m.use_unseen("image", at, "job", why(), parts);
        }
        m.build()
    }

    fn lent_uses(l: &Lent) -> Vec<usize> {
        l.reasons().map(|(u, _)| u).collect()
    }

    /// D489: a use is lent only when every name it reads is enabled; the
    /// tail's name alone is not enough (the outline's plant).
    #[test]
    fn lend_needs_every_name() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let lent = lend(&ctx(false, "REG|TAG"), &mut p);
        assert_eq!(
            lent_uses(&lent),
            [0],
            "only `$REG/app:$TAG` reads REG and TAG alone"
        );
        assert!(p.uses[0].value.is_ok());
        for u in [1, 2] {
            assert!(
                p.uses[u].value.is_err(),
                "use {u} reads T2, which is not enabled"
            );
        }
        let mut p = model(&files);
        let lent = lend(&ctx(false, "TAG"), &mut p);
        assert!(lent_uses(&lent).is_empty(), "`$T2/lib:$TAG` reads T2 too");
        assert!(p.uses.iter().all(|u| u.value.is_err()));
    }

    /// D615 (checkpoint M2): a use that reads no name (a literal-only
    /// `image: reg/x:1.0` behind an unread include) is lent only under the
    /// blanket key (`unseen-include = true`); a regex enables no name of
    /// it, so it keeps its failure.
    #[test]
    fn lend_literal_only() {
        let files = MemFiles::new().run("ci.yml", "lit:\n  image: reg.example.com/x:1.0\n");
        let literal = |files: &MemFiles| {
            let mut m = Model::over(files);
            let at = m.site("ci.yml", "reg.example.com/x:1.0");
            let parts = vec![m.lit(&at)];
            m.use_unseen("image", at, "lit", why(), parts);
            m.build()
        };
        let mut p = literal(&files);
        let lent = lend(&ctx(false, ".*"), &mut p);
        assert!(lent_uses(&lent).is_empty(), "a regex enables no name of it");
        assert!(p.uses[0].value.is_err());
        let mut p = literal(&files);
        let lent = lend(&ctx(true, ""), &mut p);
        assert_eq!(lent_uses(&lent), [0], "the blanket key lends it");
        assert!(p.uses[0].value.is_ok());
    }

    /// D488: a lent use is `Ok` with its `as_seen` composition, and the
    /// lent map keeps its failure for `settle`. T18f: the composition is
    /// moved, not copied: the kept failure has no `as_seen` until `settle`
    /// gives it back (`settle_restores_undissolved`).
    #[test]
    fn lend_gives_the_composition_and_keeps_the_failure() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let before = p.uses[0].value.clone().unwrap_err();
        let lent = lend(&ctx(true, ""), &mut p);
        assert_eq!(lent_uses(&lent), [0, 1, 2]);
        assert_eq!(p.uses[0].value.as_ref().ok(), before.as_seen.as_ref());
        let moved = Failed {
            as_seen: None,
            ..before
        };
        assert_eq!(lent.uses[&0], moved);
    }

    /// Opt-in: every key off lends nothing.
    #[test]
    fn lend_off_lends_nothing() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let before = p.uses.clone();
        let lent = lend(&ctx(false, ""), &mut p);
        assert!(lent.reasons().next().is_none());
        assert_eq!(p.uses, before);
    }

    /// An exceeded model lends nothing, even with `as_seen` on a use.
    #[test]
    fn lend_skips_exceeded_model() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        p.exceeded = Some(Exceeded::Budget);
        let lent = lend(&ctx(true, ""), &mut p);
        assert!(lent.reasons().next().is_none());
        assert!(p.uses.iter().all(|u| u.value.is_err()));
    }

    /// D489: every `Var` def at any depth and every `Computed` name, but
    /// not the join's `@`.
    #[test]
    fn names_collects_vars_and_computed() {
        let files = MemFiles::new().run("ci.yml", CI);
        let p = model(&files);
        let c = Composed {
            parts: vec![
                var(p.defs[0].id, vec![var(p.defs[1].id, Vec::new())]),
                computed("CI_X", "v"),
                computed("@", "@"),
            ],
        };
        let want: BTreeSet<String> = ["REG", "TAG", "CI_X"].map(String::from).into();
        assert_eq!(names(&p, &c), want);
    }

    /// §K R3 (L3): 17 doubling definitions compose 2^16 leaves; the walk
    /// visits each definition's parts once (memo), so it ticks O(17).
    #[test]
    fn lend_names_memo_bounded() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let at = p.defs[0].at.clone();
        let mut part = Part::Literal {
            at: at.clone(),
            range: 0..0,
            text: String::new(),
        };
        let base = p.defs.len() as u32;
        for i in 0..17u32 {
            let id = crate::origin::DefId(base + i);
            p.defs.push(crate::origin::Definition {
                id,
                name: format!("D{i}"),
                at: at.clone(),
                scope: "global".to_string(),
                frozen: None,
            });
            part = Part::Var {
                def: id,
                parts: vec![part.clone(), part],
            };
        }
        let c = Composed { parts: vec![part] };
        steps::budget(17 * 4);
        let found = names(&p, &c);
        steps::budget(usize::MAX);
        assert_eq!(found.len(), 17);
        assert!(found.contains("D0") && found.contains("D16"));
    }

    fn group_of(
        p: &Project<FakeTarget>,
        def: Option<usize>,
        uses: &[usize],
        rep: Option<usize>,
        anyway: &[AnywayCase],
    ) -> GroupPlan {
        let site = p.uses[uses[0]].at.clone();
        let def = def.map(|d| p.defs[d].id);
        let group = Group {
            site,
            def,
            class: Class::Literal,
            uses: uses.to_vec(),
            mark: None,
        };
        GroupPlan {
            rep,
            anyway: anyway.to_vec(),
            ..GroupPlan::new(group)
        }
    }

    const E: AnywayCase = AnywayCase::UnseenInclude;

    /// Every use lent, plus the failures they had.
    fn lent_all(files: &MemFiles) -> (Project<FakeTarget>, Lent, Vec<Failed>) {
        let mut p = model(files);
        let before = p
            .uses
            .iter()
            .map(|u| u.value.clone().unwrap_err())
            .collect();
        let lent = lend(&ctx(true, ""), &mut p);
        assert!(p.uses.iter().all(|u| u.value.is_ok()));
        (p, lent, before)
    }

    /// D488: a lent use no group holds gets its failure back: an
    /// undissolved definition group (its E outcome made it a row), or no
    /// group at all.
    #[test]
    fn settle_restores_undissolved() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (mut p, lent, before) = lent_all(&files);
        let mut g = vec![group_of(&p, Some(1), &[0], None, &[])];
        g[0].row = Some(why());
        settle(&mut p, &mut g, lent);
        for (u, f) in before.iter().enumerate() {
            assert_eq!(p.uses[u].value.as_ref().unwrap_err(), f, "use {u}");
        }
    }

    /// D492: a site group holds the lent uses at its site; its dissolved
    /// definition group does not.
    #[test]
    fn settle_keeps_site_group_uses() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (mut p, lent, before) = lent_all(&files);
        let mut dissolved = group_of(&p, Some(1), &[0], None, &[]);
        dissolved.dissolved = true;
        let mut g = vec![dissolved, group_of(&p, None, &[0], Some(0), &[E])];
        settle(&mut p, &mut g, lent);
        assert!(p.uses[0].value.is_ok());
        assert_eq!(p.uses[1].value.as_ref().unwrap_err(), &before[1]);
        assert_eq!(p.uses[2].value.as_ref().unwrap_err(), &before[2]);
    }

    /// D492 (R6-2): a group without a definition and with a representative
    /// (an ordinary use-site group) keeps its lent use and notes the names
    /// the use read, not as a site group (no `anyway`); without a
    /// representative (the guard refused it) the use is restored (S12).
    #[test]
    fn settle_keeps_use_site_group() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (mut p, lent, before) = lent_all(&files);
        let mut g = vec![
            group_of(&p, None, &[1], Some(1), &[]),
            group_of(&p, None, &[2], None, &[]),
        ];
        settle(&mut p, &mut g, lent);
        assert!(p.uses[1].value.is_ok());
        assert_eq!(g[0].names, ["REG", "T2"]);
        assert!(g[0].anyway.is_empty());
        assert!(g[0].unseen, "T17d: marked an ordinary case E group");
        assert_eq!(p.uses[2].value.as_ref().unwrap_err(), &before[2]);
        assert!(g[1].names.is_empty());
        assert!(!g[1].unseen);
    }

    /// D493: a site group's names gain the names its lent uses read.
    #[test]
    fn site_group_names_include_e_names() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (mut p, lent, _) = lent_all(&files);
        let mut site = group_of(&p, None, &[0], Some(0), &[AnywayCase::OtherReaders, E]);
        site.names = vec!["TAG".to_string(), "ZED".to_string()];
        let mut g = vec![site];
        settle(&mut p, &mut g, lent);
        assert_eq!(g[0].names, ["REG", "TAG", "ZED"]);
        assert!(!g[0].unseen, "a site group is routed as one");
    }

    /// S2: a definition group that holds a lent use and still has a
    /// representative cannot occur (E's outcome makes a row); if it does
    /// it is unresolved with an internal row, never looked up, and the use
    /// is restored.
    #[test]
    fn guard_settle_no_rep_for_case_e_definition_group() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (mut p, lent, before) = lent_all(&files);
        let mut g = vec![group_of(&p, Some(1), &[0], Some(0), &[])];
        settle(&mut p, &mut g, lent);
        assert_eq!(g[0].rep, None);
        let row = g[0].row.as_ref().expect("a row");
        assert_eq!(row.class, ReasonClass::Error);
        assert_eq!(row.text, "internal: case E use without its group");
        assert_eq!(p.uses[0].value.as_ref().unwrap_err(), &before[0]);
    }

    /// F.3: with nothing lent, settle changes nothing.
    #[test]
    fn settle_without_lent_is_identity() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let (uses, groups) = (p.uses.clone(), vec![group_of(&p, None, &[0], Some(0), &[])]);
        let mut g = groups.clone();
        settle(&mut p, &mut g, Lent::default());
        assert_eq!((p.uses, g), (uses, groups));
    }
}

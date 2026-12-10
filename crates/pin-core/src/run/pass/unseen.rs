//! Case E, `unseen-include` (V §5.4 step 4a, §5.9; D488–D494): a use whose
//! only failure is an include that was not read is lent the composition the
//! plugin saw (`Failed.as_seen`) as an `Ok` value for the grouping steps
//! (`lend`, before step 3), and gets its failure back unless a pin holds it
//! (`settle`, right after the leak guard). Scaffold (T3): `settle` changes
//! nothing until T11.

use std::collections::{BTreeMap, BTreeSet};

use super::GroupPlan;
#[cfg(test)]
use super::steps;
use crate::origin::{Composed, Failed, Part, Project};
use crate::policy::anyway::AnywayCase;
use crate::report::Skip;
use crate::run::Ctx;

/// The uses lent their `as_seen` composition, by use index, with the
/// failure they had (D488).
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
/// names case E enables (D488, D489): its value becomes `Ok(as_seen)`.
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
        let enabled = |n: &String| ctx.policy().anyway(AnywayCase::UnseenInclude, n);
        if !names(project, c).iter().all(enabled) {
            continue;
        }
        let lend = Ok(c.clone());
        if let Err(failed) = std::mem::replace(&mut project.uses[u].value, lend) {
            lent.uses.insert(u, failed);
        }
    }
    lent
}

/// Gives every lent use that no pin holds its failure back (D492–D494).
/// Stub: nothing.
pub(super) fn settle<T>(_project: &mut Project<T>, _groups: &mut [GroupPlan], _lent: Lent) {}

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
    use crate::origin::{Exceeded, Part};
    use crate::policy::anyway::{AnywayCase, AnywaySettings};
    use crate::policy::{BaseSettings, Policy, Style, Trust};
    use crate::report::ReasonClass;
    use crate::run::{ResolverEnv, UpdatePolicy};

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

    /// D488: a lent use is `Ok` with its `as_seen` composition, and the
    /// lent map keeps its failure for `settle`.
    #[test]
    fn lend_gives_the_composition_and_keeps_the_failure() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut p = model(&files);
        let before = p.uses[0].value.clone().unwrap_err();
        let lent = lend(&ctx(true, ""), &mut p);
        assert_eq!(lent_uses(&lent), [0, 1, 2]);
        assert_eq!(p.uses[0].value.as_ref().ok(), before.as_seen.as_ref());
        assert_eq!(lent.uses[&0], before);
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
}

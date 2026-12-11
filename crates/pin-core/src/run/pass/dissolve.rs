//! Step 4a of the pass (V §5.4 step 4a, §5.9; D413–D416): groups whose
//! every outcome is a resolve-anyway case enabled for their variable are
//! dissolved into site groups, one per use site, checked as literal
//! groups. Lane C (T6–T10).

use std::collections::{BTreeMap, BTreeSet};

use crate::origin::{Class, FileId, Project, Site};
use crate::plugin::{Plugin, ProjectFiles};
use crate::policy::Where;
use crate::policy::anyway::AnywayCase;
use crate::report::Skip;
use crate::run::Ctx;
use crate::share::{self, Group, TEXT_MAX, clip};

#[cfg(test)]
use super::steps;
use super::{GroupPlan, UseState, decide};

/// Step 4a (§F.2): `groups` with the dissolved ones flagged (no row, no
/// rep: C2) and one site group per formed site appended in site order,
/// pinned anyway for its dissolved groups' cases (C1, C3). Unchanged when
/// no group dissolves (every key off: the opt-in). Async: a site group's
/// literal decisions come from `Ctx::decide_at` (C7).
pub(crate) async fn step4a<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    states: &[UseState],
    parsed: &[Option<P::Parsed>],
    mut groups: Vec<GroupPlan>,
    files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    for gp in &mut groups {
        if let Some(why) = first_not_enabled(ctx, project, gp) {
            gp.row = Some(why);
        }
    }
    let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
    let can = |gp: &GroupPlan| dissolvable(p, ctx, project, gp, parsed, &in_run);
    let mut dissolved: Vec<bool> = groups.iter().map(can).collect();
    if !dissolved.contains(&true) {
        return groups;
    }
    let (drafts, cleared) = sites(project, &groups, &mut dissolved, &in_run);
    for (g, (at, def)) in cleared {
        // D495 (N3): the row names the site that stopped the group, with
        // the step-4 row's class (its status is rows.rs `fate`'s).
        let class = groups[g].row.as_ref().map(|r| r.class);
        let first = groups[g].outcomes.first().map(|o| o.skip().class);
        let Some(class) = class.or(first) else {
            continue;
        };
        let label = files.file(at.file).map_or("", |f| f.display.as_str());
        let place = format!("{}:{}", clip(label, TEXT_MAX), at.line + 1);
        let text = match def {
            true => format!("resolved anyway needs {place} to hold no definition's value"),
            false => format!("resolved anyway needs every use at {place} to be resolved anyway"),
        };
        groups[g].row = Some(Skip::new(class, text));
    }
    for (gp, _) in groups.iter_mut().zip(&dissolved).filter(|(_, d)| **d) {
        (gp.dissolved, gp.row, gp.rep) = (true, None, None);
    }
    let plans = site_groups(p, ctx, project, states, parsed, &drafts, files).await;
    let site_group = |(draft, gp): (&SiteDraft, GroupPlan)| {
        let of: Vec<&GroupPlan> = draft.groups.iter().map(|&g| &groups[g]).collect();
        let case = |c: &AnywayCase| of.iter().any(|gp| gp.cases.contains(&Some(*c)));
        let defs = of.iter().filter_map(|gp| gp.group.def);
        let names: BTreeSet<_> = defs
            .filter_map(|d| share::def_of(project, d))
            .map(|d| d.name.clone())
            .collect();
        let tag = gp
            .rep
            .and_then(|r| parsed[r].as_ref())
            .and_then(|x| p.pin_tag(x));
        GroupPlan {
            cases: Vec::new(),
            anyway: AnywayCase::ALL.into_iter().filter(case).collect(),
            names: names.into_iter().collect(),
            tag,
            ..gp
        }
    };
    let appended: Vec<GroupPlan> = drafts.iter().zip(plans).map(site_group).collect();
    groups.extend(appended);
    groups
}

/// V §5.4 step 4a (S58, VD64): the reason of the first case of definition
/// group `gp` that is not enabled for its name. `None` (the group keeps its
/// step-4 row) when every outcome is enabled, or when one is not a case
/// (row 81: the row as without the setting). With every key off this is
/// the first outcome, the step-4 row.
fn first_not_enabled<T>(ctx: &Ctx, project: &Project<T>, gp: &GroupPlan) -> Option<Skip> {
    let def = gp.group.def.and_then(|d| share::def_of(project, d))?;
    let cases: Option<Vec<AnywayCase>> = gp.cases.iter().copied().collect();
    let enabled = |c: &AnywayCase| ctx.policy().anyway(*c, &def.name);
    let (outcome, _) = (gp.outcomes.iter().zip(&cases?)).find(|(_, c)| !enabled(c))?;
    Some(outcome.skip().clone())
}

/// D414 (V §5.4 step 4a, §5.9): `gp` is a definition group whose every
/// outcome is a case enabled for its name, every use in a run file (D434,
/// security review 3 L3: a context-file use would get no site, no row and
/// no note, so such a group keeps its step-4 row), and every use composed
/// and pinnable at its own site (`Plugin::pin_tag`: an image without a
/// digest). Never in an exceeded model.
fn dissolvable<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    gp: &GroupPlan,
    parsed: &[Option<P::Parsed>],
    in_run: &dyn Fn(FileId) -> bool,
) -> bool {
    let Some(def) = gp.group.def.and_then(|d| share::def_of(project, d)) else {
        return false;
    };
    let enabled = |c: &Option<AnywayCase>| c.is_some_and(|c| ctx.policy().anyway(c, &def.name));
    let pinnable = |u: usize| {
        let parse = parsed[u].as_ref();
        project.uses[u].value.is_ok() && parse.and_then(|x| p.pin_tag(x)).is_some()
    };
    let uses = &gp.group.uses;
    project.exceeded.is_none()
        && !gp.cases.is_empty()
        && gp.cases.iter().all(enabled)
        && uses.iter().all(|&u| in_run(project.uses[u].at.file))
        && uses.iter().all(|&u| pinnable(u))
}

/// A site whose every use belongs to a dissolved group (D415, §F.4): the
/// use scalar's site, every use of the project there (project order) and
/// the dissolved groups they belong to.
#[derive(Debug, Clone, PartialEq)]
struct SiteDraft {
    site: Site,
    uses: Vec<usize>,
    groups: BTreeSet<usize>,
}

/// A site's key: its file and start.
fn key(at: &Site) -> (FileId, usize) {
    (at.file, at.span.start)
}

/// D415 (V §5.4 step 4a, §F.4): one draft per run-file use site of a
/// dissolved group (site order), formed when every use of the project
/// there is in a dissolved group (so composed and kept: `share::groups`)
/// and no definition has its value there (its readers are not the site's
/// uses, §G.2 F5). A dissolved group with a site that formed none keeps
/// its step-4 row: its flag is cleared, which fails its other sites in
/// turn (a worklist: each site and group once).
fn sites<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    dissolved: &mut [bool],
    in_run: &dyn Fn(FileId) -> bool,
) -> (Vec<SiteDraft>, Cleared) {
    let uses = &project.uses;
    let mut at_site: BTreeMap<(FileId, usize), Vec<usize>> = BTreeMap::new();
    for (u, x) in uses.iter().enumerate().filter(|(_, x)| in_run(x.at.file)) {
        #[cfg(test)]
        steps::tick();
        at_site.entry(key(&x.at)).or_default().push(u);
    }
    let mut group_of = vec![None; uses.len()];
    for (g, gp) in groups.iter().enumerate() {
        gp.group.uses.iter().for_each(|&u| group_of[u] = Some(g));
    }
    let def_at: BTreeSet<_> = project.defs.iter().map(|d| key(&d.at)).collect();
    let live = |u: &usize, d: &[bool]| group_of[*u].is_some_and(|g| d[g]);
    let mut failed: BTreeSet<_> = (at_site.iter())
        .filter(|(s, us)| def_at.contains(s) || !us.iter().all(|u| live(u, dissolved)))
        .map(|(s, _)| *s)
        .collect();
    let was = dissolved.to_vec();
    let mut cleared = Cleared::new();
    let mut work: Vec<_> = failed.iter().copied().collect();
    while let Some(s) = work.pop() {
        for g in at_site[&s].iter().filter_map(|&u| group_of[u]) {
            // D495: the first failed site (site order) that reaches `g`.
            if was[g] && cleared.get(&g).is_none_or(|(at, _)| s < key(at)) {
                cleared.insert(g, (uses[at_site[&s][0]].at.clone(), def_at.contains(&s)));
            }
            if std::mem::take(&mut dissolved[g]) {
                for k in groups[g].group.uses.iter().map(|&v| key(&uses[v].at)) {
                    if at_site.contains_key(&k) && failed.insert(k) {
                        work.push(k);
                    }
                }
            }
        }
    }
    let drafts = (at_site.into_iter())
        .filter(|(_, us)| us.iter().all(|u| live(u, dissolved)))
        .map(|(_, us)| SiteDraft {
            site: uses[us[0]].at.clone(),
            groups: us.iter().filter_map(|&u| group_of[u]).collect(),
            uses: us,
        })
        .collect();
    (drafts, cleared)
}

/// D495 (N3): per group the fixpoint cleared, the failed site that stopped
/// it and whether a definition's value is there.
type Cleared = BTreeMap<usize, (Site, bool)>;

/// D416 (V §5.6 rule 6, §5.9; §F.4): the site groups of `drafts`,
/// checked as literal groups. Every use is re-decided in its `literal`
/// cell, update off (VD13: the tag is not in the tail leaf); step 4's
/// check then runs on those decisions (rule 4 across jobs, D378, all-off,
/// styles; the leak guard last). A use off in its step-4 cell stays off
/// (D428). A resolved site group carries its rep's literal decision (C7).
async fn site_groups<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    states: &[UseState],
    parsed: &[Option<P::Parsed>],
    drafts: &[SiteDraft],
    files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    let mut literal = states.to_vec();
    let uses = drafts.iter().flat_map(|d| &d.uses);
    for &u in uses.filter(|&&u| parsed[u].is_some()) {
        #[cfg(test)]
        steps::tick();
        let state = &mut literal[u];
        decide::decide_use(p, ctx, &project.uses[u], Where::Literal, state, files).await;
        if let Some(d) = state.decision.as_mut() {
            d.update.enabled = false;
        }
        // D428: a use step 4 turned off stays off in its site group.
        if let Some(rule) = &states[u].seen.off {
            state.seen.off = Some(rule.clone());
            state.seen.style = None;
        }
    }
    let group = |d: &SiteDraft| Group {
        site: d.site.clone(),
        def: None,
        class: Class::Literal,
        uses: d.uses.clone(),
        mark: None,
    };
    let mut plans = decide::plans(project, &literal, files, drafts.iter().map(group).collect());
    for gp in &mut plans {
        gp.decision = gp.rep.and_then(|r| literal[r].decision.clone());
    }
    plans
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::fake::{FakeModel, FakeParsed, FakeTarget, Model, sel, var};
    use super::*;
    use crate::files::{Followed, MemFiles};
    use crate::follow::External;
    use crate::origin::{Exceeded, Failed, Part, Site};
    use crate::plugin::ProjectEnv;
    use crate::policy::anyway::AnywaySettings;
    use crate::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, What, Where};
    use crate::report::{ReasonClass, Skip};
    use crate::run::{ResolverEnv, UpdatePolicy};

    use AnywayCase::{
        DifferentArtifacts as A, FollowedDefinition as D, OtherReaders as B, OutsideRun as C,
    };

    type Spec = [(bool, &'static str); 5];

    /// Every case key off, no `-match`.
    const OFF: Spec = [(false, ""); 5];

    /// `cases` set to `true`, the rest off.
    fn on(cases: &[AnywayCase]) -> Spec {
        let mut spec = OFF;
        for &c in cases {
            spec[c as usize].0 = true;
        }
        spec
    }

    /// A context deciding with `rules` over a digest base, resolve anyway
    /// as `spec` (T1a's real `AnywaySettings::new`).
    fn ctx_with(rules: Vec<Rule>, spec: Spec) -> Ctx {
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        let anyway = AnywaySettings::new(spec).expect("valid settings");
        let policy = Policy::new(base, rules, Arc::new(Trust::default())).with_anyway(anyway);
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_policy(policy)
    }

    fn ctx(spec: Spec) -> Ctx {
        ctx_with(Vec::new(), spec)
    }

    /// The literal `text` written at the start of `at`'s token.
    fn prefix(at: &Site, text: &str) -> Part {
        Part::Literal {
            at: at.clone(),
            range: 0..text.len(),
            text: text.to_string(),
        }
    }

    /// `TAG` (value `1.0`, defined in `def_file`) read by one `image:
    /// <prefix>$TAG` use per entry of `prefixes`, in `ci.yml` (a run file);
    /// `ctx.yml` and `other.yml` are repository files outside the run.
    fn tag_model(files: &MemFiles, def_file: &str, uses: &[(&str, &str)]) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site(def_file, "1.0");
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at, "global");
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for &(file, pfx) in uses {
            let token = format!("{pfx}$TAG");
            let n = seen.iter().filter(|s| **s == (file, pfx)).count();
            seen.push((file, pfx));
            let at = m.site_nth(file, &token, n);
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        m.build()
    }

    fn corpus(def_file: &str, ci: &str, other: &str) -> MemFiles {
        let vars = "variables:\n  TAG: \"1.0\"\n";
        let ci_text = if def_file == "ci.yml" {
            format!("{vars}{ci}")
        } else {
            ci.to_string()
        };
        let ctx_text = if def_file == "ctx.yml" { vars } else { "" };
        MemFiles::new()
            .run("ci.yml", &ci_text)
            .repo("ctx.yml", ctx_text)
            .repo("other.yml", other)
    }

    struct Decided {
        project: Project<FakeTarget>,
        states: Vec<UseState>,
        groups: Vec<GroupPlan>,
        parsed: Vec<Option<FakeParsed>>,
    }

    /// Steps 3–4 over `project`: states, parses and the checked groups.
    async fn decided(
        fake: &FakeModel,
        ctx: &Ctx,
        project: Project<FakeTarget>,
        files: &dyn ProjectFiles,
    ) -> Decided {
        let env = ProjectEnv::default();
        let (states, parsed) = decide::uses(fake, ctx, &project, &env, &sel(), files).await;
        let groups = decide::check(&project, &states, files);
        Decided {
            project,
            states,
            groups,
            parsed,
        }
    }

    /// `dissolvable` of group `g` of `project` under `spec`.
    async fn dissolves(
        project: Project<FakeTarget>,
        files: &MemFiles,
        spec: Spec,
        g: usize,
    ) -> bool {
        let fake = FakeModel::new(vec![project.clone()]);
        let ctx = ctx(spec);
        let d = decided(&fake, &ctx, project, files).await;
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        dissolvable(&fake, &ctx, &d.project, &d.groups[g], &d.parsed, &in_run)
    }

    /// S25: `TAG` outside the run read by two artifacts (cases A and C).
    fn s25() -> (MemFiles, Project<FakeTarget>) {
        let ci = "a:\n  image: reg/app:$TAG\nb:\n  image: reg/worker:$TAG\n";
        let files = corpus("ctx.yml", ci, "");
        let p = tag_model(
            &files,
            "ctx.yml",
            &[("ci.yml", "reg/app:"), ("ci.yml", "reg/worker:")],
        );
        (files, p)
    }

    /// S55: `TAG` in the run read by two artifacts (case A).
    fn s55() -> (MemFiles, Project<FakeTarget>) {
        let ci = "a:\n  image: reg/api:$TAG\nb:\n  image: reg/worker:$TAG\n";
        let files = corpus("ci.yml", ci, "");
        let p = tag_model(
            &files,
            "ci.yml",
            &[("ci.yml", "reg/api:"), ("ci.yml", "reg/worker:")],
        );
        (files, p)
    }

    /// D414 (S25 shape, S58/S25 plant): every outcome must be an enabled
    /// case; one enabled case of two is not enough.
    #[tokio::test]
    async fn dissolve_needs_every_outcome_enabled() {
        let (files, p) = s25();
        assert!(!dissolves(p.clone(), &files, on(&[A]), 0).await);
        assert!(!dissolves(p.clone(), &files, on(&[C]), 0).await);
        assert!(dissolves(p, &files, on(&[A, C]), 0).await);
    }

    /// D491, D612 (S58, VD64): `TAG` is defined in a followed file and read
    /// by two artifacts. With A on and D off the group's row is the first
    /// outcome that is not enabled: the followed-definition skip (row 45b),
    /// not the conflict; with A and D on it dissolves.
    #[tokio::test]
    async fn case_d_off_a_on_row_is_followed_skip() {
        let ci = "a:\n  image: reg/api:$TAG\nb:\n  image: reg/worker:$TAG\n";
        let vars = "variables:\n  TAG: \"1.0\"\n";
        let base = MemFiles::new().run("ci.yml", ci);
        let mut files = Followed::new(&base);
        let at = External::Project {
            host: "gitlab.example.com".into(),
            project: "teama/ci-lib".into(),
            git_ref: None,
            file: "vars.yml".into(),
        };
        let id = files.insert(at, false, "teama/ci-lib:vars.yml", Ok(vars.into()));
        let mut m = Model::over(&files);
        let start = vars.find("\"1.0\"").unwrap();
        let def_at = Site::new(id, vars, 1, start..start + 5, "1.0", true);
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at, "global");
        for pfx in ["reg/api:", "reg/worker:"] {
            let at = m.site("ci.yml", &format!("{pfx}$TAG"));
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        let p = m.build();
        let fake = FakeModel::new(vec![p.clone()]);
        let run = |spec: Spec| {
            let (fake, p, files) = (&fake, p.clone(), &files);
            async move {
                let ctx = ctx(spec);
                let d = decided(fake, &ctx, p, files).await;
                let groups = d.groups.clone();
                let out = step4a(fake, &ctx, &d.project, &d.states, &d.parsed, groups, files).await;
                (d.groups[0].outcomes.clone(), out)
            }
        };
        let (outcomes, out) = run(on(&[A])).await;
        let kinds: Vec<_> = outcomes.iter().map(|o| o.skip().text.clone()).collect();
        assert_eq!(kinds.len(), 2, "{kinds:?}");
        let row = out[0].row.as_ref().expect("a row");
        assert_eq!(
            row,
            outcomes[1].skip(),
            "the followed skip, not the conflict"
        );
        assert!(
            row.text.contains("an external include (read only)"),
            "{}",
            row.text
        );
        assert!(!out[0].dissolved);
        let (_, out) = run(on(&[A, D])).await;
        assert!(out[0].dissolved, "A and D on: dissolved");
    }

    /// PT-C21: a `-match` regex enables a name only when it matches the
    /// whole name (`SVC` does not enable `SVC_VERSION`).
    #[tokio::test]
    async fn dissolve_match_is_whole_name() {
        let ci = "a:\n  image: reg/api:$SVC_VERSION\nb:\n  image: reg/worker:$SVC_VERSION\n";
        let text = format!("variables:\n  SVC_VERSION: \"1.0\"\n{ci}");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "1.0");
        let lit = m.lit(&def_at);
        let d = m.def("SVC_VERSION", def_at, "global");
        for pfx in ["reg/api:", "reg/worker:"] {
            let at = m.site("ci.yml", &format!("{pfx}$SVC_VERSION"));
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        let p = m.build();
        let mut spec = OFF;
        spec[A as usize].1 = "SVC";
        assert!(!dissolves(p.clone(), &files, spec, 0).await);
        spec[A as usize].1 = "SVC_.*";
        assert!(dissolves(p, &files, spec, 0).await);
    }

    /// V §5.9 (row 81): outcomes no case covers never dissolve, even with
    /// every key on: a mark, all-off, a group without a definition (rule
    /// 4's groups) and a group without outcome.
    #[tokio::test]
    async fn dissolve_refuses_not_cases() {
        let all = on(&[A, B, C]);
        let (files, mut p) = s55();
        p.defs[0].frozen = Some(Skip::new(ReasonClass::Frozen, "frozen"));
        assert!(!dissolves(p, &files, all, 0).await, "mark");
        let ci = "a:\n  image: reg/api:$TAG\n";
        let files = files_ci(ci);
        let p = tag_model(&files, "ci.yml", &[("ci.yml", "reg/api:")]);
        assert!(!dissolves(p, &files, all, 0).await, "no outcome");
        let (files, p) = s55();
        let fake = FakeModel::new(vec![p.clone()]);
        let ctx = ctx(all);
        let mut d = decided(&fake, &ctx, p, &files).await;
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        let off = Skip::new(ReasonClass::Off, "pinning off by pin.rules[0] in repo");
        d.groups[0].outcomes = vec![crate::share::Outcome::Off(off)];
        d.groups[0].cases = vec![None];
        let gp = &d.groups[0];
        assert!(
            !dissolvable(&fake, &ctx, &d.project, gp, &d.parsed, &in_run),
            "all off"
        );
        let mut literal = d.groups[0].clone();
        literal.group.def = None;
        literal.cases = vec![Some(A)];
        let gp = &literal;
        assert!(
            !dissolvable(&fake, &ctx, &d.project, gp, &d.parsed, &in_run),
            "no definition"
        );
    }

    fn files_ci(ci: &str) -> MemFiles {
        corpus("ci.yml", ci, "")
    }

    /// D414: a use that holds a digest (`pin_tag` is `None`) or a group
    /// with no use in a run file does not dissolve.
    #[tokio::test]
    async fn dissolve_refuses_digest_or_no_run_use() {
        let all = on(&[A, B, C]);
        // S61 (d): the definition's value holds the digest.
        let ci = "variables:\n  TAG: 1.0@sha256:00\na:\n  image: reg/api:$TAG\nb:\n  image: reg/worker:$TAG\n";
        let files = MemFiles::new().run("ci.yml", ci);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "1.0@sha256:00");
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at, "global");
        for pfx in ["reg/api:", "reg/worker:"] {
            let at = m.site("ci.yml", &format!("{pfx}$TAG"));
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        let p = m.build();
        assert!(!dissolves(p, &files, all, 0).await, "digest");
        let other = "a:\n  image: reg/api:$TAG\nb:\n  image: reg/worker:$TAG\n";
        let files = corpus("ci.yml", "", other);
        let uses = [("other.yml", "reg/api:"), ("other.yml", "reg/worker:")];
        let p = tag_model(&files, "ci.yml", &uses);
        assert!(!dissolves(p, &files, all, 0).await, "no run use");
    }

    /// D414 (unit only, §G.2 F6): never in an exceeded model.
    #[tokio::test]
    async fn dissolve_never_when_exceeded() {
        let (files, p) = s55();
        assert!(dissolves(p.clone(), &files, on(&[A]), 0).await);
        let mut p = p;
        p.exceeded = Some(Exceeded::Budget);
        assert!(!dissolves(p, &files, on(&[A]), 0).await);
    }

    /// S61 (c), D414, D434: `TAG` (run file `ci.yml`) read by two uses, one
    /// of them only in a followed file. Every case on and both uses
    /// pinnable, the group still does not dissolve (the followed use would
    /// get no site, no row and no note); with both uses in the run file it
    /// does.
    #[tokio::test]
    async fn dissolvable_false_for_use_in_followed_file() {
        let all = on(&[A, B, C]);
        let ci = "variables:\n  TAG: \"1.0\"\na:\n  image: reg/api:$TAG\n";
        let base = MemFiles::new().run("ci.yml", ci);
        let vars = "image: reg/worker:$TAG\n";
        let mut followed = Followed::new(&base);
        let at = External::Project {
            host: "gitlab.example.com".into(),
            project: "teama/ci-lib".into(),
            git_ref: None,
            file: "vars.yml".into(),
        };
        let id = followed.insert(at, false, "teama/ci-lib:vars.yml", Ok(vars.into()));
        let mut m = Model::over(&followed);
        let def_at = m.site("ci.yml", "1.0");
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at, "global");
        let at = m.site("ci.yml", "reg/api:$TAG");
        let parts = vec![prefix(&at, "reg/api:"), var(d, vec![lit.clone()])];
        m.use_ok("image", at, "job a", parts);
        let at = Site::new(id, vars, 0, 7..19, "reg/worker:$TAG", true);
        let parts = vec![prefix(&at, "reg/worker:"), var(d, vec![lit.clone()])];
        m.use_ok("image", at, "job c", parts);
        let p = m.build();
        let fake = FakeModel::new(vec![p.clone()]);
        let ctx = ctx(all);
        let dec = decided(&fake, &ctx, p, &followed).await;
        let in_run = |id| followed.file(id).is_some_and(|f| f.in_run);
        assert!(
            !dissolvable(
                &fake,
                &ctx,
                &dec.project,
                &dec.groups[0],
                &dec.parsed,
                &in_run
            ),
            "a use in a followed file"
        );
        let ci =
            "variables:\n  TAG: \"1.0\"\na:\n  image: reg/api:$TAG\nc:\n  image: reg/worker:$TAG\n";
        let base = MemFiles::new().run("ci.yml", ci);
        let mut m = Model::over(&base);
        let def_at = m.site("ci.yml", "1.0");
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at, "global");
        for (job, pfx) in [("job a", "reg/api:"), ("job c", "reg/worker:")] {
            let at = m.site("ci.yml", &format!("{pfx}$TAG"));
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, job, parts);
        }
        let p = m.build();
        let fake = FakeModel::new(vec![p.clone()]);
        let dec = decided(&fake, &ctx, p, &base).await;
        let in_run = |id| base.file(id).is_some_and(|f| f.in_run);
        assert!(
            dissolvable(
                &fake,
                &ctx,
                &dec.project,
                &dec.groups[0],
                &dec.parsed,
                &in_run
            ),
            "the same uses in the run file"
        );
    }

    /// `sites` over `project` decided with every key off, the groups
    /// flagged as `dissolved`.
    async fn drafts(
        project: Project<FakeTarget>,
        files: &MemFiles,
        dissolved: &mut [bool],
    ) -> Vec<SiteDraft> {
        let fake = FakeModel::new(vec![project.clone()]);
        let d = decided(&fake, &ctx(OFF), project, files).await;
        assert_eq!(d.groups.len(), dissolved.len(), "{:?}", d.groups);
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        sites(&d.project, &d.groups, dissolved, &in_run).0
    }

    /// S61 (e)/(f): `.base` with `image: reg/app:$TAG`, extended by jobs
    /// `a` and `b` (two uses at one site); `TAG` from `ctx.yml`. With
    /// `override_b`, job `b` reads its own `TAG: "2.0"` (f).
    fn s61(override_b: bool) -> (MemFiles, Project<FakeTarget>) {
        let b_vars = if override_b {
            "  variables:\n    TAG: \"2.0\"\n"
        } else {
            ""
        };
        let ci = format!(
            ".base:\n  image: reg/app:$TAG\na:\n  extends: .base\nb:\n  extends: .base\n{b_vars}"
        );
        let files = corpus("ctx.yml", &ci, "");
        let mut m = Model::over(&files);
        let top = m.site("ctx.yml", "1.0");
        let top_lit = m.lit(&top);
        let d = m.def("TAG", top, "global");
        let at = m.site("ci.yml", "reg/app:$TAG");
        let parts = vec![prefix(&at, "reg/app:"), var(d, vec![top_lit])];
        m.use_ok("image", at.clone(), "job a", parts.clone());
        let parts_b = if override_b {
            let b_at = m.site("ci.yml", "2.0");
            let b_lit = m.lit(&b_at);
            let db = m.def("TAG", b_at, "b");
            vec![prefix(&at, "reg/app:"), var(db, vec![b_lit])]
        } else {
            parts
        };
        m.use_ok("image", at, "job b", parts_b);
        let p = m.build();
        (files, p)
    }

    /// S61 (e), row 88: two jobs extending `.base` are one site: one
    /// draft at the template's scalar holding both uses.
    #[tokio::test]
    async fn site_group_per_site_not_per_use() {
        let (files, p) = s61(false);
        let at = p.uses[0].at.clone();
        let mut dissolved = [true];
        let got = drafts(p, &files, &mut dissolved).await;
        let want = SiteDraft {
            site: at,
            uses: vec![0, 1],
            groups: BTreeSet::from([0]),
        };
        assert_eq!(got, vec![want]);
        assert_eq!(dissolved, [true]);
    }

    /// S61 (f) second half: a site forms only when every group with a use
    /// there is dissolved; else both groups keep their step-4 rows.
    #[tokio::test]
    async fn site_group_needs_every_group_dissolved() {
        let (files, p) = s61(true);
        for flags in [[true, false], [false, true]] {
            let mut dissolved = flags;
            let got = drafts(p.clone(), &files, &mut dissolved).await;
            assert_eq!(got, Vec::new(), "{flags:?}");
            assert_eq!(dissolved, [false, false], "{flags:?}");
        }
        let mut dissolved = [true, true];
        let got = drafts(p, &files, &mut dissolved).await;
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].uses.clone(), got[0].groups.clone()),
            (vec![0, 1], BTreeSet::from([0, 1]))
        );
    }

    /// §G.2 F5 (image-paths): a use at `IMG`'s value reads `TAG`; a site
    /// where a definition has its value never forms (that definition's
    /// readers are not the site's uses), and the group keeps its row.
    #[tokio::test]
    async fn site_group_refuses_definition_value_site() {
        let ci = "variables:\n  TAG: \"1.0\"\n  IMG: reg/app:$TAG\n";
        let files = MemFiles::new().run("ci.yml", ci);
        let mut m = Model::over(&files);
        let tag_at = m.site("ci.yml", "1.0");
        let lit = m.lit(&tag_at);
        let tag = m.def("TAG", tag_at, "global");
        let img_at = m.site("ci.yml", "reg/app:$TAG");
        m.def("IMG", img_at.clone(), "global");
        let parts = vec![prefix(&img_at, "reg/app:"), var(tag, vec![lit])];
        m.use_ok("image", img_at, "variables", parts);
        let mut dissolved = [true];
        assert_eq!(drafts(m.build(), &files, &mut dissolved).await, Vec::new());
        assert_eq!(dissolved, [false]);
    }

    /// D415 (§G.2 F4): a site with a failed or dropped use forms no draft;
    /// its dissolved group keeps its row, so its other sites form none
    /// either (their uses are no longer in a dissolved group).
    #[tokio::test]
    async fn dissolved_group_keeps_row_when_a_site_fails() {
        let (files, mut failed) = s25();
        let mut err = failed.uses[1].clone();
        let defs = err.value.as_ref().expect("composed").defs();
        let reason = Skip::new(ReasonClass::Error, "unresolved");
        err.context = "c".into();
        err.value = Err(Failed {
            reason,
            defs,
            as_seen: None,
            refused: None,
        });
        failed.uses.push(err);
        let mut dissolved = [true];
        assert_eq!(drafts(failed, &files, &mut dissolved).await, Vec::new());
        assert_eq!(dissolved, [false]);
        let (files, p) = s61(false);
        let fake = FakeModel::new(vec![p.clone()]);
        let mut d = decided(&fake, &ctx(OFF), p, &files).await;
        d.states[1].seen.dropped = Some("ignored".into());
        d.groups[0].group.uses = vec![0];
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        let mut dissolved = [true];
        let got = sites(&d.project, &d.groups, &mut dissolved, &in_run).0;
        assert_eq!((got, dissolved), (Vec::new(), [false]));
    }

    /// `.base` (`image: reg/app:$TAG`) read by job a with the top `TAG`
    /// (`ctx.yml`) and by job b with its own `TAG: "2.0"`, which b also
    /// reads at `reg/db:$TAG`; with `worker`, job c reads the top `TAG` at
    /// `reg/worker:$TAG`, a site that a failed use (job d) shares.
    fn shared_base(worker: bool) -> (MemFiles, Project<FakeTarget>) {
        let b = "  variables:\n    TAG: \"2.0\"\n  services:\n    - reg/db:$TAG\n";
        let tail = if worker {
            "c:\n  image: reg/worker:$TAG\n"
        } else {
            ""
        };
        let ci = format!(
            ".base:\n  image: reg/app:$TAG\na:\n  extends: .base\nb:\n  extends: .base\n{b}{tail}"
        );
        let files = corpus("ctx.yml", &ci, "");
        let mut m = Model::over(&files);
        let (top_at, b_at) = (m.site("ctx.yml", "1.0"), m.site("ci.yml", "2.0"));
        let (top_lit, b_lit) = (m.lit(&top_at), m.lit(&b_at));
        let top = m.def("TAG", top_at, "global");
        let own = m.def("TAG", b_at, "b");
        let reads = [
            ("reg/app:", "job a", top, &top_lit),
            ("reg/app:", "job b", own, &b_lit),
            ("reg/db:", "job b", own, &b_lit),
            ("reg/worker:", "job c", top, &top_lit),
        ];
        for (pfx, job, d, lit) in reads.into_iter().take(if worker { 4 } else { 3 }) {
            let at = m.site("ci.yml", &format!("{pfx}$TAG"));
            let parts = vec![prefix(&at, pfx), var(d, vec![lit.clone()])];
            m.use_ok("image", at, job, parts);
        }
        if worker {
            let at = m.site("ci.yml", "reg/worker:$TAG");
            let failed = Skip::new(ReasonClass::Error, "unresolved");
            m.use_err("image", at, "job d", failed, &[top]);
        }
        let p = m.build();
        (files, p)
    }

    /// D415 fixpoint: the top `TAG` keeps its row (a failed use shares
    /// its `reg/worker` site), so `.base` (read with both `TAG`s) fails,
    /// so job `b`'s `TAG` keeps its row, so its `reg/db` site forms none.
    #[tokio::test]
    async fn dissolved_group_unforms_its_other_sites() {
        let (files, p) = shared_base(true);
        let mut dissolved = [true, true];
        let got = drafts(p, &files, &mut dissolved).await;
        assert_eq!((got, dissolved), (Vec::new(), [false, false]));
    }

    /// `n` jobs `j<k>` reading `TAG` (in `ctx.yml`) at their own site.
    fn many_sites(n: usize) -> (MemFiles, Project<FakeTarget>) {
        let ci: String = (0..n)
            .map(|k| format!("j{k}:\n  image: reg/app-{k}:$TAG\n"))
            .collect();
        let files = corpus("ctx.yml", &ci, "");
        let pfx: Vec<String> = (0..n).map(|k| format!("reg/app-{k}:")).collect();
        let uses: Vec<(&str, &str)> = pfx.iter().map(|x| ("ci.yml", x.as_str())).collect();
        let p = tag_model(&files, "ctx.yml", &uses);
        (files, p)
    }

    /// Budget (hostile input): `U(S)` comes from one pass over the uses,
    /// one step per use, not a scan of every use per site.
    #[tokio::test]
    async fn site_formation_ticks_once_per_use() {
        let n = 40;
        let (files, p) = many_sites(n);
        let fake = FakeModel::new(vec![p.clone()]);
        let d = decided(&fake, &ctx(OFF), p, &files).await;
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        let mut dissolved = [true];
        steps::budget(n);
        let got = sites(&d.project, &d.groups, &mut dissolved, &in_run).0;
        steps::budget(usize::MAX);
        assert_eq!(got.len(), n);
    }

    /// `pin.rules[<index>] in repo` for the fake plugin's `kind` (every
    /// kind when `None`) in the `where_` cell (every cell when `None`).
    fn rule(index: u16, kind: Option<&str>, where_: Option<Where>, set: Settings) -> Rule {
        let what = What {
            plugin: "fake".into(),
            kind: kind.map(str::to_string),
        };
        Rule {
            what: Some(what),
            where_,
            whose: None,
            set,
            key: (0, 0, 0, index),
            label: format!("pin.rules[{index}] in repo"),
        }
    }

    /// Steps 3–4a over `project`: every group flagged dissolved, the site
    /// groups of the drafts that form.
    async fn site_plans(
        fake: &FakeModel,
        ctx: &Ctx,
        project: Project<FakeTarget>,
        files: &MemFiles,
    ) -> (Decided, Vec<GroupPlan>) {
        let d = decided(fake, ctx, project, files).await;
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        let mut dissolved = vec![true; d.groups.len()];
        let drafts = sites(&d.project, &d.groups, &mut dissolved, &in_run).0;
        let (p, states, parsed) = (&d.project, &d.states, &d.parsed);
        let plans = site_groups(fake, ctx, p, states, parsed, &drafts, files).await;
        (d, plans)
    }

    const RULE4: &str =
        "resolves to different artifacts per job: reg/app:1.0 (job a), reg/app:2.0 (job b)";

    /// S61 (f): `.base` read with the top `TAG` by job a and with b's own
    /// `TAG` by job b: rule 4 runs across jobs on the literal site group.
    #[tokio::test]
    async fn site_group_rule4_across_jobs() {
        let (files, p) = s61(true);
        let at = p.uses[0].at.clone();
        let fake = FakeModel::new(vec![p.clone()]);
        let (_, plans) = site_plans(&fake, &ctx(OFF), p, &files).await;
        assert_eq!(plans.len(), 1);
        let gp = &plans[0];
        let group = &gp.group;
        assert_eq!(
            (&group.site, group.def, group.class),
            (&at, None, Class::Literal)
        );
        assert_eq!(group.uses, vec![0, 1]);
        assert_eq!(gp.row, Some(Skip::new(ReasonClass::Shared, RULE4)));
        assert_eq!((gp.rep, &gp.decision), (None, &None));
    }

    /// V §5.6 rule 6: a site group is decided in the `literal` cell; a
    /// rule turning that cell off gives the off row, no representative.
    #[tokio::test]
    async fn site_group_off_by_literal_rule() {
        let (files, p) = s61(false);
        let off = Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        };
        let ctx = ctx_with(vec![rule(0, None, Some(Where::Literal), off)], OFF);
        let fake = FakeModel::new(vec![p.clone()]);
        let (d, plans) = site_plans(&fake, &ctx, p, &files).await;
        assert!(
            d.states.iter().all(|s| s.seen.off.is_none()),
            "variable cell on"
        );
        let off = Skip::new(ReasonClass::Off, "pinning off by pin.rules[0] in repo");
        assert_eq!((plans[0].row.clone(), plans[0].rep), (Some(off), None));
    }

    /// C7, VD13 (plan review H2): a resolved site group carries its rep's
    /// decision in the `literal` cell, update off, which step 5 resolves
    /// with instead of the variable-class decision (update on).
    #[tokio::test]
    async fn site_group_decision_update_off() {
        let (files, p) = s61(false);
        let set = Settings {
            style: Some(Style::Digest),
            update: Some(true),
            ..Settings::NONE
        };
        let rules = vec![
            rule(0, None, None, set),
            rule(1, None, Some(Where::Literal), set),
        ];
        let ctx = ctx_with(rules, OFF);
        let fake = FakeModel::new(vec![p.clone()]);
        let (d, plans) = site_plans(&fake, &ctx, p, &files).await;
        let variable = d.states[0].decision.as_ref().expect("decided");
        assert_eq!(
            (variable.rule.as_str(), variable.update.enabled),
            ("pin.rules[0] in repo", true)
        );
        assert_eq!((plans[0].row.clone(), plans[0].rep), (None, Some(0)));
        let literal = plans[0].decision.as_ref().expect("site group decision");
        let got = (literal.rule.as_str(), literal.update.enabled, literal.style);
        assert_eq!(got, ("pin.rules[1] in repo", false, Style::Digest));
    }

    /// D378 on the site group: the scalar is also read as a service, which
    /// the `literal` cell turns off: blocked, the reader named.
    #[tokio::test]
    async fn site_group_blocked_by_reader_at_site() {
        let (files, mut p) = s61(false);
        p.uses[1].kind = "services";
        let off = Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        };
        let rules = vec![rule(0, Some("services"), Some(Where::Literal), off)];
        let ctx = ctx_with(rules, OFF);
        let fake = FakeModel::new(vec![p.clone()]);
        let (_, plans) = site_plans(&fake, &ctx, p, &files).await;
        let text = "the reference is also used in job b (pinning off by pin.rules[0] in repo)";
        let want = Skip::new(ReasonClass::Shared, text);
        assert_eq!((plans[0].row.clone(), plans[0].rep), (Some(want), None));
    }

    /// T26b (checkpoint 3 M1, P5; D428): a use step 4 turned off (here by a
    /// `where = "variable-part"` rule the `literal` cell does not match)
    /// stays off in its site group: the all-off row, or the reader named.
    #[tokio::test]
    async fn site_group_keeps_step4_off() {
        let off = Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        };
        let shared = "the reference is also used in job b (pinning off by pin.rules[0] in repo)";
        for (kind, want) in [
            (
                None,
                Skip::new(ReasonClass::Off, "pinning off by pin.rules[0] in repo"),
            ),
            (Some("services"), Skip::new(ReasonClass::Shared, shared)),
        ] {
            let (files, mut p) = s61(false);
            p.uses[1].kind = "services";
            let rules = vec![rule(0, kind, Some(Where::VariablePart), off)];
            let ctx = ctx_with(rules, OFF);
            let fake = FakeModel::new(vec![p.clone()]);
            let (d, plans) = site_plans(&fake, &ctx, p, &files).await;
            assert!(d.states[1].seen.off.is_some(), "{kind:?}: off at step 4");
            let got = (plans[0].row.clone(), plans[0].rep);
            assert_eq!(got, (Some(want), None), "{kind:?}");
        }
    }

    /// V §5.6: the leak guard comes last: the rep's parse refusal is the
    /// row only when no outcome is.
    #[tokio::test]
    async fn site_group_leak_guard_last() {
        let refused = Skip::new(ReasonClass::Error, "refused");
        for (f, want) in [
            (false, refused.clone()),
            (true, Skip::new(ReasonClass::Shared, RULE4)),
        ] {
            let (files, p) = s61(f);
            let fake = FakeModel::new(vec![p.clone()]).parse_err(0, refused.clone());
            let (_, plans) = site_plans(&fake, &ctx(OFF), p, &files).await;
            assert_eq!(
                (plans[0].row.clone(), plans[0].rep),
                (Some(want), None),
                "{f}"
            );
        }
    }

    /// Budget (hostile input): one literal decision per use, one check per
    /// site group (`Reach` built once, not per group).
    #[tokio::test]
    async fn site_groups_tick_once_per_use_and_group() {
        let n = 40;
        let (files, p) = many_sites(n);
        let fake = FakeModel::new(vec![p.clone()]);
        let ctx = ctx(OFF);
        let d = decided(&fake, &ctx, p, &files).await;
        let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
        let drafts = sites(&d.project, &d.groups, &mut [true], &in_run).0;
        let (p, states, parsed) = (&d.project, &d.states, &d.parsed);
        steps::budget(2 * n);
        let plans = site_groups(&fake, &ctx, p, states, parsed, &drafts, &files).await;
        steps::budget(usize::MAX);
        assert_eq!(plans.len(), n);
    }

    /// Step 4a over `project` under `spec`: the step-4 groups, then the
    /// groups `step4a` returns.
    async fn step4a_of(
        project: Project<FakeTarget>,
        files: &MemFiles,
        spec: Spec,
    ) -> (Decided, Vec<GroupPlan>) {
        let fake = FakeModel::new(vec![project.clone()]);
        let ctx = ctx(spec);
        let d = decided(&fake, &ctx, project, files).await;
        let (p, states, parsed) = (&d.project, &d.states, &d.parsed);
        let groups = d.groups.clone();
        let out = step4a(&fake, &ctx, p, states, parsed, groups, files).await;
        (d, out)
    }

    /// N3 (D495): `TAG` (in `ci.yml`) read by `reg/api:$TAG` and
    /// `reg/worker:$TAG`; with `shared`, a use that cannot be resolved
    /// reads `reg/api:$TAG`'s scalar too (an alias: one site, a use outside
    /// the group), else a definition `X` has its value at that scalar.
    fn n3_model(files: &MemFiles, shared: bool) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("ci.yml", "\"1.0\"");
        let lit = m.lit(&def_at);
        let tag = m.def("TAG", def_at, "global");
        for pfx in ["reg/api:", "reg/worker:"] {
            let at = m.site("ci.yml", &format!("{pfx}$TAG"));
            let parts = vec![prefix(&at, pfx), var(tag, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        let at = m.site("ci.yml", "reg/api:$TAG");
        if shared {
            let failed = Skip::new(ReasonClass::Error, "unresolved");
            m.use_err("image", at, "job c", failed, &[]);
        } else {
            m.def("X", at, "global");
        }
        m.build()
    }

    const N3_CI: &str =
        "variables:\n  TAG: \"1.0\"\na:\n  image: reg/api:$TAG\nb:\n  image: reg/worker:$TAG\n";

    /// The statuses of the rows the groups of `out` give (`assemble`).
    fn statuses(d: &Decided, out: &[GroupPlan], files: &MemFiles) -> Vec<crate::report::Status> {
        let merged = super::super::Merged {
            routed: Vec::new(),
            per_file: BTreeMap::new(),
        };
        let none = BTreeMap::new();
        let all = super::super::rows::assemble(&d.project, &d.states, out, merged, files, &none);
        let rows = all.files.into_values().flat_map(|r| r.unwrap_or_default());
        rows.filter(|r| r.finding.line == 1)
            .map(|r| r.finding.status)
            .collect()
    }

    /// N3 (D495, security-review-3 l.77; shape built here, `f1x2` is not
    /// recorded): `$TAG` for two artifacts with A on, one site shared with
    /// a use outside the group. The site fixpoint clears the group, and
    /// its row names the site, not the enabled case; its class and status
    /// are the step-4 row's (`unresolved`, a conflict, M6).
    #[tokio::test]
    async fn n3_cleared_group_row_names_site() {
        let files = MemFiles::new().run("ci.yml", N3_CI);
        let (d, out) = step4a_of(n3_model(&files, true), &files, on(&[A])).await;
        assert!(!out[0].dissolved);
        let row = out[0].row.as_ref().expect("a row");
        let text = "resolved anyway needs every use at ci.yml:4 to be resolved anyway";
        assert_eq!((row.class, row.text.as_ref()), (ReasonClass::Shared, text));
        assert_eq!(
            statuses(&d, &out, &files),
            [crate::report::Status::Unresolved]
        );
    }

    /// N3 (D495): a definition's value at the site gives the other text.
    #[tokio::test]
    async fn n3_definition_at_site_row() {
        let files = MemFiles::new().run("ci.yml", N3_CI);
        let (d, out) = step4a_of(n3_model(&files, false), &files, on(&[A])).await;
        let row = out[0].row.as_ref().expect("a row");
        let text = "resolved anyway needs ci.yml:4 to hold no definition's value";
        assert_eq!((row.class, row.text.as_ref()), (ReasonClass::Shared, text));
        assert_eq!(
            statuses(&d, &out, &files),
            [crate::report::Status::Unresolved]
        );
    }

    /// N3 (M6): a group whose first outcome is not a conflict (rule 2,
    /// case B) gets the site text and stays `skipped`.
    #[tokio::test]
    async fn n3_rule2_first_group_stays_skipped() {
        let ci = "variables:\n  TAG: \"1.0\"\na:\n  image: reg/api:$TAG\n  script: [x]\n\
                  b:\n  image: reg/api:$TAG\n";
        let files = MemFiles::new().run("ci.yml", ci);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "\"1.0\"");
        let lit = m.lit(&def_at);
        let tag = m.def("TAG", def_at, "global");
        for n in 0..2 {
            let at = m.site_nth("ci.yml", "reg/api:$TAG", n);
            let parts = vec![prefix(&at, "reg/api:"), var(tag, vec![lit.clone()])];
            m.use_ok("image", at, "job", parts);
        }
        let shared = m.site("ci.yml", "reg/api:$TAG");
        let failed = Skip::new(ReasonClass::Error, "unresolved");
        m.use_err("image", shared, "job c", failed, &[]);
        let mut p = m.build();
        let at = Model::over(&files).site("ci.yml", "script");
        p.occurrences.push(crate::origin::Occurrence {
            def: p.defs[0].id,
            at,
            what: "pushed by script:".to_string(),
            opaque: false,
        });
        let (d, out) = step4a_of(p, &files, on(&[B])).await;
        assert!(matches!(
            d.groups[0].outcomes[0],
            crate::share::Outcome::AlsoUsed(_)
        ));
        let row = out[0].row.as_ref().expect("a row");
        assert!(
            row.text
                .starts_with("resolved anyway needs every use at ci.yml:"),
            "{row:?}"
        );
        assert_eq!(statuses(&d, &out, &files), [crate::report::Status::Skipped]);
    }

    /// §F.2: site groups come after the step-4 groups in the order of
    /// their sites, not of their uses: job a extends `.t2` (line 3), job b
    /// `.t1` (line 1), and the uses are modelled a first.
    #[tokio::test]
    async fn step4a_appends_site_groups_in_site_order() {
        let ci = ".t1:\n  image: reg/one:$TAG\n.t2:\n  image: reg/two:$TAG\na:\n  extends: .t2\nb:\n  extends: .t1\n";
        let files = corpus("ctx.yml", ci, "");
        let p = tag_model(
            &files,
            "ctx.yml",
            &[("ci.yml", "reg/two:"), ("ci.yml", "reg/one:")],
        );
        let at = p.uses[1].at.clone();
        assert!(
            p.uses[0].at.line > at.line,
            "uses modelled against site order"
        );
        let (_, out) = step4a_of(p, &files, on(&[A, C])).await;
        let uses: Vec<_> = out.iter().map(|gp| gp.group.uses.clone()).collect();
        assert_eq!(uses, vec![vec![1, 0], vec![1], vec![0]]);
        assert_eq!(out[1].group.site, at);
        let flags = (out[0].dissolved, out[0].row.clone(), out[0].rep);
        assert_eq!(flags, (true, None, None));
    }

    /// C1: a site group's `anyway` is the union of its dissolved groups'
    /// cases in table order (A–E), not in group order; its names sorted
    /// and deduped. `.base` holds the top `TAG` (case C) and b's `TAG`
    /// (case A: b also reads it as `reg/db`).
    #[tokio::test]
    async fn step4a_keys_in_table_order() {
        let (files, p) = shared_base(false);
        let (d, out) = step4a_of(p, &files, on(&[A, C])).await;
        assert_eq!(
            (d.groups[0].cases.clone(), d.groups[1].cases.clone()),
            (vec![Some(C)], vec![Some(A)])
        );
        assert_eq!(out.len(), 4, "two step-4 groups, two sites");
        assert_eq!(
            (out[2].group.uses.clone(), out[2].anyway.clone()),
            (vec![0, 1], vec![A, C])
        );
        assert_eq!(
            (out[3].group.uses.clone(), out[3].anyway.clone()),
            (vec![2], vec![A])
        );
        assert_eq!(out[2].names, vec!["TAG".to_string()]);
    }

    /// C1, C3, C7: a resolved site group has its rep, its literal decision
    /// (update off), its comment tag, no cases and no definition.
    #[tokio::test]
    async fn step4a_site_group_carries_tag_and_decision() {
        let (files, p) = s25();
        let (_, out) = step4a_of(p, &files, on(&[A, C])).await;
        assert_eq!(out.len(), 3);
        let gp = &out[1];
        assert_eq!(
            (gp.rep, gp.row.clone(), gp.tag.as_deref()),
            (Some(0), None, Some("1.0"))
        );
        let decision = gp.decision.as_ref().expect("site group decision");
        assert_eq!(
            (decision.style, decision.update.enabled),
            (Style::Digest, false)
        );
        assert_eq!(
            (gp.cases.clone(), gp.anyway.clone()),
            (Vec::new(), vec![A, C])
        );
        assert_eq!(
            (gp.group.def, gp.names.clone()),
            (None, vec!["TAG".to_string()])
        );
        let dissolved = &out[0];
        assert_eq!((&dissolved.decision, &dissolved.tag), (&None, &None));
    }

    /// S58, VD64 (V §5.4 step 4a): a group that is not dissolved gets the
    /// row of its first outcome that is not enabled. S25 with A alone: the
    /// C skip; with C alone: the A conflict (its step-4 row).
    #[tokio::test]
    async fn step4a_row_is_first_outcome_not_enabled() {
        let (files, p) = s25();
        for (spec, want) in [(on(&[A]), 1), (on(&[C]), 0)] {
            let (d, out) = step4a_of(p.clone(), &files, spec).await;
            let want = d.groups[0].outcomes[want].skip().clone();
            assert_eq!(out.len(), 1, "{spec:?}");
            assert!(!out[0].dissolved, "{spec:?}");
            assert_eq!(out[0].row, Some(want), "{spec:?}");
        }
        // Row 81: an outcome that is not a case (the frozen mark after C)
        // keeps the step-4 row, as without the setting.
        let mut p = p;
        p.defs[0].frozen = Some(Skip::new(ReasonClass::Frozen, "frozen"));
        let (d, out) = step4a_of(p, &files, on(&[A, C])).await;
        assert_eq!(d.groups[0].cases.last(), Some(&None));
        assert_eq!(out[0].row, d.groups[0].row);
    }

    /// Guard (opt-in): with every key off `step4a` returns the step-4
    /// groups unchanged.
    #[tokio::test]
    async fn step4a_off_returns_groups_unchanged() {
        for (files, p) in [s25(), s55(), shared_base(false), shared_base(true)] {
            let (d, out) = step4a_of(p, &files, OFF).await;
            assert_eq!(format!("{out:?}"), format!("{:?}", d.groups));
        }
    }
}

//! Step 4a of the pass (V §5.4 step 4a, §5.9; D413–D416): groups whose
//! every outcome is a resolve-anyway case enabled for their variable are
//! dissolved into site groups, one per use site, checked as literal
//! groups. Lane C (T6–T10).

use crate::origin::{FileId, Project};
use crate::plugin::{Plugin, ProjectFiles};
use crate::policy::anyway::AnywayCase;
use crate::run::Ctx;
use crate::share;

use super::{GroupPlan, UseState};

/// Step 4a (§F.2): `groups` with the dissolved ones flagged and one site
/// group per formed site appended (C1, C2). Async: a site group's literal
/// decisions come from `Ctx::decide_at` (C7).
pub(crate) async fn step4a<P: Plugin>(
    _p: &P,
    _ctx: &Ctx,
    _project: &Project<P::Target>,
    _states: &[UseState],
    _parsed: &[Option<P::Parsed>],
    groups: Vec<GroupPlan>,
    _files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    groups
}

/// D414 (V §5.4 step 4a, §5.9): `gp` is a definition group whose every
/// outcome is a case enabled for its name, with a use in a run file, and
/// every use composed and pinnable at its own site (`Plugin::pin_tag`: an
/// image without a digest). Never in an exceeded model.
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d3.T10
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
        && uses.iter().any(|&u| in_run(project.uses[u].at.file))
        && uses.iter().all(|&u| pinnable(u))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::decide;
    use super::super::fake::{FakeModel, FakeParsed, FakeTarget, Model, sel, var};
    use super::*;
    use crate::files::MemFiles;
    use crate::origin::{Exceeded, Part, Site};
    use crate::plugin::ProjectEnv;
    use crate::policy::anyway::AnywaySettings;
    use crate::policy::{BaseSettings, Policy, Rule, Style, Trust};
    use crate::report::{ReasonClass, Skip};
    use crate::run::{ResolverEnv, UpdatePolicy};

    use AnywayCase::{DifferentArtifacts as A, OtherReaders as B, OutsideRun as C};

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
        groups: Vec<GroupPlan>,
        parsed: Vec<Option<FakeParsed>>,
    }

    /// Steps 3–4 over `project`: states, parses and the checked groups.
    async fn decided(
        fake: &FakeModel,
        ctx: &Ctx,
        project: Project<FakeTarget>,
        files: &MemFiles,
    ) -> Decided {
        let env = ProjectEnv::default();
        let (states, parsed) = decide::uses(fake, ctx, &project, &env, &sel(), files).await;
        let groups = decide::check(&project, &states, files);
        Decided {
            project,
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
}

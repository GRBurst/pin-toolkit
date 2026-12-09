//! Steps 3–5 of the pass (V §5.4; D396; VD9, VD10, VD38, VD47, M4): drop
//! the uses policy turns off or ignores, parse each use once, decide it with
//! its group's class, then the share check and the leak guard per group.
//! Lane P.

use std::collections::BTreeMap;

use crate::origin::{Class, Project, Use};
use crate::plugin::{Plugin, ProjectEnv, ProjectFiles, Selection};
use crate::policy::{Style, Subject, Where, Whose};
use crate::report::Skip;
use crate::run::Ctx;
use crate::share::{self, Group, Reach, Scene, Seen};

#[cfg(test)]
use super::steps;
use super::{GroupPlan, UseState, guard};

/// Step 3 (D396; §F.11): the state of every use of `project` (in use
/// order) and its parse (`None`: dropped, failed or not parsed).
///
/// Drop first (VD9, VD10), then parse, then decide: the decision needs the
/// class of the use's group (M4), and the groups need the drops.
/// `files` gives the display path of the debug line (`decide_at`).
pub(crate) async fn uses<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    project: &Project<P::Target>,
    env: &ProjectEnv,
    sel: &Selection,
    files: &dyn ProjectFiles,
) -> (Vec<UseState>, Vec<Option<P::Parsed>>) {
    let mut states = vec![UseState::default(); project.uses.len()];
    let mut parsed: Vec<Option<P::Parsed>> = project.uses.iter().map(|_| None).collect();
    let mut off_by: BTreeMap<&str, Option<String>> = BTreeMap::new();
    for (i, u) in project.uses.iter().enumerate() {
        #[cfg(test)]
        steps::tick();
        // D502: what the reasons may show of the use (not looked up yet).
        states[i].seen.shown = guard::shown(u, files, false);
        let off = off_by
            .entry(u.kind)
            .or_insert_with(|| kind_off(p, ctx, u.kind));
        if let Some(why) = dropped(p, sel, u, off.as_deref()) {
            states[i].seen.dropped = Some(why);
            continue;
        }
        let Ok(c) = &u.value else { continue };
        match p.parse_use(u, &c.text(), env) {
            Ok(x) => {
                states[i].location = p.location(&x);
                states[i].seen.artifact = p.artifact(&x);
                parsed[i] = Some(x);
            }
            Err(skip) => states[i].parse_err = Some(skip),
        }
    }
    let seen: Vec<Seen> = states.iter().map(|s| s.seen.clone()).collect();
    for g in share::groups(project, &seen) {
        let where_ = where_of(g.class);
        for &i in g.uses.iter().filter(|&&i| parsed[i].is_some()) {
            #[cfg(test)]
            steps::tick();
            decide_use(p, ctx, &project.uses[i], where_, &mut states[i], files).await;
        }
    }
    (states, parsed)
}

/// Decides use `u` in its `where_` cell into `state` (its decision, and
/// the style or the off rule its group's check sees). Step 4a re-decides
/// a site group's uses with it (D416).
pub(super) async fn decide_use<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    u: &Use<P::Target>,
    where_: Where,
    state: &mut UseState,
    files: &dyn ProjectFiles,
) {
    let shown = files.file(u.at.file).map_or("", |f| f.display.as_str());
    let loc = state.location.as_ref();
    let d = ctx
        .decide_at((shown, u.at.line), p.id(), u.kind, where_, loc)
        .await;
    let off = d.style == Style::Off;
    state.seen.off = off.then(|| d.rule.clone());
    state.seen.style = (!off).then(|| d.style.as_str().to_string());
    state.decision = Some(d);
}

/// The text of a drop (VD9, VD10): the policy turns the use's kind off
/// (`pinning off by <rule>`), or an `ignore` pattern matches the use as
/// written or as composed (`ignored`).
fn dropped<P: Plugin>(
    p: &P,
    sel: &Selection,
    u: &Use<P::Target>,
    off: Option<&str>,
) -> Option<String> {
    if let Some(rule) = off {
        return Some(format!("pinning off by {rule}"));
    }
    if sel.ignore.is_empty() {
        return None;
    }
    let written = p.ignore_key(&u.target);
    let composed = u.value.as_ref().ok().map(|c| c.text());
    let mut keys = written.iter().chain(composed.iter());
    keys.any(|key| sel.ignore.matches(key))
        .then(|| "ignored".to_string())
}

/// The label of the rule that switches the kind off, `None` when the kind
/// is not off in every cell (`Policy::kind_off`; the cell of the label is
/// the first one: `literal`, own).
pub(super) fn kind_off<P: Plugin>(p: &P, ctx: &Ctx, kind: &str) -> Option<String> {
    let policy = ctx.policy();
    if !policy.kind_off(p.id(), kind) {
        return None;
    }
    let cell = Subject {
        plugin: p.id(),
        kind,
        where_: Where::Literal,
        whose: Some(Whose::Own),
    };
    Some(policy.decide(&cell).rule)
}

/// The `where` a group of class `c` is decided with (§F.11).
pub(super) fn where_of(c: Class) -> Where {
    match c {
        Class::Literal => Where::Literal,
        Class::Variable => Where::Variable,
        Class::VariablePart => Where::VariablePart,
    }
}

/// Steps 4–4b (D396; VD38, VD47; §F.11): the groups of the surviving uses
/// with their outcomes, row and representative.
///
/// A group's row is its first outcome (VD38 order; all of them are kept for
/// the per-use rows). A group without an outcome is resolved through its
/// first use by (file, line); that use's `parse_use` refusal skips the group
/// instead (the leak guard: V1d-2 has no followed text, VD47's other half
/// is V1e-1).
pub(crate) fn check<T>(
    project: &Project<T>,
    states: &[UseState],
    files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    let seen: Vec<Seen> = states.iter().map(|s| s.seen.clone()).collect();
    plans(project, states, files, share::groups(project, &seen))
}

/// Step 4 over `groups` (step 4a's site groups too, D416): each with its
/// outcomes seen as `states`, its row and its representative.
pub(super) fn plans<T>(
    project: &Project<T>,
    states: &[UseState],
    files: &dyn ProjectFiles,
    groups: Vec<Group>,
) -> Vec<GroupPlan> {
    let seen: Vec<Seen> = states.iter().map(|s| s.seen.clone()).collect();
    let in_run = |id| files.file(id).is_some_and(|f| f.in_run);
    let display = |id| {
        files
            .file(id)
            .map_or_else(String::new, |f| f.display.clone())
    };
    let scene = Scene {
        project,
        seen: &seen,
        in_run: &in_run,
        display: &display,
    };
    let reach = Reach::new(project);
    let plan = |group: Group| {
        #[cfg(test)]
        steps::tick();
        let tagged = share::check_cases(&scene, &reach, &group);
        let (outcomes, cases): (Vec<_>, Vec<_>) = tagged.into_iter().unzip();
        let (row, rep) = match outcomes.first() {
            Some(first) => (Some(first.skip().clone()), None),
            None => leak_guard(project, &group, states),
        };
        GroupPlan {
            outcomes,
            row,
            rep,
            cases,
            ..GroupPlan::new(group)
        }
    };
    groups.into_iter().map(plan).collect()
}

/// The leak guard of a group without outcome: its representative (VD47,
/// D450, review M1: the first use without followed text, `Group.uses`
/// being in (file, line) order; the first use when every use holds some,
/// which step 4b guards), or the refusal of its `parse_use` as the
/// group's row.
fn leak_guard<T>(
    project: &Project<T>,
    g: &Group,
    states: &[UseState],
) -> (Option<Skip>, Option<usize>) {
    let run_text = |&&u: &&usize| match &project.uses[u].value {
        Ok(c) => guard::followed(c).is_none(),
        Err(_) => false,
    };
    let Some(&rep) = g.uses.iter().find(run_text).or(g.uses.first()) else {
        return (None, None);
    };
    match &states[rep].parse_err {
        Some(refused) => (Some(refused.clone()), None),
        None => (None, Some(rep)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::super::fake::{FakeModel, Model, artifact_of, computed, sel, var};
    use super::super::steps;
    use super::*;
    use crate::files::MemFiles;
    use crate::origin::{Part, Project, Skip};
    use crate::plugin::RefPatterns;
    use crate::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, What};
    use crate::report::ReasonClass;
    use crate::run::{ResolverEnv, UpdatePolicy};
    use crate::share::Outcome;

    const RULE: &str = "pin.rules[0] in repo";

    /// A rule `style = off` for `fake` (kind `kind` when given) with the
    /// given `where` selector.
    fn off_rule(kind: Option<&str>, where_: Option<Where>) -> Rule {
        Rule {
            what: Some(What {
                plugin: "fake".into(),
                kind: kind.map(str::to_string),
            }),
            where_,
            whose: None,
            set: Settings {
                style: Some(Style::Off),
                ..Settings::NONE
            },
            key: (0, 0, 0, 0),
            label: RULE.into(),
        }
    }

    fn ctx(rules: Vec<Rule>) -> Ctx {
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        let policy = Policy::new(base, rules, Arc::new(Trust::default()));
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_policy(policy)
    }

    type Decided = (Vec<UseState>, Vec<Option<super::super::fake::FakeParsed>>);

    async fn decide(fake: &FakeModel, ctx: &Ctx, sel: &Selection, files: &MemFiles) -> Decided {
        let project = fake.project(files, &ProjectEnv::default(), sel).unwrap();
        uses(fake, ctx, &project, &ProjectEnv::default(), sel, files).await
    }

    /// `n` literal image uses, one per line of `ci.yml` (`image: app<k>:1`).
    fn literals(n: usize) -> (MemFiles, Project<super::super::fake::FakeTarget>) {
        let text: String = (0..n).map(|k| format!("image: app{k}:1\n")).collect();
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        for k in 0..n {
            let at = m.site("ci.yml", &format!("app{k}:1"));
            let lit = m.lit(&at);
            m.use_ok("image", at, "job", vec![lit]);
        }
        let p = m.build();
        (files, p)
    }

    /// VD9, L2: a use of a kind the policy switches off is dropped with the
    /// rule's text, not parsed; the other kinds are decided.
    #[tokio::test]
    async fn kind_off_use_dropped() {
        let files = MemFiles::new().run("ci.yml", "a: s:1\nb: i:2\n");
        let mut m = Model::over(&files);
        let (a, b) = (m.site("ci.yml", "s:1"), m.site("ci.yml", "i:2"));
        let (la, lb) = (m.lit(&a), m.lit(&b));
        m.use_ok("service", a, "svc", vec![la]);
        m.use_ok("image", b, "job", vec![lb]);
        let fake = FakeModel::new(vec![m.build()]);
        let ctx = ctx(vec![off_rule(Some("service"), None)]);
        let (states, parsed) = decide(&fake, &ctx, &sel(), &files).await;
        let drop = format!("pinning off by {RULE}");
        assert_eq!(states[0].seen.dropped.as_deref(), Some(drop.as_str()));
        assert_eq!(states[1].seen.dropped, None);
        assert!(parsed[0].is_none() && parsed[1].is_some());
        assert_eq!(fake.calls.get().parse_use, 1);
        assert_eq!(states[0].decision, None);
    }

    /// VD10: an ignore pattern matches the composed reference or the value
    /// as written, not only the one.
    #[tokio::test]
    async fn ignore_matches_composed_or_written() {
        let text = "variables:\n  V: reg/app:1\njob:\n  image: $V\n  image: c:3\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "reg/app:1");
        let lit = m.lit(&def_at);
        let d = m.def("V", def_at, "global");
        let (a, c) = (m.site("ci.yml", "$V"), m.site("ci.yml", "c:3"));
        let lc = m.lit(&c);
        m.use_ok("image", a, "job", vec![var(d, vec![lit])]);
        m.use_ok("image", c, "job", vec![lc]);
        let fake = FakeModel::new(vec![m.build()]);
        for pattern in ["reg/app:*", "$V"] {
            let mut sel = sel();
            sel.ignore = RefPatterns::new([pattern.to_string()]);
            let (states, parsed) = decide(&fake, &ctx(vec![]), &sel, &files).await;
            let ignored = Some("ignored".to_string());
            assert_eq!(states[0].seen.dropped, ignored, "{pattern}");
            assert_eq!(states[1].seen.dropped, None, "{pattern}");
            assert!(parsed[0].is_none() && parsed[1].is_some(), "{pattern}");
        }
    }

    /// One `parse_use` per use that is not dropped and composed; a refusal
    /// is the use's `parse_err`.
    #[tokio::test]
    async fn parse_use_once_per_use() {
        let files = MemFiles::new().run("ci.yml", "a: a:1\nb: b:2\nc: c:3\nd: $X\ne: s:5\n");
        let mut m = Model::over(&files);
        for (kind, token) in [("image", "a:1"), ("image", "b:2"), ("image", "c:3")] {
            let at = m.site("ci.yml", token);
            let lit = m.lit(&at);
            m.use_ok(kind, at, "job", vec![lit]);
        }
        let x = m.site("ci.yml", "$X");
        m.use_err(
            "image",
            x,
            "job",
            Skip::new(ReasonClass::UnknownValue, "$X is not defined"),
            &[],
        );
        let s = m.site("ci.yml", "s:5");
        let ls = m.lit(&s);
        m.use_ok("service", s, "svc", vec![ls]);
        let refused = Skip::new(ReasonClass::Error, "unparseable reference");
        let fake = FakeModel::new(vec![m.build()]).parse_err(1, refused.clone());
        let ctx = ctx(vec![off_rule(Some("service"), None)]);
        let (states, parsed) = decide(&fake, &ctx, &sel(), &files).await;
        // Uses 0..=2 are composed and kept, use 3 failed, use 4 is dropped.
        assert_eq!(fake.calls.get().parse_use, 3);
        assert_eq!(states[1].parse_err, Some(refused));
        assert!(parsed[1].is_none() && parsed[0].is_some() && parsed[2].is_some());
        assert_eq!(states[0].parse_err, None);
        assert!(states[3].seen.dropped.is_none() && parsed[3].is_none());
    }

    /// M4 (T43): a use is decided with the class of its group, not its own:
    /// `$IMG` (variable) and `reg/$IMG` (variable-part) share the definition
    /// of `IMG`, so both are decided as `variable-part`.
    #[tokio::test]
    async fn decide_with_group_class() {
        let text = "variables:\n  IMG: app:1\na:\n  image: $IMG\nb:\n  image: reg/$IMG\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "app:1");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        let (a, b) = (m.site("ci.yml", "$IMG"), m.site("ci.yml", "reg/$IMG"));
        let reg = Part::Literal {
            at: b.clone(),
            range: 0..4,
            text: "reg/".into(),
        };
        m.use_ok("image", a, "a", vec![var(d, vec![lit.clone()])]);
        m.use_ok("image", b, "b", vec![reg, var(d, vec![lit])]);
        let fake = FakeModel::new(vec![m.build()]);
        let ctx = ctx(vec![off_rule(None, Some(Where::VariablePart))]);
        let (states, _) = decide(&fake, &ctx, &sel(), &files).await;
        for s in &states {
            assert_eq!(s.seen.off.as_deref(), Some(RULE), "{s:?}");
            assert_eq!(s.decision.as_ref().map(|d| d.style), Some(Style::Off));
        }
        // Guard: a rule for `variable` alone does not apply to the group.
        let ctx = ctx_variable_only();
        let (states, _) = decide(&fake, &ctx, &sel(), &files).await;
        assert!(states.iter().all(|s| s.seen.off.is_none()), "{states:?}");
    }

    fn ctx_variable_only() -> Ctx {
        ctx(vec![off_rule(None, Some(Where::Variable))])
    }

    /// Guard: `Seen.off` is the rule label and `style` is cleared when the
    /// decision is `off`; a decided use keeps its style's name.
    #[tokio::test]
    async fn off_sets_seen_off_and_clears_style() {
        let (files, p) = literals(1);
        let fake = FakeModel::new(vec![p]);
        let (states, _) = decide(&fake, &ctx(vec![]), &sel(), &files).await;
        assert_eq!(states[0].seen.style.as_deref(), Some("digest"));
        assert_eq!(states[0].seen.off, None);
        let third_party = Rule {
            whose: Some(Whose::ThirdParty),
            ..off_rule(None, None)
        };
        let (states, _) = decide(&fake, &ctx(vec![third_party]), &sel(), &files).await;
        assert_eq!(states[0].seen.off.as_deref(), Some(RULE));
        assert_eq!(states[0].seen.style, None);
        assert_eq!(
            states[0].location.as_ref().map(|l| l.host.as_str()),
            Some("docker.io")
        );
    }

    /// T37 N8: every parsed use gets its artifact (and location); a use
    /// that does not parse or is dropped gets none.
    #[tokio::test]
    async fn artifact_for_every_parsed_use() {
        let (files, p) = literals(4);
        let fake = FakeModel::new(vec![p]).parse_err(2, Skip::new(ReasonClass::Error, "x"));
        let mut sel = sel();
        sel.ignore = RefPatterns::new(["app3:1".to_string()]);
        let (states, _) = decide(&fake, &ctx(vec![]), &sel, &files).await;
        let calls = fake.calls.get();
        assert_eq!((calls.parse_use, calls.artifact, calls.location), (3, 2, 2));
        let artifacts: Vec<_> = states.iter().map(|s| s.seen.artifact.clone()).collect();
        let a = |k: usize| Some(artifact_of(&format!("app{k}:1")));
        assert_eq!(artifacts, [a(0), a(1), None, None]);
    }

    /// §K R3: the walk ticks at most twice per use (one drop pass, one
    /// decision pass), however many uses share a group.
    #[tokio::test]
    async fn decide_budget() {
        let files = MemFiles::new().run("ci.yml", &"image: $V\n".repeat(300));
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "$V");
        let lit = m.lit(&def_at);
        let d = m.def("V", def_at, "global");
        for k in 0..300 {
            let at = m.site_nth("ci.yml", "$V", k);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        let fake = FakeModel::new(vec![m.build()]);
        steps::budget(2 * 300);
        let (states, _) = decide(&fake, &ctx(vec![]), &sel(), &files).await;
        steps::budget(usize::MAX);
        assert_eq!(states.len(), 300);
        assert_eq!(fake.calls.parse_use.load(Ordering::SeqCst), 300);
    }

    /// States for `p` as `decide::uses` leaves them before anything is
    /// decided: default seen, nothing parsed.
    fn blank(p: &Project<super::super::fake::FakeTarget>) -> Vec<UseState> {
        vec![UseState::default(); p.uses.len()]
    }

    const IMG_CI: &str = "variables:\n  IMG: reg/a:1\na:\n  image: $IMG\nb:\n  image: $IMG\n";

    /// `$IMG` (defined at `reg/a:1`) read by the `n` `$IMG` tokens of
    /// `ci.yml`, latest first when `reverse`.
    fn shared(
        files: &MemFiles,
        n: usize,
        reverse: bool,
    ) -> Project<super::super::fake::FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("ci.yml", "reg/a:1");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        let order: Vec<usize> = if reverse {
            (0..n).rev().collect()
        } else {
            (0..n).collect()
        };
        for k in order {
            let at = m.site_nth("ci.yml", "$IMG", k);
            m.use_ok(
                "image",
                at,
                &format!("job{k}"),
                vec![var(d, vec![lit.clone()])],
            );
        }
        m.build()
    }

    /// Row 66 (S35): a group whose uses are all off has one outcome, at
    /// its edit site, and is not resolved.
    #[test]
    fn all_off_group_one_outcome_at_edit_site() {
        let files = MemFiles::new().run("ci.yml", IMG_CI);
        let p = shared(&files, 2, false);
        let mut states = blank(&p);
        states
            .iter_mut()
            .for_each(|s| s.seen.off = Some(RULE.to_string()));
        let groups = check(&p, &states, &files);
        assert_eq!(groups.len(), 1);
        let g = &groups[0];
        let off = Skip::new(ReasonClass::Off, format!("pinning off by {RULE}"));
        assert_eq!(g.outcomes, [Outcome::Off(off.clone())]);
        assert_eq!(g.row, Some(off));
        assert_eq!(g.rep, None);
        assert_eq!(g.group.site, p.defs[0].at);
    }

    /// Row 57 (VD38): rule 1's conflict comes before the context skip, and
    /// the group's row is the first outcome; both are kept.
    #[test]
    fn conflict_beats_context() {
        let files = MemFiles::new()
            .run("ci.yml", "a:\n  image: $IMG\nb:\n  image: $IMG\n")
            .repo("ctx.yml", "variables:\n  IMG: reg/a:1\n");
        let mut m = Model::over(&files);
        let def_at = m.site("ctx.yml", "reg/a:1");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        for k in 0..2 {
            let at = m.site_nth("ci.yml", "$IMG", k);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        let p = m.build();
        let mut states = blank(&p);
        states[1].seen.artifact = Some("reg/other".to_string());
        let g = &check(&p, &states, &files)[0];
        assert!(
            matches!(g.outcomes[..], [Outcome::Conflict(_), Outcome::Context(_)]),
            "{:?}",
            g.outcomes
        );
        let row = g.row.as_ref().expect("a row");
        assert!(
            row.text.starts_with("$IMG is used for different artifacts"),
            "{row:?}"
        );
        assert_eq!(Some(row), g.outcomes.first().map(Outcome::skip));
        assert_eq!(g.rep, None);
    }

    /// D413: step 4 keeps each outcome's case next to it (`cases[k]` is
    /// the case of `outcomes[k]`): rule 1 is A, the context skip C.
    #[test]
    fn check_fills_cases() {
        use crate::policy::anyway::AnywayCase::{DifferentArtifacts, OutsideRun};
        let files = MemFiles::new()
            .run("ci.yml", "a:\n  image: $IMG\nb:\n  image: $IMG\n")
            .repo("ctx.yml", "variables:\n  IMG: reg/a:1\n");
        let mut m = Model::over(&files);
        let def_at = m.site("ctx.yml", "reg/a:1");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        for k in 0..2 {
            let at = m.site_nth("ci.yml", "$IMG", k);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        let p = m.build();
        let mut states = blank(&p);
        states[1].seen.artifact = Some("reg/other".to_string());
        let g = &check(&p, &states, &files)[0];
        assert_eq!(g.cases, [Some(DifferentArtifacts), Some(OutsideRun)]);
        let g = &check(&p, &blank(&p), &files)[0];
        assert_eq!(g.cases, [Some(OutsideRun)]);
    }

    /// V §5.4 step 3: a computed tail has nothing to edit; a frozen
    /// definition gives its own reason; both skip the group.
    #[test]
    fn computed_tail_text() {
        let files = MemFiles::new().run("ci.yml", "a:\n  image: reg/$X\n");
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg/$X");
        let reg = Part::Literal {
            at: at.clone(),
            range: 0..4,
            text: "reg/".into(),
        };
        m.use_ok("image", at, "job", vec![reg, computed("X", "v")]);
        let p = m.build();
        let g = &check(&p, &blank(&p), &files)[0];
        let text = "the reference ends in $X (computed; nothing to edit)";
        assert_eq!(g.row.as_ref().map(|s| &*s.text), Some(text));
        assert_eq!(g.rep, None);
        assert_eq!(g.group.site, p.uses[0].at);
    }

    /// A frozen definition's reason is the group's row.
    #[test]
    fn frozen_tail_text() {
        let files = MemFiles::new().run("ci.yml", IMG_CI);
        let mut p = shared(&files, 1, false);
        let frozen = Skip::new(ReasonClass::UnknownValue, "$IMG is set at run time");
        p.defs[0].frozen = Some(frozen.clone());
        let g = &check(&p, &blank(&p), &files)[0];
        assert_eq!(g.outcomes, [Outcome::Marked(frozen.clone())]);
        assert_eq!((g.row.clone(), g.rep), (Some(frozen), None));
    }

    /// Guard: a clean group has no outcome and is resolved through its first
    /// use.
    #[test]
    fn clean_group_is_resolved() {
        let files = MemFiles::new().run("ci.yml", IMG_CI);
        let p = shared(&files, 2, false);
        let g = &check(&p, &blank(&p), &files)[0];
        assert_eq!((g.outcomes.len(), g.row.clone(), g.rep), (0, None, Some(0)));
    }

    /// VD47 (V1d-2: no followed text): the representative is the first use
    /// by (file, line), not by project order.
    #[test]
    fn representative_is_first_use() {
        let files = MemFiles::new().run("ci.yml", IMG_CI);
        let p = shared(&files, 2, true);
        // Use 0 is the later token (line 6), use 1 the earlier (line 4).
        assert!(p.uses[0].at.line > p.uses[1].at.line);
        let g = &check(&p, &blank(&p), &files)[0];
        assert_eq!(g.group.uses, [1, 0]);
        assert_eq!(g.rep, Some(1));
    }

    /// The representative's `parse_use` refusal skips the group with that
    /// reason; another use's refusal does not.
    #[test]
    fn parse_error_skips_group() {
        let files = MemFiles::new().run("ci.yml", IMG_CI);
        let p = shared(&files, 2, false);
        let refused = Skip::new(ReasonClass::Error, "unparseable reference");
        let mut states = blank(&p);
        states[0].parse_err = Some(refused.clone());
        let g = &check(&p, &states, &files)[0];
        assert_eq!(
            (g.row.clone(), g.rep, g.outcomes.len()),
            (Some(refused.clone()), None, 0)
        );
        let mut states = blank(&p);
        states[1].parse_err = Some(refused);
        let g = &check(&p, &states, &files)[0];
        assert_eq!((g.row.clone(), g.rep), (None, Some(0)));
    }

    /// §K R3: the walk ticks at most 4 times per use and occurrence.
    #[test]
    fn check_budget() {
        let text = format!(
            "variables:\n  IMG: reg/a:1\n{}",
            "j:\n  image: $IMG\n".repeat(300)
        );
        let files = MemFiles::new().run("ci.yml", &text);
        let mut p = shared(&files, 300, false);
        for k in 0..100 {
            let at = p.uses[k].at.clone();
            let def = p.defs[0].id;
            p.occurrences.push(crate::origin::Occurrence {
                def,
                at,
                what: "x".into(),
                opaque: false,
            });
        }
        let states = blank(&p);
        steps::budget(4 * (300 + 100));
        let groups = check(&p, &states, &files);
        steps::budget(usize::MAX);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].group.uses.len(), 300);
    }
}

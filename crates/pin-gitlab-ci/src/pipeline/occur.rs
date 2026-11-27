//! Occurrences (V §6.7): every read of a definition that is not a target
//! use, including definitions read outside a pulled reference (VD36) and
//! names forwarded to other pipelines (VD19). Bounded (D366).
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1d1.T38b

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use pin_core::origin::{DefId, FileId, Occurrence, Site};

use super::Built;
use super::entries::{EntryUse, entry_uses};
use super::structure::{KEYWORDS, jobs};
#[cfg(test)]
use super::value::steps;
use super::value::{Map, Scalar, Value};
use crate::vars::{Binding, Defs, Scope, Tok, lex};

/// Where a trigger job's `trigger:` leads (§F.9, D365, D371): the child
/// pipeline read, a child that cannot be read and why, or a downstream
/// project (not followed in this version).
#[allow(dead_code)] // build-up: V1d1.T38b (no test uses it before T25)
pub(super) enum Child {
    Read(String),
    Unread { path: String, cause: String },
    Downstream(String),
}

/// What the occurrence scan found so far (§F.9).
#[derive(Default)]
pub(super) struct Scan {
    occ: Vec<Occurrence>,
    /// `(definition, site, what)` of the occurrences in `occ`.
    seen: HashSet<(DefId, FileId, usize, String)>,
    /// B1–B3 and forwarding: one per unit of work (D366).
    steps: usize,
}

impl Scan {
    /// One unit of work: a test-budget tick and a step of the cap (D366).
    fn tick(&mut self) {
        #[cfg(test)]
        steps::tick();
        self.steps += 1;
    }

    /// One occurrence of `def` at `at`, once per `(def, site, what)`.
    fn emit(&mut self, def: DefId, at: &Site, what: &str) {
        let key = (def, at.file, at.span.start, what.to_string());
        if self.seen.insert(key) {
            let (at, what) = (at.clone(), what.to_string());
            self.occ.push(Occurrence { def, at, what });
        }
    }

    /// Every listed name, bound in `scope`: an occurrence of each definition
    /// it reads (B2: one step per name).
    fn bind(&mut self, names: &[Read], scope: &Scope, what: &str) {
        for r in names {
            self.tick();
            if let Some(d) = read_by(scope, &r.name) {
                self.emit(d, &r.at, what);
            }
        }
    }
}

/// The definition `name` reads in `scope`: its binding's, or the one a
/// conditional binding shadows (D377).
fn read_by(scope: &Scope, name: &str) -> Option<DefId> {
    match scope.vars.get(name)? {
        Binding::Def(d) | Binding::Raw(d) => Some(*d),
        Binding::Unreadable(_) => scope.fallback.get(name).copied(),
    }
}

/// A name read at a scalar, as the B1 lists hold it.
#[derive(Clone)]
struct Read {
    name: Rc<str>,
    at: Site,
}

/// The names of a subtree, once per `(name, site)`.
type Names = Rc<Vec<Read>>;

/// Where a node sits, which decides what in it is a target.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pos {
    Plain,
    /// `image:` (a scalar, or a map whose `name` is the target).
    Image,
    /// `services:` (a list of image positions).
    Services,
    /// An `include:` value: its target scalars are uses.
    Include,
}

/// The names of one subtree under construction.
#[derive(Default)]
struct Acc {
    list: Vec<Read>,
    seen: HashSet<(FileId, usize, Rc<str>)>,
}

impl Acc {
    fn push(&mut self, r: &Read) {
        if self
            .seen
            .insert((r.at.file, r.at.span.start, r.name.clone()))
        {
            self.list.push(r.clone());
        }
    }

    /// A scalar's `$NAME`, `${NAME}` and `%NAME%` (B1).
    fn scalar(&mut self, s: &Scalar, scan: &mut Scan) {
        scan.tick();
        for tok in lex(&s.value, true) {
            if let Tok::Var { name, .. } = tok {
                let name: Rc<str> = s.value[name].into();
                self.push(&Read {
                    name,
                    at: s.site.clone(),
                });
            }
        }
    }
}

/// The names of the subtrees of one pipeline, memoised by the address of the
/// node (B1); each entry keeps its node alive, so an address is never reused.
#[derive(Default)]
struct Lists {
    memo: HashMap<(*const (), Pos), (Value, Names)>,
    /// The scalars `entry_uses` takes as targets of an include entry.
    targets: HashSet<*const Scalar>,
}

impl Lists {
    /// The position of the value `child` under `key` of a map at `pos`; `None`
    /// skips it (a target, or `inputs`, which T23b binds in every scope).
    fn entry(&self, pos: Pos, key: &str, child: &Value) -> Option<Pos> {
        let target = matches!(child, Value::Scalar(s) if self.targets.contains(&Rc::as_ptr(s)));
        match (pos, key) {
            (Pos::Image, "name") | (Pos::Include, "inputs") => None,
            (Pos::Include, "component" | "project" | "ref") if target => None,
            _ => Some(Pos::Plain),
        }
    }

    fn names(&mut self, v: &Value, pos: Pos, scan: &mut Scan) -> Names {
        let key = match v {
            Value::Scalar(s) => {
                let mut acc = Acc::default();
                if matches!(pos, Pos::Plain | Pos::Include) {
                    acc.scalar(s, scan);
                }
                return Rc::new(acc.list);
            }
            Value::Map(m) => Rc::as_ptr(m) as *const (),
            Value::Seq(xs) => Rc::as_ptr(xs) as *const (),
            _ => return Names::default(),
        };
        if let Some((_, hit)) = self.memo.get(&(key, pos)) {
            return Rc::clone(hit);
        }
        scan.tick();
        let mut acc = Acc::default();
        let children: Vec<(Pos, &Value)> = match v {
            Value::Map(m) => m
                .iter()
                .filter_map(|(k, c)| Some((self.entry(pos, k, c)?, c)))
                .collect(),
            Value::Seq(xs) => xs.iter().map(|c| (item(pos), c)).collect(),
            _ => Vec::new(),
        };
        for (p, c) in children {
            for r in self.names(c, p, scan).iter() {
                scan.tick();
                acc.push(r);
            }
        }
        let names = Rc::new(acc.list);
        self.memo.insert((key, pos), (v.clone(), Rc::clone(&names)));
        names
    }
}

/// The position of an item of a list at `pos`.
fn item(pos: Pos) -> Pos {
    match pos {
        Pos::Services => Pos::Image,
        other => other,
    }
}

/// The scalar occurrences of one pipeline's jobs (V §6.7, T22a/b): every
/// string scalar except the target positions, the job's `variables:` and
/// `extends`; conditional values (`rules`, `parallel`, `services`) included.
pub(super) fn scan(
    built: &Built,
    scope: &mut dyn FnMut(Option<&str>) -> Rc<Scope>,
    _defs: &Defs,
    out: &mut Scan,
) {
    let mut lists = Lists::default();
    let configs = || built.models.iter().filter_map(|m| m.config.as_ref());
    for e in configs().flat_map(entry_uses) {
        match e {
            EntryUse::Component { s, .. } => lists.targets.insert(Rc::as_ptr(&s)),
            EntryUse::Project { project, reference } => {
                lists.targets.insert(Rc::as_ptr(&project))
                    | lists.targets.insert(Rc::as_ptr(&reference))
            }
        };
    }
    let global = scope(None);
    for (key, value) in built.cfg.iter().filter(|(k, v)| read_at_top(k, v)) {
        let names = lists.names(value, Pos::Plain, out);
        out.bind(&names, &global, key);
    }
    for include in configs().filter_map(|c| match c {
        Value::Map(m) => m.get("include"),
        _ => None,
    }) {
        let names = lists.names(include, Pos::Include, out);
        out.bind(&names, &global, "include");
    }
    for (name, job) in jobs(&built.cfg) {
        let scope = scope(Some(name));
        for (key, value) in job
            .iter()
            .filter(|(k, _)| !matches!(*k, "variables" | "extends"))
        {
            let names = lists.names(value, job_pos(job, key), out);
            out.bind(&names, &scope, key);
        }
    }
}

/// Whether the top-level `key` is scanned in the global scope (T23a): not a
/// job, not hidden, not `variables`, `default`, `stages`, a legacy default key
/// or `include` (their own scans), and not the root `component:` target.
fn read_at_top(key: &str, value: &Value) -> bool {
    if key.starts_with('.') {
        return false;
    }
    match KEYWORDS.contains(&key) {
        true => matches!(key, "workflow" | "spec"),
        false => !matches!(value, Value::Map(_)) && key != "component",
    }
}

/// The position of a top-level key of a job: `image` and `services` hold the
/// targets, unless the job triggers (it has none, `uses::job_targets`).
fn job_pos(job: &Map, key: &str) -> Pos {
    match key {
        "image" if job.get("trigger").is_none() => Pos::Image,
        "services" if job.get("trigger").is_none() => Pos::Services,
        _ => Pos::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::load::Loader;
    use crate::pipeline::structure::jobs;
    use crate::pipeline::value::{Scalar, alias_dag, steps};
    use crate::pipeline::{Inputs, MAIN, RootKind, build, uses_of, written_of};
    use crate::vars::{ListMemo, ScopeCtx, global_bindings, job_scope};
    use pin_core::files::MemFiles;
    use pin_core::origin::{FileId, Project};
    use std::collections::BTreeMap;

    /// One pipeline built from `.gitlab-ci.yml`, with its scopes (the shape
    /// T38b passes from `uses_of`).
    struct Setup {
        built: Built,
        defs: Defs,
        global: Rc<Scope>,
        jobs: BTreeMap<String, Rc<Scope>>,
    }

    fn setup(text: &str) -> Setup {
        let files = MemFiles::new().run(MAIN, text);
        let mut loader = Loader::new(&files);
        let root = loader.load(MAIN).unwrap();
        let inputs = Inputs::default();
        let built = build(&mut loader, &files, &inputs, &root);
        let mut defs = Defs::default();
        let mut project = Project::default();
        uses_of(
            &loader,
            &built,
            &root,
            RootKind::Main,
            &inputs,
            &mut defs,
            &mut project,
        );
        let display = |id: FileId| loader.rel_of(id).unwrap_or_default();
        let frozen = |_: &Scalar, _: &str| None;
        let ctx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let global = global_bindings(&built.cfg, &mut defs, &ctx);
        let mut lists = ListMemo::default();
        let jobs = jobs(&built.cfg)
            .into_iter()
            .map(|(name, job)| {
                let written = written_of(&built, name);
                let scope = job_scope(name, written, job, &global, &mut defs, &ctx, &mut lists);
                (name.to_string(), Rc::new(scope))
            })
            .collect();
        let global = Rc::new(Scope {
            vars: global.vars,
            failed: global.failed,
            fallback: global.fallback,
        });
        Setup {
            built,
            defs,
            global,
            jobs,
        }
    }

    impl Setup {
        fn scan(&self, out: &mut Scan) {
            let mut scope = |job: Option<&str>| match job {
                None => Rc::clone(&self.global),
                Some(j) => Rc::clone(&self.jobs[j]),
            };
            scan(&self.built, &mut scope, &self.defs, out);
        }
    }

    /// `(definition name, its line, occurrence line, what)`, sorted.
    fn rows(s: Setup, out: &Scan) -> Vec<(String, usize, usize, String)> {
        let list = s.defs.into_list();
        let mut rows: Vec<_> = out
            .occ
            .iter()
            .map(|o| {
                let d = &list[o.def.0 as usize];
                (d.name.clone(), d.at.line, o.at.line, o.what.clone())
            })
            .collect();
        rows.sort();
        rows
    }

    fn occs(text: &str) -> Vec<(String, usize, usize, String)> {
        let s = setup(text);
        let mut out = Scan::default();
        s.scan(&mut out);
        rows(s, &out)
    }

    fn row(name: &str, def: usize, at: usize, what: &str) -> (String, usize, usize, String) {
        (name.to_string(), def, at, what.to_string())
    }

    #[test]
    fn occ_script_reads_tag() {
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  script:\n    - echo $TAG\n";
        assert_eq!(occs(text), [row("TAG", 1, 4, "script")]);
    }

    #[test]
    fn occ_rules_if() {
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  rules:\n    - if: $TAG\n  script: [x]\n";
        assert_eq!(occs(text), [row("TAG", 1, 4, "rules")]);
    }

    #[test]
    fn occ_target_not_occurrence() {
        // guard: the image of a job is a use, not an occurrence.
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  image: app:$TAG\n  script: [x]\n";
        assert_eq!(occs(text), []);
    }

    #[test]
    fn occ_variables_not_scanned() {
        // guard: definition values are VD36's, not scalar occurrences (D363).
        let text =
            "variables:\n  TAG: \"1\"\nbuild:\n  variables:\n    IMG: \"x:$TAG\"\n  script: [x]\n";
        assert_eq!(occs(text), []);
    }

    #[test]
    fn occ_hidden_job_not_scanned() {
        // guard: a hidden job runs nowhere; its extenders carry the scalars.
        let text = "variables:\n  TAG: \"1\"\n.tpl:\n  script: [echo $TAG]\n";
        assert_eq!(occs(text), []);
    }

    #[test]
    fn occ_shared_script_binds_per_job() {
        // L4: one anchored list, two jobs, two `TAG`s: one occurrence of each.
        let text = "variables:\n  TAG: g\n.s: &s\n  - echo $TAG\na:\n  script: *s\n\
            b:\n  variables:\n    TAG: b\n  script: *s\n";
        assert_eq!(
            occs(text),
            [row("TAG", 1, 3, "script"), row("TAG", 8, 3, "script")]
        );
    }

    #[test]
    fn occ_alias_fanout_linear() {
        // B1: 2^20 paths through one DAG are one list.
        let dag = alias_dag(20, "t: echo $TAG");
        let text = format!("variables:\n  TAG: x\n{dag}build:\n  script: *l20\n");
        let s = setup(&text);
        steps::budget(2_000);
        let mut out = Scan::default();
        s.scan(&mut out);
        assert_eq!(rows(s, &out).len(), 1);
        // an anchor inside a list and its aliases are separate nodes at one
        // site: one occurrence per (definition, site).
        let text =
            "variables:\n  TAG: x\nbuild:\n  script:\n    - &e echo $TAG\n    - *e\n    - *e\n";
        assert_eq!(occs(text), [row("TAG", 1, 4, "script")]);
    }

    #[test]
    fn occ_rules_variables_value() {
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  rules:\n    - if: $X\n      variables:\n        IMG: \"app:$TAG\"\n  script:\n    - docker push $IMG\n";
        assert_eq!(occs(text), [row("TAG", 1, 6, "rules")]);
    }

    #[test]
    fn occ_matrix_value() {
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  parallel:\n    matrix:\n      - PROVIDER: \"x-$TAG\"\n  script: [x]\n";
        assert_eq!(occs(text), [row("TAG", 1, 5, "parallel")]);
    }

    #[test]
    fn occ_services_variables() {
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  services:\n    - name: db:1\n      variables:\n        V: \"$TAG\"\n  script: [x]\n";
        assert_eq!(occs(text), [row("TAG", 1, 6, "services")]);
    }

    #[test]
    fn occ_conditional_name_reads_fallback() {
        // D377: `TAG` is `Unreadable` in the job (a rule sets it); the shadowed
        // global definition is read whenever the rule does not match. Lane M
        // fills the field (T32a), so it is set by hand here.
        let text = "variables:\n  TAG: \"1\"\nbuild:\n  rules:\n    - if: $X\n      variables:\n        TAG: \"2\"\n  script:\n    - echo $TAG\n";
        let mut s = setup(text);
        let Some(Binding::Def(tag)) = s.global.vars.get("TAG").cloned() else {
            panic!("TAG is not a definition");
        };
        let job = Rc::get_mut(s.jobs.get_mut("build").unwrap()).unwrap();
        assert!(matches!(job.vars["TAG"], Binding::Unreadable(_)));
        job.fallback.insert("TAG".to_string(), tag);
        let mut out = Scan::default();
        s.scan(&mut out);
        assert_eq!(rows(s, &out), [row("TAG", 1, 8, "script")]);
    }

    #[test]
    fn occ_workflow_rules() {
        let text = "variables:\n  TAG: \"1\"\nworkflow:\n  rules:\n    - if: $TAG == \"x\"\n      variables:\n        V: \"$TAG\"\nbuild:\n  script: [x]\n";
        assert_eq!(
            occs(text),
            [row("TAG", 1, 4, "workflow"), row("TAG", 1, 6, "workflow")]
        );
    }

    #[test]
    fn occ_include_rules() {
        let text =
            "variables:\n  X: \"1\"\ninclude:\n  - local: a.yml\n    rules:\n      - if: $X\n";
        assert_eq!(occs(text), [row("X", 1, 5, "include")]);
    }

    #[test]
    fn occ_hidden_top_level_not_scanned() {
        // guard: in agreement with `occ_hidden_job_not_scanned`.
        let text = "variables:\n  TAG: \"1\"\n.tpl:\n  script: [echo $TAG]\n.list: [echo $TAG]\n";
        assert_eq!(occs(text), []);
    }

    #[test]
    fn occ_include_entry_targets_skipped() {
        // guard: the include entries' target positions are uses (rows 37-39).
        let text = "variables:\n  V: \"1\"\n  P: g\n\
            component: $CI_SERVER_FQDN/g/p/n@$V\n\
            include:\n  - project: $P/x\n    ref: $V\n    file: a.yml\n\
            \x20 - component: $CI_SERVER_FQDN/g/p/n@$V\n";
        assert_eq!(occs(text), []);
    }
}

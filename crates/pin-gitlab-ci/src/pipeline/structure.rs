//! Jobs, `extends`, `!reference` and `default:` (V §6.2; D304-D306, D315).

/// The top-level keys that are not jobs ([G4]; §F.7). Shared with `vars`
/// (D309 scope strings), so it lands before the lanes that use it.
pub(crate) const KEYWORDS: [&str; 11] = [
    "default",
    "include",
    "stages",
    "variables",
    "workflow",
    "image",
    "services",
    "cache",
    "before_script",
    "after_script",
    "spec",
];

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use pin_core::origin::{FileId, Skip};
use pin_core::report::ReasonClass;
use pin_core::share::{TEXT_MAX, clip};

use super::budget;
use super::value::{Inherit, MAX_DEPTH, Map, Scalar, Value, deep_merge, inherit};

/// The merged configuration after `extends`, and one error per failing
/// top-level key, in key order (D315).
pub(crate) struct Extended {
    pub config: Map,
    pub errors: Vec<(String, Skip)>,
}

/// Longest `extends` chain allowed, counting the entry itself ([G4]: more than
/// 10 ancestors is an error, so at most 11 entries).
const EXTENDS_MAX: usize = 11;

fn policy(text: String) -> Skip {
    Skip::new(ReasonClass::Policy, text)
}

/// A base's name in an error, one of which every job that names it keeps
/// (D703); a printed reason is cut to as many chars (M4, T43).
fn shown(name: &str) -> String {
    clip(name, TEXT_MAX)
}

/// The bases of an entry (`extends:` a string or a list); `None` without one
/// (a null value has none, as GitLab's `Array(nil)`). An entry that is not a
/// non-empty string scalar is the pipeline error `extends: entry <n> is not a
/// job name` (D372; GitLab reads it as an unknown key). Names are borrowed:
/// an alias repeats a text for a few bytes (D703).
pub(crate) fn bases(m: &Map) -> Option<Result<Vec<&str>, Skip>> {
    Some(written_bases(m)?.map(|bs| bs.into_iter().map(|b| &*b.value).collect()))
}

/// The scalars of `bases`: in a followed file a reason names where a base is
/// written, never the base (D550).
fn written_bases(m: &Map) -> Option<Result<Vec<&Scalar>, Skip>> {
    let entries = match m.get("extends")? {
        Value::Seq(xs) => &xs[..],
        Value::Scalar(s) if s.null => return None,
        v => std::slice::from_ref(v),
    };
    let names = entries.iter().enumerate().map(|(i, x)| match x {
        Value::Scalar(s) if !s.null && !s.value.is_empty() => Ok(&**s),
        _ => Err(policy(format!(
            "extends: entry {} is not a job name",
            i + 1
        ))),
    });
    Some(names.collect())
}

/// Deep merge of two maps, `b` winning (G1).
fn merge(a: &Map, b: &Map) -> Map {
    match deep_merge(
        &Value::Map(Rc::new(a.clone())),
        &Value::Map(Rc::new(b.clone())),
    ) {
        Value::Map(m) => Rc::unwrap_or_clone(m),
        _ => Map::default(),
    }
}

/// The `extends` resolver: [G4]'s checks, with the chain length of each entry
/// computed up front (`hops`, M2) so that a memo hit checks the same limit.
/// `hops` holds each count and whether it is exact (below the room it was
/// counted in) or a lower bound (equal to it).
struct Extender<'a> {
    config: &'a Map,
    hops: HashMap<&'a str, (usize, bool)>,
    memo: HashMap<&'a str, (Map, usize)>,
}

impl<'a> Extender<'a> {
    /// The `extends` entries on the longest chain from `key`, `key` included,
    /// at most `room` (`EXTENDS_MAX + 1` from `resolve`: capped above the
    /// limit). D557: the room shrinks by one per level and the walk stops at
    /// 0 before descending, so it nests at most `room` levels whatever the
    /// chain's length; a lower bound is counted again for a larger room. A
    /// key already on `stack` stops the count.
    fn hops(&mut self, key: &'a str, stack: &mut Vec<&'a str>, room: usize) -> usize {
        if room == 0 {
            return 0;
        }
        if let Some(&(h, exact)) = self.hops.get(key)
            && (exact || h >= room)
        {
            return h.min(room);
        }
        let config = self.config;
        let Some(Value::Map(m)) = config.get(key) else {
            return 0;
        };
        let Some(Ok(bs)) = bases(m) else { return 0 };
        if stack.contains(&key) {
            return 0;
        }
        stack.push(key);
        let deepest = bs.iter().map(|b| self.hops(b, stack, room - 1)).max();
        stack.pop();
        let h = (deepest.unwrap_or(0) + 1).min(room);
        self.hops.insert(key, (h, h < room));
        h
    }

    /// `key`, the map `v`, with its bases merged in order and then itself.
    /// `ancestors` are the keys above it on the chain. Returns the merged map
    /// and its hop count (0 without `extends`).
    fn resolve(
        &mut self,
        key: &'a str,
        v: &'a Map,
        ancestors: &[&'a str],
    ) -> Result<(Map, usize), Skip> {
        let Some(written) = written_bases(v) else {
            return Ok((v.clone(), 0));
        };
        let written = written?;
        let config = self.config;
        if let Some((m, h)) = self.memo.get(key) {
            let (m, h) = (m.clone(), *h);
            if ancestors.len() + h > EXTENDS_MAX {
                return Err(policy(
                    "extends: nesting too deep (more than 11 levels)".into(),
                ));
            }
            return Ok((m, h));
        }
        for s in &written {
            if config.get(&s.value).is_none() {
                return Err(policy(match s.followed_at() {
                    Some(at) => format!("extends: entry at {at} is not defined"),
                    None => format!("extends: {} is not defined", shown(&s.value)),
                }));
            }
        }
        let bs: Vec<&str> = written.into_iter().map(|s| &*s.value).collect();
        for &b in &bs {
            if !matches!(config.get(b), Some(Value::Map(_))) {
                return Err(policy(format!("extends: {} is not a mapping", shown(b))));
            }
        }
        let h = self.hops(key, &mut Vec::new(), EXTENDS_MAX + 1);
        if ancestors.len() + h > EXTENDS_MAX {
            return Err(policy(
                "extends: nesting too deep (more than 11 levels)".into(),
            ));
        }
        if let Some(i) = ancestors.iter().position(|a| *a == key) {
            let path = ancestors[i..].iter().chain([&key]);
            let path: Vec<String> = path.map(|k| shown(k)).collect();
            return Err(policy(format!(
                "extends: circular dependency ({})",
                path.join(" -> ")
            )));
        }
        let mut next = ancestors.to_vec();
        next.push(key);
        let mut merged = Map::default();
        for b in bs {
            if let Some(Value::Map(bm)) = config.get(b) {
                let (bv, _) = self.resolve(b, bm, &next)?;
                merged = merge(&merged, &bv);
            }
        }
        merged = merge(&merged, v);
        self.memo.insert(key, (merged.clone(), h));
        Ok((merged, h))
    }
}

/// `extends` applied to every top-level map that has one, in key order (D315).
pub(crate) fn extend_all(config: &Map) -> Extended {
    let mut ext = Extender {
        config,
        hops: HashMap::new(),
        memo: HashMap::new(),
    };
    let mut out = config.clone();
    let mut errors = Vec::new();
    for (key, v) in config.entries() {
        let k = &**key;
        let Value::Map(m) = v else { continue };
        if KEYWORDS.contains(&k) && k != "variables" {
            // D372: GitLab's `allowed_keys` reject `extends` in any other keyword.
            if m.get("extends").is_some() {
                let text = format!("{k}: extends is not allowed in this keyword");
                errors.push((k.to_string(), policy(text)));
            }
            continue;
        }
        if bases(m).is_none() {
            continue;
        }
        match ext.resolve(k, m, &[]) {
            Ok((merged, _)) => out.insert(Rc::clone(key), Value::Map(Rc::new(merged))),
            Err(e) => errors.push((k.to_string(), e)),
        }
    }
    Extended {
        config: out,
        errors,
    }
}

/// Longest chain of nested `!reference`s (V §6.2).
const REFERENCE_MAX: usize = 10;

/// Resolution steps per pipeline (D318): every reference resolved and every
/// node visited below a reference, memo hits included. A hostile-input cap:
/// references that fan out over distinct paths make b^10 chains that fail
/// (6^10 in 420 lines), and a failure is memoised only per chain. Honest
/// configurations stay far below it (`reference_steps_realistic`).
const REFERENCE_STEPS: usize = 100_000;

/// `!reference` resolved in the extended configuration `ext`: every
/// reference becomes its target, resolved in turn. A failure is a `Broken`
/// value in place of the reference (D305).
#[cfg(test)]
pub(crate) fn resolve_refs(config: &Map) -> Map {
    resolve_counted(config).0
}

/// `resolve_refs`, and the sites of the scalars a reference reached (R-4).
pub(crate) fn resolve_reached(config: &Map) -> (Map, HashSet<(FileId, usize)>) {
    let (out, _, reached) = resolve_counted(config);
    (out, reached)
}

/// `resolve_refs`, the resolution steps it took (D318), and what it reached.
fn resolve_counted(config: &Map) -> (Map, usize, HashSet<(FileId, usize)>) {
    let mut refs = Refs {
        ext: config,
        paths: HashMap::new(),
        memo: HashMap::new(),
        failed: HashMap::new(),
        chain: Vec::new(),
        broke: false,
        steps: 0,
        reached: HashSet::new(),
        marked: HashSet::new(),
        depth: 1,
    };
    let mut out = Map::default();
    for (k, v) in config.entries() {
        out.insert(Rc::clone(k), refs.walk(v).0);
    }
    (out, refs.steps, refs.reached)
}

/// The value at `path` in `config`: every step a map key, `None` on a miss.
pub(super) fn dig<'a>(config: &'a Map, path: &[String]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut cur = config.get(first)?;
    for seg in rest {
        let Value::Map(m) = cur else { return None };
        cur = m.get(seg)?;
    }
    Some(cur)
}

/// The references being resolved, outermost first, each by its number in
/// `Refs::paths`: every failed node below keeps a chain (D703).
type Chain = Vec<usize>;

/// The reference resolver. `memo` is keyed by the address of a map or
/// sequence of the input (aliases share it, so they share the output), and
/// holds `(value, depth)`: `depth` counts the references nested in the value.
/// `failed` holds the values with a failure, keyed by address and chain (the
/// only state they depend on), so a shared subtree that fails is also walked
/// once per chain (§K R4). `broke` is set when a failure was produced under
/// the current node. `steps` counts against `REFERENCE_STEPS` (D318). Both
/// memos also hold the value's height (D555).
struct Refs<'a> {
    ext: &'a Map,
    /// The paths of the references met, numbered.
    paths: HashMap<&'a [String], usize>,
    memo: HashMap<*const (), (Value, usize, usize)>,
    failed: HashMap<(*const (), Chain), (Value, usize, usize)>,
    chain: Chain,
    broke: bool,
    steps: usize,
    /// R-4 (D384): the sites of the scalars of every resolved target.
    reached: HashSet<(FileId, usize)>,
    /// The output nodes `reached` holds the scalars of.
    marked: HashSet<*const ()>,
    /// D555: the output collections above the node being walked (the
    /// configuration's own is 1); no output collection ends past
    /// `value::MAX_DEPTH`.
    depth: usize,
}

impl<'a> Refs<'a> {
    /// `v` with its references resolved, its depth and its height (the
    /// collections on its longest path). A memo hit is used only when
    /// `chain + depth` stays within the limit (M2); a value with a failure
    /// goes to `failed`, and a hit there sets `broke`. D555: a collection that
    /// would end past `MAX_DEPTH` levels is a failure, checked before the walk
    /// descends and on every hit (a memoised value may be reused deeper).
    fn walk(&mut self, v: &'a Value) -> (Value, usize, usize) {
        #[cfg(test)]
        super::value::steps::tick();
        let key = match v {
            // T45: past the budget the result is discarded; copy nothing.
            _ if budget::over() => return (v.clone(), 0, 0),
            Value::Map(m) => Rc::as_ptr(m) as *const (),
            Value::Seq(xs) => Rc::as_ptr(xs) as *const (),
            Value::Reference(r) => return self.reference(&r.0, r.1.as_deref()),
            _ => return (v.clone(), 0, 0),
        };
        if !self.chain.is_empty() && self.over_budget() {
            return self.too_large();
        }
        let c = self.chain.len();
        let room = MAX_DEPTH.saturating_sub(self.depth);
        if let Some((out, d, h)) = self
            .memo
            .get(&key)
            .filter(|(_, d, _)| c + d <= REFERENCE_MAX)
        {
            return match *h <= room {
                true => (out.clone(), *d, *h),
                false => self.too_deep(),
            };
        }
        let fkey = (key, self.chain.clone());
        if let Some((out, d, h)) = self.failed.get(&fkey) {
            self.broke = true;
            return match *h <= room {
                true => (out.clone(), *d, *h),
                false => self.too_deep(),
            };
        }
        if room == 0 {
            return self.too_deep();
        }
        let before = std::mem::replace(&mut self.broke, false);
        let (mut d, mut h) = (0, 0);
        self.depth += 1;
        let out = match v {
            Value::Map(m) => {
                let mut n = Map::default();
                for (k, w) in m.entries() {
                    let (x, dx, hx) = self.walk(w);
                    (d, h) = (d.max(dx), h.max(hx));
                    n.insert(Rc::clone(k), x);
                }
                Value::Map(Rc::new(n))
            }
            Value::Seq(xs) => {
                let mut items = Vec::with_capacity(xs.len());
                for w in xs.iter() {
                    let (x, dx, hx) = self.walk(w);
                    (d, h) = (d.max(dx), h.max(hx));
                    items.push(x);
                }
                Value::Seq(Rc::new(items))
            }
            _ => v.clone(),
        };
        self.depth -= 1;
        let h = h + 1;
        let failed = self.broke;
        self.broke = before || failed;
        if failed {
            self.failed.insert(fkey, (out.clone(), d, h));
        } else {
            self.memo.insert(key, (out.clone(), d, h));
        }
        (out, d, h)
    }

    /// The target of a reference, resolved with the reference on the chain.
    /// A failure inside the target is reported where it happens (innermost).
    /// A reference in a followed file is named by `at` (`<label>:<line>`,
    /// D550), never by its names.
    fn reference(&mut self, p: &'a [String], at: Option<&str>) -> (Value, usize, usize) {
        if self.over_budget() {
            return self.too_large();
        }
        // Aliases repeat a reference, so its failure is cut as printed (D706).
        let shown = || match at {
            Some(at) => format!(" at {}", shown(at)),
            None => format!(": [{}]", shown(&p.join(", "))),
        };
        if p.is_empty() {
            return self.broken(&shown(), "is not valid");
        }
        let next = self.paths.len();
        let path = *self.paths.entry(p).or_insert(next);
        if self.chain.contains(&path) {
            return self.broken(&shown(), "is part of a circular chain");
        }
        let ext = self.ext;
        let target = match dig(ext, p) {
            Some(Value::Scalar(s)) if s.null || s.is_false() => None,
            t => t,
        };
        let Some(target) = target else {
            return self.broken(&shown(), "not found");
        };
        let c = self.chain.len();
        // D557: the limit is checked before descending, so the walk nests at
        // most `REFERENCE_MAX` references whatever the chain's length; a
        // reference this deep would end past the limit whatever its target.
        if c >= REFERENCE_MAX {
            return self.broken(&shown(), "nests more than 10 levels");
        }
        self.chain.push(path);
        let before = std::mem::replace(&mut self.broke, false);
        let (val, dt, h) = self.walk(target);
        self.mark(&val);
        self.chain.pop();
        let inner = self.broke;
        self.broke = before || inner;
        if inner {
            return (val, 0, h);
        }
        let d = dt + 1;
        if c + d > REFERENCE_MAX {
            return self.broken(&shown(), "nests more than 10 levels");
        }
        (val, d, h)
    }

    /// The scalars of `v` into `reached`, each output node once (so within
    /// the nodes `walk` built).
    fn mark(&mut self, v: &Value) {
        let key = match v {
            Value::Scalar(s) => {
                self.reached.insert((s.site.file, s.site.span.start));
                return;
            }
            Value::Map(m) => Rc::as_ptr(m) as *const (),
            Value::Seq(xs) => Rc::as_ptr(xs) as *const (),
            _ => return,
        };
        if !self.marked.insert(key) {
            return;
        }
        match v {
            Value::Map(m) => m.iter().for_each(|(_, w)| self.mark(w)),
            Value::Seq(xs) => xs.iter().for_each(|w| self.mark(w)),
            _ => {}
        }
    }

    fn broken(&mut self, path: &str, why: &str) -> (Value, usize, usize) {
        self.broke = true;
        let skip = policy(format!("!reference{path} {why}"));
        (Value::Broken(Rc::new(skip)), 0, 0)
    }

    /// D555: the failure in place of a collection that would end past
    /// `MAX_DEPTH` levels; it names no reference (a memoised value may be
    /// reused deeper than where its references were resolved).
    fn too_deep(&mut self) -> (Value, usize, usize) {
        self.broke = true;
        let text = format!("!reference resolution nests deeper than {MAX_DEPTH} levels");
        (Value::Broken(Rc::new(policy(text))), 0, 0)
    }

    /// Counts one resolution step; `true` past the cap (D318).
    fn over_budget(&mut self) -> bool {
        self.steps += 1;
        self.steps > REFERENCE_STEPS
    }

    /// The failure past the cap: returned at once, nothing more is walked, so
    /// the work after the cap stays bounded (D318).
    fn too_large(&mut self) -> (Value, usize, usize) {
        self.broke = true;
        let skip = policy("!reference resolution too large".into());
        (Value::Broken(Rc::new(skip)), 0, 0)
    }
}

/// The first `Broken` of a resolved configuration, in GitLab's order: maps in
/// key order, sequences in order, depth first (M3). Call it on `resolve_refs`
/// output, before `apply_default` (which would copy a `default:` failure into
/// every job). A map or sequence shared by aliases is walked once (§K R4): a
/// first visit that found nothing finds nothing later, so the order holds.
pub(crate) fn first_broken(cfg: &Map) -> Option<Skip> {
    let mut seen = HashSet::new();
    cfg.iter().find_map(|(_, v)| first_in(v, &mut seen))
}

fn first_in(v: &Value, seen: &mut HashSet<*const ()>) -> Option<Skip> {
    #[cfg(test)]
    super::value::steps::tick();
    match v {
        Value::Broken(s) => Some((**s).clone()),
        Value::Map(m) if seen.insert(Rc::as_ptr(m) as *const ()) => {
            m.iter().find_map(|(_, w)| first_in(w, seen))
        }
        Value::Seq(xs) if seen.insert(Rc::as_ptr(xs) as *const ()) => {
            xs.iter().find_map(|w| first_in(w, seen))
        }
        _ => None,
    }
}

/// Whether a value is null (GitLab reads it as unspecified, L3).
fn is_null(v: &Value) -> bool {
    matches!(v, Value::Scalar(s) if s.null)
}

/// `default:` for `image` and `services` (D306): a job that is not a trigger
/// job and has no such key (or a null one) takes `default.<key>`, else the
/// top-level `<key>`, when `inherit:default` allows it.
pub(crate) fn apply_default(config: &mut Map) {
    let default = match config.get("default") {
        Some(Value::Map(d)) => Some(Rc::clone(d)),
        _ => None,
    };
    let names: Vec<String> = jobs(config).iter().map(|(k, _)| k.to_string()).collect();
    for name in names {
        // T45: past the budget the result is discarded; copy no more jobs.
        if budget::over() {
            return;
        }
        let Some(Value::Map(job)) = config.get(&name) else {
            continue;
        };
        if job.get("trigger").is_some() {
            continue;
        }
        let mut job = Map::clone(job);
        for key in ["image", "services"] {
            if job.get(key).is_some_and(|v| !is_null(v)) {
                continue;
            }
            let allowed = match inherit(&job, "default") {
                Inherit::All => true,
                Inherit::Nothing => false,
                Inherit::Only(names) => names.contains(key),
            };
            if !allowed {
                continue;
            }
            let src = default
                .as_deref()
                .and_then(|d| d.get(key))
                .or_else(|| config.get(key))
                .filter(|v| !is_null(v))
                .cloned();
            if let Some(v) = src {
                job.insert(key, v);
            }
        }
        config.insert(name, Value::Map(Rc::new(job)));
    }
}

/// Whether a trigger job forwards its YAML variables to the pipelines it starts
/// (`trigger:forward:yaml_variables`, default `true`; V §6.3 VD19, D365).
pub(crate) fn forwards_variables(job: &Map) -> bool {
    let Some(Value::Map(t)) = job.get("trigger") else {
        return true;
    };
    match t.get("forward") {
        Some(Value::Map(f)) => {
            !matches!(f.get("yaml_variables"), Some(Value::Scalar(s)) if s.is_false())
        }
        _ => true,
    }
}

/// The local `trigger: include:` scalars of a job, as written.
pub(crate) fn trigger_paths(job: &Map) -> impl Iterator<Item = &Rc<Scalar>> {
    let include = match job.get("trigger") {
        Some(Value::Map(t)) => t.get("include"),
        _ => None,
    };
    let items = match include {
        Some(Value::Seq(xs)) => &xs[..],
        Some(v) => std::slice::from_ref(v),
        None => &[],
    };
    items.iter().filter_map(include_local)
}

/// The project of a downstream trigger: `trigger: group/p` or `trigger: {project: group/p}`.
pub(crate) fn trigger_project(job: &Map) -> Option<Rc<Scalar>> {
    let v = match job.get("trigger")? {
        Value::Map(t) => t.get("project")?,
        other => other,
    };
    match v {
        Value::Scalar(s) if !s.null => Some(Rc::clone(s)),
        _ => None,
    }
}

/// One `include:` item: a string, or a map with `local`.
fn include_local(v: &Value) -> Option<&Rc<Scalar>> {
    let v = match v {
        Value::Map(m) => m.get("local")?,
        other => other,
    };
    match v {
        Value::Scalar(s) if !s.null => Some(s),
        _ => None,
    }
}

/// The local targets of every job's `trigger: include:` (child pipelines),
/// read as they are asked for: aliases and `extends` repeat a text, and a
/// whole list, for a few bytes (D703).
pub(crate) fn child_paths(config: &Map) -> impl Iterator<Item = &str> {
    let paths = |(_, job)| trigger_paths(job).map(|s| &*s.value);
    jobs(config).into_iter().flat_map(paths)
}

/// The jobs: keys that are not keywords and not hidden, with a map value, in
/// config order.
pub(crate) fn jobs(config: &Map) -> Vec<(&str, &Map)> {
    config
        .iter()
        .filter_map(|(k, v)| match v {
            Value::Map(m) if !KEYWORDS.contains(&k) && !k.starts_with('.') => Some((k, &**m)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::value::{alias_dag, parse_map, steps};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    const NEST: &str = "extends: nesting too deep (more than 11 levels)";

    fn cfg(text: &str) -> Map {
        parse_map(text)
    }

    fn children(config: &Map) -> Vec<&str> {
        child_paths(config).collect()
    }

    /// The value at `path`, `None` when missing.
    fn at<'a>(m: &'a Map, path: &[&str]) -> Option<&'a Value> {
        let (first, rest) = path.split_first()?;
        let mut cur = m.get(first)?;
        for k in rest {
            let Value::Map(x) = cur else { return None };
            cur = x.get(k)?;
        }
        Some(cur)
    }

    /// A scalar's text, or the debug form of another value.
    fn text(m: &Map, path: &[&str]) -> String {
        match at(m, path) {
            Some(Value::Scalar(s)) => s.value.clone(),
            Some(other) => format!("{other:?}"),
            None => "<missing>".into(),
        }
    }

    fn error_of<'a>(ext: &'a Extended, key: &str) -> Option<&'a str> {
        ext.errors
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, e)| &*e.text)
    }

    /// `j` extends a chain of `n` hops (`n` entries with `extends`); the leaf
    /// is `.l<n>` with `X: leaf`. `bases_first` writes the bases before the job.
    fn chain(n: usize, bases_first: bool) -> String {
        let mut hidden: Vec<String> = (1..n)
            .map(|i| format!(".l{i}:\n  extends: .l{}\n", i + 1))
            .collect();
        hidden.push(format!(".l{n}:\n  X: leaf\n"));
        let job = "j:\n  extends: .l1\n".to_string();
        if bases_first {
            hidden.reverse();
            hidden.push(job);
            hidden.concat()
        } else {
            let mut all = vec![job];
            all.extend(hidden);
            all.concat()
        }
    }

    #[test]
    fn jobs_skip_keywords_and_hidden() {
        let m = cfg(
            "z:\n  script: x\n.h:\n  script: x\nstages: [s]\nj: {script: y}\nimage: alpine\nk: plain\n",
        );
        let names: Vec<&str> = jobs(&m).iter().map(|(k, _)| *k).collect();
        assert_eq!(names, ["z", "j"]);
    }

    #[test]
    fn extends_bases_in_order_job_wins() {
        let m = cfg(
            ".a: {K: a}\n.b: {K: b, L: b}\nj: {extends: [.a, .b], K: job}\nk: {extends: [.a, .b]}\n",
        );
        let ext = extend_all(&m);
        assert_eq!(text(&ext.config, &["j", "K"]), "job");
        assert_eq!(text(&ext.config, &["k", "K"]), "b");
        assert_eq!(text(&ext.config, &["k", "L"]), "b");
    }

    #[test]
    fn extends_recursive() {
        let m = cfg(".a: {extends: .b, A: a}\n.b: {B: b}\nj: {extends: .a}\n");
        let ext = extend_all(&m);
        assert!(ext.errors.is_empty(), "{:?}", ext.errors);
        assert_eq!(text(&ext.config, &["j", "A"]), "a");
        assert_eq!(text(&ext.config, &["j", "B"]), "b");
    }

    #[test]
    fn extends_unknown_and_not_mapping() {
        let m = cfg("j1: {extends: .nope}\n.s: plain\nj2: {extends: .s}\n");
        let ext = extend_all(&m);
        assert_eq!(error_of(&ext, "j1"), Some("extends: .nope is not defined"));
        assert_eq!(error_of(&ext, "j2"), Some("extends: .s is not a mapping"));
    }

    #[test]
    fn extends_circular() {
        let m = cfg(".a: {extends: .b}\n.b: {extends: .a}\nj2: {extends: .a}\n");
        let ext = extend_all(&m);
        assert_eq!(
            error_of(&ext, "j2"),
            Some("extends: circular dependency (.a -> .b -> .a)")
        );
    }

    /// D557 (guard): a walk stopped at the limit leaves lower bounds only; a
    /// key further down the chain keeps its exact count, in either order.
    #[test]
    fn extends_long_chain_lower_keys_resolve() {
        for bases_first in [false, true] {
            let ext = extend_all(&cfg(&chain(16, bases_first)));
            let mut failed: Vec<&str> = ext.errors.iter().map(|(k, _)| k.as_str()).collect();
            failed.sort();
            assert_eq!(failed, [".l1", ".l2", ".l3", ".l4", "j"], "{bases_first}");
            assert!(ext.errors.iter().all(|(_, e)| e.text == NEST));
            assert_eq!(text(&ext.config, &[".l5", "X"]), "leaf", "{bases_first}");
        }
    }

    #[test]
    fn extends_eleven_levels_ok_twelve_not() {
        let ok = extend_all(&cfg(&chain(11, false)));
        assert!(ok.errors.is_empty(), "{:?}", ok.errors);
        assert_eq!(text(&ok.config, &["j", "X"]), "leaf");
        let bad = extend_all(&cfg(&chain(12, false)));
        assert_eq!(error_of(&bad, "j"), Some(NEST));
    }

    #[test]
    fn extends_nesting_order_independent() {
        for first in [true, false] {
            let ok = extend_all(&cfg(&chain(11, first)));
            assert!(ok.errors.is_empty(), "bases_first={first}: {:?}", ok.errors);
            let bad = extend_all(&cfg(&chain(12, first)));
            assert_eq!(error_of(&bad, "j"), Some(NEST), "bases_first={first}");
        }
    }

    fn broken_text(m: &Map, path: &[&str]) -> Option<String> {
        match at(m, path) {
            Some(Value::Broken(s)) => Some(s.text.to_string()),
            _ => None,
        }
    }

    /// `j.image` references a chain of `n` references in all (the first is
    /// `j.image`); the leaf is `.r<n>.X: leaf`. `bases_first` reverses the order.
    fn ref_chain(n: usize, bases_first: bool) -> String {
        let mut hidden: Vec<String> = (1..n)
            .map(|i| format!(".r{i}:\n  X: !reference [.r{}, X]\n", i + 1))
            .collect();
        hidden.push(format!(".r{n}:\n  X: leaf\n"));
        let job = "j:\n  image: !reference [.r1, X]\n".to_string();
        if bases_first {
            hidden.reverse();
            hidden.push(job);
            hidden.concat()
        } else {
            let mut all = vec![job];
            all.extend(hidden);
            all.concat()
        }
    }

    /// `.r0.k` nests `n` sequences around `x`; `j.v` references `.r0`, so
    /// the resolved `j.v` ends `n + 3` levels deep.
    fn ref_deep(n: usize) -> String {
        format!(
            ".r0:\n  k:\n    {}x\nj:\n  v: !reference [.r0]\n",
            "- ".repeat(n)
        )
    }

    /// V1e1a.T29l (D555): a reference whose resolution would end past 256
    /// levels is `Broken`, value-free; at 256 it resolves.
    #[test]
    fn reference_nesting_capped() {
        let ok = resolve_refs(&cfg(&ref_deep(253)));
        assert!(matches!(at(&ok, &["j", "v"]), Some(Value::Map(_))));
        let deep = resolve_refs(&cfg(&ref_deep(254)));
        let want = "!reference resolution nests deeper than 256 levels";
        assert_eq!(broken_text(&deep, &["j", "v"]).as_deref(), Some(want));
        assert_eq!(
            first_broken(&deep).map(|s| s.text.to_string()).as_deref(),
            Some(want)
        );
    }

    #[test]
    fn reference_resolves_to_site() {
        let m = cfg(".v:\n  IMG: alpine:3\nj:\n  image: !reference [.v, IMG]\n");
        let r = resolve_refs(&m);
        let Some(Value::Scalar(got)) = at(&r, &["j", "image"]) else {
            panic!("{:?}", at(&r, &["j", "image"]));
        };
        let Some(Value::Scalar(orig)) = at(&m, &[".v", "IMG"]) else {
            panic!("no IMG");
        };
        assert_eq!(got.value, "alpine:3");
        assert_eq!(got.site.line, 1);
        assert!(Rc::ptr_eq(got, orig));
    }

    #[test]
    fn reference_after_extends() {
        let m = cfg(
            ".a:\n  variables:\n    IMG: a:1\n.b:\n  extends: .a\nj:\n  image: !reference [.b, variables, IMG]\n",
        );
        let r = resolve_refs(&extend_all(&m).config);
        assert_eq!(text(&r, &["j", "image"]), "a:1");
    }

    #[test]
    fn reference_yaml11_false_is_not_found() {
        // L2: Psych reads a plain `no` as false, so the target is not found.
        let m = cfg(".v:\n  F: no\nj:\n  image: !reference [.v, F]\n");
        assert_eq!(
            broken_text(&resolve_refs(&m), &["j", "image"]),
            Some("!reference: [.v, F] not found".to_string())
        );
    }

    #[test]
    fn first_broken_is_preorder() {
        // GitLab's resolver walks maps in insertion order, sequences in order:
        // the first failure is `z`'s first item, not `a`.
        let m = cfg("z:\n  - !reference [.n1]\n  - !reference [.n2]\na: !reference [.n3]\n");
        let r = resolve_refs(&m);
        assert_eq!(
            first_broken(&r).map(|s| s.text.into_owned()),
            Some("!reference: [.n1] not found".to_string())
        );
    }

    #[test]
    fn first_broken_before_default() {
        // Walk before `apply_default`: job1 would copy `default`'s broken image
        // and report `.missing` first, but GitLab reports `.nope` (job2).
        let m = cfg(
            "job1:\n  script: [x]\njob2:\n  image: !reference [.nope]\n  script: [x]\ndefault:\n  image: !reference [.missing]\n",
        );
        let mut r = resolve_refs(&m);
        assert_eq!(
            first_broken(&r).map(|s| s.text.into_owned()),
            Some("!reference: [.nope] not found".to_string())
        );
        apply_default(&mut r);
        assert_eq!(
            first_broken(&r).map(|s| s.text.into_owned()),
            Some("!reference: [.missing] not found".to_string()),
            "after apply_default the walk would see the wrong failure"
        );
    }

    #[test]
    fn reference_not_found_and_null() {
        let m = cfg(
            ".v:\n  A:\n  F: false\n  S: s\nj1:\n  image: !reference [.nope, X]\nj2:\n  image: !reference [.v, A]\nj3:\n  image: !reference [.v, F]\nj4:\n  image: !reference [.v, S, X]\n",
        );
        let r = resolve_refs(&m);
        for (job, path) in [
            ("j1", "[.nope, X]"),
            ("j2", "[.v, A]"),
            ("j3", "[.v, F]"),
            ("j4", "[.v, S, X]"),
        ] {
            assert_eq!(
                broken_text(&r, &[job, "image"]),
                Some(format!("!reference: {path} not found")),
                "{job}"
            );
        }
    }

    #[test]
    fn reference_circular() {
        let m = cfg(".v:\n  X: !reference [.v, X]\nj:\n  image: !reference [.v, X]\n");
        let r = resolve_refs(&m);
        assert_eq!(
            broken_text(&r, &["j", "image"]),
            Some("!reference: [.v, X] is part of a circular chain".into())
        );
    }

    #[test]
    fn reference_nesting_ten_ok_eleven_broken() {
        let ok = resolve_refs(&cfg(&ref_chain(10, false)));
        assert_eq!(text(&ok, &["j", "image"]), "leaf");
        let bad = resolve_refs(&cfg(&ref_chain(11, false)));
        assert!(
            broken_text(&bad, &["j", "image"])
                .is_some_and(|t| t.ends_with("nests more than 10 levels")),
            "{:?}",
            broken_text(&bad, &["j", "image"])
        );
    }

    #[test]
    fn reference_nesting_order_independent() {
        for first in [true, false] {
            let ok = resolve_refs(&cfg(&ref_chain(10, first)));
            assert_eq!(text(&ok, &["j", "image"]), "leaf", "bases_first={first}");
            let bad = resolve_refs(&cfg(&ref_chain(11, first)));
            assert!(
                broken_text(&bad, &["j", "image"])
                    .is_some_and(|t| t.ends_with("nests more than 10 levels")),
                "bases_first={first}"
            );
        }
    }

    #[test]
    fn reference_memo_keeps_sharing() {
        let m = cfg(".d: &d\n  X: !reference [.v, Y]\n.v:\n  Y: y\na: *d\nb: *d\n");
        let r = resolve_refs(&m);
        match (at(&r, &["a"]), at(&r, &["b"])) {
            (Some(Value::Map(x)), Some(Value::Map(y))) => assert!(Rc::ptr_eq(x, y)),
            other => panic!("{other:?}"),
        }
        assert_eq!(text(&r, &["a", "X"]), "y");
    }

    #[test]
    fn reference_memo_hit_rechecks_depth() {
        // `.m` (depth 10) is walked first at chain 0 and memoised; `j` reaches
        // it again through a reference at chain 1, where the limit is exceeded.
        let mut text = String::from(
            ".m: &m\n  X: !reference [.r1, X]\n.pt: *m\nj:\n  image: !reference [.pt]\n",
        );
        for i in 1..10 {
            text += &format!(".r{i}:\n  X: !reference [.r{}, X]\n", i + 1);
        }
        text += ".r10:\n  X: leaf\n";
        let r = resolve_refs(&cfg(&text));
        assert!(
            broken_text(&r, &["j", "image", "X"])
                .is_some_and(|t| t.ends_with("nests more than 10 levels")),
            "{:?}",
            at(&r, &["j", "image", "X"])
        );
    }

    #[test]
    fn first_broken_alias_dag_is_linear() {
        // §K R4: an unused 40-level alias DAG (2^40 paths) and no failure.
        let r = resolve_refs(&cfg(&(alias_dag(40, "x: y") + "j:\n  script: [x]\n")));
        steps::budget(10_000);
        assert!(first_broken(&r).is_none());
    }

    /// `b` hidden keys on each of 10 levels; every key of level `i` references
    /// all `b` keys of level `i + 1`, and level 10 does not exist. Every chain
    /// of references is a distinct path: b^10 chains, all failing.
    fn reference_fan_out(b: usize) -> String {
        let mut t = String::new();
        for i in 0..10 {
            for j in 0..b {
                t += &format!(".n{i}x{j}:\n");
                for k in 0..b {
                    t += &format!("  r{k}: !reference [.n{}x{k}]\n", i + 1);
                }
            }
        }
        t
    }

    /// The texts of every `Broken` in `m`, each shared node visited once.
    fn broken_texts(m: &Map) -> BTreeSet<String> {
        fn go(v: &Value, seen: &mut HashSet<*const ()>, out: &mut BTreeSet<String>) {
            match v {
                Value::Broken(s) => {
                    out.insert(s.text.to_string());
                }
                Value::Map(m) if seen.insert(Rc::as_ptr(m) as *const ()) => {
                    m.iter().for_each(|(_, w)| go(w, seen, out))
                }
                Value::Seq(xs) if seen.insert(Rc::as_ptr(xs) as *const ()) => {
                    xs.iter().for_each(|w| go(w, seen, out))
                }
                _ => {}
            }
        }
        let (mut seen, mut out) = (HashSet::new(), BTreeSet::new());
        m.iter().for_each(|(_, v)| go(v, &mut seen, &mut out));
        out
    }

    #[test]
    fn reference_fan_out_is_bounded() {
        // D318: 6^10 failing chains in 420 lines. The resolution stops at the
        // step cap; the reported failure is still the first one in order.
        steps::budget(150_000);
        let r = resolve_refs(&cfg(&reference_fan_out(6)));
        assert!(broken_texts(&r).contains("!reference resolution too large"));
        assert_eq!(
            first_broken(&r).map(|s| s.text.into_owned()),
            Some("!reference: [.n10x0] not found".to_string())
        );
    }

    #[test]
    fn reference_steps_realistic() {
        // D318: 200 jobs with 3 references each (a script list, a variable, a
        // rules list) take about 1 000 steps, 100 times below the cap.
        let mut t = String::from(
            ".setup:\n  script: [a, b, c]\n.vars:\n  variables:\n    A: \"1\"\n.rules:\n  rules:\n    - if: $X\n    - when: never\n",
        );
        for i in 0..200 {
            t += &format!(
                "job{i}:\n  before_script: !reference [.setup, script]\n  variables:\n    A: !reference [.vars, variables, A]\n  rules: !reference [.rules, rules]\n  script: [x]\n"
            );
        }
        let (r, steps, _) = resolve_counted(&cfg(&t));
        assert!(first_broken(&r).is_none());
        assert_eq!(text(&r, &["job199", "variables", "A"]), "1");
        assert!(steps < REFERENCE_STEPS / 50, "{steps} steps");
    }

    #[test]
    fn failing_reference_in_alias_dag_is_linear() {
        // §K R4: the failure sits under every one of the 2^40 paths.
        steps::budget(10_000);
        let r = resolve_refs(&cfg(&alias_dag(40, "x: !reference [.nope]")));
        let mut path = vec![".l40"];
        path.extend(["a", "b"].repeat(20));
        path.push("x");
        assert_eq!(
            broken_text(&r, &path),
            Some("!reference: [.nope] not found".to_string())
        );
        assert_eq!(
            first_broken(&r).map(|s| s.text.into_owned()),
            Some("!reference: [.nope] not found".to_string())
        );
    }

    fn defaulted(text: &str) -> Map {
        let mut m = extend_all(&cfg(text)).config;
        apply_default(&mut m);
        m
    }

    #[test]
    fn default_fills_missing_image() {
        let m = defaulted("default:\n  image: base:1\nj:\n  script: x\n");
        assert_eq!(text(&m, &["j", "image"]), "base:1");
    }

    #[test]
    fn trigger_job_takes_no_default() {
        let m = defaulted("image: top:1\ndeploy:\n  trigger:\n    include: x.yml\n");
        assert!(at(&m, &["deploy", "image"]).is_none());
    }

    #[test]
    fn default_null_image_takes_default() {
        let m = defaulted("default:\n  image: base:1\nj:\n  image:\n  script: x\n");
        assert_eq!(text(&m, &["j", "image"]), "base:1");
    }

    #[test]
    fn default_not_over_job_or_extends_key() {
        let m = defaulted(
            "default:\n  image: base:1\n.b:\n  image: b:1\nj:\n  extends: .b\n  script: x\nk:\n  image: own:1\n",
        );
        assert_eq!(text(&m, &["j", "image"]), "b:1");
        assert_eq!(text(&m, &["k", "image"]), "own:1");
    }

    #[test]
    fn inherit_default_false_and_list() {
        let m = defaulted(
            "default:\n  image: base:1\n  services: [s:1]\na:\n  inherit:\n    default: false\n  script: x\nb:\n  inherit:\n    default: [services]\n  script: x\n",
        );
        assert!(at(&m, &["a", "image"]).is_none());
        assert!(at(&m, &["a", "services"]).is_none());
        assert!(at(&m, &["b", "image"]).is_none());
        assert!(at(&m, &["b", "services"]).is_some());
    }

    #[test]
    fn top_level_image_is_default() {
        let m = defaulted("image: top:1\nj:\n  script: x\n");
        assert_eq!(text(&m, &["j", "image"]), "top:1");
    }

    #[test]
    fn default_wins_over_top_level() {
        let m = defaulted("image: top:1\ndefault:\n  image: base:1\nj:\n  script: x\n");
        assert_eq!(text(&m, &["j", "image"]), "base:1");
    }

    #[test]
    fn children_forms() {
        let m = cfg(
            "a:\n  trigger:\n    include: x.yml\nb:\n  trigger:\n    include:\n      - y.yml\n      - local: z.yml\nc:\n  trigger:\n    include:\n      local: w.yml\nd:\n  trigger:\n    project: group/p\n",
        );
        assert_eq!(children(&m), ["x.yml", "y.yml", "z.yml", "w.yml"]);
    }
}

//! Occurrences (V §6.7): every read of a definition that is not a target
//! use, including definitions read outside a pulled reference (VD36) and
//! names forwarded to other pipelines (VD19). Bounded (D366).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::Entry};
use std::rc::Rc;

use pin_core::origin::{Composed, DefId, Definition, FileId, Leaf, Occurrence, Site, Use};
use pin_core::plugin::ImagePaths;

use super::entries::{EntryUse, entry_uses};
use super::load::{FileModel, RefTag};
use super::structure::{KEYWORDS, bases, dig, forwards_variables, jobs};
#[cfg(test)]
use super::value::steps;
use super::value::{Inherit, Map, Scalar, Value, inherit};
use super::{Built, Target, budget};
use crate::vars::{Binding, Defs, Scope, Tok, lex};
use pin_core::share::{TEXT_MAX, clip};
use pin_core::text::LineIndex;
use pin_core::yaml::{Doc, PathSeg, Tree};

/// Where a trigger job's `trigger:` leads (§F.9, D365, D371): the child
/// pipeline read, a child that cannot be read and why, or a downstream
/// project (not followed in this version). `followed` (D556): the printed
/// path or project is followed text (its scalar, or a leaf it composes, is
/// a followed file's), so the description leaves it out.
pub(super) enum Child {
    Read(String),
    Unread {
        path: String,
        cause: String,
        followed: bool,
    },
    Downstream {
        project: String,
        followed: bool,
    },
}

/// The steps one project's scan may take (D366 B2); reaching it stops the scan
/// and `close` blocks every definition.
const MAX_OCC_STEPS: usize = 2_000_000;

/// The step cap of a scan started now (T30 M2): [`MAX_OCC_STEPS`] at the
/// default of `limits.project-units`, and above it in proportion (one step per
/// 9.75 units), so that a raised setting lifts the realistic shape (`flat`,
/// §G.4: 0.097 steps per unit) too. One step per 8 units would raise the cap
/// at the default by 22 % and `occdense` to 588 MB of two-model heap (D387).
fn step_cap() -> usize {
    let scaled =
        budget::cap().saturating_mul(MAX_OCC_STEPS) / pin_core::keys::DEFAULT_PROJECT_UNITS;
    MAX_OCC_STEPS.max(scaled)
}

// The step cap of the scans this thread starts; tests lower it (`set_cap`).
#[cfg(test)]
thread_local!(static CAP: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });

/// Lowers the step cap of the scans this thread starts (tests).
#[cfg(test)]
pub(super) fn set_cap(cap: usize) {
    CAP.with(|c| c.set(Some(cap)));
}

/// The rel of a `!reference` binding several conditional files reach: no
/// use's tail lies in it (T26 review F1).
static SEVERAL: &str = "one of several conditionally included files";

/// The `what` of the occurrences that `close` adds when the scan was cut.
const STOPPED: &str = "the occurrence scan stopped at its limit";

/// A text over this many bytes is split into names once ([`Scan::names_in`]).
/// Below it a visit, which costs a step, reads it again: most scalars are
/// short and read once, and an entry costs more than they do.
const LONG_TEXT: usize = 256;

/// The variable names in a text, each once.
type NamesIn = Rc<[Rc<str>]>;

/// What the occurrence scan found so far (§F.9).
pub(super) struct Scan {
    /// The cap of `steps`; a field so that tests can lower it.
    cap: usize,
    /// The scan reached `cap` and stopped.
    cut: bool,
    occ: Vec<Occurrence>,
    /// F → the definitions its value reads, in every scope F is bound in
    /// (B3; fallbacks included, D377).
    reads: BTreeMap<DefId, BTreeSet<DefId>>,
    /// `(definition, site, what)` of the occurrences in `occ`.
    seen: HashSet<(DefId, FileId, usize, String)>,
    /// B1–B3 and forwarding: one per unit of work (D366).
    steps: usize,
    /// The names in the values of definitions (B3, review M3) and in long
    /// texts, by the address of the scalar, which its entry keeps alive.
    /// They depend on the text alone: what a name reads, and whether a
    /// position is a read, is decided per visit (D704). Each is paid for.
    names: HashMap<*const Scalar, (Rc<Scalar>, NamesIn)>,
    /// R-3: `(value site, d, at, what)`, `settle` finds the definition of
    /// `d`'s name there. By id: every use adds one (D703).
    later: Vec<(Site, DefId, Site, String)>,
    /// R-4 (D384): the scalars an alias or `!reference` reached, by site, and
    /// how; `settle` finds the definitions whose value each is.
    indirect: BTreeMap<(FileId, usize), (Site, &'static str)>,
    /// H1 (T22): the use sites that read a conditional binding, and why.
    failed: Vec<((FileId, usize), String)>,
}

impl Default for Scan {
    fn default() -> Self {
        #[cfg(test)]
        let cap = CAP.with(std::cell::Cell::get).unwrap_or_else(step_cap);
        #[cfg(not(test))]
        let cap = step_cap();
        Self {
            cap,
            cut: false,
            occ: Vec::new(),
            reads: BTreeMap::new(),
            seen: HashSet::new(),
            steps: 0,
            names: HashMap::new(),
            later: Vec::new(),
            indirect: BTreeMap::new(),
            failed: Vec::new(),
        }
    }
}

impl Scan {
    /// A scan that stops after `cap` steps.
    #[cfg(test)]
    fn with_cap(cap: usize) -> Self {
        Self {
            cap,
            ..Self::default()
        }
    }

    /// H1 (T22): the use sites that fail, with their reasons, first first.
    pub(super) fn take_failed(&mut self) -> Vec<((FileId, usize), String)> {
        std::mem::take(&mut self.failed)
    }

    /// The scan stopped at its cap or the budget: some uses went unchecked.
    pub(super) fn cut(&self) -> bool {
        self.cut
    }

    /// Stops the scan: the project budget ran out (M2, T43), and `close`
    /// blocks every definition.
    pub(super) fn halt(&mut self) {
        self.cut = true;
    }

    /// One unit of work: a test-budget tick and a step of the cap (D366);
    /// `false` once the cap is reached, and the caller stops.
    fn tick(&mut self) -> bool {
        #[cfg(test)]
        steps::tick();
        self.steps += 1;
        // M2 (T43): the project budget stops the scan too.
        self.cut |= self.steps >= self.cap || budget::over();
        !self.cut
    }

    /// One occurrence of `def` at `at`, once per `(def, site, what)`.
    fn emit(&mut self, def: DefId, at: &Site, what: &str) {
        self.record(def, at, what, false);
    }

    /// S-H1 (T39f): `emit` for a stand-in of readers not modelled (opaque).
    fn emit_opaque(&mut self, def: DefId, at: &Site, what: &str) {
        self.record(def, at, what, true);
    }

    fn record(&mut self, def: DefId, at: &Site, what: &str, opaque: bool) {
        let key = (def, at.file, at.span.start, what.to_string());
        if self.seen.insert(key) {
            budget::spend(budget::occ_units(what.len()));
            let (at, what) = (at.clone(), what.to_string());
            self.occ.push(Occurrence {
                def,
                at,
                what,
                opaque,
            });
        }
    }

    /// R-3 (D368), R-4 (D384): the occurrences `later` and `indirect` hold,
    /// once every pipeline's definitions are known.
    pub(super) fn settle(&mut self, defs: &Defs) {
        for (s, named, at, what) in std::mem::take(&mut self.later) {
            if let Some(d) = defs.find(&s, defs.name(named)) {
                self.emit(d, &at, &what);
            }
        }
        // A definition the pipeline that read the scalar had occurs there already.
        let occurring: HashSet<_> = (self.occ.iter())
            .map(|o| (o.def, o.at.file, o.at.span.start))
            .collect();
        for (site, (at, what)) in std::mem::take(&mut self.indirect) {
            if !self.tick() {
                return;
            }
            for &d in defs.at_site(site) {
                if !occurring.contains(&(d, site.0, site.1)) {
                    self.emit(d, &at, what);
                }
            }
        }
    }

    /// R-4 (D384): a scalar an alias or `!reference` reached, once per site.
    fn reach(&mut self, at: &Site, what: &'static str) {
        let key = (at.file, at.span.start);
        if let std::collections::btree_map::Entry::Vacant(e) = self.indirect.entry(key) {
            budget::spend(budget::copy_units(0));
            e.insert((at.clone(), what));
        }
    }

    /// The variable names in the text of `s`, found once per scalar: aliases,
    /// `extends`, definitions and the lists that read them share one (D704).
    /// Each name kept is paid for by its length, as a key; `None` once the
    /// budget is exceeded. It costs no step: those are for reads.
    fn names_in(&mut self, s: &Rc<Scalar>) -> Option<NamesIn> {
        if let Some((_, names)) = self.names.get(&Rc::as_ptr(s)) {
            return Some(Rc::clone(names));
        }
        let (mut seen, mut names) = (HashSet::new(), Vec::new());
        for name in var_names(&s.value).filter(|name| seen.insert(*name)) {
            if !budget::spend(budget::key_units(name.len())) {
                self.cut = true;
                return None;
            }
            names.push(Rc::from(name));
        }
        let names = NamesIn::from(names);
        let entry = (Rc::clone(s), Rc::clone(&names));
        self.names.insert(Rc::as_ptr(s), entry);
        Some(names)
    }

    /// B3: what each definition bound in `scope` reads there, once per scope
    /// (the caller keeps a scope's `Rc` and passes it once): one step per
    /// name; a value without one costs none (review M3).
    fn reads_in(&mut self, scope: &Scope, defs: &Defs) {
        let bound = scope.vars.values().filter_map(|b| match b {
            Binding::Def(f) => Some(*f),
            _ => None,
        });
        for f in bound.chain(scope.fallback.values().copied()) {
            // M2 (T43): each binding visited spends a unit, plain ones too.
            if !budget::spend(budget::key_units(0)) {
                self.cut = true;
                return;
            }
            let Some(names) = self.names_in(defs.value(f)) else {
                return;
            };
            for name in names.iter() {
                if !self.tick() {
                    return;
                }
                if let Some(d) = read_by(scope, name) {
                    self.reads.entry(f).or_default().insert(d);
                }
            }
        }
    }

    /// Every listed name, bound in `scope`: an occurrence of each definition
    /// it reads (B2: one step per name).
    fn bind(&mut self, names: &[Read], scope: &Scope, what: &str) {
        for r in names {
            if !self.tick() {
                return;
            }
            let read = match &r.what {
                Ref::Name(name) => read_by(scope, name),
                Ref::Def(d) => Some(*d),
            };
            if let Some(d) = read {
                self.emit(d, &r.at, what);
            }
        }
    }
}

/// The variable names in `text` (`$NAME`, `${NAME}` and `%NAME%`), in order.
fn var_names(text: &str) -> impl Iterator<Item = &str> {
    lex(text, true).into_iter().filter_map(|t| match t {
        Tok::Var { name, .. } => Some(&text[name]),
        _ => None,
    })
}

/// The definition `name` reads in `scope`: its binding's, or the one a
/// conditional binding shadows (D377).
fn read_by(scope: &Scope, name: &str) -> Option<DefId> {
    match scope.vars.get(name)? {
        Binding::Def(d) | Binding::Raw(d) => Some(*d),
        Binding::Unreadable(_) => scope.fallback.get(name).copied(),
    }
}

/// What a scalar reads: a name, bound in the scope, or the definition whose
/// value the scalar is (an alias or `!reference` of it, H-1, T45).
#[derive(Clone, PartialEq, Eq, Hash)]
enum Ref {
    Name(Rc<str>),
    Def(DefId),
}

/// A read at a scalar, as the B1 lists hold it.
#[derive(Clone)]
struct Read {
    what: Ref,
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
    seen: HashSet<(FileId, usize, Ref)>,
}

impl Acc {
    fn push(&mut self, r: &Read) {
        if self
            .seen
            .insert((r.at.file, r.at.span.start, r.what.clone()))
        {
            self.list.push(r.clone());
        }
    }

    /// A scalar's `$NAME`, `${NAME}` and `%NAME%` (B1).
    fn scalar(&mut self, s: &Rc<Scalar>, scan: &mut Scan) {
        if !scan.tick() {
            return;
        }
        let names = match s.value.len() > LONG_TEXT {
            true => scan.names_in(s),
            false => Some(var_names(&s.value).map(Rc::from).collect()),
        };
        let Some(names) = names else { return };
        for name in names.iter() {
            self.push(&Read {
                what: Ref::Name(Rc::clone(name)),
                at: s.site.clone(),
            });
        }
    }
}

/// The names of the subtrees of one pipeline, memoised by the address of the
/// node (B1); each entry keeps its node alive, so an address is never reused.
struct Lists<'a> {
    memo: HashMap<(*const (), Pos), (Value, Names)>,
    /// The sites of the pipeline's `image-paths` targets: uses, not reads.
    explicit: &'a BTreeSet<(FileId, usize)>,
    /// The include entries `entry_uses` takes targets of, by the address of
    /// their map: whether the target is `component`, else `project` and `ref`.
    /// Not by the scalar's: entries may share one, a use in one alone (D705).
    targets: HashMap<*const Map, bool>,
    /// The definitions, by value site (H-1, T45).
    defs: &'a Defs,
    /// The sites of the scalars a `!reference` reached (R-4).
    reached: &'a HashSet<(FileId, usize)>,
}

impl<'a> Lists<'a> {
    fn new(explicit: &'a BTreeSet<(FileId, usize)>, defs: &'a Defs, built: &'a Built) -> Self {
        Self {
            memo: HashMap::new(),
            explicit,
            targets: HashMap::new(),
            defs,
            reached: &built.reached,
        }
    }

    /// The position of the value under `key` of the map `of` at `pos`; `None`
    /// skips it (a target, or `inputs`, which T23b binds in every scope).
    fn entry(&self, pos: Pos, key: &str, of: *const Map) -> Option<Pos> {
        let target = |component| self.targets.get(&of) == Some(&component);
        match (pos, key) {
            (Pos::Image, "name") => Some(Pos::Image),
            (Pos::Include, "inputs") => None,
            (Pos::Include, "component") if target(true) => None,
            (Pos::Include, "project" | "ref") if target(false) => None,
            _ => Some(Pos::Plain),
        }
    }

    fn names(&mut self, v: &Value, pos: Pos, scan: &mut Scan) -> Names {
        let key = match v {
            Value::Scalar(s) => {
                let mut acc = Acc::default();
                let site = (s.site.file, s.site.span.start);
                if matches!(pos, Pos::Plain | Pos::Include) && !self.explicit.contains(&site) {
                    acc.scalar(s, scan);
                    // R-4 (D384): a later pipeline may define the scalar.
                    if s.aliased {
                        scan.reach(&s.site, "read through an alias");
                    } else if self.reached.contains(&site) {
                        scan.reach(&s.site, "read through !reference");
                    }
                    // H-1 (T45): a definition's own scalar, outside `variables:`.
                    for &d in self.defs.at_site(site) {
                        let at = s.site.clone();
                        acc.push(&Read {
                            what: Ref::Def(d),
                            at,
                        });
                    }
                } else if pos == Pos::Image && !s.value.contains('$') {
                    // H1 (checkpoint 2b): a literal an alias or `!reference`
                    // puts at an image position is no use (`job_targets`
                    // needs a `$`), yet it reads the definition whose value
                    // it is: an occurrence, so no group writes there.
                    if s.aliased {
                        scan.reach(&s.site, "read through an alias");
                    } else if self.reached.contains(&site) {
                        scan.reach(&s.site, "read through !reference");
                    }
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
        if !scan.tick() {
            return Names::default();
        }
        let mut acc = Acc::default();
        let children: Vec<(Pos, &Value)> = match v {
            Value::Map(m) => m
                .iter()
                .filter_map(|(k, c)| Some((self.entry(pos, k, Rc::as_ptr(m))?, c)))
                .collect(),
            Value::Seq(xs) => xs.iter().map(|c| (item(pos), c)).collect(),
            _ => Vec::new(),
        };
        for (p, c) in children {
            for r in self.names(c, p, scan).iter() {
                if !scan.tick() {
                    return Names::default();
                }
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

/// PI (D385): why each anchored scalar of `m` that an alias reads outside a
/// use position may not be edited, by site ([`alias_facts`]).
pub(super) fn alias_reads(m: &FileModel, out: &mut HashMap<(FileId, usize), String>) {
    let f = clip(&m.display, TEXT_MAX);
    for &(site, line) in &m.facts.alias_reads {
        let why = format!("the reference is also read through an alias at {f}:{line}");
        out.insert((m.id, site), why);
    }
}

/// PI (D385): each anchored scalar of a file that an alias reads outside a use
/// position, as `(its start, the line of the first such alias by offset)`, by
/// start. Each document is walked once, and each anchor's node once per kind
/// of alias position (`at_use`).
pub(super) fn alias_facts(text: &str, docs: &[Doc]) -> Vec<(usize, usize)> {
    let mut first: HashMap<usize, usize> = HashMap::new();
    for doc in docs {
        let Some(root) = &doc.root else { continue };
        // (anchor, the alias's path while it may reach a use, its job key
        // blanked) → first alias.
        let mut aliases: HashMap<(usize, Option<Vec<Seg>>), usize> = HashMap::new();
        visit(root, &mut Vec::new(), false, &mut |t, path| {
            if let Tree::Alias { anchor, span } = t {
                let at = aliases.entry((*anchor, open(path))).or_insert(span.start);
                *at = span.start.min(*at);
            }
        });
        // H2 (T22): first alias first, so a nested anchor's walk is its own.
        let mut aliases: Vec<_> = aliases.into_iter().collect();
        aliases.sort_by_key(|(_, at)| *at);
        let mut deep = Deep::new(root);
        for ((anchor, open), at) in aliases {
            let path = open.unwrap_or(vec![Seg::Item]);
            // H1 (T35a): an alias directly at an include entry's `component`,
            // `project` or `ref` reads its anchor's scalar, which belongs to
            // another entry (or none): a reader, not that scalar's use. H1
            // (T39a): so is an alias at an entry (`- *e`, `<<: *e`), which
            // reads every `component`, `project` and `ref` it reaches (T35c).
            let direct = entry_key(&path) || entry_path(&path);
            deep.enter(anchor, &path, &mut |t, path| {
                #[cfg(test)]
                steps::tick();
                if let Tree::Scalar(s) = t
                    && (direct || at_use(path) != Some(true))
                {
                    let e = first.entry(s.span.start).or_insert(at);
                    *e = at.min(*e);
                }
            });
        }
    }
    let lines = LineIndex::new(text);
    let mut out: Vec<_> = (first.into_iter())
        .map(|(site, at)| (site, lines.line_of(at) + 1))
        .collect();
    out.sort_unstable();
    out
}

/// PI-r (D385): a scalar a `!reference` reads outside a use position: its
/// site, the reader's `(file, offset)` and the reason its use fails.
pub(super) type RefRead = ((FileId, usize), (FileId, usize), String);

/// PI-r (D385): the scalars of `cfg` (`!reference` resolved, before
/// `default:`) that a `!reference` of `models` reads outside a use position,
/// each site with its first reader by `(file, offset)`. Each node is walked
/// once per kind of position (as `alias_reads`), not once per reference.
pub(super) fn reference_reads<'a>(cfg: &'a Map, models: &'a [Rc<FileModel>]) -> Vec<RefRead> {
    let mut tags: Vec<_> = (models.iter())
        .flat_map(|m| m.facts.tags.iter().map(move |t| ((m.id, t.at), m, t)))
        .collect();
    tags.sort_by_key(|t| t.0);
    let (mut seen, mut claimed) = (HashSet::new(), HashSet::new());
    // The line index of the file being read: 16 bytes a line, and the tags
    // come file by file (D709).
    let mut lines: Option<(FileId, LineIndex)> = None;
    let mut out = Vec::new();
    for (by, m, tag) in tags {
        let Some(target) = dig(cfg, &tag.args) else {
            continue;
        };
        let mut path: Vec<Seg<'a>> = tag.path.clone();
        let mut sites = Vec::new();
        read_value(target, &mut path, &mut seen, &mut |s| {
            let site = (s.site.file, s.site.span.start);
            sites.extend(claimed.insert(site).then_some(site));
        });
        if sites.is_empty() {
            continue;
        }
        let index = match &lines {
            Some((of, index)) if *of == m.id => index,
            _ => &lines.insert((m.id, LineIndex::new(&m.text))).1,
        };
        let (f, l) = (clip(&m.display, TEXT_MAX), index.line_of(by.1) + 1);
        let why = format!("the reference is also read through !reference at {f}:{l}");
        out.extend(sites.into_iter().map(|site| (site, by, why.clone())));
    }
    out
}

/// H1 (T26): the sites of the scalars a `!reference` of a conditionally
/// included file reaches, each with that file, or `None` when several such
/// files reach it: a binding the tag puts there exists only when that file's
/// rule matches. Every tag counts (conservative: a binding may come through an
/// alias); each node once per file, one unit each (review F1).
pub(super) fn reference_bindings(
    cfg: &Map,
    models: &[Rc<FileModel>],
    conditional: &BTreeSet<FileId>,
) -> HashMap<(FileId, usize), Option<FileId>> {
    let mut out: HashMap<_, Option<FileId>> = HashMap::new();
    for m in models.iter().filter(|m| conditional.contains(&m.id)) {
        if budget::over() {
            break; // every use fails anyway
        }
        let (mut seen, mut scalars) = (HashSet::new(), 0);
        for args in &m.facts.own_tags {
            let Some(target) = dig(cfg, args) else {
                continue;
            };
            // Below `variables`, no position is a use: every scalar.
            let mut at = vec![Seg::Key("variables")];
            read_value(target, &mut at, &mut seen, &mut |s| {
                scalars += 1;
                let by = out.entry((s.site.file, s.site.span.start));
                let by = by.or_insert(Some(m.id));
                *by = by.filter(|f| *f == m.id);
            });
        }
        budget::spend(seen.len() + scalars);
    }
    out
}

/// The `!reference` tags of a file: at each path they are read at, those its
/// aliases copy them to included (H2, T22; for [`reference_reads`]), and the
/// arguments of each once, at its own place (for [`reference_bindings`]).
pub(super) fn reference_facts(docs: &[Doc]) -> (Vec<RefTag>, Vec<Rc<[String]>>) {
    let (mut tags, mut own) = (Vec::new(), Vec::new());
    // One copy of each tag's arguments, by its offset.
    let mut words: HashMap<usize, Rc<[String]>> = HashMap::new();
    let mut args_of = move |t: &Tree| match t {
        Tree::Tagged {
            tag, args, span, ..
        } if tag == "!reference" => {
            let copy = || args.iter().map(|w| w.value.clone()).collect();
            Some((
                span.start,
                Rc::clone(words.entry(span.start).or_insert_with(copy)),
            ))
        }
        _ => None,
    };
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        let before = own.len();
        visit(root, &mut Vec::new(), false, &mut |t, _| {
            own.extend(args_of(t).map(|(_, args)| args));
        });
        // An alias reaches only nodes of its own document: without a tag there
        // is nothing to follow, and following costs memory per node.
        if own.len() == before {
            continue;
        }
        Deep::new(root).visit(root, &mut Vec::new(), &mut |t, path| {
            if let Some((at, args)) = args_of(t) {
                let path = open(path).unwrap_or(vec![Seg::Item]);
                let path = path.into_iter().map(lasting).collect();
                tags.push(RefTag { at, path, args });
            }
        });
    }
    (tags, own)
}

/// `seg` without the tree's lifetime: an [`open`] path holds no other key than
/// these and the blanked job key ([`at_use`]).
fn lasting(seg: Seg) -> Seg<'static> {
    const KEYS: [&str; 7] = [
        "include",
        "image",
        "name",
        "services",
        "component",
        "project",
        "ref",
    ];
    match seg {
        Seg::Item => Seg::Item,
        Seg::Key(k) => Seg::Key(KEYS.into_iter().find(|s| *s == k).unwrap_or("")),
    }
}

/// `f` on every scalar of `v` (read at `path`) that is not at a use position;
/// each map or sequence once per kind of position (`seen`, as `open`).
fn read_value<'a>(
    v: &'a Value,
    path: &mut Vec<Seg<'a>>,
    seen: &mut HashSet<(*const (), Option<Vec<Seg<'a>>>)>,
    f: &mut dyn FnMut(&Scalar),
) {
    #[cfg(test)]
    steps::tick();
    let at = at_use(path);
    let key = match v {
        Value::Scalar(s) if at != Some(true) => return f(s),
        Value::Map(m) => Rc::as_ptr(m) as *const (),
        Value::Seq(xs) => Rc::as_ptr(xs) as *const (),
        _ => return,
    };
    if !seen.insert((key, at.map(|_| path.clone()))) {
        return;
    }
    let (map, seq) = match v {
        Value::Map(m) => (Some(m), None),
        Value::Seq(xs) => (None, Some(xs)),
        _ => return,
    };
    let keyed = map
        .into_iter()
        .flat_map(|m| m.iter().map(|(k, w)| (Seg::Key(k), w)));
    let items = seq
        .into_iter()
        .flat_map(|xs| xs.iter().map(|w| (Seg::Item, w)));
    for (seg, w) in keyed.chain(items) {
        path.push(seg);
        read_value(w, path, seen, f);
        path.pop();
    }
}

/// The path of a reader at `path` while it may still reach a use position
/// (`at_use`), its job key blanked, so readers of one kind share one walk.
fn open<'t>(path: &[Seg<'t>]) -> Option<Vec<Seg<'t>>> {
    at_use(path).map(|_| {
        let mut open = path.to_vec();
        let top = open.first_mut().filter(|s| **s != Seg::Key("include"));
        top.into_iter().for_each(|s| *s = Seg::Key(""));
        open
    })
}

/// `path` is an include entry's `component`, `project` or `ref` (`at_use`).
fn entry_key(path: &[Seg]) -> bool {
    use Seg::{Item, Key};
    matches!(path, [Key("include"), Key(k)] | [Key("include"), Item, Key(k)]
        if matches!(*k, "component" | "project" | "ref"))
}

/// `path` is an include entry (`include` or `include[n]`), where an alias
/// copies (`- *e`) or merges (`<<: *e`) another entry's keys (T39a).
fn entry_path(path: &[Seg]) -> bool {
    use Seg::{Item, Key};
    matches!(path, [Key("include")] | [Key("include"), Item])
}

/// A step of a path in a file's tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Seg<'t> {
    Key(&'t str),
    Item,
}

/// `Some(true)`: `path` is a use position (`image`, `image.name`,
/// `services[i]` or `services[i].name` under a top-level key but `variables`,
/// or an include entry's `component`, `project` or `ref`, as `Lists::entry`);
/// `Some(false)`: a path below it may be one; `None`: none is.
fn at_use(path: &[Seg]) -> Option<bool> {
    use Seg::{Item, Key};
    let [Key(top), rest @ ..] = path else {
        return path.is_empty().then_some(false);
    };
    let entry = |k: &str| matches!(k, "component" | "project" | "ref");
    match (*top, rest) {
        ("variables", _) => None,
        ("include", [Key(k)] | [Item, Key(k)]) => entry(k).then_some(true),
        ("include", [] | [Item]) => Some(false),
        ("include", _) => None,
        (_, [Key("image")] | [Key("image"), Key("name")]) => Some(true),
        (_, [Key("services"), Item] | [Key("services"), Item, Key("name")]) => Some(true),
        (_, [] | [Key("services")]) => Some(false),
        _ => None,
    }
}

/// Each anchor's node in `root`, as `Doc::anchored` finds it (pre-order, the
/// first), in one walk.
fn anchor_nodes(root: &Tree) -> HashMap<usize, &Tree> {
    let (mut anchors, mut todo) = (HashMap::new(), vec![root]);
    while let Some(t) = todo.pop() {
        if let Some(a) = t.anchor() {
            anchors.entry(a).or_insert(t);
        }
        match t {
            Tree::Map { entries, .. } => todo.extend(entries.iter().rev().map(|e| &e.value)),
            Tree::Seq { items, .. } => todo.extend(items.iter().rev()),
            _ => {}
        }
    }
    anchors
}

/// H2 (T22): `visit` through aliases, each anchor's node walked at most once
/// per kind of path (`open`), so an alias bomb stays linear.
struct Deep<'t> {
    /// Each anchor's node, as `Doc::anchored` finds it (pre-order, first).
    anchors: HashMap<usize, &'t Tree>,
    /// The `(anchor, open path)` walks entered.
    seen: HashSet<(usize, Option<Vec<Seg<'t>>>)>,
}

impl<'t> Deep<'t> {
    fn new(root: &'t Tree) -> Self {
        let (anchors, seen) = (anchor_nodes(root), HashSet::new());
        Self { anchors, seen }
    }

    /// `f` on every leaf of `t` but an alias, which continues into its
    /// anchor's node at the alias's path (`enter`), in [`visit`]'s order.
    /// D548: one explicit stack, so a chain of aliases costs heap, not
    /// stack; `path` is restored.
    fn visit(
        &mut self,
        t: &'t Tree,
        path: &mut Vec<Seg<'t>>,
        f: &mut dyn FnMut(&'t Tree, &[Seg<'t>]),
    ) {
        let start = path.len();
        let mut todo = vec![Walk {
            t,
            merge: false,
            at: start,
            seg: None,
        }];
        while let Some(w) = todo.pop() {
            path.truncate(w.at);
            path.extend(w.seg);
            let at = path.len();
            match w.t {
                Tree::Map { entries, .. } => todo.extend(entries.iter().rev().map(|e| {
                    let seg =
                        (!e.is_merge()).then(|| Seg::Key(e.key.text.as_deref().unwrap_or("")));
                    let merge = seg.is_none();
                    Walk {
                        t: &e.value,
                        merge,
                        at,
                        seg,
                    }
                })),
                Tree::Seq { items, .. } => {
                    let seg = (!w.merge).then_some(Seg::Item);
                    todo.extend(items.iter().rev().map(|t| Walk {
                        t,
                        merge: false,
                        at,
                        seg,
                    }));
                }
                Tree::Alias { anchor, .. } => {
                    if let Some(t) = self.admit(*anchor, path) {
                        todo.push(Walk {
                            t,
                            merge: false,
                            at,
                            seg: None,
                        });
                    }
                }
                leaf => f(leaf, path),
            }
        }
        path.truncate(start);
    }

    /// `visit` of `anchor`'s node at `path`, unless a walk of its kind ran.
    fn enter(&mut self, anchor: usize, path: &[Seg<'t>], f: &mut dyn FnMut(&'t Tree, &[Seg<'t>])) {
        if let Some(target) = self.admit(anchor, path) {
            self.visit(target, &mut path.to_vec(), f);
        }
    }

    /// `anchor`'s node, unless a walk of its kind at `path` ran.
    fn admit(&mut self, anchor: usize, path: &[Seg<'t>]) -> Option<&'t Tree> {
        let &target = self.anchors.get(&anchor)?;
        if !self.seen.insert((anchor, open(path))) {
            return None;
        }
        #[cfg(test)]
        steps::tick();
        Some(target)
    }
}

/// One pending step of [`Deep::visit`]: walk `t` with the path cut to `at`
/// segments plus `seg`; `merge`: `t` is a merge key's value (its items add
/// no step).
struct Walk<'t> {
    t: &'t Tree,
    merge: bool,
    at: usize,
    seg: Option<Seg<'t>>,
}

/// `f` on every leaf of `t` with its path; a merge key (`<<`, D299) adds no
/// step, nor do the items of its list.
fn visit<'t>(
    t: &'t Tree,
    path: &mut Vec<Seg<'t>>,
    merge: bool,
    f: &mut dyn FnMut(&'t Tree, &[Seg<'t>]),
) {
    match t {
        Tree::Map { entries, .. } => {
            for e in entries {
                let key = (!e.is_merge()).then(|| Seg::Key(e.key.text.as_deref().unwrap_or("")));
                path.extend(key);
                visit(&e.value, path, key.is_none(), f);
                path.truncate(path.len() - usize::from(key.is_some()));
            }
        }
        Tree::Seq { items, .. } => {
            for t in items {
                path.extend((!merge).then_some(Seg::Item));
                visit(t, path, false, f);
                path.truncate(path.len() - usize::from(!merge));
            }
        }
        _ => f(t, path),
    }
}

/// The scalar occurrences of one pipeline's jobs (V §6.7, T22a/b): every
/// string scalar except the target positions, the job's `variables:` and
/// `extends`; conditional values (`rules`, `parallel`, `services`) included.
pub(super) fn scan(
    built: &Built,
    uses: &[Use<Target>],
    explicit: &BTreeSet<(FileId, usize)>,
    paths: &ImagePaths,
    scope: &mut dyn FnMut(Option<&str>) -> Rc<Scope>,
    defs: &Defs,
    out: &mut Scan,
) {
    // Every scope once, kept alive: its definition reads are taken then (B3).
    let mut seen: HashMap<*const Scope, Rc<Scope>> = HashMap::new();
    let mut scope = |job: Option<&str>, out: &mut Scan| {
        let sc = scope(job);
        if let Entry::Vacant(e) = seen.entry(Rc::as_ptr(&sc)) {
            out.reads_in(&sc, defs);
            e.insert(Rc::clone(&sc));
        }
        sc
    };
    let mut lists = Lists::new(explicit, defs, built);
    let configs: Vec<&Value> = built
        .models
        .iter()
        .filter_map(|m| m.config.as_ref())
        .collect();
    for e in configs.iter().copied().flat_map(entry_uses) {
        match e {
            EntryUse::Component { entry, .. } => lists.targets.insert(entry, true),
            EntryUse::Project { entry, .. } => lists.targets.insert(entry, false),
        };
    }
    path_reads(&built.cfg, paths, &built.reached, out);
    let global = scope(None, out);
    for (key, value) in built.cfg.iter().filter(|(k, v)| read_at_top(k, v)) {
        let names = lists.names(value, Pos::Plain, out);
        out.bind(&names, &global, key);
    }
    for include in configs.iter().copied().filter_map(include_of) {
        let names = lists.names(include, Pos::Include, out);
        out.bind(&names, &global, "include");
    }
    let shared = Shared::new(built, &configs, &mut lists, out);
    shared.bind(&global, None, out);
    let unmatched = Unmatched::new(built, uses, &global);
    if let Some(u) = &unmatched {
        u.defined_in(defs, out);
    }
    // H-2 (T45): a replaced value is read whenever its include's rule does not
    // match: in its job's scope; any other key (a template, `default:`, a
    // legacy key) in the global scope and every job's (review R-1).
    let names: Vec<&str> = jobs(&built.cfg).into_iter().map(|(n, _)| n).collect();
    for (top, value, rel) in &built.shadowed.values {
        let read = lists.names(value, Pos::Plain, out);
        let all = std::iter::once(None).chain(names.iter().map(|n| Some(*n)));
        let mut within: Vec<Option<&str>> = all.collect();
        if names.contains(&&**top) {
            within = vec![Some(&**top)];
        }
        for job in within {
            let sc = scope(job, out);
            out.bind(&read, &sc, &format!("overridden by {rel}"));
        }
    }
    for (name, job) in jobs(&built.cfg) {
        if out.cut {
            return;
        }
        let scope = scope(Some(name), out);
        for (key, names) in listed(job, &mut lists, out) {
            out.bind(&names, &scope, &key);
        }
        shared.bind(&scope, Some(job), out);
        if let Some(u) = &unmatched {
            u.job(built, (name, job), &scope, defs, out);
            u.keys(built, (name, job), &scope, &mut lists, out);
        }
    }
}

/// R-3 (D383): the pipeline's conditionally included files, by rel, and the
/// uses of each job. The model merges as if every rule matched; when one does
/// not, what its file adds to a job is not there and the job reads below it.
struct Unmatched<'a> {
    rels: HashMap<FileId, &'a str>,
    all: &'a [Use<Target>],
    uses: HashMap<&'a str, Vec<&'a Use<Target>>>,
    global: &'a Scope,
    /// R-3b: by top-level key, the keys a conditionally included file adds to
    /// a map that an unconditional file has without them, and that file's rel.
    added: HashMap<&'a str, Vec<(&'a str, &'a str)>>,
    /// H1 (T26): the scalars a conditional file's `!reference` reaches.
    bound: &'a HashMap<(FileId, usize), Option<FileId>>,
}

impl<'a> Unmatched<'a> {
    /// `None` without a conditionally included file.
    fn new(built: &'a Built, all: &'a [Use<Target>], global: &'a Scope) -> Option<Self> {
        let rels: HashMap<_, _> = (built.models.iter())
            .filter(|m| built.conditional.contains(&m.id))
            .map(|m| (m.id, m.rel.as_str()))
            .collect();
        let mut uses: HashMap<&str, Vec<&Use<Target>>> = HashMap::new();
        all.iter()
            .for_each(|u| uses.entry(&u.context).or_default().push(u));
        let mut files: Vec<_> = built.models.iter().collect();
        files.sort_by_key(|m| built.conditional.contains(&m.id));
        let (mut own, mut added) = (HashMap::<_, HashSet<_>>::new(), HashMap::new());
        for m in files {
            let Some(Value::Map(config)) = &m.config else {
                continue;
            };
            for (top, v) in config.iter() {
                let Value::Map(map) = v else { continue };
                let keys = map.iter().map(|(k, _)| k).filter(|k| *k != "variables");
                if !built.conditional.contains(&m.id) {
                    own.entry(top).or_default().extend(keys);
                } else if let Some(o) = own.get(top) {
                    let new = keys.filter(|k| !o.contains(k)).map(|k| (k, m.rel.as_str()));
                    added.entry(top).or_insert_with(Vec::new).extend(new);
                }
            }
        }
        let me = Self {
            rels,
            all,
            uses,
            global,
            added,
            bound: &built.bound,
        };
        (!me.rels.is_empty()).then_some(me)
    }

    /// H1 (T22), D302: a use that reads a definition of a conditionally
    /// included file, in any part, fails (as `conditional_read`).
    fn defined_in(&self, defs: &Defs, out: &mut Scan) {
        for u in self.all {
            let read = u
                .value
                .as_ref()
                .map_or_else(|_| BTreeSet::new(), Composed::defs);
            for d in read {
                let name = defs.name(d);
                let (rel, why) = if let Some(r) = self.rels.get(&defs.value(d).site.file) {
                    (
                        *r,
                        format!("is defined in a conditionally included file ({r})"),
                    )
                } else if let Some(r) = self.bound_by(defs, d) {
                    (r, format!("is not overridden when {r} does not match"))
                } else {
                    continue;
                };
                let why = format!("${} {why}", clip(name, TEXT_MAX));
                self.conditional_read(u, rel, why, out);
            }
        }
    }

    /// H1 (T26): the rel of the conditional file whose `!reference` binds
    /// `d`'s value, or [`SEVERAL`].
    fn bound_by(&self, defs: &Defs, d: DefId) -> Option<&'a str> {
        let at = &defs.value(d).site;
        match self.bound.get(&(at.file, at.span.start))? {
            Some(f) => self.rels.get(f).copied(),
            None => Some(SEVERAL),
        }
    }

    /// H1 (T22): `u` reads a binding that exists or differs only when `rel`'s
    /// rule matches; it fails unless its tail lies in `rel`, whose edit applies
    /// only then. Its first reason is kept.
    fn conditional_read(&self, u: &Use<Target>, rel: &str, why: String, out: &mut Scan) {
        let Ok(c) = &u.value else { return };
        let tail = match c.tail() {
            Some(Leaf::Literal { at, .. }) => at.file,
            _ => u.at.file,
        };
        if std::ptr::eq(rel, SEVERAL) || self.rels.get(&tail) != Some(&rel) {
            budget::spend(budget::copy_units(why.len()));
            out.failed.push(((u.at.file, u.at.span.start), why));
        }
    }

    /// R-3b/c (D383): a key a conditionally included file adds to a map of
    /// `job`'s chain hides, when its rule does not match, the value the job
    /// takes without it: the next map of the chain that has it, else
    /// `default:`; what that value reads in the job's scope occurs.
    fn keys(
        &self,
        b: &'a Built,
        (n, job): (&'a str, &Map),
        sc: &Scope,
        ls: &mut Lists,
        out: &mut Scan,
    ) {
        let cut = self.inherit(b, (n, job), sc, ls, out);
        let mut bind = |v: &Value, rel: &str, out: &mut Scan| {
            let what = format!("not overridden when {rel} does not match");
            let names = ls.names(v, Pos::Plain, out);
            out.bind(&names, sc, &what);
        };
        // Nearest first: a key's first map decides whether it is added (open);
        // the next map that has it, not added, gives the hidden value.
        let (mut open, mut seen): (Vec<(&str, &str)>, _) = (Vec::new(), HashSet::new());
        for (top, m, via) in self.chain(&b.pre, n, out) {
            let added = self.added.get(top).map_or(&[][..], Vec::as_slice);
            for (k, v) in m.iter() {
                // R-3x: every key of a map an added `extends:` reaches is added.
                let keyed = via.filter(|_| k != "variables").map(|r| (k, r));
                let hit = keyed.or_else(|| added.iter().find(|(a, _)| *a == k).copied());
                let at = open
                    .iter()
                    .position(|(o, _)| *o == k)
                    .filter(|_| hit.is_none());
                if seen.insert(k) {
                    open.extend(hit);
                } else if let Some(i) = at {
                    bind(v, open.remove(i).1, out);
                }
            }
        }
        for (key, rel) in open {
            if let Some(v) = inherited(&b.cfg, job, key, cut) {
                bind(v, rel, out);
            }
        }
    }

    /// R-3i (D383): an `inherit:` value of a conditionally included file
    /// (added or replacing one) cuts off, when its rule matches, what the job
    /// reads when it does not (taken as inheriting everything): the global
    /// definitions of the names the job reads and does not bind, and the
    /// `default:` values of the keys the job lacks. Whether one does.
    fn inherit(
        &self,
        b: &Built,
        (n, job): (&'a str, &Map),
        sc: &Scope,
        ls: &mut Lists,
        out: &mut Scan,
    ) -> bool {
        let Some(rel) = self.inherit_rel(job, out) else {
            return false;
        };
        let what = format!("not overridden when {rel} does not match");
        let cut = |r: &&Read| matches!(&r.what, Ref::Name(x) if sc.vars.get(x).is_none() && !sc.vars.keeps(x));
        if let Some(v) = b.cfg.get(n) {
            let names = ls.names(v, Pos::Plain, out);
            let reads: Vec<Read> = names.iter().filter(cut).cloned().collect();
            out.bind(&reads, self.global, &what);
        }
        let default = match b.cfg.get("default") {
            Some(Value::Map(d)) => Some(d),
            _ => None,
        };
        // T3f: a legacy top-level `image`/`services` is a `default:` value
        // (GitLab's `Entry::Default` inherits it); the other legacy keys
        // occur in every job's scope already (`Shared::bind`).
        let legacy = ["image", "services"]
            .into_iter()
            .filter(|k| default.is_none_or(|d| d.get(k).is_none()))
            .filter_map(|k| Some((k, b.cfg.get(k)?)));
        let own = default.into_iter().flat_map(|d| d.iter());
        for (k, v) in own.chain(legacy) {
            if job.get(k).is_none() && !takes_default(job, k) {
                let names = ls.names(v, Pos::Plain, out);
                out.bind(&names, sc, &what);
            }
        }
        true
    }

    /// The rel of the first conditionally included file with a scalar in
    /// `job`'s `inherit:` (R-3i).
    fn inherit_rel(&self, job: &Map, out: &mut Scan) -> Option<&'a str> {
        let mut todo = vec![job.get("inherit")?];
        while let Some(v) = todo.pop().filter(|_| out.tick()) {
            match v {
                Value::Scalar(s) if self.rels.contains_key(&s.site.file) => {
                    return self.rels.get(&s.site.file).copied();
                }
                Value::Map(m) => todo.extend(m.iter().map(|(_, c)| c)),
                Value::Seq(xs) => todo.extend(xs.iter()),
                _ => {}
            }
        }
        None
    }

    /// A use of `job` that reads a definition from a conditionally included
    /// file reads, when its rule does not match, the definition below it
    /// (found by `Scan::settle`: a later pipeline may define it, D368).
    /// H1 (T22): a use that reads a binding an added `extends:` or a
    /// conditional `inherit:` decides fails (as `conditional_read`).
    fn job(
        &self,
        built: &'a Built,
        (job, map): (&'a str, &Map),
        sc: &Scope,
        defs: &Defs,
        out: &mut Scan,
    ) {
        let Some(uses) = self.uses.get(format!("job {job}").as_str()) else {
            return;
        };
        let maps = self.chain(&built.pre, job, out);
        // R-3x: a binding of a map an added `extends:` reaches.
        let via = |name: &str| maps.iter().find(|l| binding(l.1, name).is_some())?.2;
        let inherit = self.inherit_rel(map, out);
        for u in uses {
            let read = u
                .value
                .as_ref()
                .map_or_else(|f| f.defs.clone(), Composed::defs);
            for d in read {
                let (name, replaced) = (defs.name(d), &built.shadowed.replaced);
                let rel = self.rels.get(&defs.value(d).site.file).copied();
                let bound = self.bound_by(defs, d);
                let rel = rel.or(bound);
                let global = inherit.filter(|_| read_by(self.global, name) == Some(d));
                if let Some(r) = via(name).or(global).filter(|_| rel.is_none()) {
                    let name = clip(name, TEXT_MAX);
                    let why = format!("${name} is not overridden when {r} does not match");
                    self.conditional_read(u, r, why, out);
                }
                let Some(rel) = rel.or_else(|| via(name)) else {
                    continue;
                };
                let chain = (&maps[..], replaced, bound.is_some());
                if let Some(at) = self.outer(chain, name, sc, defs, out) {
                    let what = format!("not overridden when {rel} does not match");
                    budget::spend(2 * budget::copy_units(what.len()));
                    out.later.push((at, d, u.at.clone(), what));
                }
            }
        }
    }

    /// The value site of what a job (`maps`, its chain) reads for `name`
    /// without the conditionally included files: the chain's, nearest first,
    /// else the global definition when the job inherits it. A value that
    /// replaces one stops it: H-2 reads the replaced value. A `!reference`
    /// does not when a conditional file's tag binds `name` (`bound`, T26
    /// review F2).
    fn outer(
        &self,
        (maps, replaced, bound): (&[Link], &HashSet<(FileId, usize)>, bool),
        name: &str,
        scope: &Scope,
        defs: &Defs,
        out: &mut Scan,
    ) -> Option<Site> {
        for (_, m, via) in maps.iter().take_while(|_| out.tick()) {
            let s = match binding(m, name) {
                None => continue,
                Some(Value::Scalar(s)) => s,
                Some(Value::Reference(..)) if bound => continue,
                Some(_) => return None,
            };
            if via.is_none() && !self.rels.contains_key(&s.site.file) {
                return Some(s.site.clone());
            } else if replaced.contains(&(s.site.file, s.site.span.start)) {
                return None;
            }
        }
        let d = read_by(self.global, name).filter(|_| scope.vars.keeps(name))?;
        let at = &defs.value(d).site;
        (!self.rels.contains_key(&at.file)).then(|| at.clone())
    }

    /// The maps of `job`'s `extends` chain as merged (before `extends`),
    /// nearest first: the job, then each base, the last first, with its own
    /// chain; once each. A map reached through an `extends:` that a
    /// conditionally included file adds carries that file's rel (R-3x).
    fn chain(&self, pre: &'a Map, job: &'a str, out: &mut Scan) -> Vec<Link<'a>> {
        let (mut todo, mut seen, mut maps) = (vec![(job, None)], HashSet::new(), Vec::new());
        while let Some((k, via)) = todo.pop() {
            let Some(Value::Map(m)) = pre.get(k).filter(|_| out.tick() && seen.insert(k)) else {
                continue;
            };
            let added = self.added.get(k).map_or(&[][..], Vec::as_slice);
            let extends = added.iter().find(|(a, _)| *a == "extends");
            let next = via.or(extends.map(|(_, rel)| *rel));
            let names = bases(m).and_then(Result::ok).unwrap_or_default();
            todo.extend(names.into_iter().map(|b| (b, next)));
            maps.push((k, &**m, via));
        }
        maps
    }
}

/// `name`'s binding in a map's `variables:`: its value (`NAME: {value: …}`'s).
fn binding<'m>(m: &'m Map, name: &str) -> Option<&'m Value> {
    let Some(Value::Map(vars)) = m.get("variables") else {
        return None;
    };
    match vars.get(name)? {
        v @ Value::Map(h) => h.get("value").or(Some(v)),
        v => Some(v),
    }
}

/// The `default:` value `job` takes for `key` (D306, as `apply_default`):
/// `image` or `services`, `default.<key>`, else the top-level `<key>` (also
/// for a trigger job, where GitLab rejects an added `image`); `cut`: the
/// job's `inherit:` is conditional (R-3i), and taken as inheriting it.
fn inherited<'c>(cfg: &'c Map, job: &Map, key: &str, cut: bool) -> Option<&'c Value> {
    let value = match cfg.get("default") {
        Some(Value::Map(d)) if d.get(key).is_some() => d.get(key),
        _ => cfg.get(key),
    };
    value.filter(|_| matches!(key, "image" | "services") && (cut || takes_default(job, key)))
}

/// Whether `job` takes `default:`'s `key` (`inherit: default:`).
fn takes_default(job: &Map, key: &str) -> bool {
    match inherit(job, "default") {
        Inherit::Only(keys) => keys.contains(key),
        all => matches!(all, Inherit::All),
    }
}

/// A map of a job's `extends` chain: its name, the map, and the rel of the
/// conditionally included file whose added `extends:` reaches it (R-3x).
type Link<'p> = (&'p str, &'p Map, Option<&'p str>);

/// The names of the keys of a job (or of `default:`), once per key: every
/// string scalar except the target positions, `variables:` and `extends`.
fn listed(job: &Map, lists: &mut Lists, out: &mut Scan) -> Vec<(String, Names)> {
    let trigger = job.get("trigger").is_some();
    let keys = job
        .iter()
        .filter(|(k, _)| !matches!(*k, "variables" | "extends"));
    keys.map(|(k, v)| (k.to_string(), lists.names(v, job_pos(trigger, k), out)))
        .collect()
}

/// What jobs inherit and the global scope shares (H1): the `default:` keys and
/// the legacy default keys, listed once and bound in every job's scope, and
/// the `include:` `inputs`, bound in the global scope and every job's.
struct Shared {
    default: Vec<(String, Names)>,
    legacy: Vec<(String, Names)>,
    inputs: Vec<Names>,
}

impl Shared {
    fn new(built: &Built, configs: &[&Value], lists: &mut Lists, out: &mut Scan) -> Self {
        let default = match built.cfg.get("default") {
            Some(Value::Map(d)) => listed(d, lists, out),
            _ => Vec::new(),
        };
        let legacy = [
            "before_script",
            "after_script",
            "cache",
            "image",
            "services",
        ]
        .into_iter()
        .filter_map(|k| Some((k, built.cfg.get(k)?)))
        .map(|(k, v)| (k.to_string(), lists.names(v, job_pos(false, k), out)))
        .collect();
        let mut inputs = Vec::new();
        let includes = configs.iter().copied().filter_map(include_of);
        for item in includes.flat_map(include_items) {
            if let Some(v) = item.get("inputs") {
                inputs.push(lists.names(v, Pos::Plain, out));
            }
        }
        Self {
            default,
            legacy,
            inputs,
        }
    }

    /// Binds the shared names in the scope of `job` (`None`: the global scope,
    /// which `default:` and the legacy keys never reach).
    fn bind(&self, scope: &Scope, job: Option<&Map>, out: &mut Scan) {
        for names in &self.inputs {
            out.bind(names, scope, "include inputs");
        }
        let Some(job) = job else { return };
        for (key, names) in &self.default {
            if takes_default(job, key) {
                out.bind(names, scope, "default");
            }
        }
        for (key, names) in &self.legacy {
            out.bind(names, scope, key);
        }
    }
}

/// The `include:` value of a file's own configuration.
fn include_of(config: &Value) -> Option<&Value> {
    match config {
        Value::Map(m) => m.get("include"),
        _ => None,
    }
}

/// The entries of an `include:` value that are maps.
fn include_items(include: &Value) -> Vec<&Map> {
    match include {
        Value::Map(m) => vec![m],
        Value::Seq(xs) => xs
            .iter()
            .filter_map(|x| match x {
                Value::Map(m) => Some(&**m),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The forwarding occurrences of one pipeline (VD19, D365): a trigger job
/// that forwards its variables reads every definition bound in its scope, at
/// the site of its `trigger:`; `child` says where the trigger leads.
pub(super) fn forwarding(
    built: &Built,
    scope: &mut dyn FnMut(Option<&str>) -> Rc<Scope>,
    child: &dyn Fn(&Map, &Scope) -> Child,
    out: &mut Scan,
) {
    // The site of a shared `trigger:` is found once (the node is kept alive).
    let mut sites: HashMap<*const (), (Value, Option<Site>)> = HashMap::new();
    for (name, job) in jobs(&built.cfg) {
        let Some(trigger @ (Value::Map(_) | Value::Scalar(_))) = job.get("trigger") else {
            continue;
        };
        if out.cut {
            return;
        }
        if !forwards_variables(job) {
            continue;
        }
        let at = match trigger {
            Value::Map(m) => sites
                .entry(Rc::as_ptr(m) as *const ())
                .or_insert_with(|| {
                    (
                        trigger.clone(),
                        first_scalar(trigger, &mut HashSet::new(), out),
                    )
                })
                .1
                .clone(),
            Value::Scalar(s) => Some(s.site.clone()),
            _ => None,
        };
        let Some(at) = at else { continue };
        let scope = scope(Some(name));
        // D550, D556 (VD62 rev. 5): a child path or downstream project that
        // is followed text is left out, wherever the trigger is written.
        let what = match child(job, &scope) {
            Child::Read(rel) => format!("forwarded to child pipeline {rel}"),
            Child::Unread { followed: true, .. } => {
                "forwarded to a child pipeline, which cannot be read".to_owned()
            }
            Child::Downstream { followed: true, .. } => {
                "forwarded to a downstream project (not followed in this version)".to_owned()
            }
            Child::Unread { path, cause, .. } => {
                format!("forwarded to child pipeline {path}, which cannot be read ({cause})")
            }
            Child::Downstream { project, .. } => {
                format!("forwarded to downstream {project} (not followed in this version)")
            }
        };
        for forwarded in scope.vars.keys() {
            if !out.tick() {
                return;
            }
            if let Some(d) = read_by(&scope, forwarded) {
                out.emit_opaque(d, &at, &what);
            }
        }
    }
}

/// The site of the first non-null scalar of a value (each node once).
fn first_scalar(v: &Value, seen: &mut HashSet<*const ()>, out: &mut Scan) -> Option<Site> {
    if !out.tick() {
        return None;
    }
    match v {
        Value::Scalar(s) if !s.null => Some(s.site.clone()),
        Value::Map(m) if seen.insert(Rc::as_ptr(m) as *const ()) => {
            m.iter().find_map(|(_, c)| first_scalar(c, seen, out))
        }
        Value::Seq(xs) if seen.insert(Rc::as_ptr(xs) as *const ()) => {
            xs.iter().find_map(|c| first_scalar(c, seen, out))
        }
        _ => None,
    }
}

/// The scalar occurrences and the VD36 closure over every pipeline (D364):
/// a definition read outside a pulled reference, or read by nothing, is a
/// reader of the definitions its value reads.
pub(super) fn close(uses: &[Use<Target>], scan: Scan, defs: &[Definition]) -> Vec<Occurrence> {
    if scan.cut {
        // Fail-safe (D366): no definition is written when the scan is partial.
        let stopped = |d: &Definition| Occurrence {
            def: d.id,
            at: d.at.clone(),
            what: STOPPED.to_string(),
            opaque: true,
        };
        return scan
            .occ
            .into_iter()
            .chain(defs.iter().map(stopped))
            .collect();
    }
    let target: BTreeSet<DefId> = uses
        .iter()
        .flat_map(|u| match &u.value {
            Ok(c) => c.defs(),
            Err(f) => f.defs.clone(),
        })
        .collect();
    let Scan { mut occ, reads, .. } = scan;
    let occurring: BTreeSet<DefId> = occ.iter().map(|o| o.def).collect();
    let read: BTreeSet<DefId> = reads.values().flatten().copied().collect();
    // Worklist, each definition once (B4): the definitions read outside a
    // pulled reference, and those nothing reads (the environment does).
    let env_only = defs.iter().map(|d| d.id).filter(|d| {
        ![&target, &occurring, &read]
            .iter()
            .any(|set| set.contains(d))
    });
    let mut work: Vec<(DefId, bool)> = occurring.iter().map(|d| (*d, false)).collect();
    work.extend(env_only.map(|d| (d, true)));
    let mut done = BTreeSet::new();
    while let Some((f, env_only)) = work.pop() {
        #[cfg(test)]
        steps::tick();
        if !done.insert(f) {
            continue;
        }
        let Definition { name, at, .. } = &defs[f.0 as usize];
        // Kept once per name the value reads; a printer cuts it so (D703).
        let name = clip(name, TEXT_MAX);
        let what = match env_only {
            true => format!("${name}, read only through the environment"),
            false => format!("${name}"),
        };
        for d in reads.get(&f).into_iter().flatten() {
            let (at, what) = (at.clone(), what.clone());
            occ.push(Occurrence {
                def: *d,
                at,
                what,
                opaque: false,
            });
            work.push((*d, false));
        }
    }
    occ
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

/// F3 (X1 lane, D385): a `$`-free scalar an alias or `!reference` puts at a
/// configured `image-paths` position under `variables:` (global, or of a
/// top-level key) is read as an image, as at `image:` (checkpoint 2b H1,
/// `Lists::names`), though the scan lists no `variables:` (they define): an
/// occurrence of the definitions whose value it is (settled with D384's site
/// reads). One step per variable; none without `image-paths`.
fn path_reads(cfg: &Map, paths: &ImagePaths, reached: &HashSet<(FileId, usize)>, out: &mut Scan) {
    if paths.is_empty() {
        return;
    }
    let of_keys = cfg.iter().filter(|(k, _)| *k != "variables");
    let of_keys = of_keys.filter_map(|(k, v)| match v {
        Value::Map(m) => Some((Some(k), m.get("variables")?)),
        _ => None,
    });
    let blocks = cfg.get("variables").map(|v| (None, v)).into_iter();
    let key = |k: &str| PathSeg::Key(k.to_string());
    for (top, vars) in blocks.chain(of_keys) {
        let Value::Map(vars) = vars else { continue };
        for (name, v) in vars.iter() {
            if !out.tick() {
                return;
            }
            let mut path: Vec<PathSeg> = top.map(key).into_iter().collect();
            path.extend([key("variables"), key(name)]);
            // The expanded form: `NAME: {value: …, description: …}`.
            let v = match v {
                Value::Map(m) => {
                    path.push(key("value"));
                    m.get("value")
                }
                v => Some(v),
            };
            let Some(Value::Scalar(s)) = v else { continue };
            if s.value.contains('$') || !paths.matches(&path) {
                continue;
            }
            if s.aliased {
                out.reach(&s.site, "read through an alias");
            } else if reached.contains(&(s.site.file, s.site.span.start)) {
                out.reach(&s.site, "read through !reference");
            }
        }
    }
}

/// The position of a top-level key of a job: `image` and `services` hold the
/// targets, unless the job triggers (it has none, `uses::job_targets`).
fn job_pos(trigger: bool, key: &str) -> Pos {
    match key {
        "image" if !trigger => Pos::Image,
        "services" if !trigger => Pos::Services,
        _ => Pos::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::budget;
    use crate::pipeline::load::Loader;
    use crate::pipeline::value::{alias_dag, steps};
    use crate::pipeline::{Inputs, MAIN, RootKind, Scopes, build, uses_of};
    use pin_core::files::MemFiles;
    use pin_core::origin::Project;
    use std::collections::BTreeMap;

    /// One pipeline built from `.gitlab-ci.yml`, with the scopes `uses_of` kept
    /// (as `evaluate` passes them, T38b).
    struct Setup {
        built: Built,
        explicit: BTreeSet<(FileId, usize)>,
        paths: ImagePaths,
        defs: Defs,
        global: Rc<Scope>,
        jobs: BTreeMap<String, Rc<Scope>>,
        project: Project<Target>,
    }

    fn setup(text: &str) -> Setup {
        setup_with(text, &[])
    }

    /// `setup` with the plugin's `image-paths`.
    fn setup_with(text: &str, image_paths: &[&str]) -> Setup {
        let files = MemFiles::new().run(MAIN, text);
        let inputs = Inputs {
            image_paths: ImagePaths::parse_all(image_paths.iter().copied()).unwrap(),
            ..Inputs::default()
        };
        let mut loader = Loader::new(&files).with_image_paths(&inputs.image_paths);
        let root = loader.load(MAIN).unwrap();
        let built = build(&mut loader, &inputs, &root);
        let explicit = built
            .models
            .iter()
            .flat_map(|m| &m.facts.targets)
            .filter(|(_, explicit, _)| *explicit)
            .map(|(_, _, s)| (s.site.file, s.site.span.start))
            .collect();
        let mut defs = Defs::default();
        let mut project = Project::default();
        let Scopes { global, jobs } = uses_of(
            &loader,
            &built,
            &root,
            RootKind::Main,
            &inputs,
            &mut defs,
            &mut project,
        );
        Setup {
            built,
            explicit,
            paths: inputs.image_paths,
            defs,
            global,
            jobs,
            project,
        }
    }

    impl Setup {
        fn scan(&self, out: &mut Scan) {
            let mut scope = |job: Option<&str>| match job {
                None => Rc::clone(&self.global),
                Some(j) => Rc::clone(&self.jobs[j]),
            };
            let uses = &self.project.uses;
            scan(
                &self.built,
                uses,
                &self.explicit,
                &self.paths,
                &mut scope,
                &self.defs,
                out,
            );
        }
    }

    /// Security review 4, P1: of the names in a text each is kept once and
    /// paid for, so what the scan keeps ends at the budget. It costs no step:
    /// those are for reads (`shapes_reach_the_unit_cap`).
    #[test]
    fn names_kept_of_a_text_are_paid_for() {
        let kept_of = |text: &str| {
            let s = setup(&format!("j: {{script: [\"{text}\"]}}\n"));
            let mut out = Scan::with_cap(200);
            let _meter = budget::Meter::start(400);
            s.scan(&mut out);
            let kept: usize = out.names.values().map(|(_, names)| names.len()).sum();
            (kept, out.cut())
        };
        assert_eq!(kept_of(&"$a".repeat(1000)), (1, false));
        let many: String = (0..1000).map(|i| format!("$V{i}")).collect();
        let (kept, cut) = kept_of(&many);
        assert!(cut && kept <= 200, "{kept} names, cut: {cut}");
        let read = many[..many.find("$V90").unwrap()].to_string();
        let (kept, cut) = kept_of(&read);
        assert_eq!((kept, cut), (90, false), "a step for each read only");
    }

    /// `(definition name, its line, occurrence line, what)`, sorted.
    fn rows(s: Setup, out: &Scan) -> Vec<(String, usize, usize, String)> {
        rows_in(&s.defs.into_list(), &out.occ)
    }

    fn rows_in(list: &[Definition], occ: &[Occurrence]) -> Vec<(String, usize, usize, String)> {
        let mut rows: Vec<_> = occ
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
        occs_with(text, &[])
    }

    fn occs_with(text: &str, image_paths: &[&str]) -> Vec<(String, usize, usize, String)> {
        let s = setup_with(text, image_paths);
        let mut out = Scan::default();
        s.scan(&mut out);
        rows(s, &out)
    }

    /// The scan, then the closure over its project's uses.
    fn closed(text: &str) -> Vec<(String, usize, usize, String)> {
        let s = setup(text);
        let mut out = Scan::default();
        s.scan(&mut out);
        let Setup { defs, project, .. } = s;
        let list = defs.into_list();
        rows_in(&list, &close(&project.uses, out, &list))
    }

    /// The forwarding occurrences, `child` answering for every trigger job.
    fn forwarded(
        text: &str,
        child: &dyn Fn(&Map, &Scope) -> Child,
    ) -> Vec<(String, usize, usize, String)> {
        let s = setup(text);
        let mut scope = |job: Option<&str>| match job {
            None => Rc::clone(&s.global),
            Some(j) => Rc::clone(&s.jobs[j]),
        };
        let mut out = Scan::default();
        forwarding(&s.built, &mut scope, child, &mut out);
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

    #[test]
    fn occ_shared_include_target_is_read_where_no_use() {
        // Security review 5, L1 (D705): nested anchors share their scalars, so
        // the `project` of one entry's use is the same scalar as that of an
        // entry without `ref:`, which is no use but reads `TAG`'s value.
        let text = "include:\n\
            \x20 - &lib {project: &p r.io/ci-lib:1.0, ref: $CI_DEFAULT_BRANCH, file: a.yml}\n\
            \x20 - {<<: *lib, file: b.yml}\n\
            \x20 - {project: *p, file: c.yml}\n\
            variables: {TAG: *p}\nj: {image: \"$TAG\", script: [x]}\n";
        assert_eq!(occs(text), [row("TAG", 1, 1, "include")]);
    }

    #[test]
    fn occ_default_before_script_job_scope() {
        // H1: `default:` is bound where a job runs it: job `a` reads its own
        // `TAG`, job `b` the global one.
        let text = "variables:\n  TAG: g\ndefault:\n  before_script:\n    - echo $TAG\n\
            a:\n  variables:\n    TAG: a\n  script: [x]\nb:\n  script: [x]\n";
        assert_eq!(
            occs(text),
            [row("TAG", 1, 4, "default"), row("TAG", 7, 4, "default")]
        );
    }

    #[test]
    fn occ_default_inherit_false() {
        // guard: `inherit:default` as `apply_default` reads it.
        let head = "variables:\n  TAG: g\ndefault:\n  before_script: [echo $TAG]\na:\n  inherit:\n";
        let tail = "  script: [x]\n";
        for off in ["    default: false\n", "    default: [image]\n"] {
            assert_eq!(occs(&format!("{head}{off}{tail}")), [], "{off}");
        }
        let on = format!("{head}    default: [before_script]\n{tail}");
        assert_eq!(occs(&on), [row("TAG", 1, 3, "default")]);
    }

    #[test]
    fn occ_legacy_before_script_every_job() {
        let text = "variables:\n  TAG: g\nbefore_script: [echo $TAG]\ncache:\n  key: $TAG\n\
            a:\n  variables:\n    TAG: a\n  script: [x]\nb:\n  script: [x]\n";
        assert_eq!(
            occs(text),
            [
                row("TAG", 1, 2, "before_script"),
                row("TAG", 1, 4, "cache"),
                row("TAG", 7, 2, "before_script"),
                row("TAG", 7, 4, "cache"),
            ]
        );
    }

    #[test]
    fn occ_include_inputs() {
        // S13: the input is interpolated into the jobs, so a job that
        // overrides `TAG` reads its own as well.
        let text = "variables:\n  TAG: g\ninclude:\n  - local: a.yml\n    inputs:\n      tag: $TAG\n\
            a:\n  variables:\n    TAG: a\n  script: [x]\n";
        assert_eq!(
            occs(text),
            [
                row("TAG", 1, 5, "include inputs"),
                row("TAG", 8, 5, "include inputs")
            ]
        );
    }

    /// D629: a `RefTag`'s path borrows nothing, so every [`open`] path keeps
    /// its segments without the tree (all paths of ≤ 4 steps).
    #[test]
    fn lasting_keeps_every_open_path() {
        let steps = [
            "job",
            "include",
            "image",
            "name",
            "services",
            "component",
            "project",
            "ref",
            "variables",
        ];
        let steps: Vec<Seg<'static>> = (steps.into_iter().map(Seg::Key))
            .chain([Seg::Item])
            .collect();
        let mut paths: Vec<Vec<Seg<'static>>> = vec![Vec::new()];
        let mut done = 0;
        for _ in 0..4 {
            let end = paths.len();
            for i in done..end {
                for &step in &steps {
                    let mut longer = paths[i].clone();
                    longer.push(step);
                    paths.push(longer);
                }
            }
            done = end;
        }
        let mut forms = HashSet::new();
        for open in paths.iter().filter_map(|p| open(p)) {
            let kept: Vec<Seg<'static>> = open.iter().map(|s| lasting(*s)).collect();
            assert_eq!(kept, open);
            forms.insert(open);
        }
        assert_eq!(forms.len(), 15, "{forms:?}");
    }

    #[test]
    fn occ_image_paths_target_not_occurrence() {
        // guard: an `image-paths` target is a use, in an include entry and in
        // a job (V §6.7); without the setting both are occurrences.
        let text = "variables:\n  REG: r\ninclude:\n  - local: a.yml\n    inputs:\n      image: $REG/app:1\n\
            build:\n  inputs:\n    image: $REG/app:1\n  script: [x]\n";
        assert_eq!(
            occs_with(text, &["include.*.inputs.image", "*.inputs.image"]),
            []
        );
        assert_eq!(occs(text).len(), 2);
    }

    #[test]
    fn occ_default_listed_once() {
        // B1/H1: 200 jobs inherit one `default:` of 50 names (one is defined:
        // reading a definition is B3's cost, one step per scope and binding).
        let names: String = (0..50).map(|i| format!(" $N{i}")).collect();
        let vars = "  N0: x\n";
        let jobs: String = (0..200)
            .map(|i| format!("j{i}:\n  script: [x]\n"))
            .collect();
        let text = format!("variables:\n{vars}default:\n  before_script: [echo{names}]\n{jobs}");
        let s = setup(&text);
        steps::budget(200 * 50 + 1_000);
        let mut out = Scan::default();
        s.scan(&mut out);
        assert_eq!(out.occ.len(), 1);
    }

    #[test]
    fn vd36_part_of_reference() {
        // S10: `IMG` is read only by the target use: part of one reference.
        let text = "variables:\n  REG: r.example.com\n  TAG: \"1.2\"\n  IMG: \"$REG/app:$TAG\"\n\
            build:\n  image: $IMG\n  script: [x]\n";
        assert_eq!(closed(text), []);
    }

    #[test]
    fn vd36_push_args() {
        // S18: `PUSH_ARGS` is read by a `script:`, so it reads `TAG` as a reader.
        let text = "variables:\n  TAG: \"1.2\"\n  PUSH_ARGS: \"--tag $TAG\"\n\
            build:\n  script:\n    - docker build $PUSH_ARGS .\n";
        assert_eq!(
            closed(text),
            [
                row("PUSH_ARGS", 2, 5, "script"),
                row("TAG", 1, 2, "$PUSH_ARGS")
            ]
        );
    }

    #[test]
    fn vd36_env_only() {
        // S19: nothing reads `TC_IMAGE`: it is read through the environment.
        let text = "variables:\n  TAG: \"1.2\"\n  TC_IMAGE: \"r/tc:$TAG\"\nbuild:\n  script: [x]\n";
        assert_eq!(
            closed(text),
            [row(
                "TAG",
                1,
                2,
                "$TC_IMAGE, read only through the environment"
            )]
        );
    }

    #[test]
    fn vd36_transitive() {
        let text = "variables:\n  A: \"$B\"\n  B: \"$C\"\n  C: x\nbuild:\n  script: [echo $A]\n";
        assert_eq!(
            closed(text),
            [
                row("A", 1, 5, "script"),
                row("B", 2, 1, "$A"),
                row("C", 3, 2, "$B")
            ]
        );
    }

    #[test]
    fn vd36_job_override_reads() {
        // `F` is read in job `a`, where `TAG` is the job's own; the global
        // scope's read of the global `TAG` is kept (a superset only blocks).
        let text = "variables:\n  TAG: g\n  F: \"x-$TAG\"\n\
            a:\n  variables:\n    TAG: a\n  script: [echo $F]\n";
        assert_eq!(
            closed(text),
            [
                row("F", 2, 6, "script"),
                row("TAG", 1, 2, "$F"),
                row("TAG", 5, 2, "$F")
            ]
        );
    }

    #[test]
    fn vd36_closure_linear() {
        // B3/B4: a chain of 64 definitions read by 1000 environment-only readers.
        let chain: String = (1..64)
            .map(|i| format!("  C{i}: \"$C{}\"\n", i - 1))
            .collect();
        let fan: String = (0..1000).map(|i| format!("  R{i}: \"$C63\"\n")).collect();
        let text = format!("variables:\n  C0: x\n{chain}{fan}a:\n  script: [x]\n");
        let s = setup(&text);
        steps::budget(10_000);
        let mut out = Scan::default();
        s.scan(&mut out);
        let Setup { defs, project, .. } = s;
        let list = defs.into_list();
        assert_eq!(close(&project.uses, out, &list).len(), 1000 + 63);
    }

    const FWD: &str = "variables:\n  TAG: g\nup:\n  trigger:\n    include: child.yml\n";

    #[test]
    fn fwd_child_texts() {
        let read = |_: &Map, _: &Scope| Child::Read("child.yml".to_string());
        assert_eq!(
            forwarded(FWD, &read),
            [row("TAG", 1, 4, "forwarded to child pipeline child.yml")]
        );
    }

    #[test]
    fn fwd_unreadable_child_text() {
        let unread = |_: &Map, _: &Scope| Child::Unread {
            path: "gone.yml".to_string(),
            cause: "no such file".to_string(),
            followed: false,
        };
        assert_eq!(
            forwarded(FWD, &unread),
            [row(
                "TAG",
                1,
                4,
                "forwarded to child pipeline gone.yml, which cannot be read (no such file)"
            )]
        );
    }

    #[test]
    fn fwd_downstream_text() {
        let text = "variables:\n  TAG: g\nup:\n  trigger: group/proj\n";
        let down = |_: &Map, _: &Scope| Child::Downstream {
            project: "group/proj".to_string(),
            followed: false,
        };
        assert_eq!(
            forwarded(text, &down),
            [row(
                "TAG",
                1,
                3,
                "forwarded to downstream group/proj (not followed in this version)"
            )]
        );
    }

    #[test]
    fn fwd_off_no_occurrence() {
        // guard: `forward:yaml_variables: false` forwards nothing.
        let text = format!("{FWD}    forward:\n      yaml_variables: false\n");
        let read = |_: &Map, _: &Scope| Child::Read("child.yml".to_string());
        assert_eq!(forwarded(&text, &read), []);
    }

    #[test]
    fn fwd_inherit_false() {
        // `inherit:variables: false` drops the global variables, not the job's.
        let text = "variables:\n  TAG: g\nup:\n  inherit:\n    variables: false\n  variables:\n    J: \"1\"\n  trigger:\n    include: child.yml\n";
        let read = |_: &Map, _: &Scope| Child::Read("child.yml".to_string());
        assert_eq!(
            forwarded(text, &read),
            [row("J", 6, 8, "forwarded to child pipeline child.yml")]
        );
    }

    #[test]
    fn fwd_site_per_trigger() {
        // each trigger job is reported at its own `trigger:`.
        let text = "variables:\n  TAG: g\na:\n  trigger: g/a\nb:\n  trigger: g/b\n";
        let down = |_: &Map, _: &Scope| Child::Downstream {
            project: "g".to_string(),
            followed: false,
        };
        let lines: Vec<usize> = forwarded(text, &down).iter().map(|r| r.2).collect();
        assert_eq!(lines, [3, 5]);
    }

    /// The definitions (name, line) that have a fail-safe occurrence, and the
    /// number of occurrences with another text.
    fn failsafe(text: &str, cap: usize) -> (Vec<(String, usize)>, usize) {
        let s = setup(text);
        let mut out = Scan::with_cap(cap);
        s.scan(&mut out);
        let Setup { defs, project, .. } = s;
        let list = defs.into_list();
        let rows = rows_in(&list, &close(&project.uses, out, &list));
        let stopped = rows.iter().filter(|r| r.3 == STOPPED);
        let defs = stopped.map(|r| (r.0.clone(), r.1)).collect();
        (defs, rows.iter().filter(|r| r.3 != STOPPED).count())
    }

    #[test]
    fn occ_cap_blocks_every_definition() {
        // D366 B2: past the cap nothing is written: every definition has an
        // occurrence at its own site.
        // 20 list entries: 20 (name, site) steps (B2).
        let names: String = (0..20).map(|i| format!("  - echo $A{}\n", i % 3)).collect();
        let text = format!("variables:\n  A0: x\n  A1: x\n  A2: x\nbuild:\n  script:\n{names}");
        let want = vec![
            ("A0".to_string(), 1),
            ("A1".to_string(), 2),
            ("A2".to_string(), 3),
        ];
        assert_eq!(failsafe(&text, 10).0, want);
        // guard: under the cap the scan is exact (no fail-safe occurrence).
        assert_eq!(failsafe(&text, 1_000).0, []);
    }

    #[test]
    fn step_cap_follows_the_units() {
        // T30 M2: raising `limits.project-units` raises the step cap with it.
        let cap = |units| {
            let _m = budget::Meter::start(units);
            Scan::default().cap
        };
        assert_eq!(cap(1_000), MAX_OCC_STEPS, "the floor");
        assert_eq!(cap(pin_core::keys::DEFAULT_PROJECT_UNITS), MAX_OCC_STEPS);
        assert_eq!(cap(39_000_000), 4_000_000, "twice the default");
    }

    #[test]
    fn occ_cap_counts_reads() {
        // B3: 20 definitions reading each other and no scalar read reach the
        // cap through their reads alone.
        let chain: String = (1..20)
            .map(|i| format!("  D{i}: \"$D{}\"\n", i - 1))
            .collect();
        let text = format!("variables:\n  D0: x\n{chain}");
        let (stopped, other) = failsafe(&text, 10);
        assert_eq!((stopped.len(), other), (20, 0));
    }

    #[test]
    fn occ_cap_skips_plain_bindings() {
        // B3 (review M3): a binding whose value names no variable costs no
        // step: 50 plain globals in 3 scopes stay under a cap of 20.
        let vars: String = (0..50).map(|i| format!("  V{i}: x\n")).collect();
        let text = format!("variables:\n{vars}a:\n  script: [echo]\nb:\n  script: [echo]\n");
        assert_eq!(failsafe(&text, 20).0, []);
    }

    #[test]
    fn occ_spends_project_units() {
        // T43 M2: the scan spends the project budget and stops past it: each
        // binding a scope's reads visit is a unit (plain ones too: 21 scopes ×
        // 50 globals), and each occurrence spends by its `what` (600 sites).
        let vars: String = (0..50).map(|i| format!("  V{i}: x\n")).collect();
        let jobs: String = (0..20)
            .map(|i| format!("j{i}:\n  script: [echo]\n"))
            .collect();
        let many: String = (0..600)
            .map(|i| format!("j{i}:\n  script: [echo $V]\n"))
            .collect();
        let inputs = [
            format!("variables:\n{vars}{jobs}"),
            format!("variables:\n  V: x\n{many}"),
        ];
        for text in inputs {
            let s = setup(&text);
            let _m = budget::Meter::start(1_000);
            let mut out = Scan::default();
            s.scan(&mut out);
            assert!(out.cut, "{}", &text[..40]);
        }
    }

    #[test]
    fn occurrences_spend_units() {
        // T30 (T27 gap): an occurrence costs at least the 14 units of the T26
        // M1 weight (`budget_memory`'s `occdense`); charged 0, the 600 reads
        // below spend only what their bindings do.
        let many: String = (0..600)
            .map(|i| format!("j{i}:\n  script: [echo $V]\n"))
            .collect();
        let s = setup(&format!("variables:\n  V: x\n{many}"));
        let mut out = Scan::default();
        {
            let _m = budget::Meter::start(usize::MAX / 2);
            s.scan(&mut out);
        }
        let (spent, n) = (budget::spent(), out.occ.len());
        assert!(!out.cut && n >= 600, "{n} occurrences, cut {}", out.cut);
        assert!(spent >= 14 * n, "{spent} units for {n} occurrences");
    }

    #[test]
    fn occ_jobs_times_lists_linear() {
        // B2: 200 jobs share one anchored `script:` list of 50 names: the list
        // is built once, each job binds its entries (one step each).
        let list: String = (0..50).map(|i| format!("  - echo $N{i}\n")).collect();
        let jobs: String = (0..200).map(|i| format!("j{i}:\n  script: *s\n")).collect();
        let s = setup(&format!(".s: &s\n{list}{jobs}"));
        steps::budget(200 * 50 + 1_000);
        let mut out = Scan::default();
        s.scan(&mut out);
        assert!(out.occ.is_empty());
    }

    /// Checkpoint 2b H1: a literal an alias or `!reference` puts at an
    /// image position (`image`, `image.name`, a `services` item) is no use
    /// but reads the definition whose value it is; a `$` there is a use.
    #[test]
    fn occ_alias_literal_at_image_position() {
        let settled = |text: &str| {
            let s = setup(text);
            let mut out = Scan::default();
            s.scan(&mut out);
            out.settle(&s.defs);
            rows(s, &out)
        };
        let alias = "read through an alias";
        for (image, at) in [
            ("image: *i", 6),
            ("image: {name: *i}", 6),
            ("services: [*i]", 6),
        ] {
            let text = format!(
                ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\na:\n  {image}\n"
            );
            assert_eq!(
                settled(&text),
                [row("IMG", 1, 1, alias)],
                "{image} (job at {at})"
            );
        }
        let reference =
            "a:\n  image: reg.example.com/app:1.0\nvariables:\n  IMG: !reference [a, image]\n";
        assert_eq!(
            settled(reference),
            [row("IMG", 1, 1, "read through !reference")]
        );
        // guard: with a `$` the alias is a use (its own reads), no occurrence.
        let used = ".x:\n  img: &i $REG/app:1.0\nvariables:\n  IMG: *i\na:\n  image: *i\n";
        assert_eq!(settled(used), []);
    }

    /// F3 (X1 lane, image-paths alias): a literal an alias or `!reference`
    /// puts at a configured `image-paths` position under `variables:` (which
    /// the scan does not list) is read as an image: an occurrence of each
    /// definition whose value it is, as at `image:` (H1 above).
    #[test]
    fn occ_alias_literal_at_image_path() {
        let settled = |text: &str, paths: &[&str]| {
            let s = setup_with(text, paths);
            let mut out = Scan::default();
            s.scan(&mut out);
            out.settle(&s.defs);
            rows(s, &out)
        };
        let both = |what: &str| [row("IMG", 1, 1, what), row("TOOLS_IMAGE", 1, 1, what)];
        let tools = ["variables.TOOLS_IMAGE"];
        let alias =
            ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: *i\n  IMG: *i\n";
        assert_eq!(settled(alias, &tools), both("read through an alias"));
        let reference = ".x:\n  img: reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: !reference [.x, img]\n  IMG: !reference [.x, img]\n";
        assert_eq!(settled(reference, &tools), both("read through !reference"));
        // A job's variable, in the expanded form.
        let job = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nj:\n  variables:\n    TOOLS_IMAGE: {value: *i}\n  script: [x]\n";
        let expanded = ["*.variables.TOOLS_IMAGE.value"];
        assert_eq!(settled(job, &expanded), both("read through an alias"),);
        // guards: an undeclared variable reads nothing; a `$` is a use.
        assert_eq!(settled(alias, &[]), []);
        let used = ".x:\n  img: &i $REG/app:1.0\nvariables:\n  TOOLS_IMAGE: *i\n  IMG: *i\n";
        assert_eq!(settled(used, &tools), []);
    }
}

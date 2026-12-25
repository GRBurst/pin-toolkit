//! The variable core of the pipeline model: the lexer, `Computed`, bindings,
//! scopes and `compose` (V §6.3-§6.6; D294, D316).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use pin_core::origin::{Composed, DefId, Definition, Failed, FileId, Leaf, Part, Site, Skip};
use pin_core::report::ReasonClass;
use pin_core::share::{TEXT_MAX, clip};

use pin_core::yaml::Style;

use crate::pipeline::budget;
use crate::pipeline::structure::KEYWORDS;
#[cfg(test)]
use crate::pipeline::value::steps;
use crate::pipeline::value::{Inherit, Map, Scalar, Value, inherit};
use crate::psych::{self, Reading};

/// One token of a value: literal text, a variable (`name` is the NAME, `all`
/// the whole token), or an unsupported form (D294 (3)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    Lit(Range<usize>),
    Var {
        name: Range<usize>,
        all: Range<usize>,
    },
    Unsupported(Range<usize>),
}

/// Splits `s` into tokens. `$NAME` and `${NAME}` are variables; `%NAME%` is
/// one only with `percent` (definition values).
pub(crate) fn lex(s: &str, percent: bool) -> Vec<Tok> {
    #[cfg(test)]
    steps::lexed(s.len());
    let mut out = Vec::new();
    let mut lit = 0;
    let mut i = 0;
    while i < s.len() {
        let tok = match s.as_bytes()[i] {
            b'$' => dollar(s, i),
            b'%' if percent => percent_var(s, i),
            _ => None,
        };
        match tok {
            Some((t, end)) => {
                if lit < i {
                    out.push(Tok::Lit(lit..i));
                }
                out.push(t);
                i = end;
                lit = end;
            }
            None => i += s[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    if lit < s.len() {
        out.push(Tok::Lit(lit..s.len()));
    }
    out
}

/// The end of the NAME (`[A-Za-z0-9_]+`) that starts at `from`.
fn name_end(s: &str, from: usize) -> usize {
    let n = s.as_bytes()[from..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    from + n
}

/// The token of a `$` at `i` and its end.
fn dollar(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let rest = &s[at..];
    if rest.starts_with('{') {
        let end = name_end(s, at + 1);
        if end > at + 1 && s[end..].starts_with('}') {
            let name = at + 1..end;
            return Some((
                Tok::Var {
                    name,
                    all: i..end + 1,
                },
                end + 1,
            ));
        }
        let end = s[i..].find('}').map_or(s.len(), |p| i + p + 1);
        return Some((Tok::Unsupported(i..end), end));
    }
    if rest.starts_with("[[") {
        let end = s[i..].find("]]").map_or(s.len(), |p| i + p + 2);
        return Some((Tok::Unsupported(i..end), end));
    }
    let end = name_end(s, at);
    if end > at {
        return Some((
            Tok::Var {
                name: at..end,
                all: i..end,
            },
            end,
        ));
    }
    let end = at + s[at..].chars().next().map_or(0, char::len_utf8);
    Some((Tok::Unsupported(i..end), end))
}

/// `%NAME%` at `i` and its end, or `None` when `%` is literal.
fn percent_var(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let end = name_end(s, at);
    (end > at && s[end..].starts_with('%')).then(|| {
        (
            Tok::Var {
                name: at..end,
                all: i..end + 1,
            },
            end + 1,
        )
    })
}

/// What a `$NAME` resolves to in a scope (V §6.3): a definition, or why its
/// value cannot be read, which the scopes that inherit it share (D706).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    Def(DefId),
    Raw(DefId),
    Unreadable(Rc<Skip>),
}

/// The binding of a value that cannot be read. Jobs may repeat it for a few
/// bytes, so its reason is cut as a printer cuts it and paid for by its length
/// (D706).
fn unreadable(why: Skip) -> Binding {
    let why = cut(why);
    budget::spend(budget::copy_units(why.text.len()));
    Binding::Unreadable(Rc::new(why))
}

/// `why` with its text cut to what is printed of it.
pub(crate) fn cut(why: Skip) -> Skip {
    Skip::new(why.class, clip(&why.text, TEXT_MAX))
}

/// Every definition of the run, one `DefId` per (file, `span.start`, name)
/// (D309). `values` keeps the scalar each definition reads.
#[derive(Default)]
pub(crate) struct Defs {
    list: Vec<Definition>,
    values: Vec<Rc<Scalar>>,
    index: HashMap<(FileId, usize, String), DefId>,
    /// H-1 (T45): the definitions written at each value site (file, `span.start`).
    sites: HashMap<(FileId, usize), Vec<DefId>>,
    /// N6: the sites (file, `span.start`) of frozen definitions (`add_with`).
    frozen_sites: HashSet<(FileId, usize)>,
}

/// The two reader hooks of V1c (D294 (c)): the conditional freeze of a
/// definition (row 42) and the `f:l` display of a file (row 25).
pub(crate) struct ScopeCtx<'a> {
    pub frozen: &'a dyn Fn(&Scalar, &str) -> Option<Skip>,
    /// The `f:l` display of a file (row 25).
    pub display: &'a dyn Fn(FileId) -> String,
}

/// The top-level `variables:` of the merged configuration (§6.3 step 2).
#[derive(Debug, Default)]
pub(crate) struct Globals {
    pub vars: Vars,
    pub failed: Option<Skip>,
    /// The definition a conditional binding shadows, D377.
    pub fallback: BTreeMap<String, DefId>,
}

/// The variables a job sees, with the failure that makes every use of it
/// skip (VD27).
#[derive(Debug, Default)]
pub(crate) struct Scope {
    pub vars: Vars,
    pub failed: Option<Skip>,
    /// The definition a conditional binding shadows, D377.
    pub fallback: BTreeMap<String, DefId>,
}

/// The bindings of a scope (T43 M2, T37 N6): its own over the inherited ones,
/// which every job shares with the global scope instead of copying them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Vars {
    base: Rc<BTreeMap<String, Binding>>,
    /// The inherited names a job keeps (`inherit:variables`); `None`: all.
    keep: Option<BTreeSet<String>>,
    own: BTreeMap<String, Binding>,
}

impl Vars {
    /// The shared bindings of `global` (after `share`) as one job inherits them.
    fn inherited(global: &Vars, keep: Option<BTreeSet<String>>) -> Vars {
        let (base, own) = (Rc::clone(&global.base), BTreeMap::new());
        Vars { base, keep, own }
    }

    /// Moves the own bindings into the shared ones (the global scope, once).
    pub(crate) fn share(&mut self) {
        Rc::make_mut(&mut self.base).append(&mut self.own);
    }

    /// Whether the scope inherits the global `name` (`inherit:variables`).
    pub(crate) fn keeps(&self, name: &str) -> bool {
        self.keep.as_ref().is_none_or(|k| k.contains(name))
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Binding> {
        let inherited = || self.base.get(name).filter(|_| self.keeps(name));
        self.own.get(name).or_else(inherited)
    }

    pub(crate) fn insert(&mut self, name: String, binding: Binding) {
        budget::spend(budget::key_units(name.len()));
        self.own.insert(name, binding);
    }

    /// Every binding, by name.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &Binding)> {
        let mut base = (self.base.iter())
            .filter(|(k, _)| self.keeps(k) && !self.own.contains_key(*k))
            .peekable();
        let mut own = self.own.iter().peekable();
        std::iter::from_fn(move || match (base.peek(), own.peek()) {
            (Some((a, _)), Some((b, _))) if a < b => base.next(),
            (_, Some(_)) => own.next(),
            (Some(_), None) => base.next(),
            (None, None) => None,
        })
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(k, _)| k)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &Binding> {
        self.iter().map(|(_, b)| b)
    }

    #[cfg(test)]
    pub(crate) fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
}

impl From<BTreeMap<String, Binding>> for Vars {
    fn from(own: BTreeMap<String, Binding>) -> Vars {
        Vars {
            own,
            ..Vars::default()
        }
    }
}

impl std::ops::Index<&str> for Vars {
    type Output = Binding;
    fn index(&self, name: &str) -> &Binding {
        self.get(name).expect("a bound name")
    }
}

/// The D309 scope string of a definition, from its top-level key.
pub(crate) fn def_scope(top: Option<&str>) -> String {
    match top {
        None | Some("variables" | "image" | "services") => "top-level".to_string(),
        Some("default") => "default".to_string(),
        Some(k) if KEYWORDS.contains(&k) => format!("key {k}"),
        Some(k) if k.starts_with('.') => format!("hidden job {k}"),
        Some(k) => format!("job {k}"),
    }
}

impl Defs {
    /// Whether the definition written at `at` carries a frozen reason (N6).
    fn frozen_at(&self, at: &Site) -> bool {
        self.frozen_sites.contains(&(at.file, at.span.start))
    }

    /// The definition of `name` written at scalar `s` with an own frozen
    /// reason (rows 23, 34; D326). The index is looked up first (H2), so the
    /// frozen closure runs for a new definition, or for one still unfrozen.
    fn add_with(&mut self, name: &str, s: &Rc<Scalar>, ctx: &ScopeCtx, own: Option<Skip>) -> DefId {
        let key = (s.site.file, s.site.span.start, name.to_string());
        let id = match self.index.get(&key) {
            Some(&id) => {
                let def = &mut self.list[id.0 as usize];
                if def.frozen.is_none() {
                    def.frozen = own.or_else(|| (ctx.frozen)(s, name)).map(cut);
                }
                id
            }
            None => {
                let id =
                    DefId(u32::try_from(self.list.len()).expect("fewer than 2^32 definitions"));
                self.list.push(Definition {
                    id,
                    name: name.to_string(),
                    at: s.site.clone(),
                    // Aliases repeat a scalar, not its key (D706).
                    scope: clip(&def_scope(s.top.as_deref()), TEXT_MAX),
                    frozen: own.or_else(|| (ctx.frozen)(s, name)).map(cut),
                });
                self.values.push(Rc::clone(s));
                self.index.insert(key, id);
                let site = (s.site.file, s.site.span.start);
                self.sites.entry(site).or_default().push(id);
                id
            }
        };
        if self.list[id.0 as usize].frozen.is_some() {
            self.frozen_sites.insert((s.site.file, s.site.span.start));
        }
        id
    }

    /// The definition of `name` written at scalar `s`, created on first
    /// read; a later freeze upgrades it (row 42).
    fn add(&mut self, name: &str, s: &Rc<Scalar>, ctx: &ScopeCtx) -> DefId {
        self.add_with(name, s, ctx, None)
    }

    /// D379: a definition that a conditional include overrides in some
    /// pipeline is read there whenever the rule does not match; it is frozen.
    pub(crate) fn freeze_shadowed(&mut self, shadowed: &BTreeMap<(FileId, usize), String>) {
        for d in self.list.iter_mut().filter(|d| d.frozen.is_none()) {
            let key = (d.at.file, d.at.span.start);
            let Some(rel) = shadowed.get(&key) else {
                continue;
            };
            let text = format!(
                "${} is overridden by a conditionally included file ({rel})",
                d.name
            );
            d.frozen = Some(Skip::new(ReasonClass::Frozen, text));
            self.frozen_sites.insert(key);
        }
    }

    /// Whether some definition of `ids` carries a frozen reason (D487).
    pub(crate) fn any_frozen(&self, ids: &BTreeSet<DefId>) -> bool {
        ids.iter().any(|d| self.list[d.0 as usize].frozen.is_some())
    }

    /// H-1 (T45): the definitions whose value is the scalar at `site`.
    pub(crate) fn at_site(&self, site: (FileId, usize)) -> &[DefId] {
        self.sites.get(&site).map_or(&[], Vec::as_slice)
    }

    /// The scalar a definition reads.
    pub(crate) fn value(&self, id: DefId) -> &Rc<Scalar> {
        &self.values[id.0 as usize]
    }

    /// The definition of `name` whose value is the scalar at `at`.
    pub(crate) fn find(&self, at: &Site, name: &str) -> Option<DefId> {
        let key = (at.file, at.span.start, name.to_string());
        self.index.get(&key).copied()
    }

    /// The name a definition binds.
    pub(crate) fn name(&self, id: DefId) -> &str {
        &self.list[id.0 as usize].name
    }

    /// Every definition, in id order (D309).
    pub(crate) fn into_list(self) -> Vec<Definition> {
        self.list
    }
}

/// Reads one `variables:` entry (D294 (2)).
pub(crate) fn read_binding(name: &str, v: &Value, defs: &mut Defs, ctx: &ScopeCtx) -> Binding {
    match v {
        Value::Scalar(s) if !s.null => match typed(s) {
            Some(skip) => unreadable(skip),
            None => Binding::Def(defs.add(name, s, ctx)),
        },
        Value::Map(m) => read_hash(name, m, defs, ctx),
        Value::Broken(k) => Binding::Unreadable(Rc::clone(k)),
        _ => no_string(name),
    }
}

/// Row 33 (VD28, D327): a plain scalar that GitLab's YAML reads as another
/// type has no known text, so it is a policy skip (quote it).
/// In a followed file the value is named by `<label>:<line>` (D550).
fn typed(s: &Scalar) -> Option<Skip> {
    let reading = reading(s)?;
    if let (Some(at), false) = (s.followed_at(), reading == Reading::Same) {
        let text = match reading {
            Reading::Rejected(w) => {
                format!("unquoted value at {at} is a YAML {w}, which GitLab rejects (quote it)")
            }
            Reading::Unsure => format!(
                "unquoted value at {at} has a line break; GitLab may read it differently (quote it)"
            ),
            _ => format!("unquoted value at {at} is read by GitLab as another text (quote it)"),
        };
        return Some(Skip::new(ReasonClass::Policy, text));
    }
    let written = clip(&s.value, TEXT_MAX);
    let text = match reading {
        Reading::Same => return None,
        Reading::As(r) => format!("unquoted {written} is read by GitLab as {r} (quote it)"),
        Reading::Rejected(w) => {
            format!("unquoted {written} is a YAML {w}, which GitLab rejects (quote it)")
        }
        Reading::Unsure => format!(
            "unquoted {written} has a line break; GitLab may read it differently (quote it)"
        ),
    };
    Some(Skip::new(ReasonClass::Policy, text))
}

/// How GitLab's YAML reads a scalar: `None` when it is quoted or a block, which
/// are strings as written.
fn reading(s: &Scalar) -> Option<Reading> {
    #[cfg(test)]
    steps::tick();
    (s.style == Style::Plain).then(|| psych::read(&s.value))
}

/// N5 (D370): the policy skip of a plain `ref:` that GitLab reads as another
/// text (`1.20` is the float `1.2`): pinning the written text would pin a ref
/// GitLab does not read.
pub(crate) fn typed_ref(s: &Scalar) -> Option<Skip> {
    let Some(Reading::As(typed)) = reading(s) else {
        return None;
    };
    // D550: in a followed file the ref is named by `<label>:<line>`.
    let text = match s.followed_at() {
        Some(at) => format!("the ref at {at} is read by GitLab as another text; quote it"),
        None => format!("the ref {} is read by GitLab as {typed}; quote it", s.value),
    };
    Some(Skip::new(ReasonClass::Policy, text))
}

/// The reading of a variable without a string value (V §6.3).
fn no_string(name: &str) -> Binding {
    unreadable(Skip::new(
        ReasonClass::UnknownValue,
        format!("${name} has no string value"),
    ))
}

/// The hash form `{value, expand, options}` (V §6.3 note, [W7]; D326): the
/// `value:` scalar is the definition site.
fn read_hash(name: &str, m: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> Binding {
    let Some(Value::Scalar(s)) = m.get("value") else {
        return no_string(name);
    };
    if s.null {
        return no_string(name);
    }
    if let Some(skip) = typed(s) {
        return unreadable(skip);
    }
    let raw = matches!(m.get("expand"), Some(Value::Scalar(e)) if e.is_false());
    if raw && s.value.contains('$') {
        let text = format!("${name} has expand: false and contains $");
        return unreadable(Skip::new(ReasonClass::Policy, text));
    }
    let own = m.get("options").map(|_| {
        let text = format!("${name} has options: (the value must stay one of them)");
        Skip::new(ReasonClass::Frozen, text)
    });
    let id = defs.add_with(name, s, ctx, own);
    if raw {
        Binding::Raw(id)
    } else {
        Binding::Def(id)
    }
}

/// The variables of a map, each read by [`read_binding`].
fn bindings_of(m: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> BTreeMap<String, Binding> {
    m.iter()
        .map(|(k, v)| (k.to_string(), read_binding(k, v, defs, ctx)))
        .collect()
}

/// The maps of a `rules:` list, nested lists flattened at any depth (D341),
/// each map and list read once (H2, D342).
#[derive(Default)]
struct RuleWalk<'a> {
    maps: Vec<&'a Map>,
    seen_maps: HashSet<*const Map>,
    seen_lists: HashSet<*const Vec<Value>>,
}

impl<'a> RuleWalk<'a> {
    fn list(&mut self, items: &'a Rc<Vec<Value>>) {
        if !self.seen_lists.insert(Rc::as_ptr(items)) {
            return;
        }
        for item in items.iter() {
            #[cfg(test)]
            steps::tick();
            match item {
                Value::Map(m) if self.seen_maps.insert(Rc::as_ptr(m)) => self.maps.push(m),
                Value::Seq(inner) => self.list(inner),
                _ => {}
            }
        }
    }
}

/// The names a `rules:` list sets through `variables:` (row 25; D325; D341),
/// the first rule's value first, one entry per name (D342).
fn rule_bindings(rules: Option<&Value>, ctx: &ScopeCtx) -> Vec<(String, Binding)> {
    let mut walk = RuleWalk::default();
    if let Some(Value::Seq(items)) = rules {
        walk.list(items);
    }
    let mut names = BTreeSet::new();
    let mut seen_vars = HashSet::new();
    let mut out = Vec::new();
    for rule in walk.maps {
        // H1 (T28): a `variables:` map shared by rules adds no new name.
        let Some(Value::Map(vars)) = rule.get("variables") else {
            continue;
        };
        if !seen_vars.insert(Rc::as_ptr(vars)) {
            continue;
        }
        for (name, v) in vars.iter() {
            #[cfg(test)]
            steps::tick();
            if !names.insert(name) {
                continue;
            }
            let at = match v {
                Value::Scalar(s) => {
                    format!(" ({}:{})", (ctx.display)(s.site.file), s.site.line + 1)
                }
                _ => String::new(),
            };
            let text = format!("${name} is set by rules:variables{at}");
            // Each list keeps its names; lists may share a map (D706).
            budget::spend(budget::key_units(name.len()));
            let binding = unreadable(Skip::new(ReasonClass::UnknownValue, text));
            out.push((name.to_owned(), binding));
        }
    }
    out
}

/// The names of `parallel: matrix:` (row 24; VD18; [W5]; D325). Each row is
/// read once per `Rc` and each name once (H2, D342); rows are not flattened.
fn matrix_bindings(parallel: Option<&Value>) -> Vec<(String, Binding)> {
    let Some(Value::Map(p)) = parallel else {
        return Vec::new();
    };
    let Some(Value::Seq(rows)) = p.get("matrix") else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut names = BTreeSet::new();
    for row in rows.iter() {
        #[cfg(test)]
        steps::tick();
        let Value::Map(m) = row else { continue };
        if !seen.insert(Rc::as_ptr(m)) {
            continue;
        }
        for (name, _) in m.iter() {
            #[cfg(test)]
            steps::tick();
            names.insert(name);
        }
    }
    names
        .into_iter()
        .map(|name| {
            let text = format!("${name} comes from parallel:matrix");
            budget::spend(budget::key_units(name.len()));
            (
                name.to_owned(),
                unreadable(Skip::new(ReasonClass::Policy, text)),
            )
        })
        .collect()
}

/// The `rules:` and `matrix:` bindings of one pipeline by the address of the
/// list (H1, T28; D342): jobs that share a list (an alias, `extends`) read it
/// once. Each entry keeps its list alive, so an address is never reused.
#[derive(Default)]
pub(crate) struct ListMemo {
    rules: HashMap<*const Vec<Value>, Listed>,
    matrix: HashMap<*const Vec<Value>, Listed>,
}

/// A list kept alive, and the bindings it sets.
type Listed = (Rc<Vec<Value>>, Vec<(String, Binding)>);

impl ListMemo {
    fn rules(&mut self, rules: Option<&Value>, ctx: &ScopeCtx) -> &[(String, Binding)] {
        let Some(Value::Seq(list)) = rules else {
            return &[];
        };
        let entry = self.rules.entry(Rc::as_ptr(list));
        &entry
            .or_insert_with(|| (Rc::clone(list), rule_bindings(rules, ctx)))
            .1
    }

    fn matrix(&mut self, parallel: Option<&Value>) -> &[(String, Binding)] {
        let Some(Value::Map(p)) = parallel else {
            return &[];
        };
        let Some(Value::Seq(rows)) = p.get("matrix") else {
            return &[];
        };
        let entry = self.matrix.entry(Rc::as_ptr(rows));
        &entry
            .or_insert_with(|| (Rc::clone(rows), matrix_bindings(parallel)))
            .1
    }
}

/// Lays conditional bindings (`rules:variables`, `matrix`, `workflow:rules`) over
/// `vars` (D377): an `Unreadable` one that replaces a `Def` or `Raw` keeps the
/// replaced definition as the name's fallback (it replaces an `Unreadable`:
/// the fallback below stays); a `Def` or `Raw` one drops it.
pub(crate) fn overlay<'b>(
    vars: &mut Vars,
    fallback: &mut BTreeMap<String, DefId>,
    bindings: impl IntoIterator<Item = &'b (String, Binding)>,
) {
    for (name, binding) in bindings {
        // D366: one step per (scope, name), review L6.
        #[cfg(test)]
        steps::tick();
        match (binding, vars.get(name)) {
            (Binding::Unreadable(_), Some(Binding::Def(id) | Binding::Raw(id))) => {
                fallback.insert(name.clone(), *id);
            }
            (Binding::Unreadable(_), _) => {}
            _ => {
                fallback.remove(name);
            }
        }
        vars.insert(name.clone(), binding.clone());
    }
}

/// The bindings of the names a parent pipeline forwards (VD19, D365): the
/// child's own definition is no longer what a reader sees.
pub(crate) fn forwarded_bindings(names: &BTreeSet<String>) -> Vec<(String, Binding)> {
    names
        .iter()
        .map(|name| {
            let text = format!("${name} is forwarded from the parent pipeline (not modelled)");
            budget::spend(budget::key_units(name.len()));
            (
                name.clone(),
                unreadable(Skip::new(ReasonClass::Policy, text)),
            )
        })
        .collect()
}

/// The top-level `variables:` of `config` (§6.3 step 2, L5).
pub(crate) fn global_bindings(config: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> Globals {
    let mut globals = match config.get("variables") {
        Some(Value::Map(m)) => Globals {
            vars: bindings_of(m, defs, ctx).into(),
            failed: None,
            fallback: BTreeMap::new(),
        },
        Some(Value::Broken(s)) => Globals {
            vars: Vars::default(),
            failed: Some((**s).clone()),
            fallback: BTreeMap::new(),
        },
        _ => Globals::default(),
    };
    // `workflow:rules:variables` sits above the top-level ones (D324).
    let workflow = match config.get("workflow") {
        Some(Value::Map(w)) => w.get("rules"),
        _ => None,
    };
    let rules = rule_bindings(workflow, ctx);
    overlay(&mut globals.vars, &mut globals.fallback, &rules);
    globals.vars.share();
    globals
}

/// The scope of one job (§6.3 step 3, VD27): `written` is the job as
/// written, `job` the job after `extends` and `!reference`.
pub(crate) fn job_scope(
    name: &str,
    written: Option<&Map>,
    job: &Map,
    global: &Globals,
    defs: &mut Defs,
    ctx: &ScopeCtx,
    lists: &mut ListMemo,
) -> Scope {
    let keep = match inherit(job, "variables") {
        Inherit::All => None,
        Inherit::Nothing => Some(BTreeSet::new()),
        Inherit::Only(names) => Some(names),
    };
    // M2 (T43): every job copies its list of kept names.
    budget::spend(
        keep.iter()
            .flatten()
            .map(|k| budget::key_units(k.len()))
            .sum(),
    );
    let kept = |k: &String| keep.as_ref().is_none_or(|keep| keep.contains(k));
    // Test-only: each fallback a job copies from the global scope is one step (L2).
    let fallback = (global.fallback.iter().filter(|(k, _)| kept(k))).map(|(k, id)| {
        #[cfg(test)]
        steps::tick();
        budget::spend(budget::key_units(k.len()));
        (k.clone(), *id)
    });
    let mut scope = Scope {
        fallback: fallback.collect(),
        vars: Vars::inherited(&global.vars, keep),
        failed: global.failed.clone(),
    };
    match job.get("variables") {
        Some(Value::Map(m)) => {
            // The job's own variables always apply: they beat the workflow's.
            for (name, binding) in bindings_of(m, defs, ctx) {
                scope.fallback.remove(&name);
                scope.vars.insert(name, binding);
            }
        }
        Some(Value::Broken(s)) => scope.failed = Some((**s).clone()),
        _ => {}
    }
    // Matrix values override the job's variables; `rules:variables` win over
    // everything (D324, D325).
    let matrix = lists.matrix(job.get("parallel"));
    overlay(&mut scope.vars, &mut scope.fallback, matrix);
    let rules = lists.rules(job.get("rules"), ctx);
    overlay(&mut scope.vars, &mut scope.fallback, rules);
    let written_empty = matches!(
        written.and_then(|w| w.get("variables")),
        Some(Value::Map(m)) if m.iter().next().is_none()
    );
    if written_empty {
        scope.failed = Some(Skip::new(
            ReasonClass::UnknownValue,
            format!("job {name} has variables: {{}} (GitLab's docs and source disagree)"),
        ));
    }
    scope
}

/// The environment of a composition (D294 (d)): the computed names, and the
/// orphan root whose undefined names get row 47's text.
pub struct Env<'a> {
    pub computed: &'a Computed,
    pub orphan: Option<&'a str>,
    /// The include sink (V §6.6, D333): the merged configuration. `%NAME%` is
    /// lexed and CI-file names read as empty. `None` for a file's own uses.
    pub(crate) include: Option<&'a Map>,
}

impl<'a> Env<'a> {
    pub fn new(computed: &'a Computed) -> Self {
        Self {
            computed,
            orphan: None,
            include: None,
        }
    }
}

/// Composes a `$`-bearing value into its parts (V §5.1, §6.4). Every
/// definition read is kept, also past a failure (VD37).
pub(crate) fn compose(
    at: &Scalar,
    scope: &Scope,
    defs: &Defs,
    env: &Env,
) -> Result<Composed, Failed> {
    compose_all(&[at], scope, defs, env)
}

/// `{project}@{ref}` (V §5.5, D332).
pub(crate) fn compose_pair(
    project: &Scalar,
    reference: &Scalar,
    scope: &Scope,
    defs: &Defs,
    env: &Env,
) -> Result<Composed, Failed> {
    compose_all(&[project, reference], scope, defs, env)
}

/// Composes the scalars in order, one `State` for all of them (budget, first
/// failure, every definition read); a computed `@` joins consecutive scalars.
fn compose_all(ats: &[&Scalar], scope: &Scope, defs: &Defs, env: &Env) -> Result<Composed, Failed> {
    let mut st = State::default();
    let mut parts = Vec::new();
    for (i, at) in ats.iter().enumerate() {
        if i > 0 {
            let at = "@".to_string();
            st.push(
                &mut parts,
                Part::Computed {
                    name: at.clone(),
                    value: at,
                },
            );
        }
        parts.extend(expand(at, env.include.is_some(), scope, defs, env, &mut st));
    }
    match st.first {
        None => {
            parts.shrink_to_fit(); // kept per use, mostly one part
            Ok(Composed { parts })
        }
        Some(reason) => Err(Failed {
            reason,
            defs: st.read,
            as_seen: None,
            refused: None,
        }),
    }
}

/// What one composition has read and failed on so far.
#[derive(Default)]
struct State {
    read: BTreeSet<DefId>,
    /// The first failure wins; composition goes on (VD37).
    first: Option<Skip>,
    /// The definitions being expanded, outermost first.
    stack: Vec<String>,
    parts: usize,
    bytes: usize,
}

impl State {
    fn fail(&mut self, skip: Skip) {
        self.first.get_or_insert(skip);
    }

    /// `fail` with a reason built only when it is the first failure (L1).
    fn fail_with(&mut self, skip: impl FnOnce() -> Skip) {
        if self.first.is_none() {
            self.first = Some(skip());
        }
    }

    /// Adds a part to `out`, its text bytes counted against the budget (D316;
    /// the parts are counted per token in `expand`).
    fn push(&mut self, out: &mut Vec<Part>, part: Part) {
        self.bytes += match &part {
            Part::Literal { text, .. } => text.len(),
            Part::Computed { value, .. } => value.len(),
            Part::Var { .. } => 0,
        };
        out.push(part);
    }
}

/// The expansion budget (D316): the tokens and text bytes one composition
/// may read, a hostile-input cap (GitLab's `check_expanded_size!`).
const MAX_PARTS: usize = 10_000;
const MAX_BYTES: usize = 64 * 1024;
/// The nesting cap (M1, T35): a definition may name definitions this deep, so
/// the recursion and the `Part` tree stay bounded whatever the input.
const MAX_DEPTH: usize = 64;

/// The parts of `s` (a use or a definition value, `percent` by D294 (3)).
fn expand(
    s: &Scalar,
    percent: bool,
    scope: &Scope,
    defs: &Defs,
    env: &Env,
    st: &mut State,
) -> Vec<Part> {
    let toks = lex(&s.value, percent);
    // Of the exact size when all goes well: each use keeps its parts (D707).
    let mut out = Vec::with_capacity(toks.len().min(MAX_PARTS));
    for tok in toks {
        #[cfg(test)]
        steps::tick();
        if st.parts > MAX_PARTS || st.bytes > MAX_BYTES {
            st.fail(Skip::new(
                ReasonClass::UnknownValue,
                "variable expansion too large",
            ));
            break;
        }
        // M2 (T28): every token is charged, also one that builds nothing (`$$`,
        // a failing name): one part, and the bytes a literal's push does not count.
        st.parts += 1;
        if let Tok::Var { all: r, .. } | Tok::Unsupported(r) = &tok {
            st.bytes += r.len();
        }
        match tok {
            Tok::Lit(range) => st.push(
                &mut out,
                Part::Literal {
                    at: s.site.clone(),
                    text: s.value[range.clone()].to_string(),
                    range,
                },
            ),
            Tok::Unsupported(range) => st.fail(unsupported_in(s, &s.value[range])),
            Tok::Var { name, .. } => {
                let name = &s.value[name];
                if let Some(i) = st.stack.iter().position(|n| n == name) {
                    let path: Vec<String> = st.stack[i..]
                        .iter()
                        .map(String::as_str)
                        .chain([name])
                        .map(|n| format!("${n}"))
                        .collect();
                    let text = format!("variable cycle: {}", path.join(" -> "));
                    st.fail(Skip::new(ReasonClass::Policy, text));
                    continue;
                }
                match scope.vars.get(name) {
                    Some(Binding::Def(id)) => {
                        if let Some(parts) = nested(name, *id, scope, defs, env, st) {
                            st.push(&mut out, Part::Var { def: *id, parts });
                        }
                    }
                    Some(Binding::Raw(id)) => {
                        st.read.insert(*id);
                        let v = defs.value(*id);
                        let mut parts = Vec::with_capacity(1);
                        st.push(
                            &mut parts,
                            Part::Literal {
                                at: v.site.clone(),
                                range: 0..v.value.len(),
                                text: v.value.clone(),
                            },
                        );
                        st.push(&mut out, Part::Var { def: *id, parts });
                    }
                    Some(Binding::Unreadable(k)) => {
                        st.fail_with(|| (**k).clone());
                        // D377: the shadowed definition is read whenever the rule does not
                        // match, and so is what its value reads (T37 H1); its parts are unused.
                        if let Some(&id) = scope.fallback.get(name) {
                            st.read.insert(id);
                            nested(name, id, scope, defs, env, st);
                        }
                    }
                    None => match env.computed.get(name) {
                        Some(Ok(value)) => st.push(
                            &mut out,
                            Part::Computed {
                                name: name.to_string(),
                                value,
                            },
                        ),
                        Some(Err(k)) => st.fail(k),
                        // L1 (T35): the reason is built only for the first failure.
                        None => match env.include {
                            Some(merged) => st.fail_with(|| include_var(name, merged)),
                            None => st.fail(undefined(s, name, env.orphan)),
                        },
                    },
                }
            }
        }
    }
    // Kept as long as the use: room for four parts to hold one is most of what
    // a name keeps (D638).
    out.shrink_to_fit();
    out
}

/// Reads definition `id` of `name` and expands its value one level deeper
/// (`None` past `MAX_DEPTH`).
fn nested(
    name: &str,
    id: DefId,
    scope: &Scope,
    defs: &Defs,
    env: &Env,
    st: &mut State,
) -> Option<Vec<Part>> {
    if st.stack.len() >= MAX_DEPTH {
        st.fail(Skip::new(
            ReasonClass::UnknownValue,
            format!(
                "variable expansion too deep: more than {MAX_DEPTH} nested definitions (at ${name})"
            ),
        ));
        return None;
    }
    st.read.insert(id);
    st.stack.push(name.to_string());
    let parts = expand(defs.value(id), true, scope, defs, env, st);
    st.stack.pop();
    Some(parts)
}

/// A name the include sink does not know (rows 37–38, D333): a CI-file
/// variable (policy) or a settings or trigger one (unknown-value).
pub(crate) fn include_var(name: &str, merged: &Map) -> Skip {
    // Test-only step: the reason is built once per failing token (L1).
    #[cfg(test)]
    steps::tick();
    let ci_file = matches!(merged.get("variables"), Some(Value::Map(v)) if v.get(name).is_some());
    if ci_file {
        let text = format!(
            "${name} in include: (CI-file variables do not apply here; GitLab reads it as empty)"
        );
        Skip::new(ReasonClass::Policy, text)
    } else {
        let text = format!("${name} in include: (a settings or trigger variable)");
        Skip::new(ReasonClass::UnknownValue, text)
    }
}

/// A name that no scope, computed value or definition gives (rows 15, 47).
/// Used in a followed file, the name is named by `<label>:<line>` of the
/// use, never as written (D562, D550, VD62).
fn undefined(s: &Scalar, name: &str, orphan: Option<&str>) -> Skip {
    let name = match s.followed_at() {
        Some(at) => format!("the variable at {at}"),
        None => format!("${name}"),
    };
    let text = match orphan {
        Some(f) => format!(
            "{name} is not defined in {f} or its includes (no file in this repository includes {f})"
        ),
        None => format!(
            "{name} is not defined in the CI files (a settings, group, instance or run-time variable)"
        ),
    };
    Skip::new(ReasonClass::UnknownValue, text)
}

/// The gates of a use (D307), in order: the pipeline is incomplete, an
/// `extends` or `!reference` error, a failed scope. The first `Some` replaces
/// the outcome and keeps the definitions read (VD37).
pub(crate) fn finish(
    value: Result<Composed, Failed>,
    gates: [Option<&Skip>; 3],
) -> Result<Composed, Failed> {
    let Some(gate) = gates.into_iter().flatten().next() else {
        return value;
    };
    let defs = match value {
        Ok(c) => c.defs(),
        Err(f) => f.defs,
    };
    Err(Failed {
        reason: gate.clone(),
        defs,
        as_seen: None,
        refused: None,
    })
}

/// [`finish`] for a use whose only gate is an unread external include
/// (`unseen`, D487; V §5.2): a composed value is kept as `Failed.as_seen`.
pub(crate) fn finish_seen(
    value: Result<Composed, Failed>,
    gates: [Option<&Skip>; 3],
    unseen: bool,
) -> Result<Composed, Failed> {
    match (gates, value) {
        ([Some(gate), None, None], Ok(c)) if unseen => Err(Failed {
            reason: gate.clone(),
            defs: c.defs(),
            as_seen: Some(c),
            refused: None,
        }),
        (gates, value) => finish(value, gates),
    }
}

/// The text of an unsupported `$` form (D294 (3), class `policy`; rows 30–32,
/// D329): `$$` and `$[[ … ]]` name their own reason.
pub(crate) fn unsupported_text(tok: &str) -> Skip {
    let text = match tok {
        "$$" => "$$ escape (not modelled)".to_owned(),
        t if t.starts_with("$[[") => format!("{t} interpolation (step 2)"),
        t => format!("unsupported expansion {t}"),
    };
    Skip::new(ReasonClass::Policy, text)
}

/// `unsupported_text` of token `tok` of `s`; in a followed file named by
/// `<label>:<line>` and the kind of form, never the token (D550, VD62).
fn unsupported_in(s: &Scalar, tok: &str) -> Skip {
    let at = match s.followed_at() {
        Some(at) if tok != "$$" => at,
        _ => return unsupported_text(tok),
    };
    let text = match tok.starts_with("$[[") {
        true => format!("$[[ ]] interpolation at {at} (step 2)"),
        false => format!("unsupported expansion at {at}"),
    };
    Skip::new(ReasonClass::Policy, text)
}

/// The tail check (hook (e), rows 13 and 36; V §5.4 step 3; D331): a computed
/// tail and an unfrozen literal tail that is not written verbatim are use-level
/// skips (policy). A frozen tail is left to V1d.
pub(crate) fn tail_check(value: Result<Composed, Failed>, defs: &Defs) -> Result<Composed, Failed> {
    let Ok(c) = value else { return value };
    let text = match c.tail() {
        Some(Leaf::Computed { name, .. }) => {
            format!("the reference ends in ${name} (computed; nothing to edit)")
        }
        Some(Leaf::Literal { at, .. }) if at.verbatim.is_none() && !defs.frozen_at(at) => {
            "edit site has escapes".to_owned()
        }
        _ => return Ok(c),
    };
    Err(Failed {
        reason: Skip::new(ReasonClass::Policy, text),
        defs: c.defs(),
        as_seen: None,
        refused: Some(c),
    })
}

/// The values the run computes (`CI_*`, D294 (5)): a name maps to its text
/// or to the skip that explains why there is none. With `run_time` on
/// (V1c, D321), an unlisted `CI_*` or `GITLAB_*` name is set at run time.
#[derive(Clone, Debug, Default)]
pub struct Computed {
    values: BTreeMap<String, Result<String, Skip>>,
    run_time: bool,
}

impl Computed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: Result<String, Skip>) -> Self {
        self.values.insert(name.to_string(), value);
        self
    }

    /// Unlisted `CI_*` and `GITLAB_*` names read as set at run time (§6.5, D321).
    pub fn with_run_time(mut self) -> Self {
        self.run_time = true;
        self
    }

    pub fn get(&self, name: &str) -> Option<Result<String, Skip>> {
        if let Some(v) = self.values.get(name) {
            return Some(v.clone());
        }
        let run_time = self.run_time && (name.starts_with("CI_") || name.starts_with("GITLAB_"));
        run_time.then(|| {
            Err(Skip::new(
                ReasonClass::UnknownValue,
                format!("${name} is set at run time"),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::report::ReasonClass;

    use pin_core::origin::Leaf;

    use crate::pipeline::value::parse_map;

    /// D366 (review L6): an overlay costs one step per binding, so a
    /// forwarded name overlaid into every job scope is jobs × names steps.
    #[test]
    fn overlay_ticks_per_binding() {
        let bindings: Vec<(String, Binding)> = (0..3)
            .map(|i| (format!("V{i}"), Binding::Def(DefId(i))))
            .collect();
        let (mut vars, mut fallback) = (Vars::default(), BTreeMap::new());
        steps::budget(3);
        overlay(&mut vars, &mut fallback, &bindings);
        let over = std::panic::catch_unwind(move || {
            steps::budget(2);
            overlay(&mut vars, &mut fallback, &bindings);
        });
        steps::budget(usize::MAX);
        assert!(over.is_err(), "3 bindings exceed a budget of 2");
    }

    #[test]
    fn lex_dollar_forms() {
        // a $X - ${Y} b
        assert_eq!(
            lex("a$X-${Y}b", false),
            [
                Tok::Lit(0..1),
                Tok::Var {
                    name: 2..3,
                    all: 1..3
                },
                Tok::Lit(3..4),
                Tok::Var {
                    name: 6..7,
                    all: 4..8
                },
                Tok::Lit(8..9),
            ]
        );
        // NAME keeps its digits
        assert_eq!(
            lex("$X1", false),
            [Tok::Var {
                name: 1..3,
                all: 0..3
            }]
        );
    }

    #[test]
    fn lex_percent_only_in_definitions() {
        assert_eq!(
            lex("%X%", true),
            [Tok::Var {
                name: 1..2,
                all: 0..3
            }]
        );
        assert_eq!(lex("%X%", false), [Tok::Lit(0..3)]);
    }

    #[test]
    fn lex_unsupported() {
        assert_eq!(lex("${X:-y}", false), [Tok::Unsupported(0..7)]);
        assert_eq!(lex("$$", false), [Tok::Unsupported(0..2)]);
        assert_eq!(lex("$[[ inputs.a ]]", false), [Tok::Unsupported(0..15)]);
        assert_eq!(lex("$", false), [Tok::Unsupported(0..1)]);
    }

    fn ctx_none() -> (
        impl Fn(&Scalar, &str) -> Option<Skip>,
        impl Fn(FileId) -> String,
    ) {
        (|_: &Scalar, _: &str| None, |_: FileId| "c.yml".to_string())
    }

    /// The 1-based line of the first `needle` in `text`.
    fn line_of(text: &str, needle: &str) -> usize {
        text[..text.find(needle).expect("needle")]
            .matches('\n')
            .count()
            + 1
    }

    fn scope_of(text: &str, job: &str) -> (Globals, Scope, Defs) {
        let config = parse_map(text);
        let job_map = match config.get(job) {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{job}: {other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        let scope = job_scope(
            job,
            Some(&job_map),
            &job_map,
            &globals,
            &mut defs,
            &cx,
            &mut ListMemo::default(),
        );
        (globals, scope, defs)
    }

    /// T43 M2: a binding, a fallback a job copies and a kept-name list spend
    /// by the bytes of their names, so long names cannot multiply the memory
    /// one unit stands for.
    #[test]
    fn long_names_spend_by_bytes() {
        let (long, kept) = ("F".repeat(640), "K".repeat(640));
        let mut vars = Vars::default();
        {
            let _m = budget::Meter::start(10);
            let skip = Skip::new(ReasonClass::Policy, "x");
            vars.insert(long.clone(), Binding::Unreadable(skip.into()));
            assert!(budget::over(), "a 640-byte binding is 11 units");
        }
        let text = format!(
            "workflow:\n  rules:\n    - if: $X\n      variables: {{{long}: w}}\nvariables:\n  {long}: g\nja:\n  script: [x]\njb:\n  inherit:\n    variables: [{kept}]\n"
        );
        let config = parse_map(&text);
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        assert!(globals.fallback.contains_key(&long));
        for (name, what) in [("ja", "the fallback"), ("jb", "the kept names")] {
            let Some(Value::Map(job)) = config.get(name) else {
                panic!("{name}")
            };
            let mut lists = ListMemo::default();
            let _m = budget::Meter::start(10);
            job_scope(name, Some(job), job, &globals, &mut defs, &cx, &mut lists);
            assert!(budget::over(), "{what}");
        }
    }

    /// T43 M2, T37 N6 (review: J = 10k jobs × G = 2k globals took 1.8 GB): a
    /// job scope shares the global bindings instead of copying them, so the
    /// scopes of J jobs cost steps in J + G, not J × G. A copy spends no step,
    /// so the test checks the sharing itself (T45 L-1).
    #[test]
    fn job_scope_shares_globals() {
        let (j, g) = (200, 200);
        let globals: String = (0..g).map(|i| format!("  G{i}: g\n")).collect();
        let jobs: String = (0..j)
            .map(|i| format!("j{i}:\n  variables:\n    OWN: o\n  image: $G1\n"))
            .collect();
        let config = parse_map(&format!("variables:\n{globals}{jobs}"));
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        let mut lists = ListMemo::default();
        steps::budget(10 * (j + g));
        for i in 0..j {
            let Some(Value::Map(job)) = config.get(&format!("j{i}")) else {
                panic!("j{i}")
            };
            let scope = job_scope("j", Some(job), job, &globals, &mut defs, &cx, &mut lists);
            assert!(matches!(scope.vars.get("G1"), Some(Binding::Def(_))));
            assert!(matches!(scope.vars.get("OWN"), Some(Binding::Def(_))));
            assert!(Rc::ptr_eq(&scope.vars.base, &globals.vars.base));
            assert_eq!(scope.vars.own.len(), 1, "only the job's own binding");
        }
    }

    fn def_value<'a>(defs: &'a Defs, b: &Binding) -> &'a str {
        match b {
            Binding::Def(id) => &defs.values[id.0 as usize].value,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn job_overrides_global() {
        let (_, scope, defs) = scope_of(
            "variables:\n  IMG: g:1\nbuild:\n  variables:\n    IMG: j:1\n  image: $IMG\n",
            "build",
        );
        assert_eq!(def_value(&defs, &scope.vars["IMG"]), "j:1");
    }

    #[test]
    fn inherit_variables_false_and_list() {
        let (_, scope, _) = scope_of(
            "variables:\n  A: a\n  B: b\nj:\n  inherit:\n    variables: [A]\n  image: x\n",
            "j",
        );
        assert_eq!(scope.vars.keys().collect::<Vec<_>>(), ["A"]);
        let (_, scope, _) = scope_of(
            "variables:\n  A: a\nj:\n  inherit:\n    variables: false\n  image: x\n",
            "j",
        );
        assert!(scope.vars.is_empty());
    }

    #[test]
    fn variables_null_after_extends_keeps_only_global() {
        let (_, scope, _) = scope_of(
            "variables:\n  IMG: g:1\n.base:\n  variables:\n    IMG: b:1\nbuild:\n  extends: .base\n  variables: null\n  image: $IMG\n",
            "build",
        );
        assert!(scope.failed.is_none());
        assert_eq!(scope.vars.keys().collect::<Vec<_>>(), ["IMG"]);
    }

    #[test]
    fn empty_job_variables_fails_scope() {
        let (_, scope, _) = scope_of(
            "variables:\n  IMG: g:1\nbuild:\n  variables: {}\n  image: $IMG\n",
            "build",
        );
        assert_eq!(
            scope.failed,
            Some(Skip::new(
                ReasonClass::UnknownValue,
                "job build has variables: {} (GitLab's docs and source disagree)"
            ))
        );
    }

    #[test]
    fn non_string_value_unreadable() {
        let (_, scope, _) = scope_of(
            "build:\n  variables:\n    A: [1]\n    B:\n  image: x\n",
            "build",
        );
        for name in ["A", "B"] {
            assert_eq!(
                scope.vars[name],
                Binding::Unreadable(Rc::new(Skip::new(
                    ReasonClass::UnknownValue,
                    format!("${name} has no string value")
                )))
            );
        }
    }

    #[test]
    fn def_ids_per_site_and_name() {
        let config = parse_map("variables:\n  A: a\n  B: b\n");
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let first = read_binding("A", &a, &mut defs, &cx);
        let again = read_binding("A", &a, &mut defs, &cx);
        assert_eq!(first, again);
        assert_eq!(defs.list.len(), 1);
        let other = read_binding("B", &a, &mut defs, &cx);
        assert_ne!(first, other);
        assert_eq!(defs.list.len(), 2);
        assert_eq!(defs.list[0].id, DefId(0));
    }

    #[test]
    fn def_scope_strings() {
        assert_eq!(def_scope(None), "top-level");
        assert_eq!(def_scope(Some("variables")), "top-level");
        assert_eq!(def_scope(Some("image")), "top-level");
        assert_eq!(def_scope(Some("default")), "default");
        assert_eq!(def_scope(Some("stages")), "key stages");
        assert_eq!(def_scope(Some(".tpl")), "hidden job .tpl");
        assert_eq!(def_scope(Some("build")), "job build");
    }

    #[test]
    fn add_with_own_reason() {
        let config = parse_map("variables:\n  A: a\n");
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let Value::Scalar(s) = &a else { unreachable!() };
        let own = || Some(Skip::new(ReasonClass::Frozen, "o"));
        let mut defs = Defs::default();
        let id = defs.add_with("A", s, &cx, own());
        assert_eq!(defs.list[id.0 as usize].frozen, own());
        assert_eq!(defs.add("A", s, &cx), id);
        assert_eq!(defs.list[id.0 as usize].frozen, own());
    }

    #[test]
    fn add_with_own_beats_ctx() {
        let config = parse_map("variables:\n  A: a\n");
        let c = |_: &Scalar, _: &str| Some(Skip::new(ReasonClass::Frozen, "c"));
        let display = |_: FileId| String::new();
        let cx = ScopeCtx {
            frozen: &c,
            display: &display,
        };
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let Value::Scalar(s) = &a else { unreachable!() };
        let mut defs = Defs::default();
        let id = defs.add_with("A", s, &cx, Some(Skip::new(ReasonClass::Frozen, "o")));
        assert_eq!(
            defs.list[id.0 as usize].frozen.as_ref().map(|k| &*k.text),
            Some("o")
        );
        let mut plain = Defs::default();
        let id = plain.add("A", s, &cx);
        assert_eq!(
            plain.list[id.0 as usize].frozen.as_ref().map(|k| &*k.text),
            Some("c")
        );
    }

    fn read_one(text: &str) -> (Binding, Defs) {
        let config = parse_map(text);
        let v = config.get("X").expect("X").clone();
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let b = read_binding("X", &v, &mut defs, &cx);
        (b, defs)
    }

    fn policy(text: &str) -> Binding {
        Binding::Unreadable(Rc::new(Skip::new(ReasonClass::Policy, text.to_string())))
    }

    #[test]
    fn typed_plain_skips() {
        let cases = [
            (
                "GO: 1.20\n",
                "unquoted 1.20 is read by GitLab as 1.2 (quote it)",
            ),
            ("A: 010\n", "unquoted 010 is read by GitLab as 8 (quote it)"),
            (
                "D: 2024-01-01\n",
                "unquoted 2024-01-01 is a YAML date, which GitLab rejects (quote it)",
            ),
            (
                "GO:\n  value: 1.20\n",
                "unquoted 1.20 is read by GitLab as 1.2 (quote it)",
            ),
            (
                "A: on\n\n  on\n",
                "unquoted on\non has a line break; GitLab may read it differently (quote it)",
            ),
        ];
        for (text, skip) in cases {
            let name = text.split(':').next().unwrap();
            let config = parse_map(text);
            let v = config.get(name).expect("name").clone();
            let (frozen, display) = ctx_none();
            let cx = ScopeCtx {
                frozen: &frozen,
                display: &display,
            };
            let b = read_binding(name, &v, &mut Defs::default(), &cx);
            assert_eq!(b, policy(skip), "{text}");
        }
    }

    #[test]
    fn typed_same_reads() {
        for t in ["1", "1.26", "true", "latest", "v1.2"] {
            for text in [format!("X: {t}\n"), format!("X:\n  value: {t}\n")] {
                let (b, _) = read_one(&text);
                assert!(matches!(b, Binding::Def(_)), "{text}: {b:?}");
            }
        }
        for t in ["1.20", "010", "2024-01-01", "on", "nUlL", ".inf"] {
            for q in ["'", "\""] {
                for text in [
                    format!("X: {q}{t}{q}\n"),
                    format!("X:\n  value: {q}{t}{q}\n"),
                ] {
                    let (b, _) = read_one(&text);
                    assert!(matches!(b, Binding::Def(_)), "{text}: {b:?}");
                }
            }
            let (b, _) = read_one(&format!("X: {t}\n"));
            assert!(matches!(b, Binding::Unreadable(_)), "{t}: {b:?}");
        }
    }

    #[test]
    fn typed_block_never_typed() {
        let (b, _) = read_one("X: |-\n  1.20\n");
        assert!(matches!(b, Binding::Def(_)), "{b:?}");
    }

    #[test]
    fn hash_expand_false_dollar() {
        for e in ["false", "False"] {
            let (b, _) = read_one(&format!("X:\n  value: a$Y\n  expand: {e}\n"));
            assert_eq!(b, policy("$X has expand: false and contains $"));
        }
    }

    #[test]
    fn hash_expand_false_literal() {
        let (b, defs) = read_one("X:\n  value: r/a:1\n  expand: false\n");
        let Binding::Raw(id) = b else {
            panic!("raw: {b:?}");
        };
        assert_eq!(defs.value(id).value, "r/a:1");
        assert_eq!(defs.list[id.0 as usize].at.line, 1);
    }

    #[test]
    fn hash_expand_true() {
        let (b, _) = read_one("X:\n  value: a$Y\n  expand: true\n");
        assert!(matches!(b, Binding::Def(_)), "{b:?}");
    }

    #[test]
    fn hash_options_frozen() {
        let (b, defs) = read_one("X:\n  value: a\n  options: [a, b]\n");
        let Binding::Def(id) = b else {
            panic!("def: {b:?}");
        };
        assert_eq!(
            defs.list[id.0 as usize].frozen,
            Some(Skip::new(
                ReasonClass::Frozen,
                "$X has options: (the value must stay one of them)"
            ))
        );
    }

    #[test]
    fn hash_plain_value() {
        let (b, _) = read_one("X:\n  value: r/$Y\n  description: d\n");
        assert!(matches!(b, Binding::Def(_)), "{b:?}");
        for text in [
            "X:\n  description: d\n",
            "X:\n  value:\n",
            "X:\n  value: [a]\n",
        ] {
            let (b, _) = read_one(text);
            assert_eq!(b, no_string("X"), "{text}");
        }
    }

    fn rules_text(name: &str, line: usize) -> Binding {
        Binding::Unreadable(Rc::new(Skip::new(
            ReasonClass::UnknownValue,
            format!("${name} is set by rules:variables (c.yml:{line})"),
        )))
    }

    #[test]
    fn rules_variables_conditional() {
        let text =
            "build:\n  rules:\n    - if: x\n      variables:\n        T: \"2\"\n  image: $T\n";
        let (got, _) = use_of(text, &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(
                ReasonClass::UnknownValue,
                format!(
                    "$T is set by rules:variables (c.yml:{})",
                    line_of(text, "\"2\"")
                )
            )
        );
    }

    #[test]
    fn rules_variables_nested_reference() {
        // H1 (D341): a nested list is a rule list, its `variables:` still runs.
        let text = "build:\n  rules: [[{if: x, variables: {T: \"2\"}}], {if: y}]\n  image: $T\n";
        let (got, _) = use_of(text, &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(
                ReasonClass::UnknownValue,
                format!(
                    "$T is set by rules:variables (c.yml:{})",
                    line_of(text, "\"2\"")
                )
            )
        );
    }

    #[test]
    fn rule_bindings_alias_fanout_linear() {
        // H2 (D342): k aliases of one rule with V variables: each map once.
        let (k, v) = (50, 50);
        let names: Vec<String> = (0..v).map(|i| format!("A{i}: \"1\"")).collect();
        let text = format!(
            "r: &r {{if: x, variables: {{{}}}}}\nbuild:\n  rules: [{}]\n",
            names.join(", ").replace("\"", "'"),
            vec!["*r"; k].join(", ")
        );
        let config = parse_map(&text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        steps::budget(20 * (k + v));
        let got = rule_bindings(job.get("rules"), &cx);
        assert_eq!(got.len(), v);
    }

    #[test]
    fn rule_bindings_shared_variables_linear() {
        // H1 (T28): k distinct rules share one `variables: *v` map: it is read once.
        let (k, v) = (100, 100);
        let names: Vec<String> = (0..v).map(|i| format!("A{i}: '1'")).collect();
        let rules: Vec<String> = (0..k)
            .map(|i| format!("{{if: x{i}, variables: *v}}"))
            .collect();
        let text = format!(
            ".v: &v {{{}}}\nbuild:\n  rules: [{}]\n",
            names.join(", "),
            rules.join(", ")
        );
        let config = parse_map(&text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        steps::budget(20 * (k + v));
        let got = rule_bindings(job.get("rules"), &cx);
        assert_eq!(got.len(), v);
    }

    #[test]
    fn rule_bindings_nested_alias_linear() {
        // H2 (T35; D342): a list aliased inside lists is walked once, not once per
        // alias: k rules, each an alias of a list of k aliases of a list of k
        // aliases of one rule (an unread walk would cost k³ steps).
        let k = 30;
        let text = format!(
            "a: &a [{{if: x, variables: {{A: '1'}}}}]\nb: &b [{}]\nc: &c [{}]\nbuild:\n  rules: [{}]\n",
            vec!["*a"; k].join(", "),
            vec!["*b"; k].join(", "),
            vec!["*c"; k].join(", ")
        );
        let config = parse_map(&text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        steps::budget(20 * (k + 1));
        let got = rule_bindings(job.get("rules"), &cx);
        assert_eq!(got.len(), 1);
    }

    #[test]
    fn matrix_names() {
        let text = "build:\n  parallel: {matrix: [{GO: [\"1.25\", \"1.26\"]}, {GO: \"1.24\", OS: [a, b]}]}\n  image: x\n";
        let (_, scope, _) = scope_of(text, "build");
        assert_eq!(scope.vars["GO"], policy("$GO comes from parallel:matrix"));
        assert_eq!(scope.vars["OS"], policy("$OS comes from parallel:matrix"));
    }

    #[test]
    fn matrix_over_job_under_rules() {
        let with_rule = "build:\n  variables: {GO: \"1.20\"}\n  parallel: {matrix: [{GO: [\"1.25\"]}]}\n  rules: [{if: x, variables: {GO: \"1.27\"}}]\n  image: $GO\n";
        let (_, scope, _) = scope_of(with_rule, "build");
        assert_eq!(
            scope.vars["GO"],
            rules_text("GO", line_of(with_rule, "\"1.27\""))
        );
        let without = "build:\n  variables: {GO: \"1.20\"}\n  parallel: {matrix: [{GO: [\"1.25\"]}]}\n  image: $GO\n";
        let (_, scope, _) = scope_of(without, "build");
        assert_eq!(scope.vars["GO"], policy("$GO comes from parallel:matrix"));
    }

    #[test]
    fn parallel_number() {
        let (_, scope, _) = scope_of("build:\n  parallel: 3\n  image: x\n", "build");
        assert!(scope.vars.is_empty());
    }

    #[test]
    fn matrix_alias_fanout_linear() {
        // H2 (D342): k aliases of one row with V keys: each row once.
        let (k, v) = (50, 50);
        let keys: Vec<String> = (0..v).map(|i| format!("A{i}: x")).collect();
        let text = format!(
            "m: &m {{{}}}\nbuild:\n  parallel:\n    matrix: [{}]\n",
            keys.join(", "),
            vec!["*m"; k].join(", ")
        );
        let config = parse_map(&text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{other:?}"),
        };
        steps::budget(20 * (k + v));
        let got = matrix_bindings(job.get("parallel"));
        assert_eq!(got.len(), v);
    }

    /// Composes a use `yaml` (an `image:` scalar) through the include sink.
    fn include_use(yaml: &str, merged: &Map, computed: &Computed) -> Result<Composed, Failed> {
        let config = parse_map(&format!("build:\n  image: {yaml}\n"));
        let image = match config.get("build") {
            Some(Value::Map(job)) => match job.get("image") {
                Some(Value::Scalar(s)) => Rc::clone(s),
                other => panic!("image: {other:?}"),
            },
            other => panic!("build: {other:?}"),
        };
        let mut env = Env::new(computed);
        env.include = Some(merged);
        compose(&image, &Scope::default(), &Defs::default(), &env)
    }

    #[test]
    fn include_sink_texts() {
        let merged = parse_map("variables:\n  V: \"1\"\n");
        let computed = Computed::new();
        let ci = "$V in include: (CI-file variables do not apply here; GitLab reads it as empty)";
        let settings = "$W in include: (a settings or trigger variable)";
        let e = include_use("g/p/n@$V", &merged, &computed).unwrap_err();
        assert_eq!(e.reason, Skip::new(ReasonClass::Policy, ci));
        let e = include_use("g/p/n@$W", &merged, &computed).unwrap_err();
        assert_eq!(e.reason, Skip::new(ReasonClass::UnknownValue, settings));
        let e = include_use("\"%V%@1\"", &merged, &computed).unwrap_err();
        assert_eq!(e.reason, Skip::new(ReasonClass::Policy, ci));
    }

    #[test]
    fn include_sink_computed() {
        let merged = parse_map("variables:\n  V: \"1\"\n");
        let computed = Computed::new().with("CI_SERVER_FQDN", Ok("gitlab.example.com".to_string()));
        let c = include_use("$CI_SERVER_FQDN/g/p/n@1.0", &merged, &computed).expect("composed");
        assert_eq!(c.text(), "gitlab.example.com/g/p/n@1.0");
        assert!(matches!(c.parts[0], Part::Computed { .. }));
        assert!(matches!(c.parts[1], Part::Literal { .. }));
        let run_time = Computed::new().with_run_time();
        let e = include_use("g/p/n@$CI_COMMIT_TAG", &merged, &run_time).unwrap_err();
        assert_eq!(e.reason.text, "$CI_COMMIT_TAG is set at run time");
    }

    #[test]
    fn image_sink_unchanged() {
        let (got, _) = use_of("build:\n  image: \"%V%\"\n", &Computed::new(), None);
        assert_eq!(got.expect("composed").text(), "%V%");
        let (got, _) = use_of("build:\n  image: $NOPE\n", &Computed::new(), None);
        assert!(
            got.unwrap_err()
                .reason
                .text
                .starts_with("$NOPE is not defined in the CI files")
        );
    }

    fn scalar_of(yaml: &str) -> Rc<Scalar> {
        let config = parse_map(&format!("build:\n  x: {yaml}\n"));
        match config.get("build") {
            Some(Value::Map(m)) => match m.get("x") {
                Some(Value::Scalar(s)) => Rc::clone(s),
                other => panic!("x: {other:?}"),
            },
            other => panic!("build: {other:?}"),
        }
    }

    #[test]
    fn compose_pair_text_and_tail() {
        let config = parse_map("build:\n  project: $CI_PROJECT_NAMESPACE/shared\n  ref: v1.2.3\n");
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("build: {other:?}"),
        };
        let scalar = |k: &str| match job.get(k) {
            Some(Value::Scalar(s)) => Rc::clone(s),
            other => panic!("{k}: {other:?}"),
        };
        let computed = Computed::new().with("CI_PROJECT_NAMESPACE", Ok("Group".to_string()));
        let env = Env::new(&computed);
        let c = compose_pair(
            &scalar("project"),
            &scalar("ref"),
            &Scope::default(),
            &Defs::default(),
            &env,
        )
        .expect("composed");
        assert_eq!(c.text(), "Group/shared@v1.2.3");
        let Some(Leaf::Literal { at, text, .. }) = c.tail() else {
            panic!("literal tail: {:?}", c.tail());
        };
        assert_eq!((text, at.line), ("v1.2.3", 2));
    }

    #[test]
    fn compose_pair_text_property() {
        // ∀ (p, r): text(pair) == text(p) + "@" + text(r).
        let computed = Computed::new().with("CI_X", Ok("c".to_string()));
        let env = Env::new(&computed);
        let (scope, defs) = (Scope::default(), Defs::default());
        for (p, r) in [("g/p", "v1"), ("$CI_X/p", "v1"), ("g/p", "$CI_X")] {
            let (ps, rs) = (scalar_of(p), scalar_of(r));
            let alone = |s: &Scalar| compose(s, &scope, &defs, &env).expect("composed").text();
            let got = compose_pair(&ps, &rs, &scope, &defs, &env)
                .expect("composed")
                .text();
            assert_eq!(got, format!("{}@{}", alone(&ps), alone(&rs)), "{p} {r}");
        }
    }

    #[test]
    fn compose_pair_first_failure() {
        let (scope, defs) = (Scope::default(), Defs::default());
        let computed = Computed::new();
        let env = Env::new(&computed);
        let got = compose_pair(
            &scalar_of("$NOPE1"),
            &scalar_of("$NOPE2"),
            &scope,
            &defs,
            &env,
        );
        assert!(
            got.unwrap_err()
                .reason
                .text
                .starts_with("$NOPE1 is not defined")
        );
    }

    /// Composes the `image:` of job `build`, with every definition frozen or not.
    fn tail_use(text: &str, frozen: bool) -> (Result<Composed, Failed>, Defs) {
        let config = parse_map(text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("build: {other:?}"),
        };
        let image = match job.get("image") {
            Some(Value::Scalar(s)) => Rc::clone(s),
            other => panic!("image: {other:?}"),
        };
        let freeze = move |_: &Scalar, _: &str| frozen.then(|| Skip::new(ReasonClass::Frozen, "f"));
        let display = |_: FileId| String::new();
        let cx = ScopeCtx {
            frozen: &freeze,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        let scope = job_scope(
            "build",
            Some(&job),
            &job,
            &globals,
            &mut defs,
            &cx,
            &mut ListMemo::default(),
        );
        let computed = Computed::new().with("CI_REGISTRY_IMAGE", Ok("reg.io/g/p".to_string()));
        let env = Env::new(&computed);
        (compose(&image, &scope, &defs, &env), defs)
    }

    #[test]
    fn tail_computed() {
        let (got, defs) = tail_use("build:\n  image: $CI_REGISTRY_IMAGE\n", false);
        assert_eq!(
            tail_check(got, &defs).unwrap_err().reason,
            Skip::new(
                ReasonClass::Policy,
                "the reference ends in $CI_REGISTRY_IMAGE (computed; nothing to edit)"
            )
        );
        let (got, defs) = tail_use("build:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n", false);
        assert!(tail_check(got, &defs).is_ok());
    }

    #[test]
    fn tail_escapes() {
        let text = "variables:\n  X: \"r/a\\u0070p:1\"\nbuild:\n  image: $X\n";
        let (got, defs) = tail_use(text, false);
        assert_eq!(
            tail_check(got, &defs).unwrap_err().reason,
            Skip::new(ReasonClass::Policy, "edit site has escapes")
        );
        let (got, defs) = tail_use(text, true);
        assert!(tail_check(got, &defs).is_ok());
    }

    #[test]
    fn tail_passes_failures() {
        let failed = Failed {
            reason: Skip::new(ReasonClass::UnknownValue, "undefined"),
            defs: BTreeSet::new(),
            as_seen: None,
            refused: None,
        };
        let (_, defs) = tail_use("build:\n  image: x\n", false);
        assert_eq!(tail_check(Err(failed.clone()), &defs), Err(failed));
    }

    #[test]
    fn precedence_order() {
        // D324: computed < top-level < workflow rules < job variables < job rules.
        let top_vs_workflow = "variables:\n  T: low\nworkflow:\n  rules:\n    - if: x\n      variables: {T: \"2\"}\nbuild:\n  image: $T\n";
        let (globals, scope, _) = scope_of(top_vs_workflow, "build");
        assert!(globals.failed.is_none());
        assert_eq!(
            scope.vars["T"],
            rules_text("T", line_of(top_vs_workflow, "\"2\""))
        );
        let workflow_vs_job = "workflow:\n  rules: [{if: x, variables: {T: \"2\"}}]\nbuild:\n  variables:\n    T: mine\n  image: $T\n";
        let (_, scope, defs) = scope_of(workflow_vs_job, "build");
        assert_eq!(def_value(&defs, &scope.vars["T"]), "mine");
        let job_vs_rules = "build:\n  variables:\n    T: mine\n  rules: [{if: x, variables: {T: \"2\"}}]\n  image: $T\n";
        let (_, scope, _) = scope_of(job_vs_rules, "build");
        assert_eq!(
            scope.vars["T"],
            rules_text("T", line_of(job_vs_rules, "\"2\""))
        );
    }

    #[test]
    fn inherit_false_drops_workflow() {
        let text = "workflow:\n  rules: [{if: x, variables: {T: \"2\"}}]\nbuild:\n  inherit:\n    variables: false\n  image: x\n";
        let (globals, scope, _) = scope_of(text, "build");
        assert!(globals.vars.contains_key("T"));
        assert!(!scope.vars.contains_key("T"));
    }

    #[test]
    fn rules_first_rule_wins() {
        let text = "build:\n  rules:\n    - if: x\n      variables: {T: \"1\"}\n    - if: y\n      variables: {T: \"2\"}\n  image: $T\n";
        let (got, _) = use_of(text, &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(
                ReasonClass::UnknownValue,
                format!(
                    "$T is set by rules:variables (c.yml:{})",
                    line_of(text, "\"1\"")
                )
            )
        );
    }

    #[test]
    fn def_frozen_upgrade() {
        let config = parse_map("variables:\n  A: a\n");
        let frozen = |_: &Scalar, _: &str| Some(Skip::new(ReasonClass::Frozen, "f"));
        let display = |_: FileId| String::new();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let (plain, _) = ctx_none();
        let plain_cx = ScopeCtx {
            frozen: &plain,
            display: &display,
        };
        let mut defs = Defs::default();
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let id = read_binding("A", &a, &mut defs, &plain_cx);
        assert_eq!(read_binding("A", &a, &mut defs, &cx), id);
        assert!(defs.list[0].frozen.is_some());
    }

    #[test]
    fn global_variables_broken_fails_every_scope() {
        let (globals, scope, _) = scope_of(
            "variables: !reference .x\nbuild:\n  variables:\n    A: a\n  image: $A\n",
            "build",
        );
        assert!(globals.failed.is_some());
        assert_eq!(scope.failed, globals.failed);
    }

    #[test]
    fn global_variables_non_map_no_bindings() {
        let (globals, scope, _) = scope_of("variables: [A]\nbuild:\n  image: x\n", "build");
        assert!(globals.vars.is_empty() && globals.failed.is_none());
        assert!(scope.vars.is_empty() && scope.failed.is_none());
    }

    /// Composes the `image:` of job `build` in `text`.
    fn use_of(
        text: &str,
        computed: &Computed,
        orphan: Option<&str>,
    ) -> (Result<Composed, Failed>, Defs) {
        let config = parse_map(text);
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("build: {other:?}"),
        };
        let image = match job.get("image") {
            Some(Value::Scalar(s)) => Rc::clone(s),
            other => panic!("image: {other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        let scope = job_scope(
            "build",
            Some(&job),
            &job,
            &globals,
            &mut defs,
            &cx,
            &mut ListMemo::default(),
        );
        let mut env = Env::new(computed);
        env.orphan = orphan;
        (compose(&image, &scope, &defs, &env), defs)
    }

    fn def_named(defs: &Defs, name: &str) -> DefId {
        defs.list
            .iter()
            .find(|d| d.name == name)
            .expect("definition")
            .id
    }

    #[test]
    fn compose_chain_tail() {
        let text =
            "variables:\n  REG: r\n  TAG: \"1\"\n  IMG: \"$REG/app:$TAG\"\nbuild:\n  image: $IMG\n";
        let (got, defs) = use_of(text, &Computed::new(), None);
        let c = got.expect("composed");
        assert_eq!(c.text(), "r/app:1");
        let Some(Leaf::Literal { at, text, via, .. }) = c.tail() else {
            panic!("literal tail: {:?}", c.tail());
        };
        assert_eq!(text, "1");
        assert_eq!(at.line, 2);
        assert_eq!(*at, defs.value(via[1]).site);
        assert_eq!(via, [def_named(&defs, "IMG"), def_named(&defs, "TAG")]);
    }

    #[test]
    fn compose_use_site_literal_tail() {
        let src = "variables:\n  REG: r\nbuild:\n  image: $REG/app:latest\n";
        let (got, _) = use_of(src, &Computed::new(), None);
        let c = got.expect("composed");
        assert_eq!(c.text(), "r/app:latest");
        let Some(Leaf::Literal {
            at,
            range,
            text,
            via,
        }) = c.tail()
        else {
            panic!("literal tail: {:?}", c.tail());
        };
        let start = src.find("$REG").expect("token");
        assert_eq!(at.span, start..start + "$REG/app:latest".len());
        assert_eq!((range, text, via.len()), (4..15, "/app:latest", 0));
    }

    #[test]
    fn compose_computed() {
        let computed = Computed::new().with("CI_REGISTRY", Ok("reg.io".to_string()));
        let (got, _) = use_of("build:\n  image: $CI_REGISTRY\n", &computed, None);
        let c = got.expect("composed");
        assert_eq!(
            c.tail(),
            Some(Leaf::Computed {
                name: "CI_REGISTRY",
                value: "reg.io",
                via: vec![],
            })
        );
        let computed =
            Computed::new().with("CI_X", Err(Skip::new(ReasonClass::UnknownValue, "no x")));
        let (got, _) = use_of("build:\n  image: $CI_X\n", &computed, None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(ReasonClass::UnknownValue, "no x")
        );
    }

    #[test]
    fn compose_undefined_texts() {
        let (got, _) = use_of("build:\n  image: $NOPE\n", &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(
                ReasonClass::UnknownValue,
                "$NOPE is not defined in the CI files (a settings, group, instance or run-time variable)"
            )
        );
        let (got, _) = use_of(
            "build:\n  image: $NOPE\n",
            &Computed::new(),
            Some("templates/u.yml"),
        );
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(
                ReasonClass::UnknownValue,
                "$NOPE is not defined in templates/u.yml or its includes (no file in this repository includes templates/u.yml)"
            )
        );
    }

    #[test]
    fn compose_failed_collects_all_defs() {
        let text = "variables:\n  A: a\n  B: b\nbuild:\n  image: $A-$NOPE-$B\n";
        let (got, defs) = use_of(text, &Computed::new(), None);
        let f = got.unwrap_err();
        assert_eq!(
            f.defs,
            BTreeSet::from([def_named(&defs, "A"), def_named(&defs, "B")])
        );
        assert!(f.reason.text.starts_with("$NOPE is not defined"));
        assert!(f.as_seen.is_none());
    }

    #[test]
    fn compose_unsupported() {
        let (got, _) = use_of("build:\n  image: ${X:-y}\n", &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(ReasonClass::Policy, "unsupported expansion ${X:-y}")
        );
    }

    #[test]
    fn compose_dollar_dollar() {
        let (got, _) = use_of("build:\n  image: a:$$X\n", &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(ReasonClass::Policy, "$$ escape (not modelled)")
        );
    }

    #[test]
    fn unsupported_texts() {
        let text = |t: &str| unsupported_text(t).text;
        assert_eq!(text("$$"), "$$ escape (not modelled)");
        assert_eq!(
            text("$[[ inputs.x ]]"),
            "$[[ inputs.x ]] interpolation (step 2)"
        );
        assert_eq!(text("${X:-y}"), "unsupported expansion ${X:-y}");
        assert_eq!(text("$-"), "unsupported expansion $-");
        assert_eq!(text("$[x]"), "unsupported expansion $[x]");
        assert_eq!(unsupported_text("$$").class, ReasonClass::Policy);
    }

    #[test]
    fn compose_raw_is_literal() {
        let config = parse_map("variables:\n  X: \"a%B%$C\"\nbuild:\n  image: r/$X\n");
        let job = match config.get("build") {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("build: {other:?}"),
        };
        let image = match job.get("image") {
            Some(Value::Scalar(s)) => Rc::clone(s),
            other => panic!("image: {other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let x = match config.get("variables") {
            Some(Value::Map(m)) => m.get("X").expect("X").clone(),
            _ => unreachable!(),
        };
        let Binding::Def(id) = read_binding("X", &x, &mut defs, &cx) else {
            panic!("X is a definition");
        };
        let scope = Scope {
            vars: BTreeMap::from([("X".to_string(), Binding::Raw(id))]).into(),
            failed: None,
            fallback: BTreeMap::new(),
        };
        let computed = Computed::new();
        let env = Env::new(&computed);
        let c = compose(&image, &scope, &defs, &env).expect("composed");
        assert_eq!(c.text(), "r/a%B%$C");
        let whole = Part::Literal {
            at: defs.value(id).site.clone(),
            range: 0..6,
            text: "a%B%$C".to_string(),
        };
        assert_eq!(
            c.parts[1],
            Part::Var {
                def: id,
                parts: vec![whole]
            }
        );
        assert_eq!(c.defs(), BTreeSet::from([id]));
    }

    #[test]
    fn compose_unreadable_fails() {
        let text = "variables:\n  A: [1]\nbuild:\n  image: $A\n";
        let (got, _) = use_of(text, &Computed::new(), None);
        assert_eq!(
            got.unwrap_err().reason,
            Skip::new(ReasonClass::UnknownValue, "$A has no string value")
        );
    }

    fn reason_of(text: &str) -> Skip {
        use_of(text, &Computed::new(), None).0.unwrap_err().reason
    }

    #[test]
    fn cycle_two() {
        assert_eq!(
            reason_of("variables:\n  A: $B\n  B: $A\nbuild:\n  image: $A\n"),
            Skip::new(ReasonClass::Policy, "variable cycle: $A -> $B -> $A")
        );
    }

    #[test]
    fn cycle_self() {
        assert_eq!(
            reason_of("variables:\n  A: $A\nbuild:\n  image: $A\n"),
            Skip::new(ReasonClass::Policy, "variable cycle: $A -> $A")
        );
    }

    #[test]
    fn cycle_deep_path() {
        assert_eq!(
            reason_of("variables:\n  A: $B\n  B: $A\n  X: $A\nbuild:\n  image: $X\n"),
            Skip::new(ReasonClass::Policy, "variable cycle: $A -> $B -> $A")
        );
    }

    #[test]
    fn finish_precedence_keeps_defs() {
        let a = DefId(0);
        let failed = Failed {
            reason: Skip::new(ReasonClass::UnknownValue, "undefined"),
            defs: BTreeSet::from([a]),
            as_seen: None,
            refused: None,
        };
        let pipe = Skip::new(ReasonClass::Policy, "pipeline");
        let scope = Skip::new(ReasonClass::UnknownValue, "scope");
        let got = finish(Err(failed.clone()), [None, Some(&pipe), Some(&scope)]).unwrap_err();
        assert_eq!((got.reason, got.defs), (pipe.clone(), BTreeSet::from([a])));
        let composed = Composed {
            parts: vec![Part::Var {
                def: a,
                parts: vec![],
            }],
        };
        let got = finish(Ok(composed.clone()), [Some(&pipe), None, None]).unwrap_err();
        assert_eq!((got.reason, got.defs), (pipe, BTreeSet::from([a])));
        assert_eq!(finish(Ok(composed.clone()), [None; 3]), Ok(composed));
        let got = finish(Err(failed.clone()), [None; 3]).unwrap_err();
        assert_eq!(got, failed);
    }

    /// `V0: x`, `Vk: $V(k-1)$V(k-1)` up to `levels`, used by `image: $Vlevels`.
    fn doubling(levels: usize) -> String {
        let mut text = String::from("variables:\n  V0: x\n");
        for k in 1..=levels {
            text.push_str(&format!("  V{k}: \"$V{p}$V{p}\"\n", p = k - 1));
        }
        text.push_str(&format!("build:\n  image: $V{levels}\n"));
        text
    }

    #[test]
    fn compose_budget() {
        let too_large = Skip::new(ReasonClass::UnknownValue, "variable expansion too large");
        assert_eq!(reason_of(&doubling(16)), too_large);
        assert_eq!(reason_of(&doubling(40)), too_large);
        assert!(use_of(&doubling(11), &Computed::new(), None).0.is_ok());
    }

    #[test]
    fn compose_chain_depth_capped() {
        // M1 (T35): each link nests one definition; the depth is capped
        // (MAX_DEPTH) before the stack can overflow, checked on a 512 KiB thread.
        let chain = |n: usize| {
            let mut text = String::from("variables:\n");
            for i in 0..n {
                text.push_str(&format!("  X{i}: \"$X{}\"\n", i + 1));
            }
            text.push_str(&format!("  X{n}: end\nbuild:\n  image: $X0:1\n"));
            text
        };
        assert!(use_of(&chain(40), &Computed::new(), None).0.is_ok());
        let long = chain(10_000);
        let reason = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || reason_of(&long))
            .expect("spawn")
            .join()
            .expect("no panic");
        assert_eq!(
            reason.text,
            "variable expansion too deep: more than 64 nested definitions (at $X64)".to_string()
        );
    }

    #[test]
    fn include_var_once_per_composition() {
        // L1 (T35): a failing name in an include sink builds its reason once per
        // composition (the first failure wins), so n tokens cost about n steps.
        let merged = parse_map("variables:\n  V: \"1\"\n");
        let n = 1000;
        steps::budget(n + n / 2);
        let reason = match include_use(&"$Z".repeat(n), &merged, &Computed::new()) {
            Err(f) => f.reason,
            Ok(_) => panic!("the include sink fails"),
        };
        assert_eq!(
            reason.text,
            "$Z in include: (a settings or trigger variable)"
        );
    }

    #[test]
    fn compose_unsupported_fanout_linear() {
        // M2 (T28): `$$` and failing names build no part, but each token is charged
        // against D316's budget (parts and bytes), so 80 KB cannot cost n².
        let n = 20_000;
        let text = format!(
            "variables:\n  X: \"{}\"\n  Y: \"{}\"\nbuild:\n  image: $Y\n",
            "$$".repeat(n),
            "$X".repeat(n)
        );
        steps::budget(2 * MAX_PARTS);
        assert_eq!(
            reason_of(&text),
            Skip::new(ReasonClass::Policy, "$$ escape (not modelled)")
        );
        // one long failing token, read 10 000 times
        let text = format!(
            "variables:\n  X: \"${}\"\n  Y: \"{}\"\nbuild:\n  image: $Y\n",
            "A".repeat(40_000),
            "$X".repeat(10_000)
        );
        steps::budget(100);
        assert!(reason_of(&text).text.ends_with(
            "is not defined in the CI files (a settings, group, instance or run-time variable)"
        ));
    }

    #[test]
    fn computed_get() {
        let c = Computed::new()
            .with("A", Ok("1".to_string()))
            .with("B", Err(Skip::new(ReasonClass::UnknownValue, "no")));
        assert_eq!(c.get("A"), Some(Ok("1".to_string())));
        assert!(matches!(c.get("B"), Some(Err(_))));
        assert_eq!(c.get("C"), None);
    }

    #[test]
    fn computed_run_time_fallback() {
        let c = Computed::new().with_run_time();
        for name in ["CI_COMMIT_TAG", "GITLAB_USER_LOGIN"] {
            match c.get(name) {
                Some(Err(s)) => {
                    assert_eq!(s.class, ReasonClass::UnknownValue);
                    assert_eq!(s.text, format!("${name} is set at run time"));
                }
                other => panic!("{name}: {other:?}"),
            }
        }
        assert_eq!(c.get("APP"), None);
        assert_eq!(c.get("CIA"), None);
    }

    #[test]
    fn computed_entry_beats_fallback() {
        let c = Computed::new()
            .with("CI_PROJECT_NAME", Ok("p".to_string()))
            .with_run_time();
        assert_eq!(c.get("CI_PROJECT_NAME"), Some(Ok("p".to_string())));
    }

    #[test]
    fn computed_new_has_no_fallback() {
        assert_eq!(Computed::new().get("CI_COMMIT_TAG"), None);
    }
}

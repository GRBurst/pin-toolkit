//! The merged-tree value, aliases and merge keys (V §6.1, §15; D298, D299).

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use pin_core::origin::{FileId, Site, Skip};
use pin_core::report::ReasonClass;
use pin_core::share::{TEXT_MAX, clip};
use pin_core::text::LineIndex;
use pin_core::yaml::{Doc, PathSeg, ScalarRef, Style, Tree};

use super::budget;

impl Scalar {
    /// A plain `false`, `no` or `off` in any case: YAML 1.1 false, as Psych
    /// reads it (L2, [G6]).
    pub(crate) fn is_false(&self) -> bool {
        self.style == Style::Plain
            && matches!(
                self.value.to_ascii_lowercase().as_str(),
                "false" | "no" | "off"
            )
    }
}

/// A value of the merged tree. Every scalar keeps its [`Site`] (D297).
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Scalar(Rc<Scalar>),
    Map(Rc<Map>),
    Seq(Rc<Vec<Value>>),
    /// The names, and `<label>:<line>` when the tag is in a followed file
    /// (D550: a reason names that, never the names). One `Rc` keeps
    /// `Value` at two words (D561).
    Reference(Rc<(Vec<String>, Option<Rc<str>>)>),
    Broken(Rc<Skip>),
    Opaque,
}

/// A scalar of the merged tree: its site, decoded value, style, whether it
/// is null, its first mapping key (`top`), its document, and whether an
/// alias reached it (`aliased`: its site is its anchor's, elsewhere; R-4).
#[derive(Debug)]
pub(crate) struct Scalar {
    pub site: Site,
    pub value: String,
    pub style: Style,
    pub null: bool,
    /// Shared by the scalars below that key (D632, D709).
    pub top: Option<Rc<str>>,
    pub doc: usize,
    pub aliased: bool,
    /// The followed file's label (D550; `None` in a run or context file).
    pub label: Option<Rc<str>>,
}

impl Scalar {
    /// D550 (VD62, S7): `<label>:<line>` of a scalar of a followed file, which
    /// a reason names instead of the scalar's text; `None` elsewhere.
    pub(crate) fn followed_at(&self) -> Option<String> {
        (self.label.as_ref()).map(|l| format!("{l}:{}", self.site.line + 1))
    }
}

/// The first mapping key of the scalar met last: as they come in the order of
/// the file, those below one key share it (D632, D709).
#[derive(Default)]
struct Top(Option<Rc<str>>);

impl Top {
    fn of(&mut self, s: &ScalarRef) -> Option<Rc<str>> {
        let key = s.path.iter().find_map(|seg| match seg {
            PathSeg::Key(k) => Some(k.as_str()),
            _ => None,
        });
        if self.0.as_deref() != key {
            self.0 = key.map(Rc::from);
        }
        self.0.clone()
    }
}

/// The label a scalar of `file` carries (D550): `label` for a followed file.
fn label_of(file: FileId, label: &str) -> Option<Rc<str>> {
    file.is_external().then(|| Rc::from(label))
}

/// A map of up to this many entries has no index: most maps are small (D631).
const SMALL: usize = 8;

/// An ordered mapping with unique keys (D299: a duplicate keeps its first
/// position and takes the last value). A lookup does not scan every key (T43
/// M2): it compares at most [`SMALL`] of them, or asks the index. A key is
/// stored once: the index and every copy share it (D631).
#[derive(Debug, Default)]
pub(crate) struct Map {
    entries: Vec<(Rc<str>, Value)>,
    /// Built when the map passes [`SMALL`] entries, and kept from then on.
    index: Option<HashMap<Rc<str>, u32>>,
}

/// A copy spends the units of every entry (M2, T43).
impl Clone for Map {
    fn clone(&self) -> Self {
        budget::spend(
            self.entries
                .iter()
                .map(|(k, _)| budget::key_units(k.len()))
                .sum(),
        );
        let (entries, index) = (self.entries.clone(), self.index.clone());
        Map { entries, index }
    }
}

impl Map {
    fn position(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(key).map(|&i| i as usize),
            None => self.entries.iter().position(|(k, _)| &**k == key),
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        #[cfg(test)]
        steps::probe();
        self.position(key).map(|i| &self.entries[i].1)
    }

    /// Overwrites the value in place, or appends a new key.
    pub(crate) fn insert(&mut self, key: impl Into<Rc<str>>, value: Value) {
        let key = key.into();
        #[cfg(test)]
        steps::probe();
        budget::spend(budget::key_units(key.len()));
        if let Some(i) = self.position(&key) {
            self.entries[i].1 = value;
            return;
        }
        self.entries.push((key, value));
        let at = self.entries.len() - 1;
        if let Some(index) = &mut self.index {
            index.insert(Rc::clone(&self.entries[at].0), at as u32);
        } else if self.entries.len() > SMALL {
            let keys = self.entries.iter().zip(0..);
            self.index = Some(keys.map(|((k, _), i)| (Rc::clone(k), i)).collect());
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.position(key)?;
        if let Some(index) = &mut self.index {
            index.remove(key);
            let after = index.values_mut().filter(|j| **j as usize > i);
            after.for_each(|j| *j -= 1);
        }
        Some(self.entries.remove(i).1)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries().map(|(k, v)| (&**k, v))
    }

    /// [`Map::iter`] with the shared keys, for a copy that keeps them.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
}

/// D549: a value built through aliases nests at most as deep as written text
/// may (D545), so every recursive walk of a [`Value`] is bounded by it.
pub(crate) const MAX_DEPTH: usize = pin_core::yaml::MAX_DEPTH;

/// The parse error of a value nested past [`MAX_DEPTH`] through aliases
/// (D549); value-free, like D545's.
pub(crate) fn too_deep_msg() -> String {
    format!("invalid YAML: nesting deeper than {MAX_DEPTH} levels (through aliases)")
}

/// The merged value of `docs[index]` of a file (`None` without a root);
/// `label` names a followed file in reasons (D550). An alias whose value
/// would nest past [`MAX_DEPTH`] is `Opaque` (D549).
pub(crate) fn file_value(
    file: FileId,
    label: &str,
    text: &str,
    docs: &[Doc],
    index: usize,
) -> Option<Value> {
    let ends = LineEnds::new(text, docs);
    file_value_checked(file, label, text, docs, index, &ends).unwrap_or_else(|(v, _)| v)
}

/// What the values of all documents of a file need of its whole text,
/// computed once per file: a file may hold a document per 6 bytes.
pub(crate) struct LineEnds {
    index: LineIndex,
    /// Per line: its end lies inside a token ([`ends_inside`]).
    inside: Vec<bool>,
}

impl LineEnds {
    pub(crate) fn new(text: &str, docs: &[Doc]) -> Self {
        let index = LineIndex::new(text);
        let inside = ends_inside(&index, docs);
        LineEnds { index, inside }
    }
}

/// [`file_value`], or `Err` with the 1-based line of the first alias whose
/// value would nest past [`MAX_DEPTH`] (D549), and the capped value.
#[allow(clippy::type_complexity)]
pub(crate) fn file_value_checked(
    file: FileId,
    label: &str,
    text: &str,
    docs: &[Doc],
    index: usize,
    ends: &LineEnds,
) -> Result<Option<Value>, (Option<Value>, usize)> {
    let Some(doc) = docs.get(index) else {
        return Ok(None);
    };
    let label = label_of(file, label);
    let mut cx = Ctx {
        file,
        lines: label.as_ref().map(|_| &ends.index),
        label,
        top: Top::default(),
        text,
        doc,
        inside: &ends.inside,
        memo: HashMap::new(),
        busy: Vec::new(),
        depth: 0,
        too_deep: None,
        check: false,
    };
    let v = doc.root.as_ref().map(|t| {
        let (v, height) = cx.value(t);
        debug_assert!(height <= MAX_DEPTH, "D549: {height} levels");
        v
    });
    match cx.too_deep {
        Some(line) => Err((v, line)),
        None => Ok(v),
    }
}

/// The 1-based line of the first alias, in any document, whose value would
/// nest past [`MAX_DEPTH`] (D549). Only heights are computed (`Ctx::check`):
/// linear in the text, nothing built, nothing spent.
pub(crate) fn too_deep(text: &str, docs: &[Doc]) -> Option<usize> {
    docs.iter().find_map(|doc| {
        let mut cx = Ctx {
            file: FileId(0),
            label: None,
            lines: None,
            top: Top::default(),
            text,
            doc,
            inside: &[],
            memo: HashMap::new(),
            busy: Vec::new(),
            depth: 0,
            too_deep: None,
            check: true,
        };
        doc.root.as_ref().map(|t| cx.value(t));
        cx.too_deep
    })
}

/// The one YAML → `Map` test helper (L8).
#[cfg(test)]
pub(crate) fn parse_map(text: &str) -> Map {
    let docs = pin_core::yaml::tree(text).expect("valid YAML");
    match file_value(FileId(0), "", text, &docs, 0) {
        Some(Value::Map(m)) => Rc::unwrap_or_clone(m),
        other => panic!("not a map: {other:?}"),
    }
}

/// A YAML alias DAG of `depth` levels (§K R4): `.l0` holds the `leaf` line and
/// `.l<k>` is `{a: *l<k-1>, b: *l<k-1>}`, so `.l<depth>` has 2^depth paths.
#[cfg(test)]
pub(crate) fn alias_dag(depth: usize, leaf: &str) -> String {
    let mut s = format!(".l0: &l0\n  {leaf}\n");
    for k in 1..=depth {
        s += &format!(".l{k}: &l{k}\n  a: *l{}\n  b: *l{}\n", k - 1, k - 1);
    }
    s
}

/// Test-only step budget of the whole-tree walks (§K R4): every walk ticks once
/// per call, and a walk that ticks more often than the budget allows panics,
/// so a walk that is not linear in the alias DAG fails fast instead of hanging.
#[cfg(test)]
pub(crate) mod steps {
    use std::cell::Cell;

    thread_local!(static LEFT: Cell<usize> = const { Cell::new(usize::MAX) });

    /// Allows `n` more steps on this thread.
    pub(crate) fn budget(n: usize) {
        LEFT.with(|c| c.set(n));
    }

    thread_local!(static PROBES: Cell<usize> = const { Cell::new(usize::MAX) });

    /// Allows `n` more probes on this thread: token spans (the `comment_ok`
    /// rule) and map entries (T43 M2), counted apart from the walks' steps.
    pub(crate) fn probes(n: usize) {
        PROBES.with(|c| c.set(n));
    }

    thread_local!(static LEXED: Cell<usize> = const { Cell::new(0) });

    /// Counts the `n` bytes of a text split into tokens (`vars::lex`).
    pub(crate) fn lexed(n: usize) {
        LEXED.with(|c| c.set(c.get() + n));
    }

    /// The bytes split into tokens on this thread since the last call.
    pub(crate) fn take_lexed() -> usize {
        LEXED.with(|c| c.replace(0))
    }

    /// One probe of a token span or a map entry.
    pub(crate) fn probe() {
        PROBES.with(|c| {
            let n = c.get();
            assert!(n > 0, "probe budget exhausted: a scan is not linear");
            c.set(n - 1);
        });
    }

    /// One step of a walk.
    pub(crate) fn tick() {
        LEFT.with(|c| {
            let n = c.get();
            assert!(n > 0, "step budget exhausted: the walk is not linear");
            c.set(n - 1);
        });
    }
}

/// What `inherit:<key>` lets through (V §6.2, D306).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Inherit {
    All,
    Nothing,
    Only(BTreeSet<String>),
}

/// `inherit.<key>` of a job (D306): `false` → nothing, a list → only its
/// names, `true`, absent or any other value → all.
pub(crate) fn inherit(job: &Map, key: &str) -> Inherit {
    let Some(Value::Map(inh)) = job.get("inherit") else {
        return Inherit::All;
    };
    match inh.get(key) {
        Some(Value::Scalar(s)) if s.is_false() => Inherit::Nothing,
        Some(Value::Seq(xs)) => {
            let names = xs.iter().filter_map(|x| match x {
                Value::Scalar(s) => Some(&*s.value),
                _ => None,
            });
            // Each name is copied once, however often it is listed (D703).
            let names: BTreeSet<&str> = names.collect();
            Inherit::Only(names.into_iter().map(String::from).collect())
        }
        _ => Inherit::All,
    }
}

/// Deep merge (G1): maps merge key by key, anything else takes `b`.
pub(crate) fn deep_merge(a: &Value, b: &Value) -> Value {
    merge_memo(a, b, &mut HashMap::new())
}

/// `deep_merge` with a memo by the addresses of the two maps: a pair shared
/// by aliases is merged once and its result stays shared (§K R4).
fn merge_memo(a: &Value, b: &Value, memo: &mut HashMap<(*const Map, *const Map), Value>) -> Value {
    #[cfg(test)]
    steps::tick();
    match (a, b) {
        // M2 (T43): past the budget the result is discarded; stop merging.
        _ if budget::over() => b.clone(),
        (Value::Map(x), Value::Map(y)) => {
            let key = (Rc::as_ptr(x), Rc::as_ptr(y));
            if let Some(v) = memo.get(&key) {
                return v.clone();
            }
            let mut m = (**x).clone();
            for (k, w) in y.entries() {
                let merged = match m.get(k) {
                    Some(v) => merge_memo(v, w, memo),
                    None => w.clone(),
                };
                m.insert(Rc::clone(k), merged);
            }
            let v = Value::Map(Rc::new(m));
            memo.insert(key, v.clone());
            v
        }
        _ => b.clone(),
    }
}

/// The per-file state of a build: the text, which line ends lie inside a
/// token (discover's `comment_ok` rule, D297), and the
/// anchors built so far (VD25: an alias shares its anchor's `Rc`).
struct Ctx<'a> {
    file: FileId,
    /// A followed file's label and line index (D550).
    label: Option<Rc<str>>,
    lines: Option<&'a LineIndex>,
    top: Top,
    text: &'a str,
    doc: &'a Doc,
    /// Per line: its end lies inside a multi-line token.
    inside: &'a [bool],
    /// Each anchor's value and its height (D549).
    memo: HashMap<usize, (Value, usize)>,
    busy: Vec<usize>,
    /// Open collections above the node being built, counted from the root
    /// of this build: the document's, or the anchor's node in `shared`.
    depth: usize,
    /// D549: the 1-based line of the first alias whose value would nest
    /// past [`MAX_DEPTH`] there.
    too_deep: Option<usize>,
    /// D549: heights only. Collections stay empty and leaves are `Opaque`;
    /// a merge is still told from its value's kind, so every height, and
    /// `too_deep`, is the full build's.
    check: bool,
}

impl Ctx<'_> {
    fn comment_ok(&self, line: usize) -> bool {
        !self.inside.get(line).copied().unwrap_or(false)
    }

    /// The value of `t` and its height: the collections on its longest path
    /// (0 for a scalar). An alias that would put its value deeper than
    /// [`MAX_DEPTH`] is `Opaque` and noted in `too_deep` (D549), so no value
    /// is higher than that.
    ///
    /// Of each node there are at most two values: the one where it is written
    /// and the one its aliases read (D705). So in a build for an alias, a node
    /// with an anchor of its own is that anchor's value, not a copy more.
    fn value(&mut self, t: &Tree) -> (Value, usize) {
        if let Some(anchor) = t.anchor().filter(|_| !self.busy.is_empty()) {
            return match self.shared(anchor, || Some(t)) {
                (v, h) if self.depth + h <= MAX_DEPTH => (v, h),
                // Noted where the node is written, which is as deep or deeper.
                _ => (Value::Opaque, 0),
            };
        }
        self.build(t)
    }

    /// [`Ctx::value`] of a node that is not shared.
    fn build(&mut self, t: &Tree) -> (Value, usize) {
        if !self.check {
            budget::spend(budget::own_units(t));
        }
        let v = match t {
            Tree::Scalar(_) | Tree::Tagged { .. } if self.check => Value::Opaque,
            Tree::Scalar(s) => {
                let comment_ok = self.comment_ok(s.line);
                let of = (self.label.as_ref(), self.top.of(s));
                let mut v = scalar(self.file, of, self.text, s, comment_ok);
                if let Some(v) = Rc::get_mut(&mut v) {
                    // Built for an alias (`shared`): a copy, not the anchor's own.
                    v.aliased = !self.busy.is_empty();
                }
                Value::Scalar(v)
            }
            Tree::Map { entries, .. } => {
                self.depth += 1;
                let (mut m, mut below) = (Map::default(), 0);
                for e in entries {
                    let (v, h) = self.value(&e.value);
                    // A merged map's entries are one level below it, a merged
                    // sequence's two (an upper bound: a later key may replace one).
                    let merged = e.is_merge()
                        && match self.check {
                            true => matches!(v, Value::Map(_) | Value::Seq(_)),
                            false => merge_into(&mut m, &v),
                        };
                    if merged {
                        let lift = if matches!(v, Value::Seq(_)) { 2 } else { 1 };
                        below = below.max(h.saturating_sub(lift));
                        continue;
                    }
                    if let Some(k) = e.key.text.as_ref().filter(|_| !self.check) {
                        m.insert(k.as_str(), v);
                    }
                    if e.key.text.is_some() {
                        below = below.max(h);
                    }
                }
                self.depth -= 1;
                m.entries.shrink_to_fit();
                return (Value::Map(Rc::new(m)), below + 1);
            }
            Tree::Seq { items, .. } => {
                self.depth += 1;
                let (mut out, mut below) = (Vec::with_capacity(items.len()), 0);
                for t in items {
                    let (v, h) = self.value(t);
                    if !self.check {
                        out.push(v);
                    }
                    below = below.max(h);
                }
                self.depth -= 1;
                return (Value::Seq(Rc::new(out)), below + 1);
            }
            Tree::Alias { anchor, span } => {
                let (v, h) = self.anchor(*anchor);
                if self.depth + h <= MAX_DEPTH {
                    return (v, h);
                }
                let line = self.text[..span.start].matches('\n').count() + 1;
                self.too_deep.get_or_insert(line);
                Value::Opaque
            }
            Tree::Tagged {
                tag, args, span, ..
            } if tag == "!reference" => {
                let text = &self.text[span.clone()];
                let after = text
                    .split_once(tag.as_str())
                    .map_or(text, |(_, r)| r)
                    .trim();
                // L6: comment lines between the tag and the sequence are skipped.
                let mut after = after;
                while after.starts_with('#') {
                    after = after.split_once('\n').map_or("", |(_, r)| r).trim_start();
                }
                // D550: in a followed file the tag is named by label and line;
                // each tag keeps that, so cut as a printer cuts it (D706).
                let at = match (&self.label, &self.lines) {
                    (Some(l), Some(x)) => {
                        let at = format!("{l}:{}", x.line_of(span.start) + 1);
                        Some(Rc::from(clip(&at, TEXT_MAX)))
                    }
                    _ => None,
                };
                if after.starts_with(['[', '-']) {
                    let names = args.iter().map(|w| w.value.clone()).collect();
                    Value::Reference(Rc::new((names, at)))
                } else {
                    let text = match at {
                        Some(at) => format!("!reference at {at} is not valid"),
                        None => format!("!reference: {after} is not valid"),
                    };
                    Value::Broken(Rc::new(Skip::new(ReasonClass::Policy, text)))
                }
            }
            Tree::Tagged { .. } => Value::Opaque,
        };
        (v, 0)
    }

    /// The value that the aliases of `anchor` read.
    fn anchor(&mut self, anchor: usize) -> (Value, usize) {
        let doc = self.doc;
        self.shared(anchor, || doc.anchored(anchor))
    }

    /// The value of `target`, the node carrying `anchor`, and its height,
    /// built once from depth 0 (the height does not depend on where the alias
    /// is); one that is still being built is `Opaque`.
    fn shared<'t>(
        &mut self,
        anchor: usize,
        target: impl FnOnce() -> Option<&'t Tree>,
    ) -> (Value, usize) {
        if let Some(v) = self.memo.get(&anchor) {
            return v.clone();
        }
        match target() {
            Some(target) if !self.busy.contains(&anchor) => {
                self.busy.push(anchor);
                let depth = std::mem::take(&mut self.depth);
                let v = self.build(target);
                self.depth = depth;
                self.busy.pop();
                self.memo.insert(anchor, v.clone());
                v
            }
            _ => (Value::Opaque, 0),
        }
    }
}

/// Psych's merge key (D299): a map overwrites the keys it names, in place;
/// a sequence of maps lets the earlier item win. `false`: not a merge value,
/// so the caller keeps `<<` as a literal key.
fn merge_into(m: &mut Map, v: &Value) -> bool {
    match v {
        // M2 (T43): past the budget the result is discarded; stop merging.
        Value::Map(_) | Value::Seq(_) if budget::over() => true,
        Value::Map(x) => {
            for (k, w) in x.entries() {
                m.insert(Rc::clone(k), w.clone());
            }
            true
        }
        Value::Seq(xs) => {
            let mut h = Map::default();
            for x in xs.iter().rev() {
                if let Value::Map(x) = x {
                    for (k, w) in x.entries() {
                        h.insert(Rc::clone(k), w.clone());
                    }
                }
            }
            for (k, w) in h.entries() {
                m.insert(Rc::clone(k), w.clone());
            }
            true
        }
        _ => false,
    }
}

/// The scalars of every document of a file that `select` keeps, with the
/// `Site` rule of the merged tree (D297); the value is what `select` returned.
pub(crate) fn file_scalars<T>(
    file: FileId,
    label: &str,
    text: &str,
    docs: &[Doc],
    select: impl Fn(&ScalarRef) -> Option<T>,
) -> Vec<(T, Rc<Scalar>)> {
    let picked: Vec<_> = (docs.iter().filter_map(|d| d.root.as_ref()))
        .flat_map(|root| root.scalars())
        .filter(|s| !s.span.is_empty())
        .filter_map(|s| Some((select(s)?, s)))
        .collect();
    // Most files select none, and the token scan costs memory per token.
    if picked.is_empty() {
        return Vec::new();
    }
    let inside = ends_inside(&LineIndex::new(text), docs);
    let (label, mut top) = (label_of(file, label), Top::default());
    (picked.into_iter())
        .map(|(t, s)| {
            let comment_ok = !inside.get(s.line).copied().unwrap_or(false);
            let of = (label.as_ref(), top.of(s));
            (t, scalar(file, of, text, s, comment_ok))
        })
        .collect()
}

/// Per line of the file: its end lies inside a scalar or alias token of any
/// document, a key or a token below a tag included (discover's `comment_ok`
/// rule, D297, D639), found in one pass (T43 M2).
fn ends_inside(lines: &LineIndex, docs: &[Doc]) -> Vec<bool> {
    let mut tokens = Vec::new();
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        tokens.extend(root.scalars().into_iter().map(|s| s.span.clone()));
        tokens.extend(root.aliases().into_iter().map(|(_, span)| span));
    }
    #[cfg(test)]
    tokens.iter().for_each(|_| steps::probe());
    tokens.extend(docs.iter().flat_map(|d| d.breaks.iter().cloned()));
    lines.ends_inside(tokens)
}

/// The scalar of one value token (`top` is its first mapping key).
fn scalar(
    file: FileId,
    (label, top): (Option<&Rc<str>>, Option<Rc<str>>),
    text: &str,
    s: &ScalarRef,
    comment_ok: bool,
) -> Rc<Scalar> {
    let null =
        s.style == Style::Plain && matches!(s.value.as_str(), "" | "~" | "null" | "Null" | "NULL");
    Rc::new(Scalar {
        site: Site::new(file, text, s.line, s.span.clone(), &s.value, comment_ok),
        value: s.value.clone(),
        style: s.style,
        null,
        top,
        doc: s.doc,
        aliased: false,
        label: label.cloned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T43 M2 (review: `.a: &a` with K keys and M jobs `<<: *a` took 21 s at
    /// K = M = 2000): a map lookup or insert probes one entry, not every key.
    #[test]
    fn merge_key_fanout_linear() {
        let (k, m) = (200, 200);
        let mut text: String = ".a: &a\n".into();
        text += &(0..k).map(|i| format!("  k{i}: v\n")).collect::<String>();
        text += &(0..m)
            .map(|j| format!("j{j}:\n  <<: *a\n"))
            .collect::<String>();
        steps::probes(4 * k * m);
        let map = parse_map(&text);
        let Some(Value::Map(job)) = map.get("j199") else {
            panic!("no job")
        };
        assert!(job.get("k199").is_some());
    }

    /// T43 M2: an entry spends by the bytes of its key, built or copied, so a
    /// long key cannot multiply the memory one unit stands for.
    #[test]
    fn long_key_spends_by_bytes() {
        let mut map = Map::default();
        {
            let _m = budget::Meter::start(10);
            map.insert("k".repeat(640), Value::Opaque);
            assert!(budget::over(), "a 640-byte key is 11 units");
        }
        let _m = budget::Meter::start(10);
        let _copy = map.clone();
        assert!(budget::over(), "its copy too");
    }

    /// T43 M2 (review: one `variables:` with 100k keys took 77 s).
    #[test]
    fn wide_variables_map_linear() {
        let n = 20_000;
        let vars: String = (0..n).map(|i| format!("  V{i}: x\n")).collect();
        let text = format!("variables:\n{vars}");
        steps::probes(4 * n);
        let map = parse_map(&text);
        let Some(Value::Map(vars)) = map.get("variables") else {
            panic!("no variables")
        };
        assert_eq!(vars.iter().count(), n);
    }

    /// T43 M2 (review: 40k `jI: {image: a:$X}` took 25 s): a scalar's
    /// `comment_ok` does not scan every token of the file, so building the
    /// file and selecting its scalars probes each token a bounded number of
    /// times.
    #[test]
    fn many_image_scalars_linear() {
        let n = 2_000;
        let text: String = (0..n).map(|i| format!("j{i}: {{image: a:$X}}\n")).collect();
        let docs = pin_core::yaml::tree(&text).unwrap();
        steps::probes(10 * n);
        assert!(file_value(FileId(0), "", &text, &docs, 0).is_some());
        let picked = file_scalars(FileId(0), "", &text, &docs, |_| Some(()));
        assert!(picked.len() >= n);
        assert!(picked.iter().all(|(_, s)| s.site.comment_ok));
    }

    /// V1e1d.T21b: a file of which no scalar is selected is not scanned for its
    /// tokens' line ends; a selected scalar still knows its own.
    #[test]
    fn unselected_scalars_cost_no_token_scan() {
        let text = "a: \"x\n  y\"\nb: 1\n";
        let docs = pin_core::yaml::tree(text).unwrap();
        steps::probes(0);
        let none = file_scalars(FileId(0), "", text, &docs, |_| None::<()>);
        steps::probes(usize::MAX);
        assert!(none.is_empty());
        let all = file_scalars(FileId(0), "", text, &docs, |_| Some(()));
        let ok: Vec<_> = (all.iter())
            .map(|(_, s)| (s.value.as_str(), s.site.comment_ok))
            .collect();
        assert!(
            ok.contains(&("x y", false)) && ok.contains(&("1", true)),
            "{ok:?}"
        );
    }

    fn scalar_at<'a>(m: &'a Map, path: &[&str]) -> &'a Scalar {
        let (last, init) = path.split_last().unwrap();
        let mut cur = m;
        for k in init {
            match cur.get(k) {
                Some(Value::Map(x)) => cur = &**x,
                other => panic!("{path:?}: {other:?}"),
            }
        }
        match cur.get(last) {
            Some(Value::Scalar(s)) => s,
            other => panic!("{path:?}: {other:?}"),
        }
    }

    #[test]
    fn scalar_keeps_site() {
        let text = "a:\n  b: \"x\"\n";
        let m = parse_map(text);
        let s = scalar_at(&m, &["a", "b"]);
        let span = text.find('"').unwrap()..text.rfind('"').unwrap() + 1;
        assert_eq!(s.site.line, 1);
        assert_eq!(s.site.span, span);
        assert_eq!(s.site.verbatim, Some(span.start + 1..span.end - 1));
        assert_eq!(s.value, "x");
        assert_eq!(s.top.as_deref(), Some("a"));
    }

    /// D632: the scalars under one top-level key hold one `top` text, in the
    /// merged tree and among a file's selected scalars.
    #[test]
    fn scalars_of_one_job_share_top() {
        let top = |s: &Scalar| s.top.as_deref().expect("top").as_ptr();
        let text = "j:\n  image: a\n  variables:\n    V: b\nk:\n  image: c\n";
        let m = parse_map(text);
        let job = scalar_at(&m, &["j", "image"]);
        assert_eq!(top(job), top(scalar_at(&m, &["j", "variables", "V"])));
        assert_eq!(scalar_at(&m, &["k", "image"]).top.as_deref(), Some("k"));
        let docs = pin_core::yaml::tree(text).unwrap();
        let picked = file_scalars(FileId(0), "", text, &docs, |_| Some(()));
        let of_j: Vec<_> = (picked.iter().map(|(_, s)| s))
            .filter(|s| s.top.as_deref() == Some("j"))
            .collect();
        assert!(of_j.len() > 1, "{of_j:?}");
        assert!(of_j.iter().all(|s| top(s) == top(of_j[0])));
    }

    #[test]
    fn duplicate_key_last_value_first_position() {
        let m = parse_map("a: 1\nb: 2\na: 3\n");
        let keys: Vec<&str> = m.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, ["a", "b"]);
        assert_eq!(scalar_at(&m, &["a"]).value, "3");
    }

    #[test]
    fn null_forms() {
        let m = parse_map("a:\nb: ~\nc: null\nd: \"\"\n");
        assert!(scalar_at(&m, &["a"]).null);
        assert!(scalar_at(&m, &["b"]).null);
        assert!(scalar_at(&m, &["c"]).null);
        assert!(!scalar_at(&m, &["d"]).null);
    }

    #[test]
    fn alias_keeps_anchor_site() {
        let text = ".d: &d\n  IMG: a:1\nj:\n  <<: *d\n";
        let m = parse_map(text);
        let s = scalar_at(&m, &["j", "IMG"]);
        assert_eq!(s.site.line, 1);
        assert_eq!(s.value, "a:1");
    }

    #[test]
    fn merge_key_positional() {
        let text = ".d: &d\n  IMG: y\nj:\n  IMG: x\n  <<: *d\nk:\n  <<: *d\n  IMG: x\n";
        let m = parse_map(text);
        assert_eq!(scalar_at(&m, &["j", "IMG"]).value, "y");
        assert_eq!(scalar_at(&m, &["k", "IMG"]).value, "x");
    }

    #[test]
    fn merge_key_sequence_first_wins() {
        let text = "a: &a\n  K: 1\nb: &b\n  K: 2\nj:\n  <<: [*a, *b]\n";
        let m = parse_map(text);
        assert_eq!(scalar_at(&m, &["j", "K"]).value, "1");
    }

    #[test]
    fn alias_shares_rc() {
        let m = parse_map(".d: &d\n  K: 1\na: *d\nb: *d\n");
        match (m.get("a"), m.get("b")) {
            (Some(Value::Map(x)), Some(Value::Map(y))) => assert!(Rc::ptr_eq(x, y)),
            other => panic!("{other:?}"),
        }
    }

    /// D705: in the value an alias reads, an anchor nested in it is the value
    /// that anchor's own aliases read, and the values are as written.
    #[test]
    fn nested_anchor_is_shared_by_its_aliases() {
        let m = parse_map("a: &a {k: &b {x: 1}, l: &c two}\nb: *a\nc: *b\nd: *c\n");
        let inner = |key: &str| match (key, m.get(key)) {
            ("c", Some(Value::Map(v))) => Rc::clone(v),
            (_, Some(Value::Map(v))) => match v.get("k") {
                Some(Value::Map(v)) => Rc::clone(v),
                other => panic!("{other:?}"),
            },
            (_, other) => panic!("{other:?}"),
        };
        assert!(Rc::ptr_eq(&inner("b"), &inner("c")));
        assert!(!Rc::ptr_eq(&inner("a"), &inner("c")));
        assert!(!scalar_at(&m, &["a", "k", "x"]).aliased);
        for path in [&["b", "k", "x"][..], &["c", "x"], &["b", "l"], &["d"]] {
            assert!(scalar_at(&m, path).aliased, "{path:?}");
        }
        assert_eq!(scalar_at(&m, &["b", "l"]).value, "two");
    }

    /// D549, D705: an alias in a nested anchor that nests too deep is noted
    /// where it is written, and no alias's value is higher than the cap.
    #[test]
    fn nested_anchor_too_deep_is_noted() {
        let nest = |n: usize, inner: &str| format!("{}{inner}{}", "[".repeat(n), "]".repeat(n));
        let a = nest(200, "&b [\n *d]");
        let text = format!(".d: &d {}\n.a: &a {a}\nc: *a\n", nest(60, "x"));
        let docs = pin_core::yaml::tree(&text).unwrap();
        assert_eq!(too_deep(&text, &docs), Some(3));
        assert!(height(&Value::Map(Rc::new(parse_map(&text)))) <= MAX_DEPTH);
    }

    /// D561: a `Value` stays two words; the merged tree holds millions of
    /// them at the size caps (71b29226 grew it to four: +~120 MB peak).
    #[test]
    fn value_stays_two_words() {
        assert!(std::mem::size_of::<Value>() <= 16);
        assert!(std::mem::size_of::<(String, Value)>() <= 40);
    }

    /// D631: a key is stored once. A copy, `<<:`, `deep_merge`, `extends` and
    /// the resolved configuration hold the same key.
    #[test]
    fn map_copy_shares_keys() {
        fn child<'a>(m: &'a Map, k: &str) -> &'a Map {
            match m.get(k) {
                Some(Value::Map(x)) => x,
                other => panic!("{k}: {other:?}"),
            }
        }
        fn key<'a>(m: &'a Map, k: &str) -> &'a Rc<str> {
            m.entries().find(|(n, _)| &***n == k).expect("key").0
        }
        let same = |a: &Map, b: &Map, k: &str| Rc::ptr_eq(key(a, k), key(b, k));
        let m = parse_map(".a: &a\n  x: 1\nb:\n  extends: .a\nc:\n  <<: *a\nd:\n  <<: [*a]\n");
        let a = child(&m, ".a");
        // Two holders: the entry and the index.
        let wide: String = (0..10).map(|i| format!("k{i}: v\n")).collect();
        let w = parse_map(&wide);
        assert!(w.entries().all(|(k, _)| Rc::strong_count(k) == 2), "index");
        assert!(same(&m.clone(), &m, "b"), "clone");
        // Both `<<:` forms copy the one value of the alias (built apart from `.a`).
        assert!(same(child(&m, "c"), child(&m, "d"), "x"), "merge key");
        let extended = crate::pipeline::structure::extend_all(&m).config;
        assert!(same(child(&extended, "b"), a, "x"), "extends");
        let resolved = crate::pipeline::structure::resolve_reached(&m).0;
        assert!(same(child(&resolved, ".a"), a, "x"), "!reference pass");
        let base = parse_map("p:\n  x: 1\n");
        let over = parse_map("p:\n  x: 2\n  w: 1\nq: 1\n");
        let value = |m: &Map| Value::Map(Rc::new(m.clone()));
        let Value::Map(got) = deep_merge(&value(&base), &value(&over)) else {
            panic!("not a map");
        };
        assert!(same(&got, &base, "p"), "deep_merge, both sides");
        assert!(same(child(&got, "p"), child(&base, "p"), "x"));
        assert!(same(child(&got, "p"), child(&over, "p"), "w"), "only over");
        assert!(same(&got, &over, "q"), "only over");
    }

    /// D631: up to 8 entries a map holds no index (each key has one holder),
    /// and a parsed map's entry list holds no room to spare.
    #[test]
    fn small_map_has_no_index() {
        for n in [1, 5, 8, 9] {
            let text: String = (0..n).map(|i| format!("k{i}: v\n")).collect();
            let m = parse_map(&text);
            let holders = if n > 8 { 2 } else { 1 };
            for (k, _) in m.entries() {
                assert_eq!(Rc::strong_count(k), holders, "{n} keys, {k}");
                assert!(m.get(k).is_some(), "{n} keys, {k}");
            }
            assert!(m.get("k").is_none(), "{n} keys");
            assert_eq!(m.entries.capacity(), n, "{n} keys");
        }
    }

    /// D631: any sequence of inserts, removes and lookups over up to 20 keys
    /// reads as an ordered list of unique keys, through the index threshold
    /// both ways.
    #[test]
    fn map_equals_model() {
        let value = |n: u64| Value::Reference(Rc::new((vec![n.to_string()], None)));
        let number = |v: &Value| match v {
            Value::Reference(r) => r.0[0].parse::<u64>().unwrap(),
            other => panic!("{other:?}"),
        };
        // xorshift64: fixed seeds, so a failure repeats.
        let (mut up, mut down) = (0, 0);
        for seed in 1..=300_u64 {
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut random = |n: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % n
            };
            let keys = 1 + random(20);
            let (mut m, mut model) = (Map::default(), Vec::<(String, u64)>::new());
            for step in 0..200_u64 {
                let key = format!("k{}", random(keys));
                let at = model.iter().position(|(k, _)| *k == key);
                let before = model.len();
                // Phases of 40 steps: mostly inserts, then mostly removes.
                let inserts = if step / 40 % 2 == 0 { 8 } else { 2 };
                if random(10) < inserts {
                    m.insert(key.as_str(), value(step));
                    match at {
                        Some(i) => model[i].1 = step,
                        None => model.push((key, step)),
                    }
                } else {
                    let want = at.map(|i| model.remove(i).1);
                    let got = m.remove(&key).map(|v| number(&v));
                    assert_eq!(got, want, "seed {seed}, step {step}: remove {key}");
                }
                up += usize::from(before == 8 && model.len() == 9);
                down += usize::from(before == 9 && model.len() == 8);
                if random(50) == 0 {
                    m = m.clone();
                }
                let got: Vec<_> = m.iter().map(|(k, v)| (k.to_string(), number(v))).collect();
                assert_eq!(got, model, "seed {seed}, step {step}");
                for k in (0..keys).map(|i| format!("k{i}")) {
                    let want = model.iter().find(|(n, _)| *n == k).map(|e| e.1);
                    let got = m.get(&k).map(number);
                    assert_eq!(got, want, "seed {seed}, step {step}: get {k}");
                }
            }
        }
        assert!(
            up > 100 && down > 100,
            "the threshold: {up} up, {down} down"
        );
    }

    #[test]
    fn reference_tag_kept() {
        let m = parse_map("IMG: !reference [.v, variables, IMG]\n");
        match m.get("IMG") {
            Some(Value::Reference(r)) => assert_eq!(r.0, [".v", "variables", "IMG"]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reference_tag_forms() {
        let m = parse_map("a: !reference .a\nb: !reference {a: b}\nc: !reference [.a]\n");
        assert!(
            matches!(m.get("a"), Some(Value::Broken(_))),
            "{:?}",
            m.get("a")
        );
        assert!(
            matches!(m.get("b"), Some(Value::Broken(_))),
            "{:?}",
            m.get("b")
        );
        assert!(
            matches!(m.get("c"), Some(Value::Reference(..))),
            "{:?}",
            m.get("c")
        );
    }

    /// `key=value` and `key[i]=…` lines, for comparing merged maps.
    fn flat(v: &Value, prefix: &str, out: &mut Vec<String>) {
        match v {
            Value::Scalar(s) => out.push(format!("{prefix}={}", s.value)),
            Value::Map(m) => m
                .iter()
                .for_each(|(k, w)| flat(w, &format!("{prefix}.{k}"), out)),
            Value::Seq(xs) => xs
                .iter()
                .enumerate()
                .for_each(|(i, w)| flat(w, &format!("{prefix}[{i}]"), out)),
            other => out.push(format!("{prefix}={other:?}")),
        }
    }

    fn merged(a: &str, b: &str) -> Vec<String> {
        let v = deep_merge(
            &Value::Map(Rc::new(parse_map(a))),
            &Value::Map(Rc::new(parse_map(b))),
        );
        let mut out = Vec::new();
        flat(&v, "", &mut out);
        out
    }

    #[test]
    fn deep_merge_maps_recursive() {
        let got = merged("a: {x: 1, y: 1}\n", "a: {y: 2, z: 2}\nb: 3\n");
        assert_eq!(got, [".a.x=1", ".a.y=2", ".a.z=2", ".b=3"]);
    }

    #[test]
    fn deep_merge_replaces_seq_and_scalar() {
        let got = merged("s: [1, 2]\nt: x\n", "s: [3]\nt: y\n");
        assert_eq!(got, [".s[0]=3", ".t=y"]);
    }

    #[test]
    fn deep_merge_alias_dag_is_linear() {
        // §K R4: both sides hold a 40-level alias DAG (2^40 paths), as the same
        // `Rc`s (`extends` in one file) or as copies (two included files).
        let text = alias_dag(40, "x: y");
        let one = Value::Map(Rc::new(parse_map(&text)));
        let copy = Value::Map(Rc::new(parse_map(&text)));
        for (a, b) in [(&one, &one), (&one, &copy)] {
            steps::budget(10_000);
            let Value::Map(m) = deep_merge(a, b) else {
                panic!("not a map");
            };
            match m.get(".l40") {
                Some(Value::Map(top)) => match (top.get("a"), top.get("b")) {
                    (Some(Value::Map(x)), Some(Value::Map(y))) => assert!(Rc::ptr_eq(x, y)),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn deep_merge_null_replaces_map() {
        let got = merged("a: {x: 1}\n", "a:\n");
        assert_eq!(got, [".a="]);
    }

    #[test]
    fn inherit_forms() {
        let job = |t: &str| parse_map(&format!("inherit:\n  variables: {t}\n"));
        assert_eq!(
            inherit(&parse_map("script: x\n"), "variables"),
            Inherit::All
        );
        assert_eq!(inherit(&job("false"), "variables"), Inherit::Nothing);
        assert_eq!(inherit(&job("true"), "variables"), Inherit::All);
        assert_eq!(inherit(&job("\"no\""), "variables"), Inherit::All);
        assert_eq!(
            inherit(&job("[A, B]"), "variables"),
            Inherit::Only(["A", "B"].map(String::from).into())
        );
    }

    #[test]
    fn yaml11_false_spellings() {
        // L2: Psych reads a plain no/off/false in any case as false (G6).
        let job = |t: &str| parse_map(&format!("inherit:\n  variables: {t}\n"));
        for t in ["no", "off", "False", "FALSE", "NO"] {
            assert_eq!(inherit(&job(t), "variables"), Inherit::Nothing, "{t}");
        }
        assert_eq!(inherit(&job("\"no\""), "variables"), Inherit::All);
    }

    #[test]
    fn reference_block_sequence_with_comment() {
        // L6: a comment between the tag and the sequence keeps the form.
        let m = parse_map(
            "a: !reference # x\n  - .a\n  - b\nb: !reference # y\n  [.a, b]\nc: !reference\n  # z\n  - .c\n",
        );
        for k in ["a", "b", "c"] {
            assert!(
                matches!(m.get(k), Some(Value::Reference(..))),
                "{k}: {:?}",
                m.get(k)
            );
        }
    }

    /// `n` hidden anchors, each nesting the one before (`a<k>` is `k + 1`
    /// levels deep), and `j.v.V: *a<n-1>` on line `n + 2`.
    fn nested(n: usize) -> String {
        let mut text = ".a0: &a0 [x]\n".to_string();
        text += &(1..n)
            .map(|k| format!(".a{k}: &a{k} [*a{}]\n", k - 1))
            .collect::<String>();
        text + &format!("j:\n  v: {{V: *a{}}}\n", n - 1)
    }

    /// The collections on the longest path of `v`.
    fn height(v: &Value) -> usize {
        match v {
            Value::Map(m) => 1 + m.iter().map(|(_, w)| height(w)).max().unwrap_or(0),
            Value::Seq(xs) => 1 + xs.iter().map(height).max().unwrap_or(0),
            _ => 0,
        }
    }

    /// V1e1a.T29k (D549): through aliases a value nests at most `MAX_DEPTH`
    /// levels. `j.v.V` is 3 + 253 levels at the cap; one more and its alias
    /// is `Opaque` and named by line, so no walker sees a deeper value.
    #[test]
    fn alias_nesting_capped() {
        let at_cap = nested(253);
        let docs = pin_core::yaml::tree(&at_cap).unwrap();
        assert_eq!(too_deep(&at_cap, &docs), None);
        assert_eq!(height(&Value::Map(Rc::new(parse_map(&at_cap)))), MAX_DEPTH);
        let over = nested(254);
        let docs = pin_core::yaml::tree(&over).unwrap();
        assert_eq!(too_deep(&over, &docs), Some(256));
        // The full build notes the same line as the heights-only check.
        let ends = LineEnds::new(&over, &docs);
        let built = file_value_checked(FileId(0), "", &over, &docs, 0, &ends);
        assert_eq!(built.err().map(|(_, line)| line), Some(256));
        let m = parse_map(&over);
        assert!(matches!(m.get("j"), Some(Value::Map(j)) if matches!(
            j.get("v"), Some(Value::Map(v)) if matches!(v.get("V"), Some(Value::Opaque)))));
        // 3000 links on a 2 MiB stack: `.a255` (line 256) is the first past it.
        let t = std::thread::Builder::new().stack_size(2 << 20);
        let (line, h) = t
            .spawn(|| {
                let text = nested(3000);
                let docs = pin_core::yaml::tree(&text).unwrap();
                let h = height(&Value::Map(Rc::new(parse_map(&text))));
                (too_deep(&text, &docs), h)
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!((line, h), (Some(256), MAX_DEPTH));
    }

    /// D549: a merge key's entries join its map, so a merge chain longer
    /// than the cap stays shallow (T29e's `alias_chain_run_file` is read).
    #[test]
    fn merge_chain_not_too_deep() {
        let mut text = ".m0: &m0 {K0: x}\n".to_string();
        for k in 1..400 {
            text += &format!(".m{k}: &m{k} {{<<: *m{}, K{k}: x}}\n", k - 1);
        }
        text += "j: {v: {<<: *m399}}\n";
        let docs = pin_core::yaml::tree(&text).unwrap();
        assert_eq!(too_deep(&text, &docs), None);
        let m = parse_map(&text);
        assert_eq!(height(m.get("j").unwrap()), 2);
    }

    #[test]
    fn comment_ok_false_inside_multiline_token() {
        let m = parse_map("a: \"x\n  y\"\nb: 1\n");
        assert!(!scalar_at(&m, &["a"]).site.comment_ok);
        assert!(scalar_at(&m, &["b"]).site.comment_ok);
    }

    /// D639: a line that ends inside a key, or anywhere in a node with a
    /// local tag or in a complex key, holds no comment either; a line break
    /// between their tokens is none.
    #[test]
    fn comment_ok_false_inside_multiline_key_and_tag() {
        let ok = |rest: &str| {
            let m = parse_map(&format!("j: {{image: a, {rest}}}\nb: 1\n"));
            assert!(scalar_at(&m, &["b"]).site.comment_ok, "{rest}");
            scalar_at(&m, &["j", "image"]).site.comment_ok
        };
        for inside in [
            "? \"K # 0.9\n  X\" : v",
            "? K\n  X\n  : v",
            "x: {? 'K # 0.9\n  X' : v}",
            "x: !foo \"K # 0.9\n  Y\"",
            "x: !foo K\n  Y",
            "x: !reference [\"K # 0.9\n  Y\", z]",
            "x: !foo {a: [{b: \"K # 0.9\n  Y\"}]}",
            "x: !foo {? \"K # 0.9\n  Y\" : v}",
            "? [a, \"K # 0.9\n  Y\"] : v",
        ] {
            assert!(!ok(inside), "{inside}");
        }
        for between in [
            "? K\n  : v",
            "x: !foo\n  Y",
            "x: !reference [.a,\n  b]",
            "x: !foo {a: 1,\n  b: 2}",
            "? [a,\n  b] : v",
        ] {
            assert!(ok(between), "{between}");
        }
    }
}

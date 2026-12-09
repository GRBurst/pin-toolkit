//! The merged-tree value, aliases and merge keys (V §6.1, §15; D298, D299).

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use pin_core::origin::{FileId, Site, Skip};
use pin_core::report::ReasonClass;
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
    /// (D550: a reason names that, never the names).
    Reference(Rc<Vec<String>>, Option<Rc<str>>),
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
    pub top: Option<String>,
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

/// The label a scalar of `file` carries (D550): `label` for a followed file.
fn label_of(file: FileId, label: &str) -> Option<Rc<str>> {
    file.is_external().then(|| Rc::from(label))
}

/// An ordered mapping with unique keys (D299: a duplicate keeps its first
/// position and takes the last value), indexed by key (T43 M2: a lookup does
/// not scan every key).
#[derive(Debug, Default)]
pub(crate) struct Map {
    entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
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
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        #[cfg(test)]
        steps::probe();
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    /// Overwrites the value in place, or appends a new key.
    pub(crate) fn insert(&mut self, key: String, value: Value) {
        #[cfg(test)]
        steps::probe();
        budget::spend(budget::key_units(key.len()));
        match self.index.get(&key) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.index.remove(key)?;
        let (_, v) = self.entries.remove(i);
        self.index
            .values_mut()
            .filter(|j| **j > i)
            .for_each(|j| *j -= 1);
        Some(v)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}

/// The merged value of `docs[index]` of a file (`None` without a root);
/// `label` names a followed file in reasons (D550).
pub(crate) fn file_value(
    file: FileId,
    label: &str,
    text: &str,
    docs: &[Doc],
    index: usize,
) -> Option<Value> {
    let doc = docs.get(index)?;
    let label = label_of(file, label);
    let mut cx = Ctx {
        file,
        lines: label.as_ref().map(|_| LineIndex::new(text)),
        label,
        text,
        doc,
        inside: ends_inside(text, docs),
        memo: HashMap::new(),
        busy: Vec::new(),
    };
    doc.root.as_ref().map(|t| cx.value(t))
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
        Some(Value::Seq(xs)) => Inherit::Only(
            xs.iter()
                .filter_map(|x| match x {
                    Value::Scalar(s) => Some(s.value.clone()),
                    _ => None,
                })
                .collect(),
        ),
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
            for (k, w) in y.iter() {
                let merged = match m.get(k) {
                    Some(v) => merge_memo(v, w, memo),
                    None => w.clone(),
                };
                m.insert(k.to_string(), merged);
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
    lines: Option<LineIndex>,
    text: &'a str,
    doc: &'a Doc,
    /// Per line: its end lies inside a multi-line token.
    inside: Vec<bool>,
    memo: HashMap<usize, Value>,
    busy: Vec<usize>,
}

impl Ctx<'_> {
    fn comment_ok(&self, line: usize) -> bool {
        !self.inside.get(line).copied().unwrap_or(false)
    }

    fn value(&mut self, t: &Tree) -> Value {
        budget::spend(budget::node_units());
        match t {
            Tree::Scalar(s) => {
                let comment_ok = self.comment_ok(s.line);
                let mut v = scalar(self.file, self.label.as_ref(), self.text, s, comment_ok);
                if let Some(v) = Rc::get_mut(&mut v) {
                    // Built for an alias (`anchor`): a copy, not the anchor's own.
                    v.aliased = !self.busy.is_empty();
                }
                Value::Scalar(v)
            }
            Tree::Map { entries, .. } => {
                let mut m = Map::default();
                for e in entries {
                    let v = self.value(&e.value);
                    if e.is_merge() && merge_into(&mut m, &v) {
                        continue;
                    }
                    if let Some(k) = &e.key.text {
                        m.insert(k.clone(), v);
                    }
                }
                Value::Map(Rc::new(m))
            }
            Tree::Seq { items, .. } => {
                Value::Seq(Rc::new(items.iter().map(|t| self.value(t)).collect()))
            }
            Tree::Alias { anchor, .. } => self.anchor(*anchor),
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
                // D550: in a followed file the tag is named by label and line.
                let at = match (&self.label, &self.lines) {
                    (Some(l), Some(x)) => {
                        Some(Rc::from(format!("{l}:{}", x.line_of(span.start) + 1)))
                    }
                    _ => None,
                };
                if after.starts_with(['[', '-']) {
                    let names = args.iter().map(|w| w.value.clone()).collect();
                    Value::Reference(Rc::new(names), at)
                } else {
                    let text = match at {
                        Some(at) => format!("!reference at {at} is not valid"),
                        None => format!("!reference: {after} is not valid"),
                    };
                    Value::Broken(Rc::new(Skip::new(ReasonClass::Policy, text)))
                }
            }
            Tree::Tagged { .. } => Value::Opaque,
        }
    }

    /// The value of the node carrying `anchor`, built once; an alias that is
    /// still being built is `Opaque`.
    fn anchor(&mut self, anchor: usize) -> Value {
        if let Some(v) = self.memo.get(&anchor) {
            return v.clone();
        }
        let doc = self.doc;
        match doc.anchored(anchor) {
            Some(target) if !self.busy.contains(&anchor) => {
                self.busy.push(anchor);
                let v = self.value(target);
                self.busy.pop();
                self.memo.insert(anchor, v.clone());
                v
            }
            _ => Value::Opaque,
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
            for (k, w) in x.iter() {
                m.insert(k.to_string(), w.clone());
            }
            true
        }
        Value::Seq(xs) => {
            let mut h = Map::default();
            for x in xs.iter().rev() {
                if let Value::Map(x) = x {
                    for (k, w) in x.iter() {
                        h.insert(k.to_string(), w.clone());
                    }
                }
            }
            for (k, w) in h.iter() {
                m.insert(k.to_string(), w.clone());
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
    let inside = ends_inside(text, docs);
    let label = label_of(file, label);
    let mut out = Vec::new();
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        for s in root.scalars() {
            if s.span.is_empty() {
                continue;
            }
            let Some(t) = select(s) else { continue };
            let comment_ok = !inside.get(s.line).copied().unwrap_or(false);
            out.push((t, scalar(file, label.as_ref(), text, s, comment_ok)));
        }
    }
    out
}

/// Per line of the file: its end lies inside a scalar or alias token of any
/// document (discover's `comment_ok` rule, D297), found in one pass (T43 M2).
fn ends_inside(text: &str, docs: &[Doc]) -> Vec<bool> {
    let mut tokens = Vec::new();
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        tokens.extend(root.scalars().into_iter().map(|s| s.span.clone()));
        tokens.extend(root.aliases().into_iter().map(|(_, span)| span));
    }
    #[cfg(test)]
    tokens.iter().for_each(|_| steps::probe());
    LineIndex::new(text).ends_inside(tokens)
}

/// The scalar of one value token (`top` is its first mapping key).
pub(crate) fn scalar(
    file: FileId,
    label: Option<&Rc<str>>,
    text: &str,
    s: &ScalarRef,
    comment_ok: bool,
) -> Rc<Scalar> {
    let null =
        s.style == Style::Plain && matches!(s.value.as_str(), "" | "~" | "null" | "Null" | "NULL");
    let top = s.path.iter().find_map(|seg| match seg {
        PathSeg::Key(k) => Some(k.clone()),
        _ => None,
    });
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

    #[test]
    fn reference_tag_kept() {
        let m = parse_map("IMG: !reference [.v, variables, IMG]\n");
        match m.get("IMG") {
            Some(Value::Reference(r, _)) => assert_eq!(**r, [".v", "variables", "IMG"]),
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

    #[test]
    fn comment_ok_false_inside_multiline_token() {
        let m = parse_map("a: \"x\n  y\"\nb: 1\n");
        assert!(!scalar_at(&m, &["a"]).site.comment_ok);
        assert!(scalar_at(&m, &["b"]).site.comment_ok);
    }
}

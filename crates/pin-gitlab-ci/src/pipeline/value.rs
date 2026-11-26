//! The merged-tree value, aliases and merge keys (V §6.1, §15; D298, D299).
//! The pure GitLab pipeline model (V §6.1 local part, §6.2; D294-D317): which
//! files form which pipeline, how they merge, and how `extends`, `!reference`
//! and `default:` shape each job. Reads go through `ProjectFiles`; nothing
//! here does I/O or is wired into a run (D295).
// D314, test builds: the lane pieces stay unused until T25 (as `mod.rs`).
#![cfg_attr(test, allow(dead_code))]

use std::collections::HashMap;
use std::rc::Rc;

use pin_core::origin::{FileId, Site, Skip};
use pin_core::text::LineIndex;
use pin_core::yaml::{Doc, PathSeg, ScalarRef, Style, Tree};

/// A value of the merged tree. Every scalar keeps its [`Site`] (D297).
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Scalar(Rc<Scalar>),
    Map(Rc<Map>),
    Seq(Rc<Vec<Value>>),
    Reference(Rc<Vec<String>>),
    Broken(Rc<Skip>),
    Opaque,
}

/// A scalar of the merged tree: its site, decoded value, style, whether it
/// is null, its first mapping key (`top`) and its document.
#[derive(Debug)]
pub(crate) struct Scalar {
    pub site: Site,
    pub value: String,
    pub style: Style,
    pub null: bool,
    pub top: Option<String>,
    pub doc: usize,
}

/// An ordered mapping with unique keys (D299: a duplicate keeps its first
/// position and takes the last value).
#[derive(Clone, Debug, Default)]
pub(crate) struct Map {
    entries: Vec<(String, Value)>,
}

impl Map {
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Overwrites the value in place, or appends a new key.
    pub(crate) fn insert(&mut self, key: String, value: Value) {
        match self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(i).1)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}

/// The merged value of `docs[index]` of a file (`None` without a root).
pub(crate) fn file_value(file: FileId, text: &str, docs: &[Doc], index: usize) -> Option<Value> {
    let mut tokens = Vec::new();
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        tokens.extend(root.scalars().into_iter().map(|s| s.span.clone()));
        tokens.extend(root.aliases().into_iter().map(|(_, span)| span));
    }
    let doc = docs.get(index)?;
    let mut cx = Ctx {
        file,
        text,
        doc,
        lines: LineIndex::new(text),
        tokens,
        memo: HashMap::new(),
        busy: Vec::new(),
    };
    doc.root.as_ref().map(|t| cx.value(t))
}

/// The one YAML → `Map` test helper (L8).
#[cfg(test)]
pub(crate) fn parse_map(text: &str) -> Map {
    let docs = pin_core::yaml::tree(text).expect("valid YAML");
    match file_value(FileId(0), text, &docs, 0) {
        Some(Value::Map(m)) => Rc::unwrap_or_clone(m),
        other => panic!("not a map: {other:?}"),
    }
}

/// The per-file state of a build: the text, its line ends and every scalar
/// and alias span of the file (discover's `comment_ok` rule, D297), and the
/// anchors built so far (VD25: an alias shares its anchor's `Rc`).
struct Ctx<'a> {
    file: FileId,
    text: &'a str,
    doc: &'a Doc,
    lines: LineIndex,
    tokens: Vec<std::ops::Range<usize>>,
    memo: HashMap<usize, Value>,
    busy: Vec<usize>,
}

impl Ctx<'_> {
    fn comment_ok(&self, line: usize) -> bool {
        self.lines
            .line_end(line)
            .is_none_or(|end| !self.tokens.iter().any(|t| t.start < end && end < t.end))
    }

    fn value(&mut self, t: &Tree) -> Value {
        match t {
            Tree::Scalar(s) => {
                let comment_ok = self.comment_ok(s.line);
                Value::Scalar(scalar(self.file, self.text, s, comment_ok))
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

/// The scalar of one value token (`top` is its first mapping key).
pub(crate) fn scalar(file: FileId, text: &str, s: &ScalarRef, comment_ok: bool) -> Rc<Scalar> {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn comment_ok_false_inside_multiline_token() {
        let m = parse_map("a: \"x\n  y\"\nb: 1\n");
        assert!(!scalar_at(&m, &["a"]).site.comment_ok);
        assert!(scalar_at(&m, &["b"]).site.comment_ok);
    }
}

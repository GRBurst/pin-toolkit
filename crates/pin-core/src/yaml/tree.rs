//! The YAML tree (V §5.8): mappings with keys and spans in order,
//! sequences, scalars, collection anchors and aliases, merge keys as
//! written, and the arguments of local tags (`!reference [a, b]`).
//! Built from the same parser events and offset tables as [`scan`]: every
//! value scalar IS scan's `ScalarRef` (D281); aliased content keeps the
//! anchor's sites (VD25).

use super::*; // Walker, Frame, ScalarRef, Node, Style, ScanError, token_span, opaque_tag, bare_cr, parse, RETRY_BUDGET, LineIndex

/// One document of the stream; `root` is `None` when it holds no node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub index: usize,
    pub root: Option<Tree>,
    /// The tokens holding a line break that are no value of `root`
    /// ([`scan_breaks`]).
    pub breaks: Vec<Range<usize>>,
}

/// A value node.
///
/// Two id spaces (L3): an anchor id is the parser's (`&a` and every `*a`
/// that names it carry one `anchor`); a node id (`Map::id`, `Seq::id`) is
/// the walker's (`ScalarRef::parent` uses the same space). An
/// [`Tree::Alias`] names its anchor, whatever node carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tree {
    Scalar(ScalarRef),
    Map {
        id: usize,
        anchor: Option<usize>,
        entries: Vec<Entry>,
    },
    Seq {
        id: usize,
        anchor: Option<usize>,
        items: Vec<Tree>,
    },
    /// `*name`: the anchor id it names, and the token's span.
    Alias {
        anchor: usize,
        span: Range<usize>,
    },
    /// A node with a local tag (`!reference`): its arguments, the node's
    /// span (from its first property to its end) and its anchor, if any.
    Tagged {
        tag: String,
        args: Vec<Word>,
        span: Range<usize>,
        anchor: Option<usize>,
    },
}

/// A mapping entry: the key as written, and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: Key,
    pub value: Tree,
}

/// A mapping key. `text` is `None` for a complex key (a collection or an
/// alias at key position); its span is empty there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub text: Option<String>,
    pub span: Range<usize>,
}

/// A plain or quoted token of a tag's arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub value: String,
    pub span: Range<usize>,
    pub style: Style,
}

impl Doc {
    /// The node that carries anchor `anchor` (pre-order; aliases are not
    /// followed): the target of an alias naming it.
    pub fn anchored(&self, anchor: usize) -> Option<&Tree> {
        self.root.as_ref()?.anchored(anchor)
    }
}

impl Entry {
    /// A merge key `<<`, kept as written.
    pub fn is_merge(&self) -> bool {
        self.key.text.as_deref() == Some("<<")
    }
}

impl Tree {
    /// Aliases (`*name`) in pre-order: `(anchor id, span)`.
    pub fn aliases(&self) -> Vec<(usize, Range<usize>)> {
        let mut out = Vec::new();
        self.collect_aliases(&mut out);
        out
    }

    /// The anchor the node carries (`Alias` carries none: it names one).
    pub fn anchor(&self) -> Option<usize> {
        match self {
            Tree::Scalar(s) => s.anchor,
            Tree::Map { anchor, .. } | Tree::Seq { anchor, .. } | Tree::Tagged { anchor, .. } => {
                *anchor
            }
            Tree::Alias { .. } => None,
        }
    }

    /// The node carrying anchor `anchor`, pre-order (see [`Doc::anchored`]).
    pub fn anchored(&self, anchor: usize) -> Option<&Tree> {
        if self.anchor() == Some(anchor) {
            return Some(self);
        }
        match self {
            Tree::Map { entries, .. } => entries.iter().find_map(|e| e.value.anchored(anchor)),
            Tree::Seq { items, .. } => items.iter().find_map(|t| t.anchored(anchor)),
            Tree::Scalar(_) | Tree::Alias { .. } | Tree::Tagged { .. } => None,
        }
    }

    fn collect_aliases(&self, out: &mut Vec<(usize, Range<usize>)>) {
        match self {
            Tree::Alias { anchor, span } => out.push((*anchor, span.clone())),
            Tree::Map { entries, .. } => entries.iter().for_each(|e| e.value.collect_aliases(out)),
            Tree::Seq { items, .. } => items.iter().for_each(|t| t.collect_aliases(out)),
            Tree::Scalar(_) | Tree::Tagged { .. } => {}
        }
    }

    /// Value scalars in pre-order (keys and Tagged args excluded): scan's order.
    pub fn scalars(&self) -> Vec<&ScalarRef> {
        let mut out = Vec::new();
        self.collect_scalars(&mut out);
        out
    }

    fn collect_scalars<'a>(&'a self, out: &mut Vec<&'a ScalarRef>) {
        match self {
            Tree::Scalar(s) => out.push(s),
            Tree::Map { entries, .. } => entries.iter().for_each(|e| e.value.collect_scalars(out)),
            Tree::Seq { items, .. } => items.iter().for_each(|t| t.collect_scalars(out)),
            Tree::Alias { .. } | Tree::Tagged { .. } => {}
        }
    }
}

/// The tree of `text`, one [`Doc`] per document. Errors are scan's.
pub fn tree(text: &str) -> Result<Vec<Doc>, ScanError> {
    let mut left = MAX_PATH_BYTES;
    tree_within(text, &mut left)
}

/// [`tree`] whose paths draw on `left`, a budget shared by several files
/// (D567: a project's files share [`MAX_PATH_BYTES`]): past it the file is
/// [`PATHS_TOO_LARGE`]; else the bytes its paths hold are taken from
/// `left`. D574: the walks that failed first (tab retries, or a YAML
/// error) take what they built from `left` as well, error or not, so the
/// retries are bounded by it in total; a walk cut by the budget takes
/// nothing (the caller decides).
pub fn tree_within(text: &str, left: &mut usize) -> Result<Vec<Doc>, ScanError> {
    if let Some(e) = bare_cr(text) {
        return Err(e);
    }
    let lines = LineIndex::new(text);
    let mut budget = RETRY_BUDGET;
    // D567: the validating walk is bounded by what is left as well.
    let mut spent = 0;
    let parsed = parse(
        text,
        text.to_string(),
        &lines,
        &[],
        &mut budget,
        *left,
        Some(&mut spent),
    );
    *left = left.saturating_sub(spent);
    let (_, src) = parsed?;
    let mut c2b: Vec<usize> = src.char_indices().map(|(b, _)| b).collect();
    c2b.push(src.len());
    let mut b = Builder {
        w: Walker {
            text,
            src: src.as_bytes(),
            c2b: &c2b,
            lines: &lines,
            mask: &[],
            stack: Vec::new(),
            next_id: 1,
            docs_seen: 0,
            skip: None,
            nodes: Vec::new(),
            flows: Vec::new(),
            flow: None,
            breaks: Vec::new(),
            depth: 0,
            path_bytes: 0,
            path_max: *left,
        },
        open: Vec::new(),
        docs: Vec::new(),
        hidden: None,
    };
    let mut at = 0;
    for item in Parser::new_from_str(&src) {
        let (ev, span) = item.map_err(|e| ScanError {
            line: Some(e.marker().line()),
            msg: format!("invalid YAML: {}", e.info()),
        })?; // unreachable: parse() accepted src
        super::parsed(&mut at, span.end.index());
        b.event(ev, &span)?;
    }
    *left -= b.w.path_bytes;
    Ok(b.docs)
}

/// A collection being built.
enum Open {
    Map {
        id: usize,
        anchor: Option<usize>,
        entries: Vec<Entry>,
        key: Option<Key>,
    },
    Seq {
        id: usize,
        anchor: Option<usize>,
        items: Vec<Tree>,
    },
}

/// A subtree that scan skips, with its open-collection depth (the
/// subtree's own collection included): a local-tagged node attaches as one
/// `Tagged` node, a complex key sets its map's key.
enum Hidden {
    Tagged {
        tag: String,
        args: Vec<Word>,
        anchor: Option<usize>,
        start: usize,
    },
    ComplexKey {
        start: usize,
    },
}

/// Forwards every parser event to the scan walker (its state stays exact)
/// and builds the tree from what the walker did with it.
struct Builder<'a> {
    w: Walker<'a>,
    open: Vec<Open>,
    docs: Vec<Doc>,
    hidden: Option<(usize, Hidden)>,
}

fn internal(msg: &str) -> ScanError {
    ScanError {
        line: None,
        msg: format!("internal: tree: {msg}"),
    }
}

impl Builder<'_> {
    fn event(&mut self, ev: Event<'_>, span: &Span) -> Result<(), ScanError> {
        let at_key = matches!(self.open.last(), Some(Open::Map { key: None, .. }));
        // D558: a scalar node moves into the tree; the walker keeps none.
        self.w.nodes.clear();
        let before = self.w.nodes.len();
        let kind = ev.clone();
        let is_map = matches!(kind, Event::MappingStart(..));
        self.w.event(ev, span)?;
        if self.hidden.is_some() {
            return self.hidden_event(kind, span);
        }
        match kind {
            Event::DocumentStart(_) => self.docs.push(Doc {
                index: self.docs.len(),
                root: None,
                breaks: Vec::new(),
            }),
            Event::DocumentEnd => {
                if let Some(doc) = self.docs.last_mut() {
                    doc.breaks = std::mem::take(&mut self.w.breaks);
                }
            }
            Event::Scalar(value, style, anchor, tag) => {
                let props = anchor > 0 || tag.is_some();
                if at_key {
                    self.set_key(self.key(&value, style, props, span)?)?;
                } else if let Some(tag) = opaque_tag(&tag) {
                    let arg = self.word(&value, style, props, span)?;
                    let (start, end) = self.w.bytes(span)?;
                    self.attach(Tree::Tagged {
                        tag,
                        args: vec![arg],
                        span: start..end,
                        anchor: (anchor > 0).then_some(anchor),
                    })?;
                } else {
                    debug_assert_eq!(self.w.nodes.len(), before + 1);
                    let Some(Node::Scalar(s)) = self.w.nodes.pop() else {
                        return Err(internal("no scalar node"));
                    };
                    self.attach(Tree::Scalar(s))?;
                }
            }
            Event::MappingStart(anchor, tag) | Event::SequenceStart(anchor, tag) => {
                if at_key {
                    let (start, _) = self.w.bytes(span)?;
                    self.hidden = Some((1, Hidden::ComplexKey { start }));
                    return Ok(());
                }
                if let Some(tag) = opaque_tag(&tag) {
                    let (start, _) = self.w.bytes(span)?;
                    let anchor = (anchor > 0).then_some(anchor);
                    let args = Vec::new();
                    self.hidden = Some((
                        1,
                        Hidden::Tagged {
                            tag,
                            args,
                            anchor,
                            start,
                        },
                    ));
                    return Ok(());
                }
                let id = self.w.stack.last().map_or(0, Frame::id);
                let anchor = (anchor > 0).then_some(anchor);
                self.open.push(if is_map {
                    Open::Map {
                        id,
                        anchor,
                        entries: Vec::new(),
                        key: None,
                    }
                } else {
                    Open::Seq {
                        id,
                        anchor,
                        items: Vec::new(),
                    }
                });
            }
            // T29w (D565): a closed collection keeps no spare slots; the
            // tree lives as long as its file model.
            Event::MappingEnd => match self.open.pop() {
                Some(Open::Map {
                    id,
                    anchor,
                    mut entries,
                    ..
                }) => {
                    entries.shrink_to_fit();
                    self.attach(Tree::Map {
                        id,
                        anchor,
                        entries,
                    })?
                }
                _ => return Err(internal("unbalanced end")),
            },
            Event::SequenceEnd => match self.open.pop() {
                Some(Open::Seq {
                    id,
                    anchor,
                    mut items,
                }) => {
                    items.shrink_to_fit();
                    self.attach(Tree::Seq { id, anchor, items })?
                }
                _ => return Err(internal("unbalanced end")),
            },
            Event::Alias(_) if at_key => {
                let (s, _) = self.w.bytes(span)?;
                self.set_key(Key {
                    text: None,
                    span: s..s,
                })?;
            }
            Event::Alias(_) => {
                debug_assert_eq!(self.w.nodes.len(), before + 1);
                let Some(Node::Alias { id, span, .. }) = self.w.nodes.last() else {
                    return Err(internal("no alias node"));
                };
                let t = Tree::Alias {
                    anchor: *id,
                    span: span.clone(),
                };
                self.attach(t)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// One event inside a hidden subtree (scan emits nothing for it): the
    /// depth moves, the depth-1 scalars of a local-tagged node are its
    /// arguments, and the subtree closes at depth 0.
    fn hidden_event(&mut self, ev: Event<'_>, span: &Span) -> Result<(), ScanError> {
        let (depth, tagged) = match self.hidden.as_ref() {
            Some((d, h)) => (*d, matches!(h, Hidden::Tagged { .. })),
            None => return Ok(()),
        };
        match ev {
            Event::MappingStart(..) | Event::SequenceStart(..) => self.set_depth(depth + 1),
            Event::MappingEnd | Event::SequenceEnd => self.set_depth(depth.saturating_sub(1)),
            Event::Scalar(value, style, anchor, tag) if depth == 1 && tagged => {
                let arg = self.word(&value, style, anchor > 0 || tag.is_some(), span)?;
                if let Some((_, Hidden::Tagged { args, .. })) = self.hidden.as_mut() {
                    args.push(arg);
                }
            }
            _ => {}
        }
        match self.hidden.take_if(|(d, _)| *d == 0) {
            Some((
                _,
                Hidden::Tagged {
                    tag,
                    mut args,
                    anchor,
                    start,
                },
            )) => {
                args.shrink_to_fit();
                let (_, end) = self.w.bytes(span)?;
                self.attach(Tree::Tagged {
                    tag,
                    args,
                    span: start..end,
                    anchor,
                })
            }
            Some((_, Hidden::ComplexKey { start })) => self.set_key(Key {
                text: None,
                span: start..start,
            }),
            None => Ok(()),
        }
    }

    fn set_depth(&mut self, d: usize) {
        if let Some((depth, _)) = self.hidden.as_mut() {
            *depth = d;
        }
    }

    /// The span of a scalar token as scan reads it (an empty plain value
    /// is empty at its start).
    fn token(
        &self,
        value: &str,
        style: Style,
        props: bool,
        span: &Span,
    ) -> Result<Range<usize>, ScanError> {
        let (s, e) = self.w.bytes(span)?;
        if style == Style::Plain && value.is_empty() {
            return Ok(s..s);
        }
        token_span(self.w.src, s, e, style, props)
            .filter(|r| {
                self.w.text.is_char_boundary(r.start) && self.w.text.is_char_boundary(r.end)
            })
            .ok_or_else(|| internal("bad token span"))
    }

    /// A scalar key: its text, and its span as scan reads the token.
    fn key(
        &self,
        value: &str,
        style: ScalarStyle,
        props: bool,
        span: &Span,
    ) -> Result<Key, ScanError> {
        Ok(Key {
            text: Some(value.to_string()),
            span: self.token(value, style_of(style), props, span)?,
        })
    }

    /// A word of a local tag's arguments.
    fn word(
        &self,
        value: &str,
        style: ScalarStyle,
        props: bool,
        span: &Span,
    ) -> Result<Word, ScanError> {
        let style = style_of(style);
        Ok(Word {
            value: value.to_string(),
            span: self.token(value, style, props, span)?,
            style,
        })
    }

    fn set_key(&mut self, k: Key) -> Result<(), ScanError> {
        match self.open.last_mut() {
            Some(Open::Map { key, .. }) => {
                *key = Some(k);
                Ok(())
            }
            _ => Err(internal("key outside a map")),
        }
    }

    /// Places a finished node: the document's root, or the next entry or
    /// item of the open collection.
    fn attach(&mut self, t: Tree) -> Result<(), ScanError> {
        match self.open.last_mut() {
            None => {
                let d = self
                    .docs
                    .last_mut()
                    .ok_or_else(|| internal("no document"))?;
                d.root = Some(t);
                Ok(())
            }
            Some(Open::Map { entries, key, .. }) => {
                let key = key.take().ok_or_else(|| internal("value without key"))?;
                entries.push(Entry { key, value: t });
                Ok(())
            }
            Some(Open::Seq { items, .. }) => {
                items.push(t);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs(t: &str) -> Vec<Doc> {
        tree(t).unwrap()
    }

    fn root(t: &str) -> Tree {
        docs(t).remove(0).root.unwrap()
    }

    fn scalars_of(ds: &[Doc]) -> Vec<ScalarRef> {
        ds.iter()
            .filter_map(|d| d.root.as_ref())
            .flat_map(|t| t.scalars())
            .cloned()
            .collect()
    }

    fn scan_scalars(t: &str) -> Vec<ScalarRef> {
        scan(t, ScanOpts::default())
            .unwrap()
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some(s),
                _ => None,
            })
            .collect()
    }

    /// D639: `scan_breaks` and the tree keep the same tokens, whole: keys, and
    /// what is below a local tag or a complex key; no value, and none on one
    /// line.
    #[test]
    fn breaks_are_the_tokens_that_are_no_value() {
        let t = "? \"k\n  1\"\n: \"v\n  1\"\none: !foo [\"t\n  2\", {a: 'u\n  3'}]\n\
                 ---\n? [w\n  4]\n: &x !!str \"v\n  2\"\n? !bar \"y\n  5\"\n: !foo\n---\n1\n";
        let (nodes, breaks) = scan_breaks(t).unwrap();
        assert_eq!(nodes, scan(t, ScanOpts::default()).unwrap());
        let texts: Vec<&str> = breaks.iter().map(|r| &t[r.clone()]).collect();
        let want = [
            "\"k\n  1\"",
            "\"t\n  2\"",
            "'u\n  3'",
            "w\n  4",
            "\"y\n  5\"",
        ];
        assert_eq!(texts, want);
        let of_docs: Vec<_> = docs(t).into_iter().map(|d| d.breaks).collect();
        assert_eq!(of_docs.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2, 0]);
        assert_eq!(of_docs.concat(), breaks);
    }

    /// V1e1a.T46b (D567): `tree_within` takes a file's path bytes from a
    /// shared budget; a file past what is left is `PATHS_TOO_LARGE` and
    /// takes nothing; `tree` has the whole budget per call.
    #[test]
    fn tree_within_shares_one_budget() {
        let text = "a:\n  b: [1, 2]\n  c: x\n";
        let mut left = MAX_PATH_BYTES;
        tree_within(text, &mut left).unwrap();
        let one = MAX_PATH_BYTES - left;
        assert!(one > 0);
        let mut left = 2 * one;
        assert_eq!(tree_within(text, &mut left), tree(text));
        tree_within(text, &mut left).unwrap();
        assert_eq!(left, 0);
        let mut left = one - 1;
        let err = tree_within(text, &mut left).unwrap_err();
        assert_eq!((err.msg.as_str(), left), (PATHS_TOO_LARGE, one - 1));
    }

    /// `deep` (1000 values 8 levels down), then `tabs` tab separators: each
    /// one is a failed walk over `deep` and a retry (review H1).
    fn tab_retries(tabs: usize, tail: &str) -> (String, usize) {
        let deep = format!(
            "v: {}{}1{}\n",
            "[".repeat(8),
            "1,".repeat(999),
            "]".repeat(8)
        );
        let mut left = MAX_PATH_BYTES;
        tree_within(&deep, &mut left).unwrap();
        let one = MAX_PATH_BYTES - left;
        let lines: String = (0..tabs).map(|i| format!("k{i}:\tx\n")).collect();
        (format!("{deep}{lines}{tail}"), one)
    }

    /// V1e1a.T46i (D574): the walks the tab retries repeat are paid from the
    /// shared budget and bounded by it in total: 40 retries over a file
    /// whose walk takes a tenth of what is left use it all up.
    #[test]
    fn tree_within_tab_retries_draw_on_the_budget() {
        let (text, one) = tab_retries(40, "");
        let mut left = MAX_PATH_BYTES;
        tree_within(&text, &mut left).unwrap();
        assert!(MAX_PATH_BYTES - left >= 40 * one, "retries paid");
        let mut left = 10 * one;
        let err = tree_within(&text, &mut left).unwrap_err();
        assert_eq!(err.msg, PATHS_TOO_LARGE);
        assert!(left < one, "retries took what was left: {left}");
    }

    /// V1e1a.T46i (D574): a file the retries do not make valid pays its
    /// failed walks too.
    #[test]
    fn tree_within_invalid_file_pays_its_walks() {
        let (text, one) = tab_retries(40, "]\n");
        let mut left = MAX_PATH_BYTES;
        let err = tree_within(&text, &mut left).unwrap_err();
        assert!(err.msg.starts_with("invalid YAML"), "{}", err.msg);
        assert!(MAX_PATH_BYTES - left >= 41 * one, "walks paid");
    }

    /// A 1 MiB quoted scalar, then `tabs` lines with a tab after the colon:
    /// each tab makes one failed walk that parses the scalar again.
    fn slow_tab_file(tabs: usize) -> String {
        let lines: String = (0..tabs).map(|i| format!("k{i}:\tx\n")).collect();
        format!("v: \"{}\"\n{lines}", "a".repeat(1 << 20))
    }

    /// V1e1c.T8 (D498): a failed walk takes the text it parsed from the
    /// shared budget, not only the path bytes it built (a scalar holds none).
    #[test]
    fn tree_within_failed_walk_charges_parsed_text() {
        for tabs in [1, 3] {
            let mut left = MAX_PATH_BYTES;
            tree_within(&slow_tab_file(tabs), &mut left).unwrap();
            let spent = MAX_PATH_BYTES - left;
            assert!(spent >= tabs << 20, "{tabs} walks paid {spent} bytes");
        }
    }

    /// V1e1c.T8 (D498, T46i F1): the retries of many files draw from one
    /// `left`: the bytes they re-parse in all stay within it plus the
    /// files' own text, so 150 files do not each parse their text over and
    /// over.
    #[test]
    fn tree_within_retries_shared_across_files() {
        let (initial, tabs) = (64 << 20, 3);
        let text = slow_tab_file(tabs);
        let (mut left, mut reparsed, mut own, mut ended) = (initial, 0, 0, false);
        for _ in 0..150 {
            match tree_within(&text, &mut left) {
                Ok(_) => {
                    reparsed += tabs << 20;
                    own += text.len();
                }
                Err(e) => {
                    assert_eq!(e.msg, PATHS_TOO_LARGE);
                    ended = true;
                    break;
                }
            }
        }
        assert!(ended, "the shared budget ended the run");
        assert!(reparsed <= initial + own, "{reparsed} re-parsed bytes");
    }

    /// V1e1c.T8 (plan review M4): the charge never exceeds what is left: a
    /// failed walk at byte 1 000 with 500 bytes left empties it (no
    /// underflow: debug panics, release wraps), and every later file is too
    /// large.
    #[test]
    fn tree_within_charge_clamped_to_left() {
        let text = format!("{}\nk:\tx\n", "#".repeat(1000));
        let mut left = 500;
        let err = tree_within(&text, &mut left).unwrap_err();
        assert_eq!(err.msg, PATHS_TOO_LARGE);
        assert_eq!(left, 0);
        let err = tree_within("a: 1\n", &mut left).unwrap_err();
        assert_eq!(err.msg, PATHS_TOO_LARGE);
        assert_eq!(left, 0);
    }

    /// V1e1a.T29w (D565): a closed collection holds its nodes and no spare
    /// slots (a followed file keeps its tree for the whole pass).
    #[test]
    fn closed_collections_hold_no_spare_capacity() {
        fn tight(t: &Tree) {
            match t {
                Tree::Map { entries, .. } => {
                    assert_eq!(entries.capacity(), entries.len());
                    entries.iter().for_each(|e| tight(&e.value));
                }
                Tree::Seq { items, .. } => {
                    assert_eq!(items.capacity(), items.len());
                    items.iter().for_each(tight);
                }
                Tree::Tagged { args, .. } => assert_eq!(args.capacity(), args.len()),
                Tree::Scalar(_) | Tree::Alias { .. } => {}
            }
        }
        let text = "j:\n  stage: test\n  image: x\n  script:\n    - a\n  v: !reference [a, b, c]\n  f: {a: 1, b: [x, y, z]}\n";
        tight(&root(text));
    }

    #[test]
    fn tree_maps_keys_in_order() {
        let Tree::Map { entries, .. } = root("a: 1\nb: {c: x}\n") else {
            panic!("root is not a map")
        };
        assert_eq!(
            entries[0].key,
            Key {
                text: Some("a".into()),
                span: 0..1
            }
        );
        assert_eq!(
            entries[1].key,
            Key {
                text: Some("b".into()),
                span: 5..6
            }
        );
        let Tree::Map { entries: inner, .. } = &entries[1].value else {
            panic!("b is not a map")
        };
        assert_eq!(inner[0].key.text.as_deref(), Some("c"));
        assert!(matches!(&inner[0].value, Tree::Scalar(s) if s.value == "x"));
    }

    #[test]
    fn tree_value_scalars_are_scans() {
        for t in [
            "a: 1\nb: 2\n",
            "{a: 1, b: {c: d}}\n",
            "\"q\": 'x'\n'r': \"y\"\n",
            "a: 1\r\nb: 2\r\n",
            "b:\n  - x\n  - y\n",
            "b: [x, y]\n",
        ] {
            assert_eq!(scalars_of(&docs(t)), scan_scalars(t), "{t:?}");
        }
    }

    #[test]
    fn tree_documents() {
        let ds = docs("a: 1\n---\nb: 2\n");
        assert_eq!(ds.iter().map(|d| d.index).collect::<Vec<_>>(), [0, 1]);
        assert!(ds.iter().all(|d| d.root.is_some()));
    }

    #[test]
    fn tree_quoted_key_span() {
        let Tree::Map { entries, .. } = root("\"k\": v\n") else {
            panic!("root is not a map")
        };
        assert_eq!(
            entries[0].key,
            Key {
                text: Some("k".into()),
                span: 0..3
            }
        );
    }

    #[test]
    fn tree_sequences() {
        let Tree::Map { entries, .. } = root("b: [x, y]\nc:\n  - z\n  - [w]\n") else {
            panic!("root is not a map")
        };
        let Tree::Seq {
            id: b_id, items: b, ..
        } = &entries[0].value
        else {
            panic!("b is not a seq")
        };
        assert_eq!(b.len(), 2);
        let Tree::Scalar(x) = &b[0] else {
            panic!("x is not a scalar")
        };
        assert_eq!(x.parent, *b_id);
        let Tree::Seq { items: c, .. } = &entries[1].value else {
            panic!("c is not a seq")
        };
        assert!(matches!(&c[0], Tree::Scalar(z) if z.value == "z"));
        let Tree::Seq { items: w, .. } = &c[1] else {
            panic!("[w] is not a seq")
        };
        assert!(matches!(&w[0], Tree::Scalar(s) if s.value == "w"));
    }

    #[test]
    fn tree_tagged_collection_is_skipped() {
        let t = "x: !reference [.a, [b]]\ny: v\n";
        let Tree::Map { entries, .. } = root(t) else {
            panic!("root is not a map")
        };
        let arg = Word {
            value: ".a".into(),
            span: 15..17,
            style: Style::Plain,
        };
        assert_eq!(
            entries[0].value,
            Tree::Tagged {
                tag: "!reference".into(),
                args: vec![arg],
                span: 3..23,
                anchor: None,
            }
        );
        assert!(matches!(&entries[1].value, Tree::Scalar(s) if s.value == "v"));
        assert_eq!(scalars_of(&docs(t)), scan_scalars(t));
    }

    #[test]
    fn tree_collection_anchor_and_alias() {
        let t = "base: &b {x: 1}\njob: *b\n";
        let ds = docs(t);
        let Tree::Map { entries, .. } = ds[0].root.clone().unwrap() else {
            panic!("root is not a map")
        };
        let Tree::Map { anchor, .. } = &entries[0].value else {
            panic!("base is not a map")
        };
        let i = anchor.expect("anchor id");
        assert_eq!(
            entries[1].value,
            Tree::Alias {
                anchor: i,
                span: 21..23
            }
        );
        assert_eq!(ds[0].root.as_ref().unwrap().aliases(), vec![(i, 21..23)]);
    }

    #[test]
    fn tree_merge_keys_kept() {
        let t = "base: &a {x: 1}\nother: &b {y: 2}\nm1:\n  <<: *a\nm2:\n  <<: [*a, *b]\n";
        let Tree::Map { entries, .. } = root(t) else {
            panic!("root is not a map")
        };
        let Tree::Map { entries: m1, .. } = &entries[2].value else {
            panic!("m1 is not a map")
        };
        assert!(m1[0].is_merge());
        assert!(matches!(m1[0].value, Tree::Alias { .. }));
        let Tree::Map { entries: m2, .. } = &entries[3].value else {
            panic!("m2 is not a map")
        };
        assert!(m2[0].is_merge());
        let Tree::Seq { items, .. } = &m2[0].value else {
            panic!("merge list is not a seq")
        };
        assert!(items.iter().all(|t| matches!(t, Tree::Alias { .. })));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn tree_scalar_anchor_matches_alias() {
        let t = "a: &x v\nb: *x\n";
        let Tree::Map { entries, .. } = root(t) else {
            panic!("root is not a map")
        };
        let Tree::Scalar(v) = &entries[0].value else {
            panic!("a is not a scalar")
        };
        let Tree::Alias { anchor, .. } = entries[1].value else {
            panic!("b is not an alias")
        };
        assert_eq!(v.anchor, Some(anchor));
    }

    #[test]
    fn tree_alias_content_keeps_anchor_sites() {
        let t = "base: &b {x: 1}\njob: *b\n";
        assert_eq!(scalars_of(&docs(t)), scan_scalars(t));
    }

    #[test]
    fn tree_reference_args() {
        let Tree::Map { entries, .. } = root("s: !reference [.setup, script]\n") else {
            panic!("root is not a map")
        };
        let word = |value: &str, span| Word {
            value: value.into(),
            span,
            style: Style::Plain,
        };
        assert_eq!(
            entries[0].value,
            Tree::Tagged {
                tag: "!reference".into(),
                args: vec![word(".setup", 15..21), word("script", 23..29)],
                span: 3..30,
                anchor: None,
            }
        );
    }

    #[test]
    fn tree_tagged_scalar() {
        let Tree::Map { entries, .. } = root("x: !custom v\n") else {
            panic!("root is not a map")
        };
        let arg = Word {
            value: "v".into(),
            span: 11..12,
            style: Style::Plain,
        };
        assert_eq!(
            entries[0].value,
            Tree::Tagged {
                tag: "!custom".into(),
                args: vec![arg],
                span: 3..12,
                anchor: None,
            }
        );
    }

    #[test]
    fn tree_core_tag_transparent() {
        let Tree::Map { entries, .. } = root("x: !!str 1\n") else {
            panic!("root is not a map")
        };
        assert!(matches!(&entries[0].value, Tree::Scalar(s) if s.value == "1"));
    }

    #[test]
    fn tree_complex_key() {
        let t = "? [a]\n: v\n";
        let Tree::Map { entries, .. } = root(t) else {
            panic!("root is not a map")
        };
        assert_eq!(entries[0].key.text, None);
        assert_eq!(entries[0].value, Tree::Scalar(scan_scalars(t).remove(0)));
    }

    #[test]
    fn tree_hidden_subtrees_keep_alignment() {
        let t = "? [a, b]\n: v\nx: !reference [.a]\ny: w\n";
        assert_eq!(scalars_of(&docs(t)), scan_scalars(t));
    }

    #[test]
    fn tree_errors_match_scan() {
        for t in ["a: [\n", "a: 1\rb: 2\n", "a:\n\tb: 1\n", "", "k:\tv\n"] {
            let (tr, sc) = (tree(t), scan(t, ScanOpts::default()));
            assert_eq!(tr.is_ok(), sc.is_ok(), "{t:?}");
            assert_eq!(tr.err(), sc.err(), "{t:?}");
        }
        assert!(tree("").unwrap().len() <= 1);
    }

    #[test]
    fn tree_tab_after_colon_retried() {
        let t = "k:\tv\n";
        let Tree::Map { entries, .. } = root(t) else {
            panic!("root is not a map")
        };
        let Tree::Scalar(s) = &entries[0].value else {
            panic!("value is not a scalar")
        };
        assert_eq!(*s, scan_scalars(t)[0]);
    }

    #[test]
    fn tree_empty_value() {
        let t = "k:\n";
        let ds = docs(t);
        let Tree::Map { entries, .. } = ds[0].root.clone().unwrap() else {
            panic!("root is not a map")
        };
        let Tree::Scalar(s) = &entries[0].value else {
            panic!("value is not a scalar")
        };
        assert!(s.span.is_empty());
        assert_eq!(*s, scan_scalars(t)[0]);
    }

    /// L3: a tagged node keeps its anchor, so `*a` names it, and its span
    /// starts at its first property.
    #[test]
    fn tree_anchored_tagged_node_is_the_alias_target() {
        let t = "x: &a !reference [.a]\ny: *a\nz: &s !custom v\nw: *s\n";
        let ds = docs(t);
        let Tree::Map { entries, .. } = ds[0].root.clone().unwrap() else {
            panic!("root is not a map")
        };
        let Tree::Tagged { span, anchor, .. } = &entries[0].value else {
            panic!("x is not tagged")
        };
        assert_eq!(&t[span.clone()], "&a !reference [.a]");
        let a = anchor.expect("anchor of x");
        let Tree::Alias { anchor: named, .. } = entries[1].value else {
            panic!("y is not an alias")
        };
        assert_eq!(named, a);
        assert_eq!(ds[0].anchored(named), Some(&entries[0].value));
        let Tree::Tagged { span, anchor, .. } = &entries[2].value else {
            panic!("z is not tagged")
        };
        assert_eq!(&t[span.clone()], "&s !custom v");
        let Tree::Alias {
            anchor: s_named, ..
        } = entries[3].value
        else {
            panic!("w is not an alias")
        };
        assert_eq!(*anchor, Some(s_named));
        assert_eq!(ds[0].anchored(s_named), Some(&entries[2].value));
    }

    /// L3: a Tree names the anchor of a collection or scalar too, and an
    /// unknown anchor finds nothing.
    #[test]
    fn tree_anchored_finds_each_kind() {
        let t = "a: &m {x: 1}\nb: &q v\nc: *m\nd: *q\n";
        let ds = docs(t);
        let Tree::Map { entries, .. } = ds[0].root.clone().unwrap() else {
            panic!("root is not a map")
        };
        let Tree::Alias { anchor: m, .. } = entries[2].value else {
            panic!("c is not an alias")
        };
        let Tree::Alias { anchor: q, .. } = entries[3].value else {
            panic!("d is not an alias")
        };
        assert_eq!(ds[0].anchored(m), Some(&entries[0].value));
        assert!(matches!(ds[0].anchored(q), Some(Tree::Scalar(s)) if s.value == "v"));
        assert_eq!(ds[0].anchored(usize::MAX), None);
    }

    /// T29b (checkpoint H2, D545): nesting deeper than [`MAX_DEPTH`] is a
    /// parse error (scan's walker, which the builder drives) naming the line
    /// of the first collection past the cap, value-free; the cap parses. Block and flow alike, run on a
    /// 2 MiB thread (a tokio worker's stack): `"- " * 20000` overflowed it.
    #[test]
    fn tree_nesting_capped() {
        let deep = |n: usize| format!("{}glpat-secret", "- ".repeat(n));
        let at_cap = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                let ok = tree(&deep(MAX_DEPTH)).map(drop);
                let over = tree(&deep(20_000)).map(drop);
                let mut lines = String::from("a:\n");
                for i in 1..=MAX_DEPTH {
                    lines += &format!("{}-\n", "  ".repeat(i));
                }
                lines += &format!("{}x\n", "  ".repeat(MAX_DEPTH + 1));
                let multi = tree(&lines).map(drop);
                let flow = tree(&format!("{}1{}", "[".repeat(300), "]".repeat(300))).map(drop);
                (ok, over, multi, flow)
            })
            .unwrap()
            .join()
            .unwrap();
        let (ok, over, multi, flow) = at_cap;
        assert_eq!(ok, Ok(()));
        let want = |line| ScanError {
            line: Some(line),
            msg: format!("invalid YAML: nesting deeper than {MAX_DEPTH} levels"),
        };
        assert_eq!(over, Err(want(1)));
        // `a:` is level 1, the sequence on line k is level k: 257 on line 257.
        assert_eq!(multi, Err(want(MAX_DEPTH + 1)));
        assert!(flow.is_err(), "{flow:?}");
    }
}

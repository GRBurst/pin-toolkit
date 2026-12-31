//! Span-preserving YAML scan (spec §6.9; feature `yaml`).
//!
//! [`scan`] walks the events of `saphyr-parser` and returns every value node
//! with its path from the document root and its BYTE range in the original
//! text. The parser never writes: consumers match paths and edit by
//! splicing bytes (`edit`), so everything outside a reference stays as
//! written.
//!
//! Offsets: the parser counts CHARACTERS (a BOM is char 0), so one
//! char→byte table per file converts them; `Marker::col()` is never used.
//! A file that does not parse is a [`ScanError`] (sticky upstream: no
//! partial result, no fallback — D32).

use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use saphyr_parser::{Event, Parser, ScalarStyle, Span, Tag};

use crate::plugin::ScanError;
use crate::text::LineIndex;

mod tree;
pub use tree::{Doc, Entry, Key, Tree, Word, tree, tree_within};

/// The deepest collection nesting a file may hold (D545): every walker of
/// a [`Tree`] recurses per level and every [`Node`] holds its path, so
/// deeper text is a parse error, in scan and in the tree alike.
pub const MAX_DEPTH: usize = 256;

/// The bytes the paths of one walk's nodes may hold (D558): each [`Node`]
/// holds its path from the root, `size_of::<PathSeg>()` per step plus the
/// bytes of its keys, so a file costs depth × values. 4 × the largest
/// realistic shape (100 000 values at depth 20: 62 MB); 1 MiB of text at
/// depth 100 is refused after about 110 000 values. Past it the file is a
/// [`ScanError`] with [`PATHS_TOO_LARGE`]. D567: also a project's budget,
/// shared by its run files and the followed files ([`tree_within`]).
pub const MAX_PATH_BYTES: usize = 256 << 20;

/// The text of a file past [`MAX_PATH_BYTES`]: names no value.
pub const PATHS_TOO_LARGE: &str = "too large: the key paths of its values exceed 256 MiB";

/// One step of a path from the document root.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathSeg {
    /// A mapping key (scalar keys only).
    Key(String),
    /// A sequence index.
    Index(usize),
    /// A non-scalar or alias key; its subtree is not scanned.
    Complex,
}

/// How a scalar is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    Single,
    Double,
    /// `|` or `>`.
    Block,
}

/// A scalar value node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalarRef {
    /// Value path from the document root; keys are not nodes.
    pub path: Vec<PathSeg>,
    /// 0-based document index.
    pub doc: usize,
    /// 0-based line of `span.start`.
    pub line: usize,
    /// BYTE range of the token including quotes.
    ///
    /// An implicit null (`key:` or flow `{k}` without a value) is an empty
    /// `Plain` scalar with `value == ""` and an EMPTY span `s..s` (a plain
    /// token is never empty, and the parser's span for it is the NEXT
    /// token): block → at the key's `:` (key line); flow → start of the
    /// next token (`}` / `,`); with properties → start of the properties.
    pub span: Range<usize>,
    pub style: Style,
    /// The decoded value (from the masked text when masking).
    pub value: String,
    /// The anchor id when this scalar defines one.
    pub anchor: Option<usize>,
    /// Id of the enclosing collection (ids from 1, in event order); 0 when
    /// the document is this scalar. Groups mapping siblings.
    pub parent: usize,
    /// The enclosing collection is a flow collection (or nested in one).
    pub in_flow: bool,
    /// A non-empty span overlaps a masked `{{…}}`, or (plain) touches one
    /// across blanks: the value is a fragment of a template, never a
    /// complete reference. Also a block `key:` null followed (across
    /// blanks) by a masked range: `key: {{ .x }}` has no value of its own.
    pub templated: bool,
    /// Block implicit null (`key:` without a value): the byte after the key's
    /// `:` — the only place a value may be inserted (never splice at
    /// `span`). `None` for every other scalar.
    pub insert_at: Option<usize>,
    /// The anchor id of the direct parent collection (`a: &m {b: 1}`: of
    /// `b`; the id an alias `*m` carries), `None` without an anchor on it
    /// (ancestors above the parent are not asked).
    pub parent_anchor: Option<usize>,
}

/// A value node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Scalar(ScalarRef),
    /// `*name`; never a target.
    Alias {
        path: Vec<PathSeg>,
        id: usize,
        span: Range<usize>,
        parent: usize,
    },
    /// A node with a non-core tag (`!reference`); its subtree is not
    /// emitted.
    Tagged {
        path: Vec<PathSeg>,
        tag: String,
        parent: usize,
    },
}

/// Options of [`scan`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanOpts {
    /// Blank every `{{…}}` before parsing (Go-templated files).
    pub mask_templates: bool,
}

/// A collection being walked.
enum Frame {
    Map {
        id: usize,
        flow: bool,
        /// The anchor id of this mapping (an alias `*name` carries it).
        anchor: Option<usize>,
        key: Option<PathSeg>,
        want_key: bool,
    },
    Seq {
        id: usize,
        flow: bool,
        anchor: Option<usize>,
        idx: usize,
    },
}

impl Frame {
    fn id(&self) -> usize {
        match self {
            Frame::Map { id, .. } | Frame::Seq { id, .. } => *id,
        }
    }

    fn flow(&self) -> bool {
        match self {
            Frame::Map { flow, .. } | Frame::Seq { flow, .. } => *flow,
        }
    }

    fn anchor(&self) -> Option<usize> {
        match self {
            Frame::Map { anchor, .. } | Frame::Seq { anchor, .. } => *anchor,
        }
    }
}

fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// Skip spaces, tabs, line breaks and `#` comments from `s`, never past `e`.
fn skip_blanks(src: &[u8], mut s: usize, e: usize) -> usize {
    while s < e {
        match src.get(s) {
            Some(b' ' | b'\t' | b'\r' | b'\n') => s += 1,
            Some(b'#') => {
                while s < e && src.get(s) != Some(&b'\n') {
                    s += 1;
                }
            }
            _ => break,
        }
    }
    s
}

/// Skip node properties (`&anchor`, `!tag`) and what follows them (blanks,
/// breaks, comments) from `s`, never past `e` (the parser's span starts at
/// the properties).
fn skip_props(src: &[u8], mut s: usize, e: usize) -> usize {
    while s < e && matches!(src.get(s), Some(b'&' | b'!')) {
        while s < e && src.get(s).is_some_and(|b| !is_blank(*b)) {
            s += 1;
        }
        s = skip_blanks(src, s, e);
    }
    s
}

/// The exact token bytes of a scalar whose parser span is `s..e`.
///
/// The parser's span starts at the properties, and a quoted scalar's runs
/// past the closing quote over blanks and a comment, so both are re-derived
/// from the text. `has_props`: the event carries an anchor or a tag; only
/// then is anything skipped (block content may itself start with `!`/`&`).
/// Every scan stops at `e`; `None` = no such token (internal error).
fn token_span(
    src: &[u8],
    s: usize,
    e: usize,
    style: Style,
    has_props: bool,
) -> Option<Range<usize>> {
    let mut s = s;
    if has_props {
        s = skip_props(src, s, e);
    }
    match style {
        Style::Block => {
            if has_props {
                // header line (indicator, chomping, comment, break), then
                // the indentation and blank lines before the content
                while s < e && src.get(s) != Some(&b'\n') {
                    s += 1;
                }
                s = (s + 1).min(e);
                while s < e && src.get(s).is_some_and(|b| is_blank(*b)) {
                    s += 1;
                }
            }
            let content = src.get(s..e)?;
            let len = content
                .iter()
                .rposition(|b| !is_blank(*b))
                .map_or(0, |i| i + 1);
            Some(s..s + len)
        }
        Style::Single => {
            let mut i = s + 1;
            while i < e {
                if src.get(i) == Some(&b'\'') {
                    if src.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    return Some(s..i + 1);
                }
                i += 1;
            }
            None
        }
        Style::Double => {
            let mut i = s + 1;
            while i < e {
                match src.get(i) {
                    Some(b'\\') => i += 2,
                    Some(b'"') => return Some(s..i + 1),
                    _ => i += 1,
                }
            }
            None
        }
        Style::Plain => Some(s..e),
    }
}

/// The tag as written when it is not a YAML core-schema tag (`!reference`,
/// `!custom`); core tags (`!!str`, `!!seq`) are transparent.
fn opaque_tag(tag: &Option<Cow<'_, Tag>>) -> Option<String> {
    tag.as_ref()
        .filter(|t| !t.is_yaml_core_schema())
        .map(|t| t.to_string())
}

/// Byte index of the `#` that starts a YAML comment on `line`, if any: a `#`
/// at the line start or after a blank, outside `'…'` and `"…"` (a quote
/// opens only at the line start or after one of ` \t:[{,-`; `''` and `\x`
/// escapes). Approximate by design (D141): a quoted scalar spanning lines is
/// not tracked, and a `#` after a blank inside an unquoted template counts.
fn comment_start(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let after_blank = i == 0 || matches!(b[i - 1], b' ' | b'\t');
        match quote {
            Some(b'\'') if c == b'\'' && b.get(i + 1) == Some(&b'\'') => i += 1,
            Some(b'"') if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'#' && after_blank => return Some(i),
            None if matches!(c, b'\'' | b'"')
                && (after_blank || matches!(b[i - 1], b':' | b'[' | b'{' | b',' | b'-')) =>
            {
                quote = Some(c);
            }
            None => {}
        }
        i += 1;
    }
    None
}

/// The line holding a `{{` candidate: its byte range (the end at the `\n` or
/// the text end) and where its comment starts, computed once per line.
struct CommentLine {
    start: usize,
    end: usize,
    comment: Option<usize>,
}

impl CommentLine {
    fn of(text: &str, at: usize) -> Self {
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let comment = comment_start(&text[start..end]).map(|c| start + c);
        Self {
            start,
            end,
            comment,
        }
    }
}

/// Blank every `{{…}}` (non-greedy, may span lines; an unclosed `{{` is
/// left alone) so Go-templated files parse: byte offsets and line numbers
/// stay exact because every byte becomes a space except `\n` and `\r`. Also
/// returns the masked ranges. A `{{` inside a comment opens no mask (the
/// rest of its line is comment: the search resumes at the line end, so the
/// scan stays linear).
fn mask_templates(text: &str) -> (String, Vec<Range<usize>>) {
    let mut ranges = Vec::new();
    let mut from = 0;
    let mut line: Option<CommentLine> = None;
    while let Some(open) = text[from..].find("{{").map(|i| from + i) {
        let l = match line.take().filter(|l| (l.start..l.end).contains(&open)) {
            Some(l) => l,
            None => CommentLine::of(text, open),
        };
        let (end, in_comment) = (l.end, l.comment.is_some_and(|c| c < open));
        line = Some(l);
        if in_comment {
            from = end;
            continue;
        }
        let Some(close) = text[open + 2..].find("}}").map(|i| open + 2 + i) else {
            break;
        };
        ranges.push(open..close + 2);
        from = close + 2;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in &ranges {
        out.push_str(&text[last..r.start]);
        for c in text[r.clone()].chars() {
            if matches!(c, '\n' | '\r') {
                out.push(c);
            } else {
                out.extend(std::iter::repeat_n(' ', c.len_utf8()));
            }
        }
        last = r.end;
    }
    out.push_str(&text[last..]);
    (out, ranges)
}

/// What one pass over a text finds.
#[derive(Debug)]
struct Walked {
    nodes: Vec<Node>,
    /// See `Walker::breaks`.
    breaks: Vec<Range<usize>>,
    flows: Vec<Range<usize>>,
}

struct Walker<'a> {
    /// The original text: its char boundaries bound every span.
    text: &'a str,
    /// The text the parser saw (same bytes unless masked).
    src: &'a [u8],
    /// Parser char index → byte offset in `src`.
    c2b: &'a [usize],
    lines: &'a LineIndex,
    /// Masked `{{…}}` byte ranges (empty unless masking).
    mask: &'a [Range<usize>],
    stack: Vec<Frame>,
    next_id: usize,
    docs_seen: usize,
    /// Inside a subtree that emits nothing: `(open collections, the subtree
    /// was a mapping key)`.
    skip: Option<(usize, bool)>,
    nodes: Vec<Node>,
    /// See [`flow_spans`].
    flows: Vec<Range<usize>>,
    /// The open outermost flow collection: its start and `depth` before it.
    flow: Option<(usize, usize)>,
    /// The scalar tokens holding a line break that are no node: keys, and all
    /// below a local tag or a complex key (D639).
    breaks: Vec<Range<usize>>,
    /// Open collections, skipped ones included: at most [`MAX_DEPTH`].
    depth: usize,
    /// The bytes the paths of `nodes` hold: at most `path_max`.
    path_bytes: usize,
    /// [`MAX_PATH_BYTES`], or what a shared budget has left (D567).
    path_max: usize,
}

impl Walker<'_> {
    /// The byte range of a parser span, or an internal error.
    fn bytes(&self, span: &Span) -> Result<(usize, usize), ScanError> {
        let s = self.c2b.get(span.start.index()).copied();
        let e = self.c2b.get(span.end.index()).copied();
        match (s, e) {
            (Some(s), Some(e))
                if s <= e && self.text.is_char_boundary(s) && self.text.is_char_boundary(e) =>
            {
                Ok((s, e))
            }
            _ => Err(ScanError {
                line: Some(span.start.line()),
                msg: format!("internal: bad span at byte {}", span.start.index()),
            }),
        }
    }

    /// A non-empty token overlaps a masked `{{…}}`. A plain scalar counts
    /// the blanks around it first: the masked bytes are blanks, so the
    /// parser ends the token where the template begins (`x-{{ .v }}`) and
    /// starts it where the template ends (`{{ .r }}/x`), but Go renders one
    /// scalar. Blanks stay on the line; a flow separator ends the scalar.
    ///
    /// A plain or block scalar also counts the masked lines before it and
    /// after it that YAML would continue it with (final review H1, M1):
    /// see [`Walker::continued`].
    fn templated(&self, range: &Range<usize>, style: Style) -> bool {
        if self.mask.is_empty() {
            return false;
        }
        if range.is_empty() {
            return self.masked_empty(range.start);
        }
        let blank = |i: usize| matches!(self.src.get(i), Some(b' ' | b'\t'));
        let (mut start, mut end) = (range.start, range.end);
        if style == Style::Plain {
            while start > 0 && blank(start - 1) {
                start -= 1;
            }
            while blank(end) {
                end += 1;
            }
        }
        if self.overlaps(start..end) {
            return true;
        }
        matches!(style, Style::Plain | Style::Block) && self.continued(range)
    }

    /// A masked range overlaps `r` (the ranges are sorted and disjoint).
    fn overlaps(&self, r: Range<usize>) -> bool {
        let i = self.mask.partition_point(|m| m.end <= r.start);
        self.mask.get(i).is_some_and(|m| m.start < r.end)
    }

    /// Only blanks and line breaks of `src` (masked bytes are blanks)
    /// separate the token `range` from a masked range: before it, up to its
    /// indicator; or after it, on its last line or starting a later line
    /// indented deeper than its indicator's line (YAML continues the token
    /// there; a template line at that indent or less is structure).
    fn continued(&self, range: &Range<usize>) -> bool {
        let before = self.src[..range.start]
            .iter()
            .rev()
            .take_while(|&&b| is_blank(b))
            .count();
        let lead = range.start - before;
        if self.overlaps(lead..range.start) {
            return true;
        }
        // the indicator's line; none for a root token (every line is deeper)
        let lead_indent = (lead > 0).then(|| self.indent_of(self.lines.line_of(lead - 1)));
        self.continued_after(range.end, lead_indent)
    }

    /// Only blanks and line breaks of `src` separate `end` from a masked
    /// range on the line of `end - 1`, or from one that starts a later line
    /// indented deeper than `lead_indent` (any line when `None`).
    fn continued_after(&self, end: usize, lead_indent: Option<usize>) -> bool {
        let after = self.src[end..].iter().take_while(|&&b| is_blank(b)).count();
        let i = self.mask.partition_point(|m| m.end <= end);
        let last_line = self.lines.line_of(end.saturating_sub(1));
        self.mask[i..]
            .iter()
            .take_while(|m| m.start < end + after)
            .any(|m| {
                let line = self.lines.line_of(m.start);
                line == last_line || lead_indent.is_none_or(|l| self.indent_of(line) > l)
            })
    }

    /// The blank-led indentation of line `line` of the original text.
    fn indent_of(&self, line: usize) -> usize {
        let start = self.lines.line_start(line).unwrap_or(0);
        indent(&self.text[start..])
    }

    /// An empty value at `s` (a block `key:`, the marker sits at the `:`) is
    /// templated when only blanks and line breaks separate the colon from a
    /// masked range on its line (`key: {{ .x }}`: the whole value is a
    /// template) or on a later line indented deeper than the key's line
    /// (`key:\n  {{ .x }}`, final review M1). A flow null never sits at a
    /// `:` (documented limit).
    fn masked_empty(&self, s: usize) -> bool {
        if self.in_flow() || self.text.as_bytes().get(s) != Some(&b':') {
            return false;
        }
        self.continued_after(s + 1, Some(self.indent_of(self.lines.line_of(s))))
    }

    fn at_key(&self) -> bool {
        matches!(self.stack.last(), Some(Frame::Map { want_key: true, .. }))
    }

    /// A value node is complete: the parent expects its next key / item.
    fn advance(&mut self) {
        match self.stack.last_mut() {
            Some(Frame::Map { want_key, .. }) => *want_key = true,
            Some(Frame::Seq { idx, .. }) => *idx += 1,
            None => {}
        }
    }

    /// The path of a node starting at `span`, counted against
    /// [`MAX_PATH_BYTES`] (D558) before it is built.
    fn path(&mut self, span: &Span) -> Result<Vec<PathSeg>, ScanError> {
        let keys: usize = (self.stack.iter())
            .map(|f| match f {
                Frame::Map {
                    key: Some(PathSeg::Key(k)),
                    ..
                } => k.len(),
                _ => 0,
            })
            .sum();
        let cost = self.stack.len() * std::mem::size_of::<PathSeg>() + keys;
        self.path_bytes = self.path_bytes.saturating_add(cost);
        if self.path_bytes > self.path_max {
            return Err(ScanError {
                line: Some(span.start.line()),
                msg: PATHS_TOO_LARGE.to_owned(),
            });
        }
        Ok((self.stack.iter())
            .map(|f| match f {
                Frame::Map { key, .. } => key.clone().unwrap_or(PathSeg::Complex),
                Frame::Seq { idx, .. } => PathSeg::Index(*idx),
            })
            .collect())
    }

    fn parent(&self) -> usize {
        self.stack.last().map_or(0, Frame::id)
    }

    fn in_flow(&self) -> bool {
        self.stack.last().is_some_and(Frame::flow)
    }

    /// A non-scalar or alias key: the next value belongs to a key no
    /// consumer matches.
    fn complex_key(&mut self) {
        if let Some(Frame::Map { key, want_key, .. }) = self.stack.last_mut() {
            *key = Some(PathSeg::Complex);
            *want_key = false;
        }
    }

    fn collection(
        &mut self,
        is_map: bool,
        anchor: usize,
        tag: &Option<Cow<'_, Tag>>,
        span: &Span,
    ) -> Result<(), ScanError> {
        if self.at_key() {
            self.complex_key();
            self.skip = Some((1, true));
            return Ok(());
        }
        if let Some(tag) = opaque_tag(tag) {
            let path = self.path(span)?;
            self.nodes.push(Node::Tagged {
                path,
                tag,
                parent: self.parent(),
            });
            self.skip = Some((1, false));
            return Ok(());
        }
        let (mut s, e) = self.bytes(span)?;
        if anchor > 0 || tag.is_some() {
            s = skip_props(self.src, s, e);
        }
        let flow = self.in_flow() || (s < e && matches!(self.src.get(s), Some(b'{' | b'[')));
        let id = self.next_id;
        self.next_id += 1;
        let anchor = (anchor > 0).then_some(anchor);
        self.stack.push(if is_map {
            Frame::Map {
                id,
                flow,
                anchor,
                key: None,
                want_key: true,
            }
        } else {
            Frame::Seq {
                id,
                flow,
                anchor,
                idx: 0,
            }
        });
        Ok(())
    }

    fn scalar(
        &mut self,
        value: Cow<'_, str>,
        style: ScalarStyle,
        anchor: usize,
        tag: &Option<Cow<'_, Tag>>,
        span: &Span,
    ) -> Result<(), ScanError> {
        if self.at_key() {
            self.no_node(&value, style, anchor > 0 || tag.is_some(), span);
            if let Some(Frame::Map { key, want_key, .. }) = self.stack.last_mut() {
                *key = Some(PathSeg::Key(value.into_owned()));
                *want_key = false;
            }
            return Ok(());
        }
        if let Some(tag) = opaque_tag(tag) {
            self.no_node(&value, style, true, span);
            let path = self.path(span)?;
            self.nodes.push(Node::Tagged {
                path,
                tag,
                parent: self.parent(),
            });
            self.advance();
            return Ok(());
        }
        let (s, e) = self.bytes(span)?;
        let style = style_of(style);
        let range = if style == Style::Plain && value.is_empty() {
            s..s
        } else {
            let has_props = anchor > 0 || tag.is_some();
            token_span(self.src, s, e, style, has_props)
                .filter(|r| {
                    self.text.is_char_boundary(r.start) && self.text.is_char_boundary(r.end)
                })
                .ok_or_else(|| ScanError {
                    line: Some(span.start.line()),
                    msg: format!("internal: bad span at byte {}", span.start.index()),
                })?
        };
        let templated = self.templated(&range, style);
        let insert_at = (range.is_empty()
            && value.is_empty()
            && !self.in_flow()
            && !templated
            && self.text.as_bytes().get(range.start) == Some(&b':'))
        .then_some(range.start + 1);
        let path = self.path(span)?;
        self.nodes.push(Node::Scalar(ScalarRef {
            path,
            doc: self.docs_seen.saturating_sub(1),
            line: self.lines.line_of(range.start),
            span: range,
            style,
            value: value.into_owned(),
            anchor: (anchor > 0).then_some(anchor),
            parent: self.parent(),
            in_flow: self.in_flow(),
            templated,
            insert_at,
            parent_anchor: self.stack.last().and_then(Frame::anchor),
        }));
        self.advance();
        Ok(())
    }

    /// Notes where the outermost flow collections start and end.
    fn note_flow(&mut self, ev: &Event<'_>, span: &Span) -> Result<(), ScanError> {
        match (ev, self.flow) {
            (Event::MappingStart(..) | Event::SequenceStart(..), None) => {
                let (s, e) = self.bytes(span)?;
                let s = skip_props(self.src, s, e);
                if s < e && matches!(self.src[s], b'{' | b'[') {
                    self.flow = Some((s, self.depth));
                }
            }
            (Event::MappingEnd | Event::SequenceEnd, Some((start, depth)))
                if self.depth == depth + 1 =>
            {
                // the span runs past the bracket over blanks and a comment,
                // and after a trailing comma a mapping ends at that comma
                let mut at = self.bytes(span)?.0;
                if self.src.get(at) == Some(&b',') {
                    at = skip_blanks(self.src, at + 1, self.src.len());
                }
                self.flows.push(start..at + 1);
                self.flow = None;
            }
            _ => {}
        }
        Ok(())
    }

    /// Keeps the token of a scalar that is no node when it spans lines
    /// (`breaks`); `props`: it has an anchor or a tag.
    fn no_node(&mut self, value: &str, style: ScalarStyle, props: bool, span: &Span) {
        let style = style_of(style);
        let Ok((s, e)) = self.bytes(span) else { return };
        // The parser's span of an empty plain scalar is the next token.
        if style == Style::Plain && value.is_empty() || !self.src[s..e].contains(&b'\n') {
            return;
        }
        let token = token_span(self.src, s, e, style, props).unwrap_or(s..e);
        if self.src[token.clone()].contains(&b'\n') {
            self.breaks.push(token);
        }
    }

    fn event(&mut self, ev: Event<'_>, span: &Span) -> Result<(), ScanError> {
        self.note_flow(&ev, span)?;
        match ev {
            Event::MappingStart(..) | Event::SequenceStart(..) if self.depth == MAX_DEPTH => {
                return Err(ScanError {
                    line: Some(span.start.line()),
                    msg: format!("invalid YAML: nesting deeper than {MAX_DEPTH} levels"),
                });
            }
            Event::MappingStart(..) | Event::SequenceStart(..) => self.depth += 1,
            Event::MappingEnd | Event::SequenceEnd => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        if let Some((depth, was_key)) = self.skip {
            match ev {
                Event::Scalar(value, style, anchor, tag) => {
                    self.no_node(&value, style, anchor > 0 || tag.is_some(), span);
                }
                Event::MappingStart(..) | Event::SequenceStart(..) => {
                    self.skip = Some((depth + 1, was_key));
                }
                Event::MappingEnd | Event::SequenceEnd if depth > 1 => {
                    self.skip = Some((depth - 1, was_key));
                }
                Event::MappingEnd | Event::SequenceEnd => {
                    self.skip = None;
                    if !was_key {
                        self.advance();
                    }
                }
                _ => {}
            }
            return Ok(());
        }
        match ev {
            Event::DocumentStart(_) => {
                self.docs_seen += 1;
                self.stack.clear();
            }
            Event::Scalar(value, style, anchor, tag) => {
                self.scalar(value, style, anchor, &tag, span)?;
            }
            Event::Alias(id) => {
                if self.at_key() {
                    self.complex_key();
                } else {
                    let (s, e) = self.bytes(span)?;
                    let path = self.path(span)?;
                    self.nodes.push(Node::Alias {
                        path,
                        id,
                        span: s..e,
                        parent: self.parent(),
                    });
                    self.advance();
                }
            }
            Event::MappingStart(anchor, tag) => self.collection(true, anchor, &tag, span)?,
            Event::SequenceStart(anchor, tag) => self.collection(false, anchor, &tag, span)?,
            Event::MappingEnd | Event::SequenceEnd => {
                self.stack.pop();
                self.advance();
            }
            _ => {}
        }
        Ok(())
    }
}

/// A plain scalar that Go's YAML reads as a decimal number.
pub fn is_number(plain: &str) -> bool {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?$").expect("constant")
    });
    NUMBER.is_match(plain)
}

/// Whether Helm, which turns such a number back into a text, gets the same
/// one (Go's `FormatInt` and `FormatFloat(f, 'g', -1, 32)`): `1.10` comes
/// back as `1.1`.
pub fn number_keeps_text(plain: &str) -> bool {
    if plain.bytes().all(|b| b.is_ascii_digit()) {
        return plain.parse::<u64>().is_ok_and(|n| n.to_string() == plain);
    }
    plain
        .parse::<f32>()
        .is_ok_and(|f| (1e-4..1e6).contains(&f) && f.to_string() == plain)
}

fn style_of(style: ScalarStyle) -> Style {
    match style {
        ScalarStyle::Plain => Style::Plain,
        ScalarStyle::SingleQuoted => Style::Single,
        ScalarStyle::DoubleQuoted => Style::Double,
        ScalarStyle::Literal | ScalarStyle::Folded => Style::Block,
    }
}

/// Whether the byte `at` lies strictly inside the token of a scalar or alias
/// in `nodes`: a line break there is part of a multi-line scalar (or of a
/// quoted one's escape), so nothing — a comment — may be inserted at it
/// (review M2). Keys and the subtrees of [`Node::Tagged`] are not nodes
/// and not covered ([`scan_breaks`] has them).
pub fn inside_token(nodes: &[Node], at: usize) -> bool {
    nodes.iter().any(|n| match n {
        Node::Scalar(ScalarRef { span, .. }) | Node::Alias { span, .. } => {
            span.start < at && at < span.end
        }
        Node::Tagged { .. } => false,
    })
}

/// The parser's message for a tab after `:` (and no space): YAML allows a
/// tab as separation there, saphyr does not (review H1).
const TAB_AFTER_COLON: &str = "':' must be followed by a valid YAML whitespace";

/// A failed parse: the error, when it is [`TAB_AFTER_COLON`] the parser's
/// char index of the error (just after the tab run), and the path bytes
/// the walk built before it (D574).
type Failure = (ScanError, Option<usize>, usize);

/// One pass over the events of `src` (the text the parser sees; same bytes
/// and chars as `text` except for masking and blanked tabs).
fn walk(
    text: &str,
    src: &str,
    c2b: &[usize],
    lines: &LineIndex,
    mask: &[Range<usize>],
    path_max: usize,
) -> Result<Walked, Failure> {
    let mut walker = Walker {
        text,
        src: src.as_bytes(),
        c2b,
        lines,
        mask,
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
        path_max,
    };
    let mut at = 0;
    for item in Parser::new_from_str(src) {
        let built = walker.path_bytes;
        let (ev, span) = item.map_err(|e| {
            parsed(&mut at, e.marker().index());
            let marker = (e.info() == TAB_AFTER_COLON).then(|| e.marker().index());
            let err = ScanError {
                line: Some(e.marker().line()),
                msg: format!("invalid YAML: {}", e.info()),
            };
            (err, marker, built)
        })?;
        parsed(&mut at, span.end.index());
        walker
            .event(ev, &span)
            .map_err(|e| (e, None, walker.path_bytes))?;
    }
    Ok(Walked {
        nodes: walker.nodes,
        breaks: walker.breaks,
        flows: walker.flows,
    })
}

#[cfg(any(test, feature = "test-support"))]
std::thread_local!(static PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// The characters the parser has got through on this thread since the last
/// call, over every parse, so that tests bound the work without a clock.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn take_parsed() -> usize {
    PARSED.take()
}

/// One parse moved from char `at` to `to` (counted in tests only).
fn parsed(at: &mut usize, to: usize) {
    let to = to.max(*at);
    #[cfg(any(test, feature = "test-support"))]
    PARSED.set(PARSED.get() + (to - *at));
    *at = to;
}

/// `src` with the tab run that ends at char `marker` blanked (tab → space:
/// same length, so every offset stays); `None` when no tab precedes it.
fn blank_tabs_before(src: &str, c2b: &[usize], marker: usize) -> Option<String> {
    let end = *c2b.get(marker)?;
    let bytes = src.as_bytes();
    let mut start = end;
    while start > 0 && bytes.get(start - 1) == Some(&b'\t') {
        start -= 1;
    }
    if start == end {
        return None;
    }
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..start]);
    out.extend(std::iter::repeat_n(' ', end - start));
    out.push_str(&src[end..]);
    Some(out)
}

/// The first bare CR (a `\r` not followed by `\n`) as a [`ScanError`]: the
/// parser breaks lines at a lone `\r`, the line model does not (review L1).
fn bare_cr(text: &str) -> Option<ScanError> {
    let b = text.as_bytes();
    let at = (0..b.len()).find(|&i| b[i] == b'\r' && b.get(i + 1) != Some(&b'\n'))?;
    Some(ScanError {
        line: Some(LineIndex::new(text).line_of(at) + 1),
        msg: "bare CR line endings are not supported".into(),
    })
}

/// The message of a mask that spans YAML structure (T20 review L1).
const CROSSING_MASK: &str = "template spans YAML structure";

/// The scalar regions of the masked parse, sorted by start, with their
/// style: the token span; a block scalar from the line after its header to
/// the end of the blank run after its content (masked lines before, inside
/// and after its content belong to it) and with its content column.
fn scalar_regions(src: &str, nodes: &[Node]) -> Vec<(Range<usize>, Style, usize)> {
    let column = |at: usize| at - src[..at].rfind('\n').map_or(0, |i| i + 1);
    let mut regions: Vec<_> = nodes
        .iter()
        .filter_map(|n| match n {
            Node::Scalar(s) if s.style == Style::Block => {
                let (start, end) = (s.span.start, s.span.end);
                let header = src[..start].trim_end().len();
                let first = src[header..start]
                    .find('\n')
                    .map_or(start, |i| header + i + 1);
                let blank_end = end + (src[end..].len() - src[end..].trim_start().len());
                Some((first..blank_end, Style::Block, column(start)))
            }
            Node::Scalar(s) if !s.span.is_empty() => Some((s.span.clone(), s.style, 0)),
            _ => None,
        })
        .collect();
    regions.sort_by_key(|(r, ..)| r.start);
    regions
}

/// The blank-led indentation of a line.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The column of a line's content: its blanks and `- ` sequence indicators
/// skipped (`- a: v` → 2).
fn content_column(line: &str) -> usize {
    let b = line.as_bytes();
    let mut i = indent(line);
    while b.get(i) == Some(&b'-') && matches!(b.get(i + 1), Some(b' ' | b'\t')) {
        i += 1 + indent(&line[i + 1..]);
    }
    i
}

/// A non-blank line of the masked range `m` after its first is indented
/// less than `min`: YAML would end the scalar or collection there, so the
/// mask swallowed structure.
fn dedented(text: &str, m: &Range<usize>, min: usize) -> bool {
    text[m.clone()]
        .split('\n')
        .skip(1)
        .any(|l| !l.trim_matches([' ', '\t', '\r']).is_empty() && indent(l) < min)
}

/// The masked text holds the closing quote of the quoted scalar around it
/// (`"` unescaped; `'` not doubled): in the original the scalar ends inside
/// the mask.
fn closes_quote(body: &str, style: Style) -> bool {
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match (style, b[i]) {
            (Style::Double, b'\\') => i += 1,
            (Style::Single, b'\'') if b.get(i + 1) == Some(&b'\'') => i += 1,
            (Style::Double, b'"') | (Style::Single, b'\'') => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// The template `body` (`{{…}}`) ends inside a Go string, raw string or
/// character literal: its `}}` belongs to the literal (`{{ "}}" }}`), so
/// the template goes on after the mask. A comment (`{{/* … */}}`) holds no
/// literals.
fn open_literal(body: &str) -> bool {
    let inner = body
        .get(2..body.len().saturating_sub(2))
        .unwrap_or_default();
    if inner.trim_start_matches(['-', ' ', '\t']).starts_with("/*") {
        return false;
    }
    let b = inner.as_bytes();
    let mut open: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        match (open, b[i]) {
            (Some(q), b'\\') if q != b'`' => i += 1,
            (Some(q), c) if c == q => open = None,
            (None, c @ (b'"' | b'`' | b'\'')) => open = Some(c),
            _ => {}
        }
        i += 1;
    }
    open.is_some()
}

/// The first masked range that spans YAML structure (T20 review L1), as a
/// [`ScanError`] at its line: the masked parse would silently miss what it
/// swallowed. Where the range starts in the masked parse decides:
/// - in a quoted scalar: the range holds that scalar's closing quote, or a
///   later line of it is not indented deeper than the first line's content;
/// - in a block scalar (at or right of its content column): a later line is
///   left of the content column;
/// - in a plain scalar: a later line is not indented deeper than the first
///   line's content;
/// - elsewhere: the same, or the template ends inside a Go literal
///   (`{{ "}}" }}` leaves a stray quote that opens a scalar).
fn crossing_mask(
    text: &str,
    src: &str,
    nodes: &[Node],
    mask: &[Range<usize>],
    lines: &LineIndex,
) -> Option<ScanError> {
    if mask.is_empty() {
        return None;
    }
    let regions = scalar_regions(src, nodes);
    let m = mask.iter().find(|m| {
        let line_start = lines.line_start(lines.line_of(m.start)).unwrap_or(0);
        let first = &text[line_start..m.start];
        let deeper = content_column(first) + 1;
        let body = &text[m.start..m.end];
        let i = regions.partition_point(|(r, ..)| r.start <= m.start);
        let site = i
            .checked_sub(1)
            .map(|i| &regions[i])
            .filter(|(r, ..)| m.start < r.end);
        match site {
            Some((_, q @ (Style::Double | Style::Single), _)) => {
                closes_quote(body, *q) || dedented(text, m, deeper)
            }
            Some((_, Style::Block, column)) if indent(first) >= *column => {
                dedented(text, m, *column)
            }
            Some((_, Style::Plain, _)) => dedented(text, m, deeper),
            _ => open_literal(body) || dedented(text, m, deeper),
        }
    })?;
    Some(ScanError {
        line: Some(lines.line_of(m.start) + 1),
        msg: CROSSING_MASK.into(),
    })
}

/// Every value node of `text` in event order.
///
/// `Err` on the first parser error (sticky upstream): no partial result.
/// The message is `invalid YAML: {parser info}`, `line` the 1-based line of
/// the error. A bare CR (`\r` not followed by `\n`) is an error too: lines
/// end at `\n` or `\r\n`.
///
/// With `opts.mask_templates` the parser sees the text with every `{{…}}`
/// blanked (see `mask_templates`): `value`s come from the masked text,
/// `span`s are byte ranges of the original, and a scalar whose non-empty
/// span overlaps a masked range is `templated` (a plain scalar also when
/// only blanks separate it from the range: `x-{{ .v }}`, `{{ .r }}/x`).
/// When the masked text does not parse (a template-only line blanked as
/// the first line of a block scalar is longer than its content indent),
/// the original text is parsed instead and used when every masked range
/// lies inside one scalar token; else the masked parse's error stands.
///
/// A tab after `key:` is separator whitespace in YAML but an error for the
/// parser: it is blanked (tab → space, offsets unchanged) in the scan copy
/// and the parse retried, once per flagged tab at most and within
/// `RETRY_BUDGET`. The spans index the original text; block indentation
/// tabs stay errors.
pub fn scan(text: &str, opts: ScanOpts) -> Result<Vec<Node>, ScanError> {
    scan_within(text, opts, RETRY_BUDGET).map(|w| w.nodes)
}

/// The byte ranges, brackets included, of the outermost flow collections of
/// `text`, in order. A line break inside one has more of it below: no comment
/// fits there. Fails where [`scan`] does.
pub fn flow_spans(text: &str, opts: ScanOpts) -> Result<Vec<Range<usize>>, ScanError> {
    scan_within(text, opts, RETRY_BUDGET).map(|w| w.flows)
}

/// [`scan`] without masking, and the spans of the tokens holding a line break
/// that are no node: mapping keys, and every scalar below a local tag or in a
/// complex key. Nothing may be inserted at those breaks either (D639).
pub fn scan_breaks(text: &str) -> Result<(Vec<Node>, Vec<Range<usize>>), ScanError> {
    if let Some(err) = bare_cr(text) {
        return Err(err);
    }
    let walked = scan_plain(text, &LineIndex::new(text), &mut { RETRY_BUDGET })?;
    Ok((walked.nodes, walked.breaks))
}

fn scan_plain(text: &str, lines: &LineIndex, budget: &mut usize) -> Result<Walked, ScanError> {
    let src = text.to_string();
    let plain = parse(text, src, lines, &[], budget, MAX_PATH_BYTES, None);
    plain.map(|(walked, _)| walked)
}

/// Bytes of text the tab retries may re-parse in all (each retry parses
/// the file again, up to the next flagged tab): bounds a file full of tab
/// separators to seconds. Beyond it the parser's error is returned.
const RETRY_BUDGET: usize = 64 << 20;

fn scan_within(text: &str, opts: ScanOpts, mut budget: usize) -> Result<Walked, ScanError> {
    if let Some(err) = bare_cr(text) {
        return Err(err);
    }
    let lines = LineIndex::new(text);
    if !opts.mask_templates {
        return scan_plain(text, &lines, &mut budget);
    }
    let (masked, mask) = mask_templates(text);
    match parse(
        text,
        masked,
        &lines,
        &mask,
        &mut budget,
        MAX_PATH_BYTES,
        None,
    ) {
        Ok((walked, src)) => match crossing_mask(text, &src, &walked.nodes, &mask, &lines) {
            Some(err) => Err(err),
            None => Ok(walked),
        },
        Err(err) if !mask.is_empty() => unmasked(text, &lines, &mask, &mut budget).ok_or(err),
        Err(err) => Err(err),
    }
}

/// What [`walk`] finds in `src` (the text the parser sees) and the final scan copy,
/// with the tab retries of [`scan`] within `budget`. `path_max` bounds
/// each walk; with `spent` (D574: a shared budget) it bounds them in
/// total: each failed walk adds the path bytes it built to `spent`, and
/// the next walk gets what is left. A walk cut by the bound adds nothing
/// (the caller decides).
fn parse(
    text: &str,
    mut src: String,
    lines: &LineIndex,
    mask: &[Range<usize>],
    budget: &mut usize,
    path_max: usize,
    mut spent: Option<&mut usize>,
) -> Result<(Walked, String), ScanError> {
    // the parser counts the chars of the text it sees; a blanked tab is
    // one char for one char, so the table serves every retry
    let mut c2b: Vec<usize> = src.char_indices().map(|(b, _)| b).collect();
    c2b.push(src.len());
    loop {
        let max = path_max.saturating_sub(spent.as_deref().map_or(0, |s| *s));
        let (err, marker) = match walk(text, &src, &c2b, lines, mask, max) {
            Ok(walked) => return Ok((walked, src)),
            Err((err, marker, built)) => {
                // D498: a failed walk pays the text it parsed (chars to
                // bytes) when that is more than the paths it built; clamped
                // so `spent` stays within `path_max`.
                let parsed = marker.map_or(0, |m| c2b[m.min(c2b.len() - 1)]);
                if let Some(s) = spent.as_deref_mut().filter(|_| err.msg != PATHS_TOO_LARGE) {
                    *s = (*s + built.max(parsed)).min(path_max);
                }
                (err, marker)
            }
        };
        match marker {
            // every retry blanks at least one tab: the loop ends
            Some(marker) if *budget >= src.len() => {
                let Some(next) = blank_tabs_before(&src, &c2b, marker) else {
                    return Err(err);
                };
                *budget -= src.len();
                src = next;
            }
            _ => return Err(err),
        }
    }
}

/// The masked parse failed (final review H1: a template-only line blanked
/// as the first line of a block scalar is longer than its content indent).
/// The original text is plain YAML to Helm, which does not render a values
/// file: its nodes, when it parses and every masked range lies inside one
/// scalar token (a template the parser reads as a flow collection, or one
/// that spans structure, is not one). A token overlapping a masked range
/// is `templated`.
fn unmasked(
    text: &str,
    lines: &LineIndex,
    mask: &[Range<usize>],
    budget: &mut usize,
) -> Option<Walked> {
    let (walked, _) = parse(
        text,
        text.to_string(),
        lines,
        mask,
        budget,
        MAX_PATH_BYTES,
        None,
    )
    .ok()?;
    let mut tokens: Vec<&Range<usize>> = walked
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Scalar(s) if !s.span.is_empty() => Some(&s.span),
            _ => None,
        })
        .collect();
    tokens.sort_by_key(|t| t.start);
    let inside = |m: &Range<usize>| {
        let i = tokens.partition_point(|t| t.start <= m.start);
        i.checked_sub(1).is_some_and(|i| m.end <= tokens[i].end)
    };
    mask.iter().all(inside).then_some(walked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    /// `job.services[1].name`, `[0]`, `ä[1]`.
    fn path_str(p: &[PathSeg]) -> String {
        let mut out = String::new();
        for seg in p {
            match seg {
                PathSeg::Key(k) => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(k);
                }
                PathSeg::Index(i) => write!(out, "[{i}]").unwrap(),
                PathSeg::Complex => out.push('?'),
            }
        }
        out
    }

    type Row = (String, String, String, usize);

    fn row(path: &str, value: &str, token: &str, line: usize) -> Row {
        (path.into(), value.into(), token.into(), line)
    }

    /// `(path, value, text[span], line)` of every scalar, in event order.
    fn scalars(t: &str) -> Vec<Row> {
        scan(t, ScanOpts::default())
            .unwrap()
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some((
                    path_str(&s.path),
                    s.value.clone(),
                    t[s.span.clone()].to_string(),
                    s.line,
                )),
                _ => None,
            })
            .collect()
    }

    fn scalar_at(t: &str, path: &str) -> ScalarRef {
        scan(t, ScanOpts::default())
            .unwrap()
            .into_iter()
            .find_map(|n| match n {
                Node::Scalar(s) if path_str(&s.path) == path => Some(s),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no scalar at {path}"))
    }

    #[test]
    fn scan_paths_values_and_plain_spans() {
        let t = "image: alpine:3.20  # c\njob:\n  services:\n    - redis:7\n    - name: node:20\n";
        assert_eq!(
            scalars(t),
            [
                row("image", "alpine:3.20", "alpine:3.20", 0),
                row("job.services[0]", "redis:7", "redis:7", 3),
                row("job.services[1].name", "node:20", "node:20", 4),
            ]
        );
    }

    #[test]
    fn scan_documents_reset_paths() {
        let t = "a: 1\n---\nb: 2\n...\n---\n- c\n";
        let got: Vec<_> = scan(t, ScanOpts::default())
            .unwrap()
            .into_iter()
            .map(|n| match n {
                Node::Scalar(s) => (s.doc, path_str(&s.path), s.value),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            got,
            [
                (0, "a".to_string(), "1".to_string()),
                (1, "b".to_string(), "2".to_string()),
                (2, "[0]".to_string(), "c".to_string()),
            ]
        );
        assert_eq!(scan("", ScanOpts::default()), Ok(vec![]));
        assert_eq!(scan("# only\n", ScanOpts::default()), Ok(vec![]));
    }

    #[test]
    fn scan_char_to_byte_non_ascii_and_bom() {
        let t = "\u{FEFF}k: x\nä: [y, 🚀z]\nimg: alpine:3.20\n";
        let got = scalars(t);
        let tokens: Vec<&str> = got.iter().map(|r| r.2.as_str()).collect();
        assert_eq!(tokens, ["x", "y", "🚀z", "alpine:3.20"]);
        assert_eq!(got[1].0, "ä[0]");
        assert_eq!(got[2].0, "ä[1]");
        let s = scalar_at(t, "img");
        let at = t.find("alpine:3.20").unwrap();
        assert_eq!(s.span, at..at + 11);
    }

    #[test]
    fn scan_crlf_spans_exclude_cr() {
        let t = "a: x\r\nb:\r\n  - y\r\n";
        assert_eq!(
            scalars(t),
            [row("a", "x", "x", 0), row("b[0]", "y", "y", 2)]
        );
    }

    #[test]
    fn scan_parent_ids_and_flow_flag() {
        let t = "include: {project: a, ref: b}\ninclude:\n  - project: c\n    ref: d\n";
        let nodes: Vec<ScalarRef> = scan(t, ScanOpts::default())
            .unwrap()
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some(s),
                _ => None,
            })
            .collect();
        let by_value = |v: &str| nodes.iter().find(|s| s.value == v).unwrap();
        let (a, b, c, d) = (by_value("a"), by_value("b"), by_value("c"), by_value("d"));
        assert_eq!(
            a.path,
            [
                PathSeg::Key("include".into()),
                PathSeg::Key("project".into())
            ]
        );
        assert_eq!(a.parent, b.parent);
        assert_eq!(c.parent, d.parent);
        assert_ne!(a.parent, c.parent);
        assert_ne!(a.parent, 0);
        assert!(a.in_flow && b.in_flow);
        assert!(!c.in_flow && !d.in_flow);
    }

    #[test]
    fn scan_error_has_line_and_msg() {
        assert_eq!(
            scan("a: 1\nb: c: d\n", ScanOpts::default()),
            Err(ScanError {
                line: Some(2),
                msg: "invalid YAML: mapping values are not allowed in this context".into()
            })
        );
    }

    #[test]
    fn flow_spans_table() {
        let masked = ScanOpts {
            mask_templates: true,
        };
        let rows: &[(&str, &[&str])] = &[
            ("", &[]),
            ("a: 1\nb:\n- c\n- \"[d]\"\n# [e]\nf: |\n  [g]\n", &[]),
            ("a: [1, {b: c}]\nd: {}\n", &["[1, {b: c}]", "{}"]),
            (
                "a: {\n  b: [1,\n  2]\n  }\nc: d\n",
                &["{\n  b: [1,\n  2]\n  }"],
            ),
            (
                "- {a: 1} # }\n- - [x]\n  - [y: z]\n",
                &["{a: 1}", "[x]", "[y: z]"],
            ),
            ("[a, 'b]']\n", &["[a, 'b]']"]),
            ("ä: [ö]\r\nb: [\r\n ]\r\n", &["[ö]", "[\r\n ]"]),
            (
                "a: &x [1]\nb: !t {c: 1}\nd: &y !t [ ]\n",
                &["[1]", "{c: 1}", "[ ]"],
            ),
            // after a trailing comma, the end of a mapping is not at its bracket
            ("a: {b: 1, }\nc: [1, ]\n", &["{b: 1, }", "[1, ]"]),
            (
                "- {b: {c: 1,},\n   # }\n\t\r\n  }\n- d\n",
                &["{b: {c: 1,},\n   # }\n\t\r\n  }"],
            ),
            // keys, and what no node is made of
            ("{a: 1}: b\n? [c]\n: [d]\n", &["{a: 1}", "[c]", "[d]"]),
            ("a: [1]\n---\nb: [2]\n", &["[1]", "[2]"]),
            (
                "a:\t[1]\nb: {{ .x }}\nc: [\"{{ .y }}]\"]\n",
                &["[1]", "[\"{{ .y }}]\"]"],
            ),
        ];
        for (text, want) in rows {
            let spans = flow_spans(text, masked).unwrap_or_else(|e| panic!("{text:?}: {e:?}"));
            let got: Vec<&str> = spans.into_iter().map(|r| &text[r]).collect();
            assert_eq!(got, *want, "{text:?}");
        }
        assert_eq!(
            flow_spans("a: [1\n", masked),
            Err(scan("a: [1\n", masked).unwrap_err())
        );
    }

    /// §14.1 L3, D140 (F.4): the insertion point of a block `key:` null.
    #[test]
    fn insert_at_table() {
        let rows: [(&str, &str, bool, Option<usize>); 12] = [
            ("digest:\n", "digest", false, Some(7)),
            ("digest:   # c\n", "digest", false, Some(7)),
            ("a:\n  digest:\n", "a.digest", false, Some(12)),
            ("sha:\n", "sha", false, Some(4)),
            ("digest: \"\"", "digest", false, None),
            ("digest: ~", "digest", false, None),
            ("{digest: }", "digest", false, None),
            ("{digest}", "digest", false, None),
            ("digest: &a\n", "digest", false, None),
            ("digest: !!null\n", "digest", false, None),
            // masking: a masked-empty value is templated, not an insertion point
            ("digest: {{ x }}\n", "digest", true, None),
            ("digest:\n", "digest", true, Some(7)),
        ];
        for (t, path, mask, want) in rows {
            let opts = ScanOpts {
                mask_templates: mask,
            };
            let s = scan(t, opts)
                .unwrap()
                .into_iter()
                .find_map(|n| match n {
                    Node::Scalar(s) if path_str(&s.path) == path => Some(s),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no scalar at {path} in {t:?}"));
            assert_eq!(s.insert_at, want, "{t:?} mask={mask}");
        }
    }

    /// P-insert_at: `Some(at)` only for an empty value with an empty span
    /// right after a `:`, followed by blanks or a comment; never for a
    /// non-empty span or a templated null. Every sample text and every
    /// char-boundary prefix of it, with and without masking.
    #[test]
    fn insert_at_property() {
        let mut some = 0;
        let mut texts: Vec<&str> = SAMPLES.to_vec();
        texts.extend(["digest:\n", "a:\n  digest:\n", "digest:   # c\n", "sha:\n"]);
        for sample in texts {
            for end in (0..=sample.len()).filter(|&i| sample.is_char_boundary(i)) {
                let t = &sample[..end];
                for mask_templates in [false, true] {
                    let Ok(nodes) = scan(t, ScanOpts { mask_templates }) else {
                        continue;
                    };
                    for n in nodes {
                        let Node::Scalar(s) = n else { continue };
                        match s.insert_at {
                            None => {}
                            Some(at) => {
                                some += 1;
                                let line_end = t[at..].find('\n').map_or(t.len(), |i| at + i);
                                let rest = t[at..line_end]
                                    .trim_start_matches([' ', '\t'])
                                    .trim_end_matches('\r');
                                assert!(
                                    s.span.is_empty() && s.value.is_empty() && !s.templated,
                                    "{t:?}: {s:?}"
                                );
                                assert!(t[..at].ends_with(':'), "{t:?}: {s:?}");
                                assert!(
                                    rest.is_empty() || rest.starts_with('#'),
                                    "{t:?}: rest {rest:?}"
                                );
                            }
                        }
                        if !s.span.is_empty() {
                            assert_eq!(s.insert_at, None, "{t:?}: {s:?}");
                        }
                    }
                }
            }
        }
        assert!(some > 30, "the property saw only {some} insertion points");
    }

    /// D152 (review H3): the anchor of the direct parent collection only,
    /// the id an alias to it carries.
    #[test]
    fn parent_anchor_table() {
        let rows: [(&str, &str, bool); 8] = [
            ("a: &m {b: 1}\nc: *m\n", "a.b", true),
            ("a: &m\n  b: 1\nc: *m\n", "a.b", true),
            ("s: &q [x]\nt: *q\n", "s[0]", true),
            ("a: &m\n  - b: 1\n    c: 2\nd: *m\n", "a[0].c", false),
            ("a: {b: &x 1}\nc: *x\n", "a.b", false),
            ("a: &m {c: {d: 1}}\ne: *m\n", "a.c.d", false),
            ("a: {b: 1}\n", "a.b", false),
            ("a:\n  b: 1\n", "a.b", false),
        ];
        for (t, path, anchored) in rows {
            let alias = scan(t, ScanOpts::default())
                .unwrap()
                .into_iter()
                .find_map(|n| match n {
                    Node::Alias { id, .. } => Some(id),
                    _ => None,
                });
            let want = if anchored { alias } else { None };
            assert!(!anchored || want.is_some(), "{t:?} has an alias");
            assert_eq!(scalar_at(t, path).parent_anchor, want, "{t:?} at {path}");
        }
    }

    /// Review H1: an implicit null (`key:`, flow `{k}`) is an empty plain
    /// scalar with an EMPTY span; the parser's own span is the NEXT token.
    #[test]
    fn empty_plain_value_has_empty_span() {
        // block: at the key's `:`, on the key's line
        let s = scalar_at("image:\n  digest:\n", "image.digest");
        assert_eq!((s.value.as_str(), s.style), ("", Style::Plain));
        assert_eq!((s.span, s.line), (15..15, 1));

        // flow, last key: the parser span is the `}`
        let t = "include: {project: p, ref}\n";
        assert_eq!(scalar_at(t, "include.project").span, 19..20);
        let r = scalar_at(t, "include.ref");
        assert_eq!((r.value.as_str(), r.span), ("", 25..25));

        // flow, first key: the parser span is `, `
        let t = "include: {ref, project: p}\n";
        assert_eq!(scalar_at(t, "include.ref").span, 13..13);
        assert_eq!(scalar_at(t, "include.project").span, 24..25);

        // with properties: start of the properties
        let s = scalar_at("a: &x\n", "a");
        assert_eq!((s.value.as_str(), s.span), ("", 3..3));
        assert!(s.anchor.is_some());
    }

    #[test]
    fn quoted_spans_end_at_closing_quote() {
        let t = "a: \"x:1\" # c\nb: 'it''s:1'   # c\nc: [\"d:1\" , 'e:1' ]\nd: \"q\\\"q\"  \n";
        let got = scalars(t);
        let tokens: Vec<&str> = got.iter().map(|r| r.2.as_str()).collect();
        assert_eq!(
            tokens,
            ["\"x:1\"", "'it''s:1'", "\"d:1\"", "'e:1'", "\"q\\\"q\""]
        );
        let values: Vec<&str> = got.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(values, ["x:1", "it's:1", "d:1", "e:1", "q\"q"]);
    }

    #[test]
    fn properties_are_skipped() {
        let t = "a: &x v1\nb: !!str v2\nc: &y !!str \"v3\"\nd: !!str\n  v4\n";
        let tokens: Vec<(String, usize)> = scalars(t).into_iter().map(|r| (r.2, r.3)).collect();
        assert_eq!(
            tokens,
            [
                ("v1".to_string(), 0),
                ("v2".to_string(), 1),
                ("\"v3\"".to_string(), 2),
                ("v4".to_string(), 4),
            ]
        );
        let anchors: Vec<bool> = ["a", "b", "c", "d"]
            .iter()
            .map(|p| scalar_at(t, p).anchor.is_some())
            .collect();
        assert_eq!(anchors, [true, false, true, false]);
    }

    #[test]
    fn aliases_are_alias_nodes() {
        let t = "a: &x v\nb: *x\nc:\n  <<: *x\n";
        let nodes = scan(t, ScanOpts::default()).unwrap();
        assert_eq!(nodes.len(), 3);
        assert!(matches!(&nodes[0], Node::Scalar(s) if path_str(&s.path) == "a"));
        let aliases: Vec<(String, &str, usize)> = nodes[1..]
            .iter()
            .map(|n| match n {
                Node::Alias {
                    path, span, parent, ..
                } => (path_str(path), &t[span.clone()], *parent),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            aliases,
            [("b".to_string(), "*x", 1), ("c.<<".to_string(), "*x", 2),]
        );
        // the alias refers to the anchor id of the definition
        let Node::Scalar(def) = &nodes[0] else {
            unreachable!()
        };
        assert!(matches!(&nodes[1], Node::Alias { id, .. } if Some(*id) == def.anchor));
    }

    #[test]
    fn local_tags_are_opaque_core_tags_transparent() {
        let t = "a: !reference [.b, c]\nd: !!seq [e]\nf: !custom g\n";
        let nodes = scan(t, ScanOpts::default()).unwrap();
        assert_eq!(nodes.len(), 3, "{nodes:?}");
        assert!(matches!(
            &nodes[0],
            Node::Tagged { path, tag, parent: 1 }
                if path_str(path) == "a" && tag == "!reference"
        ));
        assert!(matches!(
            &nodes[1],
            Node::Scalar(s) if path_str(&s.path) == "d[0]" && s.value == "e" && s.parent == 2
        ));
        assert!(matches!(
            &nodes[2],
            Node::Tagged { path, tag, parent: 1 }
                if path_str(path) == "f" && tag == "!custom"
        ));
    }

    /// Review H1: a tab after `key:` is separator whitespace (valid YAML,
    /// accepted by GitLab) that saphyr rejects. `scan` blanks the flagged
    /// tab in a scan copy and retries; spans index the ORIGINAL text and
    /// every other tab keeps its meaning.
    #[test]
    fn tab_after_colon_is_a_separator() {
        let t = "variables:\n  FOO:\tbar\nimage:\tnginx:1.25\njob:\n  image:\t\talpine:3.20\nf: {a:\tb, c: d}\nq: \"x:\ty\"\n";
        assert_eq!(
            scalars(t),
            [
                row("variables.FOO", "bar", "bar", 1),
                row("image", "nginx:1.25", "nginx:1.25", 2),
                row("job.image", "alpine:3.20", "alpine:3.20", 4),
                row("f.a", "b", "b", 5),
                row("f.c", "d", "d", 5),
                // a tab inside a scalar is not touched
                row("q", "x:\ty", "\"x:\ty\"", 6),
            ]
        );
        let s = scalar_at(t, "image");
        assert_eq!(s.span, t.find("nginx").unwrap()..t.find("\njob").unwrap());
    }

    /// Review H1: the retry is not a general tab forgiveness: block
    /// indentation and shapes that stay invalid with a space are still
    /// errors, and the message is the parser's.
    #[test]
    fn tab_indentation_and_invalid_shapes_stay_errors() {
        for t in [
            "job:\n\timage: x\n",
            "a:\n\t- b\n",
            "a: |\n\tx\n",
            "a:\t- b\n",
            "a:\tb\nc: d: e\n",
        ] {
            let e = scan(t, ScanOpts::default()).unwrap_err();
            assert!(e.msg.starts_with("invalid YAML: "), "{t:?}: {e:?}");
        }
        let e = scan("job:\n\timage: x\n", ScanOpts::default()).unwrap_err();
        assert_eq!(
            e,
            ScanError {
                line: Some(2),
                msg: "invalid YAML: tabs disallowed within this context (block indentation)".into()
            }
        );
        // the error of the retried text is reported at its own line
        let e = scan("a:\tb\nc: d: e\n", ScanOpts::default()).unwrap_err();
        assert_eq!(e.line, Some(2));
    }

    /// Review H1: one retry per flagged tab, within a budget of re-parsed
    /// bytes; also with masking; spans stay on the original text.
    #[test]
    fn many_tab_separators_and_masking() {
        let mut t = String::new();
        for i in 0..200 {
            writeln!(t, "k{i}:\tv{i}").unwrap();
        }
        let nodes = scan(&t, ScanOpts::default()).unwrap();
        assert_eq!(nodes.len(), 200);
        // out of budget: the parser's error, at the first tab not retried
        let small = "a:\tb\nc:\td\ne:\tf\n";
        let opts = ScanOpts::default();
        assert!(scan_within(small, opts, small.len() * 3).is_ok());
        let e = scan_within(small, opts, small.len() * 2).unwrap_err();
        assert_eq!(
            e,
            ScanError {
                line: Some(3),
                msg: "invalid YAML: ':' must be followed by a valid YAML whitespace".into()
            }
        );
        let masked = "a:\tx-{{ .y }}\nb:\t\"q\"\n";
        let nodes = scan(
            masked,
            ScanOpts {
                mask_templates: true,
            },
        )
        .unwrap();
        let [Node::Scalar(a), Node::Scalar(b)] = &nodes[..] else {
            panic!("{nodes:?}")
        };
        assert_eq!(&masked[a.span.clone()], "x-");
        assert_eq!(&masked[b.span.clone()], "\"q\"");
    }

    /// Review M2: a block scalar's span is its content (end trimmed), also
    /// with properties; the style is kept.
    #[test]
    fn block_scalars_keep_style_and_content_span() {
        let t = "a: |\n  x\nb: >-\n  y\nc: |\n  !x\nd: &k >-\n  z\ne: !!str |\n  w\n  w2\n";
        let got = scalars(t);
        assert_eq!(
            got,
            [
                row("a", "x\n", "x", 1),
                row("b", "y", "y", 3),
                row("c", "!x\n", "!x", 5),
                row("d", "z", "z", 7),
                row("e", "w\nw2\n", "w\n  w2", 9),
            ]
        );
        for p in ["a", "b", "c", "d", "e"] {
            assert_eq!(scalar_at(t, p).style, Style::Block, "{p}");
        }
        assert!(scalar_at(t, "d").anchor.is_some());
    }

    /// P-mask: same length, line breaks kept, bytes outside the ranges kept,
    /// every other byte inside a range blanked.
    fn check_mask(t: &str, masked: &str, ranges: &[Range<usize>]) {
        assert_eq!(masked.len(), t.len());
        for (i, (a, b)) in t.bytes().zip(masked.bytes()).enumerate() {
            let inside = ranges.iter().any(|r| r.contains(&i));
            let want = if a == b'\n' || a == b'\r' || !inside {
                a
            } else {
                b' '
            };
            assert_eq!(b, want, "byte {i} of {t:?}");
        }
    }

    #[test]
    fn mask_keeps_offsets_and_line_breaks() {
        let t = "a: {{ .x }}\n{{- if y\n }}\nb: \"r:{{ ü }}\"\nc: {{ open\n";
        let (masked, ranges) = mask_templates(t);
        let span = |needle: &str| {
            let at = t.find(needle).unwrap();
            at..at + needle.len()
        };
        assert_eq!(
            ranges,
            [span("{{ .x }}"), span("{{- if y\n }}"), span("{{ ü }}")]
        );
        check_mask(t, &masked, &ranges);
        assert!(masked.ends_with("c: {{ open\n"), "{masked:?}");
        assert_eq!(masked.lines().count(), t.lines().count());
    }

    /// §14.1 L3, D141 (F.2): the `#` that starts a comment: at the line
    /// start or after a blank, outside quotes (a quote opens at the line
    /// start or after ` \t:[{,-`; `''` and `\x` escapes).
    #[test]
    fn comment_start_table() {
        let rows: [(&str, Option<usize>); 9] = [
            ("# a {{ b", Some(0)),
            ("a: b # c {{", Some(5)),
            ("a: b#{{ c }}", None),
            ("a: \"x #{{ y }}\"", None),
            ("a: 'it''s # x' # y", Some(15)),
            ("a: \"q\\\" # x\" # y", Some(13)),
            ("  # {{", Some(2)),
            ("- \"#\" # {{", Some(6)),
            ("", None),
        ];
        for (line, want) in rows {
            assert_eq!(comment_start(line), want, "{line:?}");
        }
        // multi-byte text before the `#` (byte index, not char index)
        assert_eq!(comment_start("ä: ü # c"), Some(7));
        // a quote after a word does not open one; the `#` after it is a comment
        assert_eq!(comment_start("a: it's # c"), Some(8));
    }

    /// The byte range of the first `needle` in `t`.
    fn span_of(t: &str, needle: &str) -> Range<usize> {
        let at = t.find(needle).unwrap();
        at..at + needle.len()
    }

    fn mask_on() -> ScanOpts {
        ScanOpts {
            mask_templates: true,
        }
    }

    /// X2: a `{{` in a comment opens no mask, so it cannot swallow the
    /// lines up to the next `}}`.
    #[test]
    fn comment_braces_do_not_mask() {
        let t = "# a {{ comment\nimage: {{ .x }}\nb: c\n";
        let (_, ranges) = mask_templates(t);
        assert_eq!(ranges, [span_of(t, "{{ .x }}")]);
        let nodes = scan(t, mask_on()).unwrap();
        let value = |path: &str| {
            nodes.iter().find_map(|n| match n {
                Node::Scalar(s) if path_str(&s.path) == path => Some(s.value.clone()),
                _ => None,
            })
        };
        assert_eq!(value("b"), Some("c".to_string()));
        assert_eq!(value("image"), Some(String::new()), "the image node exists");
        // an unclosed `{{` in a comment, a closed one in a trailing comment
        let t = "a: x # {{ y }}\nb: {{ z }}\n";
        let (_, ranges) = mask_templates(t);
        assert_eq!(ranges, [span_of(t, "{{ z }}")]);
    }

    /// A generated line and where its comment starts (the generator's own
    /// record, not `comment_start`'s answer).
    struct Gen {
        text: String,
        comment: Option<usize>,
    }

    /// Fixed-seed LCG: the next value in `0..n`.
    fn lcg(state: &mut u64, n: usize) -> usize {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*state >> 33) as usize) % n
    }

    /// One line: a prefix (plain, quoted with `#`, template, blank) and
    /// maybe a ` # …{{…` comment.
    fn gen_line(seed: &mut u64) -> Gen {
        let prefixes = [
            "a: b",
            "a: \"x # {{ y }}\"",
            "- 'it''s # {{ z'",
            "k: v{{ .x }}",
            "{{- if .x }}",
            "{{- end }}",
            "",
            "  ",
            "q: \"a \\\" # {{ b }}\"",
        ];
        let comments = ["# c {{ x", "# c {{ x }}", "# {{", "# plain", "#{{ x }}"];
        let prefix = prefixes[lcg(seed, prefixes.len())];
        if lcg(seed, 3) == 0 {
            return Gen {
                text: prefix.to_string(),
                comment: None,
            };
        }
        let sep = if prefix.is_empty() || prefix.ends_with(' ') {
            ""
        } else {
            " "
        };
        Gen {
            text: format!("{prefix}{sep}{}", comments[lcg(seed, comments.len())]),
            comment: Some(prefix.len() + sep.len()),
        }
    }

    /// P-mask: no masked range starts inside a comment, `comment_start`
    /// agrees with the generator on every line, and `check_mask` holds.
    #[test]
    fn masked_ranges_skip_comments() {
        let mut seed = 0xc0ffee_u64;
        for case in 0..200 {
            let lines: Vec<Gen> = (0..1 + lcg(&mut seed, 8))
                .map(|_| gen_line(&mut seed))
                .collect();
            let mut t = String::new();
            let mut comments = Vec::new(); // absolute comment ranges
            for l in &lines {
                assert_eq!(
                    comment_start(&l.text),
                    l.comment,
                    "case {case}: {:?}",
                    l.text
                );
                if let Some(c) = l.comment {
                    comments.push(t.len() + c..t.len() + l.text.len());
                }
                t.push_str(&l.text);
                t.push('\n');
            }
            let (masked, ranges) = mask_templates(&t);
            check_mask(&t, &masked, &ranges);
            for r in &ranges {
                assert!(
                    !comments.iter().any(|c| c.contains(&r.start)),
                    "case {case}: range {r:?} starts in a comment of {t:?}"
                );
            }
        }
    }

    /// Linear (M5): a single 1 MiB line of `{{` candidates inside a comment
    /// is skipped in one step per line, not one comment scan per candidate
    /// (that is ≈ 10¹¹ byte steps). The work runs on a thread so that a
    /// quadratic one fails after the bound instead of after minutes.
    #[test]
    fn mask_long_comment_line_is_linear() {
        const MIB: usize = 1 << 20;
        let texts = [
            format!("# {}\nb: c\n", "{{ a ".repeat(MIB / 5)),
            format!("a: x # {}\nb: c\n", "{{ ".repeat(MIB / 3)),
        ];
        for t in texts {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let (_, ranges) = mask_templates(&t);
                let nodes = scan(&t, mask_on()).unwrap();
                let b = nodes
                    .iter()
                    .any(|n| matches!(n, Node::Scalar(s) if path_str(&s.path) == "b"));
                let _ = tx.send((ranges.is_empty(), b));
            });
            let done = rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("mask + scan did not finish within 5 s");
            assert_eq!(done, (true, true), "no mask in a comment; `b: c` found");
        }
    }

    /// §6.9 "M8a must report it", D141: with masking, a block implicit null
    /// (`key:`) whose value is only a template (`key: {{ x }}`) is
    /// `templated`; a null with no template after it, a comment, or in a flow
    /// collection (documented) is not.
    #[test]
    fn masked_empty_value_is_templated() {
        let rows = [
            ("image: {{ .Values.x }}\n", "image", true),
            ("image:   {{ x }} # c\n", "image", true),
            ("image:\t{{ x }}\n", "image", true),
            ("image:\n", "image", false),
            ("image: # {{ x }}\n", "image", false),
            ("a: {b: {{ x }}}\n", "a.b", false),
            ("image: \"\"\n", "image", false),
            ("image:\nb: {{ x }}\n", "image", false),
            ("image:\n{{ x }}\n", "image", false),
            ("image: {{ x }}\nb:\n", "b", false),
            ("a:\n  image: {{ x }}\n", "a.image", true),
        ];
        for (t, path, templated) in rows {
            let nodes = scan(t, mask_on()).unwrap();
            let s = nodes
                .iter()
                .find_map(|n| match n {
                    Node::Scalar(s) if path_str(&s.path) == path => Some(s),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no scalar at {path} in {t:?}"));
            assert_eq!(s.value, "", "{t:?}");
            assert_eq!(s.templated, templated, "{t:?}");
        }
    }

    #[test]
    fn masked_scalars_are_templated() {
        let t = "img: \"r:{{ .t }}\"\nplain: r:1\n{{- if .x }}\nother: v\n{{- end }}\n";
        let nodes = scan(
            t,
            ScanOpts {
                mask_templates: true,
            },
        )
        .unwrap();
        let find = |p: &str| {
            nodes
                .iter()
                .find_map(|n| match n {
                    Node::Scalar(s) if path_str(&s.path) == p => Some(s),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no scalar at {p}"))
        };
        let img = find("img");
        assert!(img.templated);
        assert_eq!(&t[img.span.clone()], "\"r:{{ .t }}\"");
        assert!(!find("plain").templated);
        assert!(!find("other").templated);
        assert_eq!(find("other").line, 3);
    }

    /// Review L1: the parser breaks lines at a lone `\r`, the line model
    /// (`LineIndex`, comment placement, multi-line checks) does not; a file
    /// with a bare CR is refused, CRLF is fine.
    #[test]
    fn bare_cr_is_an_error() {
        let err = |line| ScanError {
            line: Some(line),
            msg: "bare CR line endings are not supported".into(),
        };
        for mask_templates in [false, true] {
            let opts = ScanOpts { mask_templates };
            assert_eq!(scan("a: x\rb: y\r", opts), Err(err(1)));
            assert_eq!(scan("a: x\r\nb: y\rc: z\r\n", opts), Err(err(2)));
            assert_eq!(scan("a: x\n\nb: y\r", opts), Err(err(3)));
            assert_eq!(scan("a: &x # c\r b\n", opts), Err(err(1)));
            assert!(scan("a: x\r\nb: y\r\n", opts).is_ok());
        }
    }

    /// Review M1: the masked bytes are blanks, so a plain scalar ends before
    /// or starts after its `{{…}}`; blanks between them count as touching
    /// (Go renders one scalar). A flow separator ends the scalar.
    #[test]
    fn plain_scalar_next_to_a_mask_is_templated() {
        let templated = |t: &str, path: &str| {
            let nodes = scan(
                t,
                ScanOpts {
                    mask_templates: true,
                },
            )
            .unwrap();
            nodes
                .into_iter()
                .find_map(|n| match n {
                    Node::Scalar(s) if path_str(&s.path) == path => Some((s.value, s.templated)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no scalar at {path} in {t:?}"))
        };
        let yes = |v: &str| (v.to_string(), true);
        let no = |v: &str| (v.to_string(), false);
        // touching, after / before / blank-separated
        assert_eq!(
            templated("image: nginx:1.25-{{ .Values.variant }}\n", "image"),
            yes("nginx:1.25-")
        );
        assert_eq!(
            templated("version: 1.2.{{ .Values.patch }}\n", "version"),
            yes("1.2.")
        );
        assert_eq!(
            templated("image: {{ .Values.registry }}/nginx:1.25\n", "image"),
            yes("/nginx:1.25")
        );
        assert_eq!(templated("a: x {{ y }}\n", "a"), yes("x"));
        assert_eq!(templated("a: {{ y }} x\n", "a"), yes("x"));
        assert_eq!(templated("a: x\t{{ y }}\n", "a"), yes("x"));
        // in a sequence and in a flow sequence
        assert_eq!(templated("l:\n  - x{{ y }}\n", "l[0]"), yes("x"));
        assert_eq!(templated("l: [x{{ y }}]\n", "l[0]"), yes("x"));
        // not adjacent: a flow separator, a comment, another line
        assert_eq!(templated("{k: x, y: {{ .z }}}\n", "k"), no("x"));
        assert_eq!(templated("[x, {{ .z }}]\n", "[0]"), no("x"));
        assert_eq!(templated("a: x  # {{ c }}\n", "a"), no("x"));
        assert_eq!(templated("a: x\n{{- if .z }}\nb: y\n", "a"), no("x"));
    }

    /// Final review M1: a template that starts a line indented deeper than
    /// the value's indicator line continues the value (Go renders one
    /// scalar), as does one between the indicator and the value; a
    /// template line at the indicator's indent or less is structure.
    #[test]
    fn template_continuation_lines_are_templated() {
        let templated = |t: &str, path: &str| {
            scan(t, mask_on())
                .unwrap_or_else(|e| panic!("{t:?}: {e:?}"))
                .into_iter()
                .find_map(|n| match n {
                    Node::Scalar(s) if path_str(&s.path) == path => Some(s.templated),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no scalar at {path} in {t:?}"))
        };
        let rows = [
            // after: plain map field, image string, sequence item, root
            (
                "image:\n  repository: nginx\n  tag: 1.25\n    {{ .Values.suffix }}\n",
                "image.tag",
                true,
            ),
            ("image: nginx:1.25\n  {{ .Values.suffix }}\n", "image", true),
            ("l:\n  - nginx:1.25\n    {{ .x }}\n", "l[0]", true),
            ("a: x\n\n   {{ .x }}\n", "a", true),
            ("nginx:1.25\n{{ .x }}\n", "", true),
            // an empty value continued on the next line
            (
                "image:\n  digest:\n    {{ .Values.d }}\n",
                "image.digest",
                true,
            ),
            // before: between the indicator and the value
            ("a:\n  tag:\n    {{ .x }}\n    1.25\n", "a.tag", true),
            ("l: [a,\n  {{ .x }}\n  b]\n", "l[1]", true),
            // structure: a sibling's indent or less, a comment between
            (
                "image:\n  tag: 1.25\n  {{- if .X }}\n  pullPolicy: Always\n  {{- end }}\n",
                "image.tag",
                false,
            ),
            (
                "image:\n  digest:\n  {{- if .X }}\n  pullPolicy: Always\n  {{- end }}\n",
                "image.digest",
                false,
            ),
            ("image:\n  tag: 1.25\n{{- end }}\n", "image.tag", false),
            ("a: x\n  # c\n    {{ .x }}\n", "a", false),
            ("a: x\nb: y\n  {{ .x }}\n", "a", false),
        ];
        for (t, path, want) in rows {
            assert_eq!(templated(t, path), want, "{t:?}");
        }
    }

    /// What Helm makes of an unquoted version (D747).
    #[test]
    fn number_text_table() {
        for keeps in ["0", "1", "12", "1.2", "0.1", "2024.12"] {
            assert!(is_number(keeps), "{keeps}");
            assert!(number_keeps_text(keeps), "{keeps}");
        }
        let loses = [
            "1.0",
            "1.10",
            "010",
            "01",
            "1e3",
            "1.",
            ".5",
            "+1",
            "-1.5",
            "0.00001",
            "1000000.5",
            "1.23456789",
            "18446744073709551616",
        ];
        for loses in loses {
            assert!(is_number(loses), "{loses}");
            assert!(!number_keeps_text(loses), "{loses}");
        }
        for text in [
            "1.2.3", "~1.2", "v1", "", ".", "1.2 ", "1.x", "1e", "\u{0661}",
        ] {
            assert!(!is_number(text), "{text}");
        }
    }

    /// Review M2: a line break inside a scalar token is not a place for a
    /// comment; the end of the token's own line (or of a one-line sibling)
    /// is.
    #[test]
    fn inside_token_finds_line_breaks_in_scalars() {
        let at = |t: &str, i: usize| inside_token(&scan(t, ScanOpts::default()).unwrap(), i);

        // multi-line plain sibling in a flow mapping: the break is inside
        let t = "include: {project: g/p, ref: main, file: a\n  .yml}\n";
        let brk = t.find('\n').unwrap();
        assert!(at(t, brk));
        // … also CRLF (the `\r` of the break), and double-quoted
        let t = "include: {project: g/p, ref: main, file: a\r\n  .yml}\r\n";
        assert!(at(t, t.find('\r').unwrap()));
        let t = "include: {project: g/p, ref: main, file: \"a\\\n  .yml\"}\n";
        assert!(at(t, t.find('\n').unwrap()));
        // a comma at the line end, a one-line value, a block collection
        let t = "include: {project: g/p, ref: main,\n  file: a.yml}\n";
        assert!(!at(t, t.find('\n').unwrap()));
        let t = "a: x\nb: \"y\" # c\n";
        assert!(!at(t, t.find('\n').unwrap()));
        assert!(!at(t, t.len() - 1));
        // token bounds are not inside: start and end of a one-line scalar
        let t = "a: xy\n";
        assert!(!at(t, 3) && !at(t, 5) && at(t, 4));
    }

    /// T20 review L1: the four shapes in which a mask spans YAML structure
    /// and swallows a value without a trace (no template at all, a block
    /// scalar's unbalanced `{{`, a missed comment, a `"}}"` inside a
    /// template that leaves a stray quote) are errors, not 0 nodes.
    const CROSSING: [&str; 4] = [
        "a: \"{{\"\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: \"}}\"\n",
        "a: |\n  x {{\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: |\n  }} y\n",
        "a: -'x # {{ y\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: z }}\n",
        "- {{ \"}}\" }}\n- image: nginx:1.25\n- a\"\n",
    ];

    #[test]
    fn crossing_masks_are_errors() {
        for (t, line) in CROSSING.iter().zip([1, 2, 1, 1]) {
            let e = scan(t, mask_on()).expect_err(t);
            assert_eq!(e.msg, "template spans YAML structure", "{t:?}");
            assert_eq!(e.line, Some(line), "{t:?}");
        }
        // the block scalar's `{{` alone on its first line, and nested deeper
        let t = "a: |\n  {{\nimage:\n  repository: nginx\nb: |\n  }} y\n";
        assert!(scan(t, mask_on()).is_err(), "{t:?}");
        let t = "x:\n  a: v {{\n  image: nginx:1.25\n  b: }}\n";
        assert!(scan(t, mask_on()).is_err(), "{t:?}");
        let t = "- a: v {{\n  image: nginx:1.25\n  b: }}\n";
        assert!(scan(t, mask_on()).is_err(), "{t:?}");
        // still fine: a directive with an indented continuation, a template
        // continued inside its block scalar, quoted or plain value, and a
        // `"}}"` inside a single-quoted template (`templated`, loud)
        for t in [
            "a: {{ .x }}\n{{- if y\n }}\nb: c\n",
            "a: |\n  x {{ toYaml .x\n  | nindent 2 }}\n  foo\nb: c\n",
            "a: |\n  foo\n  {{ toYaml .x\n  | nindent 2 }}\nb: c\n",
            "a: \"{{ include \\\"x\\\"\n  . }}\"\nb: c\n",
            "a: {{ include \"x\"\n  . }}\nb: c\n",
            "a: '{{ \"}}\" }}'\nb: c\n",
            "a: x-{{ \"}}\" }}y\nb: c\n",
        ] {
            let nodes = scan(t, mask_on()).unwrap_or_else(|e| panic!("{t:?}: {e:?}"));
            assert!(
                nodes
                    .iter()
                    .any(|n| matches!(n, Node::Scalar(s) if path_str(&s.path) == "b")),
                "{t:?}"
            );
        }
        // without masking nothing is checked
        assert!(scan(CROSSING[0], ScanOpts::default()).is_ok());
    }

    /// Linear: the crossing check finds each mask's line in one lookup, not
    /// by a scan back to the line start (1 MiB of templates on one line).
    /// 4 times the text may take at most 8 times the thread CPU time
    /// (linear is about 4, quadratic about 16; best of 3, whatever the
    /// load), and 1 MiB has a 5 s bound. The wait only ends a hang.
    #[test]
    fn crossing_check_is_linear() {
        const MIB: usize = 1 << 20;
        fn cpu(t: &std::sync::Arc<String>) -> f64 {
            let (tx, rx) = std::sync::mpsc::channel();
            let t = t.clone();
            std::thread::spawn(move || {
                let start = crate::test_clock::thread_cpu();
                let got = scan(&t, mask_on()).map(|n| n.len());
                let _ = tx.send((got, crate::test_clock::thread_cpu() - start));
            });
            let (got, secs) = rx
                .recv_timeout(std::time::Duration::from_secs(120))
                .expect("scan did not finish within 120 s");
            assert_eq!(got, Ok(2));
            secs
        }
        let shapes: [fn(usize) -> String; 2] = [
            |len| format!("a: \"{}\"\nb: c\n", "{{ x }}".repeat(len / 7)),
            |len| format!("a: x{}\nb: c\n", "{{ x }}".repeat(len / 7)),
        ];
        for (i, shape) in shapes.into_iter().enumerate() {
            let small = std::sync::Arc::new(shape(MIB / 4));
            let big = std::sync::Arc::new(shape(MIB));
            let mut bound = crate::test_clock::CpuBound::new(&format!("text {i}"), 5.0);
            let (mut small_best, mut big_best) = (f64::INFINITY, f64::INFINITY);
            for _ in 0..3 {
                small_best = small_best.min(cpu(&small));
                let secs = cpu(&big);
                big_best = big_best.min(secs);
                bound.took(secs);
            }
            assert!(
                big_best <= 8.0 * small_best + 0.05,
                "text {i}: 1 MiB {big_best:.3} s CPU, 256 KiB {small_best:.3} s"
            );
            bound.check();
        }
    }

    /// Final review H1: template-only lines in a block scalar (first,
    /// middle, last; nested; `|-`, `>`) of a valid values file. Masked, a
    /// blank first line longer than the content indent is a parser error
    /// (loki, the GitLab chart, sentry).
    const BLOCK_TEMPLATE_LINES: [(&str, &str); 6] = [
        (
            "config: |\n  {{- if .Values.enterprise.enabled }}\n  a: 1\n  {{- end }}\nimage:\n  repository: nginx\n  tag: \"1.25\"\n",
            "config",
        ),
        (
            "openbao:\n  extraVolumes: |\n    {{- if .Values.global.x }}\n    - name: v\n    {{- end }}\n  image:\n    repository: nginx\n    tag: \"1.25\"\n",
            "openbao.extraVolumes",
        ),
        (
            "web:\n  - extraVolumeMounts: |-\n      {{- if or .Values.a .Values.b }}\n      - name: c\n      {{- end }}\n    image:\n      repository: nginx\n      tag: \"1.25\"\n",
            "web[0].extraVolumeMounts",
        ),
        (
            "a: >\n  {{ x }}\n  {{- y }}\n    b\nimage:\n  repository: nginx\n  tag: \"1.25\"\n",
            "a",
        ),
        (
            "a: |\n  b\n  {{- if .X }}\n  c\n  {{- end }}\nimage:\n  repository: nginx\n  tag: \"1.25\"\n",
            "a",
        ),
        (
            "a: |\n  b\n  {{- end }}\nimage:\n  repository: nginx\n  tag: \"1.25\"\n",
            "a",
        ),
    ];

    /// The block scalar is `templated` and the image map around it is
    /// found with its plain values.
    #[test]
    fn block_scalar_template_lines_scan() {
        for (t, block) in BLOCK_TEMPLATE_LINES {
            let nodes = scan(t, mask_on()).unwrap_or_else(|e| panic!("{t:?}: {e:?}"));
            let find = |p: &str| {
                nodes
                    .iter()
                    .find_map(|n| match n {
                        Node::Scalar(s) if path_str(&s.path).ends_with(p) => Some(s),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("no scalar at {p} in {t:?}"))
            };
            let b = find(block);
            assert_eq!((b.style, b.templated), (Style::Block, true), "{t:?}");
            let tag = find("image.tag");
            assert_eq!(
                (tag.value.as_str(), tag.templated),
                ("1.25", false),
                "{t:?}"
            );
            assert_eq!(&t[tag.span.clone()], "\"1.25\"", "{t:?}");
            assert_eq!(tag.line, t[..tag.span.start].matches('\n').count(), "{t:?}");
            assert!(!find("image.repository").templated, "{t:?}");
        }
    }

    /// The unmasked parse is used only when every template is inside one
    /// scalar token: a template that the unmasked parser reads as a flow
    /// collection or that spans structure keeps the masked parse's error.
    #[test]
    fn unmasked_retry_needs_templates_inside_scalars() {
        let first = "a: |\n  {{- if .X }}\n  b: 1\n";
        let masked_err = |t: &str| scan(t, mask_on()).expect_err(t);
        for t in [
            // a plain value that starts with a template is a flow mapping
            format!("{first}c: {{{{ .y }}}}\n"),
            // one template across two block scalars and a key
            "a: |\n  {{\nimage:\n  repository: nginx\nb: |\n  }} y\n".to_string(),
        ] {
            let e = masked_err(&t);
            assert!(e.msg.starts_with("invalid YAML: "), "{t:?}: {e:?}");
        }
        // a quoted or plain value with a template elsewhere is fine
        let t = format!("{first}c: \"x{{{{ .y }}}}\"\nd: x-{{{{ .z }}}}\ne: v\n");
        let nodes = scan(&t, mask_on()).unwrap();
        let templated: Vec<_> = nodes
            .iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some((path_str(&s.path), s.templated)),
                _ => None,
            })
            .collect();
        let want = [("a", true), ("c", true), ("d", true), ("e", false)];
        assert_eq!(templated, want.map(|(p, b)| (p.to_string(), b)), "{t:?}");
        // invalid YAML stays invalid, with the masked parse's line
        let t = "a: |\n  {{- if .X }}\n  b: 1\nc: [\n";
        assert_eq!(masked_err(t).line, Some(3), "{t:?}");
    }

    /// Characterisation (M8a decided what to report, T4): an unquoted
    /// `{{ … }}` value parses as nested flow mappings without error and
    /// yields no value at the key; masked, it is an implicit null that is
    /// `templated`.
    #[test]
    fn unmasked_template_is_not_an_error() {
        let t = "image: {{ .x }}\n";
        let plain = scan(t, ScanOpts::default()).unwrap();
        assert!(!plain.iter().any(|n| matches!(
            n,
            Node::Scalar(s) if path_str(&s.path) == "image" && !s.value.is_empty()
        )));
        let masked = scan(
            t,
            ScanOpts {
                mask_templates: true,
            },
        )
        .unwrap();
        let [Node::Scalar(s)] = &masked[..] else {
            panic!("{masked:?}")
        };
        assert_eq!(path_str(&s.path), "image");
        assert_eq!(s.value, "");
        assert!(s.span.is_empty());
        assert!(s.templated);
    }

    /// Texts of every test above and below: `scan` returns (no panic) on
    /// every char-boundary prefix, with and without masking, and `Ok` spans
    /// are in bounds on char boundaries.
    const SAMPLES: &[&str] = &[
        "image: alpine:3.20  # c\njob:\n  services:\n    - redis:7\n    - name: node:20\n",
        "a: 1\n---\nb: 2\n...\n---\n- c\n",
        "\u{FEFF}k: x\nä: [y, 🚀z]\nimg: alpine:3.20\n",
        "a: x\r\nb:\r\n  - y\r\n",
        "include: {project: a, ref: b}\ninclude:\n  - project: c\n    ref: d\n",
        "a: 1\nb: c: d\n",
        "image:\n  digest:\n",
        "include: {project: p, ref}\n",
        "include: {ref, project: p}\n",
        "a: &x\n",
        "a: \"x:1\" # c\nb: 'it''s:1'   # c\nc: [\"d:1\" , 'e:1' ]\nd: \"q\\\"q\"  \n",
        "a: &x v1\nb: !!str v2\nc: &y !!str \"v3\"\nd: !!str\n  v4\n",
        "a: &x v\nb: *x\nc:\n  <<: *x\n",
        "a: !reference [.b, c]\nd: !!seq [e]\nf: !custom g\n",
        "a: |\n  x\nb: >-\n  y\nc: |\n  !x\nd: &k >-\n  z\ne: !!str |\n  w\n  w2\n",
        "? [k, l]\n: v\n? *x\n: w\n",
        "a: &p # c\n  v\nb: !t\n  [x]\nc: &a !!str\n\n  \"q\"\n",
        "x: &a\n  - 1\ny: !t &b {k: v}\nz: [&c a, !!str b, *c]\n",
        "a: {{ .x }}\n{{- if y\n }}\nb: \"r:{{ ü }}\"\nc: {{ open\n",
        "img: \"r:{{ .t }}\"\nplain: r:1\n{{- if .x }}\nother: v\n{{- end }}\n",
        "image: {{ .x }}\n",
        "config: |\n  {{- if .X }}\n  a: 1\n  {{- end }}\nimage:\n  repository: nginx\n  tag: \"1.25\"\n",
        "variables:\n  FOO:\tbar\nimage:\tnginx:1.25\n",
        "a:\t- b\n",
        "job:\n\timage: x\n",
    ];

    #[test]
    fn scan_never_panics_on_prefixes() {
        for sample in SAMPLES {
            for end in (0..=sample.len()).filter(|&i| sample.is_char_boundary(i)) {
                let p = &sample[..end];
                for mask_templates in [false, true] {
                    let Ok(nodes) = scan(p, ScanOpts { mask_templates }) else {
                        continue;
                    };
                    let spans = nodes.iter().filter_map(|n| match n {
                        Node::Scalar(s) => Some(&s.span),
                        Node::Alias { span, .. } => Some(span),
                        Node::Tagged { .. } => None,
                    });
                    for sp in spans {
                        assert!(
                            sp.start <= sp.end
                                && sp.end <= p.len()
                                && p.is_char_boundary(sp.start)
                                && p.is_char_boundary(sp.end),
                            "{p:?}: bad span {sp:?}"
                        );
                    }
                }
            }
        }
    }
}

//! Origins (V §5.2): where each byte of a value comes from: the file
//! sites of literals, the definitions a value is read through, and the
//! computed parts. Pure; no feature gate. Built by readers from V1b on.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::edit::Splice;
use crate::report::{Notice, Status};
pub use crate::report::{ReasonClass, Skip};

/// Index into the file table of a run (`run_project`: one entry per
/// physical file, in first-route order; on Unix two names of one file
/// share it, D291).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

impl FileId {
    /// The first id of a followed (external) file (D446): followed files
    /// hold `EXTERNAL_BASE + n`, never a run or repository read id.
    pub const EXTERNAL_BASE: u32 = 1 << 31;

    /// A followed file's id (D446).
    pub fn is_external(self) -> bool {
        self.0 >= Self::EXTERNAL_BASE
    }
}

/// A scalar token in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub file: FileId,
    /// 0-based line of `span.start`.
    pub line: usize,
    /// The token, quotes included (as `ScalarRef::span`).
    pub span: Range<usize>,
    /// The value bytes inside the token when they equal the decoded value
    /// (plain or quoted, no escape, no `''`, one line); `None`: never
    /// edited inside.
    pub verbatim: Option<Range<usize>>,
    pub comment_ok: bool,
}

impl Site {
    /// The site of one scalar token (`span`, quotes included). `verbatim` =
    /// the bytes inside the quotes when they equal `value` and the token is
    /// one non-empty line.
    pub fn new(
        file: FileId,
        text: &str,
        line: usize,
        span: Range<usize>,
        value: &str,
        comment_ok: bool,
    ) -> Site {
        let token = &text[span.clone()];
        let quoted = token.len() >= 2
            && (token.starts_with('"') && token.ends_with('"')
                || token.starts_with('\'') && token.ends_with('\''));
        let inner = if quoted {
            span.start + 1..span.end - 1
        } else {
            span.clone()
        };
        let one_line = !token.is_empty() && !token.contains(['\n', '\r']);
        let verbatim = (one_line && &text[inner.clone()] == value).then_some(inner);
        Site {
            file,
            line,
            span,
            verbatim,
            comment_ok,
        }
    }

    /// The tag a token records in its trailing comment (V §5.2 rev. 7 H1,
    /// S62; D355): on the line that holds the token's end, a comment
    /// follows the token (blanks between) and the line's version comment
    /// by the per-file rule (`edit::version_in`; checkpoint 2b L3) is the
    /// tag. `None` otherwise, and for a block scalar. `text` is the text of
    /// the token's file.
    pub fn recorded_tag<'t>(&self, text: &'t str) -> Option<&'t str> {
        let seg = self.after_token(text)?;
        if !seg.trim_start_matches([' ', '\t']).starts_with('#') {
            return None;
        }
        self.line_tag(text).map(|r| &text[r])
    }

    /// Where in `text` the version comment ending the line of the token's
    /// end lies, also when more flow content follows the token (`, …]`;
    /// S62 on S55's flow line, D420, §L L13). `None` for a block scalar.
    pub fn line_tag(&self, text: &str) -> Option<std::ops::Range<usize>> {
        let (seg, end) = (self.after_token(text)?, self.span.end);
        crate::edit::version_in(seg).map(|r| end + r.start..end + r.end)
    }

    /// The bytes after the token up to its line end; `None` for a block
    /// scalar, whose comment precedes its content.
    fn after_token<'t>(&self, text: &'t str) -> Option<&'t str> {
        if matches!(text.as_bytes().get(self.span.start), Some(b'|' | b'>')) {
            return None;
        }
        let rest = text.get(self.span.end..)?;
        Some(&rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DefId(pub u32);

/// A variable definition: where it is written and in which scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub id: DefId,
    pub name: String,
    pub at: Site,
    pub scope: String,
    pub frozen: Option<Skip>,
}

/// One piece of a composed value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// `range` indexes the decoded value of the scalar at `at`.
    Literal {
        at: Site,
        range: Range<usize>,
        text: String,
    },
    Var {
        def: DefId,
        parts: Vec<Part>,
    },
    Computed {
        name: String,
        value: String,
    },
}

/// A value as the parts it is composed of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composed {
    pub parts: Vec<Part>,
}

/// A leaf of a [`Composed`] with the definitions it is read through,
/// outermost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaf<'a> {
    Literal {
        at: &'a Site,
        range: Range<usize>,
        text: &'a str,
        via: Vec<DefId>,
    },
    Computed {
        name: &'a str,
        value: &'a str,
        via: Vec<DefId>,
    },
}

/// One reference to resolve: where it is written, its value or why that
/// failed, and the plugin's own target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use<T> {
    pub kind: &'static str,
    pub at: Site,
    pub context: String,
    pub value: Result<Composed, Failed>,
    pub explicit: bool,
    pub target: T,
}

/// A value that could not be composed: the reason, the definitions read
/// on the way, and the value as far as it was seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub reason: Skip,
    pub defs: BTreeSet<DefId>,
    pub as_seen: Option<Composed>,
    /// D486: a composition a policy check refused (computed tail, escapes);
    /// D438 lends it.
    pub refused: Option<Composed>,
}

impl Failed {
    /// The composition as far as it was seen: `as_seen`, else `refused`.
    pub fn seen(&self) -> Option<&Composed> {
        self.as_seen.as_ref().or(self.refused.as_ref())
    }
}

/// How a use is written (V §5.5, VD33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Literal,
    Variable,
    VariablePart,
}

/// A place a definition is mentioned without being a use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub def: DefId,
    pub at: Site,
    pub what: String,
    /// S-H1 (T39f): a stand-in for readers this version does not model (a
    /// variable forwarded to a child or downstream pipeline, a stopped
    /// scan): no explicit use waives it (VD11).
    pub opaque: bool,
}

/// The limit that stopped a project model (T30 M2): what a message names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exceeded {
    /// The work budget ran out (M-3, T45): `limits.project-units` raises it.
    Budget,
    /// The occurrence scan reached its step cap, which follows the budget
    /// above its default (2 M steps there, in proportion above it).
    ScanCut,
}

/// Everything a reader found in one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project<T> {
    pub defs: Vec<Definition>,
    pub uses: Vec<Use<T>>,
    pub occurrences: Vec<Occurrence>,
    pub claimed: BTreeSet<(FileId, usize)>,
    /// The files reached only from Orphan roots (VD61, D375).
    pub orphans: BTreeSet<FileId>,
    /// M1 (T39c): the sites of `image-paths` scalars without `$` (declared
    /// images, per-file targets, no uses): rule 2's waiver counts one at a
    /// group's edit site as an explicit use (VD11).
    pub declared: BTreeSet<(FileId, usize)>,
    /// The model's work budget ran out (M-3, T45), or a step cap of its
    /// scans did (T26 H2): every use failed with the limit text and every
    /// definition is blocked. Which one it was is the cause (T30 M2).
    pub exceeded: Option<Exceeded>,
}

impl<T> Default for Project<T> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            uses: Vec::new(),
            occurrences: Vec::new(),
            claimed: BTreeSet::new(),
            orphans: BTreeSet::new(),
            declared: BTreeSet::new(),
            exceeded: None,
        }
    }
}

/// What to do about one use.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub status: Status,
    pub reason: Option<Skip>,
    pub edits: Vec<TextEdit>,
    /// The version a component or include records after its edited scalar
    /// (the pass writes `  # {comment}` there, in place of the tag the use
    /// records, D355); no leading `  # `. `None` leaves the comment as is.
    pub comment: Option<String>,
    /// How `reason` reaches a human when the plan pins (a moved tag, M4b-3).
    pub notice: Notice,
}

impl Plan {
    /// `status` with no reason, edit or comment.
    pub fn new(status: Status) -> Plan {
        Plan {
            status,
            reason: None,
            edits: Vec::new(),
            comment: None,
            notice: Notice::Plain,
        }
    }

    /// `skipped (<reason>)`: a class constructor like `Finding::skipped`
    /// (D217, D238), so the class travels with the text.
    pub fn skipped(s: Skip) -> Plan {
        Plan {
            reason: Some(s),
            ..Plan::new(Status::Skipped)
        }
    }

    /// `unresolved (<reason>)`, the same for an error (D217, D238).
    pub fn unresolved(s: Skip) -> Plan {
        Plan {
            reason: Some(s),
            ..Plan::new(Status::Unresolved)
        }
    }
}

/// A replacement of `range` of the decoded value with `with`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub with: String,
}

pub const OUTSIDE: &str = "the range lies outside the value";
pub const CROSSES: &str = "the range crosses parts of the value";
pub const COMPUTED: &str = "the value is computed";
pub const NOT_VERBATIM: &str = "the value is not written verbatim";

/// A leaf with its place in `text()` and the `text()` range of its
/// innermost enclosing `Var` (`None` at top level).
struct Placed<'a> {
    at: Range<usize>,
    leaf: Leaf<'a>,
    inner: Option<Range<usize>>,
}

fn parts_len(parts: &[Part]) -> usize {
    parts
        .iter()
        .map(|p| match p {
            Part::Literal { text, .. } => text.len(),
            Part::Computed { value, .. } => value.len(),
            Part::Var { parts, .. } => parts_len(parts),
        })
        .sum()
}

fn place<'a>(
    parts: &'a [Part],
    via: &mut Vec<DefId>,
    off: &mut usize,
    inner: &Option<Range<usize>>,
    out: &mut Vec<Placed<'a>>,
) {
    for part in parts {
        match part {
            Part::Literal { at, range, text } => {
                let end = *off + text.len();
                out.push(Placed {
                    at: *off..end,
                    leaf: Leaf::Literal {
                        at,
                        range: range.clone(),
                        text,
                        via: via.clone(),
                    },
                    inner: inner.clone(),
                });
                *off = end;
            }
            Part::Computed { name, value } => {
                let end = *off + value.len();
                out.push(Placed {
                    at: *off..end,
                    leaf: Leaf::Computed {
                        name,
                        value,
                        via: via.clone(),
                    },
                    inner: inner.clone(),
                });
                *off = end;
            }
            Part::Var { def, parts } => {
                let range = Some(*off..*off + parts_len(parts));
                via.push(*def);
                place(parts, via, off, &range, out);
                via.pop();
            }
        }
    }
}

fn collect_defs(parts: &[Part], out: &mut BTreeSet<DefId>) {
    for part in parts {
        if let Part::Var { def, parts } = part {
            out.insert(*def);
            collect_defs(parts, out);
        }
    }
}

impl Composed {
    /// The value: the leaves concatenated.
    pub fn text(&self) -> String {
        self.placed()
            .iter()
            .map(|p| match &p.leaf {
                Leaf::Literal { text, .. } => *text,
                Leaf::Computed { value, .. } => *value,
            })
            .collect()
    }

    /// Every definition the value is read through, transitively.
    pub fn defs(&self) -> BTreeSet<DefId> {
        let mut out = BTreeSet::new();
        collect_defs(&self.parts, &mut out);
        out
    }

    /// The last non-empty leaf, with the definitions it is read through
    /// (outermost first); `None` when the value is empty.
    pub fn tail(&self) -> Option<Leaf<'_>> {
        let placed = self.placed();
        placed
            .into_iter()
            .rev()
            .find(|p| !p.at.is_empty())
            .map(|p| p.leaf)
    }

    /// Whether the `text()` range `range` lies inside the tail leaf
    /// ([`Composed::tail`]); `false` for an empty value.
    pub fn in_tail(&self, range: Range<usize>) -> bool {
        let placed = self.placed();
        let tail = placed.iter().rfind(|p| !p.at.is_empty());
        tail.is_some_and(|p| p.at.start <= range.start && range.end <= p.at.end)
    }

    /// The file site for replacing `range` of `text()` with `with`: the
    /// range must lie inside one verbatim literal leaf (an insertion at
    /// `k` belongs to the leaf ending at `k`, else the one containing `k`).
    pub fn splice(&self, range: Range<usize>, with: &str) -> Result<(FileId, Splice), String> {
        let placed = self.placed();
        let len = placed.last().map_or(0, |p| p.at.end);
        if range.start > range.end || range.end > len || len == 0 {
            return Err(OUTSIDE.to_string());
        }
        let owner = if range.is_empty() {
            let k = range.start;
            let ends_at_k = placed.iter().rfind(|p| !p.at.is_empty() && p.at.end == k);
            ends_at_k.or_else(|| placed.iter().find(|p| p.at.start <= k && k < p.at.end))
        } else {
            placed
                .iter()
                .find(|p| p.at.start <= range.start && range.end <= p.at.end)
        };
        let owner = owner.ok_or_else(|| CROSSES.to_string())?;
        let Leaf::Literal {
            at,
            range: leaf_range,
            ..
        } = &owner.leaf
        else {
            return Err(COMPUTED.to_string());
        };
        let verbatim = at
            .verbatim
            .as_ref()
            .ok_or_else(|| NOT_VERBATIM.to_string())?;
        // The leaf's own range must fit its verbatim bytes (L4): a reader that
        // broke that would otherwise splice into the next token.
        let byte = verbatim.start + leaf_range.start + (range.start - owner.at.start);
        if byte + range.len() > verbatim.end {
            return Err(NOT_VERBATIM.to_string());
        }
        Ok((at.file, Splice::replace(byte, byte + range.len(), with)))
    }

    /// How the value is written (VD33), judged by its tail: a literal
    /// tail, or one read through no definition, is `Literal`; a tail read
    /// through definitions is `Variable` when the innermost one spans the
    /// whole value, else `VariablePart`.
    pub fn class(&self) -> Option<Class> {
        let placed = self.placed();
        let len = placed.last().map_or(0, |p| p.at.end);
        let tail = placed.iter().rfind(|p| !p.at.is_empty())?;
        let via_empty = match &tail.leaf {
            Leaf::Literal { via, .. } | Leaf::Computed { via, .. } => via.is_empty(),
        };
        Some(match &tail.inner {
            _ if via_empty => Class::Literal,
            Some(inner) if inner.len() == len => Class::Variable,
            _ => Class::VariablePart,
        })
    }

    /// The leaves depth-first, each with its place in `text()`; `via`
    /// outermost first.
    fn placed(&self) -> Vec<Placed<'_>> {
        let mut out = Vec::new();
        place(&self.parts, &mut Vec::new(), &mut 0, &None, &mut out);
        out
    }
}

impl<T> Use<T> {
    /// The splice that appends `with` to the value of this use's token, and
    /// the file it edits (V §5.2, VD65; D355). `NOT_VERBATIM` when the end of
    /// the token may come from an escape.
    pub fn splice_end(&self, text: &str, with: &str) -> Result<(FileId, Splice), String> {
        let at = &self.at;
        if let Some(v) = &at.verbatim {
            return Ok((at.file, Splice::replace(v.end, v.end, with)));
        }
        let tok = text
            .get(at.span.clone())
            .ok_or_else(|| OUTSIDE.to_string())?;
        let end = match tok.as_bytes().first() {
            // A block scalar's end is a content line: a comment there joins
            // the value (D355).
            Some(b'|') | Some(b'>') => return Err(NOT_VERBATIM.to_string()),
            Some(b'"') | Some(b'\'') => quoted_end(tok)?,
            _ => tok.len(),
        };
        Ok((
            at.file,
            Splice::replace(at.span.start + end, at.span.start + end, with),
        ))
    }
}

impl<T> Use<T> {
    /// Whether the value's tail leaf is a literal at this use's own token
    /// (where [`Use::splice_end`] appends a pin; D420).
    pub fn own_tail(&self) -> bool {
        let tail = self.value.as_ref().ok().and_then(Composed::tail);
        matches!(tail, Some(Leaf::Literal { at, .. }) if *at == self.at)
    }

    /// The tag the use's own token records in its trailing comment
    /// ([`Site::recorded_tag`]; V §5.2 rev. 7 H1, S62; D355).
    pub fn recorded_tag<'t>(&self, text: &'t str) -> Option<&'t str> {
        self.at.recorded_tag(text)
    }
}

/// Byte offset of the closing quote of a quoted token. A quote whose
/// decoded end may come from an escape is refused: a `\` in the last 10
/// bytes (the longest escape, `\UXXXXXXXX`), or a `''` for single quotes.
fn quoted_end(tok: &str) -> Result<usize, String> {
    let inner = tok
        .get(1..tok.len().saturating_sub(1))
        .ok_or_else(|| NOT_VERBATIM.to_string())?;
    let refused = if tok.starts_with('"') {
        let bytes = inner.as_bytes();
        bytes[bytes.len().saturating_sub(10)..].contains(&b'\\')
    } else {
        inner.ends_with("''")
    };
    if refused {
        return Err(NOT_VERBATIM.to_string());
    }
    Ok(tok.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(text: &str) -> Part {
        Part::Literal {
            at: site(0..text.len()),
            range: 0..text.len(),
            text: text.to_string(),
        }
    }

    fn var(def: u32, parts: Vec<Part>) -> Part {
        Part::Var {
            def: DefId(def),
            parts,
        }
    }

    fn computed(value: &str) -> Part {
        Part::Computed {
            name: "CI_COMMIT_SHA".to_string(),
            value: value.to_string(),
        }
    }

    fn composed(parts: Vec<Part>) -> Composed {
        Composed { parts }
    }

    #[test]
    fn text_concatenates_leaves() {
        let c = composed(vec![
            lit("reg/"),
            var(1, vec![var(2, vec![lit("x")]), lit(":1")]),
            computed("Z"),
        ]);
        assert_eq!(c.text(), "reg/x:1Z");
    }

    #[test]
    fn defs_are_transitive() {
        let c = composed(vec![
            lit("reg/"),
            var(1, vec![var(2, vec![lit("x")]), lit(":1")]),
        ]);
        assert_eq!(c.defs(), BTreeSet::from([DefId(1), DefId(2)]));
    }

    #[test]
    fn empty_composed() {
        let c = Composed::default();
        assert_eq!(c.text(), "");
        assert_eq!(c.defs(), BTreeSet::new());
    }

    #[test]
    fn tail_reads_through_defs() {
        let c = composed(vec![var(1, vec![var(2, vec![lit("x")])])]);
        let Some(Leaf::Literal { text, via, .. }) = c.tail() else {
            panic!("expected a literal tail, got {:?}", c.tail());
        };
        assert_eq!(text, "x");
        assert_eq!(via, vec![DefId(1), DefId(2)]);
    }

    #[test]
    fn tail_skips_empty_leaves() {
        let c = composed(vec![lit("a"), var(3, vec![lit("")])]);
        let Some(Leaf::Literal { text, via, .. }) = c.tail() else {
            panic!("expected a literal tail, got {:?}", c.tail());
        };
        assert_eq!(text, "a");
        assert_eq!(via, Vec::<DefId>::new());
    }

    #[test]
    fn tail_of_empty_is_none() {
        assert_eq!(Composed::default().tail(), None);
        assert_eq!(composed(vec![lit(""), var(1, vec![lit("")])]).tail(), None);
    }

    #[test]
    fn tail_computed() {
        let c = composed(vec![lit("r:"), computed("SHA")]);
        assert_eq!(
            c.tail(),
            Some(Leaf::Computed {
                name: "CI_COMMIT_SHA",
                value: "SHA",
                via: vec![]
            })
        );
    }

    // The file text and sites of V1a plan §G.3.
    const FILE: &str = "IMG: \"reg.io/app:1.2\"\nTAG: 'v1'\nX: \"a\\tb\"\n";

    /// The site of the token `token` in FILE; `verbatim` is the inside of
    /// the quotes unless the value has an escape.
    fn file_site(file: u32, token: &str, verbatim: bool) -> Site {
        let start = FILE.find(token).expect("token in FILE");
        let span = start..start + token.len();
        Site {
            file: FileId(file),
            line: FILE[..start].matches('\n').count(),
            verbatim: verbatim.then(|| span.start + 1..span.end - 1),
            span,
            comment_ok: false,
        }
    }

    fn lit_at(at: &Site, range: Range<usize>, text: &str) -> Part {
        Part::Literal {
            at: at.clone(),
            range,
            text: text.to_string(),
        }
    }

    /// `reg.io/` + `app:1.2` (both of IMG's value, file 0), then `v1`
    /// (TAG's value, file 1).
    fn img_tag() -> Composed {
        let img = file_site(0, "\"reg.io/app:1.2\"", true);
        let tag = file_site(1, "'v1'", true);
        composed(vec![
            lit_at(&img, 0..7, "reg.io/"),
            lit_at(&img, 7..14, "app:1.2"),
            lit_at(&tag, 0..2, "v1"),
        ])
    }

    fn written(file_text: &str, sp: Splice) -> String {
        crate::edit::apply(file_text, &[sp])
    }

    #[test]
    fn splice_insertion_at_end_is_tail() {
        let c = img_tag();
        assert_eq!(c.text(), "reg.io/app:1.2v1");
        let (file, sp) = c.splice(16..16, "x").unwrap();
        assert_eq!(file, FileId(1));
        assert_eq!(written(FILE, sp), FILE.replacen("'v1'", "'v1x'", 1));
    }

    #[test]
    fn splice_inside_one_leaf() {
        let c = img_tag();
        // "1.2" of "app:1.2" is text()[11..14].
        let (file, sp) = c.splice(11..14, "1.3").unwrap();
        assert_eq!(file, FileId(0));
        assert_eq!(written(FILE, sp), FILE.replacen("1.2", "1.3", 1));
    }

    #[test]
    fn splice_refuses_across_leaves() {
        let c = img_tag();
        assert_eq!(c.splice(5..9, "x").unwrap_err(), CROSSES);
        assert_eq!(c.splice(13..15, "x").unwrap_err(), CROSSES);
    }

    #[test]
    fn splice_refuses_not_verbatim() {
        let x = file_site(0, "\"a\\tb\"", false);
        let c = composed(vec![lit_at(&x, 0..3, "a\tb")]);
        assert_eq!(c.splice(0..1, "z").unwrap_err(), NOT_VERBATIM);
        assert_eq!(c.splice(3..3, "z").unwrap_err(), NOT_VERBATIM);
    }

    /// A leaf whose `range` reaches past its verbatim bytes (an invariant a
    /// reader could break): the splice must refuse, not reach the next token.
    #[test]
    fn splice_refuses_range_past_verbatim() {
        let tag = file_site(1, "'v1'", true); // verbatim "v1": 2 bytes
        let c = composed(vec![lit_at(&tag, 0..5, "v1xxx")]);
        assert_eq!(c.splice(0..4, "z").unwrap_err(), NOT_VERBATIM);
        assert_eq!(c.splice(4..5, "z").unwrap_err(), NOT_VERBATIM);
        let v = tag.verbatim.clone().expect("verbatim");
        let (_, sp) = c.splice(0..2, "z").unwrap();
        assert_eq!((sp.start, sp.end), (v.start, v.start + 2));
    }

    #[test]
    fn splice_refuses_computed() {
        let tag = file_site(0, "'v1'", true);
        let c = composed(vec![lit_at(&tag, 0..2, "v1"), computed("SHA")]);
        assert_eq!(c.splice(2..4, "x").unwrap_err(), COMPUTED);
        // The insertion at the boundary belongs to the literal ending there.
        assert!(c.splice(2..2, "x").is_ok());
        // The insertion at the very end belongs to the computed tail.
        assert_eq!(c.splice(5..5, "x").unwrap_err(), COMPUTED);
    }

    #[test]
    fn splice_boundary_belongs_to_ending_leaf() {
        let c = img_tag();
        // k = 14: the end of IMG's value and the start of TAG's.
        let (file, sp) = c.splice(14..14, "!").unwrap();
        assert_eq!(file, FileId(0));
        assert_eq!(written(FILE, sp), FILE.replacen("1.2", "1.2!", 1));
    }

    #[test]
    fn splice_refuses_outside() {
        let c = img_tag();
        assert_eq!(c.splice(0..17, "x").unwrap_err(), OUTSIDE);
        assert_eq!(c.splice(17..17, "x").unwrap_err(), OUTSIDE);
        assert_eq!(
            c.splice(Range { start: 3, end: 1 }, "x").unwrap_err(),
            OUTSIDE
        );
        assert_eq!(Composed::default().splice(0..0, "x").unwrap_err(), OUTSIDE);
        let empty = composed(vec![lit("")]);
        assert_eq!(empty.splice(0..0, "x").unwrap_err(), OUTSIDE);
    }

    #[test]
    fn splice_property_over_offsets() {
        let c = img_tag();
        let text = c.text();
        for a in 0..=text.len() {
            for b in a..=text.len() {
                match c.splice(a..b, "<>") {
                    Ok((_, sp)) => {
                        assert_eq!(sp.end - sp.start, b - a);
                        assert_eq!(&FILE[sp.start..sp.end], &text[a..b], "range {a}..{b}");
                        let out = written(FILE, sp.clone());
                        assert_eq!(out, format!("{}<>{}", &FILE[..sp.start], &FILE[sp.end..]));
                    }
                    Err(e) => assert_eq!(e, CROSSES, "range {a}..{b}"),
                }
            }
        }
    }

    #[test]
    fn class_literal() {
        // `$REG/app:1.2` with REG: reg
        let c = composed(vec![var(1, vec![lit("reg")]), lit("/app:1.2")]);
        assert_eq!(c.class(), Some(Class::Literal));
        // A top-level computed tail is a literal too.
        assert_eq!(
            composed(vec![lit("r:"), computed("SHA")]).class(),
            Some(Class::Literal)
        );
    }

    #[test]
    fn class_variable() {
        // `image: $GO_IMAGE`
        let c = composed(vec![var(1, vec![lit("go:1.22")])]);
        assert_eq!(c.class(), Some(Class::Variable));
    }

    #[test]
    fn class_variable_through_composition() {
        // IMG: "$REG/app:1.2", read by `$IMG`
        let c = composed(vec![var(
            2,
            vec![var(1, vec![lit("reg")]), lit("/app:1.2")],
        )]);
        assert_eq!(c.class(), Some(Class::Variable));
    }

    #[test]
    fn class_variable_chain() {
        // A: $B, B: reg/x:1, read by `$A`
        let c = composed(vec![var(1, vec![var(2, vec![lit("reg/x:1")])])]);
        assert_eq!(c.class(), Some(Class::Variable));
    }

    #[test]
    fn class_variable_part() {
        // `reg/x:$TAG`
        let c = composed(vec![lit("reg/x:"), var(1, vec![lit("1")])]);
        assert_eq!(c.class(), Some(Class::VariablePart));
        // IMG: reg/x:$TAG, read by `$IMG`: the innermost def (TAG) decides.
        let c = composed(vec![var(2, vec![lit("reg/x:"), var(1, vec![lit("1")])])]);
        assert_eq!(c.class(), Some(Class::VariablePart));
        // A computed tail inside a variable that is not the whole value.
        let c = composed(vec![lit("r:"), var(1, vec![computed("SHA")])]);
        assert_eq!(c.class(), Some(Class::VariablePart));
    }

    #[test]
    fn class_none_when_empty() {
        assert_eq!(Composed::default().class(), None);
        assert_eq!(composed(vec![var(1, vec![lit("")])]).class(), None);
    }

    /// D486: `seen()` prefers `as_seen`, falls back to `refused`.
    #[test]
    fn failed_seen_prefers_as_seen() {
        let (a, b) = (composed(vec![lit("a")]), composed(vec![lit("b")]));
        let failed = |as_seen: Option<&Composed>, refused: Option<&Composed>| Failed {
            reason: Skip::new(ReasonClass::Policy, "why"),
            defs: BTreeSet::new(),
            as_seen: as_seen.cloned(),
            refused: refused.cloned(),
        };
        assert_eq!(failed(Some(&a), Some(&b)).seen(), Some(&a));
        assert_eq!(failed(None, Some(&b)).seen(), Some(&b));
        assert_eq!(failed(Some(&a), None).seen(), Some(&a));
        assert_eq!(failed(None, None).seen(), None);
    }

    #[test]
    fn project_holds_uses() {
        let at = site(5..12);
        let def = Definition {
            id: DefId(0),
            name: "IMG".to_string(),
            at: at.clone(),
            scope: "global".to_string(),
            frozen: None,
        };
        let failed = Failed {
            reason: Skip::new(ReasonClass::Policy, "why"),
            defs: BTreeSet::from([DefId(0)]),
            as_seen: None,
            refused: None,
        };
        let u = Use {
            kind: "image",
            at: at.clone(),
            context: "job".to_string(),
            value: Err(failed.clone()),
            explicit: true,
            target: 7u8,
        };
        let p = Project {
            defs: vec![def],
            uses: vec![u],
            occurrences: vec![Occurrence {
                def: DefId(0),
                at,
                what: "$IMG".to_string(),
                opaque: false,
            }],
            claimed: BTreeSet::from([(FileId(0), 3)]),
            orphans: BTreeSet::new(),
            declared: BTreeSet::new(),
            exceeded: None,
        };
        assert_eq!(p.defs[0].name, "IMG");
        assert_eq!(p.uses[0].target, 7);
        assert_eq!(p.uses[0].value, Err(failed));
        assert!(p.uses[0].explicit);
        assert_eq!(p.occurrences[0].what, "$IMG");
        assert!(p.claimed.contains(&(FileId(0), 3)));
        let empty = Project::<u8>::default();
        assert!(empty.defs.is_empty() && empty.uses.is_empty());
        assert!(empty.occurrences.is_empty() && empty.claimed.is_empty());
        let plan = Plan {
            status: Status::Pinned,
            reason: None,
            edits: vec![TextEdit {
                range: 1..2,
                with: "x".to_string(),
            }],
            comment: None,
            notice: Notice::Plain,
        };
        assert_eq!(plan.edits[0].range, 1..2);
        assert_eq!(Class::Literal, Class::Literal);
        assert_ne!(Class::Variable, Class::VariablePart);
    }

    fn site(span: Range<usize>) -> Site {
        Site {
            file: FileId(0),
            line: 2,
            span,
            verbatim: None,
            comment_ok: false,
        }
    }

    /// `Site::new` for the first `token` of `text`, whose decoded value is `value`.
    fn site_of(text: &str, token: &str, value: &str) -> Site {
        let start = text.find(token).unwrap();
        let line = text[..start].matches('\n').count();
        Site::new(
            FileId(0),
            text,
            line,
            start..start + token.len(),
            value,
            true,
        )
    }

    #[test]
    fn site_new_plain() {
        let at = site_of("a: alpine:3\n", "alpine:3", "alpine:3");
        assert_eq!((at.span.clone(), at.verbatim), (3..11, Some(3..11)));
        assert_eq!((at.file, at.line, at.comment_ok), (FileId(0), 0, true));
    }

    #[test]
    fn site_new_quoted() {
        let at = site_of("a: \"x:1\"\n", "\"x:1\"", "x:1");
        assert_eq!((at.span.clone(), at.verbatim), (3..8, Some(4..7)));
        let at = site_of("a: 'x:1'\n", "'x:1'", "x:1");
        assert_eq!(at.verbatim, Some(4..7));
        assert_eq!(site_of("a: 'it''s'\n", "'it''s'", "it's").verbatim, None);
        assert_eq!(
            site_of("a: \"a\\u0041\"\n", "\"a\\u0041\"", "aA").verbatim,
            None
        );
    }

    #[test]
    fn site_new_multiline() {
        let at = site_of("a: foo\n  bar\n", "foo\n  bar", "foo bar");
        assert_eq!((at.line, at.verbatim), (0, None));
        let at = site_of("a: \"foo\n  bar\"\n", "\"foo\n  bar\"", "foo bar");
        assert_eq!(at.verbatim, None);
    }

    #[test]
    fn site_new_implicit_null() {
        let at = Site::new(FileId(0), "a:\n", 0, 2..2, "", true);
        assert_eq!(at.verbatim, None);
    }

    #[test]
    fn origin_types_build() {
        let at = Site {
            verbatim: Some(6..11),
            comment_ok: true,
            ..site(5..12)
        };
        let def = Definition {
            id: DefId(1),
            name: "REG".to_string(),
            at: at.clone(),
            scope: "global".to_string(),
            frozen: Some(Skip::new(ReasonClass::Frozen, "x")),
        };
        let literal = |text: &str| Part::Literal {
            at: at.clone(),
            range: 0..text.len(),
            text: text.to_string(),
        };
        let c = Composed {
            parts: vec![
                literal("reg/"),
                Part::Var {
                    def: def.id,
                    parts: vec![literal("x")],
                },
                Part::Computed {
                    name: "CI_COMMIT_SHA".to_string(),
                    value: "abc".to_string(),
                },
            ],
        };
        assert_eq!(c.parts.len(), 3);
        assert!(
            matches!(&c.parts[1], Part::Var { def, parts } if *def == DefId(1) && parts.len() == 1)
        );
        assert_eq!(def.frozen.as_ref().map(|s| &*s.text), Some("x"));
        let leaf = Leaf::Literal {
            at: &at,
            range: 0..4,
            text: "reg/",
            via: vec![def.id],
        };
        assert!(matches!(leaf, Leaf::Literal { text: "reg/", .. }));
        assert_eq!(Composed::default(), Composed { parts: vec![] });
    }

    /// A use whose site is the first `token` of `text` (decoded `value`).
    fn use_at(text: &str, token: &str, value: &str) -> Use<()> {
        let start = text.find(token).unwrap();
        let line = text[..start].matches('\n').count();
        let span = start..start + token.len();
        Use {
            kind: "image",
            at: Site::new(FileId(0), text, line, span, value, true),
            context: String::new(),
            value: Ok(Composed::default()),
            explicit: false,
            target: (),
        }
    }

    /// `text` with the splice of `with` at the end of `u`'s token applied.
    fn spliced(text: &str, u: &Use<()>, with: &str) -> String {
        let (_, s) = u.splice_end(text, with).unwrap();
        let mut out = text.to_string();
        out.replace_range(s.start..s.end, &s.text);
        out
    }

    #[test]
    fn splice_end_plain() {
        let text = "image: app:$TAG\n";
        let u = use_at(text, "app:$TAG", "app:$TAG");
        assert_eq!(spliced(text, &u, "-2"), "image: app:$TAG-2\n");
    }

    #[test]
    fn splice_end_double_quoted() {
        let text = "image: \"app:$TAG\"\n";
        let u = use_at(text, "\"app:$TAG\"", "app:$TAG");
        assert_eq!(spliced(text, &u, "-2"), "image: \"app:$TAG-2\"\n");
    }

    #[test]
    fn splice_end_single_quoted_with_inner_escape() {
        let text = "key: 'it''s:$T'\n";
        let u = use_at(text, "'it''s:$T'", "it's:$T");
        assert_eq!(spliced(text, &u, "-2"), "key: 'it''s:$T-2'\n");
    }

    #[test]
    fn splice_end_escape_at_end_refused() {
        for (text, token, value) in [
            (
                r#"image: "app:\x41"
"#,
                r#""app:\x41""#,
                "app:A",
            ),
            (
                r#"image: "a\"b:1\\"
"#,
                r#""a\"b:1\\""#,
                r#"a"b:1\"#,
            ),
            ("image: 'a:b'''\n", "'a:b'''", "a:b'"),
        ] {
            let u = use_at(text, token, value);
            assert_eq!(u.splice_end(text, "x").unwrap_err(), NOT_VERBATIM, "{text}");
        }
    }

    /// The accepted cases, re-read after the splice: the value is the decoded
    /// value plus `with` (D355).
    #[cfg(feature = "yaml")]
    #[test]
    fn splice_end_appends() {
        use crate::yaml::{Node, ScanOpts, scan};
        let cases = [
            ("image: app:$TAG\n", "app:$TAG", "app:$TAG"),
            ("image: \"app:$TAG\"\n", "\"app:$TAG\"", "app:$TAG"),
            ("key: 'it''s:$T'\n", "'it''s:$T'", "it's:$T"),
            ("key: app\n  $TAG\n", "app\n  $TAG", "app $TAG"),
            ("key: \"app:\n  $TAG\"\n", "\"app:\n  $TAG\"", "app: $TAG"),
        ];
        for (text, token, value) in cases {
            let out = spliced(text, &use_at(text, token, value), "-2");
            let nodes = scan(&out, ScanOpts::default()).unwrap();
            let Some(Node::Scalar(s)) = nodes.first() else {
                panic!("no scalar in {out}");
            };
            assert_eq!(s.value, format!("{value}-2"), "{out}");
        }
    }

    #[test]
    fn splice_end_plain_multiline() {
        let text = "key: app\n  $TAG\n";
        let u = use_at(text, "app\n  $TAG", "app $TAG");
        assert_eq!(spliced(text, &u, "-2"), "key: app\n  $TAG-2\n");
    }

    #[test]
    fn splice_end_quoted_multiline() {
        let text = "key: \"app:\n  $TAG\"\n";
        let u = use_at(text, "\"app:\n  $TAG\"", "app: $TAG");
        assert_eq!(spliced(text, &u, "-2"), "key: \"app:\n  $TAG-2\"\n");
    }

    #[test]
    fn splice_end_block_refused() {
        for (text, token, value) in [
            ("key: |\n  app:$TAG\n", "|\n  app:$TAG\n", "app:$TAG\n"),
            ("key: >\n  app:$TAG\n", ">\n  app:$TAG\n", "app:$TAG\n"),
            ("key: |-\n  app:$TAG\n", "|-\n  app:$TAG\n", "app:$TAG"),
            (
                "key: >+\n  app:$TAG\n\n\n",
                ">+\n  app:$TAG\n\n\n",
                "app:$TAG\n\n\n",
            ),
        ] {
            let u = use_at(text, token, value);
            assert_eq!(u.splice_end(text, "x").unwrap_err(), NOT_VERBATIM, "{text}");
        }
    }

    #[test]
    fn recorded_tag_one_word() {
        let text = "image: a:$T@sha256:ab # 2.4.1\n";
        let u = use_at(text, "a:$T@sha256:ab", "a:$T@sha256:ab");
        assert_eq!(u.recorded_tag(text), Some("2.4.1"));
        let text = "image: a:$T #   2.4.1  \n";
        let u = use_at(text, "a:$T", "a:$T");
        assert_eq!(u.recorded_tag(text), Some("2.4.1"));
    }

    #[test]
    fn recorded_tag_none_without_comment() {
        let text = "image: a:$T\n";
        assert_eq!(use_at(text, "a:$T", "a:$T").recorded_tag(text), None);
        let text = "image: a:$T#2.4.1\n";
        assert_eq!(use_at(text, "a:$T", "a:$T").recorded_tag(text), None);
        // the per-file rule reads a comment without a blank after `#` (L3)
        let text = "image: a:$T #2.4.1\n";
        assert_eq!(
            use_at(text, "a:$T", "a:$T").recorded_tag(text),
            Some("2.4.1")
        );
    }

    /// Checkpoint 2b L3: the pass's recorded tag and the per-file/route
    /// version comment are one rule (`edit::version_in`): over the shared
    /// shapes both read the same item, or both none.
    #[test]
    fn recorded_tag_is_the_version_comment() {
        let rows: &[(&str, Option<&str>)] = &[
            ("1.0.0", Some("1.0.0")),
            ("v1.2.3", Some("v1.2.3")),
            ("feature/x", Some("feature/x")),
            ("  2.4.1  ", Some("2.4.1")),
            ("\"v1\"", None),
            ("'v1'", None),
            ("v1,2", None),
            ("main, dev", None),
            ("{v1}", None),
            ("[v1]", None),
            ("a#b", None),
            ("keep this note", None),
            ("", None),
            ("note # 1.0", Some("1.0")),
        ];
        let token = "a:$T@sha256:ab";
        for &(c, want) in rows {
            let text = format!("image: {token}  # {c}\n");
            let u = use_at(&text, token, token);
            let lines = crate::text::LineIndex::new(&text);
            let end = u.at.span.end;
            let comment = crate::edit::version_comment(&text, &lines, 0, end).map(|r| &text[r]);
            assert_eq!((u.recorded_tag(&text), comment), (want, want), "{c:?}");
        }
    }

    #[test]
    fn recorded_tag_none_for_two_words() {
        let text = "image: a:$T # 2.4.1 beta\n";
        assert_eq!(use_at(text, "a:$T", "a:$T").recorded_tag(text), None);
    }

    #[test]
    fn recorded_tag_hash_inside_quotes_ignored() {
        let text = "key: \"a#b\" # 1.0\n";
        let u = use_at(text, "\"a#b\"", "a#b");
        assert_eq!(u.recorded_tag(text), Some("1.0"));
    }

    #[test]
    fn recorded_tag_multiline_token_uses_last_line() {
        let text = "key: \"app:\n  $TAG\" # 3.1\n";
        let u = use_at(text, "\"app:\n  $TAG\"", "app: $TAG");
        assert_eq!(u.recorded_tag(text), Some("3.1"));
    }

    /// B.T6: the tag is read at a site, whichever use or definition it
    /// belongs to; `Use::recorded_tag` is the site of its own token.
    #[test]
    fn recorded_tag_of_a_site() {
        let text = "image: a:$T@sha256:ab # 2.4.1\n";
        let u = use_at(text, "a:$T@sha256:ab", "a:$T@sha256:ab");
        assert_eq!(u.at.recorded_tag(text), Some("2.4.1"));
        assert_eq!(u.at.recorded_tag(text), u.recorded_tag(text));
        let text = "key: | # 1.0\n  app:$T\n";
        let u = use_at(text, "| # 1.0\n  app:$T\n", "app:$T\n");
        assert_eq!(u.at.recorded_tag(text), None);
    }

    /// T24b (S62 on a flow line): the line's version comment, also past
    /// more flow content; never a block scalar's.
    #[test]
    fn site_line_tag() {
        let token = "a:$T@sha256:ab";
        let tag = |text: &str| {
            let u = use_at(text, token, token);
            u.at.line_tag(text).map(|r| text[r].to_string())
        };
        let text = format!("s: [{token}, b:$T@sha256:cd]  # 2.4.1\n");
        assert_eq!(tag(&text).as_deref(), Some("2.4.1"));
        let text = format!("s: [{token}, b:$T@sha256:cd]\n# 2.4.1\n");
        assert_eq!(tag(&text), None);
        let text = format!("s: [{token}, b]  # main, dev\n");
        assert_eq!(tag(&text), None);
        let text = format!("image: {token}  # 1.0\n");
        assert_eq!(tag(&text).as_deref(), Some("1.0"));
        let text = "key: | # 1.0\n  app:$T\n";
        let u = use_at(text, "| # 1.0\n  app:$T\n", "app:$T\n");
        assert_eq!(u.at.line_tag(text), None);
    }

    #[test]
    fn recorded_tag_none_for_block_scalar() {
        let text = "key: | # 1.0\n  app:$T\n";
        let u = use_at(text, "| # 1.0\n  app:$T\n", "app:$T\n");
        assert_eq!(u.recorded_tag(text), None);
    }

    /// `reg/app:` + `2.5.0` (read through `TAG`) + `@sha256:d`.
    #[test]
    fn composed_in_tail() {
        let c = composed(vec![
            lit("reg/app:"),
            var(1, vec![lit("2.5.0")]),
            lit("@sha256:d"),
        ]);
        assert!(c.in_tail(13..22), "the tail leaf itself");
        assert!(c.in_tail(14..16), "inside the tail");
        assert!(!c.in_tail(8..13), "the tag, read through TAG");
        assert!(!c.in_tail(12..14), "crossing into the tail");
        let one = composed(vec![lit("reg/app:1.0@sha256:d")]);
        assert!(one.in_tail(8..11), "a tag written in the one leaf");
        let trailing = composed(vec![lit("reg/app:1.0"), var(2, vec![lit("")])]);
        assert!(trailing.in_tail(8..11), "an empty last leaf is no tail");
        assert!(!Composed::default().in_tail(0..0));
    }

    /// The tail leaf is a literal at the use's own token: the anyway pin
    /// `reg/app:$TAG@sha256:d`, not a definition's tail, another site's
    /// literal, a computed tail or a failed value.
    #[test]
    fn use_own_tail() {
        let text = "image: reg/app:$TAG@sha256:d\n";
        let token = "reg/app:$TAG@sha256:d";
        let mut u = use_at(text, token, token);
        let head = lit_at(&u.at, 0..8, "reg/app:");
        let own = lit_at(&u.at, 12..21, "@sha256:d");
        u.value = Ok(composed(vec![
            head.clone(),
            var(1, vec![lit("2.5.0")]),
            own,
        ]));
        assert!(u.own_tail(), "the anyway pin");
        u.value = Ok(composed(vec![var(1, vec![lit("reg/app:1.0@sha256:d")])]));
        assert!(!u.own_tail(), "a definition's tail");
        u.value = Ok(composed(vec![lit("reg/app:1.0")]));
        assert!(!u.own_tail(), "a literal at another site");
        u.value = Ok(composed(vec![head, computed("SHA")]));
        assert!(!u.own_tail(), "a computed tail");
        u.value = Err(Failed {
            reason: Skip::new(ReasonClass::Error, "x"),
            defs: BTreeSet::new(),
            as_seen: None,
            refused: None,
        });
        assert!(!u.own_tail(), "no value");
    }

    #[test]
    fn skip_is_the_report_type() {
        let s: crate::report::Skip = crate::origin::Skip::new(ReasonClass::Policy, "x");
        assert_eq!(
            s,
            crate::report::Skip::new(crate::report::ReasonClass::Policy, "x")
        );
    }
}

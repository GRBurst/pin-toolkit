//! The comment ending a line of resolve-anyway pins (D623, D624): which
//! tokens of the line hold a record (its slots, told from the text alone)
//! and what the comment says for each. Reading goes through [`Lines`], so
//! every reader shares one rule.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::edit::{Record, record_in};
use crate::origin::{FileId, Project, Site};
use crate::plugin::{Plugin, ProjectFiles};
use crate::text::LineIndex;

/// The lines holding a use's token, as they were before the run.
pub(super) struct Lines<'f> {
    /// By file and 0-based line of the token's end.
    lines: BTreeMap<LinePlace, Line<'f>>,
    index: BTreeMap<FileId, LineIndex>,
    files: &'f dyn ProjectFiles,
}

/// A line: its file and 0-based number.
pub(super) type LinePlace = (FileId, usize);

/// One line: its slots and what its comment says for them.
pub(super) struct Line<'f> {
    /// The uses whose token ends here, in the model's order.
    pub(super) uses: Vec<usize>,
    /// The starts of the tokens holding a record (`Plugin::record_slot`),
    /// ascending, distinct: a token shared by jobs counts once, a token
    /// whose use failed counts too (the rule is textual, D623).
    pub(super) slots: Vec<usize>,
    pub(super) said: Said<'f>,
}

/// The comment ending a line, against its slots before the run (D624).
#[derive(Debug, PartialEq)]
pub(super) enum Said<'f> {
    Nothing,
    /// One tag for every slot, or one per slot in line order.
    Record {
        /// The items' range in the file, first to last.
        body: Range<usize>,
        items: Vec<&'f str>,
    },
    /// Everything else, such as a list whose length is not the number of
    /// slots, any comment on a line without slots, or the bytes of a string
    /// the line ends in (D635): not read, never replaced.
    Note,
}

impl<'f> Lines<'f> {
    /// The lines of every use of `project`, in one walk over the uses.
    pub(super) fn new<P: Plugin>(
        p: &P,
        project: &Project<P::Target>,
        files: &'f dyn ProjectFiles,
    ) -> Self {
        let mut index: BTreeMap<FileId, LineIndex> = BTreeMap::new();
        // Per line: the end of its last token, its uses and its slots, and
        // whether it ends inside a string, by a token that starts on it.
        type Found = (usize, Vec<usize>, Vec<usize>, bool);
        let mut found: BTreeMap<LinePlace, Found> = BTreeMap::new();
        for (i, u) in project.uses.iter().enumerate() {
            #[cfg(test)]
            super::steps::tick();
            let (file, span) = (u.at.file, &u.at.span);
            let Some((text, token)) = text_of(files, file).zip(token(files, &u.at)) else {
                continue;
            };
            let index = index.entry(file).or_insert_with(|| LineIndex::new(text));
            let place = (file, index.line_of(span.end));
            let (end, uses, slots, string) = found.entry(place).or_default();
            *end = span.end.max(*end);
            *string |= u.at.line == place.1 && !u.at.comment_ok;
            uses.push(i);
            if p.record_slot(token) {
                slots.push(span.start);
            }
        }
        let line = |((file, line), (end, uses, mut slots, string)): (LinePlace, Found)| {
            slots.sort_unstable();
            slots.dedup();
            let rest = text_of(files, file).zip(index[&file].line_end(line));
            let rest = rest.and_then(|(text, stop)| text.get(end..stop));
            // A lone `\r` ends the line too (as `Site::line_tag` reads it).
            let rest = rest.unwrap_or_default().split('\r').next();
            let said = match said(rest.unwrap_or_default(), end, slots.len()) {
                Said::Record { .. } if string => Said::Note, // D635
                said => said,
            };
            ((file, line), Line { uses, slots, said })
        };
        let lines = found.into_iter().map(line).collect();
        Self {
            lines,
            index,
            files,
        }
    }

    /// The tag recorded for the token at `at` (D624): the one item, or the
    /// item at the token's rank among the line's slots; `None` without a
    /// record.
    pub(super) fn recorded(&self, at: &Site) -> Option<&'f str> {
        #[cfg(test)]
        super::steps::tick();
        let line = self.line(at)?;
        let Said::Record { items, .. } = &line.said else {
            return None;
        };
        if let [one] = items[..] {
            return Some(one);
        }
        let rank = line.slots.binary_search(&at.span.start).ok()?;
        items.get(rank).copied()
    }

    /// The line whose comment follows the token at `at`: where it ends.
    pub(super) fn line(&self, at: &Site) -> Option<&Line<'f>> {
        token(self.files, at)?;
        let line = self.index.get(&at.file)?.line_of(at.span.end);
        self.lines.get(&(at.file, line))
    }
}

/// The groups whose tags share one planned comment (D627), two or more, by
/// index into the pass's `GroupPlan`s: written together or not at all
/// (`site_edit::whole`).
pub(super) type Unit = BTreeSet<usize>;

/// One slot of a line after the run, for [`after`].
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slot<'a> {
    /// It held a digest before this run.
    pub old: bool,
    /// The tag of a plan that still writes (not refused in routing).
    pub write: Option<&'a str>,
    /// What it recorded before the run.
    pub item: Option<&'a str>,
    /// The tag its value composes, whatever was decided; `None` when the
    /// use failed.
    pub composed: Option<&'a str>,
    /// After this run its digest is `composed`'s (`ok`, or re-pinned), which
    /// may stand in the run file: that tag holds no followed text (D637).
    pub current: bool,
}

/// What the comment of a line says after the run (D625, D626), one tag per
/// slot in line order; `None`: a slot's tag is not known, so nothing on the
/// line may be written. `single`: one item stands for every slot.
pub(super) fn after<'a>(slots: &[Slot<'a>], single: bool) -> Option<String> {
    let first_pin = |s: &Slot<'_>| s.write.is_some() && !s.old;
    let strict = single || slots.iter().any(first_pin);
    let tag = |s: &Slot<'a>| match (s.write, s.item) {
        (Some(tag), _) => Some(tag),
        // Not surely this slot's record: it may be a note.
        (None, Some(item)) if strict && s.composed != Some(item) => None,
        (None, Some(item)) => Some(item),
        (None, None) => s.composed.filter(|_| s.current),
    };
    Some(body(&slots.iter().map(tag).collect::<Option<Vec<_>>>()?))
}

/// The comment naming `tags`: one tag when all are equal, else the list
/// [`record`] reads back.
fn body(tags: &[&str]) -> String {
    match tags {
        [one, rest @ ..] if rest.iter().all(|t| t == one) => (*one).to_string(),
        _ => tags.join(", "),
    }
}

/// The token at `at` as written; `None` for a block scalar, whose comment
/// precedes its content (D355).
fn token<'t>(files: &'t dyn ProjectFiles, at: &Site) -> Option<&'t str> {
    let token = text_of(files, at.file)?.get(at.span.clone())?;
    (!token.is_empty() && !token.starts_with(['|', '>'])).then_some(token)
}

/// The record in `rest`, the bytes after a token up to its line end
/// ([`record_in`]), when it starts the line's comment or follows two blanks, as
/// the tool appends it: a sentence ending in `#3` is a note (D635). The same
/// from every token of the line.
pub(super) fn record(rest: &str) -> Option<Record> {
    let start = comment_start(rest)?;
    let r = record_in(rest)?;
    let before = rest[..r.body.start].trim_end_matches([' ', '\t']);
    let before = before.strip_suffix('#')?;
    (before.len() == start || before.ends_with("  ")).then_some(r)
}

/// Where the comment in `rest` (as [`record`]) starts: at the first `#` after
/// a blank that is in no string. A quote opens a string where a value may
/// start, not inside a plain one (`it's`). One not closed in `rest` is
/// skipped as text: whether the line ends in a string is `Site::comment_ok`'s.
fn comment_start(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let blank = |i: usize| b.get(i).is_none_or(|c| matches!(c, b' ' | b'\t'));
    let (mut i, mut plain) = (0, false);
    while i < b.len() {
        match b[i] {
            b'#' if i > 0 && blank(i - 1) => return Some(i),
            b'"' | b'\'' if !plain => match string_end(b, i) {
                Some(end) => i = end,
                None => plain = true,
            },
            // A property (`!tag`, `&anchor`) stands before its value.
            b'&' | b'!' if !plain => {
                while !blank(i + 1) {
                    i += 1;
                }
            }
            b',' | b'[' | b']' | b'{' | b'}' => plain = false,
            // A key's: also right after a string (`"k":"v"`).
            b':' if !plain || blank(i + 1) => plain = false,
            b' ' | b'\t' => {}
            _ => plain = true,
        }
        i += 1;
    }
    None
}

/// The closing quote of the string that `b[open]` opens (`\"` and `''` close
/// none).
fn string_end(b: &[u8], open: usize) -> Option<usize> {
    let quote = b[open];
    let mut i = open + 1;
    while i < b.len() {
        match b[i] {
            b'\\' if quote == b'"' => i += 1,
            c if c == quote && quote == b'\'' && b.get(i + 1) == Some(&quote) => i += 1,
            c if c == quote => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// What `rest`, the bytes from offset `at` (after the last token) to the
/// line's end, says for `slots` slots.
fn said(rest: &str, at: usize, slots: usize) -> Said<'_> {
    match record(rest) {
        Some(r) if slots > 0 && [1, slots].contains(&r.items.len()) => Said::Record {
            body: at + r.body.start..at + r.body.end,
            items: r.items.into_iter().map(|i| &rest[i]).collect(),
        },
        None if !rest.contains('#') => Said::Nothing,
        _ => Said::Note,
    }
}

fn text_of(files: &dyn ProjectFiles, id: FileId) -> Option<&str> {
    files.file(id)?.text.as_deref().ok()
}

#[cfg(test)]
mod tests {
    use super::super::fake::{FakeModel, FakeTarget, Model};
    use super::super::steps;
    use super::*;
    use crate::files::MemFiles;
    use crate::report::{ReasonClass, Skip};

    const D: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// `ci.yml` holding the one line `  s: [<tokens>]<comment>`, `{D}` the
    /// digest.
    fn flow(tokens: &[&str], comment: &str) -> MemFiles {
        let line = format!("j:\n  s: [{}]{comment}\n", tokens.join(", "));
        MemFiles::new().run("ci.yml", &line.replace("{D}", D))
    }

    /// The model using each of `tokens` in `files`, in order; one starting
    /// with `!` (not written so) fails.
    fn uses(files: &MemFiles, tokens: &[&str]) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        for t in tokens {
            let token = t.trim_start_matches('!').replace("{D}", D);
            let mut at = m.site("ci.yml", &token);
            at.comment_ok = true; // the fake refuses one after a `[`
            if t.starts_with('!') {
                let why = Skip::new(ReasonClass::Policy, "unknown variable");
                m.use_err("image", at, "j", why, &[]);
            } else {
                let lit = m.lit(&at);
                m.use_ok("image", at, "j", vec![lit]);
            }
        }
        m.build()
    }

    /// What each use of `project` reads, and what the line of the first
    /// one says.
    fn read<'f>(
        files: &'f MemFiles,
        project: &Project<FakeTarget>,
    ) -> (Vec<Option<&'f str>>, Said<'f>) {
        let mut lines = Lines::new(&FakeModel::default(), project, files);
        let read = project.uses.iter().map(|u| lines.recorded(&u.at)).collect();
        let (_, first) = lines.lines.pop_first().expect("a line");
        (read, first.said)
    }

    const A: &str = "$R/a:$A@{D}";
    const B: &str = "$R/b:$B@{D}";
    const C: &str = "\"$C@{D}\"";
    const LIT: &str = "busybox:1.36";

    /// [`read`] over `[<tokens>]<comment>` with a use of every token.
    fn read_flow(tokens: &[&str], comment: &str) -> (Vec<Option<String>>, String) {
        let files = flow(tokens, comment);
        let project = uses(&files, tokens);
        let (read, said) = read(&files, &project);
        let read = read.into_iter().map(|r| r.map(str::to_owned)).collect();
        (read, format!("{said:?}"))
    }

    fn some(tags: &[&str]) -> Vec<Option<String>> {
        let tag = |t: &&str| (!t.is_empty()).then(|| t.to_string());
        tags.iter().map(tag).collect()
    }

    /// D624: a list names the slots in line order; a token naming its own
    /// tag is none.
    #[test]
    fn recorded_by_position() {
        let (read, _) = read_flow(&[A, LIT, B, C], "  # 1, 2,3");
        assert_eq!(read, some(&["1", "", "2", "3"]));
    }

    /// One item is every slot's tag, as before lists.
    #[test]
    fn recorded_single_for_every_slot() {
        let (read, _) = read_flow(&[A, B], "  # 1");
        assert_eq!(read, some(&["1", "1"]));
        let (read, _) = read_flow(&[A], "  # note  # 1");
        assert_eq!(read, some(&["1"]));
    }

    /// D624: a list of another length may be a note or name other images:
    /// read for none.
    #[test]
    fn recorded_none_on_count_mismatch() {
        for tokens in [&[A][..], &[A, B, C]] {
            let (read, said) = read_flow(tokens, "  # 1, 2");
            assert_eq!(read, vec![None; tokens.len()]);
            assert_eq!(said, "Note", "{tokens:?}");
        }
        let (read, said) = read_flow(&[A, B], "  # reviewed by me");
        assert_eq!((read, &*said), (some(&["", ""]), "Note"));
        let (read, said) = read_flow(&[A, B], "");
        assert_eq!((read, &*said), (some(&["", ""]), "Nothing"));
    }

    /// D635: a sentence ending in `#3` is a note, also where the token before
    /// it holds a `#`; a tag is a comment of its own, or follows two blanks
    /// as the tool appends it.
    #[test]
    fn issue_reference_is_a_note() {
        for comment in [
            "  # see issue #3",
            "  # pinned for CVE fix, see #3",
            " # see #3, 4",
            "  #note #3",
        ] {
            let (read, said) = read_flow(&[A], comment);
            assert_eq!((read, &*said), (some(&[""]), "Note"), "{comment}");
        }
        for comment in ["  # approved  # 1.0", " # 1.0", "  #1.0", "  # a #b  # 1.0"] {
            let (read, _) = read_flow(&[A], comment);
            assert_eq!(read, some(&["1.0"]), "{comment}");
        }
        // The `#` of another token starts no comment.
        for token in ["\"x#y\"", "x#y"] {
            let (read, _) = read_flow(&[A, token], " # 1.0");
            assert_eq!(read[0].as_deref(), Some("1.0"), "{token}");
        }
    }

    /// D635 (security review 2 N3): a `#` in a string of the line starts no
    /// comment, so the record after it is the first; a quote opens a string
    /// only where a value starts.
    #[test]
    fn hash_in_a_string_starts_no_comment() {
        for other in [
            "\"echo # hi\"",
            "'it''s # x'",
            "\"q\\\" # x\"",
            "{alias: \"y # z\"}",
            "{\"k # 1\":\"v # 2\"}",
            "!t \"x # 2\"",
            "&a 'x # 2'",
            "it's",
            "say \"hi",
        ] {
            let read = |comment: &str| {
                let files = flow(&[A, other], comment);
                let project = uses(&files, &[A]);
                let (read, said) = read(&files, &project);
                (read[0].map(str::to_owned), format!("{said:?}"))
            };
            assert_eq!(read(" # 1.0").0.as_deref(), Some("1.0"), "{other}");
            assert_eq!(read("  # 1.0").0.as_deref(), Some("1.0"), "{other}");
            let note = (None, "Note".to_string());
            assert_eq!(read(" # see #3"), note, "{other}");
        }
        // A quote inside a plain value opens nothing: the comment starts at
        // the first `#`, and `#3` ends its sentence.
        assert_eq!(record("], say \"x # y\" #3"), None);
        // Nothing but a string: no comment.
        assert_eq!(record(", \"x # 3\", 'y # 3'"), None);
    }

    /// D635: a line that ends inside a string holds no comment: its `# 0.9`
    /// is no record. A token that began on an earlier line says nothing about
    /// this one.
    #[test]
    fn string_at_the_line_end_is_no_record() {
        let of = |line_ok, start_ok| {
            let files = flow(&["\"x\n  y\"", A], ", \"K # 0.9\n  Y\"");
            let mut project = uses(&files, &["\"x\n  y\"", A]);
            project.uses[0].at.comment_ok = start_ok;
            project.uses[1].at.comment_ok = line_ok;
            let (read, said) = read(&files, &project);
            (read[1].map(str::to_owned), format!("{said:?}"))
        };
        assert_eq!(of(false, true), (None, "Note".to_string()));
        assert_eq!(of(true, false).0.as_deref(), Some("0.9"));
    }

    /// D624: without a slot nothing on the line takes a tag of a list.
    #[test]
    fn list_without_slots_is_a_note() {
        let (read, said) = read_flow(&["$R/a:$A", LIT], "  # do, not");
        assert_eq!((read, &*said), (some(&["", ""]), "Note"));
    }

    /// D623: the position does not move when a use fails in this run.
    #[test]
    fn slot_of_a_failed_use_counts() {
        let files = flow(&[A, B], "  # 1, 2");
        let project = uses(&files, &["!$R/a:$A@{D}", B]);
        assert_eq!(read(&files, &project).0, [Some("1"), Some("2")]);
    }

    /// D623: a token two jobs share (an anchor, a default) is one slot, and
    /// the model's order is not the line's.
    #[test]
    fn slot_shared_by_two_jobs_counts_once() {
        let files = flow(&[A, B], "  # 1, 2");
        let project = uses(&files, &[B, A, B]);
        assert_eq!(read(&files, &project).0, [Some("2"), Some("1"), Some("2")]);
    }

    /// D355: a block scalar's comment precedes its content, and its end is
    /// the start of the next line: it reads no neighbour's tag.
    #[test]
    fn block_scalar_reads_no_neighbour() {
        let token = B.replace("{D}", D);
        let block = format!("|\n    $R/a:$A@{D}\n");
        let text = format!("j:\n  image: {block}{token}  # 1\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let start = text.find('|').expect("the block");
        let value = format!("$R/a:$A@{D}\n");
        let span = start..start + block.len();
        for at in [
            Site::new(FileId(0), &text, 1, span, &value, false),
            m.site("ci.yml", &token),
        ] {
            let lit = m.lit(&at);
            m.use_ok("image", at, "j", vec![lit]);
        }
        let project = m.build();
        assert_eq!(read(&files, &project).0, [None, Some("1")]);
    }

    /// D624: equal tags are one tag.
    #[test]
    fn body_forms() {
        assert_eq!(body(&["1"]), "1");
        assert_eq!(body(&["1", "1", "1"]), "1");
        assert_eq!(body(&["1", "2"]), "1, 2");
        assert_eq!(body(&["1", "1", "2"]), "1, 1, 2");
    }

    /// A slot pinned before the run that recorded `item` and composes
    /// `composed` (empty: none); it writes nothing and is not current.
    fn old<'a>(item: &'a str, composed: &'a str) -> Slot<'a> {
        let tag = |t: &'a str| (!t.is_empty()).then_some(t);
        Slot {
            old: true,
            item: tag(item),
            composed: tag(composed),
            ..Slot::default()
        }
    }

    /// The slot `s` once a plan writes `tag` (its composed one).
    fn writes<'a>(tag: &'a str, s: Slot<'a>) -> Slot<'a> {
        Slot {
            write: Some(tag),
            composed: Some(tag),
            current: true,
            ..s
        }
    }

    /// §F.5: the comment after the run, per line.
    #[test]
    fn after_table() {
        let new = |tag| writes(tag, Slot::default());
        let ok = |item, composed| Slot {
            current: true,
            ..old(item, composed)
        };
        let bump = |tag, item| writes(tag, old(item, tag));
        let table: [(&str, &[Slot<'_>], bool, Option<&str>); 13] = [
            (
                "two new",
                &[new("2.4.1"), new("2.5.0")],
                false,
                Some("2.4.1, 2.5.0"),
            ),
            (
                "two new, equal",
                &[new("2.4.1"), new("2.4.1")],
                false,
                Some("2.4.1"),
            ),
            (
                "one of a shared tag",
                &[ok("3.12", "3.12"), bump("3.13", "3.12")],
                true,
                Some("3.12, 3.13"),
            ),
            (
                "beside a moved one",
                &[old("3.12", "3.12"), bump("3.14", "3.12")],
                true,
                Some("3.12, 3.14"),
            ),
            (
                "beside a blocked bump",
                &[old("3.12", "3.15"), bump("3.14", "3.13")],
                false,
                Some("3.12, 3.14"),
            ),
            (
                "equal again",
                &[bump("3.13", "3.12"), ok("3.13", "3.13")],
                false,
                Some("3.13"),
            ),
            (
                "a third joins",
                &[ok("3.12", "3.12"), ok("3.13", "3.13"), new("7")],
                false,
                Some("3.12, 3.13, 7"),
            ),
            (
                "no comment before",
                &[ok("", "3.12"), new("3.13")],
                false,
                Some("3.12, 3.13"),
            ),
            (
                "a word for all",
                &[ok("latest", "3"), bump("3.13", "latest")],
                true,
                None,
            ),
            (
                "a shared tag, blocked",
                &[old("3.12", "3.15"), bump("3.14", "3.12")],
                true,
                None,
            ),
            (
                "beside an unknown",
                &[old("", ""), new("3.13")],
                false,
                None,
            ),
            (
                "a note joined",
                &[ok("cache", "3.12"), new("3.13")],
                true,
                None,
            ),
            (
                "a note, use failed",
                &[old("cache", ""), new("3.13")],
                true,
                None,
            ),
        ];
        for (name, slots, single, want) in table {
            assert_eq!(after(slots, single).as_deref(), want, "{name}");
        }
    }

    /// The tag per slot (`n`) the comment `# <body>` records.
    fn read_back(body: &str, n: usize) -> Vec<String> {
        let line = format!("  # {body}");
        let items = record_in(&line).expect("a record").items;
        let items: Vec<String> = items.into_iter().map(|i| line[i].to_string()).collect();
        match &items[..] {
            [one] => vec![one.clone(); n],
            _ => items,
        }
    }

    /// Every vector of `n` of `choices`.
    fn vectors<T: Copy>(choices: &[T], n: usize) -> Vec<Vec<T>> {
        (0..n).fold(vec![Vec::new()], |all, _| {
            let more = |v: &Vec<T>| {
                let v = v.clone();
                (choices.iter()).map(move |c| [&v[..], &[*c]].concat())
            };
            all.iter().flat_map(more).collect()
        })
    }

    /// Property (D625): a slot that writes nothing keeps its item, over
    /// every record of up to three slots and every set of writers.
    #[test]
    fn after_changes_only_written_slots() {
        const TAGS: [&str; 2] = ["1", "2"];
        let mut slots = Vec::new();
        for item in TAGS {
            for composed in ["", "1", "2"] {
                slots.push(old(item, composed));
                slots.extend(TAGS.map(|tag| writes(tag, old(item, composed))));
            }
        }
        let mut kept = 0;
        for n in 1..=3 {
            for line in vectors(&slots, n) {
                let one = line.iter().all(|s| s.item == line[0].item);
                for single in [false, true].into_iter().take(1 + usize::from(one)) {
                    let Some(body) = after(&line, single) else {
                        assert!(single, "a list has a tag per slot: {line:?}");
                        continue;
                    };
                    for (tag, s) in read_back(&body, n).iter().zip(&line) {
                        assert_eq!(Some(&**tag), s.write.or(s.item), "{line:?}");
                        kept += usize::from(s.write.is_none());
                    }
                }
            }
        }
        assert!(kept > 1_000, "{kept}");
    }

    /// Property (D624, D625): the comment reads back as the tags written.
    #[test]
    fn after_round_trips() {
        for n in 1..=4 {
            for tags in vectors(&["1.0", "latest", "v2_x-3"], n) {
                let slots: Vec<Slot<'_>> =
                    tags.iter().map(|t| writes(t, Slot::default())).collect();
                let body = after(&slots, false).expect("every slot writes");
                assert_eq!(read_back(&body, n), tags);
                let equal = tags.iter().all(|t| *t == tags[0]);
                assert_eq!(body.contains(','), !equal, "{body}");
            }
        }
    }

    /// R6: 2 000 services on one line cost a bounded number of steps each.
    #[test]
    fn lines_index_linear() {
        const N: usize = 2_000;
        let tokens: Vec<String> = (0..N).map(|k| format!("$R/a{k}:$A@{D}")).collect();
        let tags = vec!["1.0"; N].join(", ");
        let text = format!("j:\n  s: [{}]  # {tags}\n", tokens.join(","));
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let mut start = text.find('$').expect("a token");
        for token in &tokens {
            let span = start..start + token.len();
            let at = Site::new(FileId(0), &text, 1, span, token, true);
            let lit = m.lit(&at);
            m.use_ok("image", at, "j", vec![lit]);
            start += token.len() + 1;
        }
        let project = m.build();
        steps::budget(4 * N);
        let (read, _) = read(&files, &project);
        steps::budget(usize::MAX);
        assert_eq!(read.iter().filter(|r| **r == Some("1.0")).count(), N);
    }
}

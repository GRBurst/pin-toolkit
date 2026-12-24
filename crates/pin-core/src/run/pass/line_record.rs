//! The comment ending a line of resolve-anyway pins (D623, D624): which
//! tokens of the line hold a record (its slots, told from the text alone)
//! and what the comment says for each. Reading goes through [`Lines`], so
//! every reader shares one rule.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::edit::record_in;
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
    /// The starts of the tokens holding a record (`Plugin::record_slot`),
    /// ascending, distinct: a token shared by jobs counts once, a token
    /// whose use failed counts too (the rule is textual, D623).
    slots: Vec<usize>,
    said: Said<'f>,
}

/// The comment ending a line, against its slots before the run (D624).
#[derive(Debug, PartialEq)]
pub(super) enum Said<'f> {
    Nothing,
    /// One tag for every slot, or one per slot in line order.
    Record {
        /// The items' range in the file, first to last.
        #[allow(dead_code)] // build-up: V1e1d.T7 (read at T10)
        body: Range<usize>,
        items: Vec<&'f str>,
    },
    /// Everything else, such as a list whose length is not the number of
    /// slots, or any comment on a line without slots: not read, never
    /// replaced.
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
        // Per line: the end of its last token, and its slots.
        let mut found: BTreeMap<LinePlace, (usize, Vec<usize>)> = BTreeMap::new();
        for u in &project.uses {
            #[cfg(test)]
            super::steps::tick();
            let (file, span) = (u.at.file, &u.at.span);
            let Some((text, token)) = text_of(files, file).zip(token(files, &u.at)) else {
                continue;
            };
            let index = index.entry(file).or_insert_with(|| LineIndex::new(text));
            let (end, slots) = found.entry((file, index.line_of(span.end))).or_default();
            *end = span.end.max(*end);
            if p.record_slot(token) {
                slots.push(span.start);
            }
        }
        let line = |((file, line), (end, mut slots)): (LinePlace, (usize, Vec<usize>))| {
            slots.sort_unstable();
            slots.dedup();
            let rest = text_of(files, file).zip(index[&file].line_end(line));
            let rest = rest.and_then(|(text, stop)| text.get(end..stop));
            // A lone `\r` ends the line too (as `Site::line_tag` reads it).
            let rest = rest.unwrap_or_default().split('\r').next();
            let said = said(rest.unwrap_or_default(), end, slots.len());
            ((file, line), Line { slots, said })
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
    pub(super) fn place(&self, at: &Site) -> Option<LinePlace> {
        token(self.files, at)?;
        let line = self.index.get(&at.file)?.line_of(at.span.end);
        Some((at.file, line))
    }

    fn line(&self, at: &Site) -> Option<&Line<'f>> {
        self.lines.get(&self.place(at)?)
    }

    /// The record of the line at `place` is a list, one tag per slot.
    pub(super) fn is_list(&self, place: &LinePlace) -> bool {
        let said = self.lines.get(place).map(|line| &line.said);
        matches!(said, Some(Said::Record { items, .. }) if items.len() > 1)
    }
}

/// The token at `at` as written; `None` for a block scalar, whose comment
/// precedes its content (D355).
fn token<'t>(files: &'t dyn ProjectFiles, at: &Site) -> Option<&'t str> {
    let token = text_of(files, at.file)?.get(at.span.clone())?;
    (!token.is_empty() && !token.starts_with(['|', '>'])).then_some(token)
}

/// What `rest`, the bytes from offset `at` (after the last token) to the
/// line's end, says for `slots` slots.
fn said(rest: &str, at: usize, slots: usize) -> Said<'_> {
    match record_in(rest) {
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
            let at = m.site("ci.yml", &token);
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
            let at = Site::new(FileId(0), &text, 1, span, token, false);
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

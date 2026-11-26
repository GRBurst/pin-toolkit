//! Origins (V §5.2): where each byte of a value comes from: the file
//! sites of literals, the definitions a value is read through, and the
//! computed parts. Pure; no feature gate. Built by readers from V1b on.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::report::Status;
pub use crate::report::{ReasonClass, Skip};

/// Index into the file table of a run (`run_project`: one entry per
/// physical file, in first-route order; on Unix two names of one file
/// share it, D291).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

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
}

/// Everything a reader found in one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project<T> {
    pub defs: Vec<Definition>,
    pub uses: Vec<Use<T>>,
    pub occurrences: Vec<Occurrence>,
    pub claimed: BTreeSet<(FileId, usize)>,
}

impl<T> Default for Project<T> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            uses: Vec::new(),
            occurrences: Vec::new(),
            claimed: BTreeSet::new(),
        }
    }
}

/// What to do about one use.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub status: Status,
    pub reason: Option<Skip>,
    pub edits: Vec<TextEdit>,
    pub comment: Option<String>,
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
// `inner` is read from T13 on; the allow goes with T13.
#[allow(dead_code)]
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

    /// The leaves depth-first, each with its place in `text()`; `via`
    /// outermost first.
    fn placed(&self) -> Vec<Placed<'_>> {
        let mut out = Vec::new();
        place(&self.parts, &mut Vec::new(), &mut 0, &None, &mut out);
        out
    }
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
            }],
            claimed: BTreeSet::from([(FileId(0), 3)]),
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
        assert_eq!(def.frozen.as_ref().map(|s| s.text.as_str()), Some("x"));
        let leaf = Leaf::Literal {
            at: &at,
            range: 0..4,
            text: "reg/",
            via: vec![def.id],
        };
        assert!(matches!(leaf, Leaf::Literal { text: "reg/", .. }));
        assert_eq!(Composed::default(), Composed { parts: vec![] });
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

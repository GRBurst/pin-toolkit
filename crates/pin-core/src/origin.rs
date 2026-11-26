//! Origins (V §5.2): where each byte of a value comes from: the file
//! sites of literals, the definitions a value is read through, and the
//! computed parts. Pure; no feature gate. Built by readers from V1b on.

use std::ops::Range;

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

#[cfg(test)]
mod tests {
    use super::*;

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

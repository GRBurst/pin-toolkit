//! The variable core of the pipeline model: the lexer, `Computed`, bindings,
//! scopes and `compose` (V §6.3-§6.6; D294, D316).
// D314: unused until `evaluate` calls it (T25 removes this line).
#![cfg_attr(not(test), allow(dead_code))]
// D314, test builds: the same pieces, unused outside the tests until T25.
#![cfg_attr(test, allow(dead_code))]

use std::collections::BTreeMap;
use std::ops::Range;

use pin_core::origin::Skip;

/// One token of a value: literal text, a variable (`name` is the NAME, `all`
/// the whole token), or an unsupported form (D294 (3)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    Lit(Range<usize>),
    Var {
        name: Range<usize>,
        all: Range<usize>,
    },
    Unsupported(Range<usize>),
}

/// Splits `s` into tokens. `$NAME` and `${NAME}` are variables; `%NAME%` is
/// one only with `percent` (definition values).
pub(crate) fn lex(s: &str, percent: bool) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut lit = 0;
    let mut i = 0;
    while i < s.len() {
        let tok = match s.as_bytes()[i] {
            b'$' => dollar(s, i),
            b'%' if percent => percent_var(s, i),
            _ => None,
        };
        match tok {
            Some((t, end)) => {
                if lit < i {
                    out.push(Tok::Lit(lit..i));
                }
                out.push(t);
                i = end;
                lit = end;
            }
            None => i += s[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    if lit < s.len() {
        out.push(Tok::Lit(lit..s.len()));
    }
    out
}

/// The end of the NAME (`[A-Za-z0-9_]+`) that starts at `from`.
fn name_end(s: &str, from: usize) -> usize {
    let n = s.as_bytes()[from..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    from + n
}

/// The token of a `$` at `i` and its end.
fn dollar(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let rest = &s[at..];
    if rest.starts_with('{') {
        let end = name_end(s, at + 1);
        if end > at + 1 && s[end..].starts_with('}') {
            let name = at + 1..end;
            return Some((
                Tok::Var {
                    name,
                    all: i..end + 1,
                },
                end + 1,
            ));
        }
        let end = s[i..].find('}').map_or(s.len(), |p| i + p + 1);
        return Some((Tok::Unsupported(i..end), end));
    }
    if rest.starts_with("[[") {
        let end = s[i..].find("]]").map_or(s.len(), |p| i + p + 2);
        return Some((Tok::Unsupported(i..end), end));
    }
    let end = name_end(s, at);
    if end > at {
        return Some((
            Tok::Var {
                name: at..end,
                all: i..end,
            },
            end,
        ));
    }
    let end = at + s[at..].chars().next().map_or(0, char::len_utf8);
    Some((Tok::Unsupported(i..end), end))
}

/// `%NAME%` at `i` and its end, or `None` when `%` is literal.
fn percent_var(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let end = name_end(s, at);
    (end > at && s[end..].starts_with('%')).then(|| {
        (
            Tok::Var {
                name: at..end,
                all: i..end + 1,
            },
            end + 1,
        )
    })
}

/// The values the run computes (`CI_*`, D294 (5)): a name maps to its text
/// or to the skip that explains why there is none.
#[derive(Clone, Debug, Default)]
pub struct Computed(BTreeMap<String, Result<String, Skip>>);

impl Computed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: Result<String, Skip>) -> Self {
        self.0.insert(name.to_string(), value);
        self
    }

    pub fn get(&self, name: &str) -> Option<Result<String, Skip>> {
        self.0.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::report::ReasonClass;

    #[test]
    fn lex_dollar_forms() {
        // a $X - ${Y} b
        assert_eq!(
            lex("a$X-${Y}b", false),
            [
                Tok::Lit(0..1),
                Tok::Var {
                    name: 2..3,
                    all: 1..3
                },
                Tok::Lit(3..4),
                Tok::Var {
                    name: 6..7,
                    all: 4..8
                },
                Tok::Lit(8..9),
            ]
        );
        // NAME keeps its digits
        assert_eq!(
            lex("$X1", false),
            [Tok::Var {
                name: 1..3,
                all: 0..3
            }]
        );
    }

    #[test]
    fn lex_percent_only_in_definitions() {
        assert_eq!(
            lex("%X%", true),
            [Tok::Var {
                name: 1..2,
                all: 0..3
            }]
        );
        assert_eq!(lex("%X%", false), [Tok::Lit(0..3)]);
    }

    #[test]
    fn lex_unsupported() {
        assert_eq!(lex("${X:-y}", false), [Tok::Unsupported(0..7)]);
        assert_eq!(lex("$$", false), [Tok::Unsupported(0..2)]);
        assert_eq!(lex("$[[ inputs.a ]]", false), [Tok::Unsupported(0..15)]);
        assert_eq!(lex("$", false), [Tok::Unsupported(0..1)]);
    }

    #[test]
    fn computed_get() {
        let c = Computed::new()
            .with("A", Ok("1".to_string()))
            .with("B", Err(Skip::new(ReasonClass::UnknownValue, "no")));
        assert_eq!(c.get("A"), Some(Ok("1".to_string())));
        assert!(matches!(c.get("B"), Some(Err(_))));
        assert_eq!(c.get("C"), None);
    }
}

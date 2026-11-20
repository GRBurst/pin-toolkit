//! Remembered remote-read answers as configuration (P §9.10 "Moving answers
//! into the configuration", D254): the string escapes, the TOML blocks, the
//! Home Manager module and the hint. One formatter for `state export` and
//! the hint (PD60); every string is escaped for its format, so the output
//! parses back to the same entries.

/// `s` as a TOML basic string, quotes included: `\\ \" \b \t \n \f \r`, and
/// `\uXXXX` for every other control character (D254).
#[cfg_attr(not(test), allow(dead_code))]
pub fn toml_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `s` as a Nix double-quoted string, quotes included: `\\ \" \${ \n \r \t`
/// (D254). Nix has no code-point escape, so other control characters must
/// not reach it: identities are printable (D251).
#[cfg_attr(not(test), allow(dead_code))]
pub fn nix_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Strings that need care in TOML or Nix (P §13.3 generator, D251:
    /// what an identity may hold, and a few controls TOML must escape).
    pub(crate) const TRICKY: &[&str] = &[
        "\"", "\\", "${x}", "$${y}", "\\${z}", "a\nb", "a\rb\tc", "ü/ä", "'", "$", "}", "",
    ];

    /// The Nix lexer's view of a double-quoted string body (test only):
    /// `\n`, `\r`, `\t` are controls, any other `\x` is `x`.
    pub(crate) fn nix_unescape(body: &str) -> String {
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(x) => out.push(x),
                None => panic!("a trailing backslash in {body:?}"),
            }
        }
        out
    }

    /// The body of a quoted string (the quotes stripped).
    fn body(quoted: &str) -> &str {
        quoted
            .strip_prefix('"')
            .and_then(|b| b.strip_suffix('"'))
            .unwrap_or_else(|| panic!("not quoted: {quoted:?}"))
    }

    /// No `${` that Nix would read as an interpolation, and no `"` that
    /// would end the string early.
    fn nix_body_is_inert(body: &str) -> bool {
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => return false,
                '$' if chars.peek() == Some(&'{') => return false,
                _ => {}
            }
        }
        true
    }

    #[test]
    fn toml_str_round_trips() {
        let extra = ["\u{1b}[31m", "\u{7f}", "\u{8}\u{c}", "a\u{0}b"];
        for s in TRICKY.iter().copied().chain(extra) {
            let text = format!("k = {}", toml_str(s));
            let table: toml::Table = toml::from_str(&text)
                .unwrap_or_else(|e| panic!("{s:?} gave unparsable {text:?}: {e}"));
            assert_eq!(table["k"].as_str(), Some(s), "{text:?}");
            assert!(!text.chars().any(char::is_control), "{text:?}");
        }
    }

    #[test]
    fn nix_str_escapes() {
        for s in TRICKY {
            let quoted = nix_str(s);
            let b = body(&quoted);
            assert_eq!(nix_unescape(b), *s, "{quoted:?}");
            assert!(nix_body_is_inert(b), "unescaped ${{ or quote: {quoted:?}");
        }
        assert_eq!(nix_str("${x}"), r#""\${x}""#);
        assert_eq!(nix_str("$${y}"), r#""$\${y}""#);
        assert_eq!(nix_str("a\\b\"c\nd"), r#""a\\b\"c\nd""#);
    }
}

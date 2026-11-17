//! Untrusted text on a terminal (review M5 P1, L1). Repository content and
//! server answers reach the human report, stderr and debug lines; they must
//! not drive the terminal (ESC and OSC sequences, BEL), forge lines (CR,
//! LF) or reorder what is shown (bidi overrides).

use std::borrow::Cow;

/// A character a terminal acts on or hides: every control character (C0
/// with tab, CR and LF; DEL; C1) and every [`is_invisible_format`]
/// character.
pub fn is_unsafe(c: char) -> bool {
    c.is_control() || is_invisible_format(c)
}

/// `s` for human output: each [`is_unsafe`] character as its visible
/// `\u{…}` escape (ESC as `\u{1b}`, LF as `\u{a}`), everything else
/// unchanged. Plain text is borrowed.
pub fn escape(s: &str) -> Cow<'_, str> {
    if !s.chars().any(is_unsafe) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if is_unsafe(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// `s` for a debug line: each [`is_unsafe`] character as `?`.
pub fn neutralise(s: &str) -> Cow<'_, str> {
    if !s.chars().any(is_unsafe) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(
        s.chars()
            .map(|c| if is_unsafe(c) { '?' } else { c })
            .collect(),
    )
}

/// Bidi controls and the other invisible format characters (Unicode
/// `Cf`) a terminal would act on or hide: the soft hyphen, the Arabic
/// letter mark, the zero-width and directional marks, the bidi embeddings,
/// overrides and isolates, the invisible operators, the BOM and the
/// interlinear annotation controls.
pub fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_table() {
        for (input, want) in [
            ("alpine:3.20", "alpine:3.20"),
            ("", ""),
            ("é ü 漢 \\x", "é ü 漢 \\x"),
            (
                "evil\x1b]0;PWNED\x07.example",
                "evil\\u{1b}]0;PWNED\\u{7}.example",
            ),
            ("a\nb\r\tc", "a\\u{a}b\\u{d}\\u{9}c"),
            ("del\x7f c1\u{9b}", "del\\u{7f} c1\\u{9b}"),
            ("rlo\u{202e}txt", "rlo\\u{202e}txt"),
            ("iso\u{2066}x\u{2069}", "iso\\u{2066}x\\u{2069}"),
        ] {
            assert_eq!(escape(input), want, "{input:?}");
        }
        assert!(matches!(escape("plain"), Cow::Borrowed(_)));
    }

    #[test]
    fn neutralise_table() {
        for (input, want) in [
            ("a\nb\x1b]0;x\x07", "a?b?]0;x?"),
            ("plain é \\u{1b}", "plain é \\u{1b}"),
            ("\r\t\u{85}\u{202e}\u{2066}", "?????"),
        ] {
            assert_eq!(neutralise(input), want, "{input:?}");
        }
    }
}

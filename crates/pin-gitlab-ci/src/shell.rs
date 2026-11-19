//! POSIX-subset tokenizer for `script:` lines (M7 §F.6): words with their
//! byte ranges and shape, command splitting, comments, redirections.

/// How a word is written: `Plain` (no quoting), `Quoted` (one whole quoted
/// run, value = inner text), `Complex` (anything else).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Plain,
    Quoted,
    Complex,
}

/// One shell word: `s[start..end]` is its raw text, `value` the decoded text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Word {
    pub start: usize,
    pub end: usize,
    pub value: String,
    pub shape: Shape,
}

/// The commands of one script line plus whether the scan stopped early
/// (heredoc).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Script {
    pub commands: Vec<Vec<Word>>,
    pub truncated: bool,
}

/// The character at byte `pos`, if any.
fn at(s: &str, pos: usize) -> Option<char> {
    s.get(pos..).and_then(|r| r.chars().next())
}

/// Shape of a raw word: `Plain` without `'`, `"`, `\`; `Quoted` for one
/// whole `'…'` or `"…"` run (no inner quote, no `\` inside `"…"`); else
/// `Complex`.
pub(crate) fn shape_of(raw: &str) -> Shape {
    if !raw.contains(['\'', '"', '\\']) {
        return Shape::Plain;
    }
    if let Some(q) = raw.chars().next().filter(|q| *q == '\'' || *q == '"') {
        let inner = &raw[1..];
        if let Some(body) = inner.strip_suffix(q) {
            let bad = body.contains(q) || (q == '"' && body.contains('\\'));
            if !bad {
                return Shape::Quoted;
            }
        }
    }
    Shape::Complex
}

fn end_command(out: &mut Script, cmd: &mut Vec<Word>) {
    if !cmd.is_empty() {
        out.commands.push(std::mem::take(cmd));
    }
}

/// Byte position after the character at `p` (`p` itself at the end).
fn skip_char(s: &str, p: usize) -> usize {
    p + at(s, p).map_or(0, char::len_utf8)
}

/// After a `'`-quote opened before `p`: the position after its closer.
fn after_single(s: &str, p: usize) -> usize {
    s[p..].find('\'').map_or(s.len(), |i| p + i + 1)
}

/// Nesting budget of `"…"`, `$(…)` and `${…}` inside each other: deeper input
/// is treated as unterminated (fail safe; bounds the recursion).
const MAX_NEST: usize = 32;

/// `p` is after `` ` ``: the position after the next unescaped backquote
/// (`None`: unterminated).
fn skip_backquote(s: &str, mut p: usize) -> Option<usize> {
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '`' => return Some(p),
            '\\' => p = skip_char(s, p),
            _ => {}
        }
    }
    None
}

/// `p` is after `"`: the position after the closing quote, skipping
/// `$(…)`, `${…}` and backquotes inside it (`None`: unterminated or nested
/// deeper than `MAX_NEST`; `lvl` is the nesting so far).
fn skip_dq(s: &str, mut p: usize, lvl: usize) -> Option<usize> {
    if lvl > MAX_NEST {
        return None;
    }
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '"' => return Some(p),
            '\\' => p = skip_char(s, p),
            '$' => p = skip_dollar(s, p, lvl + 1, true)?,
            '`' => p = skip_backquote(s, p)?,
            _ => {}
        }
    }
    None
}

/// `p` is after a `$`: skips a following `(…)` or `{…}`, else nothing.
/// `in_dq`: the `$` is inside `"…"`, where a `'` in `${…}` is literal.
fn skip_dollar(s: &str, p: usize, lvl: usize, in_dq: bool) -> Option<usize> {
    match at(s, p) {
        Some('(') => skip_cmd_subst(s, p + 1, lvl),
        Some('{') => skip_brace(s, p + 1, lvl, in_dq),
        _ => Some(p),
    }
}

/// `p` is after `$(`: the position after the matching `)`, quote-aware.
fn skip_cmd_subst(s: &str, mut p: usize, lvl: usize) -> Option<usize> {
    if lvl > MAX_NEST {
        return None;
    }
    let mut depth = 1usize;
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(p);
                }
            }
            '\'' => p = after_single(s, p),
            '"' => p = skip_dq(s, p, lvl + 1)?,
            '`' => p = skip_backquote(s, p)?,
            '\\' => p = skip_char(s, p),
            _ => {}
        }
    }
    None
}

/// `p` is after `${`: the position after the matching `}`, quote-aware.
fn skip_brace(s: &str, mut p: usize, lvl: usize, in_dq: bool) -> Option<usize> {
    if lvl > MAX_NEST {
        return None;
    }
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '}' => return Some(p),
            '\'' if !in_dq => p = after_single(s, p),
            '"' => p = skip_dq(s, p, lvl + 1)?,
            '`' => p = skip_backquote(s, p)?,
            '\\' => p = skip_char(s, p),
            '$' => p = skip_dollar(s, p, lvl + 1, in_dq)?,
            _ => {}
        }
    }
    None
}

/// `p` is after `$'`: ANSI-C text up to its closing `'` (`\x` escapes, `\'`
/// does not close). Returns the position after the closer and the decoded text.
fn ansi_c(s: &str, mut p: usize) -> (usize, String) {
    let mut out = String::new();
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '\'' => return (p, out),
            '\\' => {
                if let Some(n) = at(s, p) {
                    p += n.len_utf8();
                    match n {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        '\'' | '\\' => out.push(n),
                        _ => {
                            out.push('\\');
                            out.push(n);
                        }
                    }
                }
            }
            _ => out.push(c),
        }
    }
    (s.len(), out)
}

/// Length of a `\`+newline (or `\`+`\r\n`) line continuation at `pos`.
fn continuation(s: &str, pos: usize) -> Option<usize> {
    let r = s.get(pos..)?;
    if r.starts_with("\\\n") {
        Some(2)
    } else if r.starts_with("\\\r\n") {
        Some(3)
    } else {
        None
    }
}

/// Position after the blanks and line continuations at `p`.
fn skip_blanks(s: &str, mut p: usize) -> usize {
    loop {
        match at(s, p) {
            Some(' ' | '\t' | '\r') => p += 1,
            _ => match continuation(s, p) {
                Some(n) => p += n,
                None => return p,
            },
        }
    }
}

/// A character that ends a word.
fn ends_word(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
    )
}

/// Reads the word starting at `start` (not a blank or newline). A word with
/// an unterminated or too deeply nested expansion is `Complex`.
fn read_word(s: &str, start: usize) -> Word {
    let mut value = String::new();
    let mut pos = start;
    let mut bad = false;
    // An expansion at `pos` (`$(`, `${`, backquote) copied into the value;
    // when unterminated it swallows the rest of the text and marks the word.
    let mut expansion = |value: &mut String, pos: &mut usize, end: Option<usize>| {
        let end = end.unwrap_or_else(|| {
            bad = true;
            s.len()
        });
        value.push_str(&s[*pos..end]);
        *pos = end;
    };
    while let Some(c) = at(s, pos) {
        match c {
            c if ends_word(c) => break,
            '\'' => {
                pos += 1;
                match s[pos..].find('\'') {
                    Some(i) => {
                        value.push_str(&s[pos..pos + i]);
                        pos += i + 1;
                    }
                    None => {
                        value.push_str(&s[pos..]);
                        pos = s.len();
                    }
                }
            }
            '"' => {
                pos += 1;
                while let Some(ch) = at(s, pos) {
                    match ch {
                        '"' => {
                            pos += 1;
                            break;
                        }
                        '\\' => {
                            pos += 1;
                            match at(s, pos) {
                                Some('\n') => pos += 1,
                                Some(n @ ('$' | '`' | '"' | '\\')) => {
                                    value.push(n);
                                    pos += n.len_utf8();
                                }
                                _ => value.push('\\'),
                            }
                        }
                        '$' if matches!(at(s, pos + 1), Some('(' | '{')) => {
                            let end = skip_dollar(s, pos + 1, 0, true);
                            expansion(&mut value, &mut pos, end);
                        }
                        '`' => {
                            let end = skip_backquote(s, pos + 1);
                            expansion(&mut value, &mut pos, end);
                        }
                        _ => {
                            value.push(ch);
                            pos += ch.len_utf8();
                        }
                    }
                }
            }
            '\\' if continuation(s, pos).is_some() => {
                // A continuation before the end of the word joins its parts; a
                // trailing one is left to the caller (it is a blank).
                let mut after = pos;
                while let Some(n) = continuation(s, after) {
                    after += n;
                }
                if at(s, after).is_none_or(ends_word) {
                    break;
                }
                pos = after;
            }
            '\\' => {
                pos += 1;
                if let Some(n) = at(s, pos) {
                    value.push(n);
                    pos += n.len_utf8();
                }
            }
            '$' => match at(s, pos + 1) {
                Some('\'') => {
                    let (end, dec) = ansi_c(s, pos + 2);
                    value.push_str(&dec);
                    pos = end;
                }
                Some('(' | '{') => {
                    let end = skip_dollar(s, pos + 1, 0, false);
                    expansion(&mut value, &mut pos, end);
                }
                _ => {
                    value.push('$');
                    pos += 1;
                }
            },
            '`' => {
                let end = skip_backquote(s, pos + 1);
                expansion(&mut value, &mut pos, end);
            }
            _ => {
                value.push(c);
                pos += c.len_utf8();
            }
        }
    }
    let raw = &s[start..pos];
    Word {
        start,
        end: pos,
        value,
        shape: if bad { Shape::Complex } else { shape_of(raw) },
    }
}

/// Drops the word directly before the operator at `op` when it is an
/// all-digit file descriptor (`2>err`; `2 > err` keeps the `2`).
fn drop_fd(cmd: &mut Vec<Word>, op: usize) {
    let fd = cmd.last().is_some_and(|last| {
        last.end == op
            && last.shape == Shape::Plain
            && !last.value.is_empty()
            && last.value.bytes().all(|b| b.is_ascii_digit())
    });
    if fd {
        cmd.pop();
    }
}

/// Handles the redirection operator at `pos` (`<<<`, `&>`, `>>`, …): drops
/// it, its fd word and the target word. Returns the position after the target.
fn redirection(s: &str, cmd: &mut Vec<Word>, pos: usize) -> usize {
    const OPS: &[&str] = &["<<<", "&>>", "&>", "<>", "<&", ">>", ">&", ">|", "<", ">"];
    let len = OPS
        .iter()
        .find(|op| s[pos..].starts_with(**op))
        .map_or(1, |op| op.len());
    drop_fd(cmd, pos);
    let mut p = skip_blanks(s, pos + len);
    if at(s, p).is_some_and(|c| !"\n;&|()<>".contains(c)) {
        p = read_word(s, p).end;
    }
    p
}

/// Tokenizes a script line into commands of words: blanks, newlines,
/// operators (`;` `&` `|` `(` `)`, so `&&`, `||`, `|&`, `;;` too), `#`
/// comments and redirections (dropped with their target); a heredoc
/// (`<<`, `<<-`) ends the scan with `truncated`.
pub(crate) fn tokenize(s: &str) -> Script {
    let mut out = Script::default();
    let mut cmd: Vec<Word> = Vec::new();
    let mut pos = 0;
    while let Some(c) = at(s, pos) {
        match c {
            ' ' | '\t' | '\r' => pos += 1,
            '\\' if continuation(s, pos).is_some() => pos = skip_blanks(s, pos),
            '<' | '>' => {
                if s[pos..].starts_with("<<") && !s[pos..].starts_with("<<<") {
                    drop_fd(&mut cmd, pos);
                    out.truncated = true;
                    break;
                }
                pos = redirection(s, &mut cmd, pos);
            }
            '&' if at(s, pos + 1) == Some('>') => pos = redirection(s, &mut cmd, pos),
            '\n' | ';' | '&' | '|' | '(' | ')' => {
                end_command(&mut out, &mut cmd);
                pos += 1;
            }
            '#' => pos = s[pos..].find('\n').map_or(s.len(), |i| pos + i),
            _ => {
                let w = read_word(s, pos);
                pos = w.end;
                cmd.push(w);
            }
        }
    }
    end_command(&mut out, &mut cmd);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (raw, value, shape) of every word, flattened over the commands.
    fn words_of(s: &str) -> Vec<(String, String, Shape)> {
        tokenize(s)
            .commands
            .into_iter()
            .flatten()
            .map(|w| (s[w.start..w.end].to_string(), w.value, w.shape))
            .collect()
    }

    fn row(raw: &str, value: &str, shape: Shape) -> (String, String, Shape) {
        (raw.to_string(), value.to_string(), shape)
    }

    #[test]
    fn words_table() {
        use Shape::{Complex, Plain, Quoted};
        let w1 = words_of("helm install r oci://h.io/c");
        assert_eq!(
            w1,
            vec![
                row("helm", "helm", Plain),
                row("install", "install", Plain),
                row("r", "r", Plain),
                row("oci://h.io/c", "oci://h.io/c", Plain),
            ],
            "W1"
        );
        assert_eq!(
            words_of("a  b\tc"),
            vec![
                row("a", "a", Plain),
                row("b", "b", Plain),
                row("c", "c", Plain)
            ],
            "W2"
        );
        assert_eq!(words_of("'a b'"), vec![row("'a b'", "a b", Quoted)], "W3");
        assert_eq!(
            words_of("\"a b\""),
            vec![row("\"a b\"", "a b", Quoted)],
            "W4"
        );
        assert_eq!(
            words_of("'a\\b'"),
            vec![row("'a\\b'", "a\\b", Quoted)],
            "W5"
        );
        assert_eq!(
            words_of("\"a\\\"b\""),
            vec![row("\"a\\\"b\"", "a\"b", Complex)],
            "W6"
        );
        assert_eq!(words_of("a\\ b"), vec![row("a\\ b", "a b", Complex)], "W7");
        assert_eq!(words_of("\"a\"b"), vec![row("\"a\"b", "ab", Complex)], "W8");
        assert_eq!(
            words_of("--version=1.2.3"),
            vec![row("--version=1.2.3", "--version=1.2.3", Plain)],
            "W12"
        );
        assert_eq!(
            words_of("'unterminated"),
            vec![row("'unterminated", "unterminated", Complex)],
            "W14"
        );
    }

    #[test]
    fn expansions_table() {
        use Shape::{Complex, Plain, Quoted};
        assert_eq!(words_of("$X"), vec![row("$X", "$X", Plain)], "W9");
        assert_eq!(
            words_of("${X}/c"),
            vec![row("${X}/c", "${X}/c", Plain)],
            "W9"
        );
        assert_eq!(
            words_of("$(echo a b)x"),
            vec![row("$(echo a b)x", "$(echo a b)x", Plain)],
            "W10"
        );
        assert_eq!(
            words_of("`echo a b`"),
            vec![row("`echo a b`", "`echo a b`", Plain)],
            "W11"
        );
        assert_eq!(
            words_of("\"oci://$R/c\""),
            vec![row("\"oci://$R/c\"", "oci://$R/c", Quoted)],
            "W13"
        );
        assert_eq!(
            words_of("$'a\\'b c'"),
            vec![row("$'a\\'b c'", "a'b c", Complex)],
            "W15"
        );
        assert_eq!(
            words_of("${X:-\"}\"}/c"),
            vec![row("${X:-\"}\"}/c", "${X:-\"}\"}/c", Complex)],
            "W16"
        );
    }

    /// The words of each command, as values.
    fn commands_of(s: &str) -> Vec<Vec<String>> {
        tokenize(s)
            .commands
            .into_iter()
            .map(|c| c.into_iter().map(|w| w.value).collect())
            .collect()
    }

    fn cmds(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|r| r.iter().map(|w| w.to_string()).collect())
            .collect()
    }

    #[test]
    fn commands_table() {
        assert_eq!(commands_of("a; b"), cmds(&[&["a"], &["b"]]), "C1");
        assert_eq!(
            commands_of("a && b || c"),
            cmds(&[&["a"], &["b"], &["c"]]),
            "C2"
        );
        assert_eq!(
            commands_of("a | b |& c"),
            cmds(&[&["a"], &["b"], &["c"]]),
            "C3"
        );
        assert_eq!(commands_of("a & b"), cmds(&[&["a"], &["b"]]), "C4");
        assert_eq!(
            commands_of("(a) && { b; }"),
            cmds(&[&["a"], &["{", "b"], &["}"]]),
            "C5"
        );
        assert_eq!(commands_of("a#b c # d"), cmds(&[&["a#b", "c"]]), "C6");
        assert_eq!(commands_of("a \\\n  b"), cmds(&[&["a", "b"]]), "C7");
        assert_eq!(commands_of("a\nb"), cmds(&[&["a"], &["b"]]), "C8");
    }

    #[test]
    fn commands_roundtrip_generated() {
        let seps = [" ", "  ", "\t", " \\\n  ", " \\\r\n ", "\r ", " \r"];
        let joins = [
            "; ", " && ", " || ", " | ", "\n", ";", "&&", "||", "|", "&", "\r\n", ";\n", "(", ")",
        ];
        let redirs = [
            "> out",
            "2>err",
            "<<< x",
            "&>log",
            "2>&1",
            ">out",
            ">>out",
            ">>  out",
            ">|out",
            "<&3",
            "&>>log",
            ">/dev/null",
            ">\\\n out",
            ">>\\\r\n out",
            "<in",
        ];
        for (text, expected) in generated(7, 600, WORD_POOL, &seps, &joins, &redirs) {
            let got: Vec<Vec<(String, String)>> = tokenize(&text)
                .commands
                .into_iter()
                .map(|c| {
                    c.into_iter()
                        .map(|w| (text[w.start..w.end].to_string(), w.value))
                        .collect()
                })
                .collect();
            assert_eq!(got, expected, "script {text:?}");
        }
    }

    #[test]
    fn redirections_table() {
        assert_eq!(commands_of("a > out b"), cmds(&[&["a", "b"]]), "C9");
        assert_eq!(commands_of("a 2>err b"), cmds(&[&["a", "b"]]), "C10");
        assert_eq!(commands_of("a <<< \"x\" b"), cmds(&[&["a", "b"]]), "C11");
        let heredoc = tokenize("cat <<EOF\nhelm install r oci://h.io/c\nEOF");
        assert_eq!(
            commands_of("cat <<EOF\nhelm install r oci://h.io/c\nEOF"),
            cmds(&[&["cat"]]),
            "C12"
        );
        assert!(heredoc.truncated, "C12 truncated");
        let dash = tokenize("a <<-EOF");
        assert_eq!(commands_of("a <<-EOF"), cmds(&[&["a"]]), "C13");
        assert!(dash.truncated, "C13 truncated");
        assert_eq!(commands_of("a &>log b"), cmds(&[&["a", "b"]]), "C14");
        assert_eq!(commands_of("a 2 > err b"), cmds(&[&["a", "2", "b"]]), "C15");
    }

    #[test]
    fn newline_and_blank_split_commands() {
        let s = tokenize("a b\n c\n\n");
        assert_eq!(s.commands.len(), 2);
        assert!(!s.truncated);
    }

    #[test]
    fn deep_nesting_is_bounded() {
        const N: usize = 100_000;
        let chart = "oci://h.io/c";
        for text in [
            "${".repeat(N),
            "\"$(".repeat(N),
            "$(".repeat(N),
            "\"${".repeat(N),
            "`".repeat(N) + "$(",
            format!("helm pull {chart}{}", "${".repeat(N)),
            format!("helm pull \"{chart}{}", "$(\"".repeat(N)),
        ] {
            let script = tokenize(&text);
            let last = script.commands.iter().flatten().last().expect("a word");
            assert_eq!(
                last.shape,
                Shape::Complex,
                "{}",
                &text[..text.len().min(40)]
            );
            assert_eq!(last.end, text.len());
        }
        // Moderate nesting still parses.
        let nested = "\"$(echo \"$(echo \"${X}\")\")\"/c";
        assert_eq!(words_of(nested).len(), 1);
    }

    #[test]
    fn unterminated_expansion_is_complex() {
        use Shape::Complex;
        assert_eq!(
            words_of("\"a$(b\""),
            vec![row("\"a$(b\"", "a$(b\"", Complex)],
            "L1 $("
        );
        assert_eq!(
            words_of("\"pull `--version\""),
            vec![row("\"pull `--version\"", "pull `--version\"", Complex)],
            "L1 backquote"
        );
        assert_eq!(
            words_of("\"a${b\""),
            vec![row("\"a${b\"", "a${b\"", Complex)],
            "L1 brace"
        );
        for raw in ["a$(b", "a${b", "a`b", "$(b c"] {
            let got = words_of(raw);
            assert_eq!(got.len(), 1, "{raw}");
            assert_eq!(got[0].2, Complex, "{raw}");
        }
    }

    #[test]
    fn continuations_table() {
        use Shape::{Complex, Plain};
        // M3: the target after a redirection operator stays its target.
        assert_eq!(commands_of("a > \\\n out b"), cmds(&[&["a", "b"]]), "M3");
        assert_eq!(
            commands_of("a >\\\nout b"),
            cmds(&[&["a", "b"]]),
            "M3 glued"
        );
        assert_eq!(
            commands_of("a > \\\r\n out b"),
            cmds(&[&["a", "b"]]),
            "M3 crlf"
        );
        // L2: `\`+newline inside "…" is removed.
        assert_eq!(
            words_of("\"a\\\nb\""),
            vec![row("\"a\\\nb\"", "ab", Complex)],
            "L2"
        );
        // L3: `\`+CRLF is a continuation too.
        assert_eq!(
            commands_of("helm pull oci://h.io/c \\\r\n --version 1.0.0"),
            cmds(&[&["helm", "pull", "oci://h.io/c", "--version", "1.0.0"]]),
            "L3"
        );
        assert_eq!(
            words_of("a\\\r\nb"),
            vec![row("a\\\r\nb", "ab", Complex)],
            "L3 inside a word"
        );
        // L4: a trailing continuation is not part of the word.
        assert_eq!(
            words_of("oci://h.io/c\\\n  --version 1"),
            vec![
                row("oci://h.io/c", "oci://h.io/c", Plain),
                row("--version", "--version", Plain),
                row("1", "1", Plain)
            ],
            "L4"
        );
        assert_eq!(
            words_of("oci://h.io/c\\\n\\\n"),
            vec![row("oci://h.io/c", "oci://h.io/c", Plain)],
            "L4 twice at the end"
        );
        assert_eq!(
            words_of("a\\\nb"),
            vec![row("a\\\nb", "ab", Complex)],
            "L4 joins"
        );
    }

    #[test]
    fn single_quote_in_brace_inside_dq_is_literal() {
        // L5: `'` does not open a quote in `"${…}"` (it does in `${…}`).
        assert_eq!(
            commands_of("\"${X:-it's}\" ; helm pull oci://h.io/c"),
            cmds(&[&["${X:-it's}"], &["helm", "pull", "oci://h.io/c"]]),
            "L5"
        );
        assert_eq!(
            commands_of("${X:-'}'} ; b"),
            cmds(&[&["${X:-'}'}"], &["b"]]),
            "outside dq"
        );
    }

    #[test]
    fn every_redirection_operator_drops_its_target() {
        for op in [
            "<<<", "&>>", "&>", "<>", "<&", ">>", ">&", ">|", "<", ">", "2>", "2>>", "2>&", "2<&",
            "1>|", "3<>",
        ] {
            for text in [
                format!("a {op} out b"),
                format!("a {op}out b"),
                format!("a {op}\\\n out b"),
            ] {
                assert_eq!(commands_of(&text), cmds(&[&["a", "b"]]), "{text:?}");
            }
        }
        assert_eq!(commands_of("a 2>&1 b"), cmds(&[&["a", "b"]]));
        assert_eq!(commands_of("a >|out; b"), cmds(&[&["a"], &["b"]]));
        assert_eq!(commands_of("a <&3 b"), cmds(&[&["a", "b"]]));
    }

    #[test]
    fn terminators_and_escapes() {
        use Shape::{Complex, Plain};
        // `\r` ends a word (and is a blank).
        assert_eq!(
            words_of("a\r\nb"),
            vec![row("a", "a", Plain), row("b", "b", Plain)],
            "CR"
        );
        assert_eq!(
            commands_of("a\r\nb\rc"),
            cmds(&[&["a"], &["b", "c"]]),
            "CR cmds"
        );
        // An escaped backquote does not close the backquote.
        assert_eq!(
            words_of("`a\\`b` c"),
            vec![row("`a\\`b`", "`a\\`b`", Complex), row("c", "c", Plain)],
            "backquote escape"
        );
        assert_eq!(
            words_of("\"`a\\`b`\" c"),
            vec![row("\"`a\\`b`\"", "`a\\`b`", Complex), row("c", "c", Plain)],
            "backquote escape in dq"
        );
    }

    #[test]
    fn glued_and_quoted_operators() {
        assert_eq!(commands_of("a;b"), cmds(&[&["a"], &["b"]]));
        assert_eq!(commands_of("a&&b||c"), cmds(&[&["a"], &["b"], &["c"]]));
        assert_eq!(commands_of("a|b"), cmds(&[&["a"], &["b"]]));
        assert_eq!(commands_of("a>b c"), cmds(&[&["a", "c"]]));
        assert_eq!(commands_of("a<b c"), cmds(&[&["a", "c"]]));
        assert_eq!(commands_of("(a)b"), cmds(&[&["a"], &["b"]]));
        assert_eq!(
            commands_of("\"a;b\" 'c # d' e"),
            cmds(&[&["a;b", "c # d", "e"]])
        );
        assert_eq!(commands_of("\"<<EOF\" x"), cmds(&[&["<<EOF", "x"]]));
        assert!(!tokenize("\"<<EOF\" x").truncated);
        assert_eq!(
            commands_of("echo $((1<<2)) x"),
            cmds(&[&["echo", "$((1<<2))", "x"]])
        );
        assert_eq!(commands_of("é;世界 x"), cmds(&[&["é"], &["世界", "x"]]));
        assert_eq!(commands_of("a #é\nb"), cmds(&[&["a"], &["b"]]));
    }

    /// Fixed-seed LCG of §G.4 (seed 7): `x = x * 6364136223846793005 + 1442695040888963407`.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    /// A generated script and its expected (raw, value) commands.
    type Generated = (String, Vec<Vec<(String, String)>>);

    /// Random scripts: 1–4 commands of 1–6 words drawn from `pool`
    /// (raw, decoded), joined by `seps` (blanks) and `joins` (command ends).
    /// Returns the script text and the expected (raw, value) commands.
    fn generated(
        seed: u64,
        count: usize,
        pool: &[(&str, &str)],
        seps: &[&str],
        joins: &[&str],
        redirs: &[&str],
    ) -> Vec<Generated> {
        let mut rng = Lcg(seed);
        (0..count)
            .map(|_| {
                let ncmd = 1 + rng.next(4);
                let mut text = String::new();
                let mut cmds = Vec::new();
                for c in 0..ncmd {
                    if c > 0 {
                        text.push_str(joins[rng.next(joins.len())]);
                    }
                    let nw = 1 + rng.next(6);
                    let mut cmd = Vec::new();
                    for w in 0..nw {
                        if w > 0 {
                            text.push_str(seps[rng.next(seps.len())]);
                            if !redirs.is_empty() && rng.next(3) == 0 {
                                text.push_str(redirs[rng.next(redirs.len())]);
                                text.push_str(seps[rng.next(seps.len())]);
                            }
                        }
                        let (raw, val) = pool[rng.next(pool.len())];
                        text.push_str(raw);
                        cmd.push((raw.to_string(), val.to_string()));
                    }
                    cmds.push(cmd);
                }
                (text, cmds)
            })
            .collect()
    }

    const WORD_POOL: &[(&str, &str)] = &[
        ("a", "a"),
        ("helm", "helm"),
        ("oci://h.io/c", "oci://h.io/c"),
        ("'a b'", "a b"),
        ("\"a b\"", "a b"),
        ("'a\\b'", "a\\b"),
        ("\"a\\\"b\"", "a\"b"),
        ("a\\ b", "a b"),
        ("\"a\"b", "ab"),
        ("--version=1.2.3", "--version=1.2.3"),
        ("$X", "$X"),
        ("${X}/c", "${X}/c"),
        ("$(echo a b)x", "$(echo a b)x"),
        ("`echo a b`", "`echo a b`"),
        ("\"oci://$R/c\"", "oci://$R/c"),
        ("$'a\\'b c'", "a'b c"),
        ("${X:-\"}\"}/c", "${X:-\"}\"}/c"),
        ("\"a;b\"", "a;b"),
        ("\"a|b&c\"", "a|b&c"),
        ("'#x'", "#x"),
        ("'a # b'", "a # b"),
        ("\"<<EOF\"", "<<EOF"),
        ("a#b", "a#b"),
        ("é", "é"),
        ("世界", "世界"),
        ("--ver\u{301}sion", "--ver\u{301}sion"),
        ("`a\\`b`", "`a\\`b`"),
        ("\"${X:-it's}\"", "${X:-it's}"),
        ("a\\\nb", "ab"),
    ];

    #[test]
    fn words_roundtrip_generated() {
        let seps = [" ", "  ", "\t", "\r "];
        let joins = ["\n", ";", "&&", "|", "\r\n"];
        for (text, cmds) in generated(7, 600, WORD_POOL, &seps, &joins, &[]) {
            let got: Vec<Vec<(String, String)>> = tokenize(&text)
                .commands
                .into_iter()
                .map(|c| {
                    c.into_iter()
                        .map(|w| (text[w.start..w.end].to_string(), w.value))
                        .collect()
                })
                .collect();
            assert_eq!(got, cmds, "script {text:?}");
        }
    }
}

//! POSIX-subset tokenizer for `script:` lines (M7 §F.6): words with their
//! byte ranges and shape, command splitting, comments, redirections.
//! Unused by the production code until the helm recognizer (T13) lands.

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

/// `p` is after `` ` ``: the position after the next unescaped backquote.
fn skip_backquote(s: &str, mut p: usize) -> usize {
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '`' => return p,
            '\\' => p = skip_char(s, p),
            _ => {}
        }
    }
    s.len()
}

/// `p` is after `"`: the position after the closing quote, skipping
/// `$(…)`, `${…}` and backquotes inside it.
fn skip_dq(s: &str, mut p: usize) -> usize {
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '"' => return p,
            '\\' => p = skip_char(s, p),
            '$' => p = skip_dollar(s, p),
            '`' => p = skip_backquote(s, p),
            _ => {}
        }
    }
    s.len()
}

/// `p` is after a `$`: skips a following `(…)` or `{…}`, else nothing.
fn skip_dollar(s: &str, p: usize) -> usize {
    match at(s, p) {
        Some('(') => skip_cmd_subst(s, p + 1),
        Some('{') => skip_brace(s, p + 1),
        _ => p,
    }
}

/// `p` is after `$(`: the position after the matching `)`, quote-aware.
fn skip_cmd_subst(s: &str, mut p: usize) -> usize {
    let mut depth = 1usize;
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return p;
                }
            }
            '\'' => p = after_single(s, p),
            '"' => p = skip_dq(s, p),
            '`' => p = skip_backquote(s, p),
            '\\' => p = skip_char(s, p),
            _ => {}
        }
    }
    s.len()
}

/// `p` is after `${`: the position after the matching `}`, quote-aware.
fn skip_brace(s: &str, mut p: usize) -> usize {
    while let Some(c) = at(s, p) {
        p += c.len_utf8();
        match c {
            '}' => return p,
            '\'' => p = after_single(s, p),
            '"' => p = skip_dq(s, p),
            '`' => p = skip_backquote(s, p),
            '\\' => p = skip_char(s, p),
            '$' => p = skip_dollar(s, p),
            _ => {}
        }
    }
    s.len()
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

/// Reads the word starting at `start` (not a blank or newline).
fn read_word(s: &str, start: usize) -> Word {
    let mut value = String::new();
    let mut pos = start;
    while let Some(c) = at(s, pos) {
        match c {
            ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>' => break,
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
                                Some(n @ ('$' | '`' | '"' | '\\' | '\n')) => {
                                    value.push(n);
                                    pos += n.len_utf8();
                                }
                                _ => value.push('\\'),
                            }
                        }
                        '$' if matches!(at(s, pos + 1), Some('(' | '{')) => {
                            let end = skip_dollar(s, pos + 1);
                            value.push_str(&s[pos..end]);
                            pos = end;
                        }
                        '`' => {
                            let end = skip_backquote(s, pos + 1);
                            value.push_str(&s[pos..end]);
                            pos = end;
                        }
                        _ => {
                            value.push(ch);
                            pos += ch.len_utf8();
                        }
                    }
                }
            }
            '\\' if at(s, pos + 1) == Some('\n') => pos += 2,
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
                    let end = skip_dollar(s, pos + 1);
                    value.push_str(&s[pos..end]);
                    pos = end;
                }
                _ => {
                    value.push('$');
                    pos += 1;
                }
            },
            '`' => {
                let end = skip_backquote(s, pos + 1);
                value.push_str(&s[pos..end]);
                pos = end;
            }
            _ => {
                value.push(c);
                pos += c.len_utf8();
            }
        }
    }
    Word {
        start,
        end: pos,
        value,
        shape: shape_of(&s[start..pos]),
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
    let mut p = pos + len;
    while matches!(at(s, p), Some(' ' | '\t' | '\r')) {
        p += 1;
    }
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
            '\\' if at(s, pos + 1) == Some('\n') => pos += 2,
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
        let seps = [" ", "  ", "\t", " \\\n  "];
        let joins = ["; ", " && ", " || ", " | ", "\n"];
        let redirs = ["> out", "2>err", "<<< x", "&>log", "2>&1"];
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
    ];

    #[test]
    fn words_roundtrip_generated() {
        let seps = [" ", "  ", "\t"];
        let joins = ["\n"];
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

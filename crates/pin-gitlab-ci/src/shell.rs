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

/// Reads the word starting at `start` (not a blank or newline).
fn read_word(s: &str, start: usize) -> Word {
    let mut value = String::new();
    let mut pos = start;
    while let Some(c) = at(s, pos) {
        match c {
            ' ' | '\t' | '\r' | '\n' => break,
            '\'' => {
                pos += 1;
                let end = s[pos..].find('\'').map_or(s.len(), |i| pos + i);
                value.push_str(&s[pos..end]);
                pos = (end + 1).min(s.len());
            }
            '"' => {
                pos += 1;
                while let Some(ch) = at(s, pos) {
                    pos += ch.len_utf8();
                    match ch {
                        '"' => break,
                        '\\' => match at(s, pos) {
                            Some(n @ ('$' | '`' | '"' | '\\' | '\n')) => {
                                value.push(n);
                                pos += n.len_utf8();
                            }
                            _ => value.push('\\'),
                        },
                        _ => value.push(ch),
                    }
                }
            }
            '\\' => {
                pos += 1;
                if let Some(n) = at(s, pos) {
                    value.push(n);
                    pos += n.len_utf8();
                }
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

/// Tokenizes a script line into commands of words (T9: words and quoting;
/// blanks and newlines only).
pub(crate) fn tokenize(s: &str) -> Script {
    let mut out = Script::default();
    let mut cmd: Vec<Word> = Vec::new();
    let mut pos = 0;
    while let Some(c) = at(s, pos) {
        match c {
            ' ' | '\t' | '\r' => pos += 1,
            '\n' => {
                end_command(&mut out, &mut cmd);
                pos += 1;
            }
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
            vec![row("a", "a", Plain), row("b", "b", Plain), row("c", "c", Plain)],
            "W2"
        );
        assert_eq!(words_of("'a b'"), vec![row("'a b'", "a b", Quoted)], "W3");
        assert_eq!(words_of("\"a b\""), vec![row("\"a b\"", "a b", Quoted)], "W4");
        assert_eq!(words_of("'a\\b'"), vec![row("'a\\b'", "a\\b", Quoted)], "W5");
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

    /// Random scripts: 1–4 commands of 1–6 words drawn from `pool`
    /// (raw, decoded), joined by `seps` (blanks) and `joins` (command ends).
    /// Returns the script text and the expected (raw, value) commands.
    fn generated(
        seed: u64,
        count: usize,
        pool: &[(&str, &str)],
        seps: &[&str],
        joins: &[&str],
    ) -> Vec<(String, Vec<Vec<(String, String)>>)> {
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
    ];

    #[test]
    fn words_roundtrip_generated() {
        let seps = [" ", "  ", "\t"];
        let joins = ["\n"];
        for (text, cmds) in generated(7, 600, WORD_POOL, &seps, &joins) {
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

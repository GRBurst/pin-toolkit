//! Remembered remote-read answers as configuration (P §9.10 "Moving answers
//! into the configuration", D254): the string escapes, the TOML blocks, the
//! Home Manager module and the hint. One formatter for `state export` and
//! the hint (PD60); every string is escaped for its format, so the output
//! parses back to the same entries.

use pin_core::policy::remote_gate::{Answer, Identity, REMOTE_READ_SWITCHES};
use pin_core::term::escape;

/// One remembered answer to print: `always` as an `allow` entry, `never` as
/// a `deny` entry (root and origin only); `date` is dropped (P §9.10).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub struct ExportEntry<'a> {
    pub answer: Answer,
    pub id: &'a Identity,
    pub reads: &'a [String],
    pub hosts: &'a [String],
    /// The root does not exist: `# root no longer exists` precedes it.
    pub stale: bool,
}

/// The output format of `state export`.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Toml,
}

/// The first header line: the entries not in the global config, or
/// (`--all`) every entry of the state file.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub enum Header<'a> {
    NotInConfig { n: usize, global: &'a str },
    All { n: usize, state: &'a str },
}

/// `entries` as `[[repo-remote-reads.allow]]`/`deny` blocks: sorted by
/// (root, origin), `allow` before `deny`, `reads` in table order, `hosts`
/// sorted, empty lists omitted, `origin` always printed (`""` included:
/// an omitted origin would widen a `deny`, D272), a stale entry preceded by
/// its comment, a blank line between blocks, one trailing LF.
#[cfg_attr(not(test), allow(dead_code))]
pub fn toml_blocks(entries: &[ExportEntry]) -> String {
    let blocks: Vec<String> = sorted(entries).into_iter().map(toml_block).collect();
    blocks.join("\n")
}

/// One block, ending in LF.
fn toml_block(e: &ExportEntry) -> String {
    let mut out = String::new();
    if e.stale {
        out.push_str("# root no longer exists\n");
    }
    out.push_str(&format!("[[repo-remote-reads.{}]]\n", list_name(e.answer)));
    out.push_str(&format!(
        "root = {}\n",
        toml_str(&e.id.root.to_string_lossy())
    ));
    out.push_str(&format!("origin = {}\n", toml_str(&e.id.origin)));
    for (key, items) in lists(e) {
        let items: Vec<String> = items.iter().map(|s| toml_str(s)).collect();
        out.push_str(&format!("{key} = [{}]\n", items.join(", ")));
    }
    out
}

/// `allow` for an `always`, `deny` for a `never`.
fn list_name(answer: Answer) -> &'static str {
    match answer {
        Answer::Always => "allow",
        Answer::Never => "deny",
    }
}

/// The entries in output order: `allow` before `deny`, then by
/// (root, origin).
fn sorted<'e, 'a>(entries: &'e [ExportEntry<'a>]) -> Vec<&'e ExportEntry<'a>> {
    let mut out: Vec<_> = entries.iter().collect();
    out.sort_by(|a, b| (a.answer == Answer::Never, a.id).cmp(&(b.answer == Answer::Never, b.id)));
    out
}

/// The non-empty lists of an `allow` entry: `reads` in table order,
/// `hosts` sorted. A `deny` entry has none (root and origin only).
fn lists<'a>(e: &ExportEntry<'a>) -> Vec<(&'static str, Vec<&'a str>)> {
    if e.answer == Answer::Never {
        return Vec::new();
    }
    let rank = |r: &&str| REMOTE_READ_SWITCHES.iter().position(|s| s.name == *r);
    let mut reads: Vec<&str> = e.reads.iter().map(String::as_str).collect();
    reads.sort_by_key(|r| (rank(r).is_none(), rank(r), *r));
    let mut hosts: Vec<&str> = e.hosts.iter().map(String::as_str).collect();
    hosts.sort_unstable();
    hosts.dedup();
    [("reads", reads), ("hosts", hosts)]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The two header comment lines; the paths through `term::escape`, so a
/// control character cannot end the comment.
fn header_lines(header: Header, format: Format) -> String {
    let first = match header {
        Header::NotInConfig { n, global } => format!(
            "# pin-toolkit state export: {n} remembered answers not in {}",
            escape(global)
        ),
        Header::All { n, state } => format!(
            "# pin-toolkit state export --all: {n} remembered answers in {}",
            escape(state)
        ),
    };
    let second = match format {
        Format::Toml => "# Append to that file.",
    };
    format!("{first}\n{second}\n")
}

/// `state export`'s stdout: the two header comment lines, then the entries
/// in `format`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn export_text(entries: &[ExportEntry], format: Format, header: Header) -> String {
    let body = match format {
        Format::Toml => toml_blocks(entries),
    };
    header_lines(header, format) + &body
}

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

    /// G.4: roots that need escaping in TOML or Nix (no newline, D251).
    pub(crate) const TRICKY_ROOTS: &[&str] = &[
        "/home/u/p\"q",
        "/home/u/b\\s",
        "/home/u/${x}",
        "/home/u/$${y}",
        "/home/u/ü/ä",
        "/home/u/'",
    ];

    /// The data an [`ExportEntry`] borrows.
    pub(crate) struct Owned {
        pub answer: Answer,
        pub id: Identity,
        pub reads: Vec<String>,
        pub hosts: Vec<String>,
        pub stale: bool,
    }

    /// An `always` (with `reads`, `hosts`) or a `never` (lists ignored).
    pub(crate) fn owned(answer: Answer, root: &str, origin: &str, hosts: &[&str]) -> Owned {
        let id = Identity::new(root.into(), origin.to_string())
            .unwrap_or_else(|| panic!("not an identity: {root:?} {origin:?}"));
        let always = answer == Answer::Always;
        Owned {
            answer,
            id,
            reads: if always {
                vec!["own-path-api".to_string()]
            } else {
                vec![]
            },
            hosts: if always {
                hosts.iter().map(|h| h.to_string()).collect()
            } else {
                vec![]
            },
            stale: false,
        }
    }

    pub(crate) fn view(o: &[Owned]) -> Vec<ExportEntry<'_>> {
        o.iter()
            .map(|o| ExportEntry {
                answer: o.answer,
                id: &o.id,
                reads: &o.reads,
                hosts: &o.hosts,
                stale: o.stale,
            })
            .collect()
    }

    /// G.3's entries A (`always`) and B (`never`), B first.
    pub(crate) fn golden_entries() -> Vec<Owned> {
        vec![
            owned(
                Answer::Never,
                "/home/u/projects/stranger",
                "gitlab.com/someone/stranger",
                &[],
            ),
            owned(
                Answer::Always,
                "/home/u/projects/app",
                "gitlab.example.com/group/app",
                &["gitlab.example.com"],
            ),
        ]
    }

    pub(crate) const GOLDEN_GLOBAL: &str = "/home/u/.config/pin-toolkit/config.toml";

    #[test]
    fn toml_golden() {
        let o = golden_entries();
        let header = Header::NotInConfig {
            n: 2,
            global: GOLDEN_GLOBAL,
        };
        assert_eq!(
            export_text(&view(&o), Format::Toml, header),
            include_str!("../tests/data/state-export.toml")
        );
    }

    #[test]
    fn toml_order_invariant() {
        let mut o = vec![
            owned(
                Answer::Always,
                "/home/u/b",
                "gitlab.example.com/g/b",
                &["h2.example", "h1.example"],
            ),
            owned(Answer::Never, "/home/u/a", "", &[]),
            owned(
                Answer::Always,
                "/home/u/a",
                "gitlab.example.com/g/a",
                &["h1.example"],
            ),
        ];
        o[1].stale = true;
        let e = view(&o);
        let perms = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let texts: Vec<String> = perms
            .iter()
            .map(|p| toml_blocks(&p.map(|i| e[i])))
            .collect();
        let want = "[[repo-remote-reads.allow]]\nroot = \"/home/u/a\"\n\
            origin = \"gitlab.example.com/g/a\"\nreads = [\"own-path-api\"]\n\
            hosts = [\"h1.example\"]\n\n\
            [[repo-remote-reads.allow]]\nroot = \"/home/u/b\"\n\
            origin = \"gitlab.example.com/g/b\"\nreads = [\"own-path-api\"]\n\
            hosts = [\"h1.example\", \"h2.example\"]\n\n\
            # root no longer exists\n[[repo-remote-reads.deny]]\nroot = \"/home/u/a\"\n\
            origin = \"\"\n";
        for t in &texts {
            assert_eq!(t, want);
        }
    }

    /// One parsed `[[repo-remote-reads.*]]` table.
    #[derive(Debug, PartialEq, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Parsed {
        root: String,
        origin: Option<String>,
        reads: Option<Vec<String>>,
        hosts: Option<Vec<String>>,
    }

    #[derive(Debug, Default, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Lists {
        #[serde(default)]
        allow: Vec<Parsed>,
        #[serde(default)]
        deny: Vec<Parsed>,
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Doc {
        #[serde(rename = "repo-remote-reads")]
        lists: Lists,
    }

    /// What `e` must parse back to.
    fn expected(e: &ExportEntry) -> Parsed {
        let list = |v: &[String]| (!v.is_empty()).then(|| v.to_vec());
        Parsed {
            root: e.id.root.to_str().unwrap().to_string(),
            origin: Some(e.id.origin.clone()),
            reads: list(e.reads),
            hosts: list(e.hosts),
        }
    }

    /// TRICKY roots as `always` and `never` entries, a `never` with origin
    /// `""`, one stale.
    pub(crate) fn tricky_entries() -> Vec<Owned> {
        let mut o: Vec<Owned> = TRICKY_ROOTS
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let answer = if i % 2 == 0 {
                    Answer::Always
                } else {
                    Answer::Never
                };
                owned(
                    answer,
                    r,
                    "gitlab.example.com/g/a",
                    &["gitlab.example.com:8443"],
                )
            })
            .collect();
        o.push(owned(Answer::Never, "/home/u/loose", "", &[]));
        o[0].stale = true;
        o
    }

    #[test]
    fn toml_round_trip() {
        let o = tricky_entries();
        let e = view(&o);
        let header = Header::All {
            n: e.len(),
            state: "/home/u/.local/state/pin-toolkit/remote-reads.toml",
        };
        let text = export_text(&e, Format::Toml, header);
        let doc: Doc = toml::from_str(&text).unwrap_or_else(|err| panic!("{text}\n{err}"));
        let mut sorted = e.clone();
        sorted.sort_by(|a, b| a.id.cmp(b.id));
        let want = |answer| {
            sorted
                .iter()
                .filter(|x| x.answer == answer)
                .map(expected)
                .collect::<Vec<_>>()
        };
        assert_eq!(doc.lists.allow, want(Answer::Always), "{text}");
        assert_eq!(doc.lists.deny, want(Answer::Never), "{text}");
        assert!(text.contains("origin = \"\"\n"), "{text}");
        assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text}");
    }
}

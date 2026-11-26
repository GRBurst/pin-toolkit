//! Remembered remote-read answers as configuration (P §9.10 "Moving answers
//! into the configuration", D254): the string escapes, the TOML blocks, the
//! Home Manager module and the hint. One formatter for `state export` and
//! the hint (PD60); every string is escaped for its format, so the output
//! parses back to the same entries.

use pin_core::policy::remote_gate::{Answer, Identity, REMOTE_READ_SWITCHES};
use pin_core::term::escape;

/// One remembered answer to print: `always` as an `allow` entry, `never` as
/// a `deny` entry (root and origin only); `date` is dropped (P §9.10).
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Toml,
    Nix,
}

/// The first header line: the entries not in the global config, or
/// (`--all`) every entry of the state file.
#[derive(Clone, Copy, Debug)]
pub enum Header<'a> {
    /// `global`: the global config the entries are not in; `None` under
    /// `--no-config`, where that file is not read (M-R.T36, N5).
    NotInConfig {
        n: usize,
        global: Option<&'a str>,
    },
    All {
        n: usize,
        state: &'a str,
    },
}

/// `1 remembered answer`, `2 remembered answers` (M-R.T36, N4).
fn answers(n: usize) -> String {
    match n {
        1 => "1 remembered answer".to_string(),
        n => format!("{n} remembered answers"),
    }
}

/// `entries` as `[[repo-remote-reads.allow]]`/`deny` blocks: sorted by
/// (root, origin), `allow` before `deny`, `reads` in table order, `hosts`
/// sorted, empty lists omitted, `origin` always printed (`""` included:
/// an omitted origin would widen a `deny`, D272), a stale entry preceded by
/// its comment, a blank line between blocks, one trailing LF.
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
        Header::NotInConfig {
            n,
            global: Some(global),
        } => format!(
            "# pin-toolkit state export: {} not in {}",
            answers(n),
            escape(global)
        ),
        Header::NotInConfig { n, global: None } => format!(
            "# pin-toolkit state export: {} (--no-config: the global config is not read)",
            answers(n)
        ),
        Header::All { n, state } => format!(
            "# pin-toolkit state export --all: {} in {}",
            answers(n),
            escape(state)
        ),
    };
    let second = match (format, header) {
        (
            Format::Toml,
            Header::NotInConfig {
                global: Some(_), ..
            },
        ) => "# Append to that file.",
        (Format::Toml, Header::NotInConfig { global: None, .. }) => {
            "# Append to your global config (not read under --no-config)."
        }
        (Format::Toml, Header::All { .. }) => "# Append to your global config.",
        (Format::Nix, _) => "# A Home Manager module: save it as a file and add it to `imports`.",
    };
    format!("{first}\n{second}\n")
}

/// `state export`'s stdout: the two header comment lines, then the entries
/// in `format`.
pub fn export_text(entries: &[ExportEntry], format: Format, header: Header) -> String {
    let body = match format {
        Format::Toml => toml_blocks(entries),
        Format::Nix => nix_module(entries),
    };
    header_lines(header, format) + &body
}

/// `entries` as a Home Manager module (P §9.10 Nix golden, P8.1-8): the
/// `allow` list, then the `deny` list (a list without entries is left
/// out), one entry per line in [`toml_blocks`]' order, a stale entry's
/// comment line above it. The module system concatenates the lists of
/// several modules, so the file can sit next to a hand-written list.
pub fn nix_module(entries: &[ExportEntry]) -> String {
    let entries = sorted(entries);
    let mut out = String::from("{\n");
    for answer in [Answer::Always, Answer::Never] {
        let group: Vec<_> = entries.iter().filter(|e| e.answer == answer).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "  programs.pin-toolkit.settings.\"repo-remote-reads\".{} = [\n",
            list_name(answer)
        ));
        for e in group {
            if e.stale {
                out.push_str("    # root no longer exists\n");
            }
            out.push_str(&format!("    {}\n", nix_entry(e)));
        }
        out.push_str("  ];\n");
    }
    out.push_str("}\n");
    out
}

/// `{ root = …; origin = …; reads = [ … ]; hosts = [ … ]; }`, empty lists
/// left out.
fn nix_entry(e: &ExportEntry) -> String {
    let mut out = format!(
        "{{ root = {}; origin = {};",
        nix_str(&e.id.root.to_string_lossy()),
        nix_str(&e.id.origin)
    );
    for (key, items) in lists(e) {
        let items: Vec<String> = items.iter().map(|s| nix_str(s)).collect();
        out.push_str(&format!(" {key} = [ {} ];", items.join(" ")));
    }
    out + " }"
}

/// The hint after an `a` or `v` at the prompt (P §9.10 "Hint", P8-9,
/// P8.1-8): the entry `state export` prints for `e`, each line prefixed
/// `pin-toolkit: hint:   ` and escaped (D273). Unless `managed`, the
/// TOML block to append to `global`; when managed (D255), the Home Manager
/// module of `e` (the Nix export without its two comment lines).
pub fn hint_lines(e: &ExportEntry, managed: bool, global: &str) -> String {
    let (first, body, last) = if managed {
        (
            "to keep this answer, save this Home Manager module as a file and add it to `imports`:"
                .to_string(),
            nix_module(&[*e]),
            "`pin-toolkit state export --format nix` prints every remembered answer as one module",
        )
    } else {
        (
            format!("to keep this answer in your configuration, append to {global}:"),
            toml_blocks(&[*e]),
            "`pin-toolkit state export` prints every remembered answer this way",
        )
    };
    let line = |text: &str| format!("pin-toolkit: hint: {}\n", escape(text));
    let mut out = line(&first);
    for l in body.lines() {
        out += &line(&format!("  {l}"));
    }
    out + &line(last)
}

/// What [`config_is_managed`] knows about the global config (D255),
/// gathered without writing it.
#[derive(Clone, Copy, Debug)]
pub struct GlobalFacts<'a> {
    /// `lstat` says it is a symbolic link.
    pub symlink: bool,
    /// Its canonical path, when it resolves.
    pub canonical: Option<&'a std::path::Path>,
    /// The store directory (`/nix/store` unless a test names another).
    pub store: &'a std::path::Path,
    /// An append-open did not fail with PermissionDenied or
    /// ReadOnlyFilesystem; a missing file counts as writable.
    pub writable: bool,
}

/// Whether Home Manager manages the global config (D255): a symbolic link
/// whose canonical path lies under the store directory, or a file that
/// cannot be written. Then the hint and `state export` print Nix.
pub fn config_is_managed(f: GlobalFacts) -> bool {
    let in_store = f.canonical.is_some_and(|c| c.starts_with(f.store));
    (f.symlink && in_store) || !f.writable
}

/// `s` as a TOML basic string, quotes included: `\\ \" \b \t \n \f \r`, and
/// `\uXXXX` for every other control character (D254).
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

    const HINT: &str = "pin-toolkit: hint:   ";

    /// The hint's first line, its entry lines (prefix stripped, each with
    /// its LF) and its last line.
    fn hint_parts(hint: &str) -> (&str, String, &str) {
        let lines: Vec<&str> = hint.lines().collect();
        assert!(hint.ends_with('\n') && lines.len() >= 3, "{hint:?}");
        let body = lines[1..lines.len() - 1].iter().map(|l| {
            let entry = l.strip_prefix(HINT).unwrap_or_else(|| panic!("{l:?}"));
            format!("{entry}\n")
        });
        (lines[0], body.collect(), lines[lines.len() - 1])
    }

    #[test]
    fn hint_is_export_text() {
        let o = golden_entries();
        for e in view(&o) {
            let hint = hint_lines(&e, false, GOLDEN_GLOBAL);
            let (first, body, last) = hint_parts(&hint);
            assert_eq!(
                first,
                format!(
                    "pin-toolkit: hint: to keep this answer in your configuration, append to {GOLDEN_GLOBAL}:"
                )
            );
            assert_eq!(body, toml_blocks(&[e]), "{:?}", e.answer);
            assert_eq!(
                last,
                "pin-toolkit: hint: `pin-toolkit state export` prints every remembered answer this way"
            );

            let hint = hint_lines(&e, true, GOLDEN_GLOBAL);
            let (first, body, last) = hint_parts(&hint);
            assert_eq!(
                first,
                "pin-toolkit: hint: to keep this answer, save this Home Manager module as a file and add it to `imports`:"
            );
            let header = Header::NotInConfig {
                n: 1,
                global: Some(GOLDEN_GLOBAL),
            };
            let export = export_text(&[e], Format::Nix, header);
            let module: String = export.lines().skip(2).map(|l| format!("{l}\n")).collect();
            assert_eq!(body, module, "{:?}", e.answer);
            assert_eq!(
                last,
                "pin-toolkit: hint: `pin-toolkit state export --format nix` prints every remembered answer as one module"
            );
        }
    }

    /// P §9.10's hint goldens, with the one switch of the table.
    #[test]
    fn hint_golden() {
        let o = golden_entries();
        let app = view(&o)[1];
        let toml = "\
pin-toolkit: hint: to keep this answer in your configuration, append to /home/u/.config/pin-toolkit/config.toml:
pin-toolkit: hint:   [[repo-remote-reads.allow]]
pin-toolkit: hint:   root = \"/home/u/projects/app\"
pin-toolkit: hint:   origin = \"gitlab.example.com/group/app\"
pin-toolkit: hint:   reads = [\"own-path-api\"]
pin-toolkit: hint:   hosts = [\"gitlab.example.com\"]
pin-toolkit: hint: `pin-toolkit state export` prints every remembered answer this way
";
        assert_eq!(hint_lines(&app, false, GOLDEN_GLOBAL), toml);
        let nix = "\
pin-toolkit: hint: to keep this answer, save this Home Manager module as a file and add it to `imports`:
pin-toolkit: hint:   {
pin-toolkit: hint:     programs.pin-toolkit.settings.\"repo-remote-reads\".allow = [
pin-toolkit: hint:       { root = \"/home/u/projects/app\"; origin = \"gitlab.example.com/group/app\"; reads = [ \"own-path-api\" ]; hosts = [ \"gitlab.example.com\" ]; }
pin-toolkit: hint:     ];
pin-toolkit: hint:   }
pin-toolkit: hint: `pin-toolkit state export --format nix` prints every remembered answer as one module
";
        assert_eq!(hint_lines(&app, true, GOLDEN_GLOBAL), nix);

        // The global path is escaped (D273); nothing raw reaches the terminal.
        let hint = hint_lines(&app, false, "/home/u/\u{1b}[2J.toml");
        assert!(
            hint.contains("append to /home/u/\\u{1b}[2J.toml:"),
            "{hint}"
        );
        assert!(!hint.contains('\u{1b}'), "{hint:?}");
    }

    #[test]
    fn managed_table() {
        use std::path::Path;
        let store = Path::new("/nix/store");
        let in_store = Path::new("/nix/store/abc-config.toml");
        let dotfiles = Path::new("/home/u/dotfiles/config.toml");
        let lookalike = Path::new("/nix/store-other/abc-config.toml");
        let facts = |symlink, canonical, writable| GlobalFacts {
            symlink,
            canonical,
            store,
            writable,
        };
        let rows: &[(&str, GlobalFacts, bool)] = &[
            ("missing (writable)", facts(false, None, true), false),
            ("a plain file", facts(false, Some(dotfiles), true), false),
            (
                "a read-only file",
                facts(false, Some(dotfiles), false),
                true,
            ),
            (
                "a link into the store",
                facts(true, Some(in_store), true),
                true,
            ),
            (
                "a link into dotfiles",
                facts(true, Some(dotfiles), true),
                false,
            ),
            (
                "a link to a lookalike dir",
                facts(true, Some(lookalike), true),
                false,
            ),
            ("a dangling link", facts(true, None, true), false),
            (
                "a store path, not a link",
                facts(false, Some(in_store), true),
                false,
            ),
            ("a read-only link", facts(true, Some(dotfiles), false), true),
        ];
        for (what, f, want) in rows {
            assert_eq!(config_is_managed(*f), *want, "{what}");
        }
        let other = Path::new("/home/u/scratch/store");
        let fake = GlobalFacts {
            store: other,
            canonical: Some(Path::new("/home/u/scratch/store/abc-config.toml")),
            symlink: true,
            writable: true,
        };
        assert!(config_is_managed(fake), "the store_dir seam");
    }

    #[test]
    fn toml_golden() {
        let o = golden_entries();
        let header = Header::NotInConfig {
            n: 2,
            global: Some(GOLDEN_GLOBAL),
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
        #[serde(rename = "repo-remote-reads", default)]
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

    #[test]
    fn nix_golden() {
        let o = golden_entries();
        let header = Header::NotInConfig {
            n: 2,
            global: Some(GOLDEN_GLOBAL),
        };
        assert_eq!(
            export_text(&view(&o), Format::Nix, header),
            include_str!("../tests/data/state-export.nix")
        );
    }

    /// One `allow` entry per TRICKY root (G.4); T33 (g) imports the
    /// fixture into Nix (plan review L7).
    #[test]
    fn nix_tricky_golden() {
        let o: Vec<Owned> = TRICKY_ROOTS
            .iter()
            .map(|r| {
                owned(
                    Answer::Always,
                    r,
                    "gitlab.example.com/g/a",
                    &["gitlab.example.com"],
                )
            })
            .collect();
        assert_eq!(
            nix_module(&view(&o)),
            include_str!("../tests/data/state-export-tricky.nix")
        );
    }

    #[test]
    fn nix_order_invariant() {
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
        let want = "{\n  programs.pin-toolkit.settings.\"repo-remote-reads\".allow = [\n    \
            { root = \"/home/u/a\"; origin = \"gitlab.example.com/g/a\"; \
            reads = [ \"own-path-api\" ]; hosts = [ \"h1.example\" ]; }\n    \
            { root = \"/home/u/b\"; origin = \"gitlab.example.com/g/b\"; \
            reads = [ \"own-path-api\" ]; hosts = [ \"h1.example\" \"h2.example\" ]; }\n  \
            ];\n  programs.pin-toolkit.settings.\"repo-remote-reads\".deny = [\n    \
            # root no longer exists\n    { root = \"/home/u/a\"; origin = \"\"; }\n  ];\n}\n";
        for p in perms {
            assert_eq!(nix_module(&p.map(|i| e[i])), want);
        }
    }

    /// A Nix string at the start of `s` (test only): its value and the rest.
    fn nix_string(s: &str) -> (String, &str) {
        let body = s
            .strip_prefix('"')
            .unwrap_or_else(|| panic!("no string: {s:?}"));
        let mut escaped = false;
        for (i, c) in body.char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => return (nix_unescape(&body[..i]), &body[i + 1..]),
                _ => {}
            }
        }
        panic!("unterminated string: {s:?}")
    }

    /// The entry line grammar `nix_module` emits (test only):
    /// `{ root = "…"; origin = "…"; reads = [ "…" ]; hosts = [ "…" ]; }`.
    fn nix_entry_line(line: &str) -> Parsed {
        let mut rest = line
            .strip_prefix("{ ")
            .unwrap_or_else(|| panic!("{line:?}"));
        let (mut root, mut origin, mut reads, mut hosts) = (None, None, None, None);
        while rest != "}" {
            let (key, after) = rest.split_once(" = ").unwrap_or_else(|| panic!("{line:?}"));
            let value = if let Some(mut list) = after.strip_prefix("[ ") {
                let mut items = Vec::new();
                while !list.starts_with(']') {
                    let (item, r) = nix_string(list);
                    items.push(item);
                    list = r.strip_prefix(' ').unwrap_or_else(|| panic!("{line:?}"));
                }
                rest = &list[1..];
                Err(items)
            } else {
                let (v, r) = nix_string(after);
                rest = r;
                Ok(v)
            };
            rest = rest
                .strip_prefix("; ")
                .unwrap_or_else(|| panic!("{line:?}"));
            match (key, value) {
                ("root", Ok(v)) => root = Some(v),
                ("origin", Ok(v)) => origin = Some(v),
                ("reads", Err(v)) => reads = Some(v),
                ("hosts", Err(v)) => hosts = Some(v),
                _ => panic!("unexpected {key:?} in {line:?}"),
            }
        }
        Parsed {
            root: root.unwrap_or_else(|| panic!("no root: {line:?}")),
            origin,
            reads,
            hosts,
        }
    }

    /// `nix_module`'s output back to its lists (test only).
    fn nix_parse(text: &str) -> Lists {
        let mut lists = Lists::default();
        let mut current: Option<&mut Vec<Parsed>> = None;
        let prefix = "  programs.pin-toolkit.settings.\"repo-remote-reads\".";
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix(prefix) {
                current = Some(match rest {
                    "allow = [" => &mut lists.allow,
                    "deny = [" => &mut lists.deny,
                    _ => panic!("{line:?}"),
                });
            } else if let Some(entry) = line.strip_prefix("    {") {
                let list = current.as_mut().unwrap_or_else(|| panic!("{line:?}"));
                list.push(nix_entry_line(&format!("{{{entry}")));
            } else {
                let known = ["{", "}", "  ];", "    # root no longer exists"];
                assert!(known.contains(&line) || line.starts_with("# "), "{line:?}");
            }
        }
        lists
    }

    #[test]
    fn nix_round_trip() {
        let o = tricky_entries();
        let e = view(&o);
        let header = Header::All {
            n: e.len(),
            state: "/home/u/.local/state/pin-toolkit/remote-reads.toml",
        };
        let text = export_text(&e, Format::Nix, header);
        let lists = nix_parse(&text);
        let mut sorted = e.clone();
        sorted.sort_by(|a, b| a.id.cmp(b.id));
        let want = |answer: Answer| {
            sorted
                .iter()
                .filter(|x| x.answer == answer)
                .map(expected)
                .collect::<Vec<_>>()
        };
        assert_eq!(lists.allow, want(Answer::Always), "{text}");
        assert_eq!(lists.deny, want(Answer::Never), "{text}");
        assert!(text.contains("origin = \"\"; }"), "{text}");
    }

    /// Every order of `0..n` (each insertion point of `n-1` into an order
    /// of `0..n-1`).
    fn orders(n: usize) -> Vec<Vec<usize>> {
        if n == 0 {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for rest in orders(n - 1) {
            for at in 0..=rest.len() {
                let mut p = rest.clone();
                p.insert(at, n - 1);
                out.push(p);
            }
        }
        out
    }

    /// §13.3 P-export (M-R.T34): for every subset of the TRICKY entries
    /// (the entries an export prints, S ∖ C) and every order of it, both
    /// formats print the bytes of the sorted order, and both parse back to
    /// exactly that subset.
    #[test]
    fn export_property() {
        let o = tricky_entries();
        let all = view(&o);
        for mask in 0u32..(1 << all.len()) {
            let pick: Vec<ExportEntry> = (0..all.len())
                .filter(|i| mask >> i & 1 == 1)
                .map(|i| all[i])
                .collect();
            let header = Header::All {
                n: pick.len(),
                state: "/home/u/.local/state/pin-toolkit/remote-reads.toml",
            };
            for format in [Format::Toml, Format::Nix] {
                let want = export_text(&pick, format, header);
                for order in orders(pick.len()) {
                    let permuted: Vec<ExportEntry> = order.iter().map(|&i| pick[i]).collect();
                    let got = export_text(&permuted, format, header);
                    assert_eq!(got, want, "{format:?} {mask:b} {order:?}");
                }
            }
            let mut sorted = pick.clone();
            sorted.sort_by(|a, b| a.id.cmp(b.id));
            let want = |lists: &Lists| {
                let expect = |answer: Answer| {
                    sorted
                        .iter()
                        .filter(|x| x.answer == answer)
                        .map(expected)
                        .collect::<Vec<_>>()
                };
                assert_eq!(lists.allow, expect(Answer::Always), "mask {mask:b}");
                assert_eq!(lists.deny, expect(Answer::Never), "mask {mask:b}");
            };
            let toml_text = export_text(&pick, Format::Toml, header);
            let doc: Doc =
                toml::from_str(&toml_text).unwrap_or_else(|e| panic!("{toml_text}\n{e}"));
            want(&doc.lists);
            want(&nix_parse(&export_text(&pick, Format::Nix, header)));
        }
    }
}

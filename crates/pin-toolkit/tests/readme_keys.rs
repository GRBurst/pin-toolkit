//! README drift (K.T22, H2/M10/M11, D118): the settings table between
//! `<!-- keys:begin -->` and `<!-- keys:end -->` is rendered from
//! `pin_core::keys::KEYS` by the test-only renderer below, and the rows of the
//! security table between `<!-- security:begin -->` and `<!-- security:end -->`
//! are exactly the keys whose class is C, T or L, with the same layers cell.

use std::collections::BTreeSet;

use pin_core::keys::{Class, Dflt, KEYS, Key, Kind, Layers, Merge};

const README: &str = "../../README.md";
const HEADER: &str = "| Key | Values | Default | Layers | Env | Flags | Merge | Class |";
const SEPARATOR: &str = "|---|---|---|---|---|---|---|---|";

fn readme() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(README);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn values(kind: Kind) -> String {
    match kind {
        Kind::Bool => "bool".into(),
        Kind::Int { min, max } => format!("{min}..={max}"),
        Kind::Enum(values) => values.join("\\|"),
        Kind::Host => "host".into(),
        Kind::Hosts => "hosts".into(),
        Kind::EnvName => "env name".into(),
        Kind::AbsPath => "absolute path".into(),
        Kind::Path => "path".into(),
        Kind::Url => "URL".into(),
        Kind::Globs => "globs".into(),
        Kind::Strings => "strings".into(),
        Kind::Rules => "rules".into(),
        Kind::Ids => "plugin ids".into(),
        Kind::Const(n) => format!("const {n}"),
    }
}

fn default(d: Dflt) -> String {
    match d {
        Dflt::Bool(b) => b.to_string(),
        Dflt::Int(n) => n.to_string(),
        Dflt::Str(s) => format!("`{s}`"),
        Dflt::Empty => "[]".into(),
        Dflt::Unset => "—".into(),
        Dflt::Doc(s) => s.into(),
    }
}

fn layers(l: Layers) -> String {
    let set: Vec<&str> = [
        (Layers::GLOBAL, "G"),
        (Layers::REPO, "R"),
        (Layers::ENV, "E"),
        (Layers::CLI, "C"),
    ]
    .iter()
    .filter(|(one, _)| l.has(*one))
    .map(|(_, letter)| *letter)
    .collect();
    if set.is_empty() {
        "—".into()
    } else {
        set.join(" ")
    }
}

fn merge(m: Merge) -> &'static str {
    match m {
        Merge::Last => "last",
        Merge::Replace => "replace",
        Merge::Concat => "concat",
        Merge::ConcatDedup => "concat+dedup",
        Merge::PerKey => "per key",
        Merge::Never => "—",
    }
}

fn class(c: Class) -> &'static str {
    match c {
        Class::None => "-",
        Class::Resource => "R",
        Class::Credential => "C",
        Class::Trust => "T",
        Class::Leak => "L",
        Class::Guard => "P",
    }
}

fn row(k: &Key) -> String {
    let env = k.env.map_or("—".into(), |e| format!("`{e}`"));
    let flags = if k.flags.is_empty() {
        "—".into()
    } else {
        k.flags
            .iter()
            .map(|f| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "| `{}` | {} | {} | {} | {} | {} | {} | {} |",
        k.name,
        values(k.kind),
        default(k.default),
        layers(k.layers),
        env,
        flags,
        merge(k.merge),
        class(k.class),
    )
}

/// The expected generated block: header, separator, one row per key.
fn expected_block() -> Vec<String> {
    let mut lines = vec![HEADER.to_string(), SEPARATOR.to_string()];
    lines.extend(KEYS.iter().map(row));
    lines
}

/// The non-empty trimmed lines between two markers.
fn between(text: &str, begin: &str, end: &str) -> Vec<String> {
    let start = text
        .find(begin)
        .unwrap_or_else(|| panic!("README has no `{begin}` marker"))
        + begin.len();
    let stop = text[start..]
        .find(end)
        .unwrap_or_else(|| panic!("README has no `{end}` marker"))
        + start;
    text[start..stop]
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn readme_key_table_matches_registry() {
    let got = between(&readme(), "<!-- keys:begin -->", "<!-- keys:end -->");
    let want = expected_block();
    assert!(
        want.len() > 2,
        "KEYS is empty: the table check would be vacuous"
    );
    if got != want {
        panic!(
            "README settings table (between keys:begin and keys:end) differs from pin_core::keys::KEYS.\n\
             Replace the block with:\n\n{}\n",
            want.join("\n")
        );
    }
}

#[test]
fn readme_security_rows_are_the_sensitive_keys() {
    let text = readme();
    let rows: Vec<String> = between(&text, "<!-- security:begin -->", "<!-- security:end -->")
        .into_iter()
        .filter(|l| l.starts_with("| `"))
        .collect();
    let want: BTreeSet<&str> = KEYS
        .iter()
        .filter(|k| matches!(k.class, Class::Credential | Class::Trust | Class::Leak))
        .map(|k| k.name)
        .collect();
    assert!(
        !want.is_empty(),
        "no C/T/L keys: the check would be vacuous"
    );

    let mut got = BTreeSet::new();
    for line in &rows {
        // `| Key | What leaves the machine | To whom | Mitigation | Layers |`
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(cells.len(), 5, "security row has 5 cells: {line}");
        let name = cells[0].trim_matches('`');
        assert!(
            got.insert(name.to_string()),
            "duplicate security row: {name}"
        );
        let key = KEYS
            .iter()
            .find(|k| k.name == name)
            .unwrap_or_else(|| panic!("security row `{name}` is not a key in KEYS"));
        assert_eq!(
            cells[4],
            layers(key.layers),
            "layers cell of `{name}` differs from the registry"
        );
    }
    let got_set: BTreeSet<&str> = got.iter().map(String::as_str).collect();
    assert_eq!(
        got_set, want,
        "security table keys must be exactly the C/T/L keys of KEYS"
    );
}

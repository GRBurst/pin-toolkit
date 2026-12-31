//! README drift (K.T22, H2/M10/M11, D118): the settings table between
//! `<!-- keys:begin -->` and `<!-- keys:end -->` is rendered from
//! `pin_core::keys::KEYS` by the test-only renderer below, and the rows of the
//! security table between `<!-- security:begin -->` and `<!-- security:end -->`
//! are exactly the keys whose class is C, T or L, with the same layers cell.
//! `defaults_match_registry` (decision 21 f) checks the defaults printed by
//! `config show`, the README `# default` lines and the Home Manager option
//! texts against the registry.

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
        Kind::RegistryHost => "registry host".into(),
        Kind::Hosts => "hosts".into(),
        Kind::EnvName => "env name".into(),
        Kind::AbsPath => "absolute path".into(),
        Kind::Path => "path".into(),
        Kind::Url => "URL".into(),
        Kind::Globs => "globs".into(),
        Kind::Strings => "strings".into(),
        Kind::Rules => "rules".into(),
        Kind::Ids => "plugin ids".into(),
        Kind::Entries => "entries".into(),
        Kind::Const(n) => format!("const {n}"),
        Kind::Regex => "regex".into(),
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
        (Layers::GROUP, "F"),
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
        Merge::Nearest => "nearest",
        Merge::NearestDedup => "nearest+dedup",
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

// ── Decision 21 (f): printed defaults equal the registry ──

mod support;

/// A registry default as the TOML value `config show` prints (`None`: a
/// list, a table, unset or described in words).
fn toml_default(d: Dflt) -> Option<toml::Value> {
    match d {
        Dflt::Bool(b) => Some(toml::Value::Boolean(b)),
        Dflt::Int(n) => Some(toml::Value::Integer(i64::try_from(n).unwrap())),
        Dflt::Str(s) => Some(toml::Value::String(s.into())),
        Dflt::Empty | Dflt::Unset | Dflt::Doc(_) => None,
    }
}

/// `key = value` (or the meta form `# key = value`) as a key and a TOML
/// value; `None` for any other line.
fn setting(line: &str) -> Option<(&str, toml::Value)> {
    let line = line.strip_prefix("# ").unwrap_or(line);
    let (key, value) = line.split_once(" = ")?;
    let table: toml::Table = toml::from_str(&format!("v = {value}")).ok()?;
    Some((key, table["v"].clone()))
}

/// The registry key `name` and its scalar default, or a failure naming
/// where the stray default was printed.
fn registry_default(name: &str, at: &str) -> toml::Value {
    let k =
        pin_core::keys::get(name).unwrap_or_else(|| panic!("{at}: `{name}` is not a registry key"));
    toml_default(k.default).unwrap_or_else(|| panic!("{at}: `{name}` has no scalar default"))
}

/// Every default printed where it is not derived from `pin_core::keys` at
/// run time equals the registry row (decision 21 f; the runtime literals
/// of `Effective::fold`, P §7.1 `defaults.rs`):
/// - `config show` without any config prints, for every key with a scalar
///   default that it shows, exactly that default (the runtime fold);
/// - README lines `key = value  # default` (the `config show --origin`
///   example);
/// - the `(default …)` texts of the Home Manager options in
///   nix/hm-module.nix.
///
/// `--help`, the schema and the README settings table render the registry
/// itself (`help_states_registry_defaults`, `schema_carries_registry_metadata`,
/// `readme_key_table_matches_registry`).
#[tokio::test]
async fn defaults_match_registry() {
    // config show: every shown scalar-default key, its default.
    let root = support::repo("readme-defaults-show");
    let out = support::run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "config show");
    let shown: Vec<(&str, toml::Value)> = out.stdout.lines().filter_map(setting).collect();
    let want: Vec<&str> = KEYS
        .iter()
        .filter(|k| k.show != pin_core::keys::Show::Hidden && !k.name.contains('<'))
        .filter(|k| toml_default(k.default).is_some())
        // M8a (review H1): an unbuilt plugin prints no default line.
        .filter(|k| !k.name.starts_with("plugins.helm.") || cfg!(feature = "helm"))
        // The same for gitlab-ci's `api-includes` (its default line is printed
        // by a built plugin only; unbuilt: set keys only).
        .filter(|k| !k.name.starts_with("plugins.gitlab-ci.") || cfg!(feature = "gitlab-ci"))
        .map(|k| k.name)
        .collect();
    assert!(want.len() >= 25, "{want:?}");
    for name in &want {
        let got = shown.iter().find(|(k, _)| k == name);
        let got = got.unwrap_or_else(|| panic!("config show lacks `{name}`:\n{}", out.stdout));
        assert_eq!(
            got.1,
            registry_default(name, "config show"),
            "config show: {name}"
        );
    }
    // README: `key = value  # default`.
    let text = readme();
    let mut n = 0;
    for (i, line) in text.lines().enumerate() {
        let Some(l) = line.strip_suffix("  # default") else {
            continue;
        };
        // D527: on a `# config.*` file line `default` names where the
        // file came from, not a value default.
        if l.starts_with("# config.") {
            continue;
        }
        let at = format!("README.md:{}", i + 1);
        let (key, value) = setting(l).unwrap_or_else(|| panic!("{at}: not `key = value`"));
        assert_eq!(value, registry_default(key, &at), "{at}");
        n += 1;
    }
    assert!(n >= 5, "README: {n} `# default` lines");
    // Home Manager: `<option> = nullOpt … "…(default X…"`.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../nix/hm-module.nix");
    let nix = std::fs::read_to_string(&path).unwrap();
    let mut n = 0;
    for (i, line) in nix.lines().enumerate() {
        let (Some((opt, _)), Some((_, rest))) =
            (line.split_once(" = nullOpt "), line.split_once("(default "))
        else {
            continue;
        };
        let at = format!("nix/hm-module.nix:{}", i + 1);
        let shown = rest.split([';', ')']).next().unwrap();
        let want = match registry_default(opt.trim(), &at) {
            toml::Value::String(s) => s,
            v => v.to_string(),
        };
        assert_eq!(shown, want, "{at}");
        n += 1;
    }
    assert!(n >= 4, "nix/hm-module.nix: {n} `(default …)` options");
}

const SPEC: &str = "../../docs/superpowers/specs/2026-11-09-pin-toolkit-design.md";

/// The names listed after each "job-scoped CI secret(s)" in `text`
/// (`` `A`, `B` and `C` `` after ` (`, `: ` or a space); one list per
/// occurrence that is followed by one.
fn job_secret_lists(text: &str) -> Vec<Vec<String>> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut lists = Vec::new();
    for (at, _) in flat.match_indices("job-scoped CI secret") {
        let mut rest = flat[at + "job-scoped CI secret".len()..].trim_start_matches('s');
        rest = ["(", ":"]
            .iter()
            .fold(rest.trim_start(), |r, p| r.strip_prefix(p).unwrap_or(r))
            .trim_start();
        let mut names = Vec::new();
        while let Some(tail) = rest.strip_prefix('`') {
            let Some(end) = tail.find('`') else { break };
            names.push(tail[..end].to_string());
            rest = tail[end + 1..].trim_start_matches(',').trim_start();
            rest = rest.strip_prefix("and ").unwrap_or(rest);
        }
        if !names.is_empty() {
            lists.push(names);
        }
    }
    lists
}

/// K final review N2: every list of job-scoped CI secrets in README.md and
/// the spec (D127) is `config::global::JOB_SECRETS`, in its order.
#[test]
fn job_secret_lists_match_the_code() {
    let want: Vec<String> = pin_toolkit::config::global::JOB_SECRETS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let spec = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SPEC);
    let spec = std::fs::read_to_string(&spec).unwrap_or_else(|e| panic!("{}: {e}", spec.display()));
    for (doc, text, min) in [("README.md", readme(), 4), ("spec", spec, 1)] {
        let lists = job_secret_lists(&text);
        assert!(lists.len() >= min, "{doc}: {} lists", lists.len());
        for l in lists {
            assert_eq!(l, want, "{doc}");
        }
    }
}

/// M-R.T35 (P §12.3): "Remote reads" names the gate's words, the two
/// subcommands, the modes' file and mode, and the env variable and flag
/// (planted: remove one of them from the README → red).
#[test]
fn readme_names_gate() {
    let text = readme();
    for name in [
        "state export",
        "state prune",
        "ask-once",
        "remote-reads.toml",
        "PIN_TOOLKIT_REPO_REMOTE_READS",
        "--repo-remote-reads",
    ] {
        assert!(text.contains(name), "README does not name `{name}`");
    }
}

/// M-R.T36 (L1, P §9.10 Prompt, D272): the README's prompt example is what
/// the prompt prints for `own-path-api`: the origin's host only, the
/// checkout's display `.` with the cwd-relative file; the state directory's
/// 0700 applies to a directory the tool creates (planted: restore the old
/// example → red).
#[test]
fn readme_prompt_example() {
    let text = readme();
    for line in [
        "pin-toolkit: repository . (gitlab.example.com/group/app at /home/u/projects/app) turns on remote reads in .pin-toolkit.toml:",
        "pin-toolkit: they may contact: gitlab.example.com (with your token)",
    ] {
        assert!(text.lines().any(|l| l == line), "README lacks `{line}`");
    }
    assert!(
        !text.contains("they may contact: gitlab.example.com (with your token), gitlab.com"),
        "README names gitlab.com for own-path-api"
    );
    assert!(
        text.contains("a directory it creates gets mode 0700"),
        "README: the 0700 rule"
    );
}

/// V1d2a.T28: the README's "Behaviour changes (V1d)" entry names the ignore
/// warning and every reason verbatim, taken from the constants in
/// `ignore_files.rs` (not retyped here).
#[test]
fn readme_behaviour_v1d_mentions_ignore_warning() {
    let src_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ignore_files.rs");
    let src = std::fs::read_to_string(&src_path).expect("ignore_files.rs");
    let reasons: Vec<&str> = [
        "LINK",
        "TOO_LARGE",
        "NOT_REGULAR",
        "UNREADABLE",
        "UNTRUSTED",
    ]
    .iter()
    .map(|name| {
        let decl = format!("const {name}: &str = \"");
        let start = src
            .find(&decl)
            .unwrap_or_else(|| panic!("no {decl} in ignore_files.rs"))
            + decl.len();
        let len = src[start..].find('"').expect("closing quote");
        &src[start..start + len]
    })
    .collect();
    let text = readme();
    let entry = &text[text
        .find("**Behaviour changes (V1d).**")
        .expect("V1d entry")..];
    assert!(
        entry.contains("ignore file not read (<reason>)"),
        "warning format missing"
    );
    for r in reasons {
        assert!(
            entry.contains(&format!("`{r}`")) || entry.contains(&format!("({r})")),
            "reason {r:?} missing"
        );
    }
}

/// V1d2b.T37: the "Behaviour changes (V1d)" entry says that variables are
/// resolved: it names the switch, the report keys and the settings, and the
/// README keeps no sentence that says the settings do nothing yet.
#[test]
fn readme_behaviour_v1d_mentions_variables() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (V1d).**")
        .expect("V1d entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n## ").unwrap_or(entry.len())];
    for name in [
        "--no-variables",
        "`variable`",
        "`uses`",
        "strict-resolution",
        "limits.project-units",
        "variable-part",
    ] {
        assert!(entry.contains(name), "the V1d entry does not name {name}");
    }
    let lower = text.to_lowercase();
    for stale in ["until then", "(v1d-2b)"] {
        assert!(!lower.contains(stale), "the README still says {stale:?}");
    }
}

/// The "Behaviour changes (V1d)" entry: from its bold lead to the next `## `.
fn v1d_entry(text: &str) -> &str {
    let start = text
        .find("**Behaviour changes (V1d).**")
        .expect("V1d entry");
    let entry = &text[start..];
    &entry[..entry.find("\n## ").unwrap_or(entry.len())]
}

/// The `### ` section `heading` (a whole line): up to the next `### ` or `## `.
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let line = format!("\n{heading}\n");
    let start = text
        .find(&line)
        .unwrap_or_else(|| panic!("README has no `{heading}` section"))
        + 1;
    let rest = &text[start + heading.len()..];
    let end = rest
        .find("\n### ")
        .into_iter()
        .chain(rest.find("\n## "))
        .min()
        .unwrap_or(rest.len());
    &text[start..start + heading.len() + end]
}

/// V1d3.T43: the V1d entry names resolve anyway (the table, the use-site
/// pins, the recorded tag, the JSON key and the verbose notes). The
/// "Resolve anyway" section names the anchored `-match` beside the
/// unanchored moved-tags `match`, the ten keys, and the accepted residual.
#[test]
fn readme_behaviour_v1d_mentions_resolve_anyway() {
    let text = readme();
    let entry = v1d_entry(&text);
    for name in [
        "[pin.resolve-anyway]",
        "resolved_anyway",
        "not resolved",
        "-v",
        "# <tag>",
    ] {
        assert!(entry.contains(name), "the V1d entry does not name {name}");
    }

    let sec = section(&text, "### Resolve anyway");
    assert!(sec.contains("-match"), "the section does not name `-match`");
    assert!(
        sec.contains("anchored"),
        "the section does not say `anchored`"
    );
    assert!(
        sec.contains("[moved-tags]") && sec.contains("match = "),
        "the section does not show the moved-tags `match` beside `-match`"
    );
    assert!(
        sec.contains("hand-written"),
        "the section does not state the hand-written comment residual"
    );
    for case in [
        "different-artifacts",
        "other-readers",
        "outside-run",
        "followed-definition",
        "unseen-include",
    ] {
        for key in [case.to_string(), format!("{case}-match")] {
            let line = format!("{key} = ");
            assert!(
                sec.lines().any(|l| l.trim_start().starts_with(&line)),
                "the section lacks the key `{key}`"
            );
        }
    }
}

/// T45f (final review 3 N3; T26g): "Guards, and what weakens them" names
/// the hand-written alias comment residual (D427), as the plan's T26g asks.
#[test]
fn readme_guards_name_the_alias_comment_residual() {
    let text = readme();
    let sec = section(&text, "### Guards, and what weakens them");
    for name in ["hand-written", "# <tag>", "moved-tag guard"] {
        assert!(
            sec.contains(name),
            "the guards section does not name {name}"
        );
    }
}

/// T45c (final review 3 L2; D431, D437–D440): the V1d entry documents the
/// stale-pin row, its exit code, that it needs no table, and its reasons;
/// the skip lists name it beside the reasons it carries.
#[test]
fn readme_documents_stale_pin_row() {
    let text = readme();
    let entry = v1d_entry(&text);
    for name in [
        "unresolved (stale pin sha256:<12 hex> kept: <reason>)",
        "exit `1`",
        "without `[pin.resolve-anyway]`",
        "in a context file",
        "edit site has escapes",
        "tag moved",
    ] {
        assert!(entry.contains(name), "the V1d entry does not name {name}");
    }
    for heading in ["#### What gets skipped", "#### Why a reference is skipped"] {
        let sec = section(&text, heading);
        assert!(
            sec.contains("stale pin"),
            "`{heading}` does not name the stale pin"
        );
    }
}

/// The "Behaviour changes (V1e-1a)" entry: from its bold lead to the next `## `.
fn v1e1a_entry(text: &str) -> &str {
    let start = text
        .find("**Behaviour changes (V1e-1a).**")
        .expect("V1e-1a entry");
    let entry = &text[start..];
    &entry[..entry.find("\n## ").unwrap_or(entry.len())]
}

/// T44 (D442, D503, D504, D505, D557, D558, D563, D562; G1, G2): the V1e-1a
/// entry names the row-82 note, the S40 warning, row 45b's skip, the
/// include-limit and warning-cap summaries, the three keys, `--api-includes`,
/// one `-v` note per unread run-file include, the 11th reference of a chain
/// and the 256 MiB refusal (planted: drop one of them from the README → red).
#[test]
fn readme_behaviour_changes_v1e1a() {
    let text = readme();
    // Markdown wraps lines: compare the words, not the line breaks.
    let flat = v1e1a_entry(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let entry = flat.as_str();
    for name in [
        "include <label> is not read (no local copy; api-includes = false)",
        "is not followed in this version; variable uses of this pipeline are skipped",
        "$TAG is defined in <label>, an external include (read only)",
        "include limit 150 reached: <n> include(s) not read, first <label>",
        "more follow warning(s) not shown",
        "`--api-includes`",
        "`follow`",
        "`send-followed-text`",
        "follow = false",
        "gets one `-v` note (`include <label> is not read (…)`)",
        "nested includes get no note",
        "the variable at <label>:<line> is not defined",
        "nests more than 10 levels",
        "11th reference",
        "256 MiB",
        "too large",
    ] {
        assert!(
            entry.contains(name),
            "the V1e-1a entry does not name `{name}`"
        );
    }
}

/// The "Behaviour changes (V1e-1b)" entry: from its bold lead to the next `## `.
fn v1e1b_entry(text: &str) -> &str {
    let start = text
        .find("**Behaviour changes (V1e-1b).**")
        .expect("V1e-1b entry");
    let entry = &text[start..];
    &entry[..entry.find("\n## ").unwrap_or(entry.len())]
}

/// T35 (plan §E; security N1–N3, L3, L4, D477 note; T18/T19 reviews): the
/// V1e-1b entry names the trailing-dot config error, the 404 warning, the
/// passed-over and not-enabled notes, the global file named relative to the
/// folder, the N2 nested paths (warnings, rows, JSON and `--debug`), the
/// global `api-sources` switch, the global entry's need for `gitlab-hosts`,
/// the `config show` form, the `include <label> is not read` note of a nested
/// include, and the same-source transport error (planted: drop one of them
/// from the README → red).
#[test]
fn readme_behaviour_changes_v1e1b() {
    let text = readme();
    let flat = v1e1b_entry(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let entry = flat.as_str();
    for name in [
        "a sources URL has an invalid host",
        "could not be read (HTTP 404",
        "sources entry <K> (<layer> config) is not used",
        "project moved",
        "host not enabled",
        "gitlab-hosts",
        "api-sources = true",
        "relative to the folder",
        "https://<host>/<project>",
        "--debug",
        "include <label> is not read",
        "could not be read (sources entry",
        "the URL's project path",
    ] {
        assert!(
            entry.contains(name),
            "the V1e-1b entry does not name `{name}`"
        );
    }
}

/// The "Behaviour changes (M-G)" entry: from its bold lead to the next `## `.
fn mg_entry(text: &str) -> &str {
    let start = text
        .find("**Behaviour changes (M-G).**")
        .expect("M-G entry");
    let entry = &text[start..];
    &entry[..entry.find("\n## ").unwrap_or(entry.len())]
}

/// T37 (P §18, D263, R3; §D items 1, 2, 5, 6): the M-G entry says that CI no
/// longer reads the default global config, that it is named with
/// `--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG`, and that group configs in
/// CI need `group-config-in-ci` with a named global file (planted: drop one of
/// them from the README → red).
#[test]
fn readme_behaviour_mg_mentions_global_config_in_ci() {
    let text = readme();
    let flat = mg_entry(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let entry = flat.as_str();
    for name in [
        "--global-config",
        "PIN_TOOLKIT_GLOBAL_CONFIG",
        "group-config-in-ci",
        "trusted-groups",
        "config show",
        "config.group-files",
    ] {
        assert!(entry.contains(name), "the M-G entry does not name `{name}`");
    }
}

/// The headings of README.md (outside fenced code): every `#`-level title.
fn readme_headings(text: &str) -> BTreeSet<String> {
    let mut fenced = false;
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let title = line.strip_prefix('#').map(|r| r.trim_start_matches('#'));
        if let Some(t) = title.and_then(|r| r.strip_prefix(' ')) {
            out.insert(t.trim().to_string());
        }
    }
    out
}

/// Every `README "X"` named in a `.rs` file under `dir` (the quoted form
/// `README \"X\"` in string literals too), with the file it is in.
fn readme_citations(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            readme_citations(&path, out);
            continue;
        }
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("source");
        for marker in ["README \\\"", "README \""] {
            let mut rest = src.as_str();
            while let Some(at) = rest.find(marker) {
                let after = &rest[at + marker.len()..];
                let name = after.split('"').next().unwrap_or("");
                let name = name.strip_suffix('\\').unwrap_or(name);
                out.push((name.to_string(), path.display().to_string()));
                rest = after;
            }
        }
    }
}

/// D541, T37: every `see README "X"` (any README citation) in
/// `crates/pin-core/src` and `crates/pin-toolkit/src` names a README heading
/// `X` (planted: cite a missing section → red; before `### Group config`
/// exists, T3's help texts already cite it → red).
#[test]
fn readme_cited_sections_exist() {
    let text = readme();
    let headings = readme_headings(&text);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../");
    let mut cited = Vec::new();
    readme_citations(&root.join("pin-core/src"), &mut cited);
    readme_citations(&root.join("pin-toolkit/src"), &mut cited);
    assert!(!cited.is_empty(), "no README citations found");
    let missing: Vec<String> = cited
        .iter()
        .filter(|(name, _)| !headings.contains(name))
        .map(|(name, file)| format!("{file}: README \"{name}\""))
        .collect();
    assert!(
        missing.is_empty(),
        "cited README sections missing:\n{}",
        missing.join("\n")
    );
}

/// M8b.T28: the "Behaviour changes (M8b)" entry names what an upgrade changes
/// and how to opt out, and nothing in the README still says that aliases and
/// `helm-repo` logins do nothing (planted: put `no kind reads` back → red).
#[test]
fn readme_behaviour_changes_m8b() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (M8b).**")
        .expect("M8b entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n## ").unwrap_or(entry.len())];
    for phrase in [
        "`chart-dependency`",
        "`--pin helm:chart-dependency=off`",
        "`out of sync`",
        "exit `2`",
        "`update = false`",
        "`SSL_CERT_FILE`",
    ] {
        assert!(entry.contains(phrase), "M8b entry lacks {phrase}");
    }
    let section = section(&text, "### Chart dependencies (chart-dependency)");
    for phrase in ["`Chart.lock`", "one after the other", "`Dependencies:`"] {
        assert!(section.contains(phrase), "the section lacks {phrase}");
    }
    for stale in [
        "no kind reads",
        "unused in this build",
        "Ranges stay skipped",
    ] {
        assert!(!text.contains(stale), "README still says `{stale}`");
    }
}

/// V1e2b.T29 (plan §D; review 1 M1, L1): the "Behaviour changes (V1e-2b)"
/// entry names the switch and its default, what is still read locally, both
/// lines, the silent fallbacks, the widened host and the limits, and "Remote
/// reads" counts and describes the fourth read (planted: drop one of them from
/// the README → red).
#[test]
fn readme_behaviour_changes_v1e2b() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (V1e-2b).**")
        .expect("V1e-2b entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n## ").unwrap_or(entry.len())];
    let flat = entry.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "`check-upstream`",
        "off by default",
        "`--check-upstream`",
        "`--no-check-upstream`",
        "`PIN_TOOLKIT_CHECK_UPSTREAM`",
        "Tags and commit ids",
        "GitLab could not be asked",
        "GitLab was not asked",
        "`project moved`",
        "`token-env`",
        "not set",
        "nested include",
        "no line",
        "`api-includes`",
        "global config",
        "`trusted-groups`",
        "`[hosts]`",
        "1 MiB",
        "19 minutes",
    ] {
        assert!(flat.contains(phrase), "V1e-2b entry lacks {phrase}");
    }
    let section = section(&text, "### Remote reads");
    let flat = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "This build has four",
        "`plugins.gitlab-ci.check-upstream`",
        "with no request",
        "not followed",
        "`token-env`",
        "nested include",
        "two lines",
        "some say that a file was read from the local copy",
        "19 minutes",
    ] {
        assert!(flat.contains(phrase), "Remote reads lacks {phrase}");
    }
}

/// V1e-1c.T32: the README's "Behaviour changes (V1e-1c)" entry names cases D
/// and E as live, and no D or E text (README example, key table, registry
/// one-liner) still says they are "parsed and shown" or "inert until V1e-1"
/// (plan M7; planted: restore either text → red).
#[test]
fn readme_behaviour_changes_v1e1c() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (V1e-1c).**")
        .expect("V1e-1c entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n**").unwrap_or(entry.len())];
    for phrase in [
        "`followed-definition`",
        "`unseen-include`",
        "`different-artifacts`",
        "`ignore`",
        "`… +n more`",
        "not read",
        "`[pin.resolve-anyway]`",
    ] {
        assert!(entry.contains(phrase), "V1e-1c entry lacks {phrase}");
    }
    for stale in ["parsed and shown", "inert until V1e-1", "no effect yet"] {
        for (i, line) in text.lines().enumerate() {
            if line.contains("resolve-anyway")
                || line.contains("followed-definition")
                || line.contains("unseen-include")
            {
                assert!(
                    !line.contains(stale),
                    "README.md:{} still says `{stale}`",
                    i + 1
                );
            }
        }
        for k in KEYS
            .iter()
            .filter(|k| k.name.starts_with("pin.resolve-anyway."))
        {
            assert!(
                !k.doc.contains(stale),
                "{} doc still says `{stale}`",
                k.name
            );
        }
    }
}

/// V1e1d.T31: the V1e-1d entry names the corrected comment, the comment
/// shared by several tags and its limits.
#[test]
fn readme_behaviour_changes_v1e1d() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (V1e-1d).**")
        .expect("V1e-1d entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n**").unwrap_or(entry.len())];
    let entry = entry.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "tag comment 1.0 corrected to 1.1, same digest",
        "# 2.4.1, 2.5.0",
        "not written: another image on this line is refused",
        "write one tag per image in the comment",
        "Only `$REG/busybox:1.36` works",
        "skipped (no safe place for comment)",
        "`followed-definition`",
        "own registry path of . unknown",
        "80 units",
    ] {
        assert!(entry.contains(phrase), "the V1e-1d entry lacks {phrase:?}");
    }
}

/// V1e-2a.T38: the README's "Behaviour changes (V1e-2a)" entry names the
/// local reads and their limits, and no text still says a local `sources`
/// path is not read.
#[test]
fn readme_behaviour_changes_v1e2a() {
    let text = readme();
    let start = text
        .find("**Behaviour changes (V1e-2a).**")
        .expect("V1e-2a entry");
    let entry = &text[start..];
    let entry = &entry[..entry.find("\n## ").unwrap_or(entry.len())];
    for phrase in [
        "`trusted-groups`",
        "`origin`",
        "`local copy <dir> uses",
        "`templates/<name>/template.yml`",
        "91 %",
    ] {
        assert!(entry.contains(phrase), "V1e-2a entry lacks {phrase}");
    }
    let all = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for stale in ["not read in this version", "comes with V1e-2"] {
        assert!(!all.contains(stale), "README still says `{stale}`");
    }
    for limit in ["60 s", "1 GiB", "152 includes", "at least <n>"] {
        assert!(all.contains(limit), "README lacks the limit {limit}");
    }
}

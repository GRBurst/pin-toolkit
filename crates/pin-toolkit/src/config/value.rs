//! One validator per value kind (K, D104–D108), shared by every layer
//! (file, env, CLI). A message names the setting (`name`) and what it
//! expects, never the value (orchestrator decisions 14/16): a token pasted
//! into the wrong place must not reach stderr or a CI log.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::policy::{EntryError, ProjectPath, RegistryPrefix};
use pin_core::registry_host::{HostName, canonical_host, host_key, public_match};
use pin_core::share::{TEXT_MAX, clip};
use pin_core::term::escape;

/// Prefixes of well-known token formats (GitLab, GitHub, Docker Hub): a
/// `*-env` value starting with one is a pasted secret, not a variable name
/// (D106; Docker Hub: decision 20, security review L5).
pub const SECRET_PREFIXES: &[&str] = &[
    "glpat-",
    "gldt-",
    "glptt-",
    "glrt-",
    "gloas-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "dckr_pat_",
    "dckr_oat_",
];

/// The longest accepted environment variable name (D106).
pub const ENV_NAME_MAX: usize = 64;

/// `true`/`false`/`1`/`0`, ASCII any case (D104).
pub fn parse_bool(name: &str, v: &str) -> Result<bool, String> {
    match v {
        "1" => Ok(true),
        "0" => Ok(false),
        _ if v.eq_ignore_ascii_case("true") => Ok(true),
        _ if v.eq_ignore_ascii_case("false") => Ok(false),
        _ => Err(format!("{name}: expected true, false, 1 or 0")),
    }
}

/// One of `allowed`, exact (D104): `{name}: expected a, b or c`.
pub fn parse_enum<'a>(name: &str, v: &str, allowed: &[&'a str]) -> Result<&'a str, String> {
    if let Some(a) = allowed.iter().find(|a| **a == v) {
        return Ok(a);
    }
    let list = match allowed {
        [] => String::new(),
        [one] => (*one).to_string(),
        [init @ .., last] => format!("{} or {last}", init.join(", ")),
    };
    Err(format!("{name}: expected {list}"))
}

/// An integer from `min` to `max`, inclusive.
pub fn bounded(name: &str, v: u64, min: u64, max: u64) -> Result<u64, String> {
    if (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(range(name, min, max))
    }
}

fn range(name: &str, min: u64, max: u64) -> String {
    format!("{name}: expected an integer from {min} to {max}")
}

/// A decimal integer from `min` to `max` (env and CLI text); anything else
/// gets [`bounded`]'s message.
pub fn parse_int(name: &str, v: &str, min: u64, max: u64) -> Result<u64, String> {
    // Decimal digits only (no sign); an overflow is out of range too.
    let decimal = !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    match v.parse::<u64>() {
        Ok(n) if decimal => bounded(name, n, min, max),
        _ => Err(range(name, min, max)),
    }
}

/// `pin_core::run::valid_gitlab_host` as a regex (ECMA-262 and POSIX ERE
/// alike), for the schema and the HM module's check (K final review N3):
/// dot-separated labels of ASCII letters, digits and inner `-`, and an
/// optional port 1..=65535 (leading zeros allowed, as `u16` parses them).
pub const HOST_PATTERN: &str = "^[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?\
     (\\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)*\
     (:0*([1-9][0-9]{0,3}|[1-5][0-9]{4}|6[0-4][0-9]{3}|65[0-4][0-9]{2}|655[0-2][0-9]|6553[0-5]))?$";

/// `HostName::parse` as a regex (D212): a [`HOST_PATTERN`] name or a
/// bracketed IPv6 literal, and an optional port 1..=65535.
pub const REGISTRY_HOST_PATTERN: &str = "^([A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?\
     (\\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)*|\\[[0-9A-Fa-f:.]+\\])\
     (:0*([1-9][0-9]{0,3}|[1-5][0-9]{4}|6[0-4][0-9]{3}|65[0-4][0-9]{2}|655[0-2][0-9]|6553[0-5]))?$";

/// A registry host `host[:port]` (`[hosts.h] registry`, D212). A
/// [`SECRET_PREFIXES`] prefix (any case) is refused first: `glpat-…` is a
/// valid label. A whole public registry is named by its
/// `PUBLIC_REGISTRIES` entry; the value is never echoed.
pub fn registry_host(name: &str, v: &str) -> Result<HostName, String> {
    let lower = v.to_ascii_lowercase();
    if SECRET_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return Err(format!(
            "{name}: this looks like a secret, not a registry host"
        ));
    }
    let host = HostName::parse(v).ok_or_else(|| format!("{name} must be host[:port]"))?;
    if let Some(public) = public_match(&canonical_host(host.host())) {
        return Err(format!(
            "{name} is a public registry ({public}); the own registry path must be on your own registry"
        ));
    }
    Ok(host)
}

/// A GitLab host (`name[:port]`, `pin_core::run::valid_gitlab_host`) that
/// does not start with a [`SECRET_PREFIXES`] prefix, any case (security
/// review N4: `glpat-…` is a valid DNS label).
pub fn host(name: &str, v: &str) -> Result<(), String> {
    if !pin_core::run::valid_gitlab_host(v) {
        return Err(format!(
            "{name}: invalid GitLab host (expected name[:port])"
        ));
    }
    let lower = v.to_ascii_lowercase();
    if SECRET_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return Err(format!(
            "{name}: this looks like a secret, not a GitLab host"
        ));
    }
    Ok(())
}

/// A pasted secret rather than a variable name: a [`SECRET_PREFIXES`]
/// prefix or longer than [`ENV_NAME_MAX`].
pub fn looks_like_secret(v: &str) -> bool {
    v.len() > ENV_NAME_MAX || SECRET_PREFIXES.iter().any(|p| v.starts_with(p))
}

/// An environment variable name `[A-Za-z_][A-Za-z0-9_]*` that does not
/// look like a secret (checked first).
pub fn env_name(name: &str, v: &str) -> Result<(), String> {
    if looks_like_secret(v) {
        return Err(format!(
            "{name}: this looks like a secret, not an environment variable name; \
             put the token in a variable and name the variable here"
        ));
    }
    let mut bytes = v.bytes();
    let head = bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_');
    if head && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        Ok(())
    } else {
        Err(format!(
            "{name}: expected an environment variable name ([A-Za-z_][A-Za-z0-9_]*)"
        ))
    }
}

/// A Helm repository URL (D108): scheme https, http or oci; no userinfo,
/// query or fragment.
pub fn repo_url(name: &str, v: &str) -> Result<(), String> {
    let (scheme, rest) = v.split_once("://").unwrap_or(("", v));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let fail = |what: &str| Err(format!("{name}: a repository URL {what}"));
    if v.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return fail("must not contain whitespace or control characters");
    }
    if authority.contains('@') {
        return fail("must not contain credentials");
    }
    if rest.contains(['?', '#']) {
        return fail("must not contain a query or fragment");
    }
    if !["https", "http", "oci"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
    {
        return fail("must use https, http or oci");
    }
    Ok(())
}

/// A `[plugins.gitlab-ci.sources]` value (D479): a URL or a local path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceValue {
    /// `project` (parsed) on `host` (`host_key` form).
    Url {
        host: String,
        project: String,
    },
    Local(String),
}

/// Validates the `sources` value `v` of setting `name` (D479); the
/// message names `name`, never `v`. With `://` a URL: `https` only, no
/// userinfo, query or fragment, the host through `host_key`, the path as
/// written through `ProjectPath::parse` (no `.git` suffix); else a
/// non-empty local path.
pub fn source_value(name: &str, v: &str) -> Result<SourceValue, String> {
    let Some((scheme, rest)) = v.split_once("://") else {
        if v.is_empty() {
            return Err(format!("{name}: a sources value must not be empty"));
        }
        return Ok(SourceValue::Local(v.to_string()));
    };
    let fail = |what: &str| Err(format!("{name}: a sources URL {what}"));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if !scheme.eq_ignore_ascii_case("https") {
        return fail("must use https");
    }
    if authority.contains('@') {
        return fail("must not contain credentials");
    }
    if rest.contains(['?', '#']) {
        return fail("must not contain a query or fragment");
    }
    let Some(host) = host_key(authority) else {
        return fail("has an invalid host");
    };
    let path = rest[authority.len()..].strip_prefix('/').unwrap_or("");
    if path.is_empty() || path.ends_with(".git") {
        return fail("must name a project path (no .git suffix)");
    }
    match ProjectPath::parse(path) {
        Some(p) => Ok(SourceValue::Url {
            host,
            project: p.as_str().to_string(),
        }),
        None => fail("has an invalid project path"),
    }
}

/// The folder a `sources` local path `written` names (D649): absolute as
/// written; `~/…` in `home` (the canonical `$HOME`), as `trusted-groups`;
/// else relative to `base`, the folder of the file that sets it as opened,
/// normalised lexically (`..` drops one component, as `cd -L`). No I/O.
pub fn local_dir(written: &str, base: &Path, home: Option<&Path>) -> PathBuf {
    if let (Some(rest), Some(home)) = (written.strip_prefix("~/"), home) {
        return home.join(rest);
    }
    if Path::new(written).is_absolute() {
        return PathBuf::from(written);
    }
    crate::walk::normalize(&base.join(written))
}

/// `plugins.gitlab-ci.sources."<key>"` as a message names an entry: the
/// key escaped and clipped (rev. 2 L10: it may come from an untrusted
/// repository file).
pub fn source_name(key: &str) -> String {
    format!(
        "plugins.gitlab-ci.sources.\"{}\"",
        escape(&clip(key, TEXT_MAX))
    )
}

/// One file's `[plugins.gitlab-ci.sources]` (D479): folded key → (key as
/// written, value). Keys parse as project paths and fold (ASCII
/// lowercase, VD75) without duplicates; values go through [`source_value`].
pub fn sources_table(
    t: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, (String, SourceValue)>, String> {
    let mut out: BTreeMap<String, (String, SourceValue)> = BTreeMap::new();
    for (key, v) in t {
        let name = source_name(key);
        let Some(p) = ProjectPath::parse(key) else {
            return Err(format!("{name} is not a project path"));
        };
        let folded = p.as_str().to_ascii_lowercase();
        if let Some((other, _)) = out.get(&folded) {
            let other = escape(&clip(other, TEXT_MAX)).into_owned();
            return Err(format!("{name} names the same project as \"{other}\""));
        }
        let value = source_value(&name, v)?;
        out.insert(folded, (key.clone(), value));
    }
    Ok(out)
}

/// A concrete host of the [`PUBLIC_REGISTRIES`](pin_core::registry_host::PUBLIC_REGISTRIES)
/// entry `p` for a hint: a wildcard entry names one of its hosts (T38 N2).
fn example_host(p: &str) -> String {
    match p {
        "*.gcr.io" => "eu.gcr.io".into(),
        "*.pkg.dev" => "europe-docker.pkg.dev".into(),
        _ => p.replace('*', "registry"),
    }
}

/// Registry prefix entries `host[:port][/path]` (P §11.2, D202), each
/// through [`RegistryPrefix::parse_entry`]; a message names `{name}[{i}]`
/// and the expected form or the matched public registry, never the entry.
pub fn registry_prefixes(name: &str, entries: &[String]) -> Result<Vec<RegistryPrefix>, String> {
    let entry = |(i, e): (usize, &String)| {
        RegistryPrefix::parse_entry(e).map_err(|err| match err {
            EntryError::Invalid => {
                format!("{name}[{i}]: invalid entry (expected host[:port][/path])")
            }
            EntryError::WholePublic(p) => format!(
                "{name}[{i}] would trust a whole public registry ({p}); \
                 name a path (e.g. {}/myorg)",
                example_host(p)
            ),
        })
    };
    entries.iter().enumerate().map(entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::keys::{KEYS, Kind};

    const NAME: &str = "plugins.gitlab-ci.sources.\"teama/ci-lib\"";

    fn url(host: &str, project: &str) -> SourceValue {
        SourceValue::Url {
            host: host.into(),
            project: project.into(),
        }
    }

    /// V1e1b.T13 (D479, VD74): a URL is `https://host[:port]/<path>`; the
    /// host through `host_key` (port 443 dropped, case folded), the path as
    /// written; anything without `://` is a local path.
    #[test]
    fn source_value_url_forms() {
        let ok = |v: &str| source_value(NAME, v).unwrap_or_else(|e| panic!("{v}: {e}"));
        let gl = "gitlab.example.com";
        let cases = [
            (
                "https://gitlab.example.com/teama/ci-lib",
                url(gl, "teama/ci-lib"),
            ),
            (
                "https://GitLab.Example.COM:443/TeamA/ci-lib",
                url(gl, "TeamA/ci-lib"),
            ),
            ("HTTPS://gitlab.example.com/a/b/c", url(gl, "a/b/c")),
            (
                "https://gitlab.example.com:8443/g/p.x",
                url("gitlab.example.com:8443", "g/p.x"),
            ),
            ("/srv/ci-lib", SourceValue::Local("/srv/ci-lib".into())),
            ("../ci-lib", SourceValue::Local("../ci-lib".into())),
        ];
        for (v, want) in cases {
            assert_eq!(ok(v), want, "{v}");
        }
    }

    /// V1e1b.T13 (D479, VD74, S8): every refusal names the entry, never the
    /// value (each holds a token); a key is printed escaped and clipped.
    #[test]
    fn source_value_refusals_never_echo() {
        let cases = [
            (
                "https://oauth2:glpat-secret@gitlab.example.com/a/b",
                "must not contain credentials",
            ),
            (
                "https://gitlab.example.com/a/b?private_token=glpat-secret",
                "must not contain a query or fragment",
            ),
            (
                "https://gitlab.example.com/a/b#glpat-secret",
                "must not contain a query or fragment",
            ),
            ("http://gitlab.example.com/glpat-secret/b", "must use https"),
            ("ssh://gitlab.example.com/glpat-secret/b", "must use https"),
            (
                "https://gitlab.example.com/glpat-secret/b.git",
                "must name a project path (no .git suffix)",
            ),
            (
                "https://glpat-secret.example.com/",
                "must name a project path (no .git suffix)",
            ),
            (
                "https://glpat-secret.example.com",
                "must name a project path (no .git suffix)",
            ),
            (
                "https://gitlab.example.com/acme/../glpat-secret",
                "has an invalid project path",
            ),
            (
                "https://gitlab.example.com/acme%2Fglpat-secret",
                "has an invalid project path",
            ),
            (
                "https://gitlab.example.com/glpat-secret",
                "has an invalid project path",
            ),
            (
                "https://gitlab.example.com/a/glpat-secret/",
                "has an invalid project path",
            ),
            ("https://glpat secret/a/b", "has an invalid host"),
            // `host_key` refuses a trailing dot.
            (
                "https://glpat-secret.example.com./a/b",
                "has an invalid host",
            ),
            ("https:///glpat-secret/b", "has an invalid host"),
        ];
        for (v, what) in cases {
            let got = source_value(NAME, v);
            assert_eq!(got, Err(format!("{NAME}: a sources URL {what}")), "{v}");
            assert!(!got.unwrap_err().contains("glpat-secret"), "{v}");
        }
        let empty = source_value(NAME, "");
        assert_eq!(
            empty,
            Err(format!("{NAME}: a sources value must not be empty"))
        );
        // Keys: control characters escaped, 10 000 chars clipped (L10).
        let long = "k".repeat(10_000);
        for key in ["a\u{1b}[31m/b\nfake: line", long.as_str()] {
            let t = BTreeMap::from([(key.to_string(), "glpat-secret".to_string())]);
            let err = sources_table(&t).unwrap_err();
            let shown = escape(&clip(key, TEXT_MAX)).into_owned();
            assert_eq!(
                err,
                format!("plugins.gitlab-ci.sources.\"{shown}\" is not a project path")
            );
            assert!(!err.contains(['\u{1b}', '\n']), "{err:?}");
            assert!(err.chars().count() < 300, "clipped: {}", err.len());
            assert!(!err.contains("glpat-secret"));
        }
        let t = BTreeMap::from([("a/b".to_string(), "http://h/glpat-secret".to_string())]);
        let err = sources_table(&t).unwrap_err();
        assert_eq!(
            err,
            "plugins.gitlab-ci.sources.\"a/b\": a sources URL must use https"
        );
    }

    /// T38 N2: the whole-public hint names a concrete host of the matched
    /// constant, never a wildcard.
    #[test]
    fn whole_public_hint_is_concrete() {
        use pin_core::registry_host::PUBLIC_REGISTRIES;
        for c in PUBLIC_REGISTRIES {
            let host = example_host(c);
            assert!(!host.contains('*'), "{c}: {host}");
            assert_eq!(public_match(&host), Some(*c), "{c}: {host}");
        }
        let msg = registry_prefixes("x", &["us-docker.pkg.dev".into()]).unwrap_err();
        let want = "x[0] would trust a whole public registry (*.pkg.dev); name a path \
                    (e.g. europe-docker.pkg.dev/myorg)";
        assert_eq!(msg, want);
    }

    const N: &str = "PIN_TOOLKIT_X";

    /// V1e2a.T10 (D649): absolute as written, `~/` against `$HOME`, else
    /// joined to the config file's folder and normalised without I/O, `..`
    /// taking one component off (as `cd -L`), at the root none.
    #[test]
    fn local_dir_forms() {
        let base = Path::new("/w/cfg/pin");
        let home = Some(Path::new("/home/u"));
        let rows = [
            ("/srv/x", "/srv/x"),
            ("~/x", "/home/u/x"),
            ("~/x/y", "/home/u/x/y"),
            ("x", "/w/cfg/pin/x"),
            ("../x", "/w/cfg/x"),
            ("x/./y", "/w/cfg/pin/x/y"),
            ("a/../../x", "/w/cfg/x"),
            ("../../../../x", "/x"),
            (".", "/w/cfg/pin"),
            ("..", "/w/cfg"),
            // Only `~/` is `$HOME`, as in `trusted-groups`.
            ("~", "/w/cfg/pin/~"),
            ("~v/x", "/w/cfg/pin/~v/x"),
        ];
        for (written, want) in rows {
            let got = local_dir(written, base, home);
            assert_eq!(got.to_str(), Some(want), "{written}");
        }
        // The base as opened may hold `..` (`--global-config ../g.toml`).
        let got = local_dir("../x", Path::new("/w/a/../cfg"), home);
        assert_eq!(got.to_str(), Some("/w/x"));
        let got = local_dir("~/x", base, None);
        assert_eq!(got.to_str(), Some("/w/cfg/pin/~/x"), "no $HOME");
    }

    /// Every rejection names `N` and never the value.
    fn rejected<T: std::fmt::Debug>(r: Result<T, String>, v: &str, want: &str) {
        let msg = r.expect_err(v);
        assert_eq!(msg, want, "{v:?}");
        if !v.trim().is_empty() && !want.contains(v) {
            assert!(!msg.contains(v), "{msg} echoes {v:?}");
        }
    }

    #[test]
    fn bool_accepts_true_false_1_0_any_case() {
        for (v, want) in [
            ("true", true),
            ("TRUE", true),
            ("True", true),
            ("1", true),
            ("false", false),
            ("FALSE", false),
            ("0", false),
        ] {
            assert_eq!(parse_bool(N, v), Ok(want), "{v}");
        }
        for v in ["yes", "no", "on", "off", "2", ""] {
            rejected(
                parse_bool(N, v),
                v,
                &format!("{N}: expected true, false, 1 or 0"),
            );
        }
    }

    #[test]
    fn enum_is_exact_lowercase() {
        let allowed = ["block", "warn", "quiet"];
        assert_eq!(parse_enum(N, "block", &allowed), Ok("block"));
        assert_eq!(parse_enum(N, "quiet", &allowed), Ok("quiet"));
        for v in ["BLOCK", " block", "Warn", ""] {
            rejected(
                parse_enum(N, v, &allowed),
                v,
                &format!("{N}: expected block, warn or quiet"),
            );
        }
        rejected(
            parse_enum(N, "x", &["allow", "block"]),
            "x",
            &format!("{N}: expected allow or block"),
        );
    }

    #[test]
    fn bounded_inclusive() {
        let ints: Vec<(u64, u64)> = KEYS
            .iter()
            .filter_map(|k| match k.kind {
                Kind::Int { min, max } => Some((min, max)),
                _ => None,
            })
            .collect();
        assert!(ints.len() >= 10, "{ints:?}");
        for (min, max) in ints {
            let want = format!("{N}: expected an integer from {min} to {max}");
            assert_eq!(bounded(N, min, min, max), Ok(min));
            assert_eq!(bounded(N, max, min, max), Ok(max));
            assert_eq!(parse_int(N, &max.to_string(), min, max), Ok(max));
            if let Some(below) = min.checked_sub(1) {
                assert_eq!(bounded(N, below, min, max), Err(want.clone()));
            }
            assert_eq!(bounded(N, max + 1, min, max), Err(want.clone()));
            for v in ["many", "-1", "", "1.5", "ghp_0123456789abcdef"] {
                rejected(parse_int(N, v, min, max), v, &want);
            }
        }
    }

    #[test]
    fn env_name_grammar_and_secrets() {
        let field = "hosts.\"h.example\".token-env";
        for v in ["GITLAB_TOKEN", "_X", "a1", &"A".repeat(ENV_NAME_MAX)] {
            assert_eq!(env_name(field, v), Ok(()), "{v}");
        }
        let secret = format!(
            "{field}: this looks like a secret, not an environment variable name; \
             put the token in a variable and name the variable here"
        );
        let long = "A".repeat(ENV_NAME_MAX + 1);
        let mut secrets = vec![
            "glpat-abc".to_string(),
            "ghp_0123456789abcdef".to_string(),
            "github_pat_x".to_string(),
            // Docker Hub PAT/OAT (decision 20, security review L5): valid
            // variable names when the random part has no `-`.
            "dckr_pat_0123456789abcdefABCDEF".to_string(),
            "dckr_oat_0123456789abcdefABCDEF".to_string(),
            long,
        ];
        assert_eq!(SECRET_PREFIXES.len(), 13);
        secrets.extend(SECRET_PREFIXES.iter().map(|p| format!("{p}ABC")));
        for v in &secrets {
            assert!(looks_like_secret(v), "{v}");
            rejected(env_name(field, v), v, &secret);
        }
        let grammar =
            format!("{field}: expected an environment variable name ([A-Za-z_][A-Za-z0-9_]*)");
        for v in ["1ABC", "A B", "", "A-B", "Ä"] {
            rejected(env_name(field, v), v, &grammar);
        }
    }

    #[test]
    fn repo_url_rules() {
        let n = "plugins.helm.aliases.x";
        for v in [
            "https://charts.example/x",
            "oci://r.example/c",
            "http://h.example",
            "HTTPS://h.example/a@b",
        ] {
            assert_eq!(repo_url(n, v), Ok(()), "{v}");
        }
        let creds = format!("{n}: a repository URL must not contain credentials");
        let query = format!("{n}: a repository URL must not contain a query or fragment");
        let scheme = format!("{n}: a repository URL must use https, http or oci");
        let space =
            format!("{n}: a repository URL must not contain whitespace or control characters");
        for (v, want) in [
            ("https://h/a\nx", &space),
            ("https://h/a b", &space),
            ("https://h/a\u{1b}[2J", &space),
            ("https://u:p@h", &creds),
            ("https://u@h/x", &creds),
            ("https://h/?a=1", &query),
            ("https://h/#f", &query),
            ("ftp://h", &scheme),
            ("h.example", &scheme),
        ] {
            rejected(repo_url(n, v), v, want);
        }
    }

    #[test]
    fn host_rules() {
        let n = "gitlab-host";
        for v in ["gitlab.com", "g.example:8443", "GitLab.Example.com"] {
            assert_eq!(host(n, v), Ok(()), "{v}");
        }
        for v in [
            "a b",
            "h:x",
            "a@b",
            "",
            "https://g.example",
            "gitlab.com@evil.example",
        ] {
            rejected(
                host(n, v),
                v,
                &format!("{n}: invalid GitLab host (expected name[:port])"),
            );
        }
        // Security review N4: a host-shaped token is not a host (it would be
        // printed, resolved and sent GITLAB_TOKEN).
        for v in ["glpat-abcdefghij0123456789", "GLRT-abc"] {
            rejected(
                host(n, v),
                v,
                &format!("{n}: this looks like a secret, not a GitLab host"),
            );
        }
    }
}

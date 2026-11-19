//! The global layer: `<config dir>/pin-toolkit/config.toml` (spec §7.1,
//! §7.2; M5e'). A `toml::Table` pre-pass gives the `version` messages,
//! then a typed parse with `deny_unknown_fields` rejects every other
//! unknown key (D17). Pure: the caller reads the file and names it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::keys::{MAX_CONCURRENCY, name};
use pin_core::run::{normalise_host, valid_gitlab_host};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{Fatal, Layer, MAX_LIMIT_MIB, MAX_TAG_LIST_PAGES, limit_opt, value};

/// One `[hosts."<host>"]` binding (spec §7.3), exactly one shape per
/// `kind`. Env-var NAMES (and a CA file path) only: secret values are
/// never read or stored here, the generated file may be world-readable.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "kebab-case",
    deny_unknown_fields
)]
pub enum HostBinding {
    /// A GitLab host: the env var holding its `PRIVATE-TOKEN`, and
    /// optionally a PEM file of extra CA certificates for that host name
    /// (as `Oci`'s `ca_file`; F3 review M).
    Gitlab {
        token_env: String,
        #[serde(default)]
        ca_file: Option<PathBuf>,
    },
    /// A Helm repository: the env vars holding its basic-auth pair.
    HelmRepo {
        username_env: String,
        password_env: String,
    },
    /// An OCI registry: a PEM file of extra CA certificates, trusted for
    /// that host name only (F3, D74). An absolute path; read at the start
    /// of a run, never by `config show` (D50).
    Oci { ca_file: PathBuf },
}

impl HostBinding {
    /// The binding's `ca-file`: always for `oci`, optional for `gitlab`.
    pub fn ca_file(&self) -> Option<&Path> {
        match self {
            Self::Gitlab { ca_file, .. } => ca_file.as_deref(),
            Self::Oci { ca_file } => Some(ca_file),
            Self::HelmRepo { .. } => None,
        }
    }

    /// The binding's env-var names with their key (`token-env`, …).
    fn env_names(&self) -> Vec<(&'static str, &str)> {
        match self {
            Self::Gitlab { token_env, .. } => vec![("token-env", token_env)],
            Self::HelmRepo {
                username_env,
                password_env,
            } => vec![
                ("username-env", username_env),
                ("password-env", password_env),
            ],
            Self::Oci { .. } => vec![],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GlobalFile {
    #[serde(rename = "version")]
    _version: IgnoredAny,
    json: Option<bool>,
    concurrency: Option<u64>,
    #[serde(rename = "gitlab-host")]
    gitlab_host: Option<String>,
    walk: Option<WalkTable>,
    hosts: Option<BTreeMap<String, HostBinding>>,
    limits: Option<LimitsTable>,
}

/// `[limits]` (spec §7.2): global file only. Read as wide integers, then
/// checked by [`limit_opt`] (1 to the key's maximum).
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct LimitsTable {
    tag_list_pages: Option<u64>,
    tag_list_mib: Option<u64>,
    response_mib: Option<u64>,
}

/// `[walk]` in the global and the repo file (M1): `gitignore` only.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WalkTable {
    pub gitignore: Option<bool>,
}

/// Parse the global config `text` read from `display` (shown in messages).
pub fn parse(display: &Path, text: &str) -> Result<Layer, Fatal> {
    let p = display.display();
    let fatal = |msg: String| Fatal(format!("{p}: {msg}"));
    let table: toml::Table =
        toml::from_str(text).map_err(|e| fatal(e.to_string().trim_end().to_string()))?;
    match table.get("version") {
        None => return Err(fatal("missing `version = 1`".into())),
        Some(toml::Value::Integer(1)) => {}
        Some(v) => return Err(fatal(format!("unsupported version {v} (expected 1)"))),
    }
    let file: GlobalFile =
        toml::from_str(text).map_err(|e| fatal(e.to_string().trim_end().to_string()))?;
    if let Some(h) = file
        .hosts
        .iter()
        .flat_map(BTreeMap::keys)
        .find(|h| !valid_gitlab_host(h))
    {
        return Err(fatal(format!(
            "invalid host `{h}` in hosts (expected name[:port])"
        )));
    }
    for (host, binding) in file.hosts.iter().flatten() {
        for (field, v) in binding.env_names() {
            value::env_name(&format!("hosts.\"{host}\".{field}"), v).map_err(fatal)?;
        }
    }
    if let Some(h) = &file.gitlab_host {
        value::host(name::GITLAB_HOST, h).map_err(fatal)?;
    }
    let concurrency = file
        .concurrency
        .map(|v| value::bounded(name::CONCURRENCY, v, 1, MAX_CONCURRENCY))
        .transpose()
        .map_err(fatal)?;
    // F3: a relative path would be read from the cwd (the scanned repo).
    for (host, binding) in file.hosts.iter().flatten() {
        if let Some(ca_file) = binding.ca_file()
            && !ca_file.is_absolute()
        {
            return Err(fatal(format!(
                "hosts.\"{host}\".ca-file: expected an absolute path, got \"{}\"",
                ca_file.display()
            )));
        }
    }
    let hosts = file.hosts.map(lowercase_keys).transpose().map_err(fatal)?;
    let limits = file.limits.unwrap_or_default();
    let check = |key: &str, v: Option<u64>, max: u32| {
        limit_opt(&format!("limits.{key}"), v, max).map_err(fatal)
    };
    Ok(Layer {
        json: file.json,
        // Bounded by MAX_CONCURRENCY (256), so the cast is lossless.
        concurrency: concurrency.map(|v| v as usize),
        gitlab_host: file.gitlab_host,
        gitignore: file.walk.and_then(|w| w.gitignore),
        hosts,
        tag_list_pages: check("tag-list-pages", limits.tag_list_pages, MAX_TAG_LIST_PAGES)?,
        tag_list_mib: check("tag-list-mib", limits.tag_list_mib, MAX_LIMIT_MIB)?,
        response_mib: check("response-mib", limits.response_mib, MAX_LIMIT_MIB)?,
        ..Layer::default()
    })
}

/// D99: the `[hosts]` keys as every lookup sees them, ASCII-lowercased
/// ([`normalise_host`]; the port kept). Two keys that differ only in case
/// bind one host twice: an error naming both.
fn lowercase_keys(
    hosts: BTreeMap<String, HostBinding>,
) -> Result<BTreeMap<String, HostBinding>, String> {
    let mut out: BTreeMap<String, (String, HostBinding)> = BTreeMap::new();
    for (key, binding) in hosts {
        if let Some((first, _)) = out.get(&normalise_host(&key)) {
            return Err(format!(
                "duplicate host in hosts: `{first}` and `{key}` (host names are case-insensitive)"
            ));
        }
        out.insert(normalise_host(&key), (key, binding));
    }
    Ok(out.into_iter().map(|(k, (_, b))| (k, b)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Effective;

    const PATH: &str = "home/.config/pin-toolkit/config.toml";

    fn parse_text(text: &str) -> Result<Layer, Fatal> {
        parse(Path::new(PATH), text)
    }

    #[test]
    fn global_json_and_concurrency() {
        let layer = parse_text("version = 1\njson = true\nconcurrency = 4\n").unwrap();
        assert_eq!(
            layer,
            Layer {
                json: Some(true),
                concurrency: Some(4),
                ..Layer::default()
            }
        );
        assert_eq!(parse_text("version = 1\n"), Ok(Layer::default()));
    }

    #[test]
    fn global_limits_table() {
        let layer = parse_text(
            "version = 1\n[limits]\ntag-list-pages = 2000\ntag-list-mib = 128\nresponse-mib = 16\n",
        )
        .unwrap();
        assert_eq!(
            (layer.tag_list_pages, layer.tag_list_mib, layer.response_mib),
            (Some(2000), Some(128), Some(16))
        );
        assert_eq!(
            parse_text("version = 1\n"),
            Ok(Layer::default()),
            "no table"
        );
    }

    #[test]
    fn global_limits_bounds_and_keys() {
        let rows = [
            (
                "[limits]\ntag-list-pages = 0\n",
                "limits.tag-list-pages: expected an integer from 1 to 100000",
            ),
            (
                "[limits]\ntag-list-pages = 100001\n",
                "limits.tag-list-pages: expected an integer from 1 to 100000",
            ),
            (
                "[limits]\ntag-list-mib = 4097\n",
                "limits.tag-list-mib: expected an integer from 1 to 4096",
            ),
            (
                "[limits]\nresponse-mib = 0\n",
                "limits.response-mib: expected an integer from 1 to 4096",
            ),
            ("[limits]\nresponse-mib = -1\n", "expected"),
            (
                "[limits]\nresponse_mib = 1\n",
                "unknown field `response_mib`",
            ),
        ];
        for (table, want) in rows {
            let got = parse_text(&format!("version = 1\n{table}"))
                .expect_err(table)
                .0;
            assert!(got.starts_with(&format!("{PATH}: ")), "{table}: {got}");
            assert!(got.contains(want), "{table}: {got}");
        }
    }

    #[test]
    fn global_rejects() {
        let rows = [
            ("json = true\n", "missing `version = 1`"),
            ("version = 2\n", "unsupported version 2 (expected 1)"),
            (
                "version = \"1\"\n",
                "unsupported version \"1\" (expected 1)",
            ),
            ("version = 1\njsno = true\n", "unknown field `jsno`"),
            (
                "version = 1\n[update]\nenabled = true\n",
                "unknown field `update`",
            ),
            ("version = 1\nconcurrency = -1\n", "expected u64"),
            (
                "version = 1\nconcurrency = 0\n",
                "concurrency: expected an integer from 1 to 256",
            ),
            (
                "version = 1\nconcurrency = 257\n",
                "concurrency: expected an integer from 1 to 256",
            ),
            ("version = 1\njson = \"yes\"\n", "invalid type"),
            ("version = [\n", "expected"),
        ];
        for (text, want) in rows {
            let got = parse_text(text).expect_err(text).0;
            assert!(got.starts_with(&format!("{PATH}: ")), "{text}: {got}");
            assert!(got.contains(want), "{text}: {got}");
        }
    }

    /// O4 (D109): the primary GitLab host, global file only.
    #[test]
    fn global_gitlab_host() {
        let layer = parse_text("version = 1\ngitlab-host = \"gitlab.example.com\"\n").unwrap();
        assert_eq!(layer.gitlab_host.as_deref(), Some("gitlab.example.com"));
        assert_eq!(
            parse_text("version = 1\ngitlab-host = \"a b\"\n"),
            Err(Fatal(format!(
                "{PATH}: gitlab-host: invalid GitLab host (expected name[:port])"
            )))
        );
    }

    /// M1, D106: every `*-env` name is checked; a pasted secret or a bad
    /// name is rejected without repeating it.
    #[test]
    fn hosts_env_names_are_validated() {
        let fields = [
            ("gitlab", "token-env", ""),
            ("helm-repo", "username-env", "password-env = \"P\"\n"),
            ("helm-repo", "password-env", "username-env = \"U\"\n"),
        ];
        let long = "A".repeat(65);
        let values = ["glpat-abc", "ghp_0123456789abcdef", long.as_str(), "1X"];
        let mut n = 0;
        for (kind, field, other) in fields {
            for v in values {
                let text = binding(kind, &format!("{other}{field} = \"{v}\"\n"));
                let m = parse_text(&text).expect_err(&text).0;
                let want = format!("{PATH}: hosts.\"h.example\".{field}:");
                assert!(m.starts_with(&want), "{text}: {m}");
                assert!(!m.contains(v), "{text}: echoes the value: {m}");
                n += 1;
            }
        }
        assert_eq!(n, 12);
    }

    const HOSTS: &str = r#"version = 1
[hosts."gitlab.example.com"]
kind = "gitlab"
token-env = "GITLAB_EXAMPLE_TOKEN"
[hosts."charts.example.com:8443"]
kind = "helm-repo"
username-env = "CHARTS_USER"
password-env = "CHARTS_PASSWORD"
[hosts."registry.example.com"]
kind = "oci"
ca-file = "/etc/ssl/certs/corp-ca.pem"
"#;

    fn binding(kind: &str, fields: &str) -> String {
        format!("version = 1\n[hosts.\"h.example\"]\nkind = \"{kind}\"\n{fields}")
    }

    #[test]
    fn hosts_each_kind_ok() {
        let want: BTreeMap<String, HostBinding> = [
            (
                "gitlab.example.com".to_string(),
                HostBinding::Gitlab {
                    token_env: "GITLAB_EXAMPLE_TOKEN".into(),
                    ca_file: None,
                },
            ),
            (
                "charts.example.com:8443".to_string(),
                HostBinding::HelmRepo {
                    username_env: "CHARTS_USER".into(),
                    password_env: "CHARTS_PASSWORD".into(),
                },
            ),
            (
                "registry.example.com".to_string(),
                HostBinding::Oci {
                    ca_file: "/etc/ssl/certs/corp-ca.pem".into(),
                },
            ),
        ]
        .into();
        assert_eq!(
            parse_text(HOSTS),
            Ok(Layer {
                hosts: Some(want),
                ..Layer::default()
            })
        );
        assert_eq!(parse_text("version = 1\n").unwrap().hosts, None);
    }

    #[test]
    fn hosts_bad_kind() {
        for text in [
            binding("gitlab-ci", ""),
            binding("GitLab", "token-env = \"T\"\n"),
            "version = 1\n[hosts.\"h.example\"]\ntoken-env = \"T\"\n".to_string(),
        ] {
            let got = parse_text(&text).expect_err(&text).0;
            assert!(got.starts_with(&format!("{PATH}: ")), "{text}: {got}");
            assert!(
                got.contains("unknown variant") || got.contains("missing field `kind`"),
                "{text}: {got}"
            );
        }
    }

    #[test]
    fn hosts_missing_field() {
        let rows = [
            ("gitlab", "", "token-env"),
            ("helm-repo", "username-env = \"U\"\n", "password-env"),
            ("helm-repo", "password-env = \"P\"\n", "username-env"),
            ("oci", "", "ca-file"),
        ];
        for (kind, fields, missing) in rows {
            let text = binding(kind, fields);
            let got = parse_text(&text).expect_err(&text).0;
            assert!(got.starts_with(&format!("{PATH}: ")), "{text}: {got}");
            assert!(
                got.contains(&format!("missing field `{missing}`")),
                "{text}: {got}"
            );
        }
    }

    #[test]
    fn hosts_extra_field() {
        let rows = [
            (
                "gitlab",
                "token-env = \"T\"\nusername-env = \"U\"\n",
                "username-env",
            ),
            ("gitlab", "token-env = \"T\"\ntoken = \"secret\"\n", "token"),
            (
                "helm-repo",
                "username-env = \"U\"\npassword-env = \"P\"\ntoken-env = \"T\"\n",
                "token-env",
            ),
            (
                "oci",
                "ca-file = \"/ca.pem\"\ntoken-env = \"T\"\n",
                "token-env",
            ),
        ];
        for (kind, fields, extra) in rows {
            let text = binding(kind, fields);
            let got = parse_text(&text).expect_err(&text).0;
            assert!(got.starts_with(&format!("{PATH}: ")), "{text}: {got}");
            assert!(
                got.contains(&format!("unknown field `{extra}`")),
                "{text}: {got}"
            );
        }
    }

    /// F3 review M: a GitLab host with a private CA keeps its token
    /// binding and adds an optional `ca-file`; `token-env` stays required.
    #[test]
    fn hosts_gitlab_ca_file() {
        let text = binding("gitlab", "token-env = \"T\"\nca-file = \"/ca.pem\"\n");
        let want = HostBinding::Gitlab {
            token_env: "T".into(),
            ca_file: Some("/ca.pem".into()),
        };
        assert_eq!(
            parse_text(&text).unwrap().hosts,
            Some([("h.example".to_string(), want.clone())].into())
        );
        assert_eq!(want.ca_file(), Some(Path::new("/ca.pem")));
        let without = HostBinding::Gitlab {
            token_env: "T".into(),
            ca_file: None,
        };
        assert_eq!(
            parse_text(&binding("gitlab", "token-env = \"T\"\n"))
                .unwrap()
                .hosts,
            Some([("h.example".to_string(), without.clone())].into())
        );
        assert_eq!(without.ca_file(), None);
        let got = parse_text(&binding("gitlab", "ca-file = \"/ca.pem\"\n"))
            .expect_err("token-env stays required")
            .0;
        assert!(got.contains("missing field `token-env`"), "{got}");
    }

    /// F3: a relative `ca-file` would be read relative to the current
    /// directory, i.e. from the scanned repository (untrusted): rejected
    /// at load, so `config show` (the HM build check) catches it too.
    #[test]
    fn hosts_relative_ca_file() {
        for (kind, other) in [("oci", ""), ("gitlab", "token-env = \"T\"\n")] {
            for path in ["ca.pem", "./certs/ca.pem", "~/ca.pem", ""] {
                let text = binding(kind, &format!("{other}ca-file = \"{path}\"\n"));
                assert_eq!(
                    parse_text(&text),
                    Err(Fatal(format!(
                        "{PATH}: hosts.\"h.example\".ca-file: expected an absolute path, got \"{path}\""
                    ))),
                    "{kind} {path}"
                );
            }
            let ok = binding(kind, &format!("{other}ca-file = \"/ca.pem\"\n"));
            assert!(parse_text(&ok).is_ok(), "{kind}");
        }
    }

    #[test]
    fn hosts_bad_key() {
        for key in ["https://x", "", "a b", "a@b", "h:x", "-h.example"] {
            let text =
                format!("version = 1\n[hosts.\"{key}\"]\nkind = \"gitlab\"\ntoken-env = \"T\"\n");
            assert_eq!(
                parse_text(&text),
                Err(Fatal(format!(
                    "{PATH}: invalid host `{key}` in hosts (expected name[:port])"
                ))),
                "{key}"
            );
        }
    }

    /// D99: `[hosts]` keys are ASCII-lowercased at load (port kept); two
    /// keys that differ only in case are one host: a config error naming
    /// both. Non-ASCII stays rejected.
    #[test]
    fn hosts_keys_lowercased_case_duplicates_rejected() {
        let text = "version = 1\n[hosts.\"GitLab.Example.COM:8443\"]\nkind = \"gitlab\"\ntoken-env = \"T\"\n";
        let hosts = parse_text(text).unwrap().hosts.unwrap();
        assert_eq!(
            hosts.keys().collect::<Vec<_>>(),
            ["gitlab.example.com:8443"]
        );
        let text = "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"A\"\n\
                    [hosts.\"GitLab.Example.com\"]\nkind = \"oci\"\nca-file = \"/ca.pem\"\n";
        assert_eq!(
            parse_text(text),
            Err(Fatal(format!(
                "{PATH}: duplicate host in hosts: `GitLab.Example.com` and `gitlab.example.com` \
                 (host names are case-insensitive)"
            )))
        );
        let kelvin =
            "version = 1\n[hosts.\"\u{212A}.example\"]\nkind = \"gitlab\"\ntoken-env = \"T\"\n";
        assert_eq!(
            parse_text(kelvin),
            Err(Fatal(format!(
                "{PATH}: invalid host `\u{212A}.example` in hosts (expected name[:port])"
            )))
        );
    }

    #[test]
    fn hosts_layer_merge_replace() {
        let layer = |text: &str| parse_text(text).unwrap();
        let low = layer(HOSTS);
        let high = layer(&binding("gitlab", "token-env = \"T\"\n"));
        let neither = layer("version = 1\njson = true\n");

        let replaced = Effective::fold(&[low.clone(), high]);
        assert_eq!(replaced.hosts.keys().collect::<Vec<_>>(), ["h.example"]);
        let kept = Effective::fold(&[low, neither]);
        assert_eq!(kept.hosts.len(), 3, "an unset layer keeps lower hosts");
        assert!(Effective::fold(&[]).hosts.is_empty());
    }
}

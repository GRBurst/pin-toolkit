//! The global layer: `<config dir>/pin-toolkit/config.toml` (spec §7.1,
//! §7.2; M5e'). A `toml::Table` pre-pass gives the `version` messages,
//! then a typed parse with `deny_unknown_fields` rejects every other
//! unknown key (D17). Pure: the caller reads the file and names it.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use pin_core::keys::{self, Kind, MAX_CONCURRENCY, name};
use pin_core::policy::PathPrefix;
use pin_core::policy::remote_gate::{Entry, EntryErr, GateMode, REMOTE_READ_SWITCHES, parse_entry};
use pin_core::registry_host::{HostName, PUBLIC_GITLAB, host_key};
use pin_core::run::{normalise_host, valid_gitlab_host};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{
    Fatal, Layer, MAX_LIMIT_MIB, MAX_TAG_LIST_PAGES, PluginLayer, Verbosity, control_free,
    limit_opt, toml_error, value,
};

/// One `[hosts."<host>"]` binding (spec §7.3), exactly one shape per
/// `kind`. Env-var NAMES (and a CA file path) only: secret values are
/// never read or stored here, the generated file may be world-readable.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "kebab-case",
    deny_unknown_fields
)]
pub enum HostBinding {
    /// A GitLab host: optionally the env var holding its `PRIVATE-TOKEN`
    /// (none: anonymous, P §9.11) and a PEM file of extra CA certificates
    /// for that host name (as `Oci`'s `ca_file`; F3 review M).
    Gitlab {
        #[serde(default)]
        token_env: Option<String>,
        #[serde(default)]
        ca_file: Option<PathBuf>,
        /// The own registry host (P §11.2 step 2b); checked before serde
        /// (`host_tables`, D212).
        #[serde(default, deserialize_with = "registry")]
        #[schemars(with = "Option<String>")]
        registry: Option<HostName>,
        /// This host may receive remote reads (P §9.11); unset: the
        /// primary's default ([`super::remote_reads`]).
        #[serde(default)]
        remote_reads: Option<bool>,
        /// The project-path prefixes remote reads are narrowed to, as
        /// written (shown so); each a `PathPrefix`, the list non-empty
        /// (`host_tables`). Set, they imply `remote-reads = true`.
        #[serde(default)]
        remote_read_paths: Option<Vec<String>>,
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

    /// `remote-reads` as it applies: set, else `true` when
    /// `remote-read-paths` is set (P §9.11 rev 8.3.1), else unset.
    pub fn remote_reads(&self) -> Option<bool> {
        match self {
            Self::Gitlab {
                remote_reads,
                remote_read_paths,
                ..
            } => remote_reads.or(remote_read_paths.as_ref().map(|_| true)),
            _ => None,
        }
    }

    /// The binding's env-var names with their key (`token-env`, …).
    fn env_names(&self) -> Vec<(&'static str, &str)> {
        match self {
            Self::Gitlab { token_env, .. } => token_env
                .iter()
                .map(|t| ("token-env", t.as_str()))
                .collect(),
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

/// GitLab's job-scoped CI secrets: no `[hosts]` binding (`token-env`,
/// `username-env`, `password-env`) can name them, so they never go to a
/// host other than the CI instance (D37; decision 20, security review L3;
/// decision 21 b).
pub const JOB_SECRETS: &[&str] = &[
    "CI_JOB_TOKEN",
    "CI_REGISTRY_PASSWORD",
    "CI_DEPENDENCY_PROXY_PASSWORD",
    "CI_DEPLOY_PASSWORD",
];

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GlobalFile {
    #[serde(rename = "version")]
    #[schemars(schema_with = "super::schema::version_schema")]
    _version: IgnoredAny,
    json: Option<bool>,
    /// PD25: `quiet` | `default` | `verbose` (`unknown variant` names no value).
    verbosity: Option<Verbosity>,
    summary: Option<bool>,
    concurrency: Option<u64>,
    #[serde(rename = "gitlab-host")]
    gitlab_host: Option<String>,
    walk: Option<WalkTable>,
    #[serde(rename = "strict-resolution")]
    strict_resolution: Option<bool>,
    hosts: Option<BTreeMap<String, HostBinding>>,
    limits: Option<LimitsTable>,
    #[serde(rename = "trusted-registries")]
    trusted_registries: Option<Vec<String>>,
    #[serde(rename = "trust-gitlab-registry")]
    trust_gitlab_registry: Option<bool>,
    #[serde(rename = "own-path-api")]
    own_path_api: Option<bool>,
    /// P §11.5: global only.
    #[serde(rename = "send-followed-text")]
    send_followed_text: Option<bool>,
    #[serde(rename = "repo-remote-reads")]
    repo_remote_reads: Option<RepoRemoteReadsTable>,
    plugins: Option<PluginsTable>,
    /// P §6.1, D519: each entry checked by [`entry_form`] only.
    #[serde(rename = "trusted-groups")]
    trusted_groups: Option<Vec<String>>,
    /// PD44, D522.
    #[serde(rename = "group-config-in-ci")]
    group_config_in_ci: Option<bool>,
}

/// `[plugins]` in the global file: `gitlab-ci.strict-resolution` only
/// (D349); every other plugin key is a repository key.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PluginsTable {
    #[serde(rename = "gitlab-ci")]
    gitlab_ci: Option<GitlabCiTable>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct GitlabCiTable {
    strict_resolution: Option<bool>,
    /// P §9.9: every file layer (`follow` is repository and env/CLI only,
    /// P §9.6: a global `follow` is an unknown field).
    api_includes: Option<bool>,
    /// D481: every file layer, like `api-includes`.
    api_sources: Option<bool>,
    /// D680: every file layer, like `api-includes`.
    check_upstream: Option<bool>,
    /// D479, D480: `"group/project" = "<url>" | "<local path>"`.
    #[serde(default)]
    sources: BTreeMap<String, String>,
}

/// `[repo-remote-reads]` (P §9.10, global file only): `mode`, checked in
/// [`parse`] (the four words of `GateMode::NAMES`).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct RepoRemoteReadsTable {
    mode: Option<String>,
    allow: Option<Vec<EntryTable>>,
    deny: Option<Vec<EntryTable>>,
}

/// One `[[repo-remote-reads.allow]]` or `deny` entry (P §9.10, D272): the
/// root, and origin, reads, hosts when given. Only the types are checked
/// here; `parse_entry` (pin-core) validates them in T11.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EntryTable {
    root: String,
    origin: Option<String>,
    reads: Option<Vec<String>>,
    hosts: Option<Vec<String>>,
}

/// The entries of one list (`allow` or `deny`) in file order, each through
/// pin-core's `parse_entry` (the one validator, D270); the first invalid
/// entry is an error naming its key and index (F.11), never its value.
/// `None` when the key is absent.
fn remote_entries(
    list: &str,
    entries: Option<&Vec<EntryTable>>,
) -> Result<Option<Vec<Entry>>, String> {
    entries
        .map(|l| {
            l.iter()
                .enumerate()
                .map(|(i, e)| {
                    parse_entry(
                        &e.root,
                        e.origin.as_deref(),
                        e.reads.as_deref(),
                        e.hosts.as_deref(),
                    )
                    .map_err(|err| entry_text(list, i, err))
                })
                .collect()
        })
        .transpose()
}

/// F.11: the message of one invalid entry (`{list}[{i}]` names it).
fn entry_text(list: &str, i: usize, err: EntryErr) -> String {
    let at = format!("repo-remote-reads.{list}[{i}]");
    let names: Vec<&str> = REMOTE_READ_SWITCHES.iter().map(|r| r.name).collect();
    match err {
        EntryErr::Root => {
            format!("{at}.root: expected an absolute, normalised path without control characters")
        }
        EntryErr::Origin => format!(
            "{at}.origin: expected host[:port]/path without scheme, user, query or control characters"
        ),
        EntryErr::ReadsEmpty => {
            format!("{at}.reads: expected a non-empty list; omit the key for every")
        }
        EntryErr::Read(j) => format!(
            "{at}.reads[{j}]: unknown remote read (expected one of {})",
            names.join(", ")
        ),
        EntryErr::ReadsDuplicate => format!("{at}.reads: duplicate remote read"),
        EntryErr::HostsEmpty => {
            format!("{at}.hosts: expected a non-empty list; omit the key for every")
        }
        EntryErr::Host(j) => {
            format!("{at}.hosts[{j}]: invalid GitLab host (expected name[:port])")
        }
        // Remembered entries only (the state file, T16).
        EntryErr::NeverLists | EntryErr::Date => format!("{at}: invalid entry"),
    }
}

/// The structure of the global file (`config schema --global`, D115).
pub(super) fn schema(g: schemars::SchemaGenerator) -> schemars::Schema {
    g.into_root_schema_for::<GlobalFile>()
}

/// `[limits]` (spec §7.2): global file only. Read as wide integers, then
/// checked by [`limit_opt`] (1 to the key's maximum).
#[derive(Deserialize, Default, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct LimitsTable {
    tag_list_pages: Option<u64>,
    tag_list_mib: Option<u64>,
    response_mib: Option<u64>,
    project_units: Option<u64>,
    http_timeout_secs: Option<u64>,
    helper_timeout_secs: Option<u64>,
    retry_attempts: Option<u64>,
    retry_base_ms: Option<u64>,
    retry_cap_ms: Option<u64>,
    retry_budget_secs: Option<u64>,
    retry_after_max_secs: Option<u64>,
}

/// `[walk]` in the global and the repo file (M1): `gitignore` only.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WalkTable {
    pub gitignore: Option<bool>,
}

/// A `[limits]` network knob (O5) or `project-units` (D387): within the
/// registry bounds of key `key`, as `u32` (every such maximum fits).
fn knob(key: &str, v: Option<u64>) -> Result<Option<u32>, String> {
    let Some(Kind::Int { min, max }) = keys::get(key).map(|k| k.kind) else {
        unreachable!("{key} is a registered integer key");
    };
    v.map(|v| value::bounded(key, v, min, max).map(|n| u32::try_from(n).unwrap_or(u32::MAX)))
        .transpose()
}

/// ` at line L, column C` of the `[hosts]` entry `h` in `text`: where an
/// invalid host is, without its text (a pasted token; decision 18).
fn host_at(text: &str, h: &str) -> String {
    let Ok(doc) = toml::de::DeTable::parse(text) else {
        return String::new();
    };
    let hosts = doc.get_ref().iter().find(|(k, _)| k.get_ref() == "hosts");
    let Some(toml::de::DeValue::Table(t)) = hosts.map(|(_, v)| v.get_ref()) else {
        return String::new();
    };
    let key = t.keys().find(|k| k.get_ref() == h);
    key.map(|k| format!(" at {}", super::line_column(text, k.span().start)))
        .unwrap_or_default()
}

/// The `[hosts.h]` keys of `kind = "gitlab"` only (P §9.11).
const GITLAB_ONLY: &[&str] = &["registry", "remote-reads", "remote-read-paths"];

/// Before serde (D212): a gitlab-only key on another kind is named (serde
/// would call it unknown), and `registry` is validated without echoing
/// it. Invalid host names are left to the host check.
fn host_tables(table: &toml::Table) -> Result<(), String> {
    let Some(toml::Value::Table(hosts)) = table.get("hosts") else {
        return Ok(());
    };
    for (h, b) in hosts.iter().filter(|(h, _)| valid_gitlab_host(h)) {
        let Some(b) = b.as_table() else { continue };
        let gitlab = b.get("kind").and_then(toml::Value::as_str) == Some("gitlab");
        if let Some(k) = GITLAB_ONLY.iter().find(|k| !gitlab && b.contains_key(**k)) {
            return Err(format!("hosts.\"{h}\".{k} is only for kind = \"gitlab\""));
        }
        if let Some(v) = b.get("registry").filter(|_| gitlab) {
            let key = format!("hosts.\"{h}\".registry");
            value::registry_host(&key, v.as_str().unwrap_or_default())?;
            if host_key(h).as_deref() == Some(PUBLIC_GITLAB) {
                return Err(format!(
                    "{key} has no effect on gitlab.com (its registry is registry.gitlab.com, step 1)"
                ));
            }
        }
        if let Some(v) = b.get("remote-read-paths").filter(|_| gitlab) {
            read_paths(h, v, b.get("remote-reads"))?;
        }
    }
    Ok(())
}

/// `remote-read-paths` (P §9.11 rev 8.3, D203): a non-empty list of
/// `PathPrefix`es, never with `remote-reads = false`. No entry is echoed;
/// a value of another type is left to serde.
fn read_paths(h: &str, v: &toml::Value, reads: Option<&toml::Value>) -> Result<(), String> {
    let key = format!("hosts.\"{h}\".remote-read-paths");
    let Some(items) = v.as_array() else {
        return Ok(());
    };
    if items.is_empty() {
        return Err(format!("{key} must not be empty"));
    }
    let invalid = |p: &toml::Value| p.as_str().and_then(PathPrefix::parse).is_none();
    if let Some(i) = items.iter().position(invalid) {
        return Err(format!("{key}[{i}]: invalid path prefix"));
    }
    if reads.and_then(toml::Value::as_bool) == Some(false) {
        return Err(format!("{key} needs remote-reads = true"));
    }
    Ok(())
}

/// `registry` after [`host_tables`] checked it.
fn registry<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<HostName>, D::Error> {
    let s = String::deserialize(d)?;
    let host =
        HostName::parse(&s).ok_or_else(|| serde::de::Error::custom("expected host[:port]"))?;
    Ok(Some(host))
}

/// D536 (F2): a `trusted-groups` entry is absolute or `~/…` (not `~`
/// alone) without a `..` component. Pure: no `HOME`, no filesystem, so
/// `config check --global` never resolves an entry; canonicalisation and
/// the below-`HOME` test run when a run reads the file (D519).
pub fn entry_form(e: &str) -> bool {
    (e.starts_with('/') || e.starts_with("~/"))
        && e != "~/"
        && !Path::new(e).components().any(|c| c == Component::ParentDir)
}

/// Parse the global config `text` read from `display` (shown in messages).
pub fn parse(display: &Path, text: &str) -> Result<Layer, Fatal> {
    let p = display.display();
    let fatal = |msg: String| Fatal(format!("{p}: {msg}"));
    let table: toml::Table = toml::from_str(text).map_err(|e| fatal(toml_error(&e, text)))?;
    match table.get("version") {
        None => return Err(fatal("missing `version = 1`".into())),
        Some(toml::Value::Integer(1)) => {}
        Some(_) => return Err(fatal("unsupported version (expected 1)".into())),
    }
    // Before any message that names a key (decision 20, review L2). The
    // entries are left to `parse_entry`, which names the key and index (F.11).
    let mut rest = table.clone();
    rest.remove("repo-remote-reads");
    control_free(&rest).map_err(fatal)?;
    host_tables(&table).map_err(fatal)?;
    let file: GlobalFile = toml::from_str(text).map_err(|e| fatal(toml_error(&e, text)))?;
    if let Some((i, _)) = file
        .trusted_groups
        .iter()
        .flatten()
        .enumerate()
        .find(|(_, e)| !entry_form(e))
    {
        // N1 (K echo rule): the key and the index, never the value.
        let key = name::TRUSTED_GROUPS;
        return Err(fatal(format!("{key}[{i}] must be a folder below $HOME")));
    }
    let remote = file.repo_remote_reads.as_ref();
    let remote_allow =
        remote_entries("allow", remote.and_then(|t| t.allow.as_ref())).map_err(fatal)?;
    let remote_deny =
        remote_entries("deny", remote.and_then(|t| t.deny.as_ref())).map_err(fatal)?;
    if let Some(h) = file
        .hosts
        .iter()
        .flat_map(BTreeMap::keys)
        .find(|h| !valid_gitlab_host(h))
    {
        return Err(fatal(format!(
            "invalid host in hosts{} (expected name[:port])",
            host_at(text, h)
        )));
    }
    for (host, binding) in file.hosts.iter().flatten() {
        for (field, v) in binding.env_names() {
            let key = format!("hosts.\"{host}\".{field}");
            value::env_name(&key, v).map_err(fatal)?;
            // `v` is one of the constant names here, not a value.
            if JOB_SECRETS.contains(&v) {
                return Err(fatal(format!(
                    "{key}: {v} is a job-scoped CI secret, reserved for the CI instance"
                )));
            }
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
    let trusted_registries_set = file.trusted_registries.is_some();
    let trusted = file.trusted_registries.unwrap_or_default();
    let trusted_registries =
        value::registry_prefixes(name::TRUSTED_REGISTRIES, &trusted).map_err(fatal)?;
    // F3: a relative path would be read from the cwd (the scanned repo).
    for (host, binding) in file.hosts.iter().flatten() {
        if let Some(ca_file) = binding.ca_file()
            && !ca_file.is_absolute()
        {
            return Err(fatal(format!(
                "hosts.\"{host}\".ca-file: expected an absolute path"
            )));
        }
    }
    let hosts = file.hosts.map(lowercase_keys).transpose().map_err(fatal)?;
    let limits = file.limits.unwrap_or_default();
    let check = |key: &str, v: Option<u64>, max: u32| {
        limit_opt(&format!("limits.{key}"), v, max).map_err(fatal)
    };
    let knob = |key: &str, v: Option<u64>| knob(key, v).map_err(fatal);
    let gitlab_ci = file.plugins.and_then(|p| p.gitlab_ci);
    let api_includes = gitlab_ci.as_ref().and_then(|t| t.api_includes);
    let api_sources = gitlab_ci.as_ref().and_then(|t| t.api_sources);
    let check_upstream = gitlab_ci.as_ref().and_then(|t| t.check_upstream);
    let sources = (gitlab_ci.as_ref())
        .map(|t| value::sources_table(&t.sources))
        .transpose()
        .map_err(fatal)?
        .unwrap_or_default();
    let plugins = gitlab_ci
        .map(|t| {
            let pl = PluginLayer {
                strict_resolution: t.strict_resolution,
                ..PluginLayer::default()
            };
            ("gitlab-ci".to_string(), pl)
        })
        .into_iter()
        .collect();
    Ok(Layer {
        json: file.json,
        verbosity: file.verbosity,
        summary: file.summary,
        // Bounded by MAX_CONCURRENCY (256), so the cast is lossless.
        concurrency: concurrency.map(|v| v as usize),
        gitlab_host: file.gitlab_host,
        gitignore: file.walk.and_then(|w| w.gitignore),
        strict_resolution: file.strict_resolution,
        hosts,
        trusted_registries,
        trusted_registries_set,
        trust_gitlab_registry: file.trust_gitlab_registry,
        trusted_groups: file.trusted_groups,
        group_config_in_ci: file.group_config_in_ci,
        own_path_api: file.own_path_api,
        follow: None,
        api_includes,
        api_sources,
        check_upstream,
        sources,
        send_followed_text: file.send_followed_text,
        repo_remote_reads: repo_remote_reads(remote).map_err(fatal)?,
        remote_allow,
        remote_deny,
        tag_list_pages: check("tag-list-pages", limits.tag_list_pages, MAX_TAG_LIST_PAGES)?,
        tag_list_mib: check("tag-list-mib", limits.tag_list_mib, MAX_LIMIT_MIB)?,
        response_mib: check("response-mib", limits.response_mib, MAX_LIMIT_MIB)?,
        project_units: knob(name::LIMITS_PROJECT_UNITS, limits.project_units)?,
        http_timeout_secs: knob(name::LIMITS_HTTP_TIMEOUT_SECS, limits.http_timeout_secs)?,
        helper_timeout_secs: knob(name::LIMITS_HELPER_TIMEOUT_SECS, limits.helper_timeout_secs)?,
        retry_attempts: knob(name::LIMITS_RETRY_ATTEMPTS, limits.retry_attempts)?,
        retry_base_ms: knob(name::LIMITS_RETRY_BASE_MS, limits.retry_base_ms)?,
        retry_cap_ms: knob(name::LIMITS_RETRY_CAP_MS, limits.retry_cap_ms)?,
        retry_budget_secs: knob(name::LIMITS_RETRY_BUDGET_SECS, limits.retry_budget_secs)?,
        retry_after_max_secs: knob(
            name::LIMITS_RETRY_AFTER_MAX_SECS,
            limits.retry_after_max_secs,
        )?,
        plugins,
        ..Layer::default()
    })
}

/// `repo-remote-reads.mode`: one of [`GateMode::NAMES`]; the message names
/// the key and the words, never the value.
fn repo_remote_reads(t: Option<&RepoRemoteReadsTable>) -> Result<Option<GateMode>, String> {
    let Some(mode) = t.and_then(|t| t.mode.as_deref()) else {
        return Ok(None);
    };
    GateMode::parse(mode).map(Some).ok_or_else(|| {
        format!(
            "{}: expected allow, ask, ask-once or deny",
            name::REPO_REMOTE_READS_MODE
        )
    })
}

/// D99: the `[hosts]` keys as every lookup sees them, ASCII-lowercased
/// ([`normalise_host`]; the port kept). Two keys that differ only in case
/// bind one host twice: an error naming both. So do `h` and `h:443`
/// (one [`host_key`], D211); the stored key keeps its port.
fn lowercase_keys(
    hosts: BTreeMap<String, HostBinding>,
) -> Result<BTreeMap<String, HostBinding>, String> {
    let mut out: BTreeMap<String, (String, HostBinding)> = BTreeMap::new();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (key, binding) in hosts {
        let norm = normalise_host(&key);
        if let Some((first, _)) = out.get(&norm) {
            return Err(format!(
                "duplicate host in hosts: `{first}` and `{key}` (host names are case-insensitive)"
            ));
        }
        let id = host_key(&key).unwrap_or_else(|| norm.clone());
        if let Some(first) = seen.insert(id, key.clone()) {
            return Err(format!(
                "duplicate host in hosts: `{first}` and `{key}` (port 443 is the default)"
            ));
        }
        out.insert(norm, (key, binding));
    }
    Ok(out.into_iter().map(|(k, (_, b))| (k, b)).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config::Effective;

    const PATH: &str = "home/.config/pin-toolkit/config.toml";

    fn parse_text(text: &str) -> Result<Layer, Fatal> {
        parse(Path::new(PATH), text)
    }

    /// V1e1b.T13 (D480, VD48): the global config accepts a local path (kept
    /// as written, read from a checkout, D649) and URLs; values are checked like
    /// the repository's.
    #[test]
    fn global_sources_local_path_ok() {
        use crate::config::value::SourceValue;
        let layer = parse_text(
            "version = 1\n[plugins.gitlab-ci.sources]\n\"g/lib\" = \"../ci-lib\"\n\
             \"g/web\" = \"https://gitlab.example.com:8443/mirror/web\"\n",
        )
        .unwrap();
        let url = SourceValue::Url {
            host: "gitlab.example.com:8443".into(),
            project: "mirror/web".into(),
        };
        let want = BTreeMap::from([
            (
                "g/lib".to_string(),
                ("g/lib".to_string(), SourceValue::Local("../ci-lib".into())),
            ),
            ("g/web".to_string(), ("g/web".to_string(), url)),
        ]);
        assert_eq!(layer.sources, want);
        let bad = parse_text(
            "version = 1\n[plugins.gitlab-ci.sources]\n\"g/web\" = \"https://glpat-secret@h.example/g/w\"\n",
        );
        let want = format!(
            "{PATH}: plugins.gitlab-ci.sources.\"g/web\": a sources URL must not contain credentials"
        );
        assert_eq!(bad, Err(Fatal(want)));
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

    /// D516: a present `trusted-registries` (`[]` included) is set, an
    /// absent one is not (P §6.2).
    #[test]
    fn global_list_presence() {
        let l = parse_text("version = 1\ntrusted-registries = []\n").unwrap();
        assert!(l.trusted_registries_set && l.trusted_registries.is_empty());
        let l = parse_text("version = 1\ntrusted-registries = [\"ghcr.io/acme\"]\n").unwrap();
        assert!(l.trusted_registries_set);
        assert_eq!(l.trusted_registries.len(), 1);
        let l = parse_text("version = 1\njson = true\n").unwrap();
        assert!(!l.trusted_registries_set && l.trusted_registries.is_empty());
    }

    /// MG.T5 (D519, D536; P §6.1, PT-G13, F2): both group keys are read;
    /// every `trusted-groups` entry is checked by form only (absolute or
    /// `~/…`, not `~` alone, no `..`): no `HOME`, no filesystem, so a
    /// missing folder parses.
    #[test]
    fn global_group_keys() {
        let text = "version = 1\ntrusted-groups = [\"~/w\", \"/abs/not-there\"]\n\
                    group-config-in-ci = true\n";
        let l = parse_text(text).expect("form-valid entries");
        let want = vec!["~/w".to_string(), "/abs/not-there".to_string()];
        assert_eq!(
            (l.trusted_groups, l.group_config_in_ci),
            (Some(want), Some(true))
        );
        let l = parse_text("version = 1\ntrusted-groups = []\ngroup-config-in-ci = false\n");
        let l = l.expect("an empty list");
        assert_eq!(
            (l.trusted_groups, l.group_config_in_ci),
            (Some(vec![]), Some(false))
        );
        let l = parse_text("version = 1\n").expect("no keys");
        assert_eq!((l.trusted_groups, l.group_config_in_ci), (None, None));
        for bad in [
            "relative/x",
            "~",
            "~/",
            "~/a/../b",
            "/a/..",
            "~user/x",
            "./x",
            "",
        ] {
            let text = format!("version = 1\ntrusted-groups = [\"/ok\", \"{bad}\"]\n");
            // N1: the index, not the value.
            let want = format!("{PATH}: trusted-groups[1] must be a folder below $HOME");
            assert_eq!(parse_text(&text), Err(Fatal(want)), "{text}");
        }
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
        // O5 (K.T11): the seven network knobs.
        let layer = parse_text(
            "version = 1\n[limits]\nhttp-timeout-secs = 11\nhelper-timeout-secs = 12\n\
             retry-attempts = 3\nretry-base-ms = 14\nretry-cap-ms = 15\n\
             retry-budget-secs = 0\nretry-after-max-secs = 17\n",
        )
        .unwrap();
        assert_eq!(
            [
                layer.http_timeout_secs,
                layer.helper_timeout_secs,
                layer.retry_attempts,
                layer.retry_base_ms,
                layer.retry_cap_ms,
                layer.retry_budget_secs,
                layer.retry_after_max_secs,
            ],
            [11, 12, 3, 14, 15, 0, 17].map(Some)
        );
        assert_eq!(
            parse_text("version = 1\n"),
            Ok(Layer::default()),
            "no table"
        );
    }

    /// O5 (K.T11): every `limits.*` network knob is checked against its
    /// registry bounds (min and max accepted, min−1 and max+1 rejected).
    #[test]
    fn global_limits_net_knobs_use_registry_bounds() {
        use pin_core::keys::{KEYS, Kind, leaf};
        let knobs: Vec<_> = KEYS
            .iter()
            .filter(|k| k.name.starts_with("limits.") && k.flags.is_empty())
            .collect();
        assert_eq!(knobs.len(), 7, "the seven O5 knobs");
        for k in knobs {
            let Kind::Int { min, max } = k.kind else {
                panic!("{}: {:?}", k.name, k.kind)
            };
            let leaf = leaf(k.name);
            let text = |v: u64| format!("version = 1\n[limits]\n{leaf} = {v}\n");
            let want = format!(
                "{PATH}: {}: expected an integer from {min} to {max}",
                k.name
            );
            assert!(parse_text(&text(min)).is_ok(), "{}: min", k.name);
            assert!(parse_text(&text(max)).is_ok(), "{}: max", k.name);
            assert_eq!(parse_text(&text(max + 1)), Err(Fatal(want.clone())));
            if min > 0 {
                assert_eq!(parse_text(&text(min - 1)), Err(Fatal(want)));
            }
        }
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
            ("version = 2\n", "unsupported version (expected 1)"),
            ("version = \"1\"\n", "unsupported version (expected 1)"),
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

    /// Decision 20 (security review L3, D37) and decision 21 (b): no
    /// `[hosts]` binding (`token-env`, `username-env`, `password-env`)
    /// can name a job-scoped CI secret; those go only to the CI instance.
    /// A non-secret CI variable such as `CI_REGISTRY_USER` stays allowed.
    #[test]
    fn env_bindings_reject_job_scoped_ci_secrets() {
        for v in [
            "CI_JOB_TOKEN",
            "CI_REGISTRY_PASSWORD",
            "CI_DEPENDENCY_PROXY_PASSWORD",
            "CI_DEPLOY_PASSWORD",
        ] {
            let rows = [
                ("gitlab", "token-env", format!("token-env = \"{v}\"\n")),
                (
                    "helm-repo",
                    "username-env",
                    format!("username-env = \"{v}\"\npassword-env = \"CHARTS_PASSWORD\"\n"),
                ),
                (
                    "helm-repo",
                    "password-env",
                    format!("username-env = \"CI_REGISTRY_USER\"\npassword-env = \"{v}\"\n"),
                ),
            ];
            for (kind, field, fields) in rows {
                let text = binding(kind, &fields);
                let m = parse_text(&text).expect_err(&text).0;
                assert_eq!(
                    m,
                    format!(
                        "{PATH}: hosts.\"h.example\".{field}: {v} is a job-scoped \
                         CI secret, reserved for the CI instance"
                    ),
                    "{text}"
                );
            }
        }
        let helm = binding(
            "helm-repo",
            "username-env = \"CI_REGISTRY_USER\"\npassword-env = \"CHARTS_PASSWORD\"\n",
        );
        assert!(parse_text(&helm).is_ok(), "{helm}");
    }

    /// `… at line L, column C` at the end of a message.
    pub(crate) fn has_position(m: &str) -> bool {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        m.rsplit_once(" at line ")
            .and_then(|(_, pos)| pos.split_once(", column "))
            .is_some_and(|(l, c)| digits(l) && digits(c))
    }

    /// Plan-review M5, D124 (orchestrator decisions 12/14): a TOML error
    /// names the key and the position, never the source line (toml's
    /// excerpt) and never a value from the file.
    #[test]
    fn toml_errors_never_echo_the_line() {
        const S: &str = "ghp_0123456789abcdef";
        let host = |kind: &str, rest: &str| {
            format!("version = 1\n[hosts.\"h.example\"]\nkind = \"{kind}\"\n{rest}")
        };
        let rows: Vec<(String, &str, &str)> = vec![
            (
                host("helm-repo", "token-env = \"glpat-abc0123456789\"\n"),
                "glpat-abc0123456789",
                "unknown field `token-env`",
            ),
            (
                host("gitlab", &format!("token_env = \"{S}\"\n")),
                S,
                "unknown field `token_env`",
            ),
            // Decision 14: a value under a typed key (serde's `invalid type`).
            (
                format!("version = 1\nconcurrency = \"{S}\"\n"),
                S,
                "invalid type: string, expected u64",
            ),
            (
                format!("version = 1\njson = \"{S}\"\n"),
                S,
                "invalid type: string, expected a boolean",
            ),
            (
                format!("version = 1\n[limits]\nresponse-mib = \"{S}\"\n"),
                S,
                "invalid type: string, expected u64",
            ),
            (
                format!("version = 1\n[hosts.\"h.example\"]\nkind = \"{S}\"\n"),
                S,
                "unknown variant, expected one of",
            ),
            // A syntax error (unterminated string) on the secret's line.
            (format!("version = 1\njson = \"{S}\n"), S, ""),
        ];
        assert_eq!(rows.len(), 7);
        for (text, secret, want) in &rows {
            let m = parse_text(text).expect_err(text).0;
            assert!(!m.contains(secret), "{text}: echoes the value: {m}");
            assert!(m.contains(want), "{text}: {m}");
            assert!(has_position(&m), "{text}: {m}");
            assert!(!m.contains('\n'), "{text}: {m}");
        }
        // A `[hosts]` binding is buffered (tagged by `kind`): its errors
        // point at the table header.
        let m = parse_text(&rows[1].0).unwrap_err().0;
        assert!(m.ends_with(" at line 2, column 1"), "{m}");
        // The column counts characters, not bytes.
        let line = "hosts = { \"\u{e4}\u{e4}\" = { kind = \"gitlab\", token-env = \"T\", x = 1 } }";
        // (the inner table is buffered too: its error points at its `{`)
        let col = line[..line.find("{ kind").unwrap()].chars().count() + 1;
        let m = parse_text(&format!("version = 1\n{line}\n")).unwrap_err().0;
        assert!(m.ends_with(&format!(" at line 2, column {col}")), "{m}");
        // Values our own checks reject are not echoed either.
        for text in [
            format!("version = \"{S}\"\n"),
            host("oci", &format!("ca-file = \"{S}\"\n")),
        ] {
            let m = parse_text(&text).expect_err(&text).0;
            assert!(!m.contains(S), "{text}: echoes the value: {m}");
        }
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
                    token_env: Some("GITLAB_EXAMPLE_TOKEN".into()),
                    ca_file: None,
                    registry: None,
                    remote_reads: None,
                    remote_read_paths: None,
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
            token_env: Some("T".into()),
            ca_file: Some("/ca.pem".into()),
            registry: None,
            remote_reads: None,
            remote_read_paths: None,
        };
        assert_eq!(
            parse_text(&text).unwrap().hosts,
            Some([("h.example".to_string(), want.clone())].into())
        );
        assert_eq!(want.ca_file(), Some(Path::new("/ca.pem")));
        let without = HostBinding::Gitlab {
            token_env: Some("T".into()),
            ca_file: None,
            registry: None,
            remote_reads: None,
            remote_read_paths: None,
        };
        assert_eq!(
            parse_text(&binding("gitlab", "token-env = \"T\"\n"))
                .unwrap()
                .hosts,
            Some([("h.example".to_string(), without.clone())].into())
        );
        assert_eq!(without.ca_file(), None);
        // M-C.T25a: token-env is optional (P §9.11).
        let tokenless = HostBinding::Gitlab {
            token_env: None,
            ca_file: Some("/ca.pem".into()),
            registry: None,
            remote_reads: None,
            remote_read_paths: None,
        };
        assert_eq!(
            parse_text(&binding("gitlab", "ca-file = \"/ca.pem\"\n"))
                .unwrap()
                .hosts,
            Some([("h.example".to_string(), tokenless)].into())
        );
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
                        "{PATH}: hosts.\"h.example\".ca-file: expected an absolute path"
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
        // Decision 18: the entry's position, never its text.
        let token = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
        for key in ["https://x", "", "a b", "a@b", "h:x", "-h.example", token] {
            let text =
                format!("version = 1\n[hosts.\"{key}\"]\nkind = \"gitlab\"\ntoken-env = \"T\"\n");
            assert_eq!(
                parse_text(&text),
                Err(Fatal(format!(
                    "{PATH}: invalid host in hosts at line 2, column 8 (expected name[:port])"
                ))),
                "{key}"
            );
        }
        let text = format!(
            "version = 1\nhosts.ok = {{ kind = \"oci\", ca-file = \"/c\" }}\nhosts.{token} = {{ kind = \"oci\", ca-file = \"/c\" }}\n"
        );
        assert_eq!(
            parse_text(&text),
            Err(Fatal(format!(
                "{PATH}: invalid host in hosts at line 3, column 7 (expected name[:port])"
            )))
        );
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
                "{PATH}: invalid host in hosts at line 2, column 8 (expected name[:port])"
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

//! One file through one plugin (spec §6.2/§6.3): read, plan (scan → bounded
//! resolve), overlap check, write, rows; [`run_project`] = every routed file
//! of a project, one pass per plugin (D284). `Ctx` carries the run's
//! policy.

#[cfg(any(feature = "oci", feature = "gitlab"))]
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
#[cfg(any(feature = "oci", feature = "gitlab"))]
use std::hash::Hash;
use std::io;
use std::path::{Path, PathBuf};
#[cfg(any(feature = "oci", feature = "gitlab"))]
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::diag::{Diagnostics, WarnClass};
use crate::edit::{Splice, apply, coalesce_comments};
use crate::files::Overlay;
use crate::follow::{NotRead, include_line, overflow_summary, overflow_summary_upstream};
#[cfg(feature = "gitlab")]
use crate::gitlab::{GitLabClient, GitLabHosts};
#[cfg(feature = "helm-repo")]
use crate::helmrepo::{HelmRepoClient, Index, RepoUrl};
use crate::moved::MovedPolicy;
#[cfg(any(feature = "oci", feature = "gitlab"))]
use crate::net::tls::Tls;
#[cfg(feature = "oci")]
use crate::oci::registry::{Creds, RegError, RegistryClient};
#[cfg(feature = "oci")]
use crate::oci::{ChartRef, ImageRef};
use crate::origin::FileId;
use crate::plugin::{
    DynPlugin, Finding, ProjectEnv, ProjectFile, ProjectFiles, ScanError, Selection,
};
use crate::policy::own_path::OwnPathInputs;
use crate::policy::{
    Decision, Location, OwnPath, Policy, ProjectPath, RegistryPrefix, Subject, Where, Whose,
};
use crate::report::{ErrorEntry, Notice, ReasonClass, Report, Row, Skip, Status, VarKeys};
use crate::secret::{Redacted, redact};

mod pass;
#[cfg(test)]
pub(crate) use pass::steps;
mod remote;
pub(crate) use pass::plan;
pub use pass::{PassIn, PassOut, Planned};

/// `pin.release-age-unknown` (spec §6.8): what the release-age guard does when
/// a registry has no timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgePolicy {
    /// Unknown age passes the guard (today's no-op for non-docker.io).
    Allow,
    /// Unknown age blocks an update (skipped, `release age unknown (…)`).
    Block,
}

/// `pin.release-age-undated` (M4b-3, D84): what dates a GitLab tag that is
/// still undated after the Releases API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undated {
    /// No date: `pin.release-age-unknown` decides.
    Unknown,
    /// The tag's commit date (`commit.committed_date`; author-controlled,
    /// hence opt-in).
    CommitDate,
}

/// `--update` policy for one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatePolicy {
    pub enabled: bool,
    pub allow_major: bool,
    /// Release-age guard in days (0 = off).
    pub min_age_days: u32,
    /// The guard for hosts without timestamps (every host but docker.io).
    pub unknown_age: AgePolicy,
    /// `pin.release-age-releases` (M4b-3, D83): ask the GitLab Releases API for
    /// tag dates while the guard is on (default true).
    pub releases: bool,
    /// `pin.release-age-undated` (M4b-3, D84).
    pub undated: Undated,
}

impl UpdatePolicy {
    /// The defaults of `defaults::PIN` (P §7.2, PD16: production reads them
    /// from the toolkit, never from here).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn for_tests() -> Self {
        Self {
            enabled: false,
            allow_major: false,
            min_age_days: 0,
            unknown_age: AgePolicy::Allow,
            releases: true,
            undated: Undated::Unknown,
        }
    }
}

/// The credential one GitLab host gets (D31, D37). Pure data, no client.
#[derive(Clone, PartialEq, Eq)]
pub enum GitlabAuth {
    Anonymous,
    /// `GITLAB_TOKEN` or a global `[hosts]` token (spec §7.3), sent as
    /// `PRIVATE-TOKEN`.
    Private(String),
    /// `CI_JOB_TOKEN`, sent as `JOB-TOKEN`.
    Job(String),
}

impl GitlabAuth {
    /// `(token, is_job_token)`, the `GitLabClient::try_with_tls` arguments.
    pub fn into_parts(self) -> (Option<String>, bool) {
        match self {
            GitlabAuth::Anonymous => (None, false),
            GitlabAuth::Private(t) => (Some(t), false),
            GitlabAuth::Job(t) => (Some(t), true),
        }
    }
}

impl fmt::Debug for GitlabAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitlabAuth::Anonymous => f.write_str("Anonymous"),
            GitlabAuth::Private(_) => f.debug_tuple("Private").field(&Redacted).finish(),
            GitlabAuth::Job(_) => f.debug_tuple("Job").field(&Redacted).finish(),
        }
    }
}

/// The GitLab side of [`ResolverEnv`]: the primary host, the other hosts
/// that resolve, and the tokens with the host they bind to (T-D12).
#[derive(Clone, PartialEq, Eq)]
pub struct GitlabEnv {
    /// Includes resolve here; `GITLAB_TOKEN` is sent only here (D31).
    pub primary: String,
    /// More hosts that resolve (anonymously unless bound below).
    pub hosts: BTreeSet<String>,
    pub gitlab_token: Option<String>,
    pub ci_job_token: Option<String>,
    /// `CI_JOB_TOKEN` is sent only to this host (D37).
    pub ci_server_host: Option<String>,
    /// Host → token value bound by the global config's `[hosts]` (spec
    /// §7.3), sent as `PRIVATE-TOKEN` only to that host, after the env
    /// bindings above. Filled by the front-end; `Debug` prints the hosts only.
    pub bound: BTreeMap<String, String>,
    /// The global config path named by the D45 `not trusted for
    /// credentials` reason (`None` = [`DEFAULT_GLOBAL_CONFIG`]).
    pub global_config: Option<String>,
}

/// The global config path the D45 reason names when the front-end passes
/// none (spec §7.3).
pub const DEFAULT_GLOBAL_CONFIG: &str = "~/.config/pin-toolkit/config.toml";

impl Default for GitlabEnv {
    /// Primary `gitlab.com`, no other host, no token.
    fn default() -> Self {
        Self {
            primary: crate::keys::DEFAULT_GITLAB_HOST.to_string(),
            hosts: BTreeSet::new(),
            gitlab_token: None,
            ci_job_token: None,
            ci_server_host: None,
            bound: BTreeMap::new(),
            global_config: None,
        }
    }
}

impl fmt::Debug for GitlabEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitlabEnv")
            .field("primary", &self.primary)
            .field("hosts", &self.hosts)
            .field("gitlab_token", &redact(&self.gitlab_token))
            .field("ci_job_token", &redact(&self.ci_job_token))
            .field("ci_server_host", &self.ci_server_host)
            .field(
                "bound",
                &self
                    .bound
                    .keys()
                    .map(|h| (h, Redacted))
                    .collect::<BTreeMap<_, _>>(),
            )
            .field("global_config", &self.global_config)
            .finish()
    }
}

/// `vars[name]` unless missing or empty.
fn non_empty(vars: &BTreeMap<String, String>, name: &str) -> Option<String> {
    vars.get(name).filter(|v| !v.is_empty()).cloned()
}

/// A GitLab host name as configured or taken from the environment (the
/// primary host, `gitlab-hosts` entries, `CI_SERVER_HOST`): `name[:port]`
/// with `name` = dot-separated labels of ASCII letters, digits and `-`
/// (no empty label, no label starting or ending with `-`) and `port` =
/// 1..=65535. So no scheme, path, userinfo (`gitlab.com@evil.example`),
/// query or fragment (review-2 L6, M5d final M1/N5). The API base is
/// `https://{host}/api/v4`.
pub fn valid_gitlab_host(h: &str) -> bool {
    let (name, port) = match h.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (h, None),
    };
    let label = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let port_ok = |p: &str| {
        !p.is_empty()
            && p.chars().all(|c| c.is_ascii_digit())
            && p.parse::<u16>().is_ok_and(|n| n > 0)
    };
    name.split('.').all(label) && port.is_none_or(port_ok)
}

/// A host name as every comparison sees it (D99): ASCII-lowercased, the
/// `:port` kept; anything else (non-ASCII included) unchanged, so no
/// Unicode folding. Applied once where a host enters ([`GitlabEnv`]'s
/// sources, a queried host), never to file text.
pub fn normalise_host(h: &str) -> String {
    h.to_ascii_lowercase()
}

/// The `host[:port]` of a `GITLAB_URI` value (a URL or a bare host): an
/// `http://`/`https://` scheme (any case) stripped, cut before the first
/// `/`, `?` or `#` (path, trailing slash, query, fragment).
fn gitlab_uri_host(v: &str) -> &str {
    let rest = ["https://", "http://"]
        .into_iter()
        .find(|s| v.get(..s.len()).is_some_and(|p| p.eq_ignore_ascii_case(s)))
        .map_or(v, |s| &v[s.len()..]);
    rest.find(['/', '?', '#']).map_or(rest, |i| &rest[..i])
}

impl GitlabEnv {
    /// `primary` (the toolkit passes CLI > `PIN_TOOLKIT_GITLAB_HOST`), else
    /// the `GITLAB_URI` host, else `CI_SERVER_HOST`, else `gitlab.com`;
    /// tokens from `GITLAB_TOKEN` and `CI_JOB_TOKEN`. Empty values count as
    /// unset. A `CI_SERVER_HOST` or `GITLAB_URI` host (an `http(s)://`
    /// scheme stripped, cut before `/`, `?` or `#`) that is not a
    /// [`valid_gitlab_host`] is an error, never a fallback: either would be
    /// the default primary, `CI_SERVER_HOST` also the job token's host (M5d
    /// final M1). `GITLAB_URI` never binds `CI_JOB_TOKEN` (D37). A
    /// `GITLAB_URI` with an `@` (userinfo, review H1) is rejected; no error
    /// echoes the value, only the variable's name (decision 18). Every host
    /// (`primary`, `hosts`, the env hosts) is stored [`normalise_host`]d
    /// (D99).
    pub fn from_vars(
        vars: &BTreeMap<String, String>,
        primary: Option<String>,
        hosts: BTreeSet<String>,
    ) -> Result<Self, String> {
        let ci_server_host = non_empty(vars, "CI_SERVER_HOST");
        if let Some(h) = &ci_server_host
            && !valid_gitlab_host(h)
        {
            return Err("CI_SERVER_HOST: invalid GitLab host (expected name[:port])".to_string());
        }
        let uri = non_empty(vars, "GITLAB_URI");
        if uri.as_deref().is_some_and(|v| v.contains('@')) {
            return Err("GITLAB_URI: a GitLab URL must not contain credentials".to_string());
        }
        let uri_host = uri.as_deref().map(gitlab_uri_host);
        if let Some(h) = uri_host
            && !valid_gitlab_host(h)
        {
            return Err(
                "GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])"
                    .to_string(),
            );
        }
        let primary = primary
            .filter(|p| !p.is_empty())
            .or_else(|| uri_host.map(str::to_string))
            .or_else(|| ci_server_host.clone())
            .unwrap_or_else(|| crate::keys::DEFAULT_GITLAB_HOST.to_string());
        Ok(Self {
            primary: normalise_host(&primary),
            hosts: hosts.iter().map(|h| normalise_host(h)).collect(),
            gitlab_token: non_empty(vars, "GITLAB_TOKEN"),
            ci_job_token: non_empty(vars, "CI_JOB_TOKEN"),
            ci_server_host: ci_server_host.as_deref().map(normalise_host),
            bound: BTreeMap::new(),
            global_config: None,
        })
    }

    /// `host` ([`normalise_host`]d, D99) resolves: the primary or one of
    /// `hosts`.
    pub fn enabled(&self, host: &str) -> bool {
        let host = normalise_host(host);
        host == self.primary || self.hosts.contains(&host)
    }

    /// Every host that gets a client: `{primary} ∪ hosts`.
    pub fn resolve_set(&self) -> BTreeSet<String> {
        let mut set = self.hosts.clone();
        set.insert(self.primary.clone());
        set
    }

    /// `GITLAB_TOKEN` for the primary; else `CI_JOB_TOKEN` for
    /// `CI_SERVER_HOST`; else the non-empty `bound` token for `host`; else
    /// anonymous (T-D12, spec §7.3: env bindings win over the global config).
    /// `host` is [`normalise_host`]d (D99); `bound` keys are expected
    /// normalised (the toolkit's `[hosts]` keys are).
    pub fn auth_for(&self, host: &str) -> GitlabAuth {
        self.auth_source(host).0
    }

    /// [`GitlabEnv::auth_for`] with the fixed label of the rule that bound
    /// it, for the `creds gitlab {host}: {label}` debug line (D66; never
    /// the value). The label sits next to the rule, so the line cannot
    /// drift from the rule order.
    pub fn auth_source(&self, host: &str) -> (GitlabAuth, &'static str) {
        let host = normalise_host(host);
        self.auth_by(&|h| h == host)
    }

    /// [`GitlabEnv::auth_for`] of a host in `host_key` form, the form of a
    /// followed file's read (D512, D547): each configured host is compared
    /// in that form too, so `x:443` binds `x`; any other port stays another
    /// host. Elsewhere D99's exact form holds.
    #[cfg_attr(not(feature = "gitlab"), allow(dead_code))]
    pub(crate) fn auth_for_key(&self, key: &str) -> GitlabAuth {
        let same = |h: &str| crate::registry_host::host_key(h).as_deref() == Some(key);
        self.auth_by(&same).0
    }

    /// The credential of the first rule whose configured host is `same`.
    fn auth_by(&self, same: &dyn Fn(&str) -> bool) -> (GitlabAuth, &'static str) {
        if same(&self.primary)
            && let Some(t) = &self.gitlab_token
        {
            return (
                GitlabAuth::Private(t.clone()),
                "GITLAB_TOKEN (PRIVATE-TOKEN)",
            );
        }
        if self.ci_server_host.as_deref().is_some_and(same)
            && let Some(t) = &self.ci_job_token
        {
            return (GitlabAuth::Job(t.clone()), "CI_JOB_TOKEN (JOB-TOKEN)");
        }
        let bound = self.bound.iter().find(|(k, _)| same(k));
        if let Some((_, t)) = bound.filter(|(_, t)| !t.is_empty()) {
            return (
                GitlabAuth::Private(t.clone()),
                "[hosts] token-env binding (PRIVATE-TOKEN)",
            );
        }
        (GitlabAuth::Anonymous, "anonymous")
    }
}

/// The registry credential variables read from the env map (PR-M2).
pub const REGISTRY_VARS: [&str; 3] = ["DOCKERHUB_USER", "DOCKERHUB_TOKEN", "GITHUB_TOKEN"];

/// [`REGISTRY_VARS`] present in the env map (empty values dropped).
/// `Debug` prints the names only (T-D29).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RegistryEnv(BTreeMap<String, String>);

impl RegistryEnv {
    fn from_vars(vars: &BTreeMap<String, String>) -> Self {
        Self(
            REGISTRY_VARS
                .iter()
                .filter_map(|v| non_empty(vars, v).map(|val| (v.to_string(), val)))
                .collect(),
        )
    }

    #[cfg_attr(not(feature = "oci"), allow(dead_code))]
    fn get(&self, var: &str) -> Option<String> {
        self.0.get(var).cloned()
    }
}

impl fmt::Debug for RegistryEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.0.keys().map(|k| (k, Redacted)))
            .finish()
    }
}

/// Where registry auth files may live (design §6.1), from the env map:
/// non-empty raw values; [`crate::oci`]'s candidate list judges relative
/// ones. No home field: [`ResolverEnv::home`] is the one source. Paths
/// only, no secrets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CredLocations {
    /// `REGISTRY_AUTH_FILE`.
    pub registry_auth_file: Option<PathBuf>,
    /// `DOCKER_CONFIG` (a directory holding `config.json`).
    pub docker_config: Option<PathBuf>,
    /// `XDG_RUNTIME_DIR`.
    pub xdg_runtime_dir: Option<PathBuf>,
    /// `XDG_CONFIG_HOME`.
    pub xdg_config_home: Option<PathBuf>,
    /// The absolute `PATH` entries (credential helpers).
    pub path: Vec<PathBuf>,
    /// The credential-helper environment (design §6.5).
    pub helper_env: HelperEnv,
}

impl CredLocations {
    /// `REGISTRY_AUTH_FILE`, `DOCKER_CONFIG`, `XDG_RUNTIME_DIR` and
    /// `XDG_CONFIG_HOME` from the env map (empty values dropped, relative
    /// ones kept for the candidate list to judge); `PATH` keeps only its
    /// absolute entries.
    pub fn from_vars(vars: &BTreeMap<String, String>) -> Self {
        let path_var = |name: &str| non_empty(vars, name).map(PathBuf::from);
        Self {
            registry_auth_file: path_var("REGISTRY_AUTH_FILE"),
            docker_config: path_var("DOCKER_CONFIG"),
            xdg_runtime_dir: path_var("XDG_RUNTIME_DIR"),
            xdg_config_home: path_var("XDG_CONFIG_HOME"),
            path: non_empty(vars, "PATH")
                .map(|p| {
                    std::env::split_paths(&p)
                        .filter(|d| d.is_absolute())
                        .collect()
                })
                .unwrap_or_default(),
            helper_env: HelperEnv::from_vars(vars),
        }
    }
}

/// Variables a credential helper gets by name (design §6.5, H3).
const HELPER_VARS: [&str; 28] = [
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TMPDIR",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "DBUS_SESSION_BUS_ADDRESS",
    "GNUPGHOME",
    "GPG_AGENT_INFO",
    "GPG_TTY",
    "SSH_AUTH_SOCK",
    "http_proxy",
    "HTTP_PROXY",
    "https_proxy",
    "HTTPS_PROXY",
    "no_proxy",
    "NO_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NIX_SSL_CERT_FILE",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "DOCKER_CONFIG",
];

/// Variable-name prefixes a credential helper gets (design §6.5).
const HELPER_PREFIXES: [&str; 7] = [
    "XDG_",
    "LC_",
    "AWS_",
    "CLOUDSDK_",
    "GOOGLE_",
    "AZURE_",
    "PASSWORD_STORE_",
];

/// pin-toolkit's own credential variables: never in a helper's
/// environment, whatever the allow-list says.
const HELPER_DENIED: [&str; 5] = [
    "GITLAB_TOKEN",
    "CI_JOB_TOKEN",
    "GITHUB_TOKEN",
    "DOCKERHUB_TOKEN",
    "DOCKERHUB_USER",
];

/// The environment of a credential-helper child (design §6.5, H3): the
/// allow-listed variables of the env map, and `PATH` rebuilt from its
/// absolute entries only (left out when there are none: an empty `PATH`
/// would mean the cwd). pin-toolkit's own credential variables are
/// denied by name, and [`ResolverEnv`] drops every variable that holds
/// one of its tokens. The child gets `env_clear()` plus this map, never the inherited
/// process env. `Debug` prints the names only (values may be secrets,
/// e.g. `AWS_SECRET_ACCESS_KEY`).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HelperEnv(BTreeMap<String, String>);

impl HelperEnv {
    /// The allow-listed variables of `vars` plus the absolute `PATH`.
    pub fn from_vars(vars: &BTreeMap<String, String>) -> Self {
        let allowed = |name: &str| {
            !HELPER_DENIED.contains(&name)
                && (HELPER_VARS.contains(&name)
                    || HELPER_PREFIXES.iter().any(|p| name.starts_with(p)))
        };
        let mut env: BTreeMap<String, String> = vars
            .iter()
            .filter(|(k, _)| allowed(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let absolute = vars
            .get("PATH")
            .map(|p| {
                std::env::split_paths(p)
                    .filter(|d| d.is_absolute())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if !absolute.is_empty()
            && let Some(path) = std::env::join_paths(absolute)
                .ok()
                .and_then(|p| p.into_string().ok())
        {
            env.insert("PATH".to_string(), path);
        }
        Self(env)
    }

    /// One variable's value.
    #[cfg(test)]
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// The variables, by name.
    #[cfg_attr(not(feature = "oci"), allow(dead_code))]
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Without every variable whose value is one of the non-empty
    /// `secrets`: an allowed name (e.g. a `[hosts]` token-env variable
    /// `AWS_…`) never carries one of pin-toolkit's tokens to a helper.
    pub fn without_values<'a>(mut self, secrets: impl IntoIterator<Item = &'a str>) -> Self {
        let secrets: BTreeSet<&str> = secrets.into_iter().filter(|s| !s.is_empty()).collect();
        self.0.retain(|_, v| !secrets.contains(v.as_str()));
        self
    }
}

impl fmt::Debug for HelperEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// A credential helper's working directory (design §6.5, H3): `home`
/// when it is absolute and `is_dir` holds for it (review L2: a missing
/// HOME would fail every spawn), else `/`; never the repository.
#[cfg_attr(not(feature = "oci"), allow(dead_code))]
pub(crate) fn helper_cwd(home: Option<&Path>, is_dir: impl Fn(&Path) -> bool) -> PathBuf {
    home.filter(|h| h.is_absolute() && is_dir(h))
        .map_or_else(|| PathBuf::from("/"), Path::to_path_buf)
}

/// Test hook: base-URL overrides of the resolvers (`test-support`, D38).
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct BaseUrls {
    /// Registry host → base URL (`RegistryClient` `base_urls`).
    pub registry: HashMap<String, String>,
    /// Docker Hub API base (`RegistryClient::with_hub_base`).
    pub hub: Option<String>,
    /// GitLab host → API base (default `https://{host}/api/v4`).
    pub gitlab: BTreeMap<String, String>,
    /// `RepoUrl::host_key` → base of a classic Helm repository's host.
    pub helm: BTreeMap<String, String>,
}

/// Resource limits of the user's machine (spec §7.2 `[limits]`): set from
/// the global config, env and CLI only, never by a repository. The
/// defaults are the built-in caps; `ResolverEnv::default()` has them too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Pages read per tag list (registry and GitLab).
    pub tag_list_pages: u32,
    /// Total MiB of all pages' bodies per tag list.
    pub tag_list_mib: u32,
    /// MiB per response body (tag-list pages, GitLab API bodies).
    pub response_mib: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            tag_list_pages: crate::keys::DEFAULT_TAG_LIST_PAGES,
            tag_list_mib: crate::keys::DEFAULT_TAG_LIST_MIB,
            response_mib: crate::keys::DEFAULT_RESPONSE_MIB,
        }
    }
}

impl Limits {
    /// `tag_list_mib` in bytes (saturating: a huge value is no cap).
    pub fn tag_list_bytes(&self) -> usize {
        mib_bytes(self.tag_list_mib)
    }

    /// `response_mib` in bytes (saturating).
    pub fn response_bytes(&self) -> usize {
        mib_bytes(self.response_mib)
    }
}

fn mib_bytes(mib: u32) -> usize {
    (mib as usize).saturating_mul(1024 * 1024)
}

/// The login of a `[hosts]` helm-repo binding.
#[derive(Clone)]
pub struct BasicAuth {
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for BasicAuth {
    /// Neither value: debug output must not show a secret (D125).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BasicAuth(..)")
    }
}

/// What resolvers are built from: read once per run, from the env map the
/// front-end passes (no process-env reads below the binary edge).
#[derive(Debug, Clone, Default)]
pub struct ResolverEnv {
    /// Home directory (`~/.docker/config.json` credentials).
    pub home: Option<PathBuf>,
    pub gitlab: GitlabEnv,
    pub registry: RegistryEnv,
    /// Where registry auth files may live (design §6.1).
    pub cred_locations: CredLocations,
    /// Debug lines, retry policy and clock of every resolver client
    /// (D64, D66); the default is quiet with the real clock.
    pub net: crate::net::NetConfig,
    /// TLS trust inputs (F3, D74): `SSL_CERT_FILE`/`SSL_CERT_DIR` of the
    /// env map; the front-end adds the `[hosts]` CA files.
    pub tls: crate::net::tls::TlsEnv,
    /// Resource caps of the clients (`[limits]`); the front-end sets them.
    pub limits: Limits,
    /// `[hosts]` helm-repo bindings by `host_key`; `None`: a variable is
    /// unset or empty.
    pub helm_repos: BTreeMap<String, Option<BasicAuth>>,
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub base_urls: BaseUrls,
}

impl ResolverEnv {
    /// `home` = `HOME` (empty = unset; a relative one is kept but reads
    /// no `~` auth file and is never the helper cwd, so nothing
    /// cwd-relative is read), `gitlab` = [`GitlabEnv::from_vars`] (its
    /// error is this one's), `registry` = [`REGISTRY_VARS`] from `vars`,
    /// `cred_locations` = [`CredLocations::from_vars`], `tls` =
    /// [`TlsEnv::from_vars`](crate::net::tls::TlsEnv::from_vars).
    pub fn from_vars(
        vars: &BTreeMap<String, String>,
        primary: Option<String>,
        hosts: BTreeSet<String>,
    ) -> Result<Self, String> {
        Ok(Self {
            home: non_empty(vars, "HOME").map(PathBuf::from),
            gitlab: GitlabEnv::from_vars(vars, primary, hosts)?,
            registry: RegistryEnv::from_vars(vars),
            cred_locations: CredLocations::from_vars(vars),
            net: crate::net::NetConfig::default(),
            tls: crate::net::tls::TlsEnv::from_vars(vars),
            limits: Limits::default(),
            helm_repos: BTreeMap::new(),
            #[cfg(feature = "test-support")]
            base_urls: BaseUrls::default(),
        })
    }

    /// Registry credentials over all tiers (design §6.1): env-map
    /// variables, then the auth files of `home` and `cred_locations`;
    /// never the process env (PR-M2).
    #[cfg(feature = "oci")]
    pub(crate) fn creds(&self) -> Creds {
        let mut loc = self.cred_locations.clone();
        loc.helper_env = self.helper_env();
        Creds::load(self.home.as_deref(), &loc, |v| self.registry.get(v))
            .with_helper_timeout(self.net.helper_timeout)
    }

    /// What a credential helper sees of the environment.
    #[cfg(feature = "oci")]
    fn helper_env(&self) -> HelperEnv {
        // pin-toolkit's tokens never reach a helper, under any name
        // (`[hosts]` token-env variables included: only their values are
        // known here).
        let g = &self.gitlab;
        let registry = ["DOCKERHUB_TOKEN", "GITHUB_TOKEN"].map(|v| self.registry.get(v));
        let helm = self.helm_repos.values().flatten();
        let tokens = [&g.gitlab_token, &g.ci_job_token]
            .into_iter()
            .chain(&registry)
            .flatten()
            .map(String::as_str)
            .chain(g.bound.values().map(String::as_str))
            .chain(helm.map(|login| login.password.as_str()));
        let env = self.cred_locations.helper_env.clone();
        env.without_values(tokens)
    }

    /// [`ResolverEnv::from_vars`] over the process environment (UTF-8
    /// variables only) with `primary` and no other GitLab host: for the
    /// pin-ci driver and the live/oracle tests. A process-env reader below
    /// the binary edge: test helpers only (PR-L9). Panics on an invalid
    /// `CI_SERVER_HOST`.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn from_process(primary: &str) -> Self {
        let vars: BTreeMap<String, String> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        Self::from_vars(&vars, Some(primary.to_string()), BTreeSet::new())
            .unwrap_or_else(|e| panic!("{e}"))
    }
}

/// One resolver entry point's results for one run (§6.7, D19), keyed by
/// lookup. Values include errors, so one key cannot get two outcomes; the
/// `OnceCell` coalesces concurrent lookups of the same key. `Ctx` is
/// single-threaded (futures are joined, never spawned): `RefCell` + `Rc`.
#[cfg(any(feature = "oci", feature = "gitlab"))]
struct Memo<K, V>(RefCell<HashMap<K, Rc<tokio::sync::OnceCell<V>>>>);

#[cfg(any(feature = "oci", feature = "gitlab"))]
impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self(RefCell::new(HashMap::new()))
    }
}

#[cfg(any(feature = "oci", feature = "gitlab"))]
impl<K: Eq + Hash, V: Clone> Memo<K, V> {
    /// The result for `k`: computed by `f` on the first call, shared by
    /// every concurrent and later call.
    async fn get<F: Future<Output = V>>(&self, k: K, f: impl FnOnce() -> F) -> V {
        // The borrow ends before the await.
        let cell = Rc::clone(self.0.borrow_mut().entry(k).or_default());
        cell.get_or_init(f).await.clone()
    }
}

/// The memos of the `Ctx` entry points (§6.7 keys).
#[cfg(any(feature = "oci", feature = "gitlab"))]
#[derive(Default)]
struct Memos {
    /// `(host, api_repo, effective_tag)` → manifest digest.
    #[cfg(feature = "oci")]
    digest: Memo<(String, String, String), Result<String, RegError>>,
    /// `(host, api_repo, tag)` → chart manifest digest (C5; separate from
    /// `digest`: a GET plus the helm config check).
    #[cfg(feature = "oci")]
    chart_digest: Memo<(String, String, String), Result<String, RegError>>,
    /// `(host, api_repo)` → tag list.
    #[cfg(feature = "oci")]
    tags: Memo<(String, String), Result<Vec<String>, RegError>>,
    /// `(host, api_repo)` → tag push times.
    #[cfg(feature = "oci")]
    times: Memo<(String, String), Result<BTreeMap<String, i64>, RegError>>,
    /// `(host, project, ref)` → commit SHA (`host` = the primary when the
    /// caller passes `None`).
    #[cfg(feature = "gitlab")]
    gitlab: Memo<(String, String, String), Result<String, String>>,
    /// `(host, project)` → GitLab tag list (M4b-2; `host` as above).
    #[cfg(feature = "gitlab")]
    gitlab_tags: Memo<(String, String), Result<Vec<crate::git::Tag>, String>>,
    /// `(host, project)` → GitLab release dates by tag (M4b-3, D83; `host`
    /// as above).
    #[cfg(feature = "gitlab")]
    gitlab_releases: Memo<(String, String), Result<BTreeMap<String, i64>, String>>,
    /// Index URL → the parsed `index.yaml` (M8b, D740).
    #[cfg(feature = "helm-repo")]
    helm_index: Memo<String, Result<Rc<Index>, String>>,
}

/// One project's settings (P §8.9, §5.9; D198): its pinning policy, its
/// moved-tag guard, its GitLab hosts and the inputs of its own registry
/// path.
#[derive(Debug, Clone)]
pub struct ProjectSettings {
    pub policy: Arc<Policy>,
    pub moved: MovedPolicy,
    /// The project's `gitlab-hosts` (the primary always resolves).
    pub hosts: BTreeSet<String>,
    pub own: OwnPathInputs,
    /// The project's name in its notes (`project {name}: …`) when more
    /// than one project runs; `None`: unprefixed (MG.T3c, D594).
    pub name: Option<String>,
}

impl ProjectSettings {
    /// `style = digest` and `update` for every reference, no rules, no
    /// trust inputs, the default moved-tag guard, no `gitlab-hosts`.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn for_tests(update: UpdatePolicy) -> Self {
        use crate::moved::MovedSpec;
        use crate::policy::{BaseSettings, Style};
        let base = BaseSettings {
            style: Style::Digest,
            update,
        };
        Self {
            policy: Arc::new(Policy::new(base, Vec::new(), Arc::default())),
            moved: MovedPolicy::compile(MovedSpec::for_tests()).expect("no rules"),
            hosts: BTreeSet::new(),
            own: OwnPathInputs::default(),
            name: None,
        }
    }
}

/// One line about a project's derived own registry path (P §11.2, D197),
/// printed by the front end after the project's run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustLine {
    /// The path (`host[:port]/path`) and the step it came from (`-v` note).
    Known { path: String, from: &'static str },
    /// No derived path: a warning when `warn`, else a `-v` note.
    Unknown { reason: String, warn: bool },
}

/// A derivation's memo value and its trust line.
type Derived = (Result<RegistryPrefix, String>, TrustLine);

/// Per-run context: policy, clock, the per-run memo and lazily built,
/// feature-gated resolvers (D36). Plugins resolve only through its entry
/// points (D38).
pub struct Ctx {
    pub now_unix: i64,
    /// The moved-tag guard (M4b-3, D80/D81).
    pub moved: MovedPolicy,
    // Read only by the resolver builders; never exposed to plugins (D37/D38).
    #[cfg_attr(not(any(feature = "oci", feature = "gitlab")), allow(dead_code))]
    env: ResolverEnv,
    /// The current project's GitLab hosts ([`Ctx::set_project`]); `None`:
    /// `env.gitlab.hosts` (a run without projects).
    project_hosts: Option<BTreeSet<String>>,
    /// The current project's pinning policy (P §8.9).
    policy: Arc<Policy>,
    /// The current project's own registry path inputs (P §11.2).
    own: OwnPathInputs,
    /// The derived own registry path or why it is unknown: derived once
    /// per project (D190).
    own_path: tokio::sync::OnceCell<Result<RegistryPrefix, String>>,
    /// Trust lines not yet taken (D197).
    trust_lines: Mutex<Vec<TrustLine>>,
    #[cfg(any(feature = "oci", feature = "gitlab"))]
    memo: Memos,
    /// The TLS trust of every client of the run (F3), built on first use.
    #[cfg(any(feature = "oci", feature = "gitlab"))]
    tls: OnceCell<Result<Tls, String>>,
    #[cfg(feature = "oci")]
    oci: OnceCell<Result<RegistryClient, String>>,
    #[cfg(feature = "gitlab")]
    gitlab: OnceCell<Result<GitLabHosts, String>>,
    #[cfg(feature = "helm-repo")]
    helm: OnceCell<Result<HelmRepoClient, String>>,
    /// The run's diagnostics (D216, D447): the follow phase's warnings.
    diag: Option<Arc<Diagnostics>>,
    /// The `(label, text)` pairs warned about (D447); no label for a
    /// checkout (D650).
    warned: Mutex<BTreeSet<(String, String)>>,
    /// The `(label, text)` pairs of unread-include notes (D563).
    noted: Mutex<BTreeSet<(String, String)>>,
    /// The `sources` notes given (V1e-1b D478): one per text and project
    /// (D594).
    noted_text: Mutex<BTreeSet<String>>,
    /// The current project's name in its notes ([`ProjectSettings::name`]).
    project_name: Option<String>,
    /// The distinct `follow` warnings of the current pass (D505).
    in_pass: AtomicUsize,
    /// The cap of the current pass hid a line about a copy that was read
    /// after GitLab could not be asked (D686).
    fallback_hidden: AtomicBool,
    /// The untrusted hosts followed text was sent to (D448, L5).
    followed_sent: Mutex<BTreeSet<String>>,
    /// One read per `(host, project, ref as sent, file)` and run (§F.4).
    #[cfg_attr(not(feature = "gitlab"), allow(dead_code))] // no reads without GitLab
    files: Mutex<HashMap<FileKey, FileSlot>>,
    /// The local copies read (D653).
    #[cfg(feature = "local")]
    local: remote::LocalReads,
}

/// Distinct `follow` warnings shown per pass (D505).
const FOLLOW_WARNINGS: usize = 50;

/// A followed file's memo key: host, project, ref as sent, file (§F.4).
type FileKey = (String, String, String, String);
/// A followed file's one read (§F.4).
type FileSlot = Arc<tokio::sync::OnceCell<Result<Arc<str>, NotRead>>>;

impl Ctx {
    /// [`Ctx::for_run`] with [`ProjectSettings::for_tests`]`(update)`.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn new(update: UpdatePolicy, now_unix: i64, env: ResolverEnv) -> Self {
        Self::for_run(ProjectSettings::for_tests(update), now_unix, env)
    }

    /// The run's context with the policy and moved-tag guard of `s`;
    /// builds nothing (resolvers are created on first use). GitLab hosts
    /// are gated by `env.gitlab.hosts` until [`Ctx::set_project`].
    pub fn for_run(s: ProjectSettings, now_unix: i64, env: ResolverEnv) -> Self {
        Self {
            policy: s.policy,
            now_unix,
            moved: s.moved,
            env,
            project_hosts: None,
            own: s.own,
            own_path: tokio::sync::OnceCell::new(),
            trust_lines: Mutex::default(),
            #[cfg(any(feature = "oci", feature = "gitlab"))]
            memo: Memos::default(),
            #[cfg(any(feature = "oci", feature = "gitlab"))]
            tls: OnceCell::new(),
            #[cfg(feature = "oci")]
            oci: OnceCell::new(),
            #[cfg(feature = "gitlab")]
            gitlab: OnceCell::new(),
            #[cfg(feature = "helm-repo")]
            helm: OnceCell::new(),
            diag: None,
            warned: Mutex::default(),
            noted: Mutex::default(),
            noted_text: Mutex::default(),
            project_name: s.name,
            in_pass: AtomicUsize::new(0),
            fallback_hidden: AtomicBool::new(false),
            followed_sent: Mutex::default(),
            files: Mutex::default(),
            #[cfg(feature = "local")]
            local: remote::LocalReads::default(),
        }
    }

    /// The run's diagnostics collector (D216, D447).
    pub fn with_diagnostics(self, d: Arc<Diagnostics>) -> Self {
        Self {
            diag: Some(d),
            ..self
        }
    }

    /// One `follow` warning `include <label> <text>` per `(label, text)`
    /// and run (D447), at most [`FOLLOW_WARNINGS`] per pass (D505);
    /// nothing without a collector.
    pub(crate) fn warn_follow_once(&self, label: &str, text: &str) {
        let Some(diag) = &self.diag else { return };
        let mut warned = self.warned.lock().unwrap_or_else(PoisonError::into_inner);
        let new = warned.insert((label.to_string(), text.to_string()));
        if new && self.in_pass.fetch_add(1, Ordering::Relaxed) < FOLLOW_WARNINGS {
            diag.warn(WarnClass::Follow, None, None, include_line(label, text));
        }
    }

    /// One `follow` warning `text`, a line of
    /// [`upstream_failed`](crate::follow::upstream_failed), per text and run,
    /// counted as [`Ctx::warn_follow_once`]'s are (D505).
    pub(crate) fn warn_follow_text_once(&self, text: &str) {
        let Some(diag) = &self.diag else { return };
        let mut warned = self.warned.lock().unwrap_or_else(PoisonError::into_inner);
        if !warned.insert((String::new(), text.to_string())) {
            return;
        }
        if self.in_pass.fetch_add(1, Ordering::Relaxed) < FOLLOW_WARNINGS {
            diag.warn(WarnClass::Follow, None, None, text);
        } else {
            self.fallback_hidden.store(true, Ordering::Relaxed);
        }
    }

    /// One warning `text` per text and run, about a checkout that is not
    /// read (D650, D648); nothing without a collector.
    pub(crate) fn warn_local_once(&self, class: WarnClass, text: &str) {
        let Some(diag) = &self.diag else { return };
        let mut warned = self.warned.lock().unwrap_or_else(PoisonError::into_inner);
        if warned.insert((String::new(), text.to_string())) {
            diag.warn(class, None, None, text);
        }
    }

    /// One `verbose` note `include <label> <text>` per `(label, text)` and
    /// run (D563); nothing without a collector.
    pub(crate) fn note_follow_once(&self, label: &str, text: &str) {
        let Some(diag) = &self.diag else { return };
        let mut noted = self.noted.lock().unwrap_or_else(PoisonError::into_inner);
        if noted.insert((label.to_string(), text.to_string())) {
            diag.note(None, None, include_line(label, text));
        }
    }

    /// One `verbose` note `text` per text and project (D478: a `sources`
    /// entry passed over; D594: `project {name}: ` before it when the
    /// project is named); nothing without a collector.
    pub(crate) fn note_follow_text_once(&self, text: &str) {
        let Some(diag) = &self.diag else { return };
        let noted = self.noted_text.lock();
        if noted
            .unwrap_or_else(PoisonError::into_inner)
            .insert(text.to_string())
        {
            match &self.project_name {
                Some(name) => diag.note(None, None, format!("project {name}: {text}")),
                None => diag.note(None, None, text),
            }
        }
    }

    /// Ends a pass's `follow` warnings: one summary of those not shown
    /// (D505, D686).
    pub(crate) fn flush_follow_overflow(&self) {
        let n = self.in_pass.swap(0, Ordering::Relaxed);
        let summary = match self.fallback_hidden.swap(false, Ordering::Relaxed) {
            true => overflow_summary_upstream,
            false => overflow_summary,
        };
        if n > FOLLOW_WARNINGS {
            self.warn_follow(summary(n - FOLLOW_WARNINGS));
        }
    }

    /// One `follow` warning `text`: the phase's summary lines (D504).
    fn warn_follow(&self, text: String) {
        if let Some(diag) = &self.diag {
            diag.warn(WarnClass::Follow, None, None, text);
        }
    }

    /// `host` received followed text and is not trusted (D448).
    pub(crate) fn record_followed_sent(&self, host: &str) {
        let sent = self.followed_sent.lock();
        sent.unwrap_or_else(PoisonError::into_inner)
            .insert(host.to_string());
    }

    /// The untrusted hosts followed text was sent to, sorted (L5, D448).
    pub fn followed_sent(&self) -> Vec<String> {
        let sent = self.followed_sent.lock();
        let sent = sent.unwrap_or_else(PoisonError::into_inner);
        sent.iter().cloned().collect()
    }

    /// `send-followed-text` of the current project's policy (D448).
    pub fn send_followed_text(&self) -> bool {
        self.policy.send_followed_text()
    }

    /// The run's moved-tag guard (M4b-3): rules compiled by the front end.
    pub fn with_moved(self, moved: MovedPolicy) -> Self {
        Self { moved, ..self }
    }

    /// One project's policy and resolvable GitLab hosts (P §5.9). The memo,
    /// TLS, OCI and GitLab clients stay the run's (PD6; R5: memo keys hold
    /// no policy).
    pub fn set_project(&mut self, s: ProjectSettings) {
        self.policy = s.policy;
        self.moved = s.moved;
        self.project_hosts = Some(s.hosts.iter().map(|h| normalise_host(h)).collect());
        self.own = s.own;
        self.own_path = tokio::sync::OnceCell::new();
        self.project_name = s.name;
        let noted = self.noted_text.get_mut();
        noted.unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// `l` may receive pushes as ours (P §11.3): `pin.own` alone never
    /// makes a destination trusted (PT-C20).
    pub async fn trusted_destination(&self, l: &Location) -> bool {
        let trust = self.policy.trust();
        trust.ours(l, None) || (is_registry(l) && trust.ours(l, self.derived().await))
    }

    /// The current project's derived own registry path (P §11.2, D195).
    async fn derived(&self) -> Option<&RegistryPrefix> {
        self.derivation().await.as_ref().ok()
    }

    /// The memo of [`Ctx::derive`]: one derivation and one trust line per
    /// project.
    async fn derivation(&self) -> &Result<RegistryPrefix, String> {
        self.own_path.get_or_init(|| self.derive()).await
    }

    /// [`derive_own_path`](crate::policy::derive_own_path) with step 3's
    /// projects-API read; records the outcome's trust line.
    async fn derive(&self) -> Result<RegistryPrefix, String> {
        let (outcome, line) = match crate::policy::derive_own_path(&self.own) {
            OwnPath::Known { prefix, from } => known_line(prefix, from),
            OwnPath::Unknown { reason, warn } => unknown_line(reason, warn),
            OwnPath::Ask { addr, project } => self.ask(&addr, &project).await,
        };
        self.trust_lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
        outcome
    }

    /// Step 3: one redirect-free projects-API read at the configured
    /// address `addr` with the token bound to it (D196, D211), mapped per
    /// §F.8; a returned prefix must be a registry path (L11).
    #[cfg(feature = "gitlab")]
    async fn ask(&self, addr: &str, project: &ProjectPath) -> Derived {
        use crate::gitlab::ProjectLookup;
        let (token, job) = self.env.gitlab.auth_for(addr).into_parts();
        let client = self
            .tls()
            .and_then(|tls| GitLabClient::remote_read(self.gitlab_base(addr), token, job, tls));
        let lookup = match client {
            Ok(c) => {
                let c = c
                    .with_net(self.env.net.clone())
                    .with_limits(self.env.limits);
                c.project_registry_prefix(project).await
            }
            Err(e) => ProjectLookup::Failed(crate::term::escape(&e).into_owned()),
        };
        match lookup {
            ProjectLookup::Prefix(s) => {
                match RegistryPrefix::parse_entry(&s.to_ascii_lowercase()) {
                    Ok(p) if p.path.is_some() && crate::policy::own_path::is_public_prefix(&p) => {
                        unknown_line("the projects API returned a public registry".into(), true)
                    }
                    Ok(p) if p.path.is_some() => known_line(p, "projects API"),
                    _ => unknown_line("the projects API returned an invalid path".into(), true),
                }
            }
            ProjectLookup::NoRegistry => {
                unknown_line("the project has no container registry".into(), true)
            }
            ProjectLookup::Moved => unknown_line("project moved".into(), false),
            ProjectLookup::Status(c) => {
                unknown_line(format!("projects API answered HTTP {c}"), true)
            }
            ProjectLookup::Failed(e) => unknown_line(format!("projects API failed: {e}"), true),
        }
    }

    /// Without the `gitlab` feature a projects-API read counts as off (D213).
    #[cfg(not(feature = "gitlab"))]
    async fn ask(&self, _addr: &str, _project: &ProjectPath) -> Derived {
        let reason = "own-path-api: not built without the gitlab-ci plugin";
        unknown_line(reason.into(), false)
    }

    /// The current project's derived own registry path (`host[:port]/path`)
    /// or why it is unknown: the public probe of the memo.
    pub async fn own_registry_path(&self) -> Result<String, String> {
        self.derivation()
            .await
            .as_ref()
            .map(prefix_text)
            .map_err(String::clone)
    }

    /// The trust lines recorded since the last call (D197).
    pub fn take_trust_lines(&self) -> Vec<TrustLine> {
        let mut lines = self
            .trust_lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *lines)
    }

    /// Replace the policy (rules and trust under test).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn with_policy(self, p: Policy) -> Self {
        Self {
            policy: Arc::new(p),
            ..self
        }
    }

    /// The current project's pinning policy.
    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    /// The decision for one reference of `plugin:kind` at `loc` (P §8.9):
    /// its `whose` is judged only when a rule may need it (D194).
    pub async fn decide(
        &self,
        plugin: &str,
        kind: &str,
        where_: Where,
        loc: Option<&Location>,
    ) -> Decision {
        self.decide_whose(plugin, kind, where_, loc).await.1
    }

    /// [`Ctx::decide`] plus the `policy` debug line (D232, PT-V4): `at` is
    /// the file's display path and the 0-based line of the reference. The
    /// line is built only when the trace is on, and carries no path beyond
    /// `at` and no value.
    pub async fn decide_at(
        &self,
        at: (&str, usize),
        plugin: &str,
        kind: &str,
        where_: Where,
        loc: Option<&Location>,
    ) -> Decision {
        let (whose, d) = self.decide_whose(plugin, kind, where_, loc).await;
        self.env.net.trace.emit(|| {
            let on = |b: bool| if b { "on" } else { "off" };
            format!(
                "policy {}:{} {plugin}:{kind} where={} whose={} -> style={} update={} major={} min-age-days={} ({})",
                at.0,
                at.1 + 1,
                where_.as_str(),
                whose.map_or("-", Whose::as_str),
                d.style.as_str(),
                on(d.update.enabled),
                on(d.update.allow_major),
                d.update.min_age_days,
                d.rule,
            )
        });
        d
    }

    async fn decide_whose(
        &self,
        plugin: &str,
        kind: &str,
        where_: Where,
        loc: Option<&Location>,
    ) -> (Option<Whose>, Decision) {
        let whose = if self.policy.needs_whose(plugin, kind) {
            Some(self.whose(loc).await)
        } else {
            None
        };
        let d = self.policy.decide(&Subject {
            plugin,
            kind,
            where_,
            whose,
        });
        (whose, d)
    }

    /// Whose the reference at `loc` is: own per the offline trust inputs
    /// first, then, for a registry location, the derived own registry path
    /// (D194); `ThirdParty` without a location.
    pub async fn whose(&self, loc: Option<&Location>) -> Whose {
        let Some(l) = loc else {
            return Whose::ThirdParty;
        };
        let trust = self.policy.trust();
        if trust.own(l, None) || (is_registry(l) && trust.own(l, self.derived().await)) {
            Whose::Own
        } else {
            Whose::ThirdParty
        }
    }

    /// GitLab `host` resolves (the primary or one of the current project's
    /// `gitlab-hosts`, else of `env.gitlab.hosts`): the one host set plugins
    /// gate on (review L9).
    pub fn gitlab_enabled(&self, host: &str) -> bool {
        match &self.project_hosts {
            None => self.env.gitlab.enabled(host),
            Some(set) => {
                let host = normalise_host(host);
                host == self.env.gitlab.primary || set.contains(&host)
            }
        }
    }

    /// D175 (review M1): with a project set, a GitLab host it has not
    /// enabled is refused at the D38 boundary, before the memo (a refused
    /// call neither reads nor fills another project's entry).
    #[cfg(feature = "gitlab")]
    fn refuse(&self, host: &str) -> Result<(), String> {
        match self.project_hosts {
            Some(_) if !self.gitlab_enabled(host) => Err(format!("gitlab: no client for {host}")),
            _ => Ok(()),
        }
    }

    /// The resolvers built so far (attempted, including construction
    /// errors), in the order `oci`, `gitlab`, `helm-repo`.
    pub fn resolvers_built(&self) -> Vec<&'static str> {
        #[allow(unused_mut)] // no resolver feature: nothing is pushed
        let mut v = Vec::new();
        #[cfg(feature = "oci")]
        if self.oci.get().is_some() {
            v.push("oci");
        }
        #[cfg(feature = "gitlab")]
        if self.gitlab.get().is_some() {
            v.push("gitlab");
        }
        #[cfg(feature = "helm-repo")]
        if self.helm.get().is_some() {
            v.push("helm-repo");
        }
        v
    }

    /// The TLS trust of the run's clients from `env.tls` (F3, D74), built
    /// once on first use (the env-map CA paths or the platform store are
    /// read then, never for `config show`); its debug lines go to
    /// `env.net.trace`. An error is cached.
    #[cfg(any(feature = "oci", feature = "gitlab"))]
    fn tls(&self) -> Result<&Tls, String> {
        self.tls
            .get_or_init(|| Tls::build(&self.env.tls, &self.env.net.trace))
            .as_ref()
            .map_err(String::clone)
    }

    /// The registry client, built from `env` on first use (credentials from
    /// the env map, PR-M2; `env.net`; the run's TLS); a construction error
    /// is cached.
    #[cfg(feature = "oci")]
    pub(crate) fn oci(&self) -> Result<&RegistryClient, &str> {
        self.oci
            .get_or_init(|| {
                #[cfg(feature = "test-support")]
                let (bases, hub) = (
                    self.env.base_urls.registry.clone(),
                    self.env.base_urls.hub.clone(),
                );
                #[cfg(not(feature = "test-support"))]
                let (bases, hub) = (HashMap::new(), None::<String>);
                let client = RegistryClient::try_with_tls(self.env.creds(), bases, self.tls()?)?
                    .with_net(self.env.net.clone())
                    .with_limits(self.env.limits);
                Ok(match hub {
                    Some(h) => client.with_hub_base(&h),
                    None => client,
                })
            })
            .as_ref()
            .map_err(String::as_str)
    }

    /// Preset the registry client (or its construction error).
    #[cfg(all(feature = "oci", any(test, feature = "test-support")))]
    #[doc(hidden)]
    pub fn with_oci(self, c: Result<RegistryClient, String>) -> Self {
        Self {
            oci: OnceCell::from(c),
            ..self
        }
    }

    /// The GitLab clients, one per `env.gitlab.resolve_set()` host, each
    /// with the credential [`GitlabEnv::auth_for`] binds to it (D31, D37,
    /// spec §7.3 `[hosts]`) and `env.net`; built on first use, a
    /// construction error (`gitlab: {host}: {e}`, or the run's `tls: …`)
    /// is cached. Each build emits `creds gitlab {host}: {source}` (D66;
    /// never the value).
    #[cfg(feature = "gitlab")]
    pub(crate) fn gitlab(&self) -> Result<&GitLabHosts, &str> {
        self.gitlab
            .get_or_init(|| {
                let g = &self.env.gitlab;
                let tls = self.tls()?;
                let mut clients = BTreeMap::new();
                for host in g.resolve_set() {
                    let (auth, source) = g.auth_source(&host);
                    self.env
                        .net
                        .trace
                        .emit(|| format!("creds gitlab {host}: {source}"));
                    let (token, job) = auth.into_parts();
                    let client =
                        GitLabClient::try_with_tls(self.gitlab_base(&host), token, job, tls)
                            .map_err(|e| format!("gitlab: {host}: {e}"))?
                            .with_net(self.env.net.clone())
                            .with_limits(self.env.limits);
                    clients.insert(host, client);
                }
                Ok(GitLabHosts::new(&g.primary, clients))
            })
            .as_ref()
            .map_err(String::as_str)
    }

    /// The API base of GitLab `host`: the `test-support` override, else
    /// `https://{host}/api/v4`.
    #[cfg(feature = "gitlab")]
    fn gitlab_base(&self, host: &str) -> String {
        #[cfg(feature = "test-support")]
        if let Some(base) = self.env.base_urls.gitlab.get(host) {
            return base.clone();
        }
        format!("https://{host}/api/v4")
    }

    /// Preset the client of the primary GitLab host (or its construction
    /// error); `primary_host` also becomes `env.gitlab.primary`.
    #[cfg(all(feature = "gitlab", any(test, feature = "test-support")))]
    #[doc(hidden)]
    pub fn with_gitlab(mut self, primary_host: &str, c: Result<GitLabClient, String>) -> Self {
        self.env.gitlab.primary = primary_host.to_string();
        Self {
            gitlab: OnceCell::from(c.map(|c| GitLabHosts::single(primary_host, c))),
            ..self
        }
    }

    /// Manifest digest of `r`; a construction error is `RegError::Unresolved`.
    /// Memoised per `(host, api_repo, effective_tag)` (§6.7).
    #[cfg(feature = "oci")]
    pub async fn oci_digest(&self, r: &ImageRef) -> Result<String, RegError> {
        let key = (
            r.host_str().to_string(),
            r.api_repo(),
            r.effective_tag().to_string(),
        );
        self.memo
            .digest
            .get(key, || async {
                self.oci()
                    .map_err(|e| RegError::Unresolved(e.to_string()))?
                    .digest(r)
                    .await
            })
            .await
    }

    /// Manifest digest of the Helm chart `c` at OCI tag `tag` (C5): a GET plus
    /// the helm config check, separate from [`Ctx::oci_digest`]. Memoised per
    /// `(host, api_repo, tag)`; a construction error is `RegError::Unresolved`.
    #[cfg(feature = "oci")]
    pub async fn oci_chart_digest(&self, c: &ChartRef, tag: &str) -> Result<String, RegError> {
        // L1: the tag reaches the request path and the memo key; a non-tag
        // is refused before either (no request, no memo entry).
        if !crate::oci::chart::tag_ok(tag) {
            return Err(RegError::Unresolved(format!("invalid chart tag {tag:?}")));
        }
        let r = c.image_ref(Some(tag));
        let key = (r.host_str().to_string(), r.api_repo(), tag.to_string());
        self.memo
            .chart_digest
            .get(key, || async {
                self.oci()
                    .map_err(|e| RegError::Unresolved(e.to_string()))?
                    .chart_digest(&r)
                    .await
            })
            .await
    }

    /// Tag list of `r`'s repository. Memoised per `(host, api_repo)`.
    #[cfg(feature = "oci")]
    pub async fn oci_tags(&self, r: &ImageRef) -> Result<Vec<String>, RegError> {
        let key = (r.host_str().to_string(), r.api_repo());
        self.memo
            .tags
            .get(key, || async {
                self.oci()
                    .map_err(|e| RegError::Unresolved(e.to_string()))?
                    .list_tags(r)
                    .await
            })
            .await
    }

    /// Tag push times (unix seconds) of `r`'s repository (Docker Hub API).
    /// Memoised per `(host, api_repo)`.
    #[cfg(feature = "oci")]
    pub async fn oci_tag_times(&self, r: &ImageRef) -> Result<BTreeMap<String, i64>, RegError> {
        let key = (r.host_str().to_string(), r.api_repo());
        self.memo
            .times
            .get(key, || async {
                self.oci()
                    .map_err(|e| RegError::Unresolved(e.to_string()))?
                    .tag_timestamps(r)
                    .await
            })
            .await
    }

    /// The client of classic Helm repositories, built from `env` on first
    /// use; a construction error is cached.
    #[cfg(feature = "helm-repo")]
    fn helm(&self) -> Result<&HelmRepoClient, String> {
        self.helm
            .get_or_init(|| HelmRepoClient::new(&self.env, self.tls()?))
            .as_ref()
            .map_err(String::clone)
    }

    /// The versions of `chart` in the classic Helm repository `repo`, in
    /// file order, with their release times (unix seconds). The index is
    /// memoised per index URL, for all its charts.
    #[cfg(feature = "helm-repo")]
    pub async fn helm_versions(
        &self,
        repo: &RepoUrl,
        chart: &str,
    ) -> Result<Vec<(String, Option<i64>)>, String> {
        let index = self
            .memo
            .helm_index
            .get(repo.index_url().into(), || async {
                self.helm()?.index(repo).await.map(Rc::new)
            })
            .await?;
        index
            .versions(chart)
            .map(<[_]>::to_vec)
            .ok_or_else(|| format!("chart {chart} not in index.yaml"))
    }

    /// Resolve `git_ref` in `project` on GitLab `host` (`None` = the primary
    /// host) to a commit SHA. Errors are the client's texts (on a
    /// non-primary host without a credential: `{host}: not trusted for
    /// credentials — bind it in {global config}`, D45), the cached
    /// construction error, or `gitlab: no client for {host}`. Memoised per
    /// `(host, project, ref)` with `None` keyed as the primary host (§6.7).
    /// `host` is [`normalise_host`]d first (D99): a case variant is that
    /// host (client, credential, memo entry); messages name it lowercased.
    #[cfg(feature = "gitlab")]
    pub async fn gitlab_resolve(
        &self,
        host: Option<&str>,
        project: &str,
        git_ref: &str,
    ) -> Result<String, String> {
        let hosts = self.gitlab().map_err(str::to_string)?;
        let host = normalise_host(host.unwrap_or(hosts.primary_host()));
        let host = host.as_str();
        self.refuse(host)?;
        let key = (host.to_string(), project.to_string(), git_ref.to_string());
        self.memo
            .gitlab
            .get(key, || async {
                let client = hosts
                    .get(host)
                    .ok_or_else(|| format!("gitlab: no client for {host}"))?;
                client
                    .resolve(project, git_ref)
                    .await
                    .map_err(|e| self.not_trusted(host).unwrap_or_else(|| e.to_string()))
            })
            .await
    }

    /// The tags of `project` on GitLab `host` (`None` = primary), memoised
    /// per `(host, project)` with errors (§6.7); failures map like
    /// [`Ctx::gitlab_resolve`] (D45) — same per-host client and credential.
    #[cfg(feature = "gitlab")]
    pub async fn gitlab_tags(
        &self,
        host: Option<&str>,
        project: &str,
    ) -> Result<Vec<crate::git::Tag>, String> {
        let hosts = self.gitlab().map_err(str::to_string)?;
        let host = normalise_host(host.unwrap_or(hosts.primary_host()));
        let host = host.as_str();
        self.refuse(host)?;
        self.memo
            .gitlab_tags
            .get((host.to_string(), project.to_string()), || async {
                let client = hosts
                    .get(host)
                    .ok_or_else(|| format!("gitlab: no client for {host}"))?;
                client
                    .tags(project)
                    .await
                    .map_err(|e| self.not_trusted(host).unwrap_or_else(|| e.to_string()))
            })
            .await
    }

    /// The release dates of `project` on GitLab `host` (`None` = primary),
    /// tag → unix seconds (M4b-3, D83; `GitLabClient::releases`),
    /// memoised per `(host, project)` with errors (§6.7); failures map like
    /// [`Ctx::gitlab_resolve`] (D45) — same per-host client and credential
    /// (D37).
    #[cfg(feature = "gitlab")]
    pub async fn gitlab_releases(
        &self,
        host: Option<&str>,
        project: &str,
    ) -> Result<BTreeMap<String, i64>, String> {
        let hosts = self.gitlab().map_err(str::to_string)?;
        let host = normalise_host(host.unwrap_or(hosts.primary_host()));
        let host = host.as_str();
        self.refuse(host)?;
        self.memo
            .gitlab_releases
            .get((host.to_string(), project.to_string()), || async {
                let client = hosts
                    .get(host)
                    .ok_or_else(|| format!("gitlab: no client for {host}"))?;
                client
                    .releases(project)
                    .await
                    .map_err(|e| self.not_trusted(host).unwrap_or_else(|| e.to_string()))
            })
            .await
    }

    /// The primary GitLab host (reason texts of includes, M4b-2).
    pub fn gitlab_primary(&self) -> &str {
        &self.env.gitlab.primary
    }

    /// D218 / §D.2 G1: the class of a failed GitLab lookup on `host` (`None`
    /// = primary): `trust` iff `text` is the D45 text of that host, else
    /// `error` (a `releases: ` or `tag list: ` prefix is not in `text`).
    #[cfg(feature = "gitlab")]
    pub fn lookup_failure(&self, host: Option<&str>, text: String) -> Skip {
        let h = normalise_host(host.unwrap_or(&self.env.gitlab.primary));
        let class = if self.not_trusted(&h).as_deref() == Some(text.as_str()) {
            ReasonClass::Trust
        } else {
            ReasonClass::Error
        };
        Skip::new(class, text)
    }

    /// D45 (spec §7.3): the reason of a failed lookup on `host` when it is
    /// not the primary and resolves anonymously (no credential bound to it).
    #[cfg(feature = "gitlab")]
    fn not_trusted(&self, host: &str) -> Option<String> {
        let g = &self.env.gitlab;
        (host != g.primary && matches!(g.auth_for(host), GitlabAuth::Anonymous)).then(|| {
            let path = g.global_config.as_deref().unwrap_or(DEFAULT_GLOBAL_CONFIG);
            format!("{host}: not trusted for credentials — bind it in {path}")
        })
    }
}

/// Current unix time in seconds from the system clock (M4b-1 release-age
/// guard); `0` if the clock predates the epoch (impossible in practice).
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// How a file is processed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    pub dry_run: bool,
    pub check: bool,
    /// Max resolutions in flight per file, and per plugin pass of a
    /// project (VD15; `0` behaves as `1`).
    pub concurrency: usize,
}

/// A file that could not be read, parsed or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    Read {
        path: String,
        msg: String,
    },
    Parse {
        path: String,
        line: Option<usize>,
        msg: String,
    },
    Write {
        path: String,
        msg: String,
    },
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Read { path, msg } | FileError::Write { path, msg } => {
                write!(f, "{path}: {msg}")
            }
            FileError::Parse {
                path,
                line: Some(line),
                msg,
            } => write!(f, "{path}:{line}: {msg}"),
            FileError::Parse {
                path,
                line: None,
                msg,
            } => write!(f, "{path}: {msg}"),
        }
    }
}

impl FileError {
    /// The report entry for this error, the file shown as `display`; the
    /// message is the variant's text without the path (spec §6.3).
    pub fn entry(&self, display: &str) -> ErrorEntry {
        let (line, msg) = match self {
            FileError::Read { msg, .. } | FileError::Write { msg, .. } => (None, msg),
            FileError::Parse { line, msg, .. } => (*line, msg),
        };
        ErrorEntry {
            file: display.to_string(),
            line,
            message: msg.clone(),
        }
    }
}

/// One file of a run: the plugin that claimed it, what that plugin plans,
/// the path for I/O and the path as shown in the report.
pub struct Route<'a> {
    pub plugin: &'a dyn DynPlugin,
    pub sel: &'a Selection,
    pub path: PathBuf,
    pub display: String,
}

/// One physical file of a project (VD43, D291): read once; after each write
/// it holds the written bytes, so a later name of the file (a later round
/// or pass) plans on them. The table index is its [`FileId`].
struct RunFile {
    text: Result<String, FileError>,
    /// Its first route: the path the table reads, the display it shows.
    first: usize,
}

/// What tells two routes apart as one physical file (D291, L1, L2): the
/// canonical path (symlinks resolved; the path as given when it cannot be
/// resolved) and, on Unix, `(dev, ino)` with the link count.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ident {
    canon: PathBuf,
    /// `((dev, ino), nlink)`; `None` off Unix, where only the path tells.
    inode: Option<((u64, u64), u64)>,
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(unix)]
fn stat_ident(path: &Path) -> Ident {
    use std::os::unix::fs::MetadataExt;
    let inode = std::fs::metadata(path)
        .ok()
        .map(|m| ((m.dev(), m.ino()), m.nlink()));
    Ident {
        canon: canon(path),
        inode,
    }
}

#[cfg(not(unix))]
fn stat_ident(path: &Path) -> Ident {
    path_ident(path)
}

/// The identity without `(dev, ino)` (L1): the canonical path alone.
#[cfg(any(test, feature = "test-support", not(unix)))]
fn path_ident(path: &Path) -> Ident {
    Ident {
        canon: canon(path),
        inode: None,
    }
}

/// Whether two routes name one file: equal canonical paths, or hard links
/// of one inode (equal `(dev, ino)`, both `nlink > 1`). Equal `(dev, ino)`
/// alone is not enough: an exotic filesystem can reuse inode numbers (L2).
fn same_file(a: &Ident, b: &Ident) -> bool {
    a.canon == b.canon
        || matches!((a.inode, b.inode), (Some((ia, na)), Some((ib, nb)))
            if ia == ib && na > 1 && nb > 1)
}

/// The file entries of routes with identities `idents` (D291): the index of
/// the first route of each entry, and each route's entry.
fn entries(idents: &[Ident]) -> (Vec<usize>, Vec<FileId>) {
    let mut first: Vec<usize> = Vec::new();
    let file_of = idents
        .iter()
        .enumerate()
        .map(
            |(i, id)| match first.iter().position(|&j| same_file(&idents[j], id)) {
                Some(k) => FileId(k as u32),
                None => {
                    first.push(i);
                    FileId(first.len() as u32 - 1)
                }
            },
        )
        .collect();
    (first, file_of)
}

/// The file table and each route's entry: each entry is read once, from its
/// first route's path.
fn file_table(routes: &[Route<'_>], ident: fn(&Path) -> Ident) -> (Vec<RunFile>, Vec<FileId>) {
    let idents: Vec<Ident> = routes.iter().map(|r| ident(&r.path)).collect();
    let (first, file_of) = entries(&idents);
    let files = first
        .into_iter()
        .map(|i| RunFile {
            text: read_text(&routes[i].path),
            first: i,
        })
        .collect();
    (files, file_of)
}

/// Plugin `id`'s routes in rounds (D291): round k holds the k-th route of
/// each file, in route order. Without aliases there is one round.
fn rounds(routes: &[Route<'_>], file_of: &[FileId], id: &str) -> Vec<Vec<usize>> {
    let (mut rounds, mut seen): (Vec<Vec<usize>>, HashMap<FileId, usize>) = Default::default();
    for i in (0..routes.len()).filter(|&i| routes[i].plugin.id() == id) {
        let k = seen.entry(file_of[i]).or_insert(0);
        if *k == rounds.len() {
            rounds.push(Vec::new());
        }
        rounds[*k].push(i);
        *k += 1;
    }
    rounds
}

/// One project (V §5.4; D284–D286, D291): every routed file read once, then
/// one pass per plugin (first-route order) that plans its files and then
/// writes each once (per round); rows and errors come back in route order.
pub async fn run_project(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions) -> Report {
    project_with(routes, ctx, o, stat_ident, None).await
}

/// Reads one project's files for the pass (D393): the root, the file table
/// (`id` = table index, `in_run`, the texts as read) and the first id free
/// for on-demand reads. `Err`: the project runs per file.
pub type RepoReader<'a> =
    dyn Fn(&Path, Vec<ProjectFile>, u32) -> io::Result<Box<dyn ProjectFiles + Sync>> + 'a;

/// A project's repository as the pass needs it (D393).
pub struct Repo<'a> {
    pub root: &'a Path,
    pub reader: &'a RepoReader<'a>,
    pub env: ProjectEnv,
}

/// [`run_project`] with the project pass (D393): the file table is read
/// once through `repo.reader`; a plugin with a project model plans each
/// round in one pass.
pub async fn run_project_in(
    routes: &[Route<'_>],
    ctx: &Ctx,
    o: RunOptions,
    repo: &Repo<'_>,
) -> Report {
    project_with(routes, ctx, o, stat_ident, Some(repo)).await
}

/// [`run_project`] with the identity off Unix everywhere (L1): routes share
/// an entry by canonical path only. Test-support only (the oracle's seam).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub async fn run_project_path_identity(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions) -> Report {
    project_with(routes, ctx, o, path_ident, None).await
}

async fn project_with(
    routes: &[Route<'_>],
    ctx: &Ctx,
    o: RunOptions,
    ident: fn(&Path) -> Ident,
    repo: Option<&Repo<'_>>,
) -> Report {
    let (mut files, file_of) = file_table(routes, ident);
    let base = repo.and_then(|repo| read_repo(repo, routes, &files, ctx));
    let mut written: BTreeMap<FileId, Arc<str>> = BTreeMap::new(); // D291, for the pass
    let mut orphans = Vec::new(); // VD61
    let mut var_notes = Vec::new(); // VD68
    let mut context_rows: Vec<Row> = Vec::new(); // D437
    let mut ran: Vec<&'static str> = Vec::new();
    for r in routes {
        if !ran.contains(&r.plugin.id()) {
            ran.push(r.plugin.id());
        }
    }
    let mut slots: Vec<Option<Result<Vec<Row>, FileError>>> = routes.iter().map(|_| None).collect();
    let entry = |i: usize| file_of[i].0 as usize; // the table index of route i
    for id in &ran {
        for round in rounds(routes, &file_of, id) {
            let mut pass = match (repo, &base) {
                (Some(repo), Some(base)) => {
                    let r = &routes[round[0]];
                    let edited: Vec<(FileId, Arc<str>)> =
                        written.iter().map(|(k, t)| (*k, Arc::clone(t))).collect();
                    // M1 (checkpoint 2b): only this plugin's files are
                    // the pass's run files; the others are context files.
                    let own: BTreeSet<FileId> = (0..routes.len())
                        .filter(|&i| routes[i].plugin.id() == *id)
                        .map(|i| file_of[i])
                        .collect();
                    let files = Overlay::scoped(&**base, &edited, Some(&own));
                    let (sel, concurrency) = (r.sel, o.concurrency);
                    let i = PassIn {
                        files: &files,
                        env: &repo.env,
                        sel,
                        concurrency,
                    };
                    r.plugin.plan_project(ctx, i).await
                }
                _ => None,
            };
            orphans.extend(
                pass.as_mut()
                    .map(|p| std::mem::take(&mut p.orphans))
                    .unwrap_or_default(),
            );
            var_notes.extend(
                pass.as_mut()
                    .map(|p| std::mem::take(&mut p.notes))
                    .unwrap_or_default(),
            );
            // D437: a context file read in two rounds keeps one row.
            let context = pass.as_mut().map(|p| std::mem::take(&mut p.context));
            for (display, p) in context.unwrap_or_default() {
                let row = row_of(id, &display, p.finding, p.var);
                if !context_rows.contains(&row) {
                    context_rows.push(row);
                }
            }
            let mut planned = Vec::new();
            for i in round {
                let r = &routes[i];
                let from_pass = pass.as_mut().and_then(|p| p.files.remove(&file_of[i]));
                let f = match (&files[entry(i)].text, from_pass) {
                    (Err(e), _) => Err(e.clone()),
                    // Guarded inside the pass, before the post-check (H4, Q2).
                    (Ok(_), Some(out)) => out.map_err(|e| parse_error(&r.path, e)),
                    (Ok(t), None) => plan_file(r.plugin, ctx, &r.path, &r.display, t, r.sel, &o)
                        .await
                        .map(|f| f.into_iter().map(Planned::plain).collect()),
                };
                planned.push((i, f));
            }
            for (i, f) in planned {
                let (r, k) = (&routes[i], entry(i));
                // `f` is `Ok` only for an `Ok` entry, so the default text of an
                // `Err` entry is never planned on.
                let text = files[k].text.as_deref().unwrap_or_default();
                let out = f.and_then(|f| finish_file(r.plugin, &r.path, &r.display, text, f, &o));
                slots[i] = Some(out.map(|(rows, bytes)| {
                    if let Some(w) = bytes {
                        if base.is_some() {
                            written.insert(file_of[i], Arc::from(w.as_str()));
                        }
                        files[k].text = Ok(w); // D291: a later name plans on the written bytes
                    }
                    rows
                }));
            }
        }
    }
    // T26 N4: exact, so the next file's rows do not double a dense file's
    let total = (slots.iter().flatten().flatten()).map(Vec::len).sum();
    let (mut rows, mut errors) = (Vec::with_capacity(total), Vec::new());
    for (i, slot) in slots.into_iter().enumerate() {
        match slot.expect("every route belongs to a pass") {
            Ok(file_rows) => rows.extend(file_rows),
            Err(e) => errors.push((routes[i].plugin.id(), e.entry(&routes[i].display))),
        }
    }
    rows.extend(context_rows);
    let mut report = Report::assemble(rows, &ran, errors);
    report.orphans = orphans;
    report.var_notes = var_notes;
    report
}

/// The file table as the pass reads it (D393): one [`ProjectFile`] per
/// entry (`id` = table index, `rel` and display of its first route, the
/// text as read), read once through `repo.reader` with
/// `first_free` = the table length (T37 M2). `None`, with a debug line,
/// when a route is outside the root or the reader fails (L8): the project
/// then runs per file.
fn read_repo(
    repo: &Repo<'_>,
    routes: &[Route<'_>],
    files: &[RunFile],
    ctx: &Ctx,
) -> Option<Box<dyn ProjectFiles + Sync>> {
    let trace = &ctx.env.net.trace;
    let file = |(k, f): (usize, &RunFile)| {
        let r = &routes[f.first];
        Some(ProjectFile {
            id: FileId(k as u32),
            rel: rel_path(repo.root, &r.path)?,
            display: r.display.clone(),
            in_run: true,
            text: (f.text.as_deref().map(Arc::from)).map_err(|e| e.entry(&r.display).message),
            external: None,
        })
    };
    let table: Option<Vec<ProjectFile>> = files.iter().enumerate().map(file).collect();
    let Some(table) = table else {
        trace.emit(|| "pass: a file is outside the project root; per file".into());
        return None;
    };
    let first_free = table.len() as u32;
    (repo.reader)(repo.root, table, first_free)
        .map_err(|e| trace.emit(|| format!("pass: project files not readable: {e}")))
        .ok()
}

/// `path` under `root`, `/`-joined; `None` outside `root`, at `root`
/// itself, or not UTF-8.
fn rel_path(root: &Path, path: &Path) -> Option<String> {
    let parts = path.strip_prefix(root).ok()?.components().map(|c| match c {
        std::path::Component::Normal(s) => s.to_str(),
        _ => None,
    });
    let parts = parts.collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

const OVERLAP: &str = "internal: overlapping edits";
const INVALID: &str = "internal: invalid edit";

/// Read `path`, resolve every target `p` finds (kinds in `sel`, minus the
/// targets its `ignore` patterns match: no row, never resolved), apply the
/// edits unless `o.dry_run`/`o.check`, and write only if there is at least
/// one splice. Rows are sorted by line (stable). Findings whose splices
/// overlap another finding's become `unresolved (internal: overlapping
/// edits)` without edits or follow-up; so do findings whose own splices
/// overlap, and findings with an invalid splice (out of bounds, reversed,
/// off a char boundary) become `unresolved (internal: invalid edit)` (D147);
/// other findings' edits are still written. Edits of findings that are
/// neither pinned nor updated are dropped (review L2).
/// Trailing comments at one offset merge into one (R1, `coalesce_comments`).
/// Rows carry `display` as their `file` (D234); `path` is read and written.
pub async fn pin_file(
    p: &dyn DynPlugin,
    ctx: &Ctx,
    path: &Path,
    display: &str,
    sel: &Selection,
    o: &RunOptions,
) -> Result<Vec<Row>, FileError> {
    let text = read_text(path)?;
    let findings = plan_file(p, ctx, path, display, &text, sel, o).await?;
    let planned = findings.into_iter().map(Planned::plain).collect();
    finish_file(p, path, display, &text, planned, o).map(|(rows, _)| rows)
}

/// The text of `path`; a failure is the `Read` error.
fn read_text(path: &Path) -> Result<String, FileError> {
    std::fs::read_to_string(path).map_err(|e| FileError::Read {
        path: path.display().to_string(),
        msg: e.to_string(),
    })
}

/// What `p` plans for `text`: the findings sorted by line, with the edits of
/// non-pinned/updated ones cleared and the invalid or overlapping ones
/// unresolved (see [`pin_file`]); a failed scan is the `Parse` error.
async fn plan_file(
    p: &dyn DynPlugin,
    ctx: &Ctx,
    path: &Path,
    display: &str,
    text: &str,
    sel: &Selection,
    o: &RunOptions,
) -> Result<Vec<Finding>, FileError> {
    let file = path.display().to_string();
    let mut findings = p
        .plan_shown(ctx, path, display, text, sel, o.concurrency)
        .await
        .map_err(|e| parse_error(path, e))?;
    findings.sort_by_key(|f| f.line);
    guard(&mut findings, text, &file);
    Ok(findings)
}

/// The `Parse` error of a failed scan of `path`.
fn parse_error(path: &Path, e: ScanError) -> FileError {
    FileError::Parse {
        path: path.display().to_string(),
        line: e.line,
        msg: e.msg,
    }
}

/// The write guard over the findings of one file's `text` (`file` names it
/// in the debug check): the edits of non-pinned/updated findings cleared,
/// the invalid or overlapping ones unresolved, and the reason class checked.
/// The per-file path and the project pass guard the same way (H4).
pub(crate) fn guard(findings: &mut [Finding], text: &str, file: &str) {
    // Only pinned/updated findings edit the file (review L2); dropped before
    // the overlap check so a stray edit cannot mark a real pin.
    for f in findings.iter_mut() {
        if !matches!(f.status, Status::Pinned | Status::Updated) {
            f.edits.clear();
        }
    }
    mark_invalid(findings, text);
    mark_overlaps(findings);
    // Mid review N1: checked before the write, so a violating plugin panics
    // (debug builds) without leaving a modified file behind.
    for f in findings.iter() {
        debug_assert_eq!(
            matches!(f.status, Status::Skipped | Status::Unresolved),
            f.reason_class.is_some(),
            "{file}:{} {:?}",
            f.line + 1,
            f.reason
        );
    }
}

/// Apply the planned edits to `text` unless `o.dry_run`/`o.check`, writing
/// once and only if there is at least one splice, and turn the findings
/// into rows (variable keys from `Planned.var`; rows of one line ordered
/// by `Planned.col`, stably). The edits go through [`apply_edits`] in the
/// order given, so a pass's file is the text its post-check verified (H4,
/// Q2). Also returns the bytes written (`None`: nothing written; D290,
/// D291).
fn finish_file(
    p: &dyn DynPlugin,
    path: &Path,
    display: &str,
    text: &str,
    planned: Vec<Planned>,
    o: &RunOptions,
) -> Result<(Vec<Row>, Option<String>), FileError> {
    let (findings, keys): (Vec<Finding>, Vec<_>) = planned
        .into_iter()
        .map(|p| (p.finding, (p.var, p.col)))
        .unzip();
    let mut written = None;
    if !o.dry_run && !o.check && findings.iter().any(|f| !f.edits.is_empty()) {
        let new = apply_edits(text, &findings);
        std::fs::write(path, &new).map_err(|e| FileError::Write {
            path: path.display().to_string(),
            msg: e.to_string(),
        })?;
        written = Some(new);
    }
    let mut rows: Vec<(usize, Row)> = (findings.into_iter().zip(keys))
        .map(|(f, (var, col))| (col, row_of(p.id(), display, f, var)))
        .collect();
    rows.sort_by_key(|(col, r)| (r.line, *col));
    Ok((rows.into_iter().map(|(_, r)| r).collect(), written))
}

/// The report row of finding `f` of plugin `plugin` in the file shown as
/// `display`, with its variable keys.
fn row_of(plugin: &'static str, display: &str, f: Finding, var: Option<VarKeys>) -> Row {
    Row {
        plugin,
        kind: f.kind,
        file: display.to_string(),
        line: f.line + 1,
        reference: f.reference,
        old: f.old,
        new: f.new,
        status: f.status,
        reason: f.reason,
        reason_class: f.reason_class,
        var,
        notice: f.notice,
        follow_up: f.follow_up,
    }
}

/// `text` with every finding's edits applied, in [`ordered_splices`] order.
/// The one write path of the per-file run and the project pass (H4).
pub(crate) fn apply_edits(text: &str, findings: &[Finding]) -> String {
    apply(text, &ordered_splices(findings))
}

/// Every finding's splices, findings stably ordered by `(line, first edit
/// offset)` so trailing comments merge in byte order whatever order the
/// plugin found the references in (review L1), then `coalesce_comments`.
/// Rows keep finding order; only the splice order is touched.
fn ordered_splices(findings: &[Finding]) -> Vec<Splice> {
    let mut by_position: Vec<&Finding> = findings.iter().collect();
    by_position.sort_by_key(|f| {
        let first = f.edits.iter().map(|s| s.start).min();
        (f.line, first.unwrap_or(usize::MAX))
    });
    coalesce_comments(
        by_position
            .into_iter()
            .flat_map(|f| f.edits.iter().cloned())
            .collect(),
    )
}

/// Two splices overlap when both replace and their ranges intersect, or an
/// insertion lies strictly inside a replacement.
fn overlaps(a: &Splice, b: &Splice) -> bool {
    let inside = |q: usize, r: &Splice| r.start < q && q < r.end;
    match (a.start == a.end, b.start == b.end) {
        (false, false) => a.start < b.end && b.start < a.end,
        (true, false) => inside(a.start, b),
        (false, true) => inside(b.start, a),
        (true, true) => false,
    }
}

/// Mark every finding whose splices overlap another finding's (its edits
/// and follow-up are dropped).
fn mark_overlaps(findings: &mut [Finding]) {
    let mut hit = vec![false; findings.len()];
    for i in 0..findings.len() {
        for j in i + 1..findings.len() {
            let clash = findings[i]
                .edits
                .iter()
                .any(|a| findings[j].edits.iter().any(|b| overlaps(a, b)));
            if clash {
                hit[i] = true;
                hit[j] = true;
            }
        }
    }
    for (f, hit) in findings.iter_mut().zip(hit) {
        if hit {
            unresolve(f, Skip::new(ReasonClass::Error, OVERLAP));
        }
    }
}

/// Reject each finding's own splices that `apply` could not take (§14.1
/// "Before M8", D147): a reversed or out-of-bounds range or one off a char
/// boundary is `INVALID`; two of the finding's own splices overlapping is
/// `OVERLAP`. Run before `mark_overlaps`, so a rejected finding's splices
/// cannot take a valid neighbour down with them.
fn mark_invalid(findings: &mut [Finding], text: &str) {
    for f in findings.iter_mut() {
        let invalid = f.edits.iter().any(|s| {
            s.start > s.end
                || s.end > text.len()
                || !text.is_char_boundary(s.start)
                || !text.is_char_boundary(s.end)
        });
        let self_overlap = f
            .edits
            .iter()
            .enumerate()
            .any(|(i, a)| f.edits[i + 1..].iter().any(|b| overlaps(a, b)));
        if invalid || self_overlap {
            let why = if invalid { INVALID } else { OVERLAP };
            unresolve(f, Skip::new(ReasonClass::Error, why));
        }
    }
}

/// Only registry locations consult the derived own registry path.
fn is_registry(l: &Location) -> bool {
    l.kind == crate::policy::LocationKind::Registry
}

fn known_line(prefix: RegistryPrefix, from: &'static str) -> Derived {
    let path = prefix_text(&prefix);
    (Ok(prefix), TrustLine::Known { path, from })
}

fn unknown_line(reason: String, warn: bool) -> Derived {
    (Err(reason.clone()), TrustLine::Unknown { reason, warn })
}

/// A registry prefix as `host[:port][/path]`.
fn prefix_text(p: &RegistryPrefix) -> String {
    let port = p.port.map(|n| format!(":{n}")).unwrap_or_default();
    let path = p
        .path
        .as_deref()
        .map(|s| format!("/{s}"))
        .unwrap_or_default();
    format!("{}{port}{path}", p.host)
}

/// `f` becomes `unresolved (reason)`: no new value, edits, follow-up or
/// notice.
fn unresolve(f: &mut Finding, s: Skip) {
    f.status = Status::Unresolved;
    f.reason = Some(s.text);
    f.reason_class = Some(s.class);
    f.new = None;
    f.edits.clear();
    f.follow_up = None;
    f.notice = Notice::Plain;
}

#[cfg(all(test, feature = "oci", feature = "gitlab"))]
mod resolver_tests {
    use super::*;
    use crate::gitlab::GitLabClient;
    use crate::moved::MovedSpec;
    use crate::oci::ImageRef;
    use crate::oci::registry::RegError;
    use crate::plugin::{KindSet, KindSpec, Plugin, PluginMeta, ScanError, Source};

    static KINDS: [KindSpec; 1] = [KindSpec { id: "x", help: "" }];

    /// One target; `resolve` touches `ctx.oci()` iff `touch_oci` and
    /// `ctx.gitlab()` iff `touch_gitlab`.
    struct Fake {
        touch_oci: bool,
        touch_gitlab: bool,
    }

    impl PluginMeta for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn kinds(&self) -> &'static [KindSpec] {
            &KINDS
        }
    }

    impl Plugin for Fake {
        type Target = ();
        type Parsed = ();

        fn scan(&self, _: &Path, _: &str, _: &KindSet) -> Result<Vec<()>, ScanError> {
            Ok(vec![()])
        }

        async fn resolve(&self, ctx: &Ctx, _: &Source<'_>, _: &()) -> Finding {
            if self.touch_oci {
                let _ = ctx.oci();
            }
            if self.touch_gitlab {
                let _ = ctx.gitlab();
            }
            Finding {
                line: 0,
                kind: "x",
                reference: "r".into(),
                old: "r".into(),
                new: None,
                status: Status::Ok,
                reason: None,
                reason_class: None,
                edits: vec![],
                follow_up: None,
                notice: Notice::Plain,
            }
        }
    }

    fn env() -> ResolverEnv {
        ResolverEnv::default()
    }

    type Lines = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// A Trace that collects its lines in order.
    fn collecting() -> (crate::net::Trace, Lines) {
        let lines: Lines = Default::default();
        let sink = std::sync::Arc::clone(&lines);
        (
            crate::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string())),
            lines,
        )
    }

    #[test]
    fn resolver_env_net_default_is_off() {
        let built = ResolverEnv::from_vars(&BTreeMap::new(), None, BTreeSet::new()).unwrap();
        for e in [ResolverEnv::default(), built] {
            assert!(!e.net.trace.is_on());
            assert_eq!(e.net.retry, crate::net::RetryPolicy::default());
        }
    }

    /// D64/D66: Ctx::oci() and Ctx::gitlab() use ResolverEnv.net (its
    /// clock and trace).
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn ctx_clients_use_env_net() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
        const DIGEST: &str =
            "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let server = MockServer::start().await;
        let tag = "/projects/g%2Fp/repository/tags/v1";
        let manifest = "/v2/library/alpine/manifests/3.20";
        for (m, p) in [("GET", tag), ("HEAD", manifest)] {
            Mock::given(method(m))
                .and(path(p))
                .respond_with(ResponseTemplate::new(429))
                .up_to_n_times(1)
                .expect(1)
                .mount(&server)
                .await;
        }
        Mock::given(method("GET"))
            .and(path(tag))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"commit": {"id": SHA}})),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("HEAD"))
            .and(path(manifest))
            .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
            .expect(1)
            .mount(&server)
            .await;
        let clock = crate::net::FakeClock::new(std::time::UNIX_EPOCH);
        let (trace, lines) = collecting();
        let mut env = env();
        env.net = crate::net::NetConfig {
            trace,
            clock: clock.clone(),
            ..Default::default()
        };
        env.gitlab.primary = "gitlab.example".to_string();
        env.base_urls
            .gitlab
            .insert("gitlab.example".to_string(), server.uri());
        env.base_urls
            .registry
            .insert("docker.io".to_string(), server.uri());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        assert_eq!(
            ctx.gitlab_resolve(None, "g/p", "v1").await,
            Ok(SHA.to_string())
        );
        let r = ImageRef::parse("alpine:3.20").unwrap();
        assert_eq!(ctx.oci_digest(&r).await.unwrap(), DIGEST);
        let retry = format!(
            "retry 127.0.0.1:{}: 429, attempt 2/4 in 0.5s (backoff)",
            server.address().port()
        );
        let lines = lines.lock().unwrap().clone();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("retry "))
                .collect::<Vec<_>>(),
            [&retry, &retry],
            "{lines:?}"
        );
        assert_eq!(clock.slept().len(), 2);
    }

    /// D66: one `creds gitlab {host}: …` line per host at the client build,
    /// naming the source, never the value.
    #[test]
    fn gitlab_creds_line_per_auth() {
        let (trace, lines) = collecting();
        let mut env = env();
        env.net.trace = trace;
        env.gitlab = GitlabEnv {
            primary: "gitlab.example".to_string(),
            hosts: ["anon.example", "bound.example", "ci.example"]
                .map(String::from)
                .into(),
            gitlab_token: Some("pt-SECRET-VALUE".to_string()),
            ci_job_token: Some("jt-SECRET-VALUE".to_string()),
            ci_server_host: Some("ci.example".to_string()),
            bound: BTreeMap::from([("bound.example".to_string(), "bt-SECRET-VALUE".to_string())]),
            global_config: None,
        };
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        assert!(ctx.gitlab().is_ok());
        assert!(ctx.gitlab().is_ok());
        let lines = lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("creds "))
                .collect::<Vec<_>>(),
            [
                "creds gitlab anon.example: anonymous",
                "creds gitlab bound.example: [hosts] token-env binding (PRIVATE-TOKEN)",
                "creds gitlab ci.example: CI_JOB_TOKEN (JOB-TOKEN)",
                "creds gitlab gitlab.example: GITLAB_TOKEN (PRIVATE-TOKEN)",
            ]
        );
    }

    /// F3: one TLS build per run, shared by the registry and GitLab
    /// clients (one set of `tls roots` lines). `SSL_CERT_FILE` is set in
    /// the env map, so the platform store (whose loader also consults the
    /// process env, e.g. the Nix sandbox's `/no-cert-file.crt`) is not read.
    #[test]
    fn tls_built_once_per_run() {
        let (trace, lines) = collecting();
        let mut env = env();
        env.net.trace = trace;
        env.tls.cert_file = Some("/nonexistent/pin-f3/ssl.crt".into());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        assert!(ctx.oci().is_ok());
        assert!(ctx.gitlab().is_ok());
        let lines = lines.lock().unwrap();
        let tls: Vec<_> = lines.iter().filter(|l| l.starts_with("tls ")).collect();
        let bundled = webpki_roots::TLS_SERVER_ROOTS.len();
        assert_eq!(
            tls,
            [
                "tls roots: /nonexistent/pin-f3/ssl.crt: missing".to_string(),
                format!("tls roots: {bundled} bundled + 0 from SSL_CERT_FILE /nonexistent/pin-f3/ssl.crt"),
            ]
            .iter()
            .collect::<Vec<_>>(),
            "{lines:?}"
        );
    }

    /// F3 review nit: a TLS build error reads the same for the registry
    /// and the GitLab clients (`tls: …`, not `gitlab: tls: …`).
    #[test]
    fn tls_build_error_same_text_for_every_client() {
        let mut env = env();
        env.tls.cert_file = Some("/nonexistent/pin-f3/ssl.crt".into());
        env.tls.host_cas.insert(
            "h.example".into(),
            crate::net::tls::CaCerts::unchecked("/bad.pem", vec![vec![1, 2, 3].into()]),
        );
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        let want = "tls: /bad.pem: invalid certificate";
        assert_eq!(ctx.oci().err(), Some(want));
        assert_eq!(ctx.gitlab().err(), Some(want));
    }

    async fn run_fake(test: &str, fake: &Fake, ctx: &Ctx) {
        let dir = PathBuf::from(format!(".tmp/run-resolvers-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.yml");
        std::fs::write(&p, "x: r\n").unwrap();
        let o = RunOptions {
            dry_run: false,
            check: false,
            concurrency: 4,
        };
        pin_file(
            fake,
            ctx,
            &p,
            &p.display().to_string(),
            &KindSet::defaults(&KINDS).into(),
            &o,
        )
        .await
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn no_resolver_needed_builds_none() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env());
        run_fake(
            "none",
            &Fake {
                touch_oci: false,
                touch_gitlab: false,
            },
            &ctx,
        )
        .await;
        assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    }

    #[tokio::test]
    async fn oci_target_builds_only_oci() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env());
        run_fake(
            "oci",
            &Fake {
                touch_oci: true,
                touch_gitlab: false,
            },
            &ctx,
        )
        .await;
        assert_eq!(ctx.resolvers_built(), ["oci"]);
    }

    #[tokio::test]
    async fn gitlab_target_builds_only_gitlab() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env());
        run_fake(
            "gitlab",
            &Fake {
                touch_oci: false,
                touch_gitlab: true,
            },
            &ctx,
        )
        .await;
        assert_eq!(ctx.resolvers_built(), ["gitlab"]);
    }

    #[tokio::test]
    async fn construction_error_is_cached() {
        let ctx =
            Ctx::new(UpdatePolicy::for_tests(), 0, env()).with_oci(Err("ca: unreadable".into()));
        assert_eq!(ctx.oci().err(), Some("ca: unreadable"));
        assert_eq!(ctx.oci().err(), Some("ca: unreadable"));
        let r = ImageRef::parse("alpine:3.20").unwrap();
        assert!(matches!(
            ctx.oci_digest(&r).await,
            Err(RegError::Unresolved(m)) if m == "ca: unreadable"
        ));
        assert_eq!(ctx.resolvers_built(), ["oci"]);
    }

    #[tokio::test]
    async fn gitlab_resolve_errors_without_request() {
        let client = GitLabClient::new("http://127.0.0.1:9".into(), None, false);
        let ctx =
            Ctx::new(UpdatePolicy::for_tests(), 0, env()).with_gitlab("gitlab.com", Ok(client));
        assert_eq!(
            ctx.gitlab_resolve(Some("example.org"), "g/p", "main").await,
            Err("gitlab: no client for example.org".to_string())
        );
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env())
            .with_gitlab("gitlab.com", Err("ca: x".into()));
        assert_eq!(
            ctx.gitlab_resolve(None, "g/p", "main").await,
            Err("ca: x".to_string())
        );
    }

    /// M4b-2 test env: GitLab hosts `gitlab.example` (primary) and
    /// `other.example`, each on its own mock server.
    #[cfg(feature = "test-support")]
    fn two_gitlabs(a: &wiremock::MockServer, b: &wiremock::MockServer) -> ResolverEnv {
        let mut env = env();
        env.gitlab.primary = "gitlab.example".to_string();
        env.gitlab.hosts = BTreeSet::from(["other.example".to_string()]);
        env.base_urls.gitlab = BTreeMap::from([
            ("gitlab.example".to_string(), a.uri()),
            ("other.example".to_string(), b.uri()),
        ]);
        env
    }

    /// One tag-list page `[{name, commit.id}]` for `project` on `server`,
    /// expected `n` times.
    #[cfg(feature = "test-support")]
    async fn tag_list(server: &wiremock::MockServer, project: &str, names: &[&str], n: u64) {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, ResponseTemplate};
        let body: Vec<_> = names
            .iter()
            .map(|t| serde_json::json!({"name": t, "commit": {"id": format!("{:0>40}", t.len())}}))
            .collect();
        Mock::given(method("GET"))
            .and(path(format!("/projects/{project}/repository/tags")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(n)
            .mount(server)
            .await;
    }

    #[cfg(feature = "test-support")]
    fn tag_names(r: Result<Vec<crate::git::Tag>, String>) -> Vec<String> {
        r.unwrap().into_iter().map(|t| t.name).collect()
    }

    /// §6.7: one request per `(host, project)`; `None` is the primary.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_tags_memoised_per_host_and_project() {
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        tag_list(&a, "g%2Fp", &["1.0.0"], 1).await;
        tag_list(&a, "g%2Fq", &["3.0.0"], 1).await;
        tag_list(&b, "g%2Fp", &["2.0.0"], 1).await;
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, two_gitlabs(&a, &b));
        assert_eq!(tag_names(ctx.gitlab_tags(None, "g/p").await), ["1.0.0"]);
        assert_eq!(
            tag_names(ctx.gitlab_tags(Some("gitlab.example"), "g/p").await),
            ["1.0.0"]
        );
        assert_eq!(
            tag_names(ctx.gitlab_tags(Some("gitlab.example"), "g/q").await),
            ["3.0.0"]
        );
        // Host B: its own request, its own list.
        assert_eq!(
            tag_names(ctx.gitlab_tags(Some("other.example"), "g/p").await),
            ["2.0.0"]
        );
        assert_eq!(
            tag_names(ctx.gitlab_tags(Some("other.example"), "g/p").await),
            ["2.0.0"]
        );
    }

    /// §6.7: an error is cached like a result (one request).
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_tags_error_cached() {
        use wiremock::matchers::method;
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&a)
            .await;
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, two_gitlabs(&a, &b));
        let first = ctx.gitlab_tags(None, "g/p").await;
        assert_eq!(
            first,
            Err("gitlab api: 500 Internal Server Error".to_string())
        );
        assert_eq!(ctx.gitlab_tags(None, "g/p").await, first);
    }

    /// D45: a failed list on a non-primary anonymous host names the global
    /// config; the primary keeps the client's text.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_tags_untrusted_host_names_the_global_config() {
        use wiremock::matchers::method;
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        for s in [&a, &b] {
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(401))
                .mount(s)
                .await;
        }
        let mut env = two_gitlabs(&a, &b);
        env.gitlab.gitlab_token = Some("pt".into());
        env.gitlab.global_config = Some("/xdg/pin-toolkit/config.toml".into());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        assert_eq!(
            ctx.gitlab_tags(Some("other.example"), "g/p").await,
            Err("other.example: not trusted for credentials — bind it in /xdg/pin-toolkit/config.toml".to_string())
        );
        // Review L2: `GITLAB_TOKEN` never reaches the untrusted host.
        let got = b.received_requests().await.unwrap();
        assert_eq!(got.len(), 1);
        assert!(!got[0].headers.contains_key("PRIVATE-TOKEN"));
        assert_eq!(
            ctx.gitlab_tags(None, "g/p").await,
            Err("gitlab api: 401 unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN)".to_string())
        );
    }

    /// F.4 / D218: a failed lookup is `trust` iff its text is the D45 text of
    /// that host; any other failure (no client, primary, a bound host) is
    /// `error`.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn lookup_failure_classes() {
        use crate::report::ReasonClass;
        use wiremock::matchers::method;
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        for s in [&a, &b] {
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(401))
                .mount(s)
                .await;
        }
        let mut env = two_gitlabs(&a, &b);
        env.gitlab.gitlab_token = Some("pt".into());
        env.gitlab.global_config = Some("/xdg/pin-toolkit/config.toml".into());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env.clone());
        // anonymous non-primary host: its D45 text → trust
        let d45 = ctx
            .gitlab_tags(Some("other.example"), "g/p")
            .await
            .unwrap_err();
        let got = ctx.lookup_failure(Some("other.example"), d45.clone());
        assert_eq!((got.class, &*got.text), (ReasonClass::Trust, d45.as_str()));
        // any other text on that host → error
        let other = ctx.lookup_failure(
            Some("other.example"),
            "gitlab: no client for other.example".into(),
        );
        assert_eq!(other.class, ReasonClass::Error);
        // the primary host's failure → error (its text is the client's)
        let primary = ctx.gitlab_tags(None, "g/p").await.unwrap_err();
        assert_eq!(ctx.lookup_failure(None, primary).class, ReasonClass::Error);
        // a bound non-primary host → error (its 401 text is not a D45 text)
        env.gitlab.bound = BTreeMap::from([("other.example".to_string(), "bt".to_string())]);
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        let bound = ctx
            .gitlab_tags(Some("other.example"), "g/p")
            .await
            .unwrap_err();
        assert_eq!(
            ctx.lookup_failure(Some("other.example"), bound).class,
            ReasonClass::Error
        );
    }

    /// D99: a host from a CI file in another case is that host: enabled,
    /// the same client, credential and memo entry (one request); the D45
    /// reason names the host lowercased. Another name is not enabled.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_host_case_variants_share_client_credential_and_memo() {
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        let tag = serde_json::json!([{"name": "1.0.0", "commit": {"id": format!("{:0>40}", 1)}}]);
        Mock::given(method("GET"))
            .and(path("/projects/g%2Fp/repository/tags"))
            .and(header("PRIVATE-TOKEN", "pt"))
            .respond_with(ResponseTemplate::new(200).set_body_json(tag))
            .expect(1)
            .mount(&a)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&b)
            .await;
        let mut env = two_gitlabs(&a, &b);
        env.gitlab.gitlab_token = Some("pt".into());
        env.gitlab.global_config = Some("/xdg/pin-toolkit/config.toml".into());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        for h in ["GitLab.Example", "OTHER.example", "other.example"] {
            assert!(ctx.gitlab_enabled(h), "{h}");
        }
        assert!(!ctx.gitlab_enabled("gitlab.example."));
        for h in ["GitLab.EXAMPLE", "gitlab.example"] {
            assert_eq!(
                tag_names(ctx.gitlab_tags(Some(h), "g/p").await),
                ["1.0.0"],
                "{h}"
            );
        }
        assert_eq!(
            ctx.gitlab_tags(Some("Other.Example"), "g/p").await,
            Err("other.example: not trusted for credentials — bind it in /xdg/pin-toolkit/config.toml".to_string())
        );
        let got = b.received_requests().await.unwrap();
        assert_eq!(got.len(), 1);
        assert!(!got[0].headers.contains_key("PRIVATE-TOKEN"));
    }

    // ── M-P.T3: Ctx::set_project (P §5.9, D164, D175) ────

    /// A project's settings with a uniform `update` and no trust inputs.
    fn settings(update: UpdatePolicy, moved: MovedPolicy, hosts: &[&str]) -> ProjectSettings {
        ProjectSettings {
            moved,
            hosts: hosts.iter().map(|h| h.to_string()).collect(),
            ..ProjectSettings::for_tests(update)
        }
    }

    #[test]
    fn set_project_gates_hosts() {
        let mut env = env();
        env.gitlab.primary = "gitlab.example".to_string();
        env.gitlab.hosts = BTreeSet::from(["x.example".to_string(), "y.example".to_string()]);
        let mut ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        ctx.set_project(settings(
            UpdatePolicy::for_tests(),
            MovedPolicy::compile(MovedSpec::for_tests()).unwrap(),
            &["X.Example"],
        ));
        assert!(ctx.gitlab_enabled("x.example"));
        assert!(ctx.gitlab_enabled("gitlab.example"));
        assert!(!ctx.gitlab_enabled("y.example"));
        ctx.set_project(settings(
            UpdatePolicy::for_tests(),
            MovedPolicy::compile(MovedSpec::for_tests()).unwrap(),
            &[],
        ));
        assert!(ctx.gitlab_enabled("gitlab.example"));
        assert!(!ctx.gitlab_enabled("x.example"));
        assert!(!ctx.gitlab_enabled("y.example"));
        assert_eq!(
            ctx.env.gitlab.resolve_set(),
            BTreeSet::from(["gitlab.example", "x.example", "y.example"].map(String::from))
        );
    }

    #[test]
    fn set_project_keeps_shared_state() {
        // Presets no rebuild from `env` could reproduce: a reset is seen.
        let mut ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env())
            .with_oci(Err("oci: preset".into()))
            .with_gitlab("gitlab.com", Err("gitlab: preset".into()));
        let built = ctx.resolvers_built();
        assert_eq!(built, ["oci", "gitlab"]);
        let update = UpdatePolicy {
            enabled: true,
            allow_major: true,
            ..UpdatePolicy::for_tests()
        };
        let moved = MovedPolicy::compile(crate::moved::MovedSpec {
            accept: true,
            ..crate::moved::MovedSpec::for_tests()
        })
        .unwrap();
        ctx.set_project(settings(update.clone(), moved.clone(), &[]));
        assert_eq!(ctx.resolvers_built(), built);
        assert_eq!(ctx.oci().err(), Some("oci: preset"));
        assert_eq!(ctx.gitlab().err(), Some("gitlab: preset"));
        assert_eq!(ctx.policy().base().update, update);
        assert_eq!(format!("{:?}", ctx.moved), format!("{moved:?}"));
    }

    /// D175 (review M1): with a project set, a host it has not enabled is
    /// refused before the memo — no request, no memo read or fill.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn resolve_refuses_a_host_of_another_project() {
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        tag_list(&b, "g%2Fp", &["2.0.0"], 1).await;
        tag_list(&a, "g%2Fp", &["1.0.0"], 1).await;
        let mut ctx = Ctx::new(UpdatePolicy::for_tests(), 0, two_gitlabs(&a, &b));
        ctx.set_project(settings(
            UpdatePolicy::for_tests(),
            MovedPolicy::compile(MovedSpec::for_tests()).unwrap(),
            &["other.example"],
        ));
        assert_eq!(
            tag_names(ctx.gitlab_tags(Some("other.example"), "g/p").await),
            ["2.0.0"]
        );
        ctx.set_project(settings(
            UpdatePolicy::for_tests(),
            MovedPolicy::compile(MovedSpec::for_tests()).unwrap(),
            &[],
        ));
        let refused = Err("gitlab: no client for other.example".to_string());
        assert_eq!(
            ctx.gitlab_tags(Some("other.example"), "g/p")
                .await
                .map(|_| ()),
            refused
        );
        assert_eq!(
            ctx.gitlab_tags(Some("Other.Example"), "g/p")
                .await
                .map(|_| ()),
            refused
        );
        assert_eq!(
            ctx.gitlab_resolve(Some("other.example"), "g/p", "main")
                .await,
            Err("gitlab: no client for other.example".to_string())
        );
        assert_eq!(
            ctx.gitlab_releases(Some("other.example"), "g/p")
                .await
                .map(|_| ()),
            refused
        );
        assert_eq!(tag_names(ctx.gitlab_tags(None, "g/p").await), ["1.0.0"]);
    }

    // ── M4b-3 T12: the release list through Ctx (D37, D45, §6.7) ────

    /// One release-list page `[{tag_name, created_at}]` for `project` on
    /// `server`, expected `n` times.
    #[cfg(feature = "test-support")]
    async fn release_list(server: &wiremock::MockServer, project: &str, tags: &[&str], n: u64) {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, ResponseTemplate};
        let body: Vec<_> = tags
            .iter()
            .map(|t| serde_json::json!({"tag_name": t, "created_at": "2020-01-01T00:00:00Z"}))
            .collect();
        Mock::given(method("GET"))
            .and(path(format!("/projects/{project}/releases")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(n)
            .mount(server)
            .await;
    }

    #[cfg(feature = "test-support")]
    fn release_tags(r: Result<BTreeMap<String, i64>, String>) -> Vec<String> {
        r.unwrap().into_keys().collect()
    }

    /// §6.7: one request per `(host, project)`; `None` is the primary; a
    /// second host gets its own request.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_releases_memoised_per_host_and_project() {
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        release_list(&a, "g%2Fp", &["1.0.0"], 1).await;
        release_list(&a, "g%2Fq", &["3.0.0"], 1).await;
        release_list(&b, "g%2Fp", &["2.0.0"], 1).await;
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, two_gitlabs(&a, &b));
        assert_eq!(
            release_tags(ctx.gitlab_releases(None, "g/p").await),
            ["1.0.0"]
        );
        assert_eq!(
            release_tags(ctx.gitlab_releases(Some("gitlab.example"), "g/p").await),
            ["1.0.0"]
        );
        assert_eq!(
            release_tags(ctx.gitlab_releases(Some("gitlab.example"), "g/q").await),
            ["3.0.0"]
        );
        for _ in 0..2 {
            assert_eq!(
                release_tags(ctx.gitlab_releases(Some("other.example"), "g/p").await),
                ["2.0.0"]
            );
        }
    }

    /// §6.7: an error is cached like a result (one request).
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_releases_error_cached() {
        use wiremock::matchers::method;
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&a)
            .await;
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, two_gitlabs(&a, &b));
        let first = ctx.gitlab_releases(None, "g/p").await;
        assert_eq!(
            first,
            Err("gitlab api: 500 Internal Server Error".to_string())
        );
        assert_eq!(ctx.gitlab_releases(None, "g/p").await, first);
    }

    /// D45: a failed release list on a non-primary anonymous host names the
    /// global config and carries no token; the primary keeps the client's
    /// text.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn gitlab_releases_untrusted_host_names_the_global_config() {
        use wiremock::matchers::method;
        use wiremock::{Mock, ResponseTemplate};
        let (a, b) = (
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        );
        for s in [&a, &b] {
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(401))
                .mount(s)
                .await;
        }
        let mut env = two_gitlabs(&a, &b);
        env.gitlab.gitlab_token = Some("pt".into());
        env.gitlab.global_config = Some("/xdg/pin-toolkit/config.toml".into());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
        assert_eq!(
            ctx.gitlab_releases(Some("other.example"), "g/p").await,
            Err("other.example: not trusted for credentials — bind it in /xdg/pin-toolkit/config.toml".to_string())
        );
        let got = b.received_requests().await.unwrap();
        assert_eq!(got.len(), 1);
        assert!(!got[0].headers.contains_key("PRIVATE-TOKEN"));
        assert_eq!(
            ctx.gitlab_releases(None, "g/p").await,
            Err("gitlab api: 401 unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN)".to_string())
        );
    }

    #[test]
    fn gitlab_primary_is_the_primary() {
        assert_eq!(
            Ctx::new(UpdatePolicy::for_tests(), 0, env()).gitlab_primary(),
            "gitlab.com"
        );
        let mut e = env();
        e.gitlab.primary = "gitlab.example".to_string();
        assert_eq!(
            Ctx::new(UpdatePolicy::for_tests(), 0, e).gitlab_primary(),
            "gitlab.example"
        );
    }

    /// PR-M2: registry credentials come from the env map, never the process.
    /// No `HOME` in the map ⇒ no docker config is read (deterministic).
    #[test]
    fn registry_creds_from_vars() {
        use crate::oci::registry::HostCreds;
        let vars = |kv: &[(&str, &str)]| -> BTreeMap<String, String> {
            kv.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let env =
            ResolverEnv::from_vars(&vars(&[("GITHUB_TOKEN", "x")]), None, BTreeSet::new()).unwrap();
        assert_eq!(
            env.creds().for_host("ghcr.io"),
            Some(&HostCreds::Bearer { token: "x".into() })
        );
        let env = ResolverEnv::from_vars(
            &vars(&[("DOCKERHUB_USER", "u"), ("DOCKERHUB_TOKEN", "t")]),
            None,
            BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(
            env.creds().for_host("docker.io"),
            Some(&HostCreds::Basic {
                user: "u".into(),
                password: "t".into()
            })
        );
        let env = ResolverEnv::from_vars(&BTreeMap::new(), None, BTreeSet::new()).unwrap();
        assert_eq!(env.creds().for_host("ghcr.io"), None);
        // An empty HOME is unset, never a cwd-relative `.docker/config.json`
        // (M5d review-1 L4).
        let home = |h: &str| {
            ResolverEnv::from_vars(&vars(&[("HOME", h)]), None, BTreeSet::new())
                .unwrap()
                .home
        };
        assert_eq!(home(""), None);
        assert_eq!(home("/h"), Some(PathBuf::from("/h")));
    }

    /// Design §6.3: the location variables go into `cred_locations`, never
    /// into REGISTRY_VARS; PATH keeps its absolute entries only.
    #[test]
    fn from_vars_builds_cred_locations() {
        let vars: BTreeMap<String, String> = [
            ("DOCKER_CONFIG", "/dc"),
            ("REGISTRY_AUTH_FILE", "rel/a.json"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
            ("XDG_CONFIG_HOME", ""),
            ("PATH", ":rel:/a:./b:/b:"),
            ("DOCKERHUB_USER", "SECRET-VALUE-U"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let env = ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap();
        assert_eq!(
            env.cred_locations,
            CredLocations {
                registry_auth_file: Some(PathBuf::from("rel/a.json")),
                docker_config: Some(PathBuf::from("/dc")),
                xdg_runtime_dir: Some(PathBuf::from("/run/user/1")),
                xdg_config_home: None,
                path: vec![PathBuf::from("/a"), PathBuf::from("/b")],
                helper_env: HelperEnv::from_vars(&vars),
            }
        );
        assert_eq!(
            REGISTRY_VARS,
            ["DOCKERHUB_USER", "DOCKERHUB_TOKEN", "GITHUB_TOKEN"]
        );
        for var in [
            "DOCKER_CONFIG",
            "REGISTRY_AUTH_FILE",
            "XDG_RUNTIME_DIR",
            "PATH",
        ] {
            assert_eq!(env.registry.get(var), None, "{var}");
        }
        let printed = format!("{:?}", env.registry);
        assert!(printed.contains("DOCKERHUB_USER"), "{printed}");
        assert!(!printed.contains("SECRET-VALUE"), "{printed}");
    }

    /// PR-M5 (P-redact): no token-holding value prints its secret in `Debug`.
    #[test]
    fn debug_redacts_tokens() {
        use crate::oci::registry::HostCreds;
        const S: &str = "s3cr3t";
        let vars: BTreeMap<String, String> = [
            "GITLAB_TOKEN",
            "CI_JOB_TOKEN",
            "DOCKERHUB_USER",
            "DOCKERHUB_TOKEN",
            "GITHUB_TOKEN",
        ]
        .into_iter()
        .map(|k| (k.to_string(), S.to_string()))
        .chain([("CI_SERVER_HOST".to_string(), "gitlab.com".to_string())])
        .collect();
        let env = ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap();
        assert!(env.gitlab.gitlab_token.is_some() && env.gitlab.ci_job_token.is_some());
        let client =
            GitLabClient::try_new("http://127.0.0.1:9".into(), Some(S.into()), true).unwrap();
        let printed = [
            format!("{:?}", env.gitlab),
            format!("{:?}", GitlabAuth::Private(S.into())),
            format!("{:?}", GitlabAuth::Job(S.into())),
            format!("{:?}", env),
            format!("{:?}", client),
            format!(
                "{:?}",
                HostCreds::Basic {
                    user: "u".into(),
                    password: S.into()
                }
            ),
            format!("{:?}", HostCreds::Bearer { token: S.into() }),
            format!(
                "{:?}",
                RegistryClient::new(
                    Creds::none().with_host("ghcr.io", HostCreds::Bearer { token: S.into() }),
                    HashMap::new()
                )
            ),
        ];
        for p in printed {
            assert!(!p.contains(S), "secret leaked: {p}");
            assert!(p.contains("<redacted>"), "{p}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oci::image_ref::ImageRef;
    use crate::policy::{BaseSettings, RegistryPrefix, Rule, Settings, Style, Trust};

    /// A rule `style = off` with the given selectors.
    fn off_rule(where_: Option<Where>, whose: Option<Whose>, label: &str) -> Rule {
        Rule {
            what: None,
            where_,
            whose,
            set: Settings {
                style: Some(Style::Off),
                ..Settings::NONE
            },
            key: (0, 0, 0, 0),
            label: label.into(),
        }
    }

    /// Sends `ctx`'s trace lines to the returned sink.
    fn trace_lines(ctx: &mut Ctx) -> Arc<std::sync::Mutex<Vec<String>>> {
        let lines: Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let sink = Arc::clone(&lines);
        ctx.env.net.trace =
            crate::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        lines
    }

    /// D447: one `follow` warning per (label, text).
    #[test]
    fn warn_follow_once_dedups() {
        let diag = Arc::new(Diagnostics::default());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
            .with_diagnostics(Arc::clone(&diag));
        ctx.warn_follow_once("project:a/b:x.yml", "could not be read (HTTP 500)");
        ctx.warn_follow_once("project:a/b:x.yml", "could not be read (HTTP 500)");
        ctx.warn_follow_once("project:a/b:y.yml", "could not be read (HTTP 500)");
        let got = diag.take();
        let msgs: Vec<(WarnClass, &str)> = got.iter().map(|d| (d.class, &*d.message)).collect();
        assert_eq!(
            msgs,
            [
                (
                    WarnClass::Follow,
                    "include project:a/b:x.yml could not be read (HTTP 500)"
                ),
                (
                    WarnClass::Follow,
                    "include project:a/b:y.yml could not be read (HTTP 500)"
                ),
            ]
        );
        assert!(got.iter().all(|d| d.file.is_none() && d.line.is_none()));
        // Without a collector nothing is recorded and nothing fails.
        let bare = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        bare.warn_follow_once("project:a/b:x.yml", "could not be read (HTTP 500)");
    }

    /// MG.T3c (D594; V1e-1b L2): the passed-over note is once per text and
    /// project; a named project's note says which project.
    #[test]
    fn set_project_notes_per_project() {
        let diag = Arc::new(Diagnostics::default());
        let mut ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
            .with_diagnostics(Arc::clone(&diag));
        let text = "sources entry a/b (repository config) is not used (x)";
        let take = || {
            let got = diag.take().into_iter();
            got.map(|d| (d.severity, d.message)).collect::<Vec<_>>()
        };
        ctx.note_follow_text_once(text);
        ctx.note_follow_text_once(text);
        assert_eq!(take(), [(crate::diag::Severity::Note, text.to_string())]);
        let named = |name: &str| ProjectSettings {
            name: Some(name.to_string()),
            ..ProjectSettings::for_tests(UpdatePolicy::for_tests())
        };
        ctx.set_project(named("b"));
        ctx.note_follow_text_once(text);
        ctx.note_follow_text_once(text);
        assert_eq!(
            take(),
            [(crate::diag::Severity::Note, format!("project b: {text}"))]
        );
        ctx.set_project(named("c"));
        ctx.note_follow_text_once(text);
        assert_eq!(
            take(),
            [(crate::diag::Severity::Note, format!("project c: {text}"))]
        );
    }

    /// D505: at most 50 distinct `follow` warnings per pass; the flush ends
    /// the pass with one summary of the rest, and the next pass warns again.
    #[test]
    fn warn_follow_capped_per_pass() {
        let diag = Arc::new(Diagnostics::default());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
            .with_diagnostics(Arc::clone(&diag));
        let take = || {
            diag.take()
                .into_iter()
                .map(|d| d.message)
                .collect::<Vec<_>>()
        };
        for i in 0..60 {
            ctx.warn_follow_once(&format!("project:a/b:{i:02}.yml"), "could not be read (x)");
        }
        ctx.warn_follow_once("project:a/b:59.yml", "could not be read (x)");
        ctx.flush_follow_overflow();
        let got = take();
        assert_eq!(got.len(), 51);
        assert_eq!(got[49], "include project:a/b:49.yml could not be read (x)");
        assert_eq!(got[50], crate::follow::overflow_summary(10));
        ctx.warn_follow_once("project:a/b:x.yml", "could not be read (x)");
        ctx.flush_follow_overflow();
        assert_eq!(take(), ["include project:a/b:x.yml could not be read (x)"]);
    }

    /// D674, D686: the lines about a copy that was read after GitLab could
    /// not be asked count in the same 50, once per text and run; the summary
    /// speaks of them only when it hides one. The next pass starts anew.
    #[test]
    fn warn_follow_text_once_counts_in_cap() {
        use crate::follow::{overflow_summary, overflow_summary_upstream};
        let diag = Arc::new(Diagnostics::default());
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
            .with_diagnostics(Arc::clone(&diag));
        let pass = |fallbacks: std::ops::Range<usize>, includes: std::ops::Range<usize>| {
            for i in fallbacks.clone().chain(fallbacks) {
                ctx.warn_follow_text_once(&format!("a/b@{i}: read"));
            }
            for i in includes {
                ctx.warn_follow_once(&format!("{i}.yml"), "could not be read (x)");
            }
            ctx.flush_follow_overflow();
            let got = diag.take();
            assert!(got.iter().all(|d| d.class == WarnClass::Follow));
            got.into_iter().map(|d| d.message).collect::<Vec<_>>()
        };
        let got = pass(0..51, 0..0);
        assert_eq!((got.len(), got[49].as_str()), (51, "a/b@49: read"));
        assert_eq!(got[50], overflow_summary_upstream(1));
        let got = pass(0..0, 0..51);
        assert_eq!((got.len(), got[50].as_str()), (51, &*overflow_summary(1)));
        // Those shown are not hidden.
        let got = pass(100..150, 100..101);
        assert_eq!((got.len(), got[50].as_str()), (51, &*overflow_summary(1)));
        assert_eq!(pass(200..201, 200..201).len(), 2);
        // Seen in an earlier pass of the run: not again.
        assert_eq!(pass(0..51, 0..0), Vec::<String>::new());
    }

    /// D448: the hosts followed text was sent to, sorted, once each.
    #[test]
    fn followed_sent_sorted() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        assert!(ctx.followed_sent().is_empty());
        for h in ["z.example.com", "a.example.com", "z.example.com"] {
            ctx.record_followed_sent(h);
        }
        assert_eq!(ctx.followed_sent(), ["a.example.com", "z.example.com"]);
    }

    /// guard (D448): `send-followed-text` is off unless set.
    #[test]
    fn policy_send_followed_text_default_off() {
        let ctx = policy_ctx(vec![], Trust::default());
        assert!(!ctx.send_followed_text());
        assert!(!ctx.policy().send_followed_text());
        let on = ctx.policy().clone().with_send_followed_text(true);
        assert!(on.send_followed_text());
        let ctx = ctx.with_policy(on);
        assert!(ctx.send_followed_text());
    }

    fn policy_ctx(rules: Vec<Rule>, trust: Trust) -> Ctx {
        let base = BaseSettings {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
        };
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_policy(Policy::new(
            base,
            rules,
            Arc::new(trust),
        ))
    }

    /// PT-V4 (D232): `decide_at` emits the `policy` line; `whose=-` when no
    /// rule needs `whose`.
    #[tokio::test]
    async fn decide_at_emits_policy_line() {
        let label = "pin.rules[0] in repo";
        let docker = Location::image(&ImageRef::parse("alpine:3.20").expect("test image parses"));
        let mut ctx = policy_ctx(
            vec![off_rule(None, Some(Whose::ThirdParty), label)],
            Trust::default(),
        );
        let lines = trace_lines(&mut ctx);
        let d = ctx
            .decide_at(
                (".gitlab-ci.yml", 4),
                "gitlab-ci",
                "image",
                Where::Literal,
                Some(&docker),
            )
            .await;
        assert_eq!((d.style, d.rule.as_str()), (Style::Off, label));
        assert_eq!(
            *lines.lock().unwrap(),
            [format!(
                "policy .gitlab-ci.yml:5 gitlab-ci:image where=literal whose=third-party -> style=off update=off major=off min-age-days=0 ({label})"
            )]
        );

        let mut ctx = policy_ctx(vec![off_rule(None, None, "r")], Trust::default());
        let lines = trace_lines(&mut ctx);
        ctx.decide_at(
            ("a.yml", 0),
            "gitlab-ci",
            "image",
            Where::Literal,
            Some(&docker),
        )
        .await;
        assert_eq!(
            *lines.lock().unwrap(),
            [
                "policy a.yml:1 gitlab-ci:image where=literal whose=- -> style=off update=off major=off min-age-days=0 (r)"
            ]
        );
    }

    /// PT-V4: without a trace `decide_at` is `decide` and writes nothing.
    #[tokio::test]
    async fn decide_at_without_trace_is_decide() {
        let docker = Location::image(&ImageRef::parse("alpine:3.20").expect("test image parses"));
        let ctx = policy_ctx(
            vec![off_rule(None, Some(Whose::ThirdParty), "r")],
            Trust::default(),
        );
        let at = ctx
            .decide_at(
                ("a.yml", 0),
                "gitlab-ci",
                "image",
                Where::Literal,
                Some(&docker),
            )
            .await;
        let plain = ctx
            .decide("gitlab-ci", "image", Where::Literal, Some(&docker))
            .await;
        assert_eq!(at, plain);
    }

    /// P §8.9: `Ctx::decide` asks the policy with the reference's `whose`
    /// (trust registries make it own; no location is third-party).
    #[tokio::test]
    async fn decide_uses_policy() {
        let label = "pin.rules[0] in repo";
        let rules = || vec![off_rule(None, Some(Whose::ThirdParty), label)];
        let docker = Location::image(&ImageRef::parse("alpine:3.20").expect("test image parses"));
        let ctx = policy_ctx(rules(), Trust::default());
        let d = ctx
            .decide("gitlab-ci", "image", Where::Literal, Some(&docker))
            .await;
        assert_eq!((d.style, d.rule.as_str()), (Style::Off, label));

        let trust = Trust {
            registries: vec![RegistryPrefix::parse_entry("docker.io/library").expect("entry")],
            ..Trust::default()
        };
        let ctx = policy_ctx(rules(), trust);
        let d = ctx
            .decide("gitlab-ci", "image", Where::Literal, Some(&docker))
            .await;
        assert_eq!(d.style, Style::Digest);
        let d = ctx.decide("gitlab-ci", "image", Where::Literal, None).await;
        assert_eq!((d.style, d.rule.as_str()), (Style::Off, label));
    }

    /// The caller's `where` reaches the policy.
    #[tokio::test]
    async fn decide_where_is_passed() {
        let ctx = policy_ctx(
            vec![off_rule(Some(Where::Literal), None, "r")],
            Trust::default(),
        );
        let lit = ctx.decide("gitlab-ci", "image", Where::Literal, None).await;
        let var = ctx
            .decide("gitlab-ci", "image", Where::Variable, None)
            .await;
        assert_eq!((lit.style, var.style), (Style::Off, Style::Digest));
    }

    /// Design §6.5 (H3): the helper child's environment is an allow-list
    /// (names and prefixes); PATH keeps its absolute entries only;
    /// pin-toolkit's own credential variables never pass; Debug prints
    /// names only.
    #[test]
    fn helper_env_allow_list() {
        let keep = [
            "HOME",
            "LANG",
            "LC_ALL",
            "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS",
            "GNUPGHOME",
            "PASSWORD_STORE_DIR",
            "AWS_PROFILE",
            "CLOUDSDK_CONFIG",
            "AZURE_CONFIG_DIR",
            "https_proxy",
            "SSL_CERT_FILE",
        ];
        let drop = [
            "GITLAB_TOKEN",
            "CI_JOB_TOKEN",
            "DOCKERHUB_USER",
            "DOCKERHUB_TOKEN",
            "GITHUB_TOKEN",
            "FOO",
        ];
        let mut vars: BTreeMap<String, String> = keep
            .iter()
            .map(|k| (k.to_string(), format!("val-{k}")))
            .collect();
        for k in drop {
            vars.insert(k.to_string(), format!("SECRET-VALUE-{k}"));
        }
        vars.insert("PATH".to_string(), ":rel:/a:/b".to_string());
        let env = HelperEnv::from_vars(&vars);
        for k in keep {
            assert_eq!(env.get(k), Some(format!("val-{k}").as_str()), "{k}");
        }
        for k in drop {
            assert_eq!(env.get(k), None, "{k}");
        }
        assert_eq!(env.get("PATH"), Some("/a:/b"));
        assert_eq!(env.iter().count(), keep.len() + 1);
        let printed = format!("{env:?}");
        assert!(printed.contains("AWS_PROFILE"), "{printed}");
        assert!(!printed.contains("val-"), "{printed}");
        assert!(!printed.contains("SECRET-VALUE"), "{printed}");
        assert!(!printed.contains("/a:/b"), "{printed}");
    }

    /// Design §6.5 (H3): the helper runs in HOME when it is absolute, else
    /// in `/`; never in the repository.
    #[test]
    fn helper_cwd_choice() {
        let dir = |_: &Path| true;
        assert_eq!(helper_cwd(Some(Path::new("/h")), dir), PathBuf::from("/h"));
        assert_eq!(helper_cwd(Some(Path::new("rel")), dir), PathBuf::from("/"));
        assert_eq!(helper_cwd(None, dir), PathBuf::from("/"));
    }

    /// Review L2: an absolute HOME that is not a directory (Debian
    /// `nobody`, many CI images) is no cwd: `/`, not `spawn failed`.
    #[test]
    fn helper_cwd_home_must_be_a_directory() {
        let probed = std::cell::RefCell::new(Vec::new());
        let not_dir = |p: &Path| {
            probed.borrow_mut().push(p.to_path_buf());
            false
        };
        assert_eq!(
            helper_cwd(Some(Path::new("/nonexistent")), not_dir),
            PathBuf::from("/")
        );
        assert_eq!(*probed.borrow(), [PathBuf::from("/nonexistent")]);
        let is_dir = |p: &Path| p == Path::new("/h");
        assert_eq!(
            helper_cwd(Some(Path::new("/h")), is_dir),
            PathBuf::from("/h")
        );
    }

    /// H3 (main's answer): a helper never sees pin-toolkit's tokens, even
    /// under an allowed name: not a `[hosts]` token-env variable
    /// (`AWS_GITLAB_TOKEN`, bound below), not a copy of `GITLAB_TOKEN`.
    #[cfg(all(unix, feature = "oci"))]
    #[tokio::test]
    async fn helper_env_drops_pin_toolkit_tokens() {
        use std::os::unix::fs::PermissionsExt;
        let exe = std::env::current_exe().unwrap();
        let home = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(format!("pin-core-helper-env-tokens-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(home.join(".docker")).unwrap();
        std::fs::write(home.join(".docker/config.json"), r#"{"credsStore":"x"}"#).unwrap();
        let helper = bin.join("docker-credential-x");
        let answer = r#"${AWS_GITLAB_TOKEN-unset}|${AWS_COPY-unset}|${AWS_PROFILE-unset}"#;
        let body =
            format!("#!/bin/sh\nprintf '{{\"Username\":\"%s\",\"Secret\":\"s\"}}' \"{answer}\"\n");
        std::fs::write(&helper, body).unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tools = std::env::var("PATH").unwrap_or_default();
        let dirs = std::iter::once(bin.clone())
            .chain(std::env::split_paths(&tools).filter(|d| d.is_absolute()));
        let search = std::env::join_paths(dirs).unwrap().into_string().unwrap();
        let vars = vars(&[
            ("HOME", home.to_str().unwrap()),
            ("PATH", &search),
            ("GITLAB_TOKEN", "SECRET-VALUE-G"),
            ("AWS_COPY", "SECRET-VALUE-G"),
            ("AWS_GITLAB_TOKEN", "bt-SECRET-VALUE"),
            ("AWS_PROFILE", "p"),
        ]);
        let mut env = ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap();
        env.gitlab.bound =
            BTreeMap::from([("bound.example".to_string(), "bt-SECRET-VALUE".to_string())]);
        let found = env
            .creds()
            .lookup("h.test", "r", &crate::net::Trace::default())
            .await
            .map(|f| f.creds);
        let user = match found {
            Some(crate::oci::registry::HostCreds::Basic { user, .. }) => user,
            other => panic!("{other:?}"),
        };
        assert_eq!(user, "unset|unset|p");
        std::fs::remove_dir_all(&home).ok();
    }

    /// As [`helper_env_drops_pin_toolkit_tokens`], for the password of a
    /// `[hosts]` helm-repo binding.
    #[cfg(feature = "oci")]
    #[test]
    fn helper_env_never_gets_helm_passwords() {
        let vars = vars(&[
            ("AWS_HELM_PASSWORD", "SECRET-VALUE-H"),
            ("AWS_PROFILE", "p"),
        ]);
        let mut env = ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap();
        let login = BasicAuth {
            user: "u".into(),
            password: "SECRET-VALUE-H".into(),
        };
        env.helm_repos = BTreeMap::from([("h".into(), Some(login)), ("g".into(), None)]);
        let helper = env.helper_env();
        assert_eq!(helper.get("AWS_HELM_PASSWORD"), None);
        assert_eq!(helper.get("AWS_PROFILE"), Some("p"));
    }

    /// O5/D111: `creds()` passes `net.helper_timeout` to the helper runner
    /// (a `sleep 5` helper is killed after 1 ms; real wait ≈ 1 ms).
    #[cfg(all(unix, feature = "oci"))]
    #[tokio::test]
    async fn creds_use_the_configured_helper_timeout() {
        use std::os::unix::fs::PermissionsExt;
        let exe = std::env::current_exe().unwrap();
        let home = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(format!(
                "pin-core-run-helper-timeout-{}",
                std::process::id()
            ));
        let _ = std::fs::remove_dir_all(&home);
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(home.join(".docker")).unwrap();
        std::fs::write(home.join(".docker/config.json"), r#"{"credsStore":"x"}"#).unwrap();
        let helper = bin.join("docker-credential-x");
        std::fs::write(&helper, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tools = std::env::var("PATH").unwrap_or_default();
        let dirs = std::iter::once(bin.clone())
            .chain(std::env::split_paths(&tools).filter(|d| d.is_absolute()));
        let search = std::env::join_paths(dirs).unwrap().into_string().unwrap();
        let vars = vars(&[("HOME", home.to_str().unwrap()), ("PATH", &search)]);
        let mut env = ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap();
        env.net.helper_timeout = std::time::Duration::from_millis(1);
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = std::sync::Arc::clone(&lines);
        let trace = crate::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        let creds = env.creds();
        let lookup = creds.lookup("h.test", "r", &trace);
        let found = tokio::time::timeout(std::time::Duration::from_secs(2), lookup)
            .await
            .expect("the helper timeout was not applied");
        assert!(found.is_none());
        let lines = lines.lock().unwrap();
        assert!(
            lines.iter().any(|l| l.contains("timed out after")),
            "{lines:?}"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    fn gitlab_env(
        primary: &str,
        ci_server_host: Option<&str>,
        gitlab_token: Option<&str>,
        ci_job_token: Option<&str>,
    ) -> GitlabEnv {
        let vars: BTreeMap<String, String> = [
            ("CI_SERVER_HOST", ci_server_host),
            ("GITLAB_TOKEN", gitlab_token),
            ("CI_JOB_TOKEN", ci_job_token),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k.to_string(), v.to_string())))
        .collect();
        GitlabEnv::from_vars(&vars, Some(primary.to_string()), BTreeSet::new()).unwrap()
    }

    /// D31 + D37 (T-D12): `GITLAB_TOKEN` only to the primary, `CI_JOB_TOKEN`
    /// only to `CI_SERVER_HOST`, `GITLAB_TOKEN` wins when both apply.
    #[test]
    fn auth_for_binds_tokens() {
        use GitlabAuth::{Anonymous, Job, Private};
        let (com, ex) = ("gitlab.com", "gitlab.example.com");
        let pt = || Private("pt".into());
        let table = [
            ((com, None, Some("pt"), None, com), pt()),
            ((com, None, Some("pt"), None, ex), Anonymous),
            ((ex, Some(ex), None, Some("jt"), ex), Job("jt".into())),
            ((com, Some(ex), None, Some("jt"), com), Anonymous),
            ((com, None, None, Some("jt"), com), Anonymous), // the pre-M5d leak
            ((ex, Some(ex), Some("pt"), Some("jt"), ex), pt()),
        ];
        for ((primary, server, token, job, host), want) in table {
            let env = gitlab_env(primary, server, token, job);
            assert_eq!(
                env.auth_for(host),
                want,
                "{primary} {server:?} {token:?} {job:?} → {host}"
            );
        }

        // Primary: explicit > CI_SERVER_HOST > gitlab.com; empty = unset.
        let vars = |kv: &[(&str, &str)]| -> BTreeMap<String, String> {
            kv.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let primary = |vars: &BTreeMap<String, String>, p: Option<&str>| {
            GitlabEnv::from_vars(vars, p.map(str::to_string), BTreeSet::new())
                .unwrap()
                .primary
        };
        let server = vars(&[("CI_SERVER_HOST", ex)]);
        assert_eq!(primary(&server, Some("h.example")), "h.example");
        assert_eq!(primary(&server, None), ex);
        assert_eq!(primary(&server, Some("")), ex);
        assert_eq!(primary(&BTreeMap::new(), None), com);
        assert_eq!(primary(&vars(&[("CI_SERVER_HOST", "")]), None), com);
        let empty = vars(&[("GITLAB_TOKEN", ""), ("CI_JOB_TOKEN", "")]);
        let env = GitlabEnv::from_vars(&empty, None, BTreeSet::new()).unwrap();
        assert_eq!(env.auth_for(com), Anonymous);
        assert_eq!(env.ci_server_host, None);

        // Enabled hosts and the resolve set: {primary} ∪ hosts.
        let env =
            GitlabEnv::from_vars(&BTreeMap::new(), None, BTreeSet::from([ex.to_string()])).unwrap();
        assert!(env.enabled(com) && env.enabled(ex) && !env.enabled("other.example"));
        assert_eq!(
            env.resolve_set(),
            BTreeSet::from([com.to_string(), ex.to_string()])
        );
    }

    /// Spec §7.3: a `bound` token goes as `PRIVATE-TOKEN` to its own host
    /// only, after the env bindings (they win); `Debug` hides its value.
    /// T30a (security L1, D547): a followed file's read asks in `host_key`
    /// form, and a primary, `CI_SERVER_HOST` or binding written with
    /// `:443` (any case) is that host; another port is another host, and
    /// `auth_for` keeps D99's exact form.
    #[test]
    fn auth_for_key_443_equivalent() {
        use GitlabAuth::{Anonymous, Job, Private};
        let key = "gitlab.example.com";
        for configured in [key, "GitLab.Example.com:443"] {
            let env = gitlab_env(configured, None, Some("pt"), None);
            assert_eq!(env.auth_for_key(key), Private("pt".into()), "{configured}");
            let env = gitlab_env("gitlab.com", Some(configured), None, Some("jt"));
            assert_eq!(env.auth_for_key(key), Job("jt".into()), "{configured}");
            let mut env = gitlab_env("gitlab.com", None, None, None);
            env.bound = BTreeMap::from([(normalise_host(configured), "bt".to_string())]);
            assert_eq!(env.auth_for_key(key), Private("bt".into()), "{configured}");
        }
        let env = gitlab_env("gitlab.example.com:8443", None, Some("pt"), None);
        assert_eq!(env.auth_for_key(key), Anonymous);
        assert_eq!(
            env.auth_for_key("gitlab.example.com:8443"),
            Private("pt".into())
        );
        let env = gitlab_env("gitlab.example.com:443", None, Some("pt"), None);
        assert_eq!(env.auth_for(key), Anonymous, "D99: auth_for is exact");
    }

    #[test]
    fn auth_for_bound_host() {
        use GitlabAuth::{Anonymous, Job, Private};
        const BT: &str = "b0und-s3cr3t";
        let (com, ex, other) = ("gitlab.com", "gitlab.example.com", "other.example");
        let mut env = gitlab_env(com, Some(other), None, None);
        env.bound = BTreeMap::from([
            (ex.to_string(), BT.to_string()),
            (com.to_string(), String::new()), // empty = no credential
        ]);
        assert_eq!(env.auth_for(ex), Private(BT.into()));
        assert_eq!(env.auth_for(com), Anonymous);
        assert_eq!(env.auth_for(other), Anonymous);
        assert_eq!(env.auth_for("gitlab.example.com:8443"), Anonymous);

        let mut env = gitlab_env(ex, Some(other), Some("pt"), Some("jt"));
        env.bound = [ex, other, com]
            .into_iter()
            .map(|h| (h.to_string(), BT.to_string()))
            .collect();
        assert_eq!(env.auth_for(ex), Private("pt".into()));
        assert_eq!(env.auth_for(other), Job("jt".into()));
        assert_eq!(env.auth_for(com), Private(BT.into()));

        let printed = format!("{env:?}");
        assert!(!printed.contains(BT), "secret leaked: {printed}");
        assert!(
            printed.contains(r#"bound: {"gitlab.com": <redacted>, "#),
            "{printed}"
        );
    }

    /// Review M3 L3: the `creds gitlab` label names the rule auth_for
    /// applied, also where a later rule would match too.
    #[test]
    fn auth_source_names_each_rule() {
        use GitlabAuth::{Anonymous, Job, Private};
        const BT: &str = "b0und-s3cr3t";
        let (com, ex, other) = ("gitlab.com", "gitlab.example.com", "other.example");
        let mut env = gitlab_env(ex, Some(other), Some("pt"), Some("jt"));
        env.bound = [ex, other, com]
            .into_iter()
            .map(|h| (h.to_string(), BT.to_string()))
            .collect();
        let rows = [
            (ex, Private("pt".into()), "GITLAB_TOKEN (PRIVATE-TOKEN)"),
            (other, Job("jt".into()), "CI_JOB_TOKEN (JOB-TOKEN)"),
            (
                com,
                Private(BT.into()),
                "[hosts] token-env binding (PRIVATE-TOKEN)",
            ),
            ("unbound.example", Anonymous, "anonymous"),
        ];
        for (host, auth, label) in rows {
            assert_eq!(env.auth_source(host), (auth.clone(), label), "{host}");
            assert_eq!(env.auth_for(host), auth, "{host}");
        }
    }

    /// D99: host names are ASCII-case-insensitive. `from_vars` lowercases
    /// every host source once (`primary`, `GITLAB_URI`, `CI_SERVER_HOST`,
    /// `hosts`; port kept); `enabled`/`auth_for` lowercase the queried host,
    /// so a case variant of a host is that host and nothing else is.
    #[test]
    fn host_case_variants_are_the_same_host() {
        use GitlabAuth::{Anonymous, Job, Private};
        let kv = vars(&[
            ("CI_SERVER_HOST", "CI.Example.COM:8443"),
            ("CI_JOB_TOKEN", "jt"),
            ("GITLAB_TOKEN", "pt"),
        ]);
        let hosts = BTreeSet::from(["Other.Example".to_string(), "Kelvin.Example".to_string()]);
        let mut env =
            GitlabEnv::from_vars(&kv, Some("GitLab.Example.com".to_string()), hosts).unwrap();
        assert_eq!(env.primary, "gitlab.example.com");
        assert_eq!(env.ci_server_host.as_deref(), Some("ci.example.com:8443"));
        assert_eq!(
            env.hosts,
            BTreeSet::from(["kelvin.example".to_string(), "other.example".to_string()])
        );
        env.bound = BTreeMap::from([
            ("bound.example".to_string(), "bt".to_string()),
            ("kelvin.example".to_string(), "kt".to_string()),
        ]);
        for h in [
            "gitlab.example.com",
            "GITLAB.EXAMPLE.COM",
            "GitLab.Example.com",
        ] {
            assert!(env.enabled(h), "{h}");
            assert_eq!(env.auth_for(h), Private("pt".into()), "{h}");
        }
        for h in ["ci.example.com:8443", "CI.EXAMPLE.COM:8443"] {
            assert_eq!(env.auth_for(h), Job("jt".into()), "{h}");
        }
        for h in ["bound.example", "Bound.EXAMPLE"] {
            assert_eq!(env.auth_for(h), Private("bt".into()), "{h}");
        }
        assert!(env.enabled("OTHER.example") && env.enabled("KELVIN.example"));
        assert_eq!(env.auth_for("Other.Example"), Anonymous);
        assert_eq!(env.auth_for("KELVIN.example"), Private("kt".into()));
        // No widening: another name in any case stays anonymous and is not
        // enabled; no Unicode folding (U+212A KELVIN SIGN lowercases to
        // `k` under Unicode rules, not under ASCII rules).
        for h in [
            "ci.example.com",      // CI_SERVER_HOST has a port
            "gitlab.example.com.", // trailing dot: another name
            "gitlab.example.com:443",
            "GitLab.Example.com.evil.example",
            "bound.example.evil",
            "\u{212A}elvin.example",
        ] {
            assert_eq!(env.auth_for(h), Anonymous, "{h}");
            assert!(!env.enabled(h), "{h}");
        }
        // The job token never reaches the primary, the primary token never
        // the CI server, in any case.
        assert_eq!(env.auth_for("CI.Example.COM:8443"), Job("jt".into()));
        let env =
            GitlabEnv::from_vars(&kv, Some("GITLAB.com".to_string()), BTreeSet::new()).unwrap();
        assert_eq!(env.auth_for("gitlab.COM"), Private("pt".into()));
        assert_eq!(env.auth_for("ci.example.com:8443"), Job("jt".into()));
        let job_only = vars(&[("CI_SERVER_HOST", "CI.Example.COM"), ("CI_JOB_TOKEN", "jt")]);
        let env =
            GitlabEnv::from_vars(&job_only, Some("gitlab.com".into()), BTreeSet::new()).unwrap();
        assert_eq!(env.auth_for("GitLab.com"), Anonymous);
        assert_eq!(env.auth_for("ci.example.com"), Job("jt".into()));
    }

    /// D99: `GITLAB_URI` and `CI_SERVER_HOST` are lowercased after the
    /// check; an invalid value is echoed as given.
    #[test]
    fn env_hosts_lowercased_errors_echo_the_value() {
        assert_eq!(
            primary_of(
                &[("GITLAB_URI", "https://GitLab.Example.COM:8443/Group/")],
                None
            ),
            "gitlab.example.com:8443"
        );
        assert_eq!(
            primary_of(&[("CI_SERVER_HOST", "GitLab.Example.COM")], None),
            "gitlab.example.com"
        );
        let err = |kv: &[(&str, &str)]| {
            GitlabEnv::from_vars(&vars(kv), None, BTreeSet::new()).unwrap_err()
        };
        assert_eq!(
            err(&[("CI_SERVER_HOST", "Bad_Host.COM")]),
            "CI_SERVER_HOST: invalid GitLab host (expected name[:port])"
        );
        assert_eq!(
            err(&[("GITLAB_URI", "https://Bad_Host.COM/")]),
            "GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])"
        );
        // Non-ASCII is still rejected, never folded.
        assert_eq!(
            err(&[("CI_SERVER_HOST", "gitlab.\u{212A}.example")]),
            "CI_SERVER_HOST: invalid GitLab host (expected name[:port])"
        );
        // Decision 18: a pasted token is never echoed, only the variable.
        let token = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
        for (var, v, want) in [
            (
                "CI_SERVER_HOST",
                token.to_string(),
                "CI_SERVER_HOST: invalid GitLab host (expected name[:port])",
            ),
            (
                "GITLAB_URI",
                format!("https://{token}/x"),
                "GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])",
            ),
        ] {
            let e = err(&[(var, v.as_str())]);
            assert_eq!(e, want, "{var}");
            assert!(!e.contains("ghp_"), "{var}: {e}");
        }
    }

    fn vars(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// The primary from `vars` and the explicit `primary`.
    fn primary_of(kv: &[(&str, &str)], primary: Option<&str>) -> String {
        GitlabEnv::from_vars(&vars(kv), primary.map(str::to_string), BTreeSet::new())
            .unwrap()
            .primary
    }

    /// Owner 2026-11-11: a `GITLAB_URI` URL gives its `host[:port]`.
    #[test]
    fn gitlab_uri_url_with_port_and_path() {
        let ex = "gitlab.example.com:8443";
        for uri in [
            "https://gitlab.example.com:8443",
            "https://gitlab.example.com:8443/",
            "https://gitlab.example.com:8443/group/sub/",
            "https://gitlab.example.com:8443?x=1",
            "https://gitlab.example.com:8443#top",
        ] {
            assert_eq!(primary_of(&[("GITLAB_URI", uri)], None), ex, "{uri}");
        }
    }

    #[test]
    fn gitlab_uri_bare_host() {
        for uri in [
            "gitlab.example.com",
            "gitlab.example.com/",
            "gitlab.example.com/g",
        ] {
            assert_eq!(
                primary_of(&[("GITLAB_URI", uri)], None),
                "gitlab.example.com",
                "{uri}"
            );
        }
    }

    /// The scheme is `http://` or `https://`, in any case.
    #[test]
    fn gitlab_uri_http_scheme() {
        for uri in [
            "http://gitlab.example.com",
            "HTTP://gitlab.example.com/",
            "HttpS://gitlab.example.com/g/p",
        ] {
            assert_eq!(
                primary_of(&[("GITLAB_URI", uri)], None),
                "gitlab.example.com",
                "{uri}"
            );
        }
    }

    /// Invalid → an error even with an explicit primary, never a fallback
    /// to `gitlab.com`; a URL's userinfo never reaches the message.
    #[test]
    fn gitlab_uri_invalid_is_an_error() {
        // The error of `uri`: the same with or without an explicit primary.
        let err = |uri: &str| {
            let kv = vars(&[("GITLAB_URI", uri), ("GITLAB_TOKEN", "pt")]);
            let e = GitlabEnv::from_vars(&kv, None, BTreeSet::new()).unwrap_err();
            assert_eq!(
                GitlabEnv::from_vars(&kv, Some("gitlab.com".into()), BTreeSet::new()),
                Err(e.clone())
            );
            assert_eq!(
                ResolverEnv::from_vars(&kv, None, BTreeSet::new()).map(|e| e.gitlab),
                Err(e.clone())
            );
            e
        };
        let table = [
            ("ftp://gitlab.example.com", "ftp:"),
            ("https://", ""),
            ("https://gitlab.example.com:0/", "gitlab.example.com:0"),
            ("gitlab.example.com:99999", "gitlab.example.com:99999"),
            ("https://-x.example/p", "-x.example"),
        ];
        for (uri, shown) in table {
            let e = err(uri);
            assert_eq!(
                e, "GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])",
                "{uri}"
            );
            assert!(shown.is_empty() || !e.contains(shown), "{uri}: {e}");
        }
        // Review L2, decision 18: no part of an invalid URL reaches the
        // message.
        let e = err("https://bad_host/?private_token=SECRET");
        assert_eq!(
            e,
            "GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])"
        );
        assert!(!e.contains("SECRET"), "{e}");
        // Review H1: any `@` is a credential, even where the host cut would
        // land inside the userinfo (`oauth2:1234` would be a valid host).
        let creds = [
            ("https://gitlab.com@evil.example/", "evil"),
            ("https://oauth2:s3cr3t@gitlab.example.com", "s3cr3t"),
            ("oauth2:t0k@gitlab.example.com", "t0k"),
            ("https://oauth2:p/ss@h", "ss"),
            ("https://oauth2:p?ss@h", "ss"),
            ("https://oauth2:p#ss@h", "ss"),
            ("https://oauth2:1234/x@h", "1234"),
        ];
        for (uri, secret) in creds {
            let e = err(uri);
            assert_eq!(e, "GITLAB_URI: a GitLab URL must not contain credentials");
            assert!(!e.contains(secret) && !e.contains("oauth2"), "{uri}: {e}");
        }
    }

    /// `GITLAB_URI` beats `CI_SERVER_HOST` for the primary (and so gets
    /// `GITLAB_TOKEN`), but never `CI_JOB_TOKEN` (D37).
    #[test]
    fn gitlab_uri_precedence_over_ci_server_host() {
        use GitlabAuth::{Anonymous, Job, Private};
        let (uri, server) = ("gitlab.example.com", "ci.example");
        let both = [
            ("GITLAB_URI", "https://gitlab.example.com/"),
            ("CI_SERVER_HOST", server),
        ];
        assert_eq!(primary_of(&both, None), uri);
        assert_eq!(primary_of(&[("GITLAB_URI", ""), both[1]], None), server);
        assert_eq!(primary_of(&[("GITLAB_URI", "")], None), "gitlab.com");

        let tokens = [("GITLAB_TOKEN", "pt"), ("CI_JOB_TOKEN", "jt")];
        let env = GitlabEnv::from_vars(
            &vars(&[both[0], both[1], tokens[0], tokens[1]]),
            None,
            BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(env.auth_for(uri), Private("pt".into()));
        assert_eq!(env.auth_for(server), Job("jt".into()));
        let env =
            GitlabEnv::from_vars(&vars(&[both[0], tokens[1]]), None, BTreeSet::new()).unwrap();
        assert_eq!(env.ci_server_host, None);
        assert_eq!(env.auth_for(uri), Anonymous);
        assert_eq!(env.auth_for("gitlab.com"), Anonymous);
    }

    /// The explicit primary (CLI > `PIN_TOOLKIT_GITLAB_HOST`) beats it.
    #[test]
    fn gitlab_uri_arg_beats_it() {
        let kv = [
            ("GITLAB_URI", "https://gitlab.example.com"),
            ("CI_SERVER_HOST", "ci.example"),
        ];
        assert_eq!(primary_of(&kv, Some("h.example")), "h.example");
        assert_eq!(primary_of(&kv, Some("")), "gitlab.example.com");
    }

    /// Host syntax (review-2 L6, M5d final N5): `name[:port]`, labels of
    /// letters, digits and inner `-`, port 1..=65535.
    #[test]
    fn valid_gitlab_host_syntax() {
        let good = [
            "gitlab.com",
            "gitlab.example.com:8443",
            "a",
            "x-1.example",
            "127.0.0.1:9",
            "h:1",
            "h:65535",
            "GitLab.Example.COM",
        ];
        for h in good {
            assert!(valid_gitlab_host(h), "{h} must be valid");
        }
        let bad = [
            "",
            ".",
            "-",
            "..",
            "a..b",
            ".gitlab.com",
            "gitlab.com.",
            "-gitlab.com",
            "gitlab-.com",
            "a.-b.c",
            "gitlab.com@evil.example",
            "gitlab.com@127.0.0.1:9",
            "https://x",
            "a b",
            "h?x",
            "h#x",
            "h/x",
            "h:",
            "h:x",
            "h:0",
            "h:65536",
            "h:99999999999",
            "h:+1",
            "h:1:2",
            ":443",
            "ä.example",
        ];
        for h in bad {
            assert!(!valid_gitlab_host(h), "{h} must be invalid");
        }
    }

    /// M5d final M1: an invalid `CI_SERVER_HOST` fails loud (it would be the
    /// default primary and the job token's host), even when an explicit
    /// primary is set; an empty one is unset.
    #[test]
    fn invalid_ci_server_host_is_an_error() {
        let bad = "gitlab.com@127.0.0.1:9";
        let vars: BTreeMap<String, String> = [
            ("CI_SERVER_HOST", bad),
            ("CI_JOB_TOKEN", "jt"),
            ("GITLAB_TOKEN", "pt"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let want = Err("CI_SERVER_HOST: invalid GitLab host (expected name[:port])".to_string());
        assert_eq!(GitlabEnv::from_vars(&vars, None, BTreeSet::new()), want);
        assert_eq!(
            GitlabEnv::from_vars(&vars, Some("gitlab.com".into()), BTreeSet::new()),
            want
        );
        assert_eq!(
            ResolverEnv::from_vars(&vars, None, BTreeSet::new()).map(|e| e.gitlab),
            want
        );
    }
}

#[cfg(all(test, not(feature = "gitlab")))]
mod own_path_tests {
    use super::*;
    use crate::git::Remote;
    use crate::policy::RemoteReads;

    /// D213, review M5: inputs that derive a projects-API read are a note
    /// without the `gitlab` feature, never a request or a warning.
    #[tokio::test]
    async fn own_path_api_not_built() {
        let own = OwnPathInputs {
            origin: Some(Remote {
                host: "gitlab.example.com".into(),
                port: None,
                path: "group/app".into(),
            }),
            primary: "gitlab.example.com".into(),
            remote_reads: RemoteReads {
                hosts: BTreeMap::from([("gitlab.example.com".into(), None)]),
            },
            own_path_api: true,
            api_built: true,
            ..OwnPathInputs::default()
        };
        let s = ProjectSettings {
            own,
            ..ProjectSettings::for_tests(UpdatePolicy::for_tests())
        };
        let ctx = Ctx::for_run(s, 0, ResolverEnv::default());
        let reason = "own-path-api: not built without the gitlab-ci plugin";
        assert_eq!(ctx.own_registry_path().await, Err(reason.to_string()));
        let note = TrustLine::Unknown {
            reason: reason.to_string(),
            warn: false,
        };
        assert_eq!(ctx.take_trust_lines(), vec![note]);
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn id(canon: &str, inode: Option<((u64, u64), u64)>) -> Ident {
        Ident {
            canon: PathBuf::from(canon),
            inode,
        }
    }

    /// The entry of each route (`file_of`) for `idents`.
    fn ids(idents: &[Ident]) -> Vec<u32> {
        entries(idents).1.iter().map(|f| f.0).collect()
    }

    /// Off Unix (L1): one canonical path is one entry, however often routed.
    #[test]
    fn same_path_shares_without_inode() {
        let x = || id("/p/x", None);
        assert_eq!(ids(&[x(), id("/p/y", None), x()]), [0, 1, 0]);
    }

    /// L2: equal `(dev, ino)` with `nlink == 1` is two files (inode reuse).
    #[test]
    fn inode_reuse_is_not_one_file() {
        let a = id("/p/a", Some(((7, 9), 1)));
        let b = id("/p/b", Some(((7, 9), 1)));
        assert_eq!(ids(&[a, b]), [0, 1]);
    }

    /// L2: hard links (equal `(dev, ino)`, `nlink > 1`) are one file.
    #[test]
    fn hard_links_share() {
        let a = id("/p/a", Some(((7, 9), 2)));
        let b = id("/p/b", Some(((7, 9), 2)));
        assert_eq!(ids(&[a, b]), [0, 0]);
    }

    /// A symlink and its target: equal canonical paths, one file.
    #[test]
    fn canonical_path_wins_over_inode() {
        let a = id("/p/a", Some(((7, 9), 1)));
        let b = id("/p/a", Some(((7, 9), 1)));
        assert_eq!(ids(&[a, b]), [0, 0]);
    }

    #[test]
    fn distinct_files_get_entries_in_route_order() {
        let a = id("/p/a", Some(((7, 1), 2)));
        let b = id("/p/b", Some(((7, 2), 2)));
        let c = id("/p/a", Some(((7, 1), 2)));
        let (first, file_of) = entries(&[a, b, c]);
        assert_eq!(first, [0, 1]);
        assert_eq!(file_of.iter().map(|f| f.0).collect::<Vec<_>>(), [0, 1, 0]);
    }
}

/// The seam of the project pass (D393; B.T17, B.T18a, B.T18b): `run_project_in`
/// over a test reader and `FakeModel` (the names hold `run_` for `TC run_`).
#[cfg(test)]
mod run_in_tests {
    use std::cell::RefCell;

    use super::pass::fake::{FakeModel, sel};
    use super::*;
    use crate::files::MemFiles;
    use crate::plugin::Plugin as _;

    /// What the test reader was called with: root, table, first free id.
    type Calls = RefCell<Vec<(PathBuf, Vec<ProjectFile>, u32)>>;

    /// A scratch directory under the crate's `.tmp/`, removed on drop.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(test: &str, files: &[(&str, &str)]) -> Scratch {
        let dir = PathBuf::from(format!(".tmp/run-in-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, text) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        Scratch(dir)
    }

    fn opts(dry_run: bool) -> RunOptions {
        RunOptions {
            dry_run,
            check: false,
            concurrency: 4,
        }
    }

    /// A ctx whose trace lines go to the returned sink.
    fn traced() -> (Ctx, Arc<Mutex<Vec<String>>>) {
        let mut ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        let lines: Arc<Mutex<Vec<String>>> = Default::default();
        let sink = Arc::clone(&lines);
        ctx.env.net.trace =
            crate::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        (ctx, lines)
    }

    fn route<'a>(p: &'a dyn DynPlugin, s: &'a Selection, path: PathBuf, d: &str) -> Route<'a> {
        Route {
            plugin: p,
            sel: s,
            path,
            display: d.to_string(),
        }
    }

    type ReadOut = io::Result<Box<dyn ProjectFiles + Sync>>;

    /// A reader that records its calls and serves an empty `MemFiles`.
    fn recording(calls: &Calls) -> impl Fn(&Path, Vec<ProjectFile>, u32) -> ReadOut + '_ {
        move |root, table, first| {
            calls.borrow_mut().push((root.to_path_buf(), table, first));
            Ok(Box::new(MemFiles::new()))
        }
    }

    /// What a [`Canned`] pass does with one file's rows before handing
    /// them over: the fake, the files the pass saw, the file, its rows.
    type Then = dyn Fn(&FakeModel, &dyn ProjectFiles, &ProjectFile, Vec<Planned>) -> Vec<Planned>;

    /// A plugin with a project pass, standing in for the driver (`pass::plan`
    /// is Lane P's and a stub here): `plan_project` plans every run file of
    /// `i.files` on the text the pass sees with FakeModel's per-file plan,
    /// marks each row kind `pass`, runs `then` over them and reports
    /// `orphans`; `plan_shown` is FakeModel's.
    struct Canned {
        fake: FakeModel,
        then: Box<Then>,
        orphans: Vec<(String, usize)>,
    }

    impl Canned {
        fn new() -> Self {
            Self {
                fake: FakeModel::default(),
                then: Box::new(|_, _, _, rows| rows),
                orphans: Vec::new(),
            }
        }
    }

    impl crate::plugin::PluginMeta for Canned {
        fn id(&self) -> &'static str {
            "canned"
        }

        fn kinds(&self) -> &'static [crate::plugin::KindSpec] {
            self.fake.kinds()
        }
    }

    impl DynPlugin for Canned {
        fn plan_shown<'a>(
            &'a self,
            ctx: &'a Ctx,
            path: &'a Path,
            display: &'a str,
            text: &'a str,
            sel: &'a Selection,
            concurrency: usize,
        ) -> crate::plugin::LocalBoxFuture<'a, Result<Vec<Finding>, crate::plugin::ScanError>>
        {
            self.fake
                .plan_shown(ctx, path, display, text, sel, concurrency)
        }

        fn plan_project<'a>(
            &'a self,
            ctx: &'a Ctx,
            i: PassIn<'a>,
        ) -> crate::plugin::LocalBoxFuture<'a, Option<PassOut>> {
            Box::pin(async move {
                let mut files = BTreeMap::new();
                for f in i.files.run_files() {
                    let text = f.text.as_deref().unwrap_or_default();
                    let path = Path::new(&f.rel);
                    let found = self.fake.plan_shown(ctx, path, &f.display, text, i.sel, 1);
                    let rows = found.await.map(|found| {
                        let pass = |f: Finding| Planned::plain(Finding { kind: "pass", ..f });
                        (self.then)(
                            &self.fake,
                            i.files,
                            f,
                            found.into_iter().map(pass).collect(),
                        )
                    });
                    files.insert(f.id, rows);
                }
                let orphans = self.orphans.clone();
                let notes = Vec::new();
                Some(PassOut {
                    files,
                    orphans,
                    notes,
                    context: Vec::new(),
                })
            })
        }
    }

    /// Each row as `(file, line, kind, status)`.
    fn row_states(report: &Report) -> Vec<(&str, usize, &str, Status)> {
        let rows = report.results.iter();
        rows.map(|r| (r.file.as_str(), r.line, r.kind, r.status))
            .collect()
    }

    /// D394: the pass's rows replace `plan_file`'s for the round's routes;
    /// its results for a file without a route of its plugin are discarded,
    /// and a plugin whose pass is `None` plans per file.
    #[tokio::test]
    async fn pass_rows_replace_per_file_rows() {
        let dir = scratch("replace", &[("a.yml", A), ("sub/b.yml", B)]);
        let (canned, fake, s) = (Canned::new(), FakeModel::default(), sel());
        let routes = [
            route(&canned, &s, dir.0.join("a.yml"), "a"),
            route(&fake, &s, dir.0.join("sub/b.yml"), "b"),
        ];
        let read = |_: &Path, t: Vec<ProjectFile>, _: u32| -> ReadOut {
            let m = t.iter().fold(MemFiles::new(), |m, f| {
                m.run(&f.rel, f.text.as_deref().unwrap())
            });
            Ok(Box::new(m))
        };
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, _) = traced();
        let report = run_project_in(&routes, &ctx, opts(true), &repo).await;
        let want = [
            ("a", 1, "pass", Status::Pinned),
            ("b", 2, "image", Status::Pinned),
        ];
        assert_eq!(row_states(&report), want);
        let per_file = per_file(&routes).await;
        assert_eq!(row_states(&per_file)[0], ("a", 1, "image", Status::Pinned));
    }

    /// The reader for a project of one file `a.yml` read from `dir`.
    fn one_file(t: Vec<ProjectFile>) -> ReadOut {
        let f = &t[0];
        Ok(Box::new(
            MemFiles::new().run(&f.rel, f.text.as_deref().unwrap()),
        ))
    }

    /// D291: an alias of a file is a second round; the pass of round 2
    /// plans on round 1's written bytes, so the pin it sees is `ok` and
    /// the file is pinned once.
    #[cfg(unix)]
    #[tokio::test]
    async fn alias_round_plans_on_written_bytes() {
        let dir = scratch("alias", &[("a.yml", A)]);
        std::os::unix::fs::symlink("a.yml", dir.0.join("link.yml")).unwrap();
        let (canned, s) = (Canned::new(), sel());
        let routes = [
            route(&canned, &s, dir.0.join("a.yml"), "a"),
            route(&canned, &s, dir.0.join("link.yml"), "link"),
        ];
        let read = |_: &Path, t: Vec<ProjectFile>, _: u32| one_file(t);
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, _) = traced();
        let report = run_project_in(&routes, &ctx, opts(false), &repo).await;
        let want = [
            ("a", 1, "pass", Status::Pinned),
            ("link", 1, "pass", Status::Ok),
        ];
        assert_eq!(row_states(&report), want);
        let pinned = format!("image: a:1@{}\n", pass::fake::fake_digest("a:1"));
        assert_eq!(
            std::fs::read_to_string(dir.0.join("a.yml")).unwrap(),
            pinned
        );
    }

    const A: &str = "image: a:1\n";
    const B: &str = "x:\n  image: b:2\n";
    /// A pin (line 1, token end at 10) and a group site `v1` (16..18).
    const C: &str = "image: a:1\nref: v1\n";

    fn keys() -> crate::report::VarKeys {
        crate::report::VarKeys {
            variable: Some("REF".into()),
            uses: vec![crate::report::UseAt {
                file: "a".into(),
                line: 2,
                external: false,
            }],
            resolved_anyway: Vec::new(),
            names: Vec::new(),
        }
    }

    /// `rows` (FakeModel's pin on line 1 of [`C`]) plus a group row on
    /// line 2 replacing `v1` with `v2`, with variable keys.
    fn with_group(mut rows: Vec<Planned>) -> Vec<Planned> {
        let group = Finding {
            line: 1,
            reference: "ref".into(),
            old: "v1".into(),
            new: Some("v2".into()),
            edits: vec![Splice::replace(16, 18, "v2")],
            ..rows[0].finding.clone()
        };
        let var = Some(keys());
        rows.push(Planned {
            finding: group,
            var,
            col: 5,
        });
        rows
    }

    /// The report of a written (not dry) run of `canned` over `a.yml` =
    /// `text`, and the file's bytes afterwards.
    async fn run_canned(test: &str, canned: &Canned, text: &str) -> (Report, String) {
        let dir = scratch(test, &[("a.yml", text)]);
        let s = sel();
        let routes = [route(canned, &s, dir.0.join("a.yml"), "a")];
        let read = |_: &Path, t: Vec<ProjectFile>, _: u32| one_file(t);
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, _) = traced();
        let report = run_project_in(&routes, &ctx, opts(false), &repo).await;
        (
            report,
            std::fs::read_to_string(dir.0.join("a.yml")).unwrap(),
        )
    }

    /// V §8: a row's variable keys come from `Planned.var`.
    #[tokio::test]
    async fn planned_var_reaches_row() {
        let canned = Canned {
            then: Box::new(|_, _, _, rows| with_group(rows)),
            ..Canned::new()
        };
        let (report, _) = run_canned("var", &canned, C).await;
        let vars: Vec<_> = report.results.iter().map(|r| r.var.clone()).collect();
        assert_eq!(vars, [None, Some(keys())]);
    }

    /// Rows of one line are ordered by `Planned.col`, stably.
    #[tokio::test]
    async fn pass_rows_ordered_by_col_within_line() {
        let canned = Canned {
            then: Box::new(|_, _, _, rows| {
                let at = |reference: &str, col| Planned {
                    finding: Finding {
                        reference: reference.into(),
                        edits: Vec::new(),
                        ..rows[0].finding.clone()
                    },
                    var: None,
                    col,
                };
                vec![at("b", 9), at("a", 2), at("c", 9)]
            }),
            ..Canned::new()
        };
        let (report, _) = run_canned("col", &canned, A).await;
        let refs: Vec<_> = report.results.iter().map(|r| &r.reference).collect();
        assert_eq!(refs, ["a", "b", "c"]);
    }

    /// D290: a group splice and a per-file pin in one file are one write
    /// holding both edits.
    #[tokio::test]
    async fn pass_file_written_once() {
        let canned = Canned {
            then: Box::new(|_, _, _, rows| with_group(rows)),
            ..Canned::new()
        };
        let (report, bytes) = run_canned("once", &canned, C).await;
        let d = pass::fake::fake_digest("a:1");
        assert_eq!(bytes, format!("image: a:1@{d}\nref: v2\n"));
        let want = [
            ("a", 1, "pass", Status::Pinned),
            ("a", 2, "pass", Status::Pinned),
        ];
        assert_eq!(row_states(&report), want);
    }

    /// VD61: the pass's orphans reach `Report.orphans`.
    #[tokio::test]
    async fn orphans_reach_report() {
        let canned = Canned {
            orphans: vec![("a".into(), 1)],
            ..Canned::new()
        };
        let (report, _) = run_canned("orphans", &canned, A).await;
        assert_eq!(report.orphans, [("a".to_string(), 1)]);
    }

    /// H4, Q2: the written file is the text the post-check saw. A group
    /// splice, a per-file pin with its trailing comment and a per-file
    /// comment insertion at the same offset; the stand-in post-check
    /// applies them with `apply_edits` and hands the result to
    /// FakeModel's `project()` (`seen`), as `post::check` does.
    #[tokio::test]
    async fn written_bytes_equal_post_checked_bytes() {
        let canned = Canned {
            then: Box::new(|fake, _, file, rows| {
                let mut rows = with_group(rows);
                let pin = &mut rows[0].finding;
                pin.edits.push(Splice::insert(10, "  # pin"));
                let note = Finding {
                    reference: "note".into(),
                    edits: vec![Splice::insert(10, "  # one")],
                    ..pin.clone()
                };
                rows.insert(1, Planned::plain(note));
                let found: Vec<Finding> = rows.iter().map(|p| p.finding.clone()).collect();
                let checked = apply_edits(file.text.as_deref().unwrap(), &found);
                let files = MemFiles::new().run(&file.rel, &checked);
                let _ = fake.project(&files, &ProjectEnv::default(), &sel());
                rows
            }),
            ..Canned::new()
        };
        let (_, bytes) = run_canned("checked", &canned, C).await;
        let seen = canned.fake.seen.lock().unwrap();
        assert_eq!(bytes, seen.last().unwrap()[&FileId(0)]);
        let d = pass::fake::fake_digest("a:1");
        assert_eq!(bytes, format!("image: a:1@{d}  # pin, one\nref: v2\n"));
    }

    /// Checkpoint 2b L5 (H4, Q2 through the real driver): FakeModel's own
    /// `plan_project` (`pass::plan`) writes a group splice with its comment
    /// and a per-file pin in one file; the written bytes are the text the
    /// post-check's `project()` saw. (The frozen fake writes no per-file
    /// comment; `written_bytes_equal_post_checked_bytes` covers that one.)
    #[tokio::test]
    async fn written_bytes_equal_checked_bytes_real_driver() {
        use pass::fake::{Model, fake_digest, pin_plan, var};
        const T: &str =
            "variables:\n  IMG: reg.example.com/app:1\nj:\n  image: $IMG\nk:\n  image: b:2\n";
        let (img, d, b) = (
            "reg.example.com/app:1",
            fake_digest("reg.example.com/app:1"),
            fake_digest("b:2"),
        );
        let after =
            format!("variables:\n  IMG: {img}@{d}  # 1\nj:\n  image: $IMG\nk:\n  image: b:2@{b}\n");
        let model = |text: &str, value: &str| {
            let files = MemFiles::new().run("a.yml", text);
            let mut m = Model::over(&files);
            let def_at = m.site("a.yml", value);
            let lit = m.lit(&def_at);
            let id = m.def("IMG", def_at, "global");
            let at = m.site("a.yml", "$IMG");
            m.use_ok("image", at, "j", vec![var(id, vec![lit])]);
            m.build()
        };
        let models = vec![model(T, img), model(&after, &format!("{img}@{d}"))];
        let plan = crate::origin::Plan {
            comment: Some("1".into()),
            ..pin_plan(img)
        };
        let fake = FakeModel::new(models).plan(0, plan);
        let dir = scratch("real", &[("a.yml", T)]);
        let s = sel();
        let routes = [route(&fake, &s, dir.0.join("a.yml"), "a")];
        let read = |_: &Path, t: Vec<ProjectFile>, _: u32| one_file(t);
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, _) = traced();
        let report = run_project_in(&routes, &ctx, opts(false), &repo).await;
        let bytes = std::fs::read_to_string(dir.0.join("a.yml")).unwrap();
        let states: Vec<Status> = report.results.iter().map(|r| r.status).collect();
        assert_eq!(states, [Status::Pinned, Status::Pinned], "{report:?}");
        assert_eq!(bytes, after);
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "the pass and the post-check");
        assert_eq!(bytes, seen.last().unwrap()[&FileId(0)]);
    }

    /// D393, T37 M2: one call per project; the table holds each file once
    /// (`id` = table index, `rel` under the root, the first route's display,
    /// `in_run`, the text as read), `first_free` = its length.
    #[tokio::test]
    async fn reader_gets_table_ids_and_first_free() {
        let dir = scratch("table", &[("a.yml", A), ("sub/b.yml", B)]);
        let (fake, s) = (FakeModel::default(), sel());
        let routes = [
            route(&fake, &s, dir.0.join("a.yml"), "A"),
            route(&fake, &s, dir.0.join("sub/b.yml"), "B"),
            route(&fake, &s, dir.0.join("a.yml"), "A again"),
        ];
        let calls = Calls::default();
        let read = recording(&calls);
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, _) = traced();
        run_project_in(&routes, &ctx, opts(true), &repo).await;
        let file = |id, rel: &str, display: &str, text: &str| ProjectFile {
            id: FileId(id),
            rel: rel.to_string(),
            display: display.to_string(),
            in_run: true,
            text: Ok(Arc::from(text)),
            external: None,
        };
        let table = vec![file(0, "a.yml", "A", A), file(1, "sub/b.yml", "B", B)];
        assert_eq!(*calls.borrow(), [(dir.0.clone(), table, 2)]);
    }

    /// Guard: `run_project` has no repository; a reader is never asked.
    #[tokio::test]
    async fn reader_never_called_without_repo() {
        let dir = scratch("norepo", &[("a.yml", A)]);
        let (fake, s) = (FakeModel::default(), sel());
        let routes = [route(&fake, &s, dir.0.join("a.yml"), "a.yml")];
        let calls = Calls::default();
        let _read = recording(&calls);
        let (ctx, _) = traced();
        let report = run_project(&routes, &ctx, opts(true)).await;
        assert!(calls.borrow().is_empty());
        assert_eq!(report.results.len(), 1);
    }

    /// The rows of `run_project` over `routes` (dry run: nothing written).
    async fn per_file(routes: &[Route<'_>]) -> Report {
        let (ctx, _) = traced();
        run_project(routes, &ctx, opts(true)).await
    }

    /// A route outside the root: no pass for the project (debug line), the
    /// rows are `run_project`'s.
    #[tokio::test]
    async fn path_outside_root_falls_back_per_file() {
        let dir = scratch("outside", &[("a.yml", A), ("sub/b.yml", B)]);
        let (fake, s) = (FakeModel::default(), sel());
        let routes = [
            route(&fake, &s, dir.0.join("sub/b.yml"), "b"),
            route(&fake, &s, dir.0.join("a.yml"), "a"),
        ];
        let calls = Calls::default();
        let read = recording(&calls);
        let root = dir.0.join("sub");
        let repo = Repo {
            root: &root,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, lines) = traced();
        let report = run_project_in(&routes, &ctx, opts(true), &repo).await;
        assert!(calls.borrow().is_empty());
        assert_eq!(report, per_file(&routes).await);
        let want = "pass: a file is outside the project root; per file";
        assert_eq!(*lines.lock().unwrap(), [want]);
    }

    /// L8: the reader fails → per file, with the debug line.
    #[tokio::test]
    async fn reader_error_falls_back_per_file() {
        let dir = scratch("readerr", &[("a.yml", A), ("sub/b.yml", B)]);
        let (fake, s) = (FakeModel::default(), sel());
        let routes = [
            route(&fake, &s, dir.0.join("a.yml"), "a"),
            route(&fake, &s, dir.0.join("sub/b.yml"), "b"),
        ];
        let calls = Calls::default();
        let read = |root: &Path, table: Vec<ProjectFile>, first: u32| -> ReadOut {
            calls.borrow_mut().push((root.to_path_buf(), table, first));
            Err(io::Error::other("boom"))
        };
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: ProjectEnv::default(),
        };
        let (ctx, lines) = traced();
        let report = run_project_in(&routes, &ctx, opts(true), &repo).await;
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(report, per_file(&routes).await);
        let want = "pass: project files not readable: boom";
        assert_eq!(*lines.lock().unwrap(), [want]);
    }
}

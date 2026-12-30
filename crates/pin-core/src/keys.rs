//! The settings registry (K, D100): every key's name, env var, flags, kind,
//! default, layers, security class and merge rule. Data only: pin-core
//! never reads the process environment; the front-end derives its env
//! parser, `--help`, `config show`, the JSON Schema and the README tables
//! from these rows.

/// The default `concurrency` (plugins and lookups in parallel).
pub const DEFAULT_CONCURRENCY: u64 = 4;
/// The largest `concurrency`.
pub const MAX_CONCURRENCY: u64 = 256;
/// The default `limits.tag-list-pages`.
pub const DEFAULT_TAG_LIST_PAGES: u32 = 1000;
/// The largest `limits.tag-list-pages`.
pub const MAX_TAG_LIST_PAGES: u32 = 100_000;
/// The default `limits.tag-list-mib`.
pub const DEFAULT_TAG_LIST_MIB: u32 = 64;
/// The default `limits.response-mib`.
pub const DEFAULT_RESPONSE_MIB: u32 = 32;
/// The largest `limits.tag-list-mib` and `limits.response-mib`.
pub const MAX_LIMIT_MIB: u32 = 4096;
/// The default `limits.project-units` (D387): the work units of one
/// project model. What they bound of the heap is in `budget.rs` of
/// pin-gitlab-ci: 500 MB for two models in general, at worst about 0.8 GB for one.
pub const DEFAULT_PROJECT_UNITS: usize = 19_500_000;
/// The smallest `limits.project-units` (§L L2).
pub const MIN_PROJECT_UNITS: usize = 100_000;
/// The largest `limits.project-units` (§L L2: an operator opts in knowingly;
/// about 20 B of heap a unit, at worst about 40 B measured).
pub const MAX_PROJECT_UNITS: usize = 100_000_000;
/// The primary GitLab host when nothing names one.
pub const DEFAULT_GITLAB_HOST: &str = "gitlab.com";
/// PD44: in CI the default global config file is not read; only a file
/// named with `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG` is.
pub const GLOBAL_CONFIG_IN_CI: bool = false;
/// The default `limits.http-timeout-secs` (per request).
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 30;
/// The default `limits.helper-timeout-secs` (per credential-helper call).
pub const DEFAULT_HELPER_TIMEOUT_SECS: u64 = 30;
/// The default `limits.retry-attempts` (the first attempt included).
pub const DEFAULT_RETRY_ATTEMPTS: u32 = 4;
/// The default `limits.retry-base-ms` (backoff of the first retry).
pub const DEFAULT_RETRY_BASE_MS: u64 = 1_000;
/// The default `limits.retry-cap-ms` (backoff cap).
pub const DEFAULT_RETRY_CAP_MS: u64 = 8_000;
/// The default `limits.retry-budget-secs` (total wait per request).
pub const DEFAULT_RETRY_BUDGET_SECS: u64 = 60;
/// The default `limits.retry-after-max-secs` (longest `Retry-After` honoured).
pub const DEFAULT_RETRY_AFTER_MAX_SECS: u64 = 30;

/// A key's value kind (with its bounds or allowed values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    /// An integer from `min` to `max` (inclusive).
    Int {
        min: u64,
        max: u64,
    },
    /// One of these exact lowercase strings.
    Enum(&'static [&'static str]),
    /// A host `name[:port]`.
    Host,
    /// A registry host `host[:port]`, an IPv6 literal allowed (D212).
    RegistryHost,
    /// A list of hosts.
    Hosts,
    /// The global `repo-remote-reads` entries: an array of tables
    /// `{root, origin?, reads?, hosts?}` (P §9.10, D271, D272).
    Entries,
    /// The name of an environment variable (never its value).
    EnvName,
    /// An absolute path.
    AbsPath,
    /// A path.
    Path,
    /// A repository URL.
    Url,
    /// A list of glob patterns.
    Globs,
    /// A list of strings.
    Strings,
    /// A regular expression matched whole against a name (`^(?:…)$`).
    Regex,
    /// The ordered `moved-tags.rules` list.
    Rules,
    /// A list of plugin ids.
    Ids,
    /// This constant integer.
    Const(u64),
}

/// The layers that may set a key (a bit set).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers(u8);

impl Layers {
    pub const NONE: Self = Self(0);
    pub const GLOBAL: Self = Self(1);
    pub const REPO: Self = Self(2);
    pub const ENV: Self = Self(4);
    pub const CLI: Self = Self(8);
    /// A group `.pin-toolkit.toml` in a trusted folder above a repository
    /// (P §6.1).
    pub const GROUP: Self = Self(16);

    /// Both sets.
    pub const fn or(self, o: Self) -> Self {
        Self(self.0 | o.0)
    }

    /// Every layer of `o` is in `self`.
    pub const fn has(self, o: Self) -> bool {
        self.0 & o.0 == o.0
    }
}

/// The security class: `-` none · R resource cap · C credential binding ·
/// T trust · L leak-capable · P supply-chain guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    None,
    Resource,
    Credential,
    Trust,
    Leak,
    Guard,
}

/// How the layers combine (later layer = higher precedence).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// The last layer that sets it wins.
    Last,
    /// The last layer that sets it replaces the whole value.
    Replace,
    /// Lists concatenate.
    Concat,
    /// Lists concatenate, duplicates dropped.
    ConcatDedup,
    /// The nearest file layer that sets the list replaces it (`[]`
    /// clears); env and command line add (P §6.2).
    Nearest,
    /// As `Nearest`; env and command line add without duplicates.
    NearestDedup,
    /// Not merged (one source only).
    Never,
}

/// A key's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dflt {
    Bool(bool),
    Int(u64),
    Str(&'static str),
    /// An empty list or table.
    Empty,
    /// No value.
    Unset,
    /// Described in words (depends on the plugin or the environment).
    Doc(&'static str),
}

/// How `config show` prints a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// `key = value`.
    Value,
    /// `# key = value` (meta, not settable in a file).
    Comment,
    /// Not shown.
    Hidden,
}

/// One registry row.
#[derive(Debug)]
pub struct Key {
    /// The dotted kebab-case name (`<host>`, `<id>`, `<kind>`, `<name>` are
    /// templates).
    pub name: &'static str,
    pub env: Option<&'static str>,
    /// `--x` (and `--no-x` for a bool pair).
    pub flags: &'static [&'static str],
    pub kind: Kind,
    pub default: Dflt,
    pub layers: Layers,
    pub class: Class,
    /// A supply-chain guard key: an env or CLI value weaker than the
    /// defaults and files give is named on stderr (D128). Every class-P
    /// key, and `pin.release-age-releases` (class L: `false` drops the
    /// release dates; K final review L3).
    pub guard: bool,
    pub merge: Merge,
    pub show: Show,
    /// One line for `--help`, the schema and the README.
    pub doc: &'static str,
}

/// The `name` of every registry row, for the texts that name a key.
pub mod name {
    pub const JSON: &str = "json";
    pub const CONCURRENCY: &str = "concurrency";
    pub const GITLAB_HOST: &str = "gitlab-host";
    pub const WALK_GITIGNORE: &str = "walk.gitignore";
    pub const STRICT_RESOLUTION: &str = "strict-resolution";
    pub const LIMITS_TAG_LIST_PAGES: &str = "limits.tag-list-pages";
    pub const LIMITS_TAG_LIST_MIB: &str = "limits.tag-list-mib";
    pub const LIMITS_RESPONSE_MIB: &str = "limits.response-mib";
    pub const LIMITS_PROJECT_UNITS: &str = "limits.project-units";
    pub const LIMITS_HTTP_TIMEOUT_SECS: &str = "limits.http-timeout-secs";
    pub const LIMITS_HELPER_TIMEOUT_SECS: &str = "limits.helper-timeout-secs";
    pub const LIMITS_RETRY_ATTEMPTS: &str = "limits.retry-attempts";
    pub const LIMITS_RETRY_BASE_MS: &str = "limits.retry-base-ms";
    pub const LIMITS_RETRY_CAP_MS: &str = "limits.retry-cap-ms";
    pub const LIMITS_RETRY_BUDGET_SECS: &str = "limits.retry-budget-secs";
    pub const LIMITS_RETRY_AFTER_MAX_SECS: &str = "limits.retry-after-max-secs";
    pub const HOSTS_KIND: &str = "hosts.<host>.kind";
    pub const HOSTS_TOKEN_ENV: &str = "hosts.<host>.token-env";
    pub const HOSTS_USERNAME_ENV: &str = "hosts.<host>.username-env";
    pub const HOSTS_PASSWORD_ENV: &str = "hosts.<host>.password-env";
    pub const HOSTS_CA_FILE: &str = "hosts.<host>.ca-file";
    pub const HOSTS_REGISTRY: &str = "hosts.<host>.registry";
    pub const HOSTS_REMOTE_READS: &str = "hosts.<host>.remote-reads";
    pub const HOSTS_REMOTE_READ_PATHS: &str = "hosts.<host>.remote-read-paths";
    pub const TRUSTED_GROUPS: &str = "trusted-groups";
    pub const GROUP_CONFIG_IN_CI: &str = "group-config-in-ci";
    pub const TRUSTED_REGISTRIES: &str = "trusted-registries";
    pub const TRUST_GITLAB_REGISTRY: &str = "trust-gitlab-registry";
    pub const OWN_PATH_API: &str = "own-path-api";
    /// The remote-read switch `api-includes` (its key: `plugins.gitlab-ci.api-includes`).
    pub const API_INCLUDES: &str = "api-includes";
    pub const GITLAB_CI_API_INCLUDES: &str = "plugins.gitlab-ci.api-includes";
    /// The remote-read switch `api-sources` (its key: `plugins.gitlab-ci.api-sources`; D481).
    pub const API_SOURCES: &str = "api-sources";
    pub const GITLAB_CI_API_SOURCES: &str = "plugins.gitlab-ci.api-sources";
    /// The remote-read switch `check-upstream` (its key: `plugins.gitlab-ci.check-upstream`; D680).
    pub const CHECK_UPSTREAM: &str = "check-upstream";
    pub const GITLAB_CI_CHECK_UPSTREAM: &str = "plugins.gitlab-ci.check-upstream";
    /// One `[plugins.gitlab-ci.sources]` entry (D479).
    pub const GITLAB_CI_SOURCES: &str = "plugins.gitlab-ci.sources.<project>";
    pub const SEND_FOLLOWED_TEXT: &str = "send-followed-text";
    pub const REPO_REMOTE_READS_MODE: &str = "repo-remote-reads.mode";
    pub const REPO_REMOTE_READS_ALLOW: &str = "repo-remote-reads.allow";
    pub const REPO_REMOTE_READS_DENY: &str = "repo-remote-reads.deny";
    pub const STATE_REMOTE_READS_FILE: &str = "state.remote-reads-file";
    pub const PIN_STYLE: &str = "pin.style";
    pub const PIN_UPDATE: &str = "pin.update";
    pub const PIN_UPDATE_MAJOR: &str = "pin.update-major";
    pub const PIN_MIN_AGE_DAYS: &str = "pin.min-age-days";
    pub const PIN_RELEASE_AGE_UNKNOWN: &str = "pin.release-age-unknown";
    pub const PIN_RELEASE_AGE_RELEASES: &str = "pin.release-age-releases";
    pub const PIN_RELEASE_AGE_UNDATED: &str = "pin.release-age-undated";
    pub const PIN_OWN: &str = "pin.own";
    pub const PIN_RULES: &str = "pin.rules";
    pub const PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS: &str =
        "pin.resolve-anyway.different-artifacts";
    pub const PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS_MATCH: &str =
        "pin.resolve-anyway.different-artifacts-match";
    pub const PIN_RESOLVE_ANYWAY_OTHER_READERS: &str = "pin.resolve-anyway.other-readers";
    pub const PIN_RESOLVE_ANYWAY_OTHER_READERS_MATCH: &str =
        "pin.resolve-anyway.other-readers-match";
    pub const PIN_RESOLVE_ANYWAY_OUTSIDE_RUN: &str = "pin.resolve-anyway.outside-run";
    pub const PIN_RESOLVE_ANYWAY_OUTSIDE_RUN_MATCH: &str = "pin.resolve-anyway.outside-run-match";
    pub const PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION: &str =
        "pin.resolve-anyway.followed-definition";
    pub const PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION_MATCH: &str =
        "pin.resolve-anyway.followed-definition-match";
    pub const PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE: &str = "pin.resolve-anyway.unseen-include";
    pub const PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE_MATCH: &str =
        "pin.resolve-anyway.unseen-include-match";
    /// The table (a prefix, no trailing dot; plan-review N1).
    pub const MOVED_TAGS: &str = "moved-tags";
    pub const MOVED_TAGS_GIT_EXACT: &str = "moved-tags.git-exact";
    pub const MOVED_TAGS_IMAGE_EXACT: &str = "moved-tags.image-exact";
    pub const MOVED_TAGS_FLOATING: &str = "moved-tags.floating";
    pub const MOVED_TAGS_RULES: &str = "moved-tags.rules";
    pub const PLUGINS_RUN: &str = "plugins.<id>.run";
    pub const PLUGINS_FILES: &str = "plugins.<id>.files";
    pub const PLUGINS_FOLLOW: &str = "plugins.<id>.follow";
    pub const PLUGINS_IGNORE: &str = "plugins.<id>.ignore";
    pub const GITLAB_CI_GITLAB_HOSTS: &str = "plugins.gitlab-ci.gitlab-hosts";
    pub const GITLAB_CI_IMAGE_PATHS: &str = "plugins.gitlab-ci.image-paths";
    pub const GITLAB_CI_STRICT_RESOLUTION: &str = "plugins.gitlab-ci.strict-resolution";
    pub const HELM_ALIASES: &str = "plugins.helm.aliases.<name>";
    pub const HELM_VALUES_TAG_DIGEST: &str = "plugins.helm.values.tag-digest";
    pub const VERSION: &str = "version";
    pub const MOVED_TAGS_ACCEPT: &str = "moved-tags.accept";
    pub const VERBOSITY: &str = "verbosity";
    pub const SUMMARY: &str = "summary";
    pub const DEBUG: &str = "debug";
    pub const VARIABLES: &str = "variables";
    pub const CONFIG_REPO_FILE: &str = "config.repo-file";
    pub const CONFIG_GLOBAL_FILE: &str = "config.global-file";
    pub const CONFIG_GROUP_FILES: &str = "config.group-files";
    pub const REMOTE_READ_HOSTS: &str = "remote-read-hosts";
    pub const NO_CONFIG: &str = "no-config";
    pub const ONLY: &str = "only";
    pub const SKIP: &str = "skip";
    pub const DRY_RUN: &str = "dry-run";
    pub const CHECK: &str = "check";
    pub const REPO_ROOT: &str = "repo-root";
}

/// Tables whose env names keep the table name before the leaf (D103):
/// `moved-tags.git-exact` → `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`.
pub const PREFIXED_TABLES: &[&str] = &["moved-tags"];

/// Keys whose first flag is not `--{leaf}` (§D.2).
pub const FLAG_EXCEPTIONS: &[&str] = &[
    name::MOVED_TAGS_ACCEPT,
    name::REPO_REMOTE_READS_MODE,
    name::VERBOSITY,
    name::CONFIG_REPO_FILE,
    name::CONFIG_GLOBAL_FILE,
    name::GITLAB_CI_IMAGE_PATHS,
    name::PIN_RULES,
    name::TRUSTED_REGISTRIES,
];

/// Keys whose env name is not built from the leaf (§D.2).
pub const ENV_EXCEPTIONS: &[(&str, &str)] = &[
    (name::CONFIG_REPO_FILE, "PIN_TOOLKIT_CONFIG"),
    (name::CONFIG_GLOBAL_FILE, "PIN_TOOLKIT_GLOBAL_CONFIG"),
    (
        name::REPO_REMOTE_READS_MODE,
        "PIN_TOOLKIT_REPO_REMOTE_READS",
    ),
];

impl Key {
    /// A row with class none, merge `Last`, shown as a value, no env, no
    /// flags; the builders below set the rest.
    const fn new(
        name: &'static str,
        kind: Kind,
        default: Dflt,
        layers: Layers,
        doc: &'static str,
    ) -> Self {
        Self {
            name,
            env: None,
            flags: &[],
            kind,
            default,
            layers,
            class: Class::None,
            guard: false,
            merge: Merge::Last,
            show: Show::Value,
            doc,
        }
    }
    const fn env(mut self, env: &'static str) -> Self {
        self.env = Some(env);
        self
    }
    const fn flags(mut self, flags: &'static [&'static str]) -> Self {
        self.flags = flags;
        self
    }
    /// Also marks a class-P key as a [`Key::guard`].
    const fn class(mut self, class: Class) -> Self {
        self.class = class;
        self.guard = self.guard || matches!(class, Class::Guard);
        self
    }
    /// A guard key outside class P (see [`Key::guard`]).
    const fn guard(mut self) -> Self {
        self.guard = true;
        self
    }
    const fn merge(mut self, merge: Merge) -> Self {
        self.merge = merge;
        self
    }
    const fn show(mut self, show: Show) -> Self {
        self.show = show;
        self
    }
}

const G: Layers = Layers::GLOBAL;
/// A `.pin-toolkit.toml`: repository and group files (P §11.6, D514).
const R: Layers = Layers::REPO.or(Layers::GROUP);
/// A group file only: the trust keys a repository file may not set.
const F: Layers = Layers::GROUP;
const E: Layers = Layers::ENV;
const C: Layers = Layers::CLI;
const GEC: Layers = G.or(E).or(C);
const GE: Layers = G.or(E);
const REC: Layers = R.or(E).or(C);
const GREC: Layers = G.or(R).or(E).or(C);
const RE: Layers = R.or(E);
const RC: Layers = R.or(C);

const fn int(min: u64, max: u64) -> Kind {
    Kind::Int { min, max }
}

const ACTIONS: &[&str] = &["block", "warn", "quiet"];
const fn moved(
    name: &'static str,
    env: &'static str,
    dflt: &'static str,
    doc: &'static str,
) -> Key {
    Key::new(name, Kind::Enum(ACTIONS), Dflt::Str(dflt), RE, doc)
        .env(env)
        .class(Class::Guard)
}

const fn limit(
    name: &'static str,
    env: &'static str,
    kind: Kind,
    dflt: u64,
    doc: &'static str,
) -> Key {
    Key::new(name, kind, Dflt::Int(dflt), GE, doc)
        .env(env)
        .class(Class::Resource)
}

/// Every key, in `--help`/`config show`/README order.
pub static KEYS: &[Key] = &[
    Key::new(
        name::JSON,
        Kind::Bool,
        Dflt::Bool(false),
        GEC,
        "Print the report as JSON",
    )
    .env("PIN_TOOLKIT_JSON")
    .flags(&["--json", "--no-json"]),
    Key::new(
        name::CONCURRENCY,
        int(1, MAX_CONCURRENCY),
        Dflt::Int(DEFAULT_CONCURRENCY),
        GEC,
        "Max resolutions in flight per plugin pass",
    )
    .env("PIN_TOOLKIT_CONCURRENCY")
    .flags(&["--concurrency"])
    .class(Class::Resource),
    Key::new(
        name::GITLAB_HOST,
        Kind::Host,
        Dflt::Str(DEFAULT_GITLAB_HOST),
        GEC,
        "Primary GitLab host (else the GITLAB_URI host, else CI_SERVER_HOST)",
    )
    .env("PIN_TOOLKIT_GITLAB_HOST")
    .flags(&["--gitlab-host"])
    .class(Class::Credential),
    Key::new(
        name::WALK_GITIGNORE,
        Kind::Bool,
        Dflt::Bool(true),
        G.or(REC),
        "Skip git-ignored files when walking directories",
    )
    .env("PIN_TOOLKIT_GITIGNORE")
    .flags(&["--gitignore", "--no-gitignore"]),
    // D349, D388: read by the variable pass (V1d-2b); lenient is weaker.
    Key::new(
        name::STRICT_RESOLUTION,
        Kind::Bool,
        Dflt::Bool(true),
        GREC,
        "Strict model resolution (e.g. no-match include globs)",
    )
    .env("PIN_TOOLKIT_STRICT_RESOLUTION")
    .flags(&["--strict-resolution", "--no-strict-resolution"])
    .class(Class::Guard),
    Key::new(
        name::LIMITS_TAG_LIST_PAGES,
        int(1, MAX_TAG_LIST_PAGES as u64),
        Dflt::Int(DEFAULT_TAG_LIST_PAGES as u64),
        GEC,
        "Max pages per tag list",
    )
    .env("PIN_TOOLKIT_TAG_LIST_PAGES")
    .flags(&["--tag-list-pages"])
    .class(Class::Resource),
    Key::new(
        name::LIMITS_TAG_LIST_MIB,
        int(1, MAX_LIMIT_MIB as u64),
        Dflt::Int(DEFAULT_TAG_LIST_MIB as u64),
        GEC,
        "Max MiB of all pages of one tag list",
    )
    .env("PIN_TOOLKIT_TAG_LIST_MIB")
    .flags(&["--tag-list-mib"])
    .class(Class::Resource),
    Key::new(
        name::LIMITS_RESPONSE_MIB,
        int(1, MAX_LIMIT_MIB as u64),
        Dflt::Int(DEFAULT_RESPONSE_MIB as u64),
        GEC,
        "Max MiB per response body",
    )
    .env("PIN_TOOLKIT_RESPONSE_MIB")
    .flags(&["--response-mib"])
    .class(Class::Resource),
    Key::new(
        name::LIMITS_PROJECT_UNITS,
        int(MIN_PROJECT_UNITS as u64, MAX_PROJECT_UNITS as u64),
        Dflt::Int(DEFAULT_PROJECT_UNITS as u64),
        GEC,
        "Max work units of one project model",
    )
    .env("PIN_TOOLKIT_PROJECT_UNITS")
    .flags(&["--project-units"])
    .class(Class::Resource),
    limit(
        name::LIMITS_HTTP_TIMEOUT_SECS,
        "PIN_TOOLKIT_HTTP_TIMEOUT_SECS",
        int(1, 3600),
        DEFAULT_HTTP_TIMEOUT_SECS,
        "Seconds per HTTP request",
    ),
    limit(
        name::LIMITS_HELPER_TIMEOUT_SECS,
        "PIN_TOOLKIT_HELPER_TIMEOUT_SECS",
        int(1, 600),
        DEFAULT_HELPER_TIMEOUT_SECS,
        "Seconds per docker credential-helper call",
    ),
    limit(
        name::LIMITS_RETRY_ATTEMPTS,
        "PIN_TOOLKIT_RETRY_ATTEMPTS",
        int(1, 10),
        DEFAULT_RETRY_ATTEMPTS as u64,
        "Attempts per request on 429/503, the first included",
    ),
    limit(
        name::LIMITS_RETRY_BASE_MS,
        "PIN_TOOLKIT_RETRY_BASE_MS",
        int(1, 60_000),
        DEFAULT_RETRY_BASE_MS,
        "Backoff of the first retry in ms (before jitter)",
    ),
    limit(
        name::LIMITS_RETRY_CAP_MS,
        "PIN_TOOLKIT_RETRY_CAP_MS",
        int(1, 600_000),
        DEFAULT_RETRY_CAP_MS,
        "Longest backoff in ms",
    ),
    limit(
        name::LIMITS_RETRY_BUDGET_SECS,
        "PIN_TOOLKIT_RETRY_BUDGET_SECS",
        int(0, 3600),
        DEFAULT_RETRY_BUDGET_SECS,
        "Total retry wait per request in seconds",
    ),
    limit(
        name::LIMITS_RETRY_AFTER_MAX_SECS,
        "PIN_TOOLKIT_RETRY_AFTER_MAX_SECS",
        int(0, 3600),
        DEFAULT_RETRY_AFTER_MAX_SECS,
        "Longest Retry-After honoured in seconds (longer gives up)",
    ),
    Key::new(
        name::HOSTS_KIND,
        Kind::Enum(&["gitlab", "helm-repo", "oci"]),
        Dflt::Unset,
        G,
        "What the host serves",
    )
    .class(Class::Credential)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_TOKEN_ENV,
        Kind::EnvName,
        Dflt::Unset,
        G,
        "Env variable holding the GitLab token for this host (kind gitlab; optional: none sends no token)",
    )
    .class(Class::Credential)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_USERNAME_ENV,
        Kind::EnvName,
        Dflt::Unset,
        G,
        "Env variable holding the username for this host (kind helm-repo)",
    )
    .class(Class::Credential)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_PASSWORD_ENV,
        Kind::EnvName,
        Dflt::Unset,
        G,
        "Env variable holding the password for this host (kind helm-repo)",
    )
    .class(Class::Credential)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_CA_FILE,
        Kind::AbsPath,
        Dflt::Unset,
        G,
        "Absolute path of a PEM CA bundle trusted for this host",
    )
    .class(Class::Trust)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_REGISTRY,
        Kind::RegistryHost,
        Dflt::Unset,
        G,
        "The container registry host[:port] of this GitLab host (kind gitlab): a local run's own registry path is it plus the project path (never a public registry)",
    )
    .class(Class::Trust)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_REMOTE_READS,
        Kind::Bool,
        Dflt::Doc("primary: true; others and shared SaaS: false"),
        G,
        "This GitLab host may receive remote reads (kind gitlab); without it only the primary may, unless it is a shared SaaS host (gitlab.com)",
    )
    .class(Class::Leak)
    .merge(Merge::Replace),
    Key::new(
        name::HOSTS_REMOTE_READ_PATHS,
        Kind::Strings,
        Dflt::Unset,
        G,
        "Project-path prefixes this GitLab host's remote reads are narrowed to (kind gitlab, whole segments); set, they imply remote-reads = true",
    )
    .class(Class::Leak)
    .merge(Merge::Replace),
    // P §6.1, D519: global only; the folders whose group files apply and
    // whose child checkouts serve includes (VD46).
    Key::new(
        name::TRUSTED_GROUPS,
        Kind::Strings,
        Dflt::Empty,
        G,
        "Folders below $HOME (`~/x` or absolute) whose .pin-toolkit.toml files outside a repository configure the repositories below them and whose child checkouts serve includes, whoever owns them (see README \"Group config\")",
    )
    .class(Class::Trust)
    .merge(Merge::Replace),
    // PD44, D522: group files are ignored in CI unless switched on.
    Key::new(
        name::GROUP_CONFIG_IN_CI,
        Kind::Bool,
        Dflt::Bool(false),
        GEC,
        "Apply group configs in CI too (needs --global-config); any .pin-toolkit.toml in a trusted folder above the checkout then configures CI runs (see README \"Group config\")",
    )
    .env("PIN_TOOLKIT_GROUP_CONFIG_IN_CI")
    .flags(&["--group-config-in-ci", "--no-group-config-in-ci"])
    .class(Class::Trust),
    Key::new(
        name::TRUSTED_REGISTRIES,
        Kind::Strings,
        Dflt::Empty,
        GEC.or(F),
        "Registry prefixes host[:port][/path] that are ours: they may receive text from followed files and count as own",
    )
    .env("PIN_TOOLKIT_TRUSTED_REGISTRIES")
    .flags(&["--trusted-registry"])
    .class(Class::Trust)
    .merge(Merge::Nearest),
    Key::new(
        name::TRUST_GITLAB_REGISTRY,
        Kind::Bool,
        Dflt::Bool(false),
        GE.or(F),
        "Trust the whole container registry of a self-managed GitLab host (never gitlab.com)",
    )
    .env("PIN_TOOLKIT_TRUST_GITLAB_REGISTRY")
    .class(Class::Trust),
    // The doc is the flags' help; it names README "Remote reads" (P §9.9).
    Key::new(
        name::OWN_PATH_API,
        Kind::Bool,
        Dflt::Bool(false),
        GREC,
        "Ask the GitLab projects API for this project's own registry path when no offline step finds it (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_OWN_PATH_API")
    .flags(&["--own-path-api", "--no-own-path-api"])
    .class(Class::Leak),
    // P §9.9, §11.6: the Files API switch of `follow` (every file layer).
    Key::new(
        name::GITLAB_CI_API_INCLUDES,
        Kind::Bool,
        Dflt::Bool(false),
        GREC,
        "Read included files of other projects and the includes inside them through the GitLab Files API (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_API_INCLUDES")
    .flags(&["--api-includes", "--no-api-includes"])
    .class(Class::Leak),
    // P §9.9, §11.6 (D481): the switch of `[plugins.gitlab-ci.sources]` URL entries.
    Key::new(
        name::GITLAB_CI_API_SOURCES,
        Kind::Bool,
        Dflt::Bool(false),
        GREC,
        "Read included files through the URL entries of [plugins.gitlab-ci.sources] (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_API_SOURCES")
    .flags(&["--api-sources", "--no-api-sources"])
    .class(Class::Leak),
    // P §9.8, §11.6 (D680): GitLab is asked before a local copy at a branch.
    Key::new(
        name::GITLAB_CI_CHECK_UPSTREAM,
        Kind::Bool,
        Dflt::Bool(false),
        GREC,
        "Ask GitLab first for included files at a branch that a local copy has (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_CHECK_UPSTREAM")
    .flags(&["--check-upstream", "--no-check-upstream"])
    .class(Class::Leak),
    // D479, D480, VD74: per project key; a repository file names URLs only (S27).
    Key::new(
        name::GITLAB_CI_SOURCES,
        Kind::Url,
        Dflt::Unset,
        G.or(R),
        "URL of a project's GitLab source, or a local path (global config only)",
    )
    .class(Class::Leak)
    .merge(Merge::Replace),
    // P §11.5, §11.6: global only; the one text that may reach a registry
    // from a followed file.
    Key::new(
        name::SEND_FOLLOWED_TEXT,
        Kind::Bool,
        Dflt::Bool(false),
        GEC,
        "Look up uses whose text comes from followed files even when the registry is not trusted (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_SEND_FOLLOWED_TEXT")
    .flags(&["--send-followed-text", "--no-send-followed-text"])
    .class(Class::Leak),
    // P §9.10: the mode of a repository's own remote-read switches (D250).
    // The doc names README "Remote reads" (P §12.1).
    Key::new(
        name::REPO_REMOTE_READS_MODE,
        Kind::Enum(crate::policy::remote_gate::GateMode::NAMES),
        Dflt::Str("allow"),
        GEC,
        "What a repository's own config may switch on (remote reads): allow (default), ask, ask-once or deny; see README \"Remote reads\"",
    )
    .env("PIN_TOOLKIT_REPO_REMOTE_READS")
    .flags(&["--repo-remote-reads"])
    .class(Class::Trust),
    // P §9.10, D260: declarative per-repository decisions (global file only;
    // the layer is `G`, so the repository file refuses them). An omitted
    // `origin` stays unset (D272).
    Key::new(
        name::REPO_REMOTE_READS_ALLOW,
        Kind::Entries,
        Dflt::Empty,
        G,
        "Repositories whose own remote-read switches are allowed without a prompt: an entry names the root and may name origin, reads and hosts (see README \"Remote reads\")",
    )
    .class(Class::Trust)
    .merge(Merge::Never),
    Key::new(
        name::REPO_REMOTE_READS_DENY,
        Kind::Entries,
        Dflt::Empty,
        G,
        "Repositories whose own remote-read switches are refused: an entry names the root and may name origin, reads and hosts; it wins over allow (see README \"Remote reads\")",
    )
    .class(Class::Trust)
    .merge(Merge::Never),
    // P §6.6, §9.10: the file of remembered answers (never read in CI, PD57).
    // Shown only; the state file is not a configuration layer.
    Key::new(
        name::STATE_REMOTE_READS_FILE,
        Kind::Path,
        Dflt::Doc("$XDG_STATE_HOME/pin-toolkit/remote-reads.toml"),
        Layers::NONE,
        "File of remembered remote-read answers (shown only; never read in CI)",
    )
    .class(Class::Trust)
    .merge(Merge::Never)
    .show(Show::Comment),
    Key::new(
        name::PIN_STYLE,
        Kind::Enum(&["digest", "off"]),
        Dflt::Str("digest"),
        RC,
        "digest pins every reference; off leaves it alone",
    ),
    Key::new(
        name::PIN_UPDATE,
        Kind::Bool,
        Dflt::Bool(false),
        REC,
        "Bump versioned references to the latest compatible stable tag",
    )
    .env("PIN_TOOLKIT_UPDATE")
    .flags(&["--update", "--no-update"]),
    Key::new(
        name::PIN_UPDATE_MAJOR,
        Kind::Bool,
        Dflt::Bool(false),
        REC,
        "With pin.update, also allow a higher major version",
    )
    .env("PIN_TOOLKIT_UPDATE_MAJOR")
    .flags(&["--update-major", "--no-update-major"]),
    Key::new(
        name::PIN_MIN_AGE_DAYS,
        int(0, u32::MAX as u64),
        Dflt::Int(0),
        REC,
        "With pin.update, skip candidates younger than N days (0 = off)",
    )
    .env("PIN_TOOLKIT_MIN_AGE_DAYS")
    .flags(&["--min-age-days"])
    .class(Class::Guard),
    Key::new(
        name::PIN_RELEASE_AGE_UNKNOWN,
        Kind::Enum(&["allow", "block"]),
        Dflt::Str("allow"),
        RE,
        "A candidate whose age is unknown: allow or block",
    )
    .env("PIN_TOOLKIT_RELEASE_AGE_UNKNOWN")
    .class(Class::Guard),
    Key::new(
        name::PIN_RELEASE_AGE_RELEASES,
        Kind::Bool,
        Dflt::Bool(true),
        RE,
        "Ask the GitLab Releases API for release dates",
    )
    .env("PIN_TOOLKIT_RELEASE_AGE_RELEASES")
    .class(Class::Leak)
    .guard(),
    Key::new(
        name::PIN_RELEASE_AGE_UNDATED,
        Kind::Enum(&["unknown", "commit-date"]),
        Dflt::Str("unknown"),
        RE,
        "A git tag without a release date: unknown or its commit date",
    )
    .env("PIN_TOOLKIT_RELEASE_AGE_UNDATED")
    .class(Class::Guard),
    Key::new(
        name::PIN_OWN,
        Kind::Strings,
        Dflt::Empty,
        R,
        "Registry prefixes host[:port][/path] whose references are own (whose = own), not trusted",
    )
    .class(Class::Trust)
    .merge(Merge::Replace),
    Key::new(
        name::PIN_RULES,
        Kind::Rules,
        Dflt::Empty,
        RC,
        "{ what, where, whose } selectors with [pin] settings; the closest layer, then the most specific rule wins; `--pin [SELECTOR=]STYLE`; without a selector it sets pin.style",
    )
    .flags(&["--pin"])
    .merge(Merge::Concat),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS,
        Kind::Bool,
        Dflt::Bool(false),
        R,
        "Resolve anyway, case A (different artifacts): pin a variable's uses at their use sites for every name (repository file only)",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS_MATCH,
        Kind::Regex,
        Dflt::Str(""),
        R,
        "Resolve anyway, case A (different artifacts): the names this whole-name, case-sensitive regex matches; empty = none",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_OTHER_READERS,
        Kind::Bool,
        Dflt::Bool(false),
        R,
        "Resolve anyway, case B (other readers): pin a variable's uses at their use sites for every name (repository file only)",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_OTHER_READERS_MATCH,
        Kind::Regex,
        Dflt::Str(""),
        R,
        "Resolve anyway, case B (other readers): the names this whole-name, case-sensitive regex matches; empty = none",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_OUTSIDE_RUN,
        Kind::Bool,
        Dflt::Bool(false),
        R,
        "Resolve anyway, case C (outside the run): pin a variable's uses at their use sites for every name (repository file only)",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_OUTSIDE_RUN_MATCH,
        Kind::Regex,
        Dflt::Str(""),
        R,
        "Resolve anyway, case C (outside the run): the names this whole-name, case-sensitive regex matches; empty = none",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION,
        Kind::Bool,
        Dflt::Bool(false),
        R,
        "Resolve anyway, case D (followed definition): pin a variable's uses at their use sites for every name (repository file only)",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION_MATCH,
        Kind::Regex,
        Dflt::Str(""),
        R,
        "Resolve anyway, case D (followed definition): the names this whole-name, case-sensitive regex matches; empty = none",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE,
        Kind::Bool,
        Dflt::Bool(false),
        R,
        "Resolve anyway, case E (unseen include): pin a variable's uses at their use sites for every name (repository file only)",
    ),
    Key::new(
        name::PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE_MATCH,
        Kind::Regex,
        Dflt::Str(""),
        R,
        "Resolve anyway, case E (unseen include): the names this whole-name, case-sensitive regex matches; empty = none",
    ),
    moved(
        name::MOVED_TAGS_GIT_EXACT,
        "PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT",
        "block",
        "A moved exact git tag: block, warn or quiet",
    ),
    moved(
        name::MOVED_TAGS_IMAGE_EXACT,
        "PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT",
        "warn",
        "A moved exact image tag: block, warn or quiet",
    ),
    moved(
        name::MOVED_TAGS_FLOATING,
        "PIN_TOOLKIT_MOVED_TAGS_FLOATING",
        "quiet",
        "A moved floating tag: block, warn or quiet",
    ),
    Key::new(
        name::MOVED_TAGS_RULES,
        Kind::Rules,
        Dflt::Empty,
        R,
        "Ordered { match, action } rules on the full reference; the first match wins",
    )
    .class(Class::Guard)
    .merge(Merge::Replace),
    Key::new(
        name::PLUGINS_RUN,
        Kind::Bool,
        Dflt::Doc("per plugin"),
        R,
        "Run this plugin",
    ),
    // P §9.6: the plugin reads external includes (repository, env, CLI;
    // the global file refuses it).
    Key::new(
        name::PLUGINS_FOLLOW,
        Kind::Bool,
        Dflt::Bool(true),
        REC,
        "Read external includes (project:, component:) of this plugin; false skips the variable uses of pipelines that have any (see README \"Remote reads\")",
    )
    .env("PIN_TOOLKIT_FOLLOW")
    .flags(&["--follow", "--no-follow"])
    .class(Class::Leak),
    Key::new(
        name::PLUGINS_FILES,
        Kind::Globs,
        Dflt::Doc("per plugin"),
        R,
        "The files this plugin reads",
    )
    .merge(Merge::Replace),
    Key::new(
        name::PLUGINS_IGNORE,
        Kind::Globs,
        Dflt::Empty,
        R,
        "Files this plugin skips",
    )
    .merge(Merge::Nearest),
    Key::new(
        name::GITLAB_CI_GITLAB_HOSTS,
        Kind::Hosts,
        Dflt::Empty,
        R,
        "More GitLab hosts whose includes resolve (anonymously unless bound in [hosts])",
    )
    .class(Class::Leak)
    .merge(Merge::Replace),
    Key::new(
        name::GITLAB_CI_IMAGE_PATHS,
        Kind::Strings,
        Dflt::Empty,
        RC,
        "Image-valued keys to pin too",
    )
    .flags(&["--image-path"])
    .merge(Merge::NearestDedup),
    // D349: the highest layer of this key and `strict-resolution` decides;
    // on the same layer this one.
    Key::new(
        name::GITLAB_CI_STRICT_RESOLUTION,
        Kind::Bool,
        Dflt::Doc("strict-resolution"),
        G.or(R),
        "strict-resolution for gitlab-ci; on the same layer it beats the global key",
    ),
    Key::new(
        name::HELM_ALIASES,
        Kind::Url,
        Dflt::Unset,
        R,
        "Repository URL of a Helm repository alias (@name)",
    )
    .class(Class::Leak)
    .merge(Merge::Replace),
    Key::new(
        name::HELM_VALUES_TAG_DIGEST,
        Kind::Bool,
        Dflt::Bool(true),
        R,
        "Append the digest to an image map's tag when it has no digest key (false: skip it)",
    )
    .merge(Merge::Last),
    Key::new(
        name::VERSION,
        Kind::Const(1),
        Dflt::Int(1),
        G.or(R),
        "Config file format version",
    )
    .merge(Merge::Never)
    .show(Show::Hidden),
    // Env/CLI-only settings (§D.1 rows 32–40).
    Key::new(
        name::MOVED_TAGS_ACCEPT,
        Kind::Bool,
        Dflt::Bool(false),
        C,
        "Re-pin moved tags this run even where the guard blocks them (block -> warn)",
    )
    .flags(&["--accept-moved"])
    .class(Class::Guard)
    .show(Show::Comment),
    Key::new(
        name::VERBOSITY,
        Kind::Enum(&["quiet", "default", "verbose"]),
        Dflt::Str("default"),
        G.or(E).or(C),
        "Output level: quiet shows changes and errors only, verbose adds notes",
    )
    .env("PIN_TOOLKIT_VERBOSITY")
    .flags(&["--verbose", "--quiet"])
    .show(Show::Value),
    Key::new(
        name::SUMMARY,
        Kind::Bool,
        Dflt::Bool(true),
        G.or(E).or(C),
        "Print the end-of-run summary on stderr",
    )
    .env("PIN_TOOLKIT_SUMMARY")
    .flags(&["--summary", "--no-summary"])
    .show(Show::Value),
    Key::new(
        name::DEBUG,
        Kind::Bool,
        Dflt::Bool(false),
        E.or(C),
        "Print debug lines on stderr (requests, retries, credential sources; never a secret)",
    )
    .env("PIN_TOOLKIT_DEBUG")
    .flags(&["--debug"])
    .class(Class::Leak)
    .show(Show::Hidden),
    // P §9.5, D288: off adds two `where` rules at its layer (no file key, VD31).
    Key::new(
        name::VARIABLES,
        Kind::Bool,
        Dflt::Bool(true),
        E.or(C),
        "Resolve CI variables (off: two where rules)",
    )
    .env("PIN_TOOLKIT_VARIABLES")
    .flags(&["--variables", "--no-variables"])
    .show(Show::Hidden),
    Key::new(
        name::CONFIG_REPO_FILE,
        Kind::Path,
        Dflt::Doc(".pin-toolkit.toml at each project root"),
        E.or(C),
        "Repository config file",
    )
    .env("PIN_TOOLKIT_CONFIG")
    .flags(&["--config"])
    .class(Class::Trust)
    .show(Show::Comment),
    Key::new(
        name::CONFIG_GLOBAL_FILE,
        Kind::Path,
        Dflt::Doc("$XDG_CONFIG_HOME/pin-toolkit/config.toml"),
        Layers::NONE,
        "Read FILE as the global config instead of the default; in CI the default is not read (see README \"Global config file\")",
    )
    // PD44, D522: named by `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG`.
    .env("PIN_TOOLKIT_GLOBAL_CONFIG")
    .flags(&["--global-config"])
    .class(Class::Trust)
    .merge(Merge::Never)
    .show(Show::Comment),
    // D527 (P §6.6): the group files a project reads, outermost first.
    Key::new(
        name::CONFIG_GROUP_FILES,
        Kind::Strings,
        Dflt::Doc("[]"),
        Layers::NONE,
        "Group config files read for this project, outermost first (shown only)",
    )
    .merge(Merge::Never)
    .show(Show::Comment),
    Key::new(
        name::REMOTE_READ_HOSTS,
        Kind::Hosts,
        Dflt::Doc("the primary, unless a shared SaaS host"),
        Layers::NONE,
        "Hosts allowed to receive remote reads: the primary and [hosts] entries with remote-reads = true (shown only)",
    )
    .merge(Merge::Never)
    .show(Show::Comment),
    Key::new(
        name::NO_CONFIG,
        Kind::Bool,
        Dflt::Bool(false),
        C,
        "Do not read the global or repo config file (GITLAB_TOKEN then goes to the primary host \
         from flag/env, GITLAB_URI or CI_SERVER_HOST, else gitlab.com)",
    )
    .flags(&["--no-config"])
    .merge(Merge::Never)
    .show(Show::Hidden),
    Key::new(
        name::ONLY,
        Kind::Ids,
        Dflt::Unset,
        E.or(C),
        "Run only these plugins",
    )
    .env("PIN_TOOLKIT_ONLY")
    .flags(&["--only"])
    .show(Show::Hidden),
    Key::new(
        name::SKIP,
        Kind::Ids,
        Dflt::Unset,
        E.or(C),
        "Do not run these plugins",
    )
    .env("PIN_TOOLKIT_SKIP")
    .flags(&["--skip"])
    .show(Show::Hidden),
    Key::new(
        name::DRY_RUN,
        Kind::Bool,
        Dflt::Bool(false),
        C,
        "Resolve and report without writing files",
    )
    .flags(&["--dry-run"])
    .merge(Merge::Never)
    .show(Show::Hidden),
    Key::new(
        name::CHECK,
        Kind::Bool,
        Dflt::Bool(false),
        C,
        "--dry-run, and exit 1 if anything would change (CI gate)",
    )
    .flags(&["--check"])
    .merge(Merge::Never)
    .show(Show::Hidden),
    Key::new(
        name::REPO_ROOT,
        Kind::Bool,
        Dflt::Bool(false),
        C,
        "Walk from the git root instead of the current directory (no PATHS)",
    )
    .flags(&["--repo-root"])
    .merge(Merge::Never)
    .show(Show::Hidden),
];

/// The registry row named `name`.
pub fn get(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.name == name)
}

/// Every env variable a key reads (`PIN_TOOLKIT_*`), in `KEYS` order.
pub fn env_names() -> impl Iterator<Item = &'static str> {
    KEYS.iter().filter_map(|k| k.env)
}

/// The last dotted segment of a key name.
pub fn leaf(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::RetryPolicy;
    use crate::run::{GitlabEnv, Limits};
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    #[test]
    fn runtime_defaults_are_the_consts() {
        // Literal criterion: the user-facing defaults (review H2).
        assert!(
            DEFAULT_RESPONSE_MIB == 32
                && DEFAULT_CONCURRENCY == 4
                && DEFAULT_GITLAB_HOST == "gitlab.com",
            "literal defaults"
        );
        let l = Limits::default();
        assert_eq!(
            (l.tag_list_pages, l.tag_list_mib, l.response_mib),
            (
                DEFAULT_TAG_LIST_PAGES,
                DEFAULT_TAG_LIST_MIB,
                DEFAULT_RESPONSE_MIB
            )
        );
        let r = RetryPolicy::default();
        assert_eq!(
            (r.max_attempts, r.max_retry_after, r.budget, r.base, r.cap),
            (
                DEFAULT_RETRY_ATTEMPTS,
                Duration::from_secs(DEFAULT_RETRY_AFTER_MAX_SECS),
                Duration::from_secs(DEFAULT_RETRY_BUDGET_SECS),
                Duration::from_millis(DEFAULT_RETRY_BASE_MS),
                Duration::from_millis(DEFAULT_RETRY_CAP_MS),
            )
        );
        assert_eq!(GitlabEnv::default().primary, DEFAULT_GITLAB_HOST);
        let none = GitlabEnv::from_vars(&BTreeMap::new(), None, BTreeSet::new()).unwrap();
        assert_eq!(none.primary, DEFAULT_GITLAB_HOST);
    }

    /// §D.1 rows 1–31: every key a file can set (literal criterion).
    const FILE_KEYS: &[&str] = &[
        "json",
        "verbosity",
        "summary",
        "concurrency",
        "gitlab-host",
        "walk.gitignore",
        "strict-resolution",
        "limits.tag-list-pages",
        "limits.tag-list-mib",
        "limits.response-mib",
        "limits.project-units",
        "limits.http-timeout-secs",
        "limits.helper-timeout-secs",
        "limits.retry-attempts",
        "limits.retry-base-ms",
        "limits.retry-cap-ms",
        "limits.retry-budget-secs",
        "limits.retry-after-max-secs",
        "hosts.<host>.kind",
        "hosts.<host>.token-env",
        "hosts.<host>.username-env",
        "hosts.<host>.password-env",
        "hosts.<host>.ca-file",
        "hosts.<host>.registry",
        "hosts.<host>.remote-reads",
        "hosts.<host>.remote-read-paths",
        "trusted-groups",
        "group-config-in-ci",
        "trusted-registries",
        "trust-gitlab-registry",
        "own-path-api",
        "send-followed-text",
        "repo-remote-reads.mode",
        "repo-remote-reads.allow",
        "repo-remote-reads.deny",
        "pin.style",
        "pin.update",
        "pin.update-major",
        "pin.min-age-days",
        "pin.release-age-unknown",
        "pin.release-age-releases",
        "pin.release-age-undated",
        "pin.own",
        "pin.rules",
        "pin.resolve-anyway.different-artifacts",
        "pin.resolve-anyway.different-artifacts-match",
        "pin.resolve-anyway.other-readers",
        "pin.resolve-anyway.other-readers-match",
        "pin.resolve-anyway.outside-run",
        "pin.resolve-anyway.outside-run-match",
        "pin.resolve-anyway.followed-definition",
        "pin.resolve-anyway.followed-definition-match",
        "pin.resolve-anyway.unseen-include",
        "pin.resolve-anyway.unseen-include-match",
        "moved-tags.git-exact",
        "moved-tags.image-exact",
        "moved-tags.floating",
        "moved-tags.rules",
        "plugins.<id>.run",
        "plugins.<id>.files",
        "plugins.<id>.ignore",
        "plugins.<id>.follow",
        "plugins.gitlab-ci.api-includes",
        "plugins.gitlab-ci.api-sources",
        "plugins.gitlab-ci.check-upstream",
        "plugins.gitlab-ci.sources.<project>",
        "plugins.gitlab-ci.gitlab-hosts",
        "plugins.gitlab-ci.image-paths",
        "plugins.gitlab-ci.strict-resolution",
        "plugins.helm.aliases.<name>",
        "plugins.helm.values.tag-digest",
        "version",
    ];

    /// D514 (P §11.6): every repository key is a group key, and so are the
    /// two trust keys a group file may set.
    #[test]
    fn group_iff_repo_or_trust() {
        non_vacuous();
        let trust = [name::TRUSTED_REGISTRIES, name::TRUST_GITLAB_REGISTRY];
        for k in KEYS {
            let want = k.layers.has(Layers::REPO) || trust.contains(&k.name);
            assert_eq!(k.layers.has(Layers::GROUP), want, "{}", k.name);
        }
    }

    /// D522 (P §6.1, PD44): the two group trust keys of the global file;
    /// the default global config is not read in CI.
    #[test]
    fn group_keys_registered() {
        let k = get(name::TRUSTED_GROUPS).expect("trusted-groups");
        assert_eq!(k.layers, Layers::GLOBAL);
        assert_eq!((k.kind, k.default), (Kind::Strings, Dflt::Empty));
        assert_eq!((k.class, k.merge), (Class::Trust, Merge::Replace));
        assert_eq!((k.env, k.flags), (None, &[] as &[&str]));
        assert!(k.doc.contains("see README \"Group config\""), "{}", k.doc);
        // V1e-2a (VD46): listing a folder also trusts its child checkouts.
        assert!(
            k.doc.contains("child checkouts serve includes"),
            "{}",
            k.doc
        );
        let k = get(name::GROUP_CONFIG_IN_CI).expect("group-config-in-ci");
        let gec = Layers::GLOBAL.or(Layers::ENV).or(Layers::CLI);
        assert_eq!(k.layers, gec);
        assert_eq!((k.kind, k.default), (Kind::Bool, Dflt::Bool(false)));
        assert_eq!((k.class, k.merge), (Class::Trust, Merge::Last));
        assert_eq!(k.env, Some("PIN_TOOLKIT_GROUP_CONFIG_IN_CI"));
        let flags = ["--group-config-in-ci", "--no-group-config-in-ci"];
        assert_eq!(k.flags, flags);
        assert!(k.doc.contains("see README \"Group config\""), "{}", k.doc);
        const { assert!(!GLOBAL_CONFIG_IN_CI) };
    }

    /// D527 (P §6.6): `config.group-files` is a meta row like
    /// `config.global-file`; PD64: the global file is named with
    /// `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG` (D522).
    #[test]
    fn group_files_meta_row() {
        let k = get(name::CONFIG_GROUP_FILES).expect("config.group-files");
        assert_eq!((k.layers, k.show), (Layers::NONE, Show::Comment));
        assert_eq!((k.merge, k.default), (Merge::Never, Dflt::Doc("[]")));
        assert_eq!((k.env, k.flags), (None, &[] as &[&str]));
        let g = get(name::CONFIG_GLOBAL_FILE).unwrap();
        assert_eq!(g.flags, ["--global-config"]);
        assert_eq!(g.env, Some("PIN_TOOLKIT_GLOBAL_CONFIG"));
        assert!(FLAG_EXCEPTIONS.contains(&name::CONFIG_GLOBAL_FILE));
        let env = (name::CONFIG_GLOBAL_FILE, "PIN_TOOLKIT_GLOBAL_CONFIG");
        assert!(ENV_EXCEPTIONS.contains(&env));
        assert!(
            g.doc.contains("see README \"Global config file\""),
            "{}",
            g.doc
        );
    }

    /// D515 (P §6.2): exactly these lists take the nearest file layer.
    #[test]
    fn nearest_rows() {
        let got: Vec<(&str, Merge)> = KEYS
            .iter()
            .filter(|k| matches!(k.merge, Merge::Nearest | Merge::NearestDedup))
            .map(|k| (k.name, k.merge))
            .collect();
        let want = [
            (name::TRUSTED_REGISTRIES, Merge::Nearest),
            (name::PLUGINS_IGNORE, Merge::Nearest),
            (name::GITLAB_CI_IMAGE_PATHS, Merge::NearestDedup),
        ];
        assert_eq!(got, want);
    }

    /// Resolve anyway (P §8.10, D410, D411): ten rows, A–E, repository and
    /// group files only (M-G, P §11.6), no env, not sensitive; each row's
    /// `-match` follows its key.
    #[test]
    fn resolve_anyway_keys_registered() {
        let names = [
            "pin.resolve-anyway.different-artifacts",
            "pin.resolve-anyway.different-artifacts-match",
            "pin.resolve-anyway.other-readers",
            "pin.resolve-anyway.other-readers-match",
            "pin.resolve-anyway.outside-run",
            "pin.resolve-anyway.outside-run-match",
            "pin.resolve-anyway.followed-definition",
            "pin.resolve-anyway.followed-definition-match",
            "pin.resolve-anyway.unseen-include",
            "pin.resolve-anyway.unseen-include-match",
        ];
        let at: Vec<usize> = names
            .iter()
            .map(|n| {
                KEYS.iter()
                    .position(|k| k.name == *n)
                    .unwrap_or_else(|| panic!("{n}"))
            })
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        for n in names {
            let k = get(n).unwrap();
            assert_eq!(k.layers, Layers::REPO.or(Layers::GROUP), "{n}");
            assert_eq!((k.env, k.class), (None, Class::None), "{n}");
        }
    }

    /// The non-vacuity guard of every property over `KEYS`.
    fn non_vacuous() {
        assert!(KEYS.len() >= 31, "KEYS has {} rows", KEYS.len());
    }

    #[test]
    fn file_keys_are_the_renamed_set() {
        let file = Layers::GLOBAL.or(Layers::REPO);
        let got: BTreeSet<&str> = KEYS
            .iter()
            .filter(|k| k.layers.0 & file.0 != 0)
            .map(|k| k.name)
            .collect();
        assert_eq!(got, FILE_KEYS.iter().copied().collect::<BTreeSet<_>>());
    }

    fn kebab(seg: &str) -> bool {
        let template = ["<host>", "<id>", "<kind>", "<name>", "<project>"].contains(&seg);
        let word = |w: &str| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        };
        template || seg.split('-').all(word)
    }

    #[test]
    fn env_names_are_the_known_set() {
        // §D.1 env column (literal criterion): today's 21 with MOVED_* →
        // MOVED_TAGS_*, plus the seven new `limits.*` (O5).
        let want: BTreeSet<&str> = [
            "PIN_TOOLKIT_UPDATE",
            "PIN_TOOLKIT_UPDATE_MAJOR",
            "PIN_TOOLKIT_MIN_AGE_DAYS",
            "PIN_TOOLKIT_RELEASE_AGE_UNKNOWN",
            "PIN_TOOLKIT_RELEASE_AGE_RELEASES",
            "PIN_TOOLKIT_RELEASE_AGE_UNDATED",
            "PIN_TOOLKIT_CONCURRENCY",
            "PIN_TOOLKIT_TAG_LIST_PAGES",
            "PIN_TOOLKIT_TAG_LIST_MIB",
            "PIN_TOOLKIT_RESPONSE_MIB",
            "PIN_TOOLKIT_JSON",
            "PIN_TOOLKIT_VERBOSITY",
            "PIN_TOOLKIT_SUMMARY",
            "PIN_TOOLKIT_ONLY",
            "PIN_TOOLKIT_SKIP",
            "PIN_TOOLKIT_GITLAB_HOST",
            "PIN_TOOLKIT_GITIGNORE",
            "PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT",
            "PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT",
            "PIN_TOOLKIT_MOVED_TAGS_FLOATING",
            "PIN_TOOLKIT_CONFIG",
            "PIN_TOOLKIT_DEBUG",
            "PIN_TOOLKIT_HTTP_TIMEOUT_SECS",
            "PIN_TOOLKIT_HELPER_TIMEOUT_SECS",
            "PIN_TOOLKIT_RETRY_ATTEMPTS",
            "PIN_TOOLKIT_RETRY_BASE_MS",
            "PIN_TOOLKIT_RETRY_CAP_MS",
            "PIN_TOOLKIT_RETRY_BUDGET_SECS",
            "PIN_TOOLKIT_RETRY_AFTER_MAX_SECS",
            "PIN_TOOLKIT_TRUSTED_REGISTRIES",
            "PIN_TOOLKIT_TRUST_GITLAB_REGISTRY",
            "PIN_TOOLKIT_GROUP_CONFIG_IN_CI",
            "PIN_TOOLKIT_GLOBAL_CONFIG",
            "PIN_TOOLKIT_OWN_PATH_API",
            "PIN_TOOLKIT_REPO_REMOTE_READS",
            // D288 (V1d2a.T13).
            "PIN_TOOLKIT_VARIABLES",
            // D349 (V1d2a.T15).
            "PIN_TOOLKIT_STRICT_RESOLUTION",
            // D387 (V1d2a.T17).
            "PIN_TOOLKIT_PROJECT_UNITS",
            // V1e1a.T2-T4 (P §9.6, §9.9, §11.5).
            "PIN_TOOLKIT_FOLLOW",
            "PIN_TOOLKIT_API_INCLUDES",
            "PIN_TOOLKIT_SEND_FOLLOWED_TEXT",
            // V1e1b.T11 (D481).
            "PIN_TOOLKIT_API_SOURCES",
            // V1e2b.T10 (D680).
            "PIN_TOOLKIT_CHECK_UPSTREAM",
        ]
        .into_iter()
        .collect();
        assert_eq!(want.len(), 43);
        assert_eq!(env_names().collect::<BTreeSet<_>>(), want);
    }

    #[test]
    fn names_are_kebab_and_unique() {
        non_vacuous();
        let mut seen = BTreeSet::new();
        for k in KEYS {
            assert!(k.name.split('.').all(kebab), "not kebab-case: {}", k.name);
            assert!(seen.insert(k.name), "duplicate: {}", k.name);
        }
    }

    /// The leaf an env name is built from (D103).
    fn env_leaf(name: &str) -> String {
        let (table, leaf) = name.rsplit_once('.').unwrap_or(("", name));
        if PREFIXED_TABLES.contains(&table) {
            format!("{table}-{leaf}")
        } else {
            leaf.to_string()
        }
    }

    #[test]
    fn env_follows_leaf_rule() {
        non_vacuous();
        for k in KEYS
            .iter()
            .filter(|k| !ENV_EXCEPTIONS.iter().any(|(n, _)| *n == k.name))
        {
            if let Some(env) = k.env {
                let want = format!(
                    "PIN_TOOLKIT_{}",
                    env_leaf(k.name).replace('-', "_").to_ascii_uppercase()
                );
                assert_eq!(env, want, "{}", k.name);
            }
        }
        for (name, env) in ENV_EXCEPTIONS {
            assert_eq!(get(name).map(|k| k.env), Some(Some(*env)), "{name}");
        }
    }

    #[test]
    fn envs_are_unique() {
        non_vacuous();
        let mut seen = BTreeSet::new();
        for env in KEYS.iter().filter_map(|k| k.env) {
            assert!(seen.insert(env), "duplicate: {env}");
        }
    }

    #[test]
    fn flags_follow_leaf_rule() {
        non_vacuous();
        for k in KEYS.iter().filter(|k| !k.flags.is_empty()) {
            if !FLAG_EXCEPTIONS.contains(&k.name) {
                assert_eq!(k.flags[0], format!("--{}", leaf(k.name)), "{}", k.name);
            }
            if k.kind == Kind::Bool && k.flags.len() == 2 {
                assert_eq!(k.flags[1], format!("--no-{}", leaf(k.name)), "{}", k.name);
            }
        }
    }

    #[test]
    fn defaults_fit_their_kind() {
        non_vacuous();
        for k in KEYS {
            match (k.kind, k.default) {
                (Kind::Int { min, max }, Dflt::Int(d)) => {
                    assert!(
                        min <= d && d <= max,
                        "{}: {d} outside {min}..={max}",
                        k.name
                    )
                }
                (Kind::Int { .. }, d) => panic!("{}: Int with default {d:?}", k.name),
                (Kind::Enum(values), Dflt::Str(d)) => {
                    assert!(values.contains(&d), "{}: {d}", k.name)
                }
                (Kind::Enum(_), Dflt::Unset) => {}
                (Kind::Enum(_), d) => panic!("{}: Enum with default {d:?}", k.name),
                (Kind::Bool, Dflt::Bool(_) | Dflt::Doc(_)) => {}
                (Kind::Bool, d) => panic!("{}: Bool with default {d:?}", k.name),
                _ => {}
            }
        }
    }
}

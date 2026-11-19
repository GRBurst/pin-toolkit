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
/// The primary GitLab host when nothing names one.
pub const DEFAULT_GITLAB_HOST: &str = "gitlab.com";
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
    /// A list of hosts.
    Hosts,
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
    /// Merged key by key, last wins per key.
    PerKey,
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
    pub merge: Merge,
    pub show: Show,
    /// One line for `--help`, the schema and the README.
    pub doc: &'static str,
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
}

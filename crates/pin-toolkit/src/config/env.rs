//! The env layer: `PIN_TOOLKIT_*` (spec §7.1, T-D7). Empty values count
//! as unset; a bad value of a known variable is fatal; any other
//! `PIN_TOOLKIT_*` variable is only reported ([`unknown_vars`]), because
//! GitLab exports every CI/CD variable to the job (PR-M3). The names,
//! kinds and bounds come from the registry (`pin_core::keys`, K).

use std::collections::BTreeMap;
use std::path::PathBuf;

use pin_core::keys::{self, Kind, name};
use pin_core::moved::MoveAction;
use pin_core::policy::remote_gate::GateMode;
use pin_core::run::{AgePolicy, Undated};

use super::{Fatal, Layer, Verbosity, id_list, value};

/// Prefix of the toolkit's variables.
pub const PREFIX: &str = "PIN_TOOLKIT_";

/// The env variable of registry key `key`, at compile time: a key that is
/// not registered or has no variable fails the build.
const fn env_of(key: &str) -> &'static str {
    const fn same(a: &str, b: &str) -> bool {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
    let mut i = 0;
    while i < keys::KEYS.len() {
        let k = &keys::KEYS[i];
        if same(k.name, key) {
            match k.env {
                Some(e) => return e,
                None => panic!("registry key without an env variable"),
            }
        }
        i += 1;
    }
    panic!("unregistered key")
}

pub const UPDATE: &str = env_of(name::PIN_UPDATE);
pub const UPDATE_MAJOR: &str = env_of(name::PIN_UPDATE_MAJOR);
pub const MIN_AGE_DAYS: &str = env_of(name::PIN_MIN_AGE_DAYS);
pub const RELEASE_AGE_UNKNOWN: &str = env_of(name::PIN_RELEASE_AGE_UNKNOWN);
pub const RELEASE_AGE_RELEASES: &str = env_of(name::PIN_RELEASE_AGE_RELEASES);
pub const RELEASE_AGE_UNDATED: &str = env_of(name::PIN_RELEASE_AGE_UNDATED);
pub const CONCURRENCY: &str = env_of(name::CONCURRENCY);
pub const TAG_LIST_PAGES: &str = env_of(name::LIMITS_TAG_LIST_PAGES);
pub const TAG_LIST_MIB: &str = env_of(name::LIMITS_TAG_LIST_MIB);
pub const RESPONSE_MIB: &str = env_of(name::LIMITS_RESPONSE_MIB);
pub const PROJECT_UNITS: &str = env_of(name::LIMITS_PROJECT_UNITS);
pub const HTTP_TIMEOUT_SECS: &str = env_of(name::LIMITS_HTTP_TIMEOUT_SECS);
pub const HELPER_TIMEOUT_SECS: &str = env_of(name::LIMITS_HELPER_TIMEOUT_SECS);
pub const RETRY_ATTEMPTS: &str = env_of(name::LIMITS_RETRY_ATTEMPTS);
pub const RETRY_BASE_MS: &str = env_of(name::LIMITS_RETRY_BASE_MS);
pub const RETRY_CAP_MS: &str = env_of(name::LIMITS_RETRY_CAP_MS);
pub const RETRY_BUDGET_SECS: &str = env_of(name::LIMITS_RETRY_BUDGET_SECS);
pub const RETRY_AFTER_MAX_SECS: &str = env_of(name::LIMITS_RETRY_AFTER_MAX_SECS);
pub const JSON: &str = env_of(name::JSON);
/// `quiet` | `default` | `verbose` (`-q`, `-v`; D81, PD62).
pub const VERBOSITY: &str = env_of(name::VERBOSITY);
/// `PIN_TOOLKIT_SUMMARY` (PD64): a boolean.
pub const SUMMARY: &str = env_of(name::SUMMARY);
pub const ONLY: &str = env_of(name::ONLY);
pub const SKIP: &str = env_of(name::SKIP);
pub const GITLAB_HOST: &str = env_of(name::GITLAB_HOST);
pub const GITIGNORE: &str = env_of(name::WALK_GITIGNORE);
/// `variables` (D288): a boolean, `false` adds two `where` rules.
pub const VARIABLES: &str = env_of(name::VARIABLES);
/// `strict-resolution` (D349): a boolean.
pub const STRICT_RESOLUTION: &str = env_of(name::STRICT_RESOLUTION);
/// `trusted-registries` as a comma list (P §11.2).
pub const TRUSTED_REGISTRIES: &str = env_of(name::TRUSTED_REGISTRIES);
/// `trust-gitlab-registry` (P §11.4).
pub const TRUST_GITLAB_REGISTRY: &str = env_of(name::TRUST_GITLAB_REGISTRY);
/// `own-path-api` (P §9.9).
pub const OWN_PATH_API: &str = env_of(name::OWN_PATH_API);
/// `plugins.<id>.follow` (P §9.6): a boolean.
pub const FOLLOW: &str = env_of(name::PLUGINS_FOLLOW);
/// `plugins.gitlab-ci.api-includes` (P §9.9): a boolean.
pub const API_INCLUDES: &str = env_of(name::GITLAB_CI_API_INCLUDES);
/// `plugins.gitlab-ci.api-sources` (D481): a boolean.
pub const API_SOURCES: &str = env_of(name::GITLAB_CI_API_SOURCES);
/// `plugins.gitlab-ci.check-upstream` (D680): a boolean.
pub const CHECK_UPSTREAM: &str = env_of(name::GITLAB_CI_CHECK_UPSTREAM);
/// `group-config-in-ci` (PD44, D522): a boolean.
pub const GROUP_CONFIG_IN_CI: &str = env_of(name::GROUP_CONFIG_IN_CI);
/// `send-followed-text` (P §11.5): a boolean.
pub const SEND_FOLLOWED_TEXT: &str = env_of(name::SEND_FOLLOWED_TEXT);
/// `repo-remote-reads.mode` (P §9.10): an ENV_EXCEPTIONS name.
pub const REPO_REMOTE_READS: &str = "PIN_TOOLKIT_REPO_REMOTE_READS";
/// `[moved-tags]` class settings (D81); `--accept-moved` has no env twin.
pub const MOVED_TAGS_GIT_EXACT: &str = env_of(name::MOVED_TAGS_GIT_EXACT);
pub const MOVED_TAGS_IMAGE_EXACT: &str = env_of(name::MOVED_TAGS_IMAGE_EXACT);
pub const MOVED_TAGS_FLOATING: &str = env_of(name::MOVED_TAGS_FLOATING);
/// The repo config path (below `--config`); not a [`Layer`] field.
pub const CONFIG: &str = env_of(name::CONFIG_REPO_FILE);
/// The global config path (below `--global-config`; PD44); not a
/// [`Layer`] field.
pub const GLOBAL_CONFIG: &str = env_of(name::CONFIG_GLOBAL_FILE);
/// Debug lines on stderr (design §5); not a [`Layer`] field.
pub const DEBUG: &str = env_of(name::DEBUG);

/// `vars[name]` unless missing or empty.
fn get<'a>(vars: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    vars.get(name).map(String::as_str).filter(|v| !v.is_empty())
}

/// The registry kind of variable `var` (every const above has one).
fn kind(var: &str) -> Option<Kind> {
    keys::KEYS
        .iter()
        .find(|k| k.env == Some(var))
        .map(|k| k.kind)
}

fn boolean(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<bool>, Fatal> {
    get(vars, name)
        .map(|v| value::parse_bool(name, v).map_err(Fatal))
        .transpose()
}

/// An integer within the registry bounds of `name`, as `T` (the bounds
/// fit `T`, so the conversion cannot fail).
fn int<T: TryFrom<u64>>(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<T>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    let (min, max) = match kind(name) {
        Some(Kind::Int { min, max }) => (min, max),
        _ => (0, u64::MAX),
    };
    let n = value::parse_int(name, v, min, max).map_err(Fatal)?;
    T::try_from(n)
        .map(Some)
        .map_err(|_| Fatal(format!("{name}: expected an integer from {min} to {max}")))
}

/// One of the registry values of `name`, exact lowercase (O6), mapped
/// through `table`.
fn choice<T: Copy>(
    vars: &BTreeMap<String, String>,
    name: &str,
    table: &[(&str, T)],
) -> Result<Option<T>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    let allowed = match kind(name) {
        Some(Kind::Enum(values)) => values,
        _ => &[],
    };
    let s = value::parse_enum(name, v, allowed).map_err(Fatal)?;
    // `env_tables_are_the_registry_values` keeps `table` = the registry's.
    match table.iter().find(|(n, _)| *n == s) {
        Some((_, t)) => Ok(Some(*t)),
        None => Err(Fatal(format!("{name}: not supported by this build"))),
    }
}

const AGE: &[(&str, AgePolicy)] = &[("allow", AgePolicy::Allow), ("block", AgePolicy::Block)];
/// `PIN_TOOLKIT_VERBOSITY` (D81).
const VERBOSITY_VALUES: &[(&str, Verbosity)] = &[
    ("quiet", Verbosity::Quiet),
    ("default", Verbosity::Default),
    ("verbose", Verbosity::Verbose),
];
/// `repo-remote-reads.mode` (P §9.10, D250): the four modes.
const GATE_VALUES: &[(&str, GateMode)] = &[
    ("allow", GateMode::Allow),
    ("ask", GateMode::Ask),
    ("ask-once", GateMode::AskOnce),
    ("deny", GateMode::Deny),
];
/// `pin.release-age-undated` (D84).
const UNDATED: &[(&str, Undated)] = &[
    ("unknown", Undated::Unknown),
    ("commit-date", Undated::CommitDate),
];
/// A moved-tag action (D81).
const ACTION: &[(&str, MoveAction)] = &[
    ("block", MoveAction::Block),
    ("warn", MoveAction::Warn),
    ("quiet", MoveAction::Quiet),
];

/// A comma list per [`id_list`]. Ids are checked where they are used
/// (enablement), so a value that does not apply to a run cannot fail it.
fn list(vars: &BTreeMap<String, String>, name: &str) -> Option<Vec<String>> {
    get(vars, name).and_then(|v| id_list(v.split(',')))
}

/// The env layer from the known variables; every other variable is
/// ignored here.
pub fn layer(vars: &BTreeMap<String, String>) -> Result<Layer, Fatal> {
    let gitlab_host = get(vars, GITLAB_HOST).map(String::from);
    if let Some(h) = &gitlab_host {
        value::host(GITLAB_HOST, h).map_err(Fatal)?;
    }
    let trusted = list(vars, TRUSTED_REGISTRIES).unwrap_or_default();
    let trusted_registries =
        value::registry_prefixes(TRUSTED_REGISTRIES, &trusted).map_err(Fatal)?;
    Ok(Layer {
        update: boolean(vars, UPDATE)?,
        update_major: boolean(vars, UPDATE_MAJOR)?,
        min_age_days: int(vars, MIN_AGE_DAYS)?,
        unknown_age: choice(vars, RELEASE_AGE_UNKNOWN, AGE)?,
        releases: boolean(vars, RELEASE_AGE_RELEASES)?,
        undated: choice(vars, RELEASE_AGE_UNDATED, UNDATED)?,
        moved_git_exact: choice(vars, MOVED_TAGS_GIT_EXACT, ACTION)?,
        moved_image_exact: choice(vars, MOVED_TAGS_IMAGE_EXACT, ACTION)?,
        moved_floating: choice(vars, MOVED_TAGS_FLOATING, ACTION)?,
        concurrency: int(vars, CONCURRENCY)?,
        tag_list_pages: int(vars, TAG_LIST_PAGES)?,
        tag_list_mib: int(vars, TAG_LIST_MIB)?,
        response_mib: int(vars, RESPONSE_MIB)?,
        project_units: int(vars, PROJECT_UNITS)?,
        http_timeout_secs: int(vars, HTTP_TIMEOUT_SECS)?,
        helper_timeout_secs: int(vars, HELPER_TIMEOUT_SECS)?,
        retry_attempts: int(vars, RETRY_ATTEMPTS)?,
        retry_base_ms: int(vars, RETRY_BASE_MS)?,
        retry_cap_ms: int(vars, RETRY_CAP_MS)?,
        retry_budget_secs: int(vars, RETRY_BUDGET_SECS)?,
        retry_after_max_secs: int(vars, RETRY_AFTER_MAX_SECS)?,
        gitignore: boolean(vars, GITIGNORE)?,
        variables: boolean(vars, VARIABLES)?,
        strict_resolution: boolean(vars, STRICT_RESOLUTION)?,
        json: boolean(vars, JSON)?,
        debug: boolean(vars, DEBUG)?,
        verbosity: choice(vars, VERBOSITY, VERBOSITY_VALUES)?,
        summary: boolean(vars, SUMMARY)?,
        only: list(vars, ONLY),
        skip: list(vars, SKIP),
        gitlab_host,
        trusted_registries,
        trust_gitlab_registry: boolean(vars, TRUST_GITLAB_REGISTRY)?,
        own_path_api: boolean(vars, OWN_PATH_API)?,
        follow: boolean(vars, FOLLOW)?,
        api_includes: boolean(vars, API_INCLUDES)?,
        api_sources: boolean(vars, API_SOURCES)?,
        check_upstream: boolean(vars, CHECK_UPSTREAM)?,
        send_followed_text: boolean(vars, SEND_FOLLOWED_TEXT)?,
        group_config_in_ci: boolean(vars, GROUP_CONFIG_IN_CI)?,
        repo_remote_reads: choice(vars, REPO_REMOTE_READS, GATE_VALUES)?,
        ..Layer::default()
    })
}

/// `PIN_TOOLKIT_*` variables the toolkit does not read, sorted: one
/// warning each, exit code unaffected (PR-M3).
pub fn unknown_vars(vars: &BTreeMap<String, String>) -> Vec<String> {
    vars.keys()
        .filter(|k| k.starts_with(PREFIX) && !keys::env_names().any(|e| e == k.as_str()))
        .cloned()
        .collect()
}

/// `PIN_TOOLKIT_CONFIG`, if set.
pub fn config_path(vars: &BTreeMap<String, String>) -> Option<PathBuf> {
    get(vars, CONFIG).map(PathBuf::from)
}

/// `PIN_TOOLKIT_GLOBAL_CONFIG`, if set (PD44, D522): an absolute path,
/// else a config error naming the variable, never its value (T35e, D607).
/// The value outlives the cwd (a shell profile), so a relative one would
/// make a file of whatever folder the run starts in the fully trusted
/// global config; `--global-config` names a file per run and may be
/// relative.
pub fn global_config_path(vars: &BTreeMap<String, String>) -> Result<Option<PathBuf>, Fatal> {
    match get(vars, GLOBAL_CONFIG).map(PathBuf::from) {
        Some(path) if !path.is_absolute() => {
            Err(Fatal(format!("{GLOBAL_CONFIG}: expected an absolute path")))
        }
        named => Ok(named),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn one(name: &str, v: &str) -> Result<Layer, Fatal> {
        layer(&vars(&[(name, v)]))
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn env_vars_map_to_fields() {
        let rows: Vec<(&str, &str, Layer)> = vec![
            (
                UPDATE,
                "1",
                Layer {
                    update: Some(true),
                    ..Layer::default()
                },
            ),
            (
                UPDATE_MAJOR,
                "true",
                Layer {
                    update_major: Some(true),
                    ..Layer::default()
                },
            ),
            (
                MIN_AGE_DAYS,
                "14",
                Layer {
                    min_age_days: Some(14),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_UNKNOWN,
                "block",
                Layer {
                    unknown_age: Some(AgePolicy::Block),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_UNKNOWN,
                "allow",
                Layer {
                    unknown_age: Some(AgePolicy::Allow),
                    ..Layer::default()
                },
            ),
            (
                CONCURRENCY,
                "3",
                Layer {
                    concurrency: Some(3),
                    ..Layer::default()
                },
            ),
            (
                TAG_LIST_PAGES,
                "2000",
                Layer {
                    tag_list_pages: Some(2000),
                    ..Layer::default()
                },
            ),
            (
                TAG_LIST_MIB,
                "128",
                Layer {
                    tag_list_mib: Some(128),
                    ..Layer::default()
                },
            ),
            (
                RESPONSE_MIB,
                "16",
                Layer {
                    response_mib: Some(16),
                    ..Layer::default()
                },
            ),
            // O5 (K.T11): the seven network knobs.
            (
                HTTP_TIMEOUT_SECS,
                "11",
                Layer {
                    http_timeout_secs: Some(11),
                    ..Layer::default()
                },
            ),
            (
                HELPER_TIMEOUT_SECS,
                "12",
                Layer {
                    helper_timeout_secs: Some(12),
                    ..Layer::default()
                },
            ),
            (
                RETRY_ATTEMPTS,
                "1",
                Layer {
                    retry_attempts: Some(1),
                    ..Layer::default()
                },
            ),
            (
                RETRY_BASE_MS,
                "14",
                Layer {
                    retry_base_ms: Some(14),
                    ..Layer::default()
                },
            ),
            (
                RETRY_CAP_MS,
                "15",
                Layer {
                    retry_cap_ms: Some(15),
                    ..Layer::default()
                },
            ),
            (
                RETRY_BUDGET_SECS,
                "0",
                Layer {
                    retry_budget_secs: Some(0),
                    ..Layer::default()
                },
            ),
            (
                RETRY_AFTER_MAX_SECS,
                "17",
                Layer {
                    retry_after_max_secs: Some(17),
                    ..Layer::default()
                },
            ),
            (
                JSON,
                "1",
                Layer {
                    json: Some(true),
                    ..Layer::default()
                },
            ),
            (
                ONLY,
                "gitlab-ci, helm",
                Layer {
                    only: Some(strings(&["gitlab-ci", "helm"])),
                    ..Layer::default()
                },
            ),
            (
                SKIP,
                "helm,",
                Layer {
                    skip: Some(strings(&["helm"])),
                    ..Layer::default()
                },
            ),
            // Review-2 L1: a list empty after trimming is unset (T-D7).
            (ONLY, ",", Layer::default()),
            (ONLY, " , ", Layer::default()),
            (SKIP, " ,, ", Layer::default()),
            (
                GITLAB_HOST,
                "gitlab.example.com",
                Layer {
                    gitlab_host: Some("gitlab.example.com".into()),
                    ..Layer::default()
                },
            ),
            (
                GITLAB_HOST,
                "gitlab.example.com:8443",
                Layer {
                    gitlab_host: Some("gitlab.example.com:8443".into()),
                    ..Layer::default()
                },
            ),
            (
                GITIGNORE,
                "false",
                Layer {
                    gitignore: Some(false),
                    ..Layer::default()
                },
            ),
            (
                GITIGNORE,
                "1",
                Layer {
                    gitignore: Some(true),
                    ..Layer::default()
                },
            ),
            (
                VERBOSITY,
                "verbose",
                Layer {
                    verbosity: Some(Verbosity::Verbose),
                    ..Layer::default()
                },
            ),
            (
                VERBOSITY,
                "default",
                Layer {
                    verbosity: Some(Verbosity::Default),
                    ..Layer::default()
                },
            ),
            (
                VERBOSITY,
                "quiet",
                Layer {
                    verbosity: Some(Verbosity::Quiet),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_RELEASES,
                "false",
                Layer {
                    releases: Some(false),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_RELEASES,
                "1",
                Layer {
                    releases: Some(true),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_UNDATED,
                "commit-date",
                Layer {
                    undated: Some(Undated::CommitDate),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_UNDATED,
                "unknown",
                Layer {
                    undated: Some(Undated::Unknown),
                    ..Layer::default()
                },
            ),
            (
                MOVED_TAGS_GIT_EXACT,
                "warn",
                Layer {
                    moved_git_exact: Some(MoveAction::Warn),
                    ..Layer::default()
                },
            ),
            (
                MOVED_TAGS_IMAGE_EXACT,
                "block",
                Layer {
                    moved_image_exact: Some(MoveAction::Block),
                    ..Layer::default()
                },
            ),
            (
                MOVED_TAGS_FLOATING,
                "quiet",
                Layer {
                    moved_floating: Some(MoveAction::Quiet),
                    ..Layer::default()
                },
            ),
            (CONFIG, "x.toml", Layer::default()),
            (
                DEBUG,
                "1",
                Layer {
                    debug: Some(true),
                    ..Layer::default()
                },
            ),
            (
                DEBUG,
                "true",
                Layer {
                    debug: Some(true),
                    ..Layer::default()
                },
            ),
        ];
        for (name, v, want) in rows {
            assert_eq!(one(name, v), Ok(want), "{name}={v}");
            assert_eq!(one(name, ""), Ok(Layer::default()), "{name}= is unset");
        }
        for name in [UPDATE, UPDATE_MAJOR, JSON] {
            for (v, b) in [
                ("1", true),
                ("TRUE", true),
                ("True", true),
                ("true", true),
                ("0", false),
                ("False", false),
                ("FALSE", false),
                ("false", false),
            ] {
                let l = one(name, v).unwrap();
                let got = [l.update, l.update_major, l.json];
                assert_eq!(got.iter().flatten().collect::<Vec<_>>(), [&b], "{name}={v}");
            }
        }
    }

    #[test]
    fn env_rejects_bad_values() {
        // §D.4 (O6) and orchestrator decision 16: the message names the
        // variable and what it expects, never the value.
        let boolean = "expected true, false, 1 or 0";
        let host = "invalid GitLab host (expected name[:port])";
        let action = "expected block, warn or quiet";
        let rows = [
            (UPDATE, "maybe", format!("{UPDATE}: {boolean}")),
            (UPDATE_MAJOR, "2", format!("{UPDATE_MAJOR}: {boolean}")),
            (JSON, "y", format!("{JSON}: {boolean}")),
            (GITIGNORE, "maybe", format!("{GITIGNORE}: {boolean}")),
            (DEBUG, "maybe", format!("{DEBUG}: {boolean}")),
            // O6: yes/no/on/off are gone; enums are exact lowercase; O9.
            (UPDATE, "yes", format!("{UPDATE}: {boolean}")),
            (JSON, "on", format!("{JSON}: {boolean}")),
            (
                RELEASE_AGE_UNKNOWN,
                "BLOCK",
                format!("{RELEASE_AGE_UNKNOWN}: expected allow or block"),
            ),
            (
                CONCURRENCY,
                "0",
                format!("{CONCURRENCY}: expected an integer from 1 to 256"),
            ),
            (
                CONCURRENCY,
                "257",
                format!("{CONCURRENCY}: expected an integer from 1 to 256"),
            ),
            (
                MIN_AGE_DAYS,
                "-1",
                format!("{MIN_AGE_DAYS}: expected an integer from 0 to 4294967295"),
            ),
            (
                CONCURRENCY,
                "many",
                format!("{CONCURRENCY}: expected an integer from 1 to 256"),
            ),
            (
                RELEASE_AGE_UNKNOWN,
                "maybe",
                format!("{RELEASE_AGE_UNKNOWN}: expected allow or block"),
            ),
            (GITLAB_HOST, "https://x", format!("{GITLAB_HOST}: {host}")),
            (GITLAB_HOST, "a b", format!("{GITLAB_HOST}: {host}")),
            // Review-2 L6 (`pin_core::run::valid_gitlab_host`).
            (
                TAG_LIST_PAGES,
                "0",
                format!("{TAG_LIST_PAGES}: expected an integer from 1 to 100000"),
            ),
            (
                TAG_LIST_PAGES,
                "100001",
                format!("{TAG_LIST_PAGES}: expected an integer from 1 to 100000"),
            ),
            (
                TAG_LIST_MIB,
                "4097",
                format!("{TAG_LIST_MIB}: expected an integer from 1 to 4096"),
            ),
            (
                RESPONSE_MIB,
                "0",
                format!("{RESPONSE_MIB}: expected an integer from 1 to 4096"),
            ),
            (
                RESPONSE_MIB,
                "x",
                format!("{RESPONSE_MIB}: expected an integer from 1 to 4096"),
            ),
            (
                GITLAB_HOST,
                "gitlab.com@evil.example",
                format!("{GITLAB_HOST}: {host}"),
            ),
            (GITLAB_HOST, "h:x", format!("{GITLAB_HOST}: {host}")),
            (GITLAB_HOST, "h?x", format!("{GITLAB_HOST}: {host}")),
            (
                VERBOSITY,
                "debug",
                format!("{VERBOSITY}: expected quiet, default or verbose"),
            ),
            (SUMMARY, "maybe", format!("{SUMMARY}: {boolean}")),
            (
                RELEASE_AGE_RELEASES,
                "maybe",
                format!("{RELEASE_AGE_RELEASES}: {boolean}"),
            ),
            (
                RELEASE_AGE_UNDATED,
                "commit",
                format!("{RELEASE_AGE_UNDATED}: expected unknown or commit-date"),
            ),
            (
                MOVED_TAGS_GIT_EXACT,
                "allow",
                format!("{MOVED_TAGS_GIT_EXACT}: {action}"),
            ),
            (
                MOVED_TAGS_IMAGE_EXACT,
                "warning",
                format!("{MOVED_TAGS_IMAGE_EXACT}: {action}"),
            ),
            (
                MOVED_TAGS_FLOATING,
                "1",
                format!("{MOVED_TAGS_FLOATING}: {action}"),
            ),
        ];
        for (name, v, want) in rows {
            assert_eq!(one(name, v), Err(Fatal(want)), "{name}={v}");
        }
        assert_eq!(
            layer(&vars(&[("UPDATE", "maybe"), ("CI_JOB_TOKEN", "x")])),
            Ok(Layer::default()),
            "variables without the prefix are not read"
        );
    }

    #[test]
    fn env_unknown_vars_warn() {
        let v = vars(&[
            ("PIN_TOOLKIT_FOO", "1"),
            ("PIN_TOOLKIT_VERSION", "0.2"),
            (UPDATE, "1"),
            (CONFIG, "x.toml"),
            ("CI_JOB_TOKEN", "x"),
            // O2/O7: the pre-K name is unknown now (no hint).
            ("PIN_TOOLKIT_MOVED_GIT_EXACT", "warn"),
        ]);
        assert_eq!(
            layer(&v),
            Ok(Layer {
                update: Some(true),
                ..Layer::default()
            })
        );
        assert_eq!(
            unknown_vars(&v),
            [
                "PIN_TOOLKIT_FOO",
                "PIN_TOOLKIT_MOVED_GIT_EXACT",
                "PIN_TOOLKIT_VERSION"
            ]
        );
    }

    /// The enum tables name exactly the registry's values, in order.
    #[test]
    fn env_tables_are_the_registry_values() {
        fn names<T>(t: &[(&'static str, T)]) -> Vec<&'static str> {
            t.iter().map(|(n, _)| *n).collect()
        }
        let rows = [
            (RELEASE_AGE_UNKNOWN, names(AGE)),
            (VERBOSITY, names(VERBOSITY_VALUES)),
            (REPO_REMOTE_READS, names(GATE_VALUES)),
            (RELEASE_AGE_UNDATED, names(UNDATED)),
            (MOVED_TAGS_GIT_EXACT, names(ACTION)),
            (MOVED_TAGS_IMAGE_EXACT, names(ACTION)),
            (MOVED_TAGS_FLOATING, names(ACTION)),
        ];
        for (var, table) in rows {
            match kind(var) {
                Some(Kind::Enum(values)) => assert_eq!(values, table.as_slice(), "{var}"),
                other => panic!("{var}: {other:?}"),
            }
        }
    }

    /// O5 (K.T11): every network-knob variable is checked against its
    /// registry bounds (min and max accepted, min−1 and max+1 rejected).
    #[test]
    fn env_net_knobs_use_registry_bounds() {
        let knobs = [
            HTTP_TIMEOUT_SECS,
            HELPER_TIMEOUT_SECS,
            RETRY_ATTEMPTS,
            RETRY_BASE_MS,
            RETRY_CAP_MS,
            RETRY_BUDGET_SECS,
            RETRY_AFTER_MAX_SECS,
        ];
        for var in knobs {
            let Some(Kind::Int { min, max }) = kind(var) else {
                panic!("{var}: {:?}", kind(var))
            };
            let want = format!("{var}: expected an integer from {min} to {max}");
            let at = |v: u64| layer(&vars(&[(var, &v.to_string())]));
            assert_ne!(at(min), Ok(Layer::default()), "{var}: min");
            assert_ne!(at(max), Ok(Layer::default()), "{var}: max");
            assert!(at(min).is_ok() && at(max).is_ok(), "{var}");
            assert_eq!(at(max + 1), Err(Fatal(want.clone())), "{var}");
            if min > 0 {
                assert_eq!(at(min - 1), Err(Fatal(want)), "{var}");
            }
        }
    }

    /// M5/O2: the known variables are exactly the registry's env names.
    #[test]
    fn known_vars_are_the_registry_envs() {
        let known: std::collections::BTreeSet<&str> = pin_core::keys::env_names().collect();
        assert!(known.len() >= 28, "{known:?}");
        let mut v: BTreeMap<String, String> = known
            .iter()
            .map(|k| (k.to_string(), String::new()))
            .collect();
        v.insert("PIN_TOOLKIT_NOT_A_SETTING".into(), "1".into());
        assert_eq!(unknown_vars(&v), ["PIN_TOOLKIT_NOT_A_SETTING"]);
        let read = [
            UPDATE,
            UPDATE_MAJOR,
            MIN_AGE_DAYS,
            RELEASE_AGE_UNKNOWN,
            RELEASE_AGE_RELEASES,
            RELEASE_AGE_UNDATED,
            CONCURRENCY,
            TAG_LIST_PAGES,
            TAG_LIST_MIB,
            RESPONSE_MIB,
            JSON,
            VERBOSITY,
            SUMMARY,
            ONLY,
            SKIP,
            GITLAB_HOST,
            GITIGNORE,
            MOVED_TAGS_GIT_EXACT,
            MOVED_TAGS_IMAGE_EXACT,
            MOVED_TAGS_FLOATING,
            CONFIG,
            GLOBAL_CONFIG,
            GROUP_CONFIG_IN_CI,
            DEBUG,
            VARIABLES,
            STRICT_RESOLUTION,
        ];
        for var in read {
            assert!(known.contains(var), "{var} is not a registry env");
        }
    }

    /// M4b-3 (D81): the moved-tag variables are known (no warning); there
    /// is no `PIN_TOOLKIT_ACCEPT_MOVED` (a per-run flag only).
    #[test]
    fn env_moved_vars_are_known() {
        assert_eq!(
            [
                MOVED_TAGS_GIT_EXACT,
                MOVED_TAGS_IMAGE_EXACT,
                MOVED_TAGS_FLOATING
            ],
            [
                "PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT",
                "PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT",
                "PIN_TOOLKIT_MOVED_TAGS_FLOATING"
            ]
        );
        let v = vars(&[
            (MOVED_TAGS_GIT_EXACT, "warn"),
            (MOVED_TAGS_IMAGE_EXACT, "warn"),
            (MOVED_TAGS_FLOATING, "warn"),
        ]);
        assert!(unknown_vars(&v).is_empty(), "{:?}", unknown_vars(&v));
        let accept = vars(&[("PIN_TOOLKIT_ACCEPT_MOVED", "1")]);
        assert_eq!(unknown_vars(&accept), ["PIN_TOOLKIT_ACCEPT_MOVED"]);
        assert_eq!(layer(&accept), Ok(Layer::default()));
    }

    /// M5a, D231: `PIN_TOOLKIT_DEBUG` is known (no warning), a boolean
    /// read once into `Layer.debug`; unset is no layer value.
    #[test]
    fn env_debug_is_known_and_boolean() {
        assert!(unknown_vars(&vars(&[(DEBUG, "1")])).is_empty());
        for (v, want) in [
            ("1", Some(true)),
            ("true", Some(true)),
            ("0", Some(false)),
            ("", None),
        ] {
            assert_eq!(
                layer(&vars(&[(DEBUG, v)])).map(|l| l.debug),
                Ok(want),
                "{DEBUG}={v}"
            );
        }
        assert_eq!(layer(&vars(&[])).map(|l| l.debug), Ok(None));
        assert!(layer(&vars(&[(DEBUG, "maybe")])).is_err());
    }

    /// V1d2a.T13 (D288, D63): `PIN_TOOLKIT_VARIABLES` is a boolean read
    /// like `PIN_TOOLKIT_GITIGNORE`; a bad value names the variable.
    #[test]
    fn variables_env_parses_like_gitignore() {
        for (v, want) in [
            ("false", Some(false)),
            ("0", Some(false)),
            ("true", Some(true)),
            ("1", Some(true)),
            ("", None),
        ] {
            let got = one(VARIABLES, v).map(|l| l.variables);
            let like = one(GITIGNORE, v).map(|l| l.gitignore);
            assert_eq!((got, like), (Ok(want), Ok(want)), "{VARIABLES}={v}");
        }
        assert!(unknown_vars(&vars(&[(VARIABLES, "0")])).is_empty());
        let bad = format!("{VARIABLES}: expected true, false, 1 or 0");
        assert_eq!(one(VARIABLES, "junk"), Err(Fatal(bad)));
    }

    /// V1d2a.T15 (D349): `PIN_TOOLKIT_STRICT_RESOLUTION` is a boolean.
    #[test]
    fn strict_resolution_env_is_boolean() {
        for (v, want) in [("false", Some(false)), ("1", Some(true)), ("", None)] {
            let got = one(STRICT_RESOLUTION, v).map(|l| l.strict_resolution);
            assert_eq!(got, Ok(want), "{STRICT_RESOLUTION}={v}");
        }
        let bad = format!("{STRICT_RESOLUTION}: expected true, false, 1 or 0");
        assert_eq!(one(STRICT_RESOLUTION, "junk"), Err(Fatal(bad)));
    }

    /// MG.T6 (PD44, PD64, D522): `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` is the env
    /// layer's boolean; `PIN_TOOLKIT_GLOBAL_CONFIG` names the global file
    /// (no layer field), unset when empty.
    #[test]
    fn env_group_config_in_ci() {
        let var = "PIN_TOOLKIT_GROUP_CONFIG_IN_CI";
        let one = |v: &str| layer(&vars(&[(var, v)])).map(|l| l.group_config_in_ci);
        assert_eq!(one("true"), Ok(Some(true)));
        assert_eq!(one("0"), Ok(Some(false)));
        assert_eq!(one(""), Ok(None));
        assert_eq!(layer(&vars(&[])).map(|l| l.group_config_in_ci), Ok(None));
        let bad = format!("{var}: expected true, false, 1 or 0");
        assert_eq!(one("junk"), Err(Fatal(bad)));
        let named = |v: &str| global_config_path(&vars(&[("PIN_TOOLKIT_GLOBAL_CONFIG", v)]));
        assert_eq!(named("/ci/global.toml"), Ok(Some("/ci/global.toml".into())));
        assert_eq!(named(""), Ok(None));
        assert_eq!(global_config_path(&vars(&[(CONFIG, "x.toml")])), Ok(None));
        // T35e (D607): relative → an error naming the variable only.
        let relative = Fatal("PIN_TOOLKIT_GLOBAL_CONFIG: expected an absolute path".into());
        assert_eq!(named("ci/global.toml"), Err(relative.clone()));
        assert_eq!(named("./global.toml"), Err(relative));
        assert_eq!(
            config_path(&vars(&[("PIN_TOOLKIT_GLOBAL_CONFIG", "g.toml")])),
            None
        );
    }

    #[test]
    fn env_config_path() {
        assert_eq!(
            config_path(&vars(&[(CONFIG, "ci/x.toml")])),
            Some("ci/x.toml".into())
        );
        assert_eq!(config_path(&vars(&[(CONFIG, "")])), None);
        assert_eq!(config_path(&vars(&[])), None);
    }
}

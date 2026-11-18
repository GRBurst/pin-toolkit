//! The env layer: `PIN_TOOLKIT_*` (spec §7.1, T-D7). Empty values count
//! as unset; a bad value of a known variable is fatal; any other
//! `PIN_TOOLKIT_*` variable is only reported ([`unknown_vars`]), because
//! GitLab exports every CI/CD variable to the job (PR-M3).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use pin_core::moved::MoveAction;
use pin_core::run::{AgePolicy, Undated, valid_gitlab_host};

use super::{Fatal, Layer, MAX_LIMIT_MIB, MAX_TAG_LIST_PAGES, Verbosity, id_list, limit_opt};

/// Prefix of the toolkit's variables.
pub const PREFIX: &str = "PIN_TOOLKIT_";

pub const UPDATE: &str = "PIN_TOOLKIT_UPDATE";
pub const UPDATE_MAJOR: &str = "PIN_TOOLKIT_UPDATE_MAJOR";
pub const MIN_AGE_DAYS: &str = "PIN_TOOLKIT_MIN_AGE_DAYS";
pub const RELEASE_AGE_UNKNOWN: &str = "PIN_TOOLKIT_RELEASE_AGE_UNKNOWN";
pub const RELEASE_AGE_RELEASES: &str = "PIN_TOOLKIT_RELEASE_AGE_RELEASES";
pub const RELEASE_AGE_UNDATED: &str = "PIN_TOOLKIT_RELEASE_AGE_UNDATED";
pub const CONCURRENCY: &str = "PIN_TOOLKIT_CONCURRENCY";
pub const TAG_LIST_PAGES: &str = "PIN_TOOLKIT_TAG_LIST_PAGES";
pub const TAG_LIST_MIB: &str = "PIN_TOOLKIT_TAG_LIST_MIB";
pub const RESPONSE_MIB: &str = "PIN_TOOLKIT_RESPONSE_MIB";
pub const JSON: &str = "PIN_TOOLKIT_JSON";
/// `default` | `verbose` (`-v`; D81).
pub const VERBOSITY: &str = "PIN_TOOLKIT_VERBOSITY";
pub const ONLY: &str = "PIN_TOOLKIT_ONLY";
pub const SKIP: &str = "PIN_TOOLKIT_SKIP";
pub const GITLAB_HOST: &str = "PIN_TOOLKIT_GITLAB_HOST";
pub const GITIGNORE: &str = "PIN_TOOLKIT_GITIGNORE";
/// `[moved_tags]` class settings (D81); `--accept-moved` has no env twin.
pub const MOVED_GIT_EXACT: &str = "PIN_TOOLKIT_MOVED_GIT_EXACT";
pub const MOVED_IMAGE_EXACT: &str = "PIN_TOOLKIT_MOVED_IMAGE_EXACT";
pub const MOVED_FLOATING: &str = "PIN_TOOLKIT_MOVED_FLOATING";
/// The repo config path (below `--config`); not a [`Layer`] field.
pub const CONFIG: &str = "PIN_TOOLKIT_CONFIG";
/// Debug lines on stderr (design §5); not a [`Layer`] field.
pub const DEBUG: &str = "PIN_TOOLKIT_DEBUG";

/// Every variable the toolkit reads.
pub const KNOWN_VARS: [&str; 21] = [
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
    ONLY,
    SKIP,
    GITLAB_HOST,
    GITIGNORE,
    MOVED_GIT_EXACT,
    MOVED_IMAGE_EXACT,
    MOVED_FLOATING,
    CONFIG,
    DEBUG,
];

/// `vars[name]` unless missing or empty.
fn get<'a>(vars: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    vars.get(name).map(String::as_str).filter(|v| !v.is_empty())
}

fn boolean(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<bool>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    match v.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(Some(true)),
        "0" | "false" | "no" | "off" => Ok(Some(false)),
        _ => Err(Fatal(format!(
            "{name}: expected a boolean (1/0, true/false, yes/no, on/off), got \"{v}\""
        ))),
    }
}

fn number<T: FromStr>(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<T>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    v.parse()
        .map(Some)
        .map_err(|_| Fatal(format!("{name}: expected a number, got \"{v}\"")))
}

/// A `[limits]` variable: a number, then [`limit_opt`]'s bounds.
fn limit(vars: &BTreeMap<String, String>, name: &str, max: u32) -> Result<Option<u32>, Fatal> {
    let v = number::<u64>(vars, name)?;
    limit_opt(name, v, max).map_err(Fatal)
}

fn age(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<AgePolicy>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    match v.to_ascii_lowercase().as_str() {
        "allow" => Ok(Some(AgePolicy::Allow)),
        "block" => Ok(Some(AgePolicy::Block)),
        _ => Err(Fatal(format!(
            "{name}: expected allow or block, got \"{v}\""
        ))),
    }
}

/// `PIN_TOOLKIT_VERBOSITY` (D81), case-insensitive.
fn verbosity(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<Verbosity>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    match v.to_ascii_lowercase().as_str() {
        "default" => Ok(Some(Verbosity::Default)),
        "verbose" => Ok(Some(Verbosity::Verbose)),
        _ => Err(Fatal(format!(
            "{name}: expected default or verbose, got \"{v}\""
        ))),
    }
}

/// `release_age.undated` (D84), case-insensitive.
fn undated(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<Undated>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    match v.to_ascii_lowercase().as_str() {
        "unknown" => Ok(Some(Undated::Unknown)),
        "commit-date" => Ok(Some(Undated::CommitDate)),
        _ => Err(Fatal(format!(
            "{name}: expected unknown or commit-date, got \"{v}\""
        ))),
    }
}

/// A moved-tag action (D81), case-insensitive.
fn action(vars: &BTreeMap<String, String>, name: &str) -> Result<Option<MoveAction>, Fatal> {
    let Some(v) = get(vars, name) else {
        return Ok(None);
    };
    match v.to_ascii_lowercase().as_str() {
        "block" => Ok(Some(MoveAction::Block)),
        "warn" => Ok(Some(MoveAction::Warn)),
        "quiet" => Ok(Some(MoveAction::Quiet)),
        _ => Err(Fatal(format!(
            "{name}: expected block, warn or quiet, got \"{v}\""
        ))),
    }
}

/// A comma list per [`id_list`]. Ids are checked where they are used
/// (enablement), so a value that does not apply to a run cannot fail it.
fn list(vars: &BTreeMap<String, String>, name: &str) -> Option<Vec<String>> {
    get(vars, name).and_then(|v| id_list(v.split(',')))
}

/// The env layer from the known variables; every other variable is
/// ignored here.
pub fn layer(vars: &BTreeMap<String, String>) -> Result<Layer, Fatal> {
    let gitlab_host = get(vars, GITLAB_HOST).map(String::from);
    if let Some(h) = &gitlab_host
        && !valid_gitlab_host(h)
    {
        return Err(Fatal(format!("{GITLAB_HOST}: invalid GitLab host `{h}`")));
    }
    // Not a field; checked here so a bad value fails like the others.
    debug(vars)?;
    Ok(Layer {
        update: boolean(vars, UPDATE)?,
        update_major: boolean(vars, UPDATE_MAJOR)?,
        min_age_days: number(vars, MIN_AGE_DAYS)?,
        unknown_age: age(vars, RELEASE_AGE_UNKNOWN)?,
        releases: boolean(vars, RELEASE_AGE_RELEASES)?,
        undated: undated(vars, RELEASE_AGE_UNDATED)?,
        moved_git_exact: action(vars, MOVED_GIT_EXACT)?,
        moved_image_exact: action(vars, MOVED_IMAGE_EXACT)?,
        moved_floating: action(vars, MOVED_FLOATING)?,
        concurrency: number(vars, CONCURRENCY)?,
        tag_list_pages: limit(vars, TAG_LIST_PAGES, MAX_TAG_LIST_PAGES)?,
        tag_list_mib: limit(vars, TAG_LIST_MIB, MAX_LIMIT_MIB)?,
        response_mib: limit(vars, RESPONSE_MIB, MAX_LIMIT_MIB)?,
        gitignore: boolean(vars, GITIGNORE)?,
        json: boolean(vars, JSON)?,
        verbosity: verbosity(vars, VERBOSITY)?,
        only: list(vars, ONLY),
        skip: list(vars, SKIP),
        gitlab_host,
        ..Layer::default()
    })
}

/// `PIN_TOOLKIT_*` variables the toolkit does not read, sorted: one
/// warning each, exit code unaffected (PR-M3).
pub fn unknown_vars(vars: &BTreeMap<String, String>) -> Vec<String> {
    vars.keys()
        .filter(|k| k.starts_with(PREFIX) && !KNOWN_VARS.contains(&k.as_str()))
        .cloned()
        .collect()
}

/// `PIN_TOOLKIT_DEBUG` (design §5): unset is off; a bad value is fatal.
pub fn debug(vars: &BTreeMap<String, String>) -> Result<bool, Fatal> {
    Ok(boolean(vars, DEBUG)?.unwrap_or(false))
}

/// `PIN_TOOLKIT_CONFIG`, if set.
pub fn config_path(vars: &BTreeMap<String, String>) -> Option<PathBuf> {
    get(vars, CONFIG).map(PathBuf::from)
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
            (
                JSON,
                "yes",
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
                "yes",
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
                "Default",
                Layer {
                    verbosity: Some(Verbosity::Default),
                    ..Layer::default()
                },
            ),
            (
                RELEASE_AGE_RELEASES,
                "off",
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
                "Unknown",
                Layer {
                    undated: Some(Undated::Unknown),
                    ..Layer::default()
                },
            ),
            (
                MOVED_GIT_EXACT,
                "warn",
                Layer {
                    moved_git_exact: Some(MoveAction::Warn),
                    ..Layer::default()
                },
            ),
            (
                MOVED_IMAGE_EXACT,
                "BLOCK",
                Layer {
                    moved_image_exact: Some(MoveAction::Block),
                    ..Layer::default()
                },
            ),
            (
                MOVED_FLOATING,
                "Quiet",
                Layer {
                    moved_floating: Some(MoveAction::Quiet),
                    ..Layer::default()
                },
            ),
            (CONFIG, "x.toml", Layer::default()),
            (DEBUG, "1", Layer::default()),
            (DEBUG, "true", Layer::default()),
        ];
        for (name, v, want) in rows {
            assert_eq!(one(name, v), Ok(want), "{name}={v}");
            assert_eq!(one(name, ""), Ok(Layer::default()), "{name}= is unset");
        }
        for name in [UPDATE, UPDATE_MAJOR, JSON] {
            for (v, b) in [
                ("1", true),
                ("TRUE", true),
                ("Yes", true),
                ("on", true),
                ("0", false),
                ("False", false),
                ("NO", false),
                ("Off", false),
            ] {
                let l = one(name, v).unwrap();
                let got = [l.update, l.update_major, l.json];
                assert_eq!(got.iter().flatten().collect::<Vec<_>>(), [&b], "{name}={v}");
            }
        }
    }

    #[test]
    fn env_rejects_bad_values() {
        let boolean = "expected a boolean (1/0, true/false, yes/no, on/off)";
        let rows = [
            (
                UPDATE,
                "maybe",
                format!("{UPDATE}: {boolean}, got \"maybe\""),
            ),
            (
                UPDATE_MAJOR,
                "2",
                format!("{UPDATE_MAJOR}: {boolean}, got \"2\""),
            ),
            (JSON, "y", format!("{JSON}: {boolean}, got \"y\"")),
            (
                GITIGNORE,
                "maybe",
                format!("{GITIGNORE}: {boolean}, got \"maybe\""),
            ),
            (DEBUG, "maybe", format!("{DEBUG}: {boolean}, got \"maybe\"")),
            (
                MIN_AGE_DAYS,
                "-1",
                format!("{MIN_AGE_DAYS}: expected a number, got \"-1\""),
            ),
            (
                CONCURRENCY,
                "many",
                format!("{CONCURRENCY}: expected a number, got \"many\""),
            ),
            (
                RELEASE_AGE_UNKNOWN,
                "maybe",
                format!("{RELEASE_AGE_UNKNOWN}: expected allow or block, got \"maybe\""),
            ),
            (
                GITLAB_HOST,
                "https://x",
                format!("{GITLAB_HOST}: invalid GitLab host `https://x`"),
            ),
            (
                GITLAB_HOST,
                "a b",
                format!("{GITLAB_HOST}: invalid GitLab host `a b`"),
            ),
            // Review-2 L6 (`pin_core::run::valid_gitlab_host`).
            (
                TAG_LIST_PAGES,
                "0",
                format!("{TAG_LIST_PAGES}: expected an integer from 1 to 100000, got 0"),
            ),
            (
                TAG_LIST_PAGES,
                "100001",
                format!("{TAG_LIST_PAGES}: expected an integer from 1 to 100000, got 100001"),
            ),
            (
                TAG_LIST_MIB,
                "4097",
                format!("{TAG_LIST_MIB}: expected an integer from 1 to 4096, got 4097"),
            ),
            (
                RESPONSE_MIB,
                "0",
                format!("{RESPONSE_MIB}: expected an integer from 1 to 4096, got 0"),
            ),
            (
                RESPONSE_MIB,
                "x",
                format!("{RESPONSE_MIB}: expected a number, got \"x\""),
            ),
            (
                GITLAB_HOST,
                "gitlab.com@evil.example",
                format!("{GITLAB_HOST}: invalid GitLab host `gitlab.com@evil.example`"),
            ),
            (
                GITLAB_HOST,
                "h:x",
                format!("{GITLAB_HOST}: invalid GitLab host `h:x`"),
            ),
            (
                GITLAB_HOST,
                "h?x",
                format!("{GITLAB_HOST}: invalid GitLab host `h?x`"),
            ),
            (
                VERBOSITY,
                "debug",
                format!("{VERBOSITY}: expected default or verbose, got \"debug\""),
            ),
            (
                RELEASE_AGE_RELEASES,
                "maybe",
                format!("{RELEASE_AGE_RELEASES}: {boolean}, got \"maybe\""),
            ),
            (
                RELEASE_AGE_UNDATED,
                "commit",
                format!("{RELEASE_AGE_UNDATED}: expected unknown or commit-date, got \"commit\""),
            ),
            (
                MOVED_GIT_EXACT,
                "allow",
                format!("{MOVED_GIT_EXACT}: expected block, warn or quiet, got \"allow\""),
            ),
            (
                MOVED_IMAGE_EXACT,
                "warning",
                format!("{MOVED_IMAGE_EXACT}: expected block, warn or quiet, got \"warning\""),
            ),
            (
                MOVED_FLOATING,
                "1",
                format!("{MOVED_FLOATING}: expected block, warn or quiet, got \"1\""),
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
        ]);
        assert_eq!(
            layer(&v),
            Ok(Layer {
                update: Some(true),
                ..Layer::default()
            })
        );
        assert_eq!(unknown_vars(&v), ["PIN_TOOLKIT_FOO", "PIN_TOOLKIT_VERSION"]);
    }

    /// M4b-3 (D81): the moved-tag variables are known (no warning); there
    /// is no `PIN_TOOLKIT_ACCEPT_MOVED` (a per-run flag only).
    #[test]
    fn env_moved_vars_are_known() {
        let v = vars(&[
            (MOVED_GIT_EXACT, "warn"),
            (MOVED_IMAGE_EXACT, "warn"),
            (MOVED_FLOATING, "warn"),
        ]);
        assert!(unknown_vars(&v).is_empty(), "{:?}", unknown_vars(&v));
        let accept = vars(&[("PIN_TOOLKIT_ACCEPT_MOVED", "1")]);
        assert_eq!(unknown_vars(&accept), ["PIN_TOOLKIT_ACCEPT_MOVED"]);
        assert_eq!(layer(&accept), Ok(Layer::default()));
    }

    /// M5a: `PIN_TOOLKIT_DEBUG` is known (no warning), a boolean, and no
    /// layer field.
    #[test]
    fn env_debug_is_known_and_boolean() {
        assert!(unknown_vars(&vars(&[(DEBUG, "1")])).is_empty());
        for (v, want) in [("1", true), ("true", true), ("0", false), ("", false)] {
            assert_eq!(debug(&vars(&[(DEBUG, v)])), Ok(want), "{DEBUG}={v}");
        }
        assert_eq!(debug(&vars(&[])), Ok(false));
        assert!(debug(&vars(&[(DEBUG, "maybe")])).is_err());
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

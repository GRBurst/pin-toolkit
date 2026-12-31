//! Every default the toolkit applies (P §7; owner round 2: one module,
//! switching a default is a one-line change). Registry keys keep their
//! value in their `pin_core::keys` row (K D100, PD65); this module holds
//! typed views equal to those rows and the data that is not one key.
//! `gitlab-host`: `pin_core::keys::DEFAULT_GITLAB_HOST`, read by pin-core's
//! `GitlabEnv` (no unread view here, P §17).

use pin_core::keys;
use pin_core::moved::{MoveAction, RuleSpec};
use pin_core::policy::remote_gate::GateMode;
use pin_core::policy::{BaseSettings, Settings, Style, Where, Whose};
use pin_core::run::{AgePolicy, Undated, UpdatePolicy};

use crate::config::Verbosity;

/// Registry host constants live in `pin_core::registry_host` (pin-core's
/// trust code reads them); re-exported so every default is found here.
pub use pin_core::registry_host::{
    PUBLIC_GITLAB, PUBLIC_GITLAB_REGISTRY, PUBLIC_REGISTRIES, SHARED_SAAS_HOSTS,
};

/// `json` (keys row).
pub const JSON: bool = false;
/// `walk.gitignore`.
pub const GITIGNORE: bool = true;
/// `variables` (D288).
pub const VARIABLES: bool = true;
/// `strict-resolution` (D349).
pub const STRICT_RESOLUTION: bool = true;
/// `concurrency`.
pub const CONCURRENCY: usize = keys::DEFAULT_CONCURRENCY as usize;
/// `verbosity`.
pub const VERBOSITY: Verbosity = Verbosity::Default;
/// `summary` (P §10.6): the end-of-run summary on stderr.
pub const SUMMARY: bool = true;
/// `plugins.helm.values.tag-digest` (O2).
pub const HELM_VALUES_TAG_DIGEST: bool = true;
/// PD44: the default global config is not read in CI.
pub use pin_core::keys::GLOBAL_CONFIG_IN_CI;

/// `[pin]`: the base settings every layer starts from (P §7.1, D159).
pub const PIN: BaseSettings = BaseSettings {
    style: Style::Digest,
    update: UpdatePolicy {
        enabled: false,
        allow_major: false,
        min_age_days: 0,
        unknown_age: AgePolicy::Allow,
        releases: true,
        undated: Undated::Unknown,
    },
};
/// A built-in `[[pin.rules]]` entry (P §7.1, D159): `what` as
/// `(plugin, kind)`; folded below every layer, labelled `defaults`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultRule {
    pub what: Option<(&'static str, Option<&'static str>)>,
    pub where_: Option<Where>,
    pub whose: Option<Whose>,
    pub set: Settings,
}

/// The built-in rules (`pin.rules`): none.
pub const RULES: &[DefaultRule] = &[];

/// `pin.own` (P §8.1): no registry is own by default; every entry is a
/// valid `RegistryPrefix` (test).
pub const PIN_OWN: &[&str] = &[];

/// `pin.resolve-anyway` (P §8.10, D410): cases A–E, each `(<key>,
/// <key>-match)`; every case off, no regex.
pub const RESOLVE_ANYWAY: [(bool, &str); 5] = [(false, ""); 5];

/// `trusted-registries` (P §11.2): none configured; the derived own
/// registry path is added per project. Every entry is a valid
/// `RegistryPrefix` (test).
pub const TRUSTED_REGISTRIES: &[&str] = &[];

/// `trust-gitlab-registry` (P §11.4): off; when on, the whole registry
/// host of a self-managed GitLab's derived own path is ours.
pub const TRUST_GITLAB_REGISTRY: bool = false;

/// `own-path-api` (P §9.9): off; the projects API is asked for the own
/// registry path only when switched on.
pub const OWN_PATH_API: bool = false;

/// `plugins.gitlab-ci.follow` (P §9.6): external includes are read.
pub const FOLLOW: bool = true;

/// `plugins.gitlab-ci.api-includes` (P §9.9): the Files API is off.
pub const API_INCLUDES: bool = false;

/// `plugins.gitlab-ci.api-sources` (D481): `sources` URL entries are not read.
pub const API_SOURCES: bool = false;

/// `plugins.gitlab-ci.check-upstream` (D680): a local copy is read without asking GitLab.
pub const CHECK_UPSTREAM: bool = false;

/// `send-followed-text` (P §11.5): off.
pub const SEND_FOLLOWED_TEXT: bool = false;

/// `repo-remote-reads.mode` (P §9.10, D250): what a repository's own
/// remote-read switches get when no entry decides.
pub const REPO_REMOTE_READS: GateMode = GateMode::Allow;

/// `hosts.<host>.remote-reads` (P §9.11): the primary GitLab host may
/// receive remote reads without an entry, unless it is a shared SaaS host
/// ([`SHARED_SAAS_HOSTS`]).
pub const REMOTE_READS_PRIMARY_ALLOWED: bool = true;

/// `moved-tags.git-exact`.
pub const MOVED_GIT_EXACT: MoveAction = MoveAction::Block;
/// `moved-tags.image-exact`.
pub const MOVED_IMAGE_EXACT: MoveAction = MoveAction::Warn;
/// `moved-tags.floating`.
pub const MOVED_FLOATING: MoveAction = MoveAction::Quiet;
/// `moved-tags.rules`.
pub const MOVED_RULES: &[RuleSpec] = &[];

/// One plugin's defaults (P §7.1; later fields land with their milestone).
pub struct PluginDefaults {
    pub id: &'static str,
    pub run: bool,
    /// Globs matched against the path relative to the project root.
    pub files: &'static [&'static str],
}

/// In `known::KNOWN` order (test).
pub const PLUGINS: [PluginDefaults; 3] = [
    PluginDefaults {
        id: "gitlab-ci",
        run: true,
        files: &[
            ".gitlab-ci.yml",
            "**/*.gitlab-ci.yml",
            ".gitlab/ci/**/*.yml",
        ],
    },
    PluginDefaults {
        id: "helm",
        run: true,
        // At any depth: what Helm reads dependencies from (D727), and values
        // files (globs, D134).
        files: &[
            "**/Chart.yaml",
            "**/requirements.yaml",
            "**/values.yaml",
            "**/values.yml",
            "**/values[-.]*.yaml",
            "**/values[-.]*.yml",
        ],
    },
    PluginDefaults {
        id: "github-actions",
        run: true,
        files: &[],
    },
];

/// The defaults of known plugin `id`; panics on any other id (a bug).
pub fn plugin(id: &str) -> &'static PluginDefaults {
    PLUGINS
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no defaults for plugin {id}"))
}

#[cfg(test)]
mod tests {
    use globset::{GlobSet, GlobSetBuilder};
    use pin_core::keys::{self, Dflt, name};

    use pin_core::policy::RegistryPrefix;

    use super::*;
    use crate::enable::file_glob;
    use crate::known::KNOWN;

    /// P5: each typed view equals its registry row; `VERBOSITY` through
    /// the text `config show` prints for it.
    #[test]
    fn views_equal_registry() {
        let table = [
            (name::JSON, Dflt::Bool(JSON)),
            (name::WALK_GITIGNORE, Dflt::Bool(GITIGNORE)),
            (name::VARIABLES, Dflt::Bool(VARIABLES)),
            (name::STRICT_RESOLUTION, Dflt::Bool(STRICT_RESOLUTION)),
            (name::CONCURRENCY, Dflt::Int(CONCURRENCY as u64)),
            (
                name::HELM_VALUES_TAG_DIGEST,
                Dflt::Bool(HELM_VALUES_TAG_DIGEST),
            ),
            (name::VERBOSITY, Dflt::Str(VERBOSITY.as_str())),
            (name::SUMMARY, Dflt::Bool(SUMMARY)),
            (name::PIN_STYLE, Dflt::Str(PIN.style.as_str())),
            (name::PIN_UPDATE, Dflt::Bool(PIN.update.enabled)),
            (name::PIN_UPDATE_MAJOR, Dflt::Bool(PIN.update.allow_major)),
            (
                name::PIN_MIN_AGE_DAYS,
                Dflt::Int(u64::from(PIN.update.min_age_days)),
            ),
            (
                name::PIN_RELEASE_AGE_UNKNOWN,
                Dflt::Str(match PIN.update.unknown_age {
                    AgePolicy::Allow => "allow",
                    AgePolicy::Block => "block",
                }),
            ),
            (
                name::PIN_RELEASE_AGE_RELEASES,
                Dflt::Bool(PIN.update.releases),
            ),
            (
                name::PIN_RELEASE_AGE_UNDATED,
                Dflt::Str(match PIN.update.undated {
                    Undated::Unknown => "unknown",
                    Undated::CommitDate => "commit-date",
                }),
            ),
            (name::PIN_OWN, empty_or_unset(PIN_OWN)),
            (name::TRUSTED_REGISTRIES, empty_or_unset(TRUSTED_REGISTRIES)),
            (
                name::TRUST_GITLAB_REGISTRY,
                Dflt::Bool(TRUST_GITLAB_REGISTRY),
            ),
            (name::OWN_PATH_API, Dflt::Bool(OWN_PATH_API)),
            (name::PLUGINS_FOLLOW, Dflt::Bool(FOLLOW)),
            (name::GITLAB_CI_API_INCLUDES, Dflt::Bool(API_INCLUDES)),
            (name::GITLAB_CI_API_SOURCES, Dflt::Bool(API_SOURCES)),
            (name::GITLAB_CI_CHECK_UPSTREAM, Dflt::Bool(CHECK_UPSTREAM)),
            (name::SEND_FOLLOWED_TEXT, Dflt::Bool(SEND_FOLLOWED_TEXT)),
            (
                name::REPO_REMOTE_READS_MODE,
                Dflt::Str(REPO_REMOTE_READS.as_str()),
            ),
            (
                name::MOVED_TAGS_GIT_EXACT,
                Dflt::Str(MOVED_GIT_EXACT.as_str()),
            ),
            (
                name::MOVED_TAGS_IMAGE_EXACT,
                Dflt::Str(MOVED_IMAGE_EXACT.as_str()),
            ),
            (
                name::MOVED_TAGS_FLOATING,
                Dflt::Str(MOVED_FLOATING.as_str()),
            ),
            (
                name::MOVED_TAGS_RULES,
                if MOVED_RULES.is_empty() {
                    Dflt::Empty
                } else {
                    Dflt::Unset
                },
            ),
        ];
        for (key, view) in table {
            let row = keys::get(key).unwrap_or_else(|| panic!("{key} not in the registry"));
            assert_eq!(row.default, view, "{key}");
        }
    }

    /// A list view's registry default: `Dflt::Empty` for an empty list
    /// (the registry states no other list default).
    fn empty_or_unset<T>(list: &[T]) -> Dflt {
        if list.is_empty() {
            Dflt::Empty
        } else {
            Dflt::Unset
        }
    }

    /// Every built-in `pin.own` and `trusted-registries` entry parses
    /// (the fold drops none).
    #[test]
    fn pin_own_entries_parse() {
        for e in PIN_OWN.iter().chain(TRUSTED_REGISTRIES) {
            assert!(RegistryPrefix::parse_entry(e).is_ok(), "{e}");
        }
    }

    /// P5: `PLUGINS` follows `KNOWN`, id by id.
    #[test]
    fn plugin_ids_follow_known() {
        assert_eq!(PLUGINS.len(), KNOWN.len());
        for (p, k) in PLUGINS.iter().zip(&KNOWN) {
            assert_eq!(p.id, k.id);
        }
    }

    #[test]
    #[should_panic(expected = "no defaults for plugin nope")]
    fn plugin_unknown_id_panics() {
        let _ = plugin("nope");
    }

    #[test]
    fn plugin_finds_each_known_id() {
        for k in &KNOWN {
            assert_eq!(plugin(k.id).id, k.id);
        }
    }

    /// The gitlab-ci default globs (the criterion).
    #[test]
    fn gitlab_ci_files() {
        assert_eq!(
            plugin("gitlab-ci").files,
            [
                ".gitlab-ci.yml",
                "**/*.gitlab-ci.yml",
                ".gitlab/ci/**/*.yml"
            ]
        );
        assert!(PLUGINS.iter().all(|p| p.run));
        assert!(plugin("github-actions").files.is_empty());
    }

    /// The helm globs as the run builds them ([`file_glob`]).
    fn helm_set() -> GlobSet {
        let mut b = GlobSetBuilder::new();
        for g in plugin("helm").files {
            b.add(file_glob("helm", g).unwrap());
        }
        b.build().unwrap()
    }

    /// D134, D727: values files and what Helm reads dependencies from, at any
    /// depth; nothing else (`requirements.yml` is Ansible's).
    #[test]
    fn helm_files_glob_table() {
        let set = helm_set();
        for yes in [
            "Chart.yaml",
            "charts/a/Chart.yaml",
            "requirements.yaml",
            "charts/a/requirements.yaml",
            "values.yaml",
            "values.yml",
            "charts/app/values.yaml",
            "deploy/values-prod.yaml",
            "values.prod.yml",
        ] {
            assert!(set.is_match(yes), "{yes} must match");
        }
        for no in [
            "Chart.yml",
            "Chart.lock",
            "requirements.txt",
            "requirements.yml",
            "myvalues.yaml",
            "values_x.yaml",
            "values.yaml.gotmpl",
            "values/x.yaml",
            "values.json",
            "helmfile.yaml",
            "templates/deployment.yaml",
        ] {
            assert!(!set.is_match(no), "{no} must not match");
        }
    }
}

//! Every default the toolkit applies (P §7; owner round 2: one module,
//! switching a default is a one-line change). Registry keys keep their
//! value in their `pin_core::keys` row (K D100, PD65); this module holds
//! typed views equal to those rows and the data that is not one key.
//! `gitlab-host`: `pin_core::keys::DEFAULT_GITLAB_HOST`, read by pin-core's
//! `GitlabEnv` (no unread view here, P §17).

use pin_core::keys;

use crate::config::Verbosity;

/// `json` (keys row).
pub const JSON: bool = false;
/// `walk.gitignore`.
pub const GITIGNORE: bool = true;
/// `concurrency`.
pub const CONCURRENCY: usize = keys::DEFAULT_CONCURRENCY as usize;
/// `verbosity`.
pub const VERBOSITY: Verbosity = Verbosity::Default;
/// `plugins.helm.values.tag-digest` (O2).
pub const HELM_VALUES_TAG_DIGEST: bool = true;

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
        // Values files at any depth (globs, D134).
        files: &[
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
            (name::CONCURRENCY, Dflt::Int(CONCURRENCY as u64)),
            (
                name::HELM_VALUES_TAG_DIGEST,
                Dflt::Bool(HELM_VALUES_TAG_DIGEST),
            ),
            (name::VERBOSITY, Dflt::Str(VERBOSITY.as_str())),
        ];
        for (key, view) in table {
            let row = keys::get(key).unwrap_or_else(|| panic!("{key} not in the registry"));
            assert_eq!(row.default, view, "{key}");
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

    /// D134: values files at any depth; nothing else.
    #[test]
    fn helm_files_glob_table() {
        let set = helm_set();
        for yes in [
            "values.yaml",
            "values.yml",
            "charts/app/values.yaml",
            "deploy/values-prod.yaml",
            "values.prod.yml",
        ] {
            assert!(set.is_match(yes), "{yes} must match");
        }
        for no in [
            "Chart.yaml",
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

    /// Transitional (M-D.T1 to T3): the plugin crates' constants agree.
    #[test]
    fn files_equal_plugin_consts() {
        #[cfg(feature = "gitlab-ci")]
        assert_eq!(plugin("gitlab-ci").files, pin_gitlab_ci::DEFAULT_FILES);
        #[cfg(feature = "helm")]
        assert_eq!(plugin("helm").files, pin_helm::DEFAULT_FILES);
    }
}

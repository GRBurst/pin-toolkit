//! Every plugin id the toolkit knows (O1), compiled in or not, and the
//! plugins this build contains (D9).

use pin_core::plugin::DynPlugin;
#[cfg(feature = "gitlab-ci")]
use pin_gitlab_ci::GitlabCi;
#[cfg(feature = "helm")]
use pin_helm::Helm;

/// A known plugin: its id and every kind id it has or will have.
pub struct Known {
    pub id: &'static str,
    pub kinds: &'static [&'static str],
}

/// The static list of known plugins (main: anything else is exit 2).
/// Config tables and `--pin`/`what` selectors are validated against it, so a repo
/// config written for a larger build still loads.
pub const KNOWN: [Known; 3] = [
    Known {
        id: "gitlab-ci",
        kinds: &["image", "service", "component", "include", "helm-oci"],
    },
    Known {
        id: "helm",
        kinds: &["chart-dependency", "values-image", "helmfile-release"],
    },
    Known {
        id: "github-actions",
        kinds: &["action", "docker-action", "container"],
    },
];

/// `argv[0]` names that are not `pin-<id>` but dispatch to a plugin (D33:
/// `pin-ci` is the one entry).
pub const ALIASES: [(&str, &str); 1] = [("pin-ci", "gitlab-ci")];

/// The known plugin `id`.
pub fn known(id: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.id == id)
}

#[cfg(feature = "gitlab-ci")]
static GITLAB_CI: GitlabCi = GitlabCi;
#[cfg(feature = "helm")]
static HELM: Helm = Helm;

/// The plugins compiled into this build, in `KNOWN` order.
// One cfg'd push per plugin feature (none without features).
#[allow(unused_mut, clippy::vec_init_then_push)]
pub fn compiled() -> Vec<&'static dyn DynPlugin> {
    let mut v: Vec<&'static dyn DynPlugin> = Vec::new();
    #[cfg(feature = "gitlab-ci")]
    v.push(&GITLAB_CI);
    #[cfg(feature = "helm")]
    v.push(&HELM);
    v
}

/// The compiled plugin `id`.
pub fn compiled_plugin(id: &str) -> Option<&'static dyn DynPlugin> {
    compiled().into_iter().find(|p| p.id() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P-known: every compiled plugin is known, with known kinds only.
    #[test]
    fn compiled_plugins_are_known() {
        for p in compiled() {
            let k = known(p.id()).unwrap_or_else(|| panic!("{} not in KNOWN", p.id()));
            for kind in p.kinds() {
                assert!(
                    k.kinds.contains(&kind.id),
                    "{}: kind {} not in KNOWN",
                    p.id(),
                    kind.id
                );
            }
        }
    }

    /// M8a.T16: `compiled()` keeps `KNOWN` order (gitlab-ci before helm),
    /// so D39's first claimant and the per-plugin output are stable.
    #[test]
    fn compiled_in_known_order() {
        let ids: Vec<&str> = compiled().iter().map(|p| p.id()).collect();
        let order: Vec<&str> = KNOWN
            .iter()
            .map(|k| k.id)
            .filter(|id| ids.contains(id))
            .collect();
        assert_eq!(ids, order);
    }

    /// D132: the default build has every plugin (`default` = the other
    /// features, each a known id, as nix/plugins.nix reads them).
    #[test]
    fn default_features_are_every_plugin() {
        let manifest: toml::Table = toml::from_str(include_str!("../Cargo.toml")).unwrap();
        let features = manifest["features"].as_table().unwrap();
        let mut default: Vec<&str> = features["default"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        default.sort_unstable();
        let plugins: Vec<&str> = features
            .keys()
            .map(String::as_str)
            .filter(|f| *f != "default")
            .collect();
        assert!(plugins.iter().all(|f| known(f).is_some()), "{plugins:?}");
        assert_eq!(default, plugins);
    }
}

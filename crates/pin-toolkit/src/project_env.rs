//! The [`pin_core::plugin::ProjectEnv`] of a run (D391): GitLab hosts in
//! config order (D339), the primary host from the GitLab environment, the
//! origin from the git remote and the model's budget from
//! `limits.project-units`. The toolkit owns the config; pin-core stays
//! generic.

use std::collections::BTreeSet;
use std::path::Path;

use pin_core::git::Remote;
use pin_core::keys::DEFAULT_GITLAB_HOST;
use pin_core::plugin::ProjectEnv;
use pin_core::run::{GitlabEnv, normalise_host};

use crate::config::Effective;

/// The project environment of the repository at `root` (D391). `registry_image`
/// stays `None`: the pass's pre-scan fills it (V1d2b.T16).
pub(crate) fn build(
    root: &Path,
    gitlab: &GitlabEnv,
    eff: &Effective,
    origin: Option<Remote>,
) -> ProjectEnv {
    let (gitlab_primary, gitlab_explicit) = primary_and_explicit(gitlab);
    ProjectEnv {
        remote_reads: crate::config::remote_reads(eff, &gitlab_primary),
        git_root: root.to_path_buf(),
        gitlab_primary,
        gitlab_explicit,
        gitlab_hosts: hosts_in_config_order(eff),
        origin,
        registry_image: None,
        units: units_from_limits(eff),
        follow: eff.follow,
        api_includes: eff.api_includes,
    }
}

/// `plugins.gitlab-ci.gitlab-hosts` in config order (D339), normalised (D99)
/// and without repeats.
fn hosts_in_config_order(eff: &Effective) -> Vec<String> {
    let hosts = eff
        .plugins
        .get("gitlab-ci")
        .and_then(|pl| pl.gitlab_hosts.clone())
        .unwrap_or_default();
    let mut seen = BTreeSet::new();
    hosts
        .iter()
        .map(|h| normalise_host(h))
        .filter(|h| seen.insert(h.clone()))
        .collect()
}

/// `limits.project-units` (D387).
fn units_from_limits(eff: &Effective) -> Option<usize> {
    Some(eff.project_units)
}

/// The primary host, and whether it is not the built-in default (D40: a
/// source other than `gitlab.com` set it).
fn primary_and_explicit(gitlab: &GitlabEnv) -> (String, bool) {
    (
        gitlab.primary.clone(),
        gitlab.primary != DEFAULT_GITLAB_HOST,
    )
}

#[cfg(test)]
mod tests {
    use pin_core::git::Remote;
    use pin_core::run::GitlabEnv;

    use super::*;
    use crate::config::global;
    use crate::config::{Effective, Layer, PluginLayer};

    /// The effective configuration of one repository layer.
    fn eff_of(layer: Layer) -> Effective {
        Effective::fold(&[layer])
    }

    fn with_hosts(hosts: &[&str]) -> Layer {
        let mut layer = Layer::default();
        let plugin = PluginLayer {
            gitlab_hosts: Some(hosts.iter().map(|h| h.to_string()).collect()),
            ..PluginLayer::default()
        };
        layer.plugins.insert("gitlab-ci".into(), plugin);
        layer
    }

    #[test]
    fn hosts_stay_in_config_order() {
        let eff = eff_of(with_hosts(&["b.example", "a.example"]));
        assert_eq!(
            hosts_in_config_order(&eff),
            ["b.example", "a.example"].map(String::from)
        );
    }

    /// V1e1a.T5 (D456): `follow` and the switch come from the effective
    /// settings, the remote reads from the hosts that allow them.
    #[test]
    fn project_env_carries_follow_and_switch() {
        let layer = Layer {
            follow: Some(false),
            api_includes: Some(true),
            ..Layer::default()
        };
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &eff_of(layer),
            None,
        );
        assert!(!env.follow);
        assert!(env.api_includes);
    }

    /// V1e1a.T5: the switch is the value after the gate (`gate::apply`
    /// turns it off in the project's `eff`; the build reads that value).
    #[test]
    fn project_env_switch_after_gate() {
        let layer = Layer {
            api_includes: Some(true),
            ..Layer::default()
        };
        let mut eff = eff_of(layer);
        eff.api_includes = false;
        let env = build(Path::new("/repo"), &GitlabEnv::default(), &eff, None);
        assert!(!env.api_includes);
    }

    /// V1e1a.T5: a host with `remote-reads = true` is allowed in the env.
    #[test]
    fn project_env_remote_reads_from_hosts() {
        let layer = global::parse(
            Path::new("g.toml"),
            "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n",
        )
        .unwrap();
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &eff_of(layer),
            None,
        );
        assert!(env.remote_reads.host_allowed("gitlab.example.com"));
        assert!(!env.remote_reads.host_allowed("other.example"));
    }

    #[test]
    fn units_come_from_limits() {
        let layer = Layer {
            project_units: Some(3_000_000),
            ..Layer::default()
        };
        assert_eq!(units_from_limits(&eff_of(layer)), Some(3_000_000));
    }

    #[test]
    fn primary_and_explicit_from_env() {
        let set = GitlabEnv {
            primary: "gitlab.example.com".into(),
            ..GitlabEnv::default()
        };
        assert_eq!(
            primary_and_explicit(&set),
            ("gitlab.example.com".to_string(), true)
        );
        assert_eq!(
            primary_and_explicit(&GitlabEnv::default()),
            ("gitlab.com".to_string(), false)
        );
    }

    #[test]
    fn origin_from_remote() {
        let remote = Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "group/project".into(),
        };
        let eff = eff_of(with_hosts(&["gitlab.example.com"]));
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &eff,
            Some(remote.clone()),
        );
        assert_eq!(env.origin, Some(remote));
        assert_eq!(env.git_root, Path::new("/repo"));
        assert_eq!(env.registry_image, None);
        assert_eq!(env.gitlab_hosts, ["gitlab.example.com".to_string()]);
    }
}

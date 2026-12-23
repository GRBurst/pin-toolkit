//! The [`pin_core::plugin::ProjectEnv`] of a run (D391): GitLab hosts in
//! config order (D339), the primary host from the GitLab environment, the
//! origin from the git remote and the model's budget from
//! `limits.project-units`. The toolkit owns the config; pin-core stays
//! generic.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pin_core::follow::{LocalCopies, Slot, Source, SourceEntry, Sources};
use pin_core::git::Remote;
use pin_core::keys::DEFAULT_GITLAB_HOST;
use pin_core::plugin::ProjectEnv;
use pin_core::policy::ProjectPath;
use pin_core::run::{GitlabEnv, normalise_host};
use pin_core::share::{TEXT_MAX, clip};

use crate::config::value::SourceValue;
use crate::config::{EffSources, Effective, Origin};

/// The project environment of the repository at `root` (D391). `registry_image`
/// stays `None`: the pass's pre-scan fills it (V1d2b.T16).
pub(crate) fn build(
    root: &Path,
    gitlab: &GitlabEnv,
    eff: &Effective,
    origin: Option<Remote>,
    group_dirs: &[PathBuf],
    local: LocalCopies,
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
        api_sources: eff.api_sources,
        sources: core_sources(&eff.sources),
        local,
        group_dirs: group_dirs.to_vec(),
        unseen_include: false,
    }
}

/// The `sources` of the run (D482, §F.7): per slot, the entries as the
/// follow phase reads them. A repository entry is in the repository slot
/// (layer `repository`), a trusted one in the trusted slot (its layer
/// `global`). A local path stays `Source::Local` (not read, D480).
fn core_sources(eff: &EffSources) -> Sources {
    let mut out = Sources::default();
    for (written, v) in eff.repo.values() {
        insert(&mut out, Slot::Repo, written, "repository", v);
    }
    for (written, v, origin) in eff.trusted.values() {
        if let Some(layer) = layer_label(*origin) {
            insert(&mut out, Slot::Trusted, written, layer, v);
        }
    }
    out
}

/// The label of a layer's entries in the notes (`<layer> config`).
fn layer_label(origin: Origin) -> Option<&'static str> {
    match origin {
        Origin::Repo => Some("repository"),
        Origin::Global => Some("global"),
        Origin::Group => Some("group"),
        Origin::Default | Origin::Env | Origin::Cli => None,
    }
}

/// Adds one entry; a key or URL project that does not parse is left out
/// (T13 refuses them, so none is expected).
fn insert(out: &mut Sources, slot: Slot, written: &str, layer: &'static str, v: &SourceValue) {
    let Some(project) = ProjectPath::parse(written) else {
        return;
    };
    let source = match v {
        SourceValue::Url { host, project } => match ProjectPath::parse(project) {
            Some(project) => Source::GitLab {
                host: host.clone(),
                project,
            },
            None => return,
        },
        SourceValue::Local(path) => Source::Local { path: path.clone() },
    };
    let key = clip(written, TEXT_MAX);
    out.insert(slot, &project, SourceEntry { key, layer, source });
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
    use crate::config::value::SourceValue;
    use crate::config::{Effective, Layer, PluginLayer};
    use pin_core::policy::remote_gate::GateMode;

    fn url(host: &str, project: &str) -> SourceValue {
        SourceValue::Url {
            host: host.into(),
            project: project.into(),
        }
    }

    fn path(s: &str) -> ProjectPath {
        ProjectPath::parse(s).expect("path")
    }

    /// V1e1b.T15 (D482): `sources` of the run's config, built per slot.
    #[test]
    fn build_sources_slots() {
        let global = Layer {
            origin: Origin::Global,
            sources: [(
                "team/ci".into(),
                ("team/ci".into(), SourceValue::Local("/srv/ci".into())),
            )]
            .into(),
            ..Layer::default()
        };
        let repo = Layer {
            origin: Origin::Repo,
            sources: [(
                "team/lib".into(),
                ("Team/Lib".into(), url("gitlab.example.com", "team/lib")),
            )]
            .into(),
            ..Layer::default()
        };
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &Effective::fold(&[global, repo]),
            None,
            &[],
            LocalCopies::default(),
        );
        let mut expected = pin_core::follow::Sources::default();
        expected.insert(
            Slot::Repo,
            &path("Team/Lib"),
            SourceEntry {
                key: "Team/Lib".into(),
                layer: "repository",
                source: Source::GitLab {
                    host: "gitlab.example.com".into(),
                    project: path("team/lib"),
                },
            },
        );
        expected.insert(
            Slot::Trusted,
            &path("team/ci"),
            SourceEntry {
                key: "team/ci".into(),
                layer: "global",
                source: Source::Local {
                    path: "/srv/ci".into(),
                },
            },
        );
        assert_eq!(env.sources, expected);
    }

    /// V1e1b.T15: a local path is kept as `Source::Local`, never a URL.
    #[test]
    fn build_local_path_kept_unread() {
        let global = Layer {
            origin: Origin::Global,
            sources: [(
                "team/ci".into(),
                ("team/ci".into(), SourceValue::Local("/srv/ci".into())),
            )]
            .into(),
            ..Layer::default()
        };
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &Effective::fold(&[global]),
            None,
            &[],
            LocalCopies::default(),
        );
        let kept = env.sources.entry("team/ci", false).map(|e| &e.source);
        let local = Source::Local {
            path: "/srv/ci".into(),
        };
        assert_eq!(kept, Some(&local));
    }

    /// MG.T3c (D591, D593; V1e-1b L5): a group layer's entries are in the
    /// trusted slot, labelled `group`; a local path stays unread.
    #[test]
    fn build_group_sources_label() {
        let group = Layer {
            origin: Origin::Group,
            sources: [
                (
                    "team/lib".into(),
                    ("team/lib".into(), url("gitlab.example.com", "team/lib")),
                ),
                (
                    "team/ci".into(),
                    ("team/ci".into(), SourceValue::Local("/srv/ci".into())),
                ),
            ]
            .into(),
            ..Layer::default()
        };
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &Effective::fold(&[group]),
            None,
            &[],
            LocalCopies::default(),
        );
        let mut expected = pin_core::follow::Sources::default();
        let entry = |key: &str, source| SourceEntry {
            key: key.into(),
            layer: "group",
            source,
        };
        let lib = Source::GitLab {
            host: "gitlab.example.com".into(),
            project: path("team/lib"),
        };
        expected.insert(Slot::Trusted, &path("team/lib"), entry("team/lib", lib));
        let local = Source::Local {
            path: "/srv/ci".into(),
        };
        expected.insert(Slot::Trusted, &path("team/ci"), entry("team/ci", local));
        assert_eq!(env.sources, expected);
    }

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
            &[],
            LocalCopies::default(),
        );
        assert!(!env.follow);
        assert!(env.api_includes);
    }

    /// V1e1a.T5, review M3 (D551): the switch is the value after the gate.
    /// A repository-only `api-includes = true` runs through `gate::apply`
    /// (mode `deny`, then `allow`) and `build` reads the project's `eff`.
    #[test]
    fn project_env_switch_after_gate() {
        let repo = Layer {
            origin: Origin::Repo,
            api_includes: Some(true),
            ..Layer::default()
        };
        let gated = |mode: GateMode| {
            let eff = gated_eff(repo.clone(), mode);
            build(
                Path::new("/repo"),
                &GitlabEnv::default(),
                &eff,
                None,
                &[],
                LocalCopies::default(),
            )
            .api_includes
        };
        assert!(!gated(GateMode::Deny), "a denied repository switch");
        assert!(gated(GateMode::Allow), "guard: an allowed one stays on");
    }

    /// V1e1b.T15: the repository's `api-sources = true` is the value after the
    /// gate, as `api-includes` is.
    #[test]
    fn build_api_sources_after_gate() {
        // A URL entry on the primary host: the gate's hosts (D481).
        let repo = Layer {
            origin: Origin::Repo,
            api_sources: Some(true),
            sources: [(
                "team/lib".into(),
                ("team/lib".into(), url("gitlab.example.com", "team/lib")),
            )]
            .into(),
            ..Layer::default()
        };
        let gated = |mode: GateMode| {
            let eff = gated_eff(repo.clone(), mode);
            build(
                Path::new("/repo"),
                &GitlabEnv::default(),
                &eff,
                None,
                &[],
                LocalCopies::default(),
            )
            .api_sources
        };
        assert!(!gated(GateMode::Deny), "a denied repository switch");
        assert!(gated(GateMode::Allow), "guard: an allowed one stays on");
    }

    /// The effective configuration of `repo` (a repository layer) after the
    /// gate in `mode` (V1e1a.T5, D551).
    fn gated_eff(repo: Layer, mode: GateMode) -> Effective {
        use crate::gate::{RunGate, SWITCH_FIELDS, apply};
        use crate::terminal::Scripted;
        use pin_core::diag::Diagnostics;
        use pin_core::policy::remote_gate::ModeSource;
        let env_vars = std::collections::BTreeMap::new();
        let auth = GitlabEnv::default();
        let loaded = crate::config::Loaded {
            eff: eff_of(repo.clone()),
            global_file: None,
            repo_file: Some(".pin-toolkit.toml".into()),
            repo_named: false,
            layers: vec![(Origin::Repo, repo)],
            env_primary: false,
            ignored_gitlab_host: None,
            state_file: None,
            ci: false,
            global: Default::default(),
            group_files: Vec::new(),
            group_dirs: Vec::new(),
            group_skips: Vec::new(),
            group_dropped: Vec::new(),
            gated: [0].into(),
        };
        let mut projects = [crate::projects::Project {
            root: "/nonexistent/app".into(),
            display: ".".into(),
            inputs: vec![],
            loaded: Ok(loaded),
            origin: None,
            origin_refused: None,
        }];
        let run = Effective {
            repo_remote_reads: mode,
            ..eff_of(Layer::default())
        };
        let term = std::sync::Arc::new(Scripted::new(&[]));
        let g = RunGate::new(
            &run,
            ModeSource::Global,
            &env_vars,
            term,
            None,
            "g.toml".into(),
            false,
            &auth,
        );
        // A self-managed primary: remote reads may reach it (not SaaS).
        let primary = "gitlab.example.com";
        apply(
            &mut projects,
            &g,
            SWITCH_FIELDS,
            &run,
            primary,
            &Diagnostics::default(),
        );
        let [pr] = projects;
        pr.loaded.unwrap().eff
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
            &[],
            LocalCopies::default(),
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
            &[],
            LocalCopies::default(),
        );
        assert_eq!(env.origin, Some(remote));
        assert_eq!(env.git_root, Path::new("/repo"));
        assert_eq!(env.registry_image, None);
        assert_eq!(env.gitlab_hosts, ["gitlab.example.com".to_string()]);
    }

    /// `group_dirs` (D529): the loaded group folders reach the project's
    /// environment innermost first, in the order given.
    #[test]
    fn group_dirs_innermost_first() {
        let inner = PathBuf::from("/home/u/projects/g/h");
        let outer = PathBuf::from("/home/u/projects");
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &Effective::fold(&[]),
            None,
            &[inner.clone(), outer.clone()],
            LocalCopies::default(),
        );
        assert_eq!(env.group_dirs, [inner, outer]);
    }

    /// D640: the run's local copies reach the follow phase as given.
    #[test]
    fn build_carries_local_copies() {
        use pin_core::follow::LocalRefusal;
        let mut local = LocalCopies::default();
        local.set_entry(&path("team/ci"), Err(LocalRefusal::NotCheckout));
        let env = build(
            Path::new("/repo"),
            &GitlabEnv::default(),
            &Effective::fold(&[]),
            None,
            &[],
            local.clone(),
        );
        assert_eq!(env.local, local);
    }
}

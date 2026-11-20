//! Which locations are "ours" (P §8.3, §11.3): the trust inputs of one
//! project, judged against a location and the derived own registry path.
//! Pure: the derived path is passed in (the memo lives in `Ctx`, D190).

use super::{Location, LocationKind, RegistryPrefix};
use crate::registry_host::{is_shared_saas, public_match};

/// One project's trust inputs (D190–D192).
#[derive(Debug, Clone, Default)]
pub struct Trust {
    /// `trusted-registries` (global only): registry locations that are ours.
    pub registries: Vec<RegistryPrefix>,
    /// `trust-gitlab-registry`: the whole host of the derived own registry
    /// path is ours (never a public host, D192).
    pub gitlab_registry: bool,
    /// The project's own GitLab server (host, port) in the `host_key` form,
    /// D193: its project locations are ours. The port compares exactly
    /// (`None` = the default port, not any port; Lane A review L1). A
    /// shared SaaS host (gitlab.com) never counts, whatever this says
    /// (P §8.3, D193).
    pub gitlab_server: Option<(String, Option<u16>)>,
    /// `pin.own`: own, but not trusted (PT-C20); registries and GitLab
    /// projects (P §8.3, D191 amended).
    pub own_extra: Vec<RegistryPrefix>,
}

impl Trust {
    /// `l` is ours: a trusted registry entry, the derived own path, its
    /// host with `gitlab_registry`, or (projects) the project's server.
    pub fn ours(&self, l: &Location, derived: Option<&RegistryPrefix>) -> bool {
        match l.kind {
            LocationKind::Registry => {
                self.registries.iter().any(|e| e.matches(l))
                    || derived.is_some_and(|d| d.matches(l) || self.derived_host_is_ours(d, l))
            }
            LocationKind::GitLabProject => {
                !is_shared_saas(&l.host)
                    && self
                        .gitlab_server
                        .as_ref()
                        .is_some_and(|(h, p)| h.eq_ignore_ascii_case(&l.host) && *p == l.port)
            }
        }
    }

    /// `l` is own: ours, or under a `pin.own` entry (a registry location or
    /// a GitLab project, P §8.3 l.1127–1129).
    pub fn own(&self, l: &Location, derived: Option<&RegistryPrefix>) -> bool {
        self.ours(l, derived)
            || self
                .own_extra
                .iter()
                .any(|e| e.matches(l) || e.matches_project(l))
    }

    /// `trust-gitlab-registry`: any path on the derived path's host and
    /// port, unless that host is a public registry (D192).
    fn derived_host_is_ours(&self, d: &RegistryPrefix, l: &Location) -> bool {
        self.gitlab_registry
            && d.host.eq_ignore_ascii_case(&l.host)
            && d.port == l.port
            && public_match(&d.host).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(s: &str) -> RegistryPrefix {
        RegistryPrefix::parse_entry(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn registry(host: &str, port: Option<u16>, path: &str) -> Location {
        Location {
            host: host.into(),
            port,
            path: path.into(),
            kind: LocationKind::Registry,
        }
    }

    fn project(host: &str, port: Option<u16>, path: &str) -> Location {
        Location {
            kind: LocationKind::GitLabProject,
            ..registry(host, port, path)
        }
    }

    #[test]
    fn ours_registry_entries() {
        let t = Trust {
            registries: vec![entry("registry.example.com/team")],
            ..Trust::default()
        };
        assert!(t.ours(&registry("registry.example.com", None, "team/app"), None));
        assert!(!t.ours(&registry("registry.example.com", None, "other/app"), None));

        let derived = entry("registry.gitlab.example.com/grp/app");
        let d = Some(&derived);
        let sibling = registry("registry.gitlab.example.com", None, "other/x");
        assert!(t.ours(&registry("registry.gitlab.example.com", None, "grp/app"), d));
        assert!(t.ours(
            &registry("registry.gitlab.example.com", None, "grp/app/sub"),
            d
        ));
        assert!(!t.ours(&sibling, d), "the host only with gitlab_registry");

        let flagged = Trust {
            gitlab_registry: true,
            ..t.clone()
        };
        assert!(flagged.ours(&sibling, d));
        assert!(!flagged.ours(&sibling, None), "no derived path, no host");
        assert!(
            !flagged.ours(
                &registry("registry.gitlab.example.com", Some(5050), "other/x"),
                d
            ),
            "same port only"
        );

        for l in [
            project("registry.example.com", None, "team/app"),
            project("registry.gitlab.example.com", None, "grp/app"),
            project("registry.gitlab.example.com", None, "other/x"),
        ] {
            assert!(
                !flagged.ours(&l, d),
                "{l:?}: registry entries name registries only"
            );
        }
    }

    /// PT-C17 core.
    #[test]
    fn trust_gitlab_registry() {
        let t = Trust {
            gitlab_registry: true,
            ..Trust::default()
        };
        let own = entry("registry.gitlab.example.com/grp/app");
        assert!(t.ours(
            &registry("registry.gitlab.example.com", None, "other/x"),
            Some(&own)
        ));

        let public = entry("registry.gitlab.com/g/p");
        let other = registry("registry.gitlab.com", None, "other/x");
        assert!(
            !t.ours(&other, Some(&public)),
            "a public host is never added (D192)"
        );
        assert!(t.ours(&registry("registry.gitlab.com", None, "g/p"), Some(&public)));
    }

    /// PT-C19 core.
    #[test]
    fn ours_gitlab_server() {
        let t = Trust {
            gitlab_server: Some(("gitlab.example.com".into(), None)),
            ..Trust::default()
        };
        assert!(t.ours(&project("gitlab.example.com", None, "a/b"), None));
        assert!(t.ours(&project("GitLab.Example.com", None, "a/b"), None));
        assert!(!t.ours(&project("gitlab.other.example", None, "a/b"), None));
        assert!(!t.ours(&registry("gitlab.example.com", None, "a/b"), None));
        // The server's `host_key` form: no port = the default port only
        // (Lane A review L1); `:443` is the default (D211).
        assert!(
            !t.ours(&project("gitlab.example.com", Some(8443), "a/b"), None),
            "another port is another service"
        );
        assert!(t.ours(&Location::project("gitlab.example.com:443", "a/b"), None));

        let ported = Trust {
            gitlab_server: Some(("gitlab.example.com".into(), Some(8443))),
            ..Trust::default()
        };
        assert!(ported.ours(&project("gitlab.example.com", Some(8443), "a/b"), None));
        assert!(!ported.ours(&project("gitlab.example.com", None, "a/b"), None));

        // P §8.3: the server counts only when it is not gitlab.com (shared
        // SaaS, D193), whatever `gitlab_server` says (Lane A review L1,
        // orchestrator decision); `pin.own` still makes it own.
        let saas = Trust {
            gitlab_server: Some(("gitlab.com".into(), None)),
            ..Trust::default()
        };
        for l in [
            project("gitlab.com", None, "x/y"),
            project("GitLab.com", None, "x/y"),
            Location::project("gitlab.com:443", "x/y"),
        ] {
            assert!(!saas.ours(&l, None), "{l:?}");
            assert!(!saas.own(&l, None), "{l:?}: third-party");
        }
        let saas_own = Trust {
            own_extra: vec![entry("gitlab.com/x")],
            ..saas.clone()
        };
        let l = project("gitlab.com", None, "x/y");
        assert!(saas_own.own(&l, None) && !saas_own.ours(&l, None));

        let none = Trust::default();
        assert!(!none.ours(&project("gitlab.example.com", None, "a/b"), None));
        assert!(!none.ours(&project("gitlab.com", None, "a/b"), None));
    }

    /// PT-C20 core.
    #[test]
    fn pin_own_is_own_not_ours() {
        let t = Trust {
            own_extra: vec![entry("registry.example.com/team")],
            ..Trust::default()
        };
        let l = registry("registry.example.com", None, "team/app");
        assert!(t.own(&l, None));
        assert!(!t.ours(&l, None));
        assert!(!t.own(&registry("registry.example.com", None, "other/app"), None));
    }

    /// PT-C20 core, projects (P §8.3 l.1127–1129, PD45; D191 amended by
    /// Lane A review M3): a `pin.own` entry also makes GitLab projects own
    /// (components, includes on a repository-added host) — same host/port
    /// rule, the project path compared lowercased — and never ours; a
    /// `trusted-registries` entry still names registries only.
    #[test]
    fn pin_own_names_gitlab_projects() {
        let t = Trust {
            own_extra: vec![entry("gitlab.other.example"), entry("git.example.com/acme")],
            ..Trust::default()
        };
        for l in [
            project("gitlab.other.example", None, "x/y"),
            project("GitLab.Other.example", Some(8443), "x/y"),
            project("git.example.com", None, "acme/lib"),
            project("git.example.com", None, "Acme/Sub/Lib"),
            registry("git.example.com", None, "acme/app"),
        ] {
            assert!(t.own(&l, None), "{l:?}");
            assert!(!t.ours(&l, None), "{l:?}: pin.own is never ours");
        }
        for l in [
            project("gitlab.com", None, "x/y"),
            project("git.example.com", None, "acme-evil/lib"),
            project("git.example.com", None, "other/acme"),
        ] {
            assert!(!t.own(&l, None), "{l:?}");
        }

        let ported = Trust {
            own_extra: vec![entry("gitlab.other.example:8443")],
            ..Trust::default()
        };
        assert!(ported.own(&project("gitlab.other.example", Some(8443), "x/y"), None));
        assert!(!ported.own(&project("gitlab.other.example", None, "x/y"), None));

        let trusted = Trust {
            registries: vec![entry("gitlab.other.example")],
            ..Trust::default()
        };
        let l = project("gitlab.other.example", None, "x/y");
        assert!(!trusted.own(&l, None) && !trusted.ours(&l, None), "D191");
    }

    /// ∀ l, d: ours(l, d) ⇒ own(l, d).
    #[test]
    fn ours_implies_own() {
        let trusts = [
            Trust::default(),
            Trust {
                registries: vec![entry("registry.example.com/team")],
                gitlab_registry: true,
                gitlab_server: Some(("gitlab.example.com".into(), None)),
                own_extra: vec![entry("docker.io/myorg")],
            },
            Trust {
                own_extra: vec![entry("registry.example.com")],
                ..Trust::default()
            },
        ];
        let derived = [
            None,
            Some(entry("registry.gitlab.example.com/grp/app")),
            Some(entry("registry.gitlab.com/g/p")),
        ];
        let mut locations = Vec::new();
        for host in [
            "registry.example.com",
            "registry.gitlab.example.com",
            "registry.gitlab.com",
            "gitlab.example.com",
            "docker.io",
        ] {
            for port in [None, Some(5050)] {
                for path in ["team/app", "grp/app", "g/p", "myorg/x", "other/x"] {
                    locations.push(registry(host, port, path));
                    locations.push(project(host, port, path));
                }
            }
        }
        let mut ours = 0;
        for t in &trusts {
            for d in &derived {
                for l in &locations {
                    if t.ours(l, d.as_ref()) {
                        ours += 1;
                        assert!(t.own(l, d.as_ref()), "{t:?} {d:?} {l:?}");
                    }
                }
            }
        }
        assert!(ours > 0, "the grid has ours locations");
    }
}

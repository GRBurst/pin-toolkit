//! The derived own registry path of a project (P §11.2 steps 1–4, §9.9,
//! §9.11; D195): pure, from the origin, the CI variables, the global
//! `[hosts]` inputs and the remote-read gates. The one projects-API read
//! (step 3) is the caller's: [`OwnPath::Ask`] says where and for what.

use std::collections::BTreeMap;

use super::{ProjectPath, RegistryPrefix, RemoteReads};
use crate::git::Remote;
use crate::registry_host::{HostName, PUBLIC_GITLAB, PUBLIC_GITLAB_REGISTRY, host_key};

/// The GitLab CI variables the derivation reads (step 2), from the
/// toolkit's env map: pin-core reads no environment. `CI_REGISTRY` is not
/// read (D192).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CiVars {
    /// `GITLAB_CI == "true"`.
    pub gitlab_ci: bool,
    pub project_path: Option<String>,
    pub server_host: Option<String>,
    pub registry_image: Option<String>,
}

impl CiVars {
    /// Empty values count as unset.
    pub fn from_vars(vars: &BTreeMap<String, String>) -> Self {
        let set = |k: &str| vars.get(k).filter(|v| !v.is_empty()).cloned();
        Self {
            gitlab_ci: vars.get("GITLAB_CI").is_some_and(|v| v == "true"),
            project_path: set("CI_PROJECT_PATH"),
            server_host: set("CI_SERVER_HOST"),
            registry_image: set("CI_REGISTRY_IMAGE"),
        }
    }

    /// Step 2: in GitLab CI for this project on this server, its
    /// `CI_REGISTRY_IMAGE` (`CI_SERVER_HOST` has no port: the origin's host
    /// is compared without one).
    fn registry_image_of(&self, origin: &Remote, project: &ProjectPath) -> Option<&str> {
        let same_project = self
            .project_path
            .as_deref()
            .is_some_and(|p| p.eq_ignore_ascii_case(project.as_str()));
        let same_server = self
            .server_host
            .as_deref()
            .and_then(host_key)
            .is_some_and(|h| h == origin.host);
        (self.gitlab_ci && same_project && same_server)
            .then_some(self.registry_image.as_deref())
            .flatten()
    }
}

/// Everything [`derive_own_path`] decides by (§F.8). Map keys are
/// `host_key` forms; `bound` maps them to the `[hosts]` key as stored.
#[derive(Debug, Clone, Default)]
pub struct OwnPathInputs {
    pub origin: Option<Remote>,
    /// The primary GitLab host as configured.
    pub primary: String,
    pub ci: CiVars,
    /// Global `[hosts."h"] registry` (step 2b).
    pub registry_of: BTreeMap<String, HostName>,
    /// Hosts bound in the global `[hosts]` (by `token-env` or `registry`).
    pub bound: BTreeMap<String, String>,
    pub remote_reads: RemoteReads,
    /// `own-path-api` (§9.9).
    pub own_path_api: bool,
    /// The projects-API read is compiled in (D213).
    pub api_built: bool,
}

/// The derivation's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnPath {
    /// Known offline; `from` names the step (`-v` note).
    Known {
        prefix: RegistryPrefix,
        from: &'static str,
    },
    /// Step 3: ask the projects API at `addr` (the configured address) for
    /// `project`.
    Ask { addr: String, project: ProjectPath },
    /// No derived path; `warn`: a warning, else a `-v` note.
    Unknown { reason: String, warn: bool },
}

/// The derived own registry path, in the order of D195.
pub fn derive_own_path(i: &OwnPathInputs) -> OwnPath {
    let Some(origin) = &i.origin else {
        return unknown("no origin remote", true);
    };
    let Some(project) = ProjectPath::parse(&origin.path) else {
        return unknown("invalid project path", false);
    };
    let key = origin_key(origin);
    let lower = project.as_str().to_ascii_lowercase();
    if key == PUBLIC_GITLAB {
        return known(format!("{PUBLIC_GITLAB_REGISTRY}/{lower}"), PUBLIC_GITLAB);
    }
    if let Some(image) = i.ci.registry_image_of(origin, &project) {
        return known(image.to_ascii_lowercase(), "CI_REGISTRY_IMAGE");
    }
    if let Some(registry) = i.registry_of.get(&key) {
        return known(format!("{registry}/{lower}"), "[hosts] registry");
    }
    unknown("own-path-api = false", false)
}

/// The origin's `host_key` form (`host[:port]`, `:443` already dropped).
fn origin_key(origin: &Remote) -> String {
    match origin.port {
        Some(p) => format!("{}:{p}", origin.host),
        None => origin.host.clone(),
    }
}

/// A derived prefix is known only as a valid registry path (L11).
fn known(prefix: String, from: &'static str) -> OwnPath {
    match RegistryPrefix::parse_entry(&prefix) {
        Ok(prefix) if prefix.path.is_some() => OwnPath::Known { prefix, from },
        _ => unknown(format!("{from} is not a registry path"), true),
    }
}

fn unknown(reason: impl Into<String>, warn: bool) -> OwnPath {
    OwnPath::Unknown {
        reason: reason.into(),
        warn,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::parse_remote_url;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn origin(url: &str) -> Option<Remote> {
        Some(parse_remote_url(url).unwrap_or_else(|| panic!("{url} parses")))
    }

    fn known(prefix: &str, from: &'static str) -> OwnPath {
        OwnPath::Known {
            prefix: RegistryPrefix::parse_entry(prefix).unwrap(),
            from,
        }
    }

    fn unknown(reason: &str, warn: bool) -> OwnPath {
        OwnPath::Unknown {
            reason: reason.into(),
            warn,
        }
    }

    fn inputs(url: &str) -> OwnPathInputs {
        OwnPathInputs {
            origin: origin(url),
            primary: "gitlab.example.com".into(),
            ..OwnPathInputs::default()
        }
    }

    fn ci(project: &str, server: &str, image: &str) -> CiVars {
        CiVars::from_vars(&vars(&[
            ("GITLAB_CI", "true"),
            ("CI_PROJECT_PATH", project),
            ("CI_SERVER_HOST", server),
            ("CI_REGISTRY_IMAGE", image),
        ]))
    }

    #[test]
    fn ci_vars_from_map() {
        let all = ci(
            "group/app",
            "gitlab.example.com",
            "registry.example.com/group/app",
        );
        assert_eq!(
            all,
            CiVars {
                gitlab_ci: true,
                project_path: Some("group/app".into()),
                server_host: Some("gitlab.example.com".into()),
                registry_image: Some("registry.example.com/group/app".into()),
            }
        );
        assert!(!CiVars::from_vars(&vars(&[("GITLAB_CI", "1")])).gitlab_ci);
        assert_eq!(CiVars::from_vars(&vars(&[])), CiVars::default());
        let empty = CiVars::from_vars(&vars(&[
            ("GITLAB_CI", "true"),
            ("CI_PROJECT_PATH", ""),
            ("CI_SERVER_HOST", ""),
            ("CI_REGISTRY_IMAGE", ""),
        ]));
        assert_eq!(
            empty,
            CiVars {
                gitlab_ci: true,
                ..CiVars::default()
            }
        );
    }

    /// PT-C12 offline rows.
    #[test]
    fn derived_own_path_offline() {
        assert_eq!(
            derive_own_path(&inputs("https://gitlab.com/G/P.git")),
            known("registry.gitlab.com/g/p", "gitlab.com")
        );

        let in_ci = OwnPathInputs {
            ci: ci(
                "group/app",
                "GitLab.Example.com",
                "Registry.Example.com:5050/Group/App",
            ),
            ..inputs("https://gitlab.example.com/Group/App.git")
        };
        assert_eq!(
            derive_own_path(&in_ci),
            known("registry.example.com:5050/group/app", "CI_REGISTRY_IMAGE")
        );

        let other_server = OwnPathInputs {
            ci: ci(
                "group/app",
                "gitlab.other.example",
                "registry.example.com/group/app",
            ),
            ..inputs("https://gitlab.example.com/Group/App.git")
        };
        assert!(
            !matches!(derive_own_path(&other_server), OwnPath::Known { .. }),
            "CI_SERVER_HOST must be the origin host"
        );

        let other_project = OwnPathInputs {
            ci: ci(
                "group/other",
                "gitlab.example.com",
                "registry.example.com/group/other",
            ),
            ..inputs("https://gitlab.example.com/Group/App.git")
        };
        assert!(!matches!(
            derive_own_path(&other_project),
            OwnPath::Known { .. }
        ));

        let not_ci = OwnPathInputs {
            ci: CiVars {
                gitlab_ci: false,
                ..ci(
                    "group/app",
                    "gitlab.example.com",
                    "registry.example.com/group/app",
                )
            },
            ..inputs("https://gitlab.example.com/Group/App.git")
        };
        assert!(!matches!(derive_own_path(&not_ci), OwnPath::Known { .. }));

        let public_image = OwnPathInputs {
            ci: ci("group/app", "gitlab.example.com", "docker.io"),
            ..inputs("https://gitlab.example.com/Group/App.git")
        };
        assert_eq!(
            derive_own_path(&public_image),
            unknown("CI_REGISTRY_IMAGE is not a registry path", true)
        );

        let no_origin = OwnPathInputs {
            origin: None,
            ..inputs("https://gitlab.example.com/g/a")
        };
        assert_eq!(
            derive_own_path(&no_origin),
            unknown("no origin remote", true)
        );

        assert_eq!(
            derive_own_path(&inputs("https://gitlab.com/acme/../evil/x")),
            unknown("invalid project path", false)
        );
    }

    /// PT-C24 core.
    #[test]
    fn derived_own_path_registry_key_core() {
        let registry_of = BTreeMap::from([(
            "gitlab.example.com".to_string(),
            HostName::parse("registry.example.com").unwrap(),
        )]);
        for url in [
            "https://gitlab.example.com/Group/App.git",
            "https://gitlab.example.com:443/Group/App",
            "git@gitlab.example.com:Group/App.git",
        ] {
            let i = OwnPathInputs {
                registry_of: registry_of.clone(),
                own_path_api: false,
                ..inputs(url)
            };
            assert_eq!(
                derive_own_path(&i),
                known("registry.example.com/group/app", "[hosts] registry"),
                "{url}"
            );
        }
        let other_port = OwnPathInputs {
            registry_of,
            ..inputs("https://gitlab.example.com:8443/Group/App")
        };
        assert!(!matches!(
            derive_own_path(&other_port),
            OwnPath::Known { .. }
        ));
    }
}

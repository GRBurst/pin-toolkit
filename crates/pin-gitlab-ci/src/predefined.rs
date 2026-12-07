//! The §6.5 predefined values, derived offline from project facts; never from the CI environment (VD21–VD23, VD60, VD72).

use pin_core::git::Remote;
use pin_core::report::{ReasonClass, Skip};

use crate::vars::Computed;

/// §6.5's inputs, named after V §5.3 `ProjectEnv` (D319). V1d fills it.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The origin remote, as `pin_core::git` parses it.
    pub origin: Option<Remote>,
    /// The primary GitLab host, `host[:port]`.
    pub gitlab_primary: String,
    pub gitlab_explicit: bool,
    /// `host[:port]` entries in config order (D339).
    pub gitlab_hosts: Vec<String>,
    /// `Ctx::own_registry_path()`; `None` = not looked up.
    pub registry_image: Option<Result<String, String>>,
}

/// A server entry: `host` and the explicit port (`None` = 443).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Server {
    host: String,
    port: Option<u16>,
}

impl Server {
    fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(443)
    }

    /// `host` or `host:port` (the port only when set).
    fn fqdn(&self) -> String {
        match self.port {
            Some(p) => format!("{}:{p}", self.host),
            None => self.host.clone(),
        }
    }

    fn url(&self) -> String {
        format!("https://{}", self.fqdn())
    }

    /// `host:port` with the default port written out (dependency proxy).
    fn host_port(&self) -> String {
        format!("{}:{}", self.host, self.port_or_default())
    }
}

/// "h" | "h:443" → (h, None); "h:8443" → (h, Some(8443)).
fn entry(e: &str) -> Server {
    if let Some((host, port)) = e.rsplit_once(':')
        && let Ok(p) = port.parse::<u16>()
    {
        return Server {
            host: host.to_owned(),
            port: (p != 443).then_some(p),
        };
    }
    Server {
        host: e.to_owned(),
        port: None,
    }
}

/// D339: the entry for the origin's host (an explicit port beats a bare host,
/// then config order); else the primary, only when it is explicit.
fn server(f: &Facts) -> Result<Server, String> {
    let by_origin = f.origin.as_ref().and_then(|o| {
        f.gitlab_hosts
            .iter()
            .map(|e| entry(e))
            .filter(|s| s.host == o.host)
            .min_by_key(|s| s.port.is_none())
    });
    match by_origin {
        Some(s) => Ok(s),
        None if f.gitlab_explicit => Ok(entry(&f.gitlab_primary)),
        None => Err("GitLab host not configured".into()),
    }
}

fn unknown(name: &str, why: &str) -> Skip {
    Skip::new(
        ReasonClass::UnknownValue,
        format!("${name} cannot be computed here ({why})"),
    )
}

/// Records `name` as `v`, or as the skip that explains why it has no value.
fn put(c: Computed, name: &str, v: Result<String, String>) -> Computed {
    c.with(name, v.map_err(|why| unknown(name, &why)))
}

/// lowercase; every byte outside [0-9a-z] → '-'; first 63 bytes; trim '-' ([W1]).
fn slug(path: &str) -> String {
    let s: String = path
        .to_lowercase()
        .bytes()
        .map(|b| {
            if b.is_ascii_lowercase() || b.is_ascii_digit() {
                char::from(b)
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    s.trim_matches('-').to_owned()
}

/// The origin's path, when the origin is on the server's host.
fn project<'a>(f: &'a Facts, s: &Server) -> Result<&'a str, String> {
    match &f.origin {
        None => Err("no origin remote".into()),
        Some(o) if o.host == s.host => Ok(&o.path),
        Some(_) => Err(format!("origin is not on {}", s.host)),
    }
}

fn project_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

fn namespace(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |(ns, _)| ns)
}

fn root_namespace(p: &str) -> &str {
    p.split('/').next().unwrap_or(p)
}

/// The §6.5 values derived from `f`. Each unknown is a skip with its reason;
/// the run-time switch is on (D321).
pub fn computed(f: &Facts) -> Computed {
    let s = server(f);
    let srv = |v: fn(&Server) -> String| s.as_ref().map(v).map_err(Clone::clone);
    let p = s
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|s| project(f, s).map(|p| p.to_owned()));
    let proj = |v: fn(&str) -> String| p.as_ref().map(|p| v(p)).map_err(Clone::clone);
    let dp = |seg: fn(&str) -> String| {
        p.as_ref().map_err(Clone::clone).and_then(|p| {
            srv(Server::host_port).map(|hp| format!("{hp}/{}/dependency_proxy/containers", seg(p)))
        })
    };
    let mut c = Computed::new();
    c = put(c, "CI_SERVER_HOST", srv(|s| s.host.clone()));
    c = put(
        c,
        "CI_SERVER_PORT",
        srv(|s| s.port_or_default().to_string()),
    );
    c = put(c, "CI_SERVER_PROTOCOL", srv(|_| "https".to_owned()));
    c = put(c, "CI_SERVER_URL", srv(Server::url));
    c = put(c, "CI_SERVER_FQDN", srv(Server::fqdn));
    c = put(c, "CI_API_V4_URL", srv(|s| format!("{}/api/v4", s.url())));
    c = put(c, "CI_DEPENDENCY_PROXY_SERVER", srv(Server::host_port));
    c = put(c, "CI_PROJECT_PATH", proj(|p| p.to_owned()));
    c = put(c, "CI_PROJECT_NAME", proj(|p| project_name(p).to_owned()));
    c = put(c, "CI_PROJECT_NAMESPACE", proj(|p| namespace(p).to_owned()));
    c = put(
        c,
        "CI_PROJECT_ROOT_NAMESPACE",
        proj(|p| root_namespace(p).to_owned()),
    );
    c = put(c, "CI_PROJECT_PATH_SLUG", proj(slug));
    let url = p
        .clone()
        .and_then(|p| srv(Server::url).map(|u| format!("{u}/{p}")));
    c = put(c, "CI_PROJECT_URL", url);
    c = put(
        c,
        "CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX",
        dp(|p| root_namespace(p).to_lowercase()),
    );
    c = put(
        c,
        "CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX",
        dp(|p| namespace(p).to_lowercase()),
    );
    let registry = match &s {
        Err(e) => Err(e.clone()),
        Ok(s) if s.host == "gitlab.com" => Ok("registry.gitlab.com".to_owned()),
        Ok(_) => match &f.registry_image {
            Some(Ok(p)) => Ok(p.split('/').next().unwrap_or(p).to_owned()),
            _ => Err("self-managed registry host".to_owned()),
        },
    };
    let image = match &f.registry_image {
        Some(Ok(p)) => Ok(p.clone()),
        Some(Err(r)) => Err(format!("own registry path unknown ({r})")),
        None => Err("own registry path unknown (not looked up)".to_owned()),
    };
    c = put(c, "CI_REGISTRY", registry);
    c = put(c, "CI_REGISTRY_IMAGE", image);
    c = put(
        c,
        "CI_TEMPLATE_REGISTRY_HOST",
        Ok("registry.gitlab.com".to_owned()),
    );
    c = put(c, "CI_DEFAULT_BRANCH", Err("a project setting".to_owned()));
    c.with_run_time()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            origin: Some(Remote {
                host: "gitlab.example.com".into(),
                port: None,
                path: "Group/Proj".into(),
            }),
            gitlab_primary: "gitlab.example.com".into(),
            gitlab_explicit: true,
            gitlab_hosts: vec!["gitlab.example.com".into()],
            registry_image: Some(Ok("registry.example.com/group/proj".into())),
        }
    }

    fn ok(c: &Computed, name: &str) -> String {
        match c.get(name) {
            Some(Ok(v)) => v,
            other => panic!("{name}: {other:?}"),
        }
    }

    fn err(c: &Computed, name: &str) -> String {
        match c.get(name) {
            Some(Err(s)) => s.text.into_owned(),
            other => panic!("{name}: {other:?}"),
        }
    }

    #[test]
    fn server_values_default_port() {
        let c = computed(&facts());
        assert_eq!(ok(&c, "CI_SERVER_HOST"), "gitlab.example.com");
        assert_eq!(ok(&c, "CI_SERVER_PORT"), "443");
        assert_eq!(ok(&c, "CI_SERVER_PROTOCOL"), "https");
        assert_eq!(ok(&c, "CI_SERVER_URL"), "https://gitlab.example.com");
        assert_eq!(ok(&c, "CI_SERVER_FQDN"), "gitlab.example.com");
        assert_eq!(ok(&c, "CI_API_V4_URL"), "https://gitlab.example.com/api/v4");
        assert_eq!(
            ok(&c, "CI_DEPENDENCY_PROXY_SERVER"),
            "gitlab.example.com:443"
        );
    }

    #[test]
    fn server_values_custom_port() {
        let f = Facts {
            gitlab_hosts: vec!["gitlab.example.com:8443".into()],
            ..facts()
        };
        let c = computed(&f);
        assert_eq!(ok(&c, "CI_SERVER_PORT"), "8443");
        assert_eq!(ok(&c, "CI_SERVER_URL"), "https://gitlab.example.com:8443");
        assert_eq!(ok(&c, "CI_SERVER_FQDN"), "gitlab.example.com:8443");
        assert_eq!(
            ok(&c, "CI_API_V4_URL"),
            "https://gitlab.example.com:8443/api/v4"
        );
        assert_eq!(
            ok(&c, "CI_DEPENDENCY_PROXY_SERVER"),
            "gitlab.example.com:8443"
        );
    }

    #[test]
    fn server_entry_tiebreak() {
        let port_of = |hosts: &[&str]| {
            let f = Facts {
                gitlab_hosts: hosts.iter().map(|h| h.to_string()).collect(),
                ..facts()
            };
            ok(&computed(&f), "CI_SERVER_PORT")
        };
        // D339: an explicit port beats a bare host; then config order.
        assert_eq!(
            port_of(&["gitlab.example.com", "gitlab.example.com:8443"]),
            "8443"
        );
        assert_eq!(
            port_of(&["gitlab.example.com:8443", "gitlab.example.com"]),
            "8443"
        );
        assert_eq!(
            port_of(&["gitlab.example.com:8080", "gitlab.example.com:8443"]),
            "8080"
        );
    }

    #[test]
    fn unknown_server() {
        let f = Facts {
            gitlab_explicit: false,
            gitlab_hosts: vec![],
            ..facts()
        };
        let c = computed(&f);
        assert_eq!(
            err(&c, "CI_SERVER_HOST"),
            "$CI_SERVER_HOST cannot be computed here (GitLab host not configured)"
        );
        assert_eq!(
            err(&c, "CI_SERVER_FQDN"),
            "$CI_SERVER_FQDN cannot be computed here (GitLab host not configured)"
        );

        // The origin on another host: the explicit primary still gives the server rows.
        let other = Facts {
            origin: Some(Remote {
                host: "github.com".into(),
                port: None,
                path: "x/y".into(),
            }),
            ..facts()
        };
        assert_eq!(
            ok(&computed(&other), "CI_SERVER_HOST"),
            "gitlab.example.com"
        );
    }

    fn nested() -> Facts {
        Facts {
            origin: Some(Remote {
                host: "gitlab.example.com".into(),
                port: None,
                path: "Top/Sub/Proj".into(),
            }),
            ..facts()
        }
    }

    #[test]
    fn project_values_nested() {
        let c = computed(&nested());
        assert_eq!(ok(&c, "CI_PROJECT_PATH"), "Top/Sub/Proj");
        assert_eq!(ok(&c, "CI_PROJECT_NAMESPACE"), "Top/Sub");
        assert_eq!(ok(&c, "CI_PROJECT_ROOT_NAMESPACE"), "Top");
        assert_eq!(ok(&c, "CI_PROJECT_NAME"), "Proj");
        assert_eq!(ok(&c, "CI_PROJECT_PATH_SLUG"), "top-sub-proj");
        assert_eq!(
            ok(&c, "CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX"),
            "gitlab.example.com:443/top/dependency_proxy/containers"
        );
        assert_eq!(
            ok(&c, "CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX"),
            "gitlab.example.com:443/top/sub/dependency_proxy/containers"
        );
    }

    #[test]
    fn slug_property() {
        for path in [
            "Group/Proj",
            "A.B/C_D",
            "-x-/y-",
            &format!("{}/b", "a".repeat(70)),
        ] {
            let s = slug(path);
            assert!(s.len() <= 63, "{path}: {s}");
            assert!(
                s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{path}: {s}"
            );
            assert!(!s.starts_with('-') && !s.ends_with('-'), "{path}: {s}");
        }
        assert_eq!(slug("Group/Proj"), "group-proj");
        assert_eq!(slug("A.B/C_D"), "a-b-c-d");
        assert_eq!(slug("-x-/y-"), "x--y");
        let long = format!("{}/b", "a".repeat(70));
        assert_eq!(slug(&long), "a".repeat(63));
    }

    #[test]
    fn url_consistency() {
        for hosts in [vec!["gitlab.example.com"], vec!["gitlab.example.com:8443"]] {
            let f = Facts {
                gitlab_hosts: hosts.iter().map(|h| h.to_string()).collect(),
                ..facts()
            };
            let c = computed(&f);
            let url = ok(&c, "CI_SERVER_URL");
            assert_eq!(url, format!("https://{}", ok(&c, "CI_SERVER_FQDN")));
            assert_eq!(ok(&c, "CI_API_V4_URL"), format!("{url}/api/v4"));
            assert_eq!(
                ok(&c, "CI_PROJECT_URL"),
                format!("{url}/{}", ok(&c, "CI_PROJECT_PATH"))
            );
            assert_eq!(
                ok(&c, "CI_PROJECT_PATH"),
                format!(
                    "{}/{}",
                    ok(&c, "CI_PROJECT_NAMESPACE"),
                    ok(&c, "CI_PROJECT_NAME")
                )
            );
        }
    }

    #[test]
    fn unknown_project() {
        let no_origin = Facts {
            origin: None,
            ..facts()
        };
        let c = computed(&no_origin);
        assert_eq!(
            err(&c, "CI_PROJECT_PATH"),
            "$CI_PROJECT_PATH cannot be computed here (no origin remote)"
        );
        assert_eq!(
            err(&c, "CI_PROJECT_URL"),
            "$CI_PROJECT_URL cannot be computed here (no origin remote)"
        );
        assert_eq!(ok(&c, "CI_SERVER_HOST"), "gitlab.example.com");

        let other = Facts {
            origin: Some(Remote {
                host: "github.com".into(),
                port: None,
                path: "x/y".into(),
            }),
            ..facts()
        };
        let c = computed(&other);
        assert_eq!(
            err(&c, "CI_PROJECT_PATH"),
            "$CI_PROJECT_PATH cannot be computed here (origin is not on gitlab.example.com)"
        );
        assert_eq!(
            err(&c, "CI_PROJECT_URL"),
            "$CI_PROJECT_URL cannot be computed here (origin is not on gitlab.example.com)"
        );
    }

    const TABLE: [&str; 19] = [
        "CI_SERVER_HOST",
        "CI_SERVER_PORT",
        "CI_SERVER_PROTOCOL",
        "CI_SERVER_URL",
        "CI_SERVER_FQDN",
        "CI_API_V4_URL",
        "CI_DEPENDENCY_PROXY_SERVER",
        "CI_TEMPLATE_REGISTRY_HOST",
        "CI_PROJECT_PATH",
        "CI_PROJECT_NAME",
        "CI_PROJECT_NAMESPACE",
        "CI_PROJECT_ROOT_NAMESPACE",
        "CI_PROJECT_PATH_SLUG",
        "CI_PROJECT_URL",
        "CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX",
        "CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX",
        "CI_REGISTRY",
        "CI_REGISTRY_IMAGE",
        "CI_DEFAULT_BRANCH",
    ];

    fn with_registry(r: Option<Result<&str, &str>>) -> Facts {
        Facts {
            registry_image: r.map(|r| r.map(str::to_owned).map_err(str::to_owned)),
            ..facts()
        }
    }

    #[test]
    fn registry_known_self_managed() {
        let c = computed(&with_registry(Some(Ok(
            "registry.example.com:5050/group/proj",
        ))));
        assert_eq!(ok(&c, "CI_REGISTRY"), "registry.example.com:5050");
        assert_eq!(
            ok(&c, "CI_REGISTRY_IMAGE"),
            "registry.example.com:5050/group/proj"
        );

        let c = computed(&facts());
        assert_eq!(ok(&c, "CI_REGISTRY"), "registry.example.com");
        assert_eq!(
            ok(&c, "CI_REGISTRY_IMAGE"),
            "registry.example.com/group/proj"
        );
    }

    #[test]
    fn registry_gitlab_com() {
        let f = Facts {
            origin: Some(Remote {
                host: "gitlab.com".into(),
                port: None,
                path: "g/p".into(),
            }),
            gitlab_primary: "gitlab.com".into(),
            gitlab_hosts: vec!["gitlab.com".into()],
            registry_image: None,
            ..facts()
        };
        let c = computed(&f);
        assert_eq!(ok(&c, "CI_REGISTRY"), "registry.gitlab.com");
        assert_eq!(
            err(&c, "CI_REGISTRY_IMAGE"),
            "$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (not looked up))"
        );
    }

    #[test]
    fn registry_unknown() {
        let c = computed(&with_registry(Some(Err("own-path-api = false"))));
        assert_eq!(
            err(&c, "CI_REGISTRY_IMAGE"),
            "$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false))"
        );
        assert_eq!(
            err(&c, "CI_REGISTRY"),
            "$CI_REGISTRY cannot be computed here (self-managed registry host)"
        );

        let c = computed(&with_registry(None));
        assert_eq!(
            err(&c, "CI_REGISTRY_IMAGE"),
            "$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (not looked up))"
        );
    }

    #[test]
    fn registry_prefix_property() {
        for p in [
            "registry.example.com/group/proj",
            "registry.example.com:5050/group/proj",
            "r.example.com/a",
        ] {
            let c = computed(&with_registry(Some(Ok(p))));
            let host = ok(&c, "CI_REGISTRY");
            assert!(
                ok(&c, "CI_REGISTRY_IMAGE").starts_with(&format!("{host}/")),
                "{p}"
            );
        }
    }

    #[test]
    fn fixed_and_setting() {
        let c = computed(&Facts::default());
        assert_eq!(ok(&c, "CI_TEMPLATE_REGISTRY_HOST"), "registry.gitlab.com");
        assert_eq!(
            err(&c, "CI_DEFAULT_BRANCH"),
            "$CI_DEFAULT_BRANCH cannot be computed here (a project setting)"
        );
        let c = computed(&facts());
        assert_eq!(
            err(&c, "CI_DEFAULT_BRANCH"),
            "$CI_DEFAULT_BRANCH cannot be computed here (a project setting)"
        );
    }

    #[test]
    fn table_is_total() {
        for f in [facts(), Facts::default()] {
            let c = computed(&f);
            for name in TABLE {
                let v = c.get(name);
                let run_time = format!("${name} is set at run time");
                assert!(
                    matches!(&v, Some(Ok(_))) || matches!(&v, Some(Err(s)) if s.text != run_time),
                    "{name}: {v:?}"
                );
            }
            for name in ["CI_COMMIT_SHA", "CI_JOB_ID", "CI_PIPELINE_SOURCE"] {
                assert!(
                    matches!(c.get(name), Some(Err(s)) if s.text == format!("${name} is set at run time")),
                    "{name}"
                );
            }
        }
    }
}

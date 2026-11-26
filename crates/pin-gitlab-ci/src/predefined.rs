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

/// The §6.5 values derived from `f`. Each unknown is a skip with its reason;
/// the run-time switch is on (D321).
pub fn computed(f: &Facts) -> Computed {
    let s = server(f);
    let srv = |v: fn(&Server) -> String| s.as_ref().map(v).map_err(Clone::clone);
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
            Some(Err(s)) => s.text,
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
}

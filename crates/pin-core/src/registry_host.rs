//! Registry host names: one canonical form for credentials, trust and policy.

/// A registry host as keys and lookups compare it: ASCII-lowercased (D99,
/// [`crate::run::normalise_host`]), then the docker.io aliases fold to
/// `docker.io`.
pub fn canonical_host(h: &str) -> String {
    let h = crate::run::normalise_host(h);
    match h.as_str() {
        "index.docker.io" | "registry-1.docker.io" => "docker.io".to_string(),
        _ => h,
    }
}

/// The public GitLab and its registry: never `own` by host, no derived
/// lookup needed (P §11.2).
pub const PUBLIC_GITLAB: &str = "gitlab.com";
/// The registry host of [`PUBLIC_GITLAB`].
pub const PUBLIC_GITLAB_REGISTRY: &str = "registry.gitlab.com";
/// Shared multi-tenant GitLab SaaS hosts: projects are separated only by
/// path, so no remote read to them is allowed by default (P §9.11, PD69).
pub const SHARED_SAAS_HOSTS: &[&str] = &["gitlab.com"];
/// Public registries: a `trusted-registries` or `pin.own` entry for one of
/// these must name a path (P §11.2). Compared after [`canonical_host`];
/// `*.d` matches every host ending in `.d` (PD47). A typo guard, not a
/// security boundary.
pub const PUBLIC_REGISTRIES: &[&str] = &[
    "docker.io",
    "registry.hub.docker.com",
    "ghcr.io",
    "docker.pkg.github.com",
    "quay.io",
    "registry.gitlab.com",
    "gcr.io",
    "*.gcr.io",
    "k8s.gcr.io",
    "*.pkg.dev",
    "public.ecr.aws",
    "mcr.microsoft.com",
    "registry.k8s.io",
    "nvcr.io",
    "cgr.dev",
    "registry.access.redhat.com",
    "registry.redhat.io",
    "docker.elastic.co",
    "lscr.io",
];

/// A validated `host[:port]`: the host lowercased, the default port `:443`
/// dropped. No scheme, path, userinfo or wildcard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostName {
    host: String,
    port: Option<u16>,
}

impl HostName {
    /// `None` unless `s` is a bare `host[:port]` (letters, digits, `.`, `-`
    /// or a bracketed IPv6 literal; port 1..=65535).
    pub fn parse(s: &str) -> Option<Self> {
        let (host, port) = split_host_port(s)?;
        let port = match port {
            None => None,
            Some(p) => Some(parse_port(p)?),
        };
        Some(Self {
            host,
            port: port.filter(|&p| p != 443),
        })
    }

    /// The lowercased host (an IPv6 literal keeps its brackets).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port, `None` for no port or `:443`.
    pub fn port(&self) -> Option<u16> {
        self.port
    }
}

/// The lowercased host and the raw port text of `s`; the host is a DNS name
/// or a bracketed IPv6 literal.
fn split_host_port(s: &str) -> Option<(String, Option<&str>)> {
    if let Some(rest) = s.strip_prefix('[') {
        let (inner, after) = rest.split_once(']')?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        let literal = !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
        return literal.then(|| (format!("[{}]", inner.to_ascii_lowercase()), port));
    }
    let (host, port) = match s.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (s, None),
    };
    valid_dns_host(host).then(|| (host.to_ascii_lowercase(), port))
}

fn valid_dns_host(h: &str) -> bool {
    !h.is_empty()
        && !h.starts_with(['.', '-'])
        && !h.ends_with(['.', '-'])
        && !h.contains("..")
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn parse_port(p: &str) -> Option<u16> {
    if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    p.parse::<u16>().ok().filter(|&n| n > 0)
}

impl std::fmt::Display for HostName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.port {
            Some(p) => write!(f, "{}:{p}", self.host),
            None => f.write_str(&self.host),
        }
    }
}

/// The [`PUBLIC_REGISTRIES`] entry `canonical` falls under: an exact entry,
/// else a `*.d` entry whose domain `canonical` ends in.
pub fn public_match(canonical: &str) -> Option<&'static str> {
    PUBLIC_REGISTRIES
        .iter()
        .copied()
        .find(|&e| e == canonical)
        .or_else(|| {
            PUBLIC_REGISTRIES.iter().copied().find(|e| {
                e.strip_prefix("*")
                    .is_some_and(|domain| canonical.ends_with(domain))
            })
        })
}

/// The one comparison form of a host: `HostName::parse(s)?.to_string()`
/// (lowercase, `:443` dropped) for the primary, the origin, `[hosts]` keys
/// and remote reads (D211).
pub fn host_key(s: &str) -> Option<String> {
    Some(HostName::parse(s)?.to_string())
}

/// Whether `host` is a shared multi-tenant SaaS host
/// ([`SHARED_SAAS_HOSTS`]), compared through [`HostName`].
pub fn is_shared_saas(host: &str) -> bool {
    host_key(host).is_some_and(|k| SHARED_SAAS_HOSTS.contains(&k.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_host_table() {
        for h in ["index.docker.io", "registry-1.docker.io", "docker.io"] {
            assert_eq!(canonical_host(h), "docker.io", "{h}");
        }
        for h in ["ghcr.io", "h:5000"] {
            assert_eq!(canonical_host(h), h);
        }
    }

    fn name(s: &str) -> (String, Option<u16>) {
        let h = HostName::parse(s).unwrap_or_else(|| panic!("{s} must parse"));
        (h.host().to_string(), h.port())
    }

    /// §G.1.
    #[test]
    fn host_name_parse() {
        assert_eq!(
            name("Registry.Example.com"),
            ("registry.example.com".into(), None)
        );
        assert_eq!(name("r.example.com:443"), ("r.example.com".into(), None));
        assert_eq!(name("GITLAB.COM:443"), ("gitlab.com".into(), None));
        assert_eq!(
            name("r.example.com:5050"),
            ("r.example.com".into(), Some(5050))
        );
        assert_eq!(name("[::1]:5000"), ("[::1]".into(), Some(5000)));
        assert_eq!(
            HostName::parse("r.example.com:5050").unwrap().to_string(),
            "r.example.com:5050"
        );
        assert_eq!(
            HostName::parse("R.example.com:443").unwrap().to_string(),
            "r.example.com"
        );
        for bad in [
            "https://r.example.com",
            "r.example.com/x",
            "u:p@r.example.com",
            "",
            " r.example.com",
            "r.example.com:0",
            "r.example.com:70000",
            "-r.example.com",
            "r..example.com",
            "r.example.com.",
            "*.example.com",
            "r.example.com:",
            "r.example.com:80x",
            "[::1",
            "[xyz]:5000",
        ] {
            assert!(HostName::parse(bad).is_none(), "{bad:?}");
        }
    }

    /// §G.2.
    #[test]
    fn public_match_table() {
        for (h, e) in [
            ("docker.io", "docker.io"),
            ("registry.hub.docker.com", "registry.hub.docker.com"),
            ("gcr.io", "gcr.io"),
            ("eu.gcr.io", "*.gcr.io"),
            ("europe-docker.pkg.dev", "*.pkg.dev"),
            ("cgr.dev", "cgr.dev"),
            ("lscr.io", "lscr.io"),
            ("registry.gitlab.com", "registry.gitlab.com"),
        ] {
            assert_eq!(public_match(h), Some(e), "{h}");
        }
        for h in [
            "gcr.io.evil.example",
            "myorg.azurecr.io",
            "pkg.dev.example",
            "registry.example.com",
            "pkg.dev",
        ] {
            assert_eq!(public_match(h), None, "{h}");
        }
    }

    #[test]
    fn public_registries_has_the_nineteen_entries() {
        assert_eq!(PUBLIC_REGISTRIES.len(), 19);
        assert_eq!(PUBLIC_REGISTRIES[0], "docker.io");
        assert_eq!(PUBLIC_REGISTRIES[18], "lscr.io");
    }

    /// Property over the list: a `*.x` entry matches `a.x` but not `x`;
    /// an exact entry matches itself (also when a suffix entry covers it).
    #[test]
    fn public_match_is_total_over_the_list() {
        for &e in PUBLIC_REGISTRIES {
            match e.strip_prefix("*.") {
                Some(x) => {
                    assert_eq!(public_match(&format!("a.{x}")), Some(e), "{e}");
                    assert_ne!(public_match(x), Some(e), "{e}");
                }
                None => assert_eq!(public_match(e), Some(e), "{e}"),
            }
        }
    }

    #[test]
    fn shared_saas() {
        for yes in [
            "gitlab.com",
            "GitLab.com",
            "gitlab.com:443",
            "GITLAB.COM:443",
        ] {
            assert!(is_shared_saas(yes), "{yes}");
        }
        for no in [
            "gitlab.com:8443",
            "gitlab.example.com",
            "tenant.gitlab-dedicated.com",
            "",
            "https://gitlab.com",
        ] {
            assert!(!is_shared_saas(no), "{no}");
        }
    }

    #[test]
    fn host_key_forms() {
        assert_eq!(host_key("H.example:443").as_deref(), Some("h.example"));
        assert_eq!(
            host_key("h.example:8443").as_deref(),
            Some("h.example:8443")
        );
        assert_eq!(host_key("https://h.example"), None);
    }
}

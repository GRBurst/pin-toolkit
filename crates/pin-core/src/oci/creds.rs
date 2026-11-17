//! Docker/OCI credential sources (design §6): the tiers of auth files,
//! key normalisation, the docker.io aliases and the repository-path
//! candidates. `Creds`, `HostCreds` and `entry_to_creds` stay in
//! `registry.rs` (small diff).

/// A normalised `auths` / `credHelpers` key (design §6.1).
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// A registry host (with its port), docker.io aliases folded.
    Host(String),
    /// A repository path `host/a/b`, host canonical.
    Repo(String),
}

/// The docker.io aliases fold to `docker.io`; every other host is
/// unchanged.
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
pub(crate) fn canonical_host(h: &str) -> &str {
    match h {
        "index.docker.io" | "registry-1.docker.io" => "docker.io",
        _ => h,
    }
}

/// One function for `auths` and `credHelpers` keys, after
/// containers/image `normalizeAuthFileKey` (design §6.1).
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
pub(crate) fn normalise_key(raw: &str) -> Key {
    // 1. A scheme makes a host key: the part before the first `/`.
    if let Some(rest) = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
    {
        let host = rest.split('/').next().unwrap_or(rest);
        return Key::Host(canonical_host(host).to_string());
    }
    // 2. The legacy docker.io spelling without a scheme: `<alias>/v1`.
    let key = raw.trim_end_matches('/');
    if let Some(alias) = key.strip_suffix("/v1")
        && canonical_host(alias) == "docker.io"
    {
        return Key::Host("docker.io".to_string());
    }
    // 3. A `/` makes a repository-path key; 4. else a host key.
    match key.split_once('/') {
        Some((first, rest)) => Key::Repo(format!("{}/{rest}", canonical_host(first))),
        None => Key::Host(canonical_host(key).to_string()),
    }
}

/// Repository-path candidates for `host/repo`, longest path-segment
/// prefix first: `h`, `a/b/c` -> `h/a/b/c`, `h/a/b`, `h/a`.
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
pub(crate) fn repo_candidates(host: &str, repo: &str) -> Vec<String> {
    if repo.is_empty() {
        return Vec::new();
    }
    let segments: Vec<&str> = repo.split('/').collect();
    (1..=segments.len())
        .rev()
        .map(|n| format!("{host}/{}", segments[..n].join("/")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(h: &str) -> Key {
        Key::Host(h.to_string())
    }

    fn repo(r: &str) -> Key {
        Key::Repo(r.to_string())
    }

    #[test]
    fn normalise_key_table() {
        let table = [
            ("https://index.docker.io/v1/", host("docker.io")),
            ("index.docker.io/v1/", host("docker.io")),
            ("docker.io/v1", host("docker.io")),
            ("registry-1.docker.io", host("docker.io")),
            ("docker.io", host("docker.io")),
            ("https://h/some/path", host("h")),
            ("http://h", host("h")),
            ("h", host("h")),
            ("h:5000", host("h:5000")),
            ("h/ns/repo/", repo("h/ns/repo")),
            ("index.docker.io/library/x", repo("docker.io/library/x")),
            ("localhost:5000/ns", repo("localhost:5000/ns")),
        ];
        for (raw, want) in table {
            assert_eq!(normalise_key(raw), want, "{raw}");
        }
    }

    #[test]
    fn canonical_host_table() {
        for h in ["index.docker.io", "registry-1.docker.io", "docker.io"] {
            assert_eq!(canonical_host(h), "docker.io", "{h}");
        }
        for h in ["ghcr.io", "h:5000"] {
            assert_eq!(canonical_host(h), h);
        }
    }

    #[test]
    fn repo_candidates_longest_first() {
        assert_eq!(
            repo_candidates("h", "a/b/c"),
            ["h/a/b/c", "h/a/b", "h/a"].map(String::from)
        );
        let teamx = repo_candidates("h", "teamx/app");
        assert_eq!(teamx, ["h/teamx/app", "h/teamx"].map(String::from));
        assert!(!teamx.contains(&"h/team".to_string()), "segment boundary");
    }
}

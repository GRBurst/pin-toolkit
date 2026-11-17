//! Docker/OCI credential sources (design §6): the tiers of auth files,
//! key normalisation, the docker.io aliases and the repository-path
//! candidates. `Creds`, `HostCreds` and `entry_to_creds` stay in
//! `registry.rs` (small diff).

use std::path::{Path, PathBuf};

use crate::run::CredLocations;

/// Credential tiers (design §6.1): T1 per-host env, T2 explicitly named
/// files, T3 default files.
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    T1,
    T2,
    T3,
}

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

/// The auth files to read, in tier order, as `(tier, label, path)`
/// (design §6.1). Pure: no file is touched. A relative or empty location
/// is never a candidate; a set `DOCKER_CONFIG` hides `~/.docker`, even a
/// relative one.
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
pub(crate) fn auth_file_candidates(
    home: Option<&Path>,
    loc: &CredLocations,
) -> Vec<(Tier, String, PathBuf)> {
    fn absolute(p: &Option<PathBuf>) -> Option<&Path> {
        p.as_deref().filter(|p| p.is_absolute())
    }
    fn entry(tier: Tier, path: PathBuf) -> (Tier, String, PathBuf) {
        (tier, path.display().to_string(), path)
    }
    let mut out = Vec::new();
    if let Some(f) = absolute(&loc.registry_auth_file) {
        let label = format!("$REGISTRY_AUTH_FILE {}", f.display());
        out.push((Tier::T2, label, f.to_path_buf()));
    }
    if let Some(d) = absolute(&loc.docker_config) {
        out.push(entry(Tier::T2, d.join("config.json")));
    }
    if let Some(d) = absolute(&loc.xdg_runtime_dir) {
        out.push(entry(Tier::T3, d.join("containers").join("auth.json")));
    }
    let config_home = absolute(&loc.xdg_config_home)
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".config")));
    if let Some(d) = config_home {
        out.push(entry(Tier::T3, d.join("containers").join("auth.json")));
    }
    let docker_config_set = loc
        .docker_config
        .as_deref()
        .is_some_and(|d| !d.as_os_str().is_empty());
    if !docker_config_set && let Some(h) = home {
        out.push(entry(Tier::T3, h.join(".docker").join("config.json")));
    }
    out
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

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    fn files(home: Option<&str>, loc: &CredLocations) -> Vec<(Tier, String, PathBuf)> {
        auth_file_candidates(home.map(Path::new), loc)
    }

    fn file(tier: Tier, label: &str, path: &str) -> (Tier, String, PathBuf) {
        (tier, label.to_string(), p(path))
    }

    #[test]
    fn t2_order_registry_auth_file_then_docker_config() {
        let loc = CredLocations {
            registry_auth_file: Some(p("/run/a.json")),
            docker_config: Some(p("/etc/dc")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(Tier::T2, "$REGISTRY_AUTH_FILE /run/a.json", "/run/a.json"),
                file(Tier::T2, "/etc/dc/config.json", "/etc/dc/config.json"),
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
            ]
        );
    }

    #[test]
    fn t3_order_xdg_runtime_then_config_then_docker() {
        let loc = CredLocations {
            xdg_runtime_dir: Some(p("/run/user/1")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(
                    Tier::T3,
                    "/run/user/1/containers/auth.json",
                    "/run/user/1/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
    }

    #[test]
    fn xdg_config_home_replaces_dot_config() {
        let loc = CredLocations {
            xdg_config_home: Some(p("/cfg")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(
                    Tier::T3,
                    "/cfg/containers/auth.json",
                    "/cfg/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
    }

    #[test]
    fn docker_config_hides_home_docker() {
        let dot_config = file(
            Tier::T3,
            "/home/u/.config/containers/auth.json",
            "/home/u/.config/containers/auth.json",
        );
        let absolute = CredLocations {
            docker_config: Some(p("/etc/dc")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &absolute),
            [
                file(Tier::T2, "/etc/dc/config.json", "/etc/dc/config.json"),
                dot_config.clone(),
            ]
        );
        let relative = CredLocations {
            docker_config: Some(p("dc")),
            ..CredLocations::default()
        };
        assert_eq!(files(Some("/home/u"), &relative), [dot_config]);
    }

    #[test]
    fn relative_locations_ignored() {
        let loc = CredLocations {
            registry_auth_file: Some(p("a.json")),
            docker_config: Some(p("dc")),
            xdg_runtime_dir: Some(p("run")),
            xdg_config_home: Some(p("cfg")),
            path: Vec::new(),
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [file(
                Tier::T3,
                "/home/u/.config/containers/auth.json",
                "/home/u/.config/containers/auth.json"
            )]
        );
        let empty = CredLocations {
            registry_auth_file: Some(p("")),
            docker_config: Some(p("")),
            xdg_runtime_dir: Some(p("")),
            xdg_config_home: Some(p("")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &empty),
            [
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
        // Without HOME there are no `~` files.
        assert_eq!(files(None, &loc), []);
        assert_eq!(files(None, &CredLocations::default()), []);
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

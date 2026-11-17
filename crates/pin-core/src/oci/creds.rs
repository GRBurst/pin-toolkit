//! Docker/OCI credential sources (design §6): the tiers of auth files,
//! key normalisation, the docker.io aliases and the repository-path
//! candidates. `Creds`, `HostCreds` and `entry_to_creds` stay in
//! `registry.rs` (small diff).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::oci::registry::HostCreds;
use crate::run::CredLocations;

/// Credential tiers (design §6.1): T1 per-host env, T2 explicitly named
/// files, T3 default files.
#[allow(dead_code)] // used from M4a-2 (T1)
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

/// One `auths` entry: the raw key, its normalised form and its
/// credentials (`None` = unusable).
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AuthEntry {
    pub(crate) raw: String,
    pub(crate) key: Key,
    pub(crate) creds: Option<HostCreds>,
}

/// One parsed auth file (design §6.3): `auths` entries in raw-key order,
/// `credHelpers` (host keys only) and `credsStore`.
#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AuthFile {
    pub(crate) tier: Tier,
    pub(crate) label: String,
    pub(crate) entries: Vec<AuthEntry>,
    pub(crate) cred_helpers: BTreeMap<String, String>,
    pub(crate) creds_store: Option<String>,
}

#[cfg_attr(not(test), allow(dead_code))] // used from M4a-2
impl AuthFile {
    /// Parse an auth file's text. A text that does not parse gives the
    /// fixed reason `invalid JSON`, never serde's text (it may quote the
    /// file).
    pub(crate) fn parse(tier: Tier, label: String, text: &str) -> Result<Self, &'static str> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "invalid JSON")?;
        let root = value.as_object().ok_or("invalid JSON")?;
        let object = |name: &str| root.get(name).and_then(serde_json::Value::as_object);
        let mut entries: Vec<AuthEntry> = object("auths")
            .into_iter()
            .flatten()
            .map(|(raw, entry)| AuthEntry {
                raw: raw.clone(),
                key: normalise_key(raw),
                creds: crate::oci::registry::entry_to_creds(entry),
            })
            .collect();
        // serde_json's map is already sorted by key (no `preserve_order`);
        // sorting keeps the raw-key order whatever its features.
        entries.sort_by(|a, b| a.raw.cmp(&b.raw));
        let mut cred_helpers = BTreeMap::new();
        for (raw, helper) in object("credHelpers").into_iter().flatten() {
            if let (Key::Host(host), Some(helper)) = (normalise_key(raw), helper.as_str()) {
                cred_helpers
                    .entry(host)
                    .or_insert_with(|| helper.to_string());
            }
        }
        let creds_store = root
            .get("credsStore")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(Self {
            tier,
            label,
            entries,
            cred_helpers,
            creds_store,
        })
    }

    /// The host `auths` step: today's exact spellings in order, then the
    /// other host keys of `host` in raw-key order. The first present
    /// entry decides; an unusable one yields no credentials (no
    /// fall-through).
    pub(crate) fn host_step(&self, host: &str) -> Option<(&AuthEntry, Option<&HostCreds>)> {
        let host = canonical_host(host);
        let exact = crate::oci::registry::config_keys_for_host(host);
        let by_spelling = exact
            .iter()
            .find_map(|spelling| self.entries.iter().find(|e| &e.raw == spelling));
        let want = Key::Host(host.to_string());
        let entry = by_spelling.or_else(|| self.entries.iter().find(|e| e.key == want))?;
        Some((entry, entry.creds.as_ref()))
    }

    /// The repository-path `auths` step: the longest path-segment prefix
    /// first; an unusable entry is pushed to `skipped` (its raw key) and
    /// the next candidate is tried.
    pub(crate) fn repo_step(
        &self,
        host: &str,
        repo: &str,
        skipped: &mut Vec<String>,
    ) -> Option<(&AuthEntry, &HostCreds)> {
        for candidate in repo_candidates(canonical_host(host), repo) {
            let want = Key::Repo(candidate);
            for entry in self.entries.iter().filter(|e| e.key == want) {
                match &entry.creds {
                    Some(creds) => return Some((entry, creds)),
                    None => skipped.push(entry.raw.clone()),
                }
            }
        }
        None
    }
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

    fn auth_file(text: &str) -> AuthFile {
        AuthFile::parse(Tier::T3, "/f.json".to_string(), text).expect("parses")
    }

    fn basic(user: &str, password: &str) -> HostCreds {
        HostCreds::Basic {
            user: user.to_string(),
            password: password.to_string(),
        }
    }

    fn up(user: &str) -> serde_json::Value {
        serde_json::json!({"username": user, "password": "p"})
    }

    fn host_user(file: &AuthFile, host: &str) -> Option<String> {
        match file.host_step(host)?.1? {
            HostCreds::Basic { user, .. } => Some(user.clone()),
            other => panic!("not Basic: {other:?}"),
        }
    }

    #[test]
    fn host_spelling_order_kept() {
        let hub = auth_file(
            &serde_json::json!({"auths": {
                "docker.io": up("last"),
                "https://index.docker.io/v1/": up("first"),
            }})
            .to_string(),
        );
        assert_eq!(host_user(&hub, "docker.io").as_deref(), Some("first"));
        // The raw text lists the higher raw key first: the order is the
        // raw-key order, not the text order.
        let h = auth_file(
            r#"{"auths": {"https://h/some/path": {"username": "path", "password": "p"},
                          "http://h": {"username": "scheme", "password": "p"}}}"#,
        );
        assert_eq!(host_user(&h, "h").as_deref(), Some("scheme"));
        assert_eq!(
            h.host_step("h").map(|(e, _)| e.raw.as_str()),
            Some("http://h")
        );
    }

    #[test]
    fn host_step_first_present_decides() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "h": {"auth": "%%%"},
                "https://h": up("usable"),
                "http://h": up("other"),
            }})
            .to_string(),
        );
        let (entry, creds) = file.host_step("h").expect("present");
        assert_eq!(entry.raw, "h");
        assert_eq!(creds, None);
    }

    #[test]
    fn explicit_index_docker_io_uses_docker_io_entry() {
        let file = auth_file(
            &serde_json::json!({"auths": {"https://index.docker.io/v1/": up("hub")}}).to_string(),
        );
        assert_eq!(host_user(&file, "index.docker.io").as_deref(), Some("hub"));
        assert_eq!(
            host_user(&file, "registry-1.docker.io").as_deref(),
            Some("hub")
        );
    }

    fn repo_user(file: &AuthFile, host: &str, repo: &str) -> (Option<String>, Vec<String>) {
        let mut skipped = Vec::new();
        let user = file
            .repo_step(host, repo, &mut skipped)
            .map(|(_, c)| match c {
                HostCreds::Basic { user, .. } => user.clone(),
                other => panic!("not Basic: {other:?}"),
            });
        (user, skipped)
    }

    #[test]
    fn repo_path_longest_prefix_wins() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "H": up("host"),
                "H/a": up("a"),
                "H/a/b": up("ab"),
            }})
            .to_string(),
        );
        assert_eq!(repo_user(&file, "H", "a/b/app").0.as_deref(), Some("ab"));
        assert_eq!(repo_user(&file, "H", "a/x").0.as_deref(), Some("a"));
        // The host key is not a repo-path key: the host step owns it.
        assert_eq!(repo_user(&file, "H", "z/app").0, None);
    }

    #[test]
    fn repo_path_segment_boundary() {
        let file = auth_file(&serde_json::json!({"auths": {"h/team": up("team")}}).to_string());
        assert_eq!(repo_user(&file, "h", "teamx/app").0, None);
        assert_eq!(repo_user(&file, "h", "team/app").0.as_deref(), Some("team"));
    }

    #[test]
    fn unusable_repo_entry_falls_through() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "H/a/b": {"auth": "%%%"},
                "H/a": up("a"),
            }})
            .to_string(),
        );
        let (user, skipped) = repo_user(&file, "H", "a/b/app");
        assert_eq!(user.as_deref(), Some("a"));
        assert_eq!(skipped, ["H/a/b"]);
        assert_eq!(
            file.repo_step("H", "a/b/app", &mut Vec::new())
                .map(|(_, c)| c),
            Some(&basic("a", "p"))
        );
    }

    #[test]
    fn cred_helpers_host_keys_only() {
        let file = auth_file(r#"{"credHelpers":{"h":"x","h/ns":"y"}}"#);
        assert_eq!(
            file.cred_helpers,
            BTreeMap::from([("h".to_string(), "x".to_string())])
        );
    }

    #[test]
    fn invalid_json_reason_is_fixed() {
        assert_eq!(
            AuthFile::parse(Tier::T2, "/f".to_string(), "{not json SECRET-VALUE"),
            Err("invalid JSON")
        );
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

use crate::registry_host::HostName;

/// 40-hex lowercase commit SHA (M3 constraint 7): already pinned, accepted
/// as-is without an API call. Shared by the GitLab client and the plugin
/// policy (and, later, github-actions).
pub fn is_commit_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The tail of a ref-not-found error (`{project}:{ref} not found (no tag or
/// branch)`, the GitLab client); the plugin recognises it to explain a
/// comment-derived version (M4b-3, D85).
pub const REF_NOT_FOUND: &str = "not found (no tag or branch)";

/// One tag of a GitLab project's tag list (M4b-2, `GitLabClient::tags`):
/// its name, the commit SHA it points at (`commit.id`) and its creation
/// time (`created_at`, unix seconds; `None` for a lightweight tag or an
/// unparseable date) and its commit's date (`commit.committed_date`, the
/// `pin.release-age-undated = commit-date` fallback, M4b-3 D84; `None` when
/// null, missing or unparseable). Here, not in the crate-private `gitlab`
/// module (D38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub commit: String,
    pub created_unix: Option<i64>,
    pub committed_unix: Option<i64>,
}

/// A parsed origin remote (V VD24): host (lowercased, `:443` dropped),
/// port and project path as written. Userinfo and query are never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

/// The host, port and path of a remote URL: `http(s)://[userinfo@]host[:port]/path`,
/// `ssh://[user@]host[:port]/path` (port dropped) or scp-like
/// `[user@]host:path`. The URL is cut at the first `?` or `#`; the userinfo
/// ends at the last `@` before the host. `None` for local paths, other
/// schemes and an empty host or path.
pub fn parse_remote_url(url: &str) -> Option<Remote> {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let (authority, path, keep_port) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let keep_port = match scheme {
                "http" | "https" => true,
                "ssh" => false,
                _ => return None,
            };
            let (authority, path) = rest.split_once('/')?;
            (authority, path, keep_port)
        }
        None => {
            if url.split_once(':')?.0.contains('/') {
                return None;
            }
            let after_user = url.rsplit_once('@').map_or(url, |(_, h)| h);
            let (authority, path) = after_user.split_once(':')?;
            (authority, path, false)
        }
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let name = HostName::parse(host)?;
    let path = path.strip_prefix('/').unwrap_or(path);
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!path.is_empty()).then(|| Remote {
        host: name.host().to_string(),
        port: name.port().filter(|_| keep_port),
        path: path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_commit_sha_table() {
        let sha = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
        assert!(is_commit_sha(sha));
        assert!(!is_commit_sha(&sha.to_uppercase()));
        assert!(!is_commit_sha(&sha[..39]));
        assert!(!is_commit_sha(&format!("{sha}0")));
        assert!(!is_commit_sha(&format!("g{}", &sha[1..])));
        assert!(!is_commit_sha(""));
    }

    fn remote(host: &str, port: Option<u16>, path: &str) -> Option<Remote> {
        Some(Remote {
            host: host.into(),
            port,
            path: path.into(),
        })
    }

    /// §G.5.
    #[test]
    fn remote_url_forms() {
        for (url, want) in [
            (
                "https://gitlab.example.com/Group/App.git",
                remote("gitlab.example.com", None, "Group/App"),
            ),
            (
                "https://u:tok@GitLab.example.com:8443/g/a",
                remote("gitlab.example.com", Some(8443), "g/a"),
            ),
            (
                "https://gitlab.example.com:443/g/a",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "https://gitlab.example.com/g/a.git?private_token=tok#x",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "https://a@b@gitlab.example.com/g/a",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "ssh://git@gitlab.example.com:2222/g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "git@gitlab.example.com:g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            (
                "http://gitlab.example.com/g/sub/a/",
                remote("gitlab.example.com", None, "g/sub/a"),
            ),
            ("", None),
            ("/srv/g/a", None),
            ("file:///srv/g/a", None),
            ("https://gitlab.example.com/", None),
            ("https://u@/g/a", None),
            ("git://gitlab.example.com/g/a", None),
            ("/srv/u@gitlab.example.com:g/a", None),
        ] {
            assert_eq!(parse_remote_url(url), want, "{url:?}");
        }
        // Property: userinfo and query values never reach the parsed remote.
        for url in [
            "https://seekrituser:seekrittok@gitlab.example.com/g/a.git",
            "https://seekrituser:seekrittok@gitlab.example.com:8443/g/a",
            "https://x@seekrituser:seekrittok@gitlab.example.com/g/a",
            "ssh://seekrituser:seekrittok@gitlab.example.com:2222/g/a.git",
            "seekrituser@gitlab.example.com:g/a.git",
            "seekrituser:seekrittok@gitlab.example.com:g/a.git",
            "https://gitlab.example.com/g/a.git?private_token=seekrittok",
            "https://gitlab.example.com/g/a?private_token=seekrittok#seekrituser",
            "https://seekrituser:seekrittok@gitlab.example.com/g/a?private_token=seekrittok",
        ] {
            let r = parse_remote_url(url).unwrap_or_else(|| panic!("{url} parses"));
            let shown = format!("{r:?}");
            assert!(
                !shown.contains("seekrituser") && !shown.contains("seekrittok"),
                "{url} -> {shown}"
            );
        }
    }
}

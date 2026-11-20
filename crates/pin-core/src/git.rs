use std::path::{Path, PathBuf};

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
/// `[user@]host:path` (split at the first `:`, as git does; `None` when the
/// path holds an `@`). The URL is cut
/// at the first `?` or `#`; the userinfo ends at the last `@` before the
/// host. `None` for local paths, other schemes and an empty host or path.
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
        // scp form like git: `[user@]host` before the first `:` (none when a
        // `/` comes first: a local path), the path after it (Lane A review L2).
        // A path with `@` is refused: git reads `user:pass@host:path` as host
        // `user`, so the path could carry a password.
        None => {
            let (authority, path) = url.split_once(':')?;
            if authority.contains('/') || path.contains('@') {
                return None;
            }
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

/// The `origin` remote of the repository at `root` (V VD24), read from the
/// git config files only (no `git` call): `.git/config`, or for a worktree
/// the common dir behind the `.git` file's `gitdir:` (absolute or relative
/// to `root`) and its `commondir`. No `include`/`insteadOf` handling.
pub fn origin(root: &Path) -> Option<Remote> {
    let config = std::fs::read_to_string(config_dir(root)?.join("config")).ok()?;
    parse_remote_url(&origin_url(&config)?)
}

/// `.git`, or the `gitdir:` of a `.git` file followed by its `commondir`.
fn config_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let text = std::fs::read_to_string(&dot_git).ok()?;
    let gitdir = root.join(text.lines().next()?.strip_prefix("gitdir:")?.trim());
    match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(common) => Some(gitdir.join(common.trim())),
        Err(_) => Some(gitdir),
    }
}

/// The first `url` of the `[remote "origin"]` section (key case-insensitive,
/// value trimmed and unquoted).
fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            in_origin = is_origin_header(header);
        } else if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            return Some(value.to_string());
        }
    }
    None
}

/// `remote "origin"]` (section name case-insensitive, subsection exact).
fn is_origin_header(header: &str) -> bool {
    header
        .trim_end()
        .strip_suffix(']')
        .and_then(|h| h.split_once(char::is_whitespace))
        .is_some_and(|(section, sub)| {
            section.eq_ignore_ascii_case("remote") && sub.trim() == "\"origin\""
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
            // scp form like git (Lane A review L2): split at the first `:`,
            // the user ends at the last `@` before it.
            (
                "a@b@gitlab.example.com:g/a.git",
                remote("gitlab.example.com", None, "g/a"),
            ),
            // An `@` in an scp path is refused (orchestrator decision): git
            // reads `user:pass@host:path` as host `user`, path `pass@…`, so
            // such a path could carry a password.
            ("git@gitlab.example.com:g/a@x.example:b", None),
            ("gitlab.example.com:g/a@1.0", None),
            ("u:p@gitlab.example.com:g/a.git", None),
        ] {
            assert_eq!(parse_remote_url(url), want, "{url:?}");
        }
        // Property: no password (or other userinfo/query) text ends up in
        // any field, whether the URL parses or not.
        for url in [
            "seekrituser:seekrittok@gitlab.example.com:g/a.git",
            "git@gitlab.example.com:seekrituser:seekrittok@g/a.git",
            "seekrituser:seekrittok@seekrituser@gitlab.example.com:g/a",
            "ssh://seekrituser:seekrittok@gitlab.example.com/g/a",
            "http://seekrituser:seekrittok@gitlab.example.com/g/a",
        ] {
            let shown = format!("{:?}", parse_remote_url(url));
            assert!(
                !shown.contains("seekrituser") && !shown.contains("seekrittok"),
                "{url} -> {shown}"
            );
        }
        // Property: userinfo and query values never reach the parsed remote.
        for url in [
            "https://seekrituser:seekrittok@gitlab.example.com/g/a.git",
            "https://seekrituser:seekrittok@gitlab.example.com:8443/g/a",
            "https://x@seekrituser:seekrittok@gitlab.example.com/g/a",
            "ssh://seekrituser:seekrittok@gitlab.example.com:2222/g/a.git",
            "seekrituser@gitlab.example.com:g/a.git",
            "seekrituser@seekrituser@gitlab.example.com:g/a.git",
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

    /// A fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn tmp(tag: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("git-origin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    const ORIGIN: &str = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://gitlab.example.com/Group/App.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";

    #[test]
    fn origin_reads_git_config() {
        let want = remote("gitlab.example.com", None, "Group/App");

        let plain = tmp("plain");
        write(&plain.join(".git/config"), ORIGIN);
        assert_eq!(origin(&plain), want);

        let upstream = tmp("upstream");
        write(
            &upstream.join(".git/config"),
            "[remote \"upstream\"]\n\turl = https://gitlab.example.com/g/a.git\n",
        );
        assert_eq!(origin(&upstream), None);

        let quoted = tmp("quoted");
        write(
            &quoted.join(".git/config"),
            "[Remote \"origin\"]\n\tURL = \"https://gitlab.example.com/Group/App.git\"\n",
        );
        assert_eq!(origin(&quoted), want);

        let relative = tmp("worktree-relative");
        write(&relative.join("main/.git/config"), ORIGIN);
        write(
            &relative.join("main/.git/worktrees/wt/commondir"),
            "../..\n",
        );
        write(
            &relative.join("wt/.git"),
            "gitdir: ../main/.git/worktrees/wt\n",
        );
        assert_eq!(origin(&relative.join("wt")), want);

        let absolute = tmp("worktree-absolute");
        write(&absolute.join("main/.git/config"), ORIGIN);
        write(
            &absolute.join("main/.git/worktrees/wt/commondir"),
            "../..\n",
        );
        let gitdir = absolute.join("main/.git/worktrees/wt");
        write(
            &absolute.join("wt/.git"),
            &format!("gitdir: {}\n", gitdir.display()),
        );
        assert_eq!(origin(&absolute.join("wt")), want);

        // A submodule: `gitdir:` without `commondir` is the config dir.
        let submodule = tmp("submodule");
        write(&submodule.join(".git/modules/sub/config"), ORIGIN);
        write(&submodule.join("sub/.git"), "gitdir: ../.git/modules/sub\n");
        assert_eq!(origin(&submodule.join("sub")), want);

        // The subsection name is case-sensitive: `"Origin"` is another remote.
        let cased = tmp("cased");
        write(
            &cased.join(".git/config"),
            "[remote \"Origin\"]\n\turl = https://gitlab.example.com/g/a.git\n",
        );
        assert_eq!(origin(&cased), None);

        let none = tmp("none");
        assert_eq!(origin(&none), None);

        for dir in [
            plain, upstream, quoted, relative, absolute, submodule, cased, none,
        ] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

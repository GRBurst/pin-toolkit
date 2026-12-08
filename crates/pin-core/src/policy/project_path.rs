//! GitLab project paths for remote reads (P §9.11, rev. 8.3/8.3.1, VD75,
//! PD71): the one parsed value that is matched against the allowed
//! prefixes and URL-encoded into the request, so what is checked is what
//! is sent. No percent-decoding, no globs.

use std::collections::BTreeMap;

use crate::registry_host::host_key;

/// A validated project path: two or more `/`-separated segments (a
/// namespace and the project: GitLab's `/projects/:id` reads a single
/// all-digit segment as a project ID, Lane A review L4, D203), each
/// `[A-Za-z0-9_.-]+` and neither `.` nor `..` (so no `%`, no empty segment,
/// no leading or trailing `/`). Case is kept as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectPath(String);

impl ProjectPath {
    pub fn parse(s: &str) -> Option<Self> {
        (s.contains('/') && s.split('/').all(segment_ok)).then(|| Self(s.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path as one URL path component of the projects API: `/` is
    /// `%2F`.
    pub fn encoded(&self) -> String {
        self.0.replace('/', "%2F")
    }

    fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }
}

/// One path segment: `[A-Za-z0-9_.-]+`, not `.` or `..`.
fn segment_ok(seg: &str) -> bool {
    !matches!(seg, "" | "." | "..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// A `remote-read-paths` entry: whole leading segments, lowercased. A
/// trailing `/` is allowed and means nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPrefix {
    segs: Vec<String>,
}

impl PathPrefix {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.strip_suffix('/').unwrap_or(s);
        s.split('/').all(segment_ok).then(|| Self {
            segs: s.split('/').map(str::to_ascii_lowercase).collect(),
        })
    }

    /// `p` lies at or below this prefix, on whole segments, ASCII
    /// case-insensitive (`acme` covers `acme/app`, not `acme-evil/app`).
    pub fn covers(&self, p: &ProjectPath) -> bool {
        let mut below = p.segments();
        self.segs
            .iter()
            .all(|s| below.next().is_some_and(|t| t.eq_ignore_ascii_case(s)))
    }
}

/// The hosts allowed to receive remote reads and, per host, the project
/// paths they may be made for (`None`: any valid path). Keys are
/// [`host_key`] forms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteReads {
    pub hosts: BTreeMap<String, Option<Vec<PathPrefix>>>,
}

impl RemoteReads {
    /// `host` is allowed at all (compared through [`host_key`]).
    pub fn host_allowed(&self, host: &str) -> bool {
        self.paths_of(host).is_some()
    }

    /// `host` is allowed and, when it lists paths, one of them covers `p`.
    pub fn allows(&self, host: &str, p: &ProjectPath) -> bool {
        self.paths_of(host)
            .is_some_and(|paths| paths.is_none_or(|ps| ps.iter().any(|x| x.covers(p))))
    }

    /// `None`: host not allowed; `Some(None)`: any path; `Some(Some(ps))`.
    fn paths_of(&self, host: &str) -> Option<Option<&[PathPrefix]>> {
        let key = host_key(host)?;
        self.hosts.get(&key).map(|ps| ps.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> ProjectPath {
        ProjectPath::parse(s).unwrap_or_else(|| panic!("{s:?} must parse"))
    }

    fn prefix(s: &str) -> PathPrefix {
        PathPrefix::parse(s).unwrap_or_else(|| panic!("{s:?} must parse"))
    }

    /// §G.4.
    #[test]
    fn project_path_parse() {
        for ok in [
            "acme/app",
            "Group/Sub.x/App_1",
            "a/b",
            "a/b/c-d.e",
            "2024/app",
        ] {
            assert_eq!(path(ok).as_str(), ok);
        }
        for bad in [
            "",
            // One segment: GitLab reads an all-digit one as a project ID;
            // every project has a namespace (Lane A review L4, D203).
            "a",
            "2024",
            "app",
            "/acme",
            "acme/",
            "acme//x",
            "acme/./x",
            "acme/../evil/x",
            "acme/%2E%2E/evil/x",
            "acme/%2Fevil",
            "acme/a b",
            ".",
            "..",
            "acme\\x",
            "acme/x?y",
            "acme/é",
        ] {
            assert_eq!(ProjectPath::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn project_path_encoded() {
        assert_eq!(path("Group/Sub/App").encoded(), "Group%2FSub%2FApp");
        assert_eq!(path("g/app").encoded(), "g%2Fapp");
    }

    /// §G.4.
    #[test]
    fn path_prefix_parse() {
        for ok in ["acme", "acme/", "ACME/", ".config/x", "a/b"] {
            assert!(PathPrefix::parse(ok).is_some(), "{ok:?}");
        }
        for bad in [
            "",
            "/",
            ".",
            "../x",
            "/acme",
            "acme/*",
            "acme//x",
            "acme//",
            "acme/%2F",
            "https://gitlab.com/acme",
        ] {
            assert_eq!(PathPrefix::parse(bad), None, "{bad:?}");
        }
        assert_eq!(prefix("ACME/"), prefix("acme"));
    }

    /// PT-C34 g/h.
    #[test]
    fn prefix_covers() {
        assert!(prefix("acme").covers(&path("acme/x")));
        assert!(prefix("ACME/").covers(&path("acme/x")));
        assert!(prefix("acme").covers(&path("Acme/X/y")));
        assert!(!prefix("acme").covers(&path("acme-evil/x")));
        assert!(prefix("acme/x").covers(&path("acme/x")));
        assert!(prefix("acme/x").covers(&path("acme/x/y")));
        assert!(!prefix("acme/x/y").covers(&path("acme/x")));
        assert!(!prefix("acme/x").covers(&path("acme/xy")));
    }

    fn reads(entries: &[(&str, Option<&[&str]>)]) -> RemoteReads {
        let mut r = RemoteReads::default();
        for (host, paths) in entries {
            r.hosts.insert(
                host.to_string(),
                paths.map(|ps| ps.iter().map(|p| prefix(p)).collect()),
            );
        }
        r
    }

    #[test]
    fn remote_reads_allows() {
        let r = reads(&[
            ("any.example.com", None),
            ("gitlab.example.com", Some(&["acme/"])),
        ]);
        assert!(!r.allows("absent.example.com", &path("acme/x")));
        assert!(!r.host_allowed("absent.example.com"));
        assert!(r.allows("any.example.com", &path("whatever/x")));
        assert!(r.allows("gitlab.example.com", &path("acme/x")));
        assert!(!r.allows("gitlab.example.com", &path("other/x")));
        assert!(
            r.host_allowed("gitlab.example.com"),
            "host yes, path not asked"
        );
        assert!(r.allows("GitLab.Example.com", &path("acme/x")), "host case");
        assert!(
            r.allows("gitlab.example.com:443", &path("acme/x")),
            ":443 ignored"
        );
        assert!(!r.allows("gitlab.example.com:8443", &path("acme/x")));
        assert!(!r.allows("https://gitlab.example.com", &path("acme/x")));
        assert!(!RemoteReads::default().allows("any.example.com", &path("a/b")));
    }
}

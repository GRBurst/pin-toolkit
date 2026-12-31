//! The address of a classic Helm repository, as Chart.yaml writes it.

use std::fmt;

/// An `http` or `https` repository URL without userinfo, query or fragment:
/// safe to show and to use in keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoUrl(reqwest::Url);

/// Why a text is no [`RepoUrl`]. Holds nothing of the text (D125, D737).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoUrlError {
    /// It contains a user name or a password, whatever its scheme.
    UserInfo,
    /// Another scheme, a query, a fragment, no host, or not a URL.
    Unsupported,
}

impl fmt::Display for RepoUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RepoUrlError::UserInfo => "repository URL must not contain credentials",
            RepoUrlError::Unsupported => "unsupported repository URL",
        })
    }
}

/// Without one trailing `/`, so that one repository has one name.
impl fmt::Display for RepoUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url = self.0.as_str();
        f.write_str(url.strip_suffix('/').unwrap_or(url))
    }
}

impl RepoUrl {
    /// `s` as Helm and this client both read it: what a browser would
    /// repair (`https:/h`, `\\`, blanks) is refused.
    pub fn parse(s: &str) -> Result<RepoUrl, RepoUrlError> {
        let (scheme, rest) = s.split_once("://").ok_or(RepoUrlError::Unsupported)?;
        let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
        if authority.contains('@') {
            return Err(RepoUrlError::UserInfo);
        }
        let http = ["http", "https"]
            .iter()
            .any(|h| scheme.eq_ignore_ascii_case(h));
        let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '?' | '#');
        if !http || authority.is_empty() || s.contains(odd) {
            return Err(RepoUrlError::Unsupported);
        }
        reqwest::Url::parse(s)
            .map(RepoUrl)
            .map_err(|_| RepoUrlError::Unsupported)
    }

    /// The URL of `index.yaml`.
    pub(crate) fn index_url(&self) -> reqwest::Url {
        let mut url = self.0.clone();
        url.set_path(&format!("{}/index.yaml", self.path()));
        url
    }

    /// The path without one trailing `/`, as Helm drops it.
    pub(crate) fn path(&self) -> &str {
        let path = self.0.path();
        path.strip_suffix('/').unwrap_or(path)
    }

    /// Lowercase, without the port.
    pub(crate) fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }

    /// `host[:port]` as `[hosts]` keys are compared.
    pub fn host_key(&self) -> String {
        let host = self.host();
        let key = match self.0.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        };
        crate::registry_host::host_key(&key).unwrap_or(key)
    }

    pub fn is_https(&self) -> bool {
        self.0.scheme() == "https"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RepoUrlError::{Unsupported, UserInfo};

    const REJECTED: [(&str, RepoUrlError); 38] = [
        ("https://us3r:s3cr3t@h0st/x", UserInfo),
        ("https://s3cr3t@h0st/x", UserInfo),
        ("https://:s3cr3t@h0st/x", UserInfo),
        ("https://@h0st/x", UserInfo),
        ("http://us3r:s3cr3t@h0st/x", UserInfo),
        ("git+https://us3r:s3cr3t@h0st/x", UserInfo),
        ("oci://us3r:s3cr3t@h0st/x", UserInfo),
        ("ftp://us3r:s3cr3t@h0st/x", UserInfo),
        ("https://us3r:s3cr3t@h0st/x?token=s3cr3t", UserInfo),
        ("https:us3r:s3cr3t@h0st/x", Unsupported),
        // Not parseable as a URL, userinfo or not.
        ("https://us3r:s3cr3t@h0st:99999/x", UserInfo),
        ("https://us3r:s3cr3t@/x", UserInfo),
        ("https://h0st/x?token=s3cr3t", Unsupported),
        ("https://h0st/x?", Unsupported),
        ("https://h0st/x#s3cr3t", Unsupported),
        ("https://h0st/x#", Unsupported),
        ("ftp://h0st/s3cr3t", Unsupported),
        ("git+https://h0st/s3cr3t", Unsupported),
        ("oci://h0st/s3cr3t", Unsupported),
        ("file:///s3cr3t", Unsupported),
        ("us3r:s3cr3t@h0st", Unsupported),
        ("h0st/s3cr3t", Unsupported),
        ("s3cr3t", Unsupported),
        ("", Unsupported),
        ("https://", Unsupported),
        ("https:///s3cr3t", Unsupported),
        ("https:///h0st/s3cr3t", Unsupported),
        ("https:h0st/s3cr3t", Unsupported),
        ("https:/h0st/s3cr3t", Unsupported),
        ("https://h0st:99999/s3cr3t", Unsupported),
        // Browsers read `\` as `/`, Go does not.
        ("https://h0st\\s3cr3t", Unsupported),
        (" https://h0st/s3cr3t", Unsupported),
        ("https://h0st/s3cr3t ", Unsupported),
        ("https://h0st/s3cr3t x", Unsupported),
        ("https://h0st/s3cr3t\u{a0}", Unsupported),
        ("https://h0st/s3cr3t\n", Unsupported),
        ("https://h0\tst/s3cr3t", Unsupported),
        ("https://h0st/s3cr3t\u{7f}", Unsupported),
    ];

    #[test]
    fn repo_url_table() {
        // (written, index URL, host key, https)
        let accepted = [
            ("https://h/x", "https://h/x/index.yaml", "h", true),
            ("https://h/x/", "https://h/x/index.yaml", "h", true),
            // Helm drops one `/` only.
            ("https://h/x//", "https://h/x//index.yaml", "h", true),
            ("https://h", "https://h/index.yaml", "h", true),
            ("http://h:8080", "http://h:8080/index.yaml", "h:8080", false),
            (
                "https://H.Example:443/X",
                "https://h.example/X/index.yaml",
                "h.example",
                true,
            ),
            ("HTTPS://h/x", "https://h/x/index.yaml", "h", true),
            (
                "https://h:8443/a/b",
                "https://h:8443/a/b/index.yaml",
                "h:8443",
                true,
            ),
            (
                "https://[::1]:8443/x",
                "https://[::1]:8443/x/index.yaml",
                "[::1]:8443",
                true,
            ),
            ("https://h/a@b", "https://h/a@b/index.yaml", "h", true),
            ("https://h/a%20b", "https://h/a%20b/index.yaml", "h", true),
        ];
        for (written, index, key, https) in accepted {
            let url = RepoUrl::parse(written).unwrap_or_else(|e| panic!("{written}: {e:?}"));
            assert_eq!(url.index_url().as_str(), index, "{written}");
            assert_eq!(url.host_key(), key, "{written}");
            assert_eq!(url.is_https(), https, "{written}");
        }
        for (written, why) in REJECTED {
            assert_eq!(RepoUrl::parse(written), Err(why), "{written:?}");
        }
    }

    #[test]
    fn repo_url_is_shown_without_its_last_slash() {
        for (written, shown) in [
            ("https://h/x", "https://h/x"),
            ("https://h/x/", "https://h/x"),
            ("https://h/x//", "https://h/x/"),
            ("https://h", "https://h"),
            ("http://H:8080/", "http://h:8080"),
        ] {
            assert_eq!(RepoUrl::parse(written).unwrap().to_string(), shown);
        }
    }

    #[test]
    fn repo_url_error_never_echoes() {
        for (written, _) in REJECTED {
            let e = RepoUrl::parse(written).unwrap_err();
            for text in [e.to_string(), format!("{e:?}")] {
                assert!(!text.is_empty());
                for part in ["us3r", "s3cr3t", "h0st"] {
                    assert!(!text.contains(part), "{written:?} -> {text}");
                }
            }
        }
        assert_eq!(
            UserInfo.to_string(),
            "repository URL must not contain credentials"
        );
        assert_eq!(Unsupported.to_string(), "unsupported repository URL");
    }
}

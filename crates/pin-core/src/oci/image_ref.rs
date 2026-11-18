/// A parsed container image reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    /// `None` | `"docker.io"` | `"ghcr.io"` | `"reg:5000"` ...
    pub host: Option<String>,
    /// As written after the host: `"alpine"`, `"library/alpine"`, `"org/img"`
    pub repo: String,
    /// `None` => `latest`
    pub tag: Option<String>,
    /// `"sha256:<64 hex>"`
    pub digest: Option<String>,
}

impl ImageRef {
    /// Parse a container image reference.
    ///
    /// 1. Reject empty input or any whitespace character.
    /// 2. If the input contains `@`, split at the LAST `@`; the part after must
    ///    start with `sha256:` followed by exactly 64 lowercase hex chars,
    ///    else `Err("invalid digest")`. The part before is parsed as host/repo:tag.
    /// 3. The first `/`-separated component of the remainder is a host iff it
    ///    contains `.` or `:` or equals `localhost`; otherwise host is `None`
    ///    and the component is part of the repo.
    /// 4. Tag: the text after the last `:` that appears after the last `/`,
    ///    else `None`.
    /// 5. Reject an empty repo.
    /// 6. Validate characters against the Docker reference grammar: the
    ///    repository path is lowercase alphanumerics with `._-/` separators,
    ///    the host is `[a-z0-9.-]` with an optional `:port`, the tag is
    ///    `[a-zA-Z0-9._-]`. Shell/YAML interpolation (`$`, `{`, `}`) and
    ///    uppercase repo paths fail here, so callers report them as
    ///    `skipped (unparseable)` instead of trying to resolve them.
    pub fn parse(input: &str) -> Result<ImageRef, String> {
        if input.is_empty() || input.chars().any(char::is_whitespace) {
            return Err("invalid image reference".to_string());
        }

        // 2. Digest: split at the LAST '@'.
        let (ref_part, digest) = match input.rfind('@') {
            Some(at) => {
                let digest = &input[at + 1..];
                if !is_sha256_digest(digest) {
                    return Err("invalid digest".to_string());
                }
                (&input[..at], Some(digest.to_string()))
            }
            None => (input, None),
        };

        // 3. Registry host: first '/'-separated component, iff it looks like a host.
        let (host, rest) = match ref_part.find('/') {
            Some(slash) => {
                let first = &ref_part[..slash];
                if first.contains('.') || first.contains(':') || first == "localhost" {
                    (Some(first.to_string()), &ref_part[slash + 1..])
                } else {
                    (None, ref_part)
                }
            }
            None => (None, ref_part),
        };

        // 4. Tag: text after the last ':' that appears after the last '/'.
        let tag_pos = match rest.rfind(':') {
            Some(colon) if rest.rfind('/').is_none_or(|slash| colon > slash) => Some(colon),
            _ => None,
        };
        let (repo, tag) = match tag_pos {
            Some(colon) => (
                rest[..colon].to_string(),
                Some(rest[colon + 1..].to_string()),
            ),
            None => (rest.to_string(), None),
        };

        // 5. Reject an empty repo.
        if repo.is_empty() {
            return Err("empty repository".to_string());
        }

        // 6. Docker reference grammar: repo path is lowercase alphanumerics
        //    with `._-/` separators; host is [a-z0-9.-] with optional :port;
        //    tag is [a-zA-Z0-9._-]. `$`, `{`, `}` (shell/YAML interpolation)
        //    and uppercase repo paths fail here on purpose.
        let repo_ok = repo
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'/'));
        if !repo_ok {
            return Err("invalid repository".to_string());
        }
        if let Some(tag) = &tag {
            let tag_ok = tag
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-'));
            if !tag_ok {
                return Err("invalid tag".to_string());
            }
        }
        if let Some(host) = &host {
            let (h, port) = match host.rsplit_once(':') {
                Some((h, p)) => (h, Some(p)),
                None => (host.as_str(), None),
            };
            let host_ok = h
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'));
            let port_ok =
                port.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
            if !host_ok || !port_ok {
                return Err("invalid registry host".to_string());
            }
        }

        Ok(ImageRef {
            host,
            repo,
            tag,
            digest,
        })
    }

    /// The registry host, `"docker.io"` when host is `None`.
    pub fn host_str(&self) -> &str {
        self.host.as_deref().unwrap_or("docker.io")
    }

    /// True for Docker Hub: host `None`, `"docker.io"` or `"index.docker.io"`.
    pub fn is_docker_hub(&self) -> bool {
        matches!(
            self.host.as_deref(),
            None | Some("docker.io") | Some("index.docker.io")
        )
    }

    /// The tag, `"latest"` when tag is `None`.
    pub fn effective_tag(&self) -> &str {
        self.tag.as_deref().unwrap_or("latest")
    }

    /// Repo path for the registry API: Docker Hub short names like `"alpine"`
    /// become `"library/alpine"`; anything else is returned as-is.
    pub fn api_repo(&self) -> String {
        if self.is_docker_hub() && !self.repo.contains('/') {
            format!("library/{}", self.repo)
        } else {
            self.repo.clone()
        }
    }

    /// `{host}/{api_repo}:{effective_tag}`, Docker Hub hosts as `docker.io`
    /// (moved-tag rules match it, D81): `alpine` → `docker.io/library/alpine:latest`.
    pub fn canonical(&self) -> String {
        let host = if self.is_docker_hub() {
            "docker.io"
        } else {
            self.host_str()
        };
        format!("{host}/{}:{}", self.api_repo(), self.effective_tag())
    }

    /// URL base key for registry lookups; always `host_str()` for M1.
    pub fn base_url_key(&self) -> &str {
        self.host_str()
    }
}

/// `sha256:` followed by exactly 64 lowercase hex characters: the only
/// digest form read from a file or accepted from a registry (T13 review M2).
pub(crate) fn is_sha256_digest(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// G.3: the full reference moved-tag rules match (D81).
    #[test]
    fn canonical_table() {
        let rows = [
            ("alpine", "docker.io/library/alpine:latest"),
            (
                "alpine:3.20@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "docker.io/library/alpine:3.20",
            ),
            ("docker.io/x/y:1", "docker.io/x/y:1"),
            (
                "index.docker.io/library/alpine:3",
                "docker.io/library/alpine:3",
            ),
            ("ghcr.io/o/i:v1", "ghcr.io/o/i:v1"),
            ("reg:5000/a/b", "reg:5000/a/b:latest"),
        ];
        for (input, want) in rows {
            assert_eq!(ImageRef::parse(input).unwrap().canonical(), want, "{input}");
        }
    }

    #[test]
    fn parse_table() {
        type Case<'a> = (
            &'a str,
            Option<&'a str>,
            &'a str,
            Option<&'a str>,
            Option<&'a str>,
        );
        let cases: &[Case] = &[
            ("alpine", None, "alpine", None, None),
            ("alpine:3.20", None, "alpine", Some("3.20"), None),
            (
                "docker.io/alpine:3.20",
                Some("docker.io"),
                "alpine",
                Some("3.20"),
                None,
            ),
            (
                "library/alpine:3.20",
                None,
                "library/alpine",
                Some("3.20"),
                None,
            ),
            (
                "ghcr.io/org/img:v1",
                Some("ghcr.io"),
                "org/img",
                Some("v1"),
                None,
            ),
            (
                "reg.example.com:5000/a/b:1",
                Some("reg.example.com:5000"),
                "a/b",
                Some("1"),
                None,
            ),
            // Note: brief's `concat!("alpine:3.20@", DIGEST)` does not compile (concat! only
            // accepts literals); inlined the literal instead — identical test input.
            (
                "alpine:3.20@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                None,
                "alpine",
                Some("3.20"),
                Some(DIGEST),
            ),
        ];
        for (input, host, repo, tag, digest) in cases {
            let r = ImageRef::parse(input).unwrap();
            assert_eq!(r.host.as_deref(), *host, "host: {input}");
            assert_eq!(r.repo, *repo, "repo: {input}");
            assert_eq!(r.tag.as_deref(), *tag, "tag: {input}");
            assert_eq!(r.digest.as_deref(), *digest, "digest: {input}");
        }
    }

    #[test]
    fn parse_rejects_garbage() {
        for bad in [
            "",
            "a b",
            "alpine:3.20@notadigest",
            "alpine:3.20@sha256:zzz",
            "@sha256:0000000000000000000000000000000000000000000000000000000000000000",
        ] {
            assert!(ImageRef::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parse_rejects_non_reference_characters() {
        // Values from shell/YAML interpolation and uppercase repo paths can
        // never be Docker image references; they must fail parse so the
        // caller reports `skipped (unparseable)` instead of trying to resolve
        // them (which would 404 and fail the whole run).
        for bad in [
            "${APP_IMAGE}:${CI_COMMIT_SHORT_SHA}",
            "alpine:$TAG",
            "MyRepo/app:1",
            "${REGISTRY}:5000/img:1",
        ] {
            assert!(ImageRef::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn classification() {
        assert!(ImageRef::parse("alpine").unwrap().is_docker_hub());
        assert!(ImageRef::parse("docker.io/x/y:1").unwrap().is_docker_hub());
        assert!(!ImageRef::parse("ghcr.io/x/y:1").unwrap().is_docker_hub());
        assert!(!ImageRef::parse("reg:5000/x/y:1").unwrap().is_docker_hub());
        assert_eq!(
            ImageRef::parse("alpine").unwrap().api_repo(),
            "library/alpine"
        );
        assert_eq!(
            ImageRef::parse("library/alpine").unwrap().api_repo(),
            "library/alpine"
        );
        assert_eq!(ImageRef::parse("org/img").unwrap().api_repo(), "org/img");
        assert_eq!(ImageRef::parse("alpine").unwrap().effective_tag(), "latest");
    }
}

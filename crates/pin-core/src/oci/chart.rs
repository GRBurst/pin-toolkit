//! `oci://` Helm chart references (C5, M7). Pure and ungated like
//! `image_ref`: no registry, no I/O.

use std::cmp::Ordering;
use std::fmt;

use crate::oci::ImageRef;
use crate::oci::image_ref::is_sha256_digest;
use crate::ver::docker;

/// An `oci://` Helm chart reference (C5). `repo` excludes the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartRef {
    pub host: String,
    pub repo: String,
    pub tag: Option<String>,
    pub digest: Option<String>,
}

/// `ChartRef::parse` rejected the text (the policy reports `unparseable reference`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartRefError;

impl ChartRef {
    /// `oci://HOST/REPO[:TAG][@sha256:<64 hex>]`. HOST: `[a-z0-9.-]+(:port)?`
    /// with a `.`, a `:` or `localhost` (the `ImageRef` host grammar: a
    /// mixed-case host would key credentials and memos differently); REPO:
    /// `/`-separated components `[a-z0-9]+([._-][a-z0-9]+)*` (>= 1); TAG:
    /// `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}` (no `+`: Helm maps it to `_`).
    pub fn parse(s: &str) -> Result<ChartRef, ChartRefError> {
        let rest = s.strip_prefix("oci://").ok_or(ChartRefError)?;
        let (rest, digest) = match rest.rfind('@') {
            Some(at) => {
                let d = &rest[at + 1..];
                if !is_sha256_digest(d) {
                    return Err(ChartRefError);
                }
                (&rest[..at], Some(d.to_string()))
            }
            None => (rest, None),
        };
        let (host, path) = rest.split_once('/').ok_or(ChartRefError)?;
        let (repo, tag) = match path.rfind(':') {
            Some(c) if path.rfind('/').is_none_or(|slash| c > slash) => {
                (&path[..c], Some(&path[c + 1..]))
            }
            _ => (path, None),
        };
        if !host_ok(host) || !repo.split('/').all(component_ok) || tag.is_some_and(|t| !tag_ok(t)) {
            return Err(ChartRefError);
        }
        let c = ChartRef {
            host: host.to_string(),
            repo: repo.to_string(),
            tag: tag.map(str::to_string),
            digest,
        };
        // L6: single-component Docker Hub repos get `library/` from `api_repo`; Helm does not.
        if c.image_ref(None).api_repo() != c.repo {
            return Err(ChartRefError);
        }
        Ok(c)
    }

    /// The registry view for requests: `ImageRef { host: Some(host), repo, tag, digest: None }`.
    pub fn image_ref(&self, tag: Option<&str>) -> ImageRef {
        ImageRef {
            host: Some(self.host.clone()),
            repo: self.repo.clone(),
            tag: tag.map(str::to_string),
            digest: None,
        }
    }

    /// D81/D95 full reference and ignore key: `oci://{host}/{repo}[:{version}]`
    /// (own tag and digest ignored). Callers pass `version_of(tag)` or the
    /// `--version` value.
    pub fn canonical(&self, version: Option<&str>) -> String {
        match version {
            Some(v) => format!("oci://{}/{}:{v}", self.host, self.repo),
            None => format!("oci://{}/{}", self.host, self.repo),
        }
    }
}

impl fmt::Display for ChartRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "oci://{}/{}", self.host, self.repo)?;
        if let Some(t) = &self.tag {
            write!(f, ":{t}")?;
        }
        if let Some(d) = &self.digest {
            write!(f, "@{d}")?;
        }
        Ok(())
    }
}

/// Helm's "fixed version, no tag listing": Masterminds `NewVersion` (lenient)
/// parses it: `^v?N(\.N(\.N)?)?(-PRE)?(\+BUILD)?$`, N = `[0-9]+` fitting `u64`,
/// PRE/BUILD = dot-separated `[0-9A-Za-z-]+`, a numeric PRE identifier with no
/// leading zero (L3). Everything else (ranges, `latest`, empty) is
/// a constraint Helm resolves through the tag list.
pub fn is_helm_exact(v: &str) -> bool {
    let v = v.strip_prefix('v').unwrap_or(v);
    let (v, build) = match v.split_once('+') {
        Some((v, b)) => (v, Some(b)),
        None => (v, None),
    };
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums = core.split('.').count() <= 3
        && core
            .split('.')
            .all(|n| is_digits(n) && n.parse::<u64>().is_ok());
    nums && pre.is_none_or(|p| idents_ok(p) && p.split('.').all(|i| !is_digits(i) || no_zero(i)))
        && build.is_none_or(idents_ok)
}

/// A number with no leading zero (`0` itself is fine).
fn no_zero(n: &str) -> bool {
    n.len() == 1 || !n.starts_with('0')
}

/// Helm's strict semver (`StrictNewVersion`): `N.N.N[-PRE][+BUILD]`, no `v`,
/// no missing parts, no leading zeros (numbers fit `u64`), a numeric PRE
/// identifier has no leading zero.
pub fn is_strict_semver(v: &str) -> bool {
    let (v, build) = match v.split_once('+') {
        Some((v, b)) => (v, Some(b)),
        None => (v, None),
    };
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums: Vec<&str> = core.split('.').collect();
    nums.len() == 3
        && nums
            .iter()
            .all(|n| is_digits(n) && no_zero(n) && n.parse::<u64>().is_ok())
        && pre.is_none_or(|p| idents_ok(p) && p.split('.').all(|i| !is_digits(i) || no_zero(i)))
        && build.is_none_or(idents_ok)
}

/// Helm's `Tags()` view of an OCI tag list: `_` -> `+`, strict semver only,
/// in list order (`latest`, `v1.9.0`, ... are dropped).
pub fn chart_versions(tags: &[String]) -> Vec<String> {
    tags.iter()
        .map(|t| version_of(t))
        .filter(|v| is_strict_semver(v))
        .collect()
}

/// The versions an automatic pick may choose: no prerelease, no build metadata.
pub fn stable_versions(vs: &[String]) -> Vec<String> {
    vs.iter()
        .filter(|v| !v.contains(['-', '+']))
        .cloned()
        .collect()
}

/// The highest of [`stable_versions`] by `ver::docker::compare` (numeric).
pub fn highest_stable(vs: &[String]) -> Option<String> {
    stable_versions(vs)
        .into_iter()
        .max_by(|a, b| docker::compare(a, b).unwrap_or(Ordering::Equal))
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Dot-separated `[0-9A-Za-z-]+` identifiers.
fn idents_ok(s: &str) -> bool {
    s.split('.')
        .all(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

/// The OCI tag Helm requests for version `v`: `+` is not a tag character.
pub fn tag_of(v: &str) -> String {
    v.replace('+', "_")
}

/// The version of an OCI chart tag (`_` -> `+`, as Helm's `Tags()`).
pub fn version_of(tag: &str) -> String {
    tag.replace('_', "+")
}

fn host_ok(host: &str) -> bool {
    let (h, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (host, None),
    };
    !h.is_empty()
        && h.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'))
        && port.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && (host.contains('.') || host.contains(':') || host == "localhost")
}

/// `[a-z0-9]+([._-][a-z0-9]+)*`.
fn component_ok(c: &str) -> bool {
    !c.is_empty()
        && c.split(['.', '_', '-']).all(|run| {
            !run.is_empty() && run.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9'))
        })
}

/// `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`.
pub(crate) fn tag_ok(t: &str) -> bool {
    let mut b = t.bytes();
    t.len() <= 128
        && b.next()
            .is_some_and(|f| f.is_ascii_alphanumeric() || f == b'_')
        && b.all(|x| x.is_ascii_alphanumeric() || matches!(x, b'_' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A64: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// §G.1 accepted references.
    fn accepted() -> Vec<String> {
        vec![
            "oci://ghcr.io/org/charts/app".to_string(),
            "oci://ghcr.io/org/charts/app:1.0.0".to_string(),
            "oci://ghcr.io/org/charts/app:1.1.1_build.5".to_string(),
            format!("oci://ghcr.io/org/charts/app@sha256:{A64}"),
            format!("oci://ghcr.io/org/charts/app:1.0.0@sha256:{A64}"),
            "oci://localhost:5000/c".to_string(),
            "oci://registry-1.docker.io/bitnamicharts/nginx".to_string(),
        ]
    }

    /// §G.1 parse rows: accept (host, repo, tag, digest present) / reject.
    #[test]
    fn parse_table() {
        let want = [
            (
                "oci://ghcr.io/org/charts/app",
                "ghcr.io",
                "org/charts/app",
                None,
                false,
            ),
            (
                "oci://ghcr.io/org/charts/app:1.0.0",
                "ghcr.io",
                "org/charts/app",
                Some("1.0.0"),
                false,
            ),
            (
                "oci://ghcr.io/org/charts/app:1.1.1_build.5",
                "ghcr.io",
                "org/charts/app",
                Some("1.1.1_build.5"),
                false,
            ),
            ("oci://localhost:5000/c", "localhost:5000", "c", None, false),
            (
                "oci://registry-1.docker.io/bitnamicharts/nginx",
                "registry-1.docker.io",
                "bitnamicharts/nginx",
                None,
                false,
            ),
        ];
        for (s, host, repo, tag, has_digest) in want {
            let c = ChartRef::parse(s).unwrap_or_else(|_| panic!("accept {s}"));
            assert_eq!(c.host, host, "{s}");
            assert_eq!(c.repo, repo, "{s}");
            assert_eq!(c.tag.as_deref(), tag, "{s}");
            assert_eq!(c.digest.is_some(), has_digest, "{s}");
        }
        let d =
            ChartRef::parse(&format!("oci://ghcr.io/org/charts/app:1.0.0@sha256:{A64}")).unwrap();
        assert_eq!(d.tag.as_deref(), Some("1.0.0"));
        assert_eq!(d.digest, Some(format!("sha256:{A64}")));
        let d = ChartRef::parse(&format!("oci://ghcr.io/org/charts/app@sha256:{A64}")).unwrap();
        assert_eq!(d.tag, None);
        assert_eq!(d.digest, Some(format!("sha256:{A64}")));

        let a128 = "a".repeat(128);
        let rejected = [
            "oci://ghcr.io".to_string(),
            "oci://ghcr.io/".to_string(),
            "oci://ghcr.io/Org/App".to_string(),
            "oci://h.io/c:1.0.0+b".to_string(),
            "oci://h.io/c@sha256:abc".to_string(),
            "oci://h.io/c:".to_string(),
            "oci://app".to_string(),
            "https://h.io/c".to_string(),
            format!("oci://h.io/c:1.0.0@sha512:{a128}"),
            "oci://h.io//c".to_string(),
            // L6: `api_repo` would add `library/`, Helm does not.
            "oci://docker.io/nginx".to_string(),
            "oci://index.docker.io/nginx".to_string(),
        ];
        for s in &rejected {
            assert_eq!(ChartRef::parse(s), Err(ChartRefError), "reject {s}");
        }
    }

    /// §G.1 canonical rows.
    #[test]
    fn canonical_table() {
        let with_digest = format!("oci://h.io/c:1.0.0@sha256:{A64}");
        let digest_only = format!("oci://h.io/c@sha256:{A64}");
        let rows: [(&str, Option<&str>, &str); 4] = [
            (&with_digest, Some("1.0.0"), "oci://h.io/c:1.0.0"),
            (&with_digest, None, "oci://h.io/c"),
            (
                &digest_only,
                Some("1.1.1+build.5"),
                "oci://h.io/c:1.1.1+build.5",
            ),
            (
                "oci://localhost:5000/c",
                Some("2.0.0"),
                "oci://localhost:5000/c:2.0.0",
            ),
        ];
        for (s, v, want) in rows {
            assert_eq!(ChartRef::parse(s).unwrap().canonical(v), want, "{s} {v:?}");
        }
    }

    /// P9: `parse∘to_string = id` over every accepted row.
    #[test]
    fn display_roundtrips() {
        for s in accepted() {
            assert_eq!(ChartRef::parse(&s).unwrap().to_string(), s);
        }
    }

    #[test]
    fn image_ref_targets_the_chart_repo() {
        let c = ChartRef::parse("oci://ghcr.io/org/charts/app").unwrap();
        assert_eq!(
            c.image_ref(Some("1.0.0")),
            ImageRef {
                host: Some("ghcr.io".to_string()),
                repo: "org/charts/app".to_string(),
                tag: Some("1.0.0".to_string()),
                digest: None,
            }
        );
        for s in accepted() {
            let c = ChartRef::parse(&s).unwrap();
            assert_eq!(c.image_ref(None).api_repo(), c.repo, "{s}");
        }
    }

    /// §G.2: exact vs range.
    #[test]
    fn helm_exact_table() {
        let exact = [
            "1.2.3",
            "v1.2.3",
            "1.2",
            "1",
            "1.2.3-rc.1",
            "1.2.3+b.5",
            "0.2.1-1a2b3c4d",
            "0.0.0-SNAPSHOT",
            "1.2.3-0",
            "1.2.3-01a",
            "18446744073709551615.0.0",
        ];
        for v in exact {
            assert!(is_helm_exact(v), "exact {v}");
        }
        let ranges = [
            "~1.2",
            "^1",
            ">=1.0.0",
            ">=1.0 <2",
            "1.x",
            "1.2.*",
            "*",
            "1.0.0 - 2.0.0",
            "1 || 2",
            "",
            "latest",
            // L3: Masterminds `NewVersion` rejects these, so Helm reads them as ranges.
            "1.2.3-01",
            "1.0.0-rc.01",
            "1.0.0-rc.1.02",
            "99999999999999999999",
            "1.0.0.99999999999999999999",
        ];
        for v in ranges {
            assert!(!is_helm_exact(v), "range {v}");
        }
    }

    /// P9: `version_of∘tag_of = id` on `_`-free versions; a tag has no `+`.
    #[test]
    fn tag_mapping_roundtrips() {
        let exact = [
            "1.2.3",
            "v1.2.3",
            "1.2",
            "1.2.3-rc.1",
            "1.2.3+b.5",
            "0.2.1-1a2b3c4d",
            "1.1.1+build.5",
        ];
        for v in exact {
            assert!(is_helm_exact(v) && !v.contains('_'), "{v}");
            let t = tag_of(v);
            assert!(!t.contains('+'), "{v} -> {t}");
            assert_eq!(version_of(&t), v);
        }
    }

    /// §G.3: the fake `org/charts/app` tag list.
    const APP_TAGS: [&str; 9] = [
        "0.9.0",
        "1.0.0",
        "1.1.0",
        "1.2.0",
        "2.0.0",
        "1.3.0-rc.1",
        "v1.9.0",
        "latest",
        "1.1.1_build.5",
    ];

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// §G.2: strict semver.
    #[test]
    fn strict_semver_table() {
        for v in [
            "1.2.3",
            "0.0.0-SNAPSHOT",
            "1.3.0-rc.1",
            "1.1.1+build.5",
            "10.20.30",
        ] {
            assert!(is_strict_semver(v), "strict {v}");
        }
        for v in [
            "v1.2.3",
            "1.2",
            "01.2.3",
            "1.2.3-01",
            "latest",
            "1.2.3_build",
        ] {
            assert!(!is_strict_semver(v), "not strict {v}");
        }
    }

    #[test]
    fn chart_versions_of_the_fake_list() {
        assert_eq!(
            chart_versions(&strings(&APP_TAGS)),
            strings(&[
                "0.9.0",
                "1.0.0",
                "1.1.0",
                "1.2.0",
                "2.0.0",
                "1.3.0-rc.1",
                "1.1.1+build.5"
            ])
        );
    }

    /// P5: `highest_stable` is the brute-force maximum over all 2^9 subsets
    /// of the fake list. The oracle does not use `stable_versions` or
    /// `ver::docker`: the stable tags are named here and compared as numbers.
    #[test]
    fn highest_stable_is_the_brute_force_max() {
        let stable = ["0.9.0", "1.0.0", "1.1.0", "1.2.0", "2.0.0"];
        let num = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap()).collect() };
        let mut some = 0;
        for mask in 0u32..(1 << APP_TAGS.len()) {
            let subset: Vec<String> = (0..APP_TAGS.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| APP_TAGS[i].to_string())
                .collect();
            let want = subset
                .iter()
                .filter(|t| stable.contains(&t.as_str()))
                .max_by_key(|t| num(t))
                .cloned();
            some += usize::from(want.is_some());
            assert_eq!(highest_stable(&chart_versions(&subset)), want, "{subset:?}");
        }
        assert_eq!(
            some,
            31 * 16,
            "non-vacuous: 31 non-empty stable subsets x 2^4"
        );
    }

    #[test]
    fn highest_stable_orders_numerically() {
        assert_eq!(
            highest_stable(&strings(&["1.9.0", "1.10.0"])),
            Some("1.10.0".to_string())
        );
    }
}

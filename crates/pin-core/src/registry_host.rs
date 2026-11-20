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
}

//! Whether a run is in CI (PD67, D243): pure, from the toolkit's env map.

use std::collections::BTreeMap;

/// The one CI predicate: `CI` is set and its value, trimmed and ASCII-
/// lowercased, is not `""`, `0`, `false`, `no` or `off`. M-R uses it for
/// the remote-read prompt and the state file, M-G for PD44.
/// `CI_SERVER_HOST` (D109) is not a CI signal.
pub fn is_ci(vars: &BTreeMap<String, String>) -> bool {
    vars.get("CI").is_some_and(|v| {
        !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "" | "0" | "false" | "no" | "off"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn is_ci_table() {
        assert!(!is_ci(&vars(&[])), "unset");
        for off in ["", " ", "0", "false", "FALSE", " no ", "off"] {
            assert!(!is_ci(&vars(&[("CI", off)])), "{off:?}");
        }
        for on in ["true", "1", "yes", "TRUE", "anything"] {
            assert!(is_ci(&vars(&[("CI", on)])), "{on:?}");
        }
        assert!(
            !is_ci(&vars(&[("CI_SERVER_HOST", "gitlab.example.com")])),
            "CI_SERVER_HOST is not a CI signal"
        );
    }
}

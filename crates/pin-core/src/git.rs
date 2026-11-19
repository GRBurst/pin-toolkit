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
}

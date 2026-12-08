//! Following external includes (V §5.3, §6.x; V1e-1a): what a plugin asks
//! to read ([`External`], [`Want`]), what passed admission ([`Admitted`]),
//! why a file is not read ([`NotRead`]) and the user-visible texts of the
//! follow phase (§F.6 of the V1e-1a plan). Generic: no GitLab words.

use crate::origin::FileId;
use crate::plugin::ProjectEnv;
use crate::policy::ProjectPath;

/// What a plugin asks to read (V §5.3; D445 adds `Refused`). Ordered by
/// host, project, ref, file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum External {
    /// `file` of `project` on `host` at `git_ref` (`None`: sent as `HEAD`).
    Project {
        host: String,
        project: String,
        git_ref: Option<String>,
        file: String,
    },
    /// Never read; the plugin knows why (VD46, VD51, VD59).
    Refused(Refusal),
}

/// Why a plugin refuses an include itself (D445).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Refusal {
    /// `remote:`/`template:` (VD51): BA's D301 text, a warning, whatever
    /// the switch.
    NotFollowed,
    /// Unreadable once the switch is on (`could not be read (<why>)`).
    Unreadable(String),
}

/// One include a plugin wants read: its alternatives in lookup order
/// (D459).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub label: String,
    pub alternatives: Vec<External>,
    pub in_followed_file: bool,
    /// Include position (file id, byte offset of the include entry); the
    /// sort key with `label` (D504).
    pub pos: (FileId, usize),
}

/// What `Plugin::externals` walks (D506).
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// Round 0: the run files' includes (VD55 applies).
    Run,
    /// Later rounds: only the followed files inserted in the previous round.
    Followed(&'a [FileId]),
}

/// A read that passed `admit` (D443, D507): no public constructor; `host`
/// in `host_key` form (D512).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Admitted {
    host: String,
    project: ProjectPath,
    git_ref: Option<String>,
    file: String,
}

impl Admitted {
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn project(&self) -> &ProjectPath {
        &self.project
    }

    pub fn git_ref(&self) -> Option<&str> {
        self.git_ref.as_deref()
    }

    pub fn file(&self) -> &str {
        &self.file
    }
}

/// Why an external file is not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRead {
    /// `is not read (<tail>)`: a `verbose` note (A3), no warning.
    Note(String),
    /// `could not be read (<tail>)`: one `follow` warning per (label, text).
    Unreadable(String),
    /// D301 text plus S40's warning.
    NotFollowed,
}

/// Admission (§F.3, D444): the only way to an [`Admitted`].
#[allow(dead_code)] // build-up: V1e1a.T8
pub(crate) fn admit(_env: &ProjectEnv, _e: &External) -> Result<Admitted, NotRead> {
    Err(NotRead::Note("internal: not admitted".into()))
}

// The texts (§F.6). A tail goes inside `is not read (…)` or
// `could not be read (…)`; `S40_TAIL` and `FOLLOW_OFF` follow
// `include <label> `.

/// Row 82: `include <label> is not read (no local copy; api-includes = false)`.
pub const NOT_READ_OFF: &str = "no local copy; api-includes = false";
pub const INVALID_PATH: &str = "no local copy; invalid project path";
pub const MOVED: &str = "no local copy; project moved";
/// VD45.
pub const LIMIT: &str = "include limit 150 reached";
/// VD59.
pub const OTHER_HOST: &str = "its host is not the host of the file that names it";
/// D513.
pub const PATTERN: &str = "its path uses a wildcard or a variable";
/// VD54.
pub const TOO_LARGE: &str = "too large";
/// D452.
pub const NOT_UTF8: &str = "not UTF-8";
/// D453, rendered `bind it in <global config path>`.
pub const HINT_BIND: &str = "bind it in";
/// D453.
pub const HINT_JOB_TOKEN: &str =
    "the job token reads only public, internal or allowlisted projects";
/// S40 (D467): `include <label> <S40_TAIL>`, a warning.
pub const S40_TAIL: &str =
    "is not followed in this version; variable uses of this pipeline are skipped";
/// Row 43c (D457): `include <label> <FOLLOW_OFF>`.
pub const FOLLOW_OFF: &str = "is not followed (follow = false)";
/// L5 (D448), rendered `<L5_SENT> <hosts>`.
pub const L5_SENT: &str = "send-followed-text is on: text from followed files was sent to";
/// L5 (D448) when no followed text was sent.
pub const L5_NONE_SENT: &str = "send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)";
/// The `api-includes` gate prompt line (D454).
pub const GATE_PROMPT: &str = "read included files of other projects through the GitLab Files API";

/// Row 91: remote reads to `h` are not allowed.
pub fn not_allowed(h: &str) -> String {
    format!("no local copy; remote reads to {h} are not allowed")
}

/// Row 91: remote reads to `h` are not allowed for `p`.
pub fn not_allowed_for(h: &str, p: &ProjectPath) -> String {
    format!(
        "no local copy; remote reads to {h} are not allowed for {}",
        p.as_str()
    )
}

/// D504: the one warning at the include limit.
pub fn limit_summary(n: usize, first: &str) -> String {
    format!("{LIMIT}: {n} include(s) not read, first {first}")
}

/// D505: the one warning for the dropped `follow` warnings.
pub fn overflow_summary(n: usize) -> String {
    format!("{n} more follow warning(s) not shown; each skipped use names its include")
}

/// D464.
pub fn catalog_version(v: &str) -> String {
    format!("{v} is a catalog version, not a ref")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::RemoteReads;

    fn project(host: &str, project: &str, git_ref: Option<&str>, file: &str) -> External {
        External::Project {
            host: host.into(),
            project: project.into(),
            git_ref: git_ref.map(Into::into),
            file: file.into(),
        }
    }

    #[test]
    fn external_ord_is_by_host_project_ref_file() {
        let want = vec![
            project("a.example", "z/z", Some("z"), "z.yml"),
            project("b.example", "a/a", None, "z.yml"),
            project("b.example", "a/b", None, "a.yml"),
            project("b.example", "a/b", Some("main"), "a.yml"),
            project("b.example", "a/b", Some("main"), "b.yml"),
            External::Refused(Refusal::NotFollowed),
            External::Refused(Refusal::Unreadable("x".into())),
        ];
        let mut got = want.clone();
        got.reverse();
        got.swap(1, 4);
        got.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn file_id_external_range() {
        assert!(!FileId(5).is_external());
        assert!(!FileId(FileId::EXTERNAL_BASE - 1).is_external());
        assert!(FileId(FileId::EXTERNAL_BASE).is_external());
        assert!(FileId(FileId::EXTERNAL_BASE + 3).is_external());
        assert_eq!(FileId::EXTERNAL_BASE, 1 << 31);
    }

    #[test]
    fn project_env_default_follows() {
        let env = ProjectEnv::default();
        assert!(env.follow, "follow defaults on (D456)");
        assert!(!env.api_includes);
        assert_eq!(env.remote_reads, RemoteReads::default());
        assert_eq!(env.units, None);
    }

    #[test]
    fn texts_as_in_f6() {
        let p = ProjectPath::parse("acme/app").expect("valid");
        assert_eq!(
            not_allowed_for("h.example", &p),
            "no local copy; remote reads to h.example are not allowed for acme/app"
        );
        assert_eq!(
            limit_summary(3, "project:a/b:x.yml"),
            "include limit 150 reached: 3 include(s) not read, first project:a/b:x.yml"
        );
        assert_eq!(
            catalog_version("~latest"),
            "~latest is a catalog version, not a ref"
        );
    }
}

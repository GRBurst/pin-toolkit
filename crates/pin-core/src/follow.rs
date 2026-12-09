//! Following external includes (V §5.3, §6.x; V1e-1a): what a plugin asks
//! to read ([`External`], [`Want`]), what passed admission ([`Admitted`]),
//! why a file is not read ([`NotRead`]) and the user-visible texts of the
//! follow phase (§F.6 of the V1e-1a plan). Generic: no GitLab words.

use crate::origin::FileId;
use crate::plugin::ProjectEnv;
use crate::policy::ProjectPath;
use crate::registry_host::host_key;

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
///
/// `admitted_type_is_public`, the twin of the two guards below:
/// ```
/// fn file(a: &pin_core::follow::Admitted) -> &str {
///     a.file()
/// }
/// let env = pin_core::plugin::ProjectEnv::default();
/// let e = pin_core::follow::External::Refused(pin_core::follow::Refusal::NotFollowed);
/// let _ = (file, env, e);
/// ```
/// `admitted_has_no_public_constructor`:
/// ```compile_fail,E0451
/// fn file(a: &pin_core::follow::Admitted) -> &str {
///     a.file()
/// }
/// let a = pin_core::follow::Admitted {
///     host: String::new(),
///     project: pin_core::policy::ProjectPath::parse("a/b").unwrap(),
///     git_ref: None,
///     file: String::new(),
/// };
/// let _ = file(&a);
/// ```
/// `admit_is_crate_private`:
/// ```compile_fail,E0603
/// fn file(a: &pin_core::follow::Admitted) -> &str {
///     a.file()
/// }
/// let env = pin_core::plugin::ProjectEnv::default();
/// let e = pin_core::follow::External::Refused(pin_core::follow::Refusal::NotFollowed);
/// let _ = pin_core::follow::admit(&env, &e).map(|a| file(&a).len());
/// ```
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
/// Order (D444): `NotFollowed`, the switch, the plugin's own refusal, the
/// resolve set, the allowed host, the parsed path (VD75), the path prefix.
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1a.T12
pub(crate) fn admit(env: &ProjectEnv, e: &External) -> Result<Admitted, NotRead> {
    let (host, project, git_ref, file) = match e {
        External::Refused(Refusal::NotFollowed) => return Err(NotRead::NotFollowed),
        _ if !env.api_includes => return Err(NotRead::Note(NOT_READ_OFF.into())),
        External::Refused(Refusal::Unreadable(w)) => return Err(NotRead::Unreadable(w.clone())),
        External::Project {
            host,
            project,
            git_ref,
            file,
        } => (host, project, git_ref, file),
    };
    let Some(key) = host_key(host).filter(|k| in_resolve_set(env, k)) else {
        return Err(NotRead::Unreadable(unknown_host(host)));
    };
    if !env.remote_reads.host_allowed(&key) {
        return Err(NotRead::Note(not_allowed(&key)));
    }
    let Some(p) = ProjectPath::parse(project) else {
        return Err(NotRead::Note(INVALID_PATH.into()));
    };
    if !env.remote_reads.allows(&key, &p) {
        return Err(NotRead::Note(not_allowed_for(&key, &p)));
    }
    Ok(Admitted {
        host: key,
        project: p,
        git_ref: git_ref.clone(),
        file: file.clone(),
    })
}

/// `key` (a `host_key` form) is the primary or in `gitlab_hosts` (D99,
/// D512).
fn in_resolve_set(env: &ProjectEnv, key: &str) -> bool {
    std::iter::once(&env.gitlab_primary)
        .chain(&env.gitlab_hosts)
        .any(|h| host_key(h).as_deref() == Some(key))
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

/// Row 43b: an include host outside the resolve set; C3's `<why>`
/// (`pin-gitlab-ci` `component_gate`).
pub fn unknown_host(h: &str) -> String {
    format!("host not enabled: {h}")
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
    use crate::policy::{PathPrefix, RemoteReads};

    fn project(host: &str, project: &str, git_ref: Option<&str>, file: &str) -> External {
        External::Project {
            host: host.into(),
            project: project.into(),
            git_ref: git_ref.map(Into::into),
            file: file.into(),
        }
    }

    const PRIMARY: &str = "gitlab.example.com";

    /// Switch on; primary `gitlab.example.com` allowed for any path.
    fn env() -> ProjectEnv {
        let mut env = ProjectEnv {
            gitlab_primary: PRIMARY.into(),
            api_includes: true,
            ..ProjectEnv::default()
        };
        env.remote_reads.hosts.insert(PRIMARY.into(), None);
        env
    }

    fn with_paths(paths: &[&str]) -> ProjectEnv {
        let mut env = env();
        let ps = paths
            .iter()
            .map(|s| PathPrefix::parse(s).expect("prefix"))
            .collect();
        env.remote_reads.hosts.insert(PRIMARY.into(), Some(ps));
        env
    }

    fn on(host: &str, path: &str) -> External {
        project(host, path, Some("v1"), "ci/a.yml")
    }

    #[test]
    fn admit_not_followed_whatever_switch() {
        let e = External::Refused(Refusal::NotFollowed);
        assert_eq!(admit(&env(), &e), Err(NotRead::NotFollowed));
        let off = ProjectEnv {
            api_includes: false,
            ..env()
        };
        assert_eq!(admit(&off, &e), Err(NotRead::NotFollowed));
    }

    #[test]
    fn admit_switch_first() {
        let off = ProjectEnv {
            api_includes: false,
            remote_reads: RemoteReads::default(),
            ..env()
        };
        let note = Err(NotRead::Note(NOT_READ_OFF.into()));
        assert_eq!(admit(&off, &on(PRIMARY, "acme/app")), note);
        assert_eq!(admit(&off, &on("evil.example", "acme/app")), note);
        assert_eq!(admit(&off, &on(PRIMARY, "acme/../x")), note);
    }

    #[test]
    fn admit_refused_after_switch() {
        let e = External::Refused(Refusal::Unreadable("why".into()));
        let off = ProjectEnv {
            api_includes: false,
            ..env()
        };
        assert_eq!(admit(&off, &e), Err(NotRead::Note(NOT_READ_OFF.into())));
        assert_eq!(admit(&env(), &e), Err(NotRead::Unreadable("why".into())));
    }

    #[test]
    fn admit_unknown_host() {
        let mut env = env();
        env.remote_reads.hosts.insert("evil.example".into(), None);
        env.remote_reads.hosts.insert("other.example".into(), None);
        env.gitlab_hosts = vec!["Other.example".into()];
        assert_eq!(
            admit(&env, &on("evil.example", "acme/app")),
            Err(NotRead::Unreadable(unknown_host("evil.example")))
        );
        assert_eq!(
            unknown_host("evil.example"),
            "host not enabled: evil.example"
        );
        let a = admit(&env, &on("other.example", "acme/app")).expect("in gitlab_hosts");
        assert_eq!(a.host(), "other.example");
    }

    #[test]
    fn admit_host_not_allowed() {
        let env = ProjectEnv {
            remote_reads: RemoteReads::default(),
            ..env()
        };
        assert_eq!(
            admit(&env, &on(PRIMARY, "acme/app")),
            Err(NotRead::Note(not_allowed(PRIMARY)))
        );
    }

    #[test]
    fn admit_invalid_paths() {
        for p in [
            "acme/../evil/x",
            "acme/./x",
            "acme//x",
            "acme/%2Fevil",
            "acme/%2E%2E/evil/x",
            "acme",
        ] {
            assert_eq!(
                admit(&env(), &on(PRIMARY, p)),
                Err(NotRead::Note(INVALID_PATH.into())),
                "{p}"
            );
        }
    }

    #[test]
    fn admit_prefix_segment_bounded() {
        let env = with_paths(&["acme"]);
        let evil = ProjectPath::parse("acme-evil/x").expect("valid");
        assert_eq!(
            admit(&env, &on(PRIMARY, "acme-evil/x")),
            Err(NotRead::Note(not_allowed_for(PRIMARY, &evil)))
        );
        assert!(admit(&env, &on(PRIMARY, "acme/app")).is_ok());
        assert!(admit(&with_paths(&["ACME/"]), &on(PRIMARY, "acme/app")).is_ok());
    }

    #[test]
    fn admit_carries_parsed_path() {
        let a = admit(&with_paths(&["acme/"]), &on(PRIMARY, "Acme/App")).expect("admitted");
        assert_eq!(a.project().as_str(), "Acme/App");
        assert_eq!(a.project(), &ProjectPath::parse("Acme/App").expect("valid"));
        assert_eq!(a.git_ref(), Some("v1"));
        assert_eq!(a.file(), "ci/a.yml");
        let head = admit(&env(), &project(PRIMARY, "a/b", None, "x.yml")).expect("admitted");
        assert_eq!(head.git_ref(), None);
    }

    #[test]
    fn admit_host_key_form() {
        let a = admit(&env(), &on("GitLab.Example.com:443", "acme/app")).expect("admitted");
        assert_eq!(a.host(), PRIMARY);
        let env = ProjectEnv {
            gitlab_primary: "GitLab.Example.com:443".into(),
            ..env()
        };
        assert_eq!(
            admit(&env, &on(PRIMARY, "acme/app"))
                .expect("admitted")
                .host(),
            PRIMARY
        );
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

//! Pinning policy types (P §8.9): what a rule selects, what it sets, the
//! decision for one reference and the location `whose` is judged by. Pure
//! data: no I/O, no environment.

pub mod anyway;
pub mod decide;
pub mod own_path;
pub mod project_path;
pub mod remote_gate;
pub mod trust;

use std::fmt;

use crate::oci::{ChartRef, ImageRef};
use crate::registry_host::{HostName, canonical_host, public_match};
use crate::run::{AgePolicy, Undated, UpdatePolicy};

pub use decide::Policy;
pub use own_path::{CiVars, OwnPath, OwnPathInputs, derive_own_path};
pub use project_path::{PathPrefix, ProjectPath, RemoteReads};
pub use remote_gate::{
    Answer, Entry, GateMode, Identity, ModeSource, REMOTE_READ_SWITCHES, Remembered, RemoteRead,
    Request, widened,
};
pub use trust::Trust;

/// Where the edit site of a decision unit is, relative to the reference it
/// pins (P §8.2). Every M-C row is `Literal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Where {
    Literal,
    Variable,
    VariablePart,
}

impl Where {
    pub const ALL: [Where; 3] = [Where::Literal, Where::Variable, Where::VariablePart];

    pub fn as_str(self) -> &'static str {
        match self {
            Where::Literal => "literal",
            Where::Variable => "variable",
            Where::VariablePart => "variable-part",
        }
    }

    /// The config word; the reserved `input-default` and `recipe` are not
    /// values (D186).
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.as_str() == s)
    }
}

/// Whether the reference's location is "ours" (P §8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Whose {
    Own,
    ThirdParty,
}

impl Whose {
    pub fn as_str(self) -> &'static str {
        match self {
            Whose::Own => "own",
            Whose::ThirdParty => "third-party",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "own" => Some(Whose::Own),
            "third-party" => Some(Whose::ThirdParty),
            _ => None,
        }
    }
}

/// How a reference is pinned (P §8.7). `version` arrives with M-V.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Style {
    Digest,
    Off,
}

impl Style {
    pub fn as_str(self) -> &'static str {
        match self {
            Style::Digest => "digest",
            Style::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "digest" => Some(Style::Digest),
            "off" => Some(Style::Off),
            _ => None,
        }
    }
}

/// The `what` selector: a plugin id, optionally narrowed to one of its
/// kinds (`gitlab-ci`, `gitlab-ci:include`). Syntax only: whether the plugin
/// and kind exist is the toolkit's check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct What {
    pub plugin: String,
    pub kind: Option<String>,
}

impl What {
    /// `p` or `p:k`, each part non-empty `[a-z0-9-]`.
    pub fn parse(s: &str) -> Option<Self> {
        let word = |w: &str| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        let (plugin, kind) = match s.split_once(':') {
            Some((p, k)) => (p, Some(k)),
            None => (s, None),
        };
        (word(plugin) && kind.is_none_or(word)).then(|| What {
            plugin: plugin.to_string(),
            kind: kind.map(str::to_string),
        })
    }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Some(k) => write!(f, "{}:{k}", self.plugin),
            None => f.write_str(&self.plugin),
        }
    }
}

/// What a rule or a layer sets; `None` leaves the lower value alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub style: Option<Style>,
    pub update: Option<bool>,
    pub update_major: Option<bool>,
    pub min_age_days: Option<u32>,
    pub release_age_unknown: Option<AgePolicy>,
    pub release_age_releases: Option<bool>,
    pub release_age_undated: Option<Undated>,
}

impl Settings {
    /// Sets nothing.
    pub const NONE: Settings = Settings {
        style: None,
        update: None,
        update_major: None,
        min_age_days: None,
        release_age_unknown: None,
        release_age_releases: None,
        release_age_undated: None,
    };

    pub fn is_empty(&self) -> bool {
        *self == Self::NONE
    }

    /// Each set field overrides its counterpart in `u` (`style` is not part
    /// of the update policy).
    pub fn apply(&self, u: &mut UpdatePolicy) {
        if let Some(v) = self.update {
            u.enabled = v;
        }
        if let Some(v) = self.update_major {
            u.allow_major = v;
        }
        if let Some(v) = self.min_age_days {
            u.min_age_days = v;
        }
        if let Some(v) = self.release_age_unknown {
            u.unknown_age = v;
        }
        if let Some(v) = self.release_age_releases {
            u.releases = v;
        }
        if let Some(v) = self.release_age_undated {
            u.undated = v;
        }
    }
}

/// The values below every rule: one layer's (or the defaults') style and
/// update policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseSettings {
    pub style: Style,
    pub update: UpdatePolicy,
}

/// One `[[pin.rules]]` entry (or a layer's base settings as a selector-less
/// rule): selectors, settings, precedence key and display label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub what: Option<What>,
    pub where_: Option<Where>,
    pub whose: Option<Whose>,
    pub set: Settings,
    /// (layer rank, selector count, kind specificity, index) (D187).
    pub key: (u16, u8, u8, u16),
    /// `pin.rules[1] in repo`: the rule's index in its file (D188 amended:
    /// T40 M2).
    pub label: String,
}

/// The reference a decision is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject<'a> {
    pub plugin: &'a str,
    pub kind: &'a str,
    pub where_: Where,
    /// `None` until a `whose` rule needs it (D194): then no `whose`
    /// selector matches.
    pub whose: Option<Whose>,
}

impl Rule {
    /// How many of `what`, `where`, `whose` are set.
    pub fn selectors(&self) -> u8 {
        u8::from(self.what.is_some())
            + u8::from(self.where_.is_some())
            + u8::from(self.whose.is_some())
    }

    /// Every set selector equals the subject's value; a `whose` selector
    /// never matches an unknown `whose`.
    pub fn matches(&self, s: &Subject) -> bool {
        let what = self
            .what
            .as_ref()
            .is_none_or(|w| w.plugin == s.plugin && w.kind.as_deref().is_none_or(|k| k == s.kind));
        let where_ = self.where_.is_none_or(|w| w == s.where_);
        let whose = self.whose.is_none_or(|w| s.whose == Some(w));
        what && where_ && whose
    }
}

/// What the policy decides for one reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub style: Style,
    pub update: UpdatePolicy,
    /// The label of the last rule that set `style` (`defaults` when none).
    pub rule: String,
}

/// What a location names (P §8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationKind {
    /// An image or chart in a registry.
    Registry,
    /// A GitLab project (component, include).
    GitLabProject,
}

/// Where a reference lives: canonical host, port (`:443` dropped), path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
    pub kind: LocationKind,
}

impl Location {
    /// The registry location of an image: canonical host (`docker.io` when
    /// none), the API repository (a single segment on `docker.io` gets
    /// `library/`, also behind an alias host, D205).
    pub fn image(r: &ImageRef) -> Location {
        let (host, port) = registry_host(r.host_str());
        let mut path = r.api_repo();
        if host == "docker.io" && !path.contains('/') {
            path = format!("library/{path}");
        }
        Self::registry(host, port, path)
    }

    /// The registry location of an `oci://` chart.
    pub fn chart(c: &ChartRef) -> Location {
        let (host, port) = registry_host(&c.host);
        Self::registry(host, port, c.repo.clone())
    }

    /// The location of chart `name` in a classic Helm repository: trust
    /// entries match host and path as for `oci://` charts (D744).
    #[cfg(feature = "helm-repo")]
    pub fn helm_chart(repo: &crate::helmrepo::RepoUrl, name: &str) -> Location {
        let (host, port) = registry_host(&repo.host_key());
        let path = format!("{}/{name}", repo.path());
        Self::registry(host, port, path.trim_start_matches('/').to_string())
    }

    /// The GitLab project `path` on `host[:port]`.
    pub fn project(host: &str, path: &str) -> Location {
        let (host, port) = split_host(host);
        Location {
            host,
            port,
            path: path.to_string(),
            kind: LocationKind::GitLabProject,
        }
    }

    /// Whether `text`, a `host[:port]` as written, is this location's host
    /// and port in the form that built it (`:443` dropped, case folded, a
    /// registry's docker.io aliases folded; D566).
    pub fn is_host(&self, text: &str) -> bool {
        let (host, port) = match self.kind {
            LocationKind::Registry => registry_host(text),
            LocationKind::GitLabProject => split_host(text),
        };
        host.eq_ignore_ascii_case(&self.host) && port == self.port
    }

    fn registry(host: String, port: Option<u16>, path: String) -> Location {
        Location {
            host,
            port,
            path,
            kind: LocationKind::Registry,
        }
    }
}

/// A registry `host[:port]` in the order entries use ([`RegistryPrefix::
/// parse_entry`]): [`HostName`] first (`:443` dropped), then
/// [`canonical_host`], so `index.docker.io:443` is `docker.io` (review N1).
fn registry_host(h: &str) -> (String, Option<u16>) {
    let (host, port) = split_host(h);
    (canonical_host(&host), port)
}

/// `host[:port]` as a location keeps it: through [`HostName`] when valid,
/// else as written (it then matches no entry: third-party, the safe side).
fn split_host(h: &str) -> (String, Option<u16>) {
    match HostName::parse(h) {
        Some(n) => (n.host().to_string(), n.port()),
        None => (h.to_string(), None),
    }
}

/// A `trusted-registries` / `pin.own` entry (P §11.2): a canonical host,
/// an optional port and an optional path; matches as a segment prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryPrefix {
    pub host: String,
    pub port: Option<u16>,
    pub path: Option<String>,
}

/// Why an entry is refused. Neither variant carries the user's text
/// (D202): the public one names the matched `PUBLIC_REGISTRIES` constant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryError {
    /// Not `host[:port][/path]` in the accepted form.
    Invalid,
    /// A whole public registry; the matched list entry. Name a path.
    WholePublic(&'static str),
}

impl RegistryPrefix {
    /// `host[:port][/path]`: the host through [`HostName`] and
    /// [`canonical_host`], the path `[a-z0-9._-]+` segments (no empty,
    /// `.` or `..` segment, no trailing `/`); an entry without a path for
    /// a [`public_match`] host is [`EntryError::WholePublic`].
    pub fn parse_entry(s: &str) -> Result<Self, EntryError> {
        let (host, path) = match s.split_once('/') {
            Some((h, p)) => (h, Some(p)),
            None => (s, None),
        };
        let name = HostName::parse(host).ok_or(EntryError::Invalid)?;
        if path.is_some_and(|p| !p.split('/').all(path_segment_ok)) {
            return Err(EntryError::Invalid);
        }
        let host = canonical_host(name.host());
        if path.is_none()
            && let Some(constant) = public_match(&host)
        {
            return Err(EntryError::WholePublic(constant));
        }
        Ok(Self {
            host,
            port: name.port(),
            path: path.map(str::to_string),
        })
    }

    /// A registry location under this prefix: same host (ASCII
    /// case-insensitive), the port when the entry names one, the path on a
    /// segment boundary. A GitLab project location never matches (D191).
    pub fn matches(&self, l: &Location) -> bool {
        l.kind == LocationKind::Registry && self.covers(l, &l.path)
    }

    /// A GitLab project location under this `pin.own` entry (P §8.3, PD45;
    /// D191 amended, Lane A review M3): the host/port rule of [`matches`],
    /// the project path compared ASCII-lowercased (GitLab paths are
    /// case-insensitive). Never used for `trusted-registries`.
    ///
    /// [`matches`]: Self::matches
    pub fn matches_project(&self, l: &Location) -> bool {
        l.kind == LocationKind::GitLabProject && self.covers(l, &l.path.to_ascii_lowercase())
    }

    /// Same host (ASCII case-insensitive), the port when the entry names
    /// one, `path` on a segment boundary.
    fn covers(&self, l: &Location, path: &str) -> bool {
        self.host.eq_ignore_ascii_case(&l.host)
            && self.port.is_none_or(|p| l.port == Some(p))
            && self.path.as_deref().is_none_or(|p| {
                path == p
                    || path
                        .strip_prefix(p)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
    }
}

/// One path segment of an entry: `[a-z0-9._-]+`, not `.` or `..`.
fn path_segment_ok(seg: &str) -> bool {
    !matches!(seg, "" | "." | "..")
        && seg.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

impl fmt::Display for RegistryPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.host)?;
        if let Some(p) = self.port {
            write!(f, ":{p}")?;
        }
        if let Some(p) = &self.path {
            write!(f, "/{p}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(text: &str) -> Location {
        Location::image(&ImageRef::parse(text).expect("test image parses"))
    }

    fn registry(host: &str, port: Option<u16>, path: &str) -> Location {
        Location {
            host: host.into(),
            port,
            path: path.into(),
            kind: LocationKind::Registry,
        }
    }

    #[test]
    fn names_round_trip() {
        for w in Where::ALL {
            assert_eq!(Where::parse(w.as_str()), Some(w));
        }
        for w in [Whose::Own, Whose::ThirdParty] {
            assert_eq!(Whose::parse(w.as_str()), Some(w));
        }
        for s in [Style::Digest, Style::Off] {
            assert_eq!(Style::parse(s.as_str()), Some(s));
        }
        assert_eq!(Where::parse("input-default"), None);
        assert_eq!(Where::parse("recipe"), None);
        assert_eq!(Style::parse("version"), None);
        assert_eq!(Whose::parse("Own"), None);
    }

    #[test]
    fn what_parse() {
        let w = What::parse("gitlab-ci").unwrap();
        assert_eq!((w.plugin.as_str(), w.kind.as_deref()), ("gitlab-ci", None));
        assert_eq!(w.to_string(), "gitlab-ci");
        let w = What::parse("gitlab-ci:include").unwrap();
        assert_eq!(w.kind.as_deref(), Some("include"));
        assert_eq!(w.to_string(), "gitlab-ci:include");
        for bad in ["", ":x", "a:", "a:b:c", "A B", "a b", "a:B"] {
            assert_eq!(What::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn settings_none_is_empty() {
        assert!(Settings::NONE.is_empty());
        let one = Settings {
            min_age_days: Some(0),
            ..Settings::NONE
        };
        assert!(!one.is_empty());
    }

    fn rule(what: Option<&str>, where_: Option<Where>, whose: Option<Whose>) -> Rule {
        Rule {
            what: what.map(|w| What::parse(w).unwrap()),
            where_,
            whose,
            set: Settings::NONE,
            key: (1, 0, 0, 0),
            label: "r".into(),
        }
    }

    /// The spec of `matches`, written per selector.
    fn expected(r: &Rule, s: &Subject) -> bool {
        r.what
            .as_ref()
            .is_none_or(|w| w.plugin == s.plugin && w.kind.as_deref().is_none_or(|k| k == s.kind))
            && r.where_.is_none_or(|w| w == s.where_)
            && r.whose.is_none_or(|w| s.whose == Some(w))
    }

    #[test]
    fn rule_matches_selectors() {
        let whats = [
            None,
            Some("gitlab-ci"),
            Some("helm"),
            Some("gitlab-ci:image"),
            Some("gitlab-ci:include"),
            Some("helm:image"),
            Some("helm:include"),
        ];
        let wheres = [
            None,
            Some(Where::Literal),
            Some(Where::Variable),
            Some(Where::VariablePart),
        ];
        let whoses = [None, Some(Whose::Own), Some(Whose::ThirdParty)];
        let (mut hits, mut misses) = (0, 0);
        for what in whats {
            for where_ in wheres {
                for whose in whoses {
                    let r = rule(what, where_, whose);
                    for plugin in ["gitlab-ci", "helm"] {
                        for kind in ["image", "include"] {
                            for sw in Where::ALL {
                                for sh in whoses {
                                    let s = Subject {
                                        plugin,
                                        kind,
                                        where_: sw,
                                        whose: sh,
                                    };
                                    let want = expected(&r, &s);
                                    assert_eq!(r.matches(&s), want, "{r:?} vs {s:?}");
                                    if want {
                                        hits += 1;
                                    } else {
                                        misses += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(hits > 0 && misses > 0, "the grid exercises both outcomes");
    }

    #[test]
    fn whose_selector_never_matches_unknown_whose() {
        let s = Subject {
            plugin: "helm",
            kind: "image",
            where_: Where::Literal,
            whose: None,
        };
        for w in [Whose::Own, Whose::ThirdParty] {
            assert!(!rule(None, None, Some(w)).matches(&s));
        }
        assert!(rule(None, None, None).matches(&s));
    }

    #[test]
    fn selectors_counts_the_set_ones() {
        assert_eq!(rule(None, None, None).selectors(), 0);
        assert_eq!(rule(Some("helm"), None, None).selectors(), 1);
        assert_eq!(
            rule(Some("helm"), Some(Where::Literal), Some(Whose::Own)).selectors(),
            3
        );
    }

    /// §G.3.
    #[test]
    fn location_of_images() {
        assert_eq!(
            image("alpine:3.20"),
            registry("docker.io", None, "library/alpine")
        );
        assert_eq!(
            image("index.docker.io/x/y:1"),
            registry("docker.io", None, "x/y")
        );
        assert_eq!(
            image("registry.example.com:5000/team/app:1"),
            registry("registry.example.com", Some(5000), "team/app")
        );
        assert_eq!(
            image("registry-1.docker.io/alpine:1"),
            registry("docker.io", None, "library/alpine")
        );
        // `:443` is dropped before the alias is canonicalised, as for
        // entries (one order, review N1).
        assert_eq!(
            image("index.docker.io:443/myorg/app:1"),
            registry("docker.io", None, "myorg/app")
        );
        assert_eq!(
            image("docker.io:443/alpine:1"),
            registry("docker.io", None, "library/alpine")
        );
        assert!(entry("docker.io/myorg").matches(&image("index.docker.io:443/myorg/app:1")));
    }

    #[cfg(feature = "helm-repo")]
    #[test]
    fn location_of_helm_repository_charts() {
        for (repo, host, port, path) in [
            ("https://H.example/x/", "h.example", None, "x/redis"),
            ("https://h.example:443", "h.example", None, "redis"),
            (
                "http://h.example:8080/a/b",
                "h.example",
                Some(8080),
                "a/b/redis",
            ),
        ] {
            let repo = crate::helmrepo::RepoUrl::parse(repo).unwrap();
            assert_eq!(
                Location::helm_chart(&repo, "redis"),
                Location {
                    host: host.into(),
                    port,
                    path: path.into(),
                    kind: LocationKind::Registry,
                }
            );
        }
    }

    #[test]
    fn location_of_charts_and_projects() {
        let c = ChartRef::parse("oci://registry.example.com:5000/charts/app:1.0").unwrap();
        assert_eq!(
            Location::chart(&c),
            registry("registry.example.com", Some(5000), "charts/app")
        );
        let p = Location::project("GitLab.Example.com:443", "Group/App");
        assert_eq!(p.kind, LocationKind::GitLabProject);
        assert_eq!(
            (p.host.as_str(), p.port, p.path.as_str()),
            ("gitlab.example.com", None, "Group/App")
        );
        assert_eq!(
            Location::project("gitlab.example.com:8443", "g/a").port,
            Some(8443)
        );
    }

    fn entry(s: &str) -> RegistryPrefix {
        RegistryPrefix::parse_entry(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn at(host: &str, port: Option<u16>, path: &str) -> Location {
        registry(host, port, path)
    }

    /// PT-C15.
    #[test]
    fn trusted_prefix_matching() {
        let team = entry("registry.example.com/team");
        assert!(team.matches(&image("registry.example.com/team/app:1")));
        assert!(team.matches(&image("registry.example.com:5000/team/app:1")));
        assert!(team.matches(&at("registry.example.com", None, "team")));
        assert!(!team.matches(&image("registry.example.com/teamx/app:1")));
        assert!(!team.matches(&image("registry.example.com/other/team/app:1")));
        assert!(!team.matches(&image("other.example.com/team/app:1")));

        let port = entry("h.example:5000");
        assert!(
            !port.matches(&image("h.example/x:1")),
            "entry port, location none"
        );
        assert!(port.matches(&image("h.example:5000/x:1")));
        assert!(!port.matches(&image("h.example:5001/x:1")));

        let whole = entry("h.example");
        assert!(whole.matches(&image("h.example/any/thing:1")));
        assert!(whole.matches(&image("h.example:5000/any:1")));

        assert!(
            team.matches(&at("Registry.Example.com", None, "team/app")),
            "host case"
        );
        assert!(!team.matches(&Location::project("registry.example.com", "team/app")));
        assert!(!whole.matches(&Location::project("h.example", "g/a")));
    }

    /// PT-C18.
    #[test]
    fn public_registry_needs_path() {
        for (e, constant) in [
            ("docker.io", "docker.io"),
            ("index.docker.io", "docker.io"),
            ("registry-1.docker.io", "docker.io"),
            ("eu.gcr.io", "*.gcr.io"),
            ("europe-docker.pkg.dev", "*.pkg.dev"),
            ("cgr.dev", "cgr.dev"),
            ("lscr.io", "lscr.io"),
        ] {
            assert_eq!(
                RegistryPrefix::parse_entry(e),
                Err(EntryError::WholePublic(constant)),
                "{e}"
            );
        }
        assert!(RegistryPrefix::parse_entry("docker.io/myorg").is_ok());
        assert!(RegistryPrefix::parse_entry("myorg.azurecr.io").is_ok());
        let alias = entry("index.docker.io/myorg");
        assert_eq!(alias.to_string(), "docker.io/myorg");
        assert!(alias.matches(&image("docker.io/myorg/app:1")));
    }

    #[test]
    fn entry_syntax() {
        for bad in [
            "",
            "https://h.example",
            "h.example/",
            "h.example//x",
            "h.example/X",
            "h.example/./x",
            "h.example/../x",
            "u@h.example",
            "h.example:0",
            "*.h.example",
            " h.example",
            "h.example/a b",
            "h.example/a/",
        ] {
            assert_eq!(
                RegistryPrefix::parse_entry(bad),
                Err(EntryError::Invalid),
                "{bad:?}"
            );
        }
        for ok in ["h.example", "H.Example:5000/a/b.c_d-e", "[::1]:5000/x"] {
            assert!(RegistryPrefix::parse_entry(ok).is_ok(), "{ok}");
        }
        assert_eq!(
            entry("H.Example:5000/a/b").to_string(),
            "h.example:5000/a/b"
        );
        assert_eq!(entry("h.example:443/a").port, None, "default port dropped");
    }
}

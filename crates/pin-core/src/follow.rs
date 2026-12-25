//! Following external includes (V §5.3, §6.x; V1e-1a): what a plugin asks
//! to read ([`External`], [`Want`]), what passed admission ([`Admitted`]),
//! why a file is not read ([`NotRead`]) and the user-visible texts of the
//! follow phase (§F.6 of the V1e-1a plan). Generic: no GitLab words.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::diag::WarnClass;
use crate::git::is_commit_sha;
use crate::git::read_at::{GitReadError, Located, Miss, Unusable};
use crate::origin::FileId;
use crate::plugin::ProjectEnv;
use crate::policy::ProjectPath;
use crate::registry_host::host_key;
use crate::share::{TEXT_MAX, clip};
use crate::term::escape;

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

/// Wants decided per followed file (D546): GitLab expands at most 150
/// includes per pipeline (the model's `MAX_INCLUDES`), so a followed file's
/// later wants are only counted as not read at the limit. Its list of wants
/// may end after one more (D701). Run files are the project's own, metered
/// with its model.
pub const MAX_WANTS_PER_FILE: usize = 151;

/// What `Plugin::externals` walks (D506).
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// Round 0: the run files' includes (VD55 applies).
    Run,
    /// Later rounds: only the followed files inserted in the previous round.
    Followed(&'a [FileId]),
}

/// Which layers an entry came from (D472): `Repo` serves only wants of the
/// repository's own files (VD59, row 73).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Repo,
    Trusted,
}

/// What a `[plugins.gitlab-ci.sources]` entry names (V §5.3, D482).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A local path (global or trusted group layer): its verdict is
    /// [`LocalCopies::entry`] (D650, D651).
    Local { path: String },
    /// A URL: `project` on `host` (`host_key` form; VD44 checks the resolve set at read time).
    GitLab { host: String, project: ProjectPath },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEntry {
    /// The key as written in the config: the notes print it (VD74, D475).
    pub key: String,
    /// `"global"`, `"group"` or `"repository"`, rendered `<layer> config`.
    pub layer: &'static str,
    pub source: Source,
}

/// Per project (parsed, ASCII-lowercased): `(repo, trusted)` (D472).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources(BTreeMap<String, (Option<SourceEntry>, Option<SourceEntry>)>);

impl Sources {
    /// The builder calls it nearest layer first; a slot keeps its first entry.
    pub fn insert(&mut self, slot: Slot, project: &ProjectPath, e: SourceEntry) {
        let (repo, trusted) = self
            .0
            .entry(project.as_str().to_ascii_lowercase())
            .or_default();
        match slot {
            Slot::Repo => repo,
            Slot::Trusted => trusted,
        }
        .get_or_insert(e);
    }

    /// The entry for a want of `project`, and its slot; `in_followed_file`
    /// sees only the trusted one (row 73).
    pub(crate) fn found(
        &self,
        project: &str,
        in_followed_file: bool,
    ) -> Option<(Slot, &SourceEntry)> {
        let key = ProjectPath::parse(project)?.as_str().to_ascii_lowercase();
        let (repo, trusted) = self.0.get(&key)?;
        let repo = repo.as_ref().filter(|_| !in_followed_file);
        repo.map(|e| (Slot::Repo, e))
            .or(trusted.as_ref().map(|e| (Slot::Trusted, e)))
    }

    /// [`Sources::found`] without the slot.
    pub fn entry(&self, project: &str, in_followed_file: bool) -> Option<&SourceEntry> {
        self.found(project, in_followed_file).map(|(_, e)| e)
    }
}

/// Which source a read went through (D477).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Via {
    Api,
    Url,
    /// A local copy's git objects (D652).
    Local,
}

/// Where a local copy was found, in source order (D651).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LocalKind {
    /// A `sources` path.
    Sources,
    /// A repository of the run.
    Run,
    /// A direct child of a listed group folder (D606).
    Group,
}

/// A checkout that may serve a project's files (D640).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalCopy {
    /// Canonical.
    pub dir: PathBuf,
    /// `dir` for messages: relative to the cwd, escaped, clipped; empty for
    /// [`LocalKind::Sources`], whose directory is never printed (D654).
    pub shown: String,
    /// The origin's host (`host_key` form): the file host of what is read
    /// from it (D652).
    pub host: String,
    /// The origin's path.
    pub project: ProjectPath,
    pub kind: LocalKind,
    /// Another user's, and not a listed folder's child: not read (D648).
    pub foreign: bool,
}

/// Why a `sources` path gives no copy (D650).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalRefusal {
    /// Not a checkout of the entry's project.
    NotCheckout,
    /// Owned by another user (D648).
    Foreign,
}

/// The local copies of a run, found and qualified by the caller (D640).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalCopies {
    /// The verdict on each `sources` path, by ASCII-lowercased project.
    entries: BTreeMap<String, Result<LocalCopy, LocalRefusal>>,
    /// The copies found without an entry.
    auto: Vec<LocalCopy>,
}

impl LocalCopies {
    /// The verdict on the `sources` path of `key`; the first one stays.
    pub fn set_entry(&mut self, key: &ProjectPath, v: Result<LocalCopy, LocalRefusal>) {
        let key = key.as_str().to_ascii_lowercase();
        self.entries.entry(key).or_insert(v);
    }

    /// A copy found without an entry (`Run` or `Group`), kept in source
    /// order, then push order (VD39, VD43).
    pub fn push_auto(&mut self, c: LocalCopy) {
        let at = self.auto.partition_point(|x| x.kind <= c.kind);
        self.auto.insert(at, c);
    }

    /// The verdict on the `sources` path of `project`.
    pub fn entry(&self, project: &str) -> Option<&Result<LocalCopy, LocalRefusal>> {
        let key = ProjectPath::parse(project)?.as_str().to_ascii_lowercase();
        self.entries.get(&key)
    }

    /// The copies of `project` on `host` found without an entry, in source
    /// order: the origin's host and path are the want's (VD48).
    pub fn candidates<'a>(
        &'a self,
        host: &'a str,
        project: &'a str,
    ) -> impl Iterator<Item = &'a LocalCopy> {
        let host = host_key(host);
        self.auto.iter().filter(move |c| {
            host.as_ref() == Some(&c.host) && c.project.as_str().eq_ignore_ascii_case(project)
        })
    }
}

/// Finds a file in a local copy without reading it (D641).
pub(crate) trait Locate {
    fn locate(
        &self,
        c: &LocalCopy,
        git_ref: Option<&str>,
        file: &str,
    ) -> Result<Located, GitReadError>;
}

/// A read that passed `admit` (D443, D507), or of a local copy (D652): no
/// public constructor; `host` in `host_key` form (D512).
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
/// `route_is_crate_private` (V1e-1b, D471):
/// ```compile_fail,E0603
/// let env = pin_core::plugin::ProjectEnv::default();
/// let e = pin_core::follow::External::Refused(pin_core::follow::Refusal::NotFollowed);
/// let _ = pin_core::follow::route(&env, &e, false);
/// ```
/// `sources_types_are_public` (V1e-1b, D482), the twin of `route_is_crate_private`:
/// ```
/// use pin_core::follow::{Slot, Source, SourceEntry, Sources};
/// let p = pin_core::policy::ProjectPath::parse("teama/ci-lib").unwrap();
/// let url = Source::GitLab { host: "gitlab.example.com".into(), project: p.clone() };
/// let local = Source::Local { path: "/srv/ci-lib".into() };
/// let mut sources = Sources::default();
/// for (slot, source) in [(Slot::Repo, url), (Slot::Trusted, local)] {
///     let layer = "global";
///     sources.insert(slot, &p, SourceEntry { key: "teama/ci-lib".into(), layer, source });
/// }
/// let _ = sources.entry("teama/ci-lib", false);
/// let env = pin_core::plugin::ProjectEnv { api_sources: true, sources, ..Default::default() };
/// let _ = env;
/// ```
/// `local_copies_are_public` (V1e-2a, D640), the twin of `locate_is_crate_private`:
/// ```
/// use pin_core::follow::{LocalCopies, LocalCopy, LocalKind, LocalRefusal};
/// let project = pin_core::policy::ProjectPath::parse("teama/ci-lib").unwrap();
/// let copy = LocalCopy {
///     dir: "/srv/ci-lib".into(),
///     shown: "../ci-lib".into(),
///     host: "gitlab.example.com".into(),
///     project: project.clone(),
///     kind: LocalKind::Run,
///     foreign: false,
/// };
/// let mut local = LocalCopies::default();
/// local.set_entry(&project, Err(LocalRefusal::NotCheckout));
/// local.push_auto(copy);
/// let _ = local.entry("teama/ci-lib");
/// let _ = local.candidates("gitlab.example.com", "teama/ci-lib").count();
/// let env = pin_core::plugin::ProjectEnv { local, ..Default::default() };
/// let _ = env;
/// ```
/// `locate_is_crate_private` (V1e-2a, D640):
/// ```compile_fail,E0603
/// use pin_core::follow::Locate;
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Admitted {
    host: String,
    project: ProjectPath,
    git_ref: Option<String>,
    file: String,
}

impl Admitted {
    /// A file of the local copy `c`: its address is the copy's origin, not
    /// the host the include names (D652, VD59). No switch, no host test:
    /// nothing is sent (VD66).
    fn local(c: &LocalCopy, git_ref: Option<&str>, file: &str) -> Self {
        Self {
            host: c.host.clone(),
            project: c.project.clone(),
            git_ref: git_ref.map(Into::into),
            file: file.into(),
        }
    }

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

    /// The address read, as a followed file's `external` (D476).
    pub(crate) fn external(&self) -> External {
        External::Project {
            host: self.host.clone(),
            project: self.project.as_str().into(),
            git_ref: self.git_ref.clone(),
            file: self.file.clone(),
        }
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
    /// A transport error (D578): `could not be read (<text>)`; read
    /// through a `sources` entry, [`entry_failed`]'s tail instead, so the
    /// request URL never shows (VD74).
    Transport { text: String, class: String },
}

/// Why a file found in a local copy is not read: size and encoding as on
/// the API path (D645).
pub(crate) fn unread(e: GitReadError) -> NotRead {
    let why = match e {
        GitReadError::TooLarge => TOO_LARGE,
        GitReadError::NotUtf8 => NOT_UTF8,
        GitReadError::Unusable(Unusable::Spent) => READS_SPENT,
        GitReadError::NotFound(_) | GitReadError::Unusable(_) => BAD_OBJECT,
    };
    NotRead::Unreadable(why.into())
}

/// Admission (§F.3, D444): the only way to an [`Admitted`] that is requested.
/// Order (D444): `NotFollowed`, the switch, the plugin's own refusal, the
/// resolve set, the allowed host, the parsed path (VD75), the path prefix.
pub(crate) fn admit(env: &ProjectEnv, e: &External) -> Result<Admitted, NotRead> {
    admit_with(env, e, NO_LOCAL_COPY)
}

/// `admit` when the local sources did not serve `e`: `local` says why (the
/// `<local>` of the reasons, D654).
fn admit_with(env: &ProjectEnv, e: &External, local: &str) -> Result<Admitted, NotRead> {
    let off = not_read_off(local);
    admit_on(env, e, env.api_includes, &off, local, Slot::Repo)
}

/// `admit` with the switch of `via` (`Url`: `api_sources`, `SOURCES_OFF`),
/// for a same-source read (D477). A read of a local copy is not admitted
/// (VD66): what the copy does not serve is the API's.
pub(crate) fn admit_as(env: &ProjectEnv, e: &External, via: Via) -> Result<Admitted, NotRead> {
    match via {
        Via::Api | Via::Local => admit(env, e),
        // The file that names `e` was itself read from this host, project and
        // ref, so its entry has passed the test for its slot (D682).
        Via::Url => {
            let slot = Slot::Trusted;
            admit_on(env, e, env.api_sources, SOURCES_OFF, NO_LOCAL_COPY, slot)
        }
    }
}

/// D477: `e` names the (host, project, ref) of `file`, the address a
/// followed file was read from.
pub(crate) fn same_source(file: &External, e: &External) -> bool {
    let (
        External::Project {
            host: h1,
            project: p1,
            git_ref: r1,
            ..
        },
        External::Project {
            host: h2,
            project: p2,
            git_ref: r2,
            ..
        },
    ) = (file, e)
    else {
        return false;
    };
    let host = host_key(h1).is_some_and(|k| host_key(h2) == Some(k));
    host && p1.eq_ignore_ascii_case(p2) && r1 == r2
}

/// `admit_with` with the switch `on` (else the note `off`), for a host that
/// an entry of `slot` may name.
fn admit_on(
    env: &ProjectEnv,
    e: &External,
    on: bool,
    off: &str,
    local: &str,
    slot: Slot,
) -> Result<Admitted, NotRead> {
    let (host, project, git_ref, file) = match e {
        External::Refused(Refusal::NotFollowed) => return Err(NotRead::NotFollowed),
        _ if !on => return Err(NotRead::Note(off.into())),
        External::Refused(Refusal::Unreadable(w)) => return Err(NotRead::Unreadable(w.clone())),
        External::Project {
            host,
            project,
            git_ref,
            file,
        } => (host, project, git_ref, file),
    };
    let parsed = ProjectPath::parse(project);
    let key = may_read(env, slot, host, parsed.as_ref()).map_err(|why| match (why, &parsed) {
        (Denied::NotEnabled, _) => NotRead::Unreadable(unknown_host(host)),
        (Denied::Path(h), Some(p)) => NotRead::Note(not_allowed_for(local, &h, p)),
        (Denied::Host(h) | Denied::Path(h), _) => NotRead::Note(not_allowed(local, &h)),
    })?;
    let Some(p) = parsed else {
        return Err(NotRead::Note(invalid_path(local)));
    };
    Ok(Admitted {
        host: key,
        project: p,
        git_ref: git_ref.clone(),
        file: file.clone(),
    })
}

/// Which sources a route tries (D660): all alternatives of a want go
/// through the local ones before the API is asked for any.
#[derive(Clone, Copy)]
pub(crate) enum Pass<'a> {
    /// The `sources` entry (its URL, if used, decides), then the copies found
    /// without one: the run's repositories, the group folders' checkouts
    /// (D651).
    Local,
    /// `Local` without the entry: its URL was used, and its project moved
    /// (D474, D651).
    Moved,
    /// The API, after the miss `local` (the `<local>` of a reason, D654).
    Api { local: &'a str },
}

/// What one pass found for a want (D473, D651).
#[derive(Default)]
pub(crate) struct Routed {
    /// A URL entry was passed over.
    pub note: Option<String>,
    /// Unusable copies were passed over (D662).
    pub notes: Vec<String>,
    /// Checkouts that are not read (D650, D648).
    pub warns: Vec<(WarnClass, String)>,
    /// `None`: no local source serves the want; never after [`Pass::Api`].
    pub read: Option<Result<(Admitted, Via), NotRead>>,
    /// Why the first copy tried does not serve the want (D654).
    pub first_miss: Option<String>,
    /// The entry the read goes through; `None` for the API and same-source
    /// reads.
    pub used: Option<SourceEntry>,
    /// What a [`Via::Local`] read reads.
    pub local: Option<(LocalCopy, Located)>,
}

/// The source order (D651) for the pass `pass`: nothing is read yet, and a
/// local source needs no switch (VD66).
pub(crate) fn route(
    env: &ProjectEnv,
    loc: &dyn Locate,
    e: &External,
    in_followed_file: bool,
    pass: Pass<'_>,
) -> Routed {
    let mut r = Routed::default();
    match (pass, e) {
        (Pass::Api { local }, _) => {
            r.read = Some(admit_with(env, e, local).map(|a| (a, Via::Api)));
        }
        // The API pass says why.
        (_, External::Refused(_)) => {}
        (
            _,
            External::Project {
                host,
                project,
                git_ref,
                file,
            },
        ) => {
            let at = (git_ref.as_deref(), file.as_str());
            let entry = env.sources.found(project, in_followed_file);
            if let Some((slot, entry)) = entry.filter(|_| !matches!(pass, Pass::Moved)) {
                match &entry.source {
                    Source::GitLab { host, project } => {
                        r.try_url(env, (slot, entry), host, project, at)
                    }
                    Source::Local { .. } => r.try_path(loc, entry, env.local.entry(project), at),
                }
            }
            r.try_found(loc, env.local.candidates(host, project), at);
        }
    }
    r
}

/// `e` in the copy `c` its includer was read from, through the `sources`
/// entry `used` or found without one (D652). `None`: the copy does not have
/// it; [`route`] looks everywhere, there again, and says so.
pub(crate) fn same_copy(
    loc: &dyn Locate,
    c: &LocalCopy,
    used: Option<&SourceEntry>,
    e: &External,
) -> Option<Routed> {
    let External::Project { git_ref, file, .. } = e else {
        return None;
    };
    let mut r = Routed::default();
    let name = used.map_or(LocalAt::Copy(c), LocalAt::Entry);
    r.try_copy(loc, name, c, (git_ref.as_deref(), file));
    r.read.is_some().then_some(r)
}

/// The ref and the file of a want.
type RefFile<'a> = (Option<&'a str>, &'a str);

impl Routed {
    /// The URL of `entry` (D473): an off switch, a host not allowed or a
    /// prefix not covering `project` passes the entry over (a note); a host
    /// that is not enabled for its slot ends the route (VD44, D682).
    fn try_url(
        &mut self,
        env: &ProjectEnv,
        (slot, entry): (Slot, &SourceEntry),
        host: &str,
        project: &ProjectPath,
        (git_ref, file): RefFile<'_>,
    ) {
        let mut passed = |why: &str| self.note = Some(not_used(entry, why));
        if !env.api_sources {
            return passed(SOURCES_OFF);
        }
        let key = match may_read(env, slot, host, Some(project)) {
            Ok(key) => key,
            Err(Denied::NotEnabled) => {
                let why = entry_host_unknown(entry, host);
                self.read = Some(Err(NotRead::Unreadable(why)));
                return;
            }
            Err(Denied::Host(h)) => return passed(&reads_not_allowed(&h)),
            Err(Denied::Path(_)) => return passed(PATH_NOT_ALLOWED),
        };
        let a = Admitted {
            host: key,
            project: project.clone(),
            git_ref: git_ref.map(Into::into),
            file: file.into(),
        };
        self.read = Some(Ok((a, Via::Url)));
        self.used = Some(entry.clone());
    }

    /// The local path of `entry` with its `verdict` (D650): a warning when
    /// it is not looked into. No checkout is no copy, another user's is one
    /// that was tried (D666).
    fn try_path(
        &mut self,
        loc: &dyn Locate,
        entry: &SourceEntry,
        verdict: Option<&Result<LocalCopy, LocalRefusal>>,
        at: RefFile<'_>,
    ) {
        let name = LocalAt::Entry(entry);
        match verdict {
            Some(Ok(c)) => self.try_copy(loc, name, c, at),
            Some(Err(LocalRefusal::Foreign)) => {
                self.warns.push((WarnClass::Trust, entry_foreign(entry)));
                self.missed(name, LocalWhy::Foreign);
            }
            Some(Err(LocalRefusal::NotCheckout)) | None => {
                let text = entry_not_checkout(entry);
                self.warns.push((WarnClass::Follow, text));
            }
        }
    }

    /// The copies `found` without an entry, in source order, until the route
    /// ends; a folder found twice is tried once. Another user's is not looked
    /// into, a warning (D648).
    fn try_found<'a>(
        &mut self,
        loc: &dyn Locate,
        found: impl Iterator<Item = &'a LocalCopy>,
        at: RefFile<'_>,
    ) {
        let mut tried = BTreeSet::new();
        for c in found.filter(|c| tried.insert(&c.dir)) {
            if self.read.is_some() {
                return;
            }
            let name = LocalAt::Copy(c);
            if c.foreign {
                self.warns.push((WarnClass::Trust, foreign_copy(&c.shown)));
                self.missed(name, LocalWhy::Foreign);
            } else {
                self.try_copy(loc, name, c, at);
            }
        }
    }

    /// Looks for the file in `c`, called `name` in the texts. Found, or found
    /// and not readable (D645), it ends the route.
    fn try_copy(
        &mut self,
        loc: &dyn Locate,
        name: LocalAt<'_>,
        c: &LocalCopy,
        (git_ref, file): RefFile<'_>,
    ) {
        let why = match loc.locate(c, git_ref, file) {
            Ok(l) => {
                let a = Admitted::local(c, git_ref, file);
                self.read = Some(Ok((a, Via::Local)));
                self.local = Some((c.clone(), l));
                if let LocalAt::Entry(e) = name {
                    self.used = Some(e.clone());
                }
                return;
            }
            Err(e @ (GitReadError::TooLarge | GitReadError::NotUtf8)) => {
                self.read = Some(Err(unread(e)));
                return;
            }
            Err(GitReadError::NotFound(what)) => LocalWhy::Missing {
                what,
                git_ref,
                file,
            },
            Err(GitReadError::Unusable(why)) => {
                self.notes.push(passed_over(name, why));
                LocalWhy::Unusable(why)
            }
        };
        self.missed(name, why);
    }

    /// The first miss is the want's `<local>` (D654).
    fn missed(&mut self, name: LocalAt<'_>, why: LocalWhy<'_>) {
        self.first_miss.get_or_insert_with(|| local_miss(name, why));
    }
}

/// Whether GitLab is asked before the local copy that has a file is read
/// (VD58).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Upstream {
    /// No: the switch is off, or the ref is a tag of the copy or a commit id.
    Local,
    /// Yes, for the copy's own address.
    Ask(Admitted),
    /// It may not be asked: why.
    Refused(String),
}

/// The file `l`, wanted at `git_ref`, was found at a ref that can move (VD58,
/// D671): neither a tag of the copy nor a commit id.
fn branch_like(git_ref: Option<&str>, l: &Located) -> bool {
    !l.refname.starts_with("refs/tags/") && !git_ref.is_some_and(is_commit_sha)
}

/// Why no request may go to a host.
enum Denied {
    /// It is outside the resolve set, and no entry of the user's own config
    /// that names it is allowed to.
    NotEnabled,
    /// Remote reads to this host (`host_key` form) are not allowed.
    Host(String),
    /// Nor, to this host, for the project.
    Path(String),
}

/// VD44 as D682 amends it: `key` (a `host_key` form) is in the resolve set, or
/// an entry of the user's own config names it and the global `[hosts]` allows
/// remote reads to it.
fn host_enabled(env: &ProjectEnv, slot: Slot, key: &str) -> bool {
    in_resolve_set(env, key) || (slot == Slot::Trusted && env.remote_reads.host_allowed(key))
}

/// The one host test before a request (D444's order, D687): the host enabled
/// for `slot`, allowed, and its path prefixes. The host in `host_key` form.
/// `project`: `None` when it does not parse; only the host is judged then, and
/// the caller refuses.
fn may_read(
    env: &ProjectEnv,
    slot: Slot,
    host: &str,
    project: Option<&ProjectPath>,
) -> Result<String, Denied> {
    let key = host_key(host)
        .filter(|k| host_enabled(env, slot, k))
        .ok_or(Denied::NotEnabled)?;
    if !env.remote_reads.host_allowed(&key) {
        return Err(Denied::Host(key));
    }
    if project.is_some_and(|p| !env.remote_reads.allows(&key, p)) {
        return Err(Denied::Path(key));
    }
    Ok(key)
}

/// The check of `check-upstream` for the file `l` that a copy has at the
/// address `a` ([`Admitted::local`]), whose host is the copy's origin (VD59).
pub(crate) fn upstream(env: &ProjectEnv, a: &Admitted, l: &Located) -> Upstream {
    if !env.check_upstream || !branch_like(a.git_ref(), l) {
        return Upstream::Local;
    }
    let project = a.project();
    // `Repo`: the widening is for `sources` URLs only (D682, §L Q1 (a)).
    match may_read(env, Slot::Repo, a.host(), Some(project)) {
        Ok(_) => Upstream::Ask(a.clone()),
        Err(Denied::NotEnabled) => Upstream::Refused(unknown_host(a.host())),
        Err(Denied::Host(h)) => Upstream::Refused(reads_not_allowed(&h)),
        Err(Denied::Path(h)) => {
            let why = reads_not_allowed(&h);
            Upstream::Refused(format!("{why} for {}", project.as_str()))
        }
    }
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

/// The `<local>` of a want for which no local copy was tried (D654).
pub const NO_LOCAL_COPY: &str = "no local copy";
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
/// D653: a file located in a local copy whose object is broken or gone.
pub const BAD_OBJECT: &str = "its git object in the local copy cannot be read";
/// D697, D700 ([`LOOKUP_CAP`](crate::git::read_at::LOOKUP_CAP),
/// [`WORK_TIME`](crate::git::read_at::WORK_TIME)), after a copy's name.
pub const LOOKUPS_SPENT: &str =
    "is not searched (limit of 1 GiB or 60 s for git folders per run reached)";
/// D700: a file located in a local copy, and no time left to read it.
pub const READS_SPENT: &str = "limit of 60 s for git folders per run reached";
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

// The reasons of an include that neither a local source nor the API
// serves: `local` is its `<local>` (D654); with `NO_LOCAL_COPY`, the consts
// above.

/// Row 82: `api-includes` is off.
pub fn not_read_off(local: &str) -> String {
    format!("{local}; api-includes = false")
}

pub fn invalid_path(local: &str) -> String {
    format!("{local}; invalid project path")
}

pub fn moved(local: &str) -> String {
    format!("{local}; project moved")
}

/// Row 91: remote reads to `h` are not allowed.
pub fn not_allowed(local: &str, h: &str) -> String {
    format!("{local}; {}", reads_not_allowed(h))
}

/// Row 91: remote reads to `h` are not allowed for `p`.
pub fn not_allowed_for(local: &str, h: &str, p: &ProjectPath) -> String {
    format!("{} for {}", not_allowed(local, h), p.as_str())
}

/// `text` of a read, which knows no local source, with the want's `local`
/// for its `no local copy` (D654).
pub(crate) fn relocal(text: String, local: &str) -> String {
    match text.strip_prefix(NO_LOCAL_COPY) {
        Some(end) if end.starts_with("; ") => format!("{local}{end}"),
        _ => text,
    }
}

/// Row 43b: an include host outside the resolve set; C3's `<why>`
/// (`pin-gitlab-ci` `component_gate`).
pub fn unknown_host(h: &str) -> String {
    format!("host not enabled: {h}")
}

/// The line of a note or a warning about the include `label`, which can be
/// text of a followed file: cut (D698).
pub(crate) fn include_line(label: &str, text: &str) -> String {
    format!("include {} {text}", clip(label, TEXT_MAX))
}

/// D504: the one warning at the include limit; the label cut (D698).
pub fn limit_summary(n: usize, first: &str) -> String {
    let first = clip(first, TEXT_MAX);
    format!("{LIMIT}: {n} include(s) not read, first {first}")
}

/// D701: [`limit_summary`] when a followed file can have more includes than
/// were counted.
pub fn limit_summary_cut(n: usize, first: &str) -> String {
    let first = clip(first, TEXT_MAX);
    format!("{LIMIT}: at least {n} include(s) not read, first {first}")
}

/// D505: the one warning for the dropped `follow` warnings.
pub fn overflow_summary(n: usize) -> String {
    format!("{n} more follow warning(s) not shown; each skipped use names its include")
}

/// [`overflow_summary`] when a line of [`upstream_failed`] is among the
/// dropped ones: after it nothing is skipped, so nothing else would tell of
/// the old copy (D686).
pub fn overflow_summary_upstream(n: usize) -> String {
    format!(
        "{n} more follow warning(s) not shown; some say that a file was read from the local copy, \
         as GitLab could not be asked"
    )
}

/// D464.
pub fn catalog_version(v: &str) -> String {
    format!("{v} is a catalog version, not a ref")
}

// The `sources` texts (V1e-1b §F.6, D475): they name the entry's config
// key and layer, never the want's spelling or the URL (VD74).

pub const SOURCES_OFF: &str = "api-sources = false";
/// Row 91 / PD71's sources form for a 3xx: `… is not used (project moved)`.
pub const PROJECT_MOVED: &str = "project moved";
/// Row 91's sources form for a URL project outside its host's
/// `remote-read-paths` (D576): neither the URL's host nor its path, which
/// together are the URL (VD74).
pub const PATH_NOT_ALLOWED: &str = "the URL's project is outside the host's remote-read-paths";

/// `sources entry <K> (<layer> config)`: how every text names an entry.
fn entry_name(e: &SourceEntry) -> String {
    format!("sources entry {} ({} config)", e.key, e.layer)
}

/// `sources entry <K> (<layer> config) is not used (<why>)` (D475, VD74).
pub fn not_used(e: &SourceEntry, why: &str) -> String {
    format!("{} is not used ({why})", entry_name(e))
}

/// D578 (VD74): `sources entry <K> (<layer> config): <class>` (a `could
/// not be read` tail), a read through the entry that failed in transport:
/// the error's class, never its request URL.
pub fn entry_failed(e: &SourceEntry, class: &str) -> String {
    format!("{}: {class}", entry_name(e))
}

/// VD44: `sources entry <K> (<layer> config): host not enabled: <h>` (a
/// `could not be read` tail).
pub fn entry_host_unknown(e: &SourceEntry, h: &str) -> String {
    format!("{}: host not enabled: {h}", entry_name(e))
}

/// D650, a `follow` warning: `sources entry <K> (<layer> config): not a
/// checkout of <K>`.
pub fn entry_not_checkout(e: &SourceEntry) -> String {
    format!("{}: not a checkout of {}", entry_name(e), e.key)
}

/// D650, D648, a `trust` warning: `sources entry <K> (<layer> config):
/// owned by another user`.
pub fn entry_foreign(e: &SourceEntry) -> String {
    format!("{}: owned by another user", entry_name(e))
}

/// A local copy in a text: by its folder as `shown`, or, for the path of a
/// `sources` entry, by the entry: its folder is never printed (D654).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalAt<'a> {
    Copy(&'a LocalCopy),
    Entry(&'a SourceEntry),
}

/// Why a local copy did not serve a want.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalWhy<'a> {
    /// It has no `file` at `git_ref` (`None`: the remote's default branch).
    Missing {
        what: Miss,
        git_ref: Option<&'a str>,
        file: &'a str,
    },
    Unusable(Unusable),
    /// Another user's, so it is not read (D648).
    Foreign,
}

/// The `<local>` of a reason (V §6.1 L2, D654): `local copy <dir> …` or
/// `local copy of sources entry <K> (<layer> config) …`. The ref and the
/// file, the want's text, are escaped and clipped as `<dir>` is (D669).
pub fn local_miss(at: LocalAt<'_>, why: LocalWhy<'_>) -> String {
    let copy = match at {
        LocalAt::Copy(c) => format!("local copy {}", c.shown),
        LocalAt::Entry(e) => format!("local copy of {}", entry_name(e)),
    };
    let why = match why {
        LocalWhy::Missing {
            what,
            git_ref,
            file,
        } => {
            let shown = |text: &str| escape(&clip(text, TEXT_MAX)).into_owned();
            let at = shown(git_ref.unwrap_or("refs/remotes/origin/HEAD"));
            match what {
                Miss::NoRef => format!("has no {at}"),
                Miss::NoFile => format!("has no file {} at {at}", shown(file)),
                // It was one when it was found.
                Miss::NoCheckout => "cannot be opened".into(),
            }
        }
        LocalWhy::Unusable(why) => match why {
            Unusable::Reftable => "uses reftable",
            Unusable::Sha256 => "is a SHA-256 repository",
            Unusable::LacksObject { promisor: true } => "lacks an object (partial clone)",
            Unusable::LacksObject { promisor: false } => "lacks an object",
            Unusable::Open => "cannot be opened",
            Unusable::Spent => LOOKUPS_SPENT,
        }
        .into(),
        LocalWhy::Foreign => "is owned by another user".into(),
    };
    format!("{copy} {why}")
}

/// D662, a `verbose` note: `<local>; it is passed over`, for a copy that
/// cannot be used, whatever later source serves the want.
pub fn passed_over(at: LocalAt<'_>, why: Unusable) -> String {
    let miss = local_miss(at, LocalWhy::Unusable(why));
    format!("{miss}; it is passed over")
}

/// D655 (VD40), a `verbose` note `include <label> <text>`: `is read from
/// the local copy <dir> at <refname> (<commit>)`, or `is read from sources
/// entry <K> (<layer> config) at …`.
pub fn read_local(c: &LocalCopy, entry: Option<&SourceEntry>, l: &Located) -> String {
    let from = match entry {
        Some(e) => entry_name(e),
        None => format!("the local copy {}", c.shown),
    };
    format!("is read from {from} at {} ({})", l.refname, l.commit)
}

/// VD58, for the file `l` of a copy, whose address is `a`: `<project>@<ref>:
/// read from the local copy at <commit>; GitLab could not be asked (<msg>)`.
pub fn upstream_failed(a: &Admitted, l: &Located, msg: &str) -> String {
    format!("{}; GitLab could not be asked ({msg})", copy_read(a, l))
}

/// VD71: as [`upstream_failed`], without a request: `…; GitLab was not asked
/// (<why>)`.
pub fn upstream_refused(a: &Admitted, l: &Located, why: &str) -> String {
    format!("{}; GitLab was not asked ({why})", copy_read(a, l))
}

/// The ref is the want's text, which a followed file may have written: escaped
/// and cut (D669). The project is the copy's.
fn copy_read(a: &Admitted, l: &Located) -> String {
    let git_ref = escape(&clip(a.git_ref().unwrap_or("HEAD"), TEXT_MAX)).into_owned();
    let (project, commit) = (a.project().as_str(), &l.commit);
    format!("{project}@{git_ref}: read from the local copy at {commit}")
}

/// D648, a `trust` warning: `local copy <dir> is owned by another user; it
/// is not read`.
pub fn foreign_copy(shown: &str) -> String {
    format!("local copy {shown} is owned by another user; it is not read")
}

/// Row 91 without `no local copy`: remote reads to `h` are not allowed.
pub fn reads_not_allowed(h: &str) -> String {
    format!("remote reads to {h} are not allowed")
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

    /// What both passes together give.
    struct Both {
        note: Option<String>,
        warns: Vec<(WarnClass, String)>,
        read: Result<(Admitted, Via), NotRead>,
        used: Option<SourceEntry>,
    }

    /// Both passes over one alternative, no copy having any file.
    fn route(env: &ProjectEnv, e: &External, in_followed_file: bool) -> Both {
        let copies = Copies::default();
        let route = |pass| super::route(env, &copies, e, in_followed_file, pass);
        let r = route(Pass::Local);
        let local = NO_LOCAL_COPY;
        let read = (r.read).or_else(|| route(Pass::Api { local }).read);
        Both {
            note: r.note,
            warns: r.warns,
            read: read.expect("decided"),
            used: r.used,
        }
    }

    /// Without a `sources` entry `route` is `admit` through the API, for a
    /// want of a run file and of a followed file alike.
    #[test]
    fn route_without_sources_is_admit() {
        let wants = [
            on(PRIMARY, "acme/app"),
            on("evil.example", "acme/app"),
            External::Refused(Refusal::NotFollowed),
        ];
        for e in &wants {
            for in_followed_file in [false, true] {
                let r = route(&env(), e, in_followed_file);
                assert_eq!(r.read, admit(&env(), e).map(|a| (a, Via::Api)));
                assert!(r.read.iter().all(|(_, v)| *v != Via::Url));
                assert_eq!((r.note, r.used), (None, None));
            }
        }
    }

    fn src(key: &str, layer: &'static str, source: Source) -> SourceEntry {
        SourceEntry {
            key: key.into(),
            layer,
            source,
        }
    }

    fn url(host: &str, project: &str) -> Source {
        Source::GitLab {
            host: host.into(),
            project: ProjectPath::parse(project).expect("path"),
        }
    }

    fn path(p: &str) -> ProjectPath {
        ProjectPath::parse(p).expect("path")
    }

    /// D472: the builder goes nearest layer first; a slot keeps its first
    /// entry, keyed by the parsed path ASCII-lowercased.
    #[test]
    fn sources_insert_nearest_first() {
        let near = src("TeamA/CI-lib", "repository", url("mirror.example", "m/lib"));
        let far = src("teama/ci-lib", "repository", url("other.example", "o/lib"));
        let g_near = src("teama/ci-lib", "global", url("g1.example", "g/lib"));
        let g_far = src(
            "TEAMA/ci-lib",
            "global",
            Source::Local { path: "/x".into() },
        );
        let mut s = Sources::default();
        s.insert(Slot::Repo, &path("TeamA/CI-lib"), near.clone());
        s.insert(Slot::Trusted, &path("teama/ci-lib"), g_near.clone());
        s.insert(Slot::Repo, &path("teama/ci-lib"), far);
        s.insert(Slot::Trusted, &path("TEAMA/ci-lib"), g_far);
        let want = BTreeMap::from([("teama/ci-lib".to_string(), (Some(near), Some(g_near)))]);
        assert_eq!(s, Sources(want));
    }

    #[test]
    fn sources_insert_slots_independent() {
        let r = src("a/b", "repository", url("r.example", "r/b"));
        let t = src("a/b", "global", url("t.example", "t/b"));
        let (mut rt, mut tr, mut only) =
            (Sources::default(), Sources::default(), Sources::default());
        rt.insert(Slot::Repo, &path("a/b"), r.clone());
        rt.insert(Slot::Trusted, &path("a/b"), t.clone());
        tr.insert(Slot::Trusted, &path("a/b"), t.clone());
        tr.insert(Slot::Repo, &path("a/b"), r.clone());
        only.insert(Slot::Trusted, &path("a/b"), t.clone());
        assert_eq!(rt, tr);
        let both = BTreeMap::from([("a/b".to_string(), (Some(r), Some(t.clone())))]);
        assert_eq!(rt, Sources(both));
        assert_eq!(
            only,
            Sources(BTreeMap::from([("a/b".to_string(), (None, Some(t)))]))
        );
    }

    /// Both slots of `a/b` (the given ones), keyed as written `A/b`.
    fn sources_of(repo: Option<&SourceEntry>, trusted: Option<&SourceEntry>) -> Sources {
        let mut s = Sources::default();
        for (slot, e) in [(Slot::Repo, repo), (Slot::Trusted, trusted)] {
            if let Some(e) = e {
                s.insert(slot, &path("A/b"), e.clone());
            }
        }
        s
    }

    fn repo_entry() -> SourceEntry {
        src("A/b", "repository", url("repo.example", "r/b"))
    }

    fn trusted_entry() -> SourceEntry {
        src("a/B", "global", url("trusted.example", "t/b"))
    }

    /// Row 73 (VD59): the repository slot serves only the run's own files.
    #[test]
    fn sources_entry_repo_only_for_run_wants() {
        let s = sources_of(Some(&repo_entry()), None);
        assert_eq!(s.entry("a/b", false), Some(&repo_entry()));
        assert_eq!(s.entry("a/b", true), None);
    }

    /// D472, VD75: GitLab compares paths case-insensitively.
    #[test]
    fn sources_entry_case_insensitive() {
        let s = sources_of(None, Some(&trusted_entry()));
        for spelling in ["a/b", "A/B", "A/b"] {
            for followed in [false, true] {
                assert_eq!(s.entry(spelling, followed), Some(&trusted_entry()));
            }
        }
        assert_eq!(s.entry("a/bb", false), None);
    }

    /// D472: a followed want falls back to the trusted slot under a
    /// repository entry; a run want takes the repository's.
    #[test]
    fn sources_entry_trusted_under_repo() {
        let s = sources_of(Some(&repo_entry()), Some(&trusted_entry()));
        assert_eq!(s.entry("A/B", false), Some(&repo_entry()));
        assert_eq!(s.entry("A/B", true), Some(&trusted_entry()));
    }

    /// D682: an entry comes with the slot it is in, over every slot subset and
    /// both flags.
    #[test]
    fn sources_found_names_slot() {
        let (r, t) = (repo_entry(), trusted_entry());
        for repo in [None, Some(&r)] {
            for trusted in [None, Some(&t)] {
                let s = sources_of(repo, trusted);
                let of_repo = repo.map(|e| (Slot::Repo, e));
                let of_trusted = trusted.map(|e| (Slot::Trusted, e));
                assert_eq!(s.found("a/B", false), of_repo.or(of_trusted));
                assert_eq!(s.found("a/B", true), of_trusted);
            }
        }
    }

    /// VD75: the want's project is parsed first; what does not parse has no
    /// entry (and `admit` refuses it later).
    #[test]
    fn sources_entry_unparseable_project_none() {
        let s = sources_of(Some(&repo_entry()), Some(&trusted_entry()));
        assert_eq!(s.entry("a/b", false), Some(&repo_entry()));
        for p in ["a/b/", "/a/b", "a//b", "a/./b", "a/%62", "a", "", "a/b "] {
            for followed in [false, true] {
                assert_eq!(s.entry(p, followed), None, "{p:?}");
            }
        }
    }

    /// Row 73 (S1) over every slot subset, both flags and three spellings.
    #[test]
    fn sources_entry_never_repo_for_followed() {
        let (r, t) = (repo_entry(), trusted_entry());
        for repo in [None, Some(&r)] {
            for trusted in [None, Some(&t)] {
                let s = sources_of(repo, trusted);
                for spelling in ["a/b", "A/B", "a/B"] {
                    let run = s.entry(spelling, false);
                    let followed = s.entry(spelling, true);
                    assert_eq!(run, repo.or(trusted), "{repo:?} {trusted:?} {spelling}");
                    assert_eq!(followed, trusted, "{repo:?} {trusted:?} {spelling}");
                    assert!(followed.is_none_or(|e| e.layer != "repository"));
                }
            }
        }
    }

    /// A copy at `/w/<dir>` of `project` on `host`.
    fn copy(kind: LocalKind, dir: &str, host: &str, project: &str) -> LocalCopy {
        LocalCopy {
            dir: format!("/w/{dir}").into(),
            shown: dir.into(),
            host: host.into(),
            project: path(project),
            kind,
            foreign: false,
        }
    }

    /// The `sources` entry of `key` with a local path.
    fn local_entry(key: &str, layer: &'static str) -> SourceEntry {
        let path = "/srv/secret".into();
        src(key, layer, Source::Local { path })
    }

    /// The names of `s`'s candidates for `project` on `host`, in order.
    fn shown<'a>(s: &'a LocalCopies, host: &'a str, project: &'a str) -> Vec<&'a str> {
        s.candidates(host, project)
            .map(|c| c.shown.as_str())
            .collect()
    }

    /// D647, VD75: the verdict of a `sources` path is found under any
    /// spelling of its project; the first one set stays.
    #[test]
    fn local_entry_case_insensitive() {
        let c = copy(LocalKind::Sources, "lib", PRIMARY, "teama/ci-lib");
        let mut s = LocalCopies::default();
        s.set_entry(&path("TeamA/CI-lib"), Ok(c.clone()));
        s.set_entry(&path("teama/ci-lib"), Err(LocalRefusal::NotCheckout));
        s.set_entry(&path("teama/other"), Err(LocalRefusal::Foreign));
        for spelling in ["teama/ci-lib", "TEAMA/CI-LIB", "TeamA/CI-lib"] {
            assert_eq!(s.entry(spelling), Some(&Ok(c.clone())), "{spelling}");
        }
        assert_eq!(s.entry("TeamA/Other"), Some(&Err(LocalRefusal::Foreign)));
        for none in ["teama/ci-lib2", "teama/ci-lib/", "/teama/ci-lib", ""] {
            assert_eq!(s.entry(none), None, "{none:?}");
        }
        // An entry is no candidate: it is source (1), not (2) or (3).
        assert_eq!(shown(&s, PRIMARY, "teama/ci-lib"), Vec::<&str>::new());
    }

    /// D651: a copy found without an entry serves only its origin's host
    /// (`host_key` form) and project (case-insensitive).
    #[test]
    fn local_candidates_host_must_match() {
        let mut s = LocalCopies::default();
        s.push_auto(copy(LocalKind::Run, "a", PRIMARY, "TeamA/lib"));
        s.push_auto(copy(LocalKind::Run, "b", "other.example", "teama/lib"));
        s.push_auto(copy(LocalKind::Run, "c", "h.example:8443", "teama/lib"));
        for (host, want) in [
            (PRIMARY, vec!["a"]),
            ("GitLab.example.com:443", vec!["a"]),
            ("other.example", vec!["b"]),
            ("h.example:8443", vec!["c"]),
            ("h.example", vec![]),
            ("evil.example", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(shown(&s, host, "teama/LIB"), want, "{host:?}");
        }
        for project in ["teama/lib2", "lib", "teama/lib/", ""] {
            let none = Vec::<&str>::new();
            assert_eq!(shown(&s, PRIMARY, project), none, "{project:?}");
        }
    }

    /// VD39: the run's repositories before the group folders' children,
    /// whatever the push order.
    #[test]
    fn local_candidates_run_before_group() {
        let mut s = LocalCopies::default();
        for (kind, dir) in [
            (LocalKind::Group, "g1"),
            (LocalKind::Run, "r1"),
            (LocalKind::Group, "g2"),
            (LocalKind::Run, "r2"),
        ] {
            s.push_auto(copy(kind, dir, PRIMARY, "a/b"));
        }
        assert_eq!(shown(&s, PRIMARY, "a/b"), ["r1", "r2", "g1", "g2"]);
    }

    /// Property (VD43): over every interleaving of six pushes of both kinds
    /// and of two projects, the candidates are the kind-stable sort of the
    /// pushes of the project.
    #[test]
    fn local_candidates_order_kept() {
        const N: usize = 6;
        for bits in 0..1usize << (2 * N) {
            let pushes: Vec<LocalCopy> = (0..N)
                .map(|i| {
                    let kind = match bits >> i & 1 {
                        0 => LocalKind::Run,
                        _ => LocalKind::Group,
                    };
                    let project = ["a/b", "c/d"][bits >> (N + i) & 1];
                    copy(kind, &i.to_string(), PRIMARY, project)
                })
                .collect();
            let mut s = LocalCopies::default();
            pushes.iter().for_each(|c| s.push_auto(c.clone()));
            for project in ["a/b", "c/d"] {
                let mut want: Vec<&LocalCopy> = pushes
                    .iter()
                    .filter(|c| c.project.as_str() == project)
                    .collect();
                want.sort_by_key(|c| c.kind);
                let got: Vec<&LocalCopy> = s.candidates(PRIMARY, project).collect();
                assert_eq!(got, want, "{bits:#b} {project}");
            }
        }
    }

    const MIRROR: &str = "mirror.example";

    /// `teamA/lib` (repository config) → `https://mirror.example/m/lib`.
    fn lib_entry() -> SourceEntry {
        src("teamA/lib", "repository", url(MIRROR, "m/lib"))
    }

    /// `env()` with `api-sources` on, `mirror.example` in the resolve set
    /// and allowed, and `entry` for `teama/lib` in the repository slot.
    fn url_env(entry: SourceEntry) -> ProjectEnv {
        let mut env = ProjectEnv {
            api_sources: true,
            gitlab_hosts: vec!["Mirror.example:443".into()],
            ..env()
        };
        env.remote_reads.hosts.insert(MIRROR.into(), None);
        env.sources.insert(Slot::Repo, &path("teama/lib"), entry);
        env
    }

    fn api(env: &ProjectEnv, e: &External) -> Result<(Admitted, Via), NotRead> {
        admit(env, e).map(|a| (a, Via::Api))
    }

    /// D473: without an entry for the want (none, another project's, or a
    /// repository entry for a followed want) `route` is `admit`, over the
    /// `admit` test envs and both switch values.
    #[test]
    fn route_no_entry_is_admit() {
        let mut hosts = env();
        hosts.gitlab_hosts = vec!["Other.example".into()];
        hosts
            .remote_reads
            .hosts
            .insert("other.example".into(), None);
        let envs = [
            env(),
            with_paths(&["acme"]),
            ProjectEnv {
                api_includes: false,
                ..env()
            },
            ProjectEnv {
                remote_reads: RemoteReads::default(),
                ..env()
            },
            hosts,
        ];
        let wants = [
            on(PRIMARY, "acme/app"),
            on("GitLab.Example.com:443", "Acme/App"),
            on(PRIMARY, "acme-evil/x"),
            on("evil.example", "acme/app"),
            on("other.example", "acme/app"),
            on(PRIMARY, "acme/../x"),
            External::Refused(Refusal::NotFollowed),
            External::Refused(Refusal::Unreadable("why".into())),
        ];
        for base in &envs {
            for api_sources in [false, true] {
                let mut other = ProjectEnv {
                    api_sources,
                    ..base.clone()
                };
                let e = src("o/p", "global", url(PRIMARY, "o/p"));
                other.sources.insert(Slot::Trusted, &path("o/p"), e);
                let mut repo = other.clone();
                let e = src("acme/app", "repository", url(PRIMARY, "m/app"));
                repo.sources.insert(Slot::Repo, &path("Acme/App"), e);
                for w in &wants {
                    for (env, followed) in [(&other, false), (&other, true), (&repo, true)] {
                        let r = route(env, w, followed);
                        assert_eq!(r.read, api(env, w), "{w:?}");
                        assert_eq!((r.note, r.used), (None, None), "{w:?}");
                    }
                }
            }
        }
    }

    /// D473: the switch first (V §10): an off switch is the reason even for
    /// a URL host outside the resolve set; then `admit` decides.
    #[test]
    fn route_switch_first() {
        let w = on(PRIMARY, "TeamA/lib");
        let unknown = src("teamA/lib", "repository", url("unknown.example", "m/lib"));
        for entry in [lib_entry(), unknown] {
            let env = ProjectEnv {
                api_sources: false,
                ..url_env(entry.clone())
            };
            let r = route(&env, &w, false);
            assert_eq!(r.note, Some(not_used(&entry, SOURCES_OFF)));
            assert_eq!(r.read, api(&env, &w));
            assert!(r.read.is_ok());
            assert_eq!(r.used, None);
        }
    }

    /// VD44: a URL host outside the resolve set makes the include
    /// unreadable; no fallback to the include host.
    #[test]
    fn route_vd44_unreadable() {
        let entry = src("teamA/lib", "repository", url("unknown.example", "m/lib"));
        let mut env = url_env(entry.clone());
        env.remote_reads
            .hosts
            .insert("unknown.example".into(), None);
        let w = on(PRIMARY, "teama/lib");
        assert!(admit(&env, &w).is_ok());
        let r = route(&env, &w, false);
        let why = entry_host_unknown(&entry, "unknown.example");
        assert_eq!(r.read, Err(NotRead::Unreadable(why)));
        assert_eq!((r.note, r.used), (None, None));
    }

    /// `env()` with `api-sources` on and the entry of `teama/lib` in `slot`
    /// naming `MIRROR`, which the global `[hosts]` allows (`paths`) but the
    /// repository does not list.
    fn widened_env(slot: Slot, paths: Option<Option<Vec<PathPrefix>>>) -> ProjectEnv {
        let mut env = ProjectEnv {
            api_sources: true,
            ..env()
        };
        let layer = match slot {
            Slot::Repo => "repository",
            Slot::Trusted => "global",
        };
        let entry = src("teamA/lib", layer, url(MIRROR, "m/lib"));
        env.sources.insert(slot, &path("teama/lib"), entry);
        let hosts = &mut env.remote_reads.hosts;
        hosts.extend(paths.map(|ps| (MIRROR.into(), ps)));
        env
    }

    /// D682 (N1, option B): an entry of the user's own config may name any
    /// host that the global `[hosts]` allows, for a want of a run file and of
    /// a followed file.
    #[test]
    fn route_trusted_host_widened() {
        let env = widened_env(Slot::Trusted, Some(None));
        for followed in [false, true] {
            let r = route(&env, &on(PRIMARY, "teama/lib"), followed);
            let (a, via) = r.read.expect("read");
            assert_eq!((a.host(), via), (MIRROR, Via::Url));
            assert_eq!(a.project().as_str(), "m/lib");
            assert_eq!(r.note, None);
        }
    }

    /// D682, VD44: the same entry of a repository gets no new right.
    #[test]
    fn route_repo_entry_not_widened() {
        let env = widened_env(Slot::Repo, Some(None));
        let r = route(&env, &on(PRIMARY, "teama/lib"), false);
        let why = "sources entry teamA/lib (repository config): host not enabled: mirror.example";
        assert_eq!(r.read, Err(NotRead::Unreadable(why.into())));
        assert_eq!((r.note, r.used), (None, None));
    }

    /// VD44: a host that the global `[hosts]` does not allow is not enabled,
    /// whoever names it.
    #[test]
    fn route_trusted_host_not_in_hosts() {
        let env = widened_env(Slot::Trusted, None);
        let r = route(&env, &on(PRIMARY, "teama/lib"), false);
        let why = "sources entry teamA/lib (global config): host not enabled: mirror.example";
        assert_eq!(r.read, Err(NotRead::Unreadable(why.into())));
    }

    /// D682: the widened host's `remote-read-paths` still hold.
    #[test]
    fn route_trusted_widened_prefix_kept() {
        let prefix = |p| Some(vec![PathPrefix::parse(p).expect("prefix")]);
        let w = on(PRIMARY, "teama/lib");
        let env = widened_env(Slot::Trusted, Some(prefix("other")));
        let r = route(&env, &w, false);
        let entry = src("teamA/lib", "global", url(MIRROR, "m/lib"));
        assert_eq!(r.note, Some(not_used(&entry, PATH_NOT_ALLOWED)));
        assert_eq!(r.read, api(&env, &w));
        let env = widened_env(Slot::Trusted, Some(prefix("m")));
        assert_eq!(route(&env, &w, false).used, Some(entry));
    }

    /// Property (D682, U10): a URL entry is read iff its host is allowed and
    /// is in the resolve set, or the entry is the user's own; and no other
    /// read is wider: the include's own host needs the resolve set.
    #[test]
    fn route_widened_iff() {
        for slot in [Slot::Repo, Slot::Trusted] {
            for listed in [false, true] {
                for allowed in [false, true] {
                    let mut env = widened_env(slot, allowed.then_some(None));
                    env.gitlab_hosts.extend(listed.then(|| MIRROR.into()));
                    let r = route(&env, &on(PRIMARY, "teama/lib"), false);
                    let by_entry = r.read.is_ok_and(|(_, via)| via == Via::Url);
                    let want = allowed && (listed || slot == Slot::Trusted);
                    assert_eq!(by_entry, want, "{slot:?} {listed} {allowed}");
                    let other = admit(&env, &on(MIRROR, "teama/other"));
                    assert_eq!(other.is_ok(), allowed && listed, "{slot:?}");
                    env.check_upstream = true;
                    let asks = matches!(check_main(&env, MIRROR), Upstream::Ask(_));
                    assert_eq!(asks, allowed && listed, "{slot:?}: Q1 (a)");
                }
            }
        }
    }

    /// Row 91: a URL host not allowed for remote reads passes the entry
    /// over; `admit` then reads the include from its own host.
    #[test]
    fn route_host_not_allowed_passed_over() {
        let mut env = url_env(lib_entry());
        env.remote_reads.hosts.remove(MIRROR);
        let w = on(PRIMARY, "teama/lib");
        let r = route(&env, &w, false);
        let why = reads_not_allowed(MIRROR);
        assert_eq!(r.note, Some(not_used(&lib_entry(), &why)));
        assert_eq!(r.read, api(&env, &w));
        assert!(r.read.is_ok());
        assert_eq!(r.used, None);
    }

    /// Row 91: an allowed URL host whose paths do not cover the URL project.
    #[test]
    fn route_prefix_passed_over() {
        let mut env = url_env(lib_entry());
        let ps = vec![PathPrefix::parse("m-evil").expect("prefix")];
        env.remote_reads.hosts.insert(MIRROR.into(), Some(ps));
        let w = on(PRIMARY, "teama/lib");
        let r = route(&env, &w, false);
        assert_eq!(r.note, Some(not_used(&lib_entry(), PATH_NOT_ALLOWED)));
        assert_eq!(r.read, api(&env, &w));
        assert_eq!(r.used, None);
    }

    /// D650: a local path without a checkout is passed over with a warning,
    /// whatever the switch.
    #[test]
    fn route_local_passed_over() {
        let local = src(
            "teamA/lib",
            "global",
            Source::Local {
                path: "/srv".into(),
            },
        );
        for api_sources in [false, true] {
            let mut env = ProjectEnv {
                api_sources,
                ..env()
            };
            env.sources
                .insert(Slot::Trusted, &path("teama/lib"), local.clone());
            let w = on(PRIMARY, "teama/lib");
            for followed in [false, true] {
                let r = route(&env, &w, followed);
                let warning = (WarnClass::Follow, entry_not_checkout(&local));
                assert_eq!((r.warns, r.note), (vec![warning], None));
                assert_eq!(r.read, api(&env, &w));
                assert_eq!(r.used, None);
            }
        }
    }

    /// What each copy, by its folder, answers; without an answer it has no
    /// such ref. Logs the questions.
    #[derive(Default)]
    struct Copies {
        answers: Vec<(&'static str, Result<Located, GitReadError>)>,
        asked: std::cell::RefCell<Vec<String>>,
    }

    impl Locate for Copies {
        fn locate(
            &self,
            c: &LocalCopy,
            git_ref: Option<&str>,
            file: &str,
        ) -> Result<Located, GitReadError> {
            let dir = c.dir.display().to_string();
            let asked = format!("{dir} {} {file}", git_ref.unwrap_or("-"));
            self.asked.borrow_mut().push(asked);
            let answer = self.answers.iter().find(|a| a.0 == dir);
            answer.map_or(Err(GitReadError::NotFound(Miss::NoRef)), |a| a.1.clone())
        }
    }

    fn located() -> Located {
        Located {
            refname: "refs/tags/v1".into(),
            commit: "c".repeat(40),
            blob: "b".repeat(40),
            size: 5,
        }
    }

    /// [`located`], found at `refname`.
    fn found_at(refname: &str) -> Located {
        Located {
            refname: refname.into(),
            ..located()
        }
    }

    /// Every ref as an include writes it, with every name a copy can have it
    /// at (VD50): its folders, and the commit id itself.
    fn refs_and_names() -> Vec<(Option<String>, String)> {
        let sha = "0123456789abcdef".repeat(3)[..40].to_owned();
        let refs = [
            "v1".to_owned(),
            "refs/tags/v1".to_owned(),
            sha.clone(),
            sha[..39].to_owned(),
            sha.to_uppercase(),
        ];
        let mut all = vec![(None, "refs/remotes/origin/HEAD".to_owned())];
        for r in refs {
            for folder in ["refs/tags", "refs/remotes/origin", "refs/heads"] {
                all.push((Some(r.clone()), format!("{folder}/{r}")));
            }
        }
        all.push((Some(sha.clone()), sha));
        all
    }

    /// D671: a ref that can move: the default branch and what is found as a
    /// branch; not a tag, not a commit id, also when a branch is named so.
    #[test]
    fn branch_like_table() {
        let sha = &"0123456789abcdef".repeat(3)[..40];
        let upper = sha.to_uppercase();
        let is = |git_ref: Option<&str>, at: &str| branch_like(git_ref, &found_at(at));
        assert!(is(None, "refs/remotes/origin/HEAD"));
        assert!(is(Some("v1"), "refs/remotes/origin/v1"));
        assert!(is(Some("v1"), "refs/heads/v1"));
        assert!(!is(Some("v1"), "refs/tags/v1"));
        assert!(!is(Some(sha), sha));
        assert!(!is(Some(sha), &format!("refs/remotes/origin/{sha}")));
        for branch in [&sha[..39], &upper] {
            let at = format!("refs/heads/{branch}");
            assert!(is(Some(branch), &at), "{branch}");
        }
    }

    /// `env()` with `check-upstream` on, and no other switch.
    fn check_env() -> ProjectEnv {
        ProjectEnv {
            api_includes: false,
            check_upstream: true,
            ..env()
        }
    }

    /// The address of `ci/a.yml` at `git_ref` in a copy of `teama/lib` on
    /// `host`.
    fn in_copy(host: &str, git_ref: Option<&str>) -> Admitted {
        let c = copy(LocalKind::Run, "lib", host, "teama/lib");
        Admitted::local(&c, git_ref, "ci/a.yml")
    }

    /// The check of a file that the copy has at the branch `main`.
    fn check_main(env: &ProjectEnv, host: &str) -> Upstream {
        let main = found_at("refs/remotes/origin/main");
        upstream(env, &in_copy(host, Some("main")), &main)
    }

    /// D672, D444: the switch comes first; off, no reason is given for a host
    /// that could not be asked anyway.
    #[test]
    fn upstream_off_is_local() {
        let mut env = ProjectEnv {
            check_upstream: false,
            ..check_env()
        };
        env.api_includes = true;
        for host in [PRIMARY, "evil.example"] {
            assert_eq!(check_main(&env, host), Upstream::Local, "{host}");
        }
        env.remote_reads = RemoteReads::default();
        assert_eq!(check_main(&env, PRIMARY), Upstream::Local);
    }

    /// D671, D672: a tag of the copy and a commit id are not expected to
    /// move: no request, and no reason, whatever the host.
    #[test]
    fn upstream_tag_and_sha_local() {
        let sha = "a".repeat(40);
        for (git_ref, at) in [("v1", "refs/tags/v1"), (&sha, &sha)] {
            for host in [PRIMARY, "evil.example"] {
                let a = in_copy(host, Some(git_ref));
                let got = upstream(&check_env(), &a, &found_at(at));
                assert_eq!(got, Upstream::Local, "{at} {host}");
            }
        }
    }

    fn refused(why: &str) -> Upstream {
        Upstream::Refused(why.into())
    }

    /// D672: a host outside the resolve set, though the user allows it.
    #[test]
    fn upstream_host_not_enabled() {
        let mut env = check_env();
        env.remote_reads.hosts.insert(MIRROR.into(), None);
        let why = refused("host not enabled: mirror.example");
        assert_eq!(check_main(&env, MIRROR), why);
    }

    /// VD71: a host of the resolve set that the user does not allow.
    #[test]
    fn upstream_host_not_allowed() {
        let mut env = check_env();
        env.remote_reads = RemoteReads::default();
        let why = refused("remote reads to gitlab.example.com are not allowed");
        assert_eq!(check_main(&env, PRIMARY), why);
    }

    /// Row 91: an allowed host whose paths do not cover the copy's project.
    #[test]
    fn upstream_path_not_covered() {
        let env = ProjectEnv {
            check_upstream: true,
            ..with_paths(&["team"])
        };
        let why = "remote reads to gitlab.example.com are not allowed for teama/lib";
        assert_eq!(check_main(&env, PRIMARY), refused(why));
        let env = ProjectEnv {
            check_upstream: true,
            ..with_paths(&["TeamA"])
        };
        assert!(matches!(check_main(&env, PRIMARY), Upstream::Ask(_)));
    }

    /// D672 (VD59, row 74): what is asked is the address that a read of the
    /// copy is recorded under, the copy's origin, not the include's host.
    #[test]
    fn upstream_asks_the_copys_address() {
        let mut env = path_env(Some(Ok(lib_copy())));
        env.check_upstream = true;
        env.gitlab_hosts = vec!["other.example".into()];
        for host in [PRIMARY, "other.example"] {
            env.remote_reads.hosts.insert(host.into(), None);
        }
        let main = found_at("refs/heads/main");
        let copies = Copies {
            answers: vec![("/w/lib", Ok(main.clone()))],
            ..Copies::default()
        };
        let e = project(PRIMARY, "teama/lib", Some("main"), "ci/a.yml");
        let (a, _) = (local_pass(&env, &copies, &e).read)
            .expect("decided")
            .expect("read");
        let at = project("other.example", "TeamA/Lib", Some("main"), "ci/a.yml");
        assert_eq!(a.external(), at);
        assert_eq!(upstream(&env, &a, &main), Upstream::Ask(a));
    }

    /// Property (U1, D672): GitLab is asked iff the switch is on, the ref can
    /// move, the host is in the resolve set and allowed, and its paths cover
    /// the project; a refusal has a reason only when the ref can move.
    #[test]
    fn upstream_ask_iff() {
        let prefix = |p| Some(vec![PathPrefix::parse(p).expect("prefix")]);
        let allowed = [None, Some(None), Some(prefix("teama")), Some(prefix("x"))];
        let mut asked = 0;
        for on in [false, true] {
            for (git_ref, at) in refs_and_names() {
                for enabled in [false, true] {
                    for (n, paths) in allowed.iter().enumerate() {
                        let mut env = check_env();
                        env.check_upstream = on;
                        env.gitlab_hosts.extend(enabled.then(|| MIRROR.into()));
                        let hosts = &mut env.remote_reads.hosts;
                        hosts.extend(paths.clone().map(|ps| (MIRROR.into(), ps)));
                        let (a, l) = (in_copy(MIRROR, git_ref.as_deref()), found_at(&at));
                        let moves = branch_like(git_ref.as_deref(), &l);
                        let case = format!("{on} {git_ref:?} {at} {enabled} {n}");
                        match upstream(&env, &a, &l) {
                            Upstream::Ask(asks) => {
                                assert!(on && moves && enabled && matches!(n, 1 | 2), "{case}");
                                assert_eq!(asks, a);
                                asked += 1;
                            }
                            Upstream::Refused(_) => {
                                assert!(on && moves && !(enabled && matches!(n, 1 | 2)), "{case}");
                            }
                            Upstream::Local => assert!(!on || !moves, "{case}"),
                        }
                    }
                }
            }
        }
        assert_eq!(asked, 2 * (refs_and_names().len() - 5 - 3));
    }

    /// Property (V §6.1): branch-like is "absent, or names no local tag and is
    /// not a 40-hex SHA" (lower-case, as the API's commit ids).
    #[test]
    fn branch_like_iff_no_tag_no_sha() {
        let hex = |r: &str| r.len() == 40 && r.chars().all(|c| "0123456789abcdef".contains(c));
        for (git_ref, at) in refs_and_names() {
            let want = match &git_ref {
                None => true,
                Some(r) => at != format!("refs/tags/{r}") && !hex(r),
            };
            let got = branch_like(git_ref.as_deref(), &found_at(&at));
            assert_eq!(got, want, "{git_ref:?} at {at}");
        }
    }

    /// The local sources of `e` for a want of a run file.
    fn local_pass(env: &ProjectEnv, copies: &Copies, e: &External) -> Routed {
        super::route(env, copies, e, false, Pass::Local)
    }

    /// Every switch off, and a local path for `teamA/lib` with this verdict.
    fn path_env(verdict: Option<Result<LocalCopy, LocalRefusal>>) -> ProjectEnv {
        let mut env = ProjectEnv {
            gitlab_primary: PRIMARY.into(),
            ..ProjectEnv::default()
        };
        let (key, entry) = (path("teama/lib"), local_entry("teamA/lib", "global"));
        env.sources.insert(Slot::Trusted, &key, entry);
        if let Some(v) = verdict {
            env.local.set_entry(&key, v);
        }
        env
    }

    /// The copy of [`path_env`]: its origin is on another host.
    fn lib_copy() -> LocalCopy {
        copy(LocalKind::Sources, "lib", "other.example", "TeamA/Lib")
    }

    /// `<local>` of a miss in the copy of [`path_env`].
    fn of_entry(why: &str) -> Option<String> {
        let entry = "sources entry teamA/lib (global config)";
        Some(format!("local copy of {entry} {why}"))
    }

    /// D650–D652, VD66: a qualified path serves the want with no switch on;
    /// the address read is the copy's origin, with the want's ref and file.
    #[test]
    fn route_local_entry_read() {
        let env = path_env(Some(Ok(lib_copy())));
        for in_followed_file in [false, true] {
            let copies = Copies {
                answers: vec![("/w/lib", Ok(located()))],
                ..Copies::default()
            };
            let e = on(PRIMARY, "TEAMA/lib");
            let r = super::route(&env, &copies, &e, in_followed_file, Pass::Local);
            let a = Admitted {
                host: "other.example".into(),
                project: path("TeamA/Lib"),
                git_ref: Some("v1".into()),
                file: "ci/a.yml".into(),
            };
            assert_eq!(r.read, Some(Ok((a, Via::Local))));
            assert_eq!(r.local, Some((lib_copy(), located())));
            assert_eq!(r.used, Some(local_entry("teamA/lib", "global")));
            assert_eq!((r.note, r.warns, r.first_miss), (None, vec![], None));
            assert_eq!(copies.asked.take(), ["/w/lib v1 ci/a.yml"]);
        }
    }

    /// S32, D650, D666: a path that is no checkout of the project gives a
    /// warning and is not looked into; it is no copy, so there is no
    /// `<local>`. The next source decides.
    #[test]
    fn route_local_entry_not_checkout_warns() {
        let w = on(PRIMARY, "teama/lib");
        for verdict in [Some(Err(LocalRefusal::NotCheckout)), None] {
            let (env, copies) = (path_env(verdict), Copies::default());
            let r = local_pass(&env, &copies, &w);
            let entry = local_entry("teamA/lib", "global");
            assert_eq!(r.warns, [(WarnClass::Follow, entry_not_checkout(&entry))]);
            assert_eq!((r.read, r.note, r.first_miss), (None, None, None));
            assert_eq!(copies.asked.take(), Vec::<String>::new());
        }
    }

    /// D648, D666: another user's checkout is not looked into, a `trust`
    /// warning, but it is a copy that was tried.
    #[test]
    fn route_local_entry_foreign_trust() {
        let env = path_env(Some(Err(LocalRefusal::Foreign)));
        let copies = Copies::default();
        let r = local_pass(&env, &copies, &on(PRIMARY, "teama/lib"));
        let entry = local_entry("teamA/lib", "global");
        assert_eq!(r.warns, [(WarnClass::Trust, entry_foreign(&entry))]);
        assert_eq!(r.first_miss, of_entry("is owned by another user"));
        assert_eq!((r.read, r.note), (None, None));
        assert_eq!(copies.asked.take(), Vec::<String>::new());
    }

    /// VD39, D645: what the copy does not have, the next source may; a file
    /// it has but that cannot be read ends the route, as on the API path.
    #[test]
    fn route_local_entry_miss_then_api() {
        let mut env = path_env(Some(Ok(lib_copy())));
        let e = on(PRIMARY, "teama/lib");
        let pass = |env: &ProjectEnv, why| {
            let answers = vec![("/w/lib", Err(why))];
            let copies = Copies {
                answers,
                ..Copies::default()
            };
            local_pass(env, &copies, &e)
        };
        for (why, text) in [
            (GitReadError::NotFound(Miss::NoRef), "has no v1"),
            (
                GitReadError::NotFound(Miss::NoFile),
                "has no file ci/a.yml at v1",
            ),
            (GitReadError::Unusable(Unusable::Reftable), "uses reftable"),
        ] {
            let r = pass(&env, why);
            assert_eq!((r.read, r.local, r.used), (None, None, None), "{why:?}");
            assert_eq!(r.first_miss, of_entry(text));
            assert_eq!((r.note, r.warns), (None, vec![]));
        }
        for (why, text) in [
            (GitReadError::TooLarge, TOO_LARGE),
            (GitReadError::NotUtf8, NOT_UTF8),
        ] {
            let r = pass(&env, why);
            assert_eq!(r.read, Some(Err(NotRead::Unreadable(text.into()))));
        }
        env.api_includes = true;
        env.remote_reads.hosts.insert(PRIMARY.into(), None);
        let r = route(&env, &e, false);
        assert_eq!(r.read, api(&env, &e));
        assert!(r.read.is_ok());
    }

    /// D651, D473: a URL entry that is used decides, whatever copies there
    /// are; one entry shadows another only for the wants it serves.
    #[test]
    fn route_url_used_wins_over_copies() {
        let mut env = url_env(lib_entry());
        let key = path("teama/lib");
        env.sources
            .insert(Slot::Trusted, &key, local_entry("teamA/lib", "global"));
        env.local.set_entry(&key, Ok(lib_copy()));
        for kind in [LocalKind::Run, LocalKind::Group] {
            env.local.push_auto(copy(kind, "lib", PRIMARY, "teama/lib"));
        }
        let copies = having(&["/w/lib"]);
        let via = |in_followed_file| {
            let e = on(PRIMARY, "teama/lib");
            let r = super::route(&env, &copies, &e, in_followed_file, Pass::Local);
            let (a, via) = r.read.expect("decided").expect("read");
            (a.host, via)
        };
        assert_eq!(via(false), (MIRROR.into(), Via::Url));
        assert_eq!(copies.asked.take(), Vec::<String>::new());
        assert_eq!(via(true), ("other.example".into(), Via::Local));
    }

    /// S64: a URL entry that is not used decides nothing: a note, and the
    /// next source.
    #[test]
    fn route_url_off_then_copies() {
        let mut env = ProjectEnv {
            api_sources: false,
            ..url_env(lib_entry())
        };
        let w = on(PRIMARY, "teama/lib");
        let r = local_pass(&env, &having(&["/w/run"]), &w);
        assert_eq!(r.note, Some(not_used(&lib_entry(), SOURCES_OFF)));
        assert_eq!((r.read, r.used, r.first_miss), (None, None, None));
        env.local
            .push_auto(copy(LocalKind::Run, "run", PRIMARY, "teama/lib"));
        let r = local_pass(&env, &having(&["/w/run"]), &w);
        assert_eq!(r.note, Some(not_used(&lib_entry(), SOURCES_OFF)));
        assert_eq!(read_from(&r), Some("run"));
        assert_eq!(r.used, None);
    }

    /// Copies that all have the file, in these folders.
    fn having(dirs: &[&'static str]) -> Copies {
        Copies {
            answers: dirs.iter().map(|dir| (*dir, Ok(located()))).collect(),
            ..Copies::default()
        }
    }

    /// The name of the copy a route reads from.
    fn read_from(r: &Routed) -> Option<&str> {
        let local = matches!(r.read, Some(Ok((_, Via::Local))));
        assert_eq!(local, r.local.is_some());
        r.local.as_ref().map(|(c, _)| c.shown.as_str())
    }

    /// Every switch off, and these copies of `teama/lib` on the primary.
    fn copies_env(copies: &[(LocalKind, &str)]) -> ProjectEnv {
        let mut env = ProjectEnv {
            gitlab_primary: PRIMARY.into(),
            ..ProjectEnv::default()
        };
        for (kind, dir) in copies {
            env.local.push_auto(copy(*kind, dir, PRIMARY, "teama/lib"));
        }
        env
    }

    /// VD39, D651: a repository of the run before one of a group folder; the
    /// next is asked only when the one before does not have the file, and
    /// the first miss is kept.
    #[test]
    fn route_run_repo_before_group() {
        let env = copies_env(&[(LocalKind::Group, "group"), (LocalKind::Run, "run")]);
        let w = on(PRIMARY, "teama/lib");
        let copies = having(&["/w/run", "/w/group"]);
        let r = local_pass(&env, &copies, &w);
        assert_eq!((read_from(&r), &r.first_miss), (Some("run"), &None));
        assert_eq!(copies.asked.take(), ["/w/run v1 ci/a.yml"]);

        let copies = having(&["/w/group"]);
        let r = local_pass(&env, &copies, &w);
        let miss = Some("local copy run has no v1".to_owned());
        assert_eq!((read_from(&r), &r.first_miss), (Some("group"), &miss));
        assert_eq!(copies.asked.take().len(), 2);

        let r = local_pass(&env, &Copies::default(), &w);
        assert_eq!((r.read, r.first_miss), (None, miss));
        assert_eq!((r.note, r.warns), (None, vec![]));
    }

    /// VD48: a copy serves only the host the want names, and only its own
    /// project; it is not even a miss.
    #[test]
    fn route_candidate_other_host_skipped() {
        let env = copies_env(&[(LocalKind::Run, "run"), (LocalKind::Group, "group")]);
        let copies = having(&["/w/run", "/w/group"]);
        for w in [on("other.example", "teama/lib"), on(PRIMARY, "teama/lib2")] {
            let r = local_pass(&env, &copies, &w);
            assert_eq!((r.read, r.first_miss), (None, None), "{w:?}");
        }
        assert_eq!(copies.asked.take(), Vec::<String>::new());
        let r = local_pass(&env, &copies, &on(PRIMARY, "TeamA/Lib"));
        assert_eq!(read_from(&r), Some("run"));
    }

    /// S41, D648: another user's checkout is not looked into, gives one
    /// `trust` warning, though it is found twice, and is a copy that was
    /// tried; the next one serves the want.
    #[test]
    fn route_foreign_candidate_warns_next() {
        let mut env = copies_env(&[(LocalKind::Group, "own")]);
        for kind in [LocalKind::Run, LocalKind::Group] {
            env.local.push_auto(LocalCopy {
                foreign: true,
                ..copy(kind, "theirs", PRIMARY, "teama/lib")
            });
        }
        let w = on(PRIMARY, "teama/lib");
        let miss = Some("local copy theirs is owned by another user".to_owned());
        let warning = (WarnClass::Trust, foreign_copy("theirs"));
        for (has, from) in [(vec!["/w/theirs", "/w/own"], Some("own")), (vec![], None)] {
            let copies = having(&has);
            let r = local_pass(&env, &copies, &w);
            assert_eq!((read_from(&r), &r.first_miss), (from, &miss));
            assert_eq!(r.warns, std::slice::from_ref(&warning));
            assert_eq!(copies.asked.take(), ["/w/own v1 ci/a.yml"]);
        }
    }

    /// VD49, VD66: a listed folder's checkout is read with no switch on, for
    /// a want of a run file and of a followed file; the address read is its
    /// origin. One folder found twice is asked once.
    #[test]
    fn route_listed_child_read() {
        let env = copies_env(&[(LocalKind::Run, "lib"), (LocalKind::Group, "lib")]);
        let e = on("GitLab.Example.com:443", "TEAMA/lib");
        for in_followed_file in [false, true] {
            let r = super::route(
                &env,
                &having(&["/w/lib"]),
                &e,
                in_followed_file,
                Pass::Local,
            );
            assert_eq!(read_from(&r), Some("lib"));
            let read = r.read.expect("decided").expect("read").0.external();
            let want = project(PRIMARY, "teama/lib", Some("v1"), "ci/a.yml");
            assert_eq!(read, want);
        }
        let copies = Copies::default();
        assert_eq!(local_pass(&env, &copies, &e).read, None);
        assert_eq!(copies.asked.take().len(), 1);
    }

    /// Property (D651): with `api-includes` on and the API allowed, a want
    /// is read from the first own copy that has the file, whatever the entry
    /// that did not serve it and the copies before that one.
    #[test]
    fn route_local_hit_never_api() {
        let kinds = [LocalKind::Run, LocalKind::Run, LocalKind::Group];
        let dirs = ["r1", "r2", "g1"];
        let full = ["/w/r1", "/w/r2", "/w/g1"];
        let entries = [
            None,
            Some((lib_entry(), None)),
            Some((local_entry("teamA/lib", "global"), None)),
            Some((
                local_entry("teamA/lib", "global"),
                Some(Err(LocalRefusal::Foreign)),
            )),
            Some((local_entry("teamA/lib", "global"), Some(Ok(lib_copy())))),
        ];
        // Each copy has the file (0), does not (1), or has it and is another
        // user's (2).
        for (n, entry) in entries.iter().enumerate() {
            for states in 0..27usize {
                let state = |i: u32| states / 3usize.pow(i) % 3;
                let mut env = env();
                for (i, kind) in kinds.into_iter().enumerate() {
                    env.local.push_auto(LocalCopy {
                        foreign: state(i as u32) == 2,
                        ..copy(kind, dirs[i], PRIMARY, "teama/lib")
                    });
                }
                if let Some((entry, verdict)) = entry {
                    let key = path("teama/lib");
                    env.sources.insert(Slot::Trusted, &key, entry.clone());
                    if let Some(v) = verdict {
                        env.local.set_entry(&key, v.clone());
                    }
                }
                let first = (0..3).find(|i| state(*i as u32) == 0);
                let has = (0..3).filter(|i| state(*i as u32) != 1).map(|i| full[i]);
                let copies = having(&has.collect::<Vec<_>>());
                let w = on(PRIMARY, "teama/lib");
                assert!(admit(&env, &w).is_ok(), "the API would serve it");
                for in_followed_file in [false, true] {
                    let r = super::route(&env, &copies, &w, in_followed_file, Pass::Local);
                    let want = first.map(|i| dirs[i]);
                    assert_eq!(read_from(&r), want, "{n} {states}");
                    assert_eq!(r.read.is_some(), want.is_some(), "{n} {states}");
                }
            }
        }
    }

    /// D477: same source = the host (`host_key`), the project (ASCII
    /// case-insensitive) and the ref; never a refused want.
    #[test]
    fn same_source_host_project_ref() {
        let at = |host: &str, project: &str, git_ref: Option<&str>| External::Project {
            host: host.into(),
            project: project.into(),
            git_ref: git_ref.map(Into::into),
            file: "x.yml".into(),
        };
        let o = at(MIRROR, "m/lib", Some("v1"));
        assert!(same_source(
            &o,
            &at("Mirror.Example:443", "M/Lib", Some("v1"))
        ));
        assert!(!same_source(&o, &at(PRIMARY, "m/lib", Some("v1"))));
        assert!(!same_source(&o, &at(MIRROR, "m/other", Some("v1"))));
        assert!(!same_source(&o, &at(MIRROR, "m/lib", None)));
        let refused = External::Refused(Refusal::NotFollowed);
        assert!(!same_source(&o, &refused));
        assert!(!same_source(&refused, &refused));
    }

    /// D477: `admit_as(Url)` takes `api-sources` as its switch, `Api` is
    /// `admit`.
    #[test]
    fn admit_as_switch_of_via() {
        let w = on(PRIMARY, "a/b");
        let mut env = ProjectEnv {
            api_includes: false,
            api_sources: true,
            ..env()
        };
        assert!(admit_as(&env, &w, Via::Url).is_ok());
        assert_eq!(admit_as(&env, &w, Via::Api), admit(&env, &w));
        (env.api_includes, env.api_sources) = (true, false);
        let off = Err(NotRead::Note(SOURCES_OFF.into()));
        assert_eq!(admit_as(&env, &w, Via::Url), off);
        assert!(admit_as(&env, &w, Via::Api).is_ok());
    }

    /// D473, D476: the URL's host (`host_key`) and project, the want's ref
    /// and file; the host tests are the URL host's, not the include's.
    #[test]
    fn route_url_admitted() {
        let entry = src(
            "teamA/lib",
            "repository",
            url("Mirror.example:443", "m/lib"),
        );
        let mut env = url_env(entry.clone());
        env.remote_reads.hosts.remove(PRIMARY);
        let w = on(PRIMARY, "TeamA/Lib");
        assert!(admit(&env, &w).is_err(), "the include host is not allowed");
        let r = route(&env, &w, false);
        let a = Admitted {
            host: MIRROR.into(),
            project: path("m/lib"),
            git_ref: Some("v1".into()),
            file: "ci/a.yml".into(),
        };
        assert_eq!(r.read, Ok((a, Via::Url)));
        assert_eq!((r.note, r.used), (None, Some(entry)));
    }

    /// VD74, D475: a note names the entry's config key, never the want's
    /// spelling (followed text, VD62).
    #[test]
    fn route_note_names_config_key() {
        let w = on(PRIMARY, "TEAMA/LIB");
        let mut env = url_env(lib_entry());
        let mut notes = vec![];
        env.api_sources = false;
        notes.push(route(&env, &w, false).note);
        env.api_sources = true;
        env.remote_reads.hosts.remove(MIRROR);
        notes.push(route(&env, &w, false).note);
        let ps = vec![PathPrefix::parse("x").expect("prefix")];
        env.remote_reads.hosts.insert(MIRROR.into(), Some(ps));
        notes.push(route(&env, &w, false).note);
        for n in notes {
            let n = n.expect("a passed-over note");
            assert!(
                n.contains("sources entry teamA/lib (repository config)"),
                "{n}"
            );
            assert!(!n.contains("TEAMA/LIB"), "{n}");
        }
    }

    /// §F.6 (D475): the entry's key and layer, never the URL.
    #[test]
    fn sources_texts_as_in_f6() {
        let p = ProjectPath::parse("teama/ci-lib").expect("path");
        let e = SourceEntry {
            key: "teamA/ci-lib".into(),
            layer: "repository",
            source: Source::GitLab {
                host: "mirror.example".into(),
                project: p.clone(),
            },
        };
        assert_eq!(
            not_used(&e, SOURCES_OFF),
            "sources entry teamA/ci-lib (repository config) is not used (api-sources = false)"
        );
        assert_eq!(
            entry_host_unknown(&e, "mirror.example"),
            "sources entry teamA/ci-lib (repository config): host not enabled: mirror.example"
        );
        assert_eq!(reads_not_allowed("h"), "remote reads to h are not allowed");
        assert_eq!(
            not_used(&e, PATH_NOT_ALLOWED),
            "sources entry teamA/ci-lib (repository config) is not used \
             (the URL's project is outside the host's remote-read-paths)"
        );
    }

    /// §F.6 (D650): the entry's key as written, twice, and its layer.
    #[test]
    fn entry_verdict_texts_as_in_f6() {
        let e = local_entry("teamA/ci-lib", "group");
        assert_eq!(
            entry_not_checkout(&e),
            "sources entry teamA/ci-lib (group config): not a checkout of teamA/ci-lib"
        );
        assert_eq!(
            entry_foreign(&e),
            "sources entry teamA/ci-lib (group config): owned by another user"
        );
        assert_eq!(
            foreign_copy("../lib"),
            "local copy ../lib is owned by another user; it is not read"
        );
    }

    /// §F.6 (D646, D654): every form of `<local>`; a `sources` path is named
    /// by its entry, never by its folder.
    #[test]
    fn local_miss_texts_as_in_f6() {
        let c = copy(LocalKind::Run, "../lib", PRIMARY, "teama/ci-lib");
        let missing = |what, git_ref| LocalWhy::Missing {
            what,
            git_ref,
            file: "ci/a.yml",
        };
        let v1 = Some("v1");
        let lacks = |promisor| LocalWhy::Unusable(Unusable::LacksObject { promisor });
        let all = [
            (missing(Miss::NoRef, v1), "has no v1"),
            (
                missing(Miss::NoRef, None),
                "has no refs/remotes/origin/HEAD",
            ),
            (missing(Miss::NoFile, v1), "has no file ci/a.yml at v1"),
            (
                missing(Miss::NoFile, None),
                "has no file ci/a.yml at refs/remotes/origin/HEAD",
            ),
            (missing(Miss::NoCheckout, v1), "cannot be opened"),
            (LocalWhy::Unusable(Unusable::Reftable), "uses reftable"),
            (
                LocalWhy::Unusable(Unusable::Sha256),
                "is a SHA-256 repository",
            ),
            (lacks(true), "lacks an object (partial clone)"),
            (lacks(false), "lacks an object"),
            (LocalWhy::Unusable(Unusable::Open), "cannot be opened"),
            (
                LocalWhy::Unusable(Unusable::Spent),
                "is not searched (limit of 1 GiB or 60 s for git folders per run reached)",
            ),
            (LocalWhy::Foreign, "is owned by another user"),
        ];
        let e = local_entry("teamA/ci-lib", "global");
        for (why, text) in all {
            let at = LocalAt::Copy(&c);
            assert_eq!(local_miss(at, why), format!("local copy ../lib {text}"));
            assert_eq!(
                local_miss(LocalAt::Entry(&e), why),
                format!("local copy of sources entry teamA/ci-lib (global config) {text}")
            );
        }
    }

    /// §F.6 (D655, VD40): the folder, the ref that matched and the commit;
    /// for a `sources` path the entry instead of the folder.
    #[test]
    fn read_local_texts_as_in_f6() {
        let commit = "c".repeat(40);
        let c = copy(LocalKind::Run, "../lib", PRIMARY, "teama/lib");
        assert_eq!(
            read_local(&c, None, &located()),
            format!("is read from the local copy ../lib at refs/tags/v1 ({commit})")
        );
        let entry = local_entry("teamA/lib", "global");
        assert_eq!(
            read_local(&c, Some(&entry), &located()),
            format!(
                "is read from sources entry teamA/lib (global config) at refs/tags/v1 ({commit})"
            )
        );
    }

    /// §F.3 (VD58, VD71, D673): both lines name the copy's project, the ref
    /// as wanted and the whole commit; the ref can be a followed file's text:
    /// escaped and cut.
    #[test]
    fn upstream_texts_as_in_f3() {
        let c = "c".repeat(40);
        let line = |git_ref, says: fn(&Admitted, &Located, &str) -> String| {
            says(&in_copy(PRIMARY, git_ref), &located(), "why")
        };
        let read = |r: &str| format!("teama/lib@{r}: read from the local copy at {c}; GitLab");
        let long = "r".repeat(10_000);
        for (git_ref, shown) in [
            (None, "HEAD".to_owned()),
            (Some("main"), "main".into()),
            (
                Some("m\u{1b}[31m\u{202e}\n1"),
                "m\\u{1b}[31m\\u{202e}\\u{a}1".into(),
            ),
            (Some(long.as_str()), format!("{}…", "r".repeat(TEXT_MAX))),
        ] {
            let read = read(&shown);
            let failed = format!("{read} could not be asked (why)");
            assert_eq!(line(git_ref, upstream_failed), failed);
            let refused = format!("{read} was not asked (why)");
            assert_eq!(line(git_ref, upstream_refused), refused);
        }
        assert_eq!(
            overflow_summary_upstream(3),
            "3 more follow warning(s) not shown; some say that a file was read from the local \
             copy, as GitLab could not be asked"
        );
    }

    /// Why `e`, a want of a run file, is not read (the tail of a note).
    fn reason(env: &ProjectEnv, copies: &Copies, e: &External) -> String {
        let r = local_pass(env, copies, e);
        assert_eq!(r.read, None);
        let local = r.first_miss.as_deref().unwrap_or(NO_LOCAL_COPY);
        let api = super::route(env, copies, e, false, Pass::Api { local });
        match api.read {
            Some(Err(NotRead::Note(why))) => why,
            read => panic!("{read:?}"),
        }
    }

    /// Copies that answer so, by folder.
    fn failing(answers: &[(&'static str, GitReadError)]) -> Copies {
        Copies {
            answers: answers.iter().map(|(d, e)| (*d, Err(*e))).collect(),
            ..Copies::default()
        }
    }

    const NO_FILE: GitReadError = GitReadError::NotFound(Miss::NoFile);
    const REFTABLE: GitReadError = GitReadError::Unusable(Unusable::Reftable);

    /// D654, V §6.1 L2: every reason names the first miss in source order,
    /// not the last one.
    #[test]
    fn local_reason_first_miss() {
        let mut env = copies_env(&[(LocalKind::Group, "group"), (LocalKind::Run, "run")]);
        let copies = failing(&[("/w/run", NO_FILE), ("/w/group", REFTABLE)]);
        let e = on(PRIMARY, "teama/lib");
        let miss = "local copy run has no file ci/a.yml at v1";
        let off = format!("{miss}; api-includes = false");
        assert_eq!(reason(&env, &copies, &e), off);
        env.api_includes = true;
        let host = format!("{miss}; remote reads to {PRIMARY} are not allowed");
        assert_eq!(reason(&env, &copies, &e), host);
        env.remote_reads = with_paths(&["acme"]).remote_reads;
        let path = format!("{host} for teama/lib");
        assert_eq!(reason(&env, &copies, &e), path);
        let copies = failing(&[("/w/run", REFTABLE), ("/w/group", NO_FILE)]);
        let env = copies_env(&[(LocalKind::Group, "group"), (LocalKind::Run, "run")]);
        let off = "local copy run uses reftable; api-includes = false";
        assert_eq!(reason(&env, &copies, &e), off);
    }

    /// D654: `no local copy` when no copy was tried: there is none for the
    /// want, or its `sources` path is no checkout of the project.
    #[test]
    fn local_reason_none_tried_is_no_local_copy() {
        let e = on(PRIMARY, "teama/lib");
        let other = copies_env(&[(LocalKind::Run, "run")]);
        for (env, e) in [
            (copies_env(&[]), &e),
            (path_env(Some(Err(LocalRefusal::NotCheckout))), &e),
            (other, &on("other.example", "teama/lib")),
        ] {
            assert_eq!(reason(&env, &Copies::default(), e), NOT_READ_OFF);
        }
    }

    /// D654, R8.3-1: a `sources` path is named by its entry, never by its
    /// folder.
    #[test]
    fn local_reason_sources_names_entry() {
        let mut c = lib_copy();
        c.shown = "secret".into();
        c.dir = "/w/secret".into();
        let env = path_env(Some(Ok(c)));
        for (why, text) in [
            (NO_FILE, "has no file ci/a.yml at v1"),
            (REFTABLE, "uses reftable"),
        ] {
            let copies = failing(&[("/w/secret", why)]);
            let got = reason(&env, &copies, &on(PRIMARY, "teama/lib"));
            let miss = of_entry(text).expect("a miss");
            assert_eq!(got, format!("{miss}; api-includes = false"));
            let r = local_pass(&env, &copies, &on(PRIMARY, "teama/lib"));
            assert!(!format!("{:?}", (r.notes, r.warns)).contains("secret"));
        }
    }

    /// D654: a copy is named as `shown`, which is escaped, never by its
    /// folder's raw name.
    #[test]
    fn local_reason_dir_escaped() {
        let mut env = copies_env(&[]);
        let mut c = copy(LocalKind::Group, "x", PRIMARY, "teama/lib");
        c.dir = "/w/li\u{1b}[31mb".into();
        c.shown = crate::term::escape("li\u{1b}[31mb").into_owned();
        env.local.push_auto(c);
        let got = reason(&env, &Copies::default(), &on(PRIMARY, "teama/lib"));
        let want = "local copy li\\u{1b}[31mb has no v1; api-includes = false";
        assert_eq!(got, want);
    }

    /// D669 (VD62): the ref and the file are the want's text, which a
    /// followed file may have written: escaped and clipped as the folder is.
    /// What is said without the include's label holds neither.
    #[test]
    fn local_reason_ref_file_escaped() {
        let env = copies_env(&[(LocalKind::Run, "lib")]);
        let long = "r".repeat(TEXT_MAX + 1);
        let clipped = format!("{}…", "r".repeat(TEXT_MAX));
        let (bad, shown) = ("v\u{1b}[31m\u{202e}\n1", "v\\u{1b}[31m\\u{202e}\\u{a}1");
        for (text, shown) in [(bad, shown), (long.as_str(), clipped.as_str())] {
            for (why, says) in [
                (
                    GitReadError::NotFound(Miss::NoRef),
                    format!("has no {shown}"),
                ),
                (NO_FILE, format!("has no file {shown} at {shown}")),
                (REFTABLE, "uses reftable".into()),
            ] {
                let e = project(PRIMARY, "teama/lib", Some(text), text);
                let copies = failing(&[("/w/lib", why)]);
                let r = super::route(&env, &copies, &e, true, Pass::Local);
                assert_eq!(r.first_miss, Some(format!("local copy lib {says}")));
                assert_eq!((r.note, r.warns), (None, vec![]));
                let noted = r.notes.concat();
                assert!(!noted.contains("rr") && !noted.contains("31m"), "{noted}");
            }
        }
    }

    /// D666: another user's checkout is a copy that was tried, a `sources`
    /// path as one found without an entry.
    #[test]
    fn local_reason_sources_foreign() {
        let e = on(PRIMARY, "teama/lib");
        let env = path_env(Some(Err(LocalRefusal::Foreign)));
        assert_eq!(
            reason(&env, &Copies::default(), &e),
            "local copy of sources entry teamA/lib (global config) is owned by another user; \
             api-includes = false"
        );
        let mut env = copies_env(&[]);
        env.local.push_auto(LocalCopy {
            foreign: true,
            ..copy(LocalKind::Run, "lib", PRIMARY, "teama/lib")
        });
        assert_eq!(
            reason(&env, &Copies::default(), &e),
            "local copy lib is owned by another user; api-includes = false"
        );
    }

    /// Property (D654, §F.6): `<local>` is one of the known forms and names
    /// the first copy tried; it is `no local copy` exactly when none was.
    #[test]
    fn local_reason_closed_set() {
        let says = |git_ref: &str| {
            [
                format!("has no {git_ref}"),
                format!("has no file ci/a.yml at {git_ref}"),
                "cannot be opened".into(),
                "uses reftable".into(),
                "is a SHA-256 repository".into(),
                "lacks an object (partial clone)".into(),
                "lacks an object".into(),
                "is owned by another user".into(),
            ]
        };
        let misses = [
            GitReadError::NotFound(Miss::NoRef),
            NO_FILE,
            GitReadError::NotFound(Miss::NoCheckout),
            REFTABLE,
            GitReadError::Unusable(Unusable::Sha256),
            GitReadError::Unusable(Unusable::LacksObject { promisor: true }),
            GitReadError::Unusable(Unusable::LacksObject { promisor: false }),
            GitReadError::Unusable(Unusable::Open),
        ];
        // A copy misses (0..8), is another user's (8) or is not there (9); an
        // entry's path may also be no checkout (10).
        let (foreign, absent, no_checkout) = (misses.len(), misses.len() + 1, misses.len() + 2);
        for n in 0..11 * 10 * 10 * 2usize {
            let (entry, run, group) = (n % 11, n / 11 % 10, n / 110 % 10);
            let git_ref = (n / 1100 == 0).then_some("v1");
            let mut answers = Vec::new();
            let mut env = match entry {
                _ if entry == absent => copies_env(&[]),
                _ if entry == no_checkout => path_env(Some(Err(LocalRefusal::NotCheckout))),
                _ if entry == foreign => path_env(Some(Err(LocalRefusal::Foreign))),
                _ => {
                    answers.push(("/w/lib", misses[entry]));
                    path_env(Some(Ok(lib_copy())))
                }
            };
            let found = [
                (run, LocalKind::Run, "run"),
                (group, LocalKind::Group, "group"),
            ];
            for ((state, kind, name), dir) in found.into_iter().zip(["/w/run", "/w/group"]) {
                if state != absent {
                    answers.extend(misses.get(state).map(|why| (dir, *why)));
                    env.local.push_auto(LocalCopy {
                        foreign: state == foreign,
                        ..copy(kind, name, PRIMARY, "teama/lib")
                    });
                }
            }
            let e = project(PRIMARY, "teama/lib", git_ref, "ci/a.yml");
            let why = reason(&env, &failing(&answers), &e);
            let local = why.strip_suffix("; api-includes = false").expect("off");
            let first = [
                (entry, "of sources entry teamA/lib (global config)"),
                (run, "run"),
                (group, "group"),
            ];
            let first = first.into_iter().find(|(state, _)| *state <= foreign);
            let Some((_, name)) = first else {
                assert_eq!(local, NO_LOCAL_COPY, "{n}");
                continue;
            };
            let said = local.strip_prefix(&format!("local copy {name} "));
            let forms = says(git_ref.unwrap_or("refs/remotes/origin/HEAD"));
            assert!(
                said.is_some_and(|s| forms.iter().any(|f| f == s)),
                "{n}: {local}"
            );
        }
    }

    /// D654, V1e-1c D500: the texts without a local copy are the forms with
    /// `no local copy`; each form keeps its own end.
    #[test]
    fn consts_equal_no_local_copy_forms() {
        assert_eq!(not_read_off(NO_LOCAL_COPY), NOT_READ_OFF);
        assert_eq!(invalid_path(NO_LOCAL_COPY), INVALID_PATH);
        assert_eq!(moved(NO_LOCAL_COPY), MOVED);
        assert_eq!(not_read_off("L"), "L; api-includes = false");
        assert_eq!(invalid_path("L"), "L; invalid project path");
        assert_eq!(moved("L"), "L; project moved");
        assert_eq!(
            not_allowed("L", "h"),
            "L; remote reads to h are not allowed"
        );
        let p = path("acme/app");
        let of_path = "L; remote reads to h are not allowed for acme/app";
        assert_eq!(not_allowed_for("L", "h", &p), of_path);
        assert_eq!(relocal(MOVED.into(), "L"), moved("L"));
        assert_eq!(relocal(MOVED.into(), NO_LOCAL_COPY), MOVED);
        assert_eq!(relocal("HTTP 500".into(), "L"), "HTTP 500");
        let bad = on(PRIMARY, "acme/../x");
        let why = NotRead::Note(invalid_path("L"));
        assert_eq!(admit_with(&env(), &bad, "L"), Err(why));
    }

    /// D662, V §5.3, S42: a copy that cannot be used gives a note, though a
    /// later source serves the want; a copy without the ref or the file, or
    /// another user's, gives none.
    #[test]
    fn local_unusable_noted() {
        let mut env = path_env(Some(Ok(lib_copy())));
        for (kind, name) in [(LocalKind::Run, "run"), (LocalKind::Group, "group")] {
            env.local.push_auto(copy(kind, name, PRIMARY, "teama/lib"));
        }
        let e = on(PRIMARY, "teama/lib");
        let lacks = GitReadError::Unusable(Unusable::LacksObject { promisor: true });
        let copies = Copies {
            answers: vec![
                ("/w/lib", Err(lacks)),
                ("/w/run", Err(REFTABLE)),
                ("/w/group", Ok(located())),
            ],
            ..Copies::default()
        };
        let r = local_pass(&env, &copies, &e);
        assert_eq!(read_from(&r), Some("group"));
        let notes = [
            "local copy of sources entry teamA/lib (global config) lacks an object (partial \
             clone); it is passed over",
            "local copy run uses reftable; it is passed over",
        ];
        assert_eq!(r.notes, notes);
        assert_eq!((r.note, r.warns), (None, vec![]));
        let copies = failing(&[("/w/run", NO_FILE)]);
        assert_eq!(local_pass(&env, &copies, &e).notes, Vec::<String>::new());
        let env = path_env(Some(Err(LocalRefusal::Foreign)));
        let r = local_pass(&env, &Copies::default(), &e);
        assert_eq!(r.notes, Vec::<String>::new());
    }

    /// D476: the address read, in the form a followed file keeps it.
    #[test]
    fn admitted_external_is_the_address_read() {
        let a = admit(&env(), &on("GitLab.Example.com:443", "acme/app")).expect("admitted");
        let want = project(PRIMARY, "acme/app", Some("v1"), "ci/a.yml");
        assert_eq!(a.external(), want);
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
            Err(NotRead::Note(not_allowed(NO_LOCAL_COPY, PRIMARY)))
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
            Err(NotRead::Note(not_allowed_for(
                NO_LOCAL_COPY,
                PRIMARY,
                &evil
            )))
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
            not_allowed_for(NO_LOCAL_COPY, "h.example", &p),
            "no local copy; remote reads to h.example are not allowed for acme/app"
        );
        assert_eq!(
            limit_summary(3, "project:a/b:x.yml"),
            "include limit 150 reached: 3 include(s) not read, first project:a/b:x.yml"
        );
        assert_eq!(
            limit_summary_cut(3, "project:a/b:x.yml"),
            "include limit 150 reached: at least 3 include(s) not read, first project:a/b:x.yml"
        );
        assert_eq!(
            catalog_version("~latest"),
            "~latest is a catalog version, not a ref"
        );
    }
}

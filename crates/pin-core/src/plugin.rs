//! The plugin contract (spec §6.2): a plugin owns *where* targets are (a pure
//! `scan`) and *policy* (`resolve` turns resolver answers into a [`Finding`]
//! with splices); the core owns resolvers ([`Ctx`]), edits, I/O and the
//! report.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::future::{Future, poll_fn};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::Poll;

use tokio::sync::Semaphore;

use crate::edit::Splice;
pub use crate::files::{ProjectFile, ProjectFiles};
use crate::follow::{Scope, Want};
use crate::git::Remote;
use crate::origin::{Plan, Project, Use};
use crate::policy::{Decision, Location, RemoteReads};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::{Ctx, PassIn, PassOut};
use crate::text::LineIndex;

/// A boxed future that need not be `Send` (futures are joined, never spawned).
pub type LocalBoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// One kind of reference a plugin finds (e.g. gitlab-ci `image`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSpec {
    pub id: &'static str,
    pub help: &'static str,
}

/// The enabled kind ids of one plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KindSet(BTreeSet<&'static str>);

impl KindSet {
    /// Every kind (rules turn kinds off, P §8.5).
    pub fn defaults(kinds: &[KindSpec]) -> Self {
        Self(kinds.iter().map(|k| k.id).collect())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains(id)
    }

    pub fn set(&mut self, id: &'static str, on: bool) {
        if on {
            self.0.insert(id);
        } else {
            self.0.remove(id);
        }
    }
}

/// `ignore` patterns (spec §7.1, T-D17) over a plugin's
/// [`Plugin::ignore_key`]: `*` matches any run of characters (incl. `/`,
/// incl. none), `?` exactly one; a pattern matches the whole key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefPatterns(Vec<String>);

impl RefPatterns {
    pub fn new(patterns: impl IntoIterator<Item = String>) -> Self {
        Self(patterns.into_iter().collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Some pattern matches the whole `key`.
    pub fn matches(&self, key: &str) -> bool {
        let key: Vec<char> = key.chars().collect();
        self.0.iter().any(|p| {
            let p: Vec<char> = p.chars().collect();
            wildcard(&p, &key)
        })
    }
}

/// Whole-string wildcard match (`*`, `?`) over chars: two pointers,
/// backtracking to the last `*`.
fn wildcard(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < s.len() {
        if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// One segment of an `image-paths` pattern (design §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathPat {
    /// A mapping key, matched case-sensitively.
    Key(String),
    /// `*`: exactly one key or sequence index.
    Any,
}

/// One `image-paths` entry: `seg ("." seg)*` matched against a whole
/// YAML value path (design §4). Built by [`ImagePath::parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePath(Vec<PathPat>);

impl ImagePath {
    /// The path syntax of design §4. `Err` is the reason only;
    /// [`ImagePaths::parse_all`] adds the `invalid path "{p}": ` prefix.
    pub fn parse(s: &str) -> Result<Self, String> {
        if s.is_empty() {
            return Err("empty path".into());
        }
        s.split('.')
            .map(|seg| {
                if seg.is_empty() {
                    Err("empty segment".into())
                } else if seg == "*" {
                    Ok(PathPat::Any)
                } else if seg.contains('*') {
                    Err("\"*\" must be a whole segment".into())
                } else if seg.chars().any(char::is_whitespace) {
                    Err("whitespace in a key".into())
                } else {
                    Ok(PathPat::Key(seg.to_string()))
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }

    /// The pattern matches the whole `path`: equal length, each key equal,
    /// `*` a key or an index (never a complex key).
    #[cfg(feature = "yaml")]
    pub fn matches(&self, path: &[crate::yaml::PathSeg]) -> bool {
        use crate::yaml::PathSeg;
        self.0.len() == path.len()
            && self.0.iter().zip(path).all(|(pat, seg)| match (pat, seg) {
                (PathPat::Any, PathSeg::Key(_) | PathSeg::Index(_)) => true,
                (PathPat::Key(k), PathSeg::Key(s)) => k == s,
                _ => false,
            })
    }
}

/// The `image-paths` of one plugin: a value path matches when any entry does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImagePaths(Vec<ImagePath>);

impl ImagePaths {
    /// Every entry parsed, in order; the first bad entry is the error, as
    /// `invalid path at index {i}: {reason}` (0-based; never the path
    /// itself, K decision 17; the caller adds nothing).
    pub fn parse_all<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        paths
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                ImagePath::parse(p).map_err(|e| format!("invalid path at index {i}: {e}"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Some entry matches the whole `path`.
    #[cfg(feature = "yaml")]
    pub fn matches(&self, path: &[crate::yaml::PathSeg]) -> bool {
        self.0.iter().any(|p| p.matches(path))
    }
}

// M-C.T16: folding the parsed `image-paths` of the config layers.
impl ImagePaths {
    /// Append `other`'s entries not already here, in order (the
    /// concatenate-and-deduplicate rule of the `image-paths` strings).
    pub fn extend(&mut self, other: &ImagePaths) {
        for p in &other.0 {
            if !self.0.contains(p) {
                self.0.push(p.clone());
            }
        }
    }
}

#[cfg(test)]
mod image_paths_extend_tests {
    use super::ImagePaths;

    fn paths(p: &[&str]) -> ImagePaths {
        ImagePaths::parse_all(p.iter().copied()).unwrap()
    }

    #[test]
    fn image_paths_extend_dedups_in_order() {
        let mut a = paths(&["a.b", "c.*"]);
        a.extend(&paths(&["c.*", "d", "a.b", "e"]));
        assert_eq!(a, paths(&["a.b", "c.*", "d", "e"]));
        let mut empty = ImagePaths::default();
        empty.extend(&paths(&["x", "x"]));
        assert_eq!(empty, paths(&["x"]));
    }
}

/// What one plugin plans in a file: the enabled kinds, the `ignore`
/// patterns, the `image-paths` (M2) and the helm tag digest option (D143).
/// No `Default` (review-1 N1): the default would be an empty
/// `KindSet` that scans nothing, so a `..Default::default()` would silently
/// disable every kind. Build one with [`From<KindSet>`] instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub kinds: KindSet,
    pub ignore: RefPatterns,
    pub image_paths: ImagePaths,
    /// helm's tag digest option: an image map without a digest key gets the
    /// digest appended to its tag (O2). Read by the helm plugin only. (The
    /// key's name joins this doc via `keys::name` once the key exists.)
    pub tag_digest: bool,
    /// `strict-resolution` for this plugin (D349): the model's strict half,
    /// e.g. a no-match include glob is an error (D348); `From<KindSet>`: true.
    pub strict: bool,
    /// helm's repository aliases (`@name`, `alias:name`): name -> URL.
    pub aliases: BTreeMap<String, String>,
}

impl From<KindSet> for Selection {
    /// `kinds`, nothing ignored, no image paths, `tag_digest` on (the O2
    /// default), `strict` on (D349).
    fn from(kinds: KindSet) -> Self {
        Self {
            kinds,
            ignore: RefPatterns::default(),
            image_paths: ImagePaths::default(),
            tag_digest: true,
            strict: true,
            aliases: BTreeMap::new(),
        }
    }
}

/// One reference, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// 0-based line; the sort key.
    pub line: usize,
    pub kind: &'static str,
    pub reference: String,
    pub old: String,
    pub new: Option<String>,
    pub status: Status,
    /// Borrowed for a fixed text (T26 N4: one per row of a dense file).
    pub reason: Option<Cow<'static, str>>,
    /// Set with `reason` by [`Finding::skipped`]/[`Finding::unresolved`]; `None` on ok/pinned/updated rows, also when they carry a moved-tag or `--version` reason.
    pub reason_class: Option<ReasonClass>,
    /// Empty unless pinned/updated.
    pub edits: Vec<Splice>,
    /// E.g. `helm dependency update charts/app`.
    pub follow_up: Option<String>,
    /// How `reason` reaches a human (M4b-3 moved-tag notices).
    pub notice: Notice,
}

impl Finding {
    /// `status = Skipped` with the skip's reason text and class (D217).
    pub fn skipped(mut self, s: Skip) -> Self {
        self.status = Status::Skipped;
        self.reason = Some(s.text);
        self.reason_class = Some(s.class);
        self
    }

    /// `status = Unresolved` with the skip's reason text and class (D217).
    pub fn unresolved(mut self, s: Skip) -> Self {
        self.status = Status::Unresolved;
        self.reason = Some(s.text);
        self.reason_class = Some(s.class);
        self
    }
}

/// The file does not parse (§6.9): no partial targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanError {
    /// 1-based line, when known.
    pub line: Option<usize>,
    pub msg: String,
}

/// One file as `resolve` sees it (review L3): path, text and its
/// [`LineIndex`], built once per file by [`DynPlugin::plan`].
#[derive(Debug, Clone)]
pub struct Source<'a> {
    pub path: &'a Path,
    /// The path as the report shows it (`Source::new`: `path.display()`).
    pub display: String,
    pub text: &'a str,
    pub lines: LineIndex,
}

impl<'a> Source<'a> {
    pub fn new(path: &'a Path, text: &'a str) -> Self {
        Self::shown(path, &path.display().to_string(), text)
    }

    /// `display` is the path the report shows (D234).
    pub fn shown(path: &'a Path, display: &str, text: &'a str) -> Self {
        Self {
            path,
            display: display.to_string(),
            text,
            lines: LineIndex::new(text),
        }
    }
}

/// Identity shared by [`Plugin`] and [`DynPlugin`]: one method set, so both
/// traits can be in scope without ambiguity.
pub trait PluginMeta {
    /// `"gitlab-ci"`: config key, subcommand, report field.
    fn id(&self) -> &'static str;
    fn kinds(&self) -> &'static [KindSpec];
}

/// What a project's model needs besides its files (V §5.3). `Default`:
/// BA's defaults with `follow` on (D456).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEnv {
    pub git_root: PathBuf,
    pub gitlab_primary: String,
    pub gitlab_explicit: bool,
    /// Config order (D339).
    pub gitlab_hosts: Vec<String>,
    pub origin: Option<Remote>,
    /// `Ctx::own_registry_path()` when a run file names the registry (VD60).
    pub registry_image: Option<Result<String, String>>,
    /// The project model's work budget (`limits.project-units`, D387);
    /// `None` = the plugin's default.
    pub units: Option<usize>,
    /// `plugins.<id>.follow`: external includes are followed (D456).
    pub follow: bool,
    /// `api-includes`: followed files are read through the GitLab Files
    /// API (D456).
    pub api_includes: bool,
    /// The hosts and project paths remote reads may go to (M-C, D456).
    pub remote_reads: RemoteReads,
    /// `api-sources`: `sources` URL entries are read (D481, V1e-1b).
    pub api_sources: bool,
    /// `check-upstream`, after the gate: GitLab is asked before a local copy
    /// for a ref that can move (VD58, D670).
    pub check_upstream: bool,
    /// The effective `[plugins.gitlab-ci.sources]` entries (D482).
    pub sources: crate::follow::Sources,
    /// The local copies of the run (D640, V1e-2a).
    pub local: crate::follow::LocalCopies,
    /// The trusted group folders: P §6.1 conditions 1–4 and 6, each one
    /// `trusted-groups` lists, innermost first, with or without a file,
    /// also under `--config` (D529, T35d D606, T39a D609). V1e-2 may treat
    /// only these as trusted folders whose children are sibling checkouts:
    /// a folder not listed itself (whose file is gated, D601; an unpacked
    /// archive's folders) is never listed here, and no other field lists
    /// one.
    pub group_dirs: Vec<PathBuf>,
    /// Case E can enable some name: the plugin computes `Failed.as_seen`
    /// (D610; `prescan::env` sets it from the policy).
    pub unseen_include: bool,
}

impl Default for ProjectEnv {
    fn default() -> Self {
        Self {
            git_root: PathBuf::new(),
            gitlab_primary: String::new(),
            gitlab_explicit: false,
            gitlab_hosts: Vec::new(),
            origin: None,
            registry_image: None,
            units: None,
            follow: true,
            api_includes: false,
            remote_reads: RemoteReads::default(),
            api_sources: false,
            check_upstream: false,
            sources: crate::follow::Sources::default(),
            local: crate::follow::LocalCopies::default(),
            group_dirs: Vec::new(),
            unseen_include: false,
        }
    }
}

/// The reason of every project default (D350): a plugin without a
/// project model has no policy for uses.
pub const NO_POLICY: &str = "internal: no project policy";

/// A plugin: a pure scan plus per-target policy.
#[allow(async_fn_in_trait)] // no Send bound by design (§6.2): futures are joined, never spawned
pub trait Plugin: PluginMeta {
    type Target;
    /// What `parse_use` makes of a use's value (V §5.3).
    type Parsed;
    /// Pure; targets sorted by (line, start); `Err` = the file does not parse.
    fn scan(&self, path: &Path, text: &str, on: &KindSet) -> Result<Vec<Self::Target>, ScanError>;
    /// Scan with the whole selection (M2). The default ignores
    /// `sel.image_paths`; a plugin that reads them overrides this.
    fn scan_selected(
        &self,
        path: &Path,
        text: &str,
        sel: &Selection,
    ) -> Result<Vec<Self::Target>, ScanError> {
        self.scan(path, text, &sel.kinds)
    }
    /// The key `ignore` patterns match (spec §7.1); `None` = never
    /// ignored.
    fn ignore_key(&self, _t: &Self::Target) -> Option<String> {
        None
    }
    /// Byte offset of a target's token in its file (`Site.span.start`):
    /// the key of the claim join (D373), so the pass plans no target its
    /// model claimed. `None`: never claimed (a plugin with a project model
    /// returns it).
    fn target_start(&self, _t: &Self::Target) -> Option<usize> {
        None
    }
    /// `src` is the scanned file (one [`LineIndex`] per file).
    async fn resolve(&self, ctx: &Ctx, src: &Source<'_>, t: &Self::Target) -> Finding;
    /// The project model (V §5.3); `None`: the plugin has none and every
    /// file stays per-file.
    fn project(
        &self,
        _files: &dyn ProjectFiles,
        _env: &ProjectEnv,
        _sel: &Selection,
    ) -> Option<Project<Self::Target>> {
        None
    }
    /// The external includes to read (D506): `Scope::Run` walks the run
    /// files' includes, `Scope::Followed(ids)` only those followed files, of
    /// each at least the first
    /// [`MAX_WANTS_PER_FILE`](crate::follow::MAX_WANTS_PER_FILE) and one more
    /// (D701).
    fn externals(
        &self,
        _files: &dyn ProjectFiles,
        _env: &ProjectEnv,
        _scope: Scope<'_>,
    ) -> Vec<Want> {
        vec![]
    }
    /// A fetched external file is usable (D460); `Err` is the
    /// `could not be read` tail. `paths` is what the project's path budget
    /// has left (D567, [`crate::yaml::tree_within`]): a file takes its
    /// paths' bytes from it, usable or not (D571: a refused walk is paid
    /// too, a walk cut by the budget takes all that is left, and an
    /// invalid file takes at least its size; D574: so do the walks its tab
    /// retries repeat).
    fn external_ok(&self, _text: &str, _paths: &mut usize) -> Result<(), String> {
        Ok(())
    }
    /// One parse per use (VD63); `text` is the use's composed value.
    fn parse_use(
        &self,
        _u: &Use<Self::Target>,
        _text: &str,
        _env: &ProjectEnv,
    ) -> Result<Self::Parsed, Skip> {
        Err(Skip::new(ReasonClass::Error, NO_POLICY))
    }
    /// Where a parsed use is looked up (the request host, VD63).
    fn location(&self, _p: &Self::Parsed) -> Option<Location> {
        None
    }
    /// The artifact identity of rule 1 (D352); `None` compares the
    /// composed text.
    fn artifact(&self, _p: &Self::Parsed) -> Option<String> {
        None
    }
    /// The tag a resolve-anyway pin records (V §5.9): `Some` only for a use
    /// a use-site digest can pin (an image without a digest); `latest` when
    /// untagged.
    fn pin_tag(&self, _p: &Self::Parsed) -> Option<String> {
        None
    }
    /// Whether a use records its tag in the comment ending its line also
    /// past more flow content (S62 on S55's flow line; D420, §L L13);
    /// `false` keeps V1d-2's rule: the comment right after the token.
    fn recorded_on_line(&self, _p: &Self::Parsed) -> bool {
        false
    }
    /// Whether `u`'s plan consumes the tag it records (D431, security
    /// review 3 M1): only such a use's pin is checked against its record
    /// where the pass cannot write it (D437, D438).
    fn reads_record(&self, _u: &Use<Self::Target>, _p: &Self::Parsed) -> bool {
        true
    }
    /// Whether `token` (a use's token as written, quotes included) holds a
    /// record in its line's comment (D623): it ends in a digest and its own
    /// text names no literal tag. Told from the text alone, so the position
    /// in a list of tags does not move when a variable is unresolved in one
    /// run; every use that reads its record on the line and holds a digest
    /// ([`reads_record`](Plugin::reads_record)) is one.
    fn record_slot(&self, _token: &str) -> bool {
        false
    }
    /// Whether `u` holds a pin and `recorded` is not the tag its value
    /// composes (D420's bump shape), told without a request (D437: only
    /// then does the pass resolve a use in a context file); `false` when
    /// the plugin cannot tell.
    fn record_differs(&self, _u: &Use<Self::Target>, _p: &Self::Parsed, _recorded: &str) -> bool {
        false
    }
    /// The tag `p` composes, the one its record must name (an image's
    /// effective tag); `None` when the plugin cannot tell. D625: a line's
    /// comment keeps a word shared by its images only where it is this tag.
    fn composed_tag(&self, _p: &Self::Parsed) -> Option<String> {
        None
    }
    /// The variable names `text` reads, without `$`, in order, deduped
    /// (VD68).
    fn names_in(&self, _text: &str) -> Vec<String> {
        Vec::new()
    }
    /// The plan for one use (V §5.3); called by the pass (V1d-2, D353)
    /// with the decision the pass made once for the use's group (D389) and
    /// the tag the use records ([`Use::recorded_tag`], D355).
    async fn resolve_use(
        &self,
        _ctx: &Ctx,
        _u: &Use<Self::Target>,
        _p: &Self::Parsed,
        _d: &Decision,
        _recorded: Option<&str>,
    ) -> Plan {
        Plan {
            status: Status::Unresolved,
            reason: Some(Skip::new(ReasonClass::Error, NO_POLICY)),
            edits: Vec::new(),
            comment: None,
            notice: Notice::Plain,
        }
    }
}

/// Object-safe face of [`Plugin`]: scan the selected kinds, drop the
/// targets `sel.ignore` matches (never resolved), then resolve every target
/// with at most `concurrency` (min 1) in flight; findings in target order.
pub trait DynPlugin: PluginMeta {
    /// `display` is the path findings and the policy line show (D234).
    fn plan_shown<'a>(
        &'a self,
        ctx: &'a Ctx,
        path: &'a Path,
        display: &'a str,
        text: &'a str,
        sel: &'a Selection,
        concurrency: usize,
    ) -> LocalBoxFuture<'a, Result<Vec<Finding>, ScanError>>;

    /// [`DynPlugin::plan_shown`] with `path.display()` as the display path.
    fn plan<'a>(
        &'a self,
        ctx: &'a Ctx,
        path: &'a Path,
        text: &'a str,
        sel: &'a Selection,
        concurrency: usize,
    ) -> LocalBoxFuture<'a, Result<Vec<Finding>, ScanError>> {
        Box::pin(async move {
            let display = path.display().to_string();
            self.plan_shown(ctx, path, &display, text, sel, concurrency)
                .await
        })
    }

    /// The project pass (V §5.4, D392) over the run files of `i`: their
    /// rows, or `None` when the plugin has no project model (its files are
    /// then planned one by one).
    fn plan_project<'a>(
        &'a self,
        ctx: &'a Ctx,
        i: PassIn<'a>,
    ) -> LocalBoxFuture<'a, Option<PassOut>>;
}

impl<P: Plugin> DynPlugin for P {
    fn plan_shown<'a>(
        &'a self,
        ctx: &'a Ctx,
        path: &'a Path,
        display: &'a str,
        text: &'a str,
        sel: &'a Selection,
        concurrency: usize,
    ) -> LocalBoxFuture<'a, Result<Vec<Finding>, ScanError>> {
        Box::pin(async move {
            let mut targets = self.scan_selected(path, text, sel)?;
            if !sel.ignore.is_empty() {
                targets.retain(|t| !self.ignore_key(t).is_some_and(|k| sel.ignore.matches(&k)));
            }
            let src = Source::shown(path, display, text);
            let src = &src;
            let sem = Semaphore::new(concurrency.max(1));
            let sem = &sem;
            let futures: Vec<_> = targets
                .iter()
                .map(|t| async move {
                    let _permit = sem.acquire().await.expect("semaphore is never closed");
                    self.resolve(ctx, src, t).await
                })
                .collect();
            Ok(join_all(futures).await)
        })
    }

    fn plan_project<'a>(
        &'a self,
        ctx: &'a Ctx,
        i: PassIn<'a>,
    ) -> LocalBoxFuture<'a, Option<PassOut>> {
        Box::pin(crate::run::plan(self, ctx, i))
    }
}

/// Drive all `futures` concurrently on the current task until each is
/// complete, returning results in input order.
///
/// A stand-in for `futures::future::join_all` so the crate adds no
/// dependencies for this.
pub(crate) async fn join_all<F>(futures: Vec<F>) -> Vec<F::Output>
where
    F: Future,
{
    let mut slots: Vec<Option<std::pin::Pin<Box<F>>>> =
        futures.into_iter().map(|f| Some(Box::pin(f))).collect();
    let mut results: Vec<Option<F::Output>> = (0..slots.len()).map(|_| None).collect();
    poll_fn(|cx| {
        let mut any_pending = false;
        for (i, slot) in slots.iter_mut().enumerate() {
            if let Some(fut) = slot {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(out) => {
                        results[i] = Some(out);
                        *slot = None;
                    }
                    Poll::Pending => any_pending = true,
                }
            }
        }
        if any_pending {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    results
        .into_iter()
        .map(|r| r.expect("completed future has a result"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// H2 (D234): `Source::new` shows the path; `Source::shown` the display.
    #[test]
    fn source_display() {
        let a = Source::new(Path::new("/a/b.yml"), "x");
        assert_eq!(a.display, "/a/b.yml");
        let b = Source::shown(Path::new("/a/b.yml"), "b.yml", "x");
        assert_eq!(b.display, "b.yml");
    }

    /// M8b: no plugin sees an alias unless the config gives it one.
    #[test]
    fn selection_has_no_aliases_by_default() {
        assert!(Selection::from(KindSet::default()).aliases.is_empty());
    }

    /// D143: `tag_digest` is on unless a plugin's options turn it off.
    #[test]
    fn selection_from_kinds_defaults_tag_digest_on() {
        assert!(Selection::from(KindSet::defaults(&[])).tag_digest);
    }

    #[test]
    fn kindset_defaults_contains_set() {
        let kinds = [
            KindSpec { id: "a", help: "" },
            KindSpec { id: "b", help: "" },
        ];
        let mut on = KindSet::defaults(&kinds);
        assert!(on.contains("a"));
        assert!(on.contains("b"));
        assert!(!on.contains("unknown"));
        on.set("a", false);
        assert!(!on.contains("a"));
        on.set("a", true);
        assert!(on.contains("a"));
    }

    /// T-D17: `*` matches any run (incl. `/`, incl. empty), `?` one char,
    /// over the whole key.
    #[test]
    fn wildcard_matches_whole_key() {
        let table = [
            (
                "registry.example.com/legacy/*",
                "registry.example.com/legacy/a/b:1",
                true,
            ),
            ("*/legacy/*", "x/legacy/y", true),
            ("alpine:3.??", "alpine:3.20", true),
            ("alpine:3.??", "alpine:3.2", false),
            ("alpine", "alpine:3", false),
            ("alpine:3", "alpine", false),
            ("*", "", true),
            ("ä?", "äb", true),
            ("a*b*c", "a-b-x-c", true),
            ("a*b*c", "a-c-b", false),
            ("alpine:3.20*", "alpine:3.20@sha256:x", true),
        ];
        for (pattern, key, want) in table {
            let p = RefPatterns::new([pattern.to_string()]);
            assert_eq!(p.matches(key), want, "{pattern} vs {key}");
        }
        let none = RefPatterns::default();
        assert!(none.is_empty());
        assert!(!none.matches(""));
        let two = RefPatterns::new(["a".to_string(), "b*".to_string()]);
        assert!(!two.is_empty());
        assert!(two.matches("a") && two.matches("bc") && !two.matches("c"));
    }

    /// M2: `image-paths` syntax (design §4): the parse reason is the fixed
    /// text the toolkit prints after `invalid path "{p}": `.
    #[test]
    fn image_path_parse() {
        for ok in [
            "spec.inputs.image.default",
            "include.*.inputs.image",
            "*.services.*",
            "image",
            "*",
            "a-b",
            "0",
            "a[0]",
        ] {
            assert!(ImagePath::parse(ok).is_ok(), "{ok}");
        }
        assert_eq!(
            ImagePath::parse("include.*.inputs.image")
                .unwrap()
                .0
                .as_slice(),
            [
                PathPat::Key("include".into()),
                PathPat::Any,
                PathPat::Key("inputs".into()),
                PathPat::Key("image".into()),
            ]
        );
        let errors = [
            ("", "empty path"),
            ("a..b", "empty segment"),
            (".a", "empty segment"),
            ("a.", "empty segment"),
            ("a*", "\"*\" must be a whole segment"),
            ("*a.b", "\"*\" must be a whole segment"),
            ("a.x*y", "\"*\" must be a whole segment"),
            ("a b", "whitespace in a key"),
            ("a.b\tc", "whitespace in a key"),
            ("**", "\"*\" must be a whole segment"),
            ("a.**", "\"*\" must be a whole segment"),
            (".", "empty segment"),
            ("*.", "empty segment"),
            (" ", "whitespace in a key"),
        ];
        for (p, reason) in errors {
            assert_eq!(ImagePath::parse(p), Err(reason.to_string()), "{p:?}");
        }
    }

    /// M2: `ImagePaths::parse_all` keeps the order, stops at the first bad entry and
    /// names it: the `invalid path at index {i}: ` prefix is formatted here (review M2;
    /// never the path itself, K decision 17).
    #[test]
    fn image_paths_parse_all() {
        let set = ImagePaths::parse_all(["a.b", "*"]).unwrap();
        assert!(!set.is_empty());
        assert!(ImagePaths::default().is_empty());
        assert_eq!(
            ImagePaths::parse_all(["a", "b..c"]),
            Err("invalid path at index 1: empty segment".into())
        );
    }

    #[cfg(feature = "yaml")]
    #[test]
    fn image_path_matches() {
        use crate::yaml::PathSeg;
        use crate::yaml::PathSeg::{Complex, Index, Key};
        let k = |s: &str| Key(s.to_string());
        let m = |p: &str, path: &[PathSeg]| ImagePath::parse(p).unwrap().matches(path);
        assert!(m(
            "spec.inputs.image.default",
            &[k("spec"), k("inputs"), k("image"), k("default")]
        ));
        assert!(
            !m(
                "spec.inputs.image",
                &[k("spec"), k("inputs"), k("image"), k("default")]
            ),
            "length"
        );
        assert!(!m("spec.inputs.image", &[k("spec"), k("inputs")]), "length");
        assert!(m(
            "include.*.inputs.image",
            &[k("include"), Index(0), k("inputs"), k("image")]
        ));
        assert!(m(
            "include.*.inputs.image",
            &[k("include"), k("x"), k("inputs"), k("image")]
        ));
        assert!(!m(
            "include.*.inputs.image",
            &[k("include"), Complex, k("inputs"), k("image")]
        ));
        assert!(
            !m("Spec.inputs", &[k("spec"), k("inputs")]),
            "case-sensitive"
        );
        assert!(!m("a.0", &[k("a"), Index(0)]), "literal 0 is not an index");
        assert!(m("a.0", &[k("a"), k("0")]));
    }
}

/// The project defaults of [`Plugin`] (D350): a plugin that overrides
/// none of them has no project model and no policy for uses.
#[cfg(test)]
mod project_default_tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::files::MemFiles;
    use crate::origin::{Failed, FileId, Site};
    use crate::policy::Style;
    use crate::run::{Ctx, ResolverEnv, UpdatePolicy};

    struct Bare;

    const BARE_KINDS: [KindSpec; 1] = [KindSpec { id: "x", help: "x" }];

    impl PluginMeta for Bare {
        fn id(&self) -> &'static str {
            "bare"
        }
        fn kinds(&self) -> &'static [KindSpec] {
            &BARE_KINDS
        }
    }

    impl Plugin for Bare {
        type Target = ();
        type Parsed = ();

        fn scan(&self, _: &Path, _: &str, _: &KindSet) -> Result<Vec<()>, ScanError> {
            Ok(Vec::new())
        }

        async fn resolve(&self, _: &Ctx, _: &Source<'_>, _: &()) -> Finding {
            unreachable!("the project defaults never resolve a target")
        }
    }

    fn a_use() -> Use<()> {
        Use {
            kind: "x",
            at: Site::new(FileId(0), "x", 0, 0..1, "x", true),
            context: "job".to_string(),
            value: Err(Failed {
                reason: Skip::new(ReasonClass::Policy, "why"),
                defs: BTreeSet::new(),
                as_seen: None,
                refused: None,
            }),
            explicit: false,
            target: (),
        }
    }

    #[test]
    fn project_default_is_none() {
        let sel = Selection::from(KindSet::defaults(&BARE_KINDS));
        let p = Bare.project(&MemFiles::new(), &ProjectEnv::default(), &sel);
        assert!(p.is_none());
    }

    #[test]
    fn parse_use_default_no_policy() {
        let Err(skip) = Bare.parse_use(&a_use(), "x", &ProjectEnv::default()) else {
            panic!("the default parse fails");
        };
        assert_eq!(skip.text, NO_POLICY);
        assert_eq!(skip.class, ReasonClass::Error);
    }

    #[test]
    fn location_and_artifact_default_none() {
        assert_eq!(Bare.location(&()), None);
        assert_eq!(Bare.artifact(&()), None);
    }

    #[tokio::test]
    async fn resolve_use_default_unresolved() {
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        let d = Decision {
            style: Style::Digest,
            update: UpdatePolicy::for_tests(),
            rule: "defaults".into(),
        };
        let plan = Bare.resolve_use(&ctx, &a_use(), &(), &d, None).await;
        assert_eq!(plan.status, Status::Unresolved);
        assert_eq!(plan.reason, Some(Skip::new(ReasonClass::Error, NO_POLICY)));
        assert!(plan.edits.is_empty());
        assert_eq!(plan.comment, None);
    }
}

#[cfg(test)]
mod skip_helper_tests {
    use super::*;

    fn bare() -> Finding {
        Finding {
            line: 0,
            kind: "x",
            reference: "r".into(),
            old: "r".into(),
            new: None,
            status: Status::Ok,
            reason: None,
            reason_class: None,
            edits: vec![],
            follow_up: None,
            notice: Notice::Plain,
        }
    }

    #[test]
    fn skip_helpers_set_class() {
        let f = bare().skipped(Skip::new(ReasonClass::Policy, "why"));
        assert_eq!(f.status, Status::Skipped);
        assert_eq!(f.reason.as_deref(), Some("why"));
        assert_eq!(f.reason_class, Some(ReasonClass::Policy));
        let u = bare().unresolved(Skip::new(ReasonClass::Error, "boom"));
        assert_eq!(u.status, Status::Unresolved);
        assert_eq!(u.reason.as_deref(), Some("boom"));
        assert_eq!(u.reason_class, Some(ReasonClass::Error));
        let b = bare();
        assert_eq!((b.status, b.reason_class), (Status::Ok, None));
    }
}

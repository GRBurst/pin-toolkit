//! The one fake plugin of the pass's unit tests (B.T1b; frozen from Fork B1
//! to Join B1, delta review M3): hand-built project models over the texts
//! of a `MemFiles`, the calls the pass makes, and the models alive.
//!
//! Per-file scan: every `image: <token>` (a plain token, ended by a blank,
//! `,`, `}`, `]` or `#`) is a target of kind `image`; a file holding
//! `!bad` does not scan. `resolve` pins a target to [`fake_digest`] of its
//! token (`ok` when it already holds `@sha256:`, `skipped` when it holds
//! `$`). `resolve_use` records its arguments in `asked` and returns
//! `plans[use index]`, else [`pin_plan`] of the use's composed text.

use std::collections::{BTreeMap, VecDeque};
use std::future::poll_fn;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;

use crate::edit::Splice;
use crate::follow::{External, OTHER_HOST, Refusal, Scope, Want};
use crate::origin::{
    Composed, DefId, Definition, Exceeded, Failed, FileId, Part, Plan, Project, Site, TextEdit, Use,
};
use crate::plugin::{
    Finding, KindSet, KindSpec, Plugin, PluginMeta, ProjectEnv, ProjectFiles, ScanError, Selection,
    Source,
};
use crate::policy::{Decision, Location, LocationKind};
use crate::report::{Notice, ReasonClass, Skip, Status};
use crate::run::Ctx;

pub(crate) const FAKE_KINDS: [KindSpec; 1] = [KindSpec {
    id: "image",
    help: "an image",
}];

/// The text of every use of an exceeded model, as pin-gitlab-ci's `OVER`:
/// it names no cause.
pub(crate) const FAKE_OVER: &str = "the project model exceeds its limit";

/// Every fake kind on, nothing ignored.
pub(crate) fn sel() -> Selection {
    Selection::from(KindSet::defaults(&FAKE_KINDS))
}

/// A target: a per-file scan target, or the target of a use.
#[derive(Debug, Clone)]
pub(crate) struct FakeTarget {
    /// A use's index in its model; a scan target's ordinal in its file.
    pub index: usize,
    /// Byte offset of the token: `Site.span.start`, the claim key (D373).
    pub start: usize,
    /// The token as written, quotes stripped.
    pub value: String,
    /// The model the use belongs to, while it is alive (`live`).
    alive: Option<Arc<Alive>>,
}

impl PartialEq for FakeTarget {
    fn eq(&self, other: &Self) -> bool {
        (self.index, self.start, &self.value) == (other.index, other.start, &other.value)
    }
}

impl Eq for FakeTarget {}

/// One model alive: decrements `live` when the last of its targets drops.
#[derive(Debug)]
struct Alive(Arc<AtomicUsize>);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What `parse_use` makes of a use: its index and composed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FakeParsed {
    pub index: usize,
    pub text: String,
}

/// Call counters of the fake.
#[derive(Debug, Default)]
pub(crate) struct Counters {
    pub project: AtomicUsize,
    pub parse_use: AtomicUsize,
    pub location: AtomicUsize,
    pub artifact: AtomicUsize,
    pub resolve_use: AtomicUsize,
    pub resolve: AtomicUsize,
}

/// A snapshot of [`Counters`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Calls {
    pub project: usize,
    pub parse_use: usize,
    pub location: usize,
    pub artifact: usize,
    pub resolve_use: usize,
    pub resolve: usize,
}

impl Counters {
    pub(crate) fn get(&self) -> Calls {
        let n = |c: &AtomicUsize| c.load(Ordering::SeqCst);
        Calls {
            project: n(&self.project),
            parse_use: n(&self.parse_use),
            location: n(&self.location),
            artifact: n(&self.artifact),
            resolve_use: n(&self.resolve_use),
            resolve: n(&self.resolve),
        }
    }
}

/// The fake plugin (id `fake`).
#[derive(Debug, Default)]
pub(crate) struct FakeModel {
    /// Successive `project()` results; the last one repeats; empty: `None`.
    pub models: Mutex<VecDeque<Project<FakeTarget>>>,
    /// The plan `resolve_use` returns per use index (else [`pin_plan`]).
    pub plans: BTreeMap<usize, Plan>,
    /// `parse_use` refuses these use indexes with this skip.
    pub parse_errs: BTreeMap<usize, Skip>,
    /// Every `resolve_use` call: use index, recorded tag, and the
    /// `location` of the parsed use (the host the request goes to, VD63).
    pub asked: Mutex<Vec<(usize, Option<String>, Location)>>,
    pub calls: Counters,
    /// `resolve` and `resolve_use` calls in flight now, and at most.
    pub in_flight: AtomicUsize,
    pub max_in_flight: AtomicUsize,
    /// Models alive: `+1` when `project()` returns one, `-1` when the last
    /// of its use targets drops (clones included; a model without uses
    /// drops at once).
    pub live: Arc<AtomicUsize>,
    /// `live` at each `project()` entry.
    pub live_at_entry: Mutex<Vec<usize>>,
    /// The run files' texts at each `project()` entry.
    pub seen: Mutex<Vec<BTreeMap<FileId, String>>>,
    /// What `externals` returns for `Scope::Run` ([`ref_in`]).
    pub wants: Vec<Want>,
    /// At each `project()` entry: how many first alternatives of `wants`
    /// the files hold as followed files.
    pub followed_seen: Mutex<Vec<usize>>,
    /// Every `externals` scope, in call order (`None`: `Scope::Run`).
    pub scopes: Mutex<Vec<Option<Vec<FileId>>>>,
    /// `external_ok` calls.
    pub checked: AtomicUsize,
    /// `recorded_on_line` of every use.
    pub on_line: bool,
}

impl FakeModel {
    /// A fake whose `project()` returns `models` in order, the last one
    /// repeating (`None` when empty).
    pub(crate) fn new(models: Vec<Project<FakeTarget>>) -> Self {
        Self {
            models: Mutex::new(models.into()),
            ..Self::default()
        }
    }

    /// `externals` with `Scope::Run` returns `wants`.
    pub(crate) fn wants(mut self, wants: Vec<Want>) -> Self {
        self.wants = wants;
        self
    }

    /// `resolve_use` of use `index` returns `plan`.
    pub(crate) fn plan(mut self, index: usize, plan: Plan) -> Self {
        self.plans.insert(index, plan);
        self
    }

    /// `parse_use` of use `index` fails with `s`.
    pub(crate) fn parse_err(mut self, index: usize, s: Skip) -> Self {
        self.parse_errs.insert(index, s);
        self
    }

    /// The most resolutions that were in flight at once.
    pub(crate) fn max_in_flight(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }

    /// One resolution in flight across two yields.
    async fn flight(&self) {
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(now, Ordering::SeqCst);
        yield_once().await;
        yield_once().await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The wants of followed file `id`: one per `include: <file>` line, for
/// `<file>` of the same project on the same host, at `HEAD`;
/// `include: project:<project>:<file>` names another project on the same
/// host; `include: component:<host>/<path>` stands for a component on
/// another host, refused as the file-host rule does (VD59, S47);
/// `include: either:<file>,<file>` is one want with two alternatives.
fn nested(files: &dyn ProjectFiles, id: FileId) -> Vec<Want> {
    let Some(f) = files.file(id) else {
        return vec![];
    };
    let (Ok(text), Some(External::Project { host, project, .. })) = (&f.text, &f.external) else {
        return vec![];
    };
    let mut at = 0;
    let mut out = Vec::new();
    for line in text.split_inclusive('\n') {
        if let Some(file) = line.trim_end().strip_prefix("include: ") {
            let at_host = |project: &str, file: &str| External::Project {
                host: host.clone(),
                project: project.into(),
                git_ref: None,
                file: file.into(),
            };
            let (label, alternatives) = if let Some(c) = file.strip_prefix("component:") {
                let other = External::Refused(Refusal::Unreadable(OTHER_HOST.into()));
                (format!("component:{c}"), vec![other])
            } else if let Some(either) = file.strip_prefix("either:") {
                let all = either.split(',').map(|file| at_host(project, file));
                (format!("either:{either}"), all.collect())
            } else if let Some((p, file)) =
                (file.strip_prefix("project:")).and_then(|r| r.split_once(':'))
            {
                (format!("project:{p}:{file}"), vec![at_host(p, file)])
            } else {
                let label = format!("project:{project}:{file}");
                (label, vec![at_host(project, file)])
            };
            out.push(Want {
                label,
                alternatives,
                in_followed_file: true,
                pos: (id, at),
            });
        }
        at += line.len();
    }
    out
}

/// `w` with the ref the run file has at its include: the first `ref: <x>`
/// line after its position; as given without one.
fn ref_in(files: &dyn ProjectFiles, w: &Want) -> Want {
    let mut w = w.clone();
    let text = files.file(w.pos.0).and_then(|f| f.text.as_deref().ok());
    let rest = text.and_then(|t| t.get(w.pos.1..)?.split_once("ref: "));
    let named = rest.and_then(|(_, r)| r.split([' ', '\n']).next());
    for e in &mut w.alternatives {
        if let (External::Project { git_ref, .. }, Some(named)) = (e, named) {
            *git_ref = Some(named.to_string());
        }
    }
    w
}

/// Pending once (the waker is woken), then ready.
async fn yield_once() {
    let mut yielded = false;
    poll_fn(|cx| {
        if yielded {
            Poll::Ready(())
        } else {
            yielded = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

impl PluginMeta for FakeModel {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &FAKE_KINDS
    }
}

impl Plugin for FakeModel {
    type Target = FakeTarget;
    type Parsed = FakeParsed;

    fn scan(&self, _path: &Path, text: &str, on: &KindSet) -> Result<Vec<FakeTarget>, ScanError> {
        if let Some(at) = text.find("!bad") {
            let line = text[..at].matches('\n').count() + 1;
            let msg = "fake: the file does not parse".to_string();
            return Err(ScanError {
                line: Some(line),
                msg,
            });
        }
        if !on.contains("image") {
            return Ok(Vec::new());
        }
        let key = "image: ";
        let targets = text.match_indices(key).map(|(at, _)| {
            let start = at + key.len();
            let len = text[start..]
                .find([' ', '\t', '\r', '\n', ',', '}', ']', '#'])
                .unwrap_or(text.len() - start);
            (start, text[start..start + len].to_string())
        });
        let targets = targets.filter(|(_, value)| !value.is_empty());
        Ok(targets
            .enumerate()
            .map(|(index, (start, value))| FakeTarget {
                index,
                start,
                value,
                alive: None,
            })
            .collect())
    }

    fn ignore_key(&self, t: &FakeTarget) -> Option<String> {
        Some(t.value.clone())
    }

    fn target_start(&self, t: &FakeTarget) -> Option<usize> {
        Some(t.start)
    }

    async fn resolve(&self, _ctx: &Ctx, src: &Source<'_>, t: &FakeTarget) -> Finding {
        self.calls.resolve.fetch_add(1, Ordering::SeqCst);
        self.flight().await;
        let f = Finding {
            line: src.lines.line_of(t.start),
            kind: "image",
            reference: t.value.clone(),
            old: t.value.clone(),
            new: None,
            status: Status::Ok,
            reason: None,
            reason_class: None,
            edits: Vec::new(),
            follow_up: None,
            notice: Notice::Plain,
        };
        if t.value.contains('$') {
            return f.skipped(Skip::new(ReasonClass::Policy, "templated reference"));
        }
        if t.value.contains("@sha256:") {
            return f;
        }
        let pin = format!("@{}", fake_digest(&t.value));
        Finding {
            new: Some(format!("{}{pin}", t.value)),
            status: Status::Pinned,
            edits: vec![Splice::insert(t.start + t.value.len(), pin)],
            ..f
        }
    }

    fn externals(
        &self,
        files: &dyn ProjectFiles,
        _env: &ProjectEnv,
        scope: Scope<'_>,
    ) -> Vec<Want> {
        let ids = match scope {
            Scope::Run => {
                self.scopes.lock().unwrap().push(None);
                return self.wants.iter().map(|w| ref_in(files, w)).collect();
            }
            Scope::Followed(ids) => ids,
        };
        self.scopes.lock().unwrap().push(Some(ids.to_vec()));
        ids.iter().flat_map(|&id| nested(files, id)).collect()
    }

    /// A followed text holding `!bad` is not usable; one holding `!mib<n>`
    /// holds `n` MiB of paths (D567: `too large` past what is left).
    fn external_ok(&self, text: &str, paths: &mut usize) -> Result<(), String> {
        self.checked.fetch_add(1, Ordering::SeqCst);
        let mib = (text.split_once("!mib"))
            .and_then(|(_, n)| n.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
        match (text.contains("!bad"), mib.map(|n: usize| n << 20)) {
            // D571: an invalid file takes at least its size.
            (true, _) => {
                *paths = paths.saturating_sub(text.len());
                Err("fake: the file does not parse".into())
            }
            // D571: a walk cut by the budget took all that was left.
            (false, Some(n)) if n > *paths => {
                *paths = 0;
                Err("too large".into())
            }
            (false, Some(n)) => {
                *paths -= n;
                Ok(())
            }
            (false, None) => Ok(()),
        }
    }

    fn project(
        &self,
        files: &dyn ProjectFiles,
        _env: &ProjectEnv,
        _sel: &Selection,
    ) -> Option<Project<FakeTarget>> {
        self.calls.project.fetch_add(1, Ordering::SeqCst);
        let live = self.live.load(Ordering::SeqCst);
        self.live_at_entry.lock().unwrap().push(live);
        let texts = files.run_files().iter().filter_map(|f| {
            let text = f.text.as_ref().ok()?;
            Some((f.id, text.to_string()))
        });
        self.seen.lock().unwrap().push(texts.collect());
        let followed = (self.wants.iter())
            .filter(|w| {
                (w.alternatives.first())
                    .is_some_and(|e| files.external(e, w.in_followed_file).is_some())
            })
            .count();
        self.followed_seen.lock().unwrap().push(followed);
        let mut models = self.models.lock().unwrap();
        let mut p = if models.len() > 1 {
            models.pop_front()?
        } else {
            models.front()?.clone()
        };
        self.live.fetch_add(1, Ordering::SeqCst);
        let alive = Arc::new(Alive(Arc::clone(&self.live)));
        for u in &mut p.uses {
            u.target.alive = Some(Arc::clone(&alive));
        }
        Some(p)
    }

    fn parse_use(
        &self,
        u: &Use<FakeTarget>,
        text: &str,
        _env: &ProjectEnv,
    ) -> Result<FakeParsed, Skip> {
        self.calls.parse_use.fetch_add(1, Ordering::SeqCst);
        if let Some(s) = self.parse_errs.get(&u.target.index) {
            return Err(s.clone());
        }
        Ok(FakeParsed {
            index: u.target.index,
            text: text.to_string(),
        })
    }

    fn location(&self, p: &FakeParsed) -> Option<Location> {
        self.calls.location.fetch_add(1, Ordering::SeqCst);
        Some(location_of(&p.text))
    }

    fn artifact(&self, p: &FakeParsed) -> Option<String> {
        self.calls.artifact.fetch_add(1, Ordering::SeqCst);
        Some(artifact_of(&p.text))
    }

    /// The text after the last `:` past the last `/`, else `latest`;
    /// `None` with a digest (`@`).
    fn pin_tag(&self, p: &FakeParsed) -> Option<String> {
        (!p.text.contains('@')).then(|| self.composed_tag(p))?
    }

    /// [`FakeModel::pin_tag`]'s rule on the text without its digest.
    fn composed_tag(&self, p: &FakeParsed) -> Option<String> {
        let text = artifact_of(&p.text);
        let name = text.rsplit('/').next().unwrap_or(&text);
        let tag = name.rsplit_once(':').map_or("latest", |(_, t)| t);
        Some(tag.to_string())
    }

    fn recorded_on_line(&self, _p: &FakeParsed) -> bool {
        self.on_line
    }

    /// The GitLab rule: a digest at the end, no literal tag before it.
    fn record_slot(&self, token: &str) -> bool {
        let token = token.trim_matches(['"', '\'']);
        let Some((name, hex)) = token.rsplit_once("@sha256:") else {
            return false;
        };
        let name = name.rsplit('/').next().unwrap_or(name);
        let tag = name.rsplit_once(':').map(|(_, t)| t);
        hex.len() == 64 && tag.is_none_or(|t| t.contains('$'))
    }

    /// `$NAME` and `${NAME}`, in order, deduped.
    fn names_in(&self, text: &str) -> Vec<String> {
        let name = regex::Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}|\$([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap();
        let mut names: Vec<String> = Vec::new();
        for c in name.captures_iter(text) {
            let n = c.get(1).or(c.get(2)).map_or("", |m| m.as_str());
            if !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
        }
        names
    }

    async fn resolve_use(
        &self,
        _ctx: &Ctx,
        u: &Use<FakeTarget>,
        p: &FakeParsed,
        _d: &Decision,
        recorded: Option<&str>,
    ) -> Plan {
        self.calls.resolve_use.fetch_add(1, Ordering::SeqCst);
        let asked = (
            u.target.index,
            recorded.map(str::to_owned),
            location_of(&p.text),
        );
        self.asked.lock().unwrap().push(asked);
        self.flight().await;
        match self.plans.get(&u.target.index) {
            Some(plan) => plan.clone(),
            None => pin_plan(&p.text),
        }
    }
}

/// A distinct, deterministic `sha256:<64 hex>` per `reference`.
pub(crate) fn fake_digest(reference: &str) -> String {
    let fnv = |k: u8| {
        let bytes = std::iter::once(k).chain(reference.bytes());
        bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    };
    let hex: String = (0..4).map(|k| format!("{:016x}", fnv(k))).collect();
    format!("sha256:{hex}")
}

/// The default plan of a use composed as `text`: `ok` when it holds
/// `@sha256:`, else pinned by appending `@` + [`fake_digest`] of `text`.
pub(crate) fn pin_plan(text: &str) -> Plan {
    if text.contains("@sha256:") {
        return Plan::new(Status::Ok);
    }
    let edit = TextEdit {
        range: text.len()..text.len(),
        with: format!("@{}", fake_digest(text)),
    };
    Plan {
        edits: vec![edit],
        ..Plan::new(Status::Pinned)
    }
}

/// The registry location of `text` (digest dropped): the host before the
/// first `/` when it has a `.` or `:`, else `docker.io`; the path without
/// the tag.
pub(crate) fn location_of(text: &str) -> Location {
    let name = artifact_of(text);
    let (host, path) = match name.split_once('/') {
        Some((h, rest)) if h.contains(['.', ':']) => (h.to_string(), rest.to_string()),
        _ => ("docker.io".to_string(), name.clone()),
    };
    let path = match path.rsplit_once(':') {
        Some((p, _tag)) => p.to_string(),
        None => path,
    };
    Location {
        host,
        port: None,
        path,
        kind: LocationKind::Registry,
    }
}

/// The artifact of `text`: the reference without its digest.
pub(crate) fn artifact_of(text: &str) -> String {
    text.split('@').next().unwrap_or(text).to_string()
}

/// A hand-built `Project<FakeTarget>` over the texts of `files`.
pub(crate) struct Model<'f> {
    files: &'f dyn ProjectFiles,
    p: Project<FakeTarget>,
}

impl<'f> Model<'f> {
    pub(crate) fn over(files: &'f dyn ProjectFiles) -> Self {
        Self {
            files,
            p: Project::default(),
        }
    }

    /// The site of the `n`-th (0-based) occurrence of `token` in file
    /// `rel` (quotes included when quoted; one line, no escapes):
    /// `verbatim` = the bytes inside the quotes, `comment_ok` unless the
    /// token's line holds `{` or `[`.
    pub(crate) fn site_nth(&self, rel: &str, token: &str, n: usize) -> Site {
        let f = self
            .files
            .get(rel)
            .unwrap_or_else(|| panic!("no file {rel}"));
        let text = f.text.as_deref().expect("a readable file");
        let start = match text.match_indices(token).nth(n) {
            Some((at, _)) => at,
            None => panic!("{rel}: no occurrence {n} of {token:?}"),
        };
        let line = text[..start].matches('\n').count();
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let comment_ok = !text[line_start..line_end].contains(['{', '[']);
        let value = token.trim_matches(['"', '\'']);
        Site::new(
            f.id,
            text,
            line,
            start..start + token.len(),
            value,
            comment_ok,
        )
    }

    /// [`Model::site_nth`] of the first occurrence.
    pub(crate) fn site(&self, rel: &str, token: &str) -> Site {
        self.site_nth(rel, token, 0)
    }

    /// The text of `at`'s token in its file, quotes stripped.
    pub(crate) fn value(&self, at: &Site) -> String {
        let f = self.files.file(at.file).expect("a known file");
        let text = f.text.as_deref().expect("a readable file");
        text[at.span.clone()].trim_matches(['"', '\'']).to_string()
    }

    /// The whole value of `at` as one literal part.
    pub(crate) fn lit(&self, at: &Site) -> Part {
        let text = self.value(at);
        Part::Literal {
            at: at.clone(),
            range: 0..text.len(),
            text,
        }
    }

    /// A definition `name` written at `at`, in `scope`.
    pub(crate) fn def(&mut self, name: &str, at: Site, scope: &str) -> DefId {
        let id = DefId(self.p.defs.len() as u32);
        self.p.defs.push(Definition {
            id,
            name: name.to_string(),
            at,
            scope: scope.to_string(),
            frozen: None,
        });
        id
    }

    /// A use of `kind` at `at` composed of `parts`; its index. Its target
    /// joins the per-file target at `at`, so `(file, start)` is claimed
    /// (D373).
    pub(crate) fn use_ok(
        &mut self,
        kind: &'static str,
        at: Site,
        context: &str,
        parts: Vec<Part>,
    ) -> usize {
        self.push_use(kind, at, context, Ok(Composed { parts }))
    }

    /// A use that cannot be composed: `reason`, read through `defs`
    /// (claimed like [`Model::use_ok`]).
    pub(crate) fn use_err(
        &mut self,
        kind: &'static str,
        at: Site,
        context: &str,
        reason: Skip,
        defs: &[DefId],
    ) -> usize {
        let failed = Failed {
            reason,
            defs: defs.iter().copied().collect(),
            as_seen: None,
            refused: None,
        };
        self.push_use(kind, at, context, Err(failed))
    }

    /// Case E: a use whose include was not read (`reason`, VD5) but
    /// composes to `parts` from the files that were (`Failed.as_seen`).
    pub(crate) fn use_unseen(
        &mut self,
        kind: &'static str,
        at: Site,
        context: &str,
        reason: Skip,
        parts: Vec<Part>,
    ) -> usize {
        let seen = Composed { parts };
        let failed = Failed {
            reason,
            defs: seen.defs(),
            as_seen: Some(seen),
            refused: None,
        };
        self.push_use(kind, at, context, Err(failed))
    }

    fn push_use(
        &mut self,
        kind: &'static str,
        at: Site,
        context: &str,
        value: Result<Composed, Failed>,
    ) -> usize {
        let index = self.p.uses.len();
        let target = FakeTarget {
            index,
            start: at.span.start,
            value: self.value(&at),
            alive: None,
        };
        self.p.claimed.insert((at.file, at.span.start));
        self.p.uses.push(Use {
            kind,
            at,
            context: context.to_string(),
            value,
            explicit: false,
            target,
        });
        index
    }

    /// `file` is reached only from orphan roots (VD61).
    pub(crate) fn orphan(&mut self, file: FileId) {
        self.p.orphans.insert(file);
    }

    pub(crate) fn build(self) -> Project<FakeTarget> {
        self.p
    }
}

/// A part read through definition `def`.
pub(crate) fn var(def: DefId, parts: Vec<Part>) -> Part {
    Part::Var { def, parts }
}

/// A computed part (`$NAME` with a value the model knows).
pub(crate) fn computed(name: &str, value: &str) -> Part {
    Part::Computed {
        name: name.to_string(),
        value: value.to_string(),
    }
}

/// `p` as an exceeded model (B.T5b, B.T10): `exceeded = Some(c)` and every
/// use `Err` with [`FAKE_OVER`], no definitions read (as pin-gitlab-ci).
pub(crate) fn exceeded(mut p: Project<FakeTarget>, c: Exceeded) -> Project<FakeTarget> {
    p.exceeded = Some(c);
    for u in &mut p.uses {
        u.value = Err(Failed {
            reason: Skip::new(ReasonClass::UnknownValue, FAKE_OVER),
            defs: Default::default(),
            as_seen: None,
            refused: None,
        });
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::MemFiles;
    use crate::run::{ResolverEnv, UpdatePolicy};

    const CI: &str = "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\n";

    /// One model of `CI`: `GO_IMAGE` and its use in `a`.
    fn model(files: &MemFiles) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        let at = m.site("ci.yml", "$GO_IMAGE");
        m.use_ok("image", at, "a", vec![var(d, vec![lit])]);
        m.build()
    }

    /// Case E (T3): `use_unseen` builds an `Err` that carries its
    /// composition (`as_seen`) and the definitions it reads.
    #[test]
    fn use_unseen_carries_as_seen() {
        let files = MemFiles::new().run("ci.yml", CI);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        let at = m.site("ci.yml", "$GO_IMAGE");
        let why = Skip::new(ReasonClass::Follow, "include x is not read");
        let parts = vec![var(d, vec![lit])];
        let u = m.use_unseen("image", at, "a", why.clone(), parts.clone());
        let p = m.build();
        let f = p.uses[u].value.as_ref().unwrap_err();
        assert_eq!(f.reason, why);
        assert_eq!(f.as_seen, Some(Composed { parts }));
        assert_eq!(f.defs, std::collections::BTreeSet::from([d]));
        assert!(f.refused.is_none());
    }

    /// Guard (M3): `project()` returns the models in order, the last one
    /// repeats; `live` counts the models alive at each entry.
    #[test]
    fn fake_models_in_order_last_repeats() {
        let files = MemFiles::new().run("ci.yml", CI);
        let first = model(&files);
        let mut second = model(&files);
        second.uses.push(second.uses[0].clone());
        let fake = FakeModel::new(vec![first, second]);
        let (env, sel) = (ProjectEnv::default(), sel());
        let a = fake.project(&files, &env, &sel).unwrap();
        assert_eq!(a.uses.len(), 1);
        drop(a);
        let b = fake.project(&files, &env, &sel).unwrap();
        let c = fake.project(&files, &env, &sel).unwrap();
        assert_eq!((b.uses.len(), c.uses.len()), (2, 2));
        assert_eq!(*fake.live_at_entry.lock().unwrap(), [0, 0, 1]);
        assert_eq!(fake.live.load(Ordering::SeqCst), 2);
        drop((b, c));
        assert_eq!(fake.live.load(Ordering::SeqCst), 0);
        assert_eq!(fake.calls.get().project, 3);
        assert_eq!(fake.seen.lock().unwrap()[0][&FileId(0)], CI);
        assert!(FakeModel::new(vec![]).project(&files, &env, &sel).is_none());
    }

    /// Guard (M3): `resolve_use` records the use index, the recorded tag
    /// and the location of the parsed use, and returns its plan.
    #[tokio::test]
    async fn fake_records_resolve_use_arguments() {
        let files = MemFiles::new().run("ci.yml", CI);
        let p = model(&files);
        let fake = FakeModel::new(vec![]).plan(0, Plan::new(Status::Ok));
        let parsed = fake
            .parse_use(
                &p.uses[0],
                "reg.example.com/app:1.0",
                &ProjectEnv::default(),
            )
            .unwrap();
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        let d = ctx
            .decide("fake", "image", crate::policy::Where::Variable, None)
            .await;
        let plan = fake
            .resolve_use(&ctx, &p.uses[0], &parsed, &d, Some("v1"))
            .await;
        assert_eq!(plan, Plan::new(Status::Ok));
        let asked = fake.asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 1);
        let (index, recorded, loc) = &asked[0];
        assert_eq!((*index, recorded.as_deref()), (0, Some("v1")));
        assert_eq!(
            (loc.host.as_str(), loc.path.as_str()),
            ("reg.example.com", "app")
        );
        assert_eq!(fake.calls.get().resolve_use, 1);
    }

    /// `pin_tag`: the tag of a parsed text without `@` (`latest` when
    /// untagged; a port is not a tag); `names_in`: `$NAME` and `${NAME}` in
    /// order, deduped.
    #[test]
    fn fake_pin_tag_and_names() {
        let fake = FakeModel::default();
        let tag = |text: &str| {
            let p = FakeParsed {
                index: 0,
                text: text.into(),
            };
            fake.pin_tag(&p)
        };
        assert_eq!(tag("reg.example.com/app:2.4.1").as_deref(), Some("2.4.1"));
        assert_eq!(tag("reg.example.com:5000/app").as_deref(), Some("latest"));
        assert_eq!(tag("app").as_deref(), Some("latest"));
        assert_eq!(tag("reg.example.com/app:1@sha256:abc"), None);
        let names = fake.names_in("${REG}/app:$TAG-$A_1$TAG x$");
        assert_eq!(names, ["REG", "TAG", "A_1"]);
    }
}

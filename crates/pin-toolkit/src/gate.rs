//! The remote-read gate (P §9.10): which remote reads a project's own
//! repository file turns on (the request), and whether they apply.
//!
//! A repository file widens a switch K when K is on with every layer and
//! off without the repository's file (P §9.10 What is gated, §13.3). The
//! request is the widened switches whose reads would be made, with the
//! hosts they may contact (P §9.10 Request).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pin_core::ci::is_ci;
use pin_core::diag::{Diagnostics, WarnClass};
use pin_core::git::Remote;
use pin_core::keys::name;
use pin_core::policy::remote_gate::{
    Answer, Entry, GateInputs, GateMode, Identity, ModeSource, REMOTE_READ_SWITCHES, Remembered,
    RemoteRead, Reply, Request, Step, Why, decide, decide_unidentified, identity_origin, in_config,
    widened,
};
use pin_core::policy::{OwnPath, OwnPathInputs, RemoteReads, derive_own_path};
use pin_core::registry_host::host_key;
use pin_core::run::{GitlabAuth, GitlabEnv};
use pin_core::term::escape;

use crate::config::value::SourceValue;
use crate::config::{Effective, Layer, Loaded};
use crate::export::{ExportEntry, GlobalFacts, hint_lines};
use crate::projects::Project;
use crate::state::{self, StateFile, StateLoad};
use crate::terminal::{PromptView, Terminal, ask};

/// One remote-read switch of the configuration (D268): its key, its
/// folded value, how to turn it off, and the hosts its reads may contact.
pub struct SwitchField {
    pub name: &'static str,
    pub get: fn(&Effective) -> bool,
    pub off: fn(&mut Effective),
    pub hosts: fn(&HostCtx) -> SwitchHosts,
}

/// The hosts a switch's reads may contact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchHosts {
    /// The reads would not be made: the switch stays on and unused, and
    /// is not asked about (P §9.10 What is gated, rev 8.1 L5).
    Unused,
    /// The hosts (in [`host_key`] form) the reads may contact.
    Hosts(BTreeSet<String>),
}

/// What a switch's hosts depend on: the project's own-path inputs
/// ([`crate::projects::trust_inputs`] with the project's origin and the
/// reason it was refused).
#[derive(Clone, Debug)]
pub struct HostCtx {
    pub own: OwnPathInputs,
    /// The GitLab hosts of the project's includes and the hosts the
    /// remote reads may reach (`api-includes`, P §9.9).
    pub gitlab: GitlabHosts,
}

/// The resolve set (the primary and `gitlab-hosts`, [`host_key`] forms)
/// and the hosts allowed for remote reads (P §9.11).
#[derive(Clone, Debug, Default)]
pub struct GitlabHosts {
    pub resolve: BTreeSet<String>,
    pub allowed: RemoteReads,
    /// The hosts of the `sources` URL entries of both slots (`api-sources`,
    /// D481), [`host_key`] forms.
    pub sources: BTreeSet<String>,
    /// Those of the trusted slot: read outside the resolve set too, where
    /// remote reads are allowed (D682).
    pub trusted_sources: BTreeSet<String>,
}

impl GitlabHosts {
    /// The sets of `eff` with `primary` (the primary resolves always).
    pub fn of(eff: &Effective, primary: &str) -> Self {
        let listed = eff
            .plugins
            .get("gitlab-ci")
            .and_then(|p| p.gitlab_hosts.clone())
            .unwrap_or_default();
        let resolve = std::iter::once(primary.to_string())
            .chain(listed)
            .filter_map(|h| host_key(&h))
            .collect();
        let url_host = |v: &SourceValue| match v {
            SourceValue::Url { host, .. } => Some(host.clone()),
            SourceValue::Local(_) => None,
        };
        let (repo, trusted) = (&eff.sources.repo, &eff.sources.trusted);
        let trusted_sources: BTreeSet<String> = (trusted.values())
            .filter_map(|(_, v, _)| url_host(v))
            .collect();
        let sources = (repo.values().filter_map(|(_, v)| url_host(v)))
            .chain(trusted_sources.iter().cloned())
            .collect();
        Self {
            resolve,
            allowed: crate::config::remote_reads(eff, primary),
            sources,
            trusted_sources,
        }
    }
}

impl HostCtx {
    /// The context of project `pr` (its loaded config `l`) in a run with
    /// the run-level settings `run`, the primary host and the env map:
    /// the inputs `projects::prepare` derives its own path from.
    pub fn of(
        l: &Loaded,
        run: &Effective,
        pr: &Project,
        primary: &str,
        vars: &BTreeMap<String, String>,
    ) -> Self {
        let origin = pr.origin.as_ref();
        let (_, own) = crate::projects::trust_inputs(&l.eff, run, origin, primary, vars);
        let own = OwnPathInputs {
            origin_refused: pr.origin_refused,
            ..own
        };
        let gitlab = GitlabHosts::of(&l.eff, primary);
        Self { own, gitlab }
    }
}

/// The switches of [`REMOTE_READ_SWITCHES`], in its order (P8.1-5).
pub const SWITCH_FIELDS: &[SwitchField] = &[
    SwitchField {
        name: name::OWN_PATH_API,
        get: |e| e.own_path_api,
        off: |e| e.own_path_api = false,
        hosts: own_path_hosts,
    },
    SwitchField {
        name: name::API_INCLUDES,
        get: |e| e.api_includes,
        off: |e| e.api_includes = false,
        hosts: api_includes_hosts,
    },
    SwitchField {
        name: name::API_SOURCES,
        get: |e| e.api_sources,
        off: |e| e.api_sources = false,
        hosts: api_sources_hosts,
    },
    SwitchField {
        name: name::CHECK_UPSTREAM,
        get: |e| e.check_upstream,
        off: |e| e.check_upstream = false,
        hosts: api_includes_hosts,
    },
];

/// The hosts of `api-includes` (P §9.9, D454) and of `check-upstream`
/// (D681): the resolve set's hosts that remote reads may reach.
fn api_includes_hosts(c: &HostCtx) -> SwitchHosts {
    SwitchHosts::Hosts(
        c.gitlab
            .resolve
            .iter()
            .filter(|h| c.gitlab.allowed.host_allowed(h))
            .cloned()
            .collect(),
    )
}

/// `api-sources`' hosts (D481, §F.8): none used without a URL entry,
/// else the URL hosts in the resolve set (VD44) or of a trusted entry
/// (D682) that remote reads may reach (the host test of `follow::route`).
fn api_sources_hosts(c: &HostCtx) -> SwitchHosts {
    if c.gitlab.sources.is_empty() {
        return SwitchHosts::Unused;
    }
    let g = &c.gitlab;
    let enabled = |h: &&String| g.resolve.contains(*h) || g.trusted_sources.contains(*h);
    SwitchHosts::Hosts(
        (g.sources.iter())
            .filter(|h| enabled(h) && g.allowed.host_allowed(h))
            .cloned()
            .collect(),
    )
}

/// `own-path-api`'s hosts: none used when P §11.2 step 1, 2 or 2b gives
/// the path; the origin's host when step 3 would ask it; else none.
fn own_path_hosts(c: &HostCtx) -> SwitchHosts {
    let on = OwnPathInputs {
        own_path_api: true,
        ..c.own.clone()
    };
    match derive_own_path(&on) {
        OwnPath::Known { .. } => SwitchHosts::Unused,
        OwnPath::Ask { .. } => SwitchHosts::Hosts(
            on.origin
                .as_ref()
                .and_then(origin_host)
                .into_iter()
                .collect(),
        ),
        OwnPath::Unknown { .. } => SwitchHosts::Hosts(BTreeSet::new()),
    }
}

/// A remote's `host[:port]` in the [`host_key`] form.
fn origin_host(o: &Remote) -> Option<String> {
    match o.port {
        Some(p) => host_key(&format!("{}:{p}", o.host)),
        None => host_key(&o.host),
    }
}

/// The fold of `l`'s layers without the gated ones (the repository's
/// file, or the project's own group files, D523, D601, D608): v₋.
pub fn v_minus(l: &Loaded) -> Effective {
    let below: Vec<Layer> = (l.layers.iter().enumerate())
        .filter(|(i, _)| !l.gated.contains(i))
        .map(|(_, (_, layer))| layer.clone())
        .collect();
    Effective::fold(&below)
}

/// The project's request (W, H) and W's table rows, or `None` when
/// nothing is gated: no layer is (a named file, no repository file; a
/// trusted group layer never is, D523, D601), it widens nothing, or no
/// widened read would contact a host (P §9.10 What is gated, Request;
/// D244, D247, D248). Every gated layer is gated together: one request
/// per project (D602).
pub fn request(
    l: &Loaded,
    ctx: &HostCtx,
    fields: &[SwitchField],
) -> Option<(Vec<&'static RemoteRead>, Request)> {
    if l.gated.is_empty() {
        return None;
    }
    let row = |n: &str| fields.iter().find(|f| f.name == n);
    let minus = v_minus(l);
    let w = widened(
        REMOTE_READ_SWITCHES,
        |n| row(n).is_some_and(|f| (f.get)(&l.eff)),
        |n| row(n).is_none_or(|f| (f.get)(&minus)),
    );
    let mut used = Vec::new();
    let mut hosts = BTreeSet::new();
    for r in w {
        let Some(f) = row(r.name) else { continue };
        if let SwitchHosts::Hosts(hs) = (f.hosts)(ctx) {
            used.push(r);
            hosts.extend(hs);
        }
    }
    if hosts.is_empty() {
        return None;
    }
    let reads = used.iter().map(|r| r.name).collect();
    Some((used, Request { reads, hosts }))
}

/// The project's identity (P §9.10 Entries, PD61, D259): its root after
/// canonicalisation (else as normalised) and its origin `{host}/{path}`,
/// `""` without one (a loose folder, no origin remote, a refused one).
/// `None` when the root is not printable or the origin is outside the
/// identity form (D274).
pub fn identity(pr: &Project) -> Option<Identity> {
    let (root, origin) = raw_identity(pr);
    Identity::new(root, origin)
}

/// The project's root and origin as its identity would hold them, not
/// checked: what the prompt shows when there is no identity (D274).
fn raw_identity(pr: &Project) -> (PathBuf, String) {
    let root = std::fs::canonicalize(&pr.root).unwrap_or_else(|_| pr.root.clone());
    let origin = pr.origin.as_ref().map(identity_origin).unwrap_or_default();
    (root, origin)
}

/// An entry root as compared with a project identity (D267): canonical
/// when the directory exists, else as written (lexical).
pub fn resolve_root(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `es` with [`resolve_root`] roots, for comparison only: output keeps
/// the stored root (D267).
pub fn resolve_entries(es: &[Entry]) -> Vec<Entry> {
    (es.iter())
        .map(|e| Entry {
            root: resolve_root(&e.root),
            ..e.clone()
        })
        .collect()
}

/// `ms` with [`resolve_root`] identity roots, for comparison only (D267).
pub fn resolve_remembered(ms: &[Remembered]) -> Vec<Remembered> {
    (ms.iter())
        .map(|m| {
            let mut m = m.clone();
            m.id.root = resolve_root(&m.id.root);
            m
        })
        .collect()
}

/// The run's gate (P §9.10 Decision): the mode and its source, the
/// global entries with resolved roots (D267), and the paths its lines
/// name.
pub struct RunGate<'a> {
    pub mode: GateMode,
    pub source: ModeSource,
    pub ci: bool,
    pub allow: Vec<Entry>,
    pub deny: Vec<Entry>,
    pub env: &'a BTreeMap<String, String>,
    pub term: Arc<dyn Terminal>,
    pub state_path: Option<PathBuf>,
    /// The global config path as the lines show it.
    pub global: String,
    /// Home Manager manages the global config: the hint prints the Nix
    /// module (D255).
    pub managed: bool,
    /// The credentials, for the prompt's token marker (D248).
    pub auth: &'a GitlabEnv,
    /// The state file, read at most once per run (D249).
    pub state: RefCell<Lazy>,
}

/// The state file of a run: not read yet, or what reading it gave and
/// whether it may be written in this run (not after `Ignored`, D252).
pub enum Lazy {
    Unread,
    Loaded(StateLoad, bool),
}

impl<'a> RunGate<'a> {
    /// The gate of a run with the run-level settings `eff` whose mode
    /// comes from `source`.
    // F.22's inputs, each a different run fact (J1: `source` added).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        eff: &Effective,
        source: ModeSource,
        env: &'a BTreeMap<String, String>,
        term: Arc<dyn Terminal>,
        state_path: Option<PathBuf>,
        global: String,
        managed: bool,
        auth: &'a GitlabEnv,
    ) -> Self {
        Self {
            mode: eff.repo_remote_reads,
            source,
            ci: is_ci(env),
            allow: resolve_entries(&eff.remote_allow),
            deny: resolve_entries(&eff.remote_deny),
            env,
            term,
            state_path,
            global,
            managed,
            auth,
            state: RefCell::new(Lazy::Unread),
        }
    }

    /// The remembered answers with resolved roots (D267): the state file
    /// read on the first call, never in CI ([`Self::load`]); an ignored
    /// file gives one `config` warning and no answers.
    fn remembered(&self, diag: &Diagnostics) -> Vec<Remembered> {
        let Some(path) = self.state_path.as_deref() else {
            return Vec::new();
        };
        self.load(path, diag);
        match &*self.state.borrow() {
            Lazy::Loaded(StateLoad::Read(f), _) => resolve_remembered(&f.entries),
            _ => Vec::new(),
        }
    }

    /// Read the state file at `path` unless this run did (D249) or runs
    /// in CI (I-CI: the one guard of every reader, D277); an ignored file
    /// gives one `config` warning and is not writable.
    fn load(&self, path: &Path, diag: &Diagnostics) {
        if self.ci {
            return;
        }
        let mut lazy = self.state.borrow_mut();
        if let Lazy::Unread = *lazy {
            let load = state::read(path);
            if let StateLoad::Ignored(reason) = &load {
                let text = format!(
                    "{}: remembered remote-read answers ignored ({reason})",
                    path.display()
                );
                diag.warn(WarnClass::Config, None, None, text);
            }
            let writable = !matches!(load, StateLoad::Ignored(_));
            *lazy = Lazy::Loaded(load, writable);
        }
    }

    /// Whether the gate may ask (P §9.10 Interactive, D243, D246): stdin
    /// and stderr are terminals and the run is not in CI.
    fn interactive(&self) -> bool {
        self.term.stdin_is_terminal() && self.term.stderr_is_terminal() && !is_ci(self.env)
    }

    fn inputs(&self) -> GateInputs<'_> {
        GateInputs {
            mode: self.mode,
            source: self.source,
            allow: &self.allow,
            deny: &self.deny,
            ci: self.ci,
        }
    }
}

/// The gate phase (P §9.10, D245): for each project in display order whose
/// configuration loaded, its request, identity, decision and line; a
/// request not applied turns each widened switch off in the project's
/// settings. Runs before any request of the run (I-PROMPT).
pub fn apply(
    projects: &mut [Project],
    g: &RunGate,
    fields: &[SwitchField],
    run: &Effective,
    primary: &str,
    diag: &Diagnostics,
) {
    for pr in projects.iter_mut() {
        let Ok(l) = &pr.loaded else { continue };
        let ctx = HostCtx::of(l, run, pr, primary, g.env);
        let Some((w, req)) = request(l, &ctx, fields) else {
            continue;
        };
        let id = identity(pr);
        let (root, origin) = raw_identity(pr);
        let step = match &id {
            Some(id) => decide(id, &req, &g.inputs(), || g.remembered(diag)),
            // D274, D469: no identity; only the deny entries name it, by its raw identity.
            None => decide_unidentified(&root, &origin, &req, &g.inputs()),
        };
        let shown = Shown {
            id: id.as_ref(),
            head: head(pr, l, &w, &req),
            display: &pr.display,
            file: gated_names(l),
            root: root.display().to_string(),
            origin,
            w: &w,
            req: &req,
        };
        if !outcome(&step, &shown, g, diag) {
            let Ok(l) = &mut pr.loaded else { continue };
            for k in &w {
                if let Some(f) = fields.iter().find(|f| f.name == k.name) {
                    (f.off)(&mut l.eff);
                }
            }
        }
    }
}

/// What the gate would decide for the project of `l` (`ctx` its host
/// context, `id` its identity, [`identity`]), as `config show` annotates
/// the widened switch (P §6.6, §9.10; D256, D265, F.29): the same
/// [`request`] and `decide` as [`apply`] on `g`, which `config show`
/// builds with [`crate::terminal::NoTerminal`]. Never prompts or writes;
/// the state file is read through `g`'s lazy loader, never in CI. `None`
/// when nothing is gated. Every path through `term::escape` (N4).
pub fn preview(
    l: &Loaded,
    ctx: &HostCtx,
    g: &RunGate,
    pr: &Project,
    diag: &Diagnostics,
) -> Option<String> {
    let (_, req) = request(l, ctx, SWITCH_FIELDS)?;
    let step = match identity(pr) {
        Some(id) => decide(&id, &req, &g.inputs(), || g.remembered(diag)),
        // D274, D469: no identity; only the deny entries name it.
        None => {
            let (root, origin) = raw_identity(pr);
            decide_unidentified(&root, &origin, &req, &g.inputs())
        }
    };
    let path = |why: &Why| escape(&why_path(g, why)).into_owned();
    Some(match step {
        Step::Allowed(Why::Mode) => "repo-remote-reads: allow".into(),
        Step::Allowed(why) => format!("allowed in {}", path(&why)),
        Step::Denied(why) => format!("not applied: denied in {}", path(&why)),
        Step::DenyMode => "not applied: deny".into(),
        Step::DenyRun(source) => format!("not applied: deny from {}", source_name(source)),
        Step::Ask { once: false } => "repo-remote-reads: ask, asked each run".into(),
        Step::Ask { once: true } => "repo-remote-reads: ask-once, no answer yet".into(),
    })
}

/// The indices of `f`'s entries that are not in the configuration
/// `allow`/`deny` (P §9.10 "In the configuration", PD60; F.30), compared
/// with resolved roots on both sides (D267). The one test of the notice,
/// `state export` and `state prune`.
pub fn not_in_config(f: &StateFile, allow: &[Entry], deny: &[Entry]) -> Vec<usize> {
    let (a, d) = (resolve_entries(allow), resolve_entries(deny));
    let ms = resolve_remembered(&f.entries);
    (0..ms.len())
        .filter(|&i| !in_config(&ms[i], &a, &d))
        .collect()
}

/// The `config show` notice's count (P §6.6, PD60): the remembered answers
/// of `g`'s state file not in the configuration `allow`/`deny` (as
/// written). 0 in CI or without a state path (nothing read), and when the
/// file is missing or ignored (the lazy loader then warns once).
pub fn notice_count(g: &RunGate, allow: &[Entry], deny: &[Entry], diag: &Diagnostics) -> usize {
    let Some(path) = g.state_path.as_deref() else {
        return 0;
    };
    g.load(path, diag);
    match &*g.state.borrow() {
        Lazy::Loaded(StateLoad::Read(f), _) => not_in_config(f, allow, deny).len(),
        _ => 0,
    }
}

/// The file a step's reason names: the state file, else the global config.
fn why_path(g: &RunGate, why: &Why) -> String {
    match why {
        Why::State => (g.state_path.as_deref())
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        Why::Global | Why::Mode => g.global.clone(),
    }
}

/// The gated files as the line and the prompt name them (D602): names
/// only, outermost first, comma-separated.
fn gated_names(l: &Loaded) -> String {
    l.gated_files().join(", ")
}

/// `project {display}: {file} turns on {W} for {H}`: `{file}` the gated
/// files ([`gated_names`]), `{W}` in table order, `{H}` sorted, each
/// comma-separated. Raw: the renderers escape (D273).
fn head(pr: &Project, l: &Loaded, w: &[&RemoteRead], req: &Request) -> String {
    let names: Vec<&str> = w.iter().map(|r| r.name).collect();
    let hosts: Vec<&str> = req.hosts.iter().map(String::as_str).collect();
    format!(
        "project {}: {} turns on {} for {}",
        pr.display,
        gated_names(l),
        names.join(", "),
        hosts.join(", "),
    )
}

/// One project's request as its line and its prompt show it.
struct Shown<'p> {
    /// The project's identity, `None` when it has none (D274).
    id: Option<&'p Identity>,
    /// The line's start ([`head`]).
    head: String,
    display: &'p str,
    file: String,
    /// The identity's root and origin (unchecked without one, D274).
    root: String,
    origin: String,
    w: &'p [&'static RemoteRead],
    req: &'p Request,
}

/// Ask the user about `s` (P §9.10 Prompt): each host marked when a
/// credential is bound to it (D248).
fn prompt(g: &RunGate, s: &Shown, once: bool) -> Reply {
    let hosts: Vec<(String, bool)> = (s.req.hosts.iter())
        .map(|h| (h.clone(), g.auth.auth_for(h) != GitlabAuth::Anonymous))
        .collect();
    let view = PromptView {
        display: s.display,
        origin: &s.origin,
        root: &s.root,
        file: &s.file,
        reads: s.w,
        hosts: &hosts,
    };
    ask(g.term.as_ref(), &view, once)
}

/// The line of `step` (P §9.10 Lines) pushed to `diag`, after the prompt
/// when the step asks and the run is interactive; whether the widening
/// applies.
fn outcome(step: &Step, s: &Shown, g: &RunGate, diag: &Diagnostics) -> bool {
    let head = &s.head;
    let path = |why: &Why| why_path(g, why);
    let note = |rest: &str| diag.note(None, None, format!("{head}; {rest}"));
    let warn = |rest: String| diag.warn(WarnClass::Trust, None, None, format!("{head}; {rest}"));
    match step {
        Step::Allowed(Why::Mode) => note("applied (repo-remote-reads = allow)"),
        Step::Allowed(why) => note(&format!("applied (allowed in {})", path(why))),
        Step::Denied(why) => note(&format!("not applied (denied in {})", path(why))),
        Step::DenyRun(source) => warn(format!(
            "not applied (repo-remote-reads = deny from {})",
            source_name(*source)
        )),
        Step::DenyMode => warn(format!(
            "not applied (repo-remote-reads = deny; add the repository to \
             [repo-remote-reads] allow in {} to allow it)",
            g.global
        )),
        Step::Ask { once } if g.interactive() => {
            let reply = prompt(g, s, *once);
            let answer = match reply {
                Reply::Always => Some(Answer::Always),
                Reply::Never => Some(Answer::Never),
                Reply::Yes | Reply::No => None,
            };
            if let Some(answer) = answer {
                remember(g, s, answer, diag);
            }
            return match reply {
                Reply::Yes | Reply::Always => {
                    note("applied (answered yes)");
                    true
                }
                Reply::No | Reply::Never => {
                    note("not applied (declined at the prompt)");
                    false
                }
            };
        }
        Step::Ask { .. } => warn(format!(
            "not applied: no terminal to ask (repo-remote-reads = {}); to allow this \
             repository, add a [[repo-remote-reads.allow]] entry for it to {}; to allow \
             every project for this run, set PIN_TOOLKIT_REPO_REMOTE_READS=allow or pass \
             --repo-remote-reads allow",
            g.mode.as_str(),
            g.global
        )),
    }
    matches!(step, Step::Allowed(_))
}

/// Remember `answer` to `s`'s request in the state file, then show the
/// hint (P §9.10 Write, Hint; D253, D254, D255, D262, D274). An answer
/// that cannot be written (no identity, CI, no state directory, the file
/// ignored in this run, a write error) holds for this run only, with one
/// `config` warning; without an identity no hint either.
fn remember(g: &RunGate, s: &Shown, answer: Answer, diag: &Diagnostics) {
    let path = g.state_path.as_deref();
    let refused = |error: &str| {
        let file = path.map_or_else(|| "the state file".into(), |p| p.display().to_string());
        let text = format!(
            "could not remember the answer in {file} ({error}); it holds for this run only"
        );
        diag.warn(WarnClass::Config, None, None, text);
    };
    let Some(id) = s.id else {
        return refused("the root or origin cannot be stored");
    };
    let always = answer == Answer::Always;
    let m = Remembered {
        id: id.clone(),
        answer,
        reads: (s.w.iter())
            .filter(|_| always)
            .map(|r| r.name.to_string())
            .collect(),
        hosts: (s.req.hosts.iter()).filter(|_| always).cloned().collect(),
        date: pin_core::ver::age::iso_date(pin_core::run::now_unix()),
    };
    if let Err(error) = store(g, path, &m, diag) {
        refused(&error);
    }
    let e = ExportEntry {
        answer,
        id,
        reads: &m.reads,
        hosts: &m.hosts,
        stale: false,
    };
    g.term.write(&hint_lines(&e, g.managed, &g.global));
}

/// Write `m` into the state file at `path`: the entry of its identity
/// (the root compared resolved, D267) replaced or added, the file written
/// atomically (D253). Never in CI (plan review L15), never over a file
/// this run ignored (D252); the reason otherwise, naming no value.
fn store(
    g: &RunGate,
    path: Option<&Path>,
    m: &Remembered,
    diag: &Diagnostics,
) -> Result<(), String> {
    if g.ci {
        return Err("not written in CI".into());
    }
    let Some(path) = path else {
        return Err("no state directory: no absolute XDG_STATE_HOME or HOME".into());
    };
    g.load(path, diag);
    let mut lazy = g.state.borrow_mut();
    let mut file = match &*lazy {
        Lazy::Loaded(_, false) => return Err("ignored in this run".into()),
        Lazy::Loaded(StateLoad::Read(f), true) => f.clone(),
        _ => StateFile::default(),
    };
    let id = &m.id;
    let same = |x: &Remembered| x.id.origin == id.origin && resolve_root(&x.id.root) == id.root;
    file.entries.retain(|x| !same(x));
    file.upsert(m.clone());
    state::write(path, &file).map_err(|e| e.kind().to_string())?;
    *lazy = Lazy::Loaded(StateLoad::Read(file), true);
    Ok(())
}

/// Whether Home Manager manages the global config at `global` (D255):
/// the facts of [`crate::export::config_is_managed`] from the file
/// system, `store_dir` (`None`: `/nix/store`) the store. Never writes:
/// the probe is an append-open of a regular file that writes nothing; a
/// missing file is writable.
pub fn config_is_managed(global: &Path, store_dir: Option<&Path>) -> bool {
    use std::io::ErrorKind;
    let symlink = std::fs::symlink_metadata(global).is_ok_and(|m| m.file_type().is_symlink());
    let canonical = std::fs::canonicalize(global).ok();
    let store = resolve_root(store_dir.unwrap_or(Path::new("/nix/store")));
    // Only a regular file is probed (a FIFO would block the open).
    let regular = std::fs::metadata(global).is_ok_and(|m| m.is_file());
    let probe = || std::fs::OpenOptions::new().append(true).open(global);
    let writable = !regular
        || match probe() {
            Ok(_) => true,
            Err(e) => !matches!(
                e.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ),
        };
    crate::export::config_is_managed(GlobalFacts {
        symlink,
        canonical: canonical.as_deref(),
        store: &store,
        writable,
    })
}

/// How a step-2 line names the source of a run-wide `deny`.
fn source_name(s: ModeSource) -> &'static str {
    match s {
        ModeSource::Cli => "--repo-remote-reads",
        ModeSource::Env | ModeSource::Global | ModeSource::Default => {
            "PIN_TOOLKIT_REPO_REMOTE_READS"
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::*;
    use crate::Process;
    use crate::cli::Cli;
    use crate::config::{Origin, global};
    use crate::terminal::Scripted;
    use pin_core::git::parse_remote_url;

    const PRIMARY: &str = "gitlab.example.com";
    const ORIGIN: &str = "https://gitlab.example.com/group/app.git";

    /// The host context of a project with origin `url` under the global
    /// config `version = 1` + `text`, the API built (step 3 reachable).
    fn ctx(text: &str, url: &str, primary: &str) -> HostCtx {
        let layer = global::parse(Path::new("g.toml"), &format!("version = 1\n{text}")).unwrap();
        let run = Effective::fold(&[layer]);
        let origin = parse_remote_url(url).unwrap();
        let (_, own) =
            crate::projects::trust_inputs(&run, &run, Some(&origin), primary, &BTreeMap::new());
        HostCtx {
            own: OwnPathInputs {
                api_built: true,
                ..own
            },
            gitlab: GitlabHosts::default(),
        }
    }

    /// V1e1a.T3 (D454): the `api-includes` hosts are the resolve set's
    /// hosts that remote reads may reach (a host listed but not allowed
    /// is not asked).
    #[test]
    fn api_includes_hosts_are_resolve_set_and_allowed() {
        use pin_core::policy::RemoteReads;
        let mut c = ctx("", ORIGIN, PRIMARY);
        c.gitlab = GitlabHosts {
            resolve: ["gitlab.example.com", "other.example"]
                .map(String::from)
                .into(),
            allowed: RemoteReads {
                hosts: [("gitlab.example.com".to_string(), None)].into(),
            },
            sources: BTreeSet::new(),
            trusted_sources: BTreeSet::new(),
        };
        assert_eq!(api_includes_hosts(&c), hosts(&["gitlab.example.com"]));
    }

    /// V1e1b.T2 (D481): without a `sources` URL entry there is no URL host.
    #[test]
    fn gitlab_hosts_without_sources_have_no_url_host() {
        let eff = Effective::fold(&[]);
        assert!(GitlabHosts::of(&eff, PRIMARY).sources.is_empty());
    }

    /// A folded `sources` value naming `project` on `host` (D472).
    fn url(host: &str, project: &str) -> SourceValue {
        SourceValue::Url {
            host: host.into(),
            project: project.into(),
        }
    }

    /// `eff` with the URL entries `repo` in the repository slot, `trusted`
    /// in the trusted slot (global), and one global local path.
    fn with_sources(repo: &[(&str, &str)], trusted: &[(&str, &str)]) -> Effective {
        let mut eff = Effective::fold(&[]);
        for (h, p) in repo {
            let v = (p.to_string(), url(h, p));
            eff.sources.repo.insert(p.to_ascii_lowercase(), v);
        }
        for (h, p) in trusted {
            let v = (p.to_string(), url(h, p), Origin::Global);
            eff.sources.trusted.insert(p.to_ascii_lowercase(), v);
        }
        let local = SourceValue::Local("/srv/ci-lib".into());
        let v = ("l/local".to_string(), local, Origin::Global);
        eff.sources.trusted.insert("l/local".into(), v);
        eff
    }

    /// V1e1b.T12 (D481, §F.8, VD71): the `api-sources` hosts are the URL
    /// hosts of both slots that are in the resolve set and allowed for
    /// remote reads; an include host no entry names is not asked.
    #[test]
    fn api_sources_hosts_are_url_hosts_allowed() {
        use pin_core::policy::RemoteReads;
        let eff = with_sources(
            &[("url.example", "a/x"), ("listed.example", "b/y")],
            &[("far.example", "c/z")],
        );
        let mut c = ctx("", ORIGIN, PRIMARY);
        c.gitlab = GitlabHosts::of(&eff, PRIMARY);
        let want: BTreeSet<String> = ["url.example", "listed.example", "far.example"]
            .map(String::from)
            .into();
        assert_eq!(c.gitlab.sources, want, "GitlabHosts::of: URL hosts only");
        c.gitlab.resolve = [PRIMARY, "url.example", "listed.example"]
            .map(String::from)
            .into();
        c.gitlab.allowed = RemoteReads {
            hosts: [
                (PRIMARY.to_string(), None),
                ("url.example".to_string(), None),
            ]
            .into(),
        };
        assert_eq!(api_sources_hosts(&c), hosts(&["url.example"]));
    }

    /// A gate context whose resolve set is the primary, with the hosts of
    /// `global`'s `[hosts]` and the `sources` entries `repo` and `trusted`.
    fn widened_ctx(
        global: &str,
        repo: &[(&str, &str)],
        trusted: &[(&str, &str)],
    ) -> (HostCtx, Effective) {
        let mut c = ctx(global, ORIGIN, PRIMARY);
        let mut eff = with_sources(repo, trusted);
        let text = format!("version = 1\n{global}");
        let layer = global::parse(Path::new("g.toml"), &text).unwrap();
        eff.hosts = Effective::fold(&[layer]).hosts;
        c.gitlab = GitlabHosts::of(&eff, PRIMARY);
        (c, eff)
    }

    /// `far.example`, a GitLab host that no `gitlab-hosts` names, allowed in
    /// the global file.
    const FAR_ALLOWED: &str = "[hosts.\"far.example\"]\nkind = \"gitlab\"\nremote-reads = true\n";

    /// V1e2b.T13 (D682, D683): the repository sets only `api-sources = true`;
    /// the global file maps a project to a host outside the resolve set and
    /// allows it. That host is read (D682), so the request names it.
    #[test]
    fn api_sources_gate_names_widened_host() {
        let (c, _) = widened_ctx(FAR_ALLOWED, &[], &[("far.example", "c/z")]);
        assert_eq!(api_sources_hosts(&c), hosts(&["far.example"]));
        let (origin, mut l) = layer(Origin::Repo, None);
        l.api_sources = Some(true);
        let (_, req) = request(&loaded(vec![(origin, l)]), &c, SWITCH_FIELDS).expect("a request");
        let far: BTreeSet<String> = ["far.example".to_string()].into();
        assert_eq!((req.reads, req.hosts), (["api-sources"].into(), far));
        // Not allowed in the global file: not read, not named (VD44).
        let (c, _) = widened_ctx("", &[], &[("far.example", "c/z")]);
        assert_eq!(api_sources_hosts(&c), hosts(&[]));
    }

    /// V1e2b.T13 (D682, VD44): a repository's own entry widens nothing: the
    /// same host and `[hosts]` entry, not read and not named.
    #[test]
    fn api_sources_gate_repo_entry_not_widened() {
        let (c, eff) = widened_ctx(FAR_ALLOWED, &[("far.example", "c/z")], &[]);
        assert!(crate::config::remote_reads(&eff, PRIMARY).host_allowed("far.example"));
        assert_eq!(api_sources_hosts(&c), hosts(&[]));
    }

    /// V1e1b.T12 (D481): without a URL entry (none, or local paths only)
    /// the switch reads nothing (`Unused`); with one whose host is not
    /// reachable it names no host.
    #[test]
    fn api_sources_unused_without_url() {
        let mut c = ctx("", ORIGIN, PRIMARY);
        c.gitlab = GitlabHosts::of(&Effective::fold(&[]), PRIMARY);
        assert_eq!(api_sources_hosts(&c), SwitchHosts::Unused, "no entry");
        c.gitlab = GitlabHosts::of(&with_sources(&[], &[]), PRIMARY);
        assert!(c.gitlab.sources.is_empty(), "a local path has no host");
        assert_eq!(api_sources_hosts(&c), SwitchHosts::Unused, "local only");
        c.gitlab = GitlabHosts::of(&with_sources(&[("far.example", "a/x")], &[]), PRIMARY);
        assert_eq!(api_sources_hosts(&c), hosts(&[]), "URL host outside");
    }

    /// V1e1b.T12 (L2, the `api-sources` form of N4): over generated URL
    /// entries, resolve sets and allowed hosts, every URL host a read
    /// through an entry may reach (enabled, allowed for its project)
    /// is a gate host (gate ⊇ reads), and `Unused` iff no URL entry.
    /// "Reads" restates `follow::route`'s URL branch (resolve set or a
    /// trusted entry's host (D682), then host, then prefix): `route` is `pub(crate)` in pin-core by design
    /// (plan T34's visibility grep), so it cannot be called from here.
    /// pin-core's `route_*` tests pin that branch, and the binary-level
    /// tests (`tests/sources_api.rs`, T21, T22) tie the two (T18b,
    /// checkpoint L2).
    #[test]
    fn api_sources_gate_covers_reads() {
        use pin_core::policy::{PathPrefix, ProjectPath, RemoteReads};
        let universe = ["a.example", "b.example:8443", "c.example"];
        let entries = [
            ("a.example", "teama/x"),
            ("b.example:8443", "teamb/y"),
            ("c.example", "teama/z"),
            ("a.example", "teamb/w"),
        ];
        let prefix = || Some(vec![PathPrefix::parse("teama").unwrap()]);
        let base = ctx("", ORIGIN, PRIMARY);
        let mut cases = 0;
        for pick in 0..1usize << entries.len() {
            let chosen: Vec<(&str, &str)> = (entries.iter().enumerate())
                .filter(|(i, _)| pick >> i & 1 == 1)
                .map(|(_, e)| *e)
                .collect();
            let (repo, trusted) = chosen.split_at(chosen.len() / 2);
            let eff = with_sources(repo, trusted);
            for res in 0..1usize << universe.len() {
                for allow in 0..3usize.pow(universe.len() as u32) {
                    let mut c = base.clone();
                    c.gitlab = GitlabHosts::of(&eff, PRIMARY);
                    c.gitlab.resolve = (universe.iter().enumerate())
                        .filter(|(i, _)| res >> i & 1 == 1)
                        .map(|(_, h)| h.to_string())
                        .collect();
                    let mut hosts = BTreeMap::new();
                    for (i, h) in universe.iter().enumerate() {
                        match allow / 3usize.pow(i as u32) % 3 {
                            0 => {}
                            1 => drop(hosts.insert(h.to_string(), None)),
                            _ => drop(hosts.insert(h.to_string(), prefix())),
                        }
                    }
                    c.gitlab.allowed = RemoteReads { hosts };
                    let got = api_sources_hosts(&c);
                    let reads = chosen.iter().filter(|e @ (h, p)| {
                        let p = ProjectPath::parse(p).unwrap();
                        let enabled = c.gitlab.resolve.contains(*h) || trusted.contains(e);
                        enabled && c.gitlab.allowed.allows(h, &p)
                    });
                    match &got {
                        SwitchHosts::Unused => assert!(chosen.is_empty(), "{chosen:?}"),
                        SwitchHosts::Hosts(hs) => {
                            assert!(!chosen.is_empty(), "Hosts without a URL entry");
                            for (h, p) in reads {
                                assert!(hs.contains(*h), "{h} {p}: read, not gated: {hs:?}");
                            }
                        }
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 16 * 8 * 27);
    }

    /// V1e2b.T11 (D681; L2 of [`api_sources_gate_covers_reads`]): over
    /// generated resolve sets, allowed hosts and copies, the origin host of a
    /// copy that a check may ask (in the resolve set, allowed for the copy's
    /// project) is a gate host. "May ask" restates `follow::upstream`, which
    /// is `pub(crate)` in pin-core.
    #[test]
    fn check_upstream_gate_covers_reads() {
        use pin_core::policy::{PathPrefix, ProjectPath, RemoteReads};
        let row = (SWITCH_FIELDS.iter()).find(|f| f.name == "check-upstream");
        let row = row.expect("a check-upstream row");
        let universe = [PRIMARY, "b.example:8443", "c.example"];
        let project = ProjectPath::parse("teama/ci-lib").unwrap();
        let mut asked = 0;
        for res in 0..1usize << universe.len() {
            for allow in 0..4usize.pow(universe.len() as u32) {
                let mut c = ctx("", ORIGIN, PRIMARY);
                c.gitlab.resolve = (universe.iter().enumerate())
                    .filter(|(i, _)| res >> i & 1 == 1)
                    .map(|(_, h)| h.to_string())
                    .collect();
                let mut allowed = BTreeMap::new();
                for (i, h) in universe.iter().enumerate() {
                    let paths = match allow / 4usize.pow(i as u32) % 4 {
                        0 => continue,
                        1 => None,
                        2 => Some(vec![PathPrefix::parse("teama").unwrap()]),
                        _ => Some(vec![PathPrefix::parse("teamb").unwrap()]),
                    };
                    allowed.insert(h.to_string(), paths);
                }
                c.gitlab.allowed = RemoteReads { hosts: allowed };
                let SwitchHosts::Hosts(gate) = (row.hosts)(&c) else {
                    panic!("check-upstream is never unused");
                };
                for h in universe {
                    if c.gitlab.resolve.contains(h) && c.gitlab.allowed.allows(h, &project) {
                        asked += 1;
                        assert!(gate.contains(h), "{h}: asked, not gated: {gate:?}");
                    }
                }
            }
        }
        // Per host: in half of the resolve sets, allowed in two of four ways.
        assert_eq!(asked, universe.len() * 4 * 2 * 16);
    }

    fn layer(origin: Origin, v: Option<bool>) -> (Origin, Layer) {
        let l = Layer {
            origin,
            own_path_api: v,
            ..Layer::default()
        };
        (origin, l)
    }

    /// A `Loaded` of `layers` whose repository file is `.pin-toolkit.toml`.
    fn loaded(layers: Vec<(Origin, Layer)>) -> Loaded {
        let plain: Vec<Layer> = layers.iter().map(|(_, l)| l.clone()).collect();
        Loaded {
            eff: Effective::fold(&plain),
            global_file: None,
            repo_file: Some(".pin-toolkit.toml".into()),
            repo_named: false,
            gated: (layers.iter().position(|(o, _)| *o == Origin::Repo))
                .into_iter()
                .collect(),
            layers,
            env_primary: false,
            ignored_gitlab_host: None,
            state_file: None,
            ci: false,
            global: Default::default(),
            group_files: Vec::new(),
            group_dirs: Vec::new(),
            group_skips: Vec::new(),
            group_dropped: Vec::new(),
        }
    }

    /// `own-path-api` with its hosts fixed to {gitlab.example.com}.
    const FIXED: &[SwitchField] = &[SwitchField {
        name: name::OWN_PATH_API,
        get: |e| e.own_path_api,
        off: |e| e.own_path_api = false,
        hosts: |_| SwitchHosts::Hosts([PRIMARY.to_string()].into()),
    }];

    fn hosts(hs: &[&str]) -> SwitchHosts {
        SwitchHosts::Hosts(hs.iter().map(|h| h.to_string()).collect())
    }

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/` (never /tmp),
    /// removed when dropped (M-R.T36, N9).
    struct Scratch(std::path::PathBuf);

    impl std::ops::Deref for Scratch {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for Scratch {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&self.0, mode);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    /// A project at `root` with `origin`, nothing else read.
    fn project(root: &Path, origin: Option<Remote>) -> Project {
        Project {
            root: root.to_path_buf(),
            display: ".".into(),
            inputs: vec![],
            loaded: Err(pin_core::report::ErrorEntry {
                file: ".pin-toolkit.toml".into(),
                line: None,
                message: "unused".into(),
            }),
            origin,
            origin_refused: None,
        }
    }

    /// D267: `link/app` (`link -> real`) resolves to `real/app`'s
    /// canonical form, an absent root stays as written, and the other
    /// fields are kept.
    #[cfg(unix)]
    #[test]
    fn resolve_roots_cases() {
        let dir = scratch("gate-resolve-roots");
        std::fs::create_dir_all(dir.join("real/app")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        let canonical = std::fs::canonicalize(dir.join("real/app")).unwrap();
        assert_eq!(resolve_root(&dir.join("link/app")), canonical);
        assert_eq!(resolve_root(&dir.join("real/app")), canonical);
        assert_eq!(resolve_root(&dir.join("nope/app")), dir.join("nope/app"));
        let entry = |root: PathBuf| Entry {
            root,
            origin: Some("gitlab.example.com/group/app".into()),
            reads: Some(vec![name::OWN_PATH_API.into()]),
            hosts: Some(vec![PRIMARY.into()]),
        };
        let got = resolve_entries(&[entry(dir.join("link/app")), entry(dir.join("nope/app"))]);
        assert_eq!(got, [entry(canonical.clone()), entry(dir.join("nope/app"))]);
        let remembered = |root: PathBuf| Remembered {
            id: Identity::new(root, "gitlab.example.com/group/app".into()).unwrap(),
            answer: pin_core::policy::Answer::Always,
            reads: vec![name::OWN_PATH_API.into()],
            hosts: vec![PRIMARY.into()],
            date: "2026-11-21".into(),
        };
        let got = resolve_remembered(&[remembered(dir.join("link/app"))]);
        assert_eq!(got, [remembered(canonical)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// PD61, D259, D274: the canonical root with the origin (`""` for a
    /// loose folder); none for a root holding ESC or an origin outside the
    /// identity form.
    #[test]
    fn identity_cases() {
        let dir = scratch("gate-identity");
        let app = dir.join("app");
        std::fs::create_dir_all(&app).unwrap();
        let canonical = std::fs::canonicalize(&app).unwrap();
        let origin = parse_remote_url(ORIGIN);
        let id = identity(&project(&app, origin.clone())).unwrap();
        assert_eq!(
            (id.root, id.origin.as_str()),
            (canonical.clone(), "gitlab.example.com/group/app")
        );
        let id = identity(&project(&app, None)).unwrap();
        assert_eq!((id.root, id.origin.as_str()), (canonical, ""));
        let esc = dir.join("a\u{1b}b");
        std::fs::create_dir_all(&esc).unwrap();
        assert_eq!(identity(&project(&esc, origin)), None);
        let odd = Remote {
            host: PRIMARY.into(),
            port: None,
            path: "group/a b".into(),
        };
        assert_eq!(identity(&project(&app, Some(odd))), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// D255 (Lane B deviation 3): the facts come from the file system: a
    /// link into the store, a file that cannot be written; a writable
    /// file, a missing one and a link outside the store are not managed.
    /// Nothing is written.
    #[cfg(unix)]
    #[test]
    fn config_is_managed_fs() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = scratch("gate-managed");
        let store = dir.join("store");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("abc-config.toml"), "version = 1\n").unwrap();
        symlink(store.join("abc-config.toml"), dir.join("linked.toml")).unwrap();
        let linked = dir.join("linked.toml");
        assert!(config_is_managed(&linked, Some(&store)));
        assert!(!config_is_managed(&linked, Some(&dir.join("other"))));
        std::fs::write(dir.join("plain.toml"), "version = 1\n").unwrap();
        let plain = dir.join("plain.toml");
        let before = std::fs::metadata(&plain).unwrap().modified().unwrap();
        assert!(!config_is_managed(&plain, Some(&store)));
        assert!(!config_is_managed(&plain, None));
        assert_eq!(
            std::fs::metadata(&plain).unwrap().modified().unwrap(),
            before
        );
        assert_eq!(std::fs::read(&plain).unwrap(), b"version = 1\n");
        assert!(!config_is_managed(&dir.join("missing.toml"), Some(&store)));
        symlink(&plain, dir.join("outside.toml")).unwrap();
        assert!(!config_is_managed(&dir.join("outside.toml"), Some(&store)));
        let ro = dir.join("ro.toml");
        std::fs::write(&ro, "version = 1\n").unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o444)).unwrap();
        if rustix::process::geteuid().is_root() {
            eprintln!("skipped the read-only case: running as root");
        } else {
            assert!(config_is_managed(&ro, Some(&store)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A process in `cwd` with `env`, `.git` lookups stopped at `ceiling`,
    /// and its parsed command line (no arguments).
    fn process(cwd: &Path, env: &BTreeMap<String, String>, ceiling: &Path) -> (Process, Cli) {
        let args = vec![std::ffi::OsString::from("pin-toolkit")];
        let (cli, _) = crate::cli::parse(&args).unwrap();
        let p = Process {
            args,
            env: env.clone(),
            cwd: cwd.to_path_buf(),
            git_ceiling: Some(ceiling.to_path_buf()),
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        (p, cli)
    }

    /// The scratch env of `dir`: HOME, XDG_CONFIG_HOME and XDG_STATE_HOME
    /// below it, and `extra`.
    fn scratch_env(dir: &Path, extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let at = |k: &str, rel: &str| (k.to_string(), dir.join(rel).display().to_string());
        let mut env: BTreeMap<String, String> = [
            at("HOME", "home"),
            at("XDG_CONFIG_HOME", "xdg"),
            at("XDG_STATE_HOME", "state"),
        ]
        .into();
        env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        env
    }

    /// V1e1a.T3 (D455; P §9.10, S68), review M2: a repository-only
    /// `api-includes = true` under mode `deny` is gated: the project's
    /// effective switch is `false` after `apply`, with one trust warning.
    #[test]
    fn repo_only_api_includes_gated() {
        let dir = scratch("gate-api-includes");
        let root = dir.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let file = "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n";
        std::fs::write(root.join(".pin-toolkit.toml"), file).unwrap();
        let env = scratch_env(&dir, &[]);
        let (p, cli) = process(&root, &env, &dir);
        let run = crate::config::load_run(&p, &cli).unwrap();
        let loaded = crate::config::load_project(&p, &run, &root, &cli).unwrap();
        assert!(
            loaded.eff.api_includes,
            "premise: the repository turns it on"
        );
        let mut projects = [Project {
            root: root.clone(),
            display: ".".into(),
            inputs: vec![],
            loaded: Ok(loaded),
            origin: None,
            origin_refused: None,
        }];
        let mut eff = run.eff();
        eff.repo_remote_reads = GateMode::Deny;
        let auth = GitlabEnv::default();
        let term = Arc::new(Scripted::new(&[]));
        let g = RunGate::new(
            &eff,
            ModeSource::Global,
            &env,
            term,
            None,
            "g.toml".into(),
            false,
            &auth,
        );
        let diag = Diagnostics::default();
        apply(&mut projects, &g, SWITCH_FIELDS, &eff, PRIMARY, &diag);
        assert!(!projects[0].loaded.as_ref().unwrap().eff.api_includes);
        let lines: Vec<String> = diag.take().into_iter().map(|d| d.message).collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("turns on api-includes") && lines[0].contains("not applied"),
            "{lines:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// V1e1b.T12 (D481; P §9.10, S11): a repository-only
    /// `api-sources = true` with a URL entry on an allowed host is gated
    /// under mode `deny`: off after `apply`, with one trust warning.
    #[test]
    fn repo_only_api_sources_gated() {
        let dir = scratch("gate-api-sources");
        let root = dir.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let file = "version = 1\n[plugins.gitlab-ci]\napi-sources = true\n";
        std::fs::write(root.join(".pin-toolkit.toml"), file).unwrap();
        let env = scratch_env(&dir, &[]);
        let (p, cli) = process(&root, &env, &dir);
        let run = crate::config::load_run(&p, &cli).unwrap();
        let mut loaded = crate::config::load_project(&p, &run, &root, &cli).unwrap();
        assert!(
            loaded.eff.api_sources,
            "premise: the repository turns it on"
        );
        // The repository's URL entry on the primary (T13/T14 parse and fold it).
        let entry = ("teama/ci-lib".to_string(), url(PRIMARY, "teama/ci-lib"));
        loaded.eff.sources.repo.insert("teama/ci-lib".into(), entry);
        let mut projects = [Project {
            root: root.clone(),
            display: ".".into(),
            inputs: vec![],
            loaded: Ok(loaded),
            origin: None,
            origin_refused: None,
        }];
        let mut eff = run.eff();
        eff.repo_remote_reads = GateMode::Deny;
        let auth = GitlabEnv::default();
        let term = Arc::new(Scripted::new(&[]));
        let g = RunGate::new(
            &eff,
            ModeSource::Global,
            &env,
            term,
            None,
            "g.toml".into(),
            false,
            &auth,
        );
        let diag = Diagnostics::default();
        apply(&mut projects, &g, SWITCH_FIELDS, &eff, PRIMARY, &diag);
        assert!(!projects[0].loaded.as_ref().unwrap().eff.api_sources);
        let lines: Vec<String> = diag.take().into_iter().map(|d| d.message).collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("turns on api-sources") && lines[0].contains("not applied"),
            "{lines:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// V1e2b.T11 (D681; P §9.10, VD71): a repository-only
    /// `check-upstream = true` is gated under mode `deny`: off after `apply`,
    /// with one trust warning that names the switch and the host.
    #[test]
    fn repo_only_check_upstream_gated() {
        let dir = scratch("gate-check-upstream");
        let root = dir.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let file = "version = 1\n[plugins.gitlab-ci]\ncheck-upstream = true\n";
        std::fs::write(root.join(".pin-toolkit.toml"), file).unwrap();
        let env = scratch_env(&dir, &[]);
        let (p, cli) = process(&root, &env, &dir);
        let run = crate::config::load_run(&p, &cli).unwrap();
        let loaded = crate::config::load_project(&p, &run, &root, &cli).unwrap();
        assert!(
            loaded.eff.check_upstream,
            "premise: the repository turns it on"
        );
        let mut projects = [Project {
            root: root.clone(),
            display: ".".into(),
            inputs: vec![],
            loaded: Ok(loaded),
            origin: None,
            origin_refused: None,
        }];
        let mut eff = run.eff();
        eff.repo_remote_reads = GateMode::Deny;
        let auth = GitlabEnv::default();
        let term = Arc::new(Scripted::new(&[]));
        let g = RunGate::new(
            &eff,
            ModeSource::Global,
            &env,
            term,
            None,
            "g.toml".into(),
            false,
            &auth,
        );
        let diag = Diagnostics::default();
        apply(&mut projects, &g, SWITCH_FIELDS, &eff, PRIMARY, &diag);
        assert!(!projects[0].loaded.as_ref().unwrap().eff.check_upstream);
        let lines: Vec<String> = diag.take().into_iter().map(|d| d.message).collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("turns on check-upstream")
                && lines[0].contains(PRIMARY)
                && lines[0].contains("not applied"),
            "{lines:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// D268 (plan review H2; P41): a loose folder (no `.git`, no origin)
    /// whose own file turns on a switch whose hosts need no origin is
    /// asked about as `({root}, no origin)`, and `a` remembers it as
    /// `origin = ""` at the canonical root.
    #[test]
    fn loose_project_always_writes_empty_origin() {
        let dir = scratch("gate-loose");
        let root = dir.join("loose");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".pin-toolkit.toml"),
            "version = 1\nown-path-api = true\n",
        )
        .unwrap();
        let env = scratch_env(&dir, &[]);
        let (p, cli) = process(&root, &env, &dir);
        let run = crate::config::load_run(&p, &cli).unwrap();
        let loaded = crate::config::load_project(&p, &run, &root, &cli).unwrap();
        let mut projects = [Project {
            root: root.clone(),
            display: ".".into(),
            inputs: vec![],
            loaded: Ok(loaded),
            origin: None,
            origin_refused: None,
        }];
        let mut eff = run.eff();
        eff.repo_remote_reads = GateMode::AskOnce;
        let term = Arc::new(Scripted::new(&["a"]));
        let state_path = dir.join("state/pin-toolkit/remote-reads.toml");
        let auth = GitlabEnv::default();
        let g = RunGate::new(
            &eff,
            ModeSource::Global,
            &env,
            term.clone(),
            Some(state_path.clone()),
            "g.toml".into(),
            false,
            &auth,
        );
        let diag = Diagnostics::default();
        apply(&mut projects, &g, FIXED, &eff, PRIMARY, &diag);
        let canonical = std::fs::canonicalize(&root).unwrap();
        let shown = format!("({}, no origin)", canonical.display());
        assert!(term.written().contains(&shown), "{}", term.written());
        let StateLoad::Read(f) = state::read(&state_path) else {
            panic!("no state file")
        };
        assert_eq!(f.entries.len(), 1);
        let m = &f.entries[0];
        assert_eq!(
            (m.answer, &m.id.root, m.id.origin.as_str()),
            (Answer::Always, &canonical, "")
        );
        assert_eq!(
            (&m.reads[..], &m.hosts[..]),
            (
                &[name::OWN_PATH_API.to_string()][..],
                &[PRIMARY.to_string()][..]
            )
        );
        assert!(projects[0].loaded.as_ref().unwrap().eff.own_path_api);
        let lines: Vec<String> = diag.take().into_iter().map(|d| d.message).collect();
        let note = ".pin-toolkit.toml turns on own-path-api for gitlab.example.com; \
                    applied (answered yes)";
        assert_eq!(lines, [format!("project .: {note}")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// I-CI defence in depth (plan review L15; P40): in CI `remember`
    /// neither opens nor writes the state file; it warns once.
    #[test]
    fn remember_never_in_ci() {
        let dir = scratch("gate-remember-ci");
        let env = scratch_env(&dir, &[("CI", "true")]);
        let mut eff = Effective::fold(&[]);
        eff.repo_remote_reads = GateMode::AskOnce;
        let state_path = dir.join("state/pin-toolkit/remote-reads.toml");
        let auth = GitlabEnv::default();
        let g = RunGate::new(
            &eff,
            ModeSource::Global,
            &env,
            Arc::new(Scripted::new(&[])),
            Some(state_path.clone()),
            "g.toml".into(),
            false,
            &auth,
        );
        assert!(g.ci);
        let id = Identity::new(dir.join("app"), String::new()).unwrap();
        let req = Request {
            reads: vec![name::OWN_PATH_API],
            hosts: [PRIMARY.to_string()].into(),
        };
        let w = [&REMOTE_READ_SWITCHES[0]];
        let shown = Shown {
            id: Some(&id),
            head: String::new(),
            display: ".",
            file: ".pin-toolkit.toml".into(),
            root: id.root.display().to_string(),
            origin: String::new(),
            w: &w,
            req: &req,
        };
        let diag = Diagnostics::default();
        remember(&g, &shown, Answer::Always, &diag);
        assert!(!dir.join("state").exists());
        let warned: Vec<(WarnClass, String)> = diag
            .take()
            .into_iter()
            .map(|d| (d.class, d.message))
            .collect();
        let text = format!(
            "could not remember the answer in {} (not written in CI); it holds for this run only",
            state_path.display()
        );
        assert_eq!(warned, [(WarnClass::Config, text)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// T28a (L3, D277; P12b): the CI guard sits in `load`, the one
    /// reader: in CI it leaves the state unread and warns about nothing,
    /// even for an unparsable file.
    #[test]
    fn load_in_ci_reads_nothing() {
        let dir = scratch("gate-load-ci");
        let env = scratch_env(&dir, &[("CI", "true")]);
        let state_path = dir.join("state/pin-toolkit/remote-reads.toml");
        std::fs::create_dir_all(state_path.parent().unwrap()).unwrap();
        std::fs::write(&state_path, "version = [\n").unwrap();
        let auth = GitlabEnv::default();
        let g = RunGate::new(
            &Effective::fold(&[]),
            ModeSource::Global,
            &env,
            Arc::new(Scripted::new(&[])),
            Some(state_path.clone()),
            "g.toml".into(),
            false,
            &auth,
        );
        let diag = Diagnostics::default();
        g.load(&state_path, &diag);
        assert!(matches!(*g.state.borrow(), Lazy::Unread));
        assert_eq!(diag.take().len(), 0);
        // Outside CI the same file is read, ignored and warned about.
        let env = scratch_env(&dir, &[]);
        let g = RunGate {
            env: &env,
            ci: false,
            ..g
        };
        g.load(&state_path, &diag);
        assert!(matches!(
            *g.state.borrow(),
            Lazy::Loaded(StateLoad::Ignored(_), false)
        ));
        assert_eq!(diag.take().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn switch_fields_match_table() {
        let fields: Vec<&str> = SWITCH_FIELDS.iter().map(|f| f.name).collect();
        let table: Vec<&str> = REMOTE_READ_SWITCHES.iter().map(|r| r.name).collect();
        assert_eq!(fields, table);
        // Every switch on: `own-path-api` and `api-includes` (V1e1a.T3),
        // `api-sources` (V1e1b.T12), `check-upstream` (V1e2b.T11).
        let (origin, mut l) = layer(Origin::Repo, Some(true));
        l.api_includes = Some(true);
        l.api_sources = Some(true);
        l.check_upstream = Some(true);
        let on = loaded(vec![(origin, l)]).eff;
        for f in SWITCH_FIELDS {
            let mut eff = on.clone();
            assert!((f.get)(&eff), "{}", f.name);
            (f.off)(&mut eff);
            assert!(!(f.get)(&eff), "{}", f.name);
        }
    }

    /// P §9.10 What is gated: a `--config`/`PIN_TOOLKIT_CONFIG` file is
    /// never gated (PD12); the same layers from a discovered file are.
    #[test]
    fn named_file_not_gated() {
        let ctx = ctx("", ORIGIN, PRIMARY);
        let mut l = loaded(vec![layer(Origin::Repo, Some(true))]);
        assert!(request(&l, &ctx, FIXED).is_some());
        // `load_project` gates no named file and no absent one.
        l.gated = BTreeSet::new();
        assert_eq!(request(&l, &ctx, FIXED), None);
    }

    /// P §9.10 Request, rev 8.1 L5: `own-path-api` is not asked about
    /// when step 1, 2 or 2b gives the path; step 3 asks the origin host;
    /// a host remote reads may not reach gives no host.
    #[test]
    fn own_path_hosts_cases() {
        let saas = ctx("", "https://gitlab.com/g/p.git", "gitlab.com");
        assert_eq!(own_path_hosts(&saas), SwitchHosts::Unused);
        let registry = format!(
            "[hosts.\"{PRIMARY}\"]\nkind = \"gitlab\"\nregistry = \"registry.example.com\"\n"
        );
        let step_2b = ctx(&registry, ORIGIN, PRIMARY);
        assert_eq!(own_path_hosts(&step_2b), SwitchHosts::Unused);
        let ask = ctx("", ORIGIN, PRIMARY);
        assert_eq!(own_path_hosts(&ask), hosts(&[PRIMARY]));
        let port = ctx("", "https://GitLab.example.com:443/group/app.git", PRIMARY);
        assert_eq!(own_path_hosts(&port), hosts(&[PRIMARY]));
        let off = format!("[hosts.\"{PRIMARY}\"]\nkind = \"gitlab\"\nremote-reads = false\n");
        let not_allowed = ctx(&off, ORIGIN, PRIMARY);
        assert_eq!(own_path_hosts(&not_allowed), hosts(&[]));
        let other = ctx("", "https://other.example/g/p.git", PRIMARY);
        assert_eq!(own_path_hosts(&other), hosts(&[]));
    }

    /// H1 (D601, D602): a loose project's own files are gated together:
    /// v₋ drops every layer in `gated`, so a `true` in any of them widens;
    /// a trusted group layer outside `gated` stays in v₋. The gated files
    /// are named outermost first, each its own group file.
    #[test]
    fn gated_group_layers() {
        let ctx = ctx("", ORIGIN, PRIMARY);
        let mut l = loaded(vec![
            layer(Origin::Global, None),
            layer(Origin::Group, Some(false)),
            layer(Origin::Group, Some(true)),
            layer(Origin::Group, None),
            layer(Origin::Env, None),
        ]);
        l.repo_file = None;
        l.group_files = [
            "../../.pin-toolkit.toml",
            "../.pin-toolkit.toml",
            ".pin-toolkit.toml",
        ]
        .map(String::from)
        .to_vec();
        l.gated = [2, 3].into();
        assert!(!v_minus(&l).own_path_api);
        assert!(request(&l, &ctx, FIXED).is_some());
        assert_eq!(
            l.gated_files(),
            ["../.pin-toolkit.toml", ".pin-toolkit.toml"]
        );
        assert_eq!(l.file_of(1), Some("../../.pin-toolkit.toml"));
        // Only the root file gated (the bug): the inner `true` is in v₋.
        l.gated = [3].into();
        assert!(v_minus(&l).own_path_api);
        assert_eq!(request(&l, &ctx, FIXED), None);
        assert_eq!(l.gated_files(), [".pin-toolkit.toml"]);
        // T39a (D609): nested entries, the trusted `true` between two own
        // layers stays in v₋; both own files are named, outermost first.
        l.gated = [1, 3].into();
        assert!(v_minus(&l).own_path_api);
        assert_eq!(request(&l, &ctx, FIXED), None);
        let both = ["../../.pin-toolkit.toml", ".pin-toolkit.toml"];
        assert_eq!(l.gated_files(), both);
    }

    /// P §9.10 What is gated: a `true` the global file already gives is
    /// not widened by the repository repeating it.
    #[test]
    fn global_true_not_gated() {
        let ctx = ctx("", ORIGIN, PRIMARY);
        let l = loaded(vec![
            layer(Origin::Global, Some(true)),
            layer(Origin::Repo, Some(true)),
        ]);
        assert_eq!(request(&l, &ctx, FIXED), None);
    }

    /// P §13.3 gating property (plan review M6): over every own-path-api
    /// assignment of (global, repo, env, cli), the request widens
    /// own-path-api iff v ∧ ¬v₋, v and v₋ by this test's own rule.
    #[test]
    fn widening_property() {
        let ctx = ctx("", ORIGIN, PRIMARY);
        let values = [None, Some(false), Some(true)];
        let origins = [Origin::Global, Origin::Repo, Origin::Env, Origin::Cli];
        let mut cases = 0;
        for g in values {
            for r in values {
                for e in values {
                    for c in values {
                        let set = [g, r, e, c];
                        let last = |skip_repo: bool| {
                            (set.iter().enumerate().rev())
                                .filter(|(i, _)| !(skip_repo && *i == 1))
                                .find_map(|(_, v)| *v)
                                .unwrap_or(false)
                        };
                        let (v, v_minus) = (last(false), last(true));
                        let layers = origins.iter().zip(set).map(|(o, x)| layer(*o, x));
                        let l = loaded(layers.collect());
                        let got = request(&l, &ctx, FIXED);
                        let want = (v && !v_minus).then(|| {
                            let req = Request {
                                reads: vec![name::OWN_PATH_API],
                                hosts: [PRIMARY.to_string()].into(),
                            };
                            (vec![&REMOTE_READ_SWITCHES[0]], req)
                        });
                        assert_eq!(got, want, "{set:?}");
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 81);
    }

    /// P §13.3 gated-layer property (M-G.T34; D523, D601, D602; T39a, T39e,
    /// D609): over every `Loaded` shape of {named file?} × {root file: none
    /// / repository / loose} × {0–3 group layers, each trusted or the
    /// project's own, in every order: nested `trusted-groups` entries
    /// interleave them, so the gated layers need not be contiguous} and
    /// every `own-path-api` setting of its layers, with `gated` the
    /// project's file layers as `load_project` sets them (none for a named
    /// file). The oracle reads the shape, not `gated`: v₋ is the last
    /// setting among the layers that are neither an own group layer nor
    /// the root file, the gated files are the own ones outermost first, a
    /// request implies a gated layer, and the request widens iff v ∧ ¬v₋.
    #[test]
    fn gated_layer_property() {
        #[derive(Clone, Copy, Debug)]
        enum Root {
            None,
            Repo,
            Loose,
        }
        let ctx = ctx("", ORIGIN, PRIMARY);
        let values = [None, Some(false), Some(true)];
        let (mut shapes, mut requests, mut gaps) = (0, 0, 0);
        for named in [false, true] {
            for root in [Root::None, Root::Repo, Root::Loose] {
                for groups in 0..=3u32 {
                    for pattern in 0..1u32 << groups {
                        // Layers outermost first, each with whether it is the
                        // project's own (its file gated unless named); bit k
                        // of `pattern`: group layer k is an own one.
                        let mut shape = vec![(Origin::Global, false)];
                        let own = |k: u32| pattern & (1 << k) != 0;
                        shape.extend((0..groups).map(|k| (Origin::Group, own(k))));
                        match root {
                            Root::None => {}
                            Root::Repo => shape.push((Origin::Repo, true)),
                            Root::Loose => shape.push((Origin::Group, true)),
                        }
                        shape.push((Origin::Env, false));
                        shape.push((Origin::Cli, false));
                        let gated_at = |i: usize| !named && shape[i].1;
                        let names: Vec<String> = (0..shape.len())
                            .filter(|&i| shape[i].0 == Origin::Group)
                            .map(|i| format!("g{i}"))
                            .collect();
                        let want_files: Vec<String> = (0..shape.len())
                            .filter(|&i| gated_at(i))
                            .map(|i| match shape[i].0 {
                                Origin::Repo => ".pin-toolkit.toml".to_string(),
                                _ => format!("g{i}"),
                            })
                            .collect();
                        let gated: BTreeSet<usize> =
                            (0..shape.len()).filter(|&i| gated_at(i)).collect();
                        let (lo, hi) = (gated.first(), gated.last());
                        if lo.zip(hi).is_some_and(|(lo, hi)| hi - lo + 1 > gated.len()) {
                            gaps += 1;
                        }
                        shapes += 1;
                        for code in 0..values.len().pow(shape.len() as u32) {
                            let set: Vec<Option<bool>> = (0..shape.len())
                                .map(|i| values[code / 3usize.pow(i as u32) % 3])
                                .collect();
                            let layers: Vec<(Origin, Layer)> = shape
                                .iter()
                                .zip(&set)
                                .map(|((o, _), v)| layer(*o, *v))
                                .collect();
                            let mut l = loaded(layers);
                            l.repo_file = (!named && matches!(root, Root::Repo))
                                .then(|| ".pin-toolkit.toml".into());
                            l.group_files = names.clone();
                            l.gated = gated.clone();
                            l.eff = Effective::fold_at(
                                &(l.layers.iter().map(|(_, x)| x.clone()).collect::<Vec<_>>()),
                                &l.gated,
                            );
                            let ctxt = format!("{named} {root:?} {groups} {pattern:b} {set:?}");
                            assert_eq!(l.gated_files(), want_files, "{ctxt}");
                            let last_of = |skip: &dyn Fn(usize) -> bool| {
                                (set.iter().enumerate().rev())
                                    .filter(|(i, _)| !skip(*i))
                                    .find_map(|(_, v)| *v)
                                    .unwrap_or(false)
                            };
                            let v = last_of(&|_| false);
                            let v_minus_want = last_of(&gated_at);
                            assert_eq!(v_minus(&l).own_path_api, v_minus_want, "{ctxt}");
                            let any_gated = (0..shape.len()).any(gated_at);
                            let got = request(&l, &ctx, FIXED);
                            if got.is_some() {
                                assert!(any_gated, "{ctxt}: request without gated");
                                requests += 1;
                            }
                            let want = (any_gated && v && !v_minus_want).then(|| {
                                let req = Request {
                                    reads: vec![name::OWN_PATH_API],
                                    hosts: [PRIMARY.to_string()].into(),
                                };
                                (vec![&REMOTE_READ_SWITCHES[0]], req)
                            });
                            assert_eq!(got, want, "{ctxt}");
                        }
                    }
                }
            }
        }
        assert_eq!(shapes, 2 * 3 * 15);
        assert!(requests > 0 && gaps > 0, "{requests} {gaps}");
    }

    /// V1e1a.T7c (N4, main spec §14.1): over generated settings of the
    /// switch table, a switch whose gate derives `Ask` names at least one
    /// host (a `None` host key counts as gated, so it is never dropped).
    #[test]
    fn derive_ask_implies_gated_host() {
        use pin_core::policy::{OwnPath, RemoteReads, derive_own_path};
        let urls = [
            "https://gitlab.example.com/g/a.git",
            "https://gitlab.example.com:8443/g/a.git",
            "https://GitLab.Example.com:443/g/a.git",
            "https://Other.Example:9443/g/a.git",
            "https://other.example/g/a.git",
            "https://gitlab.com/g/a.git",
            "git@gitlab.example.com:g/a.git",
        ];
        let primaries = [PRIMARY, "bad_host.example", "gitlab.example.com:8443"];
        let texts = [
            String::new(),
            format!("[hosts.\"{PRIMARY}\"]\nkind = \"gitlab\"\nremote-reads = false\n"),
            format!(
                "[hosts.\"{PRIMARY}\"]\nkind = \"gitlab\"\nregistry = \"registry.example.com\"\n"
            ),
            format!("[hosts.\"{PRIMARY}\"]\nkind = \"gitlab\"\nremote-reads = true\n"),
        ];
        let mut asked = 0;
        for url in urls {
            for primary in primaries {
                for text in &texts {
                    let c = ctx(text, url, primary);
                    // own-path-api: derives Ask (its own switch on), names the origin host.
                    let on = OwnPathInputs {
                        own_path_api: true,
                        ..c.own.clone()
                    };
                    if matches!(derive_own_path(&on), OwnPath::Ask { .. }) {
                        asked += 1;
                        let SwitchHosts::Hosts(hs) = own_path_hosts(&c) else {
                            panic!("{url} {primary}: Ask but unused");
                        };
                        assert!(!hs.is_empty(), "{url} {primary} {text:?}: Ask, no host");
                    }
                    // api-includes: derives Ask when the primary resolves and
                    // remote reads may reach it; names the resolve set's hosts.
                    let key = host_key(primary);
                    let mut c2 = c.clone();
                    c2.gitlab = GitlabHosts {
                        resolve: key.iter().cloned().collect(),
                        allowed: RemoteReads {
                            hosts: key.iter().map(|k| (k.clone(), None)).collect(),
                        },
                        sources: BTreeSet::new(),
                        trusted_sources: BTreeSet::new(),
                    };
                    if key.is_some() {
                        asked += 1;
                        let SwitchHosts::Hosts(hs) = api_includes_hosts(&c2) else {
                            panic!("api-includes is never unused");
                        };
                        assert!(!hs.is_empty(), "{primary}: api-includes Ask, no host");
                    }
                }
            }
        }
        assert!(asked > 0, "the property is not vacuous");
    }
}

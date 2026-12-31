//! The follow phase (V §5.4, D450, D506; §F.5): before the model, the
//! external includes the plugin wants are admitted, read and added to the
//! pass's files as [`Followed`] files.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use tokio::sync::Semaphore;

use crate::files::Followed;
use crate::follow::{
    Admitted, External, LIMIT, LocalCopy, MAX_WANTS_PER_FILE, MOVED, NO_LOCAL_COPY, NotRead,
    PROJECT_MOVED, Pass, Routed, S40_TAIL, Scope, SourceEntry, Upstream, Via, Want, admit_as,
    entry_failed, limit_summary, limit_summary_cut, not_used, read_local, relocal, route,
    same_copy, same_source, upstream, upstream_failed, upstream_refused,
};
use crate::git::read_at::Located;
use crate::origin::FileId;
use crate::plugin::{Plugin, ProjectEnv, ProjectFiles, join_all};
use crate::report::VarNote;
use crate::run::Ctx;
use crate::run::remote::{file_key, unbound_refusal};
#[cfg(feature = "yaml")]
use crate::yaml::{self, MAX_PATH_BYTES, PATHS_TOO_LARGE};

/// Files API requests per pass (VD45, D504); rounds and `externals` parses
/// stay within `1 + MAX_REQUESTS` (D506).
const MAX_REQUESTS: usize = 150;

// Those a followed file's includes can be read with, and one (D546).
const _: () = assert!(MAX_WANTS_PER_FILE == MAX_REQUESTS + 1);

/// How each followed file was read (D477), and the local copy it was read
/// from, with the `sources` entry that names it, if one does (D652).
type Vias = BTreeMap<FileId, (Via, Option<(LocalCopy, Option<SourceEntry>)>)>;

/// The pass's files plus every followed file the rounds read: round 0
/// walks the run files, each later round only the files the previous one
/// inserted (D506); a want's alternatives are tried in order (D459). Wants
/// are decided and given request slots serially in `(pos, label)` order
/// and read concurrently, so completion order changes nothing (D504). A
/// want is decided once per scope (D575): the same address written in a
/// run file and in a followed file is routed twice, as a repository
/// `sources` entry applies to the first only (row 73); one request and one
/// charge per address read stay (D478, D572).
pub(super) async fn phase<'a, P: Plugin>(
    p: &P,
    ctx: &Ctx,
    env: &ProjectEnv,
    files: &'a dyn ProjectFiles,
    sem: &Semaphore,
) -> Followed<'a> {
    let mut f = Followed::new(files);
    let (mut decided, mut fresh) = (BTreeSet::new(), None::<Vec<_>>);
    // The reads given a request slot, the includes not read at the limit
    // (a count, D546), whether a request found no slot, and the parses.
    let (mut keys, mut limited, mut full, mut parses) =
        (BTreeSet::new(), Limited::default(), false, 0);
    // D567: what the project's path budget leaves, taken by the run files
    // first (once a followed text is checked), then by each followed file in
    // want order.
    let mut paths = None;
    // How each followed file was read, and the `external_ok` outcome per
    // address read and text (D478, D572).
    let (mut via, mut charged) = (Vias::new(), BTreeMap::new());
    if !env.follow {
        return f;
    }
    // Bounds checked in release code (D506).
    for _round in 0..=MAX_REQUESTS {
        parses += fresh.as_ref().map_or(1, Vec::len);
        if parses > 1 + MAX_REQUESTS {
            break;
        }
        let scope = fresh.as_deref().map_or(Scope::Run, Scope::Followed);
        let mut wants = p.externals(&f, env, scope);
        wants.sort_by(|a, b| (a.pos, &a.label).cmp(&(b.pos, &b.label)));
        let (mut open, mut dropped, mut per_file) =
            (Vec::new(), Limited::default(), HashMap::new());
        let mut over = Vec::new();
        for w in wants {
            let n = per_file.entry(w.pos.0).or_insert(0usize);
            *n += 1;
            if w.in_followed_file && *n > MAX_WANTS_PER_FILE {
                dropped.cut = true;
                over.push((w.label, w.alternatives, w.in_followed_file));
                continue;
            }
            let key = (w.label.clone(), w.alternatives.clone(), w.in_followed_file);
            #[cfg(test)]
            super::steps::tick();
            if decided.insert(key) && !w.alternatives.is_empty() {
                open.push(w);
            }
        }
        // A followed file's wants past the cap: counted once each, unless
        // decided; it can have more (D701).
        for key in over.into_iter().filter(|k| !decided.contains(k)) {
            dropped.note(&key.0);
        }
        if full {
            // The last round's files, walked once more: every want counted,
            // unless its route reads an address already read (D577): that
            // read is shared, as below the limit (D478; its own route per
            // scope, D575); it takes no slot.
            let read = |w: &Want| {
                let (read, _) = next_read(env, ctx, &f, &via, w, &mut Stand::default());
                read.is_ok_and(|(a, _)| keys.contains(&file_key(&a)))
            };
            let (shared, rest): (Vec<_>, Vec<_>) = open.into_iter().partition(read);
            for w in &rest {
                at_limit(&mut f, &mut limited, w, 0);
            }
            open = shared;
        }
        let mut next = Vec::new();
        let mut open: Vec<_> = open.into_iter().map(|w| (w, Stand::default())).collect();
        while !open.is_empty() {
            let mut batch = Vec::new();
            for (w, mut at) in std::mem::take(&mut open) {
                let (read, mut r) = next_read(env, ctx, &f, &via, &w, &mut at);
                // Once per text, what was passed over.
                for (class, text) in &r.warns {
                    ctx.warn_local_once(*class, text);
                }
                for n in &r.notes {
                    ctx.note_follow_text_once(n);
                }
                match read {
                    // Only a read takes a slot (D504), one set for all routes
                    // (D478, D653).
                    Ok((a, v)) if keys.len() < MAX_REQUESTS || keys.contains(&file_key(&a)) => {
                        let Some(read) = first_read(env, &a, v, r.local.take()) else {
                            // Not reached: `route` gives a `Via::Local` read
                            // its copy.
                            let why = NotRead::Unreadable(NO_LOCAL_COPY.into());
                            not_read(ctx, &mut f, &w, &w.alternatives[at.stage], why);
                            continue;
                        };
                        keys.insert(file_key(&a));
                        batch.push((w, at, a, v, r.used, read))
                    }
                    Ok(_) => {
                        full = true;
                        at_limit(&mut f, &mut limited, &w, at.stage)
                    }
                    Err(why) => not_read(ctx, &mut f, &w, &w.alternatives[at.stage], why),
                }
            }
            let reads = batch.iter().map(|(.., read)| {
                let first = match read {
                    // Before any request is under way: it blocks.
                    Read::Copy { copy: (c, l), .. } => Ok(ctx.local_file(c, l)),
                    Read::Request { a, .. } => Err(a),
                };
                async move {
                    match first {
                        Ok(text) => text,
                        Err(a) => {
                            let _permit = sem.acquire().await.expect("semaphore is never closed");
                            ctx.gitlab_file(a).await
                        }
                    }
                }
            });
            let reads = join_all(reads.collect()).await;
            for ((w, mut at, a, v, used, read), text) in batch.into_iter().zip(reads) {
                let e = &w.alternatives[at.stage];
                // `copy`: the copy that has the file, for its own includes
                // (D652, D678); `from_copy`: `text` is the copy's.
                let (text, copy, from_copy) = match (read, text) {
                    (Read::Copy { copy, refused }, text) => {
                        // Not for a nested include, as the read note below;
                        // and only a copy that gave a text was read (D676).
                        if let (false, Ok(_), Some(why)) = (w.in_followed_file, &text, refused) {
                            ctx.note_follow_text_once(&upstream_refused(&a, &copy.1, &why));
                        }
                        (text, Some(copy), true)
                    }
                    // Every request of the round has ended: reading the copy
                    // blocks (D676).
                    (Read::Request { copy: Some(c), .. }, Err(why)) => {
                        (fall_back(ctx, &a, &c, &why), Some(c), true)
                    }
                    (Read::Request { copy, .. }, text) => (text, copy, false),
                };
                let from = copy.as_ref().filter(|_| from_copy);
                // Not a nested one: its label is text of a followed file that
                // no request carried (VD62, as D563).
                if let (false, Ok(_), Some((c, l))) = (w.in_followed_file, &text, from) {
                    ctx.note_follow_once(&w.label, &read_local(c, used.as_ref(), l));
                }
                match text {
                    // D572: read under another label in this scope
                    // (D575): walked once.
                    Ok(_) if f.external(e, w.in_followed_file).is_some() => {}
                    // D476: the written key, read as the address read.
                    Ok(t) => {
                        let read_as = match v {
                            // D652: a copy's origin is the file host.
                            Via::Url | Via::Local => a.external(),
                            Via::Api => e.clone(),
                        };
                        let text = match f.read_as(&read_as) {
                            // D478: the file of an earlier key, as it was read.
                            Some(first) => first.text.clone(),
                            // D572: else one check and one charge, its outcome
                            // holding for every later key, per text of an
                            // address: the API's, and each a copy has there.
                            None => {
                                let blob = from.map(|(_, l)| l.blob.clone());
                                let checked =
                                    charged.entry((file_key(&a), blob)).or_insert_with(|| {
                                        let left =
                                            paths.get_or_insert_with(|| run_paths_left(files));
                                        p.external_ok(&t, left)
                                    });
                                let unusable = |why| format!("could not be read ({why})");
                                checked.clone().map(|()| t).map_err(unusable)
                            }
                        };
                        if let Err(why) = &text {
                            ctx.warn_follow_once(&w.label, why);
                        }
                        let (before, walk) = (f.count(), text.is_ok());
                        let id =
                            f.insert_as(e.clone(), w.in_followed_file, read_as, &w.label, text);
                        // A file shared with an earlier key is walked once.
                        if f.count() > before {
                            via.insert(id, (v, copy.map(|(c, _)| (c, used))));
                            if walk {
                                next.push(id);
                            }
                        }
                    }
                    // D459: a 404 tries the next alternative, nothing else does.
                    Err(NotRead::Unreadable(t))
                        if t.starts_with("HTTP 404") && at.stage + 1 < w.alternatives.len() =>
                    {
                        let why = Err(format!("could not be read ({t})"));
                        f.insert(e.clone(), w.in_followed_file, &w.label, why);
                        at.stage += 1;
                        at.from = at.stage;
                        open.push((w, at));
                    }
                    // D474 rev. 2 (row 91, PD71), D651: a 3xx through an entry
                    // passes it over; the include goes to the next source,
                    // the copies, then the API (a slot of its own). No
                    // redirect is followed.
                    Err(NotRead::Note(t)) if t == MOVED && used.is_some() => {
                        if let Some(en) = &used {
                            ctx.note_follow_text_once(&not_used(en, PROJECT_MOVED));
                        }
                        (at.stage, at.moved) = (at.from, true);
                        open.push((w, at));
                    }
                    // D578 (VD74): through an entry, a transport error
                    // names the entry and its class, never the request URL.
                    Err(NotRead::Transport { class, .. }) if used.is_some() => {
                        if let Some(en) = &used {
                            let why = NotRead::Unreadable(entry_failed(en, &class));
                            not_read(ctx, &mut f, &w, e, why);
                        }
                    }
                    Err(NotRead::Note(t)) => {
                        let why = NotRead::Note(relocal(t, at.local()));
                        not_read(ctx, &mut f, &w, e, why);
                    }
                    Err(why) => not_read(ctx, &mut f, &w, e, why),
                }
            }
        }
        limited.absorb(dropped);
        if next.is_empty() {
            break;
        }
        fresh = Some(next);
    }
    if let Some(first) = &limited.first {
        f.set_limit_reached();
        let summary = if limited.cut {
            limit_summary_cut
        } else {
            limit_summary
        };
        ctx.warn_follow(summary(limited.count, first));
    }
    ctx.flush_follow_overflow();
    f
}

/// A copy, and the file found in it.
type Found = (LocalCopy, Located);

/// Where the text of a read that got a slot comes from (D687).
enum Read {
    /// GitLab, for an address that passed the host test. `copy`: the copy
    /// that has the file too, for a read that `check-upstream` sends (VD58).
    Request { a: Admitted, copy: Option<Found> },
    /// The copy. `refused`: why GitLab is not asked, though the ref can move
    /// (D672).
    Copy {
        copy: Found,
        refused: Option<String>,
    },
}

/// The read of the address `a` that the route `via` decided on. `local`: its
/// copy, for a [`Via::Local`] read, whose `a` passed no host test: it is sent
/// only if [`upstream`] admits it, and `None`, no read, without its copy.
fn first_read(env: &ProjectEnv, a: &Admitted, via: Via, local: Option<Found>) -> Option<Read> {
    let Some(copy) = local else {
        return (via != Via::Local).then(|| Read::Request {
            a: a.clone(),
            copy: None,
        });
    };
    let refused = match upstream(env, a, &copy.1) {
        Upstream::Local => None,
        Upstream::Ask(a) => {
            let copy = Some(copy);
            return Some(Read::Request { a, copy });
        }
        Upstream::Refused(why) => Some(why),
    };
    Some(Read::Copy { copy, refused })
}

/// The text of the copy that has the file `a`, which GitLab did not give, and
/// the line that says so (VD58, D674): a note where every run would warn of
/// every private project, and after a redirect (VD76).
fn fall_back(ctx: &Ctx, a: &Admitted, (c, l): &Found, why: &NotRead) -> Result<Arc<str>, NotRead> {
    let text = ctx.local_file(c, l)?;
    let (msg, warn) = match why {
        NotRead::Unreadable(t) => (t.as_str(), !unbound_refusal(t)),
        // Never the request's URL (D578).
        NotRead::Transport { class, .. } => (class.as_str(), true),
        // The only note of a read is `MOVED`.
        NotRead::Note(_) | NotRead::NotFollowed => (PROJECT_MOVED, false),
    };
    let line = upstream_failed(a, l, msg);
    if warn {
        ctx.warn_follow_text_once(&line);
    } else {
        ctx.note_follow_text_once(&line);
    }
    Ok(text)
}

/// Where the route of a want stands (D660).
#[derive(Default)]
struct Stand {
    /// The alternative asked for.
    stage: usize,
    /// The first alternative that no 404 answered (D459).
    from: usize,
    /// The `sources` entry is passed over, after a 3xx (D474).
    moved: bool,
    /// No local source has any alternative: the API's turn.
    api: bool,
    /// The first miss of the local sources (D654).
    miss: Option<String>,
}

impl Stand {
    /// The `<local>` of a reason.
    fn local(&self) -> &str {
        self.miss.as_deref().unwrap_or(NO_LOCAL_COPY)
    }
}

/// What `w` reads next, or why nothing, with what its route passed over on
/// the way: every alternative is looked for in the local sources before the
/// API is asked for the first (D660). `at` moves on to the one decided.
fn next_read(
    env: &ProjectEnv,
    ctx: &Ctx,
    f: &Followed<'_>,
    via: &Vias,
    w: &Want,
    at: &mut Stand,
) -> (Result<(Admitted, Via), NotRead>, Routed) {
    let (mut warns, mut notes) = (Vec::new(), Vec::new());
    loop {
        let mut r = routed(env, ctx, f, via, w, at);
        warns.append(&mut r.warns);
        notes.extend(r.note.take());
        notes.append(&mut r.notes);
        at.miss = at.miss.take().or(r.first_miss.take());
        if let Some(read) = r.read.take() {
            return (read, Routed { warns, notes, ..r });
        }
        // Not after the API pass, which always decides.
        if at.stage + 1 < w.alternatives.len() {
            at.stage += 1;
        } else {
            (at.stage, at.api) = (at.from, true);
        }
    }
}

/// One pass of [`route`] for the alternative `at` stands at (D473). A want
/// that names its file's own (host, project, ref) is read as the file was
/// (V §6.1): through its URL without a lookup (D477), or from its local copy,
/// if that has it (D652).
fn routed(
    env: &ProjectEnv,
    ctx: &Ctx,
    f: &Followed<'_>,
    via: &Vias,
    w: &Want,
    at: &Stand,
) -> Routed {
    let e = &w.alternatives[at.stage];
    if w.in_followed_file
        && let Some((v, copy)) = via.get(&w.pos.0)
        && let Some(o) = f.file(w.pos.0).and_then(|o| o.external.as_ref())
        && same_source(o, e)
    {
        let same = match (v, copy) {
            (Via::Url, _) => Some(Routed {
                read: Some(admit_as(env, e, Via::Url).map(|a| (a, Via::Url))),
                ..Routed::default()
            }),
            // The API's turn comes after the copy was looked into.
            (Via::Local, Some((c, used))) if !at.api => same_copy(ctx, c, used.as_ref(), e),
            _ => None,
        };
        if let Some(r) = same {
            return r;
        }
    }
    let pass = match (at.api, at.moved) {
        (true, _) => Pass::Api { local: at.local() },
        (false, true) => Pass::Moved,
        (false, false) => Pass::Local,
    };
    route(env, ctx, e, w.in_followed_file, pass)
}

/// D567: what [`MAX_PATH_BYTES`] leaves the followed files after the run
/// files' paths, in run order: a run file that does not parse pays the walks
/// its tab retries built (D574); run files past the budget together leave
/// nothing.
#[cfg(feature = "yaml")]
fn run_paths_left(files: &dyn ProjectFiles) -> usize {
    let mut left = MAX_PATH_BYTES;
    for text in files
        .run_files()
        .iter()
        .filter_map(|f| f.text.as_deref().ok())
    {
        if let Err(e) = yaml::tree_within(text, &mut left)
            && e.msg == PATHS_TOO_LARGE
        {
            return 0;
        }
    }
    left
}

/// D567: without the YAML parser no run file is counted; the plugins'
/// own budgets (`Plugin::external_ok`) bound the followed files.
#[cfg(not(feature = "yaml"))]
fn run_paths_left(_: &dyn ProjectFiles) -> usize {
    usize::MAX
}

/// The includes not read at the limit (D504, D546): a count and the first
/// label (the summary warning names it), nothing per include.
#[derive(Default)]
struct Limited {
    count: usize,
    first: Option<String>,
    /// A followed file can have more than were counted (D701).
    cut: bool,
}

impl Limited {
    fn note(&mut self, label: &str) {
        self.count += 1;
        self.first.get_or_insert_with(|| label.to_string());
    }

    /// Adds `later`'s count; its first label only if this has none.
    fn absorb(&mut self, later: Limited) {
        self.count += later.count;
        self.cut |= later.cut;
        if self.first.is_none() {
            self.first = later.first;
        }
    }
}

/// Counts alternative `stage` of `w` as not read at the include limit
/// (D504). Only a later alternative is recorded (D546): the earlier one's
/// record would otherwise give the plugin its tail; an include with no
/// record reads `could not be read (LIMIT)` (D513).
fn at_limit(f: &mut Followed<'_>, limited: &mut Limited, w: &Want, stage: usize) {
    if let Some(e) = w.alternatives.get(stage) {
        if stage > 0 {
            let why = Err(format!("could not be read ({LIMIT})"));
            f.insert(e.clone(), w.in_followed_file, &w.label, why);
        }
        limited.note(&w.label);
    }
}

/// Records why `e` (an alternative of `w`) is not read; a `follow`
/// warning unless it is a note (D447).
fn not_read(ctx: &Ctx, f: &mut Followed<'_>, w: &Want, e: &External, why: NotRead) {
    let label = w.label.as_str();
    let (text, warn) = match why {
        NotRead::NotFollowed => return ctx.warn_follow_once(label, S40_TAIL),
        NotRead::Note(t) => (format!("{NOTE_PREFIX}{t})"), false),
        NotRead::Unreadable(t) | NotRead::Transport { text: t, .. } => {
            (format!("could not be read ({t})"), true)
        }
    };
    if warn {
        ctx.warn_follow_once(label, &text);
    }
    f.insert(e.clone(), w.in_followed_file, label, Err(text));
}

/// The text of a [`NotRead::Note`] record (`not_read`).
const NOTE_PREFIX: &str = "is not read (";

/// D563 (S44, S63): one `verbose` note per include of a run file that the
/// phase did not read for a note reason (`is not read (…)`, no warning),
/// unless a variable note (VD68) already carries `include <label> <text>`
/// (D447: no duplicate). Nested includes are left out: their labels are
/// text of a followed file that no request carried (VD62), and their
/// records are their own even under a run file's label (D575). The
/// run-file wants are walked again only when a record is left.
pub(super) fn unread_notes<P: Plugin>(
    p: &P,
    ctx: &Ctx,
    env: &ProjectEnv,
    f: &Followed<'_>,
    notes: &[VarNote],
) {
    let left: Vec<(FileId, &str, &str)> = (0..f.count() as u32)
        .filter_map(|k| f.file(FileId(FileId::EXTERNAL_BASE + k)))
        .filter_map(|r| match &r.text {
            Err(t) if t.starts_with(NOTE_PREFIX) => Some((r.id, r.display.as_str(), t.as_str())),
            _ => None,
        })
        .filter(|(_, l, t)| {
            let carried = format!("include {l} {t}");
            !notes.iter().any(|n| n.reason.contains(&carried))
        })
        .collect();
    if left.is_empty() {
        return;
    }
    let run: BTreeSet<FileId> = (p.externals(f, env, Scope::Run).iter())
        .flat_map(|w| &w.alternatives)
        .filter_map(|e| f.external(e, false).map(|r| r.id))
        .collect();
    for (_, label, text) in left.into_iter().filter(|(id, _, _)| run.contains(id)) {
        ctx.note_follow_once(label, text);
    }
}

#[cfg(all(test, feature = "gitlab", feature = "test-support"))]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use wiremock::matchers::{any, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::diag::{Diagnostics, WarnClass};
    use crate::files::MemFiles;
    use crate::follow::{
        External, Refusal, S40_TAIL, Want, limit_summary, limit_summary_cut, overflow_summary,
    };
    use crate::origin::FileId;
    use crate::run::pass::fake::FakeModel;
    use crate::run::pass::steps;
    use crate::run::{ResolverEnv, UpdatePolicy};

    const HOST: &str = "gitlab.example.com";
    const CONFIG: &str = "/xdg/pin-toolkit/config.toml";

    fn ext(file: &str) -> External {
        External::Project {
            host: HOST.into(),
            project: "a/b".into(),
            git_ref: None,
            file: file.into(),
        }
    }

    fn label(file: &str) -> String {
        format!("project:a/b:{file}")
    }

    /// A run-file want of `files` as alternatives, at offset `n`.
    fn want_of(label: &str, alternatives: Vec<External>, n: usize) -> Want {
        Want {
            label: label.into(),
            alternatives,
            in_followed_file: false,
            pos: (FileId(0), n),
        }
    }

    fn want(file: &str, n: usize) -> Want {
        want_of(&label(file), vec![ext(file)], n)
    }

    /// Switch on; `HOST` primary, allowed for any path.
    fn env() -> ProjectEnv {
        let mut env = ProjectEnv {
            gitlab_primary: HOST.into(),
            api_includes: true,
            ..ProjectEnv::default()
        };
        env.remote_reads.hosts.insert(HOST.into(), None);
        env
    }

    /// The Files API of `HOST`: `(file, status, body)` per file; any other
    /// file answers 404.
    async fn stub(files: &[(&str, u16, &str)]) -> MockServer {
        let server = MockServer::start().await;
        for (file, status, body) in files {
            let at = format!("/projects/a%2Fb/repository/files/{file}/raw");
            let resp = ResponseTemplate::new(*status).set_body_string(*body);
            Mock::given(path(at))
                .respond_with(resp)
                .mount(&server)
                .await;
        }
        server
    }

    fn ctx(server: &MockServer, diag: &Arc<Diagnostics>) -> Ctx {
        let mut env = ResolverEnv::default();
        env.gitlab.primary = HOST.into();
        env.gitlab.global_config = Some(CONFIG.into());
        env.base_urls.gitlab.insert(HOST.into(), server.uri());
        Ctx::new(UpdatePolicy::for_tests(), 0, env).with_diagnostics(Arc::clone(diag))
    }

    /// The files requested from `server`, in arrival order.
    async fn requested(server: &MockServer) -> Vec<String> {
        let reqs = server.received_requests().await.expect("recorded");
        let file = |p: &str| p.split('/').nth_back(1).unwrap_or_default().to_string();
        reqs.iter().map(|r| file(r.url.path())).collect()
    }

    /// The `follow` warnings.
    fn warnings(diag: &Diagnostics) -> Vec<String> {
        let all = diag.take().into_iter();
        let follow = all.filter(|d| d.class == WarnClass::Follow);
        follow.map(|d| d.message).collect()
    }

    /// The record of `e` written in a run file: the text, or why it is not
    /// read.
    fn rec(f: &Followed<'_>, e: &External) -> Option<Result<String, String>> {
        rec_in(f, e, false)
    }

    /// The record of `e` written in a followed file (D575).
    fn nested_rec(f: &Followed<'_>, e: &External) -> Option<Result<String, String>> {
        rec_in(f, e, true)
    }

    fn rec_in(f: &Followed<'_>, e: &External, nested: bool) -> Option<Result<String, String>> {
        let file = f.external(e, nested)?;
        Some(
            file.text
                .as_ref()
                .map(|t| t.to_string())
                .map_err(Clone::clone),
        )
    }

    /// The phase of `fake` over one run file.
    async fn run<'a>(
        fake: &FakeModel,
        ctx: &Ctx,
        env: &ProjectEnv,
        files: &'a MemFiles,
    ) -> Followed<'a> {
        phase(fake, ctx, env, files, &Semaphore::new(4)).await
    }

    fn files() -> MemFiles {
        MemFiles::new().run(".gitlab-ci.yml", "include: x\n")
    }

    #[tokio::test]
    async fn phase_follow_off_asks_nothing() {
        let (server, diag) = (stub(&[("x.yml", 200, "a: 1\n")]).await, Arc::default());
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let env = ProjectEnv {
            follow: false,
            ..env()
        };
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(f.count(), 0);
        assert!(
            fake.scopes.lock().unwrap().is_empty(),
            "externals not asked"
        );
        assert!(requested(&server).await.is_empty());
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_rounds_until_no_new_want() {
        let server = stub(&[
            ("x.yml", 200, "include: y.yml\n"),
            ("y.yml", 200, "include: z.yml\n"),
            ("z.yml", 200, "a: 1\n"),
        ])
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await, ["x.yml", "y.yml", "z.yml"]);
        assert_eq!(nested_rec(&f, &ext("z.yml")), Some(Ok("a: 1\n".into())));
        let id = |n| FileId(FileId::EXTERNAL_BASE + n);
        let scopes = fake.scopes.lock().unwrap().clone();
        let want = [
            None,
            Some(vec![id(0)]),
            Some(vec![id(1)]),
            Some(vec![id(2)]),
        ];
        assert_eq!(scopes, want);
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_followed_scope_only_fresh_ids() {
        let server = stub(&[
            ("x.yml", 200, "include: z.yml\n"),
            ("y.yml", 200, "include: z.yml\ninclude: x.yml\n"),
            ("z.yml", 200, "include: x.yml\n"),
        ])
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 9)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(f.count(), 3);
        let mut got = requested(&server).await;
        got.sort();
        assert_eq!(got, ["x.yml", "y.yml", "z.yml"]);
        let id = |n| FileId(FileId::EXTERNAL_BASE + n);
        let scopes = fake.scopes.lock().unwrap().clone();
        let want = [None, Some(vec![id(0), id(1)]), Some(vec![id(2)])];
        assert_eq!(scopes, want, "a followed file is walked once");
    }

    #[tokio::test]
    async fn phase_second_alternative_on_404() {
        let server = stub(&[("y.yml", 200, "a: 1\n")]).await;
        let diag = Arc::default();
        let w = want_of("local:x", vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = format!("could not be read (HTTP 404; bind it in {CONFIG})");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why)));
        assert_eq!(rec(&f, &ext("y.yml")), Some(Ok("a: 1\n".into())));
        assert_eq!(requested(&server).await, ["x.yml", "y.yml"]);
        assert!(warnings(&diag).is_empty(), "the include was read");
    }

    #[tokio::test]
    async fn phase_no_fallback_on_403() {
        let server = stub(&[("x.yml", 403, ""), ("y.yml", 200, "a: 1\n")]).await;
        let diag = Arc::default();
        let w = want_of("local:x", vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = format!("could not be read (HTTP 403; bind it in {CONFIG})");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.clone())));
        assert_eq!(rec(&f, &ext("y.yml")), None);
        assert_eq!(requested(&server).await, ["x.yml"]);
        assert_eq!(warnings(&diag), [format!("include local:x {why}")]);
    }

    #[tokio::test]
    async fn phase_warns_once_per_label_message() {
        let server = stub(&[("x.yml", 500, ""), ("y.yml", 500, "")]).await;
        let diag = Arc::default();
        let main = External::Project {
            host: HOST.into(),
            project: "a/b".into(),
            git_ref: Some("main".into()),
            file: "x.yml".into(),
        };
        let fake = FakeModel::new(vec![]).wants(vec![
            want_of("project:a/b:x.yml", vec![ext("x.yml")], 0),
            want_of("project:a/b:x.yml", vec![main], 5),
            want("y.yml", 9),
        ]);
        let (ctx, files) = (ctx(&server, &diag), files());
        run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 3);
        assert_eq!(
            warnings(&diag),
            [
                "include project:a/b:x.yml could not be read (HTTP 500)",
                "include project:a/b:y.yml could not be read (HTTP 500)",
            ]
        );
    }

    /// D698: every printed line cuts a label ([`TEXT_MAX`]); two that differ
    /// only past the cut are two includes.
    #[tokio::test]
    async fn follow_labels_clipped_every_line() {
        use crate::share::{TEXT_MAX, clip};
        let long = |n: usize| format!("{}{n}", "l".repeat(2000));
        let cut = clip(&long(0), TEXT_MAX);
        let server = stub(&[("x.yml", 500, ""), ("y.yml", 500, "")]).await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![
            want_of(&long(0), vec![ext("x.yml")], 0),
            want_of(&long(0), vec![ext("x.yml")], 3),
            want_of(&long(1), vec![ext("y.yml")], 5),
        ]);
        let (ctx, files) = (ctx(&server, &diag), files());
        run(&fake, &ctx, &env(), &files).await;
        let failed = format!("include {cut} could not be read (HTTP 500)");
        assert_eq!(warnings(&diag), [failed.clone(), failed]);
        ctx.note_follow_once(&long(0), "is read");
        ctx.note_follow_once(&long(0), "is read");
        ctx.note_follow_once(&long(1), "is read");
        let (notes, _) = notes_warnings(&diag);
        assert_eq!(notes, vec![format!("include {cut} is read"); 2]);
        assert_eq!(limit_summary(3, &long(0)), limit_summary(3, &cut));
        assert!(limit_summary(3, &long(0)).ends_with(&cut));
    }

    #[tokio::test]
    async fn phase_notes_not_warned() {
        let server = stub(&[("x.yml", 301, "")]).await;
        let diag = Arc::default();
        let bad = External::Project {
            host: HOST.into(),
            project: "a/../b".into(),
            git_ref: None,
            file: "y.yml".into(),
        };
        let fake = FakeModel::new(vec![]).wants(vec![
            want("x.yml", 0),
            want_of("project:a/../b:y.yml", vec![bad.clone()], 5),
        ]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let moved = "is not read (no local copy; project moved)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(moved)));
        let invalid = "is not read (no local copy; invalid project path)".to_string();
        assert_eq!(rec(&f, &bad), Some(Err(invalid)));
        let off = ProjectEnv {
            api_includes: false,
            ..env()
        };
        let f = run(&fake, &ctx, &off, &files).await;
        let note = "is not read (no local copy; api-includes = false)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(note)));
        assert_eq!(requested(&server).await, ["x.yml"]);
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_not_followed_warns_s40_text() {
        let server = stub(&[]).await;
        let diag = Arc::default();
        let refused = External::Refused(Refusal::NotFollowed);
        let w = want_of("remote:https://h.example/x.yml", vec![refused.clone()], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        for env in [
            env(),
            ProjectEnv {
                api_includes: false,
                ..env()
            },
        ] {
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(f.count(), 0, "nothing recorded");
        }
        let text = format!("include remote:https://h.example/x.yml {S40_TAIL}");
        assert_eq!(
            text,
            "include remote:https://h.example/x.yml is not followed in this version; variable uses of this pipeline are skipped"
        );
        assert_eq!(warnings(&diag), [text]);
        assert!(requested(&server).await.is_empty());
    }

    #[tokio::test]
    async fn phase_external_ok_err_unreadable() {
        let server = stub(&[("x.yml", 200, "include: y.yml\n!bad\n")]).await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = "could not be read (fake: the file does not parse)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.clone())));
        assert_eq!(
            requested(&server).await,
            ["x.yml"],
            "its includes are not walked"
        );
        assert_eq!(
            warnings(&diag),
            [format!("include project:a/b:x.yml {why}")]
        );
        let unknown = External::Project {
            host: "evil.example".into(),
            project: "a/b".into(),
            git_ref: None,
            file: "x.yml".into(),
        };
        let fake =
            FakeModel::new(vec![]).wants(vec![want_of("project:evil", vec![unknown.clone()], 0)]);
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = "could not be read (host not enabled: evil.example)".to_string();
        assert_eq!(rec(&f, &unknown), Some(Err(why.clone())));
        assert_eq!(warnings(&diag), [format!("include project:evil {why}")]);
    }

    const LIMITED: &str = "could not be read (include limit 150 reached)";

    /// The Files API of `HOST` answering file `f` with `answer(f)`.
    async fn serve<F>(answer: F) -> MockServer
    where
        F: Fn(&str) -> ResponseTemplate + Send + Sync + 'static,
    {
        let server = MockServer::start().await;
        let respond = move |r: &wiremock::Request| {
            answer(r.url.path().split('/').nth_back(1).unwrap_or_default())
        };
        Mock::given(any())
            .respond_with(respond)
            .mount(&server)
            .await;
        server
    }

    fn ok(body: impl Into<String>) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_string(body.into())
    }

    /// `n` run-file wants `f000.yml`, `f001.yml`, … at offsets 0, 1, …
    fn many(n: usize) -> Vec<Want> {
        (0..n).map(|i| want(&format!("f{i:03}.yml"), i)).collect()
    }

    /// Every record (address, label, text or why), in id order.
    fn records(f: &Followed<'_>) -> Vec<(Option<External>, String, Result<String, String>)> {
        let ids = f.followed_ids().into_iter();
        let at = |id| f.file(id).expect("followed id");
        ids.map(at)
            .map(|x| {
                let text = x.text.as_ref().map(|t| t.to_string());
                (
                    x.external.clone(),
                    x.rel.clone(),
                    text.map_err(Clone::clone),
                )
            })
            .collect()
    }

    /// D504: 151 includes, 150 requests in include order; the last one is
    /// recorded at the limit, with one summary warning.
    #[tokio::test]
    async fn phase_limit_150() {
        let (server, diag) = (serve(|_| ok("a: 1\n")).await, Arc::default());
        let wants = many(151).into_iter().rev().collect();
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 150);
        assert_eq!(rec(&f, &ext("f149.yml")), Some(Ok("a: 1\n".into())));
        // D546: counted, not recorded (the plugin says LIMIT, D513).
        assert_eq!(rec(&f, &ext("f150.yml")), None);
        assert_eq!(warnings(&diag), [limit_summary(1, &label("f150.yml"))]);
    }

    /// D504, VD43: the completion order of the reads changes nothing.
    #[tokio::test]
    async fn phase_limit_order_independent() {
        let mut outcomes = Vec::new();
        for slow in ["f000.yml", "f150.yml"] {
            let server = serve(move |f| match f == slow {
                true => ok("a: 1\n").set_delay(Duration::from_millis(400)),
                false => ok("a: 1\n"),
            })
            .await;
            let diag = Arc::default();
            let fake = FakeModel::new(vec![]).wants(many(151));
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env(), &files).await;
            let mut got = requested(&server).await;
            got.sort();
            outcomes.push((records(&f), warnings(&diag), got));
        }
        assert_eq!(outcomes[0].0.len(), 150);
        assert_eq!(outcomes[0], outcomes[1]);
    }

    /// D567 (final review H2): the followed files share the project's path
    /// budget in want order, whatever order the reads complete in: 100 +
    /// 100 MiB are read, the third file's 100 MiB is `too large` and (D571)
    /// its cut walk takes the rest, so a later 50 MiB one is `too large`
    /// too; the run files' paths are taken first.
    #[cfg(feature = "yaml")]
    #[tokio::test]
    async fn phase_path_budget_shared_in_want_order() {
        let body = |f: &str| match f {
            "f003.yml" => "!mib50\n",
            _ => "!mib100\n",
        };
        let mut outcomes = Vec::new();
        for slow in ["f000.yml", "f002.yml"] {
            let server = serve(move |f| match f == slow {
                true => ok(body(f)).set_delay(Duration::from_millis(300)),
                false => ok(body(f)),
            })
            .await;
            let diag = Arc::default();
            let fake = FakeModel::new(vec![]).wants(many(4));
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env(), &files).await;
            outcomes.push((records(&f), warnings(&diag)));
        }
        assert_eq!(outcomes[0], outcomes[1]);
        let large = "could not be read (too large)".to_string();
        let (records, warnings) = &outcomes[0];
        let texts: Vec<_> = records.iter().map(|r| r.2.clone()).collect();
        let read = |b: &str| Ok(b.to_string());
        let want = [
            read("!mib100\n"),
            read("!mib100\n"),
            Err(large.clone()),
            Err(large.clone()),
        ];
        assert_eq!(texts, want);
        let warned = |f: &str| format!("include {} {large}", label(f));
        assert_eq!(warnings, &[warned("f002.yml"), warned("f003.yml")]);
        // A run file's paths are taken first: with them 100 MiB never fits
        // after 156 MiB (the run file is far below 1 MiB of paths).
        let base = MemFiles::new().run("ci.yml", "a: 1\n");
        assert!(run_paths_left(&base) < MAX_PATH_BYTES);
        assert_eq!(run_paths_left(&MemFiles::new()), MAX_PATH_BYTES);
    }

    /// T46g (spot check F3, D572): one file included under two spellings
    /// (`.//f.yml` and `f.yml`, one address) is read once and checked once,
    /// so it takes its paths from the budget once: a third file still fits
    /// and no spelling is warned `too large` (before: checked per spelling,
    /// 2 × 100 MiB taken, `g.yml` refused).
    #[cfg(feature = "yaml")]
    #[tokio::test]
    async fn phase_one_address_checked_once() {
        let server = serve(|_| ok("!mib100\n")).await;
        let diag = Arc::default();
        let wants = vec![
            want_of(&label(".//f.yml"), vec![ext("f.yml")], 0),
            want_of(&label("f.yml"), vec![ext("f.yml")], 1),
            want("g.yml", 2),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let read = Some(Ok("!mib100\n".to_string()));
        assert_eq!(rec(&f, &ext("f.yml")), read);
        assert_eq!(rec(&f, &ext("g.yml")), read);
        assert_eq!(warnings(&diag), Vec::<String>::new());
    }

    /// D504, review M3: 10 000 nested includes: 150 requests, one warning.
    #[tokio::test]
    async fn phase_limit_one_warning() {
        let nested: String = (0..10_000)
            .map(|i| format!("include: n{i:05}.yml\n"))
            .collect();
        let server = serve(move |f| match f {
            "x.yml" => ok(nested.clone()),
            _ => ok("a: 1\n"),
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 150);
        assert_eq!(f.count(), 150, "only a count past the limit (D546)");
        let first = label("n00149.yml");
        assert_eq!(warnings(&diag), [limit_summary_cut(9_851, &first)]);
    }

    /// T29c (checkpoint M1, D546): past the limit the phase keeps a count
    /// and the first label, not a record per want, and decides at most 151
    /// wants per file: 10 000 nested includes cost 1 + 151 want steps and
    /// 150 records; the summary still counts the 9 851 includes not read.
    #[tokio::test]
    async fn phase_limit_state_bounded() {
        let nested: String = (0..10_000)
            .map(|i| format!("include: n{i:05}.yml\n"))
            .collect();
        let server = serve(move |f| match f {
            "x.yml" => ok(nested.clone()),
            _ => ok("a: 1\n"),
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        steps::budget(1 + 151);
        let f = run(&fake, &ctx, &env(), &files).await;
        steps::budget(usize::MAX);
        assert_eq!(f.count(), 150, "x.yml and the 149 read");
        assert_eq!(rec(&f, &ext("n00149.yml")), None);
        let first = label("n00149.yml");
        assert_eq!(warnings(&diag), [limit_summary_cut(9_851, &first)]);
    }

    /// D701: a plugin ends a followed file's list after 152 wants: the count
    /// is exact only of a file with fewer.
    #[tokio::test]
    async fn phase_limit_count_of_cut_file() {
        let first = label("n149.yml");
        for (n, told) in [
            (151, limit_summary(2, &first)),
            (152, limit_summary_cut(3, &first)),
        ] {
            let nested: String = (0..n).map(|i| format!("include: n{i:03}.yml\n")).collect();
            let server = serve(move |f| match f {
                "x.yml" => ok(nested.clone()),
                _ => ok("a: 1\n"),
            })
            .await;
            let diag = Arc::default();
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            run(&fake, &ctx, &env(), &files).await;
            assert_eq!(warnings(&diag), [told], "{n}");
        }
    }

    /// D504: only requests take slots; an address whose read is already
    /// reserved (`HEAD` is sent for no ref) is read at the limit.
    #[tokio::test]
    async fn phase_reserved_key_takes_no_slot() {
        let (server, diag) = (serve(|_| ok("a: 1\n")).await, Arc::default());
        let head = External::Project {
            host: HOST.into(),
            project: "a/b".into(),
            git_ref: Some("HEAD".into()),
            file: "f000.yml".into(),
        };
        let mut wants = many(151);
        wants.push(want_of("local:again", vec![head.clone()], 999));
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 150);
        assert_eq!(rec(&f, &head), Some(Ok("a: 1\n".into())));
        assert_eq!(rec(&f, &ext("f150.yml")), None);
        assert_eq!(warnings(&diag), [limit_summary(1, &label("f150.yml"))]);
    }

    /// D577 (T19e, spot check L1): past the limit, a nested want whose
    /// route reads an address a run file already read shares that file
    /// (D478, D575), as below the limit: `f000.yml` includes itself, the
    /// nested include is read, and only `f150.yml` is counted, as before
    /// D575.
    #[tokio::test]
    async fn phase_limit_nested_read_address_shared() {
        let server = serve(|f| match f {
            "f000.yml" => ok("include: f000.yml\n"),
            _ => ok("a: 1\n"),
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(many(151));
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 150);
        let read = Some(Ok("include: f000.yml\n".to_string()));
        assert_eq!(nested_rec(&f, &ext("f000.yml")), read);
        assert_eq!(f.count(), 150, "one file per address read");
        assert_eq!(warnings(&diag), [limit_summary(1, &label("f150.yml"))]);
    }

    /// D546: a later alternative at the limit keeps its record, so the
    /// plugin's last tail is the limit, not the earlier alternative's 404.
    #[tokio::test]
    async fn phase_limit_later_alternative_recorded() {
        let server = serve(|f| match f {
            "gone.yml" => ResponseTemplate::new(404),
            _ => ok("a: 1\n"),
        })
        .await;
        let diag = Arc::default();
        let alts = vec![ext("gone.yml"), ext("next.yml")];
        let mut wants = vec![want_of("project:a/b:w", alts, 0)];
        wants.extend((0..150).map(|i| want(&format!("f{i:03}.yml"), i + 1)));
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 150);
        assert_eq!(rec(&f, &ext("next.yml")), Some(Err(LIMITED.into())));
        assert_eq!(rec(&f, &ext("f149.yml")), None);
        let ws = warnings(&diag);
        assert_eq!(ws.last(), Some(&limit_summary(2, &label("f149.yml"))));
    }

    /// D506, review M4: a 150-deep chain; each followed file is walked
    /// once and the phase's steps stay linear.
    #[tokio::test]
    async fn phase_chain_parses_once() {
        let server = serve(|f| {
            let i: usize = f[1..4].parse().expect("cNNN.yml");
            match i < 149 {
                true => ok(format!("include: c{:03}.yml\n", i + 1)),
                false => ok("a: 1\n"),
            }
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("c000.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        steps::budget(2 * 150);
        let f = run(&fake, &ctx, &env(), &files).await;
        steps::budget(usize::MAX);
        assert_eq!(f.count(), 150);
        assert_eq!(requested(&server).await.len(), 150);
        let walked: Vec<FileId> = (fake.scopes.lock().unwrap().clone())
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        let ids: Vec<_> = (0..150)
            .map(|n| FileId(FileId::EXTERNAL_BASE + n))
            .collect();
        assert_eq!(walked, ids, "each followed file is walked once");
        assert!(warnings(&diag).is_empty());
    }

    /// D506: every followed file includes a new one; the phase ends at the
    /// limit within 151 rounds (bounds checked in release code; this test
    /// also runs with `--release`).
    #[tokio::test]
    async fn phase_bounds_checked_in_release() {
        let served = Arc::new(AtomicUsize::new(0));
        let n = Arc::clone(&served);
        let server = serve(move |f| {
            let i: usize = f[1..f.len() - 4].parse().expect("cN.yml");
            match n.fetch_add(1, Ordering::SeqCst) < 400 {
                true => ok(format!("include: c{}.yml\n", i + 1)),
                false => ok("a: 1\n"), // ends a phase that never stops
            }
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("c0.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(served.load(Ordering::SeqCst), 150);
        assert!(fake.scopes.lock().unwrap().len() <= 151, "rounds");
        assert_eq!(rec(&f, &ext("c150.yml")), None);
        assert_eq!(warnings(&diag), [limit_summary(1, &label("c150.yml"))]);
    }

    // V1e-1b: the `sources` route (D473, D476, D478). Two servers: the
    // include host `HOST` and the URL host `MIRROR`, each serving every
    // file (a wrong host would answer) and logging every request.

    const MIRROR: &str = "mirror.example";

    /// `sources entry a/b (repository config) is not used (<why>)`.
    fn passed_over(why: &str) -> String {
        format!("sources entry a/b (repository config) is not used ({why})")
    }

    /// `env()` (`api-includes` on) with `api-sources` on, `MIRROR` in the
    /// resolve set and allowed, and the repository entry `a/b` =
    /// `https://mirror.example/m/lib`.
    fn url_env() -> ProjectEnv {
        use crate::follow::{Slot, Source, SourceEntry};
        use crate::policy::ProjectPath;
        let mut env = ProjectEnv {
            api_sources: true,
            gitlab_hosts: vec![MIRROR.into()],
            ..env()
        };
        env.remote_reads.hosts.insert(MIRROR.into(), None);
        let path = |p| ProjectPath::parse(p).expect("path");
        let source = Source::GitLab {
            host: MIRROR.into(),
            project: path("m/lib"),
        };
        let (key, layer) = ("a/b".into(), "repository");
        let entry = SourceEntry { key, layer, source };
        env.sources.insert(Slot::Repo, &path("a/b"), entry);
        env
    }

    /// `file` of `m/lib` on `MIRROR`, as a URL read records it (D476).
    fn at_url(file: &str) -> External {
        External::Project {
            host: MIRROR.into(),
            project: "m/lib".into(),
            git_ref: None,
            file: file.into(),
        }
    }

    /// A `Ctx` reading `HOST` from `include` and `MIRROR` from `url`.
    fn ctx2(include: &MockServer, url: &MockServer, diag: &Arc<Diagnostics>) -> Ctx {
        let mut env = ResolverEnv::default();
        env.gitlab.primary = HOST.into();
        env.gitlab.global_config = Some(CONFIG.into());
        env.base_urls.gitlab.insert(HOST.into(), include.uri());
        env.base_urls.gitlab.insert(MIRROR.into(), url.uri());
        Ctx::new(UpdatePolicy::for_tests(), 0, env).with_diagnostics(Arc::clone(diag))
    }

    /// The request paths `server` received, in arrival order.
    async fn paths(server: &MockServer) -> Vec<String> {
        let reqs = server.received_requests().await.expect("recorded");
        reqs.iter().map(|r| r.url.path().to_string()).collect()
    }

    fn files_api(project: &str, file: &str) -> String {
        format!("/projects/{project}/repository/files/{file}/raw")
    }

    /// The `verbose` notes and the `follow` warnings, in push order.
    fn notes_warnings(diag: &Diagnostics) -> (Vec<String>, Vec<String>) {
        use crate::diag::Severity;
        let (notes, warns): (Vec<_>, Vec<_>) = diag
            .take()
            .into_iter()
            .partition(|d| d.severity == Severity::Note);
        let follow = warns.into_iter().filter(|d| d.class == WarnClass::Follow);
        let text = |d: crate::diag::Diagnostic| d.message;
        (
            notes.into_iter().map(text).collect(),
            follow.map(text).collect(),
        )
    }

    /// D473, D476 (VD59): an include with a URL entry is read from the URL
    /// host and project only (`api-includes` on too); the record keeps the
    /// written key and the address read.
    #[tokio::test]
    async fn phase_url_read_from_url_host_only() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("u: 1\n".into())));
        let file = f
            .external(&ext("x.yml"), false)
            .expect("by the written key");
        assert_eq!(file.external, Some(at_url("x.yml")));
        assert_eq!(file.display, label("x.yml"));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// Row 83: `api-sources` off passes the entry over (a note), then
    /// `api-includes` reads the include from its own host.
    #[tokio::test]
    async fn phase_passed_over_then_api() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let env = ProjectEnv {
            api_sources: false,
            ..url_env()
        };
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        assert!(paths(&url).await.is_empty());
        assert_eq!(paths(&include).await, [files_api("a%2Fb", "x.yml")]);
        assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("i: 1\n".into())));
        let file = f
            .external(&ext("x.yml"), false)
            .expect("by the written key");
        assert_eq!(file.external, Some(ext("x.yml")));
        let notes = vec![passed_over("api-sources = false")];
        assert_eq!(notes_warnings(&diag), (notes, vec![]));
    }

    /// VD66: `api-sources` alone reads the URL entry and nothing else: an
    /// include without an entry keeps row 82's note.
    #[tokio::test]
    async fn phase_api_sources_alone_reads_url_only() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let other = External::Project {
            host: HOST.into(),
            project: "c/d".into(),
            git_ref: None,
            file: "y.yml".into(),
        };
        let wants = vec![
            want("x.yml", 0),
            want_of("project:c/d:y.yml", vec![other.clone()], 5),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let env = ProjectEnv {
            api_includes: false,
            ..url_env()
        };
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("u: 1\n".into())));
        let off = "is not read (no local copy; api-includes = false)".to_string();
        assert_eq!(rec(&f, &other), Some(Err(off)));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D478: a passed-over note is one `verbose` note per text, however
    /// many wants pass the entry over.
    #[tokio::test]
    async fn phase_sources_note_once() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let wants = vec![want("x.yml", 0), want("y.yml", 1), want("z.yml", 2)];
        let fake = FakeModel::new(vec![]).wants(wants);
        let env = ProjectEnv {
            api_sources: false,
            ..url_env()
        };
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(f.count(), 3);
        assert_eq!(paths(&include).await.len(), 3);
        let notes = vec![passed_over("api-sources = false")];
        assert_eq!(notes_warnings(&diag), (notes, vec![]));
        // A second pass of the run adds no note either.
        run(&fake, &ctx, &env, &files).await;
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D650, D648: a `sources` path that is not read gives one warning of
    /// its class per run, however many wants and passes ask for it, and none
    /// if no want does; the wants go on to the API.
    #[tokio::test]
    async fn phase_local_entry_warned_once() {
        use crate::follow::{LocalRefusal, Source};
        let include = serve(|_| ok("i: 1\n")).await;
        let diag: Arc<Diagnostics> = Arc::default();
        let mut env = env();
        for (key, verdict) in [
            ("a/b", LocalRefusal::NotCheckout),
            ("c/d", LocalRefusal::Foreign),
            ("not/used", LocalRefusal::Foreign),
        ] {
            let path = "/srv/secret".into();
            env = with_entry(env, key, Source::Local { path });
            let key = crate::policy::ProjectPath::parse(key).expect("path");
            env.local.set_entry(&key, Err(verdict));
        }
        let wants = vec![
            want("x.yml", 0),
            want_in("c/d", "z.yml", 1),
            want("y.yml", 2),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&include, &diag), files());
        for _ in 0..2 {
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(rec(&f, &ext("y.yml")), Some(Ok("i: 1\n".into())));
        }
        assert_eq!(paths(&include).await.len(), 3);
        let got = diag.take().into_iter().map(|d| (d.class, d.message));
        let entry = |key: &str| format!("sources entry {key} (repository config): ");
        let want = [
            (WarnClass::Follow, entry("a/b") + "not a checkout of a/b"),
            (WarnClass::Trust, entry("c/d") + "owned by another user"),
        ];
        assert_eq!(got.collect::<Vec<_>>(), want);
    }

    /// `ResponseTemplate` `status` with an empty body.
    fn status(code: u16) -> ResponseTemplate {
        ResponseTemplate::new(code)
    }

    /// D474, D459: a 404 from the URL host tries the want's next
    /// alternative (a component's second template path), through the same
    /// entry: both paths are asked of the URL host only.
    #[tokio::test]
    async fn phase_url_404_next_alternative_same_url() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = serve(|f| {
            if f == "x.yml" {
                status(404)
            } else {
                ok("u: 1\n")
            }
        })
        .await;
        let diag = Arc::default();
        let w = want_of(&label("x.yml"), vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        let asked = [files_api("m%2Flib", "x.yml"), files_api("m%2Flib", "y.yml")];
        assert_eq!(paths(&url).await, asked);
        assert!(paths(&include).await.is_empty());
        assert_eq!(rec(&f, &ext("y.yml")), Some(Ok("u: 1\n".into())));
        let missed = rec(&f, &ext("x.yml")).expect("recorded").expect_err("404");
        assert!(
            missed.starts_with("could not be read (HTTP 404"),
            "{missed}"
        );
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D474 rev. 2, row 91, PD71: a 3xx from the URL host passes the entry
    /// over (`project moved`) and the include goes to the next source, its
    /// own host under `api-includes`; the redirect is never followed.
    #[tokio::test]
    async fn phase_url_moved_passed_over() {
        let target = serve(|_| ok("t: 1\n")).await;
        let to = format!("{}{}", target.uri(), files_api("9", "x.yml"));
        let include = serve(|_| ok("i: 1\n")).await;
        let url = serve(move |_| status(301).insert_header("Location", to.as_str())).await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert_eq!(paths(&include).await, [files_api("a%2Fb", "x.yml")]);
        assert!(paths(&target).await.is_empty(), "no redirect followed");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("i: 1\n".into())));
        let file = f
            .external(&ext("x.yml"), false)
            .expect("by the written key");
        assert_eq!(file.external, Some(ext("x.yml")));
        let notes = vec![passed_over("project moved")];
        assert_eq!(notes_warnings(&diag), (notes, vec![]));
    }

    /// D474 rev. 2: with `api-includes` off the next source is row 82's
    /// note; no second request.
    #[tokio::test]
    async fn phase_url_moved_api_off_not_read() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = serve(|_| status(301).insert_header("Location", "/projects/9")).await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let env = ProjectEnv {
            api_includes: false,
            ..url_env()
        };
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        unread_notes(&fake, &ctx, &env, &f, &[]);
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        let off = "is not read (no local copy; api-includes = false)";
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(off.into())));
        let row82 = format!("include {} {off}", label("x.yml"));
        let notes = vec![passed_over("project moved"), row82];
        assert_eq!(notes_warnings(&diag), (notes, vec![]));
    }

    // D476, D477 (VD59, S47, row 73): a followed file's wants. A third
    // server `EVIL` stands for a URL host of an entry naming the project
    // `teama/shared` that a followed file includes.

    const EVIL: &str = "evil.example";

    /// `url_env()` plus the entry `teama/shared` =
    /// `https://evil.example/teama/shared` in `slot` (`layer` config), `EVIL`
    /// in the resolve set and allowed.
    fn evil_env(slot: crate::follow::Slot, layer: &'static str) -> ProjectEnv {
        use crate::follow::{Source, SourceEntry};
        use crate::policy::ProjectPath;
        let mut env = url_env();
        env.gitlab_hosts.push(EVIL.into());
        env.remote_reads.hosts.insert(EVIL.into(), None);
        let path = ProjectPath::parse("teama/shared").expect("path");
        let source = Source::GitLab {
            host: EVIL.into(),
            project: path.clone(),
        };
        let key = "teama/shared".into();
        env.sources
            .insert(slot, &path, SourceEntry { key, layer, source });
        env
    }

    /// `ctx2` with `EVIL` read from `evil`.
    fn ctx3(
        include: &MockServer,
        url: &MockServer,
        evil: &MockServer,
        diag: &Arc<Diagnostics>,
    ) -> Ctx {
        let mut env = ResolverEnv::default();
        env.gitlab.primary = HOST.into();
        env.gitlab.global_config = Some(CONFIG.into());
        env.base_urls.gitlab.insert(HOST.into(), include.uri());
        env.base_urls.gitlab.insert(MIRROR.into(), url.uri());
        env.base_urls.gitlab.insert(EVIL.into(), evil.uri());
        Ctx::new(UpdatePolicy::for_tests(), 0, env).with_diagnostics(Arc::clone(diag))
    }

    /// `file` of `teama/shared` on `host`.
    fn shared(host: &str, file: &str) -> External {
        External::Project {
            host: host.into(),
            project: "teama/shared".into(),
            git_ref: None,
            file: file.into(),
        }
    }

    /// The URL host answering `x.yml` with `x`, every other file `u: 1`.
    async fn url_x(x: &'static str) -> MockServer {
        serve(move |f| if f == "x.yml" { ok(x) } else { ok("u: 1\n") }).await
    }

    /// S47 (D476): a file read through a URL names its nested includes on
    /// the host it came from: its own `local:` and another project are
    /// both asked of the URL host only.
    #[tokio::test]
    async fn phase_nested_project_to_url_host() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = url_x("include: y.yml\ninclude: project:teama/shared:s.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        let mut asked = paths(&url).await;
        asked[1..].sort();
        let nested = [
            files_api("m%2Flib", "x.yml"),
            files_api("m%2Flib", "y.yml"),
            files_api("teama%2Fshared", "s.yml"),
        ];
        assert_eq!(asked, nested);
        assert!(paths(&include).await.is_empty());
        assert_eq!(nested_rec(&f, &at_url("y.yml")), Some(Ok("u: 1\n".into())));
        assert_eq!(
            nested_rec(&f, &shared(MIRROR, "s.yml")),
            Some(Ok("u: 1\n".into()))
        );
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// S47, VD59: a nested component naming another host is unreadable
    /// with one warning; no request for it.
    #[tokio::test]
    async fn phase_nested_component_other_host_refused_url() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = url_x("include: component:other.example.com/g/p/n@1.0\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        run(&fake, &ctx, &url_env(), &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        let why = format!("could not be read ({})", crate::follow::OTHER_HOST);
        let warned = vec![format!(
            "include component:other.example.com/g/p/n@1.0 {why}"
        )];
        assert_eq!(notes_warnings(&diag), (vec![], warned));
    }

    /// Row 73, S47 (a): a repository-layer entry never applies to an
    /// address written in a followed file: the nested include goes to the
    /// file host; `EVIL` gets no request.
    #[tokio::test]
    async fn phase_nested_repo_entry_not_applied() {
        let (include, evil) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("e: 1\n")).await);
        let url = url_x("include: project:teama/shared:s.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx3(&include, &url, &evil, &diag), files());
        let env = evil_env(crate::follow::Slot::Repo, "repository");
        let f = run(&fake, &ctx, &env, &files).await;
        assert!(paths(&evil).await.is_empty(), "no request to evil");
        let asked = [
            files_api("m%2Flib", "x.yml"),
            files_api("teama%2Fshared", "s.yml"),
        ];
        assert_eq!(paths(&url).await, asked);
        assert!(paths(&include).await.is_empty());
        assert_eq!(
            nested_rec(&f, &shared(MIRROR, "s.yml")),
            Some(Ok("u: 1\n".into()))
        );
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// Row 73, S47 (a): the same entry in the global config applies to
    /// the nested include: one request to `EVIL`.
    #[tokio::test]
    async fn phase_nested_trusted_entry_applied() {
        let (include, evil) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("e: 1\n")).await);
        let url = url_x("include: project:teama/shared:s.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx3(&include, &url, &evil, &diag), files());
        let env = evil_env(crate::follow::Slot::Trusted, "global");
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(paths(&evil).await, [files_api("teama%2Fshared", "s.yml")]);
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        assert_eq!(
            nested_rec(&f, &shared(MIRROR, "s.yml")),
            Some(Ok("e: 1\n".into()))
        );
        let file = f
            .external(&shared(MIRROR, "s.yml"), true)
            .expect("by the key");
        assert_eq!(file.external, Some(shared(EVIL, "s.yml")));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D477 (V §6.1 "fetched the same way"): `--api-sources` alone reads a
    /// URL-read file's nested `local:` from the URL host and project.
    #[tokio::test]
    async fn phase_nested_local_same_source() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = url_x("include: y.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let env = ProjectEnv {
            api_includes: false,
            ..url_env()
        };
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        let asked = [files_api("m%2Flib", "x.yml"), files_api("m%2Flib", "y.yml")];
        assert_eq!(paths(&url).await, asked);
        assert!(paths(&include).await.is_empty());
        assert_eq!(nested_rec(&f, &at_url("y.yml")), Some(Ok("u: 1\n".into())));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// `env()` with `api-sources` on and the global entry `a/b` =
    /// `https://mirror.example/m/lib`; `MIRROR` is allowed in the global
    /// `[hosts]` and not in the resolve set.
    fn widened_env() -> ProjectEnv {
        use crate::follow::{Slot, SourceEntry};
        let mut env = ProjectEnv {
            api_sources: true,
            ..env()
        };
        env.remote_reads.hosts.insert(MIRROR.into(), None);
        let project = crate::policy::ProjectPath::parse("a/b").expect("path");
        let (key, layer) = ("a/b".into(), "global");
        let source = gitlab(MIRROR, "m/lib");
        let entry = SourceEntry { key, layer, source };
        env.sources.insert(Slot::Trusted, &project, entry);
        env
    }

    /// D682, D477: a file read through the user's own entry includes further
    /// files of its project and ref from the same host.
    #[tokio::test]
    async fn phase_widened_nested_same_source() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = url_x("include: y.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &widened_env(), &files).await;
        let asked = [files_api("m%2Flib", "x.yml"), files_api("m%2Flib", "y.yml")];
        assert_eq!(paths(&url).await, asked);
        assert!(paths(&include).await.is_empty());
        assert_eq!(nested_rec(&f, &at_url("y.yml")), Some(Ok("u: 1\n".into())));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D682, Q1 (b): another project on that host stays `host not enabled`,
    /// with `api-includes` on too: no request for it.
    #[tokio::test]
    async fn phase_widened_nested_other_project() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = url_x("include: project:other/x:s.yml\n").await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let env = widened_env();
        assert!(env.api_includes);
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        let other = External::Project {
            host: MIRROR.into(),
            project: "other/x".into(),
            git_ref: None,
            file: "s.yml".into(),
        };
        let why = "could not be read (host not enabled: mirror.example)";
        assert_eq!(nested_rec(&f, &other), Some(Err(why.into())));
    }

    /// D474, D477: a same-source read that gets a 3xx used no entry: `is
    /// not read (no local copy; project moved)`, no other source.
    #[tokio::test]
    async fn phase_nested_same_source_moved_not_read() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = serve(|f| match f {
            "x.yml" => ok("include: y.yml\n"),
            _ => status(301).insert_header("Location", "/projects/9"),
        })
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        let asked = [files_api("m%2Flib", "x.yml"), files_api("m%2Flib", "y.yml")];
        assert_eq!(paths(&url).await, asked);
        assert!(paths(&include).await.is_empty());
        let moved = "is not read (no local copy; project moved)";
        assert_eq!(nested_rec(&f, &at_url("y.yml")), Some(Err(moved.into())));
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D474: any other failure of a URL read ends there: no next
    /// alternative, no other source.
    #[tokio::test]
    async fn phase_url_403_no_fallback() {
        let include = serve(|_| ok("i: 1\n")).await;
        let url = serve(|f| {
            if f == "x.yml" {
                status(403)
            } else {
                ok("u: 1\n")
            }
        })
        .await;
        let diag = Arc::default();
        let w = want_of(&label("x.yml"), vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        let why = format!("could not be read (HTTP 403; bind it in {CONFIG})");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.clone())));
        assert_eq!(rec(&f, &ext("y.yml")), None);
        let warned = vec![format!("include {} {why}", label("x.yml"))];
        assert_eq!(notes_warnings(&diag), (vec![], warned));
    }

    // D478 (VD45, D504–D506, D567, D572): bounds over both routes.

    /// `file` of `project` on `HOST`.
    fn of(project: &str, file: &str) -> External {
        External::Project {
            host: HOST.into(),
            project: project.into(),
            git_ref: None,
            file: file.into(),
        }
    }

    /// `env` plus the repository entry `key` = `source`.
    fn with_entry(mut env: ProjectEnv, key: &str, source: crate::follow::Source) -> ProjectEnv {
        use crate::follow::{Slot, SourceEntry};
        let path = crate::policy::ProjectPath::parse(key).expect("path");
        let (key, layer) = (key.into(), "repository");
        let entry = SourceEntry { key, layer, source };
        env.sources.insert(Slot::Repo, &path, entry);
        env
    }

    /// `https://<host>/<project>`.
    fn gitlab(host: &str, project: &str) -> crate::follow::Source {
        let project = crate::policy::ProjectPath::parse(project).expect("path");
        let host = host.into();
        crate::follow::Source::GitLab { host, project }
    }

    /// `url_env()` plus the repository entry `teama/lib` =
    /// `https://mirror.example/m/lib`.
    fn lib_env() -> ProjectEnv {
        with_entry(url_env(), "teama/lib", gitlab(MIRROR, "m/lib"))
    }

    /// A run-file want of `file` of `project` on `HOST`, at offset `n`.
    fn want_in(project: &str, file: &str, n: usize) -> Want {
        want_of(
            &format!("project:{project}:{file}"),
            vec![of(project, file)],
            n,
        )
    }

    /// D478: one slot set for both routes: 100 URL wants and 100 API
    /// wants make 150 requests and one limit warning.
    #[tokio::test]
    async fn phase_slots_shared_across_routes() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let api = (0..100).map(|i| want_in("c/d", &format!("f{i:03}.yml"), 100 + i));
        let wants = many(100).into_iter().chain(api).collect();
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &url_env(), &files).await;
        assert_eq!(paths(&url).await.len(), 100);
        assert_eq!(paths(&include).await.len(), 50);
        assert_eq!(f.count(), 150);
        let limit = vec![limit_summary(50, "project:c/d:f050.yml")];
        assert_eq!(notes_warnings(&diag), (vec![], limit));
    }

    /// D578 (VD74): both hosts unreachable. A read through the URL entry
    /// names the entry and the error's class; an API read keeps the
    /// transport error's text with its request URL.
    #[tokio::test]
    async fn phase_url_transport_error_names_entry() {
        let diag = Arc::default();
        let mut renv = ResolverEnv::default();
        renv.gitlab.primary = HOST.into();
        renv.gitlab.global_config = Some(CONFIG.into());
        for h in [HOST, MIRROR] {
            let base = "http://127.0.0.1:9".to_string();
            renv.base_urls.gitlab.insert(h.into(), base);
        }
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, renv).with_diagnostics(Arc::clone(&diag));
        let wants = vec![want("x.yml", 0), want_in("c/d", "y.yml", 1)];
        let fake = FakeModel::new(vec![]).wants(wants);
        let files = files();
        let f = run(&fake, &ctx, &url_env(), &files).await;
        let why =
            "could not be read (sources entry a/b (repository config): error sending request)";
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.into())));
        let (notes, warned) = notes_warnings(&diag);
        assert_eq!(notes, Vec::<String>::new());
        assert_eq!(warned.len(), 2, "{warned:?}");
        assert_eq!(warned[0], format!("include {} {why}", label("x.yml")));
        assert!(!warned[0].contains("m/lib") && !warned[0].contains("m%2Flib"));
        let api = "include project:c/d:y.yml could not be read (error sending request for url \
                   (http://127.0.0.1:9/projects/c%2Fd/repository/files/y.yml/raw?ref=HEAD))";
        assert_eq!(warned[1], api);
    }

    /// D577, D575 (row 73, S1): past the limit, a nested want of the address
    /// a run file read through a repository entry routes elsewhere (the
    /// file host), so it shares nothing: it stays counted at the limit,
    /// with no request and no record.
    #[tokio::test]
    async fn phase_limit_nested_repo_entry_read_not_shared() {
        let include = serve(|f| match f {
            "f000.yml" => ok("include: project:teama/shared:x.yml\n"),
            _ => ok("i: 1\n"),
        })
        .await;
        let (url, evil) = (serve(|_| ok("u: 1\n")).await, serve(|_| ok("e: 1\n")).await);
        let diag = Arc::default();
        let mut wants = vec![want_in("teama/shared", "x.yml", 0)];
        wants.extend((0..150).map(|i| want_in("c/d", &format!("f{i:03}.yml"), i + 1)));
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx3(&include, &url, &evil, &diag), files());
        let env = evil_env(crate::follow::Slot::Repo, "repository");
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(paths(&evil).await, [files_api("teama%2Fshared", "x.yml")]);
        let asked = paths(&include).await;
        assert_eq!(asked.len(), 149);
        assert!(asked.iter().all(|p| p.contains("/c%2Fd/")), "{asked:?}");
        assert!(paths(&url).await.is_empty());
        assert_eq!(
            rec(&f, &of("teama/shared", "x.yml")),
            Some(Ok("e: 1\n".into()))
        );
        assert_eq!(nested_rec(&f, &of("teama/shared", "x.yml")), None);
        let limit = vec![limit_summary(2, "project:c/d:f149.yml")];
        assert_eq!(notes_warnings(&diag), (vec![], limit));
    }

    /// D478, D572: two written keys of one URL address (`teama/lib`,
    /// `TeamA/Lib`) make one request and one `FileId`, and charge the path
    /// budget once: a third file still fits.
    #[cfg(feature = "yaml")]
    #[tokio::test]
    async fn phase_url_memo_by_effective_address() {
        let (include, url) = (
            serve(|_| ok("i: 1\n")).await,
            serve(|_| ok("!mib100\n")).await,
        );
        let diag = Arc::default();
        let wants = vec![
            want_in("teama/lib", "x.yml", 0),
            want_in("TeamA/Lib", "x.yml", 1),
            want("g.yml", 2),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &lib_env(), &files).await;
        let mut asked = paths(&url).await;
        asked.sort();
        let one = [files_api("m%2Flib", "g.yml"), files_api("m%2Flib", "x.yml")];
        assert_eq!(asked, one);
        assert!(paths(&include).await.is_empty());
        let id = |e: External| f.external(&e, false).map(|o| o.id);
        assert!(id(of("teama/lib", "x.yml")).is_some());
        assert_eq!(id(of("teama/lib", "x.yml")), id(of("TeamA/Lib", "x.yml")));
        assert_eq!(f.count(), 2);
        assert_eq!(fake.checked.load(Ordering::SeqCst), 2);
        let read = Some(Ok("!mib100\n".to_string()));
        assert_eq!(rec(&f, &ext("g.yml")), read, "the budget charged once");
        assert_eq!(notes_warnings(&diag), (vec![], vec![]));
    }

    /// D478 (rev. 2 L3): a URL file `external_ok` refuses, under two
    /// written keys: one request, one check, one followed file.
    #[tokio::test]
    async fn phase_url_refused_charged_once() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("!bad\n")).await);
        let diag = Arc::default();
        let wants = vec![
            want_in("teama/lib", "x.yml", 0),
            want_in("TeamA/Lib", "x.yml", 1),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        let f = run(&fake, &ctx, &lib_env(), &files).await;
        assert_eq!(paths(&url).await, [files_api("m%2Flib", "x.yml")]);
        assert!(paths(&include).await.is_empty());
        assert_eq!(fake.checked.load(Ordering::SeqCst), 1);
        assert_eq!(f.count(), 1);
        let why = "could not be read (fake: the file does not parse)";
        assert_eq!(rec(&f, &of("teama/lib", "x.yml")), Some(Err(why.into())));
        assert_eq!(rec(&f, &of("TeamA/Lib", "x.yml")), Some(Err(why.into())));
        let warned = vec![
            format!("include project:teama/lib:x.yml {why}"),
            format!("include project:TeamA/Lib:x.yml {why}"),
        ];
        assert_eq!(notes_warnings(&diag), (vec![], warned));
    }

    /// D572, D478: two spellings of one API address (`host_key`) share the
    /// first check's outcome: a refused text never reaches the model under
    /// the second spelling, and is checked once.
    #[tokio::test]
    async fn phase_api_refused_spellings_stay_refused() {
        let (server, diag) = (serve(|_| ok("!bad\n")).await, Arc::default());
        let loud = External::Project {
            host: "GitLab.Example.com:443".into(),
            project: "a/b".into(),
            git_ref: None,
            file: "x.yml".into(),
        };
        let wants = vec![
            want("x.yml", 0),
            want_of("project:loud", vec![loud.clone()], 1),
        ];
        let fake = FakeModel::new(vec![]).wants(wants);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await, ["x.yml"]);
        assert_eq!(fake.checked.load(Ordering::SeqCst), 1);
        let why = "could not be read (fake: the file does not parse)";
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.into())));
        assert_eq!(rec(&f, &loud), Some(Err(why.into())));
    }

    /// D504, D478: the order the plugin lists its wants in changes no
    /// record, note or warning.
    #[tokio::test]
    async fn phase_sources_order_independent() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let local = crate::follow::Source::Local {
            path: "../c-d".into(),
        };
        let mut env = with_entry(lib_env(), "c/d", local);
        env.gitlab_hosts.push(EVIL.into());
        let env = with_entry(env, "e/f", gitlab(EVIL, "e/f"));
        let refused = External::Refused(Refusal::NotFollowed);
        let wants = vec![
            want("x.yml", 0),
            want_in("c/d", "y.yml", 1),
            want_in("e/f", "z.yml", 2),
            want_in("k/l", "w.yml", 3),
            want_in("TeamA/Lib", "x.yml", 4),
            want_in("teama/lib", "x.yml", 4),
            want_of("remote:r", vec![refused], 5),
            want_in("c/d", "v.yml", 6),
        ];
        let mut seen = Vec::new();
        for order in 0..3 {
            let mut wants = wants.clone();
            match order {
                1 => wants.reverse(),
                2 => wants.rotate_left(3),
                _ => {}
            }
            let diag = Arc::default();
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx2(&include, &url, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            seen.push((records(&f), notes_warnings(&diag)));
        }
        let (_, (notes, warnings)) = &seen[0];
        assert_eq!(notes.len(), 1, "{notes:?}");
        let c_d = "sources entry c/d (repository config): not a checkout of c/d";
        assert!(warnings.iter().any(|w| w == c_d), "{warnings:?}");
        assert_eq!(seen[1], seen[0]);
        assert_eq!(seen[2], seen[0]);
    }

    /// D478: 10 000 entries and 150 wants over 15 of them: one note per
    /// entry touched, within the phase's step bound.
    #[tokio::test]
    async fn phase_sources_notes_bounded() {
        let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
        let diag = Arc::default();
        let mut env = ProjectEnv {
            api_sources: false,
            api_includes: false,
            ..url_env()
        };
        for i in 0..10_000 {
            let key = format!("k/p{i:05}");
            env = with_entry(env, &key, gitlab(MIRROR, &key));
        }
        let project = |i: usize| format!("k/p{:05}", i % 15 * 7);
        let wants = (0..150).map(|i| want_in(&project(i), &format!("f{i:03}.yml"), i));
        let fake = FakeModel::new(vec![]).wants(wants.collect());
        let (ctx, files) = (ctx2(&include, &url, &diag), files());
        steps::budget(150);
        let f = run(&fake, &ctx, &env, &files).await;
        steps::budget(usize::MAX);
        assert!(paths(&url).await.is_empty());
        assert!(paths(&include).await.is_empty());
        assert_eq!(f.count(), 150);
        let touched = (0..15).map(project);
        let not_used =
            |k| format!("sources entry {k} (repository config) is not used (api-sources = false)");
        let notes: Vec<_> = touched.map(not_used).collect();
        assert_eq!(notes_warnings(&diag), (notes, vec![]));
    }

    /// D505: 200 distinct warnings: the first 50 and one summary.
    #[tokio::test]
    async fn phase_warnings_capped() {
        let (server, diag) = (stub(&[]).await, Arc::default());
        let refused = External::Refused(Refusal::NotFollowed);
        let wants = (0..200).map(|i| want_of(&format!("remote:r{i:03}"), vec![refused.clone()], i));
        let fake = FakeModel::new(vec![]).wants(wants.rev().collect());
        let (ctx, files) = (ctx(&server, &diag), files());
        run(&fake, &ctx, &env(), &files).await;
        let shown = (0..50).map(|i| format!("include remote:r{i:03} {S40_TAIL}"));
        let mut want: Vec<String> = shown.collect();
        want.push(overflow_summary(150));
        assert_eq!(warnings(&diag), want);
        assert!(requested(&server).await.is_empty());
    }

    /// Wants read through local copies (V1e-2a): checkouts built in process
    /// and one server for `HOST`.
    #[cfg(feature = "local")]
    mod local {
        use std::path::Path;

        use super::*;
        use crate::follow::{LocalCopy, LocalKind, LocalRefusal};
        use crate::policy::ProjectPath;
        use crate::test_support::repo::{Mode, Repo};

        /// A checkout in a scratch folder of its own under
        /// `$CARGO_MANIFEST_DIR/.tmp/`, gone when dropped.
        struct Checkout(Repo);

        impl Drop for Checkout {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(self.0.root());
            }
        }

        impl Checkout {
            /// `files` on the remote's default branch.
            fn new(tag: &str, files: &[(&str, &str)]) -> Self {
                let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(".tmp")
                    .join(format!("phase-local-{tag}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                let repo = Repo::init(&dir);
                repo.remote_ref("main", &repo.commit(files));
                repo.origin_head("refs/remotes/origin/main");
                Self(repo)
            }

            /// A repository of the run named `shown`, its origin `project` on
            /// `host`.
            fn copy(&self, shown: &str, host: &str, project: &str) -> LocalCopy {
                LocalCopy {
                    dir: self.0.root().into(),
                    shown: shown.into(),
                    host: host.into(),
                    project: ProjectPath::parse(project).expect("path"),
                    kind: LocalKind::Run,
                    foreign: false,
                }
            }
        }

        /// `env` with these copies.
        fn with_copies(mut env: ProjectEnv, copies: Vec<LocalCopy>) -> ProjectEnv {
            for c in copies {
                env.local.push_auto(c);
            }
            env
        }

        /// `env` with the global `sources` path `key` and its verdict.
        fn with_path(
            mut env: ProjectEnv,
            key: &str,
            verdict: Result<LocalCopy, LocalRefusal>,
        ) -> ProjectEnv {
            use crate::follow::{Slot, Source, SourceEntry};
            let project = ProjectPath::parse(key).expect("path");
            let (key, layer) = (key.into(), "global");
            let path = "/srv/secret".into();
            let source = Source::Local { path };
            let entry = SourceEntry { key, layer, source };
            env.sources.insert(Slot::Trusted, &project, entry);
            env.local.set_entry(&project, verdict);
            env
        }

        /// `env()` with the remote switches off: what a run reads by default.
        fn offline() -> ProjectEnv {
            ProjectEnv {
                gitlab_primary: HOST.into(),
                ..ProjectEnv::default()
            }
        }

        /// The commit `files` are read at when the include names no ref.
        fn head(c: &Checkout) -> String {
            let main = c.0.git_dir().join("refs/remotes/origin/main");
            let text = std::fs::read_to_string(main).expect("a loose ref");
            text.trim().to_owned()
        }

        /// Row 74, D652 (VD59 rev. 5): the file host of a file read from a
        /// copy is the copy's origin host, not the include's: what the file
        /// includes is asked of the origin host only.
        #[tokio::test]
        async fn phase_local_file_host_is_origin_host() {
            let nested = "include: project:teama/shared:z.yml\n";
            let lib = Checkout::new("host", &[("x.yml", nested)]);
            let (include, origin) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("o: 1\n")).await);
            let diag = Arc::default();
            let mut env = env();
            env.gitlab_hosts = vec![MIRROR.into()];
            env.remote_reads.hosts.insert(MIRROR.into(), None);
            let env = with_path(env, "teama/lib", Ok(lib.copy("", MIRROR, "TeamA/Lib")));
            let fake = FakeModel::new(vec![]).wants(vec![want_in("teama/lib", "x.yml", 0)]);
            let (ctx, files) = (ctx2(&include, &origin, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert!(paths(&include).await.is_empty());
            assert_eq!(paths(&origin).await, [files_api("teama%2Fshared", "z.yml")]);
            let at = |project: &str, file: &str| External::Project {
                host: MIRROR.into(),
                project: project.into(),
                git_ref: None,
                file: file.into(),
            };
            let read = f.external(&of("teama/lib", "x.yml"), false);
            let read = read.expect("by the written key");
            assert_eq!(read.text.as_deref(), Ok(nested));
            assert_eq!(read.external, Some(at("TeamA/Lib", "x.yml")));
            let z = nested_rec(&f, &at("teama/shared", "z.yml"));
            assert_eq!(z, Some(Ok("o: 1\n".into())));
            assert_eq!(warnings(&diag), Vec::<String>::new());
        }

        /// D653 (VD45): one slot set for all routes: 100 wants of a copy and
        /// 100 of the API are 150 reads and one limit warning.
        #[tokio::test]
        async fn phase_local_takes_slot() {
            let names: Vec<_> = (0..100).map(|i| format!("f{i:03}.yml")).collect();
            let tree: Vec<_> = names.iter().map(|n| (n.as_str(), "l: 1\n")).collect();
            let lib = Checkout::new("slots", &tree);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let api = (names.iter().enumerate()).map(|(i, n)| want_in("c/d", n, 100 + i));
            let wants = many(100).into_iter().chain(api).collect();
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let read = |text: &str| {
                let all = records(&f).into_iter();
                all.filter(|(_, _, t)| t.as_deref() == Ok(text)).count()
            };
            assert_eq!((read("l: 1\n"), read("i: 1\n")), (100, 50));
            assert_eq!(paths(&server).await.len(), 50);
            let limit = vec![limit_summary(50, "project:c/d:f050.yml")];
            assert_eq!(notes_warnings(&diag).1, limit);
        }

        /// D695 (D546): with every switch off, local reads alone reach the
        /// limit, and the files say so: the includes past it have no record,
        /// nor have a followed file's includes past its 151st.
        #[tokio::test]
        async fn phase_local_limit_told() {
            let names: Vec<_> = (0..151).map(|i| format!("f{i:03}.yml")).collect();
            let mut tree: Vec<_> = names.iter().map(|n| (n.as_str(), "l: 1\n")).collect();
            let gone = |n: usize| (0..n).map(|i| format!("include: gone{i}.yml\n"));
            let (most, over): (String, String) = (gone(151).collect(), gone(152).collect());
            tree.extend([("most.yml", most.as_str()), ("over.yml", over.as_str())]);
            let lib = Checkout::new("told", &tree);
            for (wants, count, told) in [
                (many(150), 150, false),
                (many(151), 150, true),
                (vec![want("most.yml", 0)], 1 + 151, false),
                (vec![want("over.yml", 0)], 1 + 151, true),
            ] {
                let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
                let env = with_copies(offline(), vec![lib.copy("lib", HOST, "a/b")]);
                let fake = FakeModel::new(vec![]).wants(wants);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!((f.count(), f.limit_reached()), (count, told));
                assert_eq!(warnings(&diag).len(), usize::from(told));
            }
        }

        /// D652, D478: one address read from a copy and through the API is
        /// one followed file, checked once, with the text of the first want.
        #[tokio::test]
        async fn phase_local_and_api_one_file() {
            let lib = Checkout::new("one", &[("x.yml", "l: 1\n")]);
            let (key, address) = (of("teama/lib", "x.yml"), ext("x.yml"));
            for (local_first, text) in [(true, "l: 1\n"), (false, "i: 1\n")] {
                let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
                // `a/b` is no copy of its own: its want goes to the API.
                let env = with_path(env(), "teama/lib", Ok(lib.copy("", HOST, "a/b")));
                let at = usize::from(!local_first) * 2;
                let wants = vec![want_in("teama/lib", "x.yml", at), want("x.yml", 1)];
                let fake = FakeModel::new(vec![]).wants(wants);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let id = |e| f.external(e, false).map(|o| o.id);
                assert!(id(&key).is_some());
                assert_eq!((id(&key), f.count()), (id(&address), 1));
                assert_eq!(rec(&f, &key), Some(Ok(text.into())));
                assert_eq!(fake.checked.load(Ordering::SeqCst), 1);
                assert_eq!(warnings(&diag), Vec::<String>::new());
            }
        }

        /// D478, D572: `ref: HEAD` is the API's and no ref the copy's, one
        /// address with two texts: each is checked, and has its own outcome.
        #[tokio::test]
        async fn phase_head_ref_and_copy_each_checked() {
            let head = External::Project {
                host: HOST.into(),
                project: "a/b".into(),
                git_ref: Some("HEAD".into()),
                file: "x.yml".into(),
            };
            let bad = || Err("could not be read (fake: the file does not parse)".to_owned());
            for (copy, api, head_at) in [
                ("l: 1\n", "!bad\n", 1),
                ("l: 1\n", "!bad\n", 0),
                ("!bad\n", "i: 1\n", 1),
                ("!bad\n", "i: 1\n", 0),
            ] {
                let lib = Checkout::new("head", &[("x.yml", copy)]);
                let (server, diag) = (serve(move |_| ok(api)).await, Arc::default());
                let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
                let fake = FakeModel::new(vec![]).wants(vec![
                    want("x.yml", 1 - head_at),
                    want_of("project:a/b@HEAD:x.yml", vec![head.clone()], head_at),
                ]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let want = |text: &str| match text {
                    "!bad\n" => bad(),
                    good => Ok(good.to_owned()),
                };
                let case = format!("{copy:?} {api:?} {head_at}");
                assert_eq!(rec(&f, &ext("x.yml")), Some(want(copy)), "{case}");
                assert_eq!(rec(&f, &head), Some(want(api)), "{case}");
                assert_eq!(fake.checked.load(Ordering::SeqCst), 2, "{case}");
                assert_eq!(warnings(&diag).len(), 1, "{case}");
            }
        }

        /// D655 (VD40): one `verbose` note per include and run names the copy
        /// or its `sources` entry, the ref that matched and the commit; no
        /// switch is on and nothing is requested (VD66).
        #[tokio::test]
        async fn phase_local_note_dir_ref_commit() {
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let lib = Checkout::new("note", &[("x.yml", "l: 1\n")]);
            let tagged = lib.0.commit(&[("x.yml", "v: 1\n")]);
            lib.0.tag("v1", &tagged);
            let v1 = External::Project {
                host: HOST.into(),
                project: "a/b".into(),
                git_ref: Some("v1".into()),
                file: "x.yml".into(),
            };
            let env = with_copies(offline(), vec![lib.copy("../lib", HOST, "a/b")]);
            let env = with_path(env, "teama/lib", Ok(lib.copy("", HOST, "teama/lib")));
            let wants = vec![
                want("x.yml", 0),
                want_of("project:a/b@v1:x.yml", vec![v1.clone()], 1),
                want_in("teama/lib", "x.yml", 2),
            ];
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            for _ in 0..2 {
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
                assert_eq!(rec(&f, &v1), Some(Ok("v: 1\n".into())));
            }
            assert!(paths(&server).await.is_empty());
            let main = format!("at refs/remotes/origin/HEAD ({})", head(&lib));
            let copy = "is read from the local copy ../lib";
            let entry = "is read from sources entry teama/lib (global config)";
            let notes = vec![
                format!("include project:a/b:x.yml {copy} {main}"),
                format!("include project:a/b@v1:x.yml {copy} at refs/tags/v1 ({tagged})"),
                format!("include project:teama/lib:x.yml {entry} {main}"),
            ];
            assert_eq!(notes_warnings(&diag), (notes, vec![]));
        }

        /// D645, VD54: a file of a copy that is too large, or not usable, is
        /// unreadable as an API read is: a warning, and no other source.
        #[tokio::test]
        async fn phase_local_unreadable_no_other_source() {
            let large = "x".repeat(crate::git::read_at::BLOB_CAP as usize + 1);
            let lib = Checkout::new("large", &[("x.yml", &large), ("y.yml", "!bad\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 1)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert!(paths(&server).await.is_empty());
            let why = [
                "could not be read (too large)",
                "could not be read (fake: the file does not parse)",
            ];
            for (file, why) in ["x.yml", "y.yml"].into_iter().zip(why) {
                assert_eq!(rec(&f, &ext(file)), Some(Err(why.into())));
            }
            let [x, y] = why;
            let warned = [
                format!("include project:a/b:x.yml {x}"),
                format!("include project:a/b:y.yml {y}"),
            ];
            assert_eq!(warnings(&diag), warned);
        }

        /// Every file below `dir`, with its bytes.
        fn bytes(dir: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
            let mut all = BTreeMap::new();
            for entry in std::fs::read_dir(dir).expect("a folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    all.extend(bytes(&path));
                } else {
                    let read = std::fs::read(&path).expect("a file");
                    all.insert(path, read);
                }
            }
            all
        }

        /// VD57, V §10: a read leaves the checkout as it was, `.git` included;
        /// the working tree is not what is read.
        #[tokio::test]
        async fn phase_local_bytes_unchanged() {
            let lib = Checkout::new("bytes", &[("x.yml", "l: 1\n")]);
            lib.0.working_file("x.yml", "edited: 1\n");
            std::fs::write(lib.0.git_dir().join("index"), "not an index").unwrap();
            lib.0.pack_refs();
            let before = bytes(lib.0.root());
            assert!(before.len() > 5, "{:?}", before.keys());
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(offline(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 1)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
            assert_eq!(bytes(lib.0.root()), before);
        }

        /// A [`Via::Local`] address passed no host test: without its copy
        /// nothing is sent (D687).
        #[test]
        fn first_read_local_without_copy_sends_nothing() {
            let env = ProjectEnv {
                api_includes: true,
                ..check_env()
            };
            let a = crate::follow::admit(&env, &ext("x.yml")).expect("admitted");
            assert!(first_read(&env, &a, Via::Local, None).is_none());
            // The routes that admit an address send it.
            for via in [Via::Api, Via::Url] {
                let read = first_read(&env, &a, via, None);
                assert!(matches!(read, Some(Read::Request { .. })), "{via:?}");
            }
        }

        // `check-upstream` (VD58, D670): `lib` is a stale copy of `a/b` or
        // `teama/lib` with `l: 1`, GitLab serves `i: 1`.

        /// `offline()` with `check-upstream` on and `HOST` allowed.
        fn check_env() -> ProjectEnv {
            let mut env = ProjectEnv {
                check_upstream: true,
                ..offline()
            };
            env.remote_reads.hosts.insert(HOST.into(), None);
            env
        }

        /// `teama/ci-lib@HEAD`-like lines: what was read of `project`, and
        /// what is said of GitLab.
        fn copy_line(project: &str, commit: &str, says: &str) -> String {
            format!("{project}@HEAD: read from the local copy at {commit}; GitLab {says}")
        }

        /// VD58: a file that a copy has at a branch is asked of GitLab, and
        /// GitLab's text is the file's; nothing is said.
        #[tokio::test]
        async fn phase_upstream_text_wins() {
            let lib = Checkout::new("up-wins", &[("x.yml", "l: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("i: 1\n".into())));
            assert_eq!(paths(&server).await, [files_api("a%2Fb", "x.yml")]);
            assert_eq!(notes_warnings(&diag), (vec![], vec![]));
        }

        /// VD66: with the switch off, no request, though the host is allowed.
        #[tokio::test]
        async fn phase_upstream_off_no_request() {
            let lib = Checkout::new("up-off", &[("x.yml", "l: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            for api_includes in [false, true] {
                let mut env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                (env.check_upstream, env.api_includes) = (false, api_includes);
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
            }
            assert!(paths(&server).await.is_empty());
        }

        /// D671: a tag of the copy and a commit id are read from it; the
        /// branch beside them is asked.
        #[tokio::test]
        async fn phase_upstream_tag_sha_no_request() {
            let lib = at_v1("up-tag", &[("x.yml", "l: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let commit = head(&lib);
            let refs = ["v1", commit.as_str(), "main"];
            let wants = (refs.iter().enumerate())
                .map(|(i, r)| want_of(&format!("a/b@{r}"), vec![at_ref(r, "x.yml")], i));
            let fake = FakeModel::new(vec![]).wants(wants.collect());
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            for (r, text) in refs.into_iter().zip(["l: 1\n", "l: 1\n", "i: 1\n"]) {
                assert_eq!(rec(&f, &at_ref(r, "x.yml")), Some(Ok(text.into())), "{r}");
            }
            let reqs = server.received_requests().await.expect("recorded");
            let asked: Vec<_> = reqs.iter().map(|r| r.url.query()).collect();
            assert_eq!(asked, [Some("ref=main")]);
            assert_eq!(warnings(&diag), Vec::<String>::new());
        }

        /// VD59 rev. 5, row 74: the copy of a `sources` path is checked at its
        /// origin's host, for its origin's project; the include's host is not
        /// asked.
        #[tokio::test]
        async fn phase_upstream_asks_origin_host_only() {
            let lib = Checkout::new("up-origin", &[("x.yml", "l: 1\n")]);
            let (include, origin) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("o: 1\n")).await);
            let diag = Arc::default();
            let mut env = check_env();
            env.gitlab_hosts = vec![MIRROR.into()];
            env.remote_reads.hosts.insert(MIRROR.into(), None);
            let env = with_path(env, "teama/lib", Ok(lib.copy("", MIRROR, "TeamA/Lib")));
            let fake = FakeModel::new(vec![]).wants(vec![want_in("teama/lib", "x.yml", 0)]);
            let (ctx, files) = (ctx2(&include, &origin, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert!(paths(&include).await.is_empty());
            assert_eq!(paths(&origin).await, [files_api("TeamA%2FLib", "x.yml")]);
            let e = of("teama/lib", "x.yml");
            assert_eq!(rec(&f, &e), Some(Ok("o: 1\n".into())));
            assert_eq!(notes_warnings(&diag), (vec![], vec![]));
        }

        /// D672, D676 (VD71): a host that may not be asked: no request, the
        /// copy's text, and one note says why, no warning; what a followed
        /// file includes gets none (D655 rev. 2).
        #[tokio::test]
        async fn phase_upstream_refused_note() {
            let nested = "include: project:teama/shared:z.yml\n";
            let lib = Checkout::new("up-refused", &[("x.yml", nested)]);
            let shared = Checkout::new("up-refused-2", &[("z.yml", "s: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let copies = vec![
                lib.copy("lib", HOST, "a/b"),
                shared.copy("shared", HOST, "teama/shared"),
            ];
            let mut env = with_copies(check_env(), copies);
            env.remote_reads.hosts.clear();
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert!(paths(&server).await.is_empty());
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok(nested.into())));
            let z = of("teama/shared", "z.yml");
            assert_eq!(nested_rec(&f, &z), Some(Ok("s: 1\n".into())));
            let why = format!("was not asked (remote reads to {HOST} are not allowed)");
            let notes = vec![
                copy_line("a/b", &head(&lib), &why),
                read_note(&label("x.yml"), &format!("lib {MAIN}"), &head(&lib)),
            ];
            assert_eq!(notes_warnings(&diag), (notes, vec![]));
        }

        /// V §6.1: a `sources` URL that is used is not this switch's: one
        /// request, to its host, though a copy has the file; passed over, it
        /// leaves the include to the copy, which is checked at its origin.
        #[tokio::test]
        async fn phase_upstream_url_entry_unaffected() {
            let lib = Checkout::new("up-url", &[("x.yml", "l: 1\n")]);
            for api_sources in [true, false] {
                let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
                let diag = Arc::default();
                let env = ProjectEnv {
                    api_sources,
                    api_includes: false,
                    check_upstream: true,
                    ..url_env()
                };
                let env = with_copies(env, vec![lib.copy("lib", HOST, "a/b")]);
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                let (ctx, files) = (ctx2(&include, &url, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let (text, to_url, to_origin, notes) = if api_sources {
                    (
                        "u: 1\n",
                        vec![files_api("m%2Flib", "x.yml")],
                        vec![],
                        vec![],
                    )
                } else {
                    let notes = vec![passed_over("api-sources = false")];
                    ("i: 1\n", vec![], vec![files_api("a%2Fb", "x.yml")], notes)
                };
                assert_eq!(rec(&f, &ext("x.yml")), Some(Ok(text.into())));
                assert_eq!(paths(&url).await, to_url);
                assert_eq!(paths(&include).await, to_origin);
                assert_eq!(notes_warnings(&diag), (notes, vec![]));
            }
        }

        /// Property (VD66, P §9.8, D685): with `api-includes` off, GitLab is
        /// asked iff the switch is on and a copy has the file, with at most
        /// 1 MiB; a larger one stays unreadable, as with the switch off.
        #[tokio::test]
        async fn phase_upstream_requests_iff_copy_has_file() {
            let large = "x".repeat(crate::git::read_at::BLOB_CAP as usize + 1);
            for case in ["has", "large", "no file", "no ref", "unusable", "no copy"] {
                let file = if case == "no file" { "y.yml" } else { "x.yml" };
                let text = if case == "large" { &large } else { "l: 1\n" };
                let lib = Checkout::new("up-iff", &[(file, text)]);
                if case == "unusable" {
                    lib.0.config("extensions.refStorage", "reftable");
                }
                let git_ref = if case == "no ref" { "gone" } else { "main" };
                let e = at_ref(git_ref, "x.yml");
                for on in [false, true] {
                    let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
                    let copies = (case != "no copy").then(|| lib.copy("lib", HOST, "a/b"));
                    let mut env = with_copies(check_env(), copies.into_iter().collect());
                    env.check_upstream = on;
                    let fake = FakeModel::new(vec![]).wants(vec![want_of("x", vec![e.clone()], 0)]);
                    let (ctx, files) = (ctx(&server, &diag), files());
                    let f = run(&fake, &ctx, &env, &files).await;
                    let requests = paths(&server).await.len();
                    assert_eq!(requests, usize::from(on && case == "has"), "{case} {on}");
                    let got = rec(&f, &e).expect("recorded");
                    match case {
                        "has" => assert_eq!(got.as_deref(), Ok(["l: 1\n", "i: 1\n"][on as usize])),
                        "large" => assert_eq!(got, Err("could not be read (too large)".into())),
                        _ => assert!(got.is_err_and(|t| t.starts_with(NOTE_PREFIX)), "{case}"),
                    }
                }
            }
        }

        /// A `Ctx` reading `HOST` at `base`, with `GITLAB_TOKEN` or without.
        fn ctx_at(base: String, token: bool, diag: &Arc<Diagnostics>) -> Ctx {
            let mut env = ResolverEnv::default();
            env.gitlab.primary = HOST.into();
            env.gitlab.global_config = Some(CONFIG.into());
            env.gitlab.gitlab_token = token.then(|| "pt".into());
            env.base_urls.gitlab.insert(HOST.into(), base);
            Ctx::new(UpdatePolicy::for_tests(), 0, env).with_diagnostics(Arc::clone(diag))
        }

        /// VD58, VD76, D674, D675: whatever is not a text falls back to the
        /// copy, one request, and one line says why: a warning, but a note
        /// after a 3xx, which is not followed, and after a 401, 403 or 404
        /// without a credential. The same through a `sources` path: its entry
        /// is not passed over.
        #[tokio::test]
        async fn phase_upstream_failure_reads_copy() {
            let lib = Checkout::new("up-fails", &[("x.yml", "l: 1\n")]);
            let target = serve(|_| ok("t: 1\n")).await;
            let moved = format!("{}{}", target.uri(), files_api("9", "x.yml"));
            let bind = |code: u16| format!("HTTP {code}; bind it in {CONFIG}");
            let mut rows = vec![
                (status(500), false, "HTTP 500".to_owned(), true),
                (
                    ok("a".repeat((1 << 20) + 1)),
                    false,
                    "too large".into(),
                    true,
                ),
                (
                    status(200).set_body_bytes(vec![0xff]),
                    false,
                    "not UTF-8".into(),
                    true,
                ),
                (
                    status(301).insert_header("Location", moved.as_str()),
                    false,
                    "project moved".into(),
                    false,
                ),
            ];
            for code in [401, 403, 404] {
                rows.push((status(code), true, format!("HTTP {code}"), true));
                rows.push((status(code), false, bind(code), false));
            }
            for (answer, token, msg, warns) in rows {
                for by_path in [false, true] {
                    let case = format!("{msg} {token} {by_path}");
                    let answer = answer.clone();
                    let (server, diag) = (serve(move |_| answer.clone()).await, Arc::default());
                    let (env, from) = if by_path {
                        let copy = Ok(lib.copy("", HOST, "a/b"));
                        let from = "is read from sources entry a/b (global config)";
                        (with_path(check_env(), "a/b", copy), from)
                    } else {
                        let copies = vec![lib.copy("lib", HOST, "a/b")];
                        let from = "is read from the local copy lib";
                        (with_copies(check_env(), copies), from)
                    };
                    let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                    let (ctx, files) = (ctx_at(server.uri(), token, &diag), files());
                    let f = run(&fake, &ctx, &env, &files).await;
                    assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())), "{case}");
                    let asked = paths(&server).await;
                    assert_eq!(asked, [files_api("a%2Fb", "x.yml")], "{case}");
                    let commit = head(&lib);
                    let line = copy_line("a/b", &commit, &format!("could not be asked ({msg})"));
                    let read = format!("include {} {from} {MAIN} ({commit})", label("x.yml"));
                    let want = if warns {
                        (vec![read], vec![line])
                    } else {
                        (vec![line, read], vec![])
                    };
                    assert_eq!(notes_warnings(&diag), want, "{case}");
                }
            }
            assert!(paths(&target).await.is_empty(), "no redirect followed");
        }

        /// D578: when GitLab cannot be reached, the line has the error's
        /// class, not the request's URL.
        #[tokio::test]
        async fn phase_upstream_transport_names_no_url() {
            let lib = Checkout::new("up-refuses", &[("x.yml", "l: 1\n")]);
            let diag = Arc::default();
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let ctx = ctx_at("http://127.0.0.1:9".into(), false, &diag);
            let files = files();
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
            let says = "could not be asked (error sending request)";
            let line = copy_line("a/b", &head(&lib), says);
            assert_eq!(warnings(&diag), [line]);
        }

        /// D673: the line names the project, the ref and the commit, not the
        /// file: three files of one project and ref give one.
        #[tokio::test]
        async fn phase_upstream_line_once() {
            let names = ["x.yml", "y.yml", "z.yml"];
            let lib = Checkout::new("up-once", &names.map(|n| (n, "l: 1\n")));
            let (server, diag) = (serve(|_| status(500)).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let wants = (names.iter().enumerate()).map(|(i, n)| want(n, i));
            let fake = FakeModel::new(vec![]).wants(wants.collect());
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            for n in names {
                assert_eq!(rec(&f, &ext(n)), Some(Ok("l: 1\n".into())));
            }
            assert_eq!(paths(&server).await.len(), 3);
            let line = copy_line("a/b", &head(&lib), "could not be asked (HTTP 500)");
            assert_eq!(warnings(&diag), [line]);
        }

        /// D676: a copy that gave no text was not read, so no line says that
        /// it was, whether GitLab was asked or not; the include says why.
        #[tokio::test]
        async fn phase_upstream_copy_unreadable() {
            let lib = Checkout::new("up-bytes", &[("y.yml", "l: 1\n")]);
            let blob = lib.0.blob([0xff]);
            let tree = lib.0.tree(&[("x.yml", Mode::File, &blob)]);
            lib.0.remote_ref("main", &lib.0.commit_tree(&tree));
            for allowed in [true, false] {
                let (server, diag) = (serve(|_| status(500)).await, Arc::default());
                let mut env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                if !allowed {
                    env.remote_reads.hosts.clear();
                }
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let why = "could not be read (not UTF-8)";
                assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.into())));
                assert_eq!(paths(&server).await.len(), usize::from(allowed));
                let warned = vec![format!("include {} {why}", label("x.yml"))];
                assert_eq!(notes_warnings(&diag), (vec![], warned));
            }
        }

        /// D676: the copy is read only once GitLab gave no text.
        #[tokio::test]
        async fn phase_upstream_copy_read_only_on_failure() {
            let lib = Checkout::new("up-late", &[("x.yml", "l: 1\n")]);
            for (code, reads) in [(200, 0), (500, 1)] {
                let (server, diag) = (serve(move |_| status(code)).await, Arc::default());
                let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                assert!(rec(&f, &ext("x.yml")).is_some_and(|t| t.is_ok()));
                assert_eq!(ctx.local.reads.get(), reads, "{code}");
            }
        }

        /// U7, D677 (VD45): a request and the copy read after it share a slot:
        /// of 160 files that GitLab does not give, 150 are asked for and read
        /// from the copy, and one warning is about the limit.
        #[tokio::test]
        async fn phase_upstream_one_slot() {
            let names: Vec<_> = (0..160).map(|i| format!("f{i:03}.yml")).collect();
            let tree: Vec<_> = names.iter().map(|n| (n.as_str(), "l: 1\n")).collect();
            let lib = Checkout::new("up-slots", &tree);
            let (server, diag) = (serve(|_| status(500)).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(many(160));
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(paths(&server).await.len(), 150);
            let read = records(&f).into_iter();
            let read = read.filter(|(_, _, t)| t.as_deref() == Ok("l: 1\n"));
            assert_eq!((read.count(), f.count()), (150, 150));
            let line = copy_line("a/b", &head(&lib), "could not be asked (HTTP 500)");
            let limit = limit_summary(10, &label("f150.yml"));
            assert_eq!(warnings(&diag), [line, limit]);
        }

        /// U7 (VD43, D478): one request per address and run, failures too, and
        /// one line: a second pass repeats neither.
        #[tokio::test]
        async fn phase_upstream_memo_two_passes() {
            let lib = Checkout::new("up-memo", &[("x.yml", "l: 1\n"), ("y.yml", "l: 1\n")]);
            let answer = |f: &str| status(if f == "x.yml" { 500 } else { 200 });
            let (server, diag) = (serve(answer).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let wants = vec![want("x.yml", 0), want("y.yml", 1)];
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            for _ in 0..2 {
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
                assert_eq!(rec(&f, &ext("y.yml")), Some(Ok(String::new())));
            }
            assert_eq!(paths(&server).await.len(), 2);
            let line = copy_line("a/b", &head(&lib), "could not be asked (HTTP 500)");
            assert_eq!(warnings(&diag), [line]);
        }

        /// D677, D478: one address asked through the check and through
        /// `api-includes` is one request and one followed file.
        #[tokio::test]
        async fn phase_upstream_and_api_one_file() {
            let lib = Checkout::new("up-one", &[("x.yml", "l: 1\n")]);
            let (key, address) = (of("teama/lib", "x.yml"), ext("x.yml"));
            for at in [0, 2] {
                let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
                // `a/b` is no copy of its own: its want goes to the API.
                let env = ProjectEnv {
                    api_includes: true,
                    ..check_env()
                };
                let env = with_path(env, "teama/lib", Ok(lib.copy("", HOST, "a/b")));
                let wants = vec![want_in("teama/lib", "x.yml", at), want("x.yml", 1)];
                let fake = FakeModel::new(vec![]).wants(wants);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!(paths(&server).await, [files_api("a%2Fb", "x.yml")]);
                for e in [&key, &address] {
                    assert_eq!(rec(&f, e), Some(Ok("i: 1\n".into())));
                }
                assert_eq!(f.count(), 1);
                assert_eq!(fake.checked.load(Ordering::SeqCst), 1);
                assert_eq!(notes_warnings(&diag), (vec![], vec![]));
            }
        }

        /// D677: GitLab would refuse the file it gave, too, so a text that is
        /// not usable is not replaced by the copy's; it does not stand for the
        /// copy's text either, which is checked on its own.
        #[tokio::test]
        async fn phase_upstream_checked_per_text() {
            for (copy, api, given, text) in [
                ("l: 1\n", "!bad\n", 200, None),
                ("!bad\n", "i: 1\n", 200, Some("i: 1\n")),
                ("!bad\n", "i: 1\n", 500, None),
            ] {
                let lib = Checkout::new("up-bad", &[("x.yml", copy)]);
                let answer = move |_: &str| status(given).set_body_string(api);
                let (server, diag) = (serve(answer).await, Arc::default());
                let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                let w = want("x.yml", 0);
                let fake = FakeModel::new(vec![]).wants(vec![w]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let bad = "could not be read (fake: the file does not parse)";
                let want = text.map(str::to_owned).ok_or(bad.to_owned());
                let case = format!("{copy:?} {api:?} {given}");
                assert_eq!(rec(&f, &ext("x.yml")), Some(want.clone()), "{case}");
                assert_eq!(fake.checked.load(Ordering::SeqCst), 1, "{case}");
                let mut lines = Vec::new();
                if given == 500 {
                    let says = "could not be asked (HTTP 500)";
                    lines.push(copy_line("a/b", &head(&lib), says));
                }
                lines.extend(
                    want.err()
                        .map(|why| format!("include {} {why}", label("x.yml"))),
                );
                assert_eq!(warnings(&diag), lines, "{case}");
            }
        }

        /// VD43: neither the order of the wants nor that of the answers changes
        /// a record or a line, whatever each answer is.
        #[tokio::test]
        async fn phase_upstream_order_independent() {
            let names: Vec<_> = (0..12).map(|i| format!("f{i:03}.yml")).collect();
            let tree: Vec<_> = names.iter().map(|n| (n.as_str(), "l: 1\n")).collect();
            let lib = Checkout::new("up-order", &tree);
            let answer = |f: &str| match f.as_bytes()[3] % 4 {
                0 => ok("i: 1\n"),
                1 => status(500),
                2 => status(404),
                _ => ok("!bad\n"),
            };
            let mut outcomes = Vec::new();
            for (slow, turn) in [("f000.yml", 0), ("f011.yml", 5), ("f005.yml", 7)] {
                let server = serve(move |f| match f == slow {
                    true => answer(f).set_delay(Duration::from_millis(300)),
                    false => answer(f),
                })
                .await;
                let diag = Arc::default();
                let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                let mut wants = many(12);
                wants.rotate_left(turn);
                let fake = FakeModel::new(vec![]).wants(wants);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                outcomes.push((records(&f), notes_warnings(&diag)));
            }
            assert_eq!(outcomes[0].0.len(), 12);
            // One note (404) and one read note per copy read; one warning for
            // the 500s and one per file that does not parse.
            let (notes, warned) = &outcomes[0].1;
            assert_eq!((notes.len(), warned.len()), (1 + 6, 1 + 2));
            assert_eq!(outcomes[0], outcomes[1]);
            assert_eq!(outcomes[0], outcomes[2]);
        }

        // Includes of a file read from a copy (D652).

        const MAIN: &str = "at refs/remotes/origin/HEAD";

        /// D652 (V §6.1 "fetched the same way"): what a file read from a copy
        /// includes from its own project and ref is read from that copy, at
        /// any depth, though one before it in source order has the file too;
        /// what the copy lacks goes through the source order.
        #[tokio::test]
        async fn phase_nested_local_same_copy() {
            let nested = "include: y.yml\ninclude: z.yml\ninclude: w.yml\n";
            let app = Checkout::new(
                "same-app",
                &[
                    ("y.yml", "app: y\n"),
                    ("v.yml", "app: v\n"),
                    ("z.yml", "app: z\n"),
                ],
            );
            let lib = Checkout::new(
                "same-lib",
                &[
                    ("x.yml", nested),
                    ("y.yml", "include: either:gone.yml,v.yml\n"),
                    ("v.yml", "lib: v\n"),
                ],
            );
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let copies = vec![app.copy("app", HOST, "a/b"), lib.copy("lib", HOST, "a/b")];
            let env = with_copies(offline(), copies);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let why = "is not read (local copy app has no file w.yml at \
                       refs/remotes/origin/HEAD; api-includes = false)";
            for (file, text) in [
                ("y.yml", Ok("include: either:gone.yml,v.yml\n".into())),
                ("v.yml", Ok("lib: v\n".into())),
                ("z.yml", Ok("app: z\n".into())),
                ("w.yml", Err(why.into())),
            ] {
                assert_eq!(nested_rec(&f, &ext(file)), Some(text), "{file}");
            }
            assert_eq!(nested_rec(&f, &ext("gone.yml")), None);
            assert!(paths(&server).await.is_empty());
            let note = read_note(&label("x.yml"), &format!("lib {MAIN}"), &head(&lib));
            assert_eq!(notes_warnings(&diag), (vec![note], vec![]));
        }

        /// D652 (as D477 for a URL): what the includer's copy has is read from
        /// it before the entry that serves the project's nested includes; only
        /// what the copy does not have is asked of the entry's URL.
        #[tokio::test]
        async fn phase_nested_local_same_copy_beats_used_url() {
            use crate::follow::{Slot, Source, SourceEntry};
            let nested = "include: y.yml\ninclude: w.yml\n";
            let lib = Checkout::new("beats-url", &[("x.yml", nested), ("y.yml", "lib: y\n")]);
            let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(|_| ok("u: 1\n")).await);
            let diag = Arc::default();
            // The run file's entry names a host whose reads are not allowed:
            // its include goes to the copy.
            let project = ProjectPath::parse("a/b").expect("path");
            let entry = |host: &str, layer| SourceEntry {
                key: "a/b".into(),
                layer,
                source: Source::GitLab {
                    host: host.into(),
                    project: ProjectPath::parse("m/lib").expect("path"),
                },
            };
            let mut env = ProjectEnv {
                sources: Default::default(),
                ..url_env()
            };
            env.gitlab_hosts.push(EVIL.into());
            let (repo, trusted) = (entry(EVIL, "repository"), entry(MIRROR, "global"));
            env.sources.insert(Slot::Repo, &project, repo);
            env.sources.insert(Slot::Trusted, &project, trusted);
            let env = with_copies(env, vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx2(&include, &url, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok(nested.into())));
            assert_eq!(nested_rec(&f, &ext("y.yml")), Some(Ok("lib: y\n".into())));
            assert_eq!(nested_rec(&f, &ext("w.yml")), Some(Ok("u: 1\n".into())));
            assert!(paths(&include).await.is_empty());
            assert_eq!(paths(&url).await, [files_api("m%2Flib", "w.yml")]);
        }

        /// D652, D645: a file its includer's copy has but that is too large
        /// ends the route there: no other source.
        #[tokio::test]
        async fn phase_nested_same_copy_too_large() {
            let large = "x".repeat(crate::git::read_at::BLOB_CAP as usize + 1);
            let app = Checkout::new("small-app", &[("y.yml", "app: y\n")]);
            let tree = [("x.yml", "include: y.yml\n"), ("y.yml", large.as_str())];
            let lib = Checkout::new("large-lib", &tree);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let copies = vec![app.copy("app", HOST, "a/b"), lib.copy("lib", HOST, "a/b")];
            let env = with_copies(env(), copies);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let why = "could not be read (too large)";
            assert_eq!(nested_rec(&f, &ext("y.yml")), Some(Err(why.into())));
            assert!(paths(&server).await.is_empty());
            assert_eq!(
                warnings(&diag),
                [format!("include project:a/b:y.yml {why}")]
            );
        }

        /// D655, R8.3-1: the note of an include read from the copy of a
        /// `sources` path names the entry, never the folder; what the copy's
        /// files include is read from it at every depth.
        #[tokio::test]
        async fn phase_nested_same_copy_names_entry() {
            let tree = [
                ("x.yml", "include: y.yml\n"),
                ("y.yml", "include: z.yml\n"),
                ("z.yml", "l: 1\n"),
            ];
            let lib = Checkout::new("same-entry", &tree);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_path(offline(), "a/b", Ok(lib.copy("", HOST, "a/b")));
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(nested_rec(&f, &ext("z.yml")), Some(Ok("l: 1\n".into())));
            let from = "is read from sources entry a/b (global config)";
            let note = format!("include project:a/b:x.yml {from} {MAIN} ({})", head(&lib));
            assert_eq!(notes_warnings(&diag), (vec![note], vec![]));
        }

        /// D652, row 74: another project's file is looked for by origin: in
        /// the copy whose origin is that project on the file host, which is
        /// the origin host of the includer's copy.
        #[tokio::test]
        async fn phase_nested_project_other_copy_by_origin() {
            // The includer's copy has a z.yml of its own.
            let nested = "include: project:teama/shared:z.yml\n";
            let lib = Checkout::new("origin-lib", &[("x.yml", nested), ("z.yml", "lib: 1\n")]);
            let other = Checkout::new("origin-other", &[("z.yml", "other: 1\n")]);
            let shared = Checkout::new("origin-shared", &[("z.yml", "shared: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let copies = vec![
                other.copy("other", HOST, "teama/shared"),
                shared.copy("shared", MIRROR, "TeamA/Shared"),
            ];
            let env = with_copies(offline(), copies);
            let env = with_path(env, "teama/lib", Ok(lib.copy("", MIRROR, "teama/lib")));
            let fake = FakeModel::new(vec![]).wants(vec![want_in("teama/lib", "x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let z = External::Project {
                host: MIRROR.into(),
                project: "teama/shared".into(),
                git_ref: None,
                file: "z.yml".into(),
            };
            assert_eq!(nested_rec(&f, &z), Some(Ok("shared: 1\n".into())));
            assert!(paths(&server).await.is_empty());
            let from = "is read from sources entry teama/lib (global config)";
            let note = format!(
                "include project:teama/lib:x.yml {from} {MAIN} ({})",
                head(&lib)
            );
            assert_eq!(notes_warnings(&diag), (vec![note], vec![]));
        }

        /// D655 rev. 2 (VD62, D563): an include that a followed file writes has
        /// no read note: its label is that file's text, which no request
        /// carried. Its record stands.
        #[tokio::test]
        async fn phase_nested_read_has_no_note() {
            let hostile = "glpat-secret\u{1b}[31m\u{202e}.yml";
            let nested = format!("include: {hostile}\n");
            let tree = [("x.yml", nested.as_str()), (hostile, "l: 1\n")];
            let lib = Checkout::new("nested-label", &tree);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(offline(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(nested_rec(&f, &ext(hostile)), Some(Ok("l: 1\n".into())));
            let all = diag.take();
            let printed: String = all.iter().map(crate::diag::line).collect();
            let note = read_note(&label("x.yml"), &format!("lib {MAIN}"), &head(&lib));
            assert_eq!(printed, format!("pin-toolkit: note: {note}\n"));
        }

        // Components (D660): one want, two template paths at one version.

        const TEMPLATES: [&str; 2] = ["templates/build.yml", "templates/build/template.yml"];

        fn template(i: usize) -> External {
            at_ref("v1", TEMPLATES[i])
        }

        /// `file` of `a/b` on `HOST` at `git_ref`.
        fn at_ref(git_ref: &str, file: &str) -> External {
            External::Project {
                host: HOST.into(),
                project: "a/b".into(),
                git_ref: Some(git_ref.into()),
                file: file.into(),
            }
        }

        const BUILD: &str = "gitlab.example.com/a/b/build@v1";

        /// The model whose one want is the component `build` of `a/b`.
        fn component() -> FakeModel {
            let both = vec![template(0), template(1)];
            FakeModel::new(vec![]).wants(vec![want_of(BUILD, both, 0)])
        }

        /// The Files API requests for template `i` of `project`.
        fn asked(project: &str, i: usize) -> String {
            files_api(project, &TEMPLATES[i].replace('/', "%2F"))
        }

        /// Whether the requested file is the first template.
        fn is_first(file: &str) -> bool {
            file == "templates%2Fbuild.yml"
        }

        /// A checkout with `files` at the tag `v1`.
        fn at_v1(tag: &str, files: &[(&str, &str)]) -> Checkout {
            let c = Checkout::new(tag, files);
            c.0.tag("v1", &head(&c));
            c
        }

        fn read_note(include: &str, from: &str, commit: &str) -> String {
            format!("include {include} is read from the local copy {from} ({commit})")
        }

        // Includes of a file that was checked, and components (D678, D679).

        /// D678 (V §6.1 "fetched the same way"): what GitLab's version of a
        /// file includes is looked for in the same copy, then asked too.
        #[tokio::test]
        async fn phase_upstream_nested_same_copy_checked() {
            let app = Checkout::new("up-nest-app", &[("y.yml", "app: y\n")]);
            let lib = Checkout::new("up-nest", &[("x.yml", "l: 1\n"), ("y.yml", "l: 2\n")]);
            let answer = |f: &str| match f {
                "x.yml" => ok("include: y.yml\n"),
                _ => status(500),
            };
            let (server, diag) = (serve(answer).await, Arc::default());
            // `app` is no copy of the lib's files by the entry's name.
            let env = with_copies(check_env(), vec![app.copy("app", HOST, "a/b")]);
            let env = with_path(env, "teama/lib", Ok(lib.copy("", HOST, "a/b")));
            let fake = FakeModel::new(vec![]).wants(vec![want_in("teama/lib", "x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let asked = [files_api("a%2Fb", "x.yml"), files_api("a%2Fb", "y.yml")];
            assert_eq!(paths(&server).await, asked);
            assert_eq!(nested_rec(&f, &ext("y.yml")), Some(Ok("l: 2\n".into())));
            let line = copy_line("a/b", &head(&lib), "could not be asked (HTTP 500)");
            assert_eq!(notes_warnings(&diag), (vec![], vec![line]));
        }

        /// D678 (P §9.8): a file that only GitLab's version includes and no
        /// copy has is `api-includes`' job; the reason names it.
        #[tokio::test]
        async fn phase_upstream_nested_new_file_needs_api_includes() {
            let lib = Checkout::new("up-new", &[("x.yml", "l: 1\n")]);
            for api_includes in [false, true] {
                let answer = |f: &str| match f {
                    "x.yml" => ok("include: new.yml\n"),
                    _ => ok("i: 1\n"),
                };
                let (server, diag) = (serve(answer).await, Arc::default());
                let mut env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
                env.api_includes = api_includes;
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&fake, &ctx, &env, &files).await;
                let why = "is not read (local copy lib has no file new.yml at \
                           refs/remotes/origin/HEAD; api-includes = false)";
                let (new, requests) = if api_includes {
                    (Ok("i: 1\n".to_owned()), 2)
                } else {
                    (Err(why.to_owned()), 1)
                };
                assert_eq!(nested_rec(&f, &ext("new.yml")), Some(new));
                assert_eq!(paths(&server).await.len(), requests);
                assert_eq!(notes_warnings(&diag), (vec![], vec![]));
            }
        }

        /// D679: of a component's two templates the one that the copy has is
        /// asked, and no other.
        #[tokio::test]
        async fn phase_upstream_component_asks_found_template() {
            let lib = Checkout::new("up-second", &[(TEMPLATES[1], "l: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let both = TEMPLATES.map(|t| at_ref("main", t));
            let wants = vec![want_of("build@main", both.to_vec(), 0)];
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(paths(&server).await, [asked("a%2Fb", 1)]);
            assert_eq!(rec(&f, &both[0]), None);
            assert_eq!(rec(&f, &both[1]), Some(Ok("i: 1\n".into())));
        }

        /// D679, D675: a 404 for the template that the copy has falls back to
        /// the copy; the other one is not asked, in the copy or at GitLab.
        #[tokio::test]
        async fn phase_upstream_component_404_reads_copy() {
            let lib = Checkout::new(
                "up-404",
                &[(TEMPLATES[0], "l: 0\n"), (TEMPLATES[1], "l: 1\n")],
            );
            let answer = |f: &str| match is_first(f) {
                true => status(404),
                false => ok("i: 1\n"),
            };
            let (server, diag) = (serve(answer).await, Arc::default());
            let env = with_copies(check_env(), vec![lib.copy("lib", HOST, "a/b")]);
            let both = TEMPLATES.map(|t| at_ref("main", t));
            let wants = vec![want_of("build@main", both.to_vec(), 0)];
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx_at(server.uri(), true, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(paths(&server).await, [asked("a%2Fb", 0)]);
            assert_eq!(rec(&f, &both[0]), Some(Ok("l: 0\n".into())));
            assert_eq!(rec(&f, &both[1]), None);
            let read = "read from the local copy at";
            let commit = head(&lib);
            let line = format!("a/b@main: {read} {commit}; GitLab could not be asked (HTTP 404)");
            assert_eq!(warnings(&diag), [line]);
        }

        /// D660 (VD39): a component whose second template path only is in the
        /// copy is read from it, with no switch on.
        #[tokio::test]
        async fn phase_component_second_template_local() {
            let lib = at_v1("second", &[(TEMPLATES[1], "l: 1\n")]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(offline(), vec![lib.copy("lib", HOST, "a/b")]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&component(), &ctx, &env, &files).await;
            assert_eq!(rec(&f, &template(1)), Some(Ok("l: 1\n".into())));
            assert_eq!(rec(&f, &template(0)), None);
            assert!(paths(&server).await.is_empty());
            let note = read_note(BUILD, "lib at refs/tags/v1", &head(&lib));
            assert_eq!(notes_warnings(&diag), (vec![note], vec![]));
        }

        /// D660: the API is asked, in the order of the paths, only when no
        /// copy has any of them.
        #[tokio::test]
        async fn phase_component_api_only_after_local_misses() {
            let without = at_v1("neither", &[("x.yml", "l: 1\n")]);
            let with = at_v1("has-second", &[(TEMPLATES[1], "l: 1\n")]);
            for (lib, text, requests) in [
                (
                    &without,
                    "i: 1\n",
                    vec![asked("a%2Fb", 0), asked("a%2Fb", 1)],
                ),
                (&with, "l: 1\n", vec![]),
            ] {
                let api = |f: &str| {
                    if is_first(f) {
                        status(404)
                    } else {
                        ok("i: 1\n")
                    }
                };
                let (server, diag) = (serve(api).await, Arc::default());
                let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
                let (ctx, files) = (ctx(&server, &diag), files());
                let f = run(&component(), &ctx, &env, &files).await;
                assert_eq!(paths(&server).await, requests);
                assert_eq!(rec(&f, &template(1)), Some(Ok(text.into())));
                assert_eq!(warnings(&diag), Vec::<String>::new());
            }
        }

        /// D654, D660: `<local>` is the miss of the first path, whichever
        /// request the include ends at.
        #[tokio::test]
        async fn phase_component_local_reason() {
            let lib = at_v1("reason", &[("x.yml", "l: 1\n")]);
            let api = |f: &str| status(if is_first(f) { 404 } else { 301 });
            let (server, diag) = (serve(api).await, Arc::default());
            let (ctx, files) = (ctx(&server, &diag), files());
            for (env, ends, at) in [
                (offline(), "api-includes = false", 0),
                (env(), "project moved", 1),
            ] {
                let env = with_copies(env, vec![lib.copy("lib", HOST, "a/b")]);
                let f = run(&component(), &ctx, &env, &files).await;
                let miss = "local copy lib has no file templates/build.yml at v1";
                let why = format!("is not read ({miss}; {ends})");
                assert_eq!(rec(&f, &template(at)), Some(Err(why)));
                assert_eq!(f.count(), at + 1);
            }
            assert_eq!(paths(&server).await.len(), 2);
            assert_eq!(notes_warnings(&diag), (vec![], vec![]));
        }

        /// Property (D660): a want of up to three alternatives is read from
        /// the copy at the first one the copy has, with the API on and no
        /// request; a want the copy has nothing of asks for each in order.
        #[tokio::test]
        async fn phase_component_local_hit_no_request() {
            let names = ["t0.yml", "t1.yml", "t2.yml"];
            let lib = Checkout::new("hits", &[("x.yml", "")]);
            let (mut wants, mut hits, mut requests) = (Vec::new(), Vec::new(), Vec::new());
            for n in 1..=3usize {
                for has in 0..1usize << n {
                    let git_ref = format!("n{n}-{has}");
                    let held = (0..n).filter(|i| has >> i & 1 == 1);
                    let tree: Vec<_> = held.map(|i| (names[i], names[i])).collect();
                    let tree = if tree.is_empty() {
                        vec![("x.yml", "")]
                    } else {
                        tree
                    };
                    lib.0.tag(&git_ref, &lib.0.commit(&tree));
                    let all: Vec<_> = names[..n].iter().map(|f| at_ref(&git_ref, f)).collect();
                    match (0..n).find(|i| has >> i & 1 == 1) {
                        Some(i) => hits.push((all.clone(), i)),
                        None => requests.extend(all.clone()),
                    }
                    wants.push(want_of(&git_ref, all, wants.len()));
                }
            }
            let (server, diag) = (serve(|_| status(404)).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(hits.len(), 1 + 3 + 7);
            for (all, first) in &hits {
                for (i, e) in all.iter().enumerate() {
                    let want = (i == *first).then(|| Ok(names[i].to_owned()));
                    assert_eq!(rec(&f, e), want, "{e:?}");
                }
            }
            let reqs = server.received_requests().await.expect("recorded");
            assert_eq!(reqs.len(), requests.len());
            for e in &requests {
                assert!(rec(&f, e).is_some_and(|t| t.is_err()), "{e:?}");
            }
        }

        // A `sources` URL whose project moved (D474), with copies (D651).

        /// `url_env()`: `a/b` is `m/lib` on `MIRROR`; and `lib`, a copy of
        /// `a/b`.
        fn moved_env(lib: &Checkout, api_includes: bool) -> ProjectEnv {
            let env = ProjectEnv {
                api_includes,
                ..url_env()
            };
            with_copies(env, vec![lib.copy("lib", HOST, "a/b")])
        }

        /// D651: after a 3xx the entry is passed over as any other: the
        /// include is read from a copy, else through the API, whose reason
        /// names the copy's miss.
        #[tokio::test]
        async fn phase_url_moved_then_copies() {
            let lib = Checkout::new("moved-url", &[("x.yml", "l: 1\n")]);
            for api_includes in [true, false] {
                let include = serve(|_| ok("i: 1\n")).await;
                let url = serve(|_| status(301)).await;
                let diag = Arc::default();
                let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 1)]);
                let (ctx, files) = (ctx2(&include, &url, &diag), files());
                let env = moved_env(&lib, api_includes);
                let f = run(&fake, &ctx, &env, &files).await;
                assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
                let read = f.external(&ext("x.yml"), false).expect("x.yml");
                assert_eq!(read.external, Some(ext("x.yml")), "the copy's origin");
                let (y, asked) = if api_includes {
                    (Ok("i: 1\n".into()), vec![files_api("a%2Fb", "y.yml")])
                } else {
                    let why = "is not read (local copy lib has no file y.yml at \
                               refs/remotes/origin/HEAD; api-includes = false)";
                    (Err(why.into()), vec![])
                };
                assert_eq!(rec(&f, &ext("y.yml")), Some(y));
                assert_eq!(paths(&include).await, asked);
                assert_eq!(paths(&url).await.len(), 2);
                let from = "lib at refs/remotes/origin/HEAD";
                let notes = vec![
                    passed_over("project moved"),
                    read_note(&label("x.yml"), from, &head(&lib)),
                ];
                assert_eq!(notes_warnings(&diag), (notes, vec![]));
            }
        }

        /// D651, D660: an entry passed over after a 3xx is not asked again:
        /// the component's two paths go to the copies, then to the API.
        #[tokio::test]
        async fn phase_component_url_moved() {
            let without = at_v1("moved-neither", &[("x.yml", "l: 1\n")]);
            let with = at_v1("moved-second", &[(TEMPLATES[1], "l: 1\n")]);
            for (lib, text, requests) in [
                (
                    &without,
                    "i: 1\n",
                    vec![asked("a%2Fb", 0), asked("a%2Fb", 1)],
                ),
                (&with, "l: 1\n", vec![]),
            ] {
                let api = |f: &str| {
                    if is_first(f) {
                        status(404)
                    } else {
                        ok("i: 1\n")
                    }
                };
                let (include, url) = (serve(api).await, serve(|_| status(301)).await);
                let diag = Arc::default();
                let (ctx, files) = (ctx2(&include, &url, &diag), files());
                let f = run(&component(), &ctx, &moved_env(lib, true), &files).await;
                assert_eq!(paths(&url).await, [asked("m%2Flib", 0)]);
                assert_eq!(paths(&include).await, requests);
                assert_eq!(rec(&f, &template(1)), Some(Ok(text.into())));
            }
        }

        /// D459, D474: a path the URL's host answered with a 404 is not asked
        /// for again when the entry is passed over at the next one.
        #[tokio::test]
        async fn phase_component_url_404_then_moved() {
            let with = at_v1(
                "gone-both",
                &[(TEMPLATES[0], "l: 0\n"), (TEMPLATES[1], "l: 1\n")],
            );
            let without = at_v1("gone-first", &[(TEMPLATES[0], "l: 0\n")]);
            for (lib, text, requests) in [
                (&with, "l: 1\n", vec![]),
                (&without, "i: 1\n", vec![asked("a%2Fb", 1)]),
            ] {
                let gone = |f: &str| status(if is_first(f) { 404 } else { 301 });
                let (include, url) = (serve(|_| ok("i: 1\n")).await, serve(gone).await);
                let diag = Arc::default();
                let (ctx, files) = (ctx2(&include, &url, &diag), files());
                let f = run(&component(), &ctx, &moved_env(lib, true), &files).await;
                let both = [asked("m%2Flib", 0), asked("m%2Flib", 1)];
                assert_eq!(paths(&url).await, both);
                assert_eq!(paths(&include).await, requests);
                assert_eq!(rec(&f, &template(1)), Some(Ok(text.into())));
                let first = rec(&f, &template(0)).expect("recorded").expect_err("404");
                assert!(first.starts_with("could not be read (HTTP 404"), "{first}");
            }
        }

        /// D577, D660: past the limit, an include whose route ends at an
        /// address already read shares that read, whichever alternative has
        /// it; the others are counted, and no source is spoken of for them.
        #[tokio::test]
        async fn phase_local_limit_shares_later_alternative() {
            let nested = "include: either:gone.yml,x.yml\ninclude: project:c/d:z.yml\n";
            let lib = Checkout::new("limit", &[("x.yml", "l: 1\n"), ("n.yml", nested)]);
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let env = with_path(env, "c/d", Err(LocalRefusal::NotCheckout));
            let mut wants = vec![want("n.yml", 0), want("x.yml", 1)];
            wants.extend((0..149).map(|i| want_in("e/f", &format!("f{i:03}.yml"), i + 2)));
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(paths(&server).await.len(), 148);
            assert_eq!(nested_rec(&f, &ext("x.yml")), Some(Ok("l: 1\n".into())));
            assert_eq!(nested_rec(&f, &of("c/d", "z.yml")), None);
            let limit = limit_summary(2, "project:e/f:f148.yml");
            assert_eq!(warnings(&diag), [limit]);
        }

        /// D662, V §5.3: a copy that cannot be used is noted once, though the
        /// API serves the wants.
        #[tokio::test]
        async fn phase_local_unusable_noted() {
            let lib = Checkout::new("unusable", &[("x.yml", "l: 1\n")]);
            lib.0.config("extensions.refStorage", "reftable");
            let (server, diag) = (serve(|_| ok("i: 1\n")).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 1)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(requested(&server).await, ["x.yml", "y.yml"]);
            assert_eq!(rec(&f, &ext("x.yml")), Some(Ok("i: 1\n".into())));
            let note = "local copy lib uses reftable; it is passed over".to_owned();
            assert_eq!(notes_warnings(&diag), (vec![note], vec![]));
        }

        /// D654: a project that moved is not read after the copy's miss,
        /// which the reason names.
        #[tokio::test]
        async fn phase_local_reason_moved() {
            let lib = Checkout::new("moved", &[("x.yml", "l: 1\n")]);
            let (server, diag) = (serve(|_| status(301)).await, Arc::default());
            let env = with_copies(env(), vec![lib.copy("lib", HOST, "a/b")]);
            let wants = vec![want("y.yml", 0), want_in("c/d", "y.yml", 1)];
            let fake = FakeModel::new(vec![]).wants(wants);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let why = "is not read (local copy lib has no file y.yml at \
                       refs/remotes/origin/HEAD; project moved)";
            assert_eq!(rec(&f, &ext("y.yml")), Some(Err(why.into())));
            let none = "is not read (no local copy; project moved)";
            assert_eq!(rec(&f, &of("c/d", "y.yml")), Some(Err(none.into())));
            assert_eq!(notes_warnings(&diag), (vec![], vec![]));
        }

        /// D669 (VD62): the file a followed file includes is that file's
        /// text: escaped in its record, and in no note.
        #[tokio::test]
        async fn phase_local_reason_nested_escaped() {
            let lib = Checkout::new("nested", &[("x.yml", "l: 1\n")]);
            let nested = "include: project:c/d:y\u{1b}[31m.yml\n";
            let (server, diag) = (serve(move |_| ok(nested)).await, Arc::default());
            let mut env = with_copies(env(), vec![lib.copy("lib", HOST, "c/d")]);
            let only = crate::policy::PathPrefix::parse("a").expect("prefix");
            env.remote_reads.hosts.insert(HOST.into(), Some(vec![only]));
            let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
            let (ctx, files) = (ctx(&server, &diag), files());
            let f = run(&fake, &ctx, &env, &files).await;
            let why = format!(
                "is not read (local copy lib has no file y\\u{{1b}}[31m.yml at \
                 refs/remotes/origin/HEAD; remote reads to {HOST} are not allowed for c/d)"
            );
            let e = of("c/d", "y\u{1b}[31m.yml");
            assert_eq!(nested_rec(&f, &e), Some(Err(why)));
            unread_notes(&fake, &ctx, &env, &f, &[]);
            assert_eq!(requested(&server).await, ["x.yml"]);
            assert_eq!(notes_warnings(&diag), (vec![], vec![]));
        }
    }
}

/// S8 (D468): followed files are never written.
#[cfg(test)]
mod written {
    use std::sync::Arc;

    use tokio::sync::Semaphore;

    use crate::files::{Followed, MemFiles, Overlay, ProjectFiles};
    use crate::follow::External;
    use crate::origin::Site;
    use crate::plugin::ProjectEnv;
    use crate::run::pass::fake::{FakeModel, Model, sel, var};
    use crate::run::pass::{PassIn, over};
    use crate::run::{Ctx, ResolverEnv, UpdatePolicy};

    const LIB: &str = "variables:\n  IMG: reg.example.com/app:1\n";
    const VALUE: &str = "reg.example.com/app:1";

    /// A group whose definition (its edit site) lies in a followed file
    /// plans no edit there; an `Overlay` ignores edits of external ids;
    /// every planned row is in a run file.
    #[tokio::test]
    async fn followed_never_written() {
        let files = MemFiles::new().run("ci.yml", &"j:\n  image: $IMG\n".repeat(2));
        let e = External::Project {
            host: "gitlab.example.com".into(),
            project: "a/b".into(),
            git_ref: None,
            file: "lib.yml".into(),
        };
        let followed = || {
            let mut f = Followed::new(&files);
            f.insert(e.clone(), false, "project:a/b:lib.yml", Ok(Arc::from(LIB)));
            f
        };
        let f = followed();
        let ext = f.followed_ids()[0];
        let start = LIB.find(VALUE).expect("the value");
        let def_at = Site::new(ext, LIB, 1, start..start + VALUE.len(), VALUE, true);
        let mut m = Model::over(&f);
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        for k in 0..2 {
            let at = m.site_nth("ci.yml", "$IMG", k);
            m.use_ok("image", at, "job", vec![var(d, vec![lit.clone()])]);
        }
        let fake = FakeModel::new(vec![m.build()]);
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files: &files,
            env: &env,
            sel: &sel,
            concurrency: 4,
        };
        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());
        let out = over(&fake, &ctx, i, async |_: &Semaphore| followed()).await;
        let out = out.expect("a pass");
        let run: Vec<_> = files.run_files().iter().map(|r| r.id).collect();
        assert!(out.files.keys().all(|id| run.contains(id)), "{out:?}");
        let edits = (out.files.values().flatten().flatten()).flat_map(|r| &r.finding.edits);
        assert_eq!(edits.count(), 0, "the definition is not written: {out:?}");
        let o = Overlay::new(&f, &[(ext, Arc::from("IMG: evil\n"))]);
        let kept = o.file(ext).map(|x| x.text.clone());
        assert_eq!(kept, Some(Ok(Arc::from(LIB))));
        assert!(o.run_files().iter().all(|r| !r.id.is_external()));
    }
}

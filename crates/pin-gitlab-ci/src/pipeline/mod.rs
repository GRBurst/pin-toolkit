//! The pure GitLab pipeline model (V §6.1 local part, §6.2; D294-D318): which
//! files form which pipeline, how they merge, and how `extends`, `!reference`
//! and `default:` shape each job. Reads go through `ProjectFiles`; nothing
//! here does I/O or is wired into a run (D295).

pub(crate) mod budget;
pub(crate) mod entries;
pub(crate) mod external;
pub(crate) mod include;
pub(crate) mod load;
pub(crate) mod merge;
mod occur;
pub(crate) mod roots;
pub(crate) mod structure;
pub(crate) mod uses;
pub(crate) mod value;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use pin_core::files::ProjectFiles;
use pin_core::origin::{Composed, Exceeded, Failed, FileId, Part, Project, Site, Use};
use pin_core::plugin::ImagePaths;
use pin_core::report::{ReasonClass, Skip};
use pin_core::share::{TEXT_MAX, clip};
use pin_core::yaml::Style;

use crate::vars::{
    Computed, Defs, Env, ListMemo, Scope, ScopeCtx, compose, compose_pair, def_scope, finish,
    finish_seen, forwarded_bindings, global_bindings, job_scope, overlay, tail_check, typed_ref,
};
use crate::{COMPONENT, INCLUDE};
use entries::{EntryUse, entry_uses};
pub use include::NoMatch;
use include::{Cause, normalize, render};
use load::{FileModel, Loader};
use merge::{Shadowed, merge_pipeline};
use occur::{Child, Scan};
use roots::{edges, primary_roots};
use structure::{
    KEYWORDS, apply_default, child_paths, extend_all, first_broken, forwards_variables, jobs,
    resolve_reached, trigger_paths, trigger_project,
};
use uses::job_targets;
use value::{Map, Scalar, Value};

/// The repository's CI file (V §6.1).
const MAIN: &str = ".gitlab-ci.yml";

/// Why a file is the root of a pipeline (V §6.1 Roots, VD3, VD4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    /// `.gitlab-ci.yml`.
    Main,
    /// The local target of a `trigger: include:` of an evaluated job.
    Child,
    /// A walked file that no include reaches.
    Orphan,
    /// The lowest path of a walked include cycle that no root reaches.
    Cycle,
}

/// One pipeline root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub file: FileId,
    pub rel: String,
    pub kind: RootKind,
}

/// What `evaluate` reads besides the files (V1c extends it, D294).
#[derive(Clone, Debug)]
pub struct Inputs {
    pub computed: Computed,
    /// The plugin's `image-paths` (V1c, D334): the own-scope targets they match.
    pub image_paths: ImagePaths,
    /// What a glob include with no match does (D348); `Strict` by default.
    pub no_match: NoMatch,
    /// `plugins.gitlab-ci.follow` (D456): external includes are followed;
    /// on by default.
    pub follow: bool,
    /// `api-includes` (D456): says why an include nothing recorded is not
    /// read; off by default.
    pub api_includes: bool,
    /// `api-sources` (D483): with either switch on, an include nothing
    /// recorded was admitted by some route, so the include limit is its
    /// reason; off by default.
    pub api_sources: bool,
    /// D610: case E can enable some name, so a use that only an unread
    /// external include failed carries what the read files compose to
    /// (`Failed.as_seen`); off by default.
    pub unseen_include: bool,
}

impl Inputs {
    /// The run-time values of `computed`, every later field at its default, so
    /// that V1c adds fields without changing callers (D294).
    pub fn new(computed: Computed) -> Self {
        Self {
            computed,
            image_paths: ImagePaths::default(),
            no_match: NoMatch::Strict,
            follow: true,
            api_includes: false,
            api_sources: false,
            unseen_include: false,
        }
    }
}

impl Default for Inputs {
    fn default() -> Self {
        Self::new(Computed::default())
    }
}

/// What a use's value is for: the image of a job (V1b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Image,
    /// A `component:` entry of an include (V1c, rows 37-38).
    Component,
    /// The `{project}@{ref}` of an include entry (V1c, row 39).
    IncludeRef,
    /// An include entry whose `component`, `project` or `ref` scalar an alias
    /// put there (H1, T35a): its site is the anchor's, maybe another entry's,
    /// so it joins no per-file target (`project::join`).
    Borrowed,
}

/// The pipelines of a project and the uses of the `.gitlab-ci.yml` pipeline.
#[derive(Debug, Default)]
pub struct Evaluated {
    pub roots: Vec<Root>,
    pub project: Project<Target>,
    /// The work budget ran out (T43 M2) or the occurrence scan reached its
    /// step cap (T26 H2): every use failed, every definition is blocked, and
    /// the pipelines not reached gave no uses.
    pub over: bool,
}

/// One pipeline built from its root: the merged, extended and defaulted
/// configuration, and what gates its uses (D300-D302, D315).
struct Built {
    /// The merged configuration, as written (for the written scope, D309).
    pre: Map,
    /// After `extends`, `!reference` and `default:`.
    cfg: Map,
    /// The first include that could not be followed (D300, D301).
    broken: Option<Skip>,
    /// D487: case E is on and every include that could not be followed is an
    /// external one that was not read (V §5.2).
    unseen_only: bool,
    /// The first `extends` or `!reference` error of the pipeline (D315).
    pipeline_error: Option<Skip>,
    /// Files reached through a `rules:` entry, transitively (D302).
    conditional: BTreeSet<FileId>,
    /// D379: what the conditional includes override.
    shadowed: Shadowed,
    /// R-4 (D384): the sites of the scalars a `!reference` reached.
    reached: HashSet<(FileId, usize)>,
    /// PI-r (D385): the scalars a `!reference` reads outside a use position.
    references: Vec<occur::RefRead>,
    /// H1 (T26): the scalars a conditional file's `!reference` reaches.
    bound: HashMap<(FileId, usize), Option<FileId>>,
    /// Every file of the pipeline (`p.files`), loaded.
    models: Vec<Rc<FileModel>>,
    /// The names the parent pipelines forward into this one (VD19, D365); set
    /// by `evaluate` for a Child pipeline.
    forwarded: BTreeSet<String>,
}

fn build(loader: &mut Loader, inputs: &Inputs, root: &Rc<FileModel>) -> Built {
    let p = merge_pipeline(loader, root, &inputs.computed, inputs.no_match);
    let pre = p.config;
    let broken = p.broken.first().map(|u| render(u, &pre));
    let unseen_only = inputs.unseen_include
        && !p.broken.is_empty()
        && (p.broken.iter()).all(|b| {
            matches!(
                b.cause,
                Cause::Phase(_) | Cause::FollowOff | Cause::NotFollowed
            )
        });
    // extends, then !reference (the first failure is found before defaults
    // are copied into jobs), then default: (D306, D315).
    let ext = extend_all(&pre);
    let (mut cfg, reached) = resolve_reached(&ext.config);
    let ref_err = first_broken(&cfg);
    // T45 R-1: a replaced `extends` or `!reference` reads what the scan cannot list.
    let opaque = p.shadowed.opaque.as_ref().map(|rel| {
        let text =
            format!("a conditionally included file ({rel}) replaces an extends or !reference");
        Skip::new(ReasonClass::Policy, text)
    });
    let pipeline_error = ext
        .errors
        .first()
        .map(|e| e.1.clone())
        .or(ref_err)
        .or(opaque);
    let models: Vec<_> = p.files.iter().filter_map(|id| loader.model(*id)).collect();
    let references = occur::reference_reads(&cfg, &models);
    let bound = occur::reference_bindings(&cfg, &models, &p.conditional);
    apply_default(&mut cfg);
    Built {
        pre,
        cfg,
        broken,
        unseen_only,
        pipeline_error,
        conditional: p.conditional,
        shadowed: p.shadowed,
        reached,
        references,
        bound,
        models,
        forwarded: BTreeSet::new(),
    }
}

/// What the trigger jobs of a pipeline start (L3, D371): the child files read,
/// and the names forwarded to each (VD19, D365).
#[derive(Default)]
struct Started {
    rels: Vec<String>,
    forwarded: BTreeMap<String, BTreeSet<String>>,
}

/// The children the trigger jobs of `built` start: every local `include:` path
/// is composed in the job's scope (L3) and kept when that file exists (L4).
/// Each child is kept once, in the order found (D703).
/// The names forwarded to a child are the names of the trigger job's scope (its
/// inherited globals and its own variables), when the job forwards them.
/// The scopes are built over a throwaway `Defs`, so `uses_of` keeps its ids.
fn started_by(built: &Built, computed: &Computed, files: &dyn ProjectFiles) -> Started {
    let mut out = Started::default();
    if child_paths(&built.cfg).next().is_none() {
        return out;
    }
    let (mut defs, mut lists) = (Defs::default(), ListMemo::default());
    let ctx = ScopeCtx {
        frozen: &|_, _| None,
        display: &|_| String::new(),
    };
    let global = global_bindings(&built.cfg, &mut defs, &ctx);
    let mut found = HashSet::new();
    for (name, job) in jobs(&built.cfg) {
        let mut paths = trigger_paths(job).peekable();
        if paths.peek().is_none() {
            continue;
        }
        #[cfg(test)]
        value::steps::tick();
        let written = written_of(built, name);
        let scope = job_scope(name, written, job, &global, &mut defs, &ctx, &mut lists);
        // D703: an alias repeats a path for a few bytes; it names one child.
        let mut seen = HashSet::new();
        for path in paths.filter(|p| seen.insert(Rc::as_ptr(p))) {
            // Many jobs may share a list: a path is paid for by its length.
            if !budget::spend(budget::copy_units(path.value.len())) {
                return out;
            }
            let Child::Read(rel) = child_of_path(path, &scope, &defs, computed, files) else {
                continue;
            };
            if forwards_variables(job) {
                let names = out.forwarded.entry(rel.clone()).or_default();
                for var in scope.vars.keys() {
                    #[cfg(test)]
                    value::steps::tick();
                    // M2 (T43): a trigger job pays for each name it forwards.
                    if !budget::spend(budget::key_units(var.len())) {
                        return out;
                    }
                    names.insert(var.clone());
                }
            }
            if found.insert(rel.clone()) {
                out.rels.push(rel);
            }
        }
    }
    out
}

/// What a trigger job starts (final L3, L4; D371): the child pipeline file
/// read, a child that cannot be read and why, or a downstream project. The
/// first local path decides (a list is read by `child_of_path` per path).
/// Private, as `Child`: a `pub(super)` fn here would be crate-wide.
fn trigger_child(
    job: &Map,
    scope: &Scope,
    defs: &Defs,
    computed: &Computed,
    files: &dyn ProjectFiles,
) -> Child {
    if let Some(path) = trigger_paths(job).next() {
        return child_of_path(path, scope, defs, computed, files);
    }
    match trigger_project(job) {
        Some(project) => Child::Downstream {
            project: project.value.clone(),
            followed: project.site.file.is_external(),
        },
        None => Child::Unread {
            path: String::new(),
            cause: "the trigger names no local include or project".to_owned(),
            followed: false,
        },
    }
}

/// One trigger include path composed in the job's scope (L3): the child file
/// when it exists, else why it is not read (L4).
fn child_of_path(
    path: &Scalar,
    scope: &Scope,
    defs: &Defs,
    computed: &Computed,
    files: &dyn ProjectFiles,
) -> Child {
    // D556: the path is followed text when its scalar is a followed file's
    // (an `extends` or `!reference` may bring it) or a leaf it composes is.
    let mut followed = path.site.file.is_external();
    let unread = |path: String, cause: &str, followed: bool| Child::Unread {
        path,
        cause: cause.to_owned(),
        followed,
    };
    let text = match compose(path, scope, defs, &Env::new(computed)) {
        Ok(c) => {
            followed |= followed_leaf(&c.parts);
            c.text()
        }
        Err(f) => return unread(path.value.clone(), &f.reason.text, followed),
    };
    match normalize(&text) {
        Err(Cause::Outside) => unread(text, "outside the repository", followed),
        Err(_) => unread(text, "not found", followed),
        Ok(rel) if files.get(&rel).is_some() => Child::Read(rel),
        Ok(_) => unread(text, "not found", followed),
    }
}

/// Whether a leaf of `parts` is a followed file's literal (D556).
fn followed_leaf(parts: &[Part]) -> bool {
    parts.iter().any(|part| match part {
        Part::Literal { at, .. } => at.file.is_external(),
        Part::Var { parts, .. } => followed_leaf(parts),
        Part::Computed { .. } => false,
    })
}

/// Evaluates the project's pipelines (V1b, §F.8): every root, children
/// before the next primary root (D303), each rel once.
pub fn evaluate(files: &dyn ProjectFiles, inputs: &Inputs) -> Evaluated {
    evaluate_within(files, inputs, budget::MAX_UNITS)
}

/// `evaluate` within `cap` units of work (M2, T43).
pub(crate) fn evaluate_within(files: &dyn ProjectFiles, inputs: &Inputs, cap: usize) -> Evaluated {
    let _meter = budget::Meter::start(cap);
    let mut out = Evaluated::default();
    let mut loader = Loader::new(files)
        .with_follow(inputs.follow, inputs.api_includes, inputs.api_sources)
        .with_image_paths(&inputs.image_paths);
    let walked: Vec<String> = files.run_files().iter().map(|f| f.rel.clone()).collect();
    let main = files.get(MAIN).map(|f| f.rel.clone());
    let g = edges(&mut loader, &walked, main.as_deref(), &inputs.computed);
    let primary = primary_roots(&walked, main.as_deref(), &g);

    // L9 (D303): the trigger children of every primary pipeline, transitively,
    // are Children, whatever the sort order; their pipelines are read once
    // more here, uses discarded.
    let mut triggered: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = primary.iter().map(|(r, _)| r.clone()).collect();
    // D365: the union of the names forwarded to a child, over all its triggers.
    let mut forwarded: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // What each pipeline starts, found once and kept for the main loop (N4).
    let mut starts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    while let Some(rel) = todo.pop() {
        if budget::over() {
            break;
        }
        if starts.contains_key(&rel) {
            continue;
        }
        let Ok(root) = loader.load(&rel) else {
            continue;
        };
        let built = build(&mut loader, inputs, &root);
        let started = started_by(&built, &inputs.computed, files);
        for (child, names) in started.forwarded {
            forwarded.entry(child).or_default().extend(names);
        }
        for c in &started.rels {
            if triggered.insert(c.clone()) {
                todo.push(c.clone());
            }
        }
        starts.insert(rel, started.rels);
    }
    // A triggered root waits for its trigger; one that no evaluated pipeline
    // reached (a trigger cycle among them, L1) is evaluated last, as a Child.
    let (mut primary, mut waiting): (VecDeque<_>, VecDeque<_>) = primary
        .into_iter()
        .partition(|(r, k)| *k == RootKind::Main || !triggered.contains(r));

    let mut children: VecDeque<String> = VecDeque::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut defs = Defs::default();
    // §6.7: the occurrences of every pipeline with run files, closed once (D364).
    let mut scan = Scan::default();
    let mut explicit: BTreeSet<(FileId, usize)> = BTreeSet::new();
    // D375: the files of Orphan pipelines and of every other pipeline.
    let (mut orphan_files, mut other_files) = (BTreeSet::new(), BTreeSet::new());
    // D379: what any pipeline's conditional includes override.
    let mut shadowed: BTreeMap<(FileId, usize), String> = BTreeMap::new();
    // PI (D385): the scalars read through an alias elsewhere, each file once;
    // through a `!reference`, by site: the first reader and its reason.
    let (mut also, mut walked_files) = (HashMap::new(), HashSet::new());
    let mut references: HashMap<(FileId, usize), ((FileId, usize), String)> = HashMap::new();
    loop {
        let (rel, kind) = match children.pop_front() {
            Some(c) => (c, RootKind::Child),
            None => match primary.pop_front() {
                Some(p) => p,
                None => match waiting.pop_front() {
                    Some((r, _)) => (r, RootKind::Child),
                    None => break,
                },
            },
        };
        if budget::over() {
            break;
        }
        if !seen.insert(rel.clone()) {
            continue;
        }
        let Ok(root) = loader.load(&rel) else {
            continue;
        };
        out.roots.push(Root {
            file: root.id,
            rel: root.rel.clone(),
            kind,
        });
        let mut built = build(&mut loader, inputs, &root);
        for (site, rel) in std::mem::take(&mut built.shadowed.sites) {
            shadowed.entry(site).or_insert(rel);
        }
        for m in built.models.iter().filter(|m| walked_files.insert(m.id)) {
            occur::alias_reads(m, &mut also);
        }
        for (site, by, why) in std::mem::take(&mut built.references) {
            let first = references.entry(site).or_insert((by, why.clone()));
            if by < first.0 {
                *first = (by, why);
            }
        }
        if kind == RootKind::Child {
            built.forwarded = forwarded.get(&rel).cloned().unwrap_or_default();
        }
        let started = starts.remove(&rel);
        children
            .extend(started.unwrap_or_else(|| started_by(&built, &inputs.computed, files).rels));
        let files_of = built.models.iter().map(|m| m.id);
        match kind {
            RootKind::Orphan => orphan_files.extend(files_of),
            _ => other_files.extend(files_of),
        }
        // D367: the unit is the pipeline; with no run file it gives no uses.
        if built.models.iter().any(|m| m.in_run) {
            let first = out.project.uses.len();
            let scopes = uses_of(
                &loader,
                &built,
                &root,
                kind,
                inputs,
                &mut defs,
                &mut out.project,
            );
            // Past the budget the job scopes are partial: the scan is halted.
            if budget::over() {
                break;
            }
            let new = &out.project.uses[first..];
            explicit
                .extend((new.iter().filter(|u| u.explicit)).map(|u| (u.at.file, u.at.span.start)));
            let mut scope = |job: Option<&str>| match job {
                None => Rc::clone(&scopes.global),
                Some(name) => Rc::clone(&scopes.jobs[name]),
            };
            let child =
                |job: &Map, sc: &Scope| trigger_child(job, sc, &defs, &inputs.computed, files);
            let paths = &inputs.image_paths;
            occur::scan(&built, new, &explicit, paths, &mut scope, &defs, &mut scan);
            occur::forwarding(&built, &mut scope, &child, &mut scan);
        }
    }
    // D368: the tail check sees the final definitions, whatever the root order.
    defs.freeze_shadowed(&shadowed);
    scan.settle(&defs);
    for (site, (_, why)) in references {
        also.entry(site).or_insert(why);
    }
    for (site, why) in scan.take_failed() {
        also.entry(site).or_insert(why);
    }
    // M2 (T43): past the budget, no use is read and every definition is blocked.
    // H2 (T26): so too past the scan's step cap, which left uses unchecked.
    out.project.exceeded = match (budget::over(), scan.cut()) {
        (true, _) => Some(Exceeded::Budget),
        (false, true) => Some(Exceeded::ScanCut),
        (false, false) => None,
    };
    out.over = out.project.exceeded.is_some();
    if out.over {
        scan.halt();
    }
    let uses = std::mem::take(&mut out.project.uses);
    out.project.uses = uses
        .into_iter()
        .map(|u| Use {
            value: match out.over {
                true => Err(over()),
                false => {
                    let value = tail_check(also_read(u.value, &u.at, &also), &defs);
                    clipped(value.map_err(|f| settled_seen(f, &u.at, &also, &defs)))
                }
            },
            ..u
        })
        .collect();
    out.project.orphans = orphan_files.difference(&other_files).copied().collect();
    out.project.defs = defs.into_list();
    for f in out
        .project
        .defs
        .iter_mut()
        .filter_map(|d| d.frozen.as_mut())
    {
        f.text = clip(&f.text, TEXT_MAX).into();
    }
    out.project.occurrences = occur::close(&out.project.uses, scan, &out.project.defs);
    out
}

/// Adds a use, its reason cut as printed, and spends its units: what every use
/// keeps (D638), its parts, the definitions a failed one read, and each text it
/// copies: its context, its reason and the written value, which its target
/// holds (M2, T43; D707).
fn add_use(project: &mut Project<Target>, u: Use<Target>) {
    let value = clipped(u.value);
    let (reason, defs, parts) = match &value {
        Ok(c) => (0, 0, &c.parts[..]),
        Err(f) => (
            f.reason.text.len(),
            f.defs.len(),
            f.seen().map_or(&[][..], |c| &c.parts[..]),
        ),
    };
    let texts = u.context.len() + reason + u.at.span.len();
    budget::spend(budget::use_units(texts, defs) + part_units(parts));
    project.uses.push(Use { value, ..u });
}

/// The units of a use's parts, each by the text it copies (M2, T43), and of
/// how many they are (D638).
fn part_units(parts: &[Part]) -> usize {
    /// The parts of `parts`, those within others too, and their units.
    fn each(parts: &[Part]) -> (usize, usize) {
        let one = |p: &Part| match p {
            Part::Literal { text, .. } => (1, budget::part_units(text.len())),
            Part::Computed { value, .. } => (1, budget::part_units(value.len())),
            Part::Var { parts, .. } => {
                let (n, units) = each(parts);
                (1 + n, budget::part_units(0) + units)
            }
        };
        let add = |a: (usize, usize), b: (usize, usize)| (a.0 + b.0, a.1 + b.1);
        parts.iter().map(one).fold((0, 0), add)
    }
    let (n, units) = each(parts);
    units + budget::many_parts_units(n)
}

/// The failure of every use once the budget is exceeded (M2, T43).
pub(crate) fn over() -> Failed {
    let reason = Skip::new(ReasonClass::UnknownValue, budget::OVER);
    let (defs, as_seen) = (BTreeSet::new(), None);
    Failed {
        reason,
        defs,
        as_seen,
        refused: None,
    }
}

/// PI (D385): a use whose scalar another reader reads too fails: its edit
/// would change that reader's bytes.
fn also_read(
    value: Result<Composed, Failed>,
    at: &Site,
    also: &HashMap<(FileId, usize), String>,
) -> Result<Composed, Failed> {
    let (Ok(c), Some(text)) = (&value, also.get(&(at.file, at.span.start))) else {
        return value;
    };
    Err(Failed {
        reason: Skip::new(ReasonClass::Policy, text.clone()),
        defs: c.defs(),
        as_seen: None,
        refused: None,
    })
}

/// D487: the `as_seen` of a failed use survives only if the composition would
/// pass the checks an `Ok` use passes (`also_read`, `tail_check`) and reads no
/// frozen definition (V §5.4 step 4a: E never joins what rule 2b or the
/// context skips decide); else the use is an ordinary failure.
fn settled_seen(
    f: Failed,
    at: &Site,
    also: &HashMap<(FileId, usize), String>,
    defs: &Defs,
) -> Failed {
    let Some(c) = &f.as_seen else { return f };
    let kept = also_read(Ok(c.clone()), at, also).is_ok()
        && tail_check(Ok(c.clone()), defs).is_ok()
        && !defs.any_frozen(&c.defs());
    match kept {
        true => f,
        false => Failed { as_seen: None, ..f },
    }
}

/// M4 (T43): a failed use's reason, file-derived names and all, is clipped
/// once here, so no reason that copies it grows with the file.
fn clipped(value: Result<Composed, Failed>) -> Result<Composed, Failed> {
    value.map_err(|f| Failed {
        reason: Skip::new(f.reason.class, clip(&f.reason.text, TEXT_MAX)),
        ..f
    })
}

/// The scopes `uses_of` built for one pipeline, kept for the occurrence scan:
/// the global scope and the scope of each job-like top-level key (D308).
struct Scopes {
    global: Rc<Scope>,
    jobs: BTreeMap<String, Rc<Scope>>,
}

/// The uses of one pipeline (F.8 steps 6 and 7): every job's image and
/// services targets, composed in the job's scope; then every other target of
/// the pipeline's files, in its own scope (D308). Each use is gated (D307).
fn uses_of(
    loader: &Loader,
    built: &Built,
    root: &FileModel,
    kind: RootKind,
    inputs: &Inputs,
    defs: &mut Defs,
    project: &mut Project<Target>,
) -> Scopes {
    let display = |id: FileId| loader.rel_of(id).unwrap_or_default();
    let conditional = &built.conditional;
    let frozen = |s: &Scalar, name: &str| -> Option<Skip> {
        #[cfg(test)]
        value::steps::tick();
        conditional
            .contains(&s.site.file)
            .then(|| {
                Skip::new(
                    ReasonClass::Frozen,
                    format!(
                        "${name} is defined in a conditionally included file ({})",
                        display(s.site.file)
                    ),
                )
            })
            .or_else(|| {
                block_or_multi_line(built, s).then(|| {
                    Skip::new(
                        ReasonClass::Frozen,
                        format!("${name} is defined by a block or multi-line scalar"),
                    )
                })
            })
    };
    let ctx = ScopeCtx {
        frozen: &frozen,
        display: &display,
    };
    // D365: a forwarded name is above the child's own variables, in every scope.
    let forwarded = forwarded_bindings(&built.forwarded);
    let lay = |scope: &mut Scope| overlay(&mut scope.vars, &mut scope.fallback, &forwarded);
    let mut global = global_bindings(&built.cfg, defs, &ctx);
    overlay(&mut global.vars, &mut global.fallback, &forwarded);
    global.vars.share();
    let global_scope = Rc::new(Scope {
        vars: global.vars.clone(),
        failed: global.failed.clone(),
        fallback: global.fallback.clone(),
    });
    let orphan = (kind == RootKind::Orphan).then(|| root.display.clone());
    let env = Env {
        orphan: orphan.as_deref(),
        ..Env::new(&inputs.computed)
    };
    let mut covered: BTreeSet<(FileId, usize)> = BTreeSet::new();
    // H2 (D342): one `job_scope` per job, shared with the job's own-scope targets.
    let mut memo: BTreeMap<String, Rc<Scope>> = BTreeMap::new();
    // H1 (T28, D342): the `rules:` and `matrix:` bindings once per shared list.
    let mut lists = ListMemo::default();
    for (name, job) in jobs(&built.cfg) {
        if budget::over() {
            break;
        }
        let written = written_of(built, name);
        let scope = memo.entry(name.to_string()).or_insert_with(|| {
            let mut scope = job_scope(name, written, job, &global, defs, &ctx, &mut lists);
            lay(&mut scope);
            Rc::new(scope)
        });
        for (target_kind, s) in job_targets(job) {
            // An alias repeats a use for a few bytes (D703).
            if budget::over() {
                break;
            }
            covered.insert((s.site.file, s.site.span.start));
            add_use(
                project,
                Use {
                    kind: target_kind,
                    at: s.site.clone(),
                    context: format!("job {name}"),
                    value: outcome(&s, scope, built, defs, &env),
                    explicit: false,
                    target: Target::Image,
                },
            );
        }
    }
    let empty = Map::default();
    for m in &built.models {
        project
            .declared
            .extend(m.facts.declared.iter().map(|&start| (m.id, start)));
        for (target_kind, explicit, s) in &m.facts.targets {
            let (target_kind, explicit) = (*target_kind, *explicit);
            if budget::over() {
                break;
            }
            if covered.contains(&(s.site.file, s.site.span.start)) {
                continue;
            }
            let value = if m.config_index == Some(s.doc) {
                // D308: the scope of the top-level key when it is a job-like key
                // of the extended configuration, else the global bindings.
                let top = s.top.as_deref();
                let scope: &Rc<Scope> = match top {
                    Some(k)
                        if !KEYWORDS.contains(&k)
                            && matches!(built.cfg.get(k), Some(Value::Map(_))) =>
                    {
                        let job = match built.cfg.get(k) {
                            Some(Value::Map(j)) => j.as_ref(),
                            _ => &empty,
                        };
                        memo.entry(k.to_string()).or_insert_with(|| {
                            let written = written_of(built, k);
                            let mut scope =
                                job_scope(k, written, job, &global, defs, &ctx, &mut lists);
                            lay(&mut scope);
                            Rc::new(scope)
                        })
                    }
                    _ => &global_scope,
                };
                outcome(s, scope, built, defs, &env)
            } else {
                Err(unread(m, s.doc))
            };
            let context = if m.config_index == Some(s.doc) {
                def_scope(s.top.as_deref())
            } else {
                format!("document {}", s.doc + 1)
            };
            add_use(
                project,
                Use {
                    kind: target_kind,
                    at: s.site.clone(),
                    context,
                    value,
                    explicit,
                    target: Target::Image,
                },
            );
        }
    }
    entry_uses_of(built, inputs, defs, project);
    Scopes {
        global: global_scope,
        jobs: memo,
    }
}

/// The failure of a use in document `doc` of `m`, which GitLab does not read.
fn unread(m: &FileModel, doc: usize) -> Failed {
    let text = format!(
        "document {} of {} is not read by GitLab",
        doc + 1,
        m.display
    );
    Failed {
        reason: Skip::new(ReasonClass::Policy, text),
        defs: BTreeSet::new(),
        as_seen: None,
        refused: None,
    }
}

/// The include-entry uses of the pipeline (rows 37-39, D332): composed in the
/// include sink, ungated (D301: the external include that makes the pipeline
/// incomplete is the use itself). Each entry gives one use: an anchored item
/// inside a list, its aliases and `<<:` copies are separate nodes around the
/// same scalars, so they are deduplicated by their sites before the compose
/// (H2, T28): a component by its scalar, a pair by both of its scalars.
fn entry_uses_of(built: &Built, inputs: &Inputs, defs: &Defs, project: &mut Project<Target>) {
    let env = Env {
        include: Some(&built.cfg),
        ..Env::new(&inputs.computed)
    };
    let none = Scope::default();
    let mut seen: BTreeSet<[(FileId, usize); 2]> = BTreeSet::new();
    for m in &built.models {
        let config = m.config.as_ref().map(entry_uses).unwrap_or_default();
        // The documents GitLab does not read, around the configuration's: in
        // document order (L2, T43).
        let others = &m.facts.others;
        let split = others.partition_point(|(i, _)| Some(*i) < m.config_index);
        let (before, after) = others.split_at(split);
        let docs = (before.iter().map(|(i, es)| (Some(*i), es)))
            .chain([(None, &config)])
            .chain(after.iter().map(|(i, es)| (Some(*i), es)));
        for (doc, e) in docs.flat_map(|(doc, es)| es.iter().map(move |e| (doc, e))) {
            let key = match e {
                EntryUse::Component { s, .. } => [(s.site.file, s.site.span.start); 2],
                EntryUse::Project {
                    project: p,
                    reference: r,
                    ..
                } => [
                    (p.site.file, p.site.span.start),
                    (r.site.file, r.site.span.start),
                ],
            };
            if !seen.insert(key) {
                continue;
            }
            // N5 (D370): the typed `ref:` gates its use, as an include error does.
            let (kind, at, value, target, gate) = match &e {
                EntryUse::Component { s, .. } => {
                    let value = compose(s, &none, defs, &env);
                    (COMPONENT, s.site.clone(), value, Target::Component, None)
                }
                EntryUse::Project {
                    project: p,
                    reference: r,
                    ..
                } => {
                    let value = compose_pair(p, r, &none, defs, &env);
                    (
                        INCLUDE,
                        r.site.clone(),
                        value,
                        Target::IncludeRef,
                        typed_ref(r),
                    )
                }
            };
            let borrowed = match &e {
                EntryUse::Component { s, .. } => s.aliased,
                EntryUse::Project {
                    project, reference, ..
                } => project.aliased || reference.aliased,
            };
            let target = if borrowed { Target::Borrowed } else { target };
            let value = match doc {
                Some(i) => Err(unread(m, i)),
                None => finish(value, [gate.as_ref(), None, None]),
            };
            add_use(
                project,
                Use {
                    kind,
                    at,
                    context: format!("key {}", e.top()),
                    value,
                    explicit: false,
                    target,
                },
            );
        }
    }
}

/// Row 34 (D328): a block scalar, or a scalar whose source token spans lines.
fn block_or_multi_line(built: &Built, s: &Scalar) -> bool {
    s.style == Style::Block
        || built
            .models
            .iter()
            .find(|m| m.id == s.site.file)
            .and_then(|m| m.text.get(s.site.span.clone()))
            .is_some_and(|t| t.contains('\n'))
}

/// The gates of a use (D307): the include gate, the pipeline's error, the scope.
fn gates<'a>(built: &'a Built, scope: &'a Scope) -> [Option<&'a Skip>; 3] {
    [
        built.broken.as_ref(),
        built.pipeline_error.as_ref(),
        scope.failed.as_ref(),
    ]
}

/// The one composition path of a use (V1c, D330): compose, then the gates.
fn outcome(
    s: &Scalar,
    scope: &Scope,
    built: &Built,
    defs: &Defs,
    env: &Env,
) -> Result<Composed, Failed> {
    let value = compose(s, scope, defs, env);
    finish_seen(value, gates(built, scope), built.unseen_only)
}

/// The job (or top-level key) as written, before `extends` and defaults (D309).
fn written_of<'a>(built: &'a Built, name: &str) -> Option<&'a Map> {
    match built.pre.get(name) {
        Some(Value::Map(m)) => Some(m.as_ref()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/common/shapes.rs"]
mod parity_shapes;

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::files::MemFiles;

    fn evaluated(text: &str) -> Evaluated {
        let files = MemFiles::new().run(MAIN, text);
        evaluate(&files, &Inputs::default())
    }

    /// The frozen reason of the definition `name`, if it is frozen.
    fn frozen_of(text: &str, name: &str) -> Option<String> {
        evaluated(text)
            .project
            .defs
            .iter()
            .find(|d| d.name == name)
            .and_then(|d| d.frozen.as_ref().map(|s| s.text.to_string()))
    }

    #[test]
    fn block_definition_frozen() {
        let defs = [
            "variables:\n  IMG: >-\n    r/a:1\n",
            "variables:\n  IMG: |\n    r/a:1\n",
            "variables:\n  IMG: r/a\n    :1\n",
            "variables:\n  IMG: \"r/a\n    :1\"\n",
        ];
        for def in defs {
            let text = format!("{def}job:\n  image: $IMG\n  script: [x]\n");
            assert_eq!(
                frozen_of(&text, "IMG").as_deref(),
                Some("$IMG is defined by a block or multi-line scalar"),
                "{text}"
            );
            let ev = evaluated(&text);
            assert!(ev.project.uses.iter().all(|u| u.value.is_ok()), "{text}");
        }
    }

    #[test]
    fn typed_and_frozen_once_per_definition() {
        // H2: typed and the frozen closure run once per definition, not per target.
        let n = 1000;
        let vars: String = (0..n).map(|i| format!("    V{i}: x{i}\n")).collect();
        let targets: String = (0..n)
            .map(|i| format!("    i{i}: \"$V{i}/a:1\"\n"))
            .collect();
        let text = format!("build:\n  variables:\n{vars}  inputs:\n{targets}  script: [x]\n");
        let files = MemFiles::new().run(MAIN, &text);
        let inputs = Inputs {
            image_paths: ImagePaths::parse_all(["*.inputs.*"]).unwrap(),
            ..Inputs::default()
        };
        value::steps::budget(20 * (n + n));
        let ev = evaluate(&files, &inputs);
        assert_eq!(ev.project.uses.iter().filter(|u| u.explicit).count(), n);
    }

    #[test]
    fn global_scope_once_per_pipeline() {
        // L2 (T35): image-paths targets outside a job share one global scope.
        let n = 500;
        let vars: String = (0..n).map(|i| format!("  V{i}: x{i}\n")).collect();
        let targets: String = (0..n)
            .map(|i| format!("  - local: a.yml\n    inputs:\n      image: \"$V{i}/a:1\"\n"))
            .collect();
        let text = format!("variables:\n{vars}include:\n{targets}");
        let files = MemFiles::new().run(MAIN, &text).repo("a.yml", "job: {}\n");
        let inputs = Inputs {
            image_paths: ImagePaths::parse_all(["include.*.inputs.image"]).unwrap(),
            ..Inputs::default()
        };
        value::steps::budget(20 * 2 * n);
        let ev = evaluate(&files, &inputs);
        assert_eq!(ev.project.uses.iter().filter(|u| u.explicit).count(), n);
    }

    /// D704 (security review 3, N1): a text that aliases, `extends` or many
    /// variables share is split into tokens once, not once per reader (an
    /// included file of 763 KB took 5 minutes).
    #[test]
    fn shared_text_is_lexed_once() {
        let (n, text) = (200, "f".repeat(16 << 10));
        let per = |line: &dyn Fn(usize) -> String| (0..n).map(line).collect::<String>();
        let rows = [
            ("alias", format!("j: {{needs: [{}]}}\n", "*f,".repeat(n))),
            (
                "extends",
                format!(
                    ".t: {{note: *f}}\n{}",
                    per(&|i| format!("j{i}: {{extends: .t}}\n"))
                ),
            ),
            (
                "own text",
                format!(
                    ".t: {{note: \"{text}\"}}\n{}",
                    per(&|i| format!("j{i}: {{extends: .t}}\n"))
                ),
            ),
            (
                "variables",
                format!("variables:\n{}", per(&|i| format!("  V{i}: *f\n"))),
            ),
        ];
        let many = rows.iter().filter_map(|(what, rest)| {
            value::steps::take_lexed();
            evaluated(&format!(".f: &f \"{text}\"\n{rest}"));
            let times = value::steps::take_lexed() / text.len();
            (times > 10).then_some((*what, times))
        });
        assert_eq!(many.collect::<Vec<_>>(), []);
    }

    /// D704 (guard): only where the names are is kept; what a name reads is
    /// found per reader. One long text is read by a job with its own `A`, by
    /// one without, by one that inherits none, and as an image.
    #[test]
    fn shared_text_reads_per_scope_and_position() {
        let text = format!(
            "variables: {{A: g}}\n.f: &f \"r/{}:$A\"\nown: {{variables: {{A: j}}, script: [*f]}}\n\
             global: {{script: [*f]}}\nnone: {{inherit: {{variables: false}}, script: [*f]}}\nuse: {{image: *f}}\n",
            "f".repeat(1000)
        );
        let ev = evaluated(&text);
        let reads = |line: usize| -> Vec<&str> {
            let def = |o: &&pin_core::origin::Occurrence| {
                ev.project.defs[o.def.0 as usize].at.line == line
            };
            ev.project
                .occurrences
                .iter()
                .filter(def)
                .map(|o| &*o.what)
                .collect()
        };
        assert_eq!((reads(0), reads(2)), (vec!["script"], vec!["script"]));
        let uses: Vec<_> = ev
            .project
            .uses
            .iter()
            .map(|u| (&*u.context, u.at.line))
            .collect();
        assert_eq!(uses, [("job use", 1)]);
    }

    #[test]
    fn evaluate_occurrence_budget() {
        // D366 (T38b, review L2, L3): the occurrence scan, the forwarding and the
        // closure are linear. A 30-level alias DAG (2^30 paths) that holds a
        // name is read by 100 jobs; 20 trigger jobs forward 50 names to one
        // child pipeline of 20 jobs.
        let vars: String = (0..50).map(|i| format!("  V{i}: x{i}\n")).collect();
        let dag = value::alias_dag(30, "leaf: echo $V0");
        let jobs: String = (0..100)
            .map(|i| format!("j{i}:\n  script: *l30\n"))
            .collect();
        let triggers: String = (0..20)
            .map(|i| format!("t{i}:\n  trigger:\n    include: child.yml\n"))
            .collect();
        let main = format!("variables:\n{vars}{dag}{jobs}{triggers}");
        let child: String = (0..20)
            .map(|i| format!("c{i}:\n  script: [echo $V1]\n"))
            .collect();
        let files = MemFiles::new().run(MAIN, &main).run("child.yml", &child);
        // Measured: 13 763 steps, about 100 (jobs) + 20 (triggers) + 20 (child
        // jobs) scopes of 50 names each; a pass over every scope per trigger, or
        // an unmemoised subtree walk, is far above.
        value::steps::budget(3 * (100 + 20 + 20) * 50);
        let ev = evaluate(&files, &Inputs::default());
        // 20 triggers forward 50 names each, and the DAG's leaf reads `V0` once.
        assert_eq!(ev.project.occurrences.len(), 20 * 50 + 1);
    }

    /// 20 roots that each include one file of 50 jobs (T43 M2: the shared
    /// include is built once per root).
    fn shared_include_roots() -> MemFiles {
        let jobs: String = (0..50)
            .map(|i| format!("j{i}: {{image: a:$X}}\n"))
            .collect();
        let big = format!("variables:\n  X: '1'\n{jobs}");
        (0..20).fold(MemFiles::new().run("big.yml", &big), |f, r| {
            f.run(&format!("r{r}.yml"), "include: big.yml\n")
        })
    }

    #[test]
    fn forwarded_names_spend_units() {
        // T43 M2: each name a trigger job forwards spends a unit (20 trigger
        // jobs × 50 globals), so the walk stops past the budget.
        let vars: String = (0..50).map(|i| format!("  G{i}: x\n")).collect();
        let jobs: String = (0..20)
            .map(|i| format!("t{i}: {{trigger: {{include: child.yml}}}}\n"))
            .collect();
        let files = MemFiles::new()
            .run(MAIN, &format!("variables:\n{vars}{jobs}"))
            .run("child.yml", "c: {script: [x]}\n");
        let (mut loader, inputs) = (Loader::new(&files), Inputs::default());
        let root = loader.load(MAIN).unwrap();
        let built = build(&mut loader, &inputs, &root);
        let _m = budget::Meter::start(500);
        let started = started_by(&built, &inputs.computed, &files);
        assert!(!started.rels.is_empty() && budget::over());
    }

    /// T43 M2: a use spends by the bytes of its value, so one long value read
    /// by many jobs, or by many templates through a variable, stops the model.
    #[test]
    fn long_values_spend_by_bytes() {
        let jobs: String = (0..100).map(|i| format!("j{i}: {{image: *b}}\n")).collect();
        let tpls: String = (0..100)
            .map(|i| format!(".t{i}: {{image: $A}}\n"))
            .collect();
        for (pad, over) in [(1, false), (6400, true)] {
            let pad = "x".repeat(pad);
            let inputs = [
                format!("variables:\n  X: '1'\n.b: {{image: &b \"a:$X{pad}\"}}\n{jobs}"),
                format!("variables:\n  A: \"a:{pad}\"\n{tpls}"),
            ];
            for text in inputs {
                let files = MemFiles::new().run(MAIN, &text);
                let ev = evaluate_within(&files, &Inputs::default(), 40_000);
                assert_eq!(ev.over, over, "{} bytes", pad.len());
            }
        }
    }

    #[test]
    fn roots_share_include_budget() {
        // M2 (T43): past the project budget the model stops, every use is
        // skipped with the limit text and every definition is blocked.
        let files = shared_include_roots();
        let ev = evaluate_within(&files, &Inputs::default(), 30_000);
        assert!(ev.over);
        assert!(ev.roots.len() < 20, "{}", ev.roots.len());
        assert!(!ev.project.uses.is_empty());
        for u in &ev.project.uses {
            let reason = u.value.as_ref().err().map(|f| &*f.reason.text);
            assert_eq!(reason, Some(budget::OVER));
        }
        let blocked: BTreeSet<_> = ev.project.occurrences.iter().map(|o| o.def).collect();
        assert!(ev.project.defs.iter().all(|d| blocked.contains(&d.id)));
        let whole = evaluate(&files, &Inputs::default());
        assert!(!whole.over && whole.roots.len() == 20);
    }

    /// A large realistic project: `jobs` jobs over `includes` included files,
    /// `globals` global variables, templates, rules, services and needs.
    fn realistic(jobs: usize, globals: usize, includes: usize) -> MemFiles {
        let mut vars = String::from("  REG: registry.example.com/group\n  TAG: \"1.2.3\"\n");
        for i in 0..globals {
            vars += &match i % 4 {
                0 => format!("  IMG{i}: \"$REG/img{i}:$TAG\"\n"),
                _ => format!("  V{i}: \"value-{i}\"\n"),
            };
        }
        let incs: String = (0..includes)
            .map(|k| format!("  - local: ci/part{k}.yml\n"))
            .collect();
        let main = format!(
            "stages: [build, test, deploy]\nworkflow:\n  rules:\n    - if: $CI_COMMIT_BRANCH\nvariables:\n{vars}\
             default:\n  image: $REG/base:$TAG   # base\n  services: [docker:24, redis:7]\ninclude:\n{incs}\
             build:\n  stage: build\n  image:\n    name: \"node:20\"\n    entrypoint: [\"\"]\n  script: [npm ci, echo $V1]\n"
        );
        let mut files = MemFiles::new().run(MAIN, &main);
        for k in 0..includes {
            let mut t = format!(
                ".tpl{k}:\n  image: $REG/tool{k}:$TAG\n  variables:\n    A: x\n    B: $V3\n  rules:\n    - if: '$CI_COMMIT_BRANCH == \"main\"'\n      variables: {{DEPLOY: \"true\"}}\n    - when: manual\n  script: [echo $V1]\n"
            );
            for j in 0..jobs / includes {
                let (img, a) = ((j * 4) % globals / 4 * 4, (j * 4 + 1) % globals);
                t += &format!(
                    "job{k}_{j}:\n  extends: .tpl{k}\n  stage: test\n  variables:\n    J1: \"$V{a}\"\n    J2: \"x-{j}\"\n    J3: \"$IMG{img}\"\n  services:\n    - $REG/db:$TAG\n    - name: redis:7\n      alias: cache\n  script: [echo $J1, make test]\n  artifacts:\n    paths: [out/]\n"
                );
                if j % 10 == 0 {
                    t += &format!(
                        "deploy{k}_{j}:\n  stage: deploy\n  image: $IMG{img}\n  script: [deploy.sh]\n  needs: [job{k}_{j}]\n"
                    );
                }
            }
            files = files.run(&format!("ci/part{k}.yml"), &t);
        }
        files
    }

    #[test]
    fn realistic_project_fits_half_the_budget() {
        // T43 M2 calibration: 2000 jobs × 200 globals × 50 includes need well
        // under the cap, so only hostile shapes reach it.
        let files = realistic(2000, 200, 50);
        let ev = evaluate_within(&files, &Inputs::default(), budget::MAX_UNITS / 2);
        assert!(!ev.over && ev.roots.len() == 1, "{}", ev.roots.len());
        assert!(ev.project.uses.len() > 2000);
    }

    /// M-1 (T45): `MemFiles` that counts its `glob` calls.
    struct Counting(MemFiles, std::cell::Cell<usize>);

    impl ProjectFiles for Counting {
        fn run_files(&self) -> &[pin_core::files::ProjectFile] {
            self.0.run_files()
        }
        fn get(&self, rel: &str) -> Option<&pin_core::files::ProjectFile> {
            self.0.get(rel)
        }
        fn glob(&self, pattern: &str) -> pin_core::files::Globbed {
            self.1.set(self.1.get() + 1);
            self.0.glob(pattern)
        }
        fn file(&self, id: FileId) -> Option<&pin_core::files::ProjectFile> {
            self.0.file(id)
        }
    }

    /// M-1 (T45, the review's probe): `roots` run files include one file of
    /// 150 globs that match nothing, next to `extra` other files.
    fn glob_heavy(roots: usize, extra: usize) -> MemFiles {
        let globs: String = (0..150)
            .map(|k| format!("  - local: 'g{k}/*.yml'\n"))
            .collect();
        let mut files = MemFiles::new().repo("shared.yml", &format!("include:\n{globs}"));
        for r in 0..roots {
            files = files.run(&format!("r{r}.yml"), "include: shared.yml\n");
        }
        (0..extra).fold(files, |f, k| f.repo(&format!("f{k}.txt"), "x"))
    }

    #[test]
    fn glob_includes_are_metered() {
        // Each pattern is globbed once per evaluation, whatever the roots.
        let files = Counting(glob_heavy(1000, 0), std::cell::Cell::new(0));
        assert!(!evaluate(&files, &Inputs::default()).over);
        assert!(files.1.get() <= 150, "{} glob calls", files.1.get());
        // Each distinct glob spends by its listing: 150 × 8002 entries / 8.
        let files = glob_heavy(1, 8000);
        assert!(!evaluate_within(&files, &Inputs::default(), 250_000).over);
        assert!(evaluate_within(&files, &Inputs::default(), 100_000).over);
    }

    /// T45 (merge cap): `.a` with `n` keys merged into `n` jobs builds n²
    /// entries; once the cap is reached, later phases copy no map, so the
    /// spend stays near the cap whichever phase reaches it.
    #[test]
    fn merge_fanout_stops_at_the_cap() {
        let n = 60;
        let mut t: String = ".a: &a\n".into();
        t += &(0..n).map(|i| format!("  k{i}: v\n")).collect::<String>();
        t += &(0..n)
            .map(|j| format!("j{j}:\n  <<: *a\n"))
            .collect::<String>();
        let files = MemFiles::new().run(MAIN, &t);
        for cap in (20_000..40_000).step_by(500) {
            assert!(evaluate_within(&files, &Inputs::default(), cap).over);
            let spent = budget::spent();
            // At most one job's copy and merge past the check.
            assert!(
                spent <= cap + 3 * n * budget::key_units(0),
                "cap {cap}: {spent} units"
            );
        }
    }

    /// M-2 (T45, the review's shape): an extends-heavy project of `jobs` jobs
    /// over 20 includes: 60 globals, `.rules-a` with 35 rules, `.base` with
    /// image, before_script, cache, artifacts and 20 variables; each job
    /// `extends: [.base, .rules-a]` with 3 variables and a 4-line script.
    fn extends_heavy(jobs: usize) -> MemFiles {
        let globals: String = (0..60)
            .map(|i| format!("  G{i}: \"value-{i}\"\n"))
            .collect();
        let rules: String = (0..35)
            .map(|i| format!("    - if: '$CI_COMMIT_BRANCH == \"b{i}\"'\n      when: on_success\n"))
            .collect();
        let bvars: String = (0..20).map(|i| format!("    B{i}: \"b-{i}\"\n")).collect();
        let incs: String = (0..20)
            .map(|k| format!("  - local: ci/p{k}.yml\n"))
            .collect();
        let main = format!(
            "variables:\n{globals}  REG: registry.example.com/g\n  TAG: \"1.2.3\"\n\
             .rules-a:\n  rules:\n{rules}.base:\n  image: $REG/base:$TAG\n  before_script: [echo a, echo b]\n  \
             cache: {{key: k, paths: [.cache/]}}\n  artifacts: {{paths: [out/], expire_in: 1 week}}\n  variables:\n{bvars}\
             include:\n{incs}"
        );
        let mut files = MemFiles::new().run(MAIN, &main);
        for k in 0..20 {
            let mut t = String::new();
            for j in 0..jobs / 20 {
                t += &format!(
                    "job{k}_{j}:\n  extends: [.base, .rules-a]\n  variables:\n    J1: \"$G{}\"\n    J2: x-{j}\n    J3: y\n  \
                     script:\n    - echo $J1\n    - make build\n    - make test\n    - echo done\n",
                    j % 60
                );
            }
            files = files.run(&format!("ci/p{k}.yml"), &t);
        }
        files
    }

    #[test]
    fn extends_heavy_project_fits_half_the_budget() {
        // M-2 (T45): about 2.7 units per byte (release: 2500 jobs, 413 KB,
        // 1.11 M units, 0.26 s, 62 MB), so this shape reaches the cap near
        // 0.93 MB; D366 records the limit.
        let files = extends_heavy(2500);
        let ev = evaluate_within(&files, &Inputs::default(), budget::MAX_UNITS / 2);
        assert!(!ev.over && ev.project.uses.len() == 2500);
    }

    /// T45 review R-2 (P7): the files an incomplete glob matched stay edges,
    /// so none becomes an Orphan root pinned on its own.
    #[test]
    fn incomplete_glob_does_not_orphan() {
        struct Partial(MemFiles);
        impl ProjectFiles for Partial {
            fn run_files(&self) -> &[pin_core::files::ProjectFile] {
                self.0.run_files()
            }
            fn get(&self, rel: &str) -> Option<&pin_core::files::ProjectFile> {
                self.0.get(rel)
            }
            fn glob(&self, pattern: &str) -> pin_core::files::Globbed {
                let incomplete = true;
                pin_core::files::Globbed {
                    incomplete,
                    ..self.0.glob(pattern)
                }
            }
            fn file(&self, id: FileId) -> Option<&pin_core::files::ProjectFile> {
                self.0.file(id)
            }
        }
        let a = "variables: {TAG: \"1.0\"}\njob: {image: reg.example.com/app:$TAG}\n";
        let main = "include: 'ci/*.yml'\nb: {image: reg.example.com/lib:$TAG}\n";
        let files = Partial(MemFiles::new().run(MAIN, main).run("ci/a.yml", a));
        let ev = evaluate(&files, &Inputs::default());
        assert!(ev.project.orphans.is_empty(), "{:?}", ev.roots);
        assert!(ev.project.uses.iter().all(|u| u.value.is_err()));
    }

    #[test]
    fn image_paths_kind_is_image_const() {
        // L3 (T35): the image-paths kind is the crate's IMAGE, as discover's is.
        let text = "include:\n  - local: a.yml\n    inputs:\n      image: \"$REG/app:1.2\"\n";
        let files = MemFiles::new().run(MAIN, text).repo("a.yml", "job: {}\n");
        let inputs = Inputs {
            image_paths: ImagePaths::parse_all(["include.*.inputs.image"]).unwrap(),
            ..Inputs::default()
        };
        let ev = evaluate(&files, &inputs);
        let kinds: Vec<&str> = ev
            .project
            .uses
            .iter()
            .filter(|u| u.explicit)
            .map(|u| u.kind)
            .collect();
        assert_eq!(kinds, [crate::IMAGE]);
    }

    #[test]
    fn shared_variables_budget_linear() {
        // H2 (T35): k jobs read one `variables:` map through an alias; each read is
        // one step (typed) and one frozen check. Measured: about 24 500 steps
        // (k·v = 10 000 reads); a frozen check per read adds about 10 000 more,
        // so a budget of 29 000 passes the code and fails the plant.
        let (k, v) = (200, 50);
        let names: Vec<String> = (0..v).map(|i| format!("A{i}: x{i}")).collect();
        let jobs: String = (0..k)
            .map(|i| format!("j{i}:\n  variables: *v\n  image: $A0\n  script: [x]\n"))
            .collect();
        let text = format!(".v: &v {{{}}}\n{jobs}", names.join(", "));
        let files = MemFiles::new().run(MAIN, &text);
        value::steps::budget(29_000);
        let ev = evaluate(&files, &Inputs::default());
        assert_eq!(ev.project.uses.len(), k);
    }

    #[test]
    fn settle_applies_tail_check() {
        let computed = Computed::new().with("CI_REGISTRY_IMAGE", Ok("r.example.com/g/p".into()));
        let uses = |text: &str| {
            let files = MemFiles::new().run(MAIN, text);
            evaluate(&files, &Inputs::new(computed.clone()))
                .project
                .uses
        };
        let bad = uses("job:\n  image: $CI_REGISTRY_IMAGE\n  script: [x]\n");
        let f = bad[0].value.as_ref().unwrap_err();
        assert_eq!(
            f.reason.text,
            "the reference ends in $CI_REGISTRY_IMAGE (computed; nothing to edit)"
        );
        assert!(f.refused.is_some() && f.as_seen.is_none());
        let ok = uses("job:\n  image: $CI_REGISTRY_IMAGE/app:1.2\n  script: [x]\n");
        assert!(ok[0].value.is_ok(), "{:?}", ok[0].value);
        // the frozen exemption sees the real defs: a block scalar and a
        // multi-line one (not verbatim) are frozen, so their use is Ok (D331).
        for def in ["IMG: >-\n    r/a:1\n", "IMG: r/a\n    :1\n"] {
            let text = format!("variables:\n  {def}job:\n  image: $IMG\n  script: [x]\n");
            let uses = uses(&text);
            assert!(uses[0].value.is_ok(), "{text}: {:?}", uses[0].value);
        }
    }

    /// `trigger_child` of job `job` of `files`' `.gitlab-ci.yml`, rendered.
    fn trigger_of(files: &MemFiles, job: &str, computed: Computed) -> String {
        let mut loader = Loader::new(files);
        let root = loader.load(MAIN).unwrap();
        let inputs = Inputs::new(computed);
        let built = build(&mut loader, &inputs, &root);
        let mut defs = Defs::default();
        let ctx = ScopeCtx {
            frozen: &|_, _| None,
            display: &|_| String::new(),
        };
        let global = global_bindings(&built.cfg, &mut defs, &ctx);
        let (_, j) = jobs(&built.cfg)
            .into_iter()
            .find(|(n, _)| *n == job)
            .unwrap();
        let written = written_of(&built, job);
        let lists = &mut ListMemo::default();
        let scope = job_scope(job, written, j, &global, &mut defs, &ctx, lists);
        match trigger_child(j, &scope, &defs, &inputs.computed, files) {
            Child::Read(rel) => format!("read {rel}"),
            Child::Unread { path, cause, .. } => format!("unread {path} ({cause})"),
            Child::Downstream { project, .. } => format!("downstream {project}"),
        }
    }

    fn trigger_files(vars: &str, include: &str) -> MemFiles {
        let text = format!("{vars}t:\n  trigger:\n    include: {include}\n");
        MemFiles::new()
            .run(MAIN, &text)
            .repo("child-prod.yml", "job: {script: [x]}\n")
    }

    #[test]
    fn trigger_child_composed() {
        let files = trigger_files("variables:\n  ENV: prod\n", "child-$ENV.yml");
        assert_eq!(
            trigger_of(&files, "t", Computed::new()),
            "read child-prod.yml"
        );
        // a literal path is normalised as roots do (N5)
        let files = trigger_files("", "./child-prod.yml");
        assert_eq!(
            trigger_of(&files, "t", Computed::new()),
            "read child-prod.yml"
        );
    }

    #[test]
    fn trigger_child_runtime_unread() {
        let files = trigger_files("", "child-$CI_COMMIT_REF_NAME.yml");
        assert_eq!(
            trigger_of(&files, "t", Computed::new().with_run_time()),
            "unread child-$CI_COMMIT_REF_NAME.yml ($CI_COMMIT_REF_NAME is set at run time)"
        );
    }

    #[test]
    fn l4_trigger_path_missing_unread() {
        let files = trigger_files("", "missing.yml");
        assert_eq!(
            trigger_of(&files, "t", Computed::new()),
            "unread missing.yml (not found)"
        );
    }

    #[test]
    fn l4_trigger_path_rejected_unread() {
        let files = trigger_files("", "../x.yml");
        assert_eq!(
            trigger_of(&files, "t", Computed::new()),
            "unread ../x.yml (outside the repository)"
        );
    }

    #[test]
    fn trigger_child_downstream() {
        for trigger in ["group/p", "{project: group/p, strategy: depend}"] {
            let text = format!("t:\n  trigger: {trigger}\n");
            let files = MemFiles::new().run(MAIN, &text);
            assert_eq!(
                trigger_of(&files, "t", Computed::new()),
                "downstream group/p"
            );
        }
    }

    fn entry_computed() -> Computed {
        Computed::new()
            .with("CI_SERVER_FQDN", Ok("gitlab.example.com".into()))
            .with("CI_PROJECT_NAMESPACE", Ok("Group".into()))
    }

    /// The component and include-ref uses of `text`: `(target, line, text)`.
    fn entry_use_rows(text: &str) -> Vec<(Target, usize, String)> {
        let files = MemFiles::new().run(MAIN, text);
        evaluate(&files, &Inputs::new(entry_computed()))
            .project
            .uses
            .iter()
            .filter(|u| u.target != Target::Image)
            .map(|u| {
                let text = u.value.as_ref().map(|c| c.text()).unwrap_or_default();
                (u.target.clone(), u.at.line, text)
            })
            .collect()
    }

    #[test]
    fn entry_uses_built() {
        let c = "gitlab.example.com/g/p/n@1.2.0".to_string();
        let text = "component: $CI_SERVER_FQDN/g/p/n@1.2.0\ninclude:\n  - component: $CI_SERVER_FQDN/g/p/n@1.2.0\n";
        assert_eq!(
            entry_use_rows(text),
            [(Target::Component, 0, c.clone()), (Target::Component, 2, c)]
        );
        let pair = "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1.2.3\n    file: ci.yml\n";
        assert_eq!(
            entry_use_rows(pair),
            [(Target::IncludeRef, 2, "Group/shared@v1.2.3".to_string())]
        );
    }

    #[test]
    fn entry_uses_context_and_kind() {
        let text = "include:\n  - component: $CI_SERVER_FQDN/g/p/n@1\n  - project: $CI_PROJECT_NAMESPACE/s\n    ref: v1\n";
        let files = MemFiles::new().run(MAIN, text);
        let ev = evaluate(&files, &Inputs::new(entry_computed()));
        let got: Vec<_> = ev
            .project
            .uses
            .iter()
            .map(|u| (u.kind, u.context.as_str(), u.explicit))
            .collect();
        assert_eq!(
            got,
            [
                ("component", "key include", false),
                ("include", "key include", false)
            ]
        );
    }

    #[test]
    fn entry_uses_not_gated() {
        // Guard: the include that makes the pipeline incomplete is itself a use.
        let text = "variables:\n  REG: r.example.com\n\
            include:\n  - component: $CI_SERVER_FQDN/g/p/n@1.2.0\n\
            job:\n  image: $REG/app:1\n  script: [x]\n";
        let files = MemFiles::new().run(MAIN, text);
        let ev = evaluate(&files, &Inputs::new(entry_computed()));
        for u in &ev.project.uses {
            match u.target {
                Target::Image => {
                    let f = u.value.as_ref().unwrap_err();
                    assert!(
                        f.reason
                            .text
                            .ends_with("is not read (no local copy; api-includes = false)")
                    );
                }
                _ => assert!(u.value.is_ok(), "{:?}", u.value),
            }
        }
        assert_eq!(ev.project.uses.len(), 2);
    }

    #[test]
    fn entry_uses_deduped_by_site() {
        // Lane I dev 3: an anchored item inside the list is built apart from its
        // aliases, so entry_uses gives several entries at one site; one use each.
        let text = "include:\n  - &i\n    component: $CI_SERVER_FQDN/g/p/n@1\n  - *i\n  - *i\n  - &p\n    project: $CI_PROJECT_NAMESPACE/s\n    ref: v1\n  - *p\n";
        let rows = entry_use_rows(text);
        assert_eq!(
            rows.iter().map(|r| (r.0.clone(), r.1)).collect::<Vec<_>>(),
            [(Target::Component, 2), (Target::IncludeRef, 7)]
        );
    }

    #[test]
    fn entry_uses_shared_ref_two_projects() {
        // H2 (T28): two projects share one `ref:` scalar; each pair is its own use.
        // H1 (T35a): the alias reads `a`'s `ref:` (PI fails `a`'s use) and `b`'s
        // use is borrowed (it joins no target); neither composes.
        let text = "include:\n  - project: $CI_PROJECT_NAMESPACE/a\n    ref: &v v1.2.3\n    file: ci.yml\n  - project: $CI_PROJECT_NAMESPACE/b\n    ref: *v\n    file: ci.yml\n";
        assert_eq!(
            entry_use_rows(text),
            [
                (Target::IncludeRef, 2, String::new()),
                (Target::Borrowed, 2, String::new())
            ]
        );
        let files = MemFiles::new().run(MAIN, text);
        let ev = evaluate(&files, &Inputs::new(entry_computed()));
        let why = "the reference is also read through an alias at .gitlab-ci.yml:6";
        let Err(f) = &ev.project.uses[0].value else {
            panic!("{:?}", ev.project.uses[0]);
        };
        assert_eq!(f.reason.text, why);
    }

    #[test]
    fn entry_uses_merge_fanout_linear() {
        // H2 (T28): `- <<: *c` items are distinct maps around one scalar: the
        // site is deduplicated before the compose, so it composes once.
        let k = 2_000;
        let big = "a".repeat(100_000);
        let mut text = format!(".c: &c\n  component: \"$CI_SERVER_FQDN/{big}/n@1\"\ninclude:\n");
        text += &"  - <<: *c\n".repeat(k);
        let files = MemFiles::new().run(MAIN, &text);
        // The occurrence scan reads each item map and its list entry once more
        // (T38b): 3 per item, measured 6 013.
        value::steps::budget(3 * k + 100);
        let ev = evaluate(&files, &Inputs::new(entry_computed()));
        let entry = ev.project.uses.iter().filter(|u| u.target != Target::Image);
        assert_eq!(entry.count(), 1);
    }

    /// `.v` with `m` names, `.r` with `k` rules `variables: *v`, `j` jobs `rules: *r`.
    fn shared_rules(j: usize, k: usize, m: usize) -> String {
        let mut text = String::from(".v: &v\n");
        text += &(0..m).map(|i| format!("  A{i}: '1'\n")).collect::<String>();
        text += ".r: &r\n";
        text += &(0..k)
            .map(|i| format!("  - if: $X{i}\n    variables: *v\n"))
            .collect::<String>();
        text += &(0..j)
            .map(|i| format!("j{i}:\n  rules: *r\n  script: [x]\n"))
            .collect::<String>();
        text
    }

    #[test]
    fn jobs_share_rules_linear() {
        // H1 (T28): J jobs share one `rules:` list: its bindings are read once
        // per pipeline, not once per job. Each job's scope takes the m names
        // (`overlay`, one step per (job, name): D366, review L6), and the
        // occurrence scan binds the k names of the list in every job (B2, T38b).
        // Measured: 25 712.
        let (j, k, m) = (100, 100, 100);
        let files = MemFiles::new().run(MAIN, &shared_rules(j, k, m));
        value::steps::budget(22 * (j + k + m) + j * (m + k));
        let ev = evaluate(&files, &Inputs::default());
        assert_eq!(ev.roots.len(), 1);
    }

    #[test]
    fn matrix_merge_rows_linear() {
        // H1 (T28): k rows `- <<: *m` (distinct maps of M keys) shared by J jobs
        // through `parallel: *p`: the rows are read once per pipeline.
        let (j, k, m) = (200, 20, 20);
        let mut text = String::from(".m: &m\n");
        text += &(0..m).map(|i| format!("  A{i}: x\n")).collect::<String>();
        text += ".p: &p\n  matrix:\n";
        text += &"    - <<: *m\n".repeat(k);
        text += &(0..j)
            .map(|i| format!("j{i}:\n  parallel: *p\n  script: [x]\n"))
            .collect::<String>();
        let files = MemFiles::new().run(MAIN, &text);
        value::steps::budget(20 * (j + k * m));
        let ev = evaluate(&files, &Inputs::default());
        assert_eq!(ev.roots.len(), 1);
    }

    #[test]
    fn one_line_definition_not_frozen() {
        let text = "variables:\n  IMG: \"r/a:1\"\njob:\n  image: $IMG\n  script: [x]\n";
        assert_eq!(frozen_of(text, "IMG"), None);
    }

    /// The explicit (image-paths) uses of the `.gitlab-ci.yml` pipeline, as
    /// `(line, value)`.
    fn explicit_uses(files: MemFiles, image_paths: &[&str]) -> Vec<(usize, String)> {
        let inputs = Inputs {
            image_paths: ImagePaths::parse_all(image_paths.iter().copied()).unwrap(),
            ..Inputs::default()
        };
        evaluate(&files, &inputs)
            .project
            .uses
            .iter()
            .filter(|u| u.explicit)
            .map(|u| {
                let text = u.value.as_ref().map(|c| c.text()).unwrap_or_default();
                (u.at.line, text)
            })
            .collect()
    }

    #[test]
    fn image_paths_use_global_scope() {
        let text = "variables:\n  REG: r.example.com\n\
            include:\n  - local: a.yml\n    inputs:\n      image: \"$REG/app:1.2\"\n";
        let files = MemFiles::new().run(MAIN, text).repo("a.yml", "job: {}\n");
        assert_eq!(
            explicit_uses(files, &["include.*.inputs.image"]),
            [(5, "r.example.com/app:1.2".to_string())]
        );
    }

    #[test]
    fn image_paths_in_job_scope() {
        let text = "variables:\n  REG: global.example.com\n\
            build:\n  variables:\n    REG: job.example.com\n  script: [x]\n  \
            inputs:\n    image: \"$REG/app:1\"\n";
        let files = MemFiles::new().run(MAIN, text);
        assert_eq!(
            explicit_uses(files, &["*.inputs.image"]),
            [(7, "job.example.com/app:1".to_string())]
        );
    }

    #[test]
    fn image_paths_claimed_by_discover_order() {
        // M1: discover's component and include-mapping targets, and its helm
        // script target, are claimed first, so image-paths gives no use there.
        let include =
            "include:\n  - component: \"$S/g/p/n@1\"\n    project: g/p\n    ref: \"$V\"\n";
        let files = MemFiles::new().run(MAIN, include);
        assert!(explicit_uses(files, &["include.*.*"]).is_empty());
        let helm = "job:\n  script:\n    - helm install r oci://$R/app --version 1.0.0\n";
        let files = MemFiles::new().run(MAIN, helm);
        assert!(explicit_uses(files, &["*.script.*"]).is_empty());
        let plain =
            "include:\n  - component: \"$S/g/p/n@1\"\n    inputs:\n      image: \"$X/y:1\"\n";
        let files = MemFiles::new().run(MAIN, plain);
        assert_eq!(explicit_uses(files, &["include.*.inputs.image"]).len(), 1);
    }

    #[test]
    fn no_image_paths_no_extra_use() {
        let text = "job:\n  inputs:\n    image: \"$X:1\"\n  script: [x]\n";
        let files = MemFiles::new().run(MAIN, text);
        let ev = evaluate(&files, &Inputs::new(Computed::default()));
        assert!(ev.project.uses.iter().all(|u| !u.explicit));
    }

    /// R-3 (§G.1): `.gitlab-ci.yml` includes `base.yml` and, when `$X` is
    /// set, `over.yml` (`rules` off: always).
    fn r3_files(main: &str, base: &str, over: &str, rules: bool) -> MemFiles {
        let over_inc = match rules {
            true => "{local: over.yml, rules: [{if: $X}]}",
            false => "over.yml",
        };
        let main = format!("include: [base.yml, {over_inc}]\n{main}");
        let files = MemFiles::new().run(MAIN, &main);
        files.repo("base.yml", base).repo("over.yml", over)
    }

    /// One group of a definition named `name`: its definition's `f:l`, the
    /// contexts of its uses and its share outcomes (no policy).
    type GroupRow = (String, Vec<String>, Vec<pin_core::share::Outcome>);

    /// Every group: its definition's name, if any, and its row (`f:l` of the
    /// definition, else of the edit site).
    fn group_rows(files: &MemFiles) -> Vec<(Option<String>, GroupRow)> {
        use pin_core::share::{Reach, Scene, Seen, check, groups};
        let p = evaluate(files, &Inputs::default()).project;
        let seen = vec![Seen::default(); p.uses.len()];
        let display = |id| (files.file(id)).map_or(String::new(), |f| f.display.clone());
        let scene = Scene {
            project: &p,
            seen: &seen,
            in_run: &|_| true,
            display: &display,
        };
        let reach = Reach::new(&p);
        let row = |g: &pin_core::share::Group| {
            let d = g.def.map(|d| &p.defs[d.0 as usize]);
            let at = d.map_or(&g.site, |d| &d.at);
            let at = format!("{}:{}", display(at.file), at.line + 1);
            let contexts = g.uses.iter().map(|&i| p.uses[i].context.clone());
            let row = (at, contexts.collect(), check(&scene, &reach, g));
            (d.map(|d| d.name.clone()), row)
        };
        groups(&p, &seen).iter().map(row).collect()
    }

    /// The groups on definitions named `name` (the model's expectation is the
    /// share outcome of the definition's group, as in `project_model.rs`).
    fn shared(files: &MemFiles, name: &str) -> Vec<GroupRow> {
        let named =
            |(n, row): (Option<String>, GroupRow)| (n.as_deref() == Some(name)).then_some(row);
        group_rows(files).into_iter().filter_map(named).collect()
    }

    /// The group of the definition at `at` (`f:l`).
    fn group_at(groups: &[GroupRow], at: &str) -> GroupRow {
        let found = groups.iter().find(|(a, ..)| a == at);
        found
            .unwrap_or_else(|| panic!("no group at {at}: {groups:?}"))
            .clone()
    }

    /// R-3: the group is not resolvable because `rel`'s rule may not match.
    fn assert_unmatched_blocks(g: &GroupRow, rel: &str) {
        use pin_core::share::Outcome;
        let what = format!("(not overridden when {rel} does not match)");
        let also = |o: &Outcome| matches!(o, Outcome::AlsoUsed(s) if s.text.ends_with(&what));
        assert!(g.2.iter().any(also), "{g:?}");
    }

    /// No group on a definition named `name` is pinned (outcome-free).
    fn assert_none_pinned(groups: &[GroupRow]) {
        let pinned: Vec<_> = groups.iter().filter(|g| g.2.is_empty()).collect();
        assert!(pinned.is_empty(), "{pinned:?}");
    }

    /// §G.1 P5: `over.yml` adds `TAG` to `job`; when `$X` is unset, `job`
    /// reads the global `TAG` for `lib`.
    const P5_MAIN: &str = "variables: {TAG: \"1.0\"}\nother: {image: reg.example.com/app:$TAG}\n";
    const P5_BASE: &str = "job: {image: reg.example.com/lib:$TAG}\n";
    const P5_OVER: &str = "job: {variables: {TAG: \"2.0\"}}\n";

    #[test]
    fn conditional_added_binding_blocks_outer() {
        let files = r3_files(P5_MAIN, P5_BASE, P5_OVER, true);
        let tag = shared(&files, "TAG");
        assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
        assert_none_pinned(&tag);
        // The binding in the root's own job, not in an include (D383 deviation).
        let main = format!("{P5_MAIN}{P5_BASE}");
        let files = r3_files(&main, "x: {script: [x]}\n", P5_OVER, true);
        let tag = shared(&files, "TAG");
        assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
    }

    #[test]
    fn unconditional_added_binding_overrides() {
        // Guard: V1d-1 behaviour without `rules:`.
        let files = r3_files(P5_MAIN, P5_BASE, P5_OVER, false);
        let tag = shared(&files, "TAG");
        let global = group_at(&tag, ".gitlab-ci.yml:2");
        assert_eq!(
            (global.1, global.2),
            (["job other".to_string()].into(), vec![])
        );
        let over = group_at(&tag, "over.yml:1");
        assert_eq!((over.1, over.2), (["job job".to_string()].into(), vec![]));
    }

    /// §G.1 R-3t: `over.yml` adds `TAG` to the template that `job` extends.
    #[test]
    fn conditional_added_template_binding_blocks() {
        let base = ".tpl: {script: [x]}\njob: {extends: .tpl, image: reg.example.com/lib:$TAG}\n";
        let over = ".tpl: {variables: {TAG: \"2.0\"}}\n";
        let tag = shared(&r3_files(P5_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
        assert_none_pinned(&tag);
    }

    /// §G.1 R-3e: without `over.yml`, `job` reads `.base`'s `TAG`, not the global one.
    const R3E_BASE: &str = ".base: {variables: {TAG: \"1.0\"}}\n\
        job: {extends: .base, image: reg.example.com/lib:$TAG}\n\
        other2: {extends: .base, image: reg.example.com/app:$TAG}\n";

    #[test]
    fn conditional_added_binding_outer_from_extends() {
        let tag = shared(&r3_files(P5_MAIN, R3E_BASE, P5_OVER, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:1"), "over.yml");
        let global = group_at(&tag, ".gitlab-ci.yml:2");
        assert!(global.2.is_empty(), "global TAG blamed: {global:?}");
    }

    /// R-3e across pipelines (D368): `.base`'s `TAG` is read for `app` only in
    /// the orphan `p2.yml`, evaluated after `.gitlab-ci.yml`.
    #[test]
    fn conditional_added_outer_in_later_pipeline() {
        let t = ".base: {variables: {TAG: \"1.0\"}}\n";
        let base = "include: t.yml\njob: {extends: .base, image: reg.example.com/lib:$TAG}\n";
        let p2 = "include: t.yml\nx: {extends: .base, image: reg.example.com/app:$TAG}\n";
        let files = r3_files("", base, P5_OVER, true);
        let tag = shared(&files.repo("t.yml", t).run("p2.yml", p2), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "t.yml:1"), "over.yml");
    }

    /// R-3 precision: `over.yml` replaces `job`'s own `TAG` (H-2 reads the
    /// replaced value); the global `TAG` is not what `job` reads unmatched.
    #[test]
    fn conditional_override_does_not_blame_outer() {
        let base = "job: {variables: {TAG: \"1.1\"}, image: reg.example.com/lib:$TAG}\n";
        let tag = shared(&r3_files(P5_MAIN, base, P5_OVER, true), "TAG");
        let global = group_at(&tag, ".gitlab-ci.yml:2");
        assert!(global.2.is_empty(), "global TAG blamed: {global:?}");
    }

    /// §G.1 R-3b: `over.yml` adds `image` to `job`; when `$X` is unset, `job`
    /// takes the `default:` image, `lib`, with its own `TAG` (the `default`
    /// use reads the global one).
    const R3B_MAIN: &str = "variables: {TAG: \"1.0\"}\n";
    const R3B_BASE: &str = "default: {image: reg.example.com/lib:$TAG}\n\
        job: {variables: {TAG: \"2.0\"}, script: [x]}\n";
    const R3B_OVER: &str = "job: {image: reg.example.com/app:$TAG}\n";

    #[test]
    fn conditional_added_job_key_blocks_default() {
        let tag = shared(&r3_files(R3B_MAIN, R3B_BASE, R3B_OVER, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
        // `inherit: default: false`: `job` takes no `default:` image unmatched.
        let base = R3B_BASE.replace("script", "inherit: {default: false}, script");
        let tag = shared(&r3_files(R3B_MAIN, &base, R3B_OVER, true), "TAG");
        assert!(group_at(&tag, "base.yml:2").2.is_empty(), "{tag:?}");
    }

    #[test]
    fn default_value_used_by_jobs_without_key() {
        // Guard: V1d-1 behaviour without `rules:`.
        let tag = shared(&r3_files(R3B_MAIN, R3B_BASE, R3B_OVER, false), "TAG");
        let job = group_at(&tag, "base.yml:2");
        assert_eq!((job.1, job.2), (["job job".to_string()].into(), vec![]));
        // A job only `over.yml` has does not run unmatched: it hides nothing.
        let over = "new: {image: reg.example.com/app:$TAG}\n";
        let base = "default: {image: reg.example.com/app:$TAG}\nx: {script: [x]}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert!(group_at(&tag, ".gitlab-ci.yml:2").2.is_empty(), "{tag:?}");
    }

    /// §G.1 R-3c: `over.yml` adds `image` to `job`; when `$X` is unset, `job`
    /// takes `.tpl`'s image, `lib`, with its own `TAG` (the `hidden job .tpl`
    /// use reads the global one).
    const R3C_BASE: &str = ".tpl: {image: reg.example.com/lib:$TAG}\n\
        job: {extends: .tpl, variables: {TAG: \"2.0\"}, script: [x]}\n";

    #[test]
    fn conditional_added_job_key_blocks_extends() {
        let tag = shared(&r3_files(R3B_MAIN, R3C_BASE, R3B_OVER, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
        // `job`'s own image wins over the one `over.yml` adds to `.tpl`.
        let base = "default: {image: reg.example.com/lib:$TAG}\n.tpl: {script: [y]}\n\
            job: {extends: .tpl, variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG}\n";
        let over = ".tpl: {image: reg.example.com/app:$TAG}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert!(group_at(&tag, "base.yml:3").2.is_empty(), "{tag:?}");
    }

    #[test]
    fn extends_value_used_without_conditional() {
        // Guard: V1d-1 behaviour without `rules:`.
        let tag = shared(&r3_files(R3B_MAIN, R3C_BASE, R3B_OVER, false), "TAG");
        let job = group_at(&tag, "base.yml:2");
        assert_eq!((job.1, job.2), (["job job".to_string()].into(), vec![]));
    }

    /// §G.1 R-3x: `over.yml` adds `extends: .app` to `job`; unmatched, `job`
    /// takes the `default:` image, `lib`, with its own `TAG`; and a binding
    /// the added chain supplies hides the global `TAG` (T2a through `extends`).
    #[test]
    fn conditional_added_extends_blocks() {
        let base = "default: {image: reg.example.com/lib:$TAG}\n\
            .app: {image: reg.example.com/app:$TAG}\n\
            job: {variables: {TAG: \"2.0\"}, script: [x]}\n";
        let over = "job: {extends: .app}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:3"), "over.yml");
        let base = ".vars: {variables: {TAG: \"2.0\"}}\njob: {image: reg.example.com/lib:$TAG}\n";
        let over = "job: {extends: .vars}\n";
        let tag = shared(&r3_files(P5_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
    }

    /// §G.1 R-3i: `over.yml` adds `inherit:` to `job`; unmatched, `job` reads
    /// the global `TAG` for `lib`, and takes the `default:` image with its own.
    #[test]
    fn conditional_added_inherit_blocks() {
        let over = "job: {inherit: {variables: false}}\n";
        let tag = shared(&r3_files(P5_MAIN, P5_BASE, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
        let over = "job: {inherit: {default: false}, image: reg.example.com/app:$TAG}\n";
        let tag = shared(&r3_files(R3B_MAIN, R3B_BASE, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
        // A cut-off `default:` script pulls `lib` with `job`'s `TAG`.
        let base = "default: {before_script: [docker pull reg.example.com/lib:$TAG]}\n\
            job: {variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG}\n";
        let over = "job: {inherit: {default: false}}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
    }

    /// T3f (D383): a legacy top-level `image`/`services` is a `default:` value
    /// (GitLab's `Entry::Default` inherits it from the root); `over.yml`'s
    /// `inherit:` cuts it off, so unmatched `job` pulls `lib` with its own `TAG`.
    #[test]
    fn conditional_added_inherit_cuts_legacy_default() {
        let over = "job: {inherit: {default: false}}\n";
        let base = "image: reg.example.com/lib:$TAG\n\
            job: {variables: {TAG: \"2.0\"}, services: [reg.example.com/app:$TAG]}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
        let base = "services: [reg.example.com/lib:$TAG]\n\
            job: {variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert_unmatched_blocks(&group_at(&tag, "base.yml:2"), "over.yml");
        // The other legacy keys occur in every job's scope, cut or not.
        let base = "before_script: [docker pull reg.example.com/lib:$TAG]\n\
            job: {variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG}\n";
        let tag = shared(&r3_files(R3B_MAIN, base, over, true), "TAG");
        assert!(!group_at(&tag, "base.yml:2").2.is_empty(), "{tag:?}");
    }

    /// T3d (D379): `over.yml`, conditional inside the unconditional `mid.yml`,
    /// replaces `base.yml`'s `IMAGE`, merged a level higher; unmatched,
    /// `build` pulls `app:$VERSION`, which `VERSION`'s pin (app-arm) breaks.
    #[test]
    fn nested_conditional_override_blocks() {
        // H1 (T22): `build` reads `over.yml`'s `IMAGE` and fails; `other`
        // keeps a group on `VERSION`.
        let main = "include: [base.yml, mid.yml]\nbuild: {image: $IMAGE}\n\
            other: {image: reg.example.com/lib:$VERSION}\n";
        let base = "variables: {VERSION: \"1.0\", IMAGE: \"reg.example.com/app:$VERSION\"}\n";
        let over = "variables: {IMAGE: \"reg.example.com/app-arm:$VERSION\"}\n";
        let cond = "include: [{local: over.yml, rules: [{if: $X}]}]\n";
        for mid in [cond, "include: mid2.yml\n"] {
            let files = (MemFiles::new().run(MAIN, main))
                .repo("base.yml", base)
                .repo("mid.yml", mid)
                .repo("mid2.yml", cond)
                .repo("over.yml", over);
            assert!(use_in(&files, "build").is_err(), "{mid}");
            let version = shared(&files, "VERSION");
            let g = group_at(&version, "base.yml:1");
            let what = |o: &pin_core::share::Outcome| {
                matches!(o, pin_core::share::Outcome::AlsoUsed(s)
                    if s.text.ends_with("(overridden by over.yml)"))
            };
            assert!(g.2.iter().any(what), "{mid}: {g:?}");
        }
    }

    #[test]
    fn added_keys_budget() {
        // R-3x (§K R3): each job of `base.yml` gets, from `over.yml`, an
        // `extends:` whose 5-deep chain supplies 20 keys the job has itself.
        let (jobs, keys, depth) = (2000, 20, 5);
        let own: String = (0..keys).map(|k| format!("k{k}: \"$V{k}\", ")).collect();
        let globals: String = (0..keys).map(|k| format!("  V{k}: g\n")).collect();
        let tpl = |t: usize| match t + 1 < depth {
            true => format!(".t{t}: {{extends: .t{}, {own}}}\n", t + 1),
            false => format!(".t{t}: {{{own}}}\n"),
        };
        let mut base: String = (0..depth).map(tpl).collect();
        base += &(0..jobs)
            .map(|j| format!("j{j}: {{image: \"reg.example.com/app:$V0\", {own}}}\n"))
            .collect::<String>();
        let over: String = (0..jobs)
            .map(|j| format!("j{j}: {{extends: .t0}}\n"))
            .collect();
        let files = r3_files(&format!("variables:\n{globals}"), &base, &over, true);
        // Measured: 390 786 steps.
        value::steps::budget(4 * (jobs * keys * depth + jobs));
        let p = evaluate(&files, &Inputs::default()).project;
        assert_eq!(p.uses.len(), jobs);
    }

    #[test]
    fn added_bindings_budget() {
        // R-3 (§K R3): every job of `base.yml` reads 50 names that `over.yml`
        // adds to it; each read occurs once at the outer definition.
        let (jobs, keys) = (2000, 50);
        let names: Vec<String> = (0..keys).map(|k| format!("V{k}")).collect();
        let globals: String = names.iter().map(|n| format!("  {n}: g\n")).collect();
        let reads: String = names.iter().map(|n| format!("${n}")).collect();
        let added: String = names.iter().map(|n| format!("{n}: a, ")).collect();
        let base: String = (0..jobs)
            .map(|j| format!("j{j}: {{image: \"reg.example.com/app:{reads}\"}}\n"))
            .collect();
        let over: String = (0..jobs)
            .map(|j| format!("j{j}: {{variables: {{{added}}}}}\n"))
            .collect();
        let files = r3_files(&format!("variables:\n{globals}"), &base, &over, true);
        // Measured: 930 378 steps, 830 378 of them without the R-3 reads (the
        // compose and the typed reading of 100 000 names); a pass over every
        // added name per job is far above.
        value::steps::budget(10 * (jobs * keys + jobs));
        let p = evaluate(&files, &Inputs::default()).project;
        let unmatched = |o: &&pin_core::origin::Occurrence| o.what.starts_with("not overridden");
        assert_eq!(p.occurrences.iter().filter(unmatched).count(), jobs * keys);
    }

    /// §G.1 R-4 P6: `f.yml`'s `TAG` is defined only in the `other` pipeline
    /// (`g.yml` overrides it in the main one), and read through `*t` only in
    /// the main one, by `b`'s matrix (`other` replaces it).
    const P6_F: &str = "variables: {TAG: &t \"1.0\"}\n\
        b: {parallel: {matrix: [{VER: [*t]}]}, image: reg.example.com/lib:$VER}\n";
    const P6_MAIN: &str = "include: [f.yml, g.yml]\n";
    const P6_OTHER: &str = "include: f.yml\n\
        a: {image: reg.example.com/app:$TAG}\n\
        b: {parallel: {matrix: [{VER: [\"2\"]}]}}\n";

    #[test]
    fn alias_read_in_earlier_pipeline_blocks() {
        use pin_core::share::Outcome;
        let common = || {
            let g = "variables: {TAG: \"2.0\"}\n";
            MemFiles::new().repo("f.yml", P6_F).repo("g.yml", g)
        };
        // The main pipeline first; then `other` (`a.yml`) first.
        let orders = [
            common().run(MAIN, P6_MAIN).run("other.yml", P6_OTHER),
            common().run("a.yml", P6_OTHER).run("p.yml", P6_MAIN),
        ];
        for files in orders {
            let g = group_at(&shared(&files, "TAG"), "f.yml:1");
            let matrix =
                |o: &Outcome| matches!(o, Outcome::AlsoUsed(s) if s.text.contains("f.yml:1"));
            assert!(g.2.iter().any(matrix), "{g:?}");
        }
    }

    /// R-4 through `!reference`: `.vars`' `TAG` is a definition only where a
    /// job extends `.vars` (`other`); the main pipeline reads it in `b`.
    #[test]
    fn reference_read_in_earlier_pipeline_blocks() {
        use pin_core::share::Outcome;
        let f = ".vars: {variables: {TAG: \"1.0\"}}\n\
            b: {script: [!reference [.vars, variables, TAG]]}\n";
        let other = "include: f.yml\n\
            a: {extends: .vars, image: reg.example.com/app:$TAG}\n\
            b: {script: [x]}\n";
        let main = "include: f.yml\n";
        let files = MemFiles::new().repo("f.yml", f);
        let g = group_at(
            &shared(&files.run(MAIN, main).run("o.yml", other), "TAG"),
            "f.yml:1",
        );
        let read = |o: &Outcome| matches!(o, Outcome::AlsoUsed(s) if s.text.contains("f.yml:1"));
        assert!(g.2.iter().any(read), "{g:?}");
    }

    #[test]
    fn recorded_reads_budget() {
        // R-4 (D384): 1000 pipelines read the same 100 aliases; each scalar is
        // recorded once per site and `settle` resolves each site once.
        let (pipelines, aliases) = (1000, 100);
        let vars: String = (0..aliases)
            .map(|i| format!("T{i}: &a{i} \"1\", "))
            .collect();
        let reads: String = (0..aliases).map(|i| format!("*a{i}, ")).collect();
        let f = format!("variables: {{{vars}}}\nb: {{script: [{reads}]}}\n");
        let mut files = MemFiles::new().repo("f.yml", &f);
        for p in 0..pipelines {
            files = files.run(&format!("p{p}.yml"), "include: f.yml\n");
        }
        // Measured: 1 520 400 steps: 1 320 200 before H2 (T22), 1 320 100 of
        // them without the R-4 records (building 1000 pipelines); H2's
        // `!reference` scan enters each alias once per build of a pipeline
        // (two each). One pass per read and definition pair is far above.
        value::steps::budget(16 * (pipelines * aliases + aliases));
        let p = evaluate(&files, &Inputs::default()).project;
        assert_eq!(p.occurrences.len(), aliases);
    }

    /// The value of the use in job `job`.
    fn use_in(files: &MemFiles, job: &str) -> Result<Composed, Failed> {
        let p = evaluate(files, &Inputs::default()).project;
        let u = p
            .uses
            .into_iter()
            .find(|u| u.context == format!("job {job}"));
        u.unwrap_or_else(|| panic!("no use in {job}")).value
    }

    /// PI (D385, §G.1): `a`'s image is also `b`'s matrix value, through an
    /// alias; pinning it would change what `b` pulls.
    #[test]
    fn alias_of_use_site_blocks() {
        let text = "variables: {REG: r1.example.com}\n\
            a: {image: &i \"$REG/app:1.0\"}\n\
            b: {parallel: {matrix: [{IMG: [*i]}]}, script: [docker pull $IMG]}\n";
        let files = MemFiles::new().run(MAIN, text);
        let f = use_in(&files, "a").expect_err("a's use is blocked");
        let why = "the reference is also read through an alias at .gitlab-ci.yml:3";
        assert_eq!(f.reason.text, why);
        let defs = evaluate(&files, &Inputs::default()).project.defs;
        let reg = defs.iter().position(|d| d.name == "REG").expect("REG");
        assert_eq!(
            f.defs,
            BTreeSet::from([pin_core::origin::DefId(reg as u32)])
        );
        assert_none_pinned(&shared(&files, "REG"));
    }

    /// W3b/W4: the alias is itself a use; PI leaves both uses as they were.
    #[test]
    fn w4_services_alias_still_conflicts() {
        let text = "variables: {REG: r1.example.com, IMG: &img \"$REG/app:1.0\"}\n\
            a: {image: $IMG}\n\
            b: {variables: {REG: r2.example.com}, services: [*img]}\n";
        let files = MemFiles::new().run(MAIN, text);
        // The share check blocks the site (`h1_failed_use_at_def_site_blocks`).
        assert!(use_in(&files, "a").is_ok() && use_in(&files, "b").is_ok());
    }

    #[test]
    fn anchor_without_alias_resolves() {
        let text = "variables: {TAG: \"1\"}\na: {image: &i reg.example.com/app:$TAG}\n";
        assert!(use_in(&MemFiles::new().run(MAIN, text), "a").is_ok());
    }

    #[test]
    fn include_entry_alias_reads_its_anchor() {
        // H1 (T35a): an alias directly at an entry's `ref`, `project` or
        // `component` reads the anchor's scalar; H1 (T39a): so does an alias
        // at an entry (`- *e`, `<<: *e`, also in a flow entry), as T35c per
        // file (guard: an anchored entry no alias reads).
        let reads = |text: &str| {
            let files = MemFiles::new().run(MAIN, text);
            let m = Loader::new(&files).load(MAIN).expect("loads");
            let mut also = HashMap::new();
            occur::alias_reads(&m, &mut also);
            let mut whys = also.into_values().collect::<Vec<_>>();
            whys.dedup();
            whys
        };
        let why = |l: usize| {
            vec![format!(
                "the reference is also read through an alias at .gitlab-ci.yml:{l}"
            )]
        };
        let r = "include:\n  - project: g/a\n    ref: &v v1\n  - project: g/b\n    ref: *v\n";
        assert_eq!(reads(r), why(5));
        let p = "include:\n  - project: &p g/a\n    ref: v1\n  - project: *p\n    ref: v2\n";
        assert_eq!(reads(p), why(4));
        let c = ".c: &c $X/g/p/c@1\ninclude:\n  - component: *c\n";
        assert_eq!(reads(c), why(3));
        let entry = "include:\n  - &i\n    project: $X/s\n    ref: v1\n";
        assert_eq!(reads(&format!("{entry}  - *i\n")), why(5));
        let merge = format!("{entry}  - <<: *i\n    project: g/b\n");
        assert_eq!(reads(&merge), why(5));
        let flow = "include: [&i {project: $X/s, ref: v1}, {<<: *i, project: g/b}]\n";
        assert_eq!(reads(flow), why(1));
        assert!(reads(entry).is_empty());
    }

    #[test]
    fn use_alias_scan_budget() {
        // PI (D385): one node of 5000 anchored scalars, read by 5000 aliases;
        // the node is walked once per kind of alias position, not per alias.
        let n = 5000;
        let anchors: String = (0..n).map(|i| format!("k{i}: v{i}, ")).collect();
        let aliases: String = (0..n)
            .map(|i| format!("j{i}: {{variables: *t}}\n"))
            .collect();
        let files = MemFiles::new().run(MAIN, &format!(".t: &t {{{anchors}}}\n{aliases}"));
        value::steps::budget(4 * (n + n));
        let m = Loader::new(&files).load(MAIN).expect("loads");
        let mut also = HashMap::new();
        occur::alias_reads(&m, &mut also);
        assert_eq!(also.len(), n);
    }

    /// PI-r (D385, §G.1): `b`'s script reads `a`'s image through `!reference`
    /// with its own `REG`; pinning `a`'s use would change what `b` pulls.
    #[test]
    fn reference_of_use_site_blocks() {
        let text = "variables: {REG: r1.example.com}\n\
            a: {image: \"$REG/app:1.0\"}\n\
            b: {variables: {REG: r2.example.com}, script: [!reference [a, image]]}\n";
        let files = MemFiles::new().run(MAIN, text);
        let f = use_in(&files, "a").expect_err("a's use is blocked");
        let why = "the reference is also read through !reference at .gitlab-ci.yml:3";
        assert_eq!(f.reason.text, why);
        assert_eq!(f.defs.len(), 1, "REG kept: {f:?}");
        assert_none_pinned(&shared(&files, "REG"));
    }

    /// A `!reference` at a use position is itself a use, which the share
    /// check compares (as an alias there, W4): it marks nothing.
    #[test]
    fn reference_at_use_position_marks_nothing() {
        let text = "variables: {REG: r1.example.com}\n\
            a: {image: \"$REG/app:1.0\", services: [\"$REG/db:1\"]}\n\
            b: {image: !reference [a, image], services: !reference [a, services]}\n";
        let p = evaluate(&MemFiles::new().run(MAIN, text), &Inputs::default()).project;
        assert_eq!(p.uses.len(), 4);
        assert!(p.uses.iter().all(|u| u.value.is_ok()), "{:?}", p.uses);
    }

    #[test]
    fn reference_read_scan_budget() {
        // PI-r (D385): one map of 5000 scalars, read by 5000 `!reference`s;
        // the map is walked once per kind of position, not per reference.
        let n = 5000;
        let map: String = (0..n).map(|i| format!("k{i}: v{i}, ")).collect();
        let refs: String = (0..n)
            .map(|i| format!("j{i}: {{script: !reference [.t]}}\n"))
            .collect();
        let files = MemFiles::new().run(MAIN, &format!(".t: {{{map}}}\n{refs}"));
        value::steps::budget(4 * (n + n));
        let m = Loader::new(&files).load(MAIN).expect("loads");
        let Some(Value::Map(config)) = &m.config else {
            panic!("no config")
        };
        let (cfg, _) = resolve_reached(config);
        assert_eq!(occur::reference_reads(&cfg, &[m]).len(), n);
    }

    type H1Shape = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );

    /// H1 (T22): a use whose tail is a literal outside the conditionally
    /// included file, but which reads a binding that exists or differs only
    /// when its rule matches: `(shape, main, base, over, reason)`.
    const H1_SHAPES: [H1Shape; 8] = [
        (
            "A",
            "job: {image: reg.example.com/app:$TAG-alpine}\n",
            "variables: {TAG: \"1.0\"}\n",
            "variables: {TAG: \"2.0\"}\n",
            "$TAG is defined in a conditionally included file (over.yml)",
        ),
        (
            "P5-suffix",
            P5_MAIN,
            "job: {image: reg.example.com/lib:$TAG-alpine}\n",
            P5_OVER,
            "$TAG is defined in a conditionally included file (over.yml)",
        ),
        (
            "B",
            "",
            "job: {image: reg.example.com/app:$TAG-alpine}\n",
            "job: {variables: {TAG: \"2.0\"}}\n",
            "$TAG is defined in a conditionally included file (over.yml)",
        ),
        (
            "F",
            "variables: {TAG: \"1.0\"}\n",
            ".t: {variables: {A: a}}\n\
                job: {variables: !reference [.t, variables], image: reg.example.com/app:$TAG-x}\n",
            ".t: {variables: {TAG: \"2.0\"}}\n",
            "$TAG is defined in a conditionally included file (over.yml)",
        ),
        (
            "K",
            "variables: {TAG: \"1.0\"}\n",
            ".t: {variables: {A: a}}\n.tpl: {variables: !reference [.t, variables]}\n\
                job: {extends: .tpl, image: reg.example.com/app:$TAG-x}\n",
            ".t: {variables: {TAG: \"2.0\"}}\n",
            "$TAG is defined in a conditionally included file (over.yml)",
        ),
        (
            "J2",
            "variables: {TAG: \"1.0\"}\n",
            ".v: {variables: {TAG: \"2.0\"}}\njob: {image: reg.example.com/app:$TAG-x}\n",
            "job: {extends: .v}\n",
            "$TAG is not overridden when over.yml does not match",
        ),
        (
            "J3",
            "",
            ".v: {variables: {TAG: \"2.0\"}}\njob: {image: reg.example.com/app:$TAG-x}\n",
            "job: {extends: .v}\n",
            "$TAG is not overridden when over.yml does not match",
        ),
        (
            "I",
            "variables: {TAG: \"1.0\"}\n",
            "job: {inherit: {variables: false}, image: reg.example.com/app:$TAG-x}\n",
            "job: {inherit: {variables: true}}\n",
            "$TAG is not overridden when over.yml does not match",
        ),
    ];

    /// The edit sites (`f:l`) of the groups with no share outcome.
    fn open_groups(files: &MemFiles) -> Vec<String> {
        let open = |(_, (at, _, out)): (_, GroupRow)| out.is_empty().then_some(at);
        group_rows(files).into_iter().filter_map(open).collect()
    }

    /// `None` when `job`'s use fails for `why`, keeping its definitions (rule
    /// 2b), and no group is left without an outcome; else what happened.
    fn h1_gap(&(shape, main, base, over, why): &H1Shape) -> Option<String> {
        let files = r3_files(main, base, over, true);
        let open = open_groups(&files);
        match use_in(&files, "job") {
            Err(f) if f.reason.text == why && !f.defs.is_empty() && open.is_empty() => None,
            other => Some(format!("{shape}: {other:?}, open groups {open:?}")),
        }
    }

    #[test]
    fn conditional_read_at_use_tail_blocks() {
        let gaps: Vec<String> = H1_SHAPES.iter().filter_map(h1_gap).collect();
        assert!(gaps.is_empty(), "{gaps:#?}");
    }

    /// H1 (T22) guard: the use's tail lies in the conditionally included file
    /// that defines `TAG`; its edit applies only when that file matches.
    #[test]
    fn conditional_file_own_tail_resolves() {
        let over = "job: {variables: {TAG: \"2.0\"}, image: reg.example.com/app:$TAG-alpine}\n";
        let files = r3_files("", "x: {script: [x]}\n", over, true);
        let c = use_in(&files, "job").expect("own tail resolves");
        assert_eq!(c.text(), "reg.example.com/app:2.0-alpine");
    }

    /// H2 (T26): a scan cut at its step cap leaves no use open: the project
    /// counts as exceeded and every use fails (J2, its check never reached).
    #[test]
    fn occ_cut_fails_every_use() {
        let &(_, main, base, over, _) = H1_SHAPES.iter().find(|s| s.0 == "J2").expect("J2");
        occur::set_cap(1);
        let ev = evaluate(&r3_files(main, base, over, true), &Inputs::default());
        let uses = &ev.project.uses;
        assert!(
            !uses.is_empty() && uses.iter().all(|u| u.value.is_err()),
            "{uses:?}"
        );
        assert_eq!(ev.project.exceeded, Some(Exceeded::ScanCut));
    }

    /// T30 M2: `exceeded` says which limit stopped the model.
    #[test]
    fn exceeded_names_its_budget() {
        let files = MemFiles::new().run(MAIN, "variables: {V: x}\nj: {image: \"a:$V\"}\n");
        let ev = evaluate_within(&files, &Inputs::default(), 1);
        assert_eq!(ev.project.exceeded, Some(Exceeded::Budget));
        assert_eq!(evaluate(&files, &Inputs::default()).project.exceeded, None);
    }

    /// H1 (T26): the base of the `!reference` shapes: `.v` holds `TAG`, `job`
    /// reads it at a literal tail in `base.yml`.
    const V_JOB: &str =
        ".v: {variables: {TAG: \"2.0\"}}\njob: {image: reg.example.com/app:$TAG-x}\n";
    const REF_WHY: &str = "$TAG is not overridden when over.yml does not match";
    const GLOBAL_TAG: &str = "variables: {TAG: \"1.0\"}\n";
    const REF_JOB: &str = "job: {variables: !reference [.v, variables]}\n";

    /// H1 (T26): a binding a conditionally included file adds through a
    /// `!reference` to unconditional definitions: `(shape, main, base, over)`.
    const REF_SHAPES: [(&str, &str, &str, &str); 6] = [
        ("P2", GLOBAL_TAG, V_JOB, REF_JOB),
        (
            "P2b",
            GLOBAL_TAG,
            V_JOB,
            "job: {variables: {TAG: !reference [.v, variables, TAG]}}\n",
        ),
        (
            "P2c",
            GLOBAL_TAG,
            ".tpl: {script: [x]}\n.v: {variables: {TAG: \"2.0\"}}\n\
                job: {extends: .tpl, image: reg.example.com/app:$TAG-x}\n",
            ".tpl: {variables: !reference [.v, variables]}\n",
        ),
        (
            "P2e",
            GLOBAL_TAG,
            ".v: {variables: {TAG: \"2.0\"}}\n\
                job: {variables: {A: a}, image: reg.example.com/app:$TAG-x}\n",
            REF_JOB,
        ),
        (
            "P2g",
            "",
            "variables: {TAG: \"1.0\"}\n.v: {variables: {TAG: \"2.0\"}}\n\
                job: {image: reg.example.com/app:$TAG-x}\n",
            "variables: !reference [.v, variables]\n",
        ),
        ("P2h", "", V_JOB, REF_JOB),
    ];

    #[test]
    fn conditional_reference_binding_blocks() {
        let gaps: Vec<String> = (REF_SHAPES.iter())
            .filter_map(|&(shape, main, base, over)| h1_gap(&(shape, main, base, over, REF_WHY)))
            .collect();
        assert!(gaps.is_empty(), "{gaps:#?}");
    }

    /// H1 (T26) guards: an unconditional include (P2i) resolves; a tail in
    /// the conditional file resolves; a replaced `!reference` (P8) keeps its
    /// reason.
    #[test]
    fn conditional_reference_binding_guards() {
        let files = r3_files(GLOBAL_TAG, V_JOB, REF_JOB, false);
        let c = use_in(&files, "job").expect("P2i resolves");
        assert_eq!(c.text(), "reg.example.com/app:2.0-x");
        let own =
            "job: {variables: !reference [.v, variables], image: reg.example.com/app:$TAG-y}\n";
        let c = use_in(&r3_files(GLOBAL_TAG, V_JOB, own, true), "job").expect("own tail");
        assert_eq!(c.text(), "reg.example.com/app:2.0-y");
        let base = ".w: {variables: {TAG: \"3.0\"}}\n.v: {variables: {TAG: \"2.0\"}}\n\
            job: {variables: !reference [.w, variables], image: reg.example.com/app:$TAG-x}\n";
        let f = use_in(&r3_files(GLOBAL_TAG, base, REF_JOB, true), "job").expect_err("P8");
        let why = "a conditionally included file (over.yml) replaces an extends or !reference";
        assert_eq!(f.reason.text, why);
    }

    /// `base.yml`, then `a.yml` (rule `$A`) and `b.yml` (rule `$B`).
    fn two_conditional(main: &str, base: &str, a: &str, b: &str) -> MemFiles {
        let include = "include: [base.yml, {local: a.yml, rules: [{if: $A}]}, \
            {local: b.yml, rules: [{if: $B}]}]\n";
        (MemFiles::new().run(MAIN, &format!("{include}{main}")))
            .repo("base.yml", base)
            .repo("a.yml", a)
            .repo("b.yml", b)
    }

    /// H1 (T26 review F1): two conditional files reach the same definition
    /// through `!reference`; the use's tail lies in the one that does not
    /// bind its job. Either order blocks.
    #[test]
    fn conditional_reference_binding_two_files() {
        let base = ".v: {variables: {TAG: \"2.0\"}}\n";
        let user = "x: {variables: !reference [.v, variables], script: [x]}\n\
            job: {image: reg.example.com/app:$TAG-x}\n";
        let binder = "job: {variables: !reference [.v, variables]}\n";
        for (a, b) in [(user, binder), (binder, user)] {
            let files = two_conditional(GLOBAL_TAG, base, a, b);
            assert!(use_in(&files, "job").is_err(), "a = {a:?}");
            assert_eq!(open_groups(&files), Vec::<String>::new(), "a = {a:?}");
        }
    }

    /// H1 (T26 review F2): the definition the job reads when the conditional
    /// file does not match is blocked for the `!reference` forms too.
    #[test]
    fn conditional_reference_binding_blocks_outer() {
        let v = ".v: {variables: {TAG: \"2.0\"}}\n";
        let base = format!("{v}job: {{image: reg.example.com/lib:$TAG}}\n");
        let tpl = format!(
            "{v}.tpl: {{script: [x]}}\njob: {{extends: .tpl, image: reg.example.com/lib:$TAG}}\n"
        );
        let per_var = "{variables: {TAG: !reference [.v, variables, TAG]}}\n";
        for (base, over) in [
            (&base, REF_JOB.to_string()),
            (&base, format!("job: {per_var}")),
            (&tpl, format!(".tpl: {per_var}")),
        ] {
            let tag = shared(&r3_files(P5_MAIN, base, &over, true), "TAG");
            assert_unmatched_blocks(&group_at(&tag, ".gitlab-ci.yml:2"), "over.yml");
        }
    }

    /// H2 (T22, G3): a `!reference` inside an anchored node reads `a`'s image
    /// at the path the alias copies it to, outside a use position.
    #[test]
    fn reference_in_aliased_anchor_blocks() {
        let text = "variables: {REG: r1.example.com}\n\
            a: {image: \"$REG/app:1.0\"}\n\
            .x: &x {image: !reference [a, image]}\n\
            b: {variables: *x, script: [docker pull $image]}\n";
        let files = MemFiles::new().run(MAIN, text);
        let f = use_in(&files, "a").expect_err("a's use is blocked");
        let why = "the reference is also read through !reference at .gitlab-ci.yml:3";
        assert_eq!(f.reason.text, why);
        assert_none_pinned(&shared(&files, "REG"));
    }

    /// H2 (T22): `*i` nested in `&x`, copied by `*x` (plain, through `<<` and
    /// into a matrix) outside a use position; the reason names the outer alias.
    #[test]
    fn nested_alias_of_use_site_blocks() {
        let head = "variables: {REG: r1.example.com}\na: {image: &i \"$REG/app:1.0\"}\n";
        let twins = [
            (
                ".x: &x {image: *i}",
                "b: {variables: *x, script: [docker pull $image]}",
            ),
            (
                ".x: &x {image: *i}",
                "b: {variables: {<<: *x}, script: [docker pull $image]}",
            ),
            (
                ".x: &x {services: [*i]}",
                "b: {parallel: {matrix: [*x]}, script: [docker pull $services]}",
            ),
        ];
        for (x, b) in twins {
            let files = MemFiles::new().run(MAIN, &format!("{head}{x}\n{b}\n"));
            let f = use_in(&files, "a").expect_err(b);
            let why = "the reference is also read through an alias at .gitlab-ci.yml:4";
            assert_eq!(f.reason.text, why, "{b}");
            assert_none_pinned(&shared(&files, "REG"));
        }
    }

    /// H2 (T22) guard: a nested alias that lands at a use position is a use.
    #[test]
    fn nested_alias_at_use_position_marks_nothing() {
        let text = "variables: {REG: r1.example.com}\n\
            a: {image: &i \"$REG/app:1.0\"}\n\
            .x: &x {image: *i}\n\
            c: {<<: *x, script: [x]}\n";
        assert!(use_in(&MemFiles::new().run(MAIN, text), "a").is_ok());
    }

    #[test]
    fn nested_alias_scan_budget() {
        // H2 (T22): 25 levels of `.lk: &lk [*l(k-1), *l(k-1)]` above `&x`;
        // each anchored node is walked once per kind of path, not per route.
        let levels = 25;
        let mut text = String::from("a: {image: &i reg.example.com/app:1.0}\n.x: &x {image: *i}\n");
        text += ".l0: &l0 [*x, *x]\n";
        for k in 1..levels {
            text += &format!(".l{k}: &l{k} [*l{}, *l{}]\n", k - 1, k - 1);
        }
        text += &format!("b: {{script: *l{}}}\n", levels - 1);
        let files = MemFiles::new().run(MAIN, &text);
        let nodes = 3 * levels + 8;
        value::steps::budget(8 * nodes);
        let m = Loader::new(&files).load(MAIN).expect("loads");
        let mut also = HashMap::new();
        occur::alias_reads(&m, &mut also);
        assert_eq!(also.len(), 1);
        let Some(Value::Map(config)) = &m.config else {
            panic!("no config")
        };
        let (cfg, _) = resolve_reached(config);
        value::steps::budget(8 * nodes);
        occur::reference_reads(&cfg, &[m]);
    }

    // --- D487: `Built.unseen_only` ---

    const LIB: &str = "  - project: teama/ci-lib\n    file: build.yml\n";

    fn unseen_inputs(unseen_include: bool) -> Inputs {
        let computed = Computed::new().with("CI_SERVER_FQDN", Ok("gitlab.example.com".into()));
        Inputs {
            unseen_include,
            ..Inputs::new(computed)
        }
    }

    /// `Built.unseen_only` of a run file with the `include:` `entries`;
    /// `read` is what the follow phase stored for `teama/ci-lib:build.yml`.
    fn unseen_only(entries: &str, read: Option<Result<&str, &str>>, inputs: &Inputs) -> bool {
        use pin_core::files::Followed;
        use pin_core::follow::External;
        let text = format!("include:\n{entries}build:\n  image: app:1\n");
        let base = MemFiles::new().run(MAIN, &text).repo("here.yml", "a: 1\n");
        let mut files = Followed::new(&base);
        if let Some(read) = read {
            let e = External::Project {
                host: "gitlab.example.com".into(),
                project: "teama/ci-lib".into(),
                git_ref: None,
                file: "build.yml".into(),
            };
            let read = read.map(Into::into).map_err(Into::into);
            files.insert(e, false, "teama/ci-lib:build.yml", read);
        }
        let mut loader =
            Loader::new(&files).with_follow(inputs.follow, inputs.api_includes, inputs.api_sources);
        let root = loader.load(MAIN).expect("loads");
        build(&mut loader, inputs, &root).unseen_only
    }

    #[test]
    fn unseen_only_for_unread_externals() {
        let on = unseen_inputs(true);
        assert!(unseen_only(LIB, None, &on), "an unread project include");
        let off = Inputs {
            follow: false,
            ..unseen_inputs(true)
        };
        assert!(unseen_only(LIB, None, &off), "follow = false");
        let tpl = "  - template: Security/SAST.gitlab-ci.yml\n";
        assert!(unseen_only(tpl, None, &on), "a template");
        let remote = "  - remote: https://example.com/x.yml\n";
        assert!(unseen_only(remote, None, &on), "a remote");
        // D567: the key paths of 100 000 values at depth 200 exceed 256 MiB.
        let deep = format!(
            "{}k: [{}]{}",
            "k: {".repeat(199),
            "1,".repeat(100_000),
            "}".repeat(199)
        );
        assert!(unseen_only(LIB, Some(Ok(&deep)), &on), "a too large file");
        let tail = "could not be read (HTTP 404)";
        assert!(unseen_only(LIB, Some(Err(tail)), &on), "a recorded tail");
        let two = format!("{LIB}{tpl}");
        assert!(unseen_only(&two, None, &on), "two unread externals");
    }

    #[test]
    fn unseen_only_false_for_local_or_parse_failures() {
        let on = unseen_inputs(true);
        let missing = "  - local: nope.yml\n";
        assert!(!unseen_only(missing, None, &on), "a missing local include");
        assert!(
            !unseen_only(LIB, Some(Ok("a: [\n")), &on),
            "cannot be followed"
        );
        let both = format!("{LIB}{missing}");
        assert!(!unseen_only(&both, None, &on), "unread plus missing local");
        assert!(
            !unseen_only("  - local: here.yml\n", None, &on),
            "nothing broken"
        );
    }

    #[test]
    fn unseen_only_false_with_e_off() {
        assert!(!unseen_only(LIB, None, &unseen_inputs(false)));
    }

    /// D610 (plan review M2 a): with case E off no `as_seen` exists, so the
    /// model's spend is BA's; with it on, the spend grows by the units of the
    /// `as_seen` parts, and by nothing else.
    #[test]
    fn spend_counts_as_seen_only_with_e() {
        let text = "include:\n  - project: teama/ci-lib\n    file: build.yml\n\
                    variables:\n  TAG: \"1\"\nbuild:\n  image: app:$TAG\n";
        let files = MemFiles::new().run(MAIN, text);
        let spend = |on: bool| {
            let e = evaluate(&files, &unseen_inputs(on));
            (budget::spent(), e)
        };
        let ((off_spent, off), (on_spent, on)) = (spend(false), spend(true));
        let as_seen = |e: &Evaluated| {
            let seen = e.project.uses.iter().filter_map(|u| u.value.as_ref().err());
            seen.filter_map(|f| f.as_seen.clone()).collect::<Vec<_>>()
        };
        assert!(as_seen(&off).is_empty());
        let on = as_seen(&on);
        assert_eq!(on.len(), 1);
        let units = part_units(&on[0].parts);
        assert!(units > 0);
        assert_eq!(on_spent - off_spent, units);
    }

    /// V1e-1d T1 (PARITY): the pipelines, the uses and the units `evaluate`
    /// spends on each §G.1 shape (`tests/common/shapes.rs`, as
    /// `tests/model_parity.rs`), captured at V1e-1d's base; since then each use
    /// spends `USE_UNITS` more (D638), and what it and the names of a text
    /// copy, by their length (D704, D707).
    #[test]
    fn spend_table() {
        let computed = Computed::new().with("CI_SERVER_FQDN", Ok("gitlab.example.com".into()));
        let mut got = Vec::new();
        for s in parity_shapes::shapes() {
            let inputs = Inputs {
                image_paths: ImagePaths::parse_all(s.image_paths.iter().copied()).expect("paths"),
                ..Inputs::new(computed.clone())
            };
            let ev = s.read(|files| evaluate(files, &inputs));
            got.push((
                s.name,
                ev.roots.len(),
                ev.project.uses.len(),
                budget::spent(),
            ));
        }
        let want = [
            // (shape, pipelines, uses, units)
            ("spec_two_docs", 1, 2, 572),
            ("two_pipelines", 2, 7, 1344),
            ("unread_component", 1, 2, 426),
            ("image_paths", 2, 2, 580),
            ("alias_dag12", 1, 1, 2259),
            ("alias_read", 1, 1, 451),
            ("alias_entry", 1, 1, 370),
            ("anchored_include", 1, 1, 599),
            ("reference_positions", 1, 3, 1022),
            ("reference_conditional", 1, 1, 761),
            ("three_runs", 3, 6, 1702),
            ("merge_9", 1, 2, 1064),
            ("merge_8", 1, 2, 989),
            ("followed", 1, 3, 831),
        ];
        assert_eq!(got, want);
    }

    /// D630: a document GitLab does not read is charged when its file is
    /// read, once, not once per pipeline that includes the file.
    #[test]
    fn other_documents_charged_once() {
        let n = 1_000;
        let items = "a,".repeat(n);
        let two = format!("a: {{script: [x]}}\n---\ncomponent: $X/tpl@1.0\nbig: [{items}]\n");
        let spent = |roots: &[&str]| {
            let lib = MemFiles::new().repo("two.yml", &two);
            let files = (roots.iter()).fold(lib, |f, r| f.run(r, "include: two.yml\n"));
            let ev = evaluate(&files, &Inputs::default());
            // One use of the other document per pipeline.
            assert_eq!(ev.roots.len(), roots.len());
            assert_eq!(ev.project.uses.len(), roots.len());
            budget::spent()
        };
        let (one, both) = (spent(&[MAIN]), spent(&[MAIN, "other.yml"]));
        let doc = n * budget::node_units();
        assert!(one >= doc, "charged: {one}");
        assert!(both - one < doc, "once: {one} -> {both}");
    }

    /// D638: every pipeline pays what each of its uses keeps, whatever
    /// document it is in: images and include entries of a document GitLab does
    /// not read (which D630 charges once), and images of the configuration.
    #[test]
    fn uses_of_an_unread_document_are_charged_per_pipeline() {
        let n = 100;
        let spent = |two: &str, roots: usize| {
            let lib = MemFiles::new().repo("two.yml", two);
            let files = (0..roots).fold(lib, |f, r| {
                f.run(&format!("r{r}.gitlab-ci.yml"), "include: two.yml\n")
            });
            let ev = evaluate(&files, &Inputs::default());
            assert_eq!((ev.roots.len(), ev.over), (roots, false));
            assert_eq!(ev.project.uses.len(), roots * n);
            budget::spent()
        };
        let (images, entries) = ("$A,".repeat(n), "{component: $A},".repeat(n));
        for two in [
            format!("a: {{script: [x]}}\n---\nx: {{services: [{images}]}}\n"),
            format!("a: {{script: [x]}}\n---\ninclude: [{entries}]\n"),
            format!("x: {{script: [x], services: [{images}]}}\n"),
        ] {
            let more = spent(&two, 51) - spent(&two, 1);
            assert!(
                more >= 50 * n * budget::use_units(0, 0),
                "{more}: {:.40}",
                two
            );
            // In figures too: a charge of 0 passes the line above.
            assert!(more >= 50 * n * 80, "{more}: {:.40}", two);
        }
    }

    /// D638 (security review 2 N1): a use pays 10 units more for each part of
    /// its value past the eighth, side by side or one in the other; up to eight,
    /// as `$REG/app:$TAG` (five) and more names than that, cost what every part
    /// costs: 2 units and its text (D707).
    #[test]
    fn parts_past_the_eighth_are_charged() {
        let chain: String = (1..20).map(|k| format!("  C{k}: $C{}\n", k - 1)).collect();
        let spent = |image: &str, parts: usize| {
            let text = format!(
                "variables:\n  A: a\n  R: r/x\n  C0: $A\n{chain}x:\n  script: [x]\n  image: {image}\n"
            );
            let ev = evaluated(&text);
            let c = ev.project.uses[0].value.clone().expect("a value");
            assert_eq!(count(&c.parts), parts, "{image}");
            (budget::spent(), part_units(&c.parts))
        };
        fn count(parts: &[Part]) -> usize {
            let within = |p: &Part| match p {
                Part::Var { parts, .. } => count(parts),
                _ => 0,
            };
            parts.iter().map(|p| 1 + within(p)).sum()
        }
        let (base, units) = spent("$R/app:$A", 5);
        assert_eq!(units, 5 * 3);
        // What a use pays for its context and its written text (D707).
        let written = |image: &str| budget::copy_units("job x".len() + image.len());
        let refs = |n: usize| "$A".repeat(n);
        let table = [
            (refs(4), 8, 8 * 3),
            (refs(5), 10, 10 * 3 + 2 * 10),
            (refs(20), 40, 40 * 3 + 32 * 10),
            ("$C5".to_string(), 8, 8 * 3),
            ("$C6".to_string(), 9, 9 * 3 + 10),
            ("$C19".to_string(), 22, 22 * 3 + 14 * 10),
        ];
        for (image, parts, want) in table {
            let (spent, units) = spent(&image, parts);
            assert_eq!(units, want, "{image}");
            let more = want + written(&image) - 5 * 3 - written("$R/app:$A");
            assert_eq!(spent - base, more, "{image}: spent by the use");
        }
    }

    /// D630: include-entry uses are in document order, an unread document
    /// before the configuration included.
    #[test]
    fn guard_entry_uses_in_document_order() {
        let text = "spec: {}\ncomponent: $X/a@1\n---\ninclude:\n  - component: $X/b@1\n";
        let uses = evaluated(text).project.uses;
        let at: Vec<_> = uses.iter().map(|u| (u.at.line, u.value.is_ok())).collect();
        assert_eq!(at, [(1, false), (4, false)]);
        assert_eq!(uses[0].context, "key component");
    }

    /// The keys of `.a` and of `j` (merge applied) in the two merge shapes:
    /// 8 and 9 lie on both sides of T20's threshold.
    #[test]
    fn merge_shapes_have_8_and_9_keys() {
        let keys = |shape: &str| {
            let all = parity_shapes::shapes();
            let s = all.iter().find(|s| s.name == shape).expect("the shape");
            let m = s.read(|files| Loader::new(files).load(MAIN).expect("it loads"));
            let Some(Value::Map(cfg)) = &m.config else {
                panic!("a map");
            };
            [".a", "j"].map(|k| match cfg.get(k) {
                Some(Value::Map(m)) => m.iter().count(),
                other => panic!("{k}: {other:?}"),
            })
        };
        assert_eq!((keys("merge_8"), keys("merge_9")), ([7, 8], [8, 9]));
    }
}

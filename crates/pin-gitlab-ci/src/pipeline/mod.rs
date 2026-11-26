//! The pure GitLab pipeline model (V §6.1 local part, §6.2; D294-D317): which
//! files form which pipeline, how they merge, and how `extends`, `!reference`
//! and `default:` shape each job. Reads go through `ProjectFiles`; nothing
//! here does I/O or is wired into a run (D295).
// D314: the lane pieces are `pub(crate)` and stay unused until `evaluate` calls
// them (T25 removes this line).
#![cfg_attr(not(test), allow(dead_code))]

pub(crate) mod include;
pub(crate) mod load;
pub(crate) mod merge;
pub(crate) mod roots;
pub(crate) mod structure;
pub(crate) mod uses;
pub(crate) mod value;

use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use pin_core::files::ProjectFiles;
use pin_core::origin::{FileId, Project, Use};
use pin_core::report::{ReasonClass, Skip};

use crate::vars::{Computed, Defs, Env, ScopeCtx, compose, finish, global_bindings, job_scope};
use include::{normalize, render};
use load::{FileModel, Loader};
use merge::merge_pipeline;
use roots::{edges, primary_roots};
use structure::{apply_default, children, extend_all, first_broken, jobs, resolve_refs};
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
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub computed: Computed,
}

/// What a use's value is for: the image of a job (V1b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Image,
}

/// The pipelines of a project and the uses of the `.gitlab-ci.yml` pipeline.
#[derive(Debug, Default)]
pub struct Evaluated {
    pub roots: Vec<Root>,
    pub project: Project<Target>,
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
    /// The first `extends` or `!reference` error of the pipeline (D315).
    pipeline_error: Option<Skip>,
    /// Files reached through a `rules:` entry, transitively (D302).
    conditional: BTreeSet<FileId>,
}

fn build(
    loader: &mut Loader,
    files: &dyn ProjectFiles,
    computed: &Computed,
    root: &Rc<FileModel>,
) -> Built {
    let p = merge_pipeline(loader, files, root, computed);
    let pre = p.config;
    let broken = p.broken.first().map(|u| render(u, &pre));
    // extends, then !reference (the first failure is found before defaults
    // are copied into jobs), then default: (D306, D315).
    let ext = extend_all(&pre);
    let mut cfg = resolve_refs(&ext.config);
    let ref_err = first_broken(&cfg);
    let pipeline_error = ext.errors.first().map(|e| e.1.clone()).or(ref_err);
    apply_default(&mut cfg);
    Built {
        pre,
        cfg,
        broken,
        pipeline_error,
        conditional: p.conditional,
    }
}

/// The normalised local targets of the `trigger: include:` jobs of `cfg`.
fn child_rels(cfg: &Map) -> Vec<String> {
    children(cfg)
        .iter()
        .filter_map(|c| normalize(c).ok())
        .collect()
}

/// Evaluates the project's pipelines (V1b, §F.8): every root, children
/// before the next primary root (D303), each rel once.
pub fn evaluate(files: &dyn ProjectFiles, inputs: &Inputs) -> Evaluated {
    let mut out = Evaluated::default();
    let mut loader = Loader::new(files);
    let walked: Vec<String> = files.run_files().iter().map(|f| f.rel.clone()).collect();
    let main = files.get(MAIN).map(|f| f.rel.clone());
    let g = edges(
        &mut loader,
        files,
        &walked,
        main.as_deref(),
        &inputs.computed,
    );
    let primary = primary_roots(&walked, main.as_deref(), &g);

    // L9 (D303): the trigger children of every primary pipeline, transitively,
    // are Children, whatever the sort order; their pipelines are read once
    // more here, uses discarded.
    let mut triggered: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = primary.iter().map(|(r, _)| r.clone()).collect();
    while let Some(rel) = todo.pop() {
        let Ok(root) = loader.load(&rel) else {
            continue;
        };
        let built = build(&mut loader, files, &inputs.computed, &root);
        for c in child_rels(&built.cfg) {
            if triggered.insert(c.clone()) {
                todo.push(c);
            }
        }
    }
    let mut primary: VecDeque<(String, RootKind)> = primary
        .into_iter()
        .filter(|(r, k)| *k == RootKind::Main || !triggered.contains(r))
        .collect();

    let mut children: VecDeque<String> = VecDeque::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut defs = Defs::default();
    loop {
        let (rel, kind) = match children.pop_front() {
            Some(c) => (c, RootKind::Child),
            None => match primary.pop_front() {
                Some(p) => p,
                None => break,
            },
        };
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
        let built = build(&mut loader, files, &inputs.computed, &root);
        children.extend(child_rels(&built.cfg));
        uses_of(
            &loader,
            &built,
            &root,
            kind,
            inputs,
            &mut defs,
            &mut out.project,
        );
    }
    out.project.defs = defs.into_list();
    out
}

/// The uses of one pipeline (F.8 step 6): every job's image and services
/// targets, composed in the job's scope and gated (D307).
fn uses_of(
    loader: &Loader,
    built: &Built,
    root: &FileModel,
    kind: RootKind,
    inputs: &Inputs,
    defs: &mut Defs,
    project: &mut Project<Target>,
) {
    let display = |id: FileId| loader.rel_of(id).unwrap_or_default();
    let conditional = &built.conditional;
    let frozen = |s: &Scalar, name: &str| -> Option<Skip> {
        conditional.contains(&s.site.file).then(|| {
            Skip::new(
                ReasonClass::Frozen,
                format!(
                    "${name} is defined in a conditionally included file ({})",
                    display(s.site.file)
                ),
            )
        })
    };
    let ctx = ScopeCtx {
        frozen: &frozen,
        display: &display,
    };
    let global = global_bindings(&built.cfg, defs, &ctx);
    let orphan = (kind == RootKind::Orphan).then(|| root.display.clone());
    let env = Env {
        computed: &inputs.computed,
        orphan: orphan.as_deref(),
    };
    for (name, job) in jobs(&built.cfg) {
        let written = match built.pre.get(name) {
            Some(Value::Map(m)) => Some(m.as_ref()),
            _ => None,
        };
        let scope = job_scope(name, written, job, &global, defs, &ctx);
        for (target_kind, s) in job_targets(job) {
            let value = compose(&s, &scope, defs, &env);
            let gates = [
                built.broken.as_ref(),
                built.pipeline_error.as_ref(),
                scope.failed.as_ref(),
            ];
            project.uses.push(Use {
                kind: target_kind,
                at: s.site.clone(),
                context: format!("job {name}"),
                value: finish(value, gates),
                explicit: false,
                target: Target::Image,
            });
        }
    }
}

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

use pin_core::files::ProjectFiles;
use pin_core::origin::{FileId, Project, Use};
use pin_core::report::{ReasonClass, Skip};

use crate::vars::{Computed, Defs, Env, ScopeCtx, compose, finish, global_bindings, job_scope};
use include::render;
use load::Loader;
use merge::merge_pipeline;
use structure::{apply_default, extend_all, first_broken, jobs, resolve_refs};
use uses::job_targets;
use value::{Scalar, Value};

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

/// Evaluates the project's pipelines (V1b, §F.8). T23: the Main root only.
pub fn evaluate(files: &dyn ProjectFiles, inputs: &Inputs) -> Evaluated {
    let mut out = Evaluated::default();
    let mut loader = Loader::new(files);
    let Ok(root) = loader.load(MAIN) else {
        return out;
    };
    out.roots.push(Root {
        file: root.id,
        rel: root.rel.clone(),
        kind: RootKind::Main,
    });
    let p = merge_pipeline(&mut loader, files, &root, &inputs.computed);
    let pre = p.config;
    let broken = p.broken.first().map(|u| render(u, &pre));
    let conditional = p.conditional;

    // extends, then !reference (the first failure is found before defaults
    // are copied into jobs), then default: (D306, D315).
    let ext = extend_all(&pre);
    let mut cfg = resolve_refs(&ext.config);
    let ref_err = first_broken(&cfg);
    let pipeline_error: Option<Skip> = ext.errors.first().map(|e| e.1.clone()).or(ref_err);
    apply_default(&mut cfg);

    let display = |id: FileId| loader.rel_of(id).unwrap_or_default();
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
    let mut defs = Defs::default();
    let global = global_bindings(&cfg, &mut defs, &ctx);
    let env = Env::new(&inputs.computed);
    for (name, job) in jobs(&cfg) {
        let written = match pre.get(name) {
            Some(Value::Map(m)) => Some(m.as_ref()),
            _ => None,
        };
        let scope = job_scope(name, written, job, &global, &mut defs, &ctx);
        for (kind, s) in job_targets(job) {
            let value = compose(&s, &scope, &defs, &env);
            let gates = [
                broken.as_ref(),
                pipeline_error.as_ref(),
                scope.failed.as_ref(),
            ];
            out.project.uses.push(Use {
                kind,
                at: s.site.clone(),
                context: format!("job {name}"),
                value: finish(value, gates),
                explicit: false,
                target: Target::Image,
            });
        }
    }
    out.project.defs = defs.into_list();
    out
}

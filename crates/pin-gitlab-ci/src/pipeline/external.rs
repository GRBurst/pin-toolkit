//! The external includes of a pipeline (V §6.1, VD46, VD51, VD55, VD59;
//! D458, D506): what `GitLabCi::externals` asks pin-core's follow phase to
//! read.

use std::rc::Rc;

use pin_core::files::ProjectFiles;
use pin_core::follow::{External, OTHER_HOST, PATTERN, Refusal, Scope, Want};
use pin_core::origin::FileId;
use pin_core::plugin::ProjectEnv;

use super::budget;
use super::include::{Cause, IncTarget, config_doc, includes, normalize, server_of};
use super::value::{Map, Value, file_value};
use crate::discover::{PinTarget, discover};
use crate::{predefined, project};

/// The wants of `scope`: the run files' includes (`Scope::Run`), or only
/// the includes of the followed files `Scope::Followed` names.
pub(crate) fn wants(files: &dyn ProjectFiles, env: &ProjectEnv, scope: Scope<'_>) -> Vec<Want> {
    match scope {
        Scope::Run => run_wants(files, env),
        Scope::Followed(_) => Vec::new(),
    }
}

/// One want per external include entry of every run file, in (position,
/// label) order, when the project needs them (VD55). Run files are metered
/// like the model's (`limits.project-units`).
fn run_wants(files: &dyn ProjectFiles, env: &ProjectEnv) -> Vec<Want> {
    let _meter = budget::Meter::start(env.units.unwrap_or(budget::MAX_UNITS));
    let server = server_of(&predefined::computed(&project::facts_of(env)));
    let mut out = Vec::new();
    for f in files.run_files() {
        let Ok(text) = &f.text else { continue };
        if !text.contains("include") || !budget::reserve(budget::file_units(text.len())) {
            continue;
        }
        let Some(config) = config_map(f.id, text) else {
            continue;
        };
        for inc in includes(&config) {
            let alternatives = inc.target.alternatives(&server);
            if !alternatives.is_empty() {
                out.push(want(f.id, inc.written, inc.pos, alternatives));
            }
        }
    }
    if out.is_empty() || !needs_fetch(files) {
        return Vec::new();
    }
    out.sort_by(|a, b| (a.pos, &a.label).cmp(&(b.pos, &b.label)));
    out
}

/// The reads an include of the followed file read as `origin` stands for
/// (D445, D506, D513; VD59): its own host and project; `local:` is a file of
/// the same project and ref (a wildcard or a `$` is refused); a component of
/// another host is refused (S6).
pub(crate) fn nested_alternatives(origin: &External, target: &IncTarget) -> Vec<External> {
    let External::Project {
        host,
        project,
        git_ref,
        ..
    } = origin
    else {
        return Vec::new();
    };
    let refuse = |why: &str| vec![External::Refused(Refusal::Unreadable(why.into()))];
    match target {
        IncTarget::Local(path) | IncTarget::Glob(path) if path.contains(['*', '$']) => {
            refuse(PATTERN)
        }
        IncTarget::Local(path) | IncTarget::Glob(path) => match normalize(path) {
            Ok(file) => vec![External::Project {
                host: host.clone(),
                project: project.clone(),
                git_ref: git_ref.clone(),
                file,
            }],
            Err(Cause::Outside) => refuse("outside the repository"),
            Err(_) => refuse("not found"),
        },
        IncTarget::Component { host: h, .. } if h != host => refuse(OTHER_HOST),
        other => other.alternatives(&Ok(host.clone())),
    }
}

/// The configuration mapping of a run file's text.
fn config_map(id: FileId, text: &str) -> Option<Rc<Map>> {
    let docs = pin_core::yaml::tree(text).ok()?;
    match config_doc(&docs).and_then(|i| file_value(id, text, &docs, i)) {
        Some(Value::Map(config)) => Some(config),
        _ => None,
    }
}

/// VD55 (D458, S39, S44): includes are fetched only when a run file has an
/// image target containing `$` or defines a variable (top level or in a
/// job). Over the whole project: never fewer fetches than per pipeline.
fn needs_fetch(files: &dyn ProjectFiles) -> bool {
    let metered = |text: &str| budget::reserve(budget::file_units(text.len()));
    files.run_files().iter().any(|f| {
        let Ok(text) = &f.text else { return false };
        let dollar = text.contains('$') && metered(text) && dollar_target(text);
        let defines = text.contains("variables") && metered(text);
        dollar || (defines && config_map(f.id, text).is_some_and(|c| defines_variable(&c)))
    })
}

/// An image or service target of `text` whose value holds a `$`.
fn dollar_target(text: &str) -> bool {
    let targets = discover(text).unwrap_or_default();
    targets
        .iter()
        .any(|t| matches!(t, PinTarget::Image { .. }) && t.value().contains('$'))
}

/// A non-empty `variables:` mapping at the top level or in a job.
fn defines_variable(config: &Map) -> bool {
    let set =
        |m: &Map| matches!(m.get("variables"), Some(Value::Map(v)) if v.iter().next().is_some());
    set(config)
        || config
            .iter()
            .any(|(_, v)| matches!(v, Value::Map(job) if set(job)))
}

fn want(file: FileId, label: String, pos: usize, alternatives: Vec<External>) -> Want {
    Want {
        label,
        alternatives,
        in_followed_file: false,
        pos: (file, pos),
    }
}

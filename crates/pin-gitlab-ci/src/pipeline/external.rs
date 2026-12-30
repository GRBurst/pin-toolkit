//! The external includes of a pipeline (V §6.1, VD46, VD51, VD55, VD59;
//! D458, D506): what `GitLabCi::externals` asks pin-core's follow phase to
//! read.

use std::collections::BTreeSet;
use std::rc::Rc;

use pin_core::files::ProjectFiles;
use pin_core::follow::{External, MAX_WANTS_PER_FILE, OTHER_HOST, PATTERN, Refusal, Scope, Want};
use pin_core::origin::FileId;
use pin_core::plugin::ProjectEnv;

use super::budget;
use super::include::{
    Cause, IncTarget, Include, TOO_LONG, config_doc, includes, normalize, server_of,
};
use super::value::{Map, Value, file_value};
use crate::discover::{PinTarget, discover};
use crate::{predefined, project};

/// The wants of `scope`: the run files' includes (`Scope::Run`), or only
/// the includes of the followed files `Scope::Followed` names.
pub(crate) fn wants(files: &dyn ProjectFiles, env: &ProjectEnv, scope: Scope<'_>) -> Vec<Want> {
    match scope {
        Scope::Run => run_wants(files, env),
        Scope::Followed(ids) => followed_wants(files, env, ids),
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
        if let Ok(text) = &f.text {
            out.extend(wants_in(f.id, text, None, &server));
        }
    }
    if out.is_empty() || !needs_fetch(files) {
        return Vec::new();
    }
    out.sort_by(|a, b| (a.pos, &a.label).cmp(&(b.pos, &b.label)));
    out
}

/// The nested includes of the followed files `ids` that were read (`Scope::
/// Followed`): each file is parsed once, any other id is skipped (D445).
fn followed_wants(files: &dyn ProjectFiles, env: &ProjectEnv, ids: &[FileId]) -> Vec<Want> {
    let _meter = budget::Meter::start(env.units.unwrap_or(budget::MAX_UNITS));
    let ids: BTreeSet<FileId> = ids.iter().copied().collect();
    let read = ids.into_iter().filter_map(|id| files.file(id));
    let mut out = Vec::new();
    for f in read {
        if let (Some(origin), Ok(text)) = (&f.external, &f.text) {
            out.extend(wants_in(f.id, text, Some(origin), &Err(String::new())));
        }
    }
    out
}

/// One want per external include entry of file `id` (`text`): written in a
/// run file (`origin` `None`, addressed to `server`) or in the followed file
/// read as `origin`.
fn wants_in(
    id: FileId,
    text: &str,
    origin: Option<&External>,
    server: &Result<String, String>,
) -> Vec<Want> {
    if !text.contains("include") || !budget::reserve(budget::file_units(text.len())) {
        return Vec::new();
    }
    let Some(config) = config_map(id, text) else {
        return Vec::new();
    };
    let reads = |inc: Include| {
        let (label, alternatives) = reads_of(&inc, origin, server);
        let pos = (id, inc.pos);
        let in_followed_file = origin.is_some();
        (!alternatives.is_empty()).then_some(Want {
            label,
            alternatives,
            in_followed_file,
            pos,
        })
    };
    // Of a followed file those that are decided and one, which tells that
    // there are more (D701).
    let most = origin.map_or(usize::MAX, |_| MAX_WANTS_PER_FILE + 1);
    includes(&config).filter_map(reads).take(most).collect()
}

/// The label and the reads of `inc`, written in a run file (`origin`
/// `None`) or in the followed file read as `origin`. A nested `local:` is
/// labelled by its project (`<project>[@<ref>]:<file>`, as a `project:` include is).
pub(crate) fn reads_of(
    inc: &Include,
    origin: Option<&External>,
    server: &Result<String, String>,
) -> (String, Vec<External>) {
    let Some(origin) = origin else {
        return (inc.written.clone(), inc.target.alternatives(server));
    };
    let alts = nested_alternatives(origin, &inc.target);
    let label = match (&inc.target, &alts[..]) {
        (
            IncTarget::Local(_) | IncTarget::Glob(_),
            [
                External::Project {
                    project,
                    git_ref,
                    file,
                    ..
                },
            ],
        ) => {
            let at = git_ref.as_ref().map_or(String::new(), |r| format!("@{r}"));
            format!("{project}{at}:{file}")
        }
        _ => inc.written.clone(),
    };
    (label, alts)
}

/// The reads an include of the followed file read as `origin` stands for
/// (D445, D506, D513; VD59): its own host and project; `local:` is a file of
/// the same project and ref (a wildcard or a `$` is refused); a component of
/// another host is refused (S6).
fn nested_alternatives(origin: &External, target: &IncTarget) -> Vec<External> {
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
        IncTarget::TooLong { .. } => refuse(TOO_LONG),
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
        // Review L4 (D554): compared in `host_key` form (case, `:443`); a
        // match is read on the file's host as written there.
        IncTarget::Component { host: h, .. } if !same_host(h, host) => refuse(OTHER_HOST),
        IncTarget::Component {
            project,
            name,
            version,
            ..
        } => IncTarget::Component {
            host: host.clone(),
            project: project.clone(),
            name: name.clone(),
            version: version.clone(),
        }
        .alternatives(&Ok(host.clone())),
        other => other.alternatives(&Ok(host.clone())),
    }
}

/// `a` and `b` name one host in `host_key` form; an unparseable one never.
fn same_host(a: &str, b: &str) -> bool {
    let key = pin_core::registry_host::host_key;
    key(a).is_some_and(|a| key(b).is_some_and(|b| a == b))
}

/// The configuration mapping of a run file's text.
fn config_map(id: FileId, text: &str) -> Option<Rc<Map>> {
    let docs = pin_core::yaml::tree(text).ok()?;
    match config_doc(&docs).and_then(|i| file_value(id, "", text, &docs, i)) {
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

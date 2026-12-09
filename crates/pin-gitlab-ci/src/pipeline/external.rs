//! The external includes of a pipeline (V §6.1, VD46, VD51, VD55, VD59;
//! D458, D506): what `GitLabCi::externals` asks pin-core's follow phase to
//! read.

use pin_core::files::ProjectFiles;
use pin_core::follow::{External, Scope, Want};
use pin_core::origin::FileId;
use pin_core::plugin::ProjectEnv;

use super::budget;
use super::include::{config_doc, includes, server_of};
use super::value::{Value, file_value};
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
/// label) order. Run files are metered like the model's (`limits.project-units`).
fn run_wants(files: &dyn ProjectFiles, env: &ProjectEnv) -> Vec<Want> {
    let _meter = budget::Meter::start(env.units.unwrap_or(budget::MAX_UNITS));
    let server = server_of(&predefined::computed(&project::facts_of(env)));
    let mut out = Vec::new();
    for f in files.run_files() {
        let Ok(text) = &f.text else { continue };
        if !text.contains("include") || !budget::reserve(budget::file_units(text.len())) {
            continue;
        }
        let Ok(docs) = pin_core::yaml::tree(text) else {
            continue;
        };
        let config = config_doc(&docs).and_then(|i| file_value(f.id, text, &docs, i));
        let Some(Value::Map(config)) = config else {
            continue;
        };
        for inc in includes(&config) {
            let alternatives = inc.target.alternatives(&server);
            if !alternatives.is_empty() {
                out.push(want(f.id, inc.written, inc.pos, alternatives));
            }
        }
    }
    out.sort_by(|a, b| (a.pos, &a.label).cmp(&(b.pos, &b.label)));
    out
}

fn want(file: FileId, label: String, pos: usize, alternatives: Vec<External>) -> Want {
    Want {
        label,
        alternatives,
        in_followed_file: false,
        pos: (file, pos),
    }
}

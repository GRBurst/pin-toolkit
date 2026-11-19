//! Which plugins run, with which kinds, ignore patterns and file globs
//! (spec §6.5, §6.6, §8.2/O1; T-D11, T-D28).

use std::collections::BTreeSet;

use globset::{ErrorKind, Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use pin_core::plugin::{DynPlugin, ImagePaths, KindSet, RefPatterns, Selection};

use crate::cli::Mode;
use crate::config::repo::unknown_plugin;
use crate::config::{Effective, Fatal};
use crate::defaults;
use crate::known::{compiled, compiled_plugin, known};

/// The plugins of one run, in `compiled()` order, and the notices to print
/// (stderr, exit code unaffected).
pub struct Plan {
    pub plugins: Vec<(&'static dyn DynPlugin, Selection, GlobSet)>,
    pub notices: Vec<String>,
}

impl Plan {
    /// The enabled plugin ids, in order.
    pub fn ids(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|(p, ..)| p.id()).collect()
    }
}

/// `plugin {id} not in this build` (exit 2).
fn not_in_build(id: &str) -> Fatal {
    Fatal(format!("plugin {id} not in this build"))
}

/// The plugins `mode` runs. A subcommand/alias runs its plugin (it must be
/// compiled in) and never consults `only`/`skip`, which in that mode can
/// come only from the env (PR-L6). Otherwise a compiled plugin runs unless
/// `only` leaves it out, `skip` names it or `plugins.<id>.run = false`;
/// `only`/`skip` ids must be known, and an `only` id must be compiled in
/// (T-D11); in `Mode::Plugins` (the listing that explains a run) an `only`
/// id that is not compiled in is a notice instead (M5d final L3). In
/// `Mode::All`, a config table for a known plugin that is not compiled in
/// (unless `run = false`) gives a notice, never an error, and so does an
/// `only` id whose `plugins.<id>.run` is `false` (it does not run).
pub fn enable(eff: &Effective, mode: &Mode) -> Result<Plan, Fatal> {
    let mut notices = Vec::new();
    let ids: Vec<&'static str> = match *mode {
        Mode::Plugin(id) => {
            compiled_plugin(id).ok_or_else(|| not_in_build(id))?;
            vec![id]
        }
        // `config show`/`check`/`schema` never enable plugins (`run_mode`
        // returns before): they would explain a run like `Mode::Plugins`.
        Mode::All
        | Mode::Plugins
        | Mode::Config { .. }
        | Mode::ConfigCheck { .. }
        | Mode::ConfigSchema { .. } => {
            let only = eff.only.as_deref();
            for id in only.into_iter().flatten().chain(&eff.skip) {
                if known(id).is_none() {
                    return Err(Fatal(unknown_plugin(id)));
                }
            }
            let unbuilt = only
                .into_iter()
                .flatten()
                .filter(|id| compiled_plugin(id).is_none());
            for id in unbuilt {
                if *mode == Mode::All {
                    return Err(not_in_build(id));
                }
                notices.push(format!(
                    "note: plugin {id} not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)"
                ));
            }
            if *mode == Mode::All {
                // Decision 21 (c): `only` cannot override `run = false`;
                // one note per plugin, however often it is named (final
                // review L4).
                let named: BTreeSet<&String> = only.into_iter().flatten().collect();
                for id in named {
                    if !runs(eff, id) {
                        notices.push(format!(
                            "note: plugin {id} is named by --only/PIN_TOOLKIT_ONLY but plugins.{id}.run = false: nothing ran for it"
                        ));
                    }
                }
                for (id, pl) in &eff.plugins {
                    if compiled_plugin(id).is_none() && pl.run.unwrap_or(defaults::plugin(id).run) {
                        notices.push(format!("skipped (plugin {id} not in this build)"));
                    }
                }
            }
            compiled()
                .iter()
                .map(|p| p.id())
                .filter(|id| only.is_none_or(|o| o.iter().any(|x| x == id)))
                .filter(|id| !eff.skip.iter().any(|x| x == id))
                .filter(|id| runs(eff, id))
                .collect()
        }
    };
    let mut plugins = Vec::with_capacity(ids.len());
    for id in ids {
        let p = compiled_plugin(id).expect("enabled plugins are compiled");
        plugins.push((p, selection(eff, p), globs(eff, p)?));
    }
    Ok(Plan { plugins, notices })
}

/// `plugins.<id>.run`, else the plugin's default.
fn runs(eff: &Effective, id: &str) -> bool {
    let set = eff.plugins.get(id).and_then(|p| p.run);
    set.unwrap_or(defaults::plugin(id).run)
}

/// `p`'s kinds (its defaults, then `plugins.<id>.kinds` for its compiled
/// kinds; unknown kinds are ignored),
/// its `ignore` patterns, its `image-paths` (M5b) and helm's
/// [`pin_core::keys::name::HELM_VALUES_TAG_DIGEST`] (D142).
pub fn selection(eff: &Effective, p: &dyn DynPlugin) -> Selection {
    let mut kinds = KindSet::defaults(p.kinds());
    let pl = eff.plugins.get(p.id());
    for (k, on) in pl.iter().flat_map(|pl| &pl.kinds) {
        if let Some(spec) = p.kinds().iter().find(|s| s.id == k) {
            kinds.set(spec.id, *on);
        }
    }
    Selection {
        kinds,
        ignore: RefPatterns::new(pl.iter().flat_map(|pl| pl.ignore.iter().cloned())),
        // Validated when the config loads (repo file and --image-path); a
        // source that skips it is a bug, never a silent empty selection
        // (review M5 L5).
        image_paths: ImagePaths::parse_all(
            pl.iter()
                .flat_map(|pl| pl.image_paths.iter().map(String::as_str)),
        )
        .expect("image-paths are validated when the config loads"),
        // O2: on unless the config turns it off (D142).
        tag_digest: pl
            .and_then(|pl| pl.tag_digest)
            .unwrap_or(defaults::HELM_VALUES_TAG_DIGEST),
    }
}

/// One `plugins.<id>.files` glob (`*` does not cross `/`), or the message
/// `invalid glob in plugins.{id}.files: {why}` (never the glob itself,
/// decision 17). The repo parser validates every plugin table with it
/// (review-2 L2).
pub fn file_glob(id: &str, g: &str) -> Result<Glob, String> {
    GlobBuilder::new(g)
        .literal_separator(true)
        .build()
        .map_err(|e| format!("invalid glob in plugins.{id}.files: {}", why(e.kind())))
}

/// A glob error without any part of the glob (decision 18): globset's
/// `InvalidRange` text quotes the range's ends and a regex error may
/// quote the pattern.
fn why(kind: &ErrorKind) -> String {
    match kind {
        ErrorKind::InvalidRange(..) => "invalid character range".into(),
        ErrorKind::Regex(_) => "the glob does not compile".into(),
        other => other.to_string(),
    }
}

/// `plugins.<id>.files`, else the plugin's default globs ([`defaults`]).
pub fn files(eff: &Effective, p: &dyn DynPlugin) -> Vec<String> {
    let configured = eff.plugins.get(p.id()).and_then(|pl| pl.files.clone());
    let default = || defaults::plugin(p.id()).files.iter().map(|g| g.to_string());
    configured.unwrap_or_else(|| default().collect())
}

/// [`files`] as globs, matched against the path relative to the git root
/// (`*` does not cross `/`).
fn globs(eff: &Effective, p: &dyn DynPlugin) -> Result<GlobSet, Fatal> {
    let mut set = GlobSetBuilder::new();
    for g in &files(eff, p) {
        set.add(file_glob(p.id(), g).map_err(Fatal)?);
    }
    set.build()
        .map_err(|e| Fatal(format!("plugins.{}.files: {}", p.id(), why(e.kind()))))
}

#[cfg(all(test, feature = "gitlab-ci"))]
mod tests {
    use super::*;
    use crate::config::PluginLayer;
    use crate::known::compiled_plugin;

    /// Review M5 L5: an image path that bypassed the load-time validation
    /// is a bug, not an empty selection (exit 0, nothing pinned).
    #[test]
    #[should_panic(expected = "image-paths are validated when the config loads")]
    fn invalid_image_path_is_a_bug() {
        let mut eff = Effective::fold(&[]);
        eff.plugins.insert(
            "gitlab-ci".into(),
            PluginLayer {
                image_paths: vec!["a..b".into()],
                ..PluginLayer::default()
            },
        );
        let p = compiled_plugin("gitlab-ci").expect("gitlab-ci compiled");
        let _ = selection(&eff, p);
    }
}

#[cfg(all(test, feature = "helm"))]
mod helm_tests {
    use std::path::Path;

    use super::*;
    use crate::config::repo;
    use crate::known::compiled_plugin;

    /// D142: `plugins.helm.values.tag-digest` reaches the helm selection;
    /// without it the O2 default (on).
    #[test]
    fn selection_reads_tag_digest() {
        let helm = compiled_plugin("helm").expect("helm compiled");
        let eff = |text: &str| {
            let layer = repo::parse(Path::new(".pin-toolkit.toml"), text).unwrap();
            Effective::fold(&[layer])
        };
        let off = eff("version = 1\n[plugins.helm]\nvalues = { tag-digest = false }\n");
        assert!(!selection(&off, helm).tag_digest);
        assert!(selection(&eff("version = 1\n"), helm).tag_digest);
        assert!(selection(&eff("version = 1\n[plugins.helm]\nrun = true\n"), helm).tag_digest);
    }
}

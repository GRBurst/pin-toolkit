//! Which plugins run, with which kinds, ignore patterns and file globs
//! (spec §6.5, §6.6, §8.2/O1; T-D11, T-D28).

use std::collections::BTreeSet;
use std::sync::Arc;

use globset::{ErrorKind, Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use pin_core::plugin::{DynPlugin, KindSet, RefPatterns, Selection};
use pin_core::policy::Policy;

use crate::cli::Mode;
use crate::config::repo::unknown_plugin;
use crate::config::{Effective, Fatal};
use crate::defaults;
use crate::known::{compiled, compiled_plugin, known};

/// The plugins of one run, in `compiled()` order, and the notices to print
/// (stderr, exit code unaffected).
pub struct Plan {
    pub plugins: Vec<(&'static dyn DynPlugin, Selection, GlobSet)>,
    pub notices: Vec<PlanNotice>,
}

/// What a plan tells besides its plugins (main spec §14.1 M-P T15, P §10.2,
/// D227): each is a warning of class config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanNotice {
    /// `--only`/`PIN_TOOLKIT_ONLY` names a plugin not in this build (the
    /// `plugins` listing; a run exits 2).
    NamedNotBuilt(String),
    /// `--only` names a plugin whose `plugins.{id}.run` is `false`. Only
    /// true when no project ran it: decided after the run.
    NamedButOff(String),
    /// A config table asks a plugin to run that is not in this build.
    TableNotBuilt(String),
}

impl PlanNotice {
    /// The warning text (no prefix, no escaping).
    pub fn message(&self) -> String {
        match self {
            Self::NamedNotBuilt(id) => format!(
                "plugin {id} not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)"
            ),
            Self::NamedButOff(id) => format!(
                "plugin {id} is named by --only/PIN_TOOLKIT_ONLY but plugins.{id}.run = false: \
                 nothing ran for it"
            ),
            Self::TableNotBuilt(id) => format!("skipped (plugin {id} not in this build)"),
        }
    }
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
        // `config show`/`check`/`schema` and the state commands never
        // enable plugins (`run_mode` returns before): they would explain a
        // run like `Mode::Plugins`.
        Mode::All
        | Mode::Plugins
        | Mode::Config { .. }
        | Mode::ConfigCheck { .. }
        | Mode::ConfigSchema { .. }
        | Mode::StateExport { .. }
        | Mode::StatePrune => {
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
                notices.push(PlanNotice::NamedNotBuilt(id.clone()));
            }
            if *mode == Mode::All {
                // Decision 21 (c): `only` cannot override `run = false`;
                // one notice per plugin, however often it is named (final
                // review L4).
                let named: BTreeSet<&String> = only.into_iter().flatten().collect();
                for id in named {
                    if !runs(eff, id) {
                        notices.push(PlanNotice::NamedButOff(id.clone()));
                    }
                }
                for (id, pl) in &eff.plugins {
                    if compiled_plugin(id).is_none() && pl.run.unwrap_or(defaults::plugin(id).run) {
                        notices.push(PlanNotice::TableNotBuilt(id.clone()));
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

/// `p`'s kinds (every kind minus those every rule combination turns off,
/// P §8.5 `kind_off`, trust-free),
/// its `ignore` patterns, its `image-paths` (M5b), helm's
/// [`pin_core::keys::name::HELM_VALUES_TAG_DIGEST`] (D142) and its repository
/// `aliases`.
pub fn selection(eff: &Effective, p: &dyn DynPlugin) -> Selection {
    let mut kinds = KindSet::defaults(p.kinds());
    let policy = Policy::new(defaults::PIN, eff.rules.clone(), Arc::default())
        .with_anyway(eff.anyway.clone());
    for spec in p.kinds() {
        if policy.kind_off(p.id(), spec.id) {
            kinds.set(spec.id, false);
        }
    }
    let pl = eff.plugins.get(p.id());
    Selection {
        kinds,
        ignore: RefPatterns::new(pl.iter().flat_map(|pl| pl.ignore.iter().cloned())),
        // Parsed when the config loads (repo file and --image-path, P §17
        // item 33).
        image_paths: pl
            .map(|pl| pl.image_paths_parsed.clone())
            .unwrap_or_default(),
        // O2: on unless the config turns it off (D142).
        tag_digest: pl
            .and_then(|pl| pl.tag_digest)
            .unwrap_or(defaults::HELM_VALUES_TAG_DIGEST),
        // D349: the plugin's effective `strict-resolution`.
        strict: eff.strict_resolution_of(p.id()),
        // Only helm's table has the key; the config validated the URLs.
        aliases: pl
            .and_then(|pl| pl.options.as_ref()?.get("aliases")?.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(alias, url)| Some((alias.clone(), url.as_str()?.to_string())))
            .collect(),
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

#[cfg(all(test, feature = "helm"))]
mod helm_tests {
    use std::collections::BTreeMap;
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

    /// `plugins.helm.aliases` reaches the helm selection, and no other.
    #[test]
    fn aliases_reach_the_selection() {
        let helm = compiled_plugin("helm").expect("helm compiled");
        let eff = |text: &str| {
            let layer = repo::parse(Path::new(".pin-toolkit.toml"), text).unwrap();
            Effective::fold(&[layer])
        };
        let set = eff("version = 1\n[plugins.helm]\n\
                       aliases = { stable = \"https://c.example/x\", \"a.b\" = \"oci://r.example/c\" }\n");
        let want = [
            ("a.b", "oci://r.example/c"),
            ("stable", "https://c.example/x"),
        ];
        let want = want.map(|(alias, url)| (alias.to_string(), url.to_string()));
        assert_eq!(selection(&set, helm).aliases, BTreeMap::from(want));
        for unset in ["version = 1\n", "version = 1\n[plugins.helm]\nrun = true\n"] {
            assert!(selection(&eff(unset), helm).aliases.is_empty(), "{unset}");
        }
        #[cfg(feature = "gitlab-ci")]
        {
            let gitlab = compiled_plugin("gitlab-ci").expect("gitlab-ci compiled");
            assert!(selection(&set, gitlab).aliases.is_empty());
        }
    }
}

#[cfg(all(test, feature = "gitlab-ci"))]
mod strict_tests {
    use std::path::Path;

    use super::*;
    use crate::config::{Layer, PluginLayer, global, repo};

    /// Layers in fold order: global, repository, env, CLI.
    const G: usize = 0;
    const R: usize = 1;
    const E: usize = 2;
    const C: usize = 3;

    /// The gitlab-ci `strict` of a run whose layers set the global key
    /// and the plugin key as given (layer index, value).
    fn strict(global: Option<(usize, bool)>, plugin: Option<(usize, bool)>) -> bool {
        let mut layers = vec![Layer::default(); 4];
        if let Some((at, v)) = global {
            layers[at].strict_resolution = Some(v);
        }
        if let Some((at, v)) = plugin {
            let pl = PluginLayer {
                strict_resolution: Some(v),
                ..PluginLayer::default()
            };
            layers[at].plugins.insert("gitlab-ci".into(), pl);
        }
        let gitlab = compiled_plugin("gitlab-ci").expect("gitlab-ci compiled");
        selection(&Effective::fold(&layers), gitlab).strict
    }

    /// §G.3 (D349): the highest layer of the two keys decides; on the
    /// same layer the plugin key wins; neither set: strict.
    #[test]
    fn strict_effective_value_table() {
        let rows = [
            ("G t", Some((G, true)), None, true),
            ("G f", Some((G, false)), None, false),
            (
                "G t, plugin G f (tie)",
                Some((G, true)),
                Some((G, false)),
                false,
            ),
            ("G f, plugin R t", Some((G, false)), Some((R, true)), true),
            (
                "R f, plugin R t (tie)",
                Some((R, false)),
                Some((R, true)),
                true,
            ),
            (
                "CLI --no-strict-resolution vs repo plugin true",
                Some((C, false)),
                Some((R, true)),
                false,
            ),
            ("E f, plugin G t", Some((E, false)), Some((G, true)), false),
            ("neither", None, None, true),
        ];
        for (row, global, plugin, want) in rows {
            assert_eq!(strict(global, plugin), want, "{row}");
        }
    }

    /// D349: the files' keys reach `Selection.strict`: the repository
    /// plugin key, the global plugin key and the global key.
    #[test]
    fn selection_carries_strict() {
        let gitlab = compiled_plugin("gitlab-ci").expect("gitlab-ci compiled");
        let at = |g: &str, r: &str| {
            let g = global::parse(Path::new("config.toml"), &format!("version = 1\n{g}"));
            let r = repo::parse(Path::new(".pin-toolkit.toml"), &format!("version = 1\n{r}"));
            selection(&Effective::fold(&[g.unwrap(), r.unwrap()]), gitlab).strict
        };
        let off = "[plugins.gitlab-ci]\nstrict-resolution = false\n";
        let on = "[plugins.gitlab-ci]\nstrict-resolution = true\n";
        assert!(at("", ""), "default strict");
        assert!(!at("", off), "repo plugin key");
        assert!(!at(off, ""), "global plugin key");
        assert!(!at("strict-resolution = false\n", ""), "global key");
        assert!(
            at("strict-resolution = false\n", on),
            "repo plugin over global key"
        );
    }
}

//! Configuration layers (spec §7.1, D35): every source (repo file, env, CLI;
//! the global file from M5e') produces the same [`Layer`], and
//! [`Effective::fold`] is the one place precedence is decided.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use pin_core::diag::Level;
use pin_core::follow::Slot;
use pin_core::keys;
use pin_core::moved::{MoveAction, MovedSpec, RuleSpec};
use pin_core::plugin::ImagePaths;
use pin_core::policy::anyway::AnywaySettings;
use pin_core::policy::remote_gate::{Entry, GateMode, ModeSource};
use pin_core::policy::{
    PathPrefix, Policy, RegistryPrefix, RemoteReads, Rule, Settings, Style, Subject, What, Where,
    Whose,
};
use pin_core::registry_host::{host_key, is_shared_saas};
use pin_core::report::ErrorEntry;
use pin_core::run::{AgePolicy, Limits, ResolverEnv, Undated, UpdatePolicy};
use pin_core::term::escape;

use crate::cli::{self, Cli};
use crate::{Process, defaults};

use self::global::HostBinding;
use self::owner::EntryKind;
use self::repo::FileKind;

pub mod env;
pub mod global;
pub mod group;
pub mod owner;
pub mod repo;
pub mod schema;
pub mod value;

/// The largest `limits.tag-list-pages` and the largest `limits.tag-list-mib`
/// and `limits.response-mib` (the registry's bounds, `pin_core::keys`).
pub use pin_core::keys::{MAX_LIMIT_MIB, MAX_TAG_LIST_PAGES};

/// One `[limits]` value (global key, env variable or CLI flag, all named
/// as given): an integer from 1 to `max`, or the message to exit 2 with.
pub fn limit_opt(name: &str, v: Option<u64>, max: u32) -> Result<Option<u32>, String> {
    v.map(|v| value::bounded(name, v, 1, u64::from(max)).map(|n| u32::try_from(n).unwrap_or(max)))
        .transpose()
}

/// A plugin id list (`--only`/`--skip`, `PIN_TOOLKIT_ONLY`/`_SKIP`): items
/// trimmed, empty items dropped; nothing left = unset (T-D7, review-2 L1,
/// N3). Ids are checked where they are used (enablement).
pub fn id_list<'a>(items: impl IntoIterator<Item = &'a str>) -> Option<Vec<String>> {
    let ids: Vec<String> = items
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    (!ids.is_empty()).then_some(ids)
}

/// `-q`/`--quiet`, `-v`/`--verbose`, `PIN_TOOLKIT_VERBOSITY` and the global
/// `verbosity` (M4b-3, D81; PD25, PD62): the output level without `debug`
/// (see [`Effective::level`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Verbosity {
    Quiet,
    Default,
    Verbose,
}

impl Verbosity {
    /// The value as `config show` prints it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Default => "default",
            Self::Verbose => "verbose",
        }
    }
}

/// `[pin.resolve-anyway]` rows: `(<key>, <key>-match)` per case.
pub type AnywayRows = [(Option<bool>, Option<String>); 5];

/// One configuration source. `None` (or an empty list/map) = not set here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layer {
    /// The source this layer was read from: the rank and labels of its
    /// `[pin]` rules (D187, D188); set where the run's layers are loaded.
    pub origin: Origin,
    /// `[pin] style` (repo, or `--pin STYLE`; P §8.1, §8.8).
    pub style: Option<Style>,
    /// The label of this layer's base settings rule when `style` came
    /// from a flag (`--pin {arg}`, D188); else the origin's.
    pub style_label: Option<String>,
    /// `pin.own` (repo only, P §8.1, PN4): own, not trusted; replaces
    /// lower layers' list.
    pub own: Option<Vec<RegistryPrefix>>,
    /// `[[pin.rules]]` (P §8.1, §8.2), validated, in file order.
    pub rules: Option<Vec<PinRuleSpec>>,
    pub update: Option<bool>,
    pub update_major: Option<bool>,
    pub min_age_days: Option<u32>,
    pub unknown_age: Option<AgePolicy>,
    /// `[pin] release-age-releases` / `release-age-undated` (D83, D84).
    pub releases: Option<bool>,
    pub undated: Option<Undated>,
    /// `[pin.resolve-anyway]` (repo only; V §5.9, D410), per case in
    /// `AnywayCase::ALL` order: `<key>` and `<key>-match`, each merged
    /// `Last` on its own (`None` = not set here).
    pub anyway: AnywayRows,
    /// `[moved-tags]` (repo, env, CLI; D81): the class settings, the
    /// rules (a higher layer's list replaces the lower ones) and
    /// `--accept-moved`.
    pub moved_git_exact: Option<MoveAction>,
    pub moved_image_exact: Option<MoveAction>,
    pub moved_floating: Option<MoveAction>,
    pub moved_rules: Option<Vec<RuleSpec>>,
    pub accept_moved: Option<bool>,
    pub concurrency: Option<usize>,
    /// `[limits]` (global file, env, CLI only; spec §7.2): the caps of
    /// [`Limits`], each set on its own.
    pub tag_list_pages: Option<u32>,
    pub tag_list_mib: Option<u32>,
    pub response_mib: Option<u32>,
    /// `limits.project-units` (D387; global file, env, CLI): the work units
    /// of one project model.
    pub project_units: Option<u32>,
    /// `[limits]` network knobs (O5, D110; global file and env only):
    /// see [`NetSettings`].
    pub http_timeout_secs: Option<u32>,
    pub helper_timeout_secs: Option<u32>,
    pub retry_attempts: Option<u32>,
    pub retry_base_ms: Option<u32>,
    pub retry_cap_ms: Option<u32>,
    pub retry_budget_secs: Option<u32>,
    pub retry_after_max_secs: Option<u32>,
    /// `[walk] gitignore` / `PIN_TOOLKIT_GITIGNORE` / `--no-gitignore`.
    pub gitignore: Option<bool>,
    pub json: Option<bool>,
    /// `--debug` / `PIN_TOOLKIT_DEBUG` (env and CLI only; D231): read once
    /// here, the fold's [`Effective::debug`].
    pub debug: Option<bool>,
    /// `PIN_TOOLKIT_VARIABLES` / `--variables`, `--no-variables` (env and
    /// CLI only; D288, P §9.5): off adds two `where` rules at its layer.
    pub variables: Option<bool>,
    /// `strict-resolution` (every layer; D349): the model's strict half,
    /// read by the variable pass (V1d-2b).
    pub strict_resolution: Option<bool>,
    pub verbosity: Option<Verbosity>,
    /// `summary` (global, env, CLI; PD41, PD64): the end-of-run summary.
    pub summary: Option<bool>,
    /// `trusted-registries` (global, group, env, CLI; P §11.2): the nearest
    /// file layer that sets it replaces it, env and CLI add (D515).
    pub trusted_registries: Vec<RegistryPrefix>,
    /// `trusted-registries` is set in this layer, `[]` included (D516).
    pub trusted_registries_set: bool,
    /// `trusted-groups` (global only; P §6.1): the entries as written.
    pub trusted_groups: Option<Vec<String>>,
    /// `group-config-in-ci` (global, env, CLI; P §6.1, PD44).
    pub group_config_in_ci: Option<bool>,
    /// `trust-gitlab-registry` (global, env; P §11.4).
    pub trust_gitlab_registry: Option<bool>,
    /// `own-path-api` (every layer; P §9.9).
    pub own_path_api: Option<bool>,
    /// `plugins.<id>.follow` (repo, env, CLI; P §9.6): gitlab-ci's.
    pub follow: Option<bool>,
    /// `plugins.gitlab-ci.api-includes` (every file layer, env, CLI; P §9.9).
    pub api_includes: Option<bool>,
    /// `plugins.gitlab-ci.api-sources` (every file layer, env, CLI; D481).
    pub api_sources: Option<bool>,
    /// `plugins.gitlab-ci.check-upstream` (every file layer, env, CLI; D680).
    pub check_upstream: Option<bool>,
    /// `[plugins.gitlab-ci.sources]` (global, repository; D479): folded key
    /// → (key as written, value).
    pub sources: BTreeMap<String, (String, value::SourceValue)>,
    /// The folder of the global or group file read, as opened (its lexical
    /// parent, not canonical): the base of its relative `sources` paths
    /// (D649).
    pub dir: Option<PathBuf>,
    /// `send-followed-text` (global, env, CLI; P §11.5).
    pub send_followed_text: Option<bool>,
    /// `repo-remote-reads.mode` (global, env, CLI; P §9.10, D250).
    pub repo_remote_reads: Option<GateMode>,
    /// `repo-remote-reads.allow` / `.deny` (global file only; P §9.10):
    /// the entries as written, validated by the global file reader.
    pub remote_allow: Option<Vec<Entry>>,
    pub remote_deny: Option<Vec<Entry>>,
    pub dry_run: Option<bool>,
    pub check: Option<bool>,
    pub only: Option<Vec<String>>,
    pub skip: Option<Vec<String>>,
    /// The primary GitLab host (never from a repo file, §7.3).
    pub gitlab_host: Option<String>,
    /// `[hosts."<host>"]` bindings (global file only, §7.3); replaces
    /// lower layers' map.
    pub hosts: Option<BTreeMap<String, HostBinding>>,
    /// `[plugins.<id>]` by plugin id.
    pub plugins: BTreeMap<String, PluginLayer>,
}

/// One validated `[[pin.rules]]` entry (P §8.2; D186): at least one
/// selector, at least one setting; `index` is its position in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct PinRuleSpec {
    pub what: Option<What>,
    pub where_: Option<Where>,
    pub whose: Option<Whose>,
    pub set: Settings,
    pub index: u16,
    /// The rule's fixed label (`--pin {arg}`, D188); `None`: labelled
    /// `pin.rules[{i}] in {origin}` by its file index (`index`).
    pub label: Option<String>,
}

/// One plugin's settings in one layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginLayer {
    pub run: Option<bool>,
    /// Replaces the plugin's default globs (and lower layers' lists).
    pub files: Option<Vec<String>>,
    /// The nearest file layer that sets it replaces it, env and CLI add
    /// (D515).
    pub ignore: Vec<String>,
    /// `ignore` is set in this layer, `[]` included (D516).
    pub ignore_set: bool,
    /// gitlab-ci: hosts to resolve (replaces lower layers' lists).
    pub gitlab_hosts: Option<Vec<String>>,
    /// gitlab-ci: `image-paths` (design §4), as `ignore`, de-duplicated;
    /// the text `config show` prints.
    pub image_paths: Vec<String>,
    /// `image-paths` is set in this layer, `[]` included (D516).
    pub image_paths_set: bool,
    /// `image_paths` parsed where the layer is built (P §17 item 33):
    /// an invalid path never reaches a selection.
    pub image_paths_parsed: ImagePaths,
    /// helm: [`keys::name::HELM_VALUES_TAG_DIGEST`] (D142); a higher layer wins.
    pub tag_digest: Option<bool>,
    /// gitlab-ci: [`keys::name::GITLAB_CI_STRICT_RESOLUTION`] (D349). In
    /// [`Effective::plugins`] only while it decides (see
    /// [`Effective::strict_resolution_of`]).
    pub strict_resolution: Option<bool>,
    /// Plugin options without a toolkit field (helm `aliases`): validated
    /// when read, taken into the selection ([`crate::enable::selection`]).
    pub options: Option<toml::Table>,
}

/// The network knobs of one run (`limits.http-timeout-secs` …
/// `limits.retry-after-max-secs`, O5); `apply` hands them to the
/// resolvers' `NetConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetSettings {
    pub http_timeout_secs: u64,
    pub helper_timeout_secs: u64,
    pub retry_attempts: u32,
    pub retry_base_ms: u64,
    pub retry_cap_ms: u64,
    pub retry_budget_secs: u64,
    pub retry_after_max_secs: u64,
}

impl Default for NetSettings {
    fn default() -> Self {
        Self {
            http_timeout_secs: keys::DEFAULT_HTTP_TIMEOUT_SECS,
            helper_timeout_secs: keys::DEFAULT_HELPER_TIMEOUT_SECS,
            retry_attempts: keys::DEFAULT_RETRY_ATTEMPTS,
            retry_base_ms: keys::DEFAULT_RETRY_BASE_MS,
            retry_cap_ms: keys::DEFAULT_RETRY_CAP_MS,
            retry_budget_secs: keys::DEFAULT_RETRY_BUDGET_SECS,
            retry_after_max_secs: keys::DEFAULT_RETRY_AFTER_MAX_SECS,
        }
    }
}

/// Hand the folded resource caps and network knobs to the resolvers.
pub(crate) fn apply(eff: &Effective, renv: &mut ResolverEnv) {
    use std::time::Duration;
    let n = &eff.net;
    renv.limits = eff.limits;
    renv.net.timeout = Duration::from_secs(n.http_timeout_secs);
    renv.net.helper_timeout = Duration::from_secs(n.helper_timeout_secs);
    let r = &mut renv.net.retry;
    r.max_attempts = n.retry_attempts;
    r.base = Duration::from_millis(n.retry_base_ms);
    r.cap = Duration::from_millis(n.retry_cap_ms);
    r.budget = Duration::from_secs(n.retry_budget_secs);
    r.max_retry_after = Duration::from_secs(n.retry_after_max_secs);
}

/// The folded configuration of one run.
#[derive(Debug, Clone, PartialEq)]
pub struct Effective {
    /// `pin.style` of the base settings (P §8.1).
    pub style: Style,
    /// `[pin.resolve-anyway]` (V §5.9, D410): every case off unless set.
    pub anyway: AnywaySettings,
    /// `pin.own`: registry prefixes whose references are own, not ours
    /// (P §8.1, PN4).
    pub own: Vec<RegistryPrefix>,
    /// The `[pin]` rules in ascending precedence (D187): the built-in
    /// rules, then per layer its base settings as a selector-less rule and
    /// its `[[pin.rules]]`, sorted by `Rule::key`, labelled (D188).
    pub rules: Vec<Rule>,
    pub update: UpdatePolicy,
    /// The moved-tag guard as configured (D81); lib.rs compiles it.
    pub moved: MovedSpec,
    pub concurrency: usize,
    /// The resource caps of the resolvers (`[limits]`).
    pub limits: Limits,
    /// `limits.project-units` (D387): the work units of one project model;
    /// read by the variable pass (V1d-2b, `ProjectEnv.units`).
    pub project_units: usize,
    /// The network knobs (`[limits]`, O5).
    pub net: NetSettings,
    /// Honour `.gitignore` and git's excludes (default true).
    pub gitignore: bool,
    pub json: bool,
    /// `--debug` / `PIN_TOOLKIT_DEBUG` (D231): the debug trace on stderr
    /// (P §10.1); no file key.
    pub debug: bool,
    /// `variables` (D288): `false` turns the `variable` and
    /// `variable-part` rows off through two rules ([`Effective::rules`]).
    pub variables: bool,
    /// `strict-resolution` (D349): strict model resolution (a no-match
    /// include glob blocks); read by the variable pass (V1d-2b).
    pub strict_resolution: bool,
    /// `verbosity` (`-q`, `-v`, env, global; PD62): `quiet` hides the
    /// `ok`/`skipped` rows (PD27) and the notes/warnings below `default`.
    pub verbosity: Verbosity,
    /// `summary` (P §10.6, PD41): the end-of-run summary on stderr.
    pub summary: bool,
    /// `trusted-registries`: the built-in entries, then global ++ env ++
    /// CLI (P §11.2; the derived own path is added per project).
    pub trusted_registries: Vec<RegistryPrefix>,
    /// `trust-gitlab-registry`: a self-managed GitLab's whole registry
    /// host is ours (P §11.4; never a public host).
    pub trust_gitlab_registry: bool,
    /// `trusted-groups` as written (P §6.1); resolved by `load_run`.
    pub trusted_groups: Vec<String>,
    /// `group-config-in-ci` (P §6.1): group configs apply in CI too.
    pub group_config_in_ci: bool,
    /// `own-path-api`: ask the projects API for the derived own registry
    /// path (P §9.9, §11.2 step 3).
    pub own_path_api: bool,
    /// `plugins.gitlab-ci.follow` (P §9.6): external includes are read.
    pub follow: bool,
    /// `plugins.gitlab-ci.api-includes` (P §9.9): the Files API may be used.
    pub api_includes: bool,
    /// `plugins.gitlab-ci.api-sources` (D481): `sources` URL entries are read.
    pub api_sources: bool,
    /// `plugins.gitlab-ci.check-upstream` (D680): GitLab is asked before a
    /// local copy at a branch.
    pub check_upstream: bool,
    /// `[plugins.gitlab-ci.sources]` per slot, nearest layer per key (D472).
    pub sources: EffSources,
    /// `send-followed-text` (P §11.5): text of followed files may reach an
    /// untrusted registry.
    pub send_followed_text: bool,
    /// `repo-remote-reads.mode`: what a repository's own remote-read
    /// switches get (P §9.10, D250).
    pub repo_remote_reads: GateMode,
    /// `repo-remote-reads.allow` / `.deny`, in file order (global only).
    pub remote_allow: Vec<Entry>,
    pub remote_deny: Vec<Entry>,
    /// `dry_run ∨ check`.
    pub dry_run: bool,
    pub check: bool,
    pub only: Option<Vec<String>>,
    pub skip: Vec<String>,
    pub gitlab_host: Option<String>,
    pub hosts: BTreeMap<String, HostBinding>,
    pub plugins: BTreeMap<String, PluginLayer>,
}

impl Effective {
    /// Fold `layers`, lowest precedence first (T-D4, T-D5): scalars and the
    /// `files`/`gitlab-hosts`/`only`/`skip` lists and the `hosts` map take
    /// the last layer that sets them, the nearest file layer that sets a
    /// `Nearest*` list (`ignore`) replaces it and env and CLI add (D515);
    /// unset fields get the built-in defaults. `check` implies
    /// `dry_run`.
    pub fn fold(layers: &[Layer]) -> Self {
        Self::fold_at(layers, &BTreeSet::new())
    }

    /// [`Effective::fold`] where the `sources` of the layers in `repo_at`
    /// (indices, not necessarily contiguous, D609) take the repository
    /// slot whatever their origin: the gated root file, a project's own
    /// group files in a trusted group (D592, PD46, D601, D608).
    pub fn fold_at(layers: &[Layer], repo_at: &BTreeSet<usize>) -> Self {
        let mut acc = Layer::default();
        for l in layers {
            acc.merge(l);
        }
        let check = acc.check.unwrap_or(false);
        let d = &defaults::PIN.update;
        Self {
            style: acc.style.unwrap_or(defaults::PIN.style),
            anyway: anyway_settings(&acc.anyway),
            own: acc.own.unwrap_or_else(|| {
                let entry = |e: &&str| RegistryPrefix::parse_entry(e).ok();
                defaults::PIN_OWN.iter().filter_map(entry).collect()
            }),
            rules: fold_rules(layers),
            update: UpdatePolicy {
                enabled: acc.update.unwrap_or(d.enabled),
                allow_major: acc.update_major.unwrap_or(d.allow_major),
                min_age_days: acc.min_age_days.unwrap_or(d.min_age_days),
                unknown_age: acc.unknown_age.unwrap_or(d.unknown_age),
                releases: acc.releases.unwrap_or(d.releases),
                undated: acc.undated.unwrap_or(d.undated),
            },
            moved: MovedSpec {
                rules: acc
                    .moved_rules
                    .unwrap_or_else(|| defaults::MOVED_RULES.to_vec()),
                accept: acc.accept_moved.unwrap_or(false),
                ..moved_defaults(
                    acc.moved_git_exact,
                    acc.moved_image_exact,
                    acc.moved_floating,
                )
            },
            concurrency: acc.concurrency.unwrap_or(defaults::CONCURRENCY),
            limits: {
                let d = Limits::default();
                Limits {
                    tag_list_pages: acc.tag_list_pages.unwrap_or(d.tag_list_pages),
                    tag_list_mib: acc.tag_list_mib.unwrap_or(d.tag_list_mib),
                    response_mib: acc.response_mib.unwrap_or(d.response_mib),
                }
            },
            project_units: acc
                .project_units
                .map_or(keys::DEFAULT_PROJECT_UNITS, |n| n as usize),
            net: {
                let d = NetSettings::default();
                let or = |v: Option<u32>, d: u64| v.map_or(d, u64::from);
                NetSettings {
                    http_timeout_secs: or(acc.http_timeout_secs, d.http_timeout_secs),
                    helper_timeout_secs: or(acc.helper_timeout_secs, d.helper_timeout_secs),
                    retry_attempts: acc.retry_attempts.unwrap_or(d.retry_attempts),
                    retry_base_ms: or(acc.retry_base_ms, d.retry_base_ms),
                    retry_cap_ms: or(acc.retry_cap_ms, d.retry_cap_ms),
                    retry_budget_secs: or(acc.retry_budget_secs, d.retry_budget_secs),
                    retry_after_max_secs: or(acc.retry_after_max_secs, d.retry_after_max_secs),
                }
            },
            gitignore: acc.gitignore.unwrap_or(defaults::GITIGNORE),
            json: acc.json.unwrap_or(defaults::JSON),
            debug: acc.debug.unwrap_or(false),
            variables: acc.variables.unwrap_or(defaults::VARIABLES),
            strict_resolution: acc.strict_resolution.unwrap_or(defaults::STRICT_RESOLUTION),
            verbosity: acc.verbosity.unwrap_or(defaults::VERBOSITY),
            summary: acc.summary.unwrap_or(defaults::SUMMARY),
            trusted_registries: {
                let entry = |e: &&str| RegistryPrefix::parse_entry(e).ok();
                let built_in = defaults::TRUSTED_REGISTRIES.iter().filter_map(entry);
                built_in.chain(acc.trusted_registries).collect()
            },
            trust_gitlab_registry: acc
                .trust_gitlab_registry
                .unwrap_or(defaults::TRUST_GITLAB_REGISTRY),
            trusted_groups: acc.trusted_groups.unwrap_or_default(),
            group_config_in_ci: acc.group_config_in_ci.unwrap_or(false),
            own_path_api: acc.own_path_api.unwrap_or(defaults::OWN_PATH_API),
            follow: acc.follow.unwrap_or(defaults::FOLLOW),
            api_includes: acc.api_includes.unwrap_or(defaults::API_INCLUDES),
            api_sources: acc.api_sources.unwrap_or(defaults::API_SOURCES),
            check_upstream: acc.check_upstream.unwrap_or(defaults::CHECK_UPSTREAM),
            sources: fold_sources(layers, repo_at),
            send_followed_text: acc
                .send_followed_text
                .unwrap_or(defaults::SEND_FOLLOWED_TEXT),
            repo_remote_reads: acc.repo_remote_reads.unwrap_or(defaults::REPO_REMOTE_READS),
            remote_allow: acc.remote_allow.unwrap_or_default(),
            remote_deny: acc.remote_deny.unwrap_or_default(),
            dry_run: acc.dry_run.unwrap_or(false) || check,
            check,
            only: acc.only,
            skip: acc.skip.unwrap_or_default(),
            gitlab_host: acc.gitlab_host,
            hosts: acc.hosts.unwrap_or_default(),
            plugins: strict_where_deciding(layers, acc.plugins),
        }
    }
}

/// D349: a plugin's `strict-resolution` stays only where it decides, i.e.
/// its highest layer is not below the global key's (a tie: the plugin key).
fn strict_where_deciding(
    layers: &[Layer],
    mut plugins: BTreeMap<String, PluginLayer>,
) -> BTreeMap<String, PluginLayer> {
    let global_at = layers.iter().rposition(|l| l.strict_resolution.is_some());
    for (id, p) in &mut plugins {
        let set = |l: &Layer| {
            l.plugins
                .get(id)
                .is_some_and(|x| x.strict_resolution.is_some())
        };
        if layers.iter().rposition(set) < global_at {
            p.strict_resolution = None;
        }
    }
    plugins
}

impl Effective {
    /// `strict-resolution` for plugin `id` (D349): its plugin key where
    /// that decides, else the global key.
    pub fn strict_resolution_of(&self, id: &str) -> bool {
        self.plugins
            .get(id)
            .and_then(|p| p.strict_resolution)
            .unwrap_or(self.strict_resolution)
    }

    /// The output level (P §10.1, PD26): `debug` overrides `verbosity`.
    pub fn level(&self) -> Level {
        if self.debug {
            return Level::Debug;
        }
        match self.verbosity {
            Verbosity::Quiet => Level::Quiet,
            Verbosity::Default => Level::Default,
            Verbosity::Verbose => Level::Verbose,
        }
    }
}

/// The precedence rank of a layer's rules (D187, D517): the built-in
/// rules 0, group layer i (0 = outermost) `RANK_GROUP_BASE + i`, then
/// repo, env, CLI above any group depth (the global file has no `[pin]`).
/// `Policy::new` re-sorts by rank first, so only a higher rank makes an
/// inner layer beat an outer layer's more specific rule.
pub const RANK_DEFAULTS: u16 = 0;
pub const RANK_GROUP_BASE: u16 = 1;
pub const RANK_REPO: u16 = u16::MAX - 2;
pub const RANK_ENV: u16 = u16::MAX - 1;
pub const RANK_CLI: u16 = u16::MAX;

/// `r` is the rank of a group layer's rules.
pub fn is_group_rank(r: u16) -> bool {
    (RANK_GROUP_BASE..RANK_REPO).contains(&r)
}

impl Origin {
    /// [`RANK_DEFAULTS`] … [`RANK_CLI`].
    pub fn rank(self) -> u16 {
        match self {
            Origin::Default | Origin::Global => RANK_DEFAULTS,
            Origin::Group => RANK_GROUP_BASE,
            Origin::Repo => RANK_REPO,
            Origin::Env => RANK_ENV,
            Origin::Cli => RANK_CLI,
        }
    }

    /// The label of this layer's base settings rule (D188).
    fn base_label(self) -> String {
        match self {
            Origin::Default => "defaults".into(),
            Origin::Repo => "pin in repo".into(),
            o => o.to_string(),
        }
    }
}

impl Layer {
    /// This layer as read from `origin`.
    fn tagged(self, origin: Origin) -> Self {
        Self { origin, ..self }
    }

    /// This layer as read from the file opened at `path`: its folder is
    /// the path's lexical parent. Never canonical: a linked global file
    /// (D255) would give the store's folder (D649).
    fn opened_at(self, path: &Path) -> Self {
        let dir = path.parent().map(Path::to_path_buf);
        Self { dir, ..self }
    }

    /// The `[pin]` scalars and style this layer sets.
    fn base_settings(&self) -> Settings {
        Settings {
            style: self.style,
            update: self.update,
            update_major: self.update_major,
            min_age_days: self.min_age_days,
            release_age_unknown: self.unknown_age,
            release_age_releases: self.releases,
            release_age_undated: self.undated,
        }
    }
}

/// A rule at `(rank, index)`; its key counts the selectors and whether
/// `what` names a kind (D187).
fn rule_of(
    what: Option<What>,
    where_: Option<Where>,
    whose: Option<Whose>,
    set: Settings,
    (rank, index): (u16, u16),
    label: String,
) -> Rule {
    let kind = u8::from(what.as_ref().is_some_and(|w| w.kind.is_some()));
    let mut rule = Rule {
        what,
        where_,
        whose,
        set,
        key: (rank, 0, kind, index),
        label,
    };
    rule.key.1 = rule.selectors();
    rule
}

/// The rules of `layers` (lowest first) in ascending precedence (F.13):
/// [`defaults::RULES`], then per layer its base settings (when it sets
/// any) and its `[[pin.rules]]`, sorted by key (layers of one rank by
/// position). Each layer rule without a fixed label (`--pin {arg}`) is
/// labelled with its index in its file as written, whatever its place in
/// the order (D188 amended: T40 M2). The layer that sets the effective
/// `variables = false` gets [`variables_off`] before its own rules.
fn fold_rules(layers: &[Layer]) -> Vec<Rule> {
    let defaults = defaults::RULES.iter().enumerate().map(|(i, d)| {
        let what = d.what.map(|(plugin, kind)| What {
            plugin: plugin.into(),
            kind: kind.map(Into::into),
        });
        let at = (RANK_DEFAULTS, u16::try_from(i).unwrap_or(u16::MAX));
        let rule = rule_of(what, d.where_, d.whose, d.set, at, "defaults".into());
        (0, rule)
    });
    let mut rules: Vec<(usize, Rule)> = defaults.collect();
    let off_at = layers.iter().rposition(|l| l.variables.is_some());
    let off_at = off_at.filter(|&i| layers[i].variables == Some(false));
    let mut group = 0;
    for (pos, l) in layers.iter().enumerate() {
        let (o, mut rank) = (l.origin, l.origin.rank());
        if o == Origin::Group {
            // D517: group layer i (0 = outermost) ranks `RANK_GROUP_BASE + i`.
            rank = rank.saturating_add(group);
            group += 1;
        }
        let base = l.base_settings();
        if !base.is_empty() {
            let label = l.style_label.clone().unwrap_or_else(|| o.base_label());
            let rule = rule_of(None, None, None, base, (rank, 0), label);
            rules.push((pos + 1, rule));
        }
        if off_at == Some(pos) {
            rules.extend(variables_off(o).map(|r| (pos + 1, r)));
        }
        for s in l.rules.iter().flatten() {
            let at = (rank, s.index);
            let label = (s.label.clone())
                .unwrap_or_else(|| format!("{}[{}] in {o}", keys::name::PIN_RULES, s.index));
            let rule = rule_of(s.what.clone(), s.where_, s.whose, s.set, at, label);
            rules.push((pos + 1, rule));
        }
    }
    rules.sort_by_key(|(pos, r)| (r.key.0, *pos, r.key.1, r.key.2, r.key.3));
    rules.into_iter().map(|(_, r)| r).collect()
}

/// The two rules of `variables = false` at the layer `o` (P §9.5, D288):
/// `where = "variable"` and `where = "variable-part"`, `style = "off"`,
/// labelled `PIN_TOOLKIT_VARIABLES` (env) or `--no-variables` (CLI).
fn variables_off(o: Origin) -> [Rule; 2] {
    let key = keys::get(keys::name::VARIABLES).expect("a registry key");
    let label = match o {
        Origin::Env => key.env.unwrap_or_default(),
        _ => key.flags.last().copied().unwrap_or_default(),
    };
    let off = Settings {
        style: Some(Style::Off),
        ..Settings::NONE
    };
    [Where::Variable, Where::VariablePart]
        .map(|w| rule_of(None, Some(w), None, off, (o.rank(), 0), label.into()))
}

/// The moved-tag classes, each set or [`defaults`]' value; no rules, not
/// accepted.
pub(crate) fn moved_defaults(
    git_exact: Option<MoveAction>,
    image_exact: Option<MoveAction>,
    floating: Option<MoveAction>,
) -> MovedSpec {
    MovedSpec {
        git_exact: git_exact.unwrap_or(defaults::MOVED_GIT_EXACT),
        image_exact: image_exact.unwrap_or(defaults::MOVED_IMAGE_EXACT),
        floating: floating.unwrap_or(defaults::MOVED_FLOATING),
        rules: Vec::new(),
        accept: false,
    }
}

/// The folded resolve-anyway settings. Each `-match` was compiled when its
/// layer was read (repo.rs), so `None` here cannot happen; all off is the
/// safe answer.
fn anyway_settings(rows: &[(Option<bool>, Option<String>); 5]) -> AnywaySettings {
    let spec = std::array::from_fn(|i| {
        let (all, re) = &rows[i];
        (all.unwrap_or(false), re.as_deref().unwrap_or(""))
    });
    AnywaySettings::new(spec).unwrap_or_default()
}

/// `*dst = src` when `src` is set.
fn over<T: Clone>(dst: &mut Option<T>, src: &Option<T>) {
    if src.is_some() {
        dst.clone_from(src);
    }
}

impl Layer {
    /// Apply the higher layer `h` on top of `self`.
    fn merge(&mut self, h: &Layer) {
        over(&mut self.style, &h.style);
        over(&mut self.own, &h.own);
        over(&mut self.update, &h.update);
        over(&mut self.update_major, &h.update_major);
        over(&mut self.min_age_days, &h.min_age_days);
        over(&mut self.unknown_age, &h.unknown_age);
        over(&mut self.releases, &h.releases);
        over(&mut self.undated, &h.undated);
        for (dst, src) in self.anyway.iter_mut().zip(&h.anyway) {
            over(&mut dst.0, &src.0);
            over(&mut dst.1, &src.1);
        }
        over(&mut self.moved_git_exact, &h.moved_git_exact);
        over(&mut self.moved_image_exact, &h.moved_image_exact);
        over(&mut self.moved_floating, &h.moved_floating);
        over(&mut self.moved_rules, &h.moved_rules);
        over(&mut self.accept_moved, &h.accept_moved);
        over(&mut self.concurrency, &h.concurrency);
        over(&mut self.tag_list_pages, &h.tag_list_pages);
        over(&mut self.tag_list_mib, &h.tag_list_mib);
        over(&mut self.response_mib, &h.response_mib);
        over(&mut self.project_units, &h.project_units);
        over(&mut self.http_timeout_secs, &h.http_timeout_secs);
        over(&mut self.helper_timeout_secs, &h.helper_timeout_secs);
        over(&mut self.retry_attempts, &h.retry_attempts);
        over(&mut self.retry_base_ms, &h.retry_base_ms);
        over(&mut self.retry_cap_ms, &h.retry_cap_ms);
        over(&mut self.retry_budget_secs, &h.retry_budget_secs);
        over(&mut self.retry_after_max_secs, &h.retry_after_max_secs);
        over(&mut self.gitignore, &h.gitignore);
        over(&mut self.json, &h.json);
        over(&mut self.debug, &h.debug);
        over(&mut self.variables, &h.variables);
        over(&mut self.strict_resolution, &h.strict_resolution);
        over(&mut self.verbosity, &h.verbosity);
        over(&mut self.summary, &h.summary);
        let file = h.origin.is_file();
        merge_list(
            &mut self.trusted_registries,
            &mut self.trusted_registries_set,
            (&h.trusted_registries, h.trusted_registries_set),
            file,
            false,
        );
        over(&mut self.trust_gitlab_registry, &h.trust_gitlab_registry);
        over(&mut self.trusted_groups, &h.trusted_groups);
        over(&mut self.group_config_in_ci, &h.group_config_in_ci);
        over(&mut self.own_path_api, &h.own_path_api);
        over(&mut self.follow, &h.follow);
        over(&mut self.api_includes, &h.api_includes);
        over(&mut self.api_sources, &h.api_sources);
        over(&mut self.check_upstream, &h.check_upstream);
        over(&mut self.send_followed_text, &h.send_followed_text);
        over(&mut self.repo_remote_reads, &h.repo_remote_reads);
        over(&mut self.remote_allow, &h.remote_allow);
        over(&mut self.remote_deny, &h.remote_deny);
        over(&mut self.dry_run, &h.dry_run);
        over(&mut self.check, &h.check);
        over(&mut self.only, &h.only);
        over(&mut self.skip, &h.skip);
        over(&mut self.gitlab_host, &h.gitlab_host);
        over(&mut self.hosts, &h.hosts);
        for (id, p) in &h.plugins {
            self.plugins.entry(id.clone()).or_default().merge(p, file);
        }
    }
}

/// A `Nearest*` list (P §6.2, D515, D516): a file layer that sets it
/// replaces it (`[]` clears); env and CLI add (`dedup`: a repeated entry
/// stays at its first place).
fn merge_list<T: Clone + PartialEq>(
    acc: &mut Vec<T>,
    acc_set: &mut bool,
    (other, other_set): (&[T], bool),
    file: bool,
    dedup: bool,
) {
    if file {
        if !other_set {
            return;
        }
        acc.clear();
        *acc_set = true;
    }
    for v in other {
        if !dedup || !acc.contains(v) {
            acc.push(v.clone());
        }
    }
}

impl PluginLayer {
    /// Apply the higher layer `h` on top of `self`; `file`: `h` is a
    /// config file layer ([`Origin::is_file`]).
    fn merge(&mut self, h: &PluginLayer, file: bool) {
        over(&mut self.run, &h.run);
        over(&mut self.files, &h.files);
        let ignore = (&h.ignore[..], h.ignore_set);
        merge_list(&mut self.ignore, &mut self.ignore_set, ignore, file, false);
        let paths = (&h.image_paths[..], h.image_paths_set);
        merge_list(
            &mut self.image_paths,
            &mut self.image_paths_set,
            paths,
            file,
            true,
        );
        if file && h.image_paths_set {
            self.image_paths_parsed = ImagePaths::default();
        }
        if !file || h.image_paths_set {
            self.image_paths_parsed.extend(&h.image_paths_parsed);
        }
        over(&mut self.gitlab_hosts, &h.gitlab_hosts);
        over(&mut self.tag_digest, &h.tag_digest);
        over(&mut self.strict_resolution, &h.strict_resolution);
        over(&mut self.options, &h.options);
    }
}

/// The repo config file name at each project root.
pub const REPO_FILE: &str = ".pin-toolkit.toml";

/// The hosts allowed to receive remote reads (P §9.11 rev 8.3, D211): the
/// primary by default ([`primary_reads_by_default`]) and every
/// `kind = "gitlab"` entry with `remote-reads = true` (or implied by
/// `remote-read-paths`), keyed by [`host_key`] (`h:443` is `h`); an
/// entry's `remote-read-paths` narrow its host, else any project path.
pub fn remote_reads(eff: &Effective, primary: &str) -> RemoteReads {
    let mut hosts = BTreeMap::new();
    if primary_reads_by_default(eff, primary) {
        hosts.extend(host_key(primary).map(|k| (k, None)));
    }
    for (h, b) in &eff.hosts {
        if let (Some(k), Some(true)) = (host_key(h), b.remote_reads()) {
            hosts.insert(k, read_prefixes(b));
        }
    }
    RemoteReads { hosts }
}

/// A gitlab binding's `remote-read-paths` as `PathPrefix`es (checked at
/// load).
fn read_prefixes(b: &HostBinding) -> Option<Vec<PathPrefix>> {
    let HostBinding::Gitlab {
        remote_read_paths: Some(paths),
        ..
    } = b
    else {
        return None;
    };
    Some(paths.iter().filter_map(|p| PathPrefix::parse(p)).collect())
}

/// `primary` is allowed without an entry saying so: the default allows
/// it, it is not a shared SaaS host and no entry for it says
/// `remote-reads = false`.
pub fn primary_reads_by_default(eff: &Effective, primary: &str) -> bool {
    let Some(key) = host_key(primary) else {
        return false;
    };
    let off = eff
        .hosts
        .iter()
        .any(|(h, b)| host_key(h).as_ref() == Some(&key) && b.remote_reads() == Some(false));
    defaults::REMOTE_READS_PRIMARY_ALLOWED && !is_shared_saas(&key) && !off
}

/// The [`host_key`]s of the `kind = "gitlab"` entries with
/// `remote-reads = true` (or implied by `remote-read-paths`).
pub fn reads_entries(eff: &Effective) -> impl Iterator<Item = String> + '_ {
    eff.hosts
        .iter()
        .filter(|(_, b)| b.remote_reads() == Some(true))
        .filter_map(|(h, _)| host_key(h))
}

/// The global config file: `<config dir>/pin-toolkit/config.toml`, where
/// the config dir is `$XDG_CONFIG_HOME` when it is non-empty and absolute
/// (the XDG rule: a relative value is invalid and ignored), else
/// `$HOME/.config` when `HOME` is non-empty and absolute (the same on
/// macOS, §7.1). `None` when neither gives a directory. A relative value
/// counts as unset: it would put the trusted file (`[hosts]` token
/// bindings) inside the scanned repository (review M4c L3). Pure: `env`
/// is the process env map read at the edge.
pub fn global_path(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let absolute = |k: &str| env.get(k).map(Path::new).filter(|p| p.is_absolute());
    let dir = absolute("XDG_CONFIG_HOME")
        .map(Path::to_path_buf)
        .or_else(|| absolute("HOME").map(|h| h.join(".config")))?;
    Some(dir.join("pin-toolkit").join("config.toml"))
}

/// The state file of remembered remote-read answers (P §9.10, F.12):
/// `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` when `XDG_STATE_HOME` is
/// absolute, else `$HOME/.local/state/…` when `HOME` is absolute, else none.
/// Relative values are ignored. Pure: the env map is read by the caller.
pub fn state_path(env: &BTreeMap<String, String>) -> Option<(PathBuf, Origin)> {
    let absolute = |k: &str| env.get(k).map(Path::new).filter(|p| p.is_absolute());
    absolute("XDG_STATE_HOME")
        .map(|d| (d.join("pin-toolkit").join("remote-reads.toml"), Origin::Env))
        .or_else(|| {
            absolute("HOME").map(|h| {
                let path = h.join(".local/state/pin-toolkit/remote-reads.toml");
                (path, Origin::Default)
            })
        })
}

/// The effective `[plugins.gitlab-ci.sources]` entries (D472, D482): the
/// repository slot and the trusted slot (global; with its origin).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffSources {
    pub repo: BTreeMap<String, (String, value::SourceValue)>,
    pub trusted: BTreeMap<String, (String, value::SourceValue, Origin)>,
    /// Folded key → [`Layer::dir`] of the layer whose trusted entry won
    /// (D649).
    pub bases: BTreeMap<String, PathBuf>,
}

/// The `[plugins.gitlab-ci.sources]` slot of a layer of `origin` (D472);
/// `None`: the layer cannot set the table. Exhaustive, no `_`: a new
/// `Origin` (M-G's group layer) must decide here (§N).
fn slot_of(o: Origin) -> Option<Slot> {
    match o {
        Origin::Repo => Some(Slot::Repo),
        // A trusted group is trusted like the global (D591, P §11.6).
        Origin::Global | Origin::Group => Some(Slot::Trusted),
        Origin::Default | Origin::Env | Origin::Cli => None,
    }
}

/// The effective `sources` of `layers` (lowest first): per slot and folded
/// key the nearest layer's entry (V §9 "merge per key", D472), a trusted
/// one with its layer's folder (D649); the layers at `repo_at` are in the
/// repository slot, the nearest winning (D592, D601).
fn fold_sources(layers: &[Layer], repo_at: &BTreeSet<usize>) -> EffSources {
    let mut out = EffSources::default();
    for (i, l) in layers.iter().enumerate().rev() {
        let slot = match repo_at.contains(&i) {
            true => Some(Slot::Repo),
            false => slot_of(l.origin),
        };
        for (key, (written, v)) in &l.sources {
            match slot {
                Some(Slot::Repo) => {
                    let entry = (written.clone(), v.clone());
                    out.repo.entry(key.clone()).or_insert(entry);
                }
                Some(Slot::Trusted) => {
                    if out.trusted.contains_key(key) {
                        continue;
                    }
                    let entry = (written.clone(), v.clone(), l.origin);
                    out.trusted.insert(key.clone(), entry);
                    if let Some(dir) = &l.dir {
                        out.bases.insert(key.clone(), dir.clone());
                    }
                }
                None => {}
            }
        }
    }
    out
}

/// Where a configuration value comes from (`config show --origin`): the
/// layer order of [`Effective::fold`], lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    Default,
    Global,
    /// A group `.pin-toolkit.toml` (P §6.1); one label for every group
    /// layer (PD15).
    Group,
    Repo,
    Env,
    Cli,
}

impl Origin {
    /// A config file layer: the nearest one that sets a `Nearest` list
    /// replaces it (D515, P §6.2).
    pub fn is_file(self) -> bool {
        matches!(self, Self::Global | Self::Group | Self::Repo)
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Origin::Default => "default",
            Origin::Global => "global",
            Origin::Group => "group",
            Origin::Repo => "repo",
            Origin::Env => "env",
            Origin::Cli => "cli",
        })
    }
}

/// Where the global config came from (P §6.5, PD44, PD68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlobalSource {
    /// `--global-config` (origin `Cli`) or `PIN_TOOLKIT_GLOBAL_CONFIG`
    /// (`Env`); it must exist.
    Named { path: PathBuf, origin: Origin },
    /// The default file, read outside CI; `None` = absent.
    Default(Option<PathBuf>),
    /// `--no-config`: nothing read, nothing checked.
    NoConfig,
    /// In CI, unnamed: not read; `Some` = the default file exists (note).
    SkippedCi(Option<PathBuf>),
}

impl Default for GlobalSource {
    fn default() -> Self {
        Self::Default(None)
    }
}

impl GlobalSource {
    /// The file was named by `--global-config` or the env.
    pub fn named(&self) -> bool {
        matches!(self, Self::Named { .. })
    }

    /// The file that is read, if any.
    pub fn file(&self) -> Option<&Path> {
        match self {
            Self::Named { path: p, .. } | Self::Default(Some(p)) => Some(p),
            _ => None,
        }
    }
}

/// Why a group file was not applied (P §6.1, D528); a refused file is a
/// config error instead (D520).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSkipReason {
    Untrusted,
    Ci,
}

/// A group file that was not applied, for the once-per-run messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSkip {
    pub file: String,
    pub dir: String,
    pub reason: GroupSkipReason,
}

/// One run's configuration with its sources (`config show`, M5e').
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub eff: Effective,
    /// The global file that was read, as shown in messages (`None` = none).
    pub global_file: Option<String>,
    /// The repo file that was read, as shown in messages (`None` = none).
    pub repo_file: Option<String>,
    /// The repository layer is the file `--config`/`PIN_TOOLKIT_CONFIG`
    /// names (PD12: argv and env are trusted), not a discovered one: the
    /// remote-read gate never gates it (P §9.10 What is gated, D244).
    pub repo_named: bool,
    /// The layers that were folded, lowest precedence first (global and
    /// repo only when their file applies; env and CLI always).
    pub layers: Vec<(Origin, Layer)>,
    /// `GITLAB_URI` or `CI_SERVER_HOST` is set: where the primary GitLab
    /// host comes from when no layer sets `gitlab_host` (pin-core's
    /// `GitlabEnv::from_vars`, which reads them from the env map).
    pub env_primary: bool,
    /// The global file's `gitlab-host`, dropped from its layer because
    /// `CI_SERVER_HOST` is set (decision 20, security review M1).
    pub ignored_gitlab_host: Option<String>,
    /// The state file of remembered remote-read answers, with its origin
    /// (`None`: no absolute `XDG_STATE_HOME` or `HOME`); shown by `config
    /// show` (P §6.6, F.12).
    pub state_file: Option<(PathBuf, Origin)>,
    /// `pin_core::ci::is_ci` of the run's env: the state file is never read
    /// or written in CI (PD57, I-CI).
    pub ci: bool,
    /// Where the global config came from (D522).
    pub global: GlobalSource,
    /// The group files applied, as shown, outermost first (D529): every
    /// `Origin::Group` layer's file, the gated ones included (D601, D606).
    pub group_files: Vec<String>,
    /// The project's trusted group folders, those `trusted-groups` lists,
    /// innermost first (D529, D537, T35d D606, T39a D609).
    pub group_dirs: Vec<PathBuf>,
    /// The group files not applied (D528).
    pub group_skips: Vec<GroupSkip>,
    /// The group files `--no-config` or `--config` drops, as shown: they
    /// would have been read otherwise (D537; L2). None is read.
    pub group_dropped: Vec<String>,
    /// The indices in `layers` of the layers the remote-read gate treats
    /// as the repository file, empty for none: a discovered root file
    /// (D523), or a project's own group files (PD46, D601): a loose root's
    /// file and, for every project, the chain files whose folder
    /// `trusted-groups` does not list (T35a D608, T39a D609). Each keeps
    /// its place in the chain, so with nested entries a gated layer can
    /// lie between trusted ones (D609 amends D602's range).
    pub gated: BTreeSet<usize>,
}

impl Loaded {
    /// The file of the file layer `layers[i]` as shown: the repository
    /// file, or the group file read for it (D529).
    pub fn file_of(&self, i: usize) -> Option<&str> {
        match self.layers.get(i)? {
            (Origin::Repo, _) => self.repo_file.as_deref(),
            (Origin::Group, _) => {
                let n = (self.layers[..i].iter())
                    .filter(|(o, _)| *o == Origin::Group)
                    .count();
                self.group_files.get(n).map(String::as_str)
            }
            _ => None,
        }
    }

    /// The gated layers' files as shown, outermost first (D523, D602).
    pub fn gated_files(&self) -> Vec<&str> {
        (self.gated.iter())
            .filter_map(|&i| self.file_of(i))
            .collect()
    }
}

/// The highest layer in `layers` (lowest first) where `set` holds, or
/// [`Origin::Default`] when no layer sets the value.
pub fn origin_of(layers: &[(Origin, Layer)], set: impl Fn(&Layer) -> bool) -> Origin {
    layers
        .iter()
        .rev()
        .find(|(_, l)| set(l))
        .map_or(Origin::Default, |(o, _)| *o)
}

/// The origins of a `Nearest*` list (`ignore`, D515), highest first: every
/// layer where `set` holds down to the nearest file layer where it holds
/// (that one replaced the lists below it). `config show` prints them
/// reversed (lowest first, in concatenation order), joined by `+`.
pub fn origins_of(layers: &[(Origin, Layer)], set: impl Fn(&Layer) -> bool) -> Vec<Origin> {
    let mut out = Vec::new();
    for (o, l) in layers.iter().rev().filter(|(_, l)| set(l)) {
        out.push(*o);
        if l.origin.is_file() {
            break;
        }
    }
    out
}

/// One security-relevant key (`guard` in `pin_core::keys::KEYS`, with an
/// env or CLI layer): whether a layer sets it, and whether one folded
/// configuration is weaker than another for it.
struct GuardCheck {
    name: &'static str,
    set: fn(&Layer) -> bool,
    /// `eff` lets more through than `lower` for this key.
    weaker: fn(eff: &Effective, lower: &Effective) -> bool,
}

/// How strict `pin.release-age-undated` is under `unknown`: with
/// `release-age-unknown = block`, `unknown` blocks an undated tag and
/// `commit-date` (author-controlled) can let it pass; with `allow`,
/// `unknown` lets it pass and `commit-date` can still block it.
fn undated_rank(u: Undated, unknown: AgePolicy) -> u8 {
    match (u, unknown) {
        (Undated::Unknown, AgePolicy::Block) | (Undated::CommitDate, AgePolicy::Allow) => 1,
        _ => 0,
    }
}

/// How strict the (`release-age-unknown`, `release-age-undated`) pair is
/// overall: (`allow`, `unknown`) lets every undated tag pass,
/// `commit-date` lets it pass only when its commit is old enough, and
/// (`block`, `unknown`) blocks it (final review L2).
fn undated_pair_rank(u: Undated, unknown: AgePolicy) -> u8 {
    match (u, unknown) {
        (Undated::Unknown, AgePolicy::Allow) => 0,
        (Undated::CommitDate, _) => 1,
        (Undated::Unknown, AgePolicy::Block) => 2,
    }
}

/// Lenient resolution lets a no-match include glob pass (D348): `e` is
/// weaker by the global key or by a plugin's effective key (D349, T22 L1).
fn strict_weaker(e: &Effective, l: &Effective) -> bool {
    let mut ids = e.plugins.keys().chain(l.plugins.keys());
    (!e.strict_resolution && l.strict_resolution)
        || ids.any(|id| !e.strict_resolution_of(id) && l.strict_resolution_of(id))
}

/// The [`GuardCheck`]s, in registry order (`guard_checks_cover_the_guard_keys`).
const GUARD_CHECKS: &[GuardCheck] = &[
    GuardCheck {
        name: keys::name::STRICT_RESOLUTION,
        set: |l| l.strict_resolution.is_some(),
        weaker: strict_weaker,
    },
    GuardCheck {
        name: keys::name::PIN_MIN_AGE_DAYS,
        set: |l| l.min_age_days.is_some(),
        weaker: |e, l| e.update.min_age_days < l.update.min_age_days,
    },
    GuardCheck {
        name: keys::name::PIN_RELEASE_AGE_UNKNOWN,
        set: |l| l.unknown_age.is_some(),
        weaker: |e, l| {
            e.update.unknown_age == AgePolicy::Allow && l.update.unknown_age == AgePolicy::Block
        },
    },
    GuardCheck {
        name: keys::name::PIN_RELEASE_AGE_RELEASES,
        set: |l| l.releases.is_some(),
        // Without the release dates a backdated annotated tag passes on
        // its tagger date, and a lightweight tag falls to `undated`
        // (final review L3); only while the age guard is on.
        weaker: |e, l| !e.update.releases && l.update.releases && e.update.min_age_days > 0,
    },
    GuardCheck {
        name: keys::name::PIN_RELEASE_AGE_UNDATED,
        set: |l| l.undated.is_some(),
        // Both under the effective `release-age-unknown`: only this key's
        // change is judged here, and only when the (unknown, undated) pair
        // is weaker overall too (final review L2: `block` + `commit-date`
        // over the defaults is stronger, not weaker).
        weaker: |e, l| {
            let (eu, lu) = (e.update.unknown_age, l.update.unknown_age);
            undated_rank(e.update.undated, eu) < undated_rank(l.update.undated, eu)
                && undated_pair_rank(e.update.undated, eu) < undated_pair_rank(l.update.undated, lu)
        },
    },
    GuardCheck {
        name: keys::name::MOVED_TAGS_GIT_EXACT,
        set: |l| l.moved_git_exact.is_some(),
        weaker: |e, l| e.moved.git_exact.weaker_than(l.moved.git_exact),
    },
    GuardCheck {
        name: keys::name::MOVED_TAGS_IMAGE_EXACT,
        set: |l| l.moved_image_exact.is_some(),
        weaker: |e, l| e.moved.image_exact.weaker_than(l.moved.image_exact),
    },
    GuardCheck {
        name: keys::name::MOVED_TAGS_FLOATING,
        set: |l| l.moved_floating.is_some(),
        weaker: |e, l| e.moved.floating.weaker_than(l.moved.floating),
    },
    GuardCheck {
        name: keys::name::MOVED_TAGS_ACCEPT,
        set: |l| l.accept_moved.is_some(),
        weaker: |e, l| e.moved.accept && !l.moved.accept,
    },
];

/// The guard keys for which `eff` lets more through than `than`, in
/// registry order: the `GUARD_CHECKS` judgement `repo_bypassed` uses, plus
/// `pin.update-major` (not a registry guard key; allowing majors is weaker
/// than not allowing them, D177). Names only, never values (D125).
pub fn guards_weaker(eff: &Effective, than: &Effective) -> Vec<&'static str> {
    let major = eff.update.allow_major && !than.update.allow_major;
    let checks = GUARD_CHECKS.iter().filter(|c| (c.weaker)(eff, than));
    let names = checks.map(|c| c.name);
    major
        .then_some(keys::name::PIN_UPDATE_MAJOR)
        .into_iter()
        .chain(names)
        .collect()
}

/// The nested project's source that decided a value weaker than the start
/// project's (D210, revised: T38 M1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decider {
    /// Its base settings or the defaults: D177's `its config`.
    Config,
    /// Its repository `pin.rules[{i}]` (its index in the file, D188 amended).
    Rule(u16),
}

/// Whether `set` sets the `[pin]` key `key` (a key [`weaker_than_start`]
/// names; the moved-tag keys have no rules).
fn sets(set: &Settings, key: &str) -> bool {
    use keys::name::{
        PIN_MIN_AGE_DAYS, PIN_RELEASE_AGE_RELEASES, PIN_RELEASE_AGE_UNDATED,
        PIN_RELEASE_AGE_UNKNOWN, PIN_STYLE, PIN_UPDATE_MAJOR,
    };
    match key {
        PIN_STYLE => set.style.is_some(),
        PIN_UPDATE_MAJOR => set.update_major.is_some(),
        PIN_MIN_AGE_DAYS => set.min_age_days.is_some(),
        PIN_RELEASE_AGE_UNKNOWN => set.release_age_unknown.is_some(),
        PIN_RELEASE_AGE_RELEASES => set.release_age_releases.is_some(),
        PIN_RELEASE_AGE_UNDATED => set.release_age_undated.is_some(),
        _ => false,
    }
}

/// The policy a run builds from `eff` ([`crate::projects::settings`]),
/// without trust: `whose` comes with each cell.
fn cell_policy(eff: &Effective) -> Policy {
    Policy::new(defaults::PIN, eff.rules.clone(), Default::default())
        .with_anyway(eff.anyway.clone())
}

/// D210 (revised: T38 M1; D177 extended): where the nested project `eff`
/// is weaker than the `start` project. The selector grid is finite: every
/// compiled `plugin:kind` × [`Where::ALL`] × own/third-party. Per cell
/// both projects' values come from the run's own fold ([`Policy::decide`]:
/// defaults, then base settings and rules, closest layer first, then
/// specificity); a key of [`guards_weaker`], or `pin.style` for an `off`
/// over a start style that is not off, where the nested value is weaker,
/// is named under the nested source that decided the cell: its
/// repository rule ([`Decider::Rule`], file index), else its config
/// ([`Decider::Config`], which also takes the D177 base keys of
/// [`guards_weaker`], moved-tags included). Each (source, key) once, the
/// keys in registry order after `pin.update-major`, `pin.style` last;
/// `Config` first, then the rules by file index. A project's rules are never
/// judged against its own base. Names only, never values (D125).
pub fn weaker_than_start(eff: &Effective, start: &Effective) -> Vec<(Decider, Vec<&'static str>)> {
    let (nested_policy, start_policy) = (cell_policy(eff), cell_policy(start));
    // A rule of a file a user edits (the repository's, a group's; D517) is
    // named by its index in the file, the last key of its sort key
    // (`rule_of`, as `fold_rules` labels it); its base settings (no
    // selector) are `Config`.
    let file_rule = |r: &Rule| r.key.0 == RANK_REPO || is_group_rank(r.key.0);
    let rules: Vec<(&Rule, Option<u16>)> = (eff.rules.iter())
        .map(|r| (r, (r.selectors() > 0 && file_rule(r)).then_some(r.key.3)))
        .collect();
    let mut found: BTreeMap<Decider, Vec<&'static str>> = BTreeMap::new();
    let mut add = |d: Decider, key: &'static str| {
        let keys = found.entry(d).or_default();
        if !keys.contains(&key) {
            keys.push(key);
        }
    };
    for key in guards_weaker(eff, start) {
        add(Decider::Config, key);
    }
    // Only the update policy differs between `l` and `e`: the moved-tag
    // guard is not per cell (D177 judged it above).
    let (mut l, mut e) = (start.clone(), start.clone());
    let cells = crate::known::compiled().into_iter().flat_map(|p| {
        let kinds = p.kinds().iter().map(move |k| (p.id(), k.id));
        kinds.flat_map(|(plugin, kind)| {
            Where::ALL.into_iter().flat_map(move |where_| {
                [Whose::Own, Whose::ThirdParty].map(|whose| Subject {
                    plugin,
                    kind,
                    where_,
                    whose: Some(whose),
                })
            })
        })
    });
    for cell in cells {
        let (n, s) = (nested_policy.decide(&cell), start_policy.decide(&cell));
        (e.update, l.update) = (n.update, s.update);
        let mut keys = guards_weaker(&e, &l);
        if n.style == Style::Off && s.style != Style::Off {
            keys.push(keys::name::PIN_STYLE);
        }
        for key in keys {
            let decided = rules
                .iter()
                .rev()
                .find(|(r, _)| r.matches(&cell) && sets(&r.set, key));
            add(
                decided
                    .and_then(|(_, i)| *i)
                    .map_or(Decider::Config, Decider::Rule),
                key,
            );
        }
    }
    let order = |k: &&str| {
        let checks = GUARD_CHECKS.iter().map(|c| c.name);
        let all = std::iter::once(keys::name::PIN_UPDATE_MAJOR).chain(checks);
        all.chain([keys::name::PIN_STYLE]).position(|n| n == *k)
    };
    for keys in found.values_mut() {
        keys.sort_by_key(order);
    }
    found.into_iter().collect()
}

/// The stderr warnings for env and CLI values that weaken a supply-chain
/// guard (final review L1, decision 21 a): one per security-relevant key
/// (`GUARD_CHECKS`, registry order) whose effective value is weaker than
/// the value the defaults, the global file and the repository file
/// produce. It names the key and the source that won (the env variable or
/// the flag), never a value. A CI/CD variable applies to every pipeline
/// unseen, so it is named; the files are reviewed and stay silent (D81).
pub fn guard_weakened(layers: &[(Origin, Layer)]) -> Vec<String> {
    let high = |o: &Origin| matches!(o, Origin::Env | Origin::Cli);
    let files: Vec<Layer> = layers
        .iter()
        .filter(|(o, _)| !high(o))
        .map(|(_, l)| l.clone())
        .collect();
    let all: Vec<Layer> = layers.iter().map(|(_, l)| l.clone()).collect();
    let (lower, eff) = (Effective::fold(&files), Effective::fold(&all));
    let mut out = Vec::new();
    for c in GUARD_CHECKS {
        if !(c.weaker)(&eff, &lower) {
            continue;
        }
        let key = keys::get(c.name).expect("guard checks name registry keys");
        let source = match layers.iter().rev().find(|(_, l)| (c.set)(l)) {
            Some((Origin::Env, _)) => key.env,
            // A `--x`/`--no-x` pair weakens with `--no-x` (D349); a single
            // flag is both first and last.
            Some((Origin::Cli, _)) => key.flags.last().copied(),
            _ => None,
        };
        if let Some(source) = source {
            out.push(format!(
                "{source} weakens {} below the defaults and config files",
                c.name
            ));
        }
    }
    out
}

/// T26 N5 (D349, D128): the warning (file, text) when the repository
/// layer decides gitlab-ci's `strict-resolution = false`: its global or
/// its plugin key, whichever a layer sets last. The global file stays
/// silent; env and CLI keep their guard warning ([`guard_weakened`]).
pub fn repo_lenient_strict(loaded: &Loaded) -> Option<(String, String)> {
    const ID: &str = "gitlab-ci";
    let sets = |l: &Layer| {
        l.strict_resolution.is_some()
            || (l.plugins.get(ID)).is_some_and(|p| p.strict_resolution.is_some())
    };
    let decides = loaded
        .layers
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (_, l))| sets(l));
    let file = match decides {
        Some((_, (Origin::Repo, _))) => loaded.repo_file.clone(),
        // L3 (D592, D601, D608): a project's own group files are the repository layer.
        Some((i, (Origin::Group, _))) if loaded.gated.contains(&i) => {
            loaded.file_of(i).map(str::to_string)
        }
        _ => None,
    };
    if loaded.eff.strict_resolution_of(ID) {
        return None;
    }
    let text = format!(
        "{} = false (repository config): an include glob that matches nothing includes nothing",
        keys::name::STRICT_RESOLUTION
    );
    Some((file?, text))
}

/// The stderr warning when `--no-config`, `--config` or `PIN_TOOLKIT_CONFIG`
/// (the one that chose, in that order) bypasses an existing
/// `<root>/.pin-toolkit.toml` (final review L1, D131): it names the source
/// and the file, and the guard keys (`GUARD_CHECKS`, registry order) for
/// which the files the run folded (`layers`, env and CLI left out) are
/// weaker than the same files with the committed file as the repository
/// layer; never a value. `--config`/`PIN_TOOLKIT_CONFIG` naming that same
/// file bypasses nothing. A committed file that does not read or parse
/// adds no keys (the run does not depend on it).
pub fn repo_bypassed(
    p: &Process,
    root: &Path,
    cli: &Cli,
    layers: &[(Origin, Layer)],
) -> Option<String> {
    let flag = |n: &str| keys::get(n).and_then(|k| k.flags.first().copied());
    let committed = root.join(REPO_FILE);
    let (source, given) = if cli.opts.no_config {
        (flag(keys::name::NO_CONFIG)?, None)
    } else if let Some(given) = &cli.opts.config {
        (flag(keys::name::CONFIG_REPO_FILE)?, Some(given.clone()))
    } else {
        (env::CONFIG, Some(env::config_path(&p.env)?))
    };
    if !committed.is_file() {
        return None;
    }
    if let Some(given) = given {
        let same =
            std::fs::canonicalize(p.cwd.join(given)).ok() == std::fs::canonicalize(&committed).ok();
        if same {
            return None;
        }
    }
    let display = crate::walk::shown(&p.cwd, &committed);
    let mut msg = format!("{source} bypasses {display}");
    let read = std::fs::read_to_string(&committed).ok();
    let Some(layer) = read.and_then(|t| repo::parse(Path::new(&display), &t).ok()) else {
        return Some(msg);
    };
    let global = layers.iter().filter(|(o, _)| *o == Origin::Global);
    let files: Vec<Layer> = global
        .clone()
        .chain(layers.iter().filter(|(o, _)| *o == Origin::Repo))
        .map(|(_, l)| l.clone())
        .collect();
    let with: Vec<Layer> = global
        .map(|(_, l)| l.clone())
        .chain(std::iter::once(layer))
        .collect();
    let (eff, lower) = (Effective::fold(&files), Effective::fold(&with));
    let weaker: Vec<&str> = GUARD_CHECKS
        .iter()
        .filter(|c| (c.weaker)(&eff, &lower))
        .map(|c| c.name)
        .collect();
    if !weaker.is_empty() {
        msg.push_str(&format!(" and weakens {}", weaker.join(", ")));
    }
    Some(msg)
}

/// The stderr warning when `--config` or `PIN_TOOLKIT_CONFIG` drops group
/// files that would otherwise be read (D537; L2, K D131): the source, the
/// count and the shown names; never a value. `dropped` is
/// [`Loaded::group_dropped`]. `--no-config` reads no global file, so it
/// drops and names nothing (D597 amended).
pub fn group_bypassed(p: &Process, cli: &Cli, dropped: &[String]) -> Option<String> {
    if dropped.is_empty() {
        return None;
    }
    let flag = |n: &str| keys::get(n).and_then(|k| k.flags.first().copied());
    let source = if cli.opts.config.is_some() {
        flag(keys::name::CONFIG_REPO_FILE)?
    } else {
        env::config_path(&p.env)?;
        env::CONFIG
    };
    let noun = if dropped.len() == 1 { "file" } else { "files" };
    Some(format!(
        "{source} bypasses {} group config {noun}: {}",
        dropped.len(),
        dropped.join(", ")
    ))
}

/// The run-level sources of one run (P §5.8, D163): the global file, the
/// `--config`/`PIN_TOOLKIT_CONFIG` file (parsed once; it replaces every
/// project's repository file, PD12), the env and the CLI layer. Every error
/// loading them is fatal.
#[derive(Debug, Clone, Default)]
pub struct RunConfig {
    global: Option<Layer>,
    /// The global file that was read, as shown in messages.
    pub global_file: Option<String>,
    /// The named file as given, and its layer.
    named: Option<(String, Layer)>,
    env: Layer,
    cli: Layer,
    /// See [`Loaded::env_primary`].
    pub env_primary: bool,
    /// See [`Loaded::ignored_gitlab_host`].
    pub ignored_gitlab_host: Option<String>,
    /// See [`Loaded::global`].
    pub source: GlobalSource,
    /// `trusted-groups`, canonical (P §6.1, D519), also where they do not
    /// count: see [`RunConfig::listed_groups`].
    trusted_groups: Vec<PathBuf>,
    /// The canonical `$HOME` groups lie below (D538: never `/`).
    pub home: Option<PathBuf>,
    /// `pin_core::ci::is_ci` of the run's env.
    pub ci: bool,
}

impl RunConfig {
    /// The fold of the run-level layers without any repository layer:
    /// the run-level settings (repo-forbidden keys) every project agrees on.
    pub fn eff(&self) -> Effective {
        let layers: Vec<Layer> = self
            .global
            .iter()
            .chain([&self.env, &self.cli])
            .cloned()
            .collect();
        Effective::fold(&layers)
    }

    /// The `trusted-groups` folders that count in this run (PD33): there a
    /// checkout may be anyone's (D648).
    pub fn listed_groups(&self) -> &[PathBuf] {
        let opt_in = self.eff().group_config_in_ci;
        match group::counts(self.ci, self.source.named(), opt_in) {
            true => &self.trusted_groups,
            false => &[],
        }
    }

    /// Where the run's `repo-remote-reads.mode` comes from (D250: CLI >
    /// env > global > default), for the gate's step 2.
    pub fn mode_source(&self) -> ModeSource {
        let layers = [
            (self.global.as_ref(), ModeSource::Global),
            (Some(&self.env), ModeSource::Env),
            (Some(&self.cli), ModeSource::Cli),
        ];
        (layers.into_iter().rev())
            .find(|(l, _)| l.is_some_and(|l| l.repo_remote_reads.is_some()))
            .map_or(ModeSource::Default, |(_, s)| s)
    }
}

/// The run-level sources (see [`load_sources`] for the file rules); every
/// error is fatal, texts as [`load_sources`] reports them.
pub fn load_run(p: &Process, cli: &Cli) -> Result<RunConfig, Fatal> {
    let source = global_source(p, cli)?;
    let global = global_layer(p, &source)?;
    let global_file = global.as_ref().map(|(_, shown)| shown.clone());
    let home = group::canonical_home(&p.env);
    let entries = (global.as_ref()).and_then(|(l, _)| l.trusted_groups.as_deref());
    let shown = global_file.as_deref().unwrap_or_default();
    let trusted_groups = if cli.opts.no_config {
        Vec::new()
    } else {
        group::resolve_trusted(entries.unwrap_or_default(), home.as_deref(), shown)?
    };
    let non_empty = |var: &str| p.env.get(var).is_some_and(|v| !v.is_empty());
    let mut ignored_gitlab_host = None;
    let global = global.map(|(mut layer, _)| {
        if non_empty("CI_SERVER_HOST") {
            ignored_gitlab_host = layer.gitlab_host.take();
        }
        layer
    });
    let named = named_layer(p, cli)?.map(|(shown, l)| (shown, l.tagged(Origin::Repo)));
    Ok(RunConfig {
        global: global.map(|l| l.tagged(Origin::Global)),
        global_file,
        named,
        env: env::layer(&p.env)?.tagged(Origin::Env),
        cli: cli::layer(cli)?.tagged(Origin::Cli),
        env_primary: ["GITLAB_URI", "CI_SERVER_HOST"].into_iter().any(non_empty),
        ignored_gitlab_host,
        source,
        trusted_groups,
        home,
        ci: pin_core::ci::is_ci(&p.env),
    })
}

/// Where the run's global config comes from (P §6.5, PD44, PD68; D522,
/// §F.7): none with `--no-config` (named files unchecked); else the file
/// `--global-config` (relative to the cwd) or else
/// `PIN_TOOLKIT_GLOBAL_CONFIG` (absolute, T35e, D607) names (it must
/// exist); else the default file ([`global_path`], if
/// it exists), which a CI job does not read (`GLOBAL_CONFIG_IN_CI`).
pub fn global_source(p: &Process, cli: &Cli) -> Result<GlobalSource, Fatal> {
    if cli.opts.no_config {
        return Ok(GlobalSource::NoConfig);
    }
    let named = match cli.opts.global_config.clone() {
        Some(f) => Some((f, Origin::Cli)),
        None => env::global_config_path(&p.env)?.map(|f| (f, Origin::Env)),
    };
    if let Some((given, origin)) = named {
        let path = p.cwd.join(&given);
        std::fs::metadata(&path).map_err(|e| read_error(&e, &given))?;
        return Ok(GlobalSource::Named { path, origin });
    }
    let default_file = global_path(&p.env)
        .map(|g| p.cwd.join(g))
        .filter(|g| g.exists());
    let ci = pin_core::ci::is_ci(&p.env) && !defaults::GLOBAL_CONFIG_IN_CI;
    Ok(match ci {
        true => GlobalSource::SkippedCi(default_file),
        false => GlobalSource::Default(default_file),
    })
}

/// Who owns a config file or a `.git` entry, as the owner check sees it
/// (D178, D182).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The effective user of this process.
    CurrentUser,
    /// uid 0, when that is not the effective user.
    Root,
    /// Anyone else.
    Other,
}

impl Owner {
    /// The owner uid `uid` as seen by a process with effective uid `euid`.
    pub fn of_uid(uid: u32, euid: u32) -> Self {
        match uid {
            _ if uid == euid => Self::CurrentUser,
            0 => Self::Root,
            _ => Self::Other,
        }
    }

    /// Whether a file of this owner may configure the current user's run:
    /// the current user's or root's (D182, like git's `safe.directory`: no
    /// other non-root user can plant a root-owned file; container and CI
    /// checkouts often are root's).
    pub fn trusted(self) -> bool {
        self != Self::Other
    }
}

/// The owner of the open file `file` (D178; M-G's P §6.4 check reuses
/// it): on Unix from the handle's own metadata (`fstat`), so the file
/// checked is the file read; elsewhere the current user.
pub fn owner_of(file: &std::fs::File) -> Owner {
    #[cfg(unix)]
    {
        owner_of_meta(file.metadata())
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        Owner::CurrentUser
    }
}

/// The owner of the directory entry `path` itself, not following a
/// symlink: another user's link to the current user's `.git` is the
/// other user's entry (D182); elsewhere the current user.
fn entry_owner(path: &Path) -> Owner {
    #[cfg(unix)]
    {
        owner_of_meta(std::fs::symlink_metadata(path))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Owner::CurrentUser
    }
}

/// The owner of the metadata `meta` (its uid against the effective uid);
/// none to be had: [`Owner::Other`].
#[cfg(unix)]
fn owner_of_meta(meta: std::io::Result<std::fs::Metadata>) -> Owner {
    use std::os::unix::fs::MetadataExt;
    let euid = rustix::process::geteuid().as_raw();
    meta.map_or(Owner::Other, |m| Owner::of_uid(m.uid(), euid))
}

/// The owner of `path`: the test seam `p.owner_check` if set, else
/// `real()`.
fn owner(p: &Process, path: &Path, real: impl FnOnce() -> Owner) -> Owner {
    p.owner_check.map_or_else(real, |seam| seam(path))
}

/// Why a root's config file goes through the owner check, for the text
/// of its refusal ([`refusal_message`]).
#[derive(Clone, Copy)]
enum Role {
    /// Its folder holds no `.git` entry: outside a git repository.
    Loose,
    /// Its folder's `.git` entry is another user's (D182).
    ForeignGit,
    /// A file of the group chain (P §6.4, D520): `--config` drops every
    /// group file (D537), so the hint names the fix instead.
    Group,
}

/// Whether `root`'s config file goes through the owner check (D178,
/// D182), and why: unless `root` holds a `.git` entry the current user or
/// root owns (none; T11 review M1: anyone may `mkdir /tmp/.git`; git's
/// `safe.directory`, CVE-2022-24765).
fn owner_checked(p: &Process, root: &Path) -> Option<Role> {
    let git = root.join(".git");
    if !git_entry(&git) {
        Some(Role::Loose)
    } else if git_trusted(p, &git) {
        None
    } else {
        Some(Role::ForeignGit)
    }
}

/// Whether `git` (a folder's `.git` path) is a `.git` entry: the one
/// predicate of the walk's projects, `owner_checked` and the group chain
/// (P §5.1, §6.1; T35b, D604), so all three agree on what a repository
/// is. The entry itself is looked at, not followed (`symlink_metadata`):
/// a folder, a file (a submodule, a worktree), any symlink, a dangling
/// one included. An entry that cannot be looked up counts as there.
pub fn git_entry(git: &Path) -> bool {
    !matches!(std::fs::symlink_metadata(git),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// Whether the git directory entry `dir` (a `.git` entry, a worktree's
/// gitdir or common dir) is the current user's or root's, through the
/// owner seam (D182). A project's own origin is read only then (T38 M2); a
/// local copy's whoever owns it, but only to tell which project it is a
/// checkout of (D648).
pub fn git_trusted(p: &Process, dir: &Path) -> bool {
    p.owner_check
        .map_or_else(|| git_dir_trusted(dir), |seam| seam(dir).trusted())
}

/// [`git_trusted`] without the [`Process`] seam: the real owner check of
/// the git directory entry `dir` (D182), for callers without a `Process`
/// (the walk's ignore files, D381).
pub(crate) fn git_dir_trusted(dir: &Path) -> bool {
    entry_owner(dir).trusted()
}

/// One project's configuration: the run-level layers of `run` with the
/// repository layer of the project at `root` — the named file if any,
/// else `<root>/.pin-toolkit.toml` if it exists, none with `--no-config`.
/// A read or parse error of the project's own file is an [`ErrorEntry`]
/// (P §5.8, PD5): `file` as shown relative to the cwd, `message` the
/// fatal text after its `"{file}: "` prefix.
pub fn load_project(
    p: &Process,
    run: &RunConfig,
    root: &Path,
    cli: &Cli,
) -> Result<Loaded, ErrorEntry> {
    let groups = group_layers(p, run, root, cli)?;
    let repo = match (&run.named, &groups.canonical) {
        (Some(named), _) => Some(named.clone()),
        // `--no-config`, or the root file taken by the chain (PD46, D523).
        (None, None) => None,
        (None, Some(_)) if groups.root_taken => None,
        (None, Some(canonical)) => match root_layer(p, root, canonical)? {
            RootFile::Absent => None,
            RootFile::Read(shown, layer) => Some((shown, *layer)),
        },
    };
    let repo_file = repo.as_ref().map(|(shown, _)| shown.clone());
    let mut layers = Vec::with_capacity(4 + groups.layers.len());
    layers.extend(run.global.clone().map(|l| (Origin::Global, l)));
    // The project's own group files (in a folder `trusted-groups` does not
    // list, any project, T35a D608, T39a D609; a loose root's file), each
    // at its place in the chain, and a discovered root file are gated and
    // hold the repository `sources` slot (D523, D592, D601); a named file
    // never is (PD12), and with one no group file is read (D537).
    let mut gated: BTreeSet<usize> = groups.own.iter().map(|i| layers.len() + i).collect();
    layers.extend(groups.layers.into_iter().map(|l| (Origin::Group, l)));
    if run.named.is_none() && repo.is_some() {
        gated.insert(layers.len());
    }
    layers.extend(repo.map(|(_, l)| (Origin::Repo, l.tagged(Origin::Repo))));
    layers.push((Origin::Env, run.env.clone()));
    layers.push((Origin::Cli, run.cli.clone()));
    let folded: Vec<Layer> = layers.iter().map(|(_, l)| l.clone()).collect();
    Ok(Loaded {
        eff: Effective::fold_at(&folded, &gated),
        global_file: run.global_file.clone(),
        repo_file,
        repo_named: run.named.is_some(),
        layers,
        env_primary: run.env_primary,
        ignored_gitlab_host: run.ignored_gitlab_host.clone(),
        state_file: state_path(&p.env),
        ci: pin_core::ci::is_ci(&p.env),
        global: run.source.clone(),
        group_files: groups.files,
        group_dirs: groups.dirs,
        group_skips: groups.skips,
        group_dropped: groups.dropped,
        gated,
    })
}

/// A project's group layers (P §6.1, §F.8): the layers read, outermost
/// first, with their files as shown; the group folders, innermost first;
/// the files not applied.
#[derive(Default)]
struct Groups {
    layers: Vec<Layer>,
    files: Vec<String>,
    dirs: Vec<PathBuf>,
    skips: Vec<GroupSkip>,
    /// See [`Loaded::group_dropped`].
    dropped: Vec<String>,
    /// The canonical root (D595); none with `--no-config`.
    canonical: Option<PathBuf>,
    /// The root's own file is the chain's (PD46, D523): read as the
    /// innermost group layer (gated, or trusted where `trusted-groups`
    /// lists the root itself, T35c) or skipped; either way not the
    /// repository layer.
    root_taken: bool,
    /// The indices in `layers` of the project's own group files (the
    /// chain's `inner` and `loose`, D601, D608, D609), ascending.
    own: Vec<usize>,
}

/// The group layers of the project at `root` (D518, D537, §F.8): none
/// with `--no-config`; else the chain of the canonical root (canonical
/// once, D595: every file is opened beneath canonical folders, so only a
/// link swapped in later is refused), whose files are read unless
/// `--config` names the repository file. Each file goes through the
/// checked opener; a refused or unreadable file is the project's config
/// error (D520, D540). The project's own group files (the chain's `inner`
/// and a loose root's file, PD46, D601, D608, D609) are read at their
/// place in the chain; a local `sources` path there is S27's error (D593).
/// Files are shown relative to the canonical cwd.
fn group_layers(
    p: &Process,
    run: &RunConfig,
    root: &Path,
    cli: &Cli,
) -> Result<Groups, ErrorEntry> {
    // Nothing is read with `--no-config`: no chain is probed, no file named.
    if cli.opts.no_config {
        return Ok(Groups::default());
    }
    let canonical = match std::fs::canonicalize(root) {
        Ok(canonical) => canonical,
        Err(e) => {
            return Err(ErrorEntry {
                file: crate::walk::shown(&p.cwd, root),
                line: None,
                message: e.to_string(),
            });
        }
    };
    let input = group::ChainInput {
        root: &canonical,
        home: run.home.as_deref(),
        trusted: &run.trusted_groups,
        ci: run.ci,
        named_global: run.source.named(),
        opt_in: run.eff().group_config_in_ci,
    };
    let chain = group::chain(&input, &group::FsProbe);
    let cwd = std::fs::canonicalize(&p.cwd).unwrap_or_else(|_| p.cwd.clone());
    let shown = |path: &Path| crate::walk::shown(&cwd, path);
    // L2: what `--config` drops (D537) is named, not read.
    let dropped: Vec<String> = (chain.files.iter())
        .chain(chain.inner.iter())
        .chain(chain.loose.iter())
        .map(|f| shown(f))
        .collect();
    let mut out = Groups {
        dirs: chain.dirs.iter().rev().cloned().collect(),
        dropped,
        ..Groups::default()
    };
    if run.named.is_some() {
        out.canonical = Some(canonical);
        return Ok(out);
    }
    let parse = |d: &Path, t: &str| repo::parse_as(FileKind::Group, d, t);
    let loose = chain.loose.as_deref();
    for (path, own) in chain.applied() {
        let role = match loose == Some(path) {
            true => Role::Loose,
            false => Role::Group,
        };
        let Some((file, layer)) = read_config(p, path, shown(path), Some(role), parse)? else {
            continue;
        };
        // PD46, D601, D608: the project's own group files, group schema,
        // in the repository slot, so S27 holds for this project (D593).
        if own {
            if let Some(message) = repo::local_source(&layer) {
                let line = None;
                return Err(ErrorEntry {
                    file,
                    line,
                    message,
                });
            }
            out.own.push(out.layers.len());
        }
        out.files.push(file);
        out.layers.push(layer.tagged(Origin::Group).opened_at(path));
    }
    let at_root = |f: &PathBuf| f.parent() == Some(canonical.as_path());
    out.root_taken = loose.is_some()
        || chain.files.iter().any(at_root)
        || chain.skipped.iter().any(|(f, _)| at_root(f));
    out.skips = (chain.skipped.iter())
        .map(|(file, why)| GroupSkip {
            file: shown(file),
            dir: shown(file.parent().unwrap_or(file)),
            reason: match why {
                group::Skip::Untrusted => GroupSkipReason::Untrusted,
                group::Skip::Ci => GroupSkipReason::Ci,
            },
        })
        .collect();
    out.canonical = Some(canonical);
    Ok(out)
}

/// The effective configuration of one run: defaults < global file < repo
/// file < env < CLI. See [`load_sources`] for the file rules.
pub fn load(p: &Process, root: &Path, cli: &Cli) -> Result<Effective, Fatal> {
    load_sources(p, root, cli).map(|l| l.eff)
}

/// [`load`] with the layers it folded and the config files it read.
/// `--no-config` skips the global and the repo file.
/// Global file = [`global_path`] if it exists (a missing file is no layer).
/// Repo file = `--config` (must exist) : `PIN_TOOLKIT_CONFIG` (must exist)
/// : `<root>/.pin-toolkit.toml` if it exists; these override only the repo
/// file, the global file still applies. Relative paths are relative to
/// the cwd. In a CI job (`CI_SERVER_HOST` set) the global file's
/// `gitlab-host` is ignored: no file moves the primary host, and with it
/// the job's `GITLAB_TOKEN`, away from the CI instance (decision 20).
/// = [`load_run`] then [`load_project`] of `root`, whose error is fatal
/// here with today's text (`config show`, `plugins`, D163).
pub fn load_sources(p: &Process, root: &Path, cli: &Cli) -> Result<Loaded, Fatal> {
    let run = load_run(p, cli)?;
    load_project(p, &run, root, cli).map_err(|e| Fatal(format!("{}: {}", e.file, e.message)))
}

/// The global config file a hint names (D45, D522): the file read, else
/// the default path where one would be created ([`global_path`]).
pub fn global_hint(source: &GlobalSource, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    (source.file().map(Path::to_path_buf)).or_else(|| global_path(env))
}

/// The global layer of `source` ([`global_source`]) and its file as shown
/// in messages, if it reads one. An unreadable file, one that does not
/// parse and a named file that is gone are fatal, named relative to the
/// cwd; a default file that is gone is none.
pub(crate) fn global_layer(
    p: &Process,
    source: &GlobalSource,
) -> Result<Option<(Layer, String)>, Fatal> {
    let Some(path) = source.file() else {
        return Ok(None);
    };
    let display = PathBuf::from(crate::walk::shown(&p.cwd, path));
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !source.named() => {
            return Ok(None);
        }
        Err(e) => return Err(read_error(&e, &display)),
    };
    let layer = global::parse(&display, &text)?.opened_at(path);
    Ok(Some((layer, display.display().to_string())))
}

/// The `--config`/`PIN_TOOLKIT_CONFIG` file (must exist; relative to the
/// cwd, shown as given) and its layer; none with `--no-config`.
fn named_layer(p: &Process, cli: &Cli) -> Result<Option<(String, Layer)>, Fatal> {
    if cli.opts.no_config {
        return Ok(None);
    }
    let Some(given) = cli.opts.config.clone().or_else(|| env::config_path(&p.env)) else {
        return Ok(None);
    };
    let text = read_named(&p.cwd.join(&given), &given)?;
    let layer = repo::parse(&given, &text)?;
    Ok(Some((given.display().to_string(), layer)))
}

/// A project root's own `.pin-toolkit.toml` (D178).
enum RootFile {
    /// None there.
    Absent,
    /// Read: as shown in messages, and its layer.
    Read(String, Box<Layer>),
}

/// `<root>/.pin-toolkit.toml`, if it exists, shown as `root` gives it and
/// opened beneath the `canonical` root (D595: a link in a parent folder
/// is no refusal). Opened once by [`owner::open_config`]: not through a
/// symbolic link where the owner check ([`owner_checked`], D178, D182)
/// applies, never blocking. The owner check sees the open handle, and
/// that handle is read (T11 review L1). A refused file (D178a, D520,
/// D521) and a read or parse error are the project's [`ErrorEntry`].
fn root_layer(p: &Process, root: &Path, canonical: &Path) -> Result<RootFile, ErrorEntry> {
    let path = canonical.join(REPO_FILE);
    let file = crate::walk::shown(&p.cwd, &root.join(REPO_FILE));
    let role = owner_checked(p, canonical);
    Ok(match read_config(p, &path, file, role, repo::parse)? {
        None => RootFile::Absent,
        Some((file, layer)) => RootFile::Read(file, Box::new(layer)),
    })
}

/// The config file at `path`, shown as `file`, opened once by
/// [`owner::open_config`] (checked where `role` says the owner check
/// applies: no symbolic link, D595) and parsed by `parse`; `None`: absent.
/// A refused file (D520, D521), a read or a parse error is the project's
/// [`ErrorEntry`].
fn read_config(
    p: &Process,
    path: &Path,
    file: String,
    role: Option<Role>,
    parse: fn(&Path, &str) -> Result<Layer, Fatal>,
) -> Result<Option<(String, Layer)>, ErrorEntry> {
    let display = PathBuf::from(&file);
    let entry = |Fatal(text): Fatal| {
        let prefix = format!("{file}: ");
        let message = text.strip_prefix(&prefix).unwrap_or(&text).to_string();
        ErrorEntry {
            file: file.clone(),
            line: None,
            message,
        }
    };
    let checked = role.is_some();
    let refused = |why| entry(Fatal(refusal_message(why, role).to_string()));
    let mut handle = match owner::open_config(path, checked) {
        Ok(owner::Opened::File(handle)) => handle,
        Ok(owner::Opened::Absent) => return Ok(None),
        Ok(owner::Opened::Refused(why)) => return Err(refused(why)),
        Err(e) => return Err(entry(read_error(&e, &display))),
    };
    // The opener refused every entry but a regular file.
    let owner = || owner(p, path, || owner_of(&handle));
    if checked && let owner::Verdict::Refuse(why) = owner::verdict(EntryKind::Regular, owner()) {
        return Err(refused(why));
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut handle, &mut text)
        .map_err(|e| entry(read_error(&e, &display)))?;
    let layer = parse(&display, &text).map_err(entry)?;
    Ok(Some((file, layer)))
}

/// The project's config error for a refused root file, after `"{file}: "`
/// (D520, D521; P §6.4). The reason names why the check applied, the
/// `role` from [`owner_checked`]; without one only `NotRegular` arises.
fn refusal_message(why: owner::Refusal, role: Option<Role>) -> &'static str {
    use owner::Refusal::{NotOwned, NotRegular, Symlink};
    match (why, role) {
        (NotOwned, Some(Role::ForeignGit)) => {
            "not owned by you or root (its folder's .git is not yours or root's; \
             use --config to read it anyway)"
        }
        (NotOwned, Some(Role::Group)) => {
            "not owned by you or root (a group config file must be; fix its owner or \
             remove the folder from trusted-groups)"
        }
        (NotOwned, _) => {
            "not owned by you or root (a config file outside a git repository must be; \
             use --config to read it anyway)"
        }
        (Symlink, Some(Role::ForeignGit)) => {
            "is a symbolic link (its folder's .git is not yours or root's)"
        }
        (Symlink, _) => "is a symbolic link (a config file outside a git repository must not be)",
        (NotRegular, _) => "not a regular file",
    }
}

/// A config file that must exist, named `display` in messages.
fn read_named(path: &Path, display: &Path) -> Result<String, Fatal> {
    std::fs::read_to_string(path).map_err(|e| read_error(&e, display))
}

/// The fatal text of an error reading the config file `display`.
fn read_error(e: &std::io::Error, display: &Path) -> Fatal {
    if e.kind() == std::io::ErrorKind::NotFound {
        Fatal(format!("config file not found: {}", display.display()))
    } else {
        Fatal(format!("{}: {e}", display.display()))
    }
}

/// `config check [--global|--repo] FILE` (D114): read `file` (relative to
/// the cwd, named as given) and parse it as the run does, with the same
/// messages; offline, no env or CLI layer. Returns the stdout line.
pub fn check(p: &Process, cli: &Cli, file: &Path, global: bool) -> Result<String, Fatal> {
    let path = p.cwd.join(file);
    let text = read_named(&path, file)?;
    if global {
        global::parse(file, &text)?;
    } else if is_group_file(p, cli, &path)? {
        repo::parse_as(repo::FileKind::Group, file, &text)?;
    } else {
        repo::parse(file, &text)?;
    }
    Ok(format!("{}: ok\n", file.display()))
}

/// D530 (P §6.1): `path` is a group file when its folder meets conditions
/// 2–4 and a `trusted-groups` entry of the global config a run would read
/// lists it. Only `config check FILE` resolves the entries here; `--global`
/// never does (D536, F2).
fn is_group_file(p: &Process, cli: &Cli, path: &Path) -> Result<bool, Fatal> {
    let Some(dir) = path.parent().and_then(|d| std::fs::canonicalize(d).ok()) else {
        return Ok(false);
    };
    let source = global_source(p, cli)?;
    let global = global_layer(p, &source)?;
    let shown = global.as_ref().map(|(_, s)| s.clone()).unwrap_or_default();
    let entries = (global.as_ref()).and_then(|(l, _)| l.trusted_groups.as_deref());
    let home = group::canonical_home(&p.env);
    let trusted = group::resolve_trusted(entries.unwrap_or_default(), home.as_deref(), &shown)?;
    Ok(home.is_some_and(|h| group::is_group_dir(&dir, &h, &trusted, &group::FsProbe)))
}

/// A fatal error (exit 2 before the run, T-D22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fatal(pub String);

impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pin-toolkit: {}", self.0)
    }
}

/// A config file's TOML error as `{message} at line L, column C` (D124,
/// orchestrator decisions 12/14): never toml's source excerpt and never a
/// value from the file, since a token pasted under a typo'd key would reach
/// stderr and CI logs. L and C are 1-based, C in characters.
pub(crate) fn toml_error(e: &toml::de::Error, text: &str) -> String {
    // Review L2: a key in serde's message (`unknown field`) may hold a
    // line break; escaped, it cannot forge a line.
    let msg = redact(&escape(e.message().trim_end()));
    let Some(span) = e.span() else {
        return msg;
    };
    format!("{msg} at {}", line_column(text, span.start))
}

/// The first key or string value in `table` with a control character, as
/// `{key path}: control characters are not allowed` (decision 20, security
/// review L2): no config string needs one, and a line break would forge
/// lines in `config show`, stderr and CI logs. The path names the key
/// (non-bare segments quoted and [`escape`]d), never the value.
pub(crate) fn control_free(table: &toml::Table) -> Result<(), String> {
    fn bad(path: &str) -> Result<(), String> {
        Err(format!("{path}: control characters are not allowed"))
    }
    fn in_value(path: &str, v: &toml::Value) -> Result<(), String> {
        match v {
            toml::Value::String(s) if s.chars().any(char::is_control) => bad(path),
            toml::Value::Array(a) => a
                .iter()
                .enumerate()
                .try_for_each(|(i, v)| in_value(&format!("{path}[{i}]"), v)),
            toml::Value::Table(t) => in_table(path, t),
            _ => Ok(()),
        }
    }
    fn in_table(prefix: &str, t: &toml::Table) -> Result<(), String> {
        for (k, v) in t {
            let bare = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            let seg = match !k.is_empty() && k.bytes().all(bare) {
                true => k.clone(),
                false => format!("\"{}\"", escape(k)),
            };
            let path = match prefix {
                "" => seg,
                _ => format!("{prefix}.{seg}"),
            };
            if k.chars().any(char::is_control) {
                return bad(&path);
            }
            in_value(&path, v)?;
        }
        Ok(())
    }
    in_table("", table)
}

/// `line L, column C` of byte `offset` in `text` (1-based, C in
/// characters).
pub(crate) fn line_column(text: &str, offset: usize) -> String {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    format!("line {line}, column {column}")
}

/// serde's value-carrying messages with the value dropped:
/// ``invalid type: string "…", expected u64`` → `invalid type: string,
/// expected u64`; ``unknown variant `…`, expected …`` → `unknown variant,
/// expected …`. Keys (`unknown field `x``) stay: they locate the problem.
fn redact(msg: &str) -> String {
    // The expectation is the code's text; the value comes first and may
    // itself contain `, expected `, so split at the last one.
    fn split(rest: &str) -> Option<(&str, &str)> {
        rest.rfind(", expected ").map(|i| rest.split_at(i))
    }
    for prefix in ["invalid type: ", "invalid value: "] {
        if let Some((found, expected)) = msg.strip_prefix(prefix).and_then(split) {
            // `string "…"`, `integer `…``, `boolean `…``: the kind only.
            let kind = found.split(['"', '`']).next().unwrap_or("").trim_end();
            return format!("{prefix}{kind}{expected}");
        }
    }
    if let Some(rest) = msg.strip_prefix("unknown variant `") {
        let expected = split(rest).map_or("", |(_, e)| e);
        return format!("unknown variant{expected}");
    }
    msg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::policy::anyway::AnywayCase;
    use std::ffi::OsString;

    /// One field under test: set layer `k`'s value, read the folded value,
    /// and the expected value for "highest layer that set it" (`None` =
    /// the built-in default).
    struct Field {
        name: &'static str,
        set: fn(&mut Layer, usize),
        get: fn(&Effective) -> String,
        want: fn(Option<usize>) -> String,
    }

    fn b(k: usize) -> bool {
        k.is_multiple_of(2)
    }

    /// The `-match` text layer `k` sets: a regex when `b(k)`, else none.
    fn anyway_rx(k: usize) -> &'static str {
        if b(k) { "^APP_[0-9]+$" } else { "" }
    }

    fn plugin(l: &mut Layer) -> &mut PluginLayer {
        l.plugins.entry("x".into()).or_default()
    }

    /// A different action per layer (cycles through all three).
    fn act(k: usize) -> MoveAction {
        [MoveAction::Block, MoveAction::Warn, MoveAction::Quiet][k % 3]
    }

    fn rules(k: usize) -> Vec<RuleSpec> {
        vec![RuleSpec {
            pattern: format!("^r{k}"),
            action: act(k),
        }]
    }

    /// A `[limits]` network knob (K.T11): layer `k` sets `base + k`.
    macro_rules! net_field {
        ($name:expr, $field:ident, $base:literal) => {
            Field {
                name: $name,
                set: |l, k| l.$field = Some($base + k as u32),
                get: |e| e.net.$field.to_string(),
                want: |k| {
                    k.map_or(NetSettings::default().$field.to_string(), |k| {
                        ($base + k as u32).to_string()
                    })
                },
            }
        };
    }

    fn fields() -> Vec<Field> {
        vec![
            Field {
                name: keys::name::PLUGINS_FOLLOW,
                set: |l, k| l.follow = Some(b(k)),
                get: |e| e.follow.to_string(),
                want: |k| k.map_or(defaults::FOLLOW, b).to_string(),
            },
            Field {
                name: keys::name::GITLAB_CI_API_INCLUDES,
                set: |l, k| l.api_includes = Some(b(k)),
                get: |e| e.api_includes.to_string(),
                want: |k| k.map_or(defaults::API_INCLUDES, b).to_string(),
            },
            Field {
                name: keys::name::GITLAB_CI_API_SOURCES,
                set: |l, k| l.api_sources = Some(b(k)),
                get: |e| e.api_sources.to_string(),
                want: |k| k.map_or(defaults::API_SOURCES, b).to_string(),
            },
            Field {
                name: keys::name::GITLAB_CI_CHECK_UPSTREAM,
                set: |l, k| l.check_upstream = Some(b(k)),
                get: |e| e.check_upstream.to_string(),
                want: |k| k.map_or(defaults::CHECK_UPSTREAM, b).to_string(),
            },
            Field {
                name: keys::name::SEND_FOLLOWED_TEXT,
                set: |l, k| l.send_followed_text = Some(b(k)),
                get: |e| e.send_followed_text.to_string(),
                want: |k| k.map_or(defaults::SEND_FOLLOWED_TEXT, b).to_string(),
            },
            Field {
                name: keys::name::GROUP_CONFIG_IN_CI,
                set: |l, k| l.group_config_in_ci = Some(b(k)),
                get: |e| e.group_config_in_ci.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            net_field!(keys::name::LIMITS_HTTP_TIMEOUT_SECS, http_timeout_secs, 40),
            net_field!(
                keys::name::LIMITS_HELPER_TIMEOUT_SECS,
                helper_timeout_secs,
                50
            ),
            net_field!(keys::name::LIMITS_RETRY_ATTEMPTS, retry_attempts, 5),
            net_field!(keys::name::LIMITS_RETRY_BASE_MS, retry_base_ms, 60),
            net_field!(keys::name::LIMITS_RETRY_CAP_MS, retry_cap_ms, 70),
            net_field!(keys::name::LIMITS_RETRY_BUDGET_SECS, retry_budget_secs, 80),
            net_field!(
                keys::name::LIMITS_RETRY_AFTER_MAX_SECS,
                retry_after_max_secs,
                90
            ),
            Field {
                name: keys::name::PIN_STYLE,
                set: |l, k| l.style = Some(if b(k) { Style::Off } else { Style::Digest }),
                get: |e| e.style.as_str().to_string(),
                want: |k| if k.is_some_and(b) { "off" } else { "digest" }.to_string(),
            },
            Field {
                name: keys::name::PIN_UPDATE,
                set: |l, k| l.update = Some(b(k)),
                get: |e| e.update.enabled.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_UPDATE_MAJOR,
                set: |l, k| l.update_major = Some(b(k)),
                get: |e| e.update.allow_major.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_MIN_AGE_DAYS,
                set: |l, k| l.min_age_days = Some(10 + k as u32),
                get: |e| e.update.min_age_days.to_string(),
                want: |k| k.map_or(0, |k| 10 + k as u32).to_string(),
            },
            Field {
                name: keys::name::PIN_RELEASE_AGE_UNKNOWN,
                set: |l, k| {
                    l.unknown_age = Some(if b(k) {
                        AgePolicy::Block
                    } else {
                        AgePolicy::Allow
                    })
                },
                get: |e| format!("{:?}", e.update.unknown_age),
                want: |k| {
                    format!(
                        "{:?}",
                        if k.is_some_and(b) {
                            AgePolicy::Block
                        } else {
                            AgePolicy::Allow
                        }
                    )
                },
            },
            Field {
                name: keys::name::PIN_RELEASE_AGE_RELEASES,
                set: |l, k| l.releases = Some(b(k)),
                get: |e| e.update.releases.to_string(),
                want: |k| k.map_or(UpdatePolicy::for_tests().releases, b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS,
                set: |l, k| l.anyway[0].0 = Some(b(k)),
                get: |e| {
                    e.anyway
                        .setting(AnywayCase::DifferentArtifacts)
                        .0
                        .to_string()
                },
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_DIFFERENT_ARTIFACTS_MATCH,
                set: |l, k| l.anyway[0].1 = Some(anyway_rx(k).into()),
                get: |e| {
                    e.anyway
                        .setting(AnywayCase::DifferentArtifacts)
                        .1
                        .to_string()
                },
                want: |k| k.map_or("", anyway_rx).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_OTHER_READERS,
                set: |l, k| l.anyway[1].0 = Some(b(k)),
                get: |e| e.anyway.setting(AnywayCase::OtherReaders).0.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_OTHER_READERS_MATCH,
                set: |l, k| l.anyway[1].1 = Some(anyway_rx(k).into()),
                get: |e| e.anyway.setting(AnywayCase::OtherReaders).1.to_string(),
                want: |k| k.map_or("", anyway_rx).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_OUTSIDE_RUN,
                set: |l, k| l.anyway[2].0 = Some(b(k)),
                get: |e| e.anyway.setting(AnywayCase::OutsideRun).0.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_OUTSIDE_RUN_MATCH,
                set: |l, k| l.anyway[2].1 = Some(anyway_rx(k).into()),
                get: |e| e.anyway.setting(AnywayCase::OutsideRun).1.to_string(),
                want: |k| k.map_or("", anyway_rx).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION,
                set: |l, k| l.anyway[3].0 = Some(b(k)),
                get: |e| {
                    e.anyway
                        .setting(AnywayCase::FollowedDefinition)
                        .0
                        .to_string()
                },
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_FOLLOWED_DEFINITION_MATCH,
                set: |l, k| l.anyway[3].1 = Some(anyway_rx(k).into()),
                get: |e| {
                    e.anyway
                        .setting(AnywayCase::FollowedDefinition)
                        .1
                        .to_string()
                },
                want: |k| k.map_or("", anyway_rx).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE,
                set: |l, k| l.anyway[4].0 = Some(b(k)),
                get: |e| e.anyway.setting(AnywayCase::UnseenInclude).0.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::PIN_RESOLVE_ANYWAY_UNSEEN_INCLUDE_MATCH,
                set: |l, k| l.anyway[4].1 = Some(anyway_rx(k).into()),
                get: |e| e.anyway.setting(AnywayCase::UnseenInclude).1.to_string(),
                want: |k| k.map_or("", anyway_rx).to_string(),
            },
            Field {
                name: keys::name::PIN_RELEASE_AGE_UNDATED,
                set: |l, k| {
                    l.undated = Some(if b(k) {
                        Undated::CommitDate
                    } else {
                        Undated::Unknown
                    })
                },
                get: |e| format!("{:?}", e.update.undated),
                want: |k| {
                    format!(
                        "{:?}",
                        k.map_or(UpdatePolicy::for_tests().undated, |k| if b(k) {
                            Undated::CommitDate
                        } else {
                            Undated::Unknown
                        })
                    )
                },
            },
            Field {
                name: keys::name::MOVED_TAGS_GIT_EXACT,
                set: |l, k| l.moved_git_exact = Some(act(k)),
                get: |e| format!("{:?}", e.moved.git_exact),
                want: |k| format!("{:?}", k.map_or(pin_core::moved::DEFAULT_GIT_EXACT, act)),
            },
            Field {
                name: keys::name::MOVED_TAGS_IMAGE_EXACT,
                set: |l, k| l.moved_image_exact = Some(act(k)),
                get: |e| format!("{:?}", e.moved.image_exact),
                want: |k| format!("{:?}", k.map_or(pin_core::moved::DEFAULT_IMAGE_EXACT, act)),
            },
            Field {
                name: keys::name::MOVED_TAGS_FLOATING,
                set: |l, k| l.moved_floating = Some(act(k)),
                get: |e| format!("{:?}", e.moved.floating),
                want: |k| format!("{:?}", k.map_or(pin_core::moved::DEFAULT_FLOATING, act)),
            },
            Field {
                name: keys::name::MOVED_TAGS_RULES,
                set: |l, k| l.moved_rules = Some(rules(k)),
                get: |e| format!("{:?}", e.moved.rules),
                // Replace-merge: only the highest layer's list survives.
                want: |k| format!("{:?}", k.map_or(vec![], rules)),
            },
            Field {
                name: keys::name::MOVED_TAGS_ACCEPT,
                set: |l, k| l.accept_moved = Some(b(k)),
                get: |e| e.moved.accept.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::CONCURRENCY,
                set: |l, k| l.concurrency = Some(1 + k),
                get: |e| e.concurrency.to_string(),
                want: |k| k.map_or(defaults::CONCURRENCY, |k| 1 + k).to_string(),
            },
            Field {
                name: keys::name::LIMITS_TAG_LIST_PAGES,
                set: |l, k| l.tag_list_pages = Some(10 + k as u32),
                get: |e| e.limits.tag_list_pages.to_string(),
                want: |k| {
                    k.map_or(Limits::default().tag_list_pages, |k| 10 + k as u32)
                        .to_string()
                },
            },
            Field {
                name: keys::name::LIMITS_TAG_LIST_MIB,
                set: |l, k| l.tag_list_mib = Some(20 + k as u32),
                get: |e| e.limits.tag_list_mib.to_string(),
                want: |k| {
                    k.map_or(Limits::default().tag_list_mib, |k| 20 + k as u32)
                        .to_string()
                },
            },
            Field {
                name: keys::name::LIMITS_RESPONSE_MIB,
                set: |l, k| l.response_mib = Some(30 + k as u32),
                get: |e| e.limits.response_mib.to_string(),
                want: |k| {
                    k.map_or(Limits::default().response_mib, |k| 30 + k as u32)
                        .to_string()
                },
            },
            Field {
                name: keys::name::LIMITS_PROJECT_UNITS,
                set: |l, k| l.project_units = Some(200_000 + k as u32),
                get: |e| e.project_units.to_string(),
                want: |k| {
                    k.map_or(keys::DEFAULT_PROJECT_UNITS, |k| 200_000 + k)
                        .to_string()
                },
            },
            Field {
                name: keys::name::WALK_GITIGNORE,
                set: |l, k| l.gitignore = Some(b(k)),
                get: |e| e.gitignore.to_string(),
                want: |k| k.is_none_or(b).to_string(),
            },
            Field {
                name: keys::name::TRUST_GITLAB_REGISTRY,
                set: |l, k| l.trust_gitlab_registry = Some(b(k)),
                get: |e| e.trust_gitlab_registry.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::OWN_PATH_API,
                set: |l, k| l.own_path_api = Some(b(k)),
                get: |e| e.own_path_api.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::REPO_REMOTE_READS_MODE,
                set: |l, k| {
                    l.repo_remote_reads =
                        Some([GateMode::Ask, GateMode::AskOnce, GateMode::Deny][k % 3])
                },
                get: |e| e.repo_remote_reads.as_str().to_string(),
                want: |k| {
                    k.map_or("allow", |k| ["ask", "ask-once", "deny"][k % 3])
                        .to_string()
                },
            },
            Field {
                name: keys::name::JSON,
                set: |l, k| l.json = Some(b(k)),
                get: |e| e.json.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::SUMMARY,
                set: |l, k| l.summary = Some(b(k)),
                get: |e| e.summary.to_string(),
                want: |k| k.is_none_or(b).to_string(),
            },
            Field {
                name: keys::name::DEBUG,
                set: |l, k| l.debug = Some(b(k)),
                get: |e| e.debug.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::VARIABLES,
                set: |l, k| l.variables = Some(b(k)),
                get: |e| e.variables.to_string(),
                want: |k| k.is_none_or(b).to_string(),
            },
            Field {
                name: keys::name::STRICT_RESOLUTION,
                set: |l, k| l.strict_resolution = Some(b(k)),
                get: |e| e.strict_resolution.to_string(),
                want: |k| k.is_none_or(b).to_string(),
            },
            Field {
                name: keys::name::VERBOSITY,
                set: |l, k| {
                    l.verbosity = Some(match k % 3 {
                        0 => Verbosity::Quiet,
                        1 => Verbosity::Default,
                        _ => Verbosity::Verbose,
                    })
                },
                get: |e| e.verbosity.as_str().to_string(),
                want: |k| {
                    match k.map(|k| k % 3) {
                        None | Some(1) => "default",
                        Some(0) => "quiet",
                        Some(_) => "verbose",
                    }
                    .to_string()
                },
            },
            Field {
                name: keys::name::DRY_RUN,
                set: |l, k| l.dry_run = Some(b(k)),
                get: |e| e.dry_run.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::CHECK,
                set: |l, k| l.check = Some(b(k)),
                get: |e| e.check.to_string(),
                want: |k| k.is_some_and(b).to_string(),
            },
            Field {
                name: keys::name::ONLY,
                set: |l, k| l.only = Some(vec![format!("p{k}")]),
                get: |e| format!("{:?}", e.only),
                want: |k| format!("{:?}", k.map(|k| vec![format!("p{k}")])),
            },
            Field {
                name: keys::name::SKIP,
                set: |l, k| l.skip = Some(vec![format!("p{k}")]),
                get: |e| format!("{:?}", e.skip),
                want: |k| format!("{:?}", k.map_or(vec![], |k| vec![format!("p{k}")])),
            },
            Field {
                name: keys::name::GITLAB_HOST,
                set: |l, k| l.gitlab_host = Some(format!("h{k}.example")),
                get: |e| format!("{:?}", e.gitlab_host),
                want: |k| format!("{:?}", k.map(|k| format!("h{k}.example"))),
            },
            Field {
                name: "hosts",
                set: |l, k| {
                    l.hosts = Some(
                        [(
                            format!("h{k}.example"),
                            HostBinding::Gitlab {
                                token_env: Some(format!("T{k}")),
                                ca_file: None,
                                registry: None,
                                remote_reads: None,
                                remote_read_paths: None,
                            },
                        )]
                        .into(),
                    )
                },
                get: |e| format!("{:?}", e.hosts),
                // Replace-merge: only the highest layer's map survives.
                want: |k| {
                    let map: BTreeMap<String, HostBinding> = k
                        .map(|k| {
                            (
                                format!("h{k}.example"),
                                HostBinding::Gitlab {
                                    token_env: Some(format!("T{k}")),
                                    ca_file: None,
                                    registry: None,
                                    remote_reads: None,
                                    remote_read_paths: None,
                                },
                            )
                        })
                        .into_iter()
                        .collect();
                    format!("{map:?}")
                },
            },
            Field {
                name: keys::name::PLUGINS_RUN,
                set: |l, k| plugin(l).run = Some(b(k)),
                get: |e| format!("{:?}", e.plugins.get("x").and_then(|p| p.run)),
                want: |k| format!("{:?}", k.map(b)),
            },
            Field {
                name: keys::name::HELM_VALUES_TAG_DIGEST,
                set: |l, k| plugin(l).tag_digest = Some(b(k)),
                get: |e| format!("{:?}", e.plugins.get("x").and_then(|p| p.tag_digest)),
                want: |k| format!("{:?}", k.map(b)),
            },
            Field {
                name: keys::name::GITLAB_CI_STRICT_RESOLUTION,
                set: |l, k| plugin(l).strict_resolution = Some(b(k)),
                get: |e| format!("{:?}", e.plugins.get("x").and_then(|p| p.strict_resolution)),
                want: |k| format!("{:?}", k.map(b)),
            },
            Field {
                name: "plugins.x.options",
                set: |l, k| {
                    let mut t = toml::Table::new();
                    t.insert("k".into(), toml::Value::Integer(k as i64));
                    plugin(l).options = Some(t);
                },
                get: |e| format!("{:?}", e.plugins.get("x").and_then(|p| p.options.clone())),
                want: |k| {
                    format!(
                        "{:?}",
                        k.map(|k| {
                            let mut t = toml::Table::new();
                            t.insert("k".into(), toml::Value::Integer(k as i64));
                            t
                        })
                    )
                },
            },
        ]
    }

    /// P-prec over every presence pattern of
    /// L = [defaults, global, repo, env, cli].
    #[test]
    fn fold_scalars_last_wins() {
        for f in fields() {
            for pattern in 0u8..32 {
                let mut layers = vec![Layer::default(); 5];
                for (k, l) in layers.iter_mut().enumerate() {
                    if pattern & (1 << k) != 0 {
                        (f.set)(l, k);
                    }
                }
                let highest = (0..5).rev().find(|k| pattern & (1 << k) != 0);
                assert_eq!(
                    (f.get)(&Effective::fold(&layers)),
                    (f.want)(highest),
                    "{} with layers {pattern:05b} set",
                    f.name
                );
            }
        }
    }

    /// V1d2a.T14 (P §9.5, §8.9): the two rules turn both variable
    /// classes off under the label of the layer that set `variables =
    /// false` (CLI over env, plan review L2); a literal subject keeps the
    /// defaults, and `true` adds no rule.
    #[test]
    fn no_variables_rule_labels() {
        let at = |origin: Origin, v: bool| Layer {
            origin,
            variables: Some(v),
            ..Layer::default()
        };
        let decide = |layers: &[Layer], where_: Where| {
            let cell = Subject {
                plugin: "gitlab-ci",
                kind: "image",
                where_,
                whose: Some(Whose::ThirdParty),
            };
            let d = cell_policy(&Effective::fold(layers)).decide(&cell);
            (d.style, d.rule)
        };
        let off = |label: &str| (Style::Off, label.to_string());
        let defaults = (Style::Digest, "defaults".to_string());
        let rows = [
            (vec![at(Origin::Env, false)], off("PIN_TOOLKIT_VARIABLES")),
            (vec![at(Origin::Cli, false)], off("--no-variables")),
            (
                vec![at(Origin::Env, true), at(Origin::Cli, false)],
                off("--no-variables"),
            ),
            (
                vec![at(Origin::Env, false), at(Origin::Cli, true)],
                defaults.clone(),
            ),
            (vec![at(Origin::Env, true)], defaults.clone()),
        ];
        for (layers, want) in rows {
            for w in [Where::Variable, Where::VariablePart] {
                assert_eq!(decide(&layers, w), want, "{w:?} {layers:?}");
            }
            assert_eq!(decide(&layers, Where::Literal), defaults, "{layers:?}");
        }
    }

    /// O5 (K.T11): `apply` hands every network knob and the caps to the
    /// resolvers; each of the seven is set to a distinct non-default value
    /// and read back from `renv.net`.
    #[test]
    fn net_settings_reach_resolver_env() {
        fn read(r: &ResolverEnv) -> NetSettings {
            let ms = |d: std::time::Duration| u64::try_from(d.as_millis()).unwrap();
            NetSettings {
                http_timeout_secs: r.net.timeout.as_secs(),
                helper_timeout_secs: r.net.helper_timeout.as_secs(),
                retry_attempts: r.net.retry.max_attempts,
                retry_base_ms: ms(r.net.retry.base),
                retry_cap_ms: ms(r.net.retry.cap),
                retry_budget_secs: r.net.retry.budget.as_secs(),
                retry_after_max_secs: r.net.retry.max_retry_after.as_secs(),
            }
        }
        let renv = || ResolverEnv::from_vars(&BTreeMap::new(), None, Default::default()).unwrap();
        let d = NetSettings::default();
        assert_eq!(read(&renv()), d, "the defaults agree with pin-core's");
        let set = NetSettings {
            http_timeout_secs: 7,
            helper_timeout_secs: 8,
            retry_attempts: 9,
            retry_base_ms: 10,
            retry_cap_ms: 11,
            retry_budget_secs: 12,
            retry_after_max_secs: 13,
        };
        let fields = |n: &NetSettings| {
            [
                n.http_timeout_secs,
                n.helper_timeout_secs,
                u64::from(n.retry_attempts),
                n.retry_base_ms,
                n.retry_cap_ms,
                n.retry_budget_secs,
                n.retry_after_max_secs,
            ]
        };
        for (i, (s, d)) in fields(&set).iter().zip(fields(&d)).enumerate() {
            assert_ne!(*s, d, "knob {i} must differ from its default");
        }
        let mut eff = Effective::fold(&[]);
        eff.net = set;
        eff.limits = Limits {
            tag_list_pages: 3,
            tag_list_mib: 4,
            response_mib: 5,
        };
        let mut r = renv();
        apply(&eff, &mut r);
        assert_eq!(read(&r), set);
        assert_eq!(r.limits, eff.limits);
    }

    /// V1e1b.T2 (D479): no layer sets `[plugins.gitlab-ci.sources]`, so
    /// there is no entry (T14 folds them).
    #[test]
    fn fold_without_sources_is_empty() {
        assert!(Layer::default().sources.is_empty());
        assert_eq!(Effective::fold(&[]).sources, EffSources::default());
        assert_eq!(
            Effective::fold(&[Layer::default()]).sources,
            EffSources::default()
        );
    }

    /// A layer of `origin` with the `sources` entries `(key, value)`, folded as
    /// `value::sources_table` folds them.
    fn with_sources(origin: Origin, entries: &[(&str, value::SourceValue)]) -> Layer {
        let entry = |(k, v): &(&str, value::SourceValue)| {
            (k.to_ascii_lowercase(), (k.to_string(), v.clone()))
        };
        Layer {
            origin,
            sources: entries.iter().map(entry).collect(),
            ..Layer::default()
        }
    }

    fn source_url(project: &str) -> value::SourceValue {
        value::SourceValue::Url {
            host: "gitlab.example.com".into(),
            project: project.into(),
        }
    }

    /// V1e1b.T14 (V §9 "merge per key", D472): per slot and folded key the
    /// nearest layer's entry wins; the other keys of a lower layer stay.
    #[test]
    fn sources_merge_per_key_nearest() {
        use value::SourceValue::Local;
        let low = with_sources(
            Origin::Global,
            &[
                ("a/b", Local("/low/ab".into())),
                ("c/d", Local("/low/cd".into())),
            ],
        );
        let high = with_sources(Origin::Global, &[("A/b", Local("/high/ab".into()))]);
        let repo_low = with_sources(Origin::Repo, &[("e/f", source_url("low/ef"))]);
        let repo_high = with_sources(
            Origin::Repo,
            &[("E/F", source_url("high/ef")), ("g/h", source_url("g/h"))],
        );
        let eff = Effective::fold(&[low, high, repo_low, repo_high]);
        let trusted = |k: &str, v: &str| {
            let entry = (k.to_string(), Local(v.into()), Origin::Global);
            (k.to_ascii_lowercase(), entry)
        };
        let want: BTreeMap<_, _> = [trusted("A/b", "/high/ab"), trusted("c/d", "/low/cd")].into();
        assert_eq!(eff.sources.trusted, want);
        let repo = |k: &str, p: &str| (k.to_ascii_lowercase(), (k.to_string(), source_url(p)));
        let want: BTreeMap<_, _> = [repo("E/F", "high/ef"), repo("g/h", "g/h")].into();
        assert_eq!(eff.sources.repo, want);
    }

    /// MG.T3c (D591, D592): a group layer's entries take the trusted slot
    /// with origin `Group`; the layers in `repo_at` (a loose project's own
    /// files, D601) take the repository slot, the nearest winning; the
    /// others keep theirs.
    #[test]
    fn fold_group_sources_slots() {
        use value::SourceValue::Local;
        let global = with_sources(Origin::Global, &[("a/b", Local("/g/ab".into()))]);
        let outer = with_sources(
            Origin::Group,
            &[
                ("c/d", source_url("outer/cd")),
                ("e/f", Local("/o/ef".into())),
            ],
        );
        let loose = with_sources(Origin::Group, &[("C/d", source_url("loose/cd"))]);
        let layers = [global, outer, loose];
        let trusted =
            |k: &str, v: value::SourceValue, o| (k.to_ascii_lowercase(), (k.into(), v, o));
        let eff = Effective::fold_at(&layers, &(2..3).collect());
        let want: BTreeMap<_, _> = [
            trusted("a/b", Local("/g/ab".into()), Origin::Global),
            trusted("c/d", source_url("outer/cd"), Origin::Group),
            trusted("e/f", Local("/o/ef".into()), Origin::Group),
        ]
        .into();
        assert_eq!(eff.sources.trusted, want);
        let repo = ("C/d".to_string(), source_url("loose/cd"));
        assert_eq!(eff.sources.repo, [("c/d".to_string(), repo)].into());
        // D601: two own files, both in the repository slot, nearest wins.
        let eff = Effective::fold_at(&layers, &(1..3).collect());
        let trusted_only = [trusted("a/b", Local("/g/ab".into()), Origin::Global)];
        assert_eq!(eff.sources.trusted, trusted_only.into());
        let repo = |k: &str, v| (k.to_ascii_lowercase(), (k.to_string(), v));
        let want: BTreeMap<_, _> = [
            repo("C/d", source_url("loose/cd")),
            repo("e/f", Local("/o/ef".into())),
        ]
        .into();
        assert_eq!(eff.sources.repo, want);
        // Below the loose project its file is a group layer: nearest wins.
        let eff = Effective::fold_at(&layers, &(0..0).collect());
        assert_eq!(eff.sources, Effective::fold(&layers).sources);
        assert!(eff.sources.repo.is_empty());
        let got = eff.sources.trusted.get("c/d");
        let want = ("C/d".to_string(), source_url("loose/cd"), Origin::Group);
        assert_eq!(got, Some(&want));
    }

    /// V1e1b.T14 (D472, row 73): a repository entry does not replace the
    /// global entry of the same project, each keeps its slot; layers of no
    /// slot (`slot_of` → `None`) add nothing.
    #[test]
    fn sources_repo_keeps_trusted_slot() {
        use value::SourceValue::Local;
        let global = with_sources(Origin::Global, &[("Team/Lib", Local("/src/lib".into()))]);
        let repo = with_sources(Origin::Repo, &[("team/lib", source_url("team/lib"))]);
        let stray = |o| with_sources(o, &[("x/y", source_url("x/y"))]);
        let layers = [
            stray(Origin::Default),
            global,
            repo,
            stray(Origin::Env),
            stray(Origin::Cli),
        ];
        let eff = Effective::fold(&layers);
        let trusted = (
            "Team/Lib".to_string(),
            Local("/src/lib".into()),
            Origin::Global,
        );
        assert_eq!(
            eff.sources.trusted,
            [("team/lib".to_string(), trusted)].into()
        );
        let repo = ("team/lib".to_string(), source_url("team/lib"));
        assert_eq!(eff.sources.repo, [("team/lib".to_string(), repo)].into());
        assert_eq!(slot_of(Origin::Repo), Some(Slot::Repo));
        assert_eq!(slot_of(Origin::Global), Some(Slot::Trusted));
        for o in [Origin::Default, Origin::Env, Origin::Cli] {
            assert_eq!(slot_of(o), None, "{o}");
        }
    }

    /// The built-in moved-tag settings are pin-core's constants (D80).
    #[test]
    fn fold_moved_defaults_are_the_constants() {
        use pin_core::moved::{DEFAULT_FLOATING, DEFAULT_GIT_EXACT, DEFAULT_IMAGE_EXACT};
        let want = MovedSpec {
            git_exact: DEFAULT_GIT_EXACT,
            image_exact: DEFAULT_IMAGE_EXACT,
            floating: DEFAULT_FLOATING,
            rules: vec![],
            accept: false,
        };
        assert_eq!(Effective::fold(&[]).moved, want);
        assert_eq!(
            Effective::fold(&[Layer::default(), Layer::default()]).moved,
            want
        );
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn fold_lists() {
        let mut l0 = Layer::default();
        let p0 = plugin(&mut l0);
        p0.files = Some(strings(&["a", "b"]));
        p0.gitlab_hosts = Some(strings(&["g1", "g2"]));
        p0.ignore = strings(&["i0"]);
        let mut l1 = Layer::default();
        let p1 = plugin(&mut l1);
        p1.ignore = strings(&["i1a", "i1b"]);
        let mut l2 = Layer::default();
        let p2 = plugin(&mut l2);
        p2.files = Some(strings(&["c"]));
        p2.gitlab_hosts = Some(strings(&["g3"]));
        let mut l3 = Layer::default();
        plugin(&mut l3).ignore = strings(&["i3"]);
        l3.check = Some(true);
        l3.dry_run = Some(false);

        let e = Effective::fold(&[l0, l1, l2, l3]);
        let x = &e.plugins["x"];
        assert_eq!(x.files, Some(strings(&["c"])), "files replace");
        assert_eq!(
            x.gitlab_hosts,
            Some(strings(&["g3"])),
            "gitlab-hosts replace"
        );
        assert_eq!(
            x.ignore,
            strings(&["i0", "i1a", "i1b", "i3"]),
            "ignore concatenates"
        );
        assert!(e.check && e.dry_run, "check ⇒ dry_run");

        let d = Effective::fold(&[]);
        assert_eq!(d.concurrency, 4);
        assert!(d.gitignore, "walk.gitignore defaults to true");
        assert_eq!(d.update, UpdatePolicy::for_tests());
        assert!(!d.json && !d.dry_run && !d.check);
        assert_eq!((d.only, d.skip, d.gitlab_host), (None, vec![], None));
        assert!(d.hosts.is_empty() && d.plugins.is_empty());
        assert_eq!(d.limits, Limits::default(), "the built-in caps");
    }

    /// M-C.T19 (D187, D188 amended: T40 M2, F.13): the rules sort by (rank,
    /// selectors, kind, index); a file rule's label is its index in the
    /// file as written (the one of its parse errors), whatever the sort
    /// puts first; a layer's `[pin]` settings are one selector-less rule at
    /// its rank.
    #[test]
    fn fold_orders_rules() {
        let text = "version = 1\n\
                    [[pin.rules]]\nwhat = \"gitlab-ci:image\"\nwhose = \"third-party\"\nstyle = \"off\"\n\
                    [[pin.rules]]\nwhat = \"gitlab-ci\"\nstyle = \"off\"\n";
        let repo = Layer {
            origin: Origin::Repo,
            ..repo::parse(Path::new(REPO_FILE), text).expect("valid rules")
        };
        let env = Layer {
            origin: Origin::Env,
            ..env::layer(&[("PIN_TOOLKIT_UPDATE".to_string(), "true".to_string())].into())
                .expect("valid env")
        };
        let eff = Effective::fold(&[repo, env]);
        type Key = (u16, u8, u8, u16);
        let got: Vec<(Key, &str)> = eff
            .rules
            .iter()
            .map(|r| (r.key, r.label.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ((RANK_REPO, 1, 0, 1), "pin.rules[1] in repo"),
                ((RANK_REPO, 2, 1, 0), "pin.rules[0] in repo"),
                ((RANK_ENV, 0, 0, 0), "env"),
            ]
        );
        let first = &eff.rules[0];
        assert_eq!(first.what, What::parse("gitlab-ci"));
        assert_eq!(first.set.style, Some(Style::Off));
        let base = &eff.rules[2];
        assert_eq!((base.selectors(), base.set.update), (0, Some(true)));
    }

    /// A layer from `origin` with `[pin] style` and `[[pin.rules]]` `rules`
    /// (selectors `what`, `whose`; each `style`).
    fn styled(origin: Origin, style: Option<Style>, rules: &[(Option<&str>, Style)]) -> Layer {
        let rule = |(i, (what, style)): (usize, &(Option<&str>, Style))| PinRuleSpec {
            what: what.and_then(What::parse),
            where_: None,
            whose: Some(Whose::ThirdParty),
            set: Settings {
                style: Some(*style),
                ..Settings::NONE
            },
            index: i as u16,
            label: None,
        };
        Layer {
            origin,
            style,
            rules: (!rules.is_empty()).then(|| rules.iter().enumerate().map(rule).collect()),
            ..Layer::default()
        }
    }

    /// MG.T8 (D517 amended, review H3; P §6.2, D187; PT-C21 group half):
    /// one rank per group layer, outermost lowest, all below the
    /// repository's; an inner group's `[pin]` beats an outer group's more
    /// specific rule, the repository beats both; one `group` label.
    #[test]
    fn fold_group_layers() {
        use Origin::{Global, Group, Repo};
        let cell = Subject {
            plugin: "gitlab-ci",
            kind: "image",
            where_: Where::Literal,
            whose: Some(Whose::ThirdParty),
        };
        let decide = |layers: &[Layer]| {
            let e = Effective::fold(layers);
            (e.style, cell_policy(&e).decide(&cell).style)
        };
        let (digest, off) = (Style::Digest, Style::Off);
        let global = || Layer::default().tagged(Global);
        // `pin.style`: inner beats outer, the repository beats both.
        let outer = styled(Group, Some(off), &[]);
        let inner = styled(Group, Some(digest), &[]);
        let layers = [global(), outer.clone(), inner.clone()];
        assert_eq!(decide(&layers), (digest, digest), "inner over outer");
        let repo = styled(Repo, Some(off), &[]);
        let layers = [global(), outer.clone(), inner.clone(), repo];
        assert_eq!(decide(&layers), (off, off), "repo over both");
        // (a) an outer group's rule against the inner group's `[pin]`.
        let outer_rule = styled(Group, None, &[(None, off)]);
        let a = decide(&[global(), outer_rule, inner.clone()]).1;
        // (b) an outer rule with two selectors against an inner one with one.
        let outer_two = styled(Group, None, &[(Some("gitlab-ci"), off)]);
        let inner_one = styled(Group, None, &[(None, digest)]);
        let b = decide(&[global(), outer_two, inner_one]).1;
        assert_eq!((a, b), (digest, digest), "(a), (b)");
        // Ranks and labels of the group rules.
        let e = Effective::fold(&[global(), outer.clone(), styled(Group, None, &[(None, off)])]);
        let ranks: Vec<(u16, &str)> = (e.rules.iter())
            .filter(|r| r.key.0 != RANK_DEFAULTS)
            .map(|r| (r.key.0, r.label.as_str()))
            .collect();
        let want = [
            (RANK_GROUP_BASE, "group"),
            (RANK_GROUP_BASE + 1, "pin.rules[0] in group"),
        ];
        assert_eq!(ranks, want);
        assert!(
            ranks
                .iter()
                .all(|(r, _)| is_group_rank(*r) && *r < RANK_REPO)
        );
        // `[pin.resolve-anyway] other-readers`: the repository over a group.
        let i = AnywayCase::ALL
            .iter()
            .position(|c| *c == AnywayCase::OtherReaders);
        let anyway = |origin, on| {
            let mut l = Layer::default().tagged(origin);
            l.anyway[i.unwrap()].0 = Some(on);
            l
        };
        let other = |layers: &[Layer]| {
            let e = Effective::fold(layers);
            e.anyway.setting(AnywayCase::OtherReaders).0
        };
        assert!(!other(&[
            global(),
            anyway(Group, true),
            anyway(Repo, false)
        ]));
        assert!(other(&[global(), anyway(Group, true)]));
        assert!(other(&[anyway(Group, false), anyway(Group, true)]));
    }

    /// PD26, PD62 (T15): `debug` overrides the three settings; otherwise
    /// each verbosity is its own level.
    #[test]
    fn level_debug_overrides() {
        let mut e = Effective::fold(&[]);
        for (v, want) in [
            (Verbosity::Quiet, Level::Quiet),
            (Verbosity::Default, Level::Default),
            (Verbosity::Verbose, Level::Verbose),
        ] {
            e.verbosity = v;
            e.debug = false;
            assert_eq!(e.level(), want, "{v:?}");
            e.debug = true;
            assert_eq!(e.level(), Level::Debug, "{v:?} with debug");
        }
    }

    /// §D.5 (K.T15, M3): the merge rule of every file key, literally.
    #[test]
    fn merge_rule_matches_registry() {
        use keys::Merge::{Concat, Last, Nearest, NearestDedup, Never, Replace};
        let want: BTreeMap<&str, keys::Merge> = [
            ("json", Last),
            ("verbosity", Last),
            ("summary", Last),
            ("concurrency", Last),
            ("gitlab-host", Last),
            ("walk.gitignore", Last),
            ("strict-resolution", Last),
            ("limits.tag-list-pages", Last),
            ("limits.tag-list-mib", Last),
            ("limits.response-mib", Last),
            ("limits.project-units", Last),
            ("limits.http-timeout-secs", Last),
            ("limits.helper-timeout-secs", Last),
            ("limits.retry-attempts", Last),
            ("limits.retry-base-ms", Last),
            ("limits.retry-cap-ms", Last),
            ("limits.retry-budget-secs", Last),
            ("limits.retry-after-max-secs", Last),
            ("hosts.<host>.kind", Replace),
            ("hosts.<host>.token-env", Replace),
            ("hosts.<host>.username-env", Replace),
            ("hosts.<host>.password-env", Replace),
            ("hosts.<host>.ca-file", Replace),
            ("hosts.<host>.registry", Replace),
            ("hosts.<host>.remote-reads", Replace),
            ("hosts.<host>.remote-read-paths", Replace),
            ("pin.style", Last),
            ("pin.update", Last),
            ("pin.update-major", Last),
            ("pin.min-age-days", Last),
            ("pin.release-age-unknown", Last),
            ("pin.release-age-releases", Last),
            ("pin.release-age-undated", Last),
            ("trusted-groups", Replace),
            ("group-config-in-ci", Last),
            ("trusted-registries", Nearest),
            ("trust-gitlab-registry", Last),
            ("own-path-api", Last),
            ("plugins.<id>.follow", Last),
            ("plugins.gitlab-ci.api-includes", Last),
            ("plugins.gitlab-ci.api-sources", Last),
            ("plugins.gitlab-ci.check-upstream", Last),
            ("plugins.gitlab-ci.sources.<project>", Replace),
            ("send-followed-text", Last),
            ("repo-remote-reads.mode", Last),
            ("repo-remote-reads.allow", Never),
            ("repo-remote-reads.deny", Never),
            ("pin.own", Replace),
            ("pin.rules", Concat),
            ("pin.resolve-anyway.different-artifacts", Last),
            ("pin.resolve-anyway.different-artifacts-match", Last),
            ("pin.resolve-anyway.other-readers", Last),
            ("pin.resolve-anyway.other-readers-match", Last),
            ("pin.resolve-anyway.outside-run", Last),
            ("pin.resolve-anyway.outside-run-match", Last),
            ("pin.resolve-anyway.followed-definition", Last),
            ("pin.resolve-anyway.followed-definition-match", Last),
            ("pin.resolve-anyway.unseen-include", Last),
            ("pin.resolve-anyway.unseen-include-match", Last),
            ("moved-tags.git-exact", Last),
            ("moved-tags.image-exact", Last),
            ("moved-tags.floating", Last),
            ("moved-tags.rules", Replace),
            ("plugins.<id>.run", Last),
            ("plugins.<id>.files", Replace),
            ("plugins.<id>.ignore", Nearest),
            ("plugins.gitlab-ci.gitlab-hosts", Replace),
            ("plugins.gitlab-ci.image-paths", NearestDedup),
            ("plugins.gitlab-ci.strict-resolution", Last),
            ("plugins.helm.aliases.<name>", Replace),
            ("plugins.helm.values.tag-digest", Last),
            // §D.1 row 31: merge "—" (one value, checked first).
            ("version", Never),
        ]
        .into();
        let file =
            |k: &&keys::Key| k.layers.has(keys::Layers::GLOBAL) || k.layers.has(keys::Layers::REPO);
        let got: BTreeMap<&str, keys::Merge> = keys::KEYS
            .iter()
            .filter(file)
            .map(|k| (k.name, k.merge))
            .collect();
        assert_eq!(got, want);
    }

    /// `Merge::Last` keys resolved before the fold, not by
    /// `Effective::fold`: `config.repo-file` (`repo_layer`: `--config`
    /// over `PIN_TOOLKIT_CONFIG`).
    const NOT_FOLDED: &[&str] = &[keys::name::CONFIG_REPO_FILE];

    fn keys_with(m: keys::Merge) -> Vec<&'static keys::Key> {
        keys::KEYS.iter().filter(|k| k.merge == m).collect()
    }

    /// P-prec for one row over every presence pattern of
    /// L = [defaults, global, repo, env, cli].
    fn assert_last_wins(f: &Field) {
        for pattern in 0u8..32 {
            let mut layers = vec![Layer::default(); 5];
            for (k, l) in layers.iter_mut().enumerate() {
                if pattern & (1 << k) != 0 {
                    (f.set)(l, k);
                }
            }
            let highest = (0..5).rev().find(|k| pattern & (1 << k) != 0);
            assert_eq!(
                (f.get)(&Effective::fold(&layers)),
                (f.want)(highest),
                "{} with layers {pattern:05b} set",
                f.name
            );
        }
    }

    /// K.T15: ∀ `Merge::Last` key, the highest layer that sets it wins.
    #[test]
    fn merge_last_wins_scalars() {
        let rows = fields();
        let mut n = 0;
        for k in keys_with(keys::Merge::Last) {
            if NOT_FOLDED.contains(&k.name) {
                continue;
            }
            let f = rows.iter().find(|f| f.name == k.name);
            assert_last_wins(f.unwrap_or_else(|| panic!("{}: no fold row", k.name)));
            n += 1;
        }
        for name in NOT_FOLDED {
            let k = keys::get(name).map(|k| k.merge);
            assert_eq!(k, Some(keys::Merge::Last), "{name}");
        }
        assert!(n >= 28, "only {n} last-wins keys");
    }

    /// One list- or table-valued key (K.T15): `set` puts `items` into a
    /// layer, `get` reads the folded items.
    struct Coll {
        name: &'static str,
        set: fn(&mut Layer, &[&str]),
        get: fn(&Effective) -> Vec<String>,
    }

    fn pl<'a>(l: &'a mut Layer, id: &str) -> &'a mut PluginLayer {
        l.plugins.entry(id.into()).or_default()
    }

    fn hosts_row(name: &'static str) -> Coll {
        Coll {
            name,
            set: |l, items| {
                let oci = || HostBinding::Oci {
                    ca_file: "/ca.pem".into(),
                };
                l.hosts = Some(items.iter().map(|h| (h.to_string(), oci())).collect());
            },
            get: |e| e.hosts.keys().cloned().collect(),
        }
    }

    fn colls() -> Vec<Coll> {
        let mut rows: Vec<Coll> = [
            keys::name::HOSTS_KIND,
            keys::name::HOSTS_TOKEN_ENV,
            keys::name::HOSTS_USERNAME_ENV,
            keys::name::HOSTS_PASSWORD_ENV,
            keys::name::HOSTS_CA_FILE,
            keys::name::HOSTS_REGISTRY,
            keys::name::HOSTS_REMOTE_READS,
            keys::name::HOSTS_REMOTE_READ_PATHS,
        ]
        .into_iter()
        .map(hosts_row)
        .collect();
        rows.extend([
            Coll {
                name: keys::name::MOVED_TAGS_RULES,
                set: |l, items| {
                    let rule = |p: &&str| RuleSpec {
                        pattern: p.to_string(),
                        action: MoveAction::Warn,
                    };
                    l.moved_rules = Some(items.iter().map(rule).collect());
                },
                get: |e| e.moved.rules.iter().map(|r| r.pattern.clone()).collect(),
            },
            Coll {
                name: keys::name::PIN_OWN,
                set: |l, items| {
                    let entry = |e: &&str| RegistryPrefix::parse_entry(e).unwrap();
                    l.own = Some(items.iter().map(entry).collect());
                },
                get: |e| e.own.iter().map(ToString::to_string).collect(),
            },
            Coll {
                name: keys::name::TRUSTED_GROUPS,
                set: |l, items| {
                    l.trusted_groups = Some(items.iter().map(ToString::to_string).collect());
                },
                get: |e| e.trusted_groups.clone(),
            },
            Coll {
                name: keys::name::TRUSTED_REGISTRIES,
                set: |l, items| {
                    let entry = |e: &&str| RegistryPrefix::parse_entry(e).unwrap();
                    l.trusted_registries = items.iter().map(entry).collect();
                    l.trusted_registries_set = true;
                },
                get: |e| {
                    let entries = e.trusted_registries.iter();
                    entries.map(ToString::to_string).collect()
                },
            },
            Coll {
                name: keys::name::PIN_RULES,
                set: |l, items| {
                    let rule = |(i, p): (usize, &&str)| PinRuleSpec {
                        what: What::parse(p),
                        where_: None,
                        whose: None,
                        set: Settings {
                            style: Some(Style::Off),
                            ..Settings::NONE
                        },
                        index: i as u16,
                        label: None,
                    };
                    l.rules = Some(items.iter().enumerate().map(rule).collect());
                },
                get: |e| {
                    e.rules
                        .iter()
                        .filter(|r| r.selectors() > 0)
                        .flat_map(|r| r.what.as_ref())
                        .map(|w| w.to_string())
                        .collect()
                },
            },
            Coll {
                name: keys::name::PLUGINS_FILES,
                set: |l, items| plugin(l).files = Some(strings(items)),
                get: |e| e.plugins["x"].files.clone().unwrap_or_default(),
            },
            Coll {
                name: keys::name::PLUGINS_IGNORE,
                set: |l, items| {
                    let p = plugin(l);
                    p.ignore = strings(items);
                    p.ignore_set = true;
                },
                get: |e| e.plugins["x"].ignore.clone(),
            },
            Coll {
                name: keys::name::GITLAB_CI_GITLAB_HOSTS,
                set: |l, items| pl(l, "gitlab-ci").gitlab_hosts = Some(strings(items)),
                get: |e| {
                    e.plugins["gitlab-ci"]
                        .gitlab_hosts
                        .clone()
                        .unwrap_or_default()
                },
            },
            Coll {
                name: keys::name::GITLAB_CI_IMAGE_PATHS,
                set: |l, items| {
                    let p = pl(l, "gitlab-ci");
                    p.image_paths = strings(items);
                    p.image_paths_set = true;
                    p.image_paths_parsed = ImagePaths::parse_all(items.iter().copied()).unwrap();
                },
                get: |e| e.plugins["gitlab-ci"].image_paths.clone(),
            },
            Coll {
                name: keys::name::HELM_ALIASES,
                set: |l, items| {
                    let url =
                        |a: &&str| (a.to_string(), toml::Value::String(format!("https://{a}")));
                    let aliases = toml::Value::Table(items.iter().map(url).collect());
                    pl(l, "helm").options =
                        Some([("aliases".to_string(), aliases)].into_iter().collect());
                },
                get: |e| {
                    let options = e.plugins["helm"].options.as_ref();
                    let aliases = options.and_then(|o| o.get("aliases")?.as_table().cloned());
                    aliases.map_or_else(Vec::new, |t| t.keys().cloned().collect())
                },
            },
            // Replace per project key (V §9): the items are one project's
            // value; `sources_merge_per_key_nearest` covers several keys.
            Coll {
                name: keys::name::GITLAB_CI_SOURCES,
                set: |l, items| {
                    let v = value::SourceValue::Local(items.join(" "));
                    l.origin = Origin::Global;
                    l.sources = [("g/p".to_string(), ("g/p".to_string(), v))].into();
                },
                get: |e| match e.sources.trusted.get("g/p") {
                    Some((_, value::SourceValue::Local(p), _)) => {
                        p.split(' ').map(String::from).collect()
                    }
                    _ => Vec::new(),
                },
            },
        ]);
        rows
    }

    /// The rows of every key with merge rule `m` (each key has one; the
    /// set is not empty).
    fn rows_for(m: keys::Merge) -> Vec<Coll> {
        let names: Vec<&str> = keys_with(m).iter().map(|k| k.name).collect();
        assert!(!names.is_empty(), "no {m:?} key");
        let mut rows = colls();
        for n in &names {
            assert!(rows.iter().any(|c| c.name == *n), "{n}: no fold row");
        }
        rows.retain(|c| names.contains(&c.name));
        rows
    }

    /// Fold `upper` (not set when empty) over `lower` and read `c` back.
    fn fold2(c: &Coll, lower: &[&str], upper: &[&str]) -> Vec<String> {
        let (mut l0, mut l1) = (Layer::default(), Layer::default());
        (c.set)(&mut l0, lower);
        if !upper.is_empty() {
            (c.set)(&mut l1, upper);
        }
        (c.get)(&Effective::fold(&[l0, l1]))
    }

    /// K.T15: ∀ `Merge::Replace` key, the highest layer's list or table
    /// replaces the lower ones whole.
    #[test]
    fn merge_replace_whole() {
        for c in rows_for(keys::Merge::Replace) {
            assert_eq!(fold2(&c, &["a", "b"], &["c"]), ["c"], "{}", c.name);
            assert_eq!(fold2(&c, &["a", "b"], &[]), ["a", "b"], "{}", c.name);
        }
    }

    /// K.T15: ∀ `Merge::Concat` key, and ∀ `Merge::Nearest` key between
    /// layers that are no file (env and CLI add, D515; `fold2`'s layers have
    /// origin `Default`), the layers' lists concatenate in layer order,
    /// duplicates kept.
    #[test]
    fn merge_concat() {
        let nearest = rows_for(keys::Merge::Nearest);
        for c in rows_for(keys::Merge::Concat).into_iter().chain(nearest) {
            let got = fold2(&c, &["a", "b"], &["b", "c"]);
            assert_eq!(got, ["a", "b", "b", "c"], "{}", c.name);
        }
    }

    /// K.T15: ∀ `Merge::NearestDedup` key between layers that are no file
    /// (env and CLI add, D515), the lists concatenate in layer order, a
    /// repeated entry kept at its first place.
    #[test]
    fn merge_concat_dedup() {
        for c in rows_for(keys::Merge::NearestDedup) {
            let got = fold2(&c, &["a", "b"], &["b", "c"]);
            assert_eq!(got, ["a", "b", "c"], "{}", c.name);
        }
    }

    /// `layers` (lowest first) as `(origin, items)`, `None` = not set
    /// there, folded.
    fn fold_origins(c: &Coll, layers: &[(Origin, Option<&[&str]>)]) -> Effective {
        let layer = |(origin, items): &(Origin, Option<&[&str]>)| {
            let mut l = Layer {
                origin: *origin,
                ..Layer::default()
            };
            if let Some(items) = items {
                (c.set)(&mut l, items);
            }
            l
        };
        Effective::fold(&layers.iter().map(layer).collect::<Vec<_>>())
    }

    /// MG.T7 (P §6.2, D515, D516): ∀ `Merge::Nearest*` key, the nearest file
    /// layer that sets the list replaces it (`[]` clears, unset keeps the
    /// lower list); env and CLI add (de-duplicated for `NearestDedup`).
    #[test]
    fn nearest_list_replaces_unit() {
        let dedup = rows_for(keys::Merge::NearestDedup);
        let n_dedup = dedup.len();
        let mut rows = rows_for(keys::Merge::Nearest);
        rows.extend(dedup);
        let files = [Origin::Global, Origin::Group, Origin::Repo];
        let (a, b): (&[&str], &[&str]) = (&["a", "b"], &["c"]);
        for (i, c) in rows.iter().enumerate() {
            let is_dedup = i >= rows.len() - n_dedup;
            let get = |layers: &[(Origin, Option<&[&str]>)]| (c.get)(&fold_origins(c, layers));
            for lo in files {
                for hi in files {
                    let n = format!("{} {lo} < {hi}", c.name);
                    assert_eq!(get(&[(lo, Some(a)), (hi, Some(b))]), ["c"], "{n}");
                    assert!(get(&[(lo, Some(a)), (hi, Some(&[]))]).is_empty(), "{n} []");
                    assert_eq!(get(&[(lo, Some(a)), (hi, None)]), ["a", "b"], "{n} unset");
                }
                for adds in [Origin::Env, Origin::Cli] {
                    let n = format!("{} {lo} < {adds}", c.name);
                    let got = get(&[(lo, Some(a)), (adds, Some(&["b", "c"]))]);
                    let want: &[&str] = if is_dedup {
                        &["a", "b", "c"]
                    } else {
                        &["a", "b", "b", "c"]
                    };
                    assert_eq!(got, want, "{n}");
                    let three = [(lo, Some(a)), (Origin::Repo, Some(b)), (adds, Some(b))];
                    let want: &[&str] = if is_dedup { &["c"] } else { &["c", "c"] };
                    assert_eq!(get(&three), want, "{n} over a nearer file");
                }
            }
        }
        // The parsed `image-paths` follow the text (P §17 item 33).
        let c = rows
            .iter()
            .find(|c| c.name == keys::name::GITLAB_CI_IMAGE_PATHS);
        let e = fold_origins(
            c.unwrap(),
            &[(Origin::Global, Some(a)), (Origin::Repo, Some(b))],
        );
        let p = &e.plugins["gitlab-ci"];
        assert_eq!(p.image_paths_parsed, ImagePaths::parse_all(["c"]).unwrap());
    }

    /// MG.T7 (D515, review L6): a `Nearest*` list's origins are the env and
    /// CLI layers that add to it down to the nearest file layer that sets it
    /// (`[]` included); the file layers below it do not count.
    #[test]
    fn nearest_list_origins() {
        let layer = |origin, items: &[&str], set| Layer {
            origin,
            trusted_registries: items
                .iter()
                .map(|e| RegistryPrefix::parse_entry(e).unwrap())
                .collect(),
            trusted_registries_set: set,
            ..Layer::default()
        };
        let origins = |ls: Vec<Layer>| {
            let ls: Vec<(Origin, Layer)> = ls.into_iter().map(|l| (l.origin, l)).collect();
            origins_of(&ls, |x| {
                x.trusted_registries_set || !x.trusted_registries.is_empty()
            })
        };
        let (g, gr, r) = (Origin::Global, Origin::Group, Origin::Repo);
        let global = || layer(g, &["a"], true);
        assert_eq!(origins(vec![global(), layer(gr, &["b"], true)]), [gr]);
        let env = layer(Origin::Env, &["c"], false);
        let got = origins(vec![global(), layer(gr, &["b"], true), env]);
        assert_eq!(got, [Origin::Env, gr]);
        assert_eq!(origins(vec![global(), layer(r, &[], true)]), [r]);
        assert_eq!(origins(vec![global(), layer(r, &[], false)]), [g]);
        // Layers that are no file add, whatever their place.
        let d = layer(Origin::Default, &["d"], false);
        assert_eq!(origins(vec![global(), d]), [Origin::Default, g]);
    }

    /// `[limits]` values are integers from 1 to the key's maximum (pages
    /// 100000, MiB 4096); the message names the key as given.
    #[test]
    fn limit_bounds() {
        let range = |max: u32| format!("--x: expected an integer from 1 to {max}");
        assert_eq!(limit_opt("--x", None, 5), Ok(None));
        assert_eq!(limit_opt("--x", Some(1), 5), Ok(Some(1)));
        assert_eq!(limit_opt("--x", Some(5), 5), Ok(Some(5)));
        assert_eq!(limit_opt("--x", Some(0), 5), Err(range(5)));
        assert_eq!(limit_opt("--x", Some(6), 5), Err(range(5)));
        assert_eq!(
            limit_opt("--x", Some(u64::MAX), 100_000),
            Err(range(100_000))
        );
        assert_eq!(MAX_TAG_LIST_PAGES, 100_000);
        assert_eq!(MAX_LIMIT_MIB, 4096);
    }

    fn env_of(vars: &[(&str, &str)]) -> BTreeMap<String, String> {
        vars.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn global_path_xdg_over_home() {
        let env = env_of(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/u")]);
        assert_eq!(
            global_path(&env),
            Some(PathBuf::from("/xdg/pin-toolkit/config.toml"))
        );
    }

    #[test]
    fn global_path_home_fallback() {
        let home = ("HOME", "/home/u");
        let want = Some(PathBuf::from("/home/u/.config/pin-toolkit/config.toml"));
        assert_eq!(global_path(&env_of(&[home])), want, "XDG unset");
        assert_eq!(
            global_path(&env_of(&[("XDG_CONFIG_HOME", ""), home])),
            want,
            "empty XDG ignored"
        );
        assert_eq!(
            global_path(&env_of(&[("XDG_CONFIG_HOME", "rel/xdg"), home])),
            want,
            "relative XDG ignored"
        );
    }

    #[test]
    fn global_path_none_without_a_config_dir() {
        assert_eq!(global_path(&env_of(&[])), None, "neither set");
        assert_eq!(
            global_path(&env_of(&[("XDG_CONFIG_HOME", "rel"), ("HOME", "")])),
            None,
            "relative XDG and empty HOME"
        );
    }

    /// Review M4c L3 (security): a relative HOME counts as unset, like a
    /// relative XDG_CONFIG_HOME, so the trusted global file is never
    /// read from the scanned repository (the cwd).
    #[test]
    fn global_path_relative_home_is_unset() {
        for home in ["rel", "./h", "../h", "."] {
            assert_eq!(global_path(&env_of(&[("HOME", home)])), None, "{home}");
            assert_eq!(
                global_path(&env_of(&[("XDG_CONFIG_HOME", "rel"), ("HOME", home)])),
                None,
                "relative XDG and HOME {home}"
            );
        }
        assert_eq!(
            global_path(&env_of(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "rel")])),
            Some(PathBuf::from("/xdg/pin-toolkit/config.toml")),
            "an absolute XDG still applies"
        );
    }

    /// The folder each trusted local `sources` path of `eff` names, with
    /// no `$HOME` (V1e2a.T10).
    fn local_dirs(eff: &Effective) -> BTreeMap<&str, PathBuf> {
        let s = &eff.sources;
        (s.trusted.iter())
            .map(|(key, (_, v, _))| match v {
                value::SourceValue::Local(w) => {
                    let base = s.bases.get(key).unwrap_or_else(|| panic!("no base: {key}"));
                    (key.as_str(), value::local_dir(w, base, None))
                }
                value::SourceValue::Url { .. } => panic!("a URL: {key}"),
            })
            .collect()
    }

    /// A config file with the one `sources` entry `teama/ci-lib` = `to`.
    fn lib_at(to: &str) -> String {
        format!("version = 1\n[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{to}\"\n")
    }

    /// V1e2a.T10 (D649): a relative `sources` path of the global file is
    /// relative to that file's folder, not to the cwd, however the file was
    /// named.
    #[test]
    fn sources_base_global_file_dir() {
        let root = scratch("sources-base-global");
        write(&root, "xdg/pin-toolkit/config.toml", &lib_at("../ci-lib"));
        write(&root, "cfg/g.toml", &lib_at("../ci-lib"));
        write(&root, "cfg/sub/h.toml", &lib_at("./ci-lib"));
        let named = root.join("cfg/sub/h.toml").display().to_string();
        type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], &'a str);
        let cases: [Case; 4] = [
            (&[], &[], "xdg/ci-lib"),
            (&["--global-config", "cfg/g.toml"], &[], "ci-lib"),
            (&["--global-config", "xdg/../cfg/g.toml"], &[], "ci-lib"),
            (
                &[],
                &[("PIN_TOOLKIT_GLOBAL_CONFIG", &named)],
                "cfg/sub/ci-lib",
            ),
        ];
        for (argv, vars, want) in cases {
            let eff = sources(&root, argv, vars).unwrap().eff;
            let want = [("teama/ci-lib", root.join(want))].into();
            assert_eq!(local_dirs(&eff), want, "{argv:?} {vars:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// V1e2a.T10 (D649): an entry's base is the folder of the file whose
    /// entry won: the nearest group's, an outer group's, the global file's.
    #[test]
    fn sources_base_nearest_group_wins() {
        let s = scratch("sources-base-group");
        let home = s.join("home");
        std::fs::create_dir_all(home.join("G/x/app/.git")).unwrap();
        let (home, xdg) = (home.canonicalize().unwrap(), s.join("xdg"));
        let global = format!(
            "version = 1\ntrusted-groups = [\"~/G\", \"~/G/x\"]\n{}\"a/b\" = \"b\"\n\"c/d\" = \"d\"\n",
            lib_at("lib").trim_start_matches("version = 1\n")
        );
        write(&xdg, "pin-toolkit/config.toml", &global);
        let outer = format!("{}\"A/b\" = \"b\"\n", lib_at("lib"));
        write(&home, "G/.pin-toolkit.toml", &outer);
        write(&home, "G/x/.pin-toolkit.toml", &lib_at("lib"));
        let (mut p, cli) = process_in(&home, &[], &[]);
        p.env = env_of(&[
            ("HOME", home.to_str().unwrap()),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ]);
        let run = load_run(&p, &cli).unwrap();
        let loaded = load_project(&p, &run, &home.join("G/x/app"), &cli).unwrap();
        let want = [
            ("teama/ci-lib", home.join("G/x/lib")),
            ("a/b", home.join("G/b")),
            ("c/d", xdg.join("pin-toolkit/d")),
        ];
        assert_eq!(local_dirs(&loaded.eff), want.into());
        let _ = std::fs::remove_dir_all(&s);
    }

    /// V1e2a.T10 (D649 rev. 2, D255): a linked global file (Home Manager)
    /// and one in a linked folder keep the folder they were opened in: the
    /// path resolves beside the link, never in the store it points into.
    #[cfg(unix)]
    #[test]
    fn sources_base_symlinked_global_file() {
        use std::os::unix::fs::symlink;
        let root = scratch("sources-base-link");
        write(&root, "store/hm/config.toml", &lib_at("../ci-lib"));
        for (folder_linked, dir) in [(false, "file"), (true, "folder")] {
            let xdg = root.join(dir);
            let folder = xdg.join("pin-toolkit");
            if folder_linked {
                std::fs::create_dir_all(&xdg).unwrap();
                symlink(root.join("store/hm"), &folder).unwrap();
            } else {
                std::fs::create_dir_all(&folder).unwrap();
                symlink(
                    root.join("store/hm/config.toml"),
                    folder.join("config.toml"),
                )
                .unwrap();
            }
            let (mut p, cli) = process_in(&root, &[], &[]);
            p.env = env_of(&[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
            let eff = load_sources(&p, &root, &cli).unwrap().eff;
            let want = [("teama/ci-lib", xdg.join("ci-lib"))].into();
            assert_eq!(local_dirs(&eff), want, "{dir}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// D178: a file this process wrote is the current user's (seen
    /// through its open handle, D182).
    #[cfg(unix)]
    #[test]
    fn own_file_is_owned() {
        let root = scratch("config-owned");
        write(&root, REPO_FILE, "version = 1\n");
        let file = std::fs::File::open(root.join(REPO_FILE)).unwrap();
        assert_eq!(owner_of(&file), Owner::CurrentUser);
    }

    /// D182 (T11 review M1, like git's `safe.directory`): the effective
    /// user and root are trusted owners, anyone else is not.
    #[test]
    fn root_and_current_user_are_trusted() {
        let rows = [
            (1000, 1000, Owner::CurrentUser, true),
            (0, 1000, Owner::Root, true),
            (4242, 1000, Owner::Other, false),
            (0, 0, Owner::CurrentUser, true),
        ];
        for (uid, euid, owner, trusted) in rows {
            assert_eq!(Owner::of_uid(uid, euid), owner, "{uid} {euid}");
            assert_eq!(owner.trusted(), trusted, "{owner:?}");
        }
    }

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/` with a `.git/`.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// `load_sources` for `argv` in `root` (also the cwd) with `vars`; the
    /// global file is read from `<root>/xdg`.
    fn sources(root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Result<Loaded, Fatal> {
        let xdg = root.join("xdg").display().to_string();
        let mut env = env_of(vars);
        env.insert("XDG_CONFIG_HOME".into(), xdg);
        let mut args = vec![OsString::from("pin-toolkit")];
        args.extend(argv.iter().map(OsString::from));
        let (cli, _) = cli::parse(&args).unwrap();
        let p = Process {
            args,
            env,
            cwd: root.to_path_buf(),
            git_ceiling: None,
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        load_sources(&p, root, &cli)
    }

    /// The `Process` and `Cli` of `argv` in `cwd` with `vars`; the global
    /// file is read from `<cwd>/xdg`.
    fn process_in(cwd: &Path, argv: &[&str], vars: &[(&str, &str)]) -> (Process, Cli) {
        let mut env = env_of(vars);
        env.insert(
            "XDG_CONFIG_HOME".into(),
            cwd.join("xdg").display().to_string(),
        );
        let mut args = vec![OsString::from("pin-toolkit")];
        args.extend(argv.iter().map(OsString::from));
        let (cli, _) = cli::parse(&args).unwrap();
        let p = Process {
            args,
            env,
            cwd: cwd.to_path_buf(),
            git_ceiling: None,
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        (p, cli)
    }

    /// `load_project` of `root` from `cwd` (M-P.T5).
    fn project_in(cwd: &Path, root: &Path, argv: &[&str]) -> Result<Loaded, ErrorEntry> {
        let (p, cli) = process_in(cwd, argv, &[]);
        let run = load_run(&p, &cli).unwrap();
        load_project(&p, &run, root, &cli)
    }

    /// P §5.8, PD5: a project's own file error is an entry, named relative
    /// to the cwd, the message without the file prefix.
    #[test]
    fn project_error_is_an_entry() {
        let root = scratch("cfg-project-entry");
        write(&root, REPO_FILE, "version = 1\njson = true\n");
        assert_eq!(
            project_in(&root, &root, &[]),
            Err(ErrorEntry {
                file: ".pin-toolkit.toml".into(),
                line: None,
                message: "`json` is a global-only key; it is not allowed in a repository config"
                    .into(),
            })
        );
    }

    #[test]
    fn project_error_from_another_root() {
        let g = scratch("cfg-project-other");
        std::fs::create_dir_all(g.join("a/.git")).unwrap();
        write(&g, "b/.pin-toolkit.toml", "version = 2\n");
        let err = project_in(&g.join("a"), &g.join("b"), &[]).unwrap_err();
        assert_eq!(err.file, "../b/.pin-toolkit.toml");
        assert_eq!(err.message, "unsupported version (expected 1)");
        assert_eq!(err.line, None);
    }

    /// D163: the `--config` file is a run-level source: its error is fatal.
    #[test]
    fn named_file_error_stays_fatal() {
        let root = scratch("cfg-named-fatal");
        write(&root, "bad.toml", "version = 2\n");
        let (p, cli) = process_in(&root, &["--config", "bad.toml"], &[]);
        assert_eq!(
            load_run(&p, &cli).err(),
            Some(Fatal("bad.toml: unsupported version (expected 1)".into()))
        );
    }

    #[test]
    fn run_eff_has_no_repo_layer() {
        let root = scratch("cfg-run-eff");
        write(&root, REPO_FILE, "version = 1\n[walk]\ngitignore = false\n");
        let (p, cli) = process_in(&root, &[], &[]);
        let run = load_run(&p, &cli).unwrap();
        assert!(run.eff().gitignore);
        let loaded = load_project(&p, &run, &root, &cli).unwrap();
        assert!(!loaded.eff.gitignore);
        assert_eq!(loaded.repo_file.as_deref(), Some(".pin-toolkit.toml"));
    }

    /// `repo_bypassed` for `argv` in `root` (also the cwd) with `vars`.
    fn bypassed(root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Option<String> {
        let mut args = vec![OsString::from("pin-toolkit")];
        args.extend(argv.iter().map(OsString::from));
        let (cli, _) = cli::parse(&args).unwrap();
        let p = Process {
            args,
            env: env_of(vars),
            cwd: root.to_path_buf(),
            git_ceiling: None,
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        let loaded = load_sources(&p, root, &cli).unwrap();
        repo_bypassed(&p, root, &cli, &loaded.layers)
    }

    /// Final review L1 (D131): the warning names the source and the
    /// committed file, and every guard key the replacement is weaker for;
    /// a committed file that does not parse adds no keys and is not fatal.
    #[test]
    fn repo_bypassed_names_source_file_and_weaker_keys() {
        let root = scratch("repo-bypassed");
        write(
            &root,
            REPO_FILE,
            "version = 1\n[pin]\nmin-age-days = 7\nrelease-age-unknown = \"block\"\n",
        );
        write(&root, "weak.toml", "version = 1\n");
        write(
            &root,
            "same.toml",
            "version = 1\n[pin]\nmin-age-days = 9\nrelease-age-unknown = \"block\"\n",
        );
        let env = [("PIN_TOOLKIT_CONFIG", "weak.toml")];
        assert_eq!(
            bypassed(&root, &[], &env).as_deref(),
            Some(
                "PIN_TOOLKIT_CONFIG bypasses .pin-toolkit.toml and weakens pin.min-age-days, \
                 pin.release-age-unknown"
            )
        );
        assert_eq!(
            bypassed(&root, &["--config", "same.toml"], &env).as_deref(),
            Some("--config bypasses .pin-toolkit.toml")
        );
        assert_eq!(bypassed(&root, &[], &[]), None);
        write(&root, REPO_FILE, "version = 1\n[pin\n");
        assert_eq!(
            bypassed(&root, &["--no-config"], &[]).as_deref(),
            Some("--no-config bypasses .pin-toolkit.toml")
        );
    }

    fn origins(l: &Loaded) -> Vec<Origin> {
        l.layers.iter().map(|(o, _)| *o).collect()
    }

    #[test]
    fn load_sources_origin_displays_lowercase() {
        let shown: Vec<String> = [
            Origin::Default,
            Origin::Global,
            Origin::Repo,
            Origin::Env,
            Origin::Cli,
        ]
        .iter()
        .map(Origin::to_string)
        .collect();
        assert_eq!(shown, ["default", "global", "repo", "env", "cli"]);
    }

    #[test]
    fn load_sources_without_files_has_env_and_cli_layers() {
        let root = scratch("sources-none");
        let l = sources(&root, &[], &[]).unwrap();
        assert_eq!((l.global_file.clone(), l.repo_file.clone()), (None, None));
        assert_eq!(origins(&l), [Origin::Env, Origin::Cli]);
        assert_eq!(
            l.eff,
            Effective::fold(&[Layer::default(), Layer::default()])
        );
    }

    #[test]
    fn load_sources_names_files_and_orders_layers() {
        let root = scratch("sources-all");
        write(
            &root,
            "xdg/pin-toolkit/config.toml",
            "version = 1\njson = true\n",
        );
        write(&root, REPO_FILE, "version = 1\n[pin]\nupdate = true\n");
        let vars = [("PIN_TOOLKIT_CONCURRENCY", "3")];
        let l = sources(&root, &["--min-age-days", "7"], &vars).unwrap();
        assert_eq!(
            l.global_file.as_deref(),
            Some("xdg/pin-toolkit/config.toml")
        );
        assert_eq!(l.repo_file.as_deref(), Some(".pin-toolkit.toml"));
        assert_eq!(
            origins(&l),
            [Origin::Global, Origin::Repo, Origin::Env, Origin::Cli]
        );
        let set = |o: Origin| {
            let (_, layer) = l.layers.iter().find(|(x, _)| *x == o).unwrap();
            (
                layer.json,
                layer.update,
                layer.concurrency,
                layer.min_age_days,
            )
        };
        assert_eq!(set(Origin::Global), (Some(true), None, None, None));
        assert_eq!(set(Origin::Repo), (None, Some(true), None, None));
        assert_eq!(set(Origin::Env), (None, None, Some(3), None));
        assert_eq!(set(Origin::Cli), (None, None, None, Some(7)));
        assert!(l.eff.json && l.eff.update.enabled);
        assert_eq!((l.eff.concurrency, l.eff.update.min_age_days), (3, 7));
    }

    /// `load` is `load_sources(..).eff`.
    #[test]
    fn load_sources_agrees_with_load() {
        let root = scratch("sources-load");
        write(
            &root,
            "xdg/pin-toolkit/config.toml",
            "version = 1\nconcurrency = 2\n",
        );
        write(&root, REPO_FILE, "version = 1\n[pin]\nmin-age-days = 4\n");
        let xdg = root.join("xdg").display().to_string();
        let args = vec![OsString::from("pin-toolkit"), OsString::from("--json")];
        let (cli, _) = cli::parse(&args).unwrap();
        let p = Process {
            args,
            env: env_of(&[("XDG_CONFIG_HOME", xdg.as_str())]),
            cwd: root.clone(),
            git_ceiling: None,
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        let loaded = load_sources(&p, &root, &cli).unwrap();
        assert_eq!(load(&p, &root, &cli), Ok(loaded.eff));
    }

    #[test]
    fn load_sources_no_config_and_explicit_repo_file() {
        let root = scratch("sources-flags");
        write(
            &root,
            "xdg/pin-toolkit/config.toml",
            "version = 1\njson = true\n",
        );
        write(&root, REPO_FILE, "version = 1\n");
        write(&root, "other.toml", "version = 1\n");

        let l = sources(&root, &["--no-config"], &[]).unwrap();
        assert_eq!((l.global_file.clone(), l.repo_file.clone()), (None, None));
        assert_eq!(origins(&l), [Origin::Env, Origin::Cli]);
        assert!(!l.eff.json, "the global file is skipped");

        // `--config` and PIN_TOOLKIT_CONFIG replace only the repo file, shown as given.
        let l = sources(&root, &["--config", "other.toml"], &[]).unwrap();
        assert_eq!(l.repo_file.as_deref(), Some("other.toml"));
        assert_eq!(
            l.global_file.as_deref(),
            Some("xdg/pin-toolkit/config.toml")
        );
        let l = sources(&root, &[], &[("PIN_TOOLKIT_CONFIG", "other.toml")]).unwrap();
        assert_eq!(l.repo_file.as_deref(), Some("other.toml"));
    }

    #[test]
    fn load_sources_bad_file_is_fatal() {
        let root = scratch("sources-bad");
        write(&root, "xdg/pin-toolkit/config.toml", "version = 2\n");
        assert_eq!(
            sources(&root, &[], &[]),
            Err(Fatal(
                "xdg/pin-toolkit/config.toml: unsupported version (expected 1)".into()
            ))
        );
    }

    /// A layer with `json` set by `Layer`s in `pattern` (bit k = layer k).
    fn json_layers(pattern: u8) -> Vec<(Origin, Layer)> {
        [Origin::Global, Origin::Repo, Origin::Env, Origin::Cli]
            .into_iter()
            .enumerate()
            .map(|(k, o)| {
                let json = (pattern & (1 << k) != 0).then_some(true);
                (
                    o,
                    Layer {
                        json,
                        ..Layer::default()
                    },
                )
            })
            .collect()
    }

    /// The origin of a scalar is the highest layer that sets it, else
    /// `default`; checked over every presence pattern of the 4 layers.
    #[test]
    fn origin_of_is_the_highest_setting_layer() {
        let all = [Origin::Global, Origin::Repo, Origin::Env, Origin::Cli];
        for pattern in 0u8..16 {
            let layers = json_layers(pattern);
            let highest = (0..4).rev().find(|k| pattern & (1 << k) != 0);
            assert_eq!(
                origin_of(&layers, |l| l.json.is_some()),
                highest.map_or(Origin::Default, |k| all[k]),
                "layers {pattern:04b}"
            );
        }
    }

    /// The origins of a concatenating value: every setting layer, highest
    /// first; none = empty.
    #[test]
    fn origins_of_lists_setting_layers_highest_first() {
        let all = [Origin::Global, Origin::Repo, Origin::Env, Origin::Cli];
        for pattern in 0u8..16 {
            let want: Vec<Origin> = (0..4)
                .rev()
                .filter(|k| pattern & (1 << k) != 0)
                .map(|k| all[k])
                .collect();
            assert_eq!(
                origins_of(&json_layers(pattern), |l| l.json.is_some()),
                want,
                "layers {pattern:04b}"
            );
        }
        let ignoring = |layers: &[(Origin, Layer)]| {
            origins_of(layers, |l| {
                l.plugins.get("x").is_some_and(|p| !p.ignore.is_empty())
            })
        };
        let mut global = Layer::default();
        plugin(&mut global).ignore = strings(&["a"]);
        let mut repo = Layer::default();
        plugin(&mut repo).ignore = strings(&["b"]);
        let layers = [
            (Origin::Global, global),
            (Origin::Repo, repo),
            (Origin::Env, Layer::default()),
        ];
        assert_eq!(ignoring(&layers), [Origin::Repo, Origin::Global]);
        assert_eq!(ignoring(&layers[2..]), [], "no layer sets it");
    }

    /// The primary host's env fallback: `GITLAB_URI` or `CI_SERVER_HOST`,
    /// non-empty, in the env map.
    #[test]
    fn origin_env_primary_follows_the_host_env_vars() {
        let root = scratch("origin-env-primary");
        let primary = |vars: &[(&str, &str)]| sources(&root, &[], vars).unwrap().env_primary;
        assert!(!primary(&[]));
        assert!(
            !primary(&[("GITLAB_URI", ""), ("CI_SERVER_HOST", "")]),
            "empty is unset"
        );
        assert!(!primary(&[
            ("GITLAB_TOKEN", "x"),
            ("PIN_TOOLKIT_GITLAB_HOST", "h.example")
        ]));
        assert!(primary(&[("GITLAB_URI", "https://h.example/")]));
        assert!(primary(&[("CI_SERVER_HOST", "h.example")]));
    }

    /// Decision 20 (security review L2): serde's message names an unknown
    /// key; a line break in it would forge a stderr line, so control
    /// characters are escaped.
    #[test]
    fn toml_error_escapes_control_characters() {
        #[derive(Debug, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Empty {}
        let text = "\"a\\nb\\u001b\" = 1\n";
        let e = toml::from_str::<Empty>(text).unwrap_err();
        assert_eq!(
            toml_error(&e, text),
            "unknown field `a\\u{a}b\\u{1b}`, there are no fields at line 1, column 1"
        );
    }

    /// Decision 20 (security review L2): the first key or string with a
    /// control character, named by its (escaped) key path, never by value.
    #[test]
    fn control_free_names_the_key() {
        let check = |text: &str| control_free(&toml::from_str(text).unwrap());
        assert_eq!(check("a = \"x\"\nb = [\"y\"]\n[t]\nk = 1\n"), Ok(()));
        let rows = [
            ("a = \"x\\ny\"\n", "a"),
            ("[t]\nb = [\"ok\", \"x\\u001b\"]\n", "t.b[1]"),
            ("r = [{ m = \"\\r\" }]\n", "r[0].m"),
            ("[h.\"a.b\"]\nc = \"\\n\"\n", "h.\"a.b\".c"),
            ("[t]\n\"x\\ny\" = 1\n", "t.\"x\\u{a}y\""),
        ];
        for (text, path) in rows {
            let want = format!("{path}: control characters are not allowed");
            assert_eq!(check(text), Err(want), "{text}");
        }
    }

    /// Decision 21 (a): the security-relevant keys (`guard`: class P and
    /// `pin.release-age-releases`, with an env or CLI layer) are exactly
    /// the keys `guard_weakened` compares, in registry order.
    #[test]
    fn guard_checks_cover_the_guard_keys() {
        use keys::{Class, KEYS, Layers};
        for k in KEYS.iter().filter(|k| k.class == Class::Guard) {
            assert!(k.guard, "{} is class P", k.name);
        }
        let want: Vec<&str> = KEYS
            .iter()
            .filter(|k| k.guard)
            .filter(|k| k.layers.has(Layers::ENV) || k.layers.has(Layers::CLI))
            .map(|k| k.name)
            .collect();
        assert!(want.len() >= 8, "{want:?}");
        assert!(want.contains(&keys::name::PIN_RELEASE_AGE_RELEASES));
        let got: Vec<&str> = GUARD_CHECKS.iter().map(|c| c.name).collect();
        assert_eq!(got, want);
    }

    /// N1 (T30): `guard_weakened` names the last flag of a guard key, so a
    /// `--x`/`--no-x` pair lists `--no-x` last.
    #[test]
    fn guard_pairs_list_the_weakening_flag_last() {
        for c in GUARD_CHECKS {
            let flags = keys::get(c.name).expect("a registry key").flags;
            if let [first, .., last] = flags {
                let weakening = first.replacen("--", "--no-", 1);
                assert_eq!(*last, weakening, "{}: {flags:?}", c.name);
            }
        }
    }

    /// D177 (M-P.T15a): the keys one folded config lets more through than
    /// another, in registry order, `pin.update-major` first; none for equal
    /// or stronger values, and the other way round.
    #[test]
    fn guards_weaker_names_the_weaker_keys() {
        use MoveAction::{Block, Quiet};
        use keys::name;
        let fold = |l: Layer| Effective::fold(&[l]);
        let l = Layer::default;
        let strict = fold(Layer {
            min_age_days: Some(7),
            moved_floating: Some(Block),
            ..l()
        });
        let loose = fold(Layer {
            update_major: Some(true),
            min_age_days: Some(0),
            moved_floating: Some(Quiet),
            ..l()
        });
        let want = [
            name::PIN_UPDATE_MAJOR,
            name::PIN_MIN_AGE_DAYS,
            name::MOVED_TAGS_FLOATING,
        ];
        assert_eq!(guards_weaker(&loose, &strict), want);
        assert_eq!(guards_weaker(&strict, &loose), Vec::<&str>::new());
        assert_eq!(guards_weaker(&strict, &strict), Vec::<&str>::new());
    }

    /// T22 L1 (D210, D349): a nested project's lenient plugin key is as weak
    /// as the global key for that plugin, so it is named; a strict one is not.
    #[test]
    fn nested_plugin_strict_weaker_named() {
        let with = |v: bool| {
            let mut l = Layer::default();
            let p = PluginLayer {
                strict_resolution: Some(v),
                ..PluginLayer::default()
            };
            l.plugins.insert("gitlab-ci".into(), p);
            Effective::fold(&[l])
        };
        let start = Effective::fold(&[Layer::default()]);
        let named = [keys::name::STRICT_RESOLUTION];
        assert_eq!(guards_weaker(&with(false), &start), named);
        assert_eq!(guards_weaker(&start, &with(false)), Vec::<&str>::new());
        assert_eq!(guards_weaker(&with(true), &start), Vec::<&str>::new());
    }

    /// A rule with these selectors (key and label left to the fold).
    #[cfg(feature = "gitlab-ci")]
    fn selected(what: Option<&str>, where_: Option<Where>, whose: Option<Whose>) -> Rule {
        let what = what.map(|w| What::parse(w).unwrap());
        rule_of(
            what,
            where_,
            whose,
            Settings::NONE,
            (RANK_REPO, 0),
            String::new(),
        )
    }

    /// A layer from `origin` with `base` settings and one `rule`.
    #[cfg(feature = "gitlab-ci")]
    fn ruled(origin: Origin, base: Settings, rule: Option<(Rule, Settings)>) -> Layer {
        let spec = |(r, set): (Rule, Settings)| PinRuleSpec {
            what: r.what,
            where_: r.where_,
            whose: r.whose,
            set,
            index: 0,
            label: None,
        };
        Layer {
            origin,
            style: base.style,
            update: base.update,
            update_major: base.update_major,
            min_age_days: base.min_age_days,
            unknown_age: base.release_age_unknown,
            releases: base.release_age_releases,
            undated: base.release_age_undated,
            rules: rule.map(|r| vec![spec(r)]),
            ..Layer::default()
        }
    }

    /// MG.T8 (D517): a group file's rule is a file rule a user edits, named
    /// like the repository's (D210).
    #[test]
    #[cfg(feature = "gitlab-ci")]
    fn weaker_than_start_names_group_rules() {
        use Decider::{Config, Rule as R};
        use keys::name::PIN_MIN_AGE_DAYS as AGE;
        let age = |d| Settings {
            min_age_days: Some(d),
            ..Settings::NONE
        };
        let third = || selected(None, None, Some(Whose::ThirdParty));
        let literal = selected(None, Some(Where::Literal), None);
        let start =
            Effective::fold(&[ruled(Origin::Repo, Settings::NONE, Some((literal, age(7))))]);
        let group = ruled(Origin::Group, Settings::NONE, Some((third(), age(0))));
        let nested = Effective::fold(&[group]);
        let want = vec![(Config, vec![AGE]), (R(0), vec![AGE])];
        assert_eq!(weaker_than_start(&nested, &start), want);
    }

    /// D210 (revised: T38 M1): per cell of the selector grid (compiled
    /// `plugin:kind` × `Where::ALL` × own/third-party) a nested value weaker
    /// than the start project's names the nested source that decided the
    /// cell (its repo rule, else its config) and the key, each once; a
    /// project's rules are never judged against its own base. The grid is
    /// the compiled kinds: gitlab-ci's here.
    #[test]
    #[cfg(feature = "gitlab-ci")]
    fn weaker_than_start_per_cell() {
        use keys::name::{
            MOVED_TAGS_FLOATING, PIN_MIN_AGE_DAYS as AGE, PIN_RELEASE_AGE_UNKNOWN, PIN_STYLE,
            PIN_UPDATE_MAJOR,
        };
        use {Decider::Config, Decider::Rule as R};
        let age = |d| Settings {
            min_age_days: Some(d),
            ..Settings::NONE
        };
        let repo = |base, rule| Effective::fold(&[ruled(Origin::Repo, base, rule)]);
        let none = || repo(Settings::NONE, None);
        let third = || selected(None, None, Some(Whose::ThirdParty));
        let nested = repo(Settings::NONE, Some((third(), age(0))));
        // A start rule narrower than the nested one (review M1 (i)): the
        // nested rule decides the third-party cells, its config the own
        // ones; a start rule the nested project lacks (M1 (ii)).
        let literal = selected(None, Some(Where::Literal), None);
        for narrow in [literal, selected(Some("gitlab-ci"), None, None)] {
            let start = repo(Settings::NONE, Some((narrow, age(7))));
            let want = vec![(Config, vec![AGE]), (R(0), vec![AGE])];
            assert_eq!(weaker_than_start(&nested, &start), want);
            assert_eq!(weaker_than_start(&none(), &start), [(Config, vec![AGE])]);
            assert_eq!(weaker_than_start(&start, &nested), vec![]);
        }
        // Never against its own base; the start's rules never warn.
        let own_base = repo(age(7), Some((third(), age(0))));
        assert_eq!(weaker_than_start(&own_base, &none()), vec![]);
        // `style = "off"` where the start's style is not off.
        let off = Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        };
        let include = selected(Some("gitlab-ci:include"), None, None);
        let nested_off = repo(Settings::NONE, Some((include, off)));
        assert_eq!(
            weaker_than_start(&nested_off, &none()),
            [(R(0), vec![PIN_STYLE])]
        );
        let wide = selected(Some("gitlab-ci"), None, None);
        let start_off = repo(Settings::NONE, Some((wide, off)));
        assert_eq!(weaker_than_start(&nested_off, &start_off), vec![]);
        // The D177 base keys stay `Config`'s, moved-tags included, in
        // registry order after `pin.update-major`.
        let major = Settings {
            update_major: Some(true),
            ..Settings::NONE
        };
        let loose = Layer {
            moved_floating: Some(MoveAction::Quiet),
            ..ruled(Origin::Repo, major, None)
        };
        let strict = Layer {
            moved_floating: Some(MoveAction::Block),
            ..ruled(Origin::Repo, age(7), None)
        };
        let (loose, strict) = (Effective::fold(&[loose]), Effective::fold(&[strict]));
        let want = vec![PIN_UPDATE_MAJOR, AGE, MOVED_TAGS_FLOATING];
        assert_eq!(weaker_than_start(&loose, &strict), [(Config, want)]);
        // `release-age-unknown = "allow"` under a `block` start.
        let block = Settings {
            release_age_unknown: Some(AgePolicy::Block),
            ..Settings::NONE
        };
        let allow = Settings {
            release_age_unknown: Some(AgePolicy::Allow),
            ..Settings::NONE
        };
        let start = repo(block, None);
        let nested = repo(block, Some((third(), allow)));
        let want = [(R(0), vec![PIN_RELEASE_AGE_UNKNOWN])];
        assert_eq!(weaker_than_start(&nested, &start), want);
        assert_eq!(weaker_than_start(&start, &nested), vec![]);
        // Property: a rule setting the start's value for its cells is
        // never named.
        for bits in 0u8..128 {
            let b = |i: u8| bits & (1 << i) != 0;
            let value = Settings {
                style: Some(if b(0) { Style::Off } else { Style::Digest }),
                update: Some(b(1)),
                update_major: Some(b(2)),
                min_age_days: Some(if b(3) { 7 } else { 0 }),
                release_age_unknown: Some(if b(4) {
                    AgePolicy::Block
                } else {
                    AgePolicy::Allow
                }),
                release_age_releases: Some(b(5)),
                release_age_undated: Some(if b(6) {
                    Undated::CommitDate
                } else {
                    Undated::Unknown
                }),
            };
            let own = selected(Some("helm"), None, Some(Whose::Own));
            let start = repo(value, None);
            let got = weaker_than_start(&repo(Settings::NONE, Some((own, value))), &start);
            assert!(got.iter().all(|(d, _)| *d == Config), "{value:?}: {got:?}");
        }
    }

    /// Decision 21 (a): one warning per guard key whose env or CLI value
    /// is weaker than what defaults + global + repo produced, naming the
    /// key and the source that won (env var or flag), never a value; none
    /// when the winning value is equal or stronger, or comes from a file.
    #[test]
    fn guard_weakened_compares_with_the_lower_layers() {
        use MoveAction::{Block, Quiet, Warn};
        use keys::name;
        let w = |src: &str, key: &str| {
            format!("{src} weakens {key} below the defaults and config files")
        };
        let l = Layer::default;
        type Row = (&'static str, Vec<(Origin, Layer)>, Vec<String>);
        let rows: Vec<Row> = vec![
            ("nothing set", vec![], vec![]),
            (
                "env below the default",
                vec![(
                    Origin::Env,
                    Layer {
                        moved_git_exact: Some(Warn),
                        ..l()
                    },
                )],
                vec![w(
                    "PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT",
                    name::MOVED_TAGS_GIT_EXACT,
                )],
            ),
            (
                "env below the repo, not below the default",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            moved_image_exact: Some(Block),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            moved_image_exact: Some(Warn),
                            ..l()
                        },
                    ),
                ],
                vec![w(
                    "PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT",
                    name::MOVED_TAGS_IMAGE_EXACT,
                )],
            ),
            (
                "env above the repo, below the default",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            moved_git_exact: Some(Quiet),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            moved_git_exact: Some(Warn),
                            ..l()
                        },
                    ),
                ],
                vec![],
            ),
            (
                "repo below the default is not named",
                vec![(
                    Origin::Repo,
                    Layer {
                        moved_git_exact: Some(Quiet),
                        ..l()
                    },
                )],
                vec![],
            ),
            (
                "env equal to the default",
                vec![(
                    Origin::Env,
                    Layer {
                        moved_floating: Some(Quiet),
                        ..l()
                    },
                )],
                vec![],
            ),
            (
                "env min-age below the repo",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            min_age_days: Some(7),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            min_age_days: Some(0),
                            ..l()
                        },
                    ),
                ],
                vec![w("PIN_TOOLKIT_MIN_AGE_DAYS", name::PIN_MIN_AGE_DAYS)],
            ),
            (
                "cli wins: the flag is named once",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            min_age_days: Some(7),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            min_age_days: Some(0),
                            ..l()
                        },
                    ),
                    (
                        Origin::Cli,
                        Layer {
                            min_age_days: Some(3),
                            ..l()
                        },
                    ),
                ],
                vec![w("--min-age-days", name::PIN_MIN_AGE_DAYS)],
            ),
            (
                "cli restores the repo value",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            min_age_days: Some(7),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            min_age_days: Some(0),
                            ..l()
                        },
                    ),
                    (
                        Origin::Cli,
                        Layer {
                            min_age_days: Some(7),
                            ..l()
                        },
                    ),
                ],
                vec![],
            ),
            (
                "env allow below repo block",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            unknown_age: Some(AgePolicy::Block),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            unknown_age: Some(AgePolicy::Allow),
                            ..l()
                        },
                    ),
                ],
                vec![w(
                    "PIN_TOOLKIT_RELEASE_AGE_UNKNOWN",
                    name::PIN_RELEASE_AGE_UNKNOWN,
                )],
            ),
            (
                "env commit-date while unknown ages block",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            unknown_age: Some(AgePolicy::Block),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            undated: Some(Undated::CommitDate),
                            ..l()
                        },
                    ),
                ],
                vec![w(
                    "PIN_TOOLKIT_RELEASE_AGE_UNDATED",
                    name::PIN_RELEASE_AGE_UNDATED,
                )],
            ),
            (
                "env commit-date while unknown ages pass",
                vec![(
                    Origin::Env,
                    Layer {
                        undated: Some(Undated::CommitDate),
                        ..l()
                    },
                )],
                vec![],
            ),
            (
                "env block + commit-date over the defaults is stronger overall",
                vec![(
                    Origin::Env,
                    Layer {
                        unknown_age: Some(AgePolicy::Block),
                        undated: Some(Undated::CommitDate),
                        ..l()
                    },
                )],
                vec![],
            ),
            (
                "env unknown while unknown ages pass",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            undated: Some(Undated::CommitDate),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            undated: Some(Undated::Unknown),
                            ..l()
                        },
                    ),
                ],
                vec![w(
                    "PIN_TOOLKIT_RELEASE_AGE_UNDATED",
                    name::PIN_RELEASE_AGE_UNDATED,
                )],
            ),
            (
                "env releases off while the age guard is on (L3)",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            min_age_days: Some(7),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            releases: Some(false),
                            ..l()
                        },
                    ),
                ],
                vec![w(
                    "PIN_TOOLKIT_RELEASE_AGE_RELEASES",
                    name::PIN_RELEASE_AGE_RELEASES,
                )],
            ),
            (
                "env releases off without an age guard",
                vec![(
                    Origin::Env,
                    Layer {
                        releases: Some(false),
                        ..l()
                    },
                )],
                vec![],
            ),
            (
                "env releases off over a repo that already has it off",
                vec![
                    (
                        Origin::Repo,
                        Layer {
                            min_age_days: Some(7),
                            releases: Some(false),
                            ..l()
                        },
                    ),
                    (
                        Origin::Env,
                        Layer {
                            releases: Some(false),
                            ..l()
                        },
                    ),
                ],
                vec![],
            ),
            (
                "accept-moved",
                vec![(
                    Origin::Cli,
                    Layer {
                        accept_moved: Some(true),
                        ..l()
                    },
                )],
                vec![w("--accept-moved", name::MOVED_TAGS_ACCEPT)],
            ),
            (
                "registry order, one per key",
                vec![
                    (
                        Origin::Env,
                        Layer {
                            moved_git_exact: Some(Quiet),
                            min_age_days: Some(0),
                            ..l()
                        },
                    ),
                    (
                        Origin::Cli,
                        Layer {
                            accept_moved: Some(true),
                            min_age_days: Some(0),
                            ..l()
                        },
                    ),
                ],
                vec![
                    w(
                        "PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT",
                        name::MOVED_TAGS_GIT_EXACT,
                    ),
                    w("--accept-moved", name::MOVED_TAGS_ACCEPT),
                ],
            ),
        ];
        for (what, layers, want) in rows {
            assert_eq!(guard_weakened(&layers), want, "{what}");
        }
    }

    /// The effective config of global file `text`.
    fn global_eff(text: &str) -> Effective {
        let layer = global::parse(Path::new("g.toml"), text).expect("global file loads");
        Effective::fold(&[layer])
    }

    /// The primary pin-core derives from `vars` (no flag/env layer host).
    fn primary_of(vars: &[(&str, &str)]) -> String {
        let vars = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pin_core::run::GitlabEnv::from_vars(&vars, None, Default::default())
            .unwrap()
            .primary
    }

    /// M-C.T26, PT-C34 a/b/d/f (P §9.11 rev 8.3, D211): the primary is
    /// allowed unless shared SaaS or its entry says `false`; entries with
    /// `remote-reads = true` are allowed; keys are `host_key` forms.
    #[test]
    fn remote_read_hosts_shared_config() {
        let gitlab = |h: &str, reads: bool| {
            format!("[hosts.\"{h}\"]\nkind = \"gitlab\"\nremote-reads = {reads}\n")
        };
        let hosts = |text: &str, primary: &str| -> Vec<String> {
            remote_reads(&global_eff(&format!("version = 1\n{text}")), primary)
                .hosts
                .into_iter()
                .map(|(h, paths)| {
                    assert_eq!(paths, None, "{h}: no remote-read-paths");
                    h
                })
                .collect()
        };
        let none: Vec<String> = vec![];
        // a: gitlab.com, in every spelling, is not allowed by default.
        assert_eq!(hosts("", "gitlab.com"), none);
        let uri_443 = primary_of(&[("GITLAB_URI", "https://gitlab.com:443")]);
        assert_eq!(uri_443, "gitlab.com:443", "pin-core keeps the port");
        assert_eq!(hosts("", &uri_443), none, "D211");
        assert_eq!(
            hosts(&gitlab("gitlab.example.com:443", true), "gitlab.com"),
            ["gitlab.example.com"]
        );
        // b: an entry allows the shared host.
        assert_eq!(
            hosts(&gitlab("gitlab.com", true), "gitlab.com"),
            ["gitlab.com"]
        );
        assert_eq!(
            hosts(&gitlab("GitLab.com:443", true), &uri_443),
            ["gitlab.com"]
        );
        // d: GitLab Dedicated is single-tenant: the primary default holds.
        let dedicated = primary_of(&[("GITLAB_URI", "https://tenant.gitlab-dedicated.com")]);
        assert_eq!(hosts("", &dedicated), ["tenant.gitlab-dedicated.com"]);
        // A self-managed primary: allowed, unless its entry says false.
        assert_eq!(hosts("", "gitlab.example.com"), ["gitlab.example.com"]);
        let off = gitlab("gitlab.example.com", false);
        assert_eq!(hosts(&off, "gitlab.example.com"), none);
        assert_eq!(hosts(&off, "GitLab.Example.com:443"), none, "D211");
        let tokenless = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n";
        assert_eq!(
            hosts(tokenless, "gitlab.example.com"),
            ["gitlab.example.com"],
            "an entry without remote-reads keeps the default"
        );
        // Other multi-tenant hosts are allowed by their entry.
        assert_eq!(
            hosts(&gitlab("gitlab.gnome.org", true), "gitlab.com"),
            ["gitlab.gnome.org"]
        );
        // f: a CI job on gitlab.com.
        let ci = primary_of(&[("CI_SERVER_HOST", "gitlab.com")]);
        assert_eq!(hosts("", &ci), none);
    }

    /// M-R.T36 (N3, D250): `mode_source` names the highest layer that
    /// sets the mode, the CLI over the env over the global file.
    #[test]
    fn mode_source_takes_the_highest_layer() {
        use pin_core::policy::remote_gate::{GateMode, ModeSource};
        let layer = |m: Option<GateMode>| Layer {
            repo_remote_reads: m,
            ..Layer::default()
        };
        let cases = [
            (None, None, None, ModeSource::Default),
            (Some(GateMode::Allow), None, None, ModeSource::Global),
            (
                Some(GateMode::Allow),
                Some(GateMode::Deny),
                None,
                ModeSource::Env,
            ),
            (
                Some(GateMode::Ask),
                Some(GateMode::Deny),
                Some(GateMode::AskOnce),
                ModeSource::Cli,
            ),
            (
                None,
                Some(GateMode::Ask),
                Some(GateMode::Ask),
                ModeSource::Cli,
            ),
        ];
        for (global, env, cli, want) in cases {
            let run = RunConfig {
                global: global.map(|_| layer(global)),
                env: layer(env),
                cli: layer(cli),
                ..RunConfig::default()
            };
            assert_eq!(run.mode_source(), want, "{global:?} {env:?} {cli:?}");
        }
    }

    /// V1d2a.T15 (D349): `strict-resolution` takes the highest layer that
    /// sets it, like every `Last` key: a repository `true` beats a global
    /// `false`, a CLI `false` beats a repository `true`.
    #[test]
    fn strict_resolution_layers() {
        let at = |v: bool| Layer {
            strict_resolution: Some(v),
            ..Layer::default()
        };
        let strict = |layers: &[Layer]| Effective::fold(layers).strict_resolution;
        assert!(strict(&[]), "default true");
        assert!(!strict(&[at(false)]), "global false");
        assert!(strict(&[at(false), at(true)]), "G false, R true");
        assert!(
            !strict(&[at(false), at(true), at(false)]),
            "C false beats R true"
        );
    }

    /// V1d2a.T15 (D128, D349): lenient resolution is weaker, so an env or
    /// CLI `false` over stricter files is named by its source; a file
    /// `false` and a `true` stay silent.
    #[test]
    fn strict_resolution_weaker_value_named() {
        let at = |o: Origin, v: bool| {
            let l = Layer {
                strict_resolution: Some(v),
                ..Layer::default()
            };
            (o, l)
        };
        let w = |src: &str| {
            vec![format!(
                "{src} weakens strict-resolution below the defaults and config files"
            )]
        };
        let none: Vec<String> = Vec::new();
        let rows = [
            (
                vec![at(Origin::Env, false)],
                w("PIN_TOOLKIT_STRICT_RESOLUTION"),
            ),
            (vec![at(Origin::Cli, false)], w("--no-strict-resolution")),
            (
                vec![at(Origin::Repo, true), at(Origin::Cli, false)],
                w("--no-strict-resolution"),
            ),
            (
                vec![at(Origin::Repo, false), at(Origin::Env, false)],
                none.clone(),
            ),
            (vec![at(Origin::Global, false)], none.clone()),
            (
                vec![at(Origin::Repo, false), at(Origin::Cli, true)],
                none.clone(),
            ),
        ];
        for (layers, want) in rows {
            assert_eq!(guard_weakened(&layers), want, "{layers:?}");
        }
    }

    /// M-C.T27, PT-C34 c (P §9.11 rev 8.3): `remote-read-paths` narrows
    /// a host's reads to the projects below one of its prefixes, and
    /// implies `remote-reads = true`.
    #[test]
    fn remote_reads_carry_paths() {
        let path = |s: &str| pin_core::policy::ProjectPath::parse(s).unwrap();
        let com = global_eff(
            "version = 1\n[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\n\
             remote-read-paths = [\"Acme/\"]\n",
        );
        let reads = remote_reads(&com, "gitlab.com");
        assert!(reads.allows("gitlab.com", &path("acme/x")));
        assert!(!reads.allows("gitlab.com", &path("other/x")));
        let own = global_eff(
            "version = 1\n[hosts.\"gitlab.example.com:443\"]\nkind = \"gitlab\"\n\
             remote-reads = true\nremote-read-paths = [\"acme\", \"tools/ci\"]\n",
        );
        let reads = remote_reads(&own, "gitlab.example.com");
        assert!(reads.allows("gitlab.example.com", &path("acme/x")));
        assert!(reads.allows("gitlab.example.com", &path("tools/ci/x")));
        assert!(!reads.allows("gitlab.example.com", &path("tools/other")));
        assert!(
            !reads.allows("gitlab.example.com", &path("other/x")),
            "entry narrows the primary"
        );
    }

    /// T35d (D606): `group_dirs` holds only the trusted group folders, at
    /// or above the innermost `trusted-groups` entry, innermost first; a
    /// folder strictly below it (D601's own files, an archive's folders)
    /// is never there, for a loose root and for a repository alike.
    #[test]
    fn group_dirs_trusted_only() {
        let s = scratch("group-dirs-trusted");
        let home = s.join("home");
        std::fs::create_dir_all(home.join("G/x/s/r")).unwrap();
        std::fs::create_dir_all(home.join("G/x/q/.git")).unwrap();
        let (home, xdg) = (home.canonicalize().unwrap(), s.join("xdg"));
        let dirs = |trusted: &str, root: &str| {
            let groups = format!("version = 1\ntrusted-groups = [{trusted}]\n");
            write(&xdg, "pin-toolkit/config.toml", &groups);
            let vars = [
                ("HOME", home.to_str().unwrap()),
                ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ];
            let (mut p, cli) = process_in(&home, &[], &[]);
            p.env = env_of(&vars);
            let run = load_run(&p, &cli).unwrap();
            let loaded = load_project(&p, &run, &home.join(root), &cli).unwrap();
            loaded.group_dirs
        };
        let (g, x) = (home.join("G"), home.join("G/x"));
        assert_eq!(dirs(r#""~/G""#, "G/x/s/r"), vec![g.clone()], "loose");
        assert_eq!(dirs(r#""~/G", "~/G/x""#, "G/x/s/r"), vec![x, g.clone()]);
        assert_eq!(dirs(r#""~/G""#, "G/x/q"), [g], "a repository");
        let _ = std::fs::remove_dir_all(&s);
    }
}

#[cfg(test)]
mod follow_keys_tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use super::*;

    /// V1e1a.T2 (P §9.6): `follow` is not a global key: the global file
    /// refuses it by name.
    #[test]
    fn follow_global_is_error() {
        let text = "version = 1\n[plugins.gitlab-ci]\nfollow = false\n";
        let err = global::parse(Path::new("g.toml"), text).unwrap_err();
        assert!(err.0.contains("follow"), "{}", err.0);
    }

    /// V1e1a.T4 (P §11.5, §11.6): `send-followed-text` is global only: a
    /// repository file refuses it, the global file reads it.
    #[test]
    fn send_followed_text_global_only() {
        let text = "version = 1\nsend-followed-text = true\n";
        assert!(repo::parse(Path::new(".pin-toolkit.toml"), text).is_err());
        let g = global::parse(Path::new("g.toml"), text).unwrap();
        assert_eq!(g.send_followed_text, Some(true));
    }

    /// V1e1a.T4 (P §11.5): the folded setting reaches the policy built
    /// for each project (`Policy::send_followed_text`).
    #[test]
    fn send_followed_text_reaches_policy() {
        let layer = global::parse(
            Path::new("g.toml"),
            "version = 1\nsend-followed-text = true\n",
        )
        .unwrap();
        let eff = Effective::fold(&[layer]);
        let (trust, own) =
            crate::projects::trust_inputs(&eff, &eff, None, "gitlab.com", &BTreeMap::new());
        let s = crate::projects::settings(&eff, &BTreeSet::new(), (trust, own)).unwrap();
        assert!(s.policy.send_followed_text());
    }

    /// V1e1a.T2 (P §9.6, PD64): `follow` in a repository file, folded; no
    /// file, `true` (the default).
    #[test]
    fn follow_show_default() {
        let eff = Effective::fold(&[]);
        assert!(eff.follow);
        assert!(!eff.api_includes);
        assert!(!eff.send_followed_text);
    }

    /// T22a (L1, D596): a refused group file's text never suggests
    /// `--config`, which drops every group file (D537); the loose and
    /// foreign-`.git` texts keep their hint.
    #[test]
    fn refused_group_file_hint_has_no_config() {
        use owner::Refusal::{NotOwned, Symlink};
        let group = refusal_message(NotOwned, Some(Role::Group));
        assert!(group.contains("group config file"), "{group}");
        assert!(group.contains("trusted-groups"), "{group}");
        assert!(!group.contains("--config"), "{group}");
        assert!(refusal_message(NotOwned, Some(Role::Loose)).contains("use --config"));
        assert!(refusal_message(NotOwned, Some(Role::ForeignGit)).contains("use --config"));
        assert!(!refusal_message(Symlink, Some(Role::Group)).contains("--config"));
    }
}

//! The repo layer: `.pin-toolkit.toml` (spec §7.1, §7.2; T-D6). A
//! `toml::Table` pre-pass gives the specific messages (`version` first,
//! global-only keys, unknown plugin ids), then a typed parse with
//! `deny_unknown_fields` rejects every other unknown key (D17).

use std::collections::BTreeMap;
use std::path::Path;

use pin_core::keys::{self, Key, Layers, name};
use pin_core::moved::{MoveAction, MovedPolicy, MovedSpec, RuleSpec};
use pin_core::plugin::ImagePaths;
use pin_core::policy::anyway::AnywaySettings;
use pin_core::policy::{Settings, Style, What, Where, Whose};
use pin_core::run::{AgePolicy, Undated};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{AnywayRows, Fatal, Layer, PinRuleSpec, PluginLayer, control_free, toml_error, value};
use crate::enable::file_glob;
use crate::known::{KNOWN, known};

/// The top-level keys only the global config may set (§7.2, M5): exit 2
/// in a repository or group file. Every first segment of a registry key
/// that is global and neither repo nor group (`global_only_is_derived`
/// keeps segments unmixed).
pub fn global_only() -> Vec<&'static str> {
    let first = |k: &Key| k.name.split('.').next().unwrap_or(k.name);
    let file = |k: &Key| k.layers.has(Layers::REPO) || k.layers.has(Layers::GROUP);
    let mut out: Vec<&'static str> = keys::KEYS
        .iter()
        .filter(|k| k.layers.has(Layers::GLOBAL) && !file(k))
        .map(first)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RepoFile {
    #[serde(rename = "version")]
    #[schemars(schema_with = "super::schema::version_schema")]
    _version: IgnoredAny,
    walk: Option<super::global::WalkTable>,
    #[serde(rename = "strict-resolution")]
    strict_resolution: Option<bool>,
    pin: Option<PinTable>,
    #[serde(rename = "moved-tags")]
    moved: Option<MovedTagsTable>,
    plugins: Option<PluginsTable>,
    #[serde(rename = "own-path-api")]
    own_path_api: Option<bool>,
    /// P §11.6: group files only; [`refusal`] refuses it in a repository.
    #[serde(rename = "trusted-registries")]
    trusted_registries: Option<Vec<String>>,
    #[serde(rename = "trust-gitlab-registry")]
    trust_gitlab_registry: Option<bool>,
}

/// The structure of the repository file (`config schema --repo`, D115).
pub(super) fn schema(g: schemars::SchemaGenerator) -> schemars::Schema {
    g.into_root_schema_for::<RepoFile>()
}

/// `[moved-tags]` (M4b-3, D81; K rename).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct MovedTagsTable {
    git_exact: Option<ActionValue>,
    image_exact: Option<ActionValue>,
    floating: Option<ActionValue>,
    rules: Option<Vec<RuleTable>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuleTable {
    #[serde(rename = "match")]
    pattern: String,
    action: ActionValue,
}

#[derive(Deserialize, Clone, Copy, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum ActionValue {
    Block,
    Warn,
    Quiet,
}

impl From<ActionValue> for MoveAction {
    fn from(v: ActionValue) -> Self {
        match v {
            ActionValue::Block => MoveAction::Block,
            ActionValue::Warn => MoveAction::Warn,
            ActionValue::Quiet => MoveAction::Quiet,
        }
    }
}

/// `[pin]`: the style, the update and release-age scalars (§D.1 rows
/// 16-21; K; P §8.1).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PinTable {
    style: Option<StyleValue>,
    own: Option<Vec<String>>,
    rules: Option<Vec<PinRuleFile>>,
    update: Option<bool>,
    update_major: Option<bool>,
    min_age_days: Option<u32>,
    release_age_unknown: Option<AgeValue>,
    release_age_releases: Option<bool>,
    release_age_undated: Option<UndatedValue>,
    resolve_anyway: Option<ResolveAnywayTable>,
}

/// `[pin.resolve-anyway]` (V §5.9, D410–D412, P §8.10): per case a bool
/// and an anchored `-match` regex; repository file only.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ResolveAnywayTable {
    different_artifacts: Option<bool>,
    different_artifacts_match: Option<String>,
    other_readers: Option<bool>,
    other_readers_match: Option<String>,
    outside_run: Option<bool>,
    outside_run_match: Option<String>,
    followed_definition: Option<bool>,
    followed_definition_match: Option<String>,
    unseen_include: Option<bool>,
    unseen_include_match: Option<String>,
}

/// The per-case rows of `[pin.resolve-anyway]` (`AnywayCase::ALL` order),
/// each `-match` compiled here: an error names its key, never the pattern
/// (D412).
fn resolve_anyway(t: &ResolveAnywayTable) -> Result<AnywayRows, String> {
    let rows: AnywayRows = [
        (t.different_artifacts, t.different_artifacts_match.clone()),
        (t.other_readers, t.other_readers_match.clone()),
        (t.outside_run, t.outside_run_match.clone()),
        (t.followed_definition, t.followed_definition_match.clone()),
        (t.unseen_include, t.unseen_include_match.clone()),
    ];
    let spec = std::array::from_fn(|i| {
        let (all, re) = &rows[i];
        (all.unwrap_or(false), re.as_deref().unwrap_or(""))
    });
    AnywaySettings::new(spec).map_err(|(case, reason)| {
        format!(
            "pin.resolve-anyway.{}-match: invalid regex ({reason})",
            case.key()
        )
    })?;
    Ok(rows)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
enum UndatedValue {
    Unknown,
    CommitDate,
}

/// One `[[pin.rules]]` entry as written (P §8.1, F.12): the selectors and
/// the `[pin]` settings.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PinRuleFile {
    what: Option<String>,
    #[serde(rename = "where")]
    where_: Option<WhereValue>,
    whose: Option<WhoseValue>,
    style: Option<StyleValue>,
    update: Option<bool>,
    update_major: Option<bool>,
    min_age_days: Option<u32>,
    release_age_unknown: Option<AgeValue>,
    release_age_releases: Option<bool>,
    release_age_undated: Option<UndatedValue>,
}

/// `where` (D186): the reserved `input-default` and `recipe` parse, to be
/// refused by name; the schema lists only the accepted values.
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum WhereValue {
    Literal,
    Variable,
    VariablePart,
    #[schemars(skip)]
    InputDefault,
    #[schemars(skip)]
    Recipe,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum WhoseValue {
    Own,
    ThirdParty,
}

impl From<AgeValue> for AgePolicy {
    fn from(v: AgeValue) -> Self {
        match v {
            AgeValue::Allow => AgePolicy::Allow,
            AgeValue::Block => AgePolicy::Block,
        }
    }
}

impl From<UndatedValue> for Undated {
    fn from(v: UndatedValue) -> Self {
        match v {
            UndatedValue::Unknown => Undated::Unknown,
            UndatedValue::CommitDate => Undated::CommitDate,
        }
    }
}

impl From<WhoseValue> for Whose {
    fn from(v: WhoseValue) -> Self {
        match v {
            WhoseValue::Own => Whose::Own,
            WhoseValue::ThirdParty => Whose::ThirdParty,
        }
    }
}

/// `pin.style` (D185): pin-core's [`Style`] has no schemars; `version`
/// (M-V) is an unknown variant until then.
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum StyleValue {
    Digest,
    Off,
}

impl From<StyleValue> for Style {
    fn from(v: StyleValue) -> Self {
        match v {
            StyleValue::Digest => Style::Digest,
            StyleValue::Off => Style::Off,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum AgeValue {
    Allow,
    Block,
}

/// One field per [`KNOWN`] id (unknown ids are rejected by the pre-pass).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PluginsTable {
    #[serde(rename = "gitlab-ci")]
    gitlab_ci: Option<GitlabCiTable>,
    helm: Option<HelmTable>,
    #[serde(rename = "github-actions")]
    github_actions: Option<GithubActionsTable>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct GitlabCiTable {
    run: Option<bool>,
    files: Option<Vec<String>>,
    ignore: Option<Vec<String>>,
    gitlab_hosts: Option<Vec<String>>,
    image_paths: Option<Vec<String>>,
    strict_resolution: Option<bool>,
    /// P §9.6 (repository only, not global): read external includes.
    follow: Option<bool>,
    /// P §9.9: the Files API switch.
    api_includes: Option<bool>,
    /// D481: the switch of `sources` URL entries.
    api_sources: Option<bool>,
    /// D680: GitLab before a local copy at a branch.
    check_upstream: Option<bool>,
    /// D479: `"group/project" = "<url>"` (URLs only here, S27).
    #[serde(default)]
    sources: BTreeMap<String, String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct HelmTable {
    run: Option<bool>,
    files: Option<Vec<String>>,
    ignore: Option<Vec<String>>,
    /// Kept in [`PluginLayer::options`] as `{aliases = …}` (O8).
    aliases: Option<BTreeMap<String, String>>,
    values: Option<HelmValues>,
}

/// `[plugins.helm] values`: the `values-image` options (D142).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct HelmValues {
    tag_digest: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct GithubActionsTable {
    run: Option<bool>,
    files: Option<Vec<String>>,
    ignore: Option<Vec<String>>,
}

/// S27 (VD48, D479): a repository config names `sources` URLs only.
pub const S27_LOCAL_PATH: &str = "local paths in [plugins.gitlab-ci.sources] are allowed only \
                                  in the global config or a trusted group config";

/// The role of a `.pin-toolkit.toml` (D524, D525): one schema, two roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Repo,
    Group,
}

/// D524 (P §6.3, PD65; §F.5): why a `kind` file may not hold the top-level
/// key `key`, or `None`: allowed, or no file row has that first segment
/// (the typed parse names the unknown field, review M3).
fn refusal(kind: FileKind, key: &str) -> Option<String> {
    let (f, bit) = match kind {
        FileKind::Repo => ("repository", Layers::REPO),
        FileKind::Group => ("group", Layers::GROUP),
    };
    let rows = || (keys::KEYS.iter()).filter(|k| k.name.split('.').next() == Some(key));
    if key == "repo-remote-reads" {
        Some(format!(
            "`{key}` is a personal setting; it is not allowed in a {f} config (a repository cannot loosen its own gate; see README \"Remote reads\")"
        ))
    } else if rows().any(|k| k.layers.has(bit)) {
        None
    } else if rows().any(|k| k.layers.has(Layers::GROUP)) {
        Some(format!(
            "`{key}` is not allowed in a repository config (a repository cannot mark destinations as trusted; see README \"Trust\")"
        ))
    } else if global_only().contains(&key) {
        Some(format!(
            "`{key}` is a global-only key; it is not allowed in a {f} config"
        ))
    } else {
        None
    }
}

/// Parse the repo config `text` read from `path` (shown in messages).
pub fn parse(path: &Path, text: &str) -> Result<Layer, Fatal> {
    parse_as(FileKind::Repo, path, text)
}

/// S27's error for the first `sources` entry of `layer` naming a local
/// path, after the file's `"{file}: "` prefix; `None`: URLs only.
pub(crate) fn local_source(layer: &Layer) -> Option<String> {
    let local = (layer.sources.values()).find(|(_, v)| matches!(v, value::SourceValue::Local(_)));
    local.map(|(key, _)| format!("{}: {S27_LOCAL_PATH}", value::source_name(key)))
}

/// Parse `text` read from `path` as a `kind` file.
pub fn parse_as(kind: FileKind, path: &Path, text: &str) -> Result<Layer, Fatal> {
    let p = path.display();
    let fatal = |msg: String| Fatal(format!("{p}: {msg}"));
    let table: toml::Table = toml::from_str(text).map_err(|e| fatal(toml_error(&e, text)))?;
    // The version first (L1, D121), then the global-only keys.
    match table.get("version") {
        None => return Err(fatal("missing `version = 1`".into())),
        Some(toml::Value::Integer(1)) => {}
        Some(_) => return Err(fatal("unsupported version (expected 1)".into())),
    }
    // Before any message that names a key (decision 20, review L2).
    control_free(&table).map_err(fatal)?;
    if let Some(msg) = table.keys().find_map(|key| refusal(kind, key)) {
        return Err(fatal(msg));
    }
    if let Some(plugins) = table.get("plugins").and_then(toml::Value::as_table) {
        for id in plugins.keys() {
            if known(id).is_none() {
                return Err(fatal(unknown_plugin(id)));
            }
        }
    }
    let file: RepoFile = toml::from_str(text).map_err(|e| fatal(toml_error(&e, text)))?;
    let trusted = (file.trusted_registries.as_deref())
        .map(|t| value::registry_prefixes(name::TRUSTED_REGISTRIES, t).map_err(fatal))
        .transpose()?;

    let mut layer = Layer {
        gitignore: file.walk.and_then(|w| w.gitignore),
        strict_resolution: file.strict_resolution,
        own_path_api: file.own_path_api,
        trusted_registries_set: trusted.is_some(),
        trusted_registries: trusted.unwrap_or_default(),
        trust_gitlab_registry: file.trust_gitlab_registry,
        ..Layer::default()
    };
    if let Some(p) = file.pin {
        layer.style = p.style.map(Into::into);
        layer.own = p
            .own
            .map(|own| value::registry_prefixes(name::PIN_OWN, &own).map_err(fatal))
            .transpose()?;
        layer.rules = p
            .rules
            .map(|rules| pin_rules(rules).map_err(fatal))
            .transpose()?;
        layer.update = p.update;
        layer.update_major = p.update_major;
        layer.min_age_days = p.min_age_days;
        layer.unknown_age = p.release_age_unknown.map(Into::into);
        layer.releases = p.release_age_releases;
        layer.undated = p.release_age_undated.map(Into::into);
        if let Some(t) = &p.resolve_anyway {
            layer.anyway = resolve_anyway(t).map_err(fatal)?;
        }
    }
    if let Some(m) = file.moved {
        layer.moved_git_exact = m.git_exact.map(Into::into);
        layer.moved_image_exact = m.image_exact.map(Into::into);
        layer.moved_floating = m.floating.map(Into::into);
        layer.moved_rules = m.rules.map(|rules| {
            rules
                .into_iter()
                .map(|r| RuleSpec {
                    pattern: r.pattern,
                    action: r.action.into(),
                })
                .collect()
        });
        if let Some(rules) = &layer.moved_rules {
            MovedPolicy::compile(MovedSpec {
                rules: rules.clone(),
                ..super::moved_defaults(None, None, None)
            })
            .map_err(|e| fatal(format!("{}.{e}", name::MOVED_TAGS)))?;
        }
    }
    let Some(plugins) = file.plugins else {
        return Ok(layer);
    };
    if let Some(t) = plugins.gitlab_ci {
        layer.follow = t.follow;
        layer.api_includes = t.api_includes;
        layer.api_sources = t.api_sources;
        layer.check_upstream = t.check_upstream;
        layer.sources = value::sources_table(&t.sources).map_err(fatal)?;
        // D593: a group file may name local paths (P §11.6).
        if kind == FileKind::Repo
            && let Some(msg) = local_source(&layer)
        {
            return Err(fatal(msg));
        }
        // Decision 17: the entry index locates a bad host, never its value.
        for (i, h) in t.gitlab_hosts.iter().flatten().enumerate() {
            value::host(&format!("plugins.gitlab-ci.gitlab-hosts[{i}]"), h).map_err(fatal)?;
        }
        let image_paths_parsed =
            ImagePaths::parse_all(t.image_paths.iter().flatten().map(String::as_str))
                .map_err(|e| fatal(format!("plugins.gitlab-ci.image-paths: {e}")))?;
        let pl = PluginLayer {
            run: t.run,
            files: t.files,
            ignore_set: t.ignore.is_some(),
            ignore: t.ignore.unwrap_or_default(),
            gitlab_hosts: t.gitlab_hosts,
            image_paths_set: t.image_paths.is_some(),
            image_paths: t.image_paths.unwrap_or_default(),
            image_paths_parsed,
            tag_digest: None,
            strict_resolution: t.strict_resolution,
            options: None,
        };
        layer.plugins.insert("gitlab-ci".into(), pl);
    }
    if let Some(t) = plugins.helm {
        for (alias, url) in t.aliases.iter().flatten() {
            value::repo_url(&format!("plugins.helm.aliases.{alias}"), url).map_err(fatal)?;
        }
        let options = t.aliases.map(|aliases| {
            let urls = aliases
                .into_iter()
                .map(|(alias, url)| (alias, toml::Value::String(url)))
                .collect();
            toml::Table::from_iter([("aliases".to_string(), toml::Value::Table(urls))])
        });
        let pl = PluginLayer {
            run: t.run,
            files: t.files,
            ignore_set: t.ignore.is_some(),
            ignore: t.ignore.unwrap_or_default(),
            gitlab_hosts: None,
            image_paths: Vec::new(),
            image_paths_set: false,
            image_paths_parsed: ImagePaths::default(),
            tag_digest: t.values.and_then(|v| v.tag_digest),
            strict_resolution: None,
            options,
        };
        layer.plugins.insert("helm".into(), pl);
    }
    if let Some(t) = plugins.github_actions {
        let pl = PluginLayer {
            run: t.run,
            files: t.files,
            ignore_set: t.ignore.is_some(),
            ignore: t.ignore.unwrap_or_default(),
            gitlab_hosts: None,
            image_paths: Vec::new(),
            image_paths_set: false,
            image_paths_parsed: ImagePaths::default(),
            tag_digest: None,
            strict_resolution: None,
            options: None,
        };
        layer.plugins.insert("github-actions".into(), pl);
    }
    for (id, pl) in &layer.plugins {
        for g in pl.files.iter().flatten() {
            file_glob(id, g).map_err(fatal)?;
        }
    }
    Ok(layer)
}

/// Validate `[[pin.rules]]` (F.12), each entry in turn: a reserved `where`,
/// then a known `what`, then at least one selector and one setting. The
/// messages name `pin.rules[{i}]`, never a value (D202).
fn pin_rules(rules: Vec<PinRuleFile>) -> Result<Vec<PinRuleSpec>, String> {
    let key = name::PIN_RULES;
    rules
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let index =
                u16::try_from(i).map_err(|_| format!("{key}: more than {} entries", u16::MAX))?;
            let where_ = match r.where_ {
                None => None,
                Some(WhereValue::Literal) => Some(Where::Literal),
                Some(WhereValue::Variable) => Some(Where::Variable),
                Some(WhereValue::VariablePart) => Some(Where::VariablePart),
                Some(WhereValue::InputDefault) => return Err(reserved(i, "input-default")),
                Some(WhereValue::Recipe) => return Err(reserved(i, "recipe")),
            };
            let what = r
                .what
                .as_deref()
                .map(|w| what(w).map_err(|e| format!("{key}[{i}].what: {e}")))
                .transpose()?;
            let set = Settings {
                style: r.style.map(Into::into),
                update: r.update,
                update_major: r.update_major,
                min_age_days: r.min_age_days,
                release_age_unknown: r.release_age_unknown.map(Into::into),
                release_age_releases: r.release_age_releases,
                release_age_undated: r.release_age_undated.map(Into::into),
            };
            let spec = PinRuleSpec {
                what,
                where_,
                whose: r.whose.map(Into::into),
                set,
                index,
                label: None,
            };
            if spec.what.is_none() && spec.where_.is_none() && spec.whose.is_none() {
                return Err(format!(
                    "{key}[{i}] has no selector; settings for every reference go in [pin]"
                ));
            }
            if spec.set.is_empty() {
                return Err(format!("{key}[{i}] sets nothing"));
            }
            Ok(spec)
        })
        .collect()
}

/// `pin.rules[{i}].where: `{word}` is reserved for a later version` (D186).
fn reserved(i: usize, word: &str) -> String {
    format!(
        "{}[{i}].where: `{word}` is reserved for a later version",
        name::PIN_RULES
    )
}

/// A `what` selector naming a known plugin and, after `:`, one of its
/// kinds; the error is [`unknown_plugin`]/[`unknown_kind`]'s text.
pub(crate) fn what(w: &str) -> Result<What, String> {
    let (id, kind) = match w.split_once(':') {
        Some((id, kind)) => (id, Some(kind)),
        None => (w, None),
    };
    let k = known(id).ok_or_else(|| unknown_plugin(id))?;
    if let Some(kind) = kind.filter(|kind| !k.kinds.contains(kind)) {
        return Err(unknown_kind(id, kind));
    }
    What::parse(w).ok_or_else(|| unknown_plugin(id))
}

/// `` `{name}` `` when `name` is id-shaped (`[a-z0-9-]{1,32}`) and does
/// not start with a secret prefix (`value::looks_like_secret`, K final
/// review N1: `glpat-…` is id-shaped), else nothing: env and flag values
/// may hold a pasted token or a forged line, which is never echoed
/// (security review N2).
fn quoted_id(name: &str) -> String {
    let id_shaped = (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !value::looks_like_secret(name);
    if id_shaped {
        format!(" `{name}`")
    } else {
        String::new()
    }
}

/// `unknown plugin `{id}` (known: …)`.
pub fn unknown_plugin(id: &str) -> String {
    let ids: Vec<&str> = KNOWN.iter().map(|k| k.id).collect();
    format!(
        "unknown plugin{} (known: {})",
        quoted_id(id),
        ids.join(", ")
    )
}

/// `unknown kind `{kind}` for plugin `{id}`` (`id` is a known plugin).
pub fn unknown_kind(id: &str, kind: &str) -> String {
    format!("unknown kind{} for plugin `{id}`", quoted_id(kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::value::SourceValue;

    const PATH: &str = "repo/.pin-toolkit.toml";

    /// `[plugins.gitlab-ci.sources]` with `entries` (TOML `key = value` lines).
    fn sources(entries: &str) -> Result<Layer, Fatal> {
        parse_text(&format!(
            "version = 1\n[plugins.gitlab-ci.sources]\n{entries}"
        ))
    }

    /// V1e1b.T13 (S27, VD48, S9): a repository config names URLs only; a
    /// local path is S27's config error naming the file and the key.
    #[test]
    fn repo_sources_local_path_is_s27_error() {
        let got = sources("\"x/y\" = \"../../.config/glab-cli\"\n");
        let want = format!("{PATH}: plugins.gitlab-ci.sources.\"x/y\": {S27_LOCAL_PATH}");
        assert_eq!(got, Err(Fatal(want)));
        assert_eq!(
            S27_LOCAL_PATH,
            "local paths in [plugins.gitlab-ci.sources] are allowed only in the global \
             config or a trusted group config"
        );
        // A URL entry is kept: folded key → (key as written, value).
        let layer = sources("\"TeamA/ci-lib\" = \"https://GitLab.example.com/teama/ci-lib\"\n");
        let url = SourceValue::Url {
            host: "gitlab.example.com".into(),
            project: "teama/ci-lib".into(),
        };
        let want = BTreeMap::from([(
            "teama/ci-lib".to_string(),
            ("TeamA/ci-lib".to_string(), url),
        )]);
        assert_eq!(layer.unwrap().sources, want);
    }

    /// V1e1b.T13 (D479): a key that is not a project path is an error naming
    /// the file and the key, never the value.
    #[test]
    fn sources_key_invalid_path_error() {
        for key in ["app", "acme/", "a b/c", "acme/../x", "acme%2Fx"] {
            let got = sources(&format!(
                "\"{key}\" = \"https://h.example/glpat-secret/x\"\n"
            ));
            let want = format!("{PATH}: plugins.gitlab-ci.sources.\"{key}\" is not a project path");
            assert_eq!(got, Err(Fatal(want)), "{key}");
        }
    }

    /// V1e1b.T13 (D479, D472): two keys of one file that fold to one
    /// project are an error.
    #[test]
    fn sources_keys_fold_duplicate_error() {
        let got = sources(
            "\"TeamA/ci-lib\" = \"https://a.example/g/x\"\n\"teama/ci-lib\" = \"https://b.example/g/y\"\n",
        );
        let want = format!(
            "{PATH}: plugins.gitlab-ci.sources.\"teama/ci-lib\" names the same project as \"TeamA/ci-lib\""
        );
        assert_eq!(got, Err(Fatal(want)));
    }

    /// The schema from the plan's Snippets, verbatim.
    const FULL: &str = r#"version = 1                                   # required, must be 1
[pin]
update = false                                # bool
update-major = false                          # bool (meaningful only with update)
min-age-days = 0                              # u32
release-age-unknown = "allow"                 # "allow" | "block"
[plugins.gitlab-ci]                           # ids ∈ KNOWN; tables for unbuilt known plugins are validated too
run = true                                    # bool
files = [".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"]   # replaces defaults
ignore = ["registry.example.com/legacy/*"]    # concatenates across layers
gitlab-hosts = ["gitlab.com", "gitlab.example.com"]   # hosts to resolve; never credentials
[plugins.helm]                                # accepted (O1), unused until M7
run = true
aliases = { stable = "https://charts.helm.sh/stable" }
[plugins.github-actions]
run = true
"#;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn parse_text(text: &str) -> Result<Layer, Fatal> {
        parse(Path::new(PATH), text)
    }

    #[test]
    fn repo_full_schema_parses() {
        let mut want = Layer {
            update: Some(false),
            update_major: Some(false),
            min_age_days: Some(0),
            unknown_age: Some(AgePolicy::Allow),
            ..Layer::default()
        };
        want.plugins.insert(
            "gitlab-ci".into(),
            PluginLayer {
                run: Some(true),
                files: Some(strings(&[
                    ".gitlab-ci.yml",
                    "**/*.gitlab-ci.yml",
                    ".gitlab/ci/**/*.yml",
                ])),
                ignore: strings(&["registry.example.com/legacy/*"]),
                ignore_set: true,
                image_paths: Vec::new(),
                image_paths_set: false,
                image_paths_parsed: ImagePaths::default(),
                gitlab_hosts: Some(strings(&["gitlab.com", "gitlab.example.com"])),
                tag_digest: None,
                strict_resolution: None,
                options: None,
            },
        );
        let options: toml::Table =
            toml::from_str(r#"aliases = { stable = "https://charts.helm.sh/stable" }"#).unwrap();
        want.plugins.insert(
            "helm".into(),
            PluginLayer {
                run: Some(true),
                options: Some(options),
                ..PluginLayer::default()
            },
        );
        want.plugins.insert(
            "github-actions".into(),
            PluginLayer {
                run: Some(true),
                ..PluginLayer::default()
            },
        );
        assert_eq!(parse_text(FULL), Ok(want));
        let block =
            parse_text("version = 1\n[pin]\nrelease-age-unknown = \"block\"\nmin-age-days = 7\n");
        let block = block.unwrap();
        assert_eq!(block.unknown_age, Some(AgePolicy::Block));
        assert_eq!(block.min_age_days, Some(7));
    }

    #[test]
    fn repo_moved_tags_parse() {
        use pin_core::moved::{MoveAction, RuleSpec};
        let text = r#"version = 1
[moved-tags]
git-exact = "warn"
image-exact = "block"
floating = "quiet"
rules = [
  { match = '^docker\.io/library/', action = "quiet" },
  { match = '^gitlab\.com/', action = "block" },
]
"#;
        let want = Layer {
            moved_git_exact: Some(MoveAction::Warn),
            moved_image_exact: Some(MoveAction::Block),
            moved_floating: Some(MoveAction::Quiet),
            moved_rules: Some(vec![
                RuleSpec {
                    pattern: r"^docker\.io/library/".into(),
                    action: MoveAction::Quiet,
                },
                RuleSpec {
                    pattern: r"^gitlab\.com/".into(),
                    action: MoveAction::Block,
                },
            ]),
            ..Layer::default()
        };
        assert_eq!(parse_text(text), Ok(want));
        // An empty table sets nothing; `rules = []` sets an empty list.
        assert_eq!(
            parse_text("version = 1\n[moved-tags]\n"),
            Ok(Layer::default())
        );
        let empty = parse_text("version = 1\n[moved-tags]\nrules = []\n").unwrap();
        assert_eq!(empty.moved_rules, Some(vec![]));
        // `--accept-moved` is a per-run flag, never a file key.
        assert!(parse_text("version = 1\n[moved-tags]\naccept = true\n").is_err());
    }

    #[test]
    fn repo_release_age_dates_parse() {
        use pin_core::run::Undated;
        let l =
            parse_text("version = 1\n[pin]\nrelease-age-releases = false\nrelease-age-undated = \"commit-date\"\n")
                .unwrap();
        assert_eq!(
            (l.releases, l.undated),
            (Some(false), Some(Undated::CommitDate))
        );
        let l = parse_text(
            "version = 1\n[pin]\nrelease-age-releases = true\nrelease-age-undated = \"unknown\"\n",
        )
        .unwrap();
        assert_eq!(
            (l.releases, l.undated),
            (Some(true), Some(Undated::Unknown))
        );
        let l = parse_text("version = 1\n[pin]\nmin-age-days = 3\n").unwrap();
        assert_eq!(
            (l.releases, l.undated),
            (None, None),
            "unset keys stay unset"
        );
    }

    /// `Exact` = the whole message; `Contains` = a toml/serde message.
    enum Want {
        Exact(&'static str),
        Contains(&'static str),
    }
    use Want::*;

    /// D142: `[plugins.helm] values = { tag-digest = <bool> }`; any other
    /// `values` key is unknown; a type error never echoes the value (D125).
    #[test]
    fn helm_values_table() {
        let helm = |v: &str| parse_text(&format!("version = 1\n[plugins.helm]\nvalues = {v}\n"));
        for (v, want) in [
            ("{ tag-digest = false }", Some(false)),
            ("{ tag-digest = true }", Some(true)),
            ("{}", None),
        ] {
            let l = helm(v).unwrap_or_else(|e| panic!("{v}: {}", e.0));
            assert_eq!(l.plugins["helm"].tag_digest, want, "{v}");
        }
        let m = helm("{ nope = true }").expect_err("unknown key").0;
        assert!(m.contains("unknown field `nope`"), "{m}");
        let m = helm("{ tag-digest = \"s3cr3t\" }")
            .expect_err("not a bool")
            .0;
        assert!(
            m.contains("invalid type: string, expected a boolean"),
            "{m}"
        );
        assert!(!m.contains("s3cr3t"), "echoes the value: {m}");
    }

    /// D516: a present list (`[]` included) is set, an absent one is not,
    /// so the nearest file's empty list can clear the outer ones (P §6.2).
    #[test]
    fn lists_record_presence() {
        let pl = |plugin: &str, body: &str| {
            let text = format!("version = 1\n[plugins.{plugin}]\n{body}");
            let l = parse_text(&text).unwrap_or_else(|e| panic!("{text}: {}", e.0));
            l.plugins[plugin].clone()
        };
        for plugin in ["gitlab-ci", "helm", "github-actions"] {
            let p = pl(plugin, "ignore = []\n");
            assert!(p.ignore_set && p.ignore.is_empty(), "{plugin}: ignore = []");
            let p = pl(plugin, "ignore = [\"a/*\"]\n");
            assert!(p.ignore_set, "{plugin}: ignore = [..]");
            assert_eq!(p.ignore, strings(&["a/*"]), "{plugin}");
            let p = pl(plugin, "run = true\n");
            assert!(!p.ignore_set && p.ignore.is_empty(), "{plugin}: no ignore");
            assert!(!p.image_paths_set, "{plugin}: no image-paths");
        }
        let p = pl("gitlab-ci", "image-paths = []\n");
        assert!(
            p.image_paths_set && p.image_paths.is_empty(),
            "image-paths = []"
        );
        let p = pl("gitlab-ci", "image-paths = [\"job.image\"]\n");
        assert!(p.image_paths_set, "image-paths = [..]");
        assert_eq!(p.image_paths, strings(&["job.image"]));
    }

    #[test]
    fn repo_rejects() {
        let cred = "plugins.helm.aliases.s: a repository URL must not contain credentials";
        let rows: Vec<(&str, Want)> = vec![
            ("[pin]\nupdate = true\n", Exact("missing `version = 1`")),
            ("version = 2\n", Exact("unsupported version (expected 1)")),
            (
                "version = 1\n[pin]\nenable = true\n",
                Contains("unknown field `enable`"),
            ),
            (
                "version = 1\n[plugins.gitlab]\nrun = true\n",
                Exact("unknown plugin `gitlab` (known: gitlab-ci, helm, github-actions)"),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\nkinds = { images = true }\n",
                Contains("unknown field `kinds`"),
            ),
            (
                "version = 1\n[pin]\nrelease-age-unknown = \"maybe\"\n",
                Contains("unknown variant, expected"),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"https://x\"]\n",
                Exact(
                    "plugins.gitlab-ci.gitlab-hosts[0]: invalid GitLab host (expected name[:port])",
                ),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"\"]\n",
                Exact(
                    "plugins.gitlab-ci.gitlab-hosts[0]: invalid GitLab host (expected name[:port])",
                ),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"a b\"]\n",
                Exact(
                    "plugins.gitlab-ci.gitlab-hosts[0]: invalid GitLab host (expected name[:port])",
                ),
            ),
            // Review-2 L6 (`pin_core::run::valid_gitlab_host`).
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"ok.example\", \"a@b\"]\n",
                Exact(
                    "plugins.gitlab-ci.gitlab-hosts[1]: invalid GitLab host (expected name[:port])",
                ),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"h:x\"]\n",
                Exact(
                    "plugins.gitlab-ci.gitlab-hosts[0]: invalid GitLab host (expected name[:port])",
                ),
            ),
            (
                "version = 1\n[plugins.gitlab-ci]\ngitlab-host = \"evil.example\"\n",
                Contains("unknown field `gitlab-host`"),
            ),
            (
                "version = 1\n[plugins.helm]\naliases = { s = \"https://u:p@charts.example\" }\n",
                Exact(cred),
            ),
            (
                "version = 1\n[plugins.helm]\naliases = { s = \"https://tok@charts.example\" }\n",
                Exact(cred),
            ),
            (
                "version = 1\n[plugins.helm]\naliases = { s = 1 }\n",
                Contains("invalid type"),
            ),
            // O8 (D120): the helm `helmfile` table is gone (until M8c);
            // `values` is back with M8a (`helm_values_table`).
            (
                "version = 1\n[plugins.helm]\nhelmfile = { oci-digest = false }\n",
                Contains("unknown field `helmfile`"),
            ),
            // M7 (D108): alias URLs through `value::repo_url`.
            (
                "version = 1\n[plugins.helm]\naliases = { x = \"https://h/?a=1\" }\n",
                Exact(
                    "plugins.helm.aliases.x: a repository URL must not contain a query or fragment",
                ),
            ),
            (
                "version = 1\n[plugins.helm]\naliases = { x = \"ftp://h\" }\n",
                Exact("plugins.helm.aliases.x: a repository URL must use https, http or oci"),
            ),
            // Review-2 L2: globs of every plugin table, enabled or not.
            (
                "version = 1\n[plugins.gitlab-ci]\nrun = false\nfiles = [\"[\"]\n",
                Contains("invalid glob in plugins.gitlab-ci.files: "),
            ),
            (
                "version = 1\n[plugins.helm]\nfiles = [\"*.yaml\", \"[\"]\n",
                Contains("invalid glob in plugins.helm.files: "),
            ),
            (
                "version = 1\n[plugins.github-actions]\nfiles = [\"a{b\"]\n",
                Contains("invalid glob in plugins.github-actions.files: "),
            ),
            // Decision 18: not even the two chars of a bad range.
            (
                "version = 1\n[plugins.helm]\nfiles = [\"ghp_[z-a]0123456789abcdef\"]\n",
                Exact("invalid glob in plugins.helm.files: invalid character range"),
            ),
            // M4b-3 `pin.release-age-undated` (D84).
            (
                "version = 1\n[pin]\nrelease-age-undated = \"commit\"\n",
                Contains("unknown variant, expected"),
            ),
            // M4b-3 `[moved-tags]` (D81).
            (
                "version = 1\n[moved-tags]\ngit-exact = \"allow\"\n",
                Contains("unknown variant, expected"),
            ),
            (
                "version = 1\n[moved-tags]\nexact = \"block\"\n",
                Contains("unknown field `exact`"),
            ),
            (
                "version = 1\n[moved-tags]\nrules = [{ match = 'x' }]\n",
                Contains("missing field `action`"),
            ),
            (
                "version = 1\n[moved-tags]\nrules = [{ action = \"warn\" }]\n",
                Contains("missing field `match`"),
            ),
            (
                "version = 1\n[moved-tags]\nrules = [{ match = '(', action = \"warn\" }]\n",
                Exact("moved-tags.rules[0].match: invalid regex: unclosed group"),
            ),
            (
                "version = 1\n[moved-tags]\nrules = [{ match = 'a', action = \"warn\" }, { match = 'b[', action = \"quiet\" }]\n",
                Exact("moved-tags.rules[1].match: invalid regex: unclosed character class"),
            ),
        ];
        for (text, want) in rows {
            let got = parse_text(text).expect_err(text).0;
            match want {
                Exact(m) => assert_eq!(got, format!("{PATH}: {m}"), "{text}"),
                Contains(m) => {
                    assert!(got.starts_with(&format!("{PATH}: ")), "{text}: {got}");
                    assert!(got.contains(m), "{text}: {got}");
                }
            }
        }
        let ok = "version = 1\n[plugins.helm]\naliases = { s = \"https://charts.example/a@b\" }\n";
        assert!(parse_text(ok).is_ok(), "`@` after the host is no userinfo");
    }

    /// K rename (O2/O7, §D.4 rows 2-3): the pre-K tables are unknown
    /// fields with serde's own text, no "renamed to" hint.
    #[test]
    fn repo_old_keys_are_unknown_fields() {
        for (old, field) in [
            ("[update]\nenabled = true\n", "update"),
            ("[release_age]\nmin_days = 1\n", "release_age"),
            ("[moved_tags]\nfloating = \"warn\"\n", "moved_tags"),
        ] {
            let text = format!("version = 1\n{old}");
            let got = parse_text(&text).expect_err(&text).0;
            assert!(
                got.contains(&format!("unknown field `{field}`")),
                "{text}: {got}"
            );
            assert!(!got.contains("renamed"), "{text}: {got}");
        }
    }

    /// §D.1 rows 16-21: `[pin]` holds the update and release-age scalars.
    #[test]
    fn repo_pin_table_parses() {
        let text = "version = 1\n[pin]\nupdate = true\nupdate-major = true\n\
                    min-age-days = 7\nrelease-age-unknown = \"block\"\n\
                    release-age-releases = false\nrelease-age-undated = \"commit-date\"\n";
        let want = Layer {
            update: Some(true),
            update_major: Some(true),
            min_age_days: Some(7),
            unknown_age: Some(AgePolicy::Block),
            releases: Some(false),
            undated: Some(Undated::CommitDate),
            ..Layer::default()
        };
        assert_eq!(parse_text(text), Ok(want));
        assert_eq!(parse_text("version = 1\n[pin]\n"), Ok(Layer::default()));
    }

    /// M-C.T17 (P §8.1, D185): `pin.style` is `digest` or `off`; any other
    /// value (`version` arrives with M-V) is serde's unknown variant,
    /// without the value.
    #[test]
    fn pin_style_parses() {
        for (value, style) in [("off", Style::Off), ("digest", Style::Digest)] {
            let text = format!("version = 1\n[pin]\nstyle = \"{value}\"\n");
            assert_eq!(parse_text(&text).map(|l| l.style), Ok(Some(style)));
        }
        for bad in ["version", "Digest"] {
            let text = format!("version = 1\n[pin]\nstyle = \"{bad}\"\n");
            let got = parse_text(&text).expect_err(&text).0;
            assert_eq!(
                got,
                format!("{PATH}: unknown variant, expected `digest` or `off` at line 3, column 9")
            );
        }
    }

    /// M-C.T18 (P §8.1, F.12): `[[pin.rules]]` entries become validated
    /// specs carrying their file index.
    #[test]
    fn pin_rules_parse() {
        let text = "version = 1\n[pin]\nupdate = true\n\
                    [[pin.rules]]\nwhat = \"gitlab-ci:image\"\nwhose = \"third-party\"\nstyle = \"off\"\n\
                    [[pin.rules]]\nwhere = \"variable-part\"\nwhat = \"helm\"\nupdate = true\n\
                    update-major = false\nmin-age-days = 3\nrelease-age-unknown = \"block\"\n\
                    release-age-releases = false\nrelease-age-undated = \"commit-date\"\n";
        let want = vec![
            PinRuleSpec {
                what: What::parse("gitlab-ci:image"),
                where_: None,
                whose: Some(Whose::ThirdParty),
                set: Settings {
                    style: Some(Style::Off),
                    ..Settings::NONE
                },
                index: 0,
                label: None,
            },
            PinRuleSpec {
                what: What::parse("helm"),
                where_: Some(Where::VariablePart),
                whose: None,
                set: Settings {
                    update: Some(true),
                    update_major: Some(false),
                    min_age_days: Some(3),
                    release_age_unknown: Some(AgePolicy::Block),
                    release_age_releases: Some(false),
                    release_age_undated: Some(Undated::CommitDate),
                    ..Settings::NONE
                },
                index: 1,
                label: None,
            },
        ];
        let got = parse_text(text).expect("valid rules");
        assert_eq!((got.update, got.rules), (Some(true), Some(want)));
    }

    #[test]
    fn repo_global_only_keys() {
        for (text, key) in [
            (
                "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n",
                "hosts",
            ),
            ("version = 1\nconcurrency = 4\n", "concurrency"),
            ("version = 1\n[limits]\ntag-list-pages = 5\n", "limits"),
            // O4 (D109) and L4: registry-derived; a repo `json` or
            // `gitlab-host` was an unknown field before K.
            ("version = 1\njson = true\n", "json"),
            ("version = 1\ngitlab-host = \"g.example\"\n", "gitlab-host"),
            (
                "version = 1\ngitlab-host = \"evil.example\"\n",
                "gitlab-host",
            ),
        ] {
            assert_eq!(
                parse_text(text),
                Err(Fatal(format!(
                    "{PATH}: `{key}` is a global-only key; it is not allowed in a repository config"
                ))),
                "{text}"
            );
        }
    }

    /// D124 (orchestrator decisions 12/14): the repository file's errors
    /// carry no source excerpt and no value from the file either.
    #[test]
    fn toml_errors_never_echo_the_line() {
        use crate::config::global::tests::has_position;
        const S: &str = "ghp_0123456789abcdef";
        let rows = [
            (
                format!("version = 1\n[pin]\nmin-age-days = \"{S}\"\n"),
                "invalid type: string, expected u32",
            ),
            (
                format!("version = 1\n[pin]\ntoken_env = \"{S}\"\n"),
                "unknown field `token_env`",
            ),
            (
                format!("version = 1\n[moved-tags]\nfloating = \"{S}\"\n"),
                "unknown variant, expected one of",
            ),
            (format!("version = 1\n[pin]\nupdate = \"{S}\n"), ""),
        ];
        for (text, want) in &rows {
            let m = parse_text(text).expect_err(text).0;
            assert!(!m.contains(S), "{text}: echoes the value: {m}");
            assert!(m.contains(want), "{text}: {m}");
            assert!(has_position(&m), "{text}: {m}");
            assert!(!m.contains('\n'), "{text}: {m}");
        }
        for text in [
            format!("version = \"{S}\"\n"),
            format!("version = 1\nconcurrency = \"{S}\"\n"),
        ] {
            let m = parse_text(&text).expect_err(&text).0;
            assert!(!m.contains(S), "{text}: echoes the value: {m}");
        }
    }

    /// L1 (D121): an unsupported version is reported before anything else.
    #[test]
    fn repo_version_is_checked_first() {
        assert_eq!(
            parse_text("version = 2\nconcurrency = 1\n"),
            Err(Fatal(format!("{PATH}: unsupported version (expected 1)")))
        );
    }

    fn group_text(text: &str) -> Result<Layer, Fatal> {
        parse_as(FileKind::Group, Path::new(PATH), text)
    }

    const PERSONAL: &str = "is a personal setting; it is not allowed in a {f} config \
                            (a repository cannot loosen its own gate; see README \"Remote reads\")";

    /// MG.T4 (D524; P §6.3, PD65, PT-G5; §F.5): ∀ first segment a global
    /// row holds and no group row does, a group file refuses it with its
    /// class text; a first segment no file row holds is serde's unknown
    /// field, never a class.
    #[test]
    fn group_file_refusals() {
        use pin_core::keys::KEYS;
        let first = |n: &'static str| n.split('.').next().unwrap_or(n);
        let group_row =
            |s: &str| (KEYS.iter()).any(|k| first(k.name) == s && k.layers.has(Layers::GROUP));
        let mut segments: Vec<&str> = KEYS
            .iter()
            .filter(|k| k.layers.has(Layers::GLOBAL))
            .map(|k| first(k.name))
            .filter(|s| !group_row(s))
            .collect();
        segments.sort_unstable();
        segments.dedup();
        for s in ["hosts", "limits", "repo-remote-reads", "send-followed-text"] {
            assert!(segments.contains(&s), "{s}: {segments:?}");
        }
        for s in ["trusted-groups", "group-config-in-ci", "json", "verbosity"] {
            assert!(segments.contains(&s), "{s}: {segments:?}");
        }
        for s in &segments {
            let class = match *s {
                "repo-remote-reads" => PERSONAL.replace("{f}", "group"),
                _ => "is a global-only key; it is not allowed in a group config".into(),
            };
            let text = format!("version = 1\n{s} = 0\n");
            let got = group_text(&text).expect_err(&text).0;
            assert_eq!(got, format!("{PATH}: `{s}` {class}"), "{text}");
        }
        assert_eq!(
            group_text("version = 1\n[hosts.\"g.example\"]\nkind = \"gitlab\"\n"),
            Err(Fatal(format!(
                "{PATH}: `hosts` is a global-only key; it is not allowed in a group config"
            )))
        );
        let got = group_text("version = 1\n[repo-remote-reads]\nmode = \"allow\"\n");
        let want = PERSONAL.replace("{f}", "group");
        assert_eq!(
            got,
            Err(Fatal(format!("{PATH}: `repo-remote-reads` {want}")))
        );
        // No file row: the typed parse's unknown field (review M3).
        for s in ["release_age", "debug", "config", "state"] {
            let text = format!("version = 1\n{s} = 1\n");
            let got = group_text(&text).expect_err(&text).0;
            assert!(
                got.contains(&format!("unknown field `{s}`")),
                "{text}: {got}"
            );
            assert!(!got.contains("global-only"), "{text}: {got}");
        }
        // Every repository key is a group key.
        let ok = "version = 1\n[pin]\nstyle = \"off\"\nown = [\"r.example/acme\"]\n\
                  [plugins.gitlab-ci]\nignore = []\napi-sources = true\n";
        assert!(group_text(ok).is_ok(), "{:?}", group_text(ok));
    }

    /// MG.T4 (PT-G14, P §11.6): a group file may set the two trust keys;
    /// its `trusted-registries` is validated like the global one and is
    /// present when set (`[]` included, D516).
    #[test]
    fn group_file_trust_keys() {
        let text =
            "version = 1\ntrusted-registries = [\"r.example/x\"]\ntrust-gitlab-registry = true\n";
        let l = group_text(text).expect("group trust keys");
        let want = value::registry_prefixes(name::TRUSTED_REGISTRIES, &strings(&["r.example/x"]));
        assert_eq!(Ok(l.trusted_registries), want);
        assert!(l.trusted_registries_set);
        assert_eq!(l.trust_gitlab_registry, Some(true));
        let l = group_text("version = 1\ntrusted-registries = []\n").expect("empty list");
        assert!(l.trusted_registries_set && l.trusted_registries.is_empty());
        assert_eq!(l.trust_gitlab_registry, None);
        let l = group_text("version = 1\n").expect("no keys");
        assert!(!l.trusted_registries_set);
        let got = group_text("version = 1\ntrusted-registries = [\"docker.io\"]\n");
        let got = got.expect_err("a whole public registry").0;
        assert!(
            got.starts_with(&format!("{PATH}: trusted-registries[0] would trust")),
            "{got}"
        );
    }

    /// MG.T4 (D524, §F.5): a repository file refuses the trust keys with
    /// the Trust text and `[repo-remote-reads]` with the Personal text.
    #[test]
    fn repo_file_trust_refusal() {
        let trust = "is not allowed in a repository config \
                     (a repository cannot mark destinations as trusted; see README \"Trust\")";
        for (text, key) in [
            (
                "version = 1\ntrusted-registries = [\"r.example/x\"]\n",
                "trusted-registries",
            ),
            (
                "version = 1\ntrusted-registries = []\n",
                "trusted-registries",
            ),
            (
                "version = 1\ntrust-gitlab-registry = true\n",
                "trust-gitlab-registry",
            ),
        ] {
            let want = format!("{PATH}: `{key}` {trust}");
            assert_eq!(parse_text(text), Err(Fatal(want)), "{text}");
        }
        let got = parse_text("version = 1\n[repo-remote-reads]\nmode = \"allow\"\n");
        let want = PERSONAL.replace("{f}", "repository");
        assert_eq!(
            got,
            Err(Fatal(format!("{PATH}: `repo-remote-reads` {want}")))
        );
    }

    /// MG.T4 (D593; P §11.6, V1e-1b §N (3)/(4)): a group file's `sources`
    /// local path is kept as `Local`; S27 stays the repository file's.
    #[test]
    fn group_file_local_source() {
        let text =
            "version = 1\n[plugins.gitlab-ci.sources]\n\"x/y\" = \"../../.config/glab-cli\"\n";
        let l = group_text(text).expect("a group local path");
        let local = SourceValue::Local("../../.config/glab-cli".into());
        let want = BTreeMap::from([("x/y".to_string(), ("x/y".to_string(), local))]);
        assert_eq!(l.sources, want);
        let want = format!("{PATH}: plugins.gitlab-ci.sources.\"x/y\": {S27_LOCAL_PATH}");
        assert_eq!(parse_text(text), Err(Fatal(want)));
    }

    /// M5, L4: the global-only keys are derived from the registry; no
    /// first segment mixes global-only keys and repository or group keys
    /// (MG.T4: the two trust keys are group keys, P §11.6).
    #[test]
    fn global_only_is_derived() {
        use pin_core::keys::{KEYS, Layers};
        use std::collections::BTreeSet;
        let first = |n: &'static str| n.split('.').next().unwrap_or(n);
        let file =
            |k: &pin_core::keys::Key| k.layers.has(Layers::REPO) || k.layers.has(Layers::GROUP);
        let g_only = |k: &pin_core::keys::Key| k.layers.has(Layers::GLOBAL) && !file(k);
        let got: BTreeSet<&str> = global_only().into_iter().collect();
        assert_eq!(
            got,
            BTreeSet::from([
                "concurrency",
                "gitlab-host",
                "group-config-in-ci",
                "hosts",
                "json",
                "limits",
                "repo-remote-reads",
                "send-followed-text",
                "trusted-groups",
                "verbosity",
                "summary"
            ])
        );
        let segments: BTreeSet<&str> = KEYS.iter().map(|k| first(k.name)).collect();
        assert!(segments.len() > 5, "{segments:?}");
        for s in segments {
            let under: Vec<_> = KEYS.iter().filter(|k| first(k.name) == s).collect();
            let n = under.iter().filter(|k| g_only(k)).count();
            assert!(
                n == 0 || n == under.len(),
                "`{s}` mixes global-only and other keys"
            );
            assert_eq!(got.contains(s), n > 0, "{s}");
        }
    }
}

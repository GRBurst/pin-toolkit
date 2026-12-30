//! Command line (spec §6.6): `pin-toolkit [OPTIONS] [PATHS]…`, one
//! subcommand per known plugin, `plugins`, `config show`, `state export`
//! and `state prune` (P §9.10); `argv[0]` aliases
//! `pin-<plugin>` and `pin-ci` (D33) insert the subcommand.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::{ArgAction, Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use pin_core::keys::{self, Dflt, Kind};
use pin_core::plugin::ImagePaths;
use pin_core::policy::remote_gate::GateMode;
use pin_core::policy::{Settings, Style, What, Where, Whose};

use crate::config::repo;
use crate::config::{Fatal, Layer, PinRuleSpec, Verbosity, id_list, value};
use crate::export::Format;
use crate::known::{ALIASES, KNOWN};

// No `args_conflicts_with_subcommands` (PR-H1): with it, clap stops
// recognising a subcommand after any global flag. Without it a subcommand
// is recognised only before the first path: `[a.yml, gitlab-ci, b.yml]`
// are three paths.
/// Pin CI references to immutable ids.
#[derive(Debug, Parser)]
#[command(name = "pin-toolkit", version)]
pub struct Cli {
    #[command(flatten)]
    pub opts: Opts,
    /// Files or directories (default: the current directory; with
    /// --repo-root: the git root)
    pub paths: Vec<PathBuf>,
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Run only the gitlab-ci plugin
    #[command(name = "gitlab-ci")]
    GitlabCi { paths: Vec<PathBuf> },
    /// Run only the helm plugin
    Helm { paths: Vec<PathBuf> },
    /// Run only the github-actions plugin
    #[command(name = "github-actions")]
    GithubActions { paths: Vec<PathBuf> },
    /// List compiled-in plugins, their kinds and enable state
    Plugins,
    /// Inspect the effective configuration
    Config {
        #[command(subcommand)]
        cmd: ConfigCmd,
    },
    /// Move remembered remote-read answers into the configuration (see
    /// README "Remote reads")
    State {
        #[command(subcommand)]
        cmd: StateCmd,
    },
}

#[derive(Debug, Subcommand)]
pub enum StateCmd {
    /// Print the remembered answers not in the global config as config
    /// entries (see README "Remote reads")
    Export {
        /// toml (blocks to append to the global config) or nix (a Home
        /// Manager module); default nix when Home Manager manages the
        /// global config, else toml (see README "Remote reads")
        // Text, checked in `parse`: clap would quote a bad value (D275).
        #[arg(long, value_name = "FORMAT")]
        format: Option<String>,
        /// Print every remembered answer, also those already in the
        /// configuration (see README "Remote reads")
        #[arg(long)]
        all: bool,
    },
    /// Remove the remembered answers the global config already holds (see
    /// README "Remote reads")
    Prune,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCmd {
    /// Print every effective setting as `key = value`, one per line
    Show {
        /// Append `# <origin>` (default, global, repo, env or cli) to each
        /// line
        #[arg(long)]
        origin: bool,
    },
    /// Validate one config file offline (no env or CLI layers); prints
    /// `FILE: ok`
    Check {
        /// FILE is a global config file
        #[arg(long, conflicts_with = "repo")]
        global: bool,
        /// FILE is a repository config file (the default)
        #[arg(long)]
        repo: bool,
        file: PathBuf,
    },
    /// Print the JSON Schema of a config file (offline)
    Schema {
        /// The global config file's schema
        #[arg(long, conflicts_with = "repo")]
        global: bool,
        /// The repository config file's schema (the default)
        #[arg(long)]
        repo: bool,
    },
}

/// The §6.6 options; each is one config field (or a CLI-only switch).
/// Bool flags are presence-only (T-D8), some in `--x`/`--no-x` pairs
/// (D113). No doc comments: [`command`] sets every help line from
/// `keys::KEYS` (D112).
#[derive(Debug, Args)]
pub struct Opts {
    #[arg(long, global = true)]
    pub dry_run: bool,
    #[arg(long, global = true)]
    pub check: bool,
    #[arg(long, global = true, overrides_with = "no_json")]
    pub json: bool,
    #[arg(long, global = true, overrides_with = "json")]
    pub no_json: bool,
    #[arg(long, global = true, overrides_with = "no_update")]
    pub update: bool,
    #[arg(long, global = true, overrides_with = "update")]
    pub no_update: bool,
    #[arg(long, global = true, overrides_with = "no_update_major")]
    pub update_major: bool,
    #[arg(long, global = true, overrides_with = "update_major")]
    pub no_update_major: bool,
    #[arg(long, global = true, overrides_with = "no_own_path_api")]
    pub own_path_api: bool,
    #[arg(long, global = true, overrides_with = "own_path_api")]
    pub no_own_path_api: bool,
    // P §9.6, §9.9, §11.5 (PD64): pairs, last wins.
    #[arg(long, global = true, overrides_with = "no_follow")]
    pub follow: bool,
    #[arg(long, global = true, overrides_with = "follow")]
    pub no_follow: bool,
    #[arg(long, global = true, overrides_with = "no_api_includes")]
    pub api_includes: bool,
    #[arg(long, global = true, overrides_with = "api_includes")]
    pub no_api_includes: bool,
    #[arg(long, global = true, overrides_with = "no_api_sources")]
    pub api_sources: bool,
    #[arg(long, global = true, overrides_with = "api_sources")]
    pub no_api_sources: bool,
    #[arg(long, global = true, overrides_with = "no_check_upstream")]
    pub check_upstream: bool,
    #[arg(long, global = true, overrides_with = "check_upstream")]
    pub no_check_upstream: bool,
    #[arg(long, global = true, overrides_with = "no_send_followed_text")]
    pub send_followed_text: bool,
    #[arg(long, global = true, overrides_with = "send_followed_text")]
    pub no_send_followed_text: bool,
    // PD44, D522.
    #[arg(long, global = true, overrides_with = "no_group_config_in_ci")]
    pub group_config_in_ci: bool,
    #[arg(long, global = true, overrides_with = "group_config_in_ci")]
    pub no_group_config_in_ci: bool,
    // `repo-remote-reads.mode` (P §9.10): text, checked in [`layer`]: clap
    // would quote a bad value in its error (D275, security review L1).
    #[arg(long, global = true, value_name = "MODE")]
    pub repo_remote_reads: Option<String>,
    // The numeric flags are text, parsed in [`layer`]: clap would quote
    // a bad value in its error (decision 20, security review L1).
    #[arg(long, global = true, value_name = "N")]
    pub min_age_days: Option<String>,
    #[arg(short = 'v', long, global = true)]
    pub verbose: bool,
    #[arg(short = 'q', long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    #[arg(long, global = true, overrides_with = "no_summary")]
    pub summary: bool,
    #[arg(long, global = true, overrides_with = "summary")]
    pub no_summary: bool,
    #[arg(long, global = true)]
    pub accept_moved: bool,
    #[arg(long, global = true, value_name = "N")]
    pub concurrency: Option<String>,
    #[arg(long, global = true, value_name = "N")]
    pub tag_list_pages: Option<String>,
    #[arg(long, global = true, value_name = "N")]
    pub tag_list_mib: Option<String>,
    #[arg(long, global = true, value_name = "N")]
    pub response_mib: Option<String>,
    #[arg(long, global = true, value_name = "N")]
    pub project_units: Option<String>,
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub only: Option<Vec<String>>,
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub skip: Option<Vec<String>>,
    // Text, parsed in [`layer`]: clap would quote a bad value (D199).
    #[arg(long = "pin", global = true, value_name = "[SELECTOR=]STYLE")]
    pub pin: Vec<String>,
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,
    // PD44, D522: the global config file, read by `config::global_source`.
    #[arg(long, global = true, value_name = "FILE")]
    pub global_config: Option<PathBuf>,
    #[arg(long, global = true)]
    pub no_config: bool,
    #[arg(long, global = true)]
    pub repo_root: bool,
    #[arg(long, global = true, overrides_with = "no_gitignore")]
    pub gitignore: bool,
    #[arg(long, global = true, overrides_with = "gitignore")]
    pub no_gitignore: bool,
    #[arg(long, global = true, overrides_with = "no_strict_resolution")]
    pub strict_resolution: bool,
    #[arg(long, global = true, overrides_with = "strict_resolution")]
    pub no_strict_resolution: bool,
    #[arg(long, global = true, value_name = "PATH")]
    pub image_path: Vec<String>,
    #[arg(long, global = true, value_name = "H")]
    pub gitlab_host: Option<String>,
    // Text, checked in [`layer`]: clap would quote a bad value (D199).
    #[arg(long, global = true, value_name = "ENTRY")]
    pub trusted_registry: Vec<String>,
    #[arg(long, global = true)]
    pub debug: bool,
    #[arg(long, global = true, overrides_with = "no_variables")]
    pub variables: bool,
    #[arg(long, global = true, overrides_with = "variables")]
    pub no_variables: bool,
}

/// What a run does: every enabled plugin, one plugin, the plugin listing,
/// or `config show` (`origin`: with `--origin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    All,
    Plugin(&'static str),
    Plugins,
    Config {
        origin: bool,
    },
    /// `config check`; the file is [`Cli::check_file`].
    ConfigCheck {
        global: bool,
    },
    /// `config schema` (`global`: `--global`, else the repo file's).
    ConfigSchema {
        global: bool,
    },
    /// `state export` (`format`: `--format`, `None` = by the global
    /// config; `all`: `--all`).
    StateExport {
        format: Option<Format>,
        all: bool,
    },
    /// `state prune`.
    StatePrune,
}

impl Cli {
    /// The paths of the run: the subcommand's, else the top-level ones.
    pub fn paths(&self) -> &[PathBuf] {
        match &self.cmd {
            Some(Cmd::GitlabCi { paths })
            | Some(Cmd::Helm { paths })
            | Some(Cmd::GithubActions { paths }) => paths,
            Some(Cmd::Plugins) | Some(Cmd::Config { .. }) | Some(Cmd::State { .. }) | None => {
                &self.paths
            }
        }
    }

    fn mode(&self) -> Result<Mode, clap::Error> {
        Ok(match &self.cmd {
            None => Mode::All,
            Some(Cmd::GitlabCi { .. }) => Mode::Plugin("gitlab-ci"),
            Some(Cmd::Helm { .. }) => Mode::Plugin("helm"),
            Some(Cmd::GithubActions { .. }) => Mode::Plugin("github-actions"),
            Some(Cmd::Plugins) => Mode::Plugins,
            Some(Cmd::Config {
                cmd: ConfigCmd::Show { origin },
            }) => Mode::Config { origin: *origin },
            Some(Cmd::Config {
                cmd: ConfigCmd::Check { global, .. },
            }) => Mode::ConfigCheck { global: *global },
            Some(Cmd::Config {
                cmd: ConfigCmd::Schema { global, .. },
            }) => Mode::ConfigSchema { global: *global },
            Some(Cmd::State {
                cmd: StateCmd::Export { format, all },
            }) => Mode::StateExport {
                format: export_format(format.as_deref())?,
                all: *all,
            },
            Some(Cmd::State {
                cmd: StateCmd::Prune,
            }) => Mode::StatePrune,
        })
    }

    /// The FILE of `config check`.
    pub fn check_file(&self) -> Option<&Path> {
        match &self.cmd {
            Some(Cmd::Config {
                cmd: ConfigCmd::Check { file, .. },
            }) => Some(file),
            _ => None,
        }
    }
}

/// `argv[0]` dispatch (T-D9): when the program name (basename, minus
/// `.exe`) is an alias (`pin-ci`) or `pin-<id>` for a known plugin id,
/// insert the plugin subcommand after it.
pub fn dispatch_argv0(mut args: Vec<OsString>) -> Vec<OsString> {
    let Some(name) = args
        .first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|n| n.to_str())
    else {
        return args;
    };
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let id = ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map(|(_, id)| *id)
        .or_else(|| {
            let id = name.strip_prefix("pin-")?;
            KNOWN.iter().find(|k| k.id == id).map(|k| k.id)
        });
    if let Some(id) = id {
        args.insert(1, id.into());
    }
    args
}

/// The `--help` epilogue (D123): the credential model (plan-review H2:
/// run.rs `GitlabEnv::auth_source`, `REGISTRY_VARS`, oci/registry.rs;
/// README "Multi-registry support").
pub const SECURITY_NOTICE: &str = "\
Security: GitLab tokens go only to their own host: GITLAB_TOKEN to the primary GitLab host,
CI_JOB_TOKEN only to CI_SERVER_HOST, a [hosts] token-env only to the host it is bound to.
Registry logins go only to the host they are stored for (and to the https token service
that host names): Docker/Podman credential files (REGISTRY_AUTH_FILE, config.json,
containers auth.json) and their helpers (credHelpers, credsStore),
DOCKERHUB_USER/DOCKERHUB_TOKEN to Docker Hub, GITHUB_TOKEN to ghcr.io.
Every other host is queried anonymously; a repository config can name hosts to query
but never binds a credential to them.
See https://github.com/GRBurst/pin-toolkit#security";

/// The clap command with the registry's help lines (D112): `mut_arg`
/// panics on a flag in `keys::KEYS` that `Opts` lacks.
pub fn command() -> clap::Command {
    let mut c = Cli::command()
        .bin_name("pin-toolkit")
        .after_help(SECURITY_NOTICE);
    for k in keys::KEYS {
        for (i, f) in k.flags.iter().enumerate() {
            c = c.mut_arg(arg_id(f), |a| {
                let repeatable = matches!(a.get_action(), ArgAction::Append);
                let sets_one = matches!(a.get_action(), ArgAction::SetTrue) && k.kind != Kind::Bool;
                a.help(help_line(k, i, repeatable, sets_one))
                    .long_help(None)
            });
        }
    }
    c
}

/// The clap id of `--x-y`: `x_y`.
fn arg_id(flag: &str) -> String {
    flag.trim_start_matches('-').replace('-', "_")
}

/// The help of `k.flags[i]`: `i = 0`: "{doc} (repeatable, {min}..={max},
/// default {d}; `{name}`, {env})", each part only where it applies;
/// `i = 1` (the `--no-x` of a pair): "Turn off --x (`{name}` = false)".
/// A presence flag that sets one value of a non-bool key (`--verbose`)
/// states no default (decision 18: not "default default").
fn help_line(k: &keys::Key, i: usize, repeatable: bool, sets_one: bool) -> String {
    if sets_one {
        // D229: the value the flag sets is the flag's name.
        let leaf = k.flags[i].trim_start_matches('-');
        let env = k.env.unwrap_or_default();
        return format!("{}. Set `{}` = \"{leaf}\" ({env})", k.doc, k.name);
    }
    if i > 0 {
        return format!("Turn off {} (`{}` = false)", k.flags[0], k.name);
    }
    let mut what: Vec<String> = Vec::new();
    if repeatable {
        what.push("repeatable".to_string());
    }
    if let Kind::Int { min, max } = k.kind {
        what.push(format!("{min}..={max}"));
    }
    let default = shown_default(k.default).filter(|_| !sets_one);
    what.extend(default.map(|d| format!("default {d}")));
    let mut src = vec![format!("`{}`", k.name)];
    src.extend(k.env.map(str::to_string));
    let src = src.join(", ");
    if what.is_empty() {
        format!("{} ({src})", k.doc)
    } else {
        format!("{} ({}; {src})", k.doc, what.join(", "))
    }
}

/// A default the help can state (`None`: an empty list or unset).
fn shown_default(d: Dflt) -> Option<String> {
    match d {
        Dflt::Bool(b) => Some(b.to_string()),
        Dflt::Int(n) => Some(n.to_string()),
        Dflt::Str(s) | Dflt::Doc(s) => Some(s.to_string()),
        Dflt::Empty | Dflt::Unset => None,
    }
}

/// Parse `args` (`argv[0]` first, after [`dispatch_argv0`]). Usage and
/// help always say `pin-toolkit`: after an alias dispatch, `pin-ci
/// gitlab-ci …` would not work as shown (review-2 L4).
pub fn parse(args: &[OsString]) -> Result<(Cli, Mode), clap::Error> {
    let matches = command().try_get_matches_from(args)?;
    let cli = Cli::from_arg_matches(&matches)?;
    let mode = cli.mode()?;
    Ok((cli, mode))
}

/// `state export --format` as a [`Format`]; a usage error that names the
/// flag and the two words, never the value (D275).
fn export_format(v: Option<&str>) -> Result<Option<Format>, clap::Error> {
    match v {
        None => Ok(None),
        Some("toml") => Ok(Some(Format::Toml)),
        Some("nix") => Ok(Some(Format::Nix)),
        Some(_) => Err(clap::Error::raw(
            clap::error::ErrorKind::InvalidValue,
            "--format: expected toml or nix\n",
        )),
    }
}

/// A `--x`/`--no-x` pair (D113; clap's `overrides_with` keeps only the
/// last of the two): `Some(true)`, `Some(false)` or unset.
fn pair(on: bool, off: bool) -> Option<bool> {
    if on { Some(true) } else { off.then_some(false) }
}

/// The CLI layer: presence flags → `Some(true)`, absent → `None`;
/// `--only`/`--skip` per [`id_list`]; `--pin`,
/// `--trusted-registry` and `--gitlab-host` validated. `--config`/`--no-config` select
/// the repo file and are no layer fields.
pub fn layer(cli: &Cli) -> Result<Layer, Fatal> {
    let o = &cli.opts;
    let flag = |b: bool| b.then_some(true);
    if let Some(h) = &o.gitlab_host {
        value::host("--gitlab-host", h).map_err(Fatal)?;
    }
    let mut layer = Layer {
        update: pair(o.update, o.no_update),
        update_major: pair(o.update_major, o.no_update_major),
        own_path_api: pair(o.own_path_api, o.no_own_path_api),
        follow: pair(o.follow, o.no_follow),
        api_includes: pair(o.api_includes, o.no_api_includes),
        api_sources: pair(o.api_sources, o.no_api_sources),
        check_upstream: pair(o.check_upstream, o.no_check_upstream),
        send_followed_text: pair(o.send_followed_text, o.no_send_followed_text),
        group_config_in_ci: pair(o.group_config_in_ci, o.no_group_config_in_ci),
        repo_remote_reads: gate_mode(&o.repo_remote_reads)?,
        min_age_days: int_flag("--min-age-days", &o.min_age_days)?,
        accept_moved: flag(o.accept_moved),
        concurrency: int_flag("--concurrency", &o.concurrency)?,
        tag_list_pages: int_flag("--tag-list-pages", &o.tag_list_pages)?,
        tag_list_mib: int_flag("--tag-list-mib", &o.tag_list_mib)?,
        response_mib: int_flag("--response-mib", &o.response_mib)?,
        project_units: int_flag("--project-units", &o.project_units)?,
        gitignore: pair(o.gitignore, o.no_gitignore),
        strict_resolution: pair(o.strict_resolution, o.no_strict_resolution),
        variables: pair(o.variables, o.no_variables),
        json: pair(o.json, o.no_json),
        debug: flag(o.debug),
        summary: pair(o.summary, o.no_summary),
        verbosity: if o.quiet {
            Some(Verbosity::Quiet)
        } else {
            o.verbose.then_some(Verbosity::Verbose)
        },
        dry_run: flag(o.dry_run),
        check: flag(o.check),
        only: o
            .only
            .as_ref()
            .and_then(|v| id_list(v.iter().map(String::as_str))),
        skip: o
            .skip
            .as_ref()
            .and_then(|v| id_list(v.iter().map(String::as_str))),
        gitlab_host: o.gitlab_host.clone(),
        trusted_registries: value::registry_prefixes("--trusted-registry", &o.trusted_registry)
            .map_err(Fatal)?,
        ..Layer::default()
    };
    if !o.image_path.is_empty() {
        let parsed = ImagePaths::parse_all(o.image_path.iter().map(String::as_str))
            .map_err(|e| Fatal(format!("--image-path: {e}")))?;
        let pl = layer.plugins.entry("gitlab-ci".into()).or_default();
        pl.image_paths = o.image_path.clone();
        pl.image_paths_parsed = parsed;
    }
    pin_flags(&mut layer, &o.pin)?;
    Ok(layer)
}

/// A numeric flag's text as a decimal integer within the registry bounds
/// of the key that owns `flag`, with the env family's message (never the
/// value; decision 20, security review L1).
fn int_flag<T: TryFrom<u64>>(flag: &str, v: &Option<String>) -> Result<Option<T>, Fatal> {
    let Some(v) = v else {
        return Ok(None);
    };
    let (min, max) = match keys::KEYS.iter().find(|k| k.flags.contains(&flag)) {
        Some(keys::Key {
            kind: Kind::Int { min, max },
            ..
        }) => (*min, *max),
        _ => unreachable!("{flag} is a registry integer flag"),
    };
    let n = value::parse_int(flag, v, min, max).map_err(Fatal)?;
    T::try_from(n)
        .map(Some)
        .map_err(|_| Fatal(format!("{flag}: expected an integer from {min} to {max}")))
}

/// `--repo-remote-reads` as one of [`GateMode::NAMES`], with the env
/// twin's message: the flag and the words, never the value (D275).
fn gate_mode(v: &Option<String>) -> Result<Option<GateMode>, Fatal> {
    let Some(v) = v else {
        return Ok(None);
    };
    GateMode::parse(v).map(Some).ok_or_else(|| {
        Fatal("--repo-remote-reads: expected allow, ask, ask-once or deny".to_string())
    })
}

/// The `--pin` form error; never the value (D199, review H3).
const PIN_FORM: &str = "--pin expects [SELECTOR=]STYLE (tokens <plugin>[:<kind>], \
                        literal|variable|variable-part, own|third-party; style digest|off)";

/// The selectors of one `--pin` value: what, where, whose.
type Selectors = (Option<What>, Option<Where>, Option<Whose>);

/// One `--pin` value (F.14): `style` for every reference (`selector`
/// `None`) or for the references the selectors match; `raw` as given.
#[derive(Debug, Clone, PartialEq)]
pub struct PinArg {
    pub style: Style,
    pub selector: Option<Selectors>,
    pub raw: String,
}

impl PinArg {
    /// The label of the rule this value sets (D188).
    fn label(&self) -> String {
        format!("--pin {}", self.raw)
    }
}

/// `[SELECTOR=]STYLE` (P §8.8): split at the last `=`; the selector's
/// `+`-separated tokens each set one dimension, told apart by value.
fn parse_pin(v: &str) -> Result<PinArg, Fatal> {
    let bad = || Fatal(PIN_FORM.into());
    let (selector, style) = match v.rsplit_once('=') {
        Some((selector, style)) => (Some(selector), style),
        None => (None, v),
    };
    let style = Style::parse(style).ok_or_else(bad)?;
    let selector = selector.map(|s| selectors(s).ok_or_else(bad)).transpose()?;
    Ok(PinArg {
        style,
        selector,
        raw: v.to_string(),
    })
}

/// The tokens of `s`: `literal|variable|variable-part` (where),
/// `own|third-party` (whose), else a known `<plugin>[:<kind>]` (what);
/// `None` for an empty or unknown token or a dimension given twice.
fn selectors(s: &str) -> Option<Selectors> {
    let (mut what, mut where_, mut whose) = (None, None, None);
    for t in s.split('+') {
        let first = if let Some(w) = Where::parse(t) {
            where_.replace(w).is_none()
        } else if let Some(w) = Whose::parse(t) {
            whose.replace(w).is_none()
        } else {
            what.replace(repo::what(t).ok()?).is_none()
        };
        if !first {
            return None;
        }
    }
    Some((what, where_, whose))
}

/// The `--pin` flags into `layer` (D188, D199): a value without selector
/// sets `style` (the last one wins), one with selectors adds a rule at its
/// position among the flags; each labelled `--pin {arg}`.
fn pin_flags(layer: &mut Layer, values: &[String]) -> Result<(), Fatal> {
    for (i, v) in values.iter().enumerate() {
        let arg = parse_pin(v)?;
        let label = Some(arg.label());
        let Some((what, where_, whose)) = arg.selector else {
            layer.style = Some(arg.style);
            layer.style_label = label;
            continue;
        };
        layer.rules.get_or_insert_with(Vec::new).push(PinRuleSpec {
            what,
            where_,
            whose,
            set: Settings {
                style: Some(arg.style),
                ..Settings::NONE
            },
            index: u16::try_from(i).unwrap_or(u16::MAX),
            label,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PluginLayer;

    fn help_of(c: &clap::Command, id: &str) -> String {
        let a = c
            .get_arguments()
            .find(|a| a.get_id() == id)
            .unwrap_or_else(|| panic!("no arg {id}"));
        a.get_help().map(|h| h.to_string()).unwrap_or_default()
    }

    /// D112: each flag's help states the registry default and key name.
    #[test]
    fn help_states_registry_defaults() {
        let c = command();
        let mut n = 0;
        for k in keys::KEYS {
            let (Some(f), Some(d)) = (k.flags.first(), shown_default(k.default)) else {
                continue;
            };
            let h = help_of(&c, &arg_id(f));
            let arg = c.get_arguments().find(|a| a.get_id() == arg_id(f).as_str());
            let action = arg.map(|a| a.get_action().clone());
            if matches!(action, Some(ArgAction::SetTrue)) && k.kind != Kind::Bool {
                // Decision 18: `--verbose` sets `verbosity`, no default.
                assert!(!h.contains("default"), "{f}: {h}");
                assert!(h.contains(&format!("`{}`", k.name)), "{f}: {h}");
                continue;
            }
            assert!(h.contains(&format!("default {d}")), "{f}: {h}");
            assert!(h.contains(&format!("`{}`", k.name)), "{f}: {h}");
            n += 1;
        }
        assert!(n >= 10, "vacuous: {n} args");
        // T15: the `--quiet` arm names the value it sets.
        let q = help_of(&c, "quiet");
        assert!(q.contains("`verbosity`") && q.contains("\"quiet\""), "{q}");
    }

    /// Orchestrator T13 decision: the help states the registry bound of an
    /// integer key and marks every repeatable (`Append`) flag.
    #[test]
    fn help_states_bounds_and_repeatable() {
        let c = command();
        let mut bounds = 0;
        for k in keys::KEYS {
            let (Some(f), keys::Kind::Int { min, max }) = (k.flags.first(), k.kind) else {
                continue;
            };
            let h = help_of(&c, &arg_id(f));
            assert!(h.contains(&format!("{min}..={max}")), "{f}: {h}");
            bounds += 1;
        }
        let mut repeatable = 0;
        for a in c.get_arguments().filter(|a| a.get_long().is_some()) {
            let h = a.get_help().map(|h| h.to_string()).unwrap_or_default();
            let append = matches!(a.get_action(), clap::ArgAction::Append);
            assert_eq!(h.contains("repeatable"), append, "{:?}: {h}", a.get_id());
            repeatable += usize::from(append);
        }
        assert!(
            bounds >= 4 && repeatable >= 2,
            "vacuous: {bounds}, {repeatable}"
        );
    }

    /// §D.4 #15, literal criterion (review H2).
    #[test]
    fn response_mib_help_says_default_32() {
        let h = help_of(&command(), "response_mib");
        assert!(h.contains("default 32") && !h.contains("default 8"), "{h}");
    }

    /// Both directions: every long arg is a registry flag (`mut_arg` panics
    /// on the other direction).
    #[test]
    fn every_global_arg_is_registered() {
        let c = command();
        let mut n = 0;
        for a in c.get_arguments() {
            let Some(long) = a.get_long() else { continue };
            if ["help", "version"].contains(&long) {
                continue;
            }
            let flag = format!("--{long}");
            assert!(
                keys::KEYS.iter().any(|k| k.flags.contains(&flag.as_str())),
                "{flag} is not in keys::KEYS"
            );
            n += 1;
        }
        assert!(n >= 20, "vacuous: {n} args");
    }

    /// Plan-review N3: `mut_arg` re-pushes args; the help keeps the
    /// declaration order.
    #[test]
    fn help_keeps_declaration_order() {
        let help = command().render_long_help().to_string();
        // Option header lines: `  -v, --verbose` or `      --json <N>`
        // (help text is indented further).
        let shown: Vec<&str> = help
            .lines()
            .filter(|l| l.len() - l.trim_start().len() <= 6 && l.trim_start().starts_with('-'))
            .filter_map(|l| l.split([' ', ',', '<', '=']).find(|w| w.starts_with("--")))
            .filter(|f| !["--help", "--version"].contains(f))
            .collect();
        let declared: Vec<String> = Cli::command()
            .get_arguments()
            .filter_map(|a| a.get_long())
            .filter(|l| !["help", "version"].contains(l))
            .map(|l| format!("--{l}"))
            .collect();
        assert!(declared.len() >= 20, "vacuous: {declared:?}");
        assert_eq!(shown, declared, "{help}");
    }

    /// D123: the help ends with the credential notice.
    #[test]
    fn help_ends_with_security_notice() {
        let help = command().render_long_help().to_string();
        assert!(SECURITY_NOTICE.contains("#security"), "{SECURITY_NOTICE}");
        assert!(help.trim_end().ends_with(SECURITY_NOTICE), "{help}");
        // Decision 20 (security review N1): the Bearer token flow.
        let words = SECURITY_NOTICE
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let bearer = "Registry logins go only to the host they are stored for \
                      (and to the https token service that host names):";
        assert!(words.contains(bearer), "{SECURITY_NOTICE}");
    }

    /// P §12.1 (M-R.T34): `--repo-remote-reads` and `state` name README
    /// "Remote reads" (the `state` help is checked by `state_help_names_readme`).
    #[test]
    fn help_names_remote_reads() {
        let named = |text: &str| text.contains("README \"Remote reads\"");
        let flag = help_of(&command(), "repo_remote_reads");
        assert!(named(&flag), "{flag}");
        let top = command();
        let state = top
            .get_subcommands()
            .find(|c| c.get_name() == "state")
            .expect("a state subcommand");
        let about = state
            .get_about()
            .map(ToString::to_string)
            .unwrap_or_default();
        assert!(named(&about), "{about}");
    }

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    fn parsed(v: &[&str]) -> (Cli, Mode) {
        let mut a = os(&["pin-toolkit"]);
        a.extend(os(v));
        parse(&a).unwrap_or_else(|e| panic!("{v:?}: {e}"))
    }

    fn paths(cli: &Cli) -> Vec<String> {
        cli.paths()
            .iter()
            .map(|p| p.display().to_string())
            .collect()
    }

    /// M-C.T20 (§G.6, D199): `[SELECTOR=]STYLE`, split at the last `=`,
    /// the tokens told apart by value; every bad form is the fixed
    /// `PIN_FORM` text, never the value.
    #[test]
    fn parse_pin_forms() {
        use Style::{Digest, Off};
        let what = |w: &str| What::parse(w);
        let ok: [(&str, Style, Option<Selectors>); 6] = [
            ("off", Off, None),
            ("digest", Digest, None),
            (
                "gitlab-ci:include=off",
                Off,
                Some((what("gitlab-ci:include"), None, None)),
            ),
            (
                "third-party+gitlab-ci=off",
                Off,
                Some((what("gitlab-ci"), None, Some(Whose::ThirdParty))),
            ),
            (
                "variable-part=digest",
                Digest,
                Some((None, Some(Where::VariablePart), None)),
            ),
            ("own=digest", Digest, Some((None, None, Some(Whose::Own)))),
        ];
        for (v, style, selector) in ok {
            let raw = v.to_string();
            let want = PinArg {
                style,
                selector,
                raw,
            };
            assert_eq!(parse_pin(v), Ok(want), "--pin {v}");
        }
        for v in [
            "own+third-party=off",
            "gitlab-ci+helm=off",
            "nope=off",
            "input-default=off",
            "recipe=off",
            "gitlab-ci:include=version",
            "=off",
            "gitlab-ci:include=",
            "own++gitlab-ci=off",
            "gitlab-ci:nokind=off",
            "Digest",
            "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
        ] {
            assert_eq!(parse_pin(v), Err(Fatal(PIN_FORM.into())), "--pin {v}");
        }
    }

    /// M-C.T20 (D188): a `--pin` without a selector sets `pin.style`, one
    /// with selectors is a rule at its position among the `--pin` flags;
    /// both are labelled `--pin {arg}` in the fold.
    #[test]
    fn pin_flags_layer_and_labels() {
        let (cli, _) = parsed(&[
            "--pin",
            "third-party=off",
            "--pin",
            "off",
            "--pin",
            "gitlab-ci:include=digest",
            "--update",
        ]);
        let l = layer(&cli).expect("valid --pin flags");
        assert_eq!(l.style, Some(Style::Off));
        let rules = l.rules.as_deref().unwrap_or_default();
        let got: Vec<(u16, Option<&str>)> = rules
            .iter()
            .map(|r| (r.index, r.label.as_deref()))
            .collect();
        let want = [
            (0, Some("--pin third-party=off")),
            (2, Some("--pin gitlab-ci:include=digest")),
        ];
        assert_eq!(got, want);
        let eff = crate::config::Effective::fold(&[Layer {
            origin: crate::config::Origin::Cli,
            ..l
        }]);
        type Key = (u16, u8, u8, u16);
        use crate::config::RANK_CLI;
        let labels: Vec<(Key, &str)> = eff
            .rules
            .iter()
            .map(|r| (r.key, r.label.as_str()))
            .collect();
        let want = [
            ((RANK_CLI, 0, 0, 0), "--pin off"),
            ((RANK_CLI, 1, 0, 0), "--pin third-party=off"),
            ((RANK_CLI, 1, 1, 2), "--pin gitlab-ci:include=digest"),
        ];
        assert_eq!(labels, want);
        assert_eq!(eff.rules[0].set.update, Some(true), "one base rule");
    }

    /// PD62, D229: `-q`/`--quiet` are presence-only and global; they
    /// conflict with `-v`; the help names the value they set.
    #[test]
    fn quiet_flag_parses() {
        for argv in [&["-q"][..], &["--quiet"], &["gitlab-ci", "-q", "a.yml"]] {
            assert!(parsed(argv).0.opts.quiet, "{argv:?}");
        }
        assert!(!parsed(&[]).0.opts.quiet);
        let c = command();
        let h = help_of(&c, "quiet");
        assert!(h.contains("`verbosity`") && h.contains("\"quiet\""), "{h}");
        assert!(!h.contains("Turn off"), "{h}");
    }

    /// M4b-3: `-v`/`--verbose` are presence-only and global; `-V` is still
    /// the version.
    #[test]
    fn verbose_flag_parses_short_and_long() {
        for argv in [&["-v"][..], &["--verbose"], &["gitlab-ci", "-v", "a.yml"]] {
            assert!(parsed(argv).0.opts.verbose, "{argv:?}");
        }
        assert!(!parsed(&[]).0.opts.verbose);
        let e = parse(&os(&["pin-toolkit", "-V"])).expect_err("-V prints the version");
        assert_eq!(e.kind(), clap::error::ErrorKind::DisplayVersion);
        assert!(e.to_string().starts_with("pin-toolkit "), "{e}");
    }

    /// The `[limits]` flags: the same bounds as the config keys.
    #[test]
    fn cli_limits_bounds() {
        let bad = |args: &[&str]| layer(&parsed(args).0);
        assert_eq!(
            bad(&["--tag-list-pages", "0"]),
            Err(Fatal(
                "--tag-list-pages: expected an integer from 1 to 100000".into()
            ))
        );
        assert_eq!(
            bad(&["--response-mib", "4097"]),
            Err(Fatal(
                "--response-mib: expected an integer from 1 to 4096".into()
            ))
        );
        assert!(bad(&["--tag-list-mib", "4096"]).is_ok());
        // O9 (D105): `--concurrency` 1..=256, 0 rejected.
        for v in ["0", "257"] {
            assert_eq!(
                bad(&["--concurrency", v]),
                Err(Fatal(
                    "--concurrency: expected an integer from 1 to 256".into()
                )),
                "{v}"
            );
        }
        for (v, n) in [("1", 1), ("256", 256)] {
            assert_eq!(bad(&["--concurrency", v]).unwrap().concurrency, Some(n));
        }
    }

    /// M4 (D113): every registry bool with a `--x`/`--no-x` pair: the last
    /// of the two wins, neither = unset.
    #[test]
    fn bool_flag_pairs_last_wins() {
        use pin_core::keys::{KEYS, Kind, name};
        let pairs: Vec<_> = KEYS
            .iter()
            .filter(|k| k.kind == Kind::Bool && k.flags.len() == 2)
            .collect();
        let names: Vec<&str> = pairs.iter().map(|k| k.name).collect();
        assert_eq!(
            names,
            [
                name::JSON,
                name::WALK_GITIGNORE,
                name::STRICT_RESOLUTION,
                name::GROUP_CONFIG_IN_CI,
                name::OWN_PATH_API,
                name::GITLAB_CI_API_INCLUDES,
                name::GITLAB_CI_API_SOURCES,
                name::GITLAB_CI_CHECK_UPSTREAM,
                name::SEND_FOLLOWED_TEXT,
                name::PIN_UPDATE,
                name::PIN_UPDATE_MAJOR,
                name::PLUGINS_FOLLOW,
                name::SUMMARY,
                name::VARIABLES,
            ]
        );
        for k in pairs {
            let get = |args: &[&str]| {
                let l = layer(&parsed(args).0).unwrap();
                match k.name {
                    name::JSON => l.json,
                    name::WALK_GITIGNORE => l.gitignore,
                    name::STRICT_RESOLUTION => l.strict_resolution,
                    name::OWN_PATH_API => l.own_path_api,
                    name::PIN_UPDATE => l.update,
                    name::PIN_UPDATE_MAJOR => l.update_major,
                    name::SUMMARY => l.summary,
                    name::VARIABLES => l.variables,
                    name::PLUGINS_FOLLOW => l.follow,
                    name::GITLAB_CI_API_INCLUDES => l.api_includes,
                    name::GITLAB_CI_API_SOURCES => l.api_sources,
                    name::GITLAB_CI_CHECK_UPSTREAM => l.check_upstream,
                    name::SEND_FOLLOWED_TEXT => l.send_followed_text,
                    name::GROUP_CONFIG_IN_CI => l.group_config_in_ci,
                    other => panic!("{other}: no layer field mapped"),
                }
            };
            let (x, no_x) = (k.flags[0], k.flags[1]);
            assert_eq!(get(&[x, no_x]), Some(false), "{x} {no_x}");
            assert_eq!(get(&[no_x, x]), Some(true), "{no_x} {x}");
            assert_eq!(get(&[x]), Some(true), "{x}");
            assert_eq!(get(&[no_x]), Some(false), "{no_x}");
            assert_eq!(get(&[]), None, "{}", k.name);
        }
    }

    /// MG.T6 (PD44, PD64, D522): `--group-config-in-ci`/`--no-…` map to
    /// the cli layer, the last one wins; `--global-config FILE` is parsed
    /// into `Opts::global_config` (read by `load_run`, no layer field).
    #[test]
    fn cli_group_flags() {
        let get = |args: &[&str]| layer(&parsed(args).0).unwrap().group_config_in_ci;
        let (on, off) = ("--group-config-in-ci", "--no-group-config-in-ci");
        assert_eq!(get(&[on]), Some(true));
        assert_eq!(get(&[off]), Some(false));
        assert_eq!(get(&[on, off]), Some(false));
        assert_eq!(get(&[off, on]), Some(true));
        assert_eq!(get(&[]), None);
        for args in [
            &["--global-config", "ci/global.toml"][..],
            &["config", "show", "--global-config", "ci/global.toml"],
        ] {
            let cli = parsed(args).0;
            assert_eq!(
                cli.opts.global_config,
                Some(PathBuf::from("ci/global.toml"))
            );
            assert_eq!(
                layer(&cli).unwrap(),
                layer(&parsed(&[]).0).unwrap(),
                "{args:?}"
            );
        }
        assert_eq!(parsed(&[]).0.opts.global_config, None);
    }

    /// V1d2a.T13 (D288, P l.2464): `--variables`/`--no-variables` is a
    /// pair; the last one wins, neither is unset.
    #[test]
    fn variables_flag_pair() {
        let get = |args: &[&str]| layer(&parsed(args).0).unwrap().variables;
        assert_eq!(get(&["--no-variables"]), Some(false));
        assert_eq!(get(&["--variables"]), Some(true));
        assert_eq!(get(&["--variables", "--no-variables"]), Some(false));
        assert_eq!(get(&["--no-variables", "--variables"]), Some(true));
        assert_eq!(get(&[]), None);
    }

    #[test]
    fn cli_flags_map_to_layer() {
        let (cli, _) = parsed(&[]);
        assert_eq!(layer(&cli), Ok(Layer::default()), "absent → None");
        assert!(cli.opts.config.is_none() && !cli.opts.no_config);

        let rows: Vec<(&[&str], Layer)> = vec![
            (
                &["--dry-run"],
                Layer {
                    dry_run: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--image-path", "c.*"],
                Layer {
                    plugins: [(
                        "gitlab-ci".to_string(),
                        PluginLayer {
                            image_paths: vec!["c.*".to_string()],
                            image_paths_parsed: ImagePaths::parse_all(["c.*"]).unwrap(),
                            ..PluginLayer::default()
                        },
                    )]
                    .into(),
                    ..Layer::default()
                },
            ),
            (
                &["--check"],
                Layer {
                    check: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--json"],
                Layer {
                    json: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--no-gitignore"],
                Layer {
                    gitignore: Some(false),
                    ..Layer::default()
                },
            ),
            (
                &["--update"],
                Layer {
                    update: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--update-major"],
                Layer {
                    update_major: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--min-age-days", "7"],
                Layer {
                    min_age_days: Some(7),
                    ..Layer::default()
                },
            ),
            (
                &["--concurrency", "3"],
                Layer {
                    concurrency: Some(3),
                    ..Layer::default()
                },
            ),
            (
                &["--only", "gitlab-ci,helm"],
                Layer {
                    only: Some(vec!["gitlab-ci".into(), "helm".into()]),
                    ..Layer::default()
                },
            ),
            (
                &["--skip", "helm"],
                Layer {
                    skip: Some(vec!["helm".into()]),
                    ..Layer::default()
                },
            ),
            // Review-2 N3/L1: items trimmed, empty items dropped, an empty
            // list is unset (the env rule).
            (
                &["--only", "gitlab-ci, helm", "--skip", " helm ,"],
                Layer {
                    only: Some(vec!["gitlab-ci".into(), "helm".into()]),
                    skip: Some(vec!["helm".into()]),
                    ..Layer::default()
                },
            ),
            (&["--only", ",", "--skip", " "], Layer::default()),
            (
                &[
                    "--tag-list-pages",
                    "2",
                    "--tag-list-mib",
                    "3",
                    "--response-mib",
                    "4",
                ],
                Layer {
                    tag_list_pages: Some(2),
                    tag_list_mib: Some(3),
                    response_mib: Some(4),
                    ..Layer::default()
                },
            ),
            (
                &["--gitlab-host", "gitlab.example.com"],
                Layer {
                    gitlab_host: Some("gitlab.example.com".into()),
                    ..Layer::default()
                },
            ),
            (
                &["-v"],
                Layer {
                    verbosity: Some(Verbosity::Verbose),
                    ..Layer::default()
                },
            ),
            (
                &["--quiet"],
                Layer {
                    verbosity: Some(Verbosity::Quiet),
                    ..Layer::default()
                },
            ),
            (
                &["--no-summary"],
                Layer {
                    summary: Some(false),
                    ..Layer::default()
                },
            ),
            (
                &["--no-summary", "--summary"],
                Layer {
                    summary: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["--verbose"],
                Layer {
                    verbosity: Some(Verbosity::Verbose),
                    ..Layer::default()
                },
            ),
            (
                &["--accept-moved"],
                Layer {
                    accept_moved: Some(true),
                    ..Layer::default()
                },
            ),
            (
                &["gitlab-ci", "--accept-moved", "a.yml"],
                Layer {
                    accept_moved: Some(true),
                    ..Layer::default()
                },
            ),
        ];
        for (args, want) in rows {
            assert_eq!(layer(&parsed(args).0), Ok(want), "{args:?}");
        }

        let (cli, _) = parsed(&["--config", "x.toml", "--no-config"]);
        assert_eq!(cli.opts.config, Some(PathBuf::from("x.toml")));
        assert!(cli.opts.no_config);
        assert_eq!(
            layer(&cli),
            Ok(Layer::default()),
            "meta options are no fields"
        );
        // M5a, D231: `--debug` is presence-only, global, and sets the
        // `debug` layer value (`Some(true)`, never `Some(false)`).
        for argv in [&["--debug"][..], &["gitlab-ci", "--debug"]] {
            let (cli, _) = parsed(argv);
            assert!(cli.opts.debug, "{argv:?}");
            assert_eq!(
                layer(&cli),
                Ok(Layer {
                    debug: Some(true),
                    ..Layer::default()
                }),
                "{argv:?}"
            );
        }
        assert!(!parsed(&[]).0.opts.debug);

        for h in [
            "https://gitlab.example.com",
            // Review-2 L6 (`pin_core::run::valid_gitlab_host`).
            "gitlab.com@evil.example",
            "gitlab.com\\x",
            "h#x",
            "h:",
            ":443",
            "h:1:2",
        ] {
            let (cli, _) = parsed(&["--gitlab-host", h]);
            assert_eq!(
                layer(&cli),
                Err(Fatal(
                    "--gitlab-host: invalid GitLab host (expected name[:port])".into()
                )),
                "{h}"
            );
        }
        let (cli, _) = parsed(&["--gitlab-host", "gitlab.example.com:8443"]);
        assert_eq!(
            layer(&cli).unwrap().gitlab_host.as_deref(),
            Some("gitlab.example.com:8443")
        );
    }

    #[test]
    fn paths_and_subcommands_parse() {
        let (cli, mode) = parsed(&["a.yml"]);
        assert_eq!((mode, paths(&cli)), (Mode::All, vec!["a.yml".into()]));

        let (cli, mode) = parsed(&["gitlab-ci", "a.yml"]);
        assert_eq!(
            (mode, paths(&cli)),
            (Mode::Plugin("gitlab-ci"), vec!["a.yml".into()])
        );

        let (cli, mode) = parsed(&["--check", "gitlab-ci", "--json", "a.yml"]);
        assert_eq!(
            (mode, paths(&cli)),
            (Mode::Plugin("gitlab-ci"), vec!["a.yml".into()])
        );
        assert!(
            cli.opts.check && cli.opts.json,
            "flags before and after the subcommand"
        );

        let (cli, mode) = parsed(&["--dry-run", "gitlab-ci"]);
        assert_eq!((mode, paths(&cli)), (Mode::Plugin("gitlab-ci"), vec![]));
        assert!(cli.opts.dry_run);

        let (cli, mode) = parsed(&["gitlab-ci", "a.yml", "--check"]);
        assert_eq!(
            (mode, paths(&cli)),
            (Mode::Plugin("gitlab-ci"), vec!["a.yml".into()])
        );
        assert!(cli.opts.check);

        let (cli, mode) = parsed(&["a.yml", "gitlab-ci", "b.yml"]);
        assert_eq!(
            (mode, paths(&cli)),
            (
                Mode::All,
                vec!["a.yml".into(), "gitlab-ci".into(), "b.yml".into()]
            ),
            "a subcommand only before the first path"
        );

        let (cli, mode) = parsed(&["plugins"]);
        assert_eq!((mode, paths(&cli)), (Mode::Plugins, vec![]));
        assert!(
            parse(&os(&["pin-toolkit", "plugins", "x"])).is_err(),
            "plugins takes no paths"
        );

        let (cli, mode) = parsed(&["./plugins"]);
        assert_eq!((mode, paths(&cli)), (Mode::All, vec!["./plugins".into()]));

        let (cli, mode) = parsed(&["helm"]);
        assert_eq!((mode, paths(&cli)), (Mode::Plugin("helm"), vec![]));
        let (_, mode) = parsed(&["github-actions"]);
        assert_eq!(mode, Mode::Plugin("github-actions"));
    }

    #[test]
    fn argv0_aliases() {
        let rest = ["--dry-run", "a.yml"];
        let with = |argv0: &str| {
            let mut a = os(&[argv0]);
            a.extend(os(&rest));
            dispatch_argv0(a)
        };
        for (argv0, inserted) in [
            ("pin-ci", Some("gitlab-ci")),
            ("/x/pin-gitlab-ci", Some("gitlab-ci")),
            ("pin-helm", Some("helm")),
            ("pin-github-actions", Some("github-actions")),
            ("pin-ci.exe", Some("gitlab-ci")),
            ("pin-toolkit", None),
            ("pin-foo", None),
            ("pin-ci.sh", None),
        ] {
            let mut want = os(&[argv0]);
            want.extend(inserted.map(OsString::from));
            want.extend(os(&rest));
            assert_eq!(with(argv0), want, "{argv0}");
        }
        assert_eq!(dispatch_argv0(vec![]), Vec::<OsString>::new());
    }

    /// Review-2 L4: usage and help after an alias dispatch name the command
    /// line that works (`pin-toolkit gitlab-ci …`), not `pin-ci gitlab-ci`.
    #[test]
    fn alias_usage_names_pin_toolkit() {
        for argv in [
            &["pin-ci", "--bogus"][..],
            &["/usr/bin/pin-gitlab-ci", "--bogus"],
            &["/x/pin-toolkit", "gitlab-ci", "--bogus"],
        ] {
            let e = parse(&dispatch_argv0(os(argv))).expect_err(argv[0]);
            let text = e.render().to_string();
            assert!(
                text.contains("Usage: pin-toolkit gitlab-ci [OPTIONS] [PATHS]..."),
                "{argv:?}: {text}"
            );
            assert!(!text.contains("pin-ci "), "{argv:?}: {text}");
        }
        let help = parse(&dispatch_argv0(os(&["pin-ci", "--help"]))).expect_err("help");
        let text = help.render().to_string();
        assert!(
            text.contains("Usage: pin-toolkit gitlab-ci [OPTIONS] [PATHS]..."),
            "{text}"
        );
    }

    #[test]
    fn config_show_mode_parses() {
        let (cli, mode) = parsed(&["config", "show"]);
        assert_eq!(
            (mode, paths(&cli)),
            (Mode::Config { origin: false }, vec![])
        );

        let (cli, mode) = parsed(&["config", "show", "--origin"]);
        assert_eq!((mode, paths(&cli)), (Mode::Config { origin: true }, vec![]));

        // Global options before and after the subcommand.
        let (cli, mode) = parsed(&["--json", "config", "show", "--update", "--origin"]);
        assert_eq!(mode, Mode::Config { origin: true });
        assert!(cli.opts.json && cli.opts.update);
        let (cli, mode) = parsed(&["--no-config", "config", "show"]);
        assert_eq!(mode, Mode::Config { origin: false });
        assert!(cli.opts.no_config);

        // `--only`/`--skip` parse (the run rejects them, like `plugins`).
        let (cli, mode) = parsed(&["config", "show", "--only", "gitlab-ci"]);
        assert_eq!(mode, Mode::Config { origin: false });
        assert_eq!(cli.opts.only, Some(vec!["gitlab-ci".to_string()]));
    }

    /// K.T17: `config schema` defaults to the repo file; `--global` and
    /// `--repo` conflict.
    #[test]
    fn config_schema_mode_parses() {
        let global = |argv: &[&str]| match parsed(argv).1 {
            Mode::ConfigSchema { global } => global,
            m => panic!("{argv:?}: {m:?}"),
        };
        assert!(!global(&["config", "schema"]));
        assert!(!global(&["config", "schema", "--repo"]));
        assert!(global(&["config", "schema", "--global"]));
        for argv in [
            &["config", "schema", "--global", "--repo"][..],
            &["config", "schema", "x"],
        ] {
            assert!(
                parse(&os(&[&["pin-toolkit"][..], argv].concat())).is_err(),
                "{argv:?}"
            );
        }
    }

    #[test]
    fn config_show_takes_show_and_no_paths() {
        for argv in [
            &["config"][..],
            &["config", "bogus"],
            &["config", "show", "x.yml"],
            &["config", "show", "--bogus"],
            &["--origin", "config", "show"],
        ] {
            let mut a = os(&["pin-toolkit"]);
            a.extend(os(argv));
            assert!(parse(&a).is_err(), "{argv:?}");
        }
    }

    /// Like `plugins`: a subcommand only before the first path, so a path
    /// named `config` needs `./config`.
    #[test]
    fn config_show_is_a_path_unless_first() {
        let (cli, mode) = parsed(&["./config"]);
        assert_eq!((mode, paths(&cli)), (Mode::All, vec!["./config".into()]));

        let (cli, mode) = parsed(&["a.yml", "config", "show"]);
        assert_eq!(
            (mode, paths(&cli)),
            (
                Mode::All,
                vec!["a.yml".into(), "config".into(), "show".into()]
            ),
            "a `config` after a path is a path"
        );

        let (cli, mode) = parsed(&["./config", "config", "show"]);
        assert_eq!(
            (mode, paths(&cli)),
            (
                Mode::All,
                vec!["./config".into(), "config".into(), "show".into()]
            )
        );
    }
}

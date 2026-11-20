//! Command line (spec §6.6): `pin-toolkit [OPTIONS] [PATHS]…`, one
//! subcommand per known plugin, `plugins`, `config show`; `argv[0]` aliases
//! `pin-<plugin>` and `pin-ci` (D33) insert the subcommand.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::{ArgAction, Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use pin_core::keys::{self, Dflt, Kind};
use pin_core::plugin::ImagePaths;

use crate::config::repo::{unknown_kind, unknown_plugin};
use crate::config::{Fatal, Layer, Verbosity, id_list, value};
use crate::known::{ALIASES, KNOWN, known};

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
    // The numeric flags are text, parsed in [`layer`]: clap would quote
    // a bad value in its error (decision 20, security review L1).
    #[arg(long, global = true, value_name = "N")]
    pub min_age_days: Option<String>,
    #[arg(short = 'v', long, global = true)]
    pub verbose: bool,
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
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub only: Option<Vec<String>>,
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub skip: Option<Vec<String>>,
    #[arg(long, global = true, value_name = "P:K=on|off")]
    pub kind: Vec<String>,
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,
    #[arg(long, global = true)]
    pub no_config: bool,
    #[arg(long, global = true)]
    pub repo_root: bool,
    #[arg(long, global = true, overrides_with = "no_gitignore")]
    pub gitignore: bool,
    #[arg(long, global = true, overrides_with = "gitignore")]
    pub no_gitignore: bool,
    #[arg(long, global = true, value_name = "PATH")]
    pub image_path: Vec<String>,
    #[arg(long, global = true, value_name = "H")]
    pub gitlab_host: Option<String>,
    #[arg(long, global = true)]
    pub debug: bool,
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
}

impl Cli {
    /// The paths of the run: the subcommand's, else the top-level ones.
    pub fn paths(&self) -> &[PathBuf] {
        match &self.cmd {
            Some(Cmd::GitlabCi { paths })
            | Some(Cmd::Helm { paths })
            | Some(Cmd::GithubActions { paths }) => paths,
            Some(Cmd::Plugins) | Some(Cmd::Config { .. }) | None => &self.paths,
        }
    }

    fn mode(&self) -> Mode {
        match self.cmd {
            None => Mode::All,
            Some(Cmd::GitlabCi { .. }) => Mode::Plugin("gitlab-ci"),
            Some(Cmd::Helm { .. }) => Mode::Plugin("helm"),
            Some(Cmd::GithubActions { .. }) => Mode::Plugin("github-actions"),
            Some(Cmd::Plugins) => Mode::Plugins,
            Some(Cmd::Config {
                cmd: ConfigCmd::Show { origin },
            }) => Mode::Config { origin },
            Some(Cmd::Config {
                cmd: ConfigCmd::Check { global, .. },
            }) => Mode::ConfigCheck { global },
            Some(Cmd::Config {
                cmd: ConfigCmd::Schema { global, .. },
            }) => Mode::ConfigSchema { global },
        }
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
    let mode = cli.mode();
    Ok((cli, mode))
}

/// A `--x`/`--no-x` pair (D113; clap's `overrides_with` keeps only the
/// last of the two): `Some(true)`, `Some(false)` or unset.
fn pair(on: bool, off: bool) -> Option<bool> {
    if on { Some(true) } else { off.then_some(false) }
}

/// The CLI layer: presence flags → `Some(true)`, absent → `None`;
/// `--only`/`--skip` per [`id_list`]; `--kind` and `--gitlab-host`
/// validated. `--config`/`--no-config` select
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
        min_age_days: int_flag("--min-age-days", &o.min_age_days)?,
        accept_moved: flag(o.accept_moved),
        concurrency: int_flag("--concurrency", &o.concurrency)?,
        tag_list_pages: int_flag("--tag-list-pages", &o.tag_list_pages)?,
        tag_list_mib: int_flag("--tag-list-mib", &o.tag_list_mib)?,
        response_mib: int_flag("--response-mib", &o.response_mib)?,
        gitignore: pair(o.gitignore, o.no_gitignore),
        json: pair(o.json, o.no_json),
        verbosity: o.verbose.then_some(Verbosity::Verbose),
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
        ..Layer::default()
    };
    if !o.image_path.is_empty() {
        let parsed = ImagePaths::parse_all(o.image_path.iter().map(String::as_str))
            .map_err(|e| Fatal(format!("--image-path: {e}")))?;
        let pl = layer.plugins.entry("gitlab-ci".into()).or_default();
        pl.image_paths = o.image_path.clone();
        pl.image_paths_parsed = parsed;
    }
    for v in &o.kind {
        let (id, kind, on) = parse_kind(v)?;
        layer
            .plugins
            .entry(id.to_string())
            .or_default()
            .kinds
            .insert(kind.to_string(), on);
    }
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

/// The `--kind` form error; never the value (decision 18).
const KIND_FORM: &str = "--kind expects <plugin>:<kind>=on|off";

/// `<plugin>:<kind>=on|off` with a known plugin and kind.
fn parse_kind(v: &str) -> Result<(&str, &str, bool), Fatal> {
    let bad = || Fatal(KIND_FORM.into());
    let (pk, state) = v.split_once('=').ok_or_else(bad)?;
    let (id, kind) = pk.split_once(':').ok_or_else(bad)?;
    let on = match state {
        "on" => true,
        "off" => false,
        _ => return Err(bad()),
    };
    let k = known(id).ok_or_else(|| Fatal(unknown_plugin(id)))?;
    if !k.kinds.contains(&kind) {
        return Err(Fatal(unknown_kind(id, kind)));
    }
    Ok((id, kind, on))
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
                name::PIN_UPDATE,
                name::PIN_UPDATE_MAJOR
            ]
        );
        for k in pairs {
            let get = |args: &[&str]| {
                let l = layer(&parsed(args).0).unwrap();
                match k.name {
                    name::JSON => l.json,
                    name::WALK_GITIGNORE => l.gitignore,
                    name::PIN_UPDATE => l.update,
                    name::PIN_UPDATE_MAJOR => l.update_major,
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

        let (cli, _) = parsed(&[
            "--kind",
            "gitlab-ci:image=off",
            "--kind",
            "gitlab-ci:include=on",
        ]);
        let l = layer(&cli).unwrap();
        assert_eq!(
            l.plugins["gitlab-ci"].kinds,
            [("image".into(), false), ("include".into(), true)].into()
        );
        assert_eq!(l.plugins.len(), 1);

        let (cli, _) = parsed(&["--config", "x.toml", "--no-config"]);
        assert_eq!(cli.opts.config, Some(PathBuf::from("x.toml")));
        assert!(cli.opts.no_config);
        assert_eq!(
            layer(&cli),
            Ok(Layer::default()),
            "meta options are no fields"
        );
        // M5a: `--debug` is presence-only, global, and no layer field.
        for argv in [&["--debug"][..], &["gitlab-ci", "--debug"]] {
            let (cli, _) = parsed(argv);
            assert!(cli.opts.debug, "{argv:?}");
            assert_eq!(layer(&cli), Ok(Layer::default()), "{argv:?}");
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

        let (cli, _) = parsed(&["--kind", "gitlab-ci:image=off"]);
        assert_eq!(
            layer(&cli).unwrap().plugins["gitlab-ci"].kinds,
            [("image".into(), false)].into()
        );
        for (v, want) in [
            // Decision 18: the value is never echoed (a pasted token).
            ("gitlab-ci:image", KIND_FORM),
            ("gitlab-ci:image=yes", KIND_FORM),
            ("image=on", KIND_FORM),
            ("ghp_0123456789abcdefghijklmnopqrstuvwxyz", KIND_FORM),
            ("helm:nope=on", "unknown kind `nope` for plugin `helm`"),
            // Security review N2: not id-shaped, so not echoed.
            ("helm:Tok_en=on", "unknown kind for plugin `helm`"),
            (
                "Tok_en:image=on",
                "unknown plugin (known: gitlab-ci, helm, github-actions)",
            ),
            (
                "gitlab:image=on",
                "unknown plugin `gitlab` (known: gitlab-ci, helm, github-actions)",
            ),
        ] {
            let (cli, _) = parsed(&["--kind", v]);
            assert_eq!(layer(&cli), Err(Fatal(want.into())), "--kind {v}");
        }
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

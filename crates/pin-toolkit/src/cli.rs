//! Command line (spec §6.6): `pin-toolkit [OPTIONS] [PATHS]…`, one
//! subcommand per known plugin, `plugins`, `config show`; `argv[0]` aliases
//! `pin-<plugin>` and `pin-ci` (D33) insert the subcommand.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use pin_core::keys::MAX_CONCURRENCY;
use pin_core::plugin::ImagePaths;

use crate::config::repo::{unknown_kind, unknown_plugin};
use crate::config::{
    Fatal, Layer, MAX_LIMIT_MIB, MAX_TAG_LIST_PAGES, Verbosity, id_list, limit_opt, value,
};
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
}

/// The §6.6 options; each is one config field (or a CLI-only switch).
/// Flags are presence-only (T-D8).
#[derive(Debug, Args)]
pub struct Opts {
    /// Resolve and report without writing files
    #[arg(long, global = true)]
    pub dry_run: bool,
    /// --dry-run, and exit 1 if anything would change (CI gate)
    #[arg(long, global = true)]
    pub check: bool,
    /// Print the report as JSON
    #[arg(long, global = true, overrides_with = "no_json")]
    pub json: bool,
    /// Turn off --json
    #[arg(long, global = true, overrides_with = "json")]
    pub no_json: bool,
    /// Bump versioned references to the latest compatible stable tag
    #[arg(long, global = true, overrides_with = "no_update")]
    pub update: bool,
    /// Turn off --update
    #[arg(long, global = true, overrides_with = "update")]
    pub no_update: bool,
    /// With --update, also allow a higher major version
    #[arg(long, global = true, overrides_with = "no_update_major")]
    pub update_major: bool,
    /// Turn off --update-major
    #[arg(long, global = true, overrides_with = "update_major")]
    pub no_update_major: bool,
    /// With --update, skip candidates younger than N days (0 = off)
    #[arg(long, global = true, value_name = "N")]
    pub min_age_days: Option<u32>,
    /// Also show quiet moved-tag notices (stderr notes)
    #[arg(short = 'v', long, global = true)]
    pub verbose: bool,
    /// Re-pin moved tags this run even where the guard blocks them
    /// (`block` → `warn`; see "Moved tags")
    #[arg(long, global = true)]
    pub accept_moved: bool,
    /// Max resolutions in flight per file (default 4)
    #[arg(long, global = true, value_name = "N")]
    pub concurrency: Option<u64>,
    /// Max pages per tag list, 1 to 100000 (default 1000; `limits.tag-list-pages`)
    #[arg(long, global = true, value_name = "N")]
    pub tag_list_pages: Option<u64>,
    /// Max MiB of all pages of one tag list, 1 to 4096 (default 64; `limits.tag-list-mib`)
    #[arg(long, global = true, value_name = "N")]
    pub tag_list_mib: Option<u64>,
    /// Max MiB per response body, 1 to 4096 (default 8; `limits.response-mib`)
    #[arg(long, global = true, value_name = "N")]
    pub response_mib: Option<u64>,
    /// Run only these plugins
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub only: Option<Vec<String>>,
    /// Do not run these plugins
    #[arg(long, global = true, value_delimiter = ',', value_name = "P,…")]
    pub skip: Option<Vec<String>>,
    /// Turn one kind on or off (repeatable)
    #[arg(long, global = true, value_name = "P:K=on|off")]
    pub kind: Vec<String>,
    /// Repository config file (default: .pin-toolkit.toml at the git root)
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,
    /// Do not read the global or repo config file
    #[arg(long, global = true)]
    pub no_config: bool,
    /// Walk from the git root instead of the current directory (no PATHS)
    #[arg(long, global = true)]
    pub repo_root: bool,
    /// Skip git-ignored files (`[walk] gitignore = true`)
    #[arg(long, global = true, overrides_with = "no_gitignore")]
    pub gitignore: bool,
    /// Walk git-ignored files too (`[walk] gitignore = false`)
    #[arg(long, global = true, overrides_with = "gitignore")]
    pub no_gitignore: bool,
    /// Pin an image-valued key too (gitlab-ci `image-paths`; repeatable)
    #[arg(long, global = true, value_name = "PATH")]
    pub image_path: Vec<String>,
    /// Primary GitLab host (default: GITLAB_URI, else CI_SERVER_HOST, else
    /// gitlab.com)
    #[arg(long, global = true, value_name = "H")]
    pub gitlab_host: Option<String>,
    /// Print debug lines on stderr (requests, retries, credential sources;
    /// never a secret)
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
    Config { origin: bool },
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

/// Parse `args` (`argv[0]` first, after [`dispatch_argv0`]). Usage and
/// help always say `pin-toolkit`: after an alias dispatch, `pin-ci
/// gitlab-ci …` would not work as shown (review-2 L4).
pub fn parse(args: &[OsString]) -> Result<(Cli, Mode), clap::Error> {
    let matches = Cli::command()
        .bin_name("pin-toolkit")
        .try_get_matches_from(args)?;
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
        min_age_days: o.min_age_days,
        accept_moved: flag(o.accept_moved),
        // Bounded by MAX_CONCURRENCY (256), so the cast is lossless.
        concurrency: o
            .concurrency
            .map(|v| value::bounded("--concurrency", v, 1, MAX_CONCURRENCY))
            .transpose()
            .map_err(Fatal)?
            .map(|v| v as usize),
        tag_list_pages: limit_opt("--tag-list-pages", o.tag_list_pages, MAX_TAG_LIST_PAGES)
            .map_err(Fatal)?,
        tag_list_mib: limit_opt("--tag-list-mib", o.tag_list_mib, MAX_LIMIT_MIB).map_err(Fatal)?,
        response_mib: limit_opt("--response-mib", o.response_mib, MAX_LIMIT_MIB).map_err(Fatal)?,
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
        ImagePaths::parse_all(o.image_path.iter().map(String::as_str))
            .map_err(|e| Fatal(format!("--image-path: {e}")))?;
        layer
            .plugins
            .entry("gitlab-ci".into())
            .or_default()
            .image_paths = o.image_path.clone();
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

/// `<plugin>:<kind>=on|off` with a known plugin and kind.
fn parse_kind(v: &str) -> Result<(&str, &str, bool), Fatal> {
    let bad = || {
        Fatal(format!(
            "--kind expects <plugin>:<kind>=on|off, got \"{v}\""
        ))
    };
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
            (
                "gitlab-ci:image",
                "--kind expects <plugin>:<kind>=on|off, got \"gitlab-ci:image\"",
            ),
            (
                "gitlab-ci:image=yes",
                "--kind expects <plugin>:<kind>=on|off, got \"gitlab-ci:image=yes\"",
            ),
            (
                "image=on",
                "--kind expects <plugin>:<kind>=on|off, got \"image=on\"",
            ),
            ("helm:nope=on", "unknown kind `nope` for plugin `helm`"),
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

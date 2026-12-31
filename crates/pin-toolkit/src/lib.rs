//! `pin-toolkit`: the multi-call front-end over every compiled plugin (D9,
//! spec §6.6). The whole CLI is [`execute`] over a [`Process`] (args, env
//! map, cwd) returning an [`Output`], so it runs in-process in tests; the
//! binary is a thin shell around [`main_with`].

pub mod cli;
pub mod config;
pub mod defaults;
pub mod enable;
mod export;
mod gate;
mod ignore_files;
pub mod known;
mod local;
mod project_env;
mod project_files;
mod projects;
pub mod show;
mod state;
mod stderr;
pub mod terminal;
pub mod walk;

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use pin_core::diag::{Diagnostic, Diagnostics, Level, Severity, WarnClass, settle};
use pin_core::follow::LocalCopies;
use pin_core::net::Trace;
use pin_core::net::tls::CaCerts;
use pin_core::plugin::ProjectEnv;
use pin_core::plugin::{DynPlugin, Selection};
use pin_core::registry_host::host_key;
use pin_core::report::{ErrorEntry, Report, Status, Summary};
use pin_core::run::{BasicAuth, Ctx, ResolverEnv, Route, RunOptions, now_unix};
use pin_core::term::escape;

use crate::cli::{Cli, Mode};
use crate::config::global::HostBinding;
use crate::config::{Effective, Fatal, env};
use crate::enable::{Plan, PlanNotice, enable, selection};
use crate::export::{ExportEntry, Format, Header};
use crate::known::{KNOWN, compiled_plugin};
use crate::projects::Project;
use crate::terminal::{NoTerminal, StdTerminal, Terminal};

/// What one invocation sees of the process: read once, at the edge.
#[derive(Debug, Clone)]
pub struct Process {
    pub args: Vec<OsString>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    /// Test seam (D162): `.git` lookups never test this directory or an
    /// ancestor of it, so a test folder inside this repository can be a
    /// loose folder. [`Process::from_os`] sets `None`; no flag or
    /// environment variable reaches it.
    pub git_ceiling: Option<PathBuf>,
    /// Test seam (D178, D182): the owner of a project root's config file
    /// or `.git` entry at this path. [`Process::from_os`] sets `None`, the
    /// real check ([`config::owner_of`] on the open file); no flag or
    /// environment variable reaches it.
    pub owner_check: Option<fn(&Path) -> config::Owner>,
    /// The user's terminal, for the remote-read gate's prompt (P §9.10
    /// Interactive; D246). `None` = [`NoTerminal`]: not interactive, so
    /// the gate fails closed. Only [`Process::from_os`] sets it.
    pub terminal: Option<Arc<dyn Terminal>>,
    /// Where a symbolic link of a managed global config may point (D255;
    /// the hint). `None` = `/nix/store`; a test seam, no flag or
    /// environment variable reaches it.
    pub store_dir: Option<PathBuf>,
}

impl Process {
    /// The real process: argv, the UTF-8 environment variables (others are
    /// dropped), the current directory. The only `std::env` reader.
    pub fn from_os() -> std::io::Result<Self> {
        Ok(Self {
            args: std::env::args_os().collect(),
            env: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect(),
            cwd: std::env::current_dir()?,
            git_ceiling: None,
            owner_check: None,
            terminal: Some(Arc::new(StdTerminal)),
            store_dir: None,
        })
    }

    /// The terminal of the gate's prompt: [`Process::terminal`]'s, else
    /// [`NoTerminal`].
    pub fn terminal(&self) -> Arc<dyn Terminal> {
        (self.terminal.clone()).unwrap_or_else(|| Arc::new(NoTerminal))
    }
}

/// What the process prints and its exit code.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

/// Where debug lines go (design §5): collected at the start of
/// [`Output::stderr`], or written to the process stderr as they occur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugOut {
    Collect,
    Live,
}

/// One invocation. `tune` adjusts the resolver env before the run (tests
/// point resolvers at fakes). Debug lines are collected.
pub async fn execute(p: Process, tune: impl FnOnce(&mut ResolverEnv)) -> Output {
    execute_with(p, tune, DebugOut::Collect).await
}

/// [`execute`] with debug lines (when on) sent to `debug`.
pub async fn execute_with(
    p: Process,
    tune: impl FnOnce(&mut ResolverEnv),
    debug: DebugOut,
) -> Output {
    let args = cli::dispatch_argv0(p.args.clone());
    let (cli, mode) = match cli::parse(&args) {
        Ok(parsed) => parsed,
        Err(e) => return usage(&e),
    };
    let mut out = Output::default();
    // Shared with the run's `Ctx` (D447, D544): the follow phase warns into
    // the same collector.
    let diag = Arc::new(Diagnostics::default());
    let mut end = End::default();
    for var in env::unknown_vars(&p.env) {
        let text = format!("ignoring unknown environment variable {var}");
        diag.warn(WarnClass::Config, None, None, text);
    }
    let collected = Arc::new(Mutex::new(String::new()));
    let sink = debug_sink(debug, &collected);
    let result = run_mode(&p, &cli, mode, (&mut out, &diag, &mut end), tune, sink).await;
    // The one render point of the diagnostics (D235): every mode, also those
    // that return before the run, and a fatal error.
    let level = end.level.unwrap_or_else(|| stderr::early_level(&cli));
    let settled = end.settled.take().unwrap_or_else(|| settle(diag.take()));
    debug_assert!(diag.take().is_empty(), "diagnostic pushed after settle");
    match result {
        Ok(()) => out.stderr.push_str(&stderr::tail(
            &settled,
            &end.errors,
            end.report.as_ref(),
            level,
            end.summary,
        )),
        Err(fatal) => {
            out.stdout.clear();
            out.stderr
                .push_str(&stderr::tail(&settled, "", None, level, false));
            out.stderr
                .push_str(&format!("{}\n", escape_lines(&fatal.to_string())));
            out.code = 2;
        }
    }
    let lines = std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner));
    out.stderr.insert_str(0, &lines);
    out
}

/// What a mode tells [`execute_with`] for the one tail of stderr, when it
/// learns it (D235): the folded output level (the early level otherwise,
/// D225), the settled diagnostics, the file error lines and the report
/// with the summary switch (the end-of-run block).
#[derive(Default)]
struct End {
    level: Option<Level>,
    settled: Option<Vec<Diagnostic>>,
    errors: String,
    report: Option<Report>,
    summary: bool,
}

/// The debug trace of a run: each line prefixed, then appended to
/// `collected` or written to the process stderr (write errors ignored:
/// debug output never fails a run). Never stdout (design §5).
fn debug_sink(to: DebugOut, collected: &Arc<Mutex<String>>) -> Trace {
    fn prefixed(line: &str) -> String {
        format!("pin-toolkit: debug: {line}\n")
    }
    match to {
        DebugOut::Collect => {
            let buf = Arc::clone(collected);
            Trace::to(move |line| {
                buf.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push_str(&prefixed(line));
            })
        }
        DebugOut::Live => Trace::to(|line| {
            let _ = std::io::stderr().write_all(prefixed(line).as_bytes());
        }),
    }
}

/// Everything after parsing: config, enablement, routing, then one pass
/// over the routes (spec §6.3) and its report: stdout the human or JSON
/// report, stderr one line per file error (T-D21), the exit code from the
/// report. A `Fatal` leaves stdout empty (T-D22).
async fn run_mode(
    p: &Process,
    cli: &Cli,
    mode: Mode,
    (out, diag, end): (&mut Output, &Arc<Diagnostics>, &mut End),
    tune: impl FnOnce(&mut ResolverEnv),
    debug: Trace,
) -> Result<(), Fatal> {
    // CLI values only: env ONLY/SKIP are ignored in these modes (T-D28).
    if cli.opts.only.is_some() || cli.opts.skip.is_some() {
        match mode {
            Mode::Plugin(_) => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with a plugin subcommand".into(),
                ));
            }
            Mode::Config { .. } => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with `config show`".into(),
                ));
            }
            // Decision 18: a check runs no plugin.
            Mode::ConfigCheck { .. } => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with `config check`".into(),
                ));
            }
            // Decision 19: nor does `config schema`.
            Mode::ConfigSchema { .. } => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with `config schema`".into(),
                ));
            }
            // P §9.10: the state commands run no plugin either.
            Mode::StateExport { .. } => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with `state export`".into(),
                ));
            }
            Mode::StatePrune => {
                return Err(Fatal(
                    "--only/--skip cannot be combined with `state prune`".into(),
                ));
            }
            Mode::All | Mode::Plugins => {}
        }
    }
    // `config check` reads one file and nothing else (D114).
    if let (Mode::ConfigCheck { global }, Some(file)) = (mode, cli.check_file()) {
        out.stdout = config::check(p, cli, file, global)?;
        return Ok(());
    }
    // `config schema` reads nothing (O10).
    if let Mode::ConfigSchema { global } = mode {
        use config::schema::{Scope, render};
        out.stdout = render(if global { Scope::Global } else { Scope::Repo });
        return Ok(());
    }
    // The state commands read the global config and the state file only
    // (P §9.10 Inputs; F.31/F.32).
    if let Mode::StateExport { .. } | Mode::StatePrune = mode {
        out.stdout = state_cmd(p, cli, mode, &mut out.stderr)?;
        return Ok(());
    }
    let ceiling = p.git_ceiling.as_deref();
    // Normalised like `Input.project`: a cwd spelled with `..` cannot split
    // the start project (review L13).
    let root = walk::normalize(
        &walk::git_root_below(&p.cwd, ceiling, config::git_entry).unwrap_or_else(|| p.cwd.clone()),
    );
    if let Mode::Config { .. } | Mode::Plugins = mode {
        return config_mode(p, cli, mode, &root, (out, diag, end), debug);
    }
    // P §5.8, D163: the run-level sources (every error fatal), then the
    // start project (the cwd's) with its repository file.
    let run_cfg = config::load_run(p, cli)?;
    let run_eff = run_cfg.eff();
    end.level = Some(run_eff.level());
    // PD44, §F.9: a default global file a CI job did not read (`-v`).
    if let config::GlobalSource::SkippedCi(Some(path)) = &run_cfg.source {
        let text = "global config ignored in CI (name it with --global-config or \
                    PIN_TOOLKIT_GLOBAL_CONFIG)";
        diag.note(Some(walk::shown(&p.cwd, path)), None, text);
    }
    let start = Project::new(
        p,
        root.clone(),
        config::load_project(p, &run_cfg, &root, cli),
    );
    // A start-project config error is that project's (P §5.8, PD5):
    // the run goes on with the run-level settings.
    let eff = start.loaded.as_ref().map_or(&run_eff, |l| &l.eff);
    // `gitlab-hosts` is a repository key: every project's, added below
    // (review M6).
    let ignored = run_cfg.ignored_gitlab_host.as_deref();
    let mut renv = resolver_env(p, &run_eff, BTreeSet::new(), ignored, diag, debug)?;
    renv.gitlab.bound = bound_tokens(&run_eff, &p.env);
    renv.helm_repos = helm_bindings(&run_eff, &p.env);
    // No credential helper gets a helm password, also not one of a binding
    // without a user, whose login pin-core never sees.
    let passwords = helm_passwords(&run_eff, &p.env);
    let helper = std::mem::take(&mut renv.cred_locations.helper_env);
    renv.cred_locations.helper_env = helper.without_values(passwords.iter().map(String::as_str));
    // The path D45 names in its hint (composed in pin-core). Set even with
    // `--no-config`, where the hint cannot occur: `gitlab-hosts` is a
    // repository key, so no non-primary host is enabled (decision A).
    renv.gitlab.global_config =
        config::global_hint(&run_cfg.source, &p.env).map(|g| g.display().to_string());
    // Final review L1, decision 21 (a): a run names every env/CLI value
    // that weakens a guard below the files and defaults (stderr and the
    // JSON `warnings`, D220; never a row or the human stdout). First the
    // committed repository file a flag or variable bypassed (final review
    // L1, D131), then the keys.
    // The start project's first; the other projects' follow the walk
    // (D169: every line once per run).
    projects::config_warnings(p, cli, &start, diag);
    // T26 N5: the start project's repository-chosen lenient resolution,
    // once per run (nested projects: D177/D210).
    let lenient = start
        .loaded
        .as_ref()
        .ok()
        .and_then(config::repo_lenient_strict);
    if let Some((file, text)) = lenient {
        diag.warn(WarnClass::Config, Some(file), None, text);
    }
    // F3: the CA files are read now (never by `config show`, D50); an
    // unreadable or invalid one is fatal before any request.
    renv.tls.host_cas = host_cas(&run_eff)?;
    // D181: CLI/env plugin-selection errors, once per run, before any
    // project's plan.
    let run_plan = enable(&run_eff, &mode)?;
    // Plan notices: the start project's first; a failing config has none
    // (`prepare` records its error).
    let mut named_off = BTreeSet::new();
    if let Ok(loaded) = &start.loaded
        && let Ok(plan) = enable(&loaded.eff, &mode)
    {
        projects::notices(&plan, diag, &mut named_off);
    }
    let forced = if let Mode::Plugin(id) = mode {
        Some(id)
    } else {
        None
    };
    if cli.opts.repo_root && !cli.paths().is_empty() {
        return Err(Fatal(
            "--repo-root takes no paths (it chooses where the walk starts)".into(),
        ));
    }
    // One discovery walk with the start project's `walk.gitignore` (D165).
    let opts = walk::WalkOpts {
        from_root: cli.opts.repo_root,
        gitignore: eff.gitignore,
    };
    let found = walk::inputs_in(&p.cwd, &root, cli.paths(), opts, ceiling);
    for w in found.warnings {
        diag.warn(WarnClass::Config, Some(w.file), w.line, w.message);
    }
    let mut projects = projects::collect(p, cli, &run_cfg, start, found.files);
    // P §10.2, D233: each project, its group files and its repo file.
    for project in &projects {
        let (groups, repo) = match &project.loaded {
            Ok(loaded) => (loaded.group_files.join(", "), loaded.repo_file.as_deref()),
            Err(e) => (String::new(), Some(e.file.as_str())),
        };
        let groups = if groups.is_empty() { "none" } else { &groups };
        let (display, repo) = (&project.display, repo.unwrap_or("none"));
        diag.note(
            None,
            None,
            format!("project {display}: group {groups}; repo {repo}"),
        );
    }
    // D528 (§F.9): each group file not applied, once per run.
    let skips = group_skips_once(
        projects
            .iter()
            .filter_map(|project| project.loaded.as_ref().ok())
            .flat_map(|loaded| loaded.group_skips.iter()),
    );
    let global = global_shown(&run_cfg.source, p);
    for skip in skips {
        let dir = &skip.dir;
        match skip.reason {
            config::GroupSkipReason::Untrusted => {
                let text =
                    format!("group config ignored: {dir} is not in trusted-groups ({global})");
                diag.warn(WarnClass::Trust, Some(skip.file), None, text);
            }
            config::GroupSkipReason::Ci => {
                let text = "group config ignored in CI (it needs group-config-in-ci and a global \
                            config named with --global-config whose trusted-groups lists its folder)";
                diag.note(Some(skip.file), None, text);
            }
        }
    }
    projects::gitignore_warnings(&projects, &root, opts.gitignore, diag);
    // I-PROMPT (D245): the remote-read gate decides every project before
    // `prepare` and before any request of the run.
    let gate = gate::RunGate::new(
        &run_eff,
        run_cfg.mode_source(),
        &p.env,
        p.terminal(),
        config::state_path(&p.env).map(|(path, _)| path),
        global_shown(&run_cfg.source, p),
        // D255: probed only where a hint can follow (an `ask-once` run
        // outside CI), not on every run.
        run_eff.repo_remote_reads == pin_core::policy::remote_gate::GateMode::AskOnce
            && !pin_core::ci::is_ci(&p.env)
            && managed(&run_cfg.source, p),
        &renv.gitlab,
    );
    gate::apply(
        &mut projects,
        &gate,
        gate::SWITCH_FIELDS,
        &run_eff,
        &renv.gitlab.primary,
        diag,
    );
    // Every project's routes and moved-tag guard before any network
    // (P §5.8, D180).
    let projects::Preparation {
        prepared,
        config_errors,
    } = projects::prepare(
        &projects,
        &mode,
        forced,
        &projects::RunTrust {
            run: &run_eff,
            primary: &renv.gitlab.primary,
            vars: &p.env,
        },
    )?;
    let ids = projects::union_ids(&prepared, &root, &run_plan);
    // No plugin to report a config error under: fatal, today's text.
    if let (None, Some((_, e))) = (ids.first(), config_errors.first()) {
        return Err(Fatal(format!("{}: {}", e.file, e.message)));
    }
    // P §5.10: what the other projects add, after the start project's.
    for project in &projects {
        projects::config_warnings(p, cli, project, diag);
    }
    projects::weaker_guards(&projects, &prepared, &root, &run_eff, diag);
    projects::gitlab_registry_warnings(&prepared, diag);
    for pr in &prepared {
        projects::notices(&pr.plan, diag, &mut named_off);
    }
    // P §5.9, D164: clients for the union of the projects' GitLab hosts;
    // each project resolves only its own (`set_project`).
    let configs = projects
        .iter()
        .filter_map(|project| project.loaded.as_ref().ok());
    (renv.gitlab.hosts).extend(
        configs
            .flat_map(|l| gitlab_hosts(&l.eff))
            .map(|h| pin_core::run::normalise_host(&h)),
    );
    tune(&mut renv);
    let gitlab = renv.gitlab.clone();
    // One context: the memo and the clients are the run's (P §5.9, D164).
    let run_trust = projects::trust_inputs(&run_eff, &run_eff, None, &renv.gitlab.primary, &p.env);
    let run_settings = projects::settings(&run_eff, &BTreeSet::new(), run_trust).map_err(Fatal)?;
    let mut ctx = Ctx::for_run(run_settings, now_unix(), renv).with_diagnostics(Arc::clone(diag));
    let options = RunOptions {
        dry_run: run_eff.dry_run,
        check: run_eff.check,
        concurrency: run_eff.concurrency,
    };
    let mut report = Report::assemble(vec![], &[], vec![]);
    // D166: the reported projects, a config error's with a zero summary.
    let failed = config_errors.iter().map(|(pr, _)| pr.root.as_path());
    let mut reported: BTreeMap<&Path, Summary> = failed.map(|r| (r, Summary::default())).collect();
    #[cfg(not(unix))]
    diag.note(
        None,
        None,
        "CI variables are resolved on Unix only; this run pins per file",
    );
    // D594: a project's notes name it when more than one project runs.
    let several = prepared
        .iter()
        .filter(|pr| !pr.routed.routes.is_empty())
        .count()
        > 1;
    // D647: the run's repositories and each listed group folder are looked
    // at once, whatever number of projects may read from them, and only if
    // one follows includes.
    let roots: Vec<PathBuf> = prepared.iter().map(|pr| pr.project.root.clone()).collect();
    let run_copies = LazyCell::new(|| local::run_candidates(p, &roots));
    let group_scan = local::GroupScan::new(diag);
    for pr in prepared {
        let name = several.then(|| pr.project.display.clone());
        ctx.set_project(pin_core::run::ProjectSettings {
            name,
            ..pr.settings
        });
        let routes = routes_of(&pr.plan, pr.routed.routes);
        // A prepared project's config loaded (`prepare`).
        let eff = pr.project.loaded.as_ref().map_or(&run_eff, |l| &l.eff);
        let group_dirs = pr
            .project
            .loaded
            .as_ref()
            .map_or(&[][..], |l| l.group_dirs.as_slice());
        let copies = if eff.follow && routes.iter().any(|r| r.plugin.id() == "gitlab-ci") {
            local::copies(
                p,
                &run_copies,
                &group_scan,
                group_dirs,
                run_cfg.listed_groups(),
                &eff.sources,
                run_cfg.home.as_deref(),
            )
        } else {
            LocalCopies::default()
        };
        let env = project_env::build(
            &pr.project.root,
            &gitlab,
            eff,
            pr.project.origin.clone(),
            group_dirs,
            copies,
        );
        let (r, unread) = run_one(&routes, &ctx, options, &pr.project.root, env).await;
        // D405: the ignore files the pass's listing did not read; the walk's
        // own warning for the same file is the same diagnostic (`settle`).
        for n in &unread {
            let w = not_read_warning(&p.cwd, &pr.project.root, n);
            diag.warn(WarnClass::Config, Some(w.file), w.line, w.message);
        }
        stderr::trust(&pr.project.display, ctx.take_trust_lines(), diag);
        if !routes.is_empty() {
            reported.insert(&pr.project.root, r.summary.clone());
        }
        report.absorb(r);
        record_file_errors(&mut report, pr.routed.conflicts);
    }
    // Walk and config errors have no claimant: the first reported plugin
    // takes them (review-2 L3); without one, nothing could have been
    // routed (a config error was fatal above).
    if let Some(first) = ids.first() {
        let errors = found
            .errors
            .into_iter()
            .chain(config_errors.into_iter().map(|(_, e)| e));
        record_file_errors(&mut report, errors.map(|e| (*first, e)).collect());
    }
    finish_report(&mut report, &ids);
    // D227: a plugin `--only` names whose `run` is false in some project,
    // when no project ran it. Before the output is rendered (D237).
    for id in named_off.iter().filter(|id| !report.ran.contains(*id)) {
        let notice = PlanNotice::NamedButOff(id.clone());
        diag.warn(WarnClass::Config, None, None, notice.message());
    }
    report.projects = Some(projects::reports(&projects, reported));
    // V §5.4 step 10, P §11.5 (V1e1a.T7): the `send-followed-text` warning.
    if let Some(text) = l5_warning(run_eff.send_followed_text, &ctx.followed_sent()) {
        diag.warn(WarnClass::Trust, None, None, text);
    }
    // D237: every diagnostic is pushed before the output is rendered.
    stderr::moved(&report, diag);
    stderr::var_notes(&report, diag);
    // The run's one settle (D221, D237): the JSON `warnings` and the stderr
    // tail come from this one vector, whatever the level (P §10.4).
    let settled = settle(diag.take());
    let warnings = settled.iter().filter(|d| d.severity == Severity::Warning);
    report.warnings = Some(warnings.cloned().collect());
    end.settled = Some(settled);
    // PD27, D224: quiet hides the ok and skipped rows, the totals still count.
    out.stdout = if run_eff.json {
        report.to_json() + "\n"
    } else if run_eff.level() == Level::Quiet {
        report.render_human_rows(|r| !matches!(r.status, Status::Ok | Status::Skipped))
    } else {
        report.render_human()
    };
    end.errors = error_lines(&report);
    out.code = report.exit_code(run_eff.check);
    // The one tail of `execute_with` prints the end-of-run block (D235).
    end.summary = run_eff.summary;
    end.report = Some(report);
    Ok(())
}

/// `config show` and `plugins`: the cwd project's configuration (any
/// config error fatal, D163), no walk (§6.6). `config show` reads no
/// other file and builds no resolver: configuration only.
fn config_mode(
    p: &Process,
    cli: &Cli,
    mode: Mode,
    root: &std::path::Path,
    (out, diag, end): (&mut Output, &Diagnostics, &mut End),
    debug: Trace,
) -> Result<(), Fatal> {
    // `load_sources`, with the run-level settings kept for the gate.
    let run_cfg = config::load_run(p, cli)?;
    let loaded = config::load_project(p, &run_cfg, root, cli)
        .map_err(|e| Fatal(format!("{}: {}", e.file, e.message)))?;
    end.level = Some(loaded.eff.level());
    let eff = &loaded.eff;
    let ignored = loaded.ignored_gitlab_host.as_deref();
    let renv = resolver_env(p, eff, gitlab_hosts(eff), ignored, diag, debug)?;
    if let Mode::Config { origin } = mode {
        let extras = show_extras(p, &run_cfg, root, &loaded, &renv.gitlab, diag);
        out.stdout = show::render_with(&loaded, &renv.gitlab.primary, origin, &extras);
        return Ok(());
    }
    let (listing, notices) = plugins_listing(eff)?;
    // D237: the notices are pushed before the output is set (mid review L3).
    for n in &notices {
        diag.warn(WarnClass::Config, None, None, n.message());
    }
    out.stdout = listing;
    Ok(())
}

/// The gate's lines of `config show` for the cwd project at `root`
/// (P §6.6, §9.10; D256, D265, PD60): its widened switch's annotation,
/// from the run's request and decision on a gate that cannot prompt
/// (`NoTerminal`) and never writes, and the count of remembered answers
/// not in the configuration (the state file read once, never in CI).
fn show_extras(
    p: &Process,
    run_cfg: &config::RunConfig,
    root: &Path,
    loaded: &config::Loaded,
    auth: &pin_core::run::GitlabEnv,
    diag: &Diagnostics,
) -> show::Extras {
    let run_eff = run_cfg.eff();
    let g = gate::RunGate::new(
        &run_eff,
        run_cfg.mode_source(),
        &p.env,
        Arc::new(NoTerminal),
        config::state_path(&p.env).map(|(path, _)| path),
        global_shown(&run_cfg.source, p),
        false,
        auth,
    );
    let pr = Project::new(p, root.to_path_buf(), Ok(loaded.clone()));
    let ctx = gate::HostCtx::of(loaded, &run_eff, &pr, &auth.primary, &p.env);
    show::Extras {
        annotation: gate::preview(loaded, &ctx, &g, &pr, diag),
        notice: gate::notice_count(&g, &run_eff.remote_allow, &run_eff.remote_deny, diag),
    }
}

/// `state export` and `state prune` (P §9.10 "Moving answers into the
/// configuration", PD60; F.31, F.32). Inputs: the global config as a run
/// finds it (no named file, no env layer, plan review L3) and the state
/// file. Refused in CI before anything is opened (I-CI); a state file a
/// run would ignore is an error; "no remembered answers" on `stderr`.
/// Only `state prune` writes, and only the state file.
fn state_cmd(p: &Process, cli: &Cli, mode: Mode, stderr: &mut String) -> Result<String, Fatal> {
    if pin_core::ci::is_ci(&p.env) {
        return Err(Fatal(
            "error: the remote-read state is not used in CI".into(),
        ));
    }
    let source = config::global_source(p, cli)?;
    let global = config::global_layer(p, &source)?;
    let (allow, deny) = global.map_or_else(Default::default, |(l, _)| {
        (
            l.remote_allow.unwrap_or_default(),
            l.remote_deny.unwrap_or_default(),
        )
    });
    let Some((path, _)) = config::state_path(&p.env) else {
        stderr
            .push_str("pin-toolkit: no remembered answers (no absolute XDG_STATE_HOME or HOME)\n");
        return Ok(String::new());
    };
    let shown = path.display().to_string();
    let f = match state::read(&path) {
        state::StateLoad::Missing => state::StateFile::default(),
        state::StateLoad::Ignored(reason) => {
            return Err(Fatal(format!(
                "{shown}: remembered remote-read answers cannot be read ({reason})"
            )));
        }
        state::StateLoad::Read(f) => f,
    };
    if f.entries.is_empty() {
        stderr.push_str(&format!(
            "pin-toolkit: no remembered answers in {}\n",
            escape(&shown)
        ));
        return Ok(String::new());
    }
    let outside = gate::not_in_config(&f, &allow, &deny);
    match mode {
        Mode::StateExport { format, all } => {
            let picked = if all {
                (0..f.entries.len()).collect()
            } else {
                outside
            };
            let global = (!cli.opts.no_config).then(|| global_shown(&source, p));
            Ok(state_export(
                managed(&source, p),
                &f,
                &picked,
                (format, all),
                (&shown, global.as_deref()),
                stderr,
            ))
        }
        _ => state_prune(&path, f, &outside),
    }
}

/// `state export`'s stdout (F.31): `f.entries[i]` for each `picked` i
/// (stored roots; stale = the root does not exist now) as TOML blocks or
/// a Home Manager module, `format` defaulting to Nix iff Home Manager
/// manages the global config (D255); nothing picked: the stderr line.
fn state_export(
    managed: bool,
    f: &state::StateFile,
    picked: &[usize],
    (format, all): (Option<Format>, bool),
    (shown, global): (&str, Option<&str>),
    stderr: &mut String,
) -> String {
    if picked.is_empty() {
        stderr.push_str(&format!(
            "pin-toolkit: every remembered answer in {} is in your configuration\n",
            escape(shown)
        ));
        return String::new();
    }
    let format = format.unwrap_or(if managed { Format::Nix } else { Format::Toml });
    let entries: Vec<ExportEntry> = (picked.iter().map(|&i| &f.entries[i]))
        .map(|m| ExportEntry {
            answer: m.answer,
            id: &m.id,
            reads: &m.reads,
            hosts: &m.hosts,
            stale: !m.id.root.exists(),
        })
        .collect();
    let n = entries.len();
    let header = if all {
        Header::All { n, state: shown }
    } else {
        Header::NotInConfig { n, global }
    };
    export::export_text(&entries, format, header)
}

/// `state prune` (P §9.10, PD60; F.32): keep exactly the entries of
/// `keep` (not in the configuration); nothing removed → the file is not
/// rewritten, nothing kept → it is deleted, else written atomically
/// (D253). Stdout: `removed {answer}: {origin} at {root}` per removed
/// entry, sorted by (root, origin), then the count line. A failed write
/// is fatal and leaves the file as it was.
fn state_prune(path: &Path, f: state::StateFile, keep: &[usize]) -> Result<String, Fatal> {
    use pin_core::policy::remote_gate::Answer;
    let shown = path.display().to_string();
    let m = f.entries.len();
    let (kept, mut removed): (Vec<_>, Vec<_>) =
        (f.entries.into_iter().enumerate()).partition(|(i, _)| keep.contains(i));
    let failed = |e: std::io::Error| {
        Fatal(format!(
            "{shown}: remembered remote-read answers cannot be written ({})",
            e.kind()
        ))
    };
    if kept.is_empty() {
        state::remove_file(path).map_err(failed)?;
    } else if !removed.is_empty() {
        let entries = kept.into_iter().map(|(_, e)| e).collect();
        state::write(path, &state::StateFile { entries }).map_err(failed)?;
    }
    removed.sort_by(|(_, a), (_, b)| a.id.cmp(&b.id));
    let mut out = String::new();
    for (_, r) in &removed {
        let answer = match r.answer {
            Answer::Always => "always",
            Answer::Never => "never",
        };
        let root = r.id.root.display().to_string();
        out += &format!("removed {answer}: {} at {}\n", r.id.origin, escape(&root));
    }
    let n = removed.len();
    let noun = if m == 1 { "answer" } else { "answers" };
    out += &format!(
        "{n} of {m} remembered {noun} removed; {} remain in {}\n",
        m - n,
        escape(&shown)
    );
    Ok(out)
}

/// The global config path as the gate's lines show it
/// ([`config::global_hint`]): the default path's text when no absolute
/// `XDG_CONFIG_HOME` or `HOME` names one.
fn global_shown(source: &config::GlobalSource, p: &Process) -> String {
    config::global_hint(source, &p.env).map_or_else(
        || pin_core::run::DEFAULT_GLOBAL_CONFIG.to_string(),
        |g| g.display().to_string(),
    )
}

/// Home Manager manages the global file read (D255).
fn managed(source: &config::GlobalSource, p: &Process) -> bool {
    (source.file()).is_some_and(|g| gate::config_is_managed(g, p.store_dir.as_deref()))
}

/// The resolver env of every mode, from the run-level settings in `eff`
/// and the GitLab `hosts` to resolve: an invalid `CI_SERVER_HOST`/
/// `GITLAB_URI` is fatal before any work (M5d final M1); the warning when
/// `CI_SERVER_HOST` overrides the global file's `gitlab-host` (`ignored`,
/// decision 20); the network settings and the debug trace.
fn resolver_env(
    p: &Process,
    eff: &Effective,
    hosts: BTreeSet<String>,
    ignored: Option<&str>,
    diag: &Diagnostics,
    debug: Trace,
) -> Result<ResolverEnv, Fatal> {
    let mut renv = ResolverEnv::from_vars(&p.env, eff.gitlab_host.clone(), hosts).map_err(Fatal)?;
    // Decision 20: a host names only a host (decision 19), never a value.
    if let Some(h) = ignored
        && pin_core::run::normalise_host(h) != renv.gitlab.primary
    {
        let text = format!(
            "CI_SERVER_HOST is set: ignoring gitlab-host {h} from the global config; \
             the primary GitLab host is {}",
            renv.gitlab.primary
        );
        diag.warn(WarnClass::Config, None, None, text);
    }
    config::apply(eff, &mut renv);
    // Before `tune`, so tests may replace it.
    if eff.debug {
        renv.net.trace = debug;
    }
    Ok(renv)
}

/// One project's run through the project pass (D393): its files read by
/// [`project_files::FsFiles`], on demand and confined to `root`. With the
/// report come the ignore files its listing did not read (D405).
#[cfg(unix)]
async fn run_one(
    routes: &[Route<'_>],
    ctx: &Ctx,
    options: RunOptions,
    root: &Path,
    env: ProjectEnv,
) -> (Report, Vec<ignore_files::NotRead>) {
    use pin_core::files::{ProjectFile, ProjectFiles};
    let built: Mutex<Vec<Arc<project_files::FsFiles>>> = Mutex::default();
    let reader = |root: &Path, run: Vec<ProjectFile>, first: u32| {
        let files = Arc::new(project_files::FsFiles::new(root, run, first)?);
        let mut built = built.lock().unwrap_or_else(PoisonError::into_inner);
        built.push(Arc::clone(&files));
        Ok(Box::new(Tracked(files)) as Box<dyn ProjectFiles + Sync>)
    };
    let repo = pin_core::run::Repo {
        root,
        reader: &reader,
        env,
    };
    let report = pin_core::run::run_project_in(routes, ctx, options, &repo).await;
    let built = built.lock().unwrap_or_else(PoisonError::into_inner);
    (report, built.iter().flat_map(|f| f.not_read()).collect())
}

/// An [`project_files::FsFiles`] the run loop keeps a handle to, to read
/// its `not_read()` after the run (D405).
#[cfg(unix)]
struct Tracked(Arc<project_files::FsFiles>);

#[cfg(unix)]
impl pin_core::files::ProjectFiles for Tracked {
    fn run_files(&self) -> &[pin_core::files::ProjectFile] {
        self.0.run_files()
    }

    fn get(&self, rel: &str) -> Option<&pin_core::files::ProjectFile> {
        self.0.get(rel)
    }

    fn glob(&self, pattern: &str) -> pin_core::files::Globbed {
        self.0.glob(pattern)
    }

    fn file(&self, id: pin_core::origin::FileId) -> Option<&pin_core::files::ProjectFile> {
        self.0.file(id)
    }

    fn first_read(&self) -> pin_core::origin::FileId {
        self.0.first_read()
    }
}

/// Off Unix every file is pinned on its own (§L L3 of the V1d-2 plan).
#[cfg(not(unix))]
async fn run_one(
    routes: &[Route<'_>],
    ctx: &Ctx,
    options: RunOptions,
    _root: &Path,
    _env: ProjectEnv,
) -> (Report, Vec<ignore_files::NotRead>) {
    (
        pin_core::run::run_project(routes, ctx, options).await,
        Vec::new(),
    )
}

/// An ignore file `FsFiles` of the project at `root` did not read (D405), as
/// the issue the walk emits for the same file (`walk.rs`, D381): the path
/// shown relative to `cwd`, `ignore file not read (<reason>)`. `FsFiles`
/// walks the canonical root, the walk and the user see `root` as given, so
/// the path is re-rooted first and one file is one warning once settled.
fn not_read_warning(cwd: &Path, root: &Path, n: &ignore_files::NotRead) -> walk::WalkWarning {
    let canonical = root.canonicalize().ok();
    let inside = canonical.and_then(|c| n.path.strip_prefix(c).ok().map(|rel| root.join(rel)));
    walk::WalkWarning {
        file: walk::shown(cwd, inside.as_deref().unwrap_or(&n.path)),
        line: None,
        message: format!("ignore file not read ({})", n.reason),
    }
}

/// One project's routes: each routed input with its plugin and selection
/// from the project's `plan`.
fn routes_of<'a>(plan: &'a Plan, routed: Vec<(walk::Input, &'static str)>) -> Vec<Route<'a>> {
    let route = |(input, id): (walk::Input, &'static str)| {
        let (plugin, sel) = plugin_of(plan, id);
        Route {
            plugin,
            sel,
            path: input.path,
            display: input.display,
        }
    };
    routed.into_iter().map(route).collect()
}

/// Per-file errors found before the run: walked files claimed by 2+
/// plugins (under their first claimant, PR-L11) and walk errors (review-2
/// L3). Exit 2; the other files ran.
fn record_file_errors(report: &mut Report, errors: Vec<(&'static str, ErrorEntry)>) {
    for (id, e) in errors {
        report
            .plugins
            .entry(id.to_string())
            .or_default()
            .errors
            .push(e);
    }
}

/// The report's final shape (review-2 L7, main): every enabled plugin has
/// an entry (the JSON `plugins` keys are the enabled plugins; a seeded
/// entry is not a plugin that ran), and each plugin's errors are ordered by
/// (file, line) whatever their origin, so the JSON and stderr are
/// deterministic.
fn finish_report(report: &mut Report, enabled: &[&'static str]) {
    for id in enabled {
        report.plugins.entry(id.to_string()).or_default();
    }
    for p in report.plugins.values_mut() {
        p.errors
            .sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    }
}

/// Spec §7.3: host → token for every `[hosts]` GitLab binding whose named
/// env var is set and non-empty. Other binding kinds are not GitLab's. These
/// hosts are not added to the resolve set (D45: a binding grants a
/// credential, not a lookup).
fn bound_tokens(eff: &Effective, env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    eff.hosts
        .iter()
        .filter_map(|(host, binding)| match binding {
            HostBinding::Gitlab {
                token_env: Some(token_env),
                ..
            } => env
                .get(token_env)
                .filter(|t| !t.is_empty())
                .map(|t| (host.clone(), t.clone())),
            _ => None,
        })
        .collect()
}

/// Spec §7.3, D738: the login of every `[hosts]` helm-repo binding by
/// [`host_key`]; `None` while a variable is unset or empty, so that the host
/// stays bound.
fn helm_bindings(
    eff: &Effective,
    env: &BTreeMap<String, String>,
) -> BTreeMap<String, Option<BasicAuth>> {
    let var = |name: &str| env.get(name).filter(|v| !v.is_empty()).cloned();
    eff.hosts
        .iter()
        .filter_map(|(host, binding)| match binding {
            HostBinding::HelmRepo {
                username_env,
                password_env,
            } => {
                let login = var(username_env).zip(var(password_env));
                let login = login.map(|(user, password)| BasicAuth { user, password });
                Some((host_key(host)?, login))
            }
            _ => None,
        })
        .collect()
}

/// Every password a helm-repo binding names that is set, also without a
/// user.
fn helm_passwords(eff: &Effective, env: &BTreeMap<String, String>) -> Vec<String> {
    eff.hosts
        .values()
        .filter_map(|binding| match binding {
            HostBinding::HelmRepo { password_env, .. } => env.get(password_env),
            _ => None,
        })
        .filter(|password| !password.is_empty())
        .cloned()
        .collect()
}

/// The certificates of every `[hosts]` `ca-file` (`kind = "oci"` or
/// `"gitlab"`; spec §7.3, F3), keyed by host. Unreadable or invalid →
/// `hosts."{host}".ca-file: {path}: {reason}` (exit 2), never the file's
/// content.
fn host_cas(eff: &Effective) -> Result<BTreeMap<String, CaCerts>, Fatal> {
    eff.hosts
        .iter()
        .filter_map(|(host, binding)| binding.ca_file().map(|path| (host, path)))
        .map(|(host, path)| {
            CaCerts::read(path)
                .map(|certs| (host.clone(), certs))
                .map_err(|e| Fatal(format!("hosts.\"{host}\".ca-file: {e}")))
        })
        .collect()
}

/// The GitLab hosts to resolve besides the primary
/// (`plugins.gitlab-ci.gitlab-hosts`).
pub(crate) fn gitlab_hosts(eff: &Effective) -> BTreeSet<String> {
    eff.plugins
        .get("gitlab-ci")
        .and_then(|pl| pl.gitlab_hosts.clone())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// The enabled plugin `id` (routes name only enabled plugins) and its
/// selection.
fn plugin_of<'a>(plan: &'a Plan, id: &str) -> (&'static dyn DynPlugin, &'a Selection) {
    plan.plugins
        .iter()
        .find(|(p, ..)| p.id() == id)
        .map(|(p, sel, _)| (*p, sel))
        .expect("routes name enabled plugins")
}

/// One stderr line per file error (T-D21): `pin-toolkit: {file}[:{line}]:
/// {message}`, plugins in report order; file and message [`escape`]d
/// (review M5 P1).
fn error_lines(report: &Report) -> String {
    let mut out = String::new();
    for e in report.plugins.values().flat_map(|p| &p.errors) {
        let (file, message) = (escape(&e.file), escape(&e.message));
        match e.line {
            Some(line) => out.push_str(&format!("pin-toolkit: {file}:{line}: {message}\n")),
            None => out.push_str(&format!("pin-toolkit: {file}: {message}\n")),
        }
    }
    out
}

/// A fatal error for stderr: each line [`escape`]d (review M5 P1). A
/// multi-line text (a TOML parse error with its snippet) keeps its line
/// breaks; every other control or bidi character, from the repository or
/// not, is shown as its escape.
fn escape_lines(text: &str) -> String {
    text.split('\n').map(escape).collect::<Vec<_>>().join("\n")
}

/// A clap outcome that is not a parsed command line: help and version on
/// stdout (0), usage errors on stderr (2).
fn usage(e: &clap::Error) -> Output {
    let text = e.render().to_string();
    match e.kind() {
        clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion => Output {
            stdout: text,
            ..Output::default()
        },
        _ => Output {
            stderr: text,
            code: 2,
            ..Output::default()
        },
    }
}

/// `pin-toolkit plugins` (T-D27): per known plugin `{id}: {enabled |
/// disabled | not in this build}` (the state a run without a subcommand
/// would have), then per compiled kind `  {kind}: {on|off} — {help}`; and
/// the notices for stderr (an `only` id not in this build, L3).
fn plugins_listing(eff: &Effective) -> Result<(String, Vec<PlanNotice>), Fatal> {
    let plan = enable(eff, &Mode::Plugins)?;
    let enabled = plan.ids();
    let mut out = String::new();
    for k in &KNOWN {
        let Some(p) = compiled_plugin(k.id) else {
            out.push_str(&format!("{}: not in this build\n", k.id));
            continue;
        };
        let state = if enabled.contains(&k.id) {
            "enabled"
        } else {
            "disabled"
        };
        out.push_str(&format!("{}: {state}\n", k.id));
        let sel = selection(eff, p);
        for kind in p.kinds() {
            let on = if sel.kinds.contains(kind.id) {
                "on"
            } else {
                "off"
            };
            out.push_str(&format!("  {}: {on} — {}\n", kind.id, kind.help));
        }
    }
    Ok((out, plan.notices))
}

/// [`execute`] on a current-thread runtime (`Ctx` is not `Send`: the run is
/// never spawned), debug lines streamed live to stderr.
pub fn main_with(p: Process) -> Output {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(execute_with(p, |_| {}, DebugOut::Live)),
        Err(e) => Output {
            stderr: format!("pin-toolkit: cannot start the runtime: {e}\n"),
            code: 2,
            ..Output::default()
        },
    }
}

/// T17 (D528, D233): the group files not applied, once per run: the first
/// skip of each file across the projects, sorted by file (one message per
/// file, whichever projects skip it).
fn group_skips_once<'a>(
    skips: impl IntoIterator<Item = &'a config::GroupSkip>,
) -> Vec<config::GroupSkip> {
    let mut seen = BTreeSet::new();
    let mut once: Vec<config::GroupSkip> = skips
        .into_iter()
        .filter(|skip| seen.insert(skip.file.as_str()))
        .cloned()
        .collect();
    once.sort_by(|a, b| a.file.cmp(&b.file));
    once
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T22e (T17, D528): two projects that skip the same group file give one
    /// message for it; a second file is its own. Plant: no `seen` filter →
    /// three entries → red.
    #[test]
    fn group_skips_once_per_file() {
        use config::{GroupSkip, GroupSkipReason};
        let skip = |file: &str| GroupSkip {
            file: file.into(),
            dir: "G".into(),
            reason: GroupSkipReason::Untrusted,
        };
        let (g, h) = (skip("G/.pin-toolkit.toml"), skip("H/.pin-toolkit.toml"));
        assert_eq!(group_skips_once([&h, &g, &h]), vec![g.clone(), h.clone()]);
    }

    /// A global config with one `[hosts]` entry of every kind, and helm-repo
    /// entries with a variable unset or empty.
    const HOSTS: &str = r#"version = 1
[hosts."H.example:443"]
kind = "helm-repo"
username-env = "U"
password-env = "P"
[hosts."b.example:8443"]
kind = "helm-repo"
username-env = "U"
password-env = "UNSET"
[hosts."c.example"]
kind = "helm-repo"
username-env = "EMPTY"
password-env = "Q"
[hosts."d.example"]
kind = "helm-repo"
username-env = "U"
password-env = "EMPTY"
[hosts."g.example"]
kind = "gitlab"
token-env = "P"
[hosts."o.example"]
kind = "oci"
ca-file = "/c"
"#;

    fn host_vars() -> BTreeMap<String, String> {
        [
            ("U", "user"),
            ("P", "s3cr3t"),
            ("Q", "other"),
            ("EMPTY", ""),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .into()
    }

    type Logins<'a> = Vec<(&'a str, Option<(&'a str, &'a str)>)>;

    fn logins(found: &BTreeMap<String, Option<BasicAuth>>) -> Logins<'_> {
        (found.iter())
            .map(|(host, login)| {
                (
                    host.as_str(),
                    login.as_ref().map(|l| (&*l.user, &*l.password)),
                )
            })
            .collect()
    }

    /// The bindings of [`HOSTS`] with [`host_vars`], as the resolvers get
    /// them: keys as `RepoUrl::host_key`, and a host stays bound without a
    /// login (D738).
    const LOGINS: [(&str, Option<(&str, &str)>); 4] = [
        ("b.example:8443", None),
        ("c.example", None),
        ("d.example", None),
        ("h.example", Some(("user", "s3cr3t"))),
    ];

    /// Every password that is set, also that of a binding without a user
    /// (review-1 L2).
    const PASSWORDS: [&str; 2] = ["other", "s3cr3t"];

    #[test]
    fn helm_bindings_table() {
        let layer = config::global::parse(Path::new("/g.toml"), HOSTS).unwrap();
        let eff = Effective::fold(&[layer]);
        assert_eq!(logins(&helm_bindings(&eff, &host_vars())), LOGINS);
        assert_eq!(helm_passwords(&eff, &host_vars()), PASSWORDS);
    }

    /// The run hands the bindings of the run level to the resolvers, and a
    /// credential helper none of their passwords.
    #[cfg(unix)]
    #[tokio::test]
    async fn helm_bindings_reach_the_resolvers() {
        let dir = scratch("helm-bindings");
        let config = dir.join("global.toml");
        std::fs::write(
            &config,
            HOSTS.replace(
                "\n[hosts.\"o.example\"]\nkind = \"oci\"\nca-file = \"/c\"\n",
                "",
            ),
        )
        .unwrap();
        let mut env = host_vars();
        env.insert("HOME".into(), dir.join("home").display().to_string());
        // Names that a helper may see.
        for (name, value) in [("AWS_A", "s3cr3t"), ("AWS_B", "other"), ("AWS_C", "p")] {
            env.insert(name.into(), value.into());
        }
        let args = ["pin-toolkit", "--check", "--global-config"];
        let mut args: Vec<std::ffi::OsString> = args.map(Into::into).into();
        args.push(config.into());
        let p = Process {
            args,
            env,
            cwd: dir.clone(),
            git_ceiling: dir.parent().map(Path::to_path_buf),
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        let seen = std::cell::RefCell::new(None);
        let out = execute(p, |renv| {
            // `Debug` of the helper env names its variables only.
            let helper = format!("{:?}", renv.cred_locations.helper_env);
            *seen.borrow_mut() = Some((renv.helm_repos.clone(), helper));
        })
        .await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let (repos, helper) = seen.into_inner().expect("a run");
        assert_eq!(logins(&repos), LOGINS);
        assert_eq!(helper, r#"{"AWS_C", "HOME"}"#);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A fresh scratch folder under `.tmp/`.
    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A repo (a `.git/`) at `dir` whose `.gitignore` is a symlink.
    #[cfg(unix)]
    fn linked_gitignore(dir: &Path) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join("ignore.txt"), "*.log\n").unwrap();
        std::os::unix::fs::symlink("ignore.txt", dir.join(".gitignore")).unwrap();
    }

    /// D405 (T22 L4): an ignore file `FsFiles` did not read is the issue the
    /// walk emits for the same file, as shown to the user.
    #[cfg(unix)]
    #[test]
    fn not_read_maps_to_walk_issue() {
        let root = scratch("not_read_maps_to_walk_issue");
        linked_gitignore(&root);
        let found = walk::inputs(&root, &root, &[], walk::WalkOpts::default());
        let n = ignore_files::NotRead {
            path: root.join(".gitignore"),
            reason: "a symbolic link",
        };
        assert_eq!(found.warnings, [not_read_warning(&root, &root, &n)]);
        // Not under the project: shown as given, relative to the cwd.
        let outside = ignore_files::NotRead {
            path: root.parent().unwrap().join("global-ignore"),
            reason: "not readable",
        };
        let w = not_read_warning(&root, &root, &outside);
        assert_eq!(w.file, "../global-ignore");
        assert_eq!(w.message, "ignore file not read (not readable)");
    }

    /// V1e2a.T15 (D640, D647): a run looks for local copies in the listed
    /// folder its projects lie in: a folder over the cap is noted, once for
    /// both projects.
    #[cfg(feature = "gitlab-ci")]
    #[tokio::test]
    async fn local_copies_looked_for_in_group() {
        use local::tests::{process, scratch};
        let s = scratch("run-group");
        for rel in ["a", "b"] {
            s.dir(&format!("h/G/{rel}/.git"));
            s.write(
                &format!("h/G/{rel}/.gitlab-ci.yml"),
                "job: {script: [make]}\n",
            );
        }
        let groups = "version = 1\ntrusted-groups = [\"~/G\"]\n";
        s.write("h/cfg/pin-toolkit/config.toml", groups);
        let run = || async {
            let mut p = process(&s.0.join("h/G"), None);
            p.args = ["pin-toolkit", "-v", "--dry-run"]
                .map(OsString::from)
                .into();
            p.git_ceiling = Some(s.0.clone());
            for (var, dir) in [("HOME", "h"), ("XDG_CONFIG_HOME", "h/cfg")] {
                p.env
                    .insert(var.into(), s.0.join(dir).display().to_string());
            }
            let out = execute(p, |_| {}).await;
            assert_eq!(out.code, 0, "{out:?}");
            out.stderr.matches("the rest are not looked at").count()
        };
        assert_eq!(run().await, 0, "two entries");
        for n in 0..2047 {
            s.write(&format!("h/G/f{n}"), "");
        }
        assert_eq!(run().await, 1);
    }

    /// `FsFiles` names its files under the canonical root: through a
    /// symlinked project root they still show as the walk shows them, so
    /// the two warnings of one file stay one.
    #[cfg(unix)]
    #[test]
    fn not_read_under_a_symlinked_root_matches_the_walk() {
        let base = scratch("not_read_symlinked_root");
        linked_gitignore(&base.join("real"));
        let link = base.join("link");
        std::os::unix::fs::symlink("real", &link).unwrap();
        let found = walk::inputs(&link, &link, &[], walk::WalkOpts::default());
        let n = ignore_files::NotRead {
            path: base.join("real").canonicalize().unwrap().join(".gitignore"),
            reason: "a symbolic link",
        };
        assert_eq!(found.warnings, [not_read_warning(&link, &link, &n)]);
        assert_eq!(found.warnings[0].file, ".gitignore");
    }

    fn entry(file: &str, line: Option<usize>, message: &str) -> ErrorEntry {
        ErrorEntry {
            file: file.into(),
            line,
            message: message.into(),
        }
    }

    /// D246: no terminal object = [`NoTerminal`] (fail closed); only the
    /// real process has the real terminal.
    #[test]
    fn terminal_none_is_no_terminal() {
        let p = Process {
            args: vec![],
            env: BTreeMap::new(),
            cwd: PathBuf::from("/"),
            git_ceiling: None,
            owner_check: None,
            terminal: None,
            store_dir: None,
        };
        assert_eq!(format!("{:?}", p.terminal()), "NoTerminal");
        let real = Process::from_os().unwrap();
        let term = real.terminal.as_ref().map(|t| format!("{t:?}"));
        assert_eq!(term.as_deref(), Some("StdTerminal"));
        assert_eq!(format!("{:?}", real.terminal()), "StdTerminal");
    }

    #[test]
    fn walked_conflicts_are_file_errors() {
        let mut report = Report::new(vec![]);
        assert_eq!(report.exit_code(false), 0);
        let msg = "x.yml is claimed by p1 and p2 (narrow their `files` globs, or choose one: pin-toolkit <plugin> x.yml)";
        record_file_errors(&mut report, vec![("p1", entry("x.yml", None, msg))]);
        assert_eq!(report.exit_code(false), 2, "PR-L11: exit 2");
        assert_eq!(report.plugins["p1"].errors, [entry("x.yml", None, msg)]);
        assert_eq!(error_lines(&report), format!("pin-toolkit: x.yml: {msg}\n"));
    }

    /// Review-2 L7 and main: every enabled plugin has an entry; each
    /// plugin's errors are ordered by (file, line) whatever their origin
    /// (run errors, routing conflicts, walk errors), stderr likewise.
    #[test]
    fn finish_seeds_enabled_plugins_and_sorts_errors() {
        let mut report = Report::assemble(
            vec![],
            &["p1"],
            vec![
                ("p1", entry("b.yml", Some(9), "parse")),
                ("p1", entry("c.yml", None, "read")),
            ],
        );
        record_file_errors(
            &mut report,
            vec![
                ("p1", entry("b.yml", None, "conflict")),
                ("p1", entry("a/", None, "walk")),
                ("p1", entry("b.yml", Some(2), "parse")),
            ],
        );
        finish_report(&mut report, &["p1", "p2"]);
        assert_eq!(
            report
                .plugins
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["p1", "p2"]
        );
        assert!(report.plugins["p2"].errors.is_empty());
        assert_eq!(
            report.plugins["p1"].errors,
            [
                entry("a/", None, "walk"),
                entry("b.yml", None, "conflict"),
                entry("b.yml", Some(2), "parse"),
                entry("b.yml", Some(9), "parse"),
                entry("c.yml", None, "read"),
            ]
        );
        assert!(
            error_lines(&report)
                .starts_with("pin-toolkit: a/: walk\npin-toolkit: b.yml: conflict\n")
        );
        assert!(!report.ran.contains("p2"), "seeded entries did not run");
    }
}

/// P §11.5 / V §5.4 step 10: the L5 texts have one home, pin-core (V1e1a.T7,
/// §F.6; review L2).
use pin_core::follow::{L5_NONE_SENT, L5_SENT};

/// The text `send-followed-text` prints at the end of a run (V §5.4 step 10,
/// P §11.5, V1e1a.T7): the hosts text was sent to, or that none was.
pub(crate) fn l5_warning(on: bool, sent: &[String]) -> Option<String> {
    if !on {
        return None;
    }
    if sent.is_empty() {
        return Some(L5_NONE_SENT.to_string());
    }
    Some(format!("{L5_SENT} {}", sent.join(", ")))
}

#[cfg(test)]
mod l5_tests {
    use super::*;

    /// V1e1a.T7: the hosts text was sent to, sorted.
    #[test]
    fn l5_warning_names_sent_hosts() {
        let sent = vec!["a.example".to_string(), "b.example".to_string()];
        assert_eq!(
            l5_warning(true, &sent).as_deref(),
            Some(
                "send-followed-text is on: text from followed files was sent to a.example, b.example"
            )
        );
    }

    /// V1e1a.T7 (P §11.5, review L5): on, nothing sent: the none-sent text.
    #[test]
    fn l5_warning_when_nothing_sent() {
        assert_eq!(l5_warning(true, &[]).as_deref(), Some(L5_NONE_SENT));
    }

    /// V1e1a.T7 guard: off, no warning.
    #[test]
    fn no_l5_warning_when_off() {
        assert_eq!(l5_warning(false, &[]), None);
    }
}

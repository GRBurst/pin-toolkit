//! The projects of a run (P §5, D165): every git repository the walk
//! finds is its own project, with its own `.pin-toolkit.toml` and globs
//! relative to its own root. The walk assigns each input its project
//! ([`Input::project`]); this module groups the inputs and loads each
//! project's configuration once. No network, no walk.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use globset::GlobSet;
use pin_core::git::{self, Refused, Remote};
use pin_core::keys;
use pin_core::moved::MovedPolicy;
use pin_core::policy::{CiVars, OwnPath, OwnPathInputs, Policy, Trust, derive_own_path};
use pin_core::registry_host::{HostName, host_key, is_shared_saas};
use pin_core::report::{ErrorEntry, ProjectReport, Summary};
use pin_core::run::ProjectSettings;
use pin_core::term::escape;

use crate::Process;
use crate::cli::{Cli, Mode};
use crate::config::global::HostBinding;
use crate::config::{self, Decider, Effective, Fatal, Loaded, RunConfig};
use crate::defaults;
use crate::enable::{Plan, enable};
use crate::known::compiled;
use crate::walk::{self, Input, Routed};

/// One project: its root, how it is shown, its inputs and its
/// configuration (a config error is the project's, P §5.8).
pub struct Project {
    /// Normalised, like [`Input::project`].
    pub root: PathBuf,
    /// The root relative to the cwd (`.`, `..`, `../b`, `a`; P §5.5).
    pub display: String,
    pub inputs: Vec<Input>,
    pub loaded: Result<Loaded, ErrorEntry>,
    /// The `origin` remote of its repository, read from files before any
    /// network (P §11.2); `None` for a loose folder.
    pub origin: Option<Remote>,
    /// Why its origin was not read (T38 M2): a warning, no origin.
    pub origin_refused: Option<Refused>,
}

impl Project {
    /// A project without inputs yet; `display` = [`walk::shown`] of `root`
    /// from the cwd. Its origin is read only through git directories the
    /// current user or root owns ([`config::git_trusted`], D182).
    pub fn new(p: &Process, root: PathBuf, loaded: Result<Loaded, ErrorEntry>) -> Self {
        let (origin, origin_refused) = match git::origin(&root, |d| config::git_trusted(p, d)) {
            Ok(origin) => (origin, None),
            Err(refused) => (None, Some(refused)),
        };
        Self {
            display: walk::shown(&p.cwd, &root),
            origin,
            origin_refused,
            root,
            inputs: Vec::new(),
            loaded,
        }
    }
}

/// T38 M2, L2: the warning of a project whose origin was not read (its
/// display escaped; no value), or nothing.
pub fn origin_warning(project: &Project) -> String {
    let Some(refused) = project.origin_refused else {
        return String::new();
    };
    let why = match refused {
        Refused::Untrusted => "its git directory is not owned by you or root",
        Refused::NotRegular => "a git file (.git, commondir or config) is not a regular file",
        Refused::TooLarge => "a git file (.git, commondir or config) is larger than 1 MiB",
    };
    format!(
        "pin-toolkit: warning: project {}: {why}; origin not read (no own registry path)\n",
        escape(&project.display)
    )
}

/// The run-level inputs of every project's trust (M-C.T34): the run's
/// configuration (its `[hosts]` is the global file's; a repository cannot
/// set it), the primary GitLab host and the env map (CI variables).
pub struct RunTrust<'a> {
    pub run: &'a Effective,
    pub primary: &'a str,
    pub vars: &'a BTreeMap<String, String>,
}

/// One project's trust and own-path inputs (P §8.3, §11.2, §F.16; D193,
/// D211). `eff` is the project's configuration, `run` the run-level one:
/// `bound`, `registry_of` and `remote_reads` come from the global
/// `[hosts]` only, never from a repository's `gitlab-hosts`.
pub fn trust_inputs(
    eff: &Effective,
    run: &Effective,
    origin: Option<&Remote>,
    primary: &str,
    vars: &BTreeMap<String, String>,
) -> (Trust, OwnPathInputs) {
    let bound = bound_hosts(run);
    let origin_key = origin.and_then(remote_key);
    let ours = |k: &String| {
        !is_shared_saas(k) && (host_key(primary).as_ref() == Some(k) || bound.contains_key(k))
    };
    let trust = Trust {
        registries: eff.trusted_registries.clone(),
        gitlab_registry: eff.trust_gitlab_registry
            && origin_key.as_deref() != Some(defaults::PUBLIC_GITLAB),
        gitlab_server: (origin_key.as_ref())
            .filter(|k| ours(k))
            .and_then(|k| HostName::parse(k))
            .map(|n| (n.host().to_string(), n.port())),
        own_extra: eff.own.clone(),
    };
    let registry_of = run.hosts.iter().filter_map(|(h, b)| match b {
        HostBinding::Gitlab {
            registry: Some(r), ..
        } => Some((host_key(h)?, r.clone())),
        _ => None,
    });
    let own = OwnPathInputs {
        origin: origin.cloned(),
        primary: primary.to_string(),
        ci: CiVars::from_vars(vars),
        registry_of: registry_of.collect(),
        bound,
        remote_reads: config::remote_reads(run, primary),
        own_path_api: eff.own_path_api,
        api_built: cfg!(feature = "gitlab-ci"),
    };
    (trust, own)
}

/// The global `kind = "gitlab"` entries bound by `token-env` or
/// `registry` (not by `remote-reads` alone, P8.1-4): `host_key` → the
/// stored `[hosts]` key (D211).
fn bound_hosts(run: &Effective) -> BTreeMap<String, String> {
    let bound = |(h, b): (&String, &HostBinding)| match b {
        HostBinding::Gitlab {
            token_env,
            registry,
            ..
        } if token_env.is_some() || registry.is_some() => Some((host_key(h)?, h.clone())),
        _ => None,
    };
    run.hosts.iter().filter_map(bound).collect()
}

/// A remote's `host[:port]` in the [`host_key`] form.
fn remote_key(o: &Remote) -> Option<String> {
    match o.port {
        Some(p) => host_key(&format!("{}:{p}", o.host)),
        None => host_key(&o.host),
    }
}

/// The projects of `inputs`, sorted by display: `start` (the cwd's
/// project, loaded by the caller before the walk) is always one of them;
/// every other project is loaded once with [`crate::config::load_project`].
pub fn collect(
    p: &Process,
    cli: &Cli,
    run: &RunConfig,
    start: Project,
    inputs: Vec<Input>,
) -> Vec<Project> {
    let mut projects = vec![start];
    let mut index: BTreeMap<PathBuf, usize> = BTreeMap::from([(projects[0].root.clone(), 0)]);
    for input in inputs {
        let i = *index.entry(input.project.clone()).or_insert_with(|| {
            let root = input.project.clone();
            let loaded = config::load_project(p, run, &root, cli);
            projects.push(Project::new(p, root, loaded));
            projects.len() - 1
        });
        projects[i].inputs.push(input);
    }
    projects.sort_by(|a, b| a.display.cmp(&b.display));
    projects
}

/// One project ready to run: its plan, its routes and its settings
/// (policy, moved-tag guard, GitLab hosts), all built before any network
/// (P §5.8; D180: no `Fatal` can arise in the run loop after earlier
/// projects made requests).
pub struct Prepared<'a> {
    pub project: &'a Project,
    pub plan: Plan,
    pub routed: Routed,
    pub settings: ProjectSettings,
}

/// The projects ready to run, and the others with their config errors (P
/// §5.8, PD5: a project whose config fails is skipped, the run goes on).
pub struct Preparation<'a> {
    pub prepared: Vec<Prepared<'a>>,
    pub config_errors: Vec<(&'a Project, ErrorEntry)>,
}

/// Each project's plan (from its own configuration), its inputs routed by
/// that plan's globs (`forced`: a plugin subcommand claims every explicit
/// file) and its compiled `MovedPolicy`, in project order. A project
/// whose config fails is not prepared; its error is collected. Fatal: an
/// explicit file no plugin claims, and an error without a repo file to
/// name (only run-level settings, which the run plan already checked).
pub fn prepare<'a>(
    projects: &'a [Project],
    mode: &Mode,
    forced: Option<&'static str>,
    rt: &RunTrust,
) -> Result<Preparation<'a>, Fatal> {
    let mut out = Preparation {
        prepared: Vec::new(),
        config_errors: Vec::new(),
    };
    for project in projects {
        match prepare_one(project, mode, forced, rt)? {
            Ok(prepared) => out.prepared.push(prepared),
            Err(e) => out.config_errors.push((project, e)),
        }
    }
    Ok(out)
}

/// One project: `Ok(Err(e))` is the project's config error.
fn prepare_one<'a>(
    project: &'a Project,
    mode: &Mode,
    forced: Option<&'static str>,
    rt: &RunTrust,
) -> Result<Result<Prepared<'a>, ErrorEntry>, Fatal> {
    let loaded = match &project.loaded {
        Ok(loaded) => loaded,
        Err(e) => return Ok(Err(e.clone())),
    };
    // An enable or moved-tags error stems from the project's own file:
    // CLI/env selection errors failed once through the run plan (review L9).
    let own = |message: String| match &loaded.repo_file {
        Some(file) => Ok(Err(ErrorEntry {
            file: file.clone(),
            line: None,
            message,
        })),
        None => Err(Fatal(message)),
    };
    let eff = &loaded.eff;
    let plan = match enable(eff, mode) {
        Ok(plan) => plan,
        Err(Fatal(message)) => return own(message),
    };
    let claims: Vec<(&'static str, &GlobSet)> =
        plan.plugins.iter().map(|(p, _, g)| (p.id(), g)).collect();
    let routed = walk::route(project.inputs.clone(), &claims, forced)?;
    let origin = project.origin.as_ref();
    let trust = trust_inputs(eff, rt.run, origin, rt.primary, rt.vars);
    let settings = match settings(eff, &crate::gitlab_hosts(eff), trust) {
        Ok(settings) => settings,
        Err(message) => return own(message),
    };
    Ok(Ok(Prepared {
        project,
        plan,
        routed,
        settings,
    }))
}

/// One project's settings from its configuration (P §8.9, D198): the
/// policy of its rules (defaults, then each layer's base settings and
/// `[[pin.rules]]`) with its `trust`, its own-path inputs, its compiled
/// moved-tag guard, its GitLab `hosts`. `Err`: the moved-tags rules'
/// error (the repo layer already checked them with its file name).
pub fn settings(
    eff: &Effective,
    hosts: &BTreeSet<String>,
    (trust, own): (Trust, OwnPathInputs),
) -> Result<ProjectSettings, String> {
    let moved = MovedPolicy::compile(eff.moved.clone())
        .map_err(|e| format!("{}.{e}", keys::name::MOVED_TAGS))?;
    // `Policy::new` sorts by `Rule::key` alone, the fold also by layer
    // position within a rank: equal while each rank has one layer with
    // rules (Lane A review N6).
    debug_assert!(eff.rules.is_sorted_by_key(|r| r.key));
    let policy = Policy::new(defaults::PIN, eff.rules.clone(), Arc::new(trust));
    Ok(ProjectSettings {
        policy: Arc::new(policy),
        moved,
        hosts: hosts.clone(),
        own,
    })
}

/// The JSON `projects` (P §5.6, D166, D167): the projects in `reported`
/// (by root: those with a routed file or a config error) with their
/// summaries, in display order; `repo_file` = the file read or failed.
pub fn reports(projects: &[Project], mut reported: BTreeMap<&Path, Summary>) -> Vec<ProjectReport> {
    let report = |project: &Project| {
        Some(ProjectReport {
            root: project.display.clone(),
            group_files: vec![],
            repo_file: match &project.loaded {
                Ok(loaded) => loaded.repo_file.clone(),
                Err(e) => Some(e.file.clone()),
            },
            summary: reported.remove(project.root.as_path())?,
        })
    };
    projects.iter().filter_map(report).collect()
}

/// D172 (P §5.3, PD4): one warning per project other than the start
/// (root `start_root`) whose own `walk.gitignore` differs from `used`, the
/// value the run's one walk used; displays escaped. No re-walk.
pub fn gitignore_warnings(projects: &[Project], start_root: &Path, used: bool) -> String {
    let start = projects.iter().find(|p| p.root == start_root);
    let start = escape(&start.expect("the start project is collected").display);
    let warning = |p: &Project| {
        let own = p.loaded.as_ref().ok()?.eff.gitignore;
        (p.root != start_root && own != used).then(|| {
            format!(
                "pin-toolkit: warning: project {}: {} = {own} from its config does not apply \
                 in a run started in {start}; run inside it\n",
                escape(&p.display),
                keys::name::WALK_GITIGNORE
            )
        })
    };
    projects.iter().filter_map(warning).collect()
}

/// The stderr lines of a run that print at most once each (D169, P §5.10):
/// a line is told by its text, the first sight wins.
#[derive(Default)]
pub struct Once(BTreeSet<String>);

impl Once {
    /// `line` and its newline, or nothing when the run printed it before.
    pub fn line(&mut self, line: String) -> String {
        if self.0.contains(&line) {
            return String::new();
        }
        let text = format!("{line}\n");
        self.0.insert(line);
        text
    }
}

/// One project's configuration warnings (P §5.10): the repository file
/// `--no-config`, `--config` or `PIN_TOOLKIT_CONFIG` bypasses (escaped),
/// then the env and CLI values that weaken a guard; each text once per
/// run. A project whose config failed has none.
pub fn config_warnings(p: &Process, cli: &Cli, project: &Project, once: &mut Once) -> String {
    let Ok(loaded) = &project.loaded else {
        return String::new();
    };
    let bypassed = config::repo_bypassed(p, &project.root, cli, &loaded.layers)
        .map(|w| format!("pin-toolkit: warning: {}", escape(&w)));
    let weakened = config::guard_weakened(&loaded.layers)
        .into_iter()
        .map(|w| format!("pin-toolkit: warning: {w}"));
    bypassed
        .into_iter()
        .chain(weakened)
        .map(|line| once.line(line))
        .collect()
}

/// D177 (P §5.10, orchestrator M4(a)): a project other than the start
/// (root `start_root`) with at least one route runs under its own guards;
/// one warning per such project whose guard keys are weaker than the start
/// project's (`run_eff` when its config failed), base or per cell of the
/// selector grid; after it one warning per rule of its repository file
/// that decides a cell weaker than the start project's (D210, revised: T38
/// M1, [`config::weaker_than_start`]). Keys only, never a value (D125);
/// displays escaped.
pub fn weaker_guards(
    projects: &[Project],
    prepared: &[Prepared],
    start_root: &Path,
    run_eff: &Effective,
    once: &mut Once,
) -> String {
    let start = projects.iter().find(|p| p.root == start_root);
    let start = start.expect("the start project is collected");
    let base = start.loaded.as_ref().map_or(run_eff, |l| &l.eff);
    let start = escape(&start.display);
    let warnings = |pr: &Prepared| {
        if pr.project.root == start_root || pr.routed.routes.is_empty() {
            return vec![];
        }
        let Ok(loaded) = &pr.project.loaded else {
            return vec![];
        };
        let display = escape(&pr.project.display);
        let line = |what: String, keys: Vec<&str>| {
            format!(
                "pin-toolkit: warning: project {display}: its {what} weakens {} compared \
                 with the start project {start}; its own config applies to its files",
                keys.join(", ")
            )
        };
        let source = |d: Decider| match d {
            Decider::Config => "config".to_string(),
            Decider::Rule(i) => format!("{}[{i}]", keys::name::PIN_RULES),
        };
        let weaker = config::weaker_than_start(&loaded.eff, base).into_iter();
        weaker.map(|(d, keys)| line(source(d), keys)).collect()
    };
    let lines = prepared.iter().flat_map(warnings);
    lines.map(|line| once.line(line)).collect()
}

/// P §11.4, D209: per project with `trust-gitlab-registry`, a warning when
/// it has no effect because the own registry path stays unknown with
/// `own-path-api = false` (decided offline, [`derive_own_path`]); on a
/// gitlab.com origin a `-v` note. Displays escaped; each text once per run.
pub fn gitlab_registry_warnings(prepared: &[Prepared], verbose: bool, once: &mut Once) -> String {
    let line = |pr: &Prepared| {
        let eff = &pr.project.loaded.as_ref().ok()?.eff;
        let own = &pr.settings.own;
        let key = own.origin.as_ref().and_then(remote_key)?;
        if !eff.trust_gitlab_registry {
            return None;
        }
        let display = escape(&pr.project.display);
        if key == defaults::PUBLIC_GITLAB {
            return verbose.then(|| {
                format!(
                    "pin-toolkit: note: project {display}: {} has no effect on gitlab.com",
                    keys::name::TRUST_GITLAB_REGISTRY
                )
            });
        }
        let unknown = OwnPath::Unknown {
            reason: format!("{} = false", keys::name::OWN_PATH_API),
            warn: false,
        };
        (derive_own_path(own) == unknown).then(|| {
            format!(
                "pin-toolkit: warning: project {display}: {} has no effect: the own \
                 registry path is unknown ({} = false; set registry in [hosts.\"{}\"] of \
                 the global config)",
                keys::name::TRUST_GITLAB_REGISTRY,
                keys::name::OWN_PATH_API,
                escape(&key)
            )
        })
    };
    let lines = prepared.iter().filter_map(line);
    lines.map(|line| once.line(line)).collect()
}

/// A plan's notices (escaped), each once per run.
pub fn notices(plan: &Plan, once: &mut Once) -> String {
    let line = |n: &String| once.line(format!("pin-toolkit: {}", escape(n)));
    plan.notices.iter().map(line).collect()
}

/// The plugin ids of the report (D176, review M3): those of the start
/// project's plan (root `start_root`) and of every project with at least
/// one route, in `compiled()` order. A nested project without routes never
/// widens the JSON `plugins`. Without a start plan (its config failed,
/// M-P.T10) an empty union is `run_plan`'s ids: a lone config error still
/// lists every enabled plugin (D46); a start plan that enables nothing
/// stays empty, as today.
pub fn union_ids(prepared: &[Prepared], start_root: &Path, run_plan: &Plan) -> Vec<&'static str> {
    let reported = prepared
        .iter()
        .filter(|pr| pr.project.root == start_root || !pr.routed.routes.is_empty());
    let used: Vec<&'static str> = reported.flat_map(|pr| pr.plan.ids()).collect();
    let ids: Vec<&'static str> = compiled()
        .iter()
        .map(|p| p.id())
        .filter(|id| used.contains(id))
        .collect();
    let start_planned = prepared.iter().any(|pr| pr.project.root == start_root);
    if ids.is_empty() && !start_planned {
        run_plan.ids()
    } else {
        ids
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::config::{load_project, load_run};
    use crate::walk::WalkOpts;

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/` without `.git`:
    /// the `.git` lookups of [`run`] stop at it (the ceiling).
    fn tmp(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// An empty `.git/` in each of `dirs` below `g`.
    fn git(g: &Path, dirs: &[&str]) {
        for d in dirs {
            std::fs::create_dir_all(g.join(d).join(".git")).unwrap();
        }
    }

    /// The process of `pin-toolkit {argv}` in `cwd`, empty env (no global
    /// file), and its parsed command line.
    fn process_in(cwd: &Path, argv: &[&str]) -> (Process, Cli) {
        let mut args = vec![OsString::from("pin-toolkit")];
        args.extend(argv.iter().map(OsString::from));
        let (cli, _) = crate::cli::parse(&args).unwrap();
        let p = Process {
            args,
            env: Default::default(),
            cwd: cwd.to_path_buf(),
            git_ceiling: None,
            owner_check: None,
        };
        (p, cli)
    }

    /// The walked inputs and the collected projects of `pin-toolkit
    /// {argv}` in `cwd`, `.git` lookups stopped at `g` (as the run does).
    fn run(g: &Path, cwd: &Path, argv: &[&str]) -> (Vec<Input>, Vec<Project>) {
        let (p, cli) = process_in(cwd, argv);
        let run = load_run(&p, &cli).unwrap();
        let below = walk::git_root_below(cwd, Some(g), |x| x.exists());
        let root = walk::normalize(&below.unwrap_or_else(|| cwd.to_path_buf()));
        let start = Project::new(&p, root.clone(), load_project(&p, &run, &root, &cli));
        let found = walk::inputs_in(cwd, &root, cli.paths(), WalkOpts::default(), Some(g));
        let inputs = found.files.clone();
        (inputs, collect(&p, &cli, &run, start, found.files))
    }

    /// [`prepare`] with the run-level trust inputs of a run without
    /// config files or env (M-C.T34: only the signature grew).
    fn prepare_offline<'a>(
        projects: &'a [Project],
        mode: &Mode,
        forced: Option<&'static str>,
    ) -> Result<Preparation<'a>, Fatal> {
        let run = Effective::fold(&[]);
        let vars = BTreeMap::new();
        let rt = RunTrust {
            run: &run,
            primary: "gitlab.com",
            vars: &vars,
        };
        prepare(projects, mode, forced, &rt)
    }

    fn displays(projects: &[Project]) -> Vec<&str> {
        projects.iter().map(|p| p.display.as_str()).collect()
    }

    /// §G.2 tree P3 (repo a with the nested repo `vendor/c`) and a sibling
    /// repo b named explicitly: three projects, each input in exactly the
    /// project its walk assigned, the union all inputs.
    #[test]
    fn inputs_grouped_by_project() {
        let g = tmp("projects-grouped");
        git(&g, &["a", "a/vendor/c", "b"]);
        for f in [
            "a/.gitlab-ci.yml",
            "a/vendor/c/.gitlab-ci.yml",
            "b/.gitlab-ci.yml",
        ] {
            write(&g, f, "image: alpine:3.20\n");
        }
        write(
            &g,
            "a/vendor/c/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nrun = false\n",
        );
        let (inputs, projects) = run(&g, &g.join("a"), &[".", "../b"]);
        assert_eq!(displays(&projects), [".", "../b", "vendor/c"]);
        let mut grouped = Vec::new();
        for pr in &projects {
            assert!(!pr.inputs.is_empty(), "{}", pr.display);
            for i in &pr.inputs {
                assert_eq!(i.project, pr.root, "{}", i.display);
            }
            grouped.extend(pr.inputs.iter().cloned());
        }
        let key = |i: &Input| i.path.clone();
        let (mut want, mut got) = (inputs, grouped);
        want.sort_by_key(key);
        got.sort_by_key(key);
        assert_eq!(got, want);
    }

    /// D165: the start project is collected even when it holds no input.
    #[test]
    fn start_project_always_present() {
        let g = tmp("projects-start");
        git(&g, &["a", "b"]);
        write(&g, "b/x.yml", "");
        let (_, projects) = run(&g, &g.join("a"), &["../b/x.yml"]);
        assert_eq!(displays(&projects), [".", "../b"]);
        assert_eq!(projects[0].root, g.join("a"));
        assert!(projects[0].inputs.is_empty());
        assert_eq!(projects[1].inputs.len(), 1);
    }

    /// P §5.9: projects run in display order (not root path order: from b,
    /// `.` (b) comes before `../a`).
    #[test]
    fn projects_sorted_by_display() {
        let g = tmp("projects-sorted");
        git(&g, &["a", "b"]);
        write(&g, "a/.gitlab-ci.yml", "");
        write(&g, "b/.gitlab-ci.yml", "");
        let (_, from_a) = run(&g, &g.join("a"), &[".", "../b"]);
        assert_eq!(displays(&from_a), [".", "../b"]);
        let (_, from_b) = run(&g, &g.join("b"), &[".", "../a"]);
        assert_eq!(displays(&from_b), [".", "../a"]);
        let (_, from_g) = run(&g, &g, &[]);
        assert_eq!(displays(&from_g), [".", "a", "b"]);
    }

    /// P §5.8: each project folds its own repository file; a broken one is
    /// that project's error, named relative to the cwd.
    #[test]
    fn config_loaded_per_project() {
        let g = tmp("projects-config");
        git(&g, &["a", "a/vendor/c", "b"]);
        for f in [
            "a/.gitlab-ci.yml",
            "a/vendor/c/.gitlab-ci.yml",
            "b/.gitlab-ci.yml",
        ] {
            write(&g, f, "image: alpine:3.20\n");
        }
        write(
            &g,
            "a/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nignore = [\"alpine*\"]\n",
        );
        write(&g, "a/vendor/c/.pin-toolkit.toml", "version = 2\n");
        let (_, projects) = run(&g, &g.join("a"), &[".", "../b"]);
        assert_eq!(displays(&projects), [".", "../b", "vendor/c"]);
        let eff = |i: usize| &projects[i].loaded.as_ref().unwrap().eff;
        let ignore = |i: usize| {
            eff(i)
                .plugins
                .get("gitlab-ci")
                .map(|pl| pl.ignore.clone())
                .unwrap_or_default()
        };
        assert_eq!(ignore(0), ["alpine*"]);
        assert!(ignore(1).is_empty());
        let err = projects[2].loaded.as_ref().unwrap_err();
        assert_eq!(err.file, "vendor/c/.pin-toolkit.toml");
        assert_eq!(err.message, "unsupported version (expected 1)");
    }

    /// `(display, plugin)` per route of `pr`.
    #[cfg(feature = "gitlab-ci")]
    fn routes(pr: &Prepared) -> Vec<(String, &'static str)> {
        let routes = pr.routed.routes.iter();
        routes.map(|(i, id)| (i.display.clone(), *id)).collect()
    }

    /// P §5.1: each project's inputs are routed by its own plan's globs.
    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn routes_use_each_project_plan() {
        let g = tmp("projects-routes");
        git(&g, &["a", "b"]);
        write(
            &g,
            "a/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nfiles = [\"ci.yml\"]\n",
        );
        for f in ["a/ci.yml", "b/ci.yml", "b/.gitlab-ci.yml"] {
            write(&g, f, "image: alpine:3.20\n");
        }
        let (_, projects) = run(&g, &g, &[]);
        let prepared = prepare_offline(&projects, &Mode::All, None)
            .unwrap()
            .prepared;
        let got: Vec<_> = prepared
            .iter()
            .map(|pr| (pr.project.display.as_str(), routes(pr)))
            .collect();
        assert_eq!(
            got,
            [
                (".", vec![]),
                ("a", vec![("a/ci.yml".to_string(), "gitlab-ci")]),
                ("b", vec![("b/.gitlab-ci.yml".to_string(), "gitlab-ci")]),
            ]
        );
    }

    /// An explicit file no plugin claims stays fatal, text unchanged.
    #[test]
    fn explicit_unclaimed_is_fatal() {
        let g = tmp("projects-unclaimed");
        git(&g, &["a"]);
        write(&g, "a/x.txt", "");
        let (_, projects) = run(&g, &g.join("a"), &["x.txt"]);
        let err = prepare_offline(&projects, &Mode::All, None).err();
        assert_eq!(
            err,
            Some(Fatal(
                "no plugin claims x.txt (choose one: pin-toolkit <plugin> x.txt)".into()
            ))
        );
    }

    /// A plugin subcommand claims an explicit file of another project.
    #[cfg(feature = "gitlab-ci")]
    #[test]
    fn forced_plugin_routes_explicit() {
        let g = tmp("projects-forced");
        git(&g, &["a", "b"]);
        write(&g, "b/x.txt", "image: alpine:3.20\n");
        let (_, projects) = run(&g, &g.join("a"), &["gitlab-ci", "../b/x.txt"]);
        let mode = Mode::Plugin("gitlab-ci");
        let prepared = prepare_offline(&projects, &mode, Some("gitlab-ci"))
            .unwrap()
            .prepared;
        let got: Vec<_> = prepared.iter().map(routes).collect();
        assert_eq!(got, [vec![], vec![("../b/x.txt".to_string(), "gitlab-ci")]]);
    }

    /// D176 (review M3): the start project's plan and those of projects
    /// with routes; a nested project without routes adds nothing; a start
    /// plan that enables nothing stays empty (no run-plan fallback while
    /// the start project has a plan).
    #[cfg(all(feature = "gitlab-ci", feature = "helm"))]
    #[test]
    fn union_ids_start_and_routed_projects() {
        let g = tmp("projects-union");
        git(&g, &["a", "a/vendor/c", "b"]);
        let helm_off = "version = 1\n[plugins.helm]\nrun = false\n";
        write(&g, "a/.pin-toolkit.toml", helm_off);
        write(&g, "a/.gitlab-ci.yml", "image: alpine:3.20\n");
        write(&g, "a/vendor/c/README.md", "");
        let (p, cli) = process_in(&g.join("a"), &[]);
        let run_eff = load_run(&p, &cli).unwrap().eff();
        let run_plan = enable(&run_eff, &Mode::All).unwrap();
        let (_, projects) = run(&g, &g.join("a"), &[]);
        let prepared = prepare_offline(&projects, &Mode::All, None)
            .unwrap()
            .prepared;
        assert_eq!(displays(&projects), [".", "vendor/c"]);
        assert_eq!(union_ids(&prepared, &g.join("a"), &run_plan), ["gitlab-ci"]);
        write(&g, "a/vendor/c/x.gitlab-ci.yml", "image: alpine:3.20\n");
        let (_, projects) = run(&g, &g.join("a"), &[]);
        let prepared = prepare_offline(&projects, &Mode::All, None)
            .unwrap()
            .prepared;
        let ids = union_ids(&prepared, &g.join("a"), &run_plan);
        assert_eq!(ids, ["gitlab-ci", "helm"]);
        let all_off =
            "version = 1\n[plugins.helm]\nrun = false\n[plugins.gitlab-ci]\nrun = false\n";
        write(&g, "b/.pin-toolkit.toml", all_off);
        let (_, projects) = run(&g, &g.join("b"), &[]);
        let prepared = prepare_offline(&projects, &Mode::All, None)
            .unwrap()
            .prepared;
        assert!(union_ids(&prepared, &g.join("b"), &run_plan).is_empty());
    }

    /// D180: each project's `MovedPolicy` is compiled from its own
    /// configuration in `prepare` (`MovedPolicy` has no `PartialEq`).
    #[test]
    fn moved_compiled_per_project() {
        let g = tmp("projects-moved");
        git(&g, &["a", "b"]);
        write(
            &g,
            "a/.pin-toolkit.toml",
            "version = 1\n[moved-tags]\ngit-exact = \"quiet\"\n",
        );
        write(&g, "a/x.txt", "");
        write(&g, "b/x.txt", "");
        let (_, projects) = run(&g, &g, &[]);
        let prepared = prepare_offline(&projects, &Mode::All, None)
            .unwrap()
            .prepared;
        let debug = |m: &MovedPolicy| format!("{m:?}");
        let own = |pr: &Prepared| {
            let eff = &pr.project.loaded.as_ref().unwrap().eff;
            debug(&MovedPolicy::compile(eff.moved.clone()).unwrap())
        };
        assert_eq!(prepared.len(), 3);
        for pr in &prepared {
            assert_eq!(debug(&pr.settings.moved), own(pr), "{}", pr.project.display);
        }
        assert_ne!(
            debug(&prepared[1].settings.moved),
            debug(&prepared[2].settings.moved)
        );
    }

    /// The run-level and the project's configuration of the repo `p` in a
    /// fresh `name` folder: `global` as the global file, `repo` as its
    /// `.pin-toolkit.toml` (none when empty), `argv` and `vars` (M-C.T34).
    fn effs(
        name: &str,
        global: &str,
        repo: &str,
        argv: &[&str],
        vars: &[(&str, &str)],
    ) -> (Effective, Effective) {
        let g = tmp(name);
        git(&g, &["p"]);
        let root = g.join("p");
        if !repo.is_empty() {
            write(&root, ".pin-toolkit.toml", &format!("version = 1\n{repo}"));
        }
        let global = format!("version = 1\n{global}");
        write(&g, "xdg/pin-toolkit/config.toml", &global);
        let (mut p, cli) = process_in(&root, argv);
        p.env = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let xdg = g.join("xdg").display().to_string();
        p.env.insert("XDG_CONFIG_HOME".into(), xdg);
        let run = load_run(&p, &cli).unwrap();
        let eff = load_project(&p, &run, &root, &cli).unwrap().eff;
        (run.eff(), eff)
    }

    fn remote(url: &str) -> Remote {
        git::parse_remote_url(url).unwrap_or_else(|| panic!("{url} parses"))
    }

    fn gitlab_entry(host: &str, line: &str) -> String {
        format!("[hosts.\"{host}\"]\nkind = \"gitlab\"\n{line}\n")
    }

    const OTHER: &str = "https://git.other.example/g/p.git";
    const OTHER_HOSTS: &str = "[plugins.gitlab-ci]\ngitlab-hosts = [\"git.other.example\"]\n";

    /// M-C.T34, PT-C19 config (P §8.3, P5-5, P8.1-4; D193): the origin
    /// server is ours when it is the primary or bound in the global
    /// `[hosts]` (token-env or registry), never gitlab.com, never by a
    /// repository's `gitlab-hosts` or a remote-reads-only entry;
    /// `trusted-registries` holds env and CLI entries; the gitlab.com
    /// registry is never trusted whole.
    #[test]
    fn ours_gitlab_server_and_additions() {
        let server = |global: &str, repo: &str, url: &str, primary: &str| {
            let (run, eff) = effs("trust-server", global, repo, &[], &[]);
            let (trust, _) =
                trust_inputs(&eff, &run, Some(&remote(url)), primary, &BTreeMap::new());
            trust.gitlab_server
        };
        let some = |h: &str| Some((h.to_string(), None));
        let primary = "gitlab.example.com";
        let own = "https://gitlab.example.com/g/p.git";
        assert_eq!(server("", "", own, primary), some(primary));
        assert_eq!(
            server("", "", "https://gitlab.com/g/p.git", "gitlab.com"),
            None
        );
        assert_eq!(server("", OTHER_HOSTS, OTHER, primary), None);
        let token = gitlab_entry("git.other.example", "token-env = \"T\"");
        assert_eq!(
            server(&token, OTHER_HOSTS, OTHER, primary),
            some("git.other.example")
        );
        let registry = gitlab_entry("git.other.example", "registry = \"r.other.example\"");
        assert_eq!(
            server(&registry, "", OTHER, primary),
            some("git.other.example")
        );
        let reads = gitlab_entry("git.other.example", "remote-reads = true");
        assert_eq!(server(&reads, OTHER_HOSTS, OTHER, primary), None, "P8.1-4");
        let (run, eff) = effs(
            "trust-registries",
            "",
            "",
            &["--trusted-registry", "c.example"],
            &[("PIN_TOOLKIT_TRUSTED_REGISTRIES", "a.example,b.example")],
        );
        let (trust, _) = trust_inputs(&eff, &run, None, primary, &BTreeMap::new());
        let got: Vec<String> = trust.registries.iter().map(ToString::to_string).collect();
        for want in ["a.example", "b.example", "c.example"] {
            assert!(got.iter().any(|g| g == want), "{want} in {got:?}");
        }
        let (run, eff) = effs(
            "trust-glreg",
            "trust-gitlab-registry = true\n",
            "",
            &[],
            &[],
        );
        let flag = |url: &str| {
            let (trust, _) =
                trust_inputs(&eff, &run, Some(&remote(url)), primary, &BTreeMap::new());
            trust.gitlab_registry
        };
        assert!(flag(own));
        assert!(!flag("https://gitlab.com/g/p.git"));
        assert!(!flag("https://GitLab.com:443/g/p.git"));
    }

    /// M-C.T34 property (§E): the repository layer never changes `bound`,
    /// `registry_of` or `remote_reads`, whatever its `gitlab-hosts`.
    #[test]
    fn trust_inputs_global_only() {
        let global = [
            gitlab_entry("git.other.example", "token-env = \"T\""),
            gitlab_entry("gitlab.example.com", "registry = \"registry.example.com\""),
            gitlab_entry("reads.example", "remote-reads = true"),
        ]
        .concat();
        let inputs = |repo: &str| {
            let (run, eff) = effs("trust-global-only", &global, repo, &[], &[]);
            let origin = remote(OTHER);
            let (_, own) = trust_inputs(
                &eff,
                &run,
                Some(&origin),
                "gitlab.example.com",
                &BTreeMap::new(),
            );
            (own.bound, own.registry_of, own.remote_reads)
        };
        let want = inputs("");
        assert_eq!(
            want.0,
            BTreeMap::from([
                (
                    "git.other.example".to_string(),
                    "git.other.example".to_string()
                ),
                (
                    "gitlab.example.com".to_string(),
                    "gitlab.example.com".to_string()
                ),
            ])
        );
        let registries: Vec<String> = want.1.iter().map(|(h, r)| format!("{h}={r}")).collect();
        assert_eq!(registries, ["gitlab.example.com=registry.example.com"]);
        let reads: Vec<&String> = want.2.hosts.keys().collect();
        assert_eq!(reads, ["gitlab.example.com", "reads.example"]);
        for hosts in [
            "[\"git.other.example\"]",
            "[\"evil.example.com\", \"reads.example\"]",
            "[]",
        ] {
            let repo = format!("[plugins.gitlab-ci]\ngitlab-hosts = {hosts}\n");
            assert_eq!(inputs(&repo), want, "{hosts}");
        }
    }

    /// M-C.T34: the CI variables reach pin-core as the env map; the other
    /// inputs are the project's config and the run's primary.
    #[test]
    fn ci_vars_mapped() {
        let vars = [
            ("CI", "true"),
            ("GITLAB_CI", "true"),
            ("CI_PROJECT_PATH", "g/p"),
            ("CI_SERVER_HOST", "gitlab.example.com"),
            ("CI_REGISTRY_IMAGE", "registry.example.com/g/p"),
        ];
        let map: BTreeMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let (run, eff) = effs("trust-ci", "own-path-api = true\n", "", &[], &[]);
        let origin = remote("https://gitlab.example.com/g/p.git");
        let (_, own) = trust_inputs(&eff, &run, Some(&origin), "gitlab.example.com", &map);
        assert_eq!(own.ci, CiVars::from_vars(&map));
        assert!(own.ci.gitlab_ci);
        assert_eq!(
            own.ci.registry_image.as_deref(),
            Some("registry.example.com/g/p")
        );
        assert_eq!(own.origin, Some(origin));
        assert_eq!(own.primary, "gitlab.example.com");
        assert!(own.own_path_api);
    }

    /// M-C.T34, D211 (review M7): every host comparison is by `host_key`.
    #[test]
    fn host_keys_443() {
        let (run, eff) = effs("trust-443", "", "", &[], &[]);
        let at_443 = Remote {
            host: "gitlab.example.com".into(),
            port: Some(443),
            path: "g/p".into(),
        };
        let none = BTreeMap::new();
        let (trust, _) = trust_inputs(&eff, &run, Some(&at_443), "gitlab.example.com", &none);
        assert_eq!(
            trust.gitlab_server,
            Some(("gitlab.example.com".into(), None))
        );
        let origin = remote("https://gitlab.example.com/g/p.git");
        let (trust, _) = trust_inputs(&eff, &run, Some(&origin), "GitLab.Example.com:443", &none);
        assert_eq!(
            trust.gitlab_server,
            Some(("gitlab.example.com".into(), None))
        );
        let (trust, _) = trust_inputs(&eff, &run, Some(&at_443), "gitlab.com", &none);
        assert_eq!(trust.gitlab_server, None);
        let global = gitlab_entry("gitlab.example.com:443", "token-env = \"T\"");
        let (run, eff) = effs("trust-443-bound", &global, "", &[], &[]);
        let (trust, own) = trust_inputs(&eff, &run, Some(&at_443), "gitlab.com", &none);
        assert_eq!(
            own.bound,
            BTreeMap::from([("gitlab.example.com".into(), "gitlab.example.com:443".into())])
        );
        assert_eq!(
            trust.gitlab_server,
            Some(("gitlab.example.com".into(), None))
        );
    }

    /// D213: a requested remote read is possible only with the gitlab-ci
    /// plugin compiled in.
    #[test]
    fn api_built_follows_the_plugin() {
        let (run, eff) = effs("trust-built", "", "", &[], &[]);
        let (_, own) = trust_inputs(&eff, &run, None, "gitlab.com", &BTreeMap::new());
        assert_eq!(own.api_built, cfg!(feature = "gitlab-ci"));
    }
}

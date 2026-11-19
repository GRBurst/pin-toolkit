//! The projects of a run (P §5, D165): every git repository the walk
//! finds is its own project, with its own `.pin-toolkit.toml` and globs
//! relative to its own root. The walk assigns each input its project
//! ([`Input::project`]); this module groups the inputs and loads each
//! project's configuration once. No network, no walk.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::report::ErrorEntry;

use crate::Process;
use crate::cli::Cli;
use crate::config::{self, Loaded, RunConfig};
use crate::walk::{self, Input};

/// One project: its root, how it is shown, its inputs and its
/// configuration (a config error is the project's, P §5.8).
pub struct Project {
    /// Normalised, like [`Input::project`].
    pub root: PathBuf,
    /// The root relative to the cwd (`.`, `..`, `../b`, `a`; P §5.5).
    pub display: String,
    pub inputs: Vec<Input>,
    pub loaded: Result<Loaded, ErrorEntry>,
}

impl Project {
    /// A project without inputs yet; `display` = [`walk::shown`] of `root`.
    pub fn new(cwd: &Path, root: PathBuf, loaded: Result<Loaded, ErrorEntry>) -> Self {
        Self {
            display: walk::shown(cwd, &root),
            root,
            inputs: Vec::new(),
            loaded,
        }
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
            projects.push(Project::new(&p.cwd, root, loaded));
            projects.len() - 1
        });
        projects[i].inputs.push(input);
    }
    projects.sort_by(|a, b| a.display.cmp(&b.display));
    projects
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
        let start = Project::new(cwd, root.clone(), load_project(&p, &run, &root, &cli));
        let found = walk::inputs_in(cwd, &root, cli.paths(), WalkOpts::default(), Some(g));
        let inputs = found.files.clone();
        (inputs, collect(&p, &cli, &run, start, found.files))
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
}

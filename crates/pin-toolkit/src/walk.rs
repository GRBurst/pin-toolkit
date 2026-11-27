//! Inputs of a run (spec §6.3) and their routing to plugins (§6.2; T-D10,
//! T-D23): explicit files/directories or the cwd (or the git root with
//! `--repo-root`), `.gitignore` respected unless opted out, sorted by
//! display path.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use globset::GlobSet;
use ignore::WalkBuilder;
use pin_core::report::ErrorEntry;

use crate::config::Fatal;

/// The first ancestor of `cwd` (incl.) that contains a `.git` entry.
pub fn git_root(cwd: &Path) -> Option<PathBuf> {
    git_root_below(cwd, None, |p| p.exists())
}

/// The innermost of `dir` and its ancestors holding a `.git` entry (any
/// type, P §5.1 / PD1), never testing `ceiling` or an ancestor of it (D162).
pub fn git_root_below(
    dir: &Path,
    ceiling: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    dir.ancestors()
        .take_while(|d| ceiling.is_none_or(|c| !c.starts_with(d)))
        .find(|d| exists(&d.join(".git")))
        .map(Path::to_path_buf)
}

/// The `.git` entry `git` may be tested: its directory is neither
/// `ceiling` nor an ancestor of it.
pub(crate) fn below(ceiling: Option<&Path>, git: &Path) -> bool {
    git.parent()
        .is_some_and(|d| ceiling.is_none_or(|c| !c.starts_with(d)))
}

/// Lexical normalisation: drops `.`, pops on `..` (never above `/`); no
/// file-system access (PR-M9).
pub(crate) fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            c => out.push(c),
        }
    }
    out
}

/// `p`'s components, `/`-joined.
fn slashed(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// `to` relative to `from` (both normalised, absolute), `/`-joined.
fn relative(from: &Path, to: &Path) -> String {
    let (f, t): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    let up = f[common..].iter().map(|_| "..".to_string());
    let down = t[common..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// `path` as shown to the user: relative to `cwd` (both normalised), `.`
/// for the cwd itself. Walked files, walk errors and the root config file
/// share this rule (review-2 N1).
pub fn shown(cwd: &Path, path: &Path) -> String {
    match relative(&normalize(cwd), &normalize(path)) {
        d if d.is_empty() => ".".to_string(),
        d => d,
    }
}

/// One input file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// Normalised `cwd.join(p)`: the file to read and write.
    pub path: PathBuf,
    /// As passed (explicit), else relative to the cwd.
    pub display: String,
    /// Relative to its base (see [`inputs`]), `/`-joined: what the
    /// plugins' globs match.
    pub rel: Option<String>,
    /// Named on the command line (not found by a walk).
    pub explicit: bool,
    /// The normalised root of the file's project (P §5.1, D161).
    pub project: PathBuf,
}

/// Something a walk could not read (review-2 L3).
struct Issue {
    path: Option<PathBuf>,
    line: Option<u64>,
    message: String,
    /// An invalid ignore-file line (a warning), else an I/O-type error.
    ignore_file: bool,
}

/// Flatten `err` into issues; the innermost path and line apply.
fn issues(err: &ignore::Error, path: Option<&Path>, line: Option<u64>, out: &mut Vec<Issue>) {
    use ignore::Error as E;
    let mut push = |message: String, ignore_file: bool| {
        out.push(Issue {
            path: path.map(Path::to_path_buf),
            line,
            message,
            ignore_file,
        })
    };
    match err {
        E::Partial(errs) => errs.iter().for_each(|e| issues(e, path, line, out)),
        E::WithLineNumber { line, err } => issues(err, path, Some(*line), out),
        E::WithPath { path, err } => issues(err, Some(path), line, out),
        E::WithDepth { err, .. } => issues(err, path, line, out),
        // walkdir wraps the OS error (its text repeats the absolute path).
        E::Io(e) => push(
            e.get_ref()
                .and_then(|inner| inner.source())
                .map_or_else(|| e.to_string(), ToString::to_string),
            false,
        ),
        E::Glob { .. } => push(err.to_string(), true),
        other => push(other.to_string(), line.is_some()),
    }
}

/// The largest ignore file a walk reads (review M5).
const IGNORE_MAX: u64 = 1 << 20;

/// The first of the ignore files `names` in `dir` a walk must not read, and
/// why: a link (git does not follow one either; it may name any host file),
/// not a regular file (a FIFO blocks the read, a device never ends) or
/// larger than 1 MiB (review M5).
pub(crate) fn unsafe_ignore(dir: &Path, names: &[&str]) -> Option<(PathBuf, &'static str)> {
    refused(dir, names, false)
}

/// [`unsafe_ignore`], a link followed when `follow`.
fn refused(dir: &Path, names: &[&str], follow: bool) -> Option<(PathBuf, &'static str)> {
    names.iter().find_map(|name| {
        let path = dir.join(name);
        let m = if follow {
            path.metadata()
        } else {
            path.symlink_metadata()
        };
        let m = m.ok()?;
        let why = if m.file_type().is_symlink() {
            "a symbolic link"
        } else if !m.is_file() {
            "not a regular file"
        } else if m.len() > IGNORE_MAX {
            "larger than 1 MiB"
        } else {
            return None;
        };
        Some((path, why))
    })
}

/// [`unsafe_ignore`] for the root of a walk and its ancestors, whose ignore
/// files the walk reads too. Above its git root (or above the root, outside
/// a repo) they are the host's: a link there is followed (a dotfile manager
/// links `~/.gitignore`), only what blocks or is too large is refused.
pub(crate) fn unsafe_ignore_up(root: &Path, names: &[&str]) -> Option<(PathBuf, &'static str)> {
    let root = root.canonicalize().ok()?;
    let in_repo = |d: &Path| d.join(".git").symlink_metadata().is_ok();
    let own = root.ancestors().position(in_repo).map_or(1, |i| i + 1);
    let mut dirs = root.ancestors().enumerate();
    dirs.find_map(|(i, dir)| refused(dir, names, i >= own))
}

/// The files under `dir` (`.ignore` files always respected; `.gitignore`,
/// `.git/info/exclude` and git's global excludes only with `gitignore`;
/// hidden files kept; `.git` skipped), normalised, and what could not be
/// read: an unsafe ignore file is an error and its directory is skipped
/// (review M5).
fn walk(dir: &Path, gitignore: bool) -> (Vec<PathBuf>, Vec<Issue>) {
    let names: &'static [&str] = match gitignore {
        true => &[".ignore", ".gitignore"],
        false => &[".ignore"],
    };
    if let Some(refused) = unsafe_ignore_up(dir, names) {
        return (Vec::new(), vec![not_read(refused)]);
    }
    let (mut files, mut found) = (Vec::new(), Vec::new());
    let refused = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&refused);
    let entries = WalkBuilder::new(dir)
        .git_ignore(gitignore)
        .git_global(gitignore)
        .git_exclude(gitignore)
        .hidden(false)
        .filter_entry(move |e| {
            let dir = e.file_type().is_some_and(|t| t.is_dir());
            let unsafe_file = dir.then(|| unsafe_ignore(e.path(), names)).flatten();
            let walked = e.file_name() != ".git" && unsafe_file.is_none();
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(unsafe_file);
            walked
        })
        .build();
    for entry in entries {
        match entry {
            Ok(e) => {
                // A directory's ignore files that only partly parsed.
                if let Some(err) = e.error() {
                    issues(err, None, None, &mut found);
                }
                if e.file_type().is_some_and(|t| t.is_file()) {
                    files.push(normalize(e.path()));
                }
            }
            Err(err) => issues(&err, None, None, &mut found),
        }
    }
    let refused = std::mem::take(&mut *refused.lock().unwrap_or_else(PoisonError::into_inner));
    found.extend(refused.into_iter().map(not_read));
    (files, found)
}

/// The error of an ignore file [`unsafe_ignore`] refuses (review M5).
fn not_read((path, why): (PathBuf, &str)) -> Issue {
    let message = format!("ignore file not read: {why}; its directory is skipped");
    let path = Some(path);
    Issue {
        path,
        line: None,
        message,
        ignore_file: false,
    }
}

/// An invalid ignore-file line (git tolerates it too): the file as shown
/// (relative to the cwd), its line when known, and the message without the
/// location (D236).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkWarning {
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
}

/// The inputs of a run and what the walks could not read (review-2 L3):
/// I/O-type errors (an unreadable directory or entry) are per-file errors
/// (exit 2); an invalid ignore-file line is a [`WalkWarning`]. Paths are
/// shown relative to the cwd.
#[derive(Debug, Default, PartialEq)]
pub struct Inputs {
    pub files: Vec<Input>,
    pub errors: Vec<ErrorEntry>,
    pub warnings: Vec<WalkWarning>,
}

/// How a walk starts and what it honours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkOpts {
    /// Without paths, walk the git root instead of the current directory
    /// (`--repo-root`).
    pub from_root: bool,
    /// Honour `.gitignore`, `.git/info/exclude` and git's global excludes
    /// (`[walk] gitignore`, `--no-gitignore`). `.ignore` files always count.
    pub gitignore: bool,
}

impl Default for WalkOpts {
    fn default() -> Self {
        Self {
            from_root: false,
            gitignore: true,
        }
    }
}

/// The inputs of a run: `paths` (relative to `cwd`; a directory is walked)
/// or, without paths, the walked cwd (`opts.from_root`: the git `root`).
/// Each file belongs to a project (P §5.1, D161): the innermost of its
/// ancestors holding a `.git` entry, else a loose root — the cwd when the
/// cwd is in no repository and holds the file, else the walked directory
/// (or an explicit file's parent). `rel` is relative to the project.
/// Unique by normalised path: the first spelling in argument order gives
/// the display, a file named explicitly stays explicit (review-2 M2), and
/// the longer `rel` (the outer loose root) wins with its project, so the
/// claim does not depend on argument order. Sorted by display.
pub fn inputs(cwd: &Path, root: &Path, paths: &[PathBuf], opts: WalkOpts) -> Inputs {
    inputs_in(cwd, root, paths, opts, None)
}

/// [`inputs`] whose `.git` lookups stop below `ceiling` (test seam, D162).
pub fn inputs_in(
    cwd: &Path,
    root: &Path,
    paths: &[PathBuf],
    opts: WalkOpts,
    ceiling: Option<&Path>,
) -> Inputs {
    inputs_with(cwd, root, paths, opts, move |g| {
        below(ceiling, g) && g.exists()
    })
}

/// The project of each file (P §5.1, D161), the `.git` lookups memoised per
/// directory.
struct Projects<E> {
    exists: E,
    cwd: PathBuf,
    /// The cwd is in no repository.
    cwd_loose: bool,
    memo: HashMap<PathBuf, Option<PathBuf>>,
}

impl<E: Fn(&Path) -> bool> Projects<E> {
    fn new(cwd: &Path, exists: E) -> Self {
        let cwd_loose = git_root_below(cwd, None, &exists).is_none();
        Self {
            exists,
            cwd: cwd.to_path_buf(),
            cwd_loose,
            memo: HashMap::new(),
        }
    }

    /// The input `path` with its project; `loose` is its loose root when
    /// no repository holds it and the cwd does not.
    fn input(&mut self, path: PathBuf, display: String, explicit: bool, loose: &Path) -> Input {
        let dir = path.parent().unwrap_or(&path);
        let exists = &self.exists;
        let found = self
            .memo
            .entry(dir.to_path_buf())
            .or_insert_with(|| git_root_below(dir, None, exists));
        let project = match found {
            Some(root) => root.clone(),
            None if self.cwd_loose && path.starts_with(&self.cwd) => self.cwd.clone(),
            None => loose.to_path_buf(),
        };
        Input {
            display,
            rel: path.strip_prefix(&project).ok().map(slashed),
            path,
            explicit,
            project,
        }
    }
}

/// [`inputs`] with the `.git` existence check injected (tests).
fn inputs_with<E: Fn(&Path) -> bool>(
    cwd: &Path,
    root: &Path,
    paths: &[PathBuf],
    opts: WalkOpts,
    exists: E,
) -> Inputs {
    let (cwd, root) = (normalize(cwd), normalize(root));
    let mut projects = Projects::new(&cwd, exists);
    let mut found = Inputs::default();
    let mut walked = |dir: &Path, projects: &mut Projects<E>| {
        let (files, issues) = walk(dir, opts.gitignore);
        for i in issues {
            let file = shown(&cwd, i.path.as_deref().unwrap_or(dir));
            if i.ignore_file {
                found.warnings.push(WalkWarning {
                    file,
                    line: i.line.and_then(|l| usize::try_from(l).ok()),
                    message: i.message,
                });
            } else {
                found.errors.push(ErrorEntry {
                    file,
                    line: i.line.and_then(|l| usize::try_from(l).ok()),
                    message: i.message,
                });
            }
        }
        files
            .into_iter()
            .map(|path| projects.input(path.clone(), relative(&cwd, &path), false, dir))
            .collect::<Vec<_>>()
    };
    let mut all: Vec<Input> = Vec::new();
    if paths.is_empty() {
        all.extend(walked(
            if opts.from_root { &root } else { &cwd },
            &mut projects,
        ));
    }
    for p in paths {
        let path = normalize(&cwd.join(p));
        if path.is_dir() {
            all.extend(walked(&path, &mut projects));
        } else {
            let parent = path.parent().unwrap_or(&path).to_path_buf();
            let display = p.to_string_lossy().into_owned();
            all.push(projects.input(path, display, true, &parent));
        }
    }
    let mut unique: Vec<Input> = Vec::with_capacity(all.len());
    let mut index = HashMap::new();
    for input in all {
        match index.get(&input.path) {
            Some(&i) => {
                let first: &mut Input = &mut unique[i];
                first.explicit |= input.explicit;
                // The longer `rel` is relative to the outer loose root (L1).
                let depth = |r: &Option<String>| r.as_ref().map_or(0, |r| r.split('/').count());
                if depth(&input.rel) > depth(&first.rel) {
                    first.rel = input.rel;
                    first.project = input.project;
                }
            }
            None => {
                index.insert(input.path.clone(), unique.len());
                unique.push(input);
            }
        }
    }
    unique.sort_by(|a, b| a.display.cmp(&b.display));
    found.files = unique;
    found
}

/// Inputs routed to plugins, and walked files claimed by 2+ plugins
/// (per-file errors under the first claimant; PR-L11).
#[derive(Debug)]
pub struct Routed {
    pub routes: Vec<(Input, &'static str)>,
    pub conflicts: Vec<(&'static str, ErrorEntry)>,
}

/// `{file} is claimed by {p1} and {p2} (…)`.
fn claimed_by(file: &str, ids: &[&str]) -> String {
    let (last, rest) = ids.split_last().expect("2+ claimants");
    format!(
        "{file} is claimed by {} and {last} (narrow their `files` globs, or choose one: pin-toolkit <plugin> {file})",
        rest.join(", ")
    )
}

/// Each input to the one plugin whose globs match its `rel`. Explicit:
/// `forced` (a subcommand/alias) claims it; else 0 claims or 2+ claims are
/// fatal. Walked: 0 claims ⇒ dropped; 2+ ⇒ a conflict
/// under the first claimant in `claims` order (T-D10).
pub fn route(
    inputs: Vec<Input>,
    claims: &[(&'static str, &GlobSet)],
    forced: Option<&'static str>,
) -> Result<Routed, Fatal> {
    let mut routed = Routed {
        routes: Vec::new(),
        conflicts: Vec::new(),
    };
    for input in inputs {
        if let (true, Some(id)) = (input.explicit, forced) {
            routed.routes.push((input, id));
            continue;
        }
        let ids: Vec<&'static str> = match &input.rel {
            Some(rel) => claims
                .iter()
                .filter(|(_, globs)| globs.is_match(rel))
                .map(|(id, _)| *id)
                .collect(),
            None => Vec::new(),
        };
        match (ids.as_slice(), input.explicit) {
            ([id], _) => routed.routes.push((input, *id)),
            ([], false) => {}
            ([], true) => {
                let file = &input.display;
                return Err(Fatal(format!(
                    "no plugin claims {file} (choose one: pin-toolkit <plugin> {file})"
                )));
            }
            (_, true) => return Err(Fatal(claimed_by(&input.display, &ids))),
            ([first, ..], false) => {
                let message = claimed_by(&input.display, &ids);
                routed.conflicts.push((
                    *first,
                    ErrorEntry {
                        file: input.display,
                        line: None,
                        message,
                    },
                ));
            }
        }
    }
    Ok(routed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use globset::{GlobBuilder, GlobSetBuilder};

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/` (constraint 8).
    fn tmp(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A repo (with `.git/`) holding `files` (empty contents).
    fn repo(dir: &Path, files: &[&str]) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        for f in files {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
    }

    fn set(globs: &[&str]) -> GlobSet {
        let mut b = GlobSetBuilder::new();
        for g in globs {
            b.add(GlobBuilder::new(g).literal_separator(true).build().unwrap());
        }
        b.build().unwrap()
    }

    fn gitlab_ci() -> GlobSet {
        set(crate::defaults::plugin("gitlab-ci").files)
    }

    fn paths(ps: &[&str]) -> Vec<PathBuf> {
        ps.iter().map(PathBuf::from).collect()
    }

    /// `(display, plugin)` per route.
    fn shown(r: &Routed) -> Vec<(String, &'static str)> {
        r.routes
            .iter()
            .map(|(i, p)| (i.display.clone(), *p))
            .collect()
    }

    const TREE: [&str; 7] = [
        ".git/x.gitlab-ci.yml",
        ".gitignore",
        ".gitlab-ci.yml",
        "ci/.gitlab-ci.yml",
        ".gitlab/ci/a.yml",
        "ignored/x.gitlab-ci.yml",
        "docs/readme.yml",
    ];

    fn tree(name: &str) -> PathBuf {
        let root = tmp(name);
        repo(&root, &TREE);
        std::fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
        root
    }

    fn claimed_by(file: &str, a: &str, b: &str) -> String {
        format!(
            "{file} is claimed by {a} and {b} (narrow their `files` globs, or choose one: pin-toolkit <plugin> {file})"
        )
    }

    fn no_claim(file: &str) -> Fatal {
        Fatal(format!(
            "no plugin claims {file} (choose one: pin-toolkit <plugin> {file})"
        ))
    }

    #[test]
    fn root_walk_respects_gitignore_and_hidden() {
        let root = tree("root_walk_respects_gitignore_and_hidden");
        let gl = gitlab_ci();
        let r = route(
            inputs(&root, &root, &[], WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(
            shown(&r),
            [
                (".gitlab-ci.yml".to_string(), "gitlab-ci"),
                (".gitlab/ci/a.yml".to_string(), "gitlab-ci"),
                ("ci/.gitlab-ci.yml".to_string(), "gitlab-ci"),
            ]
        );
        assert!(r.conflicts.is_empty());
    }

    #[test]
    fn default_walk_is_cwd() {
        let root = tree("default_walk_is_cwd");
        let cwd = root.join("ci");
        let gl = gitlab_ci();
        let r = route(
            inputs(&cwd, &root, &[], WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(shown(&r), [(".gitlab-ci.yml".to_string(), "gitlab-ci")]);
        let rels: Vec<_> = r.routes.iter().map(|(i, _)| i.rel.clone()).collect();
        assert_eq!(rels, [Some("ci/.gitlab-ci.yml".to_string())]);
    }

    #[test]
    fn repo_root_walks_root() {
        let root = tree("repo_root_walks_root");
        let cwd = root.join("ci");
        let gl = gitlab_ci();
        let opts = WalkOpts {
            from_root: true,
            ..WalkOpts::default()
        };
        let r = route(
            inputs(&cwd, &root, &[], opts).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        let rels: Vec<_> = r
            .routes
            .iter()
            .map(|(i, _)| i.rel.clone().unwrap())
            .collect();
        assert_eq!(
            rels,
            [".gitlab-ci.yml", ".gitlab/ci/a.yml", "ci/.gitlab-ci.yml"]
        );
    }

    /// `.git/info/exclude` is part of the `gitignore` opt-out too.
    #[test]
    fn git_exclude_follows_the_flag() {
        let root = tree("git_exclude_follows_the_flag");
        std::fs::remove_file(root.join(".gitignore")).unwrap();
        std::fs::create_dir_all(root.join(".git/info")).unwrap();
        std::fs::write(root.join(".git/info/exclude"), "ignored/\n").unwrap();
        let gl = gitlab_ci();
        let rels = |gitignore: bool| {
            let opts = WalkOpts {
                from_root: true,
                gitignore,
            };
            let r = route(
                inputs(&root, &root, &[], opts).files,
                &[("gitlab-ci", &gl)],
                None,
            )
            .unwrap();
            r.routes
                .iter()
                .map(|(i, _)| i.rel.clone().unwrap())
                .collect::<Vec<_>>()
        };
        assert!(!rels(true).contains(&"ignored/x.gitlab-ci.yml".to_string()));
        assert!(rels(false).contains(&"ignored/x.gitlab-ci.yml".to_string()));
    }

    #[test]
    fn no_gitignore_lists_ignored_files() {
        let root = tree("no_gitignore_lists_ignored_files");
        let gl = gitlab_ci();
        let opts = WalkOpts {
            from_root: true,
            gitignore: false,
        };
        let r = route(
            inputs(&root, &root, &[], opts).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        let rels: Vec<_> = r
            .routes
            .iter()
            .map(|(i, _)| i.rel.clone().unwrap())
            .collect();
        assert_eq!(
            rels,
            [
                ".gitlab-ci.yml",
                ".gitlab/ci/a.yml",
                "ci/.gitlab-ci.yml",
                "ignored/x.gitlab-ci.yml",
            ]
        );
    }

    /// `inputs` from `cwd` in a thread: `None` when it does not return
    /// within two seconds (a blocking read fails the test, not hangs it).
    fn inputs_within_2s(cwd: PathBuf, root: PathBuf, opts: WalkOpts) -> Option<Inputs> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(inputs(&cwd, &root, &[], opts)));
        rx.recv_timeout(std::time::Duration::from_secs(2)).ok()
    }

    /// Review M5: an ignore file that is a link, a FIFO or larger than 1 MiB
    /// is not read: its directory is not walked and the run names it as an
    /// error, also when it lies above the walked directory in its repo.
    #[test]
    fn unsafe_ignore_file_is_an_error() {
        let cases = [
            ("ci/", ".ignore", 0, ""),
            ("ci/", ".gitignore", 1, ""),
            ("", ".ignore", 0, ""),
            ("", ".gitignore", 2, ""),
            ("", ".ignore", 1, ".gitlab/"),
        ];
        for (k, (at, name, kind, cwd)) in cases.into_iter().enumerate() {
            let root = tree(&format!("unsafe_ignore_file_is_an_error_{k}"));
            let file = root.join(at).join(name);
            let _ = std::fs::remove_file(&file);
            match kind {
                0 => assert!(
                    std::process::Command::new("mkfifo")
                        .arg(&file)
                        .status()
                        .unwrap()
                        .success()
                ),
                1 => std::os::unix::fs::symlink(root.join("docs/readme.yml"), &file).unwrap(),
                _ => std::fs::write(&file, "#".repeat(1 << 20) + "\n").unwrap(),
            }
            let found = inputs_within_2s(root.join(cwd), root.clone(), WalkOpts::default());
            let found = found.unwrap_or_else(|| panic!("{file:?} blocks the walk"));
            let errors: Vec<_> = found.errors.iter().map(|e| e.file.as_str()).collect();
            let shown = super::shown(&root.join(cwd), &file);
            assert_eq!(errors, [shown.as_str()], "{file:?}");
            let under = |i: &Input| i.path.starts_with(root.join(at));
            assert!(
                !found.files.iter().any(under),
                "{file:?}: {:?}",
                found.files
            );
        }
        // Without gitignore, a `.gitignore` is not read, so not refused.
        let root = tree("unsafe_ignore_file_is_an_error_off");
        std::fs::remove_file(root.join(".gitignore")).unwrap();
        std::os::unix::fs::symlink(root.join("docs"), root.join(".gitignore")).unwrap();
        let opts = WalkOpts {
            from_root: false,
            gitignore: false,
        };
        let found = inputs_within_2s(root.clone(), root, opts).unwrap();
        assert!(
            found.errors.is_empty() && !found.files.is_empty(),
            "{found:?}"
        );
    }

    /// Review M5: above the git root, ignore files are the host's (a dotfile
    /// manager links `~/.gitignore`): a link to a regular file is read, only
    /// one that blocks or is too large is refused.
    #[test]
    fn host_ignore_file_may_be_a_link() {
        let root = tree("host_ignore_file_may_be_a_link");
        repo(&root.join("proj"), &[".gitlab-ci.yml"]);
        let host = root.join(".ignore");
        std::os::unix::fs::symlink(root.join("docs/readme.yml"), &host).unwrap();
        let proj = root.join("proj");
        let found = inputs_within_2s(proj.clone(), proj.clone(), WalkOpts::default()).unwrap();
        assert!(
            found.errors.is_empty() && found.files.len() == 1,
            "{found:?}"
        );
        std::fs::remove_file(&host).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&host)
                .status()
                .unwrap()
                .success()
        );
        let found = inputs_within_2s(proj.clone(), proj, WalkOpts::default()).expect("returns");
        assert_eq!(found.errors.len(), 1, "{found:?}");
    }

    /// Guard: `.ignore` stays honoured when `.gitignore` is not.
    #[test]
    fn dot_ignore_still_hides_without_gitignore() {
        let root = tree("dot_ignore_still_hides_without_gitignore");
        std::fs::remove_file(root.join(".gitignore")).unwrap();
        std::fs::write(root.join(".ignore"), "/ci/\n").unwrap();
        let gl = gitlab_ci();
        let opts = WalkOpts {
            from_root: true,
            gitignore: false,
        };
        let r = route(
            inputs(&root, &root, &[], opts).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        let rels: Vec<_> = r
            .routes
            .iter()
            .map(|(i, _)| i.rel.clone().unwrap())
            .collect();
        assert_eq!(
            rels,
            [
                ".gitlab-ci.yml",
                ".gitlab/ci/a.yml",
                "ignored/x.gitlab-ci.yml"
            ]
        );
    }

    #[test]
    fn display_relative_to_cwd() {
        let root = tree("display_relative_to_cwd");
        let cwd = root.join("ci");
        let gl = gitlab_ci();
        let r = route(
            inputs(
                &cwd,
                &root,
                &[],
                WalkOpts {
                    from_root: true,
                    ..WalkOpts::default()
                },
            )
            .files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        let displays: Vec<_> = shown(&r).into_iter().map(|(d, _)| d).collect();
        assert_eq!(
            displays,
            ["../.gitlab-ci.yml", "../.gitlab/ci/a.yml", ".gitlab-ci.yml"]
        );
        let rels: Vec<_> = r.routes.iter().map(|(i, _)| i.rel.clone()).collect();
        assert_eq!(
            rels,
            [
                Some(".gitlab-ci.yml".to_string()),
                Some(".gitlab/ci/a.yml".to_string()),
                Some("ci/.gitlab-ci.yml".to_string()),
            ]
        );
        for (i, _) in &r.routes {
            assert!(i.path.is_file(), "{}", i.path.display());
            assert!(!i.explicit);
        }
    }

    #[test]
    fn explicit_file_claim_rules() {
        let root = tree("explicit_file_claim_rules");
        let gl = gitlab_ci();
        let readme = paths(&["docs/readme.yml"]);
        let all = route(
            inputs(&root, &root, &readme, WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        );
        assert_eq!(all.unwrap_err(), no_claim("docs/readme.yml"));

        let (p1, p2) = (set(&["**/*.yml"]), set(&["docs/*.yml"]));
        let two = route(
            inputs(&root, &root, &readme, WalkOpts::default()).files,
            &[("p1", &p1), ("p2", &p2)],
            None,
        );
        assert_eq!(
            two.unwrap_err(),
            Fatal(claimed_by("docs/readme.yml", "p1", "p2"))
        );

        let forced = route(
            inputs(&root, &root, &readme, WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            Some("gitlab-ci"),
        )
        .unwrap();
        assert_eq!(
            shown(&forced),
            [("docs/readme.yml".to_string(), "gitlab-ci")]
        );
        assert!(forced.routes[0].0.explicit);

        let twice = paths(&[".gitlab-ci.yml", ".gitlab-ci.yml"]);
        let once = route(
            inputs(&root, &root, &twice, WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(shown(&once), [(".gitlab-ci.yml".to_string(), "gitlab-ci")]);
    }

    #[test]
    fn explicit_dir_is_walked() {
        let root = tree("explicit_dir_is_walked");
        let gl = gitlab_ci();
        let r = route(
            inputs(&root, &root, &paths(&["ci/"]), WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(shown(&r), [("ci/.gitlab-ci.yml".to_string(), "gitlab-ci")]);
        assert_eq!(r.routes[0].0.rel.as_deref(), Some("ci/.gitlab-ci.yml"));
        assert!(!r.routes[0].0.explicit);
        // `.gitlab/ci/**/*.yml` matches only the root-relative `.gitlab/ci/a.yml`
        // (relative to the walked directory it would be `ci/a.yml`).
        let r = route(
            inputs(&root, &root, &paths(&[".gitlab"]), WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(shown(&r), [(".gitlab/ci/a.yml".to_string(), "gitlab-ci")]);
    }

    #[test]
    fn no_git_root_falls_back_to_cwd() {
        assert_eq!(git_root_below(Path::new("/a/b"), None, |_| false), None);
        assert_eq!(
            git_root_below(Path::new("/a/b"), None, |p| p == Path::new("/a/.git")),
            Some(PathBuf::from("/a"))
        );
        let root = tree("no_git_root_falls_back_to_cwd");
        let cwd = root.join("ci");
        let walked = inputs_in(&cwd, &cwd, &[], WalkOpts::default(), Some(&root)).files;
        let shown: Vec<_> = walked
            .iter()
            .map(|i| (i.display.as_str(), i.rel.as_deref()))
            .collect();
        assert_eq!(shown, [(".gitlab-ci.yml", Some(".gitlab-ci.yml"))]);
    }

    /// `.git` lookups that stay inside `dir` (the ceiling: this repository
    /// has a `.git` too).
    fn inside(dir: &Path) -> impl Fn(&Path) -> bool + '_ {
        move |p| p.starts_with(dir) && p.exists()
    }

    /// Every walked file of the run started (and walked) in `cwd`.
    fn walked_in(cwd: &Path, ceiling: &Path) -> Vec<Input> {
        inputs_with(cwd, cwd, &[], WalkOpts::default(), inside(ceiling)).files
    }

    /// The dirs of the G.1 trees and where a `.git` may go.
    const DIRS: [&str; 6] = ["", "a", "a/s", "a/s/t", "b", "b/u"];
    const GIT_AT: [&str; 4] = ["a", "a/s", "a/s/t", "b"];

    /// P1 (P §5.1, D161; §G.1): over every placement of `.git` entries
    /// (a directory, or a file for `a/s`) and both bases (walked with cwd
    /// = base), a walked file's project is its innermost ancestor holding
    /// `.git` inside the tree, else the base; `rel` is relative to it.
    #[test]
    fn project_is_innermost_git_ancestor() {
        for mask in 0..16_usize {
            let gits: Vec<&str> = (0..4)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| GIT_AT[i])
                .collect();
            let kinds: &[bool] = if gits.contains(&"a/s") {
                &[false, true]
            } else {
                &[false]
            };
            for &git_file in kinds {
                let t = tmp(&format!("project_property_{mask}_{git_file}"));
                for d in DIRS {
                    std::fs::create_dir_all(t.join(d)).unwrap();
                    std::fs::write(t.join(d).join(".gitlab-ci.yml"), "").unwrap();
                    std::fs::write(t.join(d).join("x.txt"), "").unwrap();
                }
                for g in &gits {
                    if *g == "a/s" && git_file {
                        std::fs::write(t.join(g).join(".git"), "gitdir: ../x\n").unwrap();
                    } else {
                        std::fs::create_dir_all(t.join(g).join(".git")).unwrap();
                    }
                }
                for base in ["", "a"] {
                    let cwd = normalize(&t.join(base));
                    let files = walked_in(&cwd, &t);
                    let under = DIRS
                        .iter()
                        .filter(|d| base.is_empty() || d.starts_with(base));
                    assert_eq!(files.len(), 2 * under.count(), "{gits:?} {base}");
                    for f in &files {
                        let in_tree = slashed(f.path.strip_prefix(&t).unwrap());
                        let innermost = gits
                            .iter()
                            .filter(|g| in_tree.starts_with(&format!("{g}/")))
                            .max_by_key(|g| g.len());
                        let want = innermost.map_or_else(|| cwd.clone(), |g| t.join(g));
                        let case = format!("{gits:?} file={git_file} base={base:?} {in_tree}");
                        assert_eq!(f.project, want, "{case}");
                        assert!(f.path.starts_with(&f.project), "{case}");
                        let rel = slashed(f.path.strip_prefix(&f.project).unwrap());
                        assert_eq!(f.rel.as_deref(), Some(rel.as_str()), "{case}");
                    }
                }
            }
        }
    }

    /// PT-P3 (unit): a nested repository's files are relative to its root.
    #[test]
    fn nested_repo_rel_is_relative_to_its_root() {
        let t = tmp("nested_repo_rel_is_relative_to_its_root");
        let a = t.join("a");
        repo(&a, &[".gitlab-ci.yml", "vendor/c/.gitlab-ci.yml"]);
        std::fs::create_dir_all(a.join("vendor/c/.git")).unwrap();
        let files = walked_in(&a, &t);
        let got: Vec<_> = files
            .iter()
            .map(|i| (i.display.as_str(), i.rel.as_deref(), i.project.clone()))
            .collect();
        assert_eq!(
            got,
            [
                (".gitlab-ci.yml", Some(".gitlab-ci.yml"), a.clone()),
                (
                    "vendor/c/.gitlab-ci.yml",
                    Some(".gitlab-ci.yml"),
                    a.join("vendor/c")
                ),
            ]
        );
    }

    /// PT-P4 (unit): a `.git` FILE (submodule, worktree) makes a project.
    #[test]
    fn git_file_is_a_project() {
        let t = tmp("git_file_is_a_project");
        let b = t.join("b");
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join(".git"), "gitdir: ../x\n").unwrap();
        std::fs::write(b.join(".gitlab-ci.yml"), "").unwrap();
        let files = walked_in(&t, &t);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].project, b);
        assert_eq!(files[0].rel.as_deref(), Some(".gitlab-ci.yml"));
    }

    /// D161: the loose roots — a walked file in a loose base → the base; an
    /// explicit file outside every repository and not under the cwd → its
    /// parent; an explicit file below a loose cwd → the cwd; an explicit
    /// file in a repository → that repository.
    #[test]
    fn loose_roots() {
        let t = tmp("loose_roots");
        let r = t.join("r");
        repo(&r, &["ci/z.yml"]);
        let w = t.join("w");
        for f in ["x.gitlab-ci.yml", "sub/y.gitlab-ci.yml"] {
            std::fs::create_dir_all(w.join(f).parent().unwrap()).unwrap();
            std::fs::write(w.join(f), "").unwrap();
        }
        let one = |cwd: &Path, arg: &str, file: &str| {
            let ins = inputs_with(cwd, cwd, &paths(&[arg]), WalkOpts::default(), inside(&t));
            let f = ins.files.iter().find(|i| i.path.ends_with(file)).unwrap();
            (f.project.clone(), f.rel.clone().unwrap())
        };
        let rows: [(&Path, &str, &str, PathBuf, &str); 4] = [
            (
                &r,
                "../w",
                "sub/y.gitlab-ci.yml",
                w.clone(),
                "sub/y.gitlab-ci.yml",
            ),
            (
                &r,
                "../w/sub/y.gitlab-ci.yml",
                "sub/y.gitlab-ci.yml",
                w.join("sub"),
                "y.gitlab-ci.yml",
            ),
            (
                &w,
                "sub/y.gitlab-ci.yml",
                "sub/y.gitlab-ci.yml",
                w.clone(),
                "sub/y.gitlab-ci.yml",
            ),
            (&w, "../r/ci/z.yml", "ci/z.yml", r.clone(), "ci/z.yml"),
        ];
        for (cwd, arg, file, project, rel) in rows {
            assert_eq!(one(cwd, arg, file), (project, rel.to_string()), "{arg}");
        }
    }

    /// D162, review L2: the ceiling and its ancestors are never tested; an
    /// unrelated ceiling changes nothing.
    #[test]
    fn ceiling_stops_lookup() {
        let dir = Path::new("/a/b/c");
        let only_a = |p: &Path| p == Path::new("/a/.git");
        let root = |ceiling: Option<&str>| git_root_below(dir, ceiling.map(Path::new), only_a);
        assert_eq!(root(None), Some(PathBuf::from("/a")));
        assert_eq!(root(Some("/x")), Some(PathBuf::from("/a")));
        assert_eq!(root(Some("/a/b")), None);
        assert_eq!(root(Some("/a/b/c")), None);
    }

    #[test]
    fn explicit_parent_path_from_subdir() {
        let tmp = tmp("explicit_parent_path_from_subdir");
        let root = tmp.join("repo");
        repo(&root, &TREE);
        std::fs::write(tmp.join("outside.gitlab-ci.yml"), "").unwrap();
        let cwd = root.join("ci");
        let gl = gitlab_ci();
        let claims = [("gitlab-ci", &gl)];

        let up = inputs(
            &cwd,
            &root,
            &paths(&["../.gitlab-ci.yml"]),
            WalkOpts::default(),
        )
        .files;
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].display, "../.gitlab-ci.yml");
        assert_eq!(up[0].rel.as_deref(), Some(".gitlab-ci.yml"));
        assert_eq!(up[0].path, root.join(".gitlab-ci.yml"));
        let r = route(up, &claims, None).unwrap();
        assert_eq!(shown(&r), [("../.gitlab-ci.yml".to_string(), "gitlab-ci")]);

        // M5d final L1: an explicit file outside the root is matched like a
        // directory there: relative to its parent's git root, else to its
        // parent (the search stops at `tmp`: this repository has a `.git`).
        let exists = |p: &Path| p.starts_with(&tmp) && p.exists();
        let out = paths(&["../../outside.gitlab-ci.yml"]);
        let outside = inputs_with(&cwd, &root, &out, WalkOpts::default(), exists).files;
        assert_eq!(outside.len(), 1);
        assert_eq!(outside[0].rel.as_deref(), Some("outside.gitlab-ci.yml"));
        assert_eq!(outside[0].path, tmp.join("outside.gitlab-ci.yml"));
        assert_eq!(
            shown(&route(outside, &claims, None).unwrap()),
            [("../../outside.gitlab-ci.yml".to_string(), "gitlab-ci")]
        );
        std::fs::write(tmp.join("outside.yml"), "").unwrap();
        let unmatched = paths(&["../../outside.yml"]);
        assert_eq!(
            route(
                inputs_with(&cwd, &root, &unmatched, WalkOpts::default(), exists).files,
                &claims,
                None
            )
            .unwrap_err(),
            no_claim("../../outside.yml")
        );
        let forced = route(
            inputs_with(&cwd, &root, &unmatched, WalkOpts::default(), exists).files,
            &claims,
            Some("gitlab-ci"),
        )
        .unwrap();
        assert_eq!(
            shown(&forced),
            [("../../outside.yml".to_string(), "gitlab-ci")]
        );
    }

    /// Review-2 M1: an explicit directory outside the git root is walked
    /// with globs relative to its own git root (else the directory itself),
    /// displays relative to the cwd.
    #[test]
    fn explicit_dir_outside_the_root() {
        let tmp = tmp("explicit_dir_outside_the_root");
        let root = tmp.join("repo");
        repo(&root, &TREE);
        let other = tmp.join("other");
        repo(
            &other,
            &[".gitlab-ci.yml", ".gitlab/ci/a.yml", "docs/readme.yml"],
        );
        let plain = tmp.join("plain");
        for f in [
            ".gitlab-ci.yml",
            "sub/x.gitlab-ci.yml",
            "ci/a.yml",
            ".gitlab/ci/b.yml",
        ] {
            std::fs::create_dir_all(plain.join(f).parent().unwrap()).unwrap();
            std::fs::write(plain.join(f), "").unwrap();
        }
        let cwd = root.join("ci");
        let gl = gitlab_ci();
        let claims = [("gitlab-ci", &gl)];
        // The git-root search stops at `tmp` (this repository has a `.git`).
        let exists = |p: &Path| p.starts_with(&tmp) && p.exists();
        let walk = |ps: &[&str]| {
            let ins = inputs_with(&cwd, &root, &paths(ps), WalkOpts::default(), exists).files;
            let rels: Vec<_> = ins.iter().map(|i| i.rel.clone()).collect();
            (shown(&route(ins, &claims, None).unwrap()), rels)
        };
        let routes = |v: &[&str]| -> Vec<(String, &'static str)> {
            v.iter().map(|d| (d.to_string(), "gitlab-ci")).collect()
        };
        let some =
            |v: &[&str]| -> Vec<Option<String>> { v.iter().map(|r| Some(r.to_string())).collect() };

        let (r, rels) = walk(&["../../other"]);
        assert_eq!(
            r,
            routes(&["../../other/.gitlab-ci.yml", "../../other/.gitlab/ci/a.yml"])
        );
        assert_eq!(
            rels,
            some(&[".gitlab-ci.yml", ".gitlab/ci/a.yml", "docs/readme.yml"])
        );
        let (r, _) = walk(&["../../other/.gitlab"]);
        assert_eq!(
            r,
            routes(&["../../other/.gitlab/ci/a.yml"]),
            "relative to other's git root, not to the directory"
        );
        let (r, rels) = walk(&["../../plain"]);
        assert_eq!(
            r,
            routes(&[
                "../../plain/.gitlab-ci.yml",
                "../../plain/.gitlab/ci/b.yml",
                "../../plain/sub/x.gitlab-ci.yml"
            ])
        );
        assert_eq!(
            rels,
            some(&[
                ".gitlab-ci.yml",
                ".gitlab/ci/b.yml",
                "ci/a.yml",
                "sub/x.gitlab-ci.yml"
            ]),
            "no git root: relative to the directory itself"
        );

        // M5d final L1: an explicit file there follows the same rule (its
        // parent's git root, else its parent), and a file named both ways
        // is claimed in either argument order.
        let (r, rels) = walk(&["../../other/.gitlab/ci/a.yml"]);
        assert_eq!(r, routes(&["../../other/.gitlab/ci/a.yml"]));
        assert_eq!(rels, some(&[".gitlab/ci/a.yml"]));
        for order in [
            ["../../other", "../../other/.gitlab-ci.yml"],
            ["../../other/.gitlab-ci.yml", "../../other"],
        ] {
            let (r, _) = walk(&order);
            assert_eq!(
                r,
                routes(&["../../other/.gitlab-ci.yml", "../../other/.gitlab/ci/a.yml"]),
                "{order:?}"
            );
        }
        // Without a git root the bases differ (the directory vs the file's
        // parent): the outer one wins, whatever the order.
        let lone = inputs_with(
            &cwd,
            &root,
            &paths(&["../../plain/.gitlab/ci/b.yml"]),
            WalkOpts::default(),
            exists,
        );
        assert_eq!(lone.files[0].rel.as_deref(), Some("b.yml"));
        for order in [
            ["../../plain", "../../plain/.gitlab/ci/b.yml"],
            ["../../plain/.gitlab/ci/b.yml", "../../plain"],
        ] {
            let ins = inputs_with(&cwd, &root, &paths(&order), WalkOpts::default(), exists).files;
            let b: Vec<_> = ins.iter().filter(|i| i.path.ends_with("b.yml")).collect();
            assert_eq!(b.len(), 1, "{order:?}");
            assert_eq!(b[0].rel.as_deref(), Some(".gitlab/ci/b.yml"), "{order:?}");
            assert!(b[0].explicit, "{order:?}");
            assert!(
                shown(&route(ins, &claims, None).unwrap())
                    .contains(&("../../plain/.gitlab/ci/b.yml".to_string(), "gitlab-ci")),
                "{order:?}"
            );
        }
        let forced = route(
            inputs_with(
                &cwd,
                &root,
                &paths(&["../../other"]),
                WalkOpts::default(),
                exists,
            )
            .files,
            &claims,
            Some("gitlab-ci"),
        )
        .unwrap();
        assert_eq!(
            shown(&forced),
            routes(&["../../other/.gitlab-ci.yml", "../../other/.gitlab/ci/a.yml"]),
            "a subcommand claims walked files by globs too"
        );
    }

    #[test]
    fn same_file_two_spellings_one_route() {
        let root = tmp("same_file_two_spellings_one_route");
        repo(&root, &["a.gitlab-ci.yml", "ci/.gitlab-ci.yml"]);
        let gl = gitlab_ci();
        let spelled = paths(&[
            "a.gitlab-ci.yml",
            "./a.gitlab-ci.yml",
            "ci/../a.gitlab-ci.yml",
        ]);
        let r = route(
            inputs(&root, &root, &spelled, WalkOpts::default()).files,
            &[("gitlab-ci", &gl)],
            None,
        )
        .unwrap();
        assert_eq!(shown(&r), [("a.gitlab-ci.yml".to_string(), "gitlab-ci")]);
        assert_eq!(r.routes[0].0.path, root.join("a.gitlab-ci.yml"));

        // Review-2 M2: a file both walked and named keeps `explicit`, in
        // either argument order.
        std::fs::write(root.join("ci/notes.yml"), "").unwrap();
        for order in [["ci/", "ci/notes.yml"], ["ci/notes.yml", "ci/"]] {
            let ins = inputs(&root, &root, &paths(&order), WalkOpts::default()).files;
            let notes: Vec<_> = ins.iter().filter(|i| i.display == "ci/notes.yml").collect();
            assert_eq!(notes.len(), 1, "{order:?}: one input");
            assert!(notes[0].explicit, "{order:?}: explicit kept");
            let forced = route(ins.clone(), &[("gitlab-ci", &gl)], Some("gitlab-ci")).unwrap();
            assert_eq!(
                shown(&forced),
                [
                    ("ci/.gitlab-ci.yml".to_string(), "gitlab-ci"),
                    ("ci/notes.yml".to_string(), "gitlab-ci"),
                ],
                "{order:?}: forced → claimed"
            );
            assert_eq!(
                route(ins, &[("gitlab-ci", &gl)], None).unwrap_err(),
                no_claim("ci/notes.yml"),
                "{order:?}: all mode → no plugin claims"
            );
        }
    }

    /// Restores a directory's mode `0o755` on drop, also when an assertion
    /// panics: a leftover `000` directory breaks the next run (M5d final N4).
    #[cfg(unix)]
    struct Restore(PathBuf);

    #[cfg(unix)]
    impl Drop for Restore {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    /// Review-2 L3: an unreadable directory is a per-file error under its
    /// display path; an invalid `.gitignore` line only a warning (its valid
    /// lines still apply); the readable files are still walked. Skipped
    /// where permissions do not apply (root).
    #[cfg(unix)]
    #[test]
    fn walk_errors_are_reported() {
        use std::os::unix::fs::PermissionsExt;
        let root = tmp("walk_errors_are_reported");
        repo(
            &root,
            &[
                ".gitlab-ci.yml",
                "ignored/x.gitlab-ci.yml",
                "ci/locked/x.gitlab-ci.yml",
            ],
        );
        std::fs::write(root.join(".gitignore"), "ignored/\n[z-a]\n").unwrap();
        let locked = root.join("ci/locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let _restore = Restore(locked.clone());
        if std::fs::read_dir(&locked).is_ok() {
            eprintln!("skipped: permissions do not apply (running as root?)");
            return;
        }
        let opts = WalkOpts {
            from_root: true,
            ..WalkOpts::default()
        };
        let found = inputs(&root.join("ci"), &root, &[], opts);
        let displays: Vec<_> = found.files.iter().map(|i| i.display.as_str()).collect();
        assert_eq!(displays, ["../.gitignore", "../.gitlab-ci.yml"]);
        assert_eq!(
            found.errors,
            [ErrorEntry {
                file: "locked".into(),
                line: None,
                message: "Permission denied (os error 13)".into(),
            }]
        );
        assert_eq!(found.warnings.len(), 1, "{:?}", found.warnings);
        let w = &found.warnings[0];
        assert_eq!((w.file.as_str(), w.line), ("../.gitignore", Some(2)));
        assert!(w.message.contains("'[z-a]'"), "{w:?}");
    }

    /// D236 (P §10.4): an invalid ignore-file line is a structured
    /// warning: the shown file, its line and a message without either.
    /// (The permission fixture above checks the same through a subfolder.)
    #[test]
    fn ignore_file_warning_is_structured() {
        let root = tmp("ignore_file_warning_is_structured");
        repo(&root, &["a.yml"]);
        std::fs::write(root.join(".gitignore"), "ok/\n[z-a]\n").unwrap();
        let found = inputs(&root, &root, &[], WalkOpts::default());
        let [w] = found.warnings.as_slice() else {
            panic!("one warning: {:?}", found.warnings)
        };
        assert_eq!((w.file.as_str(), w.line), (".gitignore", Some(2)), "{w:?}");
        assert!(w.message.contains("'[z-a]'"), "{w:?}");
        assert!(
            !w.message.contains(".gitignore"),
            "no location in it: {w:?}"
        );
    }

    #[test]
    fn walked_file_claimed_twice_is_a_file_error() {
        let root = tmp("walked_file_claimed_twice_is_a_file_error");
        repo(&root, &["x.yml", "y.yml"]);
        let (p1, p2) = (set(&["*.yml"]), set(&["x.yml"]));
        let claims = [("p1", &p1), ("p2", &p2)];
        let r = route(
            inputs(&root, &root, &[], WalkOpts::default()).files,
            &claims,
            None,
        )
        .unwrap();
        assert_eq!(shown(&r), [("y.yml".to_string(), "p1")]);
        assert_eq!(
            r.conflicts,
            [(
                "p1",
                ErrorEntry {
                    file: "x.yml".into(),
                    line: None,
                    message: claimed_by("x.yml", "p1", "p2"),
                }
            )]
        );
        let explicit = route(
            inputs(&root, &root, &paths(&["x.yml"]), WalkOpts::default()).files,
            &claims,
            None,
        );
        assert_eq!(
            explicit.unwrap_err(),
            Fatal(claimed_by("x.yml", "p1", "p2"))
        );
    }
}

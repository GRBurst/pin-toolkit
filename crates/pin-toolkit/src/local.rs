//! The local copies of a run (D640, D647, V1e-2a): checkouts that may serve
//! the files of a followed project, found and qualified here because the
//! owner check and the cwd are the toolkit's; pin-core routes and reads.
#![allow(dead_code)] // build-up: V1e2a.T2

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::follow::{LocalCopies, LocalCopy, LocalKind};
use pin_core::git::{self, NoGitDirs, git_dirs};
use pin_core::policy::ProjectPath;
use pin_core::registry_host::host_key;
use pin_core::share::{TEXT_MAX, clip};
use pin_core::term::escape;

use crate::config::{self, EffSources};
use crate::{Process, walk};

/// A checkout found without a `sources` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Canonical.
    root: PathBuf,
    /// The host (`host_key` form) and path of its origin.
    origin: (String, ProjectPath),
    owned: bool,
    /// The folder for messages: relative to the cwd, escaped, clipped.
    shown: String,
}

impl Candidate {
    /// As a copy of `kind`; `listed` as [`listed_child`] takes it.
    fn copy(&self, kind: LocalKind, listed: &[PathBuf]) -> LocalCopy {
        let (host, project) = self.origin.clone();
        LocalCopy {
            dir: self.root.clone(),
            shown: self.shown.clone(),
            host,
            project,
            kind,
            foreign: !self.owned && !listed_child(&self.root, listed),
        }
    }
}

/// The run's repositories, looked at once per run.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct RunCandidates(Vec<Candidate>);

/// The checkouts directly in each listed group folder, each folder scanned
/// once per run (D606).
#[derive(Default)]
pub(crate) struct GroupScan(RefCell<BTreeMap<PathBuf, Vec<Candidate>>>);

/// Whether the checkout at `dir` is the user's own (D648): the folder, its
/// `.git` entry and the git dirs behind a `.git` file are each the current
/// user's or root's (D182), links judged as links. No `.git`, or git dirs
/// [`git_dirs`] refuses: not owned; a `.git` file that names no git dir
/// adds none.
pub(crate) fn owned(p: &Process, dir: &Path) -> bool {
    let trusted = |d: &Path| config::git_trusted(p, d);
    trusted(dir)
        && trusted(&dir.join(".git"))
        && matches!(git_dirs(dir, trusted), Ok(_) | Err(NoGitDirs::Missing))
}

/// Whether `dir` (canonical) lies directly in a `listed` folder, one of the
/// run's canonical `trusted-groups` (D609): there a checkout may be anyone's.
pub(crate) fn listed_child(dir: &Path, listed: &[PathBuf]) -> bool {
    dir.parent()
        .is_some_and(|parent| listed.iter().any(|l| l == parent))
}

/// The checkout at `root`; `None` without a `.git` entry or an origin that
/// names a project. The origin is read whoever owns the checkout: it only
/// tells which project it would serve, so that a foreign one can be named
/// (S41); whether its files may be read is [`owned`]'s answer (D648).
fn candidate(p: &Process, root: &Path) -> Option<Candidate> {
    let dir = std::fs::canonicalize(root).ok()?;
    if !config::git_entry(&dir.join(".git")) {
        return None;
    }
    let remote = git::origin(&dir, |_| true).ok()??;
    let host = match remote.port {
        Some(port) => format!("{}:{port}", remote.host),
        None => remote.host,
    };
    Some(Candidate {
        origin: (host_key(&host)?, ProjectPath::parse(&remote.path)?),
        owned: owned(p, &dir),
        shown: escape(&clip(&walk::shown(&p.cwd, root), TEXT_MAX)).into_owned(),
        root: dir,
    })
}

/// The repositories among the run's project `roots` whose origin names a
/// project (D647), sorted by folder, each folder once.
pub(crate) fn run_candidates(p: &Process, roots: &[PathBuf]) -> RunCandidates {
    let mut found: Vec<Candidate> = roots.iter().filter_map(|r| candidate(p, r)).collect();
    // `shown` decides between two names of one folder, not the roots' order.
    found.sort_by(|a, b| (&a.root, &a.shown).cmp(&(&b.root, &b.shown)));
    found.dedup_by(|a, b| a.root == b.root);
    RunCandidates(found)
}

/// The local copies of one project's run: the verdicts on its trusted
/// `sources` paths, the run's repositories and the children of its
/// `group_dirs`; `listed` are the run's `trusted-groups` folders.
pub(crate) fn copies(
    p: &Process,
    run: &RunCandidates,
    scan: &GroupScan,
    group_dirs: &[PathBuf],
    listed: &[PathBuf],
    s: &EffSources,
    home: Option<&Path>,
) -> LocalCopies {
    let _ = (p, run, scan, group_dirs, listed, s, home);
    LocalCopies::default()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use super::*;
    use crate::config::Owner;

    /// A fresh canonical `$CARGO_MANIFEST_DIR/.tmp/local-<name>-<pid>/`,
    /// removed when dropped.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("local-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir.canonicalize().unwrap())
    }

    impl Scratch {
        /// The folder `rel`, made with its parents.
        fn dir(&self, rel: &str) -> PathBuf {
            let dir = self.0.join(rel);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        fn write(&self, rel: &str, text: &str) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// The worktree `rel` of the repository `main`, whose git dirs are
        /// `<main>/git/worktrees/<gitdir>` and `<main>/git`.
        fn worktree(&self, rel: &str, main: &str, gitdir: &str) -> PathBuf {
            let git = self.dir(&format!("{main}/git/worktrees/{gitdir}"));
            std::fs::write(git.join("commondir"), "../..\n").unwrap();
            self.write(
                &format!("{rel}/.git"),
                &format!("gitdir: {}\n", git.display()),
            );
            self.0.join(rel)
        }
    }

    /// The process in `cwd` with the owner seam `seam`.
    fn process(cwd: &Path, seam: Option<fn(&Path) -> Owner>) -> Process {
        Process {
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: cwd.to_path_buf(),
            git_ceiling: None,
            owner_check: seam,
            terminal: None,
            store_dir: None,
        }
    }

    thread_local! {
        /// The entries [`by_name`] was asked about.
        static ASKED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    }

    /// The owner seam: another user owns an entry whose name starts with
    /// `foreign`, and the `.git` in a folder whose name ends in `-git`.
    fn by_name(path: &Path) -> Owner {
        ASKED.with_borrow_mut(|a| a.push(path.to_path_buf()));
        // No name: a common dir written as `../..`.
        let name = |p: &Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let their_git = path.parent().is_some_and(|d| name(d).ends_with("-git"));
        match name(path).starts_with("foreign") || (name(path) == ".git" && their_git) {
            true => Owner::Other,
            false => Owner::CurrentUser,
        }
    }

    /// `owned(dir)` through [`by_name`], and the entries asked about.
    fn asked(dir: &Path) -> (bool, Vec<PathBuf>) {
        ASKED.take();
        let own = owned(&process(dir, Some(by_name)), dir);
        let mut asked = ASKED.take();
        asked.sort();
        asked.dedup();
        (own, asked)
    }

    /// V1e2a.T11 (D648, D182): every entry a checkout comes through is
    /// asked about; the real check accepts what this process made.
    #[test]
    fn owned_all_entries() {
        let s = scratch("owned-all");
        s.dir("lib/.git");
        let lib = s.0.join("lib");
        assert_eq!(asked(&lib), (true, vec![lib.clone(), lib.join(".git")]));
        let wt = s.worktree("wt", "main", "w");
        let (own, seen) = asked(&wt);
        assert!(own);
        let seen: Vec<PathBuf> = seen.iter().map(|d| d.canonicalize().unwrap()).collect();
        let git = s.0.join("main/git");
        for entry in [&wt, &wt.join(".git"), &git, &git.join("worktrees/w")] {
            assert!(seen.contains(entry), "{entry:?} not in {seen:?}");
        }
        for dir in [&lib, &wt] {
            assert!(owned(&process(&s.0, None), dir), "{dir:?}, no seam");
        }
    }

    /// Another user's folder with the user's `.git` in it is not owned.
    #[test]
    fn owned_dir_foreign() {
        let s = scratch("owned-dir");
        s.dir("mine/.git");
        s.dir("foreign/.git");
        assert!(asked(&s.0.join("mine")).0);
        assert!(!asked(&s.0.join("foreign")).0);
    }

    #[test]
    fn owned_git_foreign() {
        let s = scratch("owned-git");
        s.dir("mine/.git");
        s.dir("dir-git/.git");
        s.worktree("file-git", "main", "w");
        assert!(asked(&s.0.join("mine")).0);
        assert!(!asked(&s.0.join("dir-git")).0, "a directory");
        assert!(!asked(&s.0.join("file-git")).0, "a file");
    }

    /// The git dirs behind a `.git` file count; one that names no git dir
    /// has none, a `.git` directory that names another is refused (D665).
    #[test]
    fn owned_linked_gitdir_foreign() {
        let s = scratch("owned-linked");
        assert!(asked(&s.worktree("wt", "main", "w")).0);
        assert!(!asked(&s.worktree("wt1", "main", "foreign")).0, "gitdir");
        let common = s.dir("foreign-common");
        let wt2 = s.worktree("wt2", "main", "x");
        s.write(
            "main/git/worktrees/x/commondir",
            &common.display().to_string(),
        );
        assert!(!asked(&wt2).0, "common dir");
        s.write("gone/.git", "gitdir: ../nowhere\n");
        assert!(asked(&s.0.join("gone")).0, "no git dir");
        s.write("inner/.git/commondir", "../../main/git\n");
        assert!(!asked(&s.0.join("inner")).0, "a commondir in `.git`");
    }

    /// A `.git` link is judged by its own owner, not its target's (D182).
    #[cfg(unix)]
    #[test]
    fn owned_symlinked_git_is_link_owner() {
        let s = scratch("owned-link");
        for (dir, target) in [("mine", "foreign-target"), ("their-git", "target")] {
            s.dir(dir);
            std::os::unix::fs::symlink(s.dir(target), s.0.join(dir).join(".git")).unwrap();
        }
        let mine = s.0.join("mine");
        assert_eq!(asked(&mine), (true, vec![mine.clone(), mine.join(".git")]));
        assert!(!asked(&s.0.join("their-git")).0);
    }

    /// D648, D182: root's checkout is accepted (a container's), unlike
    /// VD49's uid = euid; anyone else's is not.
    #[test]
    fn owned_root_accepted() {
        let s = scratch("owned-root");
        s.dir("lib/.git");
        let lib = s.0.join("lib");
        assert!(owned(&process(&s.0, Some(|_| Owner::Root)), &lib));
        assert!(!owned(&process(&s.0, Some(|_| Owner::Other)), &lib));
    }

    /// The repository `rel` with the origin `url`.
    fn repo(s: &Scratch, rel: &str, url: &str) -> PathBuf {
        let config = format!("[remote \"origin\"]\n\turl = {url}\n");
        s.write(&format!("{rel}/.git/config"), &config);
        s.0.join(rel)
    }

    const LIB: &str = "https://gitlab.example.com/teama/ci-lib.git";

    /// V1e2a.T12 (D647): each repository of the run by its origin, a
    /// worktree by its main repository's; the host in `host_key` form, the
    /// path as written.
    #[test]
    fn run_candidates_by_origin() {
        let s = scratch("run-origin");
        let wt = s.worktree("c", "main", "w");
        let url = "[remote \"origin\"]\n\turl = https://git.example.com:8443/x/y/Z\n";
        s.write("main/git/config", url);
        let roots = [
            wt,
            repo(&s, "b", "git@gitlab.example.com:TeamA/app.git"),
            repo(&s, "a", "https://GitLab.example.com:443/teama/ci-lib.git"),
        ];
        let RunCandidates(found) = run_candidates(&process(&s.0.join("a"), None), &roots);
        let want = [
            ("a", ".", "gitlab.example.com", "teama/ci-lib"),
            ("b", "../b", "gitlab.example.com", "TeamA/app"),
            ("c", "../c", "git.example.com:8443", "x/y/Z"),
        ];
        let want = want.map(|(rel, shown, host, path)| Candidate {
            root: s.0.join(rel),
            origin: (host.into(), ProjectPath::parse(path).unwrap()),
            owned: true,
            shown: shown.into(),
        });
        assert_eq!(found, want);
    }

    /// No candidate: a loose folder, a folder that is gone, a repository
    /// without an origin or whose origin names no project, a git file the
    /// reader refuses.
    #[test]
    fn run_candidates_skip_loose_and_unparseable() {
        let s = scratch("run-skip");
        s.dir("bare/.git");
        repo(&s, "big", &format!("{LIB}\n#{}", "x".repeat(1 << 20)));
        let roots = [
            s.dir("loose"),
            s.0.join("gone"),
            s.0.join("bare"),
            repo(&s, "path", "/srv/git/teama/ci-lib.git"),
            repo(&s, "single", "https://gitlab.example.com/ci-lib.git"),
            repo(&s, "percent", "https://gitlab.example.com/teama/ci%2Flib"),
            s.0.join("big"),
            repo(&s, "lib", LIB),
        ];
        let RunCandidates(found) = run_candidates(&process(&s.0, None), &roots);
        let found: Vec<&str> = found.iter().map(|c| c.shown.as_str()).collect();
        assert_eq!(found, ["lib"]);
    }

    /// D648: another user's repository is found by its origin all the same
    /// (S41 warns about it) and is foreign, unless it lies directly in a
    /// listed folder; also when the run names it through a link.
    #[cfg(unix)]
    #[test]
    fn run_candidate_foreign_marked() {
        let s = scratch("run-foreign");
        std::os::unix::fs::symlink(s.dir("g"), s.0.join("link")).unwrap();
        repo(&s, "g/foreign-in-git", LIB);
        let roots = [
            repo(&s, "foreign-out-git", LIB),
            s.0.join("link/foreign-in-git"),
            repo(&s, "mine", LIB),
        ];
        let RunCandidates(found) = run_candidates(&process(&s.0, Some(by_name)), &roots);
        let copy = |rel: &str, shown: &str, foreign| LocalCopy {
            dir: s.0.join(rel),
            shown: shown.into(),
            host: "gitlab.example.com".into(),
            project: ProjectPath::parse("teama/ci-lib").unwrap(),
            kind: LocalKind::Run,
            foreign,
        };
        let copies = |listed: &[PathBuf]| -> Vec<LocalCopy> {
            let copy = |c: &Candidate| c.copy(LocalKind::Run, listed);
            found.iter().map(copy).collect()
        };
        let want = |inner| {
            [
                copy("foreign-out-git", "foreign-out-git", true),
                copy("g/foreign-in-git", "link/foreign-in-git", inner),
                copy("mine", "mine", false),
            ]
        };
        assert_eq!(copies(&[s.0.join("g")]), want(false));
        assert_eq!(copies(&[]), want(true));
    }

    /// The folder's name is not the user's text: escaped and clipped.
    #[test]
    fn run_candidate_shown_escaped() {
        let s = scratch("run-shown");
        let long = "n".repeat(TEXT_MAX + 1);
        let roots = [repo(&s, "a\u{1b}[31m\nb", LIB), repo(&s, &long, LIB)];
        let RunCandidates(found) = run_candidates(&process(&s.0, None), &roots);
        let found: Vec<&str> = found.iter().map(|c| c.shown.as_str()).collect();
        let clipped = format!("{}…", "n".repeat(TEXT_MAX));
        assert_eq!(found, ["a\\u{1b}[31m\\u{a}b", &clipped]);
    }

    /// The `n`th order of `items` (`n` below its factorial).
    fn order<T: Clone>(items: &[T], mut n: usize) -> Vec<T> {
        let mut left = items.to_vec();
        let mut out = Vec::new();
        while !left.is_empty() {
            out.push(left.remove(n % left.len()));
            n /= left.len() + 1;
        }
        out
    }

    /// VD43: ∀ orders of the roots, the same candidates, sorted by folder,
    /// a folder the run names twice (once through a link) once.
    #[cfg(unix)]
    #[test]
    fn run_candidates_order_independent() {
        let s = scratch("run-order");
        let mut roots: Vec<PathBuf> = ["b", "a", "c"].map(|r| repo(&s, r, LIB)).into();
        std::os::unix::fs::symlink(s.0.join("b"), s.0.join("z")).unwrap();
        roots.push(s.0.join("z"));
        let p = process(&s.0, None);
        let first = run_candidates(&p, &roots);
        let found: Vec<&PathBuf> = first.0.iter().map(|c| &c.root).collect();
        assert_eq!(found, [&s.0.join("a"), &s.0.join("b"), &s.0.join("c")]);
        let orders: BTreeSet<Vec<PathBuf>> = (0..24).map(|n| order(&roots, n)).collect();
        assert_eq!(orders.len(), 24);
        for roots in orders {
            assert_eq!(run_candidates(&p, &roots), first, "{roots:?}");
        }
    }

    /// D609: only a listed folder's own children; not deeper ones, nor
    /// those of an unlisted folder below it, nor the folder itself.
    #[test]
    fn listed_child_direct_only() {
        let listed = [PathBuf::from("/h/G"), PathBuf::from("/h/G/x/y")];
        let rows = [
            ("/h/G/lib", true),
            ("/h/G/x/y/lib", true),
            ("/h/G/x", true),
            ("/h/G/x/lib", false),
            ("/h/G/lib/sub/deep", false),
            ("/h/G", false),
            ("/h/Go/lib", false),
            ("/", false),
        ];
        for (dir, want) in rows {
            assert_eq!(listed_child(Path::new(dir), &listed), want, "{dir}");
        }
        assert!(!listed_child(Path::new("/h/G/lib"), &[]));
    }
}

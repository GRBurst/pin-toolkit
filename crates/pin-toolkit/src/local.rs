//! The local copies of a run (D640, D647, V1e-2a): checkouts that may serve
//! the files of a followed project, found and qualified here because the
//! owner check and the cwd are the toolkit's; pin-core routes and reads.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pin_core::diag::Diagnostics;
use pin_core::follow::{LocalCopies, LocalCopy, LocalKind, LocalRefusal};
use pin_core::git::{self, NoGitDirs, Refused, git_dirs};
use pin_core::policy::ProjectPath;
use pin_core::registry_host::host_key;
use pin_core::share::{TEXT_MAX, clip};
use pin_core::term::escape;

use crate::config::value::{SourceValue, local_dir};
use crate::config::{self, EffSources};
use crate::{Process, walk};

/// A checkout found without a `sources` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Canonical.
    root: PathBuf,
    /// The host (`host_key` form) and path of its origin.
    origin: (String, ProjectPath),
    /// Not another user's.
    owned: bool,
    /// The folder as [`shown`] gives it.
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

/// The entries of one group folder that are looked at (D647).
const GROUP_SCAN_MAX: usize = 2048;

/// The checkouts directly in each listed group folder, each folder scanned
/// once per run (D606).
pub(crate) struct GroupScan<'a> {
    found: RefCell<BTreeMap<PathBuf, Vec<Candidate>>>,
    diag: &'a Diagnostics,
}

impl<'a> GroupScan<'a> {
    pub(crate) fn new(diag: &'a Diagnostics) -> Self {
        Self {
            found: RefCell::default(),
            diag,
        }
    }

    /// The checkouts directly in `folder`, one of a project's listed group
    /// folders (canonical, `ProjectEnv.group_dirs`; D609), by name.
    fn children(&self, p: &Process, folder: &Path) -> Vec<Candidate> {
        let mut found = self.found.borrow_mut();
        found
            .entry(folder.to_path_buf())
            .or_insert_with(|| self.scan(p, folder))
            .clone()
    }

    /// Looks at the first [`GROUP_SCAN_MAX`] entries by name, a note naming
    /// a folder with more. A link is no child: it could point anywhere.
    fn scan(&self, p: &Process, folder: &Path) -> Vec<Candidate> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut names: Vec<OsString> = entries.map(|e| e.file_name()).collect();
        names.sort_unstable();
        if names.len() > GROUP_SCAN_MAX {
            names.truncate(GROUP_SCAN_MAX);
            let text = format!(
                "group folder {} has more than {GROUP_SCAN_MAX} entries; the rest are not looked \
                 at for checkouts",
                shown(p, folder)
            );
            self.diag.note(None, None, text);
        }
        let is_dir = |d: &PathBuf| std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir());
        (names.iter().map(|name| folder.join(name)))
            .filter(is_dir)
            .filter_map(|dir| candidate(p, &dir))
            .collect()
    }
}

/// Whose a checkout is (D648).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    User,
    Another,
    /// The user's folder and `.git`, but with git dirs that [`git_dirs`]
    /// refuses for another reason: nothing of it can be opened.
    Unclear,
}

/// Whose the checkout at `dir` is: the user's if the folder, its `.git` entry
/// and the git dirs behind a `.git` file are each the current user's or root's
/// (D182), links judged as links. A `.git` file that names no git dir adds
/// none.
fn whose(p: &Process, dir: &Path) -> Whose {
    let trusted = |d: &Path| config::git_trusted(p, d);
    if !trusted(dir) || !trusted(&dir.join(".git")) {
        return Whose::Another;
    }
    match git_dirs(dir, trusted) {
        Ok(_) | Err(NoGitDirs::Missing) => Whose::User,
        Err(NoGitDirs::Refused(Refused::Untrusted)) => Whose::Another,
        Err(NoGitDirs::Refused(_) | NoGitDirs::CommonDirInGitDir) => Whose::Unclear,
    }
}

/// Whether `dir` (canonical) lies directly in a `listed` folder, one of
/// [`config::RunConfig::listed_groups`] (D609): there a checkout may be
/// anyone's.
pub(crate) fn listed_child(dir: &Path, listed: &[PathBuf]) -> bool {
    dir.parent()
        .is_some_and(|parent| listed.iter().any(|l| l == parent))
}

/// `dir` for messages: relative to the cwd, escaped, clipped.
fn shown(p: &Process, dir: &Path) -> String {
    escape(&clip(&walk::shown(&p.cwd, dir), TEXT_MAX)).into_owned()
}

/// The checkout at `root`; `None` without a `.git` entry or an origin that
/// names a project. The origin is read whoever owns the checkout: it only
/// tells which project it would serve, so that a foreign one can be named
/// (S41); whether its files may be read is [`whose`]'s answer (D648).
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
        owned: whose(p, &dir) != Whose::Another,
        shown: shown(p, root),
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

/// The copy at the local path `written` of the `sources` entry of `key`
/// (D650), relative to `base`, the folder of the file that sets it, or to
/// `home` (D649): a checkout whose origin has the path `key`, on any host
/// (it becomes the file host, D652), the user's own or directly in a
/// `listed` folder. Its folder is in no message (R8.3-1).
fn entry_verdict(
    p: &Process,
    key: &ProjectPath,
    written: &str,
    base: &Path,
    home: Option<&Path>,
    listed: &[PathBuf],
) -> Result<LocalCopy, LocalRefusal> {
    let found = candidate(p, &local_dir(written, base, home))
        .filter(|c| c.origin.1.as_str().eq_ignore_ascii_case(key.as_str()))
        .ok_or(LocalRefusal::NotCheckout)?;
    let copy = found.copy(LocalKind::Sources, listed);
    if copy.foreign {
        return Err(LocalRefusal::Foreign);
    }
    Ok(LocalCopy {
        shown: String::new(),
        ..copy
    })
}

/// The local copies of one project's run (D651): the verdicts on its
/// trusted `sources` paths (a repository's name none, S27), the run's
/// repositories, then the children of its `group_dirs`, innermost first;
/// `listed` are the run's [`config::RunConfig::listed_groups`], `home` the
/// canonical `$HOME`.
pub(crate) fn copies(
    p: &Process,
    run: &RunCandidates,
    scan: &GroupScan<'_>,
    group_dirs: &[PathBuf],
    listed: &[PathBuf],
    s: &EffSources,
    home: Option<&Path>,
) -> LocalCopies {
    let mut out = LocalCopies::default();
    for (folded, (key, v, _)) in &s.trusted {
        // A loaded entry's key parses and its file has a folder.
        if let SourceValue::Local(written) = v
            && let Some(key) = ProjectPath::parse(key)
            && let Some(base) = s.bases.get(folded)
        {
            out.set_entry(&key, entry_verdict(p, &key, written, base, home, listed));
        }
    }
    for c in &run.0 {
        out.push_auto(c.copy(LocalKind::Run, listed));
    }
    for c in group_dirs.iter().flat_map(|dir| scan.children(p, dir)) {
        out.push_auto(c.copy(LocalKind::Group, listed));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use super::*;
    use crate::config::Owner;

    /// A fresh canonical `$CARGO_MANIFEST_DIR/.tmp/local-<name>-<pid>/`,
    /// removed when dropped.
    pub(crate) struct Scratch(pub(crate) PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("local-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir.canonicalize().unwrap())
    }

    impl Scratch {
        /// The folder `rel`, made with its parents.
        pub(crate) fn dir(&self, rel: &str) -> PathBuf {
            let dir = self.0.join(rel);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        pub(crate) fn write(&self, rel: &str, text: &str) {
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
    pub(crate) fn process(cwd: &Path, seam: Option<fn(&Path) -> Owner>) -> Process {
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

    fn owned(p: &Process, dir: &Path) -> bool {
        whose(p, dir) == Whose::User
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
    pub(crate) fn repo(s: &Scratch, rel: &str, url: &str) -> PathBuf {
        let config = format!("[remote \"origin\"]\n\turl = {url}\n");
        s.write(&format!("{rel}/.git/config"), &config);
        s.0.join(rel)
    }

    pub(crate) const LIB: &str = "https://gitlab.example.com/teama/ci-lib.git";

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

    /// The folder of each of `found`, relative to `s`.
    fn rels(s: &Scratch, found: &[Candidate]) -> Vec<String> {
        let rel = |c: &Candidate| c.root.strip_prefix(&s.0).unwrap().display().to_string();
        found.iter().map(rel).collect()
    }

    /// V1e2a.T13 (D647, D537): a listed folder's own repositories by name,
    /// whoever owns them; not deeper ones, loose folders, files, nor the
    /// folder itself.
    #[test]
    fn group_children_direct_only() {
        let s = scratch("group-direct");
        for rel in ["g/lib", "g/foreign-app-git", "g", "g/sub/inner", "other"] {
            repo(&s, rel, LIB);
        }
        s.dir("g/loose");
        s.dir("g/no-origin/.git");
        s.write("g/file", "");
        let diag = Diagnostics::default();
        let p = process(&s.0.join("g/lib"), Some(by_name));
        let found = GroupScan::new(&diag).children(&p, &s.0.join("g"));
        let copy = |rel: &str, shown: &str| LocalCopy {
            dir: s.0.join(rel),
            shown: shown.into(),
            host: "gitlab.example.com".into(),
            project: ProjectPath::parse("teama/ci-lib").unwrap(),
            kind: LocalKind::Group,
            foreign: false,
        };
        let want = [
            copy("g/foreign-app-git", "../foreign-app-git"),
            copy("g/lib", "."),
        ];
        let listed = [s.0.join("g")];
        let copies = found.iter().map(|c| c.copy(LocalKind::Group, &listed));
        assert_eq!(copies.collect::<Vec<_>>(), want);
        assert_eq!(diag.take(), []);
    }

    /// D647: a link in a trusted folder could point anywhere: not followed,
    /// wherever it leads.
    #[cfg(unix)]
    #[test]
    fn group_children_symlink_skipped() {
        let s = scratch("group-link");
        repo(&s, "out", LIB);
        repo(&s, "g/lib", LIB);
        for (link, target) in [("g/a", "out"), ("g/z", "g/lib"), ("g/gone", "nowhere")] {
            std::os::unix::fs::symlink(s.0.join(target), s.0.join(link)).unwrap();
        }
        let diag = Diagnostics::default();
        let found = GroupScan::new(&diag).children(&process(&s.0, None), &s.0.join("g"));
        assert_eq!(rels(&s, &found), ["g/lib"]);
    }

    /// D609: of a project's chain only the listed folders are scanned; the
    /// checkouts beside the project in an unlisted folder below one (an
    /// archive) are not even looked at.
    #[test]
    fn group_children_unlisted_folder_never_scanned() {
        let s = scratch("group-unlisted");
        for rel in ["h/G/lib", "h/G/x/lib", "h/G/x/app"] {
            repo(&s, rel, LIB);
        }
        s.write("h/G/x/.pin-toolkit.toml", "version = 1\n");
        let groups = "version = 1\ntrusted-groups = [\"~/G\"]\n";
        s.write("xdg/pin-toolkit/config.toml", groups);
        let mut p = process(&s.0.join("h/G/x/app"), Some(by_name));
        for (var, dir) in [("HOME", "h"), ("XDG_CONFIG_HOME", "xdg")] {
            p.env
                .insert(var.into(), s.0.join(dir).display().to_string());
        }
        let (cli, _) = crate::cli::parse(&["pin-toolkit".into()]).unwrap();
        let run = config::load_run(&p, &cli).unwrap();
        let loaded = config::load_project(&p, &run, &p.cwd, &cli).unwrap();
        ASKED.take();
        let diag = Diagnostics::default();
        let scan = GroupScan::new(&diag);
        let found: Vec<Candidate> = (loaded.group_dirs.iter())
            .flat_map(|dir| scan.children(&p, dir))
            .collect();
        assert_eq!(rels(&s, &found), ["h/G/lib"]);
        let below = |a: &PathBuf| a.starts_with(s.0.join("h/G/x"));
        assert!(!ASKED.take().iter().any(below));
    }

    /// D647: the first 2048 entries by name, of any kind; more give one
    /// note, the folder's name escaped.
    #[test]
    fn group_children_cap_note() {
        let s = scratch("group-cap");
        for n in 1..GROUP_SCAN_MAX {
            s.write(&format!("g\u{1b}/f{n:04}"), "");
        }
        repo(&s, "g\u{1b}/lib", LIB);
        let (p, diag) = (process(&s.0, None), Diagnostics::default());
        let children = || {
            let found = GroupScan::new(&diag).children(&p, &s.0.join("g\u{1b}"));
            (rels(&s, &found), diag.take())
        };
        assert_eq!(children(), (vec!["g\u{1b}/lib".into()], vec![]), "2048");
        s.write("g\u{1b}/a", "");
        let (found, notes) = children();
        assert_eq!(found, [""; 0], "`lib` is the 2049th");
        let [note] = &notes[..] else {
            panic!("{notes:?}")
        };
        assert_eq!(note.severity, pin_core::diag::Severity::Note);
        let want = "group folder g\\u{1b} has more than 2048 entries; the rest are not looked at \
                    for checkouts";
        assert_eq!(note.message, want);
    }

    /// D647, VD43: a folder is scanned once per run: the second project sees
    /// what the first saw, nothing is asked again; another folder has its
    /// own scan.
    #[test]
    fn group_children_scanned_once() {
        let s = scratch("group-once");
        let (g, h) = (s.0.join("g"), s.0.join("h"));
        repo(&s, "g/lib", LIB);
        repo(&s, "h/lib", LIB);
        let (p, diag) = (process(&s.0, Some(by_name)), Diagnostics::default());
        let scan = GroupScan::new(&diag);
        let first = scan.children(&p, &g);
        assert_eq!(rels(&s, &first), ["g/lib"]);
        repo(&s, "g/new", LIB);
        repo(&s, "h/new", LIB);
        ASKED.take();
        assert_eq!(scan.children(&p, &g), first);
        assert_eq!(ASKED.take(), [""; 0].map(PathBuf::from));
        assert_eq!(rels(&s, &scan.children(&p, &h)), ["h/lib", "h/new"]);
    }

    /// The verdict on the entry `teama/ci-lib` = `written` of a config file
    /// in `s`'s folder `cfg`, with `s` as `$HOME`, through [`by_name`].
    fn verdict(s: &Scratch, written: &str, listed: &[PathBuf]) -> Result<LocalCopy, LocalRefusal> {
        let key = ProjectPath::parse("teama/ci-lib").unwrap();
        let p = process(&s.dir("cwd"), Some(by_name));
        entry_verdict(&p, &key, written, &s.0.join("cfg"), Some(&s.0), listed)
    }

    /// The copy of the entry `teama/ci-lib` at `rel`.
    fn sources_copy(s: &Scratch, rel: &str) -> LocalCopy {
        LocalCopy {
            dir: s.0.join(rel),
            shown: String::new(),
            host: "gitlab.example.com".into(),
            project: ProjectPath::parse("teama/ci-lib").unwrap(),
            kind: LocalKind::Sources,
            foreign: false,
        }
    }

    /// V1e2a.T14 (D650, VD48): a checkout of the entry's project, its path
    /// in any case and on any host (the file host, D652), its folder the
    /// link's target; nothing to print (R8.3-1).
    #[cfg(unix)]
    #[test]
    fn sources_path_checkout_ok() {
        let s = scratch("sources-ok");
        repo(&s, "lib", LIB);
        repo(&s, "other", "git@git.example.org:TeamA/CI-Lib.git");
        std::os::unix::fs::symlink(s.0.join("lib"), s.0.join("link")).unwrap();
        let abs = s.0.join("lib").display().to_string();
        for written in [&abs, "../lib", "~/lib", "../link"] {
            assert_eq!(
                verdict(&s, written, &[]),
                Ok(sources_copy(&s, "lib")),
                "{written}"
            );
        }
        let other = LocalCopy {
            host: "git.example.org".into(),
            project: ProjectPath::parse("TeamA/CI-Lib").unwrap(),
            ..sources_copy(&s, "other")
        };
        assert_eq!(verdict(&s, "../other", &[]), Ok(other));
    }

    /// VD48: another project's checkout, also one whose path only starts or
    /// ends like the key's; whoever owns it.
    #[test]
    fn sources_path_wrong_origin() {
        let s = scratch("sources-origin");
        for (rel, path) in [
            ("a", "teamb/ci-lib"),
            ("b", "teama/ci-lib/sub"),
            ("c", "x/teama/ci-lib"),
            ("foreign", "teamb/ci-lib"),
        ] {
            repo(&s, rel, &format!("https://gitlab.example.com/{path}.git"));
            let got = verdict(&s, &format!("../{rel}"), &[]);
            assert_eq!(got, Err(LocalRefusal::NotCheckout), "{path}");
        }
        repo(&s, "lib", LIB);
        assert_eq!(verdict(&s, "../lib", &[]), Ok(sources_copy(&s, "lib")));
    }

    /// A loose folder, a file, a folder inside a checkout and one whose
    /// `.git` has no origin are no checkouts.
    #[test]
    fn sources_path_no_git() {
        let s = scratch("sources-no-git");
        repo(&s, "lib", LIB);
        s.write("lib/sub/build.yml", "");
        s.dir("bare/.git");
        s.dir("loose");
        for rel in ["loose", "lib/sub", "lib/sub/build.yml", "bare", "lib/.git"] {
            let got = verdict(&s, &format!("../{rel}"), &[]);
            assert_eq!(got, Err(LocalRefusal::NotCheckout), "{rel}");
        }
        assert_eq!(verdict(&s, "../lib", &[]), Ok(sources_copy(&s, "lib")));
    }

    #[test]
    fn sources_path_missing_dir() {
        let s = scratch("sources-missing");
        let gone = s.0.join("gone").display().to_string();
        for written in [&gone, "../gone", "~/gone", "~nobody/lib"] {
            let got = verdict(&s, written, &[]);
            assert_eq!(got, Err(LocalRefusal::NotCheckout), "{written}");
        }
        // Made later, it is found: the folder decides, not the spelling.
        repo(&s, "gone", LIB);
        assert_eq!(verdict(&s, &gone, &[]), Ok(sources_copy(&s, "gone")));
    }

    /// D648: another user's checkout is refused as such, by the owner of
    /// its folder or its `.git`, unless it lies directly in a listed folder
    /// (of the link's target, not of the link).
    #[cfg(unix)]
    #[test]
    fn sources_path_foreign() {
        let s = scratch("sources-foreign");
        repo(&s, "g/foreign", LIB);
        repo(&s, "g/dir-git", LIB);
        s.dir("mine");
        std::os::unix::fs::symlink(s.0.join("g/foreign"), s.0.join("mine/link")).unwrap();
        for (written, rel) in [
            ("../g/foreign", "g/foreign"),
            ("../g/dir-git", "g/dir-git"),
            ("../mine/link", "g/foreign"),
        ] {
            for listed in [&[][..], &[s.0.join("mine")]] {
                let got = verdict(&s, written, listed);
                assert_eq!(got, Err(LocalRefusal::Foreign), "{written} {listed:?}");
            }
            let got = verdict(&s, written, &[s.0.join("g")]);
            assert_eq!(got, Ok(sources_copy(&s, rel)), "{written}");
        }
    }

    /// D649: relative to the folder of the file that sets it, as opened: a
    /// linked config folder's `..` is beside the link, not its target; not
    /// relative to the cwd.
    #[cfg(unix)]
    #[test]
    fn sources_path_relative_to_its_file() {
        let s = scratch("sources-relative");
        for rel in ["lib", "store/lib", "cwd/lib", "cwd/cfg/lib"] {
            repo(&s, rel, LIB);
        }
        s.dir("store/hm");
        std::os::unix::fs::symlink(s.0.join("store/hm"), s.0.join("cfg")).unwrap();
        assert_eq!(verdict(&s, "../lib", &[]), Ok(sources_copy(&s, "lib")));
        assert_eq!(verdict(&s, "lib", &[]), Err(LocalRefusal::NotCheckout));
        repo(&s, "store/hm/lib", LIB);
        let inner = sources_copy(&s, "store/hm/lib");
        assert_eq!(verdict(&s, "./lib", &[]), Ok(inner));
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

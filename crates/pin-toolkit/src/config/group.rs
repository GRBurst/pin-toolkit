//! Group configs (P §6.1, M-G): the `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project root that is no repository of its
//! own. [`chain`] finds a project's group folders and files from a
//! [`Probe`] of the filesystem; [`resolve_trusted`] turns `trusted-groups`
//! into canonical folders below `$HOME`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Fatal;

/// The name of a group file (as a repository file, D525).
pub const FILE: &str = ".pin-toolkit.toml";

/// What [`chain`] needs of one project.
#[derive(Debug, Clone, Copy)]
pub struct ChainInput<'a> {
    /// The canonical project root.
    pub root: &'a Path,
    /// The canonical absolute `$HOME`, never `/` (D538).
    pub home: Option<&'a Path>,
    /// The canonical `trusted-groups` (`[]` when no global file was read).
    pub trusted: &'a [PathBuf],
    pub ci: bool,
    /// The global config was named (`--global-config`, env; D522).
    pub named_global: bool,
    /// `group-config-in-ci` (PD44).
    pub opt_in: bool,
}

/// The filesystem as [`chain`] sees it.
pub trait Probe {
    /// `dir/.git` exists (a folder or a file).
    fn git(&self, dir: &Path) -> bool;
    /// `dir/.pin-toolkit.toml` exists (a symbolic link included).
    fn file(&self, dir: &Path) -> bool;
}

/// A project's group folders and files (D518).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chain {
    /// The folders meeting conditions 1–4 and 6 that `trusted-groups`
    /// lists, outermost first, with or without a file: the trusted group
    /// folders (T35d, D606; T39a, D609). A folder it does not list is
    /// never one, whatever its file's role.
    pub dirs: Vec<PathBuf>,
    /// `dir/FILE` of the `dirs` with a file, outermost first: trusted
    /// group layers.
    pub files: Vec<PathBuf>,
    /// H1 (D601; every project since T35a, D608; T39a, D609): the applied
    /// files whose folder `trusted-groups` does not list, outermost first:
    /// the project's own files, gated like its repository file or
    /// `loose`, each at its place in the chain (between trusted ones
    /// where entries nest, see [`Chain::applied`]). A `.git` entry does
    /// not change it.
    pub inner: Vec<PathBuf>,
    /// PD46: `root/FILE` as the innermost group layer of a loose root,
    /// unless `trusted-groups` lists the root itself: then that file is
    /// the last of `files` (T35c, D605).
    pub loose: Option<PathBuf>,
    /// The files not applied, for the run's messages.
    pub skipped: Vec<(PathBuf, Skip)>,
}

impl Chain {
    /// The applied chain files in chain order, outermost first, each with
    /// whether it is the project's own (`inner` or `loose`; D601, D609):
    /// `files` and `inner` interleaved by depth (each is a folder on the
    /// root's path), then `loose`.
    pub fn applied(&self) -> Vec<(&Path, bool)> {
        let trusted = self.files.iter().map(|f| (f.as_path(), false));
        let own = self.inner.iter().map(|f| (f.as_path(), true));
        let mut all: Vec<(&Path, bool)> = trusted.chain(own).collect();
        all.sort_by_key(|(f, _)| f.components().count());
        all.extend(self.loose.iter().map(|f| (f.as_path(), true)));
        all
    }
}

/// Why a group file is not applied (D528).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Untrusted,
    Ci,
}

/// The group chain of one project (P §6.1, D518): the proper ancestors
/// of the root strictly below `$HOME`, outermost first, up to the first
/// one with a `.git` entry (condition 3: it and every folder below it lie
/// inside a repository).
pub fn chain(input: &ChainInput<'_>, probe: &impl Probe) -> Chain {
    let mut chain = Chain::default();
    let Some(home) = input.home else {
        return chain;
    };
    let root = input.root;
    // T39a (D609): a folder's file is trusted only where the folder
    // itself is listed.
    let listed = |d: &Path| input.trusted.iter().any(|t| t == d);
    let mut below: Vec<&Path> = (root.ancestors().skip(1))
        .take_while(|d| *d != home && d.starts_with(home))
        .collect();
    below.reverse();
    let mut inside = false;
    for dir in below {
        if probe.git(dir) {
            inside = true;
            break;
        }
        match reason(input, dir) {
            // T35d (D606), T39a (D609): a group folder is a listed one,
            // its file a trusted group layer. H1 (D601, D608): a file in
            // a trusted folder not listed itself is the project's own,
            // wherever the run starts and whether or not a `.git` lies
            // between: nobody listed its folder.
            None if listed(dir) => {
                if probe.file(dir) {
                    chain.files.push(dir.join(FILE));
                }
                chain.dirs.push(dir.to_path_buf());
            }
            None if probe.file(dir) => chain.inner.push(dir.join(FILE)),
            None => {}
            Some(why) if probe.file(dir) => chain.skipped.push((dir.join(FILE), why)),
            Some(_) => {}
        }
    }
    // PD46, D523: a loose root meeting 2–3 with a file. Untrusted, or in
    // CI without a named global (that could have trusted it), the file is
    // the root's repository layer, as without groups.
    let loose = !inside && root != home && root.starts_with(home) && !probe.git(root);
    if loose && probe.file(root) {
        match reason(input, root) {
            // T35c (D605): the root itself listed: its file is trusted,
            // an ordinary group layer, as seen from a folder below it.
            None if listed(root) => chain.files.push(root.join(FILE)),
            None => chain.loose = Some(root.join(FILE)),
            Some(Skip::Ci) if input.named_global => chain.skipped.push((root.join(FILE), Skip::Ci)),
            Some(_) => {}
        }
    }
    chain
}

/// Why the group file of `dir` (meeting conditions 1–3) is not applied, in
/// D518's order; `None`: it is (conditions 4 and 6). In CI without a named
/// global no `trusted-groups` was read (PD44), so that comes first.
fn reason(input: &ChainInput<'_>, dir: &Path) -> Option<Skip> {
    let trusted = input.trusted.iter().any(|t| dir.starts_with(t));
    if input.ci && !input.named_global {
        Some(Skip::Ci)
    } else if !trusted {
        Some(Skip::Untrusted)
    } else if !counts(input.ci, input.named_global, input.opt_in) {
        Some(Skip::Ci)
    } else {
        None
    }
}

/// Condition 6 (PD33, PD44): in CI the `trusted-groups` count only from a
/// `named_global` file and with the opt-in.
pub fn counts(ci: bool, named_global: bool, opt_in: bool) -> bool {
    !ci || (named_global && opt_in)
}

/// `dir` (canonical) meets conditions 2–4 of a group folder (D530):
/// strictly below `home`, neither it nor a folder between `home` and it
/// holds a `.git` entry, and `trusted` lists it or a folder above it.
pub fn is_group_dir(dir: &Path, home: &Path, trusted: &[PathBuf], probe: &impl Probe) -> bool {
    dir != home
        && dir.starts_with(home)
        && trusted.iter().any(|t| dir.starts_with(t))
        && !dir
            .ancestors()
            .take_while(|d| *d != home)
            .any(|d| probe.git(d))
}

/// The canonical absolute `$HOME` of `vars`, `None` for a relative,
/// missing or `/` home (D538: "strictly below `/`" would be every
/// folder). Absolute as `config::global_path` wants it.
pub fn canonical_home(vars: &BTreeMap<String, String>) -> Option<PathBuf> {
    let home = vars
        .get("HOME")
        .map(Path::new)
        .filter(|h| h.is_absolute())?;
    let canonical = std::fs::canonicalize(home).ok()?;
    (canonical != Path::new("/")).then_some(canonical)
}

/// The canonical `trusted-groups` entries, each strictly below `home`
/// (canonical, [`canonical_home`]); `global` names the global file in the
/// error (D519). `~/x` is `home/x`. A missing folder is kept: its longest
/// existing ancestor canonical, the rest as written (it never matches a
/// chain folder until it exists). Only `load_run` calls it, never
/// `config check` (D536, F2); `global::parse` checked the form.
pub fn resolve_trusted(
    entries: &[String],
    home: Option<&Path>,
    global: &str,
) -> Result<Vec<PathBuf>, Fatal> {
    // N1 (K echo rule): the entry's index, never its value.
    let refuse = |i: usize| {
        Fatal(format!(
            "{global}: trusted-groups[{i}] must be a folder below $HOME"
        ))
    };
    let resolve = |(i, e): (usize, &String)| {
        let home = home.ok_or_else(|| refuse(i))?;
        let path = match e.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(e),
        };
        if !path.is_absolute() {
            return Err(refuse(i));
        }
        match canonical_prefix(&path) {
            Some(c) if c != home && c.starts_with(home) => Ok(c),
            _ => Err(refuse(i)),
        }
    };
    entries.iter().enumerate().map(resolve).collect()
}

/// `path` (absolute) with its longest existing ancestor canonical and
/// the missing rest appended; `None` on any other error or where the
/// missing rest holds a `..` (it cannot be resolved).
fn canonical_prefix(path: &Path) -> Option<PathBuf> {
    let mut missing = Vec::new();
    let mut at = path;
    loop {
        match std::fs::canonicalize(at) {
            Ok(c) => return Some(missing.iter().rev().fold(c, |c, n| c.join(n))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(at.file_name()?);
                at = at.parent()?;
            }
            Err(_) => return None,
        }
    }
}

/// The real filesystem, entries not followed (`symlink_metadata`): a
/// `.git` entry is [`super::git_entry`]'s, as for the walk (T35b, D604), a
/// symlinked group file is found and then refused by the owner check
/// (D542). An entry that cannot be looked up counts as there (a file goes
/// to the opener, D540).
#[derive(Debug, Clone, Copy, Default)]
pub struct FsProbe;

impl FsProbe {
    fn has(dir: &Path, name: &str) -> bool {
        !matches!(std::fs::symlink_metadata(dir.join(name)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }
}

impl Probe for FsProbe {
    fn git(&self, dir: &Path) -> bool {
        super::git_entry(&dir.join(".git"))
    }

    fn file(&self, dir: &Path) -> bool {
        Self::has(dir, FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A filesystem of `.git` entries and group files, by folder.
    #[derive(Default)]
    struct Fake {
        git: BTreeSet<PathBuf>,
        file: BTreeSet<PathBuf>,
    }

    impl Probe for Fake {
        fn git(&self, dir: &Path) -> bool {
            self.git.contains(dir)
        }

        fn file(&self, dir: &Path) -> bool {
            self.file.contains(dir)
        }
    }

    fn fake(git: &[&str], file: &[&str]) -> Fake {
        Fake {
            git: git.iter().map(PathBuf::from).collect(),
            file: file.iter().map(PathBuf::from).collect(),
        }
    }

    fn paths(ds: &[&str]) -> Vec<PathBuf> {
        ds.iter().map(PathBuf::from).collect()
    }

    fn files(ds: &[&str]) -> Vec<PathBuf> {
        ds.iter().map(|d| Path::new(d).join(FILE)).collect()
    }

    fn skipped(ds: &[(&str, Skip)]) -> Vec<(PathBuf, Skip)> {
        ds.iter()
            .map(|(d, r)| (Path::new(d).join(FILE), *r))
            .collect()
    }

    /// `chain` of `root` below `/h` (`ci`, `named`, `opt_in` as given).
    fn run(fs: &Fake, root: &str, trusted: &[&str], flags: (bool, bool, bool)) -> Chain {
        let trusted = paths(trusted);
        let input = ChainInput {
            root: Path::new(root),
            home: Some(Path::new("/h")),
            trusted: &trusted,
            ci: flags.0,
            named_global: flags.1,
            opt_in: flags.2,
        };
        chain(&input, fs)
    }

    const LOCAL: (bool, bool, bool) = (false, false, false);

    /// P §6.1 conditions 1–4 and 6, D518's reasons (PT-G2, PT-G8, PT-G10).
    #[test]
    fn chain_conditions() {
        // PT-G2: nested groups, outermost first; `$HOME`'s own `.git` and
        // file count for nothing (condition 3 looks strictly below it).
        let fs = fake(&["/h", "/h/H/G/a"], &["/h", "/h/H", "/h/H/G"]);
        let want = Chain {
            dirs: paths(&["/h/H", "/h/H/G"]),
            files: files(&["/h/H", "/h/H/G"]),
            ..Chain::default()
        };
        assert_eq!(run(&fs, "/h/H/G/a", &["/h/H", "/h/H/G"], LOCAL), want);
        // An entry trusts its subtree; its group folders are the listed
        // ones (T35d D606, T39a D609). G's file, in a folder the only
        // entry H does not list, is the repository's own, `inner` (T35a,
        // D608).
        let want = Chain {
            dirs: paths(&["/h/H"]),
            files: files(&["/h/H"]),
            inner: files(&["/h/H/G"]),
            ..Chain::default()
        };
        assert_eq!(run(&fs, "/h/H/G/a", &["/h/H"], LOCAL), want);
        // A trusted folder without a file is a group folder too; G's file
        // below the trusted H is `inner` for the loose root `a` (D601).
        let bare = fake(&[], &["/h/H/G"]);
        let want = Chain {
            dirs: paths(&["/h/H"]),
            inner: files(&["/h/H/G"]),
            ..Chain::default()
        };
        assert_eq!(run(&bare, "/h/H/G/a", &["/h/H"], LOCAL), want);
        // PT-G8: nothing inside the repository Q is a group, G above it is.
        let fs = fake(&["/h/G/Q"], &["/h/G", "/h/G/Q", "/h/G/Q/sub"]);
        let want = Chain {
            dirs: paths(&["/h/G"]),
            files: files(&["/h/G"]),
            ..Chain::default()
        };
        for root in ["/h/G/Q/m", "/h/G/Q/sub/n"] {
            assert_eq!(run(&fs, root, &["/h/G"], LOCAL), want, "{root}");
        }
        // Outside `$HOME`, or without one: no group.
        let fs = fake(&[], &["/srv", "/srv/x"]);
        assert_eq!(run(&fs, "/srv/x/a", &["/srv/x"], LOCAL), Chain::default());
        assert_eq!(run(&fs, "/h", &[], LOCAL), Chain::default());
        let trusted = paths(&["/srv/x"]);
        let input = ChainInput {
            root: Path::new("/srv/x/a"),
            home: None,
            trusted: &trusted,
            ci: false,
            named_global: false,
            opt_in: false,
        };
        assert_eq!(chain(&input, &fs), Chain::default());
        // Partly trusted: the untrusted file is skipped, warned once.
        let fs = fake(&["/h/H/G/a"], &["/h/H", "/h/H/G", "/h/H/G/a"]);
        let want = Chain {
            dirs: paths(&["/h/H/G"]),
            files: files(&["/h/H/G"]),
            skipped: skipped(&[("/h/H", Skip::Untrusted)]),
            ..Chain::default()
        };
        assert_eq!(run(&fs, "/h/H/G/a", &["/h/H/G"], LOCAL), want);
        // CI (PD33, PD44, D518): unnamed global → every file `Ci`, no
        // folder (PT-G10's `group_dirs`); named, untrusted → `Untrusted`
        // (even with the opt-in); named, trusted, no opt-in → `Ci`;
        // named, trusted, opt-in → applied.
        let fs = fake(&[], &["/h/H/G"]);
        let all = &["/h/H", "/h/H/G"][..];
        let ci = |named, opt_in| (true, named, opt_in);
        for opt_in in [false, true] {
            let want = Chain {
                skipped: skipped(&[("/h/H/G", Skip::Ci)]),
                ..Chain::default()
            };
            assert_eq!(run(&fs, "/h/H/G/a", all, ci(false, opt_in)), want);
            let want = Chain {
                skipped: skipped(&[("/h/H/G", Skip::Untrusted)]),
                ..Chain::default()
            };
            assert_eq!(run(&fs, "/h/H/G/a", &[], ci(true, opt_in)), want);
        }
        let want = Chain {
            skipped: skipped(&[("/h/H/G", Skip::Ci)]),
            ..Chain::default()
        };
        assert_eq!(run(&fs, "/h/H/G/a", all, ci(true, false)), want);
        let want = Chain {
            dirs: paths(all),
            files: files(&["/h/H/G"]),
            ..Chain::default()
        };
        assert_eq!(run(&fs, "/h/H/G/a", all, ci(true, true)), want);
    }

    /// The levels of [`chain_property`]'s tree, `$HOME` and above it at
    /// index `home`, the project root last.
    const LEVELS: [&str; 5] = ["/h", "/h/d1", "/h/d1/d2", "/h/d1/d2/d3", "/h/d1/d2/d3/r"];

    /// The expected chain of the root `LEVELS[4]`, computed level by level
    /// from P §6.1's conditions (§G.2): no ancestor walk, no prefix test;
    /// `listed[k]`: `trusted-groups` lists level k. With it the expected
    /// [`Chain::applied`], level by level.
    fn oracle(
        home: usize,
        git: &[bool],
        file: &[bool],
        listed: &[bool],
        f: (bool, bool, bool),
    ) -> (Chain, Vec<(PathBuf, bool)>) {
        let (ci, named, opt_in) = f;
        let mut want = Chain::default();
        let mut applied = Vec::new();
        for k in home + 1..5 {
            // 1: a proper ancestor of the root (the root: PD46's loose
            // file); 2: strictly below `$HOME`.
            // 3: neither k nor a level between `$HOME` and k has a `.git`.
            if (home + 1..=k).any(|j| git[j]) {
                continue;
            }
            // 4: k is a listed level or below one.
            let trusted = (0..=k).any(|j| listed[j]);
            // 6: no CI job, or a named global and the opt-in (D518).
            let reason = if ci && !named {
                Some(Skip::Ci)
            } else if !trusted {
                Some(Skip::Untrusted)
            } else if ci && !opt_in {
                Some(Skip::Ci)
            } else {
                None
            };
            let dir = PathBuf::from(LEVELS[k]);
            let at = dir.join(FILE);
            if k == 4 {
                // PD46, D523: the loose root's own file is its innermost
                // group layer, ignored in CI only where a named global
                // could have trusted it; else its repository layer.
                match reason {
                    _ if !file[k] => {}
                    // T35c (D605): the root itself listed: a trusted layer.
                    None if listed[4] => {
                        want.files.push(at.clone());
                        applied.push((at, false));
                    }
                    None => {
                        want.loose = Some(at.clone());
                        applied.push((at, true));
                    }
                    Some(Skip::Ci) if named => want.skipped.push((at, Skip::Ci)),
                    Some(_) => {}
                }
                continue;
            }
            match reason {
                None => {
                    // T39a (D609): a listed level's file is trusted, any
                    // other is the project's own, a `.git` or not (D601,
                    // D608); only a listed level is a group folder (D606).
                    match (file[k], listed[k]) {
                        (true, true) => want.files.push(at.clone()),
                        (true, false) => want.inner.push(at.clone()),
                        (false, _) => {}
                    }
                    if file[k] {
                        applied.push((at, !listed[k]));
                    }
                    if listed[k] {
                        want.dirs.push(dir);
                    }
                }
                Some(r) if file[k] => want.skipped.push((at, r)),
                Some(_) => {}
            }
        }
        (want, applied)
    }

    /// The §13.3 chain property, brute force (§G.2, D533): every tree of
    /// `.git` entries and files on the levels `$HOME`/d1/d2/d3/root, with
    /// `$HOME` at `/h` or `/h/d1`, every set of `trusted-groups` entries
    /// among d1/d2/d3/root (nested ones included, T39a D609), CI, named
    /// global and opt-in.
    #[test]
    fn chain_property() {
        let mut cases = 0;
        for (home, home_dir) in LEVELS.iter().enumerate().take(2) {
            for bits in 0u32..1 << 10 {
                let git: Vec<bool> = (0..5).map(|j| bits & (1 << j) != 0).collect();
                let file: Vec<bool> = (0..5).map(|j| bits & (1 << (j + 5)) != 0).collect();
                let pick = |on: &[bool]| -> Vec<&str> {
                    (0..5).filter(|&j| on[j]).map(|j| LEVELS[j]).collect()
                };
                let fs = fake(&pick(&git), &pick(&file));
                for entries in 0u32..1 << 4 {
                    // Bit j: level j + 1 listed (`$HOME`'s level never is).
                    let listed: Vec<bool> = (0..5)
                        .map(|j| j > 0 && entries & (1 << (j - 1)) != 0)
                        .collect();
                    let list: Vec<PathBuf> = pick(&listed).iter().map(PathBuf::from).collect();
                    for f in 0..8 {
                        let flags = (f & 1 != 0, f & 2 != 0, f & 4 != 0);
                        let input = ChainInput {
                            root: Path::new(LEVELS[4]),
                            home: Some(Path::new(home_dir)),
                            trusted: &list,
                            ci: flags.0,
                            named_global: flags.1,
                            opt_in: flags.2,
                        };
                        let (want, applied) = oracle(home, &git, &file, &listed, flags);
                        let got = chain(&input, &fs);
                        let ctxt =
                            format!("home {home} git {git:?} file {file:?} {listed:?} {flags:?}");
                        assert_eq!(got, want, "{ctxt}");
                        let got_applied: Vec<(PathBuf, bool)> = (got.applied().into_iter())
                            .map(|(p, o)| (p.to_path_buf(), o))
                            .collect();
                        assert_eq!(got_applied, applied, "applied {ctxt}");
                        cases += 1;
                    }
                    // `is_group_dir` (D530): conditions 2–4 per level.
                    for (k, dir) in LEVELS.iter().enumerate() {
                        let want = k > home
                            && !(home + 1..=k).any(|j| git[j])
                            && (0..=k).any(|j| listed[j]);
                        let got = is_group_dir(Path::new(dir), Path::new(home_dir), &list, &fs);
                        assert_eq!(got, want, "is_group_dir {dir} home {home} git {git:?}");
                    }
                }
            }
        }
        assert_eq!(cases, 2 * 1024 * 16 * 8);
    }

    /// PD46, D523 (PT-G16's pure half): a loose root's own file in a
    /// trusted folder is its innermost group layer; untrusted, or in CI
    /// without a named global, it stays the repository layer (neither
    /// `loose` nor skipped); in CI with a named global but no opt-in it
    /// is ignored for both roles.
    #[test]
    fn loose_root_is_group() {
        let fs = fake(&[], &["/h/G", "/h/G/x"]);
        let loose = |trusted: &[&str], flags| run(&fs, "/h/G/x", trusted, flags).loose;
        let file = Some(Path::new("/h/G/x").join(FILE));
        assert_eq!(loose(&["/h/G"], LOCAL), file);
        // T35c (D605, D523 amended): the root itself listed trusts its
        // file: a group layer, not the loose one.
        let listed = run(&fs, "/h/G/x", &["/h/G/x"], LOCAL);
        let want = (None, files(&["/h/G/x"]));
        assert_eq!((listed.loose, listed.files), want, "the root itself listed");
        let only = |s: &[(&str, Skip)]| Chain {
            skipped: skipped(s),
            ..Chain::default()
        };
        let untrusted = only(&[("/h/G", Skip::Untrusted)]);
        assert_eq!(run(&fs, "/h/G/x", &[], LOCAL), untrusted);
        assert_eq!(loose(&["/h/G"], (true, true, true)), file);
        let unnamed = only(&[("/h/G", Skip::Ci)]);
        assert_eq!(run(&fs, "/h/G/x", &["/h/G"], (true, false, true)), unnamed);
        assert_eq!(run(&fs, "/h/G/x", &[], (true, true, false)).loose, None);
        let both = only(&[("/h/G", Skip::Ci), ("/h/G/x", Skip::Ci)]);
        assert_eq!(run(&fs, "/h/G/x", &["/h/G"], (true, true, false)), both);
        // A repository root, a root inside one, no file, outside `$HOME`,
        // `$HOME` itself: no loose layer.
        let cases = [
            (fake(&["/h/G/x"], &["/h/G/x"]), "/h/G/x"),
            (fake(&["/h/G"], &["/h/G/x"]), "/h/G/x"),
            (fake(&[], &[]), "/h/G/x"),
            (fake(&[], &["/srv/x"]), "/srv/x"),
            (fake(&[], &["/h"]), "/h"),
        ];
        for (fs, root) in cases {
            assert_eq!(
                run(&fs, root, &["/h/G", "/srv", "/h"], LOCAL).loose,
                None,
                "{root}"
            );
        }
        // `is_group_dir` (D530): conditions 2–4, no CI rule.
        let fs = fake(&["/h/R"], &[]);
        let trusted = paths(&["/h/G", "/h/R"]);
        let home = Path::new("/h");
        for (dir, want) in [
            ("/h/G", true),
            ("/h/G/x/y", true),
            ("/h", false),
            ("/h/o", false),
        ]
        .into_iter()
        .chain([("/h/R", false), ("/h/R/s", false), ("/srv/G", false)])
        {
            assert_eq!(
                is_group_dir(Path::new(dir), home, &trusted, &fs),
                want,
                "{dir}"
            );
        }
    }

    /// H1 (D601; T35a, D608; T39a, D609): of any root, the applied files
    /// in a trusted folder that `trusted-groups` does not list are `inner`
    /// (outermost first), those at a listed folder stay `files`; with
    /// nested entries an `inner` file lies between trusted ones (the final
    /// review's fp1), the same for every root below; a repository root and
    /// a root inside a repository alike (no `loose` file there); an
    /// untrusted chain has none.
    #[test]
    fn inner_files_below_innermost() {
        let all = ["/h/G", "/h/G/x", "/h/G/x/s", "/h/G/x/s/r"];
        let fs = fake(&[], &all);
        let root = "/h/G/x/s/r";
        // The group folders: those of the trusted files (T35d, D606).
        let want = |outer: &[&str], inner: &[&str]| Chain {
            dirs: paths(outer),
            files: files(outer),
            inner: files(inner),
            loose: Some(Path::new(root).join(FILE)),
            ..Chain::default()
        };
        let got = run(&fs, root, &["/h/G"], LOCAL);
        assert_eq!(got, want(&["/h/G"], &["/h/G/x", "/h/G/x/s"]));
        let got = run(&fs, root, &["/h/G", "/h/G/x"], LOCAL);
        assert_eq!(got, want(&["/h/G", "/h/G/x"], &["/h/G/x/s"]), "innermost");
        let got = run(&fs, root, &["/h/G/x", "/h/G"], LOCAL);
        assert_eq!(got, want(&["/h/G", "/h/G/x"], &["/h/G/x/s"]), "any order");
        // T39a (D609): nested entries G and G/x/s: x's file, between
        // them, is the project's own, at its place in the chain.
        let nested = Chain {
            dirs: paths(&["/h/G", "/h/G/x/s"]),
            files: files(&["/h/G", "/h/G/x/s"]),
            inner: files(&["/h/G/x"]),
            loose: Some(Path::new(root).join(FILE)),
            ..Chain::default()
        };
        let got = run(&fs, root, &["/h/G", "/h/G/x/s"], LOCAL);
        assert_eq!(got, nested, "nested entries");
        let order: Vec<(&Path, bool)> = all
            .iter()
            .map(|d| Path::new(*d))
            .zip([false, true, false, true])
            .collect();
        let order: Vec<(PathBuf, bool)> = order.iter().map(|(d, o)| (d.join(FILE), *o)).collect();
        let applied: Vec<(PathBuf, bool)> = (got.applied().into_iter())
            .map(|(p, o)| (p.to_path_buf(), o))
            .collect();
        assert_eq!(applied, order, "chain order");
        // The same for the root x/s itself: x's file is its own.
        let got = run(&fs, "/h/G/x/s", &["/h/G", "/h/G/x/s"], LOCAL);
        assert_eq!(got.inner, files(&["/h/G/x"]), "from x/s");
        // T35c (D605): the root itself listed: its file trusted; x's and
        // x/s's, not listed, the project's own (D609).
        let got = run(&fs, root, &["/h/G", "/h/G/x/s/r"], LOCAL);
        let listed = Chain {
            dirs: paths(&["/h/G"]),
            files: files(&["/h/G", "/h/G/x/s/r"]),
            inner: files(&["/h/G/x", "/h/G/x/s"]),
            ..Chain::default()
        };
        assert_eq!(got, listed, "the root itself listed");
        let ci = run(&fs, root, &["/h/G"], (true, true, true));
        assert_eq!(ci, want(&["/h/G"], &["/h/G/x", "/h/G/x/s"]), "CI opt-in");
        // T35a (D608): a repository root, or a root inside one (its chain
        // ends at the `.git`): the same split, no loose file.
        let repo = fake(&[root], &all);
        let got = run(&repo, root, &["/h/G"], LOCAL);
        let want_repo = Chain {
            loose: None,
            ..want(&["/h/G"], &["/h/G/x", "/h/G/x/s"])
        };
        assert_eq!(got, want_repo, "a repository root");
        let inside = fake(&["/h/G/x/s"], &all);
        let got = run(&inside, root, &["/h/G"], LOCAL);
        let want_inside = Chain {
            loose: None,
            ..want(&["/h/G"], &["/h/G/x"])
        };
        assert_eq!(got, want_inside, "a root inside a repository");
        let got = run(&inside, root, &["/h/G", "/h/G/x"], LOCAL);
        assert_eq!(got.files, files(&["/h/G", "/h/G/x"]), "x listed");
        assert!(got.inner.is_empty() && got.loose.is_none(), "{got:?}");
        // Untrusted: skipped, none inner.
        let got = run(&fs, root, &[], LOCAL);
        assert!(got.inner.is_empty() && got.files.is_empty(), "{got:?}");
    }

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/`, canonical (R7).
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// [`FsProbe`]: a `.git` file (a submodule, a worktree) counts as a
    /// `.git` entry, and so does a dangling `.git` symlink, as for the walk
    /// (T35b, D604); a symlinked group file, dangling or not, is reported
    /// (and then refused by the owner check, D542).
    #[cfg(unix)]
    #[test]
    fn fs_probe_sees_git_files() {
        let dir = scratch("group-probe");
        for d in [
            "sub",
            "repo/.git",
            "plain",
            "linked",
            "dangling",
            "regular",
            "gone",
        ] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::os::unix::fs::symlink("missing", dir.join("gone/.git")).unwrap();
        assert!(FsProbe.git(&dir.join("gone")), "a dangling .git link");
        let gone = crate::walk::git_root(&dir.join("gone"));
        assert_eq!(
            gone.as_deref(),
            Some(dir.join("gone").as_path()),
            "the walk agrees"
        );
        std::fs::write(dir.join("sub/.git"), "gitdir: ../repo/.git\n").unwrap();
        std::fs::write(dir.join("regular").join(FILE), "version = 1\n").unwrap();
        std::os::unix::fs::symlink(
            "../regular/.pin-toolkit.toml",
            dir.join("linked").join(FILE),
        )
        .unwrap();
        std::os::unix::fs::symlink("missing.toml", dir.join("dangling").join(FILE)).unwrap();
        let probe = FsProbe;
        let git = |d: &str| probe.git(&dir.join(d));
        let file = |d: &str| probe.file(&dir.join(d));
        assert!(git("sub") && git("repo") && !git("plain") && !git("regular"));
        assert!(file("regular") && file("linked") && file("dangling"));
        assert!(!file("plain") && !file("sub"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D538 (review L3): `$HOME` for groups is absolute, as
    /// `config::global_path` wants it, and canonical; `/` is none.
    #[cfg(unix)]
    #[test]
    fn canonical_home_rules() {
        let dir = scratch("group-home");
        std::fs::create_dir(dir.join("real")).unwrap();
        std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
        std::os::unix::fs::symlink("/", dir.join("slash")).unwrap();
        let home = |h: Option<&Path>| {
            let vars = h.map(|h| ("HOME".to_string(), h.display().to_string()));
            canonical_home(&vars.into_iter().collect())
        };
        assert_eq!(home(Some(&dir.join("link"))), Some(dir.join("real")));
        assert_eq!(home(Some(&dir.join("real"))), Some(dir.join("real")));
        assert_eq!(home(Some(Path::new("/"))), None);
        assert_eq!(home(Some(&dir.join("slash"))), None, "a link to /");
        assert_eq!(
            home(Some(&dir.join("real/..").join("..").join(".."))).as_deref(),
            { Some(dir.parent().unwrap().parent().unwrap()) }
        );
        assert_eq!(home(Some(Path::new("rel/home"))), None);
        assert_eq!(home(Some(Path::new(""))), None);
        assert_eq!(home(Some(&dir.join("missing"))), None);
        assert_eq!(home(None), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D519 (P §6.1, PT-G3's unit half): each entry canonical and
    /// strictly below the canonical `$HOME`; a missing folder is kept in
    /// its lexical form; anything else is fatal, naming the global file.
    #[cfg(unix)]
    #[test]
    fn trusted_groups_entry_rules_unit() {
        let dir = scratch("group-trusted");
        let home = dir.join("home");
        for d in ["home/p/q", "outside"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::os::unix::fs::symlink(dir.join("outside"), home.join("out")).unwrap();
        std::os::unix::fs::symlink(&home, dir.join("home-link")).unwrap();
        let g = "/cfg/config.toml";
        let resolve = |entries: &[&str], home: Option<&Path>| {
            let entries: Vec<String> = entries.iter().map(|e| e.to_string()).collect();
            resolve_trusted(&entries, home, g)
        };
        let ok = |entries: &[&str]| resolve(entries, Some(&home));
        let refused = |i: usize| {
            Err(Fatal(format!(
                "{g}: trusted-groups[{i}] must be a folder below $HOME"
            )))
        };
        let abs = |rel: &str| dir.join(rel).display().to_string();
        let (p, q) = (home.join("p"), home.join("p/q"));
        assert_eq!(ok(&["~/p"]), Ok(vec![p.clone()]));
        assert_eq!(ok(&[&abs("home/p"), "~/p/q"]), Ok(vec![p.clone(), q]));
        assert_eq!(
            ok(&[&abs("home-link/p")]),
            Ok(vec![p.clone()]),
            "through a link"
        );
        assert_eq!(
            ok(&["~/gone"]),
            Ok(vec![home.join("gone")]),
            "missing: lexical"
        );
        assert_eq!(ok(&[]), Ok(vec![]));
        assert_eq!(resolve(&[], None), Ok(vec![]));
        assert_eq!(resolve(&["~/p"], None), refused(0), "no $HOME");
        for e in [
            "/etc",
            "/",
            "~/out",
            "~/out/x",
            "~/",
            "~/gone/../../x",
            "relative/x",
            // Forms `global::entry_form` (T5) accepts that resolve to no
            // folder strictly below `$HOME` (lane P's note).
            "~//etc",
            "~//",
            "~/.",
            "~/./.",
            "~/..",
            "~/p/../..",
        ] {
            assert_eq!(ok(&["~/p", e]), refused(1), "{e}");
        }
        for e in [
            abs("home"),
            abs("home/out"),
            abs("outside"),
            abs("home/../outside"),
        ] {
            assert_eq!(ok(&[&e]), refused(0), "{e}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

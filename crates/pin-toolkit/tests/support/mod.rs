//! Shared helpers of the pin-toolkit integration tests: scratch repos under
//! `$CARGO_MANIFEST_DIR/.tmp/` (always with a `.git/` directory, so the
//! git-root walk-up never reaches this repository) and `execute` calls with
//! an explicit env map (no machine credentials reach a test).

#![allow(dead_code)] // every test binary uses a different subset

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pin_core::run::ResolverEnv;
use pin_toolkit::config::Owner;
use pin_toolkit::terminal::Terminal;
use pin_toolkit::{Output, Process, execute};

/// A fresh scratch repo `.tmp/{name}-{pid}/` with an empty `.git/`.
pub fn repo(name: &str) -> PathBuf {
    let dir = group(name);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

/// A fresh scratch folder `.tmp/{name}-{pid}/` WITHOUT `.git/`: a loose
/// folder for runs through [`run_group`] (whose `.git` lookups stop at
/// [`ceiling`]). The ceiling stops only the toolkit's own `.git` lookups;
/// the `ignore` crate (`parents`, `require_git`) still sees this
/// repository, so its own `.gitignore` applies here but not in a real
/// loose folder — no test may depend on it.
pub fn group(name: &str) -> PathBuf {
    let dir = ceiling().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A scratch folder that is removed when it is dropped, also after a panic
/// (M-R.T36, N9; the older tests keep [`repo`] and leave theirs behind).
pub struct Scratch(pub PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&self.0, mode);
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// [`repo`], removed when the returned guard is dropped (M-R.T36, N9).
pub fn scratch_repo(name: &str) -> Scratch {
    Scratch(repo(name))
}

/// `$CARGO_MANIFEST_DIR/.tmp`: the `git_ceiling` of [`run_group`].
pub fn ceiling() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp")
}

/// Write `text` to `root/rel` (parents created).
pub fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Write a hand-made state file `root/rel` with a fixed mode: the file
/// 0600 and each directory below `root` on its path 0700, whatever the
/// process umask is (the state file is ignored when another user can
/// write it, so the fixture must not depend on umask 022).
pub fn state_file(root: &Path, rel: &str, text: &str) {
    write(root, rel, text);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let set = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let path = root.join(rel);
        for dir in path.ancestors().skip(1).take_while(|d| *d != root) {
            set(dir, 0o700);
        }
        set(&path, 0o600);
    }
}

/// `argv` as `OsString`s.
pub fn args(argv: &[&str]) -> Vec<OsString> {
    argv.iter().map(OsString::from).collect()
}

/// An env map from pairs.
pub fn env(vars: &[(&str, &str)]) -> BTreeMap<String, String> {
    vars.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// `execute(argv)` in `cwd` with the env map `vars`, resolvers untouched.
pub async fn run_in(cwd: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Output {
    run_tuned(cwd, argv, vars, |_| {}).await
}

/// [`run_in`] with `tune` applied to the resolver env (fakes).
pub async fn run_tuned(
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
    tune: impl FnOnce(&mut ResolverEnv),
) -> Output {
    execute(process(cwd, argv, vars), tune).await
}

/// [`run_tuned`] with `.git` lookups stopped at [`ceiling`] (D162), so a
/// [`group`] folder is loose.
pub async fn run_group(
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
    tune: impl FnOnce(&mut ResolverEnv),
) -> Output {
    let p = Process {
        git_ceiling: Some(ceiling()),
        ..process(cwd, argv, vars)
    };
    execute(p, tune).await
}

/// [`run_group`] with the owner of project roots' config files and
/// `.git` entries replaced by `owner` (D178, D182 seam).
pub async fn run_group_seamed(
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
    tune: impl FnOnce(&mut ResolverEnv),
    owner: fn(&Path) -> Owner,
) -> Output {
    let p = Process {
        git_ceiling: Some(ceiling()),
        owner_check: Some(owner),
        ..process(cwd, argv, vars)
    };
    execute(p, tune).await
}

/// A scripted terminal (M-R G.6): whether stdin and stderr are
/// terminals, the lines the user types (then end of input), and every
/// text the run wrote to it.
#[derive(Debug, Default)]
pub struct ScriptedTerminal {
    pub tty_in: bool,
    pub tty_err: bool,
    pub lines: Mutex<VecDeque<String>>,
    pub transcript: Mutex<String>,
    /// Sampled at each `read_line` (I-PROMPT: a request counter).
    probe: Mutex<Option<Probe>>,
    seen: Mutex<Vec<usize>>,
}

/// A counter read at each `read_line` of a [`ScriptedTerminal`].
struct Probe(Box<dyn Fn() -> usize + Send + Sync>);

impl std::fmt::Debug for Probe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Probe")
    }
}

impl ScriptedTerminal {
    /// Both streams terminals; the user types `lines`.
    pub fn tty(lines: &[&str]) -> Arc<Self> {
        Self::with(true, true, lines)
    }

    /// stdin a terminal or not (`tty_in`), stderr likewise (`tty_err`);
    /// the user types `lines`.
    pub fn with(tty_in: bool, tty_err: bool, lines: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            tty_in,
            tty_err,
            lines: Mutex::new(lines.iter().map(|l| format!("{l}\n")).collect()),
            ..Self::default()
        })
    }

    /// This terminal, recording `probe()` at each `read_line` (F.25).
    pub fn on_read(
        self: Arc<Self>,
        probe: impl Fn() -> usize + Send + Sync + 'static,
    ) -> Arc<Self> {
        *self.probe.lock().unwrap() = Some(Probe(Box::new(probe)));
        self
    }

    /// The probe's value at each `read_line`, in order.
    pub fn reads_seen(&self) -> Vec<usize> {
        self.seen.lock().unwrap().clone()
    }

    /// Everything written so far.
    pub fn transcript(&self) -> String {
        self.transcript.lock().unwrap().clone()
    }

    /// The lines not read yet.
    pub fn unread(&self) -> usize {
        self.lines.lock().unwrap().len()
    }
}

impl Terminal for ScriptedTerminal {
    fn stdin_is_terminal(&self) -> bool {
        self.tty_in
    }

    fn stderr_is_terminal(&self) -> bool {
        self.tty_err
    }

    fn read_line(&self) -> Option<String> {
        if let Some(Probe(probe)) = &*self.probe.lock().unwrap() {
            self.seen.lock().unwrap().push(probe());
        }
        self.lines.lock().unwrap().pop_front()
    }

    fn write(&self, text: &str) {
        self.transcript.lock().unwrap().push_str(text);
    }
}

/// [`run_tuned`] with the terminal `term` (M-R G.6).
pub async fn run_term(
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
    term: &Arc<ScriptedTerminal>,
    tune: impl FnOnce(&mut ResolverEnv),
) -> Output {
    let p = Process {
        terminal: Some(term.clone()),
        ..process(cwd, argv, vars)
    };
    execute(p, tune).await
}

/// [`run_term`] with the store directory `store` (D255 seam, G.6).
pub async fn run_term_store(
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
    term: &Arc<ScriptedTerminal>,
    tune: impl FnOnce(&mut ResolverEnv),
    store: &Path,
) -> Output {
    let p = Process {
        terminal: Some(term.clone()),
        store_dir: Some(store.to_path_buf()),
        ..process(cwd, argv, vars)
    };
    execute(p, tune).await
}

/// The process of `argv` in `cwd` with the env map `vars`, no seams.
fn process(cwd: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Process {
    Process {
        args: args(argv),
        env: env(vars),
        cwd: cwd.to_path_buf(),
        git_ceiling: None,
        owner_check: None,
        terminal: None,
        store_dir: None,
    }
}

/// Resolvers pointed at fakes: registry hosts `docker.io` and `ghcr.io` →
/// `registry`, GitLab `gitlab.com` → `gitlab` (API base).
pub fn fakes(registry: String, gitlab: String) -> impl FnOnce(&mut ResolverEnv) {
    move |env| {
        for host in ["docker.io", "ghcr.io"] {
            env.base_urls
                .registry
                .insert(host.to_string(), registry.clone());
        }
        env.base_urls
            .gitlab
            .insert("gitlab.com".to_string(), gitlab);
    }
}

/// A directory made unreadable (`000`) until dropped, which restores
/// `0o755` (also when an assertion panics: a leftover `000` directory
/// breaks the next run; M5d final N4).
#[cfg(unix)]
pub struct Locked(PathBuf);

#[cfg(unix)]
impl Drop for Locked {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// Make `dir` unreadable; `None` (after a skip note on stderr, mode
/// restored) where permissions do not apply, e.g. running as root.
#[cfg(unix)]
pub fn lock(dir: &Path) -> Option<Locked> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let locked = Locked(dir.to_path_buf());
    if std::fs::read_dir(dir).is_ok() {
        eprintln!("skipped: permissions do not apply (running as root?)");
        return None;
    }
    Some(locked)
}

/// Give the scratch repo `root` the `origin` remote `url`: a written
/// `.git/config`, never a `git` call.
pub fn origin(root: &Path, url: &str) {
    let config = format!("[remote \"origin\"]\n\turl = {url}\n");
    write(root, ".git/config", &config);
}

/// R-SUMMARY (D240): `stderr` without the lines of the end-of-run summary
/// block (`pin-toolkit: summary: …`), every other line kept as given. The
/// block's warnings carry no such prefix, so what is left is the stderr of a
/// `--no-summary` run.
pub fn no_summary(stderr: &str) -> String {
    stderr
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("pin-toolkit: summary: "))
        .collect()
}

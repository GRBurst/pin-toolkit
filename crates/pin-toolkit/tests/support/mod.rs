//! Shared helpers of the pin-toolkit integration tests: scratch repos under
//! `$CARGO_MANIFEST_DIR/.tmp/` (always with a `.git/` directory, so the
//! git-root walk-up never reaches this repository) and `execute` calls with
//! an explicit env map (no machine credentials reach a test).

#![allow(dead_code)] // every test binary uses a different subset

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pin_core::oci::{ImageRef, manifest_digest};
use pin_core::run::ResolverEnv;
use pin_toolkit::config::Owner;
use pin_toolkit::terminal::Terminal;
use pin_toolkit::{Output, Process, execute};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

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

/// A loose scratch folder `{name}` (see [`group`]) with an empty `home/`,
/// removed when the guard is dropped; the home is returned canonical, as
/// the group chain compares canonical paths (M-G).
pub fn home_tree(name: &str) -> (Scratch, PathBuf) {
    let dir = Scratch(group(name));
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let home = home.canonicalize().unwrap();
    (dir, home)
}

/// Write `text` as the default global config of `home`
/// (`home/.config/pin-toolkit/config.toml`) and return its path.
pub fn global_toml(home: &Path, text: &str) -> PathBuf {
    let rel = ".config/pin-toolkit/config.toml";
    write(home, rel, text);
    home.join(rel)
}

/// The env of a run with `home` as `$HOME`: `HOME`, `XDG_CONFIG_HOME`
/// (`home/.config`), `XDG_STATE_HOME` (`home/.local/state`) and `CI` as
/// given (`""` = not CI).
pub fn home_env(home: &Path, ci: &str) -> Vec<(String, String)> {
    let at = |rel: &str| home.join(rel).display().to_string();
    vec![
        ("HOME".into(), home.display().to_string()),
        ("XDG_CONFIG_HOME".into(), at(".config")),
        ("XDG_STATE_HOME".into(), at(".local/state")),
        ("CI".into(), ci.into()),
    ]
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

/// The registry hosts [`run_pass_repo`] maps to its fake (§G.1 shapes:
/// `reg` = `reg.example.com`). Any other host would reach the network.
pub const PASS_HOSTS: [&str; 7] = [
    "docker.io",
    "ghcr.io",
    "reg.example.com",
    "r1.example.com",
    "r2.example.com",
    "registry.example.com",
    "other.example.com",
];

/// The digest the fake of [`run_pass_repo`] serves for the image
/// `reference` (`host/repo:tag`; Docker Hub names as the registry API sees
/// them): distinct per host, repository and tag (V1d2b.T1b: the fakes of
/// pin-gitlab-ci's `tests/common` derive the digest from `repo:tag` only,
/// so `r1.example.com/app:1.0` and `r2.example.com/app:1.0` would share one).
pub fn digest_of(reference: &str) -> String {
    let r = ImageRef::parse(reference).unwrap_or_else(|e| panic!("{reference}: {e}"));
    served(r.host_str(), &r.api_repo(), r.effective_tag())
}

fn served(host: &str, repo: &str, tag: &str) -> String {
    manifest_digest(format!("{host}/{repo}:{tag}").as_bytes())
}

/// The registry fake of [`run_pass_repo`]: `/h/{host}/v2/{repo}/manifests/{tag}`
/// answers [`digest_of`] `{host}/{repo}:{tag}`; everything else is 404
/// (also GitLab, mapped to `/gitlab`).
struct PerHost;

impl Respond for PerHost {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let found = path.strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(served(host, repo, tag))
        });
        match found {
            Some(digest) => {
                ResponseTemplate::new(200).insert_header("docker-content-digest", digest)
            }
            None => ResponseTemplate::new(404),
        }
    }
}

/// Writes `files` (rel, text) into a fresh scratch repo, runs
/// `pin-toolkit <args…>` there against a registry fake serving
/// [`digest_of`] for every host of [`PASS_HOSTS`] (GitLab answers 404), and
/// returns the output and every file of `files` after the run. Builds its
/// own runtime: call it from a `#[test]`, not a `#[tokio::test]`.
pub fn run_pass_repo(files: &[(&str, &str)], args: &[&str]) -> (Output, BTreeMap<String, String>) {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let root = scratch_repo(&format!("pass-{}", RUNS.fetch_add(1, Ordering::SeqCst)));
    for (rel, text) in files {
        write(&root, rel, text);
    }
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let out = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(path_regex(r"^/h/.+$"))
            .respond_with(PerHost)
            .mount(&server)
            .await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            for host in PASS_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
            let gitlab = format!("{uri}/gitlab");
            env.base_urls
                .gitlab
                .insert("gitlab.com".to_string(), gitlab);
        };
        run_tuned(&root, &argv, &[], tune).await
    });
    let after = files
        .iter()
        .map(|(rel, _)| {
            let text = std::fs::read_to_string(root.join(rel)).unwrap();
            (rel.to_string(), text)
        })
        .collect();
    (out, after)
}

/// D407 (§F.14): every line that differs between `before` and `after`
/// (file → text) is listed in `readers` as (file, 1-based line, the
/// composed reference of every job reading it); they are one artifact,
/// and every digest added on that line is [`digest_of`] it. Lines not
/// listed are unchanged; no file and no line is added or removed. Image
/// digests only: a listed line must gain a `sha256:` digest.
pub fn assert_no_wrong_digest(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    readers: &[(&str, usize, &[&str])],
) {
    if let Err(e) = check_no_wrong_digest(before, after, readers) {
        panic!("assert_no_wrong_digest: {e}");
    }
}

/// [`assert_no_wrong_digest`] as a result: the first violation.
pub fn check_no_wrong_digest(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    readers: &[(&str, usize, &[&str])],
) -> Result<(), String> {
    if !before.keys().eq(after.keys()) {
        let (b, a): (Vec<_>, Vec<_>) = (before.keys().collect(), after.keys().collect());
        return Err(format!("the files differ: {b:?} before, {a:?} after"));
    }
    for (file, old) in before {
        let (old, new): (Vec<&str>, Vec<&str>) =
            (old.split('\n').collect(), after[file].split('\n').collect());
        if old.len() != new.len() {
            return Err(format!(
                "{file}: {} lines before, {} after",
                old.len(),
                new.len()
            ));
        }
        for (i, (o, n)) in old
            .iter()
            .zip(&new)
            .enumerate()
            .filter(|(_, (o, n))| o != n)
        {
            let line = i + 1;
            let here = |(f, l, _): &&(&str, usize, &[&str])| *f == file && *l == line;
            let Some((_, _, refs)) = readers.iter().find(here) else {
                return Err(format!(
                    "{file}:{line} changed and is not listed: {o:?} -> {n:?}"
                ));
            };
            let Some(first) = refs.first() else {
                return Err(format!("{file}:{line} is listed without a reader"));
            };
            if let Some(other) = refs.iter().find(|r| *r != first) {
                return Err(format!("{file}:{line} is read as {first} and as {other}"));
            }
            let added: Vec<&str> = digests(n).filter(|d| !o.contains(d)).collect();
            if added.is_empty() {
                return Err(format!(
                    "{file}:{line} changed without a digest: {o:?} -> {n:?}"
                ));
            }
            let want = digest_of(first);
            if let Some(bad) = added.iter().find(|d| **d != want) {
                return Err(format!(
                    "{file}:{line}: {bad} is not the digest of {first} ({want})"
                ));
            }
        }
    }
    Ok(())
}

/// The `sha256:<64 hex>` digests in `line`.
fn digests(line: &str) -> impl Iterator<Item = &str> {
    line.match_indices("sha256:")
        .filter_map(|(at, _)| line.get(at..at + 71))
        .filter(|d| d[7..].bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A repository config (`.pin-toolkit.toml`) turning resolve-anyway cases
/// A–C on for every name (V §5.9; §G.2: "every A–C key on").
pub const ANYWAY_ALL: &str =
    "[pin.resolve-anyway]\ndifferent-artifacts = true\nother-readers = true\noutside-run = true\n";

/// A repository config with the six A–C keys off (`<key> = false`,
/// `<key>-match = ""`): an off-state of the opt-in property (T24).
pub const ANYWAY_OFF: &str = "[pin.resolve-anyway]\ndifferent-artifacts = false\ndifferent-artifacts-match = \"\"\nother-readers = false\nother-readers-match = \"\"\noutside-run = false\noutside-run-match = \"\"\n";

/// `stderr` without the A3 notes (VD68: `pin-toolkit: note: <file>:<line>:
/// $NAME not resolved (<reason>)`), every other line kept as given (R3:
/// a `-v` expectation from before the notes equals `no_var_notes` of now).
pub fn no_var_notes(stderr: &str) -> String {
    let note = r"^pin-toolkit: note: .*: \$[A-Za-z_][A-Za-z0-9_]* not resolved \(";
    let note = regex::Regex::new(note).unwrap();
    stderr
        .split_inclusive('\n')
        .filter(|l| !note.is_match(l))
        .collect()
}

/// E2 (§G.2): every line (1-based, paired by index) whose comment differs
/// between `before` and `after`, with its comment in `after` ("" when it
/// lost it). A line's comment runs from the blanks before its first `#`
/// that starts the line or follows a blank to the line's end, so a site
/// comment reads `"  # 2.4.1"`; quotes are not parsed.
pub fn comments_added(before: &str, after: &str) -> Vec<(usize, String)> {
    let comment = |line: &str| {
        let bytes = line.as_bytes();
        let hash = (0..bytes.len())
            .find(|&i| bytes[i] == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()));
        let start = hash.map_or(line.len(), |i| line[..i].trim_end().len());
        line[start..].to_string()
    };
    (before.split('\n').zip(after.split('\n')).enumerate())
        .filter(|(_, (b, a))| comment(b) != comment(a))
        .map(|(i, (_, a))| (i + 1, comment(a)))
        .collect()
}

/// The §G.3 lane control (X1, X2, S; [`ctl_anyway`]).
pub struct CtlAnyway {
    /// `(rel, text)`: its own pipeline (an orphan root beside a test's
    /// `.gitlab-ci.yml`, sharing nothing with it) where `CTL_TAG` is read
    /// by two artifacts (case A). Add it to a run's files; a run naming
    /// paths must name it too.
    pub file: (&'static str, &'static str),
    /// `file`'s text after a default-mode run with [`ANYWAY_ALL`]: both
    /// uses pinned at their sites ([`digest_of`]) with `  # 1.0`.
    pub pinned: String,
}

/// The §G.3 lane control: without the `[pin.resolve-anyway]` table its
/// file stays unchanged, so a test asserting [`CtlAnyway::pinned`] turns
/// red when the table is dropped.
pub fn ctl_anyway() -> CtlAnyway {
    const TEXT: &str = "variables:\n  CTL_TAG: \"1.0\"\nctl-a:\n  image: reg.example.com/ctl-a:$CTL_TAG\nctl-b:\n  image: reg.example.com/ctl-b:$CTL_TAG\n";
    let mut pinned = TEXT.to_string();
    for job in ["ctl-a", "ctl-b"] {
        let at = format!("reg.example.com/{job}:$CTL_TAG\n");
        let digest = digest_of(&format!("reg.example.com/{job}:1.0"));
        let with = format!("reg.example.com/{job}:$CTL_TAG@{digest}  # 1.0\n");
        pinned = pinned.replace(&at, &with);
    }
    CtlAnyway {
        file: ("ctl.gitlab-ci.yml", TEXT),
        pinned,
    }
}

// ---------------------------------------------------------------------------
// V1e-1a A-lane scenarios (V1e1a.T27): a run with a GitLab stub that serves
// the Files API, its request log and every file it wrote.
// ---------------------------------------------------------------------------

/// The D502 marker: followed bodies of every A-lane fixture carry it in a
/// value no lookup of the scenario sends (§G.1b).
pub const MARKER: &str = "glpat-secret";

/// The registry hosts [`run_stub`] maps to its stub (`/h/{host}`), as in
/// `follow_base.rs`; any other host would reach the network.
pub const STUB_HOSTS: [&str; 6] = [
    "docker.io",
    "ghcr.io",
    "registry.example.com",
    "reg.example.com",
    "evil.example.com",
    "example.com",
];

/// The GitLab hosts [`run_stub`] maps to its `/gitlab` (`gitlab.com` is a
/// shared SaaS host that reads nothing remote by default (P §9.11); a
/// scenario that follows names `--gitlab-host gitlab.example.com`).
pub const STUB_GITLAB: [&str; 2] = ["gitlab.com", "gitlab.example.com"];

/// One run of [`run_stub`].
pub struct Run {
    pub out: Output,
    /// `METHOD path` of every stub request, sorted (the format of the
    /// `requests:` section of `follow_base__*.snap`).
    pub requests: Vec<String>,
    /// `path?query` of the requests that are Files API reads, sorted.
    pub files_api: Vec<String>,
    /// Every file below the project and HOME folders after the run (`.git`
    /// left out): relative path → text.
    pub files: BTreeMap<String, String>,
}

/// A followed file the stub serves: (project path, file, body).
pub type Served = (&'static str, &'static str, &'static str);

/// The stub: `/h/{host}/v2/{repo}/manifests/{tag}` answers a digest;
/// `/gitlab/projects/{project}/repository/files/{file}/raw` answers the
/// body of the matching [`Served`] entry (any ref); everything else is 404.
struct StubGitlab(&'static [Served]);

impl Respond for StubGitlab {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let digest = path.strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(served(host, repo, tag))
        });
        let file = path
            .strip_prefix("/gitlab/projects/")
            .and_then(|rest| rest.strip_suffix("/raw"))
            .and_then(|rest| rest.split_once("/repository/files/"))
            .and_then(|(project, file)| {
                let (project, file) = (project.replace("%2F", "/"), file.replace("%2F", "/"));
                self.0.iter().find(|s| s.0 == project && s.1 == file)
            });
        match (digest, file) {
            (Some(d), _) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            (_, Some(s)) => ResponseTemplate::new(200).set_body_string(s.2),
            _ => ResponseTemplate::new(404),
        }
    }
}

/// Writes `files` (rel, text) into a fresh loose folder, makes each of
/// `repos` a project (`.git`), and runs `argv` there with HOME and the XDG
/// dirs in a scratch folder against the stub: registries under
/// `/h/{host}` ([`STUB_HOSTS`]), [`STUB_GITLAB`] under `/gitlab` serving
/// `served`. `name` keeps parallel tests apart.
pub async fn run_stub(
    name: &str,
    files: &[(&str, &str)],
    repos: &[&str],
    served: &'static [Served],
    argv: &[&str],
) -> Run {
    run_stub_with(name, files, repos, served, argv, &StubOpts::default()).await
}

/// What [`run_stub_with`] adds to a [`run_stub`] run (V1e1a.T34–T36).
#[derive(Default)]
pub struct StubOpts<'a> {
    /// The global config file's text (`$XDG_CONFIG_HOME/pin-toolkit/config.toml`).
    pub global: Option<&'a str>,
    /// Env vars beside HOME and the XDG dirs.
    pub vars: &'a [(&'a str, &'a str)],
    /// More GitLab hosts, each under `/gl/{host}` of the stub (404 there),
    /// so a request to one is logged instead of reaching the network.
    pub gitlab: &'a [&'a str],
}

/// [`run_stub`] with `opts`.
pub async fn run_stub_with(
    name: &str,
    files: &[(&str, &str)],
    repos: &[&str],
    served: &'static [Served],
    argv: &[&str],
    opts: &StubOpts<'_>,
) -> Run {
    let root = Scratch(group(&format!("stub-{name}")));
    let home = Scratch(group(&format!("stub-home-{name}")));
    for (rel, text) in files {
        write(&root, rel, text);
    }
    for r in repos {
        std::fs::create_dir_all(root.join(r).join(".git")).unwrap();
    }
    if let Some(text) = opts.global {
        write(&home, "config/pin-toolkit/config.toml", text);
    }
    let h = home.to_str().unwrap();
    let (config, state) = (format!("{h}/config"), format!("{h}/state"));
    let mut vars = vec![
        ("HOME", h),
        ("XDG_CONFIG_HOME", config.as_str()),
        ("XDG_STATE_HOME", state.as_str()),
    ];
    vars.extend_from_slice(opts.vars);
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(StubGitlab(served))
        .mount(&server)
        .await;
    let uri = server.uri();
    let tune = {
        let uri = uri.clone();
        let extra: Vec<String> = opts.gitlab.iter().map(|h| h.to_string()).collect();
        move |env: &mut ResolverEnv| {
            for host in STUB_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
            env.base_urls.hub = Some(format!("{uri}/hub"));
            let gitlab = format!("{uri}/gitlab");
            for host in STUB_GITLAB {
                let base = gitlab.clone();
                env.base_urls.gitlab.insert(host.to_string(), base);
            }
            for host in extra {
                let base = format!("{uri}/gl/{host}");
                env.base_urls.gitlab.insert(host.to_string(), base);
            }
        }
    };
    let out = run_group(&root, argv, &vars, tune).await;
    let seen = server.received_requests().await.unwrap();
    let mut requests: Vec<String> = seen
        .iter()
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect();
    requests.sort();
    let mut files_api: Vec<String> = (seen.iter())
        .filter(|r| r.url.path().contains("/repository/files/"))
        .map(|r| format!("{}?{}", r.url.path(), r.url.query().unwrap_or_default()))
        .collect();
    files_api.sort();
    let mut written = BTreeMap::new();
    for dir in [&*root, &*home] {
        collect(dir, dir, &mut written);
    }
    Run {
        out,
        requests,
        files_api,
        files: written,
    }
}

fn collect(base: &Path, dir: &Path, into: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != ".git") {
                collect(base, &p, into);
            }
        } else {
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            into.insert(
                rel,
                String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into(),
            );
        }
    }
}

/// D502, §G.1b: stdout (JSON included), stderr and every file the run
/// wrote hold no [`MARKER`]. Every A-lane scenario test calls it on every
/// run.
pub fn assert_no_marker(run: &Run) {
    let texts = [("stdout", &run.out.stdout), ("stderr", &run.out.stderr)];
    for (what, text) in texts {
        assert!(!text.contains(MARKER), "{what} holds {MARKER}:\n{text}");
    }
    for (rel, text) in &run.files {
        assert!(!text.contains(MARKER), "{rel} holds {MARKER}:\n{text}");
    }
}

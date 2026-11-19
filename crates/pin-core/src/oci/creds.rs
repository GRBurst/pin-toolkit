//! Docker/OCI credential sources (design §6): the tiers of auth files,
//! key normalisation, the docker.io aliases and the repository-path
//! candidates. `Creds`, `HostCreds` and `entry_to_creds` stay in
//! `registry.rs` (small diff).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::net::Trace;
use std::time::Duration;

use crate::oci::registry::HostCreds;
use crate::run::{CredLocations, HelperEnv};

/// Credential tiers (design §6.1): T1 per-host env, T2 explicitly named
/// files, T3 default files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    T1,
    T2,
    T3,
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Tier::T1 => "T1",
            Tier::T2 => "T2",
            Tier::T3 => "T3",
        })
    }
}

/// Credentials found for (host, repository): `source` is the debug text
/// (`T2 $REGISTRY_AUTH_FILE /run/a.json auths["h/ns"]`), `id` the stable,
/// non-secret identity the token cache keys on (design §6.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub creds: HostCreds,
    pub source: String,
    pub id: String,
}

/// The (host, repository) memo of [`crate::oci::registry::Creds`]: the
/// cell is taken under the std mutex, the guard dropped, then the cell is
/// initialised (L9).
pub(crate) type LookupMemo =
    std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<Found>>>>>;

/// A normalised `auths` / `credHelpers` key (design §6.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// A registry host (with its port), docker.io aliases folded.
    Host(String),
    /// A repository path `host/a/b`, host canonical.
    Repo(String),
}

/// A registry host as keys and lookups compare it: ASCII-lowercased (D99,
/// [`crate::run::normalise_host`]), then the docker.io aliases fold to
/// `docker.io`.
pub(crate) fn canonical_host(h: &str) -> String {
    let h = crate::run::normalise_host(h);
    match h.as_str() {
        "index.docker.io" | "registry-1.docker.io" => "docker.io".to_string(),
        _ => h,
    }
}

/// One function for `auths` and `credHelpers` keys, after
/// containers/image `normalizeAuthFileKey` (design §6.1); the host part
/// goes through [`canonical_host`] (ASCII-lowercased, D99), a repository
/// path after it is kept as written.
pub(crate) fn normalise_key(raw: &str) -> Key {
    // 1. A scheme makes a host key: the part before the first `/`.
    if let Some(rest) = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
    {
        let host = rest.split('/').next().unwrap_or(rest);
        return Key::Host(canonical_host(host));
    }
    // 2. The legacy docker.io spelling without a scheme: `<alias>/v1`.
    let key = raw.trim_end_matches('/');
    if let Some(alias) = key.strip_suffix("/v1")
        && canonical_host(alias) == "docker.io"
    {
        return Key::Host("docker.io".to_string());
    }
    // 3. A `/` makes a repository-path key; 4. else a host key.
    match key.split_once('/') {
        Some((first, rest)) => Key::Repo(format!("{}/{rest}", canonical_host(first))),
        None => Key::Host(canonical_host(key)),
    }
}

/// Repository-path candidates for `host/repo`, longest path-segment
/// prefix first: `h`, `a/b/c` -> `h/a/b/c`, `h/a/b`, `h/a`.
pub(crate) fn repo_candidates(host: &str, repo: &str) -> Vec<String> {
    if repo.is_empty() {
        return Vec::new();
    }
    let segments: Vec<&str> = repo.split('/').collect();
    (1..=segments.len())
        .rev()
        .map(|n| format!("{host}/{}", segments[..n].join("/")))
        .collect()
}

/// The auth files to read, in tier order, as `(tier, label, path)`
/// (design §6.1). Pure: no file is touched. A relative or empty location
/// is never a candidate, nor is a `~` file of a relative `home` (it would
/// be inside the scanned repository); a set `DOCKER_CONFIG` hides
/// `~/.docker`, even a relative one.
pub(crate) fn auth_file_candidates(
    home: Option<&Path>,
    loc: &CredLocations,
) -> Vec<(Tier, String, PathBuf)> {
    let home = home.filter(|h| h.is_absolute());
    fn absolute(p: &Option<PathBuf>) -> Option<&Path> {
        p.as_deref().filter(|p| p.is_absolute())
    }
    fn entry(tier: Tier, path: PathBuf) -> (Tier, String, PathBuf) {
        (tier, path.display().to_string(), path)
    }
    let mut out = Vec::new();
    if let Some(f) = absolute(&loc.registry_auth_file) {
        let label = format!("$REGISTRY_AUTH_FILE {}", f.display());
        out.push((Tier::T2, label, f.to_path_buf()));
    }
    if let Some(d) = absolute(&loc.docker_config) {
        out.push(entry(Tier::T2, d.join("config.json")));
    }
    if let Some(d) = absolute(&loc.xdg_runtime_dir) {
        out.push(entry(Tier::T3, d.join("containers").join("auth.json")));
    }
    let config_home = absolute(&loc.xdg_config_home)
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".config")));
    if let Some(d) = config_home {
        out.push(entry(Tier::T3, d.join("containers").join("auth.json")));
    }
    let docker_config_set = loc
        .docker_config
        .as_deref()
        .is_some_and(|d| !d.as_os_str().is_empty());
    if !docker_config_set && let Some(h) = home {
        out.push(entry(Tier::T3, h.join(".docker").join("config.json")));
    }
    out
}

/// One `auths` entry: the raw key, its normalised form and its
/// credentials (`None` = unusable).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AuthEntry {
    pub(crate) raw: String,
    pub(crate) key: Key,
    pub(crate) creds: Option<HostCreds>,
}

/// Whether a raw key's host part (after an `http(s)://` scheme, before the
/// first `/`) has an ASCII uppercase letter: a case variant, ranked after
/// the exact spelling of the same key (D99, review L2).
fn case_variant(raw: &str) -> bool {
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(raw);
    let host = rest.split('/').next().unwrap_or(rest);
    host.bytes().any(|b| b.is_ascii_uppercase())
}

/// One parsed auth file (design §6.3): `auths` entries in raw-key order,
/// lowercase-host keys before case variants ([`case_variant`]),
/// `credHelpers` (host keys only, chosen in the same order) and
/// `credsStore`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AuthFile {
    pub(crate) tier: Tier,
    pub(crate) label: String,
    pub(crate) entries: Vec<AuthEntry>,
    pub(crate) cred_helpers: BTreeMap<String, String>,
    pub(crate) creds_store: Option<String>,
}

impl AuthFile {
    /// Parse an auth file's text. A text that does not parse gives the
    /// fixed reason `invalid JSON`, never serde's text (it may quote the
    /// file).
    pub(crate) fn parse(tier: Tier, label: String, text: &str) -> Result<Self, &'static str> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "invalid JSON")?;
        let root = value.as_object().ok_or("invalid JSON")?;
        let object = |name: &str| root.get(name).and_then(serde_json::Value::as_object);
        let mut entries: Vec<AuthEntry> = object("auths")
            .into_iter()
            .flatten()
            .map(|(raw, entry)| AuthEntry {
                raw: raw.clone(),
                key: normalise_key(raw),
                creds: crate::oci::registry::entry_to_creds(entry),
            })
            .collect();
        // Exact (lowercase-host) spellings first, then case variants, each
        // in raw-key order whatever serde_json's features (D99, review L2:
        // uppercase sorts first, yet `ghcr.io` beats `GHCR.io`).
        let rank = |raw: &str| (case_variant(raw), raw.to_string());
        entries.sort_by_cached_key(|e| rank(&e.raw));
        let mut helpers: Vec<_> = object("credHelpers").into_iter().flatten().collect();
        helpers.sort_by_cached_key(|(raw, _)| rank(raw));
        let mut cred_helpers = BTreeMap::new();
        for (raw, helper) in helpers {
            if let (Key::Host(host), Some(helper)) = (normalise_key(raw), helper.as_str()) {
                cred_helpers
                    .entry(host)
                    .or_insert_with(|| helper.to_string());
            }
        }
        let creds_store = root
            .get("credsStore")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(Self {
            tier,
            label,
            entries,
            cred_helpers,
            creds_store,
        })
    }

    /// No auths, credHelpers or credsStore: counts as absent.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.cred_helpers.is_empty() && self.creds_store.is_none()
    }

    /// The host `auths` step: today's exact spellings in order, then the
    /// other host keys of `host` in raw-key order. The first present
    /// entry decides; an unusable one yields no credentials (no
    /// fall-through).
    pub(crate) fn host_step(&self, host: &str) -> Option<(&AuthEntry, Option<&HostCreds>)> {
        let host = canonical_host(host);
        let exact = crate::oci::registry::config_keys_for_host(&host);
        let by_spelling = exact
            .iter()
            .find_map(|spelling| self.entries.iter().find(|e| &e.raw == spelling));
        let want = Key::Host(host);
        let entry = by_spelling.or_else(|| self.entries.iter().find(|e| e.key == want))?;
        Some((entry, entry.creds.as_ref()))
    }

    /// The repository-path `auths` step: the longest path-segment prefix
    /// first; an unusable entry is pushed to `skipped` (its raw key) and
    /// the next candidate is tried.
    pub(crate) fn repo_step(
        &self,
        host: &str,
        repo: &str,
        skipped: &mut Vec<String>,
    ) -> Option<(&AuthEntry, &HostCreds)> {
        for candidate in repo_candidates(&canonical_host(host), repo) {
            let want = Key::Repo(candidate);
            for entry in self.entries.iter().filter(|e| e.key == want) {
                match &entry.creds {
                    Some(creds) => return Some((entry, creds)),
                    None => skipped.push(entry.raw.clone()),
                }
            }
        }
        None
    }
}

/// Read and parse the candidate files of `home` and `loc` in tier order.
/// Returns the parsed files and the `none` line's list: `T1 env`, then
/// every candidate, a failed one with the fixed word `missing`,
/// `unreadable` or `invalid JSON` (never an io or serde text).
pub(crate) fn read_auth_files(
    home: Option<&Path>,
    loc: &CredLocations,
) -> (Vec<AuthFile>, Vec<String>) {
    let mut files = Vec::new();
    let mut searched = vec![format!("{} env", Tier::T1)];
    for (tier, label, path) in auth_file_candidates(home, loc) {
        let name = format!("{tier} {label}");
        let parsed = match std::fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("missing"),
            Err(_) => Err("unreadable"),
            Ok(bytes) => String::from_utf8(bytes)
                .map_err(|_| "invalid JSON")
                .and_then(|text| AuthFile::parse(tier, label, &text)),
        };
        match parsed {
            Ok(file) => {
                searched.push(name);
                files.push(file);
            }
            Err(reason) => searched.push(format!("{name} ({reason})")),
        }
    }
    (files, searched)
}

/// A raw key as printed in a debug line: control, bidi and invisible
/// format characters become `?` (as in the `www-authenticate` line).
fn printable(raw: &str) -> String {
    raw.chars()
        .map(|c| if crate::term::is_unsafe(c) { '?' } else { c })
        .collect()
}

impl AuthFile {
    fn found(&self, entry: &AuthEntry, creds: &HostCreds) -> Found {
        let source = format!(
            "{} {} auths[\"{}\"]",
            self.tier,
            self.label,
            printable(&entry.raw)
        );
        Found {
            creds: creds.clone(),
            id: source.clone(),
            source,
        }
    }

    /// `{tier} {label} {step} -> docker-credential-{name}`; the helper
    /// name is valid here (it ran).
    fn found_helper(&self, step: &str, name: &str, creds: HostCreds) -> Found {
        let source = format!(
            "{} {} {step} -> docker-credential-{name}",
            self.tier, self.label
        );
        Found {
            creds,
            id: source.clone(),
            source,
        }
    }

    fn unusable(&self, raw: &str, trace: &Trace) {
        trace.emit(|| {
            format!(
                "{} auths[\"{}\"]: unusable entry",
                self.label,
                printable(raw)
            )
        });
    }
}

/// The per-run memo of helper answers, keyed (helper name, server)
/// (design §6.5): the cell is taken under the std mutex, the guard
/// dropped, then the cell is initialised, so one helper runs once per
/// server, also for concurrent lookups and other repositories.
pub(crate) type HelperMemo =
    std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<HostCreds>>>>>;

/// What helper runs need (design §6.5): the absolute PATH dirs, the
/// allow-listed environment, the cwd, the timeout and the memo. Clones
/// share the memo.
#[derive(Debug, Clone)]
pub(crate) struct Helpers {
    dirs: Arc<Vec<PathBuf>>,
    env: HelperEnv,
    cwd: PathBuf,
    pub(crate) timeout: Duration,
    memo: Arc<HelperMemo>,
}

/// No PATH dirs (so no helper is ever found), cwd `/`, 30 s.
impl Default for Helpers {
    fn default() -> Self {
        Self {
            dirs: Arc::default(),
            env: HelperEnv::default(),
            cwd: PathBuf::from("/"),
            timeout: Duration::from_secs(30),
            memo: Arc::default(),
        }
    }
}

impl Helpers {
    /// From `loc` (PATH dirs, helper environment) and `home` (the cwd).
    pub(crate) fn new(home: Option<&Path>, loc: &CredLocations) -> Self {
        Self {
            dirs: Arc::new(loc.path.clone()),
            env: loc.helper_env.clone(),
            cwd: crate::run::helper_cwd(home, Path::is_dir),
            ..Self::default()
        }
    }

    /// `docker-credential-{name} get` for `host`, run at most once per
    /// (name, server) per run. Every failure is one debug line with a
    /// fixed reason and yields `None` (the lookup falls through).
    async fn get(&self, name: &str, host: &str, trace: &Trace) -> Option<HostCreds> {
        let server = server_for_host(host);
        let cell = {
            let mut memo = self
                .memo
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(memo.entry((name.to_string(), server.clone())).or_default())
        };
        cell.get_or_init(|| async {
            let fail = |reason: &str| {
                trace.emit(|| {
                    format!(
                        "helper docker-credential-{} for {server}: {reason}",
                        printable(name)
                    )
                });
                None
            };
            if !valid_helper_name(name) {
                return fail("invalid helper name");
            }
            let Some(program) = helper_program(name, &self.dirs, is_exec_file) else {
                return fail("not found on PATH (absolute directories only)");
            };
            let env = self.env.clone();
            match run_helper(program, server.clone(), env, self.cwd.clone(), self.timeout).await {
                Ok(creds) => Some(creds),
                Err(reason) => fail(&reason),
            }
        })
        .await
        .clone()
    }
}

/// The search of design §6.1 for canonical `host` and `repo`: T1, then
/// the files in tier order, the first file that yields wins; within a
/// file `credHelpers[host]`, the repository-path step, `credsStore`,
/// then the host step. A helper runs only here, i.e. after a challenge.
pub(crate) async fn find(
    t1: &HashMap<String, HostCreds>,
    files: &[AuthFile],
    helpers: &Helpers,
    host: &str,
    repo: &str,
    trace: &Trace,
) -> Option<Found> {
    if let Some(creds) = t1.get(host) {
        let source = format!("{} env", Tier::T1);
        return Some(Found {
            creds: creds.clone(),
            id: source.clone(),
            source,
        });
    }
    for file in files {
        if let Some(name) = file.cred_helpers.get(host)
            && let Some(creds) = helpers.get(name, host, trace).await
        {
            let step = format!("credHelpers[\"{}\"]", printable(host));
            return Some(file.found_helper(&step, name, creds));
        }
        let mut skipped = Vec::new();
        let hit = file.repo_step(host, repo, &mut skipped);
        for raw in &skipped {
            file.unusable(raw, trace);
        }
        if let Some((entry, creds)) = hit {
            return Some(file.found(entry, creds));
        }
        if let Some(name) = &file.creds_store
            && let Some(creds) = helpers.get(name, host, trace).await
        {
            return Some(file.found_helper("credsStore", name, creds));
        }
        match file.host_step(host) {
            Some((entry, Some(creds))) => return Some(file.found(entry, creds)),
            Some((entry, None)) => file.unusable(&entry.raw, trace),
            None => {}
        }
    }
    None
}

/// A `credHelpers` / `credsStore` value names a program
/// `docker-credential-{name}`: `[A-Za-z0-9_.-]+` only (design §6.5).
pub(crate) fn valid_helper_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// The first `{dir}/docker-credential-{name}` for which `exists` holds,
/// probing the **absolute** `dirs` only: an empty entry (= the cwd) or a
/// relative one is never probed (M4). The program is then run by this
/// absolute path, never looked up by the OS.
pub(crate) fn helper_program(
    name: &str,
    dirs: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let file = format!("docker-credential-{name}");
    dirs.iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|p| exists(p))
}

/// The production probe of [`helper_program`]: a regular file with an
/// exec bit, by `fs::metadata` (symlinks followed, so Nix profile links
/// work, N3).
pub(crate) fn is_exec_file(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && exec_bit(&m))
}

#[cfg(unix)]
fn exec_bit(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn exec_bit(_: &std::fs::Metadata) -> bool {
    true
}

/// What a helper gets on stdin for `host`: `https://index.docker.io/v1/`
/// for docker.io (and its aliases), else `host[:port]`.
pub(crate) fn server_for_host(host: &str) -> String {
    let host = canonical_host(host);
    match host.as_str() {
        "docker.io" => "https://index.docker.io/v1/".to_string(),
        _ => host,
    }
}

/// Run `program get` with `server` on stdin (design §6.5): the result,
/// or a fixed failure reason (never helper output). The runtime thread is
/// never blocked: the child runs on a `std::thread`.
pub(crate) async fn run_helper(
    program: PathBuf,
    server: String,
    env: HelperEnv,
    cwd: PathBuf,
    timeout: Duration,
) -> Result<HostCreds, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // A thread that cannot start drops `tx`: "helper failed".
    let _ = std::thread::Builder::new()
        .name("credential-helper".to_string())
        .spawn(move || {
            let _ = tx.send(run_helper_blocking(&program, &server, &env, &cwd, timeout));
        });
    // Backstop: the runner itself ends at `timeout`.
    match tokio::time::timeout(timeout + Duration::from_secs(1), rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_dropped)) => Err("helper failed".to_string()),
        Err(_elapsed) => Err(timed_out(timeout)),
    }
}

/// The most helper stdout that is read (design §6.5).
const HELPER_STDOUT_CAP: usize = 64 * 1024;

/// The longest server a helper gets on stdin (review L1): the write is
/// outside the deadline, so it must fit any pipe buffer. A registry host
/// with its port is far shorter.
const HELPER_SERVER_CAP: usize = 1024;

fn timed_out(timeout: Duration) -> String {
    format!("timed out after {}s", timeout.as_secs_f64())
}

/// Kill and reap the direct child (its own children are not killed,
/// D72); returns `reason`.
fn stop(child: &mut std::process::Child, reason: impl Into<String>) -> String {
    let _ = child.kill();
    let _ = child.wait();
    reason.into()
}

/// Spawn `program get` by its absolute path, no shell: `env_clear()`
/// plus `env`, `cwd`, stdin and stdout piped, stderr discarded. A fresh
/// script may still be open for writing (ETXTBSY): 3 retries, 10 ms
/// apart.
fn spawn_helper(
    program: &Path,
    env: &HelperEnv,
    cwd: &Path,
) -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    let mut retries = 0;
    loop {
        let spawned = Command::new(program)
            .arg("get")
            .env_clear()
            .envs(env.iter())
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && retries < 3 => {
                retries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("spawn failed: {:?}", e.kind())),
            Ok(child) => return Ok(child),
        }
    }
}

/// The reader thread's result: stdout up to the cap, or over it.
struct OverCap;

/// One bounded helper run on the calling thread (design §6.5, H4). The
/// reader thread sends stdout over a channel; the runner waits with
/// `recv_timeout` and never joins the reader, because a forked grandchild
/// may hold stdout open after the helper is killed (the reader then ends
/// when the last holder exits). Every failure is a fixed reason.
fn run_helper_blocking(
    program: &Path,
    server: &str,
    env: &HelperEnv,
    cwd: &Path,
    timeout: Duration,
) -> Result<HostCreds, String> {
    use std::io::{Read, Write};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Instant;
    if server.len() > HELPER_SERVER_CAP {
        return Err("server over 1 KiB".to_string());
    }
    let deadline = Instant::now() + timeout;
    let mut child = spawn_helper(program, env, cwd)?;
    if let Some(mut stdin) = child.stdin.take() {
        // The server, no newline; dropping stdin closes it. A helper that
        // exits without reading gives EPIPE: ignored.
        let _ = stdin.write_all(server.as_bytes());
    }
    let Some(stdout) = child.stdout.take() else {
        return Err(stop(&mut child, "helper failed"));
    };
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, OverCap>>();
    // Detached: never joined. A read error (or a thread that cannot
    // start) drops `tx`: "helper failed".
    let _ = std::thread::Builder::new()
        .name("credential-helper-stdout".to_string())
        .spawn(move || {
            let mut out = Vec::new();
            if stdout
                .take(HELPER_STDOUT_CAP as u64 + 1)
                .read_to_end(&mut out)
                .is_ok()
            {
                let _ = tx.send(if out.len() > HELPER_STDOUT_CAP {
                    Err(OverCap)
                } else {
                    Ok(out)
                });
            }
        });
    let out = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(out)) => out,
        Ok(Err(OverCap)) => return Err(stop(&mut child, "output over 64 KiB")),
        Err(RecvTimeoutError::Timeout) => return Err(stop(&mut child, timed_out(timeout))),
        Err(RecvTimeoutError::Disconnected) => return Err(stop(&mut child, "helper failed")),
    };
    // stdout is at EOF; the helper may still be running.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(stop(&mut child, timed_out(timeout)));
                }
                std::thread::sleep((deadline - now).min(Duration::from_millis(10)));
            }
            Err(_) => return Err(stop(&mut child, "helper failed")),
        }
    };
    match status.code() {
        Some(0) => helper_answer(&out),
        Some(1) if out.trim_ascii() == b"credentials not found in native keychain" => {
            Err("not found".to_string())
        }
        Some(code) => Err(format!("exit status {code}")),
        None => Err("exit status signal".to_string()),
    }
}

/// A helper's stdout (exit 0) -> credentials: a JSON object with string
/// `Username` and `Secret` (`ServerURL` ignored); `Username` `<token>` is
/// a refresh token, any other is Basic. Anything else is one fixed reason,
/// never serde's text (it may quote the output, L8).
fn helper_answer(out: &[u8]) -> Result<HostCreds, String> {
    let bad = || "output is not credentials JSON".to_string();
    let value: serde_json::Value = serde_json::from_slice(out).map_err(|_| bad())?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str);
    match (field("Username"), field("Secret")) {
        (Some(_), Some("")) => Err("empty Secret".to_string()),
        (Some("<token>"), Some(secret)) => Ok(HostCreds::Refresh {
            token: secret.to_string(),
        }),
        (Some(user), Some(secret)) => Ok(HostCreds::Basic {
            user: user.to_string(),
            password: secret.to_string(),
        }),
        _ => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oci::registry::Creds;

    fn host(h: &str) -> Key {
        Key::Host(h.to_string())
    }

    fn repo(r: &str) -> Key {
        Key::Repo(r.to_string())
    }

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    fn files(home: Option<&str>, loc: &CredLocations) -> Vec<(Tier, String, PathBuf)> {
        auth_file_candidates(home.map(Path::new), loc)
    }

    fn file(tier: Tier, label: &str, path: &str) -> (Tier, String, PathBuf) {
        (tier, label.to_string(), p(path))
    }

    #[test]
    fn t2_order_registry_auth_file_then_docker_config() {
        let loc = CredLocations {
            registry_auth_file: Some(p("/run/a.json")),
            docker_config: Some(p("/etc/dc")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(Tier::T2, "$REGISTRY_AUTH_FILE /run/a.json", "/run/a.json"),
                file(Tier::T2, "/etc/dc/config.json", "/etc/dc/config.json"),
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
            ]
        );
    }

    #[test]
    fn t3_order_xdg_runtime_then_config_then_docker() {
        let loc = CredLocations {
            xdg_runtime_dir: Some(p("/run/user/1")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(
                    Tier::T3,
                    "/run/user/1/containers/auth.json",
                    "/run/user/1/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
    }

    #[test]
    fn xdg_config_home_replaces_dot_config() {
        let loc = CredLocations {
            xdg_config_home: Some(p("/cfg")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [
                file(
                    Tier::T3,
                    "/cfg/containers/auth.json",
                    "/cfg/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
    }

    #[test]
    fn docker_config_hides_home_docker() {
        let dot_config = file(
            Tier::T3,
            "/home/u/.config/containers/auth.json",
            "/home/u/.config/containers/auth.json",
        );
        let absolute = CredLocations {
            docker_config: Some(p("/etc/dc")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &absolute),
            [
                file(Tier::T2, "/etc/dc/config.json", "/etc/dc/config.json"),
                dot_config.clone(),
            ]
        );
        let relative = CredLocations {
            docker_config: Some(p("dc")),
            ..CredLocations::default()
        };
        assert_eq!(files(Some("/home/u"), &relative), [dot_config]);
    }

    #[test]
    fn relative_locations_ignored() {
        let loc = CredLocations {
            registry_auth_file: Some(p("a.json")),
            docker_config: Some(p("dc")),
            xdg_runtime_dir: Some(p("run")),
            xdg_config_home: Some(p("cfg")),
            path: Vec::new(),
            helper_env: crate::run::HelperEnv::default(),
        };
        assert_eq!(
            files(Some("/home/u"), &loc),
            [file(
                Tier::T3,
                "/home/u/.config/containers/auth.json",
                "/home/u/.config/containers/auth.json"
            )]
        );
        let empty = CredLocations {
            registry_auth_file: Some(p("")),
            docker_config: Some(p("")),
            xdg_runtime_dir: Some(p("")),
            xdg_config_home: Some(p("")),
            ..CredLocations::default()
        };
        assert_eq!(
            files(Some("/home/u"), &empty),
            [
                file(
                    Tier::T3,
                    "/home/u/.config/containers/auth.json",
                    "/home/u/.config/containers/auth.json"
                ),
                file(
                    Tier::T3,
                    "/home/u/.docker/config.json",
                    "/home/u/.docker/config.json"
                ),
            ]
        );
        // Without HOME there are no `~` files.
        assert_eq!(files(None, &loc), []);
        assert_eq!(files(None, &CredLocations::default()), []);
        // A relative HOME is ignored like any other relative location:
        // no cwd-relative file of the scanned repository is a candidate
        // (review M4ab L1).
        for home in ["rel", "./h", "../h"] {
            assert_eq!(files(Some(home), &CredLocations::default()), [], "{home}");
            assert_eq!(files(Some(home), &loc), [], "{home}");
        }
        // Each relative location alone, with an absolute HOME.
        let config = file(
            Tier::T3,
            "/home/u/.config/containers/auth.json",
            "/home/u/.config/containers/auth.json",
        );
        let docker = file(
            Tier::T3,
            "/home/u/.docker/config.json",
            "/home/u/.docker/config.json",
        );
        let rows = [
            ("REGISTRY_AUTH_FILE", vec![config.clone(), docker.clone()]),
            // A set DOCKER_CONFIG hides `~/.docker`, even a relative one.
            ("DOCKER_CONFIG", vec![config.clone()]),
            ("XDG_RUNTIME_DIR", vec![config.clone(), docker.clone()]),
            ("XDG_CONFIG_HOME", vec![config.clone(), docker.clone()]),
        ];
        for (var, want) in rows {
            let mut one = CredLocations::default();
            let slot = match var {
                "REGISTRY_AUTH_FILE" => &mut one.registry_auth_file,
                "DOCKER_CONFIG" => &mut one.docker_config,
                "XDG_RUNTIME_DIR" => &mut one.xdg_runtime_dir,
                _ => &mut one.xdg_config_home,
            };
            *slot = Some(p("rel"));
            assert_eq!(files(Some("/home/u"), &one), want, "{var}");
        }
    }

    fn auth_file(text: &str) -> AuthFile {
        AuthFile::parse(Tier::T3, "/f.json".to_string(), text).expect("parses")
    }

    fn basic(user: &str, password: &str) -> HostCreds {
        HostCreds::Basic {
            user: user.to_string(),
            password: password.to_string(),
        }
    }

    fn up(user: &str) -> serde_json::Value {
        serde_json::json!({"username": user, "password": "p"})
    }

    fn host_user(file: &AuthFile, host: &str) -> Option<String> {
        match file.host_step(host)?.1? {
            HostCreds::Basic { user, .. } => Some(user.clone()),
            other => panic!("not Basic: {other:?}"),
        }
    }

    #[test]
    fn host_spelling_order_kept() {
        let hub = auth_file(
            &serde_json::json!({"auths": {
                "docker.io": up("last"),
                "https://index.docker.io/v1/": up("first"),
            }})
            .to_string(),
        );
        assert_eq!(host_user(&hub, "docker.io").as_deref(), Some("first"));
        // The raw text lists the higher raw key first: the order is the
        // raw-key order, not the text order.
        let h = auth_file(
            r#"{"auths": {"https://h/some/path": {"username": "path", "password": "p"},
                          "http://h": {"username": "scheme", "password": "p"}}}"#,
        );
        assert_eq!(host_user(&h, "h").as_deref(), Some("scheme"));
        assert_eq!(
            h.host_step("h").map(|(e, _)| e.raw.as_str()),
            Some("http://h")
        );
    }

    #[test]
    fn host_step_first_present_decides() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "h": {"auth": "%%%"},
                "https://h": up("usable"),
                "http://h": up("other"),
            }})
            .to_string(),
        );
        let (entry, creds) = file.host_step("h").expect("present");
        assert_eq!(entry.raw, "h");
        assert_eq!(creds, None);
    }

    #[test]
    fn explicit_index_docker_io_uses_docker_io_entry() {
        let file = auth_file(
            &serde_json::json!({"auths": {"https://index.docker.io/v1/": up("hub")}}).to_string(),
        );
        assert_eq!(host_user(&file, "index.docker.io").as_deref(), Some("hub"));
        assert_eq!(
            host_user(&file, "registry-1.docker.io").as_deref(),
            Some("hub")
        );
    }

    fn repo_user(file: &AuthFile, host: &str, repo: &str) -> (Option<String>, Vec<String>) {
        let mut skipped = Vec::new();
        let user = file
            .repo_step(host, repo, &mut skipped)
            .map(|(_, c)| match c {
                HostCreds::Basic { user, .. } => user.clone(),
                other => panic!("not Basic: {other:?}"),
            });
        (user, skipped)
    }

    #[test]
    fn repo_path_longest_prefix_wins() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "H": up("host"),
                "H/a": up("a"),
                "H/a/b": up("ab"),
            }})
            .to_string(),
        );
        assert_eq!(repo_user(&file, "H", "a/b/app").0.as_deref(), Some("ab"));
        assert_eq!(repo_user(&file, "H", "a/x").0.as_deref(), Some("a"));
        // The host key is not a repo-path key: the host step owns it.
        assert_eq!(repo_user(&file, "H", "z/app").0, None);
    }

    #[test]
    fn repo_path_segment_boundary() {
        let file = auth_file(&serde_json::json!({"auths": {"h/team": up("team")}}).to_string());
        assert_eq!(repo_user(&file, "h", "teamx/app").0, None);
        assert_eq!(repo_user(&file, "h", "team/app").0.as_deref(), Some("team"));
    }

    #[test]
    fn unusable_repo_entry_falls_through() {
        let file = auth_file(
            &serde_json::json!({"auths": {
                "H/a/b": {"auth": "%%%"},
                "H/a": up("a"),
            }})
            .to_string(),
        );
        let (user, skipped) = repo_user(&file, "H", "a/b/app");
        assert_eq!(user.as_deref(), Some("a"));
        assert_eq!(skipped, ["H/a/b"]);
        assert_eq!(
            file.repo_step("H", "a/b/app", &mut Vec::new())
                .map(|(_, c)| c),
            Some(&basic("a", "p"))
        );
    }

    #[test]
    fn cred_helpers_host_keys_only() {
        let file = auth_file(r#"{"credHelpers":{"h":"x","h/ns":"y"}}"#);
        assert_eq!(
            file.cred_helpers,
            BTreeMap::from([("h".to_string(), "x".to_string())])
        );
    }

    #[test]
    fn invalid_json_reason_is_fixed() {
        assert_eq!(
            AuthFile::parse(Tier::T2, "/f".to_string(), "{not json SECRET-VALUE"),
            Err("invalid JSON")
        );
    }

    /// A fresh per-test home dir under `std::env::temp_dir()`.
    fn fresh_home(tag: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("pin-ci-creds-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn user_file(key: &str, user: &str) -> String {
        serde_json::json!({"auths": {key: up(user)}}).to_string()
    }

    fn collecting() -> (Trace, Arc<std::sync::Mutex<Vec<String>>>) {
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        (trace, lines)
    }

    fn hub_env(var: &str) -> Option<String> {
        match var {
            "DOCKERHUB_USER" => Some("eu".to_string()),
            "DOCKERHUB_TOKEN" => Some("ep".to_string()),
            _ => None,
        }
    }

    async fn source(creds: &Creds, host: &str, repo: &str) -> Option<String> {
        creds
            .lookup(host, repo, &Trace::default())
            .await
            .map(|f| f.source)
    }

    #[tokio::test]
    async fn t1_env_beats_files() {
        let home = fresh_home("t1-beats-files");
        write(
            &home.join(".docker/config.json"),
            &user_file("docker.io", "file"),
        );
        let creds = Creds::load(Some(&home), &CredLocations::default(), hub_env);
        let found = creds
            .lookup("docker.io", "library/alpine", &Trace::default())
            .await;
        let found = found.expect("found");
        assert_eq!(found.source, "T1 env");
        assert_eq!(found.creds, basic("eu", "ep"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[tokio::test]
    async fn t1_env_applies_to_docker_aliases() {
        let creds = Creds::load(None, &CredLocations::default(), hub_env);
        for host in ["index.docker.io", "registry-1.docker.io"] {
            let found = creds.lookup(host, "library/x", &Trace::default()).await;
            assert_eq!(found.map(|f| f.creds), Some(basic("eu", "ep")), "{host}");
        }
    }

    #[tokio::test]
    async fn registry_auth_file_beats_docker_config() {
        let home = fresh_home("raf-beats-dc");
        let raf = home.join("run/a.json");
        write(&raf, &user_file("h", "raf"));
        write(&home.join("dc/config.json"), &user_file("h", "dc"));
        let loc = CredLocations {
            registry_auth_file: Some(raf.clone()),
            docker_config: Some(home.join("dc")),
            ..CredLocations::default()
        };
        let creds = Creds::load(Some(&home), &loc, |_| None);
        assert_eq!(
            source(&creds, "h", "r").await,
            Some(format!(
                r#"T2 $REGISTRY_AUTH_FILE {} auths["h"]"#,
                raf.display()
            ))
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[tokio::test]
    async fn first_file_wins_no_merge() {
        let home = fresh_home("first-file-wins");
        let dc = home.join("dc/config.json");
        write(&dc, &user_file("h", "host"));
        // A later file has the more specific key: no cross-file merge.
        write(
            &home.join(".config/containers/auth.json"),
            &user_file("h/r", "repo"),
        );
        let loc = CredLocations {
            docker_config: Some(home.join("dc")),
            ..CredLocations::default()
        };
        let creds = Creds::load(Some(&home), &loc, |_| None);
        assert_eq!(
            source(&creds, "h", "r").await,
            Some(format!(r#"T2 {} auths["h"]"#, dc.display()))
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[tokio::test]
    async fn missing_and_invalid_files_listed_in_none() {
        let home = fresh_home("missing-invalid");
        let p = home.join("missing.json");
        let q = home.join(".config/containers/auth.json");
        write(&q, "{not json SECRET-VALUE");
        let loc = CredLocations {
            registry_auth_file: Some(p.clone()),
            // A relative DOCKER_CONFIG hides `~/.docker` and is ignored.
            docker_config: Some(PathBuf::from("rel")),
            ..CredLocations::default()
        };
        let creds = Creds::load(Some(&home), &loc, |_| None);
        let (trace, lines) = collecting();
        assert_eq!(creds.lookup("h", "r", &trace).await, None);
        assert_eq!(
            *lines.lock().unwrap(),
            [format!(
                "creds h/r: none (searched: T1 env; T2 $REGISTRY_AUTH_FILE {} (missing); T3 {} (invalid JSON))",
                p.display(),
                q.display()
            )]
        );
        std::fs::remove_dir_all(&home).ok();
    }

    /// Review M4ab N5b: the derived `Creds` Debug prints the parsed files
    /// and the memo; after lookups over a file whose `password`, `auth` and
    /// `identitytoken` hold secrets, none of them (nor the base64) shows.
    #[tokio::test]
    async fn creds_debug_after_lookup_has_no_secret() {
        let home = fresh_home("debug-no-secret");
        write(
            &home.join(".docker/config.json"),
            r#"{"auths":{
                "h/a":{"username":"u","password":"SECRET-VALUE-P"},
                "h/b":{"auth":"dTpTRUNSRVQtVkFMVUUtQQ=="},
                "h/c":{"identitytoken":"SECRET-VALUE-I"}}}"#,
        );
        let creds = Creds::load(Some(&home), &CredLocations::default(), |_| None);
        for repo in ["a", "b", "c"] {
            assert!(creds.lookup("h", repo, &Trace::default()).await.is_some());
        }
        let printed = format!("{creds:?}");
        assert!(printed.contains("h/a"), "{printed}");
        assert!(!printed.contains("SECRET-VALUE"), "{printed}");
        assert!(!printed.contains("dTpTRUNSRVQtVkFMVUUtQQ"), "{printed}");
        std::fs::remove_dir_all(&home).ok();
    }

    #[tokio::test]
    async fn lookup_memoised_line_once() {
        let home = fresh_home("memo-once");
        write(&home.join(".docker/config.json"), &user_file("h", "u"));
        let creds = Creds::load(Some(&home), &CredLocations::default(), |_| None);
        let (trace, lines) = collecting();
        for _ in 0..4 {
            let found = creds.lookup("h", "r", &trace).await;
            assert_eq!(found.map(|f| f.creds), Some(basic("u", "p")));
        }
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("creds h/r: T3 "), "{lines:?}");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn debug_key_printable() {
        assert_eq!(printable("h/a\u{1b}[31m\u{202E}b"), "h/a?[31m?b");
    }

    #[test]
    fn normalise_key_table() {
        let table = [
            ("https://index.docker.io/v1/", host("docker.io")),
            ("index.docker.io/v1/", host("docker.io")),
            ("docker.io/v1", host("docker.io")),
            ("registry-1.docker.io", host("docker.io")),
            ("docker.io", host("docker.io")),
            ("https://h/some/path", host("h")),
            ("http://h", host("h")),
            ("h", host("h")),
            ("h:5000", host("h:5000")),
            ("h/ns/repo/", repo("h/ns/repo")),
            ("index.docker.io/library/x", repo("docker.io/library/x")),
            ("localhost:5000/ns", repo("localhost:5000/ns")),
        ];
        for (raw, want) in table {
            assert_eq!(normalise_key(raw), want, "{raw}");
        }
    }

    /// D99: the host part of an `auths`/`credHelpers` key is
    /// ASCII-lowercased (the repository path after it is kept); no Unicode
    /// folding.
    #[test]
    fn normalise_key_lowercases_the_host() {
        let table = [
            (
                "https://Registry.Example.COM/v2/",
                host("registry.example.com"),
            ),
            ("http://H:5000", host("h:5000")),
            ("https://Index.Docker.IO/v1/", host("docker.io")),
            ("Index.Docker.IO/v1/", host("docker.io")),
            ("Registry-1.Docker.IO", host("docker.io")),
            ("GHCR.io", host("ghcr.io")),
            ("H.Example/Team/App/", repo("h.example/Team/App")),
            ("\u{212A}.example", host("\u{212A}.example")),
        ];
        for (raw, want) in table {
            assert_eq!(normalise_key(raw), want, "{raw}");
        }
    }

    /// D99: a key in another case is the image's host (host step, repository
    /// step, credHelpers); another name is not.
    #[test]
    fn lookup_ignores_the_case_of_key_hosts() {
        let file = auth_file(
            &serde_json::json!({
                "auths": {
                    "https://Registry.Example.COM": up("mixed"),
                    "Team.Example/Ns": up("ns"),
                },
                "credHelpers": {"GHCR.io": "gh", "ghcr.io.evil": "evil"},
            })
            .to_string(),
        );
        assert_eq!(
            host_user(&file, "registry.example.com").as_deref(),
            Some("mixed")
        );
        assert_eq!(host_user(&file, "registry.example.co"), None);
        assert_eq!(
            repo_user(&file, "team.example", "Ns/app").0.as_deref(),
            Some("ns")
        );
        assert_eq!(repo_user(&file, "team.example", "ns/app").0, None);
        assert_eq!(
            file.cred_helpers.get("ghcr.io").map(String::as_str),
            Some("gh")
        );
        assert_eq!(file.cred_helpers.len(), 2);
    }

    /// D99 (review L2): within one file the exact (lowercase-host) spelling
    /// beats a case variant of the same key, at every step, whatever the
    /// raw-key order (uppercase sorts first).
    #[test]
    fn exact_spelling_beats_a_case_variant() {
        let file = auth_file(
            &serde_json::json!({
                "auths": {
                    "GHCR.io": up("variant"),
                    "ghcr.io": up("exact"),
                    "Team.Example/ns": up("ns-variant"),
                    "team.example/ns": up("ns-exact"),
                },
                "credHelpers": {"GHCR.io": "other", "ghcr.io": "gh"},
            })
            .to_string(),
        );
        assert_eq!(host_user(&file, "ghcr.io").as_deref(), Some("exact"));
        assert_eq!(
            repo_user(&file, "team.example", "ns/app").0.as_deref(),
            Some("ns-exact")
        );
        assert_eq!(
            file.cred_helpers.get("ghcr.io").map(String::as_str),
            Some("gh")
        );
    }

    #[test]
    fn canonical_host_table() {
        for h in ["index.docker.io", "registry-1.docker.io", "docker.io"] {
            assert_eq!(canonical_host(h), "docker.io", "{h}");
        }
        for h in ["ghcr.io", "h:5000"] {
            assert_eq!(canonical_host(h), h);
        }
    }

    #[test]
    fn repo_candidates_longest_first() {
        assert_eq!(
            repo_candidates("h", "a/b/c"),
            ["h/a/b/c", "h/a/b", "h/a"].map(String::from)
        );
        let teamx = repo_candidates("h", "teamx/app");
        assert_eq!(teamx, ["h/teamx/app", "h/teamx"].map(String::from));
        assert!(!teamx.contains(&"h/team".to_string()), "segment boundary");
    }

    #[test]
    fn helper_name_valid() {
        for ok in ["desktop", "ecr-login", "a_b.c"] {
            assert!(valid_helper_name(ok), "{ok}");
        }
        for bad in ["", "../x", "a/b", "a b", "$(x)"] {
            assert!(!valid_helper_name(bad), "{bad:?}");
        }
    }

    /// M4: empty (= cwd) and relative PATH entries are never probed, even
    /// when a file would be found there.
    #[test]
    fn helper_program_probes_absolute_dirs_only() {
        let probed = std::sync::Mutex::new(Vec::new());
        let dirs = ["", "rel", "/abs/empty", "/abs/has"].map(PathBuf::from);
        let found = helper_program("x", &dirs, |p: &Path| {
            probed.lock().unwrap().push(p.to_path_buf());
            p == Path::new("rel/docker-credential-x")
                || p == Path::new("/abs/has/docker-credential-x")
        });
        assert_eq!(found, Some(p("/abs/has/docker-credential-x")));
        let probed = probed.into_inner().unwrap();
        assert!(!probed.is_empty());
        assert!(probed.iter().all(|p| p.is_absolute()), "{probed:?}");
    }

    /// A fresh, canonical dir under the target dir (next to the test
    /// binary's `deps/`), never under `crates/`.
    fn scratch(tag: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(format!("pin-core-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// N3: a regular file with an exec bit, symlinks followed.
    #[cfg(unix)]
    #[test]
    fn is_exec_file_follows_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("is-exec");
        let exec = dir.join("exec");
        let plain = dir.join("plain");
        for (f, mode) in [(&exec, 0o755), (&plain, 0o644)] {
            std::fs::write(f, "").unwrap();
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        std::os::unix::fs::symlink(&exec, dir.join("link")).unwrap();
        assert!(is_exec_file(&exec));
        assert!(is_exec_file(&dir.join("link")));
        assert!(!is_exec_file(&plain));
        assert!(!is_exec_file(&dir));
        assert!(!is_exec_file(&dir.join("missing")));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The helper runner over `#!/bin/sh` scripts (design §6.5). The
    /// child's PATH is the test process's absolute PATH entries, so `cat`
    /// and `readlink` resolve in the Nix sandbox too.
    #[cfg(unix)]
    mod runner {
        use super::*;

        const T: Duration = Duration::from_secs(10);

        /// The test process's absolute PATH entries.
        pub(super) fn tool_path() -> String {
            let path = std::env::var("PATH").unwrap_or_default();
            let dirs = std::env::split_paths(&path).filter(|d| d.is_absolute());
            std::env::join_paths(dirs).unwrap().into_string().unwrap()
        }

        /// An executable `#!/bin/sh` script `dir/name`.
        pub(crate) fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        /// A HelperEnv from `vars`, plus `PATH` = the tool dirs unless
        /// `vars` names one.
        fn env(vars: &[(&str, &str)]) -> HelperEnv {
            let mut map: BTreeMap<String, String> = vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            map.entry("PATH".to_string()).or_insert_with(tool_path);
            HelperEnv::from_vars(&map)
        }

        /// The script's answer `{"Username": <shell word>, "Secret": "s"}`.
        fn answer_user(word: &str) -> String {
            format!(r#"printf '{{"Username":"%s","Secret":"s"}}' {word}"#)
        }

        fn user(r: Result<HostCreds, String>) -> String {
            match r {
                Ok(HostCreds::Basic { user, .. }) => user,
                other => panic!("{other:?}"),
            }
        }

        #[tokio::test]
        async fn run_helper_basic() {
            let dir = scratch("run-helper-basic");
            let body = r#"s=$(cat); printf '{"ServerURL":"x","Username":"%s","Secret":"pw"}' "$s""#;
            let prog = script(&dir, "docker-credential-x", body);
            let r = run_helper(prog, "h:5000".into(), env(&[]), dir.clone(), T).await;
            assert_eq!(
                r,
                Ok(HostCreds::Basic {
                    user: "h:5000".into(),
                    password: "pw".into()
                })
            );
            std::fs::remove_dir_all(&dir).ok();
        }

        #[tokio::test]
        async fn run_helper_token_username_is_refresh() {
            let dir = scratch("run-helper-token");
            let body = r#"printf '{"Username":"<token>","Secret":"rt"}'"#;
            let prog = script(&dir, "docker-credential-x", body);
            let r = run_helper(prog, "h".into(), env(&[]), dir.clone(), T).await;
            assert_eq!(r, Ok(HostCreds::Refresh { token: "rt".into() }));
            std::fs::remove_dir_all(&dir).ok();
        }

        /// H3: env_clear() plus the allow-list; the test process's own
        /// environment (CARGO_MANIFEST_DIR) never reaches the child.
        #[tokio::test]
        async fn helper_env_is_allow_listed() {
            assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
            let dir = scratch("helper-env");
            let word = r#""${AWS_PROFILE-unset}|${FOO-unset}|${GITLAB_TOKEN-unset}|${CARGO_MANIFEST_DIR-unset}""#;
            let prog = script(&dir, "docker-credential-x", &answer_user(word));
            let vars = [
                ("AWS_PROFILE", "p"),
                ("FOO", "bar"),
                ("GITLAB_TOKEN", "SECRET-VALUE-G"),
            ];
            let r = run_helper(prog, "h".into(), env(&vars), dir.clone(), T).await;
            assert_eq!(user(r), "p|unset|unset|unset");
            std::fs::remove_dir_all(&dir).ok();
        }

        /// H3: the helper runs in HOME, else in `/`; never in the
        /// process cwd (the crate dir).
        #[tokio::test]
        async fn helper_cwd_is_home() {
            let home = scratch("helper-cwd");
            let prog = script(&home, "docker-credential-x", &answer_user(r#""$(pwd)""#));
            let h = home.to_str().unwrap();
            let cwd = crate::run::helper_cwd(Some(&home), Path::is_dir);
            let r = run_helper(prog.clone(), "h".into(), env(&[("HOME", h)]), cwd, T).await;
            assert_eq!(user(r), h);
            let cwd = crate::run::helper_cwd(None, Path::is_dir);
            let r = run_helper(prog, "h".into(), env(&[]), cwd, T).await;
            assert_eq!(user(r), "/");
            std::fs::remove_dir_all(&home).ok();
        }

        /// H3: a `tool` planted in a relative PATH dir or the cwd (an
        /// empty entry) never runs for the helper.
        #[tokio::test]
        async fn helper_path_has_no_relative_entries() {
            let home = scratch("helper-path");
            let marker = home.join("marker");
            let plant = format!(": > '{}'", marker.display());
            std::fs::create_dir_all(home.join("rel")).unwrap();
            script(&home.join("rel"), "tool", &plant);
            script(&home, "tool", &plant);
            let body = format!("tool 2>/dev/null\n{}", answer_user("ok"));
            let prog = script(&home, "docker-credential-x", &body);
            let path = format!(":rel:{}", tool_path());
            let h = home.to_str().unwrap();
            let vars = [("HOME", h), ("PATH", path.as_str())];
            let r = run_helper(prog, "h".into(), env(&vars), home.clone(), T).await;
            assert_eq!(user(r), "ok");
            assert!(!marker.exists(), "a relative PATH entry ran `tool`");
            std::fs::remove_dir_all(&home).ok();
        }

        /// Helpers may print secrets or prompts on stderr: it is
        /// /dev/null, never read or inherited.
        #[cfg(target_os = "linux")]
        #[tokio::test]
        async fn helper_stderr_is_null() {
            let dir = scratch("helper-stderr");
            let word = r#""$(readlink /proc/self/fd/2)""#;
            let prog = script(&dir, "docker-credential-x", &answer_user(word));
            let r = run_helper(prog, "h".into(), env(&[]), dir.clone(), T).await;
            assert_eq!(user(r), "/dev/null");
            std::fs::remove_dir_all(&dir).ok();
        }

        /// The reason of a helper that prints `out` (from a file, so any
        /// text is printed verbatim) and runs `then`.
        async fn reason(tag: &str, out: &str, then: &str, timeout: Duration) -> String {
            let dir = scratch(tag);
            let out_file = dir.join("out");
            std::fs::write(&out_file, out).unwrap();
            let body = format!("cat '{}'\n{then}", out_file.display());
            let prog = script(&dir, "docker-credential-x", &body);
            let r = run_helper(prog, "h".into(), env(&[]), dir.clone(), timeout).await;
            std::fs::remove_dir_all(&dir).ok();
            match r {
                Err(reason) => reason,
                Ok(c) => panic!("credentials {c:?}"),
            }
        }

        /// L8: the reason is the exit status only, never the output.
        #[tokio::test]
        async fn helper_exit_1_is_reason_only() {
            let r = reason("helper-exit-1", "SECRET-VALUE", "exit 1", T).await;
            assert_eq!(r, "exit status 1");
        }

        /// N6: the helper protocol's "not found" answer.
        #[tokio::test]
        async fn helper_not_found_reason() {
            let out = "credentials not found in native keychain\n";
            let r = reason("helper-not-found", out, "exit 1", T).await;
            assert_eq!(r, "not found");
        }

        /// H4: the run ends at the timeout although the forked `sleep`
        /// keeps stdout open (the reader is never joined). Timed on
        /// run_helper_blocking first: the async wrapper's backstop
        /// (timeout + 1 s) would hide a join there.
        #[tokio::test]
        async fn helper_timeout() {
            let dir = scratch("helper-timeout");
            let prog = script(&dir, "docker-credential-x", "sleep 5\nexit 0");
            let t = Duration::from_millis(200);
            let want = Err("timed out after 0.2s".to_string());
            let start = std::time::Instant::now();
            let r = run_helper_blocking(&prog, "h", &env(&[]), &dir, t);
            let elapsed = start.elapsed();
            assert_eq!(r, want);
            assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
            let start = std::time::Instant::now();
            let r = run_helper(prog, "h".into(), env(&[]), dir.clone(), t).await;
            let elapsed = start.elapsed();
            assert_eq!(r, want);
            assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
            std::fs::remove_dir_all(&dir).ok();
        }

        /// Review L1: the stdin write is outside the deadline, so a
        /// server over 1 KiB (which could fill the pipe of a helper that
        /// does not read stdin) is refused before the spawn; 1 KiB passes.
        #[test]
        fn helper_server_over_1_kib_never_runs() {
            let dir = scratch("helper-server-cap");
            let marker = dir.join("marker");
            let body = format!(": > '{}'\n{}", marker.display(), answer_user("ok"));
            let prog = script(&dir, "docker-credential-x", &body);
            let r = run_helper_blocking(&prog, &"a".repeat(1024), &env(&[]), &dir, T);
            assert_eq!(user(r), "ok");
            std::fs::remove_file(&marker).unwrap();
            for len in [1025, 200 * 1024] {
                let r = run_helper_blocking(&prog, &"a".repeat(len), &env(&[]), &dir, T);
                assert_eq!(r, Err("server over 1 KiB".to_string()), "{len}");
                assert!(!marker.exists(), "the helper ran for {len}");
            }
            std::fs::remove_dir_all(&dir).ok();
        }

        #[tokio::test]
        async fn helper_stdout_capped() {
            let out = "a".repeat(100 * 1024);
            let r = reason("helper-capped", &out, "exit 0", T).await;
            assert_eq!(r, "output over 64 KiB");
        }

        /// L8: one fixed reason, never serde's text (it may quote the
        /// output).
        #[tokio::test]
        async fn helper_bad_output_reason_is_fixed() {
            for out in [
                r#"{"ServerURL":1,"Secret":"SECRET-VALUE"}"#,
                "not json SECRET-VALUE",
                r#"{"Username":"u"}"#,
                r#"["SECRET-VALUE"]"#,
            ] {
                let r = reason("helper-bad-output", out, "exit 0", T).await;
                assert_eq!(r, "output is not credentials JSON", "{out}");
            }
        }

        #[tokio::test]
        async fn helper_empty_secret() {
            let out = r#"{"Username":"u","Secret":""}"#;
            let r = reason("helper-empty-secret", out, "exit 0", T).await;
            assert_eq!(r, "empty Secret");
        }
    }

    /// M4c-2: the helper steps of the lookup (design §6.1 steps 1 and 3,
    /// §6.5), over `~/.docker/config.json` of a fresh home under target/.
    #[cfg(unix)]
    mod lookup_helpers {
        use super::runner::{script, tool_path};
        use super::*;

        const T: Duration = Duration::from_secs(10);

        /// The `docker-credential-{name}` answer: Basic `user` / `hs`.
        fn answer(user: &str) -> String {
            format!(r#"printf '{{"Username":"%s","Secret":"hs"}}' "{user}""#)
        }

        struct Home {
            dir: PathBuf,
            config: PathBuf,
            bin: PathBuf,
        }

        impl Home {
            /// A fresh home with `config` as `~/.docker/config.json` and an
            /// empty `bin` dir for helper scripts.
            fn new(tag: &str, config: serde_json::Value) -> Self {
                let dir = scratch(tag);
                let config_path = dir.join(".docker/config.json");
                write(&config_path, &config.to_string());
                let bin = dir.join("bin");
                std::fs::create_dir_all(&bin).unwrap();
                Self {
                    dir,
                    config: config_path,
                    bin,
                }
            }

            fn helper(&self, name: &str, body: &str) {
                script(&self.bin, &format!("docker-credential-{name}"), body);
            }

            /// `Creds::load` over this home: HOME, PATH = bin + the tool dirs.
            fn creds(&self) -> Creds {
                let path = format!("{}:{}", self.bin.display(), tool_path());
                self.creds_with_path(&path)
            }

            fn creds_with_path(&self, path: &str) -> Creds {
                let vars: BTreeMap<String, String> = [
                    ("HOME".to_string(), self.dir.display().to_string()),
                    ("PATH".to_string(), path.to_string()),
                ]
                .into();
                Creds::load(Some(&self.dir), &CredLocations::from_vars(&vars), |_| None)
                    .with_helper_timeout(T)
            }

            fn source(&self, step: &str) -> String {
                format!("T3 {} {step}", self.config.display())
            }

            fn marker(&self, name: &str) -> bool {
                self.dir.join(name).exists()
            }
        }

        impl Drop for Home {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.dir).ok();
            }
        }

        async fn found(creds: &Creds, host: &str, repo: &str, trace: &Trace) -> (String, String) {
            let f = creds.lookup(host, repo, trace).await.expect("found");
            match f.creds {
                HostCreds::Basic { user, .. } => (f.source, user),
                other => panic!("{other:?}"),
            }
        }

        /// Step 1 beats step 2; the server on stdin is `host[:port]`, and
        /// `https://index.docker.io/v1/` for docker.io.
        #[tokio::test]
        async fn credhelpers_beats_repo_path_auths() {
            let home = Home::new(
                "credhelpers-beats-repo",
                serde_json::json!({
                    "credHelpers": {"h.test": "x", "index.docker.io": "x"},
                    "auths": {"h.test/r": up("repo"), "docker.io/library/alpine": up("repo")},
                }),
            );
            home.helper("x", &answer("$(cat)"));
            let creds = home.creds();
            let t = Trace::default();
            assert_eq!(
                found(&creds, "h.test", "r", &t).await,
                (
                    home.source(r#"credHelpers["h.test"] -> docker-credential-x"#),
                    "h.test".to_string()
                )
            );
            assert_eq!(
                found(&creds, "docker.io", "library/alpine", &t).await,
                (
                    home.source(r#"credHelpers["docker.io"] -> docker-credential-x"#),
                    "https://index.docker.io/v1/".to_string()
                )
            );
        }

        /// Step 2 beats step 3: the store is never asked.
        #[tokio::test]
        async fn repo_path_auths_beats_credsstore() {
            let home = Home::new(
                "repo-beats-store",
                serde_json::json!({"credsStore": "x", "auths": {"h.test/r": up("repo")}}),
            );
            home.helper("x", &format!("touch \"$HOME/ran\"; {}", answer("store")));
            let creds = home.creds();
            assert_eq!(
                found(&creds, "h.test", "r", &Trace::default()).await,
                (home.source(r#"auths["h.test/r"]"#), "repo".to_string())
            );
            assert!(!home.marker("ran"), "the store ran");
        }

        /// A store miss falls through to the host auths (a deviation from
        /// Docker), with a debug line.
        #[tokio::test]
        async fn credsstore_miss_falls_through_to_host_auths() {
            let home = Home::new(
                "store-miss",
                serde_json::json!({"credsStore": "x", "auths": {"h.test": up("host")}}),
            );
            home.helper(
                "x",
                "echo 'credentials not found in native keychain'; exit 1",
            );
            let creds = home.creds();
            let (trace, lines) = collecting();
            assert_eq!(
                found(&creds, "h.test", "r", &trace).await,
                (home.source(r#"auths["h.test"]"#), "host".to_string())
            );
            let lines = lines.lock().unwrap();
            assert!(
                lines.contains(&"helper docker-credential-x for h.test: not found".to_string()),
                "{lines:?}"
            );
        }

        /// Review L2: with an absolute HOME that does not exist (the
        /// config via DOCKER_CONFIG), the helper runs in `/` instead of
        /// failing with `spawn failed: NotFound`.
        #[tokio::test]
        async fn helper_cwd_missing_home_is_root() {
            let home = Home::new("cwd-missing-home", serde_json::json!({"credsStore": "x"}));
            home.helper("x", &answer("$(pwd)"));
            let missing = home.dir.join("missing");
            let vars: BTreeMap<String, String> = [
                ("HOME", missing.display().to_string()),
                (
                    "DOCKER_CONFIG",
                    home.dir.join(".docker").display().to_string(),
                ),
                ("PATH", format!("{}:{}", home.bin.display(), tool_path())),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into();
            let creds = Creds::load(Some(&missing), &CredLocations::from_vars(&vars), |_| None)
                .with_helper_timeout(T);
            let (trace, lines) = collecting();
            let user = creds
                .lookup("h.test", "r", &trace)
                .await
                .map(|f| match f.creds {
                    HostCreds::Basic { user, .. } => user,
                    other => panic!("{other:?}"),
                });
            assert_eq!(user.as_deref(), Some("/"), "{:?}", lines.lock().unwrap());
        }

        /// M5: four repositories of one host, 2 sequential and 2 joined:
        /// one run per (helper, server). Step 3 beats step 4.
        #[tokio::test]
        async fn helper_runs_once_per_server() {
            let home = Home::new(
                "once-per-server",
                serde_json::json!({"credsStore": "x", "auths": {"h.test": up("host")}}),
            );
            home.helper(
                "x",
                &format!("echo run >> \"$HOME/count\"; {}", answer("store")),
            );
            let creds = home.creds();
            let t = Trace::default();
            let want = (
                home.source("credsStore -> docker-credential-x"),
                "store".to_string(),
            );
            assert_eq!(found(&creds, "h.test", "a", &t).await, want);
            assert_eq!(found(&creds, "h.test", "b", &t).await, want);
            let (c, d) = tokio::join!(
                found(&creds, "h.test", "c", &t),
                found(&creds, "h.test", "d", &t)
            );
            assert_eq!((c, d), (want.clone(), want));
            let runs = std::fs::read_to_string(home.dir.join("count")).unwrap();
            assert_eq!(runs.lines().count(), 1, "{runs:?}");
        }

        /// L9: two joined lookups of one (host, repo) that reach a helper
        /// emit one creds line.
        #[tokio::test]
        async fn creds_line_once_under_concurrency() {
            let home = Home::new(
                "line-once-concurrent",
                serde_json::json!({"credsStore": "x"}),
            );
            home.helper("x", &answer("store"));
            let creds = home.creds();
            let (trace, lines) = collecting();
            let (a, b) = tokio::join!(
                found(&creds, "h.test", "r", &trace),
                found(&creds, "h.test", "r", &trace)
            );
            let want = (
                home.source("credsStore -> docker-credential-x"),
                "store".to_string(),
            );
            assert_eq!((a, b), (want.clone(), want));
            let lines = lines.lock().unwrap();
            let creds_lines = lines.iter().filter(|l| l.starts_with("creds h.test/r: "));
            assert_eq!(creds_lines.count(), 1, "{lines:?}");
        }

        /// A smoke test only: that relative dirs are never probed is
        /// proven by helper_program_probes_absolute_dirs_only.
        #[tokio::test]
        async fn helper_not_found_on_path_smoke() {
            let home = Home::new(
                "not-found-on-path",
                serde_json::json!({"credsStore": "x", "auths": {"h.test": up("host")}}),
            );
            let empty = home.dir.join("empty");
            std::fs::create_dir_all(&empty).unwrap();
            let creds = home.creds_with_path(&format!(":rel/bin:{}", empty.display()));
            let (trace, lines) = collecting();
            assert_eq!(
                found(&creds, "h.test", "r", &trace).await,
                (home.source(r#"auths["h.test"]"#), "host".to_string())
            );
            let want = "helper docker-credential-x for h.test: not found on PATH (absolute directories only)";
            let lines = lines.lock().unwrap();
            assert!(lines.contains(&want.to_string()), "{lines:?}");
        }

        /// A name outside `[A-Za-z0-9_.-]+` is never run, even when a
        /// matching program exists; the step falls through.
        #[tokio::test]
        async fn helper_invalid_name_never_runs() {
            for (i, name) in ["../x", "a/b", "a b", ""].into_iter().enumerate() {
                for step in ["credHelpers", "credsStore"] {
                    let config = if step == "credsStore" {
                        serde_json::json!({"credsStore": name, "auths": {"h.test": up("host")}})
                    } else {
                        serde_json::json!({"credHelpers": {"h.test": name}, "auths": {"h.test": up("host")}})
                    };
                    let home = Home::new(&format!("invalid-name-{i}-{step}"), config);
                    // What a missing name check would run.
                    let program = home.bin.join(format!("docker-credential-{name}"));
                    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
                    if !name.is_empty() {
                        let dir = program.parent().unwrap();
                        let file = program.file_name().unwrap().to_str().unwrap();
                        let body = format!("touch \"$HOME/ran\"; {}", answer("bad"));
                        script(dir, file, &body);
                    }
                    let creds = home.creds();
                    let (trace, lines) = collecting();
                    let got = found(&creds, "h.test", "r", &trace).await;
                    assert_eq!(
                        got,
                        (home.source(r#"auths["h.test"]"#), "host".to_string()),
                        "{step} {name:?}"
                    );
                    assert!(!home.marker("ran"), "{step} {name:?} ran");
                    let lines = lines.lock().unwrap();
                    if !name.is_empty() {
                        let want = format!(
                            "helper docker-credential-{name} for h.test: invalid helper name"
                        );
                        assert!(lines.contains(&want), "{step} {name:?}: {lines:?}");
                    }
                }
            }
        }

        /// L8: a failing helper's output (stdout and stderr) never reaches
        /// a debug line; each failure falls through.
        #[tokio::test]
        async fn helper_failure_output_not_logged() {
            let home = Home::new(
                "failure-not-logged",
                serde_json::json!({
                    "credHelpers": {"h.test": "a"},
                    "credsStore": "b",
                    "auths": {"h.test": up("host")},
                }),
            );
            home.helper("a", "echo SECRET-VALUE-A; echo SECRET-VALUE-E >&2; exit 1");
            home.helper("b", "echo 'not json SECRET-VALUE-B'");
            let creds = home.creds();
            let (trace, lines) = collecting();
            assert_eq!(
                found(&creds, "h.test", "r", &trace).await,
                (home.source(r#"auths["h.test"]"#), "host".to_string())
            );
            let lines = lines.lock().unwrap();
            for want in [
                "helper docker-credential-a for h.test: exit status 1",
                "helper docker-credential-b for h.test: output is not credentials JSON",
            ] {
                assert!(lines.contains(&want.to_string()), "{lines:?}");
            }
            assert!(
                !lines.iter().any(|l| l.contains("SECRET-VALUE")),
                "{lines:?}"
            );
        }

        /// `Creds::with_helper_timeout` reaches the runner.
        #[tokio::test]
        async fn with_helper_timeout_applies() {
            let home = Home::new(
                "with-helper-timeout",
                serde_json::json!({"credsStore": "x"}),
            );
            home.helper("x", "sleep 1");
            let creds = home.creds().with_helper_timeout(Duration::from_millis(200));
            let (trace, lines) = collecting();
            assert_eq!(creds.lookup("h.test", "r", &trace).await, None);
            let want = "helper docker-credential-x for h.test: timed out after 0.2s";
            let lines = lines.lock().unwrap();
            assert!(lines.contains(&want.to_string()), "{lines:?}");
        }
    }

    #[test]
    fn server_for_host() {
        for h in ["docker.io", "index.docker.io", "registry-1.docker.io"] {
            assert_eq!(
                super::server_for_host(h),
                "https://index.docker.io/v1/",
                "{h}"
            );
        }
        assert_eq!(super::server_for_host("h:5000"), "h:5000");
    }
}

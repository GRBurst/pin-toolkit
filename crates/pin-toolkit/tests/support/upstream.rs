//! The scene of the `check-upstream` tests (`docs/plans/v1e2b-check-upstream.md`
//! §G.1): a scratch `$HOME` with real checkouts below the group folder `g/`
//! and a GitLab stub that logs which host each request went to. GitLab host
//! `H` is served under `/gl/H`, registry `H` under `/h/H`; what is not served
//! is 404. Included with `#[path]` beside `mod support`.
#![allow(dead_code)] // every test binary uses a different subset

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pin_core::git::{Remote, parse_remote_url};
use pin_core::run::ResolverEnv;
use pin_core::test_support::repo::Repo;
use pin_toolkit::{Output, Process, execute};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use crate::support::{
    Run, STUB_GITLAB, STUB_HOSTS, Scratch, ScriptedTerminal, args, assert_no_marker, ceiling,
    digest_of, global_toml, home_env, home_tree, origin, write,
};

/// The primary GitLab host of every run (`PIN_TOOLKIT_GITLAB_HOST`), the
/// origin of `app` and of `lib`.
pub const PRIMARY: &str = "gitlab.example.com";
/// The project whose copy is `g/lib`, and its file that `app` includes.
pub const LIB: &str = "teama/ci-lib";
pub const LIB_URL: &str = "https://gitlab.example.com/teama/ci-lib.git";
/// `app`'s pipeline: includes `build.yml` of [`LIB`], defines `TAG` in line 5,
/// the image that uses it is in line 7.
pub const APP: &str = include_str!("../fixtures/follow-api/.gitlab-ci.yml");
/// `build.yml` as GitLab has it: reads `$TAG` in line 7.
pub const FRESH: &str = include_str!("../fixtures/follow-api/gitlab/teama/ci-lib/build.yml");
/// `build.yml` as the copy has it: does not read `TAG`.
pub const STALE: &str = "lib-build:\n  stage: build\n  script:\n    - echo start\n";
/// The [`Read::host`] of a request for a `Location` without a host (one that
/// a client which follows redirects would send).
pub const REDIRECTED: &str = "(redirected)";

/// (host, project, ref, file) of the Files API.
type Address = (String, String, String, String);

pub struct Scene {
    home: PathBuf,
    _dir: Scratch,
    /// By folder below `g/`: the origin's URL and the checkout.
    checkouts: RefCell<BTreeMap<String, (String, Repo)>>,
    /// The files at each (folder, branch) that [`Scene::checkout`] made.
    at_branch: RefCell<BTreeMap<(String, String), Vec<Address>>>,
    served: RefCell<Served>,
    /// Every text that may name a host.
    texts: RefCell<Vec<String>>,
}

pub struct Opts<'a> {
    /// Below the scene's `$HOME`.
    pub cwd: &'a str,
    /// Without the program name.
    pub argv: &'a [&'a str],
    /// Beside `HOME`, the XDG folders, [`PRIMARY`] and one attempt per
    /// request; also overrides them.
    pub env: &'a [(&'a str, &'a str)],
    pub term: Option<Arc<ScriptedTerminal>>,
    pub expect: Expect,
}

impl Default for Opts<'_> {
    fn default() -> Self {
        Self {
            cwd: "g/app",
            argv: &["-v"],
            env: &[],
            term: None,
            expect: Expect::None,
        }
    }
}

/// Which Files API requests the run may make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    None,
    /// At least one, and each names a file that a checkout has at a branch,
    /// at that checkout's origin host and project.
    Upstream,
    /// `api-includes` or `api-sources` is on.
    Any,
}

pub struct Ran {
    pub out: Output,
    /// The Files API requests, sorted.
    pub reads: Vec<Read>,
    /// `METHOD path` of every request, sorted.
    pub requests: Vec<String>,
    /// What the run wrote to the scripted terminal.
    pub transcript: String,
}

/// One Files API request.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Read {
    pub host: String,
    pub project: String,
    pub file: String,
    pub git_ref: String,
    /// The token header and its value.
    pub token: Option<(String, String)>,
}

impl Read {
    fn address(&self) -> Address {
        let own = String::clone;
        let (host, project) = (own(&self.host), own(&self.project));
        (host, project, own(&self.git_ref), own(&self.file))
    }
}

impl Ran {
    /// The stderr lines that contain `part`.
    pub fn lines(&self, part: &str) -> Vec<String> {
        let all = self.out.stderr.lines().filter(|l| l.contains(part));
        all.map(str::to_owned).collect()
    }
}

impl Scene {
    /// `app`, the stale copy `lib` at the default branch, `g/` a trusted
    /// group, and [`FRESH`] on GitLab.
    pub fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("upstream-{name}"));
        let scene = Self {
            home,
            _dir: dir,
            checkouts: RefCell::default(),
            at_branch: RefCell::default(),
            served: RefCell::default(),
            texts: RefCell::default(),
        };
        let app = scene.path("g/app");
        origin(&app, "https://gitlab.example.com/teama/app.git");
        scene.app(APP);
        scene.checkout("lib", LIB_URL, None, &[("build.yml", STALE)]);
        scene.global("");
        scene.serve(PRIMARY, LIB, "build.yml", 200, FRESH);
        scene
    }

    /// `rel` below the scene's `$HOME`.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.home.join(rel)
    }

    /// `files` at `branch` of `origin` (`None`: `refs/remotes/origin/HEAD`,
    /// which is its `main`) in `g/<rel>`; `url`: https or `git@…`. Again with
    /// the same `url`: a new commit there; with another: a new checkout in
    /// its place. The commit.
    pub fn checkout(
        &self,
        rel: &str,
        url: &str,
        branch: Option<&str>,
        files: &[(&str, &str)],
    ) -> String {
        let mut all = self.checkouts.borrow_mut();
        if all.get(rel).is_none_or(|(had, _)| had != url) {
            let dir = self.path("g").join(rel);
            let _ = std::fs::remove_dir_all(&dir);
            self.at_branch.borrow_mut().retain(|(r, _), _| r != rel);
            let repo = Repo::init(&dir);
            repo.origin(url);
            all.insert(rel.to_owned(), (url.to_owned(), repo));
        }
        let (_, repo) = &all[rel];
        let commit = repo.commit(files);
        let refs = match branch {
            Some(name) => vec![name],
            None => vec!["HEAD", "main"],
        };
        repo.remote_ref(refs[refs.len() - 1], &commit);
        if branch.is_none() {
            repo.origin_head("refs/remotes/origin/main");
        }
        let at = parse_remote_url(url).expect("the URL of an origin");
        for name in refs {
            let addresses = files.iter().map(|(file, _)| {
                let project = at.path.trim_end_matches(".git").to_owned();
                (host_of(&at), project, name.to_owned(), (*file).to_owned())
            });
            let key = (rel.to_owned(), name.to_owned());
            (self.at_branch.borrow_mut()).insert(key, addresses.collect());
        }
        self.names(url);
        files.iter().for_each(|(_, text)| self.names(text));
        commit
    }

    /// The lightweight tag `tag` of a new commit with `files` in the checkout
    /// `rel`. The commit.
    pub fn tag(&self, rel: &str, tag: &str, files: &[(&str, &str)]) -> String {
        let all = self.checkouts.borrow();
        let commit = all[rel].1.commit(files);
        all[rel].1.tag(tag, &commit);
        files.iter().for_each(|(_, text)| self.names(text));
        commit
    }

    /// `app`'s `.gitlab-ci.yml`.
    pub fn app(&self, pipeline: &str) {
        self.put("g/app/.gitlab-ci.yml", pipeline);
    }

    /// `app`'s `.pin-toolkit.toml`, after its `version`.
    pub fn repo_config(&self, text: &str) {
        self.put("g/app/.pin-toolkit.toml", &format!("version = 1\n{text}"));
    }

    /// The `.pin-toolkit.toml` of the trusted group `g/`, after its `version`.
    pub fn group_config(&self, text: &str) {
        self.put("g/.pin-toolkit.toml", &format!("version = 1\n{text}"));
    }

    /// The default global config: `g/` is a trusted group, then `text`. Its
    /// path, for `--global-config`.
    pub fn global(&self, text: &str) -> PathBuf {
        self.names(text);
        let head = "version = 1\ntrusted-groups = [\"~/g\"]\n";
        global_toml(&self.home, &format!("{head}{text}"))
    }

    /// GitLab host `host` answers `file` of `project`, at any ref, with this.
    pub fn serve(&self, host: &str, project: &str, file: &str, status: u16, body: &str) {
        self.answer(host, project, file, (status, body.to_owned(), None));
    }

    /// GitLab host `host` answers `file` of `project` with a 301.
    pub fn redirect(&self, host: &str, project: &str, file: &str, location: &str) {
        let answer = (301, String::new(), Some(location.to_owned()));
        self.answer(host, project, file, answer);
    }

    fn answer(&self, host: &str, project: &str, file: &str, answer: Answer) {
        self.names(host);
        self.names(&answer.1);
        let key = (host.to_owned(), project.to_owned(), file.to_owned());
        self.served.borrow_mut().0.insert(key, answer);
    }

    fn put(&self, rel: &str, text: &str) {
        self.names(text);
        write(&self.home, rel, text);
    }

    fn names(&self, text: &str) {
        self.texts.borrow_mut().push(text.to_owned());
    }

    /// `pin-toolkit <argv>` against the stub. Checks what every run must
    /// keep: the requests `expect` allows, the bytes of every checkout, no
    /// marker in an output or a file.
    pub async fn run(&self, o: Opts<'_>) -> Ran {
        let mut env: BTreeMap<String, String> = home_env(&self.home, "").into_iter().collect();
        env.insert("PIN_TOOLKIT_GITLAB_HOST".into(), PRIMARY.into());
        env.insert("PIN_TOOLKIT_RETRY_ATTEMPTS".into(), "1".into());
        env.extend(o.env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let server = MockServer::start().await;
        let any = Mock::given(wiremock::matchers::any());
        let served = self.served.borrow().clone();
        any.respond_with(served).mount(&server).await;
        let uri = server.uri();
        let hosts = self.hosts(&env, o.argv);
        let tune = move |env: &mut ResolverEnv| {
            env.base_urls.hub = Some(format!("{uri}/hub"));
            for host in hosts {
                let base = |at: &str| format!("{uri}/{at}/{host}");
                env.base_urls.registry.insert(host.clone(), base("h"));
                env.base_urls.gitlab.insert(host.clone(), base("gl"));
            }
        };
        let argv = [&["pin-toolkit"], o.argv].concat();
        let process = Process {
            args: args(&argv),
            env,
            cwd: self.path(o.cwd),
            git_ceiling: Some(ceiling()),
            owner_check: None,
            terminal: o.term.clone().map(|t| t as _),
            store_dir: None,
        };
        let before = self.checkout_bytes();
        let out = execute(process, tune).await;
        let seen = server.received_requests().await.expect("recorded");
        let mut reads: Vec<Read> = seen.iter().filter_map(read_of).collect();
        reads.sort();
        let all = (seen.iter()).map(|r| format!("{} {}", r.method, r.url.path()));
        let mut requests: Vec<String> = all.collect();
        requests.sort();

        self.check_reads(o.expect, &reads, &out);
        let changed = "the run changed a checkout";
        assert!(before == self.checkout_bytes(), "{changed}\n{}", out.stderr);
        let mut run = Run {
            out,
            requests,
            files_api: Vec::new(),
            files: BTreeMap::new(),
        };
        for (path, bytes) in bytes_below(&self.home, &|p| !p.ends_with(".git")) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            run.files.insert(path.display().to_string(), text);
        }
        assert_no_marker(&run);
        Ran {
            out: run.out,
            reads,
            requests: run.requests,
            transcript: o.term.map_or(String::new(), |t| t.transcript()),
        }
    }

    fn check_reads(&self, expect: Expect, reads: &[Read], out: &Output) {
        let shown = format!("{reads:#?}\n{}{}", out.stdout, out.stderr);
        match expect {
            Expect::None => assert!(reads.is_empty(), "a Files API request: {shown}"),
            Expect::Any => {}
            Expect::Upstream => {
                assert!(!reads.is_empty(), "no Files API request: {shown}");
                let at_branch = self.at_branch.borrow();
                let known: BTreeSet<&Address> = at_branch.values().flatten().collect();
                let has = |r: &Read| known.contains(&r.address());
                let stray = reads.iter().find(|r| !has(r));
                assert!(stray.is_none(), "no checkout has {stray:?}: {shown}");
            }
        }
    }

    /// The hosts that the scene's texts, `env` and `argv` name: each gets a
    /// base at the stub, so no request can reach the network.
    fn hosts(&self, env: &BTreeMap<String, String>, argv: &[&str]) -> BTreeSet<String> {
        let fixed = STUB_HOSTS.iter().chain(&STUB_GITLAB);
        let mut hosts: BTreeSet<String> = fixed.map(|h| h.to_string()).collect();
        let texts = self.texts.borrow();
        let texts = (texts.iter().map(String::as_str))
            .chain(env.values().map(String::as_str))
            .chain(argv.iter().copied());
        for text in texts {
            hosts.extend(hosts_in(text));
        }
        hosts
    }

    /// Every file of every checkout, its `.git` included.
    fn checkout_bytes(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let all = self.checkouts.borrow();
        let each = all.values();
        each.flat_map(|(_, repo)| bytes_below(repo.root(), &|_| true))
            .collect()
    }
}

/// The host of `at`, with the port of its URL.
fn host_of(at: &Remote) -> String {
    match at.port {
        Some(port) => format!("{}:{port}", at.host),
        None => at.host.clone(),
    }
}

/// What looks like a `host` or `host:port` in `text`; more is harmless.
fn hosts_in(text: &str) -> impl Iterator<Item = String> + '_ {
    let inside = |c: char| c.is_ascii_alphanumeric() || ".-:".contains(c);
    let words = text.split(move |c| !inside(c));
    words.filter_map(|word| {
        let (name, port) = word.split_once(':').unwrap_or((word, ""));
        let name = name.trim_matches(['.', '-']).to_ascii_lowercase();
        let is_port = !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
        let host = if is_port {
            format!("{name}:{port}")
        } else {
            name.clone()
        };
        name.contains('.').then_some(host)
    })
}

/// The files below `dir`, of the folders that `enter` admits.
fn bytes_below(dir: &Path, enter: &dyn Fn(&Path) -> bool) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_dir() {
            let bytes = std::fs::read(&path).unwrap();
            found.insert(path, bytes);
        } else if enter(&path) {
            found.extend(bytes_below(&path, enter));
        }
    }
    found
}

/// Status, body, `Location`.
type Answer = (u16, String, Option<String>);

/// The answers of the Files API, by (host, project, file).
#[derive(Clone, Default)]
struct Served(BTreeMap<(String, String, String), Answer>);

impl Respond for Served {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        if let Some(reference) = tag_read(req.url.path()) {
            let digest = digest_of(&reference);
            return ResponseTemplate::new(200).insert_header("docker-content-digest", digest);
        }
        let read = read_of(req).map(|r| (r.host, r.project, r.file));
        match read.and_then(|key| self.0.get(&key)) {
            Some((status, body, location)) => {
                let answer = ResponseTemplate::new(*status).set_body_string(body);
                match location {
                    Some(to) => answer.insert_header("location", to),
                    None => answer,
                }
            }
            None => ResponseTemplate::new(404),
        }
    }
}

/// `host/repo:tag` of a registry's manifest request.
fn tag_read(path: &str) -> Option<String> {
    let (host, rest) = path.strip_prefix("/h/")?.split_once("/v2/")?;
    let (repo, tag) = rest.split_once("/manifests/")?;
    Some(format!("{host}/{repo}:{tag}"))
}

/// The Files API read that `req` is, if it is one.
fn read_of(req: &Request) -> Option<Read> {
    let path = req.url.path().strip_suffix("/raw")?;
    let (host, rest) = match path.strip_prefix("/gl/") {
        Some(rest) => rest.split_once("/projects/")?,
        None => (REDIRECTED, path.split_once("/projects/")?.1),
    };
    let (project, file) = rest.split_once("/repository/files/")?;
    let mut query = req.url.query_pairs();
    let git_ref = query.find(|(k, _)| k == "ref");
    let token = ["PRIVATE-TOKEN", "JOB-TOKEN", "AUTHORIZATION"].map(|name| {
        let value = req.headers.get(name)?.to_str().ok()?;
        Some((name.to_owned(), value.to_owned()))
    });
    let text = |s: &str| s.replace("%2F", "/");
    Some(Read {
        host: host.to_owned(),
        project: text(project),
        file: text(file),
        git_ref: git_ref.map_or(String::new(), |(_, v)| v.into_owned()),
        token: token.into_iter().flatten().next(),
    })
}

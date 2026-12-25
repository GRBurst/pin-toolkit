//! V1e2a.T32–T34 (`docs/plans/v1e2a-local-sources.md`): the file host of a
//! file read from a local copy, the leak guard and the texts over such files,
//! and hostile folders, through the binary. The checkouts are built in process
//! (D659); one stub stands for the registries (`/h/{host}`) and the GitLab
//! hosts (`/gl/{host}`) and logs every request.
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]
// Until T34: helpers of the later tasks.
#![allow(dead_code, unused_imports)]

mod support;

use std::collections::BTreeMap;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use pin_core::run::ResolverEnv;
use pin_core::test_support::repo::{Mode, Repo};
use pin_toolkit::config::Owner;
use support::{
    Run, Scratch, assert_no_marker, digest_of, global_toml, home_env, home_tree, origin, run_group,
    run_group_seamed, write,
};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// S21's pipeline: the app defines `TAG`, `build.yml` of `teama/ci-lib`
/// reads it.
const APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const BUILD: &str = include_str!("fixtures/follow-api/gitlab/teama/ci-lib/build.yml");

/// The GitLab hosts the stub serves.
const GITLAB_HOSTS: [&str; 3] = ["gitlab.com", "gitlab.example.com", "evil.example.com"];

/// The registry hosts the stub serves; the marker hosts too, so that a lookup
/// of one is logged and never sent to the network.
const REGISTRY_HOSTS: [&str; 8] = [
    "docker.io",
    "registry.example.com",
    "evil.example.com",
    "example.com",
    "glpat-secret.example.com",
    "glpat-secret.example.com:443",
    "glpat-secret.example.com.",
    "glpat-secret.example.com.:443",
];

/// The primary GitLab host, where the checkouts are of.
const PRIMARY: [&str; 2] = ["--gitlab-host", "gitlab.example.com"];

/// A followed file the stub serves: (host, project, file, text).
type Served = (&'static str, &'static str, &'static str, &'static str);

/// A digest from any registry and the [`Served`] files; else 404.
struct Stub(&'static [Served]);

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        if let Some((_, manifest)) = path
            .strip_prefix("/h/")
            .and_then(|r| r.split_once("/manifests/"))
        {
            let digest = digest_of(&format!("registry.example.com/x:{manifest}"));
            return ResponseTemplate::new(200).insert_header("docker-content-digest", digest);
        }
        let asked = path
            .strip_prefix("/gl/")
            .and_then(|r| r.split_once("/projects/"))
            .and_then(|(host, r)| {
                let (project, file) = r.strip_suffix("/raw")?.split_once("/repository/files/")?;
                Some((host, project.replace("%2F", "/"), file.replace("%2F", "/")))
            });
        let found =
            asked.and_then(|(h, p, f)| self.0.iter().find(|s| s.0 == h && s.1 == p && s.2 == f));
        match found {
            Some(s) => ResponseTemplate::new(200).set_body_string(s.3),
            None => ResponseTemplate::new(404),
        }
    }
}

/// A scratch `$HOME`; the paths of its methods are relative to it.
struct Scene {
    home: PathBuf,
    _dir: Scratch,
    /// Whose each file is; the user's own by default.
    owner: Option<fn(&Path) -> Owner>,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-host-{name}"));
        std::fs::create_dir_all(home.join("g")).unwrap();
        Self {
            home,
            _dir: dir,
            owner: None,
        }
    }

    /// The project `rel` of the run with the origin `url` and these files.
    fn project(&self, rel: &str, url: &str, files: &[(&str, &str)]) {
        let root = self.home.join(rel);
        origin(&root, url);
        for (file, text) in files {
            write(&root, file, text);
        }
    }

    /// S21's `g/app`.
    fn app(&self) {
        let url = "https://gitlab.example.com/teama/app.git";
        self.project("g/app", url, &[(".gitlab-ci.yml", APP)]);
    }

    /// An empty checkout `rel` of `project` on `gitlab.example.com`.
    fn repo(&self, rel: &str, project: &str) -> Repo {
        let repo = Repo::init(&self.home.join(rel));
        repo.origin(&format!("https://gitlab.example.com/{project}.git"));
        repo
    }

    /// [`Scene::repo`] with `files` at the remote's default branch.
    fn checkout(&self, rel: &str, project: &str, files: &[(&str, &str)]) -> Repo {
        let repo = self.repo(rel, project);
        publish(&repo, &repo.commit(files));
        repo
    }

    /// The global config, with `g/` a trusted group.
    fn trust_group(&self) {
        global_toml(&self.home, "version = 1\ntrusted-groups = [\"~/g\"]\n");
    }

    /// The global config with `more` and the `sources` entry of `teama/ci-lib`.
    fn map(&self, more: &str, path: &str) {
        let entry = format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{path}\"\n");
        global_toml(&self.home, &format!("version = 1\n{more}{entry}"));
    }

    /// [`Scene::run`] with `gitlab.example.com` as the primary GitLab host.
    async fn primary(&self, cwd: &str, args: &[&str]) -> Run {
        let args = [&PRIMARY[..], args].concat();
        self.run(cwd, &args, &[]).await
    }

    /// `pin-toolkit <args>` in `cwd` against the stub serving `served`.
    async fn raw_run(&self, cwd: &str, args: &[&str], served: &'static [Served]) -> Run {
        let argv = [&["pin-toolkit"][..], args].concat();
        let vars = home_env(&self.home, "");
        let vars: Vec<_> = vars.iter().map(|(k, v)| (&**k, &**v)).collect();
        let server = MockServer::start().await;
        let any = Mock::given(wiremock::matchers::any());
        any.respond_with(Stub(served)).mount(&server).await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            for host in REGISTRY_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.into(), base);
            }
            env.base_urls.hub = Some(format!("{uri}/hub"));
            for host in GITLAB_HOSTS {
                let base = format!("{uri}/gl/{host}");
                env.base_urls.gitlab.insert(host.into(), base);
            }
        };
        let cwd = self.home.join(cwd);
        let out = match self.owner {
            Some(owner) => run_group_seamed(&cwd, &argv, &vars, tune, owner).await,
            None => run_group(&cwd, &argv, &vars, tune).await,
        };
        let seen = server.received_requests().await.expect("recorded");
        let all = seen
            .iter()
            .map(|r| format!("{} {}", r.method, r.url.path()));
        let mut requests: Vec<_> = all.collect();
        requests.sort();
        let files_api = requests.iter().filter(|r| r.contains("/repository/files/"));
        let mut files = BTreeMap::new();
        collect(&self.home, &self.home, &mut files);
        // Tests run many servers in one task; `MockServer`'s drop blocks on
        // its state lock, which an exhausted tokio budget never grants.
        tokio::task::yield_now().await;
        Run {
            out,
            files_api: files_api.cloned().collect(),
            requests,
            files,
        }
    }

    /// [`Scene::raw_run`] of a run that must hold no marker (§G.1b).
    async fn run(&self, cwd: &str, args: &[&str], served: &'static [Served]) -> Run {
        let run = self.raw_run(cwd, args, served).await;
        assert_no_marker(&run);
        run
    }
}

/// Every regular file below `dir` (`.git` left out; a link is not followed).
fn collect(base: &Path, dir: &Path, into: &mut BTreeMap<String, String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_dir() && !path.ends_with(".git") {
            collect(base, &path, into);
        } else if kind.is_file() {
            let rel = path.strip_prefix(base).unwrap().display().to_string();
            let read = std::fs::read(&path).unwrap();
            into.insert(rel, String::from_utf8_lossy(&read).into());
        }
    }
}

/// `commit` is the remote's default branch of `repo`.
fn publish(repo: &Repo, commit: &str) {
    repo.remote_ref("main", commit);
    repo.origin_head("refs/remotes/origin/main");
}

/// The stderr lines that contain `part`.
fn lines(run: &Run, part: &str) -> Vec<String> {
    let all = run.out.stderr.lines().filter(|l| l.contains(part));
    all.map(str::to_owned).collect()
}

/// The image row of [`APP`] when the include is not read.
fn unread_row(local: &str) -> String {
    let why = format!("include teama/ci-lib:build.yml is not read ({local}; api-includes = false)");
    format!(".gitlab-ci.yml:7  gitlab-ci:image  skipped ({why})  ")
}

// ---------------------------------------------------------------------------
// T32: S53, row 74 (VD59 rev. 5, D652)
// ---------------------------------------------------------------------------

/// The app of the `file-host-local-copy` scene: its image tag is what
/// `teama/shared:x.yml` defines.
const FH_APP: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\napp:\n  image: \
                      registry.example.com/teama/app:$TAG\n";
/// `teama/ci-lib`'s `vars.yml`, in the checkout only.
const FH_VARS: &str = "include:\n  - project: teama/shared\n    file: x.yml\n";
const FH_SHARED: &str = "variables:\n  TAG: \"1.0\"\n";
/// Every GitLab host has the nested file, so a request to a wrong one would
/// be answered.
const FH_SERVED: &[Served] = &[
    ("gitlab.example.com", "teama/shared", "x.yml", FH_SHARED),
    ("evil.example.com", "teama/shared", "x.yml", FH_SHARED),
];
const FH_ASKED: &str =
    "GET /gl/gitlab.example.com/projects/teama%2Fshared/repository/files/x.yml/raw";

/// The app is of `evil.example.com` and its repository names that host; the
/// primary is `gitlab.example.com`, and the copy of `teama/ci-lib` is a
/// checkout of it there. `more` is added to the global config.
fn file_host_local_copy(name: &str, more: &str) -> Scene {
    let s = Scene::new(name);
    let repo = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"evil.example.com\"]\n";
    let files = [(".gitlab-ci.yml", FH_APP), (".pin-toolkit.toml", repo)];
    s.project("g/app", "https://evil.example.com/a/p.git", &files);
    s.checkout("lib", "teama/ci-lib", &[("vars.yml", FH_VARS)]);
    let primary = "gitlab-host = \"gitlab.example.com\"\n[hosts.\"gitlab.example.com\"]\n\
                   kind = \"gitlab\"\nremote-reads = true\n";
    s.map(&format!("{primary}{more}"), "~/lib");
    s
}

/// The default run asks neither host; with `--api-includes` the nested
/// include of the copy's file is asked of the copy's origin host, once.
async fn s53(s: &Scene) {
    let run = s.run("g/app", &["-v"], FH_SERVED).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let why = "include teama/shared:x.yml is not read (no local copy; api-includes = false)";
    assert!(stdout.contains(why), "{stdout}\n{stderr}");
    assert_eq!(lines(&run, " is read from ").len(), 1, "{stderr}");
    let gitlab = run.requests.iter().filter(|r| r.contains("/gl/"));
    assert_eq!(gitlab.collect::<Vec<_>>(), [""; 0]);

    let run = s.run("g/app", &["-v", "--api-includes"], FH_SERVED).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let note = "include teama/ci-lib:vars.yml is read from sources entry teama/ci-lib";
    assert!(stderr.contains(note), "{stderr}");
    let gitlab = run.requests.iter().filter(|r| r.contains("/gl/"));
    assert_eq!(gitlab.collect::<Vec<_>>(), [FH_ASKED], "{stdout}\n{stderr}");
    // The nested file was read: it defines the tag.
    let defined = "$TAG is defined in teama/shared:x.yml";
    assert!(stdout.contains(defined), "{stdout}\n{stderr}");
}

#[tokio::test]
async fn s53_nested_to_origin_host() {
    s53(&file_host_local_copy("s53", "")).await;
}

/// V §10 rev. 5: the other host may be read from too.
#[tokio::test]
async fn s53_nested_to_origin_host_evil_enabled() {
    let evil = "[hosts.\"evil.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
    s53(&file_host_local_copy("s53-evil", evil)).await;
}

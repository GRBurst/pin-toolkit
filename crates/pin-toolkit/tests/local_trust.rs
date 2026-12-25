//! V1e2a.T29–T31 (`docs/plans/v1e2a-local-sources.md`): which local copy is
//! trusted and which `sources` entry decides, through the binary. The
//! checkouts are built in process (D659); one stub stands for the registries
//! and the GitLab API and logs every request. Every run calls
//! `assert_no_marker` (§G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use pin_core::run::ResolverEnv;
use pin_core::test_support::repo::Repo;
use support::{
    Run, STUB_GITLAB, STUB_HOSTS, Scratch, assert_no_marker, digest_of, global_toml, home_env,
    home_tree, origin, run_group, write,
};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// S21's pipeline: the app defines `TAG`, `build.yml` of `teama/ci-lib`
/// reads it.
const APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const BUILD: &str = include_str!("fixtures/follow-api/gitlab/teama/ci-lib/build.yml");

/// The only file a run without a copy asks GitLab for.
const ASKED: &str = "GET /gitlab/projects/teama%2Fci-lib/repository/files/build.yml/raw";

/// A tag's digest from any registry; 404 from GitLab.
struct Stub;

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let digest = req.url.path().strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(digest_of(&format!("{host}/{repo}:{tag}")))
        });
        match digest {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

/// A scratch `$HOME` with the group folder `g/` and in it the project `app`
/// with S21's pipeline; the paths of its methods are relative to it.
struct Scene {
    home: PathBuf,
    _dir: Scratch,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-trust-{name}"));
        let app = home.join("g/app");
        origin(&app, "https://gitlab.example.com/teama/app.git");
        write(&app, ".gitlab-ci.yml", APP);
        Self { home, _dir: dir }
    }

    /// The checkout `rel` of `project` on `gitlab.example.com` with
    /// `build.yml` at the remote's default branch; that commit.
    fn checkout(&self, rel: &str, project: &str) -> String {
        let repo = Repo::init(&self.home.join(rel));
        repo.origin(&format!("https://gitlab.example.com/{project}.git"));
        let commit = repo.commit(&[("build.yml", BUILD)]);
        repo.remote_ref("main", &commit);
        repo.origin_head("refs/remotes/origin/main");
        commit
    }

    /// The global config with these top-level keys and the `sources` entry
    /// of `teama/ci-lib`, if any.
    fn global(&self, keys: &str, entry: Option<&str>) {
        let entry = entry.map_or(String::new(), |e| {
            format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{e}\"\n")
        });
        global_toml(&self.home, &format!("version = 1\n{keys}{entry}"));
    }

    /// `pin-toolkit -v --gitlab-host gitlab.example.com <flags>` in `cwd`.
    async fn run(&self, cwd: &str, flags: &[&str]) -> Run {
        let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
        let argv = [&argv, flags].concat();
        let vars = home_env(&self.home, "");
        let vars: Vec<_> = vars.iter().map(|(k, v)| (&**k, &**v)).collect();
        let server = MockServer::start().await;
        let any = Mock::given(wiremock::matchers::any());
        any.respond_with(Stub).mount(&server).await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            for host in STUB_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.into(), base);
            }
            env.base_urls.hub = Some(format!("{uri}/hub"));
            for host in STUB_GITLAB {
                let base = format!("{uri}/gitlab");
                env.base_urls.gitlab.insert(host.into(), base);
            }
        };
        let out = run_group(&self.home.join(cwd), &argv, &vars, tune).await;
        let seen = server.received_requests().await.expect("recorded");
        let all = seen
            .iter()
            .map(|r| format!("{} {}", r.method, r.url.path()));
        let mut requests: Vec<_> = all.collect();
        requests.sort();
        let gitlab = requests.iter().filter(|r| r.contains(" /gitlab/"));
        let run = Run {
            out,
            files_api: gitlab.cloned().collect(),
            requests,
            files: BTreeMap::new(),
        };
        assert_no_marker(&run);
        run
    }
}

/// The image row of the run file `ci` when the include is not read.
fn unread_row(ci: &str, local: &str) -> String {
    let why = format!("include teama/ci-lib:build.yml is not read ({local}; api-includes = false)");
    format!("{ci}:7  gitlab-ci:image  skipped ({why})  ")
}

/// The warnings of the run, without their prefix.
fn warnings(run: &Run) -> Vec<String> {
    let all = run.out.stderr.lines();
    let found = all.filter_map(|l| l.strip_prefix("pin-toolkit: warning: "));
    found.map(str::to_owned).collect()
}

/// S32 (VD48): a `sources` path whose checkout is of another project is not
/// read, a warning; its folder is in no output (R8.3-1).
#[tokio::test]
async fn s32_wrong_origin_not_read() {
    let s = Scene::new("s32");
    s.checkout("src/other-dir", "teama/other");
    s.global("", Some("~/src/other-dir"));
    let warning = "sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib";

    let run = s.run("g/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(warnings(&run), [warning], "{stderr}");
    let row = unread_row(".gitlab-ci.yml", "no local copy");
    assert!(stdout.contains(&row), "{stdout}\n{stderr}");
    assert_eq!(run.files_api, [""; 0]);
    assert!(!format!("{stdout}{stderr}").contains("other-dir"));

    let run = s.run("g/app", &["--api-includes"]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.files_api, [ASKED], "{stderr}");
    assert!(warnings(&run).contains(&warning.to_owned()), "{stderr}");
    assert!(!format!("{stdout}{stderr}").contains("other-dir"));
}

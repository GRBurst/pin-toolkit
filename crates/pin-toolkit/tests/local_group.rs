//! V1e2a.T35–T36 (`docs/plans/v1e2a-local-sources.md`): which folders give a
//! project siblings, through the binary. The checkouts are built in process
//! (D659); one stub stands for the registries and the GitLab API and logs
//! every request. Every run calls `assert_no_marker` (§G.1b).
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

/// A scratch `$HOME`; the paths of its methods are relative to it.
struct Scene {
    home: PathBuf,
    _dir: Scratch,
    /// `CI` of the run; none by default.
    ci: &'static str,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-group-{name}"));
        Self {
            home,
            _dir: dir,
            ci: "",
        }
    }

    /// The project `rel` of the run, `project` on `gitlab.example.com`.
    fn project(&self, rel: &str, project: &str, pipeline: &str) {
        let root = self.home.join(rel);
        origin(&root, &format!("https://gitlab.example.com/{project}.git"));
        write(&root, ".gitlab-ci.yml", pipeline);
    }

    /// The checkout `rel` of `project` on `gitlab.example.com` with
    /// `build.yml` at the remote's default branch; that commit.
    fn checkout(&self, rel: &str, project: &str, build: &str) -> String {
        let repo = Repo::init(&self.home.join(rel));
        repo.origin(&format!("https://gitlab.example.com/{project}.git"));
        let commit = repo.commit(&[("build.yml", build)]);
        repo.remote_ref("main", &commit);
        repo.origin_head("refs/remotes/origin/main");
        commit
    }

    /// `pin-toolkit -v --gitlab-host gitlab.example.com <flags>` in `cwd`.
    async fn run(&self, cwd: &str, flags: &[&str]) -> Run {
        let argv = ["pin-toolkit", "-v", "--gitlab-host", "gitlab.example.com"];
        let argv = [&argv, flags].concat();
        let vars = home_env(&self.home, self.ci);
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
        let files_api = requests.iter().filter(|r| r.contains("/repository/files/"));
        let run = Run {
            out,
            files_api: files_api.cloned().collect(),
            requests,
            files: BTreeMap::new(),
        };
        assert_no_marker(&run);
        // Tests run many servers in one task; `MockServer`'s drop blocks on
        // its state lock, which an exhausted tokio budget never grants.
        tokio::task::yield_now().await;
        run
    }
}

/// The notes on includes read from a copy.
fn read_notes(run: &Run) -> Vec<String> {
    let all = run.out.stderr.lines();
    let found = all.filter(|l| l.contains(" is read from "));
    found.map(str::to_owned).collect()
}

/// The note on `label` read from `from` at the remote's default branch.
fn read_note(label: &str, from: &str, commit: &str) -> String {
    format!(
        "pin-toolkit: note: include {label} is read from {from} at \
         refs/remotes/origin/HEAD ({commit})"
    )
}

/// S21's row when the library was read.
const S21_ROW: &str = ".gitlab-ci.yml:5  gitlab-ci:image  skipped ($TAG is also used at \
                       teama/ci-lib:build.yml:7 (script))  1.0 -> -  # \
                       registry.example.com/teama/app:1.0  ($TAG used at .gitlab-ci.yml:7)\n";

/// S33 (VD39 (3), M1): S21's folder is a trusted group and the run is inside
/// `app` only: `lib` is a sibling from the group folder, and GitLab is not
/// asked. A named config (D537) changes nothing.
#[tokio::test]
async fn s33_sibling_from_group_folder() {
    let s = Scene::new("s33");
    s.project("g/app", "teama/app", APP);
    let commit = s.checkout("g/lib", "teama/ci-lib", BUILD);
    global_toml(&s.home, "version = 1\ntrusted-groups = [\"~/g\"]\n");
    write(&s.home, "named.toml", "version = 1\n");
    let named = s.home.join("named.toml");
    let named = named.to_str().unwrap();
    let note = read_note("teama/ci-lib:build.yml", "the local copy ../lib", &commit);

    for flags in [
        &[][..],
        &["--config", named],
        &["--api-includes"],
        &["--config", named, "--api-includes"],
    ] {
        let run = s.run("g/app", flags).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        assert!(stdout.contains(S21_ROW), "{flags:?}: {stdout}\n{stderr}");
        assert_eq!(read_notes(&run), [note.as_str()], "{flags:?}: {stderr}");
        assert_eq!(run.files_api, [""; 0], "{flags:?}");
    }
}

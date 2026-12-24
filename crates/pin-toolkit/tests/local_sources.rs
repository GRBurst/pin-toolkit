//! V1e2a.T21b–T23 (`docs/plans/v1e2a-local-sources.md` §E, §G.1): includes of
//! other projects read from local checkouts, through the binary. The checkouts
//! are built in process (D659); one stub stands for the registries and the
//! GitLab API and logs every request. Every run calls `assert_no_marker`
//! (§G.1b).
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

/// The marker rides in a value no lookup sends.
const UNUSED: &str = "variables:\n  UNUSED: \"glpat-secret::never-sent\"\n";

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

/// A scratch `$HOME` with the group folder `g/`; the paths of its methods
/// are relative to it.
struct Scene {
    home: PathBuf,
    _dir: Scratch,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-sources-{name}"));
        std::fs::create_dir_all(home.join("g")).unwrap();
        Self { home, _dir: dir }
    }

    /// The checkout `rel` of `project` on `gitlab.example.com` with `files`
    /// at the remote's default branch, not in its working tree; that commit.
    fn checkout(&self, rel: &str, project: &str, files: &[(&str, &str)]) -> (Repo, String) {
        let repo = Repo::init(&self.home.join(rel));
        repo.origin(&format!("https://gitlab.example.com/{project}.git"));
        let commit = repo.commit(files);
        repo.remote_ref("main", &commit);
        repo.origin_head("refs/remotes/origin/main");
        (repo, commit)
    }

    /// The project `rel` of the run, `project` on `gitlab.example.com`.
    fn project(&self, rel: &str, project: &str, files: &[(&str, &str)]) {
        let root = self.home.join(rel);
        origin(&root, &format!("https://gitlab.example.com/{project}.git"));
        for (file, text) in files {
            write(&root, file, text);
        }
    }

    /// The global config, with `g/` a trusted group.
    fn trust_group(&self, more: &str) {
        let text = format!("version = 1\ntrusted-groups = [\"~/g\"]\n{more}");
        global_toml(&self.home, &text);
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

/// `- project: teama/ci-lib` with `file`.
fn include(file: &str) -> String {
    format!("  - project: teama/ci-lib\n    file: {file}\n")
}

/// D695 (D513, D653): local reads take slots, so a run without a switch can
/// reach the limit; an include past it says so, not that a switch is off.
#[tokio::test]
async fn limit_reached_by_local_reads_is_the_reason() {
    let s = Scene::new("limit");
    let names: Vec<_> = (1..=151).map(|i| format!("f{i:03}.yml")).collect();
    let tree: Vec<_> = names.iter().map(|n| (n.as_str(), UNUSED)).collect();
    s.checkout("g/lib", "teama/ci-lib", &tree);
    let all: String = names[..150].iter().map(|n| include(n)).collect();
    let app = |includes: &str| {
        let image = "registry.example.com/teama/app:$TAG";
        format!("include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: {image}\n")
    };
    let (first, second) = (app(&all), app(&include("f151.yml")));
    let files = [
        (".gitlab-ci.yml", first.as_str()),
        ("second.gitlab-ci.yml", second.as_str()),
    ];
    s.project("g/app", "teama/app", &files);
    s.trust_group("");
    let run = s.run("g/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let warning = "include limit 150 reached: 1 include(s) not read, first teama/ci-lib:f151.yml";
    assert!(stderr.contains(warning), "{stderr}");
    let why = "include teama/ci-lib:f151.yml could not be read (include limit 150 reached)";
    assert!(stdout.contains(why), "{stdout}\n{stderr}");
    assert!(!stdout.contains("api-includes = false"), "{stdout}");
    assert_eq!(run.files_api, [""; 0]);
}

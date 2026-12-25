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

/// An app whose libraries `teama/l1`, … each read a variable of their own,
/// which the app defines and uses in an image.
fn app_of(libs: usize) -> String {
    let of = |f: fn(usize) -> String| (1..=libs).map(f).collect::<String>();
    let includes = of(|i| format!("  - project: teama/l{i}\n    file: build.yml\n"));
    let vars = of(|i| format!("  TAG{i}: \"1.0\"\n"));
    let jobs = of(|i| format!("app{i}:\n  image: registry.example.com/teama/app{i}:$TAG{i}\n"));
    format!("include:\n{includes}variables:\n{vars}{jobs}")
}

/// Checks out `teama/l<i>` at `rel`; its commit.
fn library(s: &Scene, rel: &str, i: usize) -> String {
    let build = format!("lib{i}:\n  script:\n    - echo $TAG{i}\n");
    s.checkout(rel, &format!("teama/l{i}"), &build)
}

/// The reason of the image of `app<i>` when its library was read, or not.
fn read_reason(i: usize) -> String {
    format!("$TAG{i} is also used at teama/l{i}:build.yml:3 (script)")
}

fn unread_reason(i: usize) -> String {
    format!("include teama/l{i}:build.yml is not read (no local copy; api-includes = false)")
}

/// D606, D609: of a chain of nested folders only the listed ones give
/// siblings: `g` and `g/x/sub` are listed, `g/x` between them is not.
#[tokio::test]
async fn only_listed_folders_children() {
    let s = Scene::new("listed");
    s.project("g/x/sub/app", "teama/app", &app_of(3));
    let outer = library(&s, "g/one", 1);
    let inner = library(&s, "g/x/sub/two", 2);
    library(&s, "g/x/three", 3);
    global_toml(
        &s.home,
        "version = 1\ntrusted-groups = [\"~/g\", \"~/g/x/sub\"]\n",
    );

    let run = s.run("g/x/sub/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    // Every image is skipped for the one include that no copy gives, which
    // could define its tag; the two before it were read.
    let reason = unread_reason(3);
    assert!(stdout.contains(&reason), "{stdout}\n{stderr}");
    let notes = [
        read_note("teama/l1:build.yml", "the local copy ../../../one", &outer),
        read_note("teama/l2:build.yml", "the local copy ../two", &inner),
    ];
    assert_eq!(read_notes(&run), notes, "{stderr}");
    assert_eq!(run.files_api, [""; 0]);
}

/// D606: a checkout two levels below a listed folder is no sibling.
#[tokio::test]
async fn grandchild_not_sibling() {
    let s = Scene::new("grandchild");
    s.project("g/app", "teama/app", &app_of(1));
    library(&s, "g/d/l1", 1);
    global_toml(&s.home, "version = 1\ntrusted-groups = [\"~/g\"]\n");

    let run = s.run("g/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let reason = unread_reason(1);
    assert!(stdout.contains(&reason), "{stdout}\n{stderr}");
    assert_eq!(read_notes(&run), [""; 0]);
    assert_eq!(run.files_api, [""; 0]);
}

/// PD33, PD44: in CI, `trusted-groups` of a named global config gives no
/// siblings without `group-config-in-ci`; its `sources` path is still read.
#[tokio::test]
async fn ci_no_group_siblings() {
    let mut s = Scene::new("ci");
    s.ci = "true";
    s.project("g/app", "teama/app", &app_of(2));
    let sibling = library(&s, "g/l1", 1);
    let mapped = library(&s, "src/l2", 2);
    let global = s.home.join("global.toml");
    let named = |more: &str| {
        let text = format!(
            "version = 1\ntrusted-groups = [\"~/g\"]\n{more}[plugins.gitlab-ci.sources]\n\
             \"teama/l2\" = \"~/src/l2\"\n"
        );
        write(&s.home, "global.toml", &text);
    };
    let flags = ["--global-config", global.to_str().unwrap()];
    let entry = "sources entry teama/l2 (global config)";
    let mapped = read_note("teama/l2:build.yml", entry, &mapped);

    named("");
    let run = s.run("g/app", &flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let reason = unread_reason(1);
    assert!(stdout.contains(&reason), "{stdout}\n{stderr}");
    assert_eq!(read_notes(&run), [mapped.as_str()], "{stderr}");
    assert_eq!(run.files_api, [""; 0]);

    // The folder and the sibling would serve: with the opt-in they do.
    named("group-config-in-ci = true\n");
    let run = s.run("g/app", &flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    for i in [1, 2] {
        let reason = read_reason(i);
        assert!(stdout.contains(&reason), "{stdout}\n{stderr}");
    }
    let sibling = read_note("teama/l1:build.yml", "the local copy ../l1", &sibling);
    assert_eq!(read_notes(&run), [sibling, mapped], "{stderr}");
}

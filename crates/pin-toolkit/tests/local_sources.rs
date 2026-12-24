//! V1e2a.T21b–T23 (`docs/plans/v1e2a-local-sources.md` §E, §G.1): includes of
//! other projects read from local checkouts, through the binary. The checkouts
//! are built in process (D659); one stub stands for the registries and the
//! GitLab API and logs every request. Every run calls `assert_no_marker`
//! (§G.1b).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_core::run::ResolverEnv;
use pin_core::test_support::repo::Repo;
use pin_toolkit::config::Owner;
use support::{
    Run, STUB_GITLAB, STUB_HOSTS, Scratch, assert_no_marker, digest_of, global_toml, home_env,
    home_tree, origin, run_group, run_group_seamed, write,
};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// S21's pipeline: the app defines `TAG`, `build.yml` of `teama/ci-lib`
/// reads it.
const APP: &str = include_str!("fixtures/follow-api/.gitlab-ci.yml");
const BUILD: &str = include_str!("fixtures/follow-api/gitlab/teama/ci-lib/build.yml");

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
    /// Whose each file is; the user's own by default.
    owner: Option<fn(&Path) -> Owner>,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-sources-{name}"));
        std::fs::create_dir_all(home.join("g")).unwrap();
        Self {
            home,
            _dir: dir,
            owner: None,
        }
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

/// S21's row of the run file `ci`.
fn s21_row(ci: &str) -> String {
    let reader = "$TAG is also used at teama/ci-lib:build.yml:7 (script)";
    let image = "registry.example.com/teama/app:1.0";
    format!(
        "{ci}:5  gitlab-ci:image  skipped ({reader})  1.0 -> -  # {image}  ($TAG used at {ci}:7)\n"
    )
}

/// D655's note: `include <label> is read from <from> at …`.
fn read_note(label: &str, from: &str, commit: &str) -> String {
    let at = format!("at refs/remotes/origin/HEAD ({commit})");
    format!("pin-toolkit: note: include {label} is read from {from} {at}\n")
}

/// The stderr lines about includes read from a copy.
fn read_notes(run: &Run) -> String {
    let all = run.out.stderr.split_inclusive('\n');
    all.filter(|l| l.contains(" is read from ")).collect()
}

/// `app` with S21's pipeline, and its library `lib`: another project of the
/// run whose working tree has a `build.yml` that does not read `$TAG`.
fn s21(name: &str) -> (Scene, String) {
    let s = Scene::new(name);
    s.project("g/app", "teama/app", &[(".gitlab-ci.yml", APP)]);
    let (lib, commit) = s.checkout("g/lib", "teama/ci-lib", &[("build.yml", BUILD)]);
    lib.working_file("build.yml", "edited:\n  script: [make]\n");
    lib.working_file(".gitlab-ci.yml", "check:\n  script: [make]\n");
    (s, commit)
}

/// S21 (VD39 (2), D651), with these flags: the include of `app` is read from
/// `lib`, a repository of the run, at its remote's default branch; GitLab is
/// not asked.
async fn s21_run(name: &str, flags: &[&str]) {
    let (s, commit) = s21(name);
    let run = s.run("g", flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert_eq!(run.out.code, 0, "{stderr}");
    assert_eq!(run.files_api, [""; 0]);
    assert!(stdout.contains(&s21_row("app/.gitlab-ci.yml")), "{stdout}");
    let note = read_note("teama/ci-lib:build.yml", "the local copy lib", &commit);
    assert_eq!(read_notes(&run), note, "{stderr}");
}

#[tokio::test]
async fn s21_group_follow() {
    s21_run("s21", &[]).await;
}

#[tokio::test]
async fn s21_with_api_includes_still_local() {
    s21_run("s21-api", &["--api-includes"]).await;
}

/// S21's scene with the library outside the group folder, and a global
/// `sources` entry for it with this path.
fn mapped(name: &str, path: &str) -> (Scene, String) {
    let s = Scene::new(name);
    s.project("g/app", "teama/app", &[(".gitlab-ci.yml", APP)]);
    let (_, commit) = s.checkout("src/lib-dir", "teama/ci-lib", &[("build.yml", BUILD)]);
    let entry = format!("[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{path}\"\n");
    global_toml(&s.home, &format!("version = 1\n{entry}"));
    (s, commit)
}

/// D649: a `sources` path below `~/`, and one relative to the folder of the
/// global file, whatever the cwd; the note names the entry, no output its
/// folder (R8.3-1).
#[tokio::test]
async fn sources_paths_from_home_and_config_folder() {
    for (name, path) in [
        ("tilde", "~/src/lib-dir"),
        ("relative", "../../src/lib-dir"),
    ] {
        let (s, commit) = mapped(name, path);
        for (cwd, ci) in [("g/app", ".gitlab-ci.yml"), ("g", "app/.gitlab-ci.yml")] {
            let run = s.run(cwd, &[]).await;
            let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
            assert!(stdout.contains(&s21_row(ci)), "{stdout}\n{stderr}");
            let from = "sources entry teama/ci-lib (global config)";
            let note = read_note("teama/ci-lib:build.yml", from, &commit);
            assert_eq!(read_notes(&run), note, "{stderr}");
            assert!(!format!("{stdout}{stderr}").contains("lib-dir"));
            assert_eq!(run.files_api, [""; 0]);
        }
    }
}

/// Another user owns `g/lib`.
fn lib_is_foreign(path: &Path) -> Owner {
    if path.components().any(|c| c.as_os_str() == "lib") {
        Owner::Other
    } else {
        Owner::CurrentUser
    }
}

/// D648, D606: another user's checkout is read as a direct child of a listed
/// `trusted-groups` folder; as a repository of the run it is not, a warning.
#[tokio::test]
async fn foreign_child_of_listed_folder_read() {
    let (mut s, commit) = s21("foreign");
    s.owner = Some(lib_is_foreign);
    let foreign = "local copy lib is owned by another user";
    let run = s.run("g", &[]).await;
    let warning = format!("pin-toolkit: warning: {foreign}; it is not read\n");
    assert!(run.out.stderr.contains(&warning), "{}", run.out.stderr);
    let why = format!("({foreign}; api-includes = false)");
    assert!(run.out.stdout.contains(&why), "{}", run.out.stdout);
    assert_eq!(read_notes(&run), "");

    s.trust_group("");
    for (cwd, ci, lib) in [
        ("g/app", ".gitlab-ci.yml", "../lib"),
        ("g", "app/.gitlab-ci.yml", "lib"),
    ] {
        let run = s.run(cwd, &[]).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        assert!(stdout.contains(&s21_row(ci)), "{stdout}\n{stderr}");
        let from = format!("the local copy {lib}");
        let note = read_note("teama/ci-lib:build.yml", &from, &commit);
        assert_eq!(read_notes(&run), note, "{stderr}");
        assert!(!stderr.contains("another user"), "{stderr}");
    }
}

/// The scene of an app whose library includes a file of its own with a
/// hostile name, one of another project and one that neither has; `lib` and
/// `shared` are found in the trusted group.
fn nested(name: &str) -> (Scene, [String; 2]) {
    let s = Scene::new(name);
    s.project("g/app", "teama/app", &[(".gitlab-ci.yml", APP)]);
    let build = "include:\n  - local: \"/own\\e[31m.yml\"\n  - project: teama/shared\n    \
                 file: [all.yml, gone.yml]\n";
    let own = "own:\n  script:\n    - echo $TAG\n";
    let tree = [("build.yml", build), ("own\u{1b}[31m.yml", own)];
    let (_, lib) = s.checkout("g/lib", "teama/ci-lib", &tree);
    let (_, shared) = s.checkout("g/shared", "teama/shared", &[("all.yml", UNUSED)]);
    s.trust_group("");
    (s, [lib, shared])
}

/// D652, D655, VD62: what a file of a local copy includes is read from the
/// same copy or its project's own; the notes name each, escaped, since the
/// label is a followed file's text. Only what no copy has is asked of GitLab.
#[tokio::test]
async fn nested_includes_read_and_noted() {
    let (s, [lib, shared]) = nested("nested");
    let gone = "GET /gitlab/projects/teama%2Fshared/repository/files/gone.yml/raw";
    for (flags, asked, why) in [
        (
            &[][..],
            &[][..],
            "is not read (local copy ../shared has no file gone.yml at \
             refs/remotes/origin/HEAD; api-includes = false)",
        ),
        (&["--api-includes"], &[gone], "could not be read (HTTP 404"),
    ] {
        let run = s.run("g/app", flags).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        let from = |dir: &str| format!("the local copy ../{dir}");
        let notes = [
            read_note("teama/ci-lib:build.yml", &from("lib"), &lib),
            read_note(r"teama/ci-lib:own\u{1b}[31m.yml", &from("lib"), &lib),
            read_note("teama/shared:all.yml", &from("shared"), &shared),
        ];
        assert_eq!(read_notes(&run), notes.concat(), "{stderr}");
        assert!(!format!("{stdout}{stderr}").contains('\u{1b}'), "{stderr}");
        let why = format!("include teama/shared:gone.yml {why}");
        assert!(stdout.contains(&why), "{stdout}\n{stderr}");
        assert_eq!(run.files_api, asked);
    }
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

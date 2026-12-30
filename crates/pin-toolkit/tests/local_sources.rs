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
    /// `CI` of the run; none by default.
    ci: &'static str,
}

impl Scene {
    fn new(name: &str) -> Self {
        let (dir, home) = home_tree(&format!("local-sources-{name}"));
        std::fs::create_dir_all(home.join("g")).unwrap();
        Self {
            home,
            _dir: dir,
            owner: None,
            ci: "",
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
        // Never read: it could name other files than the commit.
        std::fs::write(repo.git_dir().join("index"), "not an index").unwrap();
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

/// Checkpoint 1, L2 (D640): the listed folders are looked through only for a
/// project that follows includes.
#[tokio::test]
async fn group_folder_not_scanned_without_follow() {
    let s = Scene::new("no-scan");
    s.project("g/app", "teama/app", &[(".gitlab-ci.yml", APP)]);
    let chart = [
        ("Chart.yaml", "apiVersion: v2\nname: c\n"),
        ("values.yaml", "a: 1\n"),
    ];
    s.project("g/chart", "teama/chart", &chart);
    for n in 0..2048 {
        std::fs::write(s.home.join(format!("g/f{n}")), "").unwrap();
    }
    s.trust_group("");
    for (cwd, flags, scanned) in [
        ("g/app", &[][..], true),
        ("g/app", &["--no-follow"], false),
        ("g/chart", &[], false),
    ] {
        let run = s.run(cwd, flags).await;
        let stderr = &run.out.stderr;
        assert_eq!(
            stderr.contains("has more than 2048 entries"),
            scanned,
            "{cwd} {flags:?} {stderr}"
        );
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

/// Checkpoint 1, N1 (D648, D665): the user's own checkout whose git files
/// name another git dir cannot be opened; it is not another user's.
#[tokio::test]
async fn own_unreadable_checkout_is_not_foreign() {
    let (s, _) = s21("own-commondir");
    let commondir = s.home.join("g/lib/.git/commondir");
    std::fs::write(commondir, "../../app/.git\n").unwrap();
    let run = s.run("g", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert!(!stderr.contains("another user"), "{stderr}");
    let why = "(local copy lib cannot be opened; api-includes = false)";
    assert!(stdout.contains(why), "{stdout}");
}

/// PD33, D606: in CI a `trusted-groups` folder counts only with
/// `group-config-in-ci`; without it the checkout of another user in one is as
/// foreign as anywhere, also under a named global config.
#[tokio::test]
async fn ci_foreign_child_not_read_without_opt_in() {
    let (mut s, commit) = s21("ci-foreign");
    s.owner = Some(lib_is_foreign);
    s.ci = "true";
    let global = s.home.join(".config/pin-toolkit/config.toml");
    let flags = ["--global-config", global.to_str().unwrap()];
    let foreign = "local copy lib is owned by another user";
    let warning = format!("pin-toolkit: warning: {foreign}; it is not read\n");

    s.trust_group("");
    let run = s.run("g", &flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert!(stderr.contains(&warning), "{stderr}");
    let why = format!("({foreign}; api-includes = false)");
    assert!(stdout.contains(&why), "{stdout}");
    assert_eq!(read_notes(&run), "");

    s.trust_group("group-config-in-ci = true\n");
    let run = s.run("g", &flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert!(stdout.contains(&s21_row("app/.gitlab-ci.yml")), "{stdout}");
    let note = read_note("teama/ci-lib:build.yml", "the local copy lib", &commit);
    assert_eq!(read_notes(&run), note, "{stderr}");
    assert!(!stderr.contains("another user"), "{stderr}");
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
/// same copy or its project's own. Only the run file's include is noted: a
/// nested label is a followed file's text. Only what no copy has is asked of
/// GitLab.
#[tokio::test]
async fn nested_includes_read_and_noted() {
    let (s, [lib, _]) = nested("nested");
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
        let note = read_note("teama/ci-lib:build.yml", "the local copy ../lib", &lib);
        assert_eq!(read_notes(&run), note, "{stderr}");
        assert!(!format!("{stdout}{stderr}").contains("[31m"), "{stderr}");
        let why = format!("include teama/shared:gone.yml {why}");
        assert!(stdout.contains(&why), "{stdout}\n{stderr}");
        assert_eq!(run.files_api, asked);
    }
}

/// Security review 1, M3 (D698): the names a followed file writes are cut in
/// every line that has them, below the limit of an address and over it.
#[tokio::test]
async fn long_nested_names_cut_in_every_line() {
    for (len, body) in [(900, "x: 1\n"), (900, "x: [\n"), (100_000, "x: 1\n")] {
        let s = Scene::new(&format!("long-{len}-{}", body.len()));
        s.project("g/app", "teama/app", &[(".gitlab-ci.yml", APP)]);
        let names: Vec<String> = (0..9)
            .map(|i| format!("{}{i}.yml", "n".repeat(len)))
            .collect();
        let locals = names.iter().map(|n| format!("  - local: \"/{n}\"\n"));
        let build = String::from("include:\n") + &locals.collect::<String>();
        let mut tree = vec![("build.yml", build.as_str())];
        tree.extend(names.iter().map(|n| (n.as_str(), body)));
        s.checkout("g/lib", "teama/ci-lib", &tree);
        s.trust_group("");
        for flags in [&[][..], &["--json"]] {
            let run = s.run("g/app", flags).await;
            // An include that is read has no note (D655 rev. 2).
            let shown = run.out.stderr.contains("nnn…");
            assert_eq!(shown, (len, body) != (900, "x: 1\n"), "{}", run.out.stderr);
            let json: serde_json::Value = match flags {
                [] => serde_json::Value::Null,
                _ => serde_json::from_str(&run.out.stdout).expect("JSON"),
            };
            let warnings = json["warnings"].as_array().cloned().unwrap_or_default();
            let warned = !flags.is_empty() && body.ends_with("[\n");
            assert_eq!(!warnings.is_empty(), warned, "{len} {flags:?} {json}");
            let messages = warnings.iter().map(ToString::to_string);
            let lines = run.out.stderr.lines().map(str::to_owned);
            for line in lines.chain(messages) {
                assert!(line.len() < 1024, "{len} {flags:?}: {} bytes", line.len());
            }
        }
    }
}

/// The app of S21 with these includes, line for line.
fn app(includes: &str) -> String {
    let image = "registry.example.com/teama/app:$TAG";
    format!("include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: {image}\n")
}

/// A project with 151 includes in two pipelines, all in `lib`.
fn past_limit(name: &str) -> Scene {
    let s = Scene::new(name);
    let names: Vec<_> = (1..=151).map(|i| format!("f{i:03}.yml")).collect();
    let tree: Vec<_> = names.iter().map(|n| (n.as_str(), UNUSED)).collect();
    s.checkout("g/lib", "teama/ci-lib", &tree);
    let all: String = names[..150].iter().map(|n| include(n)).collect();
    let (first, second) = (app(&all), app(&include("f151.yml")));
    let files = [
        (".gitlab-ci.yml", first.as_str()),
        ("second.gitlab-ci.yml", second.as_str()),
    ];
    s.project("g/app", "teama/app", &files);
    s.trust_group("");
    s
}

/// D695 (D513, D653): local reads take slots, so a run without a switch can
/// reach the limit; an include past it says so, not that a switch is off.
#[tokio::test]
async fn limit_reached_by_local_reads_is_the_reason() {
    let run = past_limit("limit").run("g/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let warning = "include limit 150 reached: 1 include(s) not read, first teama/ci-lib:f151.yml";
    assert!(stderr.contains(warning), "{stderr}");
    let why = "include teama/ci-lib:f151.yml could not be read (include limit 150 reached)";
    assert!(stdout.contains(why), "{stdout}\n{stderr}");
    assert!(!stdout.contains("api-includes = false"), "{stdout}");
    assert_eq!(run.files_api, [""; 0]);
}

// Properties (V §10).

/// An app whose image is defined in its library only; the library's working
/// tree is what was committed.
fn defined_in_library(name: &str) -> Scene {
    let s = Scene::new(name);
    let vars = format!("{UNUSED}  IMG: registry.example.com/teama/tool:1.0\n");
    let text = format!("include:\n{}job:\n  image: $IMG\n", include("vars.yml"));
    s.project("g/app", "teama/app", &[(".gitlab-ci.yml", &text)]);
    let (lib, _) = s.checkout("g/lib", "teama/ci-lib", &[("vars.yml", &vars)]);
    lib.working_file("vars.yml", &vars);
    s.trust_group("");
    s
}

/// S21 with `g/` trusted, so that `lib` is found from inside `app`, too.
fn s21_trusted(name: &str) -> Scene {
    let (s, _) = s21(name);
    s.trust_group("");
    s
}

fn s21_foreign(name: &str) -> Scene {
    Scene {
        owner: Some(lib_is_foreign),
        ..s21_trusted(name)
    }
}

/// Builds a scene in a folder of this name.
type Build = fn(&str) -> Scene;

/// Every scene of this file in which the library is found from the group
/// folder and from inside the app.
const SCENES: [(&str, Build); 7] = [
    ("s21", s21_trusted),
    ("foreign", s21_foreign),
    ("tilde", |name| mapped(name, "~/src/lib-dir").0),
    ("relative", |name| mapped(name, "../../src/lib-dir").0),
    ("nested", |name| nested(name).0),
    ("defined", defined_in_library),
    ("limit", past_limit),
];

const FOLDERS: [&str; 2] = ["g", "g/app"];

/// S63, VD66: in every scene a run without a switch reads the library and
/// asks nothing of GitLab.
#[tokio::test]
async fn local_default_no_request() {
    for (name, scene) in SCENES {
        for cwd in FOLDERS {
            let run = scene(&format!("offline-{name}")).run(cwd, &[]).await;
            let stderr = &run.out.stderr;
            assert_ne!(read_notes(&run), "", "{name} in {cwd}: {stderr}");
            assert_eq!(run.files_api, [""; 0], "{name} in {cwd}");
        }
    }
}

/// The files below `dir`, `.git` included, with their bytes.
fn bytes(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            bytes(&path, into);
        } else {
            let read = std::fs::read(&path).unwrap();
            into.insert(path, read);
        }
    }
}

/// VD57, V §10 (`group-follow`): whatever a run writes to the app, no
/// checkout it reads changes: not the working tree, the index, the refs or
/// the objects, and no file is added.
#[tokio::test]
async fn local_checkouts_bytes_unchanged() {
    let mut app_written = 0;
    for (name, scene) in SCENES {
        for cwd in FOLDERS {
            for flags in [&[][..], &["--update"], &["--update", "--api-includes"]] {
                let s = scene(&format!("bytes-{name}"));
                let all = || {
                    let (mut app, mut rest) = (BTreeMap::new(), BTreeMap::new());
                    bytes(&s.home.join("g/app"), &mut app);
                    for dir in ["g", "src"].map(|d| s.home.join(d)) {
                        if dir.is_dir() {
                            bytes(&dir, &mut rest);
                        }
                    }
                    rest.retain(|path, _| !app.contains_key(path));
                    (app, rest)
                };
                let (app, checkouts) = all();
                let run = s.run(cwd, flags).await;
                assert_ne!(read_notes(&run), "", "{name} in {cwd}");
                let (app_after, after) = all();
                assert!(after == checkouts, "{name} in {cwd} with {flags:?}");
                let is_ref = |p: &PathBuf| p.ends_with(".git/refs/remotes/origin/main");
                assert!(checkouts.keys().any(is_ref), "{name}");
                app_written += usize::from(app_after != app);
            }
        }
    }
    assert!(app_written > 0, "the runs do write");
}

/// VD43: the names of the repositories in a group folder, and so the order
/// in which they are found and run, change nothing: equal text and JSON.
#[tokio::test]
async fn local_group_order_independent() {
    // `app` is second of the four.
    let names = ["a", "lib", "z"];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let next = |project: &str| format!("include:\n  - project: {project}\n    file: x.yml\n");
    let reader = "read:\n  script:\n    - echo $TAG\n";
    let trees = [
        ("teama/ci-lib", next("teama/shared")),
        ("teama/shared", next("teama/tools")),
        ("teama/tools", format!("{UNUSED}{reader}")),
    ];
    for (cwd, trusted) in [("g", false), ("g/app", true)] {
        for format in [&[][..], &["--json"]] {
            let mut seen = Vec::new();
            for order in orders {
                let s = Scene::new("order");
                let text = app(&include("x.yml"));
                s.project("g/app", "teama/app", &[(".gitlab-ci.yml", &text)]);
                for ((project, text), at) in trees.iter().zip(order) {
                    let rel = format!("g/{}", names[at]);
                    let (repo, _) = s.checkout(&rel, project, &[("x.yml", text)]);
                    repo.working_file(".gitlab-ci.yml", "check:\n  script: [make]\n");
                }
                if trusted {
                    s.trust_group("");
                }
                let run = s.run(cwd, format).await;
                assert_eq!(run.files_api, [""; 0]);
                seen.push((read_notes(&run).lines().count(), run.out.stdout));
            }
            for (order, got) in orders.iter().zip(&seen) {
                assert_eq!(got, &seen[0], "{order:?} in {cwd}");
            }
            let (reads, stdout) = &seen[0];
            let why = "$TAG is also used at teama/tools:x.yml:";
            assert!(*reads == 1 && stdout.contains(why), "{reads}: {stdout}");
        }
    }
}

/// P5 (PT-P5; S33's shape): the app's rows are the same from the group
/// folder and from inside the app, but for how paths are shown.
#[tokio::test]
async fn p5_group_folder_equals_inside_app() {
    let rows = |json: &str| {
        let report: serde_json::Value = serde_json::from_str(json).expect("JSON");
        report["results"].as_array().expect("rows").clone()
    };
    for (name, scene) in SCENES {
        let run = async |cwd| {
            let run = scene(&format!("p5-{name}")).run(cwd, &["--json"]).await;
            run.out.stdout
        };
        let (group, inside) = (run("g").await, run("g/app").await);
        assert!(group.contains("\"app/.gitlab-ci.yml"), "{name}: {group}");
        let group = group.replace("app/.gitlab-ci.yml", ".gitlab-ci.yml");
        let group = rows(&group.replace("app/second", "second"));
        assert!(!group.is_empty(), "{name}");
        let inside = rows(&inside.replace("local copy ../", "local copy "));
        assert_eq!(group, inside, "{name}");
    }
}

//! V1e2a.T32–T34 (`docs/plans/v1e2a-local-sources.md`): the file host of a
//! file read from a local copy, the leak guard and the texts over such files,
//! and hostile folders, through the binary. The checkouts are built in process
//! (D659); one stub stands for the registries (`/h/{host}`) and the GitLab
//! hosts (`/gl/{host}`) and logs every request.
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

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

// ---------------------------------------------------------------------------
// T33: guard and texts through local reads (VD47, VD62, R8.3-1, D654)
// ---------------------------------------------------------------------------

/// The output modes (VD47, VD62).
const MODES: [&[&str]; 6] = [
    &[],
    &["-v"],
    &["--debug"],
    &["--json"],
    &["--check"],
    &["--update"],
];

/// The run files (`run`) or the followed files of `sources-a2-markers`.
fn markers(run: bool) -> Vec<(String, String)> {
    fn walk(dir: &Path, base: &Path, into: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, into);
            } else {
                let rel = path.strip_prefix(base).unwrap().display().to_string();
                into.push((rel, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sources-a2-markers");
    let base = if run {
        root.clone()
    } else {
        root.join("gitlab/teama/ci-lib")
    };
    let mut all = Vec::new();
    walk(&base, &base, &mut all);
    // `boom.yml` is an HTTP error, which a copy has none of; the repository
    // config of the fixture maps a URL.
    let other = ["gitlab/", "boom.gitlab-ci.yml", ".pin-toolkit.toml"];
    all.retain(|(rel, _)| !run || !other.iter().any(|o| rel.starts_with(o)));
    all.sort();
    all
}

/// `g/app` with the run files of `sources-a2-markers`, and `g/lib`, a checkout
/// of `teama/ci-lib` that holds what they include.
fn marker_scene(name: &str) -> Scene {
    let s = Scene::new(name);
    let repo = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n";
    let mut files = markers(true);
    files.push((".pin-toolkit.toml".into(), repo.into()));
    let files: Vec<_> = files.iter().map(|(f, t)| (&**f, &**t)).collect();
    s.project("g/app", "https://gitlab.example.com/group/app.git", &files);
    let followed = markers(false);
    let followed: Vec<_> = followed.iter().map(|(f, t)| (&**f, &**t)).collect();
    s.checkout("g/lib", "teama/ci-lib", &followed);
    s.trust_group();
    s
}

/// The marker in any case or host spelling.
fn secret(text: &str) -> bool {
    text.to_ascii_lowercase().contains("glpat")
}

/// VD47, D656: what is read from a copy is followed text: markers in its
/// values, names and image hosts (`:443`, upper case, trailing dot; a nested
/// `local:`) are in no sink and in no request, in every output mode, with and
/// without `--api-includes`.
#[tokio::test]
async fn guard_local_markers_every_sink() {
    for api in [false, true] {
        for mode in MODES {
            let s = marker_scene("guard");
            let args = [mode, if api { &["--api-includes"] } else { &[] }].concat();
            let args = [&PRIMARY[..], &args].concat();
            let run = s.raw_run("g/app", &args, &[]).await;
            let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
            let what = format!("{args:?}");
            assert!(!stderr.contains("panicked"), "{what}: {stderr}");
            assert!(run.out.code <= 1, "{what}: {stderr}");
            assert_eq!(run.files_api, [""; 0], "{what}");
            // The copy was read: a row names a place in one of its files.
            let at = "teama/ci-lib:";
            let read = stdout.contains(at) || stderr.contains(at);
            assert!(read, "{what}: {stdout}\n{stderr}");
            let sent: Vec<_> = run.requests.iter().filter(|r| secret(r)).collect();
            assert!(sent.is_empty(), "{what}: {sent:?}");
            let out = [("stdout", stdout), ("stderr", stderr)];
            let written = run.files.iter().map(|(f, t)| (f.as_str(), t));
            for (sink, text) in out.into_iter().chain(written) {
                assert!(!secret(text), "{what}: {sink} holds a marker:\n{text}");
            }
        }
    }
}

/// The test above is not vacuous: with the opt-in the hosts that the copy's
/// files name are looked up.
#[tokio::test]
async fn guard_local_opt_in_sends_marker() {
    let s = marker_scene("guard-optin");
    let args = [&PRIMARY[..], &["--send-followed-text", "--check"]].concat();
    let run = s.raw_run("g/app", &args, &[]).await;
    let lookups = run.requests.iter().filter(|r| secret(r));
    assert!(lookups.count() >= 3, "{:?}", run.requests);
    assert_eq!(run.files_api, [""; 0]);
}

/// A folder name with ESC and LF, and as it must be printed.
const ODD: &str = "li\u{1b}[31m\nb";
const ODD_SHOWN: &str = "li\\u{1b}[31m\\u{a}b";

/// Every text of `json` but a project's `root`: that is the path as data,
/// which JSON itself escapes.
fn strings(json: &serde_json::Value, into: &mut Vec<String>) {
    match json {
        serde_json::Value::String(s) => into.push(s.clone()),
        serde_json::Value::Array(all) => all.iter().for_each(|v| strings(v, into)),
        serde_json::Value::Object(all) => {
            let texts = all.iter().filter(|(key, _)| *key != "root");
            texts.for_each(|(_, v)| strings(v, into));
        }
        _ => {}
    }
}

/// Another user owns the `.git` of the odd folder.
fn odd_git_is_foreign(path: &Path) -> Owner {
    if path.ends_with(Path::new(ODD).join(".git")) {
        Owner::Other
    } else {
        Owner::CurrentUser
    }
}

/// A case of [`local_dir_escaped_every_sink`].
struct Odd {
    name: &'static str,
    /// The files of the copy.
    files: &'static [(&'static str, &'static str)],
    /// Run in `g` with the copy a repository of the run, another user's.
    foreign: bool,
    reftable: bool,
    /// The text that names the folder, and the flags that print it.
    says: fn(&str) -> String,
    modes: &'static [&'static [&'static str]],
}

/// D654, D655, D648, D662: a sibling folder's name with control characters is
/// escaped in every sink that names it: the note of a read, the reason of a
/// row (text and JSON), the warning of a foreign copy and the note of an
/// unusable one.
#[tokio::test]
async fn local_dir_escaped_every_sink() {
    const HAS: &[(&str, &str)] = &[("build.yml", BUILD)];
    const LACKS: &[(&str, &str)] = &[("other.yml", BUILD)];
    let cases = [
        Odd {
            name: "read",
            files: HAS,
            foreign: false,
            reftable: false,
            says: |dir| format!("is read from the local copy ../{dir} at "),
            modes: &[
                &["-v"],
                &["-v", "--debug"],
                &["-v", "--json"],
                &["-v", "--check"],
            ],
        },
        Odd {
            name: "lacks",
            files: LACKS,
            foreign: false,
            reftable: false,
            says: |dir| format!("local copy ../{dir} has no file build.yml at "),
            modes: &MODES,
        },
        Odd {
            name: "foreign",
            files: HAS,
            foreign: true,
            reftable: false,
            says: |dir| format!("local copy {dir} is owned by another user"),
            modes: &MODES,
        },
        Odd {
            name: "reftable",
            files: HAS,
            foreign: false,
            reftable: true,
            says: |dir| format!("local copy ../{dir} uses reftable"),
            modes: &MODES,
        },
    ];
    for case in cases {
        for mode in case.modes {
            let mut s = Scene::new(&format!("odd-{}", case.name));
            s.app();
            let repo = s.checkout(&format!("g/{ODD}"), "teama/ci-lib", case.files);
            if case.reftable {
                repo.config("core.repositoryformatversion", "1");
                repo.config("extensions.refStorage", "reftable");
            }
            let cwd = if case.foreign {
                s.owner = Some(odd_git_is_foreign);
                // A repository of the run needs a file of its own.
                repo.working_file(".gitlab-ci.yml", "check:\n  script: [make]\n");
                global_toml(&s.home, "version = 1\n");
                "g"
            } else {
                s.trust_group();
                "g/app"
            };
            let run = s.primary(cwd, mode).await;
            let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
            let what = format!("{} {mode:?}", case.name);
            for text in [stdout, stderr] {
                assert!(!text.contains('\u{1b}'), "{what}: {text:?}");
                assert!(!text.contains("[31m\nb"), "{what}: {text:?}");
            }
            let mut said = vec![stdout.clone(), stderr.clone()];
            if mode.contains(&"--json") {
                let json = serde_json::from_str(stdout).expect("JSON");
                said.remove(0);
                strings(&json, &mut said);
                for text in &said {
                    assert!(!text.contains('\u{1b}'), "{what}: {text:?}");
                }
            }
            let want = (case.says)(ODD_SHOWN);
            let found = said.iter().any(|t| t.contains(&want));
            assert!(found, "{what}: want {want}\n{stdout}\n{stderr}");
        }
    }
}

/// The folder of the `sources` path of [`sources_path_dir_never_printed`].
const HIDDEN: &str = "src/hidden-dir";

/// Another user owns the `.git` of the hidden checkout.
fn hidden_git_is_foreign(path: &Path) -> Owner {
    if path.ends_with(Path::new(HIDDEN).join(".git")) {
        Owner::Other
    } else {
        Owner::CurrentUser
    }
}

/// What is wrong with the checkout of the `sources` path.
#[derive(Clone, Copy, Debug)]
enum Mapped {
    Read,
    NoFile,
    NoRef,
    OtherProject,
    Foreign,
    Reftable,
    Unopenable,
    Missing,
}

/// R8.3-1, D654: whatever becomes of a `sources` path, its folder is in no
/// output of a run and in no written file; `config show` prints it.
#[tokio::test]
async fn sources_path_dir_never_printed() {
    use Mapped::*;
    let entry = "sources entry teama/ci-lib (global config)";
    for case in [
        Read,
        NoFile,
        NoRef,
        OtherProject,
        Foreign,
        Reftable,
        Unopenable,
        Missing,
    ] {
        for mode in MODES {
            let mut s = Scene::new("hidden");
            s.app();
            let project = match case {
                OtherProject => "teama/other",
                _ => "teama/ci-lib",
            };
            if !matches!(case, Missing) {
                let file = match case {
                    NoFile => "other.yml",
                    _ => "build.yml",
                };
                let repo = s.repo(HIDDEN, project);
                let commit = repo.commit(&[(file, BUILD)]);
                match case {
                    NoRef => repo.branch("main", &commit),
                    _ => publish(&repo, &commit),
                }
                if matches!(case, Reftable) {
                    repo.config("core.repositoryformatversion", "1");
                    repo.config("extensions.refStorage", "reftable");
                }
                if matches!(case, Unopenable) {
                    let file = repo.git_dir().join("packed-refs");
                    symlink("elsewhere", file).unwrap();
                }
            }
            if matches!(case, Foreign) {
                s.owner = Some(hidden_git_is_foreign);
            }
            s.map("", &format!("~/{HIDDEN}"));
            let verbose: &[&str] = if mode == ["-v"] { &[] } else { &["-v"] };
            let args = [mode, verbose].concat();
            let run = s.primary("g/app", &args).await;
            let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
            let what = format!("{case:?} {args:?}");
            eprintln!("DBG {what}");
            let all = format!("{stdout}{stderr}");
            assert!(!all.contains("hidden-dir"), "{what}: {all}");
            // The entry was in use: the run names it.
            let named = match case {
                Read => format!("is read from {entry} at "),
                OtherProject | Missing => format!("{entry}: not a checkout of teama/ci-lib"),
                Foreign => format!("{entry}: owned by another user"),
                _ => format!("local copy of {entry} "),
            };
            assert!(all.contains(&named), "{what}: want {named}\n{all}");
            let written = run.files.iter().filter(|(f, _)| !f.starts_with(".config"));
            for (file, text) in written {
                assert!(!text.contains("hidden-dir"), "{what}: {file}: {text}");
            }
        }
    }
    let s = Scene::new("hidden-show");
    s.app();
    s.map("", &format!("~/{HIDDEN}"));
    let run = s.run("g/app", &["config", "show"], &[]).await;
    assert!(run.out.stdout.contains("hidden-dir"), "{}", run.out.stdout);
}

// ---------------------------------------------------------------------------
// T34: hostile folders (§G.2 S4, S8)
// ---------------------------------------------------------------------------

/// A run of S21's `app` does not read the include, for `local`.
async fn not_read(s: &Scene, local: &str) {
    let run = s.primary("g/app", &["-v"]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    assert!(stdout.contains(&unread_row(local)), "{stdout}\n{stderr}");
    assert_eq!(lines(&run, " is read from "), [""; 0]);
    assert_eq!(run.files_api, [""; 0]);
}

/// A run of S21's `app` reads the include from the copy `dir`.
async fn read(s: &Scene, cwd: &str, dir: &str) {
    let run = s.primary(cwd, &["-v"]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let note = format!("include teama/ci-lib:build.yml is read from the local copy {dir} at ");
    assert!(stderr.contains(&note), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("teama/ci-lib:build.yml:7 (script)"),
        "{stdout}"
    );
}

/// S4: a link in a listed folder is no child of it, wherever it points; the
/// checkout itself in its place is read.
#[tokio::test]
async fn hostile_symlink_child_skipped() {
    let s = Scene::new("link-child");
    s.app();
    s.checkout("outside/lib", "teama/ci-lib", &[("build.yml", BUILD)]);
    symlink("../outside/lib", s.home.join("g/lib")).unwrap();
    s.trust_group();
    not_read(&s, "no local copy").await;

    std::fs::remove_file(s.home.join("g/lib")).unwrap();
    std::fs::rename(s.home.join("outside/lib"), s.home.join("g/lib")).unwrap();
    read(&s, "g/app", "../lib").await;
}

/// Another user owns the git dir that `store` holds, not the link to it.
fn store_is_foreign(path: &Path) -> Owner {
    if path.components().any(|c| c.as_os_str() == "store") {
        Owner::Other
    } else {
        Owner::CurrentUser
    }
}

/// Another user owns the link `g/lib/.git`, not what it names.
fn git_link_is_foreign(path: &Path) -> Owner {
    if path.ends_with("g/lib/.git") {
        Owner::Other
    } else {
        Owner::CurrentUser
    }
}

/// S4, D182: a `.git` link is judged by its own owner: outside a listed
/// folder (a repository of the run) the user's link to another user's git dir
/// is read and another user's link is not; in a listed folder both are
/// (D648).
#[tokio::test]
async fn hostile_git_link_is_link_owner() {
    let mut s = Scene::new("git-link");
    s.app();
    let repo = s.checkout("store/lib", "teama/ci-lib", &[("build.yml", BUILD)]);
    std::fs::create_dir_all(s.home.join("g/lib")).unwrap();
    symlink("../../store/lib/.git", s.home.join("g/lib/.git")).unwrap();
    write(
        &s.home,
        "g/lib/.gitlab-ci.yml",
        "check:\n  script: [make]\n",
    );
    assert!(repo.git_dir().is_dir());
    global_toml(&s.home, "version = 1\n");

    s.owner = Some(store_is_foreign);
    read(&s, "g", "lib").await;
    s.owner = Some(git_link_is_foreign);
    let run = s.primary("g", &["-v"]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let warning = "pin-toolkit: warning: local copy lib is owned by another user; it is not read";
    let warned = lines(&run, "pin-toolkit: warning: ");
    assert_eq!(warned, [warning], "{stdout}\n{stderr}");
    assert_eq!(lines(&run, " is read from "), [""; 0]);

    s.trust_group();
    read(&s, "g/app", "../lib").await;
}

/// What `build.yml` of `teama/ci-lib` does with `$TAG`.
const READER: &str = "lib-build:\n  script:\n    - echo $TAG\n";

/// S4: a tree link is no file, also when the file it names is there: nothing
/// outside the checkout's objects is read.
#[tokio::test]
async fn hostile_tree_link_has_no_file() {
    let s = Scene::new("tree-link");
    s.app();
    let repo = s.repo("g/lib", "teama/ci-lib");
    let target = s.home.join("outside.yml");
    write(&s.home, "outside.yml", READER);
    let link = repo.blob(target.to_str().unwrap());
    let real = repo.blob(READER);
    let tree = repo.tree(&[
        ("build.yml", Mode::Link, &link),
        ("real.yml", Mode::File, &real),
    ]);
    publish(&repo, &repo.commit_tree(&tree));
    s.trust_group();
    not_read(
        &s,
        "local copy ../lib has no file build.yml at refs/remotes/origin/HEAD",
    )
    .await;
}

/// S8, D667: alternates that name each other end the lookup: the checkout
/// cannot be opened, and the run ends.
#[tokio::test]
async fn hostile_alternates_loop_bounded() {
    let s = Scene::new("alternates");
    s.app();
    let lib = s.checkout("g/lib", "teama/ci-lib", &[("build.yml", BUILD)]);
    let other = s.repo("outside/other", "teama/other");
    for (from, to) in [(&lib, &other), (&other, &lib)] {
        let objects = to.git_dir().join("objects");
        let file = "objects/info/alternates";
        write(&from.git_dir(), file, &format!("{}\n", objects.display()));
    }
    s.trust_group();
    not_read(&s, "local copy ../lib cannot be opened").await;
}

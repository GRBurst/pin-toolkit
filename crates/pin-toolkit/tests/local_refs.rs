//! V1e2a.T26–T28b (`docs/plans/v1e2a-local-sources.md`): which ref a local
//! copy is read at, unusable copies, size caps and components, through the
//! binary. The checkouts are built in process (D659); one stub stands for the
//! registries and the GitLab API and logs every request. Every run calls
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

/// The marker rides in a value no lookup sends.
const UNUSED: &str = "variables:\n  UNUSED: \"glpat-secret::never-sent\"\n";
/// A job that reads `$TAG` at line 3.
const READER: &str = "TAG_READER:\n  script:\n    - echo $TAG\n";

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
        let (dir, home) = home_tree(&format!("local-refs-{name}"));
        std::fs::create_dir_all(home.join("g")).unwrap();
        Self { home, _dir: dir }
    }

    /// An empty checkout `rel` of `project` on `gitlab.example.com`.
    fn repo(&self, rel: &str, project: &str) -> Repo {
        let repo = Repo::init(&self.home.join(rel));
        repo.origin(&format!("https://gitlab.example.com/{project}.git"));
        repo
    }

    /// The project `g/app` of the run with these pipeline files.
    fn app(&self, files: &[(&str, &str)]) {
        let root = self.home.join("g/app");
        origin(&root, "https://gitlab.example.com/teama/app.git");
        for (file, text) in files {
            write(&root, file, text);
        }
    }

    /// The global config, with `g/` a trusted group.
    fn trust_group(&self) {
        global_toml(&self.home, "version = 1\ntrusted-groups = [\"~/g\"]\n");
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
        // The Files API only: `ref: v1` of an include is a use to pin, too.
        let files_api = requests.iter().filter(|r| r.contains("/repository/files/"));
        let run = Run {
            out,
            files_api: files_api.cloned().collect(),
            requests,
            files: BTreeMap::new(),
        };
        assert_no_marker(&run);
        run
    }
}

/// An app with these include entries whose image tag is `$TAG`.
fn pipeline(includes: &str) -> String {
    let image = "registry.example.com/teama/app:$TAG";
    format!("include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: {image}\n")
}

/// `- project: <project>` at tag `v1` with `build.yml`.
fn at_v1(project: &str) -> String {
    format!("  - project: {project}\n    ref: v1\n    file: build.yml\n")
}

/// The image row of [`pipeline`] with one include of three lines.
fn skipped(ci: &str, why: &str) -> String {
    let image = "registry.example.com/teama/app:1.0";
    format!(
        "{ci}:6  gitlab-ci:image  skipped ({why})  1.0 -> -  # {image}  ($TAG used at {ci}:8)\n"
    )
}

/// The stderr lines that contain `part`.
fn lines(run: &Run, part: &str) -> Vec<String> {
    let all = run.out.stderr.lines().filter(|l| l.contains(part));
    all.map(str::to_owned).collect()
}

/// `build.yml` reads `$TAG` at tag `v1` only: not at `HEAD`, the default
/// branch or in the working tree. The tag's commit.
fn tagged(lib: &Repo) -> String {
    let c1 = lib.commit(&[("build.yml", &format!("{READER}{UNUSED}"))]);
    lib.tag("v1", &c1);
    let c2 = lib.commit(&[("build.yml", UNUSED)]);
    lib.branch("main", &c2);
    lib.remote_ref("main", &c2);
    lib.origin_head("refs/remotes/origin/main");
    lib.working_file("build.yml", UNUSED);
    c1
}

/// S31 (V §6.1): `ref: v1` is read at the tag, not from the working tree,
/// `HEAD` or the default branch; the note names the copy, the ref and the
/// commit.
#[tokio::test]
async fn s31_local_at_ref() {
    let s = Scene::new("s31");
    s.app(&[(".gitlab-ci.yml", &pipeline(&at_v1("teama/ci-lib")))]);
    let c1 = tagged(&s.repo("g/lib", "teama/ci-lib"));
    s.trust_group();
    for (cwd, ci, dir) in [
        ("g", "app/.gitlab-ci.yml", "lib"),
        ("g/app", ".gitlab-ci.yml", "../lib"),
    ] {
        let run = s.run(cwd, &[]).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        let why = "$TAG is also used at teama/ci-lib@v1:build.yml:3 (script)";
        assert!(stdout.contains(&skipped(ci, why)), "{stdout}\n{stderr}");
        let note = format!(
            "pin-toolkit: note: include teama/ci-lib@v1:build.yml is read from the local copy \
             {dir} at refs/tags/v1 ({c1})"
        );
        assert_eq!(lines(&run, " is read from "), [note], "{stderr}");
        assert_eq!(run.files_api, [""; 0]);
    }
}

/// D593: a `sources` path of a trusted group file is read, from the folder of
/// that file; the checkout is in no listed folder. No output has its folder
/// (R8.3-1).
#[tokio::test]
async fn d593_group_sources_path_read() {
    let s = Scene::new("d593");
    s.app(&[(".gitlab-ci.yml", &pipeline(&at_v1("teama/ci-lib")))]);
    let c1 = tagged(&s.repo("lib", "teama/ci-lib"));
    let entry = "[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"../lib\"\n";
    write(
        &s.home.join("g"),
        ".pin-toolkit.toml",
        &format!("version = 1\n{entry}"),
    );
    s.trust_group();
    let run = s.run("g/app", &[]).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let why = "$TAG is also used at teama/ci-lib@v1:build.yml:3 (script)";
    let row = skipped(".gitlab-ci.yml", why);
    assert!(stdout.contains(&row), "{stdout}\n{stderr}");
    let note = format!(
        "pin-toolkit: note: include teama/ci-lib@v1:build.yml is read from sources entry \
         teama/ci-lib (group config) at refs/tags/v1 ({c1})"
    );
    assert_eq!(lines(&run, " is read from "), [note], "{stderr}");
    let out = format!("{stdout}{stderr}");
    let lib = s.home.join("lib");
    assert!(!out.contains("../lib"), "{out}");
    assert!(!out.contains(lib.to_str().unwrap()), "{out}");
    assert_eq!(run.files_api, [""; 0]);
}

/// The label of [`at_v1`]`("teama/ci-lib")`.
const LABEL: &str = "teama/ci-lib@v1:build.yml";

/// How a sibling `lib` cannot serve `v1`, and what is said of it; `true`: it
/// is unusable, not only without the file.
const UNSERVING: [(&str, &str, bool); 3] = [
    ("reftable", "uses reftable", true),
    ("partial", "lacks an object (partial clone)", true),
    ("noref", "has no v1", false),
];

/// Two pipelines of `app` that include `build.yml` at `v1`, which the sibling
/// `lib`, unserving as `how` says, cannot give.
fn unserving(name: &str, how: &str) -> Scene {
    let s = Scene::new(&format!("{name}-{how}"));
    let text = pipeline(&at_v1("teama/ci-lib"));
    s.app(&[
        (".gitlab-ci.yml", &text),
        ("second.gitlab-ci.yml", &text),
    ]);
    let lib = s.repo("g/lib", "teama/ci-lib");
    let build = format!("{READER}{UNUSED}");
    let commit = lib.commit(&[("build.yml", &build)]);
    lib.branch("main", &commit);
    if how != "noref" {
        lib.tag("v1", &commit);
    }
    if how == "reftable" {
        lib.config("core.repositoryformatversion", "1");
        lib.config("extensions.refStorage", "reftable");
    }
    if how == "partial" {
        lib.remove_object(&lib.blob(&build));
        lib.config("remote.origin.promisor", "true");
    }
    s.trust_group();
    s
}

/// S42 (D643, D654): by default the reason of the skipped use names the copy
/// and why it did not serve, in the row, the note and the JSON alike.
#[tokio::test]
async fn s42_default_names_copy() {
    for (how, why, _) in UNSERVING {
        let s = unserving("s42", how);
        let run = s.run("g/app", &[]).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        let reason =
            format!("include {LABEL} is not read (local copy ../lib {why}; api-includes = false)");
        let row = format!(".gitlab-ci.yml:8  gitlab-ci:image  skipped ({reason})  ");
        assert!(stdout.contains(&row), "{how}: {stdout}\n{stderr}");
        let note = format!(".gitlab-ci.yml:6: $TAG not resolved ({reason})");
        assert!(stderr.contains(&note), "{how}: {stderr}");
        assert!(!format!("{stdout}{stderr}").contains("no local copy"));
        assert_eq!(run.files_api, [""; 0], "{how}");

        let run = s.run("g/app", &["--json"]).await;
        let report: serde_json::Value = serde_json::from_str(&run.out.stdout).expect("JSON");
        let rows = report["results"].as_array().expect("rows");
        let images = rows.iter().filter(|r| r["kind"] == "image");
        let reasons: Vec<_> = images.map(|r| r["reason"].as_str()).collect();
        assert_eq!(reasons, [Some(&*reason); 2], "{how}: {report}");
    }
}

/// S42 with `--api-includes` (D662): one request, and an unusable copy is
/// said to be passed over, once, before the request's outcome.
#[tokio::test]
async fn s42_api_variant_notes_copy() {
    for (how, why, unusable) in UNSERVING {
        let s = unserving("s42-api", how);
        let run = s.run("g/app", &["--api-includes"]).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        let asked = "GET /gitlab/projects/teama%2Fci-lib/repository/files/build.yml/raw";
        assert_eq!(run.files_api, [asked], "{how}: {stderr}");
        let note = format!("pin-toolkit: note: local copy ../lib {why}; it is passed over");
        let want = if unusable { vec![note.clone()] } else { vec![] };
        assert_eq!(lines(&run, "it is passed over"), want, "{how}: {stderr}");
        let failed = format!("include {LABEL} could not be read (HTTP 404");
        let at = stderr.find(&failed);
        assert!(at.is_some(), "{how}: {stdout}\n{stderr}");
        assert!(!unusable || stderr.find(&note) < at, "{how}: {stderr}");
    }
}

/// An app that includes `build.yml` at `v1`, which holds `text` in the
/// sibling `lib`.
fn serving(name: &str, text: &str) -> Scene {
    let s = Scene::new(name);
    s.app(&[(".gitlab-ci.yml", &pipeline(&at_v1("teama/ci-lib")))]);
    let lib = s.repo("g/lib", "teama/ci-lib");
    lib.tag("v1", &lib.commit(&[("build.yml", text)]));
    s.trust_group();
    s
}

/// The include of [`serving`] is too large: its pipeline's use is skipped,
/// one warning, and the copy decided, so GitLab is not asked for the file
/// (D645).
async fn too_large(s: &Scene, flags: &[&str]) {
    let run = s.run("g/app", flags).await;
    let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
    let reason = format!("include {LABEL} could not be read (too large)");
    let row = format!(".gitlab-ci.yml:8  gitlab-ci:image  skipped ({reason})  ");
    assert!(stdout.contains(&row), "{flags:?}: {stdout}\n{stderr}");
    let warnings = lines(&run, "pin-toolkit: warning: ");
    assert_eq!(warnings, [format!("pin-toolkit: warning: {reason}")]);
    assert_eq!(run.files_api, [""; 0], "{flags:?}");
}

/// S43 (local variant, VD54): a file of a copy whose alias expansion is over
/// the node budget, though it is a few hundred bytes.
#[tokio::test]
async fn s43_local_too_large() {
    let bomb = include_str!("fixtures/follow-budget/gitlab/teama/ci-lib/bomb.yml");
    assert!(bomb.len() < 1 << 10, "the file is under the byte cap");
    let s = serving("s43", bomb);
    too_large(&s, &[]).await;
}

/// VD54, D645: a blob over 1 MiB is not read, and no other source is asked.
#[tokio::test]
async fn local_blob_over_cap_no_fallback() {
    let padding = "# 0123456789abcdef\n".repeat(60_000);
    let s = serving("cap", &format!("{READER}{UNUSED}{padding}"));
    for flags in [&[][..], &["--api-includes"]] {
        too_large(&s, flags).await;
    }
}

/// D660: a component's two template paths go through the copies first. `lib`
/// has only the second one, so it is read there, and GitLab is asked for no
/// file.
#[tokio::test]
async fn component_second_template_local() {
    let s = Scene::new("component");
    let include = "  - component: gitlab.example.com/teama/ci-lib/build@v1\n";
    let image = "registry.example.com/teama/app:$TAG";
    let app = format!("include:\n{include}variables:\n  TAG: \"1.0\"\napp:\n  image: {image}\n");
    s.app(&[(".gitlab-ci.yml", &app)]);
    let lib = s.repo("g/lib", "teama/ci-lib");
    let template = "templates/build/template.yml";
    let commit = lib.commit(&[(template, &format!("{READER}{UNUSED}"))]);
    lib.tag("v1", &commit);
    s.trust_group();
    for flags in [&[][..], &["--api-includes"]] {
        let run = s.run("g/app", flags).await;
        let (stdout, stderr) = (&run.out.stdout, &run.out.stderr);
        let label = "gitlab.example.com/teama/ci-lib/build@v1";
        let why = format!("$TAG is also used at {label}:3 (script)");
        let row = format!(".gitlab-ci.yml:4  gitlab-ci:image  skipped ({why})  ");
        assert!(stdout.contains(&row), "{flags:?}: {stdout}\n{stderr}");
        let note = format!(
            "pin-toolkit: note: include {label} is read from the local copy ../lib at \
             refs/tags/v1 ({commit})"
        );
        assert_eq!(lines(&run, " is read from "), [note], "{stderr}");
        assert_eq!(run.files_api, [""; 0], "{flags:?}");
    }
}

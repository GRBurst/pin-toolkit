//! V1e2b.T14–T15 (`docs/plans/v1e2b-check-upstream.md`): the switch
//! `check-upstream` through the binary. The scene, and what is checked after
//! every run, are in `support/upstream.rs` (§G.1).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;
#[path = "support/upstream.rs"]
mod upstream;

use std::panic::{AssertUnwindSafe, catch_unwind};

use support::{MARKER, ScriptedTerminal, digest_of, origin, write};
use upstream::{Expect, FRESH, LIB, LIB_URL, Opts, PRIMARY, Ran, Read, STALE, Scene};

/// The request for `file` of `project` at `git_ref` on the primary, without a
/// token.
fn asked(project: &str, git_ref: &str, file: &str) -> Read {
    Read {
        host: PRIMARY.into(),
        project: project.into(),
        file: file.into(),
        git_ref: git_ref.into(),
        token: None,
    }
}

/// The row of `app`'s image when GitLab's `build.yml` is read: it reads `$TAG`.
const SHARED: &str =
    "gitlab-ci:image  skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))  ";

/// `TAG` and the image that uses it, after the includes of a pipeline.
const USES_TAG: &str =
    "variables:\n  TAG: \"1.0\"\napp:\n  image: registry.example.com/teama/app:$TAG\n";

/// An included file that has nothing to do with `build.yml`, whose job a
/// second `lib-build` would replace.
const OTHER: &str = "other:\n  script: [make]\n";

/// That row when the copy's `build.yml` is read.
fn pinned() -> String {
    let digest = digest_of("registry.example.com/teama/app:1.0");
    format!("gitlab-ci:image  pinned  1.0 -> 1.0@{digest}  ")
}

/// D655's note: `app` read the copy's `build.yml` of the default branch.
fn copy_note(commit: &str) -> String {
    format!(
        "pin-toolkit: note: include teama/ci-lib:build.yml is read from the local copy ../lib at \
         refs/remotes/origin/HEAD ({commit})"
    )
}

/// Every part of the helper's interface (§G.1) at work in one run: two
/// checkouts of two projects, a tag, a redirect, three config files, env and
/// flags, a terminal, a token in the log.
#[tokio::test]
async fn helper_covers_its_interface() {
    let s = Scene::new("helper");
    let includes = "include:\n  - project: teama/ci-lib\n    file: build.yml\n  \
                    - project: teama/ci-lib\n    ref: v1\n    file: tagged.yml\n  \
                    - project: teama/tools\n    ref: dev\n    file: run.yml\n";
    s.app(&format!("{includes}{USES_TAG}"));
    let git = "git@gitlab.example.com:teama/tools.git";
    let tools = s.checkout("tools", git, Some("dev"), &[("run.yml", OTHER)]);
    let tagged = s.tag("lib", "v1", &[("tagged.yml", OTHER)]);
    s.redirect(PRIMARY, "teama/tools", "run.yml", "/api/v4/projects/123/x");
    let global = s.global(
        "[repo-remote-reads]\nmode = \"ask\"\n\
         [hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"STUB_TOKEN\"\n",
    );
    s.group_config("[pin]\nstyle = \"digest\"\n");
    s.repo_config("[plugins.gitlab-ci]\ncheck-upstream = true\n");
    let term = ScriptedTerminal::tty(&["y"]);
    let ran = s
        .run(Opts {
            cwd: "g/app",
            argv: &["-v", "--check", "--global-config", global.to_str().unwrap()],
            env: &[("STUB_TOKEN", "stub-token")],
            term: Some(term),
            expect: Expect::Upstream,
        })
        .await;
    let stderr = &ran.out.stderr;
    let token = Some(("PRIVATE-TOKEN".to_owned(), "stub-token".to_owned()));
    let with_token = |r: Read| Read {
        token: token.clone(),
        ..r
    };
    let want = [
        asked(LIB, "HEAD", "build.yml"),
        asked("teama/tools", "dev", "run.yml"),
    ];
    assert_eq!(ran.reads, want.map(with_token), "{stderr}");
    let at = "/gl/gitlab.example.com/projects/teama%2Ftools/repository/files/run.yml/raw";
    assert!(ran.requests.contains(&format!("GET {at}")));
    assert!(ran.transcript.contains("check-upstream"), "{stderr}");
    assert_eq!(ran.lines("group ../.pin-toolkit.toml").len(), 1, "{stderr}");
    assert_eq!(ran.lines(&format!("refs/tags/v1 ({tagged})")).len(), 1);
    let moved = format!("read from the local copy at {tools}; GitLab could not be asked");
    assert_eq!(ran.lines(&moved).len(), 1, "{stderr}");
    assert!(ran.out.stdout.contains(SHARED), "{}", ran.out.stdout);
    // A second checkout in the place of the first: nothing is left of it.
    s.checkout("tools", LIB_URL, None, &[("other.yml", STALE)]);
    assert!(!s.path("g/tools/.git/refs/remotes/origin/dev").exists());
}

/// What `run` checks after every run (§G.1), each broken once.
#[test]
fn helper_checks_panic() {
    let on = &["-v", "--check-upstream"][..];
    let s = Scene::new("helper-none");
    let found = panic_of(&s, on, Expect::None);
    assert!(found.starts_with("a Files API request"), "{found}");
    let found = panic_of(&s, &["-v"], Expect::Upstream);
    assert!(found.starts_with("no Files API request"), "{found}");
    // A file that the copy has at a tag only.
    s.tag("lib", "v1", &[("tagged.yml", OTHER)]);
    let include = "include:\n  - project: teama/ci-lib\n    file: tagged.yml\n";
    s.app(&format!("{include}{USES_TAG}"));
    let found = panic_of(&s, &["-v", "--api-includes"], Expect::Upstream);
    assert!(found.starts_with("no checkout has"), "{found}");

    let s = Scene::new("helper-bytes");
    let job = "job:\n  image: registry.example.com/teama/app:1.0\n";
    write(&s.path("g/lib"), ".gitlab-ci.yml", job);
    let found = panic_of(&s, &["-v", "../lib"], Expect::None);
    assert!(found.starts_with("the run changed a checkout"), "{found}");

    let s = Scene::new("helper-marker");
    s.app(&format!("job:\n  script: [echo {MARKER}]\n"));
    let found = panic_of(&s, &["-v"], Expect::None);
    assert!(found.contains(&format!("holds {MARKER}")), "{found}");
}

/// The panic of a run of `s`.
fn panic_of(s: &Scene, argv: &[&str], expect: Expect) -> String {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let opts = Opts {
        argv,
        expect,
        ..Opts::default()
    };
    let caught = catch_unwind(AssertUnwindSafe(|| runtime.block_on(s.run(opts))));
    let panic = caught.err().expect("the run fails a check");
    panic.downcast_ref::<String>().expect("a message").clone()
}

/// S48 (VD58, VD66): by default the copy is read and GitLab is not asked.
#[tokio::test]
async fn s48_default_reads_copy() {
    let s = Scene::new("s48-default");
    let commit = s.checkout("lib", LIB_URL, None, &[("build.yml", STALE)]);
    let ran = s.run(Opts::default()).await;
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert!(stdout.contains(&pinned()), "{stdout}\n{stderr}");
    assert_eq!(ran.lines(" is read from "), [copy_note(&commit)]);
    let gitlab = ran.requests.iter().find(|r| r.contains("/gl/"));
    assert_eq!(gitlab, None);
}

/// S48 (VD58): with the switch on, by flag, env or global key, GitLab's
/// `build.yml` is read, not the copy's.
#[tokio::test]
async fn s48_on_asks_gitlab() {
    let s = Scene::new("s48-on");
    let env = [("PIN_TOOLKIT_CHECK_UPSTREAM", "true")];
    let flag = &["-v", "--check-upstream"][..];
    let none: &[(&str, &str)] = &[];
    let ways = [
        ("flag", flag, none),
        ("env", &["-v"], &env),
        ("global key", &["-v"], none),
    ];
    for (way, argv, env) in ways {
        if way == "global key" {
            s.global("[plugins.gitlab-ci]\ncheck-upstream = true\n");
        }
        let opts = Opts {
            argv,
            env,
            expect: Expect::Upstream,
            ..Opts::default()
        };
        let ran = s.run(opts).await;
        let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
        assert_eq!(ran.reads, [asked(LIB, "HEAD", "build.yml")], "{way}");
        assert!(stdout.contains(SHARED), "{way}: {stdout}\n{stderr}");
        assert_eq!(ran.lines("local copy"), [""; 0], "{way}");
    }
}

/// S48's scenes for the properties, each with what the switch alone asks for:
/// no `ref`; a branch; a component at a branch; and beside an include that is
/// asked for, those that are not: a tag, a file that the copy lacks, a project
/// without a copy.
fn scenes(name: &str) -> Vec<(Scene, Vec<Read>)> {
    let scene = |which: &str, includes: &str| {
        let s = Scene::new(&format!("{name}-{which}"));
        s.app(&format!("include:\n{includes}{USES_TAG}"));
        s
    };
    let include = |project: &str, more: &str| format!("  - project: {project}\n    {more}\n");
    let build = asked(LIB, "HEAD", "build.yml");

    let head = scene("head", &include(LIB, "file: build.yml"));

    let branch = scene(
        "branch",
        &include("teama/tools", "ref: dev\n    file: run.yml"),
    );
    let git = "git@gitlab.example.com:teama/tools.git";
    branch.checkout("tools", git, Some("dev"), &[("run.yml", STALE)]);
    branch.serve(PRIMARY, "teama/tools", "run.yml", 200, FRESH);

    let component = format!("  - component: {PRIMARY}/{LIB}/build@main\n");
    let component = scene("component", &component);
    let template = "templates/build.yml";
    component.checkout("lib", LIB_URL, None, &[(template, STALE)]);
    component.serve(PRIMARY, LIB, template, 200, FRESH);

    let includes = [
        include(LIB, "file: [build.yml, new.yml]"),
        include(LIB, "ref: v1\n    file: tagged.yml"),
        include("teama/other", "file: x.yml"),
    ];
    let mixed = scene("mixed", &includes.concat());
    mixed.tag("lib", "v1", &[("tagged.yml", OTHER)]);
    for (project, file) in [
        (LIB, "new.yml"),
        (LIB, "tagged.yml"),
        ("teama/other", "x.yml"),
    ] {
        mixed.serve(PRIMARY, project, file, 200, FRESH);
    }

    vec![
        (head, vec![build.clone()]),
        (branch, vec![asked("teama/tools", "dev", "run.yml")]),
        (component, vec![asked(LIB, "main", template)]),
        (mixed, vec![build]),
    ]
}

/// The modes of a run: report, edit, edit with updates.
const MODES: [&[&str]; 3] = [&["-v", "--check"], &["-v"], &["-v", "--update"]];

async fn run(s: &Scene, cwd: &str, argv: &[&str], more: &[&str], expect: Expect) -> Ran {
    let argv = [argv, more].concat();
    let opts = Opts {
        cwd,
        argv: &argv,
        expect,
        ..Opts::default()
    };
    s.run(opts).await
}

/// VD66: a default run reads the copies and asks GitLab for no file.
#[tokio::test]
async fn upstream_default_no_request() {
    for (s, _) in scenes("default") {
        for mode in MODES {
            let ran = run(&s, "g/app", mode, &[], Expect::None).await;
            let read = ran.lines(" is read from the local copy ");
            assert!(!read.is_empty(), "{mode:?}: {}", ran.out.stderr);
        }
    }
}

/// VD66: the switch alone asks for the files that a copy has at a branch, and
/// for nothing else.
#[tokio::test]
async fn upstream_adds_only_its_requests() {
    for (s, want) in scenes("adds") {
        for mode in MODES {
            let ran = run(&s, "g/app", mode, &["--check-upstream"], Expect::Upstream).await;
            assert_eq!(ran.reads, want, "{mode:?}: {}", ran.out.stderr);
        }
    }
}

/// V §10: no run writes to a checkout, whatever GitLab answers. `run` compares
/// the bytes of all of them, `.git` included.
#[tokio::test]
async fn upstream_checkouts_bytes_unchanged() {
    for (s, asked) in scenes("bytes") {
        for (status, body) in [(200, FRESH), (503, "")] {
            for r in &asked {
                s.serve(&r.host, &r.project, &r.file, status, body);
            }
            for mode in MODES {
                run(&s, "g/app", mode, &[], Expect::None).await;
                run(&s, "g/app", mode, &["--check-upstream"], Expect::Upstream).await;
            }
        }
    }
}

/// P5: a run in the group folder gives the rows of a run inside `app`.
#[tokio::test]
async fn upstream_group_equals_inside_app() {
    for (s, want) in scenes("group") {
        let on = &["--check", "--check-upstream"][..];
        let inside = run(&s, "g/app", on, &[], Expect::Upstream).await;
        let group = run(&s, "g", on, &[], Expect::Upstream).await;
        let from_app = group
            .out
            .stdout
            .replace("app/.gitlab-ci.yml", ".gitlab-ci.yml");
        let from_app = from_app.replace("local copy lib", "local copy ../lib");
        assert_eq!(from_app, inside.out.stdout);
        assert!(from_app.contains("$TAG"), "{from_app}");
        assert_eq!((inside.reads, group.reads), (want.clone(), want));
    }
}

/// V §10: what the first run pinned, the second leaves as it is.
#[tokio::test]
async fn upstream_second_run_no_edit() {
    for (s, _) in scenes("twice") {
        let file = s.path("g/app/.gitlab-ci.yml");
        let text = || std::fs::read_to_string(&file).unwrap();
        let tool = "tool:\n  image: registry.example.com/teama/tool:1.0\n";
        s.app(&format!("{}{tool}", text()));
        let before = text();
        let on = &["-v", "--check-upstream"][..];
        run(&s, "g/app", on, &[], Expect::Upstream).await;
        let first = text();
        assert_ne!(first, before, "the first run pins `tool`");
        run(&s, "g/app", on, &[], Expect::Upstream).await;
        assert_eq!(text(), first);
    }
}

/// V §9: `follow = false` reads no include, so it asks for none.
#[tokio::test]
async fn upstream_no_follow_no_request() {
    for (s, want) in scenes("no-follow") {
        let on = &["-v", "--check", "--check-upstream"][..];
        let ran = run(&s, "g/app", on, &["--no-follow"], Expect::None).await;
        assert!(
            ran.out.stdout.contains("follow = false"),
            "{}",
            ran.out.stdout
        );
        let ran = run(&s, "g/app", on, &[], Expect::Upstream).await;
        assert_eq!(ran.reads, want);
    }
}

/// The line of a copy that was read because GitLab gave no text.
fn not_given(commit: &str, why: &str) -> String {
    format!(
        "teama/ci-lib@HEAD: read from the local copy at {commit}; GitLab could not be asked ({why})"
    )
}

/// The stale `lib` again, to name its commit.
fn stale(s: &Scene) -> String {
    s.checkout("lib", LIB_URL, None, &[("build.yml", STALE)])
}

/// S48 (D671): a tag of the copy is read from it and not asked for, though
/// the switch is on; the include without `ref` beside it is.
#[tokio::test]
async fn s48_local_tag_no_request() {
    let s = Scene::new("s48-tag");
    s.tag("lib", "v1", &[("tagged.yml", OTHER)]);
    let includes = "include:\n  - project: teama/ci-lib\n    file: build.yml\n  \
                    - project: teama/ci-lib\n    ref: v1\n    file: tagged.yml\n";
    s.app(&format!("{includes}{USES_TAG}"));
    s.serve(PRIMARY, LIB, "tagged.yml", 200, OTHER);
    let ran = run(
        &s,
        "g/app",
        &["-v"],
        &["--check-upstream"],
        Expect::Upstream,
    )
    .await;
    let stderr = &ran.out.stderr;
    assert_eq!(ran.reads, [asked(LIB, "HEAD", "build.yml")], "{stderr}");
    assert_eq!(ran.lines("tagged.yml is read from the local copy").len(), 1);
    assert_eq!(ran.lines("at refs/tags/v1 (").len(), 1, "{stderr}");
}

/// S48 (VD58, D674): GitLab answers 503: the copy's rows, and one warning.
#[tokio::test]
async fn s48_503_reads_copy_and_warns() {
    let s = Scene::new("s48-503");
    let commit = stale(&s);
    s.serve(PRIMARY, LIB, "build.yml", 503, "");
    let line = not_given(&commit, "HTTP 503");
    let on = &["--check-upstream"][..];
    let ran = run(&s, "g/app", &["-v", "--check"], on, Expect::Upstream).await;
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert_eq!(ran.reads, [asked(LIB, "HEAD", "build.yml")], "{stderr}");
    assert!(stdout.contains("1.0 -> 1.0@"), "{stdout}\n{stderr}");
    assert_eq!(
        ran.lines("warning: "),
        [format!("pin-toolkit: warning: {line}")],
        "{stderr}"
    );
    let ran = run(&s, "g/app", &["--json", "--check"], on, Expect::Upstream).await;
    let json: serde_json::Value = serde_json::from_str(&ran.out.stdout).unwrap();
    let warnings = json["warnings"].as_array().unwrap();
    let ours: Vec<_> = warnings.iter().filter(|w| w["message"] == line).collect();
    assert_eq!(ours.len(), 1, "{}", ran.out.stdout);
    assert_eq!(ours[0]["class"], "follow");
}

/// A CI job of the primary.
const CI_JOB: [(&str, &str); 4] = [
    ("CI", "true"),
    ("GITLAB_CI", "true"),
    ("CI_SERVER_HOST", PRIMARY),
    ("CI_JOB_TOKEN", "job-token"),
];

/// A global config that names `lib` as a `sources` path, then `more`; its
/// path.
fn with_lib_source(s: &Scene, more: &str) -> String {
    let dir = s.path("g/lib");
    let entry = format!(
        "[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"{}\"\n",
        dir.display()
    );
    let path = s.global(&format!("{entry}{more}"));
    path.to_str().unwrap().to_owned()
}

/// S49 (PD44, D684): in CI the default reads the copy and asks nothing.
#[tokio::test]
async fn s49_ci_default_reads_copy() {
    let s = Scene::new("s49-default");
    let global = with_lib_source(&s, "");
    let ran = s
        .run(Opts {
            argv: &["-v", "--check", "--global-config", &global],
            env: &CI_JOB,
            ..Opts::default()
        })
        .await;
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert!(stdout.contains("1.0 -> 1.0@"), "{stdout}\n{stderr}");
    let read = ran.lines("is read from sources entry teama/ci-lib (global config)");
    assert_eq!(read.len(), 1, "{stderr}");
}

/// S49: in CI the switch, by flag, env or key, asks GitLab.
#[tokio::test]
async fn s49_ci_on_asks_gitlab() {
    let key = "[plugins.gitlab-ci]\ncheck-upstream = true\n";
    for way in ["flag", "env", "global key"] {
        let s = Scene::new("s49-on");
        let global = with_lib_source(&s, if way == "global key" { key } else { "" });
        let mut argv = vec!["-v", "--check", "--global-config", global.as_str()];
        let mut env = CI_JOB.to_vec();
        match way {
            "flag" => argv.push("--check-upstream"),
            "env" => env.push(("PIN_TOOLKIT_CHECK_UPSTREAM", "true")),
            _ => {}
        }
        let ran = s
            .run(Opts {
                argv: &argv,
                env: &env,
                expect: Expect::Upstream,
                ..Opts::default()
            })
            .await;
        let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
        assert_eq!(ran.reads.len(), 1, "{way}: {stderr}");
        assert!(stdout.contains(SHARED), "{way}: {stdout}\n{stderr}");
    }
}

/// D684: the CI job reports, and asks for, what a run outside CI does.
#[tokio::test]
async fn ci_twin_check_upstream() {
    for on in [false, true] {
        for status in [200, 503] {
            let s = Scene::new("ci-twin");
            s.serve(PRIMARY, LIB, "build.yml", status, FRESH);
            let global = with_lib_source(&s, "");
            let expect = if on { Expect::Upstream } else { Expect::None };
            for format in ["-v", "--json"] {
                let mut argv = vec![format, "--check", "--global-config", global.as_str()];
                if on {
                    argv.push("--check-upstream");
                }
                let mut seen = Vec::new();
                for env in [&[][..], &CI_JOB] {
                    let ran = s
                        .run(Opts {
                            argv: &argv,
                            env,
                            expect,
                            ..Opts::default()
                        })
                        .await;
                    // At work: GitLab's `build.yml` reads `$TAG`.
                    let shared = ran.out.stdout.contains("also used at");
                    assert_eq!(shared, on && status == 200, "{}", ran.out.stdout);
                    seen.push((ran.out.stdout, ran.requests));
                }
                assert_eq!(seen[0], seen[1], "{on} {status} {format}");
            }
        }
    }
}

/// `read`, sent with this token header.
fn with_token(read: Read, header: &str, value: &str) -> Read {
    Read {
        token: Some((header.to_owned(), value.to_owned())),
        ..read
    }
}

/// r4 L3 (D674): without a token for the host, "not allowed" and "not found"
/// are a `-v` note with the way to bind one, and no line at the default level.
#[tokio::test]
async fn upstream_no_credential_is_a_note() {
    for status in [401, 403, 404] {
        let s = Scene::new("no-credential");
        let commit = stale(&s);
        s.serve(PRIMARY, LIB, "build.yml", status, "");
        let on = &["--check", "--check-upstream"][..];
        let quiet = run(&s, "g/app", &[], on, Expect::Upstream).await;
        assert_eq!(quiet.reads, [asked(LIB, "HEAD", "build.yml")], "{status}");
        assert!(quiet.out.stdout.contains("1.0 -> 1.0@"), "{status}");
        assert_eq!(quiet.lines("local copy"), [""; 0], "{status}");
        let ran = run(&s, "g/app", &["-v"], on, Expect::Upstream).await;
        let note = ran.lines("could not be asked");
        assert_eq!(note.len(), 1, "{status}: {}", ran.out.stderr);
        let line = not_given(&commit, &format!("HTTP {status}; bind it in "));
        let start = format!("pin-toolkit: note: {}", line.trim_end_matches(')'));
        assert!(note[0].starts_with(&start), "{}", note[0]);
        assert!(note[0].ends_with("config.toml)"), "{}", note[0]);
        assert_eq!(ran.lines("warning: "), [""; 0], "{status}");
    }
}

/// D674: with a token, the same answers are one warning.
#[tokio::test]
async fn upstream_token_refused_warns() {
    let private = [("GITLAB_TOKEN", "pt")];
    let build = asked(LIB, "HEAD", "build.yml");
    let ways = [
        (
            &private[..],
            with_token(build.clone(), "PRIVATE-TOKEN", "pt"),
        ),
        (&CI_JOB[..], with_token(build, "JOB-TOKEN", "job-token")),
    ];
    for status in [401, 403, 404] {
        for (env, sent) in &ways {
            let s = Scene::new("token-refused");
            let commit = stale(&s);
            s.serve(PRIMARY, LIB, "build.yml", status, "");
            let global = with_lib_source(&s, "");
            let argv = ["--check", "--check-upstream", "--global-config", &global];
            let ran = s
                .run(Opts {
                    argv: &argv,
                    env,
                    expect: Expect::Upstream,
                    ..Opts::default()
                })
                .await;
            let stderr = &ran.out.stderr;
            assert_eq!(ran.reads, std::slice::from_ref(sent), "{status}: {stderr}");
            // The job token's line says more than the status.
            let line = not_given(&commit, &format!("HTTP {status}"));
            let line = format!("pin-toolkit: warning: {}", line.trim_end_matches(')'));
            let warned = ran.lines("warning: ");
            assert_eq!(warned.len(), 1, "{status}: {stderr}");
            assert!(warned[0].starts_with(&line), "{status}: {stderr}");
        }
    }
}

/// U4, U9 (D37): four checkouts on four hosts of the resolve set: each host
/// gets its own token and no other; a host that only the repository names is
/// not asked.
#[tokio::test]
async fn upstream_token_only_to_its_host() {
    let s = Scene::new("token-hosts");
    let hosts = [
        ("b", "b.example.com"),
        ("c", "c.example.com"),
        ("d", "d.example.com"),
    ];
    let mut includes = "include:\n  - project: teama/ci-lib\n    file: build.yml\n".to_owned();
    let mut sources = "[plugins.gitlab-ci.sources]\n".to_owned();
    for (name, host) in hosts {
        let file = format!("{name}.yml");
        let job = format!("{name}-job:\n  script: [make]\n");
        let url = format!("https://{host}/teama/{name}.git");
        s.checkout(name, &url, None, &[(&file, &job)]);
        s.serve(host, &format!("teama/{name}"), &file, 200, &job);
        includes += &format!("  - project: teama/{name}\n    file: {file}\n");
        let dir = s.path("g").join(name);
        sources += &format!("\"teama/{name}\" = \"{}\"\n", dir.display());
    }
    s.app(&format!("{includes}{USES_TAG}"));
    s.global(&format!(
        "{sources}[hosts.\"b.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"B_TOKEN\"\n\
         remote-reads = true\n[hosts.\"c.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n"
    ));
    let named: Vec<_> = hosts.iter().map(|(_, h)| format!("\"{h}\"")).collect();
    let named = named.join(", ");
    s.repo_config(&format!("[plugins.gitlab-ci]\ngitlab-hosts = [{named}]\n"));
    let env = [("GITLAB_TOKEN", "pt"), ("B_TOKEN", "bt")];
    let ran = s
        .run(Opts {
            argv: &["-v", "--check", "--check-upstream"],
            env: &env,
            expect: Expect::Upstream,
            ..Opts::default()
        })
        .await;
    let stderr = &ran.out.stderr;
    let at = |host: &str, name: &str| Read {
        host: host.into(),
        ..asked(&format!("teama/{name}"), "HEAD", &format!("{name}.yml"))
    };
    let want = [
        with_token(at("b.example.com", "b"), "PRIVATE-TOKEN", "bt"),
        at("c.example.com", "c"),
        with_token(asked(LIB, "HEAD", "build.yml"), "PRIVATE-TOKEN", "pt"),
    ];
    assert_eq!(ran.reads, want, "{stderr}");
    let refused = "GitLab was not asked (remote reads to d.example.com are not allowed)";
    assert_eq!(ran.lines(refused).len(), 1, "{stderr}");
}

/// D678, D679: of a component's two templates only the one that the copy has
/// is asked for.
#[tokio::test]
async fn upstream_component_branch() {
    let s = Scene::new("component-branch");
    let template = "templates/build/template.yml";
    s.checkout("lib", LIB_URL, None, &[(template, STALE)]);
    s.serve(PRIMARY, LIB, template, 200, FRESH);
    let include = format!("include:\n  - component: {PRIMARY}/{LIB}/build@main\n");
    s.app(&format!("{include}{USES_TAG}"));
    let on = &["--check-upstream"][..];
    let ran = run(&s, "g/app", &["-v", "--check"], on, Expect::Upstream).await;
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert_eq!(ran.reads, [asked(LIB, "main", template)], "{stderr}");
    assert!(
        stdout.contains("$TAG is also used at "),
        "{stdout}\n{stderr}"
    );
}

/// D677: GitLab's text includes a file that no copy has: it is not asked for
/// without `api-includes`, and the row says so.
#[tokio::test]
async fn upstream_new_nested_file_is_not_asked() {
    let s = Scene::new("new-nested");
    let fresh = format!("include:\n  - local: new.yml\n{FRESH}");
    s.serve(PRIMARY, LIB, "build.yml", 200, &fresh);
    s.serve(PRIMARY, LIB, "new.yml", 200, OTHER);
    let on = &["-v", "--check", "--check-upstream"][..];
    let ran = run(&s, "g/app", on, &[], Expect::Upstream).await;
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert_eq!(ran.reads, [asked(LIB, "HEAD", "build.yml")], "{stderr}");
    let row = stdout.lines().find(|l| l.contains("gitlab-ci:image"));
    let row = row.unwrap_or_default();
    assert!(row.contains("api-includes = false"), "{stdout}\n{stderr}");
    assert!(row.contains("local copy ../lib"), "{stdout}\n{stderr}");
    let ran = run(&s, "g/app", on, &["--api-includes"], Expect::Any).await;
    let want = [
        asked(LIB, "HEAD", "build.yml"),
        asked(LIB, "HEAD", "new.yml"),
    ];
    assert_eq!(ran.reads, want, "{}", ran.out.stderr);
}

/// D677: two projects of a group run include the file: one request, and on a
/// failure one warning.
#[tokio::test]
async fn upstream_two_projects_one_request() {
    let s = Scene::new("two-projects");
    let commit = stale(&s);
    let app = std::fs::read_to_string(s.path("g/app/.gitlab-ci.yml")).unwrap();
    origin(
        &s.path("g/app2"),
        "https://gitlab.example.com/teama/app2.git",
    );
    write(&s.path("g/app2"), ".gitlab-ci.yml", &app);
    let on = &["--check", "--check-upstream"][..];
    for status in [200, 503] {
        s.serve(PRIMARY, LIB, "build.yml", status, FRESH);
        let ran = run(&s, "g", on, &[], Expect::Upstream).await;
        let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
        assert_eq!(ran.reads, [asked(LIB, "HEAD", "build.yml")], "{stderr}");
        for file in ["app/.gitlab-ci.yml", "app2/.gitlab-ci.yml"] {
            assert!(stdout.contains(file), "{status}: {stdout}");
        }
        let warned = if status == 200 {
            vec![]
        } else {
            vec![format!(
                "pin-toolkit: warning: {}",
                not_given(&commit, "HTTP 503")
            )]
        };
        assert_eq!(ran.lines("warning: "), warned, "{status}: {stderr}");
    }
}

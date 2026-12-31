//! V1e2b.T22–T26 (`docs/plans/v1e2b-check-upstream.md`): which host
//! `check-upstream` asks, redirects, followed text in the sinks and the gate,
//! through the binary. The scene is in `support/upstream.rs` (§G.1).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;
#[path = "support/upstream.rs"]
mod upstream;

use support::origin;
use upstream::{Expect, FRESH, LIB, LIB_URL, Opts, PRIMARY, Ran, Read, STALE, Scene};

const EVIL: &str = "evil.example.com";

/// The row of `app`'s image when GitLab's `build.yml` is read: it reads `$TAG`.
const SHARED: &str =
    "gitlab-ci:image  skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))  ";

/// The row's image is pinned: the copy's `build.yml` does not read `TAG`.
const PINNED: &str = "1.0 -> 1.0@sha256:";

const ON: &[&str] = &["-v", "--check", "--check-upstream"];

/// The request for `build.yml` of [`LIB`] on the primary, without a token.
fn build() -> Read {
    Read {
        host: PRIMARY.into(),
        project: LIB.into(),
        file: "build.yml".into(),
        git_ref: "HEAD".into(),
        token: None,
    }
}

/// The stale `lib` again, to name its commit.
fn stale(s: &Scene) -> String {
    s.checkout("lib", LIB_URL, None, &[("build.yml", STALE)])
}

async fn run(s: &Scene, argv: &[&str], expect: Expect) -> Ran {
    let opts = Opts {
        argv,
        expect,
        ..Opts::default()
    };
    s.run(opts).await
}

/// A `[hosts]` entry of the global config.
fn host(name: &str, more: &str) -> String {
    format!("[hosts.\"{name}\"]\nkind = \"gitlab\"\n{more}\n")
}

/// The `sources` entry of the global config that maps [`LIB`] to `to`.
fn source(to: &str) -> String {
    format!("[plugins.gitlab-ci.sources]\n\"{LIB}\" = \"{to}\"\n")
}

/// The line about the copy of `teama/ci-lib` at `HEAD`.
fn copy_line(commit: &str, says: &str) -> String {
    format!("teama/ci-lib@HEAD: read from the local copy at {commit}; GitLab {says}")
}

// ---------------------------------------------------------------------------
// T22: S53, row 74 (VD59)
// ---------------------------------------------------------------------------

/// S53 (VD59, VD24): the app and its repository name `evil.example.com`,
/// which may be asked, and the copy is a checkout of the primary: the check
/// goes to the copy's origin host, however the origin is written.
#[tokio::test]
async fn s53_check_goes_to_origin_host() {
    for url in [LIB_URL, "git@gitlab.example.com:teama/ci-lib.git"] {
        let s = Scene::new("s53");
        s.checkout("lib", url, None, &[("build.yml", STALE)]);
        origin(&s.path("g/app"), "https://evil.example.com/teama/app.git");
        s.repo_config("[plugins.gitlab-ci]\ngitlab-hosts = [\"evil.example.com\"]\n");
        let dir = s.path("g/lib").display().to_string();
        s.global(&format!(
            "{}{}",
            source(&dir),
            host(EVIL, "remote-reads = true")
        ));
        s.serve(EVIL, LIB, "build.yml", 503, "");
        let ran = run(&s, ON, Expect::Upstream).await;
        let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
        assert_eq!(ran.reads, [build()], "{url}: {stderr}");
        assert!(stdout.contains(SHARED), "{url}: {stdout}\n{stderr}");
    }
}

// ---------------------------------------------------------------------------
// T23: S69 (d), row 91 (VD71, VD75, D672)
// ---------------------------------------------------------------------------

/// The copy was read though the switch is on: no request, the default row,
/// one `-v` note that says why, and no warning.
fn not_asked(ran: &Ran, commit: &str, why: &str) {
    let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
    assert!(stdout.contains(PINNED), "{stdout}\n{stderr}");
    let line = copy_line(commit, &format!("was not asked ({why})"));
    let note = format!("pin-toolkit: note: {line}");
    assert_eq!(ran.lines("was not asked"), [note], "{stderr}");
    assert_eq!(ran.lines("warning: "), [""; 0], "{stderr}");
}

#[tokio::test]
async fn s69d_host_not_allowed_reads_copy() {
    let s = Scene::new("s69d");
    let commit = stale(&s);
    s.global(&host(PRIMARY, "remote-reads = false"));
    let ran = run(&s, ON, Expect::None).await;
    let why = "remote reads to gitlab.example.com are not allowed";
    not_asked(&ran, &commit, why);
}

#[tokio::test]
async fn row91_path_not_covered_reads_copy() {
    let s = Scene::new("row91");
    let commit = stale(&s);
    let paths = "remote-reads = true\nremote-read-paths = [\"teamb\"]";
    s.global(&host(PRIMARY, paths));
    let ran = run(&s, ON, Expect::None).await;
    let why = "remote reads to gitlab.example.com are not allowed for teama/ci-lib";
    not_asked(&ran, &commit, why);
}

/// §L Q1 (a): the checkout of a `sources` path is of a host that is in no
/// resolve set, though the global config allows it.
#[tokio::test]
async fn upstream_host_not_enabled_reads_copy() {
    let s = Scene::new("not-enabled");
    let other = "other.example.com";
    let url = "https://other.example.com/teama/ci-lib.git";
    let commit = s.checkout("other", url, None, &[("build.yml", STALE)]);
    let dir = s.path("g/other").display().to_string();
    s.global(&format!(
        "{}{}",
        source(&dir),
        host(other, "remote-reads = true")
    ));
    s.serve(other, LIB, "build.yml", 200, FRESH);
    let ran = run(&s, ON, Expect::None).await;
    not_asked(&ran, &commit, &format!("host not enabled: {other}"));
}

// ---------------------------------------------------------------------------
// T24: PT-C34 (k), redirects (VD76, PD71); review 1 M1
// ---------------------------------------------------------------------------

/// The primary answers 301 to the project's new address, which would give
/// GitLab's text.
fn moved(name: &str) -> (Scene, String) {
    let s = Scene::new(name);
    let commit = stale(&s);
    let to = "/api/v4/projects/123/repository/files/build.yml/raw?ref=HEAD";
    s.redirect(PRIMARY, LIB, "build.yml", to);
    s.serve(upstream::REDIRECTED, "123", "build.yml", 200, FRESH);
    (s, commit)
}

/// VD76, PD71: a redirect is not followed: the copy is read, and only a `-v`
/// note says why, also with a token and through a `sources` path, whose entry
/// is not passed over.
#[tokio::test]
async fn ptc34k_moved_reads_copy() {
    for way in ["run repository", "sources path"] {
        let (s, commit) = moved("moved");
        if way == "sources path" {
            s.global(&source(&s.path("g/lib").display().to_string()));
        }
        for env in [&[][..], &[("GITLAB_TOKEN", "pt")]] {
            let opts = |argv| Opts {
                argv,
                env,
                expect: Expect::Upstream,
                ..Opts::default()
            };
            let ran = s.run(opts(ON)).await;
            let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
            assert_eq!(ran.reads.len(), 1, "{way}: {stderr}");
            let followed = ran.requests.iter().find(|r| r.contains("/projects/123/"));
            assert_eq!(followed, None, "{way}");
            assert!(stdout.contains(PINNED), "{way}: {stdout}\n{stderr}");
            let line = copy_line(&commit, "could not be asked (project moved)");
            let note = format!("pin-toolkit: note: {line}");
            assert_eq!(ran.lines("project moved"), [note], "{way}: {stderr}");
            assert_eq!(ran.lines("warning: "), [""; 0], "{way}: {stderr}");
            assert_eq!(ran.lines("is not used"), [""; 0], "{way}: {stderr}");
            let quiet = s.run(opts(&["--check", "--check-upstream"])).await;
            assert_eq!(quiet.reads.len(), 1, "{way}");
            assert_eq!(quiet.lines("local copy"), [""; 0], "{way}");
        }
    }
}

/// Review 1 M1 (b): `token-env` names a variable that is not set: there is no
/// credential, so a 404 is a `-v` note with the hint to bind one.
#[tokio::test]
async fn upstream_unset_token_env_is_a_note() {
    let s = Scene::new("unset-token");
    let commit = stale(&s);
    s.global(&host(PRIMARY, "token-env = \"UNSET_TOKEN\""));
    s.serve(PRIMARY, LIB, "build.yml", 404, "");
    let ran = run(&s, ON, Expect::Upstream).await;
    let stderr = &ran.out.stderr;
    assert_eq!(ran.reads, [build()], "{stderr}");
    let line = copy_line(&commit, "could not be asked (HTTP 404; bind it in ");
    let start = format!("pin-toolkit: note: {}", line);
    let said = ran.lines("could not be asked");
    assert!(said.len() == 1 && said[0].starts_with(&start), "{stderr}");
    assert_eq!(ran.lines("warning: "), [""; 0], "{stderr}");
}

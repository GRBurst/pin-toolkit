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

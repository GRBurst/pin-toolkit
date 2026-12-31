//! V1e2b.T27 (`docs/plans/v1e2b-check-upstream.md`; D682, D683): a `sources`
//! URL of the user's own config works on every host that the global config
//! allows for remote reads, though the repository does not name it in
//! `gitlab-hosts`; through the binary. The scene is in `support/upstream.rs`.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;
#[path = "support/upstream.rs"]
mod upstream;

use upstream::{Expect, FRESH, LIB, Opts, Ran, Read, Scene};

const MIRROR: &str = "mirror.example.com";

/// The global entry that maps [`LIB`] to [`MIRROR`].
const ENTRY: &str = "[plugins.gitlab-ci.sources]\n\
                     \"teama/ci-lib\" = \"https://mirror.example.com/teama/ci-lib\"\n";

/// Both tokens of a run: the primary's and the mirror's.
const TOKENS: [(&str, &str); 2] = [("GITLAB_TOKEN", "pt"), ("MIRROR_TOKEN", "mt")];

/// The `[hosts]` entry of [`MIRROR`], with `more`.
fn mirror(more: &str) -> String {
    format!("[hosts.\"{MIRROR}\"]\nkind = \"gitlab\"\ntoken-env = \"MIRROR_TOKEN\"\n{more}\n")
}

/// The read of `file` of `project` on [`MIRROR`], with its own token.
fn read(project: &str, file: &str) -> Read {
    Read {
        host: MIRROR.into(),
        project: project.into(),
        file: file.into(),
        git_ref: "HEAD".into(),
        token: Some(("PRIVATE-TOKEN".to_owned(), "mt".to_owned())),
    }
}

/// A scene whose mirror serves `build.yml`.
fn scene(name: &str) -> Scene {
    let s = Scene::new(name);
    s.serve(MIRROR, LIB, "build.yml", 200, FRESH);
    s
}

async fn run(s: &Scene, expect: Expect) -> Ran {
    let opts = Opts {
        argv: &["-v", "--check", "--api-sources"],
        env: &TOKENS,
        expect,
        ..Opts::default()
    };
    s.run(opts).await
}

/// How many warnings say `why`.
fn warned(ran: &Ran, why: &str) -> usize {
    let warnings = ran.lines("pin-toolkit: warning: ");
    warnings.iter().filter(|l| l.contains(why)).count()
}

/// The entry was not used: no request, and the include says which host is not
/// enabled, as the entry of `layer`.
fn not_enabled(ran: &Ran, layer: &str) {
    let stderr = &ran.out.stderr;
    assert_eq!(ran.reads, [], "{stderr}");
    let why = format!("sources entry teama/ci-lib ({layer} config): host not enabled: {MIRROR}");
    assert_eq!(warned(ran, &why), 1, "{stderr}");
}

/// D682, Q1 (c): an entry of the global config, or of a trusted group's file,
/// is read from a host that only the global `[hosts]` names, with that host's
/// token.
#[tokio::test]
async fn n1_global_entry_read_from_bound_host() {
    for layer in ["global", "group"] {
        let s = scene("n1-bound");
        let hosts = mirror("remote-reads = true");
        if layer == "global" {
            s.global(&format!("{ENTRY}{hosts}"));
        } else {
            s.global(&hosts);
            s.group_config(ENTRY);
        }
        let ran = run(&s, Expect::Any).await;
        let (stdout, stderr) = (&ran.out.stdout, &ran.out.stderr);
        assert_eq!(ran.reads, [read(LIB, "build.yml")], "{layer}: {stderr}");
        assert!(
            stdout.contains("$TAG is also used at"),
            "{layer}: {stdout}\n{stderr}"
        );
    }
}

/// D682: the repository's own entry still needs the host in the resolve set.
#[tokio::test]
async fn n1_repo_entry_not_widened() {
    let s = scene("n1-repo");
    s.global(&mirror("remote-reads = true"));
    s.repo_config(ENTRY);
    not_enabled(&run(&s, Expect::None).await, "repository");
}

/// D682: without `remote-reads` for the host the entry does not widen.
#[tokio::test]
async fn n1_needs_remote_reads() {
    let s = scene("n1-off");
    s.global(&format!("{ENTRY}{}", mirror("")));
    not_enabled(&run(&s, Expect::None).await, "global");
}

/// D682: a file read from the mirror includes a file of its own project,
/// which is read there, and one of another project, which is not.
#[tokio::test]
async fn n1_nested_other_project_not_widened() {
    let s = scene("n1-nested");
    s.global(&format!("{ENTRY}{}", mirror("remote-reads = true")));
    let nested = "include:\n  - local: own.yml\n  - project: teama/tools\n    file: run.yml\n";
    s.serve(MIRROR, LIB, "build.yml", 200, &format!("{nested}{FRESH}"));
    let job = "own:\n  script: [make]\n";
    s.serve(MIRROR, LIB, "own.yml", 200, job);
    s.serve(MIRROR, "teama/tools", "run.yml", 200, job);
    let opts = Opts {
        argv: &["-v", "--check", "--api-sources", "--api-includes"],
        env: &TOKENS,
        expect: Expect::Any,
        ..Opts::default()
    };
    let ran = s.run(opts).await;
    let stderr = &ran.out.stderr;
    let want = [read(LIB, "build.yml"), read(LIB, "own.yml")];
    assert_eq!(ran.reads, want, "{stderr}");
    let why = format!("teama/tools:run.yml could not be read (host not enabled: {MIRROR})");
    assert_eq!(warned(&ran, &why), 1, "{stderr}");
}

/// D683: a repository that turns `api-sources` on is shown every host the
/// entries can reach, the widened one too.
#[tokio::test]
async fn n1_gate_names_host() {
    let s = scene("n1-gate");
    let hosts = mirror("remote-reads = true");
    s.global(&format!(
        "[repo-remote-reads]\nmode = \"deny\"\n{ENTRY}{hosts}"
    ));
    s.repo_config("[plugins.gitlab-ci]\napi-sources = true\n");
    let opts = Opts {
        argv: &["-v", "--check"],
        env: &TOKENS,
        ..Opts::default()
    };
    let ran = s.run(opts).await;
    let stderr = &ran.out.stderr;
    assert_eq!(ran.reads, [], "{stderr}");
    let gate = ran.lines(" turns on ");
    assert_eq!(gate.len(), 1, "{stderr}");
    assert!(gate[0].contains("api-sources"), "{}", gate[0]);
    assert!(gate[0].contains(MIRROR), "{}", gate[0]);
}

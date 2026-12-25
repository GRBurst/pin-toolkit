//! V1e1d.T27/T28 (S71, row 93; D620–D622): a pin whose digest is right and
//! whose comment names another version of the image is corrected, and the
//! limits of that, end to end over `execute` against registry stubs.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;
#[path = "support/tag_registry.rs"]
mod tag_registry;

use pin_toolkit::Output;
use serde_json::Value;
use support::{
    Run, Scratch, Served, StubOpts, assert_no_marker, digest_of, run_stub_with, scratch_repo, write,
};
use tag_registry::{REG, TagRegistry};

const CI: &str = ".gitlab-ci.yml";

struct Project {
    reg: TagRegistry,
    root: Scratch,
}

impl Project {
    async fn new(name: &str) -> Self {
        let reg = TagRegistry::start().await;
        let root = scratch_repo(name);
        Self { reg, root }
    }

    fn write(&self, rel: &str, text: &str) {
        write(&self.root, rel, text);
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// `$REG/app:$TAG` holding the digest `app:tag` has now.
    fn pinned(&self, tag: &str) -> String {
        let digest = self.reg.digest(&format!("app:{tag}"));
        format!("$REG/app:$TAG@{digest}")
    }

    async fn run(&self, args: &[&str]) -> Output {
        let args: Vec<&str> = ["gitlab-ci"].iter().chain(args).copied().collect();
        self.reg.run(&self.root, &args).await
    }

    /// [`Self::run`] with `--json`: exit code and `(status, reason)` of every
    /// row ("" without a reason).
    async fn rows(&self, args: &[&str]) -> (u8, Vec<(String, String)>) {
        let out = self.run(&[&["--json"], args].concat()).await;
        let json: Value = serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", out.stdout, out.stderr));
        let rows = json["results"].as_array().unwrap().iter();
        let rows = rows.map(|r| {
            let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
            (text("status"), text("reason"))
        });
        (out.code, rows.collect())
    }
}

/// `ci.yml`: `TAG` set to `tag`, one job per `(image token, comment)`.
fn ci(tag: &str, jobs: &[(&str, &str)]) -> String {
    let jobs: String = jobs
        .iter()
        .enumerate()
        .map(|(k, (image, comment))| format!("j{k}:\n  image: {image}  # {comment}\n"))
        .collect();
    format!("variables:\n  REG: {REG}\n  TAG: \"{tag}\"\n{jobs}")
}

fn row(status: &str, reason: &str) -> (String, String) {
    (status.to_string(), reason.to_string())
}

fn corrected(old: &str, new: &str) -> (String, String) {
    let why = format!("tag comment {old} corrected to {new}, same digest");
    row("pinned", &why)
}

// ---------------------------------------------------------------- T27: S71

/// S71: `--check` fails and writes nothing; a run changes the comment's
/// bytes only; the next run writes nothing.
#[tokio::test]
async fn s71_stale_label_corrected() {
    let p = Project::new("s71-stale").await;
    let file = |comment: &str| ci("1.1", &[(&p.pinned("1.1"), comment)]);
    let (stale, right) = (file("1.0"), file("1.1"));
    p.write(CI, &stale);

    let out = p.run(&["--check"]).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(p.read(CI), stale, "--check writes nothing");
    let why = "pinned (tag comment 1.0 corrected to 1.1, same digest)";
    assert!(out.stdout.contains(why), "{}", out.stdout);
    let (code, rows) = p.rows(&["--check"]).await;
    assert_eq!((code, rows), (1, vec![corrected("1.0", "1.1")]));

    let out = p.run(&[]).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(why), "{}", out.stdout);
    assert!(!out.stderr.contains("warning"), "{}", out.stderr);
    assert_eq!(p.read(CI), right);

    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, vec![row("ok", "")]));
    assert_eq!(p.read(CI), right);
}

/// S71: after `3` became `3.19` with the same digest, the corrected comment
/// lets a later `3.20` pass as a bump although `3` moved on, under `block`.
#[tokio::test]
async fn s71_retag_then_bump_is_no_moved_tag() {
    let p = Project::new("s71-retag").await;
    let block = "version = 1\n[moved-tags]\nimage-exact = \"block\"\nfloating = \"block\"\n";
    p.write(".pin-toolkit.toml", block);
    p.reg.tag("app:3", "app:3.19");
    let held = p.pinned("3");
    p.write(CI, &ci("3.19", &[(&held, "3")]));
    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, vec![corrected("3", "3.19")]));
    assert_eq!(p.read(CI), ci("3.19", &[(&held, "3.19")]));

    p.reg.rebuild("app:3");
    p.write(CI, &ci("3.20", &[(&held, "3.19")]));
    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, vec![row("pinned", "")]));
    assert_eq!(p.read(CI), ci("3.20", &[(&p.pinned("3.20"), "3.20")]));
}

/// S71: words are notes, although the stub serves each as a tag of the
/// image; none is looked up.
#[tokio::test]
async fn s71_words_kept() {
    let p = Project::new("s71-words").await;
    let held = p.pinned("1.1");
    let jobs = ["approved", "latest", "stable"].map(|word| (held.as_str(), word));
    let file = ci("1.1", &jobs);
    p.write(CI, &file);
    let ok = vec![row("ok", ""); 3];
    let (code, rows) = p.rows(&["--check"]).await;
    assert_eq!((code, rows), (0, ok.clone()));
    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, ok));
    assert_eq!(p.read(CI), file);
    let asked = p.reg.requests().await;
    assert!(asked.iter().all(|a| a == "app:1.1"), "{asked:?}");
}

/// S71: a version that is no tag of the image stays.
#[tokio::test]
async fn s71_unknown_version_kept() {
    let p = Project::new("s71-unknown").await;
    p.reg.refuse("app:9.9", 404);
    let file = ci("1.1", &[(&p.pinned("1.1"), "9.9")]);
    p.write(CI, &file);
    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, vec![row("ok", "")]));
    assert_eq!(p.read(CI), file);
}

// ------------------------------------------------------------ T28: limits

/// D621: a context file's label gets no row, although the recorded version
/// is looked up and is a tag of the image.
#[tokio::test]
async fn s71_context_file_silent() {
    let p = Project::new("s71-context").await;
    p.write(CI, "include:\n  - local: ctx.yml\n");
    let context = ci("1.1", &[(&p.pinned("1.1"), "1.0")]);
    p.write("ctx.yml", &context);
    for args in [&[CI, "--check"][..], &[CI]] {
        let (code, rows) = p.rows(args).await;
        assert_eq!((code, rows), (0, vec![]), "{args:?}");
        assert_eq!(p.read("ctx.yml"), context);
    }
    let asked = p.reg.requests().await;
    assert!(asked.iter().any(|a| a == "app:1.0"), "{asked:?}");
}

/// D621: a label the run may not write is `skipped`, exit 0: the pin is
/// right.
#[tokio::test]
async fn s71_escaped_token_skipped() {
    let p = Project::new("s71-escaped").await;
    let token = format!("\"{}\"", p.pinned("1.1").replacen('/', "\\/", 1));
    let file = ci("1.1", &[(&token, "1.0")]);
    p.write(CI, &file);
    let skipped = vec![row("skipped", "edit site has escapes")];
    for args in [&["--check"][..], &[]] {
        let (code, rows) = p.rows(args).await;
        assert_eq!((code, rows), (0, skipped.clone()), "{args:?}");
        assert_eq!(p.read(CI), file);
    }
}

/// The repository of the stub GitLab runs, trusted by their global config.
const H: &str = "registry.example.com/teama-docker-dev-local";
const TRUSTED: &str =
    "version = 1\ntrusted-registries = [\"registry.example.com/teama-docker-dev-local\"]\n";

/// A held pin of `app:$TAG` whose comment says `1.0` while `TAG` is `1.1`.
fn held_pin() -> String {
    let digest = digest_of(&format!("{H}/app:1.1"));
    format!("app:\n  image: {H}/app:$TAG@{digest}  # 1.0\n")
}

/// One `--check` or plain run over the API against the stub.
async fn followed_run(
    name: &str,
    files: &[(&str, &str)],
    served: &'static [Served],
    check: bool,
) -> Run {
    let opts = StubOpts {
        global: Some(TRUSTED),
        ..StubOpts::default()
    };
    let mut argv = vec![
        "pin-toolkit",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ];
    argv.extend(check.then_some("--check"));
    let run = run_stub_with(name, files, &[], served, &argv, &opts).await;
    assert_no_marker(&run);
    run
}

/// S71 on a held case D pin (`TAG` from another project's file) and a held
/// case E pin (an include that cannot be read): corrected with the case's
/// key on, the followed file never written; without the key nothing changes
/// and the run passes (D637).
#[tokio::test]
async fn s71_case_d_and_e_pins() {
    static FOLLOWED: [Served; 1] = [(
        "teama/ci-lib",
        "tag.yml",
        "variables:\n  TAG: \"1.1\"\n  UNUSED: \"glpat-secret::never-sent\"\n",
    )];
    static NONE: [Served; 0] = [];
    let pin = held_pin();
    let include = |file: &str| format!("include:\n  - project: teama/ci-lib\n    file: {file}\n");
    let case_d = format!("{}{pin}", include("tag.yml"));
    let case_e = format!("{}variables:\n  TAG: \"1.1\"\n{pin}", include("lib.yml"));
    let followed: &'static [Served] = &FOLLOWED;
    let rows = [
        ("d", &case_d, followed, "followed-definition-match"),
        ("e", &case_e, &NONE, "unseen-include-match"),
    ];
    for (case, file, served, key) in rows {
        let on = format!("version = 1\n[pin.resolve-anyway]\n{key} = \"TAG\"\n");
        let fixed = file.replace("# 1.0", "# 1.1");
        for (keys, check, code, want) in [
            ("version = 1\n", true, 0, file),
            ("version = 1\n", false, 0, file),
            (on.as_str(), true, 1, file),
            (on.as_str(), false, 0, &fixed),
        ] {
            let files = [(CI, file.as_str()), (".pin-toolkit.toml", keys)];
            let name = format!("s71-{case}-{}-{check}", keys.len());
            let run = followed_run(&name, &files, served, check).await;
            let what = format!("{case} {keys:?} check {check}: {}", run.out.stdout);
            assert_eq!(run.out.code, code, "{what}{}", run.out.stderr);
            assert_eq!(&run.files[CI], want, "{what}");
        }
    }
}

/// R5: a record naming the pin's own tag costs one manifest request; a
/// differing version one more, asked once however many images record it; a
/// word none.
#[tokio::test]
async fn s71_requests() {
    let cases = [
        (["1.1", "1.1"], &["app:1.1"][..]),
        (["1.0", "1.0"], &["app:1.0", "app:1.1"]),
        (["approved", "approved"], &["app:1.1"]),
    ];
    for (comments, want) in cases {
        let p = Project::new(&format!("s71-requests-{}", comments[0])).await;
        let held = p.pinned("1.1");
        p.write(CI, &ci("1.1", &comments.map(|c| (held.as_str(), c))));
        p.run(&["--check"]).await;
        assert_eq!(p.reg.requests().await, want, "{comments:?}");
    }
}

/// A recorded version whose lookup fails is not verified: the pin is `ok`.
#[tokio::test]
async fn s71_registry_error_is_no_row() {
    let p = Project::new("s71-error").await;
    p.reg.refuse("app:1.0", 500);
    let file = ci("1.1", &[(&p.pinned("1.1"), "1.0")]);
    p.write(CI, &file);
    let (code, rows) = p.rows(&[]).await;
    assert_eq!((code, rows), (0, vec![row("ok", "")]));
    assert_eq!(p.read(CI), file);
    let asked = p.reg.requests().await;
    assert!(asked.iter().any(|a| a == "app:1.0"), "{asked:?}");
}

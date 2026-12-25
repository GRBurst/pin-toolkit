//! V1e1d.T27/T28 (S71, row 93; D620–D622): a pin whose digest is right and
//! whose comment names another version of the image is corrected, and the
//! limits of that, end to end over `execute` against registry stubs.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;
#[path = "support/tag_registry.rs"]
mod tag_registry;

use pin_toolkit::Output;
use serde_json::Value;
use support::{Scratch, scratch_repo, write};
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

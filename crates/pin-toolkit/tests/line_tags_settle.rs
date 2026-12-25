//! V1e1d.T26 (S71, S73; D620, D625): runs settle. In its own binary, as
//! each round costs four stub runs.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;
#[path = "support/tag_registry.rs"]
mod tag_registry;

use support::{ANYWAY_ALL, scratch_repo, write};
use tag_registry::{REG, TagRegistry};

const CI: &str = ".gitlab-ci.yml";
const TAGS: [&str; 3] = ["1.0", "1.1", "2.0"];
const VARS: [&str; 4] = ["A", "B", "C", "D"];

/// One flow line: the tags of its 1–4 images, and the one variable that is
/// bumped, to `new`.
struct Line {
    old: Vec<&'static str>,
    bumped: usize,
    new: &'static str,
}

impl Line {
    fn new_tags(&self) -> Vec<&'static str> {
        let mut tags = self.old.clone();
        tags[self.bumped] = self.new;
        tags
    }
}

/// Every line of 1–4 images over [`TAGS`], times every one-variable bump.
fn lines() -> Vec<Line> {
    let mut tags: Vec<Vec<&str>> = vec![vec![]];
    let mut all = Vec::new();
    for _ in VARS {
        tags = tags
            .iter()
            .flat_map(|t| TAGS.map(|next| [t.as_slice(), &[next]].concat()))
            .collect();
        for old in &tags {
            for bumped in 0..old.len() {
                for new in TAGS.into_iter().filter(|new| *new != old[bumped]) {
                    let old = old.clone();
                    all.push(Line { old, bumped, new });
                }
            }
        }
    }
    all
}

/// The repository and project of image `j` of line `n`: its own, so that a
/// rebuild moves no other line.
fn image(n: usize, j: usize) -> String {
    format!("i{n}s{j}")
}

/// One job per line, its variables holding `tags(line)`; with `pins`, every
/// image holds the digest its tag has there and the line ends in the comment
/// naming the tags: one when all are equal, else the list.
fn file(
    lines: &[Line],
    tags: impl Fn(&Line) -> Vec<&'static str>,
    pins: Option<&TagRegistry>,
) -> String {
    let job = |(n, line): (usize, &Line)| {
        let tags = tags(line);
        let defs: Vec<String> = tags
            .iter()
            .enumerate()
            .map(|(j, tag)| format!("{}: \"{tag}\"", VARS[j]))
            .collect();
        let services: Vec<String> = tags
            .iter()
            .enumerate()
            .map(|(j, tag)| {
                let digest = pins.map_or(String::new(), |reg| {
                    format!("@{}", reg.digest(&format!("{}:{tag}", image(n, j))))
                });
                format!("{REG}/{}:${}{digest}", image(n, j), VARS[j])
            })
            .collect();
        let comment = match pins {
            None => String::new(),
            Some(_) if tags.iter().all(|t| *t == tags[0]) => format!("  # {}", tags[0]),
            Some(_) => format!("  # {}", tags.join(", ")),
        };
        let reads: Vec<String> = VARS[..tags.len()].iter().map(|v| format!("${v}")).collect();
        format!(
            "j{n}:\n  variables: {{{}}}\n  services: [{}]{comment}\n  script: [echo {}]\n",
            defs.join(", "),
            services.join(", "),
            reads.join(" ")
        )
    };
    lines.iter().enumerate().map(job).collect()
}

/// Panics at the first line where `got` and `want` differ.
fn same(got: &str, want: &str, what: &str) {
    let differs = got.lines().zip(want.lines()).find(|(g, w)| g != w);
    if let Some((got, want)) = differs {
        panic!("{what}:\n  got:  {got}\n  want: {want}");
    }
    assert_eq!(got.len(), want.len(), "{what}");
}

/// ∀ line of 1–4 images over {1.0, 1.1, 2.0}, ∀ one-variable bump, all in
/// one repository, the old tag unchanged or `rebuilt` between the runs,
/// under `[moved-tags]` `action`: run, bump, run, and then `--check` passes
/// and a third run writes nothing. Only the digests and the comments ever
/// change.
async fn runs_settle(action: &str, rebuilt: bool) {
    let lines = lines();
    assert_eq!(lines.len(), 852);
    let reg = TagRegistry::start().await;
    let root = scratch_repo(&format!("settle-{action}-{rebuilt}"));
    let config = format!(
        "version = 1\n{ANYWAY_ALL}[moved-tags]\nimage-exact = \"{action}\"\nfloating = \"{action}\"\n"
    );
    write(&root, ".pin-toolkit.toml", &config);
    let read = || std::fs::read_to_string(root.join(CI)).unwrap();
    let old = |line: &Line| line.old.clone();

    write(&root, CI, &file(&lines, old, None));
    let out = reg.run(&root, &["gitlab-ci"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let first = read();
    same(&first, &file(&lines, old, Some(&reg)), "first run");

    // The bump changes the variables alone.
    let unpinned = file(&lines, Line::new_tags, None);
    let bumped: String = first
        .split_inclusive('\n')
        .zip(unpinned.split_inclusive('\n'))
        .map(|(held, bumped)| {
            if held.starts_with("  variables:") {
                bumped
            } else {
                held
            }
        })
        .collect();
    write(&root, CI, &bumped);
    if rebuilt {
        for (n, line) in lines.iter().enumerate() {
            let old = line.old[line.bumped];
            reg.rebuild(&format!("{}:{old}", image(n, line.bumped)));
        }
    }
    let out = reg.run(&root, &["gitlab-ci"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let second = read();
    let want = file(&lines, Line::new_tags, Some(&reg));
    same(&second, &want, "after the bump");

    let out = reg.run(&root, &["gitlab-ci", "--check"]).await;
    assert_eq!(out.code, 0, "--check: {}", out.stderr);
    let out = reg.run(&root, &["gitlab-ci"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    same(&read(), &second, "a third run");
}

#[tokio::test]
async fn runs_settle_under_warn() {
    runs_settle("warn", false).await;
}

#[tokio::test]
async fn runs_settle_under_warn_rebuilt() {
    runs_settle("warn", true).await;
}

#[tokio::test]
async fn runs_settle_under_quiet() {
    runs_settle("quiet", false).await;
}

#[tokio::test]
async fn runs_settle_under_quiet_rebuilt() {
    runs_settle("quiet", true).await;
}

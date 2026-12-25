//! V1e1d.T24/T25 (S72–S75, rows 94 and 95): one line comment that names the
//! tags of several images by position (`# 3.12, 3.13`), end to end over
//! `execute` against a registry stub. At most 40 stub runs in this binary.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;
#[path = "support/tag_registry.rs"]
mod tag_registry;

use serde_json::Value;
use support::{ANYWAY_ALL, Scratch, scratch_repo, write};
use tag_registry::{REG, TagRegistry};

const CI: &str = ".gitlab-ci.yml";
const CONFIG: &str = ".pin-toolkit.toml";
/// The two modes of a run: variables as configured, and `--no-variables`.
const MODES: [&[&str]; 2] = [&[], &["--no-variables"]];

/// Every resolve-anyway case A–C on: a tag variable a script reads too is
/// pinned at the image, which is what makes the image hold a record.
fn table() -> String {
    format!("version = 1\n{ANYWAY_ALL}")
}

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

    /// The token `reg.example.com/{image}:${var}`, unpinned.
    fn token(&self, image: &str, var: &str) -> String {
        format!("{REG}/{image}:${var}")
    }

    /// [`Self::token`] holding the digest `image:tag` has now.
    fn pinned(&self, image: &str, var: &str, tag: &str) -> String {
        let digest = self.reg.digest(&format!("{image}:{tag}"));
        format!("{}@{digest}", self.token(image, var))
    }

    /// `pin-toolkit gitlab-ci --json <mode> <extra>`: exit code and JSON.
    async fn run(&self, mode: &[&str], extra: &[&str]) -> (u8, Value) {
        let args: Vec<&str> = ["gitlab-ci", "--json"]
            .iter()
            .chain(mode)
            .chain(extra)
            .copied()
            .collect();
        let out = self.reg.run(&self.root, &args).await;
        let json = serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", out.stdout, out.stderr));
        (out.code, json)
    }
}

/// `ci.yml`: the variables, one job whose services flow line ends in
/// `comment`, and a script reading every variable.
fn ci(vars: &[(&str, &str)], services: &[&str], comment: &str) -> String {
    let defs: String = vars
        .iter()
        .map(|(n, v)| format!("  {n}: \"{v}\"\n"))
        .collect();
    let reads: String = vars.iter().map(|(n, _)| format!(" ${n}")).collect();
    format!(
        "variables:\n{defs}job:\n  services: [{}]{comment}\n  script:\n    - echo{reads}\n",
        services.join(", ")
    )
}

/// `(status, reason)` of every row, in order; "" without a reason.
fn verdicts(json: &Value) -> Vec<(String, String)> {
    let rows = json["results"].as_array().unwrap().iter();
    rows.map(|r| {
        let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
        (text("status"), text("reason"))
    })
    .collect()
}

fn statuses(json: &Value) -> Vec<String> {
    verdicts(json).into_iter().map(|(s, _)| s).collect()
}

/// S72 (row 94; amends S55): two images of one flow line with different
/// tags are pinned and the comment names both by position.
#[tokio::test]
async fn s72_two_tags_first_pin() {
    let p = Project::new("s72").await;
    let vars = [("A", "2.4.1"), ("B", "2.5.0")];
    let (api, worker) = (p.token("api", "A"), p.token("worker", "B"));
    let open = ci(&vars, &[&api, &worker], "");

    // Neither without the table nor without variables is anything written.
    p.write(CI, &open);
    p.run(&[], &[]).await;
    assert_eq!(p.read(CI), open, "without the table");
    p.write(CONFIG, &table());
    p.run(MODES[1], &[]).await;
    assert_eq!(p.read(CI), open, "--no-variables");

    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(statuses(&json), ["pinned", "pinned"], "{json}");
    let (api, worker) = (
        p.pinned("api", "A", "2.4.1"),
        p.pinned("worker", "B", "2.5.0"),
    );
    let pinned = ci(&vars, &[&api, &worker], "  # 2.4.1, 2.5.0");
    assert_eq!(p.read(CI), pinned);

    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(statuses(&json), ["ok", "ok"], "{json}");
    assert_eq!(p.read(CI), pinned, "a second run writes nothing");

    let (code, json) = p.run(&[], &["--check"]).await;
    assert_eq!(code, 0, "{json}");
}

/// S73 (row 95; amends S62, D439): a bump of one of the two tags changes
/// its digest and its item, nothing else; with the table and without it.
#[tokio::test]
async fn s73_one_tag_bumped() {
    let p = Project::new("s73").await;
    let services = |a: &str, b: &str| (p.pinned("api", "A", a), p.pinned("worker", "B", b));
    let file = |vars: (&str, &str), held: &(String, String), comment: &str| {
        ci(
            &[("A", vars.0), ("B", vars.1)],
            &[&held.0, &held.1],
            comment,
        )
    };

    let before = services("2.4.1", "2.5.0");
    let bumped = file(("2.4.1", "2.6.0"), &before, "  # 2.4.1, 2.5.0");
    let want = file(
        ("2.4.1", "2.6.0"),
        &services("2.4.1", "2.6.0"),
        "  # 2.4.1, 2.6.0",
    );
    for (config, mode) in [(false, MODES[0]), (true, MODES[0]), (false, MODES[1])] {
        let _ = std::fs::remove_file(p.root.join(CONFIG));
        if config {
            p.write(CONFIG, &table());
        }
        p.write(CI, &bumped);
        let (code, json) = p.run(mode, &["--check"]).await;
        assert_eq!(code, 1, "{config} {mode:?}: {json}");
        assert_eq!(p.read(CI), bumped, "--check writes nothing");
        let (code, json) = p.run(mode, &[]).await;
        assert_eq!(code, 0, "{config} {mode:?}: {json}");
        assert_eq!(p.read(CI), want, "{config} {mode:?}: {json}");
    }
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), want, "a second run writes nothing");

    // The first slot alone.
    let held = services("2.4.1", "2.6.0");
    p.write(CI, &file(("2.4.2", "2.6.0"), &held, "  # 2.4.1, 2.6.0"));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    let held = services("2.4.2", "2.6.0");
    let want = file(("2.4.2", "2.6.0"), &held, "  # 2.4.2, 2.6.0");
    assert_eq!(p.read(CI), want);
}

/// S73: one tag for both splits into a list when one is bumped, and the
/// list collapses again when the tags meet.
#[tokio::test]
async fn s73_from_one_tag_to_two_and_back() {
    let p = Project::new("s73-split").await;
    let file = |b: &str, held_b: &str, comment: &str| {
        let api = p.pinned("api", "A", "2.4.1");
        let worker = p.pinned("worker", "B", held_b);
        ci(&[("A", "2.4.1"), ("B", b)], &[&api, &worker], comment)
    };
    p.write(CI, &file("2.5.0", "2.4.1", "  # 2.4.1"));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), file("2.5.0", "2.5.0", "  # 2.4.1, 2.5.0"));

    p.write(CI, &file("2.4.1", "2.5.0", "  # 2.4.1, 2.5.0"));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), file("2.4.1", "2.4.1", "  # 2.4.1"));
}

/// S73 blocked neighbour: `api`'s tag moved under `block`, `worker` is
/// bumped. `worker` is re-pinned; `api` keeps digest and item, exit 1.
#[tokio::test]
async fn s73_blocked_neighbour() {
    let p = Project::new("s73-blocked").await;
    p.write(
        CONFIG,
        "version = 1\n[moved-tags]\nimage-exact = \"block\"\n",
    );
    let api = p.pinned("api", "A", "2.4.1");
    let worker = p.pinned("worker", "B", "2.5.0");
    let vars = [("A", "2.4.1"), ("B", "2.6.0")];
    let start = ci(&vars, &[&api, &worker], "  # 2.4.1, 2.5.0");
    p.reg.rebuild("api:2.4.1");
    let worker = p.pinned("worker", "B", "2.6.0");
    let want = ci(&vars, &[&api, &worker], "  # 2.4.1, 2.6.0");
    for mode in MODES {
        p.write(CI, &start);
        let (code, json) = p.run(mode, &[]).await;
        assert_eq!(code, 1, "{mode:?}: {json}");
        let rows = verdicts(&json);
        assert_eq!(rows[0].0, "unresolved", "{json}");
        assert!(rows[0].1.starts_with("tag moved: 2.4.1 was "), "{json}");
        assert_eq!(rows[1].0, "pinned", "{json}");
        assert_eq!(p.read(CI), want, "{mode:?}");
    }
}

/// A version with two components is a floating tag: `block` it.
const BLOCK_FLOATING: &str = "version = 1\n[moved-tags]\nfloating = \"block\"\n";

/// S74: a list naming more tags than the line has images (one was removed
/// by hand) is a note: `ok` while the pin is current, a moved tag after a
/// bump, never a quiet re-pin. `--accept-moved` appends the tag, and the
/// last comment is the record the next bump reads.
#[tokio::test]
async fn s74_removed_image_never_misreads() {
    let p = Project::new("s74-removed").await;
    p.write(CONFIG, BLOCK_FLOATING);
    let file = |tag: &str, held: &str, comment: &str| {
        ci(&[("A", tag)], &[&p.pinned("app", "A", held)], comment)
    };
    let current = file("3.12", "3.12", "  # 3.12, 3.13");
    p.write(CI, &current);
    let (code, json) = p.run(&[], &["--check"]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(statuses(&json), ["ok"], "{json}");

    let bumped = file("3.14", "3.12", "  # 3.12, 3.13");
    p.write(CI, &bumped);
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 1, "{json}");
    let rows = verdicts(&json);
    assert!(rows[0].1.starts_with("tag moved: 3.14 was "), "{json}");
    assert_eq!(p.read(CI), bumped, "never a quiet re-pin");

    let (code, json) = p.run(&[], &["--accept-moved"]).await;
    assert_eq!(code, 0, "{json}");
    let appended = "  # 3.12, 3.13  # 3.14";
    assert_eq!(p.read(CI), file("3.14", "3.14", appended));

    p.write(CI, &file("3.15", "3.14", appended));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(
        verdicts(&json),
        [("pinned".into(), String::new())],
        "{json}"
    );
    assert_eq!(
        p.read(CI),
        file("3.15", "3.15", "  # 3.12, 3.13  # 3.15"),
        "the next run reads the last comment"
    );
}

/// D620 per slot: after two images were swapped by hand, each item names the
/// other image's tag, and both are corrected with the same digests.
#[tokio::test]
async fn s74_swapped_images_are_relabelled() {
    let p = Project::new("s74-swapped").await;
    let api = p.pinned("api", "A", "3.12");
    let worker = p.pinned("worker", "B", "3.13");
    let vars = [("A", "3.12"), ("B", "3.13")];
    let start = ci(&vars, &[&worker, &api], "  # 3.12, 3.13");
    p.write(CI, &start);
    let (code, json) = p.run(&[], &["--check"]).await;
    assert_eq!(code, 1, "{json}");
    assert_eq!(p.read(CI), start);

    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    let row = |old: &str, new: &str| {
        let why = format!("tag comment {old} corrected to {new}, same digest");
        ("pinned".to_string(), why)
    };
    let want = [row("3.12", "3.13"), row("3.13", "3.12")];
    assert_eq!(verdicts(&json), want, "{json}");
    assert_eq!(p.read(CI), ci(&vars, &[&worker, &api], "  # 3.13, 3.12"));

    let (code, json) = p.run(&[], &["--check"]).await;
    assert_eq!(code, 0, "{json}");
}

/// S75: an image added between two pinned ones joins the list at its place.
#[tokio::test]
async fn s75_third_service_joins() {
    let p = Project::new("s75-third").await;
    p.write(CONFIG, &table());
    let api = p.pinned("api", "A", "3.12");
    let worker = p.pinned("worker", "B", "3.13");
    let tool = p.token("tool", "C");
    let vars = [("A", "3.12"), ("B", "3.13"), ("C", "3.14")];
    p.write(CI, &ci(&vars, &[&api, &tool, &worker], "  # 3.12, 3.13"));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(statuses(&json), ["ok", "pinned", "ok"], "{json}");
    let tool = p.pinned("tool", "C", "3.14");
    let want = ci(&vars, &[&api, &tool, &worker], "  # 3.12, 3.14, 3.13");
    assert_eq!(p.read(CI), want);

    p.run(&[], &[]).await;
    assert_eq!(p.read(CI), want, "a second run writes nothing");
}

/// S75: an image naming its own tag (`$REG/busybox:1.36`) holds no place in
/// the list.
#[tokio::test]
async fn s75_own_tag_image_not_listed() {
    let p = Project::new("s75-own").await;
    p.write(CONFIG, &table());
    let vars = [("A", "3.12"), ("B", "3.13"), ("REG", REG)];
    let (api, worker) = (p.token("api", "A"), p.token("worker", "B"));
    let busybox = "$REG/busybox:1.36";
    p.write(CI, &ci(&vars, &[&api, busybox, &worker], ""));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(statuses(&json), ["pinned", "pinned", "pinned"], "{json}");
    let api = p.pinned("api", "A", "3.12");
    let worker = p.pinned("worker", "B", "3.13");
    let busybox = format!("{busybox}@{}", p.reg.digest("busybox:1.36"));
    let want = ci(&vars, &[&api, &busybox, &worker], "  # 3.12, 3.13");
    assert_eq!(p.read(CI), want);

    let (code, json) = p.run(&[], &["--check"]).await;
    assert_eq!(code, 0, "{json}");
}

/// S74, R8: a hand-written note stays byte for byte, over one and over two
/// images: after a plain run, after a third image is added (its first pin is
/// refused), and with `--accept-moved`, which at most appends a tag.
#[tokio::test]
async fn s74_notes_survive() {
    let p = Project::new("s74-notes").await;
    p.write(CONFIG, &table());
    let notes = ["reviewed, ok", "approved", "latest"];
    let lines: Vec<(&str, usize)> = notes.iter().flat_map(|n| [(*n, 1), (*n, 2)]).collect();
    // The file with each line's digests as `p.reg` served them on `built`.
    let file = |first: &[String], third: bool, appended: &str| {
        let jobs: String = lines
            .iter()
            .enumerate()
            .map(|(k, &(note, images))| {
                let mut services = vec![first[k].clone()];
                if images == 2 {
                    services.push(p.pinned(&format!("b{k}"), "B", "3.13"));
                }
                if third {
                    services.push(p.token(&format!("c{k}"), "C"));
                }
                // One image: `reviewed, ok` is no record, so `--accept-moved`
                // appends the tag after it.
                let tail = if (note, images) == ("reviewed, ok", 1) {
                    appended
                } else {
                    ""
                };
                format!(
                    "j{k}:\n  services: [{}]  # {note}{tail}\n",
                    services.join(", ")
                )
            })
            .collect();
        format!(
            "variables:\n  A: \"3.12\"\n  B: \"3.13\"\n  C: \"3.14\"\n{jobs}reader:\n  script:\n    - echo $A $B $C\n"
        )
    };
    let firsts = || -> Vec<String> {
        (0..lines.len())
            .map(|k| p.pinned(&format!("a{k}"), "A", "3.12"))
            .collect()
    };
    let held = firsts();
    p.write(CI, &file(&held, false, ""));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), file(&held, false, ""), "a plain run");

    p.write(CI, &file(&held, true, ""));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), file(&held, true, ""), "a third image");
    let refused = (
        "skipped".to_string(),
        "no safe place for comment".to_string(),
    );
    let rows = verdicts(&json);
    let skipped = rows.iter().filter(|r| **r == refused).count();
    assert_eq!(skipped, lines.len(), "{json}");

    let rebuild = || {
        for k in 0..lines.len() {
            p.reg.rebuild(&format!("a{k}:3.12"));
        }
    };
    p.write(
        CONFIG,
        &format!("{}[moved-tags]\nfloating = \"block\"\n", table()),
    );

    // With the third image on every line: nothing is appended (T26c).
    rebuild();
    let (code, json) = p.run(&[], &["--accept-moved"]).await;
    assert_eq!(code, 0, "{json}");
    let held = firsts();
    assert_eq!(p.read(CI), file(&held, true, ""), "beside a third image");

    p.write(CI, &file(&held, false, ""));
    rebuild();
    let (code, json) = p.run(&[], &["--accept-moved"]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(p.read(CI), file(&firsts(), false, "  # 3.12"), "one image");
}

/// D437 by position: in a context file, each image reads its own item. A
/// current line costs no request; a bumped image alone gets a row.
#[tokio::test]
async fn list_in_context_file() {
    let p = Project::new("list-context").await;
    p.write(CONFIG, BLOCK_FLOATING);
    p.write(CI, "include:\n  - local: ctx.yml\n");
    let api = p.pinned("api", "A", "3.12");
    let worker = p.pinned("worker", "B", "3.13");
    let context = |b: &str| {
        ci(
            &[("A", "3.12"), ("B", b)],
            &[&api, &worker],
            "  # 3.12, 3.13",
        )
    };
    p.write("ctx.yml", &context("3.13"));
    let (code, json) = p.run(&[], &[CI]).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(verdicts(&json), [], "{json}");
    assert_eq!(p.reg.requests().await, Vec::<String>::new());

    p.write("ctx.yml", &context("3.14"));
    let (code, json) = p.run(&[], &[CI]).await;
    assert_eq!(code, 1, "{json}");
    let held = p.reg.digest("worker:3.13");
    let why = format!(
        "stale pin {} kept: in a context file",
        &held["sha256:".len() - 7..][..19]
    );
    assert_eq!(verdicts(&json), [("unresolved".into(), why)], "{json}");
    assert_eq!(p.read("ctx.yml"), context("3.14"));
}

/// D438 by position: an image whose token has an escape keeps its digest and
/// its item; its neighbour is re-pinned.
#[tokio::test]
async fn list_with_escaped_neighbour() {
    let p = Project::new("list-escaped").await;
    let api = p.pinned("api", "A", "3.12");
    let escaped = format!("\"{}\"", api.replacen('/', "\\/", 1));
    let worker = p.pinned("worker", "B", "3.13");
    let vars = [("A", "3.14"), ("B", "3.15")];
    p.write(CI, &ci(&vars, &[&escaped, &worker], "  # 3.12, 3.13"));
    let (code, json) = p.run(&[], &[]).await;
    assert_eq!(code, 1, "{json}");
    let worker = p.pinned("worker", "B", "3.15");
    let want = ci(&vars, &[&escaped, &worker], "  # 3.12, 3.15");
    assert_eq!(p.read(CI), want, "{json}");
    let rows = verdicts(&json);
    assert_eq!(rows[0].0, "unresolved", "{json}");
    assert!(rows[0].1.ends_with("kept: edit site has escapes"), "{json}");
    assert_eq!(rows[1], ("pinned".into(), String::new()), "a bump: {json}");
}

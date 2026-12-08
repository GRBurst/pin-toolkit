//! CI variables at the binary level (V1d-2b): groups and policy. A pinned
//! definition and its uses (S1, S3, S8, …), the rows of a group (`variable`,
//! `uses`, the human suffix), skipped groups and their reasons.
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{PASS_HOSTS, digest_of, run_pass_repo, run_tuned, scratch_repo, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The fake registry of [`run_with`]: `/h/{host}/v2/{repo}/manifests/{tag}`
/// answers [`digest_of`] `{host}/{repo}:{tag}`, and `…/tags/list` the
/// tags of `tags` (for `--update`); everything else is 404.
struct Registry {
    tags: Vec<String>,
}

impl Respond for Registry {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let Some((host, rest)) = path.strip_prefix("/h/").and_then(|r| r.split_once("/v2/")) else {
            return ResponseTemplate::new(404);
        };
        if let Some((repo, tag)) = rest.split_once("/manifests/") {
            let digest = digest_of(&format!("{host}/{repo}:{tag}"));
            return ResponseTemplate::new(200).insert_header("docker-content-digest", digest);
        }
        match rest.strip_suffix("/tags/list") {
            Some(_) => {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": self.tags }))
            }
            None => ResponseTemplate::new(404),
        }
    }
}

/// What one run of the binary left behind: its output and every file of
/// the shape after the run.
struct Ran {
    out: Output,
    files: BTreeMap<String, String>,
    /// The path of every request the registry fake received.
    requests: Vec<String>,
}

/// [`run_pass_repo`] with an env (`vars`) and a tag list for `--update`:
/// `pin-toolkit gitlab-ci <args>` over `files` (§G.1 shapes) in a fresh
/// scratch repo, against the registry fake.
fn run_with(files: &[(&str, &str)], args: &[&str], vars: &[(&str, &str)], tags: &[&str]) -> Ran {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let root = scratch_repo(&format!("groups-{}", RUNS.fetch_add(1, Ordering::SeqCst)));
    for (rel, text) in files {
        write(&root, rel, text);
    }
    let argv: Vec<&str> = std::iter::once("pin-toolkit")
        .chain(args.iter().copied())
        .collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (out, requests) = rt.block_on(async {
        let server = MockServer::start().await;
        let registry = Registry {
            tags: tags.iter().map(|t| t.to_string()).collect(),
        };
        Mock::given(path_regex(r"^/h/.+$"))
            .respond_with(registry)
            .mount(&server)
            .await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            for host in PASS_HOSTS {
                env.base_urls
                    .registry
                    .insert(host.to_string(), format!("{uri}/h/{host}"));
            }
            env.base_urls
                .gitlab
                .insert("gitlab.com".to_string(), format!("{uri}/gitlab"));
        };
        let out = run_tuned(&root, &argv, vars, tune).await;
        let seen = server.received_requests().await.unwrap_or_default();
        (
            out,
            seen.iter()
                .map(|r| r.url.path().to_string())
                .collect::<Vec<_>>(),
        )
    });
    let files = (files.iter())
        .map(|(rel, _)| {
            (
                rel.to_string(),
                std::fs::read_to_string(root.join(rel)).unwrap(),
            )
        })
        .collect();
    Ran {
        out,
        files,
        requests,
    }
}

const CI: &str = ".gitlab-ci.yml";
/// `{H}` in a fixture stands for this repository path.
const H: &str = "registry.example.com/teama-docker-dev-local";

fn pinned(reference: &str) -> String {
    format!("{reference}@{}", digest_of(reference))
}

/// One scenario, run twice over fresh copies of the fixture: for the human
/// output (and the files it leaves) and for `--json` (its rows).
struct Scene {
    human: Ran,
    before: BTreeMap<String, String>,
    rows: Vec<serde_json::Value>,
    json: String,
}

/// Runs `pin-toolkit <args>` over `files` (`{H}` expanded), human and `--json`.
fn look(files: &[(&str, &str)], args: &[&str], vars: &[(&str, &str)], tags: &[&str]) -> Scene {
    let files: Vec<(&str, String)> = files
        .iter()
        .map(|(rel, text)| (*rel, text.replace("{H}", H)))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(rel, text)| (*rel, text.as_str()))
        .collect();
    let human = run_with(&files, args, vars, tags);
    let mut json_args = args.to_vec();
    json_args.insert(1, "--json");
    let json = run_with(&files, &json_args, vars, tags);
    assert_eq!(
        human.out.code, json.out.code,
        "{}\n{}",
        human.out.stderr, json.out.stderr
    );
    assert_eq!(human.files, json.files);
    let doc: serde_json::Value = serde_json::from_str(&json.out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", json.out.stdout));
    let rows = doc["results"].as_array().expect("results").clone();
    let pretty = serde_json::to_string_pretty(&doc).unwrap();
    let before = files
        .iter()
        .map(|(rel, text)| (rel.to_string(), text.to_string()))
        .collect();
    Scene {
        human,
        before,
        rows,
        json: pretty,
    }
}

/// [`look`], and the run's human output, JSON and edited files as insta
/// snapshots `variables_groups__{name}__{human,json,files}`.
fn scenario(
    name: &str,
    files: &[(&str, &str)],
    args: &[&str],
    vars: &[(&str, &str)],
    tags: &[&str],
) -> Scene {
    let scene = look(files, args, vars, tags);
    scene.snapshots(name);
    scene
}

impl Scene {
    fn snapshots(&self, name: &str) {
        let out = &self.human.out;
        let human = format!(
            "exit {}\n--- stdout\n{}--- stderr\n{}",
            out.code, out.stdout, out.stderr
        );
        insta::assert_snapshot!(format!("{name}__human"), human);
        insta::assert_snapshot!(format!("{name}__json"), &self.json);
        let mut edits = String::new();
        for (file, before) in &self.before {
            match &self.human.files[file] {
                after if after == before => edits.push_str(&format!("=== {file}: unchanged\n")),
                after => edits.push_str(&format!("=== {file}\n{after}")),
            }
        }
        insta::assert_snapshot!(format!("{name}__files"), edits);
    }

    fn code(&self) -> u8 {
        self.human.out.code
    }

    fn before(&self, file: &str) -> &str {
        &self.before[file]
    }

    fn after(&self, file: &str) -> &str {
        &self.human.files[file]
    }

    /// No file of the fixture was changed.
    fn untouched(&self) -> bool {
        self.before == self.human.files
    }

    /// The row at `file:line`; exactly one exists.
    fn row(&self, at: &str) -> &serde_json::Value {
        let hits: Vec<_> = (self.rows.iter())
            .filter(|r| format!("{}:{}", r["file"].as_str().unwrap(), r["line"]) == at)
            .collect();
        assert_eq!(hits.len(), 1, "rows at {at}: {}", self.human.out.stdout);
        hits[0]
    }

    /// The row at `at` (`file:line`) has this status and reason, in the
    /// JSON and in its human line.
    fn expect(&self, at: &str, status: &str, reason: Option<&str>) {
        let row = self.row(at);
        assert_eq!(row["status"], status, "{}", self.human.out.stdout);
        assert_eq!(row["reason"].as_str(), reason, "{}", self.human.out.stdout);
        let why = reason.map(|r| format!(" ({r})")).unwrap_or_default();
        let line = format!(
            "{at}  {}:{}  {status}{why}  ",
            row["plugin"].as_str().unwrap(),
            row["kind"].as_str().unwrap()
        );
        assert!(
            self.human.out.stdout.lines().any(|l| l.starts_with(&line)),
            "no `{line}` in:\n{}",
            self.human.out.stdout
        );
    }

    /// The variable and the use sites (`file:line`) the row at `at` names.
    fn group(&self, at: &str) -> (String, Vec<String>) {
        let row = self.row(at);
        let uses = row["uses"].as_array().expect("uses").iter();
        let uses = uses
            .map(|u| format!("{}:{}", u["file"].as_str().unwrap(), u["line"]))
            .collect();
        (
            row["variable"].as_str().expect("variable").to_string(),
            uses,
        )
    }

    /// The run again over the files this one left behind.
    fn again(&self, args: &[&str]) -> Scene {
        let files: Vec<(&str, &str)> = self
            .human
            .files
            .iter()
            .map(|(f, t)| (f.as_str(), t.as_str()))
            .collect();
        look(&files, args, &[], &[])
    }
}

// Fixtures the scenarios share (`{H}`: see [`H`]); line numbers are asserted below.
/// S1's definition, `include`d use second.
const S1_CI: &str = "include:\n  - local: .gitlab/ci/b.yml\nvariables:\n  GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26\na:\n  image: $GO_IMAGE\n";
const S1_B: &str = "b:\n  image: $GO_IMAGE\n";
const S3_CI: &str = "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\n";
const S5_CI: &str = "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\n  script:\n    - echo $APP_VERSION\n";
const S10_CI: &str =
    "variables:\n  REG: {H}\n  TAG: \"1.2.0\"\n  IMG: \"$REG/app:$TAG\"\na:\n  image: $IMG\n";
/// V1d2b.T21 (S1 minimal): the binary runs the project pass. Two uses of
/// one image variable pin its definition once, as one row; the use sites
/// keep their bytes.
#[test]
fn pass_enabled_pins_definition() {
    let text = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";
    let (out, after) = run_pass_repo(&[(".gitlab-ci.yml", text)], &["gitlab-ci"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let old = "ghcr.io/teamc/golang:1.26";
    let pinned = format!("{old}@{}", digest_of(old));
    assert_eq!(after[".gitlab-ci.yml"], text.replace(old, &pinned));
    let rows: Vec<&str> = (out.stdout.lines())
        .filter(|l| l.contains("  gitlab-ci:"))
        .collect();
    assert_eq!(rows.len(), 1, "{}", out.stdout);
    let suffix = "  ($GO_IMAGE used at .gitlab-ci.yml:4, .gitlab-ci.yml:6)";
    assert!(
        rows[0].starts_with(".gitlab-ci.yml:2  gitlab-ci:image  pinned  ")
            && rows[0].ends_with(suffix),
        "{}",
        out.stdout
    );
}

fn uses(sites: &[&str]) -> Vec<String> {
    sites.iter().map(|s| s.to_string()).collect()
}

/// V1d2b.T27 (S1): one image variable, two jobs, one of them in a local
/// include. One row `pinned` at the definition, naming both uses; only the
/// definition's bytes change.
#[test]
fn s01_shared_image_variable() {
    let files = [(CI, S1_CI), (".gitlab/ci/b.yml", S1_B)];
    let s = scenario("s01", &files, &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:4", "pinned", None);
    let uses = uses(&[".gitlab-ci.yml:6", ".gitlab/ci/b.yml:2"]);
    assert_eq!(s.group(".gitlab-ci.yml:4"), ("GO_IMAGE".to_string(), uses));
    let old = "registry.example.com/teamc-docker-virtual/golang:1.26";
    assert_eq!(s.after(CI), s.before(CI).replace(old, &pinned(old)));
    assert_eq!(s.after(".gitlab/ci/b.yml"), S1_B);
}

/// V1d2b.T27 (S2): a definition that already carries the current digest is
/// `ok` at the definition; nothing is written.
#[test]
fn s02_already_pinned_ok() {
    let image = "registry.example.com/teamc-docker-virtual/portal-e2e:pw1.50.0";
    let ci = format!(
        "variables:\n  E2E_IMAGE: {}\na:\n  image: $E2E_IMAGE\n",
        pinned(image)
    );
    let s = scenario("s02", &[(CI, &ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "ok", None);
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        ("E2E_IMAGE".to_string(), uses(&[".gitlab-ci.yml:4"]))
    );
    assert!(s.untouched());
}

/// V1d2b.T27 (S3): the tag is a variable (class `variable-part`, on by
/// default): the definition gains the digest, the use keeps its bytes.
#[test]
fn s03_tag_variable_part() {
    let s = scenario("s03", &[(CI, S3_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        ("TAG".to_string(), uses(&[".gitlab-ci.yml:4"]))
    );
    let row = s.row(".gitlab-ci.yml:2");
    let digest = digest_of(&format!("{H}/app:1.2.0"));
    assert_eq!(
        (row["old"].as_str(), row["new"].as_str()),
        (Some("1.2.0"), Some(format!("1.2.0@{digest}").as_str()))
    );
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("\"1.2.0\"", &format!("\"1.2.0@{digest}\""))
    );
}

/// V1d2b.T27 (S10): `IMG: "$REG/app:$TAG"` read only by the image is part of
/// one reference: pinned at `TAG`, where the reference ends (VD36).
#[test]
fn s10_composed_definition_tag() {
    let s = scenario("s10", &[(CI, S10_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:3", "pinned", None);
    assert_eq!(
        s.group(".gitlab-ci.yml:3"),
        ("TAG".to_string(), uses(&[".gitlab-ci.yml:6"]))
    );
    let digest = digest_of(&format!("{H}/app:1.2.0"));
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("\"1.2.0\"", &format!("\"1.2.0@{digest}\""))
    );
}

/// V1d2b.T27 (S11): `--update` on S3 moves the tag at its definition.
#[test]
fn s11_update_at_tag() {
    let s = scenario(
        "s11",
        &[(CI, S3_CI)],
        &["gitlab-ci", "--update"],
        &[],
        &["1.2.0", "1.3.0"],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "updated", None);
    let digest = digest_of(&format!("{H}/app:1.3.0"));
    assert_eq!(
        s.row(".gitlab-ci.yml:2")["new"].as_str(),
        Some(format!("1.3.0@{digest}").as_str())
    );
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("\"1.2.0\"", &format!("\"1.3.0@{digest}\""))
    );
}

/// V1d2b.T27 (S15): a second run over what the first one left changes
/// nothing, and every row is `ok` or `skipped`.
#[test]
fn s15_second_run_edits_nothing() {
    /// (name, does the first run edit, files)
    type Fixture<'a> = (&'a str, bool, Vec<(&'a str, &'a str)>);
    let fixtures: [Fixture; 4] = [
        ("s01", true, vec![(CI, S1_CI), (".gitlab/ci/b.yml", S1_B)]),
        ("s03", true, vec![(CI, S3_CI)]),
        ("s10", true, vec![(CI, S10_CI)]),
        ("s05", false, vec![(CI, S5_CI)]),
    ];
    for (name, edits, files) in fixtures {
        let first = look(&files, &["gitlab-ci"], &[], &[]);
        assert_eq!(first.code(), 0, "{name}: {}", first.human.out.stderr);
        assert_eq!(
            !first.untouched(),
            edits,
            "{name}: {}",
            first.human.out.stdout
        );
        let second = first.again(&["gitlab-ci"]);
        assert_eq!(second.code(), 0, "{name}: {}", second.human.out.stderr);
        assert!(second.untouched(), "{name}: the second run edited a file");
        assert!(
            !second.rows.is_empty(),
            "{name}: {}",
            second.human.out.stdout
        );
        for row in &second.rows {
            assert!(
                ["ok", "skipped"].contains(&row["status"].as_str().unwrap()),
                "{name}: {row}"
            );
        }
        if name == "s01" {
            second.snapshots("s15");
        }
    }
}

/// V1d2b.T27 (row 19): `$G` in five jobs is one row with five uses, and the
/// registry is asked once.
#[test]
fn row19_one_lookup_five_uses() {
    let jobs: String = (1..=5).map(|n| format!("j{n}:\n  image: $G\n")).collect();
    let ci = format!("variables:\n  G: {{H}}/g:1\n{jobs}");
    let s = look(&[(CI, &ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    let sites: Vec<String> = (0..5)
        .map(|n| format!(".gitlab-ci.yml:{}", 4 + 2 * n))
        .collect();
    assert_eq!(s.group(".gitlab-ci.yml:2"), ("G".to_string(), sites));
    let row = (s.human.out.stdout.lines())
        .find(|l| l.contains("  gitlab-ci:image  "))
        .unwrap();
    assert!(
        row.ends_with(
            "($G used at .gitlab-ci.yml:4, .gitlab-ci.yml:6, .gitlab-ci.yml:8, … +2 more)"
        ),
        "{row}"
    );
    assert_eq!(
        s.human.requests,
        ["/h/registry.example.com/v2/teama-docker-dev-local/g/manifests/1"]
    );
}

// T28: groups that are not pinned, and why.
/// S4's `TAG`: two artifacts; `c` is a literal beside them.
const S4_CI: &str = "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\nb:\n  image: {H}/worker:$TAG\nc:\n  image: {H}/other:2.0\n";
const S18_CI: &str = "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n";
const S19_CI: &str =
    "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n";
const S20_CI: &str =
    "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-$CI_COMMIT_TAG\nb:\n  image: {H}/app:$V\n";
/// S25 and row 57: the definitions live in a context file.
const CONTEXT_CI: &str = "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\nworker:\n  image: {H}/worker:$TAG\n";
const CONTEXT_VARS: &str = "variables:\n  TAG: \"1.2.0\"\n";

/// V1d2b.T28 (S4): one variable, two artifacts: `unresolved` at the
/// definition, nothing written for it, the literal beside it still pinned,
/// exit 1.
#[test]
fn s04_two_artifacts_unresolved() {
    let s = scenario("s04", &[(CI, S4_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 1, "{}", s.human.out.stderr);
    let why = format!(
        "$TAG is used for different artifacts: {H}/app:$TAG (.gitlab-ci.yml:4), {H}/worker:$TAG (.gitlab-ci.yml:6)"
    );
    s.expect(".gitlab-ci.yml:2", "unresolved", Some(&why));
    s.expect(".gitlab-ci.yml:8", "pinned", None);
    let literal = format!("{H}/other:2.0");
    assert_eq!(
        s.after(CI),
        s.before(CI).replace(&literal, &pinned(&literal))
    );
}

/// V1d2b.T28 (row 16): the group row of S4 on its own: the variable, both
/// uses, no new text; the file is not touched.
#[test]
fn row16_one_variable_two_artifacts() {
    let ci =
        "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\nb:\n  image: {H}/worker:$TAG\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 1, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = format!(
        "$TAG is used for different artifacts: {H}/app:$TAG (.gitlab-ci.yml:4), {H}/worker:$TAG (.gitlab-ci.yml:6)"
    );
    s.expect(".gitlab-ci.yml:2", "unresolved", Some(&why));
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        (
            "TAG".to_string(),
            uses(&[".gitlab-ci.yml:4", ".gitlab-ci.yml:6"])
        )
    );
    assert!(s.row(".gitlab-ci.yml:2")["new"].is_null());
    assert!(s.untouched());
}

/// V1d2b.T28 (S5): a variable that an image and a script both read is
/// `skipped`, naming the other reader; nothing is written.
#[test]
fn s05_also_used_skipped() {
    let s = scenario("s05", &[(CI, S5_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$APP_VERSION is also used at .gitlab-ci.yml:6 (script)"),
    );
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        ("APP_VERSION".to_string(), uses(&[".gitlab-ci.yml:4"]))
    );
    assert!(s.untouched());
}

/// V1d2b.T28 (row 17): the Ex1 shape: the image tag is also the tag of a
/// build and a push in `script`.
#[test]
fn row17_also_read_by_a_push_tag() {
    let ci = "variables:\n  APP_VERSION: \"1.2.0\"\nbuild:\n  image: {H}/app:$APP_VERSION\n  script:\n    - docker build -t {H}/app:$APP_VERSION .\n    - docker push {H}/app:$APP_VERSION\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$APP_VERSION is also used at .gitlab-ci.yml:6 (script)"),
    );
    assert!(s.untouched());
}

/// V1d2b.T28 (S18): `PUSH_ARGS` reads `$TAG` and a script reads
/// `PUSH_ARGS`: `TAG` is also used there.
#[test]
fn s18_push_args_reader() {
    let s = scenario("s18", &[(CI, S18_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$TAG is also used at .gitlab-ci.yml:3 ($PUSH_ARGS)"),
    );
    assert!(s.untouched());
}

/// V1d2b.T28 (S19): `TC_IMAGE` reads `$TAG` and nothing reads `TC_IMAGE`:
/// it is read through the environment.
#[test]
fn s19_env_only_reader() {
    let s = scenario("s19", &[(CI, S19_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why =
        "$TAG is also used at .gitlab-ci.yml:3 ($TC_IMAGE, read only through the environment)";
    s.expect(".gitlab-ci.yml:2", "skipped", Some(why));
    assert!(s.untouched());
}

/// V1d2b.T28 (S20): a sibling use that cannot be resolved blocks the
/// definition; the sibling is skipped for its own reason; nothing is written.
#[test]
fn s20_unresolvable_sibling() {
    let s = scenario("s20", &[(CI, S20_CI)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    let why = "$V is also used at .gitlab-ci.yml:4, which cannot be resolved ($CI_COMMIT_TAG is set at run time)";
    s.expect(".gitlab-ci.yml:2", "skipped", Some(why));
    s.expect(
        ".gitlab-ci.yml:4",
        "skipped",
        Some("$CI_COMMIT_TAG is set at run time"),
    );
    assert!(s.untouched());
}

/// V1d2b.T28 (row 55): the same for a service that reads `$V` beside an
/// image that does.
#[test]
fn row55_unresolvable_service_sibling() {
    let ci = "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V\n  services:\n    - {H}/db:$V-$CI_COMMIT_SHA\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    let why = "$V is also used at .gitlab-ci.yml:6, which cannot be resolved ($CI_COMMIT_SHA is set at run time)";
    s.expect(".gitlab-ci.yml:2", "skipped", Some(why));
    s.expect(
        ".gitlab-ci.yml:6",
        "skipped",
        Some("$CI_COMMIT_SHA is set at run time"),
    );
    assert_eq!(s.row(".gitlab-ci.yml:6")["kind"], "service");
    assert!(s.untouched());
}

/// V1d2b.T28 (S25): the conflict wins over the context skip: `TAG` is
/// defined in a file outside the run, two artifacts read it: `unresolved`
/// at the first use in the run.
#[test]
fn s25_conflict_in_context() {
    let files = [(CI, CONTEXT_CI), ("vars.yml", CONTEXT_VARS)];
    let s = scenario("s25", &files, &["gitlab-ci", CI], &[], &[]);
    assert_eq!(s.code(), 1, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = format!(
        "$TAG is used for different artifacts: {H}/app:$TAG (.gitlab-ci.yml:4), {H}/worker:$TAG (.gitlab-ci.yml:6)"
    );
    s.expect(".gitlab-ci.yml:4", "unresolved", Some(&why));
    assert!(s.untouched());
}

/// V1d2b.T28 (row 57): conflict and context at once, and a frozen
/// definition (the `options` form) in the context file: both are
/// `unresolved`, never `skipped` (VD38).
#[test]
fn row57_conflict_beats_context_and_frozen() {
    let ci = format!("{CONTEXT_CI}x:\n  image: {{H}}/x:$F\ny:\n  image: {{H}}/y:$F\n");
    let vars = format!("{CONTEXT_VARS}  F:\n    value: \"1\"\n    options: [\"1\", \"2\"]\n");
    let s = look(
        &[(CI, &ci), ("vars.yml", &vars)],
        &["gitlab-ci", CI],
        &[],
        &[],
    );
    assert_eq!(s.code(), 1, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    let tag = format!(
        "$TAG is used for different artifacts: {H}/app:$TAG (.gitlab-ci.yml:4), {H}/worker:$TAG (.gitlab-ci.yml:6)"
    );
    let frozen = format!(
        "$F is used for different artifacts: {H}/x:$F (.gitlab-ci.yml:8), {H}/y:$F (.gitlab-ci.yml:10)"
    );
    s.expect(".gitlab-ci.yml:4", "unresolved", Some(&tag));
    s.expect(".gitlab-ci.yml:8", "unresolved", Some(&frozen));
    assert!(s.untouched());
}

/// V1d2b.T28 (row 35b): one template use, jobs that set `TAG` differently:
/// `unresolved` at the template's use site (rule 4); nothing is written.
#[test]
fn row35b_template_use_per_job_artifacts() {
    let ci = ".tpl:\n  image: {H}/app:$TAG-alpine\na:\n  extends: .tpl\n  variables:\n    TAG: \"1.0\"\nb:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 1, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = format!(
        "resolves to different artifacts per job: {H}/app:1.0-alpine (job a), {H}/app:2.0-alpine (job b)"
    );
    s.expect(".gitlab-ci.yml:2", "unresolved", Some(&why));
    assert!(s.untouched());
}

/// V1d2b.T28 (row 53): `PUSH_ARGS` read by a script and by `after_script`
/// (`${…}` form): `TAG` is also used at the definition of `PUSH_ARGS`.
#[test]
fn row53_definition_read_by_a_non_target() {
    let ci = "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\napp:\n  image: {H}/app:$TAG\n  script:\n    - docker build $PUSH_ARGS .\n  after_script:\n    - echo ${PUSH_ARGS}\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$TAG is also used at .gitlab-ci.yml:3 ($PUSH_ARGS)"),
    );
    assert!(s.untouched());
}

/// V1d2b.T28 (row 54): the same, job-level definitions, `TC_IMAGE` read by
/// nothing in the files (testcontainers).
#[test]
fn row54_definition_read_by_nothing() {
    let ci = "app:\n  variables:\n    TAG: \"1.2.0\"\n    TC_IMAGE: \"{H}/app:$TAG\"\n  image: {H}/app:$TAG\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why =
        "$TAG is also used at .gitlab-ci.yml:4 ($TC_IMAGE, read only through the environment)";
    s.expect(".gitlab-ci.yml:3", "skipped", Some(why));
    assert!(s.untouched());
}

// T29: policy: the classes, the rules and what an `off` use does to its group.
/// A repository file with one `[[pin.rules]]` entry per `(what, where)`, all `off`.
fn off_rules(rules: &[(Option<&str>, Option<&str>)]) -> String {
    let mut toml = String::from("version = 1\n");
    for (what, where_) in rules {
        toml.push_str("[[pin.rules]]\n");
        if let Some(what) = what {
            toml.push_str(&format!("what = \"{what}\"\n"));
        }
        if let Some(where_) = where_ {
            toml.push_str(&format!("where = \"{where_}\"\n"));
        }
        toml.push_str("style = \"off\"\n");
    }
    toml
}

const CONFIG: &str = ".pin-toolkit.toml";
/// S16's fixture: S1 (`GO_IMAGE`), S3 (`TAG`), a use that composes in the
/// text (`$REG/app:1.2`) and a literal.
const S16_CI: &str = "variables:\n  REG: {H}\n  GO_IMAGE: {H}/golang:1.26\n  TAG: \"1.2.0\"\na:\n  image: $GO_IMAGE\nb:\n  image: {H}/app:$TAG\nc:\n  image: $REG/app:1.2\nd:\n  image: {H}/lit:3.0\n";
/// S17's: S1 and S3 in one file.
const S17_CI: &str = "variables:\n  GO_IMAGE: {H}/golang:1.26\n  TAG: \"1.2.0\"\na:\n  image: $GO_IMAGE\nb:\n  image: {H}/app:$TAG\n";
/// `TAG` read by an image and by a service (S35, rows 56 and 65).
const S35_CI: &str =
    "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\n  services:\n    - {H}/app:$TAG\n";

/// V1d2b.T29 (S7): a job variable of the name of a top-level one: each
/// definition is pinned for the jobs that read it.
#[test]
fn s07_job_override() {
    let ci = "variables:\n  TAG: \"1.0\"\na:\n  image: {H}/app:$TAG\nb:\n  variables:\n    TAG: \"2.0\"\n  image: {H}/app:$TAG\n";
    let s = scenario("s07", &[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    s.expect(".gitlab-ci.yml:7", "pinned", None);
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        ("TAG".to_string(), uses(&[".gitlab-ci.yml:4"]))
    );
    assert_eq!(
        s.group(".gitlab-ci.yml:7"),
        ("TAG".to_string(), uses(&[".gitlab-ci.yml:8"]))
    );
    let (one, two) = (
        digest_of(&format!("{H}/app:1.0")),
        digest_of(&format!("{H}/app:2.0")),
    );
    let want = s
        .before(CI)
        .replace("\"1.0\"", &format!("\"1.0@{one}\""))
        .replace("\"2.0\"", &format!("\"2.0@{two}\""));
    assert_eq!(s.after(CI), want);
}

/// V1d2b.T29 (S12): the definition is in an include that is not in the
/// run's files: skipped at the use site, nothing written, also not the
/// context file.
#[test]
fn s12_context_definition_skipped() {
    let ci = "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\n";
    let s = scenario(
        "s12",
        &[(CI, ci), ("vars.yml", CONTEXT_VARS)],
        &["gitlab-ci", CI],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:4",
        "skipped",
        Some("$TAG is defined in vars.yml, which is not in this run's files"),
    );
    assert!(s.untouched());
}

/// V1d2b.T29 (row 45): the same for an image variable read twice: one row,
/// at the first use.
#[test]
fn row45_definition_in_a_context_file() {
    let ci = "include:\n  - local: vars.yml\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";
    let vars = "variables:\n  GO_IMAGE: {H}/g:1\n";
    let s = look(
        &[(CI, ci), ("vars.yml", vars)],
        &["gitlab-ci", CI],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:4",
        "skipped",
        Some("$GO_IMAGE is defined in vars.yml, which is not in this run's files"),
    );
    assert!(s.untouched());
}

/// S16's expectations, whichever way both variable classes are off: the
/// definitions are skipped for `why`; the use that composes in the text and
/// the literal are pinned at their own sites.
fn both_classes_off(
    name: &str,
    files: &[(&str, &str)],
    args: &[&str],
    vars: &[(&str, &str)],
    why: [&str; 2],
) {
    let s = scenario(name, files, args, vars, &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 4, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:3", "skipped", Some(why[0]));
    s.expect(".gitlab-ci.yml:4", "skipped", Some(why[1]));
    s.expect(".gitlab-ci.yml:10", "pinned", None);
    s.expect(".gitlab-ci.yml:12", "pinned", None);
    let (app, lit) = (format!("{H}/app:1.2"), format!("{H}/lit:3.0"));
    let want = s
        .before(CI)
        .replace("$REG/app:1.2", &format!("$REG/app:1.2@{}", digest_of(&app)));
    assert_eq!(s.after(CI), want.replace(&lit, &pinned(&lit)));
}

/// V1d2b.T29 (S16, rule): a category rule per class.
#[test]
fn s16_both_classes_off_rule() {
    let rules = off_rules(&[(None, Some("variable")), (None, Some("variable-part"))]);
    let files = [(CI, S16_CI), (CONFIG, rules.as_str())];
    let why = [
        "pinning off by pin.rules[0] in repo",
        "pinning off by pin.rules[1] in repo",
    ];
    both_classes_off("s16_rule", &files, &["gitlab-ci"], &[], why);
}

/// V1d2b.T29 (S16, env): `PIN_TOOLKIT_VARIABLES=false`.
#[test]
fn s16_both_classes_off_env() {
    let why = ["pinning off by PIN_TOOLKIT_VARIABLES"; 2];
    both_classes_off(
        "s16_env",
        &[(CI, S16_CI)],
        &["gitlab-ci"],
        &[("PIN_TOOLKIT_VARIABLES", "false")],
        why,
    );
}

/// V1d2b.T29 (S16, flag; PT-C14, run half): `--no-variables`.
#[test]
fn s16_both_classes_off_flag() {
    let why = ["pinning off by --no-variables"; 2];
    both_classes_off(
        "s16_flag",
        &[(CI, S16_CI)],
        &["gitlab-ci", "--no-variables"],
        &[],
        why,
    );
}

/// V1d2b.T29 (S17): only `variable-part` off: `TAG` is skipped, `GO_IMAGE`
/// is still pinned.
#[test]
fn s17_variable_part_off() {
    let rules = off_rules(&[(None, Some("variable-part"))]);
    let s = scenario(
        "s17",
        &[(CI, S17_CI), (CONFIG, &rules)],
        &["gitlab-ci"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    s.expect(
        ".gitlab-ci.yml:3",
        "skipped",
        Some("pinning off by pin.rules[0] in repo"),
    );
    let image = format!("{H}/golang:1.26");
    assert_eq!(s.after(CI), s.before(CI).replace(&image, &pinned(&image)));
}

/// V1d2b.T29 (S35): a rule that switches `gitlab-ci:service` off turns the
/// service use into a reader: `TAG` is skipped, naming the rule.
#[test]
fn s35_service_style_off_reader() {
    let rules = off_rules(&[(Some("gitlab-ci:service"), None)]);
    let s = scenario(
        "s35",
        &[(CI, S35_CI), (CONFIG, &rules)],
        &["gitlab-ci"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = "$TAG is also used at .gitlab-ci.yml:6 (pinning off by pin.rules[0] in repo)";
    s.expect(".gitlab-ci.yml:2", "skipped", Some(why));
    assert!(s.untouched());
}

/// V1d2b.T29 (row 18): a use that an `ignore` pattern drops is a reader too.
#[test]
fn row18_ignored_use_is_a_reader() {
    let ci = "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\nb:\n  image: {H}/other/app:$TAG\n";
    let config = "version = 1\n[plugins.gitlab-ci]\nignore = [\"{H}/other/*\"]\n";
    let s = look(&[(CI, ci), (CONFIG, config)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$TAG is also used at .gitlab-ci.yml:6 (ignored)"),
    );
    assert!(s.untouched());
}

/// V1d2b.T29 (row 49): `image-paths` on a definition scalar is an explicit
/// use: pinned although a script reads the variable too (rule 2 waived,
/// VD11). A variable beside it that only an image and a script read stays
/// skipped, and without the key the first is not a target at all.
#[test]
fn row49_image_path_on_a_definition() {
    let ci = "variables:\n  TOOLS_IMAGE: {H}/tools:1.0\n  OTHER_IMAGE: {H}/other:1.0\na:\n  image: $OTHER_IMAGE\n  script:\n    - echo $TOOLS_IMAGE $OTHER_IMAGE\n";
    let s = look(
        &[(CI, ci)],
        &["gitlab-ci", "--image-path", "variables.TOOLS_IMAGE"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 2, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    s.expect(
        ".gitlab-ci.yml:3",
        "skipped",
        Some("$OTHER_IMAGE is also used at .gitlab-ci.yml:7 (script)"),
    );
    let tools = format!("{H}/tools:1.0");
    assert_eq!(s.after(CI), s.before(CI).replace(&tools, &pinned(&tools)));
    let without = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(without.rows.len(), 1, "{}", without.human.out.stdout);
    without.expect(
        ".gitlab-ci.yml:3",
        "skipped",
        Some("$OTHER_IMAGE is also used at .gitlab-ci.yml:7 (script)"),
    );
}

/// M1 (T39c, final review 2b; README's waiver example): `image-paths`
/// names `IMG`'s own scalar and `b` reads `IMG` whole, so `docker pull $IMG`
/// reads the value the group pins: waived, pinned once at the definition.
/// Without the key the script still blocks.
#[test]
fn row49_image_path_on_the_definition_an_image_reads() {
    let ci =
        "variables:\n  IMG: {H}/app:1.0\na:\n  script: [docker pull $IMG]\nb:\n  image: $IMG\n";
    let s = look(
        &[(CI, ci)],
        &["gitlab-ci", "--image-path", "variables.IMG"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:2", "pinned", None);
    let app = format!("{H}/app:1.0");
    assert_eq!(s.after(CI), s.before(CI).replace(&app, &pinned(&app)));
    let without = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(without.rows.len(), 1, "{}", without.human.out.stdout);
    without.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("$IMG is also used at .gitlab-ci.yml:4 (script)"),
    );
}

/// S-H1 (T39f, spot-check of the T39 fixes): a forwarding occurrence (a
/// trigger's stand-in for the child or downstream readers this version does
/// not model, VD19) is never waived by an explicit use (VD11): the child's
/// `mirror.example.com/base/$IMG` would get the digest of another repository.
/// So `image-paths` on the definition (`variables.IMG`, the M1 shape) and on
/// an explicit use (`variables.TOOLS: $IMG`, already open before T39) both
/// skip `IMG`, for a child include and for a downstream project alike.
#[test]
fn row49_image_path_forwarded_variable_is_never_waived() {
    let child = "c:\n  image: mirror.example.com/base/$IMG\n";
    let include = (
        "  trigger:\n    include: /child.yml\n",
        "child pipeline child.yml",
    );
    let project = (
        "  trigger:\n    project: grp/deploy\n",
        "downstream grp/deploy (not followed in this version)",
    );
    let declared = (
        "variables:\n  IMG: {H}/app:1.0\na:\n  image: $IMG\n",
        "IMG",
        7,
    );
    let explicit = (
        "variables:\n  IMG: {H}/app:1.0\n  TOOLS: $IMG\na:\n  image: $TOOLS\n",
        "TOOLS",
        8,
    );
    for (head, path, at) in [declared, explicit] {
        for (trigger, to) in [include, project] {
            let ci = format!("{head}t:\n{trigger}");
            let path = format!("variables.{path}");
            let s = look(
                &[(CI, &ci), ("child.yml", child)],
                &["gitlab-ci", "--image-path", &path],
                &[],
                &[],
            );
            let why = format!("$IMG is also used at .gitlab-ci.yml:{at} (forwarded to {to})");
            s.expect(".gitlab-ci.yml:2", "skipped", Some(&why));
            assert!(s.untouched(), "{ci}\n{}", s.human.out.stdout);
        }
    }
}

const ROW50_CI: &str = "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-alpine\n";

/// V1d2b.T29 (row 50, VD13): a tag that spans the variable and literal text
/// is pinned, never updated: the pin lands at the use site.
#[test]
fn row50_tag_spanning_parts_is_pinned_without_update() {
    let s = look(&[(CI, ROW50_CI)], &["gitlab-ci"], &[], &["1.2.0-alpine"]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:4", "pinned", None);
    let digest = digest_of(&format!("{H}/app:1.2.0-alpine"));
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("$V-alpine", &format!("$V-alpine@{digest}"))
    );
}

/// V1d2b.T29 (row 50, VD13) with `--update` and a newer tag in the registry:
/// pinned, not updated. RED at the build this lane tests: the run answers
/// `unresolved (internal: the range crosses parts of the value)`, exit 1
/// (`route.rs`); the spec row and VD13 say pin only.
#[test]
fn row50_update_spanning_parts_pins_only() {
    let tags = ["1.2.0-alpine", "1.3.0-alpine", "1.3.0"];
    let s = look(&[(CI, ROW50_CI)], &["gitlab-ci", "--update"], &[], &tags);
    assert_eq!(s.code(), 0, "{}", s.human.out.stdout);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:4", "pinned", None);
    let digest = digest_of(&format!("{H}/app:1.2.0-alpine"));
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("$V-alpine", &format!("$V-alpine@{digest}"))
    );
}

/// V1d2b.T29 (row 52): `IMG` reads `$REG` and `$TAG` and only images read
/// `IMG`: one reference, pinned at `TAG` (`variable-part`), both uses named.
#[test]
fn row52_composed_definition_read_by_targets() {
    let ci = "variables:\n  REG: {H}\n  TAG: \"1.2.0\"\n  IMG: \"$REG/app:$TAG\"\na:\n  image: $IMG\nb:\n  image: $IMG\n";
    let s = look(&[(CI, ci)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(".gitlab-ci.yml:3", "pinned", None);
    assert_eq!(
        s.group(".gitlab-ci.yml:3"),
        (
            "TAG".to_string(),
            uses(&[".gitlab-ci.yml:6", ".gitlab-ci.yml:8"])
        )
    );
    let digest = digest_of(&format!("{H}/app:1.2.0"));
    assert_eq!(
        s.after(CI),
        s.before(CI)
            .replace("\"1.2.0\"", &format!("\"1.2.0@{digest}\""))
    );
}

/// V1d2b.T29 (row 56): a category rule that is `off` for the service use
/// only (`variable-part`): that use reads `$TAG` and does not pin it, so the
/// definition `TAG` is skipped.
#[test]
fn row56_off_use_of_a_chain_is_a_reader() {
    let ci = "variables:\n  REG: {H}\n  TAG: \"1.2.0\"\n  IMG: \"$REG/app:$TAG\"\na:\n  image: $IMG\nb:\n  services:\n    - $REG/app:$TAG\n";
    let rules = off_rules(&[(Some("gitlab-ci:service"), Some("variable-part"))]);
    let s = look(&[(CI, ci), (CONFIG, &rules)], &["gitlab-ci"], &[], &[]);
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = "$TAG is also used at .gitlab-ci.yml:9 (pinning off by pin.rules[0] in repo)";
    s.expect(".gitlab-ci.yml:3", "skipped", Some(why));
    assert!(s.untouched());
}

/// V1d2b.T29 (row 65): the same group with the use switched off on the
/// command line: `--pin gitlab-ci:service=off`.
#[test]
fn row65_group_with_an_off_use_and_others() {
    let s = look(
        &[(CI, S35_CI)],
        &["gitlab-ci", "--pin", "gitlab-ci:service=off"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    let why = "$TAG is also used at .gitlab-ci.yml:6 (pinning off by --pin gitlab-ci:service=off)";
    s.expect(".gitlab-ci.yml:2", "skipped", Some(why));
    assert!(s.untouched());
}

/// V1d2b.T29 (row 66): a group whose uses are all off: `skipped (pinning off
/// by <rule>)` at the edit site, here `--pin variable-part=off`.
#[test]
fn row66_group_with_all_uses_off() {
    let ci = "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\nb:\n  image: {H}/app:$TAG\n";
    let s = look(
        &[(CI, ci)],
        &["gitlab-ci", "--pin", "variable-part=off"],
        &[],
        &[],
    );
    assert_eq!(s.code(), 0, "{}", s.human.out.stderr);
    assert_eq!(s.rows.len(), 1, "{}", s.human.out.stdout);
    s.expect(
        ".gitlab-ci.yml:2",
        "skipped",
        Some("pinning off by --pin variable-part=off"),
    );
    assert_eq!(
        s.group(".gitlab-ci.yml:2"),
        (
            "TAG".to_string(),
            uses(&[".gitlab-ci.yml:4", ".gitlab-ci.yml:6"])
        )
    );
    assert!(s.untouched());
}

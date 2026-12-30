//! Resolve anyway at the binary level (V1d-3; V §5.4 step 4a, §5.9): the
//! §G.1 corpora and their keys-off goldens. The goldens were taken at B3
//! code (V1d3.T0b), before any resolve-anyway code existed, and are frozen
//! from then on: every off-state (no table, every key false, a `-match`
//! that matches no name) must reproduce them byte for byte (opt-in, T24).
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use support::{
    ANYWAY_ALL, ANYWAY_OFF, PASS_HOSTS, ceiling, comments_added, ctl_anyway, digest_of,
    run_pass_repo, run_tuned, scratch_repo, write,
};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// A §G.1 corpus: its files (`{H}` stands for [`H`]) and the paths the run
/// names after `gitlab-ci` (empty: the whole repository).
struct Corpus {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    paths: &'static [&'static str],
}

const CI: &str = ".gitlab-ci.yml";
/// `{H}` in a corpus stands for this repository path.
const H: &str = "registry.example.com/teama-docker-dev-local";

/// S55: one variable, two artifacts on one flow line (case A).
const S55: Corpus = Corpus {
    name: "s55",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services: [{H}/api:$SVC_VERSION, {H}/worker:$SVC_VERSION]\n",
    )],
    paths: &[],
};
/// S55 as a block sequence: one comment per line.
const S55_BLOCK: Corpus = Corpus {
    name: "s55_block",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services:\n    - {H}/api:$SVC_VERSION\n    - {H}/worker:$SVC_VERSION\n",
    )],
    paths: &[],
};
/// S55 with two variables of different tags on one flow line.
const S55_AB: Corpus = Corpus {
    name: "s55_ab",
    files: &[(
        CI,
        "variables:\n  A: \"2.4.1\"\n  B: \"2.5.0\"\njob:\n  services: [{H}/api:$A, {H}/worker:$B]\n",
    )],
    paths: &[],
};
/// S56 (S5's shape): the image and a script push read `APP_VERSION` (case B).
const S56: Corpus = Corpus {
    name: "s56",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\n  script:\n    - docker push {H}/app:$APP_VERSION-$CI_COMMIT_TAG\n",
    )],
    paths: &[],
};
/// S18: `PUSH_ARGS` reads `$TAG` and a script reads `PUSH_ARGS`.
const S18: Corpus = Corpus {
    name: "s18",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n",
    )],
    paths: &[],
};
/// S19: `TC_IMAGE` reads `$TAG` and nothing reads `TC_IMAGE`.
const S19: Corpus = Corpus {
    name: "s19",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n",
    )],
    paths: &[],
};
/// S20: a sibling use that cannot be resolved (`$CI_COMMIT_TAG`).
const S20: Corpus = Corpus {
    name: "s20",
    files: &[(
        CI,
        "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-$CI_COMMIT_TAG\nb:\n  image: {H}/app:$V\n",
    )],
    paths: &[],
};
/// S35: `TAG` read by an image and by a service switched off by a rule.
const S35: Corpus = Corpus {
    name: "s35",
    files: &[
        (
            CI,
            "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\n  services:\n    - {H}/app:$TAG\n",
        ),
        (
            ".pin-toolkit.toml",
            "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:service\"\nstyle = \"off\"\n",
        ),
    ],
    paths: &[],
};
/// S57 (S37): `APP_VERSION` forwarded to the downstream project `teama/b`.
const S57: Corpus = Corpus {
    name: "s57",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n",
    )],
    paths: &[],
};
/// S38: S57 with a downstream branch that cannot be read.
const S38: Corpus = Corpus {
    name: "s38",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n    branch: feature\n",
    )],
    paths: &[],
};
/// S58 (S12): `TAG` is defined in a file outside the run (case C).
const S58: Corpus = Corpus {
    name: "s58",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S25: two artifacts and a definition outside the run (cases A and C).
const S25: Corpus = Corpus {
    name: "s25",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\nworker:\n  image: {H}/worker:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S61 (a): a template use, jobs that set `TAG` differently (rule 4).
const S61A: Corpus = Corpus {
    name: "s61a",
    files: &[(
        CI,
        ".tpl:\n  image: {H}/app:$TAG-alpine\na:\n  extends: .tpl\n  variables:\n    TAG: \"1.0\"\nb:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// S61 (b): `TAG` frozen by a conditional include (row 42).
const S61B: Corpus = Corpus {
    name: "s61b",
    files: &[
        (
            CI,
            "include:\n  - base.yml\n  - local: over.yml\n    rules:\n      - if: $X\njob:\n  image: {H}/app:$TAG\n",
        ),
        ("base.yml", "variables:\n  TAG: \"1.0\"\n"),
        ("over.yml", "variables:\n  TAG: \"2.0\"\n"),
    ],
    paths: &[],
};
/// S61 (c) (S44's run file): the only use is in a project include that is
/// not read.
const S61C: Corpus = Corpus {
    name: "s61c",
    files: &[(
        CI,
        "variables:\n  GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26\ninclude:\n  - project: teama/ci-templates\n    file: go.yml\n",
    )],
    paths: &[],
};
/// S61 (d): the definition already holds a digest; a script reads it.
const S61D: Corpus = Corpus {
    name: "s61d",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0@sha256:1111111111111111111111111111111111111111111111111111111111111111\"\na:\n  image: {H}/app:$TAG\n  script:\n    - echo $TAG\n",
    )],
    paths: &[],
};
/// S61 (e): a template extended by two jobs, one `TAG`, a script reader.
const S61E: Corpus = Corpus {
    name: "s61e",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n",
    )],
    paths: &[],
};
/// S61 (f): S61 (e) with job `b` overriding `TAG`.
const S61F: Corpus = Corpus {
    name: "s61f",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// S61 (f), both definitions enabled: S61 (f) with a `script:` reader of
/// job `b`'s `TAG` too, so each `TAG` group has an outcome and every one
/// is an enabled case (case B; V §5.4 step 4a: a group without outcome is
/// not dissolved, so S61F's job `b` never forms the site group).
const S61F_BOTH: Corpus = Corpus {
    name: "s61f-both",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n  variables:\n    TAG: \"2.0\"\n  script:\n    - echo $TAG\n",
    )],
    paths: &[],
};
/// The §G.3 lane control: `CTL_TAG` read by two artifacts (case A).
const CTL: Corpus = Corpus {
    name: "ctl",
    files: &[(
        CI,
        "variables:\n  CTL_TAG: \"1.0\"\nctl-a:\n  image: reg.example.com/ctl-a:$CTL_TAG\nctl-b:\n  image: reg.example.com/ctl-b:$CTL_TAG\n",
    )],
    paths: &[],
};

/// Every §G.1 corpus with a keys-off golden. Not S62's later-run input (it
/// changes by design, the opt-in exception), not S66 (T33's fixture) and
/// not S61F_BOTH (one test's variant of S61F).
const CORPORA: [Corpus; 19] = [
    S55, S55_BLOCK, S55_AB, S56, S18, S19, S20, S35, S57, S38, S58, S25, S61A, S61B, S61C, S61D,
    S61E, S61F, CTL,
];

/// The modes every corpus runs in: (snapshot suffix, extra arguments).
const MODES: [(&str, &[&str]); 2] = [("default", &[]), ("no_variables", &["--no-variables"])];

/// `corpus`'s files with `{H}` expanded.
fn files_of(corpus: &Corpus) -> Vec<(&'static str, String)> {
    (corpus.files.iter())
        .map(|(rel, text)| (*rel, text.replace("{H}", H)))
        .collect()
}

/// `text` with every scratch root (`<ceiling>/pass-<n>-<pid>`) replaced by
/// `<root>`, so a golden never holds a path of this machine.
fn redacted(text: &str) -> String {
    let at = regex::escape(&ceiling().to_string_lossy());
    let root = regex::Regex::new(&format!(r"{at}/pass-\d+-\d+")).unwrap();
    root.replace_all(text, "<root>").into_owned()
}

/// One run of `pin-toolkit gitlab-ci <paths> <extra>` over `files`
/// (`corpus`'s, a config maybe added): exit code, stdout, stderr and every
/// file of `corpus` the run changed, as one text.
fn rendered_over(corpus: &Corpus, files: &[(&str, String)], extra: &[&str]) -> String {
    let before: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let args: Vec<&str> = (std::iter::once("gitlab-ci"))
        .chain(corpus.paths.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    let (out, after) = run_pass_repo(&before, &args);
    let mut text = format!(
        "$ pin-toolkit {}\nexit {}\n--- stdout\n{}--- stderr\n{}",
        args.join(" "),
        out.code,
        out.stdout,
        out.stderr
    );
    let before: BTreeMap<&str, &str> = before.into_iter().collect();
    let own = |rel: &&String| corpus.files.iter().any(|(r, _)| r == rel);
    for (rel, now) in after.iter().filter(|(rel, _)| own(rel)) {
        match before[rel.as_str()] == now.as_str() {
            true => text.push_str(&format!("=== {rel}: unchanged\n")),
            false => text.push_str(&format!("=== {rel}\n{now}")),
        }
    }
    redacted(&text)
}

/// The keys-off golden of `corpus` in one mode: the human run, then the
/// `--json` run.
fn golden(corpus: &Corpus, mode: &[&str]) -> String {
    golden_over(corpus, &files_of(corpus), mode)
}

/// [`golden`] of a run over `files` ([`rendered_over`]).
fn golden_over(corpus: &Corpus, files: &[(&str, String)], mode: &[&str]) -> String {
    let json: Vec<&str> = mode.iter().copied().chain(["--json"]).collect();
    let (human, json) = (
        rendered_over(corpus, files, mode),
        rendered_over(corpus, files, &json),
    );
    format!("{human}{json}")
}

/// T0b (plan review M5): every corpus × mode × format at B3 code, frozen as
/// `off_<corpus>_<mode>` (GOLD0).
#[test]
fn anyway_off_goldens() {
    for corpus in &CORPORA {
        for (mode, extra) in MODES {
            let name = format!("off_{}_{mode}", corpus.name);
            insta::assert_snapshot!(name, golden(corpus, extra));
        }
    }
}

/// The repository config file.
const CONFIG: &str = ".pin-toolkit.toml";

/// A table whose `-match` enables no name of any corpus: anchored,
/// `VERSION` is neither `SVC_VERSION` nor `APP_VERSION`.
const NO_NAME: &str = "[pin.resolve-anyway]\ndifferent-artifacts-match = \"VERSION\"\n";

/// S55's `SVC_VERSION` enabled for case A by name.
const S55_MATCH: &str = "[pin.resolve-anyway]\ndifferent-artifacts-match = \"SVC_VERSION\"\n";

/// `corpus`'s files with `table` appended to its repository config; a
/// corpus without one gets `version = 1` and `table` (the support tables
/// hold no `version`, which a config file must have).
fn files_with(corpus: &Corpus, table: &str) -> Vec<(&'static str, String)> {
    let mut files = files_of(corpus);
    match files.iter_mut().find(|(rel, _)| *rel == CONFIG) {
        Some((_, text)) => text.push_str(table),
        None => files.push((CONFIG, format!("version = 1\n{table}"))),
    }
    files
}

/// `pin-toolkit <args>` over `files` ([`run_pass_repo`]).
fn run(files: &[(&str, String)], args: &[&str]) -> (Output, BTreeMap<String, String>) {
    let files: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    run_pass_repo(&files, args)
}

/// The rows of a `--json` stdout.
fn rows(stdout: &str) -> Vec<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(stdout).expect("JSON");
    v["results"].as_array().expect("results").clone()
}

/// S55 with `SVC_VERSION: "<tag>"` and both uses pinned at their own
/// sites (the digests of the composed references) under one `  # <tag>`.
fn s55_pinned(tag: &str) -> String {
    let pin = |app: &str| {
        let digest = digest_of(&format!("{H}/{app}:{tag}"));
        format!("{H}/{app}:$SVC_VERSION@{digest}")
    };
    let line = format!("  services: [{}, {}]  # {tag}\n", pin("api"), pin("worker"));
    format!("variables:\n  SVC_VERSION: \"{tag}\"\njob:\n{line}")
}

/// T24 (S55 basic; D410, D416, D419): `different-artifacts-match =
/// "SVC_VERSION"` pins both services at their use sites on the flow line
/// under one `  # 2.4.1` (the real plugin's `comment_ok` holds there; the
/// site group's `site` is its representative's token, C1, or the guard
/// refuses it as `internal`), the definition unchanged, both rows pinned
/// with the resolved-anyway keys.
#[test]
fn anyway_end_to_end_s55() {
    let files = files_with(&S55, S55_MATCH);
    let (out, after) = run(&files, &["gitlab-ci"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"));
    let suffix = "  (resolved anyway: different-artifacts; $SVC_VERSION)";
    let human: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(human.len(), 3, "{}", out.stdout);
    for (line, app) in human.iter().zip(["api", "worker"]) {
        let from = format!("{H}/{app}:$SVC_VERSION");
        let to = format!("{from}@{}", digest_of(&format!("{H}/{app}:2.4.1")));
        let want = format!(
            ".gitlab-ci.yml:4  gitlab-ci:service  pinned  {from} -> {to}  # {H}/{app}:2.4.1{suffix}"
        );
        assert_eq!(*line, want);
    }
    assert_eq!(
        human[2],
        "pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0"
    );
    let (json, _) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(json.code, 0, "{}", json.stderr);
    let rows = rows(&json.stdout);
    let seen: Vec<_> = (rows.iter())
        .map(|r| (&r["line"], &r["status"], &r["resolved_anyway"]))
        .collect();
    let want = (
        &serde_json::json!(4),
        &serde_json::json!("pinned"),
        &serde_json::json!(["different-artifacts"]),
    );
    assert_eq!(seen, [want, want]);
}

/// T24 (S4): without the table S55 stays unresolved (exit 1), nothing
/// written.
#[test]
fn anyway_needs_the_setting() {
    let (out, after) = run(&files_of(&S55), &["gitlab-ci"]);
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], files_of(&S55)[0].1);
    let row = out.stdout.lines().next().unwrap_or_default();
    let want = ".gitlab-ci.yml:2  gitlab-ci:service  unresolved ($SVC_VERSION is used for \
                different artifacts: ";
    assert!(row.starts_with(want), "{row}");
}

/// Join item 6 (Lane 0 deviation 5): the §G.3 control's own pipeline
/// (`ctl.gitlab-ci.yml`, an orphan root) is in the run, so `CTL_TAG` is
/// case A (`different-artifacts` alone pins it), not case C.
#[test]
fn ctl_anyway_is_case_a_in_the_run() {
    let ctl = ctl_anyway();
    let table = "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts = true\n";
    let files = [
        (ctl.file.0, ctl.file.1.to_string()),
        (CONFIG, table.to_string()),
    ];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[ctl.file.0], ctl.pinned);
    let keys: Vec<_> = rows(&out.stdout)
        .iter()
        .map(|r| r["resolved_anyway"].clone())
        .collect();
    let want = serde_json::json!(["different-artifacts"]);
    assert_eq!(keys, [want.clone(), want]);
}

/// The fake registry of [`run_tags`]: [`digest_of`] for every manifest,
/// `tags` for every `…/tags/list` (for `--update`), else 404.
struct Tagged {
    tags: Vec<String>,
    /// `(tag, of)`: `tag` serves the digest of tag `of` (an alias).
    aliases: Vec<(String, String)>,
}

impl Respond for Tagged {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let Some((host, rest)) = path.strip_prefix("/h/").and_then(|r| r.split_once("/v2/")) else {
            return ResponseTemplate::new(404);
        };
        if let Some((repo, tag)) = rest.split_once("/manifests/") {
            let tag = (self.aliases.iter())
                .find_map(|(t, of)| (t == tag).then_some(of.as_str()))
                .unwrap_or(tag);
            let digest = digest_of(&format!("{host}/{repo}:{tag}"));
            return ResponseTemplate::new(200).insert_header("docker-content-digest", digest);
        }
        match rest.ends_with("/tags/list") {
            true => {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": self.tags }))
            }
            false => ResponseTemplate::new(404),
        }
    }
}

/// [`run`] against a registry that also lists `tags` (`--update`).
fn run_tags(
    files: &[(&str, String)],
    args: &[&str],
    tags: &[&str],
) -> (Output, BTreeMap<String, String>) {
    run_registry(files, args, tags, &[])
}

/// [`run_tags`] where each `(tag, of)` of `aliases` serves `of`'s digest.
fn run_registry(
    files: &[(&str, String)],
    args: &[&str],
    tags: &[&str],
    aliases: &[(&str, &str)],
) -> (Output, BTreeMap<String, String>) {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let root = scratch_repo(&format!("anyway-{}", RUNS.fetch_add(1, Ordering::SeqCst)));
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
    let out = rt.block_on(async {
        let server = MockServer::start().await;
        let tags = tags.iter().map(|t| t.to_string()).collect();
        let aliases = (aliases.iter())
            .map(|(t, of)| (t.to_string(), of.to_string()))
            .collect();
        Mock::given(path_regex(r"^/h/.+$"))
            .respond_with(Tagged { tags, aliases })
            .mount(&server)
            .await;
        let uri = server.uri();
        let tune = move |env: &mut ResolverEnv| {
            for host in PASS_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
        };
        run_tuned(&root, &argv, &[], tune).await
    });
    let after = (files.iter())
        .map(|(rel, _)| {
            (
                rel.to_string(),
                std::fs::read_to_string(root.join(rel)).unwrap(),
            )
        })
        .collect();
    (out, after)
}

/// T24 (plan review H2, C7, VD13): with `--update` and a newer tag served,
/// the first run pins both S55 uses at their sites under `  # 2.4.1`: the
/// site group resolves with its literal, update-off decision, so no tag
/// edit is planned (which the site route would refuse as `internal`) and
/// `SVC_VERSION` is unchanged.
#[test]
fn anyway_update_first_run_pins() {
    let files = files_with(&S55, S55_MATCH);
    let tags = ["2.4.1", "2.5.0"];
    let (out, after) = run_tags(&files, &["gitlab-ci", "--update", "--json"], &tags);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"));
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["status"].clone(), r["reason"].clone()))
        .collect();
    let want = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(seen, [want.clone(), want], "{}", out.stdout);
}

/// T24 (opt-in, D410; plan review H4, M5): every corpus × mode × format
/// renders to its B3 golden with no table, with every key off
/// ([`ANYWAY_OFF`]) and with a `-match` that enables no name ([`NO_NAME`]).
/// A config the corpus does not hold is not listed, and its JSON
/// `repo_file` reads `null` as at B3 (the file exists only for the table).
#[test]
fn anyway_keys_false_equal_absent() {
    for corpus in &CORPORA {
        let own_config = corpus.files.iter().any(|(rel, _)| *rel == CONFIG);
        for (mode, extra) in MODES {
            let name = format!("off_{}_{mode}", corpus.name);
            for table in [None, Some(ANYWAY_OFF), Some(NO_NAME)] {
                let files = table.map_or_else(|| files_of(corpus), |t| files_with(corpus, t));
                let mut text = golden_over(corpus, &files, extra);
                if table.is_some() && !own_config {
                    let config = format!("\"repo_file\": \"{CONFIG}\"");
                    text = text.replace(&config, "\"repo_file\": null");
                }
                insta::assert_snapshot!(name.clone(), text);
            }
        }
    }
}

/// The `(status, reason)` of every JSON row of `out`.
fn verdicts(out: &Output) -> Vec<(serde_json::Value, serde_json::Value)> {
    (rows(&out.stdout).iter())
        .map(|r| (r["status"].clone(), r["reason"].clone()))
        .collect()
}

/// T24b (S62 on S55's flow output; D420, §L L13): S55 pinned at 2.4.1
/// whose `SVC_VERSION` is then `2.5.0`: the line's `# 2.4.1` is the
/// recorded tag of both tokens, so both re-pin under one `  # 2.5.0`,
/// pinned, without the moved reason. One line tag shared by tokens that
/// now compose different tags (`A` bumped beside `B`) becomes a list, one
/// tag per image in line order (D625): `A` is re-pinned, `B` stays `ok`.
#[test]
fn s62_flow_line_bump_repins() {
    let mut files = files_with(&S55, S55_MATCH);
    let bumped = s55_pinned("2.4.1").replace("\"2.4.1\"", "\"2.5.0\"");
    files.iter_mut().find(|(rel, _)| *rel == CI).unwrap().1 = bumped;
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.5.0"));
    let want = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [want.clone(), want], "{}", out.stdout);

    let pin = |app: &str, var: &str| {
        let digest = digest_of(&format!("{H}/{app}:1.0"));
        format!("{H}/{app}:${var}@{digest}")
    };
    let text = format!(
        "variables:\n  A: \"1.1\"\n  B: \"1.0\"\njob:\n  services: [{}, {}]  # 1.0\n",
        pin("api", "A"),
        pin("worker", "B")
    );
    let (out, after) = run(&[(CI, text.clone())], &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let digest = |tag: &str| digest_of(&format!("{H}/api:{tag}"));
    let want = text.replace(&digest("1.0"), &digest("1.1"));
    assert_eq!(after[CI], want.replace("  # 1.0\n", "  # 1.1, 1.0\n"));
    let row = |status: &str| (serde_json::json!(status), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [row("pinned"), row("ok")], "{}", out.stdout);
}

/// T24b (join item 5, Lane T's gap; S62): an anyway pin without a comment
/// whose tag moved is the moved verdict (`image-exact = "block"`: nothing
/// written); `--accept-moved` re-pins it and writes the tag it now
/// records, `  # 2.4.1`.
#[test]
fn s62_no_comment_accept_moved_writes_tag() {
    let old = digest_of(&format!("{H}/app:2.3.0"));
    let text = format!("variables:\n  TAG: \"2.4.1\"\njob:\n  image: {H}/app:$TAG@{old}\n");
    let block = "version = 1\n[moved-tags]\nimage-exact = \"block\"\n";
    let files = [(CI, text.clone()), (CONFIG, block.to_string())];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], text, "{}", out.stdout);
    let row = &rows(&out.stdout)[0];
    let moved = (serde_json::json!("unresolved"), serde_json::json!("moved"));
    assert_eq!((&row["status"], &row["reason_class"]), (&moved.0, &moved.1));
    let (out, after) = run(&files, &["gitlab-ci", "--accept-moved", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let new = digest_of(&format!("{H}/app:2.4.1"));
    let want =
        format!("variables:\n  TAG: \"2.4.1\"\njob:\n  image: {H}/app:$TAG@{new}  # 2.4.1\n");
    assert_eq!(after[CI], want, "{}", out.stdout);
}

/// Moved tags blocked for every class (checkpoint 3's H1 shapes run so).
const BLOCK: &str = "version = 1\n[moved-tags]\nimage-exact = \"block\"\nfloating = \"block\"\n";

/// `pin-toolkit gitlab-ci --json <extra>` over `files` in `mode`.
fn run_json(
    files: &[(&str, String)],
    mode: &[&str],
    extra: &[&str],
) -> (Output, BTreeMap<String, String>) {
    let args: Vec<&str> = (["gitlab-ci", "--json"].into_iter())
        .chain(mode.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    run(files, &args)
}

/// The `(status, reason_class)` of every JSON row of `out`.
fn classes(out: &Output) -> Vec<(String, String)> {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("-").to_string();
    (rows(&out.stdout).iter())
        .map(|r| (s(&r["status"]), s(&r["reason_class"])))
        .collect()
}

/// T26a (checkpoint 3 H1, P4; D427): a one-word comment after an anyway
/// pin that is not the tag its digest was taken for (`repo:<word>` does
/// not serve the held digest) is no record: under `block` the moved
/// verdict (exit 1, nothing written), as without the comment; with
/// `--accept-moved` the digest is re-pinned and the user's word kept, but
/// a version that is a tag of the image (the stub serves every tag) is
/// corrected (D620). `--no-variables`: nothing written, nothing pinned.
#[test]
fn t26a_foreign_word_keeps_moved_verdict() {
    let old = digest_of(&format!("{H}/app:2.3.0"));
    let new = digest_of(&format!("{H}/app:2.4.1"));
    for (word, kept) in [
        ("approved", "approved"),
        ("2.4.1.3", "2.4.1"),
        ("TODO", "TODO"),
    ] {
        let text =
            format!("variables:\n  TAG: \"2.4.1\"\njob:\n  image: {H}/app:$TAG@{old}  # {word}\n");
        let files = [(CI, text.clone()), (CONFIG, BLOCK.to_string())];
        for (mode, extra) in MODES {
            let (out, after) = run_json(&files, extra, &[]);
            assert_eq!(after[CI], text, "{word} {mode}: {}", out.stdout);
            let seen = classes(&out);
            assert!(
                seen.iter().all(|(s, _)| s != "pinned"),
                "{word} {mode}: {seen:?}"
            );
            if mode == "default" {
                assert_eq!(out.code, 1, "{word}: {}", out.stdout);
                let moved = ("unresolved".to_string(), "moved".to_string());
                assert_eq!(seen, [moved], "{word}");
            }
        }
        let (out, after) = run_json(&files, &[], &["--accept-moved"]);
        assert_eq!(out.code, 0, "{word}: {}{}", out.stdout, out.stderr);
        let want = text.replace(&old, &new);
        let want = want.replace(&format!("  # {word}"), &format!("  # {kept}"));
        assert_eq!(after[CI], want, "{word}");
    }
}

/// T26a (D427, the positive half): the comment names the tag the held
/// digest was taken for (`app:2.3.0` serves it), so the bumped `TAG`
/// re-pins under `block` in both modes (S62 holds without the table):
/// pinned, the comment now `# 2.4.1`, exit 0.
#[test]
fn t26a_recorded_tag_taken_for_the_digest_repins() {
    let old = digest_of(&format!("{H}/app:2.3.0"));
    let new = digest_of(&format!("{H}/app:2.4.1"));
    let text = |d: &str, tag: &str| {
        format!("variables:\n  TAG: \"2.4.1\"\njob:\n  image: {H}/app:$TAG@{d}  # {tag}\n")
    };
    let files = [(CI, text(&old, "2.3.0")), (CONFIG, BLOCK.to_string())];
    for (mode, extra) in MODES {
        let (out, after) = run_json(&files, extra, &[]);
        assert_eq!(out.code, 0, "{mode}: {}{}", out.stdout, out.stderr);
        assert_eq!(after[CI], text(&new, "2.4.1"), "{mode}");
        let want = (serde_json::json!("pinned"), serde_json::Value::Null);
        assert_eq!(verdicts(&out), [want], "{mode}: {}", out.stdout);
    }
}

/// T26a (checkpoint 3 H1, P11; D427): a literal's comment on a flow line
/// is never the recorded tag of the anyway pin beside it. `busybox:$B`
/// held at `1.35` (the comment's tag does not verify) and at `3.20`
/// (`busybox:3.20` serves the held digest: only the line rule refuses
/// the loan): under `block` busybox keeps the moved verdict, the line is
/// unchanged; with `--accept-moved` busybox is re-pinned and the line's
/// `# 3.20` stays alpine's (no comment written). `--no-variables`:
/// nothing written.
#[test]
fn t26a_flow_neighbour_comment_is_not_recorded() {
    let alpine = format!("{H}/alpine:3.20@{}", digest_of(&format!("{H}/alpine:3.20")));
    let new = digest_of(&format!("{H}/busybox:1.36"));
    for held in ["1.35", "3.20"] {
        let old = digest_of(&format!("{H}/busybox:{held}"));
        let text = format!(
            "variables:\n  B: \"1.36\"\njob:\n  services: [{alpine}, {H}/busybox:$B@{old}]  # 3.20\n"
        );
        let files = [(CI, text.clone()), (CONFIG, BLOCK.to_string())];
        for (mode, extra) in MODES {
            let (out, after) = run_json(&files, extra, &[]);
            assert_eq!(after[CI], text, "{held} {mode}: {}", out.stdout);
            let seen = classes(&out);
            assert!(
                seen.iter().all(|(s, _)| s != "pinned"),
                "{held} {mode}: {seen:?}"
            );
            if mode == "default" {
                assert_eq!(out.code, 1, "{held}: {}", out.stdout);
                let moved = ("unresolved".to_string(), "moved".to_string());
                assert!(seen.contains(&moved), "{held}: {seen:?}");
            }
        }
        let (out, after) = run_json(&files, &[], &["--accept-moved"]);
        assert_eq!(out.code, 0, "{held}: {}{}", out.stdout, out.stderr);
        assert_eq!(after[CI], text.replace(&old, &new), "{held}");
    }
}

/// T26h (spot check L-a, S3): `TAG` `3` whose digest the held pin already
/// is, with the comment `# latest` (an alias serving the same digest):
/// nothing to do. Row `ok`, the file unchanged (no bump, the user's word
/// stays), exit 0, under `block` in both modes.
#[test]
fn t26h_alias_comment_on_a_current_pin_is_ok() {
    let held = digest_of(&format!("{H}/app:3"));
    let text = format!("variables:\n  TAG: \"3\"\njob:\n  image: {H}/app:$TAG@{held}  # latest\n");
    let files = [(CI, text.clone()), (CONFIG, BLOCK.to_string())];
    for (mode, extra) in MODES {
        let args: Vec<&str> = [&["gitlab-ci", "--json"], extra].concat();
        let (out, after) = run_registry(&files, &args, &[], &[("latest", "3")]);
        assert_eq!(out.code, 0, "{mode}: {}{}", out.stdout, out.stderr);
        assert_eq!(after[CI], text, "{mode}");
        let want = (serde_json::json!("ok"), serde_json::Value::Null);
        assert_eq!(verdicts(&out), [want], "{mode}: {}", out.stdout);
    }
}

/// D639 (V1e1d security review 1 M2): the end of a right pin's line lies in a
/// key, or in a string below a tag: its `# 0.9` is text of the YAML, not a
/// wrong version of the comment. Nothing is written, and the pin is `ok`.
#[test]
fn relabel_never_writes_into_a_key() {
    let held = digest_of(&format!("{H}/app:1.0"));
    for end in [
        "variables: {? \"K # 0.9\n  X\" : v}",
        "variables: {X: !foo \"K # 0.9\n  Y\"}",
        "script: !foo [{a: \"K # 0.9\n  Y\"}]",
    ] {
        let text =
            format!("variables: {{A: \"1.0\"}}\na: {{services: [\"{H}/app:$A@{held}\"], {end}}}\n");
        let (out, after) = run(&[(CI, text.clone())], &["--check", "--json"]);
        assert_eq!(out.code, 0, "{end}: {}{}", out.stdout, out.stderr);
        let status: Vec<_> = rows(&out.stdout)
            .iter()
            .map(|r| r["status"].clone())
            .collect();
        assert_eq!(status, ["ok"], "{end}: {}", out.stdout);
        let (_, written) = run(&[(CI, text.clone())], &[]);
        assert_eq!((&after[CI], &written[CI]), (&text, &text), "{end}");
    }
}

/// T26g (spot check M-A, S2; D427, recorded residual risk, §G.2 E3 "hand-written
/// alias comment"): `TAG` `3.20.3` re-pointed, the pin holds `3.20`'s digest and
/// the hand-written comment names `3.20`, which still serves it. The check
/// proves the record serves the held digest today, not that the digest was
/// taken for it, so under `block` the bump is a fresh pin of `3.20.3`: pinned,
/// `# 3.20.3`, exit 0, no moved verdict. Documents the residual; a fix turns it
/// red.
#[test]
fn residual_alias_comment_rebumps() {
    let held = digest_of(&format!("{H}/app:3.20"));
    let new = digest_of(&format!("{H}/app:3.20.3"));
    let text = |d: &str, tag: &str| {
        format!("variables:\n  TAG: \"3.20.3\"\njob:\n  image: {H}/app:$TAG@{d}  # {tag}\n")
    };
    let files = [(CI, text(&held, "3.20")), (CONFIG, BLOCK.to_string())];
    for (mode, extra) in MODES {
        let (out, after) = run_json(&files, extra, &[]);
        assert_eq!(out.code, 0, "{mode}: {}{}", out.stdout, out.stderr);
        assert_eq!(after[CI], text(&new, "3.20.3"), "{mode}");
        let want = (serde_json::json!("pinned"), serde_json::Value::Null);
        assert_eq!(verdicts(&out), [want], "{mode}: {}", out.stdout);
    }
}

/// T26b (checkpoint 3 M1, P5; D428): S35 with every anyway key on, the
/// service switched off by `what = "gitlab-ci:service"` alone or scoped
/// `where = "variable-part"`: the service stays unchanged and its row is
/// no pin, in both modes; the image is pinned at its site (default mode).
#[test]
fn t26b_off_service_unchanged_under_anyway() {
    let scoped = "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:service\"\nwhere = \"variable-part\"\nstyle = \"off\"\n";
    let pinned = format!(
        "  image: {H}/app:$TAG@{}  # 1.2.0\n",
        digest_of(&format!("{H}/app:1.2.0"))
    );
    let service = format!("  services:\n    - {H}/app:$TAG\n");
    for (rules, config) in [("what", S35.files[1].1), ("where", scoped)] {
        let mut files = files_of(&S35);
        files[1].1 = format!("{config}{ANYWAY_ALL}");
        for (mode, extra) in MODES {
            let (out, after) = run_json(&files, extra, &[]);
            let ci = &after[CI];
            assert!(ci.contains(&service), "{rules} {mode}: {ci}");
            let pins = (rows(&out.stdout).iter())
                .filter(|r| r["status"] == "pinned")
                .map(|r| r["kind"].as_str().unwrap_or("-").to_string())
                .collect::<Vec<_>>();
            assert!(
                !pins.iter().any(|k| k.contains("service")),
                "{rules} {mode}: {}",
                out.stdout
            );
            if mode == "default" {
                assert!(ci.contains(&pinned), "{rules}: {ci}\n{}", out.stdout);
            }
        }
    }
}

/// T26c (checkpoint 3 L1, P6): `--accept-moved` on an uncommented anyway
/// pin that shares its flow line with another one writes the re-pin but
/// no line comment (the comment would become the neighbour's recorded
/// tag), so the next run finds both current instead of skipping the line
/// (`no safe place for comment`) on every run. Both modes, `block`.
#[test]
fn t26c_accepted_move_on_shared_line_writes_no_comment() {
    let held = digest_of(&format!("{H}/alpine:3.19"));
    let new = digest_of(&format!("{H}/alpine:3.20"));
    let busybox = digest_of(&format!("{H}/busybox:1.36"));
    let text = format!(
        "variables:\n  A: \"3.20\"\n  B: \"1.36\"\njob:\n  services: [{H}/alpine:$A@{held}, {H}/busybox:$B@{busybox}]\n"
    );
    let files = [(CI, text.clone()), (CONFIG, BLOCK.to_string())];
    for (mode, extra) in MODES {
        let (out, after) = run_json(&files, extra, &["--accept-moved"]);
        assert_eq!(out.code, 0, "{mode}: {}{}", out.stdout, out.stderr);
        assert_eq!(after[CI], text.replace(&held, &new), "{mode}");
        let next = [(CI, after[CI].clone()), (CONFIG, BLOCK.to_string())];
        let (out, again) = run_json(&next, extra, &[]);
        assert_eq!(out.code, 0, "{mode}: {}{}", out.stdout, out.stderr);
        assert_eq!(again[CI], after[CI], "{mode}");
        let seen = classes(&out);
        assert!(seen.iter().all(|(s, _)| s == "ok"), "{mode}: {seen:?}");
    }
}

/// S55 with `different-artifacts-match = "SVC_VERSION"`, `s55` shape, as
/// block-sequence bytes: one comment per line.
fn s55_block_pinned(tag: &str) -> String {
    let pin = |app: &str| {
        let digest = digest_of(&format!("{H}/{app}:{tag}"));
        format!("{H}/{app}:$SVC_VERSION@{digest}")
    };
    format!(
        "variables:\n  SVC_VERSION: \"{tag}\"\njob:\n  services:\n    - {}  # {tag}\n    - {}  # {tag}\n",
        pin("api"),
        pin("worker")
    )
}

/// T27 (S55, row 76, case A; D410, D418): the main shape. Both services
/// are pinned at their use sites on one flow line under one `  # 2.4.1`
/// (exactly one comment line changes), the definition is byte-identical,
/// and both rows read `pinned` with `resolved_anyway`.
#[test]
fn s55_row76_flow_line_one_comment() {
    let files = files_with(&S55, S55_MATCH);
    let before = files_of(&S55)[0].1.clone();
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"));
    assert_eq!(
        comments_added(&before, &after[CI]),
        [(4, "  # 2.4.1".to_string())]
    );
    let keys: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| {
            (
                r["line"].clone(),
                r["status"].clone(),
                r["resolved_anyway"].clone(),
            )
        })
        .collect();
    let want = |line: u64| {
        (
            serde_json::json!(line),
            serde_json::json!("pinned"),
            serde_json::json!(["different-artifacts"]),
        )
    };
    assert_eq!(keys, [want(4), want(4)], "{}", out.stdout);
}

/// T27 (S55 variants, row 76): a block sequence gives one `# 2.4.1` per
/// line; two services with different tags on one flow line are both
/// pinned under one list (D626); `different-artifacts-match = "SVC"` (not a whole name) acts as
/// no setting, `different-artifacts = true` as the match; `--no-variables`
/// with the table changes nothing.
#[test]
fn s55_variants() {
    // Block sequence: one comment per line.
    let files = files_with(&S55_BLOCK, S55_MATCH);
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_block_pinned("2.4.1"));
    let want = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [want.clone(), want], "{}", out.stdout);

    // The two services on one flow line with different tags (`A`, `B`,
    // each read by a second artifact): both pinned, their tags listed.
    let shared = format!(
        "variables:\n  A: \"2.4.1\"\n  B: \"2.5.0\"\njob:\n  services: [{H}/api:$A, {H}/worker:$B]\nother:\n  image: {H}/tool:$A\nlater:\n  image: {H}/tool2:$B\n"
    );
    let files = [
        (CI, shared.clone()),
        (
            CONFIG,
            "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts = true\n".to_string(),
        ),
    ];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    let services: Vec<_> = (rows(&out.stdout).into_iter())
        .filter(|r| r["kind"] == "service")
        .map(|r| (r["status"].clone(), r["reason"].clone()))
        .collect();
    let want = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(services, [want.clone(), want], "{}", out.stdout);
    let pin = |app: &str, var: &str, tag: &str| {
        let digest = digest_of(&format!("{H}/{app}:{tag}"));
        format!("{H}/{app}:${var}@{digest}")
    };
    let (api, worker) = (pin("api", "A", "2.4.1"), pin("worker", "B", "2.5.0"));
    let want = format!("  services: [{api}, {worker}]  # 2.4.1, 2.5.0");
    assert_eq!(after[CI].lines().nth(4), Some(want.as_str()));

    // A `-match` that is not a whole name: as no setting.
    let plain = run(&files_of(&S55), &["gitlab-ci"]);
    let split = run(
        &files_with(
            &S55,
            "[pin.resolve-anyway]\ndifferent-artifacts-match = \"SVC\"\n",
        ),
        &["gitlab-ci"],
    );
    assert_eq!(split.0.stdout, plain.0.stdout);
    assert_eq!(split.1[CI], plain.1[CI]);

    // `different-artifacts = true` is as the match for this name.
    let all = run(
        &files_with(&S55, "[pin.resolve-anyway]\ndifferent-artifacts = true\n"),
        &["gitlab-ci"],
    );
    let matched = run(&files_with(&S55, S55_MATCH), &["gitlab-ci"]);
    assert_eq!(all.0.stdout, matched.0.stdout);
    assert_eq!(all.1[CI], matched.1[CI]);

    // Variables off: the table changes nothing.
    let files = files_with(&S55, S55_MATCH);
    let (out, after) = run(&files, &["gitlab-ci", "--no-variables"]);
    let (off, off_after) = run(&files_of(&S55), &["gitlab-ci", "--no-variables"]);
    assert_eq!(out.stdout, off.stdout);
    assert_eq!(after[CI], off_after[CI]);
}

/// T28 (S56, row 77, case B; D410): the image use site is pinned, the
/// definition and the `script:` push line are byte-identical, so the pushed
/// tag is unchanged; the row is `pinned` with `resolved_anyway`.
#[test]
fn s56_row77_pinned_at_image_site() {
    let files = files_with(
        &S56,
        "[pin.resolve-anyway]\nother-readers-match = \"APP_VERSION\"\n",
    );
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let want = format!(
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {}  # 1.2.0\n  script:\n    - docker push {H}/app:$APP_VERSION-$CI_COMMIT_TAG\n",
        format_args!(
            "{H}/app:$APP_VERSION@{}",
            digest_of(&format!("{H}/app:1.2.0"))
        )
    );
    assert_eq!(after[CI], want);
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["status"].clone(), r["resolved_anyway"].clone()))
        .collect();
    let want = (
        serde_json::json!("pinned"),
        serde_json::json!(["other-readers"]),
    );
    assert_eq!(seen, [want], "{}", out.stdout);
}

/// T28 (S56 variants, row 77; D410): S18 (`PUSH_ARGS` reads `$TAG`): the
/// image use site is pinned, `TAG` and `PUSH_ARGS` unchanged; S19 (an
/// env-only reader `TC_IMAGE`): the image is pinned, `TC_IMAGE` unchanged;
/// S20 (a sibling use that cannot be resolved): `reg/app:$V` pinned at its
/// own site, the other use stays `skipped ($CI_COMMIT_TAG …)`. The S35 off
/// service is `t26b_off_service_unchanged_under_anyway` (T26b).
#[test]
fn s56_variants() {
    let case_b = "[pin.resolve-anyway]\nother-readers-match = \"TAG\"\n";
    let files = files_with(&S18, case_b);
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let want = format!(
        "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\na:\n  image: {}  # 1.2.0\n  script:\n    - kaniko $PUSH_ARGS\n",
        format_args!("{H}/app:$TAG@{}", digest_of(&format!("{H}/app:1.2.0")))
    );
    assert_eq!(after[CI], want);

    let case_b = "[pin.resolve-anyway]\nother-readers-match = \"TAG\"\n";
    let files = files_with(&S19, case_b);
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let want = format!(
        "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{H}/app:$TAG\"\na:\n  image: {}  # 1.2.0\n",
        format_args!("{H}/app:$TAG@{}", digest_of(&format!("{H}/app:1.2.0")))
    );
    assert_eq!(after[CI], want, "{}", out.stdout);

    let files = files_with(&S20, ANYWAY_ALL);
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    let want = format!(
        "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-$CI_COMMIT_TAG\nb:\n  image: {}  # 1.2.0\n",
        format_args!("{H}/app:$V@{}", digest_of(&format!("{H}/app:1.2.0")))
    );
    assert_eq!(after[CI], want, "{}", out.stdout);
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["status"].clone(), r["reason"].clone()))
        .collect();
    let skip = serde_json::json!("skipped");
    let kept = serde_json::json!("pinned");
    assert_eq!(seen.len(), 2, "{}", out.stdout);
    assert_eq!(seen[0].0, skip, "{}", out.stdout);
    assert_eq!(seen[1].0, kept, "{}", out.stdout);
}

/// T28 (S57, row 77; S37 and S38): the downstream project `teama/b` is
/// forwarded `$APP_VERSION` (opaque in this version). With
/// `other-readers-match = "APP_VERSION"` A's image is pinned at its use
/// site under `  # 1.2.0`, A's `APP_VERSION` unchanged, so B receives the
/// same forwarded text; the run never writes B (not in the run's files).
/// S38 (the same, with a branch the run cannot read) likewise.
#[test]
fn s57_row77_downstream_reader_unchanged() {
    let table = "[pin.resolve-anyway]\nother-readers-match = \"APP_VERSION\"\n";
    for corpus in [&S57, &S38] {
        let files = files_with(corpus, table);
        let (out, after) = run(&files, &["gitlab-ci", "--json"]);
        assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
        let digest = digest_of(&format!("{H}/app:1.2.0"));
        let orig = files_of(corpus)[0].1.clone();
        let want = orig.replace(
            &format!("{H}/app:$APP_VERSION\n"),
            &format!("{H}/app:$APP_VERSION@{digest}  # 1.2.0\n"),
        );
        assert_ne!(want, orig, "{}: the use site was not found", corpus.name);
        assert_eq!(after[CI], want, "{}", corpus.name);
        assert_eq!(after.len(), 2, "{}: {:?}", corpus.name, after.keys());
    }
}

/// `text` with each `{H}/<app>:$<var>` line of `uses` (a `(line, app, var)`
/// triple per use site) extended by its digest at the use site and the
/// comment `  # <tag>`.
fn at_use_sites(text: &str, tag: &str, uses: &[&str]) -> String {
    let mut text = text.to_string();
    for app in uses {
        let from = format!("{H}/{app}:$TAG\n");
        let to = format!(
            "{H}/{app}:$TAG@{}  # {tag}\n",
            digest_of(&format!("{H}/{app}:{tag}"))
        );
        assert!(text.contains(&from), "{from} not in {text}");
        text = text.replace(&from, &to);
    }
    text
}

/// T29 (S58, row 78, case C; S12): `TAG` is defined in `vars.yml`, outside
/// the run. With `outside-run-match = "TAG"` the use site is pinned under
/// `  # 1.2.0`; the context file is byte-identical.
#[test]
fn s58_row78_outside_run_pinned_at_use_site() {
    let files = files_with(&S58, "[pin.resolve-anyway]\noutside-run-match = \"TAG\"\n");
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let orig = files_of(&S58);
    let want = at_use_sites(&orig[0].1, "1.2.0", &["app"]);
    assert_eq!(after[CI], want);
    assert_eq!(after["vars.yml"], orig[1].1, "the context file changed");
    let seen = verdicts(&out);
    let pinned = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(seen, [pinned], "{}", out.stdout);
}

/// T29 (S25; S58): `TAG` for two artifacts, defined outside the run.
/// Only `different-artifacts-match = "TAG"`: nothing is written and no use
/// is pinned (the reason row is [`s58_s25_one_key_reason`]). Both keys: one
/// pin per run use site under `  # 1.2.0`, `vars.yml` unchanged.
#[test]
fn s58_s25_needs_both_cases() {
    let orig = files_of(&S25);
    let one = "[pin.resolve-anyway]\ndifferent-artifacts-match = \"TAG\"\n";
    let (out, after) = run(&files_with(&S25, one), &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], orig[0].1, "{}", out.stdout);
    assert!(
        verdicts(&out).iter().all(|(s, _)| s != "pinned"),
        "{}",
        out.stdout
    );

    let both =
        "[pin.resolve-anyway]\ndifferent-artifacts-match = \"TAG\"\noutside-run-match = \"TAG\"\n";
    let (out, after) = run(&files_with(&S25, both), &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let want = at_use_sites(&orig[0].1, "1.2.0", &["app", "worker"]);
    assert_eq!(after[CI], want);
    assert_eq!(after["vars.yml"], orig[1].1);
    let pinned = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [pinned.clone(), pinned], "{}", out.stdout);
}

/// T29 (S58 row, S25 with one key; VD64: the first case that applies and
/// is not enabled gives the reason). `different-artifacts-match = "TAG"`
/// alone: `skipped ($TAG is defined in vars.yml, which is not in this run's
/// files)` at line 4, nothing written.
#[test]
fn s58_s25_one_key_reason() {
    let one = "[pin.resolve-anyway]\ndifferent-artifacts-match = \"TAG\"\n";
    let (out, _) = run(&files_with(&S25, one), &["gitlab-ci", "--json"]);
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["line"].clone(), r["status"].clone(), r["reason"].clone()))
        .collect();
    let skip = (
        serde_json::json!(4),
        serde_json::json!("skipped"),
        serde_json::json!("$TAG is defined in vars.yml, which is not in this run's files"),
    );
    assert_eq!(seen[0], skip, "{}", out.stdout);
}

/// `files` with `ANYWAY_ALL` (every A–C key on) in the repository config
/// (`version = 1` added when there is none).
fn with_all_keys(files: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let mut files = files.to_vec();
    match files.iter_mut().find(|(rel, _)| *rel == CONFIG) {
        Some((_, text)) => text.push_str(ANYWAY_ALL),
        None => files.push((CONFIG, format!("version = 1\n{ANYWAY_ALL}"))),
    }
    files
}

/// Runs `args` (JSON and human) over `files` with every key on and with
/// no table: the keys-on run must equal the keys-off run in stdout and in
/// every file of `files` but the repository config (a shape that is not a case, S61 / row 81).
fn same_as_off(name: &str, files: &[(&'static str, String)], args: &[&str]) -> String {
    for json in [false, true] {
        let mut args: Vec<&str> = args.to_vec();
        if json {
            args.push("--json");
        }
        let (off, off_after) = run(files, &args);
        let (on, on_after) = run(&with_all_keys(files), &args);
        let mut on_stdout = on.stdout.clone();
        if !files.iter().any(|(rel, _)| *rel == CONFIG) {
            // The config exists only for the table: JSON `repo_file` is null (as T24).
            on_stdout = on_stdout.replace(&format!("\"{CONFIG}\""), "null");
        }
        assert_eq!(on.code, off.code, "{name} json={json}: {}", on.stdout);
        assert_eq!(on_stdout, off.stdout, "{name} json={json}");
        for (rel, text) in off_after.iter().filter(|(rel, _)| rel.as_str() != CONFIG) {
            assert_eq!(&on_after[rel], text, "{name} json={json}: {rel}");
        }
    }
    let (off, _) = run(files, &["gitlab-ci"]);
    off.stdout
}

/// T30 (S61 (a), rule 4; D414): a template `image: …/app:$TAG-alpine`
/// extended by two jobs with different `TAG`: `resolves to different
/// artifacts per job` at the shared site, nothing written, rows as without
/// the setting.
#[test]
fn s61a_template_two_tags_unresolved_per_job() {
    let files = files_of(&S61A);
    let human = same_as_off("s61a", &[(CI, files[0].1.clone())], &["gitlab-ci"]);
    assert!(
        human.contains("unresolved (resolves to different artifacts per job: "),
        "{human}"
    );
    let (out, after) = run(&with_all_keys(&files), &["gitlab-ci"]);
    assert_eq!(after[CI], files[0].1);
    assert_eq!(out.code, 1, "{}", out.stdout);
}

/// T30 (S61 (b), row 42; D414): `TAG` frozen by a conditional include (a
/// `rules:` include entry). Every key on: the frozen skip is unchanged,
/// the file set and bytes unchanged, equal to the keys-off run.
#[test]
fn s61b_frozen_never_anyway() {
    let files = files_of(&S61B);
    let human = same_as_off("s61b", &files, &["gitlab-ci"]);
    assert!(!human.contains("resolved anyway"), "{human}");
    let (_, after) = run(&with_all_keys(&files), &["gitlab-ci"]);
    assert_eq!(after[CI], files[0].1);
}

/// T30 (S61 (d)): the definition already holds `1.2.0@sha256:<old>` and a
/// `script:` reads it (rule 2): the digest stays in the definition, the
/// rows equal the keys-off run, and no use is pinned at its site.
#[test]
fn s61d_digest_in_definition_rule2_stays() {
    let files = files_of(&S61D);
    same_as_off("s61d", &files, &["gitlab-ci"]);
    let (out, after) = run(&with_all_keys(&files), &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], files[0].1, "{}", out.stdout);
    assert!(
        rows(&out.stdout)
            .iter()
            .all(|r| r["resolved_anyway"].is_null()),
        "{}",
        out.stdout
    );
}

/// A row-81 shape: its files and the arguments of its run.
type Shape = (
    &'static str,
    Vec<(&'static str, String)>,
    &'static [&'static str],
);

/// T30 (row 81, not cases; §5.9): one shape per row, every key on: the
/// output and every file equal the keys-off run ([`same_as_off`]). Rule 4
/// and S61 are other tests; the leak guard (case D, S59) is inert until
/// V1e-1 and has no shape here.
#[test]
fn row81_not_cases() {
    let shapes: [Shape; 10] = [
        (
            "frozen typed (expand: false)",
            vec![(
                CI,
                format!(
                    "variables:\n  TAG:\n    value: \"1.0\"\n    expand: false\na:\n  image: {H}/app:$TAG\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "rules:variables (VD17)",
            vec![(
                CI,
                format!(
                    "variables:\n  TAG: \"1.0\"\na:\n  rules:\n    - variables:\n        TAG: \"2.0\"\n  image: {H}/app:$TAG\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "parallel:matrix (VD18)",
            vec![(
                CI,
                format!(
                    "variables:\n  TAG: \"1.0\"\na:\n  parallel:\n    matrix:\n      - TAG: [\"1.0\", \"2.0\"]\n  image: {H}/app:$TAG\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "run-time and undefined",
            vec![(
                CI,
                format!(
                    "a:\n  image: {H}/app:$CI_COMMIT_TAG\nb:\n  image: {H}/app:$UNDEFINED_TAG\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "child-forwarded (VD19)",
            vec![
                (
                    CI,
                    "variables:\n  TAG: \"1.0\"\ndeploy:\n  trigger:\n    include: child.yml\n"
                        .to_string(),
                ),
                ("child.yml", format!("c:\n  image: {H}/app:$TAG\n")),
            ],
            &["gitlab-ci"],
        ),
        (
            "unfollowable local include",
            vec![(
                CI,
                format!(
                    "include:\n  - local: missing.yml\nvariables:\n  TAG: \"1.0\"\na:\n  image: {H}/app:$TAG\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "computed tail",
            vec![(
                CI,
                format!(
                    "variables:\n  TAG: \"1.0\"\n  SUF: \"-alpine\"\na:\n  image: {H}/app:$TAG$SUF\n"
                ),
            )],
            &["gitlab-ci"],
        ),
        (
            "no run-file use site",
            vec![
                (CI, "variables:\n  TAG: \"1.0\"\n".to_string()),
                ("other.yml", format!("a:\n  image: {H}/app:$TAG\n")),
            ],
            &["gitlab-ci", CI],
        ),
        (
            "off by rule",
            vec![
                (
                    CI,
                    format!("variables:\n  TAG: \"1.0\"\na:\n  image: {H}/app:$TAG\n"),
                ),
                (
                    ".pin-toolkit.toml",
                    "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:image\"\nstyle = \"off\"\n"
                        .to_string(),
                ),
            ],
            &["gitlab-ci"],
        ),
        (
            "--no-variables",
            files_of(&S55),
            &["gitlab-ci", "--no-variables"],
        ),
    ];
    for (name, files, args) in &shapes {
        same_as_off(name, files, args);
    }
}

/// T31 (S61 (e), row 88; rev. 7 M1): a template `.base` with
/// `image: …/app:$TAG` extended by two jobs, one `TAG`, a `script:` reader
/// (case B): one site group, one pin on the template's line under one
/// `  # 1.0`, one row per use, no `internal` overlap.
#[test]
fn s61e_row88_one_site_group_two_jobs() {
    let files = files_of(&S61E);
    let (out, after) = run(&with_all_keys(&files), &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], at_use_sites(&files[0].1, "1.0", &["app"]));
    assert!(!out.stdout.contains("internal"), "{}", out.stdout);
    let seen = verdicts(&out);
    assert!(!seen.is_empty(), "{}", out.stdout);
    let pinned = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert!(seen.iter().all(|v| *v == pinned), "{seen:?}");
    assert_eq!(
        comments_added(&files[0].1, &after[CI]),
        [(4, "  # 1.0".to_string())]
    );
}

/// T31 (S61 (f), row 88; rev. 7 M1): S61 (e) with job `b` overriding
/// `TAG` (`2.0`). Only `other-readers-match = "TAG"` (the rule-4 conflict
/// group is not enabled, so its groups do not all dissolve): the rows and
/// the bytes are the keys-off run's (human output, both files), nothing
/// dissolves into a site group. N3 (D495): the top-level group's row names
/// the site that stopped it, in place of the keys-off text.
#[test]
fn s61f_row88_override_unresolved_per_job() {
    let files = files_of(&S61F);
    let (off, off_after) = run(&files, &["gitlab-ci"]);
    let one = "[pin.resolve-anyway]\nother-readers-match = \"TAG\"\n";
    let (on, on_after) = run(&files_with(&S61F, one), &["gitlab-ci"]);
    let was = "$TAG is also used at .gitlab-ci.yml:8 (script)";
    let now = "resolved anyway needs every use at .gitlab-ci.yml:4 to be resolved anyway";
    assert_eq!(on.stdout, off.stdout.replace(was, now));
    assert_eq!(on_after[CI], off_after[CI]);
}

/// T31 (S61 (f), row 88; both definitions enabled, every key on): both
/// `TAG` groups have only enabled outcomes (each has a `script:` reader,
/// case B), so the template's site forms one site group and rule 4 runs
/// across jobs: one `unresolved (resolves to different artifacts per job:
/// …/app:1.0 (job a), …/app:2.0 (job b))` row at the template's scalar
/// (line 4), nothing written, exit 1.
#[test]
fn s61f_row88_both_enabled_unresolved() {
    let files = files_of(&S61F_BOTH);
    let (out, after) = run(&with_all_keys(&files), &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], files[0].1, "{}", out.stdout);
    assert_eq!(out.code, 1, "{}", out.stdout);
    let want = "resolves to different artifacts per job: \
                registry.example.com/teama-docker-dev-local/app:1.0 (job a), \
                registry.example.com/teama-docker-dev-local/app:2.0 (job b)";
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["line"].clone(), r["status"].clone(), r["reason"].clone()))
        .collect();
    let row = (
        serde_json::json!(4),
        serde_json::json!("unresolved"),
        serde_json::json!(want),
    );
    assert_eq!(seen, [row], "{}", out.stdout);
}

/// T31 (row 88, `splice_end` `Err`): one block-scalar use site and one plain
/// use site of `TAG` (`other-readers` case B by a `script:` reader): only the
/// block site is refused (`skipped (edit site has escapes)`, the site-level
/// splice error of `route.rs`); the plain site is pinned under `  # 1.0`,
/// the block scalar unchanged.
#[test]
fn row88_splice_end_err_skips_only_that_site() {
    let text = format!(
        "variables:\n  TAG: \"1.0\"\na:\n  image: {H}/app:$TAG\n  script:\n    - echo $TAG\nb:\n  image: |\n    {H}/app:$TAG\n"
    );
    let files = [(CI, text.clone())];
    let (out, after) = run(&with_all_keys(&files), &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let plain = format!("{H}/app:$TAG@{}  # 1.0", digest_of(&format!("{H}/app:1.0")));
    let want = text.replace(
        &format!("{H}/app:$TAG\n  script"),
        &format!("{plain}\n  script"),
    );
    assert_eq!(after[CI], want, "{}", out.stdout);
    let seen: Vec<_> = (rows(&out.stdout).iter())
        .map(|r| (r["line"].clone(), r["status"].clone(), r["reason"].clone()))
        .collect();
    let block = (
        serde_json::json!(9),
        serde_json::json!("skipped"),
        serde_json::json!("edit site has escapes"),
    );
    let pinned = (
        serde_json::json!(4),
        serde_json::json!("pinned"),
        serde_json::Value::Null,
    );
    assert_eq!(seen, [pinned, block], "{}", out.stdout);
}

/// S55 with `SVC_VERSION` bumped to `tag` after S55's pins at `2.4.1`.
fn s55_bumped(tag: &str) -> Vec<(&'static str, String)> {
    let mut files = files_with(&S55, S55_MATCH);
    files[0].1 = s55_pinned("2.4.1");
    files[0].1 = files[0].1.replace("\"2.4.1\"", &format!("\"{tag}\""));
    files
}

/// A single-line use `image: …/app:$TAG@<digest of tag>  # <tag>` with
/// `TAG: "<tag>"`.
fn single_line(tag: &str) -> String {
    let digest = digest_of(&format!("{H}/app:{tag}"));
    format!("variables:\n  TAG: \"{tag}\"\njob:\n  image: {H}/app:$TAG@{digest}  # {tag}\n")
}

/// T32 (S62 second run; row 87): S55's output on a second run: no edits,
/// both rows `ok`, no `resolved_anyway`.
#[test]
fn s62_second_run_no_edits() {
    let files = files_with(&S55, S55_MATCH);
    let mut again = files.clone();
    again[0].1 = s55_pinned("2.4.1");
    let (out, after) = run(&again, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"));
    let ok = (serde_json::json!("ok"), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [ok.clone(), ok], "{}", out.stdout);
    assert!(
        rows(&out.stdout)
            .iter()
            .all(|r| r["resolved_anyway"].is_null())
    );
}

/// T32 (S62 row 87, bump): `SVC_VERSION` `2.5.0` after the pins at `2.4.1`:
/// `--check` exits 1 and writes nothing; a run writes both new digests and
/// one `# 2.5.0`, the rows are `pinned` with no moved reason, with
/// `moved-tags` `image-exact = "block"` too (exit 0 after the run).
#[test]
fn s62_row87_bump_repins() {
    let bumped = s55_bumped("2.5.0");
    let (check, after) = run(&bumped, &["gitlab-ci", "--check", "--json"]);
    assert_eq!(check.code, 1, "{}{}", check.stdout, check.stderr);
    assert_eq!(after[CI], bumped[0].1);

    let (out, after) = run(&bumped, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.5.0"));
    let pinned = (serde_json::json!("pinned"), serde_json::Value::Null);
    assert_eq!(
        verdicts(&out),
        [pinned.clone(), pinned.clone()],
        "{}",
        out.stdout
    );

    let mut blocked = s55_bumped("2.5.0");
    let config = format!("{BLOCK}{S55_MATCH}");
    blocked
        .iter_mut()
        .find(|(rel, _)| *rel == CONFIG)
        .unwrap()
        .1 = config;
    let (out, after) = run(&blocked, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.5.0"));
    assert_eq!(verdicts(&out), [pinned.clone(), pinned], "{}", out.stdout);
}

/// T32 (S62, moved verdicts; §5.7): the S55 pins at `2.4.1` whose digest
/// is the registry's answer for `2.5.0` (the registry now serves another
/// digest for `2.4.1`). Under `block`, with the comment kept: the moved
/// verdict, nothing written; without the comment: the moved verdict too;
/// `--accept-moved` writes the comment `# 2.4.1` (the recorded tag, D420).
/// With the table removed (`block` kept) the pins are still maintained:
/// the moved verdict, nothing new written.
#[test]
fn s62_moved_verdicts() {
    let other = digest_of(&format!("{H}/api:2.5.0"));
    let kept = s55_pinned("2.4.1").replace(&digest_of(&format!("{H}/api:2.4.1")), &other);
    let bare = kept.replace("  # 2.4.1", "");
    let block = format!("{BLOCK}{S55_MATCH}");
    let moved = ("unresolved".to_string(), "moved".to_string());
    let ok = ("ok".to_string(), "-".to_string());

    let files = [(CI, kept.clone()), (CONFIG, block.clone())];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], kept, "{}", out.stdout);
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(classes(&out), [moved.clone(), ok.clone()], "{}", out.stdout);

    let files = [(CI, bare.clone()), (CONFIG, block.clone())];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], bare, "{}", out.stdout);
    assert_eq!(classes(&out), [moved.clone(), ok.clone()], "{}", out.stdout);

    let files = [(CI, kept.clone()), (CONFIG, block)];
    let (out, after) = run(&files, &["gitlab-ci", "--json", "--accept-moved"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"), "{}", out.stdout);

    let gone = [(CI, kept.clone()), (CONFIG, BLOCK.to_string())];
    let (out, after) = run(&gone, &["gitlab-ci", "--json"]);
    assert_eq!(after[CI], kept, "{}", out.stdout);
    assert_eq!(classes(&out), [moved, ok], "{}", out.stdout);
}

/// T32 (S62, `--update`; plan): `--update` with a newer tag served does not
/// offer a tag edit: the definition is unchanged, both rows `ok`.
#[test]
fn s62_update_not_offered() {
    let files = [
        (CI, s55_pinned("2.4.1")),
        (CONFIG, format!("version = 1\n{S55_MATCH}")),
    ];
    let (out, after) = run_tags(
        &files,
        &["gitlab-ci", "--update", "--json"],
        &["2.4.1", "2.5.0"],
    );
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_pinned("2.4.1"));
    let ok = (serde_json::json!("ok"), serde_json::Value::Null);
    assert_eq!(verdicts(&out), [ok.clone(), ok], "{}", out.stdout);
}

/// T32 (S62, single-line and block bumps; plan review H3): a bump of
/// `2.4.1` → `2.5.0` re-pins each use in place and replaces its comment:
/// exactly one `# 2.5.0` per line, no `2.4.1` left, never both; a third
/// run edits nothing. The block sequence of S55 (default mode) and a
/// single-line `image: …/app:$TAG@<digest>  # 2.4.1`, in both modes.
#[test]
fn s62_single_line_bump_replaces_comment() {
    let table = format!("version = 1\n{S55_MATCH}");
    let block = s55_block_pinned("2.4.1");
    let block_bumped = block.replace("SVC_VERSION: \"2.4.1\"", "SVC_VERSION: \"2.5.0\"");
    let files = [(CI, block_bumped), (CONFIG, table.clone())];
    let (out, after) = run(&files, &["gitlab-ci", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(after[CI], s55_block_pinned("2.5.0"), "{}", out.stdout);
    assert!(!after[CI].contains("2.4.1"), "{}", after[CI]);
    let third = [(CI, after[CI].clone()), (CONFIG, table)];
    let (out, again) = run(&third, &["gitlab-ci", "--json"]);
    assert_eq!(again[CI], after[CI], "{}", out.stdout);
    assert_eq!(out.code, 0, "{}", out.stdout);

    let line = single_line("2.4.1").replace("TAG: \"2.4.1\"", "TAG: \"2.5.0\"");
    for (mode, extra) in MODES {
        let args: Vec<&str> = [&["gitlab-ci", "--json"], extra].concat();
        let (out, after) = run(&[(CI, line.clone())], &args);
        assert_eq!(after[CI], single_line("2.5.0"), "{mode}: {}", out.stdout);
        let got = &after[CI];
        assert_eq!(got.matches("# 2.5.0").count(), 1, "{mode}: {got}");
        assert!(!got.contains("2.4.1"), "{mode}: {got}");
        let (_, again) = run(&[(CI, got.clone())], &args);
        assert_eq!(&again[CI], got, "{mode}");
    }
}

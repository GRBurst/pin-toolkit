//! The helm plugin through `execute` (spec §4 H2/H3, M8a): values files
//! walked next to the gitlab-ci files, against the fakes of the
//! pin-gitlab-ci harness. Plan §E rows E1–E11 (T18) and the toolkit
//! snapshots of the pin-helm `maps.yaml` and `strings.yaml` fixtures.
//! Accept snapshots with `INSTA_UPDATE=always`, review with `git diff`.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};

use common::{Fakes, fake_hex, redact, start_fakes};
use pin_toolkit::Output;
use serde_json::Value;
use support::{fakes, no_summary, repo, run_tuned, write};

/// The resolvers of a run, pointed at `f` (also `quay.io`, which the
/// pin-helm fixtures name).
fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
    move |env| {
        env.base_urls
            .registry
            .insert("quay.io".to_string(), registry.clone());
        fakes(registry, gitlab)(env)
    }
}

/// `argv` in `root` against the fakes `f`, empty env.
async fn run(f: &Fakes, root: &Path, argv: &[&str]) -> Output {
    run_tuned(root, argv, &[], tune(f)).await
}

/// The fake digest of the Docker Hub image `repo:tag`.
fn hub_digest(repo: &str, tag: &str) -> String {
    format!("sha256:{}", fake_hex(&format!("library/{repo}:{tag}"), 64))
}

/// `root/rel` as text.
fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

/// stdout as one JSON report.
fn json(out: &Output) -> Value {
    serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", out.stdout, out.stderr))
}

/// The `helm:values-image` rows of a human report.
fn helm_rows(out: &Output) -> Vec<&str> {
    out.stdout
        .lines()
        .filter(|l| l.contains("  helm:values-image  "))
        .collect()
}

/// The ids under the JSON report's `plugins`.
fn plugin_ids(v: &Value) -> Vec<&str> {
    v["plugins"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

/// The D39 conflict text: walk.rs `claimed_by` for `file` claimed by
/// gitlab-ci and helm (copied from the source, l.≈299–302).
fn claimed_by_gitlab_ci_and_helm(file: &str) -> String {
    format!(
        "{file} is claimed by gitlab-ci and helm (narrow their `files` globs, or choose one: pin-toolkit <plugin> {file})"
    )
}

const CI: &str = "image: alpine:3.20\n";
const VALUES_STRING: &str = "image: nginx:1.25\n";
const VALUES_MAP: &str = "image:\n  repository: nginx\n  tag: \"1.25\"\n";

/// The pinned forms of [`CI`], [`VALUES_STRING`] and [`VALUES_MAP`].
fn pinned_ci() -> String {
    format!("image: alpine:3.20@{}\n", hub_digest("alpine", "3.20"))
}
fn pinned_string() -> String {
    format!("image: nginx:1.25@{}\n", hub_digest("nginx", "1.25"))
}
fn pinned_map() -> String {
    format!(
        "image:\n  repository: nginx\n  tag: \"1.25@{}\"\n",
        hub_digest("nginx", "1.25")
    )
}

/// T16: helm is built and on by default: a walked `charts/a/values.yaml`
/// gets one `helm:values-image` row and is pinned.
#[tokio::test]
async fn helm_runs_on_walked_values_file() {
    let f = start_fakes().await;
    let root = repo("helm-walked");
    write(&root, "charts/a/values.yaml", "image: nginx:1.25\n");
    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stderr, "");
    assert_eq!(read(&root, "charts/a/values.yaml"), pinned_string());
    let rows = helm_rows(&out);
    assert_eq!(rows.len(), 1, "stdout: {}", out.stdout);
    assert!(
        rows[0].starts_with("charts/a/values.yaml:1  helm:values-image  pinned  nginx:1.25 -> "),
        "stdout: {}",
        out.stdout
    );
}

/// A repo with `.gitlab-ci.yml`, `charts/a/values.yaml` (string form) and
/// `deploy/values-prod.yaml` (map form).
fn two_plugin_repo(name: &str) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", CI);
    write(&root, "charts/a/values.yaml", VALUES_STRING);
    write(&root, "deploy/values-prod.yaml", VALUES_MAP);
    root
}

/// E1: one walk feeds both plugins; the human report ends with one summary
/// line per plugin, the JSON `plugins` partition the summary.
#[tokio::test]
async fn two_plugins_human_and_json() {
    let f = start_fakes().await;
    let root = two_plugin_repo("helm-e1-human");
    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let (alpine, nginx) = (hub_digest("alpine", "3.20"), hub_digest("nginx", "1.25"));
    let want = [
        format!(
            ".gitlab-ci.yml:1  gitlab-ci:image  pinned  alpine:3.20 -> alpine:3.20@{alpine}  # alpine:3.20"
        ),
        format!(
            "charts/a/values.yaml:1  helm:values-image  pinned  nginx:1.25 -> nginx:1.25@{nginx}  # nginx:1.25"
        ),
        format!(
            "deploy/values-prod.yaml:2  helm:values-image  pinned  nginx:1.25 -> nginx:1.25@{nginx}  # nginx:1.25"
        ),
        "pinned: 3, ok: 0, updated: 0, skipped: 0, unresolved: 0".to_string(),
        "gitlab-ci: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0".to_string(),
        "helm: pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0".to_string(),
    ];
    assert_eq!(out.stdout.lines().collect::<Vec<_>>(), want);
    assert_eq!(read(&root, ".gitlab-ci.yml"), pinned_ci());
    assert_eq!(read(&root, "charts/a/values.yaml"), pinned_string());
    assert_eq!(read(&root, "deploy/values-prod.yaml"), pinned_map());

    let root = two_plugin_repo("helm-e1-json");
    let out = run(&f, &root, &["pin-toolkit", "--json"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v = json(&out);
    assert_eq!(plugin_ids(&v), ["gitlab-ci", "helm"]);
    let pinned = |p: &str| v["plugins"][p]["summary"]["pinned"].as_u64();
    assert_eq!(
        (
            pinned("gitlab-ci"),
            pinned("helm"),
            v["summary"]["pinned"].as_u64()
        ),
        (Some(1), Some(2), Some(3))
    );
    for p in ["gitlab-ci", "helm"] {
        assert_eq!(v["plugins"][p]["errors"], Value::Array(vec![]), "{p}");
    }
    let plugins: Vec<&str> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["plugin"].as_str().unwrap())
        .collect();
    assert_eq!(plugins, ["gitlab-ci", "helm", "helm"]);
}

/// E2: a walked file both plugins claim is a file error under the first
/// plugin in compiled order (gitlab-ci); the other files are still pinned.
#[tokio::test]
async fn walked_file_claimed_twice_is_a_file_error() {
    let f = start_fakes().await;
    let root = two_plugin_repo("helm-e2");
    write(&root, ".gitlab/ci/values.yml", VALUES_STRING);
    let out = run(&f, &root, &["pin-toolkit", "--json"]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    let v = json(&out);
    let file = ".gitlab/ci/values.yml";
    assert_eq!(
        v["plugins"]["gitlab-ci"]["errors"],
        serde_json::json!([{ "file": file, "message": claimed_by_gitlab_ci_and_helm(file) }])
    );
    assert_eq!(v["plugins"]["helm"]["errors"], Value::Array(vec![]));
    assert_eq!(v["summary"]["pinned"].as_u64(), Some(3));
    assert_eq!(read(&root, file), VALUES_STRING);
    assert_eq!(read(&root, ".gitlab-ci.yml"), pinned_ci());
    assert_eq!(read(&root, "charts/a/values.yaml"), pinned_string());
    assert_eq!(read(&root, "deploy/values-prod.yaml"), pinned_map());
}

/// E3: the same file named explicitly is fatal before any run: exit 2,
/// stdout empty, nothing written, no registry request.
#[tokio::test]
async fn explicit_file_claimed_twice_exits_before_run() {
    let f = start_fakes().await;
    let root = repo("helm-e3");
    let file = ".gitlab/ci/values.yml";
    write(&root, file, VALUES_STRING);
    let out = run(&f, &root, &["pin-toolkit", file]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert_eq!(
        out.stderr,
        format!("pin-toolkit: {}\n", claimed_by_gitlab_ci_and_helm(file))
    );
    assert_eq!(read(&root, file), VALUES_STRING);
    assert!(f.registry.received_requests().await.unwrap().is_empty());
}

/// E4: `pin-toolkit helm FILE` claims the file regardless of the globs.
#[tokio::test]
async fn subcommand_claims_regardless() {
    let f = start_fakes().await;
    let root = repo("helm-e4");
    let file = ".gitlab/ci/values.yml";
    write(&root, file, VALUES_STRING);
    write(&root, "notes.yml", VALUES_MAP);
    let out = run(&f, &root, &["pin-toolkit", "helm", file, "notes.yml"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let rows = helm_rows(&out);
    assert_eq!(rows.len(), 2, "{}", out.stdout);
    assert!(rows[0].starts_with(".gitlab/ci/values.yml:1  helm:values-image  pinned  "));
    assert!(rows[1].starts_with("notes.yml:2  helm:values-image  pinned  "));
    assert!(!out.stdout.contains("gitlab-ci:"), "{}", out.stdout);
    assert_eq!(read(&root, file), pinned_string());
    assert_eq!(read(&root, "notes.yml"), pinned_map());
}

/// E5: `pin-helm` (argv[0] alias) is `pin-toolkit helm`: a walk runs helm
/// only; an explicit file is claimed by helm.
#[tokio::test]
async fn pin_helm_alias_runs_helm() {
    let f = start_fakes().await;
    let root = two_plugin_repo("helm-e5");
    write(&root, "notes.yml", VALUES_STRING);
    let out = run(&f, &root, &["pin-helm"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(helm_rows(&out).len(), 2, "{}", out.stdout);
    assert!(!out.stdout.contains("gitlab-ci:"), "{}", out.stdout);
    assert_eq!(read(&root, ".gitlab-ci.yml"), CI);
    assert_eq!(read(&root, "notes.yml"), VALUES_STRING);

    let out = run(&f, &root, &["/usr/bin/pin-helm", "--json", "notes.yml"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(plugin_ids(&json(&out)), ["helm"]);
    assert_eq!(read(&root, "notes.yml"), pinned_string());
}

/// E6: `--pin helm:values-image=off` finds nothing in the values files;
/// `[plugins.helm] run = false` leaves helm out of the report.
#[tokio::test]
async fn kind_off_and_run_false() {
    let f = start_fakes().await;
    let root = two_plugin_repo("helm-e6");
    let out = run(
        &f,
        &root,
        &["pin-toolkit", "--json", "--pin", "helm:values-image=off"],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v = json(&out);
    assert_eq!(v["plugins"]["helm"]["summary"]["pinned"].as_u64(), Some(0));
    assert_eq!(v["summary"]["pinned"].as_u64(), Some(1));
    assert_eq!(read(&root, "charts/a/values.yaml"), VALUES_STRING);
    assert_eq!(read(&root, "deploy/values-prod.yaml"), VALUES_MAP);

    let root = two_plugin_repo("helm-e6-run");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.helm]\nrun = false\n",
    );
    let out = run(&f, &root, &["pin-toolkit", "--json"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v = json(&out);
    assert_eq!(plugin_ids(&v), ["gitlab-ci"]);
    assert_eq!(v["summary"]["pinned"].as_u64(), Some(1));
    assert_eq!(read(&root, ".gitlab-ci.yml"), pinned_ci());
    assert_eq!(read(&root, "charts/a/values.yaml"), VALUES_STRING);
    assert_eq!(read(&root, "deploy/values-prod.yaml"), VALUES_MAP);
}

/// E7 (M15): `plugins.helm.values.tag-digest = false` skips a map without
/// a digest key instead of writing `tag: "<tag>@<digest>"`.
#[tokio::test]
async fn tag_digest_false_end_to_end() {
    let f = start_fakes().await;
    let root = repo("helm-e7");
    write(&root, "values.yaml", VALUES_MAP);
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.helm]\nvalues = { tag-digest = false }\n",
    );
    let out = run(&f, &root, &["pin-toolkit"]).await;
    let stderr = no_summary(&out.stderr);
    assert_eq!((out.code, stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        helm_rows(&out),
        [
            "values.yaml:2  helm:values-image  skipped (no digest key)  nginx:1.25 -> -  # nginx:1.25"
        ]
    );
    assert_eq!(read(&root, "values.yaml"), VALUES_MAP);

    std::fs::remove_file(root.join(".pin-toolkit.toml")).unwrap();
    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(read(&root, "values.yaml"), pinned_map());
}

/// E8: `--check` exits 1 when a values file would be pinned and writes
/// nothing; `--dry-run` reports the pin and leaves the bytes.
#[tokio::test]
async fn check_and_dry_run() {
    let f = start_fakes().await;
    let root = repo("helm-e8");
    write(&root, "values.yaml", VALUES_MAP);
    let out = run(&f, &root, &["pin-toolkit", "--check"]).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert_eq!(read(&root, "values.yaml"), VALUES_MAP);

    let out = run(&f, &root, &["pin-toolkit", "--dry-run"]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        helm_rows(&out)[0].starts_with("values.yaml:2  helm:values-image  pinned  "),
        "{}",
        out.stdout
    );
    assert_eq!(read(&root, "values.yaml"), VALUES_MAP);

    std::fs::write(root.join("values.yaml"), pinned_map()).unwrap();
    let out = run(&f, &root, &["pin-toolkit", "--check"]).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
}

/// E9: an unparseable values file is one parse error under helm (exit 2);
/// the other files are still processed.
#[tokio::test]
async fn helm_parse_error_is_a_helm_error() {
    let f = start_fakes().await;
    let root = two_plugin_repo("helm-e9");
    write(&root, "charts/b/values.yaml", "image: [\n");
    let out = run(&f, &root, &["pin-toolkit", "--json"]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    let v = json(&out);
    let errors = v["plugins"]["helm"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["file"], "charts/b/values.yaml");
    assert!(errors[0]["line"].is_u64(), "{errors:?}");
    assert_eq!(v["plugins"]["gitlab-ci"]["errors"], Value::Array(vec![]));
    assert_eq!(v["summary"]["pinned"].as_u64(), Some(3));
    assert_eq!(read(&root, "charts/b/values.yaml"), "image: [\n");
}

/// E10 (M29): `plugins.helm.ignore` matches the composed reference: an
/// ignored image gets no row and stays as it is.
#[tokio::test]
async fn helm_ignore() {
    let f = start_fakes().await;
    let root = repo("helm-e10");
    write(
        &root,
        "values.yaml",
        "image: nginx:1.25\nside:\n  image:\n    repository: alpine\n    tag: \"3.20\"\n",
    );
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.helm]\nignore = [\"nginx:*\"]\n",
    );
    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let rows = helm_rows(&out);
    assert_eq!(rows.len(), 1, "{}", out.stdout);
    assert!(rows[0].starts_with("values.yaml:4  helm:values-image  pinned  alpine:3.20 -> "));
    assert_eq!(
        read(&root, "values.yaml"),
        format!(
            "image: nginx:1.25\nside:\n  image:\n    repository: alpine\n    tag: \"3.20@{}\"\n",
            hub_digest("alpine", "3.20")
        )
    );
}

/// No raw ESC, BEL, CR or bidi override on either stream (as terminal.rs).
fn assert_no_raw_controls(out: &Output) {
    for (name, text) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
        for c in ['\x1b', '\x07', '\r', '\u{202e}'] {
            assert!(!text.contains(c), "{name} has raw {c:?}: {text:?}");
        }
    }
}

/// E11 (review M4): YAML escapes decode to control bytes (as terminal.rs
/// `EVIL`); the references are unparseable, the human report escapes the
/// decoded text, the JSON report carries it raw (serde escapes it).
#[tokio::test]
async fn control_chars_escaped() {
    let f = start_fakes().await;
    let root = repo("helm-e11");
    let text = concat!(
        "image: \"evil\\e]0;PWNED\\a.example/x:1\"\n",
        "m:\n",
        "  image: {repository: \"a\\e]0;x\\a/b\", tag: \"1\"}\n",
    );
    write(&root, "values.yaml", text);
    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_no_raw_controls(&out);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let rows = helm_rows(&out);
    assert_eq!(rows.len(), 2, "{}", out.stdout);
    for (row, line, reference) in [
        (rows[0], 1, "evil\\u{1b}]0;PWNED\\u{7}.example/x:1"),
        (rows[1], 3, "a\\u{1b}]0;x\\u{7}/b:1"),
    ] {
        assert!(
            row.starts_with(&format!(
                "values.yaml:{line}  helm:values-image  skipped (unparseable reference)  "
            )) && row.ends_with(&format!(" -> -  # {reference}")),
            "{row}"
        );
    }
    assert_eq!(read(&root, "values.yaml"), text);

    let out = run(&f, &root, &["pin-toolkit", "--json"]).await;
    let v = json(&out);
    let references: Vec<&str> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["reference"].as_str().unwrap())
        .collect();
    assert_eq!(
        references,
        ["evil\x1b]0;PWNED\x07.example/x:1", "a\x1b]0;x\x07/b:1"]
    );
    assert!(f.registry.received_requests().await.unwrap().is_empty());
}

/// The loki shape of final review H1: a block scalar whose first content
/// line is a template, before [`VALUES_MAP`].
const LOKI_SHAPE: &str = "loki:\n  config: |\n    {{- if .Values.enterprise.enabled}}\n    auth_enabled: true\n    {{- end }}\n";

/// E12 (final review H1): a walked values file with template-only lines in
/// a block scalar is no file error: `--check` exits 1 (the image map would
/// be pinned), the pin leaves the block scalar's bytes, `--check` is then
/// green.
#[tokio::test]
async fn block_scalar_template_lines_end_to_end() {
    let f = start_fakes().await;
    let root = repo("helm-e12");
    let text = format!("{LOKI_SHAPE}{VALUES_MAP}");
    write(&root, "charts/loki/values.yaml", &text);
    let out = run(&f, &root, &["pin-toolkit", "--check"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (1, ""), "{}", out.stdout);
    assert_eq!(read(&root, "charts/loki/values.yaml"), text);

    let out = run(&f, &root, &["pin-toolkit"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let pinned = format!("{LOKI_SHAPE}{}", pinned_map());
    assert_eq!(read(&root, "charts/loki/values.yaml"), pinned);

    let out = run(&f, &root, &["pin-toolkit", "--check"]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
}

/// The pin-helm fixture `{stem}.yaml` as text.
fn fixture(stem: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pin-helm/tests/fixtures")
        .join(format!("{stem}.yaml"));
    std::fs::read_to_string(p).unwrap()
}

/// `pin-toolkit helm [--json] --concurrency 4 {stem}.yaml` over a fresh
/// copy of the fixture; only moved-tag warnings on stderr. Returns stdout.
async fn toolkit(f: &Fakes, stem: &str, json: bool) -> String {
    let root = repo(&format!("helm-snap-{stem}-{json}"));
    let name = format!("{stem}.yaml");
    write(&root, &name, &fixture(stem));
    let mut argv = vec!["pin-toolkit", "helm", "--concurrency", "4"];
    if json {
        argv.push("--json");
    }
    argv.push(&name);
    let out = run(f, &root, &argv).await;
    assert_eq!(out.code, 0, "{stem}: {}", out.stderr);
    for line in out.stderr.lines() {
        assert!(
            line.starts_with("pin-toolkit: summary: ")
                || line.starts_with("pin-toolkit: warning: ") && line.contains(": tag moved: "),
            "{stem} ({json}): unexpected stderr line {line:?}"
        );
    }
    std::fs::remove_dir_all(&root).unwrap();
    out.stdout
}

/// The toolkit's human and JSON reports over the pin-helm `maps` and
/// `strings` fixtures (pin mode).
#[tokio::test]
async fn toolkit_snapshots_over_helm_fixtures() {
    let f = start_fakes().await;
    for stem in ["maps", "strings"] {
        let human = toolkit(&f, stem, false).await;
        insta::assert_snapshot!(format!("{stem}__pin__human"), redact(&human));
        let json = toolkit(&f, stem, true).await;
        insta::assert_snapshot!(format!("{stem}__pin__json"), redact(&json));
    }
}

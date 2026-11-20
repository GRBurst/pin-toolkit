//! M7 (spec C5): `helm-oci` charts in script lines through `execute`,
//! against the fakes of the pin-gitlab-ci harness and the §G.8 fixture
//! `ci-update-helm-oci.yml`.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeMap;
use std::path::Path;

use common::{FIXTURES, Fakes, chart_digest_of, gitlab_client, registry_client, start_fakes};
use pin_core::plugin::{DynPlugin, KindSet};
use pin_core::run::{AgePolicy, Ctx, ResolverEnv, UpdatePolicy, now_unix};
use pin_gitlab_ci::{GitlabCi, KINDS};
use serde_json::{Value, json};
use support::{fakes, repo, run_tuned, write};

const CI: &str = ".gitlab-ci.yml";

/// The §G.8 fixture text.
fn fixture() -> String {
    std::fs::read_to_string(Path::new(FIXTURES).join("ci-update-helm-oci.yml")).unwrap()
}

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// Copy of exit_codes.rs `p_exit` (Design notes §E.4): 2 on a file error,
/// else 1 when a row is unresolved or (`--check`) would change, else 0.
fn p_exit(v: &Value, check: bool) -> u8 {
    let errors = v["plugins"]
        .as_object()
        .expect("plugins object")
        .values()
        .any(|p| !p["errors"].as_array().expect("errors array").is_empty());
    let n = |k: &str| v["summary"][k].as_u64().expect("summary count");
    if errors {
        2
    } else {
        u8::from(n("unresolved") > 0 || (check && n("pinned") + n("updated") > 0))
    }
}

/// `pin-toolkit --json {args}` in `root`; the report and the exit code.
async fn run_json(f: &Fakes, root: &Path, args: &[&str], vars: &[(&str, &str)]) -> (Value, u8) {
    let mut argv = vec!["pin-toolkit", "--json"];
    argv.extend_from_slice(args);
    let out = run_tuned(root, &argv, vars, tune(f)).await;
    let v: Value = serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{args:?}: {e}: {}{}", out.stdout, out.stderr));
    (v, out.code)
}

/// The rows of `v`.
fn results(v: &Value) -> &Vec<Value> {
    v["results"].as_array().expect("results array")
}

/// `line → status` of the `helm-oci` rows.
fn helm_statuses(v: &Value) -> BTreeMap<u64, String> {
    results(v)
        .iter()
        .filter(|r| r["kind"] == "helm-oci")
        .map(|r| {
            (
                r["line"].as_u64().unwrap(),
                r["status"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The kinds of the rows of `v`, sorted, deduplicated.
fn kinds(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = results(v)
        .iter()
        .map(|r| r["kind"].as_str().unwrap().to_string())
        .collect();
    k.sort();
    k.dedup();
    k
}

/// §G.8 pin rows: line → status.
fn pin_statuses() -> BTreeMap<u64, String> {
    [
        (9, "pinned"),
        (10, "pinned"),
        (11, "pinned"),
        (12, "pinned"),
        (13, "pinned"),
        (16, "pinned"),
        (21, "pinned"),
        (22, "skipped"),
        (23, "skipped"),
        (30, "ok"),
        (31, "skipped"),
        (32, "pinned"),
    ]
    .into_iter()
    .map(|(l, s)| (l, s.to_string()))
    .collect()
}

/// Guard: `--check` reports the §G.8 pin rows, exits 1 and writes nothing;
/// a plain run exits 0 and writes; the next `--check` exits 0 with every
/// pinned row `ok` (skipped rows stay skipped).
#[tokio::test]
async fn check_reports_and_exits_1() {
    let f = start_fakes().await;
    let root = repo("helm-check");
    let text = fixture();
    write(&root, CI, &text);

    let (v, code) = run_json(&f, &root, &["--check"], &[]).await;
    assert_eq!(helm_statuses(&v), pin_statuses());
    assert_eq!(code, 1);
    assert_eq!(std::fs::read_to_string(root.join(CI)).unwrap(), text);

    let (_, code) = run_json(&f, &root, &[], &[]).await;
    assert_eq!(code, 0);
    let pinned = std::fs::read_to_string(root.join(CI)).unwrap();
    let line9 = pinned.lines().nth(8).unwrap();
    assert_eq!(
        line9,
        format!(
            "    - helm upgrade --install app oci://ghcr.io/org/charts/app@{} --version 1.0.0 -n prod",
            chart_digest_of("app", "1.0.0")
        )
    );

    let (v, code) = run_json(&f, &root, &["--check"], &[]).await;
    assert_eq!(code, 0, "{v}");
    let settled: BTreeMap<u64, String> = pin_statuses()
        .into_iter()
        .map(|(l, s)| (l, if s == "skipped" { s } else { "ok".into() }))
        .collect();
    assert_eq!(helm_statuses(&v), settled);
    assert_eq!(std::fs::read_to_string(root.join(CI)).unwrap(), pinned);
}

/// Guard: the kind switch. `--kind gitlab-ci:image=off` → only helm rows,
/// `--kind gitlab-ci:helm-oci=off` → none, config `kinds = { helm-oci =
/// false }` → none, and `--kind gitlab-ci:helm-oci=on` overrides that (an
/// image job in a second file keeps every run non-empty).
#[tokio::test]
async fn kind_switch_and_flag() {
    let f = start_fakes().await;
    let root = repo("helm-kind");
    write(&root, CI, &fixture());
    write(
        &root,
        ".gitlab/ci/img.yml",
        "build:\n  image: alpine:3.16\n",
    );

    let (v, _) = run_json(&f, &root, &["--check"], &[]).await;
    assert_eq!(kinds(&v), ["helm-oci", "image"]);

    let (v, _) = run_json(
        &f,
        &root,
        &["--check", "--kind", "gitlab-ci:image=off"],
        &[],
    )
    .await;
    assert_eq!(kinds(&v), ["helm-oci"]);
    assert_eq!(helm_statuses(&v), pin_statuses());

    let only_image = ["--check", "--kind", "gitlab-ci:helm-oci=off"];
    let (v, _) = run_json(&f, &root, &only_image, &[]).await;
    assert_eq!(kinds(&v), ["image"]);

    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nkinds = { helm-oci = false }\n",
    );
    let (v, _) = run_json(&f, &root, &["--check"], &[]).await;
    assert_eq!(kinds(&v), ["image"]);

    let on = ["--check", "--kind", "gitlab-ci:helm-oci=on"];
    let (v, _) = run_json(&f, &root, &on, &[]).await;
    assert_eq!(kinds(&v), ["helm-oci", "image"]);
}

/// Guard (P-ignore, D95): `ignore` matches the canonical
/// `oci://host/repo:version`; ignored charts have no row and their lines
/// are not edited; `lib` rows are unaffected.
#[tokio::test]
async fn ignore_pattern_matches_the_canonical_reference() {
    let f = start_fakes().await;
    let root = repo("helm-ignore");
    let text = fixture();
    write(&root, CI, &text);
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nignore = [\"oci://ghcr.io/org/charts/app*\"]\n",
    );

    let (v, code) = run_json(&f, &root, &[], &[]).await;
    assert_eq!(code, 0, "{v}");
    let app = results(&v)
        .iter()
        .filter(|r| {
            r["reference"]
                .as_str()
                .unwrap()
                .starts_with("oci://ghcr.io/org/charts/app")
        })
        .count();
    assert_eq!(app, 0, "{v}");
    let expected: BTreeMap<u64, String> = pin_statuses()
        .into_iter()
        .filter(|(l, _)| [11, 23, 30, 31].contains(l))
        .collect();
    assert_eq!(helm_statuses(&v), expected);

    let written = std::fs::read_to_string(root.join(CI)).unwrap();
    for (i, (o, e)) in text.lines().zip(written.lines()).enumerate() {
        if i + 1 == 11 {
            assert!(e.contains("oci://ghcr.io/org/charts/lib@sha256:"), "{e}");
        } else {
            assert_eq!(e, o, "line {}", i + 1);
        }
    }
}

/// The plugin-level `(line, kind, status, reason, new)` of the `helm-oci`
/// findings of `text` under `update` (the `plan_once` Ctx).
async fn plugin_rows(f: &Fakes, text: &str, update: UpdatePolicy) -> Vec<Value> {
    let ctx = Ctx::new(update, now_unix(), ResolverEnv::default())
        .with_oci(Ok(registry_client(f)))
        .with_gitlab("gitlab.com", Ok(gitlab_client(f)));
    let findings = GitlabCi
        .plan(
            &ctx,
            Path::new(CI),
            text,
            &KindSet::defaults(&KINDS).into(),
            4,
        )
        .await
        .unwrap();
    findings
        .iter()
        .filter(|f| f.kind == pin_gitlab_ci::HELM_OCI)
        .map(|f| json!([f.line + 1, f.kind, f.status.as_str(), f.reason, f.new]))
        .collect()
}

/// The JSON `(line, kind, status, reason, new)` of the `helm-oci` rows.
fn json_rows(v: &Value) -> Vec<Value> {
    results(v)
        .iter()
        .filter(|r| r["kind"] == "helm-oci")
        .map(|r| json!([r["line"], r["kind"], r["status"], r["reason"], r["new"]]))
        .collect()
}

/// An update mode: args, env vars, the plugin-level policy, `--check`.
type Mode<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], UpdatePolicy, bool);

/// Guard: per update mode the JSON helm rows equal the plugin-level
/// findings under the same `UpdatePolicy`; the exit code is P-exit.
#[tokio::test]
async fn update_modes_rows_and_exit() {
    let f = start_fakes().await;
    let text = fixture();
    let on = UpdatePolicy {
        enabled: true,
        ..UpdatePolicy::for_tests()
    };
    let modes: [Mode; 4] = [
        (&["--update"], &[], on.clone(), false),
        (
            &["--update", "--update-major"],
            &[],
            UpdatePolicy {
                allow_major: true,
                ..on.clone()
            },
            false,
        ),
        (
            &["--update", "--min-age-days", "14"],
            &[("PIN_TOOLKIT_RELEASE_AGE_UNKNOWN", "block")],
            UpdatePolicy {
                min_age_days: 14,
                unknown_age: AgePolicy::Block,
                ..on.clone()
            },
            false,
        ),
        (&["--check", "--update"], &[], on.clone(), true),
    ];
    let mut seen = Vec::new();
    for (i, (args, vars, policy, check)) in modes.into_iter().enumerate() {
        let root = repo(&format!("helm-update-{i}"));
        write(&root, CI, &text);
        let (v, code) = run_json(&f, &root, args, vars).await;
        let got = json_rows(&v);
        assert_eq!(got.len(), 12, "{args:?}");
        assert_eq!(got, plugin_rows(&f, &text, policy).await, "{args:?}");
        assert_eq!(code, p_exit(&v, check), "{args:?}");
        seen.push(got);
    }
    // non-vacuity: the modes differ (1.2.0 / 2.0.0 / age-blocked)
    assert_ne!(seen[0], seen[1]);
    assert_ne!(seen[0], seen[2]);
    assert_eq!(seen[0], seen[3]);
}

/// Guard: `helm push` and wrapped helm (`docker run … helm`, `sudo`, `env`,
/// `timeout`) are no targets: no rows, exit 0, the file unchanged.
#[tokio::test]
async fn push_and_wrapped_helm_have_no_rows() {
    let f = start_fakes().await;
    let root = repo("helm-wrapped");
    let text = "\
a:
  script:
    - helm push app-1.0.0.tgz oci://ghcr.io/org/charts
    - docker run --rm alpine/helm pull oci://ghcr.io/org/charts/app --version 1.0.0
    - sudo helm pull oci://ghcr.io/org/charts/app --version 1.0.0
    - env HELM_X=1 helm pull oci://ghcr.io/org/charts/app
    - timeout 60 helm pull oci://ghcr.io/org/charts/app
";
    write(&root, CI, text);
    let (v, code) = run_json(&f, &root, &[], &[]).await;
    assert_eq!(results(&v).len(), 0, "{v}");
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(root.join(CI)).unwrap(), text);
}

/// Guard (D97): a pull under a literal `helm push` destination of the same
/// file (another job) is `skipped (pushed in this pipeline)` without any
/// registry request for it; exit 0. The `lib` pull shows that requests are
/// recorded.
#[tokio::test]
async fn pushed_chart_is_skipped_without_request() {
    let f = start_fakes().await;
    let root = repo("helm-pushed");
    let text = "\
build:
  script:
    - helm push app-1.0.0.tgz oci://ghcr.io/org/built
deploy:
  script:
    - helm upgrade --install app oci://ghcr.io/org/built/app --version 1.0.0
    - helm pull oci://ghcr.io/org/charts/lib --version 0.1.0
";
    write(&root, CI, text);
    let (v, code) = run_json(&f, &root, &[], &[]).await;
    assert_eq!(code, 0, "{v}");
    let rows: Vec<Value> = results(&v)
        .iter()
        .map(|r| json!([r["line"], r["status"], r["reason"]]))
        .collect();
    assert_eq!(
        rows,
        [
            json!([6, "skipped", "pushed in this pipeline"]),
            json!([7, "pinned", null]),
        ]
    );
    let paths: Vec<String> = f
        .registry
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_string())
        .collect();
    assert!(
        paths.iter().any(|p| p.contains("org/charts/lib")),
        "{paths:?}"
    );
    assert!(!paths.iter().any(|p| p.contains("org/built")), "{paths:?}");
}

//! G1 (spec C3b): `include: - component:` items through `execute`, against
//! the fakes of the pin-gitlab-ci harness. An include component is the
//! `component` kind with the root `component:` rules, in every mode.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeMap;

use common::{Fakes, fake_hex, start_fakes};
use support::{fakes, repo, run_tuned, write};

/// Table V (Design notes §E.3): one file per value for the root form.
const V: [&str; 10] = [
    "gitlab.com/g/p/c@1.0.0",
    "gitlab.com/g/p/c@main",
    "gitlab.com/g/p/c@~latest",
    "gitlab.com/g/p/c@1.0",
    "gitlab.com/g/p/c@e3262fdd0914fa823210cdb79a8c421e2cef79d8",
    "other.example.com/g/p/c@1.0.0",
    "$CI_SERVER_FQDN/g/p/c@1.0.0",
    "$CI_SERVER_HOST/g/p/c@1.0.0",
    "gitlab.com/g/missing/c@1.0.0",
    "gitlab.com/g/p/c",
];

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// Design notes §E.4 (P-exit): 2 on a file error, else 1 when a row is
/// unresolved or (`--check`) would change, else 0.
fn p_exit(v: &serde_json::Value, check: bool) -> u8 {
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

/// `(kind, status, reason, new)` of every row of `file`, keyed by reference.
fn rows_of(
    v: &serde_json::Value,
    keep: impl Fn(&str) -> bool,
) -> BTreeMap<String, serde_json::Value> {
    v["results"]
        .as_array()
        .expect("results array")
        .iter()
        .filter(|r| keep(r["file"].as_str().unwrap()))
        .map(|r| {
            (
                r["reference"].as_str().unwrap().to_string(),
                serde_json::json!([r["kind"], r["status"], r["reason"], r["new"]]),
            )
        })
        .collect()
}

/// Guard (green at RED): every mode gives the include rows the same
/// (kind, status, reason, new) as the root rows of the same values; each
/// include row is `component` of `gitlab-ci`; the exit code is P-exit.
#[tokio::test]
async fn include_component_semantics_match_root_component() {
    let f = start_fakes().await;
    let modes: [(&[&str], bool); 4] = [
        (&[], false),
        (&["--update"], false),
        (&["--update", "--min-age-days", "14"], false),
        (&["--check"], true),
    ];
    for (i, (mode, check)) in modes.iter().enumerate() {
        let root = repo(&format!("inc-sem-{i}"));
        let mut include = String::from("include:\n");
        for (j, v) in V.iter().enumerate() {
            write(
                &root,
                &format!("r{j}.gitlab-ci.yml"),
                &format!("component: {v}\n"),
            );
            include.push_str(&format!(
                "  - component: {v}\n    inputs:\n      stage: build\n"
            ));
        }
        write(&root, "i.gitlab-ci.yml", &include);

        let mut argv = vec!["pin-toolkit", "--json"];
        argv.extend_from_slice(mode);
        let out = run_tuned(&root, &argv, &[], tune(&f)).await;
        let v: serde_json::Value = serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("{mode:?}: {e}: {}", out.stderr));

        let roots = rows_of(&v, |file| file.starts_with('r'));
        let includes = rows_of(&v, |file| file == "i.gitlab-ci.yml");
        assert_eq!(roots.len(), V.len(), "{mode:?}");
        assert_eq!(includes, roots, "{mode:?}");
        // review L4: keyed maps would hide duplicate rows
        let include_rows = v["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["file"] == "i.gitlab-ci.yml")
            .count();
        assert_eq!(include_rows, V.len(), "{mode:?}");
        for r in v["results"].as_array().unwrap() {
            if r["file"] == "i.gitlab-ci.yml" {
                assert_eq!(r["kind"], "component", "{mode:?}");
                assert_eq!(r["plugin"], "gitlab-ci", "{mode:?}");
            }
        }
        assert_eq!(out.code, p_exit(&v, *check), "{mode:?}: {}", out.stderr);
    }
}

/// G1 (C3b): `--check` is pure and exits 1 on a pinned include component;
/// a plain run pins it (`# 1.0.0` comment); the next `--check` is `ok`.
#[tokio::test]
async fn include_component_check_then_pin_then_check() {
    let f = start_fakes().await;
    let root = repo("inc-check-pin");
    let text = "include:\n  - component: gitlab.com/g/p/c@1.0.0\n";
    write(&root, ".gitlab-ci.yml", text);

    let out = run_tuned(&root, &["pin-toolkit", "--check"], &[], tune(&f)).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains(".gitlab-ci.yml:2  gitlab-ci:component  pinned  "),
        "{}",
        out.stdout
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        text
    );

    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let sha = fake_hex("g%2Fp@1.0.0", 40);
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        format!("include:\n  - component: gitlab.com/g/p/c@{sha}  # 1.0.0\n")
    );

    let out = run_tuned(&root, &["pin-toolkit", "--check"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains(".gitlab-ci.yml:2  gitlab-ci:component  ok  "),
        "{}",
        out.stdout
    );
}

/// The repo of the walk-scope tests: `.gitlab-ci.yml` includes two local
/// files; each local file has a component include item.
fn local_include_repo(name: &str) -> std::path::PathBuf {
    let root = repo(name);
    write(
        &root,
        ".gitlab-ci.yml",
        "include:\n  - local: .gitlab/ci/build.yml\n  - local: ci/other.yml\n",
    );
    let item = "include:\n  - component: gitlab.com/g/p/c@1.0.0\n";
    write(&root, ".gitlab/ci/build.yml", item);
    write(&root, "ci/other.yml", item);
    root
}

/// G1 walk scope (guard, green at RED): the default `files` claim
/// `.gitlab/ci/**/*.yml` and not `ci/other.yml`; the `local:` include is
/// never followed.
#[tokio::test]
async fn include_component_in_claimed_local_file() {
    let f = start_fakes().await;
    let root = local_include_repo("inc-claimed");
    let other = std::fs::read_to_string(root.join("ci/other.yml")).unwrap();
    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains(".gitlab/ci/build.yml:2  gitlab-ci:component  pinned  "),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("ci/other.yml"), "{}", out.stdout);
    assert!(
        out.stdout
            .ends_with("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "{}",
        out.stdout
    );
    assert_eq!(
        std::fs::read_to_string(root.join("ci/other.yml")).unwrap(),
        other
    );
    assert_ne!(
        std::fs::read_to_string(root.join(".gitlab/ci/build.yml")).unwrap(),
        "include:\n  - component: gitlab.com/g/p/c@1.0.0\n"
    );
}

/// G1 walk scope (guard, green at RED): `files` in `.pin-toolkit.toml`
/// decides; with `ci/*.yml` only `ci/other.yml` is pinned.
#[tokio::test]
async fn include_component_files_glob_decides() {
    let f = start_fakes().await;
    let root = local_include_repo("inc-glob");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nfiles = [\"ci/*.yml\"]\n",
    );
    let build = std::fs::read_to_string(root.join(".gitlab/ci/build.yml")).unwrap();
    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("ci/other.yml:2  gitlab-ci:component  pinned  "),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains(".gitlab/ci/build.yml"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .ends_with("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
        "{}",
        out.stdout
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab/ci/build.yml")).unwrap(),
        build
    );
}

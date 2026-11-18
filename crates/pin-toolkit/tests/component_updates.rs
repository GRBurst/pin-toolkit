//! M4b-2 (spec D75–D77): component/include `--update` and comment-aware
//! re-pin through `execute`, against the fakes of the pin-gitlab-ci harness.
//! `--check` verifies a pinned ref's version comment against its SHA (D14).
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::Path;

use common::{Fakes, fake_hex, gitlab_client, start_fakes};
use pin_core::plugin::{DynPlugin, KindSet};
use pin_core::run::{AgePolicy, Ctx, ResolverEnv, UpdatePolicy, now_unix};
use pin_gitlab_ci::{GitlabCi, KINDS};
use support::{fakes, repo, run_tuned, write};

const SHA0: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// S(p, r): the commit the fake GitLab answers for project `p`
/// (URL-encoded) and ref `r`.
fn s(p: &str, r: &str) -> String {
    fake_hex(&format!("{p}@{r}"), 40)
}

/// The resolvers of a run, pointed at `f`.
fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    fakes(f.registry.uri(), f.gitlab.uri())
}

/// P-exit (as exit_codes.rs): 2 if any `plugins.*.errors`; else 1 if
/// anything is unresolved, or with `check` if anything would be pinned or
/// updated; else 0.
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

fn json(out: &pin_toolkit::Output) -> serde_json::Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stderr))
}

/// `(line, kind, status, reason, new)` of every row of the report.
fn rows(v: &serde_json::Value) -> Vec<serde_json::Value> {
    v["results"]
        .as_array()
        .expect("results array")
        .iter()
        .map(|r| serde_json::json!([r["line"], r["kind"], r["status"], r["reason"], r["new"]]))
        .collect()
}

/// The row of `v` on (1-based) `line`.
fn row_at(v: &serde_json::Value, line: u64) -> &serde_json::Value {
    let all = v["results"].as_array().expect("results array");
    let mut it = all.iter().filter(|r| r["line"] == line);
    let r = it.next().unwrap_or_else(|| panic!("no row on line {line}"));
    assert!(it.next().is_none(), "two rows on line {line}");
    r
}

/// Guard (green at RED): `--check` re-resolves a pinned component's version
/// comment; a moved tag is `pinned` (exit 1, nothing written); a plain run
/// re-pins it; the next `--check` is clean. The include whose comment
/// matches its SHA stays `ok` throughout.
#[tokio::test]
async fn check_verifies_comment_against_sha() {
    let f = start_fakes().await;
    let root = repo("cu-check-verify");
    let inc = s("g%2Fp", "v1.2.3");
    let text = format!(
        "component: gitlab.com/g/p/c@{SHA0}  # 1.0.0\ninclude:\n  - project: g/p\n    ref: {inc}  # v1.2.3\n"
    );
    write(&root, ".gitlab-ci.yml", &text);
    let read = || std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap();
    let want = format!("gitlab.com/g/p/c@{}", s("g%2Fp", "1.0.0"));

    let out = run_tuned(&root, &["pin-toolkit", "--check", "--json"], &[], tune(&f)).await;
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    let v = json(&out);
    assert_eq!(row_at(&v, 1)["status"], "pinned", "{}", out.stdout);
    assert_eq!(row_at(&v, 1)["new"], want.as_str());
    assert_eq!(row_at(&v, 4)["status"], "ok", "{}", out.stdout);
    assert_eq!(read(), text);

    let out = run_tuned(&root, &["pin-toolkit"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(
        read(),
        text.replacen(&format!("gitlab.com/g/p/c@{SHA0}"), &want, 1)
    );

    let out = run_tuned(&root, &["pin-toolkit", "--check", "--json"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let v = json(&out);
    assert_eq!(row_at(&v, 1)["status"], "ok", "{}", out.stdout);
    assert_eq!(row_at(&v, 4)["status"], "ok", "{}", out.stdout);
}

/// The file of the update-mode tests: unpinned/pinned components and
/// includes, a lightweight newest tag (g/light), a branch.
fn update_text() -> String {
    format!(
        "component: gitlab.com/g/p/root@1.0.0\n\
         include:\n  \
         - component: gitlab.com/g/v/vee@v1.2.3\n  \
         - component: gitlab.com/g/p/same@{}  # 1.0.0\n  \
         - component: gitlab.com/g/p/moved@{SHA0}  # 1.1.0\n  \
         - component: gitlab.com/g/light/l@1.0.0  # keep this note\n  \
         - component: gitlab.com/g/p/br@main\n  \
         - project: g/v\n    \
           ref: v1.2.3\n  \
         - project: g/v\n    \
           ref: {}  # v1.2.3\n",
        s("g%2Fp", "1.0.0"),
        s("g%2Fv", "v1.2.3"),
    )
}

/// The plugin's findings for `text` under `update` (no file written), as
/// `(line, kind, status, reason, new)` rows.
async fn plugin_rows(f: &Fakes, text: &str, update: UpdatePolicy) -> Vec<serde_json::Value> {
    let ctx = Ctx::new(update, now_unix(), ResolverEnv::default())
        .with_gitlab("gitlab.com", Ok(gitlab_client(f)));
    GitlabCi
        .plan(
            &ctx,
            Path::new(".gitlab-ci.yml"),
            text,
            &KindSet::defaults(&KINDS).into(),
            4,
        )
        .await
        .unwrap()
        .into_iter()
        .map(|x| serde_json::json!([x.line + 1, x.kind, x.status.as_str(), x.reason, x.new]))
        .collect()
}

/// (args, env vars, the policy they mean, `--check`).
type Mode = (
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
    UpdatePolicy,
    bool,
);

/// P-toolkit-equiv (guard, green at RED): per update mode the JSON rows
/// equal the plugin's findings under the same `UpdatePolicy` on (line,
/// kind, status, reason, new); the exit code is P-exit.
#[tokio::test]
async fn update_modes_rows_and_exit() {
    let f = start_fakes().await;
    let on = UpdatePolicy {
        enabled: true,
        ..Default::default()
    };
    let aged = UpdatePolicy {
        min_age_days: 14,
        ..on.clone()
    };
    let modes: [Mode; 5] = [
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
            &[],
            aged.clone(),
            false,
        ),
        (
            &["--update", "--min-age-days", "14"],
            &[("PIN_TOOLKIT_RELEASE_AGE_UNKNOWN", "block")],
            UpdatePolicy {
                unknown_age: AgePolicy::Block,
                ..aged.clone()
            },
            false,
        ),
        (&["--check", "--update"], &[], on.clone(), true),
    ];
    let text = update_text();
    for (i, (mode, vars, policy, check)) in modes.iter().enumerate() {
        let root = repo(&format!("cu-modes-{i}"));
        write(&root, ".gitlab-ci.yml", &text);
        let mut argv = vec!["pin-toolkit", "--json"];
        argv.extend_from_slice(mode);
        let out = run_tuned(&root, &argv, vars, tune(&f)).await;
        let v = json(&out);
        let want = plugin_rows(&f, &text, policy.clone()).await;
        assert_eq!(rows(&v), want, "{mode:?} {vars:?}");
        assert_eq!(out.code, p_exit(&v, *check), "{mode:?}: {}", out.stderr);
    }
}

/// `--update` then `--check --update`: exit 0, every row `ok`.
#[tokio::test]
async fn update_then_check_is_clean() {
    let f = start_fakes().await;
    let root = repo("cu-update-check");
    write(&root, ".gitlab-ci.yml", &update_text());
    let out = run_tuned(&root, &["pin-toolkit", "--update"], &[], tune(&f)).await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let out = run_tuned(
        &root,
        &["pin-toolkit", "--check", "--update", "--json"],
        &[],
        tune(&f),
    )
    .await;
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    let v = json(&out);
    let results = v["results"].as_array().unwrap();
    assert_eq!(results.len(), 8, "{}", out.stdout);
    for r in results {
        assert_eq!(r["status"], "ok", "{r}");
    }
}

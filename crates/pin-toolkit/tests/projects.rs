//! Projects (P §5, M-P): every git repository the walk finds is its own
//! project with its own `.pin-toolkit.toml` and globs relative to its own
//! root. Loose folders come from `support::group` and `run_group` (the
//! `git_ceiling` test seam, D162).

#[cfg(any(feature = "gitlab-ci", feature = "helm"))]
#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use support::{group, no_summary, repo, run_group, run_in, write};

/// PT-P12 seam: with the ceiling, a folder inside this repository is loose
/// and its own `.pin-toolkit.toml` is the repo file (without the seam the
/// root would be this repository's worktree).
#[tokio::test]
async fn ceiling_makes_a_loose_folder() {
    let g = group("proj-loose-show");
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\ngitignore = false\n",
    );
    let out = run_group(&g, &["pin-toolkit", "config", "show"], &[], |_| {}).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert!(
        out.stdout
            .contains("# config.repo-file = \".pin-toolkit.toml\""),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("walk.gitignore = false"),
        "{}",
        out.stdout
    );
}

/// D162, review L3: the real process carries no seam.
#[test]
fn from_os_has_no_seams() {
    let p = pin_toolkit::Process::from_os().unwrap();
    assert!(p.git_ceiling.is_none());
    assert!(p.owner_check.is_none());
}

/// D162, review L3: `GIT_CEILING_DIRECTORIES` does not reach the seam.
#[tokio::test]
async fn ceiling_env_var_is_ignored() {
    let r = repo("proj-ceiling-env");
    write(
        &r,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\ngitignore = false\n",
    );
    std::fs::create_dir_all(r.join("sub")).unwrap();
    let cwd = r.join("sub");
    let argv = ["pin-toolkit", "config", "show"];
    let plain = run_in(&cwd, &argv, &[]).await;
    let ceiled = run_in(
        &cwd,
        &argv,
        &[("GIT_CEILING_DIRECTORIES", r.to_str().unwrap())],
    )
    .await;
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert!(
        plain.stdout.contains("walk.gitignore = false"),
        "{}",
        plain.stdout
    );
    assert_eq!(ceiled.stdout, plain.stdout);
}

/// Review L9 (D181): a CLI plugin-selection error is the run's: fatal
/// once, before any project, never one error per project (each project
/// has a config file it could be attributed to).
#[tokio::test]
async fn cli_enable_error_is_fatal_once() {
    let g = group("proj-cli-enable");
    write(&g, ".pin-toolkit.toml", "version = 1\n");
    for d in ["a", "b"] {
        std::fs::create_dir_all(g.join(d).join(".git")).unwrap();
        write(&g, &format!("{d}/.gitlab-ci.yml"), "image: alpine:3.20\n");
        write(&g, &format!("{d}/.pin-toolkit.toml"), "version = 1\n");
    }
    let argv = ["pin-toolkit", "--only", "github-actions", "--json"];
    let out = run_group(&g, &argv, &[], |_| {}).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (
            2,
            "",
            "pin-toolkit: plugin github-actions not in this build\n"
        )
    );
}

/// P §5.6, D167: the toolkit's JSON always carries `projects`, empty
/// when no project has a routed file or a config error.
#[tokio::test]
async fn json_projects_always_present() {
    let r = repo("proj-empty");
    let out = run_in(&r, &["pin-toolkit", "--json", "--dry-run"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(v["projects"], serde_json::json!([]), "{v}");
}

/// An empty `.git/` in each of `dirs` below `g`.
fn git(g: &std::path::Path, dirs: &[&str]) {
    for d in dirs {
        std::fs::create_dir_all(g.join(d).join(".git")).unwrap();
    }
}

/// The plan notice of a not built plugin that a config file asks to run.
const NOT_BUILT: &str = "pin-toolkit: warning: skipped (plugin github-actions not in this build)\n";

/// D169, P §5.10 (M-P.T15): the same plan notice from several projects
/// prints once per run.
#[tokio::test]
async fn plan_notices_once_per_run() {
    let g = group("proj-notices");
    git(&g, &["a", "b"]);
    for p in ["a", "b"] {
        let file = format!("{p}/.pin-toolkit.toml");
        write(
            &g,
            &file,
            "version = 1\n[plugins.github-actions]\nrun = true\n",
        );
    }
    let out = run_group(&g, &["pin-toolkit", "--dry-run"], &[], |_| {}).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(no_summary(&out.stderr), NOT_BUILT);
}

/// The env value weakening `moved-tags.image-exact`, and its warning.
const IMAGE_WEAK: [(&str, &str); 1] = [("PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT", "warn")];
const IMAGE_WEAK_LINE: &str = "pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT weakens \
                               moved-tags.image-exact below the defaults and config files\n";

/// D169 (M-P.T15): a guard weakened by an env value is named once per
/// run, however many projects' files it is weaker than. The start project
/// (loose G) already holds the weak value, so only a and b's stronger
/// files make it visible.
#[tokio::test]
async fn guard_weakening_once() {
    let g = group("proj-weak-once");
    git(&g, &["a", "b"]);
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\n[moved-tags]\nimage-exact = \"warn\"\n",
    );
    for p in ["a", "b"] {
        let file = format!("{p}/.pin-toolkit.toml");
        write(
            &g,
            &file,
            "version = 1\n[moved-tags]\nimage-exact = \"block\"\n",
        );
    }
    let out = run_group(&g, &["pin-toolkit", "--dry-run"], &IMAGE_WEAK, |_| {}).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(no_summary(&out.stderr), IMAGE_WEAK_LINE);
}

/// T19 (P §11.4, D209, P §10.2): `trust-gitlab-registry` on a gitlab.com
/// origin has no effect; that is a note, pushed at every level and shown
/// only at `-v`.
#[tokio::test]
async fn gitlab_com_note_only_verbose() {
    let root = repo("proj-gitlab-com-note");
    support::origin(&root, "https://gitlab.com/Group/App.git");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[[pin.rules]]\nwhose = \"own\"\nupdate = true\n",
    );
    let vars = [("PIN_TOOLKIT_TRUST_GITLAB_REGISTRY", "true")];
    let note = "pin-toolkit: note: project .: trust-gitlab-registry has no effect on gitlab.com\n";
    let out = run_in(&root, &["pin-toolkit", "--dry-run"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "default");
    let out = run_in(&root, &["pin-toolkit", "--dry-run", "-v"], &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.contains(note), "-v: {}", out.stderr);
}

/// Helpers of the runs against the fakes of `common`.
#[cfg(any(feature = "gitlab-ci", feature = "helm"))]
mod runs {
    use crate::common::Fakes;
    use crate::support;

    /// The `file:line` of every JSON result row.
    pub fn rows(json: &str) -> Vec<String> {
        let v: serde_json::Value =
            serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"));
        v["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| format!("{}:{}", r["file"].as_str().unwrap(), r["line"]))
            .collect()
    }

    pub fn json(out: &pin_toolkit::Output) -> serde_json::Value {
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stderr))
    }

    /// `(line, kind, status, reason, new)` of the rows of `file`.
    pub fn rows_of(v: &serde_json::Value, file: &str) -> Vec<serde_json::Value> {
        let all = v["results"].as_array().expect("results array").iter();
        all.filter(|r| r["file"] == file)
            .map(|r| serde_json::json!([r["line"], r["kind"], r["status"], r["reason"], r["new"]]))
            .collect()
    }

    /// The resolvers of a run, pointed at `f`.
    pub fn tune(f: &Fakes) -> impl FnOnce(&mut pin_core::run::ResolverEnv) + use<> {
        support::fakes(f.registry.uri(), f.gitlab.uri())
    }
}
#[cfg(any(feature = "gitlab-ci", feature = "helm"))]
use runs::*;

#[cfg(feature = "gitlab-ci")]
mod gitlab {
    use std::path::Path;

    use pin_core::plugin::{DynPlugin, KindSet};
    use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy, now_unix};
    use pin_gitlab_ci::{GitlabCi, KINDS};

    use super::*;

    use crate::common::{Fakes, gitlab_client, start_fakes};
    use crate::support::run_group_seamed;
    use pin_toolkit::config::Owner;

    const ALPINE: &str = "image: alpine:3.20\n";
    const IGNORE_ALPINE: &str = "version = 1\n[plugins.gitlab-ci]\nignore = [\"alpine*\"]\n";
    const DRY_JSON: [&str; 3] = ["pin-toolkit", "--json", "--dry-run"];

    /// The plugin's findings for `text` under `update` (as
    /// tests/component_updates.rs `plugin_rows`), as `rows_of` rows.
    async fn plugin_rows(f: &Fakes, text: &str, update: UpdatePolicy) -> Vec<serde_json::Value> {
        let ctx = Ctx::new(update, now_unix(), ResolverEnv::default())
            .with_gitlab("gitlab.com", Ok(gitlab_client(f)));
        let sel = KindSet::defaults(&KINDS).into();
        let found = GitlabCi.plan(&ctx, Path::new(".gitlab-ci.yml"), text, &sel, 4);
        found
            .await
            .unwrap()
            .into_iter()
            .map(|x| serde_json::json!([x.line + 1, x.kind, x.status.as_str(), x.reason, x.new]))
            .collect()
    }

    /// §G.2 tree P1: loose G with repos a and b.
    fn p1(name: &str) -> std::path::PathBuf {
        let g = group(name);
        for d in ["a/.git", "b/.git"] {
            std::fs::create_dir_all(g.join(d)).unwrap();
        }
        write(&g, "a/.gitlab/ci/x.yml", "image: alpine:3.20\n");
        write(&g, "b/.gitlab-ci.yml", "image: alpine:3.20\n");
        g
    }

    /// PT-P1 (P §5.1): a run in a group folder matches each repo's globs
    /// against paths relative to that repo.
    #[tokio::test]
    async fn group_folder_matches_globs_per_repo() {
        let f = start_fakes().await;
        let g = p1("proj-p1");
        let argv = ["pin-toolkit", "--json", "--dry-run"];
        let out = run_group(&g, &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(
            rows(&out.stdout),
            ["a/.gitlab/ci/x.yml:1", "b/.gitlab-ci.yml:1"]
        );
    }

    /// PT-P2 (P §5.8): a repo's `.pin-toolkit.toml` applies to its own
    /// files only (§G.2 tree P2).
    #[tokio::test]
    async fn repo_config_applies_only_to_its_repo() {
        let f = start_fakes().await;
        let g = p1("proj-p2");
        write(&g, "a/.pin-toolkit.toml", IGNORE_ALPINE);
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["b/.gitlab-ci.yml:1"]);
    }

    /// PT-P3 (P §5.1, §5.2): a nested repo is its own project with its own
    /// config (§G.2 tree P3: `run = false` in `vendor/c`).
    #[tokio::test]
    async fn nested_repo_is_own_project() {
        let f = start_fakes().await;
        let g = group("proj-p3");
        git(&g, &["a", "a/vendor/c"]);
        write(&g, "a/.gitlab-ci.yml", ALPINE);
        write(&g, "a/vendor/c/.gitlab-ci.yml", ALPINE);
        write(
            &g,
            "a/vendor/c/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nrun = false\n",
        );
        let out = run_group(&g.join("a"), &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), [".gitlab-ci.yml:1"]);
    }

    /// PT-P6 (P §5.4): an explicit file is pinned with its own project's
    /// config (§G.2 tree P6: b ignores alpine).
    #[tokio::test]
    async fn explicit_file_uses_its_project_config() {
        let f = start_fakes().await;
        let g = group("proj-p6");
        git(&g, &["a", "b"]);
        write(&g, "a/.gitlab-ci.yml", ALPINE);
        write(&g, "b/.gitlab-ci.yml", ALPINE);
        write(&g, "b/.pin-toolkit.toml", IGNORE_ALPINE);
        let argv = ["pin-toolkit", "--json", "--dry-run", "../b/.gitlab-ci.yml"];
        let out = run_group(&g.join("a"), &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let v = json(&out);
        assert_eq!(v["results"], serde_json::json!([]), "{}", out.stdout);
        let zero =
            serde_json::json!({"pinned": 0, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0});
        assert_eq!(v["summary"], zero);
    }

    /// PT-P7 (P §5.4): `--repo-root` from `a/sub` walks a and discovers the
    /// nested `vendor/c` with c's own config (its `files` glob).
    #[tokio::test]
    async fn repo_root_discovers_nested() {
        let f = start_fakes().await;
        let g = group("proj-p7");
        git(&g, &["a", "a/vendor/c"]);
        std::fs::create_dir_all(g.join("a/sub")).unwrap();
        write(
            &g,
            "a/vendor/c/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nfiles = [\"ci.yml\"]\n",
        );
        write(&g, "a/vendor/c/ci.yml", ALPINE);
        let argv = ["pin-toolkit", "--json", "--dry-run", "--repo-root"];
        let out = run_group(&g.join("a/sub"), &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["../vendor/c/ci.yml:1"]);
    }

    /// P §14 R5, D164 (review M2): one shared memo, each project's rows
    /// under its own update policy, in either order. The component is the
    /// first line of tests/component_updates.rs `update_text()`.
    #[tokio::test]
    async fn memo_shared_policy_per_project() {
        let f = start_fakes().await;
        let text = "component: gitlab.com/g/p/root@1.0.0\n";
        let on = UpdatePolicy {
            enabled: true,
            ..UpdatePolicy::for_tests()
        };
        let major = UpdatePolicy {
            allow_major: true,
            ..on.clone()
        };
        let (want_major, want_minor) = (
            plugin_rows(&f, text, major).await,
            plugin_rows(&f, text, on).await,
        );
        assert_ne!(want_major, want_minor, "the component must discriminate");
        let major_cfg = "version = 1\n[pin]\nupdate = true\nupdate-major = true\n";
        let minor_cfg = "version = 1\n[pin]\nupdate = true\n";
        let orders = [
            (major_cfg, minor_cfg, &want_major, &want_minor),
            (minor_cfg, major_cfg, &want_minor, &want_major),
        ];
        for (i, (a_cfg, b_cfg, a_want, b_want)) in orders.into_iter().enumerate() {
            let g = group(&format!("proj-memo-{i}"));
            git(&g, &["a", "b"]);
            write(&g, "a/.gitlab-ci.yml", text);
            write(&g, "b/.gitlab-ci.yml", text);
            write(&g, "a/.pin-toolkit.toml", a_cfg);
            write(&g, "b/.pin-toolkit.toml", b_cfg);
            let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
            let v = json(&out);
            assert_eq!(&rows_of(&v, "a/.gitlab-ci.yml"), a_want, "order {i}");
            assert_eq!(&rows_of(&v, "b/.gitlab-ci.yml"), b_want, "order {i}");
        }
    }

    /// P §5.9, D164 (review M6, L5): the run builds GitLab clients for the
    /// union of the projects' `gitlab-hosts`; each project resolves only its
    /// own. b's row matches a run of b alone (policy.rs, host not enabled),
    /// and the fake never sees b's component project.
    #[tokio::test]
    async fn gitlab_hosts_follow_each_project() {
        let f = start_fakes().await;
        let g = group("proj-hosts");
        git(&g, &["a", "b"]);
        let hosts = "version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n";
        write(&g, "a/.pin-toolkit.toml", hosts);
        let a = "include:\n  - component: gitlab.example.com/grp/comp/x@1.0.0\n";
        let b = "include:\n  - component: gitlab.example.com/grp/other/y@1.0.0\n";
        write(&g, "a/.gitlab-ci.yml", a);
        write(&g, "b/.gitlab-ci.yml", b);
        let tune_hosts = |f: &Fakes| {
            let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
            move |env: &mut ResolverEnv| {
                support::fakes(registry, gitlab.clone())(env);
                let example = "gitlab.example.com".to_string();
                env.base_urls.gitlab.insert(example, gitlab);
            }
        };
        let out = run_group(&g, &DRY_JSON, &[], tune_hosts(&f)).await;
        let v = json(&out);
        let a_rows = rows_of(&v, "a/.gitlab-ci.yml");
        assert_eq!(a_rows.len(), 1, "{v}");
        assert_eq!(a_rows[0][2], "pinned", "{v}");
        let alone = run_group(&g.join("b"), &DRY_JSON, &[], tune_hosts(&f)).await;
        let want_b = rows_of(&json(&alone), ".gitlab-ci.yml");
        assert_eq!(want_b.len(), 1);
        assert_eq!(rows_of(&v, "b/.gitlab-ci.yml"), want_b);
        let paths: Vec<String> = (f.gitlab.received_requests().await.unwrap().iter())
            .map(|r| r.url.path().to_string())
            .collect();
        assert!(paths.iter().any(|p| p.contains("grp%2Fcomp")), "{paths:?}");
        assert!(
            !paths.iter().any(|p| p.contains("grp%2Fother")),
            "{paths:?}"
        );
    }

    /// The empty human report: a project's config error still prints it
    /// (P §5.8).
    const EMPTY: &str = "pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n";
    const JSON_IN_REPO: &str = "version = 1\njson = true\n";
    const JSON_ERROR: &str =
        "`json` is a global-only key; it is not allowed in a repository config";

    /// §G.2 tree P9: P1 with b's config setting a global-only key.
    fn p9(name: &str) -> std::path::PathBuf {
        let g = p1(name);
        write(&g, "b/.pin-toolkit.toml", JSON_IN_REPO);
        g
    }

    /// PT-P9 (P §5.8, PD5): a project's config error skips that project,
    /// the others run, exit 2 at the end; a global config error stays fatal.
    #[tokio::test]
    async fn project_config_error_skips_project() {
        let f = start_fakes().await;
        let g = p9("proj-p9");
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["a/.gitlab/ci/x.yml:1"]);
        let want = format!("pin-toolkit: b/.pin-toolkit.toml: {JSON_ERROR}\n");
        assert_eq!(out.stderr, want);
        let xdg = group("proj-p9-xdg");
        write(&xdg, "pin-toolkit/config.toml", "version = 2\n");
        let vars = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
        let out = run_group(&g, &DRY_JSON, &vars, tune(&f)).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    }

    /// PT-C16 (P §11.2, M-C.T22): a repository cannot trust a registry;
    /// `trusted-registries` in a's config is a's config error, b still runs.
    #[tokio::test]
    async fn repo_cannot_trust() {
        let f = start_fakes().await;
        let g = p1("proj-c16");
        let trust = "version = 1\ntrusted-registries = [\"registry.example.com\"]\n";
        write(&g, "a/.pin-toolkit.toml", trust);
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["b/.gitlab-ci.yml:1"]);
        let want = "pin-toolkit: a/.pin-toolkit.toml: `trusted-registries` is not allowed in a \
                    repository config (a repository cannot mark destinations as trusted; \
                    see README \"Trust\")\n";
        assert_eq!(out.stderr, want);
    }

    /// P §5.8 (review L4, M3): the JSON error of a project's config file
    /// has no `line`; a lone repo whose config fails keeps the `plugins`
    /// keys of the run plan (D46).
    #[tokio::test]
    async fn project_config_error_json() {
        let f = start_fakes().await;
        let g = p9("proj-p9-json");
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        let want = serde_json::json!([{ "file": "b/.pin-toolkit.toml", "message": JSON_ERROR }]);
        assert_eq!(json(&out)["plugins"]["gitlab-ci"]["errors"], want);
        assert_eq!(rows(&out.stdout), ["a/.gitlab/ci/x.yml:1"]);
        let r = repo("proj-lone-error");
        write(&r, ".gitlab-ci.yml", ALPINE);
        write(&r, ".pin-toolkit.toml", JSON_IN_REPO);
        let keys = |out: &pin_toolkit::Output| -> Vec<String> {
            json(out)["plugins"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect()
        };
        let broken = run_group(&r, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(broken.code, 2, "{}", broken.stderr);
        std::fs::remove_file(r.join(".pin-toolkit.toml")).unwrap();
        let fine = run_group(&r, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(keys(&broken), keys(&fine));
    }

    /// Repo a with a CI file and a nested repo `vendor/c` holding no CI
    /// file, only a broken config.
    fn nested_error(name: &str) -> std::path::PathBuf {
        let a = repo(name);
        write(&a, ".gitlab-ci.yml", ALPINE);
        git(&a, &["vendor/c"]);
        write(&a, "vendor/c/README.md", "# c\n");
        write(&a, "vendor/c/.pin-toolkit.toml", "version = 2\n");
        a
    }

    /// D179 (orchestrator M5): a nested repo's config error counts without
    /// CI files; `.ignore` and `.gitignore` hide the folder, `--skip` does
    /// not (it selects plugins).
    #[tokio::test]
    async fn nested_config_error_without_ci_files_exits_2() {
        let f = start_fakes().await;
        let out = run_group(&nested_error("proj-nested-err"), &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        assert_eq!(
            out.stderr,
            "pin-toolkit: vendor/c/.pin-toolkit.toml: unsupported version (expected 1)\n"
        );
        assert_eq!(rows(&out.stdout), [".gitlab-ci.yml:1"]);
        for hatch in [".ignore", ".gitignore"] {
            let a = nested_error(&format!("proj-nested-{}", &hatch[1..]));
            write(&a, hatch, "vendor/c/\n");
            let out = run_group(&a, &DRY_JSON, &[], tune(&f)).await;
            assert_eq!(out.code, 0, "{hatch}: {}", out.stderr);
            assert!(!out.stderr.contains("vendor/c"), "{hatch}: {}", out.stderr);
        }
        let argv = ["pin-toolkit", "--dry-run", "--skip", "gitlab-ci"];
        let out = run_group(&nested_error("proj-nested-skip"), &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
    }

    /// PT-P12 error half (P §5.8, review L7): a loose folder's config
    /// error is its project's: exit 2, the empty report, no rows.
    #[tokio::test]
    async fn loose_project_config_error() {
        let f = start_fakes().await;
        let g = group("proj-loose-error");
        write(&g, "x.gitlab-ci.yml", ALPINE);
        let trusted = "version = 1\n[pin]\ntrusted-registries = [\"r\"]\n";
        write(&g, ".pin-toolkit.toml", trusted);
        let out = run_group(&g, &["pin-toolkit", "--dry-run"], &[], tune(&f)).await;
        assert_eq!(
            (out.code, out.stdout.as_str()),
            (2, EMPTY),
            "{}",
            out.stderr
        );
        assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
        assert!(
            out.stderr.starts_with("pin-toolkit: .pin-toolkit.toml: "),
            "{}",
            out.stderr
        );
        assert!(out.stderr.contains("trusted-registries"), "{}", out.stderr);
    }

    /// Decision 18: a project's config error never echoes the value.
    #[tokio::test]
    async fn project_config_error_never_echoes_value() {
        let f = start_fakes().await;
        let g = p1("proj-secret");
        let secret = "version = 1\n[pin]\nmin-age-days = \"glpat-SECRETSECRETSECRET\"\n";
        write(&g, "b/.pin-toolkit.toml", secret);
        for argv in [&["pin-toolkit", "--dry-run"][..], &DRY_JSON] {
            let out = run_group(&g, argv, &[], tune(&f)).await;
            assert_eq!(out.code, 2, "{}", out.stderr);
            for text in [&out.stdout, &out.stderr] {
                assert!(!text.contains("SECRETSECRET"), "{text}");
            }
        }
    }

    /// D180: every project is prepared before any request: b's explicit
    /// unclaimed file is fatal before a's image is looked up.
    #[tokio::test]
    async fn no_request_before_all_projects_prepared() {
        let f = start_fakes().await;
        let g = p1("proj-prepared");
        write(&g, "b/docs/readme.yml", ALPINE);
        let argv = [
            "pin-toolkit",
            "--dry-run",
            "a/.gitlab/ci/x.yml",
            "b/docs/readme.yml",
        ];
        let out = run_group(&g, &argv, &[], tune(&f)).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
        assert!(f.registry.received_requests().await.unwrap().is_empty());
    }

    /// The D178/D182 refusal, a config error since MG.T0b (D520, P §6.4),
    /// for a loose folder: the project's error line in a run, the fatal
    /// line of `config show`.
    const FOREIGN: &str = ".pin-toolkit.toml: not owned by you or root (a config file outside a git repository must be; use --config to read it anyway)";

    /// The same refusal at a folder whose `.git` another user owns.
    const FOREIGN_GIT: &str = ".pin-toolkit.toml: not owned by you or root (its folder's .git is not yours or root's; use --config to read it anyway)";

    /// Loose G holding a config ignoring `alpine*` and a CI file with it.
    fn foreign_tree(name: &str) -> std::path::PathBuf {
        let g = group(name);
        write(&g, ".pin-toolkit.toml", IGNORE_ALPINE);
        write(&g, "x.gitlab-ci.yml", ALPINE);
        g
    }

    /// D178, D520 (P §6.4 owner part, MG.T0b): a loose root's config file
    /// the current user does not own is the project's config error (exit
    /// 2, nothing resolved), in a run and in `config show`; the real check
    /// reads the test's own file.
    #[tokio::test]
    async fn foreign_loose_root_config_is_a_config_error() {
        let f = start_fakes().await;
        let g = foreign_tree("proj-foreign");
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), |_| Owner::Other).await;
        let want = format!("pin-toolkit: {FOREIGN}\n");
        assert_eq!((out.code, no_summary(&out.stderr)), (2, want.clone()));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
        assert!(f.registry.received_requests().await.unwrap().is_empty());
        let show = ["pin-toolkit", "config", "show"];
        let out = run_group_seamed(&g, &show, &[], |_| {}, |_| Owner::Other).await;
        assert_eq!((out.code, out.stderr, out.stdout), (2, want, String::new()));
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// The `.git` entry owned by the current user, every other path by
    /// another user.
    fn own_git(path: &Path) -> Owner {
        if path.ends_with(".git") {
            Owner::CurrentUser
        } else {
            Owner::Other
        }
    }

    /// The `.git` entry owned by root, every other path by another user.
    fn root_git(path: &Path) -> Owner {
        if path.ends_with(".git") {
            Owner::Root
        } else {
            Owner::Other
        }
    }

    /// D178, D182: the config file of a git root whose `.git` entry the
    /// current user or root owns is never owner-checked.
    #[tokio::test]
    async fn foreign_check_spares_git_roots() {
        let f = start_fakes().await;
        let a = foreign_tree("proj-foreign-git");
        std::fs::create_dir_all(a.join(".git")).unwrap();
        for owner in [own_git, root_git] {
            let out = run_group_seamed(&a, &DRY_JSON, &[], tune(&f), owner).await;
            assert_eq!((out.code, out.stderr.as_str()), (0, ""));
            assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
        }
    }

    /// D182 (T11 review M1, like git's `safe.directory`): a `.git` entry
    /// another user created (`mkdir /tmp/.git`) does not spare its
    /// folder's config file: the owner check applies as at a loose root,
    /// and its config error names the `.git`, not a missing repository.
    #[tokio::test]
    async fn foreign_git_entry_does_not_spare_its_folder() {
        let f = start_fakes().await;
        let g = foreign_tree("proj-foreign-dotgit");
        std::fs::create_dir_all(g.join(".git")).unwrap();
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), |_| Owner::Other).await;
        let want = format!("pin-toolkit: {FOREIGN_GIT}\n");
        assert_eq!((out.code, no_summary(&out.stderr)), (2, want));
        assert!(!out.stderr.contains("outside a git repository"));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D178a, D520 (MG.T0b follow-up): at a folder whose `.git` another
    /// user owns, a symbolic link is refused with the `.git` reason.
    #[cfg(unix)]
    #[tokio::test]
    async fn foreign_git_symlink_refused() {
        let f = start_fakes().await;
        let g = group("proj-foreign-dotgit-link");
        write(&g, "real.toml", IGNORE_ALPINE);
        write(&g, "x.gitlab-ci.yml", ALPINE);
        std::fs::create_dir_all(g.join(".git")).unwrap();
        std::os::unix::fs::symlink("real.toml", g.join(".pin-toolkit.toml")).unwrap();
        let other_git = |path: &Path| {
            if path.ends_with(".git") {
                Owner::Other
            } else {
                Owner::Root
            }
        };
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), other_git).await;
        let want = "pin-toolkit: .pin-toolkit.toml: is a symbolic link (its folder's .git is not yours or root's)\n";
        assert_eq!((out.code, no_summary(&out.stderr).as_str()), (2, want));
        assert!(!out.stderr.contains("outside a git repository"));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D182: a root-owned config file is read (no non-root user can plant
    /// one; container and CI checkouts often are root's).
    #[tokio::test]
    async fn root_owned_config_is_read() {
        let f = start_fakes().await;
        let g = foreign_tree("proj-root-owned");
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), |_| Owner::Root).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// The owner check of the config file, during which another user swaps
    /// `swapped.toml` in at its path (the race of T11 review L1).
    fn swap_while_checked(path: &Path) -> Owner {
        if path.ends_with(".pin-toolkit.toml") {
            let _ = std::fs::rename(path.with_file_name("swapped.toml"), path);
        }
        Owner::CurrentUser
    }

    /// D182 (T11 review L1): the config file read is the file whose owner
    /// was checked (one open handle), not whatever its path names later.
    #[tokio::test]
    async fn config_read_is_the_file_checked() {
        let f = start_fakes().await;
        let g = foreign_tree("proj-owner-race");
        write(&g, "swapped.toml", "version = 1\n");
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), swap_while_checked).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D178, D520: the folder of an explicit file outside every repository
    /// is a loose root: its foreign config file is its config error.
    #[tokio::test]
    async fn foreign_explicit_folder_config_is_a_config_error() {
        let f = start_fakes().await;
        let g = group("proj-foreign-explicit");
        git(&g, &["a"]);
        write(&g, "loose/.pin-toolkit.toml", IGNORE_ALPINE);
        write(&g, "loose/x.gitlab-ci.yml", ALPINE);
        let argv = [
            "pin-toolkit",
            "--json",
            "--dry-run",
            "../loose/x.gitlab-ci.yml",
        ];
        let out = run_group_seamed(&g.join("a"), &argv, &[], tune(&f), |_| Owner::Other).await;
        let want = format!("pin-toolkit: ../loose/{FOREIGN}\n");
        assert_eq!((out.code, no_summary(&out.stderr)), (2, want));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D178: a `--config` file is the user's choice: never owner-checked.
    #[tokio::test]
    async fn named_config_is_never_owner_checked() {
        let f = start_fakes().await;
        let g = group("proj-foreign-named");
        write(&g, "cfg.toml", IGNORE_ALPINE);
        write(&g, "x.gitlab-ci.yml", ALPINE);
        let argv = ["pin-toolkit", "--json", "--dry-run", "--config", "cfg.toml"];
        let out = run_group_seamed(&g, &argv, &[], tune(&f), |_| Owner::Other).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D178a, D520 (MG.T0a, T0b, F1): a loose root's config file that is a
    /// symbolic link is the project's config error, though its target
    /// passes the owner check (as root-owned store content does); named
    /// with `--config`, the target is read (a named file is never checked).
    #[cfg(unix)]
    #[tokio::test]
    async fn loose_root_symlink_refused() {
        let f = start_fakes().await;
        let g = group("proj-loose-link");
        write(&g, "real.toml", IGNORE_ALPINE);
        write(&g, "x.gitlab-ci.yml", ALPINE);
        std::os::unix::fs::symlink("real.toml", g.join(".pin-toolkit.toml")).unwrap();
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), |_| Owner::Root).await;
        let want = "pin-toolkit: .pin-toolkit.toml: is a symbolic link (a config file outside a git repository must not be)\n";
        assert_eq!((out.code, no_summary(&out.stderr).as_str()), (2, want));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
        assert!(f.registry.received_requests().await.unwrap().is_empty());
        let argv = [DRY_JSON.as_slice(), &["--config", "real.toml"]].concat();
        let out = run_group_seamed(&g, &argv, &[], tune(&f), |_| Owner::Root).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// D178a, D521 (MG.T0b): a root's `.pin-toolkit.toml` that is not a
    /// regular file (a FIFO without writer) is the project's config error,
    /// at a git root too, and does not block the run.
    #[cfg(unix)]
    #[tokio::test]
    async fn root_fifo_config_is_a_config_error() {
        let f = start_fakes().await;
        let g = group("proj-root-fifo");
        std::fs::create_dir_all(g.join(".git")).unwrap();
        write(&g, "x.gitlab-ci.yml", ALPINE);
        let fifo = g.join(".pin-toolkit.toml");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo {fifo:?}");
        let out = run_group_seamed(&g, &DRY_JSON, &[], tune(&f), |_| Owner::CurrentUser).await;
        let want = "pin-toolkit: .pin-toolkit.toml: not a regular file\n";
        assert_eq!((out.code, no_summary(&out.stderr).as_str()), (2, want));
        assert!(rows(&out.stdout).is_empty(), "{}", out.stdout);
    }

    /// The `root` of each JSON `projects` entry.
    fn roots(v: &serde_json::Value) -> Vec<String> {
        let all = v["projects"]
            .as_array()
            .unwrap_or_else(|| panic!("projects: {v}"));
        all.iter()
            .map(|p| p["root"].as_str().unwrap().to_string())
            .collect()
    }

    /// A JSON summary with `pinned` = `n`, every other count 0.
    fn pinned(n: u64) -> serde_json::Value {
        serde_json::json!({"pinned": n, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0})
    }

    /// PT-P10 (P §5.6, PD7, D166): a nested repo without claimed files is
    /// not reported: one project, no project lines, JSON `projects` = [`.`].
    #[tokio::test]
    async fn single_project_has_no_project_lines() {
        let f = start_fakes().await;
        let a = repo("proj-p10");
        write(&a, ".gitlab-ci.yml", ALPINE);
        git(&a, &["vendor/c"]);
        write(&a, "vendor/c/README.md", "# c\n");
        let out = run_group(&a, &["pin-toolkit", "--dry-run"], &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let lines = out.stdout.lines();
        assert!(
            !lines.clone().any(|l| l.starts_with("project ")),
            "{}",
            out.stdout
        );
        let v = json(&run_group(&a, &DRY_JSON, &[], tune(&f)).await);
        assert_eq!(roots(&v), ["."]);
    }

    /// P §5.6, PD7: with two reported projects the human report ends with
    /// one line per project, in display order, after the total line.
    #[tokio::test]
    async fn project_lines_for_two_projects() {
        let f = start_fakes().await;
        let argv = ["pin-toolkit", "--dry-run"];
        let out = run_group(&p1("proj-lines"), &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let tail = "pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
                    project a: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n\
                    project b: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n";
        assert!(out.stdout.ends_with(tail), "{}", out.stdout);
    }

    /// §G.2 tree P3 (cwd `a`): a nested `vendor/c` with `run = false`.
    fn p3(name: &str) -> std::path::PathBuf {
        let g = group(name);
        git(&g, &["a", "a/vendor/c"]);
        write(&g, "a/.gitlab-ci.yml", ALPINE);
        write(&g, "a/vendor/c/.gitlab-ci.yml", ALPINE);
        let off = "version = 1\n[plugins.gitlab-ci]\nrun = false\n";
        write(&g, "a/vendor/c/.pin-toolkit.toml", off);
        g.join("a")
    }

    /// P §5.6, D167: one entry per reported project, its repo file and its
    /// own summary. Property P3: over the PT-P1, PT-P2 and PT-P3 trees the
    /// projects' summaries add up to the top-level summary.
    #[tokio::test]
    async fn json_projects_entries() {
        let f = start_fakes().await;
        let p2 = p1("proj-entries-p2");
        write(&p2, "a/.pin-toolkit.toml", IGNORE_ALPINE);
        let v = json(&run_group(&p2, &DRY_JSON, &[], tune(&f)).await);
        let want = serde_json::json!([
            {"root": "a", "group_files": [], "repo_file": "a/.pin-toolkit.toml", "summary": pinned(0)},
            {"root": "b", "group_files": [], "repo_file": null, "summary": pinned(1)},
        ]);
        assert_eq!(v["projects"], want, "{v}");
        for cwd in [p1("proj-entries-p1"), p2, p3("proj-entries-p3")] {
            let v = json(&run_group(&cwd, &DRY_JSON, &[], tune(&f)).await);
            let mut sum = std::collections::BTreeMap::<String, u64>::new();
            for p in v["projects"].as_array().unwrap() {
                for (k, n) in p["summary"].as_object().unwrap() {
                    *sum.entry(k.clone()).or_default() += n.as_u64().unwrap();
                }
            }
            assert!(!sum.is_empty(), "{v}");
            assert_eq!(serde_json::json!(sum), v["summary"], "{v}");
        }
    }

    /// P §5.8, D166: a project whose config fails is reported with its
    /// failed file and a zero summary.
    #[tokio::test]
    async fn config_error_project_is_reported() {
        let f = start_fakes().await;
        let out = run_group(&p9("proj-p9-reported"), &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        let want = serde_json::json!([
            {"root": "a", "group_files": [], "repo_file": null, "summary": pinned(1)},
            {"root": "b", "group_files": [], "repo_file": "b/.pin-toolkit.toml", "summary": pinned(0)},
        ]);
        assert_eq!(json(&out)["projects"], want);
    }

    /// Escaping (§H 7): a project display reaches the terminal escaped.
    #[cfg(unix)]
    #[tokio::test]
    async fn project_display_is_escaped() {
        let f = start_fakes().await;
        let g = group("proj-escaped");
        let odd = "a\u{1b}x";
        git(&g, &[odd, "b"]);
        write(&g, &format!("{odd}/.gitlab-ci.yml"), ALPINE);
        write(&g, "b/.gitlab-ci.yml", ALPINE);
        let out = run_group(&g, &["pin-toolkit", "--dry-run"], &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let line = format!(
            "\nproject {}: pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n",
            pin_core::term::escape(odd)
        );
        assert!(out.stdout.contains(&line), "{}", out.stdout);
        assert!(!out.stdout.contains('\u{1b}'), "{}", out.stdout);
    }

    /// Guard (D176, review M3): an unreported nested project never widens
    /// the JSON `plugins` (its default plan enables helm, a's does not).
    #[cfg(feature = "helm")]
    #[tokio::test]
    async fn plugins_keys_ignore_unreported_projects() {
        let f = start_fakes().await;
        let a = repo("proj-keys");
        write(
            &a,
            ".pin-toolkit.toml",
            "version = 1\n[plugins.helm]\nrun = false\n",
        );
        write(&a, ".gitlab-ci.yml", ALPINE);
        git(&a, &["vendor/c"]);
        write(&a, "vendor/c/README.md", "# c\n");
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v["plugins"].as_object().unwrap().keys().cloned().collect()
        };
        let nested = json(&run_group(&a, &DRY_JSON, &[], tune(&f)).await);
        assert_eq!(roots(&nested), ["."]);
        std::fs::remove_dir_all(a.join("vendor/c")).unwrap();
        let alone = json(&run_group(&a, &DRY_JSON, &[], tune(&f)).await);
        assert_eq!(keys(&nested), keys(&alone));
        assert!(!keys(&nested).contains(&"helm".to_string()), "{nested}");
    }

    /// §G.2 tree P11: loose G with repo c whose config turns
    /// `walk.gitignore` off and whose `.gitignore` names a CI file.
    fn p11(name: &str) -> std::path::PathBuf {
        let g = group(name);
        git(&g, &["c"]);
        write(&g, "c/.gitlab-ci.yml", ALPINE);
        write(&g, "c/.gitignore", "ignored.gitlab-ci.yml\n");
        write(&g, "c/ignored.gitlab-ci.yml", ALPINE);
        let off = "version = 1\n[walk]\ngitignore = false\n";
        write(&g, "c/.pin-toolkit.toml", off);
        g
    }

    /// PT-P11 (P §5.3, PD4, D172): a nested project's `walk.gitignore`
    /// does not re-walk it; one warning says so. Inside c it applies.
    #[tokio::test]
    async fn nested_gitignore_warns() {
        let f = start_fakes().await;
        let g = p11("proj-p11");
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["c/.gitlab-ci.yml:1"]);
        assert_eq!(rows_of(&json(&out), "c/.gitlab-ci.yml")[0][2], "pinned");
        let want = "pin-toolkit: warning: project c: walk.gitignore = false from its config \
                    does not apply in a run started in .; run inside it\n";
        assert_eq!(no_summary(&out.stderr), want);
        let out = run_group(&g.join("c"), &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let both = [".gitlab-ci.yml:1", "ignored.gitlab-ci.yml:1"];
        assert_eq!(rows(&out.stdout), both);
        let v = json(&out);
        let statuses = v["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["status"]);
        assert!(statuses.clone().all(|s| s == "pinned"), "{v}");
        assert!(!out.stderr.contains("does not apply"), "{}", out.stderr);
    }

    /// T19 (D169, D221, D228): the warnings of every project are settled:
    /// the weak-guard line two projects produce prints once; the file-less
    /// lines come sorted by message (config lines and the unknown env var
    /// mixed), after the run's error line.
    #[tokio::test]
    async fn project_warnings_settled() {
        let f = start_fakes().await;
        let g = p11("proj-settled");
        write(&g, ".gitlab-ci.yml", "a: b: c\n");
        let vars = [
            ("PIN_TOOLKIT_NOPE", "1"),
            ("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "quiet"),
        ];
        let out = run_group(&g, &DRY_JSON, &vars, tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        let want = [
            "pin-toolkit: .gitlab-ci.yml:1: invalid YAML: mapping values are not allowed in \
             this context\n",
            "pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT weakens \
             moved-tags.git-exact below the defaults and config files\n",
            "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n",
            "pin-toolkit: warning: project c: walk.gitignore = false from its config does \
             not apply in a run started in .; run inside it\n",
        ];
        assert_eq!(no_summary(&out.stderr), want.concat());
    }

    /// T20 (D227, main spec §14.1 M-P T15): `--only gitlab-ci` with the start
    /// project's `plugins.gitlab-ci.run = false` says "nothing ran for it"
    /// only when no project ran the plugin: not when a nested project did.
    #[tokio::test]
    async fn named_but_off_only_when_nothing_ran() {
        let off = "version = 1\n[plugins.gitlab-ci]\nrun = false\n";
        let line = "pin-toolkit: warning: plugin gitlab-ci is named by --only/PIN_TOOLKIT_ONLY \
                    but plugins.gitlab-ci.run = false: nothing ran for it\n";
        let argv = ["pin-toolkit", "--only", "gitlab-ci", "--dry-run"];
        let alone = group("proj-named-off-alone");
        write(&alone, ".pin-toolkit.toml", off);
        let out = run_group(&alone, &argv, &[], |_| {}).await;
        let stderr = no_summary(&out.stderr);
        assert_eq!((out.code, stderr.as_str()), (0, line), "nothing ran");
        let nested = group("proj-named-off-nested");
        write(&nested, ".pin-toolkit.toml", off);
        git(&nested, &["a"]);
        write(&nested, "a/.gitlab-ci.yml", "image: $X\n");
        let out = run_group(&nested, &argv, &[], |_| {}).await;
        let stderr = no_summary(&out.stderr);
        assert_eq!((out.code, stderr.as_str()), (0, ""), "a project ran it");
        assert!(out.stdout.contains("a/.gitlab-ci.yml:1"), "{}", out.stdout);
    }

    /// P §5.10 (M-P.T15): `--config shared.toml` replaces every project's
    /// file, so each committed file is named once; every project's repo
    /// file is the named one.
    #[tokio::test]
    async fn config_flag_bypasses_every_project_file() {
        let g = group("proj-bypass");
        git(&g, &["a", "b"]);
        write(&g, "shared.toml", "version = 1\n");
        for p in ["a", "b"] {
            write(&g, &format!("{p}/.pin-toolkit.toml"), "version = 1\n");
            write(&g, &format!("{p}/.gitlab-ci.yml"), "image: $X\n");
        }
        let argv = [
            "pin-toolkit",
            "--json",
            "--dry-run",
            "--config",
            "shared.toml",
        ];
        let out = run_group(&g, &argv, &[], |_| {}).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let want = "pin-toolkit: warning: --config bypasses a/.pin-toolkit.toml\n\
                    pin-toolkit: warning: --config bypasses b/.pin-toolkit.toml\n";
        assert_eq!(no_summary(&out.stderr), want);
        let projects = json(&out)["projects"].clone();
        let entries = projects.as_array().unwrap().iter();
        let files: Vec<_> = entries.map(|p| (&p["root"], &p["repo_file"])).collect();
        let shared = serde_json::json!("shared.toml");
        let (a, b) = (serde_json::json!("a"), serde_json::json!("b"));
        assert_eq!(files, [(&a, &shared), (&b, &shared)], "{projects}");
    }

    /// The component of the update tests (component_updates.rs
    /// `update_text()`, first line), a nested repo `vendor/c` with `c_cfg`
    /// and, when `ci`, the component in its CI file, in repo `name`
    /// (config `a_cfg`, the component in its CI file).
    fn nested_guard(name: &str, a_cfg: &str, c_cfg: &str, ci: bool) -> std::path::PathBuf {
        let a = repo(name);
        git(&a, &["vendor/c"]);
        write(&a, ".gitlab-ci.yml", COMPONENT);
        write(&a, ".pin-toolkit.toml", a_cfg);
        write(&a, "vendor/c/.pin-toolkit.toml", c_cfg);
        match ci {
            true => write(&a, "vendor/c/.gitlab-ci.yml", COMPONENT),
            false => write(&a, "vendor/c/README.md", "# c\n"),
        }
        a
    }

    const COMPONENT: &str = "component: gitlab.com/g/p/root@1.0.0\n";
    const UPDATE_JSON: [&str; 4] = ["pin-toolkit", "--json", "--dry-run", "--update"];

    fn min_age(days: u32) -> String {
        format!("version = 1\n[pin]\nmin-age-days = {days}\n")
    }

    /// The D177 warning naming `keys` for project `vendor/c`.
    fn weakens(keys: &str) -> String {
        format!(
            "pin-toolkit: warning: project vendor/c: its config weakens {keys} compared \
             with the start project .; its own config applies to its files\n"
        )
    }

    /// D177 (M-P.T15a, orchestrator M4(a)): a nested project with routes
    /// runs under its own guards; when they are weaker than the start
    /// project's one warning names the project and the keys.
    #[tokio::test]
    async fn nested_weaker_guard_warns() {
        let f = start_fakes().await;
        let aged = |days| UpdatePolicy {
            enabled: true,
            min_age_days: days,
            ..UpdatePolicy::for_tests()
        };
        let (strict, loose) = (
            plugin_rows(&f, COMPONENT, aged(7)).await,
            plugin_rows(&f, COMPONENT, aged(0)).await,
        );
        assert_ne!(strict, loose, "the component must discriminate");
        // (i) c weaker than a: warned once; c's row is the row of a run
        // inside c (its own guard), not the one a's guard would give.
        let a = nested_guard("proj-weak-i", &min_age(7), &min_age(0), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), weakens("pin.min-age-days"));
        let nested = rows_of(&json(&out), "vendor/c/.gitlab-ci.yml");
        let inside = run_group(&a.join("vendor/c"), &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(nested, rows_of(&json(&inside), ".gitlab-ci.yml"));
        assert_eq!(nested, loose, "c runs under its own guard");
        // (ii) c stronger: no warning.
        let a = nested_guard("proj-weak-ii", &min_age(7), &min_age(14), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(out.stderr, "", "{}", out.stderr);
        // (iii) nothing of c runs: no warning.
        let a = nested_guard("proj-weak-iii", &min_age(7), &min_age(0), false);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(out.stderr, "", "{}", out.stderr);
        // (iv) `--config` replaces every project's file: nothing differs.
        let a = nested_guard("proj-weak-iv", &min_age(7), &min_age(0), true);
        write(&a, "shared.toml", &min_age(7));
        let mut argv = UPDATE_JSON.to_vec();
        argv.extend(["--config", "shared.toml"]);
        let out = run_group(&a, &argv, &[], tune(&f)).await;
        assert!(!out.stderr.contains("its config weakens"), "{}", out.stderr);
        // (v) `pin.update-major` counts too, listed first (registry order).
        let major = "version = 1\n[pin]\nupdate-major = true\nmin-age-days = 0\n";
        let a = nested_guard("proj-weak-v", &min_age(7), major, true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(
            no_summary(&out.stderr),
            weakens("pin.update-major, pin.min-age-days"),
            "{}",
            out.stderr
        );
    }

    /// N2 of security review 2b (T35): a nested project's repository
    /// `[plugins.gitlab-ci] strict-resolution = false` (or the global key)
    /// is weaker than a strict start project: D177's warning names
    /// `strict-resolution` for it (the start project's own repository
    /// warning, B.T21b, stays the start's).
    #[tokio::test]
    async fn nested_lenient_strict_resolution_warns() {
        let f = start_fakes().await;
        let lenient = [
            "version = 1\n[plugins.gitlab-ci]\nstrict-resolution = false\n",
            "version = 1\nstrict-resolution = false\n",
        ];
        for (i, c_cfg) in lenient.into_iter().enumerate() {
            let a = nested_guard(&format!("proj-lenient-{i}"), "version = 1\n", c_cfg, true);
            let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
            let got = no_summary(&out.stderr);
            assert_eq!(got, weakens("strict-resolution"), "{c_cfg}");
        }
    }

    /// `min_age(7)` + `rules` (`[[pin.rules]]` tables).
    fn aged_rules(rules: &str) -> String {
        format!("{}{rules}", min_age(7))
    }

    const THIRD_ZERO: &str = "[[pin.rules]]\nwhose = \"third-party\"\nmin-age-days = 0\n";

    /// [`nested_guard`] with the gitlab.com origin of both repos (the
    /// derived own path is known offline: no trust line).
    fn nested_rules(name: &str, a_cfg: &str, c_cfg: &str, ci: bool) -> std::path::PathBuf {
        let a = nested_guard(name, a_cfg, c_cfg, ci);
        support::origin(&a, "https://gitlab.com/g/a.git");
        support::origin(&a.join("vendor/c"), "https://gitlab.com/g/c.git");
        a
    }

    /// The D210 warning for rule `i` of project `vendor/c` naming `keys`.
    fn rule_weakens(i: u16, keys: &str) -> String {
        format!(
            "pin-toolkit: warning: project vendor/c: its pin.rules[{i}] weakens {keys} \
             compared with the start project .; its own config applies to its files\n"
        )
    }

    /// D210 (T36a, D177 extended): a nested project's rule weaker than the
    /// start project's value for its subset warns, naming the rule and the
    /// keys, never a value; the start project's rules never warn; an equal
    /// or covering start rule silences it.
    #[tokio::test]
    async fn rules_weaker_than_start() {
        let f = start_fakes().await;
        let quiet = async |name: &str, a_cfg: &str, c_cfg: &str, ci: bool| {
            let a = nested_rules(name, a_cfg, c_cfg, ci);
            let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
            assert_eq!(out.stderr, "", "{name}: {}", out.stderr);
        };
        // The start project's own rule: silent.
        quiet("rules-start", &aged_rules(THIRD_ZERO), &min_age(7), true).await;
        // A nested rule weaker than the start's base.
        let a = nested_rules("rules-nested", &min_age(7), &aged_rules(THIRD_ZERO), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), rule_weakens(0, "pin.min-age-days"));
        assert!(!out.stderr.contains("= 0") && !out.stderr.contains('7'));
        // T25 (D220): `warnings[]` lists it, no row does.
        let results = json(&out)["results"].to_string();
        assert!(!results.contains("weakens"), "{results}");
        let nested = rows_of(&json(&out), "vendor/c/.gitlab-ci.yml");
        let inside = run_group(&a.join("vendor/c"), &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(nested, rows_of(&json(&inside), ".gitlab-ci.yml"));
        // An equal start rule covers it.
        let both = aged_rules(THIRD_ZERO);
        quiet("rules-equal", &both, &both, true).await;
        // `update-major` counts.
        let major = "[[pin.rules]]\nwhose = \"own\"\nupdate-major = true\n";
        let a = nested_rules("rules-major", &min_age(7), &aged_rules(major), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), rule_weakens(0, "pin.update-major"));
        // `style = "off"` over a digest start; silent under a covering rule.
        let off = "[[pin.rules]]\nwhat = \"gitlab-ci:include\"\nstyle = \"off\"\n";
        let a = nested_rules("rules-off", &min_age(7), &aged_rules(off), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), rule_weakens(0, "pin.style"));
        let wide = aged_rules("[[pin.rules]]\nwhat = \"gitlab-ci\"\nstyle = \"off\"\n");
        quiet("rules-off-covered", &wide, &aged_rules(off), true).await;
        // Stronger values and `update` never count.
        let strong = "[[pin.rules]]\nwhose = \"third-party\"\nmin-age-days = 14\n\
                      [[pin.rules]]\nwhose = \"own\"\nupdate = false\n";
        quiet("rules-strong", &min_age(7), &aged_rules(strong), true).await;
        // Nothing of c runs.
        quiet(
            "rules-no-routes",
            &min_age(7),
            &aged_rules(THIRD_ZERO),
            false,
        )
        .await;
        // Two CI files: one line.
        let a = nested_rules("rules-two", &min_age(7), &aged_rules(THIRD_ZERO), true);
        write(&a, "vendor/c/.gitlab/ci/b.yml", COMPONENT);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), rule_weakens(0, "pin.min-age-days"));
        // T40 M2: the file's index, not the precedence order's: the weaker
        // rule is written first and, with two selectors, sorts after the
        // one-selector rule written second.
        let two = "[[pin.rules]]\nwhat = \"gitlab-ci:image\"\nwhose = \"third-party\"\nmin-age-days = 0\n\
                   [[pin.rules]]\nwhose = \"own\"\nupdate = false\n";
        let a = nested_rules("rules-file-index", &min_age(7), &aged_rules(two), true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        assert_eq!(no_summary(&out.stderr), rule_weakens(0, "pin.min-age-days"));
        // After the D177 base line, which stays as it was.
        let loose = format!("{}{major}", min_age(0));
        let a = nested_rules("rules-base", &min_age(7), &loose, true);
        let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
        let want = [
            weakens("pin.min-age-days"),
            rule_weakens(0, "pin.update-major"),
        ];
        assert_eq!(no_summary(&out.stderr), want.concat());
    }

    /// D210 (revised: T38 M1, security review probes t38-where/-what/
    /// -absent): a start rule narrower than the nested rule, and a start
    /// rule the nested project lacks, are judged per cell: the nested rule
    /// and its config name the key, never a value; the rows differ as the
    /// warning says.
    #[tokio::test]
    async fn rules_weaker_per_cell() {
        let f = start_fakes().await;
        let rule = |sel: &str| format!("version = 1\n[[pin.rules]]\n{sel}\nmin-age-days = 7\n");
        let third = "version = 1\n[[pin.rules]]\nwhose = \"third-party\"\nmin-age-days = 0\n";
        for (name, sel) in [
            ("rules-where", "where = \"literal\""),
            ("rules-what", "what = \"gitlab-ci\""),
        ] {
            let a = nested_rules(name, &rule(sel), third, true);
            let out = run_group(&a, &UPDATE_JSON, &[], tune(&f)).await;
            let want = [
                weakens("pin.min-age-days"),
                rule_weakens(0, "pin.min-age-days"),
            ];
            assert_eq!(no_summary(&out.stderr), want.concat(), "{name}");
            assert!(!out.stderr.contains('7') && !out.stderr.contains("= 0"));
            let v = json(&out);
            let (start, nested) = (
                rows_of(&v, ".gitlab-ci.yml"),
                rows_of(&v, "vendor/c/.gitlab-ci.yml"),
            );
            assert_ne!(start[0][4], nested[0][4], "{name}: {start:?} {nested:?}");
            let absent = nested_rules(&format!("{name}-absent"), &rule(sel), "version = 1\n", true);
            let out = run_group(&absent, &UPDATE_JSON, &[], tune(&f)).await;
            assert_eq!(
                no_summary(&out.stderr),
                weakens("pin.min-age-days"),
                "{name}"
            );
        }
    }

    /// `vendor/c` and everything below it another user's, the rest yours.
    fn foreign_c(path: &Path) -> Owner {
        if path.to_string_lossy().contains("vendor/c") {
            Owner::Other
        } else {
            Owner::CurrentUser
        }
    }

    /// The resolvers of a run at `f`, `registry.gitlab.com` included.
    fn tune_gitlab_registry(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) + use<> {
        let (base, registry) = (tune(f), f.registry.uri());
        move |env| {
            base(env);
            let hosts = &mut env.base_urls.registry;
            hosts.insert("registry.gitlab.com".into(), registry);
        }
    }

    const OWN_OFF: [&str; 6] = [
        "pin-toolkit",
        "--json",
        "--dry-run",
        "--pin",
        "own=off",
        "-v",
    ];

    /// The trust line of project `display` whose origin was refused
    /// (T40 M1): printed only when a rule needs the own path.
    fn origin_untrusted(display: &str) -> String {
        format!(
            "pin-toolkit: warning: own registry path of {display} unknown (origin not read: \
             its git directory is not owned by you or root); only trusted-registries count\n"
        )
    }

    /// Repo a (origin `g/a`) with the nested repo `vendor/c` (origin
    /// `gitlab.com/{c_path}`), whose CI file names `image`; `vendor/c/.git`
    /// a directory, or a worktree's `.git` file when `worktree`.
    fn two_origins(name: &str, c_path: &str, image: &str, worktree: bool) -> std::path::PathBuf {
        let a = repo(name);
        support::origin(&a, "https://gitlab.com/g/a.git");
        let url = format!("https://gitlab.com/{c_path}.git");
        if worktree {
            let store = a.join("store");
            support::origin(&store, &url);
            write(&store, ".git/worktrees/c/commondir", "../..\n");
            write(
                &a,
                "vendor/c/.git",
                "gitdir: ../../store/.git/worktrees/c\n",
            );
        } else {
            support::origin(&a.join("vendor/c"), &url);
        }
        write(&a, "vendor/c/.gitlab-ci.yml", &format!("image: {image}\n"));
        a
    }

    /// T38 M2 (security review probe t38-foreign; D182, git's
    /// `safe.directory`): the origin of a checkout whose `.git` another
    /// user owns is not read: no own registry path comes from it, its image
    /// stays third-party (pinned under `--pin own=off`), one warning names
    /// the project, never the origin. Yours, the same tree derives it.
    #[tokio::test]
    async fn foreign_git_origin_is_not_read() {
        let f = start_fakes().await;
        let evil = "registry.gitlab.com/evil/x/img:1.0";
        let a = two_origins("proj-foreign-origin", "evil/x", evil, false);
        let note = "note: own registry path of vendor/c: registry.gitlab.com/evil/x";
        let status = |out: &pin_toolkit::Output| {
            let rows = rows_of(&json(out), "vendor/c/.gitlab-ci.yml");
            rows[0][2].as_str().unwrap().to_string()
        };
        let out = run_group_seamed(&a, &OWN_OFF, &[], tune_gitlab_registry(&f), foreign_c).await;
        assert!(
            out.stderr.contains(&origin_untrusted("vendor/c")),
            "{}",
            out.stderr
        );
        assert!(!out.stderr.contains("evil"), "{}", out.stderr);
        // One line per project, not a second one saying `no origin remote`.
        assert_eq!(out.stderr.matches("origin not read").count(), 1);
        assert!(!out.stderr.contains("no origin remote"), "{}", out.stderr);
        assert_ne!(status(&out), "skipped", "{}", out.stdout);
        let out = run_group(&a, &OWN_OFF, &[], tune_gitlab_registry(&f)).await;
        assert!(out.stderr.contains(note), "{}", out.stderr);
        assert!(!out.stderr.contains("not owned"), "{}", out.stderr);
        assert_eq!(status(&out), "skipped", "{}", out.stdout);
    }

    /// T40 M1 (final review; D194, D197): the refusal rides the trust line
    /// of the derivation, so a run no rule asks `whose` for (a plain run, a
    /// rule without `whose`) has no new stderr line.
    #[tokio::test]
    async fn refused_origin_is_silent_without_whose_rule() {
        let f = start_fakes().await;
        let evil = "registry.gitlab.com/evil/x/img:1.0";
        let a = two_origins("proj-foreign-silent", "evil/x", evil, false);
        let plain = ["pin-toolkit", "--json", "--dry-run", "-v"];
        let no_whose = [
            "pin-toolkit",
            "--json",
            "--dry-run",
            "--pin",
            "gitlab-ci:include=off",
            "-v",
        ];
        for args in [&plain[..], &no_whose[..]] {
            let out = run_group_seamed(&a, args, &[], tune_gitlab_registry(&f), foreign_c).await;
            assert_eq!(out.code, 0, "{}", out.stderr);
            for word in ["origin not read", "own registry path", "not owned"] {
                assert!(!out.stderr.contains(word), "{args:?}: {}", out.stderr);
            }
        }
    }

    /// T38 L3 (security review probe t38-iso; `Ctx::set_project` resets
    /// the own path per project): each project's derived own registry path
    /// is its own. Both CI files name an image under g/a and one under g/c:
    /// under `--pin own=off` a skips g/a and pins g/c, `vendor/c` the
    /// reverse; one note per project.
    #[tokio::test]
    async fn own_path_per_project() {
        let f = start_fakes().await;
        let a = two_origins("proj-own-iso", "g/c", "alpine:3.20", false);
        let ci = "a:\n  image: registry.gitlab.com/g/a/img:1.0\n\
                  c:\n  image: registry.gitlab.com/g/c/img:1.0\n";
        write(&a, ".gitlab-ci.yml", ci);
        write(&a, "vendor/c/.gitlab-ci.yml", ci);
        let out = run_group(&a, &OWN_OFF, &[], tune_gitlab_registry(&f)).await;
        let note = |display: &str, path: &str| {
            format!(
                "pin-toolkit: note: own registry path of {display}: registry.gitlab.com/{path} \
                 (from gitlab.com)\n"
            )
        };
        assert!(out.stderr.contains(&note(".", "g/a")), "{}", out.stderr);
        assert!(
            out.stderr.contains(&note("vendor/c", "g/c")),
            "{}",
            out.stderr
        );
        let v = json(&out);
        let skipped = |file: &str| {
            let rows = rows_of(&v, file);
            let skip = |r: &serde_json::Value| r[2] == "skipped";
            rows.iter().map(skip).collect::<Vec<_>>()
        };
        assert_eq!(skipped(".gitlab-ci.yml"), [true, false], "{}", out.stdout);
        assert_eq!(
            skipped("vendor/c/.gitlab-ci.yml"),
            [false, true],
            "{}",
            out.stdout
        );
    }

    /// T38 L2: a git config over 1 MiB (or not a regular file) is not
    /// read: no origin, one warning naming the project, never a value.
    #[tokio::test]
    async fn oversized_git_config_is_not_read() {
        let f = start_fakes().await;
        let image = "registry.gitlab.com/g/c/img:1.0";
        let a = two_origins("proj-big-origin", "g/c", image, false);
        let config = a.join("vendor/c/.git/config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!("#{}\n", "x".repeat(1 << 20)));
        std::fs::write(&config, text).unwrap();
        let out = run_group(&a, &OWN_OFF, &[], tune_gitlab_registry(&f)).await;
        let want = "pin-toolkit: warning: own registry path of vendor/c unknown (origin not \
                    read: a git file (.git, commondir or config) is larger than 1 MiB); only \
                    trusted-registries count\n";
        assert!(out.stderr.contains(want), "{}", out.stderr);
        assert!(
            !out.stderr.contains("registry.gitlab.com/g/c"),
            "{}",
            out.stderr
        );
        #[cfg(unix)]
        {
            std::fs::remove_file(&config).unwrap();
            std::os::unix::fs::symlink("/dev/zero", &config).unwrap();
            let out = run_group(&a, &OWN_OFF, &[], tune_gitlab_registry(&f)).await;
            let want = want.replace("is larger than 1 MiB", "is not a regular file");
            assert!(out.stderr.contains(&want), "{}", out.stderr);
        }
    }

    /// T38 M2: a worktree's `.git` file still yields its origin through
    /// the common dir; a common dir another user owns does not.
    #[tokio::test]
    async fn worktree_origin_needs_a_trusted_common_dir() {
        let f = start_fakes().await;
        let image = "registry.gitlab.com/g/c/img:1.0";
        let a = two_origins("proj-worktree-origin", "g/c", image, true);
        let note = "pin-toolkit: note: own registry path of vendor/c: registry.gitlab.com/g/c \
                    (from gitlab.com)\n";
        let out = run_group(&a, &OWN_OFF, &[], tune_gitlab_registry(&f)).await;
        assert!(out.stderr.contains(note), "{}", out.stderr);
        let foreign_store = |path: &Path| {
            if path.to_string_lossy().contains("store") {
                Owner::Other
            } else {
                Owner::CurrentUser
            }
        };
        let out =
            run_group_seamed(&a, &OWN_OFF, &[], tune_gitlab_registry(&f), foreign_store).await;
        assert!(
            out.stderr.contains(&origin_untrusted("vendor/c")),
            "{}",
            out.stderr
        );
        assert!(!out.stderr.contains(note), "{}", out.stderr);
    }

    /// PT-P4 (P §5.1, PD1): a `.git` FILE (`gitdir: …`, a worktree or
    /// submodule) makes its folder a project: its own `.gitlab/ci` glob
    /// matches relative to b.
    #[tokio::test]
    async fn git_file_is_a_project() {
        let f = start_fakes().await;
        let g = group("proj-p4");
        git(&g, &["a"]);
        write(&g, "a/.gitlab/ci/x.yml", ALPINE);
        write(&g, "b/.git", "gitdir: ../x\n");
        write(&g, "b/.gitlab/ci/x.yml", ALPINE);
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(
            rows(&out.stdout),
            ["a/.gitlab/ci/x.yml:1", "b/.gitlab/ci/x.yml:1"]
        );
    }

    /// `cwd.join(display)` without `.` and `..` components.
    fn lexical(cwd: &Path, display: &str) -> std::path::PathBuf {
        use std::path::Component::{CurDir, ParentDir};
        let mut out = std::path::PathBuf::new();
        for c in cwd.join(display).components() {
            match c {
                CurDir => {}
                ParentDir => {
                    out.pop();
                }
                c => out.push(c),
            }
        }
        out
    }

    /// `(path relative to a, line, status, new)` of the rows of `out` whose
    /// path lies under `a`, sorted.
    fn rows_under(out: &pin_toolkit::Output, cwd: &Path, a: &Path) -> Vec<String> {
        let v = json(out);
        let mut rows: Vec<String> = v["results"]
            .as_array()
            .expect("results array")
            .iter()
            .filter_map(|r| {
                let path = lexical(cwd, r["file"].as_str()?);
                let rel = path.strip_prefix(a).ok()?;
                let key = [&r["line"], &r["status"], &r["new"]];
                Some(format!("{} {key:?}", rel.display()))
            })
            .collect();
        rows.sort();
        rows
    }

    /// PT-P5 (P §5.1, PG1; §G.4): the rows of repo a are the same whether
    /// the run starts in the group folder or in a's `sub` with
    /// `--repo-root`, over four tree variants (P1; + `a/sub` file; + nested
    /// `vendor/c`; + a's own `files` glob).
    #[tokio::test]
    async fn same_rows_from_group_and_repo() {
        let f = start_fakes().await;
        for variant in 0..4 {
            let g = p1(&format!("proj-p5-{variant}"));
            std::fs::create_dir_all(g.join("a/sub")).unwrap();
            if variant >= 1 {
                write(&g, "a/sub/.gitlab-ci.yml", ALPINE);
            }
            if variant >= 2 {
                git(&g, &["a/vendor/c"]);
                write(&g, "a/vendor/c/.gitlab-ci.yml", ALPINE);
            }
            if variant >= 3 {
                let files = "version = 1\n[plugins.gitlab-ci]\nfiles = [\"**/*.yml\"]\n";
                write(&g, "a/.pin-toolkit.toml", files);
            }
            let (a, sub) = (g.join("a"), g.join("a/sub"));
            let from_group = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
            let argv = ["pin-toolkit", "--json", "--dry-run", "--repo-root"];
            let from_repo = run_group(&sub, &argv, &[], tune(&f)).await;
            let (group_rows, repo_rows) = (
                rows_under(&from_group, &g, &a),
                rows_under(&from_repo, &sub, &a),
            );
            assert_eq!(group_rows.len(), [1, 2, 3, 3][variant], "{group_rows:?}");
            assert_eq!(group_rows, repo_rows, "variant {variant}");
        }
    }

    /// PT-P8 (P §5.6, PD8): one merged exit code. a's unresolved image
    /// makes it 1 although b (the last project) is clean; an unreadable
    /// directory in b makes it 2 and a's rows stay.
    #[tokio::test]
    async fn exit_code_merges_projects() {
        let f = start_fakes().await;
        let g = group("proj-p8");
        git(&g, &["a", "b"]);
        write(&g, "a/.gitlab-ci.yml", "image: missing:1\n");
        write(&g, "b/.gitlab-ci.yml", ALPINE);
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 1, "{}", out.stderr);
        assert_eq!(
            rows(&out.stdout),
            ["a/.gitlab-ci.yml:1", "b/.gitlab-ci.yml:1"]
        );
        #[cfg(unix)]
        {
            write(&g, "b/locked/x.gitlab-ci.yml", ALPINE);
            let Some(_restore) = crate::support::lock(&g.join("b/locked")) else {
                return;
            };
            let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
            assert_eq!(out.code, 2, "{}", out.stderr);
            assert_eq!(
                rows(&out.stdout),
                ["a/.gitlab-ci.yml:1", "b/.gitlab-ci.yml:1"]
            );
        }
    }

    /// PT-P12 (P §5.1, PD46): a loose folder is one project whose root
    /// config applies to every file below the cwd, also in a subfolder.
    #[tokio::test]
    async fn loose_project_uses_its_root_config() {
        let f = start_fakes().await;
        let g = group("proj-p12");
        write(&g, "x.gitlab-ci.yml", ALPINE);
        write(&g, "ci/y.gitlab-ci.yml", ALPINE);
        write(&g, ".pin-toolkit.toml", &min_age(0));
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(
            rows(&out.stdout),
            ["ci/y.gitlab-ci.yml:1", "x.gitlab-ci.yml:1"]
        );
        let v = json(&out);
        let projects = v["projects"].as_array().expect("projects array");
        assert_eq!(projects.len(), 1, "{v}");
        assert_eq!(projects[0]["root"], ".", "{v}");
        assert_eq!(projects[0]["repo_file"], ".pin-toolkit.toml", "{v}");
        assert_eq!(projects[0]["group_files"], serde_json::json!([]), "{v}");
        assert_eq!(projects[0]["summary"], v["summary"], "{v}");
    }

    /// PT-P13 (P §5.2): an `.ignore` line hides a nested repo (a
    /// submodule): no row, no project.
    #[tokio::test]
    async fn ignore_line_hides_submodule() {
        let f = start_fakes().await;
        let a = repo("proj-p13");
        git(&a, &["vendor/c"]);
        write(&a, ".gitlab-ci.yml", ALPINE);
        write(&a, "vendor/c/.gitlab-ci.yml", ALPINE);
        let shown = run_group(&a, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(
            rows(&shown.stdout),
            [".gitlab-ci.yml:1", "vendor/c/.gitlab-ci.yml:1"]
        );
        write(&a, ".ignore", "vendor/c\n");
        let out = run_group(&a, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), [".gitlab-ci.yml:1"]);
        assert_eq!(roots(&json(&out)), ["."]);
    }

    /// P §5.2.3: a `.gitignore`d nested repo is not discovered (no config
    /// error, no row); `--no-gitignore` discovers it.
    #[tokio::test]
    async fn gitignored_nested_repo_not_discovered() {
        let f = start_fakes().await;
        let a = repo("proj-gitignored");
        git(&a, &["vendor/c"]);
        write(&a, ".gitignore", "vendor/\n");
        write(&a, ".gitlab-ci.yml", ALPINE);
        write(&a, "vendor/c/.gitlab-ci.yml", ALPINE);
        write(&a, "vendor/c/.pin-toolkit.toml", "version = 2\n");
        let out = run_group(&a, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), [".gitlab-ci.yml:1"]);
        assert_eq!(roots(&json(&out)), ["."]);
        let argv = ["pin-toolkit", "--json", "--dry-run", "--no-gitignore"];
        let out = run_group(&a, &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        let want = "pin-toolkit: vendor/c/.pin-toolkit.toml: unsupported version (expected 1)\n";
        assert_eq!(out.stderr, want);
    }

    /// P §5.1: a `.git` symlink to a directory is a project: b's own
    /// `files` glob applies.
    #[cfg(unix)]
    #[tokio::test]
    async fn symlinked_git_is_a_project() {
        let f = start_fakes().await;
        let g = group("proj-symlink");
        std::fs::create_dir_all(g.join("x-git")).unwrap();
        std::fs::create_dir_all(g.join("b")).unwrap();
        std::os::unix::fs::symlink("../x-git", g.join("b/.git")).unwrap();
        write(&g, "b/ci.yml", ALPINE);
        write(
            &g,
            "b/.pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\nfiles = [\"ci.yml\"]\n",
        );
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["b/ci.yml:1"]);
    }

    /// P §5.4: an explicit file inside a nested repo is pinned with that
    /// repo's config, as a run inside it.
    #[tokio::test]
    async fn explicit_file_in_nested_repo_uses_its_config() {
        let f = start_fakes().await;
        let a = repo("proj-explicit-nested");
        git(&a, &["vendor/c"]);
        write(&a, "vendor/c/.gitlab-ci.yml", ALPINE);
        write(&a, "vendor/c/.pin-toolkit.toml", IGNORE_ALPINE);
        let argv = [
            "pin-toolkit",
            "--json",
            "--dry-run",
            "vendor/c/.gitlab-ci.yml",
        ];
        let out = run_group(&a, &argv, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), Vec::<String>::new());
        let argv = ["pin-toolkit", "--json", "--dry-run", ".gitlab-ci.yml"];
        let inside = run_group(&a.join("vendor/c"), &argv, &[], tune(&f)).await;
        assert_eq!(json(&inside)["results"], json(&out)["results"]);
    }

    /// Review M2 (T11): a start project whose config fails does not drop
    /// the weakening warning while another project runs under the env
    /// value.
    #[tokio::test]
    async fn guard_weakening_with_a_broken_start_config() {
        let g = group("proj-weak-broken");
        write(&g, ".pin-toolkit.toml", "version = 2\n");
        git(&g, &["c"]);
        write(&g, "c/.gitlab-ci.yml", "image: $X\n");
        let vars = [("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT", "quiet")];
        let out = run_group(&g, &DRY_JSON, &vars, |_| {}).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        let weak = "pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT weakens \
                    moved-tags.git-exact below the defaults and config files\n";
        let error = "pin-toolkit: .pin-toolkit.toml: unsupported version (expected 1)\n";
        assert_eq!(no_summary(&out.stderr), format!("{error}{weak}"));
        assert_eq!(rows(&out.stdout), ["c/.gitlab-ci.yml:1"]);
    }
}

/// Helm per project (D173, B14): the helm plugin takes each project's own
/// plan, globs, selection and `values.tag-digest`; nothing helm-specific.
#[cfg(feature = "helm")]
mod helm {
    use serde_json::json;

    use super::*;

    use crate::common::{fake_hex, start_fakes};

    const NGINX: &str = "image: nginx:1.25\n";
    const NGINX_MAP: &str = "image:\n  repository: nginx\n  tag: \"1.25\"\n";
    const DRY_JSON: [&str; 3] = ["pin-toolkit", "--json", "--dry-run"];

    /// B14: helm runs only where the project's own config enables it,
    /// with globs relative to that project's root.
    #[tokio::test]
    async fn helm_follows_each_project_config() {
        let f = start_fakes().await;
        let g = group("proj-helm-run");
        git(&g, &["a", "b"]);
        let off = "version = 1\n[plugins.helm]\nrun = false\n";
        write(&g, "a/.pin-toolkit.toml", off);
        write(&g, "a/values.yaml", NGINX);
        write(&g, "b/charts/x/values.yaml", NGINX);
        let out = run_group(&g, &DRY_JSON, &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(rows(&out.stdout), ["b/charts/x/values.yaml:1"]);
        let row = &json(&out)["results"][0];
        assert_eq!(
            (&row["plugin"], &row["status"]),
            (&json!("helm"), &json!("pinned"))
        );
    }

    /// D143, D173: `plugins.helm.values.tag-digest` per project: a's map
    /// without a digest key is skipped and left as it is, b's tag carries
    /// the digest.
    #[tokio::test]
    async fn helm_tag_digest_per_project() {
        let f = start_fakes().await;
        let g = group("proj-helm-digest");
        git(&g, &["a", "b"]);
        let no_digest = "version = 1\n[plugins.helm.values]\ntag-digest = false\n";
        write(&g, "a/.pin-toolkit.toml", no_digest);
        write(&g, "a/values.yaml", NGINX_MAP);
        write(&g, "b/values.yaml", NGINX_MAP);
        let out = run_group(&g, &["pin-toolkit", "--json"], &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let a = rows_of(&json(&out), "a/values.yaml");
        assert_eq!(
            (&a[0][2], &a[0][3]),
            (&json!("skipped"), &json!("no digest key"))
        );
        let read = |rel: &str| std::fs::read_to_string(g.join(rel)).unwrap();
        assert_eq!(read("a/values.yaml"), NGINX_MAP);
        let digest = format!("sha256:{}", fake_hex("library/nginx:1.25", 64));
        let pinned = format!("image:\n  repository: nginx\n  tag: \"1.25@{digest}\"\n");
        assert_eq!(read("b/values.yaml"), pinned);
    }

    /// D173: a project with only helm files and one with only gitlab-ci
    /// files: one line per plugin (`ran` united), one per project.
    #[cfg(feature = "gitlab-ci")]
    #[tokio::test]
    async fn helm_and_gitlab_ci_union_lines() {
        let f = start_fakes().await;
        let g = group("proj-helm-union");
        git(&g, &["a", "b"]);
        write(&g, "a/values.yaml", NGINX);
        write(&g, "b/.gitlab-ci.yml", "image: alpine:3.20\n");
        let out = run_group(&g, &["pin-toolkit", "--dry-run"], &[], tune(&f)).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let one = "pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0";
        let tail = [
            "pinned: 2, ok: 0, updated: 0, skipped: 0, unresolved: 0".to_string(),
            format!("gitlab-ci: {one}"),
            format!("helm: {one}"),
            format!("project a: {one}"),
            format!("project b: {one}"),
        ];
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 7, "{}", out.stdout);
        assert_eq!(lines[2..], tail, "{}", out.stdout);
    }

    /// Review L6 (D173): helm's selection (`plugins.helm.ignore`) per
    /// project: a's rows are those of a run inside a alone (ignored), b's
    /// image is pinned.
    #[tokio::test]
    async fn helm_selection_per_project() {
        let f = start_fakes().await;
        let g = group("proj-helm-select");
        git(&g, &["a", "b"]);
        let ignore = "version = 1\n[plugins.helm]\nignore = [\"nginx*\"]\n";
        write(&g, "a/.pin-toolkit.toml", ignore);
        write(&g, "a/values.yaml", NGINX);
        write(&g, "b/values.yaml", NGINX);
        let v = json(&run_group(&g, &DRY_JSON, &[], tune(&f)).await);
        let alone = json(&run_group(&g.join("a"), &DRY_JSON, &[], tune(&f)).await);
        let a_alone = rows_of(&alone, "values.yaml");
        assert!(a_alone.iter().all(|r| r[2] != "pinned"), "{alone}");
        assert_eq!(rows_of(&v, "a/values.yaml"), a_alone, "{v}");
        let b = rows_of(&v, "b/values.yaml");
        assert_eq!(b.len(), 1, "{v}");
        assert_eq!(b[0][2], "pinned", "{v}");
    }
}

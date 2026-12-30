//! Config layers end to end (spec §7.1, §7.2): repo file discovery,
//! precedence repo < env < CLI, fatal repo files.

#[cfg(all(feature = "gitlab-ci", feature = "helm"))]
#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_toolkit::Process;
#[cfg(feature = "gitlab-ci")]
use pin_toolkit::cli::Mode;
use pin_toolkit::cli::parse;
use pin_toolkit::config::global::HostBinding;
use pin_toolkit::config::{Effective, Fatal, load};
#[cfg(feature = "gitlab-ci")]
use pin_toolkit::enable::enable;
use support::{args, env, no_summary, repo, run_in, scratch_repo, write};

/// The ids `helm` adds to a run without a subcommand (M8a.T16: none
/// unless it is built).
#[cfg(feature = "gitlab-ci")]
fn helm_ids() -> Vec<&'static str> {
    if cfg!(feature = "helm") {
        vec!["helm"]
    } else {
        vec![]
    }
}

/// `load` for `argv` in `cwd` (git root `root`) with the env map `vars`.
fn load_in(
    root: &Path,
    cwd: &Path,
    argv: &[&str],
    vars: &[(&str, &str)],
) -> Result<Effective, Fatal> {
    let p = Process {
        args: args(argv),
        env: env(vars),
        cwd: cwd.to_path_buf(),
        git_ceiling: None,
        owner_check: None,
        terminal: None,
        store_dir: None,
    };
    let (cli, _) = parse(&p.args).unwrap();
    load(&p, root, &cli)
}

#[test]
fn precedence_repo_env_cli() {
    let root = repo("layers-precedence");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = true\n",
    );
    let env_off = [("PIN_TOOLKIT_UPDATE", "0")];
    let enabled = |argv: &[&str], vars: &[(&str, &str)]| {
        load_in(&root, &root, argv, vars).unwrap().update.enabled
    };
    assert!(
        enabled(&["pin-toolkit", "--update"], &env_off),
        "CLI over env"
    );
    assert!(!enabled(&["pin-toolkit"], &env_off), "env over repo");
    assert!(enabled(&["pin-toolkit"], &[]), "repo over defaults");
}

#[tokio::test]
async fn repo_hosts_exits_2() {
    let root = repo("layers-hosts");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n",
    );
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = run_in(&root, &["pin-toolkit"], &[]).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: .pin-toolkit.toml: `hosts` is a global-only key; it is not allowed in a repository config\n"
    );
    // P §5.8, PD5: the repo file's error is its project's, the empty
    // report carries it; a build without plugins has no report: fatal.
    let empty = if cfg!(any(feature = "gitlab-ci", feature = "helm")) {
        "pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"
    } else {
        ""
    };
    assert_eq!(out.stdout, empty);
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        "image: alpine:3.20\n"
    );
    let out = run_in(&root, &["pin-toolkit", "plugins"], &[]).await;
    assert_eq!(
        (out.code, out.stdout.as_str()),
        (2, ""),
        "plugins loads the config too"
    );
}

#[tokio::test]
async fn config_flag_and_env_path() {
    let root = repo("layers-config-path");
    let days = |n: u32| format!("version = 1\n[pin]\nmin-age-days = {n}\n");
    write(&root, ".pin-toolkit.toml", &days(1));
    write(&root, "env.toml", &days(2));
    write(&root, "other.toml", &days(3));
    std::fs::create_dir_all(root.join("ci")).unwrap();
    let min_days = |cwd: &Path, argv: &[&str], vars: &[(&str, &str)]| {
        load_in(&root, cwd, argv, vars).unwrap().update.min_age_days
    };
    let env_file = [("PIN_TOOLKIT_CONFIG", "env.toml")];
    assert_eq!(min_days(&root, &["pin-toolkit"], &[]), 1, "root file");
    assert_eq!(
        min_days(&root.join("ci"), &["pin-toolkit"], &[]),
        1,
        "root file from a subdirectory"
    );
    assert_eq!(
        min_days(&root, &["pin-toolkit"], &env_file),
        2,
        "PIN_TOOLKIT_CONFIG over the root file"
    );
    assert_eq!(
        min_days(&root, &["pin-toolkit", "--config", "other.toml"], &env_file),
        3,
        "--config over PIN_TOOLKIT_CONFIG"
    );
    assert_eq!(
        min_days(
            &root.join("ci"),
            &["pin-toolkit", "--config", "../other.toml"],
            &[]
        ),
        3,
        "--config relative to the cwd"
    );

    let missing = Err(Fatal("config file not found: missing.toml".into()));
    assert_eq!(
        load_in(
            &root,
            &root,
            &["pin-toolkit", "--config", "missing.toml"],
            &[]
        ),
        missing
    );
    assert_eq!(
        load_in(
            &root,
            &root,
            &["pin-toolkit"],
            &[("PIN_TOOLKIT_CONFIG", "missing.toml")]
        ),
        missing
    );
    let out = run_in(&root, &["pin-toolkit", "--config", "missing.toml"], &[]).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: config file not found: missing.toml\n"
    );
    assert_eq!(out.stdout, "");
}

#[test]
fn no_config_skips_repo_file() {
    let root = repo("layers-no-config");
    write(&root, ".pin-toolkit.toml", "version = 2\n");
    assert_eq!(
        load_in(&root, &root, &["pin-toolkit", "--no-config"], &[]),
        Ok(Effective::fold(&[]))
    );
    assert_eq!(
        load_in(
            &root,
            &root,
            &["pin-toolkit", "--no-config", "--config", "missing.toml"],
            &[]
        ),
        Ok(Effective::fold(&[])),
        "--no-config wins over --config"
    );
    assert_eq!(
        load_in(&root, &root, &["pin-toolkit"], &[]),
        Err(Fatal(
            ".pin-toolkit.toml: unsupported version (expected 1)".into()
        ))
    );
    // Review-2 N1: from a subdirectory the root file is shown like walked
    // files, relative to the cwd.
    std::fs::create_dir_all(root.join("ci/deep")).unwrap();
    assert_eq!(
        load_in(&root, &root.join("ci/deep"), &["pin-toolkit"], &[]),
        Err(Fatal(
            "../../.pin-toolkit.toml: unsupported version (expected 1)".into()
        ))
    );
}

#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn run_false_disables_but_subcommand_runs() {
    let root = repo("enable-run-false");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nrun = false\n",
    );
    let out = run_in(&root, &["pin-toolkit", "plugins"], &[]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout.lines().next(), Some("gitlab-ci: disabled"));

    let eff = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap();
    assert_eq!(enable(&eff, &Mode::All).unwrap().ids(), helm_ids());
    assert_eq!(
        enable(&eff, &Mode::Plugin("gitlab-ci")).unwrap().ids(),
        ["gitlab-ci"]
    );

    let out = run_in(
        &root,
        &["pin-toolkit", "plugins", "--pin", "gitlab-ci:include=off"],
        &[],
    )
    .await;
    let include = pin_gitlab_ci::KINDS
        .iter()
        .find(|k| k.id == "include")
        .unwrap();
    assert!(
        out.stdout
            .contains(&format!("\n  include: off — {}\n", include.help)),
        "kind state from the config: {}",
        out.stdout
    );

    let eff = load_in(&root, &root, &["pin-toolkit", "--no-config"], &[]).unwrap();
    let mut all = vec!["gitlab-ci"];
    all.extend(helm_ids());
    assert_eq!(enable(&eff, &Mode::All).unwrap().ids(), all);
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nfiles = [\"[\"]\n",
    );
    // Review-2 L2: the repo parser rejects the glob (with the path) ...
    let err = load_in(&root, &root, &["pin-toolkit"], &[]).expect_err("invalid glob is fatal");
    assert!(
        err.0
            .starts_with(".pin-toolkit.toml: invalid glob in plugins.gitlab-ci.files: "),
        "{}",
        err.0
    );
    // ... and enable still builds every glob it uses.
    let mut eff = Effective::fold(&[]);
    eff.plugins.entry("gitlab-ci".into()).or_default().files = Some(vec!["[".into()]);
    let err = enable(&eff, &Mode::All)
        .err()
        .expect("invalid glob is fatal");
    assert!(
        err.0
            .starts_with("invalid glob in plugins.gitlab-ci.files: "),
        "{}",
        err.0
    );
}

/// Decision 21 (c), docs review N4: `--only`/`PIN_TOOLKIT_ONLY` naming a
/// plugin whose config has `run = false` runs nothing for it and says so
/// once on stderr; the exit code is unchanged. Without `only` there is no
/// note.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn only_a_run_false_plugin_notes_it() {
    let root = repo("enable-only-run-false");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nrun = false\n",
    );
    let note = "pin-toolkit: warning: plugin gitlab-ci is named by --only/PIN_TOOLKIT_ONLY \
                but plugins.gitlab-ci.run = false: nothing ran for it\n";
    type Row<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], &'a str);
    let rows: [Row; 6] = [
        (&["pin-toolkit", "--only", "gitlab-ci"], &[], note),
        // Final review L4: once per plugin, not per occurrence.
        (&["pin-toolkit", "--only", "gitlab-ci,gitlab-ci"], &[], note),
        (
            &["pin-toolkit", "--only", "gitlab-ci", "--only", "gitlab-ci"],
            &[],
            note,
        ),
        (&["pin-toolkit"], &[("PIN_TOOLKIT_ONLY", "gitlab-ci")], note),
        (&["pin-toolkit", "--only", "gitlab-ci", "--json"], &[], note),
        (&["pin-toolkit"], &[], ""),
    ];
    for (argv, vars, want) in rows {
        let out = run_in(&root, argv, vars).await;
        assert_eq!(
            (out.code, no_summary(&out.stderr).as_str()),
            (0, want),
            "{argv:?} {vars:?}"
        );
        if argv.contains(&"--json") {
            // T25 (D220): the notice is a JSON `warnings` entry, never a row.
            let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
            assert_eq!(v["warnings"].as_array().map(Vec::len), Some(1), "{argv:?}");
            assert!(
                !v["results"].to_string().contains("nothing ran"),
                "{argv:?}"
            );
        } else {
            assert!(!out.stdout.contains("nothing ran"), "{argv:?}");
        }
    }
    let eff = load_in(&root, &root, &["pin-toolkit", "--only", "gitlab-ci"], &[]).unwrap();
    let plan = enable(&eff, &Mode::All).unwrap();
    assert_eq!(plan.ids(), Vec::<&str>::new());
    assert_eq!(plan.notices.len(), 1, "{:?}", plan.notices);
}

#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn only_and_subcommand_rules() {
    let root = repo("enable-only");
    // A templated image (skipped, no lookup): a code-0 row must show that
    // gitlab-ci ran (review-2 L5).
    write(&root, ".gitlab-ci.yml", "image: $CI_REGISTRY_IMAGE:1\n");
    let known = "(known: gitlab-ci, helm, github-actions)";
    let conflict = "pin-toolkit: --only/--skip cannot be combined with a plugin subcommand\n";
    // V1d2b.T21: the pass asks the own registry path for `$CI_REGISTRY_IMAGE`
    // (D320 prescan); the repo has no origin remote (§6.5, S65).
    let own = "pin-toolkit: warning: own registry path of . unknown (no origin remote); only \
               trusted-registries count\n";
    // (argv, env, code, stderr)
    type Row<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], u8, String);
    let rows: Vec<Row> = vec![
        (
            &["pin-toolkit", "--only", "github-actions"],
            &[],
            2,
            "pin-toolkit: plugin github-actions not in this build\n".into(),
        ),
        (
            &["pin-toolkit", "--only", "nope"],
            &[],
            2,
            format!("pin-toolkit: unknown plugin `nope` {known}\n"),
        ),
        (
            &["pin-toolkit", "--skip", "nope"],
            &[],
            2,
            format!("pin-toolkit: unknown plugin `nope` {known}\n"),
        ),
        // Security review N2: an id that is not id-shaped is not echoed
        // (a pasted token, or a forged second stderr line).
        (
            &["pin-toolkit", "--only", "Secret_Token"],
            &[],
            2,
            format!("pin-toolkit: unknown plugin {known}\n"),
        ),
        // K final review N1: id-shaped, but a secret prefix (`glpat-`).
        (
            &["pin-toolkit", "--only", "glpat-abcdefghij0123456789"],
            &[],
            2,
            format!("pin-toolkit: unknown plugin {known}\n"),
        ),
        (
            &["pin-toolkit"],
            &[("PIN_TOOLKIT_SKIP", "x\npin-toolkit: forged")],
            2,
            format!("pin-toolkit: unknown plugin {known}\n"),
        ),
        (
            &["pin-toolkit", "--skip", "github-actions"],
            &[],
            0,
            own.into(),
        ),
        (
            &["pin-toolkit", "gitlab-ci", "--skip", "x"],
            &[],
            2,
            conflict.into(),
        ),
        (
            &["pin-toolkit", "--only", "gitlab-ci", "gitlab-ci"],
            &[],
            2,
            conflict.into(),
        ),
        (
            &["pin-toolkit", "github-actions"],
            &[],
            2,
            "pin-toolkit: plugin github-actions not in this build\n".into(),
        ),
        // PR-L6: env ONLY/SKIP are ignored in subcommand/alias mode ...
        (
            &["pin-toolkit", "gitlab-ci", "--dry-run"],
            &[("PIN_TOOLKIT_SKIP", "gitlab-ci")],
            0,
            own.into(),
        ),
        (
            &["pin-ci"],
            &[("PIN_TOOLKIT_ONLY", "github-actions")],
            0,
            own.into(),
        ),
        // ... and apply without one.
        (
            &["pin-toolkit"],
            &[("PIN_TOOLKIT_ONLY", "github-actions")],
            2,
            "pin-toolkit: plugin github-actions not in this build\n".into(),
        ),
    ];
    for (argv, vars, code, stderr) in rows {
        let out = run_in(&root, argv, vars).await;
        assert_eq!(
            (out.code, no_summary(&out.stderr).as_str()),
            (code, stderr.as_str()),
            "{argv:?} {vars:?}"
        );
        if code == 2 {
            assert_eq!(out.stdout, "", "{argv:?}");
        } else {
            assert!(
                out.stdout.starts_with(".gitlab-ci.yml:1  ")
                    && out.stdout.contains(
                        "skipped ($CI_REGISTRY_IMAGE cannot be computed here \
                         (own registry path unknown (no origin remote)))",
                    ),
                "{argv:?} {vars:?}: gitlab-ci ran: {}",
                out.stdout
            );
        }
    }
    let eff = load_in(
        &root,
        &root,
        &["pin-toolkit"],
        &[("PIN_TOOLKIT_SKIP", "gitlab-ci")],
    )
    .unwrap();
    assert_eq!(
        enable(&eff, &Mode::Plugin("gitlab-ci")).unwrap().ids(),
        ["gitlab-ci"]
    );
    assert_eq!(enable(&eff, &Mode::All).unwrap().ids(), helm_ids());
}

#[tokio::test]
async fn not_built_plugin_in_config_is_a_notice() {
    let root = repo("enable-notice");
    let notice = "pin-toolkit: warning: skipped (plugin github-actions not in this build)\n";
    for (table, count) in [
        ("run = true\n", 1),
        (
            "[[pin.rules]]\nwhat = \"github-actions:action\"\nstyle = \"off\"\n",
            1,
        ),
        ("run = false\n", 0),
    ] {
        write(
            &root,
            ".pin-toolkit.toml",
            &format!("version = 1\n[plugins.github-actions]\n{table}"),
        );
        let out = run_in(&root, &["pin-toolkit"], &[]).await;
        assert_eq!(out.code, 0, "{table}: {}", out.stderr);
        assert_eq!(
            out.stderr.matches(notice).count(),
            count,
            "{table}: {}",
            out.stderr
        );
        assert_eq!(
            no_summary(&out.stderr).len(),
            notice.len() * count,
            "{table}: {}",
            out.stderr
        );
    }
}

#[cfg(not(feature = "gitlab-ci"))]
#[tokio::test]
async fn gitlab_ci_subcommand_not_in_build() {
    let root = repo("enable-nodefault");
    let out = run_in(&root, &["pin-toolkit", "gitlab-ci"], &[]).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: plugin gitlab-ci not in this build\n"
    );
    assert_eq!(out.stdout, "");
}

// ---- the global layer (M5e', spec §7.1) ----------------------------------

/// `<root>/xdg/pin-toolkit/config.toml` written, `$XDG_CONFIG_HOME` value.
fn global_file(root: &Path, text: &str) -> String {
    write(root, "xdg/pin-toolkit/config.toml", text);
    root.join("xdg").to_str().unwrap().to_string()
}

#[test]
fn global_precedence_global_repo_env_cli() {
    let root = repo("global-precedence");
    let xdg = global_file(
        &root,
        "version = 1\njson = true\nconcurrency = 2\n\
         [hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"EXAMPLE_TOKEN\"\n",
    );
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = true\n",
    );
    let load = |argv: &[&str], extra: &[(&str, &str)]| {
        let mut vars = vec![("XDG_CONFIG_HOME", xdg.as_str())];
        vars.extend_from_slice(extra);
        load_in(&root, &root, argv, &vars).unwrap()
    };

    let none = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap();
    assert_eq!((none.concurrency, none.json), (4, false), "no global file");
    assert!(none.hosts.is_empty() && none.update.enabled);

    // No key is allowed in both files (a repo `concurrency`/`hosts` is exit
    // 2), so global < repo is pinned by the fold test; here both apply.
    let e = load(&["pin-toolkit"], &[]);
    assert_eq!((e.concurrency, e.json), (2, true), "global over defaults");
    assert!(e.update.enabled, "the repo layer applies on the global one");
    assert_eq!(
        e.hosts,
        BTreeMap::from([(
            "gitlab.example.com".to_string(),
            HostBinding::Gitlab {
                token_env: Some("EXAMPLE_TOKEN".into()),
                ca_file: None,
                registry: None,
                remote_reads: None,
                remote_read_paths: None,
            }
        )])
    );

    let env_over = [("PIN_TOOLKIT_CONCURRENCY", "3"), ("PIN_TOOLKIT_JSON", "0")];
    let e = load(&["pin-toolkit"], &env_over);
    assert_eq!((e.concurrency, e.json), (3, false), "env over global");
    let e = load(&["pin-toolkit", "--concurrency", "4"], &env_over);
    assert_eq!(e.concurrency, 4, "CLI over env over global");
}

/// M1.T4: `walk.gitignore` folds global < repo < env < CLI; `[walk]` takes
/// no other key.
/// M5b: `image-paths` concatenates repo then CLI, de-duplicated in order.
#[test]
fn image_paths_repo_and_cli_append() {
    let root = repo("layers-image-paths");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nimage-paths = [\"a.b\"]\n",
    );
    let paths = |argv: &[&str]| {
        load_in(&root, &root, argv, &[])
            .unwrap()
            .plugins
            .get("gitlab-ci")
            .map(|p| p.image_paths.clone())
            .unwrap_or_default()
    };
    assert_eq!(paths(&["pin-toolkit"]), ["a.b"], "repo only");
    assert_eq!(
        paths(&["pin-toolkit", "--image-path", "c.*"]),
        ["a.b", "c.*"],
        "CLI appended"
    );
    assert_eq!(
        paths(&["pin-toolkit", "--image-path", "a.b", "--image-path", "c.*"]),
        ["a.b", "c.*"],
        "repeating a.b is de-duplicated"
    );
}

/// M5b: an invalid path is fatal, from the repo file or from the CLI.
#[test]
fn image_paths_invalid_is_fatal() {
    let root = repo("layers-image-paths-bad");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nimage-paths = [\"a..b\"]\n",
    );
    let err = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap_err();
    assert!(
        err.0
            .contains("plugins.gitlab-ci.image-paths: invalid path at index 0: empty segment"),
        "{err}"
    );
    write(&root, ".pin-toolkit.toml", "version = 1\n");
    let err = load_in(&root, &root, &["pin-toolkit", "--image-path", "im*ge"], &[]).unwrap_err();
    assert!(err.0.contains(r#""*" must be a whole segment"#), "{err}");
}

#[test]
fn walk_gitignore_layers() {
    let root = repo("layers-walk-gitignore");
    let xdg = global_file(&root, "version = 1\n[walk]\ngitignore = false\n");
    let gitignore = |argv: &[&str], extra: &[(&str, &str)]| {
        let mut vars = vec![("XDG_CONFIG_HOME", xdg.as_str())];
        vars.extend_from_slice(extra);
        load_in(&root, &root, argv, &vars).unwrap().gitignore
    };
    assert!(!gitignore(&["pin-toolkit"], &[]), "global false");

    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\ngitignore = true\n",
    );
    assert!(
        gitignore(&["pin-toolkit"], &[]),
        "repo true over global false"
    );
    let env_off = [("PIN_TOOLKIT_GITIGNORE", "false")];
    assert!(
        !gitignore(&["pin-toolkit"], &env_off),
        "env false over repo true"
    );
    assert!(
        !gitignore(&["pin-toolkit", "--no-gitignore"], &[]),
        "CLI false"
    );

    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[walk]\nother = 1\n",
    );
    let err = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap_err();
    assert!(err.0.contains("unknown field `other`"), "{err}");
    let xdg_other = global_file(&root, "version = 1\n[walk]\nother = 1\n");
    let vars = [("XDG_CONFIG_HOME", xdg_other.as_str())];
    let err = load_in(&root, &root, &["pin-toolkit"], &vars).unwrap_err();
    assert!(err.0.contains("unknown field `other`"), "{err}");
}

#[test]
fn global_no_config_skips_global_and_repo() {
    let root = repo("global-no-config");
    let xdg = global_file(&root, "version = 2\n");
    write(&root, ".pin-toolkit.toml", "version = 2\n");
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    assert_eq!(
        load_in(&root, &root, &["pin-toolkit", "--no-config"], &vars),
        Ok(Effective::fold(&[]))
    );
    assert_eq!(
        load_in(
            &root,
            &root,
            &["pin-toolkit", "--no-config", "--config", "missing.toml"],
            &vars
        ),
        Ok(Effective::fold(&[])),
        "--no-config wins over --config"
    );
    // Without it the global file is read first, so its error comes first.
    assert_eq!(
        load_in(&root, &root, &["pin-toolkit"], &vars),
        Err(Fatal(
            "xdg/pin-toolkit/config.toml: unsupported version (expected 1)".into()
        ))
    );

    let xdg = global_file(&root, "version = 1\nconcurrency = 2\n");
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let eff = load_in(&root, &root, &["pin-toolkit", "--no-config"], &vars).unwrap();
    assert_eq!(eff.concurrency, 4, "a valid global file is skipped too");
}

#[test]
fn global_config_flag_keeps_global() {
    let root = repo("global-config-flag");
    let xdg = global_file(&root, "version = 1\nconcurrency = 2\n");
    let days = |n: u32| format!("version = 1\n[pin]\nmin-age-days = {n}\n");
    write(&root, ".pin-toolkit.toml", &days(1));
    write(&root, "env.toml", &days(2));
    write(&root, "other.toml", &days(3));
    let load = |argv: &[&str], extra: &[(&str, &str)]| {
        let mut vars = vec![("XDG_CONFIG_HOME", xdg.as_str())];
        vars.extend_from_slice(extra);
        let e = load_in(&root, &root, argv, &vars).unwrap();
        (e.update.min_age_days, e.concurrency)
    };
    assert_eq!(load(&["pin-toolkit"], &[]), (1, 2), "root file + global");
    assert_eq!(
        load(&["pin-toolkit", "--config", "other.toml"], &[]),
        (3, 2),
        "--config replaces the repo file only"
    );
    assert_eq!(
        load(&["pin-toolkit"], &[("PIN_TOOLKIT_CONFIG", "env.toml")]),
        (2, 2),
        "PIN_TOOLKIT_CONFIG replaces the repo file only"
    );
    assert_eq!(
        load_in(
            &root,
            &root,
            &["pin-toolkit", "--config", "missing.toml"],
            &[("XDG_CONFIG_HOME", xdg.as_str())]
        ),
        Err(Fatal("config file not found: missing.toml".into())),
        "a given repo file must exist, whatever the global file says"
    );
}

#[test]
fn global_file_discovery() {
    let root = repo("global-discovery");
    let abs = |rel: &str| root.join(rel).to_str().unwrap().to_string();
    let concurrency = |vars: &[(&str, &str)]| {
        load_in(&root, &root, &["pin-toolkit"], vars)
            .unwrap()
            .concurrency
    };
    let (xdg, home) = (abs("xdg"), abs("home"));

    // Missing file = no layer (not an error), whichever variable names it.
    assert_eq!(concurrency(&[("XDG_CONFIG_HOME", &xdg)]), 4);
    assert_eq!(concurrency(&[("HOME", &home)]), 4);
    assert_eq!(concurrency(&[]), 4, "neither variable set");

    write(
        &root,
        "home/.config/pin-toolkit/config.toml",
        "version = 1\nconcurrency = 5\n",
    );
    assert_eq!(concurrency(&[("HOME", &home)]), 5, "$HOME/.config");
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\nconcurrency = 6\n",
    );
    let both = [("XDG_CONFIG_HOME", xdg.as_str()), ("HOME", home.as_str())];
    assert_eq!(concurrency(&both), 6, "$XDG_CONFIG_HOME over $HOME");
    let empty = [("XDG_CONFIG_HOME", ""), ("HOME", home.as_str())];
    assert_eq!(concurrency(&empty), 5, "empty XDG_CONFIG_HOME ignored");
    let relative = [("XDG_CONFIG_HOME", "xdg"), ("HOME", home.as_str())];
    assert_eq!(
        concurrency(&relative),
        5,
        "relative XDG_CONFIG_HOME ignored"
    );
}

#[tokio::test]
async fn global_bad_file_exits_2_naming_path() {
    let root = repo("global-bad");
    let xdg = global_file(&root, "version = 2\n");
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = run_in(&root, &["pin-toolkit"], &vars).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: xdg/pin-toolkit/config.toml: unsupported version (expected 1)\n"
    );
    assert_eq!(out.stdout, "");
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        "image: alpine:3.20\n",
        "nothing is rewritten"
    );
    let out = run_in(&root, &["pin-toolkit", "plugins"], &vars).await;
    assert_eq!(
        (out.code, out.stdout.as_str()),
        (2, ""),
        "plugins loads the config too"
    );

    // Named relative to the cwd, like the repo file (review-2 N1).
    std::fs::create_dir_all(root.join("ci/deep")).unwrap();
    assert_eq!(
        load_in(&root, &root.join("ci/deep"), &["pin-toolkit"], &vars),
        Err(Fatal(
            "../../xdg/pin-toolkit/config.toml: unsupported version (expected 1)".into()
        ))
    );

    // Unreadable (a directory in its place): the io error, with the path.
    std::fs::remove_file(root.join("xdg/pin-toolkit/config.toml")).unwrap();
    std::fs::create_dir(root.join("xdg/pin-toolkit/config.toml")).unwrap();
    let err = load_in(&root, &root, &["pin-toolkit"], &vars).expect_err("unreadable global file");
    assert!(
        err.0.starts_with("xdg/pin-toolkit/config.toml: ") && !err.0.contains("not found"),
        "{}",
        err.0
    );
}

/// O4, D109: the global `gitlab-host` is the user's own explicit setting and
/// beats the ambient `GITLAB_URI` (precedence cli > env > global >
/// `GITLAB_URI` > `CI_SERVER_HOST` > gitlab.com).
#[tokio::test]
async fn gitlab_host_file_beats_gitlab_uri() {
    let root = repo("global-gitlab-host");
    let xdg = global_file(&root, "version = 1\ngitlab-host = \"g.example\"\n");
    let host_line = |out: &pin_toolkit::Output| {
        out.stdout
            .lines()
            .find(|l| l.starts_with("gitlab-host = "))
            .map(String::from)
    };
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("GITLAB_URI", "https://other.example"),
    ];
    let out = run_in(&root, &["pin-toolkit", "config", "show", "--origin"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert_eq!(
        host_line(&out).as_deref(),
        Some("gitlab-host = \"g.example\"  # global")
    );
    let mut env_over = vars.to_vec();
    env_over.push(("PIN_TOOLKIT_GITLAB_HOST", "e.example"));
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "show", "--origin"],
        &env_over,
    )
    .await;
    assert_eq!(
        host_line(&out).as_deref(),
        Some("gitlab-host = \"e.example\"  # env"),
        "env over global"
    );
}

/// Decision 20 (security review M1): in a CI job (`CI_SERVER_HOST` set)
/// the global file's `gitlab-host` is ignored, so the job's `GITLAB_TOKEN`
/// stays on the CI instance; a host that differs from the winner is named
/// in one warning. `PIN_TOOLKIT_GITLAB_HOST`/`--gitlab-host` still win.
#[tokio::test]
async fn gitlab_host_global_ignored_in_ci() {
    let root = repo("global-gitlab-host-ci");
    let xdg = global_file(&root, "version = 1\ngitlab-host = \"gitlab.com\"\n");
    let host_line = |out: &pin_toolkit::Output| {
        out.stdout
            .lines()
            .find(|l| l.starts_with("gitlab-host = "))
            .map(String::from)
    };
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let warning = |winner: &str| {
        format!(
            "pin-toolkit: warning: CI_SERVER_HOST is set: ignoring gitlab-host gitlab.com \
             from the global config; the primary GitLab host is {winner}\n"
        )
    };
    let ci = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("CI_SERVER_HOST", "gitlab.company.example"),
    ];
    let out = run_in(&root, &show, &ci).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        host_line(&out).as_deref(),
        Some("gitlab-host = \"gitlab.company.example\"  # env")
    );
    assert_eq!(out.stderr, warning("gitlab.company.example"));
    let out = run_in(&root, &["pin-toolkit", "--dry-run"], &ci).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains(&warning("gitlab.company.example")),
        "{}",
        out.stderr
    );
    // The env (or a flag) is explicit for this run and still wins.
    let mut env_over = ci.to_vec();
    env_over.push(("PIN_TOOLKIT_GITLAB_HOST", "e.example"));
    let out = run_in(&root, &show, &env_over).await;
    assert_eq!(
        host_line(&out).as_deref(),
        Some("gitlab-host = \"e.example\"  # env")
    );
    assert_eq!(out.stderr, warning("e.example"));
    // The same host as the winner: nothing to warn about.
    let same = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("CI_SERVER_HOST", "GitLab.com"),
    ];
    let out = run_in(&root, &show, &same).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    // Outside CI the file still beats the default.
    let out = run_in(&root, &show, &ci[..1]).await;
    assert_eq!(
        host_line(&out).as_deref(),
        Some("gitlab-host = \"gitlab.com\"  # global")
    );
}

/// Plan-review M5, D124 (orchestrator decisions 12/14): a token pasted
/// under a typo'd `*-env` key or as the value of a typed key never reaches
/// stderr (CI logs); the error names the key and the position.
#[tokio::test]
async fn global_toml_error_hides_a_pasted_token() {
    const S: &str = "ghp_0123456789abcdef";
    let rows = [
        (
            format!("version = 1\n[hosts.\"h.example\"]\nkind = \"gitlab\"\ntoken_env = \"{S}\"\n"),
            "unknown field `token_env`",
        ),
        (
            format!("version = 1\nconcurrency = \"{S}\"\n"),
            "invalid type: string, expected u64",
        ),
    ];
    for (i, (text, want)) in rows.iter().enumerate() {
        let root = repo(&format!("global-pasted-token-{i}"));
        let xdg = global_file(&root, text);
        let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
        let out = run_in(&root, &["pin-toolkit", "--dry-run"], &vars).await;
        assert_eq!(out.code, 2, "{text}");
        assert!(
            out.stderr
                .starts_with("pin-toolkit: xdg/pin-toolkit/config.toml: "),
            "{}",
            out.stderr
        );
        assert!(out.stderr.contains(want), "{}", out.stderr);
        assert!(!out.stderr.contains(S), "{}", out.stderr);
        assert!(!out.stdout.contains(S), "{}", out.stdout);
    }
}

/// Decision 12/14: the same for the repository file.
#[tokio::test]
async fn repo_toml_error_hides_a_pasted_token() {
    const S: &str = "ghp_0123456789abcdef";
    let rows = [
        (
            format!("version = 1\n[pin]\ntoken_env = \"{S}\"\n"),
            "unknown field `token_env`",
        ),
        (
            format!("version = 1\n[pin]\nmin-age-days = \"{S}\"\n"),
            "invalid type: string, expected u32",
        ),
    ];
    for (i, (text, want)) in rows.iter().enumerate() {
        let root = repo(&format!("repo-pasted-token-{i}"));
        write(&root, ".pin-toolkit.toml", text);
        let out = run_in(&root, &["pin-toolkit", "--dry-run"], &[]).await;
        assert_eq!(out.code, 2, "{text}");
        assert!(
            out.stderr.starts_with("pin-toolkit: .pin-toolkit.toml: "),
            "{}",
            out.stderr
        );
        assert!(out.stderr.contains(want), "{}", out.stderr);
        assert!(!out.stderr.contains(S), "{}", out.stderr);
        assert!(!out.stdout.contains(S), "{}", out.stdout);
    }
}

/// Decision 17 (K.T10c): a value rejected after parsing (a gitlab-hosts
/// entry, a moved-tags rule regex, a files glob, an image path, the CLI
/// host and image path) never reaches stderr either; the error names the
/// key (and the entry index) and what was expected.
#[tokio::test]
async fn value_errors_hide_a_pasted_token() {
    const S: &str = "ghp_0123456789abcdef";
    let repo_rows = [
        (
            format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"g.example\", \"{S}\"]\n"),
            "plugins.gitlab-ci.gitlab-hosts[1]: invalid GitLab host (expected name[:port])",
        ),
        (
            format!(
                "version = 1\n[moved-tags]\nrules = [{{ match = \"{S}(\", action = \"warn\" }}]\n"
            ),
            "moved-tags.rules[0].match: invalid regex: unclosed group",
        ),
        (
            format!("version = 1\n[plugins.helm]\nfiles = [\"{S}[\"]\n"),
            "invalid glob in plugins.helm.files: ",
        ),
        (
            format!("version = 1\n[plugins.gitlab-ci]\nimage-paths = [\"a\", \"{S}..x\"]\n"),
            "plugins.gitlab-ci.image-paths: invalid path at index 1: empty segment",
        ),
    ];
    for (i, (text, want)) in repo_rows.iter().enumerate() {
        let root = repo(&format!("value-pasted-token-{i}"));
        write(&root, ".pin-toolkit.toml", text);
        let out = run_in(&root, &["pin-toolkit", "--dry-run"], &[]).await;
        assert_eq!(out.code, 2, "{text}");
        assert!(
            out.stderr
                .starts_with(&format!("pin-toolkit: .pin-toolkit.toml: {want}")),
            "{}",
            out.stderr
        );
        assert!(!out.stderr.contains(S), "{}", out.stderr);
        assert!(!out.stdout.contains(S), "{}", out.stdout);
    }
    let bad_path = format!("{S}..x");
    let cli_rows = [
        (
            ["--gitlab-host", S],
            "pin-toolkit: --gitlab-host: invalid GitLab host (expected name[:port])\n",
        ),
        (
            ["--image-path", bad_path.as_str()],
            "pin-toolkit: --image-path: invalid path at index 0: empty segment\n",
        ),
    ];
    for (i, (args, want)) in cli_rows.iter().enumerate() {
        let root = repo(&format!("value-pasted-token-cli-{i}"));
        let mut argv = vec!["pin-toolkit", "--dry-run"];
        argv.extend(args);
        let out = run_in(&root, &argv, &[]).await;
        assert_eq!(out.code, 2, "{args:?}");
        assert_eq!(out.stderr, *want, "{args:?}");
        assert!(!out.stdout.contains(S), "{}", out.stdout);
    }
}

/// Decision 20 (security review L2): a control character in a key or a
/// string value of either file is fatal, in one stderr line that names
/// the key path (escaped), so it cannot forge a report line in a CI log.
#[tokio::test]
async fn file_control_characters_rejected() {
    // A TOML `\n` escape: the parsed string holds a line feed.
    const F: &str = "x\\n.gitlab-ci.yml:1 pinned";
    const P: &str = "x\\u{a}.gitlab-ci.yml:1 pinned";
    let repo_rows = [
        (
            format!("version = 1\n[plugins.helm.aliases]\n\"{F}\" = \"https://h.example\"\n"),
            format!("plugins.helm.aliases.\"{P}\""),
        ),
        (
            format!("version = 1\n[plugins.helm.aliases]\ns = \"https://h.example/{F}\"\n"),
            "plugins.helm.aliases.s".into(),
        ),
        (
            format!("version = 1\n[plugins.helm]\nfiles = [\"{F}\"]\n"),
            "plugins.helm.files[0]".into(),
        ),
        (
            format!(
                "version = 1\n[moved-tags]\nrules = [{{ match = \"{F}\", action = \"warn\" }}]\n"
            ),
            "moved-tags.rules[0].match".into(),
        ),
        (
            format!("version = 1\n[pin]\n\"{F}\" = 1\n"),
            format!("pin.\"{P}\""),
        ),
    ];
    for (i, (text, path)) in repo_rows.iter().enumerate() {
        let root = repo(&format!("file-control-{i}"));
        write(&root, ".pin-toolkit.toml", text);
        let out = run_in(&root, &["pin-toolkit", "--dry-run"], &[]).await;
        assert_eq!(out.code, 2, "{text}");
        let want =
            format!("pin-toolkit: .pin-toolkit.toml: {path}: control characters are not allowed\n");
        assert_eq!(out.stderr, want, "{text}");
    }
    let root = repo("file-control-global");
    let xdg = global_file(
        &root,
        &format!(
            "version = 1\n[hosts.\"h.example\"]\nkind = \"gitlab\"\ntoken-env = \"T\"\nca-file = \"/{F}\"\n"
        ),
    );
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit", "--dry-run"], &vars).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr,
        "pin-toolkit: xdg/pin-toolkit/config.toml: hosts.\"h.example\".ca-file: \
         control characters are not allowed\n"
    );
}

/// Decision 20 (security review L1): a numeric flag's value is never
/// echoed (clap would quote it); the message is the env family's, with the
/// registry bounds.
#[tokio::test]
async fn numeric_flags_hide_a_pasted_token() {
    const S: &str = "ghp_0123456789abcdef";
    let rows = [
        ("--concurrency", "1 to 256"),
        ("--min-age-days", "0 to 4294967295"),
        ("--tag-list-pages", "1 to 100000"),
        ("--tag-list-mib", "1 to 4096"),
        ("--response-mib", "1 to 4096"),
    ];
    let root = repo("numeric-flags-pasted-token");
    for (flag, range) in rows {
        let out = run_in(&root, &["pin-toolkit", "--dry-run", flag, S], &[]).await;
        assert_eq!(out.code, 2, "{flag}");
        assert_eq!(
            out.stderr,
            format!("pin-toolkit: {flag}: expected an integer from {range}\n"),
            "{flag}"
        );
        assert!(!out.stdout.contains(S), "{}", out.stdout);
    }
}

/// D142: `plugins.helm.values.tag-digest` is a repo key: `true` by
/// default (shown for a built helm), the repo file's `false` wins (shown
/// with its origin also without helm); the global file still has no
/// `[plugins]` table.
#[tokio::test]
async fn tag_digest_repo_overrides_default() {
    use pin_toolkit::enable::selection;
    use pin_toolkit::known::compiled_plugin;
    let root = repo("tag-digest-layers");
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let line = |out: &pin_toolkit::Output| {
        out.stdout
            .lines()
            .find(|l| l.starts_with("plugins.helm.values.tag-digest "))
            .map(String::from)
    };
    if let Some(helm) = compiled_plugin("helm") {
        let out = run_in(&root, &show, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(
            line(&out).as_deref(),
            Some("plugins.helm.values.tag-digest = true  # default")
        );
        let eff = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap();
        assert!(selection(&eff, helm).tag_digest);
    }
    let table = "version = 1\n[plugins.helm]\nvalues = { tag-digest = false }\n";
    write(&root, ".pin-toolkit.toml", table);
    let out = run_in(&root, &show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out).as_deref(),
        Some("plugins.helm.values.tag-digest = false  # repo")
    );
    let eff = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap();
    assert_eq!(
        eff.plugins.get("helm").and_then(|p| p.tag_digest),
        Some(false)
    );
    if let Some(helm) = compiled_plugin("helm") {
        assert!(!selection(&eff, helm).tag_digest);
    }
    let xdg = global_file(&root, table);
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    // V1d2a.T16: the global `[plugins]` table holds only
    // `gitlab-ci.strict-resolution`; a helm key there is still refused.
    assert!(
        out.stderr
            .contains("unknown field `helm`, expected `gitlab-ci`"),
        "{}",
        out.stderr
    );
}

/// The `config show --origin` line of `key` (`key = …`).
fn show_line(out: &pin_toolkit::Output, key: &str) -> Option<String> {
    let prefix = format!("{key} = ");
    out.stdout
        .lines()
        .find(|l| l.starts_with(&prefix))
        .map(String::from)
}

/// PT-C23 (guard, M-C.T15): `[moved-tags]` folds default < repo < env per
/// class, `[pin] release-age-releases` is a repo key, and the global file
/// refuses both tables.
#[tokio::test]
async fn moved_and_release_age_layers() {
    let root = repo("moved-release-age-layers");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[moved-tags]\nimage-exact = \"quiet\"\n\
         [pin]\nrelease-age-releases = false\n",
    );
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let vars = [("PIN_TOOLKIT_MOVED_TAGS_FLOATING", "block")];
    let out = run_in(&root, &show, &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let lines: Vec<Option<String>> = [
        "moved-tags.git-exact",
        "moved-tags.image-exact",
        "moved-tags.floating",
        "pin.release-age-releases",
    ]
    .iter()
    .map(|k| show_line(&out, k))
    .collect();
    assert_eq!(
        lines,
        [
            Some("moved-tags.git-exact = \"block\"  # default".to_string()),
            Some("moved-tags.image-exact = \"quiet\"  # repo".to_string()),
            Some("moved-tags.floating = \"block\"  # env".to_string()),
            Some("pin.release-age-releases = false  # repo".to_string()),
        ]
    );
    for table in [
        "version = 1\n[moved-tags]\nfloating = \"block\"\n",
        "version = 1\n[pin]\nrelease-age-releases = false\n",
    ] {
        let xdg = global_file(&root, table);
        let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    }
}

/// PT-C23 group half (P §8.6, §6.2): `[moved-tags]` and `[pin]
/// release-age-*` in a trusted group's file fold like a repository file's —
/// origin `group` — and the repository's key beats the group's per key,
/// env beats both (the global file still refuses the tables).
#[tokio::test]
async fn moved_and_release_age_layers_group() {
    let group = "version = 1\n[moved-tags]\ngit-exact = \"warn\"\nimage-exact = \"quiet\"\n\
                 [pin]\nmin-age-days = 7\nrelease-age-unknown = \"block\"\n\
                 release-age-releases = false\nrelease-age-undated = \"commit-date\"\n";
    let repo = "version = 1\n[moved-tags]\nimage-exact = \"block\"\n\
                [pin]\nrelease-age-unknown = \"allow\"\n";
    let keys = [
        "moved-tags.git-exact",
        "moved-tags.image-exact",
        "moved-tags.floating",
        "pin.min-age-days",
        "pin.release-age-unknown",
        "pin.release-age-releases",
        "pin.release-age-undated",
    ];
    let show = ["config", "show", "--origin"];
    let lines = |out: &pin_toolkit::Output| -> Vec<String> {
        keys.iter().map(|k| show_line(out, k).unwrap()).collect()
    };

    let (_d, a, vars) = group_world("moved-age-group", Some(group), None, "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        lines(&out),
        [
            "moved-tags.git-exact = \"warn\"  # group",
            "moved-tags.image-exact = \"quiet\"  # group",
            "moved-tags.floating = \"quiet\"  # default",
            "pin.min-age-days = 7  # group",
            "pin.release-age-unknown = \"block\"  # group",
            "pin.release-age-releases = false  # group",
            "pin.release-age-undated = \"commit-date\"  # group",
        ]
    );

    let (_d, a, mut vars) = group_world("moved-age-group-repo", Some(group), Some(repo), "");
    vars.push(("PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT".into(), "block".into()));
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let got = lines(&out);
    assert_eq!(got[0], "moved-tags.git-exact = \"block\"  # env");
    assert_eq!(got[1], "moved-tags.image-exact = \"block\"  # repo");
    assert_eq!(got[3], "pin.min-age-days = 7  # group");
    assert_eq!(got[4], "pin.release-age-unknown = \"allow\"  # repo");
    assert_eq!(got[5], "pin.release-age-releases = false  # group");
}

/// PT-C10 (guard, M-C.T17): the old `[update]` table is an unknown field,
/// with no hint.
#[tokio::test]
async fn old_keys_are_unknown() {
    let root = repo("old-update-keys");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[update]\nenabled = true\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert!(
        out.stderr.contains("unknown field `update`"),
        "{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("renamed") && !out.stderr.contains("[pin]"),
        "{}",
        out.stderr
    );
}

/// M-C.T33 (P §8.6, D159): the old kind switches are gone without a
/// hint of ours: `plugins.<id>.kinds` is an unknown field, `--kind` an
/// unexpected argument.
#[tokio::test]
async fn old_kind_keys_are_unknown() {
    let root = repo("old-kind-keys");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nkinds = { include = false }\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert!(
        out.stderr.contains("unknown field `kinds`"),
        "{}",
        out.stderr
    );
    let clean = repo("old-kind-flag");
    let flag = ["pin-toolkit", "--kind", "gitlab-ci:include=off"];
    let cli = run_in(&clean, &flag, &[]).await;
    assert_eq!((cli.code, cli.stdout.as_str()), (2, ""), "{}", cli.stderr);
    assert!(cli.stderr.contains("unexpected argument"), "{}", cli.stderr);
    // No rename hint of ours; clap's generic "similar argument" tip (for
    // any unknown flag) may name `--pin` (orchestrator decision, T33).
    assert!(
        !out.stderr.contains("--pin") && !out.stderr.contains("renamed"),
        "{}",
        out.stderr
    );
    assert!(!cli.stderr.contains("renamed"), "{}", cli.stderr);
}

/// `config show` over a repo file `text`: (exit code, stdout, stderr).
async fn show_with_repo(name: &str, text: &str) -> (u8, String, String) {
    let root = repo(name);
    write(&root, ".pin-toolkit.toml", text);
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    (out.code, out.stdout, out.stderr)
}

/// T40 M2 (D188 amended): `pin.rules[i]` is the i-th `[[pin.rules]]` entry
/// of the file wherever the precedence order puts it: `config show` lists
/// the rules in precedence order but names each by its file index, in the
/// origin comment; a rule written second that sorts first keeps index 1.
#[tokio::test]
async fn show_names_rules_by_file_index() {
    let text = "version = 1\n\
                [[pin.rules]]\nwhat = \"gitlab-ci:image\"\nwhose = \"third-party\"\nstyle = \"off\"\n\
                [[pin.rules]]\nwhose = \"own\"\nupdate = false\n";
    let root = repo("pin-rules-file-index");
    write(&root, ".pin-toolkit.toml", text);
    let args = [
        "pin-toolkit",
        "config",
        "show",
        "--origin",
        "--pin",
        "own=off",
    ];
    let out = run_in(&root, &args, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let line = out.stdout.lines().find(|l| l.starts_with("pin.rules = "));
    let want = "pin.rules = [{ whose = \"own\", update = false }, \
                { what = \"gitlab-ci:image\", whose = \"third-party\", style = \"off\" }, \
                { whose = \"own\", style = \"off\" }]  # repo pin.rules[1], repo pin.rules[0], cli";
    assert_eq!(line, Some(want), "{}", out.stdout);
}

/// M-C.T18 (P §8.1, F.12, D202): each invalid `[[pin.rules]]` entry is
/// a repo-file error naming its index, never a value.
#[tokio::test]
async fn pin_rules_errors() {
    const KNOWN: &str = "(known: gitlab-ci, helm, github-actions)";
    let rows = [
        (
            "[[pin.rules]]\nwhat = \"helm\"\nstyle = \"off\"\n\
             [[pin.rules]]\nwhere = \"input-default\"\nstyle = \"off\"\n",
            "pin.rules[1].where: `input-default` is reserved for a later version".to_string(),
        ),
        (
            "[[pin.rules]]\nwhere = \"recipe\"\nstyle = \"off\"\n",
            "pin.rules[0].where: `recipe` is reserved for a later version".to_string(),
        ),
        (
            "[[pin.rules]]\nstyle = \"off\"\n",
            "pin.rules[0] has no selector; settings for every reference go in [pin]".to_string(),
        ),
        (
            "[[pin.rules]]\nwhat = \"gitlab-ci\"\n",
            "pin.rules[0] sets nothing".to_string(),
        ),
        (
            "[[pin.rules]]\nwhat = \"nope\"\nstyle = \"off\"\n",
            format!("pin.rules[0].what: unknown plugin `nope` {KNOWN}"),
        ),
        (
            "[[pin.rules]]\nwhat = \"glpat-0123456789abcdefghij\"\nstyle = \"off\"\n",
            format!("pin.rules[0].what: unknown plugin {KNOWN}"),
        ),
        (
            "[[pin.rules]]\nwhat = \"gitlab-ci:nokind\"\nstyle = \"off\"\n",
            "pin.rules[0].what: unknown kind `nokind` for plugin `gitlab-ci`".to_string(),
        ),
    ];
    for (i, (rules, msg)) in rows.iter().enumerate() {
        let text = format!("version = 1\n{rules}");
        let got = show_with_repo(&format!("pin-rules-errors-{i}"), &text).await;
        let want = format!("pin-toolkit: .pin-toolkit.toml: {msg}\n");
        assert_eq!(got, (2, String::new(), want), "{text}");
    }
    // Unknown values and fields: serde's strict error, without the value.
    for (rules, msg) in [
        (
            "where = \"nowhere\"\nstyle = \"off\"\n",
            "unknown variant, expected",
        ),
        (
            "whose = \"mine\"\nstyle = \"off\"\n",
            "unknown variant, expected",
        ),
        (
            "what = \"helm\"\nstyle = \"version\"\n",
            "unknown variant, expected",
        ),
        (
            "what = \"helm\"\nenabled = true\n",
            "unknown field `enabled`",
        ),
    ] {
        let text = format!("version = 1\n[[pin.rules]]\n{rules}");
        let (code, stdout, stderr) = show_with_repo("pin-rules-serde", &text).await;
        assert_eq!((code, stdout.as_str()), (2, ""), "{text}");
        assert!(stderr.contains(msg), "{text}: {stderr}");
        for value in ["nowhere", "mine", "version"] {
            assert!(!stderr.contains(value), "{text}: {stderr}");
        }
    }
}

/// PT-C11 (D186): `where = "input-default"` and `"recipe"` are reserved
/// for a later version: a repo-file error, not a silent no-match.
#[tokio::test]
async fn reserved_where() {
    for word in ["input-default", "recipe"] {
        let text = format!(
            "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci\"\nwhere = \"{word}\"\nstyle = \"off\"\n"
        );
        let got = show_with_repo(&format!("reserved-where-{word}"), &text).await;
        let want = format!(
            "pin-toolkit: .pin-toolkit.toml: pin.rules[0].where: `{word}` is reserved for a later version\n"
        );
        assert_eq!(got, (2, String::new(), want));
    }
}

/// PT-C23 (guard, M-C.T15): the old `[release_age]` table is an unknown
/// field, with no rename hint.
#[tokio::test]
async fn old_release_age_keys_are_unknown() {
    let root = repo("old-release-age-keys");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[release_age]\nreleases = false\nundated = \"commit-date\"\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(
        out.stderr.contains("unknown field `release_age`"),
        "{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("renamed") && !out.stderr.contains("[pin]"),
        "{}",
        out.stderr
    );
}

/// PT-C20 (config, M-C.T21, D202): `pin.own` is a repo list of registry
/// prefixes; a whole public registry or an invalid entry is a repo-file
/// error naming the index (and the matched public constant), never the
/// value; the global file has no `[pin]` (guard).
#[tokio::test]
async fn pin_own_config() {
    let root = repo("pin-own-config");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nown = [\"registry.example.com/team\"]\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show", "--origin"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        show_line(&out, "pin.own").as_deref(),
        Some("pin.own = [\"registry.example.com/team\"]  # repo")
    );
    let public = "would trust a whole public registry";
    let rows = [
        (
            "[\"docker.io\"]",
            format!("pin.own[0] {public} (docker.io); name a path (e.g. docker.io/myorg)"),
        ),
        (
            "[\"registry.example.com/team\", \"eu.gcr.io\"]",
            format!("pin.own[1] {public} (*.gcr.io); name a path (e.g. eu.gcr.io/myorg)"),
        ),
        (
            "[\"https://x.example\"]",
            "pin.own[0]: invalid entry (expected host[:port][/path])".to_string(),
        ),
    ];
    for (i, (own, msg)) in rows.iter().enumerate() {
        let text = format!("version = 1\n[pin]\nown = {own}\n");
        let got = show_with_repo(&format!("pin-own-errors-{i}"), &text).await;
        let want = format!("pin-toolkit: .pin-toolkit.toml: {msg}\n");
        assert_eq!(got, (2, String::new(), want), "{text}");
    }
    let xdg = global_file(
        &root,
        "version = 1\n[pin]\nown = [\"registry.example.com/team\"]\n",
    );
    let show = ["pin-toolkit", "config", "show"];
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert!(out.stderr.contains("unknown field `pin`"), "{}", out.stderr);
}

/// PT-C20 group half (P §6.2, D202): `pin.own` in a trusted group's file
/// applies (origin `group`) and a repository's own list replaces it; the
/// group file's entries are checked like a repository's (a whole public
/// registry is an error naming the index, never the value).
#[tokio::test]
async fn pin_own_config_group() {
    let show = ["config", "show", "--origin"];
    let own = |v: &str| format!("version = 1\n[pin]\nown = {v}\n");
    let (_d, a, vars) = group_world(
        "pin-own-group",
        Some(&own("[\"registry.example.com/team\"]")),
        None,
        "",
    );
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        show_line(&out, "pin.own").as_deref(),
        Some("pin.own = [\"registry.example.com/team\"]  # group")
    );

    let (_d, a, vars) = group_world(
        "pin-own-group-repo",
        Some(&own("[\"registry.example.com/team\"]")),
        Some(&own("[\"other.example.com/mine\"]")),
        "",
    );
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        show_line(&out, "pin.own").as_deref(),
        Some("pin.own = [\"other.example.com/mine\"]  # repo"),
        "the repository replaces the group's list"
    );

    let (_d, a, vars) = group_world(
        "pin-own-group-public",
        Some(&own("[\"docker.io\"]")),
        None,
        "",
    );
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    let want = "pin.own[0] would trust a whole public registry (docker.io); name a path \
                (e.g. docker.io/myorg)";
    assert!(out.stderr.contains(want), "{}", out.stderr);
}

/// PT-C19 (P §11.2, M-C.T22): `trusted-registries` concatenates global,
/// env and CLI entries in layer order; the origin names every layer.
#[tokio::test]
async fn trusted_registries_add() {
    let root = repo("trusted-registries-add");
    let xdg = global_file(&root, "version = 1\ntrusted-registries = [\"a.example\"]\n");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PIN_TOOLKIT_TRUSTED_REGISTRIES", "a2.example,b.example"),
    ];
    let argv = [
        "pin-toolkit",
        "config",
        "show",
        "--origin",
        "--trusted-registry",
        "c.example",
    ];
    let out = run_in(&root, &argv, &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        show_line(&out, "trusted-registries").as_deref(),
        Some(
            "trusted-registries = [\"a.example\", \"a2.example\", \"b.example\", \"c.example\"]  \
             # global+env+cli"
        )
    );
    let out = run_in(&repo("trusted-registries-none"), &argv[..4], &[]).await;
    assert_eq!(
        show_line(&out, "trusted-registries").as_deref(),
        Some("trusted-registries = []  # default")
    );
}

/// M-C.T22 (D199, D202): a bad `trusted-registries` entry is fatal in
/// every layer; the message names the key or flag and the index, never
/// the entry.
#[tokio::test]
async fn trusted_registries_errors() {
    let root = repo("trusted-registries-errors");
    let show = ["pin-toolkit", "config", "show"];
    let public =
        "would trust a whole public registry (docker.io); name a path (e.g. docker.io/myorg)";
    let xdg = global_file(&root, "version = 1\ntrusted-registries = [\"docker.io\"]\n");
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    let want = format!("/pin-toolkit/config.toml: trusted-registries[0] {public}\n");
    assert!(out.stderr.ends_with(&want), "{}", out.stderr);
    let bad = "https://x.example";
    let vars = [("PIN_TOOLKIT_TRUSTED_REGISTRIES", bad)];
    let out = run_in(&root, &show, &vars).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert_eq!(
        out.stderr,
        "pin-toolkit: PIN_TOOLKIT_TRUSTED_REGISTRIES[0]: invalid entry (expected host[:port][/path])\n"
    );
    for bad in [
        "https://u:glpat-0123456789abcdefghij@h.example",
        "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
    ] {
        let argv = ["pin-toolkit", "config", "show", "--trusted-registry", bad];
        let out = run_in(&root, &argv, &[]).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
        assert_eq!(
            out.stderr,
            "pin-toolkit: --trusted-registry[0]: invalid entry (expected host[:port][/path])\n"
        );
        assert!(!out.stderr.contains(bad), "{}", out.stderr);
    }
    let argv = [
        "pin-toolkit",
        "config",
        "show",
        "--trusted-registry",
        "registry.example.com/team",
        "--trusted-registry",
        "docker.io",
    ];
    let out = run_in(&root, &argv, &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert_eq!(
        out.stderr,
        format!("pin-toolkit: --trusted-registry[1] {public}\n")
    );
}

/// M-C.T23 (P §11.4, §11.6): `trust-gitlab-registry` is a global and env
/// key, off by default; a repository cannot set it.
#[tokio::test]
async fn trust_gitlab_registry_layers() {
    let root = repo("trust-gitlab-registry");
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let line = |out: &pin_toolkit::Output| show_line(out, "trust-gitlab-registry");
    let out = run_in(&root, &show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "trust-gitlab-registry = false  # default";
    assert_eq!(line(&out).as_deref(), Some(want));
    let env = [("PIN_TOOLKIT_TRUST_GITLAB_REGISTRY", "true")];
    let out = run_in(&root, &show, &env).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "trust-gitlab-registry = true  # env";
    assert_eq!(line(&out).as_deref(), Some(want));
    let xdg = global_file(&root, "version = 1\ntrust-gitlab-registry = true\n");
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "trust-gitlab-registry = true  # global";
    assert_eq!(line(&out).as_deref(), Some(want));
    let got = show_with_repo(
        "trust-gitlab-registry-repo",
        "version = 1\ntrust-gitlab-registry = true\n",
    )
    .await;
    let want = "pin-toolkit: .pin-toolkit.toml: `trust-gitlab-registry` is not allowed in a \
                repository config (a repository cannot mark destinations as trusted; \
                see README \"Trust\")\n";
    assert_eq!(got, (2, String::new(), want.to_string()));
}

/// M-C.T24 (PT-C22 config, P §9.9): `own-path-api` is off by default, in
/// a CI job too; global < repo < env < CLI.
#[tokio::test]
async fn remote_switch_layers() {
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let line = |out: &pin_toolkit::Output| show_line(out, "own-path-api");
    let root = repo("own-path-api-default");
    for vars in [&[][..], &[("CI", "true"), ("GITLAB_CI", "true")][..]] {
        let out = run_in(&root, &show, vars).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let want = "own-path-api = false  # default";
        assert_eq!(line(&out).as_deref(), Some(want), "{vars:?}");
    }
    let xdg = global_file(&root, "version = 1\nown-path-api = true\n");
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "own-path-api = true  # global";
    assert_eq!(line(&out).as_deref(), Some(want));
    let flag = [&show[..], &["--own-path-api"]].concat();
    let out = run_in(&root, &flag, &[]).await;
    assert_eq!(line(&out).as_deref(), Some("own-path-api = true  # cli"));
    let on = ("PIN_TOOLKIT_OWN_PATH_API", "true");
    let off = ("PIN_TOOLKIT_OWN_PATH_API", "false");
    let out = run_in(&root, &show, &[on]).await;
    assert_eq!(line(&out).as_deref(), Some("own-path-api = true  # env"));
    let root = repo("own-path-api-repo");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\nown-path-api = true\n",
    );
    let out = run_in(&root, &show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(line(&out).as_deref(), Some("own-path-api = true  # repo"));
    let out = run_in(&root, &show, &[off]).await;
    assert_eq!(line(&out).as_deref(), Some("own-path-api = false  # env"));
    let no = [&show[..], &["--no-own-path-api"]].concat();
    let out = run_in(&root, &no, &[on]).await;
    assert_eq!(line(&out).as_deref(), Some("own-path-api = false  # cli"));
    api_sources_layers(&show).await;
    check_upstream_layers(&show).await;
}

/// V1e1b.T11 (PT-C22, D481): `plugins.gitlab-ci.api-sources` layers like
/// `own-path-api`: default off in and outside CI; global, repo, env, flag;
/// env `false` beats a repository's `true`.
#[cfg(feature = "gitlab-ci")]
async fn api_sources_layers(show: &[&str]) {
    const KEY: &str = "plugins.gitlab-ci.api-sources";
    let line = |out: &pin_toolkit::Output| show_line(out, KEY);
    let want = |v: &str| Some(format!("{KEY} = {v}"));
    let root = repo("api-sources-default");
    for vars in [&[][..], &[("CI", "true"), ("GITLAB_CI", "true")][..]] {
        let out = run_in(&root, show, vars).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(line(&out), want("false  # default"), "{vars:?}");
    }
    let table = "version = 1\n[plugins.gitlab-ci]\napi-sources = true\n";
    let xdg = global_file(&root, table);
    let out = run_in(&root, show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(line(&out), want("true  # global"));
    let flag = [show, &["--api-sources"]].concat();
    let out = run_in(&root, &flag, &[]).await;
    assert_eq!(line(&out), want("true  # cli"));
    let on = ("PIN_TOOLKIT_API_SOURCES", "true");
    let off = ("PIN_TOOLKIT_API_SOURCES", "false");
    let out = run_in(&root, show, &[on]).await;
    assert_eq!(line(&out), want("true  # env"));
    let root = repo("api-sources-repo");
    write(&root, ".pin-toolkit.toml", table);
    let out = run_in(&root, show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(line(&out), want("true  # repo"));
    let out = run_in(&root, show, &[off]).await;
    assert_eq!(line(&out), want("false  # env"));
    let no = [show, &["--no-api-sources"]].concat();
    let out = run_in(&root, &no, &[on]).await;
    assert_eq!(line(&out), want("false  # cli"));
}

#[cfg(not(feature = "gitlab-ci"))]
async fn api_sources_layers(_: &[&str]) {}

/// V1e2b.T10 (PT-C22, D680): `plugins.gitlab-ci.check-upstream` layers like
/// `api-sources`: default off in and outside CI; global, repo, env, flag;
/// env `false` beats a repository's `true`.
#[cfg(feature = "gitlab-ci")]
async fn check_upstream_layers(show: &[&str]) {
    const KEY: &str = "plugins.gitlab-ci.check-upstream";
    let line = |out: &pin_toolkit::Output| show_line(out, KEY);
    let want = |v: &str| Some(format!("{KEY} = {v}"));
    let root = repo("check-upstream-default");
    for vars in [&[][..], &[("CI", "true"), ("GITLAB_CI", "true")][..]] {
        let out = run_in(&root, show, vars).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(line(&out), want("false  # default"), "{vars:?}");
    }
    let table = "version = 1\n[plugins.gitlab-ci]\ncheck-upstream = true\n";
    let xdg = global_file(&root, table);
    let out = run_in(&root, show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(line(&out), want("true  # global"));
    let flag = [show, &["--check-upstream"]].concat();
    let out = run_in(&root, &flag, &[]).await;
    assert_eq!(line(&out), want("true  # cli"));
    let on = ("PIN_TOOLKIT_CHECK_UPSTREAM", "true");
    let off = ("PIN_TOOLKIT_CHECK_UPSTREAM", "false");
    let out = run_in(&root, show, &[on]).await;
    assert_eq!(line(&out), want("true  # env"));
    let root = repo("check-upstream-repo");
    write(&root, ".pin-toolkit.toml", table);
    let out = run_in(&root, show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(line(&out), want("true  # repo"));
    let out = run_in(&root, show, &[off]).await;
    assert_eq!(line(&out), want("false  # env"));
    let no = [show, &["--no-check-upstream"]].concat();
    let out = run_in(&root, &no, &[on]).await;
    assert_eq!(line(&out), want("false  # cli"));
}

#[cfg(not(feature = "gitlab-ci"))]
async fn check_upstream_layers(_: &[&str]) {}

/// PT-C22 group half (P §6.2, §9.9, §9.10; D590): a remote switch set
/// `true` in a trusted group's file — `own-path-api`, and (with the plugin)
/// `plugins.gitlab-ci.api-includes`, `api-sources` and `check-upstream` — is
/// origin `group`;
/// the repository's `false` beats it, env beats both; and the remote-read
/// gate never sees a group layer: under `deny` the same switch in the
/// repository's own file is "not applied" with a warning, in the group's
/// no warning (T33 holds the gate side; here the layer facts).
#[tokio::test]
async fn remote_switch_layers_group() {
    let show = ["config", "show", "--origin"];
    #[cfg_attr(not(feature = "gitlab-ci"), allow(unused_mut))]
    let mut on = String::from("version = 1\nown-path-api = true\n");
    #[cfg(feature = "gitlab-ci")]
    on.push_str(
        "[plugins.gitlab-ci]\napi-includes = true\napi-sources = true\ncheck-upstream = true\n",
    );
    let mut keys = vec!["own-path-api"];
    if cfg!(feature = "gitlab-ci") {
        keys.extend([
            "plugins.gitlab-ci.api-includes",
            "plugins.gitlab-ci.api-sources",
            "plugins.gitlab-ci.check-upstream",
        ]);
    }
    let lines = |out: &pin_toolkit::Output| -> Vec<String> {
        keys.iter()
            .map(|k| show_line(out, k).unwrap_or_default())
            .collect()
    };
    let group_lines: Vec<String> = keys
        .iter()
        .map(|k| format!("{k} = true  # group"))
        .collect();

    let (_d, a, vars) = group_world("switch-group", Some(&on), None, "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(lines(&out), group_lines);

    #[cfg_attr(not(feature = "gitlab-ci"), allow(unused_mut))]
    let mut off = String::from("version = 1\nown-path-api = false\n");
    #[cfg(feature = "gitlab-ci")]
    off.push_str(
        "[plugins.gitlab-ci]\napi-includes = false\napi-sources = false\ncheck-upstream = false\n",
    );
    let (_d, a, mut vars) = group_world("switch-group-repo", Some(&on), Some(&off), "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let repo_lines: Vec<String> = keys
        .iter()
        .map(|k| format!("{k} = false  # repo"))
        .collect();
    assert_eq!(lines(&out), repo_lines, "the repository beats the group");
    vars.push(("PIN_TOOLKIT_OWN_PATH_API".into(), "true".into()));
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!(
        show_line(&out, "own-path-api").as_deref(),
        Some("own-path-api = true  # env")
    );
    switch_not_gated().await;
}

/// The gate side of [`remote_switch_layers_group`]: under `repo-remote-reads
/// = deny` a repository file's `own-path-api = true` is refused with a
/// warning; the same line in a trusted group's file is not gated.
#[cfg(feature = "gitlab-ci")]
async fn switch_not_gated() {
    let global = "gitlab-host = \"gitlab.example.com\"\n[repo-remote-reads]\nmode = \"deny\"\n";
    let file = "version = 1\nown-path-api = true\n[[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
    let gate_lines = |out: &pin_toolkit::Output| -> Vec<String> {
        (out.stderr.lines().filter(|l| l.contains(" turns on ")))
            .map(String::from)
            .collect()
    };
    let run = |name: &'static str, group: Option<&'static str>, repo_file: Option<&'static str>| async move {
        let (dir, a, vars) = group_world(name, group, repo_file, global);
        write(
            &a,
            ".gitlab-ci.yml",
            "image: registry.example.com/group/app/x:1.0\n",
        );
        support::origin(&a, "https://gitlab.example.com/group/app.git");
        let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let term = support::ScriptedTerminal::with(false, false, &[]);
        let out = support::run_term(&a, &["pin-toolkit", "--check"], &pairs, &term, |env| {
            let closed = "http://127.0.0.1:9".to_string();
            (env.base_urls.registry).insert("registry.example.com".into(), closed.clone());
            (env.base_urls.gitlab).insert("gitlab.example.com".into(), format!("{closed}/api/v4"));
        })
        .await;
        drop(dir);
        out
    };
    let out = run("switch-gate-control", None, Some(file)).await;
    let lines = gate_lines(&out);
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(lines[0].contains("turns on own-path-api"), "{}", out.stderr);
    assert!(lines[0].contains("not applied"), "{}", out.stderr);
    let out = run("switch-gate-group", Some(file), None).await;
    assert_eq!(gate_lines(&out), Vec::<String>::new(), "{}", out.stderr);
}

#[cfg(not(feature = "gitlab-ci"))]
async fn switch_not_gated() {}

/// M-C.T25a (P §9.11, D204): a `kind = "gitlab"` binding without
/// `token-env` loads, shows no token-env line and sends no token.
#[tokio::test]
async fn gitlab_host_without_token() {
    const A: &str = "gitlab.example.com";
    let root = repo("gitlab-host-without-token");
    let xdg = global_file(
        &root,
        &format!("version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\n"),
    );
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let hosts: Vec<&str> = out.stdout.lines().filter(|l| l.contains(A)).collect();
    assert_eq!(hosts, [format!("hosts.\"{A}\".kind = \"gitlab\"")]);
    sends_no_token(&root, &xdg, A).await;
}

/// M-C.T25a (D211, F.17): `[hosts]` keys `h` and `h:443` name one host
/// (port 443 is the default), in any case; another port is another host.
#[tokio::test]
async fn hosts_default_port_duplicate() {
    let root = repo("hosts-default-port-duplicate");
    let xdg = global_file(
        &root,
        "version = 1\n[hosts.\"r.example.com\"]\nkind = \"oci\"\nca-file = \"/ca.pem\"\n\
         [hosts.\"R.example.com:443\"]\nkind = \"oci\"\nca-file = \"/ca.pem\"\n",
    );
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &vars).await;
    let want = "pin-toolkit: xdg/pin-toolkit/config.toml: duplicate host in hosts: \
                `R.example.com:443` and `r.example.com` (port 443 is the default)\n";
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (2, "", want)
    );
    let xdg = global_file(
        &root,
        "version = 1\n[hosts.\"r.example.com\"]\nkind = \"oci\"\nca-file = \"/ca.pem\"\n\
         [hosts.\"r.example.com:8443\"]\nkind = \"oci\"\nca-file = \"/ca.pem\"\n",
    );
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "show"],
        &[("XDG_CONFIG_HOME", xdg.as_str())],
    )
    .await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    for host in ["r.example.com", "r.example.com:8443"] {
        let line = format!("hosts.\"{host}\".kind = \"oci\"");
        assert!(
            out.stdout.lines().any(|l| l == line),
            "{host}: {}",
            out.stdout
        );
    }
}

/// M-C.T25b (PT-C24 errors, D212): `[hosts.h] registry` is checked at
/// load (exit 2, stdout empty); a syntax error or a secret is never
/// echoed.
#[tokio::test]
async fn registry_key_rules() {
    const G: &str = "gitlab.example.com";
    let root = repo("registry-key-rules");
    let key = |h: &str| format!("hosts.\"{h}\".registry");
    let public = format!(
        "{} is a public registry (docker.io); the own registry path must be on your own registry",
        key(G)
    );
    let syntax = format!("{} must be host[:port]", key(G));
    let no_effect = |h: &str| {
        format!(
            "{} has no effect on gitlab.com (its registry is registry.gitlab.com, step 1)",
            key(h)
        )
    };
    let secret = format!("{}: this looks like a secret, not a registry host", key(G));
    let helm = "kind = \"helm-repo\"\nusername-env = \"U\"\npassword-env = \"P\"\n";
    let only = format!("{} is only for kind = \"gitlab\"", key(G));
    let rows = [
        (G, "kind = \"gitlab\"\n", "docker.io", public.clone()),
        (G, "kind = \"gitlab\"\n", "index.docker.io", public),
        (G, "kind = \"gitlab\"\n", "r.example.com/x", syntax.clone()),
        (G, "kind = \"gitlab\"\n", "https://r.example.com", syntax),
        (
            "GitLab.com",
            "kind = \"gitlab\"\n",
            "r.example.com",
            no_effect("GitLab.com"),
        ),
        (
            "gitlab.com:443",
            "kind = \"gitlab\"\n",
            "r.example.com",
            no_effect("gitlab.com:443"),
        ),
        (
            G,
            "kind = \"gitlab\"\n",
            "glpat-0123456789abcdefghij",
            secret,
        ),
        (G, helm, "registry.example.com", only),
    ];
    for (host, body, value, msg) in rows {
        let text = format!("version = 1\n[hosts.\"{host}\"]\n{body}registry = \"{value}\"\n");
        let xdg = global_file(&root, &text);
        let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
        let out = run_in(&root, &["pin-toolkit", "config", "show"], &vars).await;
        let want = format!("pin-toolkit: xdg/pin-toolkit/config.toml: {msg}\n");
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{text}");
        assert_eq!(out.stderr, want, "{text}");
        if !msg.contains("public") && !msg.contains("only for") {
            assert!(!out.stderr.contains(value), "{text}");
        }
    }
    // Guard: a repository cannot bind hosts (K's global-only text).
    let got = show_with_repo(
        "registry-key-repo",
        "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n\
         registry = \"registry.example.com\"\n",
    )
    .await;
    let want = "pin-toolkit: .pin-toolkit.toml: `hosts` is a global-only key; \
                it is not allowed in a repository config\n";
    assert_eq!(got, (2, String::new(), want.to_string()));
}

/// PT-C24 group half (P §6.3, D524): `[hosts]` is global-only, so a
/// binding with a `registry` key in a trusted group's file is the class
/// error for every project below it (exit 2, stdout empty), the same
/// whatever the value — a secret-looking one is never echoed.
#[tokio::test]
async fn registry_key_rules_group() {
    for (i, value) in [
        "registry.example.com",
        "docker.io",
        "glpat-0123456789abcdefghij",
    ]
    .into_iter()
    .enumerate()
    {
        let group = format!(
            "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nregistry = \"{value}\"\n"
        );
        let (_d, a, vars) = group_world(&format!("registry-key-group-{i}"), Some(&group), None, "");
        let out = run_vars(&a, &["config", "show"], &vars).await;
        assert_eq!(
            (out.code, out.stdout.as_str()),
            (2, ""),
            "{value}: {}",
            out.stderr
        );
        let want = ".pin-toolkit.toml: `hosts` is a global-only key; it is not allowed in a \
                    group config\n";
        assert!(out.stderr.ends_with(want), "{value}: {}", out.stderr);
        assert!(!out.stderr.contains(value), "{value}: {}", out.stderr);
    }
    // A group's own table without `[hosts]` still loads (the refusal is the key).
    let (_d, a, vars) = group_world("registry-key-group-ok", Some("version = 1\n"), None, "");
    let out = run_vars(&a, &["config", "show"], &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
}

/// M-C.T25b (P §11.2 step 2b): a gitlab binding with `registry` and no
/// token loads, shows the registry (no token-env line), sends no token.
#[tokio::test]
async fn gitlab_host_with_registry() {
    const A: &str = "gitlab.example.com";
    let root = repo("gitlab-host-with-registry");
    let xdg = global_file(
        &root,
        &format!(
            "version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\n\
             registry = \"registry.example.com:5050\"\n"
        ),
    );
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let hosts: Vec<&str> = out.stdout.lines().filter(|l| l.contains(A)).collect();
    assert_eq!(
        hosts,
        [
            format!("hosts.\"{A}\".kind = \"gitlab\""),
            format!("hosts.\"{A}\".registry = \"registry.example.com:5050\""),
        ]
    );
    sends_no_token(&root, &xdg, A).await;
}

/// M-C.T26 (P §9.11, D206): `[hosts.h] remote-reads` is global-only and
/// gitlab-only; `config show` prints it and the derived
/// `# remote-read-hosts` line with its origin label.
#[tokio::test]
async fn remote_reads_config() {
    const A: &str = "gitlab.example.com";
    // Guard: a repository cannot bind hosts (K's global-only text).
    let got = show_with_repo(
        "remote-reads-repo",
        &format!("version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\nremote-reads = true\n"),
    )
    .await;
    let want = "pin-toolkit: .pin-toolkit.toml: `hosts` is a global-only key; \
                it is not allowed in a repository config\n";
    assert_eq!(got, (2, String::new(), want.to_string()));
    let root = repo("remote-reads-config");
    let show = |text: &str, vars: &[(&'static str, &'static str)]| {
        show_origin(root.clone(), global_file(&root, text), vars.to_vec())
    };
    let oci = "version = 1\n[hosts.\"r.example.com\"]\nkind = \"oci\"\n\
               ca-file = \"/etc/ca.pem\"\nremote-reads = true\n";
    let out = show(oci, &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert_eq!(
        out.stderr,
        "pin-toolkit: xdg/pin-toolkit/config.toml: \
         hosts.\"r.example.com\".remote-reads is only for kind = \"gitlab\"\n"
    );
    let reads = "# remote-read-hosts";
    let none = show("version = 1\n", &[]).await;
    assert_eq!(
        show_line(&none, reads).as_deref(),
        Some("# remote-read-hosts = []  # default"),
        "primary gitlab.com: shared SaaS, not allowed"
    );
    let entry = format!("version = 1\n[hosts.\"{A}\"]\nkind = \"gitlab\"\nremote-reads = true\n");
    let global = show(&entry, &[]).await;
    assert_eq!((global.code, global.stderr.as_str()), (0, ""));
    assert_eq!(
        show_line(&global, &format!("hosts.\"{A}\".remote-reads")).as_deref(),
        Some("hosts.\"gitlab.example.com\".remote-reads = true  # global")
    );
    assert_eq!(
        show_line(&global, reads).as_deref(),
        Some("# remote-read-hosts = [\"gitlab.example.com\"]  # global")
    );
    let own = [("GITLAB_URI", "https://gitlab.example.org/")];
    assert_eq!(
        show_line(&show("version = 1\n", &own).await, reads).as_deref(),
        Some("# remote-read-hosts = [\"gitlab.example.org\"]  # primary")
    );
    assert_eq!(
        show_line(&show(&entry, &own).await, reads).as_deref(),
        Some(
            "# remote-read-hosts = [\"gitlab.example.com\", \"gitlab.example.org\"]  # primary+global"
        )
    );
}

/// M-C.T27 (P §9.11 rev 8.3, D203): `[hosts.h] remote-read-paths` is
/// validated at load without echoing a value, is global-only and
/// gitlab-only, and implies `remote-reads = true`.
#[tokio::test]
async fn remote_read_paths_config() {
    const G: &str = "gitlab.example.com";
    let root = repo("remote-read-paths-config");
    let key = format!("hosts.\"{G}\".remote-read-paths");
    let rows = [
        (
            "remote-read-paths = []\n",
            "[]",
            format!("{key} must not be empty"),
        ),
        (
            "remote-read-paths = [\"../x\"]\n",
            "../x",
            format!("{key}[0]: invalid path prefix"),
        ),
        (
            "remote-read-paths = [\"acme/\", \"https://gitlab.com/acme\"]\n",
            "https://gitlab.com/acme",
            format!("{key}[1]: invalid path prefix"),
        ),
        (
            "remote-reads = false\nremote-read-paths = [\"acme-team/\"]\n",
            "acme-team",
            format!("{key} needs remote-reads = true"),
        ),
    ];
    for (body, value, msg) in rows {
        let text = format!("version = 1\n[hosts.\"{G}\"]\nkind = \"gitlab\"\n{body}");
        let out = show_origin(root.clone(), global_file(&root, &text), vec![]).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{text}");
        let want = format!("pin-toolkit: xdg/pin-toolkit/config.toml: {msg}\n");
        assert_eq!(out.stderr, want, "{text}");
        assert!(!out.stderr.contains(value), "{text}");
    }
    // j: a repository cannot bind hosts (K's global-only text).
    let got = show_with_repo(
        "remote-read-paths-repo",
        "version = 1\n[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\n\
         remote-read-paths = [\"acme/\"]\n",
    )
    .await;
    let want = "pin-toolkit: .pin-toolkit.toml: `hosts` is a global-only key; \
                it is not allowed in a repository config\n";
    assert_eq!(got, (2, String::new(), want.to_string()));
    let oci = "version = 1\n[hosts.\"r.example.com\"]\nkind = \"oci\"\n\
               ca-file = \"/etc/ca.pem\"\nremote-read-paths = [\"acme/\"]\n";
    let out = show_origin(root.clone(), global_file(&root, oci), vec![]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert_eq!(
        out.stderr,
        "pin-toolkit: xdg/pin-toolkit/config.toml: \
         hosts.\"r.example.com\".remote-read-paths is only for kind = \"gitlab\"\n"
    );
    // m: the paths imply remote-reads = true, and config show says why.
    let com = "version = 1\n[hosts.\"gitlab.com\"]\nkind = \"gitlab\"\n\
               remote-read-paths = [\"acme/\"]\n";
    let out = show_origin(root.clone(), global_file(&root, com), vec![]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let hosts: Vec<&str> = out
        .stdout
        .lines()
        .filter(|l| l.starts_with("hosts.") || l.starts_with("# remote-read-hosts"))
        .collect();
    assert_eq!(
        hosts,
        [
            "# remote-read-hosts = [\"gitlab.com\"]  # global",
            "hosts.\"gitlab.com\".kind = \"gitlab\"  # global",
            "hosts.\"gitlab.com\".remote-reads = true  # global (remote-read-paths)",
            "hosts.\"gitlab.com\".remote-read-paths = [\"acme/\"]  # global",
        ]
    );
}

/// `config show --origin` in `root` with global config dir `xdg`.
async fn show_origin(
    root: PathBuf,
    xdg: String,
    vars: Vec<(&'static str, &'static str)>,
) -> pin_toolkit::Output {
    let mut all = vec![("XDG_CONFIG_HOME", xdg.as_str())];
    all.extend(vars);
    run_in(&root, &["pin-toolkit", "config", "show", "--origin"], &all).await
}

/// A run pins `component: {host}/g/q/c@main` (`gitlab-hosts = [host]`)
/// against a GitLab fake that refuses any `PRIVATE-TOKEN`: the binding of
/// `host` in `xdg` sends no token (`GITLAB_TOKEN` is the primary's).
#[cfg(feature = "gitlab-ci")]
async fn sends_no_token(root: &Path, xdg: &str, host: &str) {
    use support::run_tuned;
    use wiremock::matchers::{header_exists, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header_exists("PRIVATE-TOKEN"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let sha = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
    Mock::given(method("GET"))
        .and(path("/projects/g%2Fq/repository/branches/main"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"commit": {"id": sha}})),
        )
        .expect(1..)
        .mount(&server)
        .await;
    write(
        root,
        ".pin-toolkit.toml",
        &format!("version = 1\n[plugins.gitlab-ci]\ngitlab-hosts = [\"{host}\"]\n"),
    );
    write(
        root,
        ".gitlab-ci.yml",
        &format!("component: {host}/g/q/c@main\n"),
    );
    let bases = BTreeMap::from([(host.to_string(), server.uri())]);
    let vars = [("XDG_CONFIG_HOME", xdg), ("GITLAB_TOKEN", "pt")];
    let out = run_tuned(root, &["pin-toolkit"], &vars, |env| {
        env.base_urls.gitlab = bases;
    })
    .await;
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .ends_with("pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 0\n")
    );
}

#[cfg(not(feature = "gitlab-ci"))]
async fn sends_no_token(_: &Path, _: &str, _: &str) {}

/// PD25, PD62 (M-O.T16): `verbosity` is a global key and an env and CLI
/// key: the highest layer that sets it shows; `--debug` is never shown.
#[tokio::test]
async fn verbosity_layers() {
    let root = repo("verbosity-layers");
    let xdg = global_file(&root, "version = 1\nverbosity = \"quiet\"\n");
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let show = |argv: &'static [&'static str], extra: &'static [(&'static str, &'static str)]| {
        let xdg = xdg.clone();
        let root = root.clone();
        async move {
            let mut all = vec![("XDG_CONFIG_HOME", xdg.as_str())];
            all.extend_from_slice(extra);
            run_in(&root, argv, &all).await
        }
    };
    let out = show(&["pin-toolkit", "config", "show", "--origin"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        show_line(&out, "verbosity").as_deref(),
        Some("verbosity = \"quiet\"  # global")
    );
    let out = show(
        &["pin-toolkit", "config", "show", "--origin"],
        &[("PIN_TOOLKIT_VERBOSITY", "verbose")],
    )
    .await;
    assert_eq!(
        show_line(&out, "verbosity").as_deref(),
        Some("verbosity = \"verbose\"  # env")
    );
    let out = show(&["pin-toolkit", "-q", "config", "show", "--origin"], &[]).await;
    assert_eq!(
        show_line(&out, "verbosity").as_deref(),
        Some("verbosity = \"quiet\"  # cli")
    );
    let out = show(
        &["pin-toolkit", "--verbose", "config", "show", "--origin"],
        &[("PIN_TOOLKIT_VERBOSITY", "quiet")],
    )
    .await;
    assert_eq!(
        show_line(&out, "verbosity").as_deref(),
        Some("verbosity = \"verbose\"  # cli"),
        "CLI over env over global"
    );
    let out = show(
        &["pin-toolkit", "--debug", "config", "show", "--origin"],
        &[],
    )
    .await;
    assert!(!out.stdout.contains("debug"), "{}", out.stdout);
}

/// PD25: `verbosity` is global, env or CLI only: a repository file that
/// names it is a config error (exit 2), like the other global keys.
#[tokio::test]
async fn verbosity_not_in_repo() {
    let root = repo("verbosity-not-in-repo");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\nverbosity = \"verbose\"\n",
    );
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "check", ".pin-toolkit.toml"],
        &[],
    )
    .await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.contains("`verbosity` is a global-only key"),
        "{}",
        out.stderr
    );
}

/// PD25, K D125: a bad global `verbosity` is fatal (exit 2), and the value
/// is not echoed.
#[tokio::test]
async fn verbosity_global_rejects_bad_values() {
    let root = repo("verbosity-global-bad");
    let xdg = global_file(&root, "version = 1\nverbosity = \"sekrit-loud\"\n");
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit"], &vars).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stdout, "");
    assert!(
        !out.stderr.contains("sekrit-loud"),
        "value echoed: {}",
        out.stderr
    );
}

/// PD41, PD64 (M-O.T17): `summary` is a global, env and CLI switch; the
/// highest layer that sets it shows; `--summary` and `--no-summary` are a
/// pair, the last one wins.
#[tokio::test]
async fn summary_layers() {
    let root = repo("summary-layers");
    let xdg = global_file(&root, "version = 1\nsummary = false\n");
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let show = |argv: &'static [&'static str], extra: &'static [(&'static str, &'static str)]| {
        let xdg = xdg.clone();
        let root = root.clone();
        async move {
            let mut all = vec![("XDG_CONFIG_HOME", xdg.as_str())];
            all.extend_from_slice(extra);
            run_in(&root, argv, &all).await
        }
    };
    let config_show = &["pin-toolkit", "config", "show", "--origin"];
    let out = show(config_show, &[]).await;
    assert_eq!(
        show_line(&out, "summary").as_deref(),
        Some("summary = false  # global")
    );
    let out = show(config_show, &[("PIN_TOOLKIT_SUMMARY", "1")]).await;
    assert_eq!(
        show_line(&out, "summary").as_deref(),
        Some("summary = true  # env"),
        "env over global"
    );
    let out = show(
        &["pin-toolkit", "--no-summary", "config", "show", "--origin"],
        &[("PIN_TOOLKIT_SUMMARY", "1")],
    )
    .await;
    assert_eq!(
        show_line(&out, "summary").as_deref(),
        Some("summary = false  # cli"),
        "CLI over env"
    );
    let out = show(
        &[
            "pin-toolkit",
            "--no-summary",
            "--summary",
            "config",
            "show",
            "--origin",
        ],
        &[],
    )
    .await;
    assert_eq!(
        show_line(&out, "summary").as_deref(),
        Some("summary = true  # cli"),
        "the last of the pair wins"
    );
    let root2 = repo("summary-default");
    let out = run_in(&root2, config_show, &[]).await;
    assert_eq!(
        show_line(&out, "summary").as_deref(),
        Some("summary = true  # default")
    );
}

/// PD25 (M-O.T17): `summary` is global, env or CLI only: a repository file
/// that names it is a config error (exit 2).
#[tokio::test]
async fn summary_not_in_repo() {
    let root = repo("summary-not-in-repo");
    write(&root, ".pin-toolkit.toml", "version = 1\nsummary = false\n");
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "check", ".pin-toolkit.toml"],
        &[],
    )
    .await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(
        out.stderr.contains("`summary` is a global-only key"),
        "{}",
        out.stderr
    );
}

/// M-O.T17: `PIN_TOOLKIT_SUMMARY` is a boolean; a bad value is fatal with
/// the fixed text (exit 2, nothing on stdout, the value not echoed).
#[tokio::test]
async fn summary_env_rejects_bad_values() {
    let root = repo("summary-env-bad");
    let out = run_in(&root, &["pin-toolkit"], &[("PIN_TOOLKIT_SUMMARY", "maybe")]).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with("pin-toolkit: PIN_TOOLKIT_SUMMARY: ")
            && !out.stderr.contains("maybe"),
        "{}",
        out.stderr
    );
}

/// PT-C26 (M-R.T9, P §9.10, D250): `repo-remote-reads.mode` folds default <
/// global < env < CLI, shown with its origin; a bad env value is exit 2
/// and does not echo the value.
#[tokio::test]
async fn repo_remote_reads_mode_layers() {
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let line = |out: &pin_toolkit::Output| show_line(out, "repo-remote-reads.mode");
    let root = scratch_repo("repo-remote-reads-mode");
    let out = run_in(&root, &show, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "repo-remote-reads.mode = \"allow\"  # default";
    assert_eq!(line(&out).as_deref(), Some(want));
    let xdg = global_file(&root, "version = 1\n[repo-remote-reads]\nmode = \"ask\"\n");
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let want = "repo-remote-reads.mode = \"ask\"  # global";
    assert_eq!(line(&out).as_deref(), Some(want));
    let deny = ("PIN_TOOLKIT_REPO_REMOTE_READS", "deny");
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str()), deny]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out).as_deref(),
        Some("repo-remote-reads.mode = \"deny\"  # env"),
        "env over global"
    );
    let flag = [&show[..], &["--repo-remote-reads", "ask-once"]].concat();
    let out = run_in(&root, &flag, &[("XDG_CONFIG_HOME", xdg.as_str()), deny]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out).as_deref(),
        Some("repo-remote-reads.mode = \"ask-once\"  # cli"),
        "CLI over env"
    );
    let bad = ("PIN_TOOLKIT_REPO_REMOTE_READS", "maybe");
    let out = run_in(&root, &show, &[bad]).await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    assert!(
        out.stderr.contains("PIN_TOOLKIT_REPO_REMOTE_READS"),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("maybe"), "{}", out.stderr);
}

/// M-R.T28a (security review L1, D275): a bad `--repo-remote-reads`
/// value is exit 2 with the flag and the four words, never the value
/// (K D125, decision 20), in a run and in `config show`.
#[tokio::test]
async fn repo_remote_reads_flag_redacted() {
    let root = scratch_repo("repo-remote-reads-flag-redacted");
    let secret = "glpat-SECRET123";
    let runs: [&[&str]; 3] = [
        &["pin-toolkit", "--repo-remote-reads", secret],
        &[
            "pin-toolkit",
            "--repo-remote-reads",
            secret,
            "config",
            "show",
        ],
        &[
            "pin-toolkit",
            "config",
            "show",
            "--repo-remote-reads",
            "e\u{1b}[31m",
        ],
    ];
    for argv in runs {
        let out = run_in(&root, argv, &[]).await;
        assert_eq!(out.code, 2, "{argv:?}: {}", out.stderr);
        assert_eq!(out.stdout, "", "{argv:?}");
        let want = "--repo-remote-reads: expected allow, ask, ask-once or deny";
        assert!(out.stderr.contains(want), "{argv:?}: {}", out.stderr);
        assert!(!out.stderr.contains(secret), "{argv:?}: {}", out.stderr);
        assert!(!out.stderr.contains('\u{1b}'), "{argv:?}: {}", out.stderr);
    }
}

/// PT-C26 (M-R.T9, guard): `[repo-remote-reads]` in the repository file
/// is a personal setting (MG.T4, D524): exit 2, the repository file
/// named, in the repository file and in `--config F`.
#[tokio::test]
async fn repo_file_refuses_repo_remote_reads() {
    let text = "version = 1\n[repo-remote-reads]\nmode = \"allow\"\n";
    let want = "`repo-remote-reads` is a personal setting; it is not allowed in a repository \
                config (a repository cannot loosen its own gate; see README \"Remote reads\")";
    let root = scratch_repo("repo-remote-reads-refused");
    write(&root, ".pin-toolkit.toml", text);
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    assert!(out.stderr.contains(want), "{}", out.stderr);
    assert!(out.stderr.contains(".pin-toolkit.toml"), "{}", out.stderr);
    write(&root, "other.toml", text);
    let out = run_in(
        &root,
        &["pin-toolkit", "--config", "other.toml", "config", "show"],
        &[],
    )
    .await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    assert!(out.stderr.contains(want), "{}", out.stderr);
}

/// PT-C26 (M-R.T10, P §9.10, D260, D272): the global `allow` and `deny`
/// entries reach `Effective` in file order; an omitted `origin`, `reads`
/// or `hosts` stays unset, an explicit `origin = ""` is `Some("")`. An
/// unknown field in an entry is fatal (`deny_unknown_fields`).
#[test]
fn global_entries_parse() {
    use pin_core::policy::remote_gate::Entry;
    let root = scratch_repo("global-entries-parse");
    let text = "version = 1\n\
        [repo-remote-reads]\n\
        deny = [ { root = \"/home/u/c\", origin = \"gitlab.example.com/g/c\" } ]\n\
        [[repo-remote-reads.allow]]\n\
        root = \"/home/u/a\"\n\
        reads = [\"own-path-api\"]\n\
        hosts = [\"gitlab.example.com\"]\n\
        [[repo-remote-reads.allow]]\n\
        root = \"/home/u/b\"\n\
        origin = \"\"\n";
    let xdg = global_file(&root, text);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let eff = load_in(&root, &root, &["pin-toolkit"], &vars).unwrap();
    let entry =
        |root: &str, origin: Option<&str>, reads: Option<&[&str]>, hosts: Option<&[&str]>| {
            let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
            Entry {
                root: PathBuf::from(root),
                origin: origin.map(String::from),
                reads: reads.map(strings),
                hosts: hosts.map(strings),
            }
        };
    assert_eq!(
        eff.remote_allow,
        [
            entry(
                "/home/u/a",
                None,
                Some(&["own-path-api"]),
                Some(&["gitlab.example.com"])
            ),
            entry("/home/u/b", Some(""), None, None),
        ]
    );
    assert_eq!(
        eff.remote_deny,
        [entry(
            "/home/u/c",
            Some("gitlab.example.com/g/c"),
            None,
            None
        )]
    );
    let bad = scratch_repo("global-entries-typo");
    let text = "version = 1\n[[repo-remote-reads.allow]]\nroot = \"/home/u/a\"\nrot = \"x\"\n";
    let xdg = global_file(&bad, text);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    assert!(
        load_in(&bad, &bad, &["pin-toolkit"], &vars).is_err(),
        "unknown entry field"
    );
}

/// PT-C26 (M-R.T11, P §9.10 "Invalid entries", D251, D270, D271, F.11): an
/// invalid global entry is fatal (exit 2, stdout empty), names its key and
/// index and never its value. The ESC row names no escape either.
#[tokio::test]
async fn global_entries_invalid() {
    const ROOT: &str = "repo-remote-reads.allow[1].root: expected an absolute, normalised path without control characters";
    const ORIGIN: &str = "repo-remote-reads.allow[1].origin: expected host[:port]/path without scheme, user, query or control characters";
    let ok = "root = \"/home/u/ok\"\n[[repo-remote-reads.allow]]\n";
    let rows: [(&str, &str, &str); 11] = [
        ("relative root", "root = \"home/u/app\"\n", ROOT),
        ("dot-dot root", "root = \"/home/u/../app\"\n", ROOT),
        ("ESC in root", "root = \"/home/u/\\u001b[2Japp\"\n", ROOT),
        (
            "origin with scheme",
            "root = \"/home/u/app\"\norigin = \"https://gitlab.example.com/g/a\"\n",
            ORIGIN,
        ),
        (
            "origin with user",
            "root = \"/home/u/app\"\norigin = \"u:tok@gitlab.example.com/g/a\"\n",
            ORIGIN,
        ),
        (
            "origin with query",
            "root = \"/home/u/app\"\norigin = \"gitlab.example.com/g/a?x=1\"\n",
            ORIGIN,
        ),
        (
            "unknown read",
            "root = \"/home/u/app\"\nreads = [\"own-path-ap\"]\n",
            "repo-remote-reads.allow[1].reads[0]: unknown remote read (expected one of own-path-api, api-includes, api-sources, check-upstream)",
        ),
        (
            "empty reads",
            "root = \"/home/u/app\"\nreads = []\n",
            "repo-remote-reads.allow[1].reads: expected a non-empty list; omit the key for every",
        ),
        (
            "duplicate read",
            "root = \"/home/u/app\"\nreads = [\"own-path-api\", \"own-path-api\"]\n",
            "repo-remote-reads.allow[1].reads: duplicate remote read",
        ),
        (
            "empty hosts",
            "root = \"/home/u/app\"\nhosts = []\n",
            "repo-remote-reads.allow[1].hosts: expected a non-empty list; omit the key for every",
        ),
        (
            "host with a space",
            "root = \"/home/u/app\"\nhosts = [\"a b\"]\n",
            "repo-remote-reads.allow[1].hosts[0]: invalid GitLab host (expected name[:port])",
        ),
    ];
    let root = scratch_repo("global-entries-invalid");
    for (label, entry, want) in rows {
        let text = format!("version = 1\n[[repo-remote-reads.allow]]\n{ok}{entry}");
        let xdg = global_file(&root, &text);
        let out = run_in(
            &root,
            &["pin-toolkit", "config", "show"],
            &[("XDG_CONFIG_HOME", xdg.as_str())],
        )
        .await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{label}");
        assert!(out.stderr.contains(want), "{label}: {}", out.stderr);
        let leaked = out.stderr.replace("own-path-api", "");
        assert!(
            !leaked.contains("own-path-ap")
                && !leaked.contains("tok")
                && !out.stderr.contains('\u{1b}'),
            "{label}: {}",
            out.stderr
        );
    }
}

/// PT-C26 (M-R.T11, PD61): a root that does not exist is valid: entries are
/// checked lexically, the directory is not read.
#[tokio::test]
async fn root_absent_dir_ok() {
    let root = scratch_repo("global-entries-absent-root");
    let text = "version = 1\n[[repo-remote-reads.allow]]\nroot = \"/home/u/no-such-dir\"\n";
    write(&root, "xdg/pin-toolkit/config.toml", text);
    let out = run_in(
        &root,
        &[
            "pin-toolkit",
            "config",
            "check",
            "--global",
            "xdg/pin-toolkit/config.toml",
        ],
        &[],
    )
    .await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
}

/// PT-C26/PT-C31 (M-R.T12, D272): `config show` prints the global `allow`
/// entries as TOML that parses back to the file's entries; an entry without
/// `origin` stays without it.
#[tokio::test]
async fn show_lists_entries() {
    let root = scratch_repo("show-lists-entries");
    let text = "version = 1\n\
        [[repo-remote-reads.allow]]\n\
        root = \"/home/u/a\"\n\
        reads = [\"own-path-api\"]\n\
        hosts = [\"gitlab.example.com\"]\n\
        [[repo-remote-reads.allow]]\n\
        root = \"/home/u/b\"\n\
        origin = \"gitlab.example.com/g/b\"\n";
    let xdg = global_file(&root, text);
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "show", "--origin"],
        &[("XDG_CONFIG_HOME", xdg.as_str())],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let shown: toml::Table = out.stdout.parse().expect("config show is TOML");
    let allow = shown["repo-remote-reads"]["allow"].clone();
    let file: toml::Table = text.parse().unwrap();
    assert_eq!(allow, file["repo-remote-reads"]["allow"]);
    let first = allow[0].as_table().unwrap();
    assert!(!first.contains_key("origin"), "{first:?}");
    let line = show_line(&out, "repo-remote-reads.allow").unwrap_or_default();
    assert!(line.ends_with("  # global"), "{line}");
}

/// PT-C31 (M-R.T29, P §6.6, §9.10 "config show"; D256, D265, D267, F.29):
/// the widened `own-path-api` line carries the gate's decision, with and
/// without `--origin`, through the run's request and decision: the mode,
/// the state file, the global entries (a root named through `link ->
/// real` included), a run-wide `deny`. Every path is escaped (N4), so the
/// output stays TOML; `config show` never prompts and never writes the
/// state file. The API read exists only with `gitlab-ci` built.
#[cfg(all(unix, feature = "gitlab-ci"))]
#[tokio::test]
async fn show_gate_annotation() {
    use pin_core::term::escape;
    use support::{ScriptedTerminal, origin, run_term};
    let dir = scratch_repo("show-gate-annotation");
    let real = dir.join("real");
    std::fs::create_dir_all(real.join(".git")).unwrap();
    write(
        &real,
        ".pin-toolkit.toml",
        "version = 1\nown-path-api = true\n",
    );
    origin(&real, "https://gitlab.example.com/group/app.git");
    let link = dir.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let other = dir.join("other");
    let id = "gitlab.example.com/group/app";
    let state = dir.join("state/pin-toolkit/remote-reads.toml");
    let global = |xdg: &str| format!("{}/pin-toolkit/config.toml", dir.join(xdg).display());
    let always = |root: &Path| {
        format!(
            "[[repository]]\nroot = '{}'\norigin = '{id}'\nanswer = \"always\"\n\
             reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n\
             date = \"2026-11-21\"\n",
            root.display()
        )
    };
    let never = format!(
        "[[repository]]\nroot = '{}'\norigin = '{id}'\nanswer = \"never\"\n\
         date = \"2026-11-21\"\n",
        real.display()
    );
    let entry = |list: &str, root: &Path| {
        format!(
            "[[repo-remote-reads.{list}]]\nroot = '{}'\norigin = '{id}'\n",
            root.display()
        )
    };
    let mode = |m: &str| format!("[repo-remote-reads]\nmode = \"{m}\"\n");
    let shown_state = escape(&state.display().to_string()).into_owned();
    let esc = "x\u{1b}y";
    // (label, XDG_CONFIG_HOME below `dir`, global text, state entries,
    // extra env, extra argv, annotation)
    type Row<'a> = (
        &'a str,
        &'a str,
        String,
        String,
        Vec<(&'a str, &'a str)>,
        Vec<&'a str>,
        String,
    );
    let rows: Vec<Row> = vec![
        (
            "allow",
            "xdg",
            String::new(),
            always(&other),
            vec![],
            vec![],
            "repo-remote-reads: allow".into(),
        ),
        (
            "ask",
            "xdg",
            mode("ask"),
            always(&real),
            vec![],
            vec![],
            "repo-remote-reads: ask, asked each run".into(),
        ),
        (
            "ask-once, no entry",
            "xdg",
            mode("ask-once"),
            always(&other),
            vec![],
            vec![],
            "repo-remote-reads: ask-once, no answer yet".into(),
        ),
        (
            "ask-once, always",
            "xdg",
            mode("ask-once"),
            always(&real),
            vec![],
            vec![],
            format!("allowed in {shown_state}"),
        ),
        (
            "never",
            "xdg",
            String::new(),
            never.clone(),
            vec![],
            vec![],
            format!("not applied: denied in {shown_state}"),
        ),
        (
            "global deny",
            "xdg",
            mode("deny"),
            always(&real),
            vec![],
            vec![],
            "not applied: deny".into(),
        ),
        (
            "env deny",
            "xdg",
            String::new(),
            always(&real),
            vec![("PIN_TOOLKIT_REPO_REMOTE_READS", "deny")],
            vec![],
            "not applied: deny from PIN_TOOLKIT_REPO_REMOTE_READS".into(),
        ),
        (
            "cli deny",
            "xdg",
            String::new(),
            always(&real),
            vec![],
            vec!["--repo-remote-reads", "deny"],
            "not applied: deny from --repo-remote-reads".into(),
        ),
        (
            "deny entry",
            "xdg",
            entry("deny", &real),
            always(&real),
            vec![],
            vec![],
            format!("not applied: denied in {}", global("xdg")),
        ),
        (
            "deny entry via link",
            "xdg",
            entry("deny", &link),
            always(&real),
            vec![],
            vec![],
            format!("not applied: denied in {}", global("xdg")),
        ),
        (
            "allow entry",
            "xdg",
            format!("{}{}", entry("allow", &real), mode("deny")),
            always(&other),
            vec![],
            vec![],
            format!("allowed in {}", global("xdg")),
        ),
        (
            "ESC in XDG_CONFIG_HOME",
            esc,
            format!("{}{}", entry("allow", &real), mode("deny")),
            always(&other),
            vec![],
            vec![],
            format!("allowed in {}", escape(&global(esc))),
        ),
    ];
    for (label, xdg, text, entries, extra, flags, want) in rows {
        write(
            &dir.join(xdg),
            "pin-toolkit/config.toml",
            &format!("version = 1\ngitlab-host = \"gitlab.example.com\"\n{text}"),
        );
        support::state_file(
            &dir,
            "state/pin-toolkit/remote-reads.toml",
            &format!("version = 1\n{entries}"),
        );
        let before = (
            std::fs::read(&state).unwrap(),
            std::fs::metadata(&state).unwrap().modified().unwrap(),
        );
        let paths = [
            ("HOME", dir.join("home")),
            ("XDG_CONFIG_HOME", dir.join(xdg)),
            ("XDG_STATE_HOME", dir.join("state")),
        ];
        let paths: Vec<(&str, String)> = (paths.iter())
            .map(|(k, v)| (*k, v.display().to_string()))
            .collect();
        let vars: Vec<(&str, &str)> = (paths.iter())
            .map(|(k, v)| (*k, v.as_str()))
            .chain(extra.iter().copied())
            .collect();
        for with_origin in [true, false] {
            let mut argv = vec!["pin-toolkit"];
            argv.extend(&flags);
            argv.extend(["config", "show"]);
            if with_origin {
                argv.push("--origin");
            }
            let term = ScriptedTerminal::tty(&["a", "a"]);
            let out = run_term(&real, &argv, &vars, &term, |_| {}).await;
            assert_eq!(out.code, 0, "{label}: {}", out.stderr);
            let line = if with_origin {
                format!("own-path-api = true  # repo ({want})")
            } else {
                format!("own-path-api = true  # {want}")
            };
            assert!(
                out.stdout.parse::<toml::Table>().is_ok(),
                "{label}: config show is TOML:\n{}",
                out.stdout
            );
            let got = show_line(&out, "own-path-api");
            assert_eq!(got.as_deref(), Some(line.as_str()), "{label} {argv:?}");
            assert_eq!(term.transcript(), "", "{label}: no prompt");
            assert_eq!(term.unread(), 2, "{label}: nothing read");
            let after = (
                std::fs::read(&state).unwrap(),
                std::fs::metadata(&state).unwrap().modified().unwrap(),
            );
            assert_eq!(after, before, "{label}: the state file is untouched");
        }
    }
}

/// The `pin.rules` line of `config show --origin` for `argv` and `vars`.
/// `name` is the scratch folder; tests run in one process, so each passes its own.
async fn rules_line(name: &str, argv: &[&str], vars: &[(&str, &str)]) -> String {
    let root = scratch_repo(name);
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let argv: Vec<&str> = show.iter().chain(argv).copied().collect();
    let out = run_in(&root, &argv, vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{argv:?}");
    show_line(&out, "pin.rules").unwrap_or_else(|| panic!("no pin.rules: {}", out.stdout))
}

/// The two rules `--no-variables` / `PIN_TOOLKIT_VARIABLES=false` add, with
/// their origin comment (P §9.5).
fn two_rules(origin: &str) -> String {
    format!(
        "pin.rules = [{{ where = \"variable\", style = \"off\" }}, \
         {{ where = \"variable-part\", style = \"off\" }}]  # {origin}, {origin}"
    )
}

/// PT-C14 (V1d2a.T14, P §9.5): `--no-variables` adds two `where` rules at
/// the CLI layer, `PIN_TOOLKIT_VARIABLES=false` at the env layer;
/// `PIN_TOOLKIT_VARIABLES=true` adds nothing.
#[tokio::test]
async fn config_show_no_variables() {
    let none = "pin.rules = []  # default";
    assert_eq!(
        rules_line("no-variables-show", &["--no-variables"], &[]).await,
        two_rules("cli")
    );
    let off = [("PIN_TOOLKIT_VARIABLES", "false")];
    assert_eq!(
        rules_line("no-variables-show", &[], &off).await,
        two_rules("env")
    );
    let on = [("PIN_TOOLKIT_VARIABLES", "true")];
    assert_eq!(rules_line("no-variables-show", &[], &on).await, none);
    assert_eq!(
        rules_line("no-variables-show", &["--variables"], &[]).await,
        none
    );
}

/// PT-C14 with plan review L2: the rules follow the effective `variables`
/// value, CLI over env.
#[tokio::test]
async fn cli_variables_overrides_env_false() {
    let off = [("PIN_TOOLKIT_VARIABLES", "false")];
    let none = "pin.rules = []  # default";
    assert_eq!(
        rules_line("variables-over-env", &["--variables"], &off).await,
        none
    );
    let on = [("PIN_TOOLKIT_VARIABLES", "true")];
    let line = rules_line("variables-over-env", &["--no-variables"], &on).await;
    assert_eq!(line, two_rules("cli"));
}

/// Guard (V1d2a.T14, §D.2a, §L.1a L1): Part A has no variable pass and
/// the two rules match only variable subjects, so `--no-variables` changes
/// no row: over the drift corpus files (gitlab-ci and helm), the exit
/// code, stdout and every file are byte-identical with and without it.
#[cfg(all(feature = "gitlab-ci", feature = "helm"))]
#[tokio::test]
async fn no_variables_changes_no_literal_row() {
    const CORPUS: &[(&str, &[u8])] = &[
        (
            ".gitlab-ci.yml",
            include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-e2e.yml"),
        ),
        (
            "a/values.yaml",
            include_bytes!("../../pin-helm/tests/fixtures/maps.yaml"),
        ),
        (
            "b/ci.gitlab-ci.yml",
            include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-anchors.yml"),
        ),
        (
            "c/values.yaml",
            include_bytes!("../../pin-helm/tests/fixtures/strings.yaml"),
        ),
        (
            "d/u.gitlab-ci.yml",
            include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-update.yml"),
        ),
    ];
    let f = common::start_fakes().await;
    // One fresh copy per run, at the same path: the records compare whole.
    let record = async |flags: &[&str]| {
        let root = support::Scratch(support::group("no-variables-corpus"));
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (rel, bytes) in CORPUS {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
        }
        let argv: Vec<&str> = ["pin-toolkit"].iter().chain(flags).copied().collect();
        let tune = support::fakes(f.registry.uri(), f.gitlab.uri());
        let out = support::run_group(&root, &argv, &[], tune).await;
        let files: Vec<Vec<u8>> = CORPUS
            .iter()
            .map(|(rel, _)| std::fs::read(root.join(rel)).unwrap())
            .collect();
        (out.code, out.stdout, files)
    };
    for flags in [&[][..], &["--json"], &["--update"]] {
        let with: Vec<&str> = flags.iter().chain(&["--no-variables"]).copied().collect();
        let (base, off) = (record(flags).await, record(&with).await);
        assert!(base.2.iter().zip(CORPUS).any(|(now, (_, was))| now != was));
        assert_eq!(base, off, "{flags:?}");
    }
}

/// T30 L2 (§D.1a (6)): `--no-strict-resolution` changes no pin, row or exit
/// code before the variable pass reads it; it adds exactly one warning (the
/// guard warning, stderr and JSON `warnings[]`).
#[cfg(all(feature = "gitlab-ci", feature = "helm"))]
#[tokio::test]
async fn no_strict_resolution_warns_only() {
    let f = common::start_fakes().await;
    let record = async |flags: &[&str]| {
        let root = support::Scratch(support::group("no-strict-warns"));
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let bytes = include_bytes!("../../pin-gitlab-ci/tests/fixtures/ci-e2e.yml");
        std::fs::write(root.join(".gitlab-ci.yml"), bytes).unwrap();
        let argv: Vec<&str> = ["pin-toolkit", "--json"]
            .iter()
            .chain(flags)
            .copied()
            .collect();
        let tune = support::fakes(f.registry.uri(), f.gitlab.uri());
        let out = support::run_group(&root, &argv, &[], tune).await;
        let doc: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        let file = std::fs::read(root.join(".gitlab-ci.yml")).unwrap();
        (out.code, doc, out.stderr, file)
    };
    let (base, weak) = (record(&[]).await, record(&["--no-strict-resolution"]).await);
    assert_eq!((&base.0, &base.3), (&weak.0, &weak.3));
    assert_eq!(base.1["rows"], weak.1["rows"]);
    let added =
        weak.1["warnings"].as_array().unwrap().len() - base.1["warnings"].as_array().unwrap().len();
    assert_eq!(added, 1, "{}", weak.1["warnings"]);
    assert_eq!(
        weak.2.matches("weakens strict-resolution").count(),
        1,
        "{}",
        weak.2
    );
}

/// The `strict-resolution` line of `config show --origin` with the global
/// file under `xdg`.
async fn strict_line(root: &Path, xdg: &str, argv: &[&str], extra: &[(&str, &str)]) -> String {
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let argv: Vec<&str> = show.iter().chain(argv).copied().collect();
    let mut vars = vec![("XDG_CONFIG_HOME", xdg)];
    vars.extend_from_slice(extra);
    let out = run_in(root, &argv, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{argv:?}");
    show_line(&out, "strict-resolution").unwrap()
}

/// V1d2a.T15 (D349, §D.1a): `strict-resolution` is read from every layer
/// and shown with its origin: the global file, the repository file over
/// it, the env over both and the CLI over the env.
#[tokio::test]
async fn config_show_strict_resolution_layers() {
    let root = scratch_repo("strict-resolution-show");
    let xdg = global_file(&root, "version = 1\nstrict-resolution = false\n");
    let line = |argv, extra| strict_line(&root, &xdg, argv, extra);
    assert_eq!(line(&[], &[]).await, "strict-resolution = false  # global");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\nstrict-resolution = true\n",
    );
    assert_eq!(line(&[], &[]).await, "strict-resolution = true  # repo");
    let env = [("PIN_TOOLKIT_STRICT_RESOLUTION", "false")];
    assert_eq!(line(&[], &env).await, "strict-resolution = false  # env");
    let on = ["--strict-resolution"];
    assert_eq!(line(&on, &env).await, "strict-resolution = true  # cli");
}

/// V1d2a.T16 (D349, §D.1a): `plugins.gitlab-ci.strict-resolution` is
/// shown with its origin while it decides; a higher global key (here the
/// CLI) decides instead and the plugin line is gone.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn config_show_plugin_strict_resolution() {
    let root = scratch_repo("plugin-strict-show");
    let xdg = global_file(&root, "version = 1\nstrict-resolution = true\n");
    let key = "plugins.gitlab-ci.strict-resolution";
    let show = |argv: &'static [&'static str]| {
        let (root, xdg) = (&root, xdg.as_str());
        async move {
            let base = ["pin-toolkit", "config", "show", "--origin"];
            let argv: Vec<&str> = base.iter().chain(argv).copied().collect();
            let out = run_in(root, &argv, &[("XDG_CONFIG_HOME", xdg)]).await;
            assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{argv:?}");
            out
        }
    };
    assert_eq!(show_line(&show(&[]).await, key), None, "unset");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\nstrict-resolution = false\n",
    );
    let out = show(&[]).await;
    let want = format!("{key} = false  # repo");
    assert_eq!(show_line(&out, key), Some(want));
    let out = show(&["--strict-resolution"]).await;
    assert_eq!(show_line(&out, key), None, "the CLI global key decides");
    let cli = "strict-resolution = true  # cli";
    assert_eq!(show_line(&out, "strict-resolution").as_deref(), Some(cli));
}

// ---- T26 N5: a repository-chosen lenient strict-resolution (V1d2b.T21b) ----

/// A no-match include glob and one row that needs no lookup.
#[cfg(feature = "gitlab-ci")]
const LENIENT_CI: &str = "include:\n  - local: \"ci/*.yml\"\njob:\n  image: $X\n";

/// The repository's lenient `strict-resolution` (D349: the global key or
/// the gitlab-ci key).
#[cfg(feature = "gitlab-ci")]
const LENIENT: [&str; 2] = [
    "version = 1\nstrict-resolution = false\n",
    "version = 1\n[plugins.gitlab-ci]\nstrict-resolution = false\n",
];

/// `pin-toolkit --dry-run [--json]` in a repo with `ci` and the
/// optional repository config `repo_cfg`.
#[cfg(feature = "gitlab-ci")]
async fn lenient_run(
    name: &str,
    repo_cfg: Option<&str>,
    argv: &[&str],
    vars: &[(&str, &str)],
) -> pin_toolkit::Output {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", LENIENT_CI);
    if let Some(text) = repo_cfg {
        write(&root, ".pin-toolkit.toml", text);
    }
    let argv: Vec<&str> = ["pin-toolkit", "--dry-run"]
        .iter()
        .chain(argv)
        .copied()
        .collect();
    let out = run_in(&root, &argv, vars).await;
    std::fs::remove_dir_all(root).unwrap();
    out
}

/// T26 N5 (D349, D128): `strict-resolution = false` from the repository
/// config, by either key, prints one warning per run (stderr, summary
/// count, JSON `warnings[]`); rows and exit code are those of the same
/// lenient value from the global file.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn repo_lenient_strict_resolution_warns() {
    let line = "pin-toolkit: warning: .pin-toolkit.toml: strict-resolution = false (repository \
                config): an include glob that matches nothing includes nothing\n";
    for (i, cfg) in LENIENT.iter().enumerate() {
        let out = lenient_run(&format!("repo-lenient-{i}"), Some(cfg), &[], &[]).await;
        assert_eq!(no_summary(&out.stderr), line, "{cfg}");
        assert!(out.stderr.contains(", 1 warning\n"), "{}", out.stderr);
        let root = repo(&format!("repo-lenient-global-{i}"));
        let xdg = global_file(&root, cfg);
        let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
        let global = lenient_run(&format!("repo-lenient-g-{i}"), None, &[], &vars).await;
        assert_eq!(
            (out.code, &out.stdout),
            (global.code, &global.stdout),
            "{cfg}"
        );
        std::fs::remove_dir_all(root).unwrap();
        let json = lenient_run(
            &format!("repo-lenient-json-{i}"),
            Some(cfg),
            &["--json"],
            &[],
        )
        .await;
        let v: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        let warned = serde_json::json!([{
            "class": "config", "file": ".pin-toolkit.toml",
            "message": "strict-resolution = false (repository config): an include glob that \
                        matches nothing includes nothing",
        }]);
        assert_eq!(v["warnings"], warned, "{cfg}");
    }
}

/// T26 N5 guard: the same lenient value from the global (user) file
/// prints nothing, also beside a repository config file that does not
/// set the key (T39e, acceptance 2b K04: the global layer decides, so the
/// repository file present does not make it warn).
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn global_lenient_strict_resolution_silent() {
    for (i, cfg) in LENIENT.iter().enumerate() {
        for (j, repo_cfg) in [None, Some("version = 1\n")].into_iter().enumerate() {
            let root = repo(&format!("global-lenient-{i}-{j}"));
            let xdg = global_file(&root, cfg);
            let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
            let name = format!("global-lenient-run-{i}-{j}");
            let out = lenient_run(&name, repo_cfg, &[], &vars).await;
            assert_eq!(no_summary(&out.stderr), "", "{cfg} {repo_cfg:?}");
            assert!(out.stderr.contains(", 0 warnings\n"), "{}", out.stderr);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}

/// T26 N5 guard: a CLI weakening keeps its guard warning (D128) and adds
/// no second line.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn cli_lenient_strict_resolution_guard_only() {
    let out = lenient_run("cli-lenient", None, &["--no-strict-resolution"], &[]).await;
    let guard = "pin-toolkit: warning: --no-strict-resolution weakens strict-resolution below \
                 the defaults and config files\n";
    assert_eq!(no_summary(&out.stderr), guard);
}

/// PT-C21 (P §8.10, D410–D412): `[pin.resolve-anyway]` is repository-only;
/// `-match` is an anchored regex; a bad regex or an unknown key is fatal,
/// naming the key and never the pattern; without the table every case is
/// off, with or without a repository file.
#[tokio::test]
async fn resolve_anyway_keys() {
    use pin_core::policy::anyway::AnywayCase::{DifferentArtifacts, OtherReaders};
    let root = repo("resolve-anyway-keys");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts-match = \"^APP_VERSION$\"\n",
    );
    let eff = load_in(&root, &root, &["pin-toolkit"], &[]).unwrap();
    assert!(eff.anyway.enabled(DifferentArtifacts, "APP_VERSION"));
    assert!(!eff.anyway.enabled(DifferentArtifacts, "APP_VERSION_X"));
    assert!(!eff.anyway.enabled(OtherReaders, "APP_VERSION"));
    let bare = repo("resolve-anyway-absent");
    let eff = load_in(&bare, &bare, &["pin-toolkit"], &[]).unwrap();
    assert!(!eff.anyway.any(), "no repo file: every case off");
    write(
        &bare,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = true\n",
    );
    let eff = load_in(&bare, &bare, &["pin-toolkit"], &[]).unwrap();
    assert!(!eff.anyway.any(), "no table: every case off");

    let bad = repo("resolve-anyway-regex");
    write(
        &bad,
        ".pin-toolkit.toml",
        "version = 1\n[pin.resolve-anyway]\nother-readers-match = \"((\"\n",
    );
    let e = load_in(&bad, &bad, &["pin-toolkit"], &[]).unwrap_err();
    let want = "pin.resolve-anyway.other-readers-match: invalid regex (";
    assert!(e.0.contains(want) && !e.0.contains("(("), "{}", e.0);

    let (code, stdout, stderr) = show_with_repo(
        "resolve-anyway-readers",
        "version = 1\n[pin.resolve-anyway]\nreaders = true\n",
    )
    .await;
    assert_eq!((code, stdout.as_str()), (2, ""), "{stderr}");
    assert!(stderr.contains("unknown field `readers`"), "{stderr}");

    let root = repo("resolve-anyway-global");
    let xdg = global_file(
        &root,
        "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts = true\n",
    );
    let show = ["pin-toolkit", "config", "show"];
    let out = run_in(&root, &show, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert!(out.stderr.contains("unknown field `pin`"), "{}", out.stderr);
}

/// P §8.10 (D410): `config show` lists the ten resolve-anyway keys in
/// table order after `pin.rules` and before `moved-tags.*`; each carries
/// its own origin (`default` unless the repository file sets that key).
#[tokio::test]
async fn config_show_resolve_anyway() {
    let root = repo("config-show-resolve-anyway");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin.resolve-anyway]\nother-readers = true\noutside-run-match = \"^X$\"\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show", "--origin"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let lines: Vec<&str> = out.stdout.lines().collect();
    let at = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix));
    let first = at("pin.resolve-anyway.").unwrap();
    assert_eq!(at("pin.rules = "), Some(first - 1));
    assert_eq!(at("moved-tags.git-exact = "), Some(first + 10));
    assert_eq!(
        &lines[first..first + 10],
        [
            "pin.resolve-anyway.different-artifacts = false  # default",
            "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
            "pin.resolve-anyway.other-readers = true  # repo",
            "pin.resolve-anyway.other-readers-match = \"\"  # default",
            "pin.resolve-anyway.outside-run = false  # default",
            "pin.resolve-anyway.outside-run-match = \"^X$\"  # repo",
            "pin.resolve-anyway.followed-definition = false  # default",
            "pin.resolve-anyway.followed-definition-match = \"\"  # default",
            "pin.resolve-anyway.unseen-include = false  # default",
            "pin.resolve-anyway.unseen-include-match = \"\"  # default",
        ]
    );
}

/// A trusted group `home/projects` (G, `trusted-groups = ["~/projects"]`
/// in the default global config, plus `global_extra`) holding `group` as
/// its `.pin-toolkit.toml`, and a repository `G/a` holding `repo_text`
/// (each if given). Returns the scratch guard, `G/a` and the run's env
/// (`CI` empty, `extra` added); M-G Lane X.
fn group_world(
    name: &str,
    group: Option<&str>,
    repo_text: Option<&str>,
    global_extra: &str,
) -> (support::Scratch, PathBuf, Vec<(String, String)>) {
    let (dir, home) = support::home_tree(name);
    let trusted = format!("version = 1\ntrusted-groups = [\"~/projects\"]\n{global_extra}");
    support::global_toml(&home, &trusted);
    let (g, a) = (home.join("projects"), home.join("projects/a"));
    std::fs::create_dir_all(a.join(".git")).unwrap();
    if let Some(text) = group {
        write(&g, ".pin-toolkit.toml", text);
    }
    if let Some(text) = repo_text {
        write(&a, ".pin-toolkit.toml", text);
    }
    (dir, a, support::home_env(&home, ""))
}

/// `pin-toolkit argv…` in `cwd` with the env pairs `vars`.
async fn run_vars(cwd: &Path, argv: &[&str], vars: &[(String, String)]) -> pin_toolkit::Output {
    let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut all = vec!["pin-toolkit"];
    all.extend_from_slice(argv);
    run_in(cwd, &all, &pairs).await
}

/// PT-C21 group half (P §8.10, §6.2): a trusted group's `[pin.resolve-anyway]`
/// applies, origin `group`; the repository's key beats the group's per key
/// (`other-readers = false` over `true`) while a key the repository leaves
/// alone stays the group's; a bad regex in a group file is a config error
/// naming the key, never the pattern; no table anywhere: every case off.
#[tokio::test]
async fn resolve_anyway_keys_group() {
    let table = "version = 1\n[pin.resolve-anyway]\nother-readers = true\n\
                 different-artifacts-match = \"^APP_VERSION$\"\n";
    let show = ["config", "show", "--origin"];
    let key =
        |out: &pin_toolkit::Output, k: &str| show_line(out, &format!("pin.resolve-anyway.{k}"));

    let (_d, a, vars) = group_world("anyway-group", Some(table), None, "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        key(&out, "other-readers").as_deref(),
        Some("pin.resolve-anyway.other-readers = true  # group")
    );
    let want = "pin.resolve-anyway.different-artifacts-match = \"^APP_VERSION$\"  # group";
    assert_eq!(
        key(&out, "different-artifacts-match").as_deref(),
        Some(want)
    );
    assert_eq!(
        key(&out, "outside-run").as_deref(),
        Some("pin.resolve-anyway.outside-run = false  # default")
    );

    let repo = "version = 1\n[pin.resolve-anyway]\nother-readers = false\n";
    let (_d, a, vars) = group_world("anyway-group-repo", Some(table), Some(repo), "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        key(&out, "other-readers").as_deref(),
        Some("pin.resolve-anyway.other-readers = false  # repo"),
        "the repository beats the group"
    );
    assert_eq!(
        key(&out, "different-artifacts-match").as_deref(),
        Some(want)
    );

    let bad = "version = 1\n[pin.resolve-anyway]\nother-readers-match = \"((\"\n";
    let (_d, a, vars) = group_world("anyway-group-regex", Some(bad), None, "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    let msg = "pin.resolve-anyway.other-readers-match: invalid regex (";
    assert!(
        out.stderr.contains(msg) && !out.stderr.contains("(("),
        "{}",
        out.stderr
    );

    let bare = "version = 1\n[pin]\nupdate = true\n";
    let (_d, a, vars) = group_world("anyway-group-bare", Some(bare), None, "");
    let out = run_vars(&a, &show, &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    for k in ["different-artifacts", "other-readers", "outside-run"] {
        let want = format!("pin.resolve-anyway.{k} = false  # default");
        assert_eq!(key(&out, k), Some(want));
    }
}

/// PT-C21 group half (D410): with a group's and a repository's keys the
/// ten resolve-anyway lines keep their order after `pin.rules` and before
/// `moved-tags.*`, each with its own origin (`group`, `repo`, `default`).
#[tokio::test]
async fn config_show_resolve_anyway_group() {
    let group = "version = 1\n[pin.resolve-anyway]\nother-readers = true\n\
                 outside-run-match = \"^G$\"\n";
    let repo = "version = 1\n[pin.resolve-anyway]\noutside-run-match = \"^X$\"\n";
    let (_d, a, vars) = group_world("show-anyway-group", Some(group), Some(repo), "");
    let out = run_vars(&a, &["config", "show", "--origin"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let lines: Vec<&str> = out.stdout.lines().collect();
    let at = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix));
    let first = at("pin.resolve-anyway.").unwrap();
    assert_eq!(at("pin.rules = "), Some(first - 1));
    assert_eq!(at("moved-tags.git-exact = "), Some(first + 10));
    assert_eq!(
        &lines[first..first + 10],
        [
            "pin.resolve-anyway.different-artifacts = false  # default",
            "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
            "pin.resolve-anyway.other-readers = true  # group",
            "pin.resolve-anyway.other-readers-match = \"\"  # default",
            "pin.resolve-anyway.outside-run = false  # default",
            "pin.resolve-anyway.outside-run-match = \"^X$\"  # repo",
            "pin.resolve-anyway.followed-definition = false  # default",
            "pin.resolve-anyway.followed-definition-match = \"\"  # default",
            "pin.resolve-anyway.unseen-include = false  # default",
            "pin.resolve-anyway.unseen-include-match = \"\"  # default",
        ]
    );
}

/// T41e (security review 3 N1, D435): `-match = 'X)|(.*'` compiles only
/// inside the anchor (`^(?:X)|(.*)$`, every name); it is a config error
/// naming the key, never the pattern, exit 2.
#[tokio::test]
async fn anyway_match_breaking_the_anchor_is_a_config_error() {
    let (code, stdout, stderr) = show_with_repo(
        "resolve-anyway-anchor",
        "version = 1\n[pin.resolve-anyway]\ndifferent-artifacts-match = 'X)|(.*'\n",
    )
    .await;
    assert_eq!((code, stdout.as_str()), (2, ""), "{stderr}");
    let key = "pin.resolve-anyway.different-artifacts-match: invalid regex (";
    assert!(stderr.contains(key), "{stderr}");
    assert!(!stderr.contains("X)|(.*"), "{stderr}");
}

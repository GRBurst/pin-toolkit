//! Group configs in CI (P §6.1, §6.5, PD44, M-G): the default global file
//! is not read, group files apply only with a named global config that
//! opts in (`group-config-in-ci`). Kept apart from `group_config.rs` so its
//! env (`CI` set) never leaks into the non-CI cases.

mod support;

use std::path::Path;

use support::{global_toml, home_env, home_tree, run_in, write};

/// A global config setting a key of each kind PT-G15 names: groups,
/// `[hosts]`, a leak switch and a trust key.
const GLOBAL: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n\
    send-followed-text = true\ntrusted-registries = [\"reg.example/team\"]\n\
    [hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\n";

/// `home_env(home, ci)` plus `extra`, as the `&str` pairs `run_in` takes.
fn vars(home: &Path, ci: &str, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v = home_env(home, ci);
    v.extend(extra.iter().map(|(k, x)| (k.to_string(), x.to_string())));
    v
}

async fn show(cwd: &Path, argv: &[&str], vars: &[(String, String)]) -> pin_toolkit::Output {
    let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut all = vec!["pin-toolkit"];
    all.extend_from_slice(argv);
    all.extend(["config", "show", "--origin"]);
    run_in(cwd, &all, &pairs).await
}

/// PT-G15, M-C L9 (PD44): in CI the default global file is not read —
/// none of its keys apply, trust keys included — unless a file is named;
/// `--global-config` beats `PIN_TOOLKIT_GLOBAL_CONFIG`; a named file that
/// does not exist is fatal; outside CI a named file replaces the default.
#[tokio::test]
async fn ci_ignores_global_config() {
    let (_dir, home) = home_tree("ci-ignores-global");
    global_toml(&home, GLOBAL);
    write(
        &home,
        "ci/cli.toml",
        "version = 1\nsend-followed-text = true\n",
    );
    write(
        &home,
        "ci/env.toml",
        "version = 1\ntrusted-registries = [\"env.example/x\"]\n",
    );
    let repo = home.join("projects/a");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let cli_f = home.join("ci/cli.toml").display().to_string();
    let env_f = home.join("ci/env.toml").display().to_string();

    let out = show(&repo, &[], &vars(&home, "true", &[])).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let s = &out.stdout;
    assert!(s.starts_with("# ci = true  # CI\n"), "{s}");
    assert!(
        s.contains("# config.global-file = \"none\"  # not read in CI (PD44)\n"),
        "{s}"
    );
    assert!(s.contains("trusted-groups = []  # default\n"), "{s}");
    assert!(s.contains("send-followed-text = false  # default\n"), "{s}");
    assert!(
        !s.contains("reg.example/team") && !s.contains("gitlab.example.com"),
        "{s}"
    );

    // Named by the env, then by the flag too: the flag wins.
    let env = vars(&home, "true", &[("PIN_TOOLKIT_GLOBAL_CONFIG", &env_f)]);
    let out = show(&repo, &[], &env).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("env.toml\"  # env\n"), "{}", out.stdout);
    assert!(out.stdout.contains("env.example/x"), "{}", out.stdout);
    let out = show(&repo, &["--global-config", &cli_f], &env).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("cli.toml\"  # cli\n"), "{}", out.stdout);
    assert!(
        out.stdout.contains("send-followed-text = true  # global\n"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("env.example/x"), "{}", out.stdout);

    // A named file that does not exist: fatal, nothing on stdout.
    let gone = home.join("ci/gone.toml").display().to_string();
    for env in [
        vars(&home, "true", &[("PIN_TOOLKIT_GLOBAL_CONFIG", &gone)]),
        vars(&home, "", &[]),
    ] {
        let out = show(&repo, &["--global-config", &gone], &env).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
        assert!(
            out.stderr.contains("config file not found: "),
            "{}",
            out.stderr
        );
    }

    // Outside CI a named file replaces the default.
    let out = show(&repo, &["--global-config", &cli_f], &vars(&home, "", &[])).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("send-followed-text = true  # global\n"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("trusted-groups = []  # default\n"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("reg.example/team"), "{}", out.stdout);
    // Without one the default applies there.
    let out = show(&repo, &[], &vars(&home, "", &[])).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("reg.example/team"), "{}", out.stdout);
}

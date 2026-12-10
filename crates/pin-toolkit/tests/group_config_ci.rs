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

/// T35e (D607): `PIN_TOOLKIT_GLOBAL_CONFIG` must be an absolute path. A
/// relative one is a config error (exit 2, nothing on stdout) naming the
/// variable, not its value, even where the cwd holds that file, in and
/// out of CI; `--global-config` stays relative to the cwd.
#[tokio::test]
async fn env_global_config_must_be_absolute() {
    let (_dir, home) = home_tree("env-global-absolute");
    let repo = home.join("projects/a");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    write(
        &repo,
        "pin-global.toml",
        "version = 1\nsend-followed-text = true\n",
    );
    let named = [("PIN_TOOLKIT_GLOBAL_CONFIG", "pin-global.toml")];
    for ci in ["", "true"] {
        let out = show(&repo, &[], &vars(&home, ci, &named)).await;
        assert_eq!(
            (out.code, out.stdout.as_str()),
            (2, ""),
            "{ci}: {}",
            out.stderr
        );
        let want = "PIN_TOOLKIT_GLOBAL_CONFIG: expected an absolute path";
        assert!(out.stderr.contains(want), "{ci}: {}", out.stderr);
        assert!(!out.stderr.contains("pin-global"), "{ci}: {}", out.stderr);
    }
    let flag = ["--global-config", "pin-global.toml"];
    let out = show(&repo, &flag, &vars(&home, "", &[])).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let read = "send-followed-text = true  # global\n";
    assert!(out.stdout.contains(read), "{}", out.stdout);
}

/// A repository at `home/projects/app` whose file turns on a remote read
/// (`own-path-api`, origin on `gitlab.example.com`), as `remote_gate.rs`.
#[cfg(feature = "gitlab-ci")]
fn widening_app(home: &Path) -> std::path::PathBuf {
    let app = home.join("projects/app");
    std::fs::create_dir_all(app.join(".git")).unwrap();
    write(
        &app,
        ".gitlab-ci.yml",
        "image: registry.example.com/group/app/x:1.0\n",
    );
    let repo = "version = 1\nown-path-api = true\n[[pin.rules]]\nwhose = \"own\"\nupdate = true\n";
    write(&app, ".pin-toolkit.toml", repo);
    support::origin(&app, "https://gitlab.example.com/group/app.git");
    app
}

/// A run of `argv` in `cwd`, not interactive, every request refused at
/// once (a closed local port): only its messages matter.
#[cfg(feature = "gitlab-ci")]
async fn run_offline(cwd: &Path, argv: &[&str], vars: &[(String, String)]) -> pin_toolkit::Output {
    let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut all = vec!["pin-toolkit"];
    all.extend_from_slice(argv);
    let term = support::ScriptedTerminal::with(false, false, &[]);
    support::run_term(cwd, &all, &pairs, &term, |env| {
        let closed = "http://127.0.0.1:9".to_string();
        (env.base_urls.registry).insert("registry.example.com".into(), closed.clone());
        (env.base_urls.gitlab).insert("gitlab.example.com".into(), format!("{closed}/api/v4"));
    })
    .await
}

/// PT-G15, D522 (review M2): every reader of the global file follows the
/// source. Outside CI, `--global-config F` under `ask-once` with no
/// terminal: the hint names F, not the default path. In CI, unnamed,
/// with a default global file: the `-v` note says it was not read.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn global_config_flag_names_file_read() {
    let (_dir, home) = home_tree("global-flag-names-file");
    let default = global_toml(&home, "version = 1\n");
    let named = "version = 1\ngitlab-host = \"gitlab.example.com\"\n\
        [repo-remote-reads]\nmode = \"ask-once\"\n";
    write(&home, "ci/pin-global.toml", named);
    let f = home.join("ci/pin-global.toml").display().to_string();
    let app = widening_app(&home);

    let out = run_offline(&app, &["--global-config", &f], &vars(&home, "", &[])).await;
    let hint = format!("add a [[repo-remote-reads.allow]] entry for it to {f};");
    assert!(out.stderr.contains(&hint), "{}", out.stderr);
    assert!(
        !out.stderr.contains(&default.display().to_string()),
        "{}",
        out.stderr
    );

    let out = run_offline(&app, &["-v"], &vars(&home, "true", &[])).await;
    let note = "global config ignored in CI (name it with --global-config or \
        PIN_TOOLKIT_GLOBAL_CONFIG)";
    let lines: Vec<&str> = out.stderr.lines().filter(|l| l.contains(note)).collect();
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(lines[0].contains("config.toml"), "{}", out.stderr);
    // Without `-v` the note is not shown.
    let out = run_offline(&app, &[], &vars(&home, "true", &[])).await;
    assert!(!out.stderr.contains(note), "{}", out.stderr);
}

/// A global config trusting `~/projects` (G).
const TRUSTED: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n";
const STYLE_OFF: &str = "version = 1\n[pin]\nstyle = \"off\"\n";
const STYLE_APPLIED: &str = "pin.style = \"off\"  # group\n";

/// `home/projects` (G) with a group file and a repository `G/a` (no CI
/// file: a `-v` run reads no registry), plus a default global trusting G.
/// Returns (G, a, the default global's path).
fn group_tree(home: &Path) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let default = global_toml(home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", STYLE_OFF);
    let a = g.join("a");
    std::fs::create_dir_all(a.join(".git")).unwrap();
    (g, a, default)
}

/// A named global at `home/ci/pin-global.toml` with `text`; its path.
fn named_global(home: &Path, text: &str) -> String {
    write(home, "ci/pin-global.toml", text);
    home.join("ci/pin-global.toml").display().to_string()
}

/// PT-G10, D263 (P §6.1 condition 6): the PT-G1 tree with `CI=true`: the
/// group file does not apply — unnamed (the default global is unread, so
/// nothing trusts G) and named without the opt-in; `-v` gives one note
/// naming the file, `config show` starts with `# ci = true  # CI`.
/// `CI=false`, `CI=0` and `CI=` behave as unset: the group applies.
#[tokio::test]
async fn ci_ignores_group_config() {
    let (_dir, home) = home_tree("ci-ignores-group");
    let (_g, a, _) = group_tree(&home);
    let named = named_global(&home, TRUSTED);

    // Not CI: applied, no `# ci` line.
    let out = show(&a, &[], &vars(&home, "", &[])).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains(STYLE_APPLIED), "{}", out.stdout);
    assert!(!out.stdout.contains("# ci = "), "{}", out.stdout);

    // CI unnamed, and CI with a named global that trusts G but no opt-in.
    let note = "group config ignored in CI";
    for argv in [&[][..], &["--global-config", &named][..]] {
        let out = show(&a, argv, &vars(&home, "true", &[])).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
        assert!(
            out.stdout.starts_with("# ci = true  # CI\n"),
            "{}",
            out.stdout
        );
        assert!(!out.stdout.contains("# group"), "{}", out.stdout);
        assert!(
            out.stdout
                .contains("# config.group-files = []  # default\n"),
            "{}",
            out.stdout
        );
        let mut all = vec!["-v"];
        all.extend_from_slice(argv);
        let out = run_in(
            &a,
            &[&["pin-toolkit"][..], &all].concat(),
            &pairs(&vars(&home, "true", &[])),
        )
        .await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(out.stderr.matches(note).count(), 1, "{}", out.stderr);
        let line = out.stderr.lines().find(|l| l.contains(note)).unwrap();
        assert!(line.contains(".pin-toolkit.toml"), "{line}");
        // Not shown without `-v`.
        let out = run_in(
            &a,
            &[&["pin-toolkit"][..], argv].concat(),
            &pairs(&vars(&home, "true", &[])),
        )
        .await;
        assert!(!out.stderr.contains(note), "{}", out.stderr);
    }

    // `CI` values that are not CI: the default global is read, G applies.
    for ci in ["false", "0", ""] {
        let out = show(&a, &[], &vars(&home, ci, &[])).await;
        assert_eq!(out.code, 0, "CI={ci:?}: {}", out.stderr);
        assert!(
            out.stdout.contains(STYLE_APPLIED),
            "CI={ci:?}: {}",
            out.stdout
        );
        assert!(!out.stdout.contains("# ci = "), "CI={ci:?}: {}", out.stdout);
    }
}

fn pairs(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(k, x)| (k.as_str(), x.as_str())).collect()
}

/// PT-G13 (D519, D536): a `trusted-groups` entry that is relative (form,
/// checked when the file is parsed) or not below `$HOME` (`/etc`, checked
/// when a run resolves it) is a global config error: exit 2, nothing on
/// stdout, the entry named. A relative entry that would resolve below
/// `$HOME` from the process's cwd is refused all the same (trust must not
/// depend on the cwd); `config check --global` checks the form only.
#[tokio::test]
async fn trusted_groups_entry_rules() {
    let (dir, home) = home_tree("trusted-groups-entry-rules");
    let a = home.join("projects/a");
    std::fs::create_dir_all(a.join(".git")).unwrap();
    // The tests run with the crate folder as cwd: this entry, relative to
    // it, names `home/projects`.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let below_home = home.join("projects");
    let cwd_relative = match below_home.strip_prefix(manifest) {
        Ok(rel) => rel.display().to_string(),
        Err(_) => panic!(
            "{} is not below {}",
            below_home.display(),
            manifest.display()
        ),
    };
    assert_eq!(
        std::env::current_dir().unwrap().canonicalize().unwrap(),
        manifest
    );
    for (entry, why) in [
        ("relative/x", "form"),
        (cwd_relative.as_str(), "relative, below HOME from the cwd"),
        ("/etc", "below HOME"),
        ("~", "form"),
        ("~/../x", "form"),
    ] {
        let text = format!("version = 1\ntrusted-groups = [\"{entry}\"]\n");
        global_toml(&home, &text);
        let out = show(&a, &[], &vars(&home, "", &[])).await;
        let ctx = format!("{entry} ({why}): {}", out.stderr);
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{ctx}");
        // D599: named by index, the entry value is not echoed.
        let want = "trusted-groups[0] must be a folder below $HOME";
        assert!(out.stderr.contains(want), "{ctx}");
        assert!(!out.stderr.contains(&format!("`{entry}`")), "{ctx}");
        assert!(out.stderr.contains("config.toml"), "{ctx}");
        if why.starts_with("form") || why.starts_with("relative") {
            // The form is checked at parse time, so `check --global` too.
            let file = dir.join("check.toml");
            std::fs::write(&file, &text).unwrap();
            let argv = ["pin-toolkit", "config", "check", "--global", "check.toml"];
            let out = run_in(&dir, &argv, &pairs(&vars(&home, "", &[]))).await;
            assert_eq!(out.code, 2, "{ctx}: {}", out.stdout);
            assert!(out.stderr.contains(want), "{ctx}: {}", out.stderr);
        }
    }
    // A valid list works, so the refusals above are about the entry.
    global_toml(&home, TRUSTED);
    let out = show(&a, &[], &vars(&home, "", &[])).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
}

/// A scenario: label, argv, extra env, whether G's file applies.
type Case<'a> = (&'a str, &'a [&'a str], &'a [(&'a str, &'a str)], bool);

/// Whether `config show --origin` in `a` (CI) shows G's file as applied.
fn applied(out: &pin_toolkit::Output) -> bool {
    out.stdout.contains(STYLE_APPLIED)
        && out
            .stdout
            .contains("# config.group-files = [\"../.pin-toolkit.toml\"]  # group\n")
}

/// PT-G11, PD44 (P §6.1 condition 6): in CI with a named global `F`
/// listing G, group files apply only with the opt-in — `group-config-in-ci
/// = true` in F, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI`, `--group-config-in-ci`
/// — and the later of the flag pair wins; the env and the flags beat F.
/// With no named global the opt-in is not honoured (the default global is
/// unread in CI): one note naming `--global-config`. The key is global-only:
/// in a group file it is a config error.
#[tokio::test]
async fn group_config_in_ci_opt_in() {
    let (_dir, home) = home_tree("group-config-in-ci");
    let (g, a, _) = group_tree(&home);
    let plain = named_global(&home, TRUSTED);
    let opted = format!("{TRUSTED}group-config-in-ci = true\n");
    let opted = {
        write(&home, "ci/opted.toml", &opted);
        home.join("ci/opted.toml").display().to_string()
    };
    let (env_on, env_off) = (
        [("PIN_TOOLKIT_GROUP_CONFIG_IN_CI", "true")],
        [("PIN_TOOLKIT_GROUP_CONFIG_IN_CI", "false")],
    );
    let (on, off) = ("--group-config-in-ci", "--no-group-config-in-ci");
    #[rustfmt::skip]
    let cases: [Case; 11] = [
        ("no opt-in", &["--global-config", &plain], &[], false),
        ("opt-in in F", &["--global-config", &opted], &[], true),
        ("env", &["--global-config", &plain], &env_on, true),
        ("flag", &["--global-config", &plain, on], &[], true),
        ("flag then no-flag", &["--global-config", &plain, on, off], &[], false),
        ("no-flag then flag", &["--global-config", &plain, off, on], &[], true),
        ("F opted, no-flag", &["--global-config", &opted, off], &[], false),
        ("F opted, env false", &["--global-config", &opted], &env_off, false),
        ("env on, no-flag", &["--global-config", &plain, off], &env_on, false),
        ("env names F", &[], &[("PIN_TOOLKIT_GLOBAL_CONFIG", &opted)], true),
        ("env names F, env off", &[], &[("PIN_TOOLKIT_GLOBAL_CONFIG", &opted),
            ("PIN_TOOLKIT_GROUP_CONFIG_IN_CI", "false")], false),
    ];
    for (what, argv, extra, want) in cases {
        let out = show(&a, argv, &vars(&home, "true", extra)).await;
        assert_eq!(out.code, 0, "{what}: {}", out.stderr);
        assert_eq!(applied(&out), want, "{what}:\n{}", out.stdout);
        if !want {
            assert!(!out.stdout.contains("# group"), "{what}:\n{}", out.stdout);
        }
    }

    // No named global: the opt-in (env, flag) is not honoured, even where
    // the default global trusts G and sets it; one note names the flag.
    global_toml(&home, &format!("{TRUSTED}group-config-in-ci = true\n"));
    let note = "group config ignored in CI (it needs group-config-in-ci and a global config \
        named with --global-config";
    for (what, argv, extra) in [
        ("default global", &[][..], &[][..]),
        ("env", &[], &env_on[..]),
        ("flag", &[on][..], &[]),
    ] {
        let out = show(&a, argv, &vars(&home, "true", extra)).await;
        assert_eq!(out.code, 0, "{what}: {}", out.stderr);
        assert!(!applied(&out), "{what}:\n{}", out.stdout);
        let mut all = vec!["pin-toolkit", "-v"];
        all.extend_from_slice(argv);
        let vs = vars(&home, "true", extra);
        let out = run_in(&a, &all, &pairs(&vs)).await;
        assert_eq!(out.code, 0, "{what}: {}", out.stderr);
        assert_eq!(
            out.stderr.matches(note).count(),
            1,
            "{what}: {}",
            out.stderr
        );
    }

    // The key in a group file: a config error naming key and layer.
    write(
        &g,
        ".pin-toolkit.toml",
        "version = 1\ngroup-config-in-ci = true\n[pin]\nstyle = \"off\"\n",
    );
    for (what, argv, ci) in [
        ("CI, opted", &["--global-config", &opted][..], "true"),
        ("local", &[][..], ""),
    ] {
        let out = show(&a, argv, &vars(&home, ci, &[])).await;
        assert_eq!(
            (out.code, out.stdout.as_str()),
            (2, ""),
            "{what}: {}",
            out.stderr
        );
        let want = ".pin-toolkit.toml: `group-config-in-ci` is a global-only key; it is not \
            allowed in a group config";
        assert!(out.stderr.contains(want), "{what}: {}", out.stderr);
    }
}

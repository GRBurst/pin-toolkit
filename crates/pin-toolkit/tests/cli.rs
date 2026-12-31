//! The CLI front-end through `execute` (spec §6.6).

mod support;

use std::path::Path;

use support::{no_summary, repo, run_in, write};

/// The `helm` lines of `pin-toolkit plugins` (M8a.T16): its `state` and
/// its kinds when it is built, else `not in this build`.
#[cfg(feature = "gitlab-ci")]
fn helm_listing(state: &str) -> String {
    if !cfg!(feature = "helm") {
        return "helm: not in this build\n".into();
    }
    let mut out = format!("helm: {state}\n");
    for k in pin_helm::KINDS {
        out.push_str(&format!("  {}: on — {}\n", k.id, k.help));
    }
    out
}

#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn plugins_lists_compiled_and_known() {
    let root = repo("cli-plugins");
    let out = run_in(&root, &["pin-toolkit", "plugins"], &[]).await;
    let mut expected = String::from("gitlab-ci: enabled\n");
    for k in pin_gitlab_ci::KINDS {
        expected.push_str(&format!("  {}: on — {}\n", k.id, k.help));
    }
    expected.push_str(&helm_listing("enabled"));
    expected.push_str("github-actions: not in this build\n");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, expected);
    assert_eq!(out.stderr, "");
}

/// M5d final L3: `plugins` explains a run whose `only` names a plugin that
/// is not in this build instead of failing like that run: exit 0, the
/// listing (gitlab-ci disabled by `only`), a note on stderr. An unknown id
/// stays an error.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn plugins_notes_an_unbuilt_only_plugin() {
    let root = repo("cli-plugins-only-unbuilt");
    let mut expected = String::from("gitlab-ci: disabled\n");
    for k in pin_gitlab_ci::KINDS {
        expected.push_str(&format!("  {}: on — {}\n", k.id, k.help));
    }
    expected.push_str(&helm_listing("disabled"));
    expected.push_str("github-actions: not in this build\n");
    let note = "pin-toolkit: warning: plugin github-actions not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)\n";
    type Row<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);
    let rows: [Row; 3] = [
        (&["pin-toolkit", "--only", "github-actions", "plugins"], &[]),
        (&["pin-toolkit", "plugins", "--only", "github-actions"], &[]),
        (
            &["pin-toolkit", "plugins"],
            &[("PIN_TOOLKIT_ONLY", "github-actions")],
        ),
    ];
    for (argv, vars) in rows {
        let out = run_in(&root, argv, vars).await;
        assert_eq!(
            (out.code, out.stdout.as_str(), out.stderr.as_str()),
            (0, expected.as_str(), note),
            "{argv:?} {vars:?}"
        );
    }
    let out = run_in(&root, &["pin-toolkit", "--only", "nope", "plugins"], &[]).await;
    assert_eq!(out.code, 2, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");
}

#[cfg(not(feature = "gitlab-ci"))]
#[tokio::test]
async fn plugins_without_gitlab_ci() {
    let root = repo("cli-plugins-nodefault");
    let out = run_in(&root, &["pin-toolkit", "plugins"], &[]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout.lines().next(),
        Some("gitlab-ci: not in this build")
    );
}

#[tokio::test]
async fn usage_error_exits_2() {
    let root = repo("cli-usage");
    let out = run_in(&root, &["pin-toolkit", "--bogus"], &[]).await;
    assert_eq!(out.code, 2);
    assert!(out.stderr.starts_with("error:"), "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");

    let out = run_in(&root, &["pin-toolkit", "--help"], &[]).await;
    assert_eq!(out.code, 0);
    assert!(
        out.stdout.contains("Usage: pin-toolkit"),
        "stdout: {}",
        out.stdout
    );
    // M5d final N3: no Helm in the about text until the helm plugin (M7).
    assert!(
        out.stdout.starts_with("Pin CI references to immutable ids")
            && !out.stdout.contains("Helm"),
        "stdout: {}",
        out.stdout
    );
    // M5e' M4: the primary host's precedence names `GITLAB_URI` (K.T13:
    // the line is the registry doc of `gitlab-host`).
    assert!(
        out.stdout
            .contains("else the GITLAB_URI host, else CI_SERVER_HOST")
            && out.stdout.contains("default gitlab.com"),
        "stdout: {}",
        out.stdout
    );
    // Decision 20 (security review L4): where GITLAB_TOKEN goes without
    // the global file's `gitlab-host`.
    assert!(
        out.stdout.contains(
            "Do not read the global or repo config file (GITLAB_TOKEN then goes to the \
             primary host from flag/env, GITLAB_URI or CI_SERVER_HOST, else gitlab.com)"
        ),
        "stdout: {}",
        out.stdout
    );
    assert_eq!(out.stderr, "");

    let out = run_in(&root, &["pin-toolkit", "--version"], &[]).await;
    let want = format!("pin-toolkit {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!((out.code, out.stdout.as_str()), (0, want.as_str()));
}

// ---- `config show` (M5e', design S5) ---------------------------------------

/// Every credential-ish variable a run reads (the registry and GitLab
/// ones, and the ones the host bindings below name), all holding a secret.
/// `config show` prints variable NAMES only, never these values.
const SECRETS: &[(&str, &str)] = &[
    ("GITLAB_TOKEN", "glpat-SECRET-VALUE-1"),
    ("CI_JOB_TOKEN", "job-SECRET-VALUE-2"),
    ("DOCKERHUB_USER", "user-SECRET-VALUE-3"),
    ("DOCKERHUB_TOKEN", "dh-SECRET-VALUE-4"),
    ("GITHUB_TOKEN", "ghp-SECRET-VALUE-5"),
    ("GITLAB_EXAMPLE_TOKEN", "glpat-SECRET-VALUE-6"),
    ("CHARTS_USER", "charts-SECRET-VALUE-7"),
    ("CHARTS_PASSWORD", "hunter2-SECRET-VALUE-8"),
];

/// [`run_in`] with [`SECRETS`] added to `vars`; fails if any secret value
/// reaches stdout or stderr, whatever else the test asserts.
async fn run_config(cwd: &Path, argv: &[&str], vars: &[(&str, &str)]) -> pin_toolkit::Output {
    let all: Vec<(&str, &str)> = vars.iter().chain(SECRETS).copied().collect();
    let out = run_in(cwd, argv, &all).await;
    assert!(
        !out.stdout.contains("SECRET-VALUE") && !out.stderr.contains("SECRET-VALUE"),
        "a secret value leaked: {argv:?}\nstdout: {}\nstderr: {}",
        out.stdout,
        out.stderr
    );
    out
}

/// The `plugins.gitlab-ci.*` lines of a default config (what a build with
/// the plugin prints; empty without it).
fn gitlab_ci_defaults() -> &'static str {
    if cfg!(feature = "gitlab-ci") {
        concat!(
            "plugins.gitlab-ci.run = true\n",
            "plugins.gitlab-ci.files = [\".gitlab-ci.yml\", \"**/*.gitlab-ci.yml\", \".gitlab/ci/**/*.yml\"]\n",
            "plugins.gitlab-ci.ignore = []\n",
            "plugins.gitlab-ci.image-paths = []\n",
            "plugins.gitlab-ci.gitlab-hosts = []\n",
            "plugins.gitlab-ci.follow = true\n",
            "plugins.gitlab-ci.api-includes = false\n",
            "plugins.gitlab-ci.api-sources = false\n",
            "plugins.gitlab-ci.check-upstream = false\n",
        )
    } else {
        ""
    }
}

/// The `plugins.helm.*` lines of a default config (what a build with the
/// plugin prints; empty without it).
fn helm_defaults() -> &'static str {
    if cfg!(feature = "helm") {
        concat!(
            "plugins.helm.run = true\n",
            "plugins.helm.files = [\"**/Chart.yaml\", \"**/requirements.yaml\", \"**/values.yaml\", \"**/values.yml\", \"**/values[-.]*.yaml\", \"**/values[-.]*.yml\"]\n",
            "plugins.helm.ignore = []\n",
            "plugins.helm.values.tag-digest = true\n",
        )
    } else {
        ""
    }
}

/// No config file at all: the defaults, `none` for both files, the host
/// `gitlab.com`; nothing on stderr.
#[tokio::test]
async fn config_show_prints_defaults() {
    let root = repo("cli-config-show-defaults");
    let out = run_config(&root, &["pin-toolkit", "config", "show"], &[]).await;
    let units = pin_core::keys::DEFAULT_PROJECT_UNITS;
    let want = format!(
        "# config.global-file = \"none\"\n\
         # config.group-files = []\n\
         # config.repo-file = \"none\"\n\
         # state.remote-reads-file = \"none\"\n\
         pin.style = \"digest\"\n\
         pin.update = false\n\
         pin.update-major = false\n\
         pin.min-age-days = 0\n\
         pin.release-age-unknown = \"allow\"\n\
         pin.release-age-releases = true\n\
         pin.release-age-undated = \"unknown\"\n\
         pin.own = []\n\
         pin.rules = []\n\
         pin.resolve-anyway.different-artifacts = false\n\
         pin.resolve-anyway.different-artifacts-match = \"\"\n\
         pin.resolve-anyway.other-readers = false\n\
         pin.resolve-anyway.other-readers-match = \"\"\n\
         pin.resolve-anyway.outside-run = false\n\
         pin.resolve-anyway.outside-run-match = \"\"\n\
         pin.resolve-anyway.followed-definition = false\n\
         pin.resolve-anyway.followed-definition-match = \"\"\n\
         pin.resolve-anyway.unseen-include = false\n\
         pin.resolve-anyway.unseen-include-match = \"\"\n\
         moved-tags.git-exact = \"block\"\n\
         moved-tags.image-exact = \"warn\"\n\
         moved-tags.floating = \"quiet\"\n\
         moved-tags.rules = []\n\
         # moved-tags.accept = false\n\
         concurrency = 4\n\
         walk.gitignore = true\n\
         strict-resolution = true\n\
         json = false\n\
         verbosity = \"default\"\n\
         summary = true\n\
         trusted-groups = []\n\
         group-config-in-ci = false\n\
         trusted-registries = []\n\
         trust-gitlab-registry = false\n\
         own-path-api = false\n\
         send-followed-text = false\n\
         repo-remote-reads.mode = \"allow\"\n\
         repo-remote-reads.allow = []\n\
         repo-remote-reads.deny = []\n\
         limits.tag-list-pages = 1000\n\
         limits.tag-list-mib = 64\n\
         limits.response-mib = 32\n\
         limits.project-units = {units}\n\
         limits.http-timeout-secs = 30\n\
         limits.helper-timeout-secs = 30\n\
         limits.retry-attempts = 4\n\
         limits.retry-base-ms = 1000\n\
         limits.retry-cap-ms = 8000\n\
         limits.retry-budget-secs = 60\n\
         limits.retry-after-max-secs = 30\n\
         gitlab-host = \"gitlab.com\"\n\
         # remote-read-hosts = []\n\
         {}{}",
        gitlab_ci_defaults(),
        helm_defaults()
    );
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, want.as_str(), "")
    );
}

/// The global file's `json`/`concurrency`/`[hosts]` and the repo file's
/// update/release-age/plugin keys; the bound token's VALUE is never printed
/// (only the env var NAME).
#[tokio::test]
async fn config_show_prints_global_and_repo_values() {
    let root = repo("cli-config-show-values");
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\njson = true\nconcurrency = 3\n\
         [hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"GITLAB_EXAMPLE_TOKEN\"\n\
         [hosts.\"charts.example.com\"]\nkind = \"helm-repo\"\n\
         username-env = \"CHARTS_USER\"\npassword-env = \"CHARTS_PASSWORD\"\n\
         [hosts.\"registry.example.com\"]\nkind = \"oci\"\nca-file = \"/etc/ssl/corp-ca.pem\"\n",
    );
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = true\nupdate-major = true\n\
         min-age-days = 7\nrelease-age-unknown = \"block\"\n\
         [plugins.github-actions]\nrun = false\n",
    );
    let xdg = root.join("xdg").display().to_string();
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_config(&root, &["pin-toolkit", "config", "show"], &vars).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stderr, "");
    let units = pin_core::keys::DEFAULT_PROJECT_UNITS;
    let mut want = format!(
        "# config.global-file = \"xdg/pin-toolkit/config.toml\"\n\
         # config.group-files = []\n\
         # config.repo-file = \".pin-toolkit.toml\"\n\
         # state.remote-reads-file = \"none\"\n\
         pin.style = \"digest\"\n\
         pin.update = true\n\
         pin.update-major = true\n\
         pin.min-age-days = 7\n\
         pin.release-age-unknown = \"block\"\n\
         pin.release-age-releases = true\n\
         pin.release-age-undated = \"unknown\"\n\
         pin.own = []\n\
         pin.rules = []\n\
         pin.resolve-anyway.different-artifacts = false\n\
         pin.resolve-anyway.different-artifacts-match = \"\"\n\
         pin.resolve-anyway.other-readers = false\n\
         pin.resolve-anyway.other-readers-match = \"\"\n\
         pin.resolve-anyway.outside-run = false\n\
         pin.resolve-anyway.outside-run-match = \"\"\n\
         pin.resolve-anyway.followed-definition = false\n\
         pin.resolve-anyway.followed-definition-match = \"\"\n\
         pin.resolve-anyway.unseen-include = false\n\
         pin.resolve-anyway.unseen-include-match = \"\"\n\
         moved-tags.git-exact = \"block\"\n\
         moved-tags.image-exact = \"warn\"\n\
         moved-tags.floating = \"quiet\"\n\
         moved-tags.rules = []\n\
         # moved-tags.accept = false\n\
         concurrency = 3\n\
         walk.gitignore = true\n\
         strict-resolution = true\n\
         json = true\n\
         verbosity = \"default\"\n\
         summary = true\n\
         trusted-groups = []\n\
         group-config-in-ci = false\n\
         trusted-registries = []\n\
         trust-gitlab-registry = false\n\
         own-path-api = false\n\
         send-followed-text = false\n\
         repo-remote-reads.mode = \"allow\"\n\
         repo-remote-reads.allow = []\n\
         repo-remote-reads.deny = []\n\
         limits.tag-list-pages = 1000\n\
         limits.tag-list-mib = 64\n\
         limits.response-mib = 32\n\
         limits.project-units = {units}\n\
         limits.http-timeout-secs = 30\n\
         limits.helper-timeout-secs = 30\n\
         limits.retry-attempts = 4\n\
         limits.retry-base-ms = 1000\n\
         limits.retry-cap-ms = 8000\n\
         limits.retry-budget-secs = 60\n\
         limits.retry-after-max-secs = 30\n\
         gitlab-host = \"gitlab.com\"\n\
         # remote-read-hosts = []\n",
    );
    want.push_str(gitlab_ci_defaults());
    want.push_str(helm_defaults());
    want.push_str(
        "plugins.github-actions.run = false\n\
         hosts.\"charts.example.com\".kind = \"helm-repo\"\n\
         hosts.\"charts.example.com\".username-env = \"CHARTS_USER\"\n\
         hosts.\"charts.example.com\".password-env = \"CHARTS_PASSWORD\"\n\
         hosts.\"gitlab.example.com\".kind = \"gitlab\"\n\
         hosts.\"gitlab.example.com\".token-env = \"GITLAB_EXAMPLE_TOKEN\"\n\
         hosts.\"registry.example.com\".kind = \"oci\"\n\
         hosts.\"registry.example.com\".ca-file = \"/etc/ssl/corp-ca.pem\"\n",
    );
    assert_eq!(out.stdout, want);
}

/// The `gitlab-host` line of `pin-toolkit <argv>` in `root`.
async fn gitlab_host_of(root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> String {
    let argv: Vec<&str> = ["pin-toolkit"].iter().chain(argv).copied().collect();
    let out = run_config(root, &argv, vars).await;
    assert_eq!(out.code, 0, "{argv:?} stderr: {}", out.stderr);
    out.stdout
        .lines()
        .find_map(|l| l.strip_prefix("gitlab-host = "))
        .map(String::from)
        .unwrap()
}

/// The primary host as the run would use it: `--gitlab-host` over
/// `GITLAB_URI` over `CI_SERVER_HOST` over `gitlab.com`; `--no-config`
/// shows no file.
#[tokio::test]
async fn config_show_prints_the_effective_primary_host() {
    let root = repo("cli-config-show-host");
    write(&root, ".pin-toolkit.toml", "version = 1\n");
    let host = |argv: &'static [&'static str], vars: &'static [(&'static str, &'static str)]| {
        gitlab_host_of(&root, argv, vars)
    };
    const BOTH: &[(&str, &str)] = &[
        ("GITLAB_URI", "https://uri.example.com/"),
        ("CI_SERVER_HOST", "ci.example.com"),
    ];
    assert_eq!(host(&["config", "show"], &[]).await, "\"gitlab.com\"");
    assert_eq!(
        host(&["config", "show"], &[("CI_SERVER_HOST", "ci.example.com")]).await,
        "\"ci.example.com\""
    );
    assert_eq!(host(&["config", "show"], BOTH).await, "\"uri.example.com\"");
    assert_eq!(
        host(
            &["config", "show", "--gitlab-host", "cli.example.com"],
            BOTH
        )
        .await,
        "\"cli.example.com\""
    );
    assert_eq!(
        host(
            &["config", "show"],
            &[("PIN_TOOLKIT_GITLAB_HOST", "env.example.com")]
        )
        .await,
        "\"env.example.com\""
    );

    let out = run_config(
        &root,
        &["pin-toolkit", "--no-config", "config", "show"],
        &[],
    )
    .await;
    assert!(
        out.stdout
            .starts_with("# config.global-file = \"none\"\n# config.group-files = []\n# config.repo-file = \"none\"\n"),
        "{}",
        out.stdout
    );
}

/// A bad config in any layer or an invalid host env exits 2 with nothing on
/// stdout, like any run (`config show` loads and validates first).
#[tokio::test]
async fn config_show_prints_nothing_on_bad_config() {
    let root = repo("cli-config-show-bad");
    let argv = ["pin-toolkit", "config", "show"];

    let out = run_config(&root, &argv, &[("CI_SERVER_HOST", "bad host!")]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (
            2,
            "",
            "pin-toolkit: CI_SERVER_HOST: invalid GitLab host (expected name[:port])\n"
        )
    );
    let out = run_config(&root, &argv, &[("GITLAB_URI", "https://bad_host/")]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (
            2,
            "",
            "pin-toolkit: GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])\n"
        )
    );

    write(&root, ".pin-toolkit.toml", "version = 2\n");
    let out = run_config(&root, &argv, &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert!(
        out.stderr.starts_with("pin-toolkit: .pin-toolkit.toml: "),
        "stderr: {}",
        out.stderr
    );

    write(&root, ".pin-toolkit.toml", "version = 1\n");
    write(&root, "xdg/pin-toolkit/config.toml", "version = 2\n");
    let xdg = root.join("xdg").display().to_string();
    let out = run_config(&root, &argv, &[("XDG_CONFIG_HOME", xdg.as_str())]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (
            2,
            "",
            "pin-toolkit: xdg/pin-toolkit/config.toml: unsupported version (expected 1)\n"
        )
    );

    let out = run_config(&root, &argv, &[("PIN_TOOLKIT_CONCURRENCY", "x")]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
}

/// `--only`/`--skip` do not combine with the subcommand (exit 2); the env
/// `PIN_TOOLKIT_ONLY`/`SKIP` are ignored, even an unknown plugin id.
#[tokio::test]
async fn config_show_prints_rejects_only_skip_ignores_their_env() {
    let root = repo("cli-config-show-only");
    for flag in ["--only", "--skip"] {
        for argv in [
            ["pin-toolkit", "config", "show", flag, "gitlab-ci"],
            ["pin-toolkit", flag, "gitlab-ci", "config", "show"],
        ] {
            let out = run_config(&root, &argv, &[]).await;
            assert_eq!(
                (out.code, out.stdout.as_str(), out.stderr.as_str()),
                (
                    2,
                    "",
                    "pin-toolkit: --only/--skip cannot be combined with `config show`\n"
                ),
                "{argv:?}"
            );
        }
    }
    let plain = run_config(&root, &["pin-toolkit", "config", "show"], &[]).await;
    let vars = [
        ("PIN_TOOLKIT_ONLY", "nope"),
        ("PIN_TOOLKIT_SKIP", "gitlab-ci"),
    ];
    let out = run_config(&root, &["pin-toolkit", "config", "show"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert_eq!(out.stdout, plain.stdout, "env ONLY/SKIP change nothing");
}

/// `config show` walks no file and resolves nothing: a scannable file is
/// left alone and no report is printed (no resolver is built, so no
/// network).
#[tokio::test]
async fn config_show_prints_config_only_no_run() {
    let root = repo("cli-config-show-norun");
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let out = run_config(&root, &["pin-toolkit", "config", "show", "--update"], &[]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.contains("pin.update = true\n"), "{}", out.stdout);
    assert!(!out.stdout.contains("pinned:"), "no report: {}", out.stdout);
    assert_eq!(
        std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap(),
        "image: alpine:3.20\n"
    );
}

/// `./config` (and a `config` after a path) is a path, not the subcommand:
/// a normal run, whether or not the file exists, never prints the
/// configuration.
#[tokio::test]
async fn config_show_is_not_run_for_a_config_path() {
    let root = repo("cli-config-show-path");
    for argv in [
        &["pin-toolkit", "./config"][..],
        &["pin-toolkit", "./config", "config", "show"],
    ] {
        // No such file.
        let out = run_config(&root, argv, &[]).await;
        assert!(
            !out.stdout.contains("config.global-file") && !out.stdout.contains("config.repo-file"),
            "{argv:?}: {}",
            out.stdout
        );
        assert_eq!(out.code, 2, "{argv:?}: a missing path is a usage error");
        assert!(out.stderr.contains("./config"), "{argv:?}: {}", out.stderr);
    }
    // A file named `config` with nothing to pin: a normal run, no listing.
    write(&root, "config", "image: alpine\n");
    let out = run_config(&root, &["pin-toolkit", "./config"], &[]).await;
    assert!(
        !out.stdout.contains("config.global-file") && !out.stdout.contains("config.repo-file"),
        "{}",
        out.stdout
    );
}

// ---- `config show --origin` (M5e', design S5) ------------------------------

/// Nothing configured: every line says `default`, and the plain output is
/// the origin output without its suffixes.
#[tokio::test]
async fn config_show_origin_defaults() {
    let root = repo("cli-config-show-origin-defaults");
    let plain = run_config(&root, &["pin-toolkit", "config", "show"], &[]).await;
    let out = run_config(&root, &["pin-toolkit", "config", "show", "--origin"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert!(
        out.stdout.lines().count() >= 9 && out.stdout.lines().all(|l| l.ends_with("  # default")),
        "{}",
        out.stdout
    );
    let stripped: String = out
        .stdout
        .lines()
        .map(|l| format!("{}\n", l.strip_suffix("  # default").unwrap()))
        .collect();
    assert_eq!(stripped, plain.stdout, "the suffix is the only difference");
}

/// Every layer end to end: json and `[hosts]` from the global file, update
/// and `ignore` from the repo file, concurrency and the primary host
/// (`GITLAB_URI`) from the env, `--update-major` and `--pin` from the CLI.
/// (`ignore` cannot come from the global file; `global+repo` is pinned by
/// `show::tests::origin_plugin_lists_and_kinds`.)
#[tokio::test]
async fn config_show_origin_global_repo_env_cli() {
    let root = repo("cli-config-show-origin-layers");
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\njson = true\n\
         [hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"GITLAB_EXAMPLE_TOKEN\"\n",
    );
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = true\nmin-age-days = 7\n\
         [plugins.gitlab-ci]\nignore = [\"registry.example.com/legacy/*\"]\n",
    );
    let xdg = root.join("xdg").display().to_string();
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PIN_TOOLKIT_CONCURRENCY", "3"),
        ("GITLAB_URI", "https://uri.example.com/"),
    ];
    let argv = [
        "pin-toolkit",
        "--update-major",
        "--pin",
        "gitlab-ci:include=off",
        "config",
        "show",
        "--origin",
    ];
    let out = run_config(&root, &argv, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(
        lines[..55],
        [
            "# config.global-file = \"xdg/pin-toolkit/config.toml\"  # default",
            "# config.group-files = []  # default",
            "# config.repo-file = \".pin-toolkit.toml\"  # repo",
            "# state.remote-reads-file = \"none\"  # default",
            "pin.style = \"digest\"  # default",
            "pin.update = true  # repo",
            "pin.update-major = true  # cli",
            "pin.min-age-days = 7  # repo",
            "pin.release-age-unknown = \"allow\"  # default",
            "pin.release-age-releases = true  # default",
            "pin.release-age-undated = \"unknown\"  # default",
            "pin.own = []  # default",
            "pin.rules = [{ what = \"gitlab-ci:include\", style = \"off\" }]  # cli",
            "pin.resolve-anyway.different-artifacts = false  # default",
            "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
            "pin.resolve-anyway.other-readers = false  # default",
            "pin.resolve-anyway.other-readers-match = \"\"  # default",
            "pin.resolve-anyway.outside-run = false  # default",
            "pin.resolve-anyway.outside-run-match = \"\"  # default",
            "pin.resolve-anyway.followed-definition = false  # default",
            "pin.resolve-anyway.followed-definition-match = \"\"  # default",
            "pin.resolve-anyway.unseen-include = false  # default",
            "pin.resolve-anyway.unseen-include-match = \"\"  # default",
            "moved-tags.git-exact = \"block\"  # default",
            "moved-tags.image-exact = \"warn\"  # default",
            "moved-tags.floating = \"quiet\"  # default",
            "moved-tags.rules = []  # default",
            "# moved-tags.accept = false  # default",
            "concurrency = 3  # env",
            "walk.gitignore = true  # default",
            "strict-resolution = true  # default",
            "json = true  # global",
            "verbosity = \"default\"  # default",
            "summary = true  # default",
            "trusted-groups = []  # default",
            "group-config-in-ci = false  # default",
            "trusted-registries = []  # default",
            "trust-gitlab-registry = false  # default",
            "own-path-api = false  # default",
            "send-followed-text = false  # default",
            "repo-remote-reads.mode = \"allow\"  # default",
            "repo-remote-reads.allow = []  # default",
            "repo-remote-reads.deny = []  # default",
            "limits.tag-list-pages = 1000  # default",
            "limits.tag-list-mib = 64  # default",
            "limits.response-mib = 32  # default",
            &format!(
                "limits.project-units = {}  # default",
                pin_core::keys::DEFAULT_PROJECT_UNITS
            ),
            "limits.http-timeout-secs = 30  # default",
            "limits.helper-timeout-secs = 30  # default",
            "limits.retry-attempts = 4  # default",
            "limits.retry-base-ms = 1000  # default",
            "limits.retry-cap-ms = 8000  # default",
            "limits.retry-budget-secs = 60  # default",
            "limits.retry-after-max-secs = 30  # default",
            "gitlab-host = \"uri.example.com\"  # env",
        ],
        "{}",
        out.stdout
    );
    let plugin_lines: Vec<&str> = lines[19..]
        .iter()
        .copied()
        .filter(|l| l.starts_with("plugins."))
        .collect();
    let want = r#"plugins.gitlab-ci.ignore = ["registry.example.com/legacy/*"]  # repo"#;
    assert!(plugin_lines.contains(&want), "{want}\n{}", out.stdout);
    #[cfg(feature = "gitlab-ci")]
    for want in [
        "plugins.gitlab-ci.run = true  # default",
        "plugins.gitlab-ci.gitlab-hosts = []  # default",
        "plugins.gitlab-ci.follow = true  # default",
        "plugins.gitlab-ci.api-includes = false  # default",
        "plugins.gitlab-ci.api-sources = false  # default",
        "plugins.gitlab-ci.check-upstream = false  # default",
    ] {
        assert!(plugin_lines.contains(&want), "{want}\n{}", out.stdout);
    }
    assert_eq!(
        lines[lines.len() - 2..],
        [
            "hosts.\"gitlab.example.com\".kind = \"gitlab\"  # global",
            "hosts.\"gitlab.example.com\".token-env = \"GITLAB_EXAMPLE_TOKEN\"  # global",
        ]
    );
}

/// The CLI beats env, repo and global.
#[tokio::test]
async fn config_show_origin_cli_over_env_repo_global() {
    let root = repo("cli-config-show-origin-cli");
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\njson = false\nconcurrency = 2\n",
    );
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[pin]\nupdate = false\nmin-age-days = 7\n",
    );
    let xdg = root.join("xdg").display().to_string();
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PIN_TOOLKIT_JSON", "0"),
        ("PIN_TOOLKIT_MIN_AGE_DAYS", "9"),
        ("PIN_TOOLKIT_CONCURRENCY", "3"),
    ];
    let argv = [
        "pin-toolkit",
        "config",
        "show",
        "--origin",
        "--update",
        "--json",
        "--concurrency",
        "4",
        "--min-age-days",
        "30",
    ];
    let out = run_config(&root, &argv, &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(
        lines[4..47],
        [
            "pin.style = \"digest\"  # default",
            "pin.update = true  # cli",
            "pin.update-major = false  # default",
            "pin.min-age-days = 30  # cli",
            "pin.release-age-unknown = \"allow\"  # default",
            "pin.release-age-releases = true  # default",
            "pin.release-age-undated = \"unknown\"  # default",
            "pin.own = []  # default",
            "pin.rules = []  # default",
            "pin.resolve-anyway.different-artifacts = false  # default",
            "pin.resolve-anyway.different-artifacts-match = \"\"  # default",
            "pin.resolve-anyway.other-readers = false  # default",
            "pin.resolve-anyway.other-readers-match = \"\"  # default",
            "pin.resolve-anyway.outside-run = false  # default",
            "pin.resolve-anyway.outside-run-match = \"\"  # default",
            "pin.resolve-anyway.followed-definition = false  # default",
            "pin.resolve-anyway.followed-definition-match = \"\"  # default",
            "pin.resolve-anyway.unseen-include = false  # default",
            "pin.resolve-anyway.unseen-include-match = \"\"  # default",
            "moved-tags.git-exact = \"block\"  # default",
            "moved-tags.image-exact = \"warn\"  # default",
            "moved-tags.floating = \"quiet\"  # default",
            "moved-tags.rules = []  # default",
            "# moved-tags.accept = false  # default",
            "concurrency = 4  # cli",
            "walk.gitignore = true  # default",
            "strict-resolution = true  # default",
            "json = true  # cli",
            "verbosity = \"default\"  # default",
            "summary = true  # default",
            "trusted-groups = []  # default",
            "group-config-in-ci = false  # default",
            "trusted-registries = []  # default",
            "trust-gitlab-registry = false  # default",
            "own-path-api = false  # default",
            "send-followed-text = false  # default",
            "repo-remote-reads.mode = \"allow\"  # default",
            "repo-remote-reads.allow = []  # default",
            "repo-remote-reads.deny = []  # default",
            "limits.tag-list-pages = 1000  # default",
            "limits.tag-list-mib = 64  # default",
            "limits.response-mib = 32  # default",
            &format!(
                "limits.project-units = {}  # default",
                pin_core::keys::DEFAULT_PROJECT_UNITS
            ),
        ],
        "{}",
        out.stdout
    );
    // Without the CLI the env wins over the files.
    let out = run_config(&root, &["pin-toolkit", "config", "show", "--origin"], &vars).await;
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(
        (lines[5], lines[7], lines[28], lines[31]),
        (
            "pin.update = false  # repo",
            "pin.min-age-days = 9  # env",
            "concurrency = 3  # env",
            "json = false  # env"
        )
    );
}

/// M1.T5: `--no-gitignore` shows as the CLI origin of `walk.gitignore`.
#[tokio::test]
async fn config_show_origin_walk_gitignore() {
    let root = repo("cli-config-show-origin-walk");
    let out = run_config(
        &root,
        &[
            "pin-toolkit",
            "--no-gitignore",
            "config",
            "show",
            "--origin",
        ],
        &[],
    )
    .await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert!(
        out.stdout
            .lines()
            .any(|l| l == "walk.gitignore = false  # cli"),
        "{}",
        out.stdout
    );
}

/// `gitlab-host` says where the primary comes from: `env` for
/// `GITLAB_URI`/`CI_SERVER_HOST`/`PIN_TOOLKIT_GITLAB_HOST`, `cli` for
/// `--gitlab-host`, else `default`.
#[tokio::test]
async fn config_show_origin_gitlab_host() {
    let root = repo("cli-config-show-origin-host");
    let line = |argv: &'static [&'static str], vars: &'static [(&'static str, &'static str)]| {
        let root = root.clone();
        async move {
            let argv: Vec<&str> = ["pin-toolkit", "config", "show", "--origin"]
                .iter()
                .chain(argv)
                .copied()
                .collect();
            let out = run_config(&root, &argv, vars).await;
            assert_eq!(out.code, 0, "{argv:?} stderr: {}", out.stderr);
            out.stdout
                .lines()
                .find(|l| l.starts_with("gitlab-host = "))
                .map(String::from)
                .unwrap()
        }
    };
    assert_eq!(
        line(&[], &[]).await,
        "gitlab-host = \"gitlab.com\"  # default"
    );
    assert_eq!(
        line(&[], &[("GITLAB_URI", "https://uri.example.com:8443/x")]).await,
        "gitlab-host = \"uri.example.com:8443\"  # env"
    );
    assert_eq!(
        line(&[], &[("CI_SERVER_HOST", "ci.example.com")]).await,
        "gitlab-host = \"ci.example.com\"  # env"
    );
    assert_eq!(
        line(&[], &[("GITLAB_URI", "https://gitlab.com/")]).await,
        "gitlab-host = \"gitlab.com\"  # env",
        "an env value, even if it names the default"
    );
    assert_eq!(
        line(&[], &[("PIN_TOOLKIT_GITLAB_HOST", "pt.example.com")]).await,
        "gitlab-host = \"pt.example.com\"  # env"
    );
    assert_eq!(
        line(
            &["--gitlab-host", "cli.example.com"],
            &[("GITLAB_URI", "https://uri.example.com/")]
        )
        .await,
        "gitlab-host = \"cli.example.com\"  # cli"
    );
}

/// `--origin` is a `config show` flag and the rest of the rules hold: bad
/// config exits 2 with nothing on stdout.
#[tokio::test]
async fn config_show_origin_bad_config_exits_2() {
    let root = repo("cli-config-show-origin-bad");
    write(&root, ".pin-toolkit.toml", "version = 2\n");
    let out = run_config(&root, &["pin-toolkit", "config", "show", "--origin"], &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert!(
        out.stderr.starts_with("pin-toolkit: .pin-toolkit.toml: "),
        "stderr: {}",
        out.stderr
    );
    let out = run_config(&root, &["pin-toolkit", "--origin", "config", "show"], &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert!(out.stderr.starts_with("error:"), "stderr: {}", out.stderr);
}

// ---- `--pin [SELECTOR=]STYLE` (M-C.T20, P §8.8, D199) -----------------------

/// D199 (review H3): every bad `--pin` form is one fixed fatal line: exit
/// 2, stdout empty, the value never echoed.
#[tokio::test]
async fn pin_flag_usage_errors() {
    let root = repo("cli-pin-usage");
    let want = "pin-toolkit: --pin expects [SELECTOR=]STYLE (tokens <plugin>[:<kind>], \
                literal|variable|variable-part, own|third-party; style digest|off)\n";
    for v in [
        "own+third-party=off",
        "nope=off",
        "input-default=off",
        "gitlab-ci:include=version",
        "=off",
        "gitlab-ci:include=",
        "gitlab-ci:nokind=off",
        "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
    ] {
        for argv in [
            ["pin-toolkit", "--pin", v, "config", "show"],
            ["pin-toolkit", "--dry-run", "--pin", v, "."],
        ] {
            let out = run_config(&root, &argv, &[]).await;
            assert_eq!(
                (out.code, out.stdout.as_str(), out.stderr.as_str()),
                (2, "", want),
                "{argv:?}"
            );
        }
    }
    let token = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    let out = run_config(&root, &["pin-toolkit", "--pin", token, "plugins"], &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert!(!out.stderr.contains(token), "stderr: {}", out.stderr);
}

/// P §8.8 (D200): `--pin STYLE` is `pin.style` from the CLI, `--pin
/// SELECTOR=STYLE` a CLI rule in `pin.rules`.
#[tokio::test]
async fn pin_flag_shows() {
    let root = repo("cli-pin-shows");
    let argv = [
        "pin-toolkit",
        "config",
        "show",
        "--origin",
        "--pin",
        "third-party=off",
        "--pin",
        "off",
    ];
    let out = run_config(&root, &argv, &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    for want in [
        "pin.style = \"off\"  # cli",
        "pin.rules = [{ whose = \"third-party\", style = \"off\" }]  # cli",
    ] {
        assert!(
            out.stdout.lines().any(|l| l == want),
            "{want}\n{}",
            out.stdout
        );
    }
}

// ---- `config check` (K.T14, D114, §D.4 #17) ---------------------------------

const GLOBAL_FILE: &str = "xdg/pin-toolkit/config.toml";

/// Valid files: stdout `{file}: ok`, exit 0, stderr empty (`--repo` is the
/// default; `--global`/`--repo` conflict).
#[tokio::test]
async fn config_check_accepts_valid_files() {
    let root = repo("cli-config-check-ok");
    write(&root, "ok.toml", "version = 1\n[pin]\nupdate = true\n");
    write(
        &root,
        GLOBAL_FILE,
        "version = 1\njson = true\nconcurrency = 3\n",
    );
    let rows: [&[&str]; 3] = [
        &["config", "check", "ok.toml"],
        &["config", "check", "--repo", "ok.toml"],
        &["config", "check", "--global", GLOBAL_FILE],
    ];
    for argv in rows {
        let file = argv.last().unwrap();
        let out = run_in(&root, &[&["pin-toolkit"][..], argv].concat(), &[]).await;
        assert_eq!(
            (out.code, out.stdout.as_str(), out.stderr.as_str()),
            (0, format!("{file}: ok\n").as_str(), ""),
            "{argv:?}"
        );
    }
    let argv = [
        "pin-toolkit",
        "config",
        "check",
        "--global",
        "--repo",
        "ok.toml",
    ];
    let out = run_in(&root, &argv, &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
}

/// Property: for every bad file, `config check` exits 2 with the stderr of
/// a dry run that loads the same file (one error path, D114), and never
/// echoes the pasted token.
#[tokio::test]
async fn config_check_matches_run_errors() {
    const TOKEN: &str = "glpat-abc";
    let bad: [(bool, &str); 8] = [
        (false, "version = 1\n[update]\nenabled = true\n"),
        (false, "version = 1\njson = true\n"),
        (true, "version = 1\nconcurrency = 0\n"),
        (
            true,
            "version = 1\n[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"glpat-abc\"\n",
        ),
        (
            false,
            "version = 1\n[plugins.helm]\naliases = { s = \"https://u:glpat-abc@charts.example\" }\n",
        ),
        (false, "version = 2\n"),
        (true, "version = 2\n"),
        (false, "version = 1\n[plugins.nope]\nrun = true\n"),
    ];
    for (i, (global, text)) in bad.into_iter().enumerate() {
        let root = repo(&format!("cli-config-check-bad-{i}"));
        let xdg = root.join("xdg").display().to_string();
        let (file, run_argv, run_vars): (&str, Vec<&str>, Vec<(&str, &str)>) = if global {
            (
                GLOBAL_FILE,
                vec!["pin-toolkit", "--dry-run"],
                vec![("XDG_CONFIG_HOME", xdg.as_str())],
            )
        } else {
            (
                "bad.toml",
                vec!["pin-toolkit", "--dry-run", "--config", "bad.toml"],
                vec![],
            )
        };
        write(&root, file, text);
        let run = run_in(&root, &run_argv, &run_vars).await;
        let scope = if global { "--global" } else { "--repo" };
        let check = run_in(&root, &["pin-toolkit", "config", "check", scope, file], &[]).await;
        assert_eq!(
            (run.code, run.stdout.as_str()),
            (2, ""),
            "{text}: {}",
            run.stderr
        );
        assert_eq!(
            (check.code, check.stdout.as_str(), check.stderr.as_str()),
            (2, "", run.stderr.as_str()),
            "{text}"
        );
        assert!(
            check.stderr.starts_with(&format!("pin-toolkit: {file}: ")),
            "{text}: {}",
            check.stderr
        );
        assert!(!check.stderr.contains(TOKEN), "{text}: {}", check.stderr);
    }
}

/// Offline and layer-free: an invalid env value does not matter.
#[tokio::test]
async fn config_check_ignores_env() {
    let root = repo("cli-config-check-env");
    write(&root, "ok.toml", "version = 1\n");
    let vars = [
        ("PIN_TOOLKIT_CONCURRENCY", "0"),
        ("PIN_TOOLKIT_JSON", "maybe"),
    ];
    let out = run_in(&root, &["pin-toolkit", "config", "check", "ok.toml"], &vars).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "ok.toml: ok\n", "")
    );
}

/// Decision 18: `--only`/`--skip` are rejected like with `config show`
/// (a check runs no plugin); an unknown env var is reported once.
#[tokio::test]
async fn config_check_rejects_only_skip_warns_once() {
    let root = repo("cli-config-check-only");
    write(&root, "ok.toml", "version = 1\n");
    let warn = "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n";
    let vars = [("PIN_TOOLKIT_NOPE", "1")];
    for flag in ["--only", "--skip"] {
        for argv in [
            [
                "pin-toolkit",
                "config",
                "check",
                flag,
                "gitlab-ci",
                "ok.toml",
            ],
            [
                "pin-toolkit",
                flag,
                "gitlab-ci",
                "config",
                "check",
                "ok.toml",
            ],
        ] {
            let out = run_in(&root, &argv, &vars).await;
            let want = format!(
                "{warn}pin-toolkit: --only/--skip cannot be combined with `config check`\n"
            );
            assert_eq!(
                (out.code, out.stdout.as_str(), out.stderr.as_str()),
                (2, "", want.as_str()),
                "{argv:?}"
            );
        }
    }
    let out = run_in(&root, &["pin-toolkit", "config", "check", "ok.toml"], &vars).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "ok.toml: ok\n", warn)
    );
}

/// Decision 20 (security review, K.T19b): the unknown-variable warning
/// escapes control characters in the NAME, so an environment cannot forge
/// a stderr line.
#[tokio::test]
async fn unknown_env_warning_escapes_control_characters() {
    let root = repo("cli-unknown-env-escape");
    write(&root, "ok.toml", "version = 1\n");
    let vars = [("PIN_TOOLKIT_X\npin-toolkit: forged\u{1b}[2J", "1")];
    let out = run_in(&root, &["pin-toolkit", "config", "check", "ok.toml"], &vars).await;
    assert_eq!(
        out.stderr,
        "pin-toolkit: warning: ignoring unknown environment variable \
         PIN_TOOLKIT_X\\u{a}pin-toolkit: forged\\u{1b}[2J\n"
    );
}

/// M-O.T18 (PD28, D235): an unknown environment variable is a warning:
/// `pin-toolkit: warning: …`, hidden at `-q`, printed before a fatal line,
/// and exactly once in every mode, also those that return before the run
/// (`config check`, `config schema`, `config show`).
#[tokio::test]
async fn unknown_env_is_a_warning() {
    let root = repo("cli-unknown-env-warning");
    write(&root, "ok.toml", "version = 1\n");
    let warn = "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n";
    let vars = [("PIN_TOOLKIT_NOPE", "1")];
    let out = run_in(&root, &["pin-toolkit"], &vars).await;
    assert_eq!((out.code, no_summary(&out.stderr).as_str()), (0, warn));
    assert!(out.stderr.ends_with(warn), "ends with the warning");
    let out = run_in(&root, &["pin-toolkit", "-q"], &vars).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "-q hides it");
    let fatal = [("PIN_TOOLKIT_NOPE", "1"), ("PIN_TOOLKIT_CONCURRENCY", "0")];
    let out = run_in(&root, &["pin-toolkit"], &fatal).await;
    assert_eq!(out.code, 2, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");
    let (first, rest) = out.stderr.split_once('\n').expect("two lines");
    assert_eq!(
        format!("{first}\n"),
        warn,
        "the warning before the fatal line"
    );
    assert!(
        rest.starts_with("pin-toolkit: ") && rest.ends_with('\n') && !rest.contains(warn),
        "{rest:?}"
    );
    for argv in [
        &["pin-toolkit", "config", "check", "ok.toml"][..],
        &["pin-toolkit", "config", "schema"],
        &["pin-toolkit", "config", "show"],
    ] {
        let out = run_in(&root, argv, &vars).await;
        assert_eq!(out.code, 0, "{argv:?}: {}", out.stderr);
        assert_eq!(out.stderr, warn, "{argv:?}: printed exactly once");
    }
}

/// D225/D226 (final review L3): on the paths with no folded level
/// (`config check`, `config schema`, a fatal before the fold) the command
/// line alone sets the level: `-q` hides the warning, `--debug` wins over
/// `-q`.
#[tokio::test]
async fn early_level_filters_prefold_output() {
    let root = repo("cli-early-level");
    write(&root, "ok.toml", "version = 1\n");
    let warn = "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n";
    let vars = [("PIN_TOOLKIT_NOPE", "1")];
    let out = run_in(
        &root,
        &["pin-toolkit", "-q", "config", "check", "ok.toml"],
        &vars,
    )
    .await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "-q config check");
    let fatal = [("PIN_TOOLKIT_NOPE", "1"), ("PIN_TOOLKIT_CONCURRENCY", "0")];
    let out = run_in(&root, &["pin-toolkit", "-q"], &fatal).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(
        out.stderr.lines().count(),
        1,
        "the fatal line only: {}",
        out.stderr
    );
    assert!(!out.stderr.contains(warn), "{}", out.stderr);
    let out = run_in(
        &root,
        &["pin-toolkit", "--debug", "-q", "config", "schema"],
        &vars,
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains(warn),
        "debug wins over -q: {}",
        out.stderr
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// D225 as amended by D235 (plan review L7): a fatal after the config fold
/// renders the diagnostics at the folded level (here quiet: the fatal line
/// only), a fatal before it at the command line's level.
#[tokio::test]
async fn fatal_after_fold_uses_folded_level() {
    let root = repo("cli-fatal-folded-level");
    write(&root, "a.yml", "x: 1\n");
    let fatal = "pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)\n";
    let warn = "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE\n";
    let argv = ["pin-toolkit", "--repo-root", "a.yml"];
    let quiet = [
        ("PIN_TOOLKIT_VERBOSITY", "quiet"),
        ("PIN_TOOLKIT_NOPE", "1"),
    ];
    let out = run_in(&root, &argv, &quiet).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert_eq!(
        out.stderr, fatal,
        "the folded level (quiet) hides the warning"
    );
    let out = run_in(&root, &argv, &[("PIN_TOOLKIT_NOPE", "1")]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""));
    assert_eq!(out.stderr, format!("{warn}{fatal}"));
}

/// PT-V7 (PD62, D229): `-q` and `-v` conflict: a clap usage error naming
/// both, exit 2, nothing on stdout.
#[tokio::test]
async fn quiet_verbose_conflict() {
    let root = repo("cli-quiet-verbose");
    for argv in [
        &["pin-toolkit", "-q", "-v"][..],
        &["pin-toolkit", "--verbose", "--quiet"],
    ] {
        let out = run_in(&root, argv, &[]).await;
        assert_eq!(out.code, 2, "{argv:?}: {}", out.stderr);
        assert_eq!(out.stdout, "", "{argv:?}");
        assert!(out.stderr.starts_with("error:"), "{argv:?}: {}", out.stderr);
        assert!(
            out.stderr.contains("--quiet") && out.stderr.contains("--verbose"),
            "{argv:?}: {}",
            out.stderr
        );
    }
}

/// PT-V8 (PD62, K D125): `PIN_TOOLKIT_VERBOSITY` takes quiet, default or
/// verbose; a bad value is fatal, exit 2, with the fixed text (the value is
/// not echoed).
#[tokio::test]
async fn verbosity_env_rejects_bad_values() {
    let root = repo("cli-verbosity-env");
    for value in ["debug", "sekrit"] {
        let vars = [("PIN_TOOLKIT_VERBOSITY", value)];
        let out = run_in(&root, &["pin-toolkit"], &vars).await;
        assert_eq!(out.code, 2, "{value}");
        assert_eq!(out.stdout, "", "{value}");
        assert_eq!(
            out.stderr, "pin-toolkit: PIN_TOOLKIT_VERBOSITY: expected quiet, default or verbose\n",
            "{value}"
        );
    }
}

/// Decision 19 (security review N6): `config schema` rejects `--only`/
/// `--skip` like `config check`.
#[tokio::test]
async fn config_schema_rejects_only_skip() {
    let root = repo("cli-config-schema-only");
    for flag in ["--only", "--skip"] {
        for scope in ["--global", "--repo"] {
            let argv = ["pin-toolkit", "config", "schema", scope, flag, "gitlab-ci"];
            let out = run_in(&root, &argv, &[]).await;
            let want = "pin-toolkit: --only/--skip cannot be combined with `config schema`\n";
            assert_eq!(
                (out.code, out.stdout.as_str(), out.stderr.as_str()),
                (2, "", want),
                "{argv:?}"
            );
        }
    }
}

/// L5: a missing file is the run's `--config` message, in both scopes.
#[tokio::test]
async fn config_check_missing_file() {
    let root = repo("cli-config-check-missing");
    let run = run_in(
        &root,
        &["pin-toolkit", "--dry-run", "--config", "nope.toml"],
        &[],
    )
    .await;
    assert_eq!(
        run.stderr,
        "pin-toolkit: config file not found: nope.toml\n"
    );
    for scope in ["--repo", "--global"] {
        let out = run_in(
            &root,
            &["pin-toolkit", "config", "check", scope, "nope.toml"],
            &[],
        )
        .await;
        assert_eq!(
            (out.code, out.stdout.as_str(), out.stderr.as_str()),
            (2, "", run.stderr.as_str()),
            "{scope}"
        );
    }
}

/// K.T18 (D116): the committed schemas are `config schema`'s output.
#[tokio::test]
async fn committed_schemas_match() {
    let root = repo("cli-config-schema");
    for scope in ["global", "repo"] {
        let flag = format!("--{scope}");
        let out = run_in(&root, &["pin-toolkit", "config", "schema", &flag], &[]).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{scope}");
        let rel = format!("schemas/{scope}.schema.json");
        let committed = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(&rel));
        assert!(
            committed.is_ok_and(|c| c == out.stdout),
            "crates/pin-toolkit/{rel} differs from `config schema {flag}`; regenerate it:\n\
             cargo run -q -p pin-toolkit -- config schema {flag} > crates/pin-toolkit/{rel}"
        );
    }
}

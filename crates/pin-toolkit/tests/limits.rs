//! `[limits]` (spec §7.2, D-limits): the tag-list caps are resource limits
//! of the user's machine. They layer global < env < CLI, a repository file
//! may not set them (exit 2), a bad value is exit 2, and a configured cap
//! reaches the registry client end to end.

mod support;

use std::path::Path;

use support::{repo, run_in, write};

/// `config show --origin` in `root` with the global file `xdg` (absolute).
async fn show(root: &Path, extra: &[&str], vars: &[(&str, &str)]) -> pin_toolkit::Output {
    let xdg = root.join("xdg").display().to_string();
    let mut argv = vec!["pin-toolkit"];
    argv.extend_from_slice(extra);
    argv.extend(["config", "show", "--origin"]);
    let mut env = vec![("XDG_CONFIG_HOME", xdg.as_str())];
    env.extend_from_slice(vars);
    run_in(root, &argv, &env).await
}

fn line<'a>(out: &'a pin_toolkit::Output, key: &str) -> &'a str {
    out.stdout
        .lines()
        .find(|l| l.starts_with(&format!("{key} = ")))
        .unwrap_or_else(|| panic!("no {key} in {}", out.stdout))
}

#[tokio::test]
async fn limits_layer_global_env_cli() {
    let root = repo("limits-layers");
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\n[limits]\ntag-list-pages = 2000\nresponse-mib = 16\n",
    );
    let out = show(&root, &[], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out, "limits.tag-list-pages"),
        "limits.tag-list-pages = 2000  # global"
    );
    assert_eq!(
        line(&out, "limits.tag-list-mib"),
        "limits.tag-list-mib = 64  # default"
    );
    assert_eq!(
        line(&out, "limits.response-mib"),
        "limits.response-mib = 16  # global"
    );

    let out = show(
        &root,
        &[],
        &[
            ("PIN_TOOLKIT_TAG_LIST_PAGES", "3000"),
            ("PIN_TOOLKIT_RESPONSE_MIB", "32"),
        ],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out, "limits.tag-list-pages"),
        "limits.tag-list-pages = 3000  # env"
    );
    assert_eq!(
        line(&out, "limits.response-mib"),
        "limits.response-mib = 32  # env"
    );

    let out = show(
        &root,
        &["--tag-list-pages", "4000"],
        &[("PIN_TOOLKIT_TAG_LIST_PAGES", "3000")],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        line(&out, "limits.tag-list-pages"),
        "limits.tag-list-pages = 4000  # cli"
    );
    assert_eq!(
        line(&out, "limits.response-mib"),
        "limits.response-mib = 16  # global"
    );

    let out = show(
        &root,
        &["--tag-list-mib", "512", "--response-mib", "1"],
        &[("PIN_TOOLKIT_TAG_LIST_MIB", "128")],
    )
    .await;
    assert_eq!(
        line(&out, "limits.tag-list-mib"),
        "limits.tag-list-mib = 512  # cli"
    );
    assert_eq!(
        line(&out, "limits.response-mib"),
        "limits.response-mib = 1  # cli"
    );
}

#[tokio::test]
async fn repo_file_may_not_set_limits() {
    let root = repo("limits-repo-file");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[limits]\ntag-list-pages = 5\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!(out.code, 2);
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr.trim_end(),
        "pin-toolkit: .pin-toolkit.toml: `limits` is a global-only key; it is not allowed in a repository config"
    );
}

#[tokio::test]
async fn bad_limit_values_exit_2() {
    let root = repo("limits-bad");
    for (var, value, msg) in [
        (
            "PIN_TOOLKIT_TAG_LIST_PAGES",
            "0",
            "PIN_TOOLKIT_TAG_LIST_PAGES: expected an integer from 1 to 100000",
        ),
        (
            "PIN_TOOLKIT_TAG_LIST_MIB",
            "4097",
            "PIN_TOOLKIT_TAG_LIST_MIB: expected an integer from 1 to 4096",
        ),
        (
            "PIN_TOOLKIT_RESPONSE_MIB",
            "many",
            "PIN_TOOLKIT_RESPONSE_MIB: expected an integer from 1 to 4096",
        ),
    ] {
        let out = run_in(&root, &["pin-toolkit", "config", "show"], &[(var, value)]).await;
        assert_eq!(out.code, 2, "{var}={value}");
        assert!(out.stderr.contains(msg), "{var}={value}: {}", out.stderr);
    }
    let out = run_in(
        &root,
        &["pin-toolkit", "--response-mib", "0", "config", "show"],
        &[],
    )
    .await;
    assert_eq!(out.code, 2);
    assert!(
        out.stderr
            .contains("--response-mib: expected an integer from 1 to 4096")
    );
}

/// V1d2a.T17 (D387, §L L2): `limits.project-units` is checked against
/// `[100 000, 100 000 000]` in the global file, the env and on the command
/// line (exit 2, the layer named); both bounds are accepted.
#[tokio::test]
async fn project_units_bounds_checked() {
    let root = repo("project-units-bounds");
    let range = "expected an integer from 100000 to 100000000";
    let global = |v: &str| format!("version = 1\n[limits]\nproject-units = {v}\n");
    for v in ["0", "99999", "100000001"] {
        write(&root, "xdg/pin-toolkit/config.toml", &global(v));
        let out = show(&root, &[], &[]).await;
        assert_eq!(out.code, 2, "global {v}");
        let msg = format!("limits.project-units: {range}");
        assert!(out.stderr.contains(&msg), "global {v}: {}", out.stderr);
        write(&root, "xdg/pin-toolkit/config.toml", "version = 1\n");
        let out = show(&root, &[], &[("PIN_TOOLKIT_PROJECT_UNITS", v)]).await;
        assert_eq!(out.code, 2, "env {v}");
        let msg = format!("PIN_TOOLKIT_PROJECT_UNITS: {range}");
        assert!(out.stderr.contains(&msg), "env {v}: {}", out.stderr);
        let out = show(&root, &["--project-units", v], &[]).await;
        assert_eq!(out.code, 2, "cli {v}");
        let msg = format!("--project-units: {range}");
        assert!(out.stderr.contains(&msg), "cli {v}: {}", out.stderr);
    }
    for v in ["100000", "100000000"] {
        write(&root, "xdg/pin-toolkit/config.toml", &global(v));
        let out = show(&root, &[], &[]).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "global {v}");
        let want = format!("limits.project-units = {v}  # global");
        assert_eq!(line(&out, "limits.project-units"), want);
    }
}

/// V1d2a.T17: a repository file may not set `limits.project-units` (the
/// existing global-only error).
#[tokio::test]
async fn project_units_global_only() {
    let root = repo("project-units-repo-file");
    write(
        &root,
        ".pin-toolkit.toml",
        "version = 1\n[limits]\nproject-units = 200000\n",
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &[]).await;
    assert_eq!(out.code, 2);
    assert_eq!(
        out.stderr.trim_end(),
        "pin-toolkit: .pin-toolkit.toml: `limits` is a global-only key; it is not allowed in a repository config"
    );
}

/// V1d2a.T17 (§D.1a): `config show` lists `limits.project-units` after
/// `limits.response-mib`: the default, then global < env < CLI.
#[tokio::test]
async fn config_show_project_units() {
    let root = repo("project-units-show");
    let key = "limits.project-units";
    let out = show(&root, &[], &[]).await;
    let default = pin_core::keys::DEFAULT_PROJECT_UNITS;
    assert_eq!(
        line(&out, key),
        format!("limits.project-units = {default}  # default")
    );
    let lines: Vec<&str> = out.stdout.lines().collect();
    let at = |k: &str| lines.iter().position(|l| l.starts_with(&format!("{k} = ")));
    assert_eq!(at(key), at("limits.response-mib").map(|i| i + 1));
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        "version = 1\n[limits]\nproject-units = 300000\n",
    );
    let out = show(&root, &[], &[]).await;
    assert_eq!(line(&out, key), "limits.project-units = 300000  # global");
    let env = [("PIN_TOOLKIT_PROJECT_UNITS", "400000")];
    let out = show(&root, &[], &env).await;
    assert_eq!(line(&out, key), "limits.project-units = 400000  # env");
    let out = show(&root, &["--project-units", "500000"], &env).await;
    assert_eq!(line(&out, key), "limits.project-units = 500000  # cli");
}

/// A registry with three tag-list pages (`n=1000`, then `last=p2`, then
/// `last=p3`, which names no next page) answering `docker.io`.
#[cfg(feature = "gitlab-ci")]
async fn three_page_registry() -> wiremock::MockServer {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let server = MockServer::start().await;
    // The current pin's digest (any method): the run lists tags after it.
    Mock::given(wiremock::matchers::path_regex(
        r"^/v2/library/alpine/manifests/.+$",
    ))
    .respond_with(ResponseTemplate::new(200).insert_header(
        "docker-content-digest",
        format!("sha256:{}", "a".repeat(64)),
    ))
    .mount(&server)
    .await;
    let link = |last: &str| {
        ResponseTemplate::new(200).insert_header(
            "link",
            format!(
                r#"<{}/v2/library/alpine/tags/list?last={last}>; rel="next""#,
                server.uri()
            ),
        )
    };
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("n", "1000"))
        .respond_with(link("p2").set_body_string(r#"{"tags":["3.19"]}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "p2"))
        .respond_with(link("p3").set_body_string(r#"{"tags":["3.20"]}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/library/alpine/tags/list"))
        .and(query_param("last", "p3"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"tags":["3.21"]}"#))
        .mount(&server)
        .await;
    server
}

/// `--tag-list-pages 2` makes the third page an error at the registry
/// client; the default (1000) and `3` read all three pages.
#[cfg(feature = "gitlab-ci")]
#[tokio::test]
async fn tag_list_pages_cap_reaches_the_registry() {
    use pin_core::run::ResolverEnv;
    let server = three_page_registry().await;
    let root = repo("limits-registry-pages");
    write(&root, ".gitlab-ci.yml", "image: alpine:3.20\n");
    let registry = server.uri();
    let tune = |env: &mut ResolverEnv| {
        env.base_urls
            .registry
            .insert("docker.io".to_string(), registry.clone());
    };
    let capped = support::run_tuned(
        &root,
        &["pin-toolkit", "--update", "--tag-list-pages", "2"],
        &[],
        tune,
    )
    .await;
    let text = format!("{}{}", capped.stdout, capped.stderr);
    assert!(
        text.contains("tag list: more than 2 pages (limits.tag-list-pages)"),
        "{text}"
    );
    assert!(!text.contains("3.21"), "the third page was read: {text}");

    let registry = server.uri();
    let tune = |env: &mut ResolverEnv| {
        env.base_urls
            .registry
            .insert("docker.io".to_string(), registry.clone());
    };
    let open = support::run_tuned(
        &root,
        &["pin-toolkit", "--update", "--tag-list-pages", "3"],
        &[],
        tune,
    )
    .await;
    let text = format!("{}{}", open.stdout, open.stderr);
    assert!(!text.contains("limits.tag-list-pages"), "{text}");
}

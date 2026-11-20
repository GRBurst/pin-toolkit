//! M-C.T35, D213 (review M5): without the gitlab-ci plugin the projects
//! API is not compiled in: `own-path-api = true` changes nothing but a
//! `-v` note, and GitLab is never asked. Runs in the
//! `--no-default-features --features helm` leg.
#![cfg(all(feature = "helm", not(feature = "gitlab-ci")))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::PathBuf;

use pin_toolkit::Output;
use support::{origin, repo, run_tuned, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const RULE: &str = "[[pin.rules]]\nwhat = \"helm\"\nwhose = \"own\"\nupdate = true\n";

/// Manifests: a digest derived from `repo:ref`; tag lists: `1.0`, `1.1`.
fn registry_answer(req: &Request) -> ResponseTemplate {
    let rest = req.url.path().strip_prefix("/v2/").unwrap_or_default();
    if let Some((repo, reference)) = rest.split_once("/manifests/") {
        let hex = common::fake_hex(&format!("{repo}:{reference}"), 64);
        return ResponseTemplate::new(200)
            .insert_header("docker-content-digest", format!("sha256:{hex}"));
    }
    if rest.ends_with("/tags/list") {
        let tags = serde_json::json!({ "tags": ["1.0", "1.1"] });
        return ResponseTemplate::new(200).set_body_json(tags);
    }
    ResponseTemplate::new(404)
}

/// A repo on the primary's origin with one helm values image.
fn scratch(name: &str) -> PathBuf {
    let root = repo(name);
    write(
        &root,
        "charts/a/values.yaml",
        "image: registry.example.com/group/app/x:1.0\n",
    );
    write(&root, ".pin-toolkit.toml", &format!("version = 1\n{RULE}"));
    origin(&root, "https://gitlab.example.com/Group/App.git");
    root
}

/// A run with the global config `version = 1` + `global`.
async fn run(name: &str, global: &str, argv: &[&str]) -> Output {
    let registry = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+$"))
        .respond_with(registry_answer)
        .mount(&registry)
        .await;
    let gitlab = MockServer::start().await;
    Mock::given(path_regex(".*"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&gitlab)
        .await;
    let root = scratch(name);
    let xdg = repo(&format!("{name}-xdg"));
    write(
        &xdg,
        "pin-toolkit/config.toml",
        &format!("version = 1\ngitlab-host = \"gitlab.example.com\"\n{global}"),
    );
    let vars = [("XDG_CONFIG_HOME", xdg.to_str().unwrap())];
    let (registry, api) = (registry.uri(), format!("{}/api/v4", gitlab.uri()));
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    run_tuned(&root, &args, &vars, move |env| {
        env.base_urls
            .registry
            .insert("registry.example.com".into(), registry.clone());
        env.base_urls.hub = Some(registry);
        env.base_urls
            .gitlab
            .insert("gitlab.example.com".into(), api);
    })
    .await
}

#[tokio::test]
async fn own_path_api_not_built() {
    let without = run("own-path-helm-off", "", &[]).await;
    let with = run("own-path-helm-on", "own-path-api = true\n", &[]).await;
    assert_eq!((with.code, &with.stdout), (without.code, &without.stdout));
    assert!(
        with.stdout.contains("helm:values-image  pinned  "),
        "{}",
        with.stdout
    );
    assert_eq!(with.stderr, "");
    let verbose = run("own-path-helm-v", "own-path-api = true\n", &["-v"]).await;
    assert_eq!(
        verbose.stderr,
        "pin-toolkit: note: own registry path of . unknown (own-path-api: not built \
         without the gitlab-ci plugin)\n\
         pin-toolkit: note: project .: group none; repo .pin-toolkit.toml\n"
    );
}

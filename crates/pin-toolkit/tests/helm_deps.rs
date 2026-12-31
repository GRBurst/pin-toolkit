//! Chart dependencies through `execute` (M8b): the default files, the
//! configuration that reaches the plugin, exit codes and JSON. The versions
//! come from a fake of the repository `https://r.example/x`.
#![cfg(feature = "helm")]

mod support;

use std::path::Path;

use pin_toolkit::Output;
use serde_json::Value;
use support::{Scratch, global_toml, run_tuned, scratch_repo, write};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const CHART: &str = "apiVersion: v2
name: a
dependencies:
- name: redis
  version: ~1.2
  repository: https://r.example/x
";
const INDEX: &str = "apiVersion: v1
entries:
  redis:
  - {name: redis, version: 1.2.7, urls: [a]}
  - {name: redis, version: 1.9.0, urls: [a]}
";

fn pinned() -> String {
    CHART.replace("~1.2", "1.2.7  # ~1.2")
}

async fn index() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path("/x/index.yaml"))
        .respond_with(ResponseTemplate::new(200).set_body_string(INDEX))
        .mount(&server)
        .await;
    server
}

/// `argv` in `root`, where `r.example` is `server`.
async fn run(server: &MockServer, root: &Path, argv: &[&str], vars: &[(&str, &str)]) -> Output {
    let uri = server.uri();
    let mut args = vec!["pin-toolkit"];
    args.extend_from_slice(argv);
    run_tuned(root, &args, vars, move |env| {
        env.base_urls.helm.insert("r.example".into(), uri);
    })
    .await
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

/// A repository with [`CHART`] at `charts/a/Chart.yaml`.
fn chart_repo(name: &str) -> Scratch {
    let root = scratch_repo(name);
    write(&root, "charts/a/Chart.yaml", CHART);
    root
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", out.stdout, out.stderr))
}

/// Both default files; `--check` is red until the ranges are pinned.
#[tokio::test]
async fn check_is_red_until_the_ranges_are_pinned() {
    let server = index().await;
    let root = chart_repo("deps-check");
    write(&root, "old/requirements.yaml", CHART);
    let check = run(&server, &root, &["--check"], &[]).await;
    assert_eq!(check.code, 1, "{check:?}");
    assert_eq!(read(&root, "charts/a/Chart.yaml"), CHART);

    let pin = run(&server, &root, &[], &[]).await;
    assert_eq!((pin.code, pin.stderr.as_str()), (0, ""), "{pin:?}");
    for file in ["charts/a/Chart.yaml", "old/requirements.yaml"] {
        assert_eq!(read(&root, file), pinned(), "{file}");
    }
    let check = run(&server, &root, &["--check"], &[]).await;
    assert_eq!(check.code, 0, "{check:?}");
    // one for each run that had a range to resolve
    assert_eq!(requests(&server).await, 2);
}

#[tokio::test]
async fn json_names_the_kind_and_the_follow_up() {
    let server = index().await;
    let root = chart_repo("deps-json");
    let report = json(&run(&server, &root, &["--json"], &[]).await);
    let [row] = &report["results"].as_array().unwrap()[..] else {
        panic!("{report}")
    };
    for (key, want) in [
        ("plugin", "helm"),
        ("kind", "chart-dependency"),
        ("status", "pinned"),
        ("file", "charts/a/Chart.yaml"),
        ("reference", "https://r.example/x/redis:~1.2"),
        ("old", "~1.2"),
        ("new", "1.2.7"),
    ] {
        assert_eq!(row[key], want, "{key}: {row}");
    }
    let follow_ups = serde_json::json!(["helm dependency update charts/a"]);
    assert_eq!(report["follow_ups"], follow_ups);
}

/// The files are not even parsed then.
#[tokio::test]
async fn the_kind_can_be_switched_off() {
    let server = index().await;
    let root = chart_repo("deps-off");
    write(&root, "charts/b/Chart.yaml", "dependencies: [\n");
    let argv = ["--check", "--json", "--pin", "helm:chart-dependency=off"];
    let out = run(&server, &root, &argv, &[]).await;
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(json(&out)["results"], serde_json::json!([]));
    assert_eq!(requests(&server).await, 0);
}

/// `@stable`, as in `helm repo add stable …`.
#[tokio::test]
async fn an_alias_of_the_repository_file_works() {
    let server = index().await;
    let root = scratch_repo("deps-alias");
    let with = |chart: &str| chart.replace("https://r.example/x", "\"@stable\"");
    write(&root, "Chart.yaml", &with(CHART));
    let config = "version = 1\n[plugins.helm.aliases]\nstable = \"https://r.example/x\"\n";
    write(&root, ".pin-toolkit.toml", config);
    let out = run(&server, &root, &[], &[]).await;
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(read(&root, "Chart.yaml"), with(&pinned()));
}

const LOGIN: &str = "[hosts.\"r.example\"]
kind = \"helm-repo\"
username-env = \"CHART_USER\"
password-env = \"CHART_PASSWORD\"
";
const PASSWORD: &str = "s3cr3t-pa55/word";
/// `me:` and [`PASSWORD`] in base64.
const BASIC: &str = "bWU6czNjcjN0LXBhNTUvd29yZA==";

/// A repository file could send the login to a host of its choice.
#[tokio::test]
async fn a_repository_file_cannot_bind_a_login() {
    let server = index().await;
    let root = chart_repo("deps-hosts");
    write(&root, ".pin-toolkit.toml", &format!("version = 1\n{LOGIN}"));
    let vars = [("CHART_USER", "me"), ("CHART_PASSWORD", PASSWORD)];
    let out = run(&server, &root, &[], &vars).await;
    assert_eq!(out.code, 2, "{out:?}");
    assert!(
        out.stderr.contains("`hosts` is a global-only key"),
        "{out:?}"
    );
    assert_eq!(requests(&server).await, 0);
}

/// D752: a server that sends the login back, in its challenge or in a redirect
/// that fails, does not get it into the log.
#[tokio::test]
async fn debug_never_prints_an_echoed_login() {
    const CHALLENGE: &str = "-> 401 www-authenticate: REDACTED\n";
    let unpadded = BASIC.trim_end_matches('=');
    let challenge = |text: String| (401, "www-authenticate", text, CHALLENGE);
    for (n, (status, header, echo, line)) in [
        challenge(format!("Basic realm=\"Basic {BASIC}\"")),
        challenge(format!("Basic realm=\"{unpadded}\"")),
        challenge(format!("Bearer realm=\"https://r.example/{BASIC}\"")),
        challenge(format!("Basic realm=\"{PASSWORD}\"")),
        (
            302,
            "location",
            format!("http://127.0.0.1:1/{BASIC}"),
            " (at REDACTED)\n",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let server = MockServer::start().await;
        Mock::given(path("/x/index.yaml"))
            .respond_with(move |r: &Request| {
                let sent = r.headers.get("authorization");
                assert_eq!(sent.unwrap(), &format!("Basic {BASIC}"));
                ResponseTemplate::new(status).insert_header(header, echo.as_str())
            })
            .mount(&server)
            .await;
        let dir = scratch_repo(&format!("deps-echo-{n}"));
        write(&dir.0, "Chart.yaml", CHART);
        let global = global_toml(&dir.0, &format!("version = 1\n{LOGIN}"));
        let argv = ["--debug", "--global-config", global.to_str().unwrap()];
        let vars = [("CHART_USER", "me"), ("CHART_PASSWORD", PASSWORD)];
        let out = run(&server, &dir.0, &argv, &vars).await;
        assert_eq!(requests(&server).await, 1, "{out:?}");
        let shown = format!("{}{}", out.stdout, out.stderr);
        assert!(shown.contains(line), "{shown}");
        assert!(shown.contains("policy Chart.yaml:5 helm:chart-dependency "));
        for secret in [PASSWORD, BASIC.trim_end_matches('=')] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }
}

/// B39: a file that is not YAML stops only itself.
#[tokio::test]
async fn a_broken_chart_file_does_not_stop_the_others() {
    let server = index().await;
    let root = chart_repo("deps-broken");
    write(&root, "charts/b/Chart.yaml", "dependencies: [\n");
    let out = run(&server, &root, &[], &[]).await;
    assert_eq!(out.code, 2, "{out:?}");
    assert!(
        out.stderr
            .contains("pin-toolkit: charts/b/Chart.yaml:2: invalid YAML: "),
        "{out:?}"
    );
    assert_eq!(read(&root, "charts/a/Chart.yaml"), pinned());
}

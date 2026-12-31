//! Opt-in: the real `index.yaml` files of eight chart repositories parse
//! (M8b.T26). Needs the network and `curl`. By hand, optimised:
//! `cargo test --release -p pin-core --all-features --test live_helm -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::time::{Duration, Instant};

use pin_core::helmrepo::RepoUrl;
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use pin_core::ver::semver::{Constraint, Dated, highest_match};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

const REPOSITORIES: [(&str, &str); 8] = [
    ("https://charts.bitnami.com/bitnami", "redis"),
    (
        "https://prometheus-community.github.io/helm-charts",
        "prometheus",
    ),
    ("https://grafana.github.io/helm-charts", "grafana"),
    ("https://argoproj.github.io/argo-helm", "argo-cd"),
    (
        "https://kubernetes.github.io/ingress-nginx",
        "ingress-nginx",
    ),
    ("https://charts.gitlab.io", "gitlab"),
    ("https://helm.elastic.co", "elasticsearch"),
    ("https://charts.jetstack.io", "cert-manager"),
];

fn ctx(tune: impl FnOnce(&mut ResolverEnv)) -> Ctx {
    let mut env = ResolverEnv::from_vars(&BTreeMap::new(), None, BTreeSet::new()).unwrap();
    tune(&mut env);
    Ctx::new(UpdatePolicy::for_tests(), 0, env)
}

/// The body as `curl` gets it: no code of ours is in its way.
fn curl(url: &str) -> Vec<u8> {
    let out = Command::new("curl")
        .args(["-sSfL", "--compressed", url])
        .output()
        .expect("curl runs");
    assert!(out.status.success(), "{url}: {out:?}");
    out.stdout
}

#[tokio::test]
#[ignore = "network"]
async fn live_indexes_parse() {
    println!("| repository | bytes | versions of the chart | highest `*` | read | from memory |");
    println!("|---|---|---|---|---|---|");
    let mut failed = Vec::new();
    for (url, chart) in REPOSITORIES {
        let repo = RepoUrl::parse(url).unwrap();
        let start = Instant::now();
        let live = ctx(|_| {}).helm_versions(&repo, chart).await;
        let read = start.elapsed();

        // The same bytes over loopback: almost only the parser's time.
        let body = curl(&format!("{url}/index.yaml"));
        let size = body.len();
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&server)
            .await;
        let local = ctx(|env| {
            env.base_urls.helm.insert(repo.host_key(), server.uri());
        });
        let start = Instant::now();
        let again = local.helm_versions(&repo, chart).await;
        let parse = start.elapsed();

        match (&live, &again) {
            (Ok(versions), Ok(_)) => {
                let all = Constraint::parse("*").unwrap();
                let dated = Dated::list(versions);
                let highest = highest_match(&all, &dated).map(|v| v.as_str());
                println!(
                    "| {url} | {size} | {chart}: {} | {} | {read:.2?} | {parse:.2?} |",
                    versions.len(),
                    highest.unwrap_or("none")
                );
                if highest.is_none() || parse > Duration::from_secs(5) {
                    failed.push(url);
                }
            }
            _ => {
                println!("| {url} | {size} | {chart} | {live:?} | {read:.2?} | {again:?} |");
                failed.push(url);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

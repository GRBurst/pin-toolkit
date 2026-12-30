//! Opt-in: our pins against `helm dependency update` (M8b.T26). Needs the
//! network and `helm`. By hand:
//! `nix shell nixpkgs#kubernetes-helm -c cargo test --release -p pin-helm --all-features --test live_deps -- --ignored --nocapture`
//!
//! `helm show chart --version` would be no oracle: it does not read a
//! Chart.yaml, so it does not see an unquoted number as Helm does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use pin_core::edit::{Splice, apply};
use pin_core::plugin::{DynPlugin, Finding, KindSet, Selection};
use pin_core::report::Status;
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use pin_core::yaml::{self, Node, PathSeg, ScanOpts};
use pin_helm::{Helm, KINDS};

const NGINX: (&str, &str) = (
    "ingress-nginx",
    "https://kubernetes.github.io/ingress-nginx",
);
const CERT: (&str, &str) = ("cert-manager", "https://charts.jetstack.io");
const GRAFANA: (&str, &str) = ("grafana", "https://grafana.github.io/helm-charts");
const REDIS: (&str, &str) = ("redis", "https://charts.bitnami.com/bitnami");
const ARGO: (&str, &str) = ("argo-cd", "https://argoproj.github.io/argo-helm");
const ARGO_OCI: (&str, &str) = ("argo-cd", "oci://ghcr.io/argoproj/argo-helm");
const PROMETHEUS: (&str, &str) = (
    "prometheus",
    "https://prometheus-community.github.io/helm-charts",
);
const GITLAB: (&str, &str) = ("gitlab", "https://charts.gitlab.io");
const ELASTIC: (&str, &str) = ("elasticsearch", "https://helm.elastic.co");

/// A chart, and the version token as written.
const ROWS: [((&str, &str), &str); 16] = [
    (NGINX, "~4.10"),
    (NGINX, "1.x || 3.x"),
    (NGINX, "1"),
    (GRAFANA, "6.50 - 6.58"),
    (PROMETHEUS, "25.x"),
    (ARGO, "\">=5 <6\""),
    (ARGO_OCI, "~5.46"),
    (GITLAB, "~7.0"),
    (ELASTIC, "\"*\""),
    (REDIS, "~18.1"),
    (CERT, "\">=1.12.0-0 <1.13.0\""),
    (CERT, "1.0"),
    (CERT, "1.2"),
    (CERT, "1.10"),
    (CERT, "\"1.10\""),
    (CERT, "=v1.11.0"),
];

fn chart((name, repository): (&str, &str), version: &str) -> String {
    format!(
        "apiVersion: v2\nname: app\nversion: 0.1.0\ndependencies:\n- name: {name}\n  \
         version: {version}\n  repository: {repository}\n"
    )
}

/// The version `helm dependency update` locks for `text`.
fn locked(dir: &Path, text: &str) -> Result<String, String> {
    let app = dir.join("app");
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("Chart.yaml"), text).unwrap();
    let mut helm = Command::new("helm");
    helm.args(["dependency", "update"]).arg(&app);
    for name in ["CACHE", "CONFIG", "DATA"] {
        helm.env(format!("HELM_{name}_HOME"), dir.join(name));
    }
    let out = helm.output().expect("`helm` runs");
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let lock = std::fs::read_to_string(app.join("Chart.lock")).unwrap();
    let version = yaml::scan(&lock, ScanOpts::default())
        .unwrap()
        .into_iter()
        .find_map(|n| match n {
            Node::Scalar(s) if matches!(s.path.last(), Some(PathSeg::Key(k)) if k == "version") => {
                Some(s.value)
            }
            _ => None,
        });
    Ok(version.expect("a locked version"))
}

fn edited(text: &str, found: &[Finding]) -> String {
    let edits: Vec<Splice> = found.iter().flat_map(|f| f.edits.clone()).collect();
    apply(text, &edits)
}

#[tokio::test]
#[ignore = "network and helm"]
async fn oracle_dependency_update() {
    let dir: PathBuf =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("live-deps-{}", std::process::id()));
    let env = ResolverEnv::from_vars(&BTreeMap::new(), None, BTreeSet::new()).unwrap();
    let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
    let selection: Selection = KindSet::defaults(&KINDS).into();
    println!("| chart | written | ours | Helm | Helm on our output |");
    println!("|---|---|---|---|---|");
    let mut wrong = Vec::new();
    for (from, version) in ROWS {
        let text = chart(from, version);
        let found = (Helm
            .plan(&ctx, Path::new("Chart.yaml"), &text, &selection, 4)
            .await)
            .unwrap();
        let [f] = &found[..] else { panic!("{found:?}") };
        let helm = locked(&dir, &text);
        let (ours, again, fine) = match f.status {
            Status::Pinned => {
                let ours = f.new.clone().unwrap().trim_matches('"').to_string();
                let again = locked(&dir, &edited(&text, &found));
                let fine = helm.as_ref() == Ok(&ours) && again.as_ref() == Ok(&ours);
                (ours, format!("{again:?}"), fine)
            }
            Status::Ok => {
                let written = version.trim_matches(['"', '=']);
                (
                    format!("ok {written}"),
                    String::new(),
                    helm.as_deref() == Ok(written),
                )
            }
            _ => {
                let reason = f.reason.clone().unwrap_or_default();
                let fine = reason == "unquoted number; quote the version"
                    || reason.starts_with("no version of") && helm.is_err();
                (reason.to_string(), String::new(), fine)
            }
        };
        println!(
            "| {} {} | `{version}` | {ours} | {helm:?} | {again} |",
            from.1, from.0
        );
        if !fine {
            wrong.push((from.0, version));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
}

//! F3 through the binary path: `[hosts."<host>"]` `ca-file` (`kind =
//! "oci"` or `"gitlab"`, global config) and `SSL_CERT_FILE` (env map) let
//! a run trust a private
//! CA over real TLS; an unreadable or invalid CA file is fatal (exit 2,
//! the file named, never its content); `config show` never reads it.
#![cfg(feature = "gitlab-ci")]

mod support;
#[path = "../../pin-core/tests/tls_support/mod.rs"]
mod tls_support;

use std::path::Path;

use support::{repo, run_in, write};
use tls_support::{TestCa, TlsProxy, tls_proxy};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DIGEST: &str = "sha256:2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae";

/// A registry for `app:1` behind TLS on 127.0.0.1, certificate by `ca`.
async fn tls_registry(ca: &TestCa) -> (MockServer, TlsProxy) {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/v2/app/manifests/1"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&server)
        .await;
    let proxy = tls_proxy(*server.address(), ca, &["127.0.0.1"]).await;
    (server, proxy)
}

/// A scratch repo referencing `{host}/app:1`, and its global config dir
/// (`XDG_CONFIG_HOME`) holding `global` (after `version = 1`).
fn setup(name: &str, host: &str, global: &str) -> (std::path::PathBuf, String) {
    let root = repo(name);
    write(
        &root,
        ".gitlab-ci.yml",
        &format!("job:\n  image: {host}/app:1\n"),
    );
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        &format!("version = 1\n{global}"),
    );
    let xdg = root.join("xdg").display().to_string();
    (root, xdg)
}

fn oci_binding(host: &str, ca_file: &Path) -> String {
    format!(
        "[hosts.\"{host}\"]\nkind = \"oci\"\nca-file = \"{}\"\n",
        ca_file.display()
    )
}

#[tokio::test]
async fn oci_ca_file_trusts_its_registry() {
    let ca = TestCa::new("corp");
    let (_s, proxy) = tls_registry(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let root = repo("tls-ca-file-ca");
    let file = ca.write(&root, "corp.pem");

    let (bare, xdg) = setup("tls-ca-file-none", &host, "");
    let out = run_in(
        &bare,
        &["pin-toolkit", "--dry-run"],
        &[("XDG_CONFIG_HOME", &xdg)],
    )
    .await;
    assert_eq!(out.code, 1, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("unresolved: 1"), "{}", out.stdout);
    // Review L4: unresolved for the TLS reason, not any failure.
    assert!(
        out.stdout.contains(": TLS: unknown certificate issuer)"),
        "{}",
        out.stdout
    );

    let (bound, xdg) = setup("tls-ca-file", &host, &oci_binding(&host, &file));
    let out = run_in(
        &bound,
        &["pin-toolkit", "--dry-run"],
        &[("XDG_CONFIG_HOME", &xdg)],
    )
    .await;
    assert_eq!(out.code, 0, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("pinned: 1"), "{}", out.stdout);
}

#[tokio::test]
async fn ssl_cert_file_trusts_every_registry() {
    let ca = TestCa::new("corp");
    let (_s, proxy) = tls_registry(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let (root, _) = setup("tls-ssl-cert-file", &host, "");
    let file = ca.write(&root, "corp.pem");
    let vars = [("SSL_CERT_FILE", file.to_str().unwrap())];
    let out = run_in(&root, &["pin-toolkit", "--dry-run", "--no-config"], &vars).await;
    assert_eq!(out.code, 0, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("pinned: 1"), "{}", out.stdout);
}

/// F3 (4): exit 2 before any request, stdout empty, the file named.
#[tokio::test]
async fn unreadable_ca_file_is_fatal() {
    let missing = Path::new("/nonexistent/pin-f3/corp.pem");
    let (root, xdg) = setup(
        "tls-ca-missing",
        "127.0.0.1:1",
        &oci_binding("127.0.0.1:1", missing),
    );
    let out = run_in(
        &root,
        &["pin-toolkit", "--json"],
        &[("XDG_CONFIG_HOME", &xdg)],
    )
    .await;
    assert_eq!(out.code, 2, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with(
            "pin-toolkit: hosts.\"127.0.0.1:1\".ca-file: /nonexistent/pin-f3/corp.pem: "
        ),
        "{}",
        out.stderr
    );
}

/// F3 (4): an invalid file is named with a fixed reason, never its
/// content (a secret pasted into the wrong file stays out of the logs).
#[tokio::test]
async fn invalid_ca_file_is_fatal_without_content() {
    const MARK: &str = "SECRET-VALUE-f3";
    let (root, _) = setup("tls-ca-invalid", "127.0.0.1:1", "");
    let file = root.join("not-a-ca.pem");
    std::fs::write(&file, format!("token = \"{MARK}\"\n")).unwrap();
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        &format!("version = 1\n{}", oci_binding("127.0.0.1:1", &file)),
    );
    let xdg = root.join("xdg").display().to_string();
    let out = run_in(&root, &["pin-toolkit"], &[("XDG_CONFIG_HOME", &xdg)]).await;
    assert_eq!(out.code, 2, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(
        out.stderr,
        format!(
            "pin-toolkit: hosts.\"127.0.0.1:1\".ca-file: {}: no PEM certificate\n",
            file.display()
        )
    );
}

const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// A GitLab API behind TLS on 127.0.0.1 (certificate by `ca`) answering
/// the branch lookup of `g/p@main` only with `PRIVATE-TOKEN: corp-token`.
async fn tls_gitlab(ca: &TestCa) -> (MockServer, TlsProxy) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v4/projects/g%2Fp/repository/branches/main"))
        .and(header("PRIVATE-TOKEN", "corp-token"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"commit": {"id": SHA}})),
        )
        .mount(&server)
        .await;
    let proxy = tls_proxy(*server.address(), ca, &["127.0.0.1"]).await;
    (server, proxy)
}

/// A scratch repo including `g/p@main` from the primary GitLab host, and
/// its global config dir holding a `kind = "gitlab"` binding for `host`
/// with `token-env = "CORP_TOKEN"` plus `extra` (e.g. a `ca-file`).
fn gitlab_setup(name: &str, host: &str, extra: &str) -> (std::path::PathBuf, String) {
    let root = repo(name);
    write(
        &root,
        ".gitlab-ci.yml",
        "include:\n  - project: g/p\n    ref: main\n",
    );
    write(
        &root,
        "xdg/pin-toolkit/config.toml",
        &format!(
            "version = 1\n[hosts.\"{host}\"]\nkind = \"gitlab\"\ntoken-env = \"CORP_TOKEN\"\n{extra}"
        ),
    );
    let xdg = root.join("xdg").display().to_string();
    (root, xdg)
}

/// F3 review M: a `kind = "gitlab"` binding carries its host's `ca-file`
/// next to the token binding; the GitLab API client trusts it (and only
/// with it: the bare run fails for the TLS reason).
#[tokio::test]
async fn gitlab_ca_file_trusts_its_gitlab_host() {
    let ca = TestCa::new("corp-gitlab");
    let (_s, proxy) = tls_gitlab(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let argv = ["pin-toolkit", "--dry-run", "--gitlab-host", &host];

    let (bare, xdg) = gitlab_setup("tls-gitlab-none", &host, "");
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("CORP_TOKEN", "corp-token"),
    ];
    let out = run_in(&bare, &argv, &vars).await;
    assert_eq!(out.code, 1, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("TLS: unknown certificate issuer"),
        "{}",
        out.stdout
    );

    let root = repo("tls-gitlab-ca");
    let file = ca.write(&root, "corp-gitlab.pem");
    let extra = format!("ca-file = \"{}\"\n", file.display());
    let (bound, xdg) = gitlab_setup("tls-gitlab", &host, &extra);
    let vars = [
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("CORP_TOKEN", "corp-token"),
    ];
    let out = run_in(&bound, &argv, &vars).await;
    assert_eq!(out.code, 0, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("pinned: 1"), "{}", out.stdout);
}

/// The gitlab `ca-file` is read at run start like the oci one: unreadable
/// = exit 2 naming the file; `config show` prints it without reading it.
#[tokio::test]
async fn gitlab_ca_file_is_read_at_run_start_only() {
    let missing = "ca-file = \"/nonexistent/pin-f3/corp-gitlab.pem\"\n";
    let (root, xdg) = gitlab_setup("tls-gitlab-missing", "gitlab.corp", missing);
    let vars = [("XDG_CONFIG_HOME", xdg.as_str())];
    let out = run_in(&root, &["pin-toolkit", "--json"], &vars).await;
    assert_eq!(out.code, 2, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with(
            "pin-toolkit: hosts.\"gitlab.corp\".ca-file: /nonexistent/pin-f3/corp-gitlab.pem: "
        ),
        "{}",
        out.stderr
    );
    let out = run_in(&root, &["pin-toolkit", "config", "show"], &vars).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains(
            "hosts.\"gitlab.corp\".token-env = \"CORP_TOKEN\"\n\
             hosts.\"gitlab.corp\".ca-file = \"/nonexistent/pin-f3/corp-gitlab.pem\"\n"
        ),
        "{}",
        out.stdout
    );
}

/// D50: `config show` validates and shows the binding without reading the
/// file (the HM build check runs sandboxed).
#[tokio::test]
async fn config_show_does_not_read_the_ca_file() {
    let missing = Path::new("/nonexistent/pin-f3/corp.pem");
    let (root, xdg) = setup(
        "tls-ca-show",
        "127.0.0.1:1",
        &oci_binding("127.0.0.1:1", missing),
    );
    let out = run_in(
        &root,
        &["pin-toolkit", "config", "show"],
        &[("XDG_CONFIG_HOME", &xdg)],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout
            .contains("hosts.\"127.0.0.1:1\".ca-file = \"/nonexistent/pin-f3/corp.pem\"\n"),
        "{}",
        out.stdout
    );
}

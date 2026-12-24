//! F3 on the wire: the run's clients trust a private CA named by the env
//! map's `SSL_CERT_FILE`/`SSL_CERT_DIR` (every host) or by a `[hosts]`
//! `ca-file` (that host only, not inherited by a redirect to another
//! host), over real TLS (rcgen CA, rustls endpoint in front of wiremock).

mod tls_support;

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use pin_core::net::Trace;
use pin_core::net::tls::CaCerts;
use pin_core::oci::{ImageRef, RegError};
use pin_core::run::{Ctx, ResolverEnv};
use tls_support::{TestCa, TlsProxy, scratch, tls_proxy, upgrade_proxy};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wiremock::matchers::{any, header, header_exists, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const DIGEST: &str = "sha256:2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae";
const MANIFEST: &str = "/v2/app/manifests/1";

/// A registry answering the manifest HEAD with `DIGEST`.
async fn registry() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&server)
        .await;
    server
}

/// `registry()` behind TLS at `127.0.0.1:{port}`, certificate by `ca`.
async fn tls_registry(ca: &TestCa) -> (MockServer, TlsProxy) {
    let server = registry().await;
    let proxy = tls_proxy(*server.address(), ca, &["127.0.0.1"]).await;
    (server, proxy)
}

fn env(vars: &[(&str, &str)]) -> ResolverEnv {
    let vars: BTreeMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap()
}

async fn digest(env: ResolverEnv, host: &str) -> Result<String, RegError> {
    let r = ImageRef::parse(&format!("{host}/app:1")).unwrap();
    Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env)
        .oci_digest(&r)
        .await
}

/// A network error naming the TLS cause in fixed words (F3): reqwest's
/// own text only says `error sending request`.
fn is_cert_error(r: &Result<String, RegError>) -> bool {
    matches!(r, Err(RegError::Network(m)) if m.ends_with(": TLS: unknown certificate issuer"))
}

/// Without the CA: refused, and the error and the `http` debug line say
/// why in fixed words.
#[tokio::test]
async fn private_ca_untrusted_by_default() {
    let ca = TestCa::new("corp");
    let (_s, proxy) = tls_registry(&ca).await;
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    let mut e = env(&[]);
    e.net.trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
    let got = digest(e, &format!("127.0.0.1:{}", proxy.port)).await;
    assert!(is_cert_error(&got), "{got:?}");
    let want = format!(
        "http HEAD https://127.0.0.1:{}{MANIFEST} -> error: error sending request: TLS: unknown certificate issuer",
        proxy.port
    );
    let lines = lines.lock().unwrap();
    assert!(lines.contains(&want), "{lines:?}");
    assert!(lines[0].starts_with("tls roots: "), "{lines:?}");
}

/// A trusted CA does not make a certificate for another name valid.
#[tokio::test]
async fn certificate_for_another_name_is_refused() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("other-name"), "corp.pem");
    let server = registry().await;
    let proxy = tls_proxy(*server.address(), &ca, &["registry.example.com"]).await;
    let vars = [("SSL_CERT_FILE", file.to_str().unwrap())];
    let got = digest(env(&vars), &format!("127.0.0.1:{}", proxy.port)).await;
    assert!(
        matches!(&got, Err(RegError::Network(m)) if m.ends_with(": TLS: certificate not valid for this host")),
        "{got:?}"
    );
}

#[tokio::test]
async fn ssl_cert_file_of_the_env_map_trusts_a_private_ca() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("cert-file"), "corp.pem");
    let (_s, proxy) = tls_registry(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let vars = [("SSL_CERT_FILE", file.to_str().unwrap())];
    assert_eq!(digest(env(&vars), &host).await, Ok(DIGEST.into()));
}

#[tokio::test]
async fn ssl_cert_dir_of_the_env_map_trusts_a_private_ca() {
    let ca = TestCa::new("corp");
    let dir = scratch("cert-dir");
    ca.write(&dir, "corp.pem");
    let (_s, proxy) = tls_registry(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let dirs = format!("/nonexistent/pin-f3:{}", dir.display());
    assert_eq!(
        digest(env(&[("SSL_CERT_DIR", &dirs)]), &host).await,
        Ok(DIGEST.into())
    );
}

#[tokio::test]
async fn host_ca_file_trusts_its_host() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("host-ca"), "corp.pem");
    let (_s, proxy) = tls_registry(&ca).await;
    let host = format!("127.0.0.1:{}", proxy.port);
    let mut e = env(&[]);
    e.tls
        .host_cas
        .insert(host.clone(), CaCerts::read(&file).unwrap());
    assert_eq!(digest(e, &host).await, Ok(DIGEST.into()));
}

/// F3 (2), D71 intact: the registry client follows the cross-origin 307
/// from `127.0.0.1` to `localhost`, but `localhost` is verified with its
/// own trust: the CA of `127.0.0.1` does not carry over.
#[tokio::test]
async fn redirect_to_another_host_does_not_inherit_the_ca() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("redirect"), "corp.pem");
    let target = registry().await;
    let b = tls_proxy(*target.address(), &ca, &["localhost"]).await;
    let origin = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(307).insert_header(
            "location",
            format!("https://localhost:{}{MANIFEST}", b.port),
        ))
        .mount(&origin)
        .await;
    let a = tls_proxy(*origin.address(), &ca, &["127.0.0.1"]).await;
    let host_a = format!("127.0.0.1:{}", a.port);
    let cas = CaCerts::read(&file).unwrap();

    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    let mut only_a = env(&[]);
    only_a.net.trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
    only_a.tls.host_cas.insert(host_a.clone(), cas.clone());
    let got = digest(only_a, &host_a).await;
    assert!(is_cert_error(&got), "{got:?}");
    // Review L2: the debug line names the hop whose certificate failed,
    // not only the request URL (else the origin's ca-file gets "fixed").
    let want = format!(
        "http HEAD https://{host_a}{MANIFEST} -> error: error sending request: \
         TLS: unknown certificate issuer (at https://localhost:{}{MANIFEST})",
        b.port
    );
    let lines = lines.lock().unwrap().clone();
    assert!(lines.contains(&want), "{got:?} {lines:?}");

    let mut both = env(&[]);
    both.tls.host_cas.insert(host_a.clone(), cas.clone());
    both.tls
        .host_cas
        .insert(format!("localhost:{}", b.port), cas);
    assert_eq!(digest(both, &host_a).await, Ok(DIGEST.into()));
}

/// F3 (2), D69/D71 intact: a token realm on another host (`localhost`)
/// is verified with that host's own trust; the CA of the registry host
/// (`127.0.0.1`) does not carry over to the token endpoint (review L4).
#[tokio::test]
async fn token_realm_on_another_host_does_not_inherit_the_ca() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("realm"), "corp.pem");
    let auth = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok"})))
        .mount(&auth)
        .await;
    let b = tls_proxy(*auth.address(), &ca, &["localhost"]).await;
    let origin = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .and(header("authorization", "Bearer tok"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&origin)
        .await;
    Mock::given(method("HEAD"))
        .and(path(MANIFEST))
        .respond_with(ResponseTemplate::new(401).insert_header(
            "www-authenticate",
            format!(
                "Bearer realm=\"https://localhost:{}/token\",service=\"r\",scope=\"repository:app:pull\"",
                b.port
            ),
        ))
        .mount(&origin)
        .await;
    let a = tls_proxy(*origin.address(), &ca, &["127.0.0.1"]).await;
    let host_a = format!("127.0.0.1:{}", a.port);
    let cas = CaCerts::read(&file).unwrap();

    let mut only_a = env(&[]);
    only_a.tls.host_cas.insert(host_a.clone(), cas.clone());
    let got = digest(only_a, &host_a).await;
    assert!(is_cert_error(&got), "{got:?}");

    let mut both = env(&[]);
    both.tls.host_cas.insert(host_a.clone(), cas.clone());
    both.tls
        .host_cas
        .insert(format!("localhost:{}", b.port), cas);
    assert_eq!(digest(both, &host_a).await, Ok(DIGEST.into()));
}

/// The GitLab clients use the run's trust too.
#[tokio::test]
async fn gitlab_client_trusts_ssl_cert_file() {
    const SHA: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("gitlab"), "corp.pem");
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v4/projects/g%2Fp/repository/tags/v1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"commit": {"id": SHA}})),
        )
        .mount(&server)
        .await;
    let proxy = tls_proxy(*server.address(), &ca, &["127.0.0.1"]).await;
    let base = format!("https://127.0.0.1:{}/api/v4", proxy.port);
    let resolve = |vars: &[(&str, &str)]| {
        let mut e = env(vars);
        e.base_urls.gitlab.insert("gitlab.com".into(), base.clone());
        async move {
            Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, e)
                .gitlab_resolve(None, "g/p", "v1")
                .await
        }
    };
    let got = resolve(&[]).await;
    assert!(
        matches!(&got, Err(m) if m.starts_with("gitlab api: network error: ") && m.ends_with(": TLS: unknown certificate issuer")),
        "{got:?}"
    );
    let vars = [("SSL_CERT_FILE", file.to_str().unwrap())];
    assert_eq!(resolve(&vars).await, Ok(SHA.into()));
}

/// Host A speaks http and https on one port; its http side redirects every
/// request to the https side, which sends a signed-in one (`login` header)
/// on to B (`https://localhost`), where one more same-origin hop follows.
/// Without `login` A answers 401 with a Basic challenge.
struct Upgrade {
    https_a: MockServer,
    b: MockServer,
    a_port: u16,
    ca_file: String,
    _http_a: MockServer,
    _proxies: [TlsProxy; 2],
}

async fn upgrade_then_hop(tag: &str, login: &'static str) -> Upgrade {
    let ca = TestCa::new("corp");
    let ca_file = ca.write(&scratch(tag), "corp.pem");
    let (http_a, https_a, b) = (
        MockServer::start().await,
        MockServer::start().await,
        MockServer::start().await,
    );
    let a = upgrade_proxy(*http_a.address(), *https_a.address(), &ca, &["127.0.0.1"]).await;
    let to_b = tls_proxy(*b.address(), &ca, &["localhost"]).await;
    let a_port = a.port;
    Mock::given(any())
        .respond_with(move |r: &Request| {
            let to = format!("https://127.0.0.1:{a_port}{}", r.url.path());
            ResponseTemplate::new(307).insert_header("location", to)
        })
        .mount(&http_a)
        .await;
    Mock::given(header_exists(login))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", format!("https://localhost:{}/h0", to_b.port)),
        )
        .mount(&https_a)
        .await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(401).insert_header("www-authenticate", "Basic realm=\"r\""),
        )
        .mount(&https_a)
        .await;
    Mock::given(path("/h0"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", "/h1"))
        .mount(&b)
        .await;
    Mock::given(path("/h1"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&b)
        .await;
    Upgrade {
        https_a,
        b,
        a_port,
        ca_file: ca_file.to_str().unwrap().to_string(),
        _http_a: http_a,
        _proxies: [a, to_b],
    }
}

/// D761: a registry login survives the same-host http -> https upgrade and
/// is gone on every hop after the chain leaves the host.
#[tokio::test]
async fn registry_login_stays_on_its_host_after_an_https_upgrade() {
    let u = upgrade_then_hop("upgrade-registry", "authorization").await;
    let mut e = env(&[
        ("SSL_CERT_FILE", u.ca_file.as_str()),
        ("DOCKERHUB_USER", "u"),
        ("DOCKERHUB_TOKEN", "SECRET-VALUE-H1"),
    ]);
    let base = format!("http://127.0.0.1:{}", u.a_port);
    e.base_urls.registry.insert("docker.io".into(), base);
    assert_eq!(digest(e, "docker.io").await, Ok(DIGEST.into()));
    let at_a = u.https_a.received_requests().await.unwrap();
    assert!(at_a.last().unwrap().headers.contains_key("authorization"));
    let at_b: Vec<_> = (u.b.received_requests().await.unwrap().iter())
        .map(|r| {
            (
                r.url.path().to_string(),
                r.headers.contains_key("authorization"),
            )
        })
        .collect();
    assert_eq!(at_b, [("/h0".into(), false), ("/h1".into(), false)]);
}

/// The GitLab token survives the same upgrade and never reaches B.
#[tokio::test]
async fn gitlab_token_stays_on_its_host_after_an_https_upgrade() {
    let u = upgrade_then_hop("upgrade-gitlab", "private-token").await;
    let mut e = env(&[
        ("SSL_CERT_FILE", u.ca_file.as_str()),
        ("GITLAB_TOKEN", "glpat-SECRET-VALUE-H1"),
    ]);
    let base = format!("http://127.0.0.1:{}/api/v4", u.a_port);
    e.base_urls.gitlab.insert("gitlab.com".into(), base);
    let got = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, e)
        .gitlab_resolve(None, "g/p", "v1")
        .await;
    assert!(
        matches!(&got, Err(m) if m.ends_with("refused (credentials stay on their origin)")),
        "{got:?}"
    );
    let at_a = u.https_a.received_requests().await.unwrap();
    assert!(at_a.last().unwrap().headers.contains_key("private-token"));
    assert!(u.b.received_requests().await.unwrap().is_empty());
}

/// An HTTP proxy on 127.0.0.1: a `CONNECT` to any host becomes a tunnel to
/// the TLS endpoint `tls`; every other request goes to `plain` as it is.
async fn http_proxy(plain: SocketAddr, tls: u16) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut from, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut first = [0u8; 1];
                let connect = matches!(from.peek(&mut first).await, Ok(1)) && first[0] == b'C';
                let mut to = if connect {
                    let mut head = Vec::new();
                    while !head.ends_with(b"\r\n\r\n") {
                        head.push(from.read_u8().await.unwrap());
                    }
                    from.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                    TcpStream::connect(("127.0.0.1", tls)).await.unwrap()
                } else {
                    TcpStream::connect(plain).await.unwrap()
                };
                let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
            });
        }
    });
    port
}

/// D761: reqwest puts the login of an `HTTP_PROXY` into the headers of an
/// http request, so a hop that goes on to https must not copy them: the
/// server behind the tunnel would get the proxy password. The registry
/// login still survives the upgrade on its own host, and nothing but
/// `Accept` reaches another one.
#[tokio::test]
async fn proxy_login_never_reaches_a_server_after_an_https_upgrade() {
    let own = ["accept", "authorization", "host"].as_slice();
    let foreign = ["accept", "host"].as_slice();
    let rows = [
        // (base, first redirect, https host, header names there)
        ("http://a.test", "https://a.test/x", "a.test", own),
        ("http://a.test:81", "https://a.test:81/x", "a.test:81", own),
        ("http://a.test", "http://b.test/z", "b.test", foreign),
    ];
    let ca = TestCa::new("corp");
    let ca_file = ca.write(&scratch("proxy-login"), "corp.pem");
    for (base, first, host, names) in rows {
        let (plain, https) = (MockServer::start().await, MockServer::start().await);
        let to = |url: &str| ResponseTemplate::new(307).insert_header("location", url);
        Mock::given(path("/z"))
            .respond_with(to("https://b.test/x"))
            .mount(&plain)
            .await;
        Mock::given(header_exists("authorization"))
            .respond_with(to(first))
            .mount(&plain)
            .await;
        Mock::given(any())
            .respond_with(
                ResponseTemplate::new(401).insert_header("www-authenticate", "Basic realm=\"r\""),
            )
            .mount(&plain)
            .await;
        Mock::given(path("/x"))
            .respond_with(to("/y"))
            .mount(&https)
            .await;
        Mock::given(path("/y"))
            .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
            .mount(&https)
            .await;
        let tls = tls_proxy(*https.address(), &ca, &["a.test", "b.test"]).await;
        let port = http_proxy(*plain.address(), tls.port).await;

        // reqwest reads the proxy from the process environment: the client
        // runs in its own process, the test binary again.
        let proxy = format!("http://pu:SECRET-VALUE-P@127.0.0.1:{port}");
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["child_digest_by_proxy", "--exact", "--ignored"])
            .env("PROXY_TEST_BASE", base)
            .env("PROXY_TEST_CA", &ca_file);
        for name in ["NO_PROXY", "no_proxy", "ALL_PROXY", "all_proxy"] {
            child.env_remove(name);
        }
        for name in ["HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy"] {
            child.env(name, &proxy);
        }
        let out = tokio::task::spawn_blocking(move || child.output().unwrap())
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{base} -> {first}: {text}");

        // The proxy itself gets its login.
        let at_proxy = plain.received_requests().await.unwrap();
        assert!(
            (at_proxy.iter()).all(|r| r.headers.contains_key("proxy-authorization")),
            "{base} -> {first}"
        );
        let seen: Vec<_> = (https.received_requests().await.unwrap().iter())
            .map(|r| {
                let mut names: Vec<_> = r.headers.keys().map(|n| n.to_string()).collect();
                names.sort();
                let host = r.headers["host"].to_str().unwrap().to_string();
                (host, r.url.path().to_string(), names)
            })
            .collect();
        let names: Vec<_> = names.iter().map(|n| n.to_string()).collect();
        let want = ["/x", "/y"].map(|p| (host.to_string(), p.to_string(), names.clone()));
        assert_eq!(seen, want, "{base} -> {first}");
    }
}

/// The child of `proxy_login_never_reaches_a_server_after_an_https_upgrade`:
/// one signed-in manifest HEAD at `PROXY_TEST_BASE`.
#[tokio::test]
#[ignore = "run by proxy_login_never_reaches_a_server_after_an_https_upgrade"]
async fn child_digest_by_proxy() {
    let Ok(base) = std::env::var("PROXY_TEST_BASE") else {
        return; // `--ignored` by hand
    };
    let mut e = env(&[
        ("SSL_CERT_FILE", &std::env::var("PROXY_TEST_CA").unwrap()),
        ("DOCKERHUB_USER", "u"),
        ("DOCKERHUB_TOKEN", "SECRET-VALUE-H1"),
    ]);
    e.base_urls.registry.insert("docker.io".into(), base);
    assert_eq!(digest(e, "docker.io").await, Ok(DIGEST.into()));
}

//! The client of classic Helm repositories on the wire (M8b), through
//! `Ctx::helm_versions` (D38).

mod tls_support;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use pin_core::helmrepo::RepoUrl;
use pin_core::net::{FakeClock, NetConfig, Trace};
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use tls_support::{TestCa, scratch, tls_proxy};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const INDEX: &str = "\
apiVersion: v1
entries:
  redis:
  - {name: redis, version: 1.2.7, urls: [a], created: 2024-05-06T07:08:09Z}
  - {name: redis, version: 1.2.5, urls: [a]}
";

type Versions = Result<Vec<(String, Option<i64>)>, String>;

fn index_versions() -> Versions {
    Ok(vec![
        ("1.2.7".into(), Some(1_714_979_289)),
        ("1.2.5".into(), None),
    ])
}

fn env(vars: &[(&str, &str)]) -> ResolverEnv {
    let vars: BTreeMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    ResolverEnv::from_vars(&vars, None, BTreeSet::new()).unwrap()
}

fn ctx(env: ResolverEnv) -> Ctx {
    Ctx::new(UpdatePolicy::for_tests(), 0, env)
}

async fn redis(env: ResolverEnv, repo: &str) -> Versions {
    let repo = RepoUrl::parse(repo).unwrap();
    ctx(env).helm_versions(&repo, "redis").await
}

/// The debug lines of a run with `env`.
fn traced(env: &mut ResolverEnv) -> Arc<Mutex<Vec<String>>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&lines);
    env.net.trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
    lines
}

/// A server that gives `answer` for `GET /x/index.yaml`.
async fn serving(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/x/index.yaml"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

fn ok(body: impl Into<Vec<u8>>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body, "application/x-yaml")
}

fn redirect(to: &str) -> ResponseTemplate {
    ResponseTemplate::new(302).insert_header("location", to)
}

fn gzip(body: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(body).unwrap();
    out.finish().unwrap()
}

fn encoded(body: Vec<u8>, encoding: &str) -> ResponseTemplate {
    ok(body).insert_header("content-encoding", encoding)
}

#[tokio::test]
async fn plain_and_gzip_index() {
    let rows = [
        ok(INDEX),
        encoded(INDEX.into(), "identity"),
        encoded(gzip(INDEX.as_bytes()), "gzip"),
    ];
    for answer in rows {
        let server = serving(answer).await;
        for repo in ["x", "x/"] {
            let got = redis(env(&[]), &format!("{}/{repo}", server.uri())).await;
            assert_eq!(got, index_versions());
        }
        for request in server.received_requests().await.unwrap() {
            assert_eq!(request.headers["accept-encoding"], "gzip");
        }
    }
    // Not the whole stream.
    let cut = gzip(INDEX.as_bytes());
    let server = serving(encoded(cut[..cut.len() - 9].into(), "gzip")).await;
    assert_eq!(
        redis(env(&[]), &format!("{}/x", server.uri())).await,
        Err("index.yaml: error decoding response body".into())
    );
}

/// `limits.response-mib = 1`, with the trace of `redis`.
async fn with_one_mib(answer: ResponseTemplate) -> Versions {
    let server = serving(answer).await;
    let mut env = env(&[]);
    env.limits.response_mib = 1;
    redis(env, &format!("{}/x", server.uri())).await
}

const LARGE: &str = "index.yaml: response larger than 1 MiB (limits.response-mib)";

/// The limit is one of the unpacked bytes.
#[tokio::test]
async fn gzip_bomb_is_refused() {
    let bomb = gzip(&vec![0; 64 << 20]);
    assert!(bomb.len() < 1 << 20);
    assert_eq!(with_one_mib(encoded(bomb, "gzip")).await, Err(LARGE.into()));
}

#[tokio::test]
async fn large_plain_body_is_refused() {
    let mut body = format!("{INDEX}list:\n");
    let room = (1 << 20) - body.len();
    body.push_str(&"- a\n".repeat(room / 4));
    body.push_str(&"\n".repeat(room % 4));
    assert_eq!(body.len(), 1 << 20);
    assert_eq!(with_one_mib(ok(body.clone())).await, index_versions());
    body.push('\n');
    assert_eq!(with_one_mib(ok(body)).await, Err(LARGE.into()));
}

#[tokio::test]
async fn unknown_content_encoding_is_refused() {
    for encoding in ["br", "gzip, br", "s3cr3t"] {
        let server = serving(encoded(INDEX.into(), encoding)).await;
        assert_eq!(
            redis(env(&[]), &format!("{}/x", server.uri())).await,
            Err("index.yaml: unsupported content encoding".into())
        );
    }
}

#[tokio::test]
async fn status_errors() {
    let rows = [
        (404, "index.yaml: 404 Not Found"),
        (
            401,
            "index.yaml: 401 Unauthorized (login: [hosts] with kind = \"helm-repo\" in the \
             global config, sent over https only)",
        ),
        (500, "index.yaml: 500 Internal Server Error"),
        // No redirect without a target.
        (302, "index.yaml: 302 Found"),
        (204, "index.yaml: 204 No Content"),
    ];
    for (status, want) in rows {
        let server = serving(ResponseTemplate::new(status).set_body_string("s3cr3t")).await;
        assert_eq!(
            redis(env(&[]), &format!("{}/x", server.uri())).await,
            Err(want.into())
        );
    }
    let server = serving(ok(vec![0xff, 0xfe])).await;
    assert_eq!(
        redis(env(&[]), &format!("{}/x", server.uri())).await,
        Err("index.yaml: not a repository index".into())
    );
}

#[tokio::test]
async fn retry_429() {
    let server = MockServer::start().await;
    Mock::given(path("/x/index.yaml"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "7"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/x/index.yaml"))
        .respond_with(ok(INDEX))
        .mount(&server)
        .await;
    let clock = FakeClock::new(UNIX_EPOCH);
    let mut env = env(&[]);
    env.net = NetConfig {
        clock: clock.clone(),
        ..NetConfig::default()
    };
    let got = redis(env, &format!("{}/x", server.uri())).await;
    assert_eq!(got, index_versions());
    assert_eq!(clock.slept(), [Duration::from_secs(7)]);
}

#[tokio::test]
async fn private_ca_from_ssl_cert_file() {
    let ca = TestCa::new("corp");
    let file = ca.write(&scratch("helm-cert-file"), "corp.pem");
    let server = serving(ok(INDEX)).await;
    let proxy = tls_proxy(*server.address(), &ca, &["127.0.0.1"]).await;
    let repo = format!("https://127.0.0.1:{}/x", proxy.port);
    let trusting = env(&[("SSL_CERT_FILE", file.to_str().unwrap())]);
    assert_eq!(redis(trusting, &repo).await, index_versions());
    assert_eq!(
        redis(env(&[]), &repo).await,
        Err("index.yaml: error sending request: TLS: unknown certificate issuer".into())
    );
}

/// A redirect target may be a signed URL.
#[tokio::test]
async fn errors_never_show_a_redirect_query() {
    let other = MockServer::start().await; // answers 404
    let targets = [
        "http://127.0.0.1:1/blob?sig=s3cr3t".to_string(),
        format!("{}/blob?sig=s3cr3t", other.uri()),
        "ftp://us3r:s3cr3t@127.0.0.1/blob?sig=s3cr3t#s3cr3t".to_string(),
        "/x/index.yaml?sig=s3cr3t".to_string(),
        "http://s3cr3t:99999/".to_string(),
    ];
    for target in targets {
        let server = serving(redirect(&target)).await;
        let mut env = env(&[]);
        let lines = traced(&mut env);
        let e = redis(env, &format!("{}/x", server.uri()))
            .await
            .unwrap_err();
        assert!(e.starts_with("index.yaml: "), "{e}");
        let lines = lines.lock().unwrap();
        assert!(
            lines.iter().any(|l| l.starts_with("http GET ")),
            "{lines:?}"
        );
        for text in lines.iter().chain([&e]) {
            assert!(!text.contains("s3cr3t") && !text.contains("us3r"), "{text}");
        }
    }
}

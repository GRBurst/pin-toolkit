//! The client of classic Helm repositories on the wire (M8b), through
//! `Ctx::helm_versions` (D38).

mod tls_support;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pin_core::helmrepo::RepoUrl;
use pin_core::net::{Clock, FakeClock, NetConfig, Stopwatch, SystemClock, Trace};
use pin_core::run::{BasicAuth, Ctx, ResolverEnv, UpdatePolicy};
use tls_support::{TestCa, TlsProxy, scratch, tls_proxy};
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

/// The real clock, but its stopwatches show what the function returns.
struct Watch<F>(F);

impl<F: Fn() -> Duration + Clone + Send + Sync + 'static> Clock for Watch<F> {
    fn now(&self) -> SystemTime {
        SystemClock.now()
    }

    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        SystemClock.sleep(d)
    }

    fn jitter(&self) -> f64 {
        SystemClock.jitter()
    }

    fn stopwatch(&self) -> Stopwatch {
        Box::new(self.0.clone())
    }
}

#[tokio::test]
async fn slow_index_is_refused() {
    let server = serving(ok(INDEX)).await;
    let repo = format!("{}/x", server.uri());
    let with = async |look: fn() -> Duration| {
        let mut env = env(&[]);
        env.net.clock = Arc::new(Watch(look));
        redis(env, &repo).await
    };
    assert_eq!(with(|| Duration::from_secs(30)).await, index_versions());
    assert_eq!(
        with(|| Duration::from_secs(31)).await,
        Err("index.yaml: parsing took longer than 30 s".into())
    );
    assert_eq!(
        with(|| panic!("as a bug of the parser")).await,
        Err("index.yaml: the parser failed".into())
    );
}

/// While one index is parsed, the only thread of the runtime serves the
/// others: the parse of `x` here ends after the answer to `y`, which has
/// nothing to parse.
#[tokio::test]
async fn a_long_parse_holds_up_no_other_request() {
    let server = serving(ok(INDEX)).await;
    Mock::given(path("/y/index.yaml"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let parsing = Arc::new(tokio::sync::Notify::new());
    let (answered, wait) = std::sync::mpsc::channel::<()>();
    let wait = Arc::new(Mutex::new(Some(wait)));
    let look = {
        let (parsing, wait) = (Arc::clone(&parsing), Arc::clone(&wait));
        move || {
            // The first look is that of `x`. The limit only ends a failure.
            let Some(wait) = wait.lock().unwrap().take() else {
                return Duration::ZERO;
            };
            parsing.notify_one();
            match wait.recv_timeout(Duration::from_secs(20)) {
                Ok(()) => Duration::ZERO,
                Err(_) => Duration::MAX,
            }
        }
    };
    let mut env = env(&[]);
    env.net.clock = Arc::new(Watch(look));
    let ctx = ctx(env);
    let repo = |name| RepoUrl::parse(&format!("{}/{name}", server.uri())).unwrap();
    let (x, y) = (repo("x"), repo("y"));
    let slow = async {
        let versions = ctx.helm_versions(&x, "redis").await;
        // Without a look, `y` would wait forever.
        parsing.notify_one();
        versions
    };
    let other = async {
        parsing.notified().await;
        let versions = ctx.helm_versions(&y, "redis").await;
        let _ = answered.send(());
        versions
    };
    let (slow, other) = tokio::join!(slow, other);
    assert!(wait.lock().unwrap().is_none(), "no look at the time");
    assert_eq!(other, Err("index.yaml: 404 Not Found".into()));
    assert_eq!(slow, index_versions());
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

/// `Basic` of [`login`].
const BASIC: &str = "Basic dXMzcjpzM2NyM3Q=";

fn login() -> BasicAuth {
    BasicAuth {
        user: "us3r".into(),
        password: "s3cr3t".into(),
    }
}

/// A server behind TLS on `127.0.0.1` and `localhost`.
struct Https {
    server: MockServer,
    proxy: TlsProxy,
}

impl Https {
    async fn new(ca: &TestCa) -> Self {
        let server = MockServer::start().await;
        let proxy = tls_proxy(*server.address(), ca, &["127.0.0.1", "localhost"]).await;
        Self { server, proxy }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.proxy.port)
    }

    fn url(&self, path: &str) -> String {
        format!("https://{}{path}", self.host())
    }

    async fn answers(&self, at: &str, answer: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path(at))
            .respond_with(answer)
            .mount(&self.server)
            .await;
    }

    /// The path and login of every request so far.
    async fn seen(&self) -> Vec<(String, Option<String>)> {
        let requests = self.server.received_requests().await.unwrap();
        requests
            .iter()
            .map(|r| {
                let login = r.headers.get("authorization");
                let login = login.map(|v| v.to_str().unwrap().to_string());
                (r.url.path().to_string(), login)
            })
            .collect()
    }
}

/// An env that trusts `ca`, with `[hosts]` helm-repo bindings.
fn bound(ca: &TestCa, tag: &str, hosts: &[(&str, Option<BasicAuth>)]) -> ResolverEnv {
    let file = ca.write(&scratch(tag), "corp.pem");
    let mut env = env(&[("SSL_CERT_FILE", file.to_str().unwrap())]);
    env.helm_repos = hosts
        .iter()
        .map(|(host, login)| (host.to_string(), login.clone()))
        .collect();
    env
}

#[tokio::test]
async fn credentials_only_to_their_https_host() {
    let ca = TestCa::new("corp");
    let a = Https::new(&ca).await;
    a.answers("/x/index.yaml", ok(INDEX)).await;
    let port = a.proxy.port;
    let local = format!("localhost:{port}");
    let other_port = format!("127.0.0.1:{}", port ^ 1);
    let upper = format!("https://LocalHost:{port}/x");
    let (own, url) = (a.host(), a.url("/x"));
    let rows = [
        (own.as_str(), Some(login()), url.as_str(), Some(BASIC)),
        (&local, Some(login()), &upper, Some(BASIC)),
        // A variable is not set.
        (&own, None, &url, None),
        (&local, Some(login()), &url, None),
        (&other_port, Some(login()), &url, None),
        ("127.0.0.1", Some(login()), &url, None),
        ("0.0.1", Some(login()), &url, None),
    ];
    for (i, (host, login, repo, sent)) in rows.into_iter().enumerate() {
        let mut env = bound(&ca, "helm-login", &[(host, login)]);
        let lines = traced(&mut env);
        assert_eq!(redis(env, repo).await, index_versions(), "{host} {repo}");
        let seen = a.seen().await;
        assert_eq!(seen.len(), i + 1);
        assert_eq!(seen[i].1.as_deref(), sent, "{host} {repo}");
        for line in lines.lock().unwrap().iter() {
            assert!(!line.contains("s3cr3t") && !line.contains("dXMz"), "{line}");
        }
    }
}

/// Fails before any request, also when the variables are not set: an
/// anonymous request would hide the mistake (D738).
#[tokio::test]
async fn http_with_a_binding_is_refused() {
    let server = serving(ok(INDEX)).await;
    let port = server.address().port();
    let ca = TestCa::new("corp");
    let own = format!("127.0.0.1:{port}");
    let url = format!("http://{own}/x");
    let upper = format!("http://LocalHost:{port}/x");
    let refused = [
        (own.as_str(), Some(login()), url.as_str()),
        (&own, None, &url),
        ("127.0.0.1", Some(login()), &url),
        ("127.0.0.1:8443", None, &url),
        ("localhost", Some(login()), &upper),
    ];
    for (host, login, repo) in refused {
        let env = bound(&ca, "helm-http", &[("other", None), (host, login)]);
        assert_eq!(
            redis(env, repo).await,
            Err(
                "http repository with a credential binding: credentials are never sent over http"
                    .into()
            ),
            "{host} {repo}"
        );
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
    let env = bound(&ca, "helm-http", &[("localhost", Some(login()))]);
    assert_eq!(redis(env, &url).await, index_versions());
    let seen = server.received_requests().await.unwrap();
    assert!(!seen[0].headers.contains_key("authorization"));
}

/// D761 for this client: whatever the chain, only the first request, to the
/// bound host, has the login.
#[tokio::test]
async fn cross_origin_redirect_drops_credentials() {
    let ca = TestCa::new("corp");
    for chain in [&[1][..], &[1, 1], &[1, 0], &[1, 0, 0], &[1, 1, 0, 1]] {
        for status in [301, 302, 303, 307, 308] {
            for login in [Some(login()), None] {
                let servers = [Https::new(&ca).await, Https::new(&ca).await];
                let mut at = (0, "/x/index.yaml".to_string());
                let mut want = [
                    vec![(at.1.clone(), login.as_ref().map(|_| BASIC.into()))],
                    vec![],
                ];
                for (i, &next) in chain.iter().enumerate() {
                    let to = format!("/h{i}");
                    let answer = ResponseTemplate::new(status)
                        .insert_header("location", servers[next].url(&to));
                    servers[at.0].answers(&at.1, answer).await;
                    want[next].push((to.clone(), None));
                    at = (next, to);
                }
                servers[at.0].answers(&at.1, ok(INDEX)).await;
                let hosts = login.map(|l| (servers[0].host(), Some(l)));
                let hosts: Vec<_> = hosts.iter().map(|(h, l)| (h.as_str(), l.clone())).collect();
                let env = bound(&ca, "helm-chain", &hosts);
                let got = redis(env, &servers[0].url("/x")).await;
                assert_eq!(got, index_versions(), "{chain:?} {status}");
                for (server, want) in servers.iter().zip(want) {
                    assert_eq!(server.seen().await, want, "{chain:?} {status}");
                }
            }
        }
    }
}

#[tokio::test]
async fn https_to_http_redirect_is_refused() {
    let ca = TestCa::new("corp");
    let a = Https::new(&ca).await;
    let plain = serving(ok(INDEX)).await;
    let target = format!("{}/x/index.yaml?sig=s3cr3t", plain.uri());
    a.answers("/x/index.yaml", redirect(&target)).await;
    let env = bound(&ca, "helm-downgrade", &[(&a.host(), Some(login()))]);
    assert_eq!(
        redis(env, &a.url("/x")).await,
        Err(format!(
            "index.yaml: 302 Found: redirect to {} refused (https to http)",
            plain.uri()
        ))
    );
    assert_eq!(plain.received_requests().await.unwrap().len(), 0);
}

#[tokio::test]
async fn redirect_loop_ends() {
    let ca = TestCa::new("corp");
    let a = Https::new(&ca).await;
    a.answers("/x/index.yaml", redirect("/x/index.yaml")).await;
    let env = bound(&ca, "helm-loop", &[]);
    assert_eq!(
        redis(env, &a.url("/x")).await,
        Err(format!(
            "index.yaml: 302 Found: redirect to {} refused (more than 10 redirects)",
            a.url("")
        ))
    );
    assert_eq!(a.seen().await.len(), 11);
}

#[test]
fn basic_auth_debug_is_redacted() {
    let mut env = env(&[]);
    env.helm_repos = BTreeMap::from([("h".to_string(), Some(login()))]);
    for text in [format!("{:?}", login()), format!("{env:?}")] {
        assert!(text.contains("BasicAuth(..)"), "{text}");
        assert!(!text.contains("s3cr3t") && !text.contains("us3r"), "{text}");
    }
}

/// Two charts; the answer takes long enough for lookups to overlap.
fn slow_index() -> ResponseTemplate {
    let more = "  mysql:\n  - {name: mysql, version: 9.0.0, urls: [a]}\n  none: []\n";
    ok(format!("{INDEX}{more}")).set_delay(Duration::from_millis(100))
}

#[tokio::test]
async fn one_request_per_repository() {
    let server = serving(slow_index()).await;
    let url = |tail: &str| RepoUrl::parse(&format!("{}/x{tail}", server.uri())).unwrap();
    let (repo, slash) = (url(""), url("/"));
    let ctx = ctx(env(&[]));
    let mysql = Ok(vec![("9.0.0".to_string(), None)]);
    let got = tokio::join!(
        ctx.helm_versions(&repo, "redis"),
        ctx.helm_versions(&repo, "mysql"),
        ctx.helm_versions(&repo, "none"),
        ctx.helm_versions(&slash, "redis"),
        ctx.helm_versions(&slash, "mysql"),
        ctx.helm_versions(&slash, "none"),
        ctx.helm_versions(&repo, "redis"),
        ctx.helm_versions(&slash, "redis"),
    );
    assert_eq!((&got.0, &got.3), (&index_versions(), &index_versions()));
    assert_eq!((&got.6, &got.7), (&index_versions(), &index_versions()));
    assert_eq!((&got.1, &got.4), (&mysql, &mysql));
    assert_eq!((&got.2, &got.5), (&Ok(vec![]), &Ok(vec![])));
    assert_eq!(ctx.helm_versions(&repo, "mysql").await, mysql);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    // Another path is another repository.
    assert!(ctx.helm_versions(&url("/y"), "redis").await.is_err());
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn errors_are_memoised() {
    let server = serving(ResponseTemplate::new(404)).await;
    let repo = RepoUrl::parse(&format!("{}/x", server.uri())).unwrap();
    let ctx = ctx(env(&[]));
    for chart in ["redis", "mysql"] {
        assert_eq!(
            ctx.helm_versions(&repo, chart).await,
            Err("index.yaml: 404 Not Found".into())
        );
    }
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn unknown_chart_is_an_error() {
    let server = serving(slow_index()).await;
    let repo = RepoUrl::parse(&format!("{}/x", server.uri())).unwrap();
    assert_eq!(
        ctx(env(&[])).helm_versions(&repo, "nope").await,
        Err("chart nope not in index.yaml".into())
    );
}

#[tokio::test]
async fn helm_client_is_lazy() {
    let server = serving(slow_index()).await;
    let ctx = ctx(env(&[]));
    assert!(ctx.resolvers_built().is_empty());
    let repo = RepoUrl::parse(&format!("{}/x", server.uri())).unwrap();
    assert_eq!(ctx.helm_versions(&repo, "redis").await, index_versions());
    assert_eq!(ctx.resolvers_built(), ["helm-repo"]);
}

/// The hook for plugin tests, whose files name an https repository.
#[tokio::test]
async fn base_url_replaces_the_host() {
    let server = serving(slow_index()).await;
    let mut env = env(&[]);
    env.base_urls.helm = BTreeMap::from([("charts.example".to_string(), server.uri())]);
    assert_eq!(
        redis(env, "https://charts.example/x").await,
        index_versions()
    );
}

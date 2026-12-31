//! Reads `index.yaml` of a classic Helm repository. An error names at most
//! the origin of a refused redirect, and holds no text of the server.

use std::collections::BTreeMap;
use std::sync::Arc;

use reqwest::StatusCode;
use reqwest::header::CONTENT_ENCODING;
use tokio::sync::Semaphore;

use super::RepoUrl;
use super::index::{self, Index};
use crate::net::Clock;
use crate::net::http::{
    BodyError, Net, Redirects, client, read_capped, refused_redirect, transport_error,
};
use crate::net::tls::Tls;
use crate::registry_host::HostName;
use crate::run::{BasicAuth, Limits, ResolverEnv};

pub(crate) struct HelmRepoClient {
    http: reqwest::Client,
    net: Net,
    clock: Arc<dyn Clock>,
    limits: Limits,
    /// [`ResolverEnv::helm_repos`].
    logins: BTreeMap<String, Option<BasicAuth>>,
    /// One index is parsed at a time.
    parser: Arc<Semaphore>,
    /// [`BaseUrls::helm`](crate::run::BaseUrls::helm).
    #[cfg(feature = "test-support")]
    bases: BTreeMap<String, String>,
}

impl HelmRepoClient {
    pub(crate) fn new(env: &ResolverEnv, tls: &Tls) -> Result<Self, String> {
        Ok(Self {
            http: client(Redirects::HelmRepo, tls)?,
            net: Net::new(env.net.clone()),
            clock: Arc::clone(&env.net.clock),
            limits: env.limits,
            logins: env.helm_repos.clone(),
            parser: Arc::new(Semaphore::new(1)),
            #[cfg(feature = "test-support")]
            bases: env.base_urls.helm.clone(),
        })
    }

    pub(crate) async fn index(&self, repo: &RepoUrl) -> Result<Index, String> {
        let login = self.login(repo)?;
        let body = self
            .body(repo, login)
            .await
            .map_err(|e| format!("index.yaml: {e}"))?;
        self.parsed(body).await
    }

    async fn parsed(&self, body: String) -> Result<Index, String> {
        let clock = Arc::clone(&self.clock);
        let permit = Arc::clone(&self.parser).acquire_owned().await;
        // The runtime has one thread: a long parse on it would hold up every
        // other request, up to its timeout.
        tokio::task::spawn_blocking(move || {
            // Goes with the parse, which runs on if its caller gives up.
            let _permit = permit.expect("never closed");
            index::parse(&body, &clock.stopwatch())
        })
        .await
        .unwrap_or_else(|_| Err("index.yaml: the parser failed".into()))
    }

    /// The login that `repo` gets: only over https, and only that of exactly
    /// its host and port (D738). An http repository on a host with any
    /// binding is refused, because an anonymous request would hide the
    /// mistake.
    fn login(&self, repo: &RepoUrl) -> Result<Option<&BasicAuth>, String> {
        if repo.is_https() {
            let binding = self.logins.get(&repo.host_key());
            self.trace_login(repo, binding);
            return Ok(binding.and_then(Option::as_ref));
        }
        let same_host =
            |key: &String| HostName::parse(key).is_some_and(|key| key.host() == repo.host());
        if self.logins.keys().any(same_host) {
            return Err(
                "http repository with a credential binding: credentials are never sent over http"
                    .into(),
            );
        }
        self.trace_login(repo, None);
        Ok(None)
    }

    /// Which credential the index of `repo` is asked with; never its value.
    fn trace_login(&self, repo: &RepoUrl, binding: Option<&Option<BasicAuth>>) {
        let source = match binding {
            Some(Some(_)) => "[hosts] helm-repo binding (Basic)",
            Some(None) => "anonymous ([hosts] helm-repo binding, variable unset or empty)",
            None => "anonymous",
        };
        self.net
            .trace()
            .emit(|| format!("creds helm-repo {}: {source}", repo.host_key()));
    }

    fn url(&self, repo: &RepoUrl) -> reqwest::Url {
        let url = repo.index_url();
        #[cfg(feature = "test-support")]
        if let Some(base) = self.bases.get(&repo.host_key()) {
            return format!("{base}{}", url.path()).parse().expect("a test URL");
        }
        url
    }

    async fn body(&self, repo: &RepoUrl, login: Option<&BasicAuth>) -> Result<String, String> {
        let transport = |e: reqwest::Error| transport_error(&e.without_url());
        let mut request = self.http.get(self.url(repo));
        if let Some(BasicAuth { user, password }) = login {
            // `Net::send` keeps it on this origin (D761).
            request = request.basic_auth(user, Some(password));
        }
        let resp = self.net.send(request).await.map_err(transport)?;
        match resp.status() {
            StatusCode::OK => {}
            s @ StatusCode::UNAUTHORIZED => {
                return Err(format!(
                    "{s} (login: [hosts] with kind = \"helm-repo\" in the global config, \
                     sent over https only)"
                ));
            }
            s => {
                return Err(format!(
                    "{s}{}",
                    refused_redirect(Redirects::HelmRepo, &resp)
                ));
            }
        }
        // The client takes the header away with the gzip it unpacks.
        let packed = |v: &reqwest::header::HeaderValue| !v.is_empty() && v != "identity";
        if resp.headers().get_all(CONTENT_ENCODING).iter().any(packed) {
            return Err("unsupported content encoding".into());
        }
        let body = read_capped(resp, self.limits).await.map_err(|e| match e {
            BodyError::Transport(e) => transport(e),
            BodyError::TooLarge(m) => m,
        })?;
        String::from_utf8(body).map_err(|_| "not a repository index".into())
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Waker};
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::net::{Stopwatch, SystemClock, Trace};

    /// Counts the parses that start, and notes what each finds of the permit.
    #[derive(Default)]
    struct Parses {
        parser: OnceLock<Arc<Semaphore>>,
        started: AtomicUsize,
        free_permits: Arc<AtomicUsize>,
    }

    impl Clock for Parses {
        fn now(&self) -> SystemTime {
            SystemClock.now()
        }

        fn sleep(&self, d: Duration) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
            SystemClock.sleep(d)
        }

        fn jitter(&self) -> f64 {
            0.0
        }

        fn stopwatch(&self) -> Stopwatch {
            self.started.fetch_add(1, Ordering::SeqCst);
            let parser = Arc::clone(self.parser.get().expect("set by the test"));
            let free = Arc::clone(&self.free_permits);
            Box::new(move || {
                free.fetch_max(parser.available_permits(), Ordering::SeqCst);
                Duration::ZERO
            })
        }
    }

    #[test]
    fn the_debug_line_names_the_login() {
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let mut env = ResolverEnv::from_vars(&BTreeMap::new(), None, Default::default()).unwrap();
        env.net.trace = Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        let login = BasicAuth {
            user: "u-SECRET".into(),
            password: "p-SECRET".into(),
        };
        env.helm_repos = BTreeMap::from([("bound".into(), Some(login)), ("unset".into(), None)]);
        let client = HelmRepoClient::new(&env, &Tls::bundled().unwrap()).unwrap();
        for host in ["bound", "unset", "anon"] {
            let repo = RepoUrl::parse(&format!("https://{host}/charts")).unwrap();
            client.login(&repo).unwrap();
        }
        assert_eq!(
            *lines.lock().unwrap(),
            [
                "creds helm-repo bound: [hosts] helm-repo binding (Basic)",
                "creds helm-repo unset: anonymous ([hosts] helm-repo binding, variable unset or empty)",
                "creds helm-repo anon: anonymous",
            ]
        );
    }

    /// The time limit and the memory are those of one parse: none starts, and
    /// no time of it runs, beside another.
    #[test]
    fn one_index_is_parsed_at_a_time() {
        // With one blocking thread, whatever was handed to it before a later
        // task has run when that task ends.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let parses = Arc::new(Parses::default());
            let mut env =
                ResolverEnv::from_vars(&BTreeMap::new(), None, Default::default()).unwrap();
            env.net.clock = Arc::clone(&parses) as Arc<dyn Clock>;
            let client = HelmRepoClient::new(&env, &Tls::bundled().unwrap()).unwrap();
            parses.parser.set(Arc::clone(&client.parser)).unwrap();

            let another = client.parser.acquire().await.unwrap();
            let mut parse = std::pin::pin!(client.parsed("apiVersion: v1\n".into()));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(parse.as_mut().poll(&mut cx).is_pending());
            tokio::task::spawn_blocking(|| ()).await.unwrap();
            assert_eq!(parses.started.load(Ordering::SeqCst), 0);

            drop(another);
            assert_eq!(parse.await, Ok(Index::default()));
            assert_eq!(parses.started.load(Ordering::SeqCst), 1);
            assert_eq!(parses.free_permits.load(Ordering::SeqCst), 0);
        });
    }
}

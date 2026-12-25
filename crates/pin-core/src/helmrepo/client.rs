//! Reads `index.yaml` of a classic Helm repository. An error names at most
//! the origin of a refused redirect, and holds no text of the server.

use std::collections::BTreeMap;
use std::sync::Arc;

use reqwest::StatusCode;
use reqwest::header::CONTENT_ENCODING;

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
        let clock = Arc::clone(&self.clock);
        // The runtime has one thread: a long parse on it would hold up every
        // other request, up to its timeout.
        tokio::task::spawn_blocking(move || index::parse(&body, &clock.stopwatch()))
            .await
            .unwrap_or_else(|_| Err("index.yaml: the parser failed".into()))
    }

    /// The login that `repo` gets: only over https, and only that of exactly
    /// its host and port (D738). An http repository on a host with any
    /// binding is refused, because an anonymous request would hide the
    /// mistake.
    fn login(&self, repo: &RepoUrl) -> Result<Option<&BasicAuth>, String> {
        if repo.is_https() {
            return Ok(self.logins.get(&repo.host_key()).and_then(Option::as_ref));
        }
        let same_host =
            |key: &String| HostName::parse(key).is_some_and(|key| key.host() == repo.host());
        if self.logins.keys().any(same_host) {
            return Err(
                "http repository with a credential binding: credentials are never sent over http"
                    .into(),
            );
        }
        Ok(None)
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

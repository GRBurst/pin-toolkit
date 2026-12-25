//! Reads `index.yaml` of a classic Helm repository. No error holds a URL or
//! text of the server.

use reqwest::StatusCode;
use reqwest::header::CONTENT_ENCODING;

use super::RepoUrl;
use super::index::{self, Index};
use crate::net::http::transport_error;
use crate::net::http::{BodyError, Net, Redirects, client, read_capped, refused_redirect};
use crate::net::tls::Tls;
use crate::run::{Limits, ResolverEnv};

pub(crate) struct HelmRepoClient {
    http: reqwest::Client,
    net: Net,
    limits: Limits,
}

impl HelmRepoClient {
    pub(crate) fn new(env: &ResolverEnv, tls: &Tls) -> Result<Self, String> {
        Ok(Self {
            http: client(Redirects::HelmRepo, tls)?,
            net: Net::new(env.net.clone()),
            limits: env.limits,
        })
    }

    /// The index of `repo`; an error starts with `index.yaml: `.
    pub(crate) async fn index(&self, repo: &RepoUrl) -> Result<Index, String> {
        let body = self
            .body(repo)
            .await
            .map_err(|e| format!("index.yaml: {e}"))?;
        index::parse(&body)
    }

    async fn body(&self, repo: &RepoUrl) -> Result<String, String> {
        let transport = |e: reqwest::Error| transport_error(&e.without_url());
        let request = self.http.get(repo.index_url());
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

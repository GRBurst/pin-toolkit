//! Registry v2 client: resolve an image reference to its immutable manifest
//! digest on any registry host (M4a Task 2: the M1 Docker-Hub-only gate is
//! gone; without a `base_urls` override the base is the Docker Hub default
//! for `docker.io`, else `https://{host}`).
//!
//! Flow: anonymous `HEAD /v2/{repo}/manifests/{tag}`; on 401 parse
//! `WWW-Authenticate`, fetch a bearer token with the ref's host's
//! credentials (per-host Basic or Bearer, M4a), retry with
//! `Authorization: Bearer`. The digest comes from the
//! `Docker-Content-Digest` header, falling back to `GET` + sha256 of the body.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use reqwest::StatusCode;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::net::Trace;
use crate::net::tls::Tls;
use crate::oci::creds::{
    AuthFile, Found, Helpers, LookupMemo, canonical_host, find, read_auth_files,
};
use crate::oci::image_ref::ImageRef;
use crate::run::{CredLocations, Limits};
use crate::ver::age::parse_rfc3339_unix;

const DEFAULT_DOCKER_HUB_BASE: &str = "https://registry-1.docker.io";
/// Default Docker Hub API base (M4b-1 `tag_timestamps`); the tags URL is
/// `{base}/v2/repositories/<repo>/tags` — the base itself must NOT carry
/// a `/v2` segment.
const DEFAULT_HUB_API_BASE: &str = "https://hub.docker.com";

/// Docker Hub tags API URL for one page (M4b-1).
fn hub_tags_url(base: &str, repo: &str) -> String {
    format!("{base}/v2/repositories/{repo}/tags?page_size=100")
}
const MANIFEST_ACCEPT: &str = "application/vnd.docker.distribution.manifest.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.index.v1+json";

/// `config.mediaType` of a Helm chart manifest (C5).
pub const HELM_CONFIG_MEDIA_TYPE: &str = "application/vnd.cncf.helm.config.v1+json";

/// `sha256:` + lowercase hex of `body`: the digest a registry names a
/// manifest by (the bytes it served).
pub fn manifest_digest(body: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(body);
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{hex}")
}

/// Errors from registry lookups. Plain enum + manual `Display`; no thiserror.
/// `Clone` so the per-run memo can cache failed lookups (§6.7, review L4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegError {
    /// The reference could not be resolved (404, bad token response, ...).
    Unresolved(String),
    /// Transport or HTTP-level failure.
    Network(String),
}

impl fmt::Display for RegError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegError::Unresolved(msg) => write!(f, "unresolved: {msg}"),
            RegError::Network(msg) => write!(f, "network error: {msg}"),
        }
    }
}

/// Per-host registry credentials (M4a). `Debug` redacts the secret
/// (T-D29).
#[derive(Clone, PartialEq)]
pub enum HostCreds {
    /// HTTP Basic (registry token endpoint), e.g. Docker Hub.
    Basic { user: String, password: String },
    /// Pre-issued token sent as `Authorization: Bearer`, e.g. GitHub
    /// Packages.
    Bearer { token: String },
    /// OAuth2 refresh token (a config `identitytoken`, design §6.4, D70),
    /// exchanged at the token endpoint by
    /// `POST grant_type=refresh_token`.
    Refresh { token: String },
}

impl fmt::Debug for HostCreds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secret = crate::secret::Redacted;
        match self {
            HostCreds::Basic { user, .. } => f
                .debug_struct("Basic")
                .field("user", user)
                .field("password", &secret)
                .finish(),
            HostCreds::Bearer { .. } => f.debug_struct("Bearer").field("token", &secret).finish(),
            HostCreds::Refresh { .. } => f.debug_struct("Refresh").field("token", &secret).finish(),
        }
    }
}

/// Registry credentials (design §6): the T1 env map (keyed by registry
/// host, e.g. `"docker.io"`, `"ghcr.io"`; also the `with_host` test hook)
/// and the parsed auth files of T2 and T3 in tier order, looked up per
/// (host, repository) and memoised.
#[derive(Debug, Clone, Default)]
pub struct Creds {
    hosts: HashMap<String, HostCreds>,
    files: Arc<Vec<AuthFile>>,
    /// The `none` line's list: `T1 env`, then every candidate file.
    searched: Arc<Vec<String>>,
    memo: Arc<LookupMemo>,
    /// Credential helpers: PATH dirs, environment, cwd, timeout and the
    /// (helper, server) memo (design §6.5).
    helpers: Helpers,
}

/// T1 map and files; `searched`, the memo and the helpers are ignored, and a parsed
/// file without auths, credHelpers or credsStore counts as absent.
impl PartialEq for Creds {
    fn eq(&self, other: &Self) -> bool {
        fn present(files: &[AuthFile]) -> Vec<&AuthFile> {
            files.iter().filter(|f| !f.is_empty()).collect()
        }
        self.hosts == other.hosts && present(&self.files) == present(&other.files)
    }
}

impl Creds {
    /// No credentials: every request is anonymous. Only test and
    /// `test-support` code build a `Creds` directly; production reads it
    /// through `ResolverEnv`.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub fn none() -> Self {
        Self::default()
    }

    /// Test-support reader (the pin-ci driver and live tests): T1 from the
    /// **process** environment (`DOCKERHUB_USER`+`DOCKERHUB_TOKEN` ->
    /// `docker.io` Basic, `GITHUB_TOKEN` -> `ghcr.io` Bearer), then the T3
    /// default files of `home` in order: `~/.config/containers/auth.json`,
    /// then `~/.docker/config.json` (design §6.1; no location variables,
    /// no PATH, so no credential helper is ever found). Missing or
    /// malformed files are skipped, never fatal. Production builds
    /// `Creds` through `ResolverEnv::creds` (`Creds::load`).
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub fn load_from(home: Option<&Path>) -> Self {
        Self::load_from_env(home, |var| std::env::var(var).ok())
    }

    /// [`Creds::load_from`] with the T1 variables read through `env`
    /// (unit tests inject): [`Creds::load`] without location variables,
    /// i.e. T1, then `~/.config/containers/auth.json`, then
    /// `~/.docker/config.json`.
    pub(crate) fn load_from_env<F>(home: Option<&Path>, env: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        Self::load(home, &CredLocations::default(), env)
    }

    /// All tiers (design §6.1): T1 from `env`, then the T2 and T3 auth
    /// files of `home` and `loc`, read now. Missing, unreadable and invalid
    /// files are skipped and named in the `none` debug line.
    pub fn load<F>(home: Option<&Path>, loc: &CredLocations, env: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut hosts: HashMap<String, HostCreds> = HashMap::new();
        if let (Some(user), Some(password)) = (
            env("DOCKERHUB_USER").filter(|s| !s.is_empty()),
            env("DOCKERHUB_TOKEN").filter(|s| !s.is_empty()),
        ) {
            hosts.insert("docker.io".to_string(), HostCreds::Basic { user, password });
        }
        if let Some(token) = env("GITHUB_TOKEN").filter(|s| !s.is_empty()) {
            hosts.insert("ghcr.io".to_string(), HostCreds::Bearer { token });
        }
        let (files, searched) = read_auth_files(home, loc);
        Self {
            hosts,
            files: Arc::new(files),
            searched: Arc::new(searched),
            memo: Arc::default(),
            helpers: Helpers::new(home, loc),
        }
    }

    /// Credentials for `host`, if any: static and host-only (T1, then the
    /// first file whose host `auths` step yields). The registry client
    /// uses `Creds::lookup`; this stays for tests.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub fn for_host(&self, host: &str) -> Option<&HostCreds> {
        let host = canonical_host(host);
        let host = host.as_str();
        self.hosts.get(host).or_else(|| {
            self.files
                .iter()
                .find_map(|f| f.host_step(host).and_then(|(_, c)| c))
        })
    }

    /// The credentials for (host, repository) per design §6.1, memoised:
    /// one `creds {host}/{repo}: …` debug line per pair, also under
    /// concurrency (the line is emitted inside the cell's init).
    pub(crate) async fn lookup(&self, host: &str, repo: &str, trace: &Trace) -> Option<Found> {
        let host = canonical_host(host);
        let host = host.as_str();
        let cell = {
            let mut memo = self
                .memo
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(
                memo.entry((host.to_string(), repo.to_string()))
                    .or_default(),
            )
        };
        cell.get_or_init(|| async {
            let found = find(&self.hosts, &self.files, &self.helpers, host, repo, trace).await;
            match &found {
                Some(f) => trace.emit(|| format!("creds {host}/{repo}: {}", f.source)),
                None => trace.emit(|| {
                    let searched = if self.searched.is_empty() {
                        "T1 env".to_string()
                    } else {
                        self.searched.join("; ")
                    };
                    format!("creds {host}/{repo}: none (searched: {searched})")
                }),
            }
            found
        })
        .await
        .clone()
    }

    /// Test hook: add/replace the credentials for one host.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub fn with_host(mut self, host: &str, creds: HostCreds) -> Self {
        self.hosts.insert(host.to_string(), creds);
        self
    }

    /// The credential-helper timeout (default 30 s; `limits.helper-timeout-secs`,
    /// set by `ResolverEnv::creds()`).
    pub fn with_helper_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.helpers.timeout = timeout;
        self
    }
}

/// Config keys to look up for `host`, in precedence order (constraint 4;
/// docker.io keeps the M1 key list and order).
pub(crate) fn config_keys_for_host(host: &str) -> Vec<String> {
    if host == "docker.io" {
        return vec![
            "https://index.docker.io/v1/".to_string(),
            "https://docker.io".to_string(),
            "index.docker.io/v1/".to_string(),
            "docker.io".to_string(),
        ];
    }
    vec![host.to_string(), format!("https://{host}")]
}

/// Config entry -> credentials: a non-empty `identitytoken` -> Refresh,
/// else `username`+`password` -> Basic, else `auth` (base64
/// `user:password`) -> Basic, else `None`.
pub(crate) fn entry_to_creds(entry: &serde_json::Value) -> Option<HostCreds> {
    // D70 / design §6.4 (H1): a non-empty identitytoken comes first.
    // `docker login` / `az acr login` write it next to a placeholder
    // `auth`, and only the refresh token is accepted by the registry.
    if let Some(token) = entry
        .get("identitytoken")
        .and_then(serde_json::Value::as_str)
        .filter(|t| !t.is_empty())
    {
        return Some(HostCreds::Refresh {
            token: token.to_string(),
        });
    }
    if let (Some(user), Some(pass)) = (
        entry.get("username").and_then(serde_json::Value::as_str),
        entry.get("password").and_then(serde_json::Value::as_str),
    ) {
        return Some(HostCreds::Basic {
            user: user.to_string(),
            password: pass.to_string(),
        });
    }
    // What `docker login` writes: `auth` = base64("user:password").
    entry
        .get("auth")
        .and_then(serde_json::Value::as_str)
        .and_then(decode_basic_auth)
        .map(|(user, password)| HostCreds::Basic { user, password })
}

/// `base64("user:password")` (standard alphabet, padding optional) ->
/// `(user, password)`, split at the first `:`; anything else -> `None`.
fn decode_basic_auth(b64: &str) -> Option<(String, String)> {
    let mut bits: u32 = 0;
    let mut n = 0;
    let mut out = Vec::with_capacity(b64.len() * 3 / 4);
    for c in b64.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    let text = String::from_utf8(out).ok()?;
    let (user, password) = text.split_once(':')?;
    (!user.is_empty()).then(|| (user.to_string(), password.to_string()))
}

/// Token cache key: `[host, realm, service, scope, cred_id]` (design §6.2).
/// `cred_id` (`Found::id`) is a label, not a value: it names the same
/// credentials only while the `Creds` (files read once at load) and this
/// cache share a lifetime, which `RegistryClient::try_new` guarantees (no
/// API swaps the creds of a client).
type TokenKey = [String; 5];

impl fmt::Debug for RegistryClient {
    /// `creds` print redacted; cached bearer tokens are never printed
    /// (M5d review-1 L5).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistryClient")
            .field("creds", &self.creds)
            .field("base_urls", &self.base_urls)
            .field("hub_base", &self.hub_base)
            .field("tokens", &crate::secret::Redacted)
            .finish_non_exhaustive()
    }
}

/// Client for the registry HTTP v2 API (M4a: per-host credentials; every
/// host resolves — `base_urls` override, Docker Hub default, else
/// `https://{host}`).
///
/// The token cache is a `tokio::sync::Mutex` so `digest` is concurrency-safe
/// (M1's orchestrator calls it from concurrent tasks). The cache sits behind
/// `Arc`, so clones share it (M5c, P11). Lookups are memoised per run in
/// `Ctx`, not here (D19). `Debug` prints no secret (P-redact).
#[derive(Clone)]
pub struct RegistryClient {
    /// Bodiless registry and Hub API requests (`Redirects::Registry`).
    http: reqwest::Client,
    /// Token endpoint requests (`Redirects::Token`: no cross-origin
    /// 307/308, D71).
    token_http: reqwest::Client,
    creds: Creds,
    base_urls: HashMap<String, String>,
    /// Test hook: override the Docker Hub API base (M4b-1);
    /// `None` → `DEFAULT_HUB_API_BASE` (tags URL `{base}/v2/repositories/…`).
    hub_base: Option<String>,
    /// Bearer tokens keyed by [`TokenKey`] `[host, realm, service, scope,
    /// cred_id]`: a token is only ever replayed to the host that
    /// challenged for it (§7.3, review H1), and only with the credentials
    /// that obtained it (design §6.2).
    tokens: Arc<Mutex<HashMap<TokenKey, String>>>,
    /// Retry policy, clock and debug lines for every request (D64).
    net: crate::net::http::Net,
    /// Tag-list caps (`[limits]`; the defaults unless the front-end sets them).
    limits: Limits,
}

impl RegistryClient {
    /// `base_urls` maps a registry host key (e.g. `"docker.io"`) to a base URL;
    /// a missing `"docker.io"` entry falls back to `https://registry-1.docker.io`.
    /// Panics if the HTTP client cannot be built (test convenience; see
    /// [`RegistryClient::try_new`]).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn new(creds: Creds, base_urls: HashMap<String, String>) -> Self {
        Self::try_new(creds, base_urls).expect("reqwest client builds")
    }

    /// Like [`RegistryClient::new`], but an HTTP client construction error
    /// is returned as `"http client: {e}"` (review L5). Trusts the bundled
    /// roots only; a run's client gets its TLS from `Ctx` (F3).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn try_new(creds: Creds, base_urls: HashMap<String, String>) -> Result<Self, String> {
        Self::try_with_tls(creds, base_urls, &Tls::bundled()?)
    }

    /// [`RegistryClient::try_new`] with the TLS trust `tls` for both the
    /// registry and the token client.
    pub(crate) fn try_with_tls(
        creds: Creds,
        base_urls: HashMap<String, String>,
        tls: &Tls,
    ) -> Result<Self, String> {
        let http = crate::net::http::client(crate::net::http::Redirects::Registry, tls)?;
        let token_http = crate::net::http::client(crate::net::http::Redirects::Token, tls)?;
        Ok(Self {
            http,
            token_http,
            creds,
            base_urls,
            hub_base: None,
            tokens: Arc::new(Mutex::new(HashMap::new())),
            net: crate::net::http::Net::default(),
            limits: Limits::default(),
        })
    }

    /// The tag-list caps of this client (pages, MiB per list, MiB per
    /// response).
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The network configuration (retry policy, clock, debug lines) for
    /// every request of this client (D64).
    pub fn with_net(mut self, cfg: crate::net::NetConfig) -> Self {
        self.net = crate::net::http::Net::new(cfg);
        self
    }

    /// Test hook: point the Docker Hub API (M4b-1 `tag_timestamps`) at a
    /// mock server.
    pub fn with_hub_base(mut self, url: &str) -> Self {
        self.hub_base = Some(url.to_string());
        self
    }

    /// Registry base URL for `r`'s host: the `base_urls` override, then the
    /// Docker Hub default for `"docker.io"`, then `https://{host}` (M4a
    /// Task 2: every host resolves; the M1 "no base URL" error is gone).
    fn base_for(&self, r: &ImageRef) -> String {
        let host = r.host_str();
        if let Some(base) = self.base_urls.get(host) {
            return base.clone();
        }
        if host == "docker.io" {
            DEFAULT_DOCKER_HUB_BASE.to_string()
        } else {
            format!("https://{host}")
        }
    }

    /// Resolve `r` to `"sha256:<64 hex>"`.
    pub async fn digest(&self, r: &ImageRef) -> Result<String, RegError> {
        let base = self.base_for(r);
        let path = format!("/v2/{}/manifests/{}", r.api_repo(), r.effective_tag());
        let not_found =
            || RegError::Unresolved(format!("{}:{} not found", r.api_repo(), r.effective_tag()));

        let first = self
            .net
            .send(
                self.http
                    .head(format!("{base}{path}"))
                    .header(reqwest::header::ACCEPT, MANIFEST_ACCEPT),
            )
            .await
            .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))?;

        match first.status() {
            s if s.is_success() => self.digest_from_head(r, first, &base, &path).await,
            StatusCode::UNAUTHORIZED => {
                let Some(www) = first
                    .headers()
                    .get(reqwest::header::WWW_AUTHENTICATE)
                    .and_then(|v| v.to_str().ok())
                else {
                    return Err(RegError::Unresolved(format!(
                        "401 without WWW-Authenticate at {path}"
                    )));
                };
                challenge_check(&format!("{base}{path}"), first.url(), www, r.host_str())?;
                let retry = self
                    .challenge_retry(
                        reqwest::Method::HEAD,
                        &format!("{base}{path}"),
                        Some(MANIFEST_ACCEPT),
                        r,
                        www,
                        &path,
                    )
                    .await?;
                match retry.status() {
                    s if s.is_success() => self.digest_from_head(r, retry, &base, &path).await,
                    StatusCode::UNAUTHORIZED => {
                        Err(RegError::Unresolved("authentication failed".to_string()))
                    }
                    StatusCode::NOT_FOUND => Err(not_found()),
                    s => Err(RegError::Network(format!(
                        "{s} at {path}{}",
                        crate::net::http::refused_redirect(
                            crate::net::http::Redirects::Registry,
                            &retry
                        )
                    ))),
                }
            }
            StatusCode::NOT_FOUND => Err(not_found()),
            s => Err(RegError::Network(format!(
                "{s} at {path}{}",
                crate::net::http::refused_redirect(crate::net::http::Redirects::Registry, &first)
            ))),
        }
    }

    /// Digest from a successful HEAD: the `Docker-Content-Digest` header when
    /// it starts with `sha256:` (then it must be exactly 64 lowercase hex, else
    /// `malformed Docker-Content-Digest at {path}`: server data reaches the
    /// file, D78 / T13 review M2), else `GET` + sha256 of the body.
    async fn digest_from_head(
        &self,
        r: &ImageRef,
        head: reqwest::Response,
        base: &str,
        path: &str,
    ) -> Result<String, RegError> {
        if let Some(digest) = head
            .headers()
            .get("docker-content-digest")
            .and_then(|v| v.to_str().ok())
            .filter(|d| d.starts_with("sha256:"))
        {
            return if crate::oci::image_ref::is_sha256_digest(digest) {
                Ok(digest.to_string())
            } else {
                Err(RegError::Unresolved(format!(
                    "malformed Docker-Content-Digest at {path}"
                )))
            };
        }
        let resp = self
            .get_authed(&format!("{base}{path}"), Some(MANIFEST_ACCEPT), r)
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return if status == StatusCode::NOT_FOUND {
                Err(RegError::Unresolved(format!(
                    "{}:{} not found",
                    r.api_repo(),
                    r.effective_tag()
                )))
            } else {
                Err(RegError::Network(format!(
                    "{status} at {path}{}",
                    crate::net::http::refused_redirect(
                        crate::net::http::Redirects::Registry,
                        &resp
                    )
                )))
            };
        }
        let body = read_capped_body(resp, self.limits, "manifest").await?;
        Ok(manifest_digest(&body))
    }

    /// Resolve the Helm chart manifest `r` (an OCI artifact, C5) to the
    /// `sha256:` of the body served for the OCI Accept list (what Helm
    /// pulls by digest). Not a Helm chart (config media type) -> `Unresolved`.
    pub async fn chart_digest(&self, r: &ImageRef) -> Result<String, RegError> {
        let base = self.base_for(r);
        let path = format!("/v2/{}/manifests/{}", r.api_repo(), r.effective_tag());
        let resp = self
            .get_authed(&format!("{base}{path}"), Some(MANIFEST_ACCEPT), r)
            .await?;
        match resp.status() {
            StatusCode::NOT_FOUND => {
                return Err(RegError::Unresolved(format!(
                    "{}:{} not found",
                    r.api_repo(),
                    r.effective_tag()
                )));
            }
            StatusCode::UNAUTHORIZED => {
                return Err(RegError::Unresolved("authentication failed".to_string()));
            }
            s if s.is_success() => {}
            s => {
                return Err(RegError::Network(format!(
                    "{s} at {path}{}",
                    crate::net::http::refused_redirect(
                        crate::net::http::Redirects::Registry,
                        &resp
                    )
                )));
            }
        }
        let header = resp
            .headers()
            .get("docker-content-digest")
            .and_then(|v| v.to_str().ok())
            .filter(|d| d.starts_with("sha256:"))
            .map(str::to_string);
        let body = read_capped_body(resp, self.limits, "manifest").await?;
        check_helm_manifest(&body)?;
        let digest = manifest_digest(&body);
        if header.is_some_and(|h| h != digest) {
            return Err(RegError::Unresolved(format!(
                "manifest digest mismatch at {path}"
            )));
        }
        Ok(digest)
    }

    /// Anonymous `GET url` (with `Accept: {accept}` when `accept` is
    /// `Some`); on 401 dispatch the `WWW-Authenticate` challenge per host
    /// (see [`challenge_retry`]) and retry once. Returns the final
    /// response; the caller handles its status.
    async fn get_authed(
        &self,
        url: &str,
        accept: Option<&str>,
        r: &ImageRef,
    ) -> Result<reqwest::Response, RegError> {
        let mut req = self.http.get(url);
        if let Some(accept) = accept {
            req = req.header(reqwest::header::ACCEPT, accept);
        }
        let first = self
            .net
            .send(req)
            .await
            .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))?;
        if first.status() != StatusCode::UNAUTHORIZED {
            return Ok(first);
        }
        let Some(www) = first
            .headers()
            .get(reqwest::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
        else {
            return Err(RegError::Unresolved(format!(
                "401 without WWW-Authenticate at {url}"
            )));
        };
        challenge_check(url, first.url(), www, r.host_str())?;
        self.challenge_retry(reqwest::Method::GET, url, accept, r, www, url)
            .await
    }

    /// Dispatch a 401 challenge (`www` header) for a request to `url`
    /// (callers check [`challenge_check`] first), returning the
    /// authenticated retry response. Credentials are looked up by
    /// (host, repository) of `r` (design §6.1):
    /// - `Bearer realm=…` → the token (cached per host, challenge and
    ///   credential identity, design §6.2; the token request itself
    ///   carries the credential) and
    ///   `Authorization: Bearer` on the retry. The scope is trusted as
    ///   issued by the registry (ECR public uses `scope=aws`, not the
    ///   Docker-Hub `repository:…:pull` grammar).
    /// - `Basic realm=…` → the manifest is retried directly with the
    ///   Basic login (no token round-trip, JFrog style); a missing or
    ///   Bearer-only entry fails loud with a `docker login` hint (R1).
    /// - any other scheme → the M1 unparseable-challenge error.
    async fn challenge_retry(
        &self,
        method: reqwest::Method,
        url: &str,
        accept: Option<&str>,
        r: &ImageRef,
        www: &str,
        label: &str,
    ) -> Result<reqwest::Response, RegError> {
        let (host, repo) = (r.host_str(), r.api_repo());
        if let Some((realm, service, scope)) = parse_www_authenticate(www) {
            // D71: the realm was checked by challenge_check.
            let token = self
                .cached_token(&scope, &realm, &service, host, &repo)
                .await?;
            return self
                .retry_request(method, url, accept, format!("Bearer {token}"))
                .await;
        }
        if www
            .split_whitespace()
            .next()
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("basic"))
        {
            let found = self.creds.lookup(host, &repo, self.net.trace()).await;
            return match found.map(|f| f.creds) {
                Some(HostCreds::Basic { user, password }) => {
                    let mut req = self.http.request(method, url);
                    if let Some(a) = accept {
                        req = req.header(reqwest::header::ACCEPT, a);
                    }
                    req = req.basic_auth(user, Some(password));
                    self.net
                        .send(req)
                        .await
                        .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))
                }
                _ => Err(RegError::Unresolved(format!(
                    "{host}: registry requires basic login — docker login {host}"
                ))),
            };
        }
        Err(RegError::Unresolved(format!(
            "unparseable WWW-Authenticate header at {label}: {www}"
        )))
    }

    /// Send `method url` with `Authorization: {authorization}` (plus
    /// `Accept: {accept}` when `Some`).
    async fn retry_request(
        &self,
        method: reqwest::Method,
        url: &str,
        accept: Option<&str>,
        authorization: String,
    ) -> Result<reqwest::Response, RegError> {
        let mut req = self
            .http
            .request(method, url)
            .header(reqwest::header::AUTHORIZATION, authorization);
        if let Some(a) = accept {
            req = req.header(reqwest::header::ACCEPT, a);
        }
        self.net
            .send(req)
            .await
            .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))
    }

    /// Push timestamps (unix seconds) for every tag of a Docker Hub ref,
    /// from the Docker Hub API (M4b-1 release-age guard). Non-Hub refs
    /// short-circuit to `Ok(empty)` without any HTTP. Pages with
    /// `?page_size=100` and follows absolute `next` URLs until exhausted.
    /// Per tag, `tag_last_pushed` is preferred over `last_updated`; a tag
    /// with neither gets no entry. A 404 (unknown repo) yields `Ok(empty)`;
    /// any other failure (network, 429, malformed page) is a `RegError`
    /// with the `hub api:` prefix. A 429/503 is retried per the client's
    /// retry policy (D64); the give-up keeps the `hub api:` text.
    pub async fn tag_timestamps(&self, r: &ImageRef) -> Result<BTreeMap<String, i64>, RegError> {
        if !r.is_docker_hub() {
            return Ok(BTreeMap::new());
        }
        let base = self
            .hub_base
            .clone()
            .unwrap_or_else(|| DEFAULT_HUB_API_BASE.to_string());
        let mut url = hub_tags_url(&base, &r.api_repo());
        let mut out: BTreeMap<String, i64> = BTreeMap::new();
        loop {
            let resp = self
                .net
                .send(self.http.get(&url))
                .await
                .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))?;
            let status = resp.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(BTreeMap::new());
            }
            if !status.is_success() {
                return Err(RegError::Unresolved(format!(
                    "hub api: {status} at {url}{}",
                    crate::net::http::refused_redirect(
                        crate::net::http::Redirects::Registry,
                        &resp
                    )
                )));
            }
            let bytes = read_capped_body(resp, self.limits, "hub api").await?;
            let page: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|_| RegError::Unresolved(format!("hub api: malformed page at {url}")))?;
            let results = page
                .get("results")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| RegError::Unresolved(format!("hub api: malformed page at {url}")))?;
            for t in results {
                let Some(name) = t.get("name").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let ts = t
                    .get("tag_last_pushed")
                    .and_then(serde_json::Value::as_str)
                    .or_else(|| t.get("last_updated").and_then(serde_json::Value::as_str))
                    .and_then(parse_rfc3339_unix);
                if let Some(ts) = ts {
                    out.insert(name.to_string(), ts);
                }
            }
            let Some(next) = page.get("next").and_then(serde_json::Value::as_str) else {
                break;
            };
            if next.is_empty() {
                break;
            }
            url = next.to_string();
        }
        Ok(out)
    }

    /// All tags of the repo, following `Link: <url>; rel="next"` until
    /// exhausted. First request carries `?n=1000`. Anonymous probe first;
    /// 401 → WWW-Authenticate → bearer token (scope `repository:{repo}:pull`)
    /// → retry. 404 → `Unresolved("{repo} not found")`. Not cached here:
    /// the per-run memo (`Ctx::oci_tags`, keyed `(host, api_repo)`) is the
    /// one cache (D19, review M1).
    pub async fn list_tags(&self, r: &ImageRef) -> Result<Vec<String>, RegError> {
        let repo = r.api_repo();
        let limits = self.limits;
        let base = self.base_for(r);
        let mut tags: Vec<String> = Vec::new();
        let list_url = format!("{base}/v2/{repo}/tags/list");
        let mut url = format!("{list_url}?n=1000");
        // Loud limits (§14.1): at most `tag_list_pages` pages and
        // `tag_list_mib` MiB of body over all pages, and a `Link` that
        // names an already requested URL is a loop.
        let mut pages: u32 = 0;
        let mut total: usize = 0;
        let mut requested: HashSet<String> = HashSet::new();
        loop {
            pages += 1;
            if pages > limits.tag_list_pages {
                return Err(RegError::Unresolved(format!(
                    "tag list: more than {} pages (limits.tag-list-pages)",
                    limits.tag_list_pages
                )));
            }
            requested.insert(url.clone());
            let resp = self.get_authed(&url, None, r).await?;
            match resp.status() {
                StatusCode::NOT_FOUND => {
                    return Err(RegError::Unresolved(format!("{repo} not found")));
                }
                StatusCode::UNAUTHORIZED => {
                    return Err(RegError::Unresolved("authentication failed".to_string()));
                }
                s if s.is_success() => {}
                s => {
                    return Err(RegError::Network(format!(
                        "{s} at {url}{}",
                        crate::net::http::refused_redirect(
                            crate::net::http::Redirects::Registry,
                            &resp
                        )
                    )));
                }
            }
            // The body consumes the response; take the `Link` header first.
            let next_link = resp.headers().get(reqwest::header::LINK).cloned();
            // reqwest's `json()` method needs its `json` feature (not
            // enabled); parse the body text with serde_json instead. A
            // missing/`null` `tags` array is an empty list.
            let bytes = read_capped_body(resp, limits, "tag list").await?;
            total += bytes.len();
            if total > limits.tag_list_bytes() {
                return Err(RegError::Unresolved(format!(
                    "tag list: larger than {} MiB in total (limits.tag-list-mib)",
                    limits.tag_list_mib
                )));
            }
            let text = String::from_utf8_lossy(&bytes);
            let body: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| RegError::Network(format!("invalid tag list JSON at {url}: {e}")))?;
            if let Some(arr) = body.get("tags").and_then(serde_json::Value::as_array) {
                for tag in arr {
                    if let Some(t) = tag.as_str() {
                        tags.push(t.to_string());
                    }
                }
            }
            match parse_link_next(next_link.as_ref()) {
                Some(next) => {
                    let next = resolve_link_url(&next, &base);
                    // D71: paging never leaves the base origin (this
                    // host's credentials go with it). An unparseable URL
                    // keeps today's request-builder error.
                    if let (Ok(b), Ok(n)) = (reqwest::Url::parse(&base), reqwest::Url::parse(&next))
                        && !crate::net::http::same_origin(&b, &n)
                    {
                        return Err(RegError::Unresolved(format!(
                            "{repo}: tag list next page is on another origin"
                        )));
                    }
                    // RTFACT-18971: after the origin check, a link that lost
                    // the repo-key path is rebuilt on our list path.
                    let next = rebase_link(&next, &list_url).unwrap_or(next);
                    if requested.contains(&next) {
                        return Err(RegError::Unresolved(format!(
                            "tag list: paging loop at {next}"
                        )));
                    }
                    url = next;
                }
                None => break,
            }
        }
        Ok(tags)
    }

    /// Bearer token for `host`'s challenge `(realm, service, scope)`, from
    /// the cache or the token endpoint, authed with the credentials for
    /// (`host`, `repo`). The cache key carries the credential identity
    /// (`Found::id`, `"anonymous"` without credentials, design §6.2), so a
    /// token is reused only with the credentials that obtained it.
    async fn cached_token(
        &self,
        scope: &str,
        realm: &str,
        service: &str,
        host: &str,
        repo: &str,
    ) -> Result<String, RegError> {
        let found = self.creds.lookup(host, repo, self.net.trace()).await;
        let cred_id = found.as_ref().map_or("anonymous", |f| f.id.as_str());
        let key: TokenKey = [host, realm, service, scope, cred_id].map(str::to_string);
        {
            let cache = self.tokens.lock().await;
            if let Some(token) = cache.get(&key) {
                return Ok(token.clone());
            }
        }
        let token = self
            .fetch_token(
                realm,
                service,
                scope,
                host,
                found.as_ref().map(|f| &f.creds),
            )
            .await?;
        self.tokens.lock().await.insert(key, token.clone());
        Ok(token)
    }

    /// `GET {realm}?service={service}&scope={scope}` with `creds` (the
    /// ones named in the token's cache key): `Basic` -> HTTP Basic auth,
    /// `Bearer` -> `Authorization: Bearer {token}`, none -> no
    /// `Authorization` header. `Refresh` -> the OAuth2 refresh grant
    /// instead (design §6.4): `POST {realm}` with the form
    /// `grant_type=refresh_token&service&scope&client_id=pin-toolkit&refresh_token`,
    /// never a GET; the form body is never logged and, through
    /// `Redirects::Token`, never leaves the realm's origin.
    /// Expects JSON with a non-empty `access_token` or `token` string.
    async fn fetch_token(
        &self,
        realm: &str,
        service: &str,
        scope: &str,
        host: &str,
        creds: Option<&HostCreds>,
    ) -> Result<String, RegError> {
        let get = || {
            self.token_http
                .get(realm)
                .query(&[("service", service), ("scope", scope)])
        };
        let req = match creds {
            Some(HostCreds::Basic { user, password }) => get().basic_auth(user, Some(password)),
            Some(HostCreds::Bearer { token }) => {
                get().header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
            }
            Some(HostCreds::Refresh { token }) => self.token_http.post(realm).form(&[
                ("grant_type", "refresh_token"),
                ("service", service),
                ("scope", scope),
                ("client_id", "pin-toolkit"),
                ("refresh_token", token.as_str()),
            ]),
            None => get(),
        };
        let resp = self
            .net
            .send(req)
            .await
            .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))?;
        let status = resp.status();
        // A refused refresh grant is RFC 6749 §5.2 `400 invalid_grant`
        // (review M4ab L2); the body is never read for the text.
        let refresh = matches!(creds, Some(HostCreds::Refresh { .. }));
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
            || (refresh && status == StatusCode::BAD_REQUEST)
        {
            let hint = if host == "ghcr.io" {
                "set GITHUB_TOKEN (PAT with read:packages) or docker login ghcr.io".to_string()
            } else {
                format!("docker login {host}")
            };
            return Err(RegError::Unresolved(format!(
                "{host}: token denied — {hint}"
            )));
        }
        if !status.is_success() {
            return Err(RegError::Unresolved(format!(
                "token endpoint returned {status} at {realm}{}",
                crate::net::http::refused_redirect(crate::net::http::Redirects::Token, &resp)
            )));
        }
        // reqwest's `json()` method needs its `json` feature (not enabled);
        // parse the body text with serde_json instead.
        let bytes = read_capped_body(resp, self.limits, "token response")
            .await
            .map_err(|e| match e {
                RegError::Network(m) => {
                    RegError::Unresolved(format!("token response unreadable: {m}"))
                }
                other => other,
            })?;
        let body: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| RegError::Unresolved(format!("token response is not JSON: {e}")))?;
        // The first non-empty string of `access_token` (the OAuth2 field,
        // preferred as in docker/distribution) and `token`: a null or
        // empty field never shadows the other (review M4ab L3).
        let token = ["access_token", "token"]
            .iter()
            .find_map(|k| body.get(k)?.as_str().filter(|t| !t.is_empty()))
            .map(str::to_string)
            .ok_or_else(|| {
                RegError::Unresolved(format!("token response has no token field: {realm}"))
            })?;
        Ok(token)
    }
}

/// The checks before a 401 challenge is answered: it comes from the
/// request's origin ([`challenge_origin`]), and a Bearer challenge
/// answered over https never names an http token realm (D71). The realm
/// is judged against `from`, the URL that answered, so after a same-host
/// http -> https upgrade an http realm is refused. Runs before any
/// credential is looked up.
fn challenge_check(url: &str, from: &reqwest::Url, www: &str, host: &str) -> Result<(), RegError> {
    challenge_origin(url, from, host)?;
    if let Some((realm, _, _)) = parse_www_authenticate(www)
        && !crate::net::http::realm_allowed(from, &realm)
    {
        return Err(RegError::Unresolved(format!(
            "{host}: token realm is not https"
        )));
    }
    Ok(())
}

/// D71 (M3r review M1): a 401 for a request to `url` must come from `url`'s
/// origin, or from its same-host http -> https upgrade (`from` is the
/// response URL after redirects), so a redirect target never picks the
/// realm or the retry for `host`'s credentials. Checked before any
/// credential lookup.
fn challenge_origin(url: &str, from: &reqwest::Url, host: &str) -> Result<(), RegError> {
    use crate::net::http::{same_host_upgrade, same_origin};
    match reqwest::Url::parse(url) {
        Ok(request) if !same_origin(&request, from) && !same_host_upgrade(&request, from) => Err(
            RegError::Unresolved(format!("{host}: challenge from another origin")),
        ),
        _ => Ok(()),
    }
}

/// Parse `Bearer realm="R",service="S",scope="SC"`: split on commas outside
/// quotes, keys `realm`/`service`/`scope`, values quoted strings.
fn parse_www_authenticate<'a>(header: &'a str) -> Option<(String, String, String)> {
    let rest = header.strip_prefix("Bearer")?.trim_start();
    let mut kv: HashMap<&'a str, &'a str> = HashMap::new();
    let mut push = |part: &'a str| -> Option<()> {
        let part = part.trim();
        if !part.is_empty() {
            let (key, value) = part.split_once('=')?;
            let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
            kv.insert(key.trim(), value);
        }
        Some(())
    };
    let mut in_quotes = false;
    let mut start = 0;
    for (i, c) in rest.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                push(&rest[start..i])?;
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&rest[start..])?;
    Some((
        kv.remove("realm")?.to_string(),
        kv.remove("service")?.to_string(),
        kv.remove("scope")?.to_string(),
    ))
}

/// Registry text in a reason (D78 spirit): at most 80 chars, every char that
/// is not ASCII-graphic (a space stays) becomes `?`, `…` when cut.
fn clip(s: &str) -> String {
    let t: String = s
        .chars()
        .take(80)
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect();
    if s.chars().nth(80).is_some() {
        t + "…"
    } else {
        t
    }
}

/// A chart manifest is a JSON object whose `config.mediaType` is
/// [`HELM_CONFIG_MEDIA_TYPE`]; anything else is no Helm chart (an image, an
/// index, an HTML page) and `Unresolved` with the clipped media type.
fn check_helm_manifest(body: &[u8]) -> Result<(), RegError> {
    let not_a_chart = |what: String| RegError::Unresolved(format!("not a helm chart: {what}"));
    let json: serde_json::Value = serde_json::from_slice(body)
        .map_err(|_| not_a_chart("manifest is not JSON".to_string()))?;
    let str_at = |ptr: &str| json.pointer(ptr).and_then(serde_json::Value::as_str);
    match str_at("/config/mediaType") {
        Some(HELM_CONFIG_MEDIA_TYPE) => Ok(()),
        Some(other) => Err(not_a_chart(format!("config media type {}", clip(other)))),
        None => Err(not_a_chart(clip(
            str_at("/mediaType").unwrap_or("manifest has no config"),
        ))),
    }
}

/// Reads a response body in chunks, failing as soon as it exceeds
/// `limits.response_mib` (`{what}: response larger than N MiB`).
async fn read_capped_body(
    mut resp: reqwest::Response,
    limits: Limits,
    what: &str,
) -> Result<Vec<u8>, RegError> {
    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| RegError::Network(crate::net::http::transport_error(&e)))?
    {
        if body.len() + chunk.len() > limits.response_bytes() {
            return Err(RegError::Unresolved(format!(
                "{what}: response larger than {} MiB ({})",
                limits.response_mib,
                crate::keys::name::LIMITS_RESPONSE_MIB
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Parse a `Link` header, returning the URL whose `rel` is `"next"`.
/// Entries are comma-separated, each of the form `<url>; params`.
/// Resolve a `Link` URL against the registry base. Registries differ: Docker
/// Hub sends PATH-RELATIVE links (`/v2/...` — required for tag-list
/// pagination once a repo passes the `n=1000` first page), others send
/// absolute URLs. An unresolved relative URL would make reqwest fail to
/// build the follow-up request ("builder error").
fn resolve_link_url(link: &str, base: &str) -> String {
    if link.starts_with("http://") || link.starts_with("https://") {
        link.to_string()
    } else if let Some(rest) = link.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        format!("{base}/{}", link.trim_start_matches('/'))
    }
}

/// RTFACT-18971 (Artifactory virtual repositories): a `Link` may drop the
/// repo-key prefix of the path we asked (`/v2/team/app/tags/list?last=x`).
/// When the link's path differs from `list_url`'s and it carries `last`,
/// the next page is `list_url` with the link's `n` (if any) and `last`,
/// percent-encoded. `None` (follow the link as written) otherwise. Called
/// after the same-origin check, so no credentials go to another origin.
fn rebase_link(next: &str, list_url: &str) -> Option<String> {
    let link = reqwest::Url::parse(next).ok()?;
    let mut url = reqwest::Url::parse(list_url).ok()?;
    if link.path() == url.path() {
        return None;
    }
    let value = |key: &str| {
        link.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    let last = value("last")?;
    {
        let mut query = url.query_pairs_mut();
        if let Some(n) = value("n") {
            query.append_pair("n", &n);
        }
        query.append_pair("last", &last);
    }
    Some(url.to_string())
}

fn parse_link_next(header: Option<&reqwest::header::HeaderValue>) -> Option<String> {
    let raw = header?.to_str().ok()?;
    for part in raw.split(',') {
        let part = part.trim();
        let Some((url_part, params)) = part.split_once(';') else {
            continue;
        };
        let url = url_part.trim();
        let Some(url) = url.strip_prefix('<').and_then(|u| u.strip_suffix('>')) else {
            continue;
        };
        if params.contains(r#"rel="next""#) {
            return Some(url.trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M1 (main's answer to the stop-2 question): the challenge must come
    /// from the request's origin; a same-host http -> https upgrade counts
    /// as the same origin, every other origin change is refused.
    /// Review M3 addendum: the realm is judged against the URL that
    /// answered, so an http realm after an http -> https upgrade is refused.
    #[test]
    fn challenge_check_realm_against_answering_url() {
        let bearer = |realm: &str| format!(r#"Bearer realm="{realm}",service="s",scope="x""#);
        let realm_err = "unresolved: r: token realm is not https";
        let origin_err = "unresolved: r: challenge from another origin";
        let rows = [
            (
                "http://r/v2/x",
                "https://r/v2/x",
                bearer("http://r/token"),
                Some(realm_err),
            ),
            (
                "https://r/v2/x",
                "https://r/v2/x",
                bearer("http://r/token"),
                Some(realm_err),
            ),
            (
                "http://r/v2/x",
                "http://r/v2/x",
                bearer("http://r/token"),
                None,
            ),
            (
                "http://r/v2/x",
                "https://r/v2/x",
                bearer("https://r/token"),
                None,
            ),
            (
                "http://r/v2/x",
                "https://r/v2/x",
                r#"Basic realm="x""#.to_string(),
                None,
            ),
            (
                "https://r/v2/x",
                "https://b/v2/x",
                bearer("https://b/token"),
                Some(origin_err),
            ),
        ];
        for (url, from, www, want) in rows {
            let got = challenge_check(url, &reqwest::Url::parse(from).unwrap(), &www, "r");
            assert_eq!(
                got.err().map(|e| e.to_string()).as_deref(),
                want,
                "{url} <- {from}: {www}"
            );
        }
    }

    #[test]
    fn challenge_origin_table() {
        let rows = [
            ("https://r/v2/x", "https://r/v2/y", true),
            ("https://r/v2/x", "https://r:443/v2/x", true),
            ("http://r/v2/x", "https://r/v2/x", true),
            ("http://r:5000/v2/x", "https://r:5000/v2/x", true),
            ("http://r/v2/x", "https://r:8443/v2/x", false),
            ("http://r:5000/v2/x", "https://r/v2/x", false),
            ("https://r/v2/x", "http://r/v2/x", false),
            ("https://r/v2/x", "https://b/v2/x", false),
            ("http://r/v2/x", "https://b/v2/x", false),
        ];
        for (url, from, ok) in rows {
            let got = challenge_origin(url, &reqwest::Url::parse(from).unwrap(), "r");
            match got {
                Ok(()) => assert!(ok, "{url} <- {from}: accepted"),
                Err(e) => {
                    assert!(!ok, "{url} <- {from}: {e}");
                    assert_eq!(
                        e.to_string(),
                        "unresolved: r: challenge from another origin"
                    );
                }
            }
        }
    }

    #[test]
    fn reg_error_is_clone_and_eq() {
        let e = RegError::Network("x".into());
        assert_eq!(e.clone(), e);
        assert_ne!(e, RegError::Unresolved("x".into()));
    }

    #[test]
    fn base_for_precedence() {
        // A base_urls override wins for any host.
        let c = RegistryClient::new(
            Creds::none(),
            HashMap::from([("ghcr.io".to_string(), "http://mock-ghcr".to_string())]),
        );
        let r = ImageRef::parse("ghcr.io/org/img:1.0").unwrap();
        assert_eq!(c.base_for(&r), "http://mock-ghcr");
        // No overrides: docker.io keeps its default; every other host is
        // https://{host} (M4a Task 2).
        let c = RegistryClient::new(Creds::none(), HashMap::new());
        assert_eq!(
            c.base_for(&ImageRef::parse("alpine:3.20").unwrap()),
            DEFAULT_DOCKER_HUB_BASE
        );
        assert_eq!(
            c.base_for(&ImageRef::parse("docker.io/alpine:3.20").unwrap()),
            DEFAULT_DOCKER_HUB_BASE
        );
        assert_eq!(
            c.base_for(&ImageRef::parse("ghcr.io/org/img:1.0").unwrap()),
            "https://ghcr.io"
        );
        assert_eq!(
            c.base_for(&ImageRef::parse("reg.example.com:5000/a/b:1").unwrap()),
            "https://reg.example.com:5000"
        );
    }

    #[test]
    fn www_authenticate_parses_all_keys() {
        let (realm, service, scope) = parse_www_authenticate(
            r#"Bearer realm="https://auth.example/token",service="registry.example",scope="repository:library/alpine:pull""#,
        )
        .unwrap();
        assert_eq!(realm, "https://auth.example/token");
        assert_eq!(service, "registry.example");
        assert_eq!(scope, "repository:library/alpine:pull");
    }

    #[test]
    fn www_authenticate_keeps_commas_inside_quotes() {
        let (_, _, scope) = parse_www_authenticate(
            r#"Bearer realm="https://auth.example/token",service="s",scope="a,b,c""#,
        )
        .unwrap();
        assert_eq!(scope, "a,b,c");
    }

    #[test]
    fn www_authenticate_rejects_bad_headers() {
        assert!(parse_www_authenticate(r#"Basic realm="x""#).is_none());
        assert!(parse_www_authenticate(r#"Bearer realm="x",service="s""#).is_none());
        assert!(parse_www_authenticate(r#"Bearer realm=x,service="s",scope="t""#).is_none());
    }

    /// P-redact (M5d review-1 L5): neither the credentials nor a cached
    /// bearer token reach `Debug` output.
    #[test]
    fn debug_hides_cached_tokens() {
        let c = RegistryClient::new(
            Creds::none().with_host(
                "ghcr.io",
                HostCreds::Bearer {
                    token: "pat-s3cr3t".into(),
                },
            ),
            HashMap::new(),
        );
        c.tokens.try_lock().unwrap().insert(
            ["h", "r", "s", "sc", "anonymous"].map(str::to_string),
            "tok-s3cr3t".into(),
        );
        let printed = format!("{c:?}");
        assert!(!printed.contains("s3cr3t"), "secret leaked: {printed}");
        assert!(printed.contains("<redacted>"), "{printed}");
    }

    #[test]
    fn creds_none_is_default() {
        assert!(Creds::none().for_host("docker.io").is_none());
        assert_eq!(Creds::none(), Creds::default());
    }

    fn write_docker_config(home: &std::path::Path, json: &str) {
        std::fs::create_dir_all(home.join(".docker")).unwrap();
        std::fs::write(home.join(".docker").join("config.json"), json).unwrap();
    }

    /// A fresh per-test home dir under `std::env::temp_dir()`.
    fn fresh_home(tag: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("pin-ci-cfg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    #[test]
    fn creds_env_dockerhub_basic() {
        let env = |var: &str| match var {
            "DOCKERHUB_USER" => Some("hubuser".to_string()),
            "DOCKERHUB_TOKEN" => Some("hubtoken".to_string()),
            _ => None,
        };
        let c = Creds::load_from_env(None, env);
        assert_eq!(
            c.for_host("docker.io"),
            Some(&HostCreds::Basic {
                user: "hubuser".to_string(),
                password: "hubtoken".to_string(),
            })
        );
        assert_eq!(c.for_host("ghcr.io"), None);
    }

    #[test]
    fn creds_env_ghcr_bearer() {
        let env = |var: &str| match var {
            "GITHUB_TOKEN" => Some("ghpat".to_string()),
            _ => None,
        };
        let c = Creds::load_from_env(None, env);
        assert_eq!(
            c.for_host("ghcr.io"),
            Some(&HostCreds::Bearer {
                token: "ghpat".to_string()
            })
        );
        assert_eq!(c.for_host("docker.io"), None);
    }

    #[test]
    fn creds_env_beats_config() {
        let home = fresh_home("env-beats-config");
        write_docker_config(
            &home,
            r#"{"auths":{"docker.io":{"username":"cu","password":"cp"},"ghcr.io":{"identitytoken":"ctok"}}}"#,
        );
        let env = |var: &str| match var {
            "DOCKERHUB_USER" => Some("eu".to_string()),
            "DOCKERHUB_TOKEN" => Some("ep".to_string()),
            "GITHUB_TOKEN" => Some("etok".to_string()),
            _ => None,
        };
        let c = Creds::load_from_env(Some(&home), env);
        assert_eq!(
            c.for_host("docker.io"),
            Some(&HostCreds::Basic {
                user: "eu".to_string(),
                password: "ep".to_string(),
            })
        );
        assert_eq!(
            c.for_host("ghcr.io"),
            Some(&HostCreds::Bearer {
                token: "etok".to_string()
            })
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn creds_config_dockerhub_keys() {
        // Each of the four M1 key forms resolves to docker.io Basic.
        for key in [
            "https://index.docker.io/v1/",
            "https://docker.io",
            "index.docker.io/v1/",
            "docker.io",
        ] {
            let home = fresh_home("dockerhub-keys");
            write_docker_config(
                &home,
                &format!(r#"{{"auths":{{"{key}":{{"username":"u","password":"p"}}}}}}"#),
            );
            let c = Creds::load_from_env(Some(&home), |_| None);
            assert_eq!(
                c.for_host("docker.io"),
                Some(&HostCreds::Basic {
                    user: "u".to_string(),
                    password: "p".to_string(),
                }),
                "config key {key}"
            );
            std::fs::remove_dir_all(&home).ok();
        }
        // Multiple keys present: the earliest key in the M1 list wins.
        let home = fresh_home("dockerhub-key-order");
        write_docker_config(
            &home,
            r#"{"auths":{"docker.io":{"username":"last","password":"p"},"https://index.docker.io/v1/":{"username":"first","password":"p"}}}"#,
        );
        let c = Creds::load_from_env(Some(&home), |_| None);
        assert_eq!(
            c.for_host("docker.io"),
            Some(&HostCreds::Basic {
                user: "first".to_string(),
                password: "p".to_string(),
            })
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn creds_config_identitytoken() {
        let home = fresh_home("identitytoken");
        write_docker_config(
            &home,
            r#"{"auths":{"us-docker.pkg.dev":{"identitytoken":"ya29.xyz"}}}"#,
        );
        let c = Creds::load_from_env(Some(&home), |_| None);
        // D70: an identitytoken is an OAuth2 refresh token (this test
        // asserted Bearer before, the wrong semantics).
        assert_eq!(
            c.for_host("us-docker.pkg.dev"),
            Some(&HostCreds::Refresh {
                token: "ya29.xyz".to_string()
            })
        );
        std::fs::remove_dir_all(&home).ok();
    }

    /// Design §6.4 (H1): the exact `az acr login` entry, a placeholder
    /// `auth` (user 00000000-0000-0000-0000-000000000000, empty password)
    /// next to the identitytoken: the identitytoken wins.
    #[test]
    fn acr_style_entry_uses_identitytoken() {
        let entry = serde_json::json!({
            "auth": "MDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAwOg==",
            "identitytoken": "SECRET-VALUE-ACR"
        });
        assert_eq!(
            entry_to_creds(&entry),
            Some(HostCreds::Refresh {
                token: "SECRET-VALUE-ACR".to_string()
            })
        );
        let with_user = serde_json::json!({
            "username": "u", "password": "p", "identitytoken": "SECRET-VALUE-ACR"
        });
        assert_eq!(
            entry_to_creds(&with_user),
            Some(HostCreds::Refresh {
                token: "SECRET-VALUE-ACR".to_string()
            })
        );
    }

    /// Design §6.4: an empty identitytoken is ignored.
    #[test]
    fn empty_identitytoken_ignored() {
        let entry = serde_json::json!({"auth": "dTpw", "identitytoken": ""});
        assert_eq!(
            entry_to_creds(&entry),
            Some(HostCreds::Basic {
                user: "u".to_string(),
                password: "p".to_string()
            })
        );
        assert_eq!(
            entry_to_creds(&serde_json::json!({"identitytoken": ""})),
            None
        );
    }

    #[test]
    fn refresh_debug_redacted() {
        let printed = format!(
            "{:?}",
            HostCreds::Refresh {
                token: "SECRET-VALUE-ACR".to_string()
            }
        );
        assert!(!printed.contains("SECRET"), "{printed}");
        assert!(printed.contains("Refresh"), "{printed}");
    }

    #[test]
    fn creds_config_auth_field() {
        // What `docker login` writes: `auth` = base64("user:pass"); the
        // password may itself contain ':' (split at the first one only).
        let home = fresh_home("auth-field");
        write_docker_config(
            &home,
            r#"{"auths":{"repo.example.com":{"auth":"dTpwOmFzcw=="},"bad.example.com":{"auth":"%%%"},"nocolon.example.com":{"auth":"dXNlcg=="}}}"#,
        );
        let c = Creds::load_from_env(Some(&home), |_| None);
        assert_eq!(
            c.for_host("repo.example.com"),
            Some(&HostCreds::Basic {
                user: "u".to_string(),
                password: "p:ass".to_string()
            })
        );
        assert_eq!(c.for_host("bad.example.com"), None);
        assert_eq!(c.for_host("nocolon.example.com"), None);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn creds_config_arbitrary_host() {
        for key in ["artifactory.example.com", "https://artifactory.example.com"] {
            let home = fresh_home("arbitrary-host");
            write_docker_config(
                &home,
                &format!(r#"{{"auths":{{"{key}":{{"username":"au","password":"ap"}}}}}}"#),
            );
            let c = Creds::load_from_env(Some(&home), |_| None);
            assert_eq!(
                c.for_host("artifactory.example.com"),
                Some(&HostCreds::Basic {
                    user: "au".to_string(),
                    password: "ap".to_string(),
                }),
                "config key {key}"
            );
            std::fs::remove_dir_all(&home).ok();
        }
    }

    #[test]
    fn creds_missing_home_malformed() {
        // home=None, no env vars -> none.
        let c = Creds::load_from_env(None, |_| None);
        assert_eq!(c, Creds::none());
        // Malformed config.json -> none, never fatal.
        let home = fresh_home("malformed");
        write_docker_config(&home, "{not json");
        let c = Creds::load_from_env(Some(&home), |_| None);
        assert_eq!(c, Creds::none());
        // Valid JSON but no auths -> none.
        write_docker_config(&home, r#"{"other":true}"#);
        let c = Creds::load_from_env(Some(&home), |_| None);
        assert_eq!(c, Creds::none());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn resolve_link_url_forms() {
        let base = "https://registry-1.docker.io";
        // Absolute links pass through untouched.
        assert_eq!(
            resolve_link_url("https://r/v2/x/tags/list?last=b", base),
            "https://r/v2/x/tags/list?last=b"
        );
        // Docker Hub form: path-relative.
        assert_eq!(
            resolve_link_url("/v2/x/tags/list?last=b", base),
            "https://registry-1.docker.io/v2/x/tags/list?last=b"
        );
        // Protocol-relative.
        assert_eq!(resolve_link_url("//r/v2/x", base), "https://r/v2/x");
        // Bare relative (defensive).
        assert_eq!(
            resolve_link_url("v2/x/tags/list", base),
            "https://registry-1.docker.io/v2/x/tags/list"
        );
    }

    #[test]
    fn parse_link_next_unit() {
        use reqwest::header::HeaderValue;
        assert_eq!(parse_link_next(None), None);
        let h = HeaderValue::from_str(
            r#"<https://r/v2/x/tags/list?last=a>; rel="prev", <https://r/v2/x/tags/list?last=b>; rel="next""#,
        )
        .unwrap();
        assert_eq!(
            parse_link_next(Some(&h)),
            Some("https://r/v2/x/tags/list?last=b".to_string())
        );
        let junk = HeaderValue::from_str("not <quoted>; rel=next").unwrap();
        assert_eq!(parse_link_next(Some(&junk)), None);
    }

    #[test]
    fn default_hub_api_url_is_single_v2() {
        // The default base must not carry /v2 itself: hub_tags_url appends
        // /v2/repositories/... — a doubled /v2 is a 404, which
        // tag_timestamps maps to Ok(empty) and silently inert-izes the
        // release-age guard (M4b-1 T3 oracle finding).
        assert_eq!(
            hub_tags_url(DEFAULT_HUB_API_BASE, "library/ubuntu"),
            "https://hub.docker.com/v2/repositories/library/ubuntu/tags?page_size=100"
        );
    }

    /// Total cap over all pages of one tag list, in MiB (`tag_list_mib`):
    /// two pages of 600 KiB each fit 2 MiB and not 1 MiB.
    #[tokio::test]
    async fn list_tags_total_cap_is_loud() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let page_len = 600 * 1024;
        // A tag list body of exactly `len` bytes (padded with JSON spaces).
        let body = |tag: &str, len: usize| {
            let head = format!(r#"{{"tags":["{tag}"],"pad":""#);
            format!("{head}{}\"}}", "x".repeat(len - head.len() - 2))
        };
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .and(query_param("n", "1000"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(body("a", page_len))
                    .insert_header(
                        "link",
                        format!(
                            r#"<{}/v2/library/alpine/tags/list?last=a>; rel="next""#,
                            server.uri()
                        ),
                    ),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .and(query_param("last", "a"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body("b", page_len)))
            .mount(&server)
            .await;
        let client = |tag_list_mib| {
            RegistryClient::new(
                Creds::none(),
                HashMap::from([("docker.io".to_string(), server.uri())]),
            )
            .with_limits(Limits {
                tag_list_mib,
                ..Limits::default()
            })
        };
        let r = ImageRef::parse("alpine:3.20").unwrap();
        let ok = client(2).list_tags(&r).await.unwrap();
        assert_eq!(ok, vec!["a", "b"]);
        match client(1).list_tags(&r).await.unwrap_err() {
            RegError::Unresolved(msg) => {
                assert_eq!(
                    msg,
                    "tag list: larger than 1 MiB in total (limits.tag-list-mib)"
                );
            }
            other => panic!("expected Unresolved, got {other:?}"),
        }
    }

    /// `tag_list_pages`: page 3 of a list is an error at 2 pages.
    #[tokio::test]
    async fn list_tags_page_cap_is_configurable() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        // Pages: `n=1000` (tag "0") → `last=a` → `last=b`, the last one.
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .and(query_param("last", "a"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"tags":["a"]}"#)
                    .insert_header(
                        "link",
                        format!(
                            r#"<{}/v2/library/alpine/tags/list?last=b>; rel="next""#,
                            server.uri()
                        ),
                    ),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .and(query_param("last", "b"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"tags":["b"]}"#))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .and(query_param("n", "1000"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"tags":["0"]}"#)
                    .insert_header(
                        "link",
                        format!(
                            r#"<{}/v2/library/alpine/tags/list?last=a>; rel="next""#,
                            server.uri()
                        ),
                    ),
            )
            .mount(&server)
            .await;
        let r = ImageRef::parse("alpine:3.20").unwrap();
        let client = |tag_list_pages| {
            RegistryClient::new(
                Creds::none(),
                HashMap::from([("docker.io".to_string(), server.uri())]),
            )
            .with_limits(Limits {
                tag_list_pages,
                ..Limits::default()
            })
        };
        match client(2).list_tags(&r).await.unwrap_err() {
            RegError::Unresolved(msg) => {
                assert_eq!(msg, "tag list: more than 2 pages (limits.tag-list-pages)")
            }
            other => panic!("expected Unresolved, got {other:?}"),
        }
        assert_eq!(client(3).list_tags(&r).await.unwrap(), ["0", "a", "b"]);
    }

    /// `response_mib`: a page body of 1 MiB + 1 byte fails at 1 MiB and is
    /// read at 2 MiB.
    #[tokio::test]
    async fn list_tags_response_cap_is_configurable() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let len = 1024 * 1024 + 1;
        let head = r#"{"tags":["a"],"pad":""#;
        let body = format!("{head}{}\"}}", "x".repeat(len - head.len() - 2));
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/library/alpine/tags/list"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let r = ImageRef::parse("alpine:3.20").unwrap();
        let client = |response_mib| {
            RegistryClient::new(
                Creds::none(),
                HashMap::from([("docker.io".to_string(), server.uri())]),
            )
            .with_limits(Limits {
                response_mib,
                ..Limits::default()
            })
        };
        match client(1).list_tags(&r).await.unwrap_err() {
            RegError::Unresolved(msg) => assert_eq!(
                msg,
                "tag list: response larger than 1 MiB (limits.response-mib)"
            ),
            other => panic!("expected Unresolved, got {other:?}"),
        }
        assert_eq!(client(2).list_tags(&r).await.unwrap(), vec!["a"]);
    }

    /// The defaults: 1000 pages, 64 MiB in total, 32 MiB per response.
    #[test]
    fn tag_list_limits() {
        assert_eq!(
            Limits::default(),
            Limits {
                tag_list_pages: 1000,
                tag_list_mib: 64,
                response_mib: 32,
            }
        );
    }
}

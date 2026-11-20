//! GitLab REST v4 client: resolve a project ref (tag, branch, or bare name)
//! to a full 40-hex commit SHA (M3 pinning, plan constraint 7).
//!
//! Resolution flow:
//! - 40-hex lowercase SHA → returned as-is, no API call.
//! - A project or ref name `.`/`..` → not found, no API call (review N5).
//! - `refs/tags/<t>` → `GET /projects/{id}/repository/tags/{t}`.
//! - `refs/heads/<b>` → the branch path.
//! - Bare name → tag first (GitLab tag-precedence semantics), 404 → branch,
//!   404 → `Unresolved("{project}:{ref} not found (no tag or branch)")`.
//!
//! Auth (plan constraint 6): `GITLAB_TOKEN` is sent as `PRIVATE-TOKEN`;
//! `CI_JOB_TOKEN` is sent as `JOB-TOKEN`. Job-token branch resolution uses
//! the list endpoint `GET /projects/{id}/repository/branches?search={name}`
//! with an EXACT name match — the single-branch endpoint is not in the
//! job-token allowlist (recon §4). PAT/anonymous use the single-branch
//! endpoint.
//!
//! Only successful resolutions are cached, per `(project, ref)`, so
//! repeated refs across files cost one API call.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

use reqwest::StatusCode;
use tokio::sync::Mutex;

use crate::git::REF_NOT_FOUND;
use crate::run::Limits;

/// Errors from GitLab lookups.
#[derive(Debug)]
pub enum GitLabError {
    /// The ref could not be resolved to a commit SHA: no tag and no branch,
    /// 401/403, 429, another HTTP failure, a malformed 200 body, or a
    /// network error. `Display` is the human-readable reason.
    Unresolved(String),
}

impl fmt::Display for GitLabError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitLabError::Unresolved(msg) => write!(f, "{msg}"),
        }
    }
}

/// Outcome of one GitLab API GET (private). The `NotFound` sentinel is
/// distinct from real failures so the bare-name tag→branch fallback can
/// proceed; only the final fallback surfaces `GitLabError`.
#[derive(Debug)]
enum Lookup {
    /// 200 with a valid `commit.id` (40-hex lowercase, [`commit_sha`]).
    Commit(String),
    /// 404, or a job-token branch list without an exact-name match.
    NotFound,
    /// 401/403, kept as the status so a list can name its own fix
    /// (final review N2); otherwise [`unauthorized`].
    Denied(u16),
    /// Rate-limit, other non-2xx, network, or malformed 2xx body.
    Error(GitLabError),
}

/// The answer of a remote-read projects API request (P §9.11, D196).
#[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))] // Ctx asks from M-C.T31a
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectLookup {
    /// A non-empty `container_registry_image_prefix`, as sent.
    Prefix(String),
    /// The field is empty, null or missing: the registry is off.
    NoRegistry,
    /// A 3xx: never followed (VD76).
    Moved,
    /// Any other non-2xx status.
    Status(u16),
    /// A transport or body error, terminal-escaped.
    Failed(String),
}

/// A 200 body without a usable `commit.id` (plan GREEN detail).
fn malformed() -> Lookup {
    Lookup::Error(GitLabError::Unresolved(
        "gitlab api: malformed response".to_string(),
    ))
}

/// A 401/403 answer ([`Lookup::Denied`]; every endpoint but the release
/// list's 403, [`RELEASES_FORBIDDEN`]).
fn unauthorized(status: u16) -> String {
    format!("gitlab api: {status} unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN)")
}

/// A 403 on the release list (T13 review L1): GitLab's `read_release`
/// permission is missing (members-only releases, or a job token without
/// `read_releases`); both fixes are named.
const RELEASES_FORBIDDEN: &str = "not readable (403) — the token needs read access to releases, \
                                  or set pin.release-age-releases = false";

fn malformed_err() -> GitLabError {
    GitLabError::Unresolved("gitlab api: malformed response".to_string())
}

/// The `commit.id` of a JSON object, only when it is a 40-hex lowercase
/// SHA (review H1): the value becomes the pinned token verbatim, so a
/// server's newline, YAML or branch name never reaches the file. Every
/// commit id from a GitLab response passes here.
fn commit_sha(v: &serde_json::Value) -> Option<&str> {
    v.get("commit")
        .and_then(|c| c.get("id"))
        .and_then(|i| i.as_str())
        .filter(|id| crate::git::is_commit_sha(id))
}

/// One tag-list page: a JSON array of `{name, commit: {id, committed_date},
/// created_at}` (M4b-2, M4b-3); an item without `name` or a valid
/// `commit.id` ([`commit_sha`]) fails the page. `created_at` or
/// `commit.committed_date` null, missing or unparseable → `None`.
fn parse_tags(body: &str) -> Result<Vec<crate::git::Tag>, GitLabError> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| malformed_err())?;
    let items = value.as_array().ok_or_else(malformed_err)?;
    items
        .iter()
        .map(|t| {
            let name = t.get("name").and_then(|n| n.as_str());
            let (Some(name), Some(commit)) = (name, commit_sha(t)) else {
                return Err(malformed_err());
            };
            Ok(crate::git::Tag {
                name: name.to_string(),
                commit: commit.to_string(),
                created_unix: t
                    .get("created_at")
                    .and_then(|c| c.as_str())
                    .and_then(crate::ver::age::parse_rfc3339_unix),
                committed_unix: t
                    .get("commit")
                    .and_then(|c| c.get("committed_date"))
                    .and_then(|c| c.as_str())
                    .and_then(crate::ver::age::parse_rfc3339_unix),
            })
        })
        .collect()
}

/// One release-list page: a JSON array of objects with a string
/// `tag_name` (else the page is malformed) → (tag, the later of the
/// parseable `created_at` and `released_at`); neither parseable → no entry.
/// Only these three fields are read (D83).
fn parse_releases(body: &str) -> Result<Vec<(String, i64)>, GitLabError> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| malformed_err())?;
    let items = value.as_array().ok_or_else(malformed_err)?;
    let mut out = Vec::new();
    for r in items {
        let tag = r
            .get("tag_name")
            .and_then(|n| n.as_str())
            .ok_or_else(malformed_err)?;
        let date = |key: &str| {
            r.get(key)
                .and_then(|d| d.as_str())
                .and_then(crate::ver::age::parse_rfc3339_unix)
        };
        if let Some(d) = date("created_at").max(date("released_at")) {
            out.push((tag.to_string(), d));
        }
    }
    Ok(out)
}

/// Parse a 200 JSON body with a valid `commit.id` ([`commit_sha`]).
fn parse_commit_id(body: &str) -> Lookup {
    let value = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(v) => v,
        Err(_) => return malformed(),
    };
    match commit_sha(&value) {
        Some(id) => Lookup::Commit(id.to_string()),
        None => malformed(),
    }
}

/// Which endpoint resolves this ref (plan constraint 7).
enum RefKind<'a> {
    Tag(&'a str),
    Branch(&'a str),
    Bare(&'a str),
}

fn classify_ref(ref_name: &str) -> RefKind<'_> {
    if let Some(t) = ref_name.strip_prefix("refs/tags/") {
        RefKind::Tag(t)
    } else if let Some(b) = ref_name.strip_prefix("refs/heads/") {
        RefKind::Branch(b)
    } else {
        RefKind::Bare(ref_name)
    }
}

/// GitLab REST v4 client: ref → commit SHA (M3 pinning). The cache sits
/// behind `Arc`, so clones share it (M5c, P11). `Debug` redacts the token
/// (T-D29).
#[derive(Clone)]
pub struct GitLabClient {
    base_url: String,
    token: Option<String>,
    /// True when the token is a `CI_JOB_TOKEN` (sent as `JOB-TOKEN`, and
    /// resolved via the job-token-safe branch-list endpoint).
    job_token: bool,
    http: reqwest::Client,
    /// Retry policy, per-host cooldown and debug lines (D64, D65).
    net: crate::net::http::Net,
    /// Tag-list and response caps (`[limits]`).
    limits: Limits,
    /// Resolved commit SHAs keyed by `(project, ref)`; successful
    /// resolutions only.
    cache: Arc<Mutex<HashMap<(String, String), String>>>,
}

impl fmt::Debug for GitLabClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitLabClient")
            .field("base_url", &self.base_url)
            .field("token", &crate::secret::redact(&self.token))
            .field("job_token", &self.job_token)
            .field("http", &self.http)
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl GitLabClient {
    /// Client for `base_url` (e.g. `https://gitlab.com/api/v4`). `token` is
    /// sent as `JOB-TOKEN` when `job_token` is set, else as
    /// `PRIVATE-TOKEN`; 30s request timeout. Panics if the HTTP client
    /// cannot be built (test convenience; see [`GitLabClient::try_new`]).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn new(base_url: String, token: Option<String>, job_token: bool) -> Self {
        Self::try_new(base_url, token, job_token).expect("reqwest client builds")
    }

    /// Like [`GitLabClient::new`], but an HTTP client construction error is
    /// returned as `"http client: {e}"` (review L5). Trusts the bundled
    /// roots only; a run's clients get their TLS from `Ctx` (F3).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn try_new(
        base_url: String,
        token: Option<String>,
        job_token: bool,
    ) -> Result<Self, String> {
        Self::try_with_tls(
            base_url,
            token,
            job_token,
            &crate::net::tls::Tls::bundled()?,
        )
    }

    /// [`GitLabClient::try_new`] with the TLS trust `tls`.
    pub(crate) fn try_with_tls(
        base_url: String,
        token: Option<String>,
        job_token: bool,
        tls: &crate::net::tls::Tls,
    ) -> Result<Self, String> {
        let http = crate::net::http::client(crate::net::http::Redirects::SameOrigin, tls)?;
        Ok(Self::with_http(base_url, token, job_token, http))
    }

    fn with_http(
        base_url: String,
        token: Option<String>,
        job_token: bool,
        http: reqwest::Client,
    ) -> Self {
        Self {
            base_url,
            token,
            job_token,
            http,
            net: crate::net::http::Net::default(),
            limits: Limits::default(),
            cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// A one-off remote-read client (D196): the shared builder with
    /// [`Redirects::Never`](crate::net::http::Redirects::Never); its
    /// [`GitLabClient::project_registry_prefix`] caches nothing.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))] // Ctx asks from M-C.T31a
    pub(crate) fn remote_read(
        base_url: String,
        token: Option<String>,
        job_token: bool,
        tls: &crate::net::tls::Tls,
    ) -> Result<Self, String> {
        let http = crate::net::http::client(crate::net::http::Redirects::Never, tls)?;
        Ok(Self::with_http(base_url, token, job_token, http))
    }

    /// [`GitLabClient::remote_read`] trusting the bundled roots only.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn try_remote_read(
        base_url: String,
        token: Option<String>,
        job_token: bool,
    ) -> Result<Self, String> {
        Self::remote_read(
            base_url,
            token,
            job_token,
            &crate::net::tls::Tls::bundled()?,
        )
    }

    /// `GET {base}/projects/{p.encoded()}` (base ends in `/api/v4`) with
    /// this client's token: the project's `container_registry_image_prefix`.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))] // Ctx asks from M-C.T31a
    pub async fn project_registry_prefix(&self, p: &crate::policy::ProjectPath) -> ProjectLookup {
        let failed = |e: String| ProjectLookup::Failed(crate::term::escape(&e).into_owned());
        let url = format!("{}/projects/{}", self.base(), p.encoded());
        let resp = match self.net.send(self.with_token(self.http.get(url))).await {
            Ok(r) => r,
            Err(e) => return failed(crate::net::http::transport_error(&e)),
        };
        let status = resp.status();
        if status.is_redirection() {
            return ProjectLookup::Moved;
        }
        if !status.is_success() {
            return ProjectLookup::Status(status.as_u16());
        }
        let body = match self.body_capped(resp).await {
            Ok(b) => b,
            Err(e) => return failed(e),
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) else {
            return failed("gitlab api: malformed response".to_string());
        };
        match value["container_registry_image_prefix"].as_str() {
            Some(prefix) if !prefix.is_empty() => ProjectLookup::Prefix(prefix.to_string()),
            _ => ProjectLookup::NoRegistry,
        }
    }

    /// The tag-list and response caps of this client.
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The retry policy, clock and debug-line sink for this client's
    /// requests (D64, D65).
    pub fn with_net(mut self, cfg: crate::net::NetConfig) -> Self {
        self.net = crate::net::http::Net::new(cfg);
        self
    }

    /// Resolve `ref_name` in `project` to a full 40-hex commit SHA.
    ///
    /// Flow (M3 constraint 7): 40-hex lowercase SHA → as-is, no API call.
    /// `refs/tags/<t>` → tag endpoint; `refs/heads/<b>` → branch; bare name →
    /// tag first, 404 → branch, 404 → `Unresolved("{project}:{ref} not found
    /// (no tag or branch)")`. Successful resolutions are cached per
    /// `(project, ref)`.
    pub async fn resolve(&self, project: &str, ref_name: &str) -> Result<String, GitLabError> {
        if crate::git::is_commit_sha(ref_name) {
            return Ok(ref_name.to_string());
        }
        let key = (project.to_string(), ref_name.to_string());
        {
            let cache = self.cache.lock().await;
            if let Some(sha) = cache.get(&key) {
                return Ok(sha.clone());
            }
        }
        let sha = self.resolve_uncached(project, ref_name).await?;
        self.cache.lock().await.insert(key, sha.clone());
        Ok(sha)
    }

    /// All tags of `project` (M4b-2): `GET {base}/projects/{id}/repository/tags?order_by=version&sort=desc&per_page=100&page={n}`,
    /// n = 1, then each `x-next-page` until it is absent or empty
    /// ([`GitLabClient::get_all_pages`]; the pages are parsed after the last
    /// one is read). Page URLs come from `base_url` only (D71). A next page
    /// beyond `tag_list_pages` (default 1000) →
    /// `Unresolved("more than 1000 pages (limits.tag-list-pages)")`, all
    /// pages' bodies over `tag_list_mib` (default 64) →
    /// `Unresolved("tag list: larger than 64 MiB in total (limits.tag-list-mib)")` (review L1). 404 →
    /// `Unresolved("{project} not found")` (page 1) or `gitlab api: tag list
    /// page {n} not found` (review N3); a body that is not an array, an
    /// item without `name` or a 40-hex `commit.id`, or an `x-next-page` that is not an
    /// integer > n → `gitlab api: malformed response`; other failures as
    /// [`GitLabClient::resolve`]. `created_at` null/unparseable → `None`.
    pub async fn tags(&self, project: &str) -> Result<Vec<crate::git::Tag>, GitLabError> {
        let not_found = || GitLabError::Unresolved(format!("{project} not found"));
        if dot_segment(project) {
            return Err(not_found());
        }
        let url = |page: u32| {
            format!(
                "{}/projects/{}/repository/tags?order_by=version&sort=desc&per_page=100&page={page}",
                self.base(),
                url_encode(project)
            )
        };
        let pages = self
            .get_all_pages(url, "tag list", unauthorized)
            .await?
            .ok_or_else(not_found)?;
        let mut out = Vec::new();
        for body in &pages {
            out.extend(parse_tags(body)?);
        }
        Ok(out)
    }

    /// Release dates of `project` (M4b-3, D83):
    /// `GET {base}/projects/{id}/releases?order_by=created_at&sort=desc&per_page=100&page={n}`
    /// over [`GitLabClient::get_all_pages`] (`release list`; the client's
    /// [`Limits`], as the tag list);
    /// 404 on page 1 (no release list visible) → empty, so a server can
    /// only make dates unknown, which `pin.release-age-unknown` governs; a 403
    /// → `not readable (403) — …` naming both fixes (T13 review L1). Per
    /// item ([`parse_releases`]): `tag_name` → the later of `created_at` and
    /// `released_at` (a backdated historical release keeps its creation
    /// date). Every other field is ignored and nothing in a body or a
    /// header is ever requested (D71). `.`/`..` → empty, no request.
    pub async fn releases(&self, project: &str) -> Result<BTreeMap<String, i64>, GitLabError> {
        let mut out = BTreeMap::new();
        if dot_segment(project) {
            return Ok(out);
        }
        let url = |page: u32| {
            format!(
                "{}/projects/{}/releases?order_by=created_at&sort=desc&per_page=100&page={page}",
                self.base(),
                url_encode(project)
            )
        };
        let denied = |status| match status {
            403 => RELEASES_FORBIDDEN.to_string(),
            s => unauthorized(s),
        };
        let pages = self
            .get_all_pages(url, "release list", denied)
            .await?
            .unwrap_or_default();
        for body in &pages {
            for (tag, date) in parse_releases(body)? {
                // One release per tag on GitLab; were a tag listed twice,
                // the later date (the younger, the stricter) wins.
                let d = out.entry(tag).or_insert(date);
                *d = (*d).max(date);
            }
        }
        Ok(out)
    }

    /// Every page of a paged list (M4b-2 loop, shared by M4b-3) under the
    /// client's [`Limits`]: page 1, then each `x-next-page` until it is
    /// absent or empty; `url(n)` builds page n from the base only (D71). An
    /// `x-next-page` that is not an integer > n → `gitlab api: malformed
    /// response`; > `tag_list_pages` → `more than {N} pages
    /// (limits.tag-list-pages)`; all bodies together over `tag_list_mib` →
    /// `{list}: larger than {N} MiB in total (limits.tag-list-mib)` (each
    /// body is capped by `response_mib` in [`GitLabClient::get_page`]).
    /// `Ok(None)` = 404 on page 1; a 404 later → `gitlab api: {list} page
    /// {n} not found` (review N3); other failures as
    /// [`GitLabClient::resolve`]. The bodies are returned unparsed, in page
    /// order. A 401/403 on any page → `denied(status)` (final review N2).
    async fn get_all_pages(
        &self,
        url: impl Fn(u32) -> String,
        list: &str,
        denied: impl Fn(u16) -> String,
    ) -> Result<Option<Vec<String>>, GitLabError> {
        let (max_pages, max_total) = (self.limits.tag_list_pages, self.limits.tag_list_bytes());
        let mut out = Vec::new();
        let mut page: u32 = 1;
        let mut total: usize = 0;
        loop {
            let (body, next) = match self.get_page(&url(page)).await {
                Ok(Some(p)) => p,
                Ok(None) if page == 1 => return Ok(None),
                Ok(None) => {
                    return Err(GitLabError::Unresolved(format!(
                        "gitlab api: {list} page {page} not found"
                    )));
                }
                Err(Lookup::Error(e)) => return Err(e),
                Err(Lookup::Denied(s)) => return Err(GitLabError::Unresolved(denied(s))),
                Err(_) => return Err(malformed_err()),
            };
            total += body.len();
            if total > max_total {
                return Err(GitLabError::Unresolved(format!(
                    "{list}: larger than {} MiB in total (limits.tag-list-mib)",
                    self.limits.tag_list_mib
                )));
            }
            out.push(body);
            match next.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => return Ok(Some(out)),
                Some(n) => match n.parse::<u32>() {
                    Ok(n) if n > max_pages => {
                        return Err(GitLabError::Unresolved(format!(
                            "more than {max_pages} pages (limits.tag-list-pages)"
                        )));
                    }
                    Ok(n) if n > page => page = n,
                    _ => return Err(malformed_err()),
                },
            }
        }
    }

    /// The resolution flow without the cache (plan constraint 7).
    async fn resolve_uncached(&self, project: &str, ref_name: &str) -> Result<String, GitLabError> {
        let not_found = || GitLabError::Unresolved(format!("{project}:{ref_name} {REF_NOT_FOUND}"));
        let kind = classify_ref(ref_name);
        let (RefKind::Tag(name) | RefKind::Branch(name) | RefKind::Bare(name)) = kind;
        if dot_segment(project) || dot_segment(name) {
            return Err(not_found());
        }
        let lookup = match kind {
            RefKind::Tag(name) => self.fetch_tag(project, name).await,
            RefKind::Branch(name) => self.fetch_branch(project, name).await,
            RefKind::Bare(name) => {
                let tag = self.fetch_tag(project, name).await;
                match tag {
                    Lookup::Commit(sha) => Lookup::Commit(sha),
                    // GitLab tag-precedence semantics: a tag and branch may
                    // share a name — the tag wins; only a 404 falls back.
                    Lookup::NotFound => self.fetch_branch(project, name).await,
                    failed => failed,
                }
            }
        };
        match lookup {
            Lookup::Commit(sha) => Ok(sha),
            Lookup::NotFound => Err(not_found()),
            Lookup::Denied(s) => Err(GitLabError::Unresolved(unauthorized(s))),
            Lookup::Error(e) => Err(e),
        }
    }

    /// `GET /projects/{id}/repository/tags/{tag}` → `commit.id`.
    async fn fetch_tag(&self, project: &str, tag: &str) -> Lookup {
        let url = format!(
            "{}/projects/{}/repository/tags/{}",
            self.base(),
            url_encode(project),
            url_encode(tag)
        );
        self.get_commit_id(&url).await
    }

    /// Branch → `commit.id`: the single-branch endpoint for PAT/anonymous;
    /// the job-token-safe list endpoint when `job_token` is set.
    async fn fetch_branch(&self, project: &str, branch: &str) -> Lookup {
        if self.job_token {
            return self.fetch_branch_via_list(project, branch).await;
        }
        let url = format!(
            "{}/projects/{}/repository/branches/{}",
            self.base(),
            url_encode(project),
            url_encode(branch)
        );
        self.get_commit_id(&url).await
    }

    /// Job-token branch path (plan constraint 6):
    /// `GET /projects/{id}/repository/branches?search={name}` with an EXACT
    /// name match — the single-branch endpoint is not in the job-token
    /// allowlist (recon §4), and `search=` is a substring filter, so the
    /// near-miss `main-x` must not win over `main`.
    async fn fetch_branch_via_list(&self, project: &str, branch: &str) -> Lookup {
        let url = format!(
            "{}/projects/{}/repository/branches?search={}",
            self.base(),
            url_encode(project),
            url_encode(branch)
        );
        let body = match self.get_text(&url).await {
            Ok(Some(text)) => text,
            Ok(None) => return Lookup::NotFound,
            Err(e) => return e,
        };
        let value = match serde_json::from_str::<serde_json::Value>(&body) {
            Ok(v) => v,
            Err(_) => return malformed(),
        };
        let Some(entries) = value.as_array() else {
            return malformed();
        };
        for entry in entries {
            if entry.get("name").and_then(|n| n.as_str()) != Some(branch) {
                continue; // exact name match only
            }
            return match commit_sha(entry) {
                Some(id) => Lookup::Commit(id.to_string()),
                None => malformed(),
            };
        }
        Lookup::NotFound
    }

    /// `GET url` → the `commit.id` of the 200 JSON body.
    async fn get_commit_id(&self, url: &str) -> Lookup {
        match self.get_text(url).await {
            Ok(Some(text)) => parse_commit_id(&text),
            Ok(None) => Lookup::NotFound,
            Err(e) => e,
        }
    }

    /// Authenticated `GET url`. 404 → `Ok(None)` (the internal not-found
    /// sentinel); other non-2xx → `Err` with the plan's error mapping;
    /// 2xx → the body text, at most 32 MiB by default (review L1).
    async fn get_text(&self, url: &str) -> Result<Option<String>, Lookup> {
        self.get_page(url).await.map(|o| o.map(|(b, _)| b))
    }

    /// [`GitLabClient::get_text`] plus the raw `x-next-page` header of a 2xx
    /// response (read before the body consumes it; M4b-2 tag-list paging).
    async fn get_page(&self, url: &str) -> Result<Option<(String, Option<String>)>, Lookup> {
        let resp = match self.net.send(self.with_token(self.http.get(url))).await {
            Ok(r) => r,
            Err(e) => {
                return Err(Lookup::Error(GitLabError::Unresolved(format!(
                    "gitlab api: network error: {}",
                    crate::net::http::transport_error(&e)
                ))));
            }
        };
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(Lookup::Denied(status.as_u16()));
        }
        if !status.is_success() {
            let msg = match status {
                StatusCode::TOO_MANY_REQUESTS => {
                    "gitlab api: rate limited (429), retry later".to_string()
                }
                _ => format!(
                    "gitlab api: {status}{}",
                    crate::net::http::refused_redirect(
                        crate::net::http::Redirects::SameOrigin,
                        &resp
                    )
                ),
            };
            return Err(Lookup::Error(GitLabError::Unresolved(msg)));
        }
        let next = resp
            .headers()
            .get("x-next-page")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        match self.body_capped(resp).await {
            Ok(body) => Ok(Some((body, next))),
            Err(e) => Err(Lookup::Error(GitLabError::Unresolved(e))),
        }
    }

    /// `req` with this client's token: `JOB-TOKEN` for a job token, else
    /// `PRIVATE-TOKEN`; none when anonymous.
    fn with_token(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) if self.job_token => req.header("JOB-TOKEN", token.as_str()),
            Some(token) => req.header("PRIVATE-TOKEN", token.as_str()),
            None => req,
        }
    }

    /// The body of `resp`, at most `limits.response-mib`; the error text
    /// names the cap or the transport error.
    async fn body_capped(&self, mut resp: reqwest::Response) -> Result<String, String> {
        let mut body = Vec::new();
        loop {
            match resp.chunk().await {
                Ok(Some(c)) if body.len() + c.len() > self.limits.response_bytes() => {
                    return Err(format!(
                        "gitlab api: response larger than {} MiB (limits.response-mib)",
                        self.limits.response_mib
                    ));
                }
                Ok(Some(c)) => body.extend_from_slice(&c),
                Ok(None) => break,
                Err(e) => {
                    return Err(format!(
                        "gitlab api: network error: {}",
                        crate::net::http::transport_error(&e)
                    ));
                }
            }
        }
        Ok(String::from_utf8_lossy(&body).into_owned())
    }

    /// The base URL without a trailing slash (callers append paths).
    fn base(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }
}

/// The GitLab clients of one run, keyed by host; `primary` is the
/// `--gitlab-host` instance (includes resolve there). Crate-private: plugins
/// reach it only through `Ctx::gitlab_resolve` (D38).
pub(crate) struct GitLabHosts {
    primary: String,
    clients: BTreeMap<String, GitLabClient>,
}

impl GitLabHosts {
    /// `clients` keyed by host; `primary` must be one of them.
    pub(crate) fn new(primary: &str, clients: BTreeMap<String, GitLabClient>) -> Self {
        debug_assert!(clients.contains_key(primary), "primary has a client");
        Self {
            primary: primary.to_string(),
            clients,
        }
    }

    /// One host, which is also the primary. Only the `test`/`test-support`
    /// preset (`Ctx::with_gitlab`) builds a single-host set.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub(crate) fn single(host: &str, client: GitLabClient) -> Self {
        Self {
            primary: host.to_string(),
            clients: BTreeMap::from([(host.to_string(), client)]),
        }
    }

    /// The primary host's name (`None` callers of `Ctx::gitlab_resolve`).
    pub(crate) fn primary_host(&self) -> &str {
        &self.primary
    }

    pub(crate) fn get(&self, host: &str) -> Option<&GitLabClient> {
        self.clients.get(host)
    }
}

/// `.` or `..`: no git ref or GitLab project name, and a URL path segment
/// the URL parser normalises away even percent-encoded (review N5), so it
/// is not found without a request.
fn dot_segment(s: &str) -> bool {
    s == "." || s == ".."
}

/// RFC 3986 percent-encoding: unreserved characters (`A-Z a-z 0-9 - _ . ~`)
/// pass through; everything else becomes `%XX` (uppercase hex).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_table() {
        assert_eq!(url_encode("a/b c"), "a%2Fb%20c");
        assert_eq!(url_encode("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(url_encode("v1.0.0"), "v1.0.0");
    }

    use crate::git::Tag;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TAGS: &str = "/projects/g%2Fp/repository/tags";

    fn item(name: &str, id: &str) -> serde_json::Value {
        serde_json::json!({"name": name, "commit": {"id": id}, "created_at": null})
    }

    fn sha(n: u8) -> String {
        format!("{n:040x}")
    }

    /// One page of the tag list: `page=n`, body `items`, `x-next-page`
    /// header `next` (omitted when `None`).
    async fn page(server: &MockServer, n: u32, items: serde_json::Value, next: Option<&str>) {
        let mut resp = ResponseTemplate::new(200).set_body_json(items);
        if let Some(next) = next {
            resp = resp.insert_header("x-next-page", next);
        }
        if n == 1 {
            // D71 plant target: a `Link` URL on another origin, never mounted.
            resp = resp.insert_header(
                "link",
                "<http://127.0.0.1:9/api/v4/projects/g%2Fp/repository/tags?page=2>; rel=\"next\"",
            );
        }
        Mock::given(method("GET"))
            .and(path(TAGS))
            .and(query_param("page", n.to_string()))
            .respond_with(resp)
            .expect(1)
            .mount(server)
            .await;
    }

    fn names(tags: &[Tag]) -> Vec<&str> {
        tags.iter().map(|t| t.name.as_str()).collect()
    }

    #[tokio::test]
    async fn tags_follow_x_next_page() {
        // The last page ends with an empty header, or without one.
        for last in [Some(""), None] {
            let server = MockServer::start().await;
            page(
                &server,
                1,
                serde_json::json!([item("3.0.0", &sha(1)), item("2.0.0", &sha(2))]),
                Some("2"),
            )
            .await;
            page(
                &server,
                2,
                serde_json::json!([item("1.1.0", &sha(3))]),
                Some("3"),
            )
            .await;
            page(
                &server,
                3,
                serde_json::json!([item("1.0.0", &sha(4))]),
                last,
            )
            .await;
            let c = GitLabClient::new(server.uri(), None, false);
            let tags = c.tags("g/p").await.unwrap();
            assert_eq!(
                names(&tags),
                ["3.0.0", "2.0.0", "1.1.0", "1.0.0"],
                "{last:?}"
            );
            assert_eq!(tags[2].commit, sha(3));
        }
    }

    #[tokio::test]
    async fn tags_query_is_version_desc_per_page_100() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(TAGS))
            .and(query_param("order_by", "version"))
            .and(query_param("sort", "desc"))
            .and(query_param("per_page", "100"))
            .and(query_param("page", "1"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!([item("1.0.0", &sha(1))])),
            )
            .expect(1)
            .mount(&server)
            .await;
        let c = GitLabClient::new(format!("{}/", server.uri()), None, false);
        assert_eq!(names(&c.tags("g/p").await.unwrap()), ["1.0.0"]);
    }

    /// M4b-3 T10: `commit.committed_date` → `committed_unix`; missing, null
    /// or unparseable → `None`, never an error. The tag's and the commit's
    /// `created_at` differ from it (plant target).
    #[tokio::test]
    async fn tags_committed_date_parsed() {
        let server = MockServer::start().await;
        let body = serde_json::json!([
            {"name": "1.0.0", "created_at": "2021-01-01T00:00:00Z",
             "commit": {"id": sha(1), "committed_date": "2020-01-01T00:00:00Z",
                        "created_at": "2019-06-01T00:00:00Z"}},
            {"name": "1.1.0", "created_at": null,
             "commit": {"id": sha(2), "created_at": "2019-06-01T00:00:00Z"}},
            {"name": "1.2.0", "created_at": null,
             "commit": {"id": sha(3), "committed_date": "x"}},
            {"name": "1.3.0", "created_at": null,
             "commit": {"id": sha(4), "committed_date": null}}
        ]);
        page(&server, 1, body, None).await;
        let c = GitLabClient::new(server.uri(), None, false);
        let tags = c.tags("g/p").await.unwrap();
        assert_eq!(names(&tags), ["1.0.0", "1.1.0", "1.2.0", "1.3.0"]);
        let committed: Vec<Option<i64>> = tags.iter().map(|t| t.committed_unix).collect();
        assert_eq!(committed, [Some(1_577_836_800), None, None, None]);
        assert_eq!(
            tags[0].created_unix,
            crate::ver::age::parse_rfc3339_unix("2021-01-01T00:00:00Z")
        );
    }

    #[tokio::test]
    async fn tags_created_at_annotated_and_lightweight() {
        let server = MockServer::start().await;
        let body = serde_json::json!([
            {"name": "1.0.0", "created_at": "2020-01-01T00:00:00.000+02:00",
             "commit": {"id": sha(1), "created_at": "2019-06-01T00:00:00Z"}},
            {"name": "1.1.0", "created_at": null,
             "commit": {"id": sha(2), "created_at": "2019-06-01T00:00:00Z"}},
            {"name": "1.2.0", "created_at": "yesterday",
             "commit": {"id": sha(3), "created_at": "2019-06-01T00:00:00Z"}},
            {"name": "1.3.0", "commit": {"id": sha(4)}}
        ]);
        page(&server, 1, body, None).await;
        let c = GitLabClient::new(server.uri(), None, false);
        let created = crate::ver::age::parse_rfc3339_unix("2020-01-01T00:00:00.000+02:00");
        assert!(created.is_some());
        assert_eq!(
            c.tags("g/p").await.unwrap(),
            vec![
                Tag {
                    name: "1.0.0".into(),
                    commit: sha(1),
                    created_unix: created,
                    committed_unix: None
                },
                Tag {
                    name: "1.1.0".into(),
                    commit: sha(2),
                    created_unix: None,
                    committed_unix: None
                },
                Tag {
                    name: "1.2.0".into(),
                    commit: sha(3),
                    created_unix: None,
                    committed_unix: None
                },
                Tag {
                    name: "1.3.0".into(),
                    commit: sha(4),
                    created_unix: None,
                    committed_unix: None
                },
            ]
        );
    }

    #[tokio::test]
    async fn tags_404_names_the_project() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(TAGS))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.tags("g/p").await.unwrap_err().to_string(),
            "g/p not found"
        );
    }

    /// Review N3: a 404 on a later page is not "project not found".
    #[tokio::test]
    async fn tags_404_on_a_later_page_names_the_page() {
        let server = MockServer::start().await;
        page(
            &server,
            1,
            serde_json::json!([item("2.0.0", &sha(2))]),
            Some("2"),
        )
        .await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.tags("g/p").await.unwrap_err().to_string(),
            "gitlab api: tag list page 2 not found"
        );
    }

    #[tokio::test]
    async fn tags_malformed_bodies() {
        let bodies = [
            serde_json::json!({}),
            serde_json::json!([{"name": "a"}]),
            serde_json::json!([{"commit": {"id": "x"}}]),
            serde_json::json!([{"name": "a", "commit": {}}]),
            // Review H1: `commit.id` becomes the pinned token verbatim, so
            // anything but a 40-hex lowercase SHA fails the whole list.
            serde_json::json!([item("a", &sha(1)), item("b", "x\nevil: 1\n#")]),
            serde_json::json!([item("a", "E3262FDD0914FA823210CDB79A8C421E2CEF79D8")]),
            serde_json::json!([item("a", &format!("g{}", &sha(1)[1..]))]),
            serde_json::json!([item("a", &sha(1)[1..])]),
            serde_json::json!([item("a", "main")]),
        ];
        for body in bodies {
            let server = MockServer::start().await;
            page(&server, 1, body.clone(), None).await;
            let c = GitLabClient::new(server.uri(), None, false);
            assert_eq!(
                c.tags("g/p").await.unwrap_err().to_string(),
                "gitlab api: malformed response",
                "{body}"
            );
        }
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(TAGS))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.tags("g/p").await.unwrap_err().to_string(),
            "gitlab api: malformed response"
        );
    }

    #[tokio::test]
    async fn tags_next_page_must_increase() {
        // `1` on page 1 (a loop), a non-number, and a step back on page 2.
        for (pages, next) in [(1, "1"), (1, "abc"), (1, "-2"), (2, "1")] {
            let server = MockServer::start().await;
            if pages == 2 {
                page(
                    &server,
                    1,
                    serde_json::json!([item("2.0.0", &sha(2))]),
                    Some("2"),
                )
                .await;
            }
            page(
                &server,
                pages,
                serde_json::json!([item("1.0.0", &sha(1))]),
                Some(next),
            )
            .await;
            let c = GitLabClient::new(server.uri(), None, false);
            assert_eq!(
                c.tags("g/p").await.unwrap_err().to_string(),
                "gitlab api: malformed response",
                "page {pages} next {next:?}"
            );
        }
    }

    /// Every tag-list page `n` holds one tag and names `n + 1` as the next
    /// page, up to page `last`.
    struct Pages {
        last: u32,
    }

    impl wiremock::Respond for Pages {
        fn respond(&self, r: &wiremock::Request) -> ResponseTemplate {
            let n: u32 = r
                .url
                .query_pairs()
                .find(|(k, _)| k == "page")
                .and_then(|(_, v)| v.parse().ok())
                .expect("page query");
            let resp = ResponseTemplate::new(200)
                .set_body_json(serde_json::json!([item(&format!("1.{n}.0"), &sha(1))]));
            if n >= self.last {
                resp
            } else {
                resp.insert_header("x-next-page", (n + 1).to_string())
            }
        }
    }

    /// Review L1: at most 1000 pages (`tag_list_pages`); a list that names
    /// page 1001 fails loudly after 1000 requests, never a silently
    /// truncated list (and never u32::MAX requests).
    #[tokio::test]
    async fn tags_page_cap_fails_loudly() {
        for (last, want) in [
            (1000, Ok(1000)),
            (1500, Err("more than 1000 pages (limits.tag-list-pages)")),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path(TAGS))
                .respond_with(Pages { last })
                .mount(&server)
                .await;
            let c = GitLabClient::new(server.uri(), None, false);
            let got = c.tags("g/p").await.map(|t| t.len());
            assert_eq!(got.map_err(|e| e.to_string()), want.map_err(String::from));
            assert_eq!(server.received_requests().await.unwrap().len(), 1000);
        }
    }

    /// Review L1: a response body over the default 32 MiB is an error (tag
    /// list and single ref alike); exactly 32 MiB is read.
    #[tokio::test]
    async fn body_over_8_mib_is_an_error() {
        const MAX: usize = 32 * 1024 * 1024;
        let padded = |len: usize, head: String, tail: &str| {
            let pad = len - head.len() - tail.len();
            format!("{head}{}{tail}", " ".repeat(pad))
        };
        let list = |len| padded(len, format!("[{}", item("1.0.0", &sha(1))), "]");
        let one = |len| {
            padded(
                len,
                format!("{{\"commit\": {{\"id\": \"{}\"}}", sha(2)),
                "}",
            )
        };
        let too_big = "gitlab api: response larger than 32 MiB (limits.response-mib)";
        for (len, ok) in [(MAX, true), (MAX + 1, false)] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path(TAGS))
                .respond_with(ResponseTemplate::new(200).set_body_string(list(len)))
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path(format!("{TAGS}/v1")))
                .respond_with(ResponseTemplate::new(200).set_body_string(one(len)))
                .mount(&server)
                .await;
            let c = GitLabClient::new(server.uri(), None, false);
            let tags = c.tags("g/p").await.map(|t| names(&t).join(","));
            let one = c.resolve("g/p", "v1").await;
            if ok {
                assert_eq!(tags.unwrap(), "1.0.0");
                assert_eq!(one.unwrap(), sha(2));
            } else {
                assert_eq!(tags.unwrap_err().to_string(), too_big);
                assert_eq!(one.unwrap_err().to_string(), too_big);
            }
        }
    }

    #[tokio::test]
    async fn tags_send_the_token_header() {
        for (job, sent, absent) in [
            (false, "PRIVATE-TOKEN", "JOB-TOKEN"),
            (true, "JOB-TOKEN", "PRIVATE-TOKEN"),
        ] {
            let server = MockServer::start().await;
            for (n, next) in [(1u32, Some("2")), (2, None)] {
                let mut resp = ResponseTemplate::new(200).set_body_json(serde_json::json!([item(
                    &format!("1.{n}.0"),
                    &sha(n as u8)
                )]));
                if let Some(next) = next {
                    resp = resp.insert_header("x-next-page", next);
                }
                Mock::given(method("GET"))
                    .and(path(TAGS))
                    .and(query_param("page", n.to_string()))
                    .and(header(sent, "tok"))
                    .respond_with(resp)
                    .expect(1)
                    .mount(&server)
                    .await;
            }
            let c = GitLabClient::new(server.uri(), Some("tok".into()), job);
            assert_eq!(
                names(&c.tags("g/p").await.unwrap()),
                ["1.1.0", "1.2.0"],
                "{sent}"
            );
            for r in server.received_requests().await.unwrap() {
                assert!(!r.headers.contains_key(absent), "{absent} sent with {sent}");
            }
        }
    }

    #[tokio::test]
    async fn tags_401_maps_like_resolve() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let c = GitLabClient::new(server.uri(), Some("bad".into()), false);
        let want = "gitlab api: 401 unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN)";
        assert_eq!(
            c.resolve("g/p", "v1.0.0").await.unwrap_err().to_string(),
            want
        );
        assert_eq!(c.tags("g/p").await.unwrap_err().to_string(), want);
    }

    /// A 40-hex lowercase SHA is returned as-is with ZERO HTTP requests:
    /// the mock server answers unmatched requests with 404, so any request
    /// would surface as an error.
    #[tokio::test]
    async fn sha_short_circuit() {
        let server = wiremock::MockServer::start().await;
        let c = GitLabClient::new(server.uri(), None, false);
        let sha = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";
        assert_eq!(c.resolve("g/p", sha).await.unwrap(), sha);
        assert!(
            server
                .received_requests()
                .await
                .unwrap_or_default()
                .is_empty(),
            "SHA resolution must not hit the network"
        );
    }

    /// Total cap over all pages of one tag list, in MiB (`tag_list_mib`):
    /// two pages of 600 KiB each fit 2 MiB and not 1 MiB.
    #[tokio::test]
    async fn tags_total_cap_is_loud() {
        const PAGE: usize = 600 * 1024;
        let page = |len: usize| {
            let head = format!("[{}", item("1.1.0", &sha(1)));
            format!("{head}{}]", " ".repeat(len - head.len() - 1))
        };
        let server = MockServer::start().await;
        for (number, next) in [("1", Some("2")), ("2", None)] {
            let mut resp = ResponseTemplate::new(200).set_body_string(page(PAGE));
            if let Some(next) = next {
                resp = resp.insert_header("x-next-page", next);
            }
            Mock::given(method("GET"))
                .and(path(TAGS))
                .and(query_param("page", number))
                .respond_with(resp)
                .mount(&server)
                .await;
        }
        let client = |tag_list_mib| {
            GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                tag_list_mib,
                ..Limits::default()
            })
        };
        assert_eq!(client(2).tags("g/p").await.unwrap().len(), 2);
        let err = client(1).tags("g/p").await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "tag list: larger than 1 MiB in total (limits.tag-list-mib)"
        );
    }

    /// `response_mib`: a body of 1 MiB + 1 byte fails at 1 MiB, is read at 2.
    #[tokio::test]
    async fn response_cap_is_configurable() {
        let len = 1024 * 1024 + 1;
        let head = format!("[{}", item("1.1.0", &sha(1)));
        let body = format!("{head}{}]", " ".repeat(len - head.len() - 1));
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(TAGS))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let client = |response_mib| {
            GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                response_mib,
                ..Limits::default()
            })
        };
        let err = client(1).tags("g/p").await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "gitlab api: response larger than 1 MiB (limits.response-mib)"
        );
        assert_eq!(client(2).tags("g/p").await.unwrap().len(), 1);
    }

    /// `tag_list_pages`: a list that names page 3 fails at 2 pages.
    #[tokio::test]
    async fn tag_list_pages_are_configurable() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(TAGS))
            .respond_with(Pages { last: 3 })
            .mount(&server)
            .await;
        let client = |tag_list_pages| {
            GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                tag_list_pages,
                ..Limits::default()
            })
        };
        assert_eq!(
            client(2).tags("g/p").await.unwrap_err().to_string(),
            "more than 2 pages (limits.tag-list-pages)"
        );
        assert_eq!(client(3).tags("g/p").await.unwrap().len(), 3);
    }

    #[test]
    fn default_limits_are_the_caps() {
        assert_eq!(Limits::default().tag_list_pages, 1000);
        assert_eq!(Limits::default().tag_list_mib, 64);
        assert_eq!(Limits::default().response_mib, 32);
    }

    // ── M4b-3 T11: the release list (D83, §G.4) ──────────────────────

    const RELEASES: &str = "/projects/g%2Fp/releases";

    fn unix(s: &str) -> i64 {
        crate::ver::age::parse_rfc3339_unix(s).unwrap()
    }

    /// A 200 release-list page with body `items` and `x-next-page` `next`
    /// (omitted when `None`).
    fn rel_resp(items: serde_json::Value, next: Option<&str>) -> ResponseTemplate {
        let resp = ResponseTemplate::new(200).set_body_json(items);
        match next {
            Some(n) => resp.insert_header("x-next-page", n),
            None => resp,
        }
    }

    /// Page `n` of the release list on its exact query, expected once.
    async fn rel_mount(server: &MockServer, n: u32, resp: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path(RELEASES))
            .and(query_param("order_by", "created_at"))
            .and(query_param("sort", "desc"))
            .and(query_param("per_page", "100"))
            .and(query_param("page", n.to_string()))
            .respond_with(resp)
            .expect(1)
            .mount(server)
            .await;
    }

    /// §G.4 pages 1–3 (page 2 extended: created only, neither, unparseable
    /// created with a released date); every item carries URLs on `b`.
    fn g4_pages(b: &str) -> [serde_json::Value; 3] {
        let urls = |mut v: serde_json::Value| {
            let o = v.as_object_mut().unwrap();
            o.insert(
                "_links".into(),
                serde_json::json!({"self": format!("{b}/r")}),
            );
            o.insert(
                "assets".into(),
                serde_json::json!({"links": [{"url": format!("{b}/a")}],
                                   "sources": [{"url": format!("{b}/s")}]}),
            );
            o.insert(
                "evidences".into(),
                serde_json::json!([{"filepath": format!("{b}/e")}]),
            );
            v
        };
        [
            serde_json::json!([
                urls(serde_json::json!({"tag_name": "1.0.0",
                    "created_at": "2020-01-01T00:00:00Z", "released_at": "2019-01-01T00:00:00Z"})),
                urls(serde_json::json!({"tag_name": "1.1.0",
                    "created_at": "2026-11-19T00:00:00Z", "released_at": "2010-01-01T00:00:00Z",
                    "historical_release": true})),
                urls(serde_json::json!({"tag_name": "1.2.0",
                    "created_at": "2026-01-01T00:00:00Z", "released_at": "2999-01-01T00:00:00Z",
                    "upcoming_release": true})),
            ]),
            serde_json::json!([
                urls(
                    serde_json::json!({"tag_name": "1.3.0", "released_at": "2020-01-01T00:00:00Z"})
                ),
                urls(serde_json::json!({"tag_name": "1.4.0", "created_at": "x"})),
                urls(
                    serde_json::json!({"tag_name": "1.5.0", "created_at": "2021-01-01T00:00:00Z",
                    "released_at": null})
                ),
                urls(serde_json::json!({"tag_name": "1.6.0"})),
                urls(serde_json::json!({"tag_name": "1.7.0", "created_at": "x",
                    "released_at": "2022-01-01T00:00:00Z"})),
            ]),
            serde_json::json!([]),
        ]
    }

    /// The dates §G.4 yields: the later of the parseable `created_at` and
    /// `released_at`; neither → no entry.
    fn g4_dates() -> BTreeMap<String, i64> {
        [
            ("1.0.0", "2020-01-01T00:00:00Z"),
            ("1.1.0", "2026-11-19T00:00:00Z"),
            ("1.2.0", "2999-01-01T00:00:00Z"),
            ("1.3.0", "2020-01-01T00:00:00Z"),
            ("1.5.0", "2021-01-01T00:00:00Z"),
            ("1.7.0", "2022-01-01T00:00:00Z"),
        ]
        .into_iter()
        .map(|(t, d)| (t.to_string(), unix(d)))
        .collect()
    }

    /// Mount §G.4 on `a`; page 1 also names `{b}/p2` in a `Link` header.
    async fn mount_g4(a: &MockServer, b: &str) {
        let [p1, p2, p3] = g4_pages(b);
        let link = format!("<{b}/p2>; rel=\"next\"");
        rel_mount(
            a,
            1,
            rel_resp(p1, Some("2")).insert_header("link", link.as_str()),
        )
        .await;
        rel_mount(a, 2, rel_resp(p2, Some("3"))).await;
        rel_mount(a, 3, rel_resp(p3, Some(""))).await;
    }

    /// A closed port: a request there would fail the call.
    const NOWHERE: &str = "http://127.0.0.1:9";

    #[tokio::test]
    async fn releases_query_and_paging() {
        let server = MockServer::start().await;
        mount_g4(&server, NOWHERE).await;
        let c = GitLabClient::new(server.uri(), None, false);
        let got = c.releases("g/p").await.unwrap();
        assert_eq!(
            got.keys().map(String::as_str).collect::<Vec<_>>(),
            ["1.0.0", "1.1.0", "1.2.0", "1.3.0", "1.5.0", "1.7.0"]
        );
        let pages: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| {
                r.url
                    .query_pairs()
                    .find(|(k, _)| k == "page")
                    .unwrap()
                    .1
                    .into_owned()
            })
            .collect();
        assert_eq!(pages, ["1", "2", "3"]);
    }

    /// Backdated historical release → `created_at`; upcoming → `released_at`;
    /// one parseable → it; neither → no entry. A `tag_name` listed twice
    /// (only a hostile server does) keeps the later date, whichever row
    /// comes first (final review N4).
    #[tokio::test]
    async fn releases_date_is_the_later_of_created_and_released() {
        let server = MockServer::start().await;
        mount_g4(&server, NOWHERE).await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(c.releases("g/p").await.unwrap(), g4_dates());

        let server = MockServer::start().await;
        let row =
            |tag: &str, created: &str| serde_json::json!({"tag_name": tag, "created_at": created});
        let page = serde_json::json!([
            row("2.0.0", "2026-02-01T00:00:00Z"),
            row("2.1.0", "2025-01-01T00:00:00Z"),
            row("2.0.0", "2025-01-01T00:00:00Z"),
            row("2.1.0", "2026-02-01T00:00:00Z"),
        ]);
        rel_mount(&server, 1, rel_resp(page, None)).await;
        let c = GitLabClient::new(server.uri(), None, false);
        let young = unix("2026-02-01T00:00:00Z");
        let want = BTreeMap::from([("2.0.0".to_string(), young), ("2.1.0".to_string(), young)]);
        assert_eq!(c.releases("g/p").await.unwrap(), want);
    }

    /// No release list (404 on page 1, e.g. releases disabled or not
    /// visible): empty, not an error.
    #[tokio::test]
    async fn releases_404_first_page_is_empty() {
        let server = MockServer::start().await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(c.releases("g/p").await.unwrap(), BTreeMap::new());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    /// Review H3: the 403 text names the registry key.
    #[test]
    fn releases_forbidden_names_the_key() {
        assert!(RELEASES_FORBIDDEN.contains(crate::keys::name::PIN_RELEASE_AGE_RELEASES));
    }

    /// T13 review L1: GitLab answers a release list the token may not read
    /// with 403 (`authorize! :read_release`), on any page; the text names
    /// both fixes. 401 keeps the client's generic text.
    #[tokio::test]
    async fn releases_403_names_both_fixes() {
        let want = "not readable (403) — the token needs read access to releases, \
                    or set pin.release-age-releases = false";
        let server = MockServer::start().await;
        rel_mount(&server, 1, ResponseTemplate::new(403)).await;
        let c = GitLabClient::new(server.uri(), Some("t".into()), false);
        assert_eq!(c.releases("g/p").await.unwrap_err().to_string(), want);
        let server = MockServer::start().await;
        let [p1, _, _] = g4_pages(NOWHERE);
        rel_mount(&server, 1, rel_resp(p1, Some("2"))).await;
        rel_mount(&server, 2, ResponseTemplate::new(403)).await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(c.releases("g/p").await.unwrap_err().to_string(), want);
        let server = MockServer::start().await;
        rel_mount(&server, 1, ResponseTemplate::new(401)).await;
        let c = GitLabClient::new(server.uri(), Some("t".into()), false);
        assert_eq!(
            c.releases("g/p").await.unwrap_err().to_string(),
            "gitlab api: 401 unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN)"
        );
    }

    #[tokio::test]
    async fn releases_404_later_page_is_an_error() {
        let server = MockServer::start().await;
        let [p1, _, _] = g4_pages(NOWHERE);
        rel_mount(&server, 1, rel_resp(p1, Some("2"))).await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.releases("g/p").await.unwrap_err().to_string(),
            "gitlab api: release list page 2 not found"
        );
    }

    #[tokio::test]
    async fn releases_malformed_bodies() {
        for body in [
            serde_json::json!({}),
            serde_json::json!([{"name": "a"}]),
            serde_json::json!([{"tag_name": 1}]),
            serde_json::json!([1]),
        ] {
            let server = MockServer::start().await;
            rel_mount(&server, 1, rel_resp(body.clone(), None)).await;
            let c = GitLabClient::new(server.uri(), None, false);
            assert_eq!(
                c.releases("g/p").await.unwrap_err().to_string(),
                "gitlab api: malformed response",
                "{body}"
            );
        }
        let server = MockServer::start().await;
        rel_mount(
            &server,
            1,
            ResponseTemplate::new(200).set_body_string("not json"),
        )
        .await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.releases("g/p").await.unwrap_err().to_string(),
            "gitlab api: malformed response"
        );
    }

    /// D78/[limits]: a list that names a page beyond `tag_list_pages`
    /// (default 1000) fails loudly after page 1.
    #[tokio::test]
    async fn releases_page_cap() {
        let server = MockServer::start().await;
        let [p1, _, _] = g4_pages(NOWHERE);
        rel_mount(&server, 1, rel_resp(p1, Some("1001"))).await;
        let c = GitLabClient::new(server.uri(), None, false);
        assert_eq!(
            c.releases("g/p").await.unwrap_err().to_string(),
            "more than 1000 pages (limits.tag-list-pages)"
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    /// D71: no URL from a body or a header is ever requested: `_links`,
    /// `assets`, `evidences` and page 1's `Link` all point at B.
    #[tokio::test]
    async fn releases_never_follow_server_urls() {
        let a = MockServer::start().await;
        let b = MockServer::start().await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
            .expect(0)
            .mount(&b)
            .await;
        mount_g4(&a, &b.uri()).await;
        let c = GitLabClient::new(a.uri(), Some("tok".into()), false);
        assert_eq!(c.releases("g/p").await.unwrap(), g4_dates());
        assert_eq!(b.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn releases_send_the_token_header() {
        for (job, sent, absent) in [
            (false, "PRIVATE-TOKEN", "JOB-TOKEN"),
            (true, "JOB-TOKEN", "PRIVATE-TOKEN"),
        ] {
            let server = MockServer::start().await;
            for (n, next) in [(1u32, Some("2")), (2, None)] {
                let item = serde_json::json!([{"tag_name": format!("1.{n}.0"),
                    "created_at": "2020-01-01T00:00:00Z"}]);
                Mock::given(method("GET"))
                    .and(path(RELEASES))
                    .and(query_param("page", n.to_string()))
                    .and(header(sent, "tok"))
                    .respond_with(rel_resp(item, next))
                    .expect(1)
                    .mount(&server)
                    .await;
            }
            let c = GitLabClient::new(server.uri(), Some("tok".into()), job);
            let got = c.releases("g/p").await.unwrap();
            assert_eq!(
                got.keys().map(String::as_str).collect::<Vec<_>>(),
                ["1.1.0", "1.2.0"],
                "{sent}"
            );
            for r in server.received_requests().await.unwrap() {
                assert!(!r.headers.contains_key(absent), "{absent} sent with {sent}");
            }
        }
    }

    /// D78/[limits]: a release page over `response_mib` (1 here) is an
    /// error; exactly 1 MiB is read.
    #[tokio::test]
    async fn releases_body_cap() {
        const MAX: usize = 1024 * 1024;
        let head = r#"[{"tag_name": "1.0.0", "created_at": "2020-01-01T00:00:00Z"}"#;
        let body = |len: usize| format!("{head}{}]", " ".repeat(len - head.len() - 1));
        for (len, ok) in [(MAX, true), (MAX + 1, false)] {
            let server = MockServer::start().await;
            rel_mount(
                &server,
                1,
                ResponseTemplate::new(200).set_body_string(body(len)),
            )
            .await;
            let c = GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                response_mib: 1,
                ..Limits::default()
            });
            let got = c.releases("g/p").await;
            if ok {
                assert_eq!(got.unwrap().len(), 1);
            } else {
                assert_eq!(
                    got.unwrap_err().to_string(),
                    "gitlab api: response larger than 1 MiB (limits.response-mib)"
                );
            }
        }
    }

    /// [limits] (reg-tags-cap): the release list obeys the tag list's total
    /// cap (`tag_list_mib`): two pages of 600 KiB fit 2 MiB, not 1 MiB; the
    /// text names the list and the key.
    #[tokio::test]
    async fn releases_total_cap_is_loud() {
        const PAGE: usize = 600 * 1024;
        let head = r#"[{"tag_name": "1.0.0", "created_at": "2020-01-01T00:00:00Z"}"#;
        let body = format!("{head}{}]", " ".repeat(PAGE - head.len() - 1));
        let server = MockServer::start().await;
        for (n, next) in [(1, Some("2")), (2, None)] {
            Mock::given(method("GET"))
                .and(path(RELEASES))
                .and(query_param("page", n.to_string()))
                .respond_with(rel_resp_raw(&body, next))
                .mount(&server)
                .await;
        }
        let client = |tag_list_mib| {
            GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                tag_list_mib,
                ..Limits::default()
            })
        };
        assert_eq!(client(2).releases("g/p").await.unwrap().len(), 1);
        assert_eq!(
            client(1).releases("g/p").await.unwrap_err().to_string(),
            "release list: larger than 1 MiB in total (limits.tag-list-mib)"
        );
    }

    /// [limits]: the release list obeys `tag_list_pages`: a list that names
    /// page 3 fails at 2 pages and is read at 3.
    #[tokio::test]
    async fn releases_pages_are_configurable() {
        let server = MockServer::start().await;
        let item = r#"[{"tag_name": "1.0.0", "created_at": "2020-01-01T00:00:00Z"}]"#;
        for (n, next) in [(1, Some("2")), (2, Some("3")), (3, None)] {
            Mock::given(method("GET"))
                .and(path(RELEASES))
                .and(query_param("page", n.to_string()))
                .respond_with(rel_resp_raw(item, next))
                .mount(&server)
                .await;
        }
        let client = |tag_list_pages| {
            GitLabClient::new(server.uri(), None, false).with_limits(Limits {
                tag_list_pages,
                ..Limits::default()
            })
        };
        assert_eq!(
            client(2).releases("g/p").await.unwrap_err().to_string(),
            "more than 2 pages (limits.tag-list-pages)"
        );
        assert_eq!(client(3).releases("g/p").await.unwrap().len(), 1);
    }

    /// A 200 release-list page with the raw `body` and `x-next-page` `next`.
    fn rel_resp_raw(body: &str, next: Option<&str>) -> ResponseTemplate {
        let resp = ResponseTemplate::new(200).set_body_string(body);
        match next {
            Some(n) => resp.insert_header("x-next-page", n),
            None => resp,
        }
    }

    /// `.`/`..` as a project: empty, no request (review N5).
    #[tokio::test]
    async fn releases_dot_project_no_request() {
        let server = MockServer::start().await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let c = GitLabClient::new(server.uri(), None, false);
        for p in [".", ".."] {
            assert_eq!(c.releases(p).await.unwrap(), BTreeMap::new(), "{p}");
        }
    }
}

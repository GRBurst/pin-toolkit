//! The one HTTP client builder for the registry and GitLab clients, and the
//! origin rules that keep credentials on their origin (D71, design §3a).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::net::tls::Tls;
use crate::net::{NetConfig, Trace, backoff, retry_after};

tokio::task_local! {
    /// What the redirect policy decided during the current [`execute`].
    static HOPS: RefCell<Hops>;
}

/// The redirects of one [`execute`].
#[derive(Default)]
struct Hops {
    /// The last redirect target that was followed (F3 review L2): a
    /// transport error after a followed redirect belongs to that hop,
    /// while the error keeps the request URL.
    last: Option<reqwest::Url>,
    /// A hop to another origin, the same-host https upgrade included, to
    /// be made by [`execute`] (D761).
    leave: Option<reqwest::Url>,
    /// The number of URLs requested up to the last `leave`.
    before: usize,
}

/// Which redirects a client follows. No client follows https -> http or
/// more than 10 redirects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Redirects {
    /// Registry client for bodiless requests (manifest HEAD/GET, tags/list,
    /// Hub API GET): same origin, or cross-origin for 301–303, 307 and 308
    /// (registry.k8s.io answers with a cross-origin 307). [`execute`] makes
    /// the cross-origin hop, without credentials or body (D761).
    #[cfg_attr(not(feature = "oci"), allow(dead_code))] // only the registry uses it
    Registry,
    /// Client of classic Helm repositories: the rule of `Registry` (D739).
    /// The only one that asks for gzip (D723).
    #[cfg_attr(not(feature = "helm-repo"), allow(dead_code))] // only that client uses it
    HelmRepo,
    /// GitLab client: same origin only (its custom token headers would
    /// survive any cross-origin hop), plus the same-host http -> https
    /// upgrade (same host, same port or both defaults).
    #[cfg_attr(not(feature = "gitlab"), allow(dead_code))] // only GitLab uses it
    SameOrigin,
    /// Token endpoint (the token GET; M4b's refresh-token POST): same
    /// origin, or cross-origin for 301–303 only, as a GET without
    /// credentials or body ([`execute`], D761); a cross-origin 307/308 asks
    /// for the body again and is not followed.
    #[cfg_attr(not(feature = "oci"), allow(dead_code))] // only the registry uses it
    Token,
    /// Remote reads (P §9.11, VD76): no redirect at all, not even to the
    /// same origin; a 3xx is the answer.
    #[cfg_attr(not(feature = "gitlab"), allow(dead_code))] // only GitLab uses it
    Never,
}

/// Same origin: scheme, host and port (the known default when absent).
pub(crate) fn same_origin(a: &reqwest::Url, b: &reqwest::Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Whether a client of `kind` follows the redirect `prev` -> `next` with
/// `status`. `hops` is the number of URLs so far (reqwest's `previous()`,
/// the initial one included, so 1 on the first redirect). Never
/// https -> http; at most 10 redirects, like reqwest's default limit.
pub(crate) fn follow(
    kind: Redirects,
    prev: &reqwest::Url,
    next: &reqwest::Url,
    status: u16,
    hops: usize,
) -> bool {
    if kind == Redirects::Never
        || hops > 10
        || (prev.scheme() == "https" && next.scheme() != "https")
    {
        return false;
    }
    if same_origin(prev, next) {
        return true;
    }
    match kind {
        Redirects::Registry | Redirects::HelmRepo => matches!(status, 301..=303 | 307 | 308),
        Redirects::Token => (301..=303).contains(&status),
        Redirects::SameOrigin => same_host_upgrade(prev, next),
        Redirects::Never => false,
    }
}

/// `prev` -> `next` is the same-host http -> https upgrade: same host, and
/// the same explicit port or both default ports.
pub(crate) fn same_host_upgrade(prev: &reqwest::Url, next: &reqwest::Url) -> bool {
    prev.scheme() == "http"
        && next.scheme() == "https"
        && prev.host_str() == next.host_str()
        && prev.port() == next.port()
}

/// Whether a challenge for a request to `request` may name `realm` as its
/// token endpoint: an https request never gets an http realm. An
/// unparseable realm passes, so the request builder reports it as today.
#[cfg_attr(not(feature = "oci"), allow(dead_code))] // only the registry uses it
pub(crate) fn realm_allowed(request: &reqwest::Url, realm: &str) -> bool {
    match reqwest::Url::parse(realm) {
        Ok(realm) => !(request.scheme() == "https" && realm.scheme() == "http"),
        Err(_) => true,
    }
}

/// Why a client of `kind` did not follow a `status` redirect from `from`
/// to `location`: `redirect to {origin} refused ({why})`, the origin
/// without userinfo, path or query. `None` for a status that tower-http
/// never follows or a `location` that does not resolve.
pub(crate) fn refusal(
    kind: Redirects,
    from: &reqwest::Url,
    location: &str,
    status: u16,
) -> Option<String> {
    if !matches!(status, 301..=303 | 307 | 308) {
        return None;
    }
    let next = from.join(location).ok()?;
    let why = if from.scheme() == "https" && next.scheme() != "https" {
        "https to http"
    } else if follow(kind, from, &next, status, 1) {
        "more than 10 redirects"
    } else {
        "credentials stay on their origin"
    };
    Some(format!(
        "redirect to {} refused ({why})",
        next.origin().ascii_serialization()
    ))
}

/// A transport error's text: reqwest's (`error sending request for url
/// (…)`), plus `: TLS: {why}` when a rustls error is in its source chain
/// (F3): reqwest's own text never says why a handshake failed. `why` is
/// a fixed text ([`tls_why`]), never the server's certificate names.
pub(crate) fn transport_error(e: &reqwest::Error) -> String {
    match tls_cause(e) {
        Some(why) => format!("{e}: TLS: {why}"),
        None => e.to_string(),
    }
}

/// The first rustls error in `e`'s source chain, as [`tls_why`]. hyper
/// hands it over inside (nested) `io::Error`s, whose `source()` skips the
/// wrapped error: an `io::Error` is descended by `get_ref`.
fn tls_cause(e: &(dyn std::error::Error + 'static)) -> Option<&'static str> {
    let mut cur = Some(e);
    while let Some(err) = cur {
        if let Some(t) = err.downcast_ref::<rustls::Error>() {
            return Some(tls_why(t));
        }
        cur = match err
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
        {
            Some(inner) => Some(inner as &(dyn std::error::Error + 'static)),
            None => err.source(),
        };
    }
    None
}

/// A rustls error in fixed words (F3).
fn tls_why(e: &rustls::Error) -> &'static str {
    use rustls::CertificateError as C;
    match e {
        rustls::Error::InvalidCertificate(c) => match c {
            C::UnknownIssuer => "unknown certificate issuer",
            C::NotValidForName | C::NotValidForNameContext { .. } => {
                "certificate not valid for this host"
            }
            C::Expired | C::ExpiredContext { .. } => "certificate expired",
            C::NotValidYet | C::NotValidYetContext { .. } => "certificate not valid yet",
            _ => "invalid certificate",
        },
        _ => "handshake failed",
    }
}

/// The error-text suffix for a redirect response a client of `kind`
/// returned instead of following: `": {refusal}"`, else empty (L3).
pub(crate) fn refused_redirect(kind: Redirects, resp: &reqwest::Response) -> String {
    resp.headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|loc| refusal(kind, resp.url(), loc, resp.status().as_u16()))
        .map(|r| format!(": {r}"))
        .unwrap_or_default()
}

/// Why [`read_capped`] gave no body.
#[cfg_attr(not(feature = "oci"), allow(dead_code))] // as `read_capped`
pub(crate) enum BodyError {
    Transport(reqwest::Error),
    /// `response larger than N MiB (limits.response-mib)`.
    TooLarge(String),
}

/// Reads a response body in chunks, failing as soon as it exceeds
/// `limits.response_mib`. Unpacked bytes count, not those on the wire.
#[cfg_attr(not(feature = "oci"), allow(dead_code))] // the registry and helm clients use it
pub(crate) async fn read_capped(
    mut resp: reqwest::Response,
    limits: crate::run::Limits,
) -> Result<Vec<u8>, BodyError> {
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(BodyError::Transport)? {
        if body.len() + chunk.len() > limits.response_bytes() {
            return Err(BodyError::TooLarge(format!(
                "response larger than {} MiB ({})",
                limits.response_mib,
                crate::keys::name::LIMITS_RESPONSE_MIB
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// The client builder for registry and GitLab clients: the default timeout
/// (`keys::DEFAULT_HTTP_TIMEOUT_SECS`), the redirect policy of `kind`, no
/// `Referer` on a followed redirect, the run's TLS trust `tls` (F3). A build error is `"http client: {e}"`.
/// [`Redirects::Never`] uses reqwest's `Policy::none()`: a 3xx is returned.
///
/// The client itself never leaves the request's origin (D761): reqwest
/// copies the **original** headers onto every hop and drops `Authorization`
/// only on a hop whose host or port differs from the one before, so on
/// A -> B -> B the second B request would carry it again. They include the
/// `Proxy-Authorization` it adds to an http request, which after an https
/// upgrade would go to the server. The policy stops there and [`execute`]
/// goes on.
pub(crate) fn client(kind: Redirects, tls: &Tls) -> Result<reqwest::Client, String> {
    let redirect = match kind {
        Redirects::Never => reqwest::redirect::Policy::none(),
        _ => reqwest::redirect::Policy::custom(move |a| {
            let decide = |hops: &mut Hops| {
                let Some(prev) = a.previous().last() else {
                    return false;
                };
                let next = a.url();
                let count = hops.before + a.previous().len();
                if !follow(kind, prev, next, a.status().as_u16(), count) {
                    return false;
                }
                hops.last = Some(next.clone());
                if same_origin(prev, next) {
                    return true;
                }
                hops.before = count;
                hops.leave = Some(next.clone());
                false
            };
            // Outside `execute` (no scope) nobody makes the `leave` hop: the
            // redirect is the answer.
            let go_on = HOPS
                .try_with(|hops| decide(&mut hops.borrow_mut()))
                .unwrap_or_else(|_| decide(&mut Hops::default()));
            if go_on { a.follow() } else { a.stop() }
        }),
    };
    let mut builder = reqwest::Client::builder();
    if kind != Redirects::HelmRepo {
        // On by default with the `gzip` feature of another client (D723).
        builder = builder.no_gzip();
    }
    builder
        .use_preconfigured_tls(tls.rustls())
        .timeout(Duration::from_secs(crate::keys::DEFAULT_HTTP_TIMEOUT_SECS))
        .referer(false)
        .redirect(redirect)
        .build()
        .map_err(|e| format!("http client: {e}"))
}

/// `r` with the run's per-request timeout (`NetConfig::timeout`, D111).
fn with_timeout(cfg: &NetConfig, mut r: reqwest::Request) -> reqwest::Request {
    *r.timeout_mut() = Some(cfg.timeout);
    r
}

/// One client's sending path: the retry policy for 429/503, the per-host
/// cooldown and the debug lines. Clones share the cooldown.
#[derive(Clone, Default)]
pub(crate) struct Net {
    cfg: NetConfig,
    cooldown: Arc<Mutex<Cooldown>>,
}

impl Net {
    pub(crate) fn new(cfg: NetConfig) -> Self {
        Self {
            cfg,
            cooldown: Arc::default(),
        }
    }

    /// The cooldown map. A poisoned lock still holds valid times. Callers
    /// drop the guard in the same statement, never across an `.await`.
    fn cooldown(&self) -> MutexGuard<'_, Cooldown> {
        self.cooldown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The debug-line sink of this client.
    #[cfg_attr(not(feature = "oci"), allow(dead_code))] // only the registry uses it
    pub(crate) fn trace(&self) -> &Trace {
        &self.cfg.trace
    }

    /// Send with the retry policy (design §3) and its debug lines
    /// (design §5). Returns the final response (any status, so callers
    /// keep their error texts) or the transport error.
    pub(crate) async fn send(
        &self,
        req: reqwest::RequestBuilder,
    ) -> reqwest::Result<reqwest::Response> {
        let (client, request) = req.build_split();
        // Every retry clone below inherits the timeout (D111).
        let request = with_timeout(&self.cfg, request?);
        let url = request.url().clone();
        let method = request.method().clone();
        let key = origin_key(&url);
        let policy = self.cfg.retry;
        let clock = &self.cfg.clock;
        let trace = &self.cfg.trace;
        let host = || host_label(&url);
        let http = || format!("http {method} {}", redact_url(&url));
        let mut waited = Duration::ZERO;
        let mut attempt: u32 = 1;
        loop {
            let remaining = self.cooldown().remaining(&key, clock.now());
            let pause = cooldown_wait(remaining, waited, policy.budget);
            if !pause.is_zero() {
                trace.emit(|| format!("cooldown {}: waiting {:.1}s", host(), pause.as_secs_f64()));
                clock.sleep(pause).await;
                waited += pause;
            }
            let Some(copy) = request.try_clone() else {
                // A streaming body cannot be replayed: sent once, never
                // retried (review M3 N1; every body is buffered today).
                return execute(&client, request, trace, &http).await;
            };
            let resp = execute(&client, copy, trace, &http).await?;
            let status = resp.status();
            if status != reqwest::StatusCode::TOO_MANY_REQUESTS
                && status != reqwest::StatusCode::SERVICE_UNAVAILABLE
            {
                return Ok(resp);
            }
            let code = status.as_u16();
            let give_up = |reason: String| {
                trace.emit(|| format!("retry {}: {code}, giving up ({reason})", host()));
            };
            let after = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| retry_after(v, clock.now()));
            let wait = match after {
                Some(d) if d > policy.max_retry_after => {
                    give_up(format!(
                        "Retry-After {}s over the {}s cap",
                        d.as_secs(),
                        policy.max_retry_after.as_secs()
                    ));
                    return Ok(resp);
                }
                Some(d) => d,
                None => backoff(&policy, attempt, clock.jitter()),
            };
            if attempt >= policy.max_attempts {
                give_up(format!("{} attempts", policy.max_attempts));
                return Ok(resp);
            }
            if waited.saturating_add(wait) > policy.budget {
                give_up(format!("{}s wait budget spent", policy.budget.as_secs()));
                return Ok(resp);
            }
            drop(resp);
            self.cooldown().note(&key, clock.now() + wait);
            trace.emit(|| {
                format!(
                    "retry {}: {code}, attempt {}/{} in {:.1}s ({})",
                    host(),
                    attempt + 1,
                    policy.max_attempts,
                    wait.as_secs_f64(),
                    if after.is_some() {
                        "retry-after"
                    } else {
                        "backoff"
                    }
                )
            });
            clock.sleep(wait).await;
            waited += wait;
            attempt += 1;
        }
    }
}

/// `request` and its redirects. The client follows those that stay on the
/// origin; one that leaves it is a new request here, which has no header of
/// the old one but `Accept`, and no body, so no later hop, back to the first
/// origin included, can carry the credentials again (D761). The same-host
/// https upgrade keeps the caller's headers, but none that reqwest added
/// for an http proxy. All of them share the request's timeout.
async fn follow_all(
    client: &reqwest::Client,
    request: reqwest::Request,
) -> reqwest::Result<reqwest::Response> {
    let start = tokio::time::Instant::now();
    let url = request.url().clone();
    let timeout = request.timeout().copied();
    let mut headers = request.headers().clone();
    headers.remove(reqwest::header::CONTENT_TYPE); // no hop here has a body
    let method = match *request.method() {
        reqwest::Method::HEAD => reqwest::Method::HEAD,
        _ => reqwest::Method::GET,
    };
    let mut result = client.execute(request).await;
    while let Some(next) = HOPS.with(|hops| hops.borrow_mut().leave.take()) {
        // The answer that was not followed has the URL before `next`.
        if !(result.as_ref()).is_ok_and(|prev| same_host_upgrade(prev.url(), &next)) {
            let accept = headers.remove(reqwest::header::ACCEPT);
            headers.clear();
            headers.extend(accept.map(|accept| (reqwest::header::ACCEPT, accept)));
        }
        let mut request = reqwest::Request::new(method.clone(), next);
        *request.headers_mut() = headers.clone();
        *request.timeout_mut() = timeout.map(|t| t.saturating_sub(start.elapsed()));
        result = client.execute(request).await;
    }
    // The error names the request, not a hop's URL (it may be signed).
    result.map_err(|e| match e.url() {
        Some(_) => e.with_url(url),
        None => e,
    })
}

/// One attempt with its `http …` debug line (design §5). A transport
/// error's text has no URL (the returned error keeps it); when a followed
/// redirect failed, the line ends with ` (at {hop})`, the failing hop's
/// URL in the [`redact_url`] form (F3 review L2: its certificate, not the
/// request host's, was refused).
async fn execute(
    client: &reqwest::Client,
    request: reqwest::Request,
    trace: &Trace,
    http: &dyn Fn() -> String,
) -> reqwest::Result<reqwest::Response> {
    let sent = credentials(&request);
    let (result, hop) = HOPS
        .scope(RefCell::default(), async {
            let result = follow_all(client, request).await;
            (result, HOPS.with(RefCell::take).last)
        })
        .await;
    let resp = match result {
        Ok(resp) => resp,
        Err(e) => {
            let url = e.url().cloned();
            let e = e.without_url();
            trace.emit(|| {
                let at = hop
                    .as_ref()
                    .map(|hop| hide_echo(hop.as_str(), &redact_url(hop), &sent))
                    .map(|hop| format!(" (at {hop})"))
                    .unwrap_or_default();
                format!("{} -> error: {}{at}", http(), transport_error(&e))
            });
            return Err(match url {
                Some(url) => e.with_url(url),
                None => e,
            });
        }
    };
    trace.emit(|| {
        let status = resp.status().as_u16();
        let www = resp
            .headers()
            .get(reqwest::header::WWW_AUTHENTICATE)
            .map(|v| String::from_utf8_lossy(v.as_bytes()))
            // Cut after the check: a cut could split an echoed credential.
            .map(|v| sanitise_www(&hide_echo(&v, &redact_www(&v), &sent)));
        match www {
            Some(www) => format!("{} -> {status} www-authenticate: {www}", http()),
            None => format!("{} -> {status}", http()),
        }
    });
    Ok(resp)
}

/// `base64("user:password")` (standard alphabet, padding optional) ->
/// `(user, password)`, split at the first `:`; anything else -> `None`.
pub(crate) fn decode_basic_auth(b64: &str) -> Option<(String, String)> {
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

/// The credentials in `request` as its server could send them back: the
/// login without its scheme or padding, the password of a Basic login, and
/// the refresh token of a token request (D752).
fn credentials(request: &reqwest::Request) -> Vec<String> {
    let header = |name: &str| {
        let value = request.headers().get(name)?;
        Some(String::from_utf8_lossy(value.as_bytes()).into_owned())
    };
    let mut found = Vec::new();
    if let Some(login) = header("authorization") {
        let login = login.split_once(' ').map_or(&*login, |(_, login)| login);
        found.extend(decode_basic_auth(login).map(|(_, password)| password));
        found.push(login.trim_end_matches('=').to_string());
    }
    found.extend(
        ["private-token", "job-token"]
            .into_iter()
            .filter_map(header),
    );
    if let Some(form) = request.body().and_then(reqwest::Body::as_bytes) {
        let mut url = request.url().clone();
        url.set_query(Some(&String::from_utf8_lossy(form)));
        let tokens = url
            .query_pairs()
            .filter(|(name, _)| name == "refresh_token");
        found.extend(tokens.map(|(_, token)| token.into_owned()));
    }
    found
}

/// `shown`, the debug-line form of the server's `text`; `REDACTED` when
/// either repeats one of the credentials `sent` to it, `shown` also once
/// decoded: [`redact_url`] undoes encodings and drops tabs. As a whole: a gap
/// would show where a short password occurs.
fn hide_echo(text: &str, shown: &str, sent: &[String]) -> String {
    let decoded = form_decoded(shown);
    let echoes = |secret: &String| {
        !secret.is_empty()
            && [text, shown, &decoded]
                .iter()
                .any(|t| t.contains(secret.as_str()))
    };
    match sent.iter().any(echoes) {
        true => "REDACTED".to_string(),
        false => shown.to_string(),
    }
}

/// The names and values of `text` read as a query string, decoded.
fn form_decoded(text: &str) -> String {
    let mut url: reqwest::Url = "http://h/".parse().expect("a URL");
    url.set_query(Some(text));
    url.query_pairs()
        .flat_map(|(name, value)| [name, value])
        .collect::<Vec<_>>()
        .join("\n")
}

/// The debug-line form of a request URL (design §5): no userinfo, no
/// fragment, and every query value whose name is outside the allow-list
/// printed as `REDACTED` (names compared decoded).
pub(crate) fn redact_url(url: &reqwest::Url) -> String {
    const KEEP: [&str; 10] = [
        "service",
        "scope",
        "page_size",
        "page",
        "per_page",
        "n",
        "last",
        "search",
        "order_by",
        "sort",
    ];
    let mut out = url.clone();
    // Both fail only for URLs without a host, which have no userinfo.
    let _ = out.set_username("");
    let _ = out.set_password(None);
    out.set_fragment(None);
    if url.query().is_some() {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(name, value)| {
                let value = if KEEP.contains(&name.as_ref()) {
                    value.into_owned()
                } else {
                    "REDACTED".to_string()
                };
                (name.into_owned(), value)
            })
            .collect();
        if pairs.is_empty() {
            out.set_query(None);
        } else {
            out.query_pairs_mut().clear().extend_pairs(pairs);
        }
    }
    out.to_string()
}

/// A `WWW-Authenticate` value with every `realm` URL in the
/// [`redact_url`] form, so a query in the realm follows the same rule as
/// the token request's URL line. A realm that does not parse as a URL
/// loses everything after its `?`.
pub(crate) fn redact_www(www: &str) -> String {
    // Lowercased once: ASCII lowercasing keeps byte offsets, and every
    // search below starts where the previous one ended (linear).
    let lower = www.to_ascii_lowercase();
    let skip_ws = |i: usize| {
        i + www[i..]
            .find(|c: char| c != ' ' && c != '\t')
            .unwrap_or(www.len() - i)
    };
    let mut out = String::new();
    let mut copied = 0;
    let mut from = 0;
    while let Some(i) = lower[from..].find("realm") {
        let key_end = from + i + "realm".len();
        let eq = skip_ws(key_end);
        if !www[eq..].starts_with('=') {
            from = key_end;
            continue;
        }
        let start = skip_ws(eq + 1);
        let quoted = www[start..].starts_with('"');
        let value_start = start + usize::from(quoted);
        out.push_str(&www[copied..value_start]);
        let tail = &www[value_start..];
        let end = if quoted {
            tail.find('"')
        } else {
            tail.find(|c: char| c == ',' || c.is_whitespace())
        }
        .unwrap_or(tail.len());
        let realm = &tail[..end];
        match reqwest::Url::parse(realm) {
            Ok(url) => out.push_str(&redact_url(&url)),
            Err(_) => match realm.split_once('?') {
                Some((before, _)) => {
                    out.push_str(before);
                    out.push_str("?REDACTED");
                }
                None => out.push_str(realm),
            },
        }
        copied = value_start + end;
        from = copied;
    }
    out.push_str(&www[copied..]);
    out
}

/// A server's `WWW-Authenticate` value for a debug line: control,
/// bidi and invisible format characters as `?`, at most 512 bytes, cut on
/// a char boundary.
pub(crate) fn sanitise_www(www: &str) -> String {
    let mut out = String::new();
    for c in www.chars() {
        let c = if crate::term::is_unsafe(c) { '?' } else { c };
        if out.len() + c.len_utf8() > 512 {
            break;
        }
        out.push(c);
    }
    out
}

/// `{host}` of the retry and cooldown lines: the URL's host, with its port
/// when the URL names one.
fn host_label(url: &reqwest::Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    }
}

/// The cooldown key of a URL: `host:port`, the port being the scheme's
/// default when the URL names none.
fn origin_key(url: &reqwest::Url) -> String {
    format!(
        "{}:{}",
        url.host_str().unwrap_or_default(),
        url.port_or_known_default().unwrap_or_default()
    )
}

/// Per-`host:port` "not before" times after a scheduled 429/503 retry
/// (D64): every later send to that origin waits until then.
#[derive(Debug, Default)]
pub(crate) struct Cooldown(HashMap<String, SystemTime>);

impl Cooldown {
    /// Keep the later of the existing time and `until` for `key`.
    pub(crate) fn note(&mut self, key: &str, until: SystemTime) {
        let slot = self.0.entry(key.to_string()).or_insert(until);
        if *slot < until {
            *slot = until;
        }
    }

    /// Time left for `key` at `now`; 0 when past or absent.
    pub(crate) fn remaining(&self, key: &str, now: SystemTime) -> Duration {
        self.0
            .get(key)
            .and_then(|t| t.duration_since(now).ok())
            .unwrap_or(Duration::ZERO)
    }
}

/// The cooldown wait to take: `remaining`, cut to what is left of the
/// per-request budget (0 when spent).
pub(crate) fn cooldown_wait(remaining: Duration, waited: Duration, budget: Duration) -> Duration {
    remaining.min(budget.saturating_sub(waited))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> reqwest::Url {
        reqwest::Url::parse(s).unwrap()
    }

    /// D752: what a server could send back.
    #[test]
    fn credentials_of_a_request() {
        let client = reqwest::Client::new();
        let get = || client.get("https://h.example/");
        let form = "grant_type=refresh_token&service=s&refresh_token=r%2Bt";
        for (request, want) in [
            (get(), &[][..]),
            (get().header("accept", "a/b"), &[]),
            (get().basic_auth("me", Some("p:w")), &["p:w", "bWU6cDp3"]),
            (get().basic_auth("me", Some("pw")), &["pw", "bWU6cHc"]),
            (get().bearer_auth("tok.en"), &["tok.en"]),
            (get().header("PRIVATE-TOKEN", "glpat-1"), &["glpat-1"]),
            (get().header("JOB-TOKEN", "a b"), &["a b"]),
            (client.post("https://h.example/").body(form), &["r+t"]),
        ] {
            assert_eq!(credentials(&request.build().unwrap()), want);
        }
    }

    #[test]
    fn echoed_credentials_are_hidden() {
        let sent = ["pw".to_string(), String::new()];
        assert_eq!(hide_echo("a pw b", "shown", &sent), "REDACTED");
        assert_eq!(hide_echo("a p w b", "shown", &sent), "shown");
        assert_eq!(hide_echo("a pw b", "shown", &[]), "shown");

        // Our own printing undoes encodings, and drops a tab (D752).
        let sent = ["s3cr3t-pa55", "p@ss w", "bWU6cHc"].map(String::from);
        for realm in [
            "https://h/t?service=%733cr3t-pa55",
            "https://h/t?service=p%40ss%20%77",
            "https://h/t?service=bWU6\tcHc",
        ] {
            let www = format!("Bearer realm=\"{realm}\"");
            assert_eq!(
                hide_echo(&www, &redact_www(&www), &sent),
                "REDACTED",
                "{www:?}"
            );
            let hop = redact_url(&u(realm));
            assert_eq!(hide_echo(realm, &hop, &sent), "REDACTED", "{realm:?}");
        }
    }

    /// O5/D111: the request carries the configured timeout.
    #[test]
    fn send_applies_the_configured_timeout() {
        let cfg = NetConfig {
            timeout: Duration::from_secs(7),
            ..NetConfig::default()
        };
        let req = reqwest::Request::new(reqwest::Method::GET, u("https://h.example/"));
        assert_eq!(
            with_timeout(&cfg, req).timeout(),
            Some(&Duration::from_secs(7))
        );
    }

    #[test]
    fn same_origin_table() {
        let rows = [
            ("https://h/a", "https://h/b", true),
            ("https://h", "https://h:443/x", true),
            ("http://h", "http://h:80/x", true),
            ("http://h:5000", "https://h:5000", false),
            ("https://h:5000", "https://h:5001", false),
            ("https://h", "https://g", false),
            ("https://h:443", "https://h:8443", false),
        ];
        for (a, b, want) in rows {
            assert_eq!(same_origin(&u(a), &u(b)), want, "{a} vs {b}");
        }
    }

    #[test]
    fn redirect_decision_table() {
        use Redirects::{Registry, SameOrigin, Token};
        let a = "https://a:5000/v2/x";
        let a2 = "https://a:5000/other";
        let b = "https://b/v2/x";
        let rows: [(Redirects, &str, &str, u16, usize, bool); 33] = [
            (Registry, a, a2, 307, 1, true),
            (Registry, a, a2, 308, 1, true),
            (Registry, a, b, 301, 1, true),
            (Registry, a, b, 302, 1, true),
            (Registry, a, b, 303, 1, true),
            (Registry, a, b, 307, 1, true),
            (Registry, a, b, 308, 1, true),
            (Token, a, a2, 307, 1, true),
            (Token, a, a2, 308, 1, true),
            (Token, a, b, 301, 1, true),
            (Token, a, b, 302, 1, true),
            (Token, a, b, 303, 1, true),
            (Token, a, b, 307, 1, false),
            (Token, a, b, 308, 1, false),
            (Token, "https://h/x", "http://h/x", 302, 1, false),
            (Registry, "https://h/x", "http://g/x", 307, 1, false),
            (
                Registry,
                "https://h:5000/x",
                "http://h:5000/x",
                302,
                1,
                false,
            ),
            (Registry, "https://h/x", "http://h/x", 301, 1, false),
            (SameOrigin, a, a2, 302, 1, true),
            (SameOrigin, a, a2, 307, 1, true),
            (SameOrigin, a, b, 301, 1, false),
            (SameOrigin, a, b, 302, 1, false),
            (Registry, a, a2, 302, 10, true),
            (Registry, a, a2, 302, 11, false),
            (SameOrigin, a, a2, 302, 11, false),
            (Token, a, a2, 302, 11, false),
            (SameOrigin, "http://g/x", "https://g/x", 301, 1, true),
            (
                SameOrigin,
                "http://g:8080/x",
                "https://g:8080/x",
                307,
                1,
                true,
            ),
            (SameOrigin, "http://g/x", "https://h/x", 301, 1, false),
            (SameOrigin, "http://g/x", "https://g:8443/x", 301, 1, false),
            (SameOrigin, "http://g:8080/x", "https://g/x", 301, 1, false),
            (Token, "http://g/x", "https://g/x", 307, 1, false),
            (Registry, a, b, 302, 10, true),
        ];
        for (kind, prev, next, status, hops, want) in rows {
            let follows = |kind| follow(kind, &u(prev), &u(next), status, hops);
            assert_eq!(
                follows(kind),
                want,
                "{kind:?} {prev} -> {next} {status} hops {hops}"
            );
            // D739: one rule for both.
            assert_eq!(follows(Registry), follows(Redirects::HelmRepo));
        }
    }

    #[test]
    fn refusal_table() {
        use Redirects::{Registry, SameOrigin, Token};
        let rows: [(Redirects, &str, &str, u16, Option<&str>); 7] = [
            (
                Registry,
                "https://a/x",
                "http://a/y",
                302,
                Some("redirect to http://a refused (https to http)"),
            ),
            (
                Token,
                "https://a/x",
                "https://u:p@b:8443/t?secret=1#f",
                307,
                Some("redirect to https://b:8443 refused (credentials stay on their origin)"),
            ),
            (
                SameOrigin,
                "https://a/x",
                "https://b/x",
                302,
                Some("redirect to https://b refused (credentials stay on their origin)"),
            ),
            (
                SameOrigin,
                "https://a:5000/x",
                "/y?token=SECRET",
                301,
                Some("redirect to https://a:5000 refused (more than 10 redirects)"),
            ),
            (Registry, "https://a/x", "https://b/y", 200, None),
            (Registry, "https://a/x", "https://b/y", 300, None),
            (Registry, "https://a/x", "http://[::1", 302, None),
        ];
        for (kind, from, location, status, want) in rows {
            assert_eq!(
                refusal(kind, &u(from), location, status).as_deref(),
                want,
                "{kind:?} {from} -> {location} {status}"
            );
        }
    }

    #[test]
    fn redact_url_table() {
        let rows = [
            ("https://u:p@h/x", "https://h/x"),
            (
                "https://h/token?service=a&scope=b",
                "https://h/token?service=a&scope=b",
            ),
            (
                "https://h/t?token=x&page=2",
                "https://h/t?token=REDACTED&page=2",
            ),
            ("https://h/x#frag", "https://h/x"),
            ("http://[::1]:5000/v2/", "http://[::1]:5000/v2/"),
            ("https://h/t?to%6Ben=x", "https://h/t?token=REDACTED"),
            (
                "https://h/t?n=1000&last=z&per_page=5&page_size=9&search=m",
                "https://h/t?n=1000&last=z&per_page=5&page_size=9&search=m",
            ),
            // Review N2: the GitLab tag list's query reads as sent.
            (
                "https://h/t?order_by=version&sort=desc&per_page=100&page=2",
                "https://h/t?order_by=version&sort=desc&per_page=100&page=2",
            ),
            (
                "https://h/t?access_token=a&refresh_token=b&account=c",
                "https://h/t?access_token=REDACTED&refresh_token=REDACTED&account=REDACTED",
            ),
            (
                "https://h/t?scope=repository%3Alibrary%2Falpine%3Apull",
                "https://h/t?scope=repository%3Alibrary%2Falpine%3Apull",
            ),
        ];
        for (url, want) in rows {
            assert_eq!(redact_url(&u(url)), want, "{url}");
        }
    }

    /// Review M3 addendum: `realm = "…"` (RFC 9110 allows whitespace
    /// around `=`) is redacted too.
    #[test]
    fn www_realm_with_spaces_redacted() {
        let rows = [
            (
                r#"Bearer realm = "https://a/t?account=x",service="s""#,
                r#"Bearer realm = "https://a/t?account=REDACTED",service="s""#,
            ),
            (
                "Bearer Realm\t=https://a/t?token=x",
                "Bearer Realm\t=https://a/t?token=REDACTED",
            ),
            (r#"Bearer realmx="y""#, r#"Bearer realmx="y""#),
        ];
        for (www, want) in rows {
            assert_eq!(redact_www(www), want, "{www}");
        }
    }

    /// Review M3 addendum: one pass over the header, so a hostile
    /// `realm=,realm=,…` of hyper's buffer size costs no quadratic copying.
    #[test]
    fn redact_www_is_linear() {
        let www = format!("Bearer {}", "realm=,".repeat(60_000));
        let start = std::time::Instant::now();
        assert_eq!(redact_www(&www), www);
        let elapsed = start.elapsed();
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }

    #[test]
    fn www_realm_redacted() {
        let rows = [
            (
                r#"Bearer realm="https://a/token?account=x&service=s",service="s",scope="y""#,
                r#"Bearer realm="https://a/token?account=REDACTED&service=s",service="s",scope="y""#,
            ),
            (
                r#"Bearer realm="https://a/token",service="s""#,
                r#"Bearer realm="https://a/token",service="s""#,
            ),
            (r#"Basic realm="x""#, r#"Basic realm="x""#),
            (
                r#"Bearer REALM="https://u:p@a/t?token=x#f""#,
                r#"Bearer REALM="https://a/t?token=REDACTED""#,
            ),
            (
                "Bearer realm=https://a/t?token=x,service=s",
                "Bearer realm=https://a/t?token=REDACTED,service=s",
            ),
            (
                r#"Bearer realm="not a url?token=x", Basic realm="b?c""#,
                r#"Bearer realm="not a url?REDACTED", Basic realm="b?REDACTED""#,
            ),
            (
                r#"Bearer realm="https://a/t?x"#,
                r#"Bearer realm="https://a/t?x=REDACTED"#,
            ),
        ];
        for (www, want) in rows {
            assert_eq!(redact_www(www), want, "{www}");
        }
    }

    /// Review M3 N4: bidi and other invisible format characters of the
    /// server's text never reach the terminal.
    #[test]
    fn www_bidi_sanitised() {
        assert_eq!(
            sanitise_www("a\u{202E}b\u{2066}c\u{200F}d\u{FEFF}e\u{061C}f\u{2069}g\u{200B}h"),
            "a?b?c?d?e?f?g?h"
        );
        assert_eq!(sanitise_www("é ü ✓"), "é ü ✓");
    }

    #[test]
    fn www_sanitised() {
        assert_eq!(sanitise_www("Bearer a\r\nb"), "Bearer a??b");
        assert_eq!(sanitise_www("x\u{7f}\ty"), "x??y");
        for input in ["é".repeat(600), format!("x{}", "é".repeat(600))] {
            let out = sanitise_www(&input);
            assert!(out.len() <= 512 && out.len() >= 510, "{}", out.len());
            assert!(input.starts_with(&out));
        }
    }

    #[test]
    fn realm_allowed_table() {
        let rows = [
            ("https://r/v2/x", "https://auth/token", true),
            ("https://r/v2/x", "http://auth/token", false),
            ("https://r:5000/v2/x", "http://r:5000/token", false),
            ("http://r/v2/x", "http://auth/token", true),
            ("http://r/v2/x", "https://auth/token", true),
            ("https://r/v2/x", "not a url", true),
        ];
        for (request, realm, want) in rows {
            assert_eq!(
                realm_allowed(&u(request), realm),
                want,
                "{request} / {realm}"
            );
        }
    }

    fn client(kind: Redirects) -> Result<reqwest::Client, String> {
        super::client(kind, &Tls::bundled().unwrap())
    }

    #[test]
    fn client_builds() {
        assert!(client(Redirects::Registry).is_ok());
        assert!(client(Redirects::SameOrigin).is_ok());
        assert!(client(Redirects::Token).is_ok());
        assert!(client(Redirects::Never).is_ok());
        assert!(client(Redirects::HelmRepo).is_ok());
    }

    /// VD76: a remote-read client follows nothing, not even a same-origin
    /// hop or the same-host https upgrade.
    #[test]
    fn never_follows() {
        let a = "https://a:5000/api/v4/projects/g%2Fa";
        for (prev, next) in [
            (a, "https://a:5000/api/v4/projects/other%2Fa"),
            (a, a),
            (a, "https://b/x"),
            ("http://a/x", "https://a/x"),
        ] {
            for status in [301, 302, 303, 307, 308] {
                assert!(
                    !follow(Redirects::Never, &u(prev), &u(next), status, 1),
                    "{prev} -> {next} {status}"
                );
            }
        }
    }

    /// N1: like reqwest's default `Limit(10)`, 10 redirects are followed
    /// and the 11th is not.
    #[tokio::test]
    async fn follows_ten_redirects_not_eleven() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let a = MockServer::start().await;
        for i in 0..11 {
            Mock::given(method("GET"))
                .and(path(format!("/r{i}")))
                .respond_with(
                    ResponseTemplate::new(302).insert_header("location", format!("/r{}", i + 1)),
                )
                .mount(&a)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/r11"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&a)
            .await;
        let c = client(Redirects::Registry).unwrap();
        let ten = c.get(format!("{}/r1", a.uri())).send().await.unwrap();
        assert_eq!(ten.status(), 200);
        let eleven = c.get(format!("{}/r0", a.uri())).send().await.unwrap();
        assert_eq!(eleven.status(), 302);
    }

    /// L1: a followed redirect sends no `Referer` (the previous URL with
    /// its query) to the next origin.
    #[tokio::test]
    async fn no_referer_on_redirect() {
        use wiremock::matchers::{header_exists, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let a = MockServer::start().await;
        let b = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/x"))
            .respond_with(
                ResponseTemplate::new(302).insert_header("location", format!("{}/y", b.uri())),
            )
            .mount(&a)
            .await;
        Mock::given(header_exists("referer"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&b)
            .await;
        Mock::given(method("GET"))
            .and(path("/y"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&b)
            .await;
        let c = client(Redirects::Registry).unwrap();
        let resp = Net::default()
            .send(c.get(format!("{}/x?n=1000&last=z", a.uri())))
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
    }

    /// `/r{i}` on `servers[i % 2]` redirects to `/r{i + 1}` on the other
    /// server, up to `/r11`, which answers 200.
    async fn ping_pong(servers: &[wiremock::MockServer; 2], delay: Duration) {
        use wiremock::matchers::path;
        use wiremock::{Mock, ResponseTemplate};
        for i in 0..12 {
            let answer = if i == 11 {
                ResponseTemplate::new(200)
            } else {
                ResponseTemplate::new(302).insert_header(
                    "location",
                    format!("{}/r{}", servers[(i + 1) % 2].uri(), i + 1),
                )
            };
            Mock::given(path(format!("/r{i}")))
                .respond_with(answer.set_delay(delay))
                .mount(&servers[i % 2])
                .await;
        }
    }

    async fn two_servers() -> [wiremock::MockServer; 2] {
        [
            wiremock::MockServer::start().await,
            wiremock::MockServer::start().await,
        ]
    }

    /// D761: the limit of 10 counts every hop of a chain that changes the
    /// origin each time.
    #[tokio::test]
    async fn ten_redirects_across_origins_not_eleven() {
        let s = two_servers().await;
        ping_pong(&s, Duration::ZERO).await;
        let c = client(Redirects::Registry).unwrap();
        let net = Net::default();
        let ten = net.send(c.get(format!("{}/r1", s[1].uri()))).await.unwrap();
        assert_eq!(ten.status(), 200);
        let eleven = net.send(c.get(format!("{}/r0", s[0].uri()))).await.unwrap();
        assert_eq!(eleven.status(), 302);
        assert_eq!(eleven.url().path(), "/r10");
        assert!(
            refused_redirect(Redirects::Registry, &eleven)
                .ends_with("refused (more than 10 redirects)")
        );
    }

    /// D761, D111: one timeout covers the whole chain, not each hop.
    #[tokio::test]
    async fn one_timeout_for_a_chain_across_origins() {
        let s = two_servers().await;
        ping_pong(&s, Duration::from_millis(200)).await;
        let c = client(Redirects::Registry).unwrap();
        let net = Net::new(NetConfig {
            timeout: Duration::from_millis(1000),
            ..NetConfig::default()
        });
        let got = net.send(c.get(format!("{}/r1", s[1].uri()))).await;
        assert!(got.is_err_and(|e| e.is_timeout()));
    }

    /// D761: a failed hop on another origin is reported under the request
    /// URL; the target (it may be a signed URL) is not in the error.
    #[tokio::test]
    async fn failed_hop_keeps_the_request_url() {
        use wiremock::matchers::any;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let a = MockServer::start().await;
        Mock::given(any())
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", "http://127.0.0.1:1/blob?sig=SECRET-VALUE"),
            )
            .mount(&a)
            .await;
        let c = client(Redirects::Registry).unwrap();
        let url = format!("{}/x", a.uri());
        let e = Net::default().send(c.get(&url)).await.unwrap_err();
        assert_eq!(e.url().map(|u| u.as_str()), Some(url.as_str()));
        assert!(!transport_error(&e).contains("SECRET"));
    }

    /// D761: a request sent without [`Net::send`] never leaves its origin:
    /// nothing would drop its credentials for good.
    #[tokio::test]
    async fn client_alone_never_leaves_the_origin() {
        let s = two_servers().await;
        ping_pong(&s, Duration::ZERO).await;
        for kind in [Redirects::Registry, Redirects::Token] {
            let c = client(kind).unwrap();
            let resp = c.get(format!("{}/r1", s[1].uri())).send().await.unwrap();
            assert_eq!((resp.status().as_u16(), resp.url().path()), (302, "/r1"));
        }
        assert!(s[0].received_requests().await.unwrap().is_empty());
    }

    /// H2/H1: the token client never re-sends a body (M4b's refresh-token
    /// form) across origins on a 307.
    #[tokio::test]
    async fn token_client_refuses_cross_origin_307_post() {
        use wiremock::matchers::{any, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let a = MockServer::start().await;
        let b = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&b)
            .await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(
                ResponseTemplate::new(307).insert_header("location", format!("{}/token", b.uri())),
            )
            .mount(&a)
            .await;
        let resp = client(Redirects::Token)
            .unwrap()
            .post(format!("{}/token", a.uri()))
            .body("refresh_token=SECRET-VALUE")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 307);
    }

    #[test]
    fn tls_why_table() {
        use rustls::CertificateError as C;
        let rows = [
            (C::UnknownIssuer, "unknown certificate issuer"),
            (C::NotValidForName, "certificate not valid for this host"),
            (C::Expired, "certificate expired"),
            (C::NotValidYet, "certificate not valid yet"),
            // No CRLs are configured: never produced, so no own words.
            (C::Revoked, "invalid certificate"),
            (C::BadSignature, "invalid certificate"),
        ];
        for (c, want) in rows {
            let e = rustls::Error::InvalidCertificate(c);
            assert_eq!(tls_why(&e), want, "{e:?}");
            // As hyper hands it over: inside nested io::Errors.
            let io = std::io::Error::other(std::io::Error::new(std::io::ErrorKind::InvalidData, e));
            assert_eq!(tls_cause(&io), Some(want));
        }
        assert_eq!(
            tls_why(&rustls::Error::HandshakeNotComplete),
            "handshake failed"
        );
        assert_eq!(tls_cause(&std::io::Error::other("refused")), None);
    }

    #[test]
    fn cooldown_keeps_max_and_counts_down() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let s = Duration::from_secs;
        let mut c = Cooldown::default();
        c.note("h:443", t + s(5));
        c.note("h:443", t + s(3));
        assert_eq!(c.remaining("h:443", t), s(5));
        assert_eq!(c.remaining("h:443", t + s(2)), s(3));
        assert_eq!(c.remaining("h:443", t + s(5)), Duration::ZERO);
        assert_eq!(c.remaining("h:443", t + s(9)), Duration::ZERO);
        assert_eq!(c.remaining("other:443", t), Duration::ZERO);
    }

    #[test]
    fn cooldown_wait_capped_by_budget() {
        let s = Duration::from_secs;
        assert_eq!(cooldown_wait(s(5), s(58), s(60)), s(2));
        assert_eq!(cooldown_wait(s(5), s(0), s(60)), s(5));
        assert_eq!(cooldown_wait(s(5), s(60), s(60)), Duration::ZERO);
        assert_eq!(cooldown_wait(s(5), s(61), s(60)), Duration::ZERO);
    }
}

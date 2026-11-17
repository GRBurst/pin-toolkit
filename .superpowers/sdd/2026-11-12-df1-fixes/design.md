# DF1 fix batch 1: design

Input: `brief.md` (owner decisions, main's calls 1–8), main's answers to the backbrief, the
owner's credential-tier rule (2026-11-12), and `plan-review.md` (approve-with-fixes). Every review
finding (H1–H5, M1–M7, L1–L12, N1–N6) is folded in; §13 maps each one to its section and task, and
names the one part that is skipped. Main's decisions on the review: every H and M fix as the reviewer
proposed; H1 identitytoken first; H2 one shared client builder with a redirect policy, in its own
milestone at the start of lane C; H3 `env_clear` plus a minimal env and a safe cwd; H4 `recv_timeout`,
never join the reader, kill the child; M6 split M3a and M4a; M7 `reqwest::Url`.
Base: branch `fix-docker-auth` 34683b0 (c0a5a81 adds the config.json `auth` field, plus the 0.1.1
bump). Plan: `docs/plans/df1-fixes-1.md`.

Notation: `S` is the spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`. "Debug line" means one
line on stderr, prefixed `pin-toolkit: debug: ` (§5), emitted only when debug is on.

Global rules for every item:
- stdout is unchanged: report text, JSON v1 and insta snapshots. A snapshot changes only where the
  change is the point, and no item below needs one.
- Exit codes are unchanged. The new usage errors (bad flag combination, bad config value, bad image
  path) use the existing `2` (usage/config error).
- Unknown config keys are still denied. Every new key goes into README "Configuration" and S§7.1.
- pin-core reads no process environment. Every variable reaches it through `ResolverEnv::from_vars(&p.env, …)`.
  The existing test-support readers `Creds::load_from` and `ResolverEnv::from_process` keep their
  meaning. A credential-helper child gets `env_clear()` plus an allow-listed environment taken from
  `Process.env`, never the inherited process environment (§6.5).
- No new crates, no new direct dependencies and no new Cargo.lock entries. The one new feature is tokio
  `time` on pin-core's tokio dependency (tokio 1.54.1 is already in the lock). `tokio::process` is not
  used, because it would add `signal-hook-registry` to the lock. `libc` is not added, so there is no
  process-group kill (D72).
- Credentials stay on their origin (D71, §3a): no secret-bearing request is re-sent to another origin,
  and nothing secret goes over http when the request was https.

---

## 1. Walk scope: the current directory by default, `--repo-root` (D62)

**Behaviour.** Without PATHS, a run walks the **current directory** (cwd), not the git root.
- `--repo-root` (CLI only, global flag): without PATHS, walk the git root (today's behaviour).
- Unchanged:
  - `.pin-toolkit.toml` is found at the git root.
  - `files` globs and `ignore` patterns match `Input.rel`, the path relative to the git root.
  - Display paths stay **relative to the cwd** (S§6.3 as built, clickable from where you stand).
    The owner's option text said "display relative to git root". Main overruled that, and the README
    and spec state it explicitly.
- With no git repo, root = cwd, so the default and `--repo-root` are the same.
- Walking from inside a git-ignored directory lists its files: the `ignore` crate does not apply a
  parent's rule to the walk's own start directory (spike `.tmp/df1fix-spike`). This is documented as
  "you asked from here". Anchored parent rules for deeper paths still apply (spike).
- `--repo-root` together with PATHS: `pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)`, exit 2.
- `config show` and `plugins` ignore `--repo-root`, because they do no walk.

**Code shape.**
```rust
// walk.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkOpts { pub from_root: bool, pub gitignore: bool }
impl Default for WalkOpts { fn default() -> Self { Self { from_root: false, gitignore: true } } }
pub fn inputs(cwd: &Path, root: &Path, paths: &[PathBuf], opts: WalkOpts) -> Inputs
fn inputs_with(cwd, root, paths, opts, exists) -> Inputs
//   if paths.is_empty() { all.extend(walked(if opts.from_root { &root } else { &cwd })); }
fn walk(dir: &Path, gitignore: bool) -> (Vec<PathBuf>, Vec<WalkIssue>)
```
`cli.rs`: `Opts.repo_root: bool` (`#[arg(long, global = true)]`, help: "Walk from the git root instead
of the current directory (no PATHS)"). `lib.rs::run_mode` raises the usage error before
`walk::inputs` and passes `WalkOpts { from_root: cli.opts.repo_root, gitignore: eff.gitignore }`.

**Existing tests.** `walk::tests::display_relative_to_cwd` walks from `ci/` and expects the whole
tree. It gets `WalkOpts { from_root: true, .. }`, so its assertions are kept: it now pins
`--repo-root`. All other `inputs(...)` callers pass `WalkOpts::default()`, and cwd = root there, so
they behave the same. The toolkit test `subdir_run_walks_only_the_subdir` is a guard: it is green as
soon as lib.rs passes `WalkOpts::default()` (L2), and its planted violation (`from_root: true` always)
is its red.

## 2. `.gitignore` opt-out (D63)

**Schema.** A new `[walk]` table, allowed in the **global and the repo** file:
```toml
[walk]
gitignore = false   # default true: honour .gitignore, .git/info/exclude and git's global excludes
```
- Env: `PIN_TOOLKIT_GITIGNORE=true|false` (the existing `env::boolean` parser).
- CLI: `--no-gitignore`, presence-only, sets `false`. There is no positive twin (T-D8). The env can
  turn it back on over a repo `false`.
- Precedence: the existing layers, global < repo < env < cli.
- Effect: `WalkBuilder::git_ignore(g).git_global(g).git_exclude(g)`. `.ignore` files stay honoured
  (`.ignore(true)`, the escape hatch). `hidden(false)` and skipping `.git/` are unchanged. The flag
  applies to the default walk and to explicit directory PATHS. An explicit file is never filtered
  (unchanged).
- `config show`: a new line `walk.gitignore = true  # default`, next to `concurrency`. With
  `--origin`, the existing origin comments apply; `pin-toolkit --no-gitignore config show --origin`
  prints `walk.gitignore = false  # cli` (test `config_show_origin_walk_gitignore`, L3).
- Layer and Effective:
  - `Layer.gitignore: Option<bool>` and `Effective.gitignore: bool` (default `true`).
  - `GlobalFile.walk` and `RepoFile.walk` are `Option<WalkTable>` with `#[serde(deny_unknown_fields)] struct WalkTable { gitignore: Option<bool> }`.
  - `GLOBAL_ONLY` is unchanged.
- HM module: `settings.walk.gitignore` passes through, because `settings` is freeform and the binary
  validates it. Update the doc text in `nix/hm-module.nix` (the accepted keys are `json`,
  `concurrency`, `walk`, `[hosts]`; the example uses `concurrency = 4`).
- README global-file key lists (L4): README:87 becomes "It takes `json`, `concurrency`, `walk` and
  `[hosts]` only;", and README:474-476 names the `[walk]` and `[hosts]` tables.
- Errors: the existing typed-TOML and env messages, e.g. the env path's existing text for bad booleans.

## 3. Concurrency 4, retry on 429/503 (D64)

`DEFAULT_CONCURRENCY = 4`. This changes the doc texts and exact-text tests that pin 8 (L4):
`config/mod.rs:594`, `show.rs:279,571`, `tests/cli.rs:173`, `tests/config_layers.rs:424,480,532,533,534`,
the `cli.rs` doc comment, README :225 and :481, and the `nix/hm-module.nix` example. The change is
the point.

**Retry policy.** It lives in pin-core and applies to every registry, token, Hub-API and GitLab request.
| knob | value |
|---|---|
| retried statuses | 429, 503 (nothing else, and no transport errors: S§14.1) |
| max attempts | 4 (1 + 3 retries) |
| `Retry-After` | delta-seconds or IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`, parsed by hand); a past date counts as 0; unparseable counts as absent; a delta-seconds value that overflows `u64` counts as `Duration::MAX`, i.e. over the cap (L5) |
| `Retry-After` cap | 30 s; a longer value **gives up at once** (Docker Hub's hourly limit), and the final response is returned |
| backoff without `Retry-After` | b_n = min(8 s, 1 s·2^(n−1)), wait = b_n/2 + j·b_n/2, j ∈ [0,1) from `Clock::jitter` |
| per-request wait budget | 60 s; it counts retry waits **and** cooldown waits. A retry wait that would exceed it gives up; a cooldown wait is cut to the remaining budget (L5) |
| per-host cooldown | when a retry is scheduled after a 429/503 from `host:port` (port = `port_or_known_default`, L5), `not_before[host:port] = max(existing, now + w)`; every later send to that `host:port` first waits until `not_before`. Shared through `Arc`, so `auth.docker.io` is separate from `registry-1.docker.io`. A give-up sets no cooldown |

After the last attempt, the **final response goes back to the existing status handling**. So the user
sees exactly today's error texts:
- `gitlab api: rate limited (429), retry later`
- `hub api: 429 Too Many Requests at …`
- `429 Too Many Requests at /v2/…`
- `token endpoint returned 429 … at …`

The only addition is one debug line per retry, give-up and cooldown wait (main's call).

Worst case per request: 3 retry waits within the 60 s budget plus 4 × the 30 s client timeout. A
"give up for the rest of the run after a host's first give-up" rule (L5, "consider") is not adopted;
the README Rate limits section states the worst case and the `--concurrency` hint, and S§14.1 keeps
the idea.

**Code shape.**
```rust
// pin-core/src/net.rs: always compiled (std + tokio time); holds no reqwest types
#[cfg(any(feature = "oci", feature = "gitlab"))] pub(crate) mod http;   // created in M3r
pub trait Clock: Send + Sync {
    fn now(&self) -> std::time::SystemTime;
    fn sleep(&self, d: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>>;
    fn jitter(&self) -> f64; // [0,1)
}
pub struct SystemClock; // tokio::time::sleep; jitter = (h >> 11) as f64 / (1u64 << 53) as f64, h = RandomState-hashed counter (N: never 1.0)
#[cfg(any(test, feature = "test-support"))]
pub struct FakeClock { now: Mutex<SystemTime>, slept: Mutex<Vec<Duration>> } // sleep: records d, advances now, returns ready; jitter() = 0.0
#[cfg(any(test, feature = "test-support"))]
impl FakeClock { pub fn new(now: SystemTime) -> Arc<Self>; pub fn set_now(&self, t: SystemTime); pub fn slept(&self) -> Vec<Duration> }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy { pub max_attempts: u32, pub max_retry_after: Duration, pub budget: Duration, pub base: Duration, pub cap: Duration }
impl Default for RetryPolicy { /* 4, 30s, 60s, 1s, 8s */ }
#[derive(Clone)]
pub struct NetConfig { pub trace: Trace, pub retry: RetryPolicy, pub clock: Arc<dyn Clock> }
impl Default for NetConfig { /* by hand (N1): Trace::default(), RetryPolicy::default(), Arc::new(SystemClock) */ }
impl fmt::Debug for NetConfig { /* by hand: `NetConfig { trace: Trace(on|off), retry: .. }` */ }
pub fn retry_after(value: &str, now: SystemTime) -> Option<Duration>   // pure, unit-tested
pub fn backoff(policy: &RetryPolicy, retry_no: u32, jitter: f64) -> Duration // pure

// pin-core/src/net/http.rs: #[cfg(any(feature = "oci", feature = "gitlab"))]
// §3a: Redirects, same_origin, follow, client, realm_allowed
pub(crate) struct Cooldown(HashMap<String /* host:port */, SystemTime>);
impl Cooldown {
    pub(crate) fn note(&mut self, key: &str, until: SystemTime);            // keeps max(existing, until)
    pub(crate) fn remaining(&self, key: &str, now: SystemTime) -> Duration; // 0 when past or absent
}
pub(crate) fn cooldown_wait(remaining: Duration, waited: Duration, budget: Duration) -> Duration; // min(remaining, budget − waited), 0 when spent
#[derive(Clone, Default)]
pub(crate) struct Net { cfg: NetConfig, cooldown: Arc<std::sync::Mutex<Cooldown>> }
impl Net {
    pub(crate) fn new(cfg: NetConfig) -> Self;
    pub(crate) fn trace(&self) -> &Trace;
    /// Send with debug lines and the retry policy. Returns the final response (any status) or the transport error.
    pub(crate) async fn send(&self, req: reqwest::RequestBuilder) -> reqwest::Result<reqwest::Response>;
}
// §5: redact_url, sanitise_www
```
Algorithm of `Net::send` (attempt a = 1…; `key` = `host:port` of the request URL; `waited` = 0):
1. `let (client, request) = req.build_split(); let request = request?;`
2. Cooldown: `w = cooldown_wait(cooldown.lock().remaining(key, now), waited, budget)`; the guard is
   dropped here. If w > 0: debug cooldown line, `clock.sleep(w).await`, `waited += w`.
3. `client.execute(request.try_clone().expect("buffered body"))`. A transport error emits a debug
   line with `e.without_url()` and is returned.
4. Emit the HTTP debug line (§5).
5. Statuses other than 429/503 are returned.
6. Compute w: `Retry-After` > cap → debug "giving up" and return the response. `Retry-After` ≤ cap → w = that value. Otherwise w = backoff(a).
7. If a = max, or `waited + w > budget` → debug "giving up" and return the response.
8. `cooldown.lock().note(key, now + w)` (guard dropped at once), debug retry line,
   `clock.sleep(w).await`, `waited += w`, a += 1, back to 2.

No `std::sync::MutexGuard` is ever held across `.await` (L9): on the current-thread runtime that
deadlocks. clippy `await_holding_lock` (in the gate's `-D warnings`) checks it.

Every `.send()` in `oci/registry.rs` (digest HEAD, get_authed, Basic retry, retry_request,
tag_timestamps, list_tags, fetch_token) and `gitlab.rs::get_text` becomes `self.net.send(req)`.
Errors keep their wording: `.map_err(|e| RegError::Network(e.to_string()))`.

Wiring:
- `RegistryClient` and `GitLabClient` each get a field `net: Net` (default) and a method
  `pub fn with_net(self, cfg: NetConfig) -> Self`.
- `ResolverEnv` gets `pub net: NetConfig` (Default, so the `..Default::default()` literals still compile).
- `Ctx::oci()` and `Ctx::gitlab()` call `.with_net(self.env.net.clone())`.
- `RegistryClient::tag_timestamps` doc: the "No retry on 429" sentence is replaced.
- pin-core `Cargo.toml`: `tokio = { workspace = true, features = ["sync", "time"] }`.
- The toolkit runtime already uses `enable_all()`, and feature unification turns the time driver on.

**Existing tests.**
- `hub_api.rs::hub_429_error` (`retry-after: 60`) stays **unchanged**: 60 > 30, so it gives up at once
  and never sleeps. This doubles as the "too-long Retry-After" check.
- `gitlab_client.rs::http_429_unresolved` (no Retry-After) would sleep 0.5 + 1 + 2 s for real. It gets
  `.with_net(NetConfig { clock: FakeClock::new(UNIX_EPOCH), ..Default::default() })`, and its
  assertion is unchanged. This is the stated reason for touching it.

**New tests (no real sleep).** Each wiremock test asserts `FakeClock::slept()` and the request count
(`.expect(n)`), and finishes in under 1 s (`Instant` guard):
- pure units: `retry_after_parses` (seconds, date, past date, garbage, negative, empty, overflow → MAX),
  `backoff_is_bounded` (j=0 and j→1 bounds, cap), `fake_clock_records_and_advances` (incl. `set_now`),
  `system_jitter_in_unit_interval`, `trace_collects_in_order`, `net_config_default_and_debug`,
  `cooldown_keeps_max_and_counts_down`, `cooldown_wait_capped_by_budget`.
- `retry_429_then_200_registry`: digest succeeds, `slept == [0.5s]`.
- `retry_after_seconds_honoured`: `slept == [2s]`.
- `retry_after_http_date_honoured`: FakeClock now = T, header T+3s, so `slept == [3s]`.
- `retry_after_over_cap_gives_up_at_once`: 1 request, `slept == []`, error text unchanged.
- `retry_503_then_200`.
- `gives_up_after_4_attempts_with_existing_text`: 4 requests, `slept == [0.5,1,2]`, error `== "network error: 429 Too Many Requests at /v2/…"`, the existing format.
- `budget_caps_total_wait`: with `RetryPolicy { budget: 2s, .. }` there are 3 requests, `slept == [0.5,1]`.
- `token_endpoint_retry_429`, `hub_api_retry_429_then_200`, `basic_challenge_retry_429`,
  `list_tags_retry_429` (guard: list_tags already sends through get_authed), `gitlab_retry_429_then_200`.
- `cooldown_shared_per_host` (H5), **sequential**, so it is deterministic: FakeClock at T; request A
  to host H gets 429 + `Retry-After: 5` once, then 200 → `slept == [5s]`; `set_now(T)`; request B to H
  → `slept == [5s, 5s]` (the cooldown wait); request C to a second MockServer (another port) → no new
  wait. Planted "skip the cooldown check" → `slept == [5s]` → red. The concurrent variant of the
  first draft could not go red: FakeClock advances `now` in the same poll that sets the cooldown.

## 3a. Redirects and origins (D71)

**Problem (H2, L6, L7).** reqwest 0.12.28's default policy follows up to 10 redirects. On a host or
port change it strips only `Authorization`, `Cookie`, `Proxy-Authorization` and `WWW-Authenticate`;
tower-http clones every other header and re-sends the body on 307/308. So today the GitLab
`PRIVATE-TOKEN`/`JOB-TOKEN` header follows any cross-host 3xx; from M4b on, a token endpoint's 307 would
re-send the `refresh_token=` form to another host; and `https://h:5000` → `http://h:5000` keeps
`Authorization` in cleartext. Separately, list_tags follows an absolute `Link` to another host with
this host's credentials, and an https registry may name an http token realm.

**Rule.** Credentials stay on their origin (scheme, host, port):
- **Registry client** (manifests, tags, token endpoint): follow a redirect within the same origin, or
  across origins only for 301, 302 and 303 (reqwest turns those into a GET without a body and strips
  `Authorization` on a host or port change). Never follow a cross-origin 307/308, never https → http,
  at most 10 hops.
- **GitLab client**: same origin only (its custom headers would survive any cross-origin hop).
- An unfollowed redirect is returned as the response and reaches the existing status handling:
  `token endpoint returned 307 Temporary Redirect at {realm}`, `gitlab api: 302 Found`, or the
  registry's existing non-2xx text.
- pin-toolkit fetches no blobs (manifest HEAD/GET, tag lists, token, Hub API), so it never needs a
  cross-origin 307 to a CDN.
- **Tag-list paging**: the next `Link` URL is resolved against the base; if its origin differs, list_tags
  fails with `RegError::Unresolved("{repo}: tag list next page is on another origin")`. Relative links
  (Hub style `/v2/r/tags/list?last=1`) keep working. The Hub API's `next` in tag_timestamps carries no
  credentials and is unchanged.
- **Token realm**: when the challenged request is https and the realm is http, challenge_retry fails
  with `RegError::Unresolved("{host}: token realm is not https")` before any credential is looked up.
  An http request may use any realm (tests use http bases). An unparseable realm passes this check, so
  today's request-builder error stays.

**Code shape** (`net/http.rs`, M3r):
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Redirects { Registry, SameOrigin }
pub(crate) fn same_origin(a: &reqwest::Url, b: &reqwest::Url) -> bool {
    a.scheme() == b.scheme() && a.host_str() == b.host_str() && a.port_or_known_default() == b.port_or_known_default()
}
pub(crate) fn follow(kind: Redirects, prev: &reqwest::Url, next: &reqwest::Url, status: u16, hops: usize) -> bool {
    if hops >= 10 || (prev.scheme() == "https" && next.scheme() != "https") { return false; }
    same_origin(prev, next) || (kind == Redirects::Registry && (301..=303).contains(&status))
}
/// The one client builder for registry and GitLab clients: 30 s timeout, the redirect policy of `kind`.
pub(crate) fn client(kind: Redirects) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(move |a| {
            let prev = a.previous().last().cloned();
            match prev {
                Some(p) if follow(kind, &p, a.url(), a.status().as_u16(), a.previous().len()) => a.follow(),
                _ => a.stop(),
            }
        }))
        .build()
        .map_err(|e| format!("http client: {e}"))
}
pub(crate) fn realm_allowed(request: &reqwest::Url, realm: &str) -> bool; // false only for https request + parsed http realm
```
`RegistryClient::try_new` uses `client(Redirects::Registry)`, `GitLabClient::try_new` uses
`client(Redirects::SameOrigin)`. The policy sees no request method, so the rule is method-independent.

**Tests** (M3r; `tests/redirects.rs`, each with its own MockServers A and B, B with a catch-all `.expect(0)`):
- units `same_origin_table`, `redirect_decision_table` (incl. `https://h:5000` → `http://h:5000` 302
  stops, 10 hops stop), `realm_allowed_table`;
- `token_redirect_307_cross_origin_not_followed` (exact existing text), `gitlab_redirect_cross_origin_not_followed`
  (PRIVATE-TOKEN `glpat-SECRET-VALUE-R` never reaches B), `manifest_redirect_cross_origin_302_followed`
  and `gitlab_redirect_same_origin_followed` (guards), `list_tags_cross_origin_link_not_followed`,
  `list_tags_relative_link_followed` (guard);
- M4b adds `refresh_token_not_sent_across_redirect` (307 to B: B untouched; 302 to B: B never sees
  `refresh_token`).

wiremock is http-only, so https → http and the https-only realm are proven by the unit tables; a real
TLS registry is a manual check (§11).

## 4. Image paths: component inputs and other image-valued keys (opt-in, D65)

**Schema.** Repo file, plugin table only:
```toml
[plugins.gitlab-ci]
image-paths = ["spec.inputs.image.default", "include.*.inputs.image"]
```
- CLI: `--image-path <PATH>`, repeatable, global flag.
- Merge: the CLI entries are **appended** to the repo list, then de-duplicated in order (same layering as `ignore`).
- The key is not allowed in the global file: the `plugins` table is repo-only, unchanged.
- There is no env var.

**Path syntax.**
```
path := seg ("." seg)*
seg  := "*" | key
key  := 1+ chars, none of '.', '*', whitespace
```
- Matching runs against `yaml::Scalar.path` (relative to its document root) in **every** YAML document of the file.
- The pattern must match the whole path, with equal length.
- `key` matches only `PathSeg::Key` with the same text (case-sensitive); a literal `0` never matches `Index(0)`.
- `*` matches **one segment, a key or a sequence index** (main's answer 1).
- Keys that contain `.` cannot be addressed (documented).
- Only scalars are targets. A pattern that resolves to a mapping or sequence yields nothing.
- Empty and block/multi-line scalars follow the existing `yaml_target` rules (Unsupported).

Parse errors are exit 2, in the existing repo-file error format with the key path
`plugins.gitlab-ci.image-paths`, or with origin `--image-path` for the CLI:
`invalid path "{p}": {reason}`. The reasons are:
- `empty path`
- `empty segment`
- `"*" must be a whole segment`
- `whitespace in a key`

**Semantics.**
- A matched scalar becomes `PinTarget::Image { kind: "image", .. }`. It is pinned exactly like `image:`:
  the same `pin_inline_image`, the comment rules, the update policy, `ignore`, and `--kind gitlab-ci:image=off`.
- **Built-in rules always claim first (M2).** An image path matches only scalars that no built-in rule
  claims: an image or services location (`image_kind`, so `*.services.*` keeps kind `service` and
  `service=off` still drops it), the component path, and any key of an include mapping (`include` /
  `include[n]`, so `include.*.ref` never turns a git ref into an image target). One scalar never yields
  two targets.
- JSON report kind stays `image` (JSON v1 unchanged).
- Not built in, because of the owner rule "built-in only if no problems" and two problems:
  - inputs named `*image*` that hold non-images (`image_name: myapp` would resolve `docker.io/library/myapp`);
  - pinning a component's default changes it for every consumer.

**Code shape.**
```rust
// pin-core/src/plugin.rs: the parser lives in pin-core, so the toolkit validates config without the plugin built
#[derive(Debug, Clone, PartialEq, Eq)] pub enum PathPat { Key(String), Any }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct ImagePath(Vec<PathPat>);
impl ImagePath { pub fn parse(s: &str) -> Result<Self, String>; #[cfg(feature = "yaml")] pub fn matches(&self, path: &[crate::yaml::PathSeg]) -> bool }
#[derive(Debug, Clone, Default, PartialEq, Eq)] pub struct ImagePaths(Vec<ImagePath>);
impl ImagePaths { pub fn parse_all<'a>(it: impl IntoIterator<Item=&'a str>) -> Result<Self, String>; #[cfg(feature = "yaml")] pub fn matches(&self, path: &[crate::yaml::PathSeg]) -> bool; pub fn is_empty(&self) -> bool }
pub struct Selection { pub kinds: KindSet, pub ignore: RefPatterns, pub image_paths: ImagePaths }
// From<KindSet> sets image_paths: ImagePaths::default()
trait Plugin {
    /// Scan with the whole selection. The default ignores `sel.image_paths`.
    fn scan_selected(&self, path: &Path, text: &str, sel: &Selection) -> Result<Vec<Self::Target>, ScanError> { self.scan(path, text, &sel.kinds) }
}
// DynPlugin::plan calls self.scan_selected(path, text, sel)
// pin-gitlab-ci/src/discover.rs
pub fn discover(text: &str) -> Result<Vec<PinTarget>, ScanError> { discover_with(text, &ImagePaths::default()) }
pub fn discover_with(text: &str, extra: &ImagePaths) -> Result<Vec<PinTarget>, ScanError>
//   the discover.rs:205-224 chain gains a LAST branch:
//   if image_kind {..} else if is_component_path {..} else if include-mapping key {..}
//   else if extra.matches(&s.path) { out.push(yaml_target(text, s, IMAGE, true)) }
// lib.rs: GitlabCi overrides scan_selected -> discover_with(text, &sel.image_paths) filtered by kind
```
`plugin.rs` also compiles without the `yaml` feature, so `matches` is `#[cfg(feature = "yaml")]`. `parse` is always compiled, because the toolkit validates config with any feature set. The gate's feature-matrix clippy ("", oci, gitlab, yaml, …) must stay green: no dead-code warning for `PathPat` without yaml, so `#[cfg_attr(not(feature = "yaml"), allow(dead_code))]` goes on the private field only if clippy asks for it.

Toolkit wiring:
- `GitlabCiTable.image_paths: Option<Vec<String>>` (kebab `image-paths`).
- `PluginLayer.image_paths` concatenates like `ignore`; `cli.rs Opts.image_path: Vec<String>` feeds `plugins["gitlab-ci"].image_paths`.
- The parse is validated at load. `enable::selection(eff, p)` fills `Selection.image_paths`.
- `config show`: `plugins.gitlab-ci.image-paths = []` after `ignore`. This changes the `gitlab_ci_defaults()` helper in `tests/cli.rs`, which is the point.

**Tests.**
- pin-core unit: the parser table (valid; each error reason) and matching (key, `*` on a key, `*` on an index, a length mismatch, case, literal `0` vs index).
- gitlab-ci unit (`discover.rs`), on fixtures:
  - `image_paths_component_default`: a component header `spec.inputs.image.default` in doc 0 is pinned and the job doc is unchanged;
  - `image_paths_include_inputs`: `include.*.inputs.image` is pinned, the component target unchanged;
  - `image_paths_keep_builtin_kind`: `*.services.*` on `services: [postgres:16]` → 1 target, kind `service`;
  - `image_paths_never_steal_include_ref`: `include.*.ref` → the IncludeRef target stays, no image target;
  - `image_paths_no_duplicate_builtin` (guard): `*.image` on a job image → 1 target;
  - `image_paths_mapping_is_not_a_target` (guard): a pattern on a mapping → 0.
- gitlab-ci integration (`tests/plugin.rs`): `scan_selected_pins_component_default`, `image_paths_respect_kind_off`,
  `image_paths_keep_service_kind_off`, `no_image_paths_no_new_targets`.
- Toolkit: repo key + CLI append (`config show` lines), a bad path → exit 2 with the message, and an end-to-end run on a component file with the fake registry (in-process `run_tuned`).
- Existing literal sites get `image_paths` (compile fix only): `enable.rs:103`, `pin-core/tests/run_pin_file.rs:437`, `pin-gitlab-ci/tests/plugin.rs:420`.

## 5. `--debug` / `PIN_TOOLKIT_DEBUG` (D66)

- On: `--debug` (presence-only, global) or `PIN_TOOLKIT_DEBUG=true|1` (env boolean parser; a bad value is exit 2 like the other booleans).
- It is not a config-file key, is not shown by `config show`, and is not a `Layer` field.
- `DEBUG` and `GITIGNORE` join `config/env.rs::KNOWN_VARS`, so there is no unknown-variable warning.
- Output: stderr only, prefix `pin-toolkit: debug: `.
  - The binary (`main_with`) streams lines **live** (writes to `io::stderr()` as they occur; write errors are ignored).
  - `execute(p, tune)` (in-process tests) collects them in emission order at the **start** of `Output.stderr`.
  - API: `pub async fn execute_with(p, tune, debug: DebugOut) -> Output`, where `enum DebugOut { Collect, Live }`, and `execute = execute_with(.., Collect)`.
- pin-core sink (`net.rs`, always compiled):
  ```rust
  #[derive(Clone, Default)] pub struct Trace(Option<Arc<dyn Fn(&str) + Send + Sync>>);
  impl Trace { pub fn to(f: impl Fn(&str) + Send + Sync + 'static) -> Self; pub fn is_on(&self) -> bool; pub fn emit(&self, line: impl FnOnce() -> String) }
  impl fmt::Debug for Trace { /* "Trace(on)" / "Trace(off)" */ }
  ```
  `emit` never evaluates the closure when off. The toolkit sets `renv.net.trace` before `tune`, so tests may replace it.

**Lines (exact formats).** `{host}` in retry and cooldown lines is the request URL's host with its
port when the URL names one (`127.0.0.1:5000`, `registry-1.docker.io`).

| event | line |
|---|---|
| response | `http {METHOD} {url} -> {code}` (+ ` www-authenticate: {www}` when the response carries the header). `{url}` is the **request** URL, before any redirect (N4) |
| transport error | `http {METHOD} {url} -> error: {e.without_url()}` |
| retry | `retry {host}: {code}, attempt {n}/{max} in {s:.1}s ({retry-after\|backoff})` |
| give up | `retry {host}: {code}, giving up ({reason})`. Reasons: `Retry-After {s}s over the {cap}s cap`, `{max} attempts`, `{budget}s wait budget spent` |
| cooldown | `cooldown {host}: waiting {s:.1}s` |
| OCI creds (once per host/repository) | `creds {host}/{repo}: {source}`, source per §6 table, e.g. `T2 $REGISTRY_AUTH_FILE /run/a.json auths["art.example.com/docker-local"]` |
| OCI none | `creds {host}/{repo}: none (searched: T1 env; T2 $REGISTRY_AUTH_FILE {path} (missing); T3 {path} (invalid JSON); …)`; the fixed words are `missing`, `unreadable`, `invalid JSON` |
| helper failure | `helper docker-credential-{name} for {server}: {reason}`. Reasons (fixed texts, L8): `invalid helper name`, `not found on PATH (absolute directories only)`, `exit status {code}` (`{code}` = the exit code, or `signal`), `not found` (exit 1 with stdout `credentials not found in native keychain`, N6), `timed out after {s}s`, `output over 64 KiB`, `output is not credentials JSON`, `empty Secret`, `spawn failed: {io kind}`, `helper failed` (the runner thread died) |
| unusable file entry | `{label} auths["{key}"]: unusable entry` |
| GitLab auth (once per host at client build) | `creds gitlab {host}: GITLAB_TOKEN (PRIVATE-TOKEN)` / `CI_JOB_TOKEN (JOB-TOKEN)` / `[hosts] token-env binding (PRIVATE-TOKEN)` / `anonymous` |

`{url}` = `redact_url(&reqwest::Url)` in `net/http.rs` (M7: no hand-written parser):
- `set_username("")`, `set_password(None)`, `set_fragment(None)`;
- the query is rebuilt from `query_pairs()`: a pair keeps its value only when the name is in
  `{service, scope, page_size, page, per_page, n, last, search}`; otherwise the value is `REDACTED`
  (a plain word, so the serializer does not percent-encode it);
- the scheme, host (IPv6 `[::1]` included), port and path are kept as the `Url` serializes them, so
  a scope appears form-encoded: `scope=repository%3Alibrary%2Falpine%3Apull`;
- a percent-encoded name is compared decoded (`to%6Ben=x` → `token=REDACTED`).

`{www}` = `sanitise_www(&str)`: control characters → `?`, then truncated to at most 512 bytes **on a
char boundary** (N2). It is server-chosen text (realm, service, scope, error) and never one of our
secrets.

Never printed:
- request headers (Authorization, PRIVATE-TOKEN, JOB-TOKEN);
- request or response bodies (token JSON, the refresh-token form);
- credential values;
- helper stdout or stderr, and serde or io error texts that could echo them (L8).

Lines are built only from the fields above, an allow-list by construction.

**Tests.**
- pin-core: `redact_url_table` (userinfo, allow-listed and other query values, fragment, IPv6 with port,
  percent-encoded name); `www_sanitised` (`\r\n` → `??`; 600 × `é` → ≤ 512 bytes and valid UTF-8);
  `trace_collects_in_order`; `debug_lines_http_and_retry`, `debug_cooldown_line`,
  `debug_never_prints_credentials`, `transport_error_line_has_no_url_query`; `gitlab_creds_line_per_auth`.
- Toolkit (`tests/debug.rs`, in-process):
  - **leak test** `debug_leaks_no_secret`: `SECRET-VALUE` planted in every source with `--debug`. The sources:
    - `GITLAB_TOKEN`, `CI_JOB_TOKEN`, `DOCKERHUB_USER`/`DOCKERHUB_TOKEN`, `GITHUB_TOKEN`;
    - a config.json `auth` (base64 of `u:auth-SECRET-VALUE-9`), `password`, and the `az acr login`
      entry with `identitytoken` `SECRET-VALUE-ACR` (its refresh POST);
    - a helper `Secret`;
    - the token endpoint body `{"token":"tok-SECRET-VALUE-T"}`;
    - a GitLab bound token.

    The flow is 401 → token → 200, plus a 429 retry (FakeClock through `tune`). Assert stdout and
    stderr contain neither `SECRET-VALUE` nor the base64 of any planted `user:secret`, and that stderr
    contains `http `, `retry `, `creds `.
  - `helper_output_never_reaches_output`, `cwd_helper_never_runs` (a smoke test, see §6.5).
  - stdout is byte-identical with and without `--debug` (same fake run).
  - `PIN_TOOLKIT_DEBUG=1` ≡ `--debug`; `PIN_TOOLKIT_DEBUG=maybe` → exit 2; without debug there is no `debug:` line.

## 6. Docker/OCI credentials: tiers, specificity, helpers, identitytoken (D67–D70, D72)

### 6.1 Precedence (owner rule: more specific wins, explicit beats implicit)

The lookup key is **(host, repository)**: `host` = `canonical_host(ImageRef::host_str())` (with the
port; the docker.io aliases fold to `docker.io`, M1b), `repository` = `ImageRef::api_repo()` (Hub
official images: `library/alpine`).

| tier | source (in order) | condition |
|---|---|---|
| T1 per-host explicit env | `GITHUB_TOKEN` → ghcr.io (Bearer); `DOCKERHUB_USER`+`DOCKERHUB_TOKEN` → docker.io (Basic) | non-empty |
| T2 explicitly named files | 1. `$REGISTRY_AUTH_FILE` 2. `$DOCKER_CONFIG/config.json` | variable set, non-empty, **absolute** path |
| T3 default files (containers-auth.json(5) order) | 1. `$XDG_RUNTIME_DIR/containers/auth.json` 2. `$XDG_CONFIG_HOME/containers/auth.json`, or `$HOME/.config/containers/auth.json` when `XDG_CONFIG_HOME` is unset, empty or relative 3. `$HOME/.docker/config.json`, only when `DOCKER_CONFIG` is **unset** | `XDG_RUNTIME_DIR`/`XDG_CONFIG_HOME` absolute; `HOME` non-empty (existing rule) |

Location rules (L10):
- A relative or empty location value is ignored (never a candidate).
- A set `DOCKER_CONFIG` hides `~/.docker/config.json`, **even when it is relative** and so itself
  ignored, as with Docker.
- A relative `XDG_CONFIG_HOME` is ignored and `~/.config` applies (XDG base-directory spec).
- **Deviation from containers:** there, a set `REGISTRY_AUTH_FILE` means *only* that file. Here it is
  the first T2 file and the other files still follow (the owner's tier rule). Documented in README and D67.

A future `[hosts."<h>"] kind = "oci"` credential binding would sit **above T1** (most explicit). That
is S§14.1 only; no code now.

**Within one file**, steps in order. The first step that yields credentials wins:
1. `credHelpers[host]`: a host-specific helper (M4c-2).
2. **Repository-path `auths` keys**, longest path-segment prefix first. For `host/a/b/c` the candidates
   are `host/a/b/c`, `host/a/b`, `host/a`. Exact match after key normalisation. An unusable entry gets a
   debug line and the next candidate is tried.
3. `credsStore`: the global helper (M4c-2).
4. **Host `auths` keys** (M1d): first the exact spellings of `config_keys_for_host` in today's order
   (docker.io: `https://index.docker.io/v1/`, `https://docker.io`, `index.docker.io/v1/`, `docker.io`;
   other hosts: `host`, `https://host`), then every other entry whose normalised key is `Host(host)`
   (e.g. `http://h`, `https://h/some/path`), in raw-key order. As today, the first present entry
   decides: an unusable one yields nothing, with no fall-through.

The order `credHelpers[host]` > repo-path `auths` matches containers/image `findCredentialsInFile`
(credHelpers[registry] first, then namespaced keys). Repo-path `auths` > `credsStore` > host `auths`
follows "a host- or repo-specific entry beats the global store".

**Deviation from Docker** (documented): Docker skips `auths` entirely when `credsStore` is set, and a
store miss means "no credentials". We fall through to host `auths` when the store yields nothing.

**Key normalisation** (`normalise_key(raw) -> Key`, one function for `auths` and `credHelpers`,
after containers/image `normalizeAuthFileKey`; M1a–c):
1. A key with an `http://` or `https://` prefix is a **host** key: strip the scheme, keep the part
   before the first `/`, fold aliases (`https://index.docker.io/v1/` → `Host(docker.io)`).
2. Without a scheme, strip trailing `/`. `<docker alias>/v1` (alias ∈ {`docker.io`, `index.docker.io`,
   `registry-1.docker.io`}) is `Host(docker.io)`: the legacy spelling without a scheme (M1a).
3. Otherwise a key that contains `/` is a **repo-path** key `Repo(canonical_host(first) + "/" + rest)`.
4. Otherwise `Host(canonical_host(key))`.

`canonical_host`: `index.docker.io` and `registry-1.docker.io` become `docker.io`; every other host is
unchanged. It is applied to the lookup host as well (M1b: an explicit `index.docker.io/library/x`
ref finds `https://index.docker.io/v1/`).

| raw key | Key |
|---|---|
| `https://index.docker.io/v1/`, `index.docker.io/v1/`, `docker.io/v1`, `registry-1.docker.io`, `docker.io` | `Host(docker.io)` |
| `https://h/some/path`, `http://h`, `h` | `Host(h)` |
| `h:5000` | `Host(h:5000)` |
| `h/ns/repo/` | `Repo(h/ns/repo)` |
| `index.docker.io/library/x` | `Repo(docker.io/library/x)` |
| `localhost:5000/ns` | `Repo(localhost:5000/ns)` |

`credHelpers` keeps **host keys only** (M1c): a repo-path `credHelpers` key is ignored, because a helper
answers per server, not per repository.

**Entry order (M1).** Several raw keys normalise to one key, so `AuthFile` keeps every entry as
`Vec<AuthEntry { raw, key, creds }>`, never a map keyed by the normalised key. The order is the
serde_json map order, which is **sorted by raw key**: serde_json is built without `preserve_order`, and
turning it on would change the map type for the whole workspace. The host step's exact spellings come
first anyway, so existing users with only `~/.docker/config.json` see identical behaviour; raw-key
order only breaks ties between non-standard spellings of one host (open question §12.1).

**Across files there is no merge.** Tiers are walked in order. The first *file* (or T1 source) that
yields credentials for (host, repository) wins, even if a later file has a more specific key.
Documented.

**Unusable and unreadable.** Missing, unreadable or invalid-JSON files are skipped and listed in the
`none` debug line with the fixed words `missing`, `unreadable`, `invalid JSON` (never a serde text, L8).

**Behaviour change to flag.** Someone with a podman `auth.json` *and* a docker login for the same
host now gets the podman entry (T3 order). This is the owner's rule. It goes in the README.

### 6.2 Token cache and per-repository credentials (D69)

Today the key is `TokenKey = [host, realm, service, scope]`. Scope is the registry's string, so
ECR-public's `scope=aws` (or any non-repo scope) would let repo A's token, fetched with A's
repo-path credentials, be replayed for repo B on the same host. Fix:
`TokenKey = [host, realm, service, scope, cred_id]`.
- `cred_id = Found.id`, a stable, non-secret label: tier + path + step + key or helper.
- Without credentials it is `"anonymous"`.

A token is reused only with the very credentials that obtained it. Tokens stay host-bound, as before (§7.3, H1).

Test `per_repo_creds_never_share_a_token`:
- Host H has `auths` keys `H/team-a` (Basic a:pa) and `H/team-b` (Basic b:pb).
- The registry challenges both repos with the same `scope="aws"`.
- The token mock answers TA only for Basic a:pa and TB only for b:pb.
- The manifest mocks require `Bearer TA` for `team-a/app` and `Bearer TB` for `team-b/app`.

Both digests resolve, and the token endpoint sees exactly 2 requests. Planted violation: drop
`cred_id` from the key, and team-b gets TA, a 401, and `authentication failed`.

### 6.3 Code shape (M4a-1, M4a-2, M4a-3)
```rust
// pin-core/src/oci/creds.rs (new). Creds, HostCreds and entry_to_creds stay in registry.rs (small diff).
pub enum Tier { T1, T2, T3 }
pub(crate) enum Key { Host(String), Repo(String) }
pub(crate) fn normalise_key(raw: &str) -> Key;
pub(crate) fn canonical_host(h: &str) -> &str;
pub(crate) fn repo_candidates(host: &str, repo: &str) -> Vec<String>;         // longest first, segment boundaries
pub(crate) fn auth_file_candidates(home: Option<&Path>, loc: &CredLocations) -> Vec<(Tier, String /* label */, PathBuf)>; // pure, §6.1
pub(crate) struct AuthEntry { raw: String, key: Key, creds: Option<HostCreds> }
pub(crate) struct AuthFile { tier: Tier, label: String /* "$REGISTRY_AUTH_FILE {path}" | "{path}" */,
    entries: Vec<AuthEntry> /* raw-key order */, cred_helpers: BTreeMap<String /* host */, String>, creds_store: Option<String> }
impl AuthFile {
    pub(crate) fn parse(tier: Tier, label: String, text: &str) -> Result<Self, &'static str /* "invalid JSON" */>;
    pub(crate) fn host_step(&self, host: &str) -> Option<(&AuthEntry, Option<&HostCreds>)>;  // first present spelling decides
    pub(crate) fn repo_step(&self, host: &str, repo: &str, skipped: &mut Vec<String>) -> Option<(&AuthEntry, &HostCreds)>;
}
#[derive(Clone, PartialEq)] pub struct Found { pub creds: HostCreds, pub source: String /* debug text */, pub id: String /* cred_id */ }

// pin-core/src/run.rs (always compiled, next to RegistryEnv)
#[derive(Clone, Default)]
pub struct CredLocations {
    pub registry_auth_file: Option<PathBuf>, pub docker_config: Option<PathBuf>,
    pub xdg_runtime_dir: Option<PathBuf>, pub xdg_config_home: Option<PathBuf>,   // non-empty raw values; auth_file_candidates judges relative
    pub path: Vec<PathBuf>,                                                        // absolute PATH entries only
    pub helper_env: HelperEnv,                                                     // M4c-1, §6.5
}
impl CredLocations { pub fn from_vars(vars: &BTreeMap<String, String>) -> Self }
// No home field: ResolverEnv.home is the one source (N5).

// pin-core/src/oci/registry.rs
#[derive(Debug, Clone, Default)]
pub struct Creds {
    hosts: HashMap<String, HostCreds>,                    // T1 + with_host (unchanged)
    files: Arc<Vec<AuthFile>>, searched: Arc<Vec<String>>, // M4a-2
    memo: Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<Found>>>>>>, // (host, repo), L9
    helpers: Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<HostCreds>>>>>>, // (helper, server), M4c-2
    helper_timeout: Duration,                              // 30 s
}
impl PartialEq for Creds { /* by hand: T1 map + files; ignores searched, memo, helpers; a parsed file without
                              auths, credHelpers or credsStore counts as absent, so creds_none_is_default and
                              creds_missing_home_malformed stay unchanged */ }
impl Creds {
    pub fn none() -> Self;
    pub fn load_from(home: Option<&Path>) -> Self;       // unchanged (L11): test-support reader of DOCKERHUB_*/GITHUB_TOKEN from the
                                                         // process env + ~/.docker/config.json; pin-gitlab-ci tests/common/driver.rs relies on it
    pub fn load_from_env(home: Option<&Path>, env: impl Fn(&str) -> Option<String>) -> Self; // unchanged
    pub fn load(home: Option<&Path>, loc: &CredLocations, env: impl Fn(&str) -> Option<String>) -> Self; // all tiers
    pub fn with_host(self, host: &str, c: HostCreds) -> Self; // test hook → T1
    pub fn for_host(&self, host: &str) -> Option<&HostCreds>; // kept: static, host-only (existing tests)
    pub fn with_helper_timeout(self, d: Duration) -> Self;   // M4c-2, tests
    pub(crate) async fn lookup(&self, host: &str, repo: &str, trace: &Trace) -> Option<Found>;
}
```
`lookup`: take the `(host, repo)` cell under the std Mutex, drop the guard, then
`cell.get_or_init(..).await`; the `creds` (or `none`) line is emitted inside the init, so concurrent
lookups emit it once (L9). A check-then-insert map would emit it twice.

Wiring:
- `ResolverEnv` gets `cred_locations: CredLocations`, built in `from_vars` from `DOCKER_CONFIG`,
  `REGISTRY_AUTH_FILE`, `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `PATH` and the helper allow-list.
- These variables are **not** added to `REGISTRY_VARS`. That list means "credential-carrying variables";
  locations are separate, and `RegistryEnv`'s Debug prints names only.
- `ResolverEnv::creds()` → `Creds::load(self.home.as_deref(), &self.cred_locations, |v| self.registry.get(v))`.
- `RegistryClient`: `challenge_retry`, `cached_token` and `fetch_token` take `repo: &str` (`digest` and
  `list_tags` have `r`) and use `self.creds.lookup(host, repo, self.net.trace())`.
- The `TokenKey` gains `cred_id` (`[String; 5]`).

### 6.4 identitytoken = OAuth2 refresh token (M4b, D70)

This is cheap (~50 lines), so it is fixed now rather than sent to S§14.1.
- New variant `HostCreds::Refresh { token }`, with redacting Debug.
- Sources: config `identitytoken`, and a helper answer with `Username == "<token>"` (M4c-1).
- **Precedence inside one entry (H1):** `entry_to_creds` checks a **non-empty `identitytoken` first**
  and returns `Refresh`; then username+password; then `auth`. An empty `identitytoken` is ignored.
  Reason: `docker login` / `az acr login` write both fields; the ACR entry is
  `{"auth": base64("00000000-0000-0000-0000-000000000000:"), "identitytoken": "…"}`, and with `auth`
  first the refresh token would never be used (ACR answers `token denied`). This matches the Docker CLI
  and cpuguy83/dockercfg. Test `acr_style_entry_uses_identitytoken` uses exactly that entry
  (`"auth":"MDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAwOg=="`, `"identitytoken":"SECRET-VALUE-ACR"`).
- `fetch_token` with `Refresh` sends `POST {realm}`, form-encoded (`RequestBuilder::form`):
  `grant_type=refresh_token&service={service}&scope={scope}&client_id=pin-toolkit&refresh_token={token}`.
- The response is read with the existing `token|access_token` parsing.
- Errors are today's texts: 401/403 → `{host}: token denied — docker login {host}`; other non-2xx → `token endpoint returned {status} at {realm}`.
- There is no GET fallback, as in docker/distribution: with a refresh token it always uses OAuth.
- A Basic challenge with `Refresh` creds gives the existing `{host}: registry requires basic login — docker login {host}`.
- The form body never leaves the realm's origin: a cross-origin 307/308 is not followed, and a
  cross-origin 301–303 becomes a GET without the body (§3a). An http realm for an https registry is
  refused before the lookup.
- `registry_hosts.rs::gcp_identitytoken_flow` asserted the wrong semantics. It is rewritten as
  `identitytoken_refresh_flow` with the ACR entry (POST with form matchers:
  `body_string_contains("grant_type=refresh_token")` and `refresh_token=SECRET-VALUE-ACR`; GET mock
  `.expect(0)`). `creds_config_identitytoken` now expects `Refresh`. Both changes are the point.
  `creds_env_beats_config` is unchanged (the env still wins).
- The README GCP row is fixed: gcloud configures `credHelpers` (`docker-credential-gcloud`, Basic
  `oauth2accesstoken`). `identitytoken` is what `az acr login` writes, and it beats the placeholder
  `auth` in the same entry.

### 6.5 Credential helpers (M4c-1 runner, M4c-2 lookup; D68, D72)

| aspect | rule |
|---|---|
| when | only when a lookup reaches a helper step, i.e. after a 401 challenge from that host; never for unchallenged hosts |
| name | `credHelpers[host]` / `credsStore` value; must match `^[A-Za-z0-9_.-]+$`, else the step is skipped with a debug line |
| program | `helper_program(name, dirs, exists)` probes `{dir}/docker-credential-{name}` for the **absolute** dirs of `CredLocations.path` only; empty entries (= cwd) and relative entries are never probed (M4). Production `exists` = `is_exec_file`: `fs::metadata` (follows symlinks, so Nix profile links work, N3), a regular file with an exec bit. Run by absolute path, no shell |
| argv / stdin | `get`; the server (`https://index.docker.io/v1/` for docker.io, else `host[:port]`), no newline, then stdin is closed |
| env (H3) | `env_clear()`, then `HelperEnv`: an allow-list taken from `Process.env` (via `ResolverEnv::from_vars`), never the inherited process env. Names: `HOME`, `USER`, `LOGNAME`, `LANG`, `LANGUAGE`, `TZ`, `TMPDIR`, `DISPLAY`, `WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS`, `GNUPGHOME`, `GPG_AGENT_INFO`, `GPG_TTY`, `SSH_AUTH_SOCK`, `http_proxy`/`HTTP_PROXY`, `https_proxy`/`HTTPS_PROXY`, `no_proxy`/`NO_PROXY`, `all_proxy`/`ALL_PROXY`, `SSL_CERT_FILE`, `SSL_CERT_DIR`, `NIX_SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE`, `CURL_CA_BUNDLE`, `DOCKER_CONFIG`. Prefixes: `XDG_`, `LC_`, `AWS_`, `CLOUDSDK_`, `GOOGLE_`, `AZURE_`, `PASSWORD_STORE_`. `PATH` is replaced by the absolute entries only. pin-toolkit's own credential variables (`DOCKERHUB_USER`, `DOCKERHUB_TOKEN`, `GITHUB_TOKEN`, `GITLAB_TOKEN`, `CI_JOB_TOKEN`) never pass. `HelperEnv`'s Debug prints names only |
| cwd (H3) | `helper_cwd(home)`: `HOME` when absolute, else `/`; never the repository |
| stderr | `Stdio::null()`, never read or echoed (helpers may print secrets or prompts) |
| stdout | read on a reader thread, capped at 64 KiB; never logged |
| timeout (H4) | 30 s (`Creds::with_helper_timeout` for tests). The runner waits on the reader's channel with `recv_timeout(deadline − now)` and **never joins the reader**. On timeout or cap overflow it `kill()`s and `wait()`s the direct child and detaches the reader, which ends when the last holder of the pipe exits. **Grandchildren are not killed** (D72) |
| result | exit 0 + JSON object with string `Username` and string `Secret` (`ServerURL` ignored); `Secret` empty → `empty Secret`; `Username == "<token>"` → `Refresh{Secret}`; else `Basic{Username, Secret}`; anything else → `output is not credentials JSON` (fixed text, L8) |
| failure | any failure → this step yields nothing → the next step or file (debug line with a fixed reason, §5) |
| memo | per run, per (helper name, server): `Arc<Mutex<HashMap<_, Arc<tokio::sync::OnceCell<Option<HostCreds>>>>>>`; concurrent lookups and lookups for different repositories of one host run the helper once |
| async | the helper runs on a `std::thread`; the result comes back over `tokio::sync::oneshot`, so the current-thread runtime is never blocked |
| ETXTBSY | spawn retried up to 3 times (10 ms apart) on `ErrorKind::ExecutableFileBusy` (fresh test scripts; harmless in prod) |

**Bounded run** (M4c-1, H4):
```rust
fn run_helper_blocking(program: &Path, server: &str, env: &HelperEnv, cwd: &Path, timeout: Duration) -> Result<HostCreds, String /* fixed reason */> {
    // 1. spawn Command::new(program).arg("get").env_clear().envs(env.iter()).current_dir(cwd)
    //    .stdin(piped).stdout(piped).stderr(Stdio::null()); ETXTBSY → retry ×3, 10 ms; else "spawn failed: {kind:?}"
    // 2. write server to stdin, drop stdin
    // 3. reader thread: read stdout up to 64 KiB + 1 → tx.send(Ok(bytes) | Err(Over)) over std::sync::mpsc
    // 4. match rx.recv_timeout(deadline − now):
    //      Ok(Err(Over))  → kill, wait → "output over 64 KiB"
    //      Ok(Ok(bytes))  → try_wait loop (10 ms) until exit or deadline; deadline → kill, wait → "timed out after {s}s"
    //      Err(Timeout)   → kill, wait, reader detached → "timed out after {s}s"
    //      Err(Disconnected) → kill, wait → "helper failed"
    // 5. exit 0 → parse (serde_json::Value, fixed reasons); exit 1 + stdout.trim() == "credentials not found in native keychain" → "not found";
    //    otherwise "exit status {code|signal}"
}
async fn run_helper(..) -> Result<HostCreds, String> {
    // std::thread::spawn(move || { let _ = tx.send(run_helper_blocking(..)); });
    // match tokio::time::timeout(timeout + 1 s, rx).await {
    //     Ok(Ok(r)) => r, Ok(Err(_dropped)) => Err("helper failed"), Err(_) => Err("timed out after {s}s") }
}
```
Why the reader must not be joined: `#!/bin/sh` + `sleep 5` forks `sleep`, which inherits the stdout
pipe. Killing the shell leaves the write end open for 5 s; a join would wait for it. Real helpers fork
too (gcloud → python, pass → gpg).

Why no process-group kill (D72): std offers `CommandExt::process_group(0)` but no `killpg`; killing the
group needs `libc::kill(-pgid, …)`, i.e. a new direct dependency and `unsafe`, both excluded. Spawning
`kill -- -pgid` would depend on PATH and another process. So after a timeout a grandchild may live on
until it exits by itself; the run itself is bounded. Documented in README and S§14.1.

**Tests** (pin-core, `#[cfg(unix)]`; helper = `#!/bin/sh` script in a fresh dir under `target/`; the
child's PATH is built from the test process's **absolute** PATH entries, so `cat`, `sleep`, `readlink`
resolve in the Nix sandbox too):
- M4c-1 pure: `helper_name_valid`; `helper_program_probes_absolute_dirs_only` (dirs `["", "rel",
  "/abs/empty", "/abs/has"]`; the `exists` closure records every probe; every recorded path is absolute
  and the result is `/abs/has/docker-credential-x`, M4); `server_for_host`; `helper_env_allow_list`;
  `helper_cwd_choice`.
- M4c-1 runner: `run_helper_basic`, `run_helper_token_username_is_refresh`;
  `helper_env_is_allow_listed` (vars `AWS_PROFILE=p`, `FOO=bar`, `GITLAB_TOKEN=SECRET-VALUE-G`; the script
  answers `Username=${AWS_PROFILE-unset}|${FOO-unset}|${GITLAB_TOKEN-unset}|${CARGO_MANIFEST_DIR-unset}`;
  the test first asserts its own process has `CARGO_MANIFEST_DIR`; expect `p|unset|unset|unset`);
  `helper_cwd_is_home` (`$(pwd)` == HOME; without HOME → `/`); `helper_path_has_no_relative_entries`
  (PATH `:rel:<absolute tool dirs>`; `HOME/rel/tool` and `HOME/tool` touch a marker; the helper runs
  `tool`; the marker stays absent); `helper_stderr_is_null` (linux: `readlink /proc/self/fd/2` →
  `/dev/null`); `helper_exit_1_is_reason_only`; `helper_not_found_reason`; `helper_timeout` (`sleep 5`,
  200 ms → `timed out after 0.2s`, elapsed < 2 s although `sleep` holds stdout); `helper_stdout_capped`;
  `helper_bad_output_reason_is_fixed` (`{"ServerURL":1,"Secret":"SECRET-VALUE"}`, `not json SECRET-VALUE`,
  `{"Username":"u"}`, `["SECRET-VALUE"]` → exactly `output is not credentials JSON`); `helper_empty_secret`.
- M4c-2 lookup: `credhelpers_beats_repo_path_auths`, `repo_path_auths_beats_credsstore`,
  `credsstore_miss_falls_through_to_host_auths`; `helper_runs_once_per_server` (credsStore, a counter
  file, lookups for **4 different repositories** on one host, 2 sequential + 2 joined → 1 run, M5);
  `creds_line_once_under_concurrency`; `helper_not_found_on_path_smoke` (only a smoke test: that relative
  dirs are never probed is proven by `helper_program_probes_absolute_dirs_only`);
  `helper_invalid_name_never_runs` (`../x`, `a/b`, `a b`, empty); `helper_failure_output_not_logged`;
  `credsstore_helper_end_to_end` (wiremock, the unchallenged host's helper never runs).
- Toolkit (M5a, in-process): `helper_output_never_reaches_output` (with `--debug`, a credsStore helper
  whose stdout carries `SECRET-VALUE-H` and whose stderr says `HELPER-STDERR-MARK`: neither is in
  `Output.stdout` or `Output.stderr`; stderr contains `helper docker-credential-`); `cwd_helper_never_runs`
  (a smoke test: in-process the OS cwd is the crate dir, so it cannot catch probing of the OS cwd; tests
  never plant files under `crates/`).

### 6.6 Location and file tests (M4a-1, M4a-2)

`creds.rs` unit tests, pure (`CredLocations` literals or JSON text) unless noted:
- `normalise_key_table`, `canonical_host_table`, `repo_candidates_longest_first`;
- `t2_order_registry_auth_file_then_docker_config`, `t3_order_xdg_runtime_then_config_then_docker`,
  `xdg_config_home_replaces_dot_config`, `docker_config_hides_home_docker` (also when relative),
  `relative_locations_ignored` (relative values are never candidates; a relative `XDG_CONFIG_HOME` falls
  back to `~/.config`; without HOME no `~` files);
- `host_spelling_order_kept` (docker.io: `docker.io` "last" and `https://index.docker.io/v1/` "first" →
  first; `http://h` vs `https://h/some/path` → the lower raw key), `host_step_first_present_decides`,
  `explicit_index_docker_io_uses_docker_io_entry`, `repo_path_longest_prefix_wins`,
  `repo_path_segment_boundary`, `unusable_repo_entry_falls_through`, `cred_helpers_host_keys_only`,
  `invalid_json_reason_is_fixed`;
- over a fresh home (M4a-2): `t1_env_beats_files`, `t1_env_applies_to_docker_aliases`,
  `registry_auth_file_beats_docker_config`, `first_file_wins_no_merge`,
  `missing_and_invalid_files_listed_in_none`, `lookup_memoised_line_once`; run.rs `from_vars_builds_cred_locations`.

Each lookup test asserts `Found.source`. Wiremock (`registry_hosts.rs`, M4a-3):
`per_repo_creds_never_share_a_token`, `basic_challenge_uses_repo_path_entry`,
`repo_path_entry_not_used_for_sibling_repo`.

## 7. README (item 7) and doc changes

**README.**
- Install → Home Manager: first the minimal example
  (`imports = [ … ]; programs.pin-toolkit.enable = true;`) with "settings are optional", then the
  existing full example (concurrency 4, plus `walk.gitignore` mentioned in the accepted keys).
- New `## Usage in a repo` quick start, right after Install (~15 lines):
  1. `cd` into the repo, run `pin-toolkit --dry-run` to see the plan (walks the current directory; `--repo-root` for all);
  2. `pin-toolkit` writes, `git diff`;
  3. CI: `pin-toolkit --check`;
  4. optional `.pin-toolkit.toml` (`files`, `ignore`, `image-paths`);
  5. `--debug` when a login fails.
- Usage:
  - the PATHS paragraph (cwd walk, `--repo-root`, display cwd-relative, globs/ignore/config root-relative);
  - option table rows `--repo-root`, `--no-gitignore`, `--image-path <PATH>`, `--debug`, and `--concurrency` default `4`.
- Which files are pinned: the walk start, gitignore opt-out, the `.ignore` hatch, and the ignored-dir edge.
- Configuration:
  - `[walk] gitignore` in both files; both global-file key lists name `walk` (README:87, :474-476);
  - `image-paths` in `[plugins.gitlab-ci]`;
  - global example `(default 4)`;
  - Environment table rows `PIN_TOOLKIT_GITIGNORE`, `PIN_TOOLKIT_DEBUG`.
- Plugin: gitlab-ci:
  - new `### Pinning image inputs (image-paths)`, the component recipe:
    - author: `image-paths = ["spec.inputs.image.default"]`;
    - consumer: `image-paths = ["include.*.inputs.image"]`;
    - warning against `spec.inputs.*.default`;
    - "pinning a default changes it for every consumer";
    - a built-in location keeps its own kind.
  - `### Per-host logins`, rewritten: the tier table (§6.1, with `$XDG_CONFIG_HOME`, "a set
    DOCKER_CONFIG hides `~/.docker`, even a relative one", `$REGISTRY_AUTH_FILE` does not hide the other
    files), the within-file order, no cross-file merge, the Docker credsStore deviation, the helper rules
    (absolute PATH dirs only, reduced environment and HOME as cwd, 30 s, output never logged,
    grandchildren not killed on timeout), the fixed GCP/ACR rows, credentials never follow a redirect
    to another origin, and "run with `--debug` to see which source won".
  - New `### Rate limits`: retry numbers, final error unchanged, the worst case, `--concurrency` hint.
- New `## Debugging (--debug)`: line kinds, what is never printed, the http line shows the request URL
  before redirects.
- Keep existing anchors (`scripts/check-readme-anchors.sh`).

**Spec S** (close-out milestone M6 only, to avoid merge conflicts):
- §6.3 as built (walk start, `--repo-root`, gitignore opt-out, ignored-dir edge);
- §6.6 options list;
- §6.7 (helper results and credential lookups memoised per run; per-host cooldown);
- §7.1 schema (`[walk]`, `image-paths`, concurrency 4, env list +`GITIGNORE`, `DEBUG`);
- §7.2 secrets row → the tier table reference;
- §7.3 (redirect and origin rules D71; helper isolation D68/D72; token cache keyed by credential identity; debug allow-list);
- §14 "Hub API rate-limit handling" → done (D64);
- §12 D62–D72 (the rows of §9);
- §14.1 items of §10.

## 8. Security analysis

Trust model:
- **Trusted**: argv, the env, `HOME`, the files the env names, and binaries in absolute PATH dirs.
- **Untrusted**: repository content (CI files, component defaults, `.pin-toolkit.toml`, the cwd).
- **Hostile possible**: registry, token and GitLab servers.

- **Redirects and origins (D71).** A hostile or misconfigured server cannot pull a credential to
  another origin: no cross-origin 307/308 (bodies, e.g. the refresh-token form), GitLab same-origin
  only (PRIVATE-TOKEN/JOB-TOKEN), never https → http (Authorization in cleartext), tag-list paging stays
  on the base origin (this host's credentials to another host), and an https registry never gets an
  http realm (Basic or refresh credentials in cleartext). Cross-origin 301–303 for the registry carry
  neither `Authorization` (stripped by reqwest on a host/port change) nor a body.
- **Helpers.**
  - The repo chooses *which host* is looked up: image refs come from repo files. Host syntax is validated (`[a-z0-9.-]+(:port)`), it goes over stdin with no shell or argv interpolation, and only the configured helper runs.
  - A repo cannot choose the helper or plant one: names come from trusted files and are regex-checked;
    only absolute PATH dirs are probed, so `./docker-credential-x` in the repo is never run.
  - A repo cannot plant the helper's own tools either (H3): the child gets `env_clear()`, an allow-listed
    environment whose PATH has absolute entries only, and `HOME` (or `/`) as cwd, so a `./gpg` or
    `./gcloud` in the repository is never found. pin-core's "no process env" invariant holds below the
    binary edge, and tests control the helper's env.
  - Credentials a helper returns for host H are used only for requests to H (existing host binding, the token key, D71).
  - A hostile helper is out of scope (it is the user's own binary). We still bound it: 30 s measured
    without joining the reader (H4), 64 KiB, stderr discarded, stdout never logged, fixed failure reasons.
  - Running a helper for a repo-named host leaks nothing to that host beyond what the helper returns for it. A store has no credentials for an attacker host unless the user logged in there.
  - Residual: after a timeout a forked grandchild may outlive the run (D72). A `[hosts]` token-env
    variable whose name happens to carry an allowed prefix (`AWS_`, `GOOGLE_`, …) would reach the helper.
- **Per-repo credentials.** The token cache key carries the credential identity (§6.2). This prevents a cross-repo credential confusion on one host. Tokens never leave their host (unchanged).
- **Debug.** Allow-list construction:
  - URL redaction over `reqwest::Url` (userinfo, fragment, query values outside the allow-list);
  - no request headers or bodies, no helper output, no serde or io error texts;
  - `WWW-Authenticate` sanitised and cut on a char boundary;
  - reqwest errors printed `without_url()`.

  Leak tests cover every credential source (§5). Residual risk: a registry that puts a secret into
  its own challenge header, which is the server's choice.
- **Retry.** Bounded attempts, a 60 s budget (cooldown waits included) and a 30 s `Retry-After` cap
  stop a hostile or overloaded server from stalling a run indefinitely. The shared cooldown reduces
  load, avoiding a thundering herd at concurrency 4.
- **gitignore opt-out / cwd walk.** These only change *which files* are read. The walk never follows
  symlinks out (unchanged), and `.ignore` stays an escape hatch.
- **image-paths.** Values are validated as `ImageRef`, as for `image:`. Credentials still go only to
  the image's own host. Built-in rules claim first, so a path cannot turn an include ref into an image.

## 9. Decision rows (S§12, next free D62)

| D# | Decision | By | Reason |
|---|---|---|---|
| D62 | Without PATHS the walk starts at the current directory; `--repo-root` (CLI only, no PATHS) starts at the git root. Repo config, `files` globs and `ignore` stay relative to the git root; display paths stay relative to the cwd. | owner (DF1 2026-11-12), main | Running in a subfolder means "this part"; cwd-relative paths stay clickable. |
| D63 | `[walk] gitignore = false` (global + repo), `PIN_TOOLKIT_GITIGNORE`, `--no-gitignore` turn off git's ignore sources (.gitignore, info/exclude, global excludes); `.ignore` files stay honoured. | owner, planner | Opt-out for generated-but-pinned files; `.ignore` remains the per-repo hatch. |
| D64 | Default concurrency 4. HTTP 429/503 are retried: ≤4 attempts, `Retry-After` (seconds/HTTP-date) honoured up to 30 s (longer, or a delta that overflows: give up at once), else 1 s·2ⁿ⁻¹ (cap 8 s) with half jitter, 60 s wait budget per request (cooldown waits included), a cooldown per `host:port` that keeps the later deadline; the final error text is unchanged; one debug line per retry, give-up and cooldown wait. Clock injected for tests. | owner, main, planner, plan review | public.ecr.aws rate-limited after 2 lookups; Hub's hourly limit must fail fast. |
| D65 | Image-valued keys outside `image:`/`services:` are pinned only via `[plugins.gitlab-ci] image-paths` / `--image-path` (dot keys, `*` = one key or index segment, every YAML document), as kind `image`, and only on scalars no built-in rule claims. Not built in. | owner rule, main | Inputs named *image* often hold non-images; pinning a component default changes every consumer; built-in kinds and include refs must not be stolen. |
| D66 | `--debug` / `PIN_TOOLKIT_DEBUG` print HTTP, retry, cooldown and credential-source lines to stderr (live), built from an allow-list (URLs redacted via `reqwest::Url`); never secrets, auth headers, bodies, helper output or serde/io texts; not a config-file key. | owner, main | Diagnose auth and rate limits without leaking. |
| D67 | Registry credential tiers: T1 per-host env > T2 `$REGISTRY_AUTH_FILE`, `$DOCKER_CONFIG/config.json` > T3 `$XDG_RUNTIME_DIR/containers/auth.json`, `$XDG_CONFIG_HOME` (else `~/.config`)`/containers/auth.json`, `~/.docker/config.json` (only while DOCKER_CONFIG is unset). Relative location values are ignored. Within a file: credHelpers[host] > repo-path auths (longest prefix) > credsStore > host auths (today's spellings first, then other host keys by raw key; the first present decides). Keys are normalised (scheme → host key, `<docker alias>/v1/` → docker.io), and so is the lookup host. First file that yields wins; no cross-file merge. Deviations: a store miss falls through (Docker would not); `$REGISTRY_AUTH_FILE` does not hide the other files (containers would). | owner, main, plan review | More specific wins; explicit beats implicit; containers-auth.json(5) order. |
| D68 | Credential helpers: `docker-credential-<[A-Za-z0-9_.-]+> get`, found in absolute PATH dirs only, run with `env_clear()` plus an allow-listed environment (absolute PATH only, never pin-toolkit's own credential variables) and HOME (else `/`) as cwd; server on stdin, stderr discarded, stdout ≤64 KiB never logged, 30 s timeout without joining the reader, fixed failure reasons; lazy per challenged host, memoised per run per (helper, server); failure = no credentials from that step. | owner, planner, main (H3, H4) | Docker-compatible; cannot run repo-planted binaries or tools; cannot leak via logs; a forking helper cannot stall the run. |
| D69 | Bearer token cache key = (host, realm, service, scope, credential identity). | owner, planner | Per-repo credentials must not share a token when a registry's scope is not per repo. |
| D70 | A non-empty `identitytoken` (config, beating `auth` and username+password in the same entry; or helper `<token>`) is an OAuth2 refresh token: `POST realm grant_type=refresh_token`; no GET fallback. | brief, planner, main (H1) | Docker/distribution semantics; `az acr login` writes both fields, and only the refresh token works. |
| D71 | Credentials stay on their origin: one shared client builder; the registry client follows same-origin redirects and cross-origin 301–303 only, the GitLab client same-origin only, none follows https → http, ≤10 hops; tag-list paging never leaves the base origin; an https registry never uses an http token realm. | main (plan review H2), planner | reqwest strips only Authorization/Cookie cross-host; custom headers (PRIVATE-TOKEN) and 307/308 bodies (refresh token) would follow. |
| D72 | A helper that times out or overflows its output cap is killed and reaped; its own children are not (no process-group kill without libc and `unsafe`); the run is bounded regardless, because the reader thread is never joined. | main (plan review H4), planner | No new dependency or unsafe code; the timeout guarantee holds. |

## 10. S§14.1 additions

- `[hosts."<h>"] kind = "oci"` credential binding (`username-env`/`password-env`), if ever added, sits **above T1**.
- Cross-file specificity merge (a more specific key in a later file) is not done, by design (D67). Revisit only on demand.
- Retry on transport errors and other 5xx (502/504) is not done.
- "Give up on a host for the rest of the run after its first give-up" (plan review L5) is not done;
  the worst case is documented in README Rate limits.
- Credential helpers on Windows (`.exe`, `PATHEXT`) are unsupported. containers `registries.conf` `credential-helpers` is not read.
- Killing a timed-out helper's process group (needs libc; D72).
- Host `auths` keys beyond the exact spellings are ordered by raw key, not file order (serde_json
  `preserve_order` is off).
- `walk.root` config default (repo-root walk per repo or user) is not added; CLI only (D62).
- Manual test: real helpers (`desktop`, `pass`, `secretservice`, `gcloud`, `ecr-login`) and a real ACR refresh token. Wiremock and script helpers cover only the protocol.

## 11. Coverage gap (manual)

- Real helper binaries under the `HelperEnv` allow-list (a variable a helper needs but the list lacks
  shows up as `exit status 1` in `--debug`), keychain prompts, a real ACR refresh token, real Hub/ECR
  rate limits (live), and the binary's live debug streaming order on a TTY. Automated tests use the
  in-process `Collect` mode.
- https → http redirect refusal and the https-only realm against a real TLS registry: wiremock serves
  http only, so these are proven by the unit tables (`redirect_decision_table`, `realm_allowed_table`).
- One manual run: `pin-toolkit --debug --dry-run` in the owner's Artifactory repo, with the expected
  `creds …: T3 ~/.docker/config.json …`. The owner does it after the release.
- Nix sandbox: `/bin/sh` exists in the Nix build sandbox, so the helper script tests run under
  `nix flake check`; their PATH is the test process's absolute PATH entries. If not, the M6 nextest
  check shows it red, and the fix is `#[cfg_attr(…, ignore)]` with a named skip (main decides).

## 12. Open for main

Resolved by main's answers to the backbrief: `*` also matches a sequence index; the M4 split (now
M4a-1/-2/-3, M4b, M4c-1/-2); the podman-before-docker change is an owner FYI.

Open after the review fold-in:
1. **Raw-key order instead of file order (M1).** The reviewer asked for file order among host keys
   beyond the exact spellings. serde_json is built without `preserve_order`, so file order is not
   available without a workspace-wide feature change. The plan uses raw-key order, which is
   deterministic; it matters only when one file holds two non-standard spellings of one host. Accept,
   or enable `preserve_order` (a manifest change; it adds no Cargo.lock package if indexmap is already
   locked, but changes `serde_json::Map` everywhere)?

FYI, no decision needed: the HelperEnv allow-list contents (§6.5) are the planner's reading of main's
"minimal env". A helper that needs a variable outside it fails with `exit status 1` (visible in
`--debug`); the fix is one more name or prefix in the list.

## 13. Plan-review findings: where each one went

| finding | resolution | design | plan task |
|---|---|---|---|
| H1 identitytoken loses to auth | non-empty identitytoken first; exact ACR entry test | §6.4, D70 | M4b.T1, M4b.T2 |
| H2 credentials follow redirects | shared `client(Redirects)`; registry: same origin or cross-origin 301–303, never https→http; GitLab: same origin; wiremock for both, PRIVATE-TOKEN and refresh_token never at B | §3a, D71 | M3r.T1, M3r.T2, M4b.T2 |
| H3 helper env, PATH, cwd | `env_clear` + HelperEnv from Process.env, absolute-only PATH, cwd HOME or `/` | §6.5, D68 | M4c-1.T1, M4c-1.T2 |
| H4 timeout does not bound stdout | mpsc + `recv_timeout`, never join, kill+wait the child; no process group (D72) | §6.5, D72 | M4c-1.T3 |
| H5 cooldown test cannot go red | pure `Cooldown` units, `FakeClock::set_now`, sequential wiremock test | §3 | M3a-1.T2, M3a-1.T3, M3a-2.T3 |
| M1 AuthFile layout, normalisation gaps | `Vec<AuthEntry>`; exact spellings then host keys by raw key; `<alias>/v1/` host key; lookup host folded; credHelpers host keys only | §6.1, §6.3 | M4a-1.T1, M4a-1.T3 |
| M2 image-paths steal built-ins | extra branch last; new tests replace the dead plant | §4 | M2.T3, M2.T4 |
| M3 check filters out integration tests | separate `--test` and `--lib oci::` runs | — | M4b.T2 check |
| M4 PATH/cwd tests under crates/ or unable to fail | `helper_program(name, dirs, exists)` with a recording closure; cwd test labelled smoke | §6.5 | M4c-1.T1, M4c-2.T1, M5a.T2 |
| M5 helper memo plant stays green | 4 different repositories on one host | §6.5 | M4c-2.T1 |
| M6 milestone sizes, review set | M3a → M3a-1/M3a-2, M4a → M4a-1/-2/-3, M4c → M4c-1/-2; review-required: M3r, M3a-1, M3a-2, M3b, M4a-1..3, M4b, M4c-1, M4c-2, M5a | — | plan invariants, lanes |
| M7 hand-written URL parser | `redact_url(&reqwest::Url)` in net/http.rs | §5 | M3b.T2 |
| L1 RED by compile error | invariant: compiling stubs first unless "API-shape" | — | plan invariants |
| L2 unlabelled guards | "guard (green at RED)" labels | §1 | M1.T2, M1.T3, M2.T3, M3r.T2/T3, M3a-2.T2, M4b.T2 |
| L3 M1.T5 plant had no test | `config_show_origin_walk_gitignore` | §2 | M1.T5 |
| L4 incomplete 8 sites, README key lists | full site list; README:87, :474-476 | §2, §3 | M1.T6, M1.T7 |
| L5 retry details | max cooldown, `host:port`, overflow = over cap, jitter `>>11 / 2^53`, cooldown counted in budget. **Skipped:** sticky give-up per host (an optional "consider"; documented worst case, S§14.1) | §3, §10 | M3a-1.T1–T3, M3a-2.T3 |
| L6 cross-host Link | stop paging on another origin | §3a | M3r.T3 |
| L7 http realm | refused for https requests | §3a | M3r.T3 |
| L8 serde errors echo values | fixed reasons; bad-output test | §5, §6.5 | M4a-1.T3, M4c-1.T3 |
| L9 locks and memo | OnceCell memo for (host, repo); no guard across `.await` | §3, §6.3 | M4a-2.T1, M4c-2.T1, invariant |
| L10 location semantics | relative DOCKER_CONFIG hides `~/.docker`; XDG_CONFIG_HOME read; REGISTRY_AUTH_FILE deviation in D67 | §6.1, D67 | M4a-1.T2, M4a-3.T2 |
| L11 load_from env reads | `load_from` keeps the process-env read | §6.3 | M4a-2.T1 |
| L12 M5a.T1 check | adds `--lib cli::` | — | M5a.T1 |
| N1 NetConfig derive | Default and Debug by hand | §3 | M3a-1.T2 |
| N2 www truncation | char boundary | §5 | M3b.T2 |
| N3 symlinks | `fs::metadata` | §6.5 | M4c-1.T1 |
| N4 http line URL | request URL before redirects, stated | §5 | M3b acceptance, M5a.T3 |
| N5 two homes | `CredLocations` has no home | §6.3 | M4a-1.T2 |
| N6 not-found reason | `not found` | §5, §6.5 | M4c-1.T3 |

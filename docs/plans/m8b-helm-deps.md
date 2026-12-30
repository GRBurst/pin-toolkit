# Plan: m8b-helm-deps

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build M8b of `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` (§10 l.1347; H1 l.133; C5 l.118; Helm
facts l.150–156; D21, D22, D30, D91, D108; §14.1 l.2217 and l.2236): the kind `chart-dependency` (version ranges in
Chart.yaml/requirements.yaml become exact versions), the classic Helm repository client, `ver::semver`, OCI chart tags,
and C5 `--version` ranges.

Branch: `m8b`, worktree `<repo>/.worktrees/m8b`. **BA = the `main` commit that contains the merge of the branch
`redirect-auth`** (its fix in `crates/pin-core/src/net/http.rs`: a credential never reaches another origin, over any number
of redirect hops); T0 records its sha, a named commit, never `merge-base`. Line numbers here are those of `d204f365`.
`$RD = <repo>/.superpowers/sdd/2026-12-24-m8b/` (not committed). Decisions: **D721–D749** (block D721–D760 taken; D620–D699
are used or reserved). Revised after `$RD/plan-review.md`; see §Review resolution.

BA verified (a550f18f)
Redirect rule as merged: `Redirects::Registry` follows a cross-origin 301–303, 307 or 308 and `Redirects::Token` a
cross-origin 301–303; `execute` makes that hop without credentials or body (D761) and the client itself never leaves the
origin; `SameOrigin` (GitLab) leaves only for the same-host http → https upgrade, `Never` follows nothing; never https →
http, at most 10. Moved line references: only those into `net/http.rs` (rewritten by `redirect-auth`). GATE ran green at BA
plus the T1 scaffold (3499 tests), not a second time at bare BA.

Permitted test changes beyond those T7 names (approved by main): the range behaviour itself broke
`helm_oci_reason_classes` (its range row now has a digest chart word, still Skipped/Policy),
`guard_charset_alone_refuses_a_row` (the refused char is `~`, since `+` is allowed now) and `helm_version_swaps` in
`pin-gitlab-ci/tests/common/mod.rs` (it also reverts the `--version` swap of a `pinned` row whose old value is a range;
self-test `version_swap_of_a_pinned_row_needs_a_range`).

Invariants:
- Env: `source <repo>/.tmp/env.sh` (toolchain 1.99.1, `CARGO_HOME`, `XDG_CACHE_HOME`, `CARGO_INCREMENTAL=0`), then
  `export CARGO_TARGET_DIR=<repo>/.worktrees/.target-m8b-<lane>`. A target is 20–40 GB: at most **two** M8b targets at
  once; a lane's target is deleted at its join; `df -h` before each fork (< 60 GB free: run the lanes one after the other).
- TC f = `INSTA_UPDATE=no cargo test --locked -p pin-core --all-features f`; TG f, TH f, TT f = the same for
  `pin-gitlab-ci`, `pin-helm`, `pin-toolkit`. `f` is cargo's argument: a filter on test **names**, or `--test <file>` for
  one integration file (a name filter never selects a file). A verify command that runs 0 tests has failed.
  GATE = `bash scripts/gate.sh`, only at joins, after `git add -N crates docs nix`. NIX = `bash scripts/nix-check.sh`.
- `check:` lines are grep-only (no cargo). `verify:` is what the implementer runs. RED is seen before GREEN; every
  planted violation is seen red, then reverted.
- Existing tests and snapshots change only where a task names them. JSON v1, statuses and the exit table are unchanged
  (one new `kind` value, `chart-dependency`).
- D38: no `RegistryClient`, `reqwest`, `std::env`, `std::fs` in `crates/pin-helm/src`; clients are crate-private.
- No secret in any output (D125): no message, row, `reference`, ignore key or debug line holds userinfo, a query, a
  password or remote text other than a parsed version.
- Remote bytes reach a file only as a `semver::Version` (charset `[0-9A-Za-z.+-]`).
- No git-tracked file is named `Chart.yaml` or `requirements.yaml` (`git ls-files | grep -E '(^|/)(Chart|requirements)\.yaml$'`
  is empty): fixtures are `deps-*.yaml`, tests pass the path or write below `CARGO_TARGET_TMPDIR`.
- No real sleeps, no network outside `#[ignore]` tests, ≤ 50 production lines per task (T9a and T15 may reach 90, T9b 70: one
  state machine or visitor each).

## M8b: chart dependencies and version ranges (≈ 1000 lines production, 1700 tests; 34 tasks) (branch: m8b; depends: M8a)

Acceptance:
- Behaviour table rows B1–B39 pass as tests; byte-exact outside the version token and its comment; a second run edits nothing.
- The upstream Masterminds v3.4.0 `TestConstraintsCheck` and `TestNewConstraint` tables pass (T3, T4).
- Hostile index tests pass (T9b–T12); no credential leaves its https origin, over two hops as well (T12); Opus security
  review has no open H/M.
- GATE and NIX green at the final commit; README and spec updated.

### Lane 0 — base and scaffold (serial; worktree `m8b`; target `.target-m8b-main`)

- [x] M8b.T0: Baseline. Precondition: `redirect-auth` is merged into `main`; without it stop and tell main. Create branch and worktree at that commit; record in this file `BA verified (<sha>)` and, in one line, the redirect rule as merged (which `Redirects` kinds follow a cross-origin hop, and what happens to credentials); run GATE at BA; list any line references of this plan that moved.
  files: docs/plans/m8b-helm-deps.md · verify: GATE · check: `grep -q '^BA verified (' docs/plans/m8b-helm-deps.md` · depends: —
- [x] M8b.T1: Scaffold, so that the lanes touch disjoint files (no behaviour). RED: `TC selection_has_no_aliases_by_default` does not compile. GREEN: feature `helm-repo = ["oci", "yaml", "reqwest/gzip"]` (D722, D723) in pin-core, `pin-core` features `["oci", "yaml", "helm-repo"]` in pin-helm; empty modules `ver/semver.rs` and `#[cfg(feature = "helm-repo")] helmrepo.rs`; `Selection.aliases: BTreeMap<String, String>` (empty in `From<KindSet>`; the struct literals the compiler names); `run::BasicAuth` and `ResolverEnv.helm_repos` (§Snippets); a `helm-repo` leg in both feature matrices; `.no_gzip()` in `net::http::client` for every kind (D723). Planted: (a) drop `.no_gzip()` -> `registry_sends_no_accept_encoding` red (new test in `tests/mock_registry.rs`: a manifest request has no `accept-encoding` header).
  files: Cargo.lock, crates/pin-core/Cargo.toml, crates/pin-helm/Cargo.toml, crates/pin-core/src/{lib.rs,ver/mod.rs,ver/semver.rs,helmrepo.rs,plugin.rs,run.rs,net/http.rs}, crates/pin-core/tests/mock_registry.rs, crates/pin-toolkit/src/enable.rs, scripts/gate.sh, nix/checks.nix, test files with a `Selection {` literal · verify: GATE · check: `grep -q '^helm-repo = ' crates/pin-core/Cargo.toml && grep -q 'pub aliases: BTreeMap' crates/pin-core/src/plugin.rs && grep -q 'helm-repo' scripts/gate.sh nix/checks.nix` · depends: T0

### Lane S — semver and C5 ranges (`.worktrees/m8b-s`; target `.target-m8b-s`; ∥ R)

- [x] M8b.T2: `Version` = Masterminds `NewVersion` + `Compare`. RED: `version_parse_table` (`1`, `1.2`, `v1.2.3`, `01.2.3`, `1.2.3-rc.1+b.5`; rejects ``, `1.2.3.4`, `1.2.3-01`, `x`, `99999999999999999999.0.0`), `version_order` (`1.0.0-alpha < -alpha.1 < -beta.2 < -beta.11 < -rc.1 < 1.0.0`; build metadata equal), property `version_parse_is_helm_exact` (∀ s of a generated corpus: `Version::parse(s).is_some() == is_helm_exact(s)`). GREEN per §Snippets. Planted: (a) compare numeric identifiers as text -> `version_order` red; (b) accept a fourth part -> the property red.
  files: crates/pin-core/src/ver/semver.rs · verify: TC semver · check: `grep -q 'pub struct Version' crates/pin-core/src/ver/semver.rs && grep -q 'fn version_parse_is_helm_exact' crates/pin-core/src/ver/semver.rs` · depends: T1
- [x] M8b.T3: `Constraint::parse` = `NewConstraint` (regexes ported verbatim, D724). RED: `constraint_parse_table` (upstream `TestNewConstraint` rows, plus rejects `>=1.0<2.0`, `foo`, `1|2`, `~1.2 # x`, 257 bytes, empty), `rewrite_range_table` (upstream `TestRewriteRange`), `is_exact_table` (exact `1.2.3`, `v1.2.3`, `=1.2.3`, `1.2.3-rc.1`; not exact `1.2`, `1`, `~1.2.3`, `1.x`, `*`, `1.2.3 || 1.2.4`). GREEN: `LazyLock<Regex>` ×4; `\s` written as `[\t\n\f\r ]` (Go's class, not Unicode). Planted: (a) `\s` -> a NBSP row red; (b) `is_exact` ignores `dirty` -> `is_exact_table` red.
  files: crates/pin-core/src/ver/semver.rs · verify: TC semver · check: `grep -q 'pub struct Constraint' crates/pin-core/src/ver/semver.rs && grep -q 'fn is_exact_table' crates/pin-core/src/ver/semver.rs` · depends: T2
- [x] M8b.T4: `Constraint::matches` = `Check` of v3.4.0. RED: `upstream_check_table`: every row of upstream `TestConstraintsCheck` (a `const` table; its MIT notice above it), plus the traps `^*` matches only `0.0.0`, `~0.0.0` matches any version, `>11` rejects `11.1.0`, `>=1.0.0-0 <2.0.0` accepts `1.5.0-rc.1` (group rule, D725). GREEN: the 8 check functions, ported one to one. Planted: (a) prerelease rule per comparison (v3.3.0) -> the group row red; (b) `^0.2.3` treated as same-major -> red.
  files: crates/pin-core/src/ver/semver.rs · verify: TC semver · check: `grep -q 'fn upstream_check_table' crates/pin-core/src/ver/semver.rs && grep -q 'pub fn matches' crates/pin-core/src/ver/semver.rs` · depends: T3
- [x] M8b.T5: Picks. RED: `highest_match_ignores_list_order` (∀ permutations of a list without precedence ties: same pick), `highest_match_tie_takes_first_listed`, `pick_update_table` (recorded range, same major, `allow_major`, never a downgrade, a recorded range the current version is outside of is ignored (D733), prerelease current → stable), `pick_update_age` (dated, undated with `allow`/`block`; the texts equal those of `age::pick_dated`). GREEN: `Dated`, `highest_match`, `pick_update`; `age::blocked_reason` extracted from `pick_dated` (its tests unchanged). Planted: (a) `max_by` (last max) -> the tie test red; (b) no `> cur` filter -> the downgrade row red.
  files: crates/pin-core/src/ver/{semver.rs,age.rs} · verify: TC semver && TC age · check: `grep -q 'pub fn pick_update' crates/pin-core/src/ver/semver.rs && grep -q 'fn blocked_reason' crates/pin-core/src/ver/age.rs` · depends: T4
- [x] M8b.T6: `decide_chart_range` in core. RED in `tests/oci_chart.rs`: `range_picks_highest_match_and_its_digest` (tags in lexical order `1.10.0, 1.2.0, 1.9.0`, `^1` → `1.10.0`), `range_with_build_metadata_requests_underscore`, `range_without_match_is_unresolved` (`no version of org/app matches ~9`), `range_tag_list_error_is_prefixed`, `range_ignores_non_semver_tags`. GREEN: `ctx.oci_tags` → `chart_versions` → `Dated::list` → `highest_match` → `ctx.oci_chart_digest(tag_of(v))`. Planted: (a) take the first listed match -> the first test red (§14.1 l.2236).
  files: crates/pin-core/src/oci/{chart_decide.rs,mod.rs}, crates/pin-core/tests/oci_chart.rs · verify: TC range_ · check: `grep -q 'pub async fn decide_chart_range' crates/pin-core/src/oci/chart_decide.rs` · depends: T5
- [x] M8b.T7: C5 ranges (D91 closed). RED: `helm_range_resolves` in `tests/plugin.rs` (rows B28–B31). Existing test changed, because its subject changes: `helm_skips_without_request` loses its rows `14 ~`, `14 ^`, `14 >=`, `14 x`, `14 *` (they move to the new test); `14 :range tag`, `n1 latest` and `digest tag` stay. GREEN: the range branch of `helm_oci.rs` l.84–86 (§Snippets); `+` joins `guard_charset` (build metadata in `--version`). Planted: (a) resolve although the chart word has a digest -> `digest tag` red; (b) drop `+` from the charset -> the build-metadata row red. Also changed, because the fixture `ci-update-helm-oci.yml` l.22 has `--version ~1.2` and the fake registry has 1.2.0: `pin_statuses()` in `tests/helm_oci.rs` (22: `skipped` -> `pinned`) and the six `ci-update-helm-oci` snapshots; regenerate exactly these, and check that their diff touches only line 22 and the summary counts.
  files: crates/pin-gitlab-ci/src/helm_oci.rs, crates/pin-gitlab-ci/tests/plugin.rs, crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-helm-oci__{pin,update}__file.snap, crates/pin-toolkit/tests/helm_oci.rs, crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-update-helm-oci__{pin,update}__{human,json}.snap · verify: TG '' && TT '' · check: `grep -q 'decide_chart_range' crates/pin-gitlab-ci/src/helm_oci.rs && grep -q 'fn helm_range_resolves' crates/pin-gitlab-ci/tests/plugin.rs` · depends: T6

### Lane R — the repository client (`.worktrees/m8b-r`; target `.target-m8b-r`; ∥ S)

- [x] M8b.T8: `RepoUrl`. RED: `repo_url_table`: accepts `https://h/x`, `https://h/x/`, `http://h:8080`; `index_url` = one trailing `/` dropped + `/index.yaml`; `host_key` lowercase, `:443` dropped; rejects userinfo in any scheme (`UserInfo`, tested first, so also `git+https://u:p@h`), and as `Unsupported`: query, fragment, `ftp://`, `git+https://`, `oci://`, no host, whitespace, control characters. `repo_url_error_never_echoes` (∀ rejects: the error text has no part of the input). GREEN: a wrapper of `reqwest::Url`. Planted: (a) accept userinfo -> red.
  files: crates/pin-core/src/{helmrepo.rs,helmrepo/url.rs} · verify: TC repo_url · check: `grep -q 'pub struct RepoUrl' crates/pin-core/src/helmrepo/url.rs` · depends: T1
- [x] M8b.T9a: YAML index, streaming. RED: `index_reads_versions` (`created` with nanoseconds and offset; zero, absent or invalid `created` → `None`), `index_drops_what_helm_drops` (no `name` or one with `/`; a `type` other than empty, `application`, `library`; no `version`, unparseable version; `urls` absent or empty; null entry), `index_refuses_what_helm_refuses` (`version: 1.10` unquoted → `index.yaml: chart version is an unquoted number`; a key twice at the root, in `entries` or in an item → `index.yaml: duplicate key`; no `apiVersion`), `index_first_document_only`; in `yaml.rs` `number_text_table` (keep their text: `0`, `1`, `12`, `1.2`, `0.1`, `2024.12`; do not: `1.0`, `1.10`, `010`, `01`, `1e3`, `1.`, `0.00001`, `1000000.5`; no numbers: `1.2.3`, `~1.2`, `v1`, ``). GREEN: one pass over `saphyr_parser::Parser` events, no tree, no paths; `yaml::{is_number, number_keeps_text}` (§Snippets). Planted: (a) keep entries without `urls` -> red; (b) read `version` of a nested `dependencies` item -> red; (c) read `1.10` as text -> red.
  files: crates/pin-core/src/helmrepo/index.rs, crates/pin-core/src/{helmrepo.rs,yaml.rs} · verify: TC index_ && TC number_text · check: `grep -q 'pub(crate) fn parse' crates/pin-core/src/helmrepo/index.rs && grep -q 'fn index_drops_what_helm_drops' crates/pin-core/src/helmrepo/index.rs && grep -q 'pub fn number_keeps_text' crates/pin-core/src/yaml.rs` · depends: T8
- [x] M8b.T9b: JSON index (D749). RED: `index_json_equals_yaml` (5000 versions, more than `MAX_PENDING` characters, as JSON and as block YAML: equal `Index`; also after a BOM and blanks), `index_json_refuses` (a number as `version`, a duplicate key, trailing data, the YAML flow form `{a: b}` → `index.yaml: not a repository index`). A duplicate key is refused on purpose, stricter than Helm 4.3.2 (last one wins); no known generator writes one. `index_json_refuses` includes a missing `apiVersion`. GREEN: a text whose first non-blank character is `{` goes to a `serde_json` seed that filters and counts while it reads (§Snippets). Planted: (a) send it to the YAML pass -> `index_json_equals_yaml` red once T10's limit exists, `index_json_refuses` red now; (b) keep an item without `urls` -> red.
  files: crates/pin-core/src/helmrepo/index.rs · verify: TC index_ · check: `grep -q 'fn index_json_equals_yaml' crates/pin-core/src/helmrepo/index.rs` · depends: T9a
- [x] M8b.T10: Hostile index. RED: `index_limits`: 200 001 items, kept or dropped (also JSON `[null,null,…]`) → `index.yaml: more than 200000 chart versions`; nesting 257 → error; an alias or merge key at `entries`, `entries.<chart>`, an item or its `name`, `type`, `version`, `urls`, `created` → `index.yaml: aliases are not supported` (skipped silently, it would lower the pick); an anchor bomb outside that path is skipped in linear time; a version over 256 bytes is dropped; an HTML page and a scalar root → `index.yaml: not a repository index`. `index_flow_is_bounded`: block YAML with a list item `- [0,0,…]` of 8 MiB (not `x: [0,0,…]`: a value on the key's line is not buffered) → `index.yaml: flow collection or scalar too large`, and the feed gave out at most `MAX_PENDING` characters without an event. `index_errors_never_echo` (∀ error rows: no text of the body in the message). GREEN: the caps; `Feed` between text and parser (§Snippets, D749). Planted: (a) remove the count cap -> red; (b) print the parser's snippet -> red; (c) a feed without the limit -> `index_flow_is_bounded` red; (d) `cut` not kept, so that the buffered events reset the count -> red.
  files: crates/pin-core/src/helmrepo/index.rs · verify: TC index_ · check: `grep -q 'MAX_VERSIONS: usize = 200_000' crates/pin-core/src/helmrepo/index.rs && grep -q 'fn index_errors_never_echo' crates/pin-core/src/helmrepo/index.rs` · depends: T9b
- [x] M8b.T11: `HelmRepoClient::index`: GET, status, size, gzip. RED in `tests/helm_repo.rs` (wiremock, `required-features = ["helm-repo", "test-support"]`): `plain_and_gzip_index`; `gzip_bomb_is_refused` (a 64 MiB body of zeros sent as gzip with `response_mib = 1` → `index.yaml: response larger than 1 MiB (limits.response-mib)`); `large_plain_body_is_refused`; `unknown_content_encoding_is_refused` (`br`); `status_errors` (404, 401 with the `[hosts]` hint, 500); `retry_429` (`FakeClock`); `private_ca_from_ssl_cert_file` (repository `https://127.0.0.1:{port}/x` behind `tls_support::tls_proxy`: read with `SSL_CERT_FILE`, else `TLS: unknown certificate issuer`); `errors_never_show_a_redirect_query` (302 to a closed port with `?sig=s3cr3t`: neither error nor debug line has `s3cr3t`). The gzip bodies are made in the test with the dev-dependency `flate2`, which `reqwest/gzip` already brings. GREEN: `Redirects::HelmRepo` turns gzip on for this client only; the capped loop of `registry.rs` l.1142 moves to `net::http::read_capped` and counts **decoded** bytes; every error text goes through `without_url()`. Planted: (a) read with `resp.bytes()` -> both size tests red; (b) put the `Location` value into the redirect error -> `errors_never_show_a_redirect_query` red.
  files: Cargo.toml, Cargo.lock, crates/pin-core/Cargo.toml, crates/pin-core/src/{helmrepo.rs,helmrepo/client.rs,net/http.rs,oci/registry.rs}, crates/pin-core/tests/helm_repo.rs · verify: TC '--test helm_repo' && TC '--test mock_registry' · check: `grep -q 'fn gzip_bomb_is_refused' crates/pin-core/tests/helm_repo.rs && grep -q 'HelmRepo' crates/pin-core/src/net/http.rs` · depends: T10
- [x] M8b.T12: Credentials and redirects (D108, §14.1 l.2217). RED in `tests/helm_repo.rs`: `credentials_only_to_their_https_host` (bound host: Basic sent; another host, another port, unset variables: none); `http_with_a_binding_is_refused` (0 requests; `http repository with a credential binding: credentials are never sent over http`); `cross_origin_redirect_drops_credentials` (bound host A, chains A→B, A→B→B, A→B→A: ∀ requests that B receives, no `authorization`; without a binding, A→B is followed and read, as bitnami needs); `https_to_http_redirect_is_refused` (A is a `tls_support::tls_proxy`; 0 requests at the http server); `redirect_loop_ends`; `basic_auth_debug_is_redacted`; unit `helper_env_never_gets_helm_passwords` in `run.rs`. GREEN: attach Basic iff scheme = https ∧ host_key bound ∧ both variables non-empty; for http refuse if any binding has the same host **name** (any port, variables set or not); passwords join `without_values` in `ResolverEnv::creds`. The rule for redirects is the one that `redirect-auth` put into `net::http`: `Redirects::HelmRepo` takes the arm of `Registry`, and this task adds no rule of its own. If a chain test is red with it, stop and tell main. Planted: (a) look the binding up without the scheme check -> red; (b) send with a client that trusts the test CA but keeps reqwest's default redirect policy -> A→B→B red (every server in the chain is https); (c) drop the helper-env line -> red.
  files: crates/pin-core/src/{helmrepo/client.rs,run.rs}, crates/pin-core/tests/helm_repo.rs · verify: TC '--test helm_repo' && TC helper_env · check: `grep -q 'fn http_with_a_binding_is_refused' crates/pin-core/tests/helm_repo.rs && grep -q 'fn cross_origin_redirect_drops_credentials' crates/pin-core/tests/helm_repo.rs` · depends: T11
- [x] M8b.T13: `Ctx::helm_versions` (D38) with the per-run memo. RED in `tests/helm_repo.rs`: `one_request_per_repository` (three charts, eight concurrent lookups, `x` and `x/` → 1 request), `errors_are_memoised`, `unknown_chart_is_an_error` (`chart nope not in index.yaml`), `helm_client_is_lazy` (`resolvers_built()` is empty, then has `helm-repo`). GREEN: `Memos.helm_index` keyed by the index URL, value `Result<Rc<Index>, String>`; the client is built from `env.helm_repos`, the run's TLS, `net` and `limits`. Planted: (a) key by chart -> the first test red.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/helm_repo.rs · verify: TC '--test helm_repo' && TC '--test memo' · check: `grep -q 'pub async fn helm_versions' crates/pin-core/src/run.rs` · depends: T12

- [x] M8b.T14: Join 1. Merge S and R into `m8b`, remove both worktrees and targets, GATE. Checkpoint review by a fresh Opus reviewer (diff BA..HEAD: constraint port against upstream, client, C5) → `$RD/checkpoint-1.md`; fix H/M.
  files: — · verify: GATE · check: `git log --oneline -20 | grep -q 'M8b.T14'` · depends: T7, T13
  State: lanes S and R ran one after the other in `m8b`, so there was no merge and no extra worktree; GATE green at `4e63e0cd` (3592 tests). The checkpoint review (`$RD/review-1.md`) rejected for M1 only. M1 (parse time) and L1 (JSON entry as an array) are fixed, and `$RD/review-2.md` accepted that diff.

### Lane H — dependencies in pin-helm (`.worktrees/m8b-h`; target `.target-m8b-h`; ∥ C)

- [x] M8b.T15: Discovery. RED (unit, `deps.rs`): `deps_table`: block, flow, quoted and multi-dependency files; the token span is exact; first document only; `dependencies` at the root only; other files yield nothing; `@name` and `alias:name` map through `aliases`; `oci://h/p` + `name` → `ChartRef`; sorted by (line, start). `is_deps_file_table`: `Chart.yaml`, `requirements.yaml` at any depth; not `Chart.yml`, `chart.yaml`, `Chart.lock` (D727). GREEN: `yaml::scan` with `mask_templates: true`, scalars grouped by `parent` under the path `dependencies[i]` (§Snippets). Planted: (a) accept `x.dependencies[0]` -> red.
  files: crates/pin-helm/src/deps.rs, crates/pin-helm/src/lib.rs (the `mod` line) · verify: TH deps · check: `grep -q 'pub fn discover' crates/pin-helm/src/deps.rs && grep -q 'fn is_deps_file_table' crates/pin-helm/src/deps.rs` · depends: T14
- [x] M8b.T16a: Skips. RED: `deps_skip_table`, rows B11–B18, B21, B22, B35, B37 with exact texts. Among them: `"~1.2\nevil: x"` with an escaped line break → `escaped or multi-line version`; plain `1.10` → `unquoted number; quote the version`. `skips_never_echo_credentials`: ∀ skip rows × ∀ repository ∈ {`https://u:s3cr3t@h/x`, `https://h/x?token=s3cr3t`, `https://h/x#s3cr3t`, `git+https://u:s3cr3t@h/x`, `oci://u:s3cr3t@h/x`, `u:s3cr3t@h`}: no field contains `s3cr3t` (the early skips, such as templated, anchored, merge key and duplicate key, included). GREEN: the checks in the order of §Snippets; `reference()` takes the parsed `Repo`, never the written text (D737); the token must equal its decoded value, on one line, not a block scalar. Planted: (a) drop the token check -> the escape row red; (b) put the written URL in `reference` -> red; (c) drop the number check -> B35 red.
  files: crates/pin-helm/src/deps.rs · verify: TH deps · check: `grep -q 'fn deps_skip_table' crates/pin-helm/src/deps.rs && grep -q 'fn skips_never_echo_credentials' crates/pin-helm/src/deps.rs` · depends: T15
- [x] M8b.T16b: The place of the comment (D731, D732; spec §3 rule 1). RED: `flow_spans_table` in `yaml.rs` (outermost flow collections with their brackets; one-line, multi-line, nested, none), `comment_place_table` in `deps.rs` (rows B19, B20: line end inside a multi-line string, and inside a flow collection that is still open). GREEN: `yaml::flow_spans` (§Snippets), asked only for a range written inside a flow collection. Planted: (a) allow a line end inside `[ … ]` -> red.
  files: crates/pin-core/src/yaml.rs, crates/pin-helm/src/deps.rs · verify: TC flow_spans && TH comment_place · check: `grep -q 'pub fn flow_spans' crates/pin-core/src/yaml.rs && grep -q 'fn comment_place_table' crates/pin-helm/src/deps.rs` · depends: T16a
- [x] M8b.T17a: The kind, without requests. RED in `tests/deps.rs` through `DynPlugin::plan`: rows B5, B27, one row of each skip group (B11, B16, B22, B35), and `deps_rows_make_no_request` (∀ these rows: 0 requests). GREEN: `KINDS` = [`chart-dependency`, `values-image`]; `enum HelmTarget { Values(ValuesTarget), Dep(DepTarget) }`; `scan_selected` dispatches by `is_deps_file`; `Location::helm_chart` in `policy/mod.rs`; `dep_policy.rs` with the skip, `ok` and policy-off rows; a range is `unresolved (internal: not resolved yet)` until T17b. Existing tests changed, because `Plugin::Target` and `KINDS` change: `lib.rs` `meta` and `scan_is_discover_filtered_by_kind`; `tests/fixture_properties.rs` l.239–264, l.398; `tests/plugin.rs` l.192–203, l.409–411; `tests/common/mod.rs` l.238–244 (match the `Values` arm, nothing else). Planted: (a) dispatch every file to the values scan -> B11 red.
  files: crates/pin-helm/src/{lib.rs,dep_policy.rs}, crates/pin-helm/tests/{deps.rs,plugin.rs,fixture_properties.rs,common/mod.rs}, crates/pin-core/src/policy/mod.rs · verify: TH '' · check: `grep -q 'CHART_DEPENDENCY' crates/pin-helm/src/lib.rs && grep -q 'pub enum HelmTarget' crates/pin-helm/src/lib.rs` · depends: T16b
- [x] M8b.T17b: The https pin. RED in `tests/deps.rs` with a fake repository: rows B1–B4, B8–B10, B23, B26, B32, B36, B38; `second_run_is_ok_without_request`. GREEN: `dep_policy.rs::resolve`: `ctx.helm_versions` → `Dated::list` → `highest_match` → version token and comment. Planted: (a) no comment on the pin -> B1 red; (b) request for an exact version -> B5 red.
  files: crates/pin-helm/src/dep_policy.rs, crates/pin-helm/tests/deps.rs · verify: TH '--test deps' · check: `grep -q 'helm_versions' crates/pin-helm/src/dep_policy.rs && grep -q 'fn second_run_is_ok_without_request' crates/pin-helm/tests/deps.rs` · depends: T17a
- [x] M8b.T18: OCI dependencies. RED: rows B6, B7; `oci_name_with_tag_is_unparseable` (`name: "app:1.0"`); `oci_dependency_requests_only_the_tag_list` (no manifest request: H1 writes no digest). GREEN: `ctx.oci_tags` → `chart_versions` → the same decision. Planted: (a) list tags for `1.2` -> B7 red.
  files: crates/pin-helm/src/dep_policy.rs, crates/pin-helm/tests/deps.rs · verify: TH '--test deps' · check: `grep -q 'oci_tags' crates/pin-helm/src/dep_policy.rs && grep -q 'fn oci_dependency_requests_only_the_tag_list' crates/pin-helm/tests/deps.rs` · depends: T17b
- [x] M8b.T19: `--update` (D21, D30). RED: rows B24a–B24g, B25; `recorded_constraint_table` (`# ~1.2` yes; `# note ~1.2`, `# a # ~1.2`, `# 1.2.3`, `# 42` no). GREEN: `recorded(text, lines, line, end)`, `semver::pick_update`; only the version token is edited, the comment stays. Planted: (a) ignore the recorded range -> B24a red; (b) use `existing_comment` alone (last `#`) -> `# a # ~1.2` red.
  files: crates/pin-helm/src/{deps.rs,dep_policy.rs}, crates/pin-helm/tests/deps.rs · verify: TH '--lib deps' && TH '--test deps' · check: `grep -q 'pick_update' crates/pin-helm/src/dep_policy.rs && grep -q 'fn recorded_constraint_table' crates/pin-helm/src/deps.rs` · depends: T18
- [x] M8b.T20: Follow-up. RED: `follow_up_names_the_chart_directory` (`charts/app/Chart.yaml` → `helm dependency update charts/app`; root → `helm dependency update .`; two pins in one file → one line; `ok` and skipped rows → none), `follow_up_quotes_the_directory` (`a b`, `x;rm -rf ~`, `it's`, `-x` → `./-x`). GREEN: `follow_up(display)` with POSIX single quotes unless `^[A-Za-z0-9._/@+][A-Za-z0-9._/@+-]*$`. Planted: (a) no quoting -> red.
  files: crates/pin-helm/src/dep_policy.rs, crates/pin-helm/tests/deps.rs · verify: TH follow_up · check: `grep -q 'helm dependency update' crates/pin-helm/src/dep_policy.rs && grep -q 'fn follow_up_quotes_the_directory' crates/pin-helm/tests/deps.rs` · depends: T19

### Lane C — configuration (`.worktrees/m8b-c`; target `.target-m8b-c`; ∥ H; crates/pin-toolkit only)

- [x] M8b.T21: Aliases reach the plugin. RED: `aliases_reach_the_selection` in `enable.rs` `helm_tests` (repo table → `Selection.aliases`; none → empty; `gitlab-ci` → always empty). GREEN: `selection()` reads `PluginLayer.options["aliases"]`. Planted: (a) hand them to every plugin -> red.
  files: crates/pin-toolkit/src/enable.rs · verify: TT aliases_reach && `cargo test --locked -p pin-toolkit --no-default-features` · check: `grep -q 'fn aliases_reach_the_selection' crates/pin-toolkit/src/enable.rs` · depends: T14
- [x] M8b.T22: `[hosts] kind = "helm-repo"` is consumed. RED: `helm_bindings_table` in `lib.rs` (both variables set → `Some(BasicAuth)`; one unset or empty → `None`, the key stays; `[hosts."H:443"]` binds `h`, because the stored key keeps its port and `RepoUrl::host_key` does not; other kinds absent; only the run-level (global) layer is read). GREEN: `helm_bindings(&run_eff, &p.env)` next to `bound_tokens` l.966, stored at l.304; keys through `registry_host::host_key`. Planted: (a) drop bindings with unset variables -> red (the http refusal needs them); (b) use the stored key -> the `:443` row red.
  files: crates/pin-toolkit/src/lib.rs · verify: TT helm_bindings · check: `grep -q 'fn helm_bindings' crates/pin-toolkit/src/lib.rs && grep -q 'renv.helm_repos' crates/pin-toolkit/src/lib.rs` · depends: T14
  From the checkpoint review (L2): a binding whose user variable is unset is `None`, so `ResolverEnv::helper_env` does not know its password; if the variable name is on the helper allow-list (`AWS_…`), a credential helper gets it. Hand over every password that is set, or record here why not.

### Join 2 and close-out (serial; worktree `m8b`)

- [x] M8b.T23: Join 2. Merge H and C, remove worktrees and targets, GATE.
  files: — · verify: GATE · check: `git log --oneline -20 | grep -q 'M8b.T23'` · depends: T20, T22
  State: lanes H and C ran in `m8b`, so there was no lane merge. Join 2 is the merge of `integrate-v1e` (V1e-1d, V1e-2a, release 0.2.0), GATE green on it.
- [x] M8b.T24: Default files and end to end. RED: `helm_files_glob_table` (`Chart.yaml` moves to the matching rows, `charts/a/requirements.yaml` is added; `Chart.yml`, `Chart.lock`, `requirements.txt` stay out); new `crates/pin-toolkit/tests/helm_deps.rs`: `--check` exits 1 on a range and 0 after the pin; the JSON has `kind = "chart-dependency"` and `follow_ups`; `--pin helm:chart-dependency=off` skips without a request; a repository file cannot bind a credential; a `.pin-toolkit.toml` alias works; a Chart.yaml that does not parse is a per-file error, exit 2, and the other files are still written (B39). GREEN: `**/Chart.yaml`, `**/requirements.yaml` first in the helm defaults. Snapshot change: `follow_base__config_show.snap` (the `files` line only). Planted: (a) `Chart.yaml` without `**/` -> the nested row red.
  files: crates/pin-toolkit/src/defaults.rs, crates/pin-toolkit/tests/{helm_deps.rs,cli.rs}, crates/pin-toolkit/tests/snapshots/follow_base__config_show.snap, README.md (l.1816 only, pinned by `readme_defaults`) · verify: TT '' · check: `grep -q '"\*\*/Chart.yaml"' crates/pin-toolkit/src/defaults.rs && test -f crates/pin-toolkit/tests/helm_deps.rs` · depends: T23
- [x] M8b.T25: Fixtures and properties. `deps-{block,flow,quoted,crlf,comments,update}.yaml` with new snapshots; `tests/deps_properties.rs`: P1–P5 of §Properties. Planted: (a) insert the comment after `\r` -> P1 red on the CRLF fixture; (b) write the partial version `1.2` -> P3 red.
  files: crates/pin-helm/tests/{deps_properties.rs,fixtures/deps-*.yaml,snapshots/deps_*} · verify: TH '--test deps_properties' · check: `grep -q 'fn pinned_versions_are_exact' crates/pin-helm/tests/deps_properties.rs` · depends: T24
- [x] M8b.T26: Live oracle (both `#[ignore]`). (1) `live_indexes_parse` in pin-core: the 8 repositories of §Upstream facts parse, with version count, highest `*` match, body size and parse time printed; pass: no parse error, bitnami parses in under 5 s in a release build (slower → report to main before going on). (2) `oracle_dependency_update` in pin-helm: ∀ rows of a table of 16 written dependencies (ranges over the 8 repositories, one `oci://`, the tokens `1`, `1.0`, `1.2`, `1.10` without quotes and `"1.10"` with quotes), write a Chart.yaml below `CARGO_TARGET_TMPDIR` with its own `HELM_*` directories, run `helm dependency update <dir>` and read the version from `Chart.lock`; pass: our pin = the locked version, or our row is skipped by B35; then the same command accepts our output with the same lock version. A missing `helm` fails the test. (`helm show chart --version` is no oracle: it bypasses Helm's YAML loading.) Record both tables in `$RD/live.md`.
  files: crates/pin-core/tests/live_helm.rs, crates/pin-core/Cargo.toml, crates/pin-helm/tests/live_deps.rs · verify: `nix shell nixpkgs#kubernetes-helm -c bash -c 'cargo test --release -p pin-core --all-features --test live_helm -- --ignored --nocapture && cargo test --release -p pin-helm --all-features --test live_deps -- --ignored --nocapture'` · check: `grep -q 'fn live_indexes_parse' crates/pin-core/tests/live_helm.rs && grep -q 'fn oracle_dependency_update' crates/pin-helm/tests/live_deps.rs` · depends: T23
- [ ] M8b.T27: Security review by a fresh Opus reviewer against §Security checklist → `$RD/security-review.md`; fix H/M, decide L with main.
  files: as found · verify: TC '' && TH '' · check: `git log --oneline -30 | grep -q 'M8b.T27'` · depends: T25, T26
  State: review-3 L2 is fixed (D752); the author's check of the checklist is in `$RD/close-report.md`. Open: the fresh reviewer, with or before T30.
- [x] M8b.T28: README. New section `### Chart dependencies (chart-dependency)` under `## Plugin: helm`; `**Behaviour changes (M8b).**`: new default files and opt-outs; a Chart.yaml or requirements.yaml that does not parse is now a per-file error (exit 2); after any edit of a dependency, even to the locked version, `helm dependency build` fails with `out of sync` until `helm dependency update` ran, and the `Chart.lock` diff should be reviewed, because the pin is the highest match, not the locked version; C5 ranges are rewritten and not kept, so a later `--update` follows the major version (1.2.7 → 1.9.0) unless a rule with `what = "gitlab-ci:helm-oci"` has `update = false`. In the new section also: quote two-part versions (`1.10` is `1.1` for Helm); one `[hosts]` entry has one kind, so a `helm-repo` login and a `gitlab` token or `oci` `ca-file` on the same host do not go together (a private CA then needs `SSL_CERT_FILE`); on https repositories Helm ignores build metadata, so `1.2.7+b1` names no unique build. C5 text l.3735 and "Ranges stay skipped"; l.243–249, l.1318, l.1422–1424, l.1610, l.2178–2179, l.2200, l.3974–3984 (no "nothing yet", "no kind reads", "no effect yet"); the `[hosts]` example with https only; a note about vendored subcharts. RED: new test `readme_behaviour_changes_m8b`: the entry exists and names `chart-dependency`, `out of sync`, `exit `2``, `update = false` and `SSL_CERT_FILE`; `no kind reads` and `unused in this build` occur nowhere in the README (the list at l.818 looks only at lines about resolve-anyway, so it cannot fail here). Planted: (a) put `no kind reads it yet` back at l.2200 -> red.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme && `bash scripts/check-readme-anchors.sh` · check: `grep -q 'Behaviour changes (M8b)' README.md && ! grep -q 'no kind reads' README.md && grep -q 'fn readme_behaviour_changes_m8b' crates/pin-toolkit/tests/readme_keys.rs` · depends: T24
- [x] M8b.T29: Spec close-out. H1, C5 and M8b rows; the Helm facts of §4 ("must be read as raw text" gains the exception D747); header l.5, §6.2 sketch, §6.7 memo, §7.3 (`helm-repo` consumed), §12 D721–D749, §14.1 l.2217 and l.2236 ticked, the follow-ups of §Coverage gap added.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/plans/m8b-helm-deps.md · verify: — · check: `grep -q '^| D749 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T27, T28
- [ ] M8b.T30: Final Opus review of BA..HEAD → `$RD/final-review.md`; fixes; GATE and NIX at the final commit; report to main (merge is main's).
  files: as found · verify: GATE && NIX · check: `git log --oneline -40 | grep -q 'M8b.T30'` · depends: T29

## Design notes (not router tasks; read first)

### Motivation

`version: ~1.2` in Chart.yaml lets every `helm dependency update` take another chart. Helm accepts no digest there
(helm/helm#32133: open, reopened 2026-12-05), so the immutable form is the exact version (rule 2 of §4). The range stays as
a comment, so `--update` can stay inside it.

### Approach

A pure port of Masterminds semver answers "which version would Helm take". `HelmRepoClient` reads `index.yaml` once per
repository and run. pin-helm finds the dependencies, asks `Ctx` for the versions (index or OCI tags), and writes the version
token plus `  # <range>`. C5 uses the same port to turn `--version ~1.2` into an exact version plus digest.

### Upstream facts (checked 2026-12-24; Helm v3.19.0, semver v3.4.0)

| Fact | Source | Consequence |
|---|---|---|
| `loadIndex` calls `SortEntries()` (descending), then the resolver takes the first match | `pkg/repo/index.go`, `internal/resolver/resolver.go` | the order in the file does not matter; pick = maximum |
| `sort.Sort` is not stable; build metadata has no precedence | same | ties: Helm is not deterministic; we take the first listed (D726) |
| Entries with no `urls` or an unparseable version are passed over | resolver l.180ff | same filter; the URLs themselves are never used |
| For OCI, a version that `NewVersion` parses (also `1.2`) is requested as is; tags are listed only for real ranges | resolver, `Tags()` | on OCI `1.2` is exact (B7), on https it is a range (B3) |
| `Tags()`: strict semver only, `_` → `+`, sorted descending | `pkg/registry/client.go` | `chart_versions` + maximum |
| Prerelease rule: v3.4.0 per AND group; v3.3.0 per comparison | `constraints.go`; go.mod: 3.17 and 3.18 use 3.3.0; 3.19, 3.20, 4.0 use 3.4.0 | port v3.4.0 (D725); they differ only for ranges such as `>=1.0.0-0 <2.0.0` |
| Chart.yaml goes through sigs.k8s.io/yaml: an unquoted number becomes a string by `FormatFloat(f, 'g', -1, 32)` | `yaml.go` v1.6.0 l.342; real Helm 4.3.2 with 1.0.5, 1.1.7, 1.9.0, 1.10.3 in the repository: `1.0` → 1.10.3, `1.10` → 1.1.7, `"1.10"` → 1.10.3; on OCI `1.10` asks for tag `1.1` | such a version is skipped (D747, B35) |
| In `index.yaml` an unquoted number as `version`, or a duplicate key, makes Helm refuse the whole index; entries without `name` or with another `type` are dropped; JSON has its own path (`json.Valid`) | `loadIndex`, `Validate`; the same Helm run | D748, T9a, T9b |
| saphyr 0.3.3 holds all tokens of a flow collection that may be a key (root, list item, own line) before its first event | `scanner.rs` l.866; measured: 8 MiB of `[0,0,…]` need 1 GiB, with the feed limit 32 MiB | JSON goes to `serde_json`, YAML gets a feed limit (D749) |
| tower-http 0.6.11 re-applies the original headers on every hop; reqwest 0.12.28 compares only with the previous URL | `follow_redirect/mod.rs`, `redirect.rs` l.239 | A→B→B would send the login to B; fixed by `redirect-auth`, tested here (T12) |
| Helm's HTTP getter sets `DisableCompression: true` | `pkg/getter/httpgetter.go` | gzip is never required; it only saves traffic |
| Helm reads `Chart.yaml` and `requirements.yaml` only | `pkg/chart/loader/load.go` | no `.yml` globs |
| The `Chart.lock` digest covers the requirements; any changed requirement, even `~1.2` → the locked `1.2.5`, makes `helm dependency build` fail (`out of sync`) | `manager.go` `Build` | the follow-up is needed after every edit |

Live sizes (identity / gzip bytes): bitnami 27 732 351 / 1 447 012 (302 from charts.bitnami.com to repo.broadcom.com);
prometheus-community 7 026 918 / 372 246; grafana 4 149 352 / 290 801; argo 1 753 881 / 171 409; ingress-nginx
187 982 / 20 906. gitlab 2 198 707, elastic 668 406 and jetstack 475 582 ignore gzip. The default `limits.response-mib = 32`
fits all of them; bitnami is at 26.4 MiB.

Differences from the brief and the spec row, decided here: relative `urls` are not resolved, because M8b downloads no chart
(D729); gzip is an optimisation, not a need (D723); the `.yml` variants are dropped (D727).

### Decisions

| # | Choice | Rationale | Rejected alternative |
|---|---|---|---|
| D721 | Kind `chart-dependency` covers `dependencies[]` of the first document of `Chart.yaml` and `requirements.yaml`, whatever `apiVersion` | Helm parses the field in both | check `apiVersion`: hides rows, no gain |
| D722 | `helm-repo` implies `oci` and `yaml` | every user needs OCI dependencies too; all `cfg(any(oci, gitlab))` gates keep working | an independent feature: about 12 more cfg edits and matrix legs for a build nobody makes |
| D723 | gzip through `reqwest/gzip`, on for the Helm client only (`.no_gzip()` elsewhere) | 19× less traffic for bitnami; the size cap counts decoded bytes; no decoder code of our own | identity only (no new crates): 19× the traffic; own `flate2` loop: more code |
| D724 | Constraints are a line-by-line port with the upstream regexes and test tables, on the existing `regex` crate | Helm's quirks are the specification | the `semver` crate: Cargo semantics (`1.2.3` means `^1.2.3`), no `\|\|`, no hyphen range |
| D725 | v3.4.0 prerelease rule | current Helm (3.19, 3.20, 4.0) | v3.3.0: older Helm |
| D726 | Precedence ties: the first listed version | deterministic; equals Go's order for ≤ 12 entries (insertion sort) | unresolved: blocks valid charts |
| D727 | Default globs `**/Chart.yaml`, `**/requirements.yaml` (vendored subcharts included, as D134) | what Helm reads; one rule for both kinds | `.yml`: Ansible's `requirements.yml` |
| D728 | Exact (`ok`, no request): one non-wildcard `=`/bare constraint; on OCI also everything `is_helm_exact` | Helm resolves both to one version (on https without regard to build metadata: `1.2.7+b1` names no unique build; README) | verify that it exists: a request for each pinned line |
| D729 | Index `urls` are only tested for "non-empty" | nothing is downloaded; hostile URLs are never followed | resolve them now: dead code |
| D730 | A pick without three numbers (`1.2`) → `unresolved (index version is not N.N.N)` | written, it would be a range again | complete it with `.0`: a guess |
| D731 | The comment goes to the line end through `trailing_comment`, only if that position is outside every token and every flow collection; an existing comment → D30's skip | spec §3 rule 1: never inside a flow collection, after its closing bracket is fine | append after a comment: D30 forbids it; amend the spec for multi-line flow lists: rare, no need |
| D732 | Two dependency versions on one line → ranges are skipped | `# ~1.2, ^3` would read as one constraint | comments by position |
| D733 | A comment is a recorded range iff it is the line's only comment, parses, is not exact, and the current version satisfies it | `# 42` or a note is never misread | parse only: `# 42` would give "no match" |
| D734 | `--update` without a recorded range: same major, stable, higher; `--update-major` lifts it. `created` feeds the age guard; OCI has no dates (as D94) | D21 | never bump |
| D735 | First pins have no age guard | they write what Helm would take now (as D93) | guard: the pin would differ from Helm |
| D736 | Reference and ignore key: `{repo url}/{name}:{version}`; OCI: `ChartRef::canonical`; `old`/`new` = the version tokens | patterns like the image kinds | without the URL: ambiguous |
| D737 | A URL with userinfo → `skipped (repository URL must not contain credentials)`. ∀ skip reasons: the reference holds the URL only if `RepoUrl::parse` or `ChartRef::parse` accepted it, else it is `{name}:{version}` | a query, a fragment or `git+https://u:p@h` can hold a token too, and early skips come before the URL check | send them as Helm does; special-case userinfo only: leaks `?token=` |
| D738 | Credentials only from global `[hosts]` `helm-repo`, https only, exact `host[:port]`; http with a binding of the same host name is refused before any request | D108, §14.1 l.2217; fail closed also when the variables are unset | anonymous fallback: hides a mistake |
| D739 | Redirects by the registry rule as fixed on `redirect-auth`: anonymous requests may cross origins, no credential reaches another origin over any number of hops, never https → http, at most 10 | bitnami (anonymous) needs cross-origin; one rule in one place | same origin only: breaks bitnami; an own redirect loop here: a second copy of the rule |
| D740 | Memo per index URL, parsed, errors included, no disk cache | D19; ten bitnami dependencies = one download and one parse | per chart |
| D741 | Fixed cap of 200 000 versions per index | bounds memory next to the byte cap; bitnami is far below | configurable: no need known |
| D742 | C5 range: pinned iff `--version` is editable and the chart word has no tag and no digest; else the old skip text | two versions in one command stay an owner matter | resolve all |
| D743 | C5: the range is not recorded (reason `--version ~1.2 -> 1.2.7`) | spec §3 rule 1 keeps the version inline; a script line has no safe comment place in every YAML style. The owner is told, with the opt-out `update = false` | keep skipping: the line stays unpinned |
| D744 | `Location::helm_chart(url, name)`, kind `Registry` | trust entries match host and path as for charts | a new `LocationKind`: every consumer changes |
| D745 | The follow-up directory is shell-quoted | people paste the command; directory names are repository input | print raw |
| D746 | `HelmTarget` wraps `ValuesTarget` and `DepTarget` | one plugin, two file families | a `Dep` variant in `ValuesTarget`: wrong name |
| D747 | A plain version that YAML reads as a number, and Go writes back with another text (`1.0`, `1.10`, `010`, `1e3`), → `skipped (unquoted number; quote the version)`, https and OCI | Helm takes another range than the reader sees: `1.0` read as text gives 1.0.5, Helm takes 1.10.3 | raw text: a silent downgrade; Go's value: pins `1.10` to 1.1.7, which nobody meant |
| D748 | The index parser drops and refuses what Helm drops and refuses, where it can change the pick (T9a). Not checked: unknown fields, `maintainers` and `dependencies` of an entry, duplicate keys elsewhere | a silently skipped entry lowers the pick | full strictness: needs the whole schema |
| D749 | A text that starts with `{` is JSON only (`serde_json`, filtered while reading); the YAML pass reads through a feed that stops after 256 Ki characters without an event | bounds memory: 8 MiB of `[0,0,…]` take 1 GiB of tokens, 32 MiB with the limit | a YAML flow index that is not JSON: Helm reads it, we refuse it; no known tool writes one |
| D750 | Two `dependencies` lists in one file → every item of both is `skipped (duplicate key)`; also when the second one is null | Helm takes only the last list, so a pin in the other one is reported but never used (review-2 L4) | mark only items with the same index: the rest of a longer first list was pinned. Not seen: a second list written `[]` |
| D751 | A name with `/` on an https repository → `skipped (unparseable reference)` | the index drops such entries (D748), and `repository: https://r` with `name: x/redis` counted as own under the entry `r/x` (review-2 L6) | compare trust with the repository path only: a second rule for one kind |
| D752 | `--debug`: a `WWW-Authenticate` value, or the URL of a failed redirect hop, that repeats a credential of its request is printed as `REDACTED`: the value of `Authorization`, `PRIVATE-TOKEN` or `JOB-TOKEN`, the password of a Basic login, and the `refresh_token` of a token request | the README promises that no secret is shown; a server may echo the login into a public CI log (review-3 L2). All or nothing: replacing only the match would show where a short password occurs | the scheme only: loses `realm`, `service` and `scope` of honest servers, and a `Bearer` challenge can echo as well. Not covered: a server that encodes the login differently |
| D753 | Of a `helm-repo` login only the password is a secret; the user name is not taken out of the helper environment or of debug lines | a user name such as `admin` may equal the value of an unrelated variable a helper needs (`AWS_PROFILE`) | treat both alike (review-3 N3). README: put a token into `password-env` |
| D754 | One index is parsed at a time, each with its own 30 s | memory of one parse instead of up to four, and no time budget shared between parses (review-2 L1) | parallel parses. Cost: N hostile repositories hold up a run for N × 30 s (README, no limit for the run) |

### Gate

| Principle | Result |
|---|---|
| Tests first, planted violations | PASS: every task names them |
| Existing tests preserved | PASS: changes named in T7, T17a, T24 with their reason |
| JSON v1, statuses, exit codes | PASS: one new `kind` value |
| D38, no process env below the binary | PASS: `Ctx::helm_versions`; env values arrive through `ResolverEnv` |
| No new dependencies | **VIOLATION** (T1): `reqwest/gzip` is expected to add async-compression, compression-codecs, compression-core, flate2, miniz_oxide, crc32fast and adler2 (read from the manifests, not resolved; T1 records the `Cargo.lock` diff). Need: spec row and brief ask for gzip. Simpler alternative: identity only (D723). Accepted in the plan review: spec §10 names gzip, and all seven are allowed by `deny.toml` (MIT). `flate2` is also a dev-dependency (T11), already in the tree. T1 runs `cargo deny check bans licenses sources` (gate.sh does not) |
| No secret in output (D125) | PASS: T8, T10, T11, T12, T16a test it |
| Byte-exact, idempotent | PASS: P1, P2 |
| ≤ 50 production lines per task | PASS except T9a and T15 (≤ 90) and T9b (≤ 70), one state machine or visitor each |

### Files to read first

`crates/pin-core/src/oci/{chart.rs,chart_decide.rs}`, `net/http.rs` l.1–230, `oci/registry.rs` l.570–720 and l.1142–1163,
`run.rs` l.629–770 and l.1243–1425, `edit.rs` l.60–190, `yaml.rs` l.40–135 and l.752–815, `ver/age.rs` l.115–175;
`crates/pin-gitlab-ci/src/helm_oci.rs`; `crates/pin-helm/src/lib.rs`, `crates/pin-helm/tests/common/mod.rs`; `crates/pin-core/tests/{redirects.rs,tls.rs,tls_support/mod.rs}`;
`crates/pin-toolkit/src/{enable.rs,defaults.rs}`, `lib.rs` l.285–330 and l.955–985; upstream: Masterminds/semver v3.4.0
`constraints.go`, `constraints_test.go`, `version.go`.

### Type checking

`cargo check` after each GREEN; clippy with `-D warnings` and the feature matrix at joins. Expected rejections: a
non-exhaustive `match` on `HelmTarget`; a `Selection` literal without `aliases`; a raw client used from pin-helm.

### Testing strategy

| Layer | Covers | Needs |
|---|---|---|
| Unit, pure (`ver::semver`, `helmrepo::{url,index}`, `pin-helm::deps`) | grammar, picks, discovery, skips | nothing |
| Client (`tests/helm_repo.rs`, wiremock) | HTTP, size, gzip, redirects, credentials, TLS, memo | loopback, `tls_support` |
| Plugin (`pin-helm/tests/deps.rs`, `pin-gitlab-ci/tests/plugin.rs`) | behaviour rows through `DynPlugin::plan` | loopback fakes |
| Binary (`pin-toolkit/tests/helm_deps.rs`) | config, globs, exit codes, JSON | loopback, scratch directory |
| Live (T26, by hand) | real indexes; `helm dependency update` on written Chart.yaml files | network, `nix shell nixpkgs#kubernetes-helm` |

### Behaviour table

Repository `https://r/x` holds `redis` 1.2.5, 1.2.7, 1.3.0-rc.1, 1.9.0, 2.0.0. The follow-up is on every pinned or updated H1 row.

| # | Input | Result | Test |
|---|---|---|---|
| B1 | `version: ~1.2` | `version: 1.2.7  # ~1.2`, pinned | T17b |
| B2 | `version: "~1.2"` | `version: "1.2.7"  # ~1.2` | T17b |
| B3 | `version: 1.2` (https, unquoted) | `version: 1.2.7  # 1.2` | T17b |
| B4 | `*`; `>=1 <2`; `1.x`; `^1 \|\| ^3`; `1.2 - 1.4` (`*` and `>` in quotes) | 2.0.0; 1.9.0; 1.9.0; 1.9.0; 1.2.7 | T17b |
| B5 | `1.2.7`, `v1.2.7`, `=1.2.7` | ok, no request | T17a |
| B6 | `oci://h/p`, `~1.2` | from the tag list, same output | T18 |
| B7 | `oci://h/p`, `1.2` | ok, no request | T18 |
| B8 | `>=1.3.0-0 <1.4.0` | 1.3.0-rc.1 | T17b |
| B9 | `~9` | unresolved `no version of redis matches ~9` | T17b |
| B10 | the chart is not in the index | unresolved `chart redis not in index.yaml` | T17b |
| B11 | no `repository`, empty, `file://…` | skipped `local chart` | T16a |
| B12 | `git+https://…`, another scheme, query, fragment | skipped `unsupported repository URL` | T16a |
| B13 | `@x` or `alias:x`, not configured | skipped `unknown alias` | T16a |
| B14 | `@stable` configured | as its URL | T15, T24 |
| B15 | no version or empty; `foo` | skipped `no version`; `unparseable version` | T16a |
| B16 | `{{ … }}` in name, version or repository | skipped `templated` | T16a |
| B17 | `version: &v ~1.2`; `version: *v`; `<<` in the item | skipped `anchored value`; `alias or tag`; `merge key` | T16a |
| B18 | `version: ~1.2 # note` | skipped `existing comment; pinning would lose constraint ~1.2` | T16a |
| B19 | two ranges on one line | both skipped `several versions on one line` | T16b |
| B20 | the line end is inside a multi-line string or a flow collection that is still open | skipped `no safe place for comment` | T16b |
| B21 | escaped, multi-line or block version | skipped `escaped or multi-line version` | T16a |
| B22 | `https://u:p@h/x`; no `name`; a key given twice | skipped `repository URL must not contain credentials`; `no name`; `duplicate key` | T16a |
| B23 | `http://h` with a `[hosts]` helm-repo binding for `h` | unresolved, 0 requests (T12 text) | T12, T17b |
| B24 | `--update`: (a) `1.2.5  # ~1.2` → 1.2.7, comment kept; (b) `1.2.7  # ~1.2` → ok; (c) `1.2.5` → 1.9.0; (d) `1.2.5` with `--update-major` → 2.0.0; (e) `1.9.0  # ~1.2` (outside its range) → ok; (f) `~1.2` → as B1; (g) `1.2.5  # note` → 1.9.0 | | T19 |
| B25 | `--update --min-age-days 14`, newest too young / undated + `block` | the next older one; none left: skipped with the texts of `pick_dated` | T19 |
| B26 | the highest match is written `1.2` in the index | unresolved `index version is not N.N.N` | T17b |
| B27 | rule `style = "off"` | skipped `pinning off by {rule}`, 0 requests | T17a |
| B28 | `helm install r oci://h/c --version ~1.2` | `oci://h/c@sha256:… --version 1.2.7`, pinned, reason `--version ~1.2 -> 1.2.7` | T7 |
| B29 | `--version '>=1 <2'`, `--version=^1` | the word's quoting kept | T7 |
| B30 | `--version` not editable; the chart word has a tag or digest | skipped `version range …`, as today | T7 |
| B31 | the picked version has build metadata | `--version 1.2.7+b1`, digest of tag `1.2.7_b1` | T7 |
| B32 | index 404 / too large / not YAML | unresolved; the other rows of the file are still written | T11, T17b |
| B33 | three dependencies from one repository | one request | T13 |
| B34 | second run on any output | 0 edits | T25 |
| B35 | unquoted `1.0`, `1.10`, `010`, `1e3`, https and `oci://` | skipped `unquoted number; quote the version`, 0 requests | T16a, T17a |
| B36 | `"1.10"`; unquoted `1` | by their text: unresolved `no version of redis matches 1.10`; `1.9.0  # 1` | T17b |
| B37 | `oci://h/p/` (Helm: `invalid repository "p//redis"`) | skipped `unsupported repository URL` | T16a |
| B38 | `- {name: redis, version: ~1.2, repository: https://r/x}` | the comment goes after `}` | T17b |
| B39 | Chart.yaml is not valid YAML | per-file error, exit 2; other files written | T24 |

### Properties (∀ fixture × mode {pin, update} × {LF, CRLF})

- P1: outside the version tokens and the inserted comments, the output is byte-equal to the input.
- P2: a second run plans 0 edits.
- P3 (`pinned_versions_are_exact`): every written version satisfies `Constraint::parse(v).is_exact()`.
- P4: re-parsed, the output equals the input except at `dependencies[i].version`.
- P5: ∀ pinned row, `Constraint::parse(comment)` matches the new version.

### Snippets

```rust
// ver/semver.rs (pure, ungated)
/// A lenient Masterminds v3.4.0 version; equality is textual, order is `precedence`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version { major: u64, minor: u64, patch: u64, pre: String, parts: u8, text: String }
impl Version {
    pub fn parse(s: &str) -> Option<Version>;            // ≤ 256 bytes, same set as is_helm_exact
    pub fn as_str(&self) -> &str;                        // as written
    pub fn is_full(&self) -> bool;                       // three numbers written
    pub fn is_stable(&self) -> bool;                     // no prerelease
    pub fn precedence(&self, o: &Version) -> Ordering;   // build metadata ignored
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constraint { any: Vec<Group>, text: String }
struct Group { all: Vec<Cmp>, pre: bool }                // pre = some comparison names a prerelease
struct Cmp { op: Op, con: Version, dirty: bool, minor_dirty: bool, patch_dirty: bool }
enum Op { TildeOrEqual, Not, Gt, Lt, Ge, Le, Tilde, Caret }
impl Constraint {
    pub fn parse(s: &str) -> Option<Constraint>;
    pub fn matches(&self, v: &Version) -> bool;
    pub fn is_exact(&self) -> bool;                      // one group, one TildeOrEqual, !dirty
    pub fn as_str(&self) -> &str;
}
// regex parts, upstream verbatim except \s
const OPS: &str = r"=||!=|>|<|>=|=>|<=|=<|~|~>|\^";
const CV: &str = r"v?([0-9|xX*]+)(\.[0-9|xX*]+)?(\.[0-9|xX*]+)?(-([0-9A-Za-z\-]+(\.[0-9A-Za-z\-]+)*))?(\+([0-9A-Za-z\-]+(\.[0-9A-Za-z\-]+)*))?";
// hyphen range: groups 1 and 11 -> ">= {1}, <= {11} ", replacen(.., 1) per match

pub struct Dated { pub version: Version, pub created: Option<i64> }
impl Dated { pub fn list(vs: &[(String, Option<i64>)]) -> Vec<Dated>; }   // unparseable dropped, order kept
pub fn highest_match<'a>(c: &Constraint, vs: &'a [Dated]) -> Option<&'a Version>;  // first listed on ties
pub enum Bump { Keep, To(Version), Blocked(String) }
/// Candidates: `recorded` (when `cur` satisfies it) or stable ∧ (same major ∨ allow_major);
/// always > `cur`. The age guard and its texts as `age::pick_dated`.
pub fn pick_update(cur: &Version, recorded: Option<&Constraint>, vs: &[Dated],
                   u: &UpdatePolicy, now_unix: i64, host: &str) -> Bump;

// run.rs (ungated types)
#[derive(Clone)] pub struct BasicAuth { pub user: String, pub password: String }   // Debug: "BasicAuth(..)"
// ResolverEnv: /// `[hosts]` helm-repo bindings by `host_key`; `None`: a variable is unset or empty.
pub helm_repos: BTreeMap<String, Option<BasicAuth>>,
// BaseUrls (test-support): pub helm: BTreeMap<String, String>   // host_key -> base
#[cfg(feature = "helm-repo")]
pub async fn helm_versions(&self, repo: &RepoUrl, chart: &str) -> Result<Vec<(String, Option<i64>)>, String>;

// helmrepo/url.rs
pub struct RepoUrl(reqwest::Url);
pub enum RepoUrlError { UserInfo, Unsupported }
impl RepoUrl {
    pub fn parse(s: &str) -> Result<RepoUrl, RepoUrlError>;
    pub(crate) fn index_url(&self) -> reqwest::Url;
    pub fn host_key(&self) -> String;
    pub fn is_https(&self) -> bool;
}

// helmrepo/index.rs
pub(crate) const MAX_VERSIONS: usize = 200_000;
pub(crate) struct Index(HashMap<String, Vec<(String, Option<i64>)>>);
pub(crate) fn parse(text: &str) -> Result<Index, String>;
// First non-blank character (after a BOM) is '{' -> json(text), else yaml(text).
// yaml: Root -(key "entries")-> Entries -(key chart)-> List -(item)-> Item -(name|type|version|created|urls).
// Every other value: skip(depth) until its end event. Depth > yaml::MAX_DEPTH, a key seen twice, an alias or
// `<<` on this path, or a plain `version` with yaml::is_number: error.
/// Both forms, on the end of an item: the entries Helm keeps.
fn keep(name: &str, kind: &str, version: &str, has_urls: bool) -> bool;
// = name non-empty without '/' ∧ kind ∈ {"", "application", "library"} ∧ version.len() ≤ 256
//   ∧ is_helm_exact(version) ∧ has_urls
/// Characters the YAML parser may read without giving an event (it buffers a whole flow collection).
const MAX_PENDING: usize = 256 * 1024;
struct Feed<'a> { chars: std::str::Chars<'a>, pending: Rc<Cell<usize>>, cut: Rc<Cell<bool>> }
// next(): cut -> None; pending == MAX_PENDING -> cut = true, None; else pending += 1 and the next character.
// Parser::new_from_iter(feed). The event loop, for every item (event or error) first: cut -> error "flow collection
// or scalar too large" (the buffered events still arrive after the cut); then pending = 0.
// json: DeserializeSeed for root, `entries` map, item list; the seed holds `&Cell<usize>`, one count per index;
// each list element is read as Option<JsonItem>, counted, tested by `keep`, then dropped or pushed. Every
// serde_json error -> the fixed text (a flag in the seed tells the count cap apart).
#[derive(Deserialize)]
struct JsonItem { name: Option<String>, #[serde(rename = "type")] kind: Option<String>,
                  version: Option<String>, created: Option<String>, urls: Option<NonEmpty> }
struct NonEmpty(bool);                                   // a seq visitor that ignores the elements

// yaml.rs
/// A plain scalar that Go's YAML reads as a decimal number: `[-+]?(\.\d+|\d+(\.\d*)?)([eE][-+]?\d+)?`.
pub fn is_number(plain: &str) -> bool;
/// Whether Helm gets such a number back with the same text (`FormatInt`, `FormatFloat(f, 'g', -1, 32)`).
pub fn number_keeps_text(plain: &str) -> bool {
    if plain.bytes().all(|b| b.is_ascii_digit()) { return plain.len() == 1 || !plain.starts_with('0'); }
    plain.parse::<f32>().is_ok_and(|f| (1e-4..1e6).contains(&f) && f.to_string() == plain)
}
/// Byte ranges, brackets included, of the outermost flow collections, in order.
pub fn flow_spans(text: &str, opts: ScanOpts) -> Result<Vec<Range<usize>>, ScanError>;

// helmrepo/client.rs
pub(crate) struct HelmRepoClient { http: reqwest::Client, net: Net, limits: Limits, auth: BTreeMap<String, Option<BasicAuth>> }
impl HelmRepoClient { pub(crate) async fn index(&self, repo: &RepoUrl) -> Result<Index, String>; }

// oci/chart_decide.rs: (version, digest); the caller has checked the policy (style)
pub async fn decide_chart_range(ctx: &Ctx, c: &ChartRef, range: &Constraint) -> Result<(String, String), Skip>;

// pin-gitlab-ci/src/helm_oci.rs, instead of l.84–86
if let Some(v) = wanted.filter(|v| !is_helm_exact(v)) {
    let editable = version.as_ref().is_some_and(|t| t.span.is_some());
    let free = editable && c.tag.is_none() && c.digest.is_none();
    let Some(range) = free.then(|| Constraint::parse(&v)).flatten() else {
        return f.skipped(Skip::new(ReasonClass::Policy, format!("version range {v}")));
    };
    return match decide_chart_range(ctx, &c, &range).await {
        Err(s) => f.unresolved(s),
        Ok((p, digest)) => {
            let new = ChartRef { digest: Some(digest), ..c };
            written(f, src, t, &new, Done::Pinned, Some((v, p)))
        }
    };
}

// pin-helm/src/deps.rs
pub fn is_deps_file(path: &Path) -> bool;                // file name Chart.yaml | requirements.yaml
pub enum Repo { Index(RepoUrl), Oci(ChartRef) }
pub enum DepTarget {
    Dep { line: usize, start: usize, end: usize, name: String, repo: Repo, version: String,
          constraint: Constraint, recorded: Option<Constraint> },
    Skip { line: usize, start: usize, reference: String, old: String, reason: Cow<'static, str> },
}
pub fn discover(text: &str, aliases: &BTreeMap<String, String>) -> Result<Vec<DepTarget>, ScanError>;
/// `{repo}/{name}:{version}`, or `{name}:{version}` when the written repository was not accepted (D737).
fn reference(repo: Option<&Repo>, name: &str, version: &str) -> String;
```

Order of the checks for one item (the repository is parsed before the first one, but only for `reference`): merge key →
duplicate key → templated → alias or tag → no name → no version → anchored → token not verbatim → unquoted number →
repository (local, alias, userinfo, unsupported, chart reference) → constraint parses →
exact: `Dep` → several versions on one line → existing comment → no safe place → `Dep`.

### Security checklist (T27)

1. Credentials: only from the global `[hosts]` table; only to https; exact host and port; no other origin gets them over
   any number of redirect hops (rule of `redirect-auth`, chains tested in T12); not in `Debug`, trace, errors,
   rows, JSON or the credential-helper environment.
2. http: refused with a binding for the host name; otherwise anonymous (the same exposure as Helm).
3. Size and time: decoded bytes ≤ `limits.response-mib`; versions ≤ 200 000; depth ≤ 256; version ≤ 256 bytes; at most 256 Ki
   characters buffered in the YAML parser; one download per repository and run; the timeout and retry limits of `Net`; at most 30 s of YAML parsing for each repository, one after the other (D754), off the runtime thread; no limit for the whole run. A gzip stream that yields no bytes ends at the timeout.
4. Redirects: at most 10, never https → http, no `Referer`; no error or debug line shows the query of a redirect target.
5. Written text: a parsed version plus the user's own range, never a newline; the comment never lands inside a token.
6. A repository chooses the URLs that are requested (as for image hosts today): only GET, the first path ends in
   `/index.yaml`, a redirect may lead to any other path (as for registries), and no response body is echoed.
7. Index `urls`, `digest`, `home` and `icon` are never requested or printed.
8. A row shows a repository URL only after `RepoUrl::parse` or `ChartRef::parse` accepted it (no userinfo, query, fragment).
9. The follow-up command is shell-quoted, then escaped by the report.

### Interactions

- `redirect-auth` (the credential fix in `net/http.rs`) must be merged first; M8b uses its rule and does not repeat it (T0, T12).
- `v1e2a` and `v1e1d` (open branches) edit `plugin.rs`, `follow.rs`, `config/mod.rs`, `pin-toolkit/src/lib.rs` and
  `pin-toolkit/Cargo.toml`: small textual conflicts; whoever merges second rebases.
- M8c (helmfile) reuses `Constraint`, `RepoUrl`, `helm_versions` and `dep_policy` for H4.
- Renovate's `helmv3` manager also edits Chart.yaml. pin-toolkit changes exact versions only with `--update`; a rule with
  `what = "helm:chart-dependency"` and `update = false` leaves that to Renovate.

### Coverage gap (a person checks by hand)

- Agreement with real Helm, and that Helm accepts our output: only T26, by hand (network; Helm from nixpkgs, 4.3.2 at
  planning time; older versions are covered by reading only).
- Spec follow-ups: `ca-file` for `helm-repo` bindings and more than one `[hosts]` kind per host (a `helm-repo` login next to
  a `gitlab` token or an `oci` `ca-file`), lock-aware pins (owner question), C6 classic repositories in scripts, Go's
  unstable tie order.

### Risks

1. saphyr rejects a real index that Go accepts → T26 runs right after join 2; fix in `index.rs` or report.
2. Parsing 28 MB takes long → measured in T26; the limit is 5 s. It runs off the single runtime thread and ends after 30 s. A synthetic block index of 14 MB
   took 2.0 s through `Feed` (release build, busy machine), so bitnami is near the limit.
3. `reqwest/gzip` changes the other clients through feature unification → `.no_gzip()` and its planted test (T1).
4. A legitimate index has one scalar or flow list above 256 Ki characters → T26 shows it; raise `MAX_PENDING`.
5. `redirect-auth` ends with a stricter rule than "follow without credentials" → T0 records it; T12 tests only that no
   other origin gets a login and that anonymous bitnami works.
6. `--check` turns red after an upgrade on unpinned ranges → README "Behaviour changes (M8b)" with the opt-outs.

### Findings of the code reviews that stayed open until the close-out

| Finding | Result |
|---|---|
| review-2 L4 two `dependencies` lists | fixed (D750); a second list written `[]` is not seen |
| review-2 L5 keys Helm reads and we do not report | README, "Not reported" |
| review-2 L6 `/` in a chart name | fixed (D751) |
| review-2 L7 0.2 s for each dependency on 200 000 versions | accepted: availability only, needs a hostile index and a long file |
| review-2 N1 `" 1.2 "` on `oci://` | fixed: a range, as for Helm |
| review-2 N3 order of rows, line of the `policy` line | a test for each |
| review-3 L1 time of hostile repositories | README and checklist 3 (D754) |
| review-3 L2 echoed login in `--debug` | fixed (D752) |
| review-3 L3 README | T28 |
| review-3 N1 permit goes with the parse | kept without a test: no caller gives up while the run goes on |
| review-3 N2 passwords leave the helper environment twice | kept: the front-end also knows the password of a binding without a user; the removal in pin-core is the one that must stay |
| review-3 N3 only the password is a secret | accepted (D753), README |

### Open for the owner

One question: does an existing `Chart.lock` decide the version? Default, implemented here: no, the highest match (D21, a
builder's choice that the owner never confirmed). Example in the overview at the end.

### Review resolution (`$RD/plan-review.md`, verdict REJECT at 661f9f78)

| Finding | Result |
|---|---|
| B1 unquoted numbers | confirmed (`yaml.go` l.342, own Helm 4.3.2 run, https and OCI) → D747, B35, B36, T9a, T16a |
| B2 unnamed tests and snapshots | confirmed → T7 names them; verify `TG '' && TT ''` |
| B3 verify runs 0 tests | confirmed → `--test <file>` in T11–T13, T17b–T19, T25; "0 tests = failed" in the invariants |
| H1 two-hop redirect | confirmed in both crates' sources → fixed on `redirect-auth`, a precondition (T0, D739); chains tested in T12 |
| H2 token in skip rows | confirmed → D737, `reference()` takes only a parsed repository, T16a |
| H3 README test cannot fail | confirmed → `readme_behaviour_changes_m8b` (T28) |
| M1 token buffering | confirmed and measured (8 MiB → 1 GiB); `serde_json` alone does not help for a flow list item inside block YAML → also the feed limit (D749, T9b, T10) |
| M2 one kind per host | documented (T28), follow-up (T29) |
| M3 behaviour changes | added (T28, B39) |
| M4 D21 is no owner rule | corrected in the overview |
| M5 T17 too large | split into T17a and T17b (also T9a/T9b, T16a/T16b) |
| M6 oracle misses the loader | `helm dependency update` on written files, Helm from nixpkgs, not optional (T26) |
| L1 comment in a multi-line flow list | skipped, as spec §3 says (D731, T16b) |
| L2 index differs from Helm | applied, with one correction: an unquoted `version: 1.10` in an index is not read as `1.1`; Helm refuses the whole index (`cannot unmarshal number …`), so we do too (D748) |
| L3–L6 | applied: T11 and checklist 4, 6; `flate2` and `tls_support` in T11, T12; build metadata in D728 and T28; B37 and T22 |
| Question 1 (Chart.lock) | stays with the owner; default: highest match |
| Question 2 (CI range) | decided: rewrite; the owner is informed (D743, T28) |
| Question 3 (gzip crates) | decided: yes (D723) |
| Question 4 (`ca-file` per repository) | decided: later; one TLS test now (T11) |

## Overview for the owner (plain language)

**Problem.** `version: ~1.2` in a Chart.yaml means "any 1.2.x". Tomorrow Helm may take a different chart than today. Helm
allows no checksum in that place, so the safest form is one exact version.

**What it will do**
- `Chart.yaml` and `requirements.yaml`: `version: ~1.2` becomes `version: 1.2.7  # ~1.2`. The old range stays as a comment.
- The version is the one Helm itself would take now, from the repository's `index.yaml` or from the OCI registry.
- `--update` moves to a newer version inside the range in the comment; without such a comment, inside the same major version.
- CI scripts: `helm install … oci://… --version ~1.2` becomes an exact version plus checksum. Today such a line is skipped.
- `@stable`-style names work through `plugins.helm.aliases`; private repositories use a login named in your global config.

**Safety.** `index.yaml` is treated as hostile: size and memory limits, no file text in messages. A login goes only to its own
https host, never to a host it redirects to. The second part needs the separate fix `redirect-auth`, which is merged first.

**What you will notice**
- `--check` can turn red after the upgrade, because Chart.yaml files are now read, including copies under `charts/`. Rules,
  `ignore` or `--pin helm:chart-dependency=off` switch the pinning off. A file that is not valid YAML is an error (exit 2).
- After a change, `helm dependency build` refuses to work until you run the command that the report names:
  `helm dependency update charts/app`. pin-toolkit never writes `Chart.lock`.
- In a CI script the old range is not kept, because there is no safe place for a comment. A later `--update` can therefore go
  from 1.2.7 to 1.9.0. A rule with `update = false` for `gitlab-ci:helm-oci` prevents that.
- `version: 1.10` without quotes is skipped with a hint: Helm reads it as the number 1.1. Write `"1.10"`.
- Seven small new libraries unpack compressed downloads (Bitnami: 1.4 MB instead of 27.7 MB).
- Not yet: an own certificate file for a repository that also needs a login; until then `SSL_CERT_FILE` covers it.

**One question: should an existing `Chart.lock` decide the version?**
Example: Chart.yaml says `~1.2`. `Chart.lock` says 1.2.5, which you deploy today. The newest match is 1.2.7.
- *Default: no.* pin-toolkit writes `1.2.7  # ~1.2`. After `helm dependency update` the lock says 1.2.7 too, so your next
  deployment moves from 1.2.5 to 1.2.7. You would see this in the `Chart.lock` diff. Renovate's pinning does the same.
- *Alternative: yes.* It writes `1.2.5  # ~1.2`. Your deployment stays the same, and only `--update` moves it to 1.2.7. The
  price: pin-toolkit must read a second file next to each Chart.yaml, which means extra work and a change to the design.

The spec says "highest match", but that was the builder's choice, not your answer. The plan uses the default unless you object.

# Plan: K — config consolidation (keys registry, kebab-case rename, config check/schema)
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: consolidate pin-toolkit's configuration surface before M7's user-visible parts (owner O3): one kebab-case rename of every built key, one keys registry `pin_core::keys` that is the single list of key names, env names, flags, defaults, allowed layers, security class and merge rule, and from which `--help`, `config show`, `KNOWN_VARS`, the global-only list, the README tables and the JSON Schema are derived (each with a drift test); strict uniform value parsing on every layer; `config check` and `config schema`; README Security section plus a `--help` notice; `config show` output that is valid TOML; Home-Manager typed options checked against the schema. Inputs (main checkout): `.superpowers/sdd/2026-11-14-config-review/{review,inventory,brief,research,owner-decisions}.md`; `owner-decisions.md` overrides the review's recommendations. READ "Design notes" (below the tasks) first. Base: branch `host-norm` c44e38d (on `main` 2b01231; host-norm took D99, so K's decisions are D100–D124), branch `k-config`, worktree `/home/pallon/projects/pin-ci-images.worktrees/k-config`. Revised after plan review `.superpowers/sdd/2026-11-14-config-review/plan-review-k.md` (H1–H3, M1–M9, L1–L10, N1–N4; see "Plan-review fixes" at the end).

Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Every `cargo test`/`cargo check` in a check uses `--all-features` (plan-review H3): pin-core has `default = []`, so without it `gitlab::`, `net::http`, `oci::` code and every `[[test]]` with `required-features` (oci_decide, retry, …) are neither compiled nor run, and a green check proves nothing. Full gate `bash scripts/gate.sh` only in the checkpoint tasks K.T14, K.T19, K.T26. Commit with `git -c commit.gpgsign=false commit`.
  - RED first: new functions are first added as stubs that return a wrong but well-typed value (empty slice, `Ok(())`, `0`, `""`), so RED is an assertion failure, not a compile error. The commit body says `red seen: <test>: <failure>` and, for each planted violation, `planted: <what> -> red seen`.
  - A property over a registry set is vacuous while the set is empty: every property test is paired with a non-vacuity assertion (a literal criterion list or `assert!(n > 0)`) that is red on the stub.
  - Existing tests stay unchanged except the ones a task names, with the reason. Renaming key names inside an expected string counts as a named change (reason: K rename) and is the only allowed edit to such a line.
  - Exactly one Insta snapshot changes, by exactly one line (K.T4): `crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-images-edge__pin__json.snap` line 27 `re-pinned (moved_tags.floating = quiet)` → `re-pinned (moved-tags.floating = quiet)`. SNAPCHECK: `test -z "$(git diff --name-only --diff-filter=MD 2b01231 -- '*.snap' | grep -vE 'fixture_snapshots__ci-images-edge__pin__json\.snap$')" && test -z "$(git diff --name-only --diff-filter=A 2b01231 -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')" && test "$(git diff -U0 2b01231 -- crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-images-edge__pin__json.snap | grep -cE '^[-+][^-+]')" = 2`. SNAPCHECK and the Cargo.lock diff stay against 2b01231 (host-norm changed no `.snap` and no Cargo.lock — verified at plan review).
  - New dependency: only `schemars = "1"` — root `Cargo.toml` `[workspace.dependencies]` plus `schemars = { workspace = true }` in `crates/pin-toolkit/Cargo.toml` (K.T17). `git diff 2b01231 -- Cargo.lock` adds only schemars and its dependencies (schemars_derive, dyn-clone, ref-cast, ref-cast-impl, serde_derive_internals). Fetching it needs network once; offline → stop and report, do not hand-write a replacement.
  - No compat layer (owner O2/O7): a renamed file key fails as an unknown field (exit 2, today's serde message), a renamed env var gets today's `ignoring unknown environment variable` warning. No "renamed to …" hint code.
  - Off-limits for every task (M7 runs in parallel): `crates/pin-core/src/oci/**` except the two lines K.T4 names in `oci/decide.rs`; `crates/pin-gitlab-ci/src/{shell,helm_cmd,script}.rs`; any file M7 creates. Overlaps that remain are listed in Design notes §I.
  - pin-core never reads the process environment; `pin_core::keys` is data.
  - No secret in output: an error about a `*-env` value never prints the value, and a global-file TOML error never prints the source line (K.T10b).
  - Tests write only under `target/` or `/home/pallon/projects/pin-ci-images/.tmp`; never `/tmp`.
  - README edits only in K.T22/K.T23 (anchors kept: `bash scripts/check-readme-anchors.sh`); spec edits only in K.T24; design-doc edits (branch `vars`) only in K.T25.
  - Production diff ≈ 780 lines, tests ≈ 1100 lines; any task over ≈ 60 production lines is split before starting.

## K: config consolidation (≈ 780 production lines, ≈ 1100 test lines). (branch: k-config; depends: —)

Acceptance: (1) every built key has its kebab-case name from §D.1 and old names fail as unknown (files) or warn as unknown (env); (2) `pin_core::keys::KEYS` is the only list of key names, env names, flags, defaults, layers, class and merge rule, and `KNOWN_VARS`, `GLOBAL_ONLY`, `--help`, `config show`, the README tables and the schema `x-pin-*` fields derive from it, each with a drift test; (3) `--response-mib` help says `default 32`; (4) parsing follows §D.3 on every layer; (5) `config check` and `config schema` work offline, and the committed schemas match the generated output; (6) `config show` output parses as TOML; (7) README `## Security` plus the `--help` notice; (8) HM typed options match the global schema (nix checks); (9) gate.sh, nix-check and SNAPCHECK are green; (10) the security review has no open H/M.

Lanes (dependency order; `∥` = disjoint files, can run in separate worktrees):
A pin-core registry T1 → T2 → T3 → T4 · B pin-core runtime T5 (after T1) · C config T6 (after T1) → {T7 (T3, T4) → T8 (T2) → T9, T10 (T2) → T10b} → T11 (T5, T7, T10b) · D CLI T12 (T3, T6) → T13 · checkpoint T14 · {T15 ∥ T16 ∥ T17} → T18 (T16, T17) · T19 security checkpoint · T20 · {T21a → T21b ∥ T22} → T23 → T24 · T25 (designer, branch vars) · T26.
Parallel-safe file sets: {T2, T3} ∥ T5 ∥ T6; {T12, T13: cli.rs} ∥ {T8, T9: repo.rs} ∥ {T10 → T10b: global.rs} only if each runs in its own worktree and rebases (T8 and T10/T10b also share `tests/config_layers.rs`, different hunks). Serialize on one branch (shared files, plan-review L8): `crates/pin-toolkit/tests/cli.rs` — T7, T8, T12, T13, T14, T16, T18; `crates/pin-toolkit/tests/moved_tags.rs` — T4 → T7 → T8; `crates/pin-toolkit/src/{cli.rs, lib.rs}` — T12 → T13 → T14 → T17; `crates/pin-toolkit/src/config/global.rs` and `tests/config_layers.rs` — T8, T10 → T10b → T11.

- [x] K.T1: `pin_core::keys` skeleton with default and bound constants; the runtime defaults use them (refactor, behaviour preserved). Stubs: `crates/pin-core/src/keys.rs` with the types of §F.1 and the constants of §F.1 `defaults`, all numeric constants `0` and `DEFAULT_GITLAB_HOST = ""`; `pub mod keys;` in `lib.rs`. RED: `keys::tests::runtime_defaults_are_the_consts` asserts `Limits::default()` = (DEFAULT_TAG_LIST_PAGES, DEFAULT_TAG_LIST_MIB, DEFAULT_RESPONSE_MIB), `RetryPolicy::default()` = (DEFAULT_RETRY_ATTEMPTS, DEFAULT_RETRY_AFTER_MAX_SECS, DEFAULT_RETRY_BUDGET_SECS, DEFAULT_RETRY_BASE_MS, DEFAULT_RETRY_CAP_MS) and `GitlabEnv::default().primary` = the `from_vars` result with no primary, no `GITLAB_URI`, no `CI_SERVER_HOST` = DEFAULT_GITLAB_HOST, plus the literal criterion `DEFAULT_RESPONSE_MIB == 32 && DEFAULT_CONCURRENCY == 4 && DEFAULT_GITLAB_HOST == "gitlab.com"` → red on the stub. GREEN: real values (§F.1); `Limits::default` (run.rs l.565-572), `RetryPolicy::default` (net.rs l.31-41), `GitlabEnv` default (run.rs l.140-150, `primary`) and the `from_vars` fallback (run.rs l.265, `unwrap_or_else(|| "gitlab.com"…)`) and the reqwest client builder timeout (net/http.rs:187, compiled only with `oci`/`gitlab`) read the constants (line refs as of host-norm c44e38d; cite the fn names if they moved); pin-toolkit `config/mod.rs`: `MAX_TAG_LIST_PAGES`, `MAX_LIMIT_MIB` become `pub use pin_core::keys::{MAX_TAG_LIST_PAGES, MAX_LIMIT_MIB}` (u32 on both sides), `DEFAULT_CONCURRENCY` becomes `pub const DEFAULT_CONCURRENCY: usize = keys::DEFAULT_CONCURRENCY as usize;` (plan-review L1: config/mod.rs and the fold use `usize`/`Option<usize>`, keys has `u64`; a re-export would change the type). Call sites unchanged. Evidence: `cargo test --workspace --all-features` before and after shows the same pass count. Planted: (a) `Limits::default().response_mib` back to a literal `8` -> runtime_defaults_are_the_consts red; (b) the run.rs l.265 fallback back to `"gitlab.com".into()` with the constant set to `"gitlab.example"` -> red.
  files: crates/pin-core/src/{keys.rs (new), lib.rs, run.rs, net.rs, net/http.rs}, crates/pin-toolkit/src/config/mod.rs · forbidden: crates/pin-core/src/oci/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib keys:: && cargo test -p pin-core --all-features --lib keys:: && cargo check -p pin-core --all-features --all-targets && cargo test -p pin-toolkit --all-features --lib config::` (the no-feature run proves `keys` needs no feature; `--all-features` compiles the net/http.rs edit, plan-review H3) · depends: —

- [x] K.T2: `KEYS` entries for every file-settable key (new names, §D.1 rows 1–31) plus the name constants `keys::name::*`. Stubs: `pub static KEYS: &[Key] = &[];`, `pub mod name {}` empty, `pub fn get(name) -> Option<&'static Key> { None }`. RED: `keys::tests::file_keys_are_the_renamed_set` compares `{k.name : k.layers ∩ (GLOBAL|REPO) ≠ ∅}` with the literal criterion list of §D.1 rows 1–31 → red (empty). Then the properties (green with GREEN, each with the non-vacuity guard `KEYS.len() >= 31`): `names_are_kebab_and_unique` (∀k: every segment of `k.name` matches `^[a-z0-9]+(-[a-z0-9]+)*$` or is a template `<host>`/`<id>`/`<kind>`/`<name>`; names distinct), `env_follows_leaf_rule` (∀k with env and `k.name ∉ ENV_EXCEPTIONS` (§D.2): `env = "PIN_TOOLKIT_" + SCREAMING(env_leaf(k))`, `env_leaf` = last segment, prefixed by the table name for tables in `PREFIXED_TABLES = ["moved-tags"]`; ∀ (name, env) ∈ ENV_EXCEPTIONS: `get(name).env == Some(env)`; plan-review M3), `envs_are_unique`, `flags_follow_leaf_rule` (∀k with flags: `flags[0] = "--" + leaf(k)` unless `k.name ∈ FLAG_EXCEPTIONS` (§D.2); ∀ Bool k with two flags: `flags[1] = "--no-" + leaf(k)`), `defaults_fit_their_kind` (Int default in [min,max]; Enum default ∈ values). GREEN: entries via the `const fn key(..)` constructor of §F.1, one line per field group. Planted: (a) set the env of `moved-tags.git-exact` to `PIN_TOOLKIT_MOVED_GIT_EXACT` -> env_follows_leaf_rule red; (b) set `limits.response-mib` default to `Int(8)` with max 4 -> defaults_fit_their_kind red.
  files: crates/pin-core/src/keys.rs · forbidden: crates/pin-core/src/oci/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features --lib keys::` · depends: K.T1

- [x] K.T3: `KEYS` entries for env/CLI-only settings (§D.1 rows 32–40) and `keys::env_names()`. RED: `keys::tests::env_names_are_the_known_set` compares `env_names()` with the literal criterion set of §D.1's env column (28 names = today's 21 — which already include `PIN_TOOLKIT_CONFIG`, `PIN_TOOLKIT_DEBUG`, `PIN_TOOLKIT_ONLY`, `PIN_TOOLKIT_SKIP`, `PIN_TOOLKIT_VERBOSITY` — with `MOVED_*` → `MOVED_TAGS_*`, plus the 7 new `limits.*` ones; plan-review L10) → red (T2 has only file keys). GREEN: the rows; `pub fn env_names() -> impl Iterator<Item = &'static str>`. The T2 properties now also run over these rows. Planted: (a) drop the `debug` row -> env_names_are_the_known_set red.
  files: crates/pin-core/src/keys.rs · forbidden: crates/pin-core/src/oci/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features --lib keys::` · depends: K.T2

- [x] K.T4: pin-core reason texts name keys through `keys::name` constants (review H3). RED: `moved::tests::reasons_name_registry_keys` — ∀ (class, family) ∈ {Floating, Exact}×{Git, Image} and a rule hit: the reason's key part (`text.split(" = ").next()`, for rules the part before `[`) satisfies `keys::get(..).is_some()`; plus `ver::age` test asserting the blocked text contains `keys::name::PIN_RELEASE_AGE_UNKNOWN` and `gitlab::tests::releases_forbidden_names_the_key` asserting `RELEASES_FORBIDDEN.contains(keys::name::PIN_RELEASE_AGE_RELEASES)` → red. GREEN: moved.rs l.189 `format!("{}[{i}]", name::MOVED_TAGS_RULES)`, moved.rs l.193-196 class → `name::MOVED_TAGS_{FLOATING,GIT_EXACT,IMAGE_EXACT}` and `format!("{key} = {}", a.as_str())`; ver/age.rs:149 `format!("release age unknown ({host}; {} = block)", name::PIN_RELEASE_AGE_UNKNOWN)` and its doc l.156; gitlab.rs:82 literal `… or set pin.release-age-releases = false`; **overlap** oci/decide.rs:100 same format as age.rs and the comment at l.86 (2 lines; M7 does not edit decide.rs); doc comments run.rs l.31-66, git.rs:17, gitlab.rs:341, moved.rs:82, crates/pin-gitlab-ci/src/policy.rs:137,145,147, crates/pin-core/Cargo.toml:20 (M7 also edits this file: `[[test]] oci_chart`, other hunk). Identifiers stay (`ctx.update.enabled` decide.rs:71, policy.rs:173, `min_days` ver/age.rs:98-102 are Rust names, not key texts; the K.T20 patterns do not match them). Existing tests changed (reason: K rename of the key inside the expected text, nothing else): moved.rs unit tests l.422-545, 639-680 (incl. host-norm's `rule_matches_the_host_lowercased_only`: `moved_tags.rules[0]`, `moved_tags.floating = quiet`); ver/age.rs tests l.238, 301 and the test doc l.400; gitlab.rs:1400 (expected text in the test module); crates/pin-core/tests/oci_decide.rs (8 lines); crates/pin-gitlab-ci/tests/plugin.rs (the 13 `moved_tags.`/`release_age.` expectations); crates/pin-toolkit/tests/moved_tags.rs reason expectations only (file inputs change in K.T8, env names in K.T7); the one snapshot line (Invariants). Planted: (a) revert the moved.rs l.196 class format to `moved_tags.{key}` with snake keys -> reasons_name_registry_keys red.
  files: crates/pin-core/src/{moved.rs, ver/age.rs, gitlab.rs, git.rs, run.rs, oci/decide.rs (l.86, l.100 only)}, crates/pin-core/Cargo.toml, crates/pin-gitlab-ci/src/policy.rs (docs l.145,147), tests named above, the snapshot · forbidden: other oci/** files, crates/pin-gitlab-ci/src/{shell,helm_cmd,script}.rs · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && cargo test -p pin-gitlab-ci --all-features && cargo test -p pin-toolkit --all-features --test moved_tags --test fixture_snapshots` (without `--all-features` neither `gitlab::tests` nor tests/oci_decide.rs run, plan-review H3) · depends: K.T3

- [x] K.T5: pin-core takes the HTTP timeout and the credential-helper timeout from `NetConfig` (O5 plumbing). Stubs: `NetConfig { timeout: Duration, helper_timeout: Duration, .. }` defaulting to `DEFAULT_HTTP_TIMEOUT_SECS`/`DEFAULT_HELPER_TIMEOUT_SECS`; `fn with_timeout(cfg: &NetConfig, r: reqwest::Request) -> reqwest::Request { r }` in net/http.rs. RED: `net::http::tests::send_applies_the_configured_timeout` — `with_timeout(&NetConfig{timeout: 7s, ..}, req).timeout() == Some(&7s)` → red (stub returns `None`); `run::tests::creds_use_the_configured_helper_timeout` — helper script `sleep 5` (written under `target/`), `env.net.helper_timeout = 1ms`, the lookup yields no credential and the trace contains `timed out after` (real wait ≈1 ms; precedent oci/creds.rs `with_helper_timeout_applies`) → red (default 30 s would hang; the test wraps the lookup in `tokio::time::timeout(2s)` and fails on elapse); crates/pin-core/tests/retry.rs `send_times_out_after_configured_timeout` — wiremock `ResponseTemplate::set_delay(5s)`, `NetConfig { timeout: 20ms, retry: RetryPolicy { max_attempts: 1, ..RetryPolicy::default() }, ..NetConfig::default() }` (or the file's `..net(&clock)` helper), wrapped in `tokio::time::timeout(2s)`: the outer timeout must not elapse and the call returns `Err`; the `RegistryClient` error is `RegError::Network(String)` (oci/registry.rs:49, no `source()`), so assert on `err.to_string()` — the `net::http::transport_error` text — and record the exact text in the commit body (plan-review L3; reqwest's `Display` may not say "timed out", so the 2 s bound is the criterion) → red (client default 30 s). GREEN: `with_timeout` sets `*r.timeout_mut() = Some(cfg.timeout)`; `Net::send` calls it right after `build_split()` (`let mut request`), so every retry clone inherits it (no oci/* edit: every registry and GitLab request goes through `Net::send`); `ResolverEnv::creds()` (run.rs l.643-661, cfg `oci`) appends `.with_helper_timeout(self.net.helper_timeout)`. Existing literals use `..Default`/`..net(&clock)`, so none change. Planted: (a) remove the `with_timeout` call in `send` -> send_times_out_after_configured_timeout red; (b) drop `.with_helper_timeout` -> creds_use_the_configured_helper_timeout red.
  files: crates/pin-core/src/{net.rs, net/http.rs, run.rs} · forbidden: crates/pin-core/src/oci/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features --lib -- net:: run::tests::creds_use && cargo test -p pin-core --all-features --test retry` · depends: K.T1

- [x] K.T6: `config/value.rs` — one validator per value kind (review M1, O6, O9, M7). Stubs per §F.3 returning `Ok` defaults. RED: table tests in `value::tests`: `bool_accepts_true_false_1_0_any_case` (rows `true TRUE True 1 false FALSE 0` ok; `yes no on off 2 ""` → `{name}: expected true, false, 1 or 0, got "{v}"`), `enum_is_exact_lowercase` (`block` ok; `BLOCK`, ` block` → `{name}: expected block, warn or quiet, got "BLOCK"`), `bounded_inclusive` (property ∀ (min,max) ∈ registry Int kinds: min ok, max ok, min−1 (if ≥0) and max+1 rejected with `{name}: expected an integer from {min} to {max}, got {v}`), `env_name_grammar_and_secrets` (`GITLAB_TOKEN` ok; `glpat-abc`, `ghp_0123456789abcdef`, `github_pat_x`, 65×`A` → secret message; `1ABC`, `A B` → grammar message; ∀ rejected v: `!msg.contains(v)`), `repo_url_rules` (`https://charts.example/x`, `oci://r.example/c`, `http://h.example` ok; `https://u:p@h`, `https://h/?a=1`, `https://h/#f`, `ftp://h`, `h.example` rejected with the §D.4 texts), `host_rules` (wraps `pin_core::run::valid_gitlab_host`). GREEN: §F.3. Planted: (a) let `env_name` accept `ghp_` names -> env_name_grammar_and_secrets red; (b) make `bounded` exclusive at max -> bounded_inclusive red.
  files: crates/pin-toolkit/src/config/{value.rs (new), mod.rs (`mod value;`)} · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::value::` · depends: K.T1

- [x] K.T7: env layer parses through `value.rs` + registry; `MOVED_*` → `MOVED_TAGS_*`; `KNOWN_VARS` = `keys::env_names()` (O2, O6, O7, O9). RED: `env::tests::known_vars_are_the_registry_envs` (set equality, non-vacuity `>= 28`), `env_rejects_bad_values` gains rows `PIN_TOOLKIT_UPDATE=yes`, `PIN_TOOLKIT_JSON=on`, `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN=BLOCK`, `PIN_TOOLKIT_CONCURRENCY=0`, `PIN_TOOLKIT_CONCURRENCY=257` → red (the existing `PIN_TOOLKIT_GITLAB_HOST=a b` row, env.rs:512-514, is already green and stays; plan-review L10); `env_unknown_vars_warn` gains `PIN_TOOLKIT_MOVED_GIT_EXACT` (now unknown) → red. GREEN: env.rs parsers call `value::{parse_bool, parse_enum, bounded, host}` with the registry kind; consts `MOVED_TAGS_{GIT_EXACT,IMAGE_EXACT,FLOATING}`; `KNOWN_VARS` removed in favour of `keys::env_names()` (the `[&str; 21]` array goes); `guard_weakened` uses the new consts. Existing tests changed (plan-review M1; rule: every bool row outside true/false/1/0 and every enum row not exact lowercase → a valid spelling, reason O6): env.rs `env_vars_map_to_fields` rows l.314 and l.366 (`"yes"` → `"1"`), VERBOSITY `"Default"` (≈l.382) → `"default"`, RELEASE_AGE_RELEASES `"off"` (≈l.390) → `"false"`, RELEASE_AGE_UNDATED `"Unknown"` (≈l.414) → `"unknown"`, MOVED_IMAGE_EXACT `"BLOCK"` (l.430) → `"block"`, MOVED_FLOATING `"Quiet"` (≈l.438) → `"quiet"`; the bool loop l.453-462: `("Yes", true)` → `("True", true)`, `("on", true)` → `("true", true)`, `("NO", false)` → `("FALSE", false)`, `("Off", false)` → `("false", false)` (the existing `("1", true)`, `("TRUE", true)`, `("0", false)`, `("False", false)` stay; no duplicate rows); `env_rejects_bad_values` const `boolean` (l.472) and its rows → the new message `{name}: expected true, false, 1 or 0, got "{v}"` (§D.4, reason O6); crates/pin-toolkit/tests/debug.rs:96 `pin-toolkit: {DEBUG}: expected a boolean (1/0, true/false, yes/no, on/off), got "maybe"` → `pin-toolkit: {DEBUG}: expected true, false, 1 or 0, got "maybe"` (reason O6); `env_moved_vars_are_known` (new names, reason O2); crates/pin-toolkit/tests/moved_tags.rs 14 `PIN_TOOLKIT_MOVED_*` → `PIN_TOOLKIT_MOVED_TAGS_*` and the expected warning `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT=warn weakens the moved-tag guard (default block)` — reason O2. Planted: (a) keep `"yes"` accepted -> env_rejects_bad_values red; (b) add `PIN_TOOLKIT_MOVED_GIT_EXACT` back to the known list -> env_unknown_vars_warn red.
  files: crates/pin-toolkit/src/config/{env.rs, mod.rs}, crates/pin-toolkit/tests/{moved_tags.rs, debug.rs} · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config:: && cargo test -p pin-toolkit --all-features --test moved_tags --test debug` · depends: K.T3, K.T4 (moved_tags.rs serialized, L8), K.T6

- [x] K.T8: repository file uses `[pin]` and `[moved-tags]` (§D.1 rows 16–24). RED: `repo::tests::repo_old_keys_are_unknown_fields` — property ∀ old ∈ {`[update]\nenabled = true`, `[release_age]\nmin_days = 1`, `[moved_tags]\nfloating = "warn"`}: `parse(v)` is `Err` containing ``unknown field `update` `` / `` `release_age` `` / `` `moved_tags` `` → red; `repo_pin_table_parses` (`[pin]` with all six keys → the Layer fields) → red. GREEN: `PinTable { update, update-major, min-age-days, release-age-unknown, release-age-releases, release-age-undated }` (`#[serde(rename_all = "kebab-case", deny_unknown_fields)]`), `MovedTagsTable` renamed fields `git-exact`/`image-exact`/`floating`/`rules`, Rust field names `pin`/`moved` (no `release_age`/`moved_tags` identifiers left, K.T20 greps them); rule error prefix `format!("{}.{e}", name::MOVED_TAGS)` with `name::MOVED_TAGS = "moved-tags"` (a key, no trailing dot; plan-review N1) (repo.rs + lib.rs:226). Existing tests changed (reason K rename): repo.rs `FULL`, `repo_full_schema_parses`, `repo_moved_tags_parse`, `repo_release_age_dates_parse`; file inputs in crates/pin-toolkit/tests/{moved_tags.rs, config_layers.rs (l.41 and l.415 `[update]\nenabled = true`, l.86 and l.583 `[release_age]`; plan-review M1), cli.rs (l.217, 500, 589), component_updates.rs (l.74 comment), credentials.rs (l.789, 1005 comments)}. Planted: (a) add `#[serde(alias = "update")]` -> repo_old_keys_are_unknown_fields red.
  files: crates/pin-toolkit/src/config/repo.rs, crates/pin-toolkit/src/lib.rs (l.226), tests named · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features` · depends: K.T2, K.T7 (moved_tags.rs serialized, L8)

- [x] K.T9: repository file: helm `values`/`helmfile` removed (O8), alias URLs validated (M7), version checked first (L1), global-only list from the registry (M5). RED: `repo_rejects` gains rows `[plugins.helm]\nvalues = { tag-digest = true }` → ``unknown field `values` ``, `helmfile = { oci-digest = false }` → ``unknown field `helmfile` ``, alias `https://h/?a=1` → `plugins.helm.aliases.x: a repository URL must not contain a query or fragment`, alias `ftp://h` → `… must use https, http or oci`; `repo_version_is_checked_first` (`version = 2\nconcurrency = 1` → `unsupported version 2 (expected 1)`); `repo_global_only_keys` gains `json = true` and `gitlab-host = "g.example"` → ``global-only key`` message; `global_only_is_derived` (`GLOBAL_ONLY == {s : s = first segment of some k.name ∧ ∀k with first segment s: k.layers ∋ GLOBAL ∧ ∌ REPO}` = {concurrency, gitlab-host, hosts, json, limits}; plus the property "no first segment mixes G-only keys and REPO keys" (∀ s: either every key under s is G∧¬R or none is), so a future G-only `pin.x` fails the test instead of making `[pin]` global-only; plan-review L4) → red. Behaviour change (named, reason O4/L4): a repo `json = true` now gets the global-only message instead of ``unknown field `json` `` (no existing test asserts the old text — checked at plan review). GREEN: `HelmTable { run, files, ignore, kinds, aliases: Option<BTreeMap<String, String>> }` (typed, deny_unknown_fields; `HELM_OPTIONS` const removed; the Layer still stores `options: Option<toml::Table>` = `{aliases = …}` so show/merge are unchanged); `value::repo_url` replaces `has_userinfo`; version prepass moved before the global-only prepass; `GLOBAL_ONLY` computed from `KEYS`. Existing tests changed: repo.rs `FULL` (helm values/helmfile lines removed, reason O8), `repo_rejects` (rows added). Planted: (a) keep `values` as an allowed field -> repo_rejects red; (b) swap prepass order back -> repo_version_is_checked_first red.
  files: crates/pin-toolkit/src/config/repo.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::repo::` · depends: K.T8, K.T6

- [x] K.T10: global file: bounded concurrency, `gitlab-host` key (O4), kind-neutral host message, `*-env` names validated (M1, O9). RED: `global_rejects` gains `concurrency = 0` and `= 257` → `concurrency: expected an integer from 1 to 256, got 0`; `global_gitlab_host` (`gitlab-host = "gitlab.example.com"` → `Layer.gitlab_host`; `gitlab-host = "a b"` → `gitlab-host: invalid GitLab host \`a b\``); `hosts_env_names_are_validated` (∀ field ∈ {token-env (gitlab), username-env, password-env (helm-repo)} × v ∈ {`glpat-abc`, `ghp_0123456789abcdef`, 65×`A`, `1X`}: `Err(m)` with `m` starting `hosts."h.example".{field}:` and `!m.contains(v)`); `hosts_bad_key` expects `invalid host \`bad host\` in hosts (expected name[:port])` → red. GREEN: `GlobalFile.concurrency: Option<u64>` through `value::bounded(name::CONCURRENCY, v, 1, MAX_CONCURRENCY)`; `gitlab_host: Option<String>` (`#[serde(rename = "gitlab-host")]`) through `value::host`; env names through `value::env_name`; host message changed. Precedence: the folded `gitlab_host` (cli > env > global) is passed as `primary` to `ResolverEnv::from_vars`, whose existing fallback is `GITLAB_URI` → `CI_SERVER_HOST` → `DEFAULT_GITLAB_HOST` (D109); test `config_layers` `gitlab_host_file_beats_gitlab_uri` (global file + `GITLAB_URI=https://other.example` → `config show` says `gitlab-host = "…"  # global`). Existing tests changed (plan-review M1): `hosts_bad_key` (message, reason review M1 / D107); host-norm's `hosts_keys_lowercased_case_duplicates_rejected` (global.rs ≈l.463: `invalid GitLab host \`\u{212A}.example\` in hosts` → `invalid host \`\u{212A}.example\` in hosts (expected name[:port])`, reason D107); `global_rejects` row `concurrency = -1` (global.rs l.242): expected `"expected usize"` → `"expected u64"` (reason: `concurrency` becomes `Option<u64>` to go through `value::bounded`). Planted: (a) let token-env errors format `{v}` -> hosts_env_names_are_validated red; (b) bounds 0..=256 -> global_rejects red.
  files: crates/pin-toolkit/src/config/{global.rs, mod.rs}, crates/pin-toolkit/tests/config_layers.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config:: && cargo test -p pin-toolkit --all-features --test config_layers` · depends: K.T2, K.T6

- [x] K.T10b: global-file TOML errors never echo the source line (plan-review M5). toml 0.9.12's `de::Error` `Display` prints the whole offending source line under `TOML parse error at line L, column C`; global.rs l.90/l.97 pass `e.to_string()` through, so a snake typo `token_env = "ghp_…"` or a `token-env` under `kind = "helm-repo"` (unknown field) prints the pasted token to stderr and CI logs. RED: `global::tests::toml_errors_never_echo_the_line` — property ∀ (text, secret, field) ∈ {(`version = 1\n[hosts."h.example"]\nkind = "helm-repo"\ntoken-env = "glpat-abc0123456789"\n`, `glpat-abc0123456789`, `token-env`), (`version = 1\n[hosts."h.example"]\nkind = "gitlab"\ntoken_env = "ghp_0123456789abcdef"\n`, `ghp_0123456789abcdef`, `token_env`)}: `parse(text)` is `Err(m)`, `!m.contains(secret)`, `m` contains ``unknown field `{field}` `` and matches `at line \d+, column \d+`; crates/pin-toolkit/tests/config_layers.rs `global_toml_error_hides_a_pasted_token` — the second text as `$XDG_CONFIG_HOME/pin-toolkit/config.toml`, a dry run → exit 2, stderr contains ``unknown field `token_env` ``, stderr does not contain `ghp_0123456789abcdef` → both red (today's message carries the excerpt). GREEN: global.rs `fn toml_error(e: &toml::de::Error, text: &str) -> String` = `"{e.message()} at line {L}, column {C}"` with L/C (1-based, column in chars) from `e.span()` start over `text`, `e.message()` alone when `span()` is `None`; used at both `toml::from_str` call sites (l.90, l.97). The repository file keeps toml's excerpt (it has no `*-env` keys and is committed anyway; T14's "same stderr as a run" holds because `config check` calls the same parse fns). Existing tests changed: none (global tests match substrings such as ``unknown field `x` ``, which the message keeps). Planted: (a) render with `e.to_string()` again -> toml_errors_never_echo_the_line red.
  files: crates/pin-toolkit/src/config/global.rs, crates/pin-toolkit/tests/config_layers.rs · forbidden: crates/pin-core/**, repo.rs · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::global:: && cargo test -p pin-toolkit --all-features --test config_layers` · depends: K.T10

- [x] K.T11: the seven new `[limits]` knobs (O5, §D.2) reach `NetConfig`. RED: `config::tests::fields()` gains one row per knob (`limits.http-timeout-secs`, `limits.helper-timeout-secs`, `limits.retry-attempts`, `limits.retry-base-ms`, `limits.retry-cap-ms`, `limits.retry-budget-secs`, `limits.retry-after-max-secs`) so `fold_scalars_last_wins` covers them; `global_limits_table` and `global_limits_bounds_and_keys` gain the seven keys (min−1/max+1 rejected via the registry bounds); `env_vars_map_to_fields` gains the seven env rows; `config::tests::net_settings_reach_resolver_env` — `apply(&eff, &mut renv)` sets `renv.net.{timeout, helper_timeout, retry.{max_attempts, base, cap, budget, max_retry_after}}` from the effective values (property over all seven: set each to a distinct non-default value, read it back) → red. GREEN: `Layer` fields `Option<u32>` ×7, `LimitsTable` fields, env parse (`value::bounded` with registry bounds), `Effective.net: NetSettings`, a pure `pub(crate) fn apply(eff: &Effective, renv: &mut ResolverEnv)` in config/mod.rs that also takes over lib.rs:165 (`renv.limits = eff.limits`); lib.rs calls it. No CLI flags for the seven (D110). Planted: (a) skip `retry.cap` in `apply` -> net_settings_reach_resolver_env red.
  files: crates/pin-toolkit/src/config/{mod.rs, global.rs, env.rs}, crates/pin-toolkit/src/lib.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::` · depends: K.T5, K.T7, K.T10b

- [x] K.T12: CLI bool pairs and bounded `--concurrency` (M4, O9). RED: `cli::tests::bool_flag_pairs_last_wins` — property ∀ k ∈ KEYS with `kind = Bool` and two flags `[x, no_x]`: `parse([x, no_x]) → Some(false)`, `parse([no_x, x]) → Some(true)`, `parse([]) → None` (non-vacuity: the pair set = {json, pin.update, pin.update-major, walk.gitignore}); `cli_limits_bounds` gains `--concurrency 0` and `257` → `--concurrency: expected an integer from 1 to 256, got 0` → red. GREEN: `json/no_json`, `update/no_update`, `update_major/no_update_major`, `gitignore/no_gitignore` with `overrides_with`; `layer()` maps each pair to `Option<bool>`; `--concurrency` through `value::bounded`. Existing tests changed: none (`cli_flags_map_to_layer` keeps its rows). Planted: (a) drop `overrides_with` on both `json` and `no_json` -> `[--json, --no-json]` maps to `Some(true)` -> bool_flag_pairs_last_wins red (plan-review M2: clap 4.6 `Parser::remove_overrides` also removes "anything that can override us", so `overrides_with` on one side is already mutual; dropping it on `no_json` alone stays green, and there is no clap conflict error).
  files: crates/pin-toolkit/src/cli.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib cli::` · depends: K.T3, K.T6

- [x] K.T13: `--help` text from the registry plus the security notice (H2, H4, M5). Stubs: `pub fn command() -> clap::Command { Cli::command().bin_name("pin-toolkit") }`, `pub const SECURITY_NOTICE: &str = "";`. RED: `cli::tests::help_states_registry_defaults` — ∀ k with flags and a displayable default: the help of arg `arg_id(k.flags[0])`, read with `arg.get_help()` (`long_help(None)` leaves `get_long_help()` `None`; plan-review M4), contains `default {k.default}` and `` `{k.name}` `` (non-vacuity ≥ 10 args); `response_mib_help_says_default_32` (literal criterion: help line contains `default 32`, not `default 8`); `every_global_arg_is_registered` — ∀ arg ∈ `command().get_arguments()` with `get_long().is_some()` \ {help, version}: ∃ k: `"--" + arg.get_long() ∈ k.flags` (the positional `paths`, cli.rs:28-30, has no long and is excluded; plan-review M4) (both directions; `mut_arg` panics on an unregistered id); `help_keeps_declaration_order` — the `--long` flags in `render_long_help()` appear in `Cli::command().get_arguments()` order (plan-review N3: `mut_arg` removes and re-pushes each arg; if red, set `.display_order(i)` from the declaration index inside the `mut_arg` closure); `help_ends_with_security_notice` (`render_long_help()` ends with `SECURITY_NOTICE`, which contains `#security`) → red. The notice text is the credential model of §F.4 (plan-review H2), checked against run.rs `GitlabEnv::auth_source` and `REGISTRY_VARS` (run.rs:331) and README `Multi-registry support` before committing. GREEN: §F.4 — `command()` loops `KEYS` and `mut_arg(arg_id(f), |a| a.help(help_line(k, i)).long_help(None))`, `after_help(SECURITY_NOTICE)`; `parse()` uses `command()`; the `///` help comments on `Opts` fields are deleted (registry `doc` is the only text). Existing tests changed: none. Planted: (a) restore the field doc `(default 8; …)` and skip `mut_arg` for it -> response_mib_help_says_default_32 red; (b) add `#[arg(long, global = true)] pub foo: bool` -> every_global_arg_is_registered red; (c) set `.display_order(999)` on `json` in `command()` -> help_keeps_declaration_order red.
  files: crates/pin-toolkit/src/cli.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib cli::` · depends: K.T12

- [x] K.T14: `config check [--global|--repo] FILE` (offline; default `--repo`) — checkpoint 1 (gate). Stubs: `ConfigCmd::Check { global: bool, repo: bool, file: PathBuf }` (`--global`/`--repo` conflict), `Mode::ConfigCheck { scope, file }`, run returns exit 0 printing nothing. RED (crates/pin-toolkit/tests/cli.rs): `config_check_accepts_valid_files` (repo fixture → stdout `{file}: ok`, exit 0; global fixture with `--global` → same); `config_check_matches_run_errors` — property ∀ bad ∈ {old `[update]`, global-only `json` in repo, `concurrency = 0` (global), `token-env = "glpat-abc"`, alias with userinfo, `version = 2`}: `config check` exit 2 and its stderr equals the stderr of a dry run that loads the same file (`--config FILE` resp. `XDG_CONFIG_HOME`), and stderr never contains `glpat-abc`; `config_check_ignores_env` (`PIN_TOOLKIT_CONCURRENCY=0` set → still exit 0); `config_check_missing_file` → exit 2 `pin-toolkit: config file not found: {file}` (the run's text from config/mod.rs `repo_layer` l.465, D114 "same messages"; plan-review L5; for `--global` the same text) → red. GREEN: lib.rs reads the file and calls the same `global::parse`/`repo::parse` that `load_sources` uses (one error path); no network, no env layer. Then run `bash scripts/gate.sh`. Planted: (a) let check skip `repo::parse`'s plugin validation -> config_check_matches_run_errors red.
  files: crates/pin-toolkit/src/{cli.rs, lib.rs, config/mod.rs}, crates/pin-toolkit/tests/cli.rs · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh` · depends: K.T9, K.T10, K.T11, K.T13

- [x] K.T15: merge rule per type, tested once per rule against the registry (M3; test-only). RED: `config::tests::merge_rule_matches_registry` — literal criterion map (§D.5: name → Merge) equals `{k.name: k.merge}` over file keys, and one test per rule over `fields()`-style rows: `merge_last_wins_scalars` (∀ Merge::Last keys), `merge_replace_whole` (hosts, `plugins.<id>.files`, `plugins.gitlab-ci.gitlab-hosts`, `plugins.helm.aliases`, `moved-tags.rules`), `merge_concat` (`plugins.<id>.ignore`), `merge_concat_dedup` (`plugins.gitlab-ci.image-paths`), `merge_per_key` (`plugins.<id>.kinds`). Test-only task: the tests are expected green against today's behaviour, so the RED evidence is planted (a), done first and recorded. Production: none expected; a mismatch found here is a registry fix (registry follows behaviour, D102). Planted: (a) set `plugins.<id>.ignore` merge to `Replace` in KEYS -> merge_rule_matches_registry red.
  files: crates/pin-toolkit/src/config/mod.rs (tests), crates/pin-core/src/keys.rs (only on mismatch) · forbidden: production behaviour changes · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::tests::merge` · depends: K.T11

- [x] K.T16: `config show` prints registry names as valid TOML (M2, carry-over §14.1). RED: `show::tests::show_is_toml` — property ∀ fixture ∈ {defaults, all-set incl. `hosts."gitlab.example.com"` with every kind, helm aliases, two moved rules, plugin kinds} × origin ∈ {false, true}: `toml::from_str::<toml::Table>(&out)` is `Ok`, and ∀ non-comment line: its dotted key (parsed with `toml`) matches some `k.name` template with `k.show == Show::Value`; ∀ `#`-line that is a meta line: `k.show == Show::Comment` (non-vacuity: ≥ 30 value lines) → red. GREEN: §F.5 — names from `keys::name`; values via `toml::Value::to_string` (strings quoted, enums quoted); key segments quoted unless bare (`hosts."gitlab.example.com".kind = "gitlab"`); meta keys (`config.global-file`, `config.repo-file`, `verbosity`, `moved-tags.accept`) printed as `# key = value`; `image-paths` shown for the plugin the registry names (removes the gitlab-ci hard-code). Existing tests changed (reason M2 + rename; value/quote edits only): show.rs unit tests (all 16), crates/pin-toolkit/tests/cli.rs `config_show_*` (≈65 lines), tls.rs (3: l.253, 254, 280). config_layers.rs, credentials.rs, crates/pin-gitlab-ci/tests/plugin.rs and crates/pin-core/tests/gitlab_hosts.rs contain no show text (verified at plan review, M1) and do not change here. New expected default block in §G.2. Planted: (a) print a host key unquoted -> show_is_toml red.
  files: crates/pin-toolkit/src/show.rs, tests named · forbidden: crates/pin-core/src/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features` · depends: K.T14

- [x] K.T17: `config schema [--global|--repo]` from schemars derives (structure). Stubs: `ConfigCmd::Schema { global, repo }`, `config::schema::render(scope) -> String { "{}".into() }`. RED: `config::schema::tests::schema_has_structure` — global: `properties` ⊇ {json, concurrency, gitlab-host, walk, limits, hosts}, `additionalProperties == false`, `version` has `const: 1`; repo: ⊇ {pin, moved-tags, plugins, walk}; `hosts.additionalProperties` is a `oneOf` with three `kind` consts → red. GREEN: `schemars = "1"` in root `Cargo.toml` `[workspace.dependencies]` and `schemars = { workspace = true }` in crates/pin-toolkit/Cargo.toml (every dep is `workspace = true`; plan-review L6); orchestrator decision 4: run `cargo deny check licenses` if `cargo-deny` is available (it is not in the pinned rust toolchain; else write `cargo-deny unavailable` in the commit body) and record the added crates (`git diff 2b01231 -- Cargo.lock | grep -E '^\+name = '`) and their count/size in the commit body; `#[derive(JsonSchema)]` on GlobalFile, RepoFile, HostBinding, WalkTable, LimitsTable, PinTable, MovedTagsTable, RuleTable, the plugin tables, ActionValue/AgeValue/UndatedValue; `_version: IgnoredAny` gets `#[schemars(schema_with = "version_schema")]` (`{"const": 1, "type": "integer"}`); `render` = `serde_json::to_string_pretty(schema_for!(T))`. Planted: (a) remove `deny_unknown_fields` from PinTable -> schema_has_structure red (`additionalProperties` absent).
  files: Cargo.toml (root, `[workspace.dependencies]`), crates/pin-toolkit/{Cargo.toml, src/config/{schema.rs (new), global.rs, repo.rs, mod.rs}, src/cli.rs, src/lib.rs}, Cargo.lock · forbidden: crates/pin-core/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::schema:: && test -z "$(git diff 2b01231 -- Cargo.lock | grep -E '^\+name = ' | grep -vE '"(schemars|schemars_derive|dyn-clone|ref-cast|ref-cast-impl|serde_derive_internals)"$')"` · depends: K.T9, K.T10b, K.T11, K.T14 (cli.rs/lib.rs serialized, L8)

- [x] K.T18: schema metadata from the registry, committed schemas, drift tests (O10, M5). RED: `schema_leaves_are_registry_keys` — ∀ schema leaf path (templates for `additionalProperties`/`oneOf`): ∃ k with that name and the scope's layer; ∀ k with the scope's file layer: the path resolves (both directions, non-vacuity ≥ 25); `schema_carries_registry_metadata` — ∀ resolved k: `description == k.doc`, `default` = k.default (if any), Int → `minimum/maximum`, Enum → `enum`, `x-pin-env`, `x-pin-flags`, `x-pin-layers`, `x-pin-class`, `x-pin-merge`; ∀ k with `kind = EnvName`: `maxLength == 64` and `x-pin-secret-prefixes == value::SECRET_PREFIXES` (emitted from the same const, for the HM check K.T21b; plan-review M6); `schema_bounds_match_the_parser` — ∀ Int k with file layer: a file setting `max+1` is rejected by `config check` and one setting `max` is accepted; crates/pin-toolkit/tests/cli.rs `committed_schemas_match` — `config schema --global`/`--repo` stdout == `crates/pin-toolkit/schemas/{global,repo}.schema.json`; the failure message prints `cargo run -q -p pin-toolkit -- config schema --global > crates/pin-toolkit/schemas/global.schema.json` → red. GREEN: `annotate(&mut Value, &Key)` (§F.6); generate and commit both files. Planted: (a) change `limits.response-mib` max in KEYS only -> committed_schemas_match red; (b) add a field to LimitsTable without a registry row -> schema_leaves_are_registry_keys red.
  files: crates/pin-toolkit/src/config/schema.rs, crates/pin-toolkit/schemas/{global,repo}.schema.json (new), crates/pin-toolkit/tests/cli.rs · forbidden: crates/pin-core/src/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --lib config::schema:: && cargo test -p pin-toolkit --all-features --test cli committed_schemas` · depends: K.T16 (tests/cli.rs serialized, L8), K.T17

- [x] K.T19: security review checkpoint (review card, Opus `anthropic/claude-opus-5-5`) on `git diff 2b01231 -- crates/pin-toolkit/src/config crates/pin-toolkit/src/cli.rs crates/pin-toolkit/src/lib.rs crates/pin-core/src/keys.rs crates/pin-core/src/net crates/pin-core/src/net.rs crates/pin-core/src/run.rs` against checklist §K; findings table `| id | severity | finding | status |` in `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-14-config-review/security-review.md`; every H/M fixed (RED-first, one commit each) or set to `accepted` by main. Then `bash scripts/gate.sh`.
  files: the review file; fixes as found · forbidden: scope growth · check: `F=/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-14-config-review/security-review.md; test -s $F && ! grep -qE '^\| *[HM][0-9]+ *\|.*\| *open *\|' $F && export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh` · depends: K.T14, K.T16, K.T18

- [x] K.T20: old-name guard (test-only; also catches M7 texts at merge). RED: crates/pin-toolkit/tests/key_names.rs `no_old_key_names` — scans (§D.6, rewritten at plan review H1) every `crates/*/src/**/*.rs` file up to (excluding) its first line that equals `#[cfg(test)]` at column 0 (the test modules must contain old names: T8 `repo_old_keys_are_unknown_fields`, T9 `repo_rejects`; an indented `#[cfg(test)]` on a fn, e.g. run.rs l.502, does not end the scan) for the §D.6 src patterns, and every `nix/*.nix` file in full for the src + docs patterns; reports `file:line: pattern`; non-vacuity: asserts ≥ 1 src file and ≥ 1 nix file were read (≥ 1 README in K.T23). `nix/` is not in the crane fileset today (nix/common.nix: Cargo.toml, Cargo.lock, crates, pin-ci-images.sh), so the nix scan would be vacuous in `nix flake check`: this task adds `../nix` to that fileset (D118 cost note: nix edits now rebuild the crane test derivation, like README edits). Plant first (a), then remove. GREEN: nothing should be left after T4/T7–T9/T16; fix stragglers (doc comments only). A hit in `crates/pin-core/src/oci/**` other than decide.rs l.86/l.100 is reported to main, not fixed. Planted: (a) add `// release_age.unknown` near the top of crates/pin-core/src/run.rs (before its column-0 `#[cfg(test)]`, l.≈2057) -> no_old_key_names red.
  files: crates/pin-toolkit/tests/key_names.rs (new), nix/common.nix (fileset `../nix`), stragglers · forbidden: crates/pin-core/src/oci/** (a hit there other than decide.rs is M7's, report it) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --test key_names` (the fileset change is exercised by the next nix-check, K.T21a) · depends: K.T4, K.T9, K.T16

- [x] K.T21a: HM module typed options for the closed global set (M6, L3). RED (nix/checks.nix hm-module): `settingsFail { settings.pin.update = true; }`, `settingsFail { settings.update.enabled = true; }` (replaces the assertion-message check at l.96, reason: the module system now rejects unknown options), `settingsFail { settings.concurrency = 0; }`, `settingsFail { settings.limits.response-mib = 4097; }`, `settingsFail { settings.hosts."h.example" = { kind = "oci"; ca-file = "rel/ca.pem"; }; }` → red on the freeform module; `settingsFail { settings.hosts."h.example" = { kind = "gitlab"; token-env = "ghp_0123456789abcdef"; }; }` → red (today's `envName` = `strMatching "[A-Za-z_][A-Za-z0-9_]*"`, hm-module.nix:19, accepts it, and `toml.generate` writes the world-readable store file before the build-time check, which cross builds skip; plan-review M6). GREEN: `settings` = submodule with typed `nullOr` options: `json` bool, `concurrency` ints.between 1 256, `gitlab-host` strMatching the host grammar accepting upper case (as `valid_gitlab_host` does; host-norm lowercases later; plan-review N4), `envName = types.addCheck (types.strMatching "[A-Za-z_][A-Za-z0-9_]*") (v: stringLength v <= 64 && !any (p: hasPrefix p v) secretPrefixes)` with `secretPrefixes` = the D106 list (`glpat-` … `github_pat_`, same order as `value::SECRET_PREFIXES`) and the hm-module.nix:19 comment updated, `walk.gitignore` bool, `limits.<10 keys>` ints.between (registry bounds), `hosts` attrsOf hostType (ca-file `strMatching "^/.*"`); no freeformType; nulls filtered before `toml.generate`; `repoOnly` assertion removed; `checkedConfig` runs `${lib.getExe cfg.finalPackage} config check --global ${configFile}` when `buildPlatform.canExecute hostPlatform` (else unchecked, as today); `enable` description says it installs the binary and config, not that it runs anything (L3); show greps updated to `grep -qx 'concurrency = 4' show` and `grep -qxF 'hosts."gitlab.example.com".token-env = "GITLAB_EXAMPLE_TOKEN"' show`. checks.nix `validated` (l.69) `lib.hasInfix "config show"` → `lib.hasInfix "config check"` (the build step no longer runs `config show`; without this the hm-module check fails). Planted: (a) `concurrency` as `ints.unsigned` -> settingsFail concurrency=0 red; (b) `envName` without the `addCheck` -> settingsFail token-env `ghp_…` red.
  files: nix/hm-module.nix, nix/checks.nix · forbidden: crates/** · check: `cd /home/pallon/projects/pin-ci-images.worktrees/k-config && test -z "$(git status --porcelain)" && XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh` · depends: K.T14, K.T16, K.T18

- [x] K.T21b: nix check that HM options match the committed global schema (names, bounds, enums). RED (nix/checks.nix): `hmMatchesSchema` — `schema = lib.importJSON ../crates/pin-toolkit/schemas/global.schema.json`; names: `attrNames settingsOptions` (recursing into `walk`, `limits`) == schema property paths minus `version`; ∀ integer property with `minimum/maximum`: `opt.type.check min && opt.type.check max && !opt.type.check (min - 1) && !opt.type.check (max + 1)`; ∀ host `kind` enum value v: hostType accepts v; ∀ `*-env` property of every host variant (plan-review M6): ∀ p ∈ its `x-pin-secret-prefixes`: the HM `envName` type rejects `p + "ABC"`, accepts a grammar-valid name of exactly `maxLength` (64) chars and rejects one of 65 → red after planting (a). GREEN: fix any mismatch in hm-module.nix. Planted: (a) drop `limits.retry-cap-ms` from the module -> hmMatchesSchema red; (b) `ints.between 1 255` for concurrency -> red; (c) drop `"ghr_"` from the HM `secretPrefixes` -> red.
  files: nix/checks.nix, nix/hm-module.nix · forbidden: crates/** · check: `cd /home/pallon/projects/pin-ci-images.worktrees/k-config && test -z "$(git status --porcelain)" && XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh` · depends: K.T21a

- [x] K.T22: README generated tables + drift test (H2, M10, M11). RED: crates/pin-toolkit/tests/readme_keys.rs — `readme_key_table_matches_registry` renders `| Key | Values | Default | Layers | Env | Flags | Merge | Class |` rows from `pin_core::keys::KEYS` (test-only renderer, §F.7) and compares with the README block between `<!-- keys:begin -->` and `<!-- keys:end -->` (failure prints the expected block); `readme_security_rows_are_the_sensitive_keys` — first-column keys of the table between `<!-- security:begin -->`/`<!-- security:end -->` == {k: class ∈ {C, T, L}} and each row's Layers cell == the rendered layers → red (no markers yet). GREEN: README `### Settings reference` (generated block) under `## Configuration`, replacing the `### Environment` value table (its bullets stay); `## Security` skeleton with the marker table (prose cells written in K.T23); nix/common.nix crane fileset gains `../README.md` so the test runs in nix checks (D118); the `## Usage` CLI table (README l.260-283) drops its hand-written defaults (`4`, `1000`, `64`, `32`) and bounds (`1`–`100000`, `1`–`4096`) and points to `#settings-reference` instead (plan-review M7: it is not drift-tested; the generated block is the only place with defaults). Planted: (a) edit one default in the README block -> readme_key_table_matches_registry red; (b) leave "(default `4`)" in the CLI table -> the check's `sed … | grep` clause fails.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs (new), nix/common.nix · forbidden: crates/*/src/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --test readme_keys && bash scripts/check-readme-anchors.sh && ! sed -n '/^## Usage/,/^## /p' README.md | grep -qE 'default .?[0-9]'` (hits exactly the 4 table rows today) · depends: K.T13, K.T18, K.T20 (nix/common.nix serialized)

- [x] K.T23: README prose (H4, M3, L7, O8, O10). Content §H: `## Security` (what leaves the machine, to whom — the true credential model, plan-review H2, checked against run.rs `GitlabEnv::auth_source`, `REGISTRY_VARS` (run.rs:331), oci/registry.rs and README `Multi-registry support`: a GitLab host gets a token only as the primary host (`GITLAB_TOKEN`), as `CI_SERVER_HOST` (`CI_JOB_TOKEN`, never elsewhere) or through a `[hosts]` `token-env` binding (only to that host); registry credentials follow the docker credential chain per host (`$REGISTRY_AUTH_FILE`, `$DOCKER_CONFIG/config.json` / `~/.docker/config.json` `auths`, `credHelpers`, `credsStore`, containers `auth.json`) plus `DOCKERHUB_USER`/`DOCKERHUB_TOKEN` → Docker Hub only and `GITHUB_TOKEN` → ghcr.io only; a repo-chosen GitLab host (`plugins.gitlab-ci.gitlab-hosts`) or Helm alias (`plugins.helm.aliases`) without such a source is queried anonymously, and a repository config can never bind a credential; `ca-file` widens trust; `--debug` traces redacted URLs; supply-chain guards and how env/CLI can weaken them), merge-rule paragraph per type, interaction matrix (review list), env-only/CLI-only settings (L7), `config check`, `config schema` + editor `#:schema` paragraph (D116), the rename sweep (≈43 README lines hit by the §D.6 src + docs patterns at plan review, incl. `release-age.unknown|releases|undated` show keys, `update.enabled = …` (l.675-678), `git_exact`/`image_exact` examples (l.530-531, 723, 1088-1089); the count is informational, the RED is the guard; examples use `[pin]`, `[moved-tags]`, no helm `values`/`helmfile`), the one-line note "renamed keys are rejected as unknown; renamed env vars are ignored with a warning"; plan-review M7: the `## Usage` CLI table gains the `--no-json`, `--no-update`, `--no-update-major`, `--gitignore`/`--no-gitignore` rows, the "Flags are presence-only (there is no `--no-update` …)" paragraph (l.285-286) is replaced by "bool flags come in pairs `--x`/`--no-x`; the last one wins", the `### Environment` bullets (l.734-756) quote the §D.4 messages (`expected true, false, 1 or 0`, not `expected a boolean (1/0, true/false, yes/no, on/off)`), `PIN_TOOLKIT_MOVED_TAGS_*`, and "(any case)" for enums becomes "exact lowercase" (bools: "true, false, 1 or 0, any case"). The guard test of K.T20 is extended to `README.md` with the src + docs patterns of §D.6 (non-vacuity: README.md was read). RED: `no_old_key_names` with README added → red (≈43 hit lines). GREEN: the prose. Planted: (a) put `[moved_tags]` back into one README example -> red; (b) keep the old `expected a boolean (1/0, true/false, yes/no, on/off)` env bullet -> the check's `! grep -qF 'yes/no, on/off'` clause fails.
  files: README.md, crates/pin-toolkit/tests/key_names.rs · forbidden: crates/*/src/** · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --all-features --test key_names --test readme_keys && bash scripts/check-readme-anchors.sh && ! grep -qF 'yes/no, on/off' README.md && grep -qE '^\| .--no-update. \|' README.md` · depends: K.T22, K.T20

- [x] K.T24: spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` (content §H.2): §7.1 merge sentence → per-type pointer, TOML example with new names, As-built K block; §7.2 table → pointer to README `#settings-reference` (M10); §10 order line `… M4b-3 ✓ → K ✓ → M7 …`; §12 decisions D100–D124 (§C); §13 owner answers K-O1…K-O10 with the principle "once pin-toolkit has other users, every rename ships a 'renamed to …' hint"; O8: meaning of `values.tag-digest` / `helmfile.oci-digest` recorded under M8 notes; §14 JSON Schema line done; §14.1 carry-overs "config show keys are not round-trippable" and "show.rs hard-codes gitlab-ci image-paths" resolved; §14.1 gains the carry-over of orchestrator decision 6 (plan-review L9), verbatim: "M8b: credentials are never sent to an `http` alias URL; an `http` alias with a credential source is refused with a clear reason (K, orchestrator decision 6)."; the §14.1 doctor follow-up bullet (≈l.1452, "Follow-up: `doctor` subcommand (owner, 2026-11-14; not scheduled)") gains the explicit deferral line, verbatim: "Deferred by K: the config review's `doctor` section (review.md, 2026-11-14: offline by default, never prints a secret, network checks only with `--online`, distinct exit codes) is the input for this follow-up; K builds no `doctor`." Header status line updated.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md · forbidden: other files · check: `f=docs/superpowers/specs/2026-11-09-pin-toolkit-design.md; grep -q 'D124' $f && grep -q 'http. alias URL' $f && grep -q 'doctor. section' $f && grep -q 'K-O10' $f && grep -q 'renamed to' $f && grep -q 'settings-reference' $f && grep -q 'moved-tags' $f` (historical as-built notes and decisions D81 etc. keep the old names) · depends: K.T23

- [x] K.T25 (for the designer, branch `vars`, worktree /home/pallon/projects/pin-ci-images.worktrees/vars; not an implementer task): edit `docs/superpowers/specs/2026-11-12-projects-policy-design.md` per §I.2 (P §6.5 l.671/692 + PT-G6 `--no-config` skips global and repo (O1); §7.1 `defaults.rs` gains LIMITS/GITLAB_HOST/retry knobs pointing at `pin_core::keys`; §8.6 l.1082-1093 + PD52 `[moved-tags]`, `PIN_TOOLKIT_MOVED_TAGS_*`, old-key pointer text removed (O2/O7: no hints); §8.8 l.1139 + PT-C23 l.2546 show values quoted, meta lines as comments; §11.6 table gains a class column and the class rule (L5); §12.1 TRUST_NOTICE widened to the README Security scope (H4); `[pin]` scalars now exist (K), P adds `own` and `[[pin.rules]]` only; state naming (L6); CI visibility (M8)) and `2026-11-12-variable-resolution-design.md` (L8 own-path-api, if still open). check: `cd /home/pallon/projects/pin-ci-images.worktrees/vars && f=docs/superpowers/specs/2026-11-12-projects-policy-design.md; grep -q 'MOVED_TAGS_' $f && grep -q '\[moved-tags\]' $f` · depends: K.T24

- [x] K.T26: close-out: `bash scripts/gate.sh`, SNAPCHECK, `XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh`, `bash scripts/check-readme-anchors.sh`, Cargo.lock diff = schemars set only; tick the plan.
  files: — · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh && test -z "$(git diff --name-only --diff-filter=MD 2b01231 -- '*.snap' | grep -vE 'fixture_snapshots__ci-images-edge__pin__json\.snap$')" && test -z "$(git diff --name-only --diff-filter=A 2b01231 -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')" && test "$(git diff -U0 2b01231 -- crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-images-edge__pin__json.snap | grep -cE '^[-+][^-+]')" = 2 && test -z "$(git diff 2b01231 -- Cargo.lock | grep -E '^\+name = ' | grep -vE '"(schemars|schemars_derive|dyn-clone|ref-cast|ref-cast-impl|serde_derive_internals)"$')" && bash scripts/check-readme-anchors.sh && XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh` (SNAPCHECK verbatim incl. the `= 2` clause, and the Cargo.lock subset check; plan-review L7) · depends: K.T19, K.T21b, K.T24

## Design notes (not router tasks; read first)

### A. Motivation

The config review (2026-11-14) found the configuration surface grown per milestone: snake_case and kebab-case keys side by side, defaults restated in help texts (`--response-mib` says 8, the code uses 32), env and file layers that validate the same value differently, `*-env` names that may hold a pasted token, a `config show` that is not TOML, and no single statement of what leaves the machine. M7 and V/P add more keys and user-visible texts, so the owner wants one consolidation first (O3): one rename to kebab-case, one registry every surface derives from, strict uniform parsing, `config check`/`config schema`, and a Security section.

### B. Approach

1. `pin_core::keys` (new) holds `KEYS: &[Key]` — name, env, flags, kind (with bounds or values), default (typed, referencing the same constants the runtime uses), layers, security class, merge rule, show mode, one-line doc — plus `keys::name::*` constants and the default/bound constants. pin-core's own texts (moved, age, gitlab, decide) format key names from `keys::name`.
2. pin-toolkit consumes it: `config/value.rs` validates by kind for every layer; env.rs's known list, repo.rs's global-only list, cli.rs's help lines, show.rs's names, `config/schema.rs`'s metadata, the README tables and the HM nix check all come from the registry or from the schema generated from it.
3. Files: `[update]`/`[release_age]` fold into `[pin]` (P's names), `[moved_tags]` → `[moved-tags]`, helm `values`/`helmfile` removed, `gitlab-host` and seven `[limits]` knobs added (global-only).
4. `config show` becomes valid TOML; `config check` runs the file parsers offline; `config schema` prints schemars output annotated from the registry, committed under `crates/pin-toolkit/schemas/`.
5. Docs last: README generated table + Security section, spec, and a list of design-doc edits for the designer.

### C. Decisions

| D | choice | rationale | alternative rejected |
|---|---|---|---|
| D100 | Registry in `pin_core::keys` | pin-core texts (moved.rs, ver/age.rs, gitlab.rs, oci/decide.rs, M7 chart_decide.rs) need key names, and defaults live in pin-core (Limits, RetryPolicy, GitlabEnv, MovedSpec); pin-toolkit depends on pin-core, not the reverse | pin-toolkit registry: pin-core would keep its own name literals → two sources |
| D101 | Registry is data; renderers (help, show, schema, env parse) live in pin-toolkit; the README renderer is test-only | pin-core stays free of CLI/doc concerns; README rendering is a drift check, not a feature | a `config keys --markdown` subcommand: a user-visible surface only docs need |
| D102 | Names per §D.1 (P's `[pin]` scalars now; `own`, `[[pin.rules]]` stay P) | owner: kebab-case all keys in one go; O3 | rename only snake→kebab inside old tables: a second rename when P lands |
| D103 | Leaf rule: env = `PIN_TOOLKIT_` + SCREAMING(leaf), prefixed by the table for `moved-tags`; flag = `--leaf`, bools `--x`/`--no-x`; exceptions listed in §D.2 | review M5; tested as a property | per-key free naming: drift |
| D104 | Strict parsing (O6): env bools `true/false/1/0` any ASCII case; enums exact lowercase; files keep TOML types; ints via one `bounded` | owner O6; one validator per kind | keep `yes/no/on/off`: not in any other layer |
| D105 | `concurrency` 1..=256 on every layer, 0 rejected (O9) | owner | silently clamp 0→1 (pin-core plugin.rs:322 clamp stays as defence) |
| D106 | `*-env` values: grammar `[A-Za-z_][A-Za-z0-9_]*` and a looks-like-secret check (prefixes `glpat-`, `gldt-`, `glptt-`, `glrt-`, `gloas-`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`; length > 64); the message never repeats the value; the same list and limit guard the HM `envName` type (K.T21a) and reach the schema as `x-pin-secret-prefixes`/`maxLength` (K.T18), compared in nix (K.T21b) | a pasted token would otherwise be echoed in an error and stay in a world-readable file (HM writes the store file before any build-time check) | grammar only: `ghp_…` passes |
| D107 | Host-key message `invalid host \`{h}\` in hosts (expected name[:port])` for every kind | review M1: "GitLab" is wrong for helm-repo/oci | per-kind texts: more strings, same rule |
| D108 | Helm alias URL: scheme https, http or oci; no userinfo, query or fragment | review M7; http kept because helm repos may be http (security review decides, §K) | https/oci only: may break existing configs |
| D109 | `gitlab-host` global-only (O4); precedence `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > global file > `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`; in CI (`CI_SERVER_HOST` set) the global file's `gitlab-host` is ignored, a differing host named in one warning (decision 20, security review M1) | own settings beat other tools' ambient variables; falls out of the existing `primary.or(GITLAB_URI)…` chain without new code | file below `GITLAB_URI`: a stray `GITLAB_URI` would silently redirect `GITLAB_TOKEN` against the user's explicit file |
| D110 | O5 knobs as `[limits]` keys with self-describing leaves (§D.2), env yes, no CLI flags | one global-only resource table; leaf rule needs no prefix exception; seven more global flags would bloat `--help` for tuning that belongs in a file | `[http]`/`[retry]` tables: same env names, two more tables |
| D111 | HTTP timeout applied per request in `Net::send` (`Request::timeout_mut`), helper timeout via `ResolverEnv::creds()` → `Creds::with_helper_timeout` | covers every request without touching `oci/*` (M7) | client-builder timeout: needs the clients in oci/registry.rs rebuilt |
| D112 | Help lines set with `Command::mut_arg` from `KEYS`; `Opts` doc comments removed | `mut_arg` panics on an unknown id → free drift detector; one text source | `help = expr` attributes per field: each field must remember to call it |
| D113 | Bool flag pairs with clap `overrides_with`, last wins | review M4; matches `--x --no-x` conventions | conflicts_with: an alias wrapper could not override |
| D114 | `config check [--global|--repo] FILE`, default `--repo`, offline, no env/CLI layering, prints `{file}: ok` | the repo file is what users edit most; the same parse fns as a run → same messages | a separate validator: two error paths |
| D115 | Schema structure from schemars derives, metadata (doc, default, bounds, enum, `x-pin-*`) patched from the registry | serde types are the truth for structure (deny_unknown_fields, tagged hosts); registry is the truth for bounds → no second copy of either | schemars `range(..)` attributes: bounds duplicated; hand-built schema from the registry: re-implements serde's structure (≈150 lines) |
| D116 | Schemas committed at `crates/pin-toolkit/schemas/{global,repo}.schema.json` (inside the crane fileset); README documents `#:schema https://raw.githubusercontent.com/GRBurst/pin-toolkit/v<version>/crates/pin-toolkit/schemas/repo.schema.json` and `pin-toolkit config schema --repo` for offline use; no `$id` with a version (a version bump would break the drift test) | O10 | root `schemas/`: not in the crane fileset; versioned `$id`: churn on every release |
| D117 | `config show` is TOML: values via `toml::Value`, key segments quoted when not bare, meta values as `# key = value` comments, origin stays a `  # origin` suffix | review M2; copy-paste into a file works | a separate `--toml` mode: two formats |
| D118 | README drift tests and the old-name guard are cargo tests reading `../../README.md` and `../../nix/*.nix`; `nix/common.nix` fileset gains README.md (K.T22) and `../nix` (K.T20) | runs in `nix flake check` too, non-vacuously; one pattern list | gate.sh-only script: nix checks would not catch drift; a second `! grep -rF` copy of the patterns in checks.nix (plan-review H1 option): two lists; cost: README and nix edits rebuild the crane test derivation |
| D119 | HM: typed options for the closed global set, no freeformType; names/bounds/enums checked against the committed global schema in nix | review M6; typos fail at eval; one source checked, not generated (keeps the module readable) | generate options from the schema at eval: opaque module, review rejected |
| D120 | O8: helm `values` and `helmfile` tables removed entirely (each had one key); `aliases` typed | owner O8; using them is now an unknown-field error | keep empty tables: no meaning |
| D121 | Version prepass first (L1) | an unsupported version should not be reported as a global-only key | — |
| D122 | Old-name guard test with a literal pattern list (§D.6) over src (non-test part: up to the first column-0 `#[cfg(test)]`), nix, README; Rust identifiers (`ctx.update.enabled`, `min_days`) are not matched | catches stragglers and M7 texts at merge time | rely on review; scanning test modules: they must hold old names |
| D123 | `--help` ends with a short security notice (§F.4) stating the real credential model (GitLab tokens per host: primary / `CI_SERVER_HOST` / `[hosts]` binding; registry logins per stored host: docker credential chain, `DOCKERHUB_*` → Docker Hub, `GITHUB_TOKEN` → ghcr.io; else anonymous) and linking `README#security` | review H4; plan-review H2 (the first draft said `[hosts]` decides every credential, false for registries) | README only: users read `--help` first |
| D124 | Global-file TOML errors are rendered as `{message} at line L, column C` without toml's source excerpt (K.T10b); the repository file keeps the excerpt | toml 0.9 `Display` prints the offending line, which can hold a token pasted under a typo'd `*-env` key; the repo file has no `*-env` keys and is committed anyway | redact only known secret shapes in the excerpt: misses tokens without a known prefix; drop the excerpt for the repo file too: worse messages, no secret there |

Fixed constants (O5, kept fixed with reason): redirect hop limit 10 and the https→non-https redirect refusal (net/http.rs l.55-64: hostile-server safety; legitimate registries need ≤ 3 hops; raising only helps loops); helper stdout cap 64 KiB and server-name cap 1 KiB (oci/creds.rs l.542/547: bounds parsing of untrusted helper output; a credential JSON is < 1 KiB; also oci/* is off-limits for K); YAML tab-retry budget 64 MiB (yaml.rs:637: CPU/memory guard against hostile YAML, not a network knob); bound maxima `MAX_TAG_LIST_PAGES` 100 000, `MAX_LIMIT_MIB` 4096, `MAX_CONCURRENCY` 256 (bounds of knobs); Docker Hub API bases (oci/registry.rs:30/34: endpoint identity, a trust decision, not tuning). The README lists these with the reasons (K.T23).

### Gate

| Principle | Result |
|---|---|
| RED first | PASS — every task names its RED; test-only tasks (T15, T20) plant first |
| Planted violation per new check | PASS — each task lists them; table below |
| Existing tests unchanged except named | PASS — named per task with reason (rename, O6, M1, M2, O8) |
| Insta snapshots unchanged except named | PASS — one file, one line (Invariants) |
| stdout/JSON v1/exit codes unchanged | PASS with named change — JSON reason strings carry new key names (free text, schema v1 unchanged); new exit-0/2 paths only for new subcommands |
| pin-core never reads the process env | PASS — keys.rs is data |
| No new crates/deps | VIOLATION — schemars (Complexity tracking #1) |
| Credentials stay on their origin | PASS — no binding logic changes; `gitlab-host` file key adds a source for the primary host (C-class, reviewed in T19) |
| No secret in output | PASS — D106, tested (`!msg.contains(v)`); D124 (no TOML source excerpt for the global file), tested (`toml_errors_never_echo_the_line`, `global_toml_error_hides_a_pasted_token`, K.T10b) |
| No real sleeps | VIOLATION (bounded) — K.T5 waits ≈ 1 ms (helper) and ≈ 20 ms (HTTP) of real time (Complexity tracking #2) |
| No std Mutex across await | N/A — no async state added |
| Tests write under target/ | PASS — helper scripts under target/ |
| Spec at the end / README in its task / anchors kept | PASS — T22–T24, anchors script in checks |
| > 50 production lines split | PASS — T16 ≈ 60 and T2 ≈ 60 data lines are at the limit; split T16 into names+values / keys+comments if it grows |

Complexity tracking:

| # | Need | Simpler alternative rejected |
|---|---|---|
| 1 | schemars for JSON Schema structure | hand-built schema from the registry: ≈150 lines re-implementing serde's tagged-enum/deny_unknown_fields structure, a second structure source |
| 2 | ≈1 ms real wait (helper `sleep 5` killed after 1 ms) and ≈20 ms (wiremock delay vs 20 ms timeout) | asserting a private `Creds` field: needs a new test hook in oci/* (off-limits); a pure check of the request's timeout field alone would not prove `send` applies it |

### Files to read first

crates/pin-toolkit/src/config/{mod,global,repo,env}.rs, crates/pin-toolkit/src/{cli,show,lib}.rs, crates/pin-core/src/{run.rs (l.130-260, 540-650), net.rs (l.1-60, 200-240), net/http.rs (l.40-70, 180-300), moved.rs (l.70-200), ver/age.rs (l.130-160), gitlab.rs (l.70-90)}, crates/pin-core/src/oci/registry.rs (l.90-100, 225-240, read only), nix/{hm-module.nix, checks.nix (l.40-110), common.nix}, scripts/gate.sh, scripts/nix-check.sh, README.md `## Configuration` … `### TLS trust` (l.495-765), the review files listed in Request, docs/plans/m4b3-moved-tag-guard.md (format).

### Type checking

`cargo check`/`clippy -D warnings` (gate.sh: workspace, pin-core feature matrix, pin-toolkit `--no-default-features`). Expected to reject: any leftover use of removed `KNOWN_VARS`, `HELM_OPTIONS`, `has_userinfo`, old field names `release_age`/`moved_tags`/`update` on RepoFile; `NetConfig` literals without `..` (none today); `Key` construction with a wrong `Kind`/`Dflt` pairing is caught by `defaults_fit_their_kind` (runtime, not types). Nix: `nix flake check` evaluates the HM checks (type errors in options surface as eval failures).

### Testing strategy per layer

- pin-core unit (keys.rs, moved.rs, ver/age.rs, gitlab.rs, net/http.rs, run.rs): registry properties, texts name registry keys, timeout plumbing. Needs nothing external.
- pin-core integration (tests/oci_decide.rs, tests/retry.rs): expectations renamed; retry tests prove `NetConfig` defaults unchanged.
- pin-toolkit unit (config/*, cli.rs, show.rs): parsing per layer, fold, help, show TOML, schema structure/metadata.
- pin-toolkit integration (tests/cli.rs, config_layers.rs, moved_tags.rs, readme_keys.rs, key_names.rs): binary behaviour (`config check`, `config schema`, show), README drift, old-name guard. Needs README.md in the crane fileset.
- pin-gitlab-ci (tests/plugin.rs): renamed reason texts only.
- Snapshot (fixture_snapshots): one line.
- Nix (checks.nix hm-module): option types, schema comparison, `config check --global` build step.
- Live tests: N/A — no network behaviour changes beyond timeouts, which are plumbing-tested (coverage gap J).

### D. Behaviour table

#### D.1 Registry rows (name · env · flags · kind/default · layers G/R/E/C · class · merge)

| # | key | env (`PIN_TOOLKIT_…`) | flags | kind · default | layers | class | merge |
|---|---|---|---|---|---|---|---|
| 1 | `json` | JSON | --json/--no-json | bool · false | G E C | - | last |
| 2 | `concurrency` | CONCURRENCY | --concurrency | 1..=256 · 4 | G E C | R | last |
| 3 | `gitlab-host` | GITLAB_HOST | --gitlab-host | host · gitlab.com (after GITLAB_URI, CI_SERVER_HOST) | G E C | C | last |
| 4 | `walk.gitignore` | GITIGNORE | --gitignore/--no-gitignore | bool · true | G R E C | - | last |
| 5 | `limits.tag-list-pages` | TAG_LIST_PAGES | --tag-list-pages | 1..=100000 · 1000 | G E C | R | last |
| 6 | `limits.tag-list-mib` | TAG_LIST_MIB | --tag-list-mib | 1..=4096 · 64 | G E C | R | last |
| 7 | `limits.response-mib` | RESPONSE_MIB | --response-mib | 1..=4096 · 32 | G E C | R | last |
| 8 | `limits.http-timeout-secs` | HTTP_TIMEOUT_SECS | — | 1..=3600 · 30 | G E | R | last |
| 9 | `limits.helper-timeout-secs` | HELPER_TIMEOUT_SECS | — | 1..=600 · 30 | G E | R | last |
| 10 | `limits.retry-attempts` | RETRY_ATTEMPTS | — | 1..=10 · 4 (incl. the first) | G E | R | last |
| 11 | `limits.retry-base-ms` | RETRY_BASE_MS | — | 1..=60000 · 1000 | G E | R | last |
| 12 | `limits.retry-cap-ms` | RETRY_CAP_MS | — | 1..=600000 · 8000 | G E | R | last |
| 13 | `limits.retry-budget-secs` | RETRY_BUDGET_SECS | — | 0..=3600 · 60 | G E | R | last |
| 14 | `limits.retry-after-max-secs` | RETRY_AFTER_MAX_SECS | — | 0..=3600 · 30 | G E | R | last |
| 15 | `hosts.<host>.kind` / `.token-env` / `.username-env` / `.password-env` / `.ca-file` | — | — | enum gitlab\|helm-repo\|oci / env-name ×3 / abs path | G | C C C C T | replace (whole `hosts`) |
| 16 | `pin.update` | UPDATE | --update/--no-update | bool · false | R E C | - | last |
| 17 | `pin.update-major` | UPDATE_MAJOR | --update-major/--no-update-major | bool · false | R E C | - | last |
| 18 | `pin.min-age-days` | MIN_AGE_DAYS | --min-age-days | 0..=u32::MAX · 0 | R E C | P | last |
| 19 | `pin.release-age-unknown` | RELEASE_AGE_UNKNOWN | — | allow\|block · allow | R E | P | last |
| 20 | `pin.release-age-releases` | RELEASE_AGE_RELEASES | — | bool · true | R E | L | last |
| 21 | `pin.release-age-undated` | RELEASE_AGE_UNDATED | — | unknown\|commit-date · unknown | R E | P | last |
| 22 | `moved-tags.git-exact` / `.image-exact` / `.floating` | MOVED_TAGS_GIT_EXACT / _IMAGE_EXACT / _FLOATING | — | block\|warn\|quiet · block / warn / quiet | R E | P | last |
| 23 | `moved-tags.rules` | — | — | [{match, action}] · [] | R | P | replace |
| 24 | `plugins.<id>.run` | — | — | bool · per plugin | R | - | last |
| 25 | `plugins.<id>.files` | — | — | globs · per plugin | R | - | replace |
| 26 | `plugins.<id>.ignore` | — | — | globs · [] | R | - | concat |
| 27 | `plugins.<id>.kinds.<kind>` | — | --kind P:K=on\|off | bool · per kind | R C | - | per key |
| 28 | `plugins.gitlab-ci.gitlab-hosts` | — | — | hosts · [] | R | L | replace |
| 29 | `plugins.gitlab-ci.image-paths` | — | --image-path | strings · [] | R C | - | concat+dedup |
| 30 | `plugins.helm.aliases.<name>` | — | — | url | R | L | replace (whole table) |
| 31 | `version` | — | — | const 1 | G R | - | — |
| 32 | `moved-tags.accept` | — | --accept-moved | bool · false | C | P | last |
| 33 | `verbosity` | VERBOSITY | --verbose (-v) | default\|verbose · default | E C | - | last |
| 34 | `debug` | DEBUG | --debug | bool · false | E C | L | last |
| 35 | `config.repo-file` | CONFIG | --config | path · `.pin-toolkit.toml` at the repo root | E C | T | last |
| 36 | `config.global-file` | — | — | path · `$XDG_CONFIG_HOME/pin-toolkit/config.toml` | — (show only) | T | — |
| 37 | `no-config` | — | --no-config | bool · false (skips global and repo, O1) | C | - | — |
| 38 | `only` / `skip` | ONLY / SKIP | --only / --skip | plugin ids | E C | - | last |
| 39 | `dry-run` / `check` | — | --dry-run / --check | bool · false | C | - | — |
| 40 | `repo-root` | — | --repo-root | bool · false | C | - | — |

Rows 32–40 are K.T3; the implementer completes the set from `Cli::command()` (`every_global_arg_is_registered` decides). Show modes: rows 1–30 Value (31 hidden), rows 32–33, 35–36 Comment, others Hidden.

#### D.2 Leaf-rule exceptions and new knobs

Flag exceptions (`FLAG_EXCEPTIONS`): `moved-tags.accept` → `--accept-moved`; `verbosity` → `--verbose`; `config.repo-file` → `--config`; `plugins.<id>.kinds.<kind>` → `--kind`; `plugins.gitlab-ci.image-paths` → `--image-path`. Env exceptions (`ENV_EXCEPTIONS`, plan-review M3): `config.repo-file` → `PIN_TOOLKIT_CONFIG` (its leaf would give `PIN_TOOLKIT_REPO_FILE`). Env-only (no flag, L7): `pin.release-age-*`, `moved-tags.*` (except `accept`), `limits.http-*`, `limits.helper-*`, `limits.retry-*`. CLI-only: `moved-tags.accept`, `no-config`, `dry-run`, `check`, `repo-root`, `--kind`, `--image-path`.

#### D.3 Parsing per layer (O6)

| kind | file | env | CLI |
|---|---|---|---|
| bool | TOML bool | `true`/`false`/`1`/`0`, ASCII any case | flag pair |
| enum | TOML string, exact lowercase | exact lowercase | — |
| int | TOML integer, `bounded` | decimal, `bounded` | `bounded` |
| host | `value::host` | same | same |
| env-name | `value::env_name` | — | — |
| url | `value::repo_url` | — | — |
| empty env value | — | unset (unchanged) | — |

#### D.4 Behaviour (input → result)

| # | input | result |
|---|---|---|
| 1 | repo `[pin]\nupdate = true` | updates on |
| 2 | repo `[update]\nenabled = true` | exit 2, ``unknown field `update` `` (serde text, no hint) |
| 3 | repo `[moved_tags]` | exit 2, ``unknown field `moved_tags` `` |
| 4 | `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT=warn` | `pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT=warn weakens the moved-tag guard (default block)` |
| 5 | `PIN_TOOLKIT_MOVED_GIT_EXACT=warn` | `pin-toolkit: ignoring unknown environment variable PIN_TOOLKIT_MOVED_GIT_EXACT`; default applies |
| 6 | `PIN_TOOLKIT_UPDATE=yes` | exit 2 `pin-toolkit: PIN_TOOLKIT_UPDATE: expected true, false, 1 or 0, got "yes"` |
| 7 | `PIN_TOOLKIT_UPDATE=TRUE` | true |
| 8 | `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN=BLOCK` | exit 2 `… expected allow or block, got "BLOCK"` |
| 9 | concurrency 0 in global / env / CLI | exit 2 `concurrency:` / `PIN_TOOLKIT_CONCURRENCY:` / `--concurrency:` `expected an integer from 1 to 256, got 0` |
| 10 | `hosts."g.example" = { kind = "gitlab", token-env = "glpat-abc" }` | exit 2 `hosts."g.example".token-env: this looks like a secret, not an environment variable name; put the token in a variable and name the variable here`; stderr has no `glpat-abc` |
| 11 | `hosts."bad host"` | exit 2 ``invalid host `bad host` in hosts (expected name[:port])`` |
| 12 | alias `https://u:p@h` / `https://h/?a=1` / `ftp://h` | exit 2 `plugins.helm.aliases.x: a repository URL must not contain credentials` / `… must not contain a query or fragment` / `… must use https, http or oci` |
| 13 | repo `gitlab-host = "x"` | exit 2 global-only message |
| 14 | global `gitlab-host = "g.example"` + `GITLAB_URI=https://o.example` | primary `g.example` (show origin `global`) |
| 15 | `pin-toolkit --help` | `--response-mib` line contains `default 32`; ends with the notice |
| 16 | `--json --no-json` / `--no-json --json` | json false / true |
| 17 | `config check FILE` valid / invalid | stdout `FILE: ok`, exit 0 / exit 2, same stderr as a run |
| 18 | `config schema --global` | equals `crates/pin-toolkit/schemas/global.schema.json` |
| 19 | `config show` | valid TOML; `hosts."gitlab.example.com".token-env = "GITLAB_EXAMPLE_TOKEN"` |
| 20 | repo `[plugins.helm]\nvalues = { tag-digest = true }` | exit 2 ``unknown field `values` `` |
| 21 | repo `version = 2\nconcurrency = 1` | exit 2 `unsupported version 2 (expected 1)` |
| 22 | `PIN_TOOLKIT_RETRY_ATTEMPTS=1` | one attempt, no retry |
| 23 | global `[hosts."h.example"]\nkind = "gitlab"\ntoken_env = "ghp_0123456789abcdef"` (typo'd key) | exit 2 ``{file}: unknown field `token_env`, expected … at line L, column C`` (shape; K.T10b); stderr has no `ghp_0123456789abcdef` |

#### D.5 Merge criterion map (K.T15)

last: every scalar (rows 1–14, 16–22, 24, 32–35, 38) · replace: `hosts`, `plugins.<id>.files`, `plugins.gitlab-ci.gitlab-hosts`, `plugins.helm.aliases` (whole options table), `moved-tags.rules` · concat: `plugins.<id>.ignore` · concat+dedup: `plugins.gitlab-ci.image-paths` · per key: `plugins.<id>.kinds`. (Spec §7.1 "tables deep-merge" is wrong for `hosts` and aliases; K.T24 fixes the sentence.)

#### D.6 Old-name guard patterns (literal criterion, K.T20/T23)

Rewritten at plan review (H1): the first list could not go green (`update.enabled`, `update.major`, `min_days` are also Rust identifiers: oci/decide.rs:71 `ctx.update.enabled` (off-limits), policy.rs:173, show.rs:101, config/mod.rs:524/1052, ver/age.rs:98-102; M7's chart_decide.rs:60 adds another), it scanned `#[cfg(test)]` modules that must hold old names, and it missed real leftovers.

- **src patterns** — Rust sources `crates/*/src/**/*.rs`, each file only up to (excluding) its first line equal to `#[cfg(test)]` at column 0 (every such line is followed by `mod tests {` in k-config and m7, verified; an indented `#[cfg(test)]` on a fn, e.g. run.rs l.502, does not end the scan): `release_age.`, `[release_age]`, `moved_tags.`, `[moved_tags]`, `[update]`, `` `update.enabled` ``, `"update.enabled`, `` `update.major` ``, `"update.major`, `"release-age.`, `PIN_TOOLKIT_MOVED_GIT`, `PIN_TOOLKIT_MOVED_IMAGE`, `PIN_TOOLKIT_MOVED_FLOATING`, `PIN_TOOLKIT_MOVED_*`, `tag-digest`, `oci-digest`.
- **docs patterns** — `README.md` (K.T23) and `nix/*.nix` (whole files) get the src patterns plus: `release-age.`, `git_exact`, `image_exact`, `min_days`, `update.enabled`, `update.major`, `"release_age"`.
- Non-vacuity: ≥ 1 src file, ≥ 1 nix file and (from K.T23) README.md were read. `nix/` reaches the crane sandbox through the fileset (`../nix`, K.T20, D118).
- A hit in `crates/pin-core/src/oci/**` other than decide.rs l.86/l.100 is reported to main, not fixed (M7's files).
- Test modules and `tests/` are not scanned (they assert old names are rejected). `PIN_TOOLKIT_MOVED_GIT` does not match `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`.

### E. Scenario coverage (review/owner item → check)

| item | check |
|---|---|
| H1 / O1 `--no-config` skips both | existing `load_sources_no_config_and_explicit_repo_file` (unchanged) + README text (T23) + designer edit (T25) |
| H2 defaults single-sourced, help bug | `runtime_defaults_are_the_consts` (T1), `help_states_registry_defaults`, `response_mib_help_says_default_32` (T13), `readme_key_table_matches_registry` (T22) |
| H3 reason texts use registry names | `reasons_name_registry_keys` (T4), `no_old_key_names` (T20) |
| H4 security docs + notice | `readme_security_rows_are_the_sensitive_keys` (T22), `help_ends_with_security_notice` (T13), review T19 |
| M1 per-layer validation, env names, host msg | T6 value tests, `env_rejects_bad_values` (T7), `hosts_env_names_are_validated`, `hosts_bad_key` (T10) |
| M2 show round-trip | `show_is_toml` (T16) |
| M3 merge per type | T15 tests |
| M4 `--no-x` flags | `bool_flag_pairs_last_wins` (T12) |
| M5 leaf rule, registry drives surfaces | `env_follows_leaf_rule`, `flags_follow_leaf_rule` (T2), `known_vars_are_the_registry_envs` (T7), `global_only_is_derived` (T9), `every_global_arg_is_registered` (T13), `schema_leaves_are_registry_keys` (T18) |
| M6 HM typed + checked | nix `settingsFail` rows (T21a), `hmMatchesSchema` (T21b) |
| M7 URL validator | `repo_url_rules` (T6), `repo_rejects` rows (T9) |
| M8 CI visibility | N/A in K (P) — T25 |
| M9 / O4 `gitlab-host` | `global_gitlab_host` (T10), `repo_global_only_keys` (T9), `gitlab_host_file_beats_gitlab_uri` (T10) |
| M10 spec §7.2 | T24 check |
| M11 docs drift | T22 tests |
| L1 version first | `repo_version_is_checked_first` (T9) |
| L2 / O8 helm keys removed | `repo_rejects` rows (T9) |
| L3 HM enable text | T21a (review by reading) |
| L4 / O7 old env names | `env_unknown_vars_warn` row (T7) |
| L5, L6, L8 | designer (T25) |
| L7 env-only stated | T23 README (D.2 list) |
| L9 | done in M7 |
| O2 env rename | T7 tests |
| O5 knobs | `net_settings_reach_resolver_env` (T11), `send_applies_the_configured_timeout`, `creds_use_the_configured_helper_timeout` (T5) |
| O6 / O9 strict parsing | T6, T7, T10, T12 |
| O10 schema | T17, T18 |
| `config check` | T14 |
| plan-review M5: global TOML error echoes a pasted token | `toml_errors_never_echo_the_line`, `global_toml_error_hides_a_pasted_token` (T10b) |
| plan-review H2: notice/README state the real credential model | `help_ends_with_security_notice` (T13, text §F.4), T19 checklist items 3 and 10, T23 prose |
| review "doctor" section | deferred (not in K): K.T24 adds the deferral line to spec §14.1's doctor follow-up (T24 check `doctor. section`) |
| orchestrator decision 6 (M8b: no credentials to an `http` alias) | K.T24 §14.1 carry-over line (T24 check `http. alias URL`) |

### Properties

- ∀k ∈ KEYS: name kebab per segment, unique; env = leaf rule; flags = leaf rule ∖ exceptions; default ∈ kind.
- ∀k with env: `k.env ∈ KNOWN` ⇔ registered (set equality).
- ∀ global arg of `command()`: registered; ∀ registered flag: arg exists.
- ∀k with flag and default: help contains `default {d}`.
- ∀ bool pair: last flag wins.
- ∀ Int k, ∀ layer that sets it: min, max accepted; min−1, max+1 rejected with the same message shape.
- ∀ rejected `*-env` value v: `!stderr.contains(v)`.
- ∀ bad file f: `stderr(config check f) = stderr(run with f)`.
- ∀ show output: parses as TOML; ∀ value line: key ∈ registry (Show::Value).
- ∀ schema leaf ↔ registry key (both directions); schema bounds ⇔ parser bounds; committed = generated.
- ∀ HM option ↔ global schema property; ∀ int option: accepts [min, max] exactly.
- Literal criteria (user-facing): the renamed key list (§D.1), the env set, `default 32`, the messages in §D.4, the old-name patterns (§D.6).

### F. Snippets

F.1 `crates/pin-core/src/keys.rs`

```rust
//! The settings registry (K, D100): every key's name, env var, flags, kind,
//! default, layers, security class and merge rule. Data only.

pub const DEFAULT_CONCURRENCY: u64 = 4;
pub const MAX_CONCURRENCY: u64 = 256;
pub const DEFAULT_TAG_LIST_PAGES: u32 = 1000;
pub const MAX_TAG_LIST_PAGES: u32 = 100_000;
pub const DEFAULT_TAG_LIST_MIB: u32 = 64;
pub const DEFAULT_RESPONSE_MIB: u32 = 32;
pub const MAX_LIMIT_MIB: u32 = 4096;
pub const DEFAULT_GITLAB_HOST: &str = "gitlab.com";
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_HELPER_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_RETRY_ATTEMPTS: u32 = 4;
pub const DEFAULT_RETRY_BASE_MS: u64 = 1_000;
pub const DEFAULT_RETRY_CAP_MS: u64 = 8_000;
pub const DEFAULT_RETRY_BUDGET_SECS: u64 = 60;
pub const DEFAULT_RETRY_AFTER_MAX_SECS: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Bool, Int { min: u64, max: u64 }, Enum(&'static [&'static str]),
                Host, Hosts, EnvName, AbsPath, Path, Url, Globs, Strings, Rules, Ids, Const(u64) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers(u8);
impl Layers {
    pub const NONE: Self = Self(0); pub const GLOBAL: Self = Self(1); pub const REPO: Self = Self(2);
    pub const ENV: Self = Self(4); pub const CLI: Self = Self(8);
    pub const fn or(self, o: Self) -> Self { Self(self.0 | o.0) }
    pub const fn has(self, o: Self) -> bool { self.0 & o.0 == o.0 }
}

/// `-` none · R resource cap · C credential binding · T trust · L leak-capable · P supply-chain guard
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class { None, Resource, Credential, Trust, Leak, Guard }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge { Last, Replace, Concat, ConcatDedup, PerKey, Never }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dflt { Bool(bool), Int(u64), Str(&'static str), Empty, Unset, Doc(&'static str) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show { Value, Comment, Hidden }

#[derive(Debug)]
pub struct Key {
    pub name: &'static str, pub env: Option<&'static str>, pub flags: &'static [&'static str],
    pub kind: Kind, pub default: Dflt, pub layers: Layers, pub class: Class,
    pub merge: Merge, pub show: Show, pub doc: &'static str,
}

pub mod name {
    pub const JSON: &str = "json";
    pub const CONCURRENCY: &str = "concurrency";
    pub const PIN_RELEASE_AGE_UNKNOWN: &str = "pin.release-age-unknown";
    pub const PIN_RELEASE_AGE_RELEASES: &str = "pin.release-age-releases";
    pub const MOVED_TAGS: &str = "moved-tags";          // a key, no trailing dot (N1): format!("{}.{e}", MOVED_TAGS)
    pub const MOVED_TAGS_RULES: &str = "moved-tags.rules";
    pub const MOVED_TAGS_FLOATING: &str = "moved-tags.floating";
    // … one per §D.1 row
}

const G: Layers = Layers::GLOBAL; const R: Layers = Layers::REPO;
const E: Layers = Layers::ENV;    const C: Layers = Layers::CLI;

pub static KEYS: &[Key] = &[
    Key { name: name::CONCURRENCY, env: Some("PIN_TOOLKIT_CONCURRENCY"), flags: &["--concurrency"],
          kind: Kind::Int { min: 1, max: MAX_CONCURRENCY }, default: Dflt::Int(DEFAULT_CONCURRENCY),
          layers: G.or(E).or(C), class: Class::Resource, merge: Merge::Last, show: Show::Value,
          doc: "Plugins and lookups run in parallel" },
    // …
];

pub fn get(name: &str) -> Option<&'static Key> { KEYS.iter().find(|k| k.name == name) }
pub fn env_names() -> impl Iterator<Item = &'static str> { KEYS.iter().filter_map(|k| k.env) }
pub fn leaf(name: &str) -> &str { name.rsplit('.').next().unwrap_or(name) }
```

F.2 Rust identifiers: RepoFile fields `pin: Option<PinTable>`, `moved: Option<MovedTagsTable>` with `#[serde(rename = "moved-tags")]`; env consts `MOVED_TAGS_GIT_EXACT` etc. may stay as named consts in env.rs only if they read their value from `keys::get(..).env` (prefer `keys::get(name::MOVED_TAGS_GIT_EXACT).and_then(|k| k.env)`).

F.3 `crates/pin-toolkit/src/config/value.rs`

```rust
pub fn parse_bool(name: &str, v: &str) -> Result<bool, String>;             // true/false/1/0, eq_ignore_ascii_case
pub fn parse_enum<'a>(name: &str, v: &str, allowed: &[&'a str]) -> Result<&'a str, String>; // exact; "expected a, b or c"
pub fn bounded(name: &str, v: u64, min: u64, max: u64) -> Result<u64, String>;
pub fn host(name: &str, v: &str) -> Result<(), String>;                     // pin_core::run::valid_gitlab_host
pub fn env_name(name: &str, v: &str) -> Result<(), String>;                 // secret check first, then grammar; never echoes v
pub fn looks_like_secret(v: &str) -> bool;                                  // SECRET_PREFIXES or len > 64
pub fn repo_url(name: &str, v: &str) -> Result<(), String>;                 // scheme ∈ {https,http,oci}; no '@' in authority; no '?' '#'
pub const SECRET_PREFIXES: &[&str] = &["glpat-", "gldt-", "glptt-", "glrt-", "gloas-",
                                       "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];
```

`limit_opt` in config/mod.rs becomes a thin call to `bounded` (same message, existing tests unchanged).

F.4 `crates/pin-toolkit/src/cli.rs`

```rust
// Plan-review H2: the real credential model (run.rs GitlabEnv::auth_source, REGISTRY_VARS run.rs:331,
// oci/registry.rs DOCKERHUB_* -> Docker Hub, GITHUB_TOKEN -> ghcr.io; README "Multi-registry support").
pub const SECURITY_NOTICE: &str = "\
Security: GitLab tokens go only to their own host: GITLAB_TOKEN to the primary GitLab host,
CI_JOB_TOKEN only to CI_SERVER_HOST, a [hosts] token-env only to the host it is bound to.
Registry logins go only to the host they are stored for: the docker credential chain
(REGISTRY_AUTH_FILE, config.json auths, credHelpers, credsStore), DOCKERHUB_USER/DOCKERHUB_TOKEN
to Docker Hub, GITHUB_TOKEN to ghcr.io. Every other host is queried anonymously; a repository
config can name hosts to query but never binds a credential to them.
See https://github.com/GRBurst/pin-toolkit#security";

pub fn command() -> clap::Command {
    let mut c = Cli::command().bin_name("pin-toolkit").after_help(SECURITY_NOTICE);
    for k in keys::KEYS {
        for (i, f) in k.flags.iter().enumerate() {
            // N3: if help_keeps_declaration_order is red, also set `.display_order(pos)`, pos = the
            // index of this id in `Cli::command().get_arguments()` (mut_arg re-pushes the arg).
            c = c.mut_arg(arg_id(f), |a| a.help(help_line(k, i)).long_help(None));
        }
    }
    c
}
fn arg_id(flag: &str) -> String { flag.trim_start_matches('-').replace('-', "_") }
/// i = 0: "{doc} (default {d}; `{name}`, {env})"; i = 1: "Turn off --{leaf} (`{name}` = false)".
fn help_line(k: &keys::Key, i: usize) -> String;
```

F.5 `show.rs` key/value formatting

```rust
fn seg(s: &str) -> Cow<'_, str> {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') { s.into() }
    else { toml::Value::String(s.into()).to_string().into() }
}
fn key(segs: &[&str]) -> String { segs.iter().map(|s| seg(s)).collect::<Vec<_>>().join(".") }
// Lines::push(key, value: toml::Value, origin) → "{key} = {value}[  # {origin}]"
// Lines::meta(key, value, origin)               → "# {key} = {value}[  # {origin}]"
```

F.6 `config/schema.rs`

```rust
pub enum Scope { Global, Repo }
pub fn render(scope: Scope) -> String;                       // pretty JSON + '\n'
fn generate(scope: Scope) -> serde_json::Value {             // schema_for!(GlobalFile|RepoFile) → to_value
    let mut v = …; for k in KEYS.iter().filter(|k| k.layers.has(scope.layer())) { annotate(&mut v, k) } v }
fn annotate(root: &mut Value, k: &Key);                      // description, default, minimum/maximum, enum, x-pin-env/flags/layers/class/merge; EnvName: maxLength 64 + x-pin-secret-prefixes = value::SECRET_PREFIXES (M6)
fn resolve<'a>(root: &'a mut Value, name: &str) -> Vec<&'a mut Value>; // follows properties, $ref→$defs, additionalProperties for <templates>, every oneOf branch
fn version_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema; // {"type":"integer","const":1}
```

F.7 README renderer (test-only, `tests/readme_keys.rs`): `fn row(k: &Key) -> String` → `| \`{name}\` | {kind} | {default} | {layers: global, repo, env, cli} | {env or —} | {flags or —} | {merge} | {class letter} |`; block = header + rows in `KEYS` order.

### G. Test data

G.1 Fixtures inline in tests (TOML strings): repo FULL (new names, helm aliases only), global FULL (json, concurrency, gitlab-host, walk, limits with all ten keys, hosts of every kind with ca-file).

G.2 New `config show` defaults block (tests/cli.rs `config_show_prints_defaults`, shape; exact paths come from the fixture):

```
# config.global-file = "none"
# config.repo-file = "none"
pin.update = false
pin.update-major = false
pin.min-age-days = 0
pin.release-age-unknown = "allow"
pin.release-age-releases = true
pin.release-age-undated = "unknown"
moved-tags.git-exact = "block"
moved-tags.image-exact = "warn"
moved-tags.floating = "quiet"
moved-tags.rules = []
# moved-tags.accept = false
concurrency = 4
walk.gitignore = true
json = false
# verbosity = "default"
limits.tag-list-pages = 1000
limits.tag-list-mib = 64
limits.response-mib = 32
limits.http-timeout-secs = 30
limits.helper-timeout-secs = 30
limits.retry-attempts = 4
limits.retry-base-ms = 1000
limits.retry-cap-ms = 8000
limits.retry-budget-secs = 60
limits.retry-after-max-secs = 30
gitlab-host = "gitlab.com"
plugins.gitlab-ci.run = …
```

### H. Docs

H.1 README (K.T22/T23): `### Settings reference` (generated, markers), `## Security` (marker table: setting · what leaves · to whom · mitigation · layers; then prose on the real credential model of K.T23/D123 — GitLab tokens per host (`GITLAB_TOKEN` → primary, `CI_JOB_TOKEN` → `CI_SERVER_HOST` only, `[hosts]` `token-env` → its bound host only), registry logins per stored host (docker credential chain, `DOCKERHUB_*` → Docker Hub, `GITHUB_TOKEN` → ghcr.io), everything else anonymous — repo-chosen hosts, ca-file, debug, guards and weakening), CLI table without defaults/bounds plus the `--no-x` rows, env bullets with the §D.4 messages (plan-review M7), merge paragraph (§D.5), interaction matrix (review: `--accept-moved` × `moved-tags`; env weaker × repo with the warning; `release-age-undated` × `release-age-unknown`; `release-age-releases = false` × `release-age-unknown = block` → undated GitLab versions blocked; `min-age-days = 0` → no age check, no Releases API calls; `--only/--skip` × `run`; `--kind` × `kinds`; `--check` implies `--dry-run`; `--config` × `--no-config` × `PIN_TOOLKIT_CONFIG`), fixed constants with reasons (§C), `config check`, `config schema` + `#:schema`, renamed-key note. Every `.pin-toolkit.toml` example uses the new names.

H.2 Spec (K.T24) as listed in the task; decisions D100–D124 copied from §C; owner answers from owner-decisions.md as K-O1…K-O10 (the spec already has O1–O9).

### I. Interactions

I.1 M7 (parallel). K stays out of `oci/**` except `oci/decide.rs` l.86 (comment) and l.100 (text) — M7's invariant keeps decide.rs untouched, so no textual conflict. Other shared files, different hunks: `crates/pin-core/src/run.rs` (K: docs l.31-66, defaults, `creds()`; M7 T6: `Memos.chart_digest`), `crates/pin-gitlab-ci/src/policy.rs` (K: docs l.145,147; M7 T18-22: visibility), `crates/pin-gitlab-ci/tests/plugin.rs` (K: 13 expectations; M7 T18-22 new tests), `crates/pin-toolkit/src/show.rs` tests and `tests/cli.rs` (K: T16; M7 T24 KINDS rows — M7 T24 edits pin-gitlab-ci `lib.rs` KINDS, show.rs tests, tests/cli.rs, enable.rs and forbids `known.rs`; boolean `kinds` show lines stay valid TOML), `crates/pin-core/Cargo.toml` (K.T4: doc l.20; M7: `[[test]] oci_chart`). M7 texts that must use `pin_core::keys::name` once K is on main: T8 chart_decide.rs `release age unknown ({host}; release_age.unknown = block)` → `name::PIN_RELEASE_AGE_UNKNOWN`; T23 `moved_tags.image_exact = warn`, `moved_tags.floating = quiet`, `moved_tags.rules[0]` (come from moved.rs → automatically renamed); T4 `(limits.response-mib)` unchanged. K.T20's guard fails on merge until they do.

**M7 follow-up on rebase** (plan-review M8; input for the orchestrator's M7 amendment, orchestrator decision 10):
1. M7 plan Invariant (m7-helm-oci.md l.9) "config keys and every existing reason text stay unchanged" → "… unchanged except K's renames (K is on main)".
2. `crates/pin-core/src/oci/chart_decide.rs:84` `release age unknown ({}; release_age.unknown = block)` → `format!("release age unknown ({host}; {} = block)", keys::name::PIN_RELEASE_AGE_UNKNOWN)`; chart_decide.rs:60 `ctx.update.enabled` is a Rust identifier and stays.
3. Test expectations with old texts: `crates/pin-core/tests/oci_chart.rs` l.365, 374 and `crates/pin-gitlab-ci/tests/plugin.rs` (≈l.2535 `release age unknown (ghcr.io; release_age.unknown = block)`) → `pin.release-age-unknown`.
4. Planned M7 T23 expectations `moved_tags.image_exact = warn`, `moved_tags.floating = quiet`, `moved_tags.rules[0]` in oci_chart.rs / plugin.rs / helm_oci.rs → `moved-tags.image-exact`, `moved-tags.floating`, `moved-tags.rules[0]` (the text comes from moved.rs, the expectations must follow).
5. M7 tests that write a `.pin-toolkit.toml` or set env use the K names (K.T8/K.T7): `[pin]` (`update`, `update-major`, `min-age-days`, `release-age-*`), `[moved-tags]` (`git-exact`, `image-exact`, `floating`, `rules`), `PIN_TOOLKIT_MOVED_TAGS_*`.
6. Planned M7 T27 README text `moved_tags.rules = [{ match = '^oci://', action = "block" }]`, `image_exact = block` → `[moved-tags]` / `rules`, `image-exact` (K.T23's guard scans README).
7. Planned M7 T28 spec texts (D94/D96 and new as-built notes) use the K names; older historical notes keep theirs.
8. M7 `show.rs`/`tests/cli.rs` expectations for new KINDS rows use the K.T16 format (`plugins.<id>.kinds.<kind> = true  # default`).
9. `Creds::with_helper_timeout` (oci/registry.rs:234) is documented as "Test hook"; after K.T5 it is production plumbing — fix the doc comment (off-limits for K; plan-review N2).

I.2 V/P (designer, K.T25): P §6.5 l.671/692 + PT-G6; §7.1 defaults.rs; §8.1 `[pin]` scalars now built (P adds `own`, `[[pin.rules]]`); §8.6 l.1082-1093 + PD52 + P7-2 l.95; §8.8 l.1139 + PT-C23 l.2546/2660; §11.6 l.2231 class column (L5), rows l.2252/2254 renamed; §12.1 TRUST_NOTICE; L6 state naming; M8 CI visibility; change list l.2952. V: L8 own-path-api.

### Planted violations

| task | plant | must make red | seen |
|---|---|---|---|
| T1 | literal 8 in Limits::default / literal "gitlab.com" | runtime_defaults_are_the_consts | [x] |
| T2 | MOVED_GIT_EXACT env / default outside bounds | env_follows_leaf_rule / defaults_fit_their_kind | [x] |
| T3 | drop `debug` row | env_names_are_the_known_set | [x] |
| T4 | snake moved reason | reasons_name_registry_keys | [x] |
| T5 | no `with_timeout` call in `send` / no `with_helper_timeout` | send_times_out_after_configured_timeout / creds_use_the_configured_helper_timeout | [x] |
| T6 | accept `ghp_` / exclusive max | env_name_grammar_and_secrets / bounded_inclusive | [x] |
| T7 | accept `yes` / old env known | env_rejects_bad_values / env_unknown_vars_warn | [x] |
| T8 | serde alias `update` | repo_old_keys_are_unknown_fields | [x] |
| T9 | keep `values` / prepass order | repo_rejects / repo_version_is_checked_first | [x] |
| T10 | echo token-env value / bounds 0.. | hosts_env_names_are_validated / global_rejects | [x] |
| T10b | render global TOML errors with `e.to_string()` | toml_errors_never_echo_the_line / global_toml_error_hides_a_pasted_token | [x] |
| T11 | skip retry.cap | net_settings_reach_resolver_env | [x] |
| T12 | no overrides_with on both `json` and `no_json` | bool_flag_pairs_last_wins | [x] |
| T13 | "(default 8)" / unregistered arg / `display_order(999)` on json | response_mib_help_says_default_32 / every_global_arg_is_registered / help_keeps_declaration_order | [x] |
| T14 | check skips plugin validation | config_check_matches_run_errors | [x] |
| T15 | ignore merge = Replace | merge_rule_matches_registry | [x] |
| T16 | unquoted host key | show_is_toml | [x] |
| T17 | no deny_unknown_fields on PinTable | schema_has_structure | [x] |
| T18 | registry max only / unregistered LimitsTable field | committed_schemas_match / schema_leaves_are_registry_keys | [x] |
| T20 | `// release_age.unknown` in run.rs | no_old_key_names | [x] |
| T21a | ints.unsigned concurrency / envName without addCheck | settingsFail concurrency=0 / settingsFail token-env `ghp_…` | [x] |
| T21b | drop retry-cap-ms / between 1 255 / drop `ghr_` from secretPrefixes | hmMatchesSchema | [x] |
| T22 | wrong default in README block / keep "(default `4`)" in the CLI table | readme_key_table_matches_registry / the T22 CLI-table defaults clause of its check | [x] |
| T23 (shell) | keep the `yes/no, on/off` env bullet | the T23 `! grep -qF 'yes/no, on/off'` clause | [x] |
| T23 | `[moved_tags]` in README | no_old_key_names | [x] |

### J. Coverage gap (run by hand)

- reqwest honouring the per-request timeout against a slow server (unit test proves only that the request carries it): `PIN_TOOLKIT_HTTP_TIMEOUT_SECS=1` against a `nc -l` that never answers → `timed out` within ≈1 s.
- Taplo/VS Code with `#:schema` pointing at the raw URL — works only after the first release tag that contains `crates/pin-toolkit/schemas/`.
- HM module in a real Home-Manager activation, and cross builds (`canExecute` false → unchecked).
- Secret heuristics have false negatives (tokens without a known prefix ≤ 64 chars) — documented, not tested beyond the list.
- `--help` rendering width/wrapping is eyeballed once.

### K. Security review checklist (T19)

1. No `*-env` value is echoed on any path (plan-review M5): `value::env_name` messages; global-file TOML errors carry no source excerpt (K.T10b, D124; toml 0.9's `Display` prints the offending line, so a token under a typo'd key such as `token_env` or under a `kind` that lacks the field would be printed); serde `invalid type: string "…"` messages quote a string value — a `*-env` key is string-typed, so a token only reaches them when pasted as the value of a non-string key (e.g. `concurrency = "ghp_…"`) — K accepts this, the T19 reviewer decides; a non-string `token-env` value (serde `invalid type: integer …`) quotes no string; the repo file keeps toml's excerpt (no `*-env` keys).
2. `gitlab-host` from the global file: can a repository file or env from the repo influence it? (repo → global-only error; precedence D109.)
3. Primary host vs `[hosts]`: `GITLAB_TOKEN` still goes only to the primary host; `CI_JOB_TOKEN` only to `CI_SERVER_HOST`; `token-env` only to its bound host (run.rs `GitlabEnv::auth_source`); registry credentials unchanged (docker credential chain per host, `DOCKERHUB_*` → Docker Hub, `GITHUB_TOKEN` → ghcr.io; `REGISTRY_VARS` run.rs:331).
4. `ca-file` still absolute-only; HM `strMatching "^/.*"`.
5. Alias URL validator: http allowed (D108) — acceptable?; IDN/percent-encoded userinfo (`%40`), `@` in path vs authority.
6. Host-key grammar unchanged (`valid_gitlab_host`).
7. Timeout/retry knobs: lower/upper bounds prevent `0` timeouts that disable protection and huge budgets that hang CI; `retry-budget-secs = 0` semantics.
8. `config check` reads only the named file; no network, no env.
9. `config show` quoting cannot be broken by host names or paths containing quotes/newlines (`toml::Value` escaping).
10. `--help` notice (§F.4) and README `## Security` state exactly the model of item 3 (plan-review H2) — no claim that `[hosts]` governs registry credentials.

### Risks

1. schemars needs a network fetch; the nix vendoring must see the new Cargo.lock entries (crane `vendorCargoDeps`) — first `nix-check` after T17 confirms.
2. Test churn in tests/cli.rs across T7/T8/T12/T13/T14/T16 → serialize; conflicts with M7 T24 rows.
3. schemars output order/format changes on a minor upgrade → committed-schema drift; the drift test catches it, regenerate.
4. `mut_arg` on `global = true` args: must run before the command is built (it does: `command()` is called before `get_matches`).
5. Show format change breaks users' scripts that grep it (only the owner; nix checks updated).
6. Removing HM freeformType breaks any HM config with keys outside the closed set (only the owner).
7. `../nix` and README.md in the crane fileset (D118): every nix or README edit rebuilds the crane test derivation — slower nix-check, no correctness risk; the first nix-check after K.T20 (K.T21a) confirms the guard reads nix/ in the sandbox.

### Open questions

None blocking; Open for main below.

### Open for main

1. D100 registry in `pin_core::keys` (not pin-toolkit).
2. D110 O5 knob names/bounds (§D.1 rows 8–14), all in `[limits]`, env but no CLI flags; fixed constants list with reasons (§C).
3. D109 `gitlab-host` precedence: global file above `GITLAB_URI`/`CI_SERVER_HOST`.
4. D115 schemars for structure + registry metadata patch (new dep; needs network once).
5. D116 schema location in `crates/pin-toolkit/schemas/`, no versioned `$id`, README `#:schema` URL template at the release tag.
6. D108 alias schemes `https|http|oci` (keep http?).
7. D114 `config check` defaults to `--repo` and prints `{file}: ok`.
8. D118 README.md added to the crane fileset (README edits rebuild nix checks).
9. D119 HM drops freeformType.
10. M7 coordination (§I.1): 2-line overlap in `oci/decide.rs`; M7 T8 text must use `pin_core::keys::name::PIN_RELEASE_AGE_UNKNOWN` after K lands; K.T20 fails the merge otherwise.
11. K.T25 is designer work on branch `vars` — who runs it.

### Orchestrator decisions on Open for main (2026-11-15)

0. Base: k-config is rebased onto branch `host-norm` (c44e38d, pending owner merge). host-norm already took **D99** (host normalisation) → this plan's decisions shift by one: D99→D100 … D122→D123 (fix at plan review). [Applied at plan review M9; the new decision D124 follows.]
1. Accept: registry in `pin_core::keys`.
2. Accept: O5 knobs in `[limits]` with env vars, no CLI flags (owner O5 asked for configurability, not flags; flags can be added later without a break).
3. Accept: `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > global `gitlab-host` > `GITLAB_URI` > `CI_SERVER_HOST` > gitlab.com. Reason: our own explicit setting beats ambient foreign variables. D37 unchanged (CI_JOB_TOKEN only ever to CI_SERVER_HOST).
4. Accept: schemars (license check in deny.toml; record dependency count/size in the commit body).
5. Accept.
6. Keep `http` (internal ChartMuseum/Nexus repos exist). Record for M8b: credentials are never sent to an `http` alias URL (refuse with a clear reason); spec §14.1 carry-over.
7. Accept.
8. Accept.
9. Accept: the build-time schema check replaces what freeformType gave us; same package ships module and binary.
10. Order: K lands on main before M7's T23+; M7 branch then rebases onto K and changes the T8 text to use `pin_core::keys::name::PIN_RELEASE_AGE_UNKNOWN` (M7 follow-up task, orchestrator). K.T20 stays strict. [Plan review M8: the full list for that follow-up is §I.1 "M7 follow-up on rebase".]
11. K.T25 (designer edits on branch `vars`): orchestrator spawns a separate designer agent after K.T24; not part of the K implementer's lanes.

### Plan-review fixes (plan-review-k.md: H1–H3, M1–M9, L1–L10, N1–N4)

All findings applied with the reviewer's fix text unless noted.

| finding | where | change |
|---|---|---|
| H1 | §D.6, K.T20, K.T23, D118, D122 | patterns split into src (non-test part, up to the first column-0 `#[cfg(test)]`) and docs (README, nix); identifier-safe forms (`` `update.enabled` ``, `"update.enabled`); added `"release-age.`, `PIN_TOOLKIT_MOVED_*`, `git_exact`, `image_exact`, `"release_age"`; non-vacuity per scope; oci/** hits reported; README count ≈43 |
| H2 | §F.4, K.T13, K.T23, D123, §H.1, §K items 3/10 | notice and Security text state the real model (verified against run.rs `auth_source`, `REGISTRY_VARS` run.rs:331, oci/registry.rs, README Multi-registry support) |
| H3 | Invariants, every check | `--all-features` on every cargo test/check; K.T1 adds `cargo check -p pin-core --all-features --all-targets` |
| M1 | K.T4, K.T7, K.T8, K.T10, K.T16 | named test changes added (env rows, bool loop, `boolean` const, debug.rs:96, config_layers l.41/415, `expected u64`, host-norm tests, tls.rs ×3); T16 list cut to verified files |
| M2 | K.T12, planted table | plant on both `json` and `no_json` |
| M3 | §D.2, K.T2 | `ENV_EXCEPTIONS` = {`config.repo-file` → `PIN_TOOLKIT_CONFIG`} |
| M4 | K.T13 | args with a long only; help read via `get_help()` |
| M5 | new task K.T10b, D124, §K item 1, Invariants | real task with RED (unit property + binary test: pasted token absent from stderr) |
| M6 | K.T21a, K.T21b, K.T18, D106 | HM `envName` addCheck (prefixes, ≤ 64), schema `x-pin-secret-prefixes`/`maxLength`, behavioural nix comparison; checks.nix `validated` → `config check` |
| M7 | K.T22, K.T23, §H.1 | CLI table without defaults/bounds (+ check clause), `--no-x` rows, presence-only paragraph, env bullets, "exact lowercase" |
| M8 | §I.1, decision 10 | "M7 follow-up on rebase" list (9 items) |
| M9 | whole plan | D99–D122 → D100–D123; base = host-norm c44e38d; SNAPCHECK/Cargo.lock stay against 2b01231 |
| L1 | K.T1 | `DEFAULT_CONCURRENCY: usize = keys::DEFAULT_CONCURRENCY as usize` |
| L2 | K.T1, K.T4, K.T5 | line refs updated to host-norm; policy.rs:137, ver/age.rs:156/400, gitlab.rs:1400 added |
| L3 | K.T5 | assert on `RegError::Network` text + the 2 s bound; struct-update syntax fixed |
| L4 | K.T9 | `GLOBAL_ONLY` = segments whose keys are all G∧¬R, mixing property; repo `json` behaviour change named |
| L5 | K.T14 | `config file not found: {file}` |
| L6 | K.T17, Invariants | workspace dependency; cargo-deny/dep-count in commit body |
| L7 | K.T26, K.T17 | SNAPCHECK `= 2` clause and a Cargo.lock subset assertion |
| L8 | Lanes, depends | serialize lists; T7 ← T4, T8 ← T7, T17 ← T14, T18 ← T16, T22 ← T20 |
| L9 | K.T24, §E | decision-6 carry-over and the doctor deferral line (verbatim) + check greps |
| L10 | K.T3, K.T7 | 28-name wording; `GITLAB_HOST=a b` dropped from RED |
| N1 | §F.1, K.T8 | `name::MOVED_TAGS = "moved-tags"`, `format!("{}.{e}", …)` |
| N2 | §I.1 item 9 | `with_helper_timeout` "Test hook" doc → M7/after K |
| N3 | K.T13, §F.4 | test `help_keeps_declaration_order` (+ plant); `display_order` only if red |
| N4 | K.T21a | HM `gitlab-host` grammar accepts upper case |

Deviations / choices among the reviewer's options:
1. H1 nix scope: of the two offered options I chose "add `../nix` to the crane fileset" (K.T20, D118) over a second `! grep -rF` pattern list in checks.nix — one list, non-vacuous in `nix flake check`; cost: nix edits rebuild the crane test derivation.
2. H1 cut line: "first `#[cfg(test)]`" is made precise as "first line equal to `#[cfg(test)]` at column 0" — run.rs has an indented `#[cfg(test)]` on a fn at l.502 that would otherwise hide l.502–2056 (Limits, `creds()`, docs) from the scan.
3. H2 notice wording follows main's call (explicit `DOCKERHUB_*` → Docker Hub, `GITHUB_TOKEN` → ghcr.io, "every other host anonymous") instead of the reviewer's shorter text; "a repository config can only add hosts that are queried without credentials" is replaced by "can name hosts to query but never binds a credential to them", because a repo-named host that has a docker credential (e.g. `oci://ghcr.io/…` alias) or is the primary host does receive it.
4. M5 is a separate task K.T10b (main's call), not extra rows in K.T10; besides the reviewer's unit rows it has a binary test on stderr.
5. M6 K.T21b compares by behaviour (each schema prefix + `"ABC"` rejected, 64/65 chars) instead of list equality — no plumbing of `secretPrefixes` out of the module; extra HM prefixes would only be stricter.
6. M7 CLI table: defaults and bounds removed (not generated between markers) — simpler; a check clause keeps defaults out.
7. L3: reqwest's `Display` may not contain "timed out"; the elapsed-time bound is the criterion and the text is recorded, not asserted.

### Open for main (after plan review)

12. D124 (new): global-file TOML errors lose toml's source excerpt (`{message} at line L, column C`); the repo file keeps it. Accept?
13. D118 widened: `../nix` joins README.md in the crane fileset (deviation 1). Accept?
14. §K item 1 residual: a token pasted as the value of a non-string key (`concurrency = "ghp_…"`) is still quoted by serde's `invalid type: string "…"`; K leaves it to the T19 reviewer. Accept, or widen K.T10b to sanitize `invalid type` messages?
15. §I.1 "M7 follow-up on rebase" (9 items) is input for the orchestrator's M7 amendment — who amends the M7 plan, and when?

### Orchestrator decisions on Open for main 12–15 (2026-11-15)

12. D124 applies to EVERY config file (global, repo, later group): config errors print `{message} at line L, column C`, never a source excerpt. Reason: repo files are printed in CI logs and a pasted secret is just as likely there; one rule is simpler to test.
13. Accept `../nix` in the crane fileset.
14. Widen K.T10b: no config error message may echo a VALUE from the file (serde `invalid type: string "…"` included). Messages name the key and the expected type/bound only (`concurrency: expected an integer 1..=256`). RED test: a `ghp_…` value under a typed key (`concurrency = "ghp_…"`) and under an unknown key is absent from stderr, for the global and the repo file.
15. The M7 rebase follow-up (§I.1 list) is done by the M7 T23+ implementer as its first task after K is on main; the orchestrator adds it to the M7 plan then.
16. (Clarifies 14 for K.T6) Validator error texts never echo the value, for any source (file, env, CLI): `{name}: expected true, false, 1 or 0` instead of `… got "{v}"`. One rule, no per-source branching; the key name and the source (file:line or env var name) locate the problem.
17. (After T10b, orchestrator) K.T10c added: the remaining value echoes found by T10b's implementer are removed too — repo `gitlab-hosts` entry errors, moved-tags regex/glob errors, image-path errors (pin-core messages: allowed in this task despite the oci/** and pin-core forbids, only the message text), CLI `--gitlab-host` (via `value::host`). Messages keep key name + what was expected (+ for regex: the regex error kind, not the pattern). RED: a `ghp_…`-shaped value in each position is absent from stderr. Accepted T10b deviations: shared `config::toml_error` in config/mod.rs used by global.rs and repo.rs; `unsupported version (expected 1)` without the version; `[hosts]` binding errors point at the table header line.
18. (After T14, orchestrator; checkpoint gate verified rc 0, 888/0, nodefault 147 at 283a936) K.T18b added before the T19 security checkpoint: (a) the last value echoes go too — `parse_kind` `got "{v}"`, invalid CI_SERVER_HOST/GITLAB_URI messages in pin-core run.rs (name the variable, not its value), globset InvalidRange text, global ``invalid host `{h}` in hosts`` (name the table entry position, not the host text); RED per position with a `ghp_…`-shaped value; (b) `config check` rejects run-only global flags like other subcommands (`--only`/`--skip` etc. → exit 2, same message family) and does not print unknown-env-var warnings twice (once is fine); (c) `--verbose` help "default default" fixed. Accepted T11 call: net-setting bounds tested by two property tests, global_limits_bounds_and_keys unchanged.
19. (After T18b, orchestrator; gate rc 0 902/0 nodefault 161, nix-check ok at 1857d9f) Echo rule refined: NAMES may be echoed (config keys, plugin/kind ids, helm alias names, host keys that passed host validation), VALUES never (anything on the right of `=`, env values, flag values that are not names). `config schema` rejects run-only flags like `config check` (fix in the T19 follow-up). README host-error quotes → K.T23. Accepted T15–T18b calls 1–7 of impl-k-c (JSON-pointer resolve, `<template>` segments, const+enum, `[hosts]` error position from DeTable, GITLAB_URI hint wording, fixed glob error text, presence-only flags state no default).
20. (T19 security review, .superpowers/sdd/2026-11-14-config-review/security-review.md: continue, 0 H / 1 M / 5 L / 6 N) Orchestrator calls:
    - M1: when `CI_SERVER_HOST` is set (a CI job), the global-file `gitlab-host` is IGNORED; if it differs from the host that wins, one stderr warning names both hosts (names, no values). `--gitlab-host` and `PIN_TOOLKIT_GITLAB_HOST` still win in CI (explicit for this run). Precedence outside CI unchanged (D108). Reason: before K no file could move the primary host away from the CI instance, so the job's GITLAB_TOKEN could not leave it; keep that property. Consistent with the variables design (global config ignored in CI unless named). README + D108 updated. Owner may veto.
    - L1 fix (numeric flags parsed as strings via `value::parse_int`, no clap echo). L2 fix (single-line string rendering in show, reject control chars in alias URLs and every string value read from a file where a newline makes no sense, escape control chars in `toml_error`). L3 fix: `token-env` rejects job-scoped GitLab secrets `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, `CI_DEPENDENCY_PROXY_PASSWORD`, `CI_DEPLOY_PASSWORD` (exit 2, names the key). L4: help + README say that without a global file / with --no-config, GITLAB_TOKEN goes to the primary host (gitlab.com unless CI_SERVER_HOST/GITLAB_URI/flag/env). L5: add `dckr_pat_`, `dckr_oat_` to the secret-prefix list.
    - N1 notice wording fix (registry logins also go to the token server the registry names). Other N items: implementer's call if ≤ ~10 lines each, else record as accepted with reason.
21. (After T21b + k-docs joined at d882d5d; gate rc 0 914/0 nodefault 173, nix-check ok) K.T19c added before K.T24, orchestrator:
    (a) weakening warnings: whenever an env or CLI value for a security-relevant key (class S in KEYS: moved-tags.*, pin.min-age-days, pin.release-age-unknown, and any other key the registry marks security-relevant) is weaker than the value the lower layers (defaults+global+repo) produced, print ONE stderr warning per key naming key + source (env var name / flag), no value. Replaces the "weaker than default" comparison. README sentence marked `<!-- K.T19c … -->` updated accordingly, marker removed.
    (b) helm-repo `username-env`/`password-env` refuse the job-scoped CI secrets like `token-env` (review docs N5).
    (c) `--only <plugin>` naming a plugin whose config has `run = false`: one stderr notice that nothing ran for it (exit code unchanged) (docs N4).
    (d) README guard: `key_names.rs` also scans README.md for the §D.6 patterns (K.T23's guard part, not done on k-docs).
    (e) README Home Manager section (≈ l.68–100) matches the typed module of K.T21a (no freeform, `config check --global` at build).
    (f) drift test `defaults_match_registry`: every default printed in README/help/show/schema/HM equals `pin_core::keys` (from design-k-t25's review; covers defaults not read from keys::DEFAULT_* yet).

### Close-out (K.T26, 2026-11-19)

Every task above is ticked (K.T25 on branch `vars`: e603723 + 3ba9ed3). Tasks added by orchestrator decisions, without own checkbox lines, are done too: K.T10c (65f8fe4, decision 17), K.T18b (1857d9f, decision 18), K.T19 security fixes M1, L1–L5, N1, N2, N4–N6 (756c73a … 16a8aa2; N3 accepted), K.T19b (e1d3491), K.T19c (a)–(f) (9822a52, 9b5fac4, c7dbcbe, 14dff08, 71f0fae, 784d33c; decision 21). The planted-violation rows are ticked from the `planted:` lines of the task commits; the two shell plants without a commit line (T22 `(default `4`)` in the CLI table, T23 `yes/no, on/off` bullet) were re-run at close-out: each made its check clause fail. Spec: K.T24 (a9889a7, D100–D130). K.T26 check results: `.tmp/k-e-report.md` (worktree, not committed).

# Plan: m-r-remote-reads
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestone M-R (the remote-read gate: a repository's own `.pin-toolkit.toml` may turn on the remote reads of P §9.9, and a personal setting decides whether that applies) of the approved designs. Scope (authoritative): V §15.1 row 5a (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2584) and P (docs/superpowers/specs/2026-11-12-projects-policy-design.md, rev 8.3.1) §9.10 (all of it, rev 8.1 decision order), §9.11 (the host test the gate's H uses), §6.6 (`config show` lines), §12.1 (help of `--repo-remote-reads` and `state`), §12.3 (README "Remote reads" text, R18/R19), §13 (PT-C26–PT-C31 M-R parts, PT-C32 M-R part, PT-C33; §13.3 properties; §13.4 planted rows), §17 (M-R bullets and milestone row), PD56, PD57, PD60, PD61, P8-9, P8.1-1…P8.1-11 (M-R parts), P8.3-6 (PD67 `is_ci`), P8.3-8 (typed HM options). Owner decisions: .superpowers/sdd/2026-11-12-variables/notes.md rounds 7 and 8 (modes allow|ask|ask-once|deny, default allow; state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` like mise trust, never written to config.toml; declarative allow/deny in the global config win; `state export [--format toml|nix] [--all]`, `state prune`; `config show` notice; hint after always/never; typed HM options; `is_ci` = only `CI` truthy; no prompt in CI). Main spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md (D1–D242; this plan adds D243–D266). Only `own-path-api` exists as a switch; `api-includes`, `api-sources`, `api-downstream`, `check-upstream`, `api-templates` plug into the same table later (V1e-1, V1e-2, V1f). M-G comes after M-R: the group-file refusal, PT-C26's trusted-group and loose-in-trusted-folder variants and PD44 are M-G's (D263). Read "Design notes" (bottom) first; §A.2 lists what already exists. Worktree /home/pallon/projects/pin-ci-images/.worktrees/mr, branch `mr`, BASE = `git rev-list -1 --grep='^M-O.T30:' HEAD` (f69ac50).
Invariants:
  - Cargo env for every verify: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Nix env: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`. `B=$(git rev-list -1 --grep='^M-O.T30:' HEAD)`.
  - Two commands per task. `check:` is **grep-only** (the router's check env has no cargo); it proves the named tests and symbols exist. `verify:` is what the implementer runs before the commit and quotes in the commit body. Abbreviations: V_CORE = `cargo test -p pin-core --all-features && cargo test -p pin-core --no-default-features && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`. V_TK = `INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo clippy -p pin-toolkit --all-targets -- -D warnings`. LEGS = V_TK plus `cargo test -p pin-toolkit --no-default-features --features gitlab-ci` and `cargo test -p pin-toolkit --no-default-features --features helm`. GATE = `bash scripts/gate.sh`. NIX = `bash scripts/nix-check.sh`. SNAP0 = `test -z "$(git diff --name-only --diff-filter=MD "$B" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. CARGO0 = `git diff --quiet "$B" -- Cargo.lock '*Cargo.toml'`. GATE runs in T8, T12, T20, T24, T28, T32, T34, T37. NIX runs in T9, T10, T33, T37: `hmMatchesSchema` needs a new global key's HM option in the same commit.
  - One commit per task, `git -c commit.gpgsign=false commit`, message `M-R.Tn: <summary>`.
  - Lanes (§B.3). Lane 0 (T1–T8, pin-core only) is serial and first. Then Lane A (T9–T12: config surface) and Lane B (T13–T20: renderers, state file, terminal) run in parallel on disjoint files. Each lane may use its own worktree, `.worktrees/mr-a` and `.worktrees/mr-b` (branches `mr-a` and `mr-b` off `mr` after T8). The Join (T21–T37) starts after the orchestrator merges `mr-a` and then `mr-b` into `mr`, runs GATE, and removes the lane worktrees and branches.
  - RED first. Add each new symbol as a stub that is free of `todo!()` (`false`, `0`, `""`, `&[]`, `vec![]`, `None`, a no-op body, a default value) so the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour that already exists; its planted violation is its red. The commit body carries "red seen: <test>: <failure>" and "planted: <what> -> red seen".
  - Existing tests stay unchanged except those a task names, with the reason. The default `config show` lines (show.rs `renders_defaults`, tests/cli.rs default-show assertions, README defaults block) gain the new keys in T9, T10 and T12. keys.rs `env_names_are_the_known_set` and `file_keys_are_the_renamed_set` gain the names in T9 and T10. repo.rs `global_only_is_derived` gains `repo-remote-reads` in T9. cli.rs `help_states_registry_defaults` gains a row if it enumerates keys (T9). In T22, own_path.rs, own_path_helm.rs and config_layers.rs assertions that compare the whole `-v` stderr of a run whose **repository** file sets `own-path-api = true` gain the gate's applied note (D245). The task lists each changed test.
  - Snapshots: M-R changes NO insta snapshot (no fixture widens a switch). SNAP0 holds in every task.
  - stdout contract. When no repository file widens a switch (W = ∅), the stdout and stderr of a run are byte-identical to BASE at every level. `config show` gains only the lines of D256. The gate never touches stdout. A prompted run's stdout equals that of the run with the equivalent decision (§13.3 property, T25). JSON `schema_version` 1 is unchanged and gets no new field: the gate's warnings travel in the existing `warnings[]` (class `trust`, or `config` for the state file).
  - I-PROMPT (main, D245). Every prompt happens in the synchronous gate phase, after every project's configuration is folded and before `Ctx::for_run` and the first request. No request precedes any prompt. Test: `prompt_before_any_request` (T25).
  - I-CI (PD57, PD60). When `pin_core::ci::is_ci(env)` is true, nothing opens, creates or writes the state file: the run, `config show` and `state export`/`state prune` all keep away from it. Fixture bytes and mtime stay unchanged, and a planted unparsable file gives no warning.
  - I-NOCONFIGWRITE. Nothing writes the global config: not a run, not the hint, not `state export`, not `state prune`. Tests compare its bytes and mtime.
  - Echo rule (K D125). A config error names the key, the index and the expected form, never the value. Runtime lines print only these non-secret values: project display, file, identity root and origin, switch names, hosts. Each goes through `pin_core::term::escape`. An origin with a scheme, `@`, `?`, `#` or `%` is invalid, and so is a root or origin holding an `is_unsafe` character (D251). Key names come from `pin_core::keys::name::*`.
  - Layering. pin-core never prints, never reads the env or files, never reads stdin (`policy::remote_gate` is pure). The toolkit owns I/O. `terminal.rs` is the only reader of stdin. The prompt and the hint never reach `Output.stdout`, never reach `Output.stderr`, and never pass through `Diagnostics`.
  - No new crate dependency (CARGO0). No `unsafe`. Mode bits are `#[cfg(unix)]`. Non-unix builds compile without them.
  - Tests write only under `$CARGO_MANIFEST_DIR/.tmp/` (`support::repo`, `support::group`, `support::write`, never /tmp). Every gate test's env map sets `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` to scratch dirs. Tests use no sleeps and no network (wiremock fakes). `support::process()` sets `terminal: Some(NoTerminal)` (D246), so no test ever reaches the real terminal. New pin-toolkit integration test files start with `#![cfg(feature = "gitlab-ci")]`.
  - README. Key tasks update only the generated blocks (`<!-- keys:begin -->`, `<!-- defaults:begin -->`, `<!-- security:begin -->`). Prose changes only in T35. The main spec changes only in T37. `bash scripts/check-readme-anchors.sh` passes in T35 and T37.
  - Size: each task gives an estimate of its production lines; no task exceeds 50.

## M-R: remote-read gate for repository-chosen remote reads (P §9.10; V §15.1 row 5a) (≈ 1100 production lines, ≈ 2300 test lines; 37 tasks). (branch: mr; depends: M-O, M-C)
Acceptance: every row of §D runs under the check §E names, and every §E planted violation was seen red. The registry rows, env, flag, schema, README blocks and typed HM options exist for `repo-remote-reads.mode`, `.allow`, `.deny` and `state.remote-reads-file`, with their drift tests green. One pure, parameterised fold over `REMOTE_READ_SWITCHES` gates `own-path-api`. The decision order is P §9.10 rev 8.1. The prompt, the hint and the state file behave as PT-C27/PT-C28 require. `state export` and `state prune` behave as PT-C29/PT-C30. The `config show` notice and annotations behave as PT-C31 and D256. PT-C32 (M-R part) and PT-C33 pass in NIX. I-PROMPT, I-CI and I-NOCONFIGWRITE hold under their tests. The security checkpoint (T28) and the final review (T36) have no open finding. README "Remote reads" carries the §12.3 text. The main spec records D243–D266, and V §15.1 row 5a and P §17 M-R are marked built.

### Lane 0 — pin-core pure core (serial, first)

- [ ] M-R.T1: `is_ci` (PD67, P8.3-6; §F.1; D243): new `crates/pin-core/src/ci.rs` with `pub fn is_ci(vars: &BTreeMap<String, String>) -> bool`. It is true iff `CI` is set and its value, trimmed and ASCII-lowercased, is not one of `""`, `0`, `false`, `no`, `off`. The doc comment says it is the one CI predicate: M-R uses it for the prompt and the state file, M-G for PD44, and `CI_SERVER_HOST` (D109) is not a CI signal. Add `pub mod ci;` to lib.rs. RED (unit, ci.rs): `is_ci_table` covers unset, `""`, `" "`, `0`, `false`, `FALSE`, ` no `, `off` (false) and `true`, `1`, `yes`, `TRUE`, `anything` (true), plus `CI_SERVER_HOST` set with `CI` unset (false). Stub: `false`. Planted: count `CI_SERVER_HOST` as CI → red (last row). Size ≈ 12.
  files: crates/pin-core/src/{ci.rs (new), lib.rs} · forbidden: reading `std::env` · verify: V_CORE && CARGO0 · check: `grep -q 'pub fn is_ci' crates/pin-core/src/ci.rs && grep -q 'fn is_ci_table' crates/pin-core/src/ci.rs && grep -q 'pub mod ci;' crates/pin-core/src/lib.rs` · depends: —
- [ ] M-R.T2: the switch table and the widening fold (P §9.10 "What is gated", P8.1-5; §F.2; D244): new `crates/pin-core/src/policy/remote_gate.rs` (pure), re-exported from `policy/mod.rs`. Types: `RemoteRead { name, prompt }`, `REMOTE_READ_SWITCHES: &[RemoteRead]` with the one row `own-path-api` and text "ask the GitLab projects API for this project's registry path", `GateMode { Allow, Ask, AskOnce, Deny }` (`NAMES`, `parse`, `as_str`), `ModeSource`, `Identity`, `Entry`, `Answer`, `Remembered`, `Request` (§F.2). Function `widened<'a>(switches: &'a [RemoteRead], v: impl Fn(&str) -> bool, v_minus: impl Fn(&str) -> bool) -> Vec<&'a RemoteRead>` keeps K iff v(K) ∧ ¬v₋(K), in table order. RED (unit): `repo_gate_widening` runs the fold over `[REMOTE_READ_SWITCHES…, TEST_SWITCH]` with each of the four (v, v₋) pairs per switch; only (true, false) widens; the test-only switch is gated like the others; the order follows the table. `gate_mode_names` checks parse ∘ as_str = id over `NAMES` and that `"maybe"` → None. Stubs: `widened` → `vec![]`, `parse` → None. Planted: (a) fold over a literal `["own-path-api"]` instead of the parameter → `repo_gate_widening` red (TEST_SWITCH not gated); (b) gate on v(K) alone → red (the (true, true) row). Size ≈ 45.
  files: crates/pin-core/src/policy/{remote_gate.rs (new), mod.rs} · forbidden: I/O; a second switch list · verify: V_CORE · check: `grep -q 'pub const REMOTE_READ_SWITCHES' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn repo_gate_widening' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T1
- [ ] M-R.T3: cover rules (P §9.10 Entries, PD57; §F.3): `allow_covers(e: &Entry, id: &Identity, r: &Request) -> bool` is `e.id == *id ∧ W ⊆ reads ∧ H ⊆ hosts`, where an omitted list means every. `deny_covers` is `e.id == *id ∧ (reads None ∨ reads ∩ W ≠ ∅) ∧ (hosts None ∨ hosts ∩ H ≠ ∅)`. `always_covers(m: &Remembered, …)` uses the allow rule on its lists. `never_covers(m, id)` is `m.answer == Never ∧ m.id == *id`. RED (unit, exhaustive over 3 switch names × 3 hosts, every subset pair): `entry_covers` asserts the ⇔ of §13.3 for allow/always and for deny. `grown_request_not_covered` asserts ∀ covered r, ∀ x ∉ e: r + x is not covered. `identity_both_parts` asserts that the same root with another origin, or the same origin with another root, is not covered. Stubs: `false`. Planted: (a) `always_covers` on identity alone → `grown_request_not_covered` red; (b) `deny_covers` with W ⊆ reads (allow's rule) → `entry_covers` red. Size ≈ 30.
  files: crates/pin-core/src/policy/remote_gate.rs · forbidden: I/O · verify: V_CORE · check: `grep -q 'fn entry_covers' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn grown_request_not_covered' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T2
- [ ] M-R.T4: the decision (P §9.10 Decision rev 8.1, P8.1-1, P8.1-3; §F.4; D249, D250): `decide(id, req, g: &GateInputs, state: impl FnOnce() -> Vec<Remembered>) -> Step` applies the first matching step: (1) a `deny` entry covers → `Denied(Why::Global)`; (2) `g.mode == Deny` with source Env or Cli → `DenyRun(source)`; (3) an `allow` entry covers → `Allowed(Why::Global)`; (4) `!g.ci` and a remembered `never` covers → `Denied(Why::State)`, in every mode; (5) the mode: `Allow` → `Allowed(Why::Mode)`, global or default `Deny` → `DenyMode`, `Ask` → `Ask { once: false }`, `AskOnce` → a covering `always` (outside CI) gives `Allowed(Why::State)`, else `Ask { once: true }`. `state` is called at most once and only when step 4 is reached outside CI. RED (unit): `decide_order` is a table with one row per step plus the rows of PT-C26/PT-C28: deny+allow entries → Denied; env deny + allow entry → DenyRun; global deny + allow entry → Allowed; never under each of the four modes, and under env allow; always under ask → Ask; always under global deny → DenyMode; never + allow entry → Allowed. `decide_ci_never_reads_state` runs ci = true with a `state` closure that panics, in all modes. `decide_state_lazy` gives a counter closure; it stays 0 when steps 1–3 decide. Stubs: `Step::Allowed(Why::Mode)`. Planted: (a) let the mode win over an entry → red; (b) let an `allow` entry win over env deny → red; (c) read the state only under AskOnce (rev 8's rule) → red (never under env allow); (d) let `always` decide under Ask → red; (e) call `state` in CI → `decide_ci_never_reads_state` red. Size ≈ 50.
  files: crates/pin-core/src/policy/remote_gate.rs · forbidden: I/O · verify: V_CORE · check: `grep -q 'pub fn decide' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn decide_order' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn decide_ci_never_reads_state' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T3
- [ ] M-R.T5: reply parsing (P §9.10 Prompt; §F.5; D261): `Reply { Yes, Always, No, Never }`. `parse_reply(line: &str, once: bool) -> Option<Reply>` trims and ignores ASCII case. `y`/`yes` → Yes and `n`/`no` → No in both modes. `a`/`always` → Always and `v`/`never` → Never only when `once`. `""` → No. Anything else → None (the caller repeats the line). RED (unit): `reply_table` covers both modes × {y, YES, " a ", always, v, NEVER, n, "", x, "yes please"}. Stub: `None`. Planted: accept `a` under `ask` → red. Size ≈ 15.
  files: crates/pin-core/src/policy/remote_gate.rs · verify: V_CORE · check: `grep -q 'pub fn parse_reply' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn reply_table' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T4
- [ ] M-R.T6: "in the configuration" (P §9.10 state export, PD60; §F.6): `in_config(m: &Remembered, allow: &[Entry], deny: &[Entry]) -> bool`. An `always` with (R, H) is in the configuration ⇐ an `allow` entry with the same identity, R ⊆ reads and H ⊆ hosts (omitted means every). A `never` is in it ⇐ a `deny` entry with the same identity and neither `reads` nor `hosts`. An entry contradicted by the other answer is not in the configuration. RED (unit): `in_config_same_answer` covers PT-C30's rows: C covered by allow; B and a deny with `reads = ["…"]` → false (a narrower deny does not cover never); A covered by an allow with a superset; an `always` next to a `deny` entry of the same identity → false. Stub: `false`. Planted: match on identity alone → red (B removed). Size ≈ 15.
  files: crates/pin-core/src/policy/remote_gate.rs · verify: V_CORE · check: `grep -q 'pub fn in_config' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn in_config_same_answer' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T5
- [ ] M-R.T7: the state entry `date` (P §9.10 Format; §F.7; D262): add `pub fn iso_date(unix: i64) -> String` (`YYYY-MM-DD`, UTC) to `crates/pin-core/src/ver/age.rs`. It uses Hinnant's `civil_from_days`, the inverse of the existing `civil_to_days`. RED (unit, age.rs): `iso_date_inverts_civil_to_days` holds ∀ d ∈ [-1000, 30000] step 7 ∪ {leap days}: `civil_to_days(parse(iso_date(d·86400))) == d`. `iso_date_known` checks 0 → `1970-01-01`, 951782400 → `2000-02-29`, 1794614400 → `2026-11-14`. Stub: `String::new()`. Planted: an off-by-one month base (`mp + 4`) → red. Size ≈ 15.
  files: crates/pin-core/src/ver/age.rs · verify: V_CORE · check: `grep -q 'pub fn iso_date' crates/pin-core/src/ver/age.rs && grep -q 'fn iso_date_inverts_civil_to_days' crates/pin-core/src/ver/age.rs` · depends: —
- [ ] M-R.T8: identity and entry validation (P §9.10 Entries, PD60, PD61; §F.8; D251, D259): in remote_gate.rs, `valid_origin(s: &str) -> bool` accepts `""` or `host[:port]/path`. The host is a valid GitLab host already in lowercase (`registry_host` rules); the path has ≥ 1 segments, each non-empty and free of `@ ? # % \` and whitespace; there is no `://`. `valid_root(p: &Path) -> bool` requires an absolute path, lexically normalised (no `.`, `..` or empty component, no trailing `/` except `/` itself). `printable(s) = !s.chars().any(term::is_unsafe)`, required of root and origin. `identity_origin(r: &git::Remote) -> String` gives `host[:port]/path` (the host as `Remote` holds it, already lowercased by `HostName`). `Identity::new(root, origin) -> Option<Identity>` returns None when either part is invalid or not printable. RED (unit): `origin_shape` covers `gitlab.example.com/g/a` ✓, `gitlab.example.com:8443/g/a` ✓, `""` ✓, `https://gitlab.example.com/g/a` ✗, `u:tok@gitlab.example.com/g/a` ✗, `gitlab.example.com/g/a?x` ✗, `gitlab.example.com/g/%2e` ✗, `GitLab.example.com/g/a` ✗ (not lowercased), `gitlab.example.com` ✗ (no path), `gitlab.example.com/g/a\u{1b}` ✗. `root_lexical` covers `/home/u/a` ✓, `a/b` ✗, `/home/u/../a` ✗, `/home/u/a/` ✗, `/home/u/a\nb` ✗ (not printable). `identity_of_remote` checks a `Remote` with a port. Stubs: `false`, `None`. Planted: accept `@` in the origin → red (`state export` would print a token, PT-C29). Size ≈ 40. GATE at the end of Lane 0.
  files: crates/pin-core/src/policy/remote_gate.rs · forbidden: file-system access (lexical only, PD61) · verify: V_CORE && GATE && CARGO0 · check: `grep -q 'pub fn valid_origin' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn origin_shape' crates/pin-core/src/policy/remote_gate.rs && grep -q 'fn root_lexical' crates/pin-core/src/policy/remote_gate.rs` · depends: M-R.T6, M-R.T7

### Lane A — config surface (∥ Lane B; worktree `.worktrees/mr-a`)

- [ ] M-R.T9: key `repo-remote-reads.mode` end to end (P §9.10 table, §12.1, P §17 exception rows; §F.9; D250, D260): adds
  - keys.rs: `name::REPO_REMOTE_READS_MODE = "repo-remote-reads.mode"`. The row is `Kind::Enum(GateMode::NAMES)`, `Dflt::Str("allow")`, layers GEC, `Class::Trust`, env `PIN_TOOLKIT_REPO_REMOTE_READS` (an `ENV_EXCEPTIONS` row), flags `["--repo-remote-reads"]` (a `FLAG_EXCEPTIONS` row). Its doc lists the four modes, says a repository's config may turn remote reads on and that `allow` is the default, and names README "Remote reads" (§12.1).
  - defaults.rs: `REPO_REMOTE_READS: GateMode = GateMode::Allow` and the `Dflt` row.
  - config/mod.rs: `Layer.repo_remote_reads: Option<GateMode>`, `Effective.repo_remote_reads: GateMode`, fold with `over`.
  - global.rs: `GlobalFile.repo_remote_reads: Option<RepoRemoteReadsTable>` (`#[serde(rename = "repo-remote-reads", deny_unknown_fields)]`, this task: `mode` only).
  - env.rs: `choice(vars, REPO_REMOTE_READS, GATE_VALUES)`. The error text is ``PIN_TOOLKIT_REPO_REMOTE_READS: expected allow, ask, ask-once or deny``, exit 2, with no value echoed.
  - cli.rs: `--repo-remote-reads MODE` (global, clap `value_parser` over `GateMode::NAMES`) → `Layer.repo_remote_reads`.
  - show.rs: `repo-remote-reads.mode = "allow"  # default` after `own-path-api`.
  - The committed `schemas/global.schema.json` is regenerated; the README keys/defaults/security blocks are regenerated.
  - hm-module.nix: `settings."repo-remote-reads".mode = nullOpt (enum [ "allow" "ask" "ask-once" "deny" ])`.

  RED: config_layers.rs `repo_remote_reads_mode_layers` checks CLI > env > global > default (`config show --origin` lines) and env `maybe` → exit 2 with stderr naming the variable and not `maybe`. config_layers.rs `repo_file_refuses_repo_remote_reads` checks that `[repo-remote-reads] mode = "allow"` in the repository file is a project config error naming `repo-remote-reads` and the repository layer (`global_only()` derives it), and that the same in `--config F` is fatal. This second test is a guard: green once the row exists; planted: give the row layer R → red. Stubs: the row present, fold ignoring the field. Planted: fold env below global → red. Existing tests: the lists named in the Invariants. Size ≈ 45.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{defaults.rs, config/{mod.rs, global.rs, env.rs}, cli.rs, show.rs}, crates/pin-toolkit/schemas/global.schema.json, nix/hm-module.nix, README.md (generated blocks), crates/pin-toolkit/tests/config_layers.rs · forbidden: the decision logic; any `state` file code · verify: LEGS && NIX && SNAP0 && CARGO0 · check: `grep -q 'REPO_REMOTE_READS_MODE' crates/pin-core/src/keys.rs && grep -q 'PIN_TOOLKIT_REPO_REMOTE_READS' crates/pin-core/src/keys.rs && grep -q 'fn repo_remote_reads_mode_layers' crates/pin-toolkit/tests/config_layers.rs && grep -q 'repo-remote-reads' nix/hm-module.nix` · depends: M-R.T8
- [ ] M-R.T10: keys `repo-remote-reads.allow` and `.deny`, typed (P §9.10, §17 M-R, PD61, P8.3-8; §F.10; D260, D266): adds
  - keys.rs: two rows, new `Kind::Entries`, `Dflt::Empty`, layer G, `Class::Trust`, `Merge::Never`, docs "declarative per-repository decisions…".
  - schema.rs: a `Kind::Entries` arm (array of objects `{root, origin?, reads?, hosts?}`, `reads` items enum = `REMOTE_READ_SWITCHES` names), and the `schema_carries_registry_metadata` arm.
  - global.rs: `RepoRemoteReadsTable.allow/deny: Option<Vec<EntryTable>>` (`EntryTable { root: String, origin: Option<String>, reads: Option<Vec<String>>, hosts: Option<Vec<String>> }`, deny_unknown_fields; inline form and blocks are the same TOML).
  - config/mod.rs: `Effective.remote_allow, remote_deny: Vec<Entry>`, built from the global layer only, with `origin` omitted ≡ `""` (D251).
  - hm-module.nix: `remoteReadSwitches = [ "own-path-api" ]`; `remoteReadEntry = submodule { root :: str; origin :: nullOr str; reads :: nullOr (listOf (enum remoteReadSwitches)); hosts :: nullOr (listOf gitlabHost); }`; `allow`/`deny` = `nullOpt (listOf remoteReadEntry)`. **`prune` recurses into lists** (`lib.isList v → map (x: if isAttrs x then prune x else x) v`) so a null `origin`, `reads` or `hosts` inside an entry is dropped before `toml.generate`. The `settings` description names `"repo-remote-reads"`.
  - checks.nix: `hmMismatches` gains an assertion that the schema's `reads` enum equals `remoteReadSwitches` (D266).
  - The schema JSON and the README blocks are regenerated.

  RED: config_layers.rs `global_entries_parse` checks that a global file with two `[[repo-remote-reads.allow]]` blocks and one inline `deny = [ { … } ]` gives `Effective` entries in file order, with omitted `reads`/`hosts` = None and omitted `origin` = `""`. Stubs: entries empty. Planted: drop `deny_unknown_fields` on `EntryTable` → `global_entries_parse` red (a `rot = …` typo row asserts exit 2). Existing tests: the lists named in the Invariants. Size ≈ 50.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/config/{mod.rs, global.rs, schema.rs}, crates/pin-toolkit/schemas/global.schema.json, nix/{hm-module.nix, checks.nix}, README.md (generated blocks), crates/pin-toolkit/tests/config_layers.rs · forbidden: entry validation beyond types (T11); show lines (T12) · verify: LEGS && NIX && SNAP0 && CARGO0 · check: `grep -q 'Entries' crates/pin-core/src/keys.rs && grep -q 'REPO_REMOTE_READS_ALLOW' crates/pin-core/src/keys.rs && grep -q 'remoteReadEntry' nix/hm-module.nix && grep -q 'fn global_entries_parse' crates/pin-toolkit/tests/config_layers.rs` · depends: M-R.T9
- [ ] M-R.T11: entry validation in the global file (P §9.10 Entries "Invalid entries", PD60, PD61; §F.11; D251): in global.rs, after serde, each entry is checked with T8's predicates. `root` must be `valid_root` and printable, `origin` `valid_origin` and printable, `reads` names in `REMOTE_READ_SWITCHES` (no duplicates), `hosts` valid `host[:port]` and stored in `host_key` form. Errors are global config errors (fatal, exit 2): `{path}: repo-remote-reads.allow[{i}].root: expected an absolute, normalised path`, `….origin: expected host[:port]/path without scheme, user or query`, `….reads[{j}]: unknown remote read (expected one of own-path-api)`, `….hosts[{j}]: invalid GitLab host (expected name[:port])`. No message holds the value. RED: config_layers.rs `global_entries_invalid` is a table: relative root, `..` root, origin `https://…`, origin `u:tok@h/g/a`, origin with `?`, `reads = ["own-path-ap"]`, host `"a b"`, root with ESC. Each gives exit 2, stdout empty, stderr naming the key and index and **not containing** the value (`tok`, `own-path-ap`, `\u{1b}`). `root_absent_dir_ok` checks that `root = "/home/u/no-such-dir"` loads (lexical, PD61; `config check --global` exit 0). Stub: accept everything. Planted: (a) echo the origin in the message → red (`tok` found); (b) canonicalise `root` at load → `root_absent_dir_ok` red. Size ≈ 40.
  files: crates/pin-toolkit/src/config/global.rs, crates/pin-toolkit/tests/config_layers.rs · forbidden: file-system access in validation · verify: V_TK && SNAP0 · check: `grep -q 'fn global_entries_invalid' crates/pin-toolkit/tests/config_layers.rs && grep -q 'fn root_absent_dir_ok' crates/pin-toolkit/tests/config_layers.rs` · depends: M-R.T10
- [ ] M-R.T12: `config show` lines for entries and the state path (P §6.6, §9.10 table; §F.12; D256, D260): show.rs prints `repo-remote-reads.allow = [{ root = "…", origin = "…", reads = […], hosts = […] }]  # global` (via `one_line`, `[]  # default` when empty) and the same for `deny`. keys.rs adds `name::STATE_REMOTE_READS_FILE = "state.remote-reads-file"` (`Kind::Path`, `Dflt::Doc("$XDG_STATE_HOME/pin-toolkit/remote-reads.toml")`, `Layers::NONE`, `Class::Trust`, `Merge::Never`, `Show::Comment`). config/mod.rs adds `pub fn state_path(env) -> Option<(PathBuf, Origin)>`: `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` when absolute (`Origin::Env`), else `$HOME/.local/state/pin-toolkit/remote-reads.toml` when `HOME` is absolute (`Origin::Default`), else None. show.rs prints the meta line `# state.remote-reads-file = "{path}"  # default|env` right after `# config.global-file`. In CI (`is_ci`) it prints `# state.remote-reads-file = "none"  # not read in CI`; without a path, `"none"  # default`. README blocks regenerated. RED (unit, show.rs): `renders_state_path` covers XDG absolute (env), XDG relative ignored (default, HOME based), CI (`none`), no HOME (`none`). config_layers.rs `show_lists_entries` checks that two allow entries round-trip: the `config show` output parses as TOML and the `allow` array equals the file's entries. Stubs: `state_path` → None. Planted: accept a relative `XDG_STATE_HOME` → `renders_state_path` red. Existing tests: the default-show lists (Invariants). Size ≈ 40. GATE at the end of Lane A.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{config/mod.rs, show.rs}, README.md (generated blocks), crates/pin-toolkit/tests/config_layers.rs · forbidden: reading the state file (T30) · verify: LEGS && SNAP0 && GATE · check: `grep -q 'STATE_REMOTE_READS_FILE' crates/pin-core/src/keys.rs && grep -q 'pub fn state_path' crates/pin-toolkit/src/config/mod.rs && grep -q 'fn renders_state_path' crates/pin-toolkit/src/show.rs` · depends: M-R.T11

### Lane B — renderers, state file, terminal (∥ Lane A; worktree `.worktrees/mr-b`; new files plus `lib.rs` `mod` lines only)

- [ ] M-R.T13: string escapes (P §9.10 "Deterministic and safe output"; §F.13; D254): new `crates/pin-toolkit/src/export.rs` with `toml_str(s) -> String` (TOML basic string: `\\ \" \b \t \n \f \r`, `\uXXXX` for other controls) and `nix_str(s) -> String` (`\\ \" \${ \n \r \t`). Add `mod export;` to lib.rs. RED (unit): `toml_str_round_trips` holds ∀ s ∈ TRICKY (`"`, `\`, `${x}`, `a\nb`, `ü/ä`, `'`, `$`, `}`): `toml::from_str::<Table>(&format!("k = {}", toml_str(s)))["k"] == s`. `nix_str_escapes` checks that a test-only `nix_unescape` (Nix rules: `\x` → `x` except n, r, t) of `nix_str(s)` == s, and that the body has no unescaped `${`. Stubs: `format!("\"{s}\"")`. Planted: skip the `${` escape → `nix_str_escapes` red. Size ≈ 25.
  files: crates/pin-toolkit/src/{export.rs (new), lib.rs (mod line)} · verify: V_TK · check: `grep -q 'fn nix_str' crates/pin-toolkit/src/export.rs && grep -q 'fn nix_str_escapes' crates/pin-toolkit/src/export.rs` · depends: M-R.T8
- [ ] M-R.T14: the TOML renderer (P §9.10 TOML golden; §F.14; D254): `ExportEntry { answer, id, reads, hosts, stale }`, `toml_blocks(entries: &[ExportEntry]) -> String` (sorted by (root, origin), allow before deny, `reads` in table order, `hosts` sorted, empty lists omitted, `deny` with root and origin only, `# root no longer exists` before a stale entry, blank line between blocks, one trailing LF), and `export_text(entries, Format::Toml, header)` with the two header lines (`Header::NotInConfig { n, global }` / `Header::All { n, state }`). New fixture `crates/pin-toolkit/tests/data/state-export.toml` holds P §9.10's TOML golden with `reads = ["own-path-api"]` (§G.3). RED (unit): `toml_golden` checks the fixture byte for byte. `toml_order_invariant` checks every permutation of 3 entries → the same bytes. `toml_round_trip` parses the output, and its allow/deny arrays equal the input entries (TRICKY roots). Stubs: `String::new()`. Planted: keep the input order → `toml_order_invariant` red. Size ≈ 45.
  files: crates/pin-toolkit/src/export.rs, crates/pin-toolkit/tests/data/state-export.toml (new) · verify: V_TK · check: `grep -q 'fn toml_blocks' crates/pin-toolkit/src/export.rs && grep -q 'fn toml_golden' crates/pin-toolkit/src/export.rs && grep -q 'repo-remote-reads.allow' crates/pin-toolkit/tests/data/state-export.toml` · depends: M-R.T13
- [ ] M-R.T15: the Nix renderer (P §9.10 Nix golden, P8.1-8; §F.15; D254): `nix_module(entries) -> String` builds the `{ … }` module with `programs.pin-toolkit.settings."repo-remote-reads".allow = [ … ];` and `.deny`. There is one entry per line, `reads = [ "a" "b" ]`, and the stale comment line inside the list. `export_text(…, Format::Nix, header)` gives the two header comment lines (`# A Home Manager module: save it as a file and add it to \`imports\`.`). New fixture `crates/pin-toolkit/tests/data/state-export.nix` holds P §9.10's Nix golden with `own-path-api`. RED (unit): `nix_golden` checks byte equality. `nix_order_invariant`. `nix_round_trip` is a test-only parser for exactly the emitted grammar (`{ root = "…"; origin = "…"; reads = [ … ]; hosts = [ … ]; }` per line, `nix_unescape`) and gives back the entries for TRICKY roots. Stubs: `String::new()`. Planted: print a one-line fragment instead of a module (rev 8's form) → `nix_golden` red. Size ≈ 40.
  files: crates/pin-toolkit/src/export.rs, crates/pin-toolkit/tests/data/state-export.nix (new) · verify: V_TK · check: `grep -q 'fn nix_module' crates/pin-toolkit/src/export.rs && grep -q 'fn nix_golden' crates/pin-toolkit/src/export.rs && grep -q 'programs.pin-toolkit.settings' crates/pin-toolkit/tests/data/state-export.nix` · depends: M-R.T14
- [ ] M-R.T16: state file format (P §9.10 State file Format; §F.16; D252): new `crates/pin-toolkit/src/state.rs` (`mod state;` in lib.rs) with `StateFile { entries: Vec<Remembered> }`. `parse(text) -> Result<StateFile, String>` requires `version = 1` and `[[repository]]` tables with `root, origin, answer ∈ {always, never}, reads, hosts, date`, deny_unknown_fields. An `always` needs `reads` and `hosts`; a `never` has neither. Entries are validated with T8 (invalid → `Err("invalid entry {i}")`; the reason names no value). Duplicate identities → Err. `render(&StateFile) -> String` writes the two header comments, `version = 1` and the entries sorted by (root, origin) with `toml_str`. `upsert(&mut self, Remembered)` replaces the entry of the same identity. RED (unit): `state_round_trip` holds ∀ files of TRICKY entries: `parse(render(f)) == f`. `state_rejects` is a table: version 2, `answer = "maybe"`, an unknown key, an origin with `@`, a relative root, a duplicate identity, `never` with `reads`. `upsert_replaces`. Stubs: `Err(String::new())`. Planted: render in insertion order → `state_round_trip` red (the sorted comparison). Size ≈ 45.
  files: crates/pin-toolkit/src/{state.rs (new), lib.rs (mod line)} · verify: V_TK · check: `grep -q 'pub fn parse' crates/pin-toolkit/src/state.rs && grep -q 'fn state_round_trip' crates/pin-toolkit/src/state.rs && grep -q 'fn state_rejects' crates/pin-toolkit/src/state.rs` · depends: M-R.T13
- [ ] M-R.T17: state file read rules (P §9.10 State file "Read"; §F.17; D252): `StateLoad { Missing, Read(StateFile), Ignored(String) }`. Pure `acceptable(f: FileFacts) -> Result<(), &'static str>` returns "a symbolic link", "not a regular file", "owned by another user" (`!Owner::trusted()`) or "larger than 1 MiB" (`MAX_STATE_BYTES = 1 << 20`). `read(path) -> StateLoad`: `symlink_metadata` (NotFound → Missing), then `acceptable`, open, `fstat` with dev/ino equal to the lstat's (else "replaced while reading"), `config::owner_of(&file)`, read through `take(MAX + 1)`, parse. Every failure → `Ignored(reason)`. RED (unit): `acceptable_table` is pure over FileFacts, including foreign owner and size MAX + 1. `read_rules` (scratch dir) covers missing, regular, symlink to a valid file, directory, unparsable, 1 MiB + 1 bytes. Stubs: `StateLoad::Missing`. Planted: follow a symlink (use `metadata`) → `read_rules` red. Size ≈ 45.
  files: crates/pin-toolkit/src/state.rs · forbidden: writing · verify: V_TK · check: `grep -q 'pub fn acceptable' crates/pin-toolkit/src/state.rs && grep -q 'fn read_rules' crates/pin-toolkit/src/state.rs` · depends: M-R.T16
- [ ] M-R.T18: atomic write (P §9.10 State file "Write"; §F.18; D253): `write(path, &StateFile) -> io::Result<()>` = `write_staged(path, text, |_| Ok(()))`. `write_staged` creates the parent with `DirBuilder::recursive(true)` and mode 0o700 (unix), opens `{file}.tmp-{pid}` with `create_new` and mode 0o600, writes, calls `sync_all`, calls `hook(Stage::BeforeRename)?` and renames. On any error the temp file is removed and the original is untouched. `remove_file(path)` serves prune. RED (unit, scratch): `write_atomic` checks the new file's content, mode 0600, the new directory's mode 0700, and that no `*.tmp-*` is left. `write_fault_keeps_old`: a hook returning Err at BeforeRename → the old bytes are unchanged and no temp file is left. `write_readonly_dir_errs` checks a 0o500 directory → Err (via `support`-style `Locked` guard restored on drop; skipped when running as root). Stubs: `Ok(())`. Planted: `fs::write(path)` in place → `write_fault_keeps_old` red. Size ≈ 35.
  files: crates/pin-toolkit/src/state.rs · verify: V_TK · check: `grep -q 'fn write_staged' crates/pin-toolkit/src/state.rs && grep -q 'fn write_fault_keeps_old' crates/pin-toolkit/src/state.rs` · depends: M-R.T17
- [ ] M-R.T19: the Terminal seam, the prompt and the reply loop (P §9.10 Interactive, Prompt; §F.19; D246, D261, D264): new `crates/pin-toolkit/src/terminal.rs` (`pub mod terminal;`). It has `pub trait Terminal: Debug + Send + Sync { fn stdin_is_terminal(&self) -> bool; fn stderr_is_terminal(&self) -> bool; fn read_line(&self) -> Option<String>; fn write(&self, text: &str); }`, `StdTerminal` (`std::io::IsTerminal`, `stdin().lock().read_line`, `stderr().write_all` + flush; a read error counts as EOF) and `pub struct NoTerminal` (both false; `read_line` → None; `write` → no-op). Also `prompt_text(p: &PromptView) -> (String, String)` (the body lines and the last line) and `ask(t: &dyn Terminal, p: &PromptView, once) -> Reply`, which writes the body, writes the last line, reads, repeats the last line at most 3 times, then gives No (EOF → No, followed by `\n`). RED (unit, terminal.rs, in-module `Scripted` terminal): `prompt_text_golden` checks P §9.10's text for `own-path-api` with one host with a token and one anonymous, and the `({root}, no origin)` form. `ask_repeats_three_times` checks `x x x x` → No and that the last line is written 4 times. `eof_is_no`. `prompt_escapes` checks a display with ESC → `\u{1b}`. Stubs: `Reply::No`, empty text. Planted: (a) no escape → `prompt_escapes` red; (b) a 4th repeat → red. Size ≈ 50.
  files: crates/pin-toolkit/src/{terminal.rs (new), lib.rs (mod line)} · forbidden: `Process` changes (T22) · verify: V_TK · check: `grep -q 'pub trait Terminal' crates/pin-toolkit/src/terminal.rs && grep -q 'fn ask_repeats_three_times' crates/pin-toolkit/src/terminal.rs && grep -q 'pub struct NoTerminal' crates/pin-toolkit/src/terminal.rs` · depends: M-R.T5
- [ ] M-R.T20: the hint (P §9.10 Hint, P8-9, P8.1-8; §F.20; D254, D255): `hint_lines(e: &ExportEntry, managed: bool, global: &str) -> String`. When not managed: `hint: to keep this answer in your configuration, append to {global}:`, the T14 block lines each prefixed `pin-toolkit: hint:   `, and the `state export` line. When managed: the Nix module lines of `export_text(&[e], Nix, _)` minus the two header comment lines, and the `--format nix` line. Pure `config_is_managed(meta: GlobalFacts) -> bool` (symlink ∧ canonical path under the store dir, or not writable, D255; a missing file counts as writable). RED (unit): `hint_is_export_text` checks that the hint body (prefix stripped) == `toml_blocks(&[e])` and, in the managed case, == the Nix export of `[e]` minus its header lines, for an allow and a deny entry. `managed_table`. Stubs: `String::new()`, false. Planted: a separate inline formatter for the hint (rev 8's `allow = [ { … } ]`) → red. Size ≈ 30. GATE at the end of Lane B.
  files: crates/pin-toolkit/src/export.rs · verify: V_TK && GATE && CARGO0 · check: `grep -q 'pub fn hint_lines' crates/pin-toolkit/src/export.rs && grep -q 'fn hint_is_export_text' crates/pin-toolkit/src/export.rs` · depends: M-R.T15, M-R.T19

### Join — the gate in the run (after merging mr-a, mr-b)

- [ ] M-R.T21: the request (P §9.10 What is gated, Request, P8.1-6; §F.21; D244, D247, D248, D259): `Loaded.repo_named: bool` (true when the repository layer came from `--config`/`PIN_TOOLKIT_CONFIG`; `load_project` sets it). New `crates/pin-toolkit/src/gate.rs` (`mod gate;`) with:
  - `SWITCH_FIELDS: &[SwitchField]` (`name`, `get: fn(&Effective) -> bool`, `off: fn(&mut Effective)`, `hosts: fn(&HostCtx) -> SwitchHosts`) with the one row `own-path-api`.
  - `fn v_minus(l: &Loaded) -> Effective`: fold of `l.layers` without `Origin::Repo`.
  - `fn request(project, loaded, ctx: &HostCtx) -> Option<(Vec<&'static RemoteRead>, Request)>`. It returns None when `repo_named`, when there is no `repo_file`, when W = ∅, or when H = ∅ after dropping `SwitchHosts::Unused`.
  - `own_path_hosts`: `derive_own_path` with `own_path_api = true` (`Known` → Unused, `Ask` → {origin host key}, `Unknown` → ∅).
  - `identity(project) -> Option<Identity>`: `fs::canonicalize(root)` or the normalised root; the origin from `identity_origin` or `""`.

  RED (unit, gate.rs): `switch_fields_match_table` (names == `REMOTE_READ_SWITCHES` in order), `named_file_not_gated`, `own_path_hosts_cases` (step 1 gitlab.com Known → Unused; step 2b `registry` → Unused; Ask → {gitlab.example.com}; a host not allowed → ∅), `global_true_not_gated` (v₋ true). Stubs: None. Planted: (a) keep own-path-api in W when 2b gives the path → `own_path_hosts_cases` red; (b) treat the named file as gated → red. Size ≈ 50.
  files: crates/pin-toolkit/src/{gate.rs (new), lib.rs (mod line), config/mod.rs (Loaded.repo_named)} · verify: LEGS && SNAP0 · check: `grep -q 'SWITCH_FIELDS' crates/pin-toolkit/src/gate.rs && grep -q 'fn switch_fields_match_table' crates/pin-toolkit/src/gate.rs && grep -q 'repo_named' crates/pin-toolkit/src/config/mod.rs` · depends: M-R.T12, M-R.T20 (after the orchestrator merged `mr-a` and `mr-b`)
- [ ] M-R.T22: the gate phase and its non-prompt outcomes (P §9.10 Decision steps 1–3 and 5 allow/deny, the Lines table; PT-C26; §F.22; D245, D246, D250, D258):
  - `Process.terminal: Option<Arc<dyn Terminal>>` (`from_os`: None = `StdTerminal`) and `Process.store_dir: Option<PathBuf>` (None = `/nix/store`).
  - support/mod.rs: `process()` sets `terminal: Some(Arc::new(NoTerminal))`; add `ScriptedTerminal { tty_in, tty_err, lines, transcript }` and `run_term(cwd, argv, vars, term, tune)`.
  - gate.rs: `pub fn apply(projects: &mut [Project], run: &RunGate, diag) ` runs, per project in display order with `Ok(loaded)`, `request` → `decide` → `outcome`. "Not applied" calls `off` for each K ∈ W on `loaded.eff`. Lines go to `diag` (notes; warnings class `Trust`) with P's texts (§F.22).
  - lib.rs `run_mode`: `gate::apply` after `projects::gitignore_warnings` and before `projects::prepare` (I-PROMPT).
  - This task has no state file (the closure returns `vec![]`), and Ask → the no-terminal warning (T24 refines it).

  RED (new tests/remote_gate.rs, fixtures §G): `gate_mode_allow` checks applied, one `-v` note naming `own-path-api` and `gitlab.example.com`, and that the projects-API fake receives 1 request. `gate_global_deny` checks no projects-API request, one `trust` warning naming the switch and the global path, and the JSON `warnings[]` entry with class `trust`. `gate_precedence` checks env deny over global allow → the env warning, and `--repo-remote-reads allow` over env deny → applied. `gate_not_gated` checks global `own-path-api = true` + repository true under deny → request made, no gate line; `--own-path-api` the same; `--config F` with the key → not gated; repository `false` under global `true` → off, no gate line. `gate_entries` checks an allow entry under deny → `allowed in {global}`; a deny entry under allow → `denied in {global}`; both → not applied; env deny + allow entry → env warning. `gate_step_2b` checks a `[hosts]` `registry` for the origin host → no gate line, no request. Stubs: `apply` no-op. Planted (§13.4): (a) apply the repository true under deny (skip `off`) → `gate_global_deny` red (the fake receives a request); (b) mode before entries → `gate_entries` red; (c) allow entry over env deny → red. Existing tests: the -v whole-stderr assertions named in the Invariants (list them in the commit body). Size ≈ 50.
  files: crates/pin-toolkit/src/{gate.rs, lib.rs}, crates/pin-toolkit/tests/{remote_gate.rs (new), support/mod.rs} · forbidden: prompting; the state file · verify: LEGS && SNAP0 · check: `grep -q 'pub fn apply' crates/pin-toolkit/src/gate.rs && grep -q 'gate::apply' crates/pin-toolkit/src/lib.rs && grep -q 'fn gate_global_deny' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'NoTerminal' crates/pin-toolkit/tests/support/mod.rs` · depends: M-R.T21
- [ ] M-R.T23: remembered answers in the gate (P §9.10 State file Read, step 4, ask-once's always; PT-C28 read part; §F.23; D249, D252):
  - `RunGate.state: RefCell<Lazy>` reads `state::read(state_path)` at most once per run, on the first `decide` that calls its closure, and never when `is_ci`.
  - `Ignored(reason)` → one `config` warning `{path}: remembered remote-read answers ignored ({reason})`, and the file is marked not writable for this run.
  - Notes: `allowed in {state path}` and `denied in {state path}`.

  RED (remote_gate.rs): `state_file_never_modes` checks a `never` entry under allow (default), env allow, `--repo-remote-reads allow`, ask, ask-once (with NoTerminal) and global deny: no request, the note `denied in {state}`, no `deny` warning. `state_file_always` checks that an `always` covering under ask-once → applied, note naming the file; under ask → (non-interactive) the no-terminal warning; with a declarative deny entry → denied in the global file. `state_file_other_identity` checks that an entry for another root or another origin does not decide. `state_file_unparsable` checks one `config` warning and that the bytes and mtime are unchanged. `state_file_symlink` checks a symlink → ignored with a warning. `state_file_ci` checks `CI=true` with an unparsable file → no warning, bytes and mtime unchanged. `state_file_lazy` checks that an unparsable file in a run that widens nothing gives no warning. Stubs: the closure returns `vec![]`. Planted (§13.4): (a) read only under ask-once → `state_file_never_modes` red; (b) read in CI → `state_file_ci` red. Size ≈ 40.
  files: crates/pin-toolkit/src/gate.rs, crates/pin-toolkit/tests/remote_gate.rs · forbidden: writing the state file (T26) · verify: LEGS && SNAP0 · check: `grep -q 'fn state_file_never_modes' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn state_file_ci' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn state_file_lazy' crates/pin-toolkit/tests/remote_gate.rs` · depends: M-R.T22
- [ ] M-R.T24: not interactive (P §9.10 Interactive, the no-terminal line, R19; PT-C27 non-interactive part; §F.24; D243, D246): `interactive = term.stdin_is_terminal() ∧ term.stderr_is_terminal() ∧ ¬is_ci(env)`. When Ask is decided and the run is not interactive, the project is not applied and gets one `trust` warning with P's rev 8.1 text (an allow entry for `{global path}`, `PIN_TOOLKIT_REPO_REMOTE_READS=allow`, `--repo-remote-reads allow`). RED (remote_gate.rs): `no_terminal_variants` runs ask and ask-once × {stdin not a tty, stderr not a tty, both ttys with `CI=true`, both not}, each with and without `--json` and with `-q`: no prompt in the transcript, one warning (also in JSON `warnings[]`, and also under `-q`), no request. It is a guard for the "both not" case from T22; the stdin-only case is new. Stub: interactive = stdin only. Planted: treat "stdin is a terminal" alone as interactive → red (the stderr-not-a-tty variant prompts). Size ≈ 15. GATE.
  files: crates/pin-toolkit/src/gate.rs, crates/pin-toolkit/tests/remote_gate.rs · verify: LEGS && SNAP0 && GATE · check: `grep -q 'fn no_terminal_variants' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'is_ci' crates/pin-toolkit/src/gate.rs` · depends: M-R.T23
- [ ] M-R.T25: the prompt, answers y/n (P §9.10 Prompt; PT-C27 y, n, x x x, EOF, ask; §13.3 stdout property; §F.25; D245, D258, D261): when interactive, `terminal::ask` with the `PromptView` (display, origin, root, file, W lines, H with the token marker `GitlabEnv::auth_for(h) != GitlabAuth::Anonymous`). Yes → applied (`answered yes`). No → not applied (`declined at the prompt`). Nothing is written. RED (remote_gate.rs): `prompt_answers` checks the transcript (repository, origin and root, the `own-path-api` line, `gitlab.example.com (with your token)` with `GITLAB_TOKEN` set and `(anonymous)` without, the four-answer line), and covers `y` → request made, `n` → no request with the note, `x x x` → the last line written 4 times, then no, EOF → no; under `ask`, `[y/N]` and `a` repeats. `prompt_never_on_stdout` checks that no transcript line occurs in `out.stdout` or `out.stderr`. `prompt_stdout_equals_decision` holds ∀ (answer, mode) ∈ {y, n} × {ask, ask-once} × json on/off: stdout and exit code equal the run with `--repo-remote-reads allow` (y) or `deny` (n), except the deny warning in JSON `warnings[]` (T26 adds the a/v rows). `prompt_before_any_request` (I-PROMPT) uses a wiremock responder that increments an `Arc<AtomicUsize>`; the ScriptedTerminal records the counter at each `read_line`; with two projects both prompted, every recorded value == 0 and the final count ≥ 1. Stubs: Ask → No without asking. Planted: (a) write the prompt into `out.stdout` → `prompt_never_on_stdout` red; (b) move `gate::apply` after `Ctx::for_run` into the per-project loop → `prompt_before_any_request` red. Size ≈ 30.
  files: crates/pin-toolkit/src/gate.rs, crates/pin-toolkit/tests/{remote_gate.rs, support/mod.rs} · verify: LEGS && SNAP0 · check: `grep -q 'fn prompt_before_any_request' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn prompt_stdout_equals_decision' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn prompt_never_on_stdout' crates/pin-toolkit/tests/remote_gate.rs` · depends: M-R.T24
- [ ] M-R.T26: always and never, remembered (P §9.10 Write, Hint; PT-C27 a and v, PT-C28 growth and read-only, PT-C31 hint; §F.26; D253, D254, D255): Always / Never → `upsert` a `Remembered` (W, H; `date = iso_date(now_unix())`) and `state::write`, unless the file was Ignored or `Identity::new` gave None. On Err, or Ignored, or no identity, it emits one `config` warning `could not remember the answer in {path} ({error}); it holds for this run only`. Then `hint_lines(…)` goes through `terminal.write` (managed when `config_is_managed(global, p.store_dir)`). Notes: `answered yes` / `declined at the prompt`. RED (remote_gate.rs): `prompt_always_writes` checks a state entry `always` with `reads`, `hosts` and a valid date, mode 0600, no temp file, the hint naming the global path; the next run gives no prompt and applies. `prompt_never_writes` checks the `never` entry and the deny hint; the next run, also under env allow, is not applied. `state_file_growth` checks that `always` for {own-path-api} with H = {a} and a request with H = {a, b} (a second allowed host via the origin… §G.5) → prompt; `a` replaces the entry. `state_file_readonly` checks a read-only state dir → the warning, applied this run, the next run asks again. `prompt_hint_matches_export` checks that the hint block equals `state export` for that entry (TOML), and with the global config a link into a fake store (`store_dir` seam) the Nix module. `prompt_loose_project` checks a loose folder (no `.git`, `run_group`) whose root file widens → the prompt says `(…, no origin)` and `a` writes `origin = ""` (P8.1-2, the M-R part). `prompt_stdout_equals_decision` gains the rows {a, v} × ask-once × json on/off (equal to allow / deny). Stubs: no write. Planted: (a) overwrite an unparsable file → T23 `state_file_unparsable` red (bytes changed); (b) print rev 8's one-line Nix fragment → `prompt_hint_matches_export` red; (c) match `always` on identity alone → `state_file_growth` red. Size ≈ 40.
  files: crates/pin-toolkit/src/gate.rs, crates/pin-toolkit/tests/remote_gate.rs · forbidden: writing the global config · verify: LEGS && SNAP0 · check: `grep -q 'fn prompt_always_writes' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn prompt_hint_matches_export' crates/pin-toolkit/tests/remote_gate.rs && grep -q 'fn state_file_growth' crates/pin-toolkit/tests/remote_gate.rs` · depends: M-R.T25
- [ ] M-R.T27: a planted-violation sweep of the gate core (REFACTOR-free guard task, §E.P): re-plant every §13.4 PT-C26–PT-C28 violation one by one on a scratch branch and record each red. No production change. If a plant stays green, add the missing assertion to the named test (test-only change, reason in the commit). Output: the commit body lists `planted: … -> red seen: <test>` for each §E.P row P1–P15. Size 0.
  files: crates/pin-toolkit/tests/remote_gate.rs (only if an assertion is missing) · verify: LEGS · check: `grep -q 'fn gate_entries' crates/pin-toolkit/tests/remote_gate.rs` · depends: M-R.T26
- [ ] M-R.T28: SECURITY CHECKPOINT (review card `review`; no production change unless a finding): the reviewer confirms with evidence over `git diff "$BASE"..HEAD`: the switch the gate decides (only a discovered repository file; never global, env, CLI or the named file); I-PROMPT; I-CI; the state file's read rules (no symlink, dev/ino check, owner, 1 MiB cap, no overwrite of an ignored file), write rules (0700 dir, 0600 temp `create_new`, fsync, rename, cleanup), and no secret in state/export/hint (origin validation, printable rule); the K echo rule in every new error; the escaping of every runtime line and of the prompt; config errors for `[repo-remote-reads]` in repository and named files; the non-interactive rule (stdin ∧ stderr ∧ ¬CI); that the prompt cannot be answered from stdout or the repository; no new crate. Runs GATE and re-plants §E.P1–P15. Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-21-mr/security-review.md` (not committed). A finding becomes a fix task (amend_plan) before T29.
  files: none · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-21-mr/security-review.md` · depends: M-R.T27

### Join — `config show`, `state` commands, Home Manager

- [ ] M-R.T29: `config show` gate annotations (P §9.10 table "config show", §6.6; §F.29; D256, D265): `gate::preview(&Loaded, &HostCtx, &RunGate) -> Option<String>` runs the same `request` + `decide` and never prompts or writes. Outside CI it reads the state through the same lazy loader; in CI it never reads. The annotation is `repo-remote-reads: allow`, `allowed in {path}`, `not applied: denied in {path}`, `not applied: deny`, `not applied: deny from {source}`, `repo-remote-reads: ask, asked each run`, `repo-remote-reads: ask-once, no answer yet`. show.rs appends it to the widened switch line: `own-path-api = true  # repo ({annotation})` with `--origin`, `own-path-api = true  # {annotation}` without. config_mode builds the `HostCtx` from its `renv` and the cwd project's origin. RED (config_layers.rs): `show_gate_annotation` covers allow, ask-once without an entry, with an `always` state entry, global deny, env deny, a deny entry; the whole output parses as TOML; the state file bytes and mtime are unchanged. Stub: None. Planted: prompt from config show (call `ask`) → red (the ScriptedTerminal transcript is non-empty). Size ≈ 40.
  files: crates/pin-toolkit/src/{gate.rs, show.rs, lib.rs (config_mode)}, crates/pin-toolkit/tests/config_layers.rs · verify: LEGS && SNAP0 · check: `grep -q 'pub fn preview' crates/pin-toolkit/src/gate.rs && grep -q 'fn show_gate_annotation' crates/pin-toolkit/tests/config_layers.rs` · depends: M-R.T28
- [ ] M-R.T30: the `config show` notice (P §6.6, §9.10 notice, PD60; PT-C31 notice; §F.30): outside CI, when the state file reads as `Read(f)`, count n = |{m ∈ f | ¬in_config(m, allow, deny)}|. For n > 0, print right after the `# state.remote-reads-file` line `# {n} remembered answers are not in your configuration; run pin-toolkit state export` (n = 1: `# 1 remembered answer is not …`). Missing, Ignored, CI → no line (Ignored keeps the run's `config` warning). RED (new tests/state_cmd.rs): `config_show_notice` checks PT-C30's state and configuration → `2`, then one entry → `1 … is not`, then none → no line, `CI=true` → `none  # not read in CI` and no line, `HOME=/homeless-shelter` with `XDG_STATE_HOME` unset → no line, exit 0; the state file bytes and mtime are unchanged throughout. Stub: n = 0. Planted: count every entry → red (`3 remembered answers`). Size ≈ 25.
  files: crates/pin-toolkit/src/{show.rs, lib.rs (config_mode)}, crates/pin-toolkit/tests/state_cmd.rs (new) · verify: LEGS && SNAP0 · check: `grep -q 'fn config_show_notice' crates/pin-toolkit/tests/state_cmd.rs && grep -q 'remembered answer' crates/pin-toolkit/src/show.rs` · depends: M-R.T29
- [ ] M-R.T31: `state export` (P §9.10 state export, P8-9, PD60; PT-C29; §F.31; D254, D255, D257):
  - cli.rs: `Cmd::State { cmd: StateCmd }`, `StateCmd::Export { #[arg(long, value_enum)] format: Option<Format>, #[arg(long)] all: bool }` and `StateCmd::Prune` (wired in T32). Help text names README "Remote reads" (§12.1). `Mode::StateExport { format, all }`, `Mode::StatePrune`. `--only`/`--skip` → Fatal like `config`.
  - lib.rs `run_mode` handles the state modes before the run, as `config check` is handled. It loads only the global file (`config::load_run`'s global layer; `--no-config` → none).
  - CI → Fatal `error: the remote-read state is not used in CI`, without opening the file. `Ignored` → Fatal `{path}: remembered remote-read answers cannot be read ({reason})`. Missing / every entry in config → stderr line, stdout empty, exit 0.
  - The format defaults to Nix when `config_is_managed(global)`, else TOML. Stale = the root does not exist now.

  RED (state_cmd.rs): `export_default` checks the state {A always, B never, C always} with C in the global allow → stdout = A, B (TOML golden fixture text) and with `--all` A, B, C. `export_order` checks a permuted file → the same bytes. `export_format_default` checks a fake-store link → Nix, a plain file → TOML, no global file → TOML. `export_round_trip` checks that appending the TOML output to the global config → `config show` exit 0 and no notice. `export_errors` covers CI, unparsable, an origin with `u:tok@` → exit 2, stdout empty, no `tok` anywhere. `export_stale_root` checks `# root no longer exists` in both formats. `export_nothing` checks no file / all in config → the two stderr lines. `export_never_writes` checks that the state file and the global config bytes and mtimes are unchanged in every variant. `--format yaml` → clap usage exit 2. Stubs: empty stdout. Planted (§13.4): (a) print entries already in the config → `export_default` red; (b) keep file order → `export_order` red; (c) print an origin with `@` (skip validation) → `export_errors` red; (d) omit the stale comment → red. Size ≈ 50.
  files: crates/pin-toolkit/src/{cli.rs, lib.rs}, crates/pin-toolkit/tests/state_cmd.rs · verify: LEGS && SNAP0 · check: `grep -q 'StateCmd' crates/pin-toolkit/src/cli.rs && grep -q 'fn export_default' crates/pin-toolkit/tests/state_cmd.rs && grep -q 'fn export_errors' crates/pin-toolkit/tests/state_cmd.rs` · depends: M-R.T30
- [ ] M-R.T32: `state prune` (P §9.10 state prune, PD60; PT-C30; §F.32; D253, D257): remove {m | in_config(m)}. Nothing removed → the file is not rewritten. All removed → `state::remove_file`. Else `state::write`. Stdout: `removed {answer}: {origin} at {root}` (sorted), then `{n} of {m} remembered answer(s) removed; {m−n} remain in {path}`. CI → Fatal without opening. A write failure → Fatal, file unchanged. RED (state_cmd.rs): `prune_basic` checks PT-C30's state → only C removed, `1 of 3 …; 2 remain`. `prune_narrow_deny` checks that B stays. `prune_superset` checks that A and C are removed. `prune_all` checks that the file is gone. `prune_nothing` checks `0 of 3`, bytes and mtime unchanged. `prune_readonly` checks exit 2, file unchanged. `prune_ci` checks exit 2 and an unparsable fixture untouched. `prune_property` holds after appending `state export`'s TOML: prune removes exactly the exported entries, the notice count is 0 (§13.3), and the global config never changes. Stubs: no-op. Planted (§13.4): (a) match on identity alone → `prune_narrow_deny` red; (b) prune in CI → `prune_ci` red. Size ≈ 40. GATE.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/state_cmd.rs · verify: LEGS && SNAP0 && GATE · check: `grep -q 'fn prune_narrow_deny' crates/pin-toolkit/tests/state_cmd.rs && grep -q 'fn prune_property' crates/pin-toolkit/tests/state_cmd.rs` · depends: M-R.T31
- [ ] M-R.T33: Home-Manager check cases (P §17 M-R, PT-C33, PT-C32 M-R part, PD61; §F.33; D266): checks.nix gains:
  - (a) the valid `settings."repo-remote-reads" = { mode = "ask-once"; allow = [ { root = "/home/u/projects/a"; origin = null; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; } ]; }` evaluates (positive control);
  - (b) `reads = [ "own-path-ap" ]` fails evaluation (`settingsFail`);
  - (c) two modules each with one `allow` entry → the evaluated list has length 2, and `mode = "ask"` in both evaluates;
  - (d) the fixture `crates/pin-toolkit/tests/data/state-export.nix` imported as a module next to a hand-written `allow` evaluates, and its config builds (the build-time `config check --global` runs);
  - (e) `root = "/home/u/no-such-dir"` builds;
  - (f) `full` gains a `repo-remote-reads` table so `hmMatchesSchema` and the build-time check cover it.

  RED: each assertion first runs against a planted free-form type. Planted (§13.4 PT-C33): type `reads` as `listOf str` → (b) red. Size ≈ 0 Rust, ≈ 30 Nix.
  files: nix/checks.nix · verify: NIX · check: `grep -q 'own-path-ap' nix/checks.nix && grep -q 'state-export.nix' nix/checks.nix` · depends: M-R.T32

### Close-out

- [ ] M-R.T34: acceptance sweep (§E): every §E row has its check; every property of §E.Properties runs. Add only the missing assertions (test-only). It runs LEGS, GATE, NIX, SNAP0, CARGO0 and `cargo deny check` if GATE does not. The commit body lists §E row → test. Help: `pin-toolkit --help` names README "Remote reads" for `--repo-remote-reads` and `state` (cli.rs `help_names_remote_reads` guard, green at RED; planted: drop the name → red). Size 0.
  files: crates/pin-toolkit/tests/*.rs, crates/pin-toolkit/src/cli.rs (test module only) · verify: LEGS && GATE && NIX && SNAP0 && CARGO0 · check: `grep -q 'fn help_names_remote_reads' crates/pin-toolkit/src/cli.rs` · depends: M-R.T33
- [ ] M-R.T35: README (P §12.3, R18, R19, P8.1-9; PD60, PD61): in "### Remote reads", add a subsection "Remote reads a repository turns on" with:
  - P §12.3's residual-risk paragraph (adapted to the one switch built: own-path-api);
  - the three statements (loose folders, gitlab.com shared, the answer covers the checkout and not its content; worktrees and moved checkouts are asked again);
  - the four modes and their precedence, the prompt (stderr only; stdout and JSON never change), the four answers, the non-interactive rule (both scopes of the remedy);
  - the state file (where, what it holds, state not config, revoke by deleting, `never` holds in every mode);
  - the declarative `allow`/`deny` lists with a TOML and a Home-Manager example (typed options), and that they win over the global mode and the state file, while an env/CLI deny wins over `allow` entries;
  - "Keeping answers in your configuration" (`config show` notice, `state export` with `--format`/`--all`, `state prune`, both refuse in CI);
  - that in CI the default global config is still read until M-G (D263; the PD44 sentence comes with M-G).

  Settings prose names `PIN_TOOLKIT_REPO_REMOTE_READS` and `--repo-remote-reads`. RED: tests/readme_keys.rs `readme_names_gate` (guard) greps the README for `state export`, `state prune`, `ask-once`, `remote-reads.toml`, `PIN_TOOLKIT_REPO_REMOTE_READS`; planted: remove one → red. Size 0.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: `bash scripts/check-readme-anchors.sh` && `cargo test -p pin-toolkit --test readme_keys --test readme_defaults` · check: `grep -q 'state export' README.md && grep -q 'remote-reads.toml' README.md && grep -q 'fn readme_names_gate' crates/pin-toolkit/tests/readme_keys.rs` · depends: M-R.T34
- [ ] M-R.T36: FINAL REVIEW (review card, Opus: `model: "anthropic/claude-opus-5-5"`): whole-milestone review of `git diff "$BASE"..HEAD` against §A–§M and the security checkpoint's fixes. It checks: scenario coverage §E (each check exists and fails on its planted violation); the decisions table; I-PROMPT, I-CI, I-NOCONFIGWRITE; the D244 extensibility (adding a switch = one row in `REMOTE_READ_SWITCHES`, one in `SWITCH_FIELDS`, one in `remoteReadSwitches`, and drift tests that catch a missing row); README accuracy; no scope creep (the M-G items of D263 absent, no V1e switch). Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-21-mr/final-review.md` (not committed). Findings become fix tasks before T37.
  files: none · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-21-mr/final-review.md` · depends: M-R.T35
- [ ] M-R.T37: spec close-out. In the main spec:
  - header line 7: `… M-R built (branch `mr`, D243–D266; plan `docs/plans/m-r-remote-reads.md`); next: M-G.`;
  - §12 decisions table rows `| D243 |` … `| D266 |` (as built);
  - §14.1: close "M-R gate text"; carry-overs to M-G (D263 list, `# ci = true` line, PD44, the PT-C26 group variants) and to V1e-1/V1e-2/V1f (each new switch adds a row to the three tables and its `hosts` function; `api-includes` H = resolve set ∩ §9.11);
  - V §15.1 row 5a marked built;
  - P §17 M-R row and the M-R bullets marked built, with deviations (D251's printable rule, own-path-api in PT-C33, D256 annotations without `--origin`) as notes.

  Runs GATE and NIX.
  files: docs/superpowers/specs/{2026-11-09-pin-toolkit-design.md, 2026-11-12-variable-resolution-design.md, 2026-11-12-projects-policy-design.md} · verify: GATE && NIX && `bash scripts/check-readme-anchors.sh` · check: `grep -q 'M-R built' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '^| D266 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: M-R.T36

## Design notes (not router tasks; read first)

### A. Motivation

**A.1 Requirement.** After M-C a repository's `.pin-toolkit.toml` can set `own-path-api = true`. A cloned repository then makes a local run send the user's GitLab token and the project's path to the projects API of an allowed host. The owner (round 7, O-3) accepts that a repository may turn remote reads on, but a **personal** setting decides whether it applies: `[repo-remote-reads] mode = allow|ask|ask-once|deny` (default `allow`), declarative `allow`/`deny` entries in the global config, an env and a CLI override, a prompt when asked, and remembered `always`/`never` answers in a tool-written **state** file, never in `config.toml`. The owner also wants a way back into Nix: the hint, `state export`, `state prune` and the `config show` notice. Every remote-read switch, the current one and those V1e/V1f add, goes through one fold over `REMOTE_READ_SWITCHES`.

**A.2 Inventory at BASE** (read these; this plan does not reproduce them):

| Piece | Where | Use in M-R |
|---|---|---|
| `Process` (seams `git_ceiling`, `owner_check`; `Debug, Clone`) | pin-toolkit/src/lib.rs l.39 | + `terminal`, `store_dir` (T22) |
| `execute_with` (one `Diagnostics`, one tail render D235, `End`) | lib.rs l.94 | unchanged; the prompt bypasses it |
| `run_mode` order: `load_run` → start `Project::new` → `resolver_env` (`renv.gitlab` with `bound`) → `config_warnings` → `host_cas` → `enable` → walk → `projects::collect` → per-project notes (D233) → `foreign_warning` → `gitignore_warnings` → **`projects::prepare`** (no network, D180) → `Ctx::for_run` → per-project `run(..).await` | lib.rs l.180–425 | gate phase between `gitignore_warnings` and `prepare` (D245) |
| `config_mode` (`load_sources`, `resolver_env`, `show::render(&loaded, primary, origin)`) | lib.rs l.429 | annotation + notice (T29, T30) |
| `Project { root, display, loaded, origin: Option<Remote>, origin_refused }`, `Project::new` (origin via `git::origin` with `config::git_trusted`) | projects.rs l.32–66 | identity (D259) |
| `trust_inputs(eff, run, origin, primary, vars) -> (Trust, OwnPathInputs)`; `prepare_one` | projects.rs l.80, l.214 | H for own-path-api (T21) |
| `derive_own_path` → `OwnPath::{Known, Ask, Unknown}` (steps 1, 2, 2b, then switch, built, primary/bound, host allowed, path covered) | pin-core policy/own_path.rs l.97 | `own_path_hosts` (D248) |
| `RemoteReads::{host_allowed, allows}` | pin-core policy/project_path.rs l.75 | via derive_own_path |
| `Layer` l.81, `Effective` l.236, `Effective::fold` l.290, `over` l.509, `Origin` l.657, `Loaded { eff, layers: Vec<(Origin, Layer)>, repo_file, global_file, … }` l.680 (the named file is tagged `Origin::Repo` too), `origin_of` l.705, `RunConfig` l.1052, `load_run` l.1082, `load_project` l.1203, `root_layer` l.1307, `global_path` l.646, `owner_of` l.1139, `Owner::trusted` l.1131, `Fatal` l.1368 (Display `pin-toolkit: {msg}`) | pin-toolkit/src/config/mod.rs | T9–T12, T21 |
| `GlobalFile` (deny_unknown_fields) l.122, `parse` l.260, `host_tables` (pre-serde checks) | config/global.rs | T9–T11 |
| `global_only()` (KEYS without R → "`{key}` is a global-only key; it is not allowed in a repository config"), applied to repo and named files | config/repo.rs l.25, l.271 | PT-C26 e (T9 guard) |
| `env_of`, `choice(vars, NAME, VALUES)`, `known_vars_are_the_registry_envs` | config/env.rs | T9 |
| `Cmd`, `ConfigCmd`, `Mode` l.163, `mode()`, `layer(cli)` l.349, `help_states_registry_defaults` l.522 | cli.rs | T9, T31 |
| `Kind` l.40, `Key` l.151, `FLAG_EXCEPTIONS` l.243, `ENV_EXCEPTIONS` l.253, layer consts l.308, `OWN_PATH_API` row l.558 | pin-core/src/keys.rs | T9, T10, T12 |
| `Lines::{push, meta}`, `one_line` (TOML, D117/D207), `render` l.253, own-path-api line l.329 | show.rs | T9, T12, T29, T30 |
| schema from KEYS; `schema_leaves_are_registry_keys`, `schema_carries_registry_metadata`; committed `schemas/global.schema.json` | config/schema.rs | T9, T10 |
| `Diagnostics::{warn(class, file, line, msg), note(file, line, msg)}`, `WarnClass::{Trust, Config}` | pin-core/src/diag.rs | every gate line |
| `term::{escape, is_unsafe}`; `git::{Remote{host, port, path}, parse_remote_url}` (userinfo dropped, host via `HostName`); `GitlabEnv::auth_for` → `GitlabAuth::Anonymous`; `now_unix`; `ver/age.rs civil_to_days` l.21 | pin-core | T8, T7, T25 |
| HM: `nullOpt`, `gitlabHost`, `prune` (**attrsets only; lists not recursed**), typed `settings` submodule, `checkedConfig` (`config check --global` at build); checks.nix `settingsFail`, `hmMismatches` (schema leaves = option names), `full` | nix/hm-module.nix, nix/checks.nix | T9, T10, T33 |
| support: `repo`, `group`, `ceiling`, `write`, `origin`, `run_tuned`, `run_group`, `process()` (lists every `Process` field), `fakes`, `no_summary`, `Locked`; own_path.rs patterns `registry()`, `prefix()`, `global()`, `PRIMARY`, `API_ON` | tests/support/mod.rs, tests/own_path.rs | §G |
| README "### Remote reads" l.1721 (inside "## Security"); generated blocks keys l.1267, defaults l.1208, security l.1546 | README.md | T9–T12, T35 |

### B. Approach

**B.1 Pieces.**
- (1) pin-core pure core (`policy::remote_gate`, `ci`, `iso_date`): the table, the fold, cover, decision, reply, in-config and validation.
- (2) Config surface: three global keys and one meta key, env, flag, schema, typed HM, `config show` lines.
- (3) Toolkit I/O leaves: the TOML/Nix renderers, the state file (parse, read rules, atomic write) and the Terminal seam with prompt, ask loop and hint.
- (4) The gate phase in the run: request → decision → outcome → `eff` rewrite, with the lazy state, the prompt and the writes.
- (5) `config show` annotation and notice; `state export`/`prune`.
- (6) HM checks, README, specs.

**B.2 Shape of the diff.** New files:
- pin-core: `ci.rs`, `policy/remote_gate.rs`;
- toolkit: `gate.rs`, `state.rs`, `export.rs`, `terminal.rs`;
- tests: `tests/remote_gate.rs`, `tests/state_cmd.rs`, `tests/data/state-export.{toml,nix}`.

Edited: keys.rs, defaults.rs, config/{mod,global,env,schema}.rs, cli.rs, show.rs, lib.rs (Process fields, the gate call, the state modes), support/mod.rs, schemas/global.schema.json, nix/{hm-module,checks}.nix, README.md. `projects.rs` is **not** changed: the gate rewrites `Loaded.eff` before `prepare`, so `trust_inputs` sees the decided switch.

**B.3 Lane disjointness.**
- Lane A writes keys.rs, defaults.rs, config/*, cli.rs (flag only), show.rs, schemas, nix/*, README blocks and config_layers.rs.
- Lane B writes only new files (export.rs, state.rs, terminal.rs, tests/data/*) plus one `mod` line each in pin-toolkit lib.rs. Lane A does not touch lib.rs, so the overlap is empty.

Lane B reads `config::owner_of` (exists at BASE) and pin-core's T2–T8 types (Lane 0).

**B.4 Snapshots.** No fixture widens a switch, so no snapshot changes (SNAP0).

### C. Decisions (continue main spec at D243)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D243 | `pin_core::ci::is_ci(vars)`: `CI` set ∧ trim+lowercase ∉ {"", 0, false, no, off}; the one CI predicate; M-G reuses it for PD44 | PD67 (owner round 8: only `CI` truthy); one place with a table test | `CI_SERVER_HOST` as a signal (owner rejected); `CI` merely set (`CI=false` would count) |
| D244 | `REMOTE_READ_SWITCHES: &[RemoteRead { name, prompt }]` in `pin_core::policy::remote_gate`; `widened` takes the list as a parameter; toolkit `SWITCH_FIELDS` (get/off/hosts) and HM `remoteReadSwitches` with drift tests (`switch_fields_match_table`, checks.nix enum = schema enum) | P8.1-5: a new switch is gated by adding a row; the parameter lets a test-only switch prove it | a `match` on literal names (P §13.4 planted); one table holding fn pointers into toolkit types in pin-core (layering) |
| D245 | The gate phase `gate::apply` runs synchronously in `run_mode` after `gitignore_warnings` and before `projects::prepare`; it rewrites `Loaded.eff` (W off when not applied) | main: the prompt before any request (I-PROMPT); every consumer sees the decided value; the phase completes before `Ctx::for_run` | prompting inside the async per-project loop (a request of project 1 before project 2's prompt; interleaving with live debug lines); inside `prepare_one` (mixes routing and I/O) |
| D246 | `trait Terminal` (two `is_terminal`, `read_line`, `write`), `Process.terminal: Option<Arc<dyn Terminal>>` (None = `StdTerminal`); tests default to `NoTerminal` via `support::process()` | Process carries the toolkit's seams (D162, D178); `Arc<dyn>` keeps `Process: Clone`; no test can block on a developer's TTY | `run_tuned` injection (P §17 wording): it tunes pin-core's `ResolverEnv`, which must not know terminals |
| D247 | `Loaded.repo_named`; only a discovered root file (`RootFile::Read`) is gated; v₋ = fold of `layers` without `Origin::Repo` | PD12: argv/env-named files are trusted; the named file is tagged `Origin::Repo` today | inferring from the file name (a named file may be called `.pin-toolkit.toml`) |
| D248 | H per switch: own-path-api → `derive_own_path` with the switch on: `Known` → not in W, `Ask` → {origin host key}, `Unknown` → ∅; H = ∪; W = ∅ ∨ H = ∅ → no gate; token marker = `auth_for(h) != Anonymous` | P8.1-6 and "the gate never adds a host"; reuses M-C's host test exactly | a second host test for the gate (drift) |
| D249 | `decide(id, req, inputs, state: impl FnOnce() -> Vec<Remembered>) -> Step`, pure; `state` only at step 4 outside CI | lazy read (P "a run that widens nothing never opens it"); CI property unit-testable (panicking closure) | passing a loaded state (forces an eager read) |
| D250 | Mode folds CLI > env > global > default; step 2's source = `origin_of(layers, mode set)` ∈ {Env, Cli} | P8.1-3 | a separate env/CLI-only field |
| D251 | Entry/identity rules: root absolute, lexically normalised, printable; origin `""` or `host[:port]/path` lowercase host, no scheme/`@ ? # %`/whitespace, printable; reads ⊆ table; hosts `host_key`; `origin` omitted in the global file ≡ `""`; a non-printable identity is never remembered (this-run answer + `config` warning) | no secret or terminal control can reach state, export, hint or the store; errors name key+index only (K D125) | escaping unsafe characters in Nix (Nix strings have no code-point escape) → see §L O1 |
| D252 | State read: lstat (no symlink, regular), open, fstat dev/ino = lstat's, `Owner::trusted()`, ≤ 1 MiB via `take`, `version = 1`, deny_unknown_fields, entries validated; any failure → ignored + one `config` warning, not overwritten this run | P §9.10 Read; no new dependency (no `O_NOFOLLOW` constant without libc/rustix fs) | `rustix` `fs` feature (Cargo.toml change, CARGO0) |
| D253 | Write: parent `DirBuilder` 0700, `{file}.tmp-{pid}` `create_new` 0600, write, `sync_all`, rename, temp removed on error; `write_staged` hook for the fault test; no lock | P §9.10 Write; the planted in-place write must fail a test | a lock file (designer: none; a lost entry = one more prompt) |
| D254 | One module `export.rs` renders blocks, the Nix module and the hint; sort (root, origin), allow before deny, reads in table order, hosts sorted, empty lists omitted, `date` dropped, stale comment; goldens in `tests/data/` shared by Rust and Nix checks | PD60 "one formatter"; one golden proves both the bytes and the module import | separate hint formatter (rev 8, planted) |
| D255 | Managed global config = lstat symlink ∧ canonical path under `Process.store_dir` (None = `/nix/store`), or an append-open fails with PermissionDenied/ReadOnlyFilesystem; missing = writable; nothing is ever written | P "store link or not writable"; append-open changes neither bytes nor mtime | `access(2)` (needs rustix fs) |
| D256 | `config show`: `repo-remote-reads.mode/allow/deny` as settings; `# state.remote-reads-file = "…"  # default|env` (CI: `"none"  # not read in CI`) as a meta comment line (K D117); the notice right after it; a widened switch's line carries the gate annotation with and without `--origin` | P §6.6 rev 8.2: non-settings are comment lines; a gated value without its annotation misleads | annotation only under `--origin` → §L O3 |
| D257 | `pin-toolkit state export [--format toml\|nix] [--all]`, `state prune`: clap subcommands; inputs = the global file only (`--no-config` → none); CI, an ignored state file, a failed write → Fatal (exit 2, stdout empty); unknown `--format` → clap usage error | PD60; a command may be strict where a run is lenient | reading project files (PD60: no project) |
| D258 | Line texts per P's table; `{why}` for `y` and `a` = `answered yes`; `{W}` table order and `{H}` sorted, joined `, `; `{global path}` = `global_path(env)` absolute, or `the global config` when none | P fixes three `why` values | a fourth `answered always` (not in P) |
| D259 | Identity = (`fs::canonicalize(root)` or the normalised root, `identity_origin(remote)` or `""` for none/refused origin) | P §9.10, P8.1-2; a refused origin is the safe side (a new identity once readable) | the raw `.git/config` URL (userinfo) |
| D260 | Registry rows: `repo-remote-reads.mode` (Enum, "allow", GEC, T, env exception `PIN_TOOLKIT_REPO_REMOTE_READS`, flag exception `--repo-remote-reads`), `.allow`/`.deny` (new `Kind::Entries`, Empty, G, T, Never), `state.remote-reads-file` (Path, Doc, NONE, T, Never, Comment); `defaults::REPO_REMOTE_READS` | P §17 M-R "exception rows" (PD64); K registry convention | `PREFIXED_TABLES` (would give `…_REPO_REMOTE_READS_MODE`) |
| D261 | Reply: trimmed, ASCII case-insensitive; y/yes, n/no; a/always, v/never only under ask-once; empty/EOF → no; else repeat ≤ 3 times then no; a read error = EOF | P §9.10 Prompt | locale-aware matching |
| D262 | `date` = `pin_core::ver::age::iso_date(now_unix())` (UTC) | no new dependency; next to its inverse | `chrono`/`time` (CARGO0) |
| D263 | To M-G: `[repo-remote-reads]` in a group file (the error), PT-C26 trusted-group and loose-in-trusted-folder variants, PD44 (CI reads the global config only when named), `# ci = true` line, PT-C24 | main: M-G after M-R; no group layer exists yet (D233) | building a stub group layer now |
| D264 | The gate asks for every widened switch with H ≠ ∅, also when no rule would make the request in this run | P §9.10 (only step 1/2/2b exclude own-path-api); the gate decides switches, not reads | asking only when a `whose` rule needs the path → §L O6 |
| D265 | `config show` and `state` commands never prompt; `config show` reads the state file only outside CI (annotation + notice), never writes | P §6.6 | — |
| D266 | HM: `remoteReadEntry` submodule, `allow`/`deny` = `nullOr (listOf remoteReadEntry)` (lists concatenate across modules), `prune` recurses into lists; checks.nix compares `remoteReadSwitches` with the schema's `reads` enum | P §17 M-R, P8.3-8; without list pruning a null `origin` breaks `toml.generate` | free-form `settings` (superseded, PT-C33 planted) |

### D. Behaviour

| # | Input | Output |
|---|---|---|
| 1 | repo file `own-path-api = true`, no other layer sets it, mode allow | applied; `-v` note `project .: .pin-toolkit.toml turns on own-path-api for gitlab.example.com; applied (repo-remote-reads = allow)` |
| 2 | 1 + global `mode = "deny"` | not applied; warning (trust) `project .: .pin-toolkit.toml turns on own-path-api for gitlab.example.com; not applied (repo-remote-reads = deny; add the repository to [repo-remote-reads] allow in {global} to allow it)`; own path `own-path-api = false` note |
| 3 | 1 + env `deny` (or `--repo-remote-reads deny`), also with an allow entry | warning `… not applied (repo-remote-reads = deny from PIN_TOOLKIT_REPO_REMOTE_READS)` / `--repo-remote-reads` |
| 4 | `PIN_TOOLKIT_REPO_REMOTE_READS=maybe` | exit 2, stdout empty, `PIN_TOOLKIT_REPO_REMOTE_READS: expected allow, ask, ask-once or deny`, `maybe` absent |
| 5 | global true, `--own-path-api`, `--config F`, repo false under global true, 2b registry | no gate line; switch as folded |
| 6 | `[repo-remote-reads]` in the repo file / in `--config F` | project config error naming the key / fatal |
| 7 | allow entry under deny; deny entry under allow; both | `allowed in {global}`; `denied in {global}`; denied |
| 8 | state `never`, any mode outside CI | not applied, note `denied in {state}`, no warning |
| 9 | state `always` covering, ask-once / ask / global deny | applied `allowed in {state}` / prompt / deny warning |
| 10 | ask/ask-once, not interactive (stdin or stderr not a TTY, or CI) | not applied; the no-terminal warning (rev 8.1 text) |
| 11 | ask-once interactive, answers y / a / n / v / x x x / EOF | applied / applied+written+hint / declined / declined+written+hint / no after 3 repeats / no |
| 12 | state file unparsable / symlink / foreign / > 1 MiB / other version | one `config` warning `{path}: remembered remote-read answers ignored ({reason})`; not overwritten |
| 13 | state dir read-only after `a` | warning `could not remember the answer in {path} ({error}); it holds for this run only`; next run asks |
| 14 | `CI=true` | state file not opened (no warning on an unparsable one), not written; `config show` `# state.remote-reads-file = "none"  # not read in CI`; `state export`/`prune` exit 2 `pin-toolkit: error: the remote-read state is not used in CI` |
| 15 | `config show` with n entries not in the config | `# n remembered answers are not in your configuration; run pin-toolkit state export` after the state line |
| 16 | `state export` (TOML/Nix/`--all`/stale/nothing/errors) | per P §9.10 and §F.31 |
| 17 | `state prune` | per P §9.10 and §F.32 |
| 18 | loose folder (no `.git`) with its own file widening | gated; prompt `({root}, no origin)`; `a` writes `origin = ""` |

### E. Scenario coverage

| Scenario | Check (task) |
|---|---|
| PT-C26 pure fold + test-only switch | unit `repo_gate_widening` (T2) |
| PT-C26 allow / deny / precedence / maybe | `gate_mode_allow`, `gate_global_deny`, `gate_precedence` (T22), `repo_remote_reads_mode_layers` (T9) |
| PT-C26 not gated (global, flag, `--config`, repo false) | `gate_not_gated` (T22), unit `named_file_not_gated`, `global_true_not_gated` (T21) |
| PT-C26 key in repository file / `--config` | `repo_file_refuses_repo_remote_reads` (T9) |
| PT-C26 entries, both, env/CLI deny + allow entry | `gate_entries` (T22), unit `decide_order` (T4) |
| PT-C26 relative root → exit 2 | `global_entries_invalid` (T11) |
| PT-C26 step 2b | `gate_step_2b` (T22), unit `own_path_hosts_cases` (T21) |
| PT-C26 loose project (M-R part, outside trusted folders) | `prompt_loose_project` (T26) |
| PT-C27 prompt text, y/n/x/EOF/ask | `prompt_answers` (T25), unit `prompt_text_golden`, `ask_repeats_three_times`, `eof_is_no` (T19) |
| PT-C27 a/v + hint (+ store link) | `prompt_always_writes`, `prompt_never_writes`, `prompt_hint_matches_export` (T26) |
| PT-C27 not interactive (each variant, json, -q) | `no_terminal_variants` (T24) |
| PT-C27 stdout per answer | `prompt_stdout_equals_decision` (T25/T26) |
| PT-C28 always/never/other identity/growth/shrink | `state_file_always`, `state_file_never_modes`, `state_file_other_identity` (T23), `state_file_growth` (T26), unit `entry_covers` (T3) |
| PT-C28 relative XDG_STATE_HOME | unit `renders_state_path` (T12) + `state_path` used by the gate (T23) |
| PT-C28 unparsable / read-only / symlink / foreign / CI / lazy | `state_file_unparsable`, `state_file_symlink`, `state_file_ci`, `state_file_lazy` (T23), `state_file_readonly` (T26), unit `acceptable_table` (T17) |
| PT-C28 `config show` state path labels | `renders_state_path` (T12) |
| PT-C29 export variants | `export_*` (T31), unit `toml_golden`, `nix_golden`, `*_round_trip` (T14–T15) |
| PT-C30 prune variants | `prune_*` (T32), unit `in_config_same_answer` (T6) |
| PT-C31 notice, hint = export | `config_show_notice` (T30), `prompt_hint_matches_export` (T26), unit `hint_is_export_text` (T20) |
| PT-C32 (M-R part), PT-C33 | checks.nix cases (a)–(f) (T33) |
| I-PROMPT (main) | `prompt_before_any_request` (T25) |
| `is_ci` | unit `is_ci_table` (T1) |
| D256 annotation | `show_gate_annotation` (T29) |
| §12.1 help | `help_names_remote_reads` (T34) |

**Deferred (D263, M-G):** PT-C26 trusted-group variants (`G` in `trusted-groups`, a group file holding the keys, the loose `G/x` in a trusted folder under deny and ask-once, `G/x/r` below it), `[repo-remote-reads]` in a group file, PT-C24, and the CI-without-named-global part of §9.10 "Groups and CI". **Deferred to V1e-1/V1e-2/V1f:** the other switches' rows, their `hosts` functions (resolve set ∩ §9.11) and their gated `skipped (… = false)` rows (class `follow`).

**Properties (§13.3, M-R parts):**
- P-cover: ∀ (W, H, e) over the 3×3 universe, cover ⇔ the subset rule; grown requests are uncovered (T3).
- P-stdout: ∀ answer × mode × json, stdout and exit equal those of the equivalent mode (T25).
- P-CI: ∀ command ∈ {run, config show, state export, state prune} with `CI=true`, the fixture is unchanged (bytes, mtime) and no warning comes from an unparsable fixture (T23, T30, T31, T32).
- P-export: ∀ S of TRICKY entries × C ⊆ S × permutations, `parse(export(S, C)) = S ∖ C` with the same bytes per permutation; after appending the TOML output, the notice count is 0 and `state prune` removes exactly S ∖ C (T14, T15, T31, T32). The generator is deterministic and exhaustive (no proptest crate).
- P-noconfigwrite: ∀ `state` command and prompt, the global config is unchanged (T26, T31, T32).
- P-order: the state file is sorted for any insertion order (T16).

**Planted violations (§E.P; tick once red was seen):**

| # | Plant | Must fail | Seen |
|---|---|---|---|
| P1 | apply the repository's `true` under deny | `gate_global_deny` (fake receives a request) | [ ] |
| P2 | gate on v(K) alone | `repo_gate_widening`, `gate_not_gated` | [ ] |
| P3 | accept `[repo-remote-reads]` in a repository file (row layer R) | `repo_file_refuses_repo_remote_reads` | [ ] |
| P4 | mode wins over a declarative entry | `gate_entries`, `decide_order` | [ ] |
| P5 | allow entry wins over env/CLI deny | `gate_entries`, `decide_order` | [ ] |
| P6 | fold over a literal switch list | `repo_gate_widening` | [ ] |
| P7 | keep own-path-api in W under step 2b | `own_path_hosts_cases`, `gate_step_2b` | [ ] |
| P8 | prompt on stdout | `prompt_never_on_stdout` | [ ] |
| P9 | stdin alone counts as interactive | `no_terminal_variants` | [ ] |
| P10 | `always` decides under ask | `decide_order`, `state_file_always` | [ ] |
| P11 | `always` matched on identity alone | `grown_request_not_covered`, `state_file_growth` | [ ] |
| P12 | state read in CI | `decide_ci_never_reads_state`, `state_file_ci` | [ ] |
| P13 | overwrite an unparsable state file | `state_file_unparsable` | [ ] |
| P14 | write in place | `write_fault_keeps_old` | [ ] |
| P15 | read state only under ask-once (rev 8) | `state_file_never_modes` | [ ] |
| P16 | export prints entries already in the config | `export_default` | [ ] |
| P17 | export keeps file order | `export_order`, `toml_order_invariant` | [ ] |
| P18 | skip the Nix `${` escape | `nix_str_escapes` | [ ] |
| P19 | print an origin with `@` | `export_errors`, `origin_shape` | [ ] |
| P20 | omit the stale-root comment | `export_stale_root` | [ ] |
| P21 | prune on identity alone | `prune_narrow_deny`, `in_config_same_answer` | [ ] |
| P22 | prune in CI | `prune_ci` | [ ] |
| P23 | notice counts every entry | `config_show_notice` | [ ] |
| P24 | hint with its own formatter / rev 8 fragment | `hint_is_export_text`, `prompt_hint_matches_export` | [ ] |
| P25 | free-form `reads` in HM | checks.nix (b) | [ ] |
| P26 | prompt inside the async per-project loop | `prompt_before_any_request` | [ ] |
| P27 | `is_ci` counts `CI_SERVER_HOST` | `is_ci_table` | [ ] |
| P28 | echo an entry value in a config error | `global_entries_invalid` | [ ] |
| P29 | follow a symlinked state file | `read_rules`, `state_file_symlink` | [ ] |

### F. Snippets

**F.1** `pub fn is_ci(vars: &BTreeMap<String, String>) -> bool { vars.get("CI").is_some_and(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "" | "0" | "false" | "no" | "off")) }`

**F.2** (pin-core `policy/remote_gate.rs`)
```rust
#[derive(Debug, PartialEq, Eq)]
pub struct RemoteRead { pub name: &'static str, pub prompt: &'static str }
/// P §9.9's table, in its order. V1e-1/V1e-2/V1f append rows (and a
/// `SWITCH_FIELDS` row in the toolkit, and `remoteReadSwitches` in Nix).
pub const REMOTE_READ_SWITCHES: &[RemoteRead] = &[RemoteRead {
    name: crate::keys::name::OWN_PATH_API,
    prompt: "ask the GitLab projects API for this project's registry path",
}];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GateMode { #[default] Allow, Ask, AskOnce, Deny }
impl GateMode { pub const NAMES: &'static [&'static str] = &["allow", "ask", "ask-once", "deny"];
  pub fn parse(s: &str) -> Option<Self>; pub fn as_str(self) -> &'static str; }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ModeSource { Default, Global, Env, Cli }
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity { pub root: PathBuf, pub origin: String }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub id: Identity, pub reads: Option<Vec<String>>, pub hosts: Option<Vec<String>> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Answer { Always, Never }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remembered { pub id: Identity, pub answer: Answer, pub reads: Vec<String>, pub hosts: Vec<String>, pub date: String }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request { pub reads: Vec<&'static str>, pub hosts: BTreeSet<String> }
pub fn widened<'a>(switches: &'a [RemoteRead], v: impl Fn(&str) -> bool, v_minus: impl Fn(&str) -> bool) -> Vec<&'a RemoteRead> {
    switches.iter().filter(|s| v(s.name) && !v_minus(s.name)).collect()
}
```
**F.3** `fn subset(want: impl IntoIterator<Item = &str>, have: &Option<Vec<String>>) -> bool` (None = every); `fn meets(...)` for deny (None = every ⇒ true; else ∃ common). `allow_covers = e.id == *id && subset(W, reads) && subset(H, hosts)`.

**F.4**
```rust
pub struct GateInputs<'a> { pub mode: GateMode, pub source: ModeSource, pub allow: &'a [Entry], pub deny: &'a [Entry], pub ci: bool }
#[derive(Debug, PartialEq, Eq)] pub enum Why { Mode, Global, State }
#[derive(Debug, PartialEq, Eq)]
pub enum Step { Allowed(Why), Denied(Why), DenyRun(ModeSource), DenyMode, Ask { once: bool } }
pub fn decide(id: &Identity, r: &Request, g: &GateInputs, state: impl FnOnce() -> Vec<Remembered>) -> Step {
    if g.deny.iter().any(|e| deny_covers(e, id, r)) { return Step::Denied(Why::Global); }
    if g.mode == GateMode::Deny && matches!(g.source, ModeSource::Env | ModeSource::Cli) { return Step::DenyRun(g.source); }
    if g.allow.iter().any(|e| allow_covers(e, id, r)) { return Step::Allowed(Why::Global); }
    let remembered = if g.ci { Vec::new() } else { state() };
    if remembered.iter().any(|m| never_covers(m, id)) { return Step::Denied(Why::State); }
    match g.mode {
        GateMode::Allow => Step::Allowed(Why::Mode),
        GateMode::Deny => Step::DenyMode,
        GateMode::Ask => Step::Ask { once: false },
        GateMode::AskOnce if remembered.iter().any(|m| always_covers(m, id, r)) => Step::Allowed(Why::State),
        GateMode::AskOnce => Step::Ask { once: true },
    }
}
```
(Step 4 is reached only after 1–3 fail, so `state()` is lazy. In CI it is never called.)

**F.5** `pub enum Reply { Yes, Always, No, Never }`; `parse_reply` per D261.

**F.6** `in_config`: `Always` → `allow.iter().any(|e| e.id == m.id && subset(&m.reads, &e.reads) && subset(&m.hosts, &e.hosts))`; `Never` → `deny.iter().any(|e| e.id == m.id && e.reads.is_none() && e.hosts.is_none())`.

**F.7** `civil_from_days(z)`: `z += 719468; era = (z >= 0 ? z : z - 146096) / 146097; doe = z - era*146097; yoe = (doe - doe/1460 + doe/36524 - doe/146096)/365; y = yoe + era*400; doy = doe - (365*yoe + yoe/4 - yoe/100); mp = (5*doy + 2)/153; d = doy - (153*mp+2)/5 + 1; m = mp < 10 ? mp+3 : mp-9; y += (m <= 2)`; `iso_date(unix) = format!("{y:04}-{m:02}-{d:02}")` of `unix.div_euclid(86400)`.

**F.8**
```rust
pub fn valid_origin(s: &str) -> bool {
    if s.is_empty() { return true; }
    let Some((host, path)) = s.split_once('/') else { return false };
    let seg_ok = |seg: &str| !seg.is_empty()
        && !seg.contains(['@', '?', '#', '%', '\\'])
        && !seg.chars().any(char::is_whitespace);
    printable(s) && !s.contains("://")
        && host == host.to_ascii_lowercase()
        && valid_gitlab_host(host)   // the validator M-C uses for [hosts] keys (or a HostName::parse round trip)
        && path.split('/').all(seg_ok)
}
```

**F.9** The `config show` line: `out.push(name::REPO_REMOTE_READS_MODE, e.repo_remote_reads.as_str(), at(|x| x.repo_remote_reads.is_some()))`.

**F.10** The HM module:
```nix
remoteReadSwitches = [ "own-path-api" ];  # pin_core::policy::REMOTE_READ_SWITCHES (checks.nix: = schema enum)
remoteReadEntry = lib.types.submodule { options = {
  root = lib.mkOption { type = lib.types.str; description = "Absolute path of the project root (compared after canonicalisation)."; };
  origin = nullOpt lib.types.str "The origin `host[:port]/path` (no scheme, user or query); unset or \"\": a project without origin.";
  reads = nullOpt (lib.types.listOf (lib.types.enum remoteReadSwitches)) "Remote-read switches; unset: every.";
  hosts = nullOpt (lib.types.listOf gitlabHost) "Hosts `host[:port]`; unset: every allowed host.";
}; };
"repo-remote-reads" = {
  mode = nullOpt (lib.types.enum [ "allow" "ask" "ask-once" "deny" ]) "…";
  allow = nullOpt (lib.types.listOf remoteReadEntry) "…";
  deny = nullOpt (lib.types.listOf remoteReadEntry) "…";
};
prune = a: lib.filterAttrs (_: v: v != null && v != { })
  (lib.mapAttrs (_: v: if lib.isAttrs v then prune v
                       else if lib.isList v then map (x: if lib.isAttrs x then prune x else x) v
                       else v) a);
```

**F.11** Error texts (no value): `repo-remote-reads.{list}[{i}].root: expected an absolute, normalised path without control characters`, `….origin: expected host[:port]/path without scheme, user, query or control characters`, `….reads[{j}]: unknown remote read (expected one of {names})`, `….reads: duplicate remote read`, `….hosts[{j}]: invalid GitLab host (expected name[:port])`.

**F.12** `state_path`: `absolute("XDG_STATE_HOME").map(|d| (d.join("pin-toolkit/remote-reads.toml"), Origin::Env)).or_else(|| absolute("HOME").map(|h| (h.join(".local/state/pin-toolkit/remote-reads.toml"), Origin::Default)))`.

**F.13–F.15** `ExportEntry<'a> { answer: Answer, id: &'a Identity, reads: &'a [String], hosts: &'a [String], stale: bool }`, `enum Format { Toml, Nix }` (clap `ValueEnum`), `enum Header<'a> { NotInConfig { n: usize, global: &'a str }, All { n: usize, state: &'a str } }`. The header texts are P's: `# pin-toolkit state export: {n} remembered answers not in {global}` + `# Append to that file.` (TOML) / `# A Home Manager module: save it as a file and add it to \`imports\`.` (Nix); `--all`: `# pin-toolkit state export --all: {n} remembered answers in {state}`. Nix entry line: `      { root = {nix_str}; origin = {nix_str}; reads = [ {…} ]; hosts = [ {…} ]; }`, with lists omitted when empty. The stale comment line `      # root no longer exists` sits above it.

**F.16** State TOML:
```toml
# Written by pin-toolkit (repo-remote-reads mode = "ask-once").
# Delete an entry, or this file, to be asked again.
version = 1

[[repository]]
root = "…"
origin = "…"
answer = "always"
reads = ["own-path-api"]
hosts = ["gitlab.example.com"]
date = "2026-11-21"
```
Serde struct `StateToml { version: u32, repository: Vec<RepoToml> }` (deny_unknown_fields). It is rendered by hand with `toml_str` (deterministic) and parsed with `toml`.

**F.17** `pub struct FileFacts { pub symlink: bool, pub regular: bool, pub owner: Owner, pub len: u64 }`. `read`: `let lst = fs::symlink_metadata(p)`, `acceptable(facts(lst))`, `let f = File::open(p)`, `let m = f.metadata()`, `(m.dev(), m.ino()) == (lst.dev(), lst.ino())` (unix), `owner_of(&f)`, `f.take(MAX + 1).read_to_string`, `len > MAX → Ignored("larger than 1 MiB")`.

**F.18** `pub enum Stage { BeforeRename }`; `write_staged(path, text, hook: impl Fn(Stage) -> io::Result<()>)`; temp = `path.with_file_name(format!("{}.tmp-{}", name, std::process::id()))`; `OpenOptions::new().write(true).create_new(true).mode(0o600)` (unix `OpenOptionsExt`); on any `Err` → `let _ = fs::remove_file(&temp)`.

**F.19**
```rust
pub struct PromptView<'a> { pub display: &'a str, pub origin: &'a str, pub root: &'a str, pub file: &'a str,
  pub reads: &'a [&'static RemoteRead], pub hosts: &'a [(String, bool /* token */)] }
// lines, each "pin-toolkit: " + escaped text + "\n":
// "repository {display} ({origin} at {root}) turns on remote reads in {file}:" | "… ({root}, no origin) …"
// "  {name:<14} {prompt}" per read
// "they may contact: h1 (with your token), h2 (anonymous)"
// last (no newline, one trailing space): once → "allow? [y]es this run, [a]lways, [n]o this run, ne[v]er (default: no): "
//                                        else → "allow for this run? [y/N]: "
pub fn ask(t: &dyn Terminal, p: &PromptView, once: bool) -> Reply {
    let (body, last) = prompt_text(p, once);
    t.write(&body);
    for _ in 0..4 { t.write(&last);
        match t.read_line() { None => { t.write("\n"); return Reply::No }
            Some(l) => if let Some(r) = parse_reply(&l, once) { return r } } }
    Reply::No
}
```

**F.20** Hint: `pin-toolkit: hint: to keep this answer in your configuration, append to {global}:` + each `toml_blocks(&[e])` line prefixed `pin-toolkit: hint:   ` + ``pin-toolkit: hint: `pin-toolkit state export` prints every remembered answer this way``. Managed: `pin-toolkit: hint: to keep this answer, save this Home Manager module as a file and add it to \`imports\`:` + the module lines + ``… `pin-toolkit state export --format nix` prints every remembered answer as one module``. Each line goes through `term::escape` (a no-op for printable identities, D251).

**F.21**
```rust
pub struct SwitchField { pub name: &'static str, pub get: fn(&Effective) -> bool, pub off: fn(&mut Effective), pub hosts: fn(&HostCtx) -> SwitchHosts }
pub enum SwitchHosts { Unused, Hosts(BTreeSet<String>) }
pub struct HostCtx { pub own: OwnPathInputs /* from projects::trust_inputs(eff, run, origin, primary, vars), origin_refused set */ }
pub const SWITCH_FIELDS: &[SwitchField] = &[SwitchField { name: name::OWN_PATH_API, get: |e| e.own_path_api, off: |e| e.own_path_api = false, hosts: own_path_hosts }];
fn own_path_hosts(c: &HostCtx) -> SwitchHosts {
    let on = OwnPathInputs { own_path_api: true, ..c.own.clone() };
    match derive_own_path(&on) { OwnPath::Known { .. } => SwitchHosts::Unused,
        OwnPath::Ask { .. } => SwitchHosts::Hosts(origin_key(&on).into_iter().collect()),
        OwnPath::Unknown { .. } => SwitchHosts::Hosts(BTreeSet::new()) }
}
```

**F.22**
```rust
pub struct RunGate<'a> { pub inputs: GateInputs<'a>, pub env: &'a BTreeMap<String,String>, pub term: Arc<dyn Terminal>,
  pub state_path: Option<PathBuf>, pub global: String, pub managed: bool, pub auth: &'a GitlabEnv, pub state: RefCell<Lazy> }
enum Lazy { Unread, Loaded(StateLoad, /* writable */ bool) }
pub fn apply(projects: &mut [Project], g: &RunGate, run: &Effective, primary: &str, diag: &Diagnostics) {
  for pr in projects { let Ok(l) = &mut pr.loaded else { continue };
    let ctx = HostCtx::of(l, run, pr, primary, g.env);
    let Some((w, req)) = request(pr, l, &ctx) else { continue };
    let id = identity(pr);
    let step = decide(&id, &req, &g.inputs, || g.remembered(diag));
    if !outcome(step, pr, l, &w, &req, &id, g, diag) { for k in &w { (field(k.name).off)(&mut l.eff) } } } }
```
Line prefix: `project {display}: {file} turns on {W} for {H}; …`, with `{display}`, `{file}`, hosts and paths escaped. Note = `diag.note(None, None, text)`. Warning = `diag.warn(WarnClass::Trust, None, None, text)`. State warnings use `WarnClass::Config`.

**F.25** The invariant test:
```rust
let hits = Arc::new(AtomicUsize::new(0));
let h = hits.clone();
Mock::given(path_regex(".*")).respond_with(move |r: &Request| { h.fetch_add(1, SeqCst); answer(r) }).mount(&gitlab).await;
let term = ScriptedTerminal::tty(&["y", "y"]).on_read({ let h = hits.clone(); move || h.load(SeqCst) });
// … two projects, both widening, mode ask
assert!(term.reads_seen().iter().all(|&n| n == 0)); assert!(hits.load(SeqCst) >= 1);
```

**F.29** Annotation map: `Allowed(Mode)` → `repo-remote-reads: allow`; `Allowed(Global|State)` → `allowed in {path}`; `Denied(_)` → `not applied: denied in {path}`; `DenyMode` → `not applied: deny`; `DenyRun(s)` → `not applied: deny from {s}`; `Ask{once:false}` → `repo-remote-reads: ask, asked each run`; `Ask{once:true}` → `repo-remote-reads: ask-once, no answer yet`.

**F.31/F.32** The lib.rs dispatch, before `load_run` of the run (like `config check`): `if let Mode::StateExport{..} | Mode::StatePrune = mode { out.stdout = state_cmd(p, cli, mode, &mut out.stderr)?; return Ok(()) }`. `state_cmd`: `if is_ci(&p.env) → Err(Fatal("error: the remote-read state is not used in CI"))`; `let Some((path, _)) = state_path(&p.env)` (else the "no remembered answers" line); `match state::read(&path) { Missing → line; Ignored(r) → Fatal(format!("{}: remembered remote-read answers cannot be read ({r})", shown)); Read(f) → … }`.

### G. Test data

- **G.1** The repo (`support::repo`), `support::origin(root, "https://gitlab.example.com/group/app.git")`, `.pin-toolkit.toml` = `version = 1\nown-path-api = true\n[[pin.rules]]\nwhose = "own"\nupdate = true\n`, and one CI file with `image: registry.example.com/group/app/x:1.0` (own_path.rs `IMAGE`). The `whose = "own"` rule needs the path, so an applied switch makes the projects-API request.
- **G.2** Global config at `{scratch}/xdg/pin-toolkit/config.toml` = `version = 1\ngitlab-host = "gitlab.example.com"\n` + the test's lines. Env: `XDG_CONFIG_HOME={scratch}/xdg`, `XDG_STATE_HOME={scratch}/state`, `HOME={scratch}/home`, `GITLAB_TOKEN=t0k` where the token marker is tested. Fakes: own_path.rs `registry()` and the projects API answering `container_registry_image_prefix`. Copy the helpers into remote_gate.rs or move them to support (existing tests unchanged).
- **G.3** Goldens (`tests/data/state-export.toml`, `.nix`): P §9.10's two texts with `reads = ["own-path-api"]` and `hosts = ["gitlab.example.com"]` for A, B as `deny`, header path `/home/u/.config/pin-toolkit/config.toml`. The Rust golden tests render with that header path; the Nix check imports the `.nix`.
- **G.4** TRICKY roots: `/home/u/p"q`, `/home/u/b\\s`, `/home/u/${x}`, `/home/u/ü/ä`, `/home/u/'`. Newlines are excluded (D251).
- **G.5** Growth. Only one switch exists, so growth is in H. Write the state entry by hand for the fixture's identity with `reads = ["own-path-api"]` and `hosts = ["other.example"]`. The request H = {gitlab.example.com} is not a subset → prompt; `a` replaces the entry with `hosts = ["gitlab.example.com"]`. Shrink: an entry with `hosts = ["gitlab.example.com", "other.example"]` covers the request → no prompt.
- **G.6** Fake store: `{scratch}/store/abc-config.toml`, with the global path a symlink to it and `Process.store_dir = Some({scratch}/store)` (a `support::run_term_store` variant).

### H. Type checking and testing strategy

- The typechecker rejects: a switch without a `SwitchField` (`field()` panics, caught by `switch_fields_match_table`), a non-exhaustive `Step`/`Reply` match, `Process` literals missing `terminal`/`store_dir` (support's `process()` is updated in T22, and so is any other literal the compiler finds), `GateMode` strings outside `NAMES` (clap `value_parser`).
- Unit (pin-core): fold, cover, decide, reply, in_config, validation, iso_date; exhaustive tables, no I/O.
- Unit (toolkit): escapes, renderers, goldens, state parse, read rules, write, prompt, hint, request, show lines; scratch dirs under `.tmp`.
- Integration: `tests/remote_gate.rs` (run + ScriptedTerminal + wiremock) and `tests/state_cmd.rs` (the binary's `execute` with env maps); config_layers.rs for keys and show.
- Nix: checks.nix evaluation and build cases (T33).
- Snapshot: none (B.4).
- Security review T28 and final review T36.

### J. Coverage gap (manual, owner-run)

- A real TTY: run `pin-toolkit` in a terminal with `mode = "ask-once"`; see the prompt, answer `a`, check `~/.local/state/pin-toolkit/remote-reads.toml` (mode 0600), run again (no prompt), and `pin-toolkit --json | jq` while answering (stdout clean). Ctrl-C at the prompt leaves no file and no temp file. `IsTerminal` on a real pty is not automatable here.
- `home-manager switch` with a module from `state export --format nix` (real store link; the fake store covers the predicate).
- A state file owned by another uid (needs a second user; the predicate is unit-tested).
- Non-unix builds (mode bits cfg'd out); concurrent writers (by design: last rename wins).

### K. Risks

- R1 (main's): prompt ordering against the async pass and the buffered stderr. Mitigated by D245 (synchronous phase before `Ctx::for_run`) and P26/`prompt_before_any_request`. The prompt is live while diagnostics print at the end, so the prompt precedes every warning of the run; the README says so.
- R2: HM `prune` does not recurse into lists, so a null `origin` breaks `toml.generate`. Fixed in T10 (F.10) and caught by T33 (d), (a).
- R3: `hmMismatches` compares schema leaves with option names; arrays of objects may need a rule (an array leaf ↔ a `listOf submodule` option). T10 adapts the comparison and keeps the existing negatives.
- R4: future plugin switches live in `eff.plugins["gitlab-ci"]`; `SwitchField.get/off` must reach there. The fn-pointer shape allows it (V1e-1).
- R5: a TOCTOU on the state file. Mitigated by the lstat/fstat dev-ino check; the residual is a race by the same user only.
- R6: existing `-v` tests with a repository `own-path-api = true` change stderr (the applied note). T22 lists each one; no stdout change.
- R7: PD44 is not built, so in CI a default global config still sets mode and entries until M-G (D263; README states it).
- R8: a test reaching `StdTerminal` could block a developer's run. Mitigated by `support::process()` defaulting to `NoTerminal` (D246); `from_os` is the only `None`.
- R9: `config show` now builds `HostCtx` (trust inputs) for the annotation. If this fails for exotic configs, it must not fail `config show`: the annotation is omitted on `Unknown`.

### L. Decisions (resolved / open for main)

- O1 (open, D251) The printable-identity rule excludes control characters (including `\n`) and invisible format characters from `root`/`origin`. This deviates from P §13.3's generator, which includes newlines. Nix strings cannot escape other controls, and the hint reaches a terminal. **Recommendation: accept**: such a project's answer holds for one run with a `config` warning, and P §13.3 is amended at close-out.
- O2 (open) PT-C33's sample uses `reads = [ "api-includes" ]`, which is not built. M-R uses `own-path-api`. **Recommendation: accept** (the enum is the built table).
- O3 (open, D256) The gate annotation is shown also without `--origin`. P only shows the `--origin` form. **Recommendation: accept**: a gated `true` without its state misleads.
- O4 (open, D256) `state.remote-reads-file` is a meta comment line (`# …`), following K D117 and P §6.6 rev 8.2, while P §9.10's table shows `state.remote-reads-file = …`. **Recommendation: accept** the comment form.
- O5 (open, D263) Until M-G builds PD44, a CI job still reads the default global config (mode and entries from it). **Recommendation: accept**; M-G closes it, and the README states it.
- O6 (open, D264) The prompt appears whenever own-path-api is widened and its host passes, even if no `whose` rule would make the request. **Recommendation: keep** (P's rule; asking per rule would couple the gate to policy evaluation).
- O7 (open, D252) The state file's owner rule is `Owner::trusted()` (the current user or root, the §6.4 reuse), not the current user only. **Recommendation: accept** (root can write anywhere anyway).
- Resolved by main (backbrief): A1–A8; `is_ci` rule = D243; I-PROMPT explicit with a test; grep-only check commands.

### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 1 | T1–T4 | Lane 0a, pin-core, serial |
| 2 | T5–T8 | Lane 0b; GATE at T8 |
| 3a | T9–T12 | Lane A in `.worktrees/mr-a` (∥ 3b); NIX at T9, T10 |
| 3b | T13–T18 | Lane B in `.worktrees/mr-b` (∥ 3a) |
| 3c | T19–T20 | Lane B tail; GATE at T20 |
| merge | — | orchestrator: merge `mr-a`, then `mr-b`, into `mr`; GATE; remove the lane worktrees and branches |
| 4 | T21–T24 | Join: request, gate phase, state lookup, no terminal |
| 5 | T25–T27 | prompt, remembered answers, plant sweep |
| 6 | T28 | SECURITY CHECKPOINT (review card); fixes via amend_plan |
| 7 | T29–T32 | config show, state export/prune |
| 8 | T33–T35 | HM checks, acceptance, README |
| 9 | T36 | FINAL REVIEW (Opus) |
| 10 | T37 | close-out |

# Plan: v1a-tree-origins
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: Implement milestone V1a, the first variable-resolution milestone, of the approved designs. Scope (authoritative): V §15.1 row 7 (docs/superpowers/specs/2026-11-12-variable-resolution-design.md l.2586): `yaml::tree`, the `origin` types (with `Skip`, VD56), `run_project` per project then plugin, and zero drift against the commit V1a starts from (rev. 5, r4 M2). Acceptance is S14, S15 and the VG4 property. Also read: V §5.2 (origin types), §5.4 (run_project steps 1, 2, 5, 8, 9 only), §5.5 (Class, VD33), §5.8 (yaml::tree), §10 (unit layers, Properties), §15 (left to the builder), VG4, S14, S15, VD14, VD15, VD25, VD43, VD56, R4. Main spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md: §6.3 (run, pin_file), §6.9 (YAML scan as built), §12 (decisions up to D279), §14.1 (M-C close-out L1). The open-questions answers (docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md) and the owner notes (.superpowers/sdd/2026-11-12-variables/notes.md) add nothing V1a-specific beyond "one project pass per git repo". Main decided the following (backbrief A1–A7, Q1, Q2). BASE = M-R.T37 (7e01b2e). V1a is pure plumbing: no user-visible change, no README task. `--no-variables` (PT-C14) moves to V1d (D288). The legacy `run` stays as a test-support oracle through V1d (D287). VD15 cross-file concurrency is deferred to V1d (D286). `--debug` policy lines are checked only at `--concurrency 1`. A fresh Opus plan review comes before T1. Worktree: /home/pallon/projects/pin-ci-images/.worktrees/v1a (branch `v1a`). M-G is not built and not needed.
Invariants:
  - Cargo env for every verify: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. Nix env: `export XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache`. `B=$(git rev-list -1 --grep='^M-R.T37:' HEAD)` (BASE). `B1=$(git rev-list -1 --grep='^V1a.T1:' HEAD)` (the harness commit, D280).
  - Two commands per task. `check:` is **grep-only** (the router's check env has no cargo); it proves that the named tests and symbols exist. `verify:` is what the implementer runs before the commit, and its output is quoted in the commit body. Abbreviations:
    - V_CORE = `cargo test -p pin-core --all-features && cargo test -p pin-core --no-default-features && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`.
    - V_GL = `INSTA_UPDATE=no cargo test -p pin-gitlab-ci && cargo clippy -p pin-gitlab-ci --all-targets -- -D warnings`. V_HELM = the same for `pin-helm`.
    - V_TK = `INSTA_UPDATE=no cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo clippy -p pin-toolkit --all-targets -- -D warnings`. LEGS = V_TK plus `cargo test -p pin-toolkit --no-default-features --features gitlab-ci` and the same with `--features helm`.
    - BUILDS = `cargo build -p pin-toolkit && cargo build -p pin-toolkit --no-default-features && cargo build -p pin-toolkit --no-default-features --features gitlab-ci && cargo build -p pin-toolkit --no-default-features --features helm`. These are normal builds, so dev-dependency features are not unified. They are the only check that catches a library still calling the oracle `run` (§K R2).
    - DRIFT = `INSTA_UPDATE=no cargo test -p pin-toolkit --test drift`.
    - SNAP0 = `test -z "$(git diff --name-only --diff-filter=MD "$B1" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`. For T1 only, SNAPB is the same command with `"$B"`.
    - CARGO0 = `git diff --quiet "$B" -- Cargo.lock '*Cargo.toml'`.
    - SCAN0 = `test -z "$(git diff -U0 "$B" -- crates/pin-core/src/yaml.rs | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' | grep -vE '^\+(mod tree;|pub use tree::.*;|///.*|)$')"`. It means scan's code is untouched (D281).
    - GATE = `bash scripts/gate.sh`. NIX = `bash scripts/nix-check.sh`.
  - One commit per task, `git -c commit.gpgsign=false commit`, message `V1a.Tn: <summary>`.
  - Lanes (§B.3). Lane 0 (T0–T3) is serial and first, on `v1a`. Then three lanes run in parallel on disjoint files, each in its own worktree with a branch off `v1a` after T3:
    - Lane A (T4–T8, `yaml::tree`): `.worktrees/v1a-a`.
    - Lane B (T9–T13, origin behaviour): `.worktrees/v1a-b`.
    - Lane C (T14–T20, run_project): `.worktrees/v1a-c`.

    The Join (T21–T23) starts after the orchestrator merges `v1a-a`, `v1a-b` and `v1a-c` into `v1a`, runs GATE, and removes the lane worktrees and branches.
  - RED first. Add each new symbol as a stub that is free of `todo!()` (`String::new()`, `BTreeSet::new()`, `None`, `Err(String::new())`, `Ok(vec![])`, an empty `Report`) so that the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour that already exists, and its planted violation is its red. The commit body carries "red seen: <test>: <failure>" and "planted: <what> -> red seen". A refactor task carries before/after evidence instead: the same test names and counts pass before and after, plus DRIFT and SNAP0.
  - **Zero drift (VG4, S14).** V1a changes NO existing insta snapshot and NO existing test, except where a task names it with the reason. The only such case is `crates/pin-core/tests/run_routes.rs`, which gains one `#![cfg(feature = "test-support")]` line in T19. Every task from T3 on runs SNAP0. Every Lane C task and the Join run DRIFT. stdout, exit codes, written bytes and the default and `-v` stderr of every run are byte-identical to BASE. Only the order of `--debug` trace lines may follow the plugin passes (D289).
  - Tests write only under `$CARGO_MANIFEST_DIR/.tmp/` (`support::group`, `support::write`, and run_routes.rs's `scratch`), never /tmp. They use no sleeps and no network (wiremock fakes). Every toolkit run's env map sets `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` to scratch dirs. New pin-toolkit integration test files start with `#![cfg(all(feature = "gitlab-ci", feature = "helm"))]`.
  - Layering: `origin` is pure and ungated (no I/O, no feature cfg). `yaml::tree` lives under the `yaml` feature, as its parent does. pin-core never prints. No new crate dependency (CARGO0). No `unsafe`.
  - Size: each task estimates its production code lines (doc comments not counted), and no task exceeds 50.

## V1a: yaml::tree, origin types, run_project, zero drift (V §15.1 row 7) (≈ 420 production lines, ≈ 1300 test lines; 24 tasks T0–T23). (branch: v1a; depends: M-O, M-C, M-R)
Acceptance:
- S14 and VG4 hold as follows:
  - The 17 drift snapshots recorded at BASE (T1) stay byte-identical after the toolkit runs `run_project` (T18).
  - All existing snapshots stay unchanged (SNAP0).
  - `run_project` ≡ legacy `run` (Report and written bytes) over the gitlab-ci and helm corpora interleaved, in every mode (T19, T20).
- S15 holds: a second run of the toolkit over the pinned corpus edits nothing (T2, green before and after T18).
- `yaml::tree`:
  - Its value scalars equal `yaml::scan`'s, as whole `ScalarRef`s, over every fixture of both plugin crates (T8).
  - It keeps collection anchors, aliases, merge keys and `!reference` arguments (T5, T6).
  - `scan` is untouched (SCAN0, discovery_parity).
- `origin` carries the §5.2 types, with `Skip` and `ReasonClass` re-exported from `report` (VD56, D217). `Composed::{text, defs, tail, splice, class}` pass the §10 unit layer (T10–T13).
- `run_project` behaves as follows:
  - It reads every routed file once, before any pass (VD43).
  - It runs one pass per plugin, in first-route order.
  - It writes each file once.
  - It merges rows and errors back into route order.
  - It keeps the per-file errors (R4; exit_codes.rs green).
- The legacy `run` builds only under `test-support` (BUILDS green).
- Every §E planted violation was seen red.
- The plan review (T0), the checkpoint (T17) and the final review (T22) have no open finding.
- The main spec records D280–D290 and the V1a close-out. Its §14.1 M-C L1 pointer reads V1d (D288). V §15.1 row 7 is marked built.

### Lane 0 — plan review, drift baseline, core types (serial, first, on `v1a`)

- [ ] V1a.T0: PLAN REVIEW (review card, Opus read-only: `model: "anthropic/claude-opus-5-5"`): a fresh reviewer reads this plan against the V spec (§5.2, §5.4, §5.5, §5.8, §10, §15.1 row 7, VG4/S14/S15, VD14/15/25/43/56, R4) and the code inventory §A.2. It checks the following:
  - the zero-drift gate is sound (baseline before any production change; SNAP0 against B1; the interleaving guard; BUILDS);
  - every §E row has a check that can fail;
  - the lanes touch disjoint files;
  - the D280–D290 rationale;
  - nothing from V1b+ creeps in (§5.3 hooks, `ProjectFiles`, `Use::splice_end`, row keys, `--no-variables`).

  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/plan-review.md` (not committed). Findings become plan amendments (amend_plan) before T1.
  files: none · forbidden: any repository file · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/plan-review.md` · depends: —
- [ ] V1a.T1: drift harness recorded at BASE (VG4, S14; §G.1; D280, D289): before any production change, create `crates/pin-toolkit/tests/drift.rs`.
  - Corpus: the §G.1 composite corpus. It has two projects in one loose group folder, gitlab-ci and helm files interleaved in walk order, a parse-error file and an invalid-UTF-8 (read-error) file, plus a `clean` variant without the two error files.
  - `drift_over_composite_corpus`: runs every mode m ∈ {pin, `--update`, `--check`, `--dry-run`} × format {human, `--json`} × verbosity {default, `-v`} over fresh copies of both variants (`run_group` from the group root, fakes as in helm_values.rs `tune`). It records one insta snapshot per (m, format, verbosity), named `drift__{pin|update|check|dry-run}__{human|json}__{v0|v1}`. Each snapshot holds, per variant:
    - `exit: <code>`;
    - redacted stdout;
    - redacted stderr;
    - one `<rel>: unchanged` or `<rel>: changed` line per corpus file in sorted order, each changed file followed by `common::visible(<new text>)`.
  - `drift_debug_policy_lines`: one run with `--debug --concurrency 1` (pin, human, full variant). It snapshots `drift__debug_policy` = the stderr lines that start with `pin-toolkit: debug: policy `, sorted (D289).
  - `plugins_interleave` (guard): the `--json` rows of the full variant pin run, taken in order, contain plugin ids a, b, a (a ≠ b). Without this, a lost route-order merge would go unseen.
  - `corpus_resolves` (guard): across the clean variant's pin and `--update` JSON runs there is at least one `pinned` and one `updated` row for each plugin id. This proves the fakes really resolve the corpus (§G.1).
  - Redaction: `common::redact` (ports), and the group root replaced by `[ROOT]`. If a stderr line carries a duration or another run-varying value, a redaction replaces it, and the commit body lists it.

  Accept with `INSTA_UPDATE=always` once, then run the test twice more with `INSTA_UPDATE=no`: both runs green (no flake). RED: the new snapshots are the baseline (pending until accepted). Planted:
  - `routes.reverse()` before `run(&routes, …)` in pin-toolkit lib.rs → `drift__pin__*` red (row order) and `plugins_interleave` unchanged-green → revert;
  - `pin_file` writes under `--dry-run` (drop `!o.dry_run`) → `drift__dry-run__*` red (files section) → revert.

  Size ≈ 0 (test ≈ 220).
  files: crates/pin-toolkit/tests/drift.rs, crates/pin-toolkit/tests/snapshots/drift__*.snap (17 new) · forbidden: any file under crates/*/src, any existing test or snapshot · verify: DRIFT (three times, see above) && V_TK && SNAPB && CARGO0 · check: `grep -q 'async fn drift_over_composite_corpus' crates/pin-toolkit/tests/drift.rs && grep -q 'async fn drift_debug_policy_lines' crates/pin-toolkit/tests/drift.rs && grep -q 'fn plugins_interleave' crates/pin-toolkit/tests/drift.rs && grep -q 'fn corpus_resolves' crates/pin-toolkit/tests/drift.rs && test "$(ls crates/pin-toolkit/tests/snapshots | grep -c '^drift__')" -eq 17` · depends: T0
- [ ] V1a.T2: S15 fixpoint (S15; §D.4): in drift.rs, add `second_run_is_a_fixpoint`. For each of pin and `--update`, take the `clean` variant:
  1. Run 1 `--json`.
  2. Run 2, the same flags, on the same copy.

  Assertions:
  - every corpus file's bytes after run 2 equal those after run 1;
  - no row of run 2 has status `pinned` or `updated`;
  - ∀ row r₂ of run 2: `r₂.status ∈ {ok, skipped}`, or `r₂.status = unresolved` and run 1 has the same `(file, line, reference)` unresolved (§L L5).

  Guard (green at RED, at BASE). Planted: between run 1 and run 2, write one pinned file's original text back (a non-idempotent writer) → red → revert. Size ≈ 0 (test ≈ 60).
  files: crates/pin-toolkit/tests/drift.rs · forbidden: crates/*/src, snapshots · verify: DRIFT && V_TK && SNAP0 && CARGO0 · check: `grep -q 'async fn second_run_is_a_fixpoint' crates/pin-toolkit/tests/drift.rs` · depends: T1
- [ ] V1a.T3: origin core types (§5.2; §F.1; D283): new `crates/pin-core/src/origin.rs`, with no feature cfg and the module doc of §F.1.
  - `pub use crate::report::{ReasonClass, Skip};`.
  - `FileId(pub u32)`, `Site`, `DefId(pub u32)`, `Definition`, `Part`, `Composed` (`Default`) and `Leaf<'a>`, exactly as in §F.1.
  - `pub mod origin;` in lib.rs (alphabetical, after `oci`).

  RED (unit, origin.rs `mod tests`):
  - `origin_types_build`: builds a `Composed` with all three `Part` kinds and a `Definition` whose `frozen` is `Some(Skip::new(ReasonClass::…, "x"))`.
  - `skip_is_the_report_type`: `let s: crate::report::Skip = origin::Skip::new(…)`.

  Planted: define a local `pub struct Skip` in origin.rs instead of the re-export → `skip_is_the_report_type` fails to compile → revert. Size ≈ 35.
  files: crates/pin-core/src/origin.rs (new), crates/pin-core/src/lib.rs · forbidden: report.rs, run.rs, yaml.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q '^pub mod origin;' crates/pin-core/src/lib.rs && grep -q 'pub struct FileId(pub u32)' crates/pin-core/src/origin.rs && grep -q 'pub enum Part' crates/pin-core/src/origin.rs && grep -q 'pub use crate::report::{ReasonClass, Skip};' crates/pin-core/src/origin.rs && ! grep -q 'cfg(feature' crates/pin-core/src/origin.rs` · depends: T2

### Lane A — `yaml::tree` (`.worktrees/v1a-a`; ∥ B, C)

- [ ] V1a.T4: tree of maps, sequences, scalars, documents (§5.8; §F.2; D281, D282): add `mod tree;` and `pub use tree::{Doc, Entry, Key, Tree, Word, tree};` to yaml.rs (the only lines SCAN0 allows). New `crates/pin-core/src/yaml/tree.rs` with the §F.2 types and `pub fn tree(text: &str) -> Result<Vec<Doc>, ScanError>`. The algorithm is §F.2:
  - it gets scan's final source (`bare_cr`, `parse(text, text.to_string(), &lines, &[], &mut RETRY_BUDGET)`);
  - a second parser pass feeds every event first to an embedded scan `Walker`, then to the tree builder;
  - value scalars are the walker's `ScalarRef` clones;
  - keys get `Key { text: Some(value), span }` via `Walker::bytes` + `token_span`;
  - `Map.id` / `Seq.id` = the walker's frame id.

  This task covers maps, sequences, scalars and documents only. Anchors, aliases, tags and complex keys arrive in T5 and T6: until then, a `Tagged` value attaches as `Tagged { tag, args: vec![] }` and a complex key returns `Err` (internal). RED (unit, tree.rs `mod tests`):
  - `tree_maps_keys_in_order`: `a: 1\nb: [x, y]\n` → one doc. Its root is a `Map` with keys `a` (span 0..1) and `b` (5..6). `b` is a `Seq` of two scalars.
  - `tree_value_scalars_are_scans`: for 4 texts (block, flow, quoted keys, CRLF), `scalars(tree)` == the `Node::Scalar`s of `scan(t, ScanOpts::default())`.
  - `tree_documents`: `a: 1\n---\nb: 2\n` → docs with `index` 0, 1.
  - `tree_quoted_key_span`: `"k": v` → key text `k`, span 0..3.
  - `tree_empty_value`: `k:\n` → `Scalar` with the empty span scan reports.

  Stub: `Ok(vec![])`. Planted: key span `s + 1..e` → `tree_maps_keys_in_order` red. Size ≈ 50.
  files: crates/pin-core/src/yaml.rs (two lines), crates/pin-core/src/yaml/tree.rs (new) · forbidden: any other line of yaml.rs, origin.rs, run.rs · verify: V_CORE && SCAN0 && `cargo test -p pin-gitlab-ci --test discovery_parity` && SNAP0 && CARGO0 · check: `grep -q '^mod tree;' crates/pin-core/src/yaml.rs && grep -q 'pub fn tree(text: &str) -> Result<Vec<Doc>, ScanError>' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_maps_keys_in_order' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_value_scalars_are_scans' crates/pin-core/src/yaml/tree.rs` · depends: T3
- [ ] V1a.T5: collection anchors, aliases, merge keys (§5.8, VD25; §F.2; D282):
  - `Map`/`Seq` carry `anchor` (the parser's anchor id, as `ScalarRef::anchor`).
  - An alias value is `Tree::Alias { id, span }`, with the span taken from the walker's `Node::Alias`.
  - Merge keys stay as written: an `Entry` whose key text is `<<` (`Entry::is_merge`), with value `Alias` or `Seq` of `Alias`.
  - `Tree::aliases()` returns them in pre-order.

  RED (unit):
  - `tree_collection_anchor_and_alias`: `base: &b {x: 1}\njob: *b\n` → `Map { anchor: Some(i) }` and `Alias { id: i, span: 21..23 }`.
  - `tree_merge_keys_kept`: `<<: *a` and `<<: [*a, *b]` → `is_merge()`, values `Alias` and `Seq[Alias, Alias]`.
  - `tree_scalar_anchor_matches_alias`: `a: &x v\nb: *x\n` → the scalar's `anchor` == the alias `id`.
  - `tree_alias_content_keeps_anchor_sites` (VD25): the anchored map's scalars keep their own spans. Nothing is copied to the alias.

  Stub: `anchor: None`, alias skipped. Planted: `anchor: None` → `tree_collection_anchor_and_alias` red; alias not attached → `tree_merge_keys_kept` red. Size ≈ 20.
  files: crates/pin-core/src/yaml/tree.rs · forbidden: yaml.rs · verify: V_CORE && SCAN0 && SNAP0 && CARGO0 · check: `grep -q 'fn tree_collection_anchor_and_alias' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_merge_keys_kept' crates/pin-core/src/yaml/tree.rs && grep -q 'pub fn is_merge(&self) -> bool' crates/pin-core/src/yaml/tree.rs` · depends: T4
- [ ] V1a.T6: local tags, `!reference` arguments, complex keys (§5.8; §F.2; D282): the builder's `Hidden` state covers subtrees that scan skips.
  - A local-tagged (opaque) collection becomes `Tree::Tagged { tag, args }`. `args` holds the depth-1 scalars of the tagged node as `Word { value, span, style }` (span via `bytes` + `token_span`); deeper levels are ignored.
  - A local-tagged scalar becomes `Tagged { tag, args: [itself] }`.
  - Core tags stay transparent (scan's rule).
  - A complex key (a collection or alias at key position) becomes `Key { text: None, span: start..start }`. Its value is attached normally, and that value is scan's scalar.

  RED (unit):
  - `tree_reference_args`: `s: !reference [.setup, script]\n` → `Tagged { tag: "!reference", args: [".setup" @ 15..21, "script" @ 23..29] }`.
  - `tree_tagged_scalar`: `x: !custom v` → `Tagged`, args `[v]`.
  - `tree_core_tag_transparent`: `x: !!str 1` → `Scalar`.
  - `tree_complex_key`: `? [a]\n: v\n` → `Key { text: None }`, value == scan's scalar.
  - `tree_hidden_subtrees_keep_alignment`: a document with a complex key and a `!reference` before ordinary entries → `scalars(tree)` == scan's scalars.

  Stub: `args: vec![]`, complex key `Err`. Planted: args not collected → `tree_reference_args` red; the depth counter not decremented → `tree_hidden_subtrees_keep_alignment` red. Size ≈ 35.
  files: crates/pin-core/src/yaml/tree.rs · forbidden: yaml.rs · verify: V_CORE && SCAN0 && SNAP0 && CARGO0 · check: `grep -q 'fn tree_reference_args' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_complex_key' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_hidden_subtrees_keep_alignment' crates/pin-core/src/yaml/tree.rs` · depends: T5
- [ ] V1a.T7: tree errors equal scan's (§5.8; D281): guard (green at RED). In `tree_errors_match_scan`, a table of texts is checked so that `tree(t).err() == scan(t, ScanOpts::default()).err()`. The table: invalid YAML (`a: [\n`), a bare CR, tab indentation, and an empty text (Ok, zero or one empty doc, the same `is_ok`). The test `tree_tab_after_colon_retried` checks that `k:\tv\n` is Ok, with the scalar span equal to scan's. Planted: `tree` parses `text` instead of scan's final source → `tree_tab_after_colon_retried` red. Size ≈ 5.
  files: crates/pin-core/src/yaml/tree.rs · forbidden: yaml.rs · verify: V_CORE && SCAN0 && SNAP0 && CARGO0 · check: `grep -q 'fn tree_errors_match_scan' crates/pin-core/src/yaml/tree.rs && grep -q 'fn tree_tab_after_colon_retried' crates/pin-core/src/yaml/tree.rs` · depends: T6
- [ ] V1a.T8: tree ≡ scan over both corpora (§10 "spans equal scan's for every scalar"; §E P-tree): new `crates/pin-gitlab-ci/tests/tree_parity.rs` and `crates/pin-helm/tests/tree_parity.rs`, each with `tree_matches_scan_over_fixtures`. For every file in the crate's `tests/fixtures/` (gitlab-ci also: every YAML text named by `tests/parity/`), with `s = scan(t, ScanOpts::default())`:
  - `s` is `Err(e)` ⇒ `tree(t) == Err(e)`;
  - `s` is `Ok(n)` ⇒ `tree(t)` is Ok, and:
    - `scalars(docs) == [r | Node::Scalar(r) ∈ n]` (whole `ScalarRef`, pre-order);
    - `aliases(docs) == [(id, span) | Node::Alias ∈ n]`;
    - every `Map.id`/`Seq.id` that is the `parent` of a scalar exists in the tree;
    - every key whose token is plain satisfies `&t[span] == text`.

  The test also asserts a fixture count of at least 20 (gitlab-ci) and at least 8 (helm). An empty directory would otherwise pass. Planted: the builder attaches the walker's previous node instead of the new one → red in both; the fixture dir path misspelt → count assert red. Size ≈ 0 (test ≈ 70).
  files: crates/pin-gitlab-ci/tests/tree_parity.rs (new), crates/pin-helm/tests/tree_parity.rs (new) · forbidden: crates/*/src · verify: V_GL && V_HELM && V_CORE && SNAP0 && CARGO0 · check: `grep -q 'fn tree_matches_scan_over_fixtures' crates/pin-gitlab-ci/tests/tree_parity.rs && grep -q 'fn tree_matches_scan_over_fixtures' crates/pin-helm/tests/tree_parity.rs` · depends: T7

### Lane B — origin behaviour (`.worktrees/v1a-b`; ∥ A, C)

- [ ] V1a.T9: the remaining §5.2 types (§F.1; D283): in origin.rs, add `Use<T>`, `Failed`, `Class`, `Occurrence`, `Project<T>` (manual `impl<T> Default`), `Plan` and `TextEdit`, exactly as in §F.1. RED (unit): `project_holds_uses` builds a `Project<u8>` with one def, one `Use` whose `value` is `Err(Failed { reason: Skip::new(…), defs, as_seen: None })`, one occurrence and one claimed `(FileId(0), 3)`, then asserts the fields. Planted: `claimed: Vec<…>` → fails to compile → revert. Size ≈ 35.
  files: crates/pin-core/src/origin.rs · forbidden: lib.rs, report.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q 'pub struct Use<T>' crates/pin-core/src/origin.rs && grep -q 'pub struct Project<T>' crates/pin-core/src/origin.rs && grep -q 'pub enum Class' crates/pin-core/src/origin.rs && grep -q 'pub struct TextEdit' crates/pin-core/src/origin.rs` · depends: T3
- [ ] V1a.T10: `Composed::text` and `defs` (§5.2, §10 origin unit layer; §F.1): `text()` concatenates the leaves (Literal `text`, Computed `value`, Var recursively). `defs()` is the transitive set of `Var` defs. The private `placed()` (§F.1) lands here and is reused by T11–T13. RED (unit):
  - `text_concatenates_leaves`: `[Lit "reg/", Var A [Var B [Lit "x"], Lit ":1"], Computed{v: "Z"}]` → `"reg/x:1Z"`.
  - `defs_are_transitive`: `{A, B}`.
  - `empty_composed`: `""`, `∅`.

  Stub: `String::new()`, `BTreeSet::new()`. Planted: `defs` without recursion → `defs_are_transitive` red. Size ≈ 25.
  files: crates/pin-core/src/origin.rs · forbidden: other files · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q 'pub fn text(&self) -> String' crates/pin-core/src/origin.rs && grep -q 'pub fn defs(&self) -> BTreeSet<DefId>' crates/pin-core/src/origin.rs && grep -q 'fn defs_are_transitive' crates/pin-core/src/origin.rs` · depends: T9
- [ ] V1a.T11: `Composed::tail` (§5.2; §F.1): `tail()` returns the last non-empty leaf, with `via` = the defs it is read through, outermost first. It returns `None` when `text()` is empty. RED (unit):
  - `tail_reads_through_defs`: `[Var A [Var B [Lit "x"]]]` → `Leaf::Literal { text: "x", via: [A, B] }`.
  - `tail_skips_empty_leaves`: `[Lit "a", Var C [Lit ""]]` → `Lit "a"`, via `[]`.
  - `tail_of_empty_is_none`.
  - `tail_computed`: `[Lit "r:", Computed "SHA"]` → `Leaf::Computed`.

  Stub: `None`. Planted: via innermost-first → `tail_reads_through_defs` red. Size ≈ 10.
  files: crates/pin-core/src/origin.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q "pub fn tail(&self) -> Option<Leaf<'_>>" crates/pin-core/src/origin.rs && grep -q 'fn tail_reads_through_defs' crates/pin-core/src/origin.rs` · depends: T10
- [ ] V1a.T12: `Composed::splice` (§5.2, §10: insertion at end, inside one leaf, refusal across leaves, non-verbatim refusal; §F.1; §E P-splice): `splice(range, with: &str) -> Result<(FileId, Splice), String>`.
  - Ranges index `text()`.
  - An insertion `k..k` belongs to the non-empty leaf that ends at k, else to the one with `start ≤ k < end`.
  - A non-empty range must lie inside one leaf, else `Err(CROSSES)`.
  - A `Computed` leaf gives `Err(COMPUTED)`.
  - A `Literal` leaf with `verbatim: None` gives `Err(NOT_VERBATIM)`.
  - A range outside `0..=len` gives `Err(OUTSIDE)`.
  - Otherwise `byte = verbatim.start + leaf.range.start + (r.start − leaf_start)` and the result is `Ok((at.file, Splice::replace(byte, byte + r.len(), with)))`.

  RED (unit, with the §G.3 file text and sites):
  - `splice_insertion_at_end_is_tail`;
  - `splice_inside_one_leaf`;
  - `splice_refuses_across_leaves`;
  - `splice_refuses_not_verbatim`;
  - `splice_refuses_computed`;
  - `splice_boundary_belongs_to_ending_leaf` (k = end of leaf 1 = start of leaf 2 → leaf 1's file and byte);
  - `splice_property_over_offsets`: ∀ k ∈ 0..=len, ∀ non-empty r inside a verbatim leaf: applying the splice (`edit::apply`) to the site's file text, then reading that leaf's bytes, gives the leaf text with r replaced.

  Stub: `Err(String::new())`. Planted:
  - the boundary insertion goes to the starting leaf → `splice_boundary_belongs_to_ending_leaf` red;
  - `leaf.range.start` omitted → `splice_property_over_offsets` red.

  Size ≈ 40.
  files: crates/pin-core/src/origin.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q 'pub fn splice(&self, range: Range<usize>, with: &str) -> Result<(FileId, Splice), String>' crates/pin-core/src/origin.rs && grep -q 'fn splice_boundary_belongs_to_ending_leaf' crates/pin-core/src/origin.rs && grep -q 'fn splice_property_over_offsets' crates/pin-core/src/origin.rs` · depends: T11
- [ ] V1a.T13: `Composed::class` (§5.5 VD33; §F.1): `class() -> Option<Class>`. It returns `None` without a tail. It returns `Literal` when the tail's `via` is empty, and also for a top-level `Computed` tail. Otherwise D is the innermost def of `via`; the result is `Variable` when the text range of D's enclosing `Var` (from `placed`) has the length of `text()`, else `VariablePart`. RED (unit, the VD33 examples):
  - `class_literal`: `$REG/app:1.2`.
  - `class_variable`: `image: $GO_IMAGE`.
  - `class_variable_through_composition`: `IMG: "$REG/app:1.2"` read by `$IMG`.
  - `class_variable_chain`: `A: $B`, `B: reg/x:1`.
  - `class_variable_part`: `reg/x:$TAG`.
  - `class_none_when_empty`.

  Stub: `None`. Planted: the outermost def used instead of the innermost → `class_variable_part` red. Size ≈ 15.
  files: crates/pin-core/src/origin.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q 'pub fn class(&self) -> Option<Class>' crates/pin-core/src/origin.rs && grep -q 'fn class_variable_part' crates/pin-core/src/origin.rs && grep -q 'fn class_variable_chain' crates/pin-core/src/origin.rs` · depends: T12

### Lane C — run_project (`.worktrees/v1a-c`; ∥ A, B)

- [ ] V1a.T14: split `pin_file` (refactor; §F.3; D290): in run.rs, extract three private functions. `pin_file` becomes `read_text` → `plan_file` → `finish_file` and keeps its signature and doc. The code moves verbatim; no logic changes.
  - `read_text(path: &Path) -> Result<String, FileError>` (the `Read` error).
  - `async fn plan_file(p, ctx, path, display, text, sel, o) -> Result<Vec<Finding>, FileError>`: `plan_shown` → `Parse`, sort by line, clear non-pinned/updated edits, `mark_invalid`, `mark_overlaps`, the `debug_assert`.
  - `fn finish_file(p, path, display, text, findings, o) -> Result<Vec<Row>, FileError>`: `ordered_splices`, the write unless dry-run/check/no splices → `Write`, rows.

  No new test. Before/after evidence: the counts from `cargo test -p pin-core --all-features --test run_pin_file --test skip_sites --test run_routes`, V_GL and V_HELM, identical, plus DRIFT and SNAP0. Planted: `finish_file` writes under dry-run → DRIFT `drift__dry-run__*` red → revert. Size ≈ 15 (moved ≈ 60).
  files: crates/pin-core/src/run.rs · forbidden: plugin.rs, report.rs, tests · verify: V_CORE && V_GL && V_HELM && DRIFT && SNAP0 && CARGO0 · check: `grep -q 'fn read_text(path: &Path) -> Result<String, FileError>' crates/pin-core/src/run.rs && grep -q 'async fn plan_file(' crates/pin-core/src/run.rs && grep -q 'fn finish_file(' crates/pin-core/src/run.rs` · depends: T3
- [ ] V1a.T15: `run_project`, route-order rows and per-file errors (§5.4 steps 1, 8, 9, R4; §F.3; D284, D285): add `pub async fn run_project(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions) -> Report` with the §F.3 algorithm:
  - it reads every route into a `RunFile { id: FileId, text }` table first;
  - it runs the passes;
  - it puts results in per-route slots;
  - it merges rows and errors into route order;
  - it calls `Report::assemble(rows, &ran, errors)`.

  New `crates/pin-core/tests/run_project.rs` uses run_routes.rs's `Fake`, `ctx`, `opts` and `scratch` (copied; scratch prefix `.tmp/run-project-…`) plus a second fake id `fb`. RED:
  - `project_continues_after_file_error`, `project_parse_error_has_line`, `project_rows_use_display_path` and `project_collects_follow_ups`: run_routes.rs's four tests restated for `run_project`.
  - `project_rows_in_route_order`: routes `[fa:x, fb:y, fa:z]` → row files `[x, y, z]`.
  - `project_errors_in_route_order`: a read error on x and a parse error on z → `errors` `[x, z]`, each under its plugin.
  - `project_write_error_replaces_rows` (`#[cfg(unix)]`): y made 0o444 and a pinned finding → y has no rows, one `Write` entry, and x's and z's rows are kept. The test returns early when the write unexpectedly succeeds (root).
  - `project_without_routes`: an empty report.

  Stub: `Report::assemble(vec![], &[], vec![])`. Planted:
  - no re-merge (rows pushed in pass order) → `project_rows_in_route_order` red;
  - the errors of the second pass dropped → `project_errors_in_route_order` red.

  Size ≈ 40.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/run_project.rs (new) · forbidden: run_routes.rs, lib.rs of pin-toolkit · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q "pub async fn run_project(routes: &\[Route<'_>\], ctx: &Ctx, o: RunOptions) -> Report" crates/pin-core/src/run.rs && grep -q 'async fn project_rows_in_route_order' crates/pin-core/tests/run_project.rs && grep -q 'async fn project_write_error_replaces_rows' crates/pin-core/tests/run_project.rs` · depends: T14
- [ ] V1a.T16: plugin passes, one read, write after the pass (§5.4 steps 1, 5, 8, VD43; §D.3; D285, D286): T15's algorithm already has this shape. This task pins the shape with tests (guards where T15 is already right; any gap is fixed here). The fakes log `(plugin id, display)` on each `resolve` into a shared `Mutex<Vec<String>>`. RED (run_project.rs):
  - `passes_group_by_plugin`: routes `[fa:x, fb:y, fa:z]` → resolve log `[fa:x, fa:z, fb:y]`.
  - `reads_before_any_resolution` (VD43): fa's resolve of x overwrites y's path with `nothing\n`. y's plugin fb scans one target per `image:` line, so y still gets its 1 row, and y's final bytes = the original text with fb's edit.
  - `writes_after_the_pass_plans`: fa's resolve of z records whether x's bytes on disk are still the original → `true`.
  - `concurrency_stays_per_file` (D286): fa with two files of two targets each and `concurrency: 2`. Each resolve logs enter/exit around one `tokio::task::yield_now().await`. The two targets of one file may overlap; no resolve of the second file enters before the first file's last exit.

  Planted:
  - passes in route order → `passes_group_by_plugin` red;
  - a lazy read inside the pass → `reads_before_any_resolution` red;
  - `finish_file` right after each `plan_file` → `writes_after_the_pass_plans` red.

  Size ≈ 10.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/run_project.rs · forbidden: run_routes.rs · verify: V_CORE && SNAP0 && CARGO0 · check: `grep -q 'async fn passes_group_by_plugin' crates/pin-core/tests/run_project.rs && grep -q 'async fn reads_before_any_resolution' crates/pin-core/tests/run_project.rs && grep -q 'async fn writes_after_the_pass_plans' crates/pin-core/tests/run_project.rs` · depends: T15
- [ ] V1a.T17: CHECKPOINT (review card; Sonnet high or Opus): a review of `git diff "$B1"..HEAD -- crates/pin-core/src/run.rs crates/pin-core/tests/run_project.rs` (T14–T16), before `run_project` goes live. It checks:
  - the §5.4 step mapping and D284–D286, D290;
  - that T14 moved code verbatim (no reordered statement in `plan_file`/`finish_file`);
  - that `run_project` keeps R4 (every error per file, under its plugin);
  - that no V1b+ hook leaked in;
  - the zero-drift argument of §D.2 (what can and cannot change order).

  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/checkpoint-review.md` (not committed). Findings become fix tasks before T18.
  files: none · verify: — · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/checkpoint-review.md` · depends: T16
- [ ] V1a.T18: the toolkit runs `run_project` (refactor; §5.4, VG4; D284): in pin-toolkit lib.rs, the import at l.31 takes `run_project` instead of `run`, and l.440 becomes `let r = run_project(&routes, &ctx, options).await;`. The P §5.9 project loop, `set_project`, `take_trust_lines`, `reported` and `record_file_errors` stay. No new test: the evidence is DRIFT unchanged (all 17 snapshots) and SNAP0, with the before/after test counts of V_TK and LEGS identical. Planted:
  - `run_project` without the route-order merge → DRIFT `drift__pin__json__v0` red and `plugins_interleave` red → revert;
  - `finish_file` skipped for the last file of a pass → DRIFT red → revert.

  Size ≈ 2.
  files: crates/pin-toolkit/src/lib.rs · forbidden: crates/pin-core, tests · verify: DRIFT && LEGS && BUILDS && SNAP0 && CARGO0 · check: `grep -q 'run_project(&routes, &ctx, options).await' crates/pin-toolkit/src/lib.rs && ! grep -q ' run(&routes' crates/pin-toolkit/src/lib.rs` · depends: T17
- [ ] V1a.T19: legacy `run` becomes the test-support oracle (main Q2; D287): in run.rs, `run` gets `#[doc(hidden)]` and `#[cfg(any(test, feature = "test-support"))]`, and its doc says "legacy per-route driver; the differential oracle of `run_project` (D287); deleted at V1d close-out". `crates/pin-core/tests/run_routes.rs` gains `#![cfg(feature = "test-support")]` after its doc block. This is the one named change to an existing test: without the attribute, its `use … run` breaks `--no-default-features`. Its four tests are otherwise unchanged. In run_project.rs, add `#[cfg(feature = "test-support")] mod oracle` with `project_matches_legacy_run`. It covers a table of route lists over fa/fb:
  - pinned and updated findings;
  - a read error;
  - a parse error;
  - an overlap;
  - an invalid edit;
  - interleaved and grouped orders.

  Each route list runs under the options {write, dry_run, check}, on twin scratch dirs, and the test asserts `run_project(..) == run(..)` (the whole `Report`) and equal bytes per file. Planted:
  - `use pin_core::run::run` re-added to pin-toolkit lib.rs → `cargo build -p pin-toolkit` red with E0432, while `cargo test -p pin-toolkit` still compiles (the R2 trap) → revert;
  - `run_project` files errors under `ran[0]` → `project_matches_legacy_run` red.

  Size ≈ 4.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/run_routes.rs (one line), crates/pin-core/tests/run_project.rs · forbidden: pin-toolkit src · verify: V_CORE && BUILDS && LEGS && DRIFT && SNAP0 && CARGO0 · check: `grep -B4 'pub async fn run(routes' crates/pin-core/src/run.rs | grep -q 'cfg(any(test, feature = "test-support"))' && grep -q '#!\[cfg(feature = "test-support")\]' crates/pin-core/tests/run_routes.rs && grep -q 'fn project_matches_legacy_run' crates/pin-core/tests/run_project.rs` · depends: T18
- [ ] V1a.T20: `run_project` ≡ `run` over the real corpora (VG4 property; §E P-VG4; §G.2): new `crates/pin-toolkit/tests/run_project_parity.rs` with `run_project_matches_run_over_corpora`.
  - Routes: GitlabCi over all 21 gitlab-ci fixtures and Helm over pin-helm `maps.yaml` and `strings.yaml`, plus `broken.gitlab-ci.yml` (`a: [\n`) and `bad.gitlab-ci.yml` (`image: \xff\n`). They are interleaved by sorted display name (§G.2), each with `Selection` = `KindSet::defaults(p.kinds()).into()`.
  - Ctx: `Ctx::new(UpdatePolicy { enabled, ..for_tests() }, now, env)`. `env` is a `ResolverEnv::default()` tuned by `support::fakes(registry, gitlab)` plus helm_values.rs's `quay.io` base URL, and `now` is captured once. A fresh Ctx is built per run.
  - Runs: for `enabled ∈ {false, true}` × {write, dry_run, check}, `run` on copy A and `run_project` on copy B.
  - Assertions: `Report` equality, and bytes equal per file.

  It also asserts that the rows contain both plugin ids, and that at least one row is pinned and one updated across the modes (the fakes really resolved). Planted:
  - `run_project` skips `finish_file` when a pass has more than one file → bytes red;
  - the pass order reversed without the merge → `Report` red.

  Size ≈ 0 (test ≈ 120).
  files: crates/pin-toolkit/tests/run_project_parity.rs (new) · forbidden: crates/*/src · verify: V_TK && SNAP0 && CARGO0 · check: `grep -q 'async fn run_project_matches_run_over_corpora' crates/pin-toolkit/tests/run_project_parity.rs && grep -q 'run_project(' crates/pin-toolkit/tests/run_project_parity.rs` · depends: T19

### Join — acceptance, final review, close-out (after merging v1a-a, v1a-b, v1a-c; GATE)

- [ ] V1a.T21: acceptance sweep (§E): on merged `v1a`, run GATE, NIX, BUILDS, LEGS, V_GL, V_HELM, DRIFT, SNAP0, SCAN0 and CARGO0. Re-plant every §E planted violation once at HEAD, see each red, and revert. Write a log with one line per row, `E<n>: <plant> -> red seen (<test>)`, to `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/acceptance.md` (not committed). Commit `--allow-empty` with the summary. Size 0.
  files: none · verify: the list above · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/acceptance.md` · depends: T8, T13, T20
- [ ] V1a.T22: FINAL REVIEW (review card, Opus: `model: "anthropic/claude-opus-5-5"`): a whole-milestone review of `git diff "$B"..HEAD` against §A–§M and the checkpoint's findings. It checks:
  - scenario coverage §E (each check exists and failed on its plant, per acceptance.md);
  - the zero-drift evidence (17 drift snapshots byte-identical to B1, SNAP0, parity tests);
  - SCAN0 and that scan's behaviour is untouched;
  - `origin` is pure and ungated, and its types match V §5.2 to the field;
  - the tree API covers §5.8 (anchors, aliases, merges, `!reference` args, VD25 sites);
  - `run_project` against §5.4 steps 1, 2, 5, 8, 9 and D284–D290;
  - `run` is unreachable outside test-support (BUILDS);
  - no V1b+ scope (no §5.3 hooks, no `ProjectFiles`, no `--no-variables`, no row keys);
  - no README change is needed.

  Output: `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/final-review.md` (not committed). Findings become fix tasks before T23.
  files: none · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-26-v1a/final-review.md` · depends: T21
- [ ] V1a.T23: spec close-out (§C; main Q1, Q2): main spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md:
  - The header Status line gains "V1a built (branch `v1a`, D280–D290; plan `docs/plans/v1a-tree-origins.md`)".
  - §12 gains rows D280–D290 from §C (columns as D279).
  - §14.1 gains a "**V1a close-out** (T23; D280–D290; plan; reviews plan-review.md, checkpoint-review.md, final-review.md)" entry with these carry-overs:
    - legacy `run` and `run_routes.rs` to be deleted at V1d close-out (D287);
    - VD15 pass-wide concurrency → V1d (D286);
    - `--debug` trace order follows the passes (D289);
    - `yaml::tree` has no template masking (D282, §L L3);
    - the accepted residuals of §J.
  - The M-C close-out line `L1 (plan §M): \`--no-variables\` (PT-C14) → V1a.` becomes `… (PT-C14) → V1d (D288).`
  - V §15.1 row 7 gains "**Built** (branch `v1a`, D280–D290)". V §16 (main-spec §6 amendments) stays V1g's.

  Size 0 (docs).
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md · forbidden: code · verify: GATE · check: `grep -q '^| D290 ' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q 'V1a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -q '(PT-C14) → V1d' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && grep -E '^\| 7 \| V1a \|' docs/superpowers/specs/2026-11-12-variable-resolution-design.md | grep -q 'Built'` · depends: T22

## Design notes (not router tasks; read first)

### A. Motivation

#### A.1 Requirement

V1a lays the foundation every later variable milestone stands on, and changes nothing a user sees. It has three parts:

- `yaml::tree`: a span-preserving tree of each YAML document (maps with keys in order, sequences, scalars, collection anchors and aliases, merge keys, `!reference` arguments), built from the same parser events as `yaml::scan` so that every value scalar is exactly scan's.
- `pin_core::origin`: the pure data model of where a value's bytes come from (`Site`, `Part`, `Composed`, `Use`, `Definition`, …), plus the four operations V §10 tests (`text`, `defs`, `tail`, `splice`) and the VD33 class.
- `run_project`: the run driver reshaped to read each file once and do one pass per plugin, so that V1d can later add project-wide grouping.

"Zero drift" (V §15.1 intro, r4 M2) makes the refactor safe: for every existing input, the output (rows, edits, exit codes) is byte-identical to the output of the commit V1a starts from (VG4, S14), and a second run edits nothing (S15).

#### A.2 Inventory at BASE (7e01b2e) — read these first

| Piece | Where | Use in V1a |
|---|---|---|
| `scan`, `ScanOpts`, `Node`, `ScalarRef` (derives `PartialEq, Eq, Clone`), `PathSeg`, `Style` | crates/pin-core/src/yaml.rs l.24–110, l.950 | `tree` returns `ScalarRef` clones; parity oracle |
| private `Walker` (fields l.353; `bytes` l.374, `scalar` l.571, `collection` l.523, `event` l.640), `Frame` (+ `id()`), `token_span` l.190, `skip_props` l.173, `opaque_tag` l.252, `bare_cr` l.771, `parse` l.980 (returns `(nodes, final src)`), `RETRY_BUDGET` l.957, `walk` l.717 | yaml.rs | `tree.rs` is a child module and uses them unchanged (D281) |
| `saphyr_parser::Event` (derives `Clone`), `Parser::new_from_str` | saphyr-parser 0.3.3 | the second pass |
| `Skip { class, text }` + `Skip::new`, `ReasonClass` | crates/pin-core/src/report.rs l.350, l.419 | re-exported by `origin` (VD56, D217) |
| `Splice { start, end, text }`, `Splice::replace`, `apply`, `coalesce_comments` | crates/pin-core/src/edit.rs | `Composed::splice` returns a `Splice`; tests apply it |
| `RunOptions` l.1411, `FileError` l.1420 + `entry` l.1459, `Route` l.1474, `run` l.1485, `pin_file` l.1517, `ordered_splices` l.1590, `mark_overlaps` l.1618, `mark_invalid` l.1644 | crates/pin-core/src/run.rs | split (T14); `run_project` (T15); `run` → oracle (T19) |
| `DynPlugin::plan_shown` l.357, the blanket impl l.386 (per-file Semaphore) | crates/pin-core/src/plugin.rs | called unchanged per file (D285, D290) |
| `Report::assemble(rows, &ran, errors)` l.178; `Report: PartialEq` | crates/pin-core/src/report.rs | `run_project`'s result; parity `assert_eq!` |
| `run_mode`, the project loop l.436–446, imports l.31, `routes_of` l.767 | crates/pin-toolkit/src/lib.rs | T18 swaps one call |
| walk order `unique.sort_by(display)` | crates/pin-toolkit/src/walk.rs l.356 | the drift corpus interleaves by name (§G.1) |
| run_routes.rs (`Fake`, `ctx`, `opts`, `scratch`, `route`; 4 tests) | crates/pin-core/tests/run_routes.rs | template for run_project.rs; T19 cfg line |
| run_pin_file.rs (25 tests), skip_sites.rs | crates/pin-core/tests | T14 before/after evidence |
| `support::{group, write, run_group, fakes, no_summary}`, `Output { code, stdout, stderr }` | crates/pin-toolkit/tests/support/mod.rs | drift harness |
| `common::{start_fakes, redact, visible, fixtures, registry_client, gitlab_client}`; helm_values.rs `tune` (quay.io) | crates/pin-gitlab-ci/tests/common/mod.rs; crates/pin-toolkit/tests/helm_values.rs l.20 | drift + parity fakes |
| fixture_snapshots.rs (50 snaps), helm_values (4), verbosity (1); pin-gitlab-ci (25), pin-helm (16) snapshots | tests/snapshots | SNAP0 (unchanged) |
| discovery_parity.rs, fixture_properties.rs (`byte_exact…`, `idempotent…`) | crates/pin-gitlab-ci/tests, crates/pin-helm/tests | scan untouched; per-file idempotence |
| gitlab-ci fixtures (21 `.yml`), helm fixtures (8 `.yaml`) | crates/pin-gitlab-ci/tests/fixtures, crates/pin-helm/tests/fixtures | T8, T20, §G.1 |

### B. Approach

#### B.1 Pieces

1. **Drift harness** (T1, T2) runs at BASE: toolkit end-to-end snapshots over a composite corpus, plus the S15 fixpoint. These are the gate for everything after.
2. **origin** (T3, T9–T13): a new pure module; data types per V §5.2 and five methods.
3. **yaml::tree** (T4–T8): a child module of `yaml` that embeds scan's `Walker` (D281), plus a corpus property against scan.
4. **run_project** (T14–T20): `pin_file` split into three steps; `run_project` built on them; the toolkit switched; `run` demoted to oracle; differential tests.

#### B.2 Shape of the diff

- pin-core:
  - `src/origin.rs` (new, ≈ 150 lines with docs);
  - `src/yaml/tree.rs` (new, ≈ 160 lines with docs; `yaml.rs` gains 2 lines);
  - `src/run.rs` (`pin_file` split, ≈ +60 for `run_project`, `run` gated);
  - `src/lib.rs` (+1 line);
  - `tests/run_project.rs` (new);
  - `tests/run_routes.rs` (+1 line).
- pin-toolkit:
  - `src/lib.rs` (2 lines);
  - `tests/drift.rs` (new) and 17 snapshots;
  - `tests/run_project_parity.rs` (new).
- pin-gitlab-ci and pin-helm: `tests/tree_parity.rs` (new, one each).
- Not touched: plugin.rs, report.rs, edit.rs, every plugin's src, Cargo files, README, and every existing snapshot.

#### B.3 Lane disjointness

| Lane | Writes |
|---|---|
| 0 | pin-toolkit/tests/drift.rs + drift snapshots; pin-core/src/origin.rs (types core); pin-core/src/lib.rs |
| A | pin-core/src/yaml.rs (2 lines), pin-core/src/yaml/tree.rs, pin-gitlab-ci/tests/tree_parity.rs, pin-helm/tests/tree_parity.rs |
| B | pin-core/src/origin.rs |
| C | pin-core/src/run.rs, pin-core/tests/run_project.rs, pin-core/tests/run_routes.rs, pin-toolkit/src/lib.rs, pin-toolkit/tests/run_project_parity.rs |

The lanes share no file. C imports `origin::FileId` from T3 (Lane 0) only.

#### B.4 Snapshots

V1a modifies no existing snapshot. T1 adds 17 `drift__*` snapshots, accepted once at BASE code. From T2 on, SNAP0 (against B1) forbids modifying or deleting any snapshot, including the drift ones.

### C. Decisions (continue main spec at D280)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D280 | The V1a baseline is BASE = M-R.T37. T1 records `drift.rs` (17 insta snapshots: 4 modes × 2 formats × 2 verbosities + sorted debug policy lines) over a composite corpus before any production change. SNAP0 compares against B1 = the T1 commit. | Insta snapshots are the repo's established frozen-output mechanism. Recording at BASE makes "byte-identical to the commit V1a starts from" literal. B1 closes the gap where SNAP0 against B would miss edits to the new snapshots. | Building a BASE binary at test time and diffing live (two builds, slow, not Nix-friendly); relying only on the existing per-fixture snapshots (single plugin, single file: they cannot see a lost route-order merge) |
| D281 | `yaml::tree` is `src/yaml/tree.rs`, a child module of `yaml`. It runs `parse` once (scan's own retries) for the final source, then a second parser pass that feeds every event to an embedded scan `Walker` first and attaches the walker's own `ScalarRef`/`Alias` output. Its own bookkeeping covers only keys, collections and the subtrees scan hides. scan's code is untouched (SCAN0). | Value scalars equal scan's by construction (§5.8 "spans equal scan's"); discovery parity cannot regress. | A generic event-sink refactor of `walk` (touches scan: parity risk for no gain); an independent tree walker (duplicated span logic would drift); building the tree from scan's `Node` list (keys, anchors and tagged subtrees are not in it) |
| D282 | Tree shape: `Doc { index, root: Option<Tree> }`; `Tree::{Scalar(ScalarRef), Map { id, anchor, entries }, Seq { id, anchor, items }, Alias { id, span }, Tagged { tag, args: Vec<Word> }}`; `Entry { key: Key, value }`; `Key { text: Option<String> (None = complex), span }`; `Word { value, span, style }`. Merge keys stay entries with key `<<` (`Entry::is_merge`). `!reference` args are the depth-1 scalars of the tagged node. `id` is scan's collection id. `tree(text)` takes no `ScanOpts` and does not mask templates. | §5.8 fixes only capabilities; the consumer resolves merges. Equal ids let V1b join a `ScalarRef.parent` to its map. The consumers V names are gitlab-ci pipeline files, which are never masked. | Resolving merges inside `tree` (§5.8 says the consumer does); a `tree(text, opts)` with masking (no consumer; a second error surface) |
| D283 | `pin_core::origin` is pure and ungated, with §5.2 types field for field, `pub use crate::report::{ReasonClass, Skip}`, and `Composed::{text, defs, tail, splice, class}`. A private `placed()` lays out leaves with text offsets, `via` and the enclosing `Var` range. Splice refusal reasons are `pub const`s (`OUTSIDE`, `CROSSES`, `COMPUTED`, `NOT_VERBATIM`). `class()` follows VD33: the innermost `via` def's `Var` range covers all of `text()` ⇒ `Variable`. No `Site` builder from a `ScalarRef` in V1a. | §15 leaves the module layout to the builder. Keeping `Skip` in report preserves D217 and M-O's call sites. A `Site` builder needs the verbatim rule's reader (V1b/V1d) and would be dead code now. | Moving `Skip` into origin (churn across plugins); computing `Class` in V1d's grouping only (§10 lists class in the origin unit layer) |
| D284 | `run_project(routes, ctx, o) -> Report` keeps `run`'s signature and is called once per project by `run_mode`. The P §5.9 loop, `set_project`, trust lines and the per-project summary stay in the toolkit. §5.4's `envs` and `files` parameters arrive with their first reader (V1b/V1d). | It is the smallest change that gives "per project then plugin". The project-level plumbing already works per call. | One call for the whole run (moves trust-line and summary plumbing into pin-core for no V1a need) |
| D285 | `run_project` algorithm: (1) read every route once into a `RunFile { id: FileId(route index), text }` table before any pass (VD43); (2) one pass per plugin id in first-route order; a pass first plans every one of its files (`plan_file`: today's `plan_shown` + finish checks), then writes each file once (`finish_file`); (3) rows and errors go into per-route slots and are merged in route order. The per-file row order is unchanged: a stable sort by line, with no new column sort. | §5.4 steps 1, 2, 5, 8, 9 with zero drift: route-order merging restores today's row order, and a column sort could reorder rows a plugin emits today (drift). | Interleaved per-file processing (no pass structure for V1d to extend); sorting rows by (file, line, column) (drift) |
| D286 | VD15 (the concurrency bound per pass rather than per file) is deferred to V1d (main). In V1a, files of a pass are planned sequentially and `--concurrency` bounds the resolutions of one file, as today. | It changes request interleaving and the debug order and gives no V1a benefit; V1d's grouping is where it matters. | A pass-wide semaphore now |
| D287 | The legacy `run` stays as `#[doc(hidden)] #[cfg(any(test, feature = "test-support"))]`, the differential oracle of `run_project`, through V1d. The V1d close-out deletes it and run_routes.rs (main Q2). BUILDS proves no normal build reaches it. | The oracle is what proves VG4 over real corpora (T19, T20). | Deleting it now (loses the oracle while V1b–V1d reshape the pass); keeping it public in the normal build (a second driver could be called by mistake) |
| D288 | `--no-variables` (PT-C14) moves from V1a to V1d. The §14.1 M-C L1 pointer is updated (main Q1). | V1a has no variable resolution to switch off; V1d makes variables user-visible. | Building the flag in V1a as a no-op (a dead switch) |
| D289 | `--debug` trace lines follow the plugin passes, so with interleaved plugins their order may differ from BASE. The harness compares the policy debug lines as a sorted multiset at `--concurrency 1`. stdout, exit codes, bytes and default/`-v` stderr stay byte-identical. | The trace is diagnostic, not output (VG4 names rows, edits, exit codes); the multiset proves the same decisions are made. | Forcing route-order resolution (defeats the pass structure V1d needs); not checking the trace at all |
| D290 | `pin_file` = `read_text` → `plan_file` → `finish_file`. `run_project` uses the same three functions; `DynPlugin` is unchanged in V1a. | One implementation of the per-file finish (`mark_invalid`, `mark_overlaps`, `ordered_splices`, the write rules), so the two drivers cannot drift. | A copy of the per-file code inside `run_project`; new object-safe `DynPlugin` pass methods now (V1d decides them with `project`/`resolve_use`) |

### D. Behaviour

#### D.1 Nothing a user sees changes

V1a has no new flag, key, row field, warning or README text. For every input, the output is the same as at BASE: stdout (human and JSON), exit code, written bytes, and the default and `-v` stderr. The sole difference is that `--debug` trace lines may come out grouped by plugin (D289).

#### D.2 Why the output cannot drift

- Rows come from the same `plan_file`/`finish_file` code per file (D290).
- Rows and errors are merged in route order (D285).
- `Report::assemble` keys `plugins` and `ran` by `BTreeMap` and `BTreeSet`.
- The toolkit sorts errors in `finish_report`.
- Trust lines come one per project (memoised derivation), so their order does not depend on resolution order.
- The memo is per run, so a different resolution order fetches each key once either way, with the same results.
- Each file belongs to at most one plugin (PR-L11), so the pass split never reorders work on one file.

The remaining differences are when a file is read (all files before any pass) and when it is written (at the end of its pass). Both are invisible unless a file changes during the run (§L L1, L2).

#### D.3 run_project order

For routes `[fa:x, fb:y, fa:z]`:

1. read x, y, z;
2. the fa pass plans x, then z, then writes x and z;
3. the fb pass plans y and writes y;
4. the rows come out as x, y, z.

#### D.4 S15

The second run over the pinned clean corpus writes nothing and pins or updates nothing. A reference that could not be resolved stays unresolved (§L L5).

### E. Scenario coverage

| # | Scenario / property | Check (task) | Planted violation → red |
|---|---|---|---|
| E1 | S14, VG4: toolkit output byte-identical to BASE over the composite corpus (all modes, formats, verbosities) | drift.rs `drift_over_composite_corpus` (T1; gate in T14–T23) | `routes.reverse()` (T1); a dry-run write (T1, T14); no route-order merge (T18); last file of a pass unwritten (T18) |
| E2 | the corpus really interleaves plugins and resolves | `plugins_interleave`, `corpus_resolves` (T1) | no merge in run_project → `plugins_interleave` red (T18); `tune` without the quay.io mapping → `corpus_resolves` red (T1) |
| E3 | D289: same policy decisions | `drift_debug_policy_lines` (T1) | drop `decide_at`'s trace call for one plugin → red (T21 sweep) |
| E4 | S15: second run edits nothing | `second_run_is_a_fixpoint` (T2) | original text written back between runs (T2) |
| E5 | every existing snapshot unchanged | SNAP0 (every task) | `INSTA_UPDATE=always` with a changed row text → SNAP0 fails (T21 sweep) |
| E6 | tree maps, keys, spans, docs | `tree_maps_keys_in_order`, `tree_documents`, `tree_quoted_key_span`, `tree_empty_value`, `tree_value_scalars_are_scans` (T4) | key span `s+1` (T4) |
| E7 | collection anchors, aliases, merge keys, VD25 | `tree_collection_anchor_and_alias`, `tree_merge_keys_kept`, `tree_scalar_anchor_matches_alias`, `tree_alias_content_keeps_anchor_sites` (T5) | `anchor: None`; alias not attached (T5) |
| E8 | `!reference` args, local tags, complex keys | `tree_reference_args`, `tree_tagged_scalar`, `tree_core_tag_transparent`, `tree_complex_key`, `tree_hidden_subtrees_keep_alignment` (T6) | args not collected; depth not decremented (T6) |
| E9 | tree errors = scan errors; tab retry | `tree_errors_match_scan`, `tree_tab_after_colon_retried` (T7) | parse `text` not the final src (T7) |
| E10 | P-tree over both corpora | `tree_matches_scan_over_fixtures` ×2 (T8) | previous node attached; fixture path misspelt (T8) |
| E11 | scan untouched | SCAN0 + discovery_parity (Lane A) | a whitespace edit to `Walker::scalar` → SCAN0 fails (T21 sweep) |
| E12 | origin types; Skip is report's | `origin_types_build`, `skip_is_the_report_type` (T3), `project_holds_uses` (T9) | a local `Skip` (T3); `claimed: Vec` (T9) |
| E13 | text, defs | `text_concatenates_leaves`, `defs_are_transitive`, `empty_composed` (T10) | non-recursive `defs` (T10) |
| E14 | tail | `tail_reads_through_defs`, `tail_skips_empty_leaves`, `tail_of_empty_is_none`, `tail_computed` (T11) | innermost-first `via` (T11) |
| E15 | splice: at end, inside one leaf, across leaves, not verbatim, computed, boundary, P-splice | the seven `splice_*` tests (T12) | boundary to the starting leaf; `leaf.range.start` omitted (T12) |
| E16 | class (VD33) | the six `class_*` tests (T13) | outermost def (T13) |
| E17 | pin_file split preserves behaviour | run_pin_file, skip_sites, run_routes counts, V_GL, V_HELM, DRIFT (T14) | a dry-run write in `finish_file` (T14) |
| E18 | route-order rows; per-file errors (R4); write error replaces rows | the eight `project_*` tests (T15) | no merge; errors of pass 2 dropped (T15) |
| E19 | passes per plugin; VD43 one read; write after the pass; per-file concurrency | `passes_group_by_plugin`, `reads_before_any_resolution`, `writes_after_the_pass_plans`, `concurrency_stays_per_file` (T16) | route-order passes; lazy read; early write (T16) |
| E20 | `run` unreachable outside test-support | BUILDS (T19 on) | re-add `use pin_core::run::run` in pin-toolkit → `cargo build` E0432 (T19) |
| E21 | P-VG4 with fakes: run_project ≡ run | `project_matches_legacy_run` (T19) | errors under `ran[0]` (T19) |
| E22 | P-VG4 with real plugins over both corpora | `run_project_matches_run_over_corpora` (T20) | skipped `finish_file`; reversed passes (T20) |
| E23 | exit codes unchanged (R4) | existing exit_codes.rs (V_TK, every C task) | — (existing) |

Properties (expectations derived from the system under test; literals only where the literal is the criterion):

- **P-VG4**: ∀ corpus C ⊆ fixtures, ∀ m ∈ {update off, on} × {write, dry_run, check}: `run_project(C, m) = run(C, m)` ∧ ∀ f ∈ C: `bytes_project(f) = bytes_legacy(f)`.
- **P-tree**: ∀ fixture t, with `s = scan(t, ¬mask)`:
  - `s = Ok(n)` ⇒ `scalars(tree(t)) = [r | Scalar r ∈ n]` ∧ `aliases(tree(t)) = [(id, span) | Alias ∈ n]`;
  - `s = Err(e)` ⇒ `tree(t) = Err(e)`.
- **P-splice**: ∀ c, ∀ r inside a verbatim `Literal` leaf L: `apply(file(L), [splice(c, r, w)])[verbatim(L)']` = `L.text[..r.start'] ++ w ++ L.text[r.end'..]` (r′ = r shifted to L).
- **P-order**: ∀ rows i < j of `run_project`: `route(i) ≤ route(j)`.
- **S15**: ∀ f: `bytes₂(f) = bytes₁(f)` ∧ `pinned₂ = updated₂ = 0`.

### F. Snippets

#### F.1 `crates/pin-core/src/origin.rs`

```rust
//! Origins (V §5.2): where each byte of a value comes from — the file
//! sites of literals, the definitions a value is read through, and the
//! computed parts. Pure; no feature gate. Built by readers from V1b on.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::edit::Splice;
use crate::report::Status;
pub use crate::report::{ReasonClass, Skip};

/// Index into the file table of a run (`run_project`: the route index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub file: FileId,
    /// 0-based line of `span.start`.
    pub line: usize,
    /// The token, quotes included (as `ScalarRef::span`).
    pub span: Range<usize>,
    /// The value bytes inside the token when they equal the decoded value
    /// (plain or quoted, no escape, no `''`, one line); `None`: never
    /// edited inside.
    pub verbatim: Option<Range<usize>>,
    pub comment_ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DefId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition { pub id: DefId, pub name: String, pub at: Site, pub scope: String, pub frozen: Option<Skip> }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// `range` indexes the decoded value of the scalar at `at`.
    Literal { at: Site, range: Range<usize>, text: String },
    Var { def: DefId, parts: Vec<Part> },
    Computed { name: String, value: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composed { pub parts: Vec<Part> }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leaf<'a> {
    Literal { at: &'a Site, range: Range<usize>, text: &'a str, via: Vec<DefId> },
    Computed { name: &'a str, value: &'a str, via: Vec<DefId> },
}

// ---- T9 ----
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use<T> { pub kind: &'static str, pub at: Site, pub context: String,
    pub value: Result<Composed, Failed>, pub explicit: bool, pub target: T }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed { pub reason: Skip, pub defs: BTreeSet<DefId>, pub as_seen: Option<Composed> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class { Literal, Variable, VariablePart }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence { pub def: DefId, pub at: Site, pub what: String }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project<T> { pub defs: Vec<Definition>, pub uses: Vec<Use<T>>,
    pub occurrences: Vec<Occurrence>, pub claimed: BTreeSet<(FileId, usize)> }
impl<T> Default for Project<T> { fn default() -> Self { /* all empty */ } }
#[derive(Debug, Clone, PartialEq)]
pub struct Plan { pub status: Status, pub reason: Option<Skip>, pub edits: Vec<TextEdit>, pub comment: Option<String> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit { pub range: Range<usize>, pub with: String }

// ---- T10–T13 ----
pub const OUTSIDE: &str = "the range lies outside the value";
pub const CROSSES: &str = "the range crosses parts of the value";
pub const COMPUTED: &str = "the value is computed";
pub const NOT_VERBATIM: &str = "the value is not written verbatim";

/// A leaf with its place in `text()` and the `text()` range of its
/// innermost enclosing `Var` (None at top level).
struct Placed<'a> { at: Range<usize>, leaf: Leaf<'a>, inner: Option<Range<usize>> }

impl Composed {
    pub fn text(&self) -> String;                       // concat of placed() leaf texts
    pub fn defs(&self) -> BTreeSet<DefId>;              // every Var def, recursively
    pub fn tail(&self) -> Option<Leaf<'_>>;             // last placed() with non-empty at
    pub fn splice(&self, range: Range<usize>, with: &str) -> Result<(FileId, Splice), String>;
    pub fn class(&self) -> Option<Class>;
    fn placed(&self) -> Vec<Placed<'_>>;                // depth-first; via outermost first
}
```

`placed` walks `parts` with `(via: Vec<DefId>, off: usize, inner: Option<Range>)`. For `Var { def, parts }`, `inner = off..off + len(parts)` (`len` = recursive text length) and `def` is pushed to `via`. A `Literal` or `Computed` leaf gets `at = off..off + text.len()`.

`splice(r, w)` works as follows:

1. If `r.end > len`, return `Err(OUTSIDE)`.
2. Pick `p` among the non-empty placed leaves:
   - if `r` is empty (`k`): the last p with `p.at.end == k`, else the p with `p.at.start ≤ k < p.at.end`;
   - else: the p with `p.at.start ≤ r.start ∧ r.end ≤ p.at.end`.
3. If no such p exists, return `Err(CROSSES)`.
4. If p is `Computed`, return `Err(COMPUTED)`.
5. If `p.at.verbatim` is `None`, return `Err(NOT_VERBATIM)`.
6. Otherwise `b = v.start + range.start + (r.start − p.at.start)`; return `Ok((site.file, Splice::replace(b, b + r.len(), w)))`.

`class` works as follows:

1. Take `t = tail()?`.
2. If `via(t)` is empty, the class is `Literal`.
3. Otherwise, if `inner(t).len() == len`, the class is `Variable`, else `VariablePart`.

#### F.2 `crates/pin-core/src/yaml/tree.rs`

```rust
//! The YAML tree (V §5.8): mappings with keys and spans in order,
//! sequences, scalars, collection anchors and aliases, merge keys as
//! written, and the arguments of local tags (`!reference [a, b]`).
//! Built from the same parser events and offset tables as [`scan`]: every
//! value scalar IS scan's `ScalarRef` (D281); aliased content keeps the
//! anchor's sites (VD25).

use super::*; // Walker, Frame, ScalarRef, Node, Style, ScanError, token_span, opaque_tag, bare_cr, parse, RETRY_BUDGET, LineIndex

#[derive(Debug, Clone, PartialEq, Eq)] pub struct Doc { pub index: usize, pub root: Option<Tree> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tree {
    Scalar(ScalarRef),
    Map { id: usize, anchor: Option<usize>, entries: Vec<Entry> },
    Seq { id: usize, anchor: Option<usize>, items: Vec<Tree> },
    Alias { id: usize, span: Range<usize> },
    Tagged { tag: String, args: Vec<Word> },
}
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Entry { pub key: Key, pub value: Tree }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Key { pub text: Option<String>, pub span: Range<usize> }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Word { pub value: String, pub span: Range<usize>, pub style: Style }

impl Entry { pub fn is_merge(&self) -> bool { self.key.text.as_deref() == Some("<<") } }
impl Tree {
    /// Value scalars in pre-order (keys and Tagged args excluded): scan's order.
    pub fn scalars(&self) -> Vec<&ScalarRef>;
    pub fn aliases(&self) -> Vec<(usize, Range<usize>)>;
}

pub fn tree(text: &str) -> Result<Vec<Doc>, ScanError> {
    if let Some(e) = bare_cr(text) { return Err(e); }
    let lines = LineIndex::new(text);
    let mut budget = RETRY_BUDGET;
    let (_, src) = parse(text, text.to_string(), &lines, &[], &mut budget)?; // scan's retries
    let mut c2b: Vec<usize> = src.char_indices().map(|(b, _)| b).collect();
    c2b.push(src.len());
    let mut b = Builder::new(Walker { text, src: src.as_bytes(), c2b: &c2b, lines: &lines,
        mask: &[], stack: Vec::new(), next_id: 1, docs_seen: 0, skip: None, nodes: Vec::new() });
    for item in Parser::new_from_str(&src) {
        let (ev, span) = item.map_err(|e| ScanError { line: Some(e.marker().line()),
            msg: format!("invalid YAML: {}", e.info()) })?;   // unreachable: parse() accepted src
        b.event(ev, &span)?;
    }
    Ok(b.docs)
}

enum Open { Map { id: usize, anchor: Option<usize>, entries: Vec<Entry>, key: Option<Key> },
            Seq { id: usize, anchor: Option<usize>, items: Vec<Tree> } }
enum Hidden { ComplexKey { start: usize }, Tagged { tag: String, args: Vec<Word> } }
struct Builder<'a> { w: Walker<'a>, open: Vec<Open>, docs: Vec<Doc>, hidden: Option<(usize, Hidden)> }
```

`Builder::event(ev, span)` forwards every event exactly once with `self.w.event(ev.clone(), span)?` (scan's state stays exact). Around the forward, it does the following:

- **Hidden mode** (`hidden = Some((depth, h))`): collection start/end adjust `depth`. A `Scalar` at depth 1 inside `Tagged` pushes a `Word`. At depth 0, a `ComplexKey` sets the top map's `key = Key { text: None, span: start..start }`, and a `Tagged` is `attach`ed.
- **At a key** (top is `Open::Map` with `key == None`):
  - a `Scalar` sets `key = Key { text: Some(value), span }`, with span from `w.bytes(span)` + `token_span` (`s..s` for an empty plain key);
  - an `Alias` or a collection start enters `Hidden::ComplexKey` (alias: depth 0, so it closes immediately).
- **At a value**:
  - a `Scalar` with `opaque_tag(tag)` → `attach(Tagged { tag, args: [word] })`;
  - a `Scalar` → forward, then `attach(Tree::Scalar(clone of w.nodes.last()))`;
  - an `Alias` → forward, then attach `Alias { id, span }` from the walker's node;
  - a collection with `opaque_tag` → `Hidden::Tagged`;
  - a collection → forward, then push `Open` with `id = w.stack.last().id()` and `anchor = (a > 0).then_some(a)`;
  - an end event → pop and `attach`.
- **`DocumentStart`**: push `Doc { index: docs.len(), root: None }`.

`attach(t)` places `t` as follows: with no open collection, it becomes the current doc's root; in a `Map`, it becomes `entries.push(Entry { key: key.take(), value: t })`; in a `Seq`, `items.push(t)`.

#### F.3 `run.rs`

```rust
fn read_text(path: &Path) -> Result<String, FileError>;
async fn plan_file(p: &dyn DynPlugin, ctx: &Ctx, path: &Path, display: &str, text: &str,
                   sel: &Selection, o: &RunOptions) -> Result<Vec<Finding>, FileError>;
fn finish_file(p: &dyn DynPlugin, path: &Path, display: &str, text: &str,
               findings: Vec<Finding>, o: &RunOptions) -> Result<Vec<Row>, FileError>;

pub async fn pin_file(p, ctx, path, display, sel, o) -> Result<Vec<Row>, FileError> {
    let text = read_text(path)?;
    let findings = plan_file(p, ctx, path, display, &text, sel, o).await?;
    finish_file(p, path, display, &text, findings, o)
}

/// One read of a routed file (VD43).
struct RunFile { id: FileId, text: Result<String, FileError> }

/// One project (V §5.4; D284–D286): every routed file read once, then one
/// pass per plugin (first-route order) that plans all its files and then
/// writes each once; rows and errors in route order.
pub async fn run_project(routes: &[Route<'_>], ctx: &Ctx, o: RunOptions) -> Report {
    let files: Vec<RunFile> = routes.iter().enumerate()
        .map(|(i, r)| RunFile { id: FileId(i as u32), text: read_text(&r.path) }).collect();
    let mut ran: Vec<&'static str> = Vec::new();
    for r in routes { if !ran.contains(&r.plugin.id()) { ran.push(r.plugin.id()); } }
    let mut slots: Vec<Option<Result<Vec<Row>, FileError>>> = routes.iter().map(|_| None).collect();
    for id in &ran {
        let mut planned = Vec::new();
        for (i, r) in routes.iter().enumerate().filter(|(_, r)| r.plugin.id() == *id) {
            let f = match &files[i].text {
                Ok(t) => plan_file(r.plugin, ctx, &r.path, &r.display, t, r.sel, &o).await,
                Err(e) => Err(e.clone()),
            };
            planned.push((i, f));
        }
        for (i, f) in planned {
            let r = &routes[i];
            let text = files[i].text.as_deref().unwrap_or_default();
            slots[i] = Some(f.and_then(|f| finish_file(r.plugin, &r.path, &r.display, text, f, &o)));
        }
    }
    let (mut rows, mut errors) = (Vec::new(), Vec::new());
    for (i, s) in slots.into_iter().enumerate() {
        match s.expect("every route belongs to a pass") {
            Ok(v) => rows.extend(v),
            Err(e) => errors.push((routes[i].plugin.id(), e.entry(&routes[i].display))),
        }
    }
    Report::assemble(rows, &ran, errors)
}
```

(`files[i].id` is unused in V1a except in the debug output of the struct. If clippy flags it as dead, use it in the `expect` message, or `debug_assert_eq!(files[i].id, FileId(i as u32))` in the pass loop. Do not add an allowance.)

#### F.4 drift.rs skeleton

```rust
//! V1a zero-drift harness (V §15.1 row 7: VG4, S14, S15; D280, D289): the
//! toolkit's output over a composite corpus, recorded at BASE (M-R.T37)
//! before any V1a production change. Never re-accept these snapshots.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]
#[path = "../../pin-gitlab-ci/tests/common/mod.rs"] mod common;
mod support;

const FULL: &[(&str, &[u8])] = &[ /* §G.1 */ ];
fn corpus(name: &str, clean: bool) -> PathBuf;      // support::group + write (bytes for bad.gitlab-ci.yml)
fn vars(home: &Path) -> Vec<(String, String)>;      // HOME, XDG_CONFIG_HOME, XDG_STATE_HOME → the drift-home group
fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv); // helm_values.rs's, quay.io mapped
fn record(out: &Output, root: &Path, files: &[(&str, &[u8])]) -> String; // exit, stdout, stderr, files
```

### G. Test data

#### G.1 The drift corpus

The corpus is a `support::group("drift-…")` folder, sorted walk order shown. The scratch HOME/XDG dirs live in a separate `support::group("drift-home-…")` folder, never inside the corpus.

```
p1/.git/
p1/.gitlab-ci.yml            = include_str!(gitlab-ci fixtures/ci-e2e.yml)
p1/a/values.yaml             = include_str!(pin-helm fixtures/maps.yaml)
p1/b/ci.gitlab-ci.yml        = include_str!(gitlab-ci fixtures/ci-anchors.yml)
p1/c/values.yaml             = include_str!(pin-helm fixtures/strings.yaml)
p1/d/broken.gitlab-ci.yml    = "a: [\n"                (full only: Parse error)
p1/e/bad.gitlab-ci.yml       = b"image: \xff\n"        (full only: Read error, invalid UTF-8)
p2/.git/
p2/.gitlab-ci.yml            = include_str!(gitlab-ci fixtures/ci-update.yml)
p2/values.yaml               = include_str!(pin-helm fixtures/maps.yaml)
```

The `clean` variant omits d/ and e/. Every gitlab-ci fixture already runs network-free through the toolkit under `support::fakes` (fixture_snapshots.rs), and maps/strings do so under helm_values.rs's `tune`. If a chosen fixture turns out not to produce the pinned and updated rows `corpus_resolves` (T1) asserts, swap in another fixture and say so in the commit body.

Runs: argv `["pin-toolkit", <mode flag>?, "--json"?, "-v"?]` from the group root via `support::run_group(root, argv, vars, tune(&f))`. The mode flag is `--update`, `--check` or `--dry-run`, or none for pin.

#### G.2 The parity corpus (T20)

The corpus is all `crates/pin-gitlab-ci/tests/fixtures/*.yml`, plus helm `maps.yaml` and `strings.yaml` renamed `h-maps.values.yaml` and `h-strings.values.yaml`, plus the two error files of §G.1. Routes are sorted by display name, so helm routes fall between gitlab-ci routes. The names only matter for the order, since the routes are built directly.

#### G.3 origin test file (T12)

The file text `IMG: "reg.io/app:1.2"\nTAG: 'v1'\nX: "a\tb"\n` has these sites:

- `IMG`'s value: verbatim inside the quotes;
- `TAG`'s value: verbatim inside the single quotes;
- `X`'s value: `verbatim: None`, because of the escape.

The composed values are built by hand from those sites (`FileId(0)`).

### H. Type checking and testing strategy

- **Type checker**: rustc + clippy `-D warnings`, run in every verify.
  - `--no-default-features` pin-core compiles `origin` (ungated) without `yaml`.
  - BUILDS (normal builds of every toolkit leg) is expected to reject any non-test use of `run` once T19 gates it.
  - The type checker also rejects any `Skip` other than report's (T3).
- **Unit layer** (pin-core `mod tests`): `origin` (T3, T9–T13), `yaml::tree` (T4–T7). Hand-built values; no I/O.
- **Integration layer, pin-core** (`tests/run_project.rs`): fake plugins under `.tmp/run-project-*`. It covers the route-order merge, R4 error isolation, passes, VD43, the write timing, and the oracle differential (`test-support`).
- **Corpus property layer** (`tree_parity.rs` in pin-gitlab-ci and pin-helm; `run_project_parity.rs` in pin-toolkit): every real fixture, compared against `scan` and the legacy `run` respectively.
- **End-to-end layer** (`drift.rs`): the toolkit binary path through `execute`, wiremock fakes, insta snapshots frozen at BASE; S15.
- **Existing suites**: they are the bulk of the zero-drift evidence and run unchanged: fixture_snapshots, helm_values, verbosity, exit_codes, projects, the pin-gitlab-ci/pin-helm snapshots and properties, and discovery_parity.
- **Nix layer**: NIX at T21 (the flake's checks run the same suites in the sandbox).
- **Not applicable**: live registries (`live.rs` stays opt-in; V1a adds no network behaviour), and a performance layer (one extra parse per `tree` call has no production caller yet).

### J. Coverage gap (manual, owner-run)

The automated runs do not reach real registries, real GitLab, or repositories larger than the corpora. One owner check closes most of it. On a real repository with both gitlab-ci and helm files:

1. `git worktree add .worktrees/v1a-base "$B" && (cd .worktrees/v1a-base && cargo build --release)`.
2. `cargo build --release` on `v1a`.
3. Run both binaries with `--dry-run --json` and with `--dry-run -v` in the repository, and `diff` the outputs. Expected: identical, apart from `--debug` order.
4. Remove the base worktree.

Windows is not built (as before). Read-all-first memory on very large repositories is accepted (the texts were held one at a time before; now all at once per project).

### K. Risks

- **R1 Hidden order dependence**: something user-visible depends on resolution order (a warning emitted during resolution, a memo first-fetch side effect, follow-up dedup order).
  - Mitigations: §D.2's argument, the `-v` and default stderr in every drift snapshot, the interleaving guard, and the T17 checkpoint review.
  - Residual: only `--debug` (D289).
- **R2 Feature-unification trap**: `cargo test -p pin-toolkit` enables pin-core's `test-support` through dev-dependencies, so a library still calling the gated `run` compiles under test and fails only in a normal build. Mitigations: T18 (switch) precedes T19 (gate); BUILDS in T18 onward; the T19 plant.
- **R3 Tree/walker alignment**: the builder's own key and hidden-subtree tracking can diverge from the walker on complex keys, tagged nodes or document boundaries. Mitigations: values come from the walker; T6's alignment test; the T8 property over 29+ real files.
- **R4 Snapshot flakiness** (ports, PIDs, durations in `-v`). Mitigations: redaction, the T1 triple run, and `--concurrency 1` for `--debug`.
- **R5 Fixture choice**: the corpus might not interleave or resolve. Mitigations: the `plugins_interleave` and `corpus_resolves` guards.
- **R6 Scope creep**: V1b+ hooks sneak in. Mitigations: T0, T17 and T22 check it, and `forbidden:` lists.

### L. Open for main (recommendations)

- **L1 (D285) Read timing**: all of a project's files are read before any resolution (VD43). This is observable only if a file changes during the run. *Recommend accept.*
- **L2 (D285) Write timing**: writes happen at the end of each plugin pass instead of right after each file. An interrupted run leaves the planned files of the current pass unwritten, where BASE would have written the earlier ones. *Recommend accept* (§5.4 step 8; the files stay valid, nothing is half-written).
- **L3 (D282) No masking in `yaml::tree`**: `tree` has no `ScanOpts` and no template masking, so a templated helm values file that only masked `scan` accepts gives `Err`. V names only gitlab-ci pipeline files as consumers. *Recommend accept; revisit if a helm reader is ever planned.*
- **L4 (D287) `run_routes.rs` change**: the file gains `#![cfg(feature = "test-support")]`. This is the one change to an existing test, and V1d deletes the file with `run`. *Recommend accept.*
- **L5 (S15 reading)**: S15 says "every row ok/skipped". T2 also admits a row that was already `unresolved` in run 1 (a reference the fakes cannot resolve stays unresolved; no edit either way). *Recommend accept*: S15's intent is "0 edits", and run 1 decides resolvability.
- **L6 (D289) `--debug` order**: under interleaved plugins, `--debug` order differs from BASE; the harness checks the policy lines as a sorted multiset. *Recommend accept*: the trace is not part of VG4 (rows, edits, exit codes).

### M. Suggested batches (≤ 6 tasks each)

| Batch | Tasks | Notes |
|---|---|---|
| 0 | T0 | PLAN REVIEW (Opus, read-only); amend_plan before T1 |
| 1 | T1, T2, T3 | Lane 0 on `v1a`, serial; T1 strictly before any production change |
| fork | — | orchestrator: branches `v1a-a`, `v1a-b`, `v1a-c` off `v1a`; worktrees `.worktrees/v1a-a`, `-b`, `-c` |
| 2a | T4–T8 | Lane A (∥ 2b, 2c) |
| 2b | T9–T13 | Lane B (∥ 2a, 2c) |
| 2c | T14, T15, T16 | Lane C, part 1 (∥ 2a, 2b) |
| 3 | T17 | CHECKPOINT review of T14–T16 (review card) |
| 4 | T18, T19, T20 | Lane C, part 2; DRIFT + BUILDS at each |
| merge | — | orchestrator: merge `v1a-a`, `v1a-b`, `v1a-c` into `v1a`; GATE; remove the lane worktrees and branches |
| 5 | T21 | acceptance sweep (GATE, NIX, re-plants) |
| 6 | T22 | FINAL REVIEW (Opus) |
| 7 | T23 | spec close-out |

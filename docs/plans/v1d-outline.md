# Outline: V1d-2 and V1d-3 (binding)

Status: binding outline (main Q2, 2026-11-26). V1d-1 is planned in full in `docs/plans/v1d1-project-model.md`; the detailed plans of V1d-2 and V1d-3 are written after V1d-1 lands, in the same format, and may refine but not drop anything listed here. A change of ownership (a scenario, row or carry-over moving between parts) needs a decision row and main's approval.

## 1. The split (D347)

| Part | Branch | Content | Output | Decisions |
|---|---|---|---|---|
| V1d-1 | `v1d` (from `main` = `e0fcb09`, V1b and V1c merged) | plugin contract, project model of pin-gitlab-ci (claims, occurrences, forwarding, model residuals), `FsFiles`, pure share check, unused types for V1d-2/3 | zero drift | D347–D379 |
| V1d-2 | `v1d2` (from `v1d`) | the pass in the binary: groups, decisions, share check, leak guard, `resolve_use`, edit routing, post-check, rows and JSON keys, orphan note, settings (`ProjectEnv`, `--no-variables`, strictness keys), VD15 | output changes for files with variables; zero drift for files without | D380–D409 |
| V1d-3 | `v1d3` (from `v1d2`) | resolve anyway (step 4a, cases A–C), site groups, `splice_end` pins, `# <tag>` comments, recorded tag, A3 notes, legacy `run` deleted | output changes only with `[pin.resolve-anyway]` set or `-v`, plus the stale-pin safety rows D431, D437, D438 (exit 1) | D410–D429, D431–D438 (T41 fixes) |

Each part is mergeable alone: V1d-1 changes nothing visible; V1d-2 is complete without resolve anyway (the cases keep their V1d-2 rows); V1d-3 adds opt-in behaviour, the stale-pin safety rows (D431, D437, D438: a refusal that would replace a held digest is `unresolved`, exit 1, with no table needed) and removes test-only code.

## 2. V1d-2 — the pass and its output (≈ 40 tasks) — **done**

Closed by V1d2b.T38 (Part A head `e76b3ff`, contained in `main` and `v1d2b`; Part B head `8f6bed6` on `v1d2b` at T37). The rows of §5 name the task that closed them ("V1d2a.Tn" = Part A, "V1d2b.Tn" = Part B; decisions D380–D409). Items 1–21 below are as built, with the step order and the amendments in V §5.4, §8 and the main spec §12 and §14.1 ("V1d-2 close-out").

Lane 0: plan review (Opus); scaffold (`pin_core::run` pass module, toolkit `ProjectEnv` builder module); **snapshot inventory** task (below).

Contract and settings (lanes):
1. `DynPlugin` object-safe pass entry + blanket impl (D353); gitlab-ci `resolve_use`: images through a new `oci::plan_image` split from `pin_inline_image` (decide → `Plan`), components through `policy::resolve_component` with the computed host given the same host and credential trust as a literal one (N8), includes through `policy::resolve_include`.
2. `ProjectEnv` built in the toolkit per project (git root, `gitlab_primary`/`gitlab_explicit`/`gitlab_hosts` in config order (D339), origin); `names_registry_vars` → `Ctx::own_registry_path()` → `registry_image` (D320), with the pre-scan scope of L10 (run files plus the context files the merge reaches: evaluate, and if a reached file names the registry and the pre-scan missed it, fetch and evaluate once more).
3. Keys (pin-core `keys.rs`, toolkit config, `config show`, schema): `--no-variables` / `PIN_TOOLKIT_VARIABLES=false` (D288, PT-C14: two `where` rules, origin `cli`/`env`); `strict-resolution` (global, Bool, default `true`; layers GREC; env `PIN_TOOLKIT_STRICT_RESOLUTION` by K's mechanical leaf rule, D103; flags `--strict-resolution`/`--no-strict-resolution`; `Class::Guard`) + `plugins.gitlab-ci.strict-resolution` (global + repository layers, no env, no flag; highest layer wins, plugin key on a tie) (D349, V1d-1 §L.1a L1), wired to `Inputs.no_match` (D348). The name is an orchestrator call on review M9 (P PN3 "No `--strict`" keeps its meaning); the owner may veto it (V1d-1 §L L6).
4. `Selection`/plugin settings reach `project()`: `image-paths` (D334), kinds and ignore (applied in the pass, VD9, VD10: the ignore key matches the composed or the written value).

The pass (`run_project`, D284/D285/D290), serial:
5. Step 1–2: one `FsFiles` per project, built from the pin-core file table: `FsFiles::new(root, Vec<ProjectFile>, first_free)` takes the table's entries (ids = table indices, aliases merged, D291; texts as read or planned) and the table's length (`first_free`: a file read on demand never takes another project's run id, T37 M2) and never reads a run file (VD43, D357: the table is the only reader). The toolkit passes a seam into `run_project` (a constructor closure, "`RepoReader`", `Fn(&Path, Vec<ProjectFile>, u32) -> Box<dyn ProjectFiles + Sync>`), since `FsFiles` is `pub(crate)` in pin-toolkit and the table lives in pin-core; `FsFiles` is `#![cfg(unix)]`, so the seam is cfg-gated with a non-unix behaviour (refuse the project pass, or a portable reader; T37 N5); a later round (D291 aliases) or pass sees written bytes through `files::Overlay`. `project()` once per plugin per project; per-file targets at `claimed` sites dropped; the invariant (every per-file `$` target claimed, except files cut off by `MAX_INCLUDES`, D308 L7) checked at run time (internal row on violation) and by a property test; `%NAME%` stays per-file.
6. Step 3: kind-off and ignored uses dropped to `Seen.dropped`; `share::groups`; per use `decide` with the group's class (M4) → `Seen.off`/`style`; `parse_use` once per use, `artifact` (set for every parsed use: a `None` compares the composed text with other uses' artifacts, a spurious rule-4 conflict, T37 N8).
7. Step 4: `share::check` per group; then the leak guard (VD47, not-followed half; followed half V1e-1) as the last outcome.
8. Step 5: `resolve_use` per group (representative = first use, one parse, VD63 property: every request goes to `location()`'s host) + the legacy per-file resolve for unclaimed targets; **VD15** (D286): `o.concurrency` bounds the whole plugin pass, not one file.
9. Step 6: edits routed through `Composed::splice`; uses that route differently → `unresolved (internal: uses route differently)`; comments at the edit site; the row-36 text vs `NOT_VERBATIM` unified (V1c L2: the use-level tail check shows the spec text, `NOT_VERBATIM` stays an internal guard).
10. Step 7: post-check: `project()` again over `files::Overlay`; an edit that changes another reference → `unresolved (internal: edit changes another reference)`; one more round at most. A post-check whose `Project.exceeded` is set (D373 amended T45 M-3) makes every group `unresolved (internal: the project model exceeds its limit)`.
11. Step 8: merged splices written once per file (`finish_file`, D290); context files never written; D78: every written value comes from a validated source (digests from the registry, refs from the API).
12. Step 9: rows — the group row at the edit site (`pinned`/`ok`/`updated`/…) with `variable` and `uses` (present when a use site differs), human suffix `  ($NAME used at f:l[, f:l][, … +n more])` (≤ 3, VD30); skipped rows per (use site, reason); rows only for run files; a context edit site's row at the first run use site; order: file route order, line, column (D285 merge; no dedup by `(at, context)`); the G1 `skipped (templated host)` rows replaced by entry uses in both forms (V §16 C3b amended).
13. Step 10: VD61 orphan note: `Project.orphans` (a `BTreeSet<FileId>` of files reached only from Orphan roots, D375) → the pinned definitions in those files → `Report.orphans: Vec<(String, usize)>` → M-O's `summary_orphan_note` (S51, row 72).
14. Debug trace: D289's multiset comparison extended to the pass's decision lines.

Drift and snapshots:
15. **Snapshot inventory** (Lane 0 task): run the fixture corpus at `v1d` and list every snapshot whose fixture holds a `$` target. Starting list from `e0fcb09` (snapshots containing `$NAME`): pin-gitlab-ci `fixture_snapshots__{ci-components, ci-images-edge, ci-include-components, ci-pipeline, ci-update-helm-oci}__{pin,update}__file.snap` and pin-toolkit `fixture_snapshots__{same fixtures}__{pin,update}__{human,json}.snap` (18 files). Each expected change is named with its S row / §6.8 row and decision; `ci-update-helm-oci` is expected unchanged (`helm-oci` script targets stay per-file).
16. **VAR0 gate** (zero drift for files without variables): every snapshot not on the inventory is byte-identical to `$B`; DRIFT's compact harness gets a variables-free corpus that stays byte-identical, and a second corpus with variables whose expected output is recorded once in a named task (its diff reviewed against the S rows).
17. Binary-level acceptance (pin-toolkit e2e and fixture tests): S1–S5, S7, S10, S11, S12, S16–S20, S25, S35, S51; V1c's S6, S8, S9, S13, S26, S50, S65, S67 (a), (c), (d); §6.8 rows 16–19, 35b, 44, 45, 49–57, 65, 66, 72; PT-C14; S14 (zero drift) and S15 (fixpoint, D293).
18. e2e timing run on a large configuration (V1b residual "performance"): wall time and peak memory recorded; a budget in the acceptance.

Reviews and docs:
19. Checkpoint review; **security review** (new reads: context files through `FsFiles` in the binary, its construction from the file table (single reader, D357), the `own_registry_path` request after the pre-scan, the credentials sent for computed component hosts (N8), D78 on every written value); acceptance sweep; final review (Opus).
20. README "Behaviour changes (V1d)": variables are resolved (classes, `--no-variables`, the reader rule, `variable-part` env caveat R9), the new JSON keys, the orphan note, `strict-resolution` (and that it is not P's rejected `--strict`, PN3). Also (T43 M5, aligned with git in V1d-2 per the T45 decision): an in-repo ignore file (`.gitignore`, `.ignore`) that is a symlink, FIFO/device or larger than 1 MiB is not read: it is treated as absent (as git ≥ 2.32 does for links) and the run prints `pin-toolkit: warning: <path>: ignore file not read (<reason>)`; no error, no exit 2, no directory skip (before T43: a FIFO hung the run, a huge or linked one was read). Normal trees are unchanged; above the git root a linked global ignore file is still followed. Limits: the project model stops (everything skipped) past `[limits] project-units`; the 2 MB extends-heavy configuration (12 000 jobs) uses 12.4 M of the 19.5 M default, as one file or as many; one file above ≈ 2.17 MB (cap / 9 bytes; GitLab allows 2 MiB) is refused; the key raises it knowingly, and the occurrence-scan step cap follows it (T30 M1, M2).
21. Close-out: main spec §12 D380–D409, §14.1 "V1d-2 close-out"; V §5.4/§8 as built; `V §16 C3b` amended; this outline updated.

## 3. V1d-3 — resolve anyway, A3 notes, legacy `run` (≈ 22 tasks) — **built; T45 final review open**

Closed by V1d3.T44 (plan `docs/plans/v1d3-resolve-anyway.md`; T44 close-out and T45 final review (approve-with-fixes, fixed T45a–g) ticked; decisions D410–D440; main spec §14.1 "V1d-3 close-out"; V §15.1 row 10 **Built**). Items 1–10 below are as built; the item-level task ids are in the plan's Lane sections.

1. Policy: `[pin.resolve-anyway]` (P §8.10, P6-1): per case an on/off key and a `-match` regex (Rust `regex`, whole name), group and repository layers only, no env, no CLI; `Policy::anyway(case, name)`; keys registry rows; PT-C21.
2. Step 4a (§5.9, VD64, VD65): dissolve a group whose outcomes are all enabled cases (A `different-artifacts`, B `other-readers`, C `outside-run`); nothing changes when the group has no run-file use or already holds a digest; **site groups per site** (rev. 7 M1): formed only when every group with a use at the site is dissolved; edit site = `Use::splice_end`; class `literal`; decision flag `anyway`; rule 4 across jobs on the site group.
3. Edits: `splice_end` pins; `# <tag>` comment per line, coalesced (S55 H1: one comment for two pins on one line; different tags on one flow line → `skipped (no safe place for comment)`); D78: the comment's tag is the composed tag validated as a tag token.
4. Recorded tag (§5.7, S62): `Use::recorded_tag` vs the composed tag decides normal re-pin vs moved tag (the M4b-3 guard).
5. JSON `resolved_anyway: [<case keys>]`.
6. Not-cases S61 (a), (b), (d), (e), (f) (S61 (c) needs a followed file: V1e-1); rows 76–78, 81.
7. A3 notes (VD68, P6-5, PT-V13): with `-v`, one note per variable found but not resolved: `pin-toolkit: note: {file}:{line}: ${NAME} not resolved ({reason})`; S66 fixture `verbose-notes`; row 86; default output and JSON unchanged.
8. Delete the legacy `run` and `crates/pin-core/tests/run_routes.rs` (D287); `run_project_parity.rs` keeps its non-oracle checks or is retired with a named reason.
9. Security review if any new value is written from file text (the comment tag) — recommended: yes (one reviewer, D78 focus).
10. README "Behaviour changes (V1d)" extended (resolve anyway, `-v` notes); close-out: D410–D440, §14.1 "V1d-3 close-out", V §15.1 row 10 **Built**.

Acceptance: S55, S56, S58, S61 (a), (b), (d), (e), (f), S62, S66; rows 76–78, 81, 86, 87, 88 (covered by S62 and S61 (e)/(f)); PT-C21, PT-V13; BUILDS shows no build reaches a deleted symbol.

## 4. Ownership of scenarios and rows (V §15.1 row 10 and the V1c moves)

| Item | Model-level check | Binary-level owner |
|---|---|---|
| S1, S3, S7, S10, S12, row 19 | V1d-1 T41 | V1d-2 |
| S4, S5, S18, S19, S20, S25, rows 35b, 44, 65 | V1d-1 T42 | V1d-2 |
| S2, S11, S16, S17, S35, S51; rows 16–18, 45, 49–57, 66, 72 | V1d-1 share/occur units (rows 16–18, 49, 52–57, 65, 66) | V1d-2 |
| V1c's S6, S8, S9, S13, S26, S50, S65, S67 (a), (c), (d) | V1c pipeline unit | V1d-2 |
| PT-C14 (`--no-variables`) | — | V1d-2 |
| S55, S56, S58, S61 (a), (b), (d), (e), (f), S62, S66; rows 76–78, 81, 86; PT-C21 (repository half), PT-V13 | V1d-1 `splice_end`/`recorded_tag` units | V1d-3: **done** (T27–T33; PT-C21's group half to M-G) |
| S61 (c); §5.9 cases D, E; `Failed.as_seen`; leak guard (followed half) | — | V1e-1 |

## 5. Carry-overs and where they go

| Carry-over (source) | Part |
|---|---|
| Legacy `run` + `run_routes.rs` deleted (V1a, D287) | V1d-3: **done** (T21, T22: `6efde50`, `34302ba`) |
| VD15 concurrency per pass (V1a, D286) | V1d-2: V1d2b.T3, T6 (D395) |
| `--no-variables` (V1a, D288) | V1d-2: V1d2a.T13–T14; V1d2b.T29 (PT-C14) |
| Debug trace multiset (V1a, D289) | V1d-2: V1d2b.T33 (D406) |
| Group class from the uses' `class()` (V1a, D283) | V1d-1 (D360) |
| Group rows merged in (line, column) order (V1a, D285) | V1d-2: V1d2b.T12 |
| One file under two names (D291), cross-plugin rows (D292), S15 rule (D293) | V1d-2 (kept by the pass) |
| FS `ProjectFiles` + contract tests (V1b) | V1d-1 (D357, D358; `file(id)`); V1d-2 builds it from the file table (§2 item 5): V1d2b.T17, T21 (D357, D393) |
| `Plugin::project` + `DynPlugin` (V1b) | V1d-1 (`Plugin`, D350); V1d-2 (`DynPlugin`, D353) |
| Claiming, occurrences (V1b; D307–D309) | V1d-1 (D363–D366, D373) |
| Rows (V1b) | V1d-2: V1d2b.T12–T15 |
| Skip pipelines without run files (V1b) | V1d-1 (D367) |
| No dedup by `(at, context)` (V1b) | V1d-2: V1d2b.T13 |
| Budget cut-off file unclaimed (V1b L7, D308) | V1d-1 (D373); V1d-2 run-time invariant |
| Child root uses reading forwarded names skipped (VD19, row 44); queue entries carry names (M4) | V1d-1 (D365) |
| Every whole-tree walk memoised + budget test (V1b §K R4) | V1d-1 (D366); V1d-2 for new pass walks |
| Final L3 (`$` in `trigger:include` path) and L4 (rejected/missing trigger path) | V1d-1 (D371) |
| Checkpoint N (`extends` on keywords, `[.a, null]`) | V1d-1 (D372) |
| D300 no-match glob + owner round 9 switch | V1d-1 model (D348); V1d-2 keys `strict-resolution` (D349): V1d2a.T15–T16; V1d2b.T21b, T32a |
| Performance on very large configs (e2e timing) | V1d-2: V1d2b.T34 (regression bound, D408; main §14.1) |
| `ProjectEnv` → `Facts` (D319) | V1d-1 (T35); V1d-2 builds `ProjectEnv`: V1d2a.T1a, T25 (D391) |
| `names_registry_vars` → `own_registry_path` → `registry_image` (D320) | V1d-2: V1d2b.T16 (D404) |
| `Computed` from `predefined::computed` | V1d-1 (T35) |
| `Inputs.image_paths` filled (D334) | V1d-1 (T35) |
| G1 `skipped (templated host)` replaced by entry uses; V §16 C3b amended | V1d-2: V1d2b.T30 (S8), D409 |
| Join by kind, one spelling (L9) | V1d-1 (D369) |
| Pre-scan scope (L10) | V1d-2: V1d2b.T16, T31 (D404) |
| Computed component host trust (N8) | V1d-2: V1d2a.T20, T26 (D390) |
| Newer predefined names run-time (N5 of V1c) | V1g |
| `gitlab_hosts` config order (D339) | V1d-1 (D350) |
| Frozen tails, row 34 | V1d-1 (T10) |
| Row-36 text vs `NOT_VERBATIM` (L2) | V1d-2: V1d2b.T7 (D398) |
| Literal include entries through the model (L9) | stays per-file (D376) |
| Typed plain `ref:` (final N5) | V1d-1 (D370) |
| Duplicate keys, claim join (N6) | V1d-1 (D374) |
| `tail_check` root order (T28 L3) | V1d-1 (D368) |
| In-list anchors: two entry uses at one site | V1d-1 (D366 B1, T22a, T39a) |
| M-O orphan feed (`Report.orphans`, `summary_orphan_note`) | V1d-1 producer (D375); V1d-2 wiring: V1d2b.T15, T18b (D403) |
| `project:` includes without `ref:`; following `project`/`component` (D301); downstream `CI_REGISTRY_IMAGE` | V1e-1 |
| Conditional bindings shadowing a definition (plan review H2; VD17 × VD37) | V1d-1 (D377) |
| `default:` / legacy top-level keys read in jobs (plan review H1) | V1d-1 (D363) |
| `Walker::new` extraction (scan `Walker` built by a struct literal in `tree()` and `walk()`, main spec §14.1 V1a; SCAN0) | V1g, or the first milestone that lifts SCAN0 (V1d does not touch scan) |
| GitLab ground truth (CI Lint `merged_yaml` on real pipelines; V1b §J "the owner or V1d's opt-in oracle") | owner-run, optional; an opt-in oracle, if wanted, is V1g (no V1d part builds one) |
| Ignore-walk options repeated in `FsFiles` (third copy beside `walk.rs`; plan review L11) | V1d-2 (a shared builder when `walk.rs` is touched for the wiring) |
| `tail_check` sets `as_seen: Some(c)` (`vars.rs:822`) though V §5.2 reserves `as_seen` for case E | V1e-1 (with `Failed.as_seen`) |
| `UseAt` lacks V §8's `"external": true` | V1e-1 (followed files) |
| **T45 binding:** memory-honest budget units (final review M-2, D366 amended T45): weigh merge copies, long keys and parse nodes so every shape costs ≤ ≈ 55 B/unit and the cap stays ≤ 500 MB and ≲ 5 s; then raise `MAX_UNITS` so a 2 MB extends-heavy config fits with headroom (today ≈ 0.93 MB). The default only goes up after this. A configurable `[limits] project-units` key: global only, env and CLI per the K rules, bounds-checked, shown in `config show` (owner rule: sensible internals are configurable) | V1d-2 |
| **T45 binding:** M5 aligned with git (final review L-2, orchestrator decision): an in-repo ignore file that is a link, FIFO, device or > 1 MiB is not read but treated as absent with `pin-toolkit: warning: <path>: ignore file not read (<reason>)`; no error, no exit 2, no directory skip; in `walk.rs` and `FsFiles` (own per-directory ignore matching instead of the `ignore` crate's file reads; with the shared builder row above). Amend D357's M5 text | V1d-2 |
| N1 (T43): touching splices overlap: a literal per-file `image-paths` target on a definition and the definition group edit one scalar; the overlap rule treats same-span **and touching** splices; RED `image_paths_literal_def_one_edit` | V1d-2 (§2 item 9): V1d2b.T11′ (D400) |
| N2 (T43): the VD30 suffix (`$NAME used at f:l…`) and `uses` pass through `term::escape` | V1d-2 (§2 item 12): V1d2b.T14 (D402) |
| M4 clip (T43): model fields `Use.context`, `Definition.name`, `Occurrence.what` are unclipped; every new V1d-2 text built from them uses `share::clip` | V1d-2: V1d2b.T13 (D402) |
| N4 (T43): settings, CI/CD and dotenv variables outrank YAML definitions (spec-level limit) | V1d-2 close-out names it |
| M2 residuals (T43; T30 M1): one file above ≈ 2.17 MB (cap / 9 bytes) refused (GitLab 2 MiB); `project()` runs twice in the pass (budget per run) | V1d-2 (with the units row): V1d2a.T30 (D366, D387); one file above ≈ 2.17 MB is refused (main §14.1) |
| M5 residuals (T43): stat/open TOCTOU (needs a live local writer); a `.git` file whose `gitdir:` points at `info/exclude`; global excludes are the host's | V1d-2 (security review): security review 2b, accepted (main §14.1) |
| **T45 binding blocker (review R-3, pre-existing):** a conditional include that **adds** a binding (`over.yml`: `job: {variables: {TAG: "2.0"}}` over a global `TAG`) is not modelled: with the rule unmatched `job` reads the outer `TAG`, which another job pins (`lib:1.0@<app digest>`). Record added `variables:` keys and bind the name in the outer scope as an occurrence (`not overridden when <rel> does not match`); the same for an added job key that hides a `default:` value. RED `conditional_added_binding_blocks_outer`. V1d-2 must not enable the pass before it is green | V1d-2 |
| **T45 binding (review R-4):** H-1's `Defs::at_site` sees only definitions registered so far; an alias read in an earlier pipeline of a definition a later pipeline registers is missed. Record site reads during the scan and resolve them in `close` (the D368 pattern). RED `alias_read_in_earlier_pipeline_blocks` | V1d-2 |
| T45 review R-6: `fs_glob_refuses_unsafe_gitignore` asserts only empty `rels`; assert `incomplete` too (with the M5 row above) | V1d-2: V1d2a.T12 (D382); V1d2b.T25 (`adv_r6_unsafe_gitignore_glob`) |
| T45 M-4 limit: the glob listing omits tracked-but-ignored files (`git add -f`) and honours the host's excludes; option: list through the git index | V1d-2: documented in README (V1d2b.T37); the git-index option stays open (main §14.1) |
| T45 H-1 residual PI: an alias of a **use** site read by another field (`b: {parallel: {matrix: [{IMG: [*i]}]}}` with `*i` = `a`'s image scalar) is no occurrence; the post-check or the overlap rule must refuse the edit | V1d-2 (§2 items 9–10): V1d2b.T9a, T22 (PI) |

## 6. Decision ranges

V1d-1: D347–D379 (all used: D347–D377 by the plan, D378 in T37, D379 in T43; T45 amends D357, D363, D366, D373, D379). V1d-2: D380–D409. V1d-3: D410–D440 (D430 is the smoke fix, outside the block; D431–D438 are the T41 review fixes, see the plan's §C). A part that runs out asks main for the next free block; numbers are never reused.

## 7. V1d-1 close-out (T46)

Recorded when V1d-1 closed (plan `docs/plans/v1d1-project-model.md`; spec close-out in the main spec §14.1 "V1d-1 close-out"). Nothing here changes V1d-2 or V1d-3 rows; it lists what V1d-2 starts from.

- **Entry gates (must be green before the pass is enabled):** R-3 `conditional_added_binding_blocks_outer` (§5); R-4 `alias_read_in_earlier_pipeline_blocks` (§5); R-6 `fs_glob_refuses_unsafe_gitignore` asserts `incomplete` too (§5).
- **Budget:** `MAX_UNITS` = 2.5 M per project (D366 amended T43 and T45). Realistic flat projects use about half (guard `realistic_project_fits_half_the_budget`); an extends-heavy configuration reaches the cap at about 0.93 MB (guard `extends_heavy_project_fits_half_the_budget`). Memory-honest units and `[limits] project-units` are the §5 T45 binding row.
- **Decision 7 (ignore files):** the run-path half is deferred to V1d-2 (§5 rows, D357 amended T45). `walk.rs` and `Cargo.lock` equal `e0fcb09` at V1d-1 close. The one `Cargo.toml` change is `rustix` feature `fs` in `crates/pin-toolkit/Cargo.toml` (plan §L.1a L5).
- **Owner decisions:** `strict-resolution` approved by the owner 2026-11-26 (D349; keys and flags in V1d-2 item 3); owner round 9 (no-match include strictness configurable, strict default; D348).
- **Decisions:** D378 (use-site groups blocked by failed, dropped or `off` uses at the site) and D379 (conditional overrides frozen) are recorded in the main spec §12. D380–D409 are free for V1d-2.
- **Process:** a shared `CARGO_TARGET_DIR` across worktrees is unsafe (workspace package hashes are path-relative); each lane uses its own target directory, removed after its join (plan §L.1a L4). V1d-2 follows the same rule.
- **Gate at V1d-1 head `2002395`:** pin-toolkit 2259 passed / 0 failed; `--no-default-features` 382; `+helm` 389; `+gitlab-ci` 619; pin-helm 59; NIX green at T44.

## 8. V1d-2a close-out (T29; Part A items done)

Part A (branch `v1d2`, plan `docs/plans/v1d2-pass.md` §Part A, D380–D391; main spec §12 and §14.1 "V1d-2a close-out"). Items of §2 that Part A finishes, with their pointers:

- **1** (`resolve_use`, images, components, includes): planned and built, unwired (`resolve_use(…, d)` D389; `oci::plan_image`; components N8, D390). The pass that calls it is V1d2b.T3–T9.
- **2** (`ProjectEnv`): `project_env::build` (D391; V1d2a.T25). The `registry_image` pre-scan is Part B (V1d2b.T16).
- **3** (keys): `variables`/`--no-variables`/`PIN_TOOLKIT_VARIABLES`, `strict-resolution` (global and plugin), `limits.project-units` built and shown (D388; V1d2a.T13–T17). Read by the pass from V1d2b.T21.
- **18** (budget, the timing run): memory-honest units and the 19 500 000 default (D387; V1d2a.T23a, T23b, T24, T26 M1, T30 M1/M2). The whole-pass timing and memory run is V1d2b.T34.
- **19** (reviews): checkpoint review V1d2a.T22, security review V1d2a.T26, acceptance sweep V1d2a.T27, final review V1d2a.T30 (approve-with-fixes, fixed).
- **20** (README, decision 7 half): the "Behaviour changes (V1d)" Part A entry (V1d2a.T28; `ignore file not read` warning, the settings). Part B extends it (V1d2b.T37).

Not done in Part A: items 4–17, 21 and the Part B half of 20 (V1d2b).

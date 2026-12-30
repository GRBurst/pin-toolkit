# Outline: V1e-1 — following includes and sources over the GitLab API (binding)

Status: draft for main (planner `plan-v1e1`, 2026-12). Source: V spec
`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §15.1 row 11 and every section it
names; P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §9.6, §9.9–§9.11, §11.5,
§11.6, PD56–PD58, PD64, PD69–PD71; main spec §14.1 carry-overs (V1b, V1c, M-O, M-R, V1d-3 close-outs).
Branch base: `v1d3` at `367b0ab` (V1d-3 close-out; not yet merged into `main`).

## 1. The split

V1e-1 is the first milestone that reads remote files and may send followed text to a registry. It is
too large for one branch (≈ 2 400 production lines, ≈ 110 tasks). Three parts, each mergeable alone,
each keeps "a default run reads no external file" (V §15.1: true until V1e-2).

| Part | Branch | Content | Output | Decisions |
|---|---|---|---|---|
| V1e-1a | `v1e1` (this worktree) | the read path and the leak guard: `follow`, `api-includes`, `send-followed-text`; `Plugin::externals`, `ProjectFile.external`, the follow phase (step 2b), `Ctx::gitlab_file` (Files API, redirects off, `ProjectPath`, host test, budget, memo, hints), the GitLab model merging followed `project:`/`component:` files (labels, nested includes, file host for the run's server, VD55, VD54), the leak guard's followed half (VD47) on every lookup path (stale-pin lookups included), report rule (VD62) for every printer, row 45b's skip of a followed definition (never case C), `"external": true` (VD56), L5 warning | following over the API works end to end, opt-in, guarded | D441–D470, overflow D501–D513 |
| V1e-1b | `v1e1b` (from `v1e1` after merge) | `[plugins.gitlab-ci.sources]` (URL entries; S27's repository-layer local-path config error; a global or group local path ignored with a `verbose` note until V1e-2), `api-sources` (switch row, gate, host test on the URL host), VD44, VD74, source order (1) then (4), URL host as file host, repository-layer URL only for wants without `in_followed_file` (VD59, row 73); PT-C22's `api-sources` switch | sources URLs, opt-in | D471–D485 |
| V1e-1c | `v1e1c` (from `v1e1b` after merge) | resolve-anyway cases D and E (V §5.9; case D pins the followed definitions that 1a skips with row 45b's text; `Failed.as_seen` reserved for case E; `tail_check`'s `as_seen` fixed), E as one more outcome of the use's group, `<local>` reasons (L2), S59, S60, S61 (c); V1d-3 close-out residuals N3, spot N2, X1 | cases D, E built; D410's inert keys become live | D486–D500, overflow D610–D619 |
| V1e-1d | `v1e1d` (from `v1e1c` after merge) | moved from V1e-1c by main (2026-12-10, plan `docs/plans/v1e1c-cases-de.md` §L L1, L2, D499): the performance carry-overs — drop the yaml tree once the `Value` is built, a compact `Value` (D565 "design change"; ≈ 300 lines across `occur.rs`, `uses.rs`, `pipeline/mod.rs`); several images with different tags on one line, one comment naming each tag by position (`# 3.12, 3.13`; owner 2026-12-09), replacing D439's refusal, with per-position reading in step 7 (`reads_record`, `recorded_tag`, `record_differs`; its own security review). D439 stays strict until then. The per-file tab-retry charge stays in V1e-1c (D498) | memory and wall time within D565; multi-tag lines pinned | from D620 (main confirms) |

**[x] V1e-1a built** (T45 close-out: plan `docs/plans/v1e1a-follow-api.md`; main spec §14.1 "V1e-1a close-out"; V §15.1 row 11). **[x] V1e-1b built** (T36 close-out: plan `docs/plans/v1e1b-sources-urls.md`; main spec §14.1 "V1e-1b close-out"; V §15.1 row 11). **[x] V1e-1c built** (T33 close-out: plan `docs/plans/v1e1c-cases-de.md`; main spec §14.1 "V1e-1c close-out"; V §5.4 step 4a, §5.9, §15.1 row 11). **[x] V1e-1d built** (T32 close-out: plan `docs/plans/v1e1d-plan.md`; main spec §14.1 "V1e-1d close-out"; V §5.4 step 6, §5.7, §5.9, S71–S75).

Why this order: the guard must merge with the first read of followed text (a part that reads and does
not guard is not mergeable); sources URLs only add a source to a working read path; cases D and E pin
uses whose definitions the read path supplies (D) or whose includes it reports unread (E).

## 2. V1e-1a (plan: `docs/plans/v1e1a-follow-api.md`)

1. Settings land with their first reader: `[plugins.gitlab-ci] follow` (group/repo, `PIN_TOOLKIT_FOLLOW`,
   `--follow`/`--no-follow`, default `true`, P §9.6), `api-includes` (every layer, env, CLI pair, gated by
   `[repo-remote-reads]`, P §9.9–§9.10), `send-followed-text` (global, env, CLI pair, P §11.5); one row
   each in `REMOTE_READ_SWITCHES` (only `api-includes`), `SWITCH_FIELDS`, `remoteReadSwitches` (HM).
2. pin-core vocabulary (V §5.3): `External`, `Want`, `ProjectFile.external`, `ProjectFiles::external`,
   `Plugin::externals`; external files get ids of their own range; never run files, never written.
3. The follow phase (V §5.4 step 2b): rounds until no want is new; admission (switch → resolve set →
   allowed host → `ProjectPath` → path prefix) as a capability type; ≤ 150 files; concurrency;
   one `follow` warning per (label, message); D45 and job-token hints.
4. `Ctx::gitlab_file`: Files API `…/repository/files/:path/raw?ref=<ref or HEAD>`, redirects off
   (`project moved`), 1 MiB, memoised per run; credential rules D31/D37/D45.
5. GitLab model: `project:` (file list, no `ref:` → `HEAD`) and `component:` (two template paths) wants,
   VD46 catalog versions, VD55 fetch condition, merge like local includes, nested `local:`/`project:`
   from the file host, nested `component:` on another host unreadable (VD59, row 70), node budget
   (VD54), `remote:`/`template:` still not followed (VD51, row 63, S40's warning).
6. Leak guard followed half (§5.4 step 4b, VD47, VD62, VD63), `a host named in <label>`, report rule,
   L5 end-of-run warning, `pin.own` never trusts (S52). (Plan review, 2026-12-08) The guard covers the
   stale-pin lookups too (D437, D438 paths; D501); one printing rule for every printer of a use (D502);
   a followed definition gets row 45b's skip, class `outside`, never case C (D503); the phase's limit is
   deterministic, its warnings bounded and summarised, each followed file parsed once (D504–D506).
7. Acceptance: S22, S23, S24, S28, S29, S30, S34, S39, S40, S43 (API variant), S44, S46 (guard ×
   derived-path half), S52, S63, S68, S69 (a)–(c), S70 (row 91), row 45b (the skip), row 70 (S47's
   nested-component half), PT-C22 (`api-includes`), PT-C34 (k)/(l) for `api-includes`.

## 3. V1e-1b and V1e-1c (planned after V1e-1a merges)

V1e-1b acceptance: S27, S46 (its `sources` half; the guard × derived-path half is 1a's), S47 (incl. (a)),
S69's `api-sources` host test (URL host), rows 73, 83, 91 (sources forms), VD44, VD74, PT-C22 (its
`api-sources` switch, D511); planted: repository-layer local path accepted (S27), repository-layer
URL for an `in_followed_file` want (S47 a), sources URL with `api-sources` off (unit equivalent of
S64), projects API on a host only `gitlab-hosts` adds (S46).
V1e-1c acceptance: S59, S60 (all variants), S61 (c); rows 79, 80 (row 79: case D pins what 1a's
row 45b skips, D503); planted: resolve anyway after the
guard (S59 b), E matching only the tail's name (S60), a case-E use pinned without its group's other
outcomes (S60 script-reader variant); `Failed.as_seen` property (only case E sets it).

## 4. Ownership of scenarios and rows

| Item | Model-level check | Binary-level owner |
|---|---|---|
| S22, S23, S24, S39, S40, S43 (API), S44, S63; rows 43, 43b, 43c, 63, 64, 68, 82 | V1e-1a units (pin-gitlab-ci `tests/externals.rs`, pin-core follow phase) | V1e-1a lane A1 |
| S28, S29, S30, S34, S52; rows 61, 62, 71; VG6 (stale paths included, D501), no-marker, VD62, VD63 | V1e-1a lane G units | V1e-1a lane A2 |
| row 45b (the skip; D503) | V1e-1a T26b | V1e-1a lane A1 (T33) |
| S46 (guard × derived-path half; D511) | V1e-1a lane G units | V1e-1a lane A2 (T35) |
| S68, S69 (a)–(c), S70; rows 91 (include forms), 92; PT-C34 (k), (l) | V1e-1a lane F units | V1e-1a lane A3 |
| row 70 (nested component, other host) | V1e-1a T19 | V1e-1a lane A3 (S47's half without sources) |
| S27, S46 (`sources` half), S47, rows 73, 83, 91 (sources forms); PT-C22 (`api-sources`) | V1e-1b | V1e-1b |
| S59, S60, S61 (c), rows 79, 80 (case D pins row 45b's definitions) | V1e-1c | V1e-1c |
| S21, S31–S33, S41, S42 (with its default variant: its `<local>` is a local-copy failure, D511), S48, S49, S53, S64, row 74 | — | V1e-2 (local sources) |

## 5. Carry-overs

| Carry-over (source) | Part |
|---|---|
| Diagnostics handle in `Ctx` with the first pin-core producer (D216; main spec l.436) | V1e-1a |
| Five V classes without producer (M-O close-out): `follow` gets its producer | V1e-1a (`shared`, `outside`, `unknown-value`, `frozen`: already produced by V1d rows; T44 records) |
| M-R: each new switch adds `REMOTE_READ_SWITCHES`, `SWITCH_FIELDS`, `remoteReadSwitches` rows and a `hosts` function (H = resolve set ∩ §9.11) | V1e-1a (`api-includes`), V1e-1b (`api-sources`) |
| M-R N1: D274's placeholder skips deny entries (apply root-only and other deny entries against the raw canonical root without identity) | V1e-1a (lane K) |
| M-R N4: property "derive `Ask` ⇒ `own_path_hosts ≠ ∅`" (or a `None` host key counts as gated) | V1e-1a (lane K, T7c; moved from lane A3 by the plan review, L4) |
| M-R: end-to-end loose-project prompt (D268) and identity of an origin outside `ProjectPath` (D274) | V1e-1a (lane A3) |
| V1b: `ProjectFile.external`, `ProjectFiles::external`; D301 replaced for `project:`/`component:`; VD54 for followed files | V1e-1a |
| V1c: `project:` includes without `ref:` (read at `ref=HEAD`) | V1e-1a |
| v1d-outline §5: `UseAt` lacks `"external": true` | V1e-1a (T26) |
| v1d-outline §5: `tail_check` sets `as_seen: Some(c)` (`vars.rs:822`) though V §5.2 reserves it for case E | V1e-1c |
| V1d-3 close-out: S61 (c); cases D, E; `Failed.as_seen` | V1e-1c |
| V1d-3 close-out: the leak guard's followed half | V1e-1a |
| V1d-3 close-out: X1 aliased include `ref` without a row (D426); N3; spot N2 | V1e-1c |
| V1d-3 close-out: RSS margin measurement ("measure before V1e-1"), `budget_memory`/`pass_peak_memory_dense_services_file` `#[ignore]` | V1e-1a (T0 base, T42 after, plus a follow-heavy case) |
| V1d-3 close-out: T40 quadratic `dissolve::sites` plant (wall time), `#[ignore]` ScanCut tests | not planned (no change; T44 records) |
| Owner 2026-12-09 (on D439): allow several images with different tags on one line, one comment naming each tag (e.g. by position, `# 3.12, 3.13`), instead of D439's refusal; keep D439 strict until built | V1e-1d (main, 2026-12-10; V1e-1c plan §L L2) |
| Owner 2026-12-09 performance carry-overs: drop the yaml tree after the `Value`, a compact `Value`, a per-file tab-retry limit | V1e-1d (tree drop, compact `Value`); V1e-1c (tab-retry charge, D498) (main, 2026-12-10; V1e-1c plan §L L1) |
| V1e-1b N1 widening (a global `sources` entry host bound via global `[hosts]`; amends VD44/D40) | V1e-2b: owner-approved 2026-12-10 (V1e-1c plan §L L4) |
| D365 downstream `forwarded to downstream <project> (not followed in this version)` | V1f (unchanged) |
| group-layer half of PT-C21 | M-G (unchanged) |

## 6. Decision ranges

V1e-1a D441–D470, V1e-1b D471–D485, V1e-1c D486–D500. A part that runs out asks main for the next
block; numbers are never reused. (Plan review, 2026-12-08) V1e-1a ran out: its plan-review decisions
are D501–D513, the block after V1e-1c's; the next free number is D566 (D514–D543 are M-G's; D544–D565 are V1e-1a's). (2026-12-10) M-G also used D590–D609;
V1e-1c's overflow is D610–D619 (main, V1e-1c plan §L L5); V1e-1d starts at D620 once main confirms.


The V1e-1a plan is `docs/plans/v1e1a-follow-api.md`.

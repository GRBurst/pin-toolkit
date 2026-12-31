# Outline: V1e-2 — local sources and check-upstream (binding)

Status: rev. 2 (planner `fix-v1e2a-plan`, 2026-12-10): the 2a plan review (`.superpowers/sdd/2026-12-10-v1e2/plan-review.md`,
approve-with-fixes) is applied (2a plan §P, D660–D666); main accepted §7 Q1 and Q3; Q2 stays with the owner (main
asks). Rev. 1: draft for main (planner `plan-v1e2-outline`, 2026-12-10). Source: V spec
`docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §15.1 row 12 (l.2685) and every section it names
(§5.3 l.862–936, §5.4 step 2b l.976–1000, §6.1 l.1464–1564, §9 l.2113–2128, §10 l.2235–2364, VD39, VD40, VD43, VD48–VD50,
VD57–VD59, VD66, VD71, VD74, VD76, R13 l.2417); P spec `docs/superpowers/specs/2026-11-12-projects-policy-design.md` §6.1,
§9.2 (l.1433–1456), §9.8 (l.1508–1522), §9.10 (l.1731 prompt line), §9.11, PD64, PD71, PT-C22 (l.2813, l.2941); main spec
`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §12 D182, D480, D511, D537, D593, D606, D609 and §14.1
carry-overs (V1e-1a l.2334, V1e-1b l.2350–2351, M-G l.2361–2362); owner notes
`.superpowers/sdd/2026-11-12-variables/notes.md` l.38 (Q2: gix), l.54–56 (O-1, A2); git library evaluation
`.superpowers/sdd/2026-11-12-variables/git-lib-eval.md`.
Branch base: `main` at `4728b9ed` (M-G built). V1e-1c (`docs/plans/v1e1c-cases-de.md`, branch `v1e1c`) merges first;
each V1e-2 part is rebased onto it at its T0 (§6).

## 1. The split

V1e-2 is the first milestone that reads local files outside the run (other checkouts' git objects) and the last that
adds a remote-read switch before V1f. ≈ 1 400 production lines, ≈ 70 tasks: two parts, each mergeable alone. After
V1e-2a a default run reads local copies (siblings, run repositories, `sources` paths) and still makes no request.

| Part | Branch | Content | Output | Decisions |
|---|---|---|---|---|
| V1e-2a | `v1e2a` | `pin_core::git::read_at` with `gix` (VD40, VD50; R13): exact-dir isolated open, ref order, reftable/SHA-256/missing-object detection, tree entries regular blobs only, size caps; the dependency's acceptance (`deny.toml` `Zlib`, `cargo deny check`, `nix build .#pin-toolkit-static`); ownership (VD49 through the D182 seam); the three local sources in VD39's order: (1) `sources` paths from the global or a trusted group file (VD48; D480's note becomes a read), (2) run repositories, (3) direct children of `ProjectEnv.group_dirs` (D606, D609); `<local>` failure texts (V §6.1 L2; V1e-1c D500's rest); file host = the checkout's origin host (VD59 rev. 5, row 74); the verbose read note (VD40) | local sources work end to end, offline, guarded | D640–D659, overflow D660–D669 |
| V1e-2b | `v1e2b` (from `v1e2a` after merge) | `check-upstream` (VD58, P §9.8): key in every file layer, `PIN_TOOLKIT_CHECK_UPSTREAM`, `--check-upstream`/`--no-check-upstream`, default `false` (no `ByCi`); `REMOTE_READ_SWITCHES`, `SWITCH_FIELDS`, `remoteReadSwitches` and a `hosts` function (M-R carry-over); branch-like detection in the local copy, the API first on the file host (the origin host), host test (VD71), redirects off (VD76), the local-copy fallback warning and the no-credential note (r4 L3); the CI-twin property's `check-upstream` exception (V §10); the V1e-1b N1 widening **if the owner approves it** (§7 Q2) | check-upstream opt-in, gated | D670–D684, overflow D685–D694 |

**[x] V1e-2a built.** **[x] V1e-2b built** (D670–D687; `docs/plans/v1e2b-check-upstream.md`).

Why this order: `check-upstream` asks only for files that have a local copy (P §9.8), so it needs 2a's local reads and
branch-like detection needs `locate`. The dependency's static/deny acceptance goes with the part that adds `gix` (2a,
not a later part): a musl failure must stop the milestone before anything builds on it (§7 Q1). Main's three-part
suggestion (2a git/ownership/`sources` paths; 2b run repositories and group siblings; 2c check-upstream, static, deny)
was considered: 2b alone (≈ 12 tasks) would carry ≈ 7 tasks of fixed review overhead, and its candidates share every
code path (route, `<local>`, ownership, file host) with `sources` paths, so splitting them doubles the security review of
one mechanism. Two parts: 2a 46 tasks after its plan review (lanes ≤ 6; serial F 7 on the base worktree), 2b ≈ 28.

## 2. V1e-2a (plan: `docs/plans/v1e2a-local-sources.md`)

1. `git::read_at` in a new file `crates/pin-core/src/git/read_at.rs`, the only `gix` user (R13): `open` (exactly the
   directory, isolated: no env, no global/system config, no includes), `locate` (VD50's ref order, tree walk with
   header-size caps, regular blobs only, object presence; no blob read), `blob` (≤ 1 MiB, UTF-8), `read_at` = their
   composition; unusable = reftable, SHA-256 (own capped parse of `extensions.*`), missing object. Its API names no `gix`
   type, so a shell-out backend replaces one file. One git-dir resolver (`git::git_dirs`) feeds ownership, the
   `extensions` parse and the open; every git file `gix` would read is checked first (a regular file ≤ 1 MiB, no FIFO,
   device or link); tag/commit headers capped; replace refs off (D663–D665).
2. Dependency: workspace `gix` (`default-features = false, features = ["sha1"]`), pin-core feature `local`;
   `deny.toml` allows `Zlib`; `cargo deny check` and `nix build .#pin-toolkit-static` run in the task that adds it.
3. Toolkit discovery (`crates/pin-toolkit/src/local.rs`): run repositories (every project of the run with a `.git`
   entry; origin read for matching only), direct children of each listed group folder (no symlink followed, capped,
   scanned once per run), `sources` paths resolved against the setting file's directory
   as opened, not canonicalised, so a Home-Manager link works (`~/` as `trusted-groups`; D649 rev. 2) and
   qualified (checkout, origin path = key, owner). Ownership: the directory, its `.git` and every linked git dir pass the
   D182 predicate (current user or root, pinned by a test), or the checkout is a direct child of a listed
   `trusted-groups` folder.
4. pin-core follow phase: route order (1) `sources` entry (URL as V1e-1b; local path → its verdict, warning, read or
   next) → (2) run repositories → (3) group children → (4) API, with a component's template paths all tried locally
   before the API (D660); `<local>` threaded into every `is not read` reason, and an unusable copy noted at `-v` (D662); a
   local read takes a request slot, is memoised per run, inserted as the origin address (file host = origin host), and
   noted (`… is read from the local copy <dir> at <ref> (<commit>)`).
5. Acceptance: S21, S31, S32, S33, S41, S42 (with its default variant, D511), S43 (local-copy variant), S53 (default and
   `--api-includes` variants), S64, row 74; V §10 properties (followed and checkout bytes unchanged incl. the working
   tree; group-folder order independence, VD43; P5: rows of `app` from the group folder = from inside `app`); planted
   (V §10 l.2260 ff.): H1 b (`sources-wrong-origin`), H2 (`local-at-ref`), "let the API win over the run's
   repository", "write into a followed file", M1 (`group-dirs-sibling`), foreign owner, r4 M1 b (`file-host-local-copy`
   without `check-upstream`), rev. 6's `api-sources` one (S64), the node budget for a local copy (S43); a component
   through a local copy (D660).

## 3. V1e-2b (planned after V1e-2a merges)

Acceptance: S48 (all variants: default no request with the note naming directory and commit; `--check-upstream`, env,
global key: one request and the skip; a local tag `v1` → no request; API 503 → local copy and one warning), S49 (CI,
global `sources` path, `--global-config`), S53's `check-upstream` variant (503 from `evil.example.com`: the check goes
to `gitlab.example.com` only), S69 (d) (host not allowed: no request, local first, note naming the host), PT-C22
(`check-upstream`: `config show` `false  # default` in and outside CI, every layer, env `false` beats a repository
`true`), the gate (prompt line `check-upstream   ask GitLab first for branch includes that have a local copy`, P
§9.10 l.1731), redirects off (3xx → local copy, `project moved` note, no second request), the r4 L3 note (no
credential bound and 401/403/404 → `verbose`, not a warning). Planted: restore `ByCi` (S48 default: a request), read a
branch-like ref locally first while on (S48 pins `TAG`), skip the host test (S69 (d): a request), follow the redirect,
send the check to the include's host instead of the origin host (S53 variant). N1 widening (owner approved 2026-12-10, option B): a
trusted-slot URL host bound in the global `[hosts]` as `kind = "gitlab"` with `remote-reads = true` counts as
resolvable (amends VD44/D40), with its planted violation (a repository-slot entry widened).

## 4. Ownership of scenarios and rows

| Item | Model-level check | Binary-level owner |
|---|---|---|
| VD50 ref order, unusable repositories, tree entries, caps, hostile repositories | V1e-2a lane G units (`git/read_at.rs`) | — (units; E2E via S31, S42) |
| VD49 ownership, VD48 qualification, D606/D609 sibling folders | V1e-2a lane O units (`local.rs`) | V1e-2a lanes A2, A4 |
| VD39 source order, `<local>` (L2), file host of a local read (VD59 rev. 5) | V1e-2a serial F units (`follow.rs`, `run/pass/follow.rs`) | V1e-2a T22, lanes A1–A3 |
| S21, P5, VD43 order, bytes-unchanged property | — | V1e-2a T22, T23 |
| S31, S42 (+ default variant, D511), S43 (local-copy variant) | V1e-2a lane G | V1e-2a lane A1 |
| S32, S41, S64 | V1e-2a T17, T18 | V1e-2a lane A2 |
| S53 (default, `--api-includes`), row 74; guard through local reads | V1e-2a T20 | V1e-2a lane A3 |
| S33, D606/D609, CI (`group_dirs` empty) | V1e-2a T13 | V1e-2a lane A4 |
| S48, S49, S53 (`check-upstream` variant), S69 (d), PT-C22 (`check-upstream`), CI-twin property (no exception, D684) | V1e-2b | V1e-2b |
| `cargo deny check`, `nix build .#pin-toolkit-static` | — | V1e-2a T3 (first), T37 (again) |

## 5. Carry-overs

| Carry-over (source) | Part |
|---|---|
| V1e-1b close-out: local `sources` paths (`Source::Local`), D480's note becomes a read (main spec l.2351) | V1e-2a (T14, T17; D658, D661) |
| V1e-1a close-out: local sources (`sources` paths, `group_dirs`, `git::read_at`); S42's default variant (D511, l.2334) | V1e-2a |
| V1e-1c D500: `<local>` failure texts come with local reads (V1e-1c plan §L L3) | V1e-2a (T19, D654) |
| M-G close-out 1: only `ProjectEnv.group_dirs` (listed trusted folders, D606, D609) for sibling trust (l.2361) | V1e-2a (T13, D647, D648) |
| M-G D537: under `--config` the chain is computed for `group_dirs` | V1e-2a (T13 uses it unchanged; lane A4 asserts) |
| M-G D593 / V1e-1b §J: a trusted group file's local `sources` path (accepted, noted) becomes a read | V1e-2a (T10, T14; lane A1 T26b reads a group-file entry; S31 itself is the sibling form) |
| V1e-1b close-out N1 / M-G close-out 2: widen VD44 for trusted-slot URL hosts bound in the global `[hosts]` (owner decision; V1e-1c plan §L L4: "decided with V1e-2") | §7 Q2; built in V1e-2b only if approved |
| M-R: each new switch adds `REMOTE_READ_SWITCHES`, `SWITCH_FIELDS`, `remoteReadSwitches` rows and a `hosts` function | V1e-2b (`check-upstream`) |
| V §10: CI-twin property: no exception for `check-upstream`, whose default is off in and outside CI (D684; V §10 rev. 6 removed rev. 4's exception) | V1e-2b (`ci_twin_check_upstream`) |
| R13 / V §10 coverage gap: `nix build .#pin-toolkit-static` with `gix`; `cargo deny check` | V1e-2a |
| V §10 coverage gap: real reftable and partial-clone repositories made by `git`, a real foreign-owned checkout | V1e-2a §J (human, once per `gix` upgrade) |
| M-G close-out 3–7 (`primary_source`, `repo-file` under `--config`, M-H citation, HM store links, N2/N4) | not V1e-2 (unchanged) |
| V1e-1a/1b tab-retry and memory carry-overs | V1e-1c / V1e-1d (unchanged) |
| D365 downstream `forwarded to downstream …` | V1f (unchanged) |

## 6. Decision ranges

V1e-2a D640–D659, its overflow (plan review, reviews) D660–D669 (the plan review used D660–D666); V1e-2b D670–D684, overflow D685–D694; D695–D699
taken by V1e-2a. V1e-1c uses D486–D500 and D610–D619; V1e-1d is reserved from D620 (D620–D639 left to it). A part that runs out
asks main for the next block; numbers are never reused.

Rebase rule: each part records BA at its T0 as a named commit (D343): main's tip after V1e-1c's merge (2a), the 2a
merge (2b). V1e-1c's `tests/anyway_residuals.rs` `local_reason_is_no_local_copy` asserts the `LOCAL_LATER` note for
`sources` local entries; 2a removes that note (D658), so 2a's T17 owns that permitted change, with every other test
that asserts it (D661, 2a plan §N).

V1e-1d (not planned yet; D499's yaml-tree drop, compact Value, multi-tag comment) also touches `run/pass/follow.rs`.
2a does not wait for it; whichever of 2a and 1d merges second rebases onto the other at its T0 and records that BA
(D343). Recommended: plan 1d from 2a's merge (plan review L8).

## 7. Open for main and the owner

- **Q1 `gix` (owner, already decided; accepted by main 2026-12-10).** The owner chose `gix` in Q2 (notes l.38: "owner condition 'only if evaluated as
  most suitable' → satisfied → gix"; VD40; R13 accepted the costs). Evidence (`git-lib-eval.md`): +121 crates,
  +860 KB stripped, 18 s clean build; licence tree MIT/Apache-2.0 plus `Zlib` (`zlib-rs`, `foldhash`; no non-Zlib
  backend); reftable is a silent miss in `gix` (we check `extensions.refStorage` ourselves), SHA-256 needs a feature we do
  not take (we check `extensions.objectFormat`); a foreign-owned repository is read with reduced trust (we check
  ownership first); musl static not built by the evaluation. Shell-out alternative: zero crates, +56 KB, but a `git`
  binary on PATH everywhere (the static-binary promise breaks), lazy fetch in partial clones unless `GIT_NO_LAZY_FETCH=1`
  (git ≥ 2.44), env hygiene. **Recommended: no new owner question; build with `gix`.** V1e-2a's T3 runs `cargo deny
  check` and `nix build .#pin-toolkit-static` before any code depends on `gix`; if the static build fails, the part stops
  and main asks the owner with that evidence (D642's seam keeps the switch to one file).
- **Q2 N1 widening (owner approved option B in V1e-2b, 2026-12-10).** Today a global `sources` URL whose host is neither the primary nor in the repository's
  `gitlab-hosts` is refused `host not enabled` although the global `[hosts]` binds it. Option A (keep VD44): documented
  as is. Option B (widen): for **trusted-slot** entries only, a host the global `[hosts]` binds with `kind = "gitlab"`
  and `remote-reads = true` counts as resolvable; credentials stay per host (D31), the gate and the host test unchanged;
  repository entries never widened. **Recommended: B in V1e-2b** (the user's own file names both the entry and the
  host; PD36 already trusts global `[hosts]` hosts for the projects API). Amends VD44/D40.
- **Q3** The split (two parts; static/deny in 2a) and the decision blocks above. **Recommended: as written.**
  Accepted by main (2026-12-10).
- The 2a plan's own questions are in its §L (ownership predicate, `<dir>` of a `sources` path, slots for local reads,
  path base, texts): accepted by main except the path base (non-canonical, review M5); the ownership relaxation (D648,
  §L L3) goes to the owner with Q2 (main asks).

The V1e-2a plan is `docs/plans/v1e2a-local-sources.md`.

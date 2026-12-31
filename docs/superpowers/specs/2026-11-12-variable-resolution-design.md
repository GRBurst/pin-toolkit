# Variable resolution, step 1 — design

Status: design, partly built (M-D and M-P built on branch `mdp`, D156–D182; M-C built on branch `mc`, D183–D214; M-O built on branch `mo`, D215–D242; M-R built on branch `mr`, D243–D279; §15.1 rows 2–5 and 5a marked built); revision 8.3.1 (review `design-review-r83.md` applied, 2026-11-19), approved by the owner (round 8, 2026-11-19) with rev. 8.3 (open questions answered, 2026-11-19; rev. 8.2 of 2026-11-15 and rev. 8.1 of 2026-11-14 before). Date: 2026-11-14 (rev. 8.3: 2026-11-19). Branch `vars` (revisions 1–3 read
df1 `fda6286`). V1 is built after G1 and the policy design's milestones; its zero-drift
**baseline** is the commit V1a starts from, which contains G1 and the M-P/M-O/M-C snapshot
changes (§15.1). Amends the main spec
`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` (called *the spec* below; §16 lists
every section it touches). *P §n* cites section n of the sibling policy design
`docs/superpowers/specs/2026-11-12-projects-policy-design.md`; *PDn* its decisions.

## Revision 8.3.1 (review r83, 2026-11-19): change log

Input: `.superpowers/sdd/2026-11-12-variables/design-review-r83.md` (approve-with-fixes). The orchestrator applies every finding as the reviewer proposes; H1 and M2 apply to every remote read, not only to hosts with `remote-read-paths`; L7 keeps `SHARED_SAAS_HOSTS = ["gitlab.com"]`. Decision numbers are kept; new decision VD76 (P: PD71). V's rows are R8.3.1-n; P's rows are P8.3.1-n (P's Rev. 8.3.1 section). Change table: `.superpowers/sdd/2026-11-12-variables/design-r83-changes.md` (section "Rev. 8.3.1").

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R8.3.1-1 | r83 H1: a moved project's redirect gets past `remote-read-paths` | no remote read follows a redirect (Files API, projects API, `check-upstream`); a 3xx is `is not read (<local>; project moved)`, a `verbose` note of class `follow`, no second request; the core lookups keep D71. VD76 (P PD71) | review; orchestrator (every remote read) | §6.1, §6.3, §9, §10 (unit row, mutations), §15.1 (rows 4, 11, 12), case row 91, VD76 |
| R8.3.1-2 | r83 H2: §9 still allowed `gitlab.com` by default | the host allow-list paragraph rewritten for P PD69 (no read to `gitlab.com` by default; how to allow it; CI) | review | §9 |
| R8.3.1-3 | r83 M2: compared path ≠ sent path | one parse into ASCII segments `[A-Za-z0-9_.-]+` (no `.`, `..`, empty, `%`), a failing path is `invalid project path`, the parsed value is matched and sent; `sources` URLs checked as written at validation | review; orchestrator (every remote read) | §6.1, §10, VD75, case row 91 |
| R8.3.1-4 | r83 L1: R8.3-5 named S69 variants (e)–(g) | corrected to S69 (a) and S70 (a)–(f) | review | R8.3-5 |
| R8.3.1-5 | r83 L3, L7, L8: R20 | the `gitlab.com` remedy superseded by P PD69; other multi-tenant primaries; namespace re-registration | review | §14 (R20) |
| R8.3.1-6 | r83 L6: test and milestone rows | the E2E row names S70 and the fixture `shared-primary`; §15.1 row 4 lists the typed `remote-read-paths` option | review | §10, §15.1 |
| R8.3.1-7 | r83 nit: decision count | VD1–VD76 in the introduction, §12 and the "When merged" paragraph | review | intro, §12, §13 |

## Revision 8.3 (open questions answered, 2026-11-19): change log

Input: the report `docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md` (40 items;
the orchestrator accepts every recommendation except where the owner decided otherwise). The ★ items 6, 11, 18 and 29 are **owner decisions (round 8, 2026-11-19)**, except the `remote-read-paths` key of item 18, an **orchestrator call (rev. 8.3), the owner may veto**. The designs are approved by the owner with rev. 8.3. Decisions and scenarios keep their numbers; a superseded text says
"(rev. 8.3)" and keeps its number. New decisions VD74, VD75. V's rows are R8.3-n; P's rows are P8.3-n (P's Rev. 8.3
section). Change table: `.superpowers/sdd/2026-11-12-variables/design-r83-changes.md`.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R8.3-1 | report item 10 (values echoed by V's diagnostics; K decision 19, D108) | `sources` notes name the entry and its layer, never the URL or the directory: S32, S64, the notes of §6.1 (`sources entry <P> (<layer> config) …`); `config show` still shows the value; a `sources` URL is validated like a helm alias (no userinfo, query or fragment). VD74. R8.2-6's "none prints a value" is superseded for these notes | report; decidable | §6.1, §9, §10, S32, S64, VD74 |
| R8.3-2 | report item 11 ★ (K D119: no `freeformType`) | `"repo-remote-reads"` gets typed Home-Manager options in M-R (P PD61, P §17), not the free-form `settings`; §18 call 9 and the §15.1 row 5a are superseded | **owner decision (round 8)** | §15.1 (5a), §18 (call 9), P PD61 |
| R8.3-3 | report item 5 (open item e) | §18 call 11 names the one constant `SECURITY_NOTICE` (P §12.1, P PD66) in place of "stays as it is" | report; decidable | §18 (call 11) |
| R8.3-4 | report item 6 ★ (open item f), P PD67 | the prompt rule uses `is_ci` (P §6.1 item 6): no prompt where `CI` is truthy; `CI_SERVER_HOST` is not a CI signal | **owner decision (round 8)** | §9 (prompt rule) |
| R8.3-5 | report item 18 ★ (the primary GitLab host allowed by default) | the primary is not allowed by default when it is a shared SaaS host (`gitlab.com`, P PD69); `remote-read-paths` narrows reads per host (P PD70, VD75); S69 (a) and S70 (a)–(f) (rev. 8.3.1, review r83 L1: corrected; rev. 8.3 said "S69 variants (e)–(g)"), case row 91 extended; VD71's allowed-host sentence and §18 call 6 revised | **owner decision (round 8)**; `remote-read-paths`: **orchestrator call, owner may veto** | S69, S70, row 91, VD71, VD75, §18 (call 6) |
| R8.3-6 | open items (a)–(g) of rev. 8.2 and the §18 entries | closed by report items: (a) 1, (b) 2, (c) 3, (d) 4, (e) 5, (f) 6, (g) 7; calls 1–5, 6a, 6c, 6d, 7, 8, 10, 12 and VD68 confirmed by items 12–25 (§18) | report | §18 |
| R8.3-7 | report items 1–4, 7–9, 12–40 (V side) | confirmed; no other V text change. V's names `--repo-remote-reads`, `--trusted-registry` and `PIN_TOOLKIT_GLOBAL_CONFIG` stay true: the exception rows of P PD64 give them | report | none |

## Revision 8.2 (K alignment, 2026-11-15): change log

Input: the config consolidation K (`docs/plans/k-config-consolidation.md`, §I.2; owner decisions
O1–O10 in `.superpowers/sdd/2026-11-14-config-review/owner-decisions.md`). This design's
decisions, numbers and scenarios are unchanged; only names in examples and cross-references
change, and the design states that the primary-host rule of P's CI paragraph applies. V's rows
are R8.2-n; P's rows are P8.2-n (P's Rev. 8.2 section). The full table of changes:
`.superpowers/sdd/2026-11-12-variables/design-r82-k-changes.md`.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R8.2-1 | K §D.1, D102, O2/O7: kebab-case everywhere | `image_exact` → `image-exact` in every example and scenario text (`[moved-tags]`, the env `PIN_TOOLKIT_MOVED_TAGS_*` as P §11.6 gives them); the migration references name the new keys; the old names stay where they describe the migration from | K; owner | scenario rows at l.454 (S62), l.2172, l.2351 (VD65); §15.1 notes at l.2501 and l.2528 |
| R8.2-2 | O1 (`--no-config` skips global and repo) | V names no `--no-config` rule of its own: its scenarios run with `--no-config` only as P's PT-G6 defines it. No change | owner O1 | none |
| R8.2-3 | K decision 20 (M1): a global `gitlab-host` is ignored in CI (`CI_SERVER_HOST` set) | the primary host is P §6.5's rule (D40 chain: `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > global file, outside CI > `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`); the chain sentence in §9 ("Nothing else is new") now names the global file's `gitlab-host` (outside CI) | K; P §6.5 | §9 (chain sentence) |
| R8.2-4 | review L8: `own-path-api` is top-level while the other `api-*` switches are under `plugins.gitlab-ci` | why stated in P §11.6 (it resolves `$CI_REGISTRY_IMAGE` for every plugin, VD67); V keeps the name | review L8 | P §11.6 |
| R8.2-5 | K D100, §F.1: defaults from `pin_core::keys` | V's `defaults::PLUGINS` and `defaults::RESOLVE_ANYWAY` are policy defaults and stay in `defaults.rs`; V names no registry default that moves | K | §8.10 (`defaults::RESOLVE_ANYWAY`), VD67 (`defaults::PLUGINS`) |
| R8.2-6 | K decisions 12, 14, 16, 19 (error-echo rule) | V's new diagnostics print names only (host, plugin, key, reason); none prints a value from a file or env. (rev. 8.3, R8.3-1: not true of the `sources` notes; superseded for them.) V adds no config error text | K | §10 (diagnostics), §6.1 |

## Revision 8.1 (2026-11-14): change log

Input: the review `design-review-r8.md` (verdict approve-with-fixes; M1, M2, L1–L9, nits) and
main's decisions on it (M1: a remembered `never` holds in every mode outside CI, the state file
is read in every mode and written only by prompts; M2: a loose project's own file is gated as
its repository file; L8: an env or CLI `deny` wins over a config `allow`; L3: the reviewer's
fix; L4: every remote-read switch by rule; calls 2 and 6 qualified). A small fix round: no new
decision number, no new scenario number (S67 gains variant (d)); revised decisions and texts
say "(rev. 8.1)". The gate, the state file and the host allow-list stay P's (P §9.10, §9.11);
P's rows are P8.1-n (P8.1-1 to P8.1-11). §0 summarises the round in one paragraph; §18 lists
the revised and qualified calls; no owner question is open.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R8.1-1 | review M1: a remembered `never` stopped applying when the mode was not `ask-once` | P (P8.1-1): outside CI the state file is read in every mode and written only after a prompt's `a`/`v` (and by `state prune`); a remembered `never` decides after the declarative entries and before the mode, in every mode; an `always` only under `ask-once`; the no-terminal warning names an `allow` entry (this repository) and env/flag (this run, every project). V: the §9 gate text, R20; designer's call 4 revised | review; main (`never` in every mode outside CI; read in all modes, written only by prompts) | §2 (CI note, S68), §9, §12 R20, §15.1 (5a), §18 call 4 |
| R8.1-2 | review M2: a loose project below a trusted folder was never gated | P (P8.1-2): its own `.pin-toolkit.toml` is gated as that project's repository file, while it stays a group layer for the repositories below it; identity without git = (canonical root, no origin). V: the untrusted-input constraint, §9, VD71, R20; call 1 gains it | review; main (gated as that project's repository file; identity without git) | §3, §9, VD71, §12 R20, §15.1 (5a, 6), §18 call 1 |
| R8.1-3 | review L8: an env or CLI `deny` could not override a declarative `allow` | P (P8.1-3): an env or CLI `deny` wins over `allow` entries (CLI > env > global holds for the gate); a global-file `deny` still yields to them. V: §9; call 2 qualified | review; main | §9, §15.1 (5a), §18 call 2 |
| R8.1-4 | review L3: an anonymous `[hosts]` entry counted as "bound" | P (P8.1-4): "bound in the global `[hosts]`" (P §11.2 step 3, PD36, `Trust.gitlab_server`) = an entry with `token-env` or `registry`; `remote-reads = true` alone only allows reads. V: §6.5's `CI_REGISTRY_IMAGE` row, §9; call 6 qualified | review; main (the reviewer's fix) | §6.5, §9, §18 call 6 |
| R8.1-5 | review L4: the gate's switch set was closed at five | every remote-read switch by rule: P's `REMOTE_READ_SWITCHES` (P8.1-5), the five of VD66 today and `api-templates` (VD51) once built | review; main (every switch by rule) | §3, §9, VD71, §15.1 (5a), §18 calls 1, 6 |
| R8.1-6 | review L6: the pre-scan token `CI_REGISTRY` also matched `CI_REGISTRY_USER`/`CI_REGISTRY_PASSWORD` (`docker login` scripts), so with `own-path-api` on almost every pushing pipeline made the projects request | the caller's pre-scan looks for `CI_REGISTRY_IMAGE` and `CI_REGISTRY` as **whole names** (no `[A-Za-z0-9_]` byte on either side); S67 (d), two planted violations | review; designer (whole names; scanning only target uses rejected: a target can read `$CI_REGISTRY` through a variable) | §5.3, §5.4 step 2b, S67, §10, VD72, §15.1 row 9, §18 call 8 |
| R8.1-7 | review L9: the default host set omitted D40's `gitlab.com` fallback | P (P8.1-10): stated in P §9.11 and the README. V: §9, R20; call 6 | review | §9, §12 R20, §18 call 6 |
| R8.1-8 | review L1, L2, L5, L7 | P only (P8.1-6 to P8.1-9): the Home-Manager `registry` pattern valid in Nix; the hint prints the module form; `own-path-api` left out of the prompt when step 1, 2 or 2b gives the path; the README says what identity does not cover, `state export` marks stale roots, root prefixes deferred (P §19) | review; designer (prefixes deferred) | P |
| R8.1-9 | review nits | §18 call 4: `state forget` (P §19), not `config forget`; §10's gate property: "set to that outcome by env or CLI" (the flags are presence-only, T-D8); §3's "Untrusted input" row on one line (a line break split the rendered table) | review | §3, §10, §18 |

## Revision 8 (2026-11-14): change log

Input: owner round 7 (`notes.md`, "Owner decisions round 7": O-3 = yes with a personal gate,
O-2 = yes, global only, with a per-host allow-list for remote reads, both L10 readings
confirmed) and main's calls on the gate (four prompt answers; remembered answers are state, not
config; a declarative list in the global config; a hint after a remembered answer). New calls
VD71–VD73; revised calls say "(rev. 8)". New scenarios S67–S70 (S70: rev. 8.3); new case rows 89–92; new
milestone M-R (row 5a of §15.1). P's rows are P8-n (P8-1 to P8-10); the gate, the prompt, the
state file and the host allow-list are designed there (P §9.10, §9.11, PD56–PD59). §18 lists
this revision's designer's calls for the owner's veto; no owner question is open.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R8-1 | O-3 (review M3) | a repository's `.pin-toolkit.toml` may turn on the five remote reads, as rev. 6 designed; each `true` it adds (a switch on with it, off without it) passes the personal gate `[repo-remote-reads] mode = "allow" \| "ask" \| "ask-once" \| "deny"` (default `allow`; global file, env, CLI; refused in group and repository files; P §9.10). The pass sees each switch **after** the gate and never asks: a `true` not applied arrives `false`, so its rows and reasons are the rows of the switch off. The prompt, the hint and the gate's lines go to stderr only; stdout and JSON depend on the gate's outcome, never on whether a prompt was shown | owner (yes; four modes; default `allow`; CI can set it); main (non-interactive = not applied with a warning naming env and flag; answers; state file); designer (V side: values after the gate, no terminal in the pass) | §3, §5.3, §5.4 step 2b, §9, VD66, VD71, S68, row 92 |
| R8-2 | review M3 | not a config error; a stated residual risk: the README's "Remote reads" text (P §12.3) says what a cloned repository can turn on under `allow`, to which hosts, and how to be asked instead | owner (O-3 yes); designer (text, in P) | §12 R20, §16 README |
| R8-3 | O-2 | global `[hosts."<gitlab host>"] registry = "<host[:port]>"` (P §11.2 step 2b, PD59) gives `$CI_REGISTRY_IMAGE` offline on self-managed GitLab; `$CI_REGISTRY` becomes the `host[:port]` part of the derived own path wherever that path is known (revises VD21); a downstream X's path also comes from step 2b (offline) | owner (yes, global only); designer (`$CI_REGISTRY`, downstream, pre-scan token) | §6.5, VD21, VD22, VD60, VD67, VD72, S67, rows 89, 90 |
| R8-4 | O-2, owner addition | per-host allow-list for remote reads (P §9.11, PD58): a read of kind K to host h is made iff switch K is on (after the gate) **and** h is allowed: the primary GitLab host (D40) unless its entry says `remote-reads = false`, plus every global `[hosts]` host with `remote-reads = true`. A read to another host is not made: `… (<local>; remote reads to <host> are not allowed)`, a `verbose` note, class `follow` | owner (an allow-list per host); designer (a boolean, not a list of kinds; primary allowed by default; texts) | §5.3, §5.4 step 2b, §6.1, §6.3, §8, §9, VD71, S69, row 91 |
| R8-5 | L10 | both readings confirmed: VD65's use-site form stays inside round 1; the owner's "components" is case D. §5.9 now says plainly that use-site pins are configurable (each resolve-anyway case: key + regex, default off; use-site literals: `where = "literal"` rules). No new switch | owner (confirmed); designer (no real gap found; one corner deferred, §17) | §5.9, VD73, §17 |
| R8-6 | milestones | M-C builds the `[hosts]` keys `registry` and `remote-reads`; new **M-R** (after M-O) builds the gate, prompt, hint and state file; V1c `$CI_REGISTRY` (VD72); V1e-1, V1e-2 and V1f put their switches through M-R's gate and their reads through the host test; V1g the README text | designer | §15.1; P §17 |
| R8-7 | open lists | O-2, O-3 and L10 leave §14 and §18; §18 lists rev. 8's designer's calls; §17's registry row is struck | designer | §14, §17, §18 |
| R8-8 | owner round 7 addition (state → Home Manager) | P only (P §9.10, PD60): `pin-toolkit state export [--format toml\|nix] [--all]` prints remembered answers not yet in the configuration (TOML blocks, or a Home-Manager module); `state prune` removes those the configuration holds; `config show` counts the rest; the hint names `state export`. Built in M-R | owner; designer (P8-9) | §9, §15.1 (5a), §18 |
| R8-9 | main: the M6 module's `[hosts]` is strict | P only (P §17, PD61): M-C adds `registry` and `remote-reads` to the module's typed host submodule; `[repo-remote-reads]` stays in the free-form `settings` (M-R check cases) | main; designer (P8-10) | §15.1 (4, 5a), §18 |

## Revision 7 (2026-11-13): change log

Input: the Opus review `design-review-r6.md` (H1, M1–M4, L1–L10) and main's decisions on it;
`notes.md` stays authoritative. New calls VD69, VD70; revised calls say "(rev. 7)". New case
rows 87, 88. No new scenario numbers: S42, S55, S60–S62 and S66 gained variants. Open for the
owner: §18 (O-2, O-3, two L10 points); nothing in it is applied. P's rows are P7-n (P7-1 to P7-10).

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| R7-1 | H1: a resolve-anyway pin without a comment turns every variable bump into a "moved tag" verdict of the M4b-3 moved-tag guard | each use-site pin also writes a trailing comment `  # <composed tag>` (the human-readable part of the pin rule); a later run compares it with the composed tag: different = a bump = a normal re-pin of digest and comment, same tag and other digest = a moved tag. The pins are **not** classed `floating`. Without the comment (user removed it) the guard's verdict applies | main | §5.7, §5.9, §5.4 step 6, VD65, S55, S62, rows 76, 87 |
| R7-2 | M1: groups were per use; a template, anchor or `!reference` shared by jobs is one site with one scalar | groups are per **site**, formed when every group with a use at the site is dissolved; rule 4 runs across jobs; one pin per site | main | §5.4 step 4a, §5.6, VD69, S61 (e)(f), row 88 |
| R7-3 | M2: case E (a definition in a followed file read over the API) was a second path next to the group | case E is one more **outcome** inside the use's group; the checks of cases A–D still apply | main | §5.4 step 4a, §5.9, VD64, VD69, S60 |
| R7-4 | M4 (a): `unresolved (tag moved: …)` had no `reason_class` | new class `moved` (hint: verify the move, re-run with `--accept-moved`); `unresolved (releases: …)` is `error`; a warn-level move is a warning of class `moved` | main | §8, VD56 (P §10.6), VD70 |
| R7-5 | M4 (b): the guard's settings had no place in the policy design's migration, defaults and layers | P's §8.6 (migration), §7.1 (defaults, one module), §11.6 (layers) and §17 (M-O extends M4b-3's `-v`); this document adds no setting | main | §5.7, §15.1 (M-O); P7-2, P7-3 |
| R7-6 | M4 (c): the Releases API list is a core lookup, which the no-request properties did not allow | stated as a core lookup (same host, client and credentials as the tag list, only under `--update` with `min-age-days > 0`); the same-host property covers it | main | §3 Performance, §5.4 step 5, §10, VD63, VD66, S63 |
| R7-7 | L1 | case E: the digest stays but is unchecked (VD5 skips the use again); the README tells users to remove it | review | §5.9 |
| R7-8 | L2 | `<local>` = `no local copy` or the first local failure (`local copy <dir> has no <ref>`, `… uses reftable`, `… is a SHA-256 repository`, `… lacks an object (partial clone)`, `… is owned by another user`) in the "not read" reasons | review | §6.1, §6.3, §5.4 step 2b, rows 82, 84 |
| R7-9 | L3, L8 | P only: P §11.4 (`trust-gitlab-registry` has no effect locally on self-managed without `own-path-api`; a note says so), P §8.10 (anchored `-match` next to the guard's unanchored rules) | review | P7-6, P7-8 |
| R7-10 | L4 | case A names the differing-styles outcome (VD35) | review | §5.9 |
| R7-11 | L5 | an error in `Use::splice_end` skips only that site (class `policy`) | review | §5.4 step 4a, VD69 |
| R7-12 | L6 | `resolved_anyway` is an array of every case key that applied; the human suffix lists them | review | §5.9, §8, VD65 |
| R7-13 | L7 | the A3 note is keyed by (site, name, reason); the "found" reading stays the designer's call | review | VD68, §8, row 86, S66 |
| R7-14 | L9 | "no default depends on CI" overstated: P's PD33 (group config ignored in CI) and PD44 (global config in CI only when named) still do | review | §2, §10; P7-9 |
| R7-15 | L10, M3 (= O-3), O-2 | **not applied**: VD65's form and the case D mapping are main's call; O-3 and O-2 wait for the owner. Each is listed with the reviewer's recommendation and what changes | main | §18, §14 |

## Revision 6 (2026-11-13): change log

Input: owner round 6 (`notes.md`): both designs approved with three additions, A1 (resolve
anyway), A2 (remote resolution off by default, local only), A3 (a verbose notice per variable
not resolved), and O-1 = yes. New calls VD64–VD68; revised calls say "(rev. 6)". New section
§5.9; new scenarios S55–S66; new case rows 76–86; open questions O-2, O-3 (§14). P's rows
are P6-n.

| # | Input | Change | By | Where |
|---|---|---|---|---|
| R6-1 | A1 | **Resolve anyway**: five skips that could be resolved but may break something elsewhere (different artifacts, other readers, definition outside the run, definition in a followed file, unseen include) each get an on/off key and a `-match` regex in `[pin.resolve-anyway]` (P §8.10); defaults off and empty. A matching variable is pinned **at each use site, keeping the variable** (`…/app:$TAG@sha256:<d>`); the definition and every text a push target or script reads stay unchanged. One table of cases (§5.9), the cases that are not offered and why; step 4a of the pass | owner (pattern, defaults); main (use-site form); designer (case set, "every applicable case" rule, names matched) | §0, §2, §5.2, §5.4, §5.6, §5.9, §6.8, §8, §9, §10, §12, VD64, VD65, §15.1 |
| R6-2 | A1, S4 | a definition cannot hold two digests: each use site gets its own digest; GitLab leaves `image:`/`services:` to the Runner, whose `os.Expand` ends a name at `@`, so `…/app:$TAG@sha256:A` runs `…/app:1.2.0@sha256:A` (research §5); a later run maintains the pin as an ordinary use-site literal | main; designer (checked against research §5) | §5.9, VD65, S55, S62 |
| R6-3 | A2 | Every remote read made only to resolve variables has a switch, default off: `api-includes` (Files API for followed includes without a local copy, S22), `api-sources` (`sources` URL entries), `api-downstream` (downstream roots over the API), `check-upstream` (now off everywhere), `own-path-api` (projects API for the own registry path). There is no refs API read. Registry lookups and the ref resolution of a pinned reference are unchanged. Defaults: a run makes no GitLab API request for resolution; each read that is off skips with a reason and a `verbose` note, no warning | owner; designer (names, outcomes) | §0, §2, §3, §5.3, §5.4, §6.1, §6.3, §6.5, §6.8, §7, §8, §9, §10, §12, VD58, VD60, VD66; P §9.9 |
| R6-4 | A2, O-1 | `check-upstream` defaults off in and outside CI (supersedes round 5's "on outside CI"); the global config may set it (O-1 closed: yes) | owner | §6.1, §9, VD58, §14, S48, S49 |
| R6-5 | A2 | `$CI_REGISTRY_IMAGE` in a local run on a self-managed host is unknown unless `own-path-api` is on; gitlab.com (offline) and GitLab CI (job value) unchanged; the git origin gives the path but not the registry host, so it alone does not suffice; a registry key per GitLab host is open (O-2) | designer | §6.5, VD60, VD67, S50, S65, §14 |
| R6-6 | A3 | At `verbose` (`-v`, or the existing `verbosity = "verbose"`; no new key, P PD51) one note per variable found but not resolved, with the reason; default output and JSON unchanged | owner; designer (no key, what "found" and "resolved" mean) | §5.4, §8, VD68, S66 |
| R6-7 | A2 | Scenarios that need a remote read now name the switch they run with; each gets a default variant without a request (S22–S24, S28–S30, S32, S38, S39, S41–S44, S46–S50, S52–S54) | designer | §2, §10 |
| R6-8 | milestones | M-C builds `own-path-api`; V1d resolve anyway (cases A–C) and the A3 notes; V1e-1 `api-includes`, `api-sources`, cases D and E; V1e-2 `check-upstream` off and global; V1f `api-downstream` | designer | §15.1; P §17 |
| R6-9 | owner round 6 | Open for owner: O-2 (a registry host per GitLab host, which reopens the closed Q3), O-3 (may a repository file turn remote reads on) | designer | §14; P §16 |

## Revision 5 (2026-11-13): change log

Sources: the design review `design-review-r4.md` (M1–M3, L1–L9) and main's decisions on
it; `notes.md` stays authoritative. New calls: none; revised calls say "(rev. 5)". New
scenarios S53, S54; new case rows 73–75; open question O-1 (§14). P's rows are P5-n.

| # | Finding / decision | Change | By | Where |
|---|---|---|---|---|
| R5-1 | r4 M1 (a): a repository-layer `sources` URL redirected an address written in a followed file | a repository-layer `sources` URL applies only to an include or trigger written in this repository's own files (run or context files), never to an address written in a followed file; there only global and trusted-group entries apply (`Want.in_followed_file`, `Source::GitLab.from_repo`). S47 variant (a), row 73, property, planted violation | main (reviewer's fix) | §2, §3, §5.3, §5.4, §6.1, §6.3, §9, §10, §12 R12, VD59; P §6.2, §11.1, §11.6 |
| R5-2 | r4 M1 (b): a file read from a `sources` path kept the repository-chosen §6.5 server as its file host | a file read from a local copy has the copy's **origin host** as its file host (for automatic candidates that is the include's host anyway); `check-upstream` asks that host. S53, row 74, planted violation | main (reviewer's fix) | §5.3, §5.4, §6.1, §10, VD48, VD58, VD59 |
| R5-3 | r4 M2 | the baseline is the commit V1a starts from (it contains G1 and the M-P/M-O/M-C snapshot changes); R4-22's "G1 merge commit" reverted; the S8 note stays | main | header, VG4, S14, §14 Q6, §15.1; P header |
| R5-4 | r4 M3: a downstream pipeline used the parent's project values | a downstream pipeline X is evaluated with X's own computed `CI_*` values (project values from X's path, server values from X's file host); X's `$CI_REGISTRY_IMAGE` is known only where VD60's rules compute it for X without the job env or an API request, i.e. offline on gitlab.com (X naming this project itself gets this project's value); otherwise `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (<reason>))`. No projects API request for X. S54, row 75, planted violation | main; designer (no API step for X: a CI run cannot ask it, so local and CI runs would differ, VD22) | §5.4, §6.3, §6.5, §6.8, §10, VD52, VD60 |
| R5-5 | r4 L3 (first part) | `check-upstream`: an API answer 401/403/404 from a file host with no bound credential reads the local copy with a `verbose` note instead of a warning; the file-404 vs project-404 question is left to the builder (§15) | designer | §6.1, VD58, §15 |
| R5-6 | r4 L4 (optional owner question) | `check-upstream` in the personal global config: open question **O-1** with a recommendation; not decided | main | §14 |
| R5-7 | r4 L5 | orphan note: `1 variable` (count-dependent noun); suppressed with the summary (`--no-summary`, `quiet`), as the owner's switch suppresses the whole report | review; designer | S51, VD61; P §10.6 |
| R5-8 | r4 L7 | D-numbers are assigned when the decisions are merged into the spec, in merge order (P's PDs first, as M-D…M-G land before V1); no fixed "D74" | review | §13, §16; P header |
| R5-9 | r4 L8 | V1e-1 reads no local path: S27's repository-layer error moves to V1e-1; a global or group local path is ignored with a `verbose` note until V1e-2 | review | §15.1 |
| R5-10 | r4 L9 | VD62 also covers `parse_use` error texts, YAML errors of followed files and occurrence descriptions (label, line, key path; never a followed value); S28 variant with the marker in an unparseable followed value; planted violation | review | VD62, S28, §10 |
| R5-11 | r4 L1, L2, L6 | P only (PT-G11 and the CI notes; `Trust.gitlab_server` bound to the primary or a global `[hosts]` host; M-D row) | review | P |

## Revision 4 (2026-11-13): change log

Sources, in authority order: the owner's round 5 in `notes.md`; the design review
`design-review-r3.md` (H1, M1–M4, L1–L10, nits); `open-questions-r3.md` (every
recommendation accepted, round 5); main's note on G1 (its own branch and plan,
`docs/plans/g1-include-components.md`). New calls are VD58–VD63; revised calls say
"(rev. 4)"; VD1–VD57 keep their numbers. P's rows are P4-n. *designer* = a designer's call.

| # | Finding / decision | Change | By | Where |
|---|---|---|---|---|
| R4-1 | H1 (a); owner round 5 | the resolve set `{primary} ∪ gitlab-hosts` is repository-widenable and no trust signal; the derived own path is asked of GitLab only on the primary or a global `[hosts]` host (P PD36). Fixture `exfil-derived-path` (S46) with planted violation; property: no projects API request to another host | owner, review | §2, §3, §5.4, §6.5, §9, §10, §12 R12, VD47 |
| R4-2 | H1 (b, c) | **file host**: a followed file's addresses go only to the host it came from; a nested `component:` naming another host is unreadable. S47, row 70, property, planted violation | designer | §5.1, §5.3, §6.1, §6.3, §6.6, §9, §10, VD59 |
| R4-3 | M1; owner round 5 | the follow phase also fetches for a pipeline with a run-file definition (downstream: a forwarded run-file name). S39 reworded; S44, S45; rows 68, 69; planted violation | owner, review | §5.4, §6.3, §6.8, §10, §12 R10, VD55 |
| R4-4 | M2; owner round 5 ("local copy preferred, a setting to check upstream") | `check-upstream` (key, `PIN_TOOLKIT_CHECK_UPSTREAM`, `--check-upstream`); default on outside CI, off in CI; branch-like refs ask the API first, fallback with a warning; tags/SHAs local first. S48, S49; R16 | owner; designer (surface, CI default reading, branch-like test) | §5.3, §5.4, §6.1, §7, §8, §9, §10, §12, VD58; P §9.8 |
| R4-5 | M3; owner round 5 | `pin.own` (P PD45) changes `whose` only; it never makes a destination safe. S52, row 71, planted violation | owner; designer (layers) | §9, §10; P §8 |
| R4-6 | M4; owner round 5 | in CI the global config is read only when named (P PD44); CI-twin property exceptions restated; S49 names it | owner | §2, §9, §10 |
| R4-7 | owner round 5 (`$CI_REGISTRY_IMAGE`) | `$CI_REGISTRY_IMAGE` = P's derived own path, computed by the caller when a file of the pass contains the name; the rev. 3 sentence "never becomes the value" reversed; `<why>` gains `own registry path unknown (<reason>)`. S50, row 67, R17 | owner; designer (pre-scan) | §5.3, §5.4, §6.5, §6.8, VD21, VD22, VD60 |
| R4-8 | Q7 (owner round 5: defer) | consumers still not searched; the end-of-run summary notes definitions pinned in files no pipeline here includes (not in JSON). S51, row 72 | owner; designer (form, no JSON) | §5.4 step 10, §7, §8, §14, §17, VD61 |
| R4-9 | Q8 (accepted) | child pipelines through VD52's scope planned as V2a after V1g | owner | §6.3, §11, §15.1, §17, VD19 |
| R4-10 | Q9 (accepted) | `template:` later via the Templates API under the leak guard; clearer not-followed warning; `remote:` stays not followed | owner | §2, §6.1, §11, §17, S40, VD51 |
| R4-11 | Q10 (accepted) | VD57 confirmed | owner | VD57 |
| R4-12 | Q11 (accepted) | name `send-followed-text` kept; reason `text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway)` | owner | §5.4, §6.8 row 61, S28, VD47; P §10.6 |
| R4-13 | L1 | `branch: B` reads only B (missing → unreadable, trigger job a reader); no `branch` → default branch. S38 variant | review | §6.3, VD52 |
| R4-14 | L2 | "disabled kind" := `Policy::kind_off`; its uses are occurrences `(pinning off by <rule>)`; the "kind service (disabled)" form removed | review | §5.1, §5.2, §5.4, VD9; P §8.5 |
| R4-15 | L3 | followed text reaches rows, reasons, JSON and debug lines only for groups that were looked up; else the use site's text as written; the guard reason names `a host named in <label>` when the host is followed text. S28 extended, property, planted violation | review; designer (extension to debug lines and the host) | §5.1, §5.4, §8, §10, VD62 |
| R4-16 | L4 | VD47 cites `Trust::ours` only; the components/project-includes clause dropped | review | VD47 |
| R4-17 | L5 | `send-followed-text` warns whenever it is on, also when nothing was sent. S30 | review; designer (two texts) | §5.4 step 10, §6.8 row 62, §9; P §11.5 |
| R4-18 | L7 | `Skip { class, text }` set where a skip is created (`Failed.reason`, `Definition.frozen`, `Plan.reason`); the builder's mapping table removed | review | §5.2, §15, VD56; P §10.6 |
| R4-19 | L8 | one parse per group: `Plugin::Parsed`, `parse_use`, `location(&Parsed)`, `resolve_use(…, &Parsed)`; property request host = location host | review; designer (associated type) | §5.3, §5.4, §10, VD63 |
| R4-20 | L6, L9, L10 | P only (PD46, §11.1 rows, PD13); §3 "untrusted input" row here | review | §3; P |
| R4-21 | nits | V1a needs M-O (not M-G); V1e split into V1e-1 (API follow with the guard, so the guard ships with the first milestone that follows anything) and V1e-2 (local sources); P's nits in P4-15 | review | §15.1 |
| R4-22 | main (G1 has its own branch and plan) | V1's baseline is the G1 merge commit (was: the commit V1a starts from; rev. 1–2: `fda6286`); V1c's computed component host replaces G1's `skipped (templated host)` in both forms (root `component:` and `include: - component:`); V's decisions become D74+ (G1 takes D73) | main | header, VG4, S8, §6.6, §6.8 row 37, §10, §13, §14 Q6, §15.1, §16 |

## Revision 3 (2026-11-12): change log

Sources, in authority order: the owner's rounds 3 and 4 in `notes.md`; the design review
`design-review.md` (H1, H2, M1–M10, L1–L11, nits); the policy answers
`open-questions-policy.md`; the research `owner-questions-research.md` and `git-lib-eval.md`
(all in `.superpowers/sdd/2026-11-12-variables/`). *designer* = a designer's call, listed in
§13 for the owner to overturn by number.

| # | Finding / decision | Change | By | Where |
|---|---|---|---|---|
| R3-1 | H1 (exfiltration through `sources` + `!reference`) and owner Q1 (leak guard) | (a) local paths in `[plugins.gitlab-ci.sources]` only in the global config or a trusted group config; a repository config may name URLs only (VD48). (b) A local source must be a git checkout whose origin path is the project (VD48). (c) **Leak guard**: a use whose composed text holds text from a followed file is looked up only if its destination is a trusted registry, or with the opt-in `send-followed-text` (one warning per run); else `skipped (… (leak guard))` (VD47). Exfil fixtures S27, S28 with planted violations | owner, review | §2, §5.4, §5.6, §6.1, §9, §10, VD47, VD48 |
| R3-2 | H2 (a checkout read at its working tree, not at the include's ref) and owner Q2 (gix approved) | local sources are read from git objects at the ref with `gix` (no subprocess): `refs/tags/R` → `refs/remotes/origin/R` → `refs/heads/R` → full SHA; no ref → `refs/remotes/origin/HEAD`; not found → next source (API at the ref). No working-tree fallback (VD57). Reftable, SHA-256 and missing objects → next source (VD50) | owner, review, designer | §3, §5.3, §5.4, §6.1, §7, VD40, VD50, VD57 |
| R3-3 | gix ownership (`git-lib-eval.md`) | a checkout not owned by the current user or root is no local source unless it is a direct child of a listed `trusted-groups` folder (D648) (as git's `safe.directory`) | designer | §6.1, VD49 |
| R3-4 | owner round 4 Q4: downstream pipelines | `trigger: project` downstream pipelines are followed like includes; **the reader rule** is stated once (§5.6, VD53): only non-pull reads block; a downstream pull of the same artifact is a use like any other | owner, designer (depth, CI path) | §5.6, §6.3, §6.8, VD19, VD52, VD53 |
| R3-5 | owner round 3 Q3, review M3 | the project pass runs whatever the variable classes are; with both off, use-site literals such as `image: $REG/app:1.2` are still pinned and definition groups get `skipped (pinning off by …)`. S16 rewritten | owner | §2, §9, VD34 |
| R3-6 | M1 | a sibling checkout is found among the children of the project's trusted group folders (P §9.2 `group_dirs`), not only among the run's repositories; S33 | review | §6.1, VD39 |
| R3-7 | M2 | uses in include entries (component, project + `ref`) read no CI-file variable, so an unreadable or unfollowed include does not skip them; S34 | review | §6.1, VD5 |
| R3-8 | M4 | groups are formed first, then each use is decided; a group whose uses are all `off` gets one `skipped (pinning off by …)` row at its edit site; a mixed group is skipped naming the `off` use; S35 | review | §5.4, §5.6, VD35, VD38 |
| R3-9 | M5 | `follow` cites PD24 (`PIN_TOOLKIT_FOLLOW`, `--no-follow`); S24 covers key, env and flag | review | §9, §16 |
| R3-10 | M6 | one merged milestone order with acceptance scenarios per milestone; baseline = the commit V1a starts from | review | §15.1 |
| R3-11 | M9 | anti-goal reworded: same checkout, configuration **and readable inputs** ⇒ same result; README: `CI_JOB_TOKEN` allowlist; the unreadable-include warning carries the D45 hint | review | §2, §6.1, §16 |
| R3-12 | M10 (a) | `remote:` and `template:` includes are not followed in this version: their pipelines' variable uses are skipped with a warning (VD51; §17 Deferred) | review | §6.1, §6.8, VD51 |
| R3-13 | L1, L2, L3, L4, L5 | P cited by section number; one pass per project, then per plugin (P §5.9); warnings for followed files dedup on (label, message), no line; `uses[].external`; `whose` of a project include uses the §6.5 server (PD38) | review | header, §5.4, §8, VD56 |
| R3-14 | L6, L8, L10 | size and node budget for followed YAML (VD54); a `sources` URL whose host is not in the resolve set makes the include unreadable with a warning, not a fatal config error (VD44); includes are fetched only for pipelines with a `$` target use (VD55) | review | §5.4, §9, VD44, VD54, VD55 |
| R3-15 | L11 | consumers are still not searched; the owner answered with downstream following (R3-4); consumer search is deferred (§17) and stays an open question (§14) | owner, review | §7, §14, §17 |
| R3-16 | owner round 4: trusted registries, end-of-run summary, `--help`/man page, central defaults | owned by the policy design (P §11, §10.6, §12, §7); this document uses its safe set (VD47) and adds `reason_class` (VD56) | owner | §8, §9 |
| R3-17 | owner round 4 Q5 (group configs in CI) | in CI no group folder is used as a source either (P §6.1, PD33); the CI-twin property is restated | owner | §6.1, §10 |
| R3-18 | review nits | new scenarios S27–S43, case rows 58–66, planted violations; reasons for leak-guard and downstream skips fixed verbatim | designer | §2, §6.8, §10 |

New calls are VD47–VD57; revised calls say "(rev. 3)". VD1–VD46 keep their numbers.

## Revision 2 (2026-11-12): change log

Sources: the owner's round-2 and round-2b decisions in `notes.md` (authoritative), the builder
check `builder-check.md` and the answers in `open-questions.md` (all in
`.superpowers/sdd/2026-11-12-variables/`). *owner* = decided by the owner; *orchestrator* =
decided by the orchestrator, the owner did not object. The sibling design
`docs/superpowers/specs/2026-11-12-projects-policy-design.md` (*the policy design*) owns four
topics, which this document references by section name and does not redesign: **Project
boundary** (each git repository is a project; the group config layer), **Pinning categories**
(one rule table: what / where / whose / style / updates), **Defaults** (the one central defaults
table), **Verbosity and warnings** (quiet / default / verbose / debug).

| # | Change | By | Where |
|---|---|---|---|
| C1 | External includes (`project`, `component`, `remote`, `template`) are **followed** (read) by default (`follow`, default on). Sources: `[plugins.gitlab-ci.sources]`, a checkout in the run whose git remote names the project, the GitLab API at the include's ref. Followed files are read-only context. An include that cannot be read prints a warning and skips every variable use of its pipeline, naming the include. Replaces "external includes are opaque" | owner (Q1) | §6.1, §6.6, §6.8 rows 43–47, §7, §12 R1, VD5–VD7, VD39–VD46 |
| C2 | Orphan files that other projects consume stay pinnable; consumers are not searched | owner did not object | §7, VD4 |
| C3 | Each edit site has a class: `literal`, `variable` (the definition holds the whole reference) or `variable-part` (it holds part of it). The two variable classes are `where` values of the policy design's rule table and are **both on by default** (round 2b overrides round 2's "`variable-part` off") | owner (2b) | §5.5, §5.6, §9, VD33–VD35 |
| C4 | Reader rule: a textual `$VAR` read outside the reference still blocks the write. A definition that reads `$D` and is read only by pulled references is part of the same reference (`IMG: "$REG/app:$TAG"`). Any other definition that reads `$D` is a reader (`PUSH_ARGS`), and so is one that nothing in the files reads (it is read through the environment). Readers that only use the environment (`make`, `./build.sh`, testcontainers) become a README caveat, with the hint to switch `variable-part` off | owner (2b), orchestrator | §5.6, §12 R9, VD36 |
| C5 | Values a local run cannot compute (self-managed `CI_REGISTRY`, `CI_DEFAULT_BRANCH`) are unknown in CI too: the CI job env is no longer read | orchestrator | §3, §5.3, §6.5, VD21, VD22 |
| C6 | The live CI Lint oracle is opt-in and does not gate | orchestrator | §10 |
| C7 | A use whose composition fails still blocks every definition it reached | orchestrator (builder gap) | §5.2, §5.6, VD37 |
| C8 | One project pass per (plugin, git repository) | orchestrator (builder gap) | §5.4, §7 |
| C9 | A conflict (`unresolved`) is reported before context, frozen and reader skips | orchestrator (builder gap) | §5.6, VD38 |
| C10 | Q2: `schema_version` stays 1 | owner | §8 |
| C11 | Q3: no keys for a self-managed registry or a relative URL root now | owner | §9 |
| C12 | Q4: the opt-out is the two variable categories (no separate `variables` key), plus `PIN_TOOLKIT_VARIABLES` and `--no-variables` | owner | §9, VD31, VD34 |
| C13 | Q5: no `pipeline-roots` key; the root definition is no longer circular | owner | §6.1, VD4 |
| C14 | Q6: G1 first, as its own milestone, literal hosts only; V1 adds the computed host. The spec's C3b wording on `$CI_SERVER_FQDN` is amended to VD23 | owner | §6.6, §15, §16, VD23 |
| C15 | Error fixed: §9 said the opt-out could be set in "any layer", but the global file has no `[plugins]` table | builder | §9 |
| C16 | New scenarios S17–S26; fixtures, properties and planted violations for C1–C9 | designer | §2, §10 |
| C17 | Each default named here (`follow`, the `variable` and `variable-part` categories) lives in the policy design's central defaults table. This document states values, not where they are coded | owner (2b) | §9 |

VD numbers are stable: a revised call keeps its number and says "(rev. 2)"; new calls are
VD33–VD46. Open questions Q1–Q6 are closed (§14). (Rev. 3 cites the policy design as *P §n*
instead of section names; the four topics it owns are P §5 and §9.1 (project boundary), P §8
(pinning categories), P §7 and §9.5 (defaults), P §10 (verbosity and warnings).)

Inputs, all read in full: owner notes `.superpowers/sdd/2026-11-12-variables/notes.md`; GitLab
research `.superpowers/sdd/2026-11-12-variables/research-gitlab-variables.md` (cited as
*research §n*; its tags [DOC]/[SRC]/[INF] carry over); the owner's
`docs/gitlab-propagation.md` (cited as *propagation*; verified on the owner's GitLab with CI
Lint and job logs), `docs/artifactory-examples.md` (*examples*, Ex1–Ex11),
`docs/artifactory.md`; `docs/artifactory-formalization.md` was used as inspiration only (the
privacy review found unverified claims in it); the spec (§4, §6, §6.9, D1–D72, §14.1); the
code at `fda6286` (`pin-core` `plugin.rs`, `run.rs`, `edit.rs`, `yaml.rs`, `oci/decide.rs`,
`oci/splice.rs`, `report.rs`; `pin-gitlab-ci` `discover.rs`, `policy.rs`, `lib.rs`;
`pin-toolkit` `lib.rs`, `walk.rs`, `config/`). Example names are the anonymised ones
(`registry.example.com`, `teama-…`, `teamc-docker-virtual`, `ghcr.io/someorg`); internal
component names are replaced by roles ("a mirror component").

Marking: *(designer's call: reason)* marks a decision this document makes on its own; §13
collects them as VD1–VD76 (rev. 8.3.1; rev. 8: VD1–VD73) so the owner can overturn any one by number. Everything else is
either agreed by the owner (marked *owner*) or a fact with its source.

---

## 0. Summary

Today `image: $GO_IMAGE` is `skipped (unparseable reference)`. In the owner's repositories, most
pulled references sit behind CI variables, so they stay unpinned. Step 1 resolves `$VAR` and
`${VAR}` in what a pipeline **pulls**: `image:`, `services:`, configured `image-paths`, and
component and include references. It writes the pin **where the value is defined**
(`GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26@sha256:…`,
`TAG: "1.2.0@sha256:…"`).

Approach B (*owner*): pin-core gains a format-neutral layer for "where a value comes from"
(`pin_core::origin`) and a whole-project pass (collect, then pin). The core owns composed
values made of parts with exact spans, the one-variable-one-artifact check, the choice of edit
site, routing edits across files, and the report rows. pin-gitlab-ci models GitLab: the files
of a pipeline, merge order, anchors, `extends`, `!reference`, scopes, expansion syntax per
sink, and the predefined `CI_*` values that can be computed offline.

Revision 2 adds three things. External includes are followed (read, never written), so
definitions and readers in components and shared templates count. Each edit site gets a class
(`literal`, `variable`, `variable-part`) that the policy design's category rules switch on or
off. The CI job env is no longer an input, so CI and local runs agree.

Revision 3 makes following safe and exact. Followed text never leaves for a registry outside
the trusted ones without an opt-in (the **leak guard**, VD47). Local checkouts are read at the
include's ref from git objects (VD40). Local source paths come only from trusted configuration
(VD48). Downstream `trigger: project` pipelines are followed, and one **reader rule** decides
every shared definition (VD53). With both variable classes off, use-site literals are still
pinned (VD34).

Revision 4 closes the remaining routes for followed text. Every followed file has a **file
host**, and the addresses it names are sent only there (VD59). The own registry path that
makes a destination trusted is asked only of a GitLab host the user configured (P §11.2,
PD36), and followed text reaches the report only for lookups that were allowed (VD62). Run
files' definitions now trigger following too, so a shared template that reads the consumer's
variable is seen (VD55). A local copy is preferred, but outside CI (rev. 6: only when turned on) a branch is checked
against GitLab first (`check-upstream`, VD58). `$CI_REGISTRY_IMAGE` resolves from the own
registry path (VD60).

Revision 5 closes the last two ways a repository could choose a followed file's host: its
`sources` URLs apply only to addresses in its own files, and a file read from a local copy
has the copy's origin host (VD59). A downstream pipeline is evaluated with its own
predefined values (§6.3), and the zero-drift baseline is the commit V1a starts from (§15.1).

Revision 6 adds the owner's three general patterns. **Resolve anyway** (§5.9, VD64): where a
variable could be pinned but a reader elsewhere might break, a setting and an allow-list
regex let chosen variables be pinned at each use site, keeping the variable
(`…/app:$TAG@sha256:<d>`); the definition stays unchanged. **Local only** (VD66): every
remote read made only to resolve variables (the Files API for includes and downstream
pipelines, `sources` URLs, `check-upstream`, the projects API for the own registry path) is
off by default and has its own switch; what stays unread is skipped with a reason. At
`verbose`, each variable found but not resolved gets one note with the reason (VD68).

Revision 7 applies the review of revision 6. A resolve-anyway pin writes a trailing comment
with the composed tag, so a version bump is a normal re-pin and not a "moved tag" verdict of
the M4b-3 moved-tag guard (VD65, VD70). Groups are per site (a template shared by jobs is
one site) and case E is one more outcome inside the use's group (VD69). The guard's rows
get the reason class `moved`, and its Releases API list is a core lookup (VD70). The
"not read" reasons name the local failure (§6.1). Two owner questions, O-2 and O-3, and two
smaller points are collected in §18; none is applied (rev. 8: all answered, below).

Revision 8 applies the owner's round-7 answers. A repository's own config may turn the remote
reads on (O-3), behind a **personal gate** the user sets once: allow (default), ask, ask once
and remember, or deny (P §9.10, VD71). Every remote read also needs its host on the user's
**allow-list**: the primary GitLab host, plus hosts the global `[hosts]` marks (P §9.11). A
global `registry` key per GitLab host gives `$CI_REGISTRY_IMAGE` and `$CI_REGISTRY` offline on
self-managed GitLab (O-2, VD72). Use-site pins stay as designed and are configurable through
the resolve-anyway keys and the `literal` rules (L10, §5.9, VD73).

Revision 8.1 tightens the gate (review r8): a remembered `never` holds in every mode, an env
or CLI `deny` wins over the user's `allow` entries, a folder without `.git` below a trusted
folder is gated like a repository, and the gate covers every remote-read switch by rule
(P §9.10). A `[hosts]` entry that only allows reads does not make the host the user's own
(P §11.2), and the `$CI_REGISTRY` pre-scan matches whole names only (VD72).

---

## 1. Intent and why

pin-toolkit pins every reference a CI file pulls to an immutable id. It keeps the readable
version and edits only the bytes of the reference (the spec, §1 and §3). Real pipelines name
their images through variables: a global `GO_IMAGE` used by several jobs (Ex6), an already
pinned `E2E_IMAGE` (Ex5), `TOOLS_IMAGE` in an included file (artifactory.md). The tool
reports these as unparseable today, so the policy "every pulled reference is immutable"
cannot be met in those repositories, and `--check` passes while unpinned images run.

A variable is the natural place to pin: the value is written once and used many times. Pinning
it at the use site would replace `$GO_IMAGE` with a literal and break the reason the variable
exists. The pin therefore goes to the **definition** (*owner*), and that brings three problems
that per-file discovery cannot solve:

1. **Provenance.** The definition is often in another file (a local include), in a template a
   job `extends`, or behind an anchor. Every byte of the resolved reference must map back to
   an exact span, or nothing can be spliced.
2. **Sharing.** One definition can feed several references. Pinning it is right only if every
   reference it feeds is the same artifact and nothing else reads it. A push tag or a script
   that reads the value would break.
3. **GitLab's rules.** Which variable wins depends on scope (job over top-level), file merge
   order, `extends`, `inherit`, and conditions. `include:` entries never see CI-file
   variables (research §3; propagation). `image:` is expanded by the Runner with
   `$NAME`/`${NAME}` only (research §5).

Problems 1 and 2 are not specific to GitLab. Helm values (`image.repository` plus
`image.tag`), Actions `env:`/`matrix`, and the later steps 2 and 3 have the same shape, which is
why the core owns them (§4).

---

## 2. Goals, non-goals, anti-goals

**Goals**

- VG1. Every pulled reference in a gitlab-ci file whose value contains `$NAME`/`${NAME}` ends
  in a reported state that names the variable and, when there is one, the definition.
- VG2. When the variables resolve within the pipeline's files (the repository's CI files plus
  the external includes it follows, §6.1) to one artifact, pin it at
  the definition that holds the reference's end. Pin once per definition. A plain `--update`
  moves the tag at the definition.
- VG3. Resolve the predefined `CI_*` values that can be computed from the git remote and the
  configured GitLab host (§6.5). They work in `include:` entries, where no CI-file variable
  applies.
- VG4. Leave the output for references without variables byte-identical to the baseline
  (rows, edits, exit codes; baseline = the commit V1a starts from, which contains G1 and the
  M-P/M-O/M-C snapshot changes, §15.1; rev. 5, r4 M2: rev. 4 said the G1 merge commit).
- VG6 (rev. 3). Never send text read from a followed file to a host the user has not trusted,
  unless the user opts in (VD47).
- VG5. Build the core layer so that step 2 (`$[[ inputs.x ]]`) and step 3 (user-defined
  composition recipes) add a part source or an edit policy, not a new mechanism (§11).

**Acceptance scenarios** (each maps to one check in §10; "pinned at D" means one row with
`file:line` = D):

| # | Scenario | Expected |
|---|---|---|
| S1 | top-level `GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26`; two jobs `image: $GO_IMAGE`, one of them in a local include | one row `pinned` at the definition, `variable = GO_IMAGE`, `uses` = both sites; only the definition's bytes change (`…:1.26@sha256:<d>`) |
| S2 | `E2E_IMAGE: …/portal-e2e:pw1.50.0@sha256:<current>`, `image: $E2E_IMAGE` | `ok` at the definition |
| S3 | `TAG: "1.2.0"`, `image: registry.example.com/teama-docker-dev-local/app:$TAG` | pinned at `TAG`: `"1.2.0@sha256:<d>"` (class `variable-part`, on by default) |
| S4 | `TAG` used by `…/app:$TAG` and `…/worker:$TAG` | `unresolved ($TAG is used for different artifacts: …)` at `TAG`; nothing written for it; other rows unaffected; exit 1. (rev. 6) With `different-artifacts` enabled for `TAG`: S55 |
| S5 | `APP_VERSION` used by an image **and** by a push tag or script (Ex1 shape) | `skipped ($APP_VERSION is also used at f:l (…))`. (rev. 6) With `other-readers` enabled for `APP_VERSION`: S56 |
| S6 | `image: $DEV_MODEL_VERSION_IMAGE`, name defined nowhere (dotenv or settings; Ex4) | `skipped ($DEV_MODEL_VERSION_IMAGE is not defined in the CI files …)` at the use site |
| S7 | job variable overrides top-level variable of the same name | the job's definition is pinned for that job; the top-level one for the other jobs |
| S8 | `include: - component: $CI_SERVER_FQDN/group/proj/name@1.2.0`; (rev. 4) also the root `component:` form and `${CI_SERVER_FQDN}`, `$CI_SERVER_HOST` | pinned at the use site: `$CI_SERVER_FQDN/group/proj/name@<sha40>  # 1.2.0` (the variable text stays). (rev. 4) This replaces the baseline's `skipped (templated host)` row (G1's D73) in both forms: an intended, reviewed snapshot change in V1c (the reference holds a variable, so VG4 does not cover it; V1a and V1b still show the skip) |
| S9 | `include: - component: …@$REF` with `REF` in `variables:` | `skipped ($REF in include: …)` |
| S10 | `IMG: "$REG/app:$TAG"`, `REG`, `TAG` defined, `image: $IMG`, nothing else reads `IMG` | pinned at `TAG` (the definition that holds the reference's end; `IMG` is part of the same reference, VD36; class `variable-part`) |
| S11 | `--update` on S3 | `updated` at `TAG`: `"1.3.0@sha256:<d'>"` (`variable-part`, default on) |
| S12 | definition in a local include that is not in the run's files | `skipped ($X is defined in f, which is not in this run's files)` at the use site; nothing written. (rev. 6) With `outside-run` enabled for `X`: S58 |
| S13 | `.gitlab-ci.yml` of this repository (`$[[ inputs.release-tag … ]]`) | `skipped` (step 2 reason), `--check` stays green |
| S14 | references without variables in all existing fixtures | byte-identical output to the baseline (§15.1: the commit V1a starts from) |
| S15 | second run on any pinned fixture | 0 edits; every row `ok`/`skipped` |
| S16 | (rev. 3, *owner* Q3) both variable classes off: a category rule, `PIN_TOOLKIT_VARIABLES=false` or `--no-variables`; fixture with S1, S3 and `image: $REG/app:1.2` | `GO_IMAGE` and `TAG`: `skipped (pinning off by <rule>)` at the definition; `$REG/app:1.2` `pinned` at the use site; references without variables byte-identical to the baseline |
| S17 | S3 plus S1 in one file, rule `where = variable-part` → `off` | `TAG` skipped (reason text per the policy design); `GO_IMAGE` still `pinned` |
| S18 | `PUSH_ARGS: "--destination registry.example.com/teama-docker-dev-local/app:$TAG"` read by `script:`, and `image: …/app:$TAG` | `skipped ($TAG is also used at f:l ($PUSH_ARGS))` at `TAG` |
| S19 | `TC_IMAGE: "registry.example.com/teama-docker-dev-local/app:$TAG"` that nothing in the CI files reads, and `image: …/app:$TAG` | `skipped ($TAG is also used at f:l ($TC_IMAGE, read only through the environment))` |
| S20 | `image: reg/app:$V-$CI_COMMIT_TAG` and `image: reg/app:$V` | `skipped ($V is also used at f:l, which cannot be resolved ($CI_COMMIT_TAG is set at run time))` at `V` |
| S21 | group folder with repositories `app` and `lib` (origin `…/teama/ci-lib`); `app` defines `TAG`, uses `…/app:$TAG` and includes `{project: teama/ci-lib, file: build.yml}`, whose job runs `echo $TAG` | `lib` is read at `refs/remotes/origin/HEAD` (rev. 3; rev. 2: its working tree); at `TAG`: `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`; `lib`'s bytes are unchanged by `app`'s pass |
| S22 | S21 without `lib` checked out; GitLab host configured; (rev. 6, A2) run with `--api-includes` | one Files API request for `build.yml` (`ref=HEAD`); the same row as S21. (rev. 6) Default (`api-includes = false`): no request; every variable use of `app`'s pipeline `skipped (include teama/ci-lib:build.yml is not read (no local copy; api-includes = false))`; one `verbose` note, no warning (S63) |
| S23 | an external include that cannot be read (404, no credentials, `~latest`); (rev. 6) run with `--api-includes` (by default the 404 and no-credential cases make no request and give S22's default row) | one warning naming the include; every variable use of that pipeline `skipped (include <label> could not be read (<msg>))`; references without variables as without the include |
| S24 | S21 with `follow = false`; also with `PIN_TOOLKIT_FOLLOW=false` and with `--no-follow` (rev. 3, M5) | every variable use of `app`'s pipeline `skipped (include teama/ci-lib:build.yml is not followed (follow = false))`; no request, no warning; the three variants give equal output; (rev. 6) also with every remote-read switch on (`follow = false` reads nothing, VD66) |
| S25 | `TAG` used for two artifacts, defined in a context file | `unresolved ($TAG is used for different artifacts: …)` at the first use site in the run (the conflict wins over the context skip) |
| S26 | S1 and S8 run with `GITLAB_CI`, `CI_REGISTRY`, `CI_DEFAULT_BRANCH`, `CI_PROJECT_*` in the env | output equal to the run without them |
| S27 | (rev. 3, H1 a) repository config `[plugins.gitlab-ci.sources] "x/y" = "../../.config/glab-cli"` | that project: config error naming the file and key (`local paths in [plugins.gitlab-ci.sources] are allowed only in the global config or a trusted group config`), its files not processed, exit 2 at the end (P §5.8); other projects run |
| S28 | (rev. 3, H1 c; rev. 4, V-Q11, L3) followed `teama/ci-lib:vars.yml` (API, wiremock) defines `T: glpat-secret`; run file `image: evil.example.com/x:$T-1`; stub registry for `evil.example.com` | `skipped (text from teama/ci-lib:vars.yml would be sent to evil.example.com, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway))` at the use site; the row's reference is `evil.example.com/x:$T-1` (as written, VD62); the stub receives no request; one summary entry, class `trust`; `glpat-secret` appears in no output (rows, JSON, warnings, `-vv` lines). (rev. 5, r4 L9) Variant: `T: "glpat-secret::"` makes the composed reference unparseable, and a second followed file has a YAML syntax error on the line holding `glpat-secret`: the rows give the parse skip and the unreadable-include warning, naming label, line and key path; `glpat-secret` still appears in no output (VD62) |
| S29 | followed component defines `REG: registry.example.com/teamc-docker-virtual`; `image: $REG/golang:1.26`; global `trusted-registries = ["registry.example.com/teamc-docker-virtual"]` | `pinned` at the use site; no warning |
| S30 | S28 with `--send-followed-text` (also env, global key); (rev. 4, L5) also a run with `--send-followed-text` where no followed text goes to an untrusted host | the lookup runs; one warning `send-followed-text is on: text from followed files was sent to evil.example.com`. Second run: one warning `send-followed-text is on: text from followed files may be sent to registries that are not trusted (none was sent in this run)` |
| S31 | (rev. 3, H2) local source `lib` (trusted group): tag `v1` at commit c1 holds `TAG_READER: echo $TAG` in `build.yml`; the working tree and `HEAD` do not; `app` includes `{project: teama/ci-lib, ref: v1, file: build.yml}` | `skipped ($TAG is also used at teama/ci-lib@v1:build.yml:3 (script))`; the `verbose` note names the directory, `refs/tags/v1` and c1 |
| S32 | global `sources` maps `teama/ci-lib` to a directory whose origin is `teama/other`; (rev. 6) run with `--api-includes` | warning `sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib` (rev. 8.3, R8.3-1: the directory is not printed); the API is asked instead (wiremock: one request). (rev. 6) Default: the same warning, no request, S22's default row |
| S33 | (M1) S21 run inside `app` only (the group folder is in `trusted-groups`) | same rows as S21; `lib` read from the group folder; no API request |
| S34 | (M2) `include: - component: $CI_SERVER_FQDN/g/p/n@1.2.0` in a pipeline with an unreadable external include | the component is `pinned` as in S8; the pipeline's image variable uses are skipped (VD5) |
| S35 | (M4) `TAG` read by `image: …/app:$TAG` and by `services: […/app:$TAG]`, rule `what = "gitlab-ci:service", style = "off"` | `skipped ($TAG is also used at f:l (pinning off by pin.rules[0] in repo))` at `TAG` |
| S36 | (owner round 4) A: `APP_VERSION: "1.2.0"`, `image: …/app:$APP_VERSION`, job `trigger: {project: teama/b}`; B's `.gitlab-ci.yml` (sibling): `image: …/app:$APP_VERSION` | `pinned` at A's `APP_VERSION`; `uses` lists A's site and `teama/b:.gitlab-ci.yml:4` (`external: true`); B unchanged |
| S37 | S36 where B also runs `script: docker push …/app:$APP_VERSION` | `skipped ($APP_VERSION is also used at teama/b:.gitlab-ci.yml:9 (script))` |
| S38 | S36 where B cannot be read; (rev. 4, L1) also S36 with `trigger: {project: teama/b, branch: feature}` where B has no branch `feature` (locally and API 404) | `skipped ($APP_VERSION is also used at f:l (forwarded to downstream teama/b, which could not be read))`; one warning; the `feature` variant gives the same row (B's default branch is not read instead, VD52). (rev. 6) These rows run with `--api-downstream` (the 404 is the API's); by default B, having no checkout, is not asked: `skipped ($APP_VERSION is also used at f:l (forwarded to downstream teama/b, which is not read (no local copy; api-downstream = false)))`, a `verbose` note, no warning |
| S39 | (L10; rev. 4, M1) a pipeline with an external include, no target use containing `$`, and no variable definition in a run file; (rev. 6) run with `--api-includes`, so the test still shows that VD55 alone prevents the fetch | no fetch, no warning, rows as without following |
| S40 | (M10 a) `include: - template: Security/SAST.gitlab-ci.yml` with `image: $GO_IMAGE` | `skipped (include template:Security/SAST.gitlab-ci.yml is not followed in this version)`; one warning `include template:Security/SAST.gitlab-ci.yml is not followed in this version; variable uses of this pipeline are skipped` (rev. 4, V-Q9) |
| S41 | a sibling checkout owned by another user (pure predicate), outside / inside a `trusted-groups` folder | not a source (warning, API asked) / a source |
| S42 | a sibling checkout with `extensions.refStorage = reftable`, or with the include's blob missing (partial clone); (rev. 7, L2) also a checkout without the include's ref | not a source (`verbose` note); with `--api-includes` the API is asked. Default (`api-includes = false`): the use `skipped (include <label> is not read (local copy <dir> uses reftable; api-includes = false))` (resp. `lacks an object (partial clone)`, `has no <ref>`), never "no local copy", and the `verbose` note carries the same text |
| S43 | (L6) a followed file whose alias expansion exceeds the node budget; (rev. 6) served once by the API (`--api-includes`) and once from a local copy | that include unreadable (`too large`); its pipeline's variable uses skipped |
| S44 | (rev. 4, M1) run file: `GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26` and `include: {project: teama/ci-templates, file: go.yml}`, no target use with `$`; `go.yml` (API, wiremock): job `image: $GO_IMAGE`; (rev. 6) run with `--api-includes` | one Files API request; `pinned` at `GO_IMAGE`; `uses` = `teama/ci-templates:go.yml:3` (`external: true`). (rev. 6) Default: no request, no row (`GO_IMAGE` has no use the run can see, so it is never written), the `verbose` note `include teama/ci-templates:go.yml is not read (no local copy; api-includes = false)` |
| S45 | (rev. 4, M1) A: `APP_VERSION: "1.2.0"`, no target use with `$`, job `trigger: {project: teama/b}`; B (sibling): `image: registry.example.com/teama-docker-dev-local/app:$APP_VERSION` | `pinned` at A's `APP_VERSION`; `uses` = `teama/b:.gitlab-ci.yml:4` (`external: true`); B unchanged |
| S46 | (rev. 4, H1) fixture `exfil-derived-path`: repository config `gitlab-hosts = ["evil.example.com"]` and `[plugins.gitlab-ci.sources] "teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"`; origin `https://evil.example.com/a/p.git`; primary host `gitlab.example.com` (global `[hosts]`); run file includes `{project: teama/ci-lib, file: vars.yml}` (wiremock on `gitlab.example.com`: `SECRET: glpat-secret`) and `image: evil.example.com/a/p:$SECRET`; wiremock for `evil.example.com` (API and registry); (rev. 6) run with `--api-sources --api-includes --own-path-api`, every read the fixture tempts | no request reaches `evil.example.com` (no projects API call, no registry request); `skipped (text from teama/ci-lib:vars.yml would be sent to evil.example.com, which is not a trusted registry (leak guard; …))` at the use site. (rev. 6) Default: no request to any host; the use `skipped (include teama/ci-lib:vars.yml is not read (no local copy; api-includes = false))` |
| S47 | (rev. 4, H1; rev. 6: run with `--api-sources --api-includes`) a file read through a `sources` URL on host H (`https://gitlab.example.com/teama/ci-lib`) while the run's §6.5 server is `gitlab.other.example`; the file includes `{project: teama/shared, file: x.yml}` and `component: other.example.com/g/p/n@1.0` | the nested project include is requested from H only; the nested component is unreadable (`its host is not the host of the file that names it`, VD59) with one warning; no request to `other.example.com` or `gitlab.other.example` for either. (rev. 5, r4 M1 a) Variant: the repository config also maps `"teama/shared" = "https://evil.example.com/teama/shared"` with `gitlab-hosts = ["evil.example.com"]`: the nested include is still requested from H only (a repository-layer URL never applies to an address written in a followed file); no request reaches `evil.example.com`. The same entry in the global config is applied (one request to `evil.example.com`) |
| S48 | (rev. 4, M2) local run (no CI): sibling `lib` whose `refs/remotes/origin/HEAD` is stale (no `TAG` reader); the API's default branch has `script: docker push …/app:$TAG`; `app` includes `{project: teama/ci-lib, file: build.yml}` | (rev. 6, A2) default `check-upstream = false`: no request, `pinned`, the `verbose` note names the directory and commit. With `--check-upstream` (also `PIN_TOOLKIT_CHECK_UPSTREAM=true`, or `check-upstream = true` in the global config, O-1): one Files API request; `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`; with it on, an include with `ref: v1` (a local tag) → no request; API returns 503 → the local copy is read and one warning `teama/ci-lib@HEAD: read from the local copy at <c>; GitLab could not be asked (<msg>)`. (rev. 4–5: on by default outside CI) |
| S49 | (rev. 4, M2) S48 with `CI=true` and the checkout given as a global `sources` path (`--global-config`) | default `check-upstream = false` in CI (rev. 6: the same default as outside CI): the local copy is read, no request; with `--check-upstream` (or `PIN_TOOLKIT_CHECK_UPSTREAM=true`, or rev. 6 `check-upstream = true` in the named global config): one request, as S48 |
| S50 | (rev. 4, owner round 5) `image: $CI_REGISTRY_IMAGE/tools:1.2`; origin `gitlab.example.com/teama/app` (primary host); (rev. 6) local runs with `--own-path-api` (without it: S65); projects API (wiremock) answers `container_registry_image_prefix = registry.example.com/teama/app` | `pinned` at the use site: `$CI_REGISTRY_IMAGE/tools:1.2@sha256:<d>`. CI variant (`GITLAB_CI=true`, matching `CI_PROJECT_PATH`, `CI_SERVER_HOST`, `CI_REGISTRY_IMAGE`): same output, no projects API request. Origin on a host only the repository's `gitlab-hosts` adds: `skipped ($CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (<reason>)))`, no projects API request to that host |
| S51 | (rev. 4, VD61) orphan template `templates/go.yml` (no pipeline of the run includes it) defines `GO_IMAGE` used by its own job | `pinned` at `GO_IMAGE`; the end-of-run summary has the line `pin-toolkit: summary: note: 1 variable pinned in files no pipeline here includes; other projects that include them are not checked: templates/go.yml:2` (rev. 5, r4 L5: `variable` for 1, else `variables`), also when nothing else is summarised; JSON unchanged; with `--no-summary` or `-q` no note |
| S52 | (rev. 4, M3) S28 with repository `pin.own = ["evil.example.com/x"]` (rev. 6: with `--api-includes`, as S28) | `whose = own` for the use; still `skipped (… (leak guard; …))`; the stub receives no request |
| S53 | (rev. 5, r4 M1 b) fixture `file-host-local-copy`: origin `https://evil.example.com/a/p.git`, repository `gitlab-hosts = ["evil.example.com"]` (so the §6.5 server is `evil.example.com`); primary `gitlab.example.com` (global `[hosts]`); the global `sources` maps `teama/ci-lib` to a checkout whose origin is `gitlab.example.com/teama/ci-lib`; its `vars.yml` at `refs/remotes/origin/HEAD` includes `{project: teama/shared, file: x.yml}`; run file includes `{project: teama/ci-lib, file: vars.yml}`; wiremock for both hosts; (rev. 6) run with `--api-includes` (the nested include is an API read) | `vars.yml` is read from the checkout and its file host is `gitlab.example.com`: the nested include is requested from `gitlab.example.com` only; no request reaches `evil.example.com`. Variant: `check-upstream` on and `evil.example.com` answering 503: the API check also goes to `gitlab.example.com`, never to `evil.example.com`. (rev. 6) Default (no switch): `vars.yml` is read from the checkout, the nested include is not read (`api-includes = false`), no request to either host |
| S54 | (rev. 5, r4 M3) fixture `downstream-registry-image`: A (origin `gitlab.example.com/teama/a`, primary): `APP_VERSION: "1.2.0"`, `image: $CI_REGISTRY_IMAGE/app:$APP_VERSION`, job `trigger: {project: teama/x}`; X (sibling, origin `gitlab.example.com/teama/x`): `image: $CI_REGISTRY_IMAGE/app:$APP_VERSION`; projects API stub answers A's prefix; (rev. 6) run with `--own-path-api` | X's use: `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (<reason>))`, so at A's `APP_VERSION`: `skipped ($APP_VERSION is also used at teama/x:.gitlab-ci.yml:4, which cannot be resolved (…))`; nothing written; no projects API request for `teama/x`. Variant on gitlab.com (A and X on `gitlab.com`, no request at all): X's use composes to `registry.gitlab.com/teama/x/app:1.2.0`, so `unresolved ($APP_VERSION is used for different artifacts: …)` at A's `APP_VERSION`, X's use printed as written (VD62). Pipeline unit: in X's scope `CI_PROJECT_PATH` = `teama/x` and `CI_SERVER_HOST` = `gitlab.example.com`. (rev. 6) Default (`own-path-api = false`): A's own value is unknown too; A's use `skipped ($CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false)))`; no projects API request at all |
| S55 | (rev. 6, *owner* A1, the owner's bundled services) `SVC_VERSION: "2.4.1"`; one job `services: [registry.example.com/teama-docker-dev-local/api:$SVC_VERSION, registry.example.com/teama-docker-dev-local/worker:$SVC_VERSION]`; repository config `[pin.resolve-anyway] different-artifacts-match = "SVC_VERSION"` | two rows `pinned` at the use sites: `…/api:$SVC_VERSION@sha256:<a>` and `…/worker:$SVC_VERSION@sha256:<w>`, both on one line with one coalesced comment `  # 2.4.1` at the end of the line (rev. 7, H1); the bytes of `SVC_VERSION` unchanged; JSON `resolved_anyway: ["different-artifacts"]` on both rows; exit 0. Variants: a block sequence gives one `# 2.4.1` per line; the two services with different tags on one flow line (`api:$A`, `worker:$B`) → both `pinned`, `  # 2.4.1, 2.5.0` (V1e-1d, S72); no setting → S4's `unresolved` row, exit 1; `different-artifacts-match = "SVC"` → as no setting (the whole name must match); `different-artifacts = true` → as the match |
| S56 | (rev. 6, A1) S5's shape: `APP_VERSION: "1.2.0"`, `image: …/app:$APP_VERSION`, `script: docker push …/app:$APP_VERSION-$CI_COMMIT_TAG`; `other-readers-match = "APP_VERSION"` | `pinned` at the image use site: `…/app:$APP_VERSION@sha256:<d>`; the definition and the `script:` line byte-identical, so the pushed tag is unchanged. Variants: S18 → the image use site pinned, `PUSH_ARGS` and `TAG` unchanged; S20 → `reg/app:$V` pinned at its use site, the other use stays `skipped ($CI_COMMIT_TAG is set at run time)`; S35 → the image use site pinned, the `off` service unchanged; S19 (env-only reader) → the image use site pinned, `TC_IMAGE` unchanged |
| S57 | (rev. 6, A1) S37 (downstream B pushes `…/app:$APP_VERSION`) with `other-readers-match = "APP_VERSION"`; also S38's B that is not read (default) | `pinned` at A's use site `…/app:$APP_VERSION@sha256:<d>`; A's `APP_VERSION` unchanged, so B receives the same forwarded text; B never written |
| S58 | (rev. 6, A1) S12 with `outside-run-match = "TAG"`; S25 with only `different-artifacts-match = "TAG"`, and with both it and `outside-run-match = "TAG"` | S12: `pinned` at the use site; the context file unchanged. S25 with one key: `skipped ($TAG is defined in <f>, which is not in this run's files)` at the first use site (the first case that applies and is not enabled, VD64); with both: one pin per use site in the run |
| S59 | (rev. 6, A1) row 45b: `TAG` defined in a followed component read over the API (`--api-includes`, wiremock); run file `image: registry.example.com/teama-docker-dev-local/app:$TAG`; `followed-definition-match = "TAG"`; (a) global `trusted-registries = ["registry.example.com/teama-docker-dev-local"]`, (b) none | (a) `pinned` at the use site `…/app:$TAG@sha256:<d>`; no write outside the run file. (b) `skipped (text from <label> would be sent to registry.example.com, which is not a trusted registry (leak guard; …))`: the case never bypasses the leak guard (VD64); the stub receives no request |
| S60 | (rev. 6, A1) a pipeline with an external include that is not read (default: no local copy, `api-includes = false`); run file defines `REG`, `TAG`, `T2`; `image: $REG/app:$TAG` and `image: $REG/tool:$T2`; `unseen-include-match = "REG\|TAG"` | `$REG/app:$TAG@sha256:<d>` pinned at its use site; `$REG/tool:$T2` stays `skipped (include <label> is not read (no local copy; api-includes = false))` (every variable a use reads must be enabled, VD64). Same with `follow = false` and with a `template:` include (their own reasons). (rev. 7, M2) Variant: S5's shape (`APP_VERSION` read by `script: docker push …:$APP_VERSION-$CI_COMMIT_TAG`) in the same pipeline with `unseen-include-match = "APP_VERSION"` only: the use joins `APP_VERSION`'s group, E is enabled but rule 2 is not, so the group's row is `skipped ($APP_VERSION is also used at f:l (script))` at the definition and the use keeps its VD5 row (`skipped (include <label> is not read (…))`) at its site; with `other-readers-match = "APP_VERSION"` too: pinned at the use site. Variant: a pipeline with `TAG` for two artifacts and an unseen include: `unresolved ($TAG is used for different artifacts: …)` unless A is enabled too |
| S61 | (rev. 6, A1) what is not a case: (a) rule 4, a template `image: …/app:$TAG-alpine` extended by two jobs with different `TAG`, with `different-artifacts = true`; (b) `TAG` frozen by a conditional include (row 42), with every case on; (c) S44's shape with its file read, `other-readers = true` (the only use is in a followed file); (d) `TAG: "1.2.0@sha256:<old>"` with a `script:` reader and `other-readers = true`; (rev. 7, M1) per-site grouping: (e) a template `.base` with `image: …/app:$TAG` that two jobs extend, one `TAG`, `other-readers = true` and a `script:` reader; (f) the same with job `b` overriding `TAG` (`2.0` against the top-level `1.0`), both definitions enabled | (a) `unresolved (resolves to different artifacts per job: …)` unchanged; (b) the frozen skip unchanged; (c) nothing written, the row as without the setting; (d) the rule-2 skip unchanged (the composed reference already holds a digest; a second one cannot be appended); (e) one site group (the template's scalar, both jobs' uses), one row, one pin and one comment, no `internal: overlapping edits`; (f) rule 4 across jobs: `unresolved (resolves to different artifacts per job: …/app:1.0 (job a), …/app:2.0 (job b))` at the template's scalar, nothing written; if only the top-level `TAG` is enabled (b's `TAG` has another outcome), no site group is formed and both groups keep their step-4 rows |
| S62 | (rev. 6, A1; rev. 7, H1 rewrote the bump step) a second run on S55's output; then `SVC_VERSION: "2.5.0"`; then the setting removed. With the moved-tag guard (the M4b-3 moved-tag guard) in its defaults and with `image-exact = "block"` | second run: 0 edits, both rows `ok`. After the bump the recorded tag `2.4.1` differs from the composed tag `2.5.0`, so each use site is a **normal re-pin** and not a moved tag: `--check` exits 1, a run writes both use sites' new digests and the comment `# 2.5.0`, rows `pinned` with no moved reason and no warning, also with `image-exact = "block"` (exit 0 after the run). Variant: the comment `# 2.4.1` kept, the variable unchanged, the registry now answers another digest for `2.4.1` → the guard's moved verdict as for any pinned image (default `warn` for an exact version; `block` → `unresolved (tag moved: …)`). Variant: a pin with no comment → the moved verdict if the digest differs; `--accept-moved` writes the comment. With the setting removed the two use-site pins are still maintained (they are use-site literals now, VD65), comment included, and no new one is written. (V1e-1d) With two tags on the line only the bumped image's item changes (S73) |
| S63 | (rev. 6, A2) every E2E fixture of §10 in its default variant (no remote-read switch set) | no GitLab API request for resolution in any wiremock log (registry lookups, the ref resolution of pinned include and component references, and the M4b-3 Releases API list under `--update` as before); each include that would need the API: its pipeline's variable uses `skipped (include <label> is not read (no local copy; api-includes = false))`, one `verbose` note per include, no warning; the summary counts them under `follow` |
| S64 | (rev. 6, A2) global `sources` entry `"teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"` and a sibling checkout of `teama/ci-lib` in the trusted group folder | default: the `verbose` note `sources entry teama/ci-lib (global config) is not used (api-sources = false)` (rev. 8.3, R8.3-1: the URL is not printed); the sibling is read; no request. With `--api-sources`: one request to `gitlab.example.com`; the sibling is not read |
| S65 | (rev. 6, A2) S50 in a local run without `--own-path-api`, origin on self-managed `gitlab.example.com`; the same on `gitlab.com`; S50's CI variant | self-managed: `skipped ($CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false)))` at the use site, no projects API request, a `verbose` note instead of the `trust` warning (P PD50); `gitlab.com`: `pinned`, derived offline; CI: `pinned` with the job's value, no request (VD67) |
| S66 | (rev. 6, *owner* A3) fixture `verbose-notes`: `$DEV_MODEL_VERSION_IMAGE` undefined (S6), `APP_VERSION` with a `script:` reader (S5), `TAG` for two artifacts (S4), `reg/x:$CI_COMMIT_TAG`, `$REG/app:$T` in a pipeline with an include not read, `GO_IMAGE` pinned (S1); runs at default, with `-v`, with `verbosity = "verbose"` in the global config | at `-v`: one note per (site, name, reason) for each variable found but not resolved, e.g. `pin-toolkit: note: .gitlab-ci.yml:4: $APP_VERSION not resolved ($APP_VERSION is also used at .gitlab-ci.yml:30 (script))`; `REG` and `T` each get the include's reason; no note for `GO_IMAGE`; `verbosity = "verbose"` gives the same stderr as `-v`; stdout, JSON and default-level stderr equal to the run without the notes |
| S67 | (rev. 8, *owner* O-2) fixture `registry-key`: origin `gitlab.example.com/TeamA/App` (primary, self-managed); `image: $CI_REGISTRY_IMAGE/tools:1.2` and `image: $CI_REGISTRY/teama/base:2.0`; local run, `own-path-api` off; global `[hosts."gitlab.example.com"] kind = "gitlab"`, `registry = "registry.example.com:5050"`. Variants: (a) no `registry` key; (b) S54's downstream fixture on `gitlab.example.com` with the key; (c) CI (`CI=true`, `GITLAB_CI=true`, matching `CI_PROJECT_PATH`/`CI_SERVER_HOST`, job `CI_REGISTRY_IMAGE = registry.example.com:5050/teama/app`, no named global config); (d) (rev. 8.1, review r8 L6) no `registry` key, `--own-path-api`, the projects API stub of S50, and the files name neither variable but `$CI_REGISTRY_USER` and `$CI_REGISTRY_PASSWORD` (a job with `image: alpine:3.20` and `script: docker login -u "$CI_REGISTRY_USER" -p "$CI_REGISTRY_PASSWORD" registry.example.com:5050`) | both uses `pinned` at the use site (`registry.example.com:5050/teama/app/tools:1.2`, `registry.example.com:5050/teama/base:2.0` looked up); no projects API request (the GitLab wiremock log is empty); (a): S65's skip and `skipped ($CI_REGISTRY cannot be computed here (self-managed registry host))`; (b): X's use composes offline to `registry.example.com:5050/teama/x/app:1.2.0`, so A's `APP_VERSION` is `unresolved ($APP_VERSION is used for different artifacts: …)` as in S54's gitlab.com variant, and still no request for X; (c): the key is not read (PD44), step 2 gives the same path, the rows equal the local run's (VD72); (d): no projects API request (the pre-scan matches whole names only, VD72), rows equal the run without `--own-path-api` |
| S68 | (rev. 8, *owner* O-3) S22's fixture with `[plugins.gitlab-ci] api-includes = true` in the repository's `.pin-toolkit.toml` only (no flag, env or global value); the include on the primary. Variants: mode `allow` (default); `--repo-remote-reads deny`; `PIN_TOOLKIT_REPO_REMOTE_READS=ask` (the E2E harness has no terminal); each also with `--json` | `allow`: S22's request and rows, one `-v` note `… .pin-toolkit.toml turns on api-includes for gitlab.example.com; applied (repo-remote-reads = allow)`; `deny`, `ask`: S22's default rows (`… is not read (no local copy; api-includes = false)`), no Files API request, one `trust` warning (the `deny` text, or the no-terminal text naming `PIN_TOOLKIT_REPO_REMOTE_READS` and `--repo-remote-reads`; rev. 8.1, review r8 M1: and, first, a `[[repo-remote-reads.allow]]` entry in the global config); human stdout and JSON rows of `deny` and `ask` equal those of the run without the repository key, JSON `warnings[]` aside (VD71). The prompt, its answers and the state file: P PT-C26–PT-C28 |
| S69 | (rev. 8, *owner* O-2 addition) S22's fixture with global `api-includes = true`, repository `gitlab-hosts = ["gitlab.com"]` and a second include `component: gitlab.com/acme/go/build@v1.0` whose template defines `GO_VERSION`, read by `image: golang:$GO_VERSION` in `app`; no local copy of either. Variants: (a) no `[hosts]` entry for `gitlab.com` (rev. 8.3: and the primary is the self-managed `gitlab.example.com`, as in the fixture); (b) global `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true` (no `token-env`); (c) (a) plus global `[hosts."gitlab.example.com"] remote-reads = false`; (d) S48 with `--check-upstream` and the primary's `remote-reads = false` | (a): one Files API request to `gitlab.example.com`, none to `gitlab.com`; every variable use of `app`'s pipeline `skipped (include <component label> is not read (no local copy; remote reads to gitlab.com are not allowed))` (VD5), one note per use, class `follow`, no warning; (b): one request to `gitlab.com` without `PRIVATE-TOKEN`, rows as with both files read; (c): no Files API request at all, the project include also `… (no local copy; remote reads to gitlab.example.com are not allowed)`; (d): no request, the local copy is read first (S48's default row) and a `verbose` note names the host (VD71). The core lookups (the component's ref resolution) are unchanged in every variant |
| S70 | (rev. 8.3, *owner* round 8, P PD69, PD70) fixture `shared-primary`: no `CI_SERVER_HOST`, no `GITLAB_URI`, so the primary is `gitlab.com` (D40); origin `gitlab.com/acme/app`; repository `.pin-toolkit.toml` with `[plugins.gitlab-ci] api-includes = true` and `gitlab-hosts = ["gitlab.com"]`; `include: - project: acme/ci-lib, file: x.yml` and `include: - project: other/tools, file: y.yml`, each defining a variable read by an `image:`; no local copy of either; global `[repo-remote-reads]` mode `allow`. Variants: (a) no `[hosts."gitlab.com"]` entry; (b) global `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true`; (c) (b) plus `remote-read-paths = ["acme/"]`; (d) primary `tenant.gitlab-dedicated.com` (`GITLAB_URI`), origin on it, no entry; (e) CI job on `gitlab.com` (`CI=true`, `CI_SERVER_HOST=gitlab.com`), no named global config; (f) (c) with an include of `acme-evil/x` | (a): no request; each variable use of the two pipelines `skipped (include acme/ci-lib:x.yml is not read (no local copy; remote reads to gitlab.com are not allowed))` (VD5), one note per use, class `follow`, no warning; (b): one Files API request per include to `gitlab.com`, anonymous only without `GITLAB_TOKEN`, rows as with both files read; (c): a request for `acme/ci-lib` only; `other/tools` is `skipped (include other/tools:y.yml is not read (no local copy; remote reads to gitlab.com are not allowed for other/tools))`; (d): requests to the tenant host (dedicated keeps the default); (e): as (a) (a named global config with the entry allows it); (f): no request for `acme-evil/x` (whole-segment match, VD75); E2E (wiremock), insta snapshots; P PT-C34 holds the unit and gate side. The PT-C34(k) control (D71) runs with `--no-api-includes`, since VD55 is per project (D552). |
| S71 | (V1e-1d, D620–D622) a pinned `$R/app:$TAG@sha256:<d>  # 1.0` where `TAG` = `1.1` and both tags serve `<d>` | `pinned (tag comment 1.0 corrected to 1.1, same digest)`; `--check` exits 1, the next run is `ok`. Variants: a retag followed by a bump under `block` is no moved tag; a word comment (`# latest`, `# approved`) stays; a followed tag without case D is not written |
| S72 | (V1e-1d, D625, D626; amends S55) `services: [$R/api:$A, $R/worker:$B]` with `A` = `2.4.1`, `B` = `2.5.0`, resolve anyway on | both `pinned`, `  # 2.4.1, 2.5.0`; a second run writes nothing |
| S73 | (V1e-1d, D625; amends S62, D439) S72's output, then `B` = `2.6.0` | only `worker`'s digest and item change (`# 2.4.1, 2.6.0`); equal tags collapse to one; a blocked neighbour keeps its item and does not stop the other |
| S74 | (V1e-1d, D624) a list whose number of items does not fit the images, or a word over several | a note: not read, never replaced; the moved-tag guard decides |
| S75 | (V1e-1d, D626) a third image joins a pinned line with a readable list | the list gains its tag at its position; refused beside a note or an unknown tag |

(rev. 6, A2) A scenario whose followed files, downstream roots or projects API answers come
from wiremock runs with the switch it needs (`--api-includes`, `--api-sources`,
`--api-downstream`, `--check-upstream`, `--own-path-api`), as noted in its row; S28–S30,
S41 and S42 run with `--api-includes` too. Each such scenario's default variant (no switch)
makes no request and is S63's case.

**Non-goals (step 1)**

- Settings, group, instance, pipeline, trigger, schedule, manual and dotenv variables. They are
  skipped with a reason that names the variable (*owner*). The tool does not read them over
  the API.
- Writing into followed external files, or searching other projects for readers of this
  project's variables (consumers of an orphan template, §7). (rev. 2: external includes are
  now read, §6.1. Rev. 3: downstream `trigger: project` pipelines are read too, §6.3;
  consumer search is deferred, §17.)
- (rev. 3) Following `remote:` and `template:` includes (§17); child pipelines keep VD19.
  (rev. 4: `template:` is planned through the Templates API, VD51; child pipelines are planned
  after V1 as milestone V2a, VD19; `remote:` stays skipped.)
- `$[[ inputs.x ]]` (step 2) and composition recipes such as `source_registry` +
  `source_image` + `source_tag` → `source_digest` (step 3). §11 only shows that they fit.
- Modelling `rules:if` truth, `workflow:rules`, or which jobs run.
- Shell semantics in `script:`. A variable read there counts as a non-image use (§5.6).
- Helm charts in variables (`UPSTREAM_CHART_REPO`, Ex1 and Ex11): they wait for M7 and M8.
- Reading predefined values from the CI job env (rev. 2, §6.5).

**Anti-goals** (each one is a failure; added to the spec's list)

- Writing a pin into a variable that something other than the same pulled artifact reads: a
  push destination, a tag that is built, a script, or another image.
- Pinning a push target. Step 1 targets only pull positions. A variable that also feeds a push
  position is skipped by the sharing rule (§5.6).
- Writing into a file the user did not select (context files and followed external files,
  §7).
- A different result for the same checkout, configuration and **readable inputs** in CI and
  locally (rev. 2; rev. 3, M9: a `CI_JOB_TOKEN` reads only public, internal or allowlisted
  projects, so a followed file may be readable locally and not in CI; the warning says so;
  rev. 4: the global config is read in CI only when named, PD44, and `check-upstream`
  defaults differ, VD58, so "same configuration" means the same effective settings, which
  `config show` prints; rev. 6: `check-upstream` is off in both, so no default of this design depends on CI; rev. 7,
  L9: the group layer (P PD33) and the global config (P PD44) still do, and they remain the
  stated exceptions; rev. 8: an answer at the `repo-remote-reads` prompt is an input of the
  run like a setting, and CI never prompts, P §9.10; rev. 8.1: so is the state file, read in
  every mode outside CI and never in CI, P §9.10).
- (rev. 6, *owner* A2) A GitLab API request made only to resolve variables that the user
  did not turn on (VD66) (rev. 8, *owner* O-3: a repository file's `true` counts as turned on
  once the user's `repo-remote-reads` gate applied it, P §9.10), or (rev. 8) to a host the
  user did not allow for remote reads (P §9.11, VD71); and (A1) a resolve-anyway pin that changes a definition or any
  text a push target or script reads (VD65).
- (rev. 3) Sending text from a followed file to a registry or host that is not trusted,
  without the user's opt-in (VD47); reading a local directory as a source because a
  repository's own config says so (VD48).
- (rev. 4) Sending an address written in a followed file to a host other than that file's
  host (VD59; rev. 5: and letting a repository's config or origin choose that host);
  treating a host as the user's own because a repository's config names it
  (P §11.2, PD36); printing followed text whose lookup was not allowed (VD62).
- Guessing a GitLab instance, a registry host or a run-time value. (rev. 8: the global
  `registry` key is the user's statement, not a guess, VD72.)
- Changing the output for any reference that has no variable (VG4).

---

## 3. Constraints

| Constraint | Source | Consequence |
|---|---|---|
| Byte-exact, idempotent edits; untouched bytes identical | spec §2 | every edit is a `Splice` inside one scalar token of one file; a definition edit appends or replaces bytes inside the value. A second run sees `…@sha256:` and reports `ok` |
| One read and one write per file (spec G3) | spec §2 | the run reads every file once, context and followed files included, and writes each run file at most once. A file that several passes need (a sibling checkout followed by another repository) is read once per run (VD43) |
| No secrets in files, logs, report or store | spec §2, §7.3 | the `origin` URL loses its userinfo when parsed (in CI it carries `gitlab-ci-token:<token>@`). The project pass reads no process env (rev. 2, §6.5). Followed files are fetched under the existing credential rules (D31, D37, D45) and are never stored or logged raw. Reasons quote variable **names** and parsed references, never raw variable values |
| No process env in pin-core | spec §7.1 (`Process::from_os` is the only reader) | `ProjectEnv` carries no env map (rev. 2). The host chain (D40) is built from `Process` as today |
| `scan` stays pure (D10); plugins resolve only via `Ctx` (D38) | spec | the project pass is pure over texts given to it (an injected file reader, §5.3). Network calls happen only through `Ctx`: in `resolve_use`, and in the follow phase that fetches external includes before the pass (§5.4) |
| One file = one plugin (D11) | spec | a project pass belongs to one plugin. Context files are read for that plugin only and are never claimed or written |
| Exit codes 0/1/2 and JSON `schema_version: 1` | spec §6.4, §6.5 | no new status. The conflict is `unresolved` (exit 1). Two optional row keys are added and v1 stays (VD20, §8) |
| Performance | owner | no network request beyond today's for the same set of artifacts (memo, one decision per edit site), plus, with `follow` on, at most one request per distinct external file per run (memoised; at most 150 per pass, VD45), and only for pipelines with a target use containing `$` or a variable definition in a run file (rev. 3, VD55; rev. 4, M1). (rev. 6, *owner* A2) Those requests happen only when the user turns a remote read on (`api-includes`, `api-sources`, `api-downstream`, `own-path-api`; VD66; rev. 8: or a repository file does and the user's gate applies it, P §9.10), and (rev. 8) only to a host allowed for remote reads (P §9.11, VD71): by default a run makes no GitLab API request beyond today's ref resolution of pinned references (and, rev. 7, M4c, the M4b-3 Releases API list under `--update` with `min-age-days > 0`, a core lookup of the same host and credentials). With `check-upstream` on (rev. 6: off by default everywhere, VD58), a followed file at a branch is asked of the API even when a local copy exists. Local work is linear in file size plus jobs × referenced names, with composition memoised per (scope, name); followed files have a size and node budget (VD54) |
| No new runtime tools | spec §2 | no `git` subprocess: `.git/config` is parsed (VD24); (rev. 3, *owner* Q2) local sources are read from git objects in process with `gix` 0.90, `default-features = false`, `features = ["sha1"]` (+121 crates, about +860 KB; `Zlib` added to `deny.toml`'s licence list). No Ruby |
| Untrusted input (rev. 3) | review H1, owner Q1 | a repository's config and CI files are written by whoever controls the repository; they may not widen what is read (VD48) or where followed text is sent (VD47); (rev. 4) nor where a followed file's addresses are sent (VD59; rev. 5: its `sources` URLs apply only to addresses in its own files, and a local copy's file host is its origin host), which host counts as the user's own (P §11.2, PD36), or what of followed text the report prints (VD62). (rev. 8, *owner* O-3) One stated exception: a repository file may turn on the remote reads (VD66; rev. 8.1, review r8 L4: every remote-read switch, not a fixed five; M2: so may a loose project's own root file below a trusted folder, gated as that project's repository file, P §6.1, §9.10); each `true` it adds passes the user's personal gate (`repo-remote-reads`, P §9.10, default `allow`), which no repository or group file can set, and every read goes only to a host the user allowed (P §9.11); the README states the residual risk (R20) |

---

## 4. Approaches

| | A: plugin-only | **B: core layer + GitLab semantics (chosen, *owner*)** | C: GitLab CI Lint API |
|---|---|---|---|
| Idea | pin-gitlab-ci resolves variables itself, inside today's per-file `pin_file` | pin-core: composed values with spans, project pass, sharing check, edit routing, rows. Plugin: GitLab scoping, merge, expansion, `CI_*` | send the config to `POST /projects/:id/ci/lint` and read `merged_yaml` and the jobs |
| Cross-file edits | impossible: `Finding.edits` are splices of the scanned file, and `pin_file` writes one file | native: every edit carries its `FileId` | not at all: the result has no positions (research §8) |
| Sharing check | per plugin, re-implemented later by helm (values) and actions (`env`) | once, in core | not possible without provenance |
| Offline, pure scan | yes | yes | no: network, token and project context on every run. Breaks D10 and orphan templates |
| Fidelity | same model as B | GitLab rules modelled, checked against Lint in live tests | exact for merge. Variables still unexpanded (`image:` is expanded by the Runner). Uses the real settings variables, which is out of scope anyway |
| Verdict | rejected: cannot write a definition in another file without breaking D11 or `pin_file`, and the next plugins would duplicate the core of it | **chosen** | rejected as the engine; **used as the oracle** in live tests (§10) |

Revision 2: following external includes (§6.1) adds network reads to B. They go through `Ctx`
in a phase before the pass; the pass itself stays pure over the files it is given (§5.4).

A narrower variant, resolving only variables defined in the same file, was rejected too.
Definitions usually live in the main file or a variables include, and the uses live in other
includes (*examples*).

How B relates to D10 ("no core `Reference`/`PinStyle` enum"): the core gets a model of
**provenance**: text pieces and where they are written. It gets no model of artifacts. What a
reference is, how it is pinned, and the pin style stay plugin and resolver policy (`decide_image`,
component policy). D10 is refined, not reversed (VD1).

---

## 5. Core model (pin-core)

### 5.1 Vocabulary

- **Definition**: a place that gives a name a value: a scalar with a byte span (a GitLab
  `variables:` entry; later an input default, a values key, an `env:` entry).
- **Part**: a piece of a composed value. Either **literal** text in a scalar (the use site, or
  inside a definition's value), a **variable**, which is a definition's own composed value,
  or **computed** text that the plugin derives (a predefined `CI_*`) and that is never editable.
- **Composed value**: a sequence of parts. Its text is the concatenation. The reference that
  is resolved is the composed text of a use.
- **Use**: a target position (image, service, image-path, include component or project) that
  produces a composed value in one evaluation context (a job). The same use site evaluated in
  three jobs gives three uses.
- **Occurrence**: any other `$NAME` that reads a definition: `script:`, `rules:`, another
  key, a push input, a trigger that forwards variables, a use of a disabled kind (rev. 4,
  L2: `Policy::kind_off`, named `(pinning off by <rule>)`, VD9), an ignored reference, a use whose category rule is `off` (VD35), a definition that reads it and is not
  part of the same reference (VD36). A use that cannot be composed also blocks what it read
  (VD37).
- **Followed file** (rev. 2): an external include read as context (§6.1), or (rev. 3) a file
  of a downstream pipeline (§6.3). Its sites appear in `uses` and reasons under a label
  (VD42); it is never written. (rev. 4) It has a **file host**: the GitLab host its naming
  include was sent to, or the host of the `sources` URL it was read through (VD59).
- **Followed text** (rev. 3): a `Part::Literal` whose site lies in a followed file. A use whose
  composed text holds followed text is subject to the leak guard (VD47); (rev. 4) the report
  prints it only if the lookup was allowed (VD62).
- **Edit site**: the one scalar that receives the pin for a use. It is the scalar that holds
  the **last character** of the composed text, the *tail leaf* (§5.5). It is a definition or
  the use site itself.
- **Group**: all uses with the same edit site. One group gives one decision and one row.

### 5.2 Types (new module `pin_core::origin`, no feature gate, pure)

```rust
/// A file of one project pass (index into the pass's file table).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

/// A scalar token in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub file: FileId,
    /// 0-based line of `span.start`.
    pub line: usize,
    /// Byte range of the token, quotes included (as `yaml::ScalarRef::span`).
    pub span: Range<usize>,
    /// Byte range of the value inside the token when those bytes equal the decoded value
    /// (plain or quoted, no escape, no `''`, one line); `None` = never edited inside.
    pub verbatim: Option<Range<usize>>,
    /// A trailing comment may go at the end of `line` (today's `PinTarget::comment_ok`).
    pub comment_ok: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DefId(pub u32);

pub struct Definition {
    pub id: DefId,
    pub name: String,
    /// The value scalar (hash form: the `value:` scalar).
    pub at: Site,
    /// For reasons: "top-level", "job build", "hidden job .tpl", …
    pub scope: String,
    /// `Some(reason)`: never an edit site (`options:`, block/multi-line scalar, a
    /// conditionally included file, …). Uses whose tail is here are skipped with `reason`;
    /// values that cannot be read at all (matrix, typed plain scalar) fail composition.
    /// (rev. 4, L7) A `Skip` carries its class from creation (VD56).
    pub frozen: Option<Skip>,
}

pub enum Part {
    /// Text of scalar `at`; `range` indexes its decoded value.
    Literal { at: Site, range: Range<usize>, text: String },
    /// A definition's composed value, read at a `$NAME`.
    Var { def: DefId, parts: Vec<Part> },
    /// Computed by the plugin (a predefined variable, a separator); never edited.
    Computed { name: String, value: String },
}

pub struct Composed { pub parts: Vec<Part> }

impl Composed {
    pub fn text(&self) -> String;
    /// Every definition reached, transitively.
    pub fn defs(&self) -> BTreeSet<DefId>;
    /// The non-empty leaf holding the last character, with the definitions it was read
    /// through (outermost first); `None` for an empty text.
    pub fn tail(&self) -> Option<Leaf<'_>>;
    /// The splice replacing `range` of `text()` with `with`. `range` must lie inside one
    /// `Literal` leaf (an insertion at k belongs to the leaf that ends at k, so k = len
    /// is the tail) whose site is verbatim; byte = `verbatim.start` + offset in the
    /// decoded value. Else `Err(reason)`.
    pub fn splice(&self, range: Range<usize>, with: &str) -> Result<(FileId, Splice), String>;
}

pub enum Leaf<'a> {
    Literal { at: &'a Site, range: Range<usize>, text: &'a str, via: Vec<DefId> },
    Computed { name: &'a str, value: &'a str, via: Vec<DefId> },
}

pub struct Use<T> {
    pub kind: &'static str,
    /// The target scalar (use site).
    pub at: Site,
    /// Evaluation context for reasons and dedup ("job build", "top-level", …).
    pub context: String,
    /// `Err` = skipped at the use site (undefined, run-time, cycle, unreadable include, …).
    pub value: Result<Composed, Failed>,
    /// From `image-paths` (D65): the user declared this scalar an image.
    pub explicit: bool,
    /// Plugin data for `resolve_use` (e.g. component parts).
    pub target: T,
}

/// A composition that failed (rev. 2). `defs` = every definition it read, before and after
/// the failing part; the use still blocks them (§5.6 rule 2b, VD37).
pub struct Failed {
    pub reason: Skip,
    pub defs: BTreeSet<DefId>,
    /// rev. 6 (§5.9 case E, VD64): set only when the sole reason is an external include
    /// that was not read (VD5, VD41, VD66): the composition from the files that were read.
    /// `None` for every other failure. rev. 7 (M2): with case E enabled for every name it
    /// reads, the use joins the group of this composition's tail definition (step 3).
    pub as_seen: Option<Composed>,
}

impl<T> Use<T> {
    /// rev. 6 (VD65): the splice that inserts `with` at the end of this use site's own
    /// scalar (after its last literal byte or its last `$NAME`/`${NAME}`), for a
    /// resolve-anyway pin. `Err(reason)` when the site is not in a run file or its end is
    /// not verbatim (an escape or a fold at the end of a quoted scalar). rev. 7 (L5): an
    /// `Err` skips this site only.
    pub fn splice_end(&self, with: &str) -> Result<(FileId, Splice), String>;

    /// rev. 7 (H1): the **recorded tag** of a use-site pin whose tag comes from a variable:
    /// the single word of the trailing comment on the use site's line (`# 2.4.1`), or `None`
    /// (no comment, or not one word). The plugin compares it with the composed tag (§5.7).
    pub fn recorded_tag(&self) -> Option<&str>;
}

/// rev. 4 (L7, VD56): a skip or unresolved reason with its class, set where the reason is
/// created; no later mapping from text to class. `ReasonClass` lives in `pin_core::report`
/// (P §10.6).
pub struct Skip { pub class: ReasonClass, pub text: String }

/// Where a group's pin is written (rev. 2, §5.5, VD33): the policy design's `where` value.
pub enum Class { Literal, Variable, VariablePart }

pub struct Occurrence {
    pub def: DefId,
    pub at: Site,
    /// For the reason: "script", "rules", "key build.variables.PUSH_ARGS",
    /// "forwarded to a downstream pipeline", "pinning off by <rule>" (rev. 4, L2: a use of
    /// a disabled kind, VD9), "ignored", …
    pub what: String,
}

pub struct Project<T> {
    pub defs: Vec<Definition>,
    pub uses: Vec<Use<T>>,
    /// Transitive: an occurrence of `IMG` whose value reads `$TAG` is also one of `TAG`.
    pub occurrences: Vec<Occurrence>,
    /// Per-file target sites this pass took over: their per-file targets are dropped.
    pub claimed: BTreeSet<(FileId, usize /* span.start */)>,
}

/// What `resolve_use` decides, in composed-text coordinates.
pub struct Plan {
    pub status: Status,
    /// rev. 4 (L7): carries its class (VD56).
    pub reason: Option<Skip>,
    /// Non-overlapping; each must route through `Composed::splice`.
    pub edits: Vec<TextEdit>,
    /// `␣␣# {comment}` after the edited scalar's line (components, includes).
    pub comment: Option<String>,
}
pub struct TextEdit { pub range: Range<usize>, pub with: String }
```

The core helpers for images live in `pin_core::oci` (feature `oci`):
`plan_image(ctx, text: &str) -> Plan` = `ImageRef::parse` + `decide_image` (unchanged), mapped
to text edits. A pin with no digest inserts `@<d>` at `len`. A re-pin replaces the
`sha256:<hex>` range after the last `@`. An update replaces the tag range (after the last `:`
that follows the last `/`, up to `@` or the end) and inserts or replaces the digest. The tag
range must lie in the tail leaf, or the update is not offered and the reference is pinned
only (VD13).

**As built (V1d-1, D355).** `Use::splice_end(&self, text: &str, with: &str)` and `Use::recorded_tag(&self, text: &str)` take the file text, because a `Use` holds a `Site`, not the text. `splice_end` refuses (`NOT_VERBATIM`) a double-quoted end with a `\` in its last 10 bytes and a single-quoted end whose inner text ends with `''`; plain and quoted multi-line tokens are accepted. `recorded_tag` returns `None` for block scalars.

### 5.3 Plugin contract additions (`pin_core::plugin`)

```rust
pub trait Plugin: PluginMeta {
    // unchanged: type Target; scan; scan_selected; ignore_key; resolve
    // rev. 2: `project_env` removed (no process env reaches the pass, VD22).
    /// External files the pipelines in `files` include, as far as the files read so far show
    /// (pure). The follow phase (§5.4) fetches them and asks again until nothing new appears.
    fn externals(&self, files: &dyn ProjectFiles, env: &ProjectEnv) -> Vec<Want> { vec![] }
    /// The project pass. Pure over `files`. `None` = per-file only (today's behaviour).
    fn project(&self, files: &dyn ProjectFiles, env: &ProjectEnv, sel: &Selection)
        -> Option<Project<Self::Target>> { None }
    /// rev. 4 (L8, VD63): one parse per group. The parsed reference (an `ImageRef`, a
    /// component address) that both `location` and `resolve_use` read, so the host the
    /// leak guard checks is the host the lookup is sent to. Pure.
    type Parsed;
    fn parse_use(&self, u: &Use<Self::Target>, text: &str) -> Result<Self::Parsed, Skip>;
    /// rev. 3: where resolving would send requests (P §8.3 `Location`: registry host +
    /// repository for images, GitLab host + project for components and project includes),
    /// pure. `None` = no location can be derived (the leak guard then treats it as untrusted).
    /// rev. 4: reads the parsed value, not the text.
    fn location(&self, p: &Self::Parsed) -> Option<Location>;
    /// Policy for one group (called once per edit site), via `Ctx` only (D38). Called
    /// only when `project` returned `Some`; the default is
    /// `unresolved (internal: no project policy)`. rev. 4: receives the parsed value.
    async fn resolve_use(&self, ctx: &Ctx, u: &Use<Self::Target>, p: &Self::Parsed, d: &Decision, recorded: Option<&str>) -> Plan;
}

pub struct ProjectFile {
    pub id: FileId,
    /// Relative to the git root, `/`-joined (what `include:local` names).
    pub rel: String,
    /// Shown in rows and reasons (relative to the cwd, `walk::shown`).
    pub display: String,
    /// Routed to this plugin in this run (may be written); `false` = context file.
    pub in_run: bool,
    /// rev. 2: `Some` = a followed external file (`in_run` is `false`; `display` is its label).
    pub external: Option<External>,
    pub text: Result<Arc<str>, String>,
}

/// rev. 2: one external include to read; the first alternative that can be read wins
/// (a component: `templates/<name>.yml`, then `templates/<name>/template.yml`).
/// rev. 3: also a downstream pipeline's `.gitlab-ci.yml` (§6.3).
/// rev. 5 (r4 M1): `in_followed_file` = the address is written in a followed file (a nested
/// include, or a trigger in a followed file); then no repository-layer `sources` entry applies.
pub struct Want { pub label: String, pub alternatives: Vec<External>, pub in_followed_file: bool }

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum External {
    /// A file of a GitLab project: `include:project`, a component template, a local
    /// include inside a followed project file, or (rev. 3) a downstream pipeline's root file.
    /// `git_ref: None` = the default branch. rev. 4: `host` is the file host of the file
    /// that names it (VD59); a `sources` URL may replace it with the URL's host, never
    /// with any other. rev. 5 (r4 M1): a repository-layer URL only when the address is
    /// written in this repository's own files; a file read from a local copy gets the
    /// copy's origin host as its file host.
    Project { host: String, project: String, git_ref: Option<String>, file: String },
    // rev. 3: `Remote` (`include:remote`) and `Template` (`include:template`) are removed;
    // such includes are not followed in this version (VD51, §17).
}

/// The run's files plus on-demand reads of other repository files.
pub trait ProjectFiles {
    fn run_files(&self) -> &[ProjectFile];
    /// A repository file by `rel` (read once, cached). Refuses paths that leave the git
    /// root (`..`, absolute, symlink target outside).
    fn get(&self, rel: &str) -> Option<&ProjectFile>;
    /// Repository files matching a GitLab include glob (`*`, `**`), honouring `.gitignore`.
    fn glob(&self, pattern: &str) -> Vec<String>;
    /// rev. 2: a followed file. `None` = not fetched yet (the plugin lists it in `externals`);
    /// `Some` with `text: Err` = it could not be read.
    fn external(&self, e: &External) -> Option<&ProjectFile>;
}

pub struct ProjectEnv {
    pub git_root: PathBuf,
    /// The run's primary GitLab host `host[:port]` (D40), and whether a source other than
    /// the built-in default `gitlab.com` set it.
    pub gitlab_primary: String,
    pub gitlab_explicit: bool,
    /// The resolve set {primary} ∪ `gitlab-hosts`, each `host[:port]` (D40). rev. 4: a
    /// repository can widen it (`gitlab-hosts` is a repository key), so it is never a trust
    /// signal (VD47, P §11.2).
    pub gitlab_hosts: BTreeSet<String>,
    /// `remote "origin"` of the git root, userinfo dropped; `None` = absent/unparseable.
    pub origin: Option<Remote>,
    /// rev. 2: `[plugins.gitlab-ci] follow` (P §9.6: on).
    pub follow: bool,
    /// rev. 2: project path → source, in VD39's order: `[plugins.gitlab-ci.sources]` entries
    /// (rev. 3: local paths only from the global or a trusted group layer, VD48), then the
    /// run's repositories by their origin, then (rev. 3) the checkouts directly below
    /// `group_dirs` (P §9.2) by their origin; this repository included. rev. 5 (r4 M1): for
    /// a want with `in_followed_file`, an entry from the repository layer is passed over
    /// and the nearest global or trusted-group entry for the project serves, if any (the
    /// builder keeps both).
    pub sources: BTreeMap<String, Source>,
    /// rev. 3: P §9.2, trusted group folders only (P §6.1); empty in CI unless
    /// `group-config-in-ci` and a named global config listing them (PD33, PD44; rev. 5).
    pub group_dirs: Vec<PathBuf>,
    /// rev. 4 (VD58): `[plugins.gitlab-ci] check-upstream`, effective value (rev. 6:
    /// default off everywhere; rev. 4–5: on outside CI, off in CI).
    pub check_upstream: bool,
    /// rev. 6 (VD66, P §9.9): the remote-read switches, effective values, default off.
    /// `api_includes`: the Files API serves a want no local source serves (§6.1 source 4).
    pub api_includes: bool,
    /// `api_sources`: a `Source::GitLab` entry (a `sources` URL) may serve a want.
    pub api_sources: bool,
    /// `api_downstream`: the Files API serves a downstream root (§6.3) no local source serves.
    pub api_downstream: bool,
    /// rev. 8 (VD71): the four switches above are the values **after** P's gate (P §9.10):
    /// a repository `true` that the gate did not apply arrives `false`. The pass never asks.
    /// rev. 8 (VD71, P §9.11): hosts (`host[:port]`) allowed for remote reads; a read whose
    /// host is not in the set is not made, as if its switch were off, with the host named.
    /// rev. 8.3 (VD75, P PD70): per allowed host an optional list of project-path prefixes
    /// (`None` = every path); a read whose project path is not covered is not made.
    pub remote_read_hosts: BTreeMap<String, Option<Vec<PathPrefix>>>,
    /// rev. 4 (VD60): the derived own registry path (P §11.2) as `$CI_REGISTRY_IMAGE`'s
    /// value. `None` = not needed (no file of the pass contains `CI_REGISTRY_IMAGE`;
    /// rev. 8, VD72: or `CI_REGISTRY`; rev. 8.1, L6: each as a whole name, §5.4 step 2b);
    /// `Some(Err(reason))` = unknown. Filled by the caller through `Ctx` before `project`.
    /// rev. 8 (VD72): `$CI_REGISTRY` = its `host[:port]` part; no field of its own.
    pub registry_image: Option<Result<String, String>>,
}
pub struct Remote { pub host: String, pub path: String } // path without leading `/`, `.git`
pub enum Source {
    /// rev. 3: a git checkout, read at the include's ref from its object database (VD40,
    /// VD50), never from the working tree (VD57). It qualifies only if its origin path is
    /// the project (and, when `host` is `Some`, its origin host is the include's host) and it
    /// is owned by the current user or root, or is a child of a `trusted-groups` folder (VD48, VD49, D648).
    /// `host: None` for a `sources` path. rev. 5 (r4 M1): the file host of a file read from
    /// it is the checkout's origin host (VD59), for a `sources` path too.
    Local { dir: PathBuf, host: Option<String> },
    /// A `sources` URL: the project `project` on `host` (a resolve-set host, VD44; V1e-2b,
    /// D682: for a global or trusted-group entry also a host the global `[hosts]` allows). rev. 4:
    /// `host` becomes the file host of every file read through it (VD59). rev. 5 (r4 M1):
    /// `from_repo` = set in the repository layer; such an entry serves only wants without
    /// `in_followed_file`.
    GitLab { host: String, project: String, from_repo: bool },
}
```

`pin_core::git::read_at(dir, git_ref: Option<&str>, path) -> Result<(ObjectId, Arc<str>),
GitReadError>` (rev. 3) is the only `gix` user: `gix::open(dir)` (exactly that directory),
the ref order of VD50, `peel_to_commit`, `commit.tree().lookup_entry_by_path(path)`; a tree
entry that is not a regular blob (a symlink, a submodule) is refused. `GitReadError`
distinguishes *not found* (try the next source) from *unusable* (reftable, SHA-256, missing
object: next source and a `verbose` note).

`DynPlugin` gets the object-safe counterparts. `pin_core::git::origin(root) -> Option<Remote>`
parses `.git` (a directory, or a `gitdir:` file followed through `commondir`) and
`[remote "origin"] url`. It handles `https://[user@]host[:port]/path(.git)`,
`ssh://[user@]host[:port]/path`, and scp-like `user@host:path`. The port of an ssh URL is
discarded (VD24).

**As built (V1d-1, D350–D353).** `parse_use(&self, u, text, env: &ProjectEnv)`: an include's host is `env.gitlab_primary`. `Plugin::artifact(&Parsed) -> Option<String>` is rule 1's identity; `None` compares the composed text. `ProjectEnv` lives in `pin_core::plugin` with `Default`; `gitlab_hosts` is a `Vec<String>` in config order (D339; this amends the `BTreeSet` above). `DynPlugin` and gitlab-ci's `resolve_use` come with V1d-2 (D353).

**As built (V1d-2b, D389, D398, T22 M1).** `resolve_use(ctx, u, p, d, recorded)`: the pass decides once per use (`Decision`, D389) and passes the representative's decision. `recorded` is the representative's recorded tag (`Use::recorded_tag`, the version comment, D398 L3), so a variable-composed pinned component keeps the comment and moved-tag checks (T22 M1). When the representative's `Updated` edit crosses parts of a value, it is resolved again with `update.enabled = false` and pinned (row 50, D398 F2). `oci::plan_image` is the image sibling of `pin_inline_image` and shares `decide_image` (D389).

### 5.4 The project pass (replaces the per-file loop of `run`, spec §6.3)

`pin_core::run::run_project(routes, ctx, o, envs, files) -> Report`. One pass per (project,
plugin): projects in P §5.9's order, and inside a project the plugins in route order (rev. 3,
L2; rev. 2 said the reverse). A project is a git
repository as the policy design defines it (P §5); the run's files are
partitioned by it, and each project gets its own `ProjectEnv`, roots and variable scope.
Variables never cross projects; a project's files may still be another project's followed
source (§6.1).

1. **Read**: each routed file is read once per run (VD43); every pass that needs a file sees
   the text of that one read, never another pass's writes. Failure → `FileError::Read`, exit
   2, as today. **Amended (V1a, D291):** one physical file under two names (the same canonical path, or hard links of one inode) is one table entry, read once. A later name, in a later round or pass, plans on the bytes an earlier name wrote, so V1d's overlay and post-check (step 7) start from the table entry, not from the first read.
2. **Scan**: per-file `scan_selected` as today. Failure → `FileError::Parse`, exit 2.
2b. **Follow** (rev. 2) when `follow` is on: loop { `wants` = `externals(files, env)` not yet
   fetched, for pipelines with at least one target use containing `$` or (rev. 4, M1) a
   variable definition in a run file (VD55); none → stop; fetch each want's first readable
   alternative from VD39's source order }. (rev. 4) A want is sent only to its file host
   (VD59); with `check-upstream` on, a want at a branch-like ref asks the API before the
   local copy (VD58). (rev. 6, *owner* A2, VD66) A `sources` URL serves a want only with
   `api_sources`, and the API fallback only with `api_includes` (`api_downstream` for a
   downstream root); a want that no allowed source serves gets `text: Err("is not read (<local>;
   api-includes = false)")` (or `api-downstream`; `<local>`: §6.1, rev. 7, L2), a `verbose` note and no
   warning, so a default run sends no Files API request. (rev. 8, VD71) A switch that is on
   still serves a want only when the want's host (the file host; a `sources` URL's host) is
   in `env.remote_read_hosts` and, when the host has `remote-read-paths`, its project path is covered (P §9.11; rev. 8.3, VD75); otherwise `Err("is not read (<local>; remote reads
   to <host> are not allowed)")` (a passed-over URL: `is not used (remote reads to <host> are
   not allowed)`), a `verbose` note; `check-upstream` then reads the local copy first.
   (rev. 8.3.1, review r83 M2, P PD70) The project path of every want (and of a `sources`
   URL, checked as written when the URL is validated, VD74) is parsed once into ASCII segments
   `[A-Za-z0-9_.-]+`, none `.` or `..`, none empty, no `%`; a want whose path fails gets
   `Err("is not read (<local>; invalid project path)")`; the parsed value is matched against
   the prefixes and is the value URL-encoded into the request. (rev. 8.3.1, review r83 H1,
   VD76, P PD71) No remote read follows a redirect: a 3xx gives `Err("is not read (<local>;
   project moved)")`, a `verbose` note of class `follow`, no second request (`check-upstream`:
   the local copy). The switch is tested first, so an off switch keeps its rev. 6 reason. The gate of P §9.10 ran
   before `project`; the pass sees its outcome only through the switches. (rev. 5, r4 M1) A repository-layer `sources` URL serves only wants
   without `in_followed_file`; a file read from a local copy has the copy's origin host as
   its file host, and `check-upstream` asks that host.
   `Source::Local` (rev. 3) reads `<file>` at the want's ref through `git::read_at` (VD40,
   VD50); *not found* or *unusable* → the next source. `Source::GitLab` and the API fallback
   use `Ctx::gitlab_file(host, project, ref, file)` (new, memoised per run; Files API
   `GET /projects/:id/repository/files/:path/raw?ref=<ref or HEAD>`; credential rules D31,
   D37, D45 and the resolve-set host gate unchanged). Each result becomes a `ProjectFile`
   with `external` set; a text over the budget (VD54) is a failure. A failure sets
   `text: Err(msg)` and emits a `follow` warning once per (label, message) (P §10; rev. 3,
   L3: `file` = the label, no line). A 401/403/404 from a host whose credentials are not
   bound adds the D45 hint (`bind it in <global config path>`) and, with `CI_JOB_TOKEN`, the
   hint `the job token reads only public, internal or allowlisted projects` (rev. 3, M9).
   At most 150 external files per pass (VD45). Fetches run at most `o.concurrency` at a time.
   (rev. 4, VD60) If any file of the pass contains the text `CI_REGISTRY_IMAGE` (rev. 8,
   VD72: or `CI_REGISTRY`; rev. 8.1, review r8 L6: each as a **whole name**, with no
   `[A-Za-z0-9_]` byte before or after it, so `CI_REGISTRY_USER` and `CI_REGISTRY_PASSWORD`
   do not count; rev. 8 matched the bare token `CI_REGISTRY`), the caller
   sets `env.registry_image` from `Ctx::own_registry_path` (P §11.2) before the pass
   (rev. 6: its projects API step only with `own-path-api`, VD67).
   (rev. 5, r4 M3) A downstream pipeline X's files count for this test only when X is this
   project itself: otherwise their `$CI_REGISTRY_IMAGE` is X's own, which the pass derives
   without a request or stays unknown (§6.3).
   Then `project(files, env, sel)` when the plugin has one (rev. 3: whatever the variable
   classes, VD34). Per-file targets whose site is in `claimed` are dropped. Every per-file
   target whose value contains `$` must be claimed (an invariant, tested); `%NAME%` stays a
   per-file `unparseable reference` as today.
3. **Group** (pure): drop uses of disabled kinds (rev. 4, L2: a kind with
   `Policy::kind_off`; occurrence `pinning off by <rule>`, VD9) and uses whose ignore key
   matches; both kinds of dropped use become occurrences (VD9, VD10). Each `Ok` use goes to the group of its
   tail leaf's site and gets the group's class (§5.5). (rev. 3, M4) Only then is each use of
   a group decided by the rule table (P §8.5) with (kind, the group's class, whose). A group
   whose uses are all `off` gets one `skipped (pinning off by <rule>)` row at its edit site
   and is not looked up; its uses are occurrences for every other group they read (VD35).
   In a group with `off` and other uses, each `off` use is an occurrence (VD35). A use whose
   tail is `Computed` is marked skipped (`the reference ends in $X (computed; nothing to
   edit)`), and so is a use whose tail definition is `frozen` (the frozen reason).
   `Err(Failed)` uses keep their `defs` (VD37).
4. **Share check** (pure, §5.6) per group, producing `unresolved` or `skipped` rows without a
   resolver call. Rule 1 runs before every skip, including the marks of step 3 (VD38).
   (rev. 6) It records **every** outcome that applies to the group, in VD38's order, not
   only the first.
4a. **Resolve anyway** (rev. 6, *owner* A1, §5.9, VD64, VD65; pure given `Policy::anyway`;
   rev. 7: M1, M2, L5).
   - **Case E is one more outcome of the existing group** (rev. 7, M2). A use that failed
     only because an external include was not read (`Failed.as_seen` is `Some`) and whose
     every variable is enabled for case E joins the group of its `as_seen` tail
     definition at step 3, with that group's class, like an `Ok` use. Step 4 then records E
     as one more outcome of that group, so rules 1, 2, 2b and 4 and the context and
     followed-file skips still look at it (S60 variant). A use for which E is not enabled
     keeps VD5's skip and joins no group, so a default run's rows do not change. When the
     group is not dissolved, its E-use keeps VD5's skip row at the use site and the group's
     row is that of its first outcome that is not enabled. A use that
     reads a frozen definition (VD6) or a conditional or matrix name (VD17, VD18) never
     joins: its value is uncertain (S61).
   - **Dissolve.** A group whose outcomes from step 4 (E included) are all §5.9 cases
     enabled for its variable is dissolved. If it has no use in a run file, or its composed
     text already holds a digest, nothing changes: the row of step 4 stays. Otherwise a
     group that is not dissolved gets the row of its first outcome that is not enabled, as
     before.
   - **Site groups, per site** (rev. 7, M1). New groups are built per **site**, not per
     use. A site is one use-site scalar; a template, an anchor alias or a `!reference`
     that several jobs share is one site, however many (site, `context`) uses it has. For
     each run-file site that holds a use of a dissolved group, a **site group** is formed
     only when **every** group that has a use at that site is dissolved. It takes every
     use evaluated at the site from any group, in every job. Its edit site is the end of
     the use-site scalar (`Use::splice_end`); class `literal`; decided by the rule table
     with that class; flag `anyway = <case keys>` (all that applied, §5.9). Rule 4 then
     runs across jobs on the site group's uses: equal artifacts → one group, pinned once
     (S61 (e)); different artifacts (a job overrides `TAG`) → `unresolved (resolves to
     different artifacts per job: …)` at the site (S61 (f)). If some group with a use at
     the site is not dissolved, no site group is formed there and the site is left
     unchanged; each group keeps the class and status of its step-4 outcome. (V1e-1c, D495) The
     row's text names the first blocking site in file order: `resolved anyway needs every use
     at <file>:<line> to be resolved anyway`, or `resolved anyway needs <file>:<line> to hold
     no definition's value`. That site need not be the root cause (D616); a conflict stays
     `unresolved`, so no exit code changes. Other uses (context,
     followed, downstream sites) and occurrences are left as they are; the definition is
     no edit site and is never written.
   - **`splice_end` fails** (rev. 7, L5). If `Use::splice_end` returns `Err` for a site
     (a block scalar, an escape at the end, a site in a context file), only that site is
     skipped: `skipped (<Err text>)` at the use site, class `policy`. The group's other
     sites are still pinned, because each site pin stands alone and the definition is
     never written.
   - Site groups made here go on to the leak guard like every group.
4b. **Leak guard** (rev. 3, VD47) per surviving group, last of the checks: the representative
   is the first use (file order, then line) whose composed text holds no followed text. If
   every use holds followed text, the representative is the first use. (rev. 4, VD63) The
   representative's text is parsed once, `parse_use`; `Err(skip)` skips the group with that
   reason. The group is looked up only if `Ctx::trusted_destination(&location)` (P §11.3)
   holds for `location(&parsed)`, or `send-followed-text` is on; else it is
   `skipped (text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway))`
   (rev. 4, V-Q11), `<label>` = the first followed file the text comes from, `<host>` = the
   location's host (`an unknown host` when `location` is `None`; rev. 4, VD62: `a host
   named in <label>` when the host's characters come from followed text).
5. **Resolve**: one `resolve_use` per surviving group with its representative's parsed value
   (step 4b, VD63), plus today's `resolve` for the unclaimed per-file targets, at most `o.concurrency` in
   flight across the whole plugin (VD15). The memo (§6.7 of the spec) is unchanged. (rev. 7,
   M4c) The M4b-3 release-list request for the group's reference is part of its
   `resolve_use`, so VD63's property (every request goes to the host of `location(&parsed)`)
   and the leak guard (step 4b) cover it.
6. **Route**: the `Plan.edits` of the representative go through `Composed::splice`. Every use
   of the group must route to the same splices; otherwise the group is
   `unresolved (internal: uses route differently)`. A `Plan.comment` uses today's
   `trailing_comment` on the edited scalar's line. If `!comment_ok`, the group is
   `skipped (no safe place for comment)`, as today. (rev. 7, H1) A site group of step 4a
   always writes the comment `  # <composed tag>` (§5.9, VD65); here it is part of the
   pin, not an extra. If `!comment_ok`, or a `#` already follows the token and what
   follows it is not `# <composed tag>`, the group is `skipped (no safe place for
   comment)` and no digest is written. Comments of site groups on one line coalesce into
   one `# <tag>` when their tags are equal (S55's flow sequence). (V1e-1d, D625, D626) Different
   tags are written as one list in the images' order (`  # 2.4.1, 2.5.0`); a line whose comment
   is a note, or whose neighbour's tag is not known, is `skipped (no safe place for comment)`.
7. **Post-check** (simulate, then verify; VD16): apply all planned splices to in-memory
   copies, re-run `project()` over them, and require (a) every use of an edited group
   composes to its planned new text, and (b) every other use's composed text is unchanged
   (rev. 6: and, for a resolve-anyway group, (c) no definition's bytes changed, so every
   occurrence reads the same text as before). A
   group that fails becomes `unresolved (internal: edit changes another reference)` and loses
   its edits. One more round follows. If that fails too, no project edit of the plugin is
   written and every edited group gets that reason.
8. **Write**: per run file, merge the per-file findings' splices with the group splices, run
   today's `mark_overlaps` across both, `coalesce_comments`, and write once unless
   `dry_run`/`check`. Context files and followed files are never written.
9. **Rows**: per-file findings as today. One row per group at its edit site (§8). One row per
   distinct (use site, reason) for skipped uses. Rows sit in run files only: a group whose
   edit site is in a context file is reported at its first use site in the run (§7); a
   group or skipped use with no site in the run gives no row, just as a context file's
   per-file targets give none. Order: route order of the file, then line, then column.
   (rev. 4, VD62) A group that was not looked up and whose text holds followed text shows
   its reference as written at the use site (`evil.example.com/x:$T-1`), never composed.
   (rev. 6) A resolve-anyway group's row is a use-site row with the optional key
   `resolved_anyway` (§8; rev. 7, L6: every case that applied, not only the first).
10. **End of run** (rev. 4): the `send-followed-text` warning whenever the setting is on
   (L5, §9); the orphan note in the end-of-run summary (VD61). (rev. 6, *owner* A3, VD68)
   At `verbose` and above, one note per (site, name, reason) for every variable found but not
   resolved (§8).

The post-check runs `project()` over an overlay of `ProjectFiles` that serves the edited
texts.

A write failure behaves as today: the file's rows are replaced by its error entry.

**As built (V1d-1, D355, D360, D366, D368, D373).** Step 2 (claims): the claim join is by `(FileId, start)` and kind (D373). A use with no joined target fails with `no editable position: the value comes from an anchor or !reference` (class `policy`) and still blocks its definitions. Past the budget every `$` target is claimed and fails with `the project model exceeds its limit`; `Project.exceeded` is set (D373 amended T45 M-3). Step 3: a group is keyed by its tail leaf's site, its class is the strongest class of its uses (D360). Step 4a: `splice_end` refuses block scalars (D355; the rev. 7 L5 rule stands, rev. 6's freedom is superseded). `tail_check` runs once after the loop over the final `Defs` (D368).

**As built (V1d-2b, D392–D403, D397–D400, D409).** `pass::plan` (`crates/pin-core/src/run/pass.rs`) runs the steps of this section in this order: the pre-scan (`prescan::env`, then `prescan::again`, which rebuilds the model once when a run file names a registry variable, D404); step 3 `decide::uses` (drop, parse, decide: D396); step 4 `decide::check` (share outcomes, then the leak guard); step 5 `resolve` (one `resolve_use` per group, the per-file targets under one semaphore, VD15, D395); step 6 `route::edits`; step 8 `merge::merge` and `merge::guard`; step 7 `post::check` on that guarded set, with the `merge::def_pins` callback (D399); steps 9–10 `rows::assemble` (D403). Step 4a (resolve anyway) is V1d-3. Two order differences from the numbering above: the post-check runs after the merge, because it must check what is written (D399), and routing runs before the merge.
- *Exceeded (D397, D409).* A model past its unit budget or its occurrence step cap (`Project.exceeded`: `Budget` or `ScanCut`) resolves no group and writes no group edit. Its uses are `Err(OVER)` and get `skipped (<exceeded_reason>)` rows that name the cause: `the project model exceeds its limit (raise limits.project-units)` for `Budget`; `the project model exceeds its scan limit (raise limits.project-units)` for `ScanCut` (the occurrence step cap scales with the same setting). Per-file targets without `$` are unaffected. A post-check model that exceeds makes every edited group `unresolved (internal: <exceeded_reason>)`. Accepted (security review 2b, L2): a literal per-file pin that an alias reads stays in an exceeded project, as with `--no-variables`; README "Behaviour changes (V1d)" documents it.
- *Touching and reserved sites (D400).* In the merge, a group splice and a per-file splice that overlap or touch give both `internal: overlapping edits`. A per-file finding at a group's edit site is dropped with its comment only when its token equals the group's token; at the edit site of a refused or failed group it is dropped, and the group's row names the refusal. A per-file target the per-file scan filtered out at a group's edit site reserves the site: the group writes nothing (`skipped (the reference is also used in …)`). A definition that an unpinned use reads is not pinned per file, and the pin's drop gets a `skipped` row (the Q1 drop). A group splice in a non-run file is `unresolved (internal: edit outside the run files)`. `run.rs` `overlaps` is unchanged.
- *Post-check and routing (D398, D399).* Uses compare by what they resolve to: a use `Err` before and after is unchanged whatever its reason (F1); a use is checked against a group only when it is one of the group's uses (L1). A group whose update crosses parts of a value is pinned (row 50, F2). The recorded tag and the version comment are one rule, `edit::version_in` (L3).

**As built (V1d-3, D410–D438).** Step 4a is `run/pass/dissolve.rs` `step4a` (async; `dissolvable`, `first_not_enabled`). Its case tags come from `share.rs` `check_cases` (D413) and its switches from `Policy::anyway` (`policy/decide.rs`; the settings type is `policy/anyway.rs`). A group dissolves (D414, D434) only when every outcome is an enabled case, a run file holds a use, every use is `Ok` with a `pin_tag`, no digest is held, and every use is in a run file. Site groups form per site (D415) in `dissolve.rs` `sites`, only when every group with a use at the site dissolves; each is checked as a literal group and its decision is stored in `GroupPlan.decision`, which step 5 takes (D416). Step 6 is `run/pass/route.rs` `edits`, which sends site groups to `run/pass/site_edit.rs` `route`: the pin is `Use::splice_end` only (D417); the comment is `  # <composed tag>`, validated by the tag grammar and coalesced per line (D418). Routing refuses a per-file target on the line (D432) and an escaped site token (D433), and a refusal of a plan that would replace a held digest is `unresolved` (D431, D438; `run/pass/stale.rs` `held`). Step 7: `site_edit.rs` `guard` runs after `merge::guard` and accepts a site pin only at the representative's `splice_end` offset (D419, D436); the post-check of site pins is in `run/pass/post.rs`. Rows: `run/pass/rows.rs` (D421). The A3 notes are produced in the pass (D422).

### 5.5 Edit sites: where the pin goes

The pin goes to the scalar that holds the reference's **last character**, because every pin
form appends to the end (`@sha256:<d>`) or replaces the end (re-pin, component version):

| Use | Composed parts | Tail leaf → edit site | Written |
|---|---|---|---|
| `image: $GO_IMAGE` | Var(GO_IMAGE)[Literal] | `GO_IMAGE` value | `GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26@sha256:<d>` |
| `image: registry.example.com/teama-docker-dev-local/app:$TAG` | Literal, Var(TAG)[Literal] | `TAG` value | `TAG: "1.2.0@sha256:<d>"` |
| `image: $REG/app:1.2` | Var(REG), Literal | use site | `image: $REG/app:1.2@sha256:<d>` (`REG` untouched) |
| `image: $IMG`, `IMG: "$REG/app:$TAG"` | Var(IMG)[Var(REG), Literal, Var(TAG)] | `TAG` value | `TAG: "1.2.0@sha256:<d>"` |
| `include: - component: $CI_SERVER_FQDN/g/p/name@1.2.0` | Computed, Literal | use site | `…/name@<sha40>  # 1.2.0` |
| `include: {project: $CI_PROJECT_NAMESPACE/shared, ref: v1.2.3}` | Computed, Literal(`/shared`), Computed(`@`), Literal(ref) | `ref` scalar | `ref: <sha40>  # v1.2.3` |
| `image: reg/x:$CI_COMMIT_TAG` | Literal, Var→run-time | — | `skipped ($CI_COMMIT_TAG is set at run time)` |

When a group's composed text is exactly the whole value of its edit site (for example
`image: $GO_IMAGE`), the core plans it with today's `pin_inline_image` on that scalar. The
quoting, `splice_value` and `splice_update` behaviour is then byte-for-byte today's
(VD14). A reference without variables is a group with one literal use, and it goes through
today's per-file path unchanged (VG4).

**Class** (rev. 2, VD33). Each group's edit site has a class, which is the `where` value the
policy design's rule table matches (P §8.2):

- `literal`: the tail leaf is in the use site's own scalar (`via` is empty): `$REG/app:1.2`,
  the component, the `ref` scalar in the table above.
- `variable`: the tail leaf is in a definition D (the innermost of `via`) whose composed value
  is the whole composed reference: `GO_IMAGE` above; also `IMG: "$REG/app:1.2"` read by
  `image: $IMG`, and `B` in `A: $B`, `B: reg/x:1`.
- `variable-part`: D holds only part of the reference: both `TAG` rows above.

Why the class matters: a reader that only uses the environment (§5.6, R9) gets, from a
`variable` definition, a valid reference to the same artifact; from a `variable-part`
definition it gets a version string with a digest appended, which breaks a pushed tag or a
`--build-arg`.

### 5.6 Sharing rules: two references, one definition

**The reader rule** (rev. 3, VD53; *owner*, round 4). This is the one statement of when a
definition D may be written; the rules below implement it, and the README repeats it:

> D is written only if **every read of D is a pull of the same artifact**. A read is any
> `$D` in the project's pipelines, in the files they follow (includes, §6.1) and in the
> downstream pipelines they trigger (§6.3). A pull of a **different** artifact makes D a
> conflict (`unresolved`). **Any other read** (a push target, a `script:`/`args` reader, a
> rule, a definition read outside a pulled reference, a use turned `off`, a forward into a
> pipeline that cannot be read) blocks D (`skipped`). Where the read sits does not matter: a
> downstream `image: app:$APP_VERSION` of the same artifact is a pull like a local one.

Let G be a group with edit site E. If E is a definition D, let Reach(D) be every use whose
`Composed::defs` contains D, plus every occurrence of D. Rules, in order:

1. **Same artifact.** All uses in Reach(D) must compose to the **same artifact**. For images
   that means equal `ImageRef` host, `api_repo`, tag and digest, so `alpine:3.20` and
   `docker.io/library/alpine:3.20` are one artifact. For components it means equal host,
   project, name and version. They must also have D as their tail. Otherwise, one row at D:
   `unresolved ($NAME is used for different artifacts: <ref> (f:l), <ref> (f:l)[, … +n])`.
   Nothing is written to D. Uses whose edit site is elsewhere (for example a use that reads D
   in the middle of a reference and ends in a use-site literal) form their own groups and are
   unaffected (*owner*: "error row for that variable, rest continues").
2. **No other reader.** If an occurrence reaches D: `skipped ($NAME is also used at f:l
   (<what>))`, naming the first occurrence in file order. Exception: if a use in G is
   `explicit` (an `image-paths` entry names its scalar), or an `image-paths` entry names D's
   literal scalar itself (T39c), the user declared the scalar an image and non-image
   occurrences do not block it (VD11). Rule 1 still applies.
   **Definitions that read D** (rev. 2, VD36). A definition E whose value reads `$D` is part
   of the same reference when E has at least one reader and every reader of E is a target
   use; those uses reach D through `Composed::defs`, so rule 1 checks them (S10). Otherwise E
   is an occurrence of D with `<what>` = `$E`: E is read by a non-target (`PUSH_ARGS` read by
   `script:`, S18), or by nothing in the CI files, which means it is read through the
   environment (`$E, read only through the environment`, S19; for example a testcontainers
   `TESTCONTAINERS_HUB_IMAGE_NAME_PREFIX`, Ex8). Occurrences of E are occurrences of D, as
   before.
2b. **Uses that cannot be composed** (rev. 2, VD37). A use whose value is `Err(Failed)` and
   whose `Failed.defs` contains D blocks D: `skipped ($NAME is also used at f:l, which cannot
   be resolved (<reason>))` (S20). Rule 1 does not compare it (it has no artifact).
3. Same artifact and same tail at several places: one group, one decision, one row, every
   use site listed (*owner*: "pinned once").
4. If E is a use-site literal, rule 2 does not apply, because only that use site reads E.
   Rule 1 still applies across the jobs the site is evaluated in (rev. 7, M1: also for the
   site groups of resolve anyway, which are formed per site, §5.4 step 4a). A template
   `image: …/app:$TAG-alpine` that two jobs extend with different `TAG` cannot hold two
   digests: `unresolved (resolves to different artifacts per job: <ref> (job a), <ref>
   (job b))` at the use site.
5. Overlap: groups have distinct edit sites by construction. A splice overlap that is still
   left (a per-file target inside a definition scalar that was not claimed) uses today's rule:
   both `unresolved (internal: overlapping edits)`.
6. **Order of outcomes** (rev. 2, *orchestrator*, VD38; rev. 3). Per group: a group whose
   uses are all `off` → `skipped (pinning off by <rule>)` and nothing else (§5.4 step 3);
   then rule 1 (`unresolved`); only then the skips: the edit site is in a context or followed
   file (§7), a frozen or computed tail, rule 2b, rule 2 (an `off` use of the same group is
   named as `(pinning off by <rule>)`), differing category styles (VD35); last the leak guard
   (VD47), so a guard skip appears only for a group that would otherwise be looked up. A
   conflict is never hidden by a skip (S25). (rev. 6) Between the skips and the leak guard,
   resolve anyway (§5.4 step 4a, §5.9) turns a group whose outcomes are all enabled cases
   into use-site pins; the definition is still not written, so rules 1 and 2 keep their
   meaning for it. (rev. 7, M2) A use skipped only because an include was not read joins a
   group only when case E is enabled for it, so E is never the outcome that blocks; every
   other outcome of that group still counts. Uses already skipped at composition
   (undefined, run-time, unreadable include) form no group.

A definition that is no group's edit site is never checked and never written. A registry
prefix `REG` shared by `$REG/python:3.12` and `$REG/node:20` is fine: both pins go to the
use-site literals.

Why occurrences block: Ex1's `APP_VERSION` feeds a pulled image and a tag that is built and
pushed (`"$APP_VERSION-$CI_COMMIT_TAG"`). A digest in `APP_VERSION` would corrupt the pushed
tag. The core cannot tell a harmless reader from a harmful one, so any reader that is not the
same pulled artifact blocks (VD8). This rule also keeps push targets safe: they are never
targets, and a variable that feeds one is never written.

What the rule cannot see (rev. 2): readers outside the files. `make release`, `./build.sh`,
`docker build --build-arg TAG` or testcontainers read a variable from the job environment
without naming it in the CI files. A definition that reads `$D` and is read by nothing in the
files is treated as such a reader (VD36). A direct env-only read of `TAG` itself is invisible.
The `variable-part` class carries this risk and is on by default (*owner*, round 2b); the README
states the caveat and says to switch `variable-part` off where scripts read partial values from
the environment (§12 R9).

**As built (V1d-1, D361, D362, D378, D379).** Rule 1 lists one entry per distinct `(artifact, tail site)`, two shown, then `, … +n`. Rule 2 candidates are the occurrences of D, dropped uses (`pinning off by <rule>` or `ignored`) and `off` uses, first by `(file, line, span.start)`; rule 2b is the first failed use; rule 4 lists the non-`off` uses by artifact as `<composed ref> (<context>)`. `f:l` is the file display and the 1-based line. Differing styles (D362): `$NAME is pinned in different styles by its uses: <style> (f:l), <style> (f:l)`. Use-site groups (D378): a failed use at the site gives `the reference is also used in <context>, which cannot be resolved (<reason>)` (`Unresolvable`); a dropped or `off` use gives `the reference is also used in <context> (<drop text>)` (`AlsoUsed`). A definition a conditional include overrides is frozen (D379). File-derived text in a reason is clipped to 64 characters (names, contexts) or 200 (other text), ending in `…` (`share::clip`).

### 5.7 `--check`, `--update`, release age, memo

- `--check` / `--dry-run`: the whole pass runs, cross-file edits included, and nothing is
  written. With `--check`, exit 1 if any row is `pinned` or `updated`, as today.
- `--update` is decided on the composed reference by `decide_image`, unchanged. The tag edit
  lands in the tail leaf, the same definition as the digest (§5.2, VD13). An already pinned
  reference is only re-pinned, as today.
- Release age (spec §6.8) is unchanged. The guard sees the composed `ImageRef`, so
  `release age unknown (…)` and `release age: no candidate ≥ Nd` appear on the group row.
- Memo: no new memo. One group means one decision. Two groups with equal artifacts, such as
  `$A` and `$B` both resolving to `alpine:3.20`, share the memoised digest, so a run never
  writes two different digests for one tag.
- **Moved-tag guard** (rev. 7, H1, M4; the M4b-3 moved-tag guard, which turns a pinned
  digest that differs from its tag's current digest into a moved verdict). The verdict sees
  the **composed** reference (`full_ref = ImageRef::canonical(composed)`, e.g.
  `registry.example.com/teama-docker-dev-local/api:2.4.1`), never the text as written
  (`…/api:$SVC_VERSION@sha256:…`): the exact/floating class, the rules' regexes and the
  `docker.io/…` normalisation all apply to the composed form. Where the pin sits decides
  what a changed variable looks like:
  - **Pin at a definition** (`TAG: "1.2.0@sha256:…"`, `GO_IMAGE: …:1.26@sha256:…`): tag
    and digest are in one scalar, so a version bump edits both and the digest is that of a
    new tag; the guard sees a moved tag only if the same text now resolves to another
    digest.
  - **Pin at a use site with the tag in its own text** (`$REG/app:1.2@sha256:…`): the
    same; the tag is in the scalar.
  - **Resolve-anyway pin** (`…/app:$TAG@sha256:…  # 2.4.1`): the tag is in a variable, so
    the pin carries its **recorded tag** in the trailing comment (§5.9, VD65). A bump of
    `TAG` to `2.5.0` changes the composed tag, so the recorded tag (`2.4.1`) differs from
    it: the decision sees the reference as unpinned (the old digest belongs to another
    tag), resolves `2.5.0` and re-pins digest and comment. That is a normal re-pin, not a
    moved verdict, and it never blocks. Equal recorded and composed tag with a new digest
    is the guard's moved verdict, as for any pinned reference. No comment, or one that is
    not a single word: the verdict applies (the safe side); a run with `--accept-moved`
    writes the comment.
  - A change of a registry or repository variable (`$REG`) is not recorded by the comment;
    a use-site pin whose tag is unchanged gets the moved verdict for the other repository's
    digest (`--accept-moved` accepts it).
  The guard's settings are P's: migration P §8.6, defaults P §7.1, layers P §11.6; this
  design adds no setting for them.

**As built (V1e-1d, D620–D639).** A record is one version item, or one tag token per slot separated by commas (D624, D635: the `#` starts the comment or follows two blanks). A comment naming another version of the image than the composed tag is corrected, a current pin with its own digest (`pinned (tag comment <old> corrected to <new>, same digest)`, D620–D622), except where the tag is followed text without case D (D637). Words stay. The line's comment is settled once per line (D625, D636).

**As built (V1d-3, D420, D427, D437).** The recorded tag (`origin.rs` `Use::recorded_tag`, read on the use's own tail, `Use::own_tail`) decides a moved tag against a bump only for an image in the anyway-pin shape (`crates/pin-gitlab-ci/src/lib.rs` `anyway_pin`), compared with `effective_tag()` (`latest`). A differing one-word recorded tag re-pins only when `repo:<recorded>` resolves today to the held digest (`oci/decide.rs` `plan_image_recorded` and `taken_for`; `resolve_use` in `crates/pin-gitlab-ci/src/lib.rs`); otherwise the moved-tag guard decides and no comment is written over the user's word. The residual M-A (a hand-written alias comment re-bumps) is accepted (D427; owner approved 2026-12-09). A context-file use that records a different tag is resolved through the same path and refused as `unresolved` when it would replace a held digest (D437).

### 5.8 YAML tree (`pin_core::yaml`, spec §6.9)

`yaml::scan` stays as it is (discovery parity is untouched). A new
`yaml::tree(text) -> Result<Vec<Doc>, ScanError>` is built from the same parser events and
offset tables. It gives mappings (keys with spans, in order), sequences and scalars
(`ScalarRef`), and adds three things `scan` lacks:

- **collection anchors** (`&x` on a mapping or sequence) and their aliases;
- **merge keys** `<<: *x` / `<<: [*x, *y]` kept as such, resolved by the consumer;
- the **arguments of `!reference [a, b, c]`** (today's `Tagged` subtree is skipped).

Aliased content keeps its original sites (the anchor's bytes), so an edit through an alias
lands at the anchor (VD25).

### 5.9 Resolve anyway (rev. 6, *owner* round 6 A1)

The owner's general pattern: wherever the pass **could** pin a variable but the pin might
break something elsewhere, the skip stays the default, and a setting plus an allow-list regex
turn a pin on for chosen variables. The keys live in `[pin.resolve-anyway]` (P §8.10): per
case an on/off key and a `-match` regex over the whole variable name; defaults `false` and
`""` (`defaults::RESOLVE_ANYWAY`); group and repository layers only (P PD48). The owner's
example: several bundled services that share one version variable.

**Use-site pins are configurable** (rev. 8, *owner* round 7 on L10, VD73). The owner confirmed
the use-site form below as inside round 1's "pin where the value is defined", and the reading
of "components" as case D (a definition in a followed file such as a component template; a
variable never names the component on the `include:` line, §6.6). The owner asked that
use-site pins be configurable. They are, by two settings and nothing else:

- **Resolve-anyway pins** (`…/app:$TAG@sha256:<d>  # 2.4.1`): written only for a case the
  user turned on for the name, per case an on/off key and a whole-name regex, default off
  (the table below). With every key `false` and every regex `""`, the tool writes no such pin
  (a property, §10).
- **Use-site literals** (`image: $REG/app:1.2@sha256:<d>`, VD34; the tail is written in the use
  site, class `literal`): the policy's `where = "literal"` rules (P §8.2), on by default as for
  every literal reference; `style = "off"` gives `skipped (pinning off by <rule>)`.

No new switch (designer's call, VD73): no use-site pin is written that one of these does not
allow. One corner stays (deferred, §17): after a case is turned off, its existing pins are
maintained as use-site literals (below), and a `literal` rule cannot single them out from
plain literal references; a user who wants them gone removes the digest by hand (README).

**What "resolved anyway" writes** (VD65; rev. 7, H1). Never the definition. Each site of the
group in a run file gets its own pin at the end of its own scalar, and the variable text
stays. The pin also carries the composed tag in a trailing comment, the human-readable
part of the pin rule (as a component's `# 1.2.0`), because the tag is no longer in the
scalar:

| Before | After |
|---|---|
| `image: registry.example.com/teama-docker-dev-local/app:$TAG` (`TAG` = `2.4.1`) | `image: registry.example.com/teama-docker-dev-local/app:$TAG@sha256:<a>  # 2.4.1` |
| `- registry.example.com/teama-docker-dev-local/worker:$TAG` (a service, block sequence) | `- registry.example.com/teama-docker-dev-local/worker:$TAG@sha256:<w>  # 2.4.1` |
| `services: […/api:$TAG, …/worker:$TAG]` (flow, one line, one tag) | `services: […/api:$TAG@sha256:<a>, …/worker:$TAG@sha256:<w>]  # 2.4.1` (one coalesced comment) |
| `image: $GO_IMAGE` (`GO_IMAGE` = `…/golang:1.26`) | `image: $GO_IMAGE@sha256:<d>  # 1.26` |
| `image: "${REG}/app:${TAG}"` | `image: "${REG}/app:${TAG}@sha256:<d>"  # 2.4.1` |

The comment is the **composed** tag (`latest` for an untagged reference). It is a part of
the pin: with no safe place for it (a `#` that is not `# <tag>` already follows the token,
a neighbour whose tag is not known, `!comment_ok`; V1e-1d D625: different tags are a list) the site is `skipped (no safe place for
comment)` and no digest is written (§5.4 step 6).

Why GitLab runs what the row says (research §5): GitLab passes `image:` and `services:`
values to the Runner unchanged; the Runner expands them once with Go's `os.Expand`, where a
name after `$` is `[A-Za-z0-9_]+` (or everything up to `}`), so the name ends at `@`, and
`…/app:$TAG@sha256:<a>` with `TAG = 1.2.0` becomes `…/app:1.2.0@sha256:<a>`; with a tag and
a digest, the digest selects the image. A definition holds one text, so a variable used for
two artifacts (S4) cannot carry two digests; each use site can carry its own. Readers keep
their text: every push target, `script:`, `args` and downstream pipeline still reads the
definition, which is unchanged (the post-check's (c), §5.4 step 7, and a property, §10).
Include entries never read YAML variables (§6.6), so a component or project include is never
a case; the cases concern `image` and `services` uses only.

**A later run** (rev. 7, H1) treats the result as an ordinary use-site literal pin: the tail
leaf is `@sha256:<a>` in the use site, class `literal`, rule 4 across jobs, and the
definition is no edit site, so rules 1 and 2 do not look at it. The comment is the pin's
**recorded tag**; comparing it with the composed tag tells a variable bump from a moved
tag (§5.7):

- comment tag = composed tag, digest = the tag's digest: `ok`;
- comment tag ≠ composed tag (the variable was bumped, or a followed definition changed,
  case D): a **normal re-pin**: the new tag's digest and the new comment are written
  (`pinned`, no moved verdict, never a block); `--check` exits 1 until a run does it
  (S62);
- comment tag = composed tag, digest ≠ the tag's digest: the moved-tag guard's verdict
  (P §8.6), as for any pinned reference.

`--update` is not offered, because the tag is not in the tail leaf (VD13). Removing the
setting stops new resolve-anyway pins; existing use-site pins stay maintained as use-site
literals, comment included. **Case E is the exception** (rev. 7, L1): VD5 skips the use
before grouping once its include is unseen again (the setting is off, or the include is
not read), so a digest written under case E stays in the file but is no longer checked or
re-pinned. The README tells users to remove such digests when they turn the setting off.

**The cases** (keys under `pin.resolve-anyway.`; each key defaults to `false`, each regex to
`""`, which matches nothing):

| # | Case (today's outcome) | Scenarios, rows | Key | Regex key | Names matched | What could break; what resolving anyway does |
|---|---|---|---|---|---|---|
| A | one variable, different results: rule 1, `unresolved ($NAME is used for different artifacts: …)`, exit 1; (rev. 7, L4) also VD35's differing styles (`skipped`, naming both): one definition cannot hold two styles, each site is decided by its own rule | S4, S25; rows 16, 57; styles: a step-4 unit test, §10 | `different-artifacts` | `different-artifacts-match` | the definition's name | a digest in the definition would give one artifact another's digest; each run-file use site gets its own digest, the definition is unchanged (S55, row 76) |
| B | other readers: rule 2 `skipped ($NAME is also used at f:l (<what>))`, including a use turned `off` (VD35), a downstream reader and a downstream that is not read (VD52); rule 2b, a use that cannot be composed (VD37) | S5, S18–S20, S35, S37, S38; rows 17, 18, 53–56, 59, 60, 65, 75 | `other-readers` | `other-readers-match` | the definition's name | a digest in the definition would change a pushed tag, a script argument or another image; only the pulls' use sites change, so every reader keeps its text (S56, S57, row 77). Residual: an image that the same pipeline builds and pushes under that tag is pulled at the pinned digest until the next run (R18) |
| C | definition outside the run: `skipped ($X is defined in <f>, which is not in this run's files)` | S12; row 45 | `outside-run` | `outside-run-match` | the definition's name | the user left the file out of the run (D60), so it is never written; the run-file use sites are pinned, the context file stays untouched (S58, row 78) |
| D | definition in a followed file (an include or a component): `skipped ($X is defined in <label>, an external include (read only))` | row 45b | `followed-definition` | `followed-definition-match` | the definition's name | the included project owns the value and may change it; the run-file use sites are pinned; a change upstream is re-pinned by the next run that reads it (`--check` fails until then) (S59, row 79) |
| E | an external include that is not read: VD5 skips every variable use of the pipeline (`could not be read`, rev. 6 `is not read (…)`, `is not followed (follow = false)`, `is not followed in this version`) | S22 (default), S23, S24, S40, S63; rows 43b, 43c, 63, 82 | `unseen-include` | `unseen-include-match` | **every** variable the use reads | the unseen file may read or redefine the names; readers are safe (no definition changes), but a redefinition makes the job pull the pinned digest under a tag that names another version, which no run can see (R18); the use joins its normal group by its tail definition (`Failed.as_seen`) and E is one more outcome of that group, so cases A–D still apply (rev. 7, M2); then it is pinned at its site from the files that were read (S60, row 80) |

A case is enabled for a name when its key is `true` or its regex matches the whole name
(P §8.10). A group is resolved anyway only when **every** outcome step 4 recorded for it is
an enabled case (VD64): S25's `TAG` (different artifacts, defined outside the run) needs
both A and C; with only one, the row names the first outcome that is not enabled (S58). The
step runs after every check it waives and before the leak guard, which it never bypasses
(S59): it reads and sends nothing that the run would not read or send to pin the same
reference without a variable.

**Not cases** (no setting; the skip or error stays; S61):

- rule 4: one use site evaluated to different artifacts per job (one scalar cannot hold two
  digests);
- a value the run cannot know, where a pin could select an image GitLab would not run: frozen
  definitions (a conditional include, a typed scalar, `expand: false` with a `$`, row 21;
  without a `$` the definition is plain text and row 22 resolves it; VD6, VD28),
  `rules:variables` (VD17), `parallel:matrix` (VD18), names set at run time or not defined
  in the files (§6.5), names a child pipeline gets from its parent (VD19), a local include
  that cannot be followed (GitLab itself fails, or uses a run-time value);
- a computed tail (nothing to edit), a composed reference that already holds a digest from a
  definition (a second one cannot be appended), a group with no use site in the run's files
  (nothing to write);
- pinning turned `off` by a rule or by `--no-variables` (the user's choice; VD34);
- the leak guard: it already follows the pattern, with its own allow-list
  (`trusted-registries`) and opt-in (`send-followed-text`), P §11.1.

Rows (§8): each pin is a use-site row with `resolved_anyway: ["<case key>", …]` in JSON
(every case that applied, in the table's order A–E; rev. 7, L6) and the human suffix
`  (resolved anyway: <case keys, comma-separated>; $NAME[, $NAME2 …])`, listing every
variable name that was matched (case E can involve several). A variable resolved this way
gets no A3 note (VD68).

---

**As built (V1d-3, D410–D429, D431–D438).** Settings: `policy/anyway.rs` (`AnywayCase`, `AnywaySettings`; the regex is compiled alone, then anchored `^(?:…)$`, D435), read from the repository layer only (`config/repo.rs` `resolve_anyway`; the group layer is M-G's, plan §L L1). Cases A–C are live; the D and E keys are parsed, shown and validated, and inert until V1e-1 (D410). Each outcome carries its case (`share.rs` `check_cases`, D413). The pieces: step 4a and site groups (§5.4, `run/pass/dissolve.rs`), the edits (`run/pass/site_edit.rs`, `route.rs`), the recorded tag (§5.7), the A3 notes (VD68). The written pin is `…/app:$TAG@sha256:<d>  # <tag>`, at the end of the use scalar. A line comment counts only the uses that consume a record (`Plugin::reads_record`, D431). Every wrong-digest family × route has a binary test in both modes (D425). Deferred to V1e-1: cases D and E, `Failed.as_seen`, S61 (c).

**As built (V1e-1d, D620–D639).** Site pins of one line share one comment: equal tags one item, different tags a list by position (D623–D626, S72–S75); this replaces D439's refusal.

**As built (V1e-1c, D486–D500, D610–D619).** Cases D and E are live. Case D: the context outcome on an external site is case D (`share.rs` `check_cases`, D491); the definition is never written. D612: with D off and A or B on for a name defined in a followed file, the row is row 45b's skip (the first outcome not enabled, VD64, S58), so a conflict that printed `unresolved` (exit 1) prints `skipped` (exit 0). Case E: the plugin sets `Failed.as_seen` only when E's key is on and every broken include is an external one not read, with a clean composition (`finish_seen`, D487, D610); `tail_check` sets `Failed.refused` instead (D486, D611). `run/pass/unseen.rs` lends `as_seen` as `Ok` before `decide::uses` and settles it after `guard::check` (D488); E's names are every variable the use reads (D489); `Outcome::Unseen` is the last outcome, only for a group with a definition (D490, D492). A use that reads no name is lent only under `unseen-include = true` (D615). Step 7 compares a kept lent use by its `as_seen` composition (D614). A restored use keeps its VD5 row (D494, D613); an `ignore` pattern can hide it (D618). Rows list at most three names (`… +n more`). Residuals: N3 (D495, D616), spot N2 (D496), X1 (D497, D619), the tab-retry charge (D498). `<local>` is `no local copy` (D500). Keys off, a run is byte-identical to BA except X1's rows and D498's charge at the shared budget's edge (D617). Deferred: `<local>` failure texts to V1e-2; the multi-tag comment, the yaml tree drop and the compact `Value` to V1e-1d.

## 6. GitLab semantics as modelled (pin-gitlab-ci)

New module `pin_gitlab_ci::pipeline` (files, merge, structure) and `::vars` (scopes,
expansion, predefined). Both are pure.

### 6.1 Pipelines and their files

- **Roots** (rev. 2, VD4; Q5 closed). Let G be the local-include graph over the walked files
  and every repository file reached from them or from `.gitlab-ci.yml` (`include:local`
  edges; `trigger: include: local:` edges are not in G). The roots are:
  `<git root>/.gitlab-ci.yml` when it exists, whether or not it was walked (VD3); each
  `trigger: include: local:` target (a child pipeline); each walked file with no incoming
  edge in G, an **orphan** (component templates, CI libraries, samples; §7). Walked files that
  only include each other, in a cycle no root reaches, get their lowest path as a root. There
  is no key for a custom CI config path (*owner*: `files` already declares CI files, D60).
- **Header.** If the first document has only the key `spec`, the configuration is the second
  document. Otherwise it is the first. Other documents add nothing to the model; per-file
  discovery is unchanged.
- **Local includes.** `include: 'p'`, `include: ['p', …]`, `include: [{local: p}]`, nested
  any depth, with `/`-relative or relative paths against the git root, and globs
  `*`/`**` through `ProjectFiles::glob`. An include path that holds a variable is expanded
  with the include rules (§6.6). If it still does not resolve, it is **unfollowable**.
- **Unreadable include** (rev. 2, VD5). A local file that is missing, unreadable,
  unparseable or has an unresolved path; an external include that cannot be read; an external
  include that is not followed (`follow = false`, VD41; rev. 3: a `remote:` or `template:`
  include, VD51). The pipeline is incomplete, and the unseen file may define or read any
  name, so each variable use of the pipeline is skipped:
  `include <f> cannot be followed (<msg>)` (local), `include <label> could not be read
  (<msg>)` (external), `include <label> is not followed (follow = false)`,
  `include <label> is not followed in this version` (rev. 3). References without variables are
  unaffected, and so (rev. 3, M2) are uses in include entries (a component, a project +
  `ref`): they read only computed `CI_*` values (§6.6), which no include can change. A read
  failure and a not-followed `remote:`/`template:` are `follow` warnings (P §10: shown from
  `default` up, once per include); `follow = false` is a `verbose` note. (rev. 6, *owner*
  A2, VD66) An external include that no allowed source serves, because the remote read it
  would need is off, gives `include <label> is not read (<local>; api-includes =
  false)` (a `sources` URL that is not used adds its own note, below): a `verbose` note,
  not a warning, since it is the default and not a failure. (rev. 8, *owner* O-2 addition,
  VD71) With the switch on but the include's file host not allowed for remote reads (P
  §9.11: the primary GitLab host and global `[hosts]` entries with `remote-reads = true`):
  `include <label> is not read (<local>; remote reads to <host> are not allowed)`, the same
  kind of note (S69); a host a repository names (`gitlab-hosts`, a `sources` URL) is never
  allowed by that alone. (rev. 7, L2) `<local>` names why
  no local source served the include, not always "no local copy": `no local copy` when no
  source (1)–(3) below qualified; otherwise the failure of the first local candidate that
  was passed over, in source order: `local copy <dir> has no <ref>`, `local copy <dir> uses
  reftable`, `local copy <dir> is a SHA-256 repository`, `local copy <dir> lacks an object
  (partial clone)`, `local copy <dir> is owned by another user`. (V1e-2a, D643, D645, D654,
  D697, D700) Also: `local copy <dir> has no file <file> at <ref>`, `… cannot be opened`, `…
  lacks an object` (no promisor configured), `… is not searched (limit of 1 GiB or 60 s for git
  folders per run reached)`; for a `sources` path `<dir>` reads `of sources entry <K> (<layer>
  config)`. `<dir>` is printed as the
  `verbose` note prints it; the same text goes into the note (S42). (rev. 4, V-Q9) The
  not-followed warning reads `include <label> is not followed in this version; variable uses
  of this pipeline are skipped` (`<label>` = `template:<name>` or `remote:<url>`).
- **Conditional include** (`rules:` on a local or external entry): its definitions are frozen
  with `$X is defined in a conditionally included file (<f>)` (VD6). Its readers count.
- **External includes are followed** (rev. 2, *owner* Q1; VD7, VD39–VD46; rev. 3). When
  `follow` is on (P §9.6: on), `project` and `component` includes are read as context and
  merged exactly like local includes (merge order below; anchors stay per file): their
  definitions, jobs, uses and occurrences count. They are never written and never get rows;
  their sites appear only in `uses` and reasons, under a label `<project>[@<ref>]:<file>`
  (VD42). Their own entries are still targets in the file that writes them (component,
  project+ref). Text they contribute to a use is followed text (VD47). What is read:
  - `project: P` (`ref: R` optional, `file: F` a string or a list): F of P at R; without R,
    the default branch (`ref=HEAD` for the API, `refs/remotes/origin/HEAD` locally).
  - `component: H/P/N@V`: `templates/N.yml`, else `templates/N/template.yml`, of P at ref V
    (a tag or SHA). A version the CI/CD catalog resolves (`~latest`, partial `1`, `1.2`;
    today's `is_catalog_managed`) is not a ref: unreadable (VD46, rev. 3).
  - `remote: U` and `template: T` (rev. 3, VD51): **not followed in this version** (§17);
    the include is treated as unreadable with the reason `is not followed in this version`.
    (rev. 4) `template:` is planned through the Templates API (VD51); `remote:` stays
    unfollowed.
  - Inside a followed project or component file, `include:local` names a file of that
    project at the same ref (research §3), fetched the same way.
  - **Sources**, first match wins (VD39, rev. 3; rev. 6, *owner* A2, VD66: (1) as a URL is
    a remote read used only with `api-sources`, (4) only with `api-includes`): (1) a
    `[plugins.gitlab-ci.sources]` entry for P (§9): a URL from any file layer (rev. 6: with
    `api-sources` off it is passed over with the `verbose` note `sources entry <P> (<layer> config) is
    not used (api-sources = false)`, and the next source is tried, S64) (rev. 5, r4 M1: a repository-layer URL only for an
    include or trigger written in this repository's own files (run files, or context files with `external == None`); for an
    address written in a followed file only a global or trusted-group entry applies); a
    local path only from the global or a trusted group config (VD48); (2) a repository of this run whose origin is P on the include's host,
    this repository included; (3) (rev. 3, M1) a git checkout directly below one of the
    project's `group_dirs` (P §9.2: trusted group folders only, none in CI by default) whose
    origin is P on the include's host; (4) the GitLab API on the include's host (rev. 6: only
    with `api-includes`; off → the include is not read, above). That host is
    the server of §6.5 for `project:`, and the reference's host for a component; it must be
    in the resolve set, as for C3. An unknown host makes the include unreadable (`<why>` of
    §6.5) unless a `sources` entry maps P. (rev. 4) Inside a followed file "the include's
    host" is that file's **file host** (below, VD59).
  - **File host** (rev. 4, VD59; review H1). Every followed file has one host: the host its
    naming include was addressed to (a `project:` include in a run file: the §6.5 server;
    in a followed file: that file's file host; a component: its host), replaced by the URL's
    host when a `sources` URL maps the project (for an address written in a followed file,
    only a global or trusted-group URL; rev. 5, r4 M1). (rev. 5, r4 M1; rev. 4 said "a local
    copy does not change it") A file read from a **local copy** has the copy's **origin
    host** as its file host. For a run repository or a `group_dirs` checkout that is the
    include's host anyway (they qualify only then); for a `sources` path it may differ, and
    then the origin host wins, never the include's host, which a repository can choose
    through its own origin and `gitlab-hosts` (VD23, S53). Include and trigger addresses written in a followed
    file (`project:`, nested `include:local`, `trigger: project`) are requested only from
    that file's host, by local copy or API. A nested `component:` whose host is not the
    file host is unreadable: `include <label> could not be read (its host is not the host of
    the file that names it)` (GitLab itself resolves components only on the instance that
    runs the pipeline). So a followed file can make the tool send its addresses only to the
    host it came from (S47).
  - **A local source qualifies** (rev. 3, VD48, VD49) only if it is a git checkout (a `.git`
    entry, as P §5.1) whose parsed origin path is P (and whose origin host is the include's
    host, for (2) and (3)), and it is owned by the current user or root (`symlink_metadata` of
    the directory, of its `.git` and of every git directory behind a `.git` file; D648, as
    built) or is a direct child of a listed `trusted-groups` folder (as git's
    `safe.directory`). (rev. 5) A `sources` path's origin host becomes the file host
    (above). A `sources` path that fails this gives a warning
    (`sources entry <P> (<layer> config): not a checkout of <P>` / `sources entry <P> (<layer> config): owned by another user`; rev. 8.3, R8.3-1: the entry and its layer are named, never the directory) and
    the next source is tried; an automatic candidate that fails is passed over silently,
    except a foreign-owned one (warning, class `trust`).
  - **A local source is read at the include's ref** (rev. 3, VD40, VD50) from its git
    objects: `refs/tags/R`, then `refs/remotes/origin/R`, then `refs/heads/R`, then R as a
    full 40-hex SHA; no `ref` → `refs/remotes/origin/HEAD`. No revspecs (`main~1`). Not
    found, a reftable ref store (`extensions.refStorage`), a SHA-256 repository or a missing
    object (partial clone) → the next source. The working tree is never read (VD57). The
    `verbose` note names the directory, the ref that matched and the commit.
  - **Check upstream** (rev. 4, VD58; *owner* round 5: the local copy is preferred, with a
    setting to check upstream). A ref is **branch-like** when it is absent (the default
    branch) or names no local tag (`refs/tags/R` absent in the copy) and is not a 40-hex
    SHA. With `check-upstream` on (rev. 6, *owner* A2: default off in and outside CI; it may
    be set in the global config, O-1; rev. 4–5: on outside CI), a want
    at a branch-like ref asks the GitLab API on the file host first (rev. 5, r4 M1: for a
    `sources` path, the copy's origin host); on success the API's text is used; on failure
    the local copy is read as before and one `follow` warning says
    `<project>@<ref>: read from the local copy at <commit>; GitLab could not be asked
    (<msg>)`. (rev. 5, r4 L3) When no credential is bound for that host and the answer is
    401, 403 or 404, the same text is a `verbose` note instead (a private project without
    a token cannot be checked; one warning per include on every run would be noise). With
    it off, the local copy is read first (rev. 3 order). Tags and SHAs are
    always read locally first. A `sources` URL and a project with no local copy are
    unaffected (S48, S49). (rev. 6) `check-upstream` is its own switch: it asks only for
    files that have a local copy, `api-includes` only for files that have none, so either
    can be on without the other (P §9.8).
    **As built (V1e-2b, D670–D687).** Branch-like is read off the name the copy found the
    file at (not `refs/tags/…`) and the ref as written (not 40 hex, D671). GitLab is asked
    only if the host is in the resolve set, allowed for remote reads and the project covered
    by `remote-read-paths`; else the copy is read and a `verbose` note says `GitLab was not
    asked (<why>)`, for a run file's include only (D672, D673). Every answer without a text
    falls back; a 3xx, and 401/403/404 without a credential, are a `verbose` note, the rest a
    `follow` warning (D674); a 404 falls back whatever it says is missing (D675). A nested
    include of a checked file is looked for in the same copy and checked itself; a file the
    copy lacks is read only with `api-includes` (D678); of a component's templates only the
    one the copy has is asked (D679). **Departure:** a file over 1 MiB in the copy is not
    asked (D685). A `sources` URL of the user's own config also works on every host that the
    global `[hosts]` allows (D682, amends VD44).
- **Merge order** (research §2, [DOC H]): each include is merged after its own nested
  includes. Later includes win. The root is merged last and wins. Mappings deep-merge key by
  key at any depth; sequences and scalars are replaced. A file included twice: the last wins.
  The merged tree keeps the `Site` of every scalar.
- **As built (V1b, D294–D318; plan `docs/plans/v1b-pipeline-merge.md`).** The merge follows Psych (D299): merge keys are positional, a duplicate key keeps its first position and takes the last value. Includes (D300, D296): a file on the include stack is `include cycle` and the pipeline is incomplete (a cycle's roots always skip their uses); more than 150 include occurrences is `more than 150 includes`; a glob matches as GitLab's source does ([G2]: top-level files match too), drops its includer (for the main `.gitlab-ci.yml` too), and an invalid or oversized pattern matches nothing; a glob with no match is `no file matches`, a deliberate divergence (GitLab includes nothing). Documents (D317): a header is document 0 when it is a map with the key `spec` and the file has at least two documents; the config is then its last piece; a non-header file with several documents is not re-verified (§J). A file reached through `rules:` is conditional, and it freezes its definitions (D302). External includes (`project`, `component`, `remote`, `template`, a URL) make the pipeline incomplete with `is not followed in this version` until V1e-1 (D301). The whole-pipeline gate (D315) applies to `extends` and `!reference` alike (§6.2). Budgets: 10 000 expansion parts or 64 KiB of text (D316); 150 include occurrences; the `!reference` step cap of D318 (§6.2).

### 6.2 Structure

- **Anchors, aliases, merge keys**: per file, resolved by the tree (§5.8). Anchors do not cross
  files (research §1).
- **`extends`** (single or list): after the merge, bases are deep-merged in order and the job
  wins (research §1). `variables: null` in the extending job drops the inherited variables.
  An unknown base, a cycle, or depth > 11 in **any** top-level entry → every variable use **of
  the pipeline** is skipped with `extends: <msg>`. This is the whole-pipeline gate of plan D315
  (owner-approved 2026-11-26): GitLab rejects the whole pipeline for such an error,
  and an unseen entry can hide what a job reads (as VD5 does for includes). It replaces the
  per-job rule of the first draft. The depth is counted per job: `ancestors + hops > 11`, where
  `hops` is the longest chain of `extends` from the entry (plan M2).
- **`!reference [.job, key, …]`**: after `extends`, against the merged tree, nesting ≤ 10.
  The value keeps the referenced scalar's site. An unknown path → `!reference: <path> not
  found`. An error of `!reference` in any entry (an unknown path, a form that is not a flow or
  block sequence, a circular chain, or nesting more than 10) → every variable use **of the
  pipeline** is skipped with its `!reference:` text (plan D315, as above).
- **`default:`** (and top-level `image:`/`services:`, which are deprecated globals): the
  default is effective in every job that lacks the key and does not exclude it with
  `inherit:default`. `default:` cannot hold `variables` (research §1).
- **Jobs** = top-level mappings that are not keywords and not hidden (`.x`). Hidden jobs and
  templates are evaluated where they are used (`extends`, `!reference`, aliases).
- **Use sites effective in no job**, such as a hidden job nobody extends (a library template)
  or a shadowed definition: evaluated once in **their own scope**, which is the global
  variables plus the variables of the mapping the site is in (VD12). Library templates can
  then be pinned.
- **As built (V1b, D304–D307, D315, D316, D318).** `extends` runs after the include merge: bases are deep-merged in order, then the job (D304). `!reference` runs after `extends` and before `default:`, as a walk over the resolved tree (D305, the first-error walk of §F.8). The first error of either gates the whole pipeline (D315): the first `extends` error in top-level key order, else the first `!reference` error; every variable use of the pipeline is then skipped with that text (class `policy`). Walks over the alias-shared tree are memoised by `Rc` pointer, so they stay linear (§K R4 of the plan). `!reference` resolution has a step cap of 100 000 steps per pipeline (D318): past it, each further step is `!reference resolution too large` at once; only steps below a reference count, and the genuine first error is reported when it comes first. The expansion budget (D316) counts every part, `Var` included, and the text bytes. Trigger jobs take no `default:` and no job use (D306, amended).

### 6.3 Scopes and precedence

For each job, the effective map name → binding is built from lowest to highest priority
(research §6, propagation):

1. computed predefined `CI_*` (§6.5);
2. top-level `variables:` after the merge. `inherit:variables: false` drops all of them, and
   a list keeps only the listed names;
3. job `variables:` after `extends`/`!reference` (job wins by key);
4. names set by `workflow:rules:variables` or by any `rules:variables` of the job are
   **conditional**: a use that reads them is skipped (VD17). (V1c, D324, as built: GitLab's
   order, not the first draft's.) `workflow:rules:variables` names rank **between** step 2
   and step 3, so the job's own `variables:` beat them; `rules:variables` of the job rank
   **above** step 5. `inherit:variables` filters the top-level names and the workflow names
   together. Low to high the whole order is: computed (1), top-level (2),
   `workflow:rules:variables`, job `variables:` (3), `parallel:matrix` (5), job
   `rules:variables`. Source: GitLab's variable precedence page ("1. `rules:variables` in
   the job, 2. `variables` in the job, 3. `workflow:rules:variables`, 4. default variables at
   the top level") and `chain/seed.rb` and `seed/build.rb`; the first draft put the workflow
   names above step 3, which skips uses that GitLab resolves from the job's own definition;
5. `parallel:matrix` names: a use that reads one is skipped, because one site would need
   several values (VD18). Their place is above step 3 and below the job's `rules:variables`
   (step 4's order; matrix values deep-merge over the job's variables).

A definition whose value cannot be read as GitLab reads it (a typed plain scalar, VD28; a
null, list or map; `expand: false` with `$`) skips every use that reads it, not only the
uses that would edit it.

- **As built (V1c, D322–D328, D338, D341).** The skip texts and classes (D338): `$X is set by
  rules:variables (f:l)` (unknown-value; the first rule's value position, omitted for a
  non-scalar value; for a `!reference`d rule the referenced file and line); `$GO comes from
  parallel:matrix` (policy); `$X has expand: false and contains $` (policy; without `$` the
  definition is read as one literal leaf); `$X has options: (the value must stay one of them)`
  (frozen); `$X is defined by a block or multi-line scalar` (frozen; decided in `uses_of`, not
  by a `read_binding` arm: D328, recorded deviation); a hash without a string `value:` reads
  `$X has no string value`. `rules:` is read through nested sequences at any depth, because
  GitLab flattens it (D341). Typed plain scalars follow Psych 5.2.2's reading (D327, the table
  frozen from Ruby 3.4.11): a reading that differs gives `unquoted <t> is read by GitLab as
  <r> (quote it)`; a date, time or null gives `unquoted <t> is a YAML <what>, which GitLab
  rejects (quote it)` (GitLab loads with `safe_load` and permits only `Symbol`); a plain
  value with a line break of at most five characters gives `unquoted <t> has a line break;
  GitLab may read it differently (quote it)` (D344). Walks are bounded (D342, D346): every
  token of a composition is charged (D316), and a chain of more than 64 definitions fails
  with `variable expansion too deep: more than 64 nested definitions (at $X)`.

Settings, pipeline, trigger and dotenv variables rank above all of these, and the tool cannot
see them. This is a standing caveat (§12 R2). A YAML definition of a predefined name (for
example `variables: CI_REGISTRY: …`) wins over the computed value, as in GitLab.

Child pipelines (`trigger: include:`): a parent's top-level variables and the trigger job's
variables are forwarded by default (`trigger:forward:yaml_variables`). A trigger job therefore
counts as an occurrence of every variable it forwards, so a parent definition is not written
blindly. In the child root, a name the parent forwards is skipped with `$X is forwarded from
the parent pipeline (not modelled)` (VD19; unchanged in rev. 3, §17; rev. 4, V-Q8: following
child pipelines is planned after V1 as milestone V2a, §15.1).

**Downstream pipelines** (rev. 3, *owner* round 4, VD52). A job with `trigger: project: X`
(a string, or `trigger: {project: X, branch: B, …}`) starts X's pipeline and, unless
`forward: {yaml_variables: false}`, passes the trigger job's effective YAML variables
(top-level and job, after `inherit`) to it, where they rank above X's own YAML variables.
When `follow` is on, the trigger job forwards at least one name and the pipeline has a target
use containing `$` or a variable definition in a run file (VD55; rev. 4, M1), X's root file is
followed like an include: `.gitlab-ci.yml` of X at B when `branch: B` is given, else at the
default branch (rev. 4, L1: with B only B is read; a missing B makes X unreadable, never
its default branch), from the sources of §6.1 on the file host of the file holding the
trigger (VD59; rev. 5, r4 M1: a repository-layer `sources` URL only when that file is this
repository's own; rev. 6, VD66: a `sources` URL only with `api-sources`, the API fallback
only with `api-downstream`; X's own includes follow §6.1, so `api-includes`), label
`X[@B]:.gitlab-ci.yml`, with its own includes. X's pipeline is evaluated as its own pipeline plus one scope above
all of its variables: each forwarded name bound to the trigger job's binding (a `Part::Var`
of the parent's definition).

(rev. 5, r4 M3) Level 1 of X's scopes, the computed predefined values, is **X's own**, as
in GitLab, where X's jobs see X's `CI_PROJECT_*`: project values come from X's path,
server values from X's file host (§6.5's rules with X's path and file host in place of
the origin; a file host outside the resolve set → unknown). X's `CI_REGISTRY_IMAGE` is
known only where VD60's rules compute it for X without the job env or a request: on
`gitlab.com`, `registry.gitlab.com/<X's path, lowercased>` (P §11.2 step 1). Otherwise it
is unknown, `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown
(<reason>))` with `<reason>` = `downstream project X; only this project's path is looked
up`, so a use that needs it fails composition and blocks the definitions it reads (VD37,
the safe side). No projects API request is made for X: a CI run cannot make it
(`CI_JOB_TOKEN`, P §11.2), and VD22 wants local and CI runs to agree. X's path is never a
trusted destination. When X is this project itself, X's values are this project's
(`env.registry_image` included). Then the reader rule (§5.6) applies unchanged:

- a target use in X that reads a forwarded name is a use of the parent's definition: it
  joins the parent's group (same artifact: fine, its site is listed in `uses`; another
  artifact: rule 1); its own literal text is followed text (VD47);
- any other read of a forwarded name in X (`script:`, a push target, a definition read
  outside a pulled reference, a further `trigger:`) is an occurrence (rule 2);
- X's uses that read no forwarded name are X's business: no group, no row here.

Limits (designer's call, VD52): depth 1 (a trigger inside X that forwards a name is an
occurrence, not followed); X's CI file is assumed at `.gitlab-ci.yml` (a custom path is a
project setting the tool cannot see; README); a `$` in `project:` or `branch:` makes X
unreadable. When X cannot be read, is not followed (`follow = false`) or is over the limit
(VD45), the trigger job is an occurrence of each forwarded name as in VD19, with `<what>` =
`forwarded to downstream X, which could not be read` (and a `follow` warning) or `forwarded
to downstream X (follow = false)` (a `verbose` note). (rev. 6, *owner* A2) When X has no
local copy and `api-downstream` is off (the default), `<what>` = `forwarded to downstream X,
which is not read (<local>; api-downstream = false)`, with the `verbose` note
`downstream X is not read (<local>; api-downstream = false)` and no warning (S38);
`<local>` is §6.1's. (rev. 8, VD71) With `api-downstream` on but X's file host not allowed for
remote reads (P §9.11), `<what>` = `forwarded to downstream X, which is not read (<local>;
remote reads to <host> are not allowed)`, with the same kind of note (S69 (c)); (rev. 8.3.1,
VD76, VD75) `project moved` or `invalid project path` in the host reason's place.

**As built (V1d-1, D365, D377, D379).** A trigger job with `forward:yaml_variables` not `false` gives one occurrence per forwarded name at the site of its first string scalar: `forwarded to child pipeline <rel>`; `forwarded to child pipeline <path>, which cannot be read (<cause>)`; `forwarded to downstream <project> (not followed in this version)`. In the child root, every name any triggering job forwards is bound `Unreadable` with `$X is forwarded from the parent pipeline (not modelled)` above the child's own variables (row 44 uses this sentence). A conditional binding keeps the shadowed definition (D377): a job that reads the name reads it whenever the rule does not match. A definition a conditionally included file overrides is frozen project-wide (D379, `$X is overridden by a conditionally included file (<rel>)`).

### 6.4 Expansion syntax per sink

| Sink | Expanded by | Syntax recognised | Undefined | Step-1 handling |
|---|---|---|---|---|
| `image`, `image:name`, `services[]`, `services[].name` | Runner, `os.Expand` (research §5) | `$NAME`, `${NAME}` (`NAME` = `[A-Za-z0-9_]+`) | empty | compose. Undefined → skip (never "empty") |
| `variables:` values | GitLab, recursive (tsort), then Runner | `$NAME`, `${NAME}`, `%NAME%` | kept, then empty | compose recursively. Cycle → skip. `expand: false` → literal |
| `include:` entry strings | GitLab, one pass, predefined + settings only | `$NAME`, `${NAME}`, `%NAME%` | empty | computed `CI_*` only (§6.6) |
| `image-paths` targets (D65) | depends on the consumer | as `image` | — | job scope if inside a job; else global scope (include inputs land in jobs of the component, whose `$[[ inputs ]]` are step 2). Under a `spec:` header: step 2 |
| anything else (`script`, `rules`, `tags`, inputs, …) | various | `$NAME`, `${NAME}`, `%NAME%` | — | **occurrences** only (§5.6) |

Not modelled, so the use is skipped: `${NAME:-x}`, `${NAME#…}` and anything else in `${…}`
that is not a bare name (`unsupported expansion ${…}`); `$$` (`$$ escape (not modelled)`);
`$[[ … ]]` (the text carries the token as written, like `${…}`: `$[[ inputs.x ]]
interpolation (step 2)`; V1c, D329). The same texts serve the include paths (`include <label>
cannot be followed (…)`, §6.6). A `%NAME%` inside an `image` is plain text for
the Runner, so the reference stays `unparseable reference`, as today.

### 6.5 Predefined variables computed offline (VD21–VD23)

One source (rev. 2, *orchestrator*, VD22): every value is **derived**. The CI job env is not
read for them, so a CI run and a local run of the same checkout and configuration agree; a
value a local run cannot compute is unknown in CI too. (Rev. 1 copied allowlisted names from
the job env when `GITLAB_CI=true`; that source is removed.)

Server values come from the entry of the resolve set (`gitlab_hosts`, `host[:port]`) whose
host equals `origin.host`. Without such an entry they come from the primary, but only if
`gitlab_explicit`. Otherwise they are unknown: the tool never assumes `gitlab.com` for a
repository whose remote is elsewhere (VD23). Project values come from `origin.path` only when
`origin.host` matches the chosen server entry. The primary still follows the host chain (D40),
which reads `CI_SERVER_HOST` as it does for every GitLab call today; a local run on a
self-managed instance needs the host configured, as C3 and C4 already do (README). A clone
whose origin is a mirror on another host gets unknown project values (safe: those uses are
skipped).

| Name | Derived value | Needs |
|---|---|---|
| `CI_SERVER_HOST` | host | server |
| `CI_SERVER_PORT` | port, else `443` | server |
| `CI_SERVER_PROTOCOL` | `https` | server |
| `CI_SERVER_URL` | `https://host` + `:port` if ≠ 443 | server |
| `CI_SERVER_FQDN` | `host` + `:port` if ≠ 443 (research §7 fact 9; no relative root offline, D48) | server |
| `CI_API_V4_URL` | `CI_SERVER_URL/api/v4` | server |
| `CI_DEPENDENCY_PROXY_SERVER` | `host:port` (port always, 443 default) | server |
| `CI_TEMPLATE_REGISTRY_HOST` | `registry.gitlab.com` | — |
| `CI_PROJECT_PATH` | `path` | project |
| `CI_PROJECT_NAME` | last segment | project |
| `CI_PROJECT_NAMESPACE` | path without last segment | project |
| `CI_PROJECT_ROOT_NAMESPACE` | first segment | project |
| `CI_PROJECT_PATH_SLUG` | lowercase, non-`[0-9a-z]` → `-`, trimmed `-`, ≤ 63 bytes | project |
| `CI_PROJECT_URL` | `CI_SERVER_URL/path` | both |
| `CI_DEPENDENCY_PROXY_GROUP_IMAGE_PREFIX` | `host:port/<root ns lowercase>/dependency_proxy/containers` | both |
| `CI_DEPENDENCY_PROXY_DIRECT_GROUP_IMAGE_PREFIX` | `host:port/<namespace lowercase>/dependency_proxy/containers` | both |
| `CI_REGISTRY` | `registry.gitlab.com` iff host is `gitlab.com`; self-managed: unknown, in CI too (VD21); (rev. 8, VD72) the `host[:port]` part of `CI_REGISTRY_IMAGE` below wherever that is known (the global `registry` key, a CI job's value, or the projects API), else unknown (`self-managed registry host`) | server; (rev. 8) own registry path |
| `CI_REGISTRY_IMAGE` | (rev. 4, VD60) the derived own registry path of P §11.2 (`env.registry_image`): `registry.gitlab.com/<path lowercase>` on gitlab.com; self-managed: the projects API's `container_registry_image_prefix`, asked only on the primary host or a host bound in the global `[hosts]` (rev. 8.1, review r8 L3: an entry with `token-env` or `registry`; `remote-reads = true` alone does not bind, P §11.2 step 3), and (rev. 6, VD67) only with `own-path-api` on (default off: unknown in a local run; rev. 8: and only to a host allowed for remote reads, P §9.11); in GitLab CI the job's `CI_REGISTRY_IMAGE` when `CI_PROJECT_PATH`/`CI_SERVER_HOST` match the origin; (rev. 8, *owner* O-2, VD72) offline from the global `[hosts."<origin host>"] registry = "<host[:port]>"`: `<registry>/<path lowercase>` (P §11.2 step 2b). (rev. 5, r4 M3) In a downstream pipeline's files: X's own, known only on gitlab.com (§6.3; rev. 8: or from the `registry` key of X's host, offline) | own registry path |
| `CI_DEFAULT_BRANCH` | unknown, in CI too (a project setting; not `origin/HEAD`, VD21) | — |

No process env name is read by the project pass (rev. 2): `GITLAB_CI`, `CI_PROJECT_DIR`, the
names in the table, and every secret (`CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, …) play no part
in the model. `CI_JOB_TOKEN` is still used for GitLab calls under D37, as today. (rev. 3) The
policy design reads `CI_REGISTRY_IMAGE` for one purpose only, the derived own registry path
(P §11.2, PD36). (rev. 4, *owner* round 5, VD60; reverses rev. 3, which kept it out) That
path is also the value of `$CI_REGISTRY_IMAGE`: the caller computes it through `Ctx` and
passes it in `env.registry_image` (§5.4 step 2b); the pass itself still reads no env. A CI
run and a local run agree whenever the job's value and the API's answer agree, which they
do for the same project (VD22's CI-twin property, with this one input exception). (rev. 5,
r4 M3) Every value in the table is derived for the pipeline being evaluated: a followed
downstream pipeline X gets X's own values (§6.3), never this project's.

Any other predefined name (`CI_COMMIT_*`, `CI_PIPELINE_*`, `CI_JOB_*`, `CI_MERGE_REQUEST_*`,
`CI_ENVIRONMENT_*`, …), or a `CI_`/`GITLAB_` name not in the table → `$X is set at run time`.
A name in the table that is not known here → `$X cannot be computed here (<why>)`, where
`<why>` ∈ {`no origin remote`, `origin is not on <host>`, `GitLab host not configured`,
`self-managed registry host`, `a project setting`, (rev. 4, VD60) `own registry path unknown
(<reason>)`}, `<reason>` = P §11.2's reason (for example `<host> is not the primary GitLab
host or bound in the global [hosts]`; rev. 6: `own-path-api = false`; rev. 8: `remote reads to
<host> are not allowed`).

**Local only** (rev. 6, *owner* A2, VD67). With every remote read off, the values that need
GitLab are known only where the run itself can derive them. `$CI_REGISTRY_IMAGE`: on
`gitlab.com` derived offline (`registry.gitlab.com/<path>`); in GitLab CI the job's value
(no request); in a local run on a self-managed host unknown, `$CI_REGISTRY_IMAGE cannot be
computed here (own registry path unknown (own-path-api = false))`, so a use that reads it is
skipped at the use site and blocks the definitions it reads (VD37), with one `verbose` note
per run (P PD50) and no `trust` warning (S65). The git origin gives the project path, but
not the registry host of a self-managed instance (it may be `registry.<host>`,
`<host>:5050` or anything the admin chose; `CI_REGISTRY` stays unknown, VD21), so the origin
alone does not fill the gap. Remedies: `--own-path-api` (or the key or env, P §9.9), a run
in CI, or (rev. 8, *owner* O-2 = yes, reopening Q3) the user's statement of the registry host
in the global config, `[hosts."gitlab.example.com"] registry = "registry.example.com:5050"`
(P §11.2 step 2b, PD59; never from a group or repository file, no public registry): then the
path and `$CI_REGISTRY` are known offline, with no request (VD72, S67). The derived own path is also the default
trusted destination (P §11.2), so the leak guard is stricter in such a local run; that is the
safe direction. Other values in the table need no request and are unchanged.

- **As built (V1c, D319–D323, D339; plan §F.3).** The table is the `predefined` unit
  (`pin_gitlab_ci::predefined`): `Facts { origin, gitlab_primary, gitlab_explicit,
  gitlab_hosts, registry_image }`, named after §5.3's `ProjectEnv` fields (V1d maps one to the
  other), and `computed(&Facts) -> Computed`, a pure function with no env input. The server
  entry is the `gitlab_hosts` entry whose host equals the origin host (an entry with an
  explicit port beats a bare host, then config order, D339), else the primary only when
  explicit. `CI_REGISTRY` is unknown whenever the server is unknown, even when
  `registry_image` is known (the safe side; final review N4). `CI_PROJECT_PATH`,
  `CI_PROJECT_NAME` and `CI_PROJECT_URL` take the origin path's case; GitLab uses the
  canonical `full_path` (plan §J). `Computed::with_run_time` turns on the run-time fallback
  (`$X is set at run time` for any `CI_*`/`GITLAB_*` name not in the table; D321). The
  pre-scan of step 2b is the pure function `pin_core::files::names_registry_vars`, whole
  names only (VD72, L6; D320); V1c calls it from nowhere, V1d does.

### 6.6 Include entries (*owner*; research §3; propagation)

- Every string of an include entry (`local`, `project`, `ref`, `file`, `component`,
  `remote`, `template`) is expanded with the **computed predefined values only**. CI-file
  variables never apply. `inputs:` and `rules:` are not expanded.
- `$X` defined in `variables:` → `$X in include: (CI-file variables do not apply here;
  GitLab reads it as empty)`. `$X` undefined and not predefined → `$X in include: (a settings
  or trigger variable)`. Both are skipped.
- `component: <host>/<path>/<name>@<version>`: the host may be computed (`$CI_SERVER_FQDN`,
  `$CI_SERVER_HOST`). The version must be literal at the use site. Policy is today's C3
  (`resolve_component`: host gate, catalog-managed skip, SHA → `ok`). The new text keeps the
  written prefix: the version range is replaced by the SHA, and the comment is the old version
  (VD26). G1 builds C3b with literal hosts only (*owner*, Q6) and reports a `$`-host component
  (`$CI_SERVER_FQDN`, `$CI_SERVER_HOST`, `${CI_SERVER_FQDN}`), in both forms (the root
  `component:` key and the `include: - component:` item), as `skipped (templated host)` with no
  client and no request (G1's D73). (rev. 4) V1c replaces that skip in both forms: the host is
  computed as below and the component resolves like a literal one (S8); when the server value
  is unknown, the row is `skipped ($CI_SERVER_FQDN cannot be computed here (<why>))` (§6.5). `$CI_SERVER_FQDN` and `$CI_SERVER_HOST` take the server value of §6.5 (VD23), not
  "the configured GitLab host" as the spec's C3b row says; that row is amended (§16).
  `CI_SERVER_FQDN` has no relative URL root here (D48), so on an instance with one, the
  composed reference names the wrong path and resolving it fails (coverage gap, §10).
- `{project, ref}` (C4): `project` may be computed. `ref` must be literal. The composed text
  is `{project}@{ref}` over two scalars (§5.5), and the edit lands in `ref`.
- Include entries inside followed files (rev. 2): nested local, project and component includes
  inherit the consumer's context (research §3), which is the same computed set here.
  (`remote`/`template` are not followed in this version, VD51.) (rev. 4, VD59) Their
  addresses are sent only to the followed file's host; a nested `component:` naming another
  host is unreadable (§6.1, S47).
- **As built (V1c, D329, D332–D335, D345).** Entry uses are built only for entries that contain
  `$` (literal entries stay with G1 until V1d), by an own reader over each merged file's
  config document: the root `component:` and `include:` items' `component:` (composed in the
  include sink: `%NAME%` lexed, the empty scope, computed values only, CI-file names give the
  row-38 text, other missing names the settings text), and a `project:` plus `ref:` pair
  (`{project}@{ref}`, with `@` a computed leaf, so the edit lands in `ref`; a missing or empty
  `ref:` gives no use). The context is `key include` (or `key component` for the root form);
  the use is gated by nothing but `Computed` (D301 gates the pipeline's other uses, not
  these). A map-form `local:` with `*` and `$` is globbed literally, before the variables are
  expanded, as GitLab's mapper does (D335, D345); the string form expands first. `$$` in an
  include path reads `include <label> cannot be followed ($$ escape (not modelled))`: GitLab's
  include expansion has no `$$` escape, so the reason names the wrong mechanism; the entry is
  skipped either way (residual, V1g).

### 6.7 Occurrences

Every string scalar of the merged model, in every job and at top level, is scanned for
`$NAME`/`${NAME}`/`%NAME%`. The scan includes keys under `variables:`, `script`, `rules`,
`trigger`, `inputs` of include entries (unless an `image-paths` entry declares them targets),
`services[].variables` and `environment`. Each occurrence is bound through the scope it sits
in (job, global or include) and expanded transitively through definition values. Every
definition reached gets an `Occurrence`. Target uses are not occurrences. A child-pipeline
trigger job, and (rev. 3) a downstream trigger job whose pipeline is not read, gets one
occurrence per forwarded variable (§6.3); a followed downstream pipeline contributes its own
reads instead (VD52). The merged model includes followed files
(rev. 2), so a component's `script: echo $TAG` is an occurrence of the consumer's `TAG`. A
definition whose value reads `$D` is an occurrence of D or part of the same reference by
VD36 (§5.6 rule 2).

**As built (V1d-1, D363–D366, D377, D379).** Scan scope: every non-hidden job's string scalars except the target positions, its `variables:` map and `extends`; the values of `rules[].variables`, `parallel.matrix` and `services[].variables` as scalars in the job scope; the `default:` subtree and the legacy keys `before_script`, `after_script`, `cache` bound in every job that inherits them; `include: inputs:` in the global scope and every job scope; other top-level keys in the global scope. `<what>` is the job key, `default`, the top-level key or `include inputs`. A scalar at a definition's value site (an alias or `!reference` of it) is an occurrence of that definition (D363). Definition values are handled by the VD36 closure over all pipelines (D364). Bounds (D366): `MAX_OCC_STEPS = 2_000_000` steps per project; at the limit every definition gets `the occurrence scan stopped at its limit`. The project budget is `MAX_UNITS = 2_500_000` units (byte-aware); past it every use fails with `the project model exceeds its limit`. A conditional binding keeps the shadowed definition in the fallback (D377): a job reads it when the rule does not match, so the fallback is read transitively and blocks under rule 2b. A value a conditional include replaces is read as an occurrence (`overridden by <rel>`, D379).

### 6.8 Case table

R = resolved (pinned/ok/updated as decided); S = skipped (reason); E = `unresolved` error row.

| # | Case | Example | Result |
|---|---|---|---|
| 1 | top-level definition, job use | `GO_IMAGE` + `image: $GO_IMAGE` (Ex6) | R at definition |
| 2 | already pinned in a variable | `E2E_IMAGE: …@sha256:<d>` (Ex5) | R `ok` (or re-pin when the digest moved) |
| 3 | job variable shadows top-level | `TAG` global and in job `b` | R: job `b` → its own `TAG`; other jobs → global |
| 4 | definition in a local include, use in root (or the reverse) | `.gitlab/ci/vars.yml` | R at the include's definition (if in run, §7) |
| 5 | same name in two includes / include and root | `X` in `a.yml` and `.gitlab-ci.yml` | R at the winning definition only (root last, later include wins) |
| 6 | `extends` chain | `.base: variables: {IMG: …}`, `job: extends: .base` | R at `.base`'s definition |
| 7 | `variables: null` in extending job | — | base variables dropped → S (undefined) or R via global |
| 8 | `!reference [.vars, variables, IMG]` | — | R at `.vars`'s `IMG` scalar |
| 9 | anchor/alias/merge key | `.defaults: &d {variables: {IMG: …}}`, `<<: *d` | R at the anchor's scalar |
| 10 | `default: image: $IMG` | — | per job that inherits it; R |
| 11 | chain | `IMG: "$REG/app:$TAG"` | R at `TAG` (tail) |
| 12 | chain ends in use-site literal | `image: $REG/app:1.2` | R at use site |
| 13 | tail is computed | `image: $CI_REGISTRY_IMAGE` (tagless) | S `the reference ends in $CI_REGISTRY_IMAGE (computed; nothing to edit)` |
| 14 | run-time predefined | `…:$APP_VERSION-$CI_COMMIT_TAG` (Ex1 shape) | S `$CI_COMMIT_TAG is set at run time` |
| 15 | undefined (settings/group/instance/dotenv) | `$DEV_MODEL_VERSION_IMAGE` (Ex4) | S `$X is not defined in the CI files (a settings, group, instance or run-time variable)` |
| 16 | one variable, two artifacts | `TAG` in `app:$TAG`, `worker:$TAG` | E at `TAG` (rev. 6: case A, row 76) |
| 17 | variable also read elsewhere | `APP_VERSION` in image + push tag (Ex1) | S `$APP_VERSION is also used at f:l (…)` (rev. 6: case B, row 77) |
| 18 | variable also used as a disabled kind / ignored ref | — | S (also used …) |
| 19 | same artifact, many uses | `$GO_IMAGE` in 5 jobs | R once, 5 `uses` |
| 20 | cycle | `A: $B`, `B: $A` | S `variable cycle: $A -> $B -> $A` |
| 21 | `expand: false`, value has `$` | `{value: "x$Y", expand: false}` | S `$X has expand: false and contains $` |
| 22 | `expand: false`, value literal | — | R (hash-form `value:` scalar is the site) |
| 23 | hash form with `options:` | `PROMOTE_TO` (Ex3) | S `$X has options: (the value must stay one of them)` (frozen) |
| 24 | `parallel:matrix` variable | `matrix: [{GO: ["1.25","1.26"]}]` | S `$GO comes from parallel:matrix` for every use that reads it (job names and `needs:parallel:matrix` repeat the values) |
| 25 | `rules:variables` / `workflow:rules:variables` | `PUSH_ARGS` under `rules:` (Ex6) | S `$X is set by rules:variables (f:l)` |
| 26 | `inherit:variables: false` / list | — | globals filtered; R/S accordingly |
| 27 | job `variables: {}` | — | S `job <j> has variables: {} (GitLab's docs and source disagree)` (VD27) |
| 28 | unknown `extends` / cycle / > 11 | — | S `extends: …` |
| 29 | unknown `!reference` | — | S `!reference: <path> not found` |
| 30 | `${X:-y}`, `${X#…}` | — | S `unsupported expansion ${X:-y}` |
| 31 | `$$` | — | S `$$ escape (not modelled)` |
| 32 | `$[[ inputs.x ]]` | this repo's `.gitlab-ci.yml` | S `$[[ inputs.x ]] interpolation (step 2)` (V1c, D329: the token as written, like row 30) |
| 33 | typed plain scalar | `GO_VERSION: 1.20` (GitLab reads `1.2`) | S `unquoted 1.20 is read by GitLab as 1.2 (quote it)` for every use that reads it (VD28). (V1c, D327) A date, time or null reading: S `unquoted <t> is a YAML <what>, which GitLab rejects (quote it)`; (D344) a line break in at most five characters: S `unquoted <t> has a line break; GitLab may read it differently (quote it)` |
| 34 | block / multi-line definition | `IMG: >-` | S `$X is defined by a block or multi-line scalar` (frozen) |
| 35 | null / list / map value | `IMG:` | S `$X has no string value` (every use that reads it) |
| 35b | one use site, several jobs, different artifacts at a use-site edit site | `.tpl: image: …/app:$TAG-alpine` | E at the use site (rule 4) |
| 36 | definition scalar has escapes | `"a\u0041"` | S `edit site has escapes` (V1c, D331: the tail check's use-level skip, before any splice; `origin.rs`'s `NOT_VERBATIM` stays an internal guard) |
| 37 | include component, computed host | S8 | R at use site, variable text kept (rev. 4: replaces G1's `skipped (templated host)`, root and include forms) |
| 38 | include component `@$VAR` (YAML-defined) | S9 | S `$VAR in include: (CI-file variables do not apply here; GitLab reads it as empty)` |
| 39 | include `{project: $CI_PROJECT_NAMESPACE/x, ref: v1}` | — | R at `ref` |
| 40 | include path with a variable | `local: $CI_PROJECT_NAME.yml` | followed if computed; else unfollowable (S for the pipeline's variable uses) |
| 41 | unfollowable local include | missing file | S `include <f> cannot be followed (…)` (all variable uses of the pipeline) |
| 42 | conditional local include | `rules:` on entry | its definitions frozen (S) |
| 43 | external include defines or reads the same name | component with `variables: X`, or `script: … $X` | followed (rev. 2): its definitions merge in GitLab's order, its readers block (rule 2); its definitions are never edit sites (45b) |
| 43b | external include cannot be read | 404, no credentials, unknown host, `~latest` | S `include <label> could not be read (<msg>)` for every variable use of the pipeline; one warning (rev. 6: needs `api-includes`; by default row 82; case E, row 80) |
| 43c | `follow = false` | any external include | S `include <label> is not followed (follow = false)` for every variable use of the pipeline; a `verbose` note (rev. 6: case E, row 80) |
| 44 | trigger forwards top-level variable to child | `trigger: include: local: child.yml` | parent definition: S (also used … forwarded); child use: S `forwarded from the parent pipeline` |
| 45 | definition in a context file | §7 | S `$X is defined in <f>, which is not in this run's files` (after rule 1, VD38; rev. 6: case C, row 78) |
| 45b | definition in a followed file | `image: …/app:$TAG`, `TAG` defined in a component | S `$X is defined in <label>, an external include (read only)` at the use site (rev. 6: case D, row 79) |
| 46 | use in an orphan file, defined there | component template with own `variables:` | R in file scope; consumers in other projects are not searched (§7) |
| 47 | use in an orphan file, undefined | — | S `$X is not defined in <f> or its includes (no file in this repository includes <f>)` |
| 48 | `image-paths` under `include.*.inputs.*` with `$X` | — | composed in global scope; R/S as above |
| 49 | `image-paths` on a definition scalar | `variables.TOOLS_IMAGE` | explicit use; rule 2 waived (VD11) |
| 50 | tag spans parts under `--update` | `app:$V-alpine` | pinned, not updated (VD13) |
| 51 | a pushed reference | `PUSH_ARGS: "--destination …"`, `target_repo` input | never a target; any variable it reads is blocked by rule 2 |
| 52 | definition reading `$D`, read only by target uses | `IMG: "$REG/app:$TAG"`, `image: $IMG` | R at `TAG` (`variable-part`; VD36) |
| 53 | definition reading `$D`, read by a non-target | `PUSH_ARGS: "--destination …:$TAG"`, `script: … $PUSH_ARGS` | S at `TAG`: `$TAG is also used at f:l ($PUSH_ARGS)` |
| 54 | definition reading `$D`, read by nothing in the files | `TC_IMAGE: "…/app:$TAG"` (testcontainers) | S at `TAG`: `… ($TC_IMAGE, read only through the environment)` |
| 55 | a use that cannot be composed reads `$D` | `…:$V-$CI_COMMIT_TAG` beside `…:$V` | S at `V`: `…, which cannot be resolved (…)` (VD37) |
| 56 | category rule `off` for a use | `where = variable-part` → `off` | the use is a reader (VD35); its definitions S, text per the policy design |
| 57 | conflict and context/frozen at once | `TAG` in a context file, two artifacts | E (VD38) |
| 58 | (rev. 3) downstream pull of the same artifact | S36 | R at the parent's definition; the downstream site in `uses` (VD52, VD53) |
| 59 | downstream non-pull read | S37 | S `$X is also used at <label>:l (script)` |
| 60 | downstream not readable / not followed | S38 | S `… (forwarded to downstream X, which could not be read)` / `… (forwarded to downstream X (follow = false))` (rev. 6: row 84 for `api-downstream` off; case B, row 77) |
| 61 | every use holds followed text, destination not trusted | S28 | S `text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway)` (VD47; rev. 4, V-Q11); `<host>` → `a host named in <label>` when the host is followed text, and the reference is printed as written (VD62) |
| 62 | same, destination trusted, or `send-followed-text` on | S29, S30 | R; with the opt-in, one `trust` warning per run (rev. 4, L5: whenever the opt-in is on) |
| 63 | `remote:` / `template:` include | S40 | S `include <label> is not followed in this version` for every variable use of the pipeline (VD51; rev. 6: case E, row 80) |
| 64 | include-entry use in a pipeline with an unreadable include | S34 | R as without the include (VD5, rev. 3) |
| 65 | group with an `off` use and other uses | S35 | S `$X is also used at f:l (pinning off by <rule>)` (VD35) |
| 66 | group whose uses are all `off` | S16, S17 | S `pinning off by <rule>` at the edit site (VD35) |
| 67 | (rev. 4) use-site literal after `$CI_REGISTRY_IMAGE` | `image: $CI_REGISTRY_IMAGE/app:1.2` (self-managed) | R at the use site when the own registry path is known (VD60); else S `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (<reason>))` (rev. 6: in a local run only with `own-path-api`, row 85) |
| 68 | (rev. 4) a followed shared template reads the consumer's variable; no `$` target use here | S44 | the include is fetched (VD55 rev. 4; rev. 6: over the API only with `api-includes`); R or S per the reader rule |
| 69 | (rev. 4) downstream-only pull; no `$` target use here | S45 | downstream fetched (VD55 rev. 4); R at the parent's definition |
| 70 | (rev. 4) nested `component:` in a followed file names another host | S47 | that include unreadable; S for the pipeline's variable uses (VD59) |
| 71 | (rev. 4) destination only in `pin.own`, every use holds followed text | S52 | S leak guard as row 61 (`pin.own` is not trust, P PD45) |
| 72 | (rev. 4) definition pinned in a file reached only from an orphan root | S51 | R; summary note line (VD61) |
| 73 | (rev. 5, r4 M1 a) repository-layer `sources` URL for a project named only inside a followed file | S47 variant (a) | the entry is not applied; the nested want goes to the file host (or a global/trusted-group entry); R or S as without the entry (VD59) |
| 74 | (rev. 5, r4 M1 b) file read from a `sources` path whose origin host differs from the include's host | S53 | file host = the checkout's origin host; nested addresses and the `check-upstream` request go there only (VD59) |
| 75 | (rev. 5, r4 M3) downstream use of a project-scoped predefined value | S54: `$CI_REGISTRY_IMAGE/app:$APP_VERSION` in A and in X | X's own value: self-managed → unknown, S at A's definition (`…, which cannot be resolved (…)`); gitlab.com → X's path, E (different artifacts); never A's value |
| 76 | (rev. 6, A1) case A enabled for the name | S55 | R at each run-file use site (`…:$NAME@sha256:<d>`); the definition unchanged; `resolved_anyway: ["different-artifacts"]`; the comment `# <tag>` (§5.9) |
| 77 | (rev. 6) case B enabled | S56, S57 | R at each run-file pull site; the definition and every reader unchanged |
| 78 | (rev. 6) case C enabled | S58 | R at each run-file use site; the context file unchanged |
| 79 | (rev. 6) case D enabled | S59 | R at each run-file use site, after the leak guard (S if the destination is not trusted) |
| 80 | (rev. 6) case E enabled for every name the use reads | S60 | the use joins its group by its `as_seen` tail definition; E is one more outcome, A–D still apply (rev. 7, M2); then R at the use site from the files that were read; otherwise S as rows 43b, 43c, 63, 82 |
| 81 | (rev. 6) not a case: rule 4, frozen/conditional/matrix value, digest already in a definition, no run-file use site | S61 | the row as without the setting (§5.9) |
| 82 | (rev. 6, A2) external include no local source serves, `api-includes` off (default) | S22 default, S42 default, S63 | S `include <label> is not read (<local>; api-includes = false)` (rev. 7, L2: `<local>` = `no local copy` or the local failure, §6.1) for every variable use of the pipeline; a `verbose` note, no warning, no request (VD66) |
| 83 | (rev. 6) `sources` URL entry, `api-sources` off (default) | S64 | the entry is passed over (`verbose` note); the next source; R or S as that source gives |
| 84 | (rev. 6) downstream no local source serves, `api-downstream` off (default) | S38 default | S `$X is also used at f:l (forwarded to downstream X, which is not read (<local>; api-downstream = false))`; a `verbose` note |
| 85 | (rev. 6) `$CI_REGISTRY_IMAGE` in a local run on a self-managed host, `own-path-api` off (default) | S65 | S `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false))` (VD67) |
| 86 | (rev. 6, A3) any variable found but not resolved, at `verbose` | S66 | one note `{file}:{line}: ${NAME} not resolved ({reason})` per (site, name, reason) (rev. 7, L7); rows unchanged (VD68) |
| 87 | (rev. 7, H1) a resolve-anyway pin after the variable's tag was bumped (or a followed definition changed) | S62 | R: recorded tag ≠ composed tag → a normal re-pin of digest and comment, never a moved verdict; same tag and another digest → the moved-tag guard's verdict (§5.7) |
| 88 | (rev. 7, M1) a template, anchor or `!reference` site shared by several jobs, a dissolved group | S61 (e), (f) | one site group, one edit; rule 4 across jobs (R once, or E `resolves to different artifacts per job`) |
| 89 | (rev. 8, *owner* O-2) `$CI_REGISTRY_IMAGE` in a local run on a self-managed host whose global `[hosts]` entry has `registry`, `own-path-api` off | S67 | R: `<registry>/<origin path lowercase>`, offline, no projects API request (VD72) |
| 90 | (rev. 8) `$CI_REGISTRY` on a self-managed host | S67, S67 (a) | R: the `host[:port]` part of the derived own path when it is known; else S `$CI_REGISTRY cannot be computed here (self-managed registry host)` (VD72) |
| 91 | (rev. 8, *owner* O-2 addition; rev. 8.3: also a primary on a shared SaaS host with no `remote-reads = true`, and a project path outside the host's `remote-read-paths`) a remote read whose switch is on but whose host is not allowed for remote reads (P §9.11) | S69, S70 | as the switch off, with the host named: S `include <label> is not read (<local>; remote reads to <host> are not allowed)`; a `sources` URL passed over; `forwarded to downstream X, which is not read (<local>; remote reads to <host> are not allowed)`; `check-upstream`: local copy first; a `verbose` note, no request (VD71); (rev. 8.3.1) the same with `project moved` for a 3xx answer (VD76) and `invalid project path` (VD75) in the host reason's place |
| 92 | (rev. 8, *owner* O-3) a remote-read switch only the repository file turns on, not applied by the gate (`deny`, a declined prompt, `ask`/`ask-once` without a terminal) | S68 | rows 82–85 (the switch off), plus the gate's note or `trust` warning (P §9.10); applied: as the switch on (VD71) |
| 93 | (V1e-1d, D620) a comment naming another version than the composed tag | S71 | corrected with the same digest; a word stays; a followed tag is written only with case D |
| 94 | (V1e-1d, D623–D626) different tags on one line | S72, S75 | one list by position; `skipped (no safe place for comment)` beside a note or an unknown tag |
| 95 | (V1e-1d, D625, D627) one of the listed tags is bumped | S73, S74 | only its item changes; unit dropped together (`stale pin … kept`) |

---

## 7. File-set questions

| Question | Answer |
|---|---|
| A file a pipeline includes is **outside the walked set** (globs, explicit paths, a run from a subdirectory, D60-style `files`) | It is read as a **context file** (`ProjectFile.in_run = false`): its definitions, jobs and uses count, but it is never written and none of its per-file targets is reported. A group whose edit site is in a context file → `skipped ($X is defined in <f>, which is not in this run's files)` at the first use site in the run (VD2: respects the user's file selection; D60 keeps `ci/.gitlab-ci.yml` unpinned on purpose). |
| `.gitlab-ci.yml` is not walked (run from a subdirectory, D62) | Read as context to learn the scopes (VD3). |
| A file is **walked but no file includes it** (component templates, a CI library included by other projects, samples) | It is an orphan root (§6.1): its own top-level and job variables plus its includes (VD4). Reasons say so. Its definitions stay pinnable (rev. 2; *owner* did not object): readers this project can see block as anywhere; a consumer that sets the same variable wins over the template's value (component and include variables merge under the consumer's, propagation), and a wrong digest fails the pull loudly; a consumer that reads a partial value through its environment is R9. Consumers are not searched, not even among the run's other repositories: variables never cross projects (P §5). (rev. 4, VD61; *owner* round 5 deferred Q7) When such definitions were pinned or updated, the end-of-run summary ends with a note naming them and saying that other projects including them are not checked (S51). |
| A file is included by several roots (main and a child, or two orphans) | Its uses are evaluated per root. Groups are formed across all roots. Different artifacts through one definition → rule 1. |
| A `.gitignore`d file is included | Read as context like any other repository file. Include globs honour `.gitignore` (VD29). |
| An include path leaves the git root | Refused: unfollowable. |
| An **external include** (`project`, `component`; rev. 3: not `remote`, `template`, VD51) | Followed (rev. 2, §6.1): read as a context file with a label (VD42), never written, never given rows; its sites appear in `uses` and reasons. A group whose edit site is in it is skipped at the use site (row 45b; rev. 6: or pinned there with case D, §5.9). Unreadable or not followed: warning or note, and the pipeline's variable uses are skipped (VD5). (rev. 6) Read from local copies only, unless `api-includes`/`api-sources` is on; otherwise not read, with a `verbose` note (row 82, VD66). |
| A run covers **several git repositories** (a group folder, or explicit files from several repositories) | One pass per repository (P §5; §5.4): own `ProjectEnv`, roots and variable scope. One repository of the run can be another's followed source (VD39). Every pass sees the text read once at the start of the run (VD43), so pass order does not change results. |
| A local source is a checkout on another commit than the include's ref | (rev. 3) The include's ref is read from the checkout's git objects (VD40, VD50); the working tree and its uncommitted changes play no part (VD57). A ref the checkout does not have → the next source (the API, rev. 6: only with `api-includes`). The `verbose` note names the directory, the matched ref and the commit (§12 R1). (rev. 4, VD58) With `check-upstream` on (rev. 6: off by default everywhere), a branch-like ref is asked of GitLab first and the checkout is the fallback, with a warning. |
| A downstream project (`trigger: project`) | (rev. 3) Its root file is followed as context (§6.3, VD52); never written. |
| A use site in a context file whose definition is in a run file | The definition is pinned. The use counts in `uses` and in the sharing rules (VD2). |

---

## 8. Report and JSON

Rows keep their meaning: `file:line` is where `old` is written and where `new` would be
written. Changes:

- **Group row**: `file:line` = the edit site. `kind` = kind of the first use. `reference` =
  the **composed** text (`registry.example.com/teamc-docker-virtual/golang:1.26`); (rev. 4,
  VD62) for a group that was not looked up and whose composed text holds followed text, the
  first use's value as written (`evil.example.com/x:$T-1`), so followed text reaches no
  output unless it was also sent.
  `old`/`new` = the edit-site token as today.
- **New optional row keys** (JSON, after `reason`):
  - `variable`: the name whose definition is at `file:line` (definition edit sites only);
  - `uses`: `[{"file": "<display>", "line": <1-based>}, …]`, the use sites, sorted, deduped.
    Present when ≥ 1 use site differs from `file:line`. A use in a followed file has its label
    as `file` (VD42) and (rev. 3, L4, VD56) `"external": true`, so a consumer can tell a label
    from a path;
  - (rev. 3, VD56) `reason_class` on every `skipped` and `unresolved` row: one of the closed
    set of P §10.6 (`off`, `shared`, `outside`, `unknown-value`, `frozen`, `follow`, `trust`,
    `policy`, `moved`, `error`). The end-of-run summary (P §10.6) groups by it. (rev. 7, M4)
    `moved` is the class of an M4b-3 `unresolved (tag moved: …)` row; `unresolved
    (releases: …)` is `error`; a warn-level move is a warning of class `moved` (P §10.6).
  - (rev. 6, VD65; rev. 7, L6) `resolved_anyway`: an array of the §5.9 case keys that
    applied (`different-artifacts`, `other-readers`, `outside-run`, `followed-definition`,
    `unseen-include`; S25's `TAG` gives two) on a row pinned at a use site by step 4a;
    absent otherwise (also on later runs, which maintain the pin as an ordinary use-site
    literal).
- **Use-site rows** (edit at a use-site literal, or skipped at the use site): `reference` =
  the composed text when composition succeeded, else the value as written. No `variable`.
  The reason names the variable. (rev. 6) A resolve-anyway pin is a use-site row; its human
  line ends with `  (resolved anyway: <case keys>; $NAME[, $NAME2 …])` (every matched name).
- **Human line**: today's line plus, when `variable` is present,
  `  ($NAME used at {file}:{line}[, {file}:{line}][, … +{n} more])`, at most 3 sites (VD30).
  Example:
  `.gitlab-ci.yml:12  gitlab-ci:image  pinned  registry.example.com/teamc-docker-virtual/golang:1.26 -> registry.example.com/teamc-docker-virtual/golang:1.26@sha256:…  # registry.example.com/teamc-docker-virtual/golang:1.26  ($GO_IMAGE used at .gitlab/ci/build.yml:4, .gitlab-ci.yml:30)`.
  All values are `escape`d as today.
- **Schema**: `schema_version` stays `1` (VD20). The new keys are optional and additive,
  `status` has no new value, and `file`/`line`/`old`/`new` keep their meaning. Visible
  changes: rows for `$VAR` references move from use sites to definitions, several uses fold
  into one row, and `reason` texts change. They appear as reviewed snapshot diffs (spec §11).
  Q2 closed (*owner*): v1 is kept. The README states the rule: additive optional keys keep the
  version.
- **Warnings and notes** (rev. 2): an include or downstream pipeline that cannot be read is a
  warning (class `follow`); so is a `remote:`/`template:` include (VD51). A bad `sources`
  entry is a `follow` warning, a foreign-owned checkout and the `send-followed-text` notice
  are `trust` warnings (VD47, VD49). (rev. 4) A branch-like file read from the local copy
  because GitLab could not be asked is a `follow` warning (VD58; rev. 5, r4 L3: a `verbose`
  note when no credential is bound for the file host); the `send-followed-text`
  warning appears whenever the opt-in is on (L5, §5.4 step 10); the orphan-root note is a
  summary line (VD61). The source of each followed file is a `verbose` note;
  each fetch is a `debug` line. Dedup key for followed files: (label, message), no line
  (rev. 3, L3). (rev. 6, *owner* A2, VD66) A read that is off is a `verbose` note, never a
  warning: `include <label> is not read (<local>; api-includes = false)`, `sources
  entry <P> (<layer> config) is not used (api-sources = false)`, `downstream X is not read (<local>;
  api-downstream = false)` (`<local>` as in §6.1, L2), and P PD50's `own-path-api` note; the skips they cause
  have class `follow` (the own path: `unknown-value`), so the default summary still counts
  them. (rev. 8, VD71) A read whose host is not allowed (P §9.11) is the same kind of note
  with `remote reads to <host> are not allowed` in place of `<switch> = false`. The gate's
  lines (P §9.10: a `verbose` note when a repository's `true` is applied or not applied by the
  user's decision, a `trust` warning under `deny` or without a terminal) and the prompt,
  its re-asks and the hint are stderr only; the prompt and hint are not diagnostics (no
  class, not in the summary or JSON). Human stdout and JSON rows depend only on the gate's
  outcome, never on whether a prompt was shown (S68; P PT-C27). Channel, levels, the
  end-of-run summary and JSON shape follow P §10. They are not rows and do not change exit
  codes.
- **Variables not resolved** (rev. 6, *owner* A3, VD68). At `verbose` and above (`-v`, or
  the existing `verbosity = "verbose"` / `PIN_TOOLKIT_VERBOSITY`; no new key, P PD51), every
  variable **found** (a name a target use in a run file reads, directly or through its
  definitions, including names that are undefined or set at run time) but **not resolved**
  (no reference it took part in was looked up for that use) gets one note per (site, name,
  reason) (rev. 7, L7): `pin-toolkit: note: {file}:{line}: ${NAME} not resolved ({reason})`.
  `{file}:{line}` = the variable's definition when it is in a run file (one note per
  definition when a name has several, e.g. a job override), else the first use site that
  reads it. A run-file definition whose only use is in an include that is not read (S44's
  default) is not found, so it gets no note (its include has one); `{reason}` = the row's or the use's reason, verbatim (so VD62 holds:
  no followed value). Sorted and deduped like every note (P §10.3); not in JSON; the
  default and `quiet` output are unchanged (S66). A variable resolved anyway (§5.9) or
  pinned, updated or `ok` in every use gets none.
- **Ignore patterns** (D41) match the composed reference **or** the use site's value as
  written (VD10).
- **Exit codes**: unchanged. A conflict is `unresolved`, so exit 1. A context or followed file that
  fails to read or parse is not a file error, because it is not in the run: its pipeline's variable
  uses are skipped (§6.1). A run file that fails is a file error, exit 2, as today.

---

**As built (V1d-2b, D401–D403, D402, D409).** One group row per group, at its edit site in a run file, else at its first run use site; a skipped or refused group has no per-use rows. Every `Err` use in a run file gets one `skipped (<reason>)` row per distinct (use site, reason) (`rows::failed`, D401). `variable` is set only at definition edit sites, so a use-site group row has no `variable`, and its other run-file sites appear only in JSON `uses` (N1, optional, not changed). The human suffix (≤ 3 sites, `… +n more`, D402) and the `uses` texts are escaped; `Use.context`, `Definition.name` and `Occurrence.what` go through `share::clip`. The orphan note (D403) lists the pinned or updated definitions in orphan files. `resolved_anyway` is not built (V1d-3). Past the budget every row names its cause (D397, D409).

## 9. Configuration and CLI

Every default below lives in the policy design's central defaults table (P §7, §9.5; *owner*,
round 2b), the single source for the code, `config show` and the README. This section states
values only.

- **Categories** (rev. 2, *owner*; replaces rev. 1's `[plugins.gitlab-ci] variables` key).
  Whether a pin may be written into a definition is a rule of the policy design's table
  (P §8.2), dimension `where`: `variable` and `variable-part` (§5.5), both **on**
  by default; `literal` covers edits at the use site. This design supplies each group's class
  (VD33) and treats a use whose matched rule is `off` as a reader (VD35). (rev. 3, *owner*
  Q3) When both variable classes are off, the project pass still runs: groups of class
  `variable`/`variable-part` get `skipped (pinning off by <rule>)` at the definition, and
  use-site literals such as `image: $REG/app:1.2` are still pinned (S16, VD34). Following
  still runs, because composition needs the included definitions; `--no-follow` stops it.
- **Opt-out shorthands** (*owner*, Q4): `PIN_TOOLKIT_VARIABLES=false` (boolean, parsed like
  `PIN_TOOLKIT_GITIGNORE`, D63) and `--no-variables` (presence only) set both variable classes
  `off` at the env and CLI layers. The pair is `--variables` (re-enables both classes at the CLI layer) and `PIN_TOOLKIT_VARIABLES` (boolean at the env layer): built in V1d-2a (D388, README keys table), read by the pass from V1d-2b; until then they change no output. They are not a second switch: `config show` lists the
  resulting category rules with their origin. The name also covers plugins that get a project
  pass later (helm values, Actions `env:`).
- `[plugins.gitlab-ci] follow = true | false` (default on, *owner*), env
  `PIN_TOOLKIT_FOLLOW`, flag `--no-follow` (rev. 3, M5: P §9.6, PD24): follow external includes
  (§6.1) and downstream pipelines (§6.3) (rev. 6: from local sources only, unless a
  remote read below is on). `false`: no fetch, and variable uses in pipelines
  with external includes are skipped (VD41); a trigger job forwarding into a downstream
  pipeline is a reader (VD52).
- `[plugins.gitlab-ci.sources]` (*owner*; rev. 3): `"group/project" = "<local path>" |
  "<url>"`. A **local path** is allowed only in the global config and in a trusted group
  config (VD48; P §11); in a repository config it is a config error of that project (S27).
  It is relative to the directory of the config file that sets it and must name a git
  checkout whose origin path is that project; it is read at the include's ref (VD40). A
  **URL** `https://host[:port]/<path>` (rev. 8.3, R8.3-1, K D108: no userinfo, query or fragment; a value that fails is a config error of its file's projects, naming the key and layer, never the value) is allowed in every file layer and names the project on
  a GitLab host, fetched through the API under the existing credential rules (D31, D37,
  D45); a host outside the resolve set (D40) makes the includes of that project unreadable
  with a `follow` warning (rev. 3, L8, VD44; amended by D682, V1e-2b: an entry of the global
  file or of a trusted group file may name any host that the global `[hosts]` allows for
  remote reads). Entries merge per key across layers (the nearer
  layer wins) and win over the automatic mapping (VD39). (rev. 4, VD59) The URL's host becomes
  the file host of the files read through it; the resolve set is repository-widenable and
  is never a trust signal (VD47). (rev. 5, r4 M1) A URL from the repository layer applies
  only to includes and triggers written in the repository's own files, never to an address
  written in a followed file (S47 variant (a)); a file read from a local path has the
  checkout's origin host as its file host (S53).
- (rev. 4, VD58; review M2; *owner* round 5) `[plugins.gitlab-ci] check-upstream = true |
  false` (rev. 6, *owner* O-1: global, group and repository layers; rev. 4–5: group and
  repository), env `PIN_TOOLKIT_CHECK_UPSTREAM`
  (boolean), flag `--check-upstream` (presence only, forces on; no `--no-*` twin, T-D8;
  designer's call). Default (rev. 6, *owner* A2) `defaults::PLUGINS` gitlab-ci
  `check_upstream: Some(false)`: off in and outside CI (rev. 4–5: `ByCi { local: true, ci:
  false }`, removed). `config show` prints the
  effective value with origin `default`. Meaning: §6.1 "Check upstream"; P §9.8. **As built
  (V1e-2b, D680):** the flags are a pair `--check-upstream` / `--no-check-upstream` (PD64),
  and the gate has a row for it (D681).
- (rev. 6, *owner* A2, VD66; P §9.9) **Remote reads**, each default `false`, each settable in
  the global, trusted group and repository files, by a boolean env and by a presence-only
  flag that forces it on:

  | Remote read | Key | Env | CLI | Off (default) |
  |---|---|---|---|---|
  | Files API for a followed include no local source serves (§6.1 source 4, S22) | `[plugins.gitlab-ci] api-includes` | `PIN_TOOLKIT_API_INCLUDES` | `--api-includes` | not read; row 82 |
  | a `sources` URL entry (§6.1 source 1) | `[plugins.gitlab-ci] api-sources` | `PIN_TOOLKIT_API_SOURCES` | `--api-sources` | passed over; row 83 |
  | a downstream root no local source serves (§6.3) | `[plugins.gitlab-ci] api-downstream` | `PIN_TOOLKIT_API_DOWNSTREAM` | `--api-downstream` | not read; row 84 |
  | branch-like refs asked upstream first (VD58) | `[plugins.gitlab-ci] check-upstream` | `PIN_TOOLKIT_CHECK_UPSTREAM` | `--check-upstream` | local copy first |
  | projects API for the own registry path (P §11.2 step 3) | `own-path-api` (top level, P) | `PIN_TOOLKIT_OWN_PATH_API` | `--own-path-api` | unknown locally on self-managed; row 85 |

  There is no refs API read: a branch-like ref is detected in the local copy (VD58).
  Not switches: the registry digest and tag lookups and the GitLab ref resolution of the
  include, component or project reference being pinned (the tool's core job, spec §6), and
  (rev. 7, M4c) the M4b-3 moved-tag guard's Releases API list: it asks the same host with
  the same client and credentials as the tag list, only under `--update` with
  `min-age-days > 0` (P §9.9 "Not affected").
  `follow = false` reads nothing, so the switches then change nothing. The planned
  Templates API (VD51) lands as `api-templates`, default `false`.

  (rev. 8, *owner* round 7, VD71) Two personal settings bound them, both P's and global only:
  - **The gate** `[repo-remote-reads]` (P §9.10, PD56, PD57): a switch only the repository
    file turns on (rev. 8.1, review r8 L4: any switch of P's `REMOTE_READ_SWITCHES`, i.e.
    every switch of the table above, `api-templates` included once built; M2: a loose
    project's own root file below a trusted folder counts as that project's repository file,
    though it stays an ungated group layer for the repositories below it) is applied per
    `mode = "allow" | "ask" | "ask-once" | "deny"` (default
    `allow`; env `PIN_TOOLKIT_REPO_REMOTE_READS`, CLI `--repo-remote-reads MODE`; a config
    error in a group or repository file: a repository cannot loosen its own gate), and the
    global `allow`/`deny` entries (which win over the mode; rev. 8.1, review r8 L8: except an
    env or CLI `deny`, which wins over `allow` entries, so CLI > env > global holds for the
    gate too). `ask`/`ask-once` prompt on
    stderr when stdin and stderr are terminals and `is_ci` is false (rev. 8.3, R8.3-4, P §6.1 item 6); a question nobody can
    answer leaves the switch not applied, with a `trust` warning naming the env and the flag
    (rev. 8.1, M1: and an `allow` entry; the entry allows this repository, env and flag this
    run and every project).
    `ask-once` remembers `always`/`never` in the state file
    `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` (never in `config.toml`; not read in CI),
    and a remembered answer decides without a prompt (rev. 8.1, review r8 M1: the file is
    read in every mode outside CI and written only by a prompt's answer; a remembered `never`
    holds in every mode, also under an env or CLI `allow`; an `always` decides only under
    `ask-once`). (rev. 8, owner round 7 addition)
    `pin-toolkit state export` prints the remembered answers not yet in the configuration as
    TOML blocks or a Home-Manager module, `pin-toolkit state prune` removes those the
    configuration holds, and `config show` counts the rest (P §9.10, PD60).
  - **The host allow-list** (P §9.11, PD58): global `[hosts."<h>"] remote-reads = true |
    false`; a read is made only to the primary GitLab host (unless `false`) or a host marked
    `true`. No env or CLI (P §19); in CI without a named global config, the primary only
    (rev. 8.3.1, review r83 H2; rev. 8.3, P PD69: not when the primary is the shared SaaS host
    `gitlab.com`; then nothing is allowed until `[hosts."gitlab.com"] remote-reads = true` or
    `remote-read-paths`). (rev. 8.1, review r8 L9; rev. 8.3.1: rewritten for P PD69) With no
    GitLab host configured the primary is `gitlab.com` (D40's fallback), a shared SaaS host,
    so by default a repository's switch makes no remote read at all (the `verbose` note
    `remote reads to gitlab.com are not allowed`, S70 (a)); the user allows it with
    `[hosts."gitlab.com"] remote-reads = true` or with `remote-read-paths = ["acme/"]` (P PD70,
    recommended), and in CI by naming a global config with that entry (P PD44). A primary on
    another multi-tenant instance keeps the default; the README advises `remote-read-paths`
    or `remote-reads = false` there (P §9.11, rev. 8.3.1 L7). No remote read follows a
    redirect (VD76). (rev. 8.1, L3) `remote-reads = true` alone only allows reads: it does
    not bind the host (bound = an entry with `token-env` or `registry`, P §11.2 step 3, PD36),
    so a public GitLab allowed for reads never becomes the user's own.
- (rev. 8, *owner* O-2, VD72) global `[hosts."<gitlab host>"] registry = "<host[:port]>"` (P
  §11.2 step 2b, PD59): the own registry path offline, so `$CI_REGISTRY_IMAGE` and
  `$CI_REGISTRY` (§6.5); never from a group or repository file; a public registry, a path or
  the key on `gitlab.com` is a global config error.
- (rev. 6, *owner* A1, VD64) `[pin.resolve-anyway]`: per §5.9 case an on/off key and a
  `-match` regex (`different-artifacts`, `other-readers`, `outside-run`,
  `followed-definition`, `unseen-include`, each with `-match`); defaults `false` and `""`;
  group and repository layers only, no env, no CLI (P §8.10, PD48).
- **Layers** (rev. 2 fixes "any layer"; rev. 3): `follow` is valid in the repository file and
  in a trusted group config, not in the global file. `[plugins.gitlab-ci.sources]` is valid in
  all three; rev. 3 adds it, and only it, to the global file's schema
  (`config/global.rs`, `GlobalFile`), so that a user can map local checkouts without a group
  folder. (rev. 6) The global schema also gets `check-upstream`, `api-includes`,
  `api-sources`, `api-downstream` under `[plugins.gitlab-ci]` and the top-level
  `own-path-api` (P §11.6); a group or repository value overrides them (O-3, §14; rev. 8,
  *owner* O-3 = yes: a repository `true` that widens passes the gate above).
- **Trust keys** (rev. 3, P §11): `trusted-registries` (the safe destinations of VD47, and
  `own`), `send-followed-text` (the opt-in of VD47; env `PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, flag
  `--send-followed-text`), `trusted-groups`. Their layers and defaults are P §11.6 and P §7; a
  repository config cannot set any of them. (rev. 4, L5) `send-followed-text` warns on every
  run where it is on (§5.4 step 10). (rev. 4, P PD45) `pin.own` (group and repository
  layers) changes `whose` only and is not a trust key: it never makes a destination safe
  (S52).
- (rev. 4, P PD44; review M4) **Global config in CI**: not read at its default path unless
  named with `--global-config PATH` or `PIN_TOOLKIT_GLOBAL_CONFIG`. In CI, therefore, global
  `sources` paths, `[hosts]` bindings (which decide the file host's credentials and the
  derived path's API host), `trusted-groups` and `send-followed-text` from the global file
  apply only when it is named (S49 names it).
- Nothing else is new (rev. 6: apart from the remote-read switches and
  `[pin.resolve-anyway]` above). Predefined server values follow the existing host chain (D40,
  `--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`, the global file's `gitlab-host` (rev. 8.2: outside CI only, P §6.5), `GITLAB_URI`, `CI_SERVER_HOST`). There is no key
  for a self-managed `CI_REGISTRY` or a relative URL root (Q3 closed, *owner*: wait for a
  request; then a registry-host mapping next to `gitlab-hosts`), and none for a custom CI
  config path (Q5 closed).

---

## 10. Test strategy

Typechecker first: the new types make "an edit in another file" and "a part without a site"
impossible to express wrongly (`Composed::splice` is the only way from text to bytes).

| Layer | Covers | Needs |
|---|---|---|
| Unit, `pin_core::origin` | `text`, `defs`, `tail`, `splice` (insertion at the end, range inside one leaf, refusal across leaves, non-verbatim refusal); class (VD33); share rules 1–6 as pure functions over hand-built `Project`s, including VD35–VD38 | nothing |
| Unit, `pin_core::yaml::tree` | collection anchors, merge keys, `!reference` args, spans equal `scan`'s for every scalar (property over all existing fixtures) | fixtures |
| Unit, `pin_core::git::origin` | https/ssh/scp-like, port, userinfo dropped (asserted absent from every field), `.git` suffix, worktree `gitdir:` + `commondir` | temp dirs |
| Unit, `pin_core::git::read_at` (rev. 3) | ref order of VD50 (a tag and a branch of the same name → the tag; `refs/remotes/origin/R` before `refs/heads/R`; a 40-hex SHA; no ref → `origin/HEAD`); the working tree is ignored (an uncommitted edit is not seen); a symlink or submodule tree entry refused; reftable, SHA-256 and missing-object repositories → *unusable*; owner predicate (pure over uid pairs) | repositories built in temp dirs with `gix` in the test (no `git` binary needed); a packed-refs case; reftable and SHA-256 are detected from `.git/config` (`extensions.refStorage`, `extensions.objectFormat`), so a config file is the fixture |
| Unit, leak guard (`pin_core::run`, rev. 3) | VD47 over hand-built `Project`s: representative = first use without followed text; all uses followed → trusted / opt-in / skipped; `location() = None` → skipped; the guard runs after every other skip (VD38) | nothing |
| Unit, resolve anyway (`pin_core::run`, rev. 6, VD64, VD65) | step 4a over hand-built `Project`s and a stub `Policy::anyway`: a group is dissolved only when every outcome step 4 recorded is an enabled case (S25 shape: A alone → the C skip; A and C → use-site groups); names matched (the definition's name for A–D, every name the use reads for E); uses outside run files left alone; a digest already in the composed text, a frozen, conditional or matrix read, rule 4 → unchanged; the new groups have class `literal` and pass the leak guard; (rev. 7) site groups are built per site: a template, an anchor alias and a `!reference` shared by two jobs give one site group with one edit (M1); a job override of the name → rule 4 across jobs, or no site group when one of the groups at the site is not dissolved (M1); an `as_seen` use joins its normal group and E is one more outcome: a script reader with only E enabled stays `skipped` (M2); VD35's differing styles are case A; `splice_end` `Err` skips that site only (L5); the comment `# <tag>`: coalesced per line for equal tags, `skipped (no safe place for comment)` for different tags on one line, for `!comment_ok` and for a foreign `#` (H1); `Use::splice_end` on plain, single- and double-quoted scalars, a `${NAME}` end, a block scalar, an escape at the end (→ `Err`) and a site in a context file (→ `Err`) | nothing |
| Unit, `pin_gitlab_ci::vars` | §6.5 table (derived values and every unknown case; no env input; rev. 8, VD72: `CI_REGISTRY` = the `host[:port]` part of `registry_image` with and without a port, unknown when `registry_image` is unknown or not needed); expansion tokenizer per sink; Psych typing table (VD28) | none; the Psych table is checked once against Ruby by the builder (`nix shell nixpkgs#ruby`) and frozen as a test table |
| Unit, `pin_gitlab_ci::pipeline` | each row of §6.8 (as built: inline `MemFiles` cases in `tests/pipeline.rs`, D310, rather than fixture directories) → expected per-use outcome (`Ok(text, tail site)` or `Err(reason)`) and expected occurrences; roots (in-degree 0, a cycle → lowest path); `externals` wants for `project` (file list, no ref), `component` (both template paths), a local include inside a followed project file, and (rev. 3) a downstream `trigger: project` (branch, default branch, `forward: {yaml_variables: false}` → no want, `$` in `project:` → unreadable); (rev. 4, VD55) wants for a pipeline with a `$` target use or a run-file definition, none for a pipeline with neither (S39); (rev. 4, VD59) a nested `component:` in a followed file naming another host → unreadable; `remote`/`template` → the not-followed reason (VD51); the forwarded scope of a downstream pipeline (rows 58–60); (rev. 5, r4 M3) a downstream pipeline's computed values are X's (project values from X's path, server values from X's file host, `CI_REGISTRY_IMAGE` only on gitlab.com; row 75; rev. 8: or from the `registry` key of X's host, VD72); the node budget (VD54) | `tests/fixtures/vars/<case>/` (multi-file; followed files served from memory) |
| Unit, follow phase (`pin_core::run`) | source order (VD39 rev. 3: `sources` > run repository > `group_dirs` checkout > API); a local source qualifies only with a matching origin and owner (VD48, VD49); a `sources` local path from the repository layer never reaches the phase (config error); one request per external file (memo); 150 limit (VD45); one warning per (label, message); the D45 and job-token hints; `follow = false` fetches nothing; (rev. 4) every want's request goes to its file host (VD59); `check-upstream` (VD58): branch-like detection (no ref, a ref with no local tag, not 40-hex), API first when on, local fallback with the warning on API failure, local first when off, tags and SHAs local first either way; (rev. 5, r4 M1) a repository-layer `sources` URL is passed over for a want with `in_followed_file` and a global or trusted-group entry for the same project serves it; a file read from a local copy (a `sources` path included) has the checkout's origin host as file host, and `check-upstream` asks that host; (r4 L3) with no credential bound for the file host, a 401/403/404 gives the `verbose` note, not the warning; (rev. 6, VD66) with `api_includes`, `api_sources`, `api_downstream` and `check_upstream` false, no request in the wiremock log for any want, the `is not read`/`is not used` reasons and notes, the next source after a passed-over URL; each switch alone turns on its read and no other; (rev. 8, VD71) with a switch on and the want's host not in `remote_read_hosts`: no request to that host, the `remote reads to <host> are not allowed` reason, a passed-over URL's note, `check-upstream` local first; the switch tested before the host (an off switch keeps its reason); (rev. 8.3.1, VD76) a same-origin `301` to `/api/v4/projects/<id>/…` from the Files API stub: one request in the log, the `project moved` reason and note, `check-upstream` local first; (rev. 8.3.1, VD75) wants `acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2Fevil`: no request, `invalid project path`; the request path equals the URL-encoded parsed path | temp dirs; wiremock GitLab (Files API) |
| Unit, `Plugin::parse_use` / `location` (rev. 4, VD63) | one `Parsed` per group: `location(&parsed)` and `resolve_use(…, &parsed)` see the same value; property: ∀ group ∀ request its lookup sends, the request host = the host of `location(&parsed)` (rev. 7, M4c: the M4b-3 release-list request included) | wiremock registry with a request log |
| Unit, report rule (rev. 4, VD62) | a group not looked up whose composed text holds followed text: `reference`, rule-1/rule-4 reasons and the `policy` debug line carry the use site's text as written; the leak-guard reason prints `a host named in <label>` when the host is followed text; (rev. 5, r4 L9) a `parse_use` error of such a group, a YAML error of a followed file and an occurrence description name label, line and key path, never a followed value | hand-built `Project`s; a followed file with a syntax error next to the marker |
| E2E (pin-toolkit, wiremock registry + GitLab) | S1–S70 (rev. 6; S63 runs over every fixture's default variant; rev. 8: S67–S69 added; rev. 8.3: S70 added, rev. 8.3.1, review r83 L6): human + JSON + every edited file, as insta snapshots; exit codes; the end-of-run summary (stderr) | fixtures from the owner's examples, anonymised: `ex6-go-image`, `ex5-pinned`, `ex1-shared-version`, `ex4-dotenv`, `tools-image-include`, `conflict-tag`, `chain`, `component-fqdn`, `include-yaml-var`, `context-def`, `orphan-template`, `child-pipeline`; rev. 2: `variable-part-off` (S17), `push-args` (S18), `env-only-chain` (S19), `failed-composition` (S20), `group-follow` (two repositories, S21), `follow-api` (S22), `follow-unreadable` (S23), `follow-off` (S24), `conflict-context` (S25), `ci-twin` (S26); rev. 3: `classes-off` (S16), `exfil-sources` (S27), `exfil-guard` (S28; a second wiremock server stands for `evil.example.com` through the existing registry base-URL override), `trusted-registry` (S29), `send-followed-text` (S30), `local-at-ref` (S31), `sources-wrong-origin` (S32), `group-dirs-sibling` (S33), `include-entry-exempt` (S34), `mixed-off` (S35), `downstream-pull` (S36), `downstream-push` (S37), `downstream-unreadable` (S38), `no-dollar-no-fetch` (S39), `template-include` (S40), `foreign-owner` (S41), `reftable-sibling` (S42), `follow-budget` (S43); rev. 4: `shared-template-consumer-var` (S44), `downstream-only-pull` (S45), `exfil-derived-path` (S46), `file-host-nested` (S47), `check-upstream` (S48), `check-upstream-ci` (S49), `ci-registry-image` (S50), `orphan-note` (S51), `pin-own-guard` (S52); rev. 5: `file-host-local-copy` (S53), `downstream-registry-image` (S54); S47's variant (a) and S28's unparseable variant reuse their fixtures; rev. 6: `anyway-services` (S55, S62; rev. 7: also the bump, moved-tag and no-comment variants), `anyway-readers` (S56), `anyway-downstream` (S57), `anyway-outside` (S58), `anyway-followed` (S59), `anyway-unseen` (S60), `anyway-limits` (S61; rev. 7: (e) and (f) per-site grouping), `api-sources-off` (S64), `own-path-local` (S65), `verbose-notes` (S66); the default variants of S22–S54 reuse their fixtures without the switch; rev. 8: `registry-key` (S67), `remote-read-hosts` (S69, a second wiremock server stands for `gitlab.com`); rev. 8.3: `shared-primary` (S70; the wiremock server stands for `gitlab.com` as the primary, a second one for the Dedicated tenant); S68 reuses `follow-api` with the key moved into the repository file; the harness has no terminal and an `XDG_STATE_HOME` inside its temp `HOME` (the prompt's tests are P's `tests/remote_gate.rs`, PT-C27) |
| Properties | ∀ fixture: bytes outside ⋃ edits identical, **per file, across the project**; idempotent: second run has 0 edits; ∀ group: after its edits, every use composes to the planned text and every other use is unchanged (the post-check, asserted independently of the code path); VG4: ∀ existing fixture: output equals the frozen baseline (§15.1) snapshot for every reference without a variable (rev. 4: G1's `skipped (templated host)` rows hold a variable and change with S8 in V1c). Rev. 2: ∀ fixture without a group folder and without a self-managed host: output with the CI job env set (`CI=true` included) equals output without it (VD22; rev. 3: the group layer and the CI-derived own registry path are the two stated exceptions, P §6.1, §11.2); ∀ followed file and ∀ checkout read as a source: bytes unchanged after the run, **working tree included** (rev. 3); ∀ group-folder fixture: output is the same for every order of its repositories (VD43). Rev. 3: ∀ fixture ∀ request in the wiremock logs: if the request carries followed text, its host is trusted or the opt-in is on (VG6); P5 over `group-follow` and `group-dirs-sibling`: rows of `app` from the group folder = rows from inside `app` (M1). Rev. 4: the CI-twin property gains three stated exceptions, each held equal in its fixtures: `$CI_REGISTRY_IMAGE` (VD60; the job value equals the API stub's answer), the `check-upstream` default (VD58; fixtures set it), the global config (P PD44; fixtures name it or have none); ∀ fixture ∀ request made for an address written in a followed file: its host = that file's file host (VD59); (rev. 5, r4 M1: that property passed in both r4 M1 attacks, so two more) ∀ such request: no repository-layer `sources` entry chose its host or project; ∀ file read from a local copy: its file host = the checkout's origin host; ∀ fixture: no output (human stdout, JSON, stderr at `debug`) contains a fixture's followed-text marker (`glpat-secret`, …) unless its group was looked up (VD62); ∀ fixture: no projects API request to a host that is neither the primary nor bound in the global `[hosts]` (P PD36). Rev. 6: ∀ fixture in its default variant: the wiremock GitLab log holds no Files API and no projects API request (only the core lookups: the ref resolution of pinned include and component references, which existed before, and, under `--update` with `min-age-days > 0`, the M4b-3 Releases API list, which uses the tag list's host, client and credentials; rev. 7, M4c), VD66; ∀ switch s ∀ fixture: turning s on adds only requests of s's kind; ∀ resolve-anyway pin: the definition's bytes are unchanged, every occurrence's composed text is unchanged, the new use-site text expanded by a Runner model (`os.Expand` semantics: name `[A-Za-z0-9_]+` or `{…}`, one pass) equals the composed reference + `@sha256:<d>`, and the line's trailing comment names the composed tag (rev. 7, H1); ∀ resolve-anyway pin ∀ bump of the variable's tag: the next run re-pins without a moved verdict (`pinned`, no reason) under every moved-tag setting, and ∀ unchanged tag with another registry digest: the moved verdict (rev. 7, H1); ∀ dissolved group: every site holds at most one edit, however many jobs share it (rev. 7, M1); ∀ fixture with every resolve-anyway key off and every regex empty: rows equal the rows of the same fixture without the `[pin.resolve-anyway]` table (the default is today's behaviour); ∀ run at `verbose`: ∀ variable a run-file target use reads whose use was not looked up, at least one `not resolved` note names it, and stdout and JSON equal the default run's (VD68). The CI-twin exception for the `check-upstream` default is gone (rev. 6; rev. 7, L9: the group layer and the global config remain the stated exceptions, P PD33, PD44). Rev. 8: ∀ fixture ∀ request in the wiremock GitLab logs made for resolution (Files API, projects API): its host ∈ the hosts allowed for remote reads (P §9.11), so a host that only a repository names is never asked (VD71); ∀ fixture ∀ switch only a repository file turns on: the rows (human stdout, JSON `rows`) under a gate outcome equal the rows with the switch set to that outcome by env or CLI (rev. 8.1, review r8 nit: the flags are presence-only, T-D8, so `false` comes from the env; rev. 8: "on the command line"), and are the same whether the outcome came from the mode, an entry, a remembered answer or a prompt (VD71; P's stdout property covers the prompt's channel); ∀ fixture whose derived own registry path is known: `$CI_REGISTRY` composes to that path's `host[:port]` part, and with the `registry` key no projects API request is made (VD72); ∀ fixture with every resolve-anyway key off and every regex empty: no row has `resolved_anyway` and no use site gains a `$NAME@sha256:` pin (VD73) | existing harness |
| Oracle (live, **opt-in, not gating**, rev. 2 *orchestrator*: run by hand per release candidate; `PIN_CI_LIVE=1` + `PIN_CI_LIVE_GITLAB_PROJECT` (new) naming a scratch project, API token from env; results go to the release notes) | for each fixture directory pushed to a branch of a scratch project: `GET /projects/:id/ci/lint?content_ref=<branch>&dry_run=true&include_jobs=true&include_merged_yaml=true` → `merged_yaml` job keys `image`/`services`/`variables` must equal the model's merged view as written; per job, the dry-run job variables (if the response carries them; else record the gap) must equal the model's effective map for the names the model reads; settles `variables: {}` (VD27) | scratch project + token (human prerequisite) |
| Runner expansion | `image:` expansion by the Runner (`$$`, undefined → empty; rev. 6: a resolve-anyway use site `…:$TAG@sha256:<d>` and `${TAG}@sha256:<d>` in `image:` and `services:` run the pinned digest) | **coverage gap**: one manual pipeline per release candidate on the owner's GitLab with jobs that `echo` the image they run (propagation's method) |

- **As built (V1c).** The `predefined` unit (`crates/pin-gitlab-ci/src/predefined.rs`) has the §6.5 table with every unknown case and the properties `table_is_total`, `url_consistency`, `slug_property`, `registry_prefix_property`. The Psych typing table (`psych.rs`) is frozen from Ruby 3.4.11 / Psych 5.2.2 (the plan's §G.3, one test per group) and was run once against Ruby over 438 264 generated plain texts: 13 mismatches, all in base-60 floats with `_` in the fraction (the number in the message only), and 13 `.e+5`-shaped texts where Ruby's `Float()` raises and GitLab rejects the file (pin reads `Same`; harmless). The pipeline unit covers rows 13–15, 21–25, 30–39, 48, 67, 85, 89 and 90 (`tests/pipeline.rs`, inline `MemFiles`, D310), the N4 precedence cases, checkpoint L5, and the claim properties (`claim_covers_include_targets`, `claim_matches_image_paths`). Every walk has a `steps::budget` test; the S-scenarios are V1d's.

Planted violations (each check is seen red once; tick when observed):

- [ ] swap the include merge order (root not last) → pipeline unit for case 5 fails, oracle fails
- [ ] make top-level win over job → case 3 fails
- [ ] drop the occurrence rule → `ex1-shared-version` snapshot shows a write into `APP_VERSION`
- [ ] let `include:` entries see CI-file variables → `include-yaml-var` resolves instead of skipping
- [ ] write into a context file → `context-def` property (context file bytes unchanged) fails
- [ ] skip the post-check → a hand-built `Project` whose plan changes a second use makes the post-check test fail
- [ ] flip one byte outside a definition's span → byte-exact property fails
- [ ] stop stripping userinfo → `git::origin` test (no `@` in host/path) fails
- [ ] stop dropping claimed per-file targets → duplicate-row invariant test fails
- [ ] (rev. 3) skip the pass when both variable classes are off → S16 snapshot loses the `$REG/app:1.2` pin
- [ ] treat a definition that nothing reads as part of the reference → `env-only-chain` writes `TAG`
- [ ] treat every definition that reads `$D` as part of the reference → `push-args` writes `TAG`
- [ ] drop `Failed.defs` → `failed-composition` writes `V`
- [ ] check skips before rule 1 → `conflict-context` shows `skipped` instead of `unresolved`
- [ ] treat an unreadable external include as reading nothing → `follow-unreadable` pins a variable
- [ ] write into a followed file → the source-bytes property fails on `group-follow`
- [ ] read `CI_REGISTRY` from the job env → the CI-env property fails on `ci-twin`
- [ ] let the API win over the run's repository → `group-follow`'s wiremock log shows a request (expected none)
- [ ] flip the `variable-part` default → S3 snapshot fails
- [ ] (rev. 3, H1 c) drop the leak guard → `exfil-guard`: the `evil.example.com` stub receives a request (expected none), and the VG6 property fails
- [ ] (H1 a) accept a local `sources` path from the repository layer → `exfil-sources` loads instead of the config error
- [ ] (H1 b) skip the origin check of a local source → `sources-wrong-origin` reads the directory (no API request, no warning)
- [ ] (H2) read the working tree instead of the ref → `local-at-ref` misses the `script` reader and pins `TAG`
- [ ] count a repository-layer `trusted-registries` entry as safe → P's `repo_cannot_trust` test loads the config
- [ ] (owner round 4) treat a downstream pull of the same artifact as a reader → `downstream-pull` shows `skipped`
- [ ] treat a downstream `script:` read as harmless → `downstream-push` writes `APP_VERSION`
- [ ] (M2) apply VD5 to include-entry uses → `include-entry-exempt` skips the component
- [ ] (M4) drop `off` uses from a group instead of counting them → `mixed-off` writes `TAG`
- [ ] (L10) fetch for every pipeline → `no-dollar-no-fetch` wiremock log shows a request
- [ ] (M1) look for siblings only among the run's repositories → `group-dirs-sibling` asks the API
- [ ] accept a foreign-owned checkout outside `trusted-groups` → `foreign-owner` reads it
- [ ] drop the node budget → `follow-budget` test runs past its time limit or reads the file
- [ ] (rev. 4, H1) ask the projects API on a host only the repository's `gitlab-hosts` adds → `exfil-derived-path`: the `evil.example.com` stub receives a request (expected none), and the leak guard lets `glpat-secret` through
- [ ] (rev. 4, H1) send a followed file's nested include to the run's server instead of its file host → `file-host-nested`: the wiremock log shows a request to `gitlab.other.example`
- [ ] (rev. 4, M1) restore rev. 3's fetch condition (`$` target use only) → `shared-template-consumer-var` has no fetch and no `GO_IMAGE` row; `downstream-only-pull` has no row
- [ ] (rev. 4, M2) read a branch-like ref locally first while `check-upstream` is on → `check-upstream` pins `TAG` (expected `skipped`)
- [ ] (rev. 4, M2) ignore the CI default → `check-upstream-ci` wiremock log shows a request (expected none)
- [ ] (rev. 4, M3) count `pin.own` as a trusted destination → `pin-own-guard`: the stub receives a request
- [ ] (rev. 4, VD60) read `CI_REGISTRY_IMAGE` from the job env without the `CI_PROJECT_PATH` check → `ci-registry-image` CI variant with a mismatching path pins with the env's value
- [ ] (rev. 4, VD62) print the composed text for a guarded group → the no-marker property fails on `exfil-guard` (`glpat-secret` in the row)
- [ ] (rev. 4, VD63) parse the use again in `resolve_use` with a different host rule → the request-host = location-host property fails
- [ ] (rev. 4, VD61) print the orphan note only when other summary lines exist → `orphan-note` stderr lacks the line
- [ ] (rev. 4, L5) warn only when followed text was sent → S30's second run prints no warning
- [ ] (rev. 5, r4 M1 a) apply a repository-layer `sources` URL to a want with `in_followed_file` → S47 variant (a): the `evil.example.com` stub receives a request
- [ ] (rev. 5, r4 M1 b) give a file read from a `sources` path the include's host as file host → `file-host-local-copy`: the `evil.example.com` stub receives the nested request (and, with `check-upstream`, the API check)
- [ ] (rev. 5, r4 M3) bind a downstream pipeline's level 1 to this project's computed values → `downstream-registry-image` pins `APP_VERSION` with A's digest (expected `skipped`)
- [ ] (rev. 5, r4 L9) quote the composed text in a `parse_use` error → the no-marker property fails on S28's unparseable variant
- [ ] (rev. 6, A1) write a resolve-anyway pin into the definition instead of the use sites → `anyway-readers`: the definition-bytes property fails and the `script:` line's composed text changes
- [ ] (rev. 6, A1) match the regex unanchored → S55's `different-artifacts-match = "SVC"` variant pins (expected `unresolved`)
- [ ] (rev. 6, A1) dissolve a group when only its first outcome is enabled → S58's one-key variant pins (expected the outside-run skip)
- [ ] (rev. 6, A1) run resolve anyway after the leak guard, or skip the guard for its groups → S59 (b): the stub receives a request
- [ ] (rev. 6, A1) match only the tail's name for case E → S60's `$REG/tool:$T2` is pinned (as built, V1e-1c: with `unseen-include-match = "REG|TAG"` that plant cannot be red; the check is S60's tail variant, `image: $T2/lib:$TAG` with `T2` the registry host and `unseen-include-match = "TAG"`, which stays VD5 with no request)
- [ ] (rev. 6, A1) let a frozen definition through step 4a → S61 (b) pins
- [ ] (rev. 7, H1) omit the `# <tag>` comment, or treat a resolve-anyway pin's digest as the moved tag's after a bump → S62: the bump gives `unresolved (tag moved: …)` under `image-exact = "block"`
- [ ] (rev. 7, H1) classify resolve-anyway pins `floating` → S62's moved-tag variant (same tag, other digest) is quiet instead of the guard's verdict
- [ ] (rev. 7, M1) build site groups per use → S61 (e): `internal: overlapping edits`
- [ ] (rev. 7, M1) form a site group when one group at the site is not dissolved → S61 (f) (only the top-level `TAG` enabled) writes the site
- [ ] (rev. 7, M2) pin a case-E use without its group's other outcomes → S60's script-reader variant pins
- [ ] (rev. 7, L5) skip the whole group when `splice_end` fails → the unit test shows the other sites unpinned
- [ ] (rev. 6, A2) fall back to the Files API with `api-includes` off → S63: a request in `follow-api`'s wiremock log
- [ ] (rev. 6, A2) use a `sources` URL with `api-sources` off → S64: a request to `gitlab.example.com`, the sibling unread
- [ ] (rev. 6, A2) ask B over the API with `api-downstream` off → S38's default variant: a request in the log
- [ ] (rev. 6, A2) take P §11.2 step 3 with `own-path-api` off → S65: a projects API request and a pin
- [ ] (rev. 6, A2) restore `ByCi` for `check-upstream` → S48's default variant: a request (expected none)
- [ ] (rev. 6, A3) print the not-resolved notes at `default` → S66: default stderr differs from the run without notes
- [ ] (rev. 6, A3) skip names that failed composition (undefined, run time) → S66 lacks the notes for `$DEV_MODEL_VERSION_IMAGE` and `$CI_COMMIT_TAG`
- [ ] (rev. 8, O-2) ignore the `registry` key for `$CI_REGISTRY_IMAGE` (take step 3 or leave it unknown) → S67: `skipped (… own registry path unknown …)` (expected `pinned`, no request)
- [ ] (rev. 8, O-2) keep `CI_REGISTRY` unknown on self-managed when the path is known → S67: the `$CI_REGISTRY/teama/base:2.0` use is skipped (expected `pinned`)
- [ ] (rev. 8, O-2) read `CI_REGISTRY` from the job env in S67 (c) with a job value that differs from the path's host → S67 (c) rows differ from the local run (CI-twin)
- [ ] (rev. 8, O-2) compute X's path with A's `registry` key but A's path (or ask the API for X) → S67 (b): `APP_VERSION` pinned with A's digest (expected `unresolved`), or a request for `teama/x`
- [ ] (rev. 8, O-2 addition) skip the host test for `api-includes` → S69 (a): the `gitlab.com` stub receives a request (expected none), and the allowed-host property fails
- [ ] (rev. 8, O-2 addition) treat a resolve-set host (`gitlab-hosts`) as allowed → S69 (a): the `gitlab.com` stub receives a request
- [ ] (rev. 8, O-2 addition) test the host before the switch → the follow-phase unit case "switch off, host not allowed" gives `remote reads to … are not allowed` (expected `api-includes = false`)
- [ ] (rev. 8, O-2 addition) skip the host test for `check-upstream` → S69 (d): a request to the primary (expected none)
- [ ] (rev. 8.3.1, review r83 H1) follow the redirect for a remote read (D71's same-origin policy) → the follow-phase unit case: a second request to `/api/v4/projects/<id>/…` (expected one, `project moved`); P PT-C34 (k)
- [ ] (rev. 8.3.1, review r83 M2) match the path as written but send the normalised URL path → the follow-phase unit case: a request for `evil/x` (expected none, `invalid project path`); P PT-C34 (l)
- [ ] (rev. 8, O-3) hand the pass the folded switch before the gate → S68 `deny`: a Files API request and S22's pinned row (expected the default rows)
- [ ] (rev. 8, O-3) print the gate's line or the prompt on stdout → S68's stdout (human and JSON) differs from the run without the repository key
- [ ] (rev. 8.1, L6) match the pre-scan name `CI_REGISTRY` as a bare substring (rev. 8's token) → S67 (d): the projects API stub receives a request (expected none)
- [ ] (rev. 8.1, L6) look only for the whole name `CI_REGISTRY` (drop `CI_REGISTRY_IMAGE`) → S50: the `$CI_REGISTRY_IMAGE/tools:1.2` use is skipped (expected `pinned`)

Coverage gap (human, per release): Runner-side expansion (above); a self-managed instance with
a relative URL root (derived values lack the root, D48; §6.6); settings variables that
override a pinned definition (unobservable by design; documented in the README); a real
`CI_JOB_TOKEN` fetch of another project's file (job-token allowlist; one manual job on the
owner's GitLab); readers that use only the environment (R9; unobservable by design). Rev. 3:
a real foreign-owned checkout (needs a second user; the predicate is tested); real reftable
and partial-clone repositories made by `git` (by hand once per `gix` upgrade); a downstream
project with a custom CI config path (not detectable); `nix build .#pin-toolkit-static` with
`gix` (musl static linking is untested by the evaluation; acceptance step of V1e-2; done in
V1e-2a: built, `--version` run). Rev. 4:
`check-upstream` against a real GitLab with a stale local checkout (one manual run); the
derived path for `$CI_REGISTRY_IMAGE` inside a real GitLab CI job (shared with P §13.5);
`--global-config` on a real shared runner (by hand once). Rev. 6: the Runner's expansion of a
resolve-anyway use site (`…:$TAG@sha256:<d>`, `${TAG}@sha256:<d>`, a service) in a real
pipeline (added to the manual Runner pipeline above), and Docker and Kubernetes executors
selecting the digest when a tag is also present (by hand once per release candidate). Rev. 8:
the `repo-remote-reads` prompt in a real terminal (line editing, Ctrl-C, a pager-like
terminal) and on macOS (by hand once per release candidate; the automated tests inject a
`Terminal`, P §13.5); the `registry` key against a real self-managed GitLab whose registry
is on another port (one manual run, shared with P §13.5).

---

## 11. Later steps and how the model takes them

- **Step 2, `$[[ inputs.x ]]`.** Interpolation is text substitution before merge (research
  §4). An input becomes a new definition kind: its value scalar is `spec:inputs:<x>:default`
  in the component file, or the consumer's `include: … inputs: <x>:`. `Part::Var` already
  carries any `DefId`. The plugin adds an "input" scope, evaluated per consumer, and the
  sharing rules apply unchanged. A default that consumers outside the repository may override
  is a frozen-or-caveat decision for step 2. `| expand_vars` maps to the include sink (§6.4).
  `$VAR` inside an input value composes further through job scope, which the recursive
  `Part` tree already allows. This repository's `release-image` job (S13) is the first
  fixture. Followed component files (rev. 2) give step 2 their `spec:inputs` defaults to read;
  a default in a followed file is read-only, so such an input is skipped like row 45b.
- **Step 3, composition recipes** (for example a mirror component's
  `{source_registry}/{source_image}:{source_tag}`, pinned into `source_digest`). A recipe use
  is a `Composed` over several sibling scalars plus `Computed` separators. C4's
  `{project}@{ref}` already proves the shape in step 1. The new piece is an edit that writes a
  **different** scalar from the tail: `Plan` gains `writes: Vec<(Site, String)>` (an absent
  key is inserted by a plugin-provided splice). The post-check and sharing rules cover it
  unchanged. Recipes are declared only for pull fields, never for `target_*`.
- **Helm (M8) and Actions (M9)** reuse `origin`: values `image.repository` + `image.tag`
  form a recipe, and `env:` + `${{ env.X }}` form definitions and uses. The project pass is
  already per plugin.
- (rev. 4, *owner* round 5 on Q8) **Child pipelines (V2a, planned after V1g).** A
  `trigger: include:` child takes VD52's forwarded scope: its files are this project's own
  (no fetch), evaluated with the forwarded variables bound above the child's own, so a child
  pull of the same artifact no longer blocks. Until then VD19 holds (the trigger job is a
  reader).
- (rev. 4, *owner* round 5 on Q9) **`template:` includes, later.** Through GitLab's Templates
  API on the file host (`GET /templates/gitlab_ci_ymls/:key`, anonymous), labelled
  `template:<name>`, treated as followed text under the leak guard (VD47) and the budget
  (VD54). Until then they are not followed (VD51) with the warning `include template:<name> is
  not followed in this version; variable uses of this pipeline are skipped`. `remote:` stays
  not followed (§17).

---

## 12. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Invisible readers or definitions (rev. 2): configuration the pass does not read uses a pinned variable (for example as a push tag) or redefines it | External includes are followed, so their readers block (rule 2) and their definitions merge (§6.1). What stays unseen, and how: (a) an include that cannot be read or is not followed → every variable use of that pipeline is skipped, with a warning or note (VD5, VD41); (b) (rev. 3) a local source is read at the include's ref, so only a stale fetch of a branch can differ from GitLab (the `verbose` note names the commit, VD40); (rev. 4) `check-upstream` (VD58; rev. 6: off by default, opt-in) asks GitLab first for branch-like refs; (c) consumers of an orphan template in other projects → not searched; their own value wins over the template's and a wrong digest fails the pull loudly (§7, §17); (rev. 4) the summary notes such pins (VD61); (d) child pipelines → the trigger job is a reader (VD19; V2a planned); (rev. 3) downstream `trigger: project` pipelines are followed (VD52), and one that cannot be read makes the trigger job a reader; (e) readers that use only the environment → R9 |
| R2 | A settings, pipeline or dotenv variable of the same name silently wins, so the pinned definition is dead and the row says `pinned` | README caveat; unobservable offline (research §6) |
| R3 | GitLab semantics drift (`variables: {}`, conditional includes, Psych typing, `CI_*` derivations) | frozen/skip where unsure; the CI Lint oracle per fixture (opt-in, by hand per release candidate); research tags kept in code comments |
| R4 | The run changes from per file to a project pass, and per-file error isolation could regress | phases 1–2 keep `FileError` per file; the existing `exit_codes.rs` and snapshot suites stay green (VG4) |
| R5 | Report shape change (rows move to definitions; fewer rows) surprises JSON readers | additive keys, v1 kept (Q2 closed), release notes |
| R6 | Credentials in the CI clone's `origin` URL leak | userinfo dropped at parse, a test asserts it, the URL is never stored whole |
| R7 | Size: this is an L+ milestone touching core, plugin and toolkit; following adds a fetch phase and three endpoints | split as in §15 (follow is its own part); the core types land first with both variable classes off |
| R8 | Conservative rules skip too much in real repositories (any `script` read blocks a definition; an unreadable include skips a whole pipeline) | every skip names the reader or the include. DF1 dogfooding measures it before a narrower rule is designed |
| R9 | Readers that use only the environment (rev. 2): `make release`, `./build.sh`, `docker build --build-arg TAG` or testcontainers read a partial definition such as `TAG`; with `variable-part` on (default, *owner*) the digest written into it breaks the pushed tag or version string | invisible in the files. `variable` definitions are low risk (a reader gets a valid reference to the same artifact). A definition that reads `$D` and that nothing in the files reads counts as a reader (VD36). README caveat with the hint to switch `variable-part` off; DF1 dogfooding watches for it |
| R10 | Following costs time and credentials: many repositories × many includes; private projects with no token locally | run repositories, group-folder checkouts and `sources` first (no network); one request per external file per run; only for pipelines with a `$` use or (rev. 4) a run-file definition (VD55); a failure is a warning and a safe skip; `follow = false` for offline runs; (rev. 4) `check-upstream` adds one request per branch-like followed file (VD58); (rev. 6, VD66) every remote read is off by default, so a default run makes no request for following at all |
| R11 | Followed content is untrusted input | read-only; same YAML parser plus a size and node budget (VD54); never written or logged raw; `remote:` is not followed (VD51) |
| R12 | (rev. 3, H1) A hostile repository makes the tool read a secret (a local file, a private project through the user's token) and send it in a registry request | three locks: local source paths only from trusted configuration (VD48); a local source must be a checkout of the named project (VD48, VD49); the leak guard (VD47) with the safe set of P §11. Planted violations S27, S28. (rev. 4, review H1 r3) The resolve set is repository-widenable, so: the derived own path is asked of GitLab only on the primary or a global `[hosts]` host (P PD36, S46); a followed file's addresses go only to its file host (VD59, S47); followed text reaches no output unless it was sent (VD62); in CI the global config is read only when named (P PD44). (rev. 5, r4 M1) A repository chooses no file host: its `sources` URLs apply only to addresses in its own files, and a local copy's file host is its origin host (S47 variant (a), S53). Residual: an opt-in user (`send-followed-text`) accepts the risk; the run warns whenever it is on (L5) |
| R13 | (rev. 3) `gix` dependency: build size (+860 KB), licence (`Zlib`), reftable and SHA-256 repositories unsupported, musl static build untested | one module uses it (`git::read_at`); unsupported repositories fall through to the API (VD50); `deny.toml` updated; `nix build .#pin-toolkit-static` is a V1e-2 acceptance step (rev. 4) |
| R14 | (rev. 3) Downstream modelling is approximate: a custom CI config path, `$` in `project:`/`branch:`, depth > 1 | each case reads nothing or makes the trigger job a reader (safe direction, VD52); README lists them |
| R15 | (rev. 3) The leak guard skips a lot by default: every use whose registry text comes from a component (`$REG/golang:1.26` with `REG` in a component) is skipped until the registry is trusted | the reason names `trusted-registries`; the end-of-run summary groups these skips under `trust` with the hint (P §10.6); the README shows the one-line fix |
| R16 | (rev. 4, VD58) `check-upstream` makes local runs depend on GitLab for branch-like refs: slower, rate limits, offline runs | one request per file per run (memo); an API failure reads the local copy with a warning (no extra skip); (rev. 6) off by default everywhere, an explicit opt-in (key in any layer, env, `--check-upstream`) |
| R17 | (rev. 4, VD60) `$CI_REGISTRY_IMAGE` now has a value: a wrong derived path pins against the wrong repository | the same path the trust model already uses (P §11.2); asked only on configured hosts; the job's own value in GitLab CI only when `CI_PROJECT_PATH`/`CI_SERVER_HOST` match; a wrong path fails the lookup (`unresolved`), it does not write a wrong digest; (rev. 5, r4 M3) a downstream pipeline gets X's own values, never this project's, so a shared definition is not pinned with this project's digest for X's pull (S54); (rev. 8, VD72) a wrong global `registry` key gives a wrong path: the lookups fail visibly (`unresolved`), the key is the user's own (global only, no public registry, P PD59), and a relative URL root is not modelled (§10 coverage gap) |
| R18 | (rev. 6, VD64, VD65) A resolve-anyway pin breaks what the skip protected: (a) a run-time value (settings, trigger or dotenv variable) or a later edit of the variable changes the tag, but the digest still selects the old image; (b) an image the same pipeline builds and pushes under that tag (case B) is pulled at the pinned digest, not the fresh build; (c) case E: an unseen include redefines the variable | opt-in per case and per variable (defaults off, regex anchored); the definition and every reader's text never change (post-check (c), property); (a) for edits in the files: the recorded tag (`# <tag>`) differs from the composed tag, so the next run re-pins as a normal re-pin (no moved verdict, rev. 7) and `--check` fails until then (S62); (a) at run time and (c): invisible offline, stated in the README's "Resolve anyway" section with (b), which is the user's choice per variable |
| R19 | (rev. 6, VD66, VD67) Local only by default skips more: every variable use in a pipeline whose external includes have no local copy (components on another instance, shared templates not checked out), downstream pulls without a checkout, and `$CI_REGISTRY_IMAGE` in local runs on self-managed hosts | each skip names the switch that would read it (`api-includes = false`, …) and its note shows at `verbose`; the summary counts them under `follow`/`unknown-value`; README "Remote reads" shows the one-line opt-ins; in CI the job's own values need no request; (rev. 8) the global `registry` key removes the `$CI_REGISTRY_IMAGE` case offline (VD72); a read to a host not allowed is the same kind of skip, naming the host (VD71) |
| R20 | (rev. 8, review M3, *owner* O-3) A cloned repository's `.pin-toolkit.toml` turns remote reads on, so under the default gate mode `allow` a local run sends Files API and projects API requests (with the user's token where one is bound) that the user never asked for | accepted residual risk, stated in the README (P §12.3, P R18): the reads reach only hosts the user allowed (P §9.11; a host the repository names is never enough), the token only a host it is bound to (D31), followed text only trusted registries (VD47), addresses only their file host (VD59); a `verbose` note names what the repository turned on; `ask`, `ask-once` or `deny` (P §9.10) make the user decide; in CI the job's env and argv decide anyway; (rev. 8.1, review r8 M1, M2, L7, L9) the README also says that with no host configured the primary is `gitlab.com` (D40) and how to stop reads to it (rev. 8.3.1, review r83 L3, P PD69: superseded; `gitlab.com` is not allowed by default, and the README says how to allow it, with `remote-read-paths` recommended), that a folder without `.git` below a trusted folder is gated as a repository, that an answer covers the checkout and not its content (a branch checked out later inherits it; a worktree is asked again), and that a remembered `never` holds in every mode (P §12.3, P R18); (rev. 8.3.1, review r83 L7, L8) that another multi-tenant primary (gitlab.gnome.org, salsa.debian.org, …) keeps the default and wants `remote-read-paths` or `remote-reads = false`, and that `remote-read-paths` trusts a namespace's current owner (a renamed namespace whose old name someone else registers points the paths at that user's projects; no redirect is followed, VD76) |

---

## 13. Designer's calls

| # | Decision | Reason (one line) |
|---|---|---|
| VD1 | Core models provenance (parts, sites), not artifacts; D10 refined | pin style stays format policy; only "where bytes live" is shared |
| VD2 | Context files are read, never written; edit sites there are skipped at the use site | respects the user's file selection (D60, explicit paths) |
| VD3 | `<git root>/.gitlab-ci.yml` is always a root, read as context if not walked | a subdirectory run must see the same scopes |
| VD4 | (rev. 2) Roots: `.gitlab-ci.yml`, trigger children, and every walked file that no file includes (a cycle → lowest path); their own scope. Their definitions stay pinnable when other projects consume them | no circular definition (Q5); component templates and libraries stay pinnable; consumers' own values win, readers here block |
| VD5 | (rev. 2) An unreadable local include, or an external include that cannot be read or is not followed, skips all variable uses of its pipeline. (rev. 3, M2) Uses in include entries are exempt. (rev. 6) An external include that is not read because a remote read is off counts the same (VD66); case E of §5.9 may pin chosen uses at their sites (VD64) | an unseen file may define or read any name; include entries read only computed `CI_*` values, which no include changes |
| VD6 | Definitions in a conditionally included file (local or external) are frozen | presence depends on run-time rules |
| VD7 | (rev. 2, replaced by *owner* Q1) External includes are followed: read as context, never written, when `follow` is on (default on). Rev. 1: opaque, no fetch | readers in components and shared templates must block a write |
| VD8 | Any non-target reader of a definition blocks writing it (rev. 6: still true; case B of §5.9 pins the pulls at their use sites instead, VD65) | the core cannot tell harmless from harmful readers (push tags, scripts) |
| VD9 | Uses of disabled kinds count as readers. (rev. 4, review L2) "Disabled kind" := `Policy::kind_off` (P §8.5: off for every subject of the kind); such a use is an occurrence named `(pinning off by <rule>)`, `<rule>` = the label of `decide(plugin, kind, literal, third-party)`. Rev. 3 also named a "kind service (disabled)" form; removed | a disabled kind must not change as a side effect; one name for the rule that disabled it |
| VD10 | Ignored uses count as readers; ignore matches the composed or the written value | ignore means "leave it as written" |
| VD11 | An `image-paths` entry on a definition waives rule 2 (not rule 1). **Amended (V1d2b F4, `share.rs` `rule2`):** it waives only an occurrence that reads the value the group pins: one at a use of the group (`$E` of the definition that use's scalar is), or a direct read of the edit site's definition when every use of the group reads that definition whole; an occurrence through another definition, or of the edit site when a use composes more (`other.example.com/mirror/$IMG`), always refuses. **Amended (V1d2b.T35b, security review 2b H2):** whole = structurally whole, not text-equal: every use's composed parts are one pure `Var` chain ending in the edit site's definition, whose value is exactly one `Literal` (no other `Var`, `Computed` or `Literal` on the way); both waivers (at a use, and of the edit site) require it. A `$PFX$IMG` with an empty `PFX`, or an `IMG` holding `${PFX}`, is not whole: a job that sets `PFX` reads another artifact. **Amended (V1d2b.T39c, final review 2b M1):** an `image-paths` entry on a literal definition scalar (no `$`, so no use; `Project.declared`) counts as an explicit use of the group whose edit site it is, so `docker pull $IMG` beside `image: $IMG` with `variables.IMG` declared is waived; wholeness is still required of every use. **Amended (V1d2b.T39f, spot-check S-H1):** no explicit use waives an opaque occurrence (`Occurrence.opaque`): a variable forwarded to a child or downstream pipeline (`occur::forwarding`) or the stopped scan's stand-in, which stand for readers this version does not model (VD19) | explicit user declaration (D65); a reader of another value would read another artifact's digest |
| VD12 | Use sites effective in no job are evaluated in their own scope | library templates without extenders remain useful |
| VD13 | `--update` only when the tag lies wholly in the tail leaf; else pin only | one edit site per group; same as today's non-semver fallback |
| VD14 | Whole-scalar compositions use today's `pin_inline_image`; literal-only refs use today's path | zero drift (VG4) |
| VD15 | `concurrency` bounds in-flight resolutions per plugin pass, not per file | files are no longer sequential; same default (D64) |
| VD16 | Post-check by re-running the pass on edited texts; two rounds, then fail safe | catches any sharing shape the rules miss |
| VD17 | Names set by `rules:variables`/`workflow:rules:variables` are skipped | the value depends on run-time conditions |
| VD18 | Uses reading a `parallel:matrix` name are skipped | one site cannot hold several digests; job names and `needs:parallel:matrix` repeat the values |
| VD19 | (rev. 3: child pipelines only) Child-pipeline trigger jobs are readers of forwarded variables; children skip forwarded names. Downstream `trigger: project` pipelines: VD52. (rev. 4, *owner* round 5 on Q8) Child pipelines taking VD52's forwarded scope are **planned** as milestone V2a, after V1g (§15.1); until then this rule holds | the owner asked for downstream projects; child pipelines take the same mechanism after V1 |
| VD20 | Two optional row keys, `schema_version` stays 1 | additive; existing keys keep their meaning |
| VD21 | (rev. 2) `CI_DEFAULT_BRANCH` and a self-managed `CI_REGISTRY` are unknown, in CI too. (rev. 4) `CI_REGISTRY_IMAGE` is known: VD60. (rev. 8, VD72) A self-managed `CI_REGISTRY` is known wherever the own registry path is: its `host[:port]` part; else unknown as before | `origin/HEAD` and registry hosts are guesses; CI must agree with local runs (*orchestrator*) |
| VD22 | (rev. 2) No CI-env source: predefined values are derived from `origin` and the configured hosts only. Rev. 1: CI-env values beat derived ones. (rev. 4) One exception, `CI_REGISTRY_IMAGE` (VD60), whose value is P's derived own registry path; the pass itself still reads no env. (rev. 8) `CI_REGISTRY` is derived from that same value (VD72), never read from the env | same checkout and configuration ⇒ same result locally and in CI (*orchestrator*) |
| VD23 | Server values come from the resolve-set entry matching the origin host, else from an explicit primary, else unknown. (rev. 2) This also gives `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` in component references; the spec's C3b "maps to the configured GitLab host" is amended to it | never guess an instance |
| VD24 | Parse `.git/config` (origin only, no `include`/`insteadOf`), no `git` subprocess | no runtime tools (spec §2) |
| VD25 | Edits through aliases land at the anchor's scalar | that is where the bytes are |
| VD26 | Component pins keep the written prefix (`$CI_SERVER_FQDN/…`) | G1's plan; the variable is the point |
| VD27 | Job `variables: {}` → skip until the oracle settles it | docs and source disagree (research §1) |
| VD28 | Plain scalars whose YAML 1.1 (Psych) reading differs from their text skip every use that reads them | `1.20` is `1.2` to GitLab; composing or appending would name another artifact |
| VD29 | Include globs honour `.gitignore` | ignored files are usually not committed |
| VD30 | Human suffix lists ≤ 3 use sites | readable lines; JSON has all |
| VD31 | (rev. 2, replaced by *owner* Q4) Opt-out = the `variable`/`variable-part` categories of the policy design, with `PIN_TOOLKIT_VARIABLES` and `--no-variables` as shorthands; no separate key. Rev. 1: key `variables`, no flag or env | one switch, in the rule table |
| VD32 | A conflict is `unresolved`, not a new status | JSON v1 has five statuses; exit 1 is the right signal |
| VD33 | A group's class: `literal` (tail in the use site), `variable` (the tail definition's composed value is the whole reference), `variable-part` (otherwise) | the risk depends on what the written definition holds |
| VD34 | (rev. 3, replaced by *owner* round 3 Q3) The project pass always runs; with both variable classes off, definition groups get `skipped (pinning off by <rule>)` and use-site literals (`$REG/app:1.2`) are still pinned. Rev. 2: the pass did not run, so `$REG/app:1.2` stayed `unparseable reference` | owner: a use-site pin writes no variable; one rule for every scanned reference (PD31) |
| VD35 | (rev. 3, M4) Groups are formed first, then each use is decided. All uses `off` → one `skipped (pinning off by <rule>)` row at the edit site. Otherwise an `off` use is a reader of the definitions it reads (as VD9), named `(pinning off by <rule>)`; uses of one group with different non-`off` styles → skipped, naming both | a policy-excluded use must not change as a side effect; one site holds one style; the decision needs the group's class |
| VD36 | A definition E that reads `$D` is part of the same reference iff E has ≥ 1 reader and all its readers are target uses; else E is a reader of D (no reader at all = read through the environment) | S10 pins; `PUSH_ARGS` and env-only entries (testcontainers) block |
| VD37 | A failed composition keeps the definitions it reached and blocks them | `reg/app:$V-$CI_COMMIT_TAG` breaks when `V` is pinned for `reg/app:$V` |
| VD38 | Outcome order per group: all `off` → rule 1 conflict → skips (context or followed edit site, frozen, 2b, 2, styles) → (rev. 3) leak guard | a conflict is an error in the user's files; a skip must not hide it (*orchestrator*); the guard is about the request, so it comes last |
| VD39 | (rev. 3) Source order for an external file: `sources` entry > a repository of the run whose origin is the project on that host (this one too) > (M1) a checkout directly below a trusted group folder with that origin > GitLab API (Files API at the ref; component template paths). (rev. 6, VD66) A `sources` URL only with `api-sources`, the API only with `api-includes` (`api-downstream` for a downstream root) | the user's mapping first; local before network; a sibling outside the run is still a sibling (P5 must hold) |
| VD40 | (rev. 3, H2; *owner* Q2: `gix`) Local sources are read at the include's ref from git objects in process (`gix`); the `verbose` note names directory, ref and commit. Rev. 2: the working tree | the ref is what GitLab runs; the working tree may hold any branch or uncommitted edits |
| VD41 | `follow = false` (key, `PIN_TOOLKIT_FOLLOW`, `--no-follow`; PD24) skips the variable uses of pipelines with external includes (a note, not a warning); there is no "assume they read nothing" mode | an unseen include may read anything (R1); the safe outcome is a skip |
| VD42 | Followed files are labelled `<project>[@<ref>]:<file>` in `uses` and reasons; (rev. 3) a not-followed `remote:`/`template:` include is named by its URL or `template:<name>` | the user must find the reader; there is no local path |
| VD43 | One read per file per run, shared by every pass; a pass sees that text, never another pass's writes (amended by V1a D291: a later name of one aliased file sees the bytes an earlier name wrote, so the table entry, not the first read, is the text) | pass order must not change results; G3 |
| VD44 | (rev. 3, L8) A `sources` URL must name a host of the resolve set; otherwise that project's includes are unreadable with a `follow` warning. Rev. 2: the config failed to load **Amended (V1e-2b, D682; owner, option B):** a URL of the global file or of a trusted group file may also name a host outside the resolve set that the global `[hosts]` allows for remote reads; a repository entry may not. | no new credential trust (D31, D37, D45); one stale mapping must not stop every run |
| VD45 | At most 150 external files per pass; more → unreadable (`include limit 150 reached`) | GitLab's own include limit; bounds the fetches |
| VD46 | (rev. 3) A catalog-resolved component version (`~latest`, partial) is not fetched and is unreadable; a local source no longer helps, because it is read at a ref (VD40) | its ref needs the catalog; today's C3 skips such versions too |
| VD47 | (rev. 3; *owner* round 3 Q1 and round 4; review H1 c) **Leak guard**: a group is looked up with the text of its first use that holds no followed text. If every use holds followed text, it is looked up only if its destination `location()` is in the safe set, `Trust::ours` (P §11.3; rev. 4, review L4: cited only, not restated) or `send-followed-text` is on (then one `trust` warning per run; rev. 4, L5: whenever it is on, §5.4 step 10); else (rev. 4, V-Q11) `skipped (text from <label> would be sent to <host>, which is not a trusted registry (leak guard; allow with trusted-registries, or send-followed-text to send anyway))`, `<host>` printed only when it is not followed text (VD62). The follow phase itself is not guarded: it sends only include addresses written in the file that names them, to that file's host (rev. 4, VD59). (rev. 4, review H1) The resolve set `{primary} ∪ gitlab-hosts` is **repository-widenable** (`gitlab-hosts` and `sources` URLs are repository keys): it bounds where follow requests go, never what is trusted; the derived own path is asked of GitLab only on the primary host or a global `[hosts]` host (P PD36), so a repository cannot make its own host safe | owner: opt-in with a runtime warning; safe destinations need no opt-in. Designer: group-level, so a group that one local use can resolve never needs the opt-in; `location() = None` counts as untrusted |
| VD48 | (rev. 3, review H1 a b) A local path in `[plugins.gitlab-ci.sources]` is valid only in the global config and in a trusted group config; in a repository config it is a config error of that project. A local source (any kind) must be a git checkout whose origin path is the project (and origin host the include's host, for automatic candidates). (rev. 5, r4 M1 b) A file read from it has the checkout's origin host as its file host (VD59) | a repository must not choose what local files the tool reads; a path to a non-checkout is how H1 read `~/.config` |
| VD49 | (rev. 3, designer's call per `git-lib-eval.md`) A checkout whose directory or `.git` is owned by another user is no local source (a `trust` warning), unless it is a direct child of a listed `trusted-groups` folder (V1e-2a, D648: root's checkouts count as owned) | like git's "dubious ownership" refusal; `gix` would read it with reduced trust; the user's trusted folders are the allow-list |
| VD50 | (rev. 3) Ref order for a local source: `refs/tags/R` → `refs/remotes/origin/R` → `refs/heads/R` → full 40-hex SHA; no ref → `refs/remotes/origin/HEAD`; no revspecs. Not found, reftable, SHA-256 or a missing object → the next source | tags are what includes usually pin; the remote-tracking branch is closer to GitLab than a local branch; `gix` with `sha1` cannot read reftable or SHA-256 and would miss refs silently, so they are checked explicitly |
| VD51 | (rev. 3, review M10 a) `remote:` and `template:` includes are not followed in this version: unreadable (`is not followed in this version`) with a `follow` warning. (rev. 4, *owner* round 5 on Q9) Warning text `include <label> is not followed in this version; variable uses of this pipeline are skipped`; `template:` is planned later through the Templates API (§11); `remote:` stays | not asked for by the owner; each needs its own fetcher, trust rules and tests; skipping is the safe outcome (§17) |
| VD52 | (rev. 3, *owner* round 4; details designer's) Downstream `trigger: project` pipelines are followed: X's `.gitlab-ci.yml` at `branch` (rev. 4, review L1: with `branch: B` only B, a missing B is unreadable and the trigger job a reader; without `branch` the default branch) with its includes, evaluated with the forwarded variables bound above X's own and (rev. 5, r4 M3) with X's own computed `CI_*` values (§6.3, VD60); depth 1; a custom CI path or a `$` in `project:`/`branch:` is not modelled (unreadable); unreadable or not followed → the trigger job is a reader of each forwarded name | owner: downstream reads count, a downstream pull of the same artifact does not block; depth 1 and the default path keep it small, and every gap falls to the safe side |
| VD53 | (rev. 3, *owner* round 4) **The reader rule** (§5.6), stated once: a definition is written only if every read of it, in the project's pipelines, followed includes and followed downstream pipelines, is a pull of the same artifact; another artifact → `unresolved`; any other read → `skipped`; location does not matter | one rule for local, included and downstream reads; the README quotes it |
| VD54 | (rev. 3, review L6) Followed files have a budget: 1 MiB of text and 100 000 nodes after alias and merge-key expansion (internal constants, P §7.2); over budget → unreadable (`too large`) | followed YAML is untrusted input; alias bombs must not stall a run |
| VD55 | (rev. 4, review M1) The follow phase fetches for a pipeline that has a target use containing `$` **or** a variable definition in a run file (downstream: a trigger that forwards a name defined in a run file). Rev. 3 (L10): only a `$` target use, which missed a shared template reading the consumer's variable (S44) and a downstream-only pull (S45) | a run-file definition can be written only when every reader is seen, and readers can sit in followed files the local pipeline never uses (S44, S45); without either, nothing can be written and no include changes a row (S39) |
| VD56 | (rev. 3, review L4; P PD41) JSON `uses[]` entries of followed sites carry `"external": true`; `skipped`/`unresolved` rows carry `reason_class`. (rev. 4, review L7) The class is set where the skip is created: `Skip { class, text }` in `Failed.reason`, `Definition.frozen`, `Plan.reason` (§5.2); no text-to-class table. (rev. 7, M4) The closed set gains `moved` (VD70) | a label is not a path; the end-of-run summary and JSON consumers group by class; a table drifts from the texts |
| VD57 | (rev. 3, review H2 step 3 rejected; *owner* round 5 confirmed, Q10) No working-tree fallback: when the ref cannot be read locally, the API is asked (rev. 6: only with `api-includes`, VD66); when that fails too, the include is unreadable | a warning does not undo a write made from the wrong file; the safe outcome is a skip |
| VD58 | (rev. 4, review M2; *owner* round 5; designer's calls on surface) **check-upstream.** The local copy is preferred (owner). `[plugins.gitlab-ci] check-upstream` (group/repo, as `follow`; rev. 6, *owner* O-1: the global config too), env `PIN_TOOLKIT_CHECK_UPSTREAM`, presence-only `--check-upstream` (forces on; off through key or env, T-D8). Default (rev. 6, *owner* A2): off in and outside CI (`defaults::PLUGINS`, `Some(false)`; it is a remote read, VD66); rev. 4–5: on outside CI, off in CI (`ByCi`, removed). On: a followed file at a branch-like ref (no ref = default branch; a ref matching no local tag and not 40-hex) is asked of the GitLab API on its file host first; an API failure falls back to the local copy with one `follow` warning `<project>@<ref>: read from the local copy at <commit>; GitLab could not be asked (<msg>)` (rev. 5, r4 L3: a `verbose` note instead when no credential is bound for the file host and the answer is 401/403/404). Off: local first, as VD39. Tags and SHAs: local first always. (rev. 5, r4 M1 b) For a `sources` path the file host is the checkout's origin host (VD59) **As built (V1e-2b, D670–D679, D685):** §6.1 "As built"; the flags are a pair (D680). | a stale `origin/HEAD` misses a reader that GitLab sees (M2, S48); asking upstream costs one request per branch-like file; in CI the checkout of other projects is rare and requests count, so off (owner reading); a tag or SHA cannot move |
| VD59 | (rev. 4, review H1 b c; designer's call; rev. 5, r4 M1, main) **File host.** Every followed file has one host: the host its naming include was addressed to (a project include: the naming file's host, for run files the §6.5 server; a component: its host), replaced by the URL host when a `sources` URL maps the project. (rev. 5) A repository-layer URL applies only to addresses written in the repository's own files, never to one written in a followed file (only global and trusted-group entries apply there); a file read from a local copy has the checkout's origin host as its file host (rev. 4: "a local copy does not change it"). Include and trigger addresses written in a followed file are sent only to that file's host; a nested `component:` naming another host is unreadable (`include <label> could not be read (its host is not the host of the file that names it)`; §6.1, S47, S53) | without it, a file read through a repository's `sources` URL from host H could make the tool contact any resolve-set host with addresses H chose; one host per file bounds who learns what. Rev. 5: the r4 review showed two ways a repository still chose that host (its URL for a nested address; its §6.5 server for a local copy) |
| VD60 | (rev. 4, *owner* round 5) `$CI_REGISTRY_IMAGE` = P's derived own registry path (P §11.2: gitlab.com offline; in GitLab CI the job's `CI_REGISTRY_IMAGE` when `CI_PROJECT_PATH`/`CI_SERVER_HOST` match; else the projects API on the primary or a global `[hosts]` host; rev. 6: that API step only with `own-path-api`, VD67). Computed by the caller (`Ctx::own_registry_path`) only when a file of the pass contains `CI_REGISTRY_IMAGE`, passed as `ProjectEnv.registry_image`; unknown → `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (<reason>))`. Rev. 3: never a value. `CI_REGISTRY` stays unknown on self-managed (VD21; rev. 8: known from the path, VD72). (rev. 5, r4 M3, main) In a downstream pipeline X's files the value is X's: known only on gitlab.com (offline), else unknown; no request for X; never this project's value (§6.3). (rev. 8, *owner* O-2) P §11.2 step 2b, the global `[hosts] registry` key, gives the path offline, also X's (VD72) | owner: the same path the tool already trusts; one source for the value and the trust; the pre-scan avoids a request for projects that never use it (designer's call) |
| VD61 | (rev. 4, *owner* round 5 deferred Q7; designer's call on form) Consumers of this project's definitions are not searched (§17). When definitions in files reached only from orphan roots were pinned or updated, the end-of-run summary ends with `pin-toolkit: summary: note: <n> variables pinned in files no pipeline here includes; other projects that include them are not checked: <f:l>, …` (rev. 5, r4 L5: `1 variable` for one), also when it is the block's only content; not in JSON; (rev. 5) like the whole block, not printed with the summary off or at `quiet` (P §10.6) | the user learns where the tool's view ends; JSON stays independent of the summary switch (P PA4) |
| VD62 | (rev. 4, review L3; designer's extension) **Report output.** Followed text appears in rows, reasons, JSON and the `policy` debug line only for groups that were looked up (trusted destination or `send-followed-text`). Otherwise a composed reference holding followed text is printed as written at the use site (rows, rule-1/rule-4 conflict reasons), and the leak-guard reason prints `<host>` only when the host is not followed text, else `a host named in <label>`. (rev. 5, r4 L9) The same holds for a `parse_use` error of such a group, a YAML error of a followed file and an occurrence description: they name label, line and key path, never a followed value | the guard keeps followed text (possibly a secret) off the network; it must keep it out of CI logs too |
| VD63 | (rev. 4, review L8; designer's call on the type) **One parse per group.** `Plugin::Parsed` (associated type); `parse_use(&self, u, text) -> Result<Self::Parsed, Skip>`, `location(&self, &Parsed) -> Option<Location>`, `resolve_use(&self, ctx, u, &Parsed) -> Plan` (§5.3). Property: every request a group's lookup sends goes to the host of its `location()` | the guard decided on one parse and the lookup used another; one value makes them the same by construction |
| VD64 | (rev. 6, *owner* round 6 A1: the pattern and its defaults; designer's calls: the case set, "every outcome", names matched) **Resolve anyway.** Five cases (§5.9: A different artifacts, B other readers, C definition outside the run, D definition in a followed file, E unseen include), each an on/off key and a `-match` regex in `[pin.resolve-anyway]` (P §8.10, PD48), default off and `""`. A group is resolved anyway only when every outcome the share check recorded for it is a case enabled for its variable (the definition's name; for E every name the use reads; rev. 7, M2: an unseen-include use joins its normal group by its tail definition and E is one more outcome of that group, so A–D still apply). Step 4a runs after the checks it waives and before the leak guard, which it never bypasses. Not cases: rule 4, values the run cannot know (frozen, conditional, matrix, run time, child forwarding), a computed tail, a digest already in a definition, `off` rules, the leak guard (it has its own allow-list) | the owner's general pattern for "could resolve, may break elsewhere"; requiring every outcome keeps one key from waiving a risk the user did not choose (S25 needs A and C); matching all names for E because an unseen file may redefine any of them; a case where the value itself is uncertain could make the pin select an image GitLab would not run, which no setting should allow |
| VD65 | (rev. 6; main's suggestion, checked by the designer against research §5) **Use-site form.** Resolving anyway never writes the definition: each run-file **site** of the group (rev. 7, M1: a template, anchor or `!reference` shared by jobs is one site) gets `@sha256:<d>` appended to its own scalar (`Use::splice_end`), keeping the variable (`…/app:$TAG@sha256:<d>`); class `literal`; row key `resolved_anyway` (an array of every case that applied, rev. 7, L6). The Runner's `os.Expand` ends a name at `@`, so the job runs the pinned digest. (rev. 7, *owner* H1) The pin also writes a trailing comment `  # <composed tag>` (coalesced per line), the **recorded tag**: it is the human-readable part of the pin rule, and it lets a later run tell a bumped variable (recorded tag ≠ composed tag: a normal re-pin of digest and comment) from a moved tag (same tag, other digest: the moved-tag guard's verdict, §5.7). Later runs maintain the pin as an ordinary use-site literal (`--check` fails until a bump is re-pinned; no `--update`, VD13), with or without the setting; case E is the exception (VD5 skips the use again, so the digest stays unchecked, §5.9). These pins are not classed `floating` for the guard | a definition holds one text, so it cannot carry two digests (case A) and must keep the text its readers see (case B, S5); the use site of a pull is read by nothing else; owner round 1's "pin where the value is defined" stays the rule for every variable not opted in; rev. 6 dropped the comment because "today's re-pin rule catches a changed variable", but the M4b-3 moved-tag guard turns that re-pin into a moved verdict (a block under `image-exact = "block"`) on every routine version bump, at N use sites the user cannot edit together with the version, and false alarms wear the guard down (review r6 H1); the recorded tag removes the false alarm without classing the pin `floating`, which would also silence a real move |
| VD66 | (rev. 6, *owner* round 6 A2; designer's calls: names, outcomes, layers) **Local only by default.** Every remote read made only to resolve variables has a switch, default off: `api-includes` (Files API for an include no local source serves), `api-sources` (`sources` URL entries), `api-downstream` (downstream roots), `check-upstream` (VD58), `own-path-api` (P §11.2 step 3, VD67); later `api-templates` (VD51). There is no refs API read. Off: the include or downstream is not read, with a reason naming the switch, a `verbose` note and no warning (VD5 then skips; case E may pin chosen uses). Key in every file layer, boolean env, presence-only CLI that forces on (P §9.9, PD49); (rev. 8, *owner* O-3 = yes) a repository's `true` that widens passes the personal gate, and every read goes only to an allowed host (VD71). Not switches: registry digest and tag lookups and the ref resolution of a reference being pinned, and (rev. 7, M4c) the M4b-3 Releases API list, a core lookup for the release-age guard (same host, client and credentials as the tag list, only under `--update` with `min-age-days > 0`) | owner's pattern; a note, not a warning, because the default must not warn on every run; one switch per read so a user can allow exactly one kind (e.g. `api-includes` for components but no URL entries); the hosts and credentials each read may use are bounded as before (VD59, D31, PD36) |
| VD67 | (rev. 6, *owner* A2; designer's call on the outcome) **`$CI_REGISTRY_IMAGE` local only.** With `own-path-api` off: gitlab.com derived offline; GitLab CI the job's value (no request); a local run on a self-managed host: unknown, `own registry path unknown (own-path-api = false)`, the use skipped and its definitions blocked (VD37), one `verbose` note, no `trust` warning (P PD50). The git origin gives the path but not the registry host, so it is not used alone; a per-host registry key is open (O-2; rev. 8: answered yes, the global `[hosts] registry` key gives the path offline, VD72; without it, unchanged) | the owner's default wins over round 5's "API locally"; guessing a registry host is an anti-goal (§2); the skip is the safe side |
| VD68 | (rev. 6, *owner* A3; designer's calls: no new key, what "found" and "resolved" mean) **Variables not resolved.** At `verbose` and above, one note per (site, name, reason) (rev. 7, L7; rev. 6 keyed it by (variable, reason), which left open which line a name with several definitions prints) for every name a run-file target use reads (directly or through definitions, undefined and run-time names included) whose use was not looked up: `pin-toolkit: note: {file}:{line}: ${NAME} not resolved ({reason})`, where `{file}:{line}` is the site: the name's definition when it is in a run file (a name with several definitions, e.g. a job override, gets one note per definition the use reads), else the first use site that reads it; reason verbatim (VD62 holds). A run-file definition none of whose reads the run can see (its only use is in an include that is not read, S44's default) is not **found** and gets no note: the designer's reading of the owner's "found" (a name a target use of this run reads), stated for the owner to confirm in the change log. Not in JSON; default and `quiet` output unchanged. "Configurable" = the existing `verbosity` key, env and `-v` (P PD51) | the owner wants every unresolved variable visible on request; one verbosity surface; JSON consumers already have the rows **As built (V1d-3, D422).** The notes are computed in the pass (`run/pass/notes.rs` `notes`; names through `Plugin::names_in`, memoised per definition), one per (site, name, reason); a use that is off or dropped gets its reason verbatim (L10). They are carried in `Report.var_notes` (not serialised) and printed by `crates/pin-toolkit/src/stderr.rs` `var_notes`, at `-v` only. Default output and JSON are unchanged. |
| VD69 | (rev. 7, review M1, M2, L5) **Per-site groups; case E is an outcome.** The sharing groups of §5.6 are per **site**: a template, anchor or `!reference` read by several jobs is one site, its scalar is edited once, and rule 4 (different artifacts) runs across the jobs that reach the site. A site group forms only when every group with a use at the site is dissolved (VD64). Case E (a definition in a followed file read over the API) is one more outcome of the use's own group: the checks of cases A–D still apply to it. An error in `Use::splice_end` skips only that site (`skipped`, class `policy`), not the run | one scalar cannot take two digests, so the unit of a pin is the scalar; a second path for case E would skip checks the other cases make; one bad site should not hide the others |
| VD70 | (rev. 7, review H1, M4) **Moved-tag guard interplay.** (a) The use-site pin's `# <composed tag>` comment is the recorded tag for the guard (VD65); the guard sees the composed ref (`ImageRef::canonical`), a changed tag is a normal re-pin. (b) A block-level move is `unresolved (tag moved: …)` with reason class `moved`; a warn-level move is a warning of class `moved`; `unresolved (releases: …)` is class `error` (§8, P §10.6). (c) The Releases API list is a core lookup, not a switch of VD66 (same host, client and credentials as the tag list, only under `--update` with `min-age-days > 0`); it is part of the group's `resolve_use`, so VD63's same-host property covers it. (d) The guard's settings, defaults and layers are P's (P §7.1, §8.6, §11.6); this design adds none | the guard is built by the M4b-3 milestone and must see a variable bump as a bump; a reader of the JSON must tell a possible attack from a skip; the Releases request is made only to protect the pin it is for |
| VD71 | (rev. 8, *owner* round 7 O-3 and the O-2 addition; main's calls on the gate; designer's calls on the V side) **Repository-enabled remote reads and allowed hosts.** A repository file may turn the remote-read switches on (VD66; rev. 8: "the five switches"; rev. 8.1, review r8 L4: every switch of P's `REMOTE_READ_SWITCHES`, the five today and `api-templates` once built), and so (rev. 8.1, M2) may a loose project's own root file below a trusted folder, which the gate treats as that project's repository file (P §6.1, §9.10). The toolkit applies P's gate (P §9.10, PD56, PD57) before the project's pass, once per project, and hands `ProjectEnv` the switches **after** it: a repository `true` not applied arrives `false`, with the rows and reasons of the switch off. The pass and the plugins never touch a terminal and never read the state file. Each read also needs its host in `ProjectEnv.remote_read_hosts` (P §9.11, PD58: the primary GitLab host unless its entry says `false` or it is a shared SaaS host (rev. 8.3, P PD69: `gitlab.com`), plus global `[hosts]` entries with `remote-reads = true`, each narrowed by its `remote-read-paths`, rev. 8.3, VD75): `api-includes` and `check-upstream` the file host (VD59), `api-sources` the URL's host, `api-downstream` X's file host, `own-path-api` the origin host. Not allowed → the read is not made, as if off, reason `… (<local>; remote reads to <host> are not allowed)` (`check-upstream`: local copy first), a `verbose` note, class `follow`; the switch is tested first (rev. 8.3, VD75: a host with `remote-read-paths` and a project path outside them gives `… remote reads to <host> are not allowed for <project path>)`). The prompt, its hint and the gate's lines are stderr only; human stdout and JSON rows depend on the gate's outcome alone | the pass stays pure over its inputs (§3), so one place decides and tests inject a terminal there; an outcome that reads like "off" keeps the rows of a declined run equal to a default run; the host test bounds where a repository-enabled read can go to hosts the user named or the primary the user already chose (D40); a prompt that changed stdout would break `--json` consumers |
| VD72 | (rev. 8, *owner* round 7 O-2 = yes, reopening Q3; designer's calls on `$CI_REGISTRY`, the downstream path and the pre-scan) **Own registry path offline; `$CI_REGISTRY`.** P §11.2 step 2b (global `[hosts."<gitlab host>"] registry = "<host[:port]>"`, after the CI step, before the projects API) gives `$CI_REGISTRY_IMAGE` = `<registry>/<origin path lowercase>` offline on self-managed GitLab. `$CI_REGISTRY` = the `host[:port]` part of the pipeline's derived own path wherever it is known (gitlab.com: `registry.gitlab.com`, as before; self-managed: steps 2, 2b or 3); else unknown, `self-managed registry host` (VD21). No new `ProjectEnv` field: `vars` cuts it from `registry_image`. A downstream X's path also comes from step 2b with the key of X's file host (offline), never from step 2 or 3 (VD60 rev. 5). The caller's pre-scan also looks for `CI_REGISTRY` (rev. 8: the bare token `CI_REGISTRY`, which also matched `CI_REGISTRY_IMAGE`; rev. 8.1, review r8 L6: both names, each as a whole name, no `[A-Za-z0-9_]` byte before or after it, §5.4 step 2b, S67 (d)) | GitLab formats `CI_REGISTRY` as `<host>[:<port>]` and `CI_REGISTRY_IMAGE` as `<host>[:<port>]/<project path>`, so one source keeps both consistent; a host the user states is not a guess (§2); step 2b is offline, so X needs no request; a `$CI_REGISTRY` use with `own-path-api` on is worth the same one request; (rev. 8.1) the bare token also matched `CI_REGISTRY_USER` and `CI_REGISTRY_PASSWORD` in `docker login` scripts, so with `own-path-api` on almost every pipeline that pushes made the request; a script's own `$CI_REGISTRY` still counts, because scanning only target uses would need the pass's expansion before the pass (a target can read it through a variable), and such a script usually names `$CI_REGISTRY_IMAGE` too, which has counted since rev. 4 |
| VD73 | (rev. 8, *owner* round 7 L10; designer's call: no new switch) **Use-site pins are configurable as designed.** Every use-site pin comes from a setting the user controls: a resolve-anyway pin from a case key or regex (§5.9, default off, P §8.10); a use-site literal (VD34) from `where = "literal"` rules (P §8.2). The corner that a `literal` rule cannot tell a maintained resolve-anyway pin from a plain literal reference is deferred (§17); the README says to remove such digests by hand | the owner's request is already met; a new selector would be a new `where` value, which P can add later without breaking configs (PD17); no case has asked for it |
| VD74 | (rev. 8.3, report item 10, K decision 19, D108) **Names only in `sources` notes; URL validation.** The notes that a `sources` entry is not used or is not a checkout name the entry and its layer (`sources entry <P> (<layer> config)`), never its URL or directory; `config show` shows the value on request. A `sources` URL is validated like a helm alias: no userinfo, query or fragment; a URL that fails is a config error of its file's projects, naming the key and layer. (V1e-1b, D576) No `sources` note (`-v`) names a URL host or path from followed text or from a `sources` URL; a `-v` variable note can show the label of a file read through a URL (a nested `local:` of it, e.g. `jdoe-private/ci-lib@v1.0:inner.yml`; the N2 class, accepted, wording only); the host-not-allowed note names a host from the user's config in `host_key` form | the K echo rule is one rule for every message (K decision 19); a URL can carry a credential and a path a user name; a URL is not a host name, so echoing it after validation (as validated host keys are echoed) is the wrong evidence |
| VD75 | (rev. 8.3, *orchestrator call*, owner may veto; P PD70) **`remote-read-paths` on the V side.** `ProjectEnv.remote_read_hosts` maps each allowed host to an optional list of project-path prefixes. A read to an allowed host with a prefix list is made only when the project path it names is covered: the included project (`api-includes`, `check-upstream`), X (`api-downstream`), the project of a `sources` URL, the origin path (`own-path-api`). Matching is on whole path segments, case-insensitive as GitLab compares paths (`acme` and `acme/` cover `acme/app` and `acme/team/app`, not `acme-evil/app`). Not covered → as a host not allowed (VD71): the read is not made, a `verbose` note naming the host and the project path, class `follow`. The `$CI_REGISTRY_IMAGE` derivation is not narrowed by it except through `own-path-api`. (rev. 8.3.1, review r83 M2; orchestrator: every remote read) **The compared path is the sent path:** each read's project path is parsed once into ASCII segments `[A-Za-z0-9_.-]+` (no `.`, `..`, empty segment or `%`); a path that fails is not read (`invalid project path`, a `verbose` note, class `follow`); the parsed value is matched (ASCII case folding, `eq_ignore_ascii_case`) and is the value URL-encoded into the request; a `sources` URL's path is checked as written at validation (VD74). Redirects: VD76 | on a shared host an allowed host would still mean every project of the SaaS; the path test sits at the same place as the host test, so the pass stays pure and one function decides |
| VD76 | (rev. 8.3.1, review r83 H1; *orchestrator call*: every remote read; P PD71) **Remote reads never follow redirects.** The Files API reads (`api-includes`, `api-sources`, `api-downstream`), the projects API read (`own-path-api`) and the `check-upstream` reads are made with redirects off, on every host, with or without `remote-read-paths`. A 3xx is not read: `Err("is not read (<local>; project moved)")` (the other forms as VD71's), a `verbose` note of class `follow`, no warning, no second request; `check-upstream` reads the local copy. The core lookups of the reference being pinned (registry, ref resolution of a pinned `project:`/`component:`, the Releases API) keep the spec's D71 redirect policy | GitLab answers a renamed or transferred project with a same-origin 301 to `/api/v4/projects/<id>/…`, which D71's GitLab client follows; the path test of VD75 would pass on the old path and the read would return the new owner's file, and the id-only target cannot be tested again. A core lookup's answer is a digest or SHA the user reviews in the diff, and following a renamed project's redirect keeps pinned references working, so it keeps D71. Rejected: follow and re-test `path_with_namespace` (one more request per read, a second code path) |

When merged into the spec, VD1–VD76 (rev. 8.3.1; rev. 8.3: VD1–VD75; rev. 8: VD1–VD73; rev. 7: VD1–VD70) get D-numbers after D73 (G1) in merge order (rev. 5, r4 L7:
P's PDs merge first, because M-D…M-G land before V1, so the VD block starts after them; rev. 4
said D74 onward), and the owner's calls in this document are recorded with "By: owner".

---

## 14. Open questions

All six questions of revision 1 are closed (*owner*, round 2):

- Q1. Definitions that unseen configuration may read. **Closed:** external includes are
  followed (default on, `follow`); an include that cannot be read skips its pipeline's
  variable uses with a warning; orphan files consumed by other projects stay pinned (VD4,
  VD5, VD7, VD39–VD46; §12 R1).
- Q2. JSON schema. **Closed:** `schema_version: 1` with additive keys (VD20).
- Q3. Keys for a self-managed `CI_REGISTRY` and a relative URL root. **Closed:** not now; a
  registry-host mapping next to `gitlab-hosts` if a request comes.
- Q4. Opt-out surface. **Closed:** the `variable`/`variable-part` categories, plus
  `PIN_TOOLKIT_VARIABLES` and `--no-variables` as shorthands (VD31, VD34).
- Q5. Custom CI config path. **Closed:** no `pipeline-roots` key; roots defined without
  circularity (VD4).
- Q6. Order with G1. **Closed:** G1 first, as its own milestone, literal hosts only; V1 adds
  the computed host; V1's baseline is the commit V1a starts from, which contains G1 and the
  M-P/M-O/M-C snapshot changes (§15.1; rev. 5, r4 M2; rev. 4 said the G1 merge commit, which
  the M-milestones' intended snapshot changes contradict); V1c replaces G1's `skipped
  (templated host)`, §6.6.

Round 3 and 4 (*owner*) closed the rev. 2 watch list: VD34 is replaced (use-site pins stay,
owner Q3), VD40 is replaced (read at the ref with `gix`, owner Q2), VD41 stays.

Closed in revision 4 (*owner* round 5 accepted every recommendation of `open-questions-r3.md`):

- Q7. Consumers among the run's other repositories: **deferred** (§17); the end-of-run
  summary notes definitions pinned in files no pipeline here includes (VD61).
- Q8. Child pipelines through VD52's forwarded scope: **planned** as V2a after V1g (VD19,
  §11, §15.1).
- Q9. `template:` includes: **later**, through the Templates API with the leak guard (§11);
  until then not followed, with the clearer warning (VD51, S40). `remote:` stays not followed.
- Q10. No working-tree fallback: **confirmed** (VD57).
- Q11. `send-followed-text`: **name kept**; the reason text names host, label and both
  remedies (VD47, row 61, S28).

Closed in revision 6 (*owner* round 6): **O-1 = yes**: `check-upstream` may be set in the
global config (§9, P §9.8, §11.6); its default is now off everywhere (A2, VD58, VD66).

Closed in revision 8 (*owner* round 7):

- **O-3 = yes**: a repository file may turn the remote reads on, behind the personal gate
  `repo-remote-reads` (allow | ask | ask-once | deny, default `allow`; P §9.10, PD56, PD57;
  VD71). The review's M3 is a stated residual risk (R20, README), not a config error.
- **O-2 = yes, global only**: `[hosts."<gitlab host>"] registry` (P §11.2 step 2b, PD59;
  VD72), which reopens and answers Q3 for the registry host (the relative URL root stays
  unmodelled). Owner addition: an allow-list of hosts for remote reads (P §9.11, PD58; VD71).
- **L10**: both readings confirmed; use-site pins are configurable as designed (§5.9, VD73).

No owner question of this document is open after revision 8; §18 lists the designer's calls
of revision 8 for the owner's veto.

Open for the owner after revision 6 (closed in revision 8, above; kept for the record):

- **O-2** (A2 vs. the closed Q3). With `own-path-api` off, a local run on a self-managed host
  cannot know the own registry path, so `$CI_REGISTRY_IMAGE` uses are skipped and the leak
  guard has no default trusted destination there (VD67). The git origin gives the project
  path but not the registry host. Should the global `[hosts."<gitlab host>"]` table get
  `registry = "<host[:port]>"`, so that the own path is `<registry>/<origin path,
  lowercased>` offline? Q3 was closed with "not now; a registry-host mapping next to
  `gitlab-hosts` if a request comes", so this would reopen it. *Recommendation*: yes, global
  only (the value makes a registry trusted, as `[hosts]` binds tokens). Until the owner
  answers: not designed in; `--own-path-api` or a CI run are the remedies. (rev. 7: the review's recommendation and what changes were in §18, commit `88057c6`.)
- **O-3** (A2, layers). May a repository file turn a remote read on? Designed: yes (P PD49),
  like `follow`; a repository already chose its resolve set before rev. 6, and the hosts
  and tokens each read may use are bounded as before. Alternative: personal layers only
  (global, trusted group, env, CLI), so a cloned repository can never make a local run use
  the network; CI jobs would then set env. (rev. 7: the review recommends the alternative;
  rev. 7's §18, commit `88057c6`, had what changes. Designed: yes, until the owner answers.)

Open after revision 5 (closed in revision 6, above; kept for the record):

- **O-1** (r4 L4, the review's optional owner question). Should `check-upstream` ("ask GitLab
  first for branch includes", VD58) also be settable in the personal global config? Today
  it can be set per repository, per trusted group folder, with `PIN_TOOLKIT_CHECK_UPSTREAM`
  or with `--check-upstream`, but not in the global file (P §9.8, §11.6), although it is a
  personal network preference. *Recommendation*: yes. Add `[plugins.gitlab-ci]
  check-upstream` to the global file's schema next to `[plugins.gitlab-ci.sources]` (rev. 3
  added only that table to `GlobalFile`); it is the lowest file layer, so a group or
  repository value still overrides it, and env and CLI override all. It widens no leak:
  the requests go to the same file hosts as the API fallback, under the same credential
  rules, and in CI the global file is read only when named (P PD44). Cost: one key in the
  global schema, one row in P §11.6, one `config show` origin. Until the owner answers,
  the design stays as written (not global). (rev. 6: answered yes.)

Revision 4's designer's calls (VD58–VD63 and the forms marked "designer's call" in P
PD44–PD47) are listed in the change log for the owner to check; revision 5's are marked
*designer* in its change log (R5-4's "no API step for X", R5-5, R5-7); revision 6's are
marked in VD64–VD68 and P PD48–PD51; revision 7's are VD69, VD70 and the marked parts of VD65, VD68 (P PD52–PD55); revision 8's are listed in §18 (VD71–VD73, P PD56–PD59).

---

## 15. Left to the builder

- Module layout inside `pin_core::origin`, `pin_gitlab_ci::{pipeline, vars}`. The merged-tree
  representation, provided every scalar keeps its `Site`.
- The `yaml::tree` API shape (§5.8 fixes only the capabilities and the span equality with
  `scan`).
- The exact Psych typing table (VD28), verified with Ruby and frozen in a test.
- The `.git/config` parser details within VD24.
- The DynPlugin object-safe signatures, and how `run_project` replaces `run` in pin-toolkit
  (`run_mode`), including building `ProjectEnv` (`gitlab_explicit` from the D40 chain).
- Reason texts not fixed in §6.8. Fixed texts stay verbatim, because snapshots and users read
  them.
- `GitLabClient::file_raw(project, ref, path)` (URL-encoding, size cap of VD54), within §5.4
  step 2b.
- `git::read_at` internals within VD50 (rev. 3); whether `git::origin` moves onto `gix`'s
  config parser, provided the userinfo test holds.
- (rev. 4, review L7) No `reason` → `reason_class` table: every skip is created as
  `Skip { class, text }` (§5.2, VD56); the builder picks the class at each creation site from
  P §10.6's closed set and examples.
- (rev. 5, r4 L3, second part) Whether a `check-upstream` 404 for the **file** (the project
  exists upstream, the file does not at that branch) should still fall back to the local
  copy. The design falls back on every failure (VD58). The builder may tell the two 404s
  apart only if the Files API does so reliably (the response body names `File` or
  `Project`); then a file-404 may skip the fallback and make the include unreadable (the
  safe side, VD5), with a test for each case. Otherwise keep the fallback. **Closed (V1e-2b,
  D675):** the fallback is kept; only the error body names the missing part, which is not read.
- (rev. 5, r4 M1) How `ProjectEnv.sources` keeps, per project, both the nearest entry and the
  nearest non-repository entry (§5.3), provided a repository-layer URL never serves a want
  with `in_followed_file`.
- (rev. 6) How step 4 records every outcome of a group (a list in VD38's order, or a bit
  set), how `Failed.as_seen` is computed without a second composition pass (answered in V1e-1c, D487: `finish_seen` in the plugin, no second pass), and
  `Use::splice_end` for block scalars (`|`, `>`: the end of the last content line, before
  the line break), provided S61 and the splice tests hold. (rev. 7) How `recorded_tag`
  reaches the decision (a field of `Parsed` or an argument of `resolve_use`), provided
  S62's variants hold.
- (rev. 6) Where `Policy::anyway` compiles the `-match` regexes (once per layer at config
  load, P §8.10), and the exact verbose-note wording of VD66's notes beyond the texts fixed
  in §6.1, §6.3 and §8.

### 15.1 Milestone order (rev. 3, review M6; rev. 4; authoritative for both designs)

M4b-2 (component/include `--update`, version-comment verify; plan `docs/plans/m4b2-component-updates.md`, §I there) lands before V1a, so V1's baseline already contains its behaviour (re-pin of pinned refs from comments, version appended after an existing comment). V1c's computed host goes through the same host gate → `decide_ref` path.

(rev. 7, M4) M4b-3 (the moved-tag guard, Releases API dates and the undated fallback; plan `docs/plans/m4b3-moved-tag-guard.md`, branch `m4b3`) also lands before V1a, so V1's baseline contains it. This design depends on it in three places: the moved verdict sees the composed reference (`ImageRef::canonical`, §5.7); V1d's recorded tag keeps a variable bump from looking like a moved tag (S62, VD65); and M-C migrates its settings (P §8.6: `[moved-tags]` (rev. 8.2; was `[moved_tags]`), `[release_age] releases` and `undated` (now `[pin] release-age-*`), `--accept-moved`) and moves its defaults into P §7.1. M-O extends its `-v` and `PIN_TOOLKIT_VERBOSITY` instead of adding them (P §17).

One order for this design and the policy design; each milestone is green on its own and
names the scenarios that accept it (S = this design §2, PT- = P §13.2). G1 first (*owner*,
Q6). V1's zero-drift **baseline** is the commit V1a starts from (rev. 5, r4 M2; rev. 4 said
the G1 merge commit, rev. 3 the commit V1a starts from, `fda6286` before that). That commit
contains G1 and the intended snapshot changes of M-P, M-C and M-O (JSON `projects`,
`warnings`, `reason_class`, the stderr summary, the old keys removed), and M-G's when it
stays before V1a ("M-P/M-O/M-C" elsewhere in this design means: whichever of M-P…M-G precede V1a); VG4 and S14 compare against its output, which already reports a `$`-host
component as `skipped (templated host)`. Rev. 4 splits V1e into
V1e-1 (following over the API, with every output bound) and V1e-2 (local sources), and plans
V2a after V1g. (rev. 6) Each setting lands with the milestone that first reads it:
`own-path-api` M-C; `[pin.resolve-anyway]` (cases A–C) and the A3 notes V1d; `api-includes`,
`api-sources` and cases D and E V1e-1; `check-upstream` off and global V1e-2;
`api-downstream` V1f. Between V1e-1 and V1e-2 a default run reads no external file at all
(no local sources yet, the API off), which is the safe side. (rev. 8) The global `[hosts]`
keys `registry` and `remote-reads` land with M-C (step 2b and the host test for
`own-path-api`); the gate `[repo-remote-reads]`, its prompt, hint and state file with the new
M-R after M-O (P §17); each later switch goes through M-R's gate and §9.11's host test in the
milestone that adds its read (V1e-1, V1e-2, V1f). Until M-R lands only `own-path-api` exists,
and the default `allow` is the behaviour before the gate, so no milestone opens an unsafe window.

| # | Milestone | Scope | Needs | Accepted by |
|---|---|---|---|---|
| 1 | G1 | C3b discovery of `component:` (root key and `include: - component:` item) with a literal host; a `$`-host component (`$CI_SERVER_FQDN`, `$CI_SERVER_HOST`, `${CI_SERVER_FQDN}`) is `skipped (templated host)`, no client, no request (G1's D73; `docs/plans/g1-include-components.md`, branch `g1`; `ci/smoke/pins.yml`, `smoke.sh` per the spec's §14.1 DF1 note) | — | the G1 plan's checks |
| 2 | M-D | P §7 defaults module, the constants of P §7.1 for the settings that exist (pure refactor); rev. 4: each later setting's constant lands with the milestone that reads it (P §17) | G1 | PT-D1; snapshots unchanged. **Built** (branch `mdp`, D156–D160) |
| 3 | M-P | P §5 projects; per-project config errors (PD5); no re-walk (PD4) | M-D | PT-P1–PT-P13. **Built** (branch `mdp`, D161–D182) |
| 4 | M-C | P §8 without §8.7: `[pin]`, rules, closest layer first, `whose`, `trusted-registries` (global/env/cli layers), derived own registry path (needs `pin_core::git::origin`, VD24, which moves here from V1e), `trust-gitlab-registry`, `--pin`, old keys removed, styles `digest`/`off`. Rev. 7 (M4): the migration rows and layers for M4b-3's `[moved_tags]` (rev. 8.2: `[moved-tags]`), `[release_age] releases`/`undated` and `--accept-moved` (P §8.6, §11.6), M4b-3's defaults in P §7.1. Rev. 4: projects API only on the primary or a global `[hosts]` host (H1, PD36), `pin.own` (PD45), `pin_core::registry_host::canonical_host` and the extended `PUBLIC_REGISTRIES` (PD47), `Ctx::own_registry_path`. Rev. 6: `own-path-api` (P §9.9, PD50; key, env, flag, the note), default off. Rev. 8: the global `[hosts]` keys `registry` (P §11.2 step 2b, PD59) and `remote-reads` (P §9.11, PD58; the host test for `own-path-api`), `token-env` optional; rev. 8.3: `remote-read-paths` and `SHARED_SAAS_HOSTS` (P PD69, PD70, P §17); the Home-Manager module's strict host submodule gains `registry` and `remote-reads` (P PD61) and (rev. 8.3.1, review r83 L6) the typed `remote-read-paths` option (P §17, PD61, PD70); the project-path parser and the `own-path-api` projects API read with redirects off (VD75, VD76, P PD71) | M-P | PT-C1–PT-C7, PT-C10–PT-C20, PT-C22 (`own-path-api` part), PT-C23, PT-C24, PT-C25 (`own-path-api` part), PT-C32 (M-C part), PT-C34. **Built** (M-C, branch `mc`, D183–D214) |
| 5 | M-O | P §10: verbosity (rev. 7: extends M4b-3's `-v`/`PIN_TOOLKIT_VERBOSITY`, adds `quiet` and the global key), diagnostics, JSON `warnings` (with `class`, rev. 7: `moved`), `reason_class` (from `Skip`, VD56; rev. 7: `moved` for M4b-3's block rows), end-of-run summary including its note line (VD61; fed from V1d) | M-C | PT-V1–PT-V12 **Built** (branch `mo`, D215–D242; the note line is a hook, fed from V1d) |
| 5a | M-R (rev. 8) | P §9.10: `[repo-remote-reads]` (`mode`, `allow`, `deny`; env `PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads`; the error in repository files), the widening fold over the remote-read switches (only `own-path-api` exists yet), the `Terminal` seam, prompt, hint, state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`, the gate's notes and warnings, `config show` lines; the Home-Manager module's typed `repo-remote-reads` options and their check cases (rev. 8.3, R8.3-2; P §17, PD61) and README example; README "Remote reads" residual-risk text (P §12.3, R20); (owner round 7 addition, PD60) `state export`, `state prune`, the `config show` notice, the hint's `state export` line; (rev. 8.1) P §9.10's revised decision order (an env or CLI `deny` over `allow` entries; the state file read in every mode outside CI, a remembered `never` in every mode), the fold over `REMOTE_READ_SWITCHES`, the loose-project gate (its PT-C26 variant with M-G) | M-O, M-C | PT-C26–PT-C28 (group-file variants with M-G), PT-C29–PT-C31, PT-C32 (M-R part). **Built** (branch `mr`, D243–D279; the group-file variants wait for M-G, D263) |
| 6 | M-G (**Built** 2026-12-09, branch `mg`; close-out in the main spec §14.1) | P §6 group config: `trusted-groups`, CI rule, `group-config-in-ci`, list replacement, owner check; trust keys from the group layer (P §11.6). Rev. 4: global config in CI only when named (PD44, `--global-config`), a loose project's root file in a trusted folder as group layer (PD46), `pin.own` from the group layer. V1a–V1e-1 do not need it; it may move to just before V1e-2. Rev. 8: refuses `[repo-remote-reads]` in group files; PT-C26's trusted-group variants (rev. 8.1, M2: with the loose-project variant: a loose root file is gated as that project's repository file, P §9.10) | M-O | PT-G1–PT-G16 |
| 7 | V1a | `yaml::tree`, `origin` types (with `Skip`, VD56), `run_project` per project then plugin, zero drift against the commit V1a starts from (rev. 5, r4 M2) **Built** (branch `v1a`, D280–D293). | M-O (rev. 4, review nit: M-G may move later) | S14, S15, VG4 property |
| 8 | V1b | pipeline files, roots, local includes, merge, structure (§6.1 local part, §6.2) **Built** (branch `v1b`, D294–D318). Core of D294: §6.3 steps 2–3, `read_binding`, the lexer for `$NAME`, `${NAME}` and (in definitions and include paths) `%NAME%`, `compose` with cycles and the budget, include paths against `Computed`; hooks (a)–(e) for V1c | V1a | §6.8 rows 1–12, 20, 26–29, 40–42, 46, 47 (pipeline unit) |
| 9 | V1c | scopes, expansion, predefined values (no env), `$CI_REGISTRY_IMAGE` through `Ctx::own_registry_path` (VD60; rev. 6: with M-C's `own-path-api`, VD67), include entries with the computed component host, which replaces G1's `skipped (templated host)` in both forms; (rev. 8) `$CI_REGISTRY` from the derived path and the pre-scan for `CI_REGISTRY` (VD72; step 2b from M-C; rev. 8.1, L6: both names as whole names) **Built** (branch `v1c`, D319–D346; pipeline unit; the S-scenarios move to V1d; nothing is wired, D295) | V1b (extends V1b's `vars` core, D294: the hooks (a)–(e) and the kept signatures; V1b L11, orchestrator 2026-11-26: V1c is accepted at pipeline-unit level, since nothing is wired before V1d (D295); its end-to-end scenarios move to V1d) | pipeline unit: rows 13–15, 21–25, 30–39, 48, 67, 85, 89, 90; the scenarios S6, S8, S9, S13, S26, S50 (with `--own-path-api`), S65, S67 (a), (c), (d) are accepted through the binary in V1d |
| 10 | V1d | grouping, classes, per-group decisions (VD35), sharing (VD36–VD38), routing, one parse per group (VD63), post-check, rows, `variable`/`uses` keys, orphan-root note (VD61); (rev. 6) step 4a resolve anyway, cases A–C (§5.9, VD64, VD65; P §8.10 keys, `regex`), `Use::splice_end`, `resolved_anyway`, the A3 notes (VD68); (rev. 7) per-site groups (M1), the recorded tag and its comment (H1, S62), `Use::recorded_tag`, the `splice_end` skip (L5) | V1c, M4b-3 | S1–S5, S7, S10–S12, S16–S20, S25, S35, S51, S55, S56, S58, S61 (a, b, d, e, f), S62, S66; rows 16–19, 35b, 44, 45, 49–57, 65, 66, 72, 76–78, 81, 86; PT-C21, PT-V13; plus V1c's scenarios S6, S8, S9, S13, S26, S50, S65, S67 (a), (c), (d) (V1b L11) | **V1d-1 built** (branch `v1d`, D347–D379, zero drift: the model and the contract, tested at unit level (`share`, `Overlay`, `splice_end`, `recorded_tag`, `FsFiles`, `project()`; T41, T42 model acceptance); nothing is wired. The binary-level scenarios and rows move to V1d-2 and V1d-3, `docs/plans/v1d-outline.md` §4). V1d-2a built (branch `v1d2`, D380–D391; `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §14.1 "V1d-2a close-out"): entry gates, decision 7, budget units, settings and plugin plans, unwired; the pass is V1d-2b. **V1d-3 built** (branch `v1d3`, D410–D438, T0–T44; the close-out is the main spec §14.1 "V1d-3 close-out"; as built: §5.4 steps 4a, 6, 7, §5.7, §5.9, VD68) |
| 11 | V1e-1 | follow over the GitLab API: `externals`, Files API (`file_raw`; rev. 8.3.1: redirects off, a 3xx is `project moved`, VD76; the project path parsed once, matched and sent, VD75), `sources` URL entries (rev. 5: repository-layer URLs only for wants without `in_followed_file`), file host (VD59), budget, warnings, VD55 (rev. 4), leak guard (VD47), `send-followed-text` with its warnings (L5), report rule (VD62, rev. 5 with L9). (rev. 5, r4 L8) No local path is read: a repository-layer local path is already S27's config error; a global or group local path is ignored with a `verbose` note until V1e-2. (rev. 6) `api-includes` and `api-sources` (VD66; default off, so every API scenario names its switch), the `is not read`/`is not used` notes, `Failed.as_seen`, resolve-anyway cases D and E (rev. 7, M2: E as one more outcome of the use's group; `<local>` reasons, L2). **V1e-1a built** (branch `v1e1`; D441–D470, D501–D513, D544–D565 in the main spec §12; plan `docs/plans/v1e1a-follow-api.md`; main spec §14.1 "V1e-1a close-out"; **V1e-1b built** (branch `v1e1b`; D471–D485, D575–D578 in the main spec §12; plan `docs/plans/v1e1b-sources-urls.md`; main spec §14.1 "V1e-1b close-out"; README as built at T35). **V1e-1c built** (branch `v1e1c`; D486–D500, D610–D619 in the main spec §12; plan `docs/plans/v1e1c-cases-de.md`; main spec §14.1 "V1e-1c close-out"; README as built at T32; cases D and E, S59, S60, S61 (c), rows 79, 80 live; V1e-1d and V1e-2 not built) | V1d, M-C, M-O, (rev. 8) M-R | S22–S24 (with their default variants), S27, S28 (with its rev. 5 variant), S29, S30, S34, S39, S40, S42 (default variant), S43, S44, S46, S47 (with variant (a)), S52, S59, S60 (with its rev. 7 variants), S61 (c), S63; rows 43–43c, 45b, 61–64, 68, 70, 71, 73, 79, 80, 82, 83; the H1 planted violations (rev. 3 and S46), rev. 5's M1 a and L9, rev. 6's A2 ones for `api-includes` and case E; PT-C22 (its two switches); (rev. 8) `api-includes` and `api-sources` through M-R's gate and the host test (VD71): S68, S69 (a)–(c); rows 91, 92; rev. 8's O-3 and host-test planted violations; PT-C25 (its reads) |
| 12 | V1e-2 | **V1e-2a built** (local sources, D640–D669, D695–D710). **V1e-2b built** (`check-upstream` and the widening of VD44, D670–D687). local sources: `sources` paths (VD48; rev. 5: file host = the checkout's origin host), run repositories, `group_dirs`, `git::read_at` with `gix` (VD40, VD50), ownership (VD49), check-upstream (VD58; rev. 8.3.1: its API reads with redirects off, VD76; rev. 5 with L3's note; rev. 6: default off everywhere, settable in the global config); `cargo deny check`; `nix build .#pin-toolkit-static` | V1e-1, M-G | S21, S31–S33, S41, S42, S48, S49, S53, S64; row 74; the H2 planted violations, rev. 5's M1 b, rev. 6's `ByCi` and `api-sources` ones; PT-C22 (`check-upstream`); (rev. 8) `check-upstream` through the gate and the host test: S69 (d) |
| 13 | V1f | downstream `trigger: project` (VD52, with L1's `branch` rule; rev. 5: X's own computed values, §6.3; rev. 6: `api-downstream`, VD66; rev. 8: `api-downstream` through the gate and the host test, X's path from step 2b, VD71, VD72) | V1e-2 | S36–S38 (S38 with its default variant), S45, S54, S57, S67 (b); rows 58–60, 69, 75, 84, 91 (downstream); rev. 5's M3 planted violation, rev. 6's `api-downstream` one, rev. 8's downstream-path one; PT-C22 (`api-downstream`) |
| 14 | V1g | owner-example fixtures, oracle (opt-in), README variables section (rev. 6: with P §12.3's "Resolve anyway" and "Remote reads" sections), spec amendments (§16); (rev. 8) README: use-site pins are configurable (§5.9, VD73), the `registry` key, the host allow-list and the gate in "Remote reads" | V1f | full S1–S69 suite (S63 over every fixture); one recorded oracle run |
| 15 | M-H | P §12: `--help` notice, `pin-toolkit man` (clap_mangen), man page in the Nix package and dist, README "Leak guard" and trust sections | V1e-1 | PT-H1–PT-H4 |
| 16 | M-V (optional, last) | P §8.7 `style = version`, exactness only | M-C | PT-C8, PT-C9 |
| 17 | V2a (planned, after V1) | child pipelines (`trigger: include:`) through VD52's forwarded scope (VD19 rev. 4, *owner* round 5); a short design addendum (scenarios, planted violations) precedes the build | V1g | its addendum's scenarios |

---

## 16. Amendments to the main spec (on acceptance)

| Spec section | Change |
|---|---|
| §2 Goals/anti-goals | add VG1–VG6 and the anti-goals of §2 here |
| §4 C1/C2 | `$VAR` → resolved per §6.8 (was `skipped (unparseable reference)`) |
| §4 C3b/C4 | computed `CI_*` in include entries (§6.6). C3b's "`$CI_SERVER_FQDN`/`$CI_SERVER_HOST` host maps to the configured GitLab host" becomes "is computed as in VD23 (resolve-set entry matching the origin host, else an explicit primary, else unknown → skipped); the variable text is kept"; G1 itself handles literal hosts only and reports a `$`-host component as `skipped (templated host)` (G1's D73), which V1c replaces in both forms (§6.6); V1d-2b (D409) replaces it through the model's entry uses in both forms, and the per-file text stays only where the pass does not run (off Unix, D393) |
| §4 (new) | external `project`/`component` includes and downstream `trigger: project` pipelines are followed as read-only context (§6.1, §6.3); the reader rule (§5.6); the leak guard (VD47); (rev. 4) the file host (VD59), `check-upstream` (VD58), the report rule (VD62); `$CI_REGISTRY_IMAGE` from the derived own path (VD60); (rev. 6) resolve anyway and its use-site form (§5.9, VD64, VD65), local only by default with one switch per remote read (VD66, VD67), the not-resolved notes (VD68); (rev. 8) a repository's remote reads behind the personal gate and only to allowed hosts (VD71, P §9.10, §9.11), `$CI_REGISTRY_IMAGE` and `$CI_REGISTRY` from the global `registry` key (VD72) |
| §6.2 | `pin_core::origin` (with `Failed`, `Class`, (rev. 4) `Skip`), `Plugin::{externals, project, parse_use, resolve_use, location}` with (rev. 4) the associated type `Parsed` (VD63), `ProjectFiles` (with `external`), `Want`, `External`, `ProjectEnv` (with `follow`, `sources`, `group_dirs`, (rev. 4) `check_upstream`, `registry_image`, (rev. 6) `api_includes`, `api_sources`, `api_downstream`, (rev. 8) `remote_read_hosts`; no env map), (rev. 6) `Failed.as_seen`, `Use::splice_end`, `pin_core::git::read_at` (`gix`); (rev. 4) `pin_core::registry_host` (P PD47) |
| §6.3 | `run_project`: one pass per (project, plugin); follow phase; leak guard; one read per file per run, one write per run file |
| §6.4 | optional row keys `variable`, `uses` (with `external`), `reason_class` (rev. 7: with the class `moved` for the moved-tag guard's rows), (rev. 6) `resolved_anyway` (rev. 7: an array of case keys); human suffixes |
| §6.9 | `yaml::tree` (collection anchors, merge keys, `!reference` args) |
| §7.1 | `[plugins.gitlab-ci] follow` (group and repository layers; env `PIN_TOOLKIT_FOLLOW`, flag `--no-follow`, PD24), `[plugins.gitlab-ci.sources]` (global, group and repository layers; local paths not in a repository config, VD48); `PIN_TOOLKIT_VARIABLES`, `--no-variables` as shorthands for P's `variable`/`variable-part` categories; `send-followed-text` and the other trust keys of P §11; defaults from P §7; (rev. 4) `[plugins.gitlab-ci] check-upstream` (group and repository layers; env `PIN_TOOLKIT_CHECK_UPSTREAM`, flag `--check-upstream`, VD58), `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG` (P PD44); (rev. 6) `[pin.resolve-anyway]` (P §8.10), `[plugins.gitlab-ci] api-includes`/`api-sources`/`api-downstream` and `own-path-api` with their env and flags, `check-upstream` also global and off by default (P §9.9); (rev. 8) the global `[repo-remote-reads]` with `PIN_TOOLKIT_REPO_REMOTE_READS` and `--repo-remote-reads`, the state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`, the global `[hosts]` keys `registry` and `remote-reads` (P §9.10, §9.11, §11.2 step 2b; P §18 has the full list) |
| §7.3 (security) | the leak guard (VD47); local sources only from trusted configuration and only real checkouts of the project (VD48, VD49); (rev. 4) the resolve set is repository-widenable and no trust signal; file host (VD59; rev. 5: repository-layer `sources` URLs only for the repository's own addresses, a local copy's origin host); report rule (VD62); (rev. 8) a repository file's remote reads pass the user's gate and reach only allowed hosts (VD71); the residual risk of the default `allow` (R20) |
| §9 network (D71) | (rev. 8.3.1, VD76, P PD71) remote reads for resolution are made with redirects off (a 3xx is `project moved`); D71's policy stays for the core lookups |
| §10 | the milestone order of §15.1 |
| §12 | D-numbers for VD1–VD76 (rev. 8.3.1; rev. 8.3: VD1–VD75; rev. 8: VD1–VD73; rev. 7: VD1–VD70) from §13, after D73 (G1) and after P's PDs, in merge order (rev. 5, r4 L7) |
| README | variables section: what is resolved, the skip reasons, the classes and how to switch them, followed includes, downstream pipelines and their sources, **the reader rule verbatim** (§5.6), the warnings, the settings-variable caveat, the env-only-reader caveat with the hint to switch `variable-part` off, the schema rule (additive keys keep v1), a self-managed host must be configured locally, the `CI_JOB_TOKEN` allowlist for followed private projects (M9), downstream projects with a custom CI path are not read; (rev. 4) `$CI_REGISTRY_IMAGE` (VD60), `check-upstream` (VD58), the orphan-root note (VD61); (rev. 6) resolve anyway (§5.9: the cases, the written form, R18's residual cases, the bundled-services example), remote reads off by default and their switches (VD66, VD67), the `-v` notes (VD68); (rev. 8) use-site pins are configurable and how (§5.9, VD73), removing a maintained resolve-anyway digest by hand, the `registry` key for `$CI_REGISTRY_IMAGE`/`$CI_REGISTRY` (VD72); the gate, the host allow-list and the residual-risk text are P §12.3's "Remote reads"; the leak guard and trust sections are P §12's |

---

## 17. Deferred (rev. 3; rev. 4)

Nothing here is dropped; each item has a safe behaviour now and a reason to wait.

| Item | Now | Why deferred | Source |
|---|---|---|---|
| Following `remote:` includes | unreadable, `follow` warning (VD51) | arbitrary HTTPS hosts as a source need their own trust rules and fetcher; no owner request | review M10 a |
| Following `template:` includes | unreadable, `follow` warning `include template:<name> is not followed in this version; variable uses of this pipeline are skipped` (VD51) | its own fetcher and tests; (rev. 4, *owner* round 5 on Q9) planned later through the Templates API (§11); (rev. 6, VD66) a remote read, so it lands behind `api-templates`, default `false`; until then case E (§5.9) can pin chosen uses | review M10 a |
| Searching consumers of this project's definitions (siblings that include this project) | not searched (§7); (rev. 4) the summary notes such pins (VD61) | owner answered L11 with downstream following; the consumer's own value wins and a wrong digest fails loudly; (rev. 4) *owner* round 5 deferred Q7 | review L11 |
| Child pipelines through VD52's forwarded scope | VD19: the trigger job is a reader | (rev. 4, *owner* round 5 on Q8) planned as V2a after V1g (§15.1) | designer |
| Downstream depth > 1, a custom CI config path, `$` in `trigger: project`/`branch` | the trigger job is a reader / unreadable (VD52) | depth 1 covers the owner's case; the path is a project setting the tool cannot see | designer |
| Revspecs (`main~1`) as include refs | not found → next source | needs `gix` feature `revision` (+0.7 MB); GitLab includes name tags, branches or SHAs | `git-lib-eval.md` |
| Reftable and SHA-256 repositories as local sources | next source (the API) | `gix` with `sha1` cannot read them | `git-lib-eval.md` |
| (rev. 6) A CLI flag or env for `[pin.resolve-anyway]`; one shorthand for every remote read; ~~a registry host per GitLab host (O-2)~~ (rev. 8: designed, VD72, P PD59) | repository and group files only (P PD48); five explicit switches (VD66) | not asked for | P §19 |
| (rev. 8) A `where` selector (or a resolve-anyway key) that singles out maintained resolve-anyway pins from plain literal references | removing the case stops new pins; existing ones are maintained as use-site literals; the README says to remove the digest by hand (§5.9, VD73) | no case asked for it; a new `where` value can be added later without breaking configs (P PD17) | designer (L10) |
| (rev. 8) Env or CLI for the host allow-list; a list of read kinds per host; a subcommand to forget remembered answers | global `[hosts]` only, a boolean (P §9.11); delete the entry or the state file (P §9.10) | not asked for; CI names a global config (P PD44) | P §19 |

---

## 18. Open for owner (rev. 8; rev. 8.1; rev. 8.3)

**No owner question is open.** Revision 7's four items are answered by owner round 7 (§14
"Closed in revision 8"): L10 (a) and (b) confirmed (VD65 stays; "components" is case D; §5.9
now says plainly how use-site pins are configured, VD73), O-3 = yes with a personal gate
(VD71, P §9.10), O-2 = yes, global only, with a per-host allow-list (VD71, VD72, P §9.11,
§11.2 step 2b). Their rev. 7 wording is in commit `88057c6`.

**Closed in revision 8.3** (report `docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md`, by item number): call 1 = item 12; call 2 = item 13; call 3 = item 14; call 4 = item 15; call 5 = item 16; call 6a = item 17; call 6b = item 18 ★ (changed, below); call 6c = item 19; call 6d = item 20; call 7 = item 21; call 8 = item 22; call 9 = item 11 ★ (changed, below); call 10 = item 23; call 11 = item 5 (changed, below); call 12 = item 24; VD68 = item 25. Items 12–25 confirm them. Open items (a)–(g) of rev. 8.2 close as items 1–7; R8.2-6 and S32/S64 as item 10 (VD74). Items 26 and 37–38 are deferred (P §19). The ★ items are owner decisions (round 8): item 6 (`is_ci` is `CI` only, P PD67), item 11 (call 9, typed options, P PD61), item 18 (call 6b: `gitlab.com` is not allowed by default, P PD69), item 29 (kept, P §6.5, K decision 20); orchestrator call, owner may veto: `remote-read-paths` (P PD70, VD75).

**Designer's calls of revision 8, for the owner's veto** (each names the alternative it
rejected; details in the cited decision; P §16 points here):

1. **What the gate decides** (P PD56): only the switches the repository file *widens* (on with
   it, off without it). A `true` from the global file, a trusted group file, a `--config`
   file, env or CLI is never gated; a repository `false` never is. Rejected: gating every
   `true` (it would ask about the user's own choices). (rev. 8.1, review r8 M2, main) Also
   gated: a loose project's (no `.git`) own root file below a trusted folder, as that
   project's repository file, with identity (canonical root, no origin); for the
   repositories below it the file stays an ungated group layer (PD46). (L4) K is every
   remote-read switch by rule (P's `REMOTE_READ_SWITCHES`), not a fixed five.
2. **Declarative entries win over the mode**, not only over the state file; `deny` over
   `allow` (P PD57). Rejected: the mode first (an entry the user wrote for one repository
   would be ignored under `deny`). (rev. 8.1, review r8 L8, main: qualified) An env or CLI
   `deny` wins over `allow` entries, so a lockdown or audit run applies no repository's
   widening and CLI > env > global holds for the gate; only a `deny` of the global file
   yields to them.
3. **Identity and cover** (P PD57): (canonical root, origin); `always` covers a request it
   contains (a larger one asks again, as main asked); `never` covers the repository, also
   when it later asks for more. Rejected: the path or the origin alone.
4. **State-file handling** (P PD57; rev. 8.1, review r8 M1, main: revised): read in every
   mode outside CI (rev. 8: only under `ask-once`), never in CI, and written only after a
   prompt's `a`/`v` (and by `state prune`); a remembered `never` decides after the
   declarative entries and before the mode, so an env or CLI `allow` (the no-terminal
   warning's run-wide remedy) never dissolves it; an `always` decides only under `ask-once`;
   the no-terminal warning names an `allow` entry (this repository) and env and flag (this
   run, every project). An unreadable
   or foreign file is ignored with a `config` warning and never overwritten; an unwritable
   directory keeps the answer for this run; no lock (last writer wins); revoke by deleting
   the entry or the file; no `state forget` subcommand (P §19; rev. 8 wrote `config forget`).
   Rejected (rev. 8.1): reading the file only under `ask-once` (a `never` dissolved under
   the warning's own remedy, contradicting PD57's rationale).
5. **Prompt defaults** (P §9.10): `ask` offers `y`/`n` only; the default and end of input are
   "no"; three invalid answers are "no"; stdin and stderr must both be terminals. Rejected:
   a default "yes" (Enter would allow network reads).
6. **Host allow-list shape** (P PD58; rev. 8.3, item 18 ★, *owner* round 8: the primary is **not** allowed by default when it is a shared multi-tenant SaaS host, `gitlab.com`, P PD69; `[hosts."gitlab.com"] remote-reads = true` allows it; new key `remote-read-paths`, P PD70, orchestrator call, owner may veto): one boolean `remote-reads` per global `[hosts]` entry,
   not a list of read kinds (the remote-read switches already choose kinds); the primary GitLab
   host allowed by default unless its entry says `false` (else the owner's default `allow`
   would do nothing) (rev. 8.3, *owner* round 8, P PD69: **not** when it is the shared SaaS host `gitlab.com`, where `[hosts."gitlab.com"] remote-reads = true` is needed, and `remote-read-paths` may limit reads to project-path prefixes, P PD70); no env or CLI (P §19; CI names a global config, PD44); `token-env`
   optional, so a host can be allowed for anonymous reads. (rev. 8.1, review r8 L3, L9, main:
   qualified) Such an anonymous entry only allows reads: "bound in the global `[hosts]`"
   (P §11.2 step 3, PD36, `Trust.gitlab_server`) needs `token-env` or `registry`, so a public
   multi-tenant GitLab allowed for reads never becomes the user's own; with no host
   configured the primary is `gitlab.com` (D40), which P §9.11 and the README now state
   (rev. 8.3: reads to it are then not made until the user writes `remote-reads = true`; the
   `= false` remedy is the default).
7. **`registry` key** (P PD59): after the CI step, before the projects API; an error on
   `gitlab.com` and for a public registry, a path or a scheme.
8. **`$CI_REGISTRY` from the path** (VD72, revises VD21): known wherever the own registry
   path is; X's path also from step 2b; the pre-scan token `CI_REGISTRY`. Rejected: keeping
   it unknown on self-managed (it would leave `$CI_REGISTRY/…` skipped where the user stated
   the host). (rev. 8.1, review r8 L6) The pre-scan looks for `CI_REGISTRY_IMAGE` and
   `CI_REGISTRY` as whole names, so `$CI_REGISTRY_USER`/`$CI_REGISTRY_PASSWORD` no longer
   trigger it; a script's own `$CI_REGISTRY` still does. Rejected: scanning only target uses
   (a target can read the name through a variable, so the pre-scan would need the pass's
   expansion).
9. **Home-Manager** (P §17, PD61; main accepted the free-form part and pointed out that the
   module's `hosts` is strict): M-C adds `registry` (a `host[:port]` pattern, so a scheme,
   path or `user:pw@` fails evaluation; public registries and `gitlab.com` stay the binary's
   build-time check) and `remote-reads` (`nullOr bool`) to the typed host submodule;
   (rev. 8.3, R8.3-2, item 11 ★, *owner* round 8; supersedes the free-form part of this call) `"repo-remote-reads"` gets typed options in M-R (P §17): `mode`, and `allow`/`deny` lists of submodules (`root`, `origin`, `reads`, `hosts`), so a typo in `reads` fails at evaluation; every new global key gets its typed option in the milestone that adds it. Rejected: the free-form `settings` (an unknown key passes evaluation and cannot be set from Nix under D119).
10. **Use-site pins** (VD73): no new switch; the corner is deferred (§17).
11. **The `--help` notice** (rev. 8.3, R8.3-3; supersedes "stays as it is"): one constant, `SECURITY_NOTICE` (P §12.1, P PD66), with a short trust paragraph appended at M-H; README "Remote reads" carries the
    residual-risk text (P §12.3, R20).
12. **`state export` / `state prune`** (P PD60, owner round 7 addition): export prints, by
    default, only the entries not yet in the configuration (`--all` for every one); "in the
    configuration" = covered by a declarative entry of the same answer (a `never` only by an
    unrestricted `deny`), so prune never deletes what the configuration does not decide the
    same way; TOML as appendable `[[repo-remote-reads.allow]]` blocks (also in the hint and
    the §9.10 example), Nix as a module file to import (lists from several modules
    concatenate); both commands exit 2 in CI and on a state file a run would ignore; an
    emptied state file is deleted. Rejected: printing everything by default (the user would
    paste duplicates), editing the configuration (it may be a store link).

**Revision 8.1** (review `design-review-r8.md`, main's decisions; R8.1-n, P8.1-n) changes no
owner decision: it revises call 4 (M1), qualifies calls 2 (L8) and 6 (L3, L9), adds to calls
1 (M2, L4) and 8 (L6, a designer's call: whole names, not target uses only). Root prefixes
for declarative entries (review L7) are deferred (P §19). No owner question is open.

Also for the owner to confirm, not a decision: VD68's reading of "found" (a name a target use of
this run reads, so a definition whose only use is in an unread include gets no note; S44) is the
designer's call (review L7).

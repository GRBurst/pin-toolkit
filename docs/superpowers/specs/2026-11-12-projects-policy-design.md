# Projects, group config, pinning policy, trust and verbosity: design

Status: rev. 8.3.1; M-D and M-P built (branch `mdp`, D156–D182), M-C built (branch `mc`, D183–D214), M-O built (branch `mo`, D215–D242), M-R built (branch `mr`, D243–D279); §17 rows M-D, M-P, M-C, M-O and M-R marked built (review `design-review-r83.md` applied, 2026-11-19), approved by the owner (round 8, 2026-11-19) with rev. 8.3 (open questions answered, 2026-11-19, owner decisions on items 6, 11, 18, 29: the report `docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md`, items 1–7, 10, 11, 26 and the milestone notes of items 32–38; rev. 8.2 before) (rev. 6 was approved by the owner with additions, round 6; rev. 7 applied the
review `design-review-r6.md`; rev. 8 applied the owner's round-7 answers on O-2, O-3 and L10;
rev. 8.1 applies the review `design-review-r8.md`; rev. 8.2 aligns the names, defaults, `--no-config`, `config show`, the error-echo rule and the CI rule with the config consolidation K (`docs/plans/k-config-consolidation.md`, branch k-config; owner decisions O1–O10); rev. 8.3 applies the answered open questions and is approved by the owner, round 8) · 2026-11-19 (rev. 8.3) · branch `vars`
(rev. 3 read the code at `fda6286`, DF1 latest; rev. 4: G1 lands first; rev. 5: V1's baseline
is the commit V1a starts from, which contains G1 and the M-P/M-O/M-C snapshot changes, V §15.1;
rev. 6: resolve-anyway settings, remote reads off by default, verbose notices for variables
not resolved; rev. 7: the M4b-3 moved-tag guard's settings, reason class and Releases API,
wording fixes; rev. 8: a repository may turn remote reads on, gated by the personal
`repo-remote-reads`; hosts allowed for remote reads and a registry host per GitLab host in the
global `[hosts]`; rev. 8.1: a remembered `never` holds in every mode, a loose project in a
trusted folder is gated, an env or CLI `deny` wins over entries, a host is bound only with a
token or a registry)
Main spec: `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` ("spec", D1–D72; G1 adds D73).
Sibling: `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` ("variable design",
cited *V §n*, decisions VD1–VD76; rev. 8.3.1). The variable design uses this document's project boundary
(§5, §9.1), pinning policy and decision interface (§8, §9.3), defaults (§7, §9.5), `follow`
(§9.6), diagnostics and end-of-run summary (§10) and trust settings (§11); (rev. 6) the
resolve-anyway settings (§8.10) and the remote-read switches (§9.9); (rev. 7) the moved-tag
guard's settings and defaults (§7.1, §8.6, §11.6) and its reason class (§10.6); (rev. 8) the
remote-read gate and host allow-list (§9.10, §9.11) and the offline own registry path (§11.2
step 2b).
Owner input: `.superpowers/sdd/2026-11-12-variables/notes.md`, rounds 2, 2b, 3, 4, 5, 6 and 7
(later rounds override earlier text). Reviews: `design-review.md`, `design-review-r3.md` (same
directory). Policy answers: `open-questions-policy.md`, `open-questions-r3.md` (rev. 4: every
recommendation accepted, owner round 5). Research: `owner-questions-research.md`,
`git-lib-eval.md`.

Decisions in this document are numbered **PD1…**. They get D-numbers when merged into the
spec, in merge order: this document's PDs first (M-D…M-G land before V1), then V's VDs (rev. 5,
review r4 L7; rev. 4 said after the variable design's block). "Designer's call" marks a decision the owner did not make, with a
one-line reason. Everything else traces to the owner notes, the review or the spec. Scenario
IDs carry the prefix `PT-`, goals `PG`, non-goals `PN`, anti-goals `PA` (review nit: the
variable design has its own G/S IDs).

---

## Revision 8.3.1 (review r83, 2026-11-19): change log

Input: `.superpowers/sdd/2026-11-12-variables/design-review-r83.md` (approve-with-fixes: H1, H2, M1–M3, L1–L8, nits). The orchestrator applies every finding as the reviewer proposes, with these calls: H1 takes the "never follow" fix (not the optional re-test), for **every** remote read; M2's parse applies to every remote read too; L7 keeps `SHARED_SAAS_HOSTS = ["gitlab.com"]` (no guessed list) and documents what users of other multi-tenant hosts should set. Decision numbers are kept; new decision PD71. P's rows are P8.3.1-n; V's rows are R8.3.1-n. Change table: `.superpowers/sdd/2026-11-12-variables/design-r83-changes.md` (section "Rev. 8.3.1").

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| P8.3.1-1 | r83 H1: a renamed or moved project's redirect gets past `remote-read-paths` | remote reads (`api-includes`, `api-sources`, `api-downstream`, `own-path-api`, `check-upstream`: every remote file or API read for resolution) **never follow a redirect**; a 3xx is not read, reason `project moved`, a `verbose` note of class `follow`; the core lookups of the reference being pinned keep D71's redirect policy (the two differ, PD71 says why). PD71 | review; orchestrator (every remote read) | §9.11, §10.2, §13.2 (PT-C34 (k)), §13.4, §17 (M-C), §15 (PD70, PD71) |
| P8.3.1-2 | r83 H2: leftover "the primary only" default | the §11.1 table's "Default: the primary only" gets the PD69 qualifier | review | §11.1 |
| P8.3.1-3 | r83 M1: `sources` notes still echo the URL | `sources entry <P> (<layer> config) is not used (…)` in §9.9, §10.2 and §9.11 "Not allowed"; the path form `… remote reads to <host> are not allowed for <project path>` added to "Not allowed" | review | §9.9, §9.11, §10.2 |
| P8.3.1-4 | r83 M2: the compared path is not defined as the sent path | a remote read's project path is parsed once into ASCII segments `[A-Za-z0-9_.-]+` (no `.`, `..` or empty segment, no `%`); a path that fails is not read (`invalid project path`); the parsed value is both matched and URL-encoded into the request; prefixes use the same charset; ASCII case folding (`eq_ignore_ascii_case`); PT-C34 (l) | review; orchestrator (every remote read) | §9.11, §13.2, §13.4, §15 (PD70), §17 (M-C) |
| P8.3.1-5 | r83 M3: free-form Home-Manager text left unmarked | §17's "`settings` is a submodule with a free-form TOML type" and §13.1's "free-form `"repo-remote-reads"`" marked superseded (K D119, PD61) | review | §13.1, §17 |
| P8.3.1-6 | r83 L2: "`CI_SERVER_HOST` is set (a CI job)" | reworded: the D109 signal, not `is_ci` (PD67) | review | §6.5 |
| P8.3.1-7 | r83 L3: texts without the PD69 qualifier | §6.5 (CI hosts), §9.11 Default bullet (the `= false` remedy), R18 ("the primary by default") | review | §6.5, §9.11, §14 (R18) |
| P8.3.1-8 | r83 L4: "it can only narrow" is false under the implication rule | the class sentence says what the key can widen; `config show` prints the implied `hosts.<h>.remote-reads = true  # global (remote-read-paths)` | review | §9.11, §15 (PD70) |
| P8.3.1-9 | r83 L5: the Home-Manager pattern lets `.`, `..` and `[]` through | the pattern refuses exactly `.` and `..` segments (checked with `builtins.match`); the type is `nonEmptyListOf`, so `[]` fails evaluation too | review | §17 (M-C) |
| P8.3.1-10 | r83 L6: PD61 and test order | PD61 lists the typed `remote-read-paths` option; PT-C33 now precedes PT-C34 | review | §13.2, §15 (PD61) |
| P8.3.1-11 | r83 L7: other multi-tenant hosts keep the default | `SHARED_SAAS_HOSTS` stays `gitlab.com` only (owner: "self-managed is fine"; no guessed list); README and §9.11 tell users whose primary is another multi-tenant host (gitlab.gnome.org, salsa.debian.org, framagit.org, …) to set `remote-read-paths` or `remote-reads = false` for it | review; orchestrator (no list) | §7.1, §9.11, §12.3 |
| P8.3.1-12 | r83 L8: a renamed namespace re-registered by someone else | stated as residual risk in R18 and README "Remote reads": path narrowing trusts the namespace's current owner | review | §12.3, §14 (R18) |
| P8.3.1-13 | r83 nits | the r8.3 change table's counts corrected (P8.3-1…14, VD1–VD75) | review | `design-r83-changes.md` |

## Revision 8.3 (open questions answered, 2026-11-19): change log

Input: the report `docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md` (40 items;
the orchestrator accepts every recommendation except where the owner decided otherwise). The ★ items 6, 11, 18 and 29 are **owner decisions (round 8, 2026-11-19)**, except the `remote-read-paths` key of item 18, which is an **orchestrator call (rev. 8.3), the owner may veto**. The designs are approved by the owner (round 8, 2026-11-19) with rev. 8.3. This revision changes texts, one registry row (verbosity), two
flag shapes, the CI predicate, the typed Home-Manager options, the primary-host default and one new `[hosts]` key; no earlier decision is removed or
renumbered. Where a decision's text is superseded it says "(rev. 8.3)" and keeps its number. New
decisions PD62–PD70. P's rows are P8.3-n; V's rows are R8.3-n. Change table:
`.superpowers/sdd/2026-11-12-variables/design-r83-changes.md`.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| P8.3-1 | report item 1 (open item a): verbosity values and layers | registry row 33 grows at M-O: `quiet`, `default`, `verbose`; layers `G E C`; flags `--verbose`/`-v`, `--quiet`/`-q`; `Show::Value`. PD62 | report; decidable | §10.1, §17 (M-O) |
| P8.3-2 | report item 2 (open item b): ✓ in a repository file for `T`/`L` keys (O-R1) | kept; O-R1 is closed; the class-rule paragraph is reworded with a per-key table of what bounds each ✓. PD63 | report; decidable | §11.6 |
| P8.3-3 | report item 3 (open item c): names off the leaf rule; presence-only flags | three exception rows (`repo-remote-reads.mode`, `trusted-registries`, `config.global-file`); presence-only bool flags become `--x`/`--no-x` pairs; T-D8 is superseded. PD64 | report; decidable | §3, §7.1, §9.6, §9.8, §10.1, §11.6 |
| P8.3-4 | report item 4 (open item d): P/V keys not in the registry | `Layers::GROUP` added in M-G; `defaults` live in `pin_core::keys`, `defaults.rs` re-exports them; literal tests move with each row. PD65 | report; decidable | §6.3, §7.1, §17 (M-G) |
| P8.3-5 | report item 5 (open item e): one help notice | one constant `SECURITY_NOTICE` (`after_help`); a short trust paragraph is appended at M-H; the name `TRUST_NOTICE` is retired in live text. PD66 | report; decidable | §12.1, §12.3, §13.2 (PT-H1, PT-H4), §13.5, §17 (M-H) |
| P8.3-6 | report item 6 ★ (open item f): the CI signal | one predicate `is_ci`, true only when `CI` is truthy, for every "CI" test; `CI_SERVER_HOST` is not a CI signal; the `gitlab-host` rule (D109) is a separate rule on `CI_SERVER_HOST` and stays. PD67 | **owner decision (round 8)**, overriding the report's `CI_SERVER_HOST` addition | §6.1 item 6, §6.5, §6.6, §9.10 |
| P8.3-7 | report item 7 (open item g): `--global-config` with `--no-config` | not read, a missing file is not an error, `config show` says `--no-config`. PD68 | report; decidable | §6.5, §6.6, §13.2 (PT-G6) |
| P8.3-8 | report item 11 ★: Home-Manager after K | every new global key gets a typed option in its milestone; `[repo-remote-reads]` gets typed options in M-R (PD61 superseded in its free-form part). | **owner decision (round 8)** | §15 (PD61), §17 (M-R), §13.2 (PT-C33), §18 |
| P8.3-9 | report item 26: worktrees (root prefixes deferred) | deferred; the git common-directory option is recorded beside the prefix option | report; decidable | §19 |
| P8.3-10 | report items 32–38: fixes and milestones | 32 `PIN_TOOLKIT_DEBUG` parsed once at M-O; 33 `image-paths` parsed once at M-C; 34 bidi escape in `config show` at M-C; 35 `GitlabEnv::primary_source()` at M-G; 36 `HostName` at M-C; 37 CLI only (no change); 38 `doctor` unscheduled until M-G and M-R | report; decidable | §10.1, §17, §19 |
| P8.3-11 | report items 8, 9, 39, 40 (closed by code) | the drift test `defaults_match_registry` is built (K decision 21 f); the release-age classes match the code; `password-env = "CI_JOB_TOKEN"` is refused; `--only` with `run = false` prints a note | report; closed by code | §7.1 |
| P8.3-12 | open items (a)–(g) of rev. 8.2 and the §16 entries | closed by the report items 1–7 (table in §16) | report | §16 |
| P8.3-13 | report items 12–17, 19–25, 27, 28, 30, 31 | confirmed; no text change (item 29 ★ is an owner decision: keep, §6.5) | report; owner (item 29) | none |
| P8.3-14 | report item 18 ★: the primary GitLab host allowed by default | the primary is allowed by default only when it is not a shared multi-tenant SaaS host; the constant list is `gitlab.com` (`SHARED_SAAS_HOSTS`); on `gitlab.com` the primary is **not** allowed by default and `[hosts."gitlab.com"] remote-reads = true` allows it. PD69. New optional per-host key `remote-read-paths` (segment-bounded project-path prefixes) narrows reads on any host, recommended for `gitlab.com`; global only, typed Home-Manager option, registry row at M-C. PD70 | **owner decision** (gitlab.com not default); **orchestrator call, owner may veto** (`remote-read-paths`) | §7.1, §9.11, §11.6, §12.3, §13.2 (PT-C34), §14 (R18), §17 (M-C), §15 (PD58, PD69, PD70) |

Superseded texts, with the decision that replaces them: §9.11's "Default: the primary host only" and PD58's "the primary allowed by default" (PD69); §3 T-D8 row (PD64); §9.8 "No `--no-check-upstream`" (PD64); §11.6 "open question O-R1" (PD63); §12.1 `TRUST_NOTICE` (PD66); §15 PD61's free-form sentence (PD61, rev. 8.3); the rev. 8.2 CI test of §6.5 (PD67).

## Revision 8.2 (K alignment, 2026-11-15): change log

Input: the config consolidation K (`docs/plans/k-config-consolidation.md`, §I.2 and decisions 12–20;
`.superpowers/sdd/2026-11-14-config-review/owner-decisions.md` O1–O10). K renames every key to
kebab-case, makes `pin_core::keys` the one registry of names, envs, flags, defaults, classes and
merge rules, and makes `config show` valid TOML. This revision changes **names, texts and
defaults sources only**; no decision is removed or renumbered. Where a decision's text is
superseded it says "(rev. 8.2)" and keeps its number. P's rows are P8.2-n; V's rows are R8.2-n.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| P8.2-1 | K §D.1, D102, O2/O7: kebab-case everywhere | `[moved_tags]` → `[moved-tags]` (fields `git-exact`, `image-exact`, `floating`, `rules`); env `PIN_TOOLKIT_MOVED_*` → `PIN_TOOLKIT_MOVED_TAGS_*`; `config show` lines follow. `[pin]` names were kebab already | owner O2/O7; K | §7.1, §8.1, §8.6, §8.8, §11.6, §13.2 (PT-C10, PT-C23), §13.3, §18 |
| P8.2-2 | O1, K row 37: `--no-config` skips the global file too | `--no-config` skips the global, group and repository layers; `--config`, `PIN_TOOLKIT_CONFIG` and `--global-config` are then not read (the code already does this). PD12's "one rule" stays; the sentence "`--no-config` keeps the global layer" is withdrawn | owner O1 | §6.5, PT-G6 |
| P8.2-3 | K D100, §F.1: one registry for defaults | `concurrency`, `gitlab-host` and the `[limits]` knobs read the `pin_core::keys` `DEFAULT_*` constants; for `json`, `walk.gitignore`, `verbosity`, the `[pin]` scalars and the `moved-tags` actions the registry row is the source and `defaults.rs` literals must equal it (drift test `defaults_match_registry`, a K requirement); `defaults.rs` keeps the policy defaults | K (main decision 1) | §7.1 |
| P8.2-4 | K acceptance 6, §D.1 show modes | `config show` output parses as TOML: string values are quoted (`pin.style = "digest"`); a line that is not a setting (`# config.global-file = none  # not read in CI`, the remembered-answers count, the state path) is a comment line | K | §6.6, §8.8, §9.10 (show lines), PT-C23 |
| P8.2-5 | review M8, K decision 20 | CI visibility: the config rule is §6.1 item 6 (`CI` unset, empty, `false` or `0`); the gitlab-host rule uses `CI_SERVER_HOST` (§6.5). Two signals, two rules, each stated once (owner conflict 2). `config show` prints `# ci = true  # CI` and one comment line per skipped layer | review M8 | §6.5, §6.6 |
| P8.2-6 | K decisions 12, 14, 16, 19 (error-echo rule) | errors name keys, expected types and bounds and the file line or env name; they never print a value from a file, env or flag. A TOML syntax error reads `{message} at line L, column C` (no source excerpt), for every config file. The pointer texts of §8.6 go (P8.2-8) | K decisions 12, 14, 16, 19 | §8.1, §8.6 |
| P8.2-7 | K decision 20 (M1 gitlab-host in CI, L3 token-env) | a global-file `gitlab-host` is ignored in CI (a named file too) when `CI_SERVER_HOST` is set, because the job's `GITLAB_TOKEN` must not leave the CI instance; if it differs from the host that wins, one stderr warning names both hosts. `--gitlab-host` and `PIN_TOOLKIT_GITLAB_HOST` still win in CI. `token-env` refuses job-scoped GitLab secrets (`CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, `CI_DEPENDENCY_PROXY_PASSWORD`, `CI_DEPLOY_PASSWORD`) and secret-looking values | K decision 20 (orchestrator calls M1, L3, L5) | §6.5, §9.11 |
| P8.2-8 | O2/O7: no compatibility layer, no hints (owner: "later we should have renamed hints") | the old-key pointer of §8.6 is withdrawn (PD21 is superseded in that part): `[update]`, `[release_age]`, `[moved_tags]` and `plugins.<id>.kinds` are unknown keys (exit 2). Principle recorded: once other users exist, every rename ships a `renamed to …` hint | owner O2/O7 | §8.6, PT-C10, PT-C23, PD21 |
| P8.2-9 | K §F.4, H4 (security docs) | `--help` (TRUST_NOTICE) is widened to the README `## Security` scope: the credential model in one paragraph (K §F.4 text) | K H4 | §12.1 |
| P8.2-10 | review L5: the class of a key is written nowhere | §11.6 gains a `class` column (K §D.1 classes `-`, `R`, `C`, `T`, `L`, `P`) and a class rule: the class names what a setting can do; the ✗/✓ cells, not the class, decide the layers (PD40) | review L5 | §11.6 |
| P8.2-11 | review L6: state naming | the table and the switch are `repo-remote-reads`; the file is `remote-reads.toml` under the state directory; the show key is `state.remote-reads-file`; the Home-Manager hint path comes from that key's constant | review L6 | §9.10, §11.6 (note) |
| P8.2-12 | review L8: `own-path-api` is top-level, the other `api-*` switches are under `plugins.gitlab-ci` | stated: `own-path-api` sets how `$CI_REGISTRY_IMAGE` is resolved for every plugin's reads (V VD67), not one plugin's read, so it stays top-level | review L8 | §11.6 (note) |
| P8.2-13 | review M11 / K §D.6 | a key that P or V introduces joins the registry (`KEYS`), the generated schema, the Home-Manager option and the README settings table in the same milestone; the conventions paragraph in §7.1 says so once | review M11; K | §7.1 |

## Revision 8.1 (2026-11-14): change log

Input: the review `design-review-r8.md` (verdict approve-with-fixes; M1, M2, L1–L9, nits) and
main's decisions on it (M1: a remembered `never` holds in every mode outside CI, the state file
is read in every mode and written only by prompts; M2: a loose project's own file is gated as
its repository file; L8: an env or CLI `deny` wins over a config `allow`; L3: the reviewer's
fix; L4: every remote-read switch by rule). A small fix round: no new decision number, no new
scenario number; revised decisions and texts say "(rev. 8.1)". V's rows are R8.1-n.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| P8.1-1 | M1: a remembered `never` stopped applying when the mode was not `ask-once` (e.g. under the no-terminal warning's own remedy, env `allow`) | outside CI the state file is read in every mode (lazily, only when a decision reaches it) and written only after a prompt's `a`/`v` (and by `state prune`); decision order: `deny` entry → env/CLI `deny` (P8.1-3) → `allow` entry → remembered `never` (every mode) → the mode (`always` decides only under `ask-once`); the no-terminal warning names an `allow` entry (one repository, standing) and env/flag (this run, every project); PT-C28 variants, a planted violation, a decision property | review; main (`never` in every mode outside CI; read in all modes, written only by prompts) | §9.10, §11.1, §11.6, §12.3, §13.2–§13.4, §14 R19, PD57 |
| P8.1-2 | M2: a loose project below a trusted folder was never gated (its root file is a group layer, PD46) | for the gate the file is the loose project's **repository file** (v₋ folded without it for the loose project's own files); for the repositories below it, still a group layer, not gated; identity without git = (canonical root, `""`); the prompt says `({root}, no origin)`; threat row, README, PT-C26 variants | review; main (gated as that project's repository file; identity without git) | §6.1, §6.4, §9.10, §12.3, §13.2–§13.4, §14 R18, PD46, PD56 |
| P8.1-3 | L8: an env or CLI `deny` could not override a declarative `allow` | decision step 2: a `deny` mode from env or CLI → not applied, with its own `trust` warning naming the source; a global-file `deny` still yields to `allow` entries (call 2) | review; main (CLI > env > global holds for the gate) | §9.10, §12.3, §13.2–§13.4, PD57 |
| P8.1-4 | L3: an anonymous `[hosts]` entry counted as "bound" | "bound in the global `[hosts]`" (§11.2 step 3, PD36, `Trust.gitlab_server`) = an entry with `token-env` or `registry`; `remote-reads = true` alone only allows reads | review; main (the reviewer's fix) | §9.11, §11.2, §11.3, §12.3, PT-C25, PD58 |
| P8.1-5 | L4: the gate's switch set was closed at five | K = `REMOTE_READ_SWITCHES`, every switch of §9.9's table (`api-templates` included when built), one list the fold (as a parameter), the prompt lines, `config show` and the gating property read | review; main (every switch by rule) | §9.10, §13.2–§13.4, §17, PD56 |
| P8.1-6 | L5: the prompt asked about `own-path-api` when no request would be made | `own-path-api` is left out of W when §11.2 step 1, 2 or 2b gives the path | review | §9.10, PT-C26, PD56 |
| P8.1-7 | L1: the HM `registry` pattern was invalid in Nix (`\]`) | `([[][0-9A-Fa-f:.]+[]]\|[A-Za-z0-9.-]+)(:[0-9]+)?` (checked with `builtins.match`); PT-C32 gains `[::1]:5000` | review | §17, PT-C32, PD61 |
| P8.1-8 | L2: the HM hint was a one-line fragment | the hint prints the module `state export --format nix` prints for the entry | review | §9.10, PT-C27, PT-C31, PD60 |
| P8.1-9 | L7: what identity does not cover | README: an answer covers the checkout, not its content (an MR or fork branch checked out inherits it); worktrees and moved checkouts are asked again; `state export` marks `# root no longer exists`; root prefixes deferred | review; designer (prefixes deferred) | §9.10, §12.3, §19, PT-C29, PD60 |
| P8.1-10 | L9: §9.11's default omitted D40's `gitlab.com` fallback | stated in §9.11 and the README residual-risk text, with the remedy `[hosts."gitlab.com"] remote-reads = false` | review | §9.11, §12.3, §14 R18, PD58 |
| P8.1-11 | nits | `state export` without a global config defaults to `toml`; the `gitlab.com` key check compares lowercased keys without `:443`; `registry`/`remote-reads` on a host of another `kind` is a global config error; PT-C28's row before PT-C29; P8-8 before P8-9 | review | §9.10, §9.11, §11.2, §13.2, this log, PD59, PD60 |

## Revision 8 (2026-11-14): change log

Input: owner round 7 (`notes.md`, "Owner decisions round 7"): O-3 = yes with a personal gate,
O-2 = yes (global only) with a per-host allow-list for remote reads, L10 confirmed; main's
calls on the gate's prompt; the owner's round-7 addition (feed remembered answers back into the
configuration) and main's note on the Home-Manager module's strict `[hosts]`. V's rows are
R8-n. New decisions PD56–PD61; revised ones say "(rev. 8)". New scenarios PT-C24–PT-C32;
new milestone M-R. §16 has no open owner question of
this document left; V §18 lists the designer's calls the owner may veto.

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P8-1 | O-3 (review M3) | a repository's `.pin-toolkit.toml` may turn the five remote reads on (as rev. 7 designed); new **personal** setting `[repo-remote-reads] mode = "allow" \| "ask" \| "ask-once" \| "deny"` (default `allow`; global file, env `PIN_TOOLKIT_REPO_REMOTE_READS`, CLI `--repo-remote-reads MODE`; a config error in a group or repository file: a repository must not loosen its own gate). The gate acts only on switches the repository file **widens** (on with it, off without it); `deny`, a declined prompt or `ask`/`ask-once` without a terminal leave them off | owner (O-3 yes, the four modes, default `allow`, env/CLI for CI); main (setting form, non-interactive = deny with a warning naming env and flag); designer (name and table form, the "widens" rule, which layers are gated, `--config` file not gated) | §0, §6.3, §7.1, §9.9, §9.10, §10.2, §11.1, §11.6, PD49, PD56 |
| P8-2 | O-3, "ask first time" | the prompt (stderr only; stdin and stderr terminals and not CI; once per project before its pass; hosts, switches, repository and which hosts get a token named); `ask`: yes / no for this run; `ask-once`: yes / always / no / never. `always` and `never` are **state**, not config: they are remembered in the tool-written `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` (default `~/.local/state/pin-toolkit/`; like mise's trust and direnv's allow list); nothing ever writes `config.toml` (it may be a read-only Home-Manager link). Key = canonical project root + origin; an `always` entry holds the switches and hosts and decides while the request is a subset of it (a larger request asks again); a `never` entry holds the repository only. Atomic write (temp file + rename, 0600); an unwritable directory keeps the answer for this run with a `config` warning; an unreadable file is ignored and not overwritten; revoke = delete the entry or the file; never read or written in CI. A **declarative list** in the global config, `[repo-remote-reads] allow = […]`, `deny = […]` (same keys as the state entries), pins decisions in Nix; its entries win over the mode and the state file. After `always`/`never` one stderr hint shows the config snippet that makes it permanent (the Home-Manager form when `config.toml` is a `/nix/store` link or not writable; P8-9: in `state export`'s form, naming the command). `config show` prints the state path | owner (ask, ask-once, remembered; state not config, declarative list for Home-Manager, hint, `config show`); main (separate file, key, re-ask on growth, four answers, deny entries with a `-v` note); designer (table and key names, format, identity, `never` = the repository, config entries win over the mode too, failure handling, no lock, no subcommand) | §9.10, §10.2, §13, PD57 |
| P8-3 | review M3 | not a config error; a stated residual risk: README "Remote reads" says what a cloned repository can turn on under the default `allow` and how to be asked instead; threat rows in §6.4; risk R18 | owner (O-3 yes); designer (text) | §6.4, §12.3, §14 |
| P8-4 | O-2 | `[hosts."<gitlab host>"] registry = "<host[:port]>"` in the global config only: §11.2 step 2b derives the own registry path offline (`<registry>/<origin path, lowercased>`); through `canonical_host`; a host in `PUBLIC_REGISTRIES`, a path, or the key on `gitlab.com` is a global config error. It gives `trust-gitlab-registry` its host (§11.4) and V's `$CI_REGISTRY_IMAGE`/`$CI_REGISTRY` offline | owner (yes, global only); designer (validation, order after step 2) | §0, §11.1, §11.2, §11.4, §11.6, §19, PD59 |
| P8-5 | O-2, owner addition | per-host allow-list for remote reads: `[hosts."<h>"] remote-reads = true \| false` (a bool; global only). A remote read of kind K to host h is made iff switch K is on (after the gate) **and** h is allowed; allowed = the primary GitLab host (D40; unless its entry says `false`) and every global `[hosts]` host with `remote-reads = true`. `token-env` becomes optional for `kind = "gitlab"`, so a host can be allowed for anonymous reads | owner (allow-list per host); designer (bool, not kinds; primary allowed by default; no env/CLI, deferred; `token-env` optional) | §9.11, §11.1, §11.3, §11.6, §19, PD58 |
| P8-6 | L10 | no change here: V §5.9 says plainly that use-site pins are configurable (per case on/off plus regex, default off; use-site literals through `where = "literal"` rules); no new switch (designer's call: no gap found) | owner (confirmed); designer | §16 |
| P8-7 | milestones | M-C builds the `[hosts]` keys `registry` and `remote-reads` (step 2b, the host test for `own-path-api`); new **M-R** (after M-O) builds `repo-remote-reads`, the prompt and the remembered-answers file; V1e-1, V1e-2 and V1f apply the host test to their reads | designer | §17; V §15.1 |
| P8-8 | open lists | O-2, O-3 and L10 leave §16; the deferred `registry` row of §19 is now designed; §19 gains env/CLI for the host allow-list and a `state forget` subcommand (P8-9) | designer | §16, §19 |
| P8-9 | owner round 7 addition (state → Home Manager) | `pin-toolkit state export [--format toml\|nix] [--all]` prints the remembered answers not yet in the configuration as `[[repo-remote-reads.allow]]`/`deny` blocks or as a Home-Manager module (default `nix` when the global config is a `/nix/store` link or not writable); `pin-toolkit state prune` removes the state entries the configuration already holds, and only those; `config show` prints `{n} remembered answers are not in your configuration; run pin-toolkit state export`; the hint after `always`/`never` names `state export`. Sorted, escaped, round-trip-exact output; no secrets (origins with a scheme or `@` are invalid entries). Both refuse in CI | owner (the commands, the notice, the hint, deterministic, no secrets, M-R); designer (names `--all`, "in the config" = covered by a declarative entry of the same answer, array-of-tables form, a module file for Nix, errors, CI refusal, delete an empty file) | §6.6, §9.10, §12.1, §12.3, §13, §17, §18, §19, PD57, PD60 |
| P8-10 | main: the M6 module's `[hosts]` submodule is strict | M-C adds `registry` (`nullOr` a `host[:port]` pattern) and `remote-reads` (`nullOr bool`) to the module's typed host submodule (unknown keys fail evaluation, so without them the new keys could not be set from Nix); `token-env` stays `nullOr` (optional in the binary from M-C). `[repo-remote-reads]` passes the free-form `settings` type (lists of attribute sets are TOML values; lists from several modules are concatenated); M-R adds the check cases and the README example. Config validation of `root` is lexical, so the build-time `config show` passes in the sandbox | main; designer (types, check cases, placement) | §17, PD61 |

## Revision 7 (2026-11-13): change log

Input: the Opus review `design-review-r6.md` (M4, L2, L3, L7, L8, L9; H1, M1, M2, L1, L4–L6
are V's) and main's decisions on it. V's rows are R7-n (V's change log). New decisions
PD52–PD55; revised ones say "(rev. 7)". Nothing is applied for O-2, O-3 (the review's M3) and
L10: they are listed in §16 for the owner.

| # | Finding | Change | By | Where |
|---|---|---|---|---|
| P7-1 | M4 (a): `unresolved (tag moved: …)` of the M4b-3 moved-tag guard had no reason class | new reason class `moved` (10 classes now) and warning class `moved`; `unresolved (releases: …)` is `error`; the summary gets a `moved` line (first in the order, with the hint to verify the move and re-run with `--accept-moved`); a warn-level move is a warning of class `moved`, a quiet one a `verbose` note; PT-V11 lists the class, new PT-V14 | main | §10.2, §10.3, §10.6, §13.2, §13.4, PD43, PD53 |
| P7-2 | M4 (b): the guard's settings had no place in the migration, defaults or layers | `[release_age] releases`/`undated` become `[pin] release-age-releases`/`release-age-undated` (env names unchanged, no CLI flag); `[moved_tags]` stays its own table (`git_exact`, `image_exact`, `floating`, `rules`) with `PIN_TOOLKIT_MOVED_*` and `--accept-moved` unchanged, in the group, repository, env and CLI layers (not global, PN4); the three actions, `releases = true` and `undated = unknown` move into `defaults.rs` (one defaults module); M-C migrates them | main; designer (names, group layer, keeping `[moved_tags]`) | §7.1, §8.1, §8.6, §8.8, §8.9, §11.6, §17, §18, PD52 |
| P7-3 | M4 (b): `-v` | M4b-3 builds `-v`/`--verbose` and `PIN_TOOLKIT_VERBOSITY` (`default`, `verbose`) first; M-O extends them (`quiet`, `-q`, the global key, `debug` rules) instead of adding them | main | §10.1, §17 |
| P7-4 | M4 (c): the Releases API list is a core lookup | stated under "Not affected" in §9.9, in the §11.1 table and in the no-request property of §13.3 (same host, client and credentials as the tag list; only under `--update` with `min-age-days > 0`) | main | §9.9, §11.1, §13.3, PD54 |
| P7-5 | L2: "no local copy" is also printed when a copy exists but cannot serve the file | the "not read" texts use `<local>` (V §6.1): `no local copy` or the first local failure | review | §9.9, §10.2, §10.6 |
| P7-6 | L3: `trust-gitlab-registry` silently does nothing in a local self-managed run with `own-path-api` off | said in §11.4; one warning (class `config`) when the key is set and has no effect | review; designer (a warning, not a note) | §11.4, §10.2, PD55 |
| P7-7 | L7 | the A3 note is one per (site, name, reason) | review | §10.2 |
| P7-8 | L8 | `-match` is anchored, the guard's `rules` are an unanchored search; both stated side by side in §8.10 and the README | review | §8.10, §12.3, PD48 |
| P7-9 | L9 | "no default depends on CI any more" corrected: `ByCi` is gone, but PD33 and PD44 still depend on CI | review | §7.1 comment, P6-3 |
| P7-10 | M3 (= O-3), O-2, L10 | **not applied**; owner's answers pending. Each is listed with the review's recommendation and what changes if yes or no | main | §16 |

## Revision 6 (2026-11-13): change log

Input: owner round 6 (notes.md): both designs approved with three additions, A1 (resolve
anyway), A2 (remote resolution off by default) and A3 (verbose notice per variable not
resolved), plus O-1 = yes. V's rows are R6-n; the cases, the written form and the scenarios
live in V (§5.9, VD64–VD68).

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P6-1 | A1 | `[pin.resolve-anyway]`: per case an on/off key and a `-match` regex (Rust `regex`, whole name); defaults off and empty in `defaults::RESOLVE_ANYWAY`; group and repository layers (not global, PN4; no env, no CLI, as `pin.own`); not leak-capable (V's leak guard runs after it) | owner; designer (layers, regex form) | §0, §7.1, §8.8, §8.9, §8.10, §11.1, §11.6, PT-C21, PD48 |
| P6-2 | A2 | Every remote read for resolution has a switch, default off: `api-includes`, `api-sources`, `api-downstream`, `check-upstream`, `own-path-api`; env and presence-only CLI each; settable in every layer. Registry lookups and the ref resolution of a pinned reference are not affected | owner; designer (names, layers) | §0, §3, §7.1, §9.2, §9.6, §9.9, §11.1, §11.2, §11.6, §12, PT-C22, PD49, PD50 |
| P6-3 | A2, O-1 | `check-upstream` defaults off everywhere (supersedes rev. 4's "on outside CI"); the global config may set it (O-1 = yes); `ByCi` removed (no plugin default depends on CI any more; rev. 7, L9: PD33 and PD44 still do) | owner | §7.1, §9.8, §11.6, §16, PD24 |
| P6-4 | A2 | `own-path-api` off: the derived own path is unknown on a self-managed host in a local run (gitlab.com and GitLab CI unchanged); a `verbose` note replaces the `trust` warning when the switch is the reason | owner; designer (note) | §10.2, §11.2, PT-C12 |
| P6-5 | A3 | `-v` (or `verbosity = "verbose"`): one note per variable found but not resolved, with the reason; no new key; default output and JSON unchanged | owner; designer (no new key) | §10.2, PT-V13, PD51 |
| P6-6 | A2 | Summary class `follow` also covers "a remote read is off" | designer | §10.6 |
| P6-7 | owner round 6 | Open for owner: O-2 (registry host per GitLab host, conflicts with the closed V-Q3), O-3 (may a repository turn remote reads on) | designer | §16 |
| P6-8 | milestones | M-C builds `own-path-api`; V1d the resolve-anyway table; V1e-1 `api-includes`, `api-sources`; V1e-2 `check-upstream` (now off, global); V1f `api-downstream` | designer | §17 |

## Revision 5 (2026-11-13): change log

Inputs in authority order: main's decisions on `design-review-r4.md` (M1–M3), owner round 5
(notes.md), the review's Lows L1–L9 where the fix is a sentence. V's rows are R5-n; the
review's optional owner question is V's open question O-1.

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P5-1 | r4 M1 (V R5-1, R5-2) | A repository-layer `[plugins.gitlab-ci.sources]` URL applies only to includes and triggers written in the repository's own files, never to an address in a followed file; a file read from a local copy has the copy's origin host as its file host (V VD59) | main (reviewer's fix) | §6.2, §11.1, §11.6 |
| P5-2 | r4 M2 (V R5-3) | V1's baseline is the commit V1a starts from (contains G1 and the M-P/M-O/M-C snapshot changes) | main | header |
| P5-3 | r4 M3 (V R5-4) | `$CI_REGISTRY_IMAGE` from the derived path is this project's value only; a downstream project's is unknown unless computable offline (gitlab.com) | main | §11.2 |
| P5-4 | r4 L1 | In CI a group file needs `group-config-in-ci` **and** a named global config whose `trusted-groups` lists its folder (PD44); condition 6, the CI note, §11.1, PD33, `TRUST_NOTICE`, README and PT-G11 say so | review | §0, §6.1, §10.3, §11.1, §12.1, §12.3, PT-G11, PD33 |
| P5-5 | r4 L2 | `Trust.gitlab_server` ("ours" for components and project includes) is set only when the §6.5 server is the primary GitLab host or bound in the global `[hosts]`, as §11.2 step 3; a repository's `gitlab-hosts` cannot make its server "ours". PT-C19 variant, planted violation | review | §8.3, §11.3, PT-C19, §13.4, PD38 |
| P5-6 | r4 L3 (V R5-5) | VD58's warning becomes a `verbose` note when the file host has no bound credential and answers 401/403/404 | designer | §10.3 |
| P5-7 | r4 L5 (V R5-7) | Orphan note: count-dependent noun (`1 variable`), cross-reference V §6.1 and §7, suppressed with the block (`--no-summary`, `quiet`) | review; designer | §10.6 |
| P5-8 | r4 L6 | M-D row: the §7.1 constants of rev. 3 only; later constants land with their readers (§17) | review | §17 |
| P5-9 | r4 L7 | D-numbers in merge order, PDs first | review | header |
| P5-10 | r4 L4 (optional owner question) | Not decided: V O-1 (`check-upstream` in the global config); §9.8 and §11.6 keep "not global" until answered. (rev. 6: answered yes, P6-3) | main | §9.8, §16 |

## Revision 4 (2026-11-13): change log

Inputs in authority order: owner round 5 (notes.md), `design-review-r3.md` (H1, M1–M4, L1–L10,
nits), `open-questions-r3.md` (all recommendations accepted). V's rows are R4-n.

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P4-1 | review H1; owner round 5 | Derived own path: the projects API is asked only on the primary GitLab host or a host bound in the global `[hosts]`, never on a host only a repository's `gitlab-hosts` adds; the resolve set is repository-widenable and is no trust signal | owner, review | §11.1, §11.2 step 3, PD36, PT-C12, §13.4 |
| P4-2 | review M3; owner round 5 | `pin.own` (group and repository layers): `own` for `whose` only, never a safe destination; `own ⇔ ours ∨ pin.own`; the §4.6 table corrected (rev. 3 claimed "same `whose` on every machine"); PA7 holds for local runs only | owner (designer's call on layers) | §2 PA7, §4.6, §8.1, §8.3, §8.8, §11.3, §11.6, §13.3, PD38, PD45, PT-C20, R13 |
| P4-3 | review M4; owner round 5 | In CI the global config at its default path is not read; `--global-config PATH`, `PIN_TOOLKIT_GLOBAL_CONFIG`; `-v` note; PA8 now holds | owner (designer's call on surface) | §2 PA8, §5.8, §6.4, §6.5, §6.6, §7.1, §11.1, §11.6, §12.1, PD44, PT-G15, R14 |
| P4-4 | review M2; owner round 5 | `[plugins.gitlab-ci] check-upstream` (V VD58): key, `PIN_TOOLKIT_CHECK_UPSTREAM`, `--check-upstream`; default on outside CI, off in CI (`ByCi`) | owner (designer's call on CLI) | §3, §7.1, §9.2, §9.4, §9.5, §9.8, §11.1, §11.6, PD24 |
| P4-5 | owner round 5 (`$CI_REGISTRY_IMAGE`) | The derived own path is also the value of `$CI_REGISTRY_IMAGE` in V (VD60): `Ctx::own_registry_path`, `ProjectEnv.registry_image` | owner | §8.9, §9.2, §11.2 step 4, §11.3 |
| P4-6 | policy Q9; owner round 5 | Entry hosts canonicalised by the one `canonical_host` of registry credentials (moved to `pin_core::registry_host`); `PUBLIC_REGISTRIES` extended with suffix patterns; typo guard, not a boundary; override deferred | owner (designer's calls on list and move) | §7.1, §8.3, §11.1, §11.2, §12.3, PD47, PT-C18, R15, §19 |
| P4-7 | V-Q7 (owner round 5) | Summary gains the orphan-root note (V VD61), also as the block's only content; not in JSON | owner (designer's call: no JSON) | §10.2, §10.6, PD41 |
| P4-8 | V-Q11 | Leak-guard reason text names host, label and both remedies | owner | §10.6 |
| P4-9 | review L2 | A `$NAME` read at a site of a kind off everywhere is an occurrence `pinning off by {rule}` (V VD9) | review | §8.5 |
| P4-10 | review L5 | `send-followed-text` warns whenever it is on, also when nothing was sent | review | §10.2, §11.5 |
| P4-11 | review L6 | A loose project's root file in a trusted group folder is its innermost group layer | review (designer's call) | §5.1, §6.1, PD46, PT-P12, PT-G16 |
| P4-12 | review L7 | Reason classes set where a skip is created (`Skip { class, text }`); the builder's mapping table removed | review | §10.6, §17, PD43 |
| P4-13 | review L3, L9 | §11.1 rows for repository-chosen API reads, the derived path, report output (V VD62), global config in CI; `pin.own` is not an allow-list | review | §11.1 |
| P4-14 | review L10 | PD13 attributed as "owner (round 3, implied)" | review | PD13 |
| P4-15 | review nits | §9.2 `origin: Option<Remote>`; `TRUST_NOTICE` names the CI rule for group and global configs | review | §9.2, §12.1 |
| P4-16 | policy Q8, Q10–Q12 | Recommendations accepted: kept as designed; questions closed | owner | §16, PD32, PD36, PD40, PD41 |
| P4-17 | review M1, L1, L4, L8 | V only (VD55, VD52, VD47, VD63); no change here beyond references | — | V |
| P4-18 | milestones | M-C and M-G scopes grow (P4-1, -2, -3, -6, -11); V1e split into V1e-1/V1e-2; V2a after V1g; constants land with the milestone that reads them | designer | §17 |

## Revision 3 (2026-11-12): change log

| # | Input | Change | By | Where |
|---|---|---|---|---|
| P3-1 | owner round 3 Q5, round 4 Q5; policy Q3; review M7 | Group configs are read only in folders listed in the global `trusted-groups` (entries strictly below `$HOME`); never outside `$HOME`; a directory inside a repository (it or an ancestor up to `$HOME` has `.git`) is never a group folder. An untrusted group file is a `trust` warning | owner, review | §6.1, §6.4, PD8, PD9, PD32 |
| P3-2 | owner round 4 Q5 | With `CI` set, no group layer and no group folders (also not as follow sources, V §6.1) unless `group-config-in-ci` (global key, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI`, `--group-config-in-ci`); README warning | owner | §6.1, §11.6, §12.3, PD33 |
| P3-3 | owner round 3 (review M8) | Between file layers a nearer list replaces a farther one; `[]` clears. `pin.rules` keep their per-layer ranks | owner | §6.2, PD34 |
| P3-4 | policy Q1 | Precedence: closest layer first, then specificity. Key `(layer, n, k, index)`; `class` dropped | owner | §4.3, §8.4, PD13 |
| P3-5 | owner round 3 Q6, round 4 Q1+Q6; policy Q7 | One list `trusted-registries` ("ours": safe destination **and** `own`) replaces `pin.own` and the implicit own entries. Default: the project's own registry path (derived, §11.2). `trust-gitlab-registry` opt-in for a self-managed GitLab's whole registry host. Never a whole public registry | owner | §8.3, §11, PD35–PD38 |
| P3-6 | owner round 3 (general principle) | Every option that may leak has an allow-list; table of options and lists | owner | §11.1, PD39 |
| P3-7 | owner round 4 (end-of-run report) | End-of-run summary on stderr, grouped by reason class, with warnings; `--no-summary`; JSON gains `reason_class` and `warnings[].class` (additive, schema 1) | owner | §10.2, §10.4, §10.6, PD41, PD43 |
| P3-8 | owner round 3 Q1 (`--help`, man page, README) | `--help` trust notice, man page from clap (`clap_mangen`) shipped in the Nix package and dist, README "Leak guard" | owner | §12, PD42 |
| P3-9 | owner (all defaults central) | `defaults.rs` gains every new default; `OWN`, `NEVER_IMPLICITLY_OWN` and the version probe cap removed | owner | §7.1, §7.2 |
| P3-10 | review M5; policy Q5 | `follow = false` means V's skip (VD41), not "opaque"; one switch (key, `PIN_TOOLKIT_FOLLOW`, `--no-follow`), no `follow-remote` | review, owner | §9.6, PD24 |
| P3-11 | review M3; owner round 3 Q3 | `where_off` removed: the variable pass always runs (VD34 rev. 3); PD31 rows apply to definition groups too | owner, review | §8.5, §9.3 |
| P3-12 | review M10 b | `style = version` checks exactness only (≥ 3 release parts → existence check); converting floating tags is deferred | review | §8.7, PD22, §19 |
| P3-13 | review M10 d | `config show [PATH]` (PD14) and the per-project gitignore re-walk (PD4) deferred | review | §5.3, §6.6, §19 |
| P3-14 | review L9 | A project's config error skips that project; exit 2 at the end; global/env/CLI errors stay fatal | review | §5.8, PD5 |
| P3-15 | review L1, L2 | Header fixed (VD1–VD57, dependency sentence); passes run per project, then per plugin | review | header, §5.9 |
| P3-16 | review M6 | One milestone order for both designs, in V §15.1; §17 points there with this document's acceptance scenarios | review | §17 |
| P3-17 | policy Q2 | Submodules stay projects; R2 gets escape hatches and a README note on dirty submodules | owner | §5.2, R2 |
| P3-18 | policy Q6 | `quiet` hides `ok` and `skipped` rows (PD27 confirmed) and the summary | owner | §10.2 |
| P3-19 | policy Q4 | `style = version` skips branches and floating component versions (PN5 kept, Q4 closed) | owner | §8.7 |
| P3-20 | owner round 4 Q4 (downstream pipelines) | The reader rule (pull is fine, non-pull uses block) is stated once in V §5.6 (VD53); here only its summary class and README place | owner | §9.7, §12.3 |
| P3-21 | `git-lib-eval.md` (foreign-owned checkouts) | `trusted-groups` is also the allow-list for checkouts owned by another user (VD49), like git's `safe.directory` | designer | §11.1 |
| P3-22 | review L7 | Owner check refuses symbolic links and compares canonical paths | review | §6.4, PD11 |
| P3-23 | review nit | Prefixed IDs (`PT-`, `PG`, `PN`, `PA`) | review | everywhere |

Revision 2 (aligned with the variable design rev. 2): no `variables` key, `--no-variables`
rules, `off` rows, `where_off`. Revision 1: first draft.

---

## 0. Summary

1. **Project** = one git repository (a directory with a `.git` entry, directory or file). A run
   finds every project below its walk start. Each project gets its own config, its own globs
   (relative to its own root), its own policy and its own pass. Rows stay one flat list; paths
   stay relative to the current directory. JSON gains `projects` and `warnings`.
2. **Group config**: a `.pin-toolkit.toml` in a non-repository directory above a project,
   inside a folder the user listed in the global `trusted-groups`, below `$HOME`, owned by the
   current user. Ignored in CI unless `group-config-in-ci` is on and a named global config
   lists the folder in `trusted-groups` (rev. 5, PD44). Layers:
   `default < global < group (outer…inner) < repo < env < cli`; a nearer list replaces.
   (rev. 4) In CI the global config itself is read only when named (`--global-config`,
   `PIN_TOOLKIT_GLOBAL_CONFIG`, PD44).
3. **One central defaults module** `crates/pin-toolkit/src/defaults.rs` for policy defaults. Code, `config show`
   and the README defaults block read it. A test compares the README block with
   `config show`. (rev. 8.2, K D100: registry keys' defaults are the registry's; `defaults.rs`
   keeps the policy defaults only; PD16 is narrowed the same way.)
4. **Pinning policy** `[pin]` (settings for every reference) plus `[[pin.rules]]` (settings
   for a category). Selectors: `what` (plugin or plugin:kind), `where` (`literal`, `variable`,
   `variable-part`; reserved `input-default`, `recipe`), `whose` (`own`, `third-party`).
   Settings: `style` (`digest`, `version`, `off`), `update`, `update-major`, `min-age-days`,
   `release-age-unknown`. The closest layer wins, then the more specific rule. `[update]`,
   `[release_age]` and `kinds` are removed.
5. **Trust**: `trusted-registries` lists what is "ours": registries that may receive text from
   followed files (V's leak guard) and that count as `own`. Default: the project's own
   registry path (rev. 4: asked of GitLab only on the primary host or a global `[hosts]`
   host, PD36). (rev. 4) `pin.own` adds `own` without trust (PD45). Every option that may
   leak has such an allow-list (§11.1).
6. **Verbosity**: `quiet < default < verbose < debug`. Four stderr classes: error, warning,
   note, debug. An **end-of-run summary** groups what was skipped or blocked and why, with the
   warnings. JSON stdout never depends on verbosity. Warnings never change the exit code.
7. **Help**: `--help` and a man page (generated from clap) carry a short trust notice; the
   README explains the leak issue in plain language.
8. (rev. 6, owner round 6) **Resolve anyway** (`[pin.resolve-anyway]`, §8.10): each case
   where V could pin but something elsewhere might break gets an on/off key and a variable
   regex; default off. **Remote reads** (§9.9): every network read made only to resolve
   variables (Files API, `sources` URLs, downstream files, check-upstream, the projects API
   for the own path) is off by default; local only is the default. **`-v`** prints a note
   for every variable found but not resolved.
9. (rev. 7) **Moved-tag guard** (the M4b-3 milestone, built before this design): its settings
   take the places of §7.1 (defaults), §8.6 (migration) and §11.6 (layers); its blocked rows
   have the reason class `moved` (§10.6); its Releases API list is a core lookup (§9.9).
10. (rev. 8, owner round 7) **Remote reads a repository turns on** (§9.10): a repository's file
   may turn the remote reads on; the personal `[repo-remote-reads] mode` (`allow` by default,
   `ask`, `ask-once`, `deny`; global, env, CLI) decides whether that applies, with a prompt on
   stderr, answers remembered as state for `ask-once` and a declarative `allow`/`deny` list
   in the global config (rev. 8.1: a remembered `never` holds in every mode; an env or CLI
   `deny` wins over the list; a loose project in a trusted folder is gated too). **Hosts for remote reads** (§9.11): a read goes only
   to an allowed host (the primary GitLab host, plus global `[hosts]` entries with
   `remote-reads = true`). **Offline own registry path** (§11.2 step 2b): the global
   `[hosts."<gitlab host>"] registry` key.

---

## 1. Intent

The owner runs pin-toolkit in a **group folder**: a directory holding many clones. Today
(verified on the DF1 build) such a run walks every repository but treats the group folder as
one repository. Globs match from the group folder, so `a/.gitlab/ci/x.yml` is missed. Each
repository's `.pin-toolkit.toml` is ignored. The owner wants each repository handled as if the
tool ran inside it, plus a shared config for the whole group.

The variable design adds new places where a pin can be written (variable definitions). The
owner agreed to make "what gets pinned, how, and with which update policy" a category table,
not a growing set of booleans. The same owner round asked for verbosity levels so that new
warnings ("external include could not be read") have a defined home. And the owner wants every
default in one place.

Rev. 3: following includes of other projects (V §6.1) means text from files the repository
does not control can end up in a registry request, and a hostile repository could make the
tool read local files (review H1). The owner's answer is an allow-list per leaking option
(§11.1), one list of trusted registries, group configs only from trusted folders and never in
CI by default, an end-of-run summary that shows what the guards blocked, and documentation in
`--help`, the man page and the README.

## 2. Goals, non-goals, anti-goals

Goals

- PG1. A run from a group folder gives, per repository, the same rows as a run inside that
  repository with `--repo-root` (same files, same config, same decisions), group config aside.
  Exception: `walk.gitignore` of a nested project (§5.3, deferred).
- PG2. A group config applies to every repository below it. Each repository overrides it.
- PG3. One rule table decides style and update policy per reference category. The common case
  stays one line (`[pin] update = true`).
- PG4. Every user-visible default is defined once.
- PG5. Four verbosity levels with a fixed message inventory; warnings visible in JSON.
- PG6. A single-repository run without new config keys prints the same human report on
  stdout as today.
- PG7. Every option that may leak data has an allow-list, and the default list is the
  smallest useful one (§11.1).
- PG8. One end-of-run summary tells the user what was skipped or blocked and why (§10.6).

Non-goals

- PN1. No parallel execution of projects (sequential; §5.9).
- PN2. No new report status, no per-row `where`/`whose`/`style` keys in JSON.
- PN3. No `--strict` (warnings → exit code). See §10.5.
- PN4. No group layer in the global config and no `[pin]` in the global config.
- PN5. No converting branch refs or floating component versions to tags under `style = version`
  (§8.7; policy Q4).
- PN6. No compatibility layer for `[update]`, `[release_age]`, `kinds`, `--kind` (D33).
- PN7. No group folders outside `$HOME` (policy Q3; a later `PIN_TOOLKIT_GROUP_ROOT` can add it).
- PN8. Items deferred in §19 (`config show [PATH]`, per-project re-walk, floating-tag
  conversion).

Anti-goals (must not happen)

- PA1. A config file written by another user, or a group config in a folder the user did not
  list in `trusted-groups`, changes a run.
- PA2. A group or repo config sets credentials, the primary GitLab host, `json` or
  `concurrency` (spec §7.3).
- PA3. Variables, globs or config leak from one repository into another. (Followed includes
  are read as text by the variable design, V §6.1; their variables never become another
  project's.)
- PA4. Any verbosity level, or the summary switch, changes stdout in `--json` mode, or the
  exit code.
- PA5. A debug or verbose line contains a secret (D66 allow-list stays).
- PA6. `style = version` removes an existing digest as a side effect.
- PA7. A repository config marks a destination as trusted, or chooses which local files the
  tool reads (review H1). (rev. 4, review M3: in CI the repository also writes the job's env
  and argv, so this holds for local runs; §11.6.) (rev. 8, *owner* round 7 O-3) Turning a
  remote read on is not trust: a repository may do it, and the personal `repo-remote-reads`
  (§9.10) decides whether it applies; the hosts such a read may reach come only from the
  user's own configuration (§9.11). A repository file setting `[repo-remote-reads]` is a
  config error (§6.3).
- PA8. A CI job reads a configuration file outside its checkout by default (shared runner
  build directories, `owner-questions-research.md`). (rev. 4, review M4: now also true of
  the global config, which CI reads only when named, PD44.)

## 3. Constraints

| Constraint | Source | Consequence here |
|---|---|---|
| Git root = first ancestor with a `.git` entry (dir or file) | spec §6.3, `walk::git_root` | a project root is the same test |
| Globs (`globset`, `literal_separator`) match the path relative to the git root | spec §6.3, D62 | relative to the **file's own** project root |
| Display paths relative to cwd for walked files, as passed for explicit ones | spec §6.3 | unchanged; rows need no project prefix |
| Repo config and repository content are untrusted | spec §7.3 | group/repo cannot set `hosts`; repo cannot set trust keys (§11.6); non-repo config files need an owner check (§6.4) |
| Argv and environment are trusted | spec §7.3 | trust keys may come from env and CLI |
| `json`, `concurrency`, `[hosts]` are global-only | spec §7.1, `repo::GLOBAL_ONLY` | also forbidden in group configs; new global-only keys in §11.6 |
| Fatal → stdout empty, exit 2, also with `--json` | D43 | global/env/CLI config errors stay fatal; a project's config error is not (§5.8) |
| Exit 0/1/2 = `Report::exit_code(check)` | spec §6.5 | computed once over the merged report |
| `--debug` is not a config key and changes no stdout | D66 | `verbosity` config key excludes `debug` |
| Presence-only flags, no `--no-*` twins (rev. 8.3: superseded by the pairs of PD64) | T-D8 | `-q`, `-v`, `--no-follow`, `--pin`, `--no-summary`, `--send-followed-text`, `--group-config-in-ci`, (rev. 4) `--check-upstream`, (rev. 6) `--api-includes`, `--api-sources`, `--api-downstream`, `--own-path-api` (`--global-config PATH` and, rev. 8, `--repo-remote-reads MODE` take a value) |
| Unknown `PIN_TOOLKIT_*` only warns | spec §7.1 | new vars added to `pin_core::keys::env_names()` (rev. 8.2; was `KNOWN_VARS`) |
| No real users yet | D33 | old keys are removed, not aliased |
| One file = one plugin; scan pure; resolve via `Ctx` | D10, D11, D38 | policy and trust lookups go through `Ctx` |
| `ignore` crate: a nested `.git` stops the parent's `.gitignore`/`info/exclude`; `.ignore` crosses | `ignore` 0.4.34 `dir.rs` (`stops_at_git_dir`) | discovery of nested projects needs no new walker |
| `CI_JOB_TOKEN` cannot call `GET /projects/:id` | GitLab "Job token access" | in CI the own registry path comes from `CI_REGISTRY_IMAGE` (§11.2) |
| GitLab projects API returns `container_registry_image_prefix` | GitLab API | the own registry path of a self-managed project (§11.2) |
| Shell-executor build directories can lie below the runner's `$HOME`, shared by jobs of one uid | `owner-questions-research.md` | no group layer in CI by default (PD33) |

## 4. Approaches considered

### 4.1 Project boundary

| | A. One project per run (today) | B. One project per git repo found (**pick**) | C. One project per directory with a `.pin-toolkit.toml` |
|---|---|---|---|
| Group folder run | misses files, wrong config | same as per-repo runs | depends on where files happen to be |
| Variable scope | crosses repos | one repo (owner: "variables never cross repos") | arbitrary |
| Cost | none | discovery + per-project config load | same as B |

B is the owner's decision (round 2).

### 4.2 Group config lookup

| | Walk start only | Filesystem root | Strictly below `$HOME`, owner-checked | **Below `$HOME`, in a `trusted-groups` folder, owner-checked, not in CI (pick)** |
|---|---|---|---|---|
| Same result from `G` and from `G/a` | no | yes | yes | yes |
| `/tmp`, `/builds` (shared CI volumes) | n/a | read: another job can drop a policy file | never read | never read |
| A clone of someone else's repository that contains a stray `.pin-toolkit.toml` in a subfolder holding further clones | read | read | read | read only if the user listed that folder |
| Shell-executor CI below the runner's `$HOME` | n/a | read | read | not read (CI) |
| Server group folders outside `$HOME` | yes | yes | no | no (PN7) |

The pick is the owner's (rounds 3 and 4, Q5); the `$HOME` bound stays (policy Q3).

### 4.3 Rule precedence across layers

| | **Layer first: closest layer decides, specificity inside (pick)** | Specificity first in files, env/CLI above (rev. 2) | Specificity first everywhere (CSS) |
|---|---|---|---|
| Group `whose = third-party, min-age-days = 7`, repo `[pin] min-age-days = 1` | third-party gets 1 | third-party gets 7 | 7 |
| `--update` vs repo rule `whose = own, update = false` | CLI wins | CLI wins | repo wins (breaks "CLI wins") |
| A repository author predicts the result from its own file | yes | needs every group file | needs every file |

Owner decision (policy Q1, PD13): closest layer first, then specificity, then order. A
repository's file decides every setting it sets.

### 4.4 Rule table shape

| | `[pin.<selector-string>]` tables | **`[pin]` + `[[pin.rules]]` (pick)** | Booleans per category (`variable-part = false`) |
|---|---|---|---|
| Common case | `[pin."*"] update = true` | `[pin] update = true` | `[update] enabled = true` |
| New dimension later | new selector grammar | new optional key | new key per value |
| Readability | parse a string | plain TOML | fine until dimensions combine |

### 4.5 Verbosity transport

| | Each module prints | **Collect diagnostics, render once (pick)** |
|---|---|---|
| JSON `warnings` | impossible | free |
| Dedup ("include x unreadable" × 5 files) | no | yes |
| Ordering in tests | racy under concurrency | sorted |
| End-of-run summary | impossible | free |

Debug lines keep the existing live `Trace` (they must show where a slow run waits, D66).

### 4.6 Own and safe registries

| | `pin.own` + implicit own entries + a separate safe list (rev. 2 + review) | One list `trusted-registries` (rev. 3) | **`trusted-registries` (safe and own) + `pin.own` (own only) (rev. 4 pick)** |
|---|---|---|---|
| What the user maintains | two lists with overlapping meaning | one list: "ours" | one safe list; a repository may add `own` prefixes |
| Same `whose` on every machine | no (implicit entries from env) | no (rev. 4 correction, review M3): a personal global config, env or CLI adds to `trusted-registries`, so `own` differs per machine | for `pin.own` and the derived path, yes; personal `trusted-registries` may still add `own` |
| Repository can widen it | `pin.own` in a repo file (then not usable as a safe list) | no (PA7) | `own`: yes (`pin.own`); safe destinations: no (PA7) |

Owner decision (round 4, Q1+Q6); rev. 4 per review M3 and owner round 5 (PD45).

---

## 5. Projects

### 5.1 Definitions

- **Project root**: a directory `R` that contains an entry named `.git` (directory, file or
  symlink; existence is the test, as in `walk::git_root`). This covers clones, worktrees and
  submodules (`.git` file with `gitdir:`). `.jj` alone does not make a project.
- **Loose project**: when a walk base (cwd, `--repo-root` target or explicit directory) is not
  inside any git repository, its files outside every nested repository belong to a loose
  project rooted at that base. An explicit file outside every repository belongs to a loose
  project rooted at its parent directory, or at the cwd loose project if it lies below cwd.
  (rev. 4, PD46) Its root's `.pin-toolkit.toml` is a group layer when the root qualifies as
  a group folder, else its repository layer (§6.1).
- **Project of a file** `f`: the innermost project root among the ancestors of `f`; if none,
  its loose project. Unique, independent of how `f` was reached (walk or explicit path).
- **rel(f)**: the path of `f` relative to its project root, `/`-separated. Globs match `rel(f)`.
- **Origin of a project** (rev. 3): host and path parsed from its `remote.origin.url`
  (`pin_core::git::origin`, V's `.git/config` parser, VD24). Used for the derived own registry path
  (§11.2). A loose project or a repository without `origin` has none.

### 5.2 Discovery

1. Walk bases as today (spec §6.3, D62): cwd; the git root of cwd with `--repo-root`; each
   explicit directory. The walker settings are today's (`hidden(false)`, `.git` filtered).
2. While walking, every directory `D ≠ base` with a `.git` entry is recorded as a project root.
   The walk continues into `D`. The `ignore` crate already stops the parent's `.gitignore` at
   `D` (it treats `D` as a new repository); `.ignore` files still cross, as today.
3. A nested repository hidden by its parent's `.gitignore` is not discovered (the walker never
   enters it). With `--no-gitignore` it is.
4. Each walked file is assigned to its project (§5.1).
5. Nested projects are included (owner: "every git repo found by the walk"; policy Q2). This
   includes submodules and vendored clones that are not git-ignored (PD2). Escape hatches
   (R2): a `.ignore` or `.gitignore` line in the superproject naming the path (the walker never
   enters it); or a repository config inside the nested clone with
   `[plugins.gitlab-ci] run = false` (the README notes that a new file makes a submodule
   dirty, so the `.ignore` line is the usual choice).
6. A project's file set never contains a file of a nested project. Variable-design consequence:
   `ProjectFiles::get(rel)` also refuses paths inside a nested project root (GitLab cannot read
   files of a submodule either) (PD3).

### 5.3 Per-project `walk.gitignore`

Discovery walks with the **start project's** value (the project containing the walk base) for
every project. Rev. 3 (review M10 d): the per-project re-walk is deferred (§19). A project
whose own folded `walk.gitignore` differs from the start project's gets one `config` warning:
`project {display}: walk.gitignore = {v} from its config does not apply in a run started in
{start display}; run inside it` (PD4). A run inside the project applies its value as today.

### 5.4 Explicit paths

- Explicit file: project per §5.1, so it is pinned with **its own** project's config. This
  resolves spec §14.1 carry-over "explicit out-of-root path uses cwd repo's config".
- Explicit directory: a walk base (§5.2). Files directly in it belong to its enclosing project
  (possibly rooted above the directory, like a subdirectory run today).
- Dedup by normalised path as today; the display rule for duplicates is unchanged.
- `--repo-root` keeps D62: no PATHS; the walk starts at the git root of cwd (or cwd when not in
  a repository); nested projects below it are discovered as in §5.2.

### 5.5 Display

- File display: unchanged (relative to cwd for walked files, as passed for explicit files).
  Files of project `a` display as `a/…`, so rows need no prefix.
- Project display: the root relative to cwd, lexically (`.`, `a`, `..`, `../b`).

### 5.6 Report

- Rows: one flat list, sorted by display as today.
- Human: after the total line and the per-plugin lines, one line per project **only when the
  run has more than one project**: `project {display}: pinned: {n}, ok: {n}, updated: {n},
  skipped: {n}, unresolved: {n}` (`{display}` escaped). Then the follow-ups. A one-project run
  prints exactly today's text on stdout (PG6, PD7).
- JSON (additive, `schema_version` stays 1, as VD20): top-level `projects`, always present:
  `[{"root": "<display>", "group_files": ["<display>", …], "repo_file": "<display>" | null,
  "summary": {…}}]`, sorted by `root`. Top-level `warnings` (§10.4).
- `plugins` keyset = union of the plugins enabled in any project (D46 per run).
- Per-plugin lines (`ran`) = plugins that ran in any project.

### 5.7 Exit codes

One merged report, one `Report::exit_code(check)` (spec §6.5). This equals the maximum of the
per-project codes, because each condition (any error; any unresolved; check and any change) is
an existential over rows and errors. No new rule.

### 5.8 Config loading and errors

Order: discovery walk → load the global config (rev. 4: in CI only when named, PD44, §6.5),
env and CLI, then every project's group and repo layers (§6) → route → run. All configs are loaded before any network call. A group file
shared by many projects is parsed once.

Errors (rev. 3, review L9, PD5):

- Global config, environment and CLI errors are **fatal** as today (exit 2, stdout empty, D43).
- An error in a group or repo file, or a key that layer may not set (§11.6), is an error **of
  each project that loads the file**: the message names the file and key, that project's files
  are not processed (no rows), the other projects run, and the run exits 2 at the end. The
  error is reported once per file as a per-file error of the config file (spec §6.5: stderr
  line `pin-toolkit: {file}: {message}`; JSON as today's per-file errors).
- A one-project run therefore prints the error and no rows, exit 2 — as today, except that
  stdout carries the (empty) report instead of nothing.

### 5.9 Execution and shared state

- Projects run one after another, sorted by root display; inside a project the plugins run
  in route order, as today (VD15: concurrency per plugin pass) (PD6: deterministic, and the
  shared memo serves later projects). Rev. 3 (review L2): the unit of work is (project,
  plugin), project-major.
- Per run (shared): `ResolverEnv` (registry and GitLab base URLs, credentials, network trace),
  the lookup memo, the OCI client, the GitLab client cache keyed by host, `Diagnostics`
  (§10.3), the derived-own-path memo (§11.2). GitLab clients are built for the union of all
  projects' resolve sets.
- Per project: the effective config, `Policy` (§8), `Trust` (§11.3), the resolve set
  (`{primary} ∪ plugins.gitlab-ci.gitlab-hosts`; `Ctx::gitlab_enabled` checks it), the plan
  (enabled plugins, selections, globs), the routes.
- Credentials gating (D31, D37, D45) depends on the primary host, env and global bindings only,
  so it is the same for every project.
- Memo keys must not depend on project policy. Any memoised value that depends on
  `allow_major` or `min_age_days` must carry them in its key (builder verifies; R5).
- `Mode::Config` and `plugins` do not walk (§6.6).

### 5.10 Notices across projects

Plan notices (`skipped (plugin helm not in this build)`) are printed once per run, deduplicated
by text.

---

## 6. Group config

### 6.1 Lookup

For a project with root `P` (loose projects too), the group chain is every directory `D` with:

1. `D` a proper ancestor of `P`;
2. `D` strictly below `$HOME` (`HOME` absolute, same rule as `config::global_path`; no `HOME`
   → no group layer); compared on canonical paths (§6.4);
3. `D` is not inside a repository: neither `D` nor any ancestor of `D` strictly below `$HOME`
   has a `.git` entry (rev. 3, review M7, PD9). A submodule's superproject is skipped, and the
   group folder above the superproject still applies to the submodule;
4. `D` is a folder listed in the global `trusted-groups`, or lies below one (rev. 3, PD32);
5. `D/.pin-toolkit.toml` exists and passes the owner check (§6.4);
6. not a CI job (rev. 3, PD33; rev. 8.3, PD67 ★ owner decision, round 8): `is_ci` is false, where `is_ci` is true when the environment variable `CI` is set and is not empty, `false` or `0` (every "CI" test of this document means `is_ci`; `CI_SERVER_HOST` is not a CI signal, owner round 8), or
   `group-config-in-ci` is on. (rev. 5, review r4 L1) In CI, condition 4 can hold only when
   the global config is named (`--global-config`, `PIN_TOOLKIT_GLOBAL_CONFIG`; PD44, §6.5),
   because `trusted-groups` is a global key: `group-config-in-ci` alone enables nothing.

Order: outermost first (lowest precedence), innermost last. `$HOME/.pin-toolkit.toml` is never
read (the global config is the user-wide place; PD8).

**A loose project's own file** (rev. 4, review L6, PD46). A loose project rooted at `G` (§5.1)
with a `G/.pin-toolkit.toml`: if `G` meets conditions 2–4 (below `$HOME`, not inside a
repository, in `trusted-groups`), the file is the loose project's **innermost group layer**
(conditions 5–6 apply: owner check, CI rule; group schema, so trust keys are allowed) and
the loose project has no repository layer. Otherwise it is the loose project's repository
layer, as in rev. 3 (repository schema; owner check §6.4). So the same file is read with the
same schema and trust whether it serves the repositories below `G` (as their group file) or
the loose files in `G` (PT-P12, PT-G16). (rev. 8.1, review r8 M2) One exception: the
remote-read gate (§9.10) treats the file as the loose project's **repository file** for the
loose project's own files, so a `true` it adds for them is gated; for the repositories below
`G` it is a group layer, and gated for them as well unless `trusted-groups` lists `G` itself
(changed 2026-12-09, owner, T35a: option B; next paragraph). Identity without git:
(canonical `G`, no origin). (Changed 2026-12-09 (T35c, D605).) When `trusted-groups` lists `G` itself, the user
listed the folder: the file is an ordinary trusted group layer for the loose project too
(not gated, `sources` in the trusted slot), whichever folder the run starts in.

(Changed 2026-12-09 (owner, M-G checkpoint H1; owner, T35a: option B). Changed 2026-12-09,
T39a (D609, owner: "list each group folder you want trusted").) **A project's chain files in
folders not listed.** Only files in folders you list in `trusted-groups` are trusted group
files; every other `.pin-toolkit.toml` between a listed folder and a project is treated like
the project's own file. For every project, a loose project and a git repository alike, every
group file of its chain whose own folder `trusted-groups` does not list is treated exactly
like the loose project's own file above: group schema (trust keys allowed), owner check and
CI rule as for any group file, gated as that project's repository file (§9.10), and its
`sources` in the repository slot (a local path is a config error, as in a repository file).
Each keeps its place in the chain, so with nested entries a gated file can lie between two
trusted ones: with `trusted-groups = ["~/projects", "~/projects/x/sub"]` the unlisted
`~/projects/x/.pin-toolkit.toml` is gated for `x`, for `x/sub` and for every project below.
So an unpacked archive `G/x` gives the same configuration whichever folder the run starts in,
and a `.git` entry inside it (an empty file suffices) gates nothing extra: the user listed
`G`, not a folder below it. A `.git` entry ends the chain (condition 3) only in a proper
ancestor of the project root: the files from that folder down are not read for the project,
silently (§14.1 residual (b)); the files above it are read and gated as described. (H1 first
covered loose projects only; T35a extends it to repositories; until T39a the files at or above
the innermost entry containing the root were trusted, so with nested entries one file was
gated for some projects and trusted for others.) Files at listed folders stay ordinary trusted
group layers, and a repository's own root file stays its repository file; to trust a group
file, list its folder in `trusted-groups`. Between these files the nearest wins (§6.2), each
with its own group rank.

A `.pin-toolkit.toml` that meets 1–3 but fails 4 is ignored with one `trust` warning per file
and run: ``{path}: group config ignored: {dir} is not in trusted-groups ({global config
path})``. One that fails 6, or (rev. 5, review r4 L1) fails 4 in CI while no global config is
named, is ignored with one note instead: ``{path}: group config ignored in CI (it needs
group-config-in-ci and a global config named with --global-config whose trusted-groups lists
its folder)``.

`trusted-groups` (global config only, §11.6): a list of absolute paths or `~/…` paths, each
strictly below `$HOME` after canonicalisation; otherwise the global config is invalid (fatal):
``{global path}: trusted-groups[{i}] must be a folder below $HOME`` (`{i}` the entry's index,
never its value; changed 2026-12-09, D599). An entry admits
the folder and its subtree (condition 4); only a file in a listed folder itself is a trusted
group layer (D609, below). Default: empty (no group layer until the user opts in).

**Group folders** (`ProjectEnv.group_dirs`, §9.2) are the chain's directories meeting 1–4 and
6 that `trusted-groups` lists, with or without a config file (changed 2026-12-09, T35d, and
T39a, D609: a folder not listed itself is never one, whatever its file's role). They are where V looks for sibling checkouts (V §6.1), so
following reads no checkout outside a trusted folder and none in CI by default.

The walk start plays no role: running in `G`, `G/a` or `G/a/sub` gives `a` the same chain (PG1).

### 6.2 Layers

```
default < global < group₁ (outermost) < … < groupₙ (innermost) < repo < env < cli
```

`Effective::fold(&[Layer])` is unchanged in shape; group layers are ordinary layers between
global and repo. Fold rules per key (rev. 3, PD34):

- Scalars: last wins (spec §7.1).
- **List keys between file layers** (global, group, repo): the nearest layer that sets the key
  replaces every farther value; `[]` clears. This covers `files`, `gitlab-hosts` (already
  replaced), `ignore` and `image-paths` (concatenated before rev. 3) and `trusted-registries`.
- List keys from env and CLI: as today (`--image-path` adds to the folded file value and dedups);
  `PIN_TOOLKIT_TRUSTED_REGISTRIES` and `--trusted-registry` add the same way (§11.2).
- `pin.rules`: not a list in this sense; every layer's rules stay and carry their layer rank
  (§8.4). With closest layer first, a repository's `[pin]` already overrides every group rule
  for the settings it sets (designer's call: replacing would also drop group rules for
  settings the repository never mentions).
- `plugins.<id>.sources` (variable design): merges per key; the nearest layer's entry is tried first and the shadowed entries of farther layers are kept (V §5.3 `Source` lookup passes over a repository-layer entry for a followed-file want). (rev. 5, review r4 M1; spot-check L2)
  Each entry keeps its layer: a URL from the repository layer applies only to includes written
  in the repository's own files, never to an address in a followed file (V VD59).

### 6.3 Schema

Same parser and schema as a repository config (`config::repo::parse`), `version = 1` required,
plus the group-layer trust keys of §11.6 (`trusted-registries`, `trust-gitlab-registry`) and
local paths in `[plugins.gitlab-ci.sources]` (VD48). `GLOBAL_ONLY` keys are refused with the
layer named:
``{path}: `hosts` is a global-only key; it is not allowed in a group config``
(repo files keep "…in a repository config"). A repository file setting a trust key:
``{path}: `trusted-registries` is not allowed in a repository config (a repository cannot mark
destinations as trusted; see README "Trust")``. (rev. 8, PD56) A group or repository
file setting the personal gate: ``{path}: `repo-remote-reads` is a personal setting; it is not
allowed in a repository config (a repository cannot loosen its own gate; see README "Remote
reads")`` ("…in a group config" for a group file). The global-only `[hosts]` keys of rev. 8
(`registry`, `remote-reads`) are refused with the `hosts` message above. (rev. 8.3, PD65) A key is accepted in a group file only if its registry row has the `GROUP` layer bit, and in a repository file only with `REPO`; a refused key gets the message of its class. `repo::global_only()` means no `GROUP` and no `REPO`. `Layers::GROUP` lands with M-G (§17).

Paths inside any config file (`plugins.gitlab-ci.sources` values from the variable design) are
relative to the directory of the file that contains them. Globs (`files`) are relative to the
project root of the file being matched (PD10: a group's `files` must mean the same thing in
every repository).

### 6.4 Ownership check (security)

A config file that does not sit at a git root (group files, and a loose project's
`.pin-toolkit.toml`) must be a regular file (not a symbolic link; `symlink_metadata`) owned by
you or root (Unix: `uid()` is the effective user's or 0; D182, D520), and its directory is compared on its
canonical path for the `$HOME` and `trusted-groups` tests (rev. 3, review L7). Otherwise it is
a config error of every project that would load it (§5.8):
`pin-toolkit: {path}: not owned by you or root (a group config file must be; fix its owner or remove the folder from trusted-groups)`
for a group file (D596); a loose project's own root file keeps
`… not owned by you or root (a config file outside a git repository must be; use --config to read it anyway)`;
or `… is a symbolic link (a config file outside a git repository must not be)` (PD11). On
non-Unix targets the owner part is skipped.

Threats and answers:

| Threat | Answer |
|---|---|
| Another user drops `/tmp/.pin-toolkit.toml` or `/builds/.pin-toolkit.toml` (shared runner volume) to turn pinning off or `--check` green | never read: outside `$HOME` (§6.1) |
| Another job of the same runner uid drops a file in a shell-executor build directory below `$HOME` | never read in CI by default (PD33) |
| A cloned repository brings a folder of further clones with its own `.pin-toolkit.toml` | read only if the user listed that folder in `trusted-groups` (PD32); else a `trust` warning |
| A root-owned or foreign file under `$HOME`, or a symlink to one | owner and symlink check, config error |
| A group file sets credentials or the primary host | refused like in a repo config (§6.3); no new trust |
| A repository config sets `trusted-registries` or a local `sources` path | refused (§6.3, VD48; PA7) |
| Same-uid attacker outside CI | out of scope: it can edit the trusted global config too (spec §7.3) |
| Group config makes local and CI runs differ | inherent: CI clones one repository and ignores group files by default. Documented (R3) |
| (rev. 8, review M3, *owner* O-3) A cloned repository's `.pin-toolkit.toml` turns remote reads on (Files API, projects API, `sources` URLs, downstream files, check-upstream), so a local run uses the network with the user's token for an allowed host | accepted residual risk under the default `repo-remote-reads` mode `allow` (owner): the reads go only to hosts the user allowed (§9.11: the primary GitLab host unless it is a shared SaaS host (rev. 8.3, PD69), global `[hosts]` entries with `remote-reads = true`, narrowed by `remote-read-paths`, PD70), the token only to a host it is bound to (D31), followed text only to trusted registries (V VD47); the user can be asked (`ask`, `ask-once`) or refuse (`deny`, §9.10); README "Remote reads" says so (§12.3, R18) |
| (rev. 8.1, review r8 M2) An unpacked archive or source download (no `.git`) below a `trusted-groups` folder turns remote reads on in its own `.pin-toolkit.toml`, which §6.1 reads as a trusted group layer | the gate treats it as that loose project's repository file (§9.10, PD46): its `true` is gated under `ask`, `ask-once` and `deny`; identity (canonical root, no origin); for repositories below it the file is gated too (D608, 2026-12-09, owner option B), unless `trusted-groups` lists `G/x` itself |
| (rev. 8) A repository loosens its own gate (`[repo-remote-reads]` in its file) or names a host for remote reads (`[hosts] remote-reads`) | config error (§6.3); both are personal, global-only settings (§11.6) |
| (rev. 8) Another user plants or edits the remembered answers (`$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`) | read only when it is a regular file owned by the current user (the §6.4 owner and symlink rules); never read in CI (PD44's reason); a forged entry needs write access to the user's state directory, which is the same-uid case below |
| (rev. 4, review M4) A global config at the runner user's default path (`$HOME/.config/pin-toolkit/config.toml` on a shared runner, possibly another tenant's) binds credentials to a host, lists `trusted-groups`, adds local `sources` paths or turns on `send-followed-text` | not read in CI unless named with `--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG` (PD44, §6.5); a note says it was ignored |

### 6.5 `--no-config`, `--config`, `PIN_TOOLKIT_CONFIG`

- `--no-config` (rev. 8.2, O1): no global, group and repo layer for any project. `--config F`,
  `PIN_TOOLKIT_CONFIG` and `--global-config G` are then not read either (they name files that
  are not loaded). The env and CLI layers still apply. (rev. 8.3, PD68) A `G` that does not exist is then not an error: nothing is loaded. `config show` prints `# config.global-file = none  # --no-config`.
- `--config F` (must exist) / `PIN_TOOLKIT_CONFIG=F`: `F` replaces the group **and** repo layers
  of every project, origin label `repo`, parsed with the repository schema (no trust keys)
  (PD12: "use this file instead of the discovered ones" is one rule; a mixed chain would be
  hard to predict). No owner check on `F` (argv and env are trusted, spec §7.3). The group files it drops are named in a bypass warning, `{source} bypasses {n} group config file(s): {names}` (D597, names only; `--no-config` names none).
- (rev. 4, review M4, *owner* round 5, PD44) `--global-config PATH` /
  `PIN_TOOLKIT_GLOBAL_CONFIG=PATH` (CLI wins over env): `PATH` is the global config instead
  of the default path (`config::global_path`), in CI and outside it. (Changed 2026-12-09,
  T35e.) The env value must be an absolute path, else a config error (exit 2) naming the
  variable, not its value; `--global-config` resolves against the cwd. It must exist (else a
  fatal error, exit 2, D43, like a missing `--config F`); no owner check (argv and env are
  trusted). **In CI** (PD33's test) the default path is not read unless named this way
  (`defaults::GLOBAL_CONFIG_IN_CI = false`); when the default file exists, one note:
  ``{path}: global config ignored in CI (name it with --global-config or
  PIN_TOOLKIT_GLOBAL_CONFIG)``. Consequences in CI without a named file: no `[hosts]`
  bindings (credentials as D37 allows: `CI_JOB_TOKEN` to `CI_SERVER_HOST`), no
  `trusted-groups` and so no group config and no group folder even with
  `group-config-in-ci`, no global `send-followed-text` or local `sources` paths, and the
  global `verbosity`, `json`, `summary`, `concurrency` fall back to their defaults (env and
  CLI still apply). (rev. 8) Also no `[repo-remote-reads]` (mode `allow` unless env or CLI
  set it, no declarative entries; §9.10), no `[hosts]` `registry` (§11.2 step 2b) and no
  `remote-reads` hosts beyond the primary (§9.11; rev. 8.3.1, PD69: and not even the primary when it is the shared SaaS host
  `gitlab.com`, so such a job makes no remote read until it names a global config with the entry); the remembered-answers state file is never
  read or written in CI, named global config or not. `--no-config` skips the global layer too, named or default (rev. 8.2, O1).
  The note and the README say how to name a file in a job (`PIN_TOOLKIT_GLOBAL_CONFIG: $CI_PROJECT_DIR/ci/pin-global.toml`).
- (rev. 8.2, K decision 20, M1; rev. 8.3, report item 29 ★: kept, owner decision round 8) The global file's `gitlab-host` (K §D.1 row 3) is **ignored when
  `CI_SERVER_HOST` is set** (rev. 8.3.1, review r83 L2: the D109 signal, not `is_ci`, PD67), named file or not, so a job's `GITLAB_TOKEN` cannot leave
  the CI instance because of a file. If the ignored value differs from the host that wins, one
  stderr warning names both hosts (names only). `--gitlab-host` and `PIN_TOOLKIT_GITLAB_HOST` still
  win in CI. Outside CI the precedence of D109 holds. The CI test here is `CI_SERVER_HOST`
  alone, because the rule needs its value. It is a separate rule from `is_ci` (§6.1 item 6, which tests `CI` only; owner round 8, PD67): in a shell that exports `CI_SERVER_HOST` without `CI`, the global file is read but its `gitlab-host` is dropped, which is the safe direction.
### 6.6 `config show`

- `pin-toolkit config show` shows the project that contains the cwd, without walking.
  `config show [PATH]` (PD14) is deferred (§19); `cd a && pin-toolkit config show` does the
  same.
- (rev. 4, PD44) `config.global-file` shows the named or default path with origin
  `cli`/`env`/`default`, or `none  # not read in CI (PD44)`; (rev. 8.3, PD68) `none  # --no-config` under `--no-config`.
- New lines after `config.global-file`: `config.group-files = ["../.pin-toolkit.toml"]`
  (outermost first; `[]` when none, also when ignored in CI or untrusted) and the trust keys
  of §11.6.
- (rev. 8, §9.10) `state.remote-reads-file = "/home/u/.local/state/pin-toolkit/remote-reads.toml"
  # default` (the path whether or not the file exists; `# env` when `XDG_STATE_HOME` set it;
  `none  # not read in CI`), then the `repo-remote-reads.*` lines and the gate's state per
  widened switch (§9.10). `config show` never prompts and never writes the file. (rev. 8,
  owner round 7 addition, PD60) Outside CI it reads the state file to count the entries not
  in the configuration and, when there are any, prints right after the path line
  `# 2 remembered answers are not in your configuration; run pin-toolkit state export`
  (singular: `# 1 remembered answer is not …`), a comment line, so the output stays one
  `key = value` per line.
- (rev. 8.2, K acceptance 6, M8) The whole `config show` output parses as TOML: string values
  are quoted, and a meta line that is not a setting is a comment line `# key = value`, the
  K D117 form (`# config.global-file = "none"  # not read in CI (PD44)`; `# ci = true  # CI` first
  when `is_ci`, §6.1 item 6; rev. 8.3, PD67: `# ci = true  # CI`). The bullet `skipped in CI  # name it with --global-config` is dropped at T38 (D527, §L L8): a skipped global file is `"none"  # not read in CI (PD44)`. Each setting line is `key = value  # origin`, as before.
- `--origin` labels: `default`, `global`, `group`, `repo`, `env`, `cli`. All group files share
  the label `group`; `config.group-files` names them (PD15: keeps the label set closed). Keys
  with contributions from several layers (env/CLI additions to a list) join them in order,
  e.g. `# global+cli`.

---

## 7. Central defaults

### 7.1 Place and shape

**Registry and conventions (rev. 8.2, K D100–D103, D112).** The settings registry is
`pin_core::keys::KEYS` (K §F.1): every key's name, env var, flags, kind and bounds, default,
layers, security class and merge rule. It is the only list of key names, env names and
defaults. `config show`, `--help`, the README settings table, the schema and the Home-Manager
check derive from it. Every key this design introduces (`own`, `[[pin.rules]]`,
`[pin.resolve-anyway]`, `[repo-remote-reads]`, `[hosts.<h>] remote-reads` and `registry`, the
state commands) is added, in the milestone that builds it, to `KEYS` (name, env by the leaf
rule with the exceptions of K §D.2, flags, kind, default, layers, class, merge rule), to the
generated schema, to the Home-Manager option where the design gives one, and to the README
settings table, with a drift test for each. Kinds are strict (K D104, O6): booleans are `true`,
`false`, `1` or `0` (env: any ASCII case; files: TOML booleans), enums are exact lowercase, and
integers are bounded by the registry. Names are kebab-case; env names are `PIN_TOOLKIT_` plus
the upper-case leaf (K D103).

**Rev. 8.3 (report items 3, 4, 6, 26; PD62–PD65).** The leaf rule has three exception rows, added with the
key that needs them (`PIN_TOOLKIT_REPO_REMOTE_READS`/`--repo-remote-reads` for `repo-remote-reads.mode`, M-R;
`--trusted-registry` for `trusted-registries`, M-C; `PIN_TOOLKIT_GLOBAL_CONFIG`/`--global-config` for
`config.global-file`, M-G), each in `ENV_EXCEPTIONS` or `FLAG_EXCEPTIONS` of `pin_core::keys` (PD64). A
presence-only bool flag of this design is a pair `--x`/`--no-x`, last wins (K D113). Each new key's layer
cell uses the `Layers` bits of K, with `GROUP` added at M-G (PD65). Literal tests (`env_names_are_the_known_set`,
`file_keys_are_the_renamed_set`) move with each row in the same commit. `defaults.rs` holds typed views of
the registry's defaults (`pub const SUMMARY: bool = keys::DEFAULT_SUMMARY;`) and the data that is not one
key (`RULES`, `PUBLIC_REGISTRIES`, `RESOLVE_ANYWAY`, the per-plugin `files`).

New module `crates/pin-toolkit/src/defaults.rs` (the composition root; it already owns
`known::KNOWN` for every plugin, built or not):

```rust
//! Every user-visible default. Code, `config show` and the README
//! defaults block read from here; changing a default is one line here
//! plus the README block (checked by tests/readme_defaults.rs).
use pin_core::policy::{BaseSettings, Settings, Style, Where, Whose};
use pin_core::run::AgePolicy;
use pin_core::moved::MoveAction;                        // rev. 7 (PD52): M4b-3 moved-tag guard

pub enum Verbosity { Quiet, Default, Verbose, Debug }   // Debug only via --debug/PIN_TOOLKIT_DEBUG

/// A built-in rule; becomes a `Rule` of layer `default` (rank 0).
pub struct DefaultRule {
    pub what: Option<(&'static str, Option<&'static str>)>,   // (plugin, kind)
    pub where_: Option<Where>,
    pub whose: Option<Whose>,
    pub set: Settings,
}
impl DefaultRule { pub const ANY: DefaultRule = DefaultRule { what: None, where_: None, whose: None, set: Settings::NONE }; }

// rev. 8.2 (K D100, §F.1): `CONCURRENCY` is `keys::DEFAULT_CONCURRENCY as usize` and `GITLAB_HOST`
// is `keys::DEFAULT_GITLAB_HOST` (the end of the D40 chain); the `[limits]` knobs (K rows 5–14)
// use their `keys::DEFAULT_*` constants. K §F.1 has no `DEFAULT_*` constant for `json`,
// `walk.gitignore`, `verbosity`, the `[pin]` scalars or the moved-tag actions: for those the
// KEYS row's default is the source and the literals below must equal it. A drift test
// (`defaults_match_registry`, built: K decision 21 f, `tests/readme_keys.rs`) compares them.
pub const CONCURRENCY: usize = pin_core::keys::DEFAULT_CONCURRENCY as usize;
pub const JSON: bool = false;                     // = keys row 1
pub const GITIGNORE: bool = true;                 // = keys row 4
pub const VERBOSITY: Verbosity = Verbosity::Default;   // = keys row 33 (drift-tested)
pub const GITLAB_HOST: &str = pin_core::keys::DEFAULT_GITLAB_HOST;

/// `[pin]` defaults: every setting, so a decision is always complete. (rev. 8.2) The values of
/// the scalar fields are the `pin_core::keys` defaults of rows 16–21 (K §D.1); this struct
/// only assembles them.
pub const PIN: BaseSettings = BaseSettings {
    style: Style::Digest,
    update: false,
    update_major: false,
    min_age_days: 0,
    release_age_unknown: AgePolicy::Allow,
    release_age_releases: true,                // rev. 7 (PD52): ask the Releases API when a tag has no date
    release_age_undated: Undated::Unknown,     // rev. 7 (PD52): `Unknown` | `CommitDate` (M4b-3's names)
};
/// Default rules, lowest precedence among rules (layer `default`).
/// Empty: `variable-part` is on (owner, round 2b). Turning it off is this one line:
/// DefaultRule { where_: Some(Where::VariablePart), set: Settings { style: Some(Style::Off), ..Settings::NONE }, ..DefaultRule::ANY },
pub const RULES: &[DefaultRule] = &[];

// ---- Trust (§11; rev. 3) ----
/// `trusted-registries`: configured entries. The project's own registry path (§11.2)
/// is added at run time whatever this list says.
pub const TRUSTED_REGISTRIES: &[&str] = &[];
/// `trust-gitlab-registry`: the whole registry host of a self-managed GitLab (§11.4).
pub const TRUST_GITLAB_REGISTRY: bool = false;
/// `send-followed-text`: V's leak-guard opt-in (VD47).
pub const SEND_FOLLOWED_TEXT: bool = false;
/// `trusted-groups`: folders whose group configs are read (§6.1).
pub const TRUSTED_GROUPS: &[&str] = &[];
/// `group-config-in-ci`: read group configs although `CI` is set (§6.1).
pub const GROUP_CONFIG_IN_CI: bool = false;
/// rev. 4 (PD44): read the global config at its default path in CI. Not a setting: a
/// file is read in CI only when named (`--global-config`, `PIN_TOOLKIT_GLOBAL_CONFIG`).
pub const GLOBAL_CONFIG_IN_CI: bool = false;
/// rev. 4 (PD45): `pin.own`, extra `own` prefixes for `whose` (never safe destinations).
pub const PIN_OWN: &[&str] = &[];
/// The public GitLab and its registry: never `own` by host, no derived lookup needed (§11.2).
pub const PUBLIC_GITLAB: &str = "gitlab.com";
pub const PUBLIC_GITLAB_REGISTRY: &str = "registry.gitlab.com";
/// Public registries: a `trusted-registries` or `pin.own` entry for one of these must name a
/// path (§11.2). Compared after `registry_host::canonical_host`; `*.d` matches every host
/// ending in `.d` (rev. 4, PD47). A typo guard, not a security boundary.
pub const PUBLIC_REGISTRIES: &[&str] = &["docker.io", "registry.hub.docker.com", "ghcr.io",
    "docker.pkg.github.com", "quay.io", "registry.gitlab.com", "gcr.io", "*.gcr.io",
    "k8s.gcr.io", "*.pkg.dev", "public.ecr.aws", "mcr.microsoft.com", "registry.k8s.io",
    "nvcr.io", "cgr.dev", "registry.access.redhat.com", "registry.redhat.io",
    "docker.elastic.co", "lscr.io"];

// ---- Moved tags (rev. 7, PD52; M4b-3 moved-tag guard) ----
/// The action per (family, class) when a pinned tag now resolves elsewhere. M4b-3 keeps them
/// as `pin_core::moved::DEFAULT_GIT_EXACT` etc. until M-C moves them here (PD16: the type
/// system then rejects a default defined anywhere else, so `MovedSpec` has no `Default`).
// rev. 8.2: keys `moved-tags.git-exact`, `.image-exact`, `.floating` (K row 22); literals drift-tested against the rows.
pub const MOVED_GIT_EXACT: MoveAction = MoveAction::Block;
pub const MOVED_IMAGE_EXACT: MoveAction = MoveAction::Warn;
pub const MOVED_FLOATING: MoveAction = MoveAction::Quiet;
/// `[moved-tags] rules` (rev. 8.2: was `[moved_tags]`): ordered `{ match = '<regex>', action }` entries; none by default.
pub const MOVED_RULES: &[(&str, MoveAction)] = &[];

// ---- Output (§10; rev. 3) ----
/// End-of-run summary on stderr (§10.6).
pub const SUMMARY: bool = true;

// ---- Resolve anyway (§8.10; rev. 6, owner round 6 A1) ----
/// One case: `all` = the on/off key, `matching` = the `-match` regex ("" matches nothing).
pub struct Anyway { pub all: bool, pub matching: &'static str }
pub struct ResolveAnyway { pub different_artifacts: Anyway, pub other_readers: Anyway,
    pub outside_run: Anyway, pub followed_definition: Anyway, pub unseen_include: Anyway }
pub const RESOLVE_ANYWAY: ResolveAnyway = ResolveAnyway {
    different_artifacts: Anyway { all: false, matching: "" },
    other_readers: Anyway { all: false, matching: "" },
    outside_run: Anyway { all: false, matching: "" },
    followed_definition: Anyway { all: false, matching: "" },
    unseen_include: Anyway { all: false, matching: "" },
};

// ---- Remote reads (§9.9; rev. 6, owner round 6 A2: local only is the default) ----
/// `own-path-api`: ask the projects API for the derived own registry path (§11.2 step 3).
pub const OWN_PATH_API: bool = false;
/// rev. 8 (§9.10, PD56; owner round 7 O-3): what happens when a repository file turns a
/// remote read on. `Allow` = apply it (the owner's default).
pub enum RepoRemoteReads { Allow, Ask, AskOnce, Deny }   // as_str: "allow", "ask", "ask-once", "deny"
pub const REPO_REMOTE_READS: RepoRemoteReads = RepoRemoteReads::Allow;
/// rev. 8 (PD57): `[repo-remote-reads] allow`/`deny`, declarative per-repository decisions.
pub const REPO_REMOTE_READS_ALLOW: &[&str] = &[];
pub const REPO_REMOTE_READS_DENY: &[&str] = &[];
/// rev. 8 (PD57): remembered `ask-once` answers, below `$XDG_STATE_HOME` (absolute values
/// only), else `$HOME/.local/state`. State, not config: never written into `config.toml`.
pub const REMOTE_READS_STATE_FILE: &str = "pin-toolkit/remote-reads.toml";
/// rev. 8 (§9.11, PD58): hosts allowed for remote reads besides the configured ones. The
/// primary GitLab host (D40) is allowed unless its `[hosts]` entry says `remote-reads = false`.
/// (rev. 8.3, PD69, owner round 8) ...and unless it is a shared multi-tenant SaaS host.
pub const REMOTE_READS_PRIMARY_ALLOWED: bool = true;
/// rev. 8.3 (PD69): hosts that are shared multi-tenant SaaS (one host, projects separated only by
/// path). Compared through `canonical_host`. GitLab Dedicated (`<tenant>.gitlab-dedicated.com` or a
/// custom domain) is single-tenant, so it is not on the list. (rev. 8.3.1, review r83 L7) Other
/// multi-tenant instances (gitlab.gnome.org, salsa.debian.org, framagit.org, ...) are not guessed
/// into the list; the README tells their users to set `remote-read-paths` or `remote-reads = false`.
pub const SHARED_SAAS_HOSTS: &[&str] = &["gitlab.com"];

pub struct PluginDefaults {
    pub id: &'static str,
    pub run: bool,
    pub files: &'static [&'static str],
    pub follow: Option<bool>,      // None: the plugin has no such key
    pub check_upstream: Option<bool>, // rev. 4 (§9.8, V VD58); rev. 6: plain bool, off; None: no such key
    pub api_includes: Option<bool>,   // rev. 6 (§9.9): Files API for followed includes
    pub api_sources: Option<bool>,    // rev. 6: `sources` URL entries
    pub api_downstream: Option<bool>, // rev. 6: downstream root files over the API
}
// rev. 6: `ByCi` (rev. 4) is removed: no plugin default depends on CI any more. (rev. 7, L9)
// Two behaviours still do: PD33 (group config ignored in CI) and PD44 (global config read in CI only when named).
pub const PLUGINS: [PluginDefaults; 3] = [
    PluginDefaults { id: "gitlab-ci", run: true,
        files: &[".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"],
        follow: Some(true), check_upstream: Some(false),
        api_includes: Some(false), api_sources: Some(false), api_downstream: Some(false) },
    PluginDefaults { id: "helm", run: true, files: &[], follow: None, check_upstream: None,
        api_includes: None, api_sources: None, api_downstream: None },
    PluginDefaults { id: "github-actions", run: true, files: &[], follow: None, check_upstream: None,
        api_includes: None, api_sources: None, api_downstream: None },
];
pub fn plugin(id: &str) -> &'static PluginDefaults;   // panics on an id not in KNOWN (test-covered)
```

(Rev. 7: `Undated` is M4b-3's `pin_core::run` enum for `release-age-undated`, rev. 8.2 name.)

Removed in rev. 3: `OWN` and `NEVER_IMPLICITLY_OWN` (replaced by the trust constants, §11),
the `VERSION_PROBES` cap (§8.7, floating-tag conversion deferred). `Verbosity` lives in
`pin-toolkit` (§10). The exact type names in `pin_core::policy` are in §8.9.

### 7.2 How plugins contribute

They do not. Plugin crates export facts only (kind ids, help, scanning, resolving). Removed:
`KindSpec::default_on` (a kind that should be off by default is one `RULES` line
`what = "<p>:<k>", style = off`), `PluginMeta::default_files`/`pin_gitlab_ci::DEFAULT_FILES`
(moved to `PLUGINS`), `config::DEFAULT_CONCURRENCY`, the `gitlab.com` literal of the host
chain, `Default for AgePolicy` and any `Default` on `UpdatePolicy` (PD16: without `Default` the
type checker rejects a default defined anywhere else). Structural empties (`ImagePaths`
empty, `RefPatterns` empty) are not defaults and stay.

Internal limits are constants, not settings; they stay in their modules: retry caps, Hub
limits, cooldowns, V's follow budget (VD54: 1 MiB, 100 000 nodes), the number of sites per
summary line (§10.6: 3).

### 7.3 Consumers

- The `default` layer of `Effective::fold` is built from `defaults` only.
- `show::render` prints default values from the folded result, origin `default`. It uses
  `PLUGINS` instead of the hard-coded `id == "gitlab-ci"` (spec §14.1 carry-over).
- README: one fenced block between `<!-- defaults:begin -->` and `<!-- defaults:end -->` holding
  the exact output of `pin-toolkit config show` with no config files, empty environment,
  default build. Other README sections link to it instead of restating values.
- `tests/readme_defaults.rs` compares that block with a real run (HOME unset, no repo config,
  empty env). A unit test asserts `PLUGINS` ids = `KNOWN` ids, in order.

---

## 8. Pinning policy

### 8.1 TOML

```toml
[pin]                              # applies to every reference (a rule with no selector)
style = "digest"                   # "digest" | "version" | "off"
update = false                     # = --update
update-major = false               # = --update-major
min-age-days = 0                   # = --min-age-days
release-age-unknown = "allow"      # "allow" | "block"
release-age-releases = true        # rev. 7 (PD52): ask the Releases API for an undated tag
release-age-undated = "unknown"    # rev. 7: "unknown" | "commit-date" (what an undated tag counts as)
own = ["registry.example.com/teamc"] # rev. 4 (PD45): also `own` for `whose`; never a safe destination

[[pin.rules]]                      # a category: ≥ 1 selector, ≥ 1 setting
what = "gitlab-ci:include"         # "<plugin>" or "<plugin>:<kind>"
style = "off"

[[pin.rules]]
whose = "third-party"              # "own" | "third-party"  (own = trusted-registries or pin.own, §8.3)
min-age-days = 7

[[pin.rules]]
where = "variable-part"            # "literal" | "variable" | "variable-part"
style = "off"
```

(rev. 8.2) The six scalars above are built by K (registry rows 16–21, K §D.1); this design adds
`own` and `[[pin.rules]]` only. Error-echo rule (K decisions 12, 14, 16, 19): every message names
the key and what was expected, the file and line (or the env var or flag), and never a value
from the file, env or flag. A TOML syntax error reads `{message} at line L, column C` with no
source excerpt (decision 12, every config file). Typed values are checked by the registry's kind.

Validation (an error of the file's projects, §5.8; message names the file and key, e.g.
`pin.rules[1].where`):

- unknown keys (`deny_unknown_fields`); wrong types;
- `what`: unknown plugin or kind → today's `unknown_plugin`/`unknown_kind` messages;
- `where = "input-default" | "recipe"` → ``{path}: pin.rules[{i}].where: `input-default` is
  reserved for a later version`` (PD17: accept later without breaking configs now);
- a rule without selector → ``{path}: pin.rules[{i}] has no selector; settings for every
  reference go in [pin]``; a rule without setting → ``{path}: pin.rules[{i}] sets nothing``.

Selectors take one value each (PD18: lists multiply the specificity cases; two rules say the
same). Rev. 3: `pin.own` is gone; `own` is defined by the top-level `trusted-registries`
(§8.3, §11.2), which a repository file cannot set. Rev. 4 (review M3, PD45): `pin.own`
returns with a narrower meaning: a prefix list (entries as `trusted-registries`, §11.2,
including the public-registry check) that makes a location `own` for `whose` and **never** a
safe destination for the leak guard. Group and repository layers (`[pin]` is not accepted
globally, PN4); between layers the nearest list replaces (PD34); no env or CLI
(designer's call: a personal run that wants more `own` registries uses
`--trusted-registry`, which also makes them safe). Invalid entry →
``{path}: invalid pin.own entry `x` ``.

The global config does not accept `[pin]` (PN4; spec keeps policy repository-level so that
everyone running a repository gets the same result).

### 8.2 `where` (interface for the variable design)

`where` classifies the **edit site** of a decision unit (the variable design's group), relative
to the reference it pins:

| Value | Edit site | Example (edit site in bold) |
|---|---|---|
| `literal` | text inside the reference value at the scanned position itself (`image:`, `services:`, component, include `ref`, image-path value) — also when other parts of that value are variables | **`image: alpine:3.20`**; `component: $CI_SERVER_FQDN/g/p/n@`**`1.2.0`** (V S8); `image: $REG/app:`**`1.2`** |
| `variable` | the value of a variable definition that is the **whole** composed reference | `IMG: `**`alpine:3.20`** + `image: $IMG` |
| `variable-part` | the value of a variable definition that is a **proper part** of the composed reference | `TAG: `**`"3.20"`** + `image: alpine:$TAG` |
| `input-default` | *reserved*: the default of a `spec:inputs` entry. Until it exists, image-path values are `literal` | — |
| `recipe` | *reserved*; meaning defined by its own design | — |

Every per-file finding today is `literal`. Default: all three are on (owner round 2b; `RULES`
is empty). Turning `variable` and `variable-part` off does not stop use-site literals such as
`$REG/app:1.2` from being pinned (owner round 3 Q3; V VD34). The README states the caveat:
programs that read a variable only from the environment (make, build scripts,
testcontainers) cannot be seen; switch `variable-part` off for them.

### 8.3 `whose`

`own` iff the reference's **location** is "ours" (`Trust::ours`, §11.3) or (rev. 4, PD45)
matches a `pin.own` entry; else `third-party` (also when no location can be derived). So
trusted ⇒ own, and own ⇔ trusted ∨ `pin.own`; `pin.own` never makes a destination
trusted (§11.3). Misclassifying toward `third-party` is the safe
direction (stricter rules usually target it).

Location per kind (`Location`, §8.9; the variable design's `Plugin::location()` returns the
same):

| Kind | Location |
|---|---|
| image, service, image-path | canonical registry host (`docker.io` when none; `index.docker.io`, `registry-1.docker.io` → `docker.io`, through `pin_core::registry_host::canonical_host`, rev. 4, PD47: the function registry credentials use, moved out of `oci::creds`) + `/` + repository (`library/x` for a one-segment Docker Hub name) |
| component | host + `/` + project path (address without `/name@version`) |
| include (project) | the GitLab server it is fetched from (V §6.5; rev. 3, review L5) + `/` + project |
| a composed reference (variable design) | computed from the composed text |

"Ours" (rev. 3, owner round 4, PD38) = the location matches an entry of `trusted-registries`
(folded, §11.2), or the project's derived own registry path (§11.2), or — with
`trust-gitlab-registry` — the registry host of the project's self-managed GitLab (§11.4); or
the location is a component or project include on the project's GitLab server (V §6.5) and
that server is not `gitlab.com` (owner round 3 Q6: "own = GitLab host + trusted registries";
on the public host the host says nothing about ownership). (rev. 5, review r4 L2) That server
counts only when it is the primary GitLab host (D40) or a host bound in the global `[hosts]`,
as in §11.2 step 3: the §6.5 server can be a host the repository added (`gitlab-hosts`), and
a repository cannot make its own host "ours" (V VD47). A repository that wants such
components `own` for its rules lists the host in `pin.own` (PD45).

Matching (PD19): entry host = location host (an entry without port matches any port; with
port, only that port); entry path, when present, = the location path or a `/`-separated prefix
of it (`registry.example.com/team` matches `registry.example.com/team/app`, not
`registry.example.com/teamx`). No globs. Hosts compare case-insensitively, paths as written
(registries lowercase repository paths; GitLab paths are compared lowercased, §11.2).

Rev. 3 removed the implicit entries (explicit primary host, `[hosts]` keys) and `pin.own`
(policy Q7 superseded by owner round 4): one list, the same on every machine except the
derived path, which depends only on the project. Rev. 4 (review M3) corrects "the same on
every machine": `trusted-registries` may come from a personal global config, env or CLI, so
`own` can differ between machines. A repository that wants the same `whose` everywhere
names its registries in `pin.own` (PD45), which every machine reads from the repository;
the derived path (§11.2) is the same wherever its source answers.

### 8.4 Precedence

Every rule (each layer's `[pin]` table counts as a rule with no selector) gets a key
(rev. 3, owner via policy Q1, PD13):

```
key(r) = (layer, n, k, index)
layer  = rank: default 0, group₁…groupₙ 1…n, repo n+1, env n+2, cli n+3
n      = number of selectors set (0–3)
k      = 1 if `what` names a kind (`plugin:kind`), else 0
index  = position in its file (or on the command line)
```

Rules sorted ascending by key; a decision applies every matching rule in that order, each
overwriting the settings it sets. So, per setting: the closest layer wins (CLI, then env, then
the repository file, then the inner group files); inside a layer the more specific rule; then
the later rule. This order is total (index is unique per layer).

Rule labels (used in `skipped (pinning off by …)`, the `-v`/debug lines and `Decision.rule`):
`defaults` (built-in base and `RULES`); `pin in {origin}` for a file's `[pin]` table;
`pin.rules[{i}] in {origin}` for a file rule, `{i}` = its index in the `config show` list
(§8.8), `{origin}` ∈ `group`, `repo`; for env the variable name (`PIN_TOOLKIT_UPDATE`,
`PIN_TOOLKIT_VARIABLES`, …); for cli the flag as given (`--update`, `--pin third-party=off`,
`--no-variables`).

### 8.5 Decision

```
decide(subject) = PIN (defaults, complete)
                  ⊕ every rule r with matches(r, subject), ascending key(r)
matches(r, s)   = (r.what  ∈ {∅, s.plugin, s.plugin:s.kind})
                ∧ (r.where ∈ {∅, s.where}) ∧ (r.whose ∈ {∅, s.whose})
```

`Decision = { style: Style, update: UpdatePolicy, rule }` (UpdatePolicy unchanged:
`enabled, allow_major, min_age_days, unknown_age`; rev. 7, PD52: plus M4b-3's `releases` and
`undated`, which `[pin]` now sets). The moved-tag guard's `MovedPolicy` is not part of `Decision`:
it is one value per run (its rules are regexes over the full reference), passed to `decide_ref`
as M4b-3 built it.

Kind pre-filter: `kind_off(p, k) = ∀ w ∈ {literal, variable, variable-part}, ∀ o ∈ {own,
third-party}: decide(p, k, w, o).style = off`. `Selection.kinds` is built from it, so a plugin
does not even scan a kind that is off everywhere (today's `kinds = {x = false}` behaviour).

Rev. 3 (review M3, owner round 3 Q3): the variable pre-filter `where_off` is removed. The
variable design's pass always runs (V VD34); groups whose class is off get the row below.

`style = off` for a scanned reference or group: no lookup, no edit, one row
`skipped (pinning off by {rule})` at its site (edit site for a group), where `{rule}` is the
`Decision.rule` label (§8.9), e.g. `skipped (pinning off by pin.rules[1] in repo)`,
`skipped (pinning off by --no-variables)`, reason class `off` (§10.6). A kind that is off
everywhere is not scanned and has no rows (today's `kinds` behaviour); (rev. 4, review L2) in
the variable design a `$NAME` read at a site of such a kind is an occurrence named
`pinning off by {rule}`, `{rule}` = the label of `decide(plugin, kind, literal,
third-party)` (V VD9), so a blocked definition names the rule. PD31: the variable
design needs a visible row when a definition is not pinned because of its class (its S17),
and one rule for every scanned reference is simpler than per-dimension exceptions. The unit
still counts in the variable design's sharing rules (VD35).

### 8.6 Mapping from today

| Today | Now |
|---|---|
| `[update] enabled = X` | `[pin] update = X` |
| `[update] major = X` | `[pin] update-major = X` |
| `[release_age] min_days = N` | `[pin] min-age-days = N` |
| `[release_age] unknown = A` | `[pin] release-age-unknown = A` |
| (rev. 7, PD52) `[release_age] releases = X` (M4b-3) | `[pin] release-age-releases = X` |
| (rev. 7) `[release_age] undated = U` (`unknown` or `commit-date`) | `[pin] release-age-undated = U` |
| (rev. 7) `PIN_TOOLKIT_RELEASE_AGE_RELEASES`, `PIN_TOOLKIT_RELEASE_AGE_UNDATED` | unchanged names; they set the `[pin]` field of the env layer; no CLI flag (as in M4b-3) |
| (rev. 7) `[moved_tags] git_exact`, `image_exact`, `floating`, `rules` (M4b-3) | (rev. 8.2, P8.2-1, K row 22) `[moved-tags] git-exact`, `image-exact`, `floating`, `rules`; its own table (the entries are regexes over the full reference, not `what`/`where`/`whose` selectors); layers in §11.6 |
| (rev. 7) `PIN_TOOLKIT_MOVED_GIT_EXACT`, `…_MOVED_IMAGE_EXACT`, `…_MOVED_FLOATING`, `--accept-moved` | (rev. 8.2) `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`, `…_MOVED_TAGS_IMAGE_EXACT`, `…_MOVED_TAGS_FLOATING`; `--accept-moved` unchanged (no env twin for the flag) |
| `[plugins.P] kinds = { K = false }` | `[[pin.rules]] what = "P:K"`, `style = "off"` |
| `kinds = { K = true }` | nothing (default) |
| `--kind P:K=off` / `=on` | `--pin P:K=off` / `--pin P:K=digest` |
| `--update`, `--update-major`, `--min-age-days N`, `PIN_TOOLKIT_UPDATE`, `…_UPDATE_MAJOR`, `…_MIN_AGE_DAYS`, `…_RELEASE_AGE_UNKNOWN` | unchanged names; they set the `[pin]` field of the env/cli layer |
| global config: no `[update]` | no `[pin]` |

Old keys are unknown keys now, with **no pointer** (rev. 8.2, P8.2-8; PD21's pointer is
withdrawn, owner O2/O7: the tool has one user, so no hint machinery is built). `[update]`,
`[release_age]`, `plugins.<id>.kinds` and (rev. 8.2) `[moved_tags]` fail as unknown keys (exit 2).
PD52's "`[moved_tags]` keeps its name" is superseded: it is `[moved-tags]` (P8.2-1). Principle
recorded for later (owner O2/O7): once there are other users, every rename ships a
`renamed to …` hint.

### 8.7 `style` per kind

The style decides the form of every **write**. A reference that needs no write keeps its form.
A digest or commit sha already present is never removed (PA6).

| Kind | `digest` (default, today) | `version` |
|---|---|---|
| image, service, image-path | `repo:tag@sha256:…` | see below |
| component | `host/p/n@<sha40>  # 1.2.0` | `@<sha40>` → ok. `~latest`, `.x`, partial → skipped `catalog-managed version` (unchanged). Exact semver → resolve to verify it exists → ok, no write. Anything else (branch) → skipped `not a version: {ref} (style = version)` |
| include (project) | `ref: <sha40>  # ref` | sha → ok; `$…` → skipped `templated reference` (unchanged); ref that `ver::docker::parse` reads with ≥ 3 release parts (`v` allowed) → resolve → ok, no write; else → skipped `not a version: {ref} (style = version)` |

Image `version` (rev. 3, review M10 b: exactness only; `pin_core::oci::decide`, new
`version_check`):

1. `t` = tag (`latest` when none). Digest present → `Current` (ok).
2. `v = ver::docker::parse(t)`. If `v` has ≥ 3 release parts → HEAD the manifest (existence)
   → `Current` (ok, no write); errors as today (unresolved).
3. Else → skipped `no exact version for tag {t} (style = version)`, reason class `policy`.

The release-age guard does not apply (nothing is updated). With `update = true`: an exact tag
is updated as today (compatible = same suffix and release length; age guard as today),
written as `repo:new` without digest, status `updated`; a floating tag stays skipped.
Components and includes get `--update` in M4b-2 (plan `docs/plans/m4b2-component-updates.md` on branch m4b2, §I): pinned refs are bumped from their `# <ver>` comment via the GitLab tag list. M-V must decide what `style = version` means for them; M-C passes the per-target `Decision.update` to M4b-2's `decide_ref` (two call sites); M-O classifies its new reasons (`release age …` → policy, `tag list: …` → error, D45 via the list → trust).

PD22 (revised): `version` means "keep exact versions, without digests". Converting floating
tags (`node:20` → `node:20.11.1`) by digest match is deferred (§19). Branches and floating
component versions are skipped (PN5; policy Q4).

`--check`: a `version` run writes nothing for exact tags, so it adds no exit 1 of its own.

### 8.8 Env, CLI, `config show`

- CLI `--pin [SELECTOR=]STYLE`, repeatable, presence-only. No selector = the cli layer's
  `[pin] style`. `SELECTOR` = tokens joined by `+`; each token's dimension follows from its
  value (plugin id or `plugin:kind` → `what`; `literal|variable|variable-part` → `where`;
  `own|third-party` → `whose`). A dimension twice, an unknown token or a reserved `where` →
  exit 2 (clap usage error). Examples: `--pin gitlab-ci:include=off`,
  `--pin third-party=version`, `--pin gitlab-ci:image+variable-part=off`, `--pin version`.
  Replaces `--kind`. No env variable (like `--kind` today; PD23).
- `config show` lines (replacing `update.*`, `release-age.*`, `plugins.*.kinds.*`):

```
pin.style = "digest"  # default
pin.update = false  # default
pin.update-major = false  # default
pin.min-age-days = 0  # default
pin.release-age-unknown = "allow"  # default
pin.release-age-releases = true  # default
pin.release-age-undated = "unknown"  # default
pin.own = []  # default
pin.rules[0] = {what = "gitlab-ci:include", style = "off"}  # group
pin.rules[1] = {whose = "third-party", min-age-days = 7}  # repo
pin.rules[2] = {what = "gitlab-ci:image", where = "variable-part", style = "off"}  # cli
pin.resolve-anyway.different-artifacts = false  # default
pin.resolve-anyway.different-artifacts-match = "^SVC_VERSION$"  # repo
```

  (rev. 6) The ten `pin.resolve-anyway.*` lines (§8.10) follow the rules, in the order of
  V §5.9's table. (rev. 7, PD52) M4b-3's lines `moved-tags.git-exact = "block"  # default`,
  `moved-tags.image-exact = "warn"`, `moved-tags.floating = "quiet"` and `moved-tags.rules = []`
  (rev. 8.2: were `moved_tags.*`) follow them; `release-age.releases`/`release-age.undated` become the
  two `pin.release-age-*` lines above.
  `pin.rules` lines are in ascending precedence (§8.4); `pin.rules = []` when there are none.
  Values are inline TOML (round-trippable, a step on the §14.1 carry-over). (rev. 8.2, K
acceptance 6) The whole output parses as TOML: strings are quoted (the enum lines above too),
and a meta line that is not a setting is a comment line (§6.6). Trust lines: §11.6.

### 8.9 Types (`pin_core::policy`, new module, pure)

```rust
#[non_exhaustive] pub enum Where { Literal, Variable, VariablePart }   // as_str: "literal", …
pub enum Whose { Own, ThirdParty }
pub enum Style { Digest, Version, Off }
pub struct What { pub plugin: String, pub kind: Option<String> }
pub struct Settings { pub style: Option<Style>, pub update: Option<bool>,
    pub update_major: Option<bool>, pub min_age_days: Option<u64>,
    pub release_age_unknown: Option<AgePolicy>,
    pub release_age_releases: Option<bool>, pub release_age_undated: Option<Undated> } // rev. 7 (PD52); Settings::NONE
pub struct BaseSettings { pub style: Style, pub update: bool, pub update_major: bool,
    pub min_age_days: u64, pub release_age_unknown: AgePolicy,
    pub release_age_releases: bool, pub release_age_undated: Undated }   // rev. 7 (PD52)
pub struct Rule { pub what: Option<What>, pub where_: Option<Where>, pub whose: Option<Whose>,
    pub set: Settings, pub key: (u16, u8, u8, u16), pub label: String /* §8.4, e.g. "pin.rules[1] in repo" */ }
pub struct Location { pub host: String, pub port: Option<u16>, pub path: String,
    pub kind: LocationKind }                                 // Registry | GitLabProject (component, include)
pub struct Subject<'a> { pub plugin: &'a str, pub kind: &'a str, pub where_: Where, pub whose: Whose }
pub struct Decision { pub style: Style, pub update: UpdatePolicy, pub rule: String /* label of the last rule that set style */ }
pub struct Policy { base: BaseSettings, rules: Vec<Rule> /* sorted */, trust: Arc<Trust> /* §11.3 */ }
impl Policy {
    pub fn new(base: BaseSettings, rules: Vec<Rule>, trust: Arc<Trust>) -> Policy; // sorts
    pub fn whose(&self, l: &Location) -> Whose;          // rev. 4: = if trust.own(l) { Own } else { ThirdParty } (PD45)
    pub fn decide(&self, s: &Subject) -> Decision;
    pub fn kind_off(&self, plugin: &str, kind: &str) -> bool;
    /// rev. 6 (§8.10, V VD64): is `case` enabled for the variable `name`
    /// (`all`, or the anchored `-match` regex matches the whole name)?
    pub fn anyway(&self, case: AnywayCase, name: &str) -> bool;
}
/// rev. 6: V §5.9's cases, in its table order.
pub enum AnywayCase { DifferentArtifacts, OtherReaders, OutsideRun, FollowedDefinition, UnseenInclude }
```

`Ctx` loses `pub update: UpdatePolicy` and gains `policy: Arc<Policy>` plus
`Ctx::decide(&Subject) -> Decision` and `Ctx::trusted_destination(&Location) -> bool` (§11.3),
and (rev. 4) `Ctx::own_registry_path() -> Result<String, String>` (§11.3, V VD60).
`decide_image(ctx, r)` becomes `decide_image(ctx, r, &Decision)`. Plugins build the
`Subject`: per-file targets use `Where::Literal`; the variable design uses the group's
edit-site `Where`. `whose` comes from `Policy::whose(&location)`; `pin_core::oci` and
`pin-gitlab-ci` provide the `Location` of their references.

### 8.10 `[pin.resolve-anyway]` (rev. 6, owner round 6 A1)

The owner's general pattern: wherever V could pin a variable but something elsewhere might
break, a setting turns the pin on, and an allow-list regex turns it on for matching
variables only. V §5.9 holds the cases, what "resolved anyway" writes (a pin at each use
site that keeps the variable: `…/app:$TAG@sha256:<d>`, V VD65) and the scenarios; this
section holds the keys.

```toml
[pin.resolve-anyway]
different-artifacts = false            # V S4, S25: one variable, several artifacts
different-artifacts-match = "^SVC_VERSION$"   # owner's case: bundled services, one version
other-readers = false                  # V S5, S18–S20, S35, S37, S38: a push target, script or other reader
other-readers-match = ""
outside-run = false                    # V S12: the definition is in a file outside the run
outside-run-match = ""
followed-definition = false            # V row 45b: the definition is in a followed include or component
followed-definition-match = ""
unseen-include = false                 # V VD5, VD41: an external include that is not read
unseen-include-match = ""
```

- Defaults: every key off, every regex `""` (matches nothing): today's skips stay
  (`defaults::RESOLVE_ANYWAY`, §7.1).
- A case is enabled for a variable `N` when its key is `true` or its `-match` regex matches
  the **whole** name `N` (compiled as `^(?:<regex>)$`, case-sensitive like GitLab variable
  names). Regex syntax: the Rust `regex` crate (linear time, so a repository's pattern cannot
  stall a run; `regex` is already in `Cargo.lock` and becomes a direct dependency of
  `pin-core`). An invalid regex is a config error of the file's projects (§5.8; rev. 8.2: names the regex error kind, never the pattern):
  ``{path}: pin.resolve-anyway.other-readers-match: invalid regex ({msg})``. Unknown keys are
  refused (`deny_unknown_fields`).
- (rev. 7, review L8) Two regex conventions exist, and the README shows them side by side.
  M4b-3 made `regex` a direct dependency of `pin-core` already (so this bullet adds no
  dependency). Its `[moved-tags] rules` `match` is an **unanchored search** over the full
  reference (`^docker\.io/library/` anchors it by hand); a `-match` here is **anchored**: it
  must match the whole variable name (`^(?:<regex>)$`). One is a pattern over a reference
  text, the other a name filter; the difference is stated rather than unified because M4b-3's
  `match` is already built and a name filter that matches inside a name (`TAG` in `IMAGE_TAG`)
  would pin variables the owner did not list.
- Layers (PD48): group and repository files, like `[pin]`; not the global config (PN4: the
  same repository gives the same writes for everyone who runs it); no env and no CLI
  (designer's call, as `pin.own`, PD45: one surface; `--dry-run` shows the effect).
  Each key is a scalar: the nearest layer that sets it wins (spec §7.1); a repository's
  `other-readers-match = ""` clears a group's pattern.
- Not leak-capable (§11.1): it never bypasses V's leak guard, which runs after it (V VD64),
  and it never makes V read or send anything it would not read or send otherwise.
- `config show`: ten lines `pin.resolve-anyway.<key> = …  # <origin>` (§8.8).

---

**As built (V1d-3, D410–D412, D435; plan `docs/plans/v1d3-resolve-anyway.md` T1a–T5).** The keys are read from the repository layer only (`crates/pin-toolkit/src/config/repo.rs` `resolve_anyway`); the group-layer half of PT-C21 moves to M-G (plan §L L1). A `-match` is compiled alone, then anchored; either failure is the config error `pin.resolve-anyway.<key>-match: invalid regex (<reason>)`, exit 2, never the pattern (D435). `config show` lists the ten `pin.resolve-anyway.*` lines. Cases D and E are parsed, shown and validated, and inert until V1e-1 (D410). The keys are not leak-capable and are unchanged by this section.

## 9. Interfaces for the variable-resolution design

### 9.1 Project boundary

One project pass per (project, plugin) (§5.1, §5.9). `ProjectEnv.git_root` = project root (for
a loose project: its root directory). `ProjectFiles` holds the project's run files;
`get(rel)` refuses paths that leave the root **or enter a nested project root** (§5.2.6).
Variables, context files and include resolution never cross projects (PA3).

### 9.2 `ProjectEnv` additions

```rust
pub struct ProjectEnv {
    // … variable design fields …
    pub display_root: String,       // §5.5
    pub group_dirs: Vec<PathBuf>,   // §6.1 group folders (trusted, not in CI by default), innermost first, with or without a config file
    pub follow: bool,               // effective plugins.<id>.follow (§9.6)
    pub origin: Option<Remote>,     // §5.1: host + path of remote.origin.url (V §5.3 `Remote`; rev. 4 nit)
    pub check_upstream: bool,       // rev. 4: effective plugins.gitlab-ci.check-upstream (§9.8, V VD58)
    pub api_includes: bool,         // rev. 6 (§9.9): effective plugins.gitlab-ci.api-includes
    pub api_sources: bool,          // rev. 6: effective plugins.gitlab-ci.api-sources
    pub api_downstream: bool,       // rev. 6: effective plugins.gitlab-ci.api-downstream
                                    // rev. 8: the three above and check_upstream are the values after
                                    // the gate (§9.10): a repository `true` not applied arrives as false
    pub remote_read_hosts: BTreeSet<String>, // rev. 8 (§9.11): hosts allowed for remote reads, host[:port]
    // rev. 4: V's `registry_image` (V VD60) is filled from `Ctx::own_registry_path` (§11.2)
    // rev. 8: V's `$CI_REGISTRY` (V VD72) = the host[:port] part of `registry_image`; no field of its own
}
```

`group_dirs` is where a sibling repository can be looked for (owner: "sibling repo in group
folder auto-mapped by git remote path"); the `$HOME`, not-in-a-repository, `trusted-groups`
and CI rules of §6.1 apply, so following reads nothing outside a trusted folder either.
`ProjectEnv` carries no policy; decisions and trust go through `Ctx` (D38).

### 9.3 `where`, `whose`, `style`

§8.2–§8.5, §8.9. For a group: `where` from its edit site (its class, VD33); `whose` from the
composed reference; `style = off` → no edit, row `skipped (pinning off by {rule})`, still
counted for sharing (VD35).

### 9.4 Diagnostics

`Ctx::warn(class, file: Option<&str>, line: Option<usize>, message)` and `Ctx::note(…)`
(§10.3). "External include could not be read" is a `follow` warning; "include read from
<path>" is a note; V's leak-guard opt-in notice and foreign-owned checkouts are `trust`
warnings. (rev. 4) "read from the local copy …; GitLab could not be asked" (V VD58) is a
`follow` warning.

### 9.5 Defaults

`follow` and (rev. 4) `check-upstream` live in `defaults::PLUGINS` (§7.1); `variable` and `variable-part` on = an empty
`defaults::RULES`; the trust defaults are in §7.1. (rev. 6) The remote-read switches
(`PLUGINS`, `OWN_PATH_API`) and `RESOLVE_ANYWAY` are there too, all off. There is no `variables` key (V VD31).

The variable design's opt-out shorthands (its Q4, owner): `PIN_TOOLKIT_VARIABLES=false`
(boolean) and `--no-variables` (presence-only) add two rules at the env or cli layer:
`where = "variable", style = "off"` and `where = "variable-part", style = "off"`, labels
`PIN_TOOLKIT_VARIABLES` and `--no-variables`. `config show` lists them as `pin.rules[i]` with
origin `env`/`cli`. `PIN_TOOLKIT_VARIABLES=true` adds nothing.

### 9.6 `follow`

| | |
|---|---|
| Key | `[plugins.gitlab-ci] follow = true \| false` (group/repo; not global) |
| Default | `true` (`defaults::PLUGINS`, owner) |
| Env | `PIN_TOOLKIT_FOLLOW` (boolean, all plugins that have the key) |
| CLI | `--follow` / `--no-follow` (rev. 8.3, PD64: a pair, last wins; was presence-only) |
| `config show` | `plugins.gitlab-ci.follow = true  # default` |
| Meaning | `true`: the plugin reads external includes and downstream pipelines (sources and network use defined by V §6.1, §6.3; rev. 6: from local sources only, unless a remote-read switch of §9.9 is on); `false`: they are not read, and the variable uses of pipelines that have any are skipped (V VD41: an unseen include may read anything; there is no "assume they read nothing" mode; rev. 6: V's `unseen-include` case of §8.10 pins such uses at the use site for chosen variables) |

PD24: env and CLI exist because following can touch the network and offline runs need a
switch. Rev. 3 (policy Q5): one switch; there is no `follow-remote`. The README places
`--no-follow` next to `--no-variables` for repositories with external includes.

### 9.7 Downstream pipelines and the reader rule

The variable design states the rule once (V §5.6, VD53): a use that only **pulls** the same
artifact (here or in a followed downstream pipeline) does not block a pin; a **non-pull** use
(push target, a script or argument that reads the variable) blocks it. This document adds
nothing to the rule; its skips have reason class `shared` (§10.6), and the README quotes the
rule verbatim (§12.3).

### 9.8 `check-upstream` (rev. 4, review M2, *owner* round 5)

| | |
|---|---|
| Key | `[plugins.gitlab-ci] check-upstream = true \| false` (rev. 6, *owner* O-1 = yes: global, group and repository files; rev. 4–5: group/repo only) |
| Default | (rev. 6, *owner* round 6 A2) `false` everywhere (`defaults::PLUGINS`: `Some(false)`): it is a remote read (§9.9). Rev. 4–5: on outside CI, off in CI (`ByCi`, removed) |
| Env | `PIN_TOOLKIT_CHECK_UPSTREAM` (boolean) |
| CLI | `--check-upstream` / `--no-check-upstream` (rev. 8.3, PD64: a pair, last wins; the "no `--no-*` twins" rule of T-D8 is superseded) |
| `config show` | `plugins.gitlab-ci.check-upstream = false  # default` (rev. 6; in and outside CI) |
| Meaning | V VD58: the local copy of a followed project is preferred (owner); with `true`, a followed file at a branch-like ref is asked of the GitLab API on its file host first and the local copy is the fallback (with a `follow` warning); with `false`, the local copy is read first. Tags and SHAs are read locally first either way |

PD24 applies (network switch; rev. 6: off unless turned on, §9.9). Leak: the same requests
the API fallback sends, to the same host (§11.1, "GitLab API reads while following").
`check-upstream` does not need `api-includes`: it asks only for files that have a local
copy, and `api-includes` only for files that have none (V VD66).

**As built (V1e-2b, D670–D687; plan `docs/plans/v1e2b-check-upstream.md`).** "Branch-like" is
read off the ref name the copy found the file at (D671). The host is tested for the copy's
`origin` address: resolve set, allowed host, `remote-read-paths` (D672); not allowed → no
request, the copy, and a `-v` note for a run file's include. Every answer without a text
falls back to the copy: a `follow` warning, but a `-v` note for a 3xx and for 401/403/404
without a credential (D674, D675). The gate has its row and names the hosts that
`api-includes` would (D681). A file over 1 MiB in the copy is not asked (D685). Held by:
PT-C22 (`check-upstream`) `remote_switch_layers`, `remote_switch_layers_group`; PT-C25, this
read's share (which hosts are asked, and with which token) `upstream_token_only_to_its_host`,
`s69d_host_not_allowed_reads_copy`.

### 9.9 Remote reads (rev. 6, *owner* round 6 A2)

Owner: everything remote that serves only to resolve variables is off by default; local
only is the default. Each such read has its own switch (V §6.1 and VD66 give the outcome of
each when it is off). Not affected: the tool's core lookups, which existed before variables:
registry digest and tag lookups, the GitLab ref resolution of an include, component or
project reference being pinned (spec §6; M4b-2's tag list) and (rev. 7, review M4 c, PD54) the
M4b-3 moved-tag guard's Releases API list
(`GET /projects/:id/releases?order_by=created_at&sort=desc&per_page=100&page=n`): it asks the
same host with the same client and credentials as the tag list, and only under `--update`
with `min-age-days > 0` (and `release-age-releases` on) for a candidate the tag list gives no
date. A fixture that runs `--update` with an age guard therefore sees these requests in every
variant; the no-request property (§13.3) lists them.

| Remote read (V) | Key | Env (boolean) | CLI (presence-only, forces on) | Default | When off |
|---|---|---|---|---|---|
| Files API for a followed `project:`/`component:` include, and the includes inside a file read that way, when no local source serves it (V §6.1 source 4; S22) | `[plugins.gitlab-ci] api-includes` | `PIN_TOOLKIT_API_INCLUDES` | `--api-includes` | `false` | the include is not read: `include <label> is not read (<local>; api-includes = false)`; V VD5 skips the pipeline's variable uses; a `verbose` note, no warning |
| `[plugins.gitlab-ci.sources]` URL entries (V §6.1 source 1) | `[plugins.gitlab-ci] api-sources` | `PIN_TOOLKIT_API_SOURCES` | `--api-sources` | `false` | the URL entry is passed over with a `verbose` note `sources entry <P> (<layer> config) is not used (api-sources = false)` (rev. 8.3.1, review r83 M1, V VD74: names only, not the URL); the next source is tried (local copies, then `api-includes`) |
| Downstream `trigger: project` root files over the API (V §6.3) | `[plugins.gitlab-ci] api-downstream` | `PIN_TOOLKIT_API_DOWNSTREAM` | `--api-downstream` | `false` | X is not read: the trigger job is an occurrence `forwarded to downstream X, which is not read (<local>; api-downstream = false)`; a `verbose` note |
| `check-upstream` (§9.8, V VD58) | `[plugins.gitlab-ci] check-upstream` | `PIN_TOOLKIT_CHECK_UPSTREAM` | `--check-upstream` | `false` | the local copy is read first, as for tags |
| Projects API for the derived own registry path (§11.2 step 3; V `$CI_REGISTRY_IMAGE`, leak guard, `whose`) | `own-path-api` (top level) | `PIN_TOOLKIT_OWN_PATH_API` | `--own-path-api` | `false` | step 3 is not taken: on a self-managed host in a local run the own path is unknown (`own registry path unknown (own-path-api = false)`); a `verbose` note instead of the `trust` warning |
| Templates API (`template:` includes, planned, V VD51) | lands with its milestone as `api-templates`, default `false` | | | | — |
| A refs API | none: the designs make no ref request to resolve a variable. A branch-like ref is detected in the local copy (V VD58); `check-upstream` and `api-includes` pass the include's ref to the Files API | | | | — |

- (rev. 7, review L2) `<local>` is V §6.1's text: `no local copy`, or, when a copy exists but
  cannot serve the file, its first failure: `local copy <dir> has no <ref>`, `local copy <dir>
  uses reftable`, `local copy <dir> is a SHA-256 repository`, `local copy <dir> lacks an object
  (partial clone)`, `local copy <dir> is owned by another user`. The switch is named after it
  because it is the reason the API is the only source left.
- Layers (PD49, designer's call; rev. 8, *owner* round 7 O-3 = yes): every file layer
  (global, trusted group, repository), env and CLI, folded as any scalar (the CLI flag forces
  `true`; `false` comes from a file or env, T-D8). (rev. 8) A `true` that only the repository
  file sets is applied only as the personal gate `[repo-remote-reads]` decides (§9.10), and
  every read goes only to a host allowed for remote reads (§9.11). The hosts these reads may
  reach and the tokens they may carry are otherwise bounded as before (resolve set, file host
  V VD59, credential bindings, PD36); a switch decides only whether the network is used. In
  CI the global config is read only when named (PD44), so a job turns a read on through env,
  CLI or the repository file (the gate's mode is then `allow` unless env or CLI set it).
- `follow = false` (§9.6) reads nothing, local or remote; the switches then change nothing.
- `config show`: `plugins.gitlab-ci.api-includes = false  # default`, likewise
  `api-sources`, `api-downstream`, `check-upstream`, and `own-path-api = false  # default`.
- Help (§12.1): each flag's help names README "Remote reads".

### 9.10 Remote reads a repository turns on: `[repo-remote-reads]` (rev. 8, *owner* round 7 O-3)

Owner: a repository's own `.pin-toolkit.toml` may turn the remote reads of §9.9 on (O-3 =
yes; rev. 8.1, review r8 L4: every switch of §9.9's table, not a fixed five), and a **personal** setting decides whether that applies, default `allow`. Review
r6 M3's concern (a cloned repository makes a local run use the network with the user's token)
is a stated residual risk (§6.4, §12.3, R18), not a config error.

```toml
# global config only
[repo-remote-reads]
mode = "ask-once"                       # allow (default) | ask | ask-once | deny

[[repo-remote-reads.allow]]             # an array of tables: a block can be appended
root = "/home/u/projects/app"
origin = "gitlab.example.com/group/app"
reads = ["api-includes"]
hosts = ["gitlab.example.com"]

[[repo-remote-reads.deny]]
root = "/home/u/projects/stranger"
origin = "gitlab.com/someone/stranger"
```

(rev. 8, P8-9) The inline form `allow = [ { … } ]` is the same TOML and is accepted; the tool
prints entries only as `[[repo-remote-reads.allow]]`/`[[repo-remote-reads.deny]]` blocks (hint,
`state export`), which can be appended to a file that uses blocks (designer's call).

| | |
|---|---|
| `mode` | `allow` \| `ask` \| `ask-once` \| `deny`; default `allow` (`defaults::REPO_REMOTE_READS`) |
| Env | `PIN_TOOLKIT_REPO_REMOTE_READS` (the four values; other text: ``PIN_TOOLKIT_REPO_REMOTE_READS: expected allow, ask, ask-once or deny``, exit 2; rev. 8.2: no value echoed) |
| CLI | `--repo-remote-reads MODE` (takes a value; CLI > env > global > default; rev. 8.1, review r8 L8: an env or CLI `deny` also overrides the global `allow` entries, Decision step 2) |
| `allow`, `deny` | declarative per-repository decisions (below); global file only, no env or CLI; between layers nothing to fold (one file) |
| Group or repository file | config error of the file's projects (§6.3): a repository must not loosen its own gate, and a group file must not loosen the gate of the repositories below it |
| `config show` | `repo-remote-reads.mode = "allow"  # default`, `repo-remote-reads.allow = []  # default`, `repo-remote-reads.deny = []  # default`, `state.remote-reads-file = …` (§6.6); each widened switch with its gate state, e.g. `plugins.gitlab-ci.api-includes = true  # repo (repo-remote-reads: ask-once, no answer yet)`, `… (allowed in <state file>)`, `… (not applied: deny)`; (rev. 8, PD60) the notice of entries not in the configuration (below) |
| Subcommands (rev. 8, PD60) | `pin-toolkit state export [--format toml\|nix] [--all]`, `pin-toolkit state prune` (below) |

**What is gated.** For each switch K ∈ `REMOTE_READ_SWITCHES` (rev. 8.1, review r8 L4: every
switch of §9.9's table, in its order; today `api-includes`, `api-sources`, `api-downstream`,
`check-upstream`, `own-path-api`, and `api-templates` joins when V VD51 builds it; one list
in `pin_core::policy` that the fold, the prompt's switch lines, `config show` and the gating
property of §13.3 all read, so a new switch is gated by being added to the table, not by a
second edit here), let v(K) be its folded value over every layer and v₋(K) the value folded
without the repository file. The repository file **widens** K iff v(K) = `true` ∧
v₋(K) = `false`. W = {K | the repository widens K}, except (rev. 8.1, review r8 L5)
`own-path-api` when §11.2 step 1, 2 or 2b already gives the project's own registry path:
step 3's request would not be made, so the prompt does not ask about it (the switch stays on
and unused). Only W is gated; W = ∅ → no gate, no prompt, no line. Never gated (designer's
call: each is the user's own choice): a repository `false` (narrowing); a `true` from the
global file, a trusted group file (PD32: the user listed the folder), env or CLI; a `true`
the repository repeats while v₋(K) is already `true`; a file named by
`--config`/`PIN_TOOLKIT_CONFIG` (PD12: argv and env are trusted). The "repository file" is a
project's discovered `.pin-toolkit.toml`, also a loose project's root file: outside a trusted
folder it is the loose project's repository layer (PT-P12); (rev. 8.1, review r8 M2) inside
one it is the loose project's innermost group layer (PD46), and the gate still treats it as
**that loose project's repository file** (unless `trusted-groups` lists the root itself: then
it is a trusted group file, not gated; changed 2026-12-09, T35c): v₋(K) is folded without it
for the loose project's own files, so an unpacked archive or a "Download source" tree (no
`.git`) below a trusted folder cannot turn reads on past `ask` or `deny`. For the repositories
below that folder the file is gated as theirs too, unless `trusted-groups` lists the folder
itself (changed 2026-12-09, owner, T35a: option B). (Changed 2026-12-09 (owner, M-G checkpoint
H1; owner, T35a: option B; T39a, D609).) The same holds for every file of a project's chain
whose folder `trusted-groups` does not list itself (§6.1), a loose project's or a repository's,
nested entries included, so the promise holds
when the run starts in a subfolder of the archive and when the archive carries a `.git` entry:
v₋(K) is folded without all of them (and without the repository file), they are gated together
(one request, one line, one prompt per project, naming every such file), and the identity is
the project's (a loose project's: canonical root, no origin).

**Request.** The gate decides one request (W, H) per project: H = the hosts the widened reads
may contact: the resolve set {primary} ∪ `gitlab-hosts` (D40) intersected with the hosts
allowed for remote reads (§9.11), sorted and deduplicated; for `own-path-api` the origin host
when it passes §11.2 step 3's host test and §9.11. H = ∅ → the widened reads cannot reach any
host: no prompt, the switches stay on and each read skips with §9.11's reason. The gate never
adds a host.

**Decision**, in this order (the first that applies decides; designer's call: a declarative
entry is the user's standing exception and wins over the mode of the global file, as main
asked it to win over the state file; rev. 8.1, review r8 M1 and L8: a remembered `never`
holds in every mode, and a run-wide `deny` from env or CLI wins over `allow` entries, so
CLI > env > global holds for the gate too):

1. A `deny` entry of the global `[repo-remote-reads]` covers the request → not applied; a
   `verbose` note.
2. (rev. 8.1, L8) The mode is `deny` and comes from env or CLI → not applied; one `trust`
   warning (the env/CLI line below). A lockdown or audit run (`--repo-remote-reads deny`)
   applies no repository's widening, whatever the entries allow.
3. An `allow` entry covers it → applied; a `verbose` note.
4. (rev. 8.1, M1) Outside CI, a remembered `never` of the state file covers it → not
   applied; a `verbose` note naming the file. In every mode (`allow`, `ask`, `ask-once`,
   `deny`), so an env or CLI `allow` (the no-terminal warning's run-wide remedy) never
   dissolves it (PD57's "a remembered `never` must not dissolve").
5. The mode:
   - `allow` → applied; a `verbose` note (`applied (repo-remote-reads = allow)`, table below).
   - `deny` (from the global file) → not applied; one `trust` warning (below).
   - `ask` → the prompt (if interactive), answers `y`/`n`; nothing is remembered and a
     remembered `always` does not decide. Not interactive → not applied, the warning.
   - `ask-once` → a remembered `always` that covers the request → applied; a `verbose` note
     naming the file. Else the prompt (if interactive), answers `y`/`a`/`n`/`v`; `a` and `v`
     are written to the state file. Not interactive → not applied, the warning.

"Not applied" = every K ∈ W takes v₋(K) (`false`) for this project; the reads then behave as
off (§9.9 "When off"; the skip reasons keep their texts and name `<switch> = false`; the line
below says why; V VD71, S68: V's pass receives the switches after the gate). Lines (warnings class `trust`, every value escaped; `{W}` in §9.9's order and
`{H}` sorted, each comma-separated):

| Outcome | Line | Level |
|---|---|---|
| applied (mode, entry, state, answer) | `note: project {display}: {file} turns on {W} for {H}; applied ({why})`, `{why}` ∈ `repo-remote-reads = allow`, `allowed in {path}`, `answered yes` | `verbose` |
| not applied by an entry, a remembered `never` or the answer `n`/`v` | `note: project {display}: {file} turns on {W} for {H}; not applied ({why})`, `{why}` ∈ `denied in {path}`, `declined at the prompt` | `verbose` (owner, main: a deny entry gives a `-v` note naming the file) |
| not applied by `mode = deny` of the global file | `warning: project {display}: {file} turns on {W} for {H}; not applied (repo-remote-reads = deny; add the repository to [repo-remote-reads] allow in {global path} to allow it)` | warning (`trust`) |
| (rev. 8.1, L8) not applied by `deny` from env or CLI | `warning: project {display}: {file} turns on {W} for {H}; not applied (repo-remote-reads = deny from {source})`, `{source}` ∈ `PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads` | warning (`trust`) |
| not applied: no terminal | (rev. 8.1, review r8 M1) `warning: project {display}: {file} turns on {W} for {H}; not applied: no terminal to ask (repo-remote-reads = {mode}); to allow this repository, add a [[repo-remote-reads.allow]] entry for it to {global path}; to allow every project for this run, set PIN_TOOLKIT_REPO_REMOTE_READS=allow or pass --repo-remote-reads allow` | warning (`trust`) |

(rev. 8.1, review r8 M1) The no-terminal remedy names both scopes: the entry is one repository
and standing (its form is the one the hint and `state export` print; README "Remote reads"
shows one); env and flag are this run and every project, and a remembered `never` and a
`deny` entry still hold under them (steps 1 and 4). Rev. 8's text offered only env and flag.

Designer's call on the split: a decision the user just made or wrote down is a note; a
standing `deny` and a question nobody could answer are warnings, because the run silently reads
less than the repository asks and the user may not know why.

**Entries** (declarative and state). Keys: `root` (absolute path, compared with the project
root after canonicalisation), `origin` (the origin's `host/path` as §5.1 and V VD24 read it,
lowercased host; `""` for a repository without `origin`), `reads` (switch names), `hosts`
(`host[:port]`). Identity = (`root`, `origin`): both must equal (designer's call: the path
alone would carry an answer over to another project cloned into the same directory, the
origin alone would accept any directory that claims it; moving a checkout asks again, the safe
side). (rev. 8.1, review r8 M2) A project without git (a loose project, §5.1) has no origin:
its identity is (canonical root, `""`), as for a repository without `origin`; an answer for
it holds for that directory while it has no origin (a later `git init` with an origin is a
new identity, the safe side). An `allow` entry **covers** (W, H) iff W ⊆ `reads` ∧ H ⊆ `hosts`, so a request that grows
(a new switch or host) is asked again (main). A `deny` entry covers (W, H) iff
`reads` ∩ W ≠ ∅ ∧ `hosts` ∩ H ≠ ∅. In the global file `reads` and `hosts` may be omitted,
meaning every switch or every host (useful for `deny`; an `allow` without them still reaches
only §9.11's hosts). Both lists may cover a request: `deny` wins. Invalid entries (relative
`root`, unknown read name, bad host; rev. 8, PD60: an `origin` that is not `host[:port]/path`,
e.g. with a scheme, `@` or `?`) are global config errors (fatal, D43). (rev. 8, PD61) Loading
checks `root` lexically (absolute, normalised) and never consults the file system; the
comparison with a project root canonicalises the entry's `root` when it exists. So the
Home-Manager build check (`config show` in the sandbox, M6) accepts entries for directories
the sandbox lacks.

**Interactive** ⇔ stdin and stderr are terminals (`std::io::IsTerminal`) and `is_ci` is false (rev. 8.3, PD67)
(PD33's test). In CI `ask` and `ask-once` never prompt (designer's call: a job must not hang,
and a CI terminal is not a person).

**Prompt.** Once per project per run, after the project's configuration is folded and before
its pass sends any request (projects run one after another, PD6, so no other pass is running).
Written live to **stderr only** (like debug lines), never to stdout; `--json`, `-q` and the
summary switch do not change it, and a run's stdout is the one the equivalent decision gives
without a prompt (property §13.3). Text (fixed lines per switch; `{display}`, `{identity}`,
`{file}` and hosts escaped, `term::escape`):

```
pin-toolkit: repository {display} ({origin} at {root}) turns on remote reads in {file}:
pin-toolkit:   api-includes   read included files of other projects through the GitLab Files API
pin-toolkit:   own-path-api   ask the GitLab projects API for this project's registry path
pin-toolkit: they may contact: gitlab.example.com (with your token), gitlab.com (anonymous)
pin-toolkit: allow? [y]es this run, [a]lways, [n]o this run, ne[v]er (default: no):
```

The other switch lines: `api-sources` `read "sources" URL entries`, `api-downstream` `read the
pipeline files of downstream projects`, `check-upstream` `ask GitLab first for branch
includes that have a local copy`. "(with your token)" marks a host to which a credential is
bound (D31, D37, D45), so the user sees when a token is involved. (rev. 8.1, review r8 M2) For
a project without an origin (a loose project, or a repository without `origin`) the first
line says `({root}, no origin)`. Under `ask` the last line is
`pin-toolkit: allow for this run? [y/N]:`. The answer is one line from stdin, case-insensitive:
`y`/`yes`, `a`/`always`, `n`/`no`, `v`/`never` (the last two pairs only under `ask-once`);
empty or end of input = no; anything else repeats the last line, at most three times, then no.
Ctrl-C ends the run as today, before any write.

**Hint.** After `a` or `v` a short stderr block shows how to make the answer permanent in the
global config (owner), in the form `state export` prints (one formatter, PD60; rev. 8, P8-9:
the block replaces rev. 8's first one-line form, whose inline TOML could not be appended):

```
pin-toolkit: hint: to keep this answer in your configuration, append to {global path}:
pin-toolkit: hint:   [[repo-remote-reads.allow]]
pin-toolkit: hint:   root = "/home/u/projects/app"
pin-toolkit: hint:   origin = "gitlab.example.com/group/app"
pin-toolkit: hint:   reads = ["api-includes", "own-path-api"]
pin-toolkit: hint:   hosts = ["gitlab.example.com"]
pin-toolkit: hint: `pin-toolkit state export` prints every remembered answer this way
```

(`[[repo-remote-reads.deny]]` with `root` and `origin` only for `v`.) When the global config is
a symbolic link into `/nix/store` or cannot be written (Home Manager writes it, M6), the block
is (rev. 8.1, review r8 L2) the Home-Manager **module** that `state export --format nix`
prints for this one entry (its lines without the two comment lines, each prefixed), so a
second answer becomes a second module file, never a second definition of the same list in one
file (PD60):

```
pin-toolkit: hint: to keep this answer, save this Home Manager module as a file and add it to `imports`:
pin-toolkit: hint:   {
pin-toolkit: hint:     programs.pin-toolkit.settings."repo-remote-reads".allow = [
pin-toolkit: hint:       { root = "/home/u/projects/app"; origin = "gitlab.example.com/group/app"; reads = [ "api-includes" "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
pin-toolkit: hint:     ];
pin-toolkit: hint:   }
pin-toolkit: hint: `pin-toolkit state export --format nix` prints every remembered answer as one module
```

(Rev. 8 printed a one-line `programs.pin-toolkit.settings."repo-remote-reads".allow = [ … ];`
fragment: a second one pasted into the same file is a duplicate-attribute error, and it was a
second formatter.) The hint is part of the prompt exchange: printed only after a prompt, not a
diagnostic, not in the summary or JSON. The tool never writes the global config.

**State file** (written after `ask-once`'s `a`/`v`; rev. 8.1, review r8 M1: read in every
mode outside CI, for its `never` entries; owner, main: state, not config). Path: `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`
when `XDG_STATE_HOME` is absolute, else `$HOME/.local/state/pin-toolkit/remote-reads.toml`
(also on macOS, as the global config uses `~/.config`; a relative `XDG_STATE_HOME` is ignored
like the other XDG variables, spec §7.1). Like mise's trust decisions (`$XDG_STATE_HOME/mise`)
and direnv's allow list; `config.toml` may be a read-only Home-Manager link and is never
written. Format:

```toml
# Written by pin-toolkit (repo-remote-reads mode = "ask-once").
# Delete an entry, or this file, to be asked again.
version = 1

[[repository]]
root = "/home/u/projects/app"
origin = "gitlab.example.com/group/app"
answer = "always"
reads = ["api-includes", "own-path-api"]
hosts = ["gitlab.example.com"]
date = "2026-11-14"

[[repository]]
root = "/home/u/projects/stranger"
origin = "gitlab.com/someone/stranger"
answer = "never"                         # no reads/hosts: the repository, whatever it asks
date = "2026-11-14"
```

- One entry per identity. `always` records (W, H) of the request it answered and covers like
  an `allow` entry; a later, larger request asks again and the new answer replaces the entry.
  `never` records the repository only and covers every later request (designer's call:
  "never" means the repository; a request-sized deny would let a grown request through to
  the mode).
- Read: (rev. 8.1, review r8 M1; rev. 8: only under `ask-once`) in every mode, outside CI (a
  `never` holds in every mode, an `always` decides only under `ask-once`), once per run and
  lazily, at the first decision that reaches step 4 (a run that widens nothing never opens
  it); only a regular file owned by the current user (§6.4 rules), at most 1 MiB. Missing → no entries. Unparsable, another `version`, a symbolic
  link, a foreign owner or too large → no entries, one `config` warning `{path}: remembered
  remote-read answers ignored ({reason})`, and the file is not overwritten in this run (an
  answer then holds for this run only), so a hand edit is never lost.
- Write (after `a` or `v`; rev. 8.1: a run writes the file only here, and `state prune` is the
  only other writer): read, replace or add the entry, write `remote-reads.toml.tmp-<pid>`
  in the same directory with mode 0600, `fsync`, `rename` over the file (atomic on one file
  system); the directory is created with mode 0700 when missing. Not writable (read-only
  file system, a `/nix/store` link, permissions) → the answer holds for this run only and one
  `config` warning `could not remember the answer in {path} ({error}); it holds for this run
  only` (the hint above still shows the permanent form). Two runs writing at once: the last
  rename wins and a lost entry only means one more prompt (designer's call: no lock).
- Revoke: delete the entry or the file. (rev. 8.1, review r8 M1; rev. 8: `ask` and `deny`
  ignored the file) A `never` holds in every mode; an `always` decides only under
  `ask-once`, and the other modes leave it in the file unused; an `allow` entry overrides a
  `never`, and a `deny` entry or an env/CLI `deny` an `always`. No subcommand removes an entry the
  configuration does not hold (designer's call; §19); (rev. 8, PD60) `state prune` removes
  those it holds.
- Never read or written in CI (PD44's reason: a shared runner's home may hold another
  tenant's file). (rev. 8, PD60) `config show` reads it, with these read rules, only to count
  the entries not in the configuration; it never writes it.

**Moving answers into the configuration: `state export`, `state prune`** (rev. 8, *owner*
round 7 addition; PD60). Remembered answers are state, so they are neither reviewed nor
shared, and a Home-Manager user cannot keep them in Nix until they are in the configuration.
Two subcommands and one notice close that loop; the tool still never writes the configuration.

- **In the configuration.** A state entry is *in the configuration* iff a declarative entry of
  the same answer covers it: `always` with (R, H) ⇐ an `allow` entry with the same identity,
  R ⊆ `reads` and H ⊆ `hosts` (omitted = every); `never` ⇐ a `deny` entry with the same
  identity and neither `reads` nor `hosts` (it covers every request, as `never` does).
  Identity is compared as at run time. Designer's call: an entry contradicted by a
  declarative entry of the other answer (an `always` the user later denied) is not in the
  configuration; `deny` wins at run time anyway, and the user deletes the state entry.
- **`pin-toolkit state export [--format toml|nix] [--all]`** prints on stdout the state
  entries not in the configuration (`--all`: every entry) as configuration: `always` → an
  `allow` entry (`root`, `origin`, `reads`, `hosts`), `never` → a `deny` entry (`root`,
  `origin`); `date` is dropped. `--format` defaults to `nix` when the global config is a
  symbolic link into `/nix/store` or cannot be written (the hint's test), else `toml`; (rev.
  8.1, review r8 nit) a missing global config counts as writable, so `toml` (appending with
  `>>` creates the file):

  ```toml
  # pin-toolkit state export: 2 remembered answers not in /home/u/.config/pin-toolkit/config.toml
  # Append to that file.
  [[repo-remote-reads.allow]]
  root = "/home/u/projects/app"
  origin = "gitlab.example.com/group/app"
  reads = ["api-includes", "own-path-api"]
  hosts = ["gitlab.example.com"]

  [[repo-remote-reads.deny]]
  root = "/home/u/projects/stranger"
  origin = "gitlab.com/someone/stranger"
  ```

  ```nix
  # pin-toolkit state export: 2 remembered answers not in /home/u/.config/pin-toolkit/config.toml
  # A Home Manager module: save it as a file and add it to `imports`.
  {
    programs.pin-toolkit.settings."repo-remote-reads".allow = [
      { root = "/home/u/projects/app"; origin = "gitlab.example.com/group/app"; reads = [ "api-includes" "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    ];
    programs.pin-toolkit.settings."repo-remote-reads".deny = [
      { root = "/home/u/projects/stranger"; origin = "gitlab.com/someone/stranger"; }
    ];
  }
  ```

  A module file rather than a fragment (designer's call): the module system concatenates the
  `allow` and `deny` lists of several modules (the format's `listOf` merge), so the file can
  sit next to a hand-written list; a second definition of the same list in one Nix file would
  be an evaluation error.
- **Deterministic and safe output.** The first comment line names the count and the global
  config path (`--all`: `# pin-toolkit state export --all: 3 remembered answers in {state
  path}`); entries sorted by (`root`, `origin`); `allow` before
  `deny`; `reads` in §9.9's order, `hosts` sorted; an empty list omitted; LF line ends and one
  trailing newline; strings escaped for the format (TOML basic strings; Nix `\\`, `\"`, `\${`,
  `\n`, `\r`, `\t`), so the output parses back to the same entries (property, §13.3). No
  secrets: an entry holds a path, an origin `host[:port]/path` (userinfo is dropped when the
  origin is read, V VD24), switch names and hosts. Entries of both lists and of the state file
  are validated with the same rules; (rev. 8) an `origin` with a scheme, a `@` or a `?` is
  invalid, so nothing credential-shaped is printed or reaches the world-readable store.
- (rev. 8.1, review r8 L7) **Stale roots.** An exported entry whose `root` does not exist (the
  path is checked when the command runs; worktrees and moved checkouts leave such entries,
  because identity follows the checkout) is preceded by the comment line `# root no longer
  exists`, in both formats. Comments parse to nothing, so the round trip holds; for a given
  state file, configuration and file system the output stays byte-identical. `state prune`
  does not remove such an entry (only the configuration decides that); the user deletes it.
- **`pin-toolkit state prune`** removes the state entries that are in the configuration, and
  only those (owner: after the user moved them); it writes as above (temp file + rename; no
  entry left → the file is deleted; nothing removed → the file is not rewritten). Stdout: one line per removed entry, `removed {answer}:
  {origin} at {root}`, sorted, then `{n} of {m} remembered answers removed; {m − n} remain in
  {path}`. Exit 0, also when nothing is removed. It never writes the global config.
- **Nothing to export**: stdout empty; stderr `pin-toolkit: no remembered answers in {path}`
  or `pin-toolkit: every remembered answer in {path} is in your configuration`; exit 0.
- **Errors** (both commands; exit 2, stdout empty, nothing written): `is_ci` true (rev. 8.3, PD67; was `CI` set)
  (`pin-toolkit: error: the remote-read state is not used in CI`; PD44's reason); a state file
  that a run would ignore with a warning (unparsable, another `version`, a link, a foreign
  owner, too large, an invalid entry) is an error here, `{path}: remembered remote-read
  answers cannot be read ({reason})`, because the user asked for it; an invalid global config
  (as for every command); a failed write (prune). An unknown `--format` is a clap usage error.
- **Inputs**: the global config as a run finds it (`--global-config`,
  `PIN_TOOLKIT_GLOBAL_CONFIG`, the default path; no project, group or repository file) and the
  state path of above. No prompt, no walk, no request.
- **`config show` notice** (§6.6): the count of entries not in the configuration, with the
  `state export` command; none in CI, none when the file is missing or unreadable (the run's
  `config` warning then says why).
- **Hint** (above): ends with the `state export` line.

**Groups and CI.** `[repo-remote-reads]` is not settable in a group file (a folder must not
loosen the gate of the repositories below it, as PD40). A trusted group file's `true` is not
gated (rev. 8.1, M2: except for the loose project rooted at its folder, "What is gated"); a
repository below it inherits it, and the repository's own `true` is gated only when
the group, global, env and CLI layers leave the switch off. In CI the global config is read
only when named (PD44): without one the mode is `allow` (unless env or CLI say otherwise) and
there are no declarative entries; ask and ask-once give the no-terminal warning. In CI the
repository writes the job's env and argv anyway (PA7 note), so the gate protects local runs.

**As built (M-R close-out, T37; D243–D279; plan `docs/plans/m-r-remote-reads.md`).** Amendments the review decisions require: (1) *Entries* (D272, plan review M4/O8): an omitted `origin` in a `deny` entry matches any origin at that root; in an `allow` entry it matches only a project without origin (fail closed both ways). `state export` always prints `origin`, `""` included. (2) D271 (plan review M3): `reads` and `hosts` are never empty; `[]` is a config error (exit 2), an invalid state entry, `nonEmptyListOf` in Home Manager and `minItems: 1` in the schema. (3) D267 (plan review H1): entry roots are resolved (`fs::canonicalize`, lexical when that fails) at each comparison with a project identity (`RunGate::new`, `remembered`, `not_in_config`); loading stays lexical. (4) D274 (plan review L11): a project without an identity (a non-printable canonical root, or an origin outside the identity form) is asked each run and never remembered; the prompt is shown escaped; `a`/`v` hold for the run with a `config` warning; nothing is written. (5) D251 (O1, L5): a root has no control or invisible format character (P §13.3's generator allowed newlines; §13.3 is amended the same way); origins follow M-C's `ProjectPath` charset. (6) The gate warning is hidden at `-q` and reaches JSON `warnings[]` only (P §10.2; J1). (7) PT-C33 uses `own-path-api`, not `api-includes` (O2). (8) The gate annotation is also shown without `--origin` (D256, O3).

### 9.11 Hosts allowed for remote reads (rev. 8, *owner* round 7, O-2 addition)

Owner: an allow-list per host for the remote reads, consistent with "every leak-capable
option has an allow-list" (§11.1, PD39).

```toml
# global config only (spec §7.3: [hosts] is global-only)
[hosts."gitlab.example.com"]
kind = "gitlab"
token-env = "GITLAB_EXAMPLE_TOKEN"
remote-reads = true                     # rev. 8: this host may receive the reads of §9.9
registry = "registry.example.com"       # rev. 8: §11.2 step 2b

[hosts."gitlab.com"]
kind = "gitlab"                         # rev. 8: token-env optional; anonymous reads
remote-reads = true                     # rev. 8.3, PD69: needed, gitlab.com is not allowed by default
remote-read-paths = ["acme/", "tools/ci"]   # rev. 8.3, PD70: only these project paths (recommended on gitlab.com)
```

- **Rule.** A remote read of kind K to host h is made iff switch K is on for the project
  (after the gate, §9.10) **and** h is allowed. Allowed = {the primary GitLab host (D40)}
  unless its `[hosts]` entry says `remote-reads = false` **or it is a shared SaaS host** (rev. 8.3, PD69), ∪ {h | a global `[hosts."h"]` of
  `kind = "gitlab"` with `remote-reads = true`}. (rev. 8.3, PD70) If h's entry has `remote-read-paths`, the read
  is also made only when the project path it names is covered by one of them. (rev. 8.3.1, PD71) A remote read never follows a
  redirect (bullet **Redirects** below). The host of each read: `api-includes` and
  `check-upstream` the file host (V VD59); `api-downstream` the downstream project's file
  host; `api-sources` the URL's host; `own-path-api` the origin host (which must also pass
  §11.2 step 3's test).
- **Shape** (designer's call): a boolean per host, not a list of read kinds. The switches of
  §9.9 already choose the kinds; a kind list per host would be a second place naming them, to keep
  consistent with the first. The AND of a per-kind switch and a per-host boolean covers the
  owner's case ("allow this host"). The key can later also accept a list without breaking a
  boolean.
- **Default** (designer's call; rev. 8.3, PD69, owner round 8: superseded for a shared SaaS host, see the next bullet): the primary host only. The primary comes from CLI, env,
  `GITLAB_URI` or `CI_SERVER_HOST`, never from a file a repository controls (D40), and it
  already receives `GITLAB_TOKEN` (D31); without it a switch alone would do nothing and the
  owner's default `allow` (O-3) would have no effect. Every other host, including those a
  repository names through `gitlab-hosts` or a `sources` URL, needs the user's line.
  (rev. 8.1, review r8 L9) With none of those set, the primary is `gitlab.com` (D40's
  fallback): a repository can then turn on reads to `gitlab.com`, carrying `GITLAB_TOKEN`
  when it is set. The README's residual-risk text says so (§12.3, R18); a user who does not
  want that sets `[hosts."gitlab.com"] remote-reads = false` or a gate mode other than
  `allow`. (rev. 8.3.1, review r83 L3, PD69: superseded for `gitlab.com`, which is not allowed by default, so no
  `= false` line is needed there; the remedy now applies to a primary on another multi-tenant host, next bullet.)
- **Shared hosts** (rev. 8.3, PD69, *owner* round 8: "I don't want a repo running on the official gitlab.com host to basically allow everything from gitlab"). The primary is allowed by default **only when it is not a shared multi-tenant SaaS host**. `gitlab.com` is one such host (one instance, projects separated only by path); `SHARED_SAAS_HOSTS` (§7.1) lists it and nothing else. GitLab Dedicated is single-tenant (`<tenant>.gitlab-dedicated.com` or a custom domain), so it counts as dedicated and keeps the default. The host is compared through `canonical_host` (lowercase, `:443` dropped). Consequences: with no host configured (primary `gitlab.com`, D40's fallback) a repository's switch alone makes **no** remote read to `gitlab.com` (the `verbose` note of "Not allowed" below, with the remedy); `[hosts."gitlab.com"] remote-reads = true` allows it; in a GitLab CI job on `gitlab.com` without a named global config nothing is allowed (the job names a global config, PD44, to allow it). The rev. 8.1 L9 residual risk (a clone turning on reads to `gitlab.com`) is gone by default and returns only when the user writes the line. (rev. 8.3.1, review r83 L7; orchestrator: no guessed list) Other multi-tenant instances (gitlab.gnome.org, salsa.debian.org, framagit.org, …) are **not** on the list, so a primary set to one of them keeps the default like a self-managed host (owner: "self-managed is fine"); the README tells users whose primary is such a host to set `remote-read-paths` (their own groups) or `remote-reads = false` on its `[hosts]` entry.
- **`remote-read-paths`** (rev. 8.3, PD70; *orchestrator call*, owner may veto): an optional list of project-path prefixes on a `[hosts."h"]` entry, `kind = "gitlab"` only (else `…remote-read-paths is only for kind = "gitlab"`, like `remote-reads`). It narrows remote reads to project paths below one of the prefixes, on **any** host, the way a shared host needs it: `remote-reads = true` on `gitlab.com` with `remote-read-paths = ["acme/"]` reads only `acme/…`. The README recommends it for `gitlab.com`. The path of a read is the project it names: `api-includes` and `check-upstream` the included project, `api-downstream` X, `api-sources` the project of the URL, `own-path-api` the origin path. Matching is on whole path segments: `acme/` and `acme` cover `acme/app` and `acme/team/app`, not `acme-evil/app`; `acme/app` covers `acme/app` and what lies below it. Paths are compared as GitLab compares them (case-insensitively, no trailing `/` in the comparison); host names keep the host-normalisation of D40/`canonical_host`. (rev. 8.3.1, review r83 M2; orchestrator: for every remote read, with or without a prefix list) **The compared path is the sent path:** the project path of every remote read (an include's `project:`, a component's path, `trigger: project`, the path of a `sources` URL, the origin path) is parsed once into segments, each `[A-Za-z0-9_.-]+` (ASCII) and none `.` or `..`, with no empty segment and no `%` (so `%2F` and `%2E` cannot hide a separator or a dot segment). A path that fails is not read: `include <label> is not read (<local>; invalid project path)` (and the same reason in the other forms of "Not allowed"), a `verbose` note of class `follow`; a `sources` URL's path is checked as written, before any URL normalisation, when the URL is validated (V VD74: a config error naming the key and layer, never the value). That parsed value is matched against the prefixes and is the one URL-encoded into the request, so `acme/../evil/x` never matches `acme/` and is never sent as `/evil/x`. Case folding is ASCII only (`eq_ignore_ascii_case`; GitLab paths are ASCII, `Gitlab::PathRegex`). A prefix uses the same segment rule: non-empty, no scheme, `.`, `..`, `*`, `%`, empty segment or leading `/` (a trailing `/` is allowed); an invalid entry or an empty list is a global config error naming the key, never the value (exit 2). An entry with `remote-read-paths` and no `remote-reads` counts as `remote-reads = true` (listing paths says what to allow); with `remote-reads = false` it is a config error. Global config only, like `registry` and `remote-reads` (refused in group and repository files, §6.3); no env or CLI (§19). The class is `L`: it decides which projects on h receive reads (rev. 8.3.1, review r83 L4; rev. 8.3 said "it can only narrow what `remote-reads` allows", false under the implication rule). Next to `remote-reads = true` it only narrows; alone it also allows h (the implication), so on `gitlab.com` it widens reads from none to the listed paths. `config show` prints the implied value: `hosts.gitlab.com.remote-reads = true  # global (remote-read-paths)`.
- **Redirects** (rev. 8.3.1, review r83 H1, PD71; orchestrator: every remote read, one rule). A remote read (the Files API
  of `api-includes`, `api-sources` and `api-downstream`, the projects API of `own-path-api`, the branch-ref reads of
  `check-upstream`: every remote file or API read for resolution) **never follows a redirect**, on every host, with or
  without `remote-read-paths`. A 3xx answer is not read: `include <label> is not read (<local>; project moved)` (the
  same reason in the other forms of "Not allowed"), a `verbose` note of class `follow`, no warning, no second request.
  Why: GitLab answers a request for a renamed or transferred project with a 301 to `/api/v4/projects/<numeric id>/…`
  on the same origin (`find_project!`, `project_moved?`); the GitLab client of D71 follows same-origin redirects, so
  without this rule `remote-read-paths = ["acme/"]` would read `evil/lib` after `acme/lib` was transferred there,
  and the target carries only a numeric id, so the path test cannot run again. A case-only difference does not
  redirect (GitLab matches paths case-insensitively), so a correctly written path is not affected. The remedy for a
  moved project is to write its new path. **Not changed:** the core lookups of the reference being pinned (registry
  manifests and tags, the ref resolution of a pinned `project:`/`component:` reference, the Releases API) keep D71's
  redirect policy. They differ on purpose: a core lookup asks the host of a reference the repository already pins,
  its answer is a digest or SHA written into the diff the user reviews, and a renamed project's redirect keeps
  such references working; a remote read's answer is followed text that feeds resolution unseen, and its only
  guard on a shared host is the path test, which a redirect would bypass.
- (rev. 8.2, K D106, decision 20 L3/L5) A `*-env` value (`token-env`, `username-env`,
  `password-env`) must be an env name (`[A-Za-z_][A-Za-z0-9_]*`) and must not look like a
  secret (prefixes `glpat-`, `gldt-`, `glptt-`, `glrt-`, `gloas-`, `ghp_`, `gho_`, `ghu_`,
  `ghs_`, `ghr_`, `github_pat_`, `dckr_pat_`, `dckr_oat_`; longer than 64 characters). It also
  refuses the job-scoped GitLab secrets `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`,
  `CI_DEPENDENCY_PROXY_PASSWORD` and `CI_DEPLOY_PASSWORD`. Exit 2; the message names the key and
  never the value.
- **`token-env` optional** for `kind = "gitlab"` (designer's call): an entry without it binds
  no credential (reads stay anonymous) but lets the user allow a host (e.g. `gitlab.com` for
  public components when the primary is self-managed) or give it a `registry`. (rev. 8.1,
  review r8 L3; rev. 8 counted every `kind = "gitlab"` entry) For §11.2 step 3 (PD36) and
  `Trust.gitlab_server` (§11.3) a host is **bound in the global `[hosts]`** only when its
  entry has `token-env` or `registry`: both say "this server is mine" (a credential for it, or
  its registry as my own path). `remote-reads = true` alone only allows reads, so an entry
  added to read public components from a multi-tenant GitLab (gitlab.gnome.org,
  salsa.debian.org) does not make that instance `ours` for the projects cloned from it, as
  `gitlab.com` never is (PD38).
- **Not allowed** → the read is not made, as if its switch were off, with the host named and a
  `verbose` note (class `follow`, no warning): `include <label> is not read (<local>; remote
  reads to <host> are not allowed)`, (rev. 8.3, PD70; listed here in rev. 8.3.1, review r83 M1) for a path no
  `remote-read-paths` prefix covers `include <label> is not read (<local>; remote reads to <host> are not allowed for
  <project path>)`, `sources entry <P> (<layer> config) is not used (remote reads to <host> are not allowed)` (rev. 8.3.1,
  review r83 M1, V VD74: the entry and its layer, never the URL), `forwarded to downstream X, which is not read (<local>; remote reads
  to <host> are not allowed)`, `check-upstream`: the local copy is read first (a note), the
  own path: `own registry path unknown (remote reads to <host> are not allowed)`. (rev. 8.3.1, PD71, PD70) The reasons
  `project moved` and `invalid project path` take the place of `remote reads to <host> are not allowed` in each form. VD62 holds
  (a host is never followed text here: it is the naming file's host, a host written in a run
  file, or a `sources` URL host). README "Remote reads" gives the remedy line. V's side:
  VD71, S69, case row 91.
- **Layers** (designer's call): the global file only, as all of `[hosts]`; no group or
  repository key (refused, §6.3), and no env or CLI (deferred, §19: in CI a job names a global
  config, PD44). (rev. 8.1, review r8 nit) `remote-reads` (and `registry`, §11.2 step 2b) on
  an entry whose `kind` is not `gitlab` is a global config error (fatal, D43):
  ``{path}: hosts."{h}".remote-reads is only for kind = "gitlab"``. In CI without a named global config, allowed = {primary} (`CI_SERVER_HOST`
  when it is the primary, D40), unless the primary is a shared SaaS host (rev. 8.3, PD69).
- Not affected: the core lookups of §9.9 (registry, ref resolution, Releases API) go to the
  reference's host as before.
- `config show`: `hosts.<h>.remote-reads = true  # global` and one derived line
  `remote-read-hosts = ["gitlab.example.com", "gitlab.com"]  # primary+global`; (rev. 8.3, PD70) `hosts.<h>.remote-read-paths = ["acme/"]  # global`; a primary on a shared host that is not allowed is not listed. (rev. 8.3.1, review r83 L4) An entry with `remote-read-paths` and no `remote-reads` prints the implied `hosts.<h>.remote-reads = true  # global (remote-read-paths)`.

---

## 10. Verbosity, diagnostics and the end-of-run summary

### 10.1 Levels and settings

| Level | How |
|---|---|
| `quiet` | `-q`/`--quiet`; `PIN_TOOLKIT_VERBOSITY=quiet`; global `verbosity = "quiet"` |
| `default` | nothing set |
| `verbose` | `-v`/`--verbose`; `PIN_TOOLKIT_VERBOSITY=verbose`; global `verbosity = "verbose"` |
| `debug` | `--debug` or `PIN_TOOLKIT_DEBUG` (D66, unchanged) |

- `verbosity` folds like `json`: `default < global < env < cli`; global config only (rev. 8.3, PD62: the registry row lets env and CLI set it too, as the fold above says; PD25:
  output is a personal preference, as `json`). Values `quiet|default|verbose`; `debug` is not
  accepted (D66) → `PIN_TOOLKIT_VERBOSITY: expected quiet, default or verbose`, exit 2 (rev. 8.2: no value echoed).
- (rev. 7, review M4 b) M4b-3 builds `-v`/`--verbose` and `PIN_TOOLKIT_VERBOSITY` with the
  two values `default` and `verbose` before this design's milestones (its moved-tag notes
  need them). M-O extends that code: it adds `quiet`, `-q`, the global `verbosity` key and the
  `{VAR}: expected quiet, default or verbose` text, and keeps M4b-3's flag, variable and
  `Effective.verbose` rather than adding a second set.
- `-q` with `-v` → clap usage error, exit 2.
- Debug overrides: with `--debug`/`PIN_TOOLKIT_DEBUG` the level is `debug` whatever
  `verbosity` says (PD26: one rule, no conflicts to report).
- The debug flag is parsed once and carried in `Loaded` (spec §14.1 carry-over). (rev. 8.3, report item 32) Built today twice (`config/env.rs:172`, `lib.rs:202`); M-O fixes it as this sentence says.
- `config show` prints `verbosity = "default"  # default` (never `debug`).
- (rev. 8.3, report item 1, PD62) The registry row 33 at M-O: `Kind::Enum(&["quiet", "default", "verbose"])`,
  layers `G E C`, flags `--verbose` (`-v`) and `--quiet` (`-q`), `Show::Value`. K builds `Enum(["default", "verbose"])`,
  layers `E C`, `Show::Comment` (`pin_core::keys`, rows 33): M-O changes the row, not a second registry.
- Rev. 3, the summary switch (§10.6): global `summary = true|false`, `PIN_TOOLKIT_SUMMARY`
  (boolean), `--no-summary` (rev. 8.3, PD64: a pair with `--summary`); folds like `verbosity`; default
  `defaults::SUMMARY = true`.

### 10.2 What each level prints

| Output | quiet | default | verbose | debug |
|---|---|---|---|---|
| stdout human rows `ok`, `skipped` | – | ✓ | ✓ | ✓ |
| stdout human rows `pinned`, `updated`, `unresolved`; total, per-plugin, per-project lines; `follow-up:` | ✓ | ✓ | ✓ | ✓ |
| stdout `--json` | identical at every level, with or without the summary | | | |
| stderr errors (per-file errors, project config errors, fatal) | ✓ | ✓ | ✓ | ✓ |
| stderr warnings | – | ✓ | ✓ | ✓ |
| stderr notes | – | – | ✓ | ✓ |
| stderr debug lines | – | – | – | ✓ |
| stderr end-of-run summary (§10.6), when on | – | ✓ (≤ 3 sites per line) | ✓ (all sites) | ✓ (all sites) |

PD27 (confirmed, policy Q6): quiet filters `ok`/`skipped` rows from the human report so a CI
log shows only what changes or fails; the totals still count them. Quiet also hides the
summary (it is about skips and warnings, which quiet hides).

Message inventory (stderr; every interpolated value `term::escape`d):

| Message | Class |
|---|---|
| `pin-toolkit: {file}[:{line}]: {message}` (per-file error, project config error) | error |
| `pin-toolkit: {fatal}` | error |
| `pin-toolkit: warning: ignoring unknown environment variable {VAR}` (was without `warning:`) | warning (`config`) |
| `pin-toolkit: warning: skipped (plugin {id} not in this build)` (was without `warning:`) | warning (`config`) |
| `pin-toolkit: warning: plugin {id} not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)` (was `note:`) | warning (`config`) |
| `pin-toolkit: warning: {file}:{line}: {message}` (ignore-file line) | warning (`config`) |
| `pin-toolkit: warning: project {display}: walk.gitignore = … does not apply …` (§5.3) | warning (`config`) |
| `pin-toolkit: warning: {path}: group config ignored: {dir} is not in trusted-groups (…)` (§6.1) | warning (`trust`) |
| `pin-toolkit: warning: own registry path of {display} unknown ({reason}); only trusted-registries count` (§11.2) | warning (`trust`); (rev. 6) a `note` when `{reason}` is `own-path-api = false` (the configured state, §9.9) |
| variable design: unreadable external include or downstream pipeline, unfollowable include, bad `sources` entry | warning (`follow`) |
| (rev. 4, V VD58) variable design: `{project}@{ref}: read from the local copy at {commit}; GitLab could not be asked ({msg})` | warning (`follow`); (rev. 5, review r4 L3) a `verbose` note when the file host has no bound credential and answers 401/403/404 |
| variable design: `send-followed-text` notice (rev. 4, L5: whenever it is on, V §5.4 step 10), foreign-owned checkout | warning (`trust`) |
| (rev. 4, PD44) `pin-toolkit: note: {path}: global config ignored in CI (name it with --global-config or PIN_TOOLKIT_GLOBAL_CONFIG)` | note |
| `pin-toolkit: note: project {display}: group {files or none}; repo {file or none}` (one per project) | note |
| `pin-toolkit: note: {path}: group config ignored in CI (it needs group-config-in-ci and a global config named with --global-config whose trusted-groups lists its folder)` (rev. 5, review r4 L1) | note |
| `pin-toolkit: note: project {display}: own registry path {prefix} ({from})`, `{from}` ∈ `gitlab.com`, `GitLab API`, `CI_REGISTRY_IMAGE` | note |
| variable design: include read from a local source | note |
| (rev. 6, §9.9; rev. 7, L2) variable design: `include <label> is not read (<local>; api-includes = false)`, `sources entry <P> (<layer> config) is not used (api-sources = false)` (rev. 8.3.1, review r83 M1, V VD74: never the URL), `downstream X is not read (<local>; api-downstream = false)` (`<local>` as in §9.9); (rev. 8, §9.11) the same with `remote reads to <host> are not allowed` (rev. 8.3: `… for <project path>`); (rev. 8.3.1, PD71, PD70) with `project moved` or `invalid project path` | note |
| (rev. 6, *owner* round 6 A3; V VD68) `pin-toolkit: note: {file}:{line}: ${NAME} not resolved ({reason})`: one per (site, name, reason) (rev. 7, L7: V VD68; the site is the name's definition in a run file, else the first use that reads it) for every variable found but not resolved | note |
| (rev. 7, PD53; M4b-3 moved-tag guard) `pin-toolkit: warning: {file}:{line}: tag moved: {V} was {O}, now {N} …` for a warn-level move | warning (`moved`) |
| (rev. 7; M4b-3) `pin-toolkit: note: {file}:{line}: tag moved: …` for a quiet move, only at `verbose` | note |
| (rev. 7, PD55, review L3) `pin-toolkit: warning: project {display}: trust-gitlab-registry has no effect: the own registry path is unknown (own-path-api = false)` (§11.4) | warning (`config`) |
| (rev. 8, §9.10) `pin-toolkit: note: project {display}: {file} turns on {W} for {H}; applied (…)` / `…; not applied (denied in {path} \| declined at the prompt)` | note |
| (rev. 8, §9.10) `pin-toolkit: warning: project {display}: {file} turns on {W} for {H}; not applied (repo-remote-reads = deny; …)`, (rev. 8.1) `…; not applied (repo-remote-reads = deny from {source})` and `…; not applied: no terminal to ask (…)` | warning (`trust`) |
| (rev. 8, §9.10) `pin-toolkit: warning: {path}: remembered remote-read answers ignored ({reason})`, `…: could not remember the answer in {path} ({error}); it holds for this run only` | warning (`config`) |
| (rev. 8, §9.11) variable design and §11.2: `… (<local>; remote reads to <host> are not allowed)`, `own registry path unknown (remote reads to <host> are not allowed)` | note |
| (rev. 8, §9.10) the prompt and the `pin-toolkit: hint: …` line after `always`/`never` | not a diagnostic: printed live on stderr at every level, only when a prompt is shown; not deduped, not in the summary or JSON |
| `pin-toolkit: debug: …` existing D66 lines | debug |
| `pin-toolkit: debug: policy {file}:{line} {plugin}:{kind} where={w} whose={o} -> style={s} update={on/off} major={…} min-age-days={n} ({rule})` | debug |

PD28: today's informational lines get the `warning:` prefix so every line has a class and a
grep-able form (test texts change; D33). The `policy` debug line holds repository text only
(paths, references, rule labels), no credentials; it goes through `Trace::emit`, so it is
escaped and follows the D66 rules.

### 10.3 Transport

`pin_core::diag`:

```rust
pub enum Severity { Warning, Note }
pub enum WarnClass { Follow, Trust, Config, Moved, Other }   // as_str: "follow", "trust", "config", "moved" (rev. 7, PD53), "other" (PD43)
pub struct Diagnostic { pub severity: Severity, pub class: WarnClass, pub file: Option<String>,
    pub line: Option<usize>, pub message: String }       // notes use WarnClass::Other
pub struct Diagnostics { /* Mutex<Vec<Diagnostic>> */ }
impl Diagnostics { pub fn warn(&self, class: WarnClass, …); pub fn note(&self, …); pub fn take(&self) -> Vec<Diagnostic>; }
```

One `Diagnostics` per run, shared through `Ctx`. The toolkit's own warnings (env, ignore files,
plan notices, trust) go into it too. Rendering at the end: dedup by `(severity, file, line,
message)` (V: followed files dedup without line, L3), sort by `(file, line, message)` with
file-less entries first, filter by level.

stderr order: debug lines (live, as today); notes; per-file and project config error lines;
then **either** the summary block (summary on and level ≥ default; it contains the warnings,
§10.6) **or** the warnings (summary off). Warnings are printed once. On a fatal exit the
diagnostics collected so far (e.g. unknown environment variables) print, filtered by level,
before the fatal line, and no summary is printed.

### 10.4 JSON

Top-level `warnings` (always present, possibly empty): `[{"class": "follow", "file":
"<display>", "line": n, "message": "…"}]`, `file`/`line` omitted when absent, `message` without
the `pin-toolkit: warning: ` prefix, `class` from the closed set of §10.3 (rev. 3). Same dedup
and order as stderr. Rows with status `skipped` or `unresolved` carry `reason_class` (§10.6;
V VD56). Notes, debug lines and the summary block are not in JSON (PD29: notes are human
diagnostics; JSON must not depend on the level or the summary switch, PA4; the summary is
derivable from `results[].reason_class` and `warnings`). Additive keys, `schema_version` stays
1 (VD20 precedent). A fatal run still prints no JSON (D43).

### 10.5 Exit codes

Warnings never change the exit code (PD30). A warning reports reduced reach (something could
not be read); its consequence on a reference already shows as a `skipped` or `unresolved` row,
and `unresolved` already gives exit 1. A `--strict` mode is PN3. The summary changes nothing
either.

### 10.6 End-of-run summary (rev. 3, owner round 4)

At the very end of stderr, one block that answers "what did not get pinned, and why". Printed
when the summary is on (§10.1), the level is `default` or higher, and there is anything to
report (≥ 1 `skipped` or `unresolved` row, or ≥ 1 warning); otherwise nothing.

```
pin-toolkit: summary: 9 skipped, 2 unresolved, 2 warnings
pin-toolkit: summary: moved: 1 unresolved (a pinned tag now points to another digest or commit: possible supply-chain attack; verify the move, then re-run with --accept-moved): .gitlab-ci.yml:7
pin-toolkit: summary: trust: 3 skipped (leak guard: text from followed files, untrusted registry; see trusted-registries): .gitlab-ci.yml:12, .gitlab/ci/b.yml:4, b/.gitlab-ci.yml:9
pin-toolkit: summary: follow: 2 skipped (an include could not be read, is not followed, or needs a remote read that is off): .gitlab-ci.yml:30, .gitlab-ci.yml:31
pin-toolkit: summary: error: 1 unresolved (lookup failed): .gitlab-ci.yml:40
pin-toolkit: summary: shared: 1 skipped (a variable is also read elsewhere): .gitlab-ci.yml:3
pin-toolkit: summary: off: 3 skipped (pinning off by configuration)
pin-toolkit: warning: teama/ci-lib:build.yml: include could not be read (403 Forbidden; …)
pin-toolkit: warning: send-followed-text is on: text from followed files was sent to evil.example.com
pin-toolkit: summary: note: 1 variable pinned in files no pipeline here includes; other projects that include them are not checked: templates/go.yml:2
```

- Line 1: counts. Then one line per reason class present, in the fixed order (rev. 7: `moved` first) `moved`,
  `trust`, `follow`, `error`, `shared`, `outside`, `unknown-value`, `frozen`, `policy`, `off` (most
  actionable first; designer's call), with the count, a fixed explanation per class, and the
  sites (`file:line`, sorted, deduped): at most 3 then `, … +{n} more` at `default`, all at
  `verbose`/`debug`. Class `off` lists no sites (the configuration chose it).
- Then the run's warnings (all classes, the §10.3 order and text), which are not printed
  elsewhere.
- (rev. 4, V VD61, *owner* round 5 on V-Q7) Last, when definitions in files reached only
  from orphan roots (V §6.1, §7) were pinned or updated: one line `pin-toolkit: summary: note: {n}
  variable(s) pinned in files no pipeline here includes; other projects that include them are
  not checked: {sites}` (sites as above). The block is printed also when this note is its only
  content ("anything to report" includes it). Not in JSON (designer's call: it is advice on
  reach, derivable from the rows' files; JSON stays independent of the switch, PA4).
  (rev. 5, review r4 L5) `variable(s)` stands for the count-dependent noun (`1 variable`,
  `2 variables`). Like the rest of the block, the note is not printed with the summary off
  (`--no-summary`, `PIN_TOOLKIT_SUMMARY=false`, `summary = false`) or at `quiet` (designer's
  call: the owner's switch suppresses the whole report; V VD61).
- Prefix `pin-toolkit: summary: ` on every summary line, so a log grep finds it; every value
  escaped.

(Rev. 7, PD53) A moved tag that is only warned about or accepted is not a skip: its row is
`pinned` or `updated`, with no `reason_class`; the warning carries the class `moved` (§10.3).

**Reason classes** (closed set, PD43; `Row.reason_class`, JSON `reason_class`). (rev. 4,
review L7) Each skip carries its class from the place that creates it: `Skip { class, text }`
(V §5.2, VD56), so `Failed.reason`, `Definition.frozen` and `Plan.reason` hold a `Skip`, and
today's `skipped`/`unresolved` reasons in the plugins get their class where they are written.
No text-to-class mapping table exists (rev. 3 left one to the builder; removed):

| Class | Meaning | Examples |
|---|---|---|
| `moved` | (rev. 7, PD53) the M4b-3 moved-tag guard blocked a re-pin: a pinned version now resolves to another digest or commit (the default for a git exact tag; an image exact tag only with `image-exact = "block"` or a rule) | `unresolved (tag moved: V was O, now N — possible supply-chain attack; verify it, then re-run with --accept-moved)`; the summary hint says to verify the move and re-run with `--accept-moved` |
| `trust` | a trust guard blocked it | V leak guard `skipped (text from <label> would be sent to <host>, which is not a trusted registry (leak guard; …))` (rev. 4, V-Q11); D45 `unresolved (<host>: not trusted for credentials …)` |
| `follow` | an include or downstream pipeline could not be read, or is not followed; (rev. 6) or needs a remote read that is off (§9.9); (rev. 8) or not allowed for its host (§9.11) or not applied by the gate (§9.10) | `skipped (include … could not be read (…))`, `… is not followed (follow = false)`, `… template:… is not followed in this version`, (rev. 6; rev. 7, L2) `… is not read (<local>; api-includes = false)`, (rev. 8) `… is not read (<local>; remote reads to <host> are not allowed)` |
| `error` | a lookup or internal step failed | today's `unresolved (…)` network and not-found reasons; `unresolved (internal: …)`; (rev. 7, M4b-3) `unresolved (releases: …)` (the Releases API list failed) |
| `shared` | the value is also used elsewhere in a way that blocks the pin, or for different artifacts (V §5.6, VD53) | `skipped ($TAG is also used at f:l (script))`; `unresolved ($TAG is used for different artifacts: …)` |
| `outside` | the definition is not in this run's files | `skipped ($X is defined in f, which is not in this run's files)` |
| `unknown-value` | the value is not known before run time | `skipped ($CI_COMMIT_TAG is set at run time)`; `… is not defined in the CI files …`; (rev. 6) `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api = false))` |
| `frozen` | the definition is in a place the tool must not edit (V `frozen`) | conditional-include definitions (V §6.1) |
| `policy` | the tool's rules leave this form alone | `templated reference`, `catalog-managed version`, `not a version: …`, `no exact version for tag …`, `unparseable reference`, `no safe place for comment`, ignore-pattern skips |
| `off` | a pinning rule turned it off | `skipped (pinning off by …)` |

PD41: the summary uses the collected diagnostics and the rows (no new state); JSON gets only
the two class keys, because consumers can group themselves and JSON must not depend on the
switch.

**As built (M-O, D215–D242; plan `docs/plans/m-o-diagnostics.md`):** all of §10.1–§10.6 is built. Deviations: (1) the run's `Diagnostics` is owned by the toolkit, not shared through `Ctx` (D216; the handle arrives with the first pin-core producer, V1e-1). (2) §10.2 trust notes keep M-C's texts (plan §L O10). (3) PT-V14 is `moved_tag_classes` in `moved_tags.rs`. (4) §10.6 explanation texts: `error` is "a lookup or internal step failed", `policy` "the tool's rules leave this reference alone" (D241), and `trust` differs from the example text here (allowed by §17). (5) On a fatal exit the diagnostics render at the folded level once the config is folded, else at the command line's level (`--debug`/`-q`/`-v`); `config check` and `config schema` use the latter (D225, D226, D235). (6) The block is a header plus one line per class. (7) `reason_class` and `warnings[].class` are open sets, `other` is reserved, `message` is not a stable text (D242). The classes `follow`, `shared`, `outside`, `unknown-value`, `frozen` and the PT-V13 notes have no producer yet.

---

## 11. Trust (rev. 3)

### 11.1 General rule: every leaking option has an allow-list

Owner round 3: every option that may send data somewhere, or read data the user did not
choose, is bounded by an allow-list of safe items, and the default list is the smallest
useful one (PG7, PD39). New options must add a row here.

| Option or behaviour | What may leak | Allow-list (and default) | Who may widen it |
|---|---|---|---|
| Registry lookups whose text comes from followed files (V VD47, leak guard) | text of another project's files (possibly secrets via `!reference`) in a registry request (path, tag, DNS name) | `trusted-registries` (§11.2); default: the project's own registry path (rev. 4: derived only from a configured GitLab host, §11.2 step 3). Opt-out: `send-followed-text` (§11.5), with a warning whenever it is on. `pin.own` (PD45) is not an allow-list: it never makes a destination safe | global, trusted group, env, CLI (§11.6) |
| Derived own registry path (rev. 4, §11.2 step 3; review H1) | the origin path and a token to a GitLab host; the answer makes a registry path trusted | the primary GitLab host (D40) or a host bound in the global `[hosts]`; never a host that only a repository's `gitlab-hosts` adds. (rev. 6) The request is made only with `own-path-api` on (default off, §9.9); (rev. 8) and only to a host allowed for remote reads (§9.11). (rev. 8, *owner* O-2) Offline: the global `[hosts."<gitlab host>"] registry` key (§11.2 step 2b) makes `<registry>/<origin path>` trusted without a request; no public registry, no group or repository key | global only (the host, `registry`); every layer (the switch, §9.9; a repository's `true` gated, §9.10) |
| Report output (rev. 4, V VD62; review L3) | followed text (possibly secrets) in rows, reasons, JSON, warnings, debug lines and CI logs | followed text is printed only for groups that were looked up (trusted destination or `send-followed-text`); else the reference as written at the use site | as the leak guard |
| Whole registry of a self-managed GitLab | as above | `trust-gitlab-registry` (§11.4); default off; never on `gitlab.com` | global, trusted group, env |
| Public registries | as above, to a host anyone can publish on | a `trusted-registries` (or `pin.own`) entry for a host in `PUBLIC_REGISTRIES` must name a path (designer's call, §11.2); rev. 4 (PD47): the entry host is canonicalised first and the list is extended. A typo guard, not a security boundary | — |
| Global config in CI (rev. 4, PD44; review M4) | a global config on a shared runner (another tenant's file) binds credentials, trusts groups, adds local `sources` paths or turns on `send-followed-text` | in CI the global config is read only when named (`--global-config`, `PIN_TOOLKIT_GLOBAL_CONFIG`); default: not read | env, CLI |
| Group configs (§6.1) | a foreign or stray file changes policy, `--check` results or trust | `trusted-groups` (folders); default: none. In CI: none unless `group-config-in-ci` and (rev. 5, review r4 L1) a named global config (PD44) lists the folder | global only (list); global, env, CLI (CI opt-in) |
| Local follow sources (V §6.1, VD48) | the tool reads local files a repository chose (review H1) | local `sources` paths only from the global config or a trusted group config; a checkout must have the project as its origin | global, trusted group |
| Sibling checkouts in group folders (V §6.1) | as above | `group_dirs` = trusted group folders (§6.1); none in CI by default | as group configs |
| Checkouts owned by another user (V VD49) | a foreign file read with reduced trust | inside a `trusted-groups` folder only (like git's `safe.directory`) | global only |
| GitLab credentials (D31, D37, D45) | a token sent to a host | primary host + global `[hosts]` bindings (unchanged) | global, env, CLI (unchanged) |
| GitLab API reads while following (V §6.1) | include addresses (written in the repository or in followed files: `project:`, `component:`, `trigger: project`, `sources` URLs) and the token to a GitLab host | the resolve set `{primary} ∪ gitlab-hosts` (D40) and the credential bindings above. Rev. 4 (review H1, L9): the resolve set is **repository-widenable** (`gitlab-hosts` and `sources` URLs are repository keys), so it bounds where requests go but is never a trust signal. What reaches output or a registry from these reads is bounded by the leak guard (V VD47), the file host (V VD59: a followed file's addresses go only to its own host; rev. 5, review r4 M1: a repository-layer `sources` URL never redirects an address written in a followed file, and a file read from a local copy has the copy's origin host as its file host), §11.2 step 3 (PD36) and the report rule (V VD62). With `check-upstream` on (V VD58; rev. 6: default off) a branch-like followed file is asked of the API even when a local copy exists, under the same bounds. (rev. 6, *owner* round 6 A2) Every one of these reads is off by default: `api-includes`, `api-sources`, `api-downstream`, `check-upstream` (§9.9) (V1e-2b, D682, D683: the resolve set no longer bounds a `sources` URL of the global file or of a trusted group file: such a URL may name any host that the global `[hosts]` allows for remote reads, and the gate names that host) | repository (`gitlab-hosts`, `sources` URLs), as before; the switches: every layer (§9.9, PD49) |
| (rev. 8, *owner* round 7) Remote reads for resolution, per host (§9.11) | the user's IP, the time, include addresses and the origin path to a GitLab host, with the token bound to it | hosts allowed for remote reads: the primary GitLab host (D40) and global `[hosts]` entries with `remote-reads = true`; a repository's `gitlab-hosts` or `sources` URL never adds one. Default: the primary only (rev. 8.3.1, review r83 H2; rev. 8.3, PD69: not when the primary is the shared SaaS host `gitlab.com`; then nothing is allowed until `[hosts."gitlab.com"] remote-reads = true` or `remote-read-paths`); (rev. 8.3, PD70) `remote-read-paths` narrows a host to project paths; (rev. 8.3.1, PD71) no remote read follows a redirect | global only |
| (rev. 8, *owner* round 7 O-3) Remote reads a repository file turns on (§9.10) | as the row above, started by a cloned repository in a local run | `[repo-remote-reads] allow` entries and remembered `always` answers (state file); `mode` decides the rest; (rev. 8.1) `deny` entries, remembered `never` answers (every mode) and an env/CLI `deny` (over `allow` entries) narrow it. Default `allow` (owner; residual risk R18, README) | global, env, CLI (`mode`); global (entries); the user at the prompt (state) |
| Releases API list (rev. 7, PD54; M4b-3 moved-tag guard) | the project path and a token to the GitLab host of the component or include being pinned | the same host, client and credentials as the tag list (a core lookup, §9.9), only under `--update` with `min-age-days > 0`; when the project path comes from a followed file's variable, the request is part of V's `resolve_use`, so the leak guard and the same-host rule cover it (V VD63, VD70) | — |
| Registry credentials | registry auth sent to a host | the per-host entries of the user's registry auth file (unchanged) | the user |
| Debug output (D66) | secrets in logs | the D66 field allow-list (unchanged) | — |

(rev. 6) `[pin.resolve-anyway]` (§8.10) has no row: it is not leak-capable. It changes only
where a pin is written (V VD65); every lookup it adds still passes V's leak guard, which runs
after it (V VD64), and it reads nothing new. Its `-match` regex is the allow-list the owner's
pattern asks for, against a different risk (a write that may break something elsewhere).
The remote-read switches of §9.9 make no host reachable that was not reachable in rev. 5;
they only make the default "no network for variables". (rev. 8) §9.11 narrows the hosts: a
remote read reaches only a host the user allowed, so a repository that turns a read on
(§9.10) chooses whether the network is used, never where it goes.

### 11.2 `trusted-registries`

```toml
trusted-registries = ["registry.example.com/team", "harbor.internal:8443", "docker.io/myorg"]
```

- Top-level key; entries `host[:port][/path]` (host rules as `gitlab-hosts`, path
  `[a-z0-9._/-]+`, no trailing `/`), matched as prefixes (§8.3, PD19). Invalid entry →
  ``{path}: invalid trusted-registries entry `x` ``.
- An entry without path whose host is in `defaults::PUBLIC_REGISTRIES` is invalid:
  ``{path}: trusted-registries entry `docker.io` would trust a whole public registry; name a
  path (e.g. docker.io/myorg)`` (owner: never whole public registries; designer's call to make
  it an error, not just a default).
- (rev. 4, policy Q9, PD47) The entry's host is canonicalised before matching and before the
  public check, through the one function registry credentials use,
  `pin_core::registry_host::canonical_host` (moved from `oci::creds`, ungated; behaviour
  unchanged: `index.docker.io`, `registry-1.docker.io` → `docker.io`). So
  `index.docker.io` (host only) is refused like `docker.io`, and `index.docker.io/myorg`
  matches `docker.io/myorg/app`. `PUBLIC_REGISTRIES` (§7.1) holds exact hosts and suffix
  patterns `*.<domain>` (a host matches when it ends in `.<domain>`). Per-tenant hosts
  (`<name>.azurecr.io`, `<account>.dkr.ecr.<region>.amazonaws.com`) are not public: one
  organisation owns each. The man page and README say the list is a typo guard, not a
  security boundary: a registry missing from it can be trusted whole by mistake. A
  `public-registries` override is deferred (§19). The same rules apply to `pin.own`
  entries (PD45).
- Meaning: "ours" (PD35): a safe destination for V's leak guard **and** `own` for `whose`
  (§8.3). One list (owner round 4). (rev. 4) `pin.own` (PD45) adds `own` only.
- Layers (§11.6): global, trusted group, env `PIN_TOOLKIT_TRUSTED_REGISTRIES` (comma-separated),
  CLI `--trusted-registry PREFIX` (repeatable). Between file layers the nearest list replaces
  (PD34); env and CLI add to it (designer's call: their use is "also trust this one for this
  run", e.g. in a CI job).

**Derived own registry path** (owner round 4, PD36): every project also trusts its own
registry path, whatever the list says (designer's call: the path lives on the server that
already holds the project; clearing it protects nothing). It is derived from the project's
origin (§5.1), lazily (only when the leak guard or a `whose` selector needs it), memoised per
project:

1. Origin host = `PUBLIC_GITLAB` (`gitlab.com`): `registry.gitlab.com/<origin path,
   lowercased>`, offline.
2. In GitLab CI (`GITLAB_CI=true`) and `CI_PROJECT_PATH` equals the origin path and
   `CI_SERVER_HOST` the origin host (case-insensitive): `CI_REGISTRY_IMAGE`.
2b. (rev. 8, *owner* round 7 O-2, PD59) Else, if the **global** `[hosts."<origin host>"]`
   entry (`kind = "gitlab"`) has `registry = "<host[:port]>"`: `<registry>/<origin path,
   lowercased>`, offline (no request, no switch). The value is `host[:port]` (host rules as
   `gitlab-hosts`; no scheme, no path), put through `registry_host::canonical_host` (PD47);
   global config errors (fatal, D43): a host in `PUBLIC_REGISTRIES`
   (``{path}: hosts."{h}".registry `{r}` is a public registry; the own registry path must be
   on your own registry``), a path or scheme (``… must be host[:port]``), and the key on
   `[hosts."gitlab.com"]` (``… has no effect on gitlab.com (its registry is
   registry.gitlab.com, step 1)``; rev. 8.1, review r8 nit: the `[hosts]` key is compared
   lowercased and without a `:443` port, so `[hosts."GitLab.com"]` counts), and the key on
   an entry whose `kind` is not `gitlab` (§9.11). Global only, like all of `[hosts]` (spec §7.3): it makes a
   registry path trusted, so no group or repository file may set it (§6.3). Not in CI unless
   the global config is named (PD44); in GitLab CI step 2 decides first anyway. A GitLab with
   a relative URL root is not modelled (the origin path then holds the root's segments, V
   §6.5): the path is wrong, its lookups fail visibly (`unresolved`), and `own-path-api` is the
   remedy (README).
3. Else, if `own-path-api` is on (rev. 6, §9.9; default off), (rev. 8) the origin host is
   allowed for remote reads (§9.11), and the origin host is the
   primary GitLab host (D40 chain) or a host bound in the
   **global** `[hosts]` table (rev. 4, review H1; rev. 8.1, review r8 L3: an entry with
   `token-env` or `registry`, not `remote-reads` alone, §9.11): `GET /projects/:id` on it (with the
   credentials D31/D37/D45 allow), field `container_registry_image_prefix`. A host that only
   a repository's `gitlab-hosts` adds is never asked: the resolve set is
   repository-widenable, and the answer of a server the repository chose would make that
   server's registry trusted (fixture `exfil-derived-path`, V S46, PT-C12). (Rev. 3 asked
   any resolve-set host.)
4. Else, or on failure (no token, 4xx/5xx, field empty because the registry is off): no
   derived path; when the leak guard, a `whose` rule or `$CI_REGISTRY_IMAGE` (V VD60) needed
   it, one `trust` warning per project: `own registry path of {display} unknown ({reason});
   only trusted-registries count`. `{reason}` for step 3's refusal: `{host} is not the
   primary GitLab host or bound in the global [hosts]`. (rev. 6) `{reason}` when step 3 is
   skipped because the switch is off: `own-path-api = false`; then the line is a `verbose`
   note, not a warning (the configured state; every local run on a self-managed host would
   warn otherwise). (rev. 8) `{reason}` when the origin host is not allowed for remote reads:
   `remote reads to {host} are not allowed` (a `verbose` note, §9.11). The `-v` note of a known
   path names step 2b as `{from}` = `[hosts] registry`.

(rev. 6, *owner* round 6 A2) **Local only.** With the default `own-path-api = false` the
derived path is known on `gitlab.com` (step 1, offline) and in GitLab CI for the CI project
(step 2, the job's env), and unknown in a local run against a self-managed GitLab. Then the
leak guard trusts only `trusted-registries` (R8), `whose` counts only `trusted-registries`
and `pin.own`, and V's `$CI_REGISTRY_IMAGE` is unknown: its uses are skipped with
`$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (own-path-api =
false))` (V VD67). The git origin gives the project path but not the registry host of a
self-managed GitLab (often another host or port), so it cannot be derived from the origin
alone without guessing (V anti-goal). (rev. 8, *owner* round 7 O-2 = yes, reopening V-Q3) The
user names that host once in the global `[hosts."<gitlab host>"] registry` (step 2b), and the
path is known offline: the leak guard has its default trusted destination, `whose` of a
literal reference agrees with CI, `trust-gitlab-registry` has its host (§11.4) and V's
`$CI_REGISTRY_IMAGE` and `$CI_REGISTRY` are known (V VD72).

Reconciliation with V (designer's call): V removed CI environment variables as **variable
sources** (V §6.5). Step 2 reads `CI_REGISTRY_IMAGE` as a trust input, because `CI_JOB_TOKEN`
cannot call `GET /projects/:id`, so in CI the API step would always fail. Rev. 4 (*owner*
round 5, V VD60): the derived path is also the value of `$CI_REGISTRY_IMAGE` in V's pass
(`Ctx::own_registry_path`, computed by these steps), so `image: $CI_REGISTRY_IMAGE/x:1` is
resolved the same way locally (steps 1, 3) and in CI (step 2). (rev. 5, review r4 M3) This is
the value for this project's own files only: a downstream project X (V §6.3) gets X's own
path where it is computable offline (gitlab.com, step 1; rev. 8: or step 2b with the `registry`
key of X's host, V VD72); otherwise X's `$CI_REGISTRY_IMAGE`
is unknown and no projects API request is made for X. Environment input is trusted
(spec §7.3), and the path check ties it to the project being processed: in a group-folder run
inside CI only the CI project itself matches.

### 11.3 Interface

```rust
// pin_core::policy (pure)
pub struct RegistryPrefix { pub host: String, pub port: Option<u16>, pub path: Option<String> }
pub struct Trust {
    pub registries: Vec<RegistryPrefix>,       // folded trusted-registries (+ env/cli additions)
    pub derived: OnceLock<Option<RegistryPrefix>>, // §11.2, filled lazily by the toolkit
    pub gitlab_registry: Option<RegistryPrefix>,   // §11.4: host-only entry when opted in
    pub gitlab_server: Option<(String, Option<u16>)>, // project's self-managed GitLab server; None on gitlab.com
                                                  // rev. 5 (L2): None unless primary or bound in the global [hosts]
                                                  // rev. 8 (PD58): "bound" = a kind = "gitlab" entry, token-env optional
                                                  // rev. 8.1 (L3): "bound" = such an entry with token-env or registry;
                                                  //   remote-reads = true alone does not bind
    pub own_extra: Vec<RegistryPrefix>,        // rev. 4 (PD45): folded `pin.own`; `whose` only
}
impl Trust {
    /// "Ours" (§8.3): registries ∪ derived ∪ gitlab_registry match a Registry location;
    /// gitlab_server matches a GitLabProject location.
    pub fn ours(&self, l: &Location) -> bool;
    /// rev. 4 (PD45): `whose = own` ⇔ `ours(l)` ∨ an `own_extra` entry matches.
    pub fn own(&self, l: &Location) -> bool;
    /// §11.2 rules; rev. 4: the host goes through `registry_host::canonical_host` first and
    /// the public check uses `defaults::PUBLIC_REGISTRIES` (exact hosts and `*.` suffixes).
    pub fn parse_entry(s: &str) -> Result<RegistryPrefix, String>;
}
```

`Ctx::trusted_destination(&Location) -> bool` = `trust.ours(l)` after the derived path is
filled (it may call the GitLab API once per project, through the run's GitLab client cache).
V's leak guard calls it (V §5.4 step 4b). (rev. 4, review M3) `Policy::whose` calls
`Trust::own`, which includes `ours`, so every safe destination is `own`; the reverse does not
hold for `pin.own` entries, which are never passed to `trusted_destination` (property §13.3,
planted violation §13.4). `Ctx::own_registry_path() -> Result<String, String>`
(rev. 4, V VD60; for the pass's project, like `trusted_destination`) returns the memoised
derived path or the step-4 reason; `trusted_destination`
reads the same memo.

### 11.4 `trust-gitlab-registry`

`trust-gitlab-registry = true` (global, trusted group, env `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY`;
default false) adds the registry **host** of the project's GitLab server as a host-only entry:
the host part of the derived path (§11.2 steps 2–3), or `CI_REGISTRY` in GitLab CI. Owner
round 4: opt-in, for a self-managed GitLab whose registry only the organisation uses. When
the server is `gitlab.com` the setting is ignored with a note (`trust-gitlab-registry has no
effect on gitlab.com`): `registry.gitlab.com` is a public registry.

(Rev. 7, review L3, PD55) The host comes from the derived path, so in a **local run on a
self-managed host with `own-path-api` off** (§9.9; step 3 of §11.2 is not taken and step 2
needs CI) there is no host to add and the setting does nothing, (rev. 8) unless the global
`[hosts."<gitlab host>"] registry` gives the path offline (§11.2 step 2b; then the setting
works and no warning is printed). That is stated in the README
and `--help`, and when the key is set and has no effect one `config` warning is printed per
run: `project {display}: trust-gitlab-registry has no effect: the own registry path is unknown
(own-path-api = false)`. A warning rather than the `verbose` note of PD50: notes print only at
`verbose`, and a user who set this key expects an effect. In GitLab CI (`CI_REGISTRY`) and
with `own-path-api` on the setting works as before. (rev. 8) The warning's text names the
remedy: `… unknown (own-path-api = false; set registry in [hosts."{host}"] of the global
config)`.

### 11.5 `send-followed-text`

V VD47's opt-in: look up uses whose text comes from followed files even when the destination
is not trusted. Global key `send-followed-text`, env `PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, flag
`--send-followed-text`; default false. When it lets any lookup through, one `trust` warning
per run names the hosts (V S30): `send-followed-text is on: text from followed files was
sent to <hosts>`. Rev. 4 (review L5): whenever the setting is on and nothing was let
through, one `trust` warning still says `send-followed-text is on: text from followed files
may be sent to registries that are not trusted (none was sent in this run)`, so a setting
left on in a global config is seen. Not settable in group configs (designer's call: accepting a
leak risk is a personal choice, like credentials; a shared folder file should not make it).

### 11.6 Which layer may set what

| Key | class | default | global | group (trusted) | repo | env | cli |
|---|---|---|---|---|---|---|---|
| `trusted-registries` | T | `[]` (+ derived) | ✓ | ✓ | ✗ (error) | `PIN_TOOLKIT_TRUSTED_REGISTRIES` (adds) | `--trusted-registry` (adds) |
| `trust-gitlab-registry` | T | `false` | ✓ | ✓ | ✗ | `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY` | — |
| `send-followed-text` | L | `false` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_SEND_FOLLOWED_TEXT` | `--send-followed-text` |
| `trusted-groups` | T | `[]` | ✓ | ✗ | ✗ | — | — |
| `group-config-in-ci` | T | `false` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` | `--group-config-in-ci` |
| `[plugins.gitlab-ci.sources]` local paths (V VD48) | T | none | ✓ | ✓ | ✗ (error) | — | — |
| `[plugins.gitlab-ci.sources]` URLs (rev. 5, review r4 M1: a repository-layer URL applies only to includes written in the repository's own files, V VD59) | L | none | ✓ | ✓ | ✓ | — | — |
| `summary` | - | `true` | ✓ | ✗ | ✗ | `PIN_TOOLKIT_SUMMARY` | `--no-summary` |
| `pin.own` (rev. 4, PD45; not leak-capable: never a safe destination) | T | `[]` | ✗ (PN4) | ✓ | ✓ | — | — |
| `[plugins.gitlab-ci] check-upstream` (rev. 4, §9.8) | L | (rev. 6) `false` | ✓ (rev. 6, *owner* O-1) | ✓ | ✓ (rev. 8: `true` gated, §9.10) | `PIN_TOOLKIT_CHECK_UPSTREAM` | `--check-upstream` |
| `[plugins.gitlab-ci] api-includes`, `api-sources`, `api-downstream` (rev. 6, §9.9) | L | `false` | ✓ | ✓ | ✓ (rev. 8: `true` gated, §9.10) | `PIN_TOOLKIT_API_INCLUDES`, `…_API_SOURCES`, `…_API_DOWNSTREAM` | `--api-includes`, `--api-sources`, `--api-downstream` |
| `own-path-api` (rev. 6, §9.9) | L | `false` | ✓ | ✓ | ✓ (rev. 8: `true` gated, §9.10) | `PIN_TOOLKIT_OWN_PATH_API` | `--own-path-api` |
| `[repo-remote-reads] mode` (rev. 8, §9.10, PD56) | T | `allow` | ✓ | ✗ (error) | ✗ (error) | `PIN_TOOLKIT_REPO_REMOTE_READS` | `--repo-remote-reads MODE` |
| `[repo-remote-reads] allow`, `deny` (rev. 8, §9.10, PD57) | T | `[]` | ✓ | ✗ (error) | ✗ (error) | — | — |
| remembered `ask-once` answers (rev. 8, PD57; state, not a setting) | T | none | the state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` (written only after a prompt's `a`/`v` and by `state prune`; rev. 8.1: read in every mode outside CI, for `never`; not read in CI) | — | — | — | — |
| `[hosts."<h>"] remote-reads` (rev. 8, §9.11, PD58) | L | primary: `true` (rev. 8.3, PD69: `false` on a shared SaaS host, `gitlab.com`); others: `false` | ✓ | ✗ (error) | ✗ (error) | — (deferred, §19) | — |
| `[hosts."<h>"] remote-read-paths` (rev. 8.3, §9.11, PD70) | L | none (all paths) | ✓ | ✗ (error) | ✗ (error) | — (deferred, §19) | — |
| `[hosts."<gitlab host>"] registry` (rev. 8, §11.2 step 2b, PD59) | T | none | ✓ | ✗ (error) | ✗ (error) | — | — |
| `[moved-tags] git-exact`, `image-exact`, `floating`, `rules` (rev. 7, PD52; M4b-3; rev. 8.2: was `[moved_tags]`; not leak-capable) | P | `block`, `warn`, `quiet`, `[]` | ✗ (PN4) | ✓ | ✓ | `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`, `…_MOVED_TAGS_IMAGE_EXACT`, `…_MOVED_TAGS_FLOATING` (no env for `rules`) | — |
| `--accept-moved` (rev. 7; M4b-3: `block` acts as `warn` for this run) | P | off | — | — | — | — (no env twin, M4b-3) | `--accept-moved` |
| `[pin] release-age-releases`, `release-age-undated` (rev. 7, PD52; M4b-3's `[release_age] releases`/`undated`) | L (releases), P (undated) | `true`, `unknown` | ✗ (PN4, as all of `[pin]`) | ✓ | ✓ | `PIN_TOOLKIT_RELEASE_AGE_RELEASES`, `…_RELEASE_AGE_UNDATED` | — |
| `[pin.resolve-anyway]` (rev. 6, §8.10; not leak-capable) | P | off, `""` | ✗ (PN4) | ✓ | ✓ | — | — |
| global config file (rev. 4, PD44) | T | the default path outside CI; none in CI | — | — | — | `PIN_TOOLKIT_GLOBAL_CONFIG` | `--global-config PATH` |

**Class rule (rev. 8.2, review L5).** The class column is the key's registry class (K §D.1,
`pin_core::keys::Class`): `-` none; `R` resource cap; `C` credential binding (the key decides
where a credential goes); `T` trust (which files, registries, groups or hosts are trusted); `L`
leak-capable (sends a request or text to a host); `P` supply-chain guard (decides whether a pinned
reference may move). The class says what a setting can do; it does not decide the layers. The
✗/✓ cells do (PD40). Cells that are ✓ in a repository file for a `T` or `L` key (`pin.own`,
the URL `sources`, `release-age-releases`, `check-upstream`, the `api-*` switches) are accepted
under PD40 and **not** gated by the class (rev. 8.3, report item 2, PD63: open question O-R1 is
closed; the ✓ cells stay). Each such key is bounded by something other than its class:

| Key | Class | What bounds it |
|---|---|---|
| `check-upstream`, `api-includes`, `api-sources`, `api-downstream`, `own-path-api` | L | a repository `true` passes the personal gate (§9.10, PD56), and every read goes only to allowed hosts (§9.11, PD58) |
| `[plugins.gitlab-ci.sources]` URLs | L | used only with `api-sources` on (V S64), so the gate and the host check apply; a repository URL serves only that repository's own includes (V VD59) |
| `pin.release-age-releases` | L | default `true`; a repository can only turn it off, which sends nothing; an env or CLI value weaker than the files is named on stderr (D128) |
| `pin.own` | T | makes a location `own` for rule matching only; it is never a safe destination (PD45), so it trusts nothing |

The class says what a setting can do; the layer cells decide who may set it. A repository ✓ on a `T` or
`L` key is allowed only where a check above bounds it. A `C` key stays ✗ in a repository file. Classes of keys this table adds that K's §D.1 does not list
(`pin.own`, `[repo-remote-reads]`, `[hosts]` `remote-reads`/`registry`, `[pin.resolve-anyway]`)
are the designer's proposal, confirmed when their registry rows land (P8.2-10).

**Names and pairs (rev. 8.3, report item 3, PD64).** Three exception rows: `repo-remote-reads.mode` →
`PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads` (M-R); `trusted-registries` → `--trusted-registry`
(`PIN_TOOLKIT_TRUSTED_REGISTRIES` already follows the leaf rule; M-C); `config.global-file` →
`PIN_TOOLKIT_GLOBAL_CONFIG`, `--global-config` (M-G). Presence-only bool flags become pairs: `--check-upstream`/
`--no-check-upstream`, `--api-includes`/`--no-api-includes`, `--api-sources`/`--no-api-sources`,
`--api-downstream`/`--no-api-downstream`, `--own-path-api`/`--no-own-path-api`, `--send-followed-text`/
`--no-send-followed-text`, `--group-config-in-ci`/`--no-group-config-in-ci`, `--summary`/`--no-summary`,
`--follow`/`--no-follow`, `--variables`/`--no-variables`. A lone `--no-x` would fail `flags_follow_leaf_rule`.
`--quiet`/`--verbose` are not twins (`-q` and `-v` are two levels, PD62).

**Names and notes (rev. 8.2).** The env-name list is `pin_core::keys::env_names()` (K D100; it
replaces `KNOWN_VARS`). (review L6) The table, the switch and the config table are
`repo-remote-reads`; the state file is `remote-reads.toml` under the state directory; the show
key is `state.remote-reads-file`; the Home-Manager hint path comes from that key's constant.
(review L8) `own-path-api` is top-level on purpose: it decides how `$CI_REGISTRY_IMAGE` is
resolved for every plugin's reads (V VD67), not one plugin's read, so it does not sit under
`plugins.gitlab-ci` with the other `api-*` switches.

PD40 (designer's call per key): `trusted-groups` and `group-config-in-ci` cannot come from a
group file (a folder must not trust itself); `send-followed-text` is personal (§11.5); a
repository sets none of them (PA7); `trust-gitlab-registry` has no CLI flag (a standing
choice per installation, not per run). (rev. 8, PD56–PD59) `[repo-remote-reads]` and the
`[hosts]` keys `remote-reads`, `remote-read-paths` and `registry` are personal: a repository must not loosen its
own gate or choose where remote reads go or which registry is its own; a group file must not
do either for the repositories below it. Rev. 4 (review M3): PA7 holds for local runs; in CI
the repository writes the job's env and argv (`.gitlab-ci.yml`), so there env and CLI
settings are the repository's choice too. That is accepted: a CI job that a repository
controls can already read whatever its job token reads; the leak guard protects a user's
personal credentials in local runs. ✗ in a group or repo file is a config error of that
file's projects (§5.8), naming the key and layer.

`config show` lines (after `verbosity`; `trusted-registries` shows the folded list, the derived
path appears in the `-v` note of a real run because it may need the network):

```
summary = true  # default
trusted-groups = ["/home/u/projects"]  # global
group-config-in-ci = false  # default
trusted-registries = ["registry.example.com/team"]  # group
trust-gitlab-registry = false  # default
send-followed-text = false  # default
```

Rev. 4 adds `pin.own = []  # default` (with the `[pin]` lines), `plugins.gitlab-ci.check-upstream
= false  # default` (§9.8; rev. 6: off everywhere) and, in CI without a named global config,
`# config.global-file = none  # not read in CI (PD44)`. Rev. 6 adds the lines of §8.10 and
§9.9. Rev. 8 adds the lines of §9.10 (`repo-remote-reads.*`, `state.remote-reads-file`, the
gate state of each widened switch) and §9.11 (`hosts.<h>.remote-reads`, `remote-read-hosts`),
and `hosts.<h>.registry = …  # global`.

The env-name list (rev. 8.2: `pin_core::keys::env_names()`, formerly `KNOWN_VARS`) gains `PIN_TOOLKIT_VERBOSITY`, `PIN_TOOLKIT_FOLLOW`, `PIN_TOOLKIT_VARIABLES`,
`PIN_TOOLKIT_SUMMARY`, `PIN_TOOLKIT_TRUSTED_REGISTRIES`, `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY`,
`PIN_TOOLKIT_SEND_FOLLOWED_TEXT`, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` and (rev. 4)
`PIN_TOOLKIT_CHECK_UPSTREAM`, `PIN_TOOLKIT_GLOBAL_CONFIG` and (rev. 6)
`PIN_TOOLKIT_API_INCLUDES`, `PIN_TOOLKIT_API_SOURCES`, `PIN_TOOLKIT_API_DOWNSTREAM`,
`PIN_TOOLKIT_OWN_PATH_API` and (rev. 8) `PIN_TOOLKIT_REPO_REMOTE_READS`. The tool also reads
`XDG_STATE_HOME` (rev. 8, the state file, §9.10; not a `PIN_TOOLKIT_*` name). (Rev. 7: M4b-3 adds `PIN_TOOLKIT_MOVED_GIT_EXACT`,
`PIN_TOOLKIT_MOVED_IMAGE_EXACT`, `PIN_TOOLKIT_MOVED_FLOATING`, `PIN_TOOLKIT_RELEASE_AGE_RELEASES`,
`PIN_TOOLKIT_RELEASE_AGE_UNDATED` before this design; they stay in the list; rev. 8.2: the three `MOVED` names are `PIN_TOOLKIT_MOVED_TAGS_*`.) The tool also reads `CI`,
`GITLAB_CI`, `CI_PROJECT_PATH`, `CI_REGISTRY_IMAGE`, `CI_REGISTRY` (trust inputs only) and, as
today, `CI_SERVER_HOST`.

---

## 12. Help, man page, README (rev. 3, owner round 3 Q1)

### 12.1 `--help`

The top-level command's `after_help` (and `after_long_help`) ends with this notice, one
constant `cli::SECURITY_NOTICE` (PD42; rev. 8.3, report item 5, PD66: the built name, so `TRUST_NOTICE` is retired):

```
Trust: pin-toolkit reads included files of other projects to resolve variables.
Text from those files is sent only to trusted registries (trusted-registries;
default: this project's own registry path); other lookups are skipped, see the
summary. --send-followed-text sends it anyway. Group configs apply only in
folders listed in trusted-groups. In CI the global config is read only when
named (--global-config), and group configs only with --group-config-in-ci
and a named global config that lists their folder. See README "Leak guard"
and pin-toolkit(1).
```

(rev. 4, review nit, PD44) The last sentences name the CI rule for both config sources
(rev. 3: "and not in CI", group configs only). (rev. 5, review r4 L1) They say that a group
config in CI also needs the named global config (rev. 4 read as if `--group-config-in-ci`
alone were enough).

The help of `--send-followed-text`, `--trusted-registry`, `--group-config-in-ci`,
`--global-config`, `--check-upstream` and `--no-follow` names the same README section.
(rev. 6) The help of `--api-includes`, `--api-sources`, `--api-downstream`,
`--check-upstream` and `--own-path-api` also names README "Remote reads" (§9.9). (rev. 8) So
does the help of `--repo-remote-reads MODE`, which lists the four modes and says that a
repository's config may turn remote reads on and that `allow` is the default. (rev. 8, PD60)
The `state` subcommand's help (`state export`, `state prune`, `--format`, `--all`) names the
same section. `SECURITY_NOTICE`
is widened (rev. 8.2, K H4) to the README `## Security` scope: after the paragraph above it
carries the credential model of K §F.4 (GitLab tokens go only to their own host; registry
logins only to the host they are stored for; every other host is anonymous; a repository
config can name hosts to query but never binds a credential to them) and ends with
`See README "Security", "Leak guard" and pin-toolkit(1).` K's §F.4 names the same text
`SECURITY_NOTICE`; one constant only (P8.2-9, call 2 in `design-r82-k-changes.md`). The gate
has its own README section and help text.

(rev. 8.3, report item 5, PD66; orchestrator-accepted, not a new text) At M-H the notice keeps one constant,
`SECURITY_NOTICE`, set as `after_help` only (clap shows it for `--help` when `after_long_help` is unset, and
`clap_mangen` renders it into the man page). The trust paragraph above is appended in short form: who gets
followed text (`trusted-registries`, with `--send-followed-text` as the exception), group configs only in
`trusted-groups` and only with a named global config in CI, and the CI rule of §6.1 item 6. The notice stays
12–15 lines and ends with one link line: `See README "Security", "Leak guard" and pin-toolkit(1).`

### 12.2 Man page

- Generated from the same clap `Command` with `clap_mangen` (`Man::new(cmd).render`); the
  notice reaches the page through `after_long_help` (clap_mangen's extra section). A hidden
  subcommand `pin-toolkit man` writes the roff page to stdout; it reads no config, walks
  nothing and makes no request (designer's call: no `build.rs` copy of the CLI types, and the
  page always matches the binary).
- Nix (`nix/package.nix`): `nativeBuildInputs` gains `installShellFiles`; `postInstall` runs
  `$out/bin/pin-toolkit man > pin-toolkit.1` and `installManPage pin-toolkit.1`
  (`share/man/man1/pin-toolkit.1`). The static build (`pin-toolkit-static`) runs on the build
  host, so the same step works; a cross build would take the page from the native package
  (builder notes it if one appears).
- `nix/dist.nix` copies `share/man/man1/pin-toolkit.1` into the tarball next to `README.md`.
- `nix/checks.nix` gains a check that the package contains the page and that it contains the
  notice's first line.

### 12.3 README

- New section **"Leak guard"** in plain language: what a followed include is; why text from it
  must not go to an arbitrary registry (an include can hold a secret via `!reference`, and a
  registry request carries its path, tag and host name); what the tool does by default (skips,
  shown in the summary); how to trust a registry (one line of `trusted-registries`); what
  `send-followed-text` does and why it warns; that a repository config can never trust
  anything. It contains `cli::SECURITY_NOTICE` verbatim between `<!-- trust-notice:begin -->`
  and `<!-- trust-notice:end -->`.
- Section **"Trust settings"**: the §11.6 table, the §11.1 allow-list table, the derived own
  path and its CI source (rev. 4: asked of the API only on the primary GitLab host or a host
  bound in the global `[hosts]`, PD36), `pin.own` (`own` only, never a safe destination,
  PD45), and that `PUBLIC_REGISTRIES` is a typo guard, not a security boundary (PD47).
- (rev. 4, PD44) Global config: not read in CI unless named with `--global-config` or
  `PIN_TOOLKIT_GLOBAL_CONFIG`; why (a shared runner's home can hold another tenant's file).
- (rev. 4, V VD58) `check-upstream`: what it asks GitLab, its default (rev. 6: off), and the
  warning when GitLab cannot be asked.
- (rev. 6) Section **"Remote reads"**: the §9.9 table in plain language (local only by
  default; what each switch reads and from which host; what is skipped without it) and a CI
  recipe (`PIN_TOOLKIT_API_INCLUDES: "true"` in the job when followed projects have no
  checkout there).
  (rev. 8) It also holds:
  - **Hosts** (§9.11): reads go only to the primary GitLab host and to hosts with
    `remote-reads = true` in the global `[hosts]`; the remedy line for "remote reads to <host>
    are not allowed"; in CI, name a global config (PD44) to allow another host. (rev. 8.1,
    review r8 L3) An entry with only `remote-reads = true` allows reads and nothing else: it
    does not make the host your own server (no projects API request for the own path, its
    components stay `third-party`); `token-env` or `registry` does.
  - **When a repository turns reads on** (§9.10), the residual risk in plain words (review M3,
    owner O-3), verbatim in substance: "A repository you clone can turn these reads on in its
    own `.pin-toolkit.toml`. With the default `[repo-remote-reads] mode = "allow"`, running
    pin-toolkit in it then contacts your GitLab hosts that allow remote reads, with the token
    you bound to them. The token never goes to a host it is not bound to, the reads go only to
    hosts you allowed, and text from followed files reaches only trusted registries; but those
    hosts learn that you ran the tool, when, from where, and which projects and files the
    repository names. To decide per repository, set `mode = "ask-once"` (asked once, the
    answer remembered) or `"ask"`; to refuse, `"deny"`. In CI the repository writes the job
    anyway, so this protects local runs."
  - (rev. 8.1, review r8 M2, L9, L7) Three more statements in that text: a folder without
    `.git` (an unpacked archive, a source download) below a `trusted-groups` folder counts as
    a repository for this, and its own `.pin-toolkit.toml` is gated like a clone's (changed
    2026-12-09, owner, M-G checkpoint H1: so is every `.pin-toolkit.toml` between the trusted
    folder and the folder the run starts in, whichever subfolder that is); with no
    GitLab host configured, the primary is `gitlab.com`, which is a shared SaaS host, so no remote read to it is made by default (rev. 8.3, PD69); with `[hosts."gitlab.com"]
    remote-reads = true` a repository can turn on reads to it, with your `GITLAB_TOKEN` when it is set, and
    `remote-read-paths = ["your-group/"]` limits them to your own projects (PD70, recommended); an answer covers the **checkout** (its canonical root
    and origin), not its content: checking out a merge-request or fork branch in an allowed
    checkout keeps the answer for the reads and hosts it covers, and each worktree or moved
    checkout is asked again and leaves its old entry behind (`state export` marks entries
    whose root no longer exists).
  - (rev. 8.3.1, review r83 L7, L8, H1) Three more statements: (a) only `gitlab.com` counts as
    shared; if your primary is another multi-tenant instance (gitlab.gnome.org,
    salsa.debian.org, framagit.org, …), the tool treats it like your own server, so set
    `remote-read-paths = ["your-group/"]` or `remote-reads = false` on its `[hosts]` entry;
    (b) `remote-read-paths` trusts whoever owns the listed namespace now: if a namespace is
    renamed and someone else registers its old name, GitLab drops the redirect and the paths
    point to their projects; (c) remote reads never follow a redirect, so a moved project is
    not read (`project moved`) until you write its new path.
  - The four modes, the prompt (stderr only; stdout and JSON never change because of it), the
    four answers, the non-interactive rule (no terminal or CI: not applied, with a warning
    naming an `allow` entry for this repository and, for this run and every project,
    `PIN_TOOLKIT_REPO_REMOTE_READS` and `--repo-remote-reads`), the state file (where,
    what it holds, that it is state and never config, how to revoke: delete the entry or the
    file; rev. 8.1: a remembered `never` holds in every mode, also under an env or CLI
    `allow`), the declarative `[repo-remote-reads] allow`/`deny` lists with a Home-Manager
    example (`programs.pin-toolkit.settings."repo-remote-reads"`) and that they win over the
    mode of the global file and the state file (rev. 8.1, review r8 L8: an env or CLI `deny`
    wins over `allow` entries, for a lockdown run).
  - (rev. 8, owner round 7 addition, PD60) **Keeping answers in your configuration**: the
    `config show` notice, `pin-toolkit state export` (TOML to append, or a Home-Manager module
    to import; `--format`, `--all`), then `pin-toolkit state prune` once the configuration
    holds them; both refuse in CI. A Home-Manager example of `[hosts]` with `registry` and
    `remote-reads` (typed keys of the module's `hosts`, PD61).
- (rev. 8, §11.2 step 2b) **"Trust settings"** gains `[hosts."<gitlab host>"] registry`: the
  offline own registry path on self-managed GitLab, global only, no public registry, not for a
  GitLab with a relative URL root (use `own-path-api`); one example with `remote-reads`.
- (rev. 7, review L8) In "Resolve anyway" and "Moved tags", the two regex conventions side by side:
  a `-match` (`[pin.resolve-anyway]`) is **anchored**, it must match the whole variable name
  (`TAG` does not match `IMAGE_TAG`); a `[moved-tags] rules` `match` is an **unanchored
  search** over the full reference (`docker.io/library/` matches anywhere; anchor it with
  `^`). One example of each.
- (rev. 7, PD52, PD55) Section **"Moved tags"** (M4b-3's, kept): the two classes, the three
  defaults (git exact: block; image exact: warn; floating: quiet), `rules`, `--accept-moved`,
  the layers (not the global file) and that `trust-gitlab-registry` does nothing in a local
  run on a self-managed host unless `own-path-api` is on.
- (rev. 6) Section **"Resolve anyway"** (V §5.9): the cases, the written form
  `…/app:$TAG@sha256:<d>`, what can still break (a run-time override of the
  variable keeps the old digest; an image built by the same pipeline is frozen at today's
  build) and the bundled-services example.
- Group configs: `trusted-groups` setup; **warning** next to `group-config-in-ci`: in CI a
  group folder can be shared with other jobs of the same runner; enable it only on runners
  whose build directories no other project uses. (rev. 5, review r4 L1) In CI it takes effect
  only with a global config named by `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG` whose
  `trusted-groups` lists the folder.
- The reader rule of V §5.6 verbatim, with the pull/push example of downstream pipelines.
- End-of-run summary: the classes table of §10.6 and `--no-summary`.
- Submodules (R2): they are projects; the `.ignore` hatch; a new file in a submodule makes it
  dirty.
- The defaults block (§7.3) covers every new key.

---

## 13. Test strategy

### 13.1 Layers

| Layer | Covers | Needs |
|---|---|---|
| Unit, `pin_core::policy` | precedence, matching, `kind_off`, `whose`, `Trust::ours`, entry parsing | nothing |
| Unit, `pin-toolkit` config | `[pin]` parsing and errors, group chain (trusted-groups, CI, M7), owner predicate (pure fn over uid pairs and file type), fold with group layers and list replacement, layer table §11.6, `--pin` parsing | nothing |
| Unit, `pin-toolkit` trust | derived own path steps 1–4 (§11.2) | fake GitLab, env map |
| Unit, `pin_core::oci::decide` | `version_check` steps 1–3 | fake registry (existing `Fakes`) |
| Unit, `pin-gitlab-ci` | component/include `version` table | fake GitLab |
| Unit, summary renderer | grouping, order, site cap, warnings inside | rows and diagnostics values |
| Integration `crates/pin-toolkit/tests/projects.rs` (new) | §5 scenarios | temp trees under `crates/pin-toolkit/.tmp`, empty `.git` dirs/files, `run_tuned` with `Fakes` |
| Integration `tests/group_config.rs` (new) | §6 | `HOME` set to the temp dir and `CI` unset/set in the run's env map; a global config with `trusted-groups` |
| Integration `tests/policy.rs` (new) | §8, §11 end-to-end | `Fakes` |
| Integration `tests/verbosity.rs` (new) | §10 incl. summary | `Fakes` |
| Integration `tests/help.rs` (new) | §12.1, §12.2 | the binary |
| (rev. 8) Unit, `pin-toolkit` gate | §9.10 widening fold, entry cover rules, decision order, prompt parser (answers, repeats, end of input) | nothing (pure) |
| (rev. 8) Integration `tests/remote_gate.rs` (new) | §9.10, §9.11 end-to-end: modes, prompt, hint, state file, CI | an injected `Terminal` (two `is_terminal` flags, a scripted stdin, a captured stderr) through `run_tuned`; `HOME`, `XDG_STATE_HOME` and `CI` in the env map; wiremock GitLab stubs per host; read-only directories made with permissions in `crates/pin-toolkit/.tmp` |
| (rev. 8, PD60) Unit, state export | the "in the configuration" predicate; the TOML and Nix renderers (golden text, sort order, escapes); entry validation (origin shape) | nothing (pure) |
| (rev. 8, PD60) Integration `tests/state_cmd.rs` (new) | `state export`, `state prune`, the `config show` notice, CI refusal, errors | the binary with `HOME`, `XDG_STATE_HOME`, `CI` and `PIN_TOOLKIT_GLOBAL_CONFIG` in its env; the store-prefix seam of PT-C27 for the default format; read-only directories as above |
| (rev. 8, PD61) Nix check `hm-module` (extended) | the module's typed `hosts` keys `registry` and `remote-reads` (M-C); free-form `"repo-remote-reads"` (rev. 8.3.1, review r83 M3: superseded; typed options, K D119, PD61, PT-C33), list concatenation, the exported module (M-R); (rev. 8.3) the typed `remote-read-paths` option (M-C, PT-C34 (m)) | `nix flake check`; the existing `settingsFail` negatives with positive controls and the `config show` grep |
| `tests/readme_defaults.rs` (new) | §7.3 and the trust notice block (§12.3) | README path from `CARGO_MANIFEST_DIR` |
| Nix check | §12.2 page in the package and the dist tarball | `nix flake check` |
| Snapshots (`fixture_snapshots.rs`, insta) | PG6: human stdout unchanged for one project | reviewed diffs: JSON gains `projects`, `warnings`, `reason_class`; stderr gains the summary |
| Existing tests | `config_layers`, `cli` (`config show` text), `exit_codes`, `walk_scope`, `debug` | updated where keys/texts change; each change named in its task |

`run_tuned` takes a `FnOnce` tune for `ResolverEnv`; that still works because `ResolverEnv`
stays per run (§5.9). Every integration test sets `CI` explicitly in its env map (the test
runner itself may run in CI).

### 13.2 Scenarios

| # | Setup | Expected | Check |
|---|---|---|---|
| PT-P1 | `G/` (no `.git`) with `a/.git/`, `a/.gitlab/ci/x.yml`, `b/.git/`, `b/.gitlab-ci.yml`; run in `G` | rows `a/.gitlab/ci/x.yml:1`, `b/.gitlab-ci.yml:1` | projects.rs `group_folder_matches_globs_per_repo` |
| PT-P2 | PT-P1 + `a/.pin-toolkit.toml` `ignore = ["alpine*"]` | no row for `a/…`, row for `b/…` | `repo_config_applies_only_to_its_repo` |
| PT-P3 | `a/vendor/c/.git` + `a/vendor/c/.gitlab-ci.yml`, `c/.pin-toolkit.toml` `[plugins.gitlab-ci] run = false` | no row for `a/vendor/c/…` (c's config), a's files pinned | `nested_repo_is_own_project` |
| PT-P4 | `b/.git` is a file `gitdir: …` | b is a project | `git_file_is_a_project` |
| PT-P5 | run in `G/a/sub` vs in `G` | `a`'s rows equal (modulo display prefix) | `same_rows_from_group_and_repo` (property) |
| PT-P6 | cwd in `a`, explicit `../b/.gitlab-ci.yml`, b's config `ignore = ["alpine*"]`, a's config none | no row (b's config applied) | `explicit_file_uses_its_project_config` |
| PT-P7 | `--repo-root` from `a/sub` with nested `c` | `c` pinned with c's config | `repo_root_discovers_nested` |
| PT-P8 | a has an unresolved ref, b clean | exit 1; b walk error → 2 | `exit_code_merges_projects` |
| PT-P9 | (rev. 3, L9) b's config invalid | a's rows printed, no b rows, stderr names `b/.pin-toolkit.toml` and the key, exit 2; a global config error stays fatal (stdout empty) | `project_config_error_skips_project` |
| PT-P10 | one-project run | human stdout byte-identical to before; no `project` lines | snapshots + `single_project_has_no_project_lines` |
| PT-P11 | (rev. 3) start `gitignore = true`, `c` has `[walk] gitignore = false` and an ignored CI file; run in `G` | c's ignored file not pinned; one `config` warning naming `c`; run inside `c` pins it | `nested_gitignore_warns` |
| PT-P12 | loose `G/x.gitlab-ci.yml`, `G/.pin-toolkit.toml`, `G` not in `trusted-groups` (rev. 4, L6: the untrusted variant; the trusted one is PT-G16) | pinned with G's file as `repo`; the file setting `trusted-registries` → project config error (repository schema) | `loose_project_uses_its_root_config` |
| PT-P13 | (policy Q2) `a/.ignore` holds `vendor/c`; `a/vendor/c/.git` | `c` not discovered, no rows for it | `ignore_line_hides_submodule` |
| PT-G1 | `G` in `trusted-groups`; `G/.pin-toolkit.toml` `[pin] style = "off"`; `a` overrides `[pin] style = "digest"` | a pinned, b `off` rows | group_config.rs `group_applies_repo_overrides` |
| PT-G2 | `H/G/a`, `H` in `trusted-groups`; `H/.pin-toolkit.toml` and `H/G/.pin-toolkit.toml` disagree | inner wins | `inner_group_wins` |
| PT-G3 | group dir outside HOME (also listed) | global config error for the entry; without the entry: ignored, `config.group-files = []` | `outside_home_ignored` |
| PT-G4 | owner ≠ euid; config file is a symlink | config error naming the file | unit `owner_check` (pure) |
| PT-G5 | `hosts` in group | error "…in a group config" | `group_rejects_global_only` |
| PT-G6 | `--no-config`; `--config F`; `PIN_TOOLKIT_CONFIG=F`; `--global-config G` (rev. 8.2); (rev. 8.3, PD68) `--no-config --global-config G` with G missing | no global, group or repo layer (O1); F and G not read; the missing G is no error; `config show` prints `# config.global-file = none  # --no-config` | `no_config_and_config_flag` |
| PT-G7 | `config show --origin` in `G/a` | `# group` labels, `config.group-files` | `config_show_group_origin` |
| PT-G8 | `Q/.git`, `Q/.pin-toolkit.toml`, submodule `Q/m/.git`; and (M7) `Q/sub/.pin-toolkit.toml` with nested `Q/sub/n/.git` | neither file is a group file for `m` or `n`; `G/.pin-toolkit.toml` above `Q` applies to both | `repo_dirs_are_not_groups` |
| PT-G9 | `G/.pin-toolkit.toml`, `G` not in `trusted-groups` | not applied; one `trust` warning naming the file and the global config | `untrusted_group_ignored` |
| PT-G10 | PT-G1 with `CI=true` | group file not applied; `group_dirs` empty; note at `-v`; `CI=false`, `CI=0` behave as unset | `ci_ignores_group_config` |
| PT-G11 | (rev. 5, review r4 L1) PT-G10 with a global config `F` named by `--global-config F` (it lists `G` in `trusted-groups`), and the opt-in as `group-config-in-ci = true` in `F`, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI=true`, `--group-config-in-ci` | group file applied in each variant; the opt-in without a named global config → not applied, one note naming `--global-config`; the key in a group file → error | `group_config_in_ci_opt_in` |
| PT-G12 | (M8) group `ignore = ["alpine*"]`; repo `ignore = []` → alpine pinned; repo `ignore = ["node*"]` → alpine pinned, node not; `--image-path` still adds | list replacement | `nearer_list_replaces` |
| PT-G13 | `trusted-groups = ["relative/x"]`, `["/etc"]` | global config error, exit 2, stdout empty | `trusted_groups_entry_rules` |
| PT-G14 | trusted group sets `trusted-registries = ["registry.example.com/team"]` and `trust-gitlab-registry = true`; sets `send-followed-text` / `trusted-groups` | first two applied (`config show` origin `group`); last two → error naming key and layer | `group_trust_keys` |
| PT-G15 | (rev. 4, PD44, review M4) `CI=true`, default global file sets `trusted-groups`, `[hosts]` and `send-followed-text = true` | not read: no group layer, no binding, `send-followed-text` off; one note at `-v` naming the file; `config show`: `config.global-file = none`. Variants: `--global-config F` and `PIN_TOOLKIT_GLOBAL_CONFIG=F` → F read (CLI wins over env); F missing → exit 2, stdout empty; outside CI `--global-config F` replaces the default path | group_config.rs `ci_ignores_global_config` |
| PT-G16 | (rev. 4, PD46, review L6) PT-P12 with `G` in `trusted-groups`; `G/.pin-toolkit.toml` sets `trusted-registries = ["registry.example.com/team"]` and `[pin] style = "off"`; repo `G/a` below | the loose files and `a` both get the file as a `group` layer (`config show --origin` `# group`); `trusted-registries` applied, no error; with `CI=true` and a named global listing `G` (no opt-in) the file is ignored for both (note); with `CI=true` and no named global, `G`'s own loose files read it as their repository layer (a trust key → config error, PT-P12) and `a` gets no group layer (note) (T38, §L L2, D523) | `loose_project_in_trusted_group` |
| PT-C1 | no `[pin]` | rows identical to today | snapshots |
| PT-C2 | `what = "gitlab-ci:include", style = "off"` | no include rows, includes not scanned | policy.rs `kind_off_by_rule` |
| PT-C3 | `[pin] update = true` | same rows as old `[update] enabled = true` | `pin_update_base` |
| PT-C4 | global `trusted-registries = ["registry.example.com"]`, rule `whose = "third-party", min-age-days = 7` | own image updated, docker.io candidate guarded | `whose_splits_update_policy` |
| PT-C5 | (rev. 3, Q1) group `whose = "third-party", style = "version"`; repo `[pin] style = "digest"` | third-party → digest (repo layer wins); repo `whose = "third-party", style = "off"` + repo `[pin] style = "digest"` → off (specificity inside the layer) | unit `closest_layer_then_specificity` |
| PT-C6 | `--update` vs repo `whose = "own", update = false` | own updated | unit `cli_beats_files` |
| PT-C7 | `--pin gitlab-ci:include=off` | no include rows | `pin_flag_off` |
| PT-C8 | (M-V) `version`: `node:20.11.1` → ok after one HEAD; `node:20` → skipped `no exact version for tag 20 (style = version)`; `alpine:3.20@sha256:…` → ok, digest kept | | unit + `version_style_images` |
| PT-C9 | (M-V) `version`: component `@1.2.0` ok no write; `@main` skipped | | gitlab-ci unit |
| PT-C10 | `[update]` in a repo file | exit 2, unknown field `update` (rev. 8.2: no pointer, P8.2-8) | `old_keys_are_unknown` |
| PT-C11 | `where = "input-default"` | error reserved | unit |
| PT-C12 | (rev. 3) derived own path: origin `gitlab.com/G/P` → `registry.gitlab.com/g/p` (no request); (rev. 6: every API case below runs with `own-path-api` on; the default is PT-C22) self-managed origin → API stub `container_registry_image_prefix`; `GITLAB_CI=true` + matching `CI_PROJECT_PATH`/`CI_SERVER_HOST` → `CI_REGISTRY_IMAGE`, no API call; mismatching path → API step; API 403 → no path + one `trust` warning. (rev. 4, H1, PD36) Repository `gitlab-hosts = ["evil.example.com"]`, origin `evil.example.com/a/p` → no request to `evil.example.com`, no path, one `trust` warning with the reason `evil.example.com is not the primary GitLab host or bound in the global [hosts]`; the same host bound in the global `[hosts]` → one API request, path set | | unit `derived_own_path` |
| PT-C13 | repo rule `whose = "third-party", style = "off"`; `alpine:3.20` | row `skipped (pinning off by pin.rules[0] in repo)`, `reason_class = off`, no request | `off_rule_row` |
| PT-C14 | `--no-variables` / `PIN_TOOLKIT_VARIABLES=false` | `config show` lists two `where` rules, origin `cli`/`env` (that use-site literals stay pinned is V S16) | unit + `config_show_no_variables` |
| PT-C15 | entry `registry.example.com/team`; locations `…/team/app` (ours), `…/teamx/app` (not), `registry.example.com:5000/team/app` (ours: entry has no port); entry `h:5000` vs `h/x` (not) | prefix and port rules | unit `trusted_prefix_matching` |
| PT-C16 | repo config `trusted-registries = ["evil.example.com"]` | that project: config error naming the key, no rows; other projects run; exit 2 | `repo_cannot_trust` |
| PT-C17 | `trust-gitlab-registry = true`, self-managed server with registry `registry.gitlab.example.com` → `registry.gitlab.example.com/other/x` ours; on `gitlab.com` → no effect + note | | unit `trust_gitlab_registry` |
| PT-C18 | `trusted-registries = ["docker.io"]` → error; `["docker.io/myorg"]` → ok. (rev. 4, PD47) `["index.docker.io"]`, `["registry-1.docker.io"]`, `["eu.gcr.io"]`, `["europe-docker.pkg.dev"]`, `["cgr.dev"]`, `["lscr.io"]` → error; `["index.docker.io/myorg"]` matches `docker.io/myorg/app`; `["myorg.azurecr.io"]` → ok; the same for `pin.own`; registry-credential lookups for `index.docker.io` unchanged (existing `creds` tests) | | unit `public_registry_needs_path` |
| PT-C19 | component on the self-managed primary server = `own`; on `gitlab.com` = `third-party`; `PIN_TOOLKIT_TRUSTED_REGISTRIES=a.example,b.example` and `--trusted-registry c.example` add to the file list. (rev. 5, review r4 L2) Origin `git.other.example/a/p` with repository `gitlab-hosts = ["git.other.example"]`: a component on that server is not ours (`third-party`, `trusted_destination` false); the host bound in the global `[hosts]` → ours | | unit `ours_gitlab_server_and_additions` |
| PT-C21 | (rev. 6, PD48) repo `[pin.resolve-anyway] other-readers-match = "^APP_VERSION$"`, group `other-readers = true`; repo `other-readers = false`; `different-artifacts-match = "(("`; the table in the global config; an unknown key `readers` | `Policy::anyway(OtherReaders, "APP_VERSION")` true, `…(…, "APP_VERSION_X")` and `…(…, "MY_APP_VERSION")` false (whole name); repo `false` beats group `true`; `"(("` → project config error naming `pin.resolve-anyway.different-artifacts-match`; global → error (`[pin]` is not global); unknown key → error; `config show` prints the ten lines with origins; no file → every case false | unit `resolve_anyway_keys` + `config_show_resolve_anyway` |
| PT-C22 | (rev. 6, PD49, PD50) no config: `config show` prints `api-includes`, `api-sources`, `api-downstream`, `check-upstream`, `own-path-api` as `false  # default`, in and outside CI. Each switch set to `true` in the global, a trusted group and the repository file, by env and by flag: effective `true` with that origin; env `false` beats a repository `true`; self-managed origin with `own-path-api` off → no projects API request (wiremock log empty), own path unknown, one `note` (`-v`), no warning; on → PT-C12's request | | unit `remote_switch_layers` + policy.rs `own_path_api_off_by_default` |
| PT-C20 | (rev. 4, PD45, review M3) repo `pin.own = ["registry.example.com/team"]`, rule `whose = "own", update = true`; `registry.example.com/team/app:1.0` | updated (`whose = own`); `Ctx::trusted_destination` false for it, so V's leak guard still skips a lookup there carrying followed text (V S52); `config show` `pin.own` with origin `repo`; `pin.own` in the global config → error (`[pin]` is not a global key); `pin.own = ["docker.io"]` → error (PD47) | policy.rs `pin_own_is_own_not_trusted` |
| PT-V1 | default level | stderr texts per §10.2 inventory | verbosity.rs `default_prints_warnings` |
| PT-V2 | `-q` | stdout rows only pinned/updated/unresolved + totals; stderr errors only, no summary | `quiet_filters` |
| PT-V3 | `-v` | `note: project …` lines | `verbose_notes` |
| PT-V4 | `--debug` | `debug: policy …` lines; stdout = default stdout | `debug_policy_lines` |
| PT-V5 | `--json` with a warning | `warnings[0].message`, `warnings[0].class`; stdout equal for `-q`, default, `-v`, `--debug`, `--no-summary` | `json_ignores_level` (property) |
| PT-V6 | any level, summary on/off | exit code equal to default level | property in `verbosity.rs` over all levels × switch × fixtures |
| PT-V7 | `-q -v` | exit 2 | `quiet_verbose_conflict` |
| PT-V8 | `PIN_TOOLKIT_VERBOSITY=debug` | exit 2 message | `verbosity_env_rejects_debug` |
| PT-V9 | rows of classes `trust`, `follow`, `shared`, `off` (≥ 4 sites in one class) and two warnings | summary block last on stderr, lines in class order, ≤ 3 sites + `… +n more`, `off` without sites, each warning printed once (inside the block) | unit `summary_groups_by_class` (renderer over constructed rows and diagnostics; V's classes arrive later) + E2E snapshot with `off`, `policy`, `error` rows |
| PT-V10 | `--no-summary`, `PIN_TOOLKIT_SUMMARY=false`, global `summary = false` | no block; warnings in their own place, once | `summary_switch` |
| PT-V11 | `--json` | every `skipped`/`unresolved` row has a `reason_class` from the closed set (rev. 7: ten classes, including `moved` for an `unresolved (tag moved: …)` row); no other key changes | `json_reason_class` (property over fixtures) |
| PT-V12 | `-v` → all sites; a run with only `pinned`/`ok` rows and no warning → no block | | `summary_verbose_and_empty` |
| PT-V13 | (rev. 6, *owner* A3, V VD68) diagnostics with three "not resolved" notes and one warning, rendered at each level and with `verbosity = "verbose"` in the global config | the notes print at `verbose`/`debug` only, sorted and deduped like any note, form `note: {file}:{line}: ${NAME} not resolved ({reason})`; `verbosity = "verbose"` equals `-v`; default and `quiet` stderr equal to the run without the notes; JSON equal at every level | verbosity.rs `variable_notes_at_verbose` (V S66 holds the end-to-end case) |
| PT-V14 | (rev. 7, PD53, review M4 a) a moved git exact tag at the default (block), the same with `--accept-moved`, a moved image exact tag at the default (warn) and with `image-exact = "block"` in the repository file, a failing Releases API list under `--update` with `min-age-days = 7` | block: `unresolved (tag moved: …)` with `reason_class` `moved`, a summary line `moved:` first with the hint to verify and re-run with `--accept-moved`, exit 1; accepted: `pinned`, no `reason_class`, one `warnings[]` entry with `class` `moved`, exit 0; image default: `pinned`, a `moved` warning; `block` in the repository file: as the git row; the failing list: `unresolved (releases: …)` with class `error`; JSON and exit code equal at every verbosity level | verbosity.rs `moved_tag_classes` (V S62 and M4b-3's `moved_tags.rs` hold the end-to-end cases) |
| PT-C23 | (rev. 7, PD52) repository file with `[release_age] releases = false` and `undated = "commit-date"`; the same keys under `[pin]` in the repository and group files and in the global file; `[moved-tags] git-exact = "warn"` in the group file, `image-exact = "quiet"` in the repository file, `PIN_TOOLKIT_MOVED_TAGS_FLOATING=block`; `[moved-tags]` in the global file; no config | the first: exit 2, unknown field `release_age` (rev. 8.2: no pointer; the `[pin]` keys named `release-age-releases` and `release-age-undated` are the replacement); `[pin]` keys accepted in repository and group files, effective with origins, in the global file an error (`[pin]` is not global); the `[moved-tags]` keys fold per key, nearest layer wins (`git-exact = warn` origin `group`, `image-exact = quiet` origin `repo`, `floating = block` origin `env`); global → error; no config: `config show` prints `release-age-releases = true`, `release-age-undated = unknown`, `moved-tags.git-exact = block`, `moved-tags.image-exact = warn`, `moved-tags.floating = quiet`, `moved-tags.rules = []`, all `# default`; the README defaults block equals it (`pin_core::keys` moved-tag defaults) | unit `moved_and_release_age_layers` + `old_release_age_keys_are_unknown` |
| PT-C24 | (rev. 8, PD59, *owner* O-2) global `[hosts."gitlab.example.com"] kind = "gitlab"`, `registry = "registry.example.com"`; origin `gitlab.example.com/Group/App`; `own-path-api` off; local run. Variants: `trust-gitlab-registry = true`; `registry = "docker.io"`, `"index.docker.io"`, `"r.example.com/x"`, `"https://r.example.com"`; the key on `[hosts."gitlab.com"]`; `[hosts]` with `registry` in a repository and in a group file; `CI=true` + `GITLAB_CI=true` with matching `CI_PROJECT_PATH`/`CI_SERVER_HOST`; `CI=true` without a named global config; (rev. 8.1, review r8 nits) the key on `[hosts."GitLab.com"]`; `registry` on a `kind = "helm-repo"` entry | derived path `registry.example.com/group/app`, no request (wiremock log empty), `-v` note `{from}` = `[hosts] registry`; `trust-gitlab-registry`: host `registry.example.com` added, no PD55 warning; the four values and the `gitlab.com` key: global config error, exit 2, stdout empty; repository/group: the `hosts` global-only error; CI with the job's values: step 2 (`CI_REGISTRY_IMAGE`) decides; CI without a named global config: key not read, path unknown; (rev. 8.1) `GitLab.com`: the `gitlab.com` error; `helm-repo`: the `only for kind = "gitlab"` error | unit `derived_own_path_registry_key` + `registry_key_rules` |
| PT-C25 | (rev. 8, PD58) primary `gitlab.example.com` (bound token), global `api-includes = true`; a project include on the primary and a component on `gitlab.com`, neither with a local copy. Variants: no `[hosts."gitlab.com"]`; `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true` (no `token-env`); `[hosts."gitlab.example.com"] remote-reads = false`; `own-path-api = true` with the origin host not allowed; repository `gitlab-hosts = ["evil.example.com"]` and an include on it; `remote-reads` in a repository file; (rev. 8.1, review r8 L3) origin `gitlab.gnome.org/a/p`, `[hosts."gitlab.gnome.org"] kind = "gitlab"`, `remote-reads = true` only, `own-path-api = true`, a component on that host; the same entry with `token-env`, and with `registry`; `remote-reads = true` on a `kind = "oci"` entry | Files API requests only to allowed hosts: first variant only the primary, the `gitlab.com` include `skipped (… (no local copy; remote reads to gitlab.com are not allowed))`, class `follow`, one `-v` note; second: an anonymous request to `gitlab.com` (no `PRIVATE-TOKEN`); third: no request to the primary; own path: no projects API request, note `remote reads to … are not allowed`; `evil.example.com`: never asked; repository key: the `hosts` global-only error; (rev. 8.1) `remote-reads` only: the Files API read to `gitlab.gnome.org` is made, no projects API request (reason `gitlab.gnome.org is not the primary GitLab host or bound in the global [hosts]`), the component `third-party`; with `token-env`: bound (step 3 asks, the component `own`); with `registry`: bound (step 2b, no request); `kind = "oci"`: global config error | policy.rs `remote_read_hosts` (wiremock logs per host) |
| PT-C26 | (rev. 8, PD56) repository file `[plugins.gitlab-ci] api-includes = true`, `own-path-api = true`; no other layer sets them. Variants: mode `allow` (default), `deny` (global), env `PIN_TOOLKIT_REPO_REMOTE_READS=deny` over global `allow`, `--repo-remote-reads allow` over env `deny`, env `maybe`; global `api-includes = true` as well; repository `false` under global `true`; `--api-includes`; `--config F` holding the repository's keys; a trusted group file holding them; `[repo-remote-reads]` in the repository file and in a group file; under `deny` a declarative `allow` entry for the project; under `allow` a `deny` entry; both entries; an entry with a relative `root`; (rev. 8.1, review r8 M2) `G` in `trusted-groups`, `G/x/` without `.git` holding `.gitlab-ci.yml` and a `.pin-toolkit.toml` with `api-includes = true`, run in `G/x` under `deny` and under `ask-once` (interactive), and a repository `G/x/r/` below it; (L8) `PIN_TOOLKIT_REPO_REMOTE_READS=deny` and `--repo-remote-reads deny`, each with an `allow` entry for the project; (L5) `own-path-api` widened while the global `[hosts]` entry of the origin host has `registry` (step 2b); (L4) the pure fold, which takes the switch list as a parameter, called with `REMOTE_READ_SWITCHES` plus a test-only switch; (T38, D608; residual (b)) an empty `G/x/.git` below a trusted `G` with `G/x/.pin-toolkit.toml` holding `api-includes = true` and no listing of `G/x`, run in `G/x/sub`: the file is not read (the chain ends at `G/x`), so no switch from it and no request | `allow`: both applied, one `-v` note naming `{W}` and `{H}`; `deny`: no API request, rows `skipped (… api-includes = false)` class `follow`, one `trust` warning naming both switches and the global path; precedence CLI > env > global; `maybe`: exit 2; global `true`, `--api-includes`, `--config F`, trusted group: not gated (no gate line under `deny`, reads made); repository `false`: off, no gate line; the key in a repository/group file: project config error naming the key and layer; `allow` entry under `deny`: applied, note `allowed in {path}`; `deny` entry under `allow`: not applied, note `denied in {path}`; both: not applied; relative `root`: global config error, exit 2; (rev. 8.1) loose `G/x` under `deny`: not applied, the `deny` warning naming `G/x/.pin-toolkit.toml`; under `ask-once`: the prompt says `(…, no origin)` and `a` writes `origin = ""`; `G/x/r`: the file is gated for `r` too (changed 2026-12-09, owner, T35a: a `deny` line for project `r`, not applied; with `G/x` listed as well: not gated); env/CLI `deny` with the `allow` entry: not applied, the env/CLI warning naming its source; step 2b: W = {`api-includes`}, neither the line nor the prompt names `own-path-api`, no projects API request; the test-only switch: gated like the others | unit `repo_gate_widening` (pure fold) + `tests/remote_gate.rs` `gate_modes` |
| PT-C27 | (rev. 8, PD56, PD57) PT-C26's repository, mode `ask-once`, an injected terminal (`is_terminal` for stdin and stderr, scripted stdin), state directory in the temp `HOME`. Answers `y`, `a`, `n`, `v`, `x x x`, end of input; mode `ask` with `y`, with `a` and with a state entry `always` present; the global config a symbolic link into a fake `/nix/store`; stdin not a terminal; stderr not a terminal; `CI=true`; each with and without `--json` and with `-q` | prompt on stderr: repository, origin and root, both switch lines, `gitlab.example.com (with your token)`, the four-answer line; `y`: applied, no file written; `a`: applied, state entry `always` written (mode 0600, no temp file left), hint naming the global path; symlink variant: the Home-Manager hint (rev. 8.1, L2: the module form, as `state export --format nix`); `n`: not applied, note `declined at the prompt`; `v`: entry `never`, deny hint; `x x x`: the last line three times more, then no; end of input: no; `ask`: `[y/N]`, `a` repeats the line, the `always` entry does not decide (the prompt appears; rev. 8: the state file was not read); not interactive (each variant): no prompt, one `trust` warning naming an `allow` entry, `PIN_TOOLKIT_REPO_REMOTE_READS` and `--repo-remote-reads`; stdout (human and JSON) of each answer equals the run with mode `allow` (`y`, `a`) or `deny` (`n`, `v`) except the `deny` warning in `warnings[]` | remote_gate.rs `prompt_answers`, `prompt_never_on_stdout` |
| PT-C28 | (rev. 8, PD57) mode `ask-once`, interactive; state entries: `always` with `reads = ["api-includes"]`, `hosts = ["gitlab.example.com"]`; then the repository adds `own-path-api`; then drops it; `never`; an entry for another `root` (moved checkout) and for another `origin`; `XDG_STATE_HOME` relative; the file unparsable; its directory read-only; the file a symbolic link; another owner (pure predicate); `CI=true`; a declarative `deny` entry in the global config next to a state `always`; (rev. 8.1, review r8 M1) a `never` entry under mode `allow` (default), `PIN_TOOLKIT_REPO_REMOTE_READS=allow`, `--repo-remote-reads allow`, `ask` and global `deny`; an `always` entry under `ask` and under global `deny`; a `never` next to a declarative `allow` entry; an unparsable file in a run that widens nothing | `always`: no prompt, applied, note naming the file; grown request: prompt, `a` replaces the entry with both switches; shrunk request: no prompt; `never`: no prompt, not applied, note naming the file, also after the repository adds a switch; other `root`/`origin`: prompt; relative `XDG_STATE_HOME`: `~/.local/state/pin-toolkit/remote-reads.toml` used; unparsable: one `config` warning, prompt, `a` applies this run and the file's bytes are unchanged; read-only: `could not remember` warning, applied, the next run asks again; symlink or foreign owner: ignored with a warning; CI: no prompt, the file neither read nor written (bytes and mtime unchanged); declarative `deny` beats the state entry; `config show` prints `state.remote-reads-file` with `# default`, `# env` (`XDG_STATE_HOME`) and `none  # not read in CI`; (rev. 8.1) `never` in each mode: no prompt, not applied, the note `denied in {state path}` (no `deny` warning: step 4 comes first); `always` under `ask`: the prompt, under global `deny`: the `deny` warning; `never` with the `allow` entry: applied, `allowed in {global path}`; no widening: the file is not opened (a planted unparsable file gives no warning) | remote_gate.rs `state_file_*` + unit `entry_covers` (pure) |
| PT-C29 | (rev. 8, PD60, *owner* round 7 addition) state file with `always` A (`api-includes`, `own-path-api`; `gitlab.example.com`), `never` B, `always` C; the global config holds an `allow` entry covering C. Variants: `--format toml`; `--format nix`; no `--format` with the global config a link into the fake store, and a plain file; `--all`; entries given in another order in the file; a `root` holding `"`, `\`, `${` and non-ASCII; no state file; every entry in the configuration; `CI=true`; an unparsable file; a hand-edited entry with `origin = "https://u:tok@gitlab.example.com/g/a"`; (rev. 8.1, review r8 L7 and nit) an entry whose `root` does not exist; no global config file | stdout = A then B (C omitted; `--all`: A, B, C), byte-equal to the golden TOML and Nix texts of §9.10 and the same for any order in the file; default: `nix` for the link, `toml` for the file; the TOML output appended to the global config: `config show` exit 0, no notice; the escapes parse back to the same `root`; no file / all in config: stdout empty, the stderr line, exit 0; CI, unparsable, bad origin: exit 2, stdout empty, the error names the path and reason; the state file and the global config unchanged (bytes, mtime) in every variant; (rev. 8.1) the missing root: `# root no longer exists` before that entry in both formats, which parse back to the same entries; no global config: `--format` defaults to `toml` | state_cmd.rs `export_*` + unit `render_round_trip` |
| PT-C30 | (rev. 8, PD60) PT-C29's state; the global config holds C's `allow` and a `deny` for B with `reads = ["api-includes"]`. Variants: the configuration also holds A with `reads = ["api-includes", "own-path-api", "api-sources"]`; an empty configuration; the state directory read-only; `CI=true` | `removed always: gitlab.example.com/… at /…` for C only, `1 of 3 remembered answers removed; 2 remain in {path}`; B stays (a narrower `deny` does not cover `never`); with A covered: A and C removed; all removed: the file is gone; empty configuration: `0 of 3 …`, the file not rewritten (bytes, mtime); read-only: exit 2, file unchanged; CI: exit 2; the global config never written | state_cmd.rs `prune_*` |
| PT-C31 | (rev. 8, PD60) `config show` with PT-C30's state and configuration; then with one entry not in it; with none; `CI=true`; `HOME=/homeless-shelter` (no such directory, as in the Home-Manager build check). The hint after `a` and after `v` (PT-C27's terminal), and with the global config a link into the fake store | `# 2 remembered answers are not in your configuration; run pin-toolkit state export` on stdout right after the `state.remote-reads-file` line; then `# 1 remembered answer is not …`; none: no line; CI: `none  # not read in CI`, no line; missing home: no line, exit 0; the hint's block equals `state export`'s text for that entry (TOML, or, rev. 8.1, L2, the Nix module for the link) and ends with the `state export` line | state_cmd.rs `config_show_notice`, remote_gate.rs `prompt_hint_matches_export` |
| PT-C32 | (rev. 8, PD61) Home-Manager module. M-C: `hosts."gitlab.example.com" = { kind = "gitlab"; registry = "registry.example.com:5050"; remote-reads = true; }` (no `token-env`); `registry = "https://r.example.com"`, `"r.example.com/x"`, `"u:p@r.example.com"`; `remote-reads = "yes"`; `registry = "docker.io"`. M-R: `settings."repo-remote-reads" = { mode = "ask-once"; allow = [ … ]; }`; `allow` lists in two modules; PT-C29's Nix output imported as a module; `reads = [ "api-include" ]`; `root = "/home/u/no-such-dir"`; (rev. 8.1, review r8 L1) `registry = "[::1]:5000"` | the host evaluates and `config show` prints `hosts.gitlab.example.com.registry = registry.example.com:5050` and `…remote-reads = true`; the three malformed `registry` values and the string `remote-reads` fail evaluation (each with a positive control); `docker.io` evaluates and fails the build (`config show`: PUBLIC_REGISTRIES); the free-form table evaluates and validates; both modules' entries are in `config.toml`; the exported module validates; the typo fails the build; the missing directory validates; (rev. 8.1) `[::1]:5000` evaluates (the rev. 8 pattern, with `\\]`, is an invalid regular expression in Nix and aborted evaluation for every non-null `registry`) | checks.nix `hm-module` |
| PT-C33 | (rev. 8.3, report item 11 ★, PD61) M-R's typed `repo-remote-reads` option (supersedes the free-form M-R part of PT-C32): `settings.repo-remote-reads = { mode = "ask-once"; allow = [ { root = "/home/u/projects/a"; origin = null; reads = [ "api-includes" ]; hosts = [ "gitlab.example.com" ]; } ]; }`; a `reads` entry `"api-include"`; a `mode` of `"ask"` in two modules | the valid one evaluates and the exported `state export --format nix` module imports; a `reads` typo fails evaluation; two modules' `allow` lists concatenate | `hm-module` (rev. 8.3) |
| PT-C34 | (rev. 8.3, PD69, PD70, *owner* round 8) fixtures as PT-C25 with global `api-includes = true` and a project include `acme/ci-lib` and a component `other/tools` on the primary. (a) primary `gitlab.com` (no `CI_SERVER_HOST`, no `GITLAB_URI`), no `[hosts]` entry; (b) as (a) with `[hosts."gitlab.com"] kind = "gitlab"`, `remote-reads = true`; (c) as (b) with `remote-read-paths = ["acme/"]`; (d) primary `tenant.gitlab-dedicated.com` (via `GITLAB_URI`), no entry; (e) as (d) with `remote-read-paths = ["acme/"]`; (f) as (a) in a CI job (`CI=true`, `CI_SERVER_HOST=gitlab.com`), no named global config; (g) `remote-read-paths = ["acme"]` and an include of `acme-evil/x`; (h) `remote-read-paths = ["ACME/"]`; (i) `remote-read-paths = []`, `"../x"`, `"https://gitlab.com/acme"`, and `remote-reads = false` with paths; (j) `remote-read-paths` in a repository file, and on a `kind = "oci"` entry; (k) (rev. 8.3.1, review r83 H1, PD71) as (c), the Files API stub for `acme/ci-lib` answering `301` with `Location: /api/v4/projects/123/repository/files/…` (same origin, as GitLab does for a transferred project); the same 301 under (b) (no path list); a `301` from the projects API under `own-path-api = true`; a `301` for a branch-like include under `check-upstream = true` with a local copy; and, as the control, a `301` same-origin answer to the ref resolution of a pinned `component:` reference (a core lookup); (l) (rev. 8.3.1, review r83 M2) under (c) and under (b): includes `acme/../evil/x`, `acme/./x`, `acme//x`, `acme/%2E%2E/evil/x`, `acme/%2Fevil`; a global `sources` URL `https://gitlab.com/acme/../evil/x`; (m) (rev. 8.3.1, review r83 L4, L5) `config show` for (c) without `remote-reads`; the Home-Manager option with `[ ]`, `[ "." ]`, `[ "acme/../x" ]` and, as the positive control, `[ "acme/" ".config/x" ]` | (a): no request; a `verbose` note `include acme/ci-lib is not read (no local copy; remote reads to gitlab.com are not allowed)`, class `follow`, no warning; (b): requests for both includes to `gitlab.com`, anonymous; (c): a request for `acme/ci-lib` only, a `verbose` note `…remote reads to gitlab.com are not allowed for other/tools` for the component; (d): requests for both (dedicated keeps the default); (e): as (c) on the tenant host; (f): no request, the note of (a) (a named global config with the entry allows it); (g): no request for `acme-evil/x` (the note names the path); (h): as (c) (case-insensitive); (i): each exit 2 naming the key, never the value; (j): exit 2 (repository file: personal key; `oci`: kind error); (k): exactly one request per read in the wiremock log (the 301 is not followed, no request to `/projects/123/…`), the note `include acme/ci-lib is not read (no local copy; project moved)` (own path: `own registry path unknown (project moved)`; `check-upstream`: the local copy is read, the note names `project moved`), class `follow`, no warning; the control: the redirect is followed (D71) and the component is pinned; (l): no request for any of them (the wiremock log holds no `evil` path and no request built from a normalised path), each note `… (invalid project path)`, class `follow`; the `sources` URL: a global config error naming the key and layer, never the value (V VD74), exit 2; (m): `hosts.gitlab.com.remote-reads = true  # global (remote-read-paths)`; the three bad values fail evaluation, the control evaluates | `remote_read_hosts_shared` (unit + integration `tests/remote_gate.rs`, wiremock; `config show` lists `hosts.gitlab.com.remote-read-paths`) |
| PT-H1 | `pin-toolkit --help` | ends with `cli::SECURITY_NOTICE` | help.rs `help_has_trust_notice` |
| PT-H2 | `pin-toolkit man` with an invalid repo config and no network | exit 0; roff with `.TH`, the OPTIONS section and the notice's first line | `man_page_renders_offline` |
| PT-H3 | Nix package and dist tarball | contain `share/man/man1/pin-toolkit.1` holding the notice's first line | `nix/checks.nix` `man-page` |
| PT-H4 | README | block between `trust-notice` markers = `cli::SECURITY_NOTICE` | readme_defaults.rs `readme_trust_notice` |
| PT-D1 | README defaults block | equals `config show` with no config, including the trust and summary keys | readme_defaults.rs |

### 13.3 Properties

- ∀ walked file `f`: `project(f)` = innermost ancestor with `.git`; glob input = `rel(f)`.
  Checked by a unit test over generated trees (depth ≤ 3, random `.git` placement).
- ∀ generated tree and `trusted-groups`: every group dir `D` satisfies §6.1 1–4 and 6, i.e.
  no ancestor of `D` up to `$HOME` has `.git`, and `D` is below an entry.
- `decide` = brute force: for every subject in the finite domain (plugins × kinds × 3 `where` ×
  2 `whose`) and a generated rule set, the optimised `decide` equals "for each setting, the
  matching rule with the maximal key `(layer, n, k, index)` that sets it, else base".
- (rev. 4, PD45) ∀ location `l`: `Ctx::trusted_destination(l) ⇒ Policy::whose(l) = Own`,
  and `Policy::whose(l) = Own ⇔ Ctx::trusted_destination(l) ∨ pin.own matches l` (rev. 3:
  one predicate, `Own ⇔ trusted`). Generated entries and locations.
- (rev. 4, PD47) ∀ entry `e` of `trusted-registries`/`pin.own`: the host matched and checked is
  `canonical_host(host(e))`, the function registry credentials use (one definition).
- ∀ level ∈ {quiet, default, verbose, debug} × summary ∈ {on, off}: exit code and JSON stdout
  equal those of `default` with the summary on.
- ∀ run: every warning appears exactly once on stderr (summary on or off).
- (rev. 6) ∀ run with no config file, no remote-read env and no flag: no request to a GitLab
  API endpoint other than the core lookups (registry digests and tags, ref resolution of a
  pinned include or component and, rev. 7, PD54, the Releases API list of the M4b-3
  moved-tag guard, made only under `--update` with `min-age-days > 0` to the host and with the
  credentials of the tag list); checked over every V fixture's wiremock log in its default
  variant (V §10). A second check: no request to the releases endpoint in a run without
  `--update` or with `min-age-days = 0`.
- (rev. 6) ∀ name `n` and regex `r`: `Policy::anyway(case, n)` with `-match = r` ⇔
  `^(?:r)$` matches `n` (generated names and patterns).
- PG1 property: rows of project `a` from `G` = rows from `G/a` with `--repo-root`, after
  removing the `a/` display prefix (no group file, no nested `walk.gitignore` difference).
- (rev. 8, PD56) ∀ assignment of each switch over the layers (default, global, group, repo,
  env, cli; `None`/`false`/`true`): the switch is gated ⇔ v(K) ∧ ¬v₋(K) (brute force over the
  finite domain). (rev. 8.1, review r8 L4, M2) K ranges over `REMOTE_READ_SWITCHES`, the list
  the gate reads, not a list of its own; the repository layer is either a repository file or
  a loose project's root file inside a trusted folder (for the loose project's own files).
- (rev. 8.1, review r8 M1, L8) ∀ mode ∈ {allow, ask, ask-once, deny} × its source ∈ {global,
  env, CLI} × generated declarative entries × generated state entries, outside CI: a request
  covered by a remembered `never` and by no `allow` entry is not applied; a request under an
  env or CLI `deny` is not applied whatever the entries and the state say; an `always`
  decides only under `ask-once`; a `deny` entry always wins (brute force over the pure
  decision function of §9.10).
- (rev. 8, PD57) ∀ generated (W, H) and entries: an `allow`/`always` entry covers ⇔
  W ⊆ `reads` ∧ H ⊆ `hosts`; so ∀ request r covered by e and ∀ switch or host x ∉ e: r + x is
  not covered (a grown request is asked again).
- (rev. 8, PD56) ∀ answer ∈ {y, a, n, v} × mode ∈ {ask, ask-once} × `--json` on/off: stdout and
  exit code equal those of mode `allow` (y, a) or `deny` (n, v), except the `deny` warning in
  JSON `warnings`; no byte of the prompt or hint is on stdout.
- (rev. 8, PD58) ∀ V fixture run with every remote-read switch on: every request of a remote
  read in the wiremock logs goes to an allowed host (§9.11); core lookups are exempt (§9.9).
- (rev. 8, PD57) ∀ run with `CI` set: the state file is neither opened nor written (a fixture
  file's bytes and mtime are unchanged). (rev. 8, PD60) The same for `config show`, and
  `state export`/`state prune` exit 2 without opening it.
- (rev. 8, PD60) ∀ generated state entries S (strings with quotes, backslashes, `${`, newlines,
  non-ASCII; M-R, D251: S holds only entries that `parse_remembered` accepts, so a control or invisible character, a newline included, is not drawn) and declarative entries C: parsing `state export --format toml` and `--format
  nix` of (S, C) gives {e ∈ S | e not in C} as entries, the same bytes for every order of S
  and C; after appending the TOML output to the configuration the notice count is 0 and
  `state prune` removes exactly the exported entries; ∀ e ∈ S not in C: `state prune` keeps
  e; ∀ run of a `state` command: the global config's bytes and mtime are unchanged.

### 13.4 Planted violations

| Check | Plant | Must fail | Seen red |
|---|---|---|---|
| PT-P1 | match globs against path relative to the walk base (today) | `group_folder_matches_globs_per_repo` | [ ] |
| PT-P3 | assign files to the outermost root | `nested_repo_is_own_project` | [ ] |
| PT-P9 | make a project config error fatal | `project_config_error_skips_project` | [ ] |
| PT-G3 | drop the `$HOME` condition | `outside_home_ignored` | [ ] |
| PT-G4 | return `true` from the owner predicate; follow symlinks | `owner_check` | [ ] |
| PT-G8 | test only `D` itself for `.git` (not its ancestors) | `repo_dirs_are_not_groups` | [ ] |
| PT-G9 | drop the `trusted-groups` condition | `untrusted_group_ignored` | [ ] |
| PT-G10 | drop the CI condition | `ci_ignores_group_config` | [ ] |
| PT-G12 | concatenate `ignore` across file layers | `nearer_list_replaces` | [ ] |
| PT-C5 | sort by specificity before layer | `closest_layer_then_specificity` | [ ] |
| PT-C6 | rank env/cli below repo | `cli_beats_files` | [ ] |
| PT-C8 | strip the digest in step 1 | `version_style_images` | [ ] |
| PT-C12 | accept `CI_REGISTRY_IMAGE` without the `CI_PROJECT_PATH` check | `derived_own_path` | [ ] |
| PT-C15 | match prefixes by string, not by `/` segment | `trusted_prefix_matching` | [ ] |
| PT-C16 | accept `trusted-registries` in a repository config | `repo_cannot_trust` (and V's planted violation) | [ ] |
| PT-C18 | accept host-only public entries | `public_registry_needs_path` | [ ] |
| PT-C18 (rev. 4) | skip `canonical_host` on entries (accept `index.docker.io`) | `public_registry_needs_path` | [ ] |
| PT-C19 (rev. 5) | set `Trust.gitlab_server` from the §6.5 server without the primary/global-`[hosts]` test | `ours_gitlab_server_and_additions` | [ ] |
| PT-C12 (rev. 4) | let a host added only by repository `gitlab-hosts` reach step 3 | `derived_own_path` (stub receives a request) | [ ] |
| PT-C20 | count `pin.own` as a trusted destination | `pin_own_is_own_not_trusted`, V S52 | [ ] |
| PT-G15 | read the default global file in CI | `ci_ignores_global_config` | [ ] |
| PT-G16 | read a trusted loose root's file as the repository layer | `loose_project_in_trusted_group` (trust key error) | [ ] |
| PT-V5 | add a note to JSON at `-v` | `json_ignores_level` | [ ] |
| PT-V6 | make warnings exit 1 | exit-code property | [ ] |
| PT-V9 | print warnings before the block too | `summary_groups_by_class` / once-property | [ ] |
| PT-V2 | print the summary at `quiet` | `quiet_filters` | [ ] |
| PT-H4 | change one word of `SECURITY_NOTICE` only | `readme_trust_notice` | [ ] |
| PT-D1 | change `CONCURRENCY` to 5 | `readme_defaults` | [ ] |
| brute force | drop `k` from the key | `decide` property | [ ] |
| own property (rev. 4) | `whose` = `trusted_destination` only (ignore `pin.own`) | own/trusted property | [ ] |
| PT-C21 (rev. 6) | compile the `-match` regex unanchored | `resolve_anyway_keys` (`MY_APP_VERSION` matches) | [ ] |
| PT-C21 (rev. 6) | accept `[pin.resolve-anyway]` in the global config | `resolve_anyway_keys` | [ ] |
| PT-C22 (rev. 6) | default `own-path-api = true` | `own_path_api_off_by_default` (stub receives a request) and the no-request property | [ ] |
| PT-C22 (rev. 6) | keep `ByCi` for `check-upstream` (on outside CI) | `remote_switch_layers` (`config show` prints `true` outside CI) | [x] |
| PT-V13 (rev. 6) | print the "not resolved" notes at `default` | `variable_notes_at_verbose` (default stderr differs) | [ ] |
| PT-V14 (rev. 7) | give an `unresolved (tag moved: …)` row no `reason_class` | `moved_tag_classes`, `json_reason_class` | [ ] |
| PT-V14 (rev. 7) | class a warn-level move `other` | `moved_tag_classes` | [ ] |
| PT-C23 (rev. 7, rev. 8.2) | accept `[moved-tags]` in the global config | `moved_and_release_age_layers` | [ ] |
| PT-C23 (rev. 7, rev. 8.2) | `[release_age] releases`/`undated` are unknown keys with no pointer (P8.2-8) | `old_release_age_keys_are_unknown` | [ ] |
| PT-C24 (rev. 8) | skip `canonical_host` on `registry` (accept `index.docker.io`) | `registry_key_rules` | [ ] |
| PT-C24 (rev. 8) | try step 2b before step 2 | `derived_own_path_registry_key` (CI variant takes the key) | [ ] |
| PT-C24 (rev. 8.1) | compare the `gitlab.com` key without lowercasing | `registry_key_rules` (`GitLab.com` accepted) | [ ] |
| PT-C25 (rev. 8) | allow every resolve-set host for remote reads | `remote_read_hosts` (the `gitlab.com` stub receives a request) and the allowed-host property | [ ] |
| PT-C25 (rev. 8) | send the primary's token with an allowed host's anonymous read | `remote_read_hosts` (`PRIVATE-TOKEN` seen on `gitlab.com`) | [ ] |
| PT-C25 (rev. 8.1) | count a `remote-reads`-only `[hosts]` entry as bound | `remote_read_hosts` (the projects stub of `gitlab.gnome.org` receives a request) | [ ] |
| PT-C26 (rev. 8) | apply the repository's `true` under `deny` (no gate) | `gate_modes` (stub receives a request) | [ ] |
| PT-C26 (rev. 8) | gate on v(K) alone (also a global `true`) | `repo_gate_widening` and the gating property | [ ] |
| PT-C26 (rev. 8) | accept `[repo-remote-reads]` in a repository file | `gate_modes` | [ ] |
| PT-C26 (rev. 8) | let the mode win over a declarative entry | `gate_modes` (`allow` entry under `deny`) | [ ] |
| PT-C26 (rev. 8.1) | treat a trusted loose root file as a group layer for the gate too | `gate_modes` (loose `G/x` under `deny`: the stub receives a request) | [ ] |
| PT-C26 (rev. 8.1) | let an `allow` entry win over an env or CLI `deny` | `gate_modes` (env `deny` variant) and the decision property | [ ] |
| PT-C26 (rev. 8.1) | fold over a literal list of the five switches instead of the parameter | `repo_gate_widening` (the test-only switch is not gated) and the gating property | [ ] |
| PT-C26 (rev. 8.1) | keep `own-path-api` in W when step 2b gives the path | `gate_modes` (the line names `own-path-api`) | [ ] |
| PT-C27 (rev. 8) | write the prompt to stdout | `prompt_never_on_stdout` and the stdout property | [ ] |
| PT-C27 (rev. 8) | treat "stdin is a terminal" alone as interactive | `prompt_answers` (stderr-not-a-terminal variant prompts) | [ ] |
| PT-C27 (rev. 8; rev. 8.1: the file is now read under `ask`, for `never`) | let a remembered `always` decide under `ask` | `prompt_answers` (no prompt with an `always` entry) | [ ] |
| PT-C28 (rev. 8) | match an `always` entry on identity alone | `state_file_growth` and the cover property | [ ] |
| PT-C28 (rev. 8) | read the state file in CI | `state_file_ci` and the CI property | [ ] |
| PT-C28 (rev. 8) | overwrite an unparsable state file | `state_file_unparsable` (bytes changed) | [ ] |
| PT-C28 (rev. 8) | write the state file in place (no temp file and rename) | `state_file_atomic` (a fault injected between write and close leaves a truncated file) | [ ] |
| PT-C28 (rev. 8.1) | read the state file only under `ask-once` (rev. 8's rule) | `state_file_never_modes` (`never` with env `allow`: the stub receives a request) and the decision property | [ ] |
| PT-C29 (rev. 8) | print the entries already in the configuration by default | `export_default` (C printed) | [ ] |
| PT-C29 (rev. 8) | keep the file's (or a hash map's) order | `export_order` (permuted file gives other bytes) and the order property | [ ] |
| PT-C29 (rev. 8) | skip the Nix `${` escape | `render_round_trip` (a `${` root does not parse back) | [ ] |
| PT-C29 (rev. 8) | print an origin with `@` | `export_bad_origin` (exit 0, the token on stdout) | [ ] |
| PT-C29 (rev. 8.1) | omit the stale-root comment | `export_stale_root` | [ ] |
| PT-C30 (rev. 8) | match on identity alone when pruning | `prune_narrow_deny` (B removed) and the keep property | [ ] |
| PT-C30 (rev. 8) | prune in CI | `prune_ci` (exit 0, file changed) | [ ] |
| PT-C31 (rev. 8) | count every state entry in the notice | `config_show_notice` (`3 remembered answers`) | [ ] |
| PT-C31 (rev. 8) | build the hint with its own formatter | `prompt_hint_matches_export` (the inline rev. 8 form differs) | [ ] |
| PT-C31 (rev. 8.1) | print rev. 8's one-line Nix fragment as the hint | `prompt_hint_matches_export` (differs from the module) | [ ] |
| PT-C34 (rev. 8.3) | keep the primary allowed on `gitlab.com` by default | `remote_read_hosts_shared` ((a) shows a request) | [ ] |
| PT-C34 (rev. 8.3) | treat `gitlab-dedicated.com` hosts as shared | `remote_read_hosts_shared` ((d) shows no request) | [ ] |
| PT-C34 (rev. 8.3) | match path prefixes as plain string prefixes | `remote_read_hosts_shared` ((g): `acme-evil/x` is read) | [ ] |
| PT-C34 (rev. 8.3) | compare paths case-sensitively | `remote_read_hosts_shared` ((h) reads nothing) | [ ] |
| PT-C34 (rev. 8.3.1) | follow the redirect (D71's same-origin policy) for a remote read | `remote_read_hosts_shared` ((k): a second request to `/projects/123/…`, `evil/lib`'s file read) | [ ] |
| PT-C34 (rev. 8.3.1) | match the path as written but send the URL crate's normalised path (or match the normalised one) | `remote_read_hosts_shared` ((l): a request for `evil/x`) | [ ] |
| PT-C34 (rev. 8.3.1) | turn redirects off for the core lookups too | `remote_read_hosts_shared` ((k) control: the component is not pinned) | [ ] |
| PT-C33 (rev. 8.3) | keep the free-form `settings."repo-remote-reads"` (PD61 before rev. 8.3) | `hm-module` (a typo in `reads` evaluates) | [ ] |
| PT-C32 (rev. 8) | leave the module's host submodule without `registry` and `remote-reads` | `hm-module` (the positive case fails evaluation) | [ ] |
| PT-C32 (rev. 8) | type `registry` as plain `str` | `hm-module` (`https://r.example.com` evaluates) | [ ] |
| PT-C32 (rev. 8.1) | keep rev. 8's pattern with `\\]` | `hm-module` (every positive `registry` case fails evaluation) | [ ] |

### 13.5 Coverage gap

- Real submodules and worktrees created by `git` (tests fake `.git` dirs/files): run by hand
  once in a real group folder (`~/projects` with worktrees, listed in `trusted-groups`) and
  compare with per-repo runs.
- The owner check against a file really owned by another user needs root; the pure predicate is
  tested, the `metadata` call is not.
- The derived own path against a real self-managed GitLab and inside a real GitLab CI job
  (`CI_REGISTRY_IMAGE`): one manual run each; the API field name is from GitLab's docs.
- `version` against Docker Hub (rate limits): one `live.rs` case behind the existing live gate.
- `man pin-toolkit` rendering in a real pager: by hand once.
- (rev. 4) `--global-config` and the CI rule of PD44 on a real shared runner; the extended
  `PUBLIC_REGISTRIES` against the registries users actually name (the list is a typo guard,
  R15): by hand once per release.
- (rev. 8) The prompt in a real terminal (tests inject the terminal test and stdin): one run
  by hand in a terminal, one over `ssh -T` (no terminal: the warning), one with stdin piped;
  the Home-Manager hint against a real HM-generated `config.toml` (a `/nix/store` link); the
  state file on a read-only home and on a network file system (atomic rename is per file
  system): by hand once. (rev. 8, PD60, PD61) `home-manager switch` with the module that
  `state export --format nix` printed and with `[hosts]` holding `registry` and
  `remote-reads`, then `config show` without the notice and `state prune`: by hand once.

---

## 14. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Group-folder runs change a lot: more files found, other configs apply | intended (owner); release note; PT-P5 property |
| R2 | Submodules and vendored clones become projects and get written | they are git repositories (owner, policy Q2); hatches: an `.ignore`/`.gitignore` line, or `run = false` in their own config (README: makes a submodule dirty) |
| R3 | Group config makes local and CI results differ (CI has no group folder, and ignores one by default) | README: group config is a local convenience; policy that must hold in CI belongs in the repo file |
| R4 | `version` HEAD per exact image tag (Docker Hub limits) | memo per (repo, tag); only under `style = version`; floating-tag probing deferred |
| R5 | A memo entry computed under one project's policy is reused under another | memo keys carry every policy input (§5.9); a unit test runs two projects with different `update-major` on the same image |
| R6 | A group rule the repository does not mention still applies (closest layer first decides per setting) | `-v` note and `debug: policy` line name the deciding rule; `config show` lists rules in precedence order |
| R7 | Snapshot churn (JSON keys, warning prefixes, `config show` lines, summary) | one reviewed task per change |
| R8 | The derived own path needs the network or CI variables; offline on self-managed it is missing and V's leak guard skips more | one `trust` warning names the cause; `trusted-registries` makes it explicit; gitlab.com needs no request |
| R9 | Size: walk, config, policy, trust, verbosity and a core API change at once | milestone split in V §15.1 |
| R10 | Users disable the guard with `send-followed-text` everywhere | warning on every run that uses it; not settable in group configs; README explains the risk |
| R11 | `CI` detection misses a CI system that sets no `CI`, or a developer shell exports `CI=true` | the first runs group files (as before rev. 3; README advises `trusted-groups` hygiene); the second loses group configs locally, with a `-v` note naming the cause |
| R12 | Man page generation in the Nix build fails on a cross target | the native package's page; check in `nix/checks.nix` |
| R13 | (rev. 4, PD45) Users expect `pin.own` to make a registry safe for followed text, and lookups there stay skipped; or a repository marks a third-party registry as `own` to get the `own` rules | `pin.own` changes only `whose` (policy the repository may choose anyway, PA7 note); the leak-guard skip reason names `trusted-registries`; README "Trust settings" explains the difference; PT-C20, V S52 |
| R14 | (rev. 4, PD44) Runs in CI that relied on the global config at its default path (bindings in `[hosts]`, `trusted-groups`) lose it | a `-v` note names the ignored file and the two ways to name it; release note; `config show` prints `config.global-file = none` |
| R15 | (rev. 4, PD47) `PUBLIC_REGISTRIES` misses a public registry, so a host-only entry trusts it whole | the list is a typo guard, not a boundary (man page, README); extended list with suffix patterns; a `public-registries` override is deferred (§19) |
| R16 | (rev. 6, §9.9) Remote reads off by default skip much more: in CI and in a clone without sibling checkouts, every pipeline with a `project:`/`component:` include has its variable uses skipped; on self-managed GitLab the own path is unknown locally | owner's choice (local only); each skip names the switch; the summary groups them under `follow`; README "Remote reads" with a CI recipe; `-v` notes per variable (PD51); V's `unseen-include` case (§8.10) for chosen variables |
| R17 | (rev. 6, §8.10) A resolve-anyway pin breaks something the skip protected: a run-time override of the variable keeps the old digest; an image built by the same pipeline is frozen at today's digest | opt-in per case and per variable; the definition and every reader's text stay unchanged (V VD65); after the variable changes in the files, the next run re-pins (today's re-pin rule on the composed reference) and `--check` fails until then (V VD65, S62); README "Resolve anyway" names both residual cases |
| R18 | (rev. 8, review M3, *owner* O-3) Under the default `repo-remote-reads` mode `allow`, a cloned repository (rev. 8.1, review r8 M2: or a folder without `.git` below a trusted folder) turns remote reads on in a local run (rev. 8.1, L9: with no host configured, to `gitlab.com`, D40's fallback, with `GITLAB_TOKEN` when set; rev. 8.3, PD69: only after the user writes `[hosts."gitlab.com"] remote-reads = true` or `remote-read-paths`, and then limitable with `remote-read-paths`, PD70): the user's allowed GitLab hosts learn the run, its time and source address and the projects and files the repository names, with the user's token for a bound host | owner's choice (default `allow`); bounded: allowed hosts only (§9.11, the primary by default; rev. 8.3.1, review r83 L3, PD69: not when it is `gitlab.com`), project paths only within `remote-read-paths` where set (PD70), no redirect followed (rev. 8.3.1, PD71), tokens only to bound hosts (D31), followed text only to trusted registries (V VD47); `ask`, `ask-once`, `deny` and the declarative lists (§9.10); README "Remote reads" states it in plain words (rev. 8.1: also the loose-folder case, the `gitlab.com` fallback and what an answer's identity does not cover); a `-v` note per project names what was turned on. (rev. 8.3.1, review r83 L8) Residual: `remote-read-paths` trusts whoever owns a listed namespace now; if it is renamed and another user registers the old name (GitLab deletes the redirect when the path is claimed), the listed paths name that user's projects. No redirect is followed (PD71), but this case needs none; the README states it (§12.3) |
| R19 | (rev. 8, §9.10) A prompt blocks an unattended run, or a script loses reads it had | a prompt needs stdin and stderr terminals and no `CI`; otherwise the reads are not applied with a warning naming env and flag; scripts set `PIN_TOOLKIT_REPO_REMOTE_READS` or a declarative entry; (rev. 8.1, review r8 M1) the warning names both scopes (an `allow` entry for one repository; env or flag for the run and every project), and a remembered `never` still holds under an env or CLI `allow` |
| R20 | (rev. 8, §9.11) Users who turned `api-includes` on for components on another GitLab (e.g. `gitlab.com` from a self-managed primary) find those includes no longer read | the skip reason and the `-v` note name the host and README gives the one-line remedy (`remote-reads = true` in the global `[hosts]`); no release has shipped the reads yet (D33) |

## 15. Designer's calls

Rev. 3 status in brackets: *owner* = the owner decided it since; *revised*/*new* = changed in
rev. 3.

| # | Decision | Reason |
|---|---|---|
| PD1 | `.git` entry of any type marks a project | same test as `walk::git_root` and the `ignore` crate |
| PD2 | Nested repositories (also submodules) are projects [*owner*, policy Q2] | owner: every git repo the walk finds; R2 hatches |
| PD3 | `ProjectFiles::get` refuses paths into nested projects | GitLab cannot read submodule files either |
| PD4 | [*revised*, review M10 d] No per-project re-walk; the start project's `walk.gitignore` applies, a differing project gets a `config` warning | the re-walk is cost without an owner request; the warning keeps PG1's exception visible |
| PD5 | [*revised*, review L9] A group/repo config error skips its projects, exit 2 at the end; global/env/CLI errors stay fatal | one broken repository must not stop a group run; D43 holds where the whole run depends on the input |
| PD6 | Projects run sequentially, shared memo; per project, then per plugin | deterministic output; later projects reuse lookups |
| PD7 | Per-project lines only with > 1 project; JSON `projects` always | PG6; a stable JSON shape |
| PD8 | [*owner*, rounds 3–4, policy Q3] Group lookup strictly below `$HOME`, `$HOME` itself excluded, only in `trusted-groups` folders | only the user writes there, and only folders the user named |
| PD9 | [*revised*, review M7] A directory inside a repository (it or an ancestor up to `$HOME` has `.git`) is never a group folder; the search continues above repositories | a group folder holds repositories; a folder inside a clone is the clone's content |
| PD10 | Paths in config relative to the file; globs relative to the project | one meaning for a group's `files` in every repo |
| PD11 | [*revised*, review L7] Owner check and no symlinks on configs outside a git root; canonical paths for the directory tests | closes PA1 for files not managed by a repository; a symlink would defeat the owner test |
| PD12 | `--config`/`PIN_TOOLKIT_CONFIG` replace group and repo layers; parsed with the repository schema | one rule, predictable; no trust from a replacement file |
| PD13 | [*owner* (round 3, implied; rev. 4, review L10: the owner chose "closest layer first" in round 3, the full key is the designer's), policy Q1] Precedence: layer, specificity, index | a repository's file decides every setting it sets; CLI wins |
| PD14 | [*deferred*, review M10 d] `config show [PATH]` | `cd PATH && config show` does the same |
| PD15 | One origin label `group` | closed label set; files listed separately |
| PD16 | No `Default` on policy types | the type checker enforces one defaults place |
| PD17 | `input-default`, `recipe` reserved, refused | later acceptance without breaking configs |
| PD18 | One value per selector | fewer specificity cases |
| PD19 | Trusted entries: host[:port][/path prefix], no globs (was: `own` entries) | predictable |
| PD20 | [*replaced* by PD35–PD38] `gitlab.com` never implicitly own | now: `gitlab.com` is never "ours" by host (PD38), its registry is public (PD35) |
| PD21 | Old keys give a "moved to [pin]" message | cheap help, no alias (rev. 8.2: superseded, no pointer, P8.2-8; rev. 8.3: column count fixed, text unchanged) |
| PD22 | [*revised*, review M10 b] `version` = keep exact versions: existence check for ≥ 3 release parts; floating tags skipped | the cheap, predictable part; conversion deferred |
| PD23 | `--pin` CLI only, no env | same as `--kind` today |
| PD24 | `follow` has env and CLI; one switch [*owner*, policy Q5]. (rev. 4) `check-upstream` (§9.8, V VD58) likewise: key, env, presence-only `--check-upstream`. [*revised* rev. 6, *owner* round 6 A2 and O-1] `check-upstream` is off by default everywhere and may be set in the global config; the network part of following has its own switches (§9.9, PD49), the "siblings yes, network no" split that policy Q5 left for later | offline runs need a switch; rev. 6: local only is the default |
| PD25 | `verbosity` global-only | personal preference, like `json` |
| PD26 | Debug overrides `verbosity` | no conflict rules |
| PD27 | `quiet` hides `ok`/`skipped` rows and the summary [*owner*, policy Q6] | CI logs show what changes or fails |
| PD28 | Informational lines get `warning:` prefix | one class per line, grep-able |
| PD29 | Notes, debug lines and the summary not in JSON | JSON independent of level and switch |
| PD30 | Warnings never change exit codes | consequences already show as rows |
| PD31 | A scanned reference or group turned off by a rule gets `skipped (pinning off by {rule})`; a kind off everywhere is not scanned | the variable design needs the row (its S17); one rule for all scanned references |
| PD32 | [*new*, owner] Group configs only in `trusted-groups` folders (global key; entries below `$HOME`); an untrusted group file is a `trust` warning | owner rounds 3–4; the warning tells the user why a file has no effect (designer's call: warning, not note) |
| PD33 | [*new*, owner] With `CI` set no group layer and no group folders unless `group-config-in-ci` (global, env, CLI); (rev. 5, review r4 L1) in CI `trusted-groups` and the global key come only from a named global config (PD44), so the opt-in needs one. *Designer's call*: "CI set" = non-empty and not `false`/`0` | owner round 4; some CI systems set `CI=1`; erring toward CI is the safe side |
| PD34 | [*new*, owner M8] Between file layers a nearer list replaces, `[]` clears; env/CLI lists add; *designer's call*: `pin.rules` exempt | owner round 3; rules already yield to the closest layer per setting |
| PD35 | [*new*, owner] `trusted-registries` = "ours" (safe destination and `own`); replaces rev. 2's `pin.own` and implicit own entries (rev. 4: `pin.own` returns as an `own`-only list, PD45); layers global, group, env, CLI; never repo. *Designer's call*: host-only entries for public registries are errors; env/CLI add | owner round 4; a repository must not widen what is trusted (PA7); "never whole public registries" holds also against typos |
| PD36 | [*new*, owner; designer's call on sources] Derived own registry path, always included: gitlab.com offline; `CI_REGISTRY_IMAGE` in GitLab CI when `CI_PROJECT_PATH`/`CI_SERVER_HOST` match the origin; else projects API `container_registry_image_prefix`; else none + warning. [*revised* rev. 4, review H1] The projects API is asked only on the primary GitLab host or a host bound in the global `[hosts]`, never on a host only a repository's `gitlab-hosts` adds (reason `{host} is not the primary GitLab host or bound in the global [hosts]`); the path is also the value of `$CI_REGISTRY_IMAGE` in V (VD60, *owner* round 5); policy Q8: kept always trusted (rev. 4, accepted) | owner round 4; `CI_JOB_TOKEN` cannot call the projects API; env is trusted input; rev. 4: the resolve set is repository-widenable, so a repository could otherwise name its own registry path through a host it controls and make its own host "ours" (H1 exfiltration) |
| PD37 | [*new*, owner] `trust-gitlab-registry` opt-in adds the self-managed GitLab registry host; no effect on gitlab.com | owner round 4 |
| PD38 | [*revised* rev. 4, review M3] `own` ⇔ "ours" (`Trust::ours`: trusted registries, derived path, opted-in GitLab registry, components on the project's self-managed GitLab server, V §6.5; rev. 5, review r4 L2: that server only when it is the primary GitLab host or bound in the global `[hosts]`, §8.3) **or** a `pin.own` entry (PD45). "ours" ⇒ `own`; the converse fails for `pin.own` locations. Rev. 3: `own` ⇔ "ours" | owner round 3 Q6 ("own = GitLab host + trusted registries"); V's leak guard uses "ours" only (V VD47); rev. 4: M3 showed that rev. 3 made `whose` differ between machines, §4.6 |
| PD39 | [*new*, owner] Every leaking option has an allow-list (§11.1 table) | owner round 3 general principle |
| PD40 | [*new*, designer's call] Layer table §11.6 | no folder trusts itself; risk acceptance is personal; repositories trust nothing |
| PD41 | [*new*, owner; designer's calls on form] End-of-run summary on stderr: grouped by reason class in a fixed order, ≤ 3 sites at default, warnings printed inside it, hidden at `quiet`, `--no-summary`/env/global switch; JSON only `reason_class` and `warnings[].class`. (rev. 4, V VD61, *owner* round 5) Last line: the orphan-root note; the block also prints when it is the only content; not in JSON (designer's call). Policy Q10: warnings inside the block, kept (rev. 4, accepted) | owner round 4; one place at the end of a long log; JSON stays level-independent |
| PD42 | [*new*, owner; designer's call on mechanism] `--help` notice constant, man page via `clap_mangen` from a hidden `pin-toolkit man`, installed by Nix and shipped in dist; README "Leak guard" holds the notice verbatim (test) | owner round 3; the page always matches the binary |
| PD43 | [*new*, designer's call] Closed sets: reason classes (9; rev. 7: 10, with `moved`, PD53) and warning classes (`follow`, `trust`, `config`, `other`; rev. 7: and `moved`). [*revised* rev. 4, review L7] A reason's class is set where the skip is created (`Skip { class, text }`, V VD56); no text-to-class table | grouping and JSON consumers need stable keys; rev. 4: a mapping table drifts from the texts and needs its own tests |
| PD44 | [*new* rev. 4, *owner* round 5 on review M4; designer's calls on surface] In CI the global config at its default path is not read; `--global-config PATH` / `PIN_TOOLKIT_GLOBAL_CONFIG` name one (CLI wins; must exist, else fatal; no owner check; outside CI it replaces the default path); `-v` note when the default file exists; `defaults::GLOBAL_CONFIG_IN_CI = false` (§6.5) | a shared runner's home can hold another tenant's global config, the one layer that trusts; argv and env are the job's own input. Designer's calls: a missing named file is fatal (a typo must not silently drop bindings); the flag also works outside CI (one meaning) |
| PD45 | [*new* rev. 4, *owner* round 5 on review M3; designer's calls on layers] `pin.own`: a list (entry rules of `trusted-registries`, PD47) in the group and repository layers; it makes matching locations `own` for `whose` and is never a safe destination; no global key (`[pin]` is not global), no env, no CLI (§8.1) | owner: `own` is policy, which the repository decides; trust stays with `trusted-registries`. Designer's call: personal runs use `--trusted-registry`; one fewer surface |
| PD46 | [*new* rev. 4, review L6, designer's call] A loose project's root file in a trusted group folder is its innermost group layer (group schema, owner check, CI rule), not a repository layer (§6.1). (rev. 8.1, review r8 M2) For the remote-read gate (§9.10) it is the loose project's repository file, for the loose project's own files; identity (canonical root, no origin) | one file, one schema and one trust whether it serves repositories below or loose files beside it |
| PD47 | [*new* rev. 4, *owner* round 5 on policy Q9] `trusted-registries`/`pin.own` entry hosts go through the one `canonical_host` registry credentials use (moved to `pin_core::registry_host`, ungated, behaviour unchanged); `PUBLIC_REGISTRIES` extended, with `*.<domain>` suffix patterns; a typo guard, not a security boundary; override deferred (§19). Designer's calls: the move, suffix patterns, the list contents | one definition of a registry host for credentials and trust; `index.docker.io` must not slip past the public check |
| PD48 | [*new* rev. 6, *owner* round 6 A1; designer's calls on layers and regex form] `[pin.resolve-anyway]` (§8.10): five cases (V §5.9), each an on/off key and a `-match` regex over the whole variable name (Rust `regex`, anchored, case-sensitive); defaults off and `""` in `defaults::RESOLVE_ANYWAY`; group and repository layers only (not global, PN4; no env, no CLI, as PD45); invalid regex = config error of the file's projects; not leak-capable (§11.1) | owner's general pattern; a repository's writes must not depend on who runs it; a linear-time regex engine because the pattern comes from a repository file; anchoring so `TAG` does not match `IMAGE_TAG`. (rev. 7, review L8) M4b-3's `[moved_tags] rules` `match` is unanchored; both conventions are stated side by side (§8.10, README) |
| PD49 | [*new* rev. 6, *owner* round 6 A2; designer's calls on names and layers] Remote reads for resolution are off by default, one switch each (§9.9): `api-includes`, `api-sources`, `api-downstream`, `check-upstream`, `own-path-api`; env and a presence-only flag each; every file layer may set them (rev. 8, *owner* round 7 O-3 = yes: the repository layer stays, its `true` gated by PD56, every read limited to allowed hosts by PD58); core lookups are unaffected; no refs API exists to switch | owner: local only is the default; separate switches because each read has a different cost and reach (a user may allow includes but not downstream fan-out); repository layer allowed because the reachable hosts are bounded as in rev. 5 and in CI the repository writes env and argv anyway; rev. 8: the owner confirmed it and added the personal gate |
| PD50 | [*new* rev. 6; designer's call] With `own-path-api` off the "own registry path unknown" line is a `verbose` note, not a `trust` warning; in CI step 2 still applies (env, no network) | the off state is the configured default; a warning on every local self-managed run would be noise |
| PD51 | [*new* rev. 6, *owner* round 6 A3; designer's call: no new key] At `verbose` and above, one note per variable found but not resolved (V VD68); "configurable" = the existing `verbosity` key, `PIN_TOOLKIT_VERBOSITY`, `-v` | one verbosity surface (PD25); notes are not in JSON (PD29), so JSON and the default output stay as designed |
| PD52 | [*new* rev. 7, review M4 b; designer's calls on names and layers] The M4b-3 moved-tag guard's settings take their places in this design. `[release_age] releases`/`undated` become `[pin] release-age-releases`/`release-age-undated` (the mechanical rename of `unknown` → `release-age-unknown`; env names unchanged, no flag); `[moved_tags]` (`git_exact`, `image_exact`, `floating`, `rules`) stays a table of its own with its env variables and `--accept-moved`; both in the group, repository, env and CLI layers, not global (PN4: the M4b-3 plan's "the global config accepts no policy"); the three actions, `releases = true` and `undated = unknown` move into `defaults.rs` with M-C and `MovedSpec` loses its `Default` (PD16); `config show` keeps M4b-3's `moved-tags.*` names | owner rule: one defaults module; M4b-3 is built first with the old names, so M-C migrates `[release_age]` like the other old keys and no M4b-3 rework is needed; `[moved_tags]` entries are regexes over a full reference with an action, not `what`/`where`/`whose` selectors with a style, so folding them into `[[pin.rules]]` would add a second selector kind for one feature; the group layer lets an organisation set a house rule for all its projects, as `[pin]` does (rev. 8.2: `[moved-tags]` and `PIN_TOOLKIT_MOVED_TAGS_*`, P8.2-1; the names only) |
| PD53 | [*new* rev. 7, review M4 a; designer's call on order and warning class] Reason class `moved` (the M4b-3 guard's `unresolved (tag moved: …)` rows; summary line first, hint: verify the move, re-run with `--accept-moved`) and warning class `moved` (a warn-level move); `unresolved (releases: …)` is `error`; accepted, warned and quiet moves are `pinned`/`updated` rows without a class | the closed sets of PD43 and V VD56 would otherwise have no class for a row that can mean an attack; `moved` first because it is the one line a user must not skim past; a class of its own, not `trust`, because the action is different (verify the tag, not a registry) |
| PD54 | [*new* rev. 7, review M4 c] The Releases API list is a core lookup, not a remote-read switch (§9.9): same host, client and credentials as the tag list, only under `--update` with `min-age-days > 0`; the no-request property (§13.3) and V §10's list name it | the request exists to protect the pin it serves (a release date for the age guard) and carries nothing a tag-list request does not; a switch would make the age guard silently weaker on update runs |
| PD55 | [*new* rev. 7, review L3; designer's call: a warning] `trust-gitlab-registry` with no host to add (local run, self-managed host, `own-path-api` off) is said in the README and `--help` and gets one `config` warning per run when the key is set | a standing opt-in that silently does nothing is a surprise; notes print only at `verbose`, and the user set the key to get an effect |
| PD56 | [*new* rev. 8, *owner* round 7 O-3; main's calls on the non-interactive rule; designer's calls on names, "widens", gated layers and the note/warning split] **Repository-enabled remote reads** (§9.10): a repository file may turn the five switches on; `[repo-remote-reads] mode = allow \| ask \| ask-once \| deny` (default `allow`; global, env `PIN_TOOLKIT_REPO_REMOTE_READS`, CLI `--repo-remote-reads`; an error in group and repository files) decides for the switches the repository **widens** (v(K) ∧ ¬v₋(K)); the global, trusted-group, `--config`, env and CLI layers are never gated; prompt on stderr only when stdin and stderr are terminals and `CI` is unset, once per project before its pass; not interactive → not applied with a `trust` warning naming env and flag; `deny` → a `trust` warning; decisions the user made (answer, entry, remembered) → `verbose` notes. (rev. 8.1, review r8) K = every switch of §9.9's table, through the one list `REMOTE_READ_SWITCHES` that the property also reads (L4); a loose project's root file inside a trusted folder is gated as that loose project's repository file (M2); `own-path-api` is left out of W when §11.2 step 1, 2 or 2b gives the path (L5) | owner: O-3 yes with a personal, CI-settable gate, default allow; gating only the widening keeps every choice the user made (global, group, env, CLI) as it was and asks exactly about what the cloned repository adds; a terminal on both ends because the question is written to stderr and the answer read from stdin; a CI job must not hang |
| PD57 | [*new* rev. 8, *owner* round 7 and main (state, not config; declarative list; hint); designer's calls on format, identity, cover rules, failure handling] **Answers and entries** (§9.10): `ask-once` answers `always`/`never` are remembered in the state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` (absolute values only; else `~/.local/state/…`), never in `config.toml`; identity (canonical root, origin); `always` covers a request it contains (a grown request asks again), `never` covers the repository; atomic write (temp + rename, 0600), unwritable → this run only + `config` warning, unreadable → ignored and not overwritten, not in CI, revoke by deleting; the global `[repo-remote-reads] allow`/`deny` lists (same keys; `reads`/`hosts` optional) win over the mode and the state file, `deny` over `allow`; after `always`/`never` one stderr hint with the config (or Home-Manager) snippet (rev. 8, P8-9: a short block in `state export`'s form, ending with the `state export` line). (rev. 8.1, review r8 M1 and L8; revises V §18 call 4 and qualifies call 2) The state file is read in every mode outside CI and written only after a prompt's `a`/`v` (and by `state prune`); a remembered `never` decides after the declarative entries and before the mode, in every mode; an `always` only under `ask-once`; an env or CLI `deny` wins over `allow` entries (CLI > env > global holds for the gate); the no-terminal warning names an `allow` entry and, for the run, env and flag | state that a tool writes must not live in a file Home Manager owns (mise and direnv keep theirs under state or data); the declarative list lets Nix users pin decisions; the hint turns a remembered answer into a reviewed one; both parts of the identity because each alone can be claimed by another checkout; a remembered `never` must not dissolve when the repository asks for more |
| PD58 | [*new* rev. 8, *owner* round 7 O-2 addition; designer's calls: a boolean, the primary allowed by default, global only, `token-env` optional] **Hosts for remote reads** (§9.11): a remote read of kind K to host h ⇔ switch K on (after PD56) ∧ h allowed; allowed = the primary GitLab host (unless `remote-reads = false`) ∪ global `[hosts."h"]` (`kind = "gitlab"`) with `remote-reads = true`; no env or CLI (§19); `token-env` optional, an entry without it binds no credential but counts as "in the global `[hosts]`" for PD36 and `Trust.gitlab_server` (rev. 8.1, review r8 L3: only with `token-env` or `registry`; `remote-reads = true` alone allows reads and does not bind; L9: with nothing configured the primary is `gitlab.com`, D40, which the README states; the keys only on `kind = "gitlab"`; rev. 8.3, PD69: "the primary allowed by default" does not hold for a shared SaaS host, `gitlab.com`, and PD70 adds `remote-read-paths`) | owner: every leak-capable option has an allow-list; kinds are already the switches, so a per-host list of kinds would be a second, drifting copy; the primary is never repository-chosen (D40) and already gets the token, and without it the default `allow` of PD56 would do nothing |
| PD59 | [*new* rev. 8, *owner* round 7 O-2 = yes (reopens V-Q3); designer's calls on validation and order] **Offline own registry path**: global `[hosts."<gitlab host>"] registry = "<host[:port]>"`, §11.2 step 2b (after the CI step, before the projects API): `<registry>/<origin path, lowercased>`; through `canonical_host`; `PUBLIC_REGISTRIES`, a path or scheme, and the key on `gitlab.com` are global config errors; never from group or repository files (rev. 8.1, review r8 nits: the `[hosts]` key is compared lowercased and without `:443`; the key on an entry of another `kind` is an error) | the value makes a registry path trusted, so it lives with the other host bindings; after step 2 so CI keeps the job's own value; it removes the local-versus-CI gap of `whose`, gives `trust-gitlab-registry` its host and V `$CI_REGISTRY_IMAGE`/`$CI_REGISTRY` offline |
| PD60 | [*new* rev. 8, *owner* round 7 addition (state → Home Manager); designer's calls on `--all`, "in the configuration", the TOML block form, the Nix module form, errors, CI refusal, deleting an empty file] **Moving remembered answers into the configuration** (§9.10): `pin-toolkit state export [--format toml\|nix] [--all]` prints the state entries not in the configuration (`--all`: all) as `[[repo-remote-reads.allow]]`/`deny` blocks or as a Home-Manager module, default `nix` when the global config is a `/nix/store` link or not writable; `pin-toolkit state prune` removes the entries the configuration holds and only those; "in the configuration" = covered by a declarative entry of the same answer (`never` only by an unrestricted `deny`); `config show` prints the count with the command; the hint ends with it; sorted, escaped, round-trip-exact output; origins with a scheme, `@` or `?` are invalid entries; both commands exit 2 in CI and on a state file a run would ignore; neither writes the configuration. (rev. 8.1, review r8) The Home-Manager hint is the module `--format nix` prints for the entry (L2); an exported entry whose `root` no longer exists carries a `# root no longer exists` comment (L7); without a global config `--format` defaults to `toml` | owner: answers the user gave once should end up reviewed in Nix; a command, not a run, so it may be strict where a run is lenient; the same-answer cover keeps prune from deleting anything the configuration does not decide the same way; blocks and a module file are the forms that can be added next to what the user already has |
| PD61 | [*new* rev. 8; rev. 8.3: typed options are an *owner* decision, round 8; main (the module's `[hosts]` is strict); designer's calls on the types and placement] **Home-Manager module**: M-C adds `registry` (`nullOr`, a `host[:port]` pattern: no scheme, path or `@`; rev. 8.1, review r8 L1: a pattern Nix's regex engine accepts, §17; the public-registry and `gitlab.com` rules stay in the binary, checked by the build-time `config show`) and `remote-reads` (`nullOr bool`) to the typed host submodule; `token-env` stays `nullOr`. (rev. 8.3, report item 11 ★, *owner* round 8; **supersedes the free-form sentence of this row**) `[repo-remote-reads]` gets typed options in M-R (§17): the free-form `settings` is no longer its type. The rest of this row (the check cases) stands. (rev. 8.3.1, review r83 L6) M-C also adds the typed `remote-read-paths` option (`nullOr (nonEmptyListOf (strMatching …))`, §17, PD70) to the host submodule. Loading checks `root` lexically, so the sandboxed check accepts entries for absent directories | an unknown host key fails evaluation, so without the two options the new keys cannot be set from Nix; the pattern refuses at evaluation what could carry a credential, as `envName` does; one schema for the rest stays in the binary |
| PD62 | [*new* rev. 8.3, report item 1 (open item a); accepted by the orchestrator] **Verbosity registry row.** At M-O `verbosity` is `quiet`, `default`, `verbose` (`Kind::Enum`), layers `G E C`, flags `--verbose`/`-v` and `--quiet`/`-q`, `Show::Value` (§10.1) | the owner asked for quiet, default and verbose (notes round 2); a global key for an output preference is common (cargo's `term.quiet`); the built two values would drop `quiet` |
| PD63 | [*new* rev. 8.3, report item 2 (open item b, O-R1); accepted] **Repository ✓ for `T` and `L` keys stays**, each bounded by another check (§11.6 table); the class rule is reworded; O-R1 is closed | refusing them would break O-3 (the repository may turn remote reads on); `pin.own` trusts nothing, so a prompt would ask about nothing |
| PD64 | [*new* rev. 8.3, report item 3 (open item c); accepted] **Names off the leaf rule; bool pairs.** Exception rows `repo-remote-reads.mode` (`PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads`), `trusted-registries` (`--trusted-registry`), `config.global-file` (`PIN_TOOLKIT_GLOBAL_CONFIG`, `--global-config`); presence-only bool flags become `--x`/`--no-x` pairs (§11.6 names paragraph); T-D8 superseded | the registry's own exception mechanism is tested both ways; the pairs are K's rule (D113); renaming keys (`repo-remote-reads-mode`) would break the `[[repo-remote-reads.allow]]` blocks |
| PD65 | [*new* rev. 8.3, report item 4 (open item d); accepted] **Group layer bit; defaults in one place.** `Layers::GROUP` in M-G; group files refuse keys without `GROUP`, repository files keys without `REPO`, each with the §6.3 message; `defaults` are `pin_core::keys` rows (or `DEFAULT_*`), `defaults.rs` re-exports typed views and keeps the data that is not one key; literal tests move with each row | the owner's rule: one place for defaults (notes round 2); without `GROUP`, `trusted-registries` would read as "global only" in a group file where P allows it; adding rows early would ship settings with no effect |
| PD66 | [*new* rev. 8.3, report item 5 (open item e); accepted] **One help notice: `SECURITY_NOTICE`.** `after_help` only; the trust paragraph in short form at M-H; the link line names README "Security", "Leak guard" and pin-toolkit(1); `TRUST_NOTICE` retired (§12.1) | the built name and its test stay; "security" covers credentials and trust; two constants drift |
| PD67 | [*new* rev. 8.3, report item 6 ★ (open item f); **owner decision, round 8**, overriding the report's recommendation] **One CI predicate `is_ci`: `CI` only.** True when `CI` is set and not empty, `false` or `0` (PD33). `CI_SERVER_HOST` is **not** a CI signal. Used for the group and global file skipping, `trusted-groups`, prompts (§9.10), the state file (read, write, `state export`/`prune` refusal) and the `config show` line. The `gitlab-host` rule (K D109, global `gitlab-host` ignored when `CI_SERVER_HOST` is set) is a separate rule and stays (report item 29, kept) | "is this a CI job" is generic (every CI sets `CI`, GitHub Actions too); "which GitLab owns this token" is a different question with its own variable. Rejected (the report): counting `CI_SERVER_HOST` as CI too (owner: not a CI signal) |
| PD68 | [*new* rev. 8.3, report item 7 (open item g); accepted] **`--global-config` (and `PIN_TOOLKIT_GLOBAL_CONFIG`) under `--no-config`**: not read, a missing file is not an error, `config show` prints `# config.global-file = none  # --no-config` (§6.5, §6.6) | owner O1 (`--no-config` skips global and repo); one rule for every file-naming input; a CI job may set `PIN_TOOLKIT_GLOBAL_CONFIG` for all jobs, so a one-off `--no-config` run must not fail on it; `clap conflicts_with` would catch only the flag, not the env |
| PD69 | [*new* rev. 8.3, report item 18 ★; **owner decision, round 8**] **The primary host is allowed for remote reads by default only when it is not a shared multi-tenant SaaS host.** Constant `SHARED_SAAS_HOSTS = ["gitlab.com"]` (§7.1); GitLab Dedicated (`<tenant>.gitlab-dedicated.com`, custom domains) is single-tenant and counts as dedicated. On `gitlab.com` the primary is not allowed by default; `[hosts."gitlab.com"] remote-reads = true` allows it (§9.11). Revises PD58's "the primary allowed by default" and rev. 8.1 L9 | the owner does not want a repository on the official `gitlab.com` to allow reads of everything on one shared host ("projects separated only by path"); a self-managed or Dedicated primary is the user's own instance, where the owner's default `allow` (O-3) needs a host to act on. Rejected: the report's "keep" for every primary |
| PD70 | [*new* rev. 8.3, report item 18 ★; **orchestrator call, owner may veto**] **`[hosts."<h>"] remote-read-paths`**: optional list of project-path prefixes (whole path segments, GitLab's case rules, host rules of `canonical_host`), global only, `kind = "gitlab"` only, on any host; narrows reads on that host to the listed paths; recommended on `gitlab.com`; implies `remote-reads = true` when `remote-reads` is absent; registry row, typed Home-Manager option and README line at M-C (§9.11, §17). (rev. 8.3.1, review r83 M2) The compared path is the sent path: every remote read's project path is parsed once into ASCII segments `[A-Za-z0-9_.-]+` (no `.`, `..`, empty segment or `%`), a path that fails is not read (`invalid project path`), and the parsed value is both matched and URL-encoded into the request; prefixes follow the same rule; ASCII case folding. (L4) Alone on an entry the key also allows the host (it widens `gitlab.com` from no reads to the listed paths); next to `remote-reads = true` it only narrows; `config show` prints the implied value. (H1) Redirects: PD71 | on a shared host `remote-reads = true` would still allow every project of the SaaS; a path list is the smallest addition that lets the owner read his own group's includes only. Alternatives: a per-read-kind list (rejected, PD58: switches choose kinds), a regex (more power than needed, harder to audit), prefix as plain string (matches `acme-evil` for `acme`) |
| PD71 | [*new* rev. 8.3.1, review r83 H1; **orchestrator call**: the reviewer's "never follow" fix, applied to every remote read] **Remote reads never follow redirects.** Every remote read for resolution (the Files API of `api-includes`, `api-sources` and `api-downstream`, the projects API of `own-path-api`, the branch-ref reads of `check-upstream`) is made with redirects off, on every host, with or without `remote-read-paths`; a 3xx is not read and gives the reason `project moved` (`include <label> is not read (<local>; project moved)` and the other forms of §9.11 "Not allowed"), a `verbose` note of class `follow`, no second request; `check-upstream` then reads the local copy. The core lookups of the reference being pinned (registry manifests and tags, ref resolution of a pinned `project:`/`component:`, the Releases API) keep D71's redirect policy (§9.11 "Redirects"; PT-C34 (k)) | GitLab answers a renamed or transferred project with a same-origin 301 to `/api/v4/projects/<id>/…` and D71's GitLab client follows it, so the path test of PD70 would pass on the old path and the read would return the new owner's file; the target names only an id, so the test cannot run again. One rule for every remote read keeps hosts without a path list as strict and needs no per-host branch. The core lookups differ: their answer is a digest or SHA the user sees in the diff, and following a renamed project's redirect keeps already pinned references working. Rejected: follow, then `GET /projects/:id` and re-test `path_with_namespace` (the reviewer's alternative: one more request per read and a second code path, for projects the user can re-point by writing the new path) |

## 16. Open questions

Closed in rev. 3: Q1 (closest layer first, PD13), Q2 (submodules are projects, PD2), Q3 (no
group folders outside `$HOME`, PN7), Q4 (skip, PN5), Q5 (one `follow` switch, PD24), Q6 (quiet
hides `ok` and `skipped`, PD27), Q7 (superseded by `trusted-registries`, PD35).

Closed in rev. 4 (*owner* round 5 accepted every recommendation of open-questions-r3):

- Q8. Derived own path always trusted, also when `trusted-registries` is set: **kept** (PD36;
  rev. 4 restricts where it is asked, H1).
- Q9. Public-registry entries: **canonicalised and list extended** (PD47, §11.2, §7.1);
  override deferred (§19).
- Q10. Warnings inside the summary block: **kept** (PD41).
- Q11. `send-followed-text` not settable in a trusted group config: **kept** (PD40).
- Q12. Untrusted group config file is a warning on every run: **kept** (PD32).

Closed in rev. 6 (*owner* round 6): V's O-1, `check-upstream` in the global config:
**yes** (§9.8, §11.6); its default is now off everywhere (A2, PD24).

Closed in rev. 8 (*owner* round 7; the rev. 7 text of the three questions is in git history,
`88057c6`):

- **O-3** (review r6 M3). May a repository file turn a remote read on? **Yes** (owner), as
  rev. 6 designed (PD49), with a personal gate: `[repo-remote-reads] mode = allow | ask |
  ask-once | deny`, default `allow`, global, env and CLI only (§9.10, PD56, PD57). The review's
  M3 concern is a stated residual risk (§6.4, §12.3, R18), not a config error.
- **O-2.** A registry host per GitLab host: **yes, global only** (owner):
  `[hosts."<gitlab host>"] registry` (§11.2 step 2b, PD59). Owner addition: a per-host
  allow-list for remote reads, `[hosts."<h>"] remote-reads` (§9.11, PD58).
- **L10** (V §18 rev. 7). Both readings confirmed: the use-site form of V VD65 stays (it is
  configurable per case and per variable, default off, V §5.9), and the owner's "components"
  is V's case D. No change here.

Open for the owner after rev. 8: none of this document's own. The designer's calls of rev. 8
the owner may want to veto are listed in V §18 and in `design-r8-changes.md` (among them
PD58's boolean shape, the primary allowed by default, no env or CLI for hosts, and PD56's
note/warning split).

Rev. 8.1 (review `design-review-r8.md`, main's decisions) changes no owner decision: it
revises designer's call 4 (a remembered `never` now holds in every mode, M1), qualifies calls
2 (an env or CLI `deny` wins over `allow` entries, L8) and 6 (a `[hosts]` entry binds only
with `token-env` or `registry`, L3; the `gitlab.com` fallback stated, L9), and adds to call 1
(a loose project in a trusted folder is gated, M2); V §18 lists them. Root prefixes for
declarative entries (review L7) are deferred (§19).

Closed in rev. 8.3 (report `docs/superpowers/specs/2026-11-19-pin-toolkit-open-questions-answered.md`; orchestrator accepted every recommendation):

- Open items (a)–(g) of rev. 8.2 (`.superpowers/sdd/2026-11-12-variables/notes.md`, "Rev 8.2 … open items"): (a) = report item 1 (verbosity, PD62); (b) = item 2 (repository ✓ for T/L, PD63); (c) = item 3 (names and pairs, PD64); (d) = item 4 (registry rows, `GROUP`, defaults, PD65); (e) = item 5 (one notice, PD66); (f) = item 6 (`is_ci`, PD67); (g) = item 7 (`--global-config` under `--no-config`, PD68).
- Owner decisions (round 8, 2026-11-19, `notes.md` "Owner decisions round 8"): item 6 — `is_ci` is `CI` only, not `CI_SERVER_HOST` (PD67); item 11 — typed Home-Manager options (PD61, rev. 8.3); item 18 — the primary is allowed by default only when it is not a shared SaaS host, `gitlab.com` is not (PD69); item 29 — kept (§6.5, K decision 20). Orchestrator call, owner may veto: the `remote-read-paths` key (PD70). The designs are approved by the owner with rev. 8.3.
- Designer's calls of rev. 8 (V §18, PD56–PD61): report items 12–25 confirm them; only item 11 changes text (PD61). Item 22 (`$CI_REGISTRY`, VD72) and item 25 (VD68) stay.
- Items 8, 9, 39, 40: closed by code, no design change. Items 27, 28, 30, 31: confirmed.
- Items 26, 37, 38: deferred rows in §19 (rev. 8.3).

Rev. 4's own designer's calls are marked in §15 (PD44–PD47) for the owner to check; rev. 6's
are PD48–PD51; rev. 7's are PD52 (names and layers of the moved-tag settings), PD53 (class
`moved` and its order) and PD55 (a warning for `trust-gitlab-registry`); rev. 8's are the
marked parts of PD56–PD61.

## 17. Left to the builder; milestones

- Internal function and module names beyond the types in §8.9, §9.2, §10.3, §11.3.
- The exact wording of new note texts (classes and placeholders are fixed above) and the
  per-class explanation texts of the summary.
- (rev. 4, review L7) No reason → class table: each skip is created with its class (§10.6).
- Help texts for `-q`, `-v`, `--pin`, `--no-follow`, `--no-summary`, `--trusted-registry`,
  `--send-followed-text`, `--group-config-in-ci`, (rev. 4) `--global-config`,
  `--check-upstream`.
- (rev. 4, PD47) Moving `canonical_host` from `oci::creds` to `pin_core::registry_host`
  (ungated) lands with M-C; `creds` calls it; its tests move with it unchanged.
- (rev. 4, designer's call) M-D adds the §7.1 constants of rev. 3; each later setting's constant
  lands with the milestone that reads it (`PIN_OWN` and the extended `PUBLIC_REGISTRIES` with
  M-C, `GLOBAL_CONFIG_IN_CI` with M-G, `check_upstream` with V1e-2), so no milestone carries an
  unread constant. (rev. 6) `OWN_PATH_API` with M-C; `RESOLVE_ANYWAY` with V1d (its parsing,
  `Policy::anyway` and the `regex` dependency; cases D and E act from V1e-1); `api_includes`
  and `api_sources` with V1e-1; `api_downstream` with V1f.
- (rev. 7, PD52) With M-C: M4b-3's `release_age.releases`/`undated` move to `[pin]` (§8.6) and
  its three `DEFAULT_*` actions, `releases = true` and `undated = unknown` move into
  `defaults.rs` (`MOVED_*`, `PIN`); `pin_core::moved` keeps the types and loses `Default for
  MovedSpec`. M4b-3 itself keeps the constants where its plan puts them.
- (rev. 7, review M4 b) M-O extends M4b-3's `-v`, `--verbose` and `PIN_TOOLKIT_VERBOSITY`
  (§10.1) and absorbs its `moved_lines` into `Diagnostics`, with the class `moved` (PD53); it
  does not add a second verbosity flag.
- `pin_core::git::origin` (§5.1; V VD24, no `gix`) lands with M-C, which needs the origin for
  the derived path (§11.2); V1e-1 reuses it. `gix` stays a V1e-2 dependency (rev. 4).
- (rev. 8) The `Terminal` seam of §9.10 (two `is_terminal` answers, a line reader, a stderr
  writer) and its injection through `run_tuned` (M-R, D246: built as `Process.terminal`; `run_tuned` is unchanged); the state file's TOML serialiser (the
  `toml` crate already in the tree); the exact wording of the switch lines and the hint,
  within the texts fixed in §9.10.
- (rev. 8) Extending the global `[hosts]` schema (`HostBinding::Gitlab`): `token_env` becomes
  `Option<String>`, new `registry: Option<String>` and `remote_reads: Option<bool>`; the spec's
  rule "the builder may extend it, not loosen it" holds (an entry without `token-env` binds no
  credential). Lands with M-C; `config show` prints the new keys.
- (rev. 8.3, PD69, PD70) M-C also adds `SHARED_SAAS_HOSTS` (§7.1), the `remote-read-paths` key to the global `[hosts]` schema (`HostBinding::Gitlab`: `remote_read_paths: Option<Vec<PathPrefix>>`, a `PathPrefix` newtype validated at load), its registry row (class `L`, layers `G`, no env or CLI), the typed Home-Manager option `remote-read-paths = mkOption { type = nullOr (nonEmptyListOf (strMatching "([A-Za-z0-9_-][A-Za-z0-9._-]*|[.][A-Za-z0-9_-][A-Za-z0-9._-]*|[.][.][A-Za-z0-9._-]+)(/([A-Za-z0-9_-][A-Za-z0-9._-]*|[.][A-Za-z0-9_-][A-Za-z0-9._-]*|[.][.][A-Za-z0-9._-]+))*/?")); default = null; }` in the host submodule (rev. 8.3.1, review r83 L5: rev. 8.3's `[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*/?` with `listOf` let `.`, `..` and `[]` through although it claimed to refuse `..`; the new pattern refuses exactly the segments `.` and `..`, an empty segment, a leading `/`, a scheme, `*` and `%`, the binary's prefix rule, and `nonEmptyListOf` refuses `[]`; the bracket classes avoid `\.`, as `registry` does; checked with `builtins.match` on `acme`, `acme/`, `acme/team/app`, `.x/y`, `..x`, `...x` (match) and `.`, `..`, `a/./b`, `a/../b`, `a//b`, `/a`, `a*` (no match)), the README "Remote reads" line recommending it for `gitlab.com` (and, rev. 8.3.1, L7, for other multi-tenant primaries), the segment-bounded match used by every read's host test (V VD75), (rev. 8.3.1, PD70, review r83 M2) the one project-path parser whose value is both matched and sent (a `ProjectPath` newtype: segments `[A-Za-z0-9_.-]+`, no `.`/`..`/empty, built once per read and URL-encoded from that value), (rev. 8.3.1, PD71, review r83 H1) the remote-read GitLab requests with redirects off (a client from D71's shared builder with `redirect::Policy::none()`, or an equivalent the builder chooses; a 3xx becomes the `project moved` outcome, never a followed hop; the core lookups keep D71's client), and (L4) the implied `remote-reads = true  # global (remote-read-paths)` line of `config show`.
- (rev. 8, PD61; corrected by main: the module's `hosts` is **strict**) Home Manager (M6's
  `nix/hm-module.nix`). (rev. 8.3.1, review r83 M3: the free-form part of this sentence is superseded; `settings` is
  typed, K D119, PD61, and `"repo-remote-reads"` gets typed options at M-R, below.) `programs.pin-toolkit.settings` is a submodule with a free-form TOML
  type, except `hosts`, which is `attrsOf` a typed submodule (`kind` enum, `*-env` =
  `strMatching` a variable name, `ca-file`): unknown keys and non-name values fail evaluation
  (its `settingsFail` checks). So:
  - **M-C** adds two options to that host submodule: `registry = mkOption { type = nullOr
    (strMatching "([[][0-9A-Fa-f:.]+[]]|[A-Za-z0-9.-]+)(:[0-9]+)?"); default = null; }`
    (rev. 8.1, review r8 L1: rev. 8's `"(\\[[0-9A-Fa-f:.]+\\]|…"` is an invalid regular
    expression for Nix's engine, which rejects `\]`, so every non-null `registry` aborted
    evaluation; the bracket classes `[[]` and `[]]` match the same text; checked with
    `builtins.match`: `registry.example.com:5050` and `[::1]:5000` match, `https://r.example.com`,
    `r.example.com/x` and `u:p@r.example.com` do not)
    (refuses a scheme, a path and `user:pw@` at evaluation; `PUBLIC_REGISTRIES` and the
    `gitlab.com` rule stay in the binary, which the build-time `config show` runs) and
    `remote-reads = mkOption { type = nullOr bool; default = null; }`; `token-env` stays
    `nullOr` (its description: optional for `gitlab` from rev. 8, anonymous reads). Null keys
    are already dropped from the written file. Check cases: PT-C32's M-C part.
  - **M-R** (rev. 8.3, report item 11 ★, *owner* round 8; supersedes the free-form text below and PD61's first sentence): `[repo-remote-reads]` gets typed options: `mode` (`nullOr (enum [ "allow" "ask" "ask-once" "deny" ])`), `allow` and `deny` (`listOf` of a submodule `{ root :: str; origin :: nullOr str; reads :: nullOr (listOf (enum REMOTE_READ_SWITCHES)); hosts :: nullOr (listOf gitlabHost); }`). `listOf` definitions from several modules concatenate, as the exported module needs (PD60); a typo in `reads` fails at evaluation. Every new global key gets a typed option in the milestone that adds it (`verbosity`, `summary`, `trusted-groups`, `group-config-in-ci`, `trusted-registries`, `trust-gitlab-registry`, `send-followed-text`, each remote-read switch, `sources`), since the schema comparison of `nix/checks.nix` requires it. Check cases: PT-C33. The earlier text of this bullet (superseded): `[repo-remote-reads]` passes the free-form type unchanged (`mode` a string,
    `allow`/`deny` lists of attribute sets of strings and string lists are TOML values;
    `pkgs.formats.toml`'s `listOf` merge concatenates the lists of several modules, which
    the exported module relies on). No typed option (designer's call: no secret in it, one
    schema in the binary, validated at build time); the repo-only assertion list is
    unchanged; the `settings` description and example name it. Check cases: PT-C32's M-R part.
    The build-time `config show` runs without a home directory, so it finds no state file
    and prints no notice, and loads `root` lexically (§9.10). **Built** (branch `mr`, D243–D279; see §9.10 "As built").

(rev. 8.3, report items 1, 3–7, 32–36) milestone notes:
- **M-C**: `trusted-registries` gets `FLAG_EXCEPTIONS` `--trusted-registry` (PD64); `image-paths` parsed once at load and carried as `ImagePaths` in `PluginLayer`/`Effective`, no behaviour change (item 33); `config show` escapes a character with `c.is_control() || pin_core::term::is_invisible_format(c)` as `\uXXXX` (item 34; TOML still round-trips, K D117); `HostName` newtype (lowercased, validated, `:443` dropped) for `[hosts]` `registry` and `remote-reads`, `trusted-registries` and `canonical_host` (item 36).
- **M-G**: `Layers::GROUP` and the group-file refusal (PD65); `config.global-file` exception rows `PIN_TOOLKIT_GLOBAL_CONFIG`, `--global-config` (PD64); `GitlabEnv::primary_source() -> PrimarySource { Flag, Env, Global, GitlabUri, CiServerHost, Default }` in pin-core, printed by `config show` (item 35); `is_ci` (PD67) with the first use.
- **M-O**: registry row 33 with `quiet` (PD62); `PIN_TOOLKIT_DEBUG` parsed once (item 32; already planned above).
- **M-H**: the short trust paragraph of `SECURITY_NOTICE` (PD66).
- **M-R**: the typed `repo-remote-reads` options (item 11) and the exception rows `repo-remote-reads.mode` (item 3, PD64).

**Milestones**: one order for both designs, in V §15.1 (review M6): G1 → M-D → M-P → M-C →
M-O → (rev. 8) M-R → M-G → V1a … V1g (rev. 4: V1e is split into V1e-1 and V1e-2) → M-H, M-V optional last;
V2a (child pipelines) is planned after V1g. This document's acceptance scenarios per
milestone:

| Milestone | Scope here | Accepted by |
|---|---|---|
| M-D | §7 (the §7.1 constants of rev. 3; each later constant lands with the milestone that reads it, see the bullet above; rev. 5, review r4 L6; pure refactor) | PT-D1; snapshots unchanged. **Built** (branch `mdp`, D156–D160) |
| M-P | §5 (per-project config errors; no re-walk) | PT-P1–PT-P13. **Built** (branch `mdp`, D161–D182) |
| M-C | §8 without §8.7, §11.2–§11.4 for the global/env/CLI layers, `Trust`, `--pin`, old keys removed, `git::origin` (VD24); rev. 4: §11.2 step 3 restricted to the primary host and global `[hosts]` (H1), `pin.own` (PD45, repo layer), `registry_host::canonical_host` and the extended `PUBLIC_REGISTRIES` (PD47); rev. 6: `own-path-api` (§9.9, PD50; key, env, flag, the note); rev. 7: the migration of M4b-3's settings and their defaults, layers and `config show` lines (PD52); rev. 8: the global `[hosts]` keys `registry` (§11.2 step 2b, PD59) and `remote-reads` (§9.11, PD58; the host test for `own-path-api`), `token-env` optional; the Home-Manager module's typed host submodule gains `registry` and `remote-reads` (PD61, §17 bullet) | PT-C1–PT-C7, PT-C10–PT-C20, PT-C22 (`own-path-api` part), PT-C23, PT-C24, PT-C25 (`own-path-api` part), PT-C32 (M-C part). **Built** (M-C, branch `mc`, D183–D214) |
| M-O | §10 incl. §10.6 summary, `reason_class`, `warnings[].class` (rev. 7: both with `moved`; extends M4b-3's `-v`, §10.1) | PT-V1–PT-V12, PT-V14. **Built** (branch `mo`, D215–D242) |
| M-R (rev. 8) | §9.10: `[repo-remote-reads]` (mode, `allow`, `deny`; env, CLI; errors in group and repository files), the widening fold over every remote-read switch (rev. 8.1: over `REMOTE_READ_SWITCHES`, passed to the pure fold as a parameter, L4; only `own-path-api` exists yet; the others go through the same fold when V1e-1, V1e-2 and V1f add them), the `Terminal` seam, prompt, hint, state file, the notes and warnings; the HM module check case and README example (§17 bullet); README "Remote reads" residual-risk text (§12.3). Needs M-O (warning classes) and M-C (`git::origin`, the first switch). It defines the PD33 `CI` test if M-G has not; the group-file error and PT-C26's trusted-group variants land with M-G, which refuses the key in group files. (rev. 8, owner round 7 addition, PD60) `state export`, `state prune`, the `config show` notice, the hint's `state export` line, one renderer for hint and export; (PD61) the Home-Manager check cases for `[repo-remote-reads]` and the `settings` description | PT-C26–PT-C28 (group variants with M-G), PT-C29–PT-C31, PT-C32 (M-R part). **Built** (branch `mr`, D243–D279; deviations in §9.10 "As built" and the M-R close-out in the main spec §14.1) |
| M-G | §6 incl. `trusted-groups`, CI rule, list replacement, owner check; trust keys from the group layer (§11.6); rev. 4: global config in CI (PD44, `--global-config`), loose project's root file as group layer (PD46), `pin.own` from the group layer | PT-G1–PT-G16 |
| M-H | §12 help, man page, Nix, README | PT-H1–PT-H4 |
| M-V | §8.7 (optional, last) | PT-C8, PT-C9 |
| V1d, V1e-1, V1e-2, V1f (V §15.1; rev. 6) | §8.10 `[pin.resolve-anyway]` (V1d); the A3 note line (V1d, rendered by M-O's notes); `api-includes`, `api-sources` (V1e-1); `check-upstream` off and global (V1e-2); `api-downstream` (V1f); (rev. 8) each read's §9.11 host test and its switch through M-R's gate, in the milestone that adds the read | PT-C21 (V1d), PT-V13 (V1d), PT-C22 (the switch of each milestone), PT-C25 (the read of each milestone) |

## 18. Amendments on acceptance

| Where | Change |
|---|---|
| rev. 8.3.1 (review r83) | spec D71 / §9 network: remote reads (P §9.9) are made with redirects off, a 3xx is `project moved` (PD71), the core lookups keep D71; one project-path parser for every remote read, matched and sent (PD70); `config show` prints the implied `remote-reads = true` of a `remote-read-paths` entry; README "Remote reads": other multi-tenant hosts, namespace re-registration, `project moved` (see the Rev. 8.3.1 change log) |
| rev. 8.3 (open questions answered) | verbosity registry row (M-O), exception rows and flag pairs, `Layers::GROUP`, `SECURITY_NOTICE` at M-H, `is_ci`, `--global-config` under `--no-config`, typed Home-Manager options (M-R), milestone notes of items 32–36 (see the Rev. 8.3 change log) |
| rev. 8.2 (K alignment) | kebab names, `--no-config` skips global, registry defaults, TOML `config show`, no old-key pointer, class column and rule, TRUST_NOTICE widened, CI gitlab-host rule (see the Rev. 8.2 change log) |
| spec §6.3 | project definition, discovery, per-project globs (§5) |
| spec §6.4 | per-project lines; JSON `projects`, `warnings` (with `class`, rev. 7: including `moved`), `reason_class` (rev. 7: including `moved`) |
| spec §6.5 | project config errors are per-project (exit 2 at the end) |
| spec §6.6 | `-q`, `-v`, `--pin` (replaces `--kind`), `--no-follow`, `--no-variables` (variable design), `--no-summary`, `--trusted-registry`, `--send-followed-text`, `--group-config-in-ci`, (rev. 4) `--global-config`, `--check-upstream`, (rev. 6) `--api-includes`, `--api-sources`, `--api-downstream`, `--own-path-api`, hidden `man`; (rev. 7) `--accept-moved` and `-v` as M4b-3 builds them; (rev. 8) `--repo-remote-reads MODE`; subcommands `state export [--format toml\|nix] [--all]` and `state prune` (PD60); the `config show` notice line |
| spec §6.7 / D66 | verbosity levels; `policy` debug line; end-of-run summary |
| spec §7.1 | group layer; list replacement between file layers; `[pin]` replaces `[update]`, `[release_age]` (rev. 7: including M4b-3's `releases`/`undated`, as `release-age-releases`/`release-age-undated`), `kinds`; (rev. 7; rev. 8.2: `[moved-tags]`) `[moved_tags]` in the group and repository layers (PD52); global keys `verbosity`, `summary`, `trusted-groups`, `group-config-in-ci`, `send-followed-text`; `trusted-registries`, `trust-gitlab-registry`; (rev. 4) `pin.own`, `[plugins.gitlab-ci] check-upstream`; (rev. 6) `[pin.resolve-anyway]`, `[plugins.gitlab-ci] api-includes`/`api-sources`/`api-downstream`, `own-path-api`, `check-upstream` also global and off by default; env vars of §11.6 in `KNOWN_VARS` (rev. 4: `PIN_TOOLKIT_GLOBAL_CONFIG`, `PIN_TOOLKIT_CHECK_UPSTREAM`; rev. 6: `PIN_TOOLKIT_API_*`, `PIN_TOOLKIT_OWN_PATH_API`; rev. 8: `PIN_TOOLKIT_REPO_REMOTE_READS`); (rev. 8) global `[repo-remote-reads]` (`mode`, `allow`, `deny`), the remembered-answers state file `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`, global `[hosts]` keys `registry` and `remote-reads`, `token-env` optional for `kind = "gitlab"` |
| spec §7.3 | group lookup (`trusted-groups`, CI rule), owner and symlink check; trust model §11; (rev. 4) global config not read in CI unless named (PD44); public-registry list is a typo guard (PD47); (rev. 8) a repository may turn remote reads on, gated by the personal `[repo-remote-reads]` (PD56, PD57), remote reads only to allowed hosts (PD58), the residual risk R18 |
| spec §8 (packaging) | man page in the package and the dist tarball; (rev. 8, PD61) the Home-Manager module's typed host keys `registry` and `remote-reads` (M-C) and its `settings` description naming `"repo-remote-reads"` (M-R) |
| spec §14.1 | carry-overs resolved: debug parsed once; `show.rs` plugin defaults; explicit path config; `config show` round-trip (rules) |
| README | Usage in a repo (group folders, `trusted-groups`); Configuration (group config, `[pin]`, defaults block); `config show`; Environment table; Debugging → Verbosity and summary; caveat for `variable-part`; "Leak guard"; "Trust settings"; submodules; (rev. 8) "Remote reads" with the gate, the hosts and the residual risk (§12.3), `[hosts] registry`, keeping answers in the configuration (`state export`, `state prune`) |

## 19. Deferred (rev. 3)

| Item | Reason | Revisit when |
|---|---|---|
| `config show [PATH]` (PD14) | review M10 d: not requested by the owner; `cd PATH` does it | a user asks |
| Per-project `walk.gitignore` re-walk (PD4) | review M10 d: second walker pass for a rare setting; a warning covers it | a nested project needs its own value from a group run |
| `style = version` converting floating tags by digest match (rev. 2 §8.7 steps 3–5, `VERSION_PROBES`) | review M10 b: tag lists and up to 10 HEADs per image, Docker Hub limits | the owner asks for `version` on floating tags |
| `style = version` finding a tag for a branch or floating component (PN5) | policy Q4: skip | — |
| Group folders outside `$HOME` (`PIN_TOOLKIT_GROUP_ROOT`) | policy Q3 | server group folders are needed |
| (MG T38, §L L7) Home-Manager store links for group files: a narrow exception to D542 for a link into `/nix/store` (root-owned content passes the owner test, PD11) | D542: `home.file` has no copy mode (home-manager #3090); the README documents `home.activation` instead | an owner asks for HM-managed group files; then a small follow-up milestone with its own security review |
| A CLI flag for `trust-gitlab-registry` | standing choice; env covers a one-off run | asked for |
| A `summary` object in JSON | derivable from `reason_class` and `warnings` | a consumer needs it |
| (rev. 4) A `public-registries` override (add or remove hosts of `PUBLIC_REGISTRIES`) | policy Q9 recommendation: the list is a typo guard; an override adds a surface without an owner request | a user hits a public registry missing from the list, or a private one wrongly on it |
| (rev. 4) `pin.own` from the global config, env or CLI | PD45: personal runs use `--trusted-registry` | a user needs `own` without trust on a personal run |
| (rev. 6) A CLI flag or env for `[pin.resolve-anyway]` (e.g. `--resolve-anyway CASE`) | PD48: one surface; `--dry-run` with a file edit shows the effect | a user needs a one-off run |
| (rev. 6) One shorthand that turns every remote read on (e.g. `--remote`, `PIN_TOOLKIT_REMOTE`) | not asked for; five explicit switches say what is read | CI recipes need more than one switch routinely |
| ~~(rev. 6) `registry` in the global `[hosts."<gitlab host>"]` for an offline own path~~ | (rev. 8) designed: §11.2 step 2b, PD59 (owner O-2 = yes) | — |
| (rev. 8) Env and CLI for the remote-read host allow-list (e.g. `PIN_TOOLKIT_REMOTE_READ_HOSTS`, `--remote-read-host H`, adding to it) | PD58, designer's call: global only, like all of `[hosts]`; a CI job names a global config (PD44) | CI recipes need another host routinely without a global config file |
| (rev. 8) A list of read kinds per host (`remote-reads = ["api-includes"]`) | PD58: the switches choose kinds; a boolean per host | a user needs a kind on one host but not on another |
| (rev. 8.1, review r8 L7) Root prefixes for declarative entries (an `allow` entry for every checkout below a folder, like mise's `trusted_config_paths`), so worktrees and moved checkouts need no new answer | identity is (canonical root, origin) by design (PD57); a prefix trusts every future clone below the folder, a second trust rule beside `trusted-groups`; stale entries are marked by `state export` (PD60) | users with many worktrees ask for it |
| (rev. 8.3, report item 26) Worktree identity by the main repository's git directory (a `root` half for linked worktrees: `$GIT_COMMON_DIR` from git-worktree, checked by the back-link `$GIT_COMMON_DIR/worktrees/<n>/gitdir`, so a forged `.git` file cannot claim a trusted clone's answers) | root prefixes are deferred (PD57, L7); the option is recorded so a later decision starts from it; the owner's `ask-once` with many worktrees would trigger it | the owner uses `ask-once` with many worktrees (the owner's repositories use `.worktrees/`) |
| (rev. 8.3, report item 37) A `walk.root` config default | CLI only (`--repo-root`, D62); P's per-repository projects (§5) cover most of its use | a user asks for it |
| (rev. 8.3, report item 38) A `doctor` subcommand (read-only self-check of the layers found and loaded, remembered answers) | the group layer and the state file are half of what it reports; `config show` covers most of the rest | M-G and M-R are built; then a thin command over the two |
| (rev. 8) A `state forget` subcommand (rev. 8 first called it `config forget`) that removes a remembered answer the configuration does not hold | PD57: deleting the entry or the file is enough; (PD60) `state export --all` lists the entries and `state prune` removes those the configuration holds | users ask for it |

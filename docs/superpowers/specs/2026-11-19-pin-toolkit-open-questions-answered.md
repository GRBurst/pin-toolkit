# pin-toolkit: open questions answered — configuration and variable resolution (2026-11-19)

Scope: every still-open question of the **configuration** topic (milestone K, merged on `main`
at `a0a1912`) and the **variable resolution / projects-policy** topic (designs V and P, rev. 8.2,
branch `vars` at `3ba9ed3`). Each item was checked against the code on `main` (`a0a1912`).

Labels:

- **decidable by us** — the recommendation is final unless the owner vetoes it.
- **needs owner** — only where the answer changes what gets built and is a matter of taste or
  policy that we cannot settle from the owner's earlier answers.
- **closed by code** — the code on `main` already decides it; the item only needs a note in the
  design.

Result: **40 items**. 4 are closed by code, 36 are decidable by us, **0 need the owner**.
Items 1–7, 10, 11 and 26 need design text changes (listed at the end; items 3, 4, 6, 10 and 11
change what gets built); the rest confirm the design. Items worth an owner glance (veto
candidates) are marked ★.

## 0. Background (what the documents say, in short)

**K — config consolidation (built, `main`).** Plan `docs/plans/k-config-consolidation.md`, spec
decisions D100–D131 in `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`. One settings
registry, `pin_core::keys::KEYS` (`crates/pin-core/src/keys.rs`), holds per key: name, env
variable, flags, kind with bounds, default, the **layers** that may set it, a **security class**
and a merge rule. `--help`, `config show`, the JSON schema, the README tables and the
Home-Manager check are derived from it or tested against it. Facts used below:

- Layers are a bit set with four members only — `GLOBAL`, `REPO`, `ENV`, `CLI`
  (`keys.rs:75-91`). There is no group layer yet.
- Classes (`keys.rs:94-105`): `-` none · `R` resource cap · `C` credential binding · `T` trust ·
  `L` leak-capable (sends a request or text somewhere) · `P` supply-chain guard.
- Leaf rule (K D103): "env = `PIN_TOOLKIT_` + SCREAMING(leaf), prefixed by the table for
  `moved-tags`; flag = `--leaf`, bools `--x`/`--no-x`; exceptions listed in §D.2". Exceptions
  live in `FLAG_EXCEPTIONS` and `ENV_EXCEPTIONS` (`keys.rs:232-241`) and are enforced by the tests
  `env_follows_leaf_rule` and `flags_follow_leaf_rule` (`keys.rs:950`, `:979`).
- Bool flags come in pairs, last wins (K D113, clap `overrides_with`, `cli.rs:93-136`).
- Echo rule (K orchestrator decision 19): "NAMES may be echoed (config keys, plugin/kind ids, helm
  alias names, host keys that passed host validation), VALUES never (anything on the right of
  `=`, env values, flag values that are not names)".
- Home-Manager module (K D119): "typed options for the closed global set, no freeformType";
  `nix/checks.nix:104-106` fails when the module's option names differ from the committed global
  schema.

**V — variable resolution design** (`docs/superpowers/specs/2026-11-12-variable-resolution-design.md`):
pins images that a GitLab CI file writes through variables (`image: $REG/app:$TAG`), by reading
the definitions, following includes (local sibling checkouts first; remote reads only when a
switch is on) and pinning at the definition. Decisions VD1–VD73.

**P — projects, group config, pinning policy, trust and verbosity design**
(`docs/superpowers/specs/2026-11-12-projects-policy-design.md`): every git repository is a project;
a trusted **group** config (a `.pin-toolkit.toml` in a folder above several repositories) sits
between global and repository layers; `[pin]` rules; trust lists (`trusted-registries`); remote
reads off by default, one switch each (`api-includes`, `api-sources`, `api-downstream`,
`check-upstream`, `own-path-api`); a personal **gate** `[repo-remote-reads] mode = allow | ask |
ask-once | deny` for switches a repository file turns on; a per-host allow-list
`[hosts."<h>"] remote-reads`; verbosity levels and an end-of-run summary. Decisions PD1–PD61;
milestones M-C, M-O, M-R, M-G, M-H, then V1a…V1g (V §15.1).

**Rev. 8.2** aligned V/P with K (`.superpowers/sdd/2026-11-12-variables/design-r82-k-changes.md`)
and left items (a)–(g) open (notes.md, "Rev 8.2 … open items"). V §18 and P §16 list the
designer's calls of rev. 8 "for the owner's veto".

## Summary table

| # | Item | Recommendation | Label |
|---|---|---|---|
| 1 | (a) verbosity values and layers | P wins: `quiet\|default\|verbose`, global key, `-q`; K row 33 grows at M-O | decidable |
| 2 | (b) repository ✓ for T/L keys (O-R1) | keep ✓; each one is already bounded; reword the class-rule paragraph | decidable |
| 3 | (c) names off the leaf rule | registry exceptions for `repo-remote-reads.mode`, `trusted-registries` flag, `config.global-file`; bool switches get `--x/--no-x` pairs | decidable |
| 4 | (d) P/V keys not in the registry | rows land with their milestone; add a `GROUP` layer bit; defaults stay in `keys` | decidable |
| 5 | (e) one help notice | keep the built name `SECURITY_NOTICE`; append a short trust paragraph at M-H | decidable |
| 6 ★ | (f) CI signal | one `is_ci()` = `CI` truthy **or** `CI_SERVER_HOST` set; `gitlab-host` rule stays on `CI_SERVER_HOST` | decidable |
| 7 | (g) `--global-config` with `--no-config` | ignored, not read, not checked (as `--config` today) | decidable |
| 8 | release-age classes | `releases` = L, `undated` = P | closed by code |
| 9 | `defaults_match_registry` | built | closed by code |
| 10 | value echo in V's texts | `sources` notes name the entry, not its URL or directory | decidable |
| 11 ★ | Home-Manager after K (V call 9, PD61) | typed options for every new global key incl. `repo-remote-reads` | decidable |
| 12 | gate decides only what the repository widens | keep | decidable |
| 13 | declarative entries before the mode | keep | decidable |
| 14 | identity (root, origin) and cover | keep | decidable |
| 15 | state file handling | keep | decidable |
| 16 | prompt defaults to "no" | keep | decidable |
| 17 | host allow-list is a boolean | keep | decidable |
| 18 ★ | primary GitLab host allowed by default | keep | decidable |
| 19 | no env/CLI for the host allow-list | keep deferred | decidable |
| 20 | `token-env` optional | keep | decidable |
| 21 | `registry` key validation and order | keep | decidable |
| 22 | `$CI_REGISTRY` from the derived path (revises VD21) | keep | decidable |
| 23 | use-site pins: no new switch | keep | decidable |
| 24 | `state export` / `state prune` | keep | decidable |
| 25 | VD68's meaning of "found" | keep | decidable |
| 26 | root prefixes deferred (worktrees) | keep deferred; record the common-git-dir option | decidable |
| 27 | gate's note/warning split | keep | decidable |
| 28 | older calls PD48–PD55 | keep | decidable |
| 29 ★ | `gitlab-host` ignored in CI (D109, decision 20) | keep | decidable |
| 30 | helm alias names unrestricted | keep (Helm only forbids `/`) | decidable |
| 31 | `npm_` not a secret prefix | keep | decidable |
| 32 | `PIN_TOOLKIT_DEBUG` parsed twice | fix at M-O (already in P §10.1) | decidable |
| 33 | `image-paths` parsed twice | parse once at load, with M-C | decidable |
| 34 | `config show` and bidi characters | escape them as `\uXXXX` | decidable |
| 35 | `Loaded::env_primary` duplicates the precedence | pin-core exposes the source | decidable |
| 36 | host names as plain strings | `HostName` newtype with M-C | decidable |
| 37 | `walk.root` config default | keep CLI only | decidable |
| 38 | `doctor` subcommand | stays unscheduled until M-G and M-R | decidable |
| 39 | helm-repo `password-env = "CI_JOB_TOKEN"` | refused | closed by code |
| 40 | `--only` with `run = false` silent | notice printed | closed by code |

---

## 1. K alignment (rev. 8.2 open items and reviewer leftovers)

### 1. Verbosity values and layers (rev. 8.2 item a) — decidable by us

**What it is.** P §10.1 (rev. 8.2):

> | `quiet` | `-q`/`--quiet`; `PIN_TOOLKIT_VERBOSITY=quiet`; global `verbosity = "quiet"` |
> …
> `verbosity` folds like `json`: `default < global < env < cli`; global config only (PD25:
> output is a personal preference, as `json`). Values `quiet|default|verbose`; `debug` is not
> accepted (D66)

K §D.1 row 33: `` | 33 | `verbosity` | VERBOSITY | --verbose (-v) | default|verbose · default | E C | - | last | ``.
The reviewer (design-r82-k-changes.md, conflict 0 a): "P uses `quiet`/`default`/`verbose`/`debug`
and a global layer; K row 33 is `default|verbose`, layers E C."

**Code on main.** `keys.rs:659-668`: `Kind::Enum(&["default", "verbose"])`, layers `E.or(C)`,
flag `--verbose`, `Show::Comment`. `config/mod.rs:52-58`: "`-v`/`--verbose`,
`PIN_TOOLKIT_VERBOSITY` (M4b-3, D81): two of the projects-policy design's levels; no file key."
So K built M4b-3's subset on purpose; it did not decide against P.

**Answer.** P's design is the target. At M-O the registry row becomes
`Kind::Enum(&["quiet", "default", "verbose"])`, layers `G E C`, flags `["--verbose", "--quiet"]`
(`-v`, `-q` as shorts), `Show::Value`; the literal test lists `FILE_KEYS` (`keys.rs:823`) and the
HM option list gain `verbosity`. P §10.1 already says M-O extends M4b-3's code "rather than adding
a second set".

**Why.** The owner asked for the levels ("Owner also wants verbosity levels (quiet / default /
verbose / debug)", notes.md round 2). A global key for an output preference is common: cargo has
`term.quiet` and `term.verbose` in its config file, with `CARGO_TERM_QUIET` and the `--quiet` flag
overriding it. Registry checks still hold: `flags_follow_leaf_rule` only checks the second flag of
a **bool** pair, and `verbosity` is already a `FLAG_EXCEPTIONS` entry.

**Alternatives.** Keep K's two values (drops the owner's `quiet`); env/CLI only (no personal
default, unlike `json`).

**Proof.** `crates/pin-core/src/keys.rs:232-238, 659-668`; `crates/pin-toolkit/src/config/mod.rs:52-58`;
cargo config reference, <https://doc.rust-lang.org/cargo/reference/config.html> ("term.quiet Type:
boolean Default: false Environment: CARGO_TERM_QUIET … Specifying the --quiet flag will override
and force quiet output").

### 2. Repository-file ✓ for T and L keys (rev. 8.2 item b, O-R1, PD40) — decidable by us

**What it is.** P §11.6 class rule (rev. 8.2): "Cells that are ✓ in a repository file for a `T`
or `L` key (`pin.own`, the URL `sources`, `release-age-releases`, `check-upstream`, the `api-*`
switches) are accepted under PD40 and **not** gated by the class; they are open question O-R1 …
a `C`, `T` or `L` key in a repository file is a choice that the repository makes for every run
that reads it, so those cells stay ✗ unless the gate or the per-host check of §9.10 and §9.11
applies." Question: should a repository file be refused for these keys because of their class?

**Answer.** Keep the ✓ cells. Each key is already bounded by something other than its class:

| Key | Class | What bounds it |
|---|---|---|
| `check-upstream`, `api-includes`, `api-sources`, `api-downstream`, `own-path-api` | L | a repository `true` passes the personal gate (P §9.10, PD56) and every read goes only to allowed hosts (P §9.11, PD58) |
| `[plugins.gitlab-ci.sources]` URLs | L | used only with `api-sources` on (V S64: "`sources entry … is not used (api-sources = false)`"), so the gate and host check apply; a repository URL serves only the repository's own includes (VD59) |
| `pin.release-age-releases` | L | default `true`; a repository can only turn it **off**, which sends nothing. Built: `keys.rs:535-544` (layers `RE`, `Class::Leak`, `.guard()`), so an env/CLI value weaker than the files is named on stderr (D128) |
| `pin.own` | T | makes a location `own` for rule matching only; "never a safe destination" (PD45), so it trusts nothing |

Reword the paragraph: "The class says what a setting can do; the layer cells decide who may set
it. A repository ✓ on a `T` or `L` key is allowed only where another check bounds it (table
above); O-R1 is closed."

**Why.** The class rule exists so that a cloned repository cannot widen trust or reach. For each
key the widening is already gated, host-limited or impossible. Refusing them would break the
owner's O-3 answer ("YES, the repository's own .pin-toolkit.toml may turn on the remote reads",
notes.md round 7).

**Alternatives.** Refuse every `T`/`L` key in repository files (contradicts O-3); gate
`pin.own` too (it trusts nothing, so a prompt would ask about nothing).

### 3. Env and flag names that do not follow the leaf rule (rev. 8.2 item c) — decidable by us

**What it is.** design-r82-k-changes.md conflict 0 (b): "K §D.2 needs exceptions for
`PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads` and `--trusted-registry`; P says 'the
exceptions of K §D.2' but K has none for them."

**Code on main.** Only one env exception exists: `ENV_EXCEPTIONS = [(config.repo-file,
"PIN_TOOLKIT_CONFIG")]` (`keys.rs:241`). Flag exceptions: `moved-tags.accept`, `verbosity`,
`config.repo-file`, `plugins.<id>.kinds.<kind>`, `plugins.gitlab-ci.image-paths` (`keys.rs:232-238`).
`every_global_arg_is_registered` (`cli.rs:495`) fails for any flag not in `KEYS`.

**Answer.** Add these rows to the exception lists when the keys are built:

| Key (registry name) | Leaf rule would give | Design wants | Fix |
|---|---|---|---|
| `repo-remote-reads.mode` | `PIN_TOOLKIT_MODE`, `--mode` | `PIN_TOOLKIT_REPO_REMOTE_READS`, `--repo-remote-reads` | `ENV_EXCEPTIONS` + `FLAG_EXCEPTIONS` (M-R) |
| `trusted-registries` | `--trusted-registries` | `--trusted-registry` (repeatable) | `FLAG_EXCEPTIONS` (same as `image-paths` → `--image-path`); env `PIN_TOOLKIT_TRUSTED_REGISTRIES` already follows the rule (M-C) |
| `config.global-file` | `PIN_TOOLKIT_GLOBAL_FILE`, `--global-file` | `PIN_TOOLKIT_GLOBAL_CONFIG`, `--global-config` | both exception lists (M-G), same pattern as `config.repo-file` → `PIN_TOOLKIT_CONFIG`/`--config`. **Not in the designer's list.** |

The other P/V names follow the rule as they are (`PIN_TOOLKIT_API_INCLUDES`, `…_CHECK_UPSTREAM`,
`…_OWN_PATH_API`, `…_SUMMARY`, `…_TRUST_GITLAB_REGISTRY`, `…_SEND_FOLLOWED_TEXT`,
`…_GROUP_CONFIG_IN_CI`, `…_FOLLOW`, `…_VARIABLES`).

Second part, also not in the list: P's **presence-only** bool flags (`--check-upstream`,
`--api-includes`, `--own-path-api`, `--send-followed-text`, `--group-config-in-ci`, `--no-summary`,
`--no-follow`, `--no-variables`) become K-style **pairs** (`--check-upstream`/`--no-check-upstream`,
`--summary`/`--no-summary`, `--follow`/`--no-follow`, …). Example: a repository sets
`check-upstream = true`; `pin-toolkit --no-check-upstream` turns it off for one run, like
`PIN_TOOLKIT_CHECK_UPSTREAM=0` already does.

**Why.** The exception lists are the registry's own mechanism and are tested both ways. Pairs are
K's rule (D113, owner-approved one-go rename O3); `flags_follow_leaf_rule` requires the first flag
to be `--{leaf}` unless excepted, so a lone `--no-summary` would fail it.

**Alternatives.** Rename keys so the leaf works (`repo-remote-reads-mode = …` at top level): an
uglier file format and it breaks the `[[repo-remote-reads.allow]]` blocks of `state export`;
`PREFIXED_TABLES` for `repo-remote-reads` gives `PIN_TOOLKIT_REPO_REMOTE_READS_MODE`, longer
than the design's name and still needs a flag exception.

**Proof.** `crates/pin-core/src/keys.rs:229-241, 950-994`; `crates/pin-toolkit/src/cli.rs:93-136, 495-510`.

### 4. P/V keys that are not in the registry yet (rev. 8.2 item d) — decidable by us

**What it is.** design-r82-k-changes.md conflict 0 (c): "Many P/V keys are absent from K §D.1 …:
`trusted-registries`, `trust-gitlab-registry`, `send-followed-text`, `trusted-groups`,
`group-config-in-ci`, `summary`, `check-upstream`, `api-includes`, `api-sources`, `api-downstream`,
`own-path-api`, `sources`, `--global-config`, `[repo-remote-reads]`, `[hosts] remote-reads`/`registry`;
their registry rows must come with the classes of P §11.6." Conflict 3 adds `pin.own`,
`[pin.resolve-anyway]`.

**Answer.** Each row lands in `KEYS` with the milestone that builds the key (P §7.1 already says
so: "added, in the milestone that builds it, to `KEYS` …, to the generated schema, to the
Home-Manager option …, and to the README settings table"), with the class and layers of P §11.6.
Three things the designs do not say yet:

1. **A group layer bit.** `Layers` has no `GROUP` (`keys.rs:75-91`), and `repo::global_only()`
   derives "global-only" as `GLOBAL ∧ ¬REPO` (`config/repo.rs:20-34`). With that rule
   `trusted-registries` (global, group, env, CLI; not repo) would be called "a global-only key" in
   a **group** file, where P allows it. M-G adds `Layers::GROUP`; group files refuse keys without
   `GROUP`, repository files keys without `REPO`, each with the P §6.3 message for its class.
2. **Literal tests move with each row.** `env_names_are_the_known_set` asserts exactly 28 env
   names (`keys.rs:890-926`) and `file_keys_are_the_renamed_set` a literal list (`keys.rs:823-877`);
   each milestone updates them in the same commit (that is their purpose: a new name is a
   reviewed change).
3. **Defaults have one home.** The owner rule is "all defaults must be defined centrally … one
   place/module" (notes.md round 2). After K that place is `pin_core::keys` (a `DEFAULT_*`
   constant or the row's `Dflt`). P §7.1's `defaults.rs` should only re-export typed views of
   those (`pub const SUMMARY: bool = keys::DEFAULT_SUMMARY;`) and hold data that is not one key
   (`RULES`, `PUBLIC_REGISTRIES`, `RESOLVE_ANYWAY`, per-plugin `files`). The built drift test
   (item 9) catches any literal that disagrees.

**Why.** One source for names and defaults is K's point (D100); adding rows early would ship
settings with no effect.

**Alternatives.** Add all rows now as "reserved" (a user could set keys that do nothing); keep
`defaults.rs` literals as a second source (two places, against the owner rule).

### 5. One help notice constant (rev. 8.2 item e; also V §18 call 11) — decidable by us

**What it is.** design-r82-k-changes.md conflict 1: "K §F.4 sets `after_help(SECURITY_NOTICE)` and
does not mention `TRUST_NOTICE`; P §12.1 (rev. 8.2) widens `TRUST_NOTICE` and keeps one constant
… Main to say which name and whether `after_help` keeps the trust text." V §18 call 11 still says
"The `--help` trust notice stays as it is (P §12.1)" — that contradicts P §12.1 rev. 8.2.

**Code on main.** `cli.rs:235-244` `pub const SECURITY_NOTICE` (the credential model, ends
`See https://github.com/GRBurst/pin-toolkit#security`), `cli.rs:251 .after_help(SECURITY_NOTICE)`,
test `help_ends_with_security_notice` (`cli.rs:538-549`).

**Answer.** Keep the built name `SECURITY_NOTICE` as the one constant. At M-H, append P's trust
paragraph in a short form (who gets followed text, group configs only in `trusted-groups`, the CI
rule) and end with one link line naming README "Security", "Leak guard" and `pin-toolkit(1)`.
Set it as `after_help` only: clap shows `after_help` for `--help` too when `after_long_help` is
unset, and `clap_mangen` renders it into the man page. Correct V §18 call 11 to point here.

**Why.** The name is built and tested; "security" covers both credentials and trust; renaming
would churn tests for nothing. The owner asked for "a short notice" in `--help` and the man page
(notes.md round 3), so the merged text should stay near 12–15 lines.

**Alternatives.** Two constants (two texts drift; one may be missing from the man page);
rename to `TRUST_NOTICE` (churn).

**Proof.** clap `Command::after_help`: "If `Command::after_long_help` is not specified, this
message will be displayed for `--help`" (<https://docs.rs/clap/latest/clap/struct.Command.html>);
`clap_mangen/src/render.rs`: `fn after_help` renders
`cmd.get_after_long_help().or_else(|| cmd.get_after_help())`
(<https://raw.githubusercontent.com/clap-rs/clap/master/clap_mangen/src/render.rs>).

### 6. ★ CI detection: `CI` or `CI_SERVER_HOST` (rev. 8.2 item f) — decidable by us

**What it is.** design-r82-k-changes.md conflict 2: "K decision 20 (M1) keys the `gitlab-host`
rule on `CI_SERVER_HOST`; P §6.1 item 6 keys group and global-file skipping on `CI` (unset, empty,
`false`, `0`). … Review M8 asked for one `is_ci()` rule. Owner/main to choose."

**Code on main.** Only the `gitlab-host` rule exists: `config/mod.rs:626`
`if non_empty("CI_SERVER_HOST") { ignored_gitlab_host = layer.gitlab_host.take(); }`. Nothing
reads `CI` yet (`grep '"CI"' crates` finds nothing outside tests). The README already says "In a
CI job (`CI_SERVER_HOST` set) the global file's `gitlab-host` is ignored" (README.md:1014).

**What GitLab sets.** Every GitLab job gets `CI` ("Available for all jobs executed in CI/CD.
`true` when available"), `GITLAB_CI` (same text) and `CI_SERVER_HOST` ("The host of the GitLab
instance URL, without protocol or port"). GitHub Actions also sets `CI` ("Always set to true"),
but no `CI_SERVER_HOST`.

**Answer.** One predicate, used by every "are we in CI" decision (global and group files,
`trusted-groups`, the prompt, the state file, `state export`/`prune` refusal):

```rust
/// A CI job: `CI` set and not empty, `false` or `0` (PD33), or `CI_SERVER_HOST` set (GitLab).
pub fn is_ci(env: &BTreeMap<String, String>) -> bool
```

The `gitlab-host` rule keeps its own test on `CI_SERVER_HOST`, because it needs that **value**
(the host that replaces the file's host). Since `CI_SERVER_HOST` set ⇒ `is_ci`, the two rules can
never disagree in the unsafe direction (a default-path global file read while its `gitlab-host` is
dropped). `config show` prints `# ci = true  # CI` or `# ci = true  # CI_SERVER_HOST`.

**Why.** The two signals answer two questions: "is this a CI job" (generic, every CI sets `CI`)
and "which GitLab owns this job's token" (GitLab only). Counting `CI_SERVER_HOST` as CI errs toward
CI, the safe side PD33 already chose ("erring toward CI is the safe side"), and matches the README
wording. The owner's words "CI=true" still hold.

**Alternatives.** Two independent rules (status quo: a local shell with `CI_SERVER_HOST` exported
reads the global file but drops its host — odd); `CI` only for everything (the `gitlab-host` rule
needs the host anyway); `CI_SERVER_HOST` only (misses GitHub Actions and other CI where a shared
runner home is the threat).

**Proof.** <https://docs.gitlab.com/ci/variables/predefined_variables/>;
<https://docs.github.com/en/actions/reference/workflows-and-actions/variables>;
`crates/pin-toolkit/src/config/mod.rs:615-655`.

### 7. `--global-config` together with `--no-config` (rev. 8.2 item g) — decidable by us

**What it is.** design-r82-k-changes.md conflict 4: "Design and current code: ignored (the global
file is not read at all). K's plan does not say it. Confirm with owner (O1 implies it)." P §6.5
(rev. 8.2): "`--no-config` …: no global, group and repo layer for any project. `--config F`,
`PIN_TOOLKIT_CONFIG` and `--global-config G` are then not read either".

**Code on main.** `--no-config` already wins silently over `--config` and `PIN_TOOLKIT_CONFIG`:
`repo_layer` returns `None` before it looks at `cli.opts.config` (`config/mod.rs:676-680`), and
`global_layer` returns `None` first (`:657-660`). `repo_bypassed` names `--no-config` as the source
of the bypass warning (`:558`).

**Answer.** `--global-config`/`PIN_TOOLKIT_GLOBAL_CONFIG` under `--no-config`: not read, and a
missing file is **not** an error (nothing is loaded). `config show` prints
`# config.global-file = none  # --no-config`.

**Why.** Owner O1: "keep today's behaviour (`--no-config` skips global AND repo)". One rule for
every file-naming input; a CI job usually sets `PIN_TOOLKIT_GLOBAL_CONFIG` for all jobs, so a
one-off `--no-config` run must not fail on it.

**Alternatives.** clap `conflicts_with` (exit 2): catches the flag but not the env twin, so the
rule would differ by source.

### 8. Classes of the release-age keys (rev. 8.2 conflict 0 e) — closed by code

**What it is.** "`release-age-undated` is class P in K; the table now says `L (releases), P
(undated)`."

**Code on main.** `keys.rs:535-544` `pin.release-age-releases`: `Class::Leak` plus `.guard()`;
`keys.rs:545-553` `pin.release-age-undated`: `Class::Guard` (= P). P §11.6 matches. Nothing to do.

### 9. Drift test `defaults_match_registry` (rev. 8.2 conflict 0 f) — closed by code

**What it is.** notes.md: "New K requirement from review: drift test `defaults_match_registry` for
defaults not yet read from keys::DEFAULT_*."

**Code on main.** `crates/pin-toolkit/tests/readme_keys.rs:236-303` (K decision 21 f): `config
show` with no config prints each registry default; README `# default` lines and HM `(default …)`
texts equal the registry. P §7.1's sentence "a requirement added to K for the builder" can say
"built (K.T19c f)".

### 10. Values echoed by V's diagnostics (rev. 8.2 conflict 5) — decidable by us

**What it is.** design-r82-k-changes.md conflict 5: "V was checked for names and examples, not for
every diagnostic text … Not verified line by line." V's change log R8.2-6 claims: "V's new
diagnostics print names only …; none prints a value from a file or env."

**Finding.** Two V texts print a config **value**: S64's note ``sources entry teama/ci-lib:
https://gitlab.example.com/teama/ci-lib is not used (api-sources = false)`` (the URL is the right
side of `=` in `[plugins.gitlab-ci.sources]`) and S32's warning ``sources entry teama/ci-lib:
<dir> is not a checkout of teama/ci-lib``. Under K decision 19 ("VALUES never (anything on the
right of `=` …)") both break the rule; a URL with a pasted credential would reach the log.

**Answer.** Name the entry and its layer, not the value:
`sources entry teama/ci-lib (global config) is not used (api-sources = false)` and
`sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib`. `config show` still
shows the value when the user asks. Also validate `sources` URLs like helm aliases (K D108: no
userinfo, query or fragment). Fix R8.2-6 and S32/S64 in V at V1e-1.

**Why.** One echo rule for every message; `config show` is the place to see values.

**Alternatives.** Echo URLs after validation (as validated host keys are echoed): a `sources`
URL is not a host name, and paths can hold user names; simpler to keep the K rule.

### 11. ★ Home-Manager after K: no free-form `settings` (V §18 call 9, PD61) — decidable by us

**What it is.** V §18 call 9: "`\"repo-remote-reads\"` stays in the free-form `settings`, with
check cases in M-R. Rejected: a typed `remoteReads` option". P PD61: "`[repo-remote-reads]` uses
the free-form `settings` (no typed option)".

**Finding (surprising).** K removed the free-form type. K D119: "HM: typed options for the closed
global set, no freeformType". `nix/hm-module.nix:105-139`: `settings` is a submodule with only
`json`, `concurrency`, `gitlab-host`, `walk.gitignore`, `limits`, `hosts`, and its description says
"unknown keys fail evaluation". `nix/checks.nix:104-106` fails when "option names differ: schema
…, module …". So a free-form `repo-remote-reads` (or any other new global key) cannot be set from
Nix and would fail the flake check.

**Answer.** Every new global key gets a typed option in the milestone that adds it (the schema
comparison forces this): `verbosity`, `summary`, `trusted-groups`, `group-config-in-ci`,
`trusted-registries`, `trust-gitlab-registry`, `send-followed-text`, the remote-read switches and
`sources`, and the host keys `registry`/`remote-reads` (already planned). `[repo-remote-reads]`:

```nix
repo-remote-reads = {
  mode  = nullOpt (lib.types.enum [ "allow" "ask" "ask-once" "deny" ]) "…";
  allow = lib.mkOption { type = lib.types.listOf entryType; default = [ ]; };
  deny  = lib.mkOption { type = lib.types.listOf entryType; default = [ ]; };
};
# entryType: submodule { root = str; origin = nullOr str;
#   reads = nullOr (listOf (enum REMOTE_READ_SWITCHES)); hosts = nullOr (listOf gitlabHost); }
```

`state export --format nix` keeps working: `listOf` definitions from several modules concatenate,
which is what PD60's exported module relies on. A typo in `reads` now fails at evaluation instead
of at the build-time `config check`.

**Why.** K's decision is built and enforced; the owner wants decisions to end up reviewed in Nix
(notes.md round 7 addition).

**Alternatives.** Re-add `freeformType` for this one table (reopens D119, unknown keys pass
evaluation); leave it out of HM (breaks the owner's "feed state back to Home-Manager").

**Proof.** NixOS manual: "`types.listOf t` … Multiple definitions are merged with list
concatenation" (<https://nixos.org/manual/nixos/stable/>); `nix/hm-module.nix:105-139`;
`nix/checks.nix:71-109`.

---

## 2. Designer's calls listed for the owner's veto (V §18, P §16)

V §18 opens: "**No owner question is open.** … **Designer's calls of revision 8, for the owner's
veto**". P §16: "The designer's calls of rev. 8 the owner may want to veto are listed in V §18 …
(among them PD58's boolean shape, the primary allowed by default, no env or CLI for hosts, and
PD56's note/warning split)." None of these is built yet (no `repo-remote-reads`, `remote-reads`
or `registry` in `keys.rs`), so the code decides none of them.

### 12. What the gate decides (V call 1, PD56) — decidable by us

**What it is.** "only the switches the repository file *widens* (on with it, off without it). A
`true` from the global file, a trusted group file, a `--config` file, env or CLI is never gated; a
repository `false` never is. … Also gated: a loose project's (no `.git`) own root file below a
trusted folder …. K is every remote-read switch by rule (P's `REMOTE_READ_SWITCHES`)."
Example: global `api-includes = true`, repository `api-includes = true` → nothing asked (the user
already chose it); repository `api-sources = true` alone → asked under `ask`.

**Answer.** Keep. **Why:** it asks exactly about what the clone adds, which is the owner's O-3
concern; gating the user's own `true` would ask about the user's own choices. **Alternative:**
gate every `true` (noise).

### 13. Declarative entries before the mode; `deny` before `allow` (V call 2, PD57) — decidable by us

**What it is.** "Declarative entries win over the mode, not only over the state file; `deny` over
`allow` … An env or CLI `deny` wins over `allow` entries … only a `deny` of the global file
yields to them." Order (rev. 8.1): `deny` entry → env/CLI `deny` → `allow` entry → remembered
`never` → mode.

**Answer.** Keep. **Why:** an entry is a reviewed, per-repository decision; a lockdown run
(`PIN_TOOLKIT_REPO_REMOTE_READS=deny`) must apply no widening. **Alternative:** mode first (an
entry the user wrote would be ignored under `deny`).

### 14. Identity and cover (V call 3, PD57) — decidable by us

**What it is.** "(canonical root, origin); `always` covers a request it contains (a larger one asks
again …); `never` covers the repository, also when it later asks for more. Rejected: the path or
the origin alone." Example: `always` for `{api-includes}` on `gitlab.example.com`; the repository
later also turns on `api-downstream` → asked again; after `never` → not asked again.

**Answer.** Keep (see item 26 for worktrees). **Why:** each half alone can be claimed by another
checkout (same origin in a hostile copy; same path after a re-clone of something else).

### 15. State-file handling (V call 4, PD57) — decidable by us

**What it is.** "read in every mode outside CI …, never in CI, and written only after a prompt's
`a`/`v` (and by `state prune`) …; an unreadable or foreign file is ignored with a `config` warning
and never overwritten; an unwritable directory keeps the answer for this run; no lock (last
writer wins); revoke by deleting the entry or the file". File:
`$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`.

**Answer.** Keep. **Why:** the owner asked for answers "as state ($XDG_STATE_HOME/pin-toolkit/),
never written into config.toml" (round 7 addition). XDG: state "should persist between
(application) restarts, but … is not important or portable enough … to be stored in
$XDG_DATA_HOME", and relative values must be ignored. Prior art: mise keeps "trust decisions" in
`~/.local/state/mise`; direnv records allowed `.envrc` files in `$XDG_DATA_HOME/direnv/allow`.

**Proof.** <https://specifications.freedesktop.org/basedir-spec/latest/>;
<https://mise.jdx.dev/directories.html>; <https://direnv.net/man/direnv.1.html>.

### 16. Prompt defaults (V call 5) — decidable by us

**What it is.** "`ask` offers `y`/`n` only; the default and end of input are 'no'; three invalid
answers are 'no'; stdin and stderr must both be terminals. Rejected: a default 'yes' (Enter would
allow network reads)."

**Answer.** Keep. **Why:** a security prompt defaults to the safe answer; a CI job (no terminal)
must never hang.

### 17. Host allow-list is one boolean, not a list of read kinds (V call 6a, PD58) — decidable by us

**What it is.** "one boolean `remote-reads` per global `[hosts]` entry, not a list of read kinds
(the remote-read switches already choose kinds)". Example:
`[hosts."gitlab.example.com"] kind = "gitlab"`, `remote-reads = true`.

**Answer.** Keep; the per-host kind list stays deferred (P §19, "a user needs a kind on one host
but not on another"). **Why:** kinds already have switches; two copies of the kind list drift.

### 18. ★ The primary GitLab host is allowed by default (V call 6b, PD58) — decidable by us

**What it is.** "the primary GitLab host allowed by default unless its entry says `false` (else
the owner's default `allow` would do nothing)"; rev. 8.1 L9: "with no host configured the
primary is `gitlab.com` (D40) …, with `[hosts."gitlab.com"] remote-reads = false` as the remedy".

**Answer.** Keep. **Why:** the switches are off by default (owner A2), so nothing is read unless a
file turns a switch on; the owner chose default `allow` for repository-enabled reads (O-3), which
must have a host to act on; the primary already receives `GITLAB_TOKEN` for tag lookups
(`SECURITY_NOTICE`, `cli.rs:236`: "GITLAB_TOKEN to the primary GitLab host"), so no new credential
destination appears; the leak guard still sends followed text only to trusted
registries (VD47). **Residual risk** (stated in P §12.3, R18): a cloned repository can make a local
run issue authenticated reads to the primary host. **Owner glance:** veto if he wants
"no host until listed".

**Alternatives.** No host by default (the owner's `allow` does nothing until a `[hosts]` entry
exists); the primary only when configured explicitly (same effect for users without a global file).

### 19. No env or CLI for the host allow-list (V call 6c, PD58, P §19) — decidable by us

**What it is.** "no env or CLI (P §19; CI names a global config, PD44)".

**Answer.** Keep deferred. **Why:** all of `[hosts]` is global-only (spec §7.3), and a CI job can
name a global file (`PIN_TOOLKIT_GLOBAL_CONFIG: $CI_PROJECT_DIR/ci/pin-global.toml`, P §6.5).
Prior art does offer an env form (mise `MISE_TRUSTED_CONFIG_PATHS` for `trusted_config_paths`), so
the P §19 trigger ("CI recipes need another host routinely without a global config file") is the
right revisit point.

### 20. `token-env` optional for `kind = "gitlab"` (V call 6d, PD58) — decidable by us

**What it is.** "`token-env` optional, so a host can be allowed for anonymous reads"; rev. 8.1 L3:
"'bound in the global `[hosts]`' … needs `token-env` or `registry`, so a public multi-tenant
GitLab allowed for reads never becomes the user's own".

**Code on main.** `token-env` is required today (`config/global.rs:30-37`, `HostBinding::Gitlab {
token_env: String, … }`),
so M-C changes it to `Option<String>` (P §17 already lists this).

**Answer.** Keep. **Why:** reading public includes from e.g. `gitlab.gnome.org` needs no token;
the L3 rule keeps such a host from becoming "ours".

### 21. `registry` key validation and order (V call 7, PD59) — decidable by us

**What it is.** "after the CI step, before the projects API; an error on `gitlab.com` and for a
public registry, a path or a scheme." Example:
`[hosts."gitlab.example.com"] registry = "registry.example.com"` → own path
`registry.example.com/group/app` for origin `gitlab.example.com/Group/App`, offline.

**Answer.** Keep. **Why:** in CI the job's own `CI_REGISTRY_IMAGE` is better evidence than a
file; a public registry or a path would make a whole shared namespace "ours".

### 22. `$CI_REGISTRY` from the derived own registry path (V call 8, VD72, revises VD21) — decidable by us

**What it is.** VD21 (rev. 2): "`CI_DEFAULT_BRANCH` and a self-managed `CI_REGISTRY` are unknown,
in CI too." VD72 (rev. 8): "`$CI_REGISTRY` = the `host[:port]` part of the pipeline's derived own
path wherever it is known …; else unknown". Rev. 8.1: the pre-scan matches `CI_REGISTRY_IMAGE`
and `CI_REGISTRY` "as whole names, so `$CI_REGISTRY_USER`/`$CI_REGISTRY_PASSWORD` no longer
trigger it".

**Answer.** Keep. **Why:** GitLab defines both from the same registry: `CI_REGISTRY` is
"formatted as `<host>[:<port>]`", `CI_REGISTRY_IMAGE` "formatted as
`<host>[:<port>]/<project_full_path>`" — so the host part of a known `CI_REGISTRY_IMAGE` **is**
`CI_REGISTRY`. A host the user stated (`registry` key) or the API returned is not a guess, which
was VD21's objection. Example: `image: $CI_REGISTRY/team/base:1.2` becomes pinnable on
self-managed GitLab when step 2, 2b or 3 knows the path.

**Proof.** <https://docs.gitlab.com/ci/variables/predefined_variables/> (rows `CI_REGISTRY`,
`CI_REGISTRY_IMAGE`).

### 23. Use-site pins: no new switch (V call 10, VD73) — decidable by us

**What it is.** VD73: "Every use-site pin comes from a setting the user controls: a resolve-anyway
pin from a case key or regex (§5.9, default off …); a use-site literal (VD34) from
`where = "literal"` rules … The corner that a `literal` rule cannot tell a maintained
resolve-anyway pin from a plain literal reference is deferred (§17)".

**Answer.** Keep. **Why:** the owner's L10 request ("make use-site pins configurable") is already
met per case and per variable; a new `where` value can be added later without breaking configs
(PD17).

### 24. `state export` / `state prune` (V call 12, PD60) — decidable by us

**What it is.** "export prints, by default, only the entries not yet in the configuration (`--all`
for every one) …; TOML as appendable `[[repo-remote-reads.allow]]` blocks …, Nix as a module file
to import …; both commands exit 2 in CI and on a state file a run would ignore; an emptied state
file is deleted."

**Answer.** Keep, with item 11's typed option as the Nix target (the exported module sets
`programs.pin-toolkit.settings.repo-remote-reads.allow = [ … ]`, which concatenates).

### 25. VD68's meaning of "found" — decidable by us

**What it is.** V §18: "VD68's reading of 'found' (a name a target use of this run reads, so a
definition whose only use is in an unread include gets no note; S44) is the designer's call".
Owner A3: "in verbose output (configurable), every variable found but not resolved prints at least
a notice."

**Answer.** Keep. **Why:** a definition no target of this run reads is not "found" by the run;
a note for it would claim a resolution was attempted. The unread include already has its own
`follow` note/warning, so the user still sees why.

### 26. Root prefixes for declarative entries deferred (rev. 8.1 L7, P §19) — decidable by us

**What it is.** P §19: "Root prefixes for declarative entries (an `allow` entry for every checkout
below a folder, like mise's `trusted_config_paths`), so worktrees and moved checkouts need no new
answer | identity is (canonical root, origin) by design (PD57); a prefix trusts every future clone
below the folder, a second trust rule beside `trusted-groups` … | users with many worktrees ask for
it".

**Answer.** Keep deferred. Under the default mode `allow` nothing is ever asked, so worktrees cost
nothing. Record a better future option than prefixes: for a **linked worktree**, use the main
repository's git directory as the "root" half of the identity. Git writes it: "Within a linked
worktree, $GIT_DIR is set to point to this private directory (e.g. /path/main/.git/worktrees/test-next)
and $GIT_COMMON_DIR is set to point back to the main worktree's $GIT_DIR (e.g. /path/main/.git).
These settings are made in a .git file". It must verify the back-link
(`$GIT_COMMON_DIR/worktrees/<n>/gitdir` names this worktree), else an unpacked folder with a forged
`.git` file could claim a trusted clone's answers. Revisit when the owner uses `ask-once` with many
worktrees (the owner's repositories use `.worktrees/`).

**Why.** Rev. 8.1 already states "an answer covers the checkout, not its content", so a worktree
of the same clone carries the same trust as a branch switch; a folder prefix would also trust
unrelated future clones.

**Proof.** <https://git-scm.com/docs/git-worktree>; mise `trusted_config_paths`: "global only
Directories whose config files mise trusts without asking … Ignored, with a warning, in project
config" (<https://mise.jdx.dev/configuration/settings.html>).

### 27. The gate's note/warning split (P §16, PD56) — decidable by us

**What it is.** PD56: "not interactive → not applied with a `trust` warning naming env and flag;
`deny` → a `trust` warning; decisions the user made (answer, entry, remembered) → `verbose` notes."

**Answer.** Keep. **Why:** a warning is for something the user did not decide (a read silently not
done); the user's own choices would be noise at default level.

### 28. Older designer's calls still marked for the owner (P §16: PD48–PD55) — decidable by us

P §16: "rev. 6's are PD48–PD51; rev. 7's are PD52 …, PD53 … and PD55". PD44–PD47 (rev. 4) were in
the designs the owner approved in round 6 ("designs APPROVED with additions", notes.md); the rest
came later. Recommendation for each: **keep**.

| Call | One line | Note against K |
|---|---|---|
| PD48 `[pin.resolve-anyway]` | regex anchored, case-sensitive, group and repository only | fine; `regex` is already a dependency (moved-tag rules) |
| PD49 remote-read switch names and layers | five keys, env, flag | names fit the leaf rule; flags become pairs (item 3) |
| PD50 own path unknown with `own-path-api` off | a `verbose` note, not a warning | — |
| PD51 owner A3 | no new key; `verbosity` is the switch | needs item 1 |
| PD52 moved-tag settings names and layers | `[moved-tags]` table, group and repository, not global | names built by K (`keys.rs:554-580`, layers `RE`/`R`); group bit per item 4 |
| PD53 reason/warning class `moved`, printed first | — | — |
| PD55 `trust-gitlab-registry` without effect | one `config` warning | — |

---

## 3. Config items from spec §14.1 and the K plan

### 29. ★ The global `gitlab-host` is ignored in CI (D109, K decision 20) — decidable by us

**What it is.** Spec §14.1: "Open for the owner (K decision 20, security review M1): the CI rule
of D109 (global `gitlab-host` ignored when `CI_SERVER_HOST` is set) was decided by main; the owner
may veto it."

**Code on main.** Built: `config/mod.rs:626` drops the global file's `gitlab-host` when
`CI_SERVER_HOST` is set; `lib.rs:190-199` warns "CI_SERVER_HOST is set: ignoring gitlab-host {h}
from the global config; the primary GitLab host is {p}" when they differ; `--gitlab-host` and
`PIN_TOOLKIT_GITLAB_HOST` still win.

**Answer.** Keep. **Why:** decision 20: "before K no file could move the primary host away from
the CI instance, so the job's GITLAB_TOKEN could not leave it; keep that property." A job that
really wants another host says so in its own env or argv. Under item 6 the rule is unchanged.

### 30. Helm alias names are not restricted to a character set — decidable by us

**What it is.** Spec §14.1: "helm alias names are not restricted to a character set, only control
characters are rejected (names may be echoed, D125)".

**Answer.** Keep. **Why:** Helm itself only refuses `/` in a repository name
(`repo_add.go`: "repository name (%s) contains '/', please specify a different name without
'/'"); names are labels the repository author typed; control characters are already refused and
printed text is escaped. When M8 resolves `@name` aliases, refuse `/` to match Helm.

**Proof.** <https://raw.githubusercontent.com/helm/helm/main/pkg/cmd/repo_add.go> l.183-186.

### 31. `npm_` is not a secret prefix — decidable by us

**What it is.** Spec §14.1: "`npm_` is not a secret prefix (not in decision 20)". The security
review L5 suggested it "while there".

**Code on main.** `config/value.rs:9-24` `SECRET_PREFIXES` (GitLab, GitHub, Docker Hub prefixes);
`looks_like_secret` = longer than 64 or a listed prefix (`:104-106`).

**Answer.** Keep without `npm_`. **Why:** npm's own convention makes `npm_config_*` real variable
names ("Any environment variables that start with npm_config_ will be interpreted as a
configuration parameter"), so the prefix would refuse legitimate names; pin-toolkit never uses an
npm token.

**Proof.** <https://docs.npmjs.com/cli/v11/using-npm/config>.

### 32. `PIN_TOOLKIT_DEBUG` is parsed twice — decidable by us

**What it is.** Spec §14.1 (m5 N3): "`PIN_TOOLKIT_DEBUG` is parsed twice (`env::layer` and
`run_mode`); carry the bool in `Loaded`."

**Code on main.** Still twice: `config/env.rs:172` (`debug(vars)?` inside `layer`) and
`lib.rs:202` (`env::debug(&p.env)?`).

**Answer.** Fix at M-O, as P §10.1 already plans ("The debug flag is parsed once and carried in
`Loaded`"); M-O needs it anyway for "debug overrides `verbosity`" (PD26).

### 33. `image-paths` are parsed twice — decidable by us

**What it is.** Spec §14.1: "`image-paths` are validated at load and parsed again in `enable.rs`
…; parse once and carry `ImagePaths` in `PluginLayer`/`Effective`."

**Code on main.** `enable.rs:127` `ImagePaths::parse_all(…)` after load-time validation.

**Answer.** Do it with M-C (it touches `PluginLayer` for `pin.own`/rules anyway). No behaviour
change; a refactor task with before/after tests.

### 34. `config show` lets bidi characters through — decidable by us

**What it is.** Spec §14.1: "`config show` quotes values as TOML, which escapes controls but lets
bidi characters through; a fatal error text is escaped per line, so a raw newline inside a value
still splits it."

**Code on main.** Half done by K (security review L2): `show.rs:66-99` `one_line` already writes
every **control** character (newline included) as `\uXXXX`, but bidi marks such as U+202E are
format characters (`Cf`), not controls, so they still pass.

**Answer.** In `one_line`, escape `c.is_control() || pin_core::term::is_invisible_format(c)`
(`term.rs:50`, the set the terminal escaper already uses). TOML basic strings accept `\uXXXX`, so
the output still parses back to the same value (K D117). The fatal-text half needs nothing: under
K's echo rule (decision 19) no error message prints a value any more. Small, with M-C or M-O.

### 35. `Loaded::env_primary` duplicates pin-core's primary-host precedence — decidable by us

**What it is.** Spec §14.1: "`Loaded::env_primary` in `config show` duplicates pin-core's
primary-host precedence (could be exposed by `GitlabEnv`)."

**Code on main.** `config/mod.rs:648` (`["GITLAB_URI", "CI_SERVER_HOST"].into_iter().any(non_empty)`)
and `show.rs:246`.

**Answer.** pin-core returns the winning source with the host (e.g. `GitlabEnv::primary_source()
-> PrimarySource { Flag, Env, Global, GitlabUri, CiServerHost, Default }`); `show.rs` prints it.
Do it when item 6 touches this code (M-G), so the precedence lives in one place.

### 36. Host names are plain strings (host-norm review L4) — decidable by us

**What it is.** Spec §14.1: "'already normalised' is an unenforced invariant (`GitlabEnv` fields
are pub …) — a `HostName` newtype would enforce it."

**Answer.** Introduce `HostName` (lowercased, validated, `:443` dropped where P compares hosts)
with M-C, which adds more host comparisons: `[hosts]` `registry` and `remote-reads` (PD58, PD59:
"compared lowercased and without `:443`"), `trusted-registries` via `canonical_host` (PD47). The
type makes every new comparison safe by construction.

### 37. No `walk.root` config default — decidable by us

**What it is.** Spec §14.1 (DF1 batch 1): "A `walk.root` config default (repo-root walk per repo
or user) is not added; `--repo-root` is CLI only (D62)."

**Answer.** Keep CLI only. **Why:** P's project discovery (M-P) makes every repository its own
project with its own globs, which covers most of what a root default would; no user has asked.

### 38. `doctor` subcommand — decidable by us

**What it is.** Spec §14.1: "Follow-up: `doctor` subcommand (owner, 2026-11-14; not scheduled).
A read-only self-check … which config layers were found and loaded (global, group, repo, env,
CLI) … remembered remote-read answers (state file, V/P designs)."

**Answer.** Leave unscheduled until M-G and M-R are built: the group layer and the state file
are half of what it reports, and most of the rest is `config show` plus `config check`. Plan it
then as a thin command over those two.

### 39. helm-repo `password-env = "CI_JOB_TOKEN"` (docs review N5) — closed by code

**What it is.** docs-review-k.md N5: "a `helm-repo` `password-env = "CI_JOB_TOKEN"` is accepted.
… Decide then."

**Code on main.** K decision 21 (b) built it: `config/global.rs:76-84` `JOB_SECRETS` applies to
`token-env`, `username-env` and `password-env` (`:184`; tests `:450-471`).

### 40. `--only <plugin>` with `run = false` exits silently (docs review N4) — closed by code

**Code on main.** K decision 21 (c): `enable.rs:76-83` prints "note: plugin {id} is named by
--only/PIN_TOOLKIT_ONLY but plugins.{id}.run = false: nothing ran for it".

---

## Already decided, no question left (for completeness)

- M8b: credentials are never sent to an `http` helm alias URL (K orchestrator decision 6; spec
  §14.1) — scheduled with M8b.
- Security review N3 (network knobs generous, ≈ 11 h worst case at the maxima) — accepted with
  reason in spec §14.1.
- P §19 deferred rows (`config show [PATH]`, per-project gitignore re-walk, `style = version`
  conversion, group folders outside `$HOME`, `trust-gitlab-registry` flag, JSON `summary` object,
  `public-registries` override, global `pin.own`, CLI for `[pin.resolve-anyway]`, one `--remote`
  shorthand, per-host read kinds, `state forget`) — each has a "revisit when" trigger; none has
  fired.

## Changes to make in the designs (for the designer, not done here)

1. P §10.1 / §17: M-O extends registry row 33 (item 1).
2. P §11.6 class-rule paragraph: O-R1 closed with the per-key table (item 2).
3. P §7.1, §11.6, §12.1: the three exception rows and the bool flag pairs (item 3).
4. P §6.3, §7.1, §17 (M-G): `Layers::GROUP`; defaults live in `pin_core::keys` (item 4).
5. P §12.1 and V §18 call 11: one `SECURITY_NOTICE` (item 5).
6. P §6.1 item 6, §6.5, §6.6: `is_ci()` (item 6).
7. P §6.6: `config show` line under `--no-config` (item 7).
8. V R8.2-6, S32, S64: name-only `sources` texts (item 10).
9. V §18 call 9, P PD61, §17 (M-C, M-R), PT-C32: typed HM options (item 11).
10. P §19: the worktree common-dir option next to root prefixes (item 26).

## Sources

- Designs (branch `vars`, `3ba9ed3`): V §0, §13 (VD21, VD68, VD72, VD73), §18; P §6.1, §6.3,
  §6.5, §6.6, §7.1, §10.1, §11.6, §12.1, §15 (PD24–PD61), §16, §17, §19.
- Notes and change tables: `.superpowers/sdd/2026-11-12-variables/notes.md`,
  `design-r8-changes.md`, `design-r82-k-changes.md`.
- K: `docs/plans/k-config-consolidation.md` (§C D100–D124, §D.1, §D.2, orchestrator decisions
  1–21); `.superpowers/sdd/2026-11-14-config-review/owner-decisions.md`, `docs-review-k.md`,
  `security-review.md`; spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §13, §14.1.
- Code (`main`, `a0a1912`): `crates/pin-core/src/keys.rs`; `crates/pin-toolkit/src/config/{mod,env,global,repo,value}.rs`;
  `crates/pin-toolkit/src/{cli,lib,enable,show}.rs`; `crates/pin-toolkit/tests/readme_keys.rs`;
  `nix/hm-module.nix`, `nix/checks.nix`; `README.md`.
- Web (fetched 2026-11-19): GitLab predefined variables
  <https://docs.gitlab.com/ci/variables/predefined_variables/>; GitHub Actions variables
  <https://docs.github.com/en/actions/reference/workflows-and-actions/variables>; XDG Base
  Directory <https://specifications.freedesktop.org/basedir-spec/latest/>; mise settings and
  directories <https://mise.jdx.dev/configuration/settings.html>,
  <https://mise.jdx.dev/directories.html>; direnv(1) <https://direnv.net/man/direnv.1.html>;
  clap `Command` <https://docs.rs/clap/latest/clap/struct.Command.html>; cargo config
  <https://doc.rust-lang.org/cargo/reference/config.html>; NixOS manual
  <https://nixos.org/manual/nixos/stable/>; git-worktree <https://git-scm.com/docs/git-worktree>;
  Helm `repo_add.go`; npm config <https://docs.npmjs.com/cli/v11/using-npm/config>.

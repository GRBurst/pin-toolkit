# Variable resolution, step 1 — design

Status: design, not built; revision 2. Date: 2026-11-12. Branch `vars` (based on df1
`fda6286`). V1 is built after G1, so its zero-drift **baseline** is the G1 merge commit (§15).
Amends the main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` (called *the
spec* below; §16 lists every section it touches).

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
VD33–VD46. Open questions Q1–Q6 are closed (§14).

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
collects them as VD1–VD46 so the owner can overturn any one by number. Everything else is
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
  (rows, edits, exit codes).
- VG5. Build the core layer so that step 2 (`$[[ inputs.x ]]`) and step 3 (user-defined
  composition recipes) add a part source or an edit policy, not a new mechanism (§11).

**Acceptance scenarios** (each maps to one check in §10; "pinned at D" means one row with
`file:line` = D):

| # | Scenario | Expected |
|---|---|---|
| S1 | top-level `GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26`; two jobs `image: $GO_IMAGE`, one of them in a local include | one row `pinned` at the definition, `variable = GO_IMAGE`, `uses` = both sites; only the definition's bytes change (`…:1.26@sha256:<d>`) |
| S2 | `E2E_IMAGE: …/portal-e2e:pw1.50.0@sha256:<current>`, `image: $E2E_IMAGE` | `ok` at the definition |
| S3 | `TAG: "1.2.0"`, `image: registry.example.com/teama-docker-dev-local/app:$TAG` | pinned at `TAG`: `"1.2.0@sha256:<d>"` (class `variable-part`, on by default) |
| S4 | `TAG` used by `…/app:$TAG` and `…/worker:$TAG` | `unresolved ($TAG is used for different artifacts: …)` at `TAG`; nothing written for it; other rows unaffected; exit 1 |
| S5 | `APP_VERSION` used by an image **and** by a push tag or script (Ex1 shape) | `skipped ($APP_VERSION is also used at f:l (…))` |
| S6 | `image: $DEV_MODEL_VERSION_IMAGE`, name defined nowhere (dotenv or settings; Ex4) | `skipped ($DEV_MODEL_VERSION_IMAGE is not defined in the CI files …)` at the use site |
| S7 | job variable overrides top-level variable of the same name | the job's definition is pinned for that job; the top-level one for the other jobs |
| S8 | `include: - component: $CI_SERVER_FQDN/group/proj/name@1.2.0` | pinned at the use site: `$CI_SERVER_FQDN/group/proj/name@<sha40>  # 1.2.0` (the variable text stays) |
| S9 | `include: - component: …@$REF` with `REF` in `variables:` | `skipped ($REF in include: …)` |
| S10 | `IMG: "$REG/app:$TAG"`, `REG`, `TAG` defined, `image: $IMG`, nothing else reads `IMG` | pinned at `TAG` (the definition that holds the reference's end; `IMG` is part of the same reference, VD36; class `variable-part`) |
| S11 | `--update` on S3 | `updated` at `TAG`: `"1.3.0@sha256:<d'>"` (`variable-part`, default on) |
| S12 | definition in a local include that is not in the run's files | `skipped ($X is defined in f, which is not in this run's files)` at the use site; nothing written |
| S13 | `.gitlab-ci.yml` of this repository (`$[[ inputs.release-tag … ]]`) | `skipped` (step 2 reason), `--check` stays green |
| S14 | references without variables in all existing fixtures | byte-identical output to the baseline (G1 merge commit) |
| S15 | second run on any pinned fixture | 0 edits; every row `ok`/`skipped` |
| S16 | both variable classes off: a category rule, `PIN_TOOLKIT_VARIABLES=false` or `--no-variables` | output byte-identical to the baseline; no external include is fetched |
| S17 | S3 plus S1 in one file, rule `where = variable-part` → `off` | `TAG` skipped (reason text per the policy design); `GO_IMAGE` still `pinned` |
| S18 | `PUSH_ARGS: "--destination registry.example.com/teama-docker-dev-local/app:$TAG"` read by `script:`, and `image: …/app:$TAG` | `skipped ($TAG is also used at f:l ($PUSH_ARGS))` at `TAG` |
| S19 | `TC_IMAGE: "registry.example.com/teama-docker-dev-local/app:$TAG"` that nothing in the CI files reads, and `image: …/app:$TAG` | `skipped ($TAG is also used at f:l ($TC_IMAGE, read only through the environment))` |
| S20 | `image: reg/app:$V-$CI_COMMIT_TAG` and `image: reg/app:$V` | `skipped ($V is also used at f:l, which cannot be resolved ($CI_COMMIT_TAG is set at run time))` at `V` |
| S21 | group folder with repositories `app` and `lib` (origin `…/teama/ci-lib`); `app` defines `TAG`, uses `…/app:$TAG` and includes `{project: teama/ci-lib, file: build.yml}`, whose job runs `echo $TAG` | `lib`'s working tree is read; at `TAG`: `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`; `lib`'s bytes are unchanged by `app`'s pass |
| S22 | S21 without `lib` checked out; GitLab host configured | one Files API request for `build.yml` (`ref=HEAD`); the same row as S21 |
| S23 | an external include that cannot be read (404, no credentials, `~latest`) | one warning naming the include; every variable use of that pipeline `skipped (include <label> could not be read (<msg>))`; references without variables as without the include |
| S24 | S21 with `follow = false` | every variable use of `app`'s pipeline `skipped (include teama/ci-lib:build.yml is not followed (follow = false))`; no request, no warning |
| S25 | `TAG` used for two artifacts, defined in a context file | `unresolved ($TAG is used for different artifacts: …)` at the first use site in the run (the conflict wins over the context skip) |
| S26 | S1 and S8 run with `GITLAB_CI`, `CI_REGISTRY`, `CI_DEFAULT_BRANCH`, `CI_PROJECT_*` in the env | output equal to the run without them |

**Non-goals (step 1)**

- Settings, group, instance, pipeline, trigger, schedule, manual and dotenv variables. They are
  skipped with a reason that names the variable (*owner*). The tool does not read them over
  the API.
- Writing into followed external files, or searching other projects for readers of this
  project's variables (consumers of an orphan template, §7). (rev. 2: external includes are
  now read, §6.1.)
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
- A different result for the same checkout and configuration in CI and locally (rev. 2).
- Guessing a GitLab instance, a registry host or a run-time value.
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
| Performance | owner | no network request beyond today's for the same set of artifacts (memo, one decision per edit site), plus, with `follow` on, at most one request per distinct external file per run (memoised; at most 150 per pass, VD45). Local work is linear in file size plus jobs × referenced names, with composition memoised per (scope, name) |
| No new runtime tools | spec §2 | no `git` subprocess: `.git/config` is parsed (VD24). No Ruby |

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
  key, a push input, a trigger that forwards variables, a disabled kind, an ignored
  reference, a use whose category rule is `off` (VD35), a definition that reads it and is not
  part of the same reference (VD36). A use that cannot be composed also blocks what it read
  (VD37).
- **Followed file** (rev. 2): an external include read as context (§6.1). Its sites appear in
  `uses` and reasons under a label (VD42); it is never written.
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
    pub frozen: Option<String>,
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
pub struct Failed { pub reason: String, pub defs: BTreeSet<DefId> }

/// Where a group's pin is written (rev. 2, §5.5, VD33): the policy design's `where` value.
pub enum Class { Literal, Variable, VariablePart }

pub struct Occurrence {
    pub def: DefId,
    pub at: Site,
    /// For the reason: "script", "rules", "key build.variables.PUSH_ARGS",
    /// "forwarded to a downstream pipeline", "kind service (disabled)", "ignored", …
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
    pub reason: Option<String>,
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
    /// Policy for one group (called once per edit site), via `Ctx` only (D38). Called
    /// only when `project` returned `Some`; the default is
    /// `unresolved (internal: no project policy)`.
    async fn resolve_use(&self, ctx: &Ctx, u: &Use<Self::Target>, text: &str) -> Plan;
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
pub struct Want { pub label: String, pub alternatives: Vec<External> }

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum External {
    /// A file of a GitLab project: `include:project`, a component template, or a local
    /// include inside a followed project file. `git_ref: None` = the default branch.
    Project { host: String, project: String, git_ref: Option<String>, file: String },
    /// `include:remote`: anonymous HTTPS GET.
    Remote { url: String },
    /// `include:template`: GitLab's template API on `host`.
    Template { host: String, name: String },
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
    /// The resolve set {primary} ∪ `gitlab-hosts`, each `host[:port]` (D40).
    pub gitlab_hosts: BTreeSet<String>,
    /// `remote "origin"` of the git root, userinfo dropped; `None` = absent/unparseable.
    pub origin: Option<Remote>,
    /// rev. 2: `[plugins.gitlab-ci] follow` (policy design §Defaults: on).
    pub follow: bool,
    /// rev. 2: project path → source, in VD39's order: `[plugins.gitlab-ci.sources]` entries,
    /// then the run's repositories by their origin path (this one included).
    pub sources: BTreeMap<String, Source>,
}
pub struct Remote { pub host: String, pub path: String } // path without leading `/`, `.git`
pub enum Source {
    /// A checkout: the working tree is read (VD40). `host` = its origin host, `None` for a
    /// `sources` path (it matches the project on any host).
    Local { dir: PathBuf, host: Option<String> },
    /// A `sources` URL: the project `project` on `host` (a resolve-set host, VD44).
    GitLab { host: String, project: String },
}
```

`DynPlugin` gets the object-safe counterparts. `pin_core::git::origin(root) -> Option<Remote>`
parses `.git` (a directory, or a `gitdir:` file followed through `commondir`) and
`[remote "origin"] url`. It handles `https://[user@]host[:port]/path(.git)`,
`ssh://[user@]host[:port]/path`, and scp-like `user@host:path`. The port of an ssh URL is
discarded (VD24).

### 5.4 The project pass (replaces the per-file loop of `run`, spec §6.3)

`pin_core::run::run_project(routes, ctx, o, envs, files) -> Report`. One pass per (plugin,
project), in route order, then project order (rev. 2, *orchestrator*). A project is a git
repository as the policy design defines it (§Project boundary); the run's files are
partitioned by it, and each project gets its own `ProjectEnv`, roots and variable scope.
Variables never cross projects; a project's files may still be another project's followed
source (§6.1).

1. **Read**: each routed file is read once per run (VD43); every pass that needs a file sees
   the text of that one read, never another pass's writes. Failure → `FileError::Read`, exit
   2, as today.
2. **Scan**: per-file `scan_selected` as today. Failure → `FileError::Parse`, exit 2.
2b. **Follow** (rev. 2) when `follow` is on and the project pass is enabled: loop { `wants` =
   `externals(files, env)` not yet fetched; none → stop; fetch each want's first readable
   alternative from VD39's source order }. `Source::Local` reads `<dir>/<file>` from the
   working tree and refuses paths that leave `<dir>`. `Source::GitLab` and the API fallback
   use `Ctx::gitlab_file(host, project, ref, file)` (new, memoised per run; Files API
   `GET /projects/:id/repository/files/:path/raw?ref=<ref or HEAD>`; credential rules D31,
   D37, D45 and the resolve-set host gate unchanged). `Remote` is an anonymous HTTPS GET
   (`http:` refused, no credentials). `Template` is `GET /templates/gitlab_ci_ymls/:key` on
   the server of §6.5. Each result becomes a `ProjectFile` with `external` set; a failure
   sets `text: Err(msg)` and emits the policy design's warning once per (label, message).
   At most 150 external files per pass (VD45). Fetches run at most `o.concurrency` at a time.
   Then `project(files, env, sel)` when the plugin has one and the pass is enabled (§9,
   VD34). Per-file targets whose site is in `claimed` are dropped. Every per-file target
   whose value contains `$` must be claimed (an invariant, tested); `%NAME%` stays a
   per-file `unparseable reference` as today.
3. **Group** (pure): drop uses of disabled kinds and uses whose ignore key matches; both kinds
   of dropped use become occurrences (VD9, VD10). Each `Ok` use goes to the group of its
   tail leaf's site and gets the group's class (§5.5). Each use is looked up in the policy
   design's rule table by (kind, class, whose); a use whose rule is `off` is dropped and
   becomes an occurrence of the definitions it reads (VD35). A use whose tail is `Computed`
   is marked skipped (`the reference ends in $X (computed; nothing to edit)`), and so is a
   use whose tail definition is `frozen` (the frozen reason). `Err(Failed)` uses keep their
   `defs` (VD37).
4. **Share check** (pure, §5.6) per group, producing `unresolved` or `skipped` rows without a
   resolver call. Rule 1 runs before every skip, including the marks of step 3 (VD38).
5. **Resolve**: one `resolve_use` per surviving group (representative = first use by file
   order, then line), plus today's `resolve` for the unclaimed per-file targets, at most
   `o.concurrency` in flight across the whole plugin (VD15). The memo (§6.7 of the spec) is
   unchanged.
6. **Route**: the `Plan.edits` of the representative go through `Composed::splice`. Every use
   of the group must route to the same splices; otherwise the group is
   `unresolved (internal: uses route differently)`. A `Plan.comment` uses today's
   `trailing_comment` on the edited scalar's line. If `!comment_ok`, the group is
   `skipped (no safe place for comment)`, as today.
7. **Post-check** (simulate, then verify; VD16): apply all planned splices to in-memory
   copies, re-run `project()` over them, and require (a) every use of an edited group
   composes to its planned new text, and (b) every other use's composed text is unchanged. A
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

The post-check runs `project()` over an overlay of `ProjectFiles` that serves the edited
texts.

A write failure behaves as today: the file's rows are replaced by its error entry.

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
policy design's rule table matches (§Pinning categories):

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
   `explicit` (an `image-paths` entry names D's scalar), the user declared the scalar an image
   and non-image occurrences do not block it (VD11). Rule 1 still applies.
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
   Rule 1 still applies across the jobs the site is evaluated in. A template
   `image: …/app:$TAG-alpine` that two jobs extend with different `TAG` cannot hold two
   digests: `unresolved (resolves to different artifacts per job: <ref> (job a), <ref>
   (job b))` at the use site.
5. Overlap: groups have distinct edit sites by construction. A splice overlap that is still
   left (a per-file target inside a definition scalar that was not claimed) uses today's rule:
   both `unresolved (internal: overlapping edits)`.
6. **Order of outcomes** (rev. 2, *orchestrator*, VD38). Per group: uses whose category is
   `off` are already occurrences (§5.4 step 3); then rule 1 (`unresolved`); only then the skips:
   the edit site is in a context or followed file (§7), a frozen or computed tail, rule 2b,
   rule 2, differing category styles (VD35). A conflict is never hidden by a skip (S25).
   Uses already skipped at composition (undefined, run-time, unreadable include) form no group.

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

---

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
  include that is not followed (`follow = false`, VD41). The pipeline is incomplete, and the
  unseen file may define or read any name, so each variable use of the pipeline is skipped:
  `include <f> cannot be followed (<msg>)` (local), `include <label> could not be read
  (<msg>)` (external), `include <label> is not followed (follow = false)`. References without
  variables are unaffected. A read failure is a warning (policy design §Verbosity and
  warnings: shown from `default` up, once per include); `follow = false` is a `verbose` note.
- **Conditional include** (`rules:` on a local or external entry): its definitions are frozen
  with `$X is defined in a conditionally included file (<f>)` (VD6). Its readers count.
- **External includes are followed** (rev. 2, *owner* Q1; VD7, VD39–VD46). When `follow` is
  on (policy design §Defaults: on), `project`, `component`, `remote` and `template` includes
  are read as context and merged exactly like local includes (merge order below; anchors
  stay per file): their definitions, jobs, uses and occurrences count. They are never
  written and never get rows; their sites appear only in `uses` and reasons, under a label
  `<project>[@<ref>]:<file>`, the URL, or `template:<name>` (VD42). Their own entries are
  still targets in the file that writes them (component, project+ref). What is read:
  - `project: P` (`ref: R` optional, `file: F` a string or a list): F of P at R; without R,
    the default branch (`ref=HEAD` for the API).
  - `component: H/P/N@V`: `templates/N.yml`, else `templates/N/template.yml`, of P at ref V
    (a tag or SHA). A version the CI/CD catalog resolves (`~latest`, partial `1`, `1.2`; today's
    `is_catalog_managed`) is not a ref: unreadable unless a local source maps P (VD46).
  - `remote: U`: anonymous HTTPS GET of U.
  - `template: T`: GitLab's built-in template from the server of §6.5.
  - Inside a followed project or component file, `include:local` names a file of that
    project at the same ref (research §3), fetched the same way.
  - **Sources**, first match wins (VD39): (1) a `[plugins.gitlab-ci.sources]` entry for P
    (§9); (2) a repository of this run whose origin is P on the include's host: the sibling
    checkout in a group folder (policy design §Project boundary), or this repository itself;
    (3) the GitLab API on the include's host. That host is the server of §6.5 for `project:`
    and `template:`, and the reference's host for a component; it must be in the resolve set,
    as for C3. An unknown host makes the include unreadable (`<why>` of §6.5) unless a
    `sources` entry maps P. A local source is read from its working tree whatever ref the
    include names (VD40); the `verbose` note names the directory and the ref.
- **Merge order** (research §2, [DOC H]): each include is merged after its own nested
  includes. Later includes win. The root is merged last and wins. Mappings deep-merge key by
  key at any depth; sequences and scalars are replaced. A file included twice: the last wins.
  The merged tree keeps the `Site` of every scalar.

### 6.2 Structure

- **Anchors, aliases, merge keys**: per file, resolved by the tree (§5.8). Anchors do not cross
  files (research §1).
- **`extends`** (single or list): after the merge, bases are deep-merged in order and the job
  wins (research §1). `variables: null` in the extending job drops the inherited variables.
  An unknown base, a cycle, or depth > 11 → every variable use in that job is skipped with
  `extends: <msg>`.
- **`!reference [.job, key, …]`**: after `extends`, against the merged tree, nesting ≤ 10.
  The value keeps the referenced scalar's site. An unknown path → `!reference: <path> not
  found` for uses that need it.
- **`default:`** (and top-level `image:`/`services:`, which are deprecated globals): the
  default is effective in every job that lacks the key and does not exclude it with
  `inherit:default`. `default:` cannot hold `variables` (research §1).
- **Jobs** = top-level mappings that are not keywords and not hidden (`.x`). Hidden jobs and
  templates are evaluated where they are used (`extends`, `!reference`, aliases).
- **Use sites effective in no job**, such as a hidden job nobody extends (a library template)
  or a shadowed definition: evaluated once in **their own scope**, which is the global
  variables plus the variables of the mapping the site is in (VD12). Library templates can
  then be pinned.

### 6.3 Scopes and precedence

For each job, the effective map name → binding is built from lowest to highest priority
(research §6, propagation):

1. computed predefined `CI_*` (§6.5);
2. top-level `variables:` after the merge. `inherit:variables: false` drops all of them, and
   a list keeps only the listed names;
3. job `variables:` after `extends`/`!reference` (job wins by key);
4. names set by `workflow:rules:variables` or by any `rules:variables` of the job are
   **conditional**: a use that reads them is skipped (VD17);
5. `parallel:matrix` names: a use that reads one is skipped, because one site would need
   several values (VD18).

A definition whose value cannot be read as GitLab reads it (a typed plain scalar, VD28; a
null, list or map; `expand: false` with `$`) skips every use that reads it, not only the
uses that would edit it.

Settings, pipeline, trigger and dotenv variables rank above all of these, and the tool cannot
see them. This is a standing caveat (§12 R2). A YAML definition of a predefined name (for
example `variables: CI_REGISTRY: …`) wins over the computed value, as in GitLab.

Child pipelines: a parent's top-level variables and the trigger job's variables are forwarded
by default (`trigger:forward:yaml_variables`). A trigger job therefore counts as an occurrence
of every variable it forwards, so a parent definition is not written blindly. In the child
root, a name the parent forwards is skipped with `$X is forwarded from the parent pipeline
(not modelled)` (VD19).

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
`$[[ … ]]` (`$[[ … ]] interpolation (step 2)`). A `%NAME%` inside an `image` is plain text for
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
| `CI_REGISTRY` | `registry.gitlab.com` iff host is `gitlab.com`; self-managed: unknown, in CI too (VD21) | server |
| `CI_REGISTRY_IMAGE` | `CI_REGISTRY/<path lowercase>` | both |
| `CI_DEFAULT_BRANCH` | unknown, in CI too (a project setting; not `origin/HEAD`, VD21) | — |

No process env name is read by the project pass (rev. 2): `GITLAB_CI`, `CI_PROJECT_DIR`, the
names in the table, and every secret (`CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, …) play no part
in the model. `CI_JOB_TOKEN` is still used for GitLab calls under D37, as today.

Any other predefined name (`CI_COMMIT_*`, `CI_PIPELINE_*`, `CI_JOB_*`, `CI_MERGE_REQUEST_*`,
`CI_ENVIRONMENT_*`, …), or a `CI_`/`GITLAB_` name not in the table → `$X is set at run time`.
A name in the table that is not known here → `$X cannot be computed here (<why>)`, where
`<why>` ∈ {`no origin remote`, `origin is not on <host>`, `GitLab host not configured`,
`self-managed registry host`, `a project setting`}.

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
  (VD26). G1 builds C3b with literal hosts only (*owner*, Q6); the computed host is this
  step's. `$CI_SERVER_FQDN` and `$CI_SERVER_HOST` take the server value of §6.5 (VD23), not
  "the configured GitLab host" as the spec's C3b row says; that row is amended (§16).
  `CI_SERVER_FQDN` has no relative URL root here (D48), so on an instance with one, the
  composed reference names the wrong path and resolving it fails (coverage gap, §10).
- `{project, ref}` (C4): `project` may be computed. `ref` must be literal. The composed text
  is `{project}@{ref}` over two scalars (§5.5), and the edit lands in `ref`.
- Include entries inside followed files (rev. 2): nested local, project and component includes
  inherit the consumer's context (research §3), which is the same computed set here. Entries
  in files reached through `remote`/`template` get no variables, so a `$X` there makes that
  include unreadable (§6.1).

### 6.7 Occurrences

Every string scalar of the merged model, in every job and at top level, is scanned for
`$NAME`/`${NAME}`/`%NAME%`. The scan includes keys under `variables:`, `script`, `rules`,
`trigger`, `inputs` of include entries (unless an `image-paths` entry declares them targets),
`services[].variables` and `environment`. Each occurrence is bound through the scope it sits
in (job, global or include) and expanded transitively through definition values. Every
definition reached gets an `Occurrence`. Target uses are not occurrences. A trigger job
gets one occurrence per forwarded variable (§6.3). The merged model includes followed files
(rev. 2), so a component's `script: echo $TAG` is an occurrence of the consumer's `TAG`. A
definition whose value reads `$D` is an occurrence of D or part of the same reference by
VD36 (§5.6 rule 2).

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
| 16 | one variable, two artifacts | `TAG` in `app:$TAG`, `worker:$TAG` | E at `TAG` |
| 17 | variable also read elsewhere | `APP_VERSION` in image + push tag (Ex1) | S `$APP_VERSION is also used at f:l (…)` |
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
| 32 | `$[[ inputs.x ]]` | this repo's `.gitlab-ci.yml` | S `$[[ … ]] interpolation (step 2)` |
| 33 | typed plain scalar | `GO_VERSION: 1.20` (GitLab reads `1.2`) | S `unquoted 1.20 is read by GitLab as 1.2 (quote it)` for every use that reads it (VD28) |
| 34 | block / multi-line definition | `IMG: >-` | S `$X is defined by a block or multi-line scalar` (frozen) |
| 35 | null / list / map value | `IMG:` | S `$X has no string value` (every use that reads it) |
| 35b | one use site, several jobs, different artifacts at a use-site edit site | `.tpl: image: …/app:$TAG-alpine` | E at the use site (rule 4) |
| 36 | definition scalar has escapes | `"a\u0041"` | S `edit site has escapes` |
| 37 | include component, computed host | S8 | R at use site, variable text kept |
| 38 | include component `@$VAR` (YAML-defined) | S9 | S `$VAR in include: (CI-file variables do not apply here; GitLab reads it as empty)` |
| 39 | include `{project: $CI_PROJECT_NAMESPACE/x, ref: v1}` | — | R at `ref` |
| 40 | include path with a variable | `local: $CI_PROJECT_NAME.yml` | followed if computed; else unfollowable (S for the pipeline's variable uses) |
| 41 | unfollowable local include | missing file | S `include <f> cannot be followed (…)` (all variable uses of the pipeline) |
| 42 | conditional local include | `rules:` on entry | its definitions frozen (S) |
| 43 | external include defines or reads the same name | component with `variables: X`, or `script: … $X` | followed (rev. 2): its definitions merge in GitLab's order, its readers block (rule 2); its definitions are never edit sites (45b) |
| 43b | external include cannot be read | 404, no credentials, unknown host, `~latest` | S `include <label> could not be read (<msg>)` for every variable use of the pipeline; one warning |
| 43c | `follow = false` | any external include | S `include <label> is not followed (follow = false)` for every variable use of the pipeline; a `verbose` note |
| 44 | trigger forwards top-level variable to child | `trigger: include: local: child.yml` | parent definition: S (also used … forwarded); child use: S `forwarded from the parent pipeline` |
| 45 | definition in a context file | §7 | S `$X is defined in <f>, which is not in this run's files` (after rule 1, VD38) |
| 45b | definition in a followed file | `image: …/app:$TAG`, `TAG` defined in a component | S `$X is defined in <label>, an external include (read only)` at the use site |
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

---

## 7. File-set questions

| Question | Answer |
|---|---|
| A file a pipeline includes is **outside the walked set** (globs, explicit paths, a run from a subdirectory, D60-style `files`) | It is read as a **context file** (`ProjectFile.in_run = false`): its definitions, jobs and uses count, but it is never written and none of its per-file targets is reported. A group whose edit site is in a context file → `skipped ($X is defined in <f>, which is not in this run's files)` at the first use site in the run (VD2: respects the user's file selection; D60 keeps `ci/.gitlab-ci.yml` unpinned on purpose). |
| `.gitlab-ci.yml` is not walked (run from a subdirectory, D62) | Read as context to learn the scopes (VD3). |
| A file is **walked but no file includes it** (component templates, a CI library included by other projects, samples) | It is an orphan root (§6.1): its own top-level and job variables plus its includes (VD4). Reasons say so. Its definitions stay pinnable (rev. 2; *owner* did not object): readers this project can see block as anywhere; a consumer that sets the same variable wins over the template's value (component and include variables merge under the consumer's, propagation), and a wrong digest fails the pull loudly; a consumer that reads a partial value through its environment is R9. Consumers are not searched, not even among the run's other repositories: variables never cross projects (policy design §Project boundary). |
| A file is included by several roots (main and a child, or two orphans) | Its uses are evaluated per root. Groups are formed across all roots. Different artifacts through one definition → rule 1. |
| A `.gitignore`d file is included | Read as context like any other repository file. Include globs honour `.gitignore` (VD29). |
| An include path leaves the git root | Refused: unfollowable. |
| An **external include** (`project`, `component`, `remote`, `template`) | Followed (rev. 2, §6.1): read as a context file with a label (VD42), never written, never given rows; its sites appear in `uses` and reasons. A group whose edit site is in it is skipped at the use site (row 45b). Unreadable or not followed: warning or note, and the pipeline's variable uses are skipped (VD5). |
| A run covers **several git repositories** (a group folder, or explicit files from several repositories) | One pass per repository (policy design §Project boundary; §5.4): own `ProjectEnv`, roots and variable scope. One repository of the run can be another's followed source (VD39). Every pass sees the text read once at the start of the run (VD43), so pass order does not change results. |
| A local source is a checkout on another commit than the include's ref | Its working tree is read (VD40); the `verbose` note names the directory and the ref (§12 R1). |
| A use site in a context file whose definition is in a run file | The definition is pinned. The use counts in `uses` and in the sharing rules (VD2). |

---

## 8. Report and JSON

Rows keep their meaning: `file:line` is where `old` is written and where `new` would be
written. Changes:

- **Group row**: `file:line` = the edit site. `kind` = kind of the first use. `reference` =
  the **composed** text (`registry.example.com/teamc-docker-virtual/golang:1.26`).
  `old`/`new` = the edit-site token as today.
- **New optional row keys** (JSON, after `reason`):
  - `variable`: the name whose definition is at `file:line` (definition edit sites only);
  - `uses`: `[{"file": "<display>", "line": <1-based>}, …]`, the use sites, sorted, deduped.
    Present when ≥ 1 use site differs from `file:line`. A use in a followed file has its label
    as `file` (VD42).
- **Use-site rows** (edit at a use-site literal, or skipped at the use site): `reference` =
  the composed text when composition succeeded, else the value as written. No `variable`.
  The reason names the variable.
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
- **Warnings and notes** (rev. 2): an include that cannot be read is a warning; the source of
  each followed file is a `verbose` note; each fetch is a `debug` line. Channel, levels and
  JSON shape follow the policy design (§Verbosity and warnings). They are not rows and do not
  change exit codes.
- **Ignore patterns** (D41) match the composed reference **or** the use site's value as
  written (VD10).
- **Exit codes**: unchanged. A conflict is `unresolved`, so exit 1. A context or followed file that
  fails to read or parse is not a file error, because it is not in the run: its pipeline's variable
  uses are skipped (§6.1). A run file that fails is a file error, exit 2, as today.

---

## 9. Configuration and CLI

Every default below lives in the policy design's central defaults table (§Defaults; *owner*,
round 2b), the single source for the code, `config show` and the README. This section states
values only.

- **Categories** (rev. 2, *owner*; replaces rev. 1's `[plugins.gitlab-ci] variables` key).
  Whether a pin may be written into a definition is a rule of the policy design's table
  (§Pinning categories), dimension `where`: `variable` and `variable-part` (§5.5), both **on**
  by default; `literal` covers edits at the use site. This design supplies each group's class
  (VD33) and treats a use whose matched rule is `off` as a reader (VD35). When both variable
  classes are off for the plugin, the project pass does not run: the output is byte-identical
  to the baseline and nothing is fetched (S16, VD34).
- **Opt-out shorthands** (*owner*, Q4): `PIN_TOOLKIT_VARIABLES=false` (boolean, parsed like
  `PIN_TOOLKIT_GITIGNORE`, D63) and `--no-variables` (presence only) set both variable classes
  `off` at the env and CLI layers. They are not a second switch: `config show` lists the
  resulting category rules with their origin. The name also covers plugins that get a project
  pass later (helm values, Actions `env:`).
- `[plugins.gitlab-ci] follow = true | false` (default on, *owner*): follow external includes
  (§6.1). `false`: no fetch, and variable uses in pipelines with external includes are skipped
  (VD41).
- `[plugins.gitlab-ci.sources]` (*owner*): `"group/project" = "<local path>" | "<url>"`. A
  path is relative to the directory of the config file that sets it and names a checkout of
  that project; its working tree is read (VD40). A URL `https://host[:port]/<path>` names the
  project on a GitLab host, fetched through the API under the existing credential rules
  (D31, D37, D45); the host must be in the resolve set (D40), else the config fails to load,
  exit 2 (VD44). Entries merge per key across layers (the more specific layer wins) and win
  over the automatic mapping of the run's repositories (VD39).
- **Layers** (rev. 2 fixes "any layer"): these keys are valid in the repository file and in
  the policy design's group layer, not in the global file, whose schema has no `[plugins]`
  table (`config/global.rs`, `GlobalFile`: `version`, `json`, `concurrency`, `walk`, `hosts`).
- Nothing else is new. Predefined server values follow the existing host chain (D40,
  `--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`, `GITLAB_URI`, `CI_SERVER_HOST`). There is no key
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
| Unit, `pin_gitlab_ci::vars` | §6.5 table (derived values and every unknown case; no env input); expansion tokenizer per sink; Psych typing table (VD28) | none; the Psych table is checked once against Ruby by the builder (`nix shell nixpkgs#ruby`) and frozen as a test table |
| Unit, `pin_gitlab_ci::pipeline` | each row of §6.8, as a fixture directory → expected per-use outcome (`Ok(text, tail site)` or `Err(reason)`) and expected occurrences; roots (in-degree 0, a cycle → lowest path); `externals` wants for `project` (file list, no ref), `component` (both template paths), `remote`, `template`, a local include inside a followed project file, and a `$X` in an entry of a remote-included file | `tests/fixtures/vars/<case>/` (multi-file; followed files served from memory) |
| Unit, follow phase (`pin_core::run`) | source order (VD39: `sources` > run repository > API); working-tree read and refusal of paths that leave a source directory; one request per external file (memo); 150 limit (VD45); one warning per include; `follow = false` fetches nothing | temp dirs; wiremock GitLab (Files API, template API) and an HTTPS stub for `remote:` |
| E2E (pin-toolkit, wiremock registry + GitLab) | S1–S26: human + JSON + every edited file, as insta snapshots; exit codes | fixtures from the owner's examples, anonymised: `ex6-go-image`, `ex5-pinned`, `ex1-shared-version`, `ex4-dotenv`, `tools-image-include`, `conflict-tag`, `chain`, `component-fqdn`, `include-yaml-var`, `context-def`, `orphan-template`, `child-pipeline`; rev. 2: `variable-part-off` (S17), `push-args` (S18), `env-only-chain` (S19), `failed-composition` (S20), `group-follow` (two repositories, S21), `follow-api` (S22), `follow-unreadable` (S23), `follow-off` (S24), `conflict-context` (S25), `ci-twin` (S26) |
| Properties | ∀ fixture: bytes outside ⋃ edits identical, **per file, across the project**; idempotent: second run has 0 edits; ∀ group: after its edits, every use composes to the planned text and every other use is unchanged (the post-check, asserted independently of the code path); VG4: ∀ existing fixture: output equals the frozen baseline (G1 merge commit) snapshot. Rev. 2: ∀ fixture: output with the CI job env set equals output without it (VD22); ∀ followed file and ∀ checkout read as a source: bytes unchanged after the run; ∀ group-folder fixture: output is the same for every order of its repositories (VD43) | existing harness |
| Oracle (live, **opt-in, not gating**, rev. 2 *orchestrator*: run by hand per release candidate; `PIN_CI_LIVE=1` + `PIN_CI_LIVE_GITLAB_PROJECT` (new) naming a scratch project, API token from env; results go to the release notes) | for each fixture directory pushed to a branch of a scratch project: `GET /projects/:id/ci/lint?content_ref=<branch>&dry_run=true&include_jobs=true&include_merged_yaml=true` → `merged_yaml` job keys `image`/`services`/`variables` must equal the model's merged view as written; per job, the dry-run job variables (if the response carries them; else record the gap) must equal the model's effective map for the names the model reads; settles `variables: {}` (VD27) | scratch project + token (human prerequisite) |
| Runner expansion | `image:` expansion by the Runner (`$$`, undefined → empty) | **coverage gap**: one manual pipeline per release candidate on the owner's GitLab with jobs that `echo` the image they run (propagation's method) |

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
- [ ] turn both variable classes off but still run the pass → S16 snapshot fails
- [ ] treat a definition that nothing reads as part of the reference → `env-only-chain` writes `TAG`
- [ ] treat every definition that reads `$D` as part of the reference → `push-args` writes `TAG`
- [ ] drop `Failed.defs` → `failed-composition` writes `V`
- [ ] check skips before rule 1 → `conflict-context` shows `skipped` instead of `unresolved`
- [ ] treat an unreadable external include as reading nothing → `follow-unreadable` pins a variable
- [ ] write into a followed file → the source-bytes property fails on `group-follow`
- [ ] read `CI_REGISTRY` from the job env → the CI-env property fails on `ci-twin`
- [ ] let the API win over the run's repository → `group-follow`'s wiremock log shows a request (expected none)
- [ ] flip the `variable-part` default → S3 snapshot fails

Coverage gap (human, per release): Runner-side expansion (above); a self-managed instance with
a relative URL root (derived values lack the root, D48; §6.6); settings variables that
override a pinned definition (unobservable by design; documented in the README); a real
`CI_JOB_TOKEN` fetch of another project's file (job-token allowlist; one manual job on the
owner's GitLab); readers that use only the environment (R9; unobservable by design).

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

---

## 12. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Invisible readers or definitions (rev. 2): configuration the pass does not read uses a pinned variable (for example as a push tag) or redefines it | External includes are followed, so their readers block (rule 2) and their definitions merge (§6.1). What stays unseen, and how: (a) an include that cannot be read or is not followed → every variable use of that pipeline is skipped, with a warning or note (VD5, VD41); (b) a local source on another commit than the include's ref → the `verbose` note names both (VD40); (c) consumers of an orphan template in other projects → not searched; their own value wins over the template's and a wrong digest fails the pull loudly (§7); (d) downstream pipelines → the trigger job is a reader (VD19); (e) readers that use only the environment → R9 |
| R2 | A settings, pipeline or dotenv variable of the same name silently wins, so the pinned definition is dead and the row says `pinned` | README caveat; unobservable offline (research §6) |
| R3 | GitLab semantics drift (`variables: {}`, conditional includes, Psych typing, `CI_*` derivations) | frozen/skip where unsure; the CI Lint oracle per fixture (opt-in, by hand per release candidate); research tags kept in code comments |
| R4 | The run changes from per file to a project pass, and per-file error isolation could regress | phases 1–2 keep `FileError` per file; the existing `exit_codes.rs` and snapshot suites stay green (VG4) |
| R5 | Report shape change (rows move to definitions; fewer rows) surprises JSON readers | additive keys, v1 kept (Q2 closed), release notes |
| R6 | Credentials in the CI clone's `origin` URL leak | userinfo dropped at parse, a test asserts it, the URL is never stored whole |
| R7 | Size: this is an L+ milestone touching core, plugin and toolkit; following adds a fetch phase and three endpoints | split as in §15 (follow is its own part); the core types land first with both variable classes off |
| R8 | Conservative rules skip too much in real repositories (any `script` read blocks a definition; an unreadable include skips a whole pipeline) | every skip names the reader or the include. DF1 dogfooding measures it before a narrower rule is designed |
| R9 | Readers that use only the environment (rev. 2): `make release`, `./build.sh`, `docker build --build-arg TAG` or testcontainers read a partial definition such as `TAG`; with `variable-part` on (default, *owner*) the digest written into it breaks the pushed tag or version string | invisible in the files. `variable` definitions are low risk (a reader gets a valid reference to the same artifact). A definition that reads `$D` and that nothing in the files reads counts as a reader (VD36). README caveat with the hint to switch `variable-part` off; DF1 dogfooding watches for it |
| R10 | Following costs time and credentials: many repositories × many includes; private projects with no token locally | run repositories and `sources` first (no network); one request per external file per run; a failure is a warning and a safe skip; `follow = false` for offline runs |
| R11 | Followed content is untrusted input (`remote:` URLs) | read-only; same YAML parser and limits as local files; never written or logged raw; `http:` refused; no credentials sent to `remote:` hosts |

---

## 13. Designer's calls

| # | Decision | Reason (one line) |
|---|---|---|
| VD1 | Core models provenance (parts, sites), not artifacts; D10 refined | pin style stays format policy; only "where bytes live" is shared |
| VD2 | Context files are read, never written; edit sites there are skipped at the use site | respects the user's file selection (D60, explicit paths) |
| VD3 | `<git root>/.gitlab-ci.yml` is always a root, read as context if not walked | a subdirectory run must see the same scopes |
| VD4 | (rev. 2) Roots: `.gitlab-ci.yml`, trigger children, and every walked file that no file includes (a cycle → lowest path); their own scope. Their definitions stay pinnable when other projects consume them | no circular definition (Q5); component templates and libraries stay pinnable; consumers' own values win, readers here block |
| VD5 | (rev. 2) An unreadable local include, or an external include that cannot be read or is not followed, skips all variable uses of its pipeline | an unseen file may define or read any name |
| VD6 | Definitions in a conditionally included file (local or external) are frozen | presence depends on run-time rules |
| VD7 | (rev. 2, replaced by *owner* Q1) External includes are followed: read as context, never written, when `follow` is on (default on). Rev. 1: opaque, no fetch | readers in components and shared templates must block a write |
| VD8 | Any non-target reader of a definition blocks writing it | the core cannot tell harmless from harmful readers (push tags, scripts) |
| VD9 | Uses of disabled kinds count as readers | a disabled kind must not change as a side effect |
| VD10 | Ignored uses count as readers; ignore matches the composed or the written value | ignore means "leave it as written" |
| VD11 | An `image-paths` entry on a definition waives rule 2 (not rule 1) | explicit user declaration (D65) |
| VD12 | Use sites effective in no job are evaluated in their own scope | library templates without extenders remain useful |
| VD13 | `--update` only when the tag lies wholly in the tail leaf; else pin only | one edit site per group; same as today's non-semver fallback |
| VD14 | Whole-scalar compositions use today's `pin_inline_image`; literal-only refs use today's path | zero drift (VG4) |
| VD15 | `concurrency` bounds in-flight resolutions per plugin pass, not per file | files are no longer sequential; same default (D64) |
| VD16 | Post-check by re-running the pass on edited texts; two rounds, then fail safe | catches any sharing shape the rules miss |
| VD17 | Names set by `rules:variables`/`workflow:rules:variables` are skipped | the value depends on run-time conditions |
| VD18 | Uses reading a `parallel:matrix` name are skipped | one site cannot hold several digests; job names and `needs:parallel:matrix` repeat the values |
| VD19 | Trigger jobs are readers of forwarded variables; children skip forwarded names | downstream use is real but not modelled in step 1 |
| VD20 | Two optional row keys, `schema_version` stays 1 | additive; existing keys keep their meaning |
| VD21 | (rev. 2) `CI_DEFAULT_BRANCH` and a self-managed `CI_REGISTRY` are unknown, in CI too | `origin/HEAD` and registry hosts are guesses; CI must agree with local runs (*orchestrator*) |
| VD22 | (rev. 2) No CI-env source: predefined values are derived from `origin` and the configured hosts only. Rev. 1: CI-env values beat derived ones | same checkout and configuration ⇒ same result locally and in CI (*orchestrator*) |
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
| VD34 | The project pass runs iff `variable` or `variable-part` is on for the plugin; both off ⇒ baseline output and no fetch, so `$REG/app:1.2` also stays `unparseable reference` | `--no-variables` reads as "no variable resolution"; S16 stays byte-identical |
| VD35 | A use whose matched category rule is `off` is a reader of the definitions it reads (as VD9); uses of one group with different non-`off` styles → skipped, naming both | a policy-excluded use must not change as a side effect; one site holds one style |
| VD36 | A definition E that reads `$D` is part of the same reference iff E has ≥ 1 reader and all its readers are target uses; else E is a reader of D (no reader at all = read through the environment) | S10 pins; `PUSH_ARGS` and env-only entries (testcontainers) block |
| VD37 | A failed composition keeps the definitions it reached and blocks them | `reg/app:$V-$CI_COMMIT_TAG` breaks when `V` is pinned for `reg/app:$V` |
| VD38 | Outcome order per group: `off` uses → rule 1 conflict → skips (context or followed edit site, frozen, 2b, 2, styles) | a conflict is an error in the user's files; a skip must not hide it (*orchestrator*) |
| VD39 | Source order for an external file: `sources` entry > a repository of the run whose origin is the project on that host (this one too) > GitLab API (Files API at the ref; component template paths; template API; `remote:` anonymous GET) | the user's mapping first; local before network |
| VD40 | Local sources are read from the working tree, whatever ref the include names; the `verbose` note names both | another ref needs git objects, and VD24 forbids a `git` subprocess |
| VD41 | `follow = false` skips the variable uses of pipelines with external includes (a note, not a warning); there is no "assume they read nothing" mode | an unseen include may read anything (R1); the safe outcome is a skip |
| VD42 | Followed files are labelled `<project>[@<ref>]:<file>`, the URL, or `template:<name>` in `uses` and reasons | the user must find the reader; there is no local path |
| VD43 | One read per file per run, shared by every pass; a pass sees that text, never another pass's writes | pass order must not change results; G3 |
| VD44 | A `sources` URL must name a host of the resolve set; otherwise the config fails to load | no new credential trust (D31, D37, D45) |
| VD45 | At most 150 external files per pass; more → unreadable (`include limit 150 reached`) | GitLab's own include limit; bounds the fetches |
| VD46 | A catalog-resolved component version (`~latest`, partial) is not fetched; unreadable unless a local source maps the project | its ref needs the catalog; today's C3 skips such versions too |

When merged into the spec, VD1–VD46 become D73 onward, and the owner's calls in this document
are recorded with "By: owner".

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
  the computed host; V1's baseline is the G1 merge commit (§15).

Open for round 3: none blocks the build. The calls most likely to be overturned are VD34 (both
variable classes off also stops use-site pins such as `$REG/app:1.2`), VD41 (`follow = false`
skips instead of assuming nothing) and VD40 (a checkout is read at its working tree, not at
the include's ref).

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
- `GitLabClient::file_raw(project, ref, path)` and the template and `remote:` fetchers
  (URL-encoding, size cap), within §5.4 step 2b.
- Milestone split (rev. 2). **G1 first**, as its own milestone (*owner*, Q6): C3b discovery
  of `include: - component:` with a literal host (spec §10; with the `ci/smoke/pins.yml` and
  `smoke.sh` changes the spec's §14.1 DF1 note lists). Then V1, baseline = the G1 merge
  commit. Suggested: V1a `yaml::tree` + `origin` types + `run_project` per project with zero
  drift (S14, S16); V1b pipeline files, roots, merge, structure; V1c scopes, expansion,
  predefined (no env), include entries with the computed component host; V1d grouping,
  classes, sharing (VD35–VD38), routing, post-check, rows; V1e follow: `externals`, sources,
  the run's repositories as sources, fetchers, warnings (S21–S24); V1f fixtures, oracle
  (opt-in), README, spec amendments.

---

## 16. Amendments to the main spec (on acceptance)

| Spec section | Change |
|---|---|
| §2 Goals/anti-goals | add VG1–VG5 and the anti-goals of §2 here |
| §4 C1/C2 | `$VAR` → resolved per §6.8 (was `skipped (unparseable reference)`) |
| §4 C3b/C4 | computed `CI_*` in include entries (§6.6). C3b's "`$CI_SERVER_FQDN`/`$CI_SERVER_HOST` host maps to the configured GitLab host" becomes "is computed as in VD23 (resolve-set entry matching the origin host, else an explicit primary, else unknown → skipped); the variable text is kept"; G1 itself handles literal hosts only |
| §4 (new) | external includes are followed as read-only context (§6.1) |
| §6.2 | `pin_core::origin` (with `Failed`, `Class`), `Plugin::{externals, project, resolve_use}`, `ProjectFiles` (with `external`), `Want`, `External`, `ProjectEnv` (with `follow`, `sources`; no env map) |
| §6.3 | `run_project`: one pass per (plugin, project); follow phase; one read per file per run, one write per run file |
| §6.4 | optional row keys `variable`, `uses`; human suffix |
| §6.9 | `yaml::tree` (collection anchors, merge keys, `!reference` args) |
| §7.1 | `[plugins.gitlab-ci] follow`, `[plugins.gitlab-ci.sources]` (repository and group layers); `PIN_TOOLKIT_VARIABLES`, `--no-variables` as shorthands for the policy design's `variable`/`variable-part` categories; defaults from the policy design's central table |
| §10 | new milestone "V1 variable resolution, step 1" after G1 (G1 first, *owner*) |
| §12 | D73+ from §13 (VD1–VD46) |
| README | variables section: what is resolved, the skip reasons, the classes and how to switch them, followed includes and their sources, the warnings, the settings-variable caveat, the env-only-reader caveat with the hint to switch `variable-part` off, the schema rule (additive keys keep v1), a self-managed host must be configured locally |

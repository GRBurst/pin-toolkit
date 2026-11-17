# Variable resolution, step 1 — design

Status: design, not built. Date: 2026-11-12. Branch `vars` (based on df1 `fda6286`).
Amends the main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` (called *the
spec* below; §16 lists every section it touches).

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
collects them as VD1–VD32 so the owner can overturn any one by number. Everything else is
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
- VG2. When the variables resolve within the repository's CI files to one artifact, pin it at
  the definition that holds the reference's end. Pin once per definition. A plain `--update`
  moves the tag at the definition.
- VG3. Resolve the predefined `CI_*` values that can be computed from the git remote and the
  configured GitLab host (§6.5). They work in `include:` entries, where no CI-file variable
  applies.
- VG4. Leave the output for references without variables byte-identical (rows, edits, exit
  codes).
- VG5. Build the core layer so that step 2 (`$[[ inputs.x ]]`) and step 3 (user-defined
  composition recipes) add a part source or an edit policy, not a new mechanism (§11).

**Acceptance scenarios** (each maps to one check in §10; "pinned at D" means one row with
`file:line` = D):

| # | Scenario | Expected |
|---|---|---|
| S1 | top-level `GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26`; two jobs `image: $GO_IMAGE`, one of them in a local include | one row `pinned` at the definition, `variable = GO_IMAGE`, `uses` = both sites; only the definition's bytes change (`…:1.26@sha256:<d>`) |
| S2 | `E2E_IMAGE: …/portal-e2e:pw1.50.0@sha256:<current>`, `image: $E2E_IMAGE` | `ok` at the definition |
| S3 | `TAG: "1.2.0"`, `image: registry.example.com/teama-docker-dev-local/app:$TAG` | pinned at `TAG`: `"1.2.0@sha256:<d>"` |
| S4 | `TAG` used by `…/app:$TAG` and `…/worker:$TAG` | `unresolved ($TAG is used for different artifacts: …)` at `TAG`; nothing written for it; other rows unaffected; exit 1 |
| S5 | `APP_VERSION` used by an image **and** by a push tag or script (Ex1 shape) | `skipped ($APP_VERSION is also used at f:l (…))` |
| S6 | `image: $DEV_MODEL_VERSION_IMAGE`, name defined nowhere (dotenv or settings; Ex4) | `skipped ($DEV_MODEL_VERSION_IMAGE is not defined in the CI files …)` at the use site |
| S7 | job variable overrides top-level variable of the same name | the job's definition is pinned for that job; the top-level one for the other jobs |
| S8 | `include: - component: $CI_SERVER_FQDN/group/proj/name@1.2.0` | pinned at the use site: `$CI_SERVER_FQDN/group/proj/name@<sha40>  # 1.2.0` (the variable text stays) |
| S9 | `include: - component: …@$REF` with `REF` in `variables:` | `skipped ($REF in include: …)` |
| S10 | `IMG: "$REG/app:$TAG"`, `REG`, `TAG` defined, `image: $IMG` | pinned at `TAG` (the definition that holds the reference's end) |
| S11 | `--update` on S3 | `updated` at `TAG`: `"1.3.0@sha256:<d'>"` |
| S12 | definition in a local include that is not in the run's files | `skipped ($X is defined in f, which is not in this run's files)` at the use site; nothing written |
| S13 | `.gitlab-ci.yml` of this repository (`$[[ inputs.release-tag … ]]`) | `skipped` (step 2 reason), `--check` stays green |
| S14 | references without variables in all existing fixtures | byte-identical output to `fda6286` |
| S15 | second run on any pinned fixture | 0 edits; every row `ok`/`skipped` |
| S16 | `[plugins.gitlab-ci] variables = false` | output byte-identical to `fda6286` |

**Non-goals (step 1)**

- Settings, group, instance, pipeline, trigger, schedule, manual and dotenv variables. They are
  skipped with a reason that names the variable (*owner*). The tool does not read them over
  the API.
- Fetching `include:project`, `include:remote`, `include:template` or `include:component`
  content to see its variables or jobs. They are opaque (§6.1).
- `$[[ inputs.x ]]` (step 2) and composition recipes such as `source_registry` +
  `source_image` + `source_tag` → `source_digest` (step 3). §11 only shows that they fit.
- Modelling `rules:if` truth, `workflow:rules`, or which jobs run.
- Shell semantics in `script:`. A variable read there counts as a non-image use (§5.6).
- Helm charts in variables (`UPSTREAM_CHART_REPO`, Ex1 and Ex11): they wait for M7 and M8.
- A CLI flag for the opt-out (§9).

**Anti-goals** (each one is a failure; added to the spec's list)

- Writing a pin into a variable that something other than the same pulled artifact reads: a
  push destination, a tag that is built, a script, or another image.
- Pinning a push target. Step 1 targets only pull positions. A variable that also feeds a push
  position is skipped by the sharing rule (§5.6).
- Writing into a file the user did not select (context files, §7).
- Guessing a GitLab instance, a registry host or a run-time value.
- Changing the output for any reference that has no variable (VG4).

---

## 3. Constraints

| Constraint | Source | Consequence |
|---|---|---|
| Byte-exact, idempotent edits; untouched bytes identical | spec §2 | every edit is a `Splice` inside one scalar token of one file; a definition edit appends or replaces bytes inside the value. A second run sees `…@sha256:` and reports `ok` |
| One read and one write per file (spec G3) | spec §2 | the project pass reads every file once, context files included, and writes each run file at most once |
| No secrets in files, logs, report or store | spec §2, §7.3 | the `origin` URL loses its userinfo when parsed (in CI it carries `gitlab-ci-token:<token>@`). Process env enters only through an allowlist of non-secret `CI_*` names (§6.5). Reasons quote variable **names** and parsed references, never raw variable values |
| No process env in pin-core | spec §7.1 (`Process::from_os` is the only reader) | pin-toolkit builds `ProjectEnv` from `Process.env` with the plugin's allowlist, and pin-core receives maps |
| `scan` stays pure (D10); plugins resolve only via `Ctx` (D38) | spec | the project pass is pure over texts given to it (an injected file reader, §5.3). Network calls happen only in `resolve_use` through `Ctx` |
| One file = one plugin (D11) | spec | a project pass belongs to one plugin. Context files are read for that plugin only and are never claimed or written |
| Exit codes 0/1/2 and JSON `schema_version: 1` | spec §6.4, §6.5 | no new status. The conflict is `unresolved` (exit 1). Two optional row keys are added and v1 stays (VD20, §8) |
| Performance | owner | no network request beyond today's for the same set of artifacts (memo, one decision per edit site). Local work is linear in file size plus jobs × referenced names, with composition memoised per (scope, name) |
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
  key, a push input, a trigger that forwards variables, a disabled kind, or an ignored
  reference.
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
    /// `Err(reason)` = skipped at the use site (undefined, run-time, cycle, …).
    pub value: Result<Composed, String>,
    /// From `image-paths` (D65): the user declared this scalar an image.
    pub explicit: bool,
    /// Plugin data for `resolve_use` (e.g. component parts).
    pub target: T,
}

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
    /// Process env names the project pass may read; pin-toolkit copies exactly these.
    fn project_env(&self) -> &'static [&'static str] { &[] }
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
    pub text: Result<Arc<str>, String>,
}

/// The run's files plus on-demand reads of other repository files.
pub trait ProjectFiles {
    fn run_files(&self) -> &[ProjectFile];
    /// A repository file by `rel` (read once, cached). Refuses paths that leave the git
    /// root (`..`, absolute, symlink target outside).
    fn get(&self, rel: &str) -> Option<&ProjectFile>;
    /// Repository files matching a GitLab include glob (`*`, `**`), honouring `.gitignore`.
    fn glob(&self, pattern: &str) -> Vec<String>;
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
    /// The `project_env()` names present in the process env.
    pub env: BTreeMap<String, String>,
}
pub struct Remote { pub host: String, pub path: String } // path without leading `/`, `.git`
```

`DynPlugin` gets the object-safe counterparts. `pin_core::git::origin(root) -> Option<Remote>`
parses `.git` (a directory, or a `gitdir:` file followed through `commondir`) and
`[remote "origin"] url`. It handles `https://[user@]host[:port]/path(.git)`,
`ssh://[user@]host[:port]/path`, and scp-like `user@host:path`. The port of an ssh URL is
discarded (VD24).

### 5.4 The project pass (replaces the per-file loop of `run`, spec §6.3)

`pin_core::run::run_project(routes, ctx, o, env, files) -> Report`. Per plugin, in route order:

1. **Read**: each routed file is read once. Failure → `FileError::Read`, exit 2, as today.
2. **Scan**: per-file `scan_selected` as today. Failure → `FileError::Parse`, exit 2. Then
   `project(files, env, sel)` when the plugin has one and it is enabled (§9). Per-file targets
   whose site is in `claimed` are dropped. Every per-file target whose value contains `$`
   must be claimed (an invariant, tested); `%NAME%` stays a per-file
   `unparseable reference` as today.
3. **Group** (pure): drop uses of disabled kinds and uses whose ignore key matches; both kinds
   of dropped use become occurrences (VD9, VD10). Each `Ok` use goes to the group of its
   tail leaf's site. A use whose tail is `Computed` is skipped (`the reference ends in $X
   (computed; nothing to edit)`). A use whose tail definition is `frozen` is skipped with
   the frozen reason.
4. **Share check** (pure, §5.6) per group, producing `unresolved` or `skipped` rows without a
   resolver call.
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
   `dry_run`/`check`. Context files are never written.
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

A definition that is no group's edit site is never checked and never written. A registry
prefix `REG` shared by `$REG/python:3.12` and `$REG/node:20` is fine: both pins go to the
use-site literals.

Why occurrences block: Ex1's `APP_VERSION` feeds a pulled image and a tag that is built and
pushed (`"$APP_VERSION-$CI_COMMIT_TAG"`). A digest in `APP_VERSION` would corrupt the pushed
tag. The core cannot tell a harmless reader from a harmful one, so any reader that is not the
same pulled artifact blocks (VD8). This rule also keeps push targets safe: they are never
targets, and a variable that feeds one is never written.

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

- **Roots.** `<git root>/.gitlab-ci.yml` when it exists, whether or not it was walked (VD3).
  Each `trigger: include: local:` target (a child pipeline) is its own root. Each walked file
  that no root reaches is its own root, an **orphan** (VD4; §7).
- **Header.** If the first document has only the key `spec`, the configuration is the second
  document. Otherwise it is the first. Other documents add nothing to the model; per-file
  discovery is unchanged.
- **Local includes.** `include: 'p'`, `include: ['p', …]`, `include: [{local: p}]`, nested
  any depth, with `/`-relative or relative paths against the git root, and globs
  `*`/`**` through `ProjectFiles::glob`. An include path that holds a variable is expanded
  with the include rules (§6.6). If it still does not resolve, it is **unfollowable**.
- **Unfollowable include.** A local file that is missing, unreadable, unparseable or has an
  unresolved path. The pipeline is incomplete: each of its variable uses is skipped with
  `include <f> cannot be followed (<msg>)` (VD5). Literal references are unaffected.
- **Conditional local include** (`rules:` on the entry): its definitions are frozen with
  `$X is defined in a conditionally included file (<f>)` (VD6).
- **External includes** (`project`, `remote`, `template`, `component`) are **opaque**. Their
  variables and jobs are not seen. The model assumes they define and read nothing (VD7; §12
  R1). Their own entries are still targets (component, project+ref).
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
| `image-paths` targets (D65) | depends on the consumer | as `image` | — | job scope if inside a job; else global scope (include inputs land in jobs of the opaque component). Under a `spec:` header: step 2 |
| anything else (`script`, `rules`, `tags`, inputs, …) | various | `$NAME`, `${NAME}`, `%NAME%` | — | **occurrences** only (§5.6) |

Not modelled, so the use is skipped: `${NAME:-x}`, `${NAME#…}` and anything else in `${…}`
that is not a bare name (`unsupported expansion ${…}`); `$$` (`$$ escape (not modelled)`);
`$[[ … ]]` (`$[[ … ]] interpolation (step 2)`). A `%NAME%` inside an `image` is plain text for
the Runner, so the reference stays `unparseable reference`, as today.

### 6.5 Predefined variables computed offline (VD21–VD23)

Two sources, in this order:

1. **In a GitLab CI job.** When `GITLAB_CI=true`, pin-toolkit copies the allowlisted names
   below from the process env verbatim. These are GitLab's own values and include a relative
   URL root. The `CI_PROJECT_*` and registry names are used only when `CI_PROJECT_DIR` equals
   the git root, so a job that runs pin-toolkit on another checkout does not borrow its own
   project (VD22).
2. **Derived.** Server values come from the entry of the resolve set (`gitlab_hosts`,
   `host[:port]`) whose host equals `origin.host`. Without such an entry they come from
   the primary, but only if `gitlab_explicit`. Otherwise they are unknown: the tool never
   assumes `gitlab.com` for a repository whose remote is elsewhere (VD23). Project values
   come from `origin.path` only when `origin.host` matches the chosen server entry.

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
| `CI_REGISTRY` | `registry.gitlab.com` iff host is `gitlab.com`; self-managed: CI env only | server |
| `CI_REGISTRY_IMAGE` | `CI_REGISTRY/<path lowercase>` | both |
| `CI_DEFAULT_BRANCH` | CI env only (not `origin/HEAD`, VD21) | — |

Allowlist (`GitlabCi::project_env()`): `GITLAB_CI`, `CI_PROJECT_DIR`, and the names in the
table. Never `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, `CI_REGISTRY_USER`,
`CI_DEPENDENCY_PROXY_PASSWORD`/`_USER`, or any other name.

Any other predefined name (`CI_COMMIT_*`, `CI_PIPELINE_*`, `CI_JOB_*`, `CI_MERGE_REQUEST_*`,
`CI_ENVIRONMENT_*`, …), or a `CI_`/`GITLAB_` name not in the table → `$X is set at run time`.
A name in the table that is not known here → `$X cannot be computed here (<why>)`, where
`<why>` ∈ {`no origin remote`, `origin is not on <host>`, `GitLab host not configured`,
`self-managed registry host`}.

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
  (VD26). This covers C3b's planned `$CI_SERVER_FQDN` alias (spec §4, G1).
- `{project, ref}` (C4): `project` may be computed. `ref` must be literal. The composed text
  is `{project}@{ref}` over two scalars (§5.5), and the edit lands in `ref`.
- `include:` entries in files reached through `remote`/`template` are opaque anyway. Nested
  local, project and component includes inherit the same context (research §3), which is the
  same computed set here.

### 6.7 Occurrences

Every string scalar of the merged model, in every job and at top level, is scanned for
`$NAME`/`${NAME}`/`%NAME%`. The scan includes keys under `variables:`, `script`, `rules`,
`trigger`, `inputs` of include entries (unless an `image-paths` entry declares them targets),
`services[].variables` and `environment`. Each occurrence is bound through the scope it sits
in (job, global or include) and expanded transitively through definition values. Every
definition reached gets an `Occurrence`. Target uses are not occurrences. A trigger job
gets one occurrence per forwarded variable (§6.3).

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
| 43 | external include defines/reads the same name | component with `variables: X` | not seen (assumed nothing; §12 R1) |
| 44 | trigger forwards top-level variable to child | `trigger: include: local: child.yml` | parent definition: S (also used … forwarded); child use: S `forwarded from the parent pipeline` |
| 45 | definition in a context file | §7 | S `$X is defined in <f>, which is not in this run's files` |
| 46 | use in an orphan file, defined there | component template with own `variables:` | R in file scope |
| 47 | use in an orphan file, undefined | — | S `$X is not defined in <f> or its local includes (no pipeline here includes <f>)` |
| 48 | `image-paths` under `include.*.inputs.*` with `$X` | — | composed in global scope; R/S as above |
| 49 | `image-paths` on a definition scalar | `variables.TOOLS_IMAGE` | explicit use; rule 2 waived (VD11) |
| 50 | tag spans parts under `--update` | `app:$V-alpine` | pinned, not updated (VD13) |
| 51 | a pushed reference | `PUSH_ARGS: "--destination …"`, `target_repo` input | never a target; any variable it reads is blocked by rule 2 |

---

## 7. File-set questions

| Question | Answer |
|---|---|
| A file a pipeline includes is **outside the walked set** (globs, explicit paths, a run from a subdirectory, D60-style `files`) | It is read as a **context file** (`ProjectFile.in_run = false`): its definitions, jobs and uses count, but it is never written and none of its per-file targets is reported. A group whose edit site is in a context file → `skipped ($X is defined in <f>, which is not in this run's files)` at the first use site in the run (VD2: respects the user's file selection; D60 keeps `ci/.gitlab-ci.yml` unpinned on purpose). |
| `.gitlab-ci.yml` is not walked (run from a subdirectory, D62) | Read as context to learn the scopes (VD3). |
| A file is **walked but no root includes it** (component templates, a CI library included by other projects, samples) | It is an orphan root: its own top-level and job variables plus its own local includes (VD4). Reasons say so. Its top-level definitions may be pinned. Consumers in other repositories can override or read them (§12 R1; open question Q1). |
| A file is included by several roots (main and a child, or two orphans) | Its uses are evaluated per root. Groups are formed across all roots. Different artifacts through one definition → rule 1. |
| A `.gitignore`d file is included | Read as context like any other repository file. Include globs honour `.gitignore` (VD29). |
| An include path leaves the git root | Refused: unfollowable. |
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
    Present when ≥ 1 use site differs from `file:line`.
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
  Q2 asks whether the owner prefers `2`.
- **Ignore patterns** (D41) match the composed reference **or** the use site's value as
  written (VD10).
- **Exit codes**: unchanged. A conflict is `unresolved`, so exit 1. A context file that fails
  to read or parse is not a file error, because it is not in the run: its pipeline's variable
  uses are skipped (§6.1). A run file that fails is a file error, exit 2, as today.

---

## 9. Configuration and CLI

- `[plugins.gitlab-ci] variables = true | false` (default `true`; any layer; `config show`
  lists it with its origin). `false` means no project pass, and the output is byte-identical
  to `fda6286` (S16; VD31). No environment variable and no CLI flag in step 1 (Q4).
- Nothing else is new. Predefined server values follow the existing host chain (D40,
  `--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`, `GITLAB_URI`, `CI_SERVER_HOST`). There is no key
  for a self-managed `CI_REGISTRY`, a relative URL root or a custom CI config path in step 1
  (Q3, Q5).

---

## 10. Test strategy

Typechecker first: the new types make "an edit in another file" and "a part without a site"
impossible to express wrongly (`Composed::splice` is the only way from text to bytes).

| Layer | Covers | Needs |
|---|---|---|
| Unit, `pin_core::origin` | `text`, `defs`, `tail`, `splice` (insertion at the end, range inside one leaf, refusal across leaves, non-verbatim refusal); share rules 1–5 as pure functions over hand-built `Project`s | nothing |
| Unit, `pin_core::yaml::tree` | collection anchors, merge keys, `!reference` args, spans equal `scan`'s for every scalar (property over all existing fixtures) | fixtures |
| Unit, `pin_core::git::origin` | https/ssh/scp-like, port, userinfo dropped (asserted absent from every field), `.git` suffix, worktree `gitdir:` + `commondir` | temp dirs |
| Unit, `pin_gitlab_ci::vars` | §6.5 table (derived and CI-env sources, the `CI_PROJECT_DIR` guard, unknown cases); expansion tokenizer per sink; Psych typing table (VD28) | none; the Psych table is checked once against Ruby by the builder (`nix shell nixpkgs#ruby`) and frozen as a test table |
| Unit, `pin_gitlab_ci::pipeline` | each row of §6.8, as a fixture directory → expected per-use outcome (`Ok(text, tail site)` or `Err(reason)`) and expected occurrences | `tests/fixtures/vars/<case>/` (multi-file) |
| E2E (pin-toolkit, wiremock registry + GitLab) | S1–S16: human + JSON + every edited file, as insta snapshots; exit codes | fixtures from the owner's examples, anonymised: `ex6-go-image`, `ex5-pinned`, `ex1-shared-version`, `ex4-dotenv`, `tools-image-include`, `conflict-tag`, `chain`, `component-fqdn`, `include-yaml-var`, `context-def`, `orphan-template`, `child-pipeline` |
| Properties | ∀ fixture: bytes outside ⋃ edits identical, **per file, across the project**; idempotent: second run has 0 edits; ∀ group: after its edits, every use composes to the planned text and every other use is unchanged (the post-check, asserted independently of the code path); VG4: ∀ existing fixture: output equals the frozen `fda6286` snapshot | existing harness |
| Oracle (live, `PIN_CI_LIVE=1` + `PIN_CI_LIVE_GITLAB_PROJECT`, token from env) | for each fixture directory pushed to a branch of a scratch project: `GET /projects/:id/ci/lint?content_ref=<branch>&dry_run=true&include_jobs=true&include_merged_yaml=true` → `merged_yaml` job keys `image`/`services`/`variables` must equal the model's merged view as written; per job, the dry-run job variables (if the response carries them; else record the gap) must equal the model's effective map for the names the model reads; settles `variables: {}` (VD27) | scratch project + token (human prerequisite) |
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
- [ ] set `variables = false` but still run the pass → S16 snapshot fails

Coverage gap (human, per release): Runner-side expansion (above); a self-managed instance with
a relative URL root (CI env path only); settings variables that override a pinned definition
(unobservable by design; documented in the README).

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
  fixture.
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
| R1 | Invisible readers: an external include, a component, a consuming project or a downstream pipeline in another project reads a pinned variable (for example as a push tag), or redefines it | rule 2 sees every reader in the repository. Opaque includes are a documented caveat. Q1 asks whether top-level definitions in pipelines with external includes, or in orphan files, should be frozen instead |
| R2 | A settings, pipeline or dotenv variable of the same name silently wins, so the pinned definition is dead and the row says `pinned` | README caveat; unobservable offline (research §6) |
| R3 | GitLab semantics drift (`variables: {}`, conditional includes, Psych typing, `CI_*` derivations) | frozen/skip where unsure; the CI Lint oracle per fixture; research tags kept in code comments |
| R4 | The run changes from per file to a project pass, and per-file error isolation could regress | phases 1–2 keep `FileError` per file; the existing `exit_codes.rs` and snapshot suites stay green (VG4) |
| R5 | Report shape change (rows move to definitions; fewer rows) surprises JSON readers | additive keys, v1 kept, release notes; Q2 |
| R6 | Credentials in the CI clone's `origin` URL leak | userinfo dropped at parse, a test asserts it, the URL is never stored whole |
| R7 | Size: this is an L+ milestone touching core, plugin and toolkit | split as in §15; the core types land first behind `variables = false` |
| R8 | Conservative rules skip too much in real repositories (any `script` read blocks a definition) | every skip names the reader. DF1 dogfooding measures it before a narrower rule is designed |

---

## 13. Designer's calls

| # | Decision | Reason (one line) |
|---|---|---|
| VD1 | Core models provenance (parts, sites), not artifacts; D10 refined | pin style stays format policy; only "where bytes live" is shared |
| VD2 | Context files are read, never written; edit sites there are skipped at the use site | respects the user's file selection (D60, explicit paths) |
| VD3 | `<git root>/.gitlab-ci.yml` is always a root, read as context if not walked | a subdirectory run must see the same scopes |
| VD4 | Walked files that no root reaches are their own roots (file scope) | component templates and libraries stay pinnable |
| VD5 | An unfollowable local include skips all variable uses of its pipeline | an unseen file may define any name |
| VD6 | Definitions in a conditionally included file are frozen | presence depends on run-time rules |
| VD7 | External includes are opaque (no fetch) | no network in the scan; equals today's scope |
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
| VD21 | `CI_DEFAULT_BRANCH` and self-managed `CI_REGISTRY` only from CI env | `origin/HEAD` and registry hosts are guesses |
| VD22 | CI-env `CI_*` values beat derived ones; project values only if `CI_PROJECT_DIR` = git root | GitLab's own values, but only for this checkout |
| VD23 | Server values come from the resolve-set entry matching the origin host, else from an explicit primary, else unknown | never guess an instance |
| VD24 | Parse `.git/config` (origin only, no `include`/`insteadOf`), no `git` subprocess | no runtime tools (spec §2) |
| VD25 | Edits through aliases land at the anchor's scalar | that is where the bytes are |
| VD26 | Component pins keep the written prefix (`$CI_SERVER_FQDN/…`) | G1's plan; the variable is the point |
| VD27 | Job `variables: {}` → skip until the oracle settles it | docs and source disagree (research §1) |
| VD28 | Plain scalars whose YAML 1.1 (Psych) reading differs from their text skip every use that reads them | `1.20` is `1.2` to GitLab; composing or appending would name another artifact |
| VD29 | Include globs honour `.gitignore` | ignored files are usually not committed |
| VD30 | Human suffix lists ≤ 3 use sites | readable lines; JSON has all |
| VD31 | Opt-out key `variables`, default on, no flag/env | the feature is the default; minimal surface |
| VD32 | A conflict is `unresolved`, not a new status | JSON v1 has five statuses; exit 1 is the right signal |

When merged into the spec, VD1–VD32 become D73 onward, and the owner's calls in this document
are recorded with "By: owner".

---

## 14. Open questions

- Q1. Top-level definitions that unseen configuration may read (pipelines with external
  includes; orphan files consumed by other projects): pin them (VD4, VD7, current design) or
  freeze them by default?
- Q2. JSON: keep `schema_version: 1` with additive keys (VD20), or bump to `2` because rows
  move to definitions?
- Q3. Add `[plugins.gitlab-ci]` keys now for a self-managed `CI_REGISTRY` and a relative URL
  root, or wait for a request?
- Q4. Is the config-only opt-out enough, or are `--no-variables` /
  `PIN_TOOLKIT_VARIABLES` wanted?
- Q5. Custom CI config path (project setting): add a `pipeline-roots` key, or keep
  `.gitlab-ci.yml` plus orphans?
- Q6. Order with G1: build C3b discovery (`include: - component:` with a literal host) first
  as G1, or fold it into this milestone? This design works either way. If G1 is not built
  when this starts, its discovery becomes the first task here.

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
- Milestone split. Suggested: V1a `yaml::tree` + `origin` types + `run_project` with zero drift
  (S14, S16); V1b pipeline files, merge, structure; V1c scopes, expansion, predefined,
  include entries (+C3b if Q6 says so); V1d grouping, sharing, routing, post-check, rows; V1e
  fixtures, oracle, README, spec amendments.

---

## 16. Amendments to the main spec (on acceptance)

| Spec section | Change |
|---|---|
| §2 Goals/anti-goals | add VG1–VG5 and the anti-goals of §2 here |
| §4 C1/C2 | `$VAR` → resolved per §6.8 (was `skipped (unparseable reference)`) |
| §4 C3b/C4 | computed `CI_*` in include entries (§6.6) |
| §6.2 | `pin_core::origin`, `Plugin::{project_env, project, resolve_use}`, `ProjectFiles`, `ProjectEnv` |
| §6.3 | `run_project`: per-plugin project pass; one read and one write per file kept |
| §6.4 | optional row keys `variable`, `uses`; human suffix |
| §6.9 | `yaml::tree` (collection anchors, merge keys, `!reference` args) |
| §7.1 | `[plugins.gitlab-ci] variables` |
| §10 | new milestone "V1 variable resolution, step 1" after G1 (or with it, Q6) |
| §12 | D73+ from §13 |
| README | variables section: what is resolved, the skip reasons, the settings-variable caveat |

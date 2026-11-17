# How GitLab CI defines, merges, passes and expands variables

Image and chart references in `.gitlab-ci.yml` often contain variables. Whether a tool can resolve such
a reference from a repository checkout depends on three questions: where the variable is defined, when
and by whom the reference is expanded, and which definition wins. This page answers them for the
places where references appear (`include:`, `image:`, `services:`, `variables:`, scripts, component
inputs).

Tags used below:

- **[doc]** stated in the GitLab documentation;
- **[src]** read in the source of GitLab (`gitlab-org/gitlab`, `master`) or GitLab Runner (`main`) at the
  time of writing; implementation details can change between releases;
- **[observed]** seen on one GitLab instance (via the CI Lint API and job logs; version not recorded),
  not documented;
- **[unverified]** inferred, not tested.

Sources are listed in [References](#references).

## 1. Where variables are defined

| Site | Behaviour |
|---|---|
| Top-level `variables:` | Applies to all jobs as defaults; a job's own variable of the same name wins. An entry is a scalar or a map with `value`, `description`, `expand`, `options` [doc 1][doc 2] |
| Job `variables:` | The map form allows only `value` and `expand`; `description` and `options` are for top-level variables [doc 1] |
| `default:` | Cannot contain `variables` [doc 2] |
| `workflow:rules:variables` | Conditional; become default variables for all jobs and override top-level `variables:` [doc 1] |
| `rules:variables` (job) | Conditional; the highest of the YAML levels [doc 1] |
| `parallel:matrix` | Each matrix entry becomes job variables and overrides a same-named job variable; a list value yields several jobs [src] |
| Hidden jobs (`.name:`) | Ordinary entries without special variable semantics; their variables reach only jobs that `extends` them [doc 3] |
| `extends:` | Applied after includes are merged; hashes (including `variables`) deep-merge, the extending job wins [doc 3]. A job with `variables: null` drops inherited variables [doc 3] |
| `!reference [.job, variables, KEY]` | Resolved after includes and `extends`; can select a whole `variables` map or one entry [doc 3] |
| YAML anchors and `<<` | Resolved by the YAML parser, per file; anchors cannot be used across files [doc 3] |
| `inherit:variables` | `false` means no top-level variables for the job; a list means only those [doc 2] |
| Service `variables:` | Environment of that service container only; not part of the set used to expand `image` / `services:name` [src] |
| Dotenv reports (`artifacts:reports:dotenv`) | Created at run time by an earlier job; available to later jobs that depend on it [doc 4] |
| Project, group, instance CI/CD settings, pipeline, trigger, schedule and manual-run variables | Defined outside the repository |

Typing: variable values are parsed as YAML before GitLab sees them. The documentation warns that
`VAR: 012345` loses its leading zero and tells users to quote such values [doc 1]. Values like `1.10`
or `yes` are likely to be typed by the YAML parser too [unverified]; quote version strings that look
numeric.

Open: the documentation says a job with `variables: {}` skips the default variables, while a reading of
the source suggests it does not [unverified]. Use `inherit:variables: false` where it matters.

## 2. Merging across included files

- Files are merged in order; nested includes first, later includes override earlier ones, and the main
  `.gitlab-ci.yml` is merged last and wins. Hashes merge deeply; arrays (`script`, `rules`, `services`)
  and scalars are replaced [doc 5].
- "Variables are only evaluated after all the files are merged together. A job in an included file
  might end up using a variable value defined in a different file." [doc 5] Variables from the main file and all
  includes form one map; a job in file A can use a variable defined in file B.
- A component's top-level `variables:`, jobs and hidden jobs land in the consumer's merged configuration
  under the same rules [doc 6]. If the consumer defines the same top-level variable, the consumer's
  value wins, and the component's own jobs and rules then see it too [observed].
- Included files can themselves use `include:inputs`; values are visible only in the file that declares
  the `spec:` header, so they have to be passed on explicitly [doc 7].

## 3. Variables inside `include:` entries

`include:` is processed before any YAML `variables:` are evaluated [src].

- **Usable**: predefined project and pipeline variables, instance/group/project CI/CD settings
  variables, and trigger, schedule and manual-run variables [doc 5]. The source supplies a somewhat
  broader set (for example `CI_SERVER_*`, `CI_PROJECT_*`, `CI_COMMIT_*`) [src]; the documentation lists
  fewer, so rely only on documented ones for anything that must not break.
- **Not usable**: variables from `variables:` anywhere in the YAML (top level, job, included files,
  `workflow:rules:variables`) [doc 5]. An undefined variable expands to an empty string [src].
- **Where**: string values of an include entry (`project`, `ref`, `file`, `local`, `remote`, `template`,
  `component`), not the `inputs:` map or `rules` [src].
- **How**: `$NAME`, `${NAME}` and `%NAME%`, single pass (a variable's value is not expanded again), no `$$`
  escape [src].
- **Nested includes**: `local`, `project` and `component` files pass their variable context on to
  their own `include:` entries; `remote` and `template` files do not [src]. The documentation says no
  variables are available in the include section of nested includes [doc 5].
- **Child pipelines**: a `trigger:include` path is expanded in the child pipeline's context with only
  forwarded variables; dynamic (artifact-generated) child pipelines cannot use variables in their
  `include` [doc 8].
- A component version taken from a YAML `variable` would therefore expand to empty and fail [src];
  [observed] on one instance: `…/version@$REF` with a global `REF` was rejected (`content not found`).

Consequence: only the literal parts of an include string can be pinned (for example `@1.2.0` or a commit
SHA); a prefix built from predefined variables such as `$CI_SERVER_FQDN` is context.

## 4. Component inputs

- `$[[ inputs.NAME ]]` is plain text substitution, performed when the component file is fetched,
  **before** it is merged. The result must be valid YAML. Inputs may appear in values and in keys such as
  job names [doc 7].
- Inputs are not variables. CI/CD variables cannot change an input; "inputs can use CI/CD variables,
  but have the same limitations as `include`" [doc 7].
- An input value of `$VAR` is **not** expanded at include time. It is copied into the template, and
  whatever consumes that place expands it later [src]. For example, `image: foo:$[[ inputs.tag ]]` with
  `tag: "$V"` becomes `image: foo:$V` in the merged configuration.
- Interpolation functions can be chained (at most 3 per block): `expand_vars` expands variables at include
  time, but only those usable in `include`, unmasked, not environment-scoped, and without nested
  expansion; unknown `$X` stays literal. Others: `truncate`, `posix_escape`, `split`, `default` [doc 7].
- `spec:component` exposes `$[[ component.name ]]`, `$[[ component.version ]]` and related fields [doc 7].

Because of the first two points, the merged configuration shown by CI Lint or the pipeline editor
contains `$NAME` where an input was `$NAME`; the resolved value appears in the job log.

### Where an input ends up decides who expands it

Measured on one GitLab instance with the CI Lint API (`include_jobs=true`) and job logs [observed]:

| The input ends up in | Expanded by, when | Variables available |
|---|---|---|
| `script`, `before_script` | The job's shell, at run time | All, including dotenv from earlier jobs |
| job `variables:` | GitLab, then the runner and the shell | All |
| `image`, `services` | The runner, at job start | The job's variables (see section 5) |
| `tags`, `resource_group`, `environment` | GitLab, when the job is created | CI files, settings, predefined; no dotenv |
| `rules:if` | GitLab, when the pipeline is created | As above; compared as a bare `$NAME` |
| `expand_vars` in the template | GitLab, at include time | Predefined and unmasked settings variables only; a variable from the consumer's `variables:` stayed as text |
| job name, `stage` | Nobody | None; a job named `x-$SUFFIX` kept the `$`, and `stage: $STAGE` was rejected |
| the component `@version` in `include` | GitLab, at include time | Settings, trigger/schedule/manual variables, a few predefined; not the CI files' `variables:` |

A variable that a job writes to a dotenv report reaches the scripts and variables of later jobs (in a
later stage or listed in `needs`) but never `rules` [doc 4][observed].

## 5. Expansion at each place

| Place | Expanded by | Syntax | Undefined | Nested |
|---|---|---|---|---|
| `include:` strings | GitLab, at pipeline creation | `$V` `${V}` `%V%` | Empty | No |
| `variables:` values | GitLab before the job is sent, then the Runner | `$V` `${V}` `%V%`; `$$` and `%%` left alone | Kept for the Runner | Yes; ordered by dependency, cycles are a pipeline error |
| `image`, `services:name` | The **Runner**, at job start | `$V` and `${V}` only | Empty | Values of other `variables:` are already expanded by GitLab |
| `script` | The shell | Shell rules | Shell rules | Shell |
| `rules:if` | GitLab | `$V` | | |

The documentation's "where variables can be used" table assigns `image` and `services` to the Runner [doc 9].
GitLab passes `job.options[:image]` to the Runner verbatim [src]. The Runner expands it with Go's
`os.Expand` (`ExpandValue` in `common/spec/variables.go` calls `os.Expand(value, b.Get)`; the Docker
executor's `expandImageName` calls it for the image name) [src 1][src 2]. Go's rules [go]:

- `$NAME` and `${NAME}` are replaced; the name is `[A-Za-z0-9_]+`; an undefined name is the empty string;
- inside `${…}` everything up to `}` is the name, so a shell form such as `${TAG:-latest}` is looked up
  as a variable called `TAG:-latest` (empty); `%NAME%` is not expanded, and neither is anything exported in
  `script`.

The variables visible there are everything in the job payload (job and merged global variables,
predefined, settings, dotenv, trigger variables) plus the runner's configured environment, not shell
exports from `script` [doc 9]. A variable with `expand: false` is raw: references to it keep its literal text [doc 1].

## 6. Precedence

When the same name is set in several places, the highest wins [doc 1]:

1. Pipeline/scan execution policy variables
2. Manual job variables
3. Pipeline variables (run-pipeline page, schedules, pipelines API, triggers API, push options, upstream pipelines)
4. Project variables
5. Group variables (closest subgroup wins)
6. Instance variables
7. Dotenv report variables from jobs in `dependencies` or `needs`
8. `.gitlab-ci.yml` variables: `rules:variables` in a job, then job `variables`, then `workflow:rules:variables`, then top-level `variables`
9. Deployment variables
10. Predefined variables (a few, such as `CI_ENVIRONMENT_*` and `CI_PAGES_URL`, cannot be overridden)

Consequence for tools: a value written to a YAML variable can be shadowed by a same-named settings,
group, instance or pipeline variable, and that cannot be detected from the repository. Report it as a
standing caveat. Within the YAML, a job's variables override top-level ones for that job's `image:`.

## 7. Predefined variables that a checkout can reproduce

Derivable from the `origin` URL (plus the instance host) [src]: `CI_SERVER_HOST`, `CI_SERVER_PORT`
(always set; 443 or 80 by default), `CI_SERVER_PROTOCOL`, `CI_SERVER_URL`, `CI_SERVER_FQDN` (host plus a
non-standard port plus any relative URL root), `CI_PROJECT_PATH`, `CI_PROJECT_NAME` (the last path
segment, not the display title), `CI_PROJECT_NAMESPACE`, `CI_PROJECT_ROOT_NAMESPACE`, the `*_SLUG`
variants, `CI_API_V4_URL`, `CI_TEMPLATE_REGISTRY_HOST` (default `registry.gitlab.com`, overridable), and
`CI_DEPENDENCY_PROXY_*` (always with `:port`) [doc 10].

Approximate or not derivable: `CI_REGISTRY` and `CI_REGISTRY_IMAGE` (only gitlab.com has a known registry
host; self-managed instances configure their own), the relative URL root, `CI_DEFAULT_BRANCH` (a project
setting), and everything job- or pipeline-time: `CI_COMMIT_*`, `CI_PIPELINE_*`, `CI_JOB_*`,
`CI_REGISTRY_USER` and `CI_REGISTRY_PASSWORD` [doc 10].

## 8. What a static reader can and cannot resolve

Can model:

- the variable map: parse the files reachable through `include:local` (and project, component or remote
  files when they can be fetched), merge in GitLab's order, then apply `extends` and `!reference`;
- the effective variables of a job's `image:`/`services:name` from job and top-level `variables:`, honouring
  `inherit:variables`; conditional variables (`rules:variables`) only as candidates;
- runner-side expansion with `$NAME` and `${NAME}` only, recursive expansion of other variables' values,
  undefined as empty;
- include-string expansion against predefined and settings variables only;
- `$[[ inputs.x ]]` substitution, because it is pure text substitution on known files.

Cannot, or must report as skipped, with a reason:

1. variables defined outside the repository (settings, group, instance, trigger, schedule, manual, dotenv,
   `CI_COMMIT_*`, `CI_PIPELINE_*`, job-only variables);
2. a variable used in an `include:` entry but defined only in YAML `variables:` (GitLab expands it to empty);
3. variables in the `include` of remote or template nested files, in dynamic child pipelines, or in
   `trigger:include` paths;
4. conditional definitions, unless every candidate value resolves to the same artifact;
5. matrix variables with several values, or `expand: false` values containing `$`;
6. shell forms (`${VAR:-x}`, `${VAR#…}`), `%VAR%` and `$$` inside `image:`: Runner semantics differ from
   the shell and from GitLab's own expansion;
7. cycles, unknown `extends`/`!reference` targets, and strings that still contain `$` or `$[[` after
   substitution;
8. includes that cannot be fetched.

Existing tools do not fill the gap. CI Lint (`POST /projects/:id/ci/lint`, also behind
`glab ci config compile`) returns the merged YAML with variables **unexpanded** and no source positions,
and needs network access and a token [doc 11]. Renovate's GitLab CI manager extracts `image`, `services`
and `include:component` references but does not resolve variables; it supports registry aliases by text
replacement [src 3].

## References

Documentation (base `https://docs.gitlab.com/ci/`):

- [doc 1] Variables, including precedence and `expand` — https://docs.gitlab.com/ci/variables/
- [doc 2] CI/CD YAML syntax reference (`variables`, `default`, `inherit`) — https://docs.gitlab.com/ci/yaml/
- [doc 3] Optimise configuration: `extends`, `!reference`, anchors — https://docs.gitlab.com/ci/yaml/yaml_optimization/
- [doc 4] Artifact reports, dotenv — https://docs.gitlab.com/ci/yaml/artifacts_reports/
- [doc 5] Use CI/CD configuration from other files (`include`, merge order, variables in include) — https://docs.gitlab.com/ci/yaml/includes/
- [doc 6] CI/CD components — https://docs.gitlab.com/ci/components/
- [doc 7] CI/CD inputs, interpolation functions, `spec:component` — https://docs.gitlab.com/ci/inputs/
- [doc 8] Downstream pipelines, and their troubleshooting page — https://docs.gitlab.com/ci/pipelines/downstream_pipelines/ and https://docs.gitlab.com/ci/pipelines/downstream_pipelines_troubleshooting/
- [doc 9] Where variables can be used — https://docs.gitlab.com/ci/variables/where_variables_can_be_used/
- [doc 10] Predefined variables — https://docs.gitlab.com/ci/variables/predefined_variables/
- [doc 11] Lint API — https://docs.gitlab.com/api/lint/

Source:

- [src 1] GitLab Runner, `ExpandValue` — https://gitlab.com/gitlab-org/gitlab-runner/-/blob/main/common/spec/variables.go
- [src 2] GitLab Runner, Docker executor `expandImageName` — https://gitlab.com/gitlab-org/gitlab-runner/-/blob/main/executors/docker/docker.go
- GitLab: `lib/gitlab/ci/config/external/mapper/variables_expander.rb`, `lib/expand_variables.rb`,
  `lib/gitlab/ci/build/image.rb`, `lib/gitlab/ci/variables/builder.rb` under https://gitlab.com/gitlab-org/gitlab/-/tree/master
- [src 3] Renovate `gitlabci` manager — https://docs.renovatebot.com/modules/manager/gitlabci/

Language:

- [go] `os.Expand` — https://pkg.go.dev/os#Expand

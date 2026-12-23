## Executive Summary

Resolving container images and Helm charts across GitLab CI/CD pipelines and JFrog Artifactory requires decoupling **artifact identity** from **syntactic serialization**. Across GitLab components, templates, and Helm values files, the same underlying artifact is routinely fragmented across differently named parameters (`repository` + `tag`, `oci_repo` + `chart_name`, `target_repo` + `target_image`), transformed across promotion/mirroring boundaries, and interpolated across four distinct execution phases.

To formalize this cleanly for both human engineers and automated resolution agents, any artifact reference can be modeled as a **7-tuple Canonical Coordinate** $C = (\sigma, h, k, \pi, a, \tau, \delta)$ aligned with the OCI Distribution Specification and Package URL (`pkg:oci`) conventions:

1. **Canonical Algebra & Combinatorics:** Every single-artifact decomposition in GitLab or Helm is an **order-preserving contiguous partition (cut-set)** of the canonical token sequence $\langle \sigma, h, k, \pi, a, \tau, \delta \rangle$, while multi-artifact components (mirrors, promotions, promotion checks) act as **dual-coordinate operators** $(C_{\text{src}}, C_{\text{dst}})$ governed by deterministic projection rules (such as implicit tail-appending in `helm push` or URL-derived namespace injection in `mirror-chart`).
2. **Required Resolution Inputs:** Because component authors name input parameters arbitrarily and place slash-cuts at different depths along $k / \pi / a$, a general resolution engine strictly requires three input sets: **(a) Environment Topology & Credentials** (Artifactory host, access method, repository catalog/permissions), **(b) Per-Interface Semantic Role Bindings** mapping component/value keys to canonical coordinate slices, and **(c) Runtime Variable Contexts** for pipeline-time expressions (`$CI_COMMIT_TAG`, `%PLACEHOLDER%`).
3. **Automated Input Detection:** Static analysis of GitLab `spec:inputs` metadata (`regex`, `default`, `description`), template usage sinks (`helm pull`, `helm push`, `crane`, `/v2/promote`), and Helm template string concatenations can automatically infer coordinate roles with high precision, isolating only the slash-boundary split between `repo_key`, `repo_path`, and `artifact_name` for disambiguation against Artifactory's repository key catalog.

## Detailed Findings & Synthesis

### 1. Artifactory Storage, Routing, and Resolution Mechanics (Verified Specification)

#### 1.1 Access Methods and the Repository-Path Invariant

JFrog Artifactory exposes Docker and OCI registries through three configurable access methods: **Repository Path**, **Subdomain**, and **Port**.

| **Access Method**   | **Registry URL Pattern**               | **First Path Segment After Host**                            | **Applicable Scope**                                         |
| ------------------- | -------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ |
| **Repository Path** | `<host>/<repo_key>/<image_path>:<tag>` | `repo_key` (Artifactory repository key)                      | Standard SaaS (`<org>.jfrog.io/<key>`) and Self-Managed path routing |
| **Subdomain**       | `<repo_key>.<host>/<image_path>:<tag>` | First segment of `image_path` (`repo_path` or `artifact_name`) | Production setups using wildcard DNS/TLS (`*.registry.example.com`) |
| **Port**            | `<host>:<port>/<image_path>:<tag>`     | First segment of `image_path` (`repo_path` or `artifact_name`) | Legacy self-managed reverse-proxy mappings                   |

**Formal Invariant:** Under the **Repository Path** method, for any reference whose authority matches the Artifactory host $h_{\text{arti}}$, the first path segment is strictly the Artifactory repository key $k$. Under Subdomain or Port methods, $k$ is encoded in the authority ($h$) rather than the path. For all external registries ($h \neq h_{\text{arti}}$, such as `ghcr.io`, `docker.io`, or `$CI_REGISTRY`), Artifactory repository keys do not exist ($k = \varnothing$), and the first path segment is an upstream namespace ($\pi$).

#### 1.2 Package Types (`docker`, `oci`, `helmoci`, `helm`)

Artifactory distinguishes four repository package types relevant to container images and Helm charts:

| **Package Type** | **Storage & Protocol**                                   | **Client Pull / Push Address**                               | **Registry API & Promotion Behavior**                        |
| ---------------- | -------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ |
| `docker`         | OCI / Docker V2 images                                   | `<host>/<key>/<path>:<tag>`                                  | Serves `/v2/<key>/<path>/manifests/<ref>` and `/v2/<key>/<path>/tags/list`; supports `POST /artifactory/api/docker/<key>/v2/promote`. |
| `oci`            | General OCI artifacts (images, Helm charts, WASM, SBOMs) | `oci://<host>/<key>/<path>/<name>:<version>` (Helm) or `<host>/<key>/<path>:<tag>` | Fully compliant with the OCI Distribution Spec (`helm push` / `helm pull oci://...`). |
| `helmoci`        | OCI artifacts with Helm chart metadata indexing          | `oci://<host>/<key>/<path>/<name>:<version>`                 | Uses the exact same OCI protocol and Docker access method as `oci`, supports `POST /artifactory/api/docker/<key>/v2/promote`, and additionally extracts `Chart.yaml` metadata for Artifactory's Packages UI and `jf helm` build-info. |
| `helm`           | Classic HTTP chart repository (`index.yaml`)             | `https://<host>/artifactory/api/helm/<key>`                  | Non-OCI HTTP repository; `helm push` to `oci://` fails.      |

#### 1.3 Repository Classes (`rclass`) and Virtual Resolution Rules

Querying `GET https://<host>/artifactory/api/repositories/<key>` returns the repository metadata, including `rclass` (`local`, `remote`, `virtual`, or `federated`) and, for virtual repositories, the ordered `repositories` member list.

When resolving an artifact through a **Virtual Repository**, Artifactory evaluates candidates according to the following strict precedence rules:

1. **Disabled / Filtered Repositories:** Any member repository with **Disable Artifact Resolution** enabled is skipped, and any artifact matching a repository's **Exclude Patterns** (or failing its **Include Patterns**) is filtered out.
2. **Priority Resolution Override:** If one or more member repositories have **Priority Resolution** enabled, Artifactory queries *only* those prioritized repositories first (for Docker/OCI repositories, tag merging across prioritized repositories additionally requires the system property `resolveDockerTagsByTimestamp=true`).
3. **Standard Member Order (Default):** Otherwise, Artifactory searches **all included local (and federated) repositories in their exact listed order**, followed by **all included remote repositories in their exact listed order**, returning the first match.
4. **Write Isolation:** Pushing to a virtual repository succeeds *only* if a **Default Deployment Repository** (which must be a local repository) is configured; otherwise, Artifactory rejects the push.

#### 1.4 Registry API Edge Cases During Resolution

- **Docker Hub `library/` Normalization:** Official Docker Hub images (single-segment names like `alpine` or `nginx`) reside under `library/<name>` upstream. When queried through an Artifactory remote or virtual repository, `GET /v2/<key>/alpine/manifests/<tag>` transparently injects `library/` and returns `200 OK`, whereas `GET /v2/<key>/alpine/tags/list` does *not* inject `library/` and returns `404 NAME_UNKNOWN` unless queried as `GET /v2/<key>/library/alpine/tags/list`. Multi-segment paths (`alpine/helm`) and local repositories do not undergo `library/` rewriting.

- **HTTP `403` vs. `404` Ambiguity:** A missing tag in a single local or remote repository returns `404 Not Found`. In a virtual repository—or when a user lacks read permissions on one of the virtual's underlying members—Artifactory may return `403 Forbidden` for a non-existent tag unless **Hide Existence of Unauthorized Resources** is enabled (which converts unauthenticated unauthorized/missing responses to `404`, while authenticated users lacking permissions still receive `403`).

- **Multi-Architecture Manifest Lists / OCI Indexes:** Requesting `/v2/<key>/<path>/manifests/<tag>` without an explicit `Accept` header may cause a registry to return a single platform manifest (or legacy schema v1 manifest) rather than the multi-arch index. To resolve the canonical multi-arch digest, clients must send:

  HTTP

  ```
  Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json
  ```

  and read the `Docker-Content-Digest` response header (via `HEAD` or `GET`).

- **Tag Pagination:** `/v2/<key>/<path>/tags/list` paginates results using `?n=<count>&last=<tag>` and RFC 5988 `Link: <...>; rel="next"` headers. For virtual repositories, this list is the union of tags across all accessible members (and upstream remotes).

### 2. The Canonical Coordinate Model

To eliminate ambiguity across tools, protocols, and variable naming schemes, every artifact reference—whether a Docker image, an OCI Helm chart, or a classic Helm chart—normalizes into a **7-tuple Canonical Coordinate** $C$:

$$C = (\sigma, \; h, \; k, \; \pi, \; a, \; \tau, \; \delta)$$

| **Symbol** | **Field Name**  | **Domain & Grammar**                                 | **Semantics & Defaults**                                     |
| ---------- | --------------- | ---------------------------------------------------- | ------------------------------------------------------------ |
| $\sigma$   | `scheme`        | `""` | `"oci://"` | `"https://"`                     | Transport protocol prefix. `""` for Docker/container references; `"oci://"` for OCI Helm charts; `"https://"` for classic Helm repositories. |
| $h$        | `host`          | `<fqdn>[:<port>]`                                    | Registry authority. Defaults to `"docker.io"` if omitted in bare Docker references (detected when the first segment contains neither `.` nor `:` and is not `"localhost"`). |
| $k$        | `repo_key`      | `[a-zA-Z0-9._-]+` \| $$\varnothin$                   | Artifactory repository key (e.g., `teama-docker-dev-local`). Non-empty iff $h$ is an Artifactory host using Repository Path routing; $\varnothing$ for external registries. |
| $\pi$      | `repo_path`     | `([a-z0-9._-]+(/?[a-z0-9._-]+)*)` | `""`             | Intermediate namespace/directory path inside the repository (e.g., `myapp`, `myapp/charts/upstream`, or `library` for official Docker Hub images). May be empty (`""`). |
| $a$        | `artifact_name` | `[a-z0-9]+((\.|_|__|-+)[a-z0-9]+)*`                  | Leaf image or chart name (e.g., `api`, `alpine`, `mychart`). Always the final slash-delimited path segment before `:` or `@`. |
| $\tau$     | `tag`           | `[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}` \| $$\varnothin$ | Mutable tag or chart SemVer version (e.g., `1.4.0`, `1.2.3`). Defaults to `"latest"` in Docker runtimes if both $\tau = \varnothing$ and $\delta = \varnothing$. |
| $\delta$   | `digest`        | `sha256:[0-9a-f]{64}` \| $$\varnothin$               | Immutable content-addressable manifest digest. When both $\tau$ and $\delta$ are present, $\delta$ is authoritative for resolution and $\tau$ is advisory metadata. |

#### 2.1 Canonical Serialization & PURL Bijection

Given a populated coordinate $C$, its canonical URI/reference forms and its standardized **Package URL (`pkg:oci`)** are uniquely determined:

- **Container Image Reference ($\sigma = \text{""}$):**

  $$\text{ImageRef}(C) = h \;/\; [k \;/]\; [\pi \;/]\; a \;[:\tau]\; [@\delta]$$

- **OCI Helm Chart Reference ($\sigma = \text{"oci://"}$):**

  $$\text{OciChartRef}(C) = \text{oci://} h \;/\; [k \;/]\; [\pi \;/]\; a \;[:\tau]\; [@\delta]$$

- **Classic Helm Reference ($\sigma = \text{"https://"}$):**

  $$\text{ClassicHelmRepo}(C) = \text{https://} h \text{/artifactory/api/helm/} k \quad \text{with selector } (a, \tau)$$

- **Canonical Package URL (`purl-spec` `pkg:oci`):**

  $$\text{PURL}(C) = \texttt{pkg:oci/} a \texttt{@} \delta \texttt{?repository\_url=} \text{encode}(h / [k /] [\pi /] a) [\texttt{\&tag=} \tau]$$

  *(Per the `pkg:oci` specification, namespaces are prohibited in the PURL path; the full registry and repository hierarchy are encoded inside `repository_url`, with the digest as version and tag as an optional qualifier.)*

### 3. Combinatoric Taxonomy of Decomposition & Composition

Any pipeline component, CI template, or Helm `values.yaml` schema decomposes a canonical coordinate $C$ into a tuple of input fields $\vec{I} = (I_1, I_2, \dots, I_m)$ and later composes them via an operator $\Phi(\vec{I}) \mapsto C$.

#### 3.1 Combinatoric Partitioning of a Single Coordinate (Contiguous Cut-Sets)

Consider the ordered sequence of the 5 primary non-digest coordinate components:

$$L = \langle h, \; k, \; \pi, \; a, \; \tau \rangle$$

Between these 5 elements lie **4 structural cut boundaries**:

$$b_1: (h \mid k), \quad b_2: (k \mid \pi), \quad b_3: (\pi \mid a), \quad b_4: (a \mid \tau)$$

Choosing any subset of active cut boundaries $B \subseteq \{b_1, b_2, b_3, b_4\}$ produces $2^4 = 16$ distinct **contiguous partitions** of $L$ into $m = |B| + 1$ input fields. Furthermore, because $\pi$ is a variable-depth slash path ($\pi = s_1 / s_2 / \dots / s_r$), the boundary between "repository input" and "image/chart input" can slide across any slash inside $k / \pi / a$.

The table below enumerates the canonical combinatoric patterns observed in practice:

| **Arity (m)**                                       | **Active Cuts**                       | **Partition Shape (Canonical Slices)**                       | **Real-World Examples in GitLab / Helm**                     |
| --------------------------------------------------- | ------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ |
| **$m = 1$** (Monolithic)                            | $\varnothing$                         | $\langle h/k/\pi/a:\tau[@\delta] \rangle$                    | GitLab `image:` string, `services:` string, `kaniko-build` `destination`, single-string Helm `image:` value |
| **$m = 2$** (Host vs. Rest)                         | $\{b_1\}$                             | $\langle h \rangle, \; \langle k/\pi/a:\tau \rangle$         | Registry-parameterized jobs (`$REGISTRY/$IMAGE_REF`)         |
| **$m = 2$** (Repo+Path vs. Tag)                     | $\{b_4\}$                             | $\langle h/k/\pi/a \rangle, \; \langle \tau \rangle$         | Standard Helm `image.repository` + `image.tag`; runtime tag-override scripts (`${IMAGE%:*}:$TAG`) |
| **$m = 2$** (OCI Repo vs. Name)                     | $\{b_3\}$                             | $\langle \sigma h/k/\pi \rangle, \; \langle a \rangle$       | `helm push <chart.tgz> oci://<host>/<key>/<path>` (where $a$ and $\tau$ are extracted from `Chart.yaml`) |
| **$m = 3$** (Host / Repo+Path / Tag)                | $\{b_1, b_4\}$                        | $\langle h \rangle, \; \langle k/\pi/a \rangle, \; \langle \tau \rangle$ | Multi-registry Helm charts (`image.registry` + `image.repository` + `image.tag`) |
| **$m = 3$** (Repo / Name / Version)                 | $\{b_3, b_4\}$                        | $\langle \sigma h/k/\pi \rangle, \; \langle a \rangle, \; \langle \tau \rangle$ | `chart-promote-check` (`from_chart_repo` without scheme + `chart_name` + `version`); Helm `dependencies[]` (`repository` + `name` + `version`) |
| **$m = 3$** (Full Chart URI + Redundant Name + Ver) | $\{b_4\}$ + duplicate $a$             | $\langle \sigma h/k/\pi/a \rangle, \; \langle a \rangle, \; \langle \tau \rangle$ | `helm pull oci://<host>/<key>/<path>/<chart> --version <ver>` (`upstream_chart_repo` already contains $a$, while `upstream_chart_name` duplicates $a$ for unpacked folder naming) |
| **$m = 4$** (Host / Repo+Subpath / Image / Tag)     | $\{b_1, b_3, b_4\}$ *(mid-$\pi$ cut)* | $\langle h \rangle, \; \langle k/\pi \rangle, \; \langle a \rangle, \; \langle \tau \rangle$ | `mirror-image` target (`target_registry`, `target_repo: key/subpath`, `target_image`, `target_tag`); `helm-build-push` (`oci_registry`, `oci_repo: key/subpath`, `chart_name`, `chart_version`) |
| **$m = 4$** (Host / Bare Key / Subpath+Image / Tag) | $\{b_1, b_2, b_4\}$ *(root-$k$ cut)*  | $\langle h \rangle, \; \langle k \rangle, \; \langle \pi/a \rangle, \; \langle \tau \rangle$ | `image-promote` (`registry`, `source_repo: bare_key`, `image_name: subpath/img`, `tag`); `mirror-image` source when pulling from Artifactory (`source_registry`, `source_image: key/subpath/img`, `source_tag`) |
| **$m = 5$** (Fully Atomic)                          | $\{b_1, b_2, b_3, b_4\}$              | $\langle h \rangle, \; \langle k \rangle, \; \langle \pi \rangle, \; \langle a \rangle, \; \langle \tau \rangle$ | Fully normalized configuration catalogs or PURL builders     |

#### 3.2 Sliding-Cut Equivalence Theorem

Two decompositions $\vec{I}_A$ and $\vec{I}_B$ over the same host $h$, repository key $k$, and tag $\tau$ resolve to the **exact same logical repository path** whenever their slash-joined middle segments are associative:

$$(k \oplus \pi_1) \oplus (\pi_2 \oplus a) \;\equiv\; k \oplus (\pi_1 \oplus \pi_2 \oplus a) \;\equiv\; k / \pi / a$$

For example, `mirror-image` (`target_repo = "teama-docker-dev-local/myapp"`, `target_image = "tool"`) and `image-promote` (`source_repo = "teama-docker-dev-local"`, `image_name = "myapp/tool"`) place the cut at $b_3$ versus $b_2$, respectively, yet compose to the identical coordinate path `teama-docker-dev-local/myapp/tool`.

#### 3.3 Non-Monotonic & Dual-Coordinate Operators

Beyond simple string concatenation, CI/CD components implement **five higher-order composition operators**:

1. **Scheme Coercion ($\Phi_{\text{scheme}}$):**

   - *Prepend:* `chart-promote-check` accepts `from_chart_repo` as $\langle h/k/\pi \rangle$ (omitting `oci://`) and prepends $\sigma = \text{"oci://"}$ during execution.
   - *Strip:* Login steps extract $h$ by stripping $\sigma$ and taking the first `/` segment (`cut -d/ -f1`).

2. **Implicit Archive Introspection ($\Phi_{\text{introspect}}$):**

   - `helm push <archive.tgz> oci://<host>/<key>/<path>` reads `name` ($a$) and `version` ($\tau$) from `Chart.yaml` inside the tarball and pushes to `oci://<host>/<key>/<path>/<a>:<τ>`.
   - `helm-build-push-repo-chart` defaults `chart_name` ($a$) to `Chart.yaml`'s `name` when the input is omitted.

3. **Upstream-Derived Namespace Relocation ($\Phi_{\text{relocate}}$):**

   - `mirror-chart` constructs $\pi_{\text{target}}$ by concatenating `target_repo` ($k/\pi_{\text{base}}$) with a derived namespace $\pi_{\text{derived}}$ computed from `upstream_chart_repo`:

     $$\pi_{\text{derived}}(C_{\text{up}}) = \begin{cases} h_{\text{up}} / [k_{\text{up}} /] \pi_{\text{up}} & \text{if } \sigma_{\text{up}} = \text{"oci://"} \quad (\text{strips scheme and trailing } a_{\text{up}}) \\ h_{\text{up}} / \text{path}_{\text{up}} & \text{if } \sigma_{\text{up}} = \text{"https://"} \quad (\text{strips scheme only}) \end{cases}$$

     Resulting in $C_{\text{dst}} = (\text{"oci://"}, \; h_{\text{target}}, \; k_{\text{target}}, \; \pi_{\text{base}} / \pi_{\text{derived}}, \; a_{\text{up}}, \; \tau_{\text{up}}, \; \varnothing)$.

4. **Artifact Content Mutation ($\Phi_{\text{patch}}$):**

   - `helm-build-push` unpacks a chart, performs literal string replacement `replace(values.yaml, image_tag_placeholder, image_tag_value)`, repackages, and pushes—coupling a chart coordinate $C_{\text{chart}}$ to an embedded image coordinate $C_{\text{img}}$.

5. **Dual-Coordinate Transformation Invariants ($\Phi_{\text{xform}}: C_{\text{src}} \mapsto C_{\text{dst}}$):**

   - **Mirroring (`mirror-image`, `mirror-chart`):** Copies bytes from an external or virtual $C_{\text{src}}$ into a stage local $C_{\text{dst}}$ ($k_{\text{dst}}$ must have `rclass == "local"`), optionally transforming $\tau_{\text{dst}} = \text{template}(\tau_{\text{src}})$ (e.g., `<source_tag>-$CI_COMMIT_TAG`), preserving digest $\delta_{\text{dst}} = \delta_{\text{src}}$.
   - **Promotion (`image-promote`):** Copies or moves within the same Artifactory host ($h_{\text{dst}} = h_{\text{src}}$) between two local repositories ($k_{\text{src}} \to k_{\text{dst}}$) via `POST /artifactory/api/docker/<k_src>/v2/promote`, keeping $\pi / a$ invariant.
   - **Promotion Gate (`chart-promote-check`):** Renders Helm charts at $C_{\text{chart,from}}$ and $C_{\text{chart,to}}$, extracts all embedded image coordinates $\{C_{\text{img},i}^{(1)}\}$ and $\{C_{\text{img},i}^{(2)}\}$, resolves each to its manifest digest $\delta$, and asserts $\forall i: \delta_{\text{img},i}^{(1)} = \delta_{\text{img},i}^{(2)}$ even though $k_{\text{img},i}^{(1)} \neq k_{\text{img},i}^{(2)}$.

### 4. Required Inputs for a General Resolution Strategy

Because component parameters are named inconsistently across repositories and projects (e.g., `oci_repo` vs. `target_repo` vs. `from_chart_repo` vs. `repository`), a general resolution engine **cannot** rely on parameter names alone. It strictly requires **three categories of user-supplied or system-configured inputs**:

#### Category A: Global Registry & Topology Inputs (Mandatory Environment Config)

1. **Artifactory Host Set ($H_{\text{arti}}$) & Access Method:** The FQDN(s) of Artifactory instances (e.g., `registry.example.com`) and the configured Docker/OCI access method (`repository_path`, `subdomain`, or `port`). Without knowing $H_{\text{arti}}$, a parser cannot distinguish an Artifactory repository key $k$ from an upstream organization namespace $\pi$ (like `ghcr.io/org/image`).
2. **Repository Metadata Catalog ($\mathcal{R}$):** Either live API credentials capable of querying `GET /artifactory/api/repositories` and `/api/repositories/<key>`, or a static snapshot mapping each repository key $k \mapsto (\text{packageType}, \text{rclass}, \text{members}[], \text{priorityResolution}, \text{include/excludePatterns})$.
3. **Registry Pull Credentials:** Host-scoped credentials (tokens/pull secrets) with read/annotate permissions on the target local, remote, and virtual repositories.

#### Category B: Per-Component & Per-Chart Semantic Role Bindings (Mandatory Schema Config)

For every reusable GitLab component, CI template, or Helm chart family, the user (or an automated scanner confirmed by the user) must supply a **Semantic Role Binding Map** $\mathcal{M}$ that declares:

1. **Coordinate Slot Assignment:** Which input parameter(s) map to which canonical coordinate slice(s) (e.g., `target_repo -> k[/π]`, `image_name -> [π/]a`, `from_chart_repo -> h/k[/π]`).
2. **Cardinality & Directionality:** Whether the component defines one coordinate ($C$) or two coupled coordinates ($C_{\text{src}}, C_{\text{dst}}$), and whether each is a **producer** (writes/pushes to Artifactory), **consumer** (pulls/reads), or **validator** (compares digests).
3. **Composition Rule ($\Phi$):** Any non-standard rule such as implicit scheme prepending, `Chart.yaml` fallback for $a$/$\tau$, URL-derived namespace injection, or `values.yaml` placeholder substitution.
4. **Helm Values Extraction Path(s):** For each chart family, the JSONPath/YAMLPath expressions identifying where container image references live inside `values.yaml` (e.g., `$.image.{repository,tag,digest}`, `$.*.image.{registry,repository,tag}`, or single-string `$.image`).

#### Category C: Pipeline Runtime Context (Required for Dynamic References)

When references depend on runtime expressions, resolution requires a **Variable Binding Context** $\mathcal{V}$:

1. **Pipeline & Predefined GitLab Variables:** Values for `$CI_COMMIT_TAG`, `$CI_COMMIT_SHORT_SHA`, `$CI_PIPELINE_IID`, `$CI_REGISTRY_IMAGE`, and project/group CI/CD variables.
2. **File/Artifact Side-Inputs:** Contents of repository version/pin files referenced by build scripts (e.g., `<dir>/VERSION` or `<dir>/source`) when tags are computed inside `script:` blocks.
3. *(If $\mathcal{V}$ is omitted during static analysis, the resolver must return a **Partial Coordinate** marking unresolved variables as symbolic wildcards rather than failing.)*

### 5. General Resolution Strategy (4-Phase Deterministic Algorithm)

Given a GitLab pipeline configuration (`.gitlab-ci.yml` + included components), Helm values files, and the required inputs $(H_{\text{arti}}, \mathcal{R}, \mathcal{M}, \mathcal{V})$, the general resolution engine executes four deterministic phases:

#### Phase 1: Multi-Stage Variable & Input Expansion

GitLab evaluates expressions across **four ordered scopes**; the resolver must mirror this exact precedence so nested variables do not resolve prematurely or out of order:

1. **Stage 1 — Component `spec:inputs` Interpolation (Pipeline Creation Time):**
   - Merge caller `include:inputs` with `spec:inputs:default` (evaluating conditional `spec:inputs:rules` if present) and validate against `type`, `options`, and `regex`.
   - Substitute all `$[[ inputs.<id> ]]` tokens inside the component file. *(Note: environment-scoped variables are unavailable here.)*
2. **Stage 2 — GitLab Server Variable Expansion:**
   - Expand project, group, pipeline, and predefined CI/CD variables (`$VAR`, `${VAR}`) across YAML keywords (`variables:`, `include:`, etc.).
3. **Stage 3 — GitLab Runner Single-Pass Expansion (`image` & `services`):**
   - Expand `$VAR` and `${VAR}` inside `image`, `image:name`, `services[]`, and `services[].name` using single-pass expansion (matching Go's `os.Expand()` semantics used by GitLab Runner; `%VAR%` syntax and variables exported inside `script:` are *not* expanded here).
4. **Stage 4 — Script & Packaging Runtime Substitution:**
   - Evaluate shell parameter expansions (e.g., `${IMAGE%:*}:$TAG` using `<dir>/VERSION` or `<dir>/source`) and Helm placeholder replacements (`replace(values, image_tag_placeholder, image_tag_value)`).

#### Phase 2: Canonical Coordinate Assembly & Boundary Parsing

For each expanded component invocation, job definition, or merged Helm `values.yaml` (base values deep-merged with stage-specific override values):

1. **Apply Role Binding Map $\mathcal{M}$:** Assemble raw coordinate strings according to the component's composition operator $\Phi$.
2. **Lexical Decomposition (Right-to-Left Authority/Suffix Split):**
   - **Step 2a (Scheme):** Strip leading `oci://` or `https://` into $\sigma$ (default `""`).
   - **Step 2b (Authority):** Split at the first `/`. If the prefix contains `.`, `:`, or equals `localhost`, assign to $h$; otherwise set $h = \text{"docker.io"}$ and retain the prefix in the path.
   - **Step 2c (Digest & Tag):** From the remaining suffix, if `@sha256:...` is present, split right-to-left on `@` into $\delta$. From the part before `@`, if `:` is present, split right-to-left on `:` into $\tau$. *(Splitting authority before `:` prevents port numbers like `:8443` from being misparsed as tags.)*
   - **Step 2d (Repository Key vs. Path vs. Artifact Name):**
     - If $h \in H_{\text{arti}}$ and access method is `repository_path`: the first path segment is $k$, the final path segment is $a$, and all intermediate segments form $\pi$ (`""` if only two segments exist).
     - If $h \notin H_{\text{arti}}$: set $k = \varnothing$, the final segment is $a$, and leading segments form $\pi$ (if $h = \text{"docker.io"}$ and $\pi = \text{""}$, normalize $\pi \leftarrow \text{"library"}$ for API lookups).

#### Phase 3: Cross-Component Dependency Graph (DAG) Tracing

When a component's input references an artifact produced earlier in the pipeline (or an upstream mirror):

1. Construct a directed acyclic graph where nodes are canonical coordinates $C_i$ and edges are producer $\to$ consumer relationships (linked either via shared CI variables like `$MIRRORED_CHART` or via identical canonical coordinates $(h, k, \pi, a, \tau)$).
2. Walk backward from any consumer node to its origin producer node to verify provenance (e.g., tracing a stage's Helm values image $\leftarrow$ `image-promote` target $\leftarrow$ `mirror-image` target $\leftarrow$ upstream source pin file with $\delta_{\text{pin}}$).

#### Phase 4: Registry Digest & Member Resolution

To resolve a concrete coordinate $C = (\sigma, h, k, \pi, a, \tau, \delta)$ to its immutable content digest and physical backing repository:

1. **If $\delta \neq \varnothing$:** Verify existence via `HEAD https://<h>/v2/[<k>/][<π>/]<a>/manifests/<δ>` with multi-arch `Accept` headers. The digest $\delta$ is already authoritative.
2. **If $\delta = \varnothing$ and $\tau \neq \varnothing$:**
   - Query `HEAD` (or `GET`) `https://<h>/v2/[<k>/][<π>/]<a>/manifests/<τ>` with the multi-arch `Accept` header list and read `Docker-Content-Digest` as $\delta$.
   - For classic Helm ($\sigma = \text{"https://"}$), fetch `https://<h>/artifactory/api/helm/<k>/index.yaml`, locate `entries[a]` matching `version == τ`, and read its `digest` field.
3. **Virtual Member Attribution (When $k$ is Virtual):**
   - Expand $k$'s effective member list using $\mathcal{R}$: filter out disabled/excluded repositories, apply Priority Resolution if active, otherwise order `locals[]` then `remotes[]`.
   - Probe each candidate local/remote member $k_m$ in precedence order until the first member returns `200 OK` with matching `Docker-Content-Digest == δ`. That $k_m$ is the authoritative physical storage location.

### 6. Guidance Notes: Detecting Coordinate Parts from Component, Template, and Helm Inputs

When onboarding new GitLab components, CI templates, or Helm charts without a pre-existing Role Binding Map $\mathcal{M}$, an automated analyzer can infer coordinate roles using **four layered detection signals**—while knowing precisely when to prompt the user for confirmation:

#### Signal 1: GitLab `spec:inputs` Metadata & Regex Signatures

GitLab CI/CD components expose strongly typed parameter schemas under `spec:inputs` (`type`, `default`, `options`, `regex`, `description`). Inspecting `default` and `regex` patterns yields high-confidence classifications:

| **spec:inputs Clue (name, default, regex)**                  | **Inferred Canonical Slice**                                 | **Confidence**                              |
| ------------------------------------------------------------ | ------------------------------------------------------------ | ------------------------------------------- |
| `default` matches `^[a-z0-9.-]+\.[a-z]{2,}(:[0-9]+)?$` (no `/`) or name contains `registry` / `host` | $h$ (`host`)                                                 | High                                        |
| `default` starts with `oci://` or `https://`                 | $\sigma + h + k + \pi [+ a]$ (inspect trailing segment against chart name) | High                                        |
| `regex` or `options` restricts to `-local$`, `-virtual$`, `-remote$` or matches known keys in $\mathcal{R}$ | $k$ (`repo_key`, bare)                                       | High                                        |
| `default` contains `<known_repo_key>/<subpath>` (e.g., `teama-docker-dev-local/myapp`) | $k / \pi$ (`repo_key` + `repo_path`)                         | High (when validated against $\mathcal{R}$) |
| `default` contains `$CI_COMMIT_TAG`, `$CI_COMMIT_SHORT_SHA`, SemVer, or `latest` | $\tau$ (`tag` / `version`)                                   | High                                        |
| `regex` matches `^sha256:[0-9a-f]{64}$`                      | $\delta$ (`digest`)                                          | Deterministic                               |
| Name ends in `_image` or `_chart` without a registry default | Ambiguous: $a$ vs. $\pi/a$ vs. $k/\pi/a$ (requires Signal 2) | Low (needs sink analysis)                   |

#### Signal 2: Template Body Sink & Interpolation Analysis

Trace where `$[[ inputs.<name> ]]` is interpolated inside the component's YAML body and `script:` commands:

- **Adjacent Delimiter Context:** Look at the literal characters immediately surrounding `$[[ inputs.X ]]`:
  - `oci://$[[ inputs.A ]]/$[[ inputs.B ]]/$[[ inputs.C ]]:$[[ inputs.D ]]` $\implies$ $A = h$, $B = k[/\pi]$, $C = [\pi/]a$, $D = \tau$.
  - `$[[ inputs.A ]]/$[[ inputs.B ]]:$[[ inputs.C ]]` where `A` is passed to `docker login $[[ inputs.A ]]` $\implies$ $A = h$, $B = k/\pi/a$, $C = \tau$.
- **CLI Command Grammar Sinks:**
  - `helm push <pkg> oci://$[[ inputs.R ]]` $\implies$ `R` is $\langle h/k/\pi \rangle$ (excludes $a$ and $\tau$, because `helm push` appends `/<name>:<version>` from `Chart.yaml`).
  - `helm pull $[[ inputs.R ]] --version $[[ inputs.V ]]` (where `R` starts with `oci://`) $\implies$ `R` is $\langle \sigma h/k/\pi/a \rangle$ (includes $a$) and `V` is $\tau$.
  - `helm pull $[[ inputs.N ]] --repo $[[ inputs.R ]] --version $[[ inputs.V ]]` $\implies$ `R` is $\langle \sigma h/k/\pi \rangle$ (classic Helm URL), `N` is $a$, `V` is $\tau$.
  - `POST https://$[[ inputs.H ]]/artifactory/api/docker/$[[ inputs.K ]]/v2/promote` with JSON `"dockerRepository": "$[[ inputs.I ]]"` $\implies$ `H` is $h$, `K` is bare $k$, and `I` is $\pi/a$.

#### Signal 3: Helm `templates/*.yaml` AST/Text Extraction

Because Helm charts define their own `values.yaml` hierarchy, inspect `templates/` for `image:` fields in Kubernetes workload specs (`Deployment`, `StatefulSet`, `DaemonSet`, `Job`, `CronJob`, `Pod`):

- Expressions like `{{ .Values.image.registry }}/{{ .Values.image.repository }}:{{ .Values.image.tag }}` directly reveal the chart's decomposition ($\langle h \rangle, \langle k/\pi/a \rangle, \langle \tau \rangle$).
- Expressions like `{{ .Values.image.repository }}:{{ .Values.image.tag | default .Chart.AppVersion }}` reveal a 2-tuple decomposition ($\langle h/k/\pi/a \rangle, \langle \tau \rangle$) with a fallback to `Chart.yaml`'s `appVersion`.

#### Signal 4: Resolving the Fundamental Slash-Boundary Ambiguity

Even with perfect syntax analysis, a expression like `$[[ inputs.repo ]]/$[[ inputs.name ]]` cannot distinguish statically between:

- **Case 1 (Root Key Cut):** `repo` $= k$, `name` $= \pi/a$ (e.g., `teama-docker-dev-local` + `myapp/api`), vs.
- **Case 2 (Subpath Cut):** `repo` $= k/\pi$, `name` $= a$ (e.g., `teama-docker-dev-local/myapp` + `api`).

**Resolution Rule:** Cross-check sample values (or `spec:inputs:default`) against the Artifactory Repository Catalog $\mathcal{R}$:

- If the entire string in `repo` matches a known repository key $k \in \mathcal{R}$, bind `repo` $\mapsto k$ and `name` $\mapsto \pi/a$.
- If the first `/` segment of `repo` matches $k \in \mathcal{R}$ and subsequent segments exist, bind `repo` $\mapsto k/\pi$ and `name` $\mapsto a$.
- If neither has a default/sample value in the template, flag `(repo, name)` as a **user-required Role Binding** before running resolution.

## Source Audit & Reliability Breakdown

### Primary Sources Consulted

| **Tier**                                    | **Source**                                 | **Reference / Documentation Scope**                          |
| ------------------------------------------- | ------------------------------------------ | ------------------------------------------------------------ |
| **Tier 1 (Official Vendor & Standards)**    | **JFrog Artifactory Documentation** (2026) | *Docker Registry URL Formats & Repository Path Method* (`additional-docker-information`); *Promote Docker Image REST API* (`promotedockerimage`); *Local & Remote Repositories — Virtual Resolution Order & Priority Resolution* (`local-repositories`, `remote-repositories`); *Kubernetes Helm Chart Repositories & Helm OCI* (`kubernetes-helm-chart-repositories`, `jf-helm`). |
| **Tier 1 (Official Vendor Docs)**           | **GitLab CI/CD Documentation** (2026)      | *CI/CD Inputs (`spec:inputs`, interpolation, `regex`, `rules`, `expand_vars`)* (`[docs.gitlab.com/ci/inputs/](https://docs.gitlab.com/ci/inputs/)`); *Services & Image Keywords* (`[docs.gitlab.com/ci/services/](https://docs.gitlab.com/ci/services/)`); *Where Variables Can Be Used* (`where_variables_can_be_used.md`). |
| **Tier 1 (Open Standards)**                 | **Open Container Initiative (OCI)**        | *OCI Distribution Specification* (`specs.opencontainers.org/distribution-spec/` — `/v2/<name>/manifests/<reference>`, tag regex, `HEAD` `Docker-Content-Digest`, pagination `Link` headers); *OCI Image Index Specification* (`image-index.md` — `application/vnd.oci.image.index.v1+json`). |
| **Tier 1 (CNCF Project Docs)**              | **Helm Official Documentation**            | *Use OCI-based Registries* (`helm.sh/docs/topics/registries/` — `helm push` tail-appending chart name, `helm pull oci://... --version`, provenance layers). |
| **Tier 2 (Ecosystem Standards & Security)** | **Package URL (`purl-spec`) & CycloneDX**  | *PURL `pkg:oci` and `pkg:docker` Type Definitions* (`repository_url` qualifier, digest versioning, prohibition of namespace in `pkg:oci`). |

### Limitations & Confidence Assessment

- **Overall Confidence: High.** Every structural claim regarding Artifactory's repository-path routing, virtual resolution precedence (Priority Resolution vs. locals-then-remotes), Docker promotion endpoints, Helm OCI vs. classic Helm commands, OCI manifest/index media types, and GitLab `spec:inputs` / Runner variable expansion phases is directly corroborated by current (2026) official vendor and standards documentation.
- **Key Operational Caveat:** Virtual repository HTTP status codes (`403` vs. `404` on missing tags) and Docker tag Priority Resolution (`resolveDockerTagsByTimestamp`) depend on instance-level Artifactory configuration properties (`Hide Existence of Unauthorized Resources` and `artifactory.system.properties`), which should be queried or documented per Artifactory instance in the resolver's global topology configuration.
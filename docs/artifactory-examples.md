# Artifactory references: examples from our projects

How the projects that use this library, and a second team's own component library, refer to images and
charts in Artifactory. Each example is cut down from a real pipeline; the names are replaced. How the
parts are joined is explained in [Artifacts in Artifactory](artifactory.md).

| Example                                                                                      | Stands for                                                          |
| -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| `registry.example.com`                                                                       | The Artifactory host                                                |
| `teama-docker-dev-local`, `teama-docker-int-local`, `teama-docker-stage-local`               | Team A's (ours) local Docker repositories per stage                 |
| `teama-oci-dev-local`, `teama-oci-stage-local`                                               | Team A's local OCI repositories per stage                           |
| `teama-docker-virtual`                                                                       | Team A's virtual Docker repository                                  |
| `teamb-oci-dev-local`, `teamb-oci-stage-local`, `teamb-*-virtual`, `teamb-generic-dev-local` | Team B, which has its own component library                         |
| `teamc-docker-virtual`                                                                       | A third team's virtual that some jobs borrow                        |
| `vendor.example.org`, `ghcr.io/someorg`, `docker.io/someorg`, `charts.example.org`           | Public upstreams                                                    |
| `dev`, `test`                                                                                | Two stages; the real projects use their cluster names as job suffix |

| #   | Use case                                                                                                         | Shapes                                            |
| --- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| 1   | [Mirror a public image, build an upstream OCI chart](#1-mirror-a-public-image-build-an-upstream-oci-chart)       | split inputs, placeholder, hand-joined string     |
| 2   | [Mirror a chart from a classic Helm repository](#2-mirror-a-chart-from-a-classic-helm-repository)                | `https://` repo, namespace, chain                 |
| 3   | [Promote to the next stage](#3-promote-to-the-next-stage)                                                        | bare keys, path in `image_name`                   |
| 4   | [Image versions from the chart's values](#4-image-versions-from-the-charts-values)                               | dotenv variable, OCI local without path           |
| 5   | [Build our own image](#5-build-our-own-image)                                                                    | variables, dotenv version, preview tags           |
| 6   | [A hand-written build job](#6-a-hand-written-build-job)                                                          | `rules:variables`                                 |
| 7   | [Team B's component library](#7-team-bs-component-library)                                                       | repository without name, full refs, snapshot tags |
| 8   | [Packages other than images](#8-packages-other-than-images)                                                      | PyPI, Alpine, generic, Testcontainers             |
| 9   | [Job images and cluster images](#9-job-images-and-cluster-images)                                                | virtuals, policy                                  |
| 10  | [Writing the chart reference to the GitOps repository](#10-writing-the-chart-reference-to-the-gitops-repository) | `oci://` string in another repo                   |
| 11  | [This repository's integration tests](#11-this-repositorys-integration-tests)                                    | one variable for push and pull                    |

## 1. Mirror a public image, build an upstream OCI chart

The application ships an OCI chart and images on ghcr.io. The images are mirrored into each stage's
local; the chart is pulled straight from upstream on a runner with internet access.

```yaml
variables:
  UPSTREAM_CHART_REPO: oci://vendor.example.org/someorg/app-helm
  APP_VERSION: v1.80.0

include:
  - component: …/mirror-image@x.y.z
    inputs:
      job_name_suffix: app-dev
      source_registry: ghcr.io/someorg
      source_image: app-database
      source_tag: $APP_VERSION
      target_repo: teama-docker-dev-local/app
      # target_image = source_image, target_tag = <source_tag>-$CI_COMMIT_TAG
  - component: …/mirror-image@x.y.z
    inputs:
      job_name_suffix: redis-dev
      source_registry: docker.io/someorg
      source_image: redis
      source_tag: 7.2.4-debian-12-r9
      target_repo: teama-docker-dev-local/app
      target_tag: 7.2.4-debian-12-r9 # fixed; the values file names this tag
  - component: …/helm-build-push@x.y.z
    inputs:
      job_name_suffix: dev
      upstream_chart_repo: $UPSTREAM_CHART_REPO
      upstream_chart_name: app-helm
      oci_repo: teama-oci-dev-local/app/charts
      chart_name: app
      image_tag_placeholder: "%APP_DOCKER_VERSION%"
      image_tag_value: "$APP_VERSION-$CI_COMMIT_TAG"
  - component: …/image-scan@x.y.z # from another library
    inputs:
      image: "registry.example.com/teama-docker-dev-local/app/app-database:$APP_VERSION-$CI_COMMIT_TAG"
```

```yaml
# values.yaml
image:
  repository: registry.example.com/teama-docker-dev-local/app/app-database
  tag: "%APP_DOCKER_VERSION%"
redis:
  image:
    registry: registry.example.com
    repository: teama-docker-dev-local/app/redis
    tag: 7.2.4-debian-12-r9
```

For tag `1.4.0` the image is `registry.example.com/teama-docker-dev-local/app/app-database:v1.80.0-1.4.0`
and the chart `oci://registry.example.com/teama-oci-dev-local/app/charts/app:1.4.0`.

- The scan job gets the image as one string, joined by hand. It has to match `target_repo`,
  `target_image` and `target_tag` of the mirror job.
- One image has a fixed tag on both sides: `target_tag` and `redis.image.tag` are kept equal by hand.
- The test stage repeats both components with `teama-docker-int-local` and `teama-oci-stage-local`.

## 2. Mirror a chart from a classic Helm repository

The chart is in a classic repository index, so it is copied into our OCI local first and built from
there.

```yaml
variables:
  COMMUNITY_CHART_REPO: https://charts.example.org/community
  UPSTREAM_CHART_REPO: oci://registry.example.com/teama-oci-dev-local/tool/charts/upstream/tool

include:
  - component: …/mirror-chart@x.y.z
    inputs:
      upstream_chart_repo: $COMMUNITY_CHART_REPO
      upstream_chart_name: tool
      upstream_chart_version: "1.3.0"
      target_repo: teama-oci-dev-local/tool/charts
      target_namespace: upstream
  - component: …/helm-build-push@x.y.z
    inputs:
      upstream_chart_repo: $UPSTREAM_CHART_REPO
      upstream_chart_username: $ARTIFACTORY_USER
      upstream_chart_password: $ARTIFACTORY_ACCESSTOKEN
      upstream_chart_name: tool
      upstream_chart_version: "1.3.0"
      oci_repo: teama-oci-dev-local/tool/charts
      chart_name: tool
```

`mirror-chart` pushes to `<target_repo>/<namespace>/<chart>`, here
`teama-oci-dev-local/tool/charts/upstream/tool`, which is what `UPSTREAM_CHART_REPO` names. Without
`target_namespace` the namespace is derived from the upstream URL, and the mirror lands in
`…/charts/upstream/charts.example.org/community/tool`. Projects do both:

| `target_repo`                              | `target_namespace` | The mirror is at                                           |
| ------------------------------------------ | ------------------ | ---------------------------------------------------------- |
| `teama-oci-dev-local/tool/charts`          | `upstream`         | `…/tool/charts/upstream/tool`                              |
| `teama-oci-dev-local/tool/charts/upstream` | (derived)          | `…/tool/charts/upstream/charts.example.org/community/tool` |

The variable the build pulls from has to name the path the mirror job writes. In one of our projects
`target_repo` ends in `upstream` without `target_namespace`, while the build variable names
`…/charts/upstream/<chart>` without the derived part. Both paths hold the same chart version with
different digests: the build uses an older copy that the mirror job no longer updates, and a new
version would be mirrored to a place the build doesn't read.

Other variations: the upstream needs no login (no `upstream_chart_username`), the chart is a generic
app template whose image is set completely in the values, or files are removed from the chart while
packaging (`remove_chart_paths`).

## 3. Promote to the next stage

A pipeline started by hand with `PROMOTE_TO=test` on a tag copies the tested artifacts into the next
stage and checks that both charts resolve to the same images.

```yaml
variables:
  PROMOTE_TO:
    value: ""
    options: ["", "test"]

include:
  - component: …/image-promote@x.y.z
    inputs:
      source_repo: teama-docker-dev-local # bare keys
      target_repo: teama-docker-stage-local
      image_name: tool/tool # the path is here
      tag: "$TOOL_VERSION-$CI_COMMIT_TAG"
  - component: …/helm-build-push@x.y.z
    inputs:
      job_name_suffix: test
      job_stage: promote
      oci_repo: teama-oci-stage-local/tool/charts
      chart_name: tool
      push_built_chart: true
  - component: …/chart-promote-check@x.y.z
    inputs:
      from_chart_repo: registry.example.com/teama-oci-dev-local/tool/charts # host, no scheme
      to_chart_file: tool-$CI_COMMIT_TAG.tgz
      to_chart_job: helm-build-push-check-test
      chart_name: tool
```

The promote job logs `Promoting registry.example.com/teama-docker-dev-local/tool/tool:3.1.0-1.2.3 to
teama-docker-stage-local`, and the chart is pushed to
`registry.example.com/teama-oci-stage-local/tool/charts/tool:1.2.3`. The same image is
`teama-docker-dev-local/tool` + `tool` in `mirror-image` and `teama-docker-dev-local` + `tool/tool` here.

## 4. Image versions from the chart's values

A chart owned by the repository deploys several model images. The image versions are in the stage
values file, not in the CI file. A job reads them and passes them on as a dotenv report:

```yaml
model-versions-dev:
  stage: version
  script:
    - echo "DEV_MODEL_A_VERSION=$(yq '.models.model-a.image.version' chart/values-dev.yaml)" >> versions.env
  artifacts:
    reports:
      dotenv: versions.env

include:
  - component: …/mirror-image@x.y.z
    inputs:
      job_name_suffix: model-a-dev
      source_registry: vendor.example.org
      source_image: models/vendor/model-a
      source_tag: $DEV_MODEL_A_VERSION # from the dotenv report, expanded in the script
      source_registry_username: '\$oauthtoken'
      source_registry_password: $VENDOR_API_KEY
      target_repo: teama-oci-dev-local # an OCI-type local, no path
      target_image: model-a # the vendor's path is dropped
  - component: …/helm-build-push-repo-chart@x.y.z
    inputs:
      chart_dir: chart
      chart_name: models
      oci_repo: teama-oci-dev-local/models/charts
```

The model image becomes `registry.example.com/teama-oci-dev-local/model-a:2.1.0-1.8.5` for tag `1.8.5`.

- The dotenv value reaches the mirror job because that job is in a later stage. It works in the
  script, but a rule could not use it.
- Docker images can live in an OCI-type local. Here they sit at the top of the repository, without a
  project path, and with a shorter name than upstream.
- There is no placeholder. The chart's templates build the tag from the version in the values and the
  chart version, so the CI file and the chart agree only by convention.
- Promotion uses `image_name: model-a` and `tag: "${DEV_MODEL_A_VERSION}-${CI_COMMIT_TAG}"`.

## 5. Build our own image

An application built from this repository's code. The version comes from a job of the `service-version`
component as a dotenv report; the repository URLs are global variables.

```yaml
variables:
  REPO_URL_DEV: registry.example.com/teama-oci-dev-local/portal/images
  REPO_URL_STAGE: registry.example.com/teama-oci-stage-local/portal/images
  IMAGE_NAME: portal
  UPSTREAM_CHART_REPO: oci://registry.example.com/teama-oci-dev-local/portal/charts/upstream/portal
  E2E_IMAGE: registry.example.com/teama-oci-dev-local/portal/images/portal-e2e:pw1.50.0@sha256:…

include:
  - component: …/kaniko-build@x.y.z
    inputs:
      destination: ${REPO_URL_DEV}/${IMAGE_NAME}:${SERVICE_VERSION}
  - component: …/kaniko-build@x.y.z # merge requests
    inputs:
      destination: ${REPO_URL_DEV}/${IMAGE_NAME}:preview-p${CI_PROJECT_ID}-mr${CI_MERGE_REQUEST_IID}
  - component: …/image-promote@x.y.z
    inputs:
      source_repo: teama-oci-dev-local
      target_repo: teama-oci-stage-local
      image_name: portal/images/${IMAGE_NAME}
      tag: ${SERVICE_VERSION}
```

- `destination` is one string built from three variables; `REPO_URL_*` hold host, key and path.
- `image-promote` needs the same image split differently: the key alone, and the path from
  `REPO_URL_DEV` moved into `image_name`.
- The chart is mirrored by a script in the repository, not by `mirror-chart`.

## 6. A hand-written build job

A project without a build component sets the kaniko arguments per ref with `rules:variables`:

```yaml
variables:
  IMAGE_REGISTRY: registry.example.com
  IMAGE_REPO: teama-docker-dev-local/operator
  IMAGE_NAME: operator
  GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26

build:
  rules:
    - if: $CI_COMMIT_TAG
      variables:
        KANIKO_PUSH_ARGS: "--destination $IMAGE_REGISTRY/$IMAGE_REPO/$IMAGE_NAME:$CI_COMMIT_TAG"
    - if: $CI_COMMIT_BRANCH =~ /^feat/
      variables:
        KANIKO_PUSH_ARGS: "--destination $IMAGE_REGISTRY/$IMAGE_REPO/$IMAGE_NAME:$CI_COMMIT_REF_SLUG-$CI_COMMIT_SHORT_SHA"
    - variables:
        KANIKO_PUSH_ARGS: "--no-push"
```

Here the reference is split into host, key with path, and name across three variables, and the tag
depends on the ref.

## 7. Team B's component library

Team B builds services with its own components. A service passes only its name; the library holds the
repositories:

```yaml
# in team B's library: service-delivery inputs (defaults)
dev_image_repository: registry.example.com/teamb-oci-dev-local/services/images # host, key, path; no name
dev_chart_repository: oci://registry.example.com/teamb-oci-dev-local/services/charts
test_image_repository: registry.example.com/teamb-oci-stage-local/services/images
test_chart_repository: oci://registry.example.com/teamb-oci-stage-local/services/charts
```

| Step                   | Joined as                                                                         | Example                                                                               |
| ---------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| Build image            | `<dev_image_repository>/<service_name>:$SERVICE_VERSION`                          | `…/teamb-oci-dev-local/services/images/service-a:0.2.1-1a2b3c4d`                      |
| Build chart            | `helm push <chart>.tgz <dev_chart_repository>`, name from `Chart.yaml`            | `…/teamb-oci-dev-local/services/charts/service-a:0.2.1-1a2b3c4d`                      |
| Main branch            | image and chart copied to tag `0.0.0-SNAPSHOT`                                    | `…/services/images/service-a:0.0.0-SNAPSHOT`                                          |
| Release tag            | image copied to `test_image_repository`, published tags protected                 | `…/teamb-oci-stage-local/services/images/service-a:<version>`                         |
| Deploy a merge request | `chart: <dev_chart_repository>/<service_name>`, `chart_version: $SERVICE_VERSION` | `helm show values oci://…/services/charts/service-a --version 0.2.1-1a2b3c4d`         |
| API description        | `target_repository` + `artifact_name` + version                                   | `https://registry.example.com/artifactory/teamb-generic-dev-local/services/openapi/…` |

- The repository inputs never contain the name. Images get `/<service_name>`, charts get the name from
  `Chart.yaml`.
- Team B's promote component takes two **full references** (`source_image`, `destination`), unlike our
  `image-promote`, which takes bare keys and a name.
- The chart packaging merges `deploy/values.yaml` with `deploy/<environment>/values.yaml` and sets the
  image tag to the chart version. The test values only change the repository to
  `registry.example.com/teamb-oci-stage-local/services/images/<service>`.
- `$SERVICE_VERSION` is written by a dotenv job and passed literally through two component levels
  (service pipeline → delivery → chart build). It is known only in the job log.
- The library's top-level variables (`SERVICE_NAME`, `MAIN_BRANCH`, …) become global variables of every
  service pipeline.

## 8. Packages other than images

Jobs install packages through virtuals of other package types. The URLs carry the API path, and some
carry credentials:

```yaml
variables:
  PIP_INDEX_URL: https://$ARTIFACTORY_USER:$ARTIFACTORY_ACCESSTOKEN@registry.example.com/artifactory/api/pypi/teamb-pypi-virtual/simple
  TESTCONTAINERS_HUB_IMAGE_NAME_PREFIX: registry.example.com/teamb-docker-virtual/ # prefix for every test image
script:
  - echo "https://$ARTIFACTORY_USER:$ARTIFACTORY_ACCESSTOKEN@registry.example.com/artifactory/teamb-alpine-virtual/v3.22/main" > /etc/apk/repositories
```

| Package type | URL                                                |
| ------------ | -------------------------------------------------- |
| PyPI         | `https://<host>/artifactory/api/pypi/<key>/simple` |
| Alpine       | `https://<host>/artifactory/<key>/v<version>/main` |
| Generic      | `https://<host>/artifactory/<key>/<path>/<file>`   |
| Classic Helm | `https://<host>/artifactory/api/helm/<key>`        |
| Docker, OCI  | `<host>/<key>/<path>:<tag>`                        |

## 9. Job images and cluster images

Job images are pulled by the runner, mostly through a virtual; images for pods in the cluster are pulled
from a local:

```yaml
job:
  image: registry.example.com/teamb-docker-virtual/python:3.12-alpine3.22 # own virtual
scan:
  image: registry.example.com/teamc-docker-virtual/scanner:latest # another team's virtual
tools:
  image: registry.example.com/teama-docker-dev-local/ci/tools:1.0.0@sha256:… # own local, pinned
```

A cluster policy rejects pods whose image comes from a virtual. A chart's values may therefore only name
locals, which is why upstream images are mirrored even when a virtual could serve them. Borrowing another
team's virtual works as long as our CI account may read it.

## 10. Writing the chart reference to the GitOps repository

After a release, a job (a merge-request component from another library) writes where the chart is to
the GitOps repository. The reference is a string without the chart version; the version is a separate
field:

```yaml
variables:
  GITOPS_DEV_OCI_ARTIFACT: oci://registry.example.com/teama-oci-dev-local/app/charts/app
script:
  - yq -i '.apps.app.ociArtifact = strenv(GITOPS_DEV_OCI_ARTIFACT)
    | .apps.app.ociArtifactRevision = strenv(CI_COMMIT_TAG)' apps.yml
```

It must equal `oci://` + host + `oci_repo` + `chart_name` of the build job. One project keeps only the
repository in the variable and appends the name in the script (`${GITOPS_DEV_OCI_REPO}/${APP_NAME}`).

## 11. This repository's integration tests

The tests push a chart and read it back with one variable:

```yaml
variables:
  IT_UPSTREAM: oci://registry.example.com/teama-oci-dev-local/ci-templates-test/repo-chart/it-chart

include:
  - component: …/helm-build-push-repo-chart@x.y.z
    inputs:
      oci_repo: teama-oci-dev-local/ci-templates-test/repo-chart
      chart_name: it-chart
  - component: …/mirror-chart@x.y.z
    inputs:
      upstream_chart_repo: $IT_UPSTREAM
  - component: …/mirror-image@x.y.z
    inputs:
      source_registry: registry.example.com
      source_image: teamc-docker-virtual/alpine # the key is in source_image
```

`IT_UPSTREAM` is the push job's `oci_repo` + `chart_name` with `oci://` and the host in front.

---

## Alignment with Formalization

## Executive Summary

Your 11 real-world project examples and empirical GitLab variable-propagation findings **strongly validate the core 7-tuple Canonical Coordinate Model** $C = (\sigma, h, k, \pi, a, \tau, \delta)$ and the **Sliding-Cut Equivalence Theorem**—every Docker/OCI image and Helm chart across both Team A's and Team B's component libraries decomposes cleanly into contiguous slices of $C$.

However, stress-testing the formalization against all 11 examples exposes **five concrete boundary cases** that the initial model did not cover and must be added to make the resolution strategy complete:

1. **Ephemeral CI Job Artifacts (`job://`) in Promotion Gates (Example 3):** `chart-promote-check` can compare an Artifactory OCI chart (`from_chart_repo`) against an unpushed `.tgz` chart archive produced by an earlier job (`to_chart_job` + `to_chart_file`), requiring a `job://` transport medium alongside `oci://` and `https://`.
2. **Non-OCI Artifactory Package Layouts & Prefix Injections (Examples 7 & 8):** Generic, Alpine, and PyPI repositories follow two distinct Artifactory URL families (`/artifactory/api/<type>/<key>/...` vs. `/artifactory/<key>/...`) with optional embedded `user:pass@` credentials, while test frameworks like Testcontainers consume partial coordinates (`<host>/<key>/`) as trailing-slash prefixes.
3. **Bidirectional YAML Merging & Sink-Dependent Variable Expansion (Variable Propagation Section):** Component top-level `variables:` merge into the global pipeline scope and can be overridden by consumer top-level `variables:` (altering `rules:if` inside the component), while inputs passed as `$VAR` interpolate literally at `include` time and are evaluated—or left unexpanded—according to the specific YAML sink keyword where `$[[ inputs.x ]]` lands.
4. **Convention-Synthesized & Snapshot Tags (Examples 4 & 7):** Chart-to-image tag coupling occurs not only via explicit literal placeholders (`%APP_DOCKER_VERSION%`), but also via Helm template conventions (`{{ .Values...version }}-{{ .Chart.Version }}`) and chart-version identity, alongside mutable floating tags (`0.0.0-SNAPSHOT`) that require point-in-time digest capture.
5. **Images Stored in `oci`-Type Locals (Examples 4, 5, 7):** Storing container images inside `oci` repositories (with or without subpaths $\pi$) uses the exact same `/v2/` registry path and `POST /artifactory/api/docker/<key>/v2/promote` endpoint as `docker` repositories.

## Detailed Findings & Synthesis

### 1. Alignment Audit Across Examples 1–11

The table below maps each project example to its canonical coordinate tuples, cut-set arity ($m$), composition operators, variable evaluation phase, and alignment status:

| **#**  | **Use Case**                                             | **Coordinate Decomposition & Cut Shape**                     | **Composition & Variable Mechanics**                         | **Alignment Status**                                         |
| ------ | -------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ | ------------------------------------------------------------ |
| **1**  | **Public image mirror + upstream OCI chart**             | • `mirror-image` src: $m=3$ $\langle h/\pi, a, \tau \rangle$ (`ghcr.io/someorg`, `app-database`, `$APP_VERSION`)  • `mirror-image` dst: $m=4$ $\langle h, k/\pi, a, \tau \rangle$ (`teama-docker-dev-local/app`, inherited `app-database`, `<source_tag>-$CI_COMMIT_TAG`)  • `helm-build-push`: src $m=2$ $\langle \sigma h/\pi/a, a \rangle$ (`app-helm`), dst $m=4$ $\langle h, k/\pi, a, \tau \rangle$ (`teama-oci-dev-local/app/charts`, `app`, `$CI_COMMIT_TAG`)  • `image-scan`: $m=1$ monolithic string | • **Cross-component coupling:** `helm-build-push` patches `%APP_DOCKER_VERSION%` $\to$ `$APP_VERSION-$CI_COMMIT_TAG` to match `mirror-image` target.  • **Rename on build:** Upstream chart name `app-helm` ($a_{\text{src}}$) is repackaged as `app` ($a_{\text{dst}}$). | **Fully Aligned**                                            |
| **2**  | **Classic Helm mirror (`https://`) + drift bug**         | • `mirror-chart` src: $m=3$ $\langle \sigma h/\pi, a, \tau \rangle$ (`[https://charts.example.org/community](https://charts.example.org/community)`, `tool`, `1.3.0`)  • `mirror-chart` dst: $m=4$ $\langle h, k/\pi_{\text{base}}, \pi_{\text{ns}}, a \rangle$ | • **Explicit vs. derived namespace ($\Phi_{\text{relocate}}$):** When `target_namespace: upstream` is passed, $\pi = \text{tool/charts/upstream}$. When omitted and `target_repo` ends in `upstream`, $\Phi_{\text{relocate}}$ inserts `charts.example.org/community`, causing a silent path mismatch with hardcoded `$UPSTREAM_CHART_REPO`. | **Fully Aligned** *(explains the exact drift bug)*           |
| **3**  | **Stage promotion + chart promote check**                | • `image-promote`: $m=4$ root-$k$ cut $\langle h, k, \pi/a, \tau \rangle$ (`teama-docker-dev-local`, `tool/tool`)  • `chart-promote-check` `from`: $m=3$ schemeless $\langle h/k/\pi, a, \tau \rangle$  • `chart-promote-check` `to`: **CI job artifact** (`to_chart_job` + `to_chart_file`) | • **Sliding-cut equivalence:** `teama-docker-dev-local/tool` + `tool` (`mirror-image`) $\equiv$ `teama-docker-dev-local` + `tool/tool` (`image-promote`).  • **New medium:** `to_chart_file` is an unpushed `.tgz` job artifact (`job://helm-build-push-check-test/tool-$CI_COMMIT_TAG.tgz`), not an OCI coordinate. | **Refinement Needed** *(add `job://` medium)*                |
| **4**  | **Chart-driven versions via `dotenv` + OCI image local** | • `mirror-image` dst: $m=4$ with $\pi = \text{""}$ $\langle h, k, a, \tau \rangle$ (`teama-oci-dev-local`, `model-a`, `2.1.0-1.8.5`)  • `helm-build-push-repo-chart`: $m=4$ $\langle h, k/\pi, a, \tau \rangle$ (`teama-oci-dev-local/models/charts`, `models`) | • **OCI local for images:** `teama-oci-dev-local` holds images at root ($\pi = \text{""}$) and supports `/v2/promote`.  • **`dotenv` propagation:** `yq` exports `DEV_MODEL_A_VERSION` into `versions.env`, resolved in downstream `script:`.  • **Convention tag coupling:** No placeholder; chart template computes `{{ .Values...version }}-{{ .Chart.Version }}`. | **Refinement Needed** *(add convention tag coupling & `dotenv` DAG)* |
| **5**  | **App image build + MR preview tags**                    | • `kaniko-build`: $m=1$ composed from 3 globals `${REPO_URL_DEV}/${IMAGE_NAME}:${SERVICE_VERSION}`  • `image-promote`: $m=4$ root-$k$ cut (`teama-oci-dev-local`, `portal/images/${IMAGE_NAME}`)  • `E2E_IMAGE`: $m=1$ with both $\tau$ and $\delta$ (`:pw1.50.0@sha256:…`) | • **Branching tag topology:** Release/main uses `$SERVICE_VERSION` (from `dotenv`), while MR pipelines synthesize `preview-p${CI_PROJECT_ID}-mr${CI_MERGE_REQUEST_IID}`.  • **Dual tag+digest:** $\delta$ overrides $\tau$ during resolution. | **Aligned**                                                  |
| **6**  | **Hand-written Kaniko job with `rules:variables`**       | • Global vars: $m=3$ $\langle h, k/\pi, a \rangle$ (`IMAGE_REGISTRY`, `IMAGE_REPO`, `IMAGE_NAME`) + `rules:variables` $\tau$ | • **Rule-selected tag:** `rules:variables` dynamically binds `KANIKO_PUSH_ARGS` per ref (`$CI_COMMIT_TAG` vs. `$CI_COMMIT_REF_SLUG-$CI_COMMIT_SHORT_SHA`). | **Fully Aligned**                                            |
| **7**  | **Team B's component library**                           | • Defaults in `spec:inputs`: $\langle h/k/\pi \rangle$ (images) and $\langle \sigma h/k/\pi \rangle$ (charts), missing $a$  • Team B promote: dual $m=1$ full references (`source_image`, `destination`)  • Generic API spec: `https://<host>/artifactory/<key>/<path>/<file>` | • **Library-encapsulated coordinates:** Coordinate roots live inside the component's `spec:inputs:default`, not the consumer repo.  • **Multi-level nesting:** `$SERVICE_VERSION` (`dotenv`) traverses 2 component include levels literally.  • **Snapshot tag:** `0.0.0-SNAPSHOT` is overwritten on `main` pushes.  • **Generic package URL:** Uses `/artifactory/<key>/...` without `/api/`. | **Refinement Needed** *(add Generic URL family & snapshot tag handling)* |
| **8**  | **Non-image Artifactory packages & Testcontainers**      | • PyPI: `https://<auth>@<host>/artifactory/api/pypi/<key>/simple`  • Alpine: `https://<auth>@<host>/artifactory/<key>/v<ver>/main`  • Testcontainers: `<host>/<key>/` (trailing-slash prefix) | • **Two Artifactory URL patterns:** `/artifactory/api/<type>/<key>/...` vs. `/artifactory/<key>/...`, plus embedded `user:pass@` credentials.  • **Prefix injection:** `TESTCONTAINERS_HUB_IMAGE_NAME_PREFIX` acts as a partial coordinate $\langle h/k/ \rangle$ prepended at test runtime. | **Refinement Needed** *(add non-OCI URL families & prefix bindings)* |
| **9**  | **Runner virtuals vs. cluster locals**                   | • Runner `image:`/`services:`: $h/k_{\text{virtual}}/\pi/a:\tau[@\delta]$ (own or `teamc` virtual)  • Cluster values: $h/k_{\text{local}}/\pi/a:\tau$ | • **Policy boundary:** Admission policy blocks `*-virtual` in pods; virtual resolution traverses `locals[]` then `remotes[]` (including cross-team virtuals when ACLs permit). | **Fully Aligned**                                            |
| **10** | **GitOps manifest updates**                              | • `ociArtifact`: $m=2$ split $\langle \sigma h/k/\pi/a \rangle$ + `ociArtifactRevision`: $\langle \tau \rangle$ (or `${GITOPS_DEV_OCI_REPO}/${APP_NAME}`) | • Matches the $\{b_4\}$ cut shape; `ociArtifact` equals `oci://` + `host` + `oci_repo` + `chart_name`. | **Fully Aligned**                                            |
| **11** | **Component integration tests**                          | • `IT_UPSTREAM`: $\langle \sigma h/k/\pi/a \rangle$ shared across `helm-build-push-repo-chart` (producer) and `mirror-chart` (consumer)  • `mirror-image` src: $\langle h \rangle$ + $\langle k_{\text{virtual}}/a \rangle$ (`teamc-docker-virtual/alpine`) | • **Producer-consumer invariant:** `IT_UPSTREAM` directly links push output to pull input.  • **Docker Hub `library/` rule:** `teamc-docker-virtual/alpine` omits `library/` in input but requires `library/alpine` on `/v2/.../tags/list`. | **Fully Aligned**                                            |

### 2. Formal Extensions Required to Close Every Gap

#### Extension 1: Transport Medium & Non-OCI Artifactory URL Families ($\sigma$)

To represent every artifact referenced in Examples 1–11 without special-case hacks, extend the coordinate scheme $\sigma$ and serialization rules to five distinct protocol families:

| **Family**                                     | **Scheme / Pattern**                                         | **Canonical Coordinate Mapping**                             | **Used In**   |
| ---------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ | ------------- |
| **1. Docker / OCI Registry**                   | `""` or `"oci://"` at `<host>/<key>/<path>/<name>:<tag>[@<digest>]` | $C = (\sigma, h, k, \pi, a, \tau, \delta)$ (works identically for `docker`, `oci`, and `helmoci` repository types, including `POST /artifactory/api/docker/<k>/v2/promote`) | Ex. 1–7, 9–11 |
| **2. Classic / API-Mediated Artifactory Repo** | `https://[<auth>@]<host>/artifactory/api/<pkg_type>/<key>[/<subpath>]` | $\sigma = \text{"https://api/<pkg\_type>"}$, $h$, $k$, $\pi = \text{subpath}$, $(a, \tau)$ resolved from index/metadata (e.g., `helm`, `pypi`) | Ex. 2, 8      |
| **3. Direct-Layout Artifactory Repo**          | `https://[<auth>@]<host>/artifactory/<key>/<path>/<file>`    | $\sigma = \text{"https://direct"}$, $h$, $k$, $\pi = \text{path}$, $a = \text{file}$ (e.g., `generic`, `alpine`) | Ex. 7, 8      |
| **4. Ephemeral GitLab Job Artifact**           | `job://<job_name>/<artifact_path>`                           | $\sigma = \text{"job://"}$, $h = \text{job\_name}$, $\pi = \text{dir}$, $a = \text{filename}$ (e.g., `tool-$CI_COMMIT_TAG.tgz` from `helm-build-push-check-test`) | Ex. 3         |
| **5. Registry Prefix Injection**               | `<host>/<key>/` (trailing slash, $a = \varnothing, \tau = \varnothing$) | Partial coordinate $C_{\text{prefix}} = (\text{""}, h, k, [\pi], \varnothing, \varnothing, \varnothing)$ prepended to runtime image strings (e.g., `TESTCONTAINERS_HUB_IMAGE_NAME_PREFIX`) | Ex. 8         |

*(Note: When parsing any `https://` URL, the lexical parser must strip optional `userinfo@` credentials before extracting $h$ so `https://$USER:$PASS@registry.example.com/...` resolves $h = \text{registry.example.com}$.)*

#### Extension 2: Multi-Level Variable Merging & Sink-Dependent Expansion (Phase 1 Upgrade)

Your empirical CI Lint and job-log verification reveals that GitLab variable evaluation cannot be modeled as a single top-down substitution pass. Phase 1 of the resolution engine must implement **three exact GitLab rules**:

1. **Include-Time Deep Merge & Bidirectional Override:**

   - When a consumer includes a component (including nested components 2+ levels deep, as in Example 7), GitLab interpolates `$[[ inputs.* ]]` first, then deep-merges all included YAML maps into the root `.gitlab-ci.yml`.
   - **Consequence:** Top-level `variables:` defined inside a component become global variables for all consumer jobs, while top-level `variables:` defined in the consumer `.gitlab-ci.yml` override the component's top-level `variables:`—which directly alters `rules:if` evaluation inside the component (e.g., overriding `MAIN_BRANCH`).

2. **Exact GitLab Precedence Ladder (Highest $\to$ Lowest):**

   When resolving any variable name at job evaluation time, apply GitLab's official precedence order:

   $$\begin{aligned} &\text{1. Pipeline/Scan Execution Policy variables (policy-injected jobs only)} \\ &\text{2. Manual job run variables} \\ &\text{3. Pipeline variables (UI Run Pipeline, Schedule, API, Trigger, } \texttt{ci.variable}\text{ push option, upstream trigger)} \\ &\text{4. Project} > \text{Subgroup (closest first)} > \text{Group} > \text{Instance CI/CD settings} \\ &\text{5. } \texttt{dotenv}\text{ report artifacts from jobs in earlier stages or explicit } \texttt{needs:} \text{ (unless } \texttt{dependencies: []} \text{)} \\ &\text{6. YAML file variables: } \texttt{rules:variables} > \text{job } \texttt{variables:} > \texttt{workflow:rules:variables} > \text{top-level } \texttt{variables:} \\ &\text{7. Deployment variables} > \text{Predefined variables (except read-only } \texttt{CI\_ENVIRONMENT\_*} / \texttt{CI\_PAGES\_URL}\text{)} \end{aligned}$$

   *(Component `spec:inputs` are not variables and are substituted prior to this ladder.)*

3. **Sink-Dependent Expansion Matrix:**

   Because passing `$VAR` into a component input (`target_tag: "$APP_VERSION-$CI_COMMIT_TAG"`) copies the raw text `$APP_VERSION-$CI_COMMIT_TAG` into the template, the resolver must track **which YAML keyword sink** receives `$[[ inputs.x ]]`:

| **Template Sink Keyword**                 | **Evaluation Phase**     | **Allowed Variable Sources**                                 | **Resolver Behavior**                                        |
| ----------------------------------------- | ------------------------ | ------------------------------------------------------------ | ------------------------------------------------------------ |
| `include:component@<ref>`                 | Include time (pre-merge) | CI/CD settings, trigger/manual/schedule vars, select predefined vars (no YAML `variables:`) | Resolve before fetching component YAML                       |
| `$[[ inputs.x | expand_vars ]]`           | Include time (pre-merge) | Predefined + unmasked project/group/instance vars only (no YAML `variables:`, no nesting) | Expand once at interpolation time; leave consumer YAML `$VAR` literal |
| `rules:if`                                | Pipeline creation        | YAML global/workflow vars, CI/CD settings, pipeline/manual vars, predefined (bare `$VAR` comparison; **no `dotenv`**) | Evaluate boolean branch selection before building job graph  |
| `tags`, `resource_group`, `environment`   | Job creation             | YAML vars, CI/CD settings, pipeline/manual vars, predefined (**no `dotenv`**) | Expand prior to runner dispatch                              |
| `image`, `services`                       | Runner job start         | Job-scoped variables (including `dotenv` from `needs:`/earlier stages) | Single-pass expansion (`os.Expand`); shell `export` inside `script:` is ignored |
| `variables:`, `script:`, `before_script:` | Job runtime (shell)      | Full precedence ladder including `dotenv` artifacts + shell parameter expansion (`${IMAGE%:*}:$TAG`) | Evaluate full precedence + shell string ops                  |
| Job `name:`, `stage:`                     | **Never expanded**       | None (only `$[[ inputs.x ]]` literal text)                   | Treat any remaining `$VAR` as a literal string / syntax error |

#### Extension 3: Generalized Chart-to-Image Coupling Modes

Examples 1, 4, and 7 demonstrate **three distinct mechanisms** by which a Helm chart coordinate $C_{\text{chart}}$ binds to its embedded container image coordinate(s) $C_{\text{img}}$:

1. **Explicit Placeholder Substitution (`mode: placeholder`, Ex. 1):** `helm-build-push` rewrites literal tokens (`%APP_DOCKER_VERSION%` $\to$ `$APP_VERSION-$CI_COMMIT_TAG`) inside `values.yaml` during packaging.
2. **Chart-Template Synthesis (`mode: template_convention`, Ex. 4):** `values-<stage>.yaml` stores a partial version (`models.model-a.image.version: 2.1.0`), a CI job extracts it via `yq` into `dotenv` to drive `mirror-image`, and the Helm template concatenates `{{ .Values...version }}-{{ .Chart.Version }}` at render time.
3. **Chart-Version Identity (`mode: chart_version_identity`, Ex. 7):** The pipeline sets both the image tag and chart version to `$SERVICE_VERSION`, and stage values files override only `image.repository` to point to the stage's local repository.

#### Extension 4: Volatility Classification for Mutable Tags ($\tau$)

Example 7 introduces `0.0.0-SNAPSHOT` on `main` alongside protected release tags and Example 5 introduces MR preview tags (`preview-p<id>-mr<iid>`). The coordinate model should tag $\tau$ with a volatility flag:

- **Immutable / Release Tag** (e.g., SemVer release, `<upstream>-<CI_COMMIT_TAG>`, or paired with `@sha256:...`): Safe to cache tag $\to$ digest mappings across pipeline runs.
- **Mutable / Floating Tag** (e.g., `*-SNAPSHOT`, `latest`, branch/MR preview tags): Must be resolved against the registry at the exact pipeline execution timestamp (or extracted from the build/promote job log) rather than re-queried later.

### 3. Updated Input Checklist for the General Resolution Strategy

With the 11 examples factored in, a complete resolver configuration requires:

1. **Artifactory Instance Topology ($H_{\text{arti}}$):** Hostnames, access method (`repository_path`), repository catalog $\mathcal{R}$ (`docker`, `oci`, `helmoci`, `helm`, `generic`, `alpine`, `pypi` + `rclass` and virtual member lists), and host pull credentials.
2. **Component & Chart Role Bindings ($\mathcal{M}$):**
   - Mapping from `spec:inputs` (including `spec:inputs:default` values, as in Team B's library) to canonical slices of $C$ (or $(C_{\text{src}}, C_{\text{dst}})$).
   - Sink classification for each input (whether it lands in `script:`, `variables:`, `image:`, `rules:if`, or `job://` artifact inputs).
   - Chart-to-image coupling mode (`placeholder`, `template_convention`, or `chart_version_identity`) and Helm `values.yaml` extraction paths.
3. **Pipeline Runtime Context ($\mathcal{V}$):** Predefined/CI/CD variables, `dotenv` artifact outputs along `needs:` edges, and repository side-files (`VERSION`, `source`, or `values-<stage>.yaml`).

## Source Audit & Reliability Breakdown

| **Tier**                           | **Source**                                                   | **Verified Claims**                                          |
| ---------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ |
| **Tier 1 (Official Vendor Docs)**  | **JFrog Artifactory Documentation (2026)** — *Promote Docker Image REST API* (`promotedockerimage`), *Additional Docker Information*, *PyPI / Helm / Generic Repositories* | Verified that `POST /artifactory/api/docker/<sourceRepo>/v2/promote` supports both `docker` and `oci` / `helmoci` local repositories, and confirmed `/artifactory/api/<type>/<key>` vs. `/artifactory/<key>` URL routing. |
| **Tier 1 (Official Vendor Docs)**  | **GitLab CI/CD Documentation (2026)** — *CI/CD Inputs* (`[docs.gitlab.com/ci/inputs/](https://docs.gitlab.com/ci/inputs/)`), *CI/CD Variables & Precedence* (`[docs.gitlab.com/ci/variables/](https://docs.gitlab.com/ci/variables/)`), *Dotenv Variables* (`dotenv_variables/`), *Includes* (`includes.md`) | Verified `spec:inputs` interpolation prior to YAML deep-merge, `expand_vars` scope restrictions, global `variables:` bidirectional override behavior, `dotenv` availability (`script`/`variables:`/runner keywords, never `rules:if`), and the exact variable precedence hierarchy. |
| **Tier 1 (Official Project Docs)** | **Testcontainers Documentation** — *Image Name Substitution* (`TESTCONTAINERS_HUB_IMAGE_NAME_PREFIX`) | Verified prefix-based registry substitution semantics for container image references in test suites. |

- **Confidence Level: High.** Every example in your document aligns cleanly once the five extensions above (`job://` artifacts, non-OCI Artifactory URL layouts, bidirectional include-merge + sink-aware variable expansion, convention-based chart tag coupling, and mutable snapshot tag classification) are incorporated into the specification.

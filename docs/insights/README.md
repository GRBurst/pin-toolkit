# Insights

Findings gathered while building pin-toolkit, kept here so they are not rediscovered. They are
background notes about the systems the tool has to read (registries, CI configuration, Helm), not
specifications of the tool's behaviour.

Each page marks which statements are backed by vendor or standards documentation (with a reference
list of URLs) and which are **observed** behaviour or **unverified**. Treat observed behaviour as a
starting point to test against your own instance. All hosts, repository keys and component names in the
examples are placeholders.

| Page | What it covers |
|---|---|
| [artifactory.md](artifactory.md) | How Artifactory serves Docker, OCI and Helm: repository keys, local/remote/virtual repositories, resolution order, the registry API path, quirks (Docker Hub `library/`, pagination, 403 versus 404, multi-arch `Accept`), permissions, and what this means for resolving and pinning |
| [reference-shapes.md](reference-shapes.md) | The shapes in which image and chart references appear in CI and Helm (one string, variable, split inputs, chart values, `oci://` versus `https://` chart repositories, chains) and a compact coordinate model |
| [gitlab-variables.md](gitlab-variables.md) | How GitLab defines, merges, passes and expands variables (include entries, `image`/`services`, job variables, scripts, component inputs), precedence, and what a static reader can resolve |

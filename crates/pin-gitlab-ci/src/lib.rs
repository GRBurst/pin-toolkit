pub mod discover;
mod helm_cmd;
mod helm_oci;
pub mod pipeline;
mod policy;
pub mod predefined;
mod project;
mod psych;
mod script;
mod shell;
pub mod vars;

use std::ops::Range;
use std::path::Path;

use crate::discover::{PinTarget, discover, discover_with};
use crate::pipeline::budget;
use pin_core::files::ProjectFiles;
use pin_core::follow::{Scope, TOO_LARGE, Want};
use pin_core::oci::{pin_inline_image, plan_image_recorded};
use pin_core::origin::{Composed, Plan, Project, Use};
use pin_core::plugin::{
    Finding, KindSet, KindSpec, Plugin, PluginMeta, ProjectEnv, ScanError, Selection, Source,
};
use pin_core::policy::{Decision, Location};
use pin_core::report::{ReasonClass, Skip};
use pin_core::run::Ctx;

/// The plugin id (the `what` of its rules, P §8.4).
pub const ID: &str = "gitlab-ci";
/// Kind id of `image:` references (review L10).
pub const IMAGE: &str = "image";
/// Kind id of `services:` references (§4 C2, T-D26).
pub const SERVICE: &str = "service";
/// Kind id of top-level `component:` references.
pub const COMPONENT: &str = "component";
/// Kind id of classic `include:` project/ref mappings.
pub const INCLUDE: &str = "include";

/// Kind id of `oci://` Helm charts in script lines (C5, needs Helm >= 3.18).
pub const HELM_OCI: &str = "helm-oci";

/// The reference kinds this plugin finds (rules turn them off, P §8.5).
pub const KINDS: [KindSpec; 5] = [
    KindSpec {
        id: IMAGE,
        help: "image: references (C1)",
    },
    KindSpec {
        id: SERVICE,
        help: "services: references (C2)",
    },
    KindSpec {
        id: COMPONENT,
        help: "component: references, top-level and include: items (C3, C3b)",
    },
    KindSpec {
        id: INCLUDE,
        help: "include: project/ref mappings (C4)",
    },
    KindSpec {
        id: HELM_OCI,
        help: "oci:// Helm charts in script lines (C5, Helm >= 3.18)",
    },
];

/// The gitlab-ci plugin: `.gitlab-ci.yml` images, components and includes.
/// Component hosts that resolve come from the current project's GitLab host
/// set ([`Ctx::gitlab_enabled`], review L9); any other host is skipped before a
/// client is built (host gate, spec §6.2).
#[derive(Debug, Clone, Copy, Default)]
pub struct GitlabCi;

impl PluginMeta for GitlabCi {
    fn id(&self) -> &'static str {
        ID
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }
}

impl Plugin for GitlabCi {
    type Target = PinTarget;
    type Parsed = project::Parsed;

    /// `discover(text)` filtered by kind. `Err` = the file is not valid YAML
    /// (§6.9): no partial targets.
    fn scan(&self, _path: &Path, text: &str, on: &KindSet) -> Result<Vec<PinTarget>, ScanError> {
        Ok(discover(text)?
            .into_iter()
            .filter(|t| on.contains(target_kind(t)))
            .collect())
    }

    /// `ignore` key (T-D17): `{project}@{ref}` for an include, else the value
    /// with quotes stripped (`alpine:3.20` does not match a pinned
    /// `alpine:3.20@sha256:…`; `alpine:3.20*` does).
    fn ignore_key(&self, t: &PinTarget) -> Option<String> {
        Some(match t {
            PinTarget::IncludeRef { project, value, .. } => format!("{project}@{value}"),
            PinTarget::HelmOci { value, version, .. } => {
                helm_oci::reference(value, version.as_ref().map(|v| v.value.as_str()))
            }
            _ => t.value().to_string(),
        })
    }

    /// The token's start: the claim key of the project model (D373).
    fn target_start(&self, t: &PinTarget) -> Option<usize> {
        Some(t.start())
    }

    /// M2: `discover_with(text, image_paths)` filtered by kind, so the
    /// `image` kind switch also drops the `image-paths` targets.
    fn scan_selected(
        &self,
        _path: &Path,
        text: &str,
        sel: &Selection,
    ) -> Result<Vec<PinTarget>, ScanError> {
        Ok(discover_with(text, &sel.image_paths)?
            .into_iter()
            .filter(|t| sel.kinds.contains(target_kind(t)))
            .collect())
    }

    fn project(
        &self,
        files: &dyn ProjectFiles,
        env: &ProjectEnv,
        sel: &Selection,
    ) -> Option<Project<PinTarget>> {
        Some(project::project(files, env, sel))
    }

    /// The external includes to follow (D458, D506): `pipeline::external`.
    fn externals(&self, files: &dyn ProjectFiles, env: &ProjectEnv, scope: Scope<'_>) -> Vec<Want> {
        pipeline::external::wants(files, env, scope)
    }

    /// A fetched include is usable (D460, D510): at most 1 MiB, within the
    /// parse's path budget (D558) and 100 000 nodes after alias and
    /// merge-key expansion, and valid YAML, also
    /// through aliases (D549: checked last, on a file the node cap bounds).
    /// The tails name no value (VD62).
    fn external_ok(&self, text: &str, paths: &mut usize) -> Result<(), String> {
        if text.len() > budget::FOLLOWED_BYTES {
            return Err(TOO_LARGE.into());
        }
        // D558, D567: past what the project's path budget has left the file
        // is too large, as past the caps. D571: every walk is paid, usable
        // or not, so refused files cost one budget of walking, not one each:
        // a walk cut by the budget built all that was left, a file refused
        // after its walk pays what its paths hold, an invalid one its size
        // too. D574: `tree_within` takes what the failed walks (tab retries)
        // built, so the retries are bounded by what is left in total.
        let docs = pin_core::yaml::tree_within(text, paths).map_err(|e| {
            if e.msg == pin_core::yaml::PATHS_TOO_LARGE {
                *paths = 0;
                return TOO_LARGE.to_owned();
            }
            *paths = paths.saturating_sub(text.len());
            yaml_error(text, e.line)
        })?;
        if budget::expanded_nodes(&docs, budget::FOLLOWED_NODES) > budget::FOLLOWED_NODES {
            return Err(TOO_LARGE.into());
        }
        if let Some(line) = pipeline::value::too_deep(text, &docs) {
            return Err(yaml_error(text, Some(line)));
        }
        Ok(())
    }

    fn location(&self, p: &project::Parsed) -> Option<Location> {
        project::location(p)
    }

    fn artifact(&self, p: &project::Parsed) -> Option<String> {
        project::artifact(p)
    }

    /// One parse per use (VD63, D351), in the project model.
    fn parse_use(
        &self,
        u: &Use<PinTarget>,
        text: &str,
        env: &ProjectEnv,
    ) -> Result<project::Parsed, Skip> {
        project::parse_use(u, text, env)
    }

    /// V §5.9: a use-site digest pins only an image or service without a
    /// digest; its tag, `latest` when untagged.
    fn pin_tag(&self, p: &project::Parsed) -> Option<String> {
        match p {
            project::Parsed::Image(r) if r.digest.is_none() => Some(r.effective_tag().to_string()),
            project::Parsed::Image(_)
            | project::Parsed::Component(_)
            | project::Parsed::Include { .. } => None,
        }
    }

    /// S62 (D420, §L L13): an image's line comment records its tag on a
    /// flow line; components and includes keep the comment right after the
    /// token (a flow include's follows `}`).
    fn recorded_on_line(&self, p: &project::Parsed) -> bool {
        matches!(p, project::Parsed::Image(_))
    }

    /// D431 (security review 3 M1): an image consumes its recorded tag only
    /// in the anyway-pin shape (`anyway_pin`, as `resolve_use`); a tag in
    /// its own literal never reads the line comment.
    fn reads_record(&self, u: &Use<PinTarget>, p: &project::Parsed) -> bool {
        match (p, u.value.as_ref()) {
            (project::Parsed::Image(_), Ok(value)) => anyway_pin(u, value, &value.text()),
            (project::Parsed::Image(_), Err(_)) => false,
            (project::Parsed::Component(_) | project::Parsed::Include { .. }, _) => true,
        }
    }

    /// D623: `…@sha256:<64 hex>` whose own text names no tag, or a tag with
    /// a variable in it.
    fn record_slot(&self, token: &str) -> bool {
        let token = token.trim_matches(['"', '\'']);
        token.rsplit_once("@sha256:").is_some_and(|(name, hex)| {
            is_hex64(hex) && tag_range(name).is_none_or(|tag| name[tag].contains('$'))
        })
    }

    /// D437 (spot check 3 M-pre): an image holding a digest records a tag
    /// other than its composed one (`effective_tag`, as `resolve_use`).
    fn record_differs(&self, _u: &Use<PinTarget>, p: &project::Parsed, recorded: &str) -> bool {
        match p {
            project::Parsed::Image(r) => r.digest.is_some() && recorded != r.effective_tag(),
            project::Parsed::Component(_) | project::Parsed::Include { .. } => false,
        }
    }

    /// D625: an image's composed tag (`effective_tag`, as `resolve_use`).
    fn composed_tag(&self, p: &project::Parsed) -> Option<String> {
        match p {
            project::Parsed::Image(r) => Some(r.effective_tag().to_string()),
            project::Parsed::Component(_) | project::Parsed::Include { .. } => None,
        }
    }

    /// VD68: the `$NAME` and `${NAME}` names of `text`, in order, deduped
    /// (`$$X` is a literal `$`).
    fn names_in(&self, text: &str) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        vars::lex(text, false)
            .into_iter()
            .filter_map(|t| match t {
                vars::Tok::Var { name, .. } => Some(&text[name]),
                vars::Tok::Lit(_) | vars::Tok::Unsupported(_) => None,
            })
            .filter(|name| seen.insert(*name))
            .map(str::to_string)
            .collect()
    }

    /// The plan of one use under the decision the pass took for its group
    /// (D389): images through [`plan_image`](pin_core::oci::plan_image); components and includes
    /// follow (V1d2a.T20, T21).
    async fn resolve_use(
        &self,
        ctx: &Ctx,
        u: &Use<PinTarget>,
        p: &project::Parsed,
        d: &Decision,
        recorded: Option<&str>,
    ) -> Plan {
        let Ok(value) = u.value.as_ref() else {
            return unresolved(NO_VALUE);
        };
        let composed = value.text();
        match p {
            project::Parsed::Image(r) => {
                // Lane T's gap: without a comment an anyway pin records its
                // composed tag, which an accepted move writes.
                let anyway = anyway_pin(u, value, &composed);
                let recorded = anyway.then(|| recorded.unwrap_or(r.effective_tag()));
                plan_image_recorded(ctx, r, d, &composed, recorded).await
            }
            project::Parsed::Component(parts) => {
                policy::component_plan(ctx, parts, d, recorded).await
            }
            project::Parsed::Include {
                host,
                project,
                reference,
            } => policy::include_plan(ctx, (host, project, reference), d, recorded).await,
        }
    }

    async fn resolve(&self, ctx: &Ctx, src: &Source<'_>, t: &PinTarget) -> Finding {
        match t {
            PinTarget::Image {
                kind,
                line,
                start,
                end,
                value,
            } => pin_inline_image(ctx, ID, src, *line, *start, *end, value, kind).await,
            PinTarget::Component { parts, .. } => {
                policy::resolve_component(ctx, src, t, parts.as_ref()).await
            }
            PinTarget::IncludeRef { project, .. } => {
                policy::resolve_include(ctx, src, t, project).await
            }
            PinTarget::HelmOci { .. } => helm_oci::resolve(ctx, src, t).await,
            PinTarget::Unsupported { kind, reason, .. } => {
                policy::unsupported(src, t, kind, reason)
            }
        }
    }
}

/// The reason of a use whose value failed to compose (the pass resolves
/// only uses that composed).
const NO_VALUE: &str = "internal: the use has no composed value";

/// D420 (S62; plan review M2): an image's recorded tag decides only in the
/// resolve-anyway pin shape, `…/app:$TAG@sha256:…  # 2.4.1`: the tail
/// leaf is the use's own scalar and the composed tag lies outside it. A
/// definition's tail, a tag in the use's own text and an untagged value
/// keep the moved-tag guard.
fn anyway_pin(u: &Use<PinTarget>, value: &Composed, composed: &str) -> bool {
    u.own_tail() && tag_range(composed).is_some_and(|tag| !value.in_tail(tag))
}

/// The tag of an image reference: after the last `:` past the last `/`,
/// before the last `@`; `None` when untagged.
fn tag_range(composed: &str) -> Option<Range<usize>> {
    let end = composed.rfind('@').unwrap_or(composed.len());
    let name = composed[..end].rfind('/').map_or(0, |slash| slash + 1);
    let colon = composed[name..end].rfind(':')?;
    Some(name + colon + 1..end)
}

/// The 64 lowercase hex characters of a sha256 digest.
fn is_hex64(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A plan that decides nothing: `unresolved (<text>)`, an `error`-class reason.
fn unresolved(text: &'static str) -> Plan {
    Plan::unresolved(Skip::new(ReasonClass::Error, text))
}

/// The kind id of a discovered target.
fn target_kind(t: &PinTarget) -> &'static str {
    match t {
        PinTarget::Image { kind, .. } => kind,
        PinTarget::Component { .. } => COMPONENT,
        PinTarget::IncludeRef { .. } => INCLUDE,
        PinTarget::HelmOci { .. } => HELM_OCI,
        PinTarget::Unsupported { kind, .. } => kind,
    }
}

/// The text for a YAML error of a followed file (D510, VD62): `invalid YAML
/// at line <l>[, under <key path>]`. The parser's message may quote the text,
/// so it is never passed on; the key path is read from the keys of the lines
/// above (the parse failed: there is no tree), never from the line itself.
pub(crate) fn yaml_error(text: &str, line: Option<usize>) -> String {
    let Some(line) = line else {
        return "invalid YAML".into();
    };
    match key_path(text, line).as_slice() {
        [] => format!("invalid YAML at line {line}"),
        path => format!("invalid YAML at line {line}, under {}", path.join(".")),
    }
}

/// The keys of the mappings that enclose `line` (1-based), outermost first:
/// each is the nearest line above with a smaller indent. A sequence item
/// whose content starts at the line's indent or further is a sibling, no
/// ancestor.
fn key_path(text: &str, line: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(at) = line.checked_sub(1).filter(|i| *i < lines.len()) else {
        return Vec::new();
    };
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut limit = indent(lines[at]);
    let mut path = Vec::new();
    for l in lines[..at].iter().rev() {
        let (ind, item) = (indent(l), l.trim_start());
        if item.is_empty() || item.starts_with('#') || ind >= limit {
            continue;
        }
        let content = item.trim_start_matches(['-', ' ']);
        let col = ind + item.len() - content.len();
        limit = ind;
        if col >= indent(lines[at]) {
            continue;
        }
        let key = content
            .split_once(':')
            .filter(|(_, rest)| rest.is_empty() || rest.starts_with(' '));
        if let Some((key, _)) = key {
            let key = key.trim().trim_matches(['"', '\'']);
            path.push(key.chars().filter(|c| !c.is_control()).take(64).collect());
        }
    }
    path.reverse();
    path
}

#[cfg(test)]
mod tests {
    use pin_core::files::MemFiles;
    use pin_core::oci::ImageRef;
    use pin_core::origin::{Composed, FileId, Part, Site};

    use super::*;

    const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// The image use of `value` as one literal part (as `scan` makes it).
    fn image_use(value: &str) -> Use<PinTarget> {
        let at = Site::new(FileId(0), value, 0, 0..value.len(), value, true);
        let part = Part::Literal {
            at: at.clone(),
            range: 0..value.len(),
            text: value.into(),
        };
        Use {
            kind: IMAGE,
            at,
            context: String::new(),
            value: Ok(Composed { parts: vec![part] }),
            explicit: false,
            target: PinTarget::Image {
                kind: IMAGE,
                line: 0,
                start: 0,
                end: value.len(),
                value: value.into(),
            },
        }
    }

    /// D623: the tokens holding a record, told from their text (`{D}`: a
    /// digest).
    #[test]
    fn record_slot_forms() {
        let slot = |t: &str| GitlabCi.record_slot(&t.replace("{D}", DIGEST));
        for yes in [
            "$R/a:$T@{D}",
            "\"$IMG@{D}\"",
            "'$IMG@{D}'",
            "$R/a:${T}-slim@{D}",
            "$R/a:1.$MINOR@{D}",
            "$R/app@{D}",
            "$REG:5000/a:$T@{D}",
            "$REG:5000/a@{D}",
        ] {
            assert!(slot(yes), "{yes}");
        }
        for no in [
            "$R/a:1.2@{D}",
            "\"$R/a:1.2@{D}\"",
            "$REG:5000/a:1@{D}",
            "$R/a:$T",
            "$IMG",
            "h/g/p/c@0123456789abcdef0123456789abcdef01234567",
            "$R/a:$T@sha256:0123456789abcdef",
            "$R/a:$T@{D}0",
            "$R/a:$T@{D} x",
            "",
        ] {
            assert!(!slot(no), "{no}");
        }
    }

    /// D623: a use that consumes its line's record and holds a digest is a
    /// slot, so its record has a position: every use of the crate's
    /// fixtures and of the anyway-pin shapes below.
    #[test]
    fn every_reader_with_a_digest_is_a_slot() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let files = std::fs::read_dir(dir).expect("the fixtures");
        let paths = files.map(|e| e.expect("an entry").path());
        let mut texts: Vec<String> = paths
            .map(|p| std::fs::read_to_string(p).expect("a fixture"))
            .collect();
        texts.push(
            "variables: {R: reg.io, T: '1', IMG: 'reg.io/i:2', P: 'reg.io/p:'}\nj:\n  \
             image: $R/a:$T@{D}  # 1\n  services: [\"$IMG@{D}\", '$R/b:${T}-slim@{D}', \
             $R/c:1.$T@{D}, $R/d:4@{D}, $R/e@{D}, '${P}5@{D}', '$P$T@{D}']\n"
                .replace("{D}", DIGEST),
        );
        let (env, sel) = (
            ProjectEnv::default(),
            Selection::from(KindSet::defaults(&KINDS)),
        );
        let mut readers = Vec::new();
        for text in &texts {
            let files = MemFiles::new().run(".gitlab-ci.yml", text);
            let project = GitlabCi.project(&files, &env, &sel).expect("a model");
            for u in &project.uses {
                let Ok(value) = u.value.as_ref().map(Composed::text) else {
                    continue;
                };
                let parsed = GitlabCi.parse_use(u, &value, &env);
                let reads = parsed.is_ok_and(|p| GitlabCi.reads_record(u, &p));
                if reads && value.contains("@sha256:") {
                    let token = &text[u.at.span.clone()];
                    assert!(GitlabCi.record_slot(token), "{token}");
                    readers.push(token);
                }
            }
        }
        assert_eq!(readers.len(), 5, "{readers:?}");
    }

    /// `record_differs` of the image `value` against the `recorded` tag.
    fn differs(value: &str, recorded: &str) -> bool {
        let u = image_use(value);
        let p = project::Parsed::Image(ImageRef::parse(value).expect("an image"));
        GitlabCi.record_differs(&u, &p, recorded)
    }

    /// D437 (P22): a digest-pinned image records a tag differing from its
    /// composed one (`latest` when untagged); no digest never differs.
    #[test]
    fn record_differs_digest_and_other_tag() {
        let pinned = format!("a:1.1@{DIGEST}");
        assert!(differs(&pinned, "1.0"), "recorded 1.0, composed 1.1");
        assert!(!differs(&pinned, "1.1"), "recorded is the composed tag");
        assert!(!differs("a:1.1", "1.0"), "no digest");
        let untagged = format!("a@{DIGEST}");
        assert!(differs(&untagged, "1.0"), "recorded 1.0, composed latest");
        assert!(!differs(&untagged, "latest"), "recorded is latest");
    }
}

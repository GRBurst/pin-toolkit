//! The `helm` plugin (spec §4 H2/H3): container images in Helm values files.

pub mod edit;
pub mod values;

#[cfg(test)]
mod test_corpus;

use std::path::Path;

use pin_core::oci::{ImageDecision, ImageRef, decide_image, pin_inline_image};
use pin_core::plugin::{
    Finding, KindSet, KindSpec, Plugin, PluginMeta, ScanError, Selection, Source,
};
use pin_core::report::{Notice, Status};
use pin_core::run::Ctx;

use crate::edit::map_edit;
use crate::values::{ImageMap, ValuesTarget, discover};

/// Kind id of the images in values files.
pub const VALUES_IMAGE: &str = "values-image";

/// The kinds this plugin finds.
pub const KINDS: [KindSpec; 1] = [KindSpec {
    id: VALUES_IMAGE,
    default_on: true,
    help: "image references in Helm values files: image strings (H2) and image maps (H3)",
}];

/// Files the plugin claims by default (globs, D134).
pub const DEFAULT_FILES: [&str; 4] = [
    "**/values.yaml",
    "**/values.yml",
    "**/values[-.]*.yaml",
    "**/values[-.]*.yml",
];

/// The helm plugin: images in `values*.yaml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Helm;

impl PluginMeta for Helm {
    fn id(&self) -> &'static str {
        "helm"
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }

    fn default_files(&self) -> &'static [&'static str] {
        &DEFAULT_FILES
    }
}

impl Helm {
    /// `discover` when `values-image` is on, else nothing.
    fn found(text: &str, on: &KindSet, tag_digest: bool) -> Result<Vec<ValuesTarget>, ScanError> {
        if on.contains(VALUES_IMAGE) {
            discover(text, tag_digest)
        } else {
            Ok(Vec::new())
        }
    }
}

impl Plugin for Helm {
    type Target = ValuesTarget;

    /// `discover` with the O2 default (`tag_digest` on), when `values-image`
    /// is on. `Err` = the file is not valid YAML (§6.9).
    fn scan(&self, _path: &Path, text: &str, on: &KindSet) -> Result<Vec<ValuesTarget>, ScanError> {
        Self::found(text, on, true)
    }

    /// `discover` with the selection's `tag_digest` (D143).
    fn scan_selected(
        &self,
        _path: &Path,
        text: &str,
        sel: &Selection,
    ) -> Result<Vec<ValuesTarget>, ScanError> {
        Self::found(text, &sel.kinds, sel.tag_digest)
    }

    /// What `ignore` patterns match (§F.9): the string, the composed
    /// reference of a map, the decoded or composed reference of a skip
    /// (D154).
    fn ignore_key(&self, t: &ValuesTarget) -> Option<String> {
        Some(match t {
            ValuesTarget::Inline { value, .. } => value.clone(),
            ValuesTarget::Map(m) => m.reference.clone(),
            ValuesTarget::Skip { reference, .. } => reference.clone(),
        })
    }

    async fn resolve(&self, ctx: &Ctx, src: &Source<'_>, t: &ValuesTarget) -> Finding {
        match t {
            ValuesTarget::Inline {
                line,
                start,
                end,
                value,
            } => pin_inline_image(ctx, src.text, *line, *start, *end, value, VALUES_IMAGE).await,
            ValuesTarget::Map(m) => resolve_map(ctx, m).await,
            ValuesTarget::Skip {
                line,
                reference,
                old,
                reason,
                ..
            } => skipped(finding(*line, reference, old), reason),
        }
    }
}

/// An unresolved finding of this plugin's kind, no edits.
fn finding(line: usize, reference: &str, old: &str) -> Finding {
    Finding {
        line,
        kind: VALUES_IMAGE,
        reference: reference.to_string(),
        old: old.to_string(),
        new: None,
        status: Status::Unresolved,
        reason: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
}

fn skipped(mut f: Finding, reason: &str) -> Finding {
    f.status = Status::Skipped;
    f.reason = Some(reason.to_string());
    f
}

/// The finding of an image map: the decision of `decide_image` on its
/// composed reference, written by `map_edit` (§F.12).
async fn resolve_map(ctx: &Ctx, m: &ImageMap) -> Finding {
    let mut f = finding(m.line, &m.reference, &m.reference);
    let Ok(r) = ImageRef::parse(&m.reference) else {
        return skipped(f, "unparseable reference");
    };
    let (status, tag, digest) = match decide_image(ctx, &r).await {
        Ok(ImageDecision::Current) => {
            f.status = Status::Ok;
            return f;
        }
        Ok(ImageDecision::Pin { digest }) => (Status::Pinned, None, digest),
        Ok(ImageDecision::Repin {
            digest,
            reason,
            notice,
        }) => {
            f.reason = Some(reason);
            f.notice = notice;
            (Status::Pinned, None, digest)
        }
        Ok(ImageDecision::Update { tag, digest }) => (Status::Updated, Some(tag), digest),
        Ok(ImageDecision::Skip(reason)) => return skipped(f, &reason),
        Err(msg) => {
            f.reason = Some(msg);
            return f;
        }
    };
    match map_edit(m, tag.as_deref(), &digest) {
        Ok(e) => {
            f.status = status;
            f.new = Some(e.new_ref);
            f.edits = e.edits;
        }
        // no re-pin happened: no moved-tag notice (final review L4)
        Err(why) => {
            f.reason = Some(why.to_string());
            f.notice = Notice::Plain;
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

    /// D132/D133: one kind, on by default; the help names both forms.
    #[test]
    fn meta() {
        assert_eq!(Helm.id(), "helm");
        let ids: Vec<_> = Helm.kinds().iter().map(|k| k.id).collect();
        assert_eq!(ids, ["values-image"]);
        assert!(Helm.kinds()[0].default_on);
        let help = Helm.kinds()[0].help;
        assert!(help.contains("H2") && help.contains("H3"), "{help}");
        assert_eq!(Helm.default_files(), DEFAULT_FILES);
    }

    /// `scan` is `discover` for the enabled kind only.
    #[test]
    fn scan_is_discover_filtered_by_kind() {
        let text = "image: nginx:1.25\n";
        let on = KindSet::defaults(&KINDS);
        let found = Helm.scan(Path::new("values.yaml"), text, &on).unwrap();
        assert_eq!(found, discover(text, true).unwrap());
        assert_eq!(found.len(), 1);
        let mut off = on;
        off.set(VALUES_IMAGE, false);
        assert_eq!(Helm.scan(Path::new("values.yaml"), text, &off), Ok(vec![]));
        assert!(
            Helm.scan(
                Path::new("values.yaml"),
                "a: [\n",
                &KindSet::defaults(&KINDS)
            )
            .is_err()
        );
    }

    /// The globs as pin-toolkit builds them (`literal_separator(true)`).
    fn default_set() -> GlobSet {
        let mut b = GlobSetBuilder::new();
        for g in DEFAULT_FILES {
            let glob: Glob = GlobBuilder::new(g).literal_separator(true).build().unwrap();
            b.add(glob);
        }
        b.build().unwrap()
    }

    /// D134: values files at any depth; nothing else.
    #[test]
    fn default_files_glob_table() {
        let set = default_set();
        for yes in [
            "values.yaml",
            "values.yml",
            "charts/app/values.yaml",
            "deploy/values-prod.yaml",
            "values.prod.yml",
        ] {
            assert!(set.is_match(yes), "{yes} must match");
        }
        for no in [
            "Chart.yaml",
            "myvalues.yaml",
            "values_x.yaml",
            "values.yaml.gotmpl",
            "values/x.yaml",
            "values.json",
            "helmfile.yaml",
            "templates/deployment.yaml",
        ] {
            assert!(!set.is_match(no), "{no} must not match");
        }
    }
}

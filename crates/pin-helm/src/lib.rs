//! The `helm` plugin (spec §4 H2/H3): container images in Helm values files.

pub mod deps;
pub mod edit;
pub mod values;

#[cfg(test)]
mod test_corpus;

use std::path::Path;

use pin_core::oci::{ImageDecision, ImageRef, decide_image, pin_inline_image};
use pin_core::plugin::{
    Finding, KindSet, KindSpec, Plugin, PluginMeta, ScanError, Selection, Source,
};
use pin_core::policy::{Location, Style, Where};
use pin_core::report::{Notice, ReasonClass, Skip, Status};
use pin_core::run::Ctx;

use crate::edit::map_edit;
use crate::values::{ImageMap, ValuesTarget, discover};

/// The plugin id (the `what` of its rules, P §8.4).
pub const ID: &str = "helm";

/// Kind id of the images in values files.
pub const VALUES_IMAGE: &str = "values-image";

/// The kinds this plugin finds.
pub const KINDS: [KindSpec; 1] = [KindSpec {
    id: VALUES_IMAGE,
    help: "image references in Helm values files: image strings (H2) and image maps (H3)",
}];

/// The helm plugin: images in `values*.yaml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Helm;

impl PluginMeta for Helm {
    fn id(&self) -> &'static str {
        ID
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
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
    type Parsed = ();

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
            } => pin_inline_image(ctx, ID, src, *line, *start, *end, value, VALUES_IMAGE).await,
            ValuesTarget::Map(m) => resolve_map(ctx, src, m).await,
            ValuesTarget::Skip {
                line,
                reference,
                old,
                reason,
                ..
            } => finding(*line, reference, old).skipped(Skip::new(ReasonClass::Policy, *reason)),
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
        reason_class: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
}

/// The finding of an image map: `skipped` under a `style = off` decision
/// (D208), else the decision of `decide_image` on its composed reference,
/// written by `map_edit` (§F.12).
async fn resolve_map(ctx: &Ctx, src: &Source<'_>, m: &ImageMap) -> Finding {
    let mut f = finding(m.line, &m.reference, &m.reference);
    let Ok(r) = ImageRef::parse(&m.reference) else {
        return f.skipped(Skip::new(ReasonClass::Policy, "unparseable reference"));
    };
    let d = ctx
        .decide_at(
            (&src.display, m.line),
            ID,
            VALUES_IMAGE,
            Where::Literal,
            Some(&Location::image(&r)),
        )
        .await;
    if d.style == Style::Off {
        return f.skipped(Skip::new(
            ReasonClass::Off,
            format!("pinning off by {}", d.rule),
        ));
    }
    let (status, tag, digest) = match decide_image(ctx, &r, &d).await {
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
            f.reason = Some(reason.into());
            f.notice = notice;
            (Status::Pinned, None, digest)
        }
        Ok(ImageDecision::Update { tag, digest }) => (Status::Updated, Some(tag), digest),
        Ok(ImageDecision::Skip(s)) => return f.skipped(s),
        Err(s) => return f.unresolved(s),
    };
    match map_edit(m, tag.as_deref(), &digest) {
        Ok(e) => {
            f.status = status;
            f.new = Some(e.new_ref);
            f.edits = e.edits;
        }
        // no re-pin happened: no moved-tag notice (final review L4)
        Err(why) => {
            f = f.unresolved(Skip::new(ReasonClass::Error, why));
            f.notice = Notice::Plain;
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D132/D133: one kind; the help names both forms.
    #[test]
    fn meta() {
        assert_eq!(Helm.id(), "helm");
        let ids: Vec<_> = Helm.kinds().iter().map(|k| k.id).collect();
        assert_eq!(ids, ["values-image"]);
        let help = Helm.kinds()[0].help;
        assert!(help.contains("H2") && help.contains("H3"), "{help}");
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
}

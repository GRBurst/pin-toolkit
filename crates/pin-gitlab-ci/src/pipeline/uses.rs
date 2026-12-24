//! The uses of a pipeline and their scopes (V §6.2, §6.3; D307-D309).

use std::rc::Rc;

use pin_core::origin::FileId;
use pin_core::plugin::ImagePaths;
use pin_core::text::LineIndex;
use pin_core::yaml::{Doc, PathSeg, ScalarRef};

use super::value::{Map, Scalar, Value, file_scalars};
use crate::discover::{image_kind, is_component_path, is_include_mapping};
use crate::script;
use crate::{IMAGE, SERVICE};

/// The job's scalars whose value contains `$` (V §5.1 Use, D298): `image` or
/// `image.name`, then `services[i]` or `services[i].name`. A `trigger` job
/// has no uses (M5).
pub(crate) fn job_targets(job: &Map) -> Vec<(&'static str, Rc<Scalar>)> {
    if job.get("trigger").is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(s) = image_of(job.get("image")) {
        out.push((IMAGE, s));
    }
    if let Some(Value::Seq(items)) = job.get("services") {
        for s in items.iter().filter_map(|item| image_of(Some(item))) {
            out.push((SERVICE, s));
        }
    }
    out.retain(|(_, s)| s.value.contains('$'));
    out
}

/// The image and services targets of a file, in every document (V §5.1, D308),
/// and its image-paths targets (V1c, D334), as `(kind, explicit, scalar)`.
/// A scalar that discover claims is never an image-paths target: discover's
/// order (`image_kind`, component, include mapping, helm, image-paths; M1,
/// D340) is kept by reusing its predicates.
pub(crate) fn file_targets(
    file: FileId,
    display: &str,
    text: &str,
    docs: &[Doc],
    extra: &ImagePaths,
) -> Vec<(&'static str, bool, Rc<Scalar>)> {
    let lines = LineIndex::new(text);
    file_scalars(file, display, text, docs, |s| {
        if let Some(kind) = image_kind(&s.path) {
            return s.value.contains('$').then_some((kind, false));
        }
        (s.value.contains('$') && image_path(text, &lines, extra, s)).then_some((IMAGE, true))
    })
    .into_iter()
    .map(|((kind, explicit), s)| (kind, explicit, s))
    .collect()
}

/// M1 (T39c): the sites (span starts) of a file's `image-paths` scalars
/// without `$`: declared images that discover pins per file (no use;
/// `Project.declared`).
pub(crate) fn declared_images(
    file: FileId,
    display: &str,
    text: &str,
    docs: &[Doc],
    extra: &ImagePaths,
) -> Vec<usize> {
    if extra.is_empty() {
        return Vec::new();
    }
    let lines = LineIndex::new(text);
    let literal = |s: &ScalarRef| image_kind(&s.path).is_none() && !s.value.contains('$');
    file_scalars(file, display, text, docs, |s| {
        (literal(s) && image_path(text, &lines, extra, s)).then_some(())
    })
    .into_iter()
    .map(|((), s)| s.site.span.start)
    .collect()
}

/// `s` is an `image-paths` target: `extra` names it and no earlier kind of
/// discover claims it (component, include mapping, helm).
fn image_path(text: &str, lines: &LineIndex, extra: &ImagePaths, s: &ScalarRef) -> bool {
    extra.matches(&s.path)
        && !(is_component_path(&s.path)
            || matches!(&s.path[..], [pre @ .., PathSeg::Key(_)] if is_include_mapping(pre))
            || !script::helm_targets(text, lines, s).is_empty())
}

/// `v` as a scalar, or its `name` key when it is a map.
fn image_of(v: Option<&Value>) -> Option<Rc<Scalar>> {
    match v? {
        Value::Scalar(s) => Some(s.clone()),
        Value::Map(m) => match m.get("name")? {
            Value::Scalar(s) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::value::parse_map;

    fn targets(text: &str) -> Vec<(&'static str, String)> {
        job_targets(&parse_map(text))
            .into_iter()
            .map(|(kind, s)| (kind, s.value.clone()))
            .collect()
    }

    #[test]
    fn image_forms() {
        assert_eq!(targets("image: $A:1\n"), [(IMAGE, "$A:1".to_string())]);
        assert_eq!(
            targets("image:\n  name: x$A\n  entrypoint: [sh]\n"),
            [(IMAGE, "x$A".to_string())]
        );
    }

    #[test]
    fn services_forms() {
        assert_eq!(
            targets("image: a$X\nservices:\n  - $S\n  - name: $T:1\n  - b\n"),
            [
                (IMAGE, "a$X".to_string()),
                (SERVICE, "$S".to_string()),
                (SERVICE, "$T:1".to_string()),
            ]
        );
    }

    #[test]
    fn literal_images_are_not_uses() {
        assert!(targets("image: alpine:3\nservices: [redis]\n").is_empty());
    }

    #[test]
    fn trigger_job_has_no_uses() {
        assert!(targets("trigger:\n  include: x.yml\nimage: $X\n").is_empty());
    }
}

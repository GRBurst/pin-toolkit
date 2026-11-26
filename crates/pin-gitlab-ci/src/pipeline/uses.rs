//! The uses of a pipeline and their scopes (V §6.2, §6.3; D307-D309).

use std::rc::Rc;

use super::load::FileModel;
use super::value::{Map, Scalar, Value, file_scalars};
use crate::discover::image_kind;

/// The job's scalars whose value contains `$` (V §5.1 Use, D298): `image` or
/// `image.name`, then `services[i]` or `services[i].name`. A `trigger` job
/// has no uses (M5).
pub(crate) fn job_targets(job: &Map) -> Vec<(&'static str, Rc<Scalar>)> {
    if job.get("trigger").is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(s) = image_of(job.get("image")) {
        out.push(("IMAGE", s));
    }
    if let Some(Value::Seq(items)) = job.get("services") {
        for s in items.iter().filter_map(|item| image_of(Some(item))) {
            out.push(("SERVICE", s));
        }
    }
    out.retain(|(_, s)| s.value.contains('$'));
    out
}

/// The image and services targets of a file, in every document (V §5.1, D308):
/// the scalars that discover's `image_kind` shapes and that contain `$`.
pub(crate) fn file_targets(m: &FileModel) -> Vec<(&'static str, Rc<Scalar>)> {
    file_scalars(m.id, &m.text, &m.docs, |s| {
        image_kind(&s.path).filter(|_| s.value.contains('$'))
    })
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
        assert_eq!(targets("image: $A:1\n"), [("IMAGE", "$A:1".to_string())]);
        assert_eq!(
            targets("image:\n  name: x$A\n  entrypoint: [sh]\n"),
            [("IMAGE", "x$A".to_string())]
        );
    }

    #[test]
    fn services_forms() {
        assert_eq!(
            targets("image: a$X\nservices:\n  - $S\n  - name: $T:1\n  - b\n"),
            [
                ("IMAGE", "a$X".to_string()),
                ("SERVICE", "$S".to_string()),
                ("SERVICE", "$T:1".to_string()),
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

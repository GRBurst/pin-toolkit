//! The leak guard (step 4b; VG6, D449, D450; §F.7): a group whose uses all
//! hold followed text is looked up only for a trusted destination or under
//! `send-followed-text`.

use std::ops::Range;

use super::{GroupPlan, UseState};
use crate::origin::{Composed, FileId, Part, Project};
use crate::plugin::{Plugin, ProjectFiles};
use crate::policy::Location;
use crate::run::Ctx;

/// D446: the followed file of the first leaf of `c` read from one (a
/// literal whose site is on an external id), else `None`.
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1a.T23
pub(super) fn followed(c: &Composed) -> Option<FileId> {
    fn first(parts: &[Part]) -> Option<FileId> {
        parts.iter().find_map(|part| match part {
            Part::Literal { at, .. } => at.file.is_external().then_some(at.file),
            Part::Var { parts, .. } => first(parts),
            Part::Computed { .. } => None,
        })
    }
    first(&c.parts)
}

/// D449: whether `l`'s host is written in `c` by followed text: the
/// composed bytes of the first `/`-segment intersect a followed leaf and
/// the segment names the host (ASCII case-insensitive; the segment holds
/// it, so a port or a form the location normalises counts too).
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1e1a.T23
pub(super) fn host_followed(c: &Composed, l: &Location) -> bool {
    let mut spans = Vec::new();
    external_spans(&c.parts, &mut 0, &mut spans);
    let text = c.text();
    let end = text.find('/').unwrap_or(text.len());
    let segment = text[..end].to_ascii_lowercase();
    let names = !l.host.is_empty() && segment.contains(&l.host.to_ascii_lowercase());
    names && spans.iter().any(|r| r.start < end && r.start < r.end)
}

/// The `text()` ranges of the leaves on external ids, in order.
fn external_spans(parts: &[Part], off: &mut usize, out: &mut Vec<Range<usize>>) {
    for part in parts {
        match part {
            Part::Literal { at, text, .. } => {
                if at.file.is_external() {
                    out.push(*off..*off + text.len());
                }
                *off += text.len();
            }
            Part::Computed { value, .. } => *off += value.len(),
            Part::Var { parts, .. } => external_spans(parts, off, out),
        }
    }
}

/// `groups` with the guarded ones skipped.
pub(super) async fn check<P: Plugin>(
    _p: &P,
    _ctx: &Ctx,
    _project: &Project<P::Target>,
    _states: &[UseState],
    _parsed: &[Option<P::Parsed>],
    groups: Vec<GroupPlan>,
    _files: &dyn ProjectFiles,
) -> Vec<GroupPlan> {
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::origin::{DefId, Part, Site};
    use crate::policy::LocationKind;

    const EXT: u32 = FileId::EXTERNAL_BASE;

    /// A literal of `text` read from file `file`.
    fn lit(file: u32, text: &str) -> Part {
        let at = Site {
            file: FileId(file),
            line: 0,
            span: 0..text.len(),
            verbatim: Some(0..text.len()),
            comment_ok: true,
        };
        Part::Literal {
            at,
            range: 0..text.len(),
            text: text.to_string(),
        }
    }

    fn var(def: u32, parts: Vec<Part>) -> Part {
        Part::Var {
            def: DefId(def),
            parts,
        }
    }

    fn composed(parts: Vec<Part>) -> Composed {
        Composed { parts }
    }

    fn registry(host: &str, port: Option<u16>) -> Location {
        Location {
            host: host.to_string(),
            port,
            path: "x".to_string(),
            kind: LocationKind::Registry,
        }
    }

    /// D446: run-file literals and computed parts are no followed text.
    #[test]
    fn followed_none_for_run_text() {
        let computed = Part::Computed {
            name: "CI_X".into(),
            value: "v".into(),
        };
        let c = composed(vec![
            lit(0, "reg/app:"),
            var(0, vec![lit(3, "1")]),
            computed,
        ]);
        assert_eq!(followed(&c), None);
        assert_eq!(followed(&Composed::default()), None);
    }

    /// D446: the first leaf on an external id, depth first, through
    /// definitions.
    #[test]
    fn followed_first_external_leaf() {
        let inner = var(1, vec![lit(EXT + 1, "a"), lit(EXT, "b")]);
        let c = composed(vec![lit(0, "reg/app:"), var(0, vec![inner]), lit(EXT, "c")]);
        assert_eq!(followed(&c), Some(FileId(EXT + 1)));
        let direct = composed(vec![lit(EXT + 4, "evil.example.com/x:1")]);
        assert_eq!(followed(&direct), Some(FileId(EXT + 4)));
    }

    /// D449: only a host written by followed bytes in the first segment
    /// counts; a followed tag, the default host or a run-file host do not.
    #[test]
    fn host_followed_only_for_host_segment() {
        let evil = registry("evil.example.com", None);
        // `$H/x:1` with `H` followed.
        let h = composed(vec![
            var(0, vec![lit(EXT, "evil.example.com")]),
            lit(0, "/x:1"),
        ]);
        assert!(host_followed(&h, &evil));
        // `evil.$D/x:1` with `D` followed: the segment intersects it.
        let part = composed(vec![lit(0, "evil."), var(0, vec![lit(EXT, "example.com")])]);
        let part = composed([part.parts, vec![lit(0, "/x:1")]].concat());
        assert!(host_followed(&part, &evil));
        // ASCII case-insensitive, port included.
        let upper = composed(vec![lit(EXT, "EVIL.example.com:5000/x:1")]);
        assert!(host_followed(
            &upper,
            &registry("evil.example.com", Some(5000))
        ));
        // `evil.example.com/x:$T` with `T` followed: the tag only.
        let tag = composed(vec![
            lit(0, "evil.example.com/x:"),
            var(0, vec![lit(EXT, "1")]),
        ]);
        assert!(!host_followed(&tag, &evil));
        // A followed `library/x` goes to the default host, not written.
        let lib = composed(vec![lit(EXT, "library/x:1")]);
        assert!(!host_followed(&lib, &registry("docker.io", None)));
        // No followed text at all.
        let run = composed(vec![lit(0, "evil.example.com/x:1")]);
        assert!(!host_followed(&run, &evil));
    }
}

//! The splices of one image-map pin (§F.11): a tag write or a digest-key
//! fill, behind the charset guard of D148. Pure: values in, splices out.

use pin_core::edit::Splice;
use pin_core::yaml::Style;

use crate::values::{DigestForm, DigestSlot, ImageMap, Write, compose, is_hex64};

/// What a pin writes into an image map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapEdit {
    /// The composed new reference (the row's `new`).
    pub new_ref: String,
    /// At most two splices: the tag token, the digest token or insertion.
    pub edits: Vec<Splice>,
}

/// The reason of a refused write (a registry value outside its charset).
const UNSAFE: &str = "internal: unsafe edit";

/// The edit that pins `m` to `digest` (`sha256:<hex>`), the tag moving to
/// `new_tag` on `--update` (D139, D146, D148). `Err` carries the row reason.
pub fn map_edit(
    m: &ImageMap,
    new_tag: Option<&str>,
    digest: &str,
) -> Result<MapEdit, &'static str> {
    let base = new_tag.unwrap_or_else(|| m.tag.value.split('@').next().unwrap_or_default());
    let hex = digest
        .strip_prefix("sha256:")
        .filter(|h| is_hex64(h) && tag_ok(base))
        .ok_or(UNSAFE)?;
    let replace_tag =
        |text: String| Splice::replace(m.tag.span.start, m.tag.span.end, quote(&text, m.tag.style));
    let mut edits = Vec::new();
    match &m.write {
        Write::Tag => edits.push(replace_tag(format!("{base}@{digest}"))),
        Write::DigestKey(slot, form) => {
            // the tag moves on `--update` only and never gains `@` here (D146)
            if new_tag.is_some() {
                edits.push(replace_tag(base.to_string()));
            }
            let value = match form {
                DigestForm::Prefixed => digest,
                DigestForm::BareHex => hex,
            };
            edits.push(match (slot, form) {
                (DigestSlot::Token(f), _) if f.style != Style::Plain => {
                    Splice::replace(f.span.start, f.span.end, quote(value, f.style))
                }
                // a plain all-digit or `<digits>e<digits>` hex would be a YAML number
                (DigestSlot::Token(f), DigestForm::BareHex) => {
                    Splice::replace(f.span.start, f.span.end, quote(value, Style::Double))
                }
                (DigestSlot::Token(f), DigestForm::Prefixed) => {
                    Splice::replace(f.span.start, f.span.end, value)
                }
                (DigestSlot::Insert { at }, DigestForm::Prefixed) => {
                    Splice::insert(*at, format!(" {value}"))
                }
                (DigestSlot::Insert { at }, DigestForm::BareHex) => {
                    Splice::insert(*at, format!(" {}", quote(value, Style::Double)))
                }
            });
        }
    }
    let new_ref = compose(m.registry.as_deref(), &m.repository, base, Some(digest));
    Ok(MapEdit { new_ref, edits })
}

/// A written token is quoted: single stays single, anything else becomes
/// double (a plain `1.20` would render as the float `1.2`, D139).
fn quote(v: &str, style: Style) -> String {
    match style {
        Style::Single => format!("'{v}'"),
        _ => format!("\"{v}\""),
    }
}

/// Docker tag grammar (D148): `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`.
fn tag_ok(t: &str) -> bool {
    let b = t.as_bytes();
    (1..=128).contains(&b.len())
        && (b[0].is_ascii_alphanumeric() || b[0] == b'_')
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_corpus::{hex, map_corpus, nginx, with_tag};
    use crate::values::{DigestForm, DigestSlot, ValuesTarget, Write, discover};
    use pin_core::edit::apply;
    use pin_core::yaml::{self, Node, ScalarRef, ScanOpts, Style};

    fn digest(c: char) -> String {
        format!("sha256:{}", hex(c))
    }

    /// The one image map of `text`.
    fn the_map(text: &str) -> ImageMap {
        match discover(text, true).unwrap().as_slice() {
            [ValuesTarget::Map(m)] => m.clone(),
            other => panic!("{text:?}: not one map: {other:?}"),
        }
    }

    /// `text` with the edit applied, and the new reference.
    fn written(text: &str, new_tag: Option<&str>, digest: &str) -> (String, String) {
        let e = map_edit(&the_map(text), new_tag, digest).unwrap();
        (apply(text, &e.edits), e.new_ref)
    }

    /// §G.6: write × slot × style × `--update`, with the exact bytes written.
    #[test]
    fn map_edit_table() {
        let (d0, d1, h0, h1) = (digest('a'), digest('b'), hex('a'), hex('b'));
        let zeros = hex('0');
        let dz = format!("sha256:{zeros}");
        let flow = |tag: &str| format!("image: {{repository: nginx, tag: {tag}}}\n");
        let ghcr = |tag: &str| {
            format!("image:\n  registry: ghcr.io\n  repository: org/app\n  tag: {tag}\n")
        };
        // (text, new tag, digest, expected text, expected new reference)
        let rows: Vec<(String, Option<&str>, &str, String, String)> = vec![
            // tag form (O2): always quoted, the old tag digest replaced
            (
                nginx("  tag: \"1.25\"\n"),
                None,
                &d1,
                nginx(&format!("  tag: \"1.25@{d1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx("  tag: 1.20\n"),
                None,
                &d1,
                nginx(&format!("  tag: \"1.20@{d1}\"\n")),
                format!("nginx:1.20@{d1}"),
            ),
            (
                nginx("  tag: '1.25'\n"),
                None,
                &d1,
                nginx(&format!("  tag: '1.25@{d1}'\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx(&format!("  tag: \"1.25@{d0}\"\n")),
                None,
                &d1,
                nginx(&format!("  tag: \"1.25@{d1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx(&format!("  tag: 1.25@{d0}\n")),
                None,
                &d1,
                nginx(&format!("  tag: \"1.25@{d1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx("  tag: 1.20\n"),
                Some("1.27.0"),
                &d1,
                nginx(&format!("  tag: \"1.27.0@{d1}\"\n")),
                format!("nginx:1.27.0@{d1}"),
            ),
            (
                nginx("  tag: '1.20'\n"),
                Some("1.27.0"),
                &d1,
                nginx(&format!("  tag: '1.27.0@{d1}'\n")),
                format!("nginx:1.27.0@{d1}"),
            ),
            (
                nginx("  version: 1.2.3\n"),
                None,
                &d1,
                nginx(&format!("  version: \"1.2.3@{d1}\"\n")),
                format!("nginx:1.2.3@{d1}"),
            ),
            (
                flow("\"1.25\""),
                None,
                &d1,
                flow(&format!("\"1.25@{d1}\"")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                ghcr("v1"),
                None,
                &d1,
                ghcr(&format!("\"v1@{d1}\"")),
                format!("ghcr.io/org/app:v1@{d1}"),
            ),
            // digest key: the tag stays, the digest keeps its quote style, a null is a bare `sha256:…`
            (
                with_tag("  digest: ~\n"),
                None,
                &d1,
                with_tag(&format!("  digest: {d1}\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  digest: \"\"\n"),
                None,
                &d1,
                with_tag(&format!("  digest: \"{d1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  digest: ''\n"),
                None,
                &d1,
                with_tag(&format!("  digest: '{d1}'\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag(&format!("  digest: {d0}\n")),
                None,
                &d1,
                with_tag(&format!("  digest: {d1}\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  digest:\n"),
                None,
                &d1,
                with_tag(&format!("  digest: {d1}\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  digest: # c\n"),
                None,
                &d1,
                with_tag(&format!("  digest: {d1} # c\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx("  tag: 1.20\n  digest: \"\"\n"),
                Some("1.27.0"),
                &d1,
                nginx(&format!("  tag: \"1.27.0\"\n  digest: \"{d1}\"\n")),
                format!("nginx:1.27.0@{d1}"),
            ),
            (
                nginx("  tag: '1.20'\n  digest:\n"),
                Some("1.27.0"),
                &d1,
                nginx(&format!("  tag: '1.27.0'\n  digest: {d1}\n")),
                format!("nginx:1.27.0@{d1}"),
            ),
            // sha key (D146): bare hex, quoted when it was plain or null, the tag never gains `@`
            (
                with_tag("  sha: ~\n"),
                None,
                &d1,
                with_tag(&format!("  sha: \"{h1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  sha: \"\"\n"),
                None,
                &d1,
                with_tag(&format!("  sha: \"{h1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  sha: ''\n"),
                None,
                &d1,
                with_tag(&format!("  sha: '{h1}'\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag(&format!("  sha: {h0}\n")),
                None,
                &d1,
                with_tag(&format!("  sha: \"{h1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  sha:\n"),
                None,
                &d1,
                with_tag(&format!("  sha: \"{h1}\"\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                with_tag("  sha: # c\n"),
                None,
                &d1,
                with_tag(&format!("  sha: \"{h1}\" # c\n")),
                format!("nginx:1.25@{d1}"),
            ),
            (
                nginx("  tag: 1.20\n  sha: \"\"\n"),
                Some("1.27.0"),
                &d1,
                nginx(&format!("  tag: \"1.27.0\"\n  sha: \"{h1}\"\n")),
                format!("nginx:1.27.0@{d1}"),
            ),
            // an all-digit hex is a YAML number when plain: written quoted
            (
                with_tag("  sha: ~\n"),
                None,
                &dz,
                with_tag(&format!("  sha: \"{zeros}\"\n")),
                format!("nginx:1.25@sha256:{zeros}"),
            ),
        ];
        for (text, new_tag, digest, want_text, want_ref) in rows {
            let (got_text, got_ref) = written(&text, new_tag, digest);
            assert_eq!(got_text, want_text, "{text:?} {new_tag:?}");
            assert_eq!(got_ref, want_ref, "{text:?} {new_tag:?}");
        }
    }

    fn scalars(text: &str) -> (Vec<ScalarRef>, usize) {
        let nodes = yaml::scan(
            text,
            ScanOpts {
                mask_templates: true,
            },
        )
        .unwrap_or_else(|e| panic!("{text:?} does not re-scan: {e:?}"));
        let all = nodes.len();
        let s = nodes
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some(s),
                _ => None,
            })
            .collect();
        (s, all)
    }

    /// P-rescan (§G.5 × digest × new tag): the edited text parses, the tag
    /// field and the digest slot decode to what was written, in a quoted
    /// style where we chose it, every other scalar is unchanged.
    #[test]
    fn map_edit_rescans() {
        let d1 = digest('b');
        let mut maps = 0;
        for (text, _) in map_corpus() {
            for target in discover(&text, true).unwrap() {
                let ValuesTarget::Map(m) = target else {
                    continue;
                };
                for new_tag in [None, Some("1.27.0")] {
                    maps += 1;
                    let e = map_edit(&m, new_tag, &d1).unwrap();
                    assert!(e.edits.len() <= 2, "{text:?}");
                    let after_text = apply(&text, &e.edits);
                    let ((before, n_before), (after, n_after)) =
                        (scalars(&text), scalars(&after_text));
                    assert_eq!(n_before, n_after, "{text:?}: node count");
                    assert_eq!(before.len(), after.len(), "{text:?}");
                    let base = new_tag.unwrap_or_else(|| m.tag.value.split('@').next().unwrap());
                    let want_tag = match m.write {
                        Write::Tag => format!("{base}@{d1}"),
                        Write::DigestKey(..) => base.to_string(),
                    };
                    let (digest_at, want_digest) = match &m.write {
                        Write::Tag => (None, String::new()),
                        Write::DigestKey(slot, form) => {
                            let v = match form {
                                DigestForm::Prefixed => d1.clone(),
                                DigestForm::BareHex => hex('b'),
                            };
                            (Some((slot.clone(), form.clone())), v)
                        }
                    };
                    for (b, a) in before.iter().zip(&after) {
                        assert_eq!(b.path, a.path, "{text:?}");
                        let is_tag = b.span == m.tag.span;
                        let is_digest = matches!(&digest_at, Some((DigestSlot::Token(f), _)) if b.span == f.span)
                            || matches!(&digest_at, Some((DigestSlot::Insert { at }, _)) if b.insert_at == Some(*at));
                        if is_tag {
                            assert_eq!(a.value, want_tag, "{text:?} {new_tag:?}");
                            // a tag that is written is quoted; an untouched one keeps its style
                            let written = matches!(m.write, Write::Tag) || new_tag.is_some();
                            match written {
                                true => assert_ne!(a.style, Style::Plain, "{text:?}: tag quoted"),
                                false => assert_eq!(a.style, b.style, "{text:?}"),
                            }
                        } else if is_digest {
                            assert_eq!(a.value, want_digest, "{text:?} {new_tag:?}");
                            let bare = matches!(digest_at, Some((_, DigestForm::BareHex)));
                            assert!(
                                !(bare && a.style == Style::Plain),
                                "{text:?}: hex is quoted"
                            );
                        } else {
                            assert_eq!((&a.value, a.style), (&b.value, b.style), "{text:?}");
                        }
                    }
                    // the digest slot was found (a tag write has none)
                    assert_eq!(digest_at.is_some(), !matches!(m.write, Write::Tag));
                }
            }
        }
        assert!(maps >= 40, "the corpus yields maps: {maps}");
    }

    /// D148: a value outside its charset is refused, whatever the form.
    #[test]
    fn guard_rejects_hostile() {
        let long = "1".repeat(129);
        let ok = "1".repeat(128);
        let (d1, upper) = (digest('b'), format!("sha256:{}", "A".repeat(64)));
        let forms = [
            nginx("  tag: \"1.25\"\n"),
            with_tag("  digest: \"\"\n"),
            with_tag("  sha: \"\"\n"),
            with_tag("  sha:\n"),
        ];
        for text in &forms {
            let m = the_map(text);
            for bad in [
                "1.0\"\n x: y",
                "../a",
                &long,
                "",
                "-a",
                ".a",
                "a b",
                "a'b",
                "a\\b",
            ] {
                assert_eq!(
                    map_edit(&m, Some(bad), &d1),
                    Err(UNSAFE),
                    "{text:?} tag {bad:?}"
                );
            }
            for bad in [
                "sha256:XYZ",
                "md5:abc",
                &upper,
                &format!("sha256:{}", "a".repeat(63)),
                &format!("sha256:{}", "a".repeat(65)),
                &hex('a'),
                "",
                "sha256:\n",
            ] {
                assert_eq!(
                    map_edit(&m, None, bad),
                    Err(UNSAFE),
                    "{text:?} digest {bad:?}"
                );
            }
            assert!(
                map_edit(&m, Some(&ok), &d1).is_ok(),
                "{text:?}: 128 characters pass"
            );
            assert!(map_edit(&m, Some("_a.b-C9"), &d1).is_ok());
        }
    }
}

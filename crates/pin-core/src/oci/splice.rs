//! Byte-exact replacement tokens for image references: digest pin
//! (`splice_value`) and tag bump + pin (`splice_update`). Pure, no network.

use crate::oci::image_ref::ImageRef;

/// The error of a double-quoted token with a `\` escape (T20 review M3).
const ESCAPED: &str = "internal: escaped characters in the token";
/// The error of a digest reference whose token has no `@`.
const NO_SEPARATOR: &str = "internal: no digest separator in the token";

/// A double-quoted token with a `\` escape: its bytes are not its value,
/// so a splice of the bytes would not edit the decoded reference
/// (`\u0040` hides an `@`, `\x3a` a `:`). Such a token is never edited.
pub fn has_escape(token: &str) -> bool {
    matches!(quote_of(token), Some('"')) && token.contains('\\')
}

/// The quote around `token`, if any.
fn quote_of(token: &str) -> Option<char> {
    let b = token.as_bytes();
    (b.len() >= 2 && matches!(b[0], b'"' | b'\'') && b[b.len() - 1] == b[0]).then_some(b[0] as char)
}

/// The quote of `old_token` and the text inside it. `Err`: the token
/// [`has_escape`].
fn unquote(old_token: &str) -> Result<(Option<char>, &str), &'static str> {
    if has_escape(old_token) {
        return Err(ESCAPED);
    }
    let quote = quote_of(old_token);
    let inner = match quote {
        Some(_) => &old_token[1..old_token.len() - 1],
        None => old_token,
    };
    Ok((quote, inner))
}

/// Build the replacement token for a discovered reference.
///
/// `old_token` is the token as written (quotes optional). If it already
/// ends with `@sha256:<64hex>` (i.e. `ref_.digest` is `Some`), the digest
/// part is replaced; otherwise `@<digest>` is appended to the
/// quote-stripped value and re-quoted with the original style.
///
/// `Err` (an `internal: …` text, never a panic): the token [`has_escape`],
/// or `ref_` has a digest and the token no `@`.
pub fn splice_value(
    old_token: &str,
    ref_: &ImageRef,
    digest: &str,
) -> Result<String, &'static str> {
    let (quote, inner) = unquote(old_token)?;
    let value = if ref_.digest.is_some() {
        let at = inner.rfind('@').ok_or(NO_SEPARATOR)?;
        format!("{}@{}", &inner[..at], digest)
    } else {
        format!("{inner}@{digest}")
    };

    Ok(match quote {
        Some(q) => format!("{q}{value}{q}"),
        None => value,
    })
}

/// Tag bump + pin: `alpine:3.20` → `alpine:3.24@sha256:...`. Quote-preserving
/// like `splice_value`. Callers guarantee: ref has a tag and no digest.
/// `Err`: the token [`has_escape`].
pub fn splice_update(old_token: &str, new_tag: &str, digest: &str) -> Result<String, &'static str> {
    let (quote, inner) = unquote(old_token)?;
    // Repo part = everything before the tag's colon (the last `:` after the
    // last `/`); fall back to cutting at the last `/` when the tag is not
    // separated by a colon.
    let repo_part = match (inner.rfind('/'), inner.rfind(':')) {
        (Some(slash), Some(colon)) if colon > slash => &inner[..colon],
        (Some(slash), _) => &inner[..slash],
        (None, Some(colon)) => &inner[..colon],
        (None, None) => inner,
    };
    let value = format!("{repo_part}:{new_tag}@{digest}");
    Ok(match quote {
        Some(q) => format!("{q}{value}{q}"),
        None => value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn splice_appends_digest_bare() {
        let r = ImageRef::parse("alpine:3.20").unwrap();
        assert_eq!(
            splice_value("alpine:3.20", &r, DIGEST),
            Ok(format!("alpine:3.20@{DIGEST}"))
        );
    }

    #[test]
    fn splice_appends_digest_tagless() {
        let r = ImageRef::parse("alpine").unwrap();
        assert_eq!(
            splice_value("alpine", &r, DIGEST),
            Ok(format!("alpine@{DIGEST}"))
        );
    }

    #[test]
    fn splice_preserves_quotes() {
        let r = ImageRef::parse("node:20").unwrap();
        assert_eq!(
            splice_value("\"node:20\"", &r, DIGEST),
            Ok(format!("\"node:20@{DIGEST}\""))
        );
    }

    #[test]
    fn splice_replaces_existing_digest() {
        let old = format!("alpine:3.20@{DIGEST}");
        let r = ImageRef::parse(&old).unwrap();
        let other = "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
        assert_eq!(
            splice_value(&old, &r, other),
            Ok(format!("alpine:3.20@{other}"))
        );
    }

    #[test]
    fn splice_update_bumps_and_pins_bare() {
        assert_eq!(
            splice_update("alpine:3.20", "3.24", DIGEST),
            Ok(format!("alpine:3.24@{DIGEST}"))
        );
    }

    #[test]
    fn splice_update_preserves_quotes() {
        assert_eq!(
            splice_update("\"node:20\"", "22", DIGEST),
            Ok(format!("\"node:22@{DIGEST}\""))
        );
    }

    /// T20 review M3: an escaped double-quoted token is an error, never a
    /// panic (`\u0040` hides the `@`) or a corrupt write (`\x3a` hides the
    /// tag's `:`).
    #[test]
    fn escaped_tokens_are_errors() {
        let r = ImageRef::parse(&format!("nginx:1.25@{DIGEST}")).unwrap();
        let token = format!("\"nginx:1.25\\u0040{DIGEST}\"");
        assert_eq!(splice_value(&token, &r, DIGEST), Err(ESCAPED));
        assert_eq!(
            splice_update("\"nginx\\x3a1.25\"", "1.27", DIGEST),
            Err(ESCAPED)
        );
        // a digest reference without `@` in the token
        assert_eq!(splice_value("nginx:1.25", &r, DIGEST), Err(NO_SEPARATOR));
    }

    #[test]
    fn splice_update_keeps_repo_path() {
        assert_eq!(
            splice_update("library/alpine:3.20", "3.24", DIGEST),
            Ok(format!("library/alpine:3.24@{DIGEST}"))
        );
    }
}

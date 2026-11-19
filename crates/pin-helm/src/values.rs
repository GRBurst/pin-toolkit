//! Helm values files: the targets of the `values-image` kind (spec §4 H2/H3).
//! Pure: text in, targets out (no network, no files).

use std::ops::Range;

use pin_core::yaml::Style;

/// The keys of an image map this plugin reads (D137, D146).
pub const FIELDS: [&str; 7] = [
    "registry",
    "repository",
    "tag",
    "version",
    "digest",
    "sha",
    "imageDigest",
];

/// One scalar field of an image map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub line: usize,
    pub span: Range<usize>,
    pub value: String,
    pub style: Style,
    /// `ScalarRef::anchor` (a written field whose anchor has an alias is
    /// `skipped (anchored value)`, D152).
    pub anchor: Option<usize>,
}

/// Where a digest key's value goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DigestSlot {
    /// A digest token with a non-empty span (`""`, `~`, `null`,
    /// `sha256:…`, 64 hex).
    Token(Field),
    /// Block `digest:`/`sha:` null: insert at `at` (`ScalarRef::insert_at`).
    Insert { at: usize },
}

/// How a digest key spells the digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DigestForm {
    /// `digest:` — the value is `sha256:<hex>`.
    Prefixed,
    /// `sha:` — the value is the bare 64 hex; the chart renders
    /// `@sha256:{{ .sha }}` (D146).
    BareHex,
}

/// What a pin writes into an image map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// `tag: "1.2.3@sha256:…"` (O2).
    Tag,
    /// The digest key is filled; the tag stays.
    DigestKey(DigestSlot, DigestForm),
}

/// A recognised image map (H3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageMap {
    /// The repository line (the row anchor, D144).
    pub line: usize,
    /// Non-empty value only.
    pub registry: Option<String>,
    pub repository: String,
    /// The `tag` (or `version`) scalar.
    pub tag: Field,
    /// `compose(..)` as written; a 64-hex `sha` as `@sha256:<hex>`.
    pub reference: String,
    pub write: Write,
}

/// One thing the scan found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuesTarget {
    /// H2: the value token `text[start..end]` (quotes included).
    Inline {
        line: usize,
        start: usize,
        end: usize,
        value: String,
    },
    /// H3.
    Map(ImageMap),
    /// Reported `skipped (<reason>)`, never resolved (D154). `reference` is
    /// the decoded value cut at the first line break (H2) or the map parts
    /// present (H3); `old` is the token as written (H2) or `reference` (H3).
    Skip {
        line: usize,
        start: usize,
        reference: String,
        old: String,
        reason: &'static str,
    },
}

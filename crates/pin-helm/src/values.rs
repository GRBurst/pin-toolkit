//! Helm values files: the targets of the `values-image` kind (spec §4 H2/H3).
//! Pure: text in, targets out (no network, no files).

use std::collections::HashMap;
use std::ops::Range;

use pin_core::oci::ImageRef;
use pin_core::plugin::ScanError;
use pin_core::yaml::{self, Node, PathSeg, ScalarRef, ScanOpts, Style};

/// The row reason of an image without a tag (D136, D145): the chart may
/// supply it (`.Chart.AppVersion`, a sibling `tag`).
const NO_TAG: &str = "no tag; the chart may supply it";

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

/// Whether `k` names an image: ends in `image`, ASCII case-insensitively,
/// compared on bytes (a multi-byte key never panics, D136).
pub fn is_image_key(k: &str) -> bool {
    let b = k.as_bytes();
    b.len() >= 5 && b[b.len() - 5..].eq_ignore_ascii_case(b"image")
}

/// Every image of a values file, sorted by (line, start). `Err`: the file
/// does not parse (§6.9).
pub fn discover(text: &str, _tag_digest: bool) -> Result<Vec<ValuesTarget>, ScanError> {
    let nodes = yaml::scan(
        text,
        ScanOpts {
            mask_templates: true,
        },
    )?;
    let parents = Parents::of(&nodes);
    let mut found: Vec<(usize, ValuesTarget)> = Vec::new();
    for node in &nodes {
        if let Node::Scalar(s) = node
            && let Some(PathSeg::Key(k)) = s.path.last()
            && is_image_key(k)
            && let Some(t) = string_target(text, s, &parents)
        {
            let start = match &t {
                ValuesTarget::Inline { start, .. } | ValuesTarget::Skip { start, .. } => *start,
                ValuesTarget::Map(_) => s.span.start,
            };
            found.push((start, t));
        }
    }
    found.sort_by_key(|(start, t)| (line_of(t), *start));
    Ok(found.into_iter().map(|(_, t)| t).collect())
}

fn line_of(t: &ValuesTarget) -> usize {
    match t {
        ValuesTarget::Inline { line, .. } | ValuesTarget::Skip { line, .. } => *line,
        ValuesTarget::Map(m) => m.line,
    }
}

/// What the siblings of a mapping tell (D153): per mapping id, a
/// `tag`/`version`/`digest`/`sha`/`imageDigest` key and a non-empty
/// `repository`.
#[derive(Default)]
struct Parents(HashMap<usize, (bool, bool)>);

impl Parents {
    fn of(nodes: &[Node]) -> Self {
        let mut map: HashMap<usize, (bool, bool)> = HashMap::new();
        for n in nodes {
            let (path, parent, repository) = match n {
                Node::Scalar(s) => (&s.path, s.parent, !is_null(s)),
                Node::Alias { path, parent, .. } | Node::Tagged { path, parent, .. } => {
                    (path, *parent, true)
                }
            };
            let Some(PathSeg::Key(k)) = path.last() else {
                continue;
            };
            let e = map.entry(parent).or_default();
            match k.as_str() {
                "tag" | "version" | "digest" | "sha" | "imageDigest" => e.0 = true,
                "repository" => e.1 |= repository,
                _ => {}
            }
        }
        Self(map)
    }

    /// An image map's other fields without a `repository`: the image key
    /// lives in a map whose registry/repository is elsewhere (D153).
    fn lacks_repository(&self, parent: usize) -> bool {
        self.0
            .get(&parent)
            .is_some_and(|&(fields, repo)| fields && !repo)
    }
}

/// A null scalar: an empty value, or `~`/`null` written plain (D145). A
/// masked-empty value is a template, not a null.
fn is_null(s: &ScalarRef) -> bool {
    !s.templated
        && (s.value.is_empty()
            || (s.style == Style::Plain
                && matches!(s.value.as_str(), "~" | "null" | "Null" | "NULL")))
}

/// The text up to the first line break.
fn first_line(s: &str) -> &str {
    &s[..s.find(['\r', '\n']).unwrap_or(s.len())]
}

/// The H2 target of an image-key scalar (§F.7 order), `None` for a null.
fn string_target(text: &str, s: &ScalarRef, parents: &Parents) -> Option<ValuesTarget> {
    let skip = |start: usize, reference: &str, old: &str, reason: &'static str| {
        Some(ValuesTarget::Skip {
            line: s.line,
            start,
            reference: first_line(reference).into(),
            old: first_line(old).into(),
            reason,
        })
    };
    let token = &text[s.span.clone()];
    if s.templated {
        let (start, written) = template_text(text, s);
        let reference = match s.style {
            Style::Single | Style::Double => &written[1..written.len().saturating_sub(1)],
            _ => written,
        };
        return skip(start, reference, written, "templated");
    }
    if is_null(s) {
        return None;
    }
    let reason = if s.style == Style::Block {
        "block scalar"
    } else if token.contains('\n') {
        "multi-line scalar"
    } else if parents.lacks_repository(s.parent) {
        "image map without repository key"
    } else {
        match ImageRef::parse(&s.value) {
            Err(_) => "unparseable reference",
            Ok(r) if r.tag.as_deref().is_none_or(str::is_empty) => NO_TAG,
            Ok(_) => {
                return Some(ValuesTarget::Inline {
                    line: s.line,
                    start: s.span.start,
                    end: s.span.end,
                    value: s.value.clone(),
                });
            }
        }
    };
    skip(s.span.start, &s.value, token, reason)
}

/// The template text of a templated value as written (D154) and where it
/// starts: the token; a plain token (or a masked-empty value, which starts
/// after the `:`) grows over the `{{…}}` ranges that touch it across blanks
/// on its line — the parser saw those bytes as blanks.
fn template_text<'a>(text: &'a str, s: &ScalarRef) -> (usize, &'a str) {
    let blank = |c: char| matches!(c, ' ' | '\t');
    let (mut a, mut b) = (s.span.start, s.span.end);
    if s.span.is_empty() {
        a += 1;
        a += text[a..].len() - text[a..].trim_start_matches(blank).len();
        b = a;
    }
    if s.style == Style::Plain {
        let line_start = text[..a].rfind('\n').map_or(0, |i| i + 1);
        while let head = text[line_start..a].trim_end_matches(blank)
            && head.ends_with("}}")
            && let Some(open) = head.rfind("{{")
        {
            a = line_start + open;
        }
        while let rest = text[b..].trim_start_matches(blank)
            && rest.starts_with("{{")
            && let Some(close) = rest.find("}}")
        {
            b = text.len() - rest.len() + close + 2;
        }
    }
    (a, &text[a..b])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_TAG: &str = "no tag; the chart may supply it";

    fn hex(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    /// The position of `needle` in `text`.
    fn at(text: &str, needle: &str) -> usize {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} not in {text:?}"))
    }

    fn line_of(text: &str, start: usize) -> usize {
        text[..start].matches('\n').count()
    }

    /// The H2 target whose token is `token` (the first one in `text`).
    fn inline(text: &str, token: &str, value: &str) -> ValuesTarget {
        let start = at(text, token);
        ValuesTarget::Inline {
            line: line_of(text, start),
            start,
            end: start + token.len(),
            value: value.to_string(),
        }
    }

    /// A skipped row anchored at `anchor` (the first occurrence in `text`).
    fn skip(
        text: &str,
        anchor: &str,
        reference: &str,
        old: &str,
        reason: &'static str,
    ) -> ValuesTarget {
        let start = at(text, anchor);
        ValuesTarget::Skip {
            line: line_of(text, start),
            start,
            reference: reference.to_string(),
            old: old.to_string(),
            reason,
        }
    }

    fn found(text: &str) -> Vec<ValuesTarget> {
        discover(text, true).unwrap_or_else(|e| panic!("{text:?}: {e:?}"))
    }

    /// §D rows S1–S21 / §G.3: input → targets.
    #[test]
    fn string_table() {
        let (d1, d2) = (
            format!("sha256:{}", hex('a')),
            format!("sha256:{}", hex('b')),
        );
        let s4 = format!("image: nginx:1.25@{d1}\n");
        let s5 = format!("image: nginx:1.25@{d2}\n");
        let s8 = format!("image: nginx@{d1}\n");
        let ingress = "controller:\n  image:\n    image: ingress-nginx/controller\n    tag: \"v1.15.1\"\n    digest: sha256:abc\n";
        let backend = "defaultBackend:\n  image:\n    image: x/y\n    tag: \"1\"\n";
        let sha_only = "{image: x/y, sha: \"\"}\n";
        let s2 = "image: \"nginx:1.25\"\n";
        let s3 = "sidecarImage: 'ghcr.io/o/a:v1'\n";
        let s9 = "image: \"{{ .Values.r }}/nginx:1.25\"\n";
        let s10 = "image: {{ .Values.image }}\n";
        let s11 = "image: |\n  nginx:1.25\n";
        let s12 = "image: \"nginx:\n  1.25\"\n";
        let s16 = "IMAGE: nginx:1.25\nl:\n  - image: nginx:1.25\nf: {image: nginx:1.25}\n";
        let s16_second = at(s16, "- image: ") + "- image: ".len();
        let s16_third = at(s16, "{image: ") + "{image: ".len();
        let s17 = "image: a:1\n---\nimage: b:2\n";
        let nothing = [
            "image: \"\"\n",
            "image:\n",
            "image: ~\n",
            "image: null\n",
            "image: Null\n",
            "images: nginx:1.25\nimageName: x\nimagePullPolicy: Always\n",
            "base: &ref nginx:1.25\nimage: *ref\n",
            "image: !custom nginx:1.25\n",
            "image: # {{ x }}\n",
        ];
        for t in nothing {
            assert_eq!(found(t), vec![], "{t:?}");
        }
        let rows: Vec<(&str, Vec<ValuesTarget>)> = vec![
            (
                "image: nginx:1.25\n",
                vec![inline("image: nginx:1.25\n", "nginx:1.25", "nginx:1.25")],
            ),
            (s2, vec![inline(s2, "\"nginx:1.25\"", "nginx:1.25")]),
            (s3, vec![inline(s3, "'ghcr.io/o/a:v1'", "ghcr.io/o/a:v1")]),
            (
                &s4,
                vec![inline(
                    &s4,
                    &format!("nginx:1.25@{d1}"),
                    &format!("nginx:1.25@{d1}"),
                )],
            ),
            (
                &s5,
                vec![inline(
                    &s5,
                    &format!("nginx:1.25@{d2}"),
                    &format!("nginx:1.25@{d2}"),
                )],
            ),
            (
                "image: nginx\n",
                vec![skip("image: nginx\n", "nginx", "nginx", "nginx", NO_TAG)],
            ),
            (
                "image: \"nginx\"\n",
                vec![skip(
                    "image: \"nginx\"\n",
                    "\"nginx\"",
                    "nginx",
                    "\"nginx\"",
                    NO_TAG,
                )],
            ),
            (
                &s8,
                vec![skip(
                    &s8,
                    "nginx@",
                    &format!("nginx@{d1}"),
                    &format!("nginx@{d1}"),
                    NO_TAG,
                )],
            ),
            (
                s9,
                vec![skip(
                    s9,
                    "\"{{",
                    "{{ .Values.r }}/nginx:1.25",
                    "\"{{ .Values.r }}/nginx:1.25\"",
                    "templated",
                )],
            ),
            (
                s10,
                vec![skip(
                    s10,
                    "{{",
                    "{{ .Values.image }}",
                    "{{ .Values.image }}",
                    "templated",
                )],
            ),
            (
                "image: {{ .Values.r }}/nginx:1.25 # c\n",
                vec![skip(
                    "image: {{ .Values.r }}/nginx:1.25 # c\n",
                    "{{",
                    "{{ .Values.r }}/nginx:1.25",
                    "{{ .Values.r }}/nginx:1.25",
                    "templated",
                )],
            ),
            (
                s11,
                vec![skip(
                    s11,
                    "nginx",
                    "nginx:1.25",
                    "nginx:1.25",
                    "block scalar",
                )],
            ),
            (
                s12,
                vec![skip(
                    s12,
                    "\"nginx:",
                    "nginx: 1.25",
                    "\"nginx:",
                    "multi-line scalar",
                )],
            ),
            (
                "image: \"Not A Ref\"\n",
                vec![skip(
                    "image: \"Not A Ref\"\n",
                    "\"Not",
                    "Not A Ref",
                    "\"Not A Ref\"",
                    "unparseable reference",
                )],
            ),
            (
                "image: \"nginx:\"\n",
                vec![skip(
                    "image: \"nginx:\"\n",
                    "\"nginx",
                    "nginx:",
                    "\"nginx:\"",
                    NO_TAG,
                )],
            ),
            (
                s16,
                vec![
                    inline(s16, "nginx:1.25", "nginx:1.25"),
                    ValuesTarget::Inline {
                        line: 2,
                        start: s16_second,
                        end: s16_second + 10,
                        value: "nginx:1.25".into(),
                    },
                    ValuesTarget::Inline {
                        line: 3,
                        start: s16_third,
                        end: s16_third + 10,
                        value: "nginx:1.25".into(),
                    },
                ],
            ),
            (
                s17,
                vec![inline(s17, "a:1", "a:1"), inline(s17, "b:2", "b:2")],
            ),
            (
                "image: nginx:1.25 # c\n",
                vec![inline(
                    "image: nginx:1.25 # c\n",
                    "nginx:1.25",
                    "nginx:1.25",
                )],
            ),
            (
                "image: nginx:1.25\r\nb: 1\r\n",
                vec![inline("image: nginx:1.25\r\n", "nginx:1.25", "nginx:1.25")],
            ),
            (
                "image: &a nginx:1.25\n",
                vec![inline("image: &a nginx:1.25\n", "nginx:1.25", "nginx:1.25")],
            ),
            (
                ingress,
                vec![skip(
                    ingress,
                    "ingress-nginx/controller",
                    "ingress-nginx/controller",
                    "ingress-nginx/controller",
                    "image map without repository key",
                )],
            ),
            (
                backend,
                vec![skip(
                    backend,
                    "x/y",
                    "x/y",
                    "x/y",
                    "image map without repository key",
                )],
            ),
            (
                sha_only,
                vec![skip(
                    sha_only,
                    "x/y",
                    "x/y",
                    "x/y",
                    "image map without repository key",
                )],
            ),
            (
                "{image: nginx:1.25, pullPolicy: Always}\n",
                vec![inline(
                    "{image: nginx:1.25, pullPolicy: Always}\n",
                    "nginx:1.25",
                    "nginx:1.25",
                )],
            ),
        ];
        for (text, want) in rows {
            assert_eq!(found(text), want, "{text:?}");
        }
    }

    /// D136: the suffix `image`, ASCII case-insensitive, on bytes.
    #[test]
    fn is_image_key_table() {
        for yes in [
            "image",
            "Image",
            "IMAGE",
            "sidecarImage",
            "baseimage",
            "äimage",
        ] {
            assert!(is_image_key(yes), "{yes} is an image key");
        }
        for no in [
            "images",
            "imageName",
            "imagePullPolicy",
            "img",
            "ïmage",
            "",
            "ääää",
            "mage",
        ] {
            assert!(!is_image_key(no), "{no} is no image key");
        }
    }

    /// §6.9: a file that does not parse yields no partial targets.
    #[test]
    fn parse_error_is_scan_error() {
        let e = discover("a: [\n", true).unwrap_err();
        assert!(e.line.is_some(), "{e:?}");
    }

    /// G.4: a fixed-seed generator of documents with image strings at random
    /// depths; the expected targets come from the generator, not from
    /// `discover`.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % n
        }
    }

    enum Tree {
        Leaf(String),
        Map(Vec<(&'static str, Tree)>, bool),
        Seq(Vec<Tree>, bool),
    }

    const IMAGE_KEYS: [&str; 5] = ["image", "Image", "sidecarImage", "initImage", "baseimage"];
    const NOISE_KEYS: [&str; 4] = ["images", "imageName", "foo", "imagePullPolicy"];

    fn pool(rng: &mut Rng) -> String {
        match rng.below(4) {
            0 => "nginx:1.25".to_string(),
            1 => "\"ghcr.io/o/a:v1\"".to_string(),
            2 => "'quay.io/x/y:2'".to_string(),
            _ => format!("nginx:1.25@sha256:{}", hex('c')),
        }
    }

    fn generate(rng: &mut Rng, depth: usize, flow: bool) -> Tree {
        let n = 1 + rng.below(3);
        let entries = (0..n)
            .map(|_| {
                let key = if rng.below(2) == 0 {
                    IMAGE_KEYS[rng.below(IMAGE_KEYS.len())]
                } else {
                    NOISE_KEYS[rng.below(NOISE_KEYS.len())]
                };
                let value = match (depth > 0 && rng.below(2) == 0, rng.below(3)) {
                    (false, _) => Tree::Leaf(pool(rng)),
                    (true, 0) => {
                        Tree::Seq(sequence(rng, depth - 1, flow), flow || rng.below(3) == 0)
                    }
                    (true, _) => {
                        let flow = flow || rng.below(3) == 0;
                        Tree::Map(entries_of(rng, depth - 1, flow), flow)
                    }
                };
                (key, value)
            })
            .collect();
        Tree::Map(entries, flow)
    }

    fn entries_of(rng: &mut Rng, depth: usize, flow: bool) -> Vec<(&'static str, Tree)> {
        match generate(rng, depth, flow) {
            Tree::Map(e, _) => e,
            _ => unreachable!("generate builds a map"),
        }
    }

    fn sequence(rng: &mut Rng, depth: usize, flow: bool) -> Vec<Tree> {
        (0..1 + rng.below(3))
            .map(|_| {
                if depth > 0 && rng.below(2) == 0 {
                    let flow = flow || rng.below(3) == 0;
                    Tree::Map(entries_of(rng, depth - 1, flow), flow)
                } else {
                    Tree::Leaf(pool(rng))
                }
            })
            .collect()
    }

    /// The text and the expected `(start, end, value)` of every image string.
    #[derive(Default)]
    struct Out {
        text: String,
        expected: Vec<(usize, usize, String)>,
    }

    fn unquote(token: &str) -> &str {
        match token.as_bytes()[0] {
            b'"' | b'\'' => &token[1..token.len() - 1],
            _ => token,
        }
    }

    impl Out {
        fn leaf(&mut self, token: &str, target: bool) {
            let start = self.text.len();
            self.text.push_str(token);
            if target {
                self.expected
                    .push((start, self.text.len(), unquote(token).to_string()));
            }
        }

        fn flow(&mut self, t: &Tree, target: bool) {
            match t {
                Tree::Leaf(tok) => self.leaf(tok, target),
                Tree::Map(es, _) => {
                    self.text.push('{');
                    for (i, (k, v)) in es.iter().enumerate() {
                        if i > 0 {
                            self.text.push_str(", ");
                        }
                        self.text.push_str(&format!("{k}: "));
                        self.flow(v, IMAGE_KEYS.contains(k));
                    }
                    self.text.push('}');
                }
                Tree::Seq(items, _) => {
                    self.text.push('[');
                    for (i, v) in items.iter().enumerate() {
                        if i > 0 {
                            self.text.push_str(", ");
                        }
                        self.flow(v, false);
                    }
                    self.text.push(']');
                }
            }
        }

        /// A block collection at `indent`; `inline_first`: the first line's
        /// indentation is already written (`- ` of a sequence item).
        fn block(&mut self, t: &Tree, indent: usize, inline_first: bool) {
            let pad = " ".repeat(indent);
            match t {
                Tree::Leaf(_) => unreachable!("a document root is a collection"),
                Tree::Map(es, _) => {
                    for (i, (k, v)) in es.iter().enumerate() {
                        if !(i == 0 && inline_first) {
                            self.text.push_str(&pad);
                        }
                        self.text.push_str(&format!("{k}:"));
                        self.value(v, indent, IMAGE_KEYS.contains(k));
                    }
                }
                Tree::Seq(items, _) => {
                    for v in items {
                        self.text.push_str(&format!("{pad}- "));
                        match v {
                            Tree::Leaf(tok) => {
                                self.leaf(tok, false);
                                self.text.push('\n');
                            }
                            Tree::Map(_, true) => {
                                self.flow(v, false);
                                self.text.push('\n');
                            }
                            _ => self.block(v, indent + 2, true),
                        }
                    }
                }
            }
        }

        /// The value after `key:` of a block mapping at `indent`.
        fn value(&mut self, v: &Tree, indent: usize, target: bool) {
            match v {
                Tree::Leaf(tok) => {
                    self.text.push(' ');
                    self.leaf(tok, target);
                    self.text.push('\n');
                }
                Tree::Map(_, true) | Tree::Seq(_, true) => {
                    self.text.push(' ');
                    self.flow(v, false);
                    self.text.push('\n');
                }
                _ => {
                    self.text.push('\n');
                    self.block(v, indent + 2, false);
                }
            }
        }
    }

    fn document_set(rng: &mut Rng) -> Out {
        let mut out = Out::default();
        for d in 0..1 + rng.below(3) {
            if d > 0 {
                out.text.push_str("---\n");
            }
            let depth = rng.below(4);
            let flow_root = rng.below(4) == 0;
            let tree = generate(rng, depth, flow_root);
            if flow_root {
                out.flow(&tree, false);
                out.text.push('\n');
            } else {
                out.block(&tree, 0, false);
            }
        }
        out
    }

    /// P-discovery (T8): N generated image strings → exactly N targets, in
    /// order, each token as generated.
    #[test]
    fn strings_found_at_any_depth() {
        let mut rng = Rng(0x5eed);
        let mut with_targets = 0;
        for case in 0..300 {
            let out = document_set(&mut rng);
            let got = found(&out.text);
            let want: Vec<_> = out
                .expected
                .iter()
                .map(|(start, end, value)| ValuesTarget::Inline {
                    line: line_of(&out.text, *start),
                    start: *start,
                    end: *end,
                    value: value.clone(),
                })
                .collect();
            assert_eq!(got, want, "case {case}:\n{}", out.text);
            with_targets += usize::from(!want.is_empty());
        }
        assert!(
            with_targets > 100,
            "the generator reaches targets: {with_targets}"
        );
    }
}

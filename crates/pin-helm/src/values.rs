//! Helm values files: the targets of the `values-image` kind (spec §4 H2/H3).
//! Pure: text in, targets out (no network, no files).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use pin_core::oci::ImageRef;
use pin_core::plugin::ScanError;
use pin_core::text::LineIndex;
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

/// `[registry/]repository:tag[@digest]` (§F.8). The tag may already carry
/// `@sha256:…`; an empty registry is none.
pub fn compose(
    registry: Option<&str>,
    repository: &str,
    tag: &str,
    digest: Option<&str>,
) -> String {
    compose_partial(registry, Some(repository), Some(tag), digest)
}

/// The reference of a skipped map (D154): the parts present,
/// `[registry/]repository[:tag][@digest]`.
pub fn compose_partial(
    registry: Option<&str>,
    repository: Option<&str>,
    tag: Option<&str>,
    digest: Option<&str>,
) -> String {
    let mut s = match (registry.filter(|r| !r.is_empty()), repository) {
        (Some(r), Some(repo)) => format!("{r}/{repo}"),
        (Some(r), None) => r.to_string(),
        (None, repo) => repo.unwrap_or_default().to_string(),
    };
    for (sep, part) in [(':', tag), ('@', digest)] {
        if let Some(p) = part {
            s.push(sep);
            s.push_str(p);
        }
    }
    s
}

/// Whether `k` names an image: ends in `image`, ASCII case-insensitively,
/// compared on bytes (a multi-byte key never panics, D136).
pub fn is_image_key(k: &str) -> bool {
    let b = k.as_bytes();
    b.len() >= 5 && b[b.len() - 5..].eq_ignore_ascii_case(b"image")
}

/// Every image of a values file, sorted by (line, start). `Err`: the file
/// does not parse (§6.9).
pub fn discover(text: &str, tag_digest: bool) -> Result<Vec<ValuesTarget>, ScanError> {
    let nodes = yaml::scan(
        text,
        ScanOpts {
            mask_templates: true,
        },
    )?;
    let parents = Parents::of(&nodes);
    let facts = FileFacts {
        anchors: Anchors::of(&nodes),
        duplicates: DuplicateImageKeys::of(&nodes),
        global_registry: sets_global_registry(&nodes),
    };
    let lines = LineIndex::new(text);
    // `(start, target)`: the start byte orders the targets (a line is a
    // monotone function of it)
    let mut found: Vec<(usize, ValuesTarget)> = Vec::new();
    for node in &nodes {
        if let Node::Scalar(s) = node
            && let Some(PathSeg::Key(k)) = s.path.last()
            && is_image_key(k)
            && let Some(t) = string_target(text, s, &parents, &facts.duplicates)
        {
            found.push((target_start(&t), t));
        }
    }
    for g in Group::of(&nodes).values() {
        found.extend(map_target(text, &lines, &facts, g, tag_digest));
    }
    found.sort_by_key(|(start, _)| *start);
    Ok(found.into_iter().map(|(_, t)| t).collect())
}

fn target_start(t: &ValuesTarget) -> usize {
    match t {
        ValuesTarget::Inline { start, .. } | ValuesTarget::Skip { start, .. } => *start,
        ValuesTarget::Map(_) => unreachable!("a map sorts by its repository, see map_target"),
    }
}

/// What the whole file tells about each image map.
struct FileFacts<'a> {
    anchors: Anchors,
    duplicates: DuplicateImageKeys<'a>,
    /// See [`sets_global_registry`].
    global_registry: bool,
}

/// A non-null top-level `global.imageRegistry` in any document (D138, T20
/// review L2): charts built on bitnami-common pull a map without its own
/// `registry` from it, where a virtual repository may serve another image
/// for the Docker Hub name. A templated, alias or tagged value counts.
fn sets_global_registry(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| {
        matches!(path_of(n), [PathSeg::Key(g), PathSeg::Key(r)] if g == "global" && r == "imageRegistry")
            && !matches!(n, Node::Scalar(s) if is_null(s))
    })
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

pub(crate) fn path_of(n: &Node) -> &[PathSeg] {
    match n {
        Node::Scalar(s) => &s.path,
        Node::Alias { path, .. } | Node::Tagged { path, .. } => path,
    }
}

pub(crate) fn parent_of(n: &Node) -> usize {
    match n {
        Node::Scalar(s) => s.parent,
        Node::Alias { parent, .. } | Node::Tagged { parent, .. } => *parent,
    }
}

/// The fields of one image map (the first of each, in [`FIELDS`] order),
/// found under an image key.
struct Group<'a> {
    fields: [Option<&'a Node>; FIELDS.len()],
    /// A field key appears twice (T20 review M2).
    duplicate_field: bool,
}

const REGISTRY: usize = 0;
const REPOSITORY: usize = 1;
const TAG: usize = 2;
const VERSION: usize = 3;
const DIGEST: usize = 4;
const SHA: usize = 5;
const IMAGE_DIGEST: usize = 6;

impl<'a> Group<'a> {
    /// Group the nodes `[.., Key(image key), Key(field)]` by their mapping.
    fn of(nodes: &'a [Node]) -> BTreeMap<usize, Group<'a>> {
        let mut groups: BTreeMap<usize, Group<'a>> = BTreeMap::new();
        for n in nodes {
            let [.., PathSeg::Key(k), PathSeg::Key(f)] = path_of(n) else {
                continue;
            };
            if let (true, Some(i)) = (is_image_key(k), FIELDS.iter().position(|x| x == f)) {
                let g = groups.entry(parent_of(n)).or_insert(Group {
                    fields: [None; FIELDS.len()],
                    duplicate_field: false,
                });
                match g.fields[i] {
                    Some(_) => g.duplicate_field = true,
                    None => g.fields[i] = Some(n),
                }
            }
        }
        groups
    }
}

/// A used field of a map as written: its text for a reference (D154), `None`
/// for a null.
pub(crate) fn part_text(text: &str, n: &Node) -> Option<String> {
    match n {
        // empty: the template is on a later line (`digest:\n  {{ .d }}`)
        Node::Scalar(s) if s.templated => Some(unquoted(template_text(text, s).1, s.style))
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        Node::Scalar(s) => (!is_null(s)).then(|| s.value.clone()),
        Node::Alias { span, .. } => Some(text[span.clone()].to_string()),
        Node::Tagged { tag, .. } => Some(tag.clone()),
    }
    .map(|t| first_line(&t).to_string())
}

/// Where a node is: `(line, start byte)`; a tagged node has no position.
pub(crate) fn position(lines: &LineIndex, n: &Node) -> Option<(usize, usize)> {
    match n {
        Node::Scalar(s) => Some((s.line, s.span.start)),
        Node::Alias { span, .. } => Some((lines.line_of(span.start), span.start)),
        Node::Tagged { .. } => None,
    }
}

/// 64 lowercase hex characters: a bare sha256 (D146).
pub(crate) fn is_hex64(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn field(s: &ScalarRef) -> Field {
    Field {
        line: s.line,
        span: s.span.clone(),
        value: s.value.clone(),
        style: s.style,
        anchor: s.anchor,
    }
}

/// What the whole scan says about aliases and merge keys (D152).
#[derive(Default)]
pub(crate) struct Anchors {
    /// The anchor ids some alias refers to (ids are unique per definition).
    aliased: HashSet<usize>,
    /// The paths (as [`path_hash`]es) of the mappings that have a `<<` key;
    /// a `<<: {…}`/`<<: [*a]` value counts through its path. A collision only
    /// adds a skip.
    merges: HashSet<u64>,
}

/// The hash of the path that `seg` extends from the path hashed `h`: one
/// step per segment, so every prefix of a path is hashed in one pass
/// (T20 review M1: formatting each prefix was quadratic in the depth).
fn path_step(h: u64, seg: &PathSeg) -> u64 {
    let mut s = std::hash::DefaultHasher::new();
    (h, seg).hash(&mut s);
    s.finish()
}

/// The hash of a whole path ([`path_step`] from 0).
fn path_hash(path: &[PathSeg]) -> u64 {
    path.iter().fold(0, path_step)
}

impl Anchors {
    pub(crate) fn of(nodes: &[Node]) -> Self {
        let is_merge = |seg: &PathSeg| matches!(seg, PathSeg::Key(k) if k == "<<");
        let mut a = Self::default();
        // siblings share their parent's path: it is walked once per parent
        let mut parent_hash: HashMap<usize, u64> = HashMap::new();
        for n in nodes {
            if let Node::Alias { id, .. } = n {
                a.aliased.insert(*id);
            }
            let Some((last, prefix)) = path_of(n).split_last() else {
                continue;
            };
            let h = *parent_hash.entry(parent_of(n)).or_insert_with(|| {
                prefix.iter().fold(0, |h, seg| {
                    if is_merge(seg) {
                        a.merges.insert(h);
                    }
                    path_step(h, seg)
                })
            });
            if is_merge(last) {
                a.merges.insert(h);
            }
        }
        a
    }

    pub(crate) fn aliased(&self, anchor: Option<usize>) -> bool {
        anchor.is_some_and(|a| self.aliased.contains(&a))
    }

    /// The map at `path` has a `<<` key.
    pub(crate) fn merges(&self, path: &[PathSeg]) -> bool {
        self.merges.contains(&path_hash(path))
    }
}

/// One value of an image key: a scalar, alias or tagged node (its index),
/// or a collection (its id).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageValue {
    Node(usize),
    Collection(usize),
}

/// The image keys with more than one value in one mapping, as `(document,
/// path of the value)` (T20 review M2: Helm keeps the last value,
/// helm/helm#4107). A collection value is seen through its direct child
/// nodes (an empty one or one of collections only is not seen). An alias or
/// tagged node has no document: the one of the scalar before it counts (a
/// wrong one only adds a skip). A duplicate key above the image key gives
/// the same paths, so it counts too (fail-safe).
struct DuplicateImageKeys<'a>(HashSet<(usize, &'a [PathSeg])>);

impl<'a> DuplicateImageKeys<'a> {
    fn of(nodes: &'a [Node]) -> Self {
        let mut first: HashMap<(usize, &'a [PathSeg]), ImageValue> = HashMap::new();
        let mut duplicates = HashSet::new();
        let mut note = |at: (usize, &'a [PathSeg]), v: ImageValue| {
            if *first.entry(at).or_insert(v) != v {
                duplicates.insert(at);
            }
        };
        let mut collections = HashSet::new();
        let mut doc = 0;
        for (i, n) in nodes.iter().enumerate() {
            if let Node::Scalar(s) = n {
                doc = s.doc;
            }
            let path = path_of(n);
            if let [.., PathSeg::Key(k)] = path
                && is_image_key(k)
            {
                note((doc, path), ImageValue::Node(i));
            }
            // the direct children of one collection share its path
            if let [.., PathSeg::Key(k), _] = path
                && is_image_key(k)
                && collections.insert(parent_of(n))
            {
                note(
                    (doc, &path[..path.len() - 1]),
                    ImageValue::Collection(parent_of(n)),
                );
            }
        }
        Self(duplicates)
    }

    /// The image key whose value sits at `path` in document `doc` has
    /// another value in its mapping.
    fn has(&self, doc: usize, path: &[PathSeg]) -> bool {
        self.0.contains(&(doc, path))
    }
}

/// A written field (the tag field, the digest token) whose anchor has an
/// alias, an anchored null digest (no insertion point, D140), or an image
/// map whose own mapping anchor has an alias: another place would see the
/// write (D152).
fn anchored(g: &Group, tag_field: usize, anchors: &Anchors) -> bool {
    let scalar = |i: usize| match g.fields[i] {
        Some(Node::Scalar(s)) => Some(s),
        _ => None,
    };
    let own = g.fields.iter().flatten().find_map(|n| match n {
        Node::Scalar(s) => Some(s.parent_anchor),
        _ => None,
    });
    anchors.aliased(own.flatten())
        || [tag_field, DIGEST, SHA]
            .into_iter()
            .filter_map(scalar)
            .any(|s| anchors.aliased(s.anchor))
        || [DIGEST, SHA]
            .into_iter()
            .filter_map(scalar)
            .any(|s| s.anchor.is_some() && s.span.is_empty())
}

/// The skip reason of the digest keys that comes before the tag check:
/// `imageDigest`, `digest` and `sha` together, a `sha` that is no bare hex.
fn digest_defect(g: &Group) -> Option<&'static str> {
    if g.fields[IMAGE_DIGEST].is_some() {
        Some("unsupported digest key: imageDigest")
    } else if g.fields[DIGEST].is_some() && g.fields[SHA].is_some() {
        Some("several digest keys")
    } else if matches!(g.fields[SHA], Some(Node::Scalar(s)) if !is_null(s) && !is_hex64(&s.value)) {
        Some("sha is not 64 lowercase hex")
    } else {
        None
    }
}

/// The digest key to write: `Ok(None)` without one. `Err`: a skip reason
/// (a tag digest next to the key; a flow null has no insertion point, D140).
fn digest_slot(
    g: &Group,
    tag_has_digest: bool,
) -> Result<Option<(DigestSlot, DigestForm)>, &'static str> {
    let key = match (g.fields[DIGEST], g.fields[SHA]) {
        (Some(Node::Scalar(d)), _) => (d, DigestForm::Prefixed),
        (_, Some(Node::Scalar(d))) => (d, DigestForm::BareHex),
        _ => return Ok(None),
    };
    if tag_has_digest {
        return Err("digest in tag and digest key");
    }
    let slot = match (key.0.span.is_empty(), key.0.insert_at) {
        (false, _) => DigestSlot::Token(field(key.0)),
        (true, Some(at)) => DigestSlot::Insert { at },
        (true, None) => return Err("empty digest key in flow mapping"),
    };
    Ok(Some((slot, key.1)))
}

/// The H3 target of a group (§F.7 order) with the start byte of its
/// repository, `None` when there is no non-empty repository (M25) or no
/// position to report at. A map without a repository field whose mapping
/// has a `<<` key may get it from there: `merge key` (final review L2).
fn map_target(
    text: &str,
    lines: &LineIndex,
    facts: &FileFacts,
    g: &Group,
    tag_digest: bool,
) -> Option<(usize, ValuesTarget)> {
    let (anchors, duplicates) = (&facts.anchors, &facts.duplicates);
    let repository = g.fields[REPOSITORY];
    if matches!(repository, Some(Node::Scalar(s)) if is_null(s)) {
        return None;
    }
    let tag_field = if g.fields[TAG].is_some() {
        TAG
    } else {
        VERSION
    };
    let used: Vec<&Node> = [REPOSITORY, REGISTRY, tag_field, DIGEST, SHA]
        .iter()
        .filter_map(|&i| g.fields[i])
        .collect();
    let (line, start) = used.iter().find_map(|n| position(lines, n))?;
    // the mapping that holds the image key: a field's path without its key
    let map_path = path_of(used.first()?)
        .split_last()
        .map_or(&[][..], |(_, p)| p);
    if repository.is_none() && !anchors.merges(map_path) {
        return None;
    }
    let part = |i: usize| g.fields[i].and_then(|n| part_text(text, n));
    let (registry, repo, tag) = (part(REGISTRY), part(REPOSITORY), part(tag_field));
    // `sha` is bare hex: its digest part is `sha256:<hex>` (D146)
    let sha = match g.fields[SHA] {
        Some(Node::Scalar(s)) if !s.templated && is_hex64(&s.value) => {
            Some(format!("sha256:{}", s.value))
        }
        _ => None,
    };
    let digest = part(DIGEST).or(sha);
    let scalars = || {
        used.iter().filter_map(|n| match n {
            Node::Scalar(s) => Some(s),
            _ => None,
        })
    };
    let tag_has_digest = tag.as_deref().is_some_and(|t| t.contains('@'));
    // the tag shows as written: a digest key next to it is not part of it
    let partial = || {
        let digest = digest.as_deref().filter(|_| !tag_has_digest);
        compose_partial(registry.as_deref(), repo.as_deref(), tag.as_deref(), digest)
    };
    let skip = |reference: String, reason: &'static str| {
        Some((
            start,
            ValuesTarget::Skip {
                line,
                start,
                old: reference.clone(),
                reference,
                reason,
            },
        ))
    };
    if scalars().any(|s| s.templated) {
        return skip(partial(), "templated");
    }
    if used.iter().any(|n| !matches!(n, Node::Scalar(_))) {
        return skip(partial(), "alias or tag");
    }
    if anchored(g, tag_field, anchors) {
        return skip(partial(), "anchored value");
    }
    if anchors.merges(map_path) {
        return skip(partial(), "merge key");
    }
    // every used field is a scalar here (`alias or tag` above)
    let doc = scalars().next().map_or(0, |s| s.doc);
    if g.duplicate_field || duplicates.has(doc, map_path) {
        return skip(partial(), "duplicate key");
    }
    if scalars().any(|s| s.style == Style::Block) {
        return skip(partial(), "block scalar");
    }
    if scalars().any(|s| text[s.span.clone()].contains('\n')) {
        return skip(partial(), "multi-line scalar");
    }
    if let Some(reason) = digest_defect(g) {
        return skip(partial(), reason);
    }
    let (Some(Node::Scalar(tag_scalar)), Some(tag), Some(repo)) =
        (g.fields[tag_field], &tag, &repo)
    else {
        return skip(partial(), NO_TAG);
    };
    let key = match digest_slot(g, tag_has_digest) {
        Ok(key) => key,
        Err(reason) => return skip(partial(), reason),
    };
    if key.is_none() && !tag_has_digest && !tag_digest {
        return skip(partial(), "no digest key");
    }
    if registry.is_none() && facts.global_registry {
        return skip(partial(), "global.imageRegistry set");
    }
    let reference = compose(registry.as_deref(), repo, tag, digest.as_deref());
    if ImageRef::parse(&reference).is_err() {
        return skip(reference, "unparseable reference");
    }
    let write = key.map_or(Write::Tag, |(slot, form)| Write::DigestKey(slot, form));
    let map = ImageMap {
        line,
        registry,
        repository: repo.clone(),
        tag: field(tag_scalar),
        reference,
        write,
    };
    Some((start, ValuesTarget::Map(map)))
}

/// A null scalar: an empty value, or `~`/`null` written plain (D145). A
/// masked-empty value is a template, not a null.
pub(crate) fn is_null(s: &ScalarRef) -> bool {
    !s.templated
        && (s.value.is_empty()
            || (s.style == Style::Plain
                && matches!(s.value.as_str(), "~" | "null" | "Null" | "NULL")))
}

/// A plain scalar that YAML's core schema resolves to a bool, an integer
/// or a float (`true`, `-12`, `0x1F`, `1e3`, `.inf`): no string, so no image
/// reference (final review L1).
fn is_non_string(s: &ScalarRef) -> bool {
    let v = s.value.as_str();
    let digits = |d: &str, radix: u32| !d.is_empty() && d.chars().all(|c| c.is_digit(radix));
    let int = |p: &str, radix: u32| v.strip_prefix(p).is_some_and(|d| digits(d, radix));
    !s.templated
        && s.style == Style::Plain
        && (matches!(v, "true" | "True" | "TRUE" | "false" | "False" | "FALSE")
            || matches!(v, ".nan" | ".NaN" | ".NAN")
            || int("0x", 16)
            || int("0o", 8)
            || is_decimal(v))
}

/// `[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?` or
/// `[-+]?\.(inf|Inf|INF)`: a core-schema integer or float.
fn is_decimal(v: &str) -> bool {
    fn unsigned(t: &str) -> &str {
        t.strip_prefix(['-', '+']).unwrap_or(t)
    }
    let v = unsigned(v);
    if matches!(v, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    let digits = |d: &str| d.bytes().all(|b| b.is_ascii_digit());
    let (mantissa, exponent) = match v.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(unsigned(e))),
        None => (v, None),
    };
    let (int, frac) = match mantissa.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa, ""),
    };
    digits(int)
        && digits(frac)
        && !(int.is_empty() && frac.is_empty())
        && exponent.is_none_or(|e| !e.is_empty() && digits(e))
}

/// The text up to the first line break.
pub(crate) fn first_line(s: &str) -> &str {
    &s[..s.find(['\r', '\n']).unwrap_or(s.len())]
}

/// The H2 target of an image-key scalar (§F.7 order), `None` for a null.
fn string_target(
    text: &str,
    s: &ScalarRef,
    parents: &Parents,
    duplicates: &DuplicateImageKeys,
) -> Option<ValuesTarget> {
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
        return skip(start, unquoted(written, s.style), written, "templated");
    }
    if is_null(s) || is_non_string(s) {
        return None;
    }
    let reason = if duplicates.has(s.doc, &s.path) {
        "duplicate key"
    } else if s.style == Style::Block {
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

/// A quoted token without its quotes.
pub(crate) fn unquoted(token: &str, style: Style) -> &str {
    match style {
        Style::Single | Style::Double => token
            .get(1..token.len().saturating_sub(1))
            .unwrap_or_default(),
        _ => token,
    }
}

/// The template text of a templated value as written (D154) and where it
/// starts: the token; a plain token (or a masked-empty value, which starts
/// after the `:`) grows over the `{{…}}` ranges that touch it across blanks
/// on its line — the parser saw those bytes as blanks.
pub(crate) fn template_text<'a>(text: &'a str, s: &ScalarRef) -> (usize, &'a str) {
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
    use crate::test_corpus::{hex, map_corpus, nginx, with_tag};

    const NO_TAG: &str = "no tag; the chart may supply it";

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

    /// T20 review L1: a mask that spans YAML structure is a file error, not
    /// a file without targets (the review's four shapes hide an image).
    #[test]
    fn crossing_template_is_scan_error() {
        for t in [
            "a: \"{{\"\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: \"}}\"\n",
            "a: |\n  x {{\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: |\n  }} y\n",
            "a: -'x # {{ y\nimage:\n  repository: nginx\n  tag: \"1.25\"\nb: z }}\n",
            "- {{ \"}}\" }}\n- image: nginx:1.25\n- a\"\n",
        ] {
            let e = discover(t, true).expect_err(t);
            assert_eq!(e.msg, "template spans YAML structure", "{t:?}");
        }
    }

    /// Final review H1: template-only lines in a block scalar (the loki,
    /// GitLab chart and sentry shapes) hide no image around it; an image
    /// key whose block scalar holds one is `templated`, never written.
    #[test]
    fn block_scalar_template_lines_keep_targets() {
        let map = "image:\n  repository: nginx\n  tag: \"1.25\"\n";
        let shapes = [
            format!(
                "config: |\n  {{{{- if .Values.enterprise.enabled}}}}\n  a: 1\n  {{{{- end }}}}\n{map}"
            ),
            format!(
                "openbao:\n  extraVolumes: |\n    {{{{- if .Values.global.x }}}}\n    - name: v\n    {{{{- end }}}}\n{map}"
            ),
            format!(
                "sentry:\n  - extraVolumeMounts: |-\n      {{{{- if or .Values.a .Values.b }}}}\n      - name: c\n      {{{{- end }}}}\n{map}"
            ),
        ];
        for t in &shapes {
            let refs: Vec<String> = found(t)
                .into_iter()
                .map(|x| match x {
                    ValuesTarget::Map(m) => m.reference,
                    other => panic!("{t:?}: {other:?}"),
                })
                .collect();
            assert_eq!(refs, ["nginx:1.25"], "{t:?}");
        }
        let first = "image: |\n  {{- if .X }}\n  nginx:1.25\n  {{- end }}\n";
        let last = "image: |\n  nginx:1.25\n  {{- end }}\n";
        let rows = [(first, "{{- if .X }}"), (last, "nginx:1.25")];
        for (t, anchor) in rows {
            assert_eq!(
                found(t),
                vec![skip(t, anchor, anchor, anchor, "templated")],
                "{t:?}"
            );
        }
    }

    /// G.4: a fixed-seed generator of documents with image strings and image
    /// maps at random depths; the expected targets come from the generator,
    /// not from `discover`.
    struct Rng {
        state: u64,
        /// Also generate image maps.
        maps: bool,
    }

    impl Rng {
        fn new(state: u64, maps: bool) -> Self {
            Self { state, maps }
        }

        fn below(&mut self, n: usize) -> usize {
            self.state = self
                .state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.state >> 33) as usize % n
        }

        fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
            xs[self.below(xs.len())]
        }
    }

    enum Tree {
        Leaf(String),
        Map(Vec<(&'static str, Tree)>, bool),
        Seq(Vec<Tree>, bool),
        /// An image map: `(field, token)` in emission order, flow or block,
        /// and the reference the plugin must compose from it.
        Image(Vec<(&'static str, String)>, bool, String),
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

    /// An image map with permuted fields: optional registry, `tag` and/or
    /// `version`, optional digest key.
    fn image_map_tree(rng: &mut Rng, flow: bool) -> Tree {
        let registry = ["docker.io", "\"ghcr.io\"", "''"][rng.below(3)];
        let repository = rng.pick(&["nginx", "bitnami/nginx", "\"org/app\"", "'quay.io/x/y'"]);
        let tag = rng.pick(&["1.25", "\"1.25\"", "'v1'", "1.20"]);
        let mut fields: Vec<(&'static str, String)> = vec![("repository", repository.to_string())];
        if rng.below(2) == 0 {
            fields.push(("registry", registry.to_string()));
        }
        match rng.below(5) {
            0 => fields.push(("version", tag.to_string())),
            1 => {
                fields.push(("tag", tag.to_string()));
                fields.push(("version", "\"9\"".to_string()));
            }
            _ => fields.push(("tag", tag.to_string())),
        }
        let digest = format!("sha256:{}", hex('a'));
        match rng.below(3) {
            0 => fields.push(("digest", digest.clone())),
            1 => fields.push(("digest", "\"\"".to_string())),
            _ => {}
        }
        for i in (1..fields.len()).rev() {
            fields.swap(i, rng.below(i + 1));
        }
        let get = |k: &str| {
            fields
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, t)| unquote(t).to_string())
        };
        let reference = compose(
            get("registry").as_deref(),
            &get("repository").unwrap(),
            &get("tag").or_else(|| get("version")).unwrap(),
            get("digest").as_deref().filter(|d| !d.is_empty()),
        );
        Tree::Image(fields, flow, reference)
    }

    fn generate(rng: &mut Rng, depth: usize, flow: bool) -> Tree {
        let n = 1 + rng.below(3);
        // distinct keys per mapping: a duplicate image key is skipped (T20 M2)
        let mut keys = HashSet::new();
        let entries = (0..n)
            .map(|_| {
                let key = if rng.below(2) == 0 {
                    rng.pick(&IMAGE_KEYS)
                } else {
                    rng.pick(&NOISE_KEYS)
                };
                let nested_flow = flow || rng.below(3) == 0;
                let value = match (depth > 0, rng.below(6)) {
                    (true, 0) => Tree::Seq(sequence(rng, depth - 1, nested_flow), nested_flow),
                    (true, 1) => Tree::Map(entries_of(rng, depth - 1, nested_flow), nested_flow),
                    (_, 2 | 3) if rng.maps => image_map_tree(rng, nested_flow),
                    _ => Tree::Leaf(pool(rng)),
                };
                (key, value)
            })
            .filter(|(key, _)| keys.insert(*key))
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

    /// What the generator expects `discover` to find.
    #[derive(Debug, PartialEq)]
    enum Expect {
        /// `(start, end, value)` of an image string.
        Inline(usize, usize, String),
        /// `(start of the repository token, reference)` of an image map.
        Map(usize, String),
    }

    impl Expect {
        fn start(&self) -> usize {
            match self {
                Expect::Inline(s, ..) | Expect::Map(s, _) => *s,
            }
        }
    }

    #[derive(Default)]
    struct Out {
        text: String,
        expected: Vec<Expect>,
        /// Where the repository token of the map being written starts.
        repository_at: usize,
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
                self.expected.push(Expect::Inline(
                    start,
                    self.text.len(),
                    unquote(token).to_string(),
                ));
            }
        }

        /// `name: token` pairs of an image map, joined by `sep`, each after
        /// `lead`; records the repository position.
        fn image_fields(&mut self, fields: &[(&'static str, String)], lead: &str, sep: &str) {
            for (i, (name, token)) in fields.iter().enumerate() {
                self.text.push_str(if i == 0 { lead } else { sep });
                self.text.push_str(&format!("{name}: "));
                if *name == "repository" {
                    self.repository_at = self.text.len();
                }
                self.text.push_str(token);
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
                Tree::Image(fields, _, reference) => {
                    self.image_fields(fields, "{", ", ");
                    self.text.push('}');
                    if target {
                        self.expected
                            .push(Expect::Map(self.repository_at, reference.clone()));
                    }
                }
            }
        }

        /// A block collection at `indent`; `inline_first`: the first line's
        /// indentation is already written (`- ` of a sequence item).
        fn block(&mut self, t: &Tree, indent: usize, inline_first: bool) {
            let pad = " ".repeat(indent);
            match t {
                Tree::Leaf(_) | Tree::Image(..) => unreachable!("a block collection"),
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
                Tree::Map(_, true) | Tree::Seq(_, true) | Tree::Image(_, true, _) => {
                    self.text.push(' ');
                    self.flow(v, target);
                    self.text.push('\n');
                }
                Tree::Image(fields, false, reference) => {
                    let lead = format!("\n{}", " ".repeat(indent + 2));
                    self.image_fields(fields, &lead, &lead);
                    self.text.push('\n');
                    if target {
                        self.expected
                            .push(Expect::Map(self.repository_at, reference.clone()));
                    }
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
        out.expected.sort_by_key(Expect::start);
        out
    }

    /// `discover` found exactly what the generator wrote: strings with the
    /// generated tokens, maps on their repository line with the composed
    /// reference.
    fn assert_found_as_generated(case: usize, out: &Out) {
        let got = found(&out.text);
        let shown = || format!("case {case}:\n{}\n{got:#?}", out.text);
        assert_eq!(got.len(), out.expected.len(), "{}", shown());
        for (g, e) in got.iter().zip(&out.expected) {
            match (g, e) {
                (
                    ValuesTarget::Inline {
                        line,
                        start,
                        end,
                        value,
                    },
                    Expect::Inline(s, en, v),
                ) => {
                    assert_eq!((*start, *end, value), (*s, *en, v), "{}", shown());
                    assert_eq!(*line, line_of(&out.text, *s), "{}", shown());
                }
                (ValuesTarget::Map(m), Expect::Map(s, reference)) => {
                    assert_eq!(m.line, line_of(&out.text, *s), "{}", shown());
                    assert_eq!(&m.reference, reference, "{}", shown());
                }
                _ => panic!("{}", shown()),
            }
        }
    }

    /// P-discovery (T8): N generated image strings at random depths,
    /// sequence positions and documents → exactly N targets, in order, each
    /// token as generated.
    #[test]
    fn strings_found_at_any_depth() {
        let mut rng = Rng::new(0x5eed, false);
        let mut with_targets = 0;
        for case in 0..300 {
            let out = document_set(&mut rng);
            assert_found_as_generated(case, &out);
            with_targets += usize::from(!out.expected.is_empty());
        }
        assert!(
            with_targets > 100,
            "the generator reaches targets: {with_targets}"
        );
    }

    /// P-discovery (T9): image maps with permuted fields, block or flow, at
    /// any depth and document: one target each, on the repository line, with
    /// the composed reference.
    #[test]
    fn maps_found_property() {
        let mut rng = Rng::new(0xbeef, true);
        let mut maps = 0;
        for case in 0..400 {
            let out = document_set(&mut rng);
            assert_found_as_generated(case, &out);
            maps += out
                .expected
                .iter()
                .filter(|e| matches!(e, Expect::Map(..)))
                .count();
        }
        assert!(maps > 200, "the generator reaches maps: {maps}");
    }

    // ---- T9: image maps (H3) ----

    fn field(text: &str, token: &str, value: &str, style: Style) -> Field {
        let start = at(text, token);
        Field {
            line: line_of(text, start),
            span: start..start + token.len(),
            value: value.to_string(),
            style,
            anchor: None,
        }
    }

    /// An image map whose repository line is that of `repository_token`.
    fn image_map(
        text: &str,
        registry: Option<&str>,
        (repository, repo_token): (&str, &str),
        tag: Field,
        reference: &str,
        write: Write,
    ) -> ValuesTarget {
        ValuesTarget::Map(ImageMap {
            line: line_of(text, at(text, repo_token)),
            registry: registry.map(str::to_string),
            repository: repository.to_string(),
            tag,
            reference: reference.to_string(),
            write,
        })
    }

    /// A skipped map: the row sits on the repository (`anchor` = its token).
    fn skipped_map(
        text: &str,
        anchor: &str,
        reference: &str,
        reason: &'static str,
    ) -> ValuesTarget {
        skip(text, anchor, reference, reference, reason)
    }

    /// §G.5 compose rows.
    #[test]
    fn compose_table() {
        let d = format!("sha256:{}", hex('d'));
        assert_eq!(
            compose(Some("docker.io"), "bitnami/nginx", "1.25", None),
            "docker.io/bitnami/nginx:1.25"
        );
        assert_eq!(
            compose(None, "nginx", &format!("1.25@{d}"), None),
            format!("nginx:1.25@{d}")
        );
        assert_eq!(compose(Some(""), "quay.io/x", "2", None), "quay.io/x:2");
        assert_eq!(
            compose(Some("r:5000"), "a/b", "1", Some(&d)),
            format!("r:5000/a/b:1@{d}")
        );
        assert_eq!(compose_partial(None, Some("nginx"), None, None), "nginx");
        assert_eq!(
            compose_partial(Some("r"), Some("nginx"), Some("1"), Some("sha256:x")),
            "r/nginx:1@sha256:x"
        );
        assert_eq!(
            compose_partial(Some(""), Some("a/b"), Some("2"), None),
            "a/b:2"
        );
    }

    /// §D rows M1–M3, M8–M14, M20–M28 (the rows without a digest slot).
    #[test]
    fn map_table() {
        // M1–M3: the tag in its three styles
        for (token, style) in [
            ("\"1.25\"", Style::Double),
            ("1.25", Style::Plain),
            ("'1.25'", Style::Single),
        ] {
            let t = nginx(&format!("  tag: {token}\n"));
            let want = image_map(
                &t,
                None,
                ("nginx", "nginx"),
                field(&t, token, "1.25", style),
                "nginx:1.25",
                Write::Tag,
            );
            assert_eq!(found(&t), vec![want], "{t:?}");
        }
        // M8–M10: the registry
        let t = "image:\n  registry: docker.io\n  repository: bitnami/nginx\n  tag: 1.25.3-debian-12-r0\n";
        let want = image_map(
            t,
            Some("docker.io"),
            ("bitnami/nginx", "bitnami"),
            field(
                t,
                "1.25.3-debian-12-r0",
                "1.25.3-debian-12-r0",
                Style::Plain,
            ),
            "docker.io/bitnami/nginx:1.25.3-debian-12-r0",
            Write::Tag,
        );
        assert_eq!(found(t), vec![want]);
        let t = "image:\n  registry: ghcr.io\n  repository: org/app\n  tag: v1\n";
        let want = image_map(
            t,
            Some("ghcr.io"),
            ("org/app", "org/app"),
            field(t, "v1", "v1", Style::Plain),
            "ghcr.io/org/app:v1",
            Write::Tag,
        );
        assert_eq!(found(t), vec![want]);
        let t = "image:\n  registry: \"\"\n  repository: quay.io/x/y\n  tag: \"2\"\n";
        let want = image_map(
            t,
            None,
            ("quay.io/x/y", "quay.io"),
            field(t, "\"2\"", "2", Style::Double),
            "quay.io/x/y:2",
            Write::Tag,
        );
        assert_eq!(found(t), vec![want]);
        // M11: `version` when there is no `tag` key; M12: `tag` wins
        let t = nginx("  version: 1.2.3\n");
        let want = image_map(
            &t,
            None,
            ("nginx", "nginx"),
            field(&t, "1.2.3", "1.2.3", Style::Plain),
            "nginx:1.2.3",
            Write::Tag,
        );
        assert_eq!(found(&t), vec![want]);
        let t = nginx("  version: \"2\"\n  tag: \"1\"\n");
        let want = image_map(
            &t,
            None,
            ("nginx", "nginx"),
            field(&t, "\"1\"", "1", Style::Double),
            "nginx:1",
            Write::Tag,
        );
        assert_eq!(found(&t), vec![want]);
        // a duplicate field is skipped: Helm keeps the last (T20 review M2)
        let t = nginx("  tag: \"1\"\n  tag: \"2\"\n");
        assert_eq!(
            found(&t),
            vec![skipped_map(&t, "nginx", "nginx:1", DUPLICATE)]
        );
        // M13: no tag at all
        for t in [
            nginx(""),
            nginx("  tag: \"\"\n"),
            nginx("  tag:\n"),
            nginx("  tag: ~\n"),
        ] {
            assert_eq!(
                found(&t),
                vec![skipped_map(&t, "nginx", "nginx", NO_TAG)],
                "{t:?}"
            );
        }
        let t = "image:\n  registry: r.io\n  repository: nginx\n";
        assert_eq!(
            found(t),
            vec![skipped_map(t, "nginx", "r.io/nginx", NO_TAG)]
        );
        // M14: a templated tag, quoted and not
        for tl in [
            "  tag: \"{{ .Chart.AppVersion }}\"\n",
            "  tag: {{ .Chart.AppVersion }}\n",
        ] {
            let t = nginx(tl);
            assert_eq!(
                found(&t),
                vec![skipped_map(
                    &t,
                    "nginx",
                    "nginx:{{ .Chart.AppVersion }}",
                    "templated"
                )],
                "{t:?}"
            );
        }
        // M20: flow
        let t = "image: {repository: nginx, tag: \"1.25\"}\n";
        let want = image_map(
            t,
            None,
            ("nginx", "nginx"),
            field(t, "\"1.25\"", "1.25", Style::Double),
            "nginx:1.25",
            Write::Tag,
        );
        assert_eq!(found(t), vec![want]);
        // M21: a templated repository
        let t = "image:\n  repository: \"{{ .Values.g }}/x\"\n  tag: \"1\"\n";
        assert_eq!(
            found(t),
            vec![skipped_map(t, "\"{{", "{{ .Values.g }}/x:1", "templated")]
        );
        let t = "image:\n  repository: {{ .Values.repo }}\n  tag: \"1\"\n";
        // a masked-empty value sits at its `:` (the sort key; the line is the same)
        let at_colon = at(t, "repository:") + "repository".len();
        let want = ValuesTarget::Skip {
            line: 1,
            start: at_colon,
            reference: "{{ .Values.repo }}:1".into(),
            old: "{{ .Values.repo }}:1".into(),
            reason: "templated",
        };
        assert_eq!(found(t), vec![want]);
        // M22: block / multi-line scalars among the used fields
        let t = nginx("  tag: |\n    1.25\n");
        assert_eq!(
            found(&t),
            vec![skipped_map(&t, "nginx", "nginx:1.25", "block scalar")]
        );
        let t = nginx("  tag: \"1.\n    25\"\n");
        assert_eq!(
            found(&t),
            vec![skipped_map(&t, "nginx", "nginx:1. 25", "multi-line scalar")]
        );
        // M23: an alias or a tagged tag
        let t = "x: &v \"1\"\nimage:\n  repository: nginx\n  tag: *v\n";
        assert_eq!(
            found(t),
            vec![skipped_map(t, "nginx", "nginx:*v", "alias or tag")]
        );
        let t = nginx("  tag: !custom 1\n");
        assert_eq!(
            found(&t),
            vec![skipped_map(&t, "nginx", "nginx:!custom", "alias or tag")]
        );
        // M24, M25: no image key / no repository
        for t in [
            "foo: {repository: x, tag: \"1\"}\n",
            "images: {repository: x, tag: \"1\"}\n",
            "image: {repository: \"\", tag: \"1\"}\n",
            "image: {repository: , tag: \"1\"}\n",
            "image:\n  repository:\n  tag: \"1\"\n",
            "image:\n  - repository: x\n    tag: \"1\"\n",
        ] {
            assert_eq!(found(t), vec![], "{t:?}");
        }
        // M26: the composition does not parse
        let t = "image:\n  repository: Nginx\n  tag: \"1\"\n";
        assert_eq!(
            found(t),
            vec![skipped_map(t, "Nginx", "Nginx:1", "unparseable reference")]
        );
        // M27: a map without its own registry under global.imageRegistry
        // (D138 as changed by T20 review L2)
        let t =
            "global:\n  imageRegistry: mirror.example\nimage:\n  repository: nginx\n  tag: \"1\"\n";
        assert_eq!(
            found(t),
            vec![skipped_map(t, "nginx", "nginx:1", GLOBAL_REGISTRY)]
        );
        // M28: H2 string and H3 map, two documents
        let t = "image: a:1\n---\nimage:\n  repository: b\n  tag: \"2\"\nsidecarImage: c:3\n";
        let got = found(t);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(matches!(got[0], ValuesTarget::Inline { .. }));
        assert!(matches!(&got[1], ValuesTarget::Map(m) if m.reference == "b:2"));
        assert!(matches!(got[2], ValuesTarget::Inline { .. }));
    }

    const GLOBAL_REGISTRY: &str = "global.imageRegistry set";

    /// D138 (T20 review L2): a file that sets a non-empty top-level
    /// `global.imageRegistry` may deploy a map without its own registry from
    /// that registry (bitnami-common), where a virtual repository can serve
    /// another image for the Docker Hub name: such maps are skipped. A map
    /// with its own registry resolves against it; strings are unaffected.
    #[test]
    fn global_image_registry_table() {
        let g = "global:\n  imageRegistry: mirror.example\n";
        let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
            (
                format!("{g}image:\n  repository: nginx\n  tag: \"1\"\n"),
                vec![(GLOBAL_REGISTRY, "nginx:1")],
            ),
            (
                format!("{g}image:\n  registry: \"\"\n  repository: org/app\n  tag: \"1\"\n"),
                vec![(GLOBAL_REGISTRY, "org/app:1")],
            ),
            (
                format!("app: {{image: {{repository: org/app, tag: \"1\"}}}}\n{g}"),
                vec![(GLOBAL_REGISTRY, "org/app:1")],
            ),
            (
                format!("{g}image:\n  registry: docker.io\n  repository: org/app\n  tag: \"1\"\n"),
                vec![("map", "docker.io/org/app:1")],
            ),
            (format!("{g}image: nginx:1.25\n"), vec![("inline", "nginx:1.25")]),
            // a templated value counts as set; the whole file counts
            (
                "global: {imageRegistry: \"{{ .r }}\"}\nimage: {repository: nginx, tag: \"1\"}\n".into(),
                vec![(GLOBAL_REGISTRY, "nginx:1")],
            ),
            (
                format!("{g}---\nimage: {{repository: nginx, tag: \"1\"}}\n"),
                vec![(GLOBAL_REGISTRY, "nginx:1")],
            ),
            // not set: empty, null, not top-level
            (
                "global: {imageRegistry: \"\"}\nimage: {repository: nginx, tag: \"1\"}\n".into(),
                vec![("map", "nginx:1")],
            ),
            (
                "global:\n  imageRegistry:\nimage: {repository: nginx, tag: \"1\"}\n".into(),
                vec![("map", "nginx:1")],
            ),
            (
                "x:\n  global: {imageRegistry: m.example}\nimage: {repository: nginx, tag: \"1\"}\n"
                    .into(),
                vec![("map", "nginx:1")],
            ),
        ];
        for (t, want) in rows {
            let want: Vec<_> = want.into_iter().map(|(r, f)| (r, f.to_string())).collect();
            assert_eq!(map_skips(&t), want, "{t:?}");
        }
    }

    // ---- T10: digest slot and the remaining reasons ----

    /// The expected map of a `with_tag` text.
    fn tagged(t: &str, reference: &str, write: Write) -> ValuesTarget {
        let tag = field(t, "\"1.25\"", "1.25", Style::Double);
        image_map(t, None, ("nginx", "nginx"), tag, reference, write)
    }

    fn token(t: &str, needle: &str, value: &str, style: Style, form: DigestForm) -> Write {
        Write::DigestKey(DigestSlot::Token(field(t, needle, value, style)), form)
    }

    fn insert_after(t: &str, key: &str, form: DigestForm) -> Write {
        let at = at(t, key) + key.len();
        Write::DigestKey(DigestSlot::Insert { at }, form)
    }

    /// §D rows M4–M7, M16a–M16c, M18: a digest key is filled or checked.
    #[test]
    fn digest_slot_table() {
        use DigestForm::{BareHex, Prefixed};
        let (d, other) = (
            format!("sha256:{}", hex('a')),
            format!("sha256:{}", hex('b')),
        );
        let with_d = format!("nginx:1.25@{d}");
        // M4–M6: an empty digest is a slot, nothing is appended to the reference
        let t = with_tag("  digest: \"\"\n");
        assert_eq!(
            found(&t),
            vec![tagged(
                &t,
                "nginx:1.25",
                token(&t, "\"\"", "", Style::Double, Prefixed)
            )]
        );
        let t = with_tag("  digest:   # c\n");
        assert_eq!(
            found(&t),
            vec![tagged(
                &t,
                "nginx:1.25",
                insert_after(&t, "digest:", Prefixed)
            )]
        );
        let t = with_tag("  digest:\n");
        assert_eq!(
            found(&t),
            vec![tagged(
                &t,
                "nginx:1.25",
                insert_after(&t, "digest:", Prefixed)
            )]
        );
        for null in ["~", "null", "Null", "NULL"] {
            let t = with_tag(&format!("  digest: {null}\n"));
            assert_eq!(
                found(&t),
                vec![tagged(
                    &t,
                    "nginx:1.25",
                    token(&t, null, null, Style::Plain, Prefixed)
                )],
                "{null}"
            );
        }
        // M7: a digest, current or stale, is part of the reference
        for (digest, token_text) in [(&d, d.clone()), (&other, format!("'{other}'"))] {
            let t = with_tag(&format!("  digest: {token_text}\n"));
            let style = if token_text.starts_with('\'') {
                Style::Single
            } else {
                Style::Plain
            };
            assert_eq!(
                found(&t),
                vec![tagged(
                    &t,
                    &format!("nginx:1.25@{digest}"),
                    token(&t, &token_text, digest, style, Prefixed)
                )]
            );
        }
        // M16a: kube-prometheus-stack, `sha` is bare hex
        let t = "image:\n  registry: quay.io\n  repository: prometheus/alertmanager\n  tag: v0.28.1\n  sha: \"\"\n";
        let want = image_map(
            t,
            Some("quay.io"),
            ("prometheus/alertmanager", "prometheus"),
            field(t, "v0.28.1", "v0.28.1", Style::Plain),
            "quay.io/prometheus/alertmanager:v0.28.1",
            token(t, "\"\"", "", Style::Double, BareHex),
        );
        assert_eq!(found(t), vec![want]);
        // M16b: null `sha`
        let t = with_tag("  sha:   # c\n");
        assert_eq!(
            found(&t),
            vec![tagged(&t, "nginx:1.25", insert_after(&t, "sha:", BareHex))]
        );
        let t = with_tag("  sha: ~\n");
        assert_eq!(
            found(&t),
            vec![tagged(
                &t,
                "nginx:1.25",
                token(&t, "~", "~", Style::Plain, BareHex)
            )]
        );
        let t = with_tag("  sha: ''\n");
        assert_eq!(
            found(&t),
            vec![tagged(
                &t,
                "nginx:1.25",
                token(&t, "''", "", Style::Single, BareHex)
            )]
        );
        // M16c: 64 hex, current or stale; written as the `@sha256:` digest of the reference
        for style in [Style::Plain, Style::Double] {
            let t = with_tag(&format!(
                "  sha: {}\n",
                if style == Style::Plain {
                    hex('a')
                } else {
                    format!("\"{}\"", hex('a'))
                }
            ));
            let tok = if style == Style::Plain {
                hex('a')
            } else {
                format!("\"{}\"", hex('a'))
            };
            assert_eq!(
                found(&t),
                vec![tagged(
                    &t,
                    &with_d,
                    token(&t, &tok, &hex('a'), style, BareHex)
                )]
            );
        }
        // M18: a tag digest and no digest key: the tag form, with or without the option
        let t = with_tag("").replace("\"1.25\"", &format!("\"1.25@{d}\""));
        let want = image_map(
            &t,
            None,
            ("nginx", "nginx"),
            field(
                &t,
                &format!("\"1.25@{d}\""),
                &format!("1.25@{d}"),
                Style::Double,
            ),
            &with_d,
            Write::Tag,
        );
        assert_eq!(found(&t), vec![want.clone()]);
        assert_eq!(discover(&t, false).unwrap(), vec![want]);
        // flow: a digest with a value is a slot, a null digest has no insertion point
        let t = "image: {repository: nginx, tag: \"1.25\", digest: \"\"}\n";
        assert_eq!(
            found(t),
            vec![tagged(
                t,
                "nginx:1.25",
                token(t, "\"\"", "", Style::Double, Prefixed)
            )]
        );
    }

    /// The skip reasons of the digest keys (M16, M16d, M16e, M17, M20b).
    #[test]
    fn digest_key_skips() {
        let (d, hex_a) = (format!("sha256:{}", hex('a')), hex('a'));
        let upper = hex('a').to_uppercase();
        let sha_bad = "sha is not 64 lowercase hex";
        let image_digest = "unsupported digest key: imageDigest";
        let in_tag = "digest in tag and digest key";
        let rows: Vec<(String, &str, String)> = vec![
            (
                with_tag(&format!("  imageDigest: {d}\n")),
                image_digest,
                "nginx:1.25".into(),
            ),
            (
                with_tag("  imageDigest:\n"),
                image_digest,
                "nginx:1.25".into(),
            ),
            (
                with_tag("  imageDigest: \"\"\n"),
                image_digest,
                "nginx:1.25".into(),
            ),
            (
                with_tag(&format!("  sha: {d}\n")),
                sha_bad,
                "nginx:1.25".into(),
            ),
            (
                with_tag(&format!("  sha: {upper}\n")),
                sha_bad,
                "nginx:1.25".into(),
            ),
            (with_tag("  sha: abc\n"), sha_bad, "nginx:1.25".into()),
            (
                with_tag(&format!("  digest: {d}\n  sha: \"\"\n")),
                "several digest keys",
                format!("nginx:1.25@{d}"),
            ),
            (
                with_tag(&format!("  sha: {hex_a}\n  digest: {d}\n")),
                "several digest keys",
                format!("nginx:1.25@{d}"),
            ),
        ];
        for (t, reason, reference) in rows {
            assert_eq!(
                found(&t),
                vec![skipped_map(&t, "nginx", &reference, reason)],
                "{t:?}"
            );
        }
        // M17: a tag digest next to any digest key, the tag shows as written
        let tagged_d = format!("1.25@{d}");
        for lines in [
            format!("  digest: {d}\n"),
            "  digest: \"\"\n".to_string(),
            "  digest:\n".to_string(),
            "  sha: \"\"\n".to_string(),
            format!("  sha: {hex_a}\n"),
        ] {
            let t = nginx(&format!("  tag: \"{tagged_d}\"\n{lines}"));
            assert_eq!(
                found(&t),
                vec![skipped_map(
                    &t,
                    "nginx",
                    &format!("nginx:{tagged_d}"),
                    in_tag
                )],
                "{t:?}"
            );
        }
        // M20b: a flow null has no insertion point
        for t in [
            "image: {repository: nginx, tag: \"1.25\", digest: }\n",
            "image: {repository: nginx, tag: \"1.25\", sha}\n",
        ] {
            assert_eq!(
                found(t),
                vec![skipped_map(
                    t,
                    "nginx",
                    "nginx:1.25",
                    "empty digest key in flow mapping"
                )],
                "{t:?}"
            );
        }
    }

    /// P-tag-digest (T10, D142): the option changes exactly the maps without
    /// a digest key and without a tag digest, to `no digest key`.
    #[test]
    fn tag_digest_off_table() {
        for (t, changes) in map_corpus() {
            let (on, off) = (discover(&t, true).unwrap(), discover(&t, false).unwrap());
            assert_eq!(on != off, changes, "{t:?}");
            if !changes {
                continue;
            }
            for (a, b) in on.iter().zip(&off) {
                let ValuesTarget::Skip {
                    reference,
                    old,
                    reason,
                    line,
                    ..
                } = b
                else {
                    assert_eq!(a, b, "{t:?}");
                    continue;
                };
                assert_eq!(
                    (reference, old, *reason),
                    (reference, reference, "no digest key")
                );
                match a {
                    ValuesTarget::Map(m) => {
                        assert!(matches!(m.write, Write::Tag), "{t:?}");
                        assert_eq!((&m.reference, m.line), (reference, *line));
                    }
                    ValuesTarget::Skip {
                        reason, line: l, ..
                    } => {
                        assert_eq!((*reason, l), ("unparseable reference", line));
                    }
                    ValuesTarget::Inline { .. } => assert_eq!(a, b, "{t:?}"),
                }
            }
        }
        // the plain and the skipped row, spelled out (M15)
        let t = nginx("  tag: \"1.25\"\n");
        assert_eq!(
            discover(&t, false).unwrap(),
            vec![skipped_map(&t, "nginx", "nginx:1.25", "no digest key")]
        );
    }

    /// D145: of two defects the earlier reason of §F.7 wins.
    #[test]
    fn reason_precedence() {
        let d = format!("sha256:{}", hex('a'));
        // (text, tag-digest option, reason, the pair)
        let rows: Vec<(String, bool, &str)> = vec![
            // templated, alias or tag
            (
                "x: &x \"1\"\nimage:\n  registry: \"{{ .r }}\"\n  repository: nginx\n  tag: *x\n"
                    .into(),
                true,
                "templated",
            ),
            // alias or tag, block scalar
            (
                "x: &x \"1\"\nimage:\n  registry: |\n    r.io\n  repository: nginx\n  tag: *x\n"
                    .into(),
                true,
                "alias or tag",
            ),
            // block scalar, multi-line scalar
            (
                "image:\n  registry: |\n    r.io\n  repository: nginx\n  tag: \"1.\n    25\"\n"
                    .into(),
                true,
                "block scalar",
            ),
            // multi-line scalar, unsupported digest key
            (
                nginx("  tag: \"1.\n    25\"\n  imageDigest: x\n"),
                true,
                "multi-line scalar",
            ),
            // unsupported digest key, several digest keys
            (
                with_tag("  imageDigest: x\n  digest: \"\"\n  sha: \"\"\n"),
                true,
                "unsupported digest key: imageDigest",
            ),
            // several digest keys, sha is not hex
            (
                with_tag("  digest: \"\"\n  sha: abc\n"),
                true,
                "several digest keys",
            ),
            // sha is not hex, no tag
            (nginx("  sha: abc\n"), true, "sha is not 64 lowercase hex"),
            // no tag, empty digest key in flow mapping
            (
                "image: {repository: nginx, digest: }\n".into(),
                true,
                NO_TAG,
            ),
            // digest in tag and digest key, empty digest key in flow mapping
            (
                format!("image: {{repository: nginx, tag: \"1.25@{d}\", digest: }}\n"),
                true,
                "digest in tag and digest key",
            ),
            // digest in tag and digest key, unparseable reference
            (
                format!("image:\n  repository: Nginx\n  tag: \"1@{d}\"\n  digest: \"\"\n"),
                true,
                "digest in tag and digest key",
            ),
            // empty digest key in flow mapping, unparseable reference
            (
                "image: {repository: Nginx, tag: \"1\", digest: }\n".into(),
                true,
                "empty digest key in flow mapping",
            ),
            // no digest key, unparseable reference
            (
                "image:\n  repository: Nginx\n  tag: \"1\"\n".into(),
                false,
                "no digest key",
            ),
            // no tag, no digest key (the option off)
            (nginx(""), false, NO_TAG),
            // alias or tag, anchored value
            (
                "x: &x \"1\"\nimage:\n  repository: nginx\n  tag: *x\n  digest: &d \"\"\nk: *d\n".into(),
                true,
                "alias or tag",
            ),
            // anchored value, merge key
            (
                "b: &b {registry: r}\nimage:\n  <<: *b\n  repository: nginx\n  tag: &v \"1\"\nk: *v\n".into(),
                true,
                ANCHORED,
            ),
            // merge key, block scalar
            (
                "b: &b {registry: r}\nimage:\n  <<: *b\n  repository: nginx\n  tag: |\n    1\n".into(),
                true,
                "merge key",
            ),
            // merge key, duplicate key
            (
                "b: &b {registry: r}\nimage:\n  <<: *b\n  repository: nginx\n  tag: \"1\"\n  tag: \"2\"\n".into(),
                true,
                "merge key",
            ),
            // duplicate key, block scalar
            (
                "image:\n  repository: nginx\n  tag: |\n    1\n  tag: \"2\"\n".into(),
                true,
                DUPLICATE,
            ),
            // duplicate key, unsupported digest key
            (
                with_tag("  imageDigest: x\n  imageDigest: y\n"),
                true,
                DUPLICATE,
            ),
            // no tag / no digest key, global.imageRegistry set
            (format!("global: {{imageRegistry: m}}\n{}", nginx("")), true, NO_TAG),
            (
                format!("global: {{imageRegistry: m}}\n{}", nginx("  tag: \"1\"\n")),
                false,
                "no digest key",
            ),
            // global.imageRegistry set, unparseable reference
            (
                "global: {imageRegistry: m}\nimage:\n  repository: Nginx\n  tag: \"1\"\n".into(),
                true,
                GLOBAL_REGISTRY,
            ),
        ];
        for (t, tag_digest, reason) in rows {
            let got = discover(&t, tag_digest).unwrap();
            assert!(
                matches!(&got[..], [ValuesTarget::Skip { reason: r, .. }] if *r == reason),
                "{t:?}: {got:?}"
            );
        }
    }

    // ---- T11: anchored values and merge keys (D152) ----

    /// The H3 skips of `text` as `(reason, reference)`.
    fn map_skips(text: &str) -> Vec<(&'static str, String)> {
        found(text)
            .into_iter()
            .map(|t| match t {
                ValuesTarget::Skip {
                    reason, reference, ..
                } => (reason, reference),
                ValuesTarget::Map(m) => ("map", m.reference),
                ValuesTarget::Inline { value, .. } => ("inline", value),
            })
            .collect()
    }

    /// Final review L1: an image-key value that YAML's core schema resolves
    /// to a bool, an integer or a float is no reference: no row, as a null
    /// (`overwritePluginsFromImage: true`). Quoted or spelled otherwise it
    /// is a string; a map field keeps its plain number (D139).
    #[test]
    fn non_string_image_values_have_no_row() {
        for t in [
            "overwritePluginsFromImage: true\n",
            "alwaysPullImage: false\n",
            "useStandaloneImage: True\nimage: FALSE\n",
            "image: 3\nl:\n  - image: -12\n  - image: +7\n",
            "image: 0x1F\nf: {image: 0o17}\n",
            "image: 1.5\n---\nimage: .5\n---\nimage: 1e3\n---\nimage: -2.E-3\n",
            "image: -.inf\n---\nimage: .NaN\n",
        ] {
            assert_eq!(found(t), vec![], "{t:?}");
        }
        for t in [
            "image: \"true\"\n",
            "image: 'false'\n",
            "image: yes\n",
            "image: true1\n",
            "image: 1.2.3\n",
            "image: 0x\n",
            "image: inf\n",
            "image: 1e\n",
            "image: .\n",
        ] {
            let got = map_skips(t);
            assert_eq!(got.len(), 1, "{t:?}: {got:?}");
        }
        let t = "image:\n  repository: nginx\n  tag: 1.20\n";
        assert_eq!(map_skips(t), [("map", "nginx:1.20".to_string())]);
    }

    /// Final review M1: a template on a continuation line of a field or an
    /// image string, or on the line after an empty digest key, is part of
    /// that value: `templated`, never written. A template line at the
    /// fields' indent is structure.
    #[test]
    fn template_continuation_is_templated() {
        let rows = [
            (
                "image:\n  repository: nginx\n  tag: 1.25\n    {{ .Values.suffix }}\n",
                "templated",
            ),
            (
                "image:\n  repository: nginx\n  tag: \"1.25\"\n  digest:\n    {{ .Values.d }}\n",
                "templated",
            ),
            ("image: nginx:1.25\n  {{ .Values.suffix }}\n", "templated"),
            (
                "image:\n  repository: nginx\n  tag: 1.25\n  {{- if .X }}\n  pullPolicy: Always\n  {{- end }}\n",
                "map",
            ),
        ];
        for (t, reason) in rows {
            let got = map_skips(t);
            assert_eq!(got.len(), 1, "{t:?}: {got:?}");
            assert_eq!(got[0].0, reason, "{t:?}: {got:?}");
        }
    }

    const ANCHORED: &str = "anchored value";

    /// §D M23b: a written field with an alias, an anchor on the map itself.
    #[test]
    fn anchored_value_table() {
        let app = "image: &img {repository: org/app, tag: \"1\"}\n";
        let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
            // the map's own anchor with a merge user: app is anchored, worker has a merge key
            (
                format!("{app}worker: {{image: {{<<: *img, repository: org/worker}}}}\n"),
                vec![(ANCHORED, "org/app:1"), ("merge key", "org/worker")],
            ),
            // a plain alias to the map renders the same image: fail-safe
            (format!("{app}other: *img\n"), vec![(ANCHORED, "org/app:1")]),
            // the tag's anchor, used by another map
            (
                "app: {image: {repository: org/app, tag: &v \"1.4.2\"}}\nworker: {image: {repository: org/worker, tag: *v}}\n".into(),
                vec![(ANCHORED, "org/app:1.4.2"), ("alias or tag", "org/worker:*v")],
            ),
            // the alias in a sequence or under any other key
            (
                "a: {image: {repository: org/app, tag: &v \"1\"}}\nl:\n  - *v\n".into(),
                vec![(ANCHORED, "org/app:1")],
            ),
            (
                "a: {image: {repository: org/app, tag: &v \"1\"}}\nk: {n: *v}\n".into(),
                vec![(ANCHORED, "org/app:1")],
            ),
            // the version field is the written tag field
            (
                "image: {repository: org/app, version: &v \"1\"}\nk: *v\n".into(),
                vec![(ANCHORED, "org/app:1")],
            ),
            // digest and sha tokens
            (
                format!("{}k: *d\n", with_tag("  digest: &d \"\"\n")),
                vec![(ANCHORED, "nginx:1.25")],
            ),
            (
                format!("{}k: *s\n", with_tag("  sha: &s \"\"\n")),
                vec![(ANCHORED, "nginx:1.25")],
            ),
            // an anchored null has no insertion point, with or without an alias
            (with_tag("  digest: &d\n"), vec![(ANCHORED, "nginx:1.25")]),
            (with_tag("  sha: &s\n"), vec![(ANCHORED, "nginx:1.25")]),
            (
                format!("{}k: *d\n", with_tag("  digest: &d\n")),
                vec![(ANCHORED, "nginx:1.25")],
            ),
            (
                "image: {repository: nginx, tag: \"1.25\", digest: &d}\n".into(),
                vec![(ANCHORED, "nginx:1.25")],
            ),
            // an anchor with no alias is written around, not skipped
            ("image: &img {repository: org/app, tag: \"1\"}\n".into(), vec![("map", "org/app:1")]),
            (nginx("  tag: &v \"1.25\"\n"), vec![("map", "nginx:1.25")]),
            (with_tag("  digest: &d \"\"\n"), vec![("map", "nginx:1.25")]),
            // two documents each define `&v`; the alias is in the second only
            (
                "image:\n  repository: a\n  tag: &v \"1\"\n---\nimage:\n  repository: b\n  tag: &v \"2\"\nx: *v\n".into(),
                vec![("map", "a:1"), (ANCHORED, "b:2")],
            ),
            // an anchor on an ancestor needs no rule
            (
                "app: &a\n  image: {repository: org/app, tag: \"1\"}\nother: *a\n".into(),
                vec![("map", "org/app:1")],
            ),
        ];
        for (t, want) in rows {
            let want: Vec<_> = want.into_iter().map(|(r, f)| (r, f.to_string())).collect();
            assert_eq!(map_skips(&t), want, "{t:?}");
        }
        // an anchored tag without an alias keeps its anchor in the field
        let got = found(&nginx("  tag: &v \"1.25\"\n"));
        assert!(
            matches!(&got[..], [ValuesTarget::Map(m)] if m.tag.anchor.is_some()),
            "{got:?}"
        );
    }

    /// §D M23c: a `<<` key in the image map itself.
    #[test]
    fn merge_key_table() {
        let base = "base: &base {registry: r}\n";
        let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
            (
                format!("{base}image: {{<<: *base, repository: x, tag: \"1\"}}\n"),
                vec![("merge key", "x:1")],
            ),
            (
                "image: {<<: {registry: r}, repository: x, tag: \"1\"}\n".into(),
                vec![("merge key", "x:1")],
            ),
            (
                "a: &a {registry: r}\nb: &b {tag: \"2\"}\nimage: {<<: [*a, *b], repository: x}\n"
                    .to_string(),
                vec![("merge key", "x")],
            ),
            (
                format!("{base}image:\n  <<: *base\n  repository: x\n  tag: \"1\"\n"),
                vec![("merge key", "x:1")],
            ),
            (
                format!("{base}image:\n  repository: x\n  tag: \"1\"\n  <<: *base\n"),
                vec![("merge key", "x:1")],
            ),
            // `<<` in a sibling map, or above the image key: this map is untouched
            (
                format!("{base}other: {{<<: *base}}\nimage: {{repository: x, tag: \"1\"}}\n"),
                vec![("map", "x:1")],
            ),
            (
                format!("{base}app:\n  <<: *base\n  image: {{repository: x, tag: \"1\"}}\n"),
                vec![("map", "x:1")],
            ),
        ];
        for (t, want) in rows {
            let want: Vec<_> = want.into_iter().map(|(r, f)| (r, f.to_string())).collect();
            assert_eq!(map_skips(&t), want, "{t:?}");
        }
    }

    /// Final review L2: an image map whose repository can only come from a
    /// `<<` merge key is `merge key`, at its first own field; a map with no
    /// own field has no position: no row (README). Without `<<`, a map
    /// without repository has no row (M25).
    #[test]
    fn merge_key_supplies_the_repository() {
        let base = "base: &b {repository: nginx, tag: \"1\"}\n";
        let t = format!("{base}image: {{<<: *b, tag: \"2\"}}\n");
        assert_eq!(
            found(&t),
            vec![skip(&t, "\"2\"", ":2", ":2", "merge key")],
            "{t:?}"
        );
        let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
            (
                format!("{base}image:\n  <<: *b\n  registry: r\n  tag: \"2\"\n"),
                vec![("merge key", "r:2")],
            ),
            (
                format!("{base}image:\n  <<: *b\n  tag: \"{{{{ .x }}}}\"\n"),
                vec![("templated", ":{{ .x }}")],
            ),
            (format!("{base}image:\n  <<: *b\n"), vec![]),
            (format!("{base}image:\n  <<: *b\n  repository: ~\n"), vec![]),
            ("image: {tag: \"2\"}\n".to_string(), vec![]),
        ];
        for (t, want) in rows {
            let want: Vec<_> = want.into_iter().map(|(r, f)| (r, f.to_string())).collect();
            assert_eq!(map_skips(&t), want, "{t:?}");
        }
    }

    const DUPLICATE: &str = "duplicate key";

    /// T20 review M2: Helm keeps the LAST of duplicate keys (helm/helm#4107),
    /// so a pin of the first would be a false `pinned`/`ok`: an image key
    /// with two values in one mapping, or an image map with a field twice,
    /// is skipped.
    #[test]
    fn duplicate_key_table() {
        let d = format!("sha256:{}", hex('a'));
        let with_d = format!("nginx:1.25@{d}");
        let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
            // a map field twice (the reference shows the first of each)
            (
                "image: {repository: nginx, tag: \"1.25\", tag: latest}\n".into(),
                vec![(DUPLICATE, "nginx:1.25")],
            ),
            (
                "image:\n  repository: a\n  repository: b\n  tag: \"1\"\n".into(),
                vec![(DUPLICATE, "a:1")],
            ),
            (
                "image:\n  registry: r.io\n  registry: s.io\n  repository: a\n  tag: \"1\"\n"
                    .into(),
                vec![(DUPLICATE, "r.io/a:1")],
            ),
            (
                nginx("  version: \"1\"\n  version: \"2\"\n"),
                vec![(DUPLICATE, "nginx:1")],
            ),
            (
                with_tag(&format!("  digest: {d}\n  digest: \"\"\n")),
                vec![(DUPLICATE, &with_d)],
            ),
            (
                with_tag("  sha: \"\"\n  sha: \"\"\n"),
                vec![(DUPLICATE, "nginx:1.25")],
            ),
            // an image key twice in one mapping: string, map, either order
            (
                "image: nginx:1.25\nimage: nginx:latest\n".into(),
                vec![(DUPLICATE, "nginx:1.25"), (DUPLICATE, "nginx:latest")],
            ),
            (
                "image: nginx:1.25\nimage:\n  repository: nginx\n  tag: latest\n".into(),
                vec![(DUPLICATE, "nginx:1.25"), (DUPLICATE, "nginx:latest")],
            ),
            (
                "image: {repository: a, tag: \"1\"}\nimage: {repository: b, tag: \"2\"}\n".into(),
                vec![(DUPLICATE, "a:1"), (DUPLICATE, "b:2")],
            ),
            (
                "x:\n  image: {repository: a, tag: \"1\"}\n  image: nginx:1.25\n".into(),
                vec![(DUPLICATE, "a:1"), (DUPLICATE, "nginx:1.25")],
            ),
            // a null, an alias, another map shape as the other value
            (
                "image:\nimage: nginx:1.25\n".into(),
                vec![(DUPLICATE, "nginx:1.25")],
            ),
            (
                "r: &r x:1\nimage: nginx:1.25\nimage: *r\n".into(),
                vec![(DUPLICATE, "nginx:1.25")],
            ),
            (
                "image: {repository: a, tag: \"1\"}\nimage: {name: b}\n".into(),
                vec![(DUPLICATE, "a:1")],
            ),
            // templated comes first (\u{a7}F.7)
            (
                "image: \"{{ .x }}\"\nimage: nginx:1.25\n".into(),
                vec![("templated", "{{ .x }}"), (DUPLICATE, "nginx:1.25")],
            ),
            // no duplicate: other mappings, sequence items, documents, `tag` and `version`
            (
                "a: {image: x:1}\nb: {image: y:2}\n".into(),
                vec![("inline", "x:1"), ("inline", "y:2")],
            ),
            (
                "l:\n  - image: x:1\n  - image: y:2\n".into(),
                vec![("inline", "x:1"), ("inline", "y:2")],
            ),
            (
                "image: x:1\n---\nimage: {repository: y, tag: \"2\"}\n".into(),
                vec![("inline", "x:1"), ("map", "y:2")],
            ),
            (
                "image: {repository: a, tag: \"1\"}\ninitImage: {repository: a, tag: \"1\"}\n"
                    .into(),
                vec![("map", "a:1"), ("map", "a:1")],
            ),
            (
                nginx("  version: \"2\"\n  tag: \"1\"\n"),
                vec![("map", "nginx:1")],
            ),
        ];
        for (t, want) in rows {
            let want: Vec<_> = want.into_iter().map(|(r, f)| (r, f.to_string())).collect();
            assert_eq!(map_skips(&t), want, "{t:?}");
        }
    }

    /// Linear (T20 review M1): `x: {<<: {<<: … {k0: 1, …}}}` registers each
    /// `<<` map in one step per path segment, not one path formatting per
    /// `<<` segment of every node (the review's 40 KB shape, 250 levels, took
    /// 7.6 s in release). Also ≈ 200 KB at 50 levels. The work runs on a
    /// thread so a quadratic one fails after the bound instead of after
    /// minutes. The bound is 20 s: linear takes ≈ 1.6 s of CPU (the 250-level
    /// shape, 12 000 keys ≈ 120 KB), so load does not reach it; the quadratic
    /// one takes ≈ 98 s of CPU there (debug build), ≈ 5 times the bound.
    #[test]
    fn merge_scan_is_linear() {
        for (depth, keys, size) in [(250, 12_000, 100_000), (50, 20_000, 200_000)] {
            let keys: Vec<String> = (0..keys).map(|i| format!("k{i}: 1")).collect();
            let t = format!(
                "x: {}{{{}}}{}\n",
                "{<<: ".repeat(depth),
                keys.join(", "),
                "}".repeat(depth)
            );
            assert!(t.len() > size, "{}", t.len());
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(discover(&t, true).map(|v| v.len()));
            });
            let got = rx
                .recv_timeout(std::time::Duration::from_secs(20))
                .unwrap_or_else(|_| panic!("depth {depth}: not done within 20 s"));
            assert_eq!(got, Ok(0));
        }
    }
}

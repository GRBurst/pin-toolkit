//! Properties of every fixture run (§G.7, P-byte-exact, P-idempotent,
//! P-rescan, P-closure): checked against `yaml::scan` and the written file,
//! not against `discover`. The registry is the fake of `common`.
mod common;

use std::collections::HashSet;
use std::path::Path;

use common::*;
use pin_core::edit::Splice;
use pin_core::plugin::{Finding, Plugin};
use pin_core::report::Status;
use pin_core::yaml::{self, Node, PathSeg, ScalarRef, ScanOpts, Style};
use pin_helm::values::{DigestForm, DigestSlot, FIELDS, ImageMap, ValuesTarget, Write};
use pin_helm::{Helm, HelmTarget, KINDS};

fn scan(text: &str) -> Vec<Node> {
    yaml::scan(
        text,
        ScanOpts {
            mask_templates: true,
        },
    )
    .unwrap_or_else(|e| panic!("does not re-scan: {e:?}\n{text}"))
}

fn scalars(text: &str) -> (Vec<ScalarRef>, usize) {
    let nodes = scan(text);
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

/// The edits of the pinned/updated findings, in byte order.
fn edits_of(findings: &[Finding]) -> Vec<Splice> {
    let mut v: Vec<Splice> = findings
        .iter()
        .filter(|f| matches!(f.status, Status::Pinned | Status::Updated))
        .flat_map(|f| f.edits.clone())
        .collect();
    v.sort_by_key(|e| (e.start, e.end));
    v
}

/// `new` is `old` with `edits` and nothing else: the bytes outside the
/// edits are identical (walked with the edit texts, not with `apply`), and
/// every edit replaces exactly one scalar token or inserts after a `:`.
fn byte_exact(old: &str, new: &str, edits: &[Splice]) -> Result<(), String> {
    let (mut o, mut n) = (0, 0);
    for e in edits {
        let gap = &old[o..e.start];
        if !new[n..].starts_with(gap) {
            return Err(format!("bytes before the edit at {} differ", e.start));
        }
        n += gap.len();
        if !new[n..].starts_with(&e.text) {
            return Err(format!("the edit at {} is not in the output", e.start));
        }
        n += e.text.len();
        o = e.end;
    }
    if new[n..] != old[o..] {
        return Err("the bytes after the last edit differ".to_string());
    }
    let tokens: HashSet<(usize, usize)> = scalars(old)
        .0
        .iter()
        .map(|s| (s.span.start, s.span.end))
        .collect();
    for e in edits {
        let fine = if e.start == e.end {
            let rest = old[e.start..].lines().next().unwrap_or("").trim_start();
            old[..e.start].ends_with(':') && (rest.is_empty() || rest.starts_with('#'))
        } else {
            tokens.contains(&(e.start, e.end))
        };
        if !fine {
            return Err(format!("the edit {}..{} is not one token", e.start, e.end));
        }
    }
    Ok(())
}

async fn run_all(reg: &Registry, tag: &str) -> Vec<(Fixture, Run)> {
    let mut out = Vec::new();
    for fx in fixtures() {
        let run = reg.run(tag, fx.stem, fx.mode, &fx.text).await;
        let failed: Vec<_> = run
            .rows
            .iter()
            .filter(|r| r.status == Status::Unresolved)
            .collect();
        assert!(
            failed.is_empty(),
            "{}: the fake resolves every fixture: {failed:?}",
            fx.stem
        );
        out.push((fx, run));
    }
    out
}

/// P-byte-exact: only the pinned/updated tokens change.
#[tokio::test]
async fn byte_exact_over_all_fixtures() {
    let reg = Registry::start().await;
    for (fx, run) in run_all(&reg, "bytes").await {
        let edits = edits_of(&run.findings);
        assert!(!edits.is_empty(), "{}: nothing pinned", fx.stem);
        byte_exact(&run.before, &run.after, &edits).unwrap_or_else(|e| panic!("{}: {e}", fx.stem));
    }
}

/// The checker fails where it should: a changed byte outside the edits, a
/// changed edit text, an edit that swallows more than its token.
#[tokio::test]
async fn checker_rejects_flipped_byte() {
    let reg = Registry::start().await;
    let fx = &fixtures()[0];
    let run = reg.run("flip", fx.stem, fx.mode, &fx.text).await;
    let edits = edits_of(&run.findings);
    assert_eq!(byte_exact(&run.before, &run.after, &edits), Ok(()));
    assert!(edits[0].start > 0, "the first byte lies outside every edit");
    let mut bytes = run.after.clone().into_bytes();
    bytes[0] ^= 1;
    let flipped = String::from_utf8(bytes).unwrap();
    assert!(byte_exact(&run.before, &flipped, &edits).is_err());
    let at = run.after.find(&edits[0].text).unwrap() + 1;
    let mut bytes = run.after.clone().into_bytes();
    bytes[at] ^= 1;
    let inside = String::from_utf8(bytes).unwrap();
    assert!(byte_exact(&run.before, &inside, &edits).is_err());
    // the same output, but the first edit claims one byte more than its token
    let mut wide = edits.clone();
    wide[0].end += 1;
    assert!(byte_exact(&run.before, &run.after, &wide).is_err());
}

/// P-idempotent: a second run changes nothing and pins nothing.
#[tokio::test]
async fn idempotent_over_all_fixtures() {
    let reg = Registry::start().await;
    for (fx, run) in run_all(&reg, "once").await {
        let again = reg.run("twice", fx.stem, fx.mode, &run.after).await;
        assert_eq!(again.rows.len(), run.rows.len(), "{}", fx.stem);
        // what was written is now current; every other row is as it was
        for (first, second) in run.rows.iter().zip(&again.rows) {
            let was_written = matches!(first.status, Status::Pinned | Status::Updated);
            let (status, reason) = match was_written {
                true => (Status::Ok, None),
                false => (first.status, first.reason.as_ref()),
            };
            assert_eq!(
                (second.status, second.reason.as_ref()),
                (status, reason),
                "{}:{}",
                fx.stem,
                first.line
            );
        }
        assert_eq!(again.after, run.after, "{}", fx.stem);
    }
}

/// The value a decoded scalar of a quoted token has: `"x"` / `'x'` → `x`.
fn unquote(token: &str) -> &str {
    match token.as_bytes().first() {
        Some(b'"' | b'\'') => &token[1..token.len() - 1],
        _ => token,
    }
}

/// What a re-scan must show of one written map: `(tag, digest key)` as
/// `(before span, value, quoted)`.
struct Written {
    tag: Option<(ScalarRef, String)>,
    digest: Option<(ScalarRef, String, bool)>,
}

fn written_map(before: &[ScalarRef], m: &ImageMap, f: &Finding) -> Written {
    let new_ref = f.new.as_deref().expect("a written map has a new reference");
    let (head, digest) = new_ref.rsplit_once('@').expect("a digest");
    let tag = head.rsplit_once(':').expect("a tag").1;
    let find = |pred: &dyn Fn(&ScalarRef) -> bool| before.iter().find(|s| pred(s)).unwrap().clone();
    let tag_scalar = find(&|s| s.span == m.tag.span);
    match &m.write {
        Write::Tag => Written {
            tag: Some((tag_scalar, format!("{tag}@{digest}"))),
            digest: None,
        },
        Write::DigestKey(slot, form) => {
            let value = match form {
                DigestForm::Prefixed => digest.to_string(),
                DigestForm::BareHex => digest.strip_prefix("sha256:").unwrap().to_string(),
            };
            let scalar = match slot {
                DigestSlot::Token(t) => find(&|s| s.span == t.span),
                DigestSlot::Insert { at } => find(&|s| s.insert_at == Some(*at)),
            };
            Written {
                // the tag is written on `--update` only, never with an `@`
                tag: (f.status == Status::Updated).then(|| (tag_scalar, tag.to_string())),
                digest: Some((scalar, value, *form == DigestForm::BareHex)),
            }
        }
    }
}

/// P-rescan: the written file parses; a scalar that was written decodes to
/// what the row says (an H2 string: its `new`; an H3 tag/digest/sha: as
/// `map_edit_rescans`), in a quoted style where we chose it; every other
/// scalar keeps (path, value, style).
#[tokio::test]
async fn rescan_over_all_fixtures() {
    let reg = Registry::start().await;
    for (fx, run) in run_all(&reg, "rescan").await {
        let ((before, n_before), (after, n_after)) = (scalars(&run.before), scalars(&run.after));
        assert_eq!(
            (before.len(), n_before),
            (after.len(), n_after),
            "{}",
            fx.stem
        );
        // expected value and "must not be plain" per written scalar (by index)
        let mut expected: Vec<(usize, String, bool)> = Vec::new();
        let index = |s: &ScalarRef| {
            before
                .iter()
                .position(|b| b.span == s.span && b.insert_at == s.insert_at)
                .unwrap()
        };
        let targets = Helm
            .scan(Path::new("values.yaml"), &run.before, &selection().kinds)
            .unwrap();
        assert_eq!(targets.len(), run.findings.len(), "{}", fx.stem);
        for (t, f) in targets.iter().zip(&run.findings) {
            let HelmTarget::Values(t) = t else {
                panic!("{t:?}")
            };
            if !matches!(f.status, Status::Pinned | Status::Updated) {
                continue;
            }
            match t {
                ValuesTarget::Inline { start, end, .. } => {
                    let s = before
                        .iter()
                        .position(|b| b.span == (*start..*end))
                        .unwrap();
                    let new = f.new.as_deref().unwrap();
                    expected.push((s, unquote(new).to_string(), false));
                }
                ValuesTarget::Map(m) => {
                    let w = written_map(&before, m, f);
                    if let Some((s, v)) = w.tag {
                        expected.push((index(&s), v, true));
                    }
                    if let Some((s, v, bare)) = w.digest {
                        expected.push((index(&s), v, bare));
                    }
                }
                ValuesTarget::Skip { .. } => unreachable!("a skip is neither pinned nor updated"),
            }
        }
        for (i, (b, a)) in before.iter().zip(&after).enumerate() {
            assert_eq!(b.path, a.path, "{}", fx.stem);
            match expected.iter().find(|(j, ..)| *j == i) {
                Some((_, value, not_plain)) => {
                    assert_eq!(&a.value, value, "{}: {:?}", fx.stem, a.path);
                    assert!(
                        !(*not_plain && a.style == Style::Plain),
                        "{}: {:?}",
                        fx.stem,
                        a.path
                    );
                }
                None => assert_eq!(
                    (&a.value, a.style),
                    (&b.value, b.style),
                    "{}: {:?} changed",
                    fx.stem,
                    b.path
                ),
            }
        }
        // a plain H2 token or an H3 `digest:` token may keep its style; the
        // rows say how many scalars were written
        let written: usize = run
            .findings
            .iter()
            .filter(|f| matches!(f.status, Status::Pinned | Status::Updated))
            .map(|f| f.edits.len())
            .sum();
        assert_eq!(written, expected.len(), "{}", fx.stem);
    }
}

/// P-helm (final review M1): Helm reads a values file unmasked; a fixture
/// that parses so is still plain YAML after the run (the masked re-scan
/// alone cannot see a template line left below a written scalar).
#[tokio::test]
async fn unmasked_parse_survives_over_all_fixtures() {
    let reg = Registry::start().await;
    let mut checked = Vec::new();
    for (fx, run) in run_all(&reg, "unmasked").await {
        if yaml::scan(&run.before, ScanOpts::default()).is_err() {
            continue;
        }
        if let Err(e) = yaml::scan(&run.after, ScanOpts::default()) {
            panic!(
                "{}: the written file does not parse unmasked: {e:?}\n{}",
                fx.stem, run.after
            );
        }
        checked.push(fx.stem);
    }
    assert!(checked.contains(&"continued"), "{checked:?}");
}

/// CRLF bytes survive: every line break is still `\r\n`, none is added.
#[tokio::test]
async fn crlf_preserved() {
    let reg = Registry::start().await;
    let fx = fixtures().into_iter().find(|f| f.stem == "crlf").unwrap();
    assert!(fx.text.contains("\r\n") && !fx.text.replace("\r\n", "").contains('\n'));
    let run = reg.run("crlf", fx.stem, fx.mode, &fx.text).await;
    assert!(
        run.rows.iter().all(|r| r.status == Status::Pinned),
        "{:?}",
        run.rows
    );
    assert_eq!(
        run.after.matches("\r\n").count(),
        fx.text.matches("\r\n").count()
    );
    assert!(
        !run.after.replace("\r\n", "").contains('\n'),
        "a bare LF appeared"
    );
    assert_eq!(
        run.after.matches('\r').count(),
        fx.text.matches('\r').count()
    );
}

/// P-closure: the targets of a text, found from `yaml::scan` alone — an
/// image-key scalar with a non-null value, a repository under an image key —
/// as the (0-based) lines the rows must sit on.
fn target_lines(text: &str) -> Vec<usize> {
    let image_key = |k: &str| {
        k.len() >= 5
            && k.is_char_boundary(k.len() - 5)
            && k[k.len() - 5..].eq_ignore_ascii_case("image")
    };
    let null = |s: &ScalarRef| {
        !s.templated
            && (s.value.is_empty()
                || (s.style == Style::Plain
                    && ["~", "null", "Null", "NULL"].contains(&s.value.as_str())))
    };
    let mut lines = Vec::new();
    for s in scalars(text).0 {
        let ends_in = |n: usize| match s.path.len().checked_sub(n).map(|i| &s.path[i]) {
            Some(PathSeg::Key(k)) => Some(k.as_str()),
            _ => None,
        };
        let (last, parent) = (ends_in(1), ends_in(2));
        let h3_field = last.is_some_and(|f| FIELDS.contains(&f)) && parent.is_some_and(image_key);
        if last.is_some_and(image_key) && !h3_field && !null(&s) {
            lines.push(s.line); // an H2 string
        }
        if last == Some("repository") && parent.is_some_and(image_key) && !null(&s) {
            lines.push(s.line); // an H3 map
        }
    }
    lines.sort();
    lines
}

/// P-closure: exactly one row per target, on its line (k targets on one
/// line, k rows); every row belongs to a target.
#[tokio::test]
async fn closure_over_all_fixtures() {
    let reg = Registry::start().await;
    for (fx, run) in run_all(&reg, "closure").await {
        let mut rows: Vec<usize> = run.rows.iter().map(|r| r.line - 1).collect();
        rows.sort();
        assert_eq!(rows, target_lines(&fx.text), "{}", fx.stem);
        assert!(rows.len() >= 4, "{}: {rows:?}", fx.stem);
    }
    // two targets on one line are two rows on it
    let text = "both: {image: a:1, sidecarImage: b:1}\n";
    assert_eq!(target_lines(text), [0, 0]);
    let rows = reg.plan(text, &selection()).await;
    assert_eq!(rows.iter().map(|f| f.line).collect::<Vec<_>>(), [0, 0]);
    assert_eq!(KINDS.len(), 2);
}

/// D217, VD56: a row is skipped or unresolved iff it carries a reason class.
#[tokio::test]
async fn every_skip_has_a_class() {
    let reg = Registry::start().await;
    for (fx, run) in run_all(&reg, "class").await {
        for r in &run.rows {
            let skip = matches!(r.status, Status::Skipped | Status::Unresolved);
            assert_eq!(skip, r.reason_class.is_some(), "{}: {r:?}", fx.stem);
        }
    }
}

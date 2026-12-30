//! Policy of `helm-oci` targets (C5, D90–D97): reference identity and the
//! no-request outcomes, then `decide_chart` and the edits.

use pin_core::edit::{Splice, apply, requote};
use pin_core::oci::chart::{is_helm_exact, tag_of, version_of};
use pin_core::oci::{ChartDecision, ChartRef, decide_chart, decide_chart_pin, decide_chart_range};
use pin_core::plugin::{Finding, Source};
use pin_core::policy::{Location, Style, Where};
use pin_core::report::{Notice, ReasonClass, Skip, Status};
use pin_core::run::Ctx;
use pin_core::ver::semver::Constraint;
use pin_core::yaml::{self, Node, ScalarRef, ScanOpts};

use crate::discover::PinTarget;
use crate::policy::{Done, base, with};
use crate::{HELM_OCI, ID};

/// The `reference` and `ignore` key of a chart: `oci://host/repo[:version]`
/// with the version from `--version` or the ref tag (D95); the value as
/// written when it does not parse.
pub(crate) fn reference(value: &str, version: Option<&str>) -> String {
    match ChartRef::parse(value) {
        Ok(c) => c.canonical(version.or(c.tag.as_deref()).map(version_of).as_deref()),
        Err(_) => value.to_string(),
    }
}

fn templated(s: &str) -> bool {
    s.contains(['$', '`'])
}

/// A helm chart target → its row (§F.10). Outcomes that need no request
/// come first, in the order of the behaviour table.
pub(crate) async fn resolve(ctx: &Ctx, src: &Source<'_>, t: &PinTarget) -> Finding {
    let mut f = base(src, t, HELM_OCI);
    let PinTarget::HelmOci {
        value,
        version,
        devel,
        skip,
        ..
    } = t
    else {
        return f.unresolved(Skip::new(ReasonClass::Error, "not a helm target"));
    };
    let ver = version.as_ref().map(|v| v.value.as_str());
    f.reference = reference(value, ver);
    if let Some(why) = skip {
        return f.skipped(Skip::new(ReasonClass::Policy, why.clone()));
    }
    if templated(value) || ver.is_some_and(templated) {
        return f.skipped(Skip::new(ReasonClass::Policy, "templated reference"));
    }
    let Ok(c) = ChartRef::parse(value) else {
        return f.skipped(Skip::new(ReasonClass::Policy, "unparseable reference"));
    };
    // D208: the policy first, once the location is known.
    let d = ctx
        .decide_at(
            (&src.display, t.line()),
            ID,
            HELM_OCI,
            Where::Literal,
            Some(&Location::chart(&c)),
        )
        .await;
    if d.style == Style::Off {
        return f.skipped(Skip::new(
            ReasonClass::Off,
            format!("pinning off by {}", d.rule),
        ));
    }
    if let (Some(tag), Some(v)) = (c.tag.as_deref(), ver)
        && tag != v
    {
        return f.skipped(Skip::new(
            ReasonClass::Policy,
            format!("chart tag {tag} and --version {v} differ"),
        ));
    }
    if *devel && c.tag.is_none() && ver.is_none() && c.digest.is_none() {
        return f.skipped(Skip::new(ReasonClass::Policy, "--devel without --version"));
    }
    let wanted = ver.map(str::to_string).or(c.tag.as_deref().map(version_of));
    if let Some(v) = wanted.filter(|v| !is_helm_exact(v)) {
        // D742: a range is resolved iff `--version` can be rewritten and the
        // chart word names no version of its own.
        let editable = version.as_ref().is_some_and(|t| t.span.is_some());
        let free = editable && c.tag.is_none() && c.digest.is_none();
        let Some(range) = free.then(|| Constraint::parse(&v)).flatten() else {
            return f.skipped(Skip::new(ReasonClass::Policy, format!("version range {v}")));
        };
        return match decide_chart_range(ctx, &c, &range).await {
            Err(s) => f.unresolved(s),
            Ok((p, digest)) => {
                let new = ChartRef {
                    digest: Some(digest),
                    ..c
                };
                written(f, src, t, &new, Done::Pinned, Some((v, p)))
            }
        };
    }
    let tag = c.tag.clone().or(ver.map(tag_of));
    // L1: an update needs the `--version` token; without a span the row is
    // pinned as without `--update`, and the reason says the update was not
    // applied.
    let unfixed = version.as_ref().is_some_and(|v| v.span.is_none());
    let decided = if unfixed {
        decide_chart_pin(ctx, &c, tag.as_deref(), &d).await
    } else {
        decide_chart(ctx, &c, tag.as_deref(), &d).await
    };
    let stuck = d.update.enabled && unfixed;
    match decided {
        Err(s) => f.unresolved(s),
        Ok(ChartDecision::Current) => with(f, Done::Ok, None),
        Ok(ChartDecision::Skip(s)) => f.skipped(s),
        Ok(ChartDecision::Pin { tag, digest, note }) => {
            let new = ChartRef {
                tag: tag.or(c.tag.clone()),
                digest: Some(digest),
                ..c
            };
            stuck_note(
                noted(written(f, src, t, &new, Done::Pinned, None), note),
                stuck,
            )
        }
        Ok(ChartDecision::Update {
            version: p,
            digest,
            note,
        }) => {
            let new = ChartRef {
                tag: c.tag.as_ref().map(|_| tag_of(&p)),
                digest: Some(digest),
                ..c
            };
            let old = ver.unwrap_or_default().to_string();
            let f = written(f, src, t, &new, Done::Updated, ver.map(|_| (old, p)));
            noted(f, note)
        }
    }
}

/// The reason of a `--update` row whose `--version` cannot be edited (L1),
/// added after any moved-tag reason of a pinned row.
const UPDATE_NOT_APPLIED: &str = "update not applied: --version not editable";

fn stuck_note(mut f: Finding, stuck: bool) -> Finding {
    if stuck && matches!(f.status, Status::Pinned) {
        f.reason = Some(match f.reason.take() {
            Some(r) => format!("{r}; {UPDATE_NOT_APPLIED}").into(),
            None => UPDATE_NOT_APPLIED.into(),
        });
    }
    f
}

/// A moved-tag `note` (T23) sets reason and notice of a written finding; it
/// replaces `--version {old} -> {new}` (it says `updated to {p}` and carries
/// the `tag moved: ` marker). A finding `written` refused keeps its reason.
fn noted(mut f: Finding, note: Option<(String, Notice)>) -> Finding {
    if let Some((reason, notice)) = note
        && matches!(f.status, Status::Pinned | Status::Updated)
    {
        f.reason = Some(reason.into());
        f.notice = notice;
    }
    f
}

/// `f` written: the chart word → `new` (quotes kept); on an update the
/// `--version` token → the new version, with reason `--version {old} ->
/// {new}`. Edits are sorted by start. `resolve` never asks for an update
/// whose `--version` token has no span (L1), so that case is internal.
fn written(
    mut f: Finding,
    src: &Source<'_>,
    t: &PinTarget,
    new: &ChartRef,
    status: Done,
    version: Option<(String, String)>,
) -> Finding {
    let PinTarget::HelmOci {
        start,
        end,
        version: tok,
        dec,
        ..
    } = t
    else {
        return f.unresolved(Skip::new(ReasonClass::Error, "not a helm target"));
    };
    let chart = requote(&src.text[*start..*end], &new.to_string());
    let mut edits = vec![Splice::replace(*start, *end, chart.clone())];
    let mut words = vec![(*dec, new.to_string())];
    if let Some((old, p)) = version {
        let Some((vs, ve)) = tok.as_ref().and_then(|v| v.span) else {
            return f.unresolved(Skip::new(
                ReasonClass::Error,
                "internal: --version not editable",
            ));
        };
        edits.push(Splice::replace(vs, ve, requote(&src.text[vs..ve], &p)));
        if let Some(v) = tok {
            words.push((v.dec, p.clone()));
        }
        f.reason = Some(format!("--version {old} -> {p}").into());
    }
    edits.sort_by_key(|e| e.start);
    if guard_edits(src.text, t, &edits, &words).is_err() {
        return f.unresolved(Skip::new(ReasonClass::Error, "internal: unsafe chart edit"));
    }
    f.status = status.into();
    f.edits = edits;
    f.new = Some(chart);
    f
}

/// The decoded words that replace the `dec` ranges of the scalar's value.
type Words = [((usize, usize), String)];

/// First quote character of `s` (`first`) or last, if it is a quote.
fn edge_quote(s: &str, first: bool) -> Option<char> {
    let c = if first {
        s.chars().next()
    } else {
        s.chars().next_back()
    };
    c.filter(|c| matches!(c, '"' | '\''))
}

/// `s` without its quote `q` at the start (`first`) or the end; `None` when
/// `s` does not have it there.
fn strip_quote(s: &str, q: Option<char>, first: bool) -> Option<&str> {
    let Some(q) = q else { return Some(s) };
    if first {
        s.strip_prefix(q)
    } else {
        s.strip_suffix(q)
    }
}

/// (b) Every replacement is `^["']?[A-Za-z0-9._:/@_+-]+["']?$` (`+`: build
/// metadata of a `--version`), with a
/// quote at an end only where the replaced token has the same one.
fn guard_charset(text: &str, edits: &[Splice]) -> Result<(), &'static str> {
    for e in edits {
        let (old, new) = (&text[e.start..e.end], e.text.as_str());
        let (lead, trail) = (edge_quote(new, true), edge_quote(new, false));
        if lead != edge_quote(old, true) || trail != edge_quote(old, false) {
            return Err("quote not copied from the old token");
        }
        let Some(core) = strip_quote(new, lead, true).and_then(|c| strip_quote(c, trail, false))
        else {
            return Err("replacement outside the charset");
        };
        let ok = |c: char| c.is_ascii_alphanumeric() || "._:/@-+".contains(c) || c == '_';
        if core.is_empty() || !core.chars().all(ok) {
            return Err("replacement outside the charset");
        }
    }
    Ok(())
}

/// The scalar of `text` at the place of `old` (same start, path and
/// document).
fn scalar_at(text: &str, old: &ScalarRef) -> Option<ScalarRef> {
    let nodes = yaml::scan(
        text,
        ScanOpts {
            mask_templates: false,
        },
    )
    .ok()?;
    nodes.into_iter().find_map(|n| match n {
        Node::Scalar(s)
            if s.span.start == old.span.start && s.path == old.path && s.doc == old.doc =>
        {
            Some(s)
        }
        _ => None,
    })
}

/// (a) The edited file's scalar decodes to the old value with exactly the
/// `dec` ranges replaced by `words`.
fn guard_rescan(
    text: &str,
    t: &PinTarget,
    edits: &[Splice],
    words: &Words,
) -> Result<(), &'static str> {
    let PinTarget::HelmOci { scalar: old, .. } = t else {
        return Err("not a helm target");
    };
    let new = scalar_at(&apply(text, edits), old).ok_or("scalar changed")?;
    let mut want = old.value.clone();
    let mut ordered: Vec<_> = words.iter().collect();
    ordered.sort_by_key(|((a, _), _)| std::cmp::Reverse(*a));
    for ((a, b), w) in ordered {
        if want.get(*a..*b).is_none() {
            return Err("range outside the scalar");
        }
        want.replace_range(*a..*b, w);
    }
    if new.value == want {
        Ok(())
    } else {
        Err("scalar decodes differently")
    }
}

/// Plan review M2 (a), (b): a charset check, then a YAML re-scan of the
/// edited text. Any failure makes the row `unresolved (internal: unsafe
/// chart edit)`.
fn guard_edits(
    text: &str,
    t: &PinTarget,
    edits: &[Splice],
    words: &Words,
) -> Result<(), &'static str> {
    guard_charset(text, edits)?;
    guard_rescan(text, t, edits, words)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::discover::discover;

    type DecWord = ((usize, usize), String);

    const SHA: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn edit_of(old: &str, new: &str) -> Splice {
        let text = format!("{old}\n");
        Splice::replace(0, text.trim_end().len(), new)
    }

    #[test]
    fn guard_charset_table() {
        let c = "oci://h.io/c";
        let rows: &[(&str, String, bool)] = &[
            (c, format!("{c}@{SHA}"), true),
            (c, format!("{c}:1.1.1_build.5@{SHA}"), true),
            (&format!("\"{c}\""), format!("\"{c}@{SHA}\""), true),
            (&format!("'{c}'"), format!("'{c}@{SHA}'"), true),
            (c, format!("\"{c}@{SHA}\""), false),
            (&format!("\"{c}\""), format!("{c}@{SHA}"), false),
            (&format!("\"{c}\""), format!("'{c}@{SHA}'"), false),
            (c, "oci://h.io/c #x".to_string(), false),
            (c, "oci://h.io/c: x".to_string(), false),
            (c, "a\nb".to_string(), false),
            (c, "{x}".to_string(), false),
            (c, "oci://h.io/c'".to_string(), false),
            (c, String::new(), false),
            (c, "\"\"".to_string(), false),
        ];
        for (old, new, ok) in rows {
            let e = edit_of(old, new);
            let got = guard_charset(&format!("{old}\n"), std::slice::from_ref(&e));
            assert_eq!(got.is_ok(), *ok, "{old:?} -> {new:?}: {got:?}");
            if !ok {
                // the combined guard refuses the edit of the real document too
                let doc = format!("j:\n  script:\n    - helm pull {old}\n");
                let t = discover(&doc).unwrap().remove(0);
                let PinTarget::HelmOci {
                    start, end, dec, ..
                } = &t
                else {
                    panic!("{t:?}");
                };
                let real = [Splice::replace(*start, *end, new.clone())];
                let words = [(*dec, new.trim_matches(['"', '\'']).to_string())];
                assert!(
                    guard_edits(&doc, &t, &real, &words).is_err(),
                    "{old:?} -> {new:?}"
                );
            }
        }
    }

    /// (a) the guard is wired into `written`: a target whose `dec` range is
    /// shifted by one byte makes the row `unresolved (internal: unsafe chart
    /// edit)` with no edits and no new chart.
    #[test]
    fn written_refuses_a_corrupted_target() {
        let text = "j:\n  script:\n    - helm pull oci://h.io/c\n";
        let src = Source::new(Path::new("a.yml"), text);
        let t = discover(text).unwrap().remove(0);
        let new = ChartRef::parse(&format!("oci://h.io/c@{SHA}")).unwrap();
        let good = written(base(&src, &t, HELM_OCI), &src, &t, &new, Done::Pinned, None);
        assert_eq!(good.status, Status::Pinned);
        assert_eq!(good.edits.len(), 1);
        let mut bad = t.clone();
        if let PinTarget::HelmOci { dec, .. } = &mut bad {
            dec.0 += 1;
            dec.1 += 1;
        }
        let f = written(
            base(&src, &bad, HELM_OCI),
            &src,
            &bad,
            &new,
            Done::Pinned,
            None,
        );
        assert_eq!(f.status, Status::Unresolved);
        assert_eq!(f.reason.as_deref(), Some("internal: unsafe chart edit"));
        assert!(f.edits.is_empty());
        assert!(f.new.is_none());
    }

    /// N1: a one-character quote replacement of a quoted token is refused,
    /// not a subtraction underflow.
    #[test]
    fn guard_charset_one_quote_is_refused() {
        let got = guard_charset("\"x\"\n", &[Splice::replace(0, 3, "\"")]);
        assert_eq!(got, Err("replacement outside the charset"));
    }

    /// N6 (o11): `scalar_at` matches the path and the document too.
    #[test]
    fn scalar_at_matches_path_and_doc() {
        let text = "j:\n  script:\n    - helm pull H\nk:\n  script:\n    - helm pull H\n";
        let nodes = yaml::scan(
            text,
            ScanOpts {
                mask_templates: false,
            },
        )
        .unwrap();
        let scalars: Vec<ScalarRef> = nodes
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some(s),
                _ => None,
            })
            .collect();
        let (a, b) = (&scalars[0], &scalars[1]);
        assert_eq!(scalar_at(text, a).as_ref(), Some(a));
        // the same start with another path, or in another document: no match
        let mut moved = a.clone();
        moved.path = b.path.clone();
        moved.span = a.span.clone();
        assert_eq!(scalar_at(text, &moved), None);
        let mut other_doc = a.clone();
        other_doc.doc = 1;
        assert_eq!(scalar_at(text, &other_doc), None);
    }

    /// (b) the charset check alone refuses `~`: the re-scan passes.
    #[test]
    fn guard_charset_alone_refuses_a_row() {
        let doc = "j:\n  script:\n    - helm pull oci://h.io/c\n";
        let (t, edits, words) = pin_of(doc, "oci://h.io/c~x", None);
        assert!(guard_charset(doc, &edits).is_err());
        assert_eq!(guard_rescan(doc, &t, &edits, &words), Ok(()));
        assert!(guard_edits(doc, &t, &edits, &words).is_err());
    }

    /// (c) the re-scan alone refuses a stray `pull` -> `push`: the charset
    /// passes.
    #[test]
    fn guard_rescan_alone_refuses_a_row() {
        let doc = "j:\n  script:\n    - helm pull oci://h.io/c\n";
        let (t, _, _) = pin_of(doc, "oci://h.io/c", None);
        let at = doc.find("pull").unwrap();
        let stray = [Splice::replace(at, at + 4, "push")];
        assert_eq!(guard_charset(doc, &stray), Ok(()));
        assert!(guard_rescan(doc, &t, &stray, &[]).is_err());
        assert!(guard_edits(doc, &t, &stray, &[]).is_err());
    }

    /// The target of the first helm chart in `text`, with the edits and
    /// words of a pin of its chart word to `new` (and its version to `ver`).
    fn pin_of(text: &str, new: &str, ver: Option<&str>) -> (PinTarget, Vec<Splice>, Vec<DecWord>) {
        let t = discover(text).unwrap().remove(0);
        let PinTarget::HelmOci {
            start,
            end,
            version,
            dec,
            ..
        } = &t
        else {
            panic!("{t:?}");
        };
        let mut edits = vec![Splice::replace(
            *start,
            *end,
            requote(&text[*start..*end], new),
        )];
        let mut words = vec![(*dec, new.to_string())];
        if let (Some(v), Some(p)) = (version, ver) {
            let (a, b) = v.span.unwrap();
            edits.push(Splice::replace(a, b, requote(&text[a..b], p)));
            words.push((v.dec, p.to_string()));
        }
        edits.sort_by_key(|e| e.start);
        (t, edits, words)
    }

    #[test]
    fn guard_rescan_table() {
        let c = "oci://h.io/c";
        let new = format!("{c}@{SHA}");
        // the real edits of §D rows 1, 2, 32, 33 pass
        let ok_rows = [
            (
                format!("j:\n  script:\n    - helm install r {c} --version 1.0.0\n"),
                new.clone(),
                None,
            ),
            (
                format!("j:\n  script:\n    - helm template d {c}:1.1.0\n"),
                format!("{c}:1.1.0@{SHA}"),
                None,
            ),
            (
                format!(
                    "j:\n  script:\n    - |\n      helm upgrade --install a \\\n        --version 1.0.0 \\\n        {c}\n"
                ),
                new.clone(),
                Some("1.2.0"),
            ),
            (
                format!("j:\n  script:\n    - >\n      helm template f\n      {c}:1.0.0\n"),
                format!("{c}:1.0.0@{SHA}"),
                None,
            ),
            (
                format!("j:\r\n  script:\r\n    - |\r\n      helm pull \\\r\n        {c}\r\n"),
                new.clone(),
                None,
            ),
            (
                format!("j:\n  script:\n    - 'helm pull {c} --version \"1.0.0\"'\n"),
                new.clone(),
                None,
            ),
            (
                format!("j:\n  script:\n    - \"helm pull {c}\"\n"),
                new.clone(),
                None,
            ),
        ];
        for (text, new, ver) in &ok_rows {
            let (t, edits, words) = pin_of(text, new, *ver);
            assert_eq!(guard_rescan(text, &t, &edits, &words), Ok(()), "{text:?}");
            assert_eq!(guard_edits(text, &t, &edits, &words), Ok(()), "{text:?}");
        }
        // a comment appended to a plain scalar is cut from the decoded value
        let text = format!("j:\n  script:\n    - helm pull {c}\n");
        let (t, edits, words) = pin_of(&text, &format!("{c} #x"), None);
        assert!(guard_rescan(&text, &t, &edits, &words).is_err());
        // a replacement crossing the line break of a literal block
        let text =
            format!("j:\n  script:\n    - |\n      helm pull {c} \\\n        --version 1.0.0\n");
        let (t, _, words) = pin_of(&text, &new, None);
        let start = text.find(c).unwrap();
        let end = text.find("--version").unwrap();
        let cross = [Splice::replace(start, end, format!("{c}@{SHA} "))];
        assert!(guard_rescan(&text, &t, &cross, &words).is_err());
        // `''` in a single-quoted scalar decodes to `'`
        let text = format!("j:\n  script:\n    - 'helm pull {c}'\n");
        let (t, edits, words) = pin_of(&text, &format!("{c}''x"), None);
        assert!(guard_rescan(&text, &t, &edits, &words).is_err());
        // an edit that changes a byte outside the dec ranges
        let text = format!("j:\n  script:\n    - helm pull {c}\n");
        let (t, _, words) = pin_of(&text, &new, None);
        let at = text.find("pull").unwrap();
        let stray = [Splice::replace(at, at + 4, "push")];
        assert!(guard_rescan(&text, &t, &stray, &words).is_err());
    }

    /// T8 (§D.2 H1–H6): the plugin-local rows name their class. Refusals
    /// before any request (`--devel`, a version range) are policy; a
    /// non-helm target and the internal edit refusals are errors.
    #[tokio::test]
    async fn helm_oci_reason_classes() {
        use pin_core::plugin::Source;
        use pin_core::report::ReasonClass;
        use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};

        let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default());

        // `--devel` without `--version`: policy.
        let text = "j:\n  script:\n    - helm install r oci://h.io/c --devel\n";
        let t = discover(text).unwrap().remove(0);
        let src = Source::new(Path::new("a.yml"), text);
        let f = resolve(&ctx, &src, &t).await;
        assert_eq!(f.status, Status::Skipped, "{f:?}");
        assert_eq!(f.reason_class, Some(ReasonClass::Policy), "{f:?}");

        // a version range on a chart with a digest: policy.
        let text =
            format!("j:\n  script:\n    - helm install r oci://h.io/c@{SHA} --version '>=1.0'\n");
        let t = discover(&text).unwrap().remove(0);
        let src = Source::new(Path::new("a.yml"), &text);
        let f = resolve(&ctx, &src, &t).await;
        assert_eq!(f.status, Status::Skipped, "{f:?}");
        assert_eq!(f.reason_class, Some(ReasonClass::Policy), "{f:?}");

        // not a helm target: error.
        let text = "image: alpine:3.20\n";
        let t = discover(text).unwrap().remove(0);
        let src = Source::new(Path::new("a.yml"), text);
        assert!(!matches!(t, PinTarget::HelmOci { .. }), "{t:?}");
        let f = resolve(&ctx, &src, &t).await;
        assert_eq!(f.status, Status::Unresolved, "{f:?}");
        assert_eq!(f.reason_class, Some(ReasonClass::Error), "{f:?}");

        // `internal: --version not editable`: error.
        let text = "j:\n  script:\n    - helm install r oci://h.io/c --version 1.0.0\n";
        let mut t = discover(text).unwrap().remove(0);
        let src = Source::new(Path::new("a.yml"), text);
        if let PinTarget::HelmOci {
            version: Some(v), ..
        } = &mut t
        {
            std::sync::Arc::make_mut(v).span = None;
        }
        let new = ChartRef::parse(&format!("oci://h.io/c@sha256:{}", "a".repeat(64))).unwrap();
        let f = written(
            base(&src, &t, HELM_OCI),
            &src,
            &t,
            &new,
            Done::Updated,
            Some(("1.0.0".into(), "1.1.0".into())),
        );
        assert_eq!(f.status, Status::Unresolved, "{f:?}");
        assert_eq!(
            f.reason.as_deref(),
            Some("internal: --version not editable")
        );
        assert_eq!(f.reason_class, Some(ReasonClass::Error), "{f:?}");
    }
}

//! Script items of a CI file: the decoded-value ↔ file-byte map of a script
//! scalar (M7 §F.8, D88) and the helm chart targets found in it.

use std::ops::Range;
use std::sync::Arc;

use pin_core::text::LineIndex;
use pin_core::yaml::{PathSeg, ScalarRef, Style};

use crate::HELM_OCI;
use crate::discover::{HelmVersion, PinTarget};
use crate::helm_cmd::{Arg, chart_uses, push_destinations};
use crate::shell::{Shape, tokenize};

/// One verified run: `value[dec..dec + len] == text[raw..raw + len]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seg {
    pub dec: usize,
    pub raw: usize,
    pub len: usize,
}

/// Maps byte ranges of a scalar's decoded value back to file bytes, only
/// where the raw bytes equal the decoded ones (verified line by line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScalarMap {
    segs: Vec<Seg>,
}

impl ScalarMap {
    /// Aligns the raw content of `s` with its decoded value line by line.
    /// `Err("escaped script item")`: a `''` in a single-quoted or a `\` in
    /// a double-quoted scalar; `Err("multi-line script item")`: a line that
    /// does not occur in the value in order.
    pub(crate) fn build(text: &str, s: &ScalarRef) -> Result<ScalarMap, &'static str> {
        let (base, content) = match s.style {
            Style::Single | Style::Double => {
                (s.span.start + 1, &text[s.span.start + 1..s.span.end - 1])
            }
            Style::Plain | Style::Block => (s.span.start, &text[s.span.clone()]),
        };
        let escaped = match s.style {
            Style::Single => content.contains("''"),
            Style::Double => content.contains('\\'),
            Style::Plain | Style::Block => false,
        };
        if escaped {
            return Err("escaped script item");
        }
        const BLANKS: [char; 4] = [' ', '\t', '\r', '\n'];
        let mut segs = Vec::new();
        let mut cursor = 0;
        let mut at = base;
        for line in content.split('\n') {
            let lead = line.len() - line.trim_start_matches([' ', '\t', '\r']).len();
            let t = line.trim_matches([' ', '\t', '\r']);
            if !t.is_empty() {
                cursor +=
                    s.value[cursor..].len() - s.value[cursor..].trim_start_matches(BLANKS).len();
                if !s.value[cursor..].starts_with(t) {
                    return Err("multi-line script item");
                }
                let raw = checked_raw(text, at + lead, t).ok_or("multi-line script item")?;
                segs.push(Seg {
                    dec: cursor,
                    raw,
                    len: t.len(),
                });
                cursor += t.len();
            }
            at += line.len() + 1;
        }
        if !s.value[cursor..].trim_matches(BLANKS).is_empty() {
            return Err("multi-line script item");
        }
        Ok(ScalarMap { segs })
    }

    /// The file range of the decoded range `dec`, when it lies inside one
    /// verified segment.
    pub(crate) fn range(&self, dec: Range<usize>) -> Option<Range<usize>> {
        let seg = self
            .segs
            .iter()
            .find(|g| g.dec <= dec.start && dec.end <= g.dec + g.len)?;
        let at = seg.raw + (dec.start - seg.dec);
        Some(at..at + dec.len())
    }
}

/// `raw` when the file bytes at `raw` are `t` (a checked offset: a wrong one
/// is refused, never sliced).
fn checked_raw(text: &str, raw: usize, t: &str) -> Option<usize> {
    (text.get(raw..raw + t.len()) == Some(t)).then_some(raw)
}

/// `script` / `before_script` / `after_script` at the root or one key down
/// (a job, `default`, a hidden template), then indices only. A first key of
/// `variables`, `spec`, `include`, `workflow` or `stages` is no job: a
/// variable named `script` is no script (plan review L5).
pub(crate) fn is_script_path(p: &[PathSeg]) -> bool {
    const SCRIPT: [&str; 3] = ["script", "before_script", "after_script"];
    const NOT_A_JOB: [&str; 5] = ["variables", "spec", "include", "workflow", "stages"];
    let is = |k: &str, set: &[&str]| set.contains(&k);
    let rest = match p {
        [PathSeg::Key(a), PathSeg::Key(b), rest @ ..] if is(b, &SCRIPT) && !is(a, &NOT_A_JOB) => {
            rest
        }
        [PathSeg::Key(a), rest @ ..] if is(a, &SCRIPT) => rest,
        _ => return false,
    };
    rest.iter().all(|s| matches!(s, PathSeg::Index(_)))
}

/// The `(host, path)` of every literal `helm push` destination in a script
/// scalar (D97): `oci://` stripped, a trailing `/` trimmed, split at the
/// first `/` (`path` is `""` for a registry root), `host` lowercased (D99).
/// Value level: no map is needed, so a push inside an unmappable scalar counts
/// too.
pub(crate) fn push_dests(s: &ScalarRef) -> Vec<(String, String)> {
    if !is_script_path(&s.path) || !s.value.contains("helm") || !s.value.contains("oci://") {
        return Vec::new();
    }
    let script = tokenize(&s.value);
    let mut words = push_destinations(&s.value, &script);
    // M2: a heredoc ends the scan (`truncated`), so every line is read on its
    // own too: a push after the heredoc body still counts (over-approximate).
    if script.truncated {
        for line in s.value.lines() {
            words.extend(push_destinations(line, &tokenize(line)));
        }
    }
    words
        .iter()
        .map(|d| {
            let rest = d.strip_prefix("oci://").unwrap_or(d).trim_end_matches('/');
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            // N1: the host compares lowercased (D99), as the chart's does.
            (pin_core::run::normalise_host(host), path.to_string())
        })
        .collect()
}

/// The helm chart targets of one script scalar: one `HelmOci` per chart
/// word, or an `Unsupported` where the scalar or the word cannot be mapped
/// to file bytes. Nothing for a scalar without a helm chart command.
pub(crate) fn helm_targets(text: &str, lines: &LineIndex, s: &ScalarRef) -> Vec<PinTarget> {
    if !is_script_path(&s.path) || !s.value.contains("helm") || !s.value.contains("oci://") {
        return Vec::new();
    }
    let uses = chart_uses(&s.value, &tokenize(&s.value));
    let Some(first) = uses.first() else {
        return Vec::new();
    };
    let token = &text[s.span.clone()];
    let first_line = s.span.start + token.find(['\r', '\n']).unwrap_or(token.len());
    let unsupported = |value: &str, reason: &'static str, range: Option<Range<usize>>| {
        let r = range.unwrap_or(s.span.start..first_line);
        PinTarget::Unsupported {
            kind: HELM_OCI,
            line: lines.line_of(r.start),
            start: r.start,
            end: r.end,
            value: value.to_string(),
            reason,
        }
    };
    let map = match ScalarMap::build(text, s) {
        Ok(m) => m,
        Err(reason) => return vec![unsupported(&first.chart.value, reason, None)],
    };
    let inner = |start: usize, end: usize, shape: Shape| match shape {
        Shape::Quoted => (start + 1, end - 1),
        Shape::Plain | Shape::Complex => (start, end),
    };
    let version = |a: &Arg| HelmVersion {
        value: a.value.clone(),
        span: Some(a.shape)
            .filter(|sh| *sh != Shape::Complex)
            .and_then(|_| map.range(a.start..a.end))
            .map(|r| (r.start, r.end)),
        dec: inner(a.start, a.end, a.shape),
    };
    let scalar = Arc::new(s.clone());
    // The charts of a command follow each other: its version is built once.
    let mut last: Option<(&Arc<Arg>, Arc<HelmVersion>)> = None;
    uses.iter()
        .map(|u| {
            let w = &u.chart;
            let mapped = map.range(w.start..w.end);
            let Some(r) = mapped.clone().filter(|_| w.shape != Shape::Complex) else {
                return unsupported(&w.value, "unsupported shell quoting", mapped);
            };
            PinTarget::HelmOci {
                line: lines.line_of(r.start),
                start: r.start,
                end: r.end,
                value: w.value.clone(),
                version: u.version.as_ref().map(|a| match &last {
                    Some((of, v)) if Arc::ptr_eq(of, a) => Arc::clone(v),
                    _ => Arc::clone(&last.insert((a, Arc::new(version(a)))).1),
                }),
                devel: u.devel,
                skip: u.problem.clone(),
                scalar: Arc::clone(&scalar),
                dec: inner(w.start, w.end, w.shape),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use pin_core::yaml::{self, Node, PathSeg, ScanOpts};

    use super::*;
    use crate::shell::{Shape, tokenize};

    /// Scalars with a `script`/`before_script`/`after_script` key in their path.
    fn script_scalars(text: &str) -> Vec<ScalarRef> {
        let Ok(nodes) = yaml::scan(
            text,
            ScanOpts {
                mask_templates: false,
            },
        ) else {
            return Vec::new();
        };
        nodes
            .into_iter()
            .filter_map(|n| match n {
                Node::Scalar(s) => Some(s),
                _ => None,
            })
            .filter(|s| {
                s.path.iter().any(|p| {
                    matches!(p, PathSeg::Key(k) if matches!(k.as_str(), "script" | "before_script" | "after_script"))
                })
            })
            .collect()
    }

    fn first_scalar(text: &str) -> ScalarRef {
        script_scalars(text).remove(0)
    }

    /// §G.6 rows: `(name, yaml, probe, expectation)`; the expectation is the
    /// error, or `Ok(probe is mapped)`.
    type Row = (
        &'static str,
        String,
        &'static str,
        Result<bool, &'static str>,
    );

    fn rows() -> Vec<Row> {
        let j = |item: &str| format!("j:\n  script:\n{item}");
        let m4 = j("    - |\n      helm pull \\\n        H\n");
        vec![
            (
                "M1",
                j("    - helm pull H --version 1.0.0\n"),
                "1.0.0",
                Ok(true),
            ),
            ("M2", j("    - 'helm pull H'\n"), "H", Ok(true)),
            (
                "M2b",
                j("    - 'echo ''x'' H'\n"),
                "H",
                Err("escaped script item"),
            ),
            ("M3", j("    - \"helm pull H\"\n"), "H", Ok(true)),
            (
                "M3b",
                j("    - \"helm pull \\\"H\\\"\"\n"),
                "H",
                Err("escaped script item"),
            ),
            ("M4", m4.clone(), "H", Ok(true)),
            ("M4pull", m4.clone(), "pull", Ok(true)),
            (
                "M5",
                j("    - |-\n      helm pull \\\n        H\n"),
                "H",
                Ok(true),
            ),
            (
                "M6",
                j("    - >\n      helm pull\n      H\n"),
                "H",
                Ok(true),
            ),
            (
                "M6fold",
                j("    - >\n      helm pull\n      H\n"),
                "pull H",
                Ok(false),
            ),
            ("M7", j("    - helm pull\n      H\n"), "H", Ok(true)),
            ("M8", j("    - \"helm pull\n      H\"\n"), "H", Ok(true)),
            ("M9", m4.replace('\n', "\r\n"), "H", Ok(true)),
            (
                "M10",
                j("    - |\n      a\n        H\n      c\n"),
                "H",
                Ok(true),
            ),
        ]
    }

    #[test]
    fn map_table() {
        for (name, text, probe, want) in rows() {
            let s = first_scalar(&text);
            match (ScalarMap::build(&text, &s), want) {
                (Err(got), Err(want)) => assert_eq!(got, want, "{name}"),
                (Ok(m), Ok(mapped)) => {
                    let at = s.value.find(probe).unwrap();
                    let r = m.range(at..at + probe.len());
                    if mapped {
                        let r = r.unwrap_or_else(|| panic!("{name}: probe unmapped"));
                        assert_eq!(&text[r.clone()], probe, "{name}");
                        assert_eq!(r.start, text.find(probe).unwrap(), "{name}");
                    } else {
                        assert_eq!(r, None, "{name}");
                    }
                }
                (got, want) => panic!("{name}: got {got:?}, want {want:?}"),
            }
        }
    }

    /// L4: the script paths of §F.8, including the ones the first key
    /// filter (`variables`, `spec`, `include`, `workflow`, `stages`) drops.
    #[test]
    fn script_path_table() {
        let k = |s: &str| PathSeg::Key(s.to_string());
        let i = PathSeg::Index;
        let yes: Vec<Vec<PathSeg>> = vec![
            vec![k("script"), i(0)],
            vec![k("before_script"), i(0), i(2)],
            vec![k("after_script"), i(1)],
            vec![k("j"), k("script"), i(0)],
            vec![k("default"), k("before_script"), i(0)],
            vec![k("j"), k("script")],
        ];
        for p in &yes {
            assert!(is_script_path(p), "{p:?}");
        }
        let no: Vec<Vec<PathSeg>> = vec![
            vec![k("variables"), k("script"), i(0)],
            vec![k("spec"), k("script"), i(0)],
            vec![k("include"), k("script"), i(0)],
            vec![k("workflow"), k("script"), i(0)],
            vec![k("stages"), k("script"), i(0)],
            vec![k("j"), k("script"), k("x")],
            vec![k("script"), k("x")],
            vec![k("variables"), k("NOTE")],
            vec![k("j"), k("image"), i(0)],
        ];
        for p in &no {
            assert!(!is_script_path(p), "{p:?}");
        }
    }

    /// L4: a `variables:` value that reads like a push is no push source, so
    /// it cannot hide a pull (a script push is one).
    #[test]
    fn variables_are_no_push_source() {
        let note = "variables:\n  NOTE: helm push x.tgz oci://h.io/c\nj:\n  script:\n    - helm push x.tgz oci://h.io/d\n";
        let nodes = yaml::scan(
            note,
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
        let var = scalars
            .iter()
            .find(|s| s.value.starts_with("helm"))
            .unwrap();
        assert!(var.value.contains("helm push"));
        assert!(push_dests(var).is_empty());
        let item = scalars.iter().find(|s| s.path.len() == 3).unwrap();
        assert_eq!(push_dests(item), [("h.io".to_string(), "d".to_string())]);
    }

    #[test]
    fn raw_offset_is_checked_against_the_file() {
        let text = "a é\nb";
        assert_eq!(checked_raw(text, 0, "a é"), Some(0));
        assert_eq!(checked_raw(text, 2, "é"), Some(2));
        // inside the two bytes of `é`: refused, not sliced
        assert_eq!(checked_raw(text, 3, "é"), None);
        assert_eq!(checked_raw(text, 1, "é"), None);
        assert_eq!(checked_raw(text, 100, "b"), None);
    }

    #[test]
    fn alignment_failure_is_multi_line_error() {
        let text = "j:\n  script:\n    - helm pull H\n";
        let mut s = first_scalar(text);
        s.value = "something else".to_string();
        assert_eq!(ScalarMap::build(text, &s), Err("multi-line script item"));
    }

    /// N6 (s38): decoded text after the last line of the scalar is refused.
    #[test]
    fn trailing_value_text_is_refused() {
        let text = "j:\n  script:\n    - helm pull H\n";
        let mut s = first_scalar(text);
        s.value = "helm pull H\nextra".to_string();
        assert_eq!(ScalarMap::build(text, &s), Err("multi-line script item"));
    }

    /// The two map properties over every Ok map of `text`; returns the
    /// number of Ok maps.
    fn check_properties(text: &str, ctx: &str) -> usize {
        let mut oks = 0;
        for s in script_scalars(text) {
            let Ok(m) = ScalarMap::build(text, &s) else {
                continue;
            };
            oks += 1;
            for seg in &m.segs {
                assert_eq!(
                    text[seg.raw..seg.raw + seg.len],
                    s.value[seg.dec..seg.dec + seg.len],
                    "{ctx}: segment {seg:?} of {text:?}"
                );
            }
            for w in tokenize(&s.value).commands.iter().flatten() {
                if w.shape == Shape::Complex {
                    continue;
                }
                if let Some(r) = m.range(w.start..w.end) {
                    assert_eq!(
                        text[r],
                        s.value[w.start..w.end],
                        "{ctx}: word {w:?} of {text:?}"
                    );
                }
            }
        }
        oks
    }

    fn fixture_texts() -> Vec<(String, String)> {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"));
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "yml") {
                out.push((
                    p.display().to_string(),
                    std::fs::read_to_string(&p).unwrap(),
                ));
            }
        }
        out.sort();
        assert!(!out.is_empty());
        out
    }

    #[test]
    fn map_segments_are_verified() {
        let mut oks = 0;
        for (name, text) in fixture_texts() {
            oks += check_properties(&text, &name);
        }
        for (name, text, ..) in rows() {
            oks += check_properties(&text, name);
        }
        assert!(oks > 10, "only {oks} Ok maps");
    }

    #[test]
    fn map_words_roundtrip() {
        // same scalars, word level: the property above checks both; here the
        // word half must actually see mapped words
        let text = "j:\n  script:\n    - |\n      helm pull oci://h.io/c --version 1.0.0\n";
        let s = first_scalar(text);
        let m = ScalarMap::build(text, &s).unwrap();
        let words: Vec<_> = tokenize(&s.value).commands.into_iter().flatten().collect();
        let mapped = words
            .iter()
            .filter(|w| m.range(w.start..w.end).is_some())
            .count();
        assert_eq!(mapped, words.len());
        assert_eq!(check_properties(text, "words"), 1);
    }

    /// Fixed-seed LCG of §G.4 (seed 11 here).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    const POOL: &[&str] = &[
        "a",
        "helm",
        "pull",
        "oci://h.io/c",
        "'a b'",
        "\"a b\"",
        "'a\\b'",
        "\"a\\\"b\"",
        "a\\ b",
        "\"a\"b",
        "--version=1.2.3",
        "$X",
        "${X}/c",
        "$(echo a b)x",
        "`echo a b`",
        "\"oci://$R/c\"",
        "a#b",
        "é",
        "世界",
    ];

    /// §G.6: scripts of 1–4 commands of 1–6 words (the §G.4 pools, a subset
    /// of its operators), 300 of them.
    fn generated_scripts() -> Vec<String> {
        let seps = [
            " ", "  ", "\t", " ", " ", "  ", " ", " ", "\t", " ", "  ", " \\\n  ",
        ];
        let joins = [
            "; ", " && ", " | ", " || ", " & ", "; ", " && ", "; ", " | ", " || ", "; ", "\n",
        ];
        let mut rng = Lcg(11);
        (0..300)
            .map(|_| {
                let mut s = String::new();
                for c in 0..1 + rng.next(4) {
                    if c > 0 {
                        s.push_str(joins[rng.next(joins.len())]);
                    }
                    for w in 0..1 + rng.next(6) {
                        if w > 0 {
                            s.push_str(seps[rng.next(seps.len())]);
                        }
                        s.push_str(POOL[rng.next(POOL.len())]);
                    }
                }
                s
            })
            .collect()
    }

    fn embed(style: &str, script: &str) -> String {
        let folded = |s: &str| s.split('\n').collect::<Vec<_>>().join("\n      ");
        let item = match style {
            "plain" => format!("    - {script}\n"),
            "single" => format!("    - '{}'\n", folded(&script.replace('\'', "''"))),
            "double" => format!(
                "    - \"{}\"\n",
                folded(&script.replace('\\', "\\\\").replace('"', "\\\""))
            ),
            "literal" | "folded" => {
                let head = if style == "literal" { "|" } else { ">" };
                let body: String = script.split('\n').map(|l| format!("      {l}\n")).collect();
                format!("    - {head}\n{body}")
            }
            "multiline" => format!("    - {}\n", folded(script)),
            _ => unreachable!(),
        };
        format!("j:\n  script:\n{item}")
    }

    /// What makes a script an escaped item in `style`.
    fn escape_chars(style: &str) -> &'static [char] {
        match style {
            "single" => &['\''],
            "double" => &['\\', '"'],
            _ => &[],
        }
    }

    #[test]
    fn map_generated_corpus() {
        let styles = [
            "plain",
            "single",
            "double",
            "literal",
            "folded",
            "multiline",
        ];
        let scripts = generated_scripts();
        for style in styles {
            for crlf in [false, true] {
                let (mut oks, mut multi) = (0, 0);
                for script in &scripts {
                    let escapes = escape_chars(style);
                    let clean: String = script.chars().filter(|c| !escapes.contains(c)).collect();
                    let escaped = clean != *script;
                    for (s, must_err) in [(script, escaped), (&clean, false)] {
                        let mut text = embed(style, s);
                        if crlf {
                            text = text.replace('\n', "\r\n");
                        }
                        let nodes = script_scalars(&text);
                        // only a scalar at j.script[0] counts
                        if nodes.len() != 1 || nodes[0].path.len() != 3 {
                            continue;
                        }
                        if must_err {
                            assert_eq!(
                                ScalarMap::build(&text, &nodes[0]),
                                Err("escaped script item"),
                                "{style} {text:?}"
                            );
                        } else {
                            let n = check_properties(&text, style);
                            oks += n;
                            if s.contains('\n') {
                                multi += n;
                            }
                        }
                    }
                }
                assert!(oks >= 100, "{style} crlf={crlf}: only {oks} Ok maps");
                if style != "plain" {
                    assert!(multi >= 20, "{style} crlf={crlf}: only {multi} multi-line");
                }
            }
        }
    }
}

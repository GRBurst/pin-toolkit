//! Header and include entries (V §6.1 Header, Local includes; D300, D317).
// D314, test builds: the lane pieces stay unused until T25 (as `mod.rs`).
#![cfg_attr(test, allow(dead_code))]

use pin_core::yaml::{Doc, Tree};

use super::value::{Map, Value};

/// Where an include entry points (D300, D301; VD42 labels).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IncTarget {
    /// A file of this repository, as written.
    Local(String),
    /// A file this version does not follow, by its label.
    External(String),
    /// An entry of no valid form.
    Invalid,
}

/// One include entry: its target, whether `rules:` guard it and its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Include {
    pub target: IncTarget,
    pub conditional: bool,
    pub written: String,
}

/// The document GitLab reads as the configuration (D317). Over the non-empty
/// documents: a map with the key `spec` followed by at least one more document
/// is a header, and the config is the last document; otherwise the first.
pub(crate) fn config_doc(docs: &[Doc]) -> Option<usize> {
    let mut live = docs.iter().enumerate().filter(|(_, d)| d.root.is_some());
    let (first, head) = live.next()?;
    let has_spec = matches!(
        &head.root,
        Some(Tree::Map { entries, .. }) if entries.iter().any(|e| e.key.text.as_deref() == Some("spec"))
    );
    match (has_spec, live.next_back()) {
        (true, Some((last, _))) => Some(last),
        _ => Some(first),
    }
}

/// The include entries of a (merged or per-file) configuration, in order.
pub(crate) fn includes(config: &Map) -> Vec<Include> {
    match config.get("include") {
        Some(Value::Seq(items)) => items.iter().flat_map(entry).collect(),
        Some(v) => entry(v),
        None => Vec::new(),
    }
}

/// The text of a non-null scalar.
fn text(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::Scalar(s)) if !s.null => Some(&s.value),
        _ => None,
    }
}

fn include(target: IncTarget, conditional: bool, written: String) -> Include {
    Include {
        target,
        conditional,
        written,
    }
}

fn invalid(written: String, conditional: bool) -> Vec<Include> {
    vec![include(IncTarget::Invalid, conditional, written)]
}

/// The entries of one `include:` item: a string or a map (a `project` map
/// gives one entry per file).
fn entry(v: &Value) -> Vec<Include> {
    let Value::Map(m) = v else {
        return match text(Some(v)) {
            Some(s) if s.starts_with("http://") || s.starts_with("https://") => {
                let label = format!("remote:{s}");
                vec![include(IncTarget::External(label.clone()), false, label)]
            }
            Some(s) => vec![include(IncTarget::Local(s.into()), false, s.into())],
            None => invalid("<entry>".into(), false),
        };
    };
    let conditional = m.get("rules").is_some();
    let keys: Vec<&str> = m
        .iter()
        .map(|(k, _)| k)
        .filter(|k| ["local", "remote", "template", "project", "component"].contains(k))
        .collect();
    let external = |label: String| include(IncTarget::External(label.clone()), conditional, label);
    match (
        keys.as_slice(),
        text(m.get(keys.first().copied().unwrap_or(""))),
    ) {
        (["local"], Some(p)) => vec![include(IncTarget::Local(p.into()), conditional, p.into())],
        (["remote"], Some(u)) => vec![external(format!("remote:{u}"))],
        (["template"], Some(t)) => vec![external(format!("template:{t}"))],
        (["component"], Some(c)) => vec![external(c.into())],
        (["project"], Some(p)) => {
            let at = text(m.get("ref")).map_or(String::new(), |r| format!("@{r}"));
            let files: Vec<&str> = match m.get("file") {
                Some(Value::Seq(xs)) => xs.iter().filter_map(|x| text(Some(x))).collect(),
                f => text(f).into_iter().collect(),
            };
            if files.is_empty() {
                return invalid(format!("project:{p}"), conditional);
            }
            files
                .into_iter()
                .map(|f| external(format!("{p}{at}:{f}")))
                .collect()
        }
        _ => invalid(keys.join("+"), conditional),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::value::parse_map;
    use IncTarget::{External, Invalid, Local};

    fn config_of(text: &str) -> Option<usize> {
        config_doc(&pin_core::yaml::tree(text).expect("valid YAML"))
    }

    #[test]
    fn header_spec_selects_second_doc() {
        assert_eq!(config_of("spec:\n  inputs: {}\n---\njob: {}\n"), Some(1));
    }

    #[test]
    fn header_spec_with_siblings() {
        assert_eq!(config_of("spec: {}\nstages: [a]\n---\njob: {}\n"), Some(1));
    }

    #[test]
    fn spec_only_single_doc_no_header() {
        assert_eq!(config_of("spec:\n  inputs: {}\n"), Some(0));
        assert_eq!(config_of(""), None);
    }

    #[test]
    fn header_then_two_docs_reads_last() {
        let text = include_str!("../../tests/fixtures/ci-multidoc.yml");
        assert_eq!(config_of(text), Some(2));
    }

    #[test]
    fn no_header_reads_first_doc() {
        assert_eq!(config_of("job: {}\n---\nother: {}\n"), Some(0));
    }

    fn forms(text: &str) -> Vec<(IncTarget, bool)> {
        includes(&parse_map(text))
            .into_iter()
            .map(|i| (i.target, i.conditional))
            .collect()
    }

    fn local(p: &str) -> (IncTarget, bool) {
        (Local(p.into()), false)
    }

    fn external(l: &str) -> (IncTarget, bool) {
        (External(l.into()), false)
    }

    #[test]
    fn include_forms() {
        assert_eq!(forms("include: a.yml\n"), [local("a.yml")]);
        assert_eq!(
            forms("include:\n  - a.yml\n  - b.yml\n"),
            [local("a.yml"), local("b.yml")]
        );
        assert_eq!(forms("include:\n  local: a.yml\n"), [local("a.yml")]);
        assert_eq!(
            forms(
                "include:\n  - local: a.yml\n  - remote: https://x/y.yml\n  - template: T.yml\n  - component: h/p/c@1\n  - https://x/z.yml\n  - [x]\n  - rules: []\n"
            ),
            [
                local("a.yml"),
                external("remote:https://x/y.yml"),
                external("template:T.yml"),
                external("h/p/c@1"),
                external("remote:https://x/z.yml"),
                (Invalid, false),
                (Invalid, true),
            ]
        );
        assert_eq!(forms("job: {}\n"), []);
        assert_eq!(
            forms("include:\n  - local: a.yml\n    project: g/p\n    file: b.yml\n"),
            [(Invalid, false)]
        );
    }

    #[test]
    fn include_project_file_list_labels() {
        let got = forms("include:\n  project: g/p\n  ref: v1\n  file: [a.yml, b.yml]\n");
        assert_eq!(got, [external("g/p@v1:a.yml"), external("g/p@v1:b.yml")]);
        assert_eq!(
            forms("include:\n  project: g/p\n  file: a.yml\n"),
            [external("g/p:a.yml")]
        );
    }

    #[test]
    fn include_rules_conditional() {
        let got =
            forms("include:\n  - local: a.yml\n    rules:\n      - if: $X\n  - local: b.yml\n");
        assert_eq!(got, [(Local("a.yml".into()), true), local("b.yml")]);
    }
}

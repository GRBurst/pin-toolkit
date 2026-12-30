//! Include-entry uses: component and project/ref scalars that contain `$`, with their sites (rows 37–39, N3, D332).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::rc::Rc;

use pin_core::yaml::{Node, PathSeg};

#[cfg(test)]
use super::value::steps;
use super::value::{Map, Scalar, Value};
use crate::discover::{is_component_path, is_include_mapping};

/// A `$`-bearing include entry whose string the pipeline may have to expand.
#[derive(Debug)]
pub(crate) enum EntryUse {
    /// A `component:` scalar; `top` is `"component"` (root, C3) or `"include"`
    /// (C3b). `entry`: the address of the map it is in, as in `Project`.
    Component {
        top: &'static str,
        s: Rc<Scalar>,
        entry: *const Map,
    },
    /// A `project:` and its non-empty `ref:`.
    Project {
        entry: *const Map,
        project: Rc<Scalar>,
        reference: Rc<Scalar>,
    },
}

impl EntryUse {
    /// The top-level key the entry sits under.
    pub(crate) fn top(&self) -> &'static str {
        match self {
            EntryUse::Component { top, .. } => top,
            EntryUse::Project { .. } => "include",
        }
    }
}

/// The include-entry uses of a configuration (root `component:` and `include:`).
/// Each `include:` item is read once per `Rc` (H2, D342): an alias of an item is skipped.
pub(crate) fn entry_uses(config: &Value) -> Vec<EntryUse> {
    let Value::Map(root) = config else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(Value::Scalar(s)) = root.get("component")
        && s.value.contains('$')
    {
        out.push(EntryUse::Component {
            top: "component",
            s: s.clone(),
            entry: Rc::as_ptr(root),
        });
    }
    let items: Vec<&Value> = match root.get("include") {
        Some(Value::Seq(xs)) => xs.iter().collect(),
        Some(v @ Value::Map(_)) => vec![v],
        _ => Vec::new(),
    };
    let mut seen = HashSet::new();
    for m in items.into_iter().filter_map(|i| match i {
        Value::Map(m) if seen.insert(Rc::as_ptr(m)) => Some(m),
        _ => None,
    }) {
        #[cfg(test)]
        steps::tick();
        match (m.get("component"), m.get("project"), m.get("ref")) {
            (Some(Value::Scalar(c)), _, _) if c.value.contains('$') => {
                out.push(EntryUse::Component {
                    top: "include",
                    s: c.clone(),
                    entry: Rc::as_ptr(m),
                });
            }
            (None, Some(Value::Scalar(p)), Some(Value::Scalar(r)))
                if !r.null
                    && !r.value.is_empty()
                    && (p.value.contains('$') || r.value.contains('$')) =>
            {
                out.push(EntryUse::Project {
                    entry: Rc::as_ptr(m),
                    project: p.clone(),
                    reference: r.clone(),
                });
            }
            _ => {}
        }
    }
    out
}

/// The byte ranges of the entries that repeat a key the model reads
/// (`project`, `ref`, `component`; N6, D374): GitLab reads the last one (D299),
/// discover's targets the first. A range spans the entry's own key scalars.
pub(crate) fn duplicate_entries(nodes: &[Node]) -> Vec<Range<usize>> {
    // (document, mapping) → (span of the key scalars, keys seen, one repeated)
    type Entry<'a> = (Range<usize>, BTreeSet<&'a str>, bool);
    let mut entries: BTreeMap<(usize, usize), Entry> = BTreeMap::new();
    for node in nodes {
        let Node::Scalar(s) = node else { continue };
        let key = match &s.path[..] {
            _ if is_component_path(&s.path) => "component",
            [m @ .., PathSeg::Key(k)]
                if is_include_mapping(m) && ["project", "ref", "component"].contains(&&**k) =>
            {
                k.as_str()
            }
            _ => continue,
        };
        let span = s.span.clone();
        let e = entries
            .entry((s.doc, s.parent))
            .or_insert_with(|| (span.clone(), BTreeSet::new(), false));
        e.0 = e.0.start.min(span.start)..e.0.end.max(span.end);
        e.2 |= !e.1.insert(key);
    }
    (entries.into_values())
        .filter(|e| e.2)
        .map(|e| e.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::value::parse_map;

    fn duplicates(text: &str) -> Vec<String> {
        let nodes = pin_core::yaml::scan(text, Default::default()).unwrap();
        let spans = duplicate_entries(&nodes);
        spans.into_iter().map(|r| text[r].to_owned()).collect()
    }

    #[test]
    fn duplicate_keys_span_the_entry() {
        let text = "include:\n  - project: g/p\n    ref: a\n    ref: b\n    file: f.yml\n  - project: g/q\n    ref: c\n";
        assert_eq!(duplicates(text), ["g/p\n    ref: a\n    ref: b"]);
        let text = "component: $A/g/p/c@1\ncomponent: $A/g/p/d@1\n";
        assert_eq!(duplicates(text), ["$A/g/p/c@1\ncomponent: $A/g/p/d@1"]);
        // guard: one `ref` per entry, and a repeated unrelated key, are no duplicates
        assert!(
            duplicates("include:\n  - project: g/p\n    ref: a\n    file: x\n    file: y\n")
                .is_empty()
        );
    }

    fn uses(text: &str) -> Vec<EntryUse> {
        entry_uses(&Value::Map(Rc::new(parse_map(text))))
    }

    /// `(top, value, line)` of the component uses.
    fn components(text: &str) -> Vec<(&'static str, String, usize)> {
        uses(text)
            .into_iter()
            .map(|u| match u {
                EntryUse::Component { top, s, .. } => (top, s.value.clone(), s.site.line),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn entries_both_component_forms() {
        let c = "$CI_SERVER_FQDN/g/p/n@1";
        let want = |top, line| vec![(top, c.to_owned(), line)];
        assert_eq!(
            components(&format!("component: {c}\n")),
            want("component", 0)
        );
        assert_eq!(
            components(&format!("x: 1\ninclude:\n  - component: {c}\n")),
            want("include", 2)
        );
        assert_eq!(
            components(&format!("include:\n  component: {c}\n")),
            want("include", 1)
        );
        assert!(uses(&format!("component: {c}\n"))[0].top() == "component");
    }

    #[test]
    fn entries_project_pair() {
        let pair = |text: &str| match uses(text).as_slice() {
            [
                u @ EntryUse::Project {
                    project, reference, ..
                },
            ] => {
                assert_eq!(u.top(), "include");
                (
                    project.value.clone(),
                    reference.value.clone(),
                    project.site.line,
                )
            }
            other => panic!("{other:?}"),
        };
        let both = "include:\n  - project: $CI_PROJECT_NAMESPACE/x\n    ref: v1\n    file: a.yml\n";
        assert_eq!(
            pair(both),
            ("$CI_PROJECT_NAMESPACE/x".into(), "v1".into(), 1)
        );
        let reference = "include:\n  project: g/x\n  ref: $V\n  file: a.yml\n";
        assert_eq!(pair(reference), ("g/x".into(), "$V".into(), 1));
    }

    #[test]
    fn entries_literal_skipped() {
        // ∀ entry without `$`: no use; a pair needs a non-empty `ref:` (L11, L12).
        let cases = [
            "component: h/g/p/n@1\n",
            "include:\n  - component: h/g/p/n@1\n",
            "include:\n  - project: g/x\n    ref: v1\n    file: a.yml\n",
            "include:\n  - local: ci/a.yml\n  - remote: https://x/y.yml\n  - template: T.yml\n",
            "include: ci/a.yml\n",
            "include:\n  - project: $X/y\n    file: a.yml\n",
            "include:\n  - project: $X/y\n    ref: ''\n    file: a.yml\n",
            "include:\n  - project: $X/y\n    ref:\n    file: a.yml\n",
            "include:\n  - project: g/x\n    ref: ''\n",
            "include:\n  - [a, b]\n  - ~\n",
            // guard (H1, T35a): a `!reference` at an entry key is no scalar: no use
            ".r: {ref: v1}\ninclude:\n  - project: $X/y\n    ref: !reference [.r, ref]\n",
            "include:\n  - component: !reference [.c, component]\n",
            "job: {script: [x]}\n",
        ];
        for text in cases {
            let got = uses(text);
            assert!(got.is_empty(), "{text:?}: {got:?}");
        }
    }

    #[test]
    fn entry_uses_alias_fanout_linear() {
        // H2: k aliases of one item with a large scalar: one use, a bounded walk.
        let big = "a".repeat(100_000);
        // A hidden anchor: every alias then shares one `Rc` (the anchored node itself
        // is built once more, apart, when it sits inside the list).
        let mut text = format!(".i: &i\n  component: $X/{big}@1\ninclude:\n");
        text += &"  - *i\n".repeat(2_000);
        let m = parse_map(&text);
        steps::budget(20);
        let got = entry_uses(&Value::Map(Rc::new(m)));
        assert_eq!(got.len(), 1);
    }
}

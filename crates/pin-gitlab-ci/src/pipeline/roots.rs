//! The include graph and the pipeline roots (V §6.1 Roots; D303).

use std::collections::{BTreeMap, BTreeSet};

use super::RootKind;
use super::include::{Cause, IncTarget, glob_targets, includes, local_targets};
use super::load::Loader;
use super::value::Value;
use crate::vars::Computed;

/// The include graph G of V §6.1: from the walked files and `main`, an edge
/// to every file a local include of a reached file names (targets that
/// `local_targets` can compute). Every reached file is a key.
pub(crate) fn edges(
    loader: &mut Loader,
    walked: &[String],
    main: Option<&str>,
    computed: &Computed,
) -> BTreeMap<String, Vec<String>> {
    let mut g: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut queue: Vec<String> = walked
        .iter()
        .cloned()
        .chain(main.map(String::from))
        .collect();
    queue.reverse();
    while let Some(rel) = queue.pop() {
        if g.contains_key(&rel) {
            continue;
        }
        let mut out: Vec<String> = Vec::new();
        if let Ok(file) = loader.load(&rel) {
            // [G8]: every local file is a `File::Local` parent, `.gitlab-ci.yml` too.
            let includer = Some(rel.as_str());
            if let Some(Value::Map(config)) = &file.config {
                for inc in includes(config) {
                    let found = match inc.target {
                        IncTarget::Local(path) => local_targets(&path, loader, computed, includer),
                        // M2, D345: a map-form glob with `$` is taken literally, as merge does.
                        IncTarget::Glob(path) => glob_targets(&path, loader, includer),
                        _ => continue,
                    };
                    // T45 R-2: an incomplete glob's files are no Orphan roots.
                    let found = match found {
                        Err(Cause::Incomplete(hits)) => Ok(hits),
                        other => other,
                    };
                    for t in found.unwrap_or_default() {
                        if !out.contains(&t) {
                            out.push(t);
                        }
                    }
                }
            }
        }
        queue.extend(out.iter().rev().cloned());
        g.insert(rel, out);
    }
    g
}

/// The primary roots in order: `main`, then the walked files no include
/// reaches (sorted), then the lowest unreached walked file of each remaining
/// cycle.
pub(crate) fn primary_roots(
    walked: &[String],
    main: Option<&str>,
    g: &BTreeMap<String, Vec<String>>,
) -> Vec<(String, RootKind)> {
    let reach = |from: Vec<&str>, seen: &mut BTreeSet<String>| {
        let mut todo = from;
        while let Some(f) = todo.pop() {
            if seen.insert(f.to_owned()) {
                todo.extend(g.get(f).into_iter().flatten().map(String::as_str));
            }
        }
    };
    let mut roots: Vec<(String, RootKind)> = main
        .map(|m| (m.to_owned(), RootKind::Main))
        .into_iter()
        .collect();
    let included: BTreeSet<&str> = g.values().flatten().map(String::as_str).collect();
    let mut orphans: Vec<&String> = walked
        .iter()
        .filter(|w| !included.contains(w.as_str()) && main != Some(w.as_str()))
        .collect();
    orphans.sort();
    orphans.dedup();
    roots.extend(orphans.into_iter().map(|w| (w.clone(), RootKind::Orphan)));
    let mut reached = BTreeSet::new();
    reach(
        roots.iter().map(|(r, _)| r.as_str()).collect(),
        &mut reached,
    );
    while let Some(w) = walked.iter().filter(|w| !reached.contains(*w)).min() {
        roots.push((w.clone(), RootKind::Cycle));
        reach(vec![w.as_str()], &mut reached);
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use RootKind::{Cycle, Main, Orphan};
    use pin_core::files::MemFiles;

    const M: &str = ".gitlab-ci.yml";

    fn graph(edges: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        edges
            .iter()
            .map(|(k, vs)| (k.to_string(), vs.iter().map(|v| v.to_string()).collect()))
            .collect()
    }

    fn roots(
        walked: &[&str],
        main: Option<&str>,
        g: &BTreeMap<String, Vec<String>>,
    ) -> Vec<(String, RootKind)> {
        let walked: Vec<String> = walked.iter().map(|w| w.to_string()).collect();
        primary_roots(&walked, main, g)
    }

    fn want(items: &[(&str, RootKind)]) -> Vec<(String, RootKind)> {
        items.iter().map(|(r, k)| (r.to_string(), *k)).collect()
    }

    #[test]
    fn main_and_orphans() {
        let g = graph(&[
            (M, &["b.yml"]),
            ("b.yml", &[]),
            ("d.yml", &[]),
            ("c.yml", &[]),
        ]);
        let got = roots(&[M, "b.yml", "d.yml", "c.yml"], Some(M), &g);
        assert_eq!(
            got,
            want(&[(M, Main), ("c.yml", Orphan), ("d.yml", Orphan)])
        );
    }

    #[test]
    fn included_file_is_not_orphan() {
        let g = graph(&[("a.yml", &["b.yml"]), ("b.yml", &[])]);
        assert_eq!(
            roots(&["a.yml", "b.yml"], None, &g),
            want(&[("a.yml", Orphan)])
        );
    }

    #[test]
    fn main_not_walked_still_root() {
        let got = roots(&["x.yml"], Some(M), &graph(&[("x.yml", &[])]));
        assert_eq!(got, want(&[(M, Main), ("x.yml", Orphan)]));
        assert_eq!(roots(&[], None, &graph(&[])), want(&[]));
    }

    #[test]
    fn unreached_cycle_lowest_path() {
        let g = graph(&[("a.yml", &["b.yml"]), ("b.yml", &["a.yml"])]);
        assert_eq!(
            roots(&["b.yml", "a.yml"], None, &g),
            want(&[("a.yml", Cycle)])
        );
    }

    #[test]
    fn self_include_is_cycle_root() {
        let g = graph(&[("a.yml", &["a.yml"])]);
        assert_eq!(roots(&["a.yml"], None, &g), want(&[("a.yml", Cycle)]));
    }

    #[test]
    fn edges_follow_local_includes() {
        let files = MemFiles::new()
            .run(
                M,
                "include: [a.yml, 'ci/*.yml', {template: T.yml}, '$X.yml', gone.yml]\n",
            )
            .repo("a.yml", "include: b.yml\n")
            .repo("b.yml", "x: 1\n")
            .repo("ci/c.yml", "include: 'ci/*.yml'\n")
            .run("w.yml", "include: w.yml\n");
        let mut loader = Loader::new(&files);
        let walked = ["w.yml".to_owned()];
        let g = edges(&mut loader, &walked, Some(M), &Computed::new());
        assert_eq!(
            g,
            graph(&[
                (M, &["a.yml", "ci/c.yml", "gone.yml"]),
                ("a.yml", &["b.yml"]),
                ("b.yml", &[]),
                ("ci/c.yml", &[]),
                ("gone.yml", &[]),
                ("w.yml", &["w.yml"]),
            ])
        );
    }

    #[test]
    fn roots_map_glob_literal() {
        // M2, D345: the literal glob `ci/$X/*.yml` matches nothing, so the run
        // file `ci/proj/a.yml` (which the expanded glob would reach) stays a root.
        let files = MemFiles::new()
            .run(M, "include:\n  - local: 'ci/$X/*.yml'\n")
            .run("ci/proj/a.yml", "x: 1\n");
        let mut loader = Loader::new(&files);
        let walked = ["ci/proj/a.yml".to_owned()];
        let computed = Computed::new().with("X", Ok("proj".into()));
        let g = edges(&mut loader, &walked, Some(M), &computed);
        assert_eq!(g[M], Vec::<String>::new());
        let got = primary_roots(&walked, Some(M), &g);
        assert_eq!(got, want(&[(M, Main), ("ci/proj/a.yml", Orphan)]));
        // Guard: the string form expands first, so `a.yml` is included.
        let files = MemFiles::new()
            .run(M, "include: 'ci/$X/*.yml'\n")
            .run("ci/proj/a.yml", "x: 1\n");
        let mut loader = Loader::new(&files);
        let g = edges(&mut loader, &walked, Some(M), &computed);
        assert_eq!(g[M], ["ci/proj/a.yml"]);
        assert_eq!(primary_roots(&walked, Some(M), &g), want(&[(M, Main)]));
    }
}

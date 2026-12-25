//! `Chart.yaml` and `requirements.yaml`: the dependencies of a chart.
//! Pure: text in, targets out (no network, no files).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

use pin_core::helmrepo::RepoUrl;
use pin_core::oci::ChartRef;
use pin_core::plugin::ScanError;
use pin_core::ver::semver::Constraint;
use pin_core::yaml::{self, Node, PathSeg, ScanOpts};

use crate::values::{is_null, parent_of, path_of};

/// Where a dependency comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repo {
    Index(RepoUrl),
    /// The whole chart reference: the repository and the name.
    Oci(ChartRef),
}

/// One dependency the scan found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepTarget {
    /// The version token `text[start..end]` (quotes included).
    Dep {
        line: usize,
        start: usize,
        end: usize,
        name: String,
        repo: Repo,
        /// As written, without quotes.
        version: String,
        constraint: Constraint,
    },
}

/// Helm reads exactly these two names.
pub fn is_deps_file(path: &Path) -> bool {
    let name = path.file_name().and_then(OsStr::to_str);
    matches!(name, Some("Chart.yaml" | "requirements.yaml"))
}

/// The dependencies of a chart, sorted by position; `aliases` are the
/// repository names of the configuration. `Err`: the file does not parse.
pub fn discover(
    text: &str,
    aliases: &BTreeMap<String, String>,
) -> Result<Vec<DepTarget>, ScanError> {
    let opts = ScanOpts {
        mask_templates: true,
    };
    let nodes = yaml::scan(text, opts)?;
    let items = Item::of(&nodes);
    let mut found: Vec<DepTarget> = items.iter().filter_map(|i| target(i, aliases)).collect();
    found.sort_by_key(|DepTarget::Dep { start, .. }| *start);
    Ok(found)
}

/// The keys of a dependency this plugin reads.
const FIELDS: [&str; 3] = ["name", "version", "repository"];

/// One entry of `dependencies`: its [`FIELDS`].
struct Item<'a>([Option<&'a Node>; FIELDS.len()]);

impl<'a> Item<'a> {
    /// The items of the first document (Helm reads no other).
    fn of(nodes: &'a [Node]) -> Vec<Item<'a>> {
        let mut items: BTreeMap<usize, Item<'a>> = BTreeMap::new();
        let first = |n: &&Node| !matches!(n, Node::Scalar(s) if s.doc > 0);
        for n in nodes.iter().take_while(first) {
            let [PathSeg::Key(root), PathSeg::Index(_), PathSeg::Key(key)] = path_of(n) else {
                continue;
            };
            if let ("dependencies", Some(i)) = (root.as_str(), FIELDS.iter().position(|f| f == key))
            {
                let item = items.entry(parent_of(n)).or_insert(Item([None; 3]));
                item.0[i] = Some(n);
            }
        }
        items.into_values().collect()
    }
}

/// The target of one item.
fn target(item: &Item, aliases: &BTreeMap<String, String>) -> Option<DepTarget> {
    let [name, version, repository] = item.0.map(|n| match n {
        Some(Node::Scalar(s)) if !is_null(s) => Some(s),
        _ => None,
    });
    let (name, version, repository) = (name?, version?, repository?);
    Some(DepTarget::Dep {
        line: version.line,
        start: version.span.start,
        end: version.span.end,
        name: name.value.clone(),
        repo: repo(&repository.value, &name.value, aliases)?,
        version: version.value.clone(),
        constraint: Constraint::parse(&version.value)?,
    })
}

/// The repository `written` for the chart `name`: a URL, `oci://`, or one of
/// the `aliases` as `@alias` or `alias:alias`.
fn repo(written: &str, name: &str, aliases: &BTreeMap<String, String>) -> Option<Repo> {
    let alias = (written.strip_prefix('@')).or_else(|| written.strip_prefix("alias:"));
    let url = match alias {
        Some(a) => aliases.get(a)?,
        None => written,
    };
    if url.starts_with("oci://") {
        return ChartRef::parse(&format!("{url}/{name}"))
            .ok()
            .map(Repo::Oci);
    }
    RepoUrl::parse(url).ok().map(Repo::Index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aliases() -> BTreeMap<String, String> {
        BTreeMap::from([("stable".into(), "https://r/x".into())])
    }

    fn found(text: &str) -> Vec<DepTarget> {
        discover(text, &aliases()).unwrap_or_else(|e| panic!("{text:?}: {e:?}"))
    }

    /// `(line, token, name, repo, version)` of every dependency.
    fn deps(text: &str) -> Vec<(usize, &str, String, String, String)> {
        found(text)
            .into_iter()
            .map(|t| match t {
                DepTarget::Dep {
                    line,
                    start,
                    end,
                    name,
                    repo,
                    version,
                    constraint,
                } => {
                    assert_eq!(constraint.as_str(), version);
                    let repo = match repo {
                        Repo::Index(url) => url.to_string(),
                        Repo::Oci(chart) => chart.to_string(),
                    };
                    (line, &text[start..end], name, repo, version)
                }
            })
            .collect()
    }

    #[test]
    fn deps_table() {
        let redis = |line, token, version: &str| {
            let (name, repo) = ("redis".to_string(), "https://r/x".to_string());
            (line, token, name, repo, version.to_string())
        };
        let block = "apiVersion: v2\nname: app\nversion: 1.0.0\ndependencies:\n  - name: redis\n    version: ~1.2\n    repository: https://r/x\n";
        assert_eq!(deps(block), [redis(5, "~1.2", "~1.2")]);
        assert_eq!(
            deps(&block.replace('\n', "\r\n")),
            [redis(5, "~1.2", "~1.2")]
        );
        // quoted, and the version before the name
        let quoted = "dependencies:\n- version: \"1.2.7\"\n  repository: 'https://r/x/'\n  name: \"redis\"\n- version: '^1'\n  repository: https://r/x\n  name: 'redis'\n";
        assert_eq!(
            deps(quoted),
            [redis(1, "\"1.2.7\"", "1.2.7"), redis(4, "'^1'", "^1")]
        );
        let flow = "dependencies: [{name: redis, version: ~1.2, repository: https://r/x}, {repository: https://r/x, version: \"2.x\", name: redis}]\n";
        assert_eq!(
            deps(flow),
            [redis(0, "~1.2", "~1.2"), redis(0, "\"2.x\"", "2.x")]
        );
        // the other keys of an item are not read
        let rest = "dependencies:\n- name: redis\n  alias: cache\n  condition: redis.enabled\n  tags: [version]\n  import-values:\n  - child: version\n    version: 9.9.9\n  version: 1.2.7\n  repository: https://r/x\n";
        assert_eq!(deps(rest), [redis(8, "1.2.7", "1.2.7")]);

        // the three ways to name a repository
        for written in ["https://r/x", "\"@stable\"", "alias:stable"] {
            let text =
                format!("dependencies:\n- name: redis\n  version: ~1.2\n  repository: {written}\n");
            assert_eq!(deps(&text), [redis(2, "~1.2", "~1.2")], "{written}");
        }
        let oci =
            "dependencies:\n- name: redis\n  version: ~1.2\n  repository: oci://h.example/p/q\n";
        let mut chart = redis(2, "~1.2", "~1.2");
        chart.3 = "oci://h.example/p/q/redis".into();
        assert_eq!(deps(oci), [chart]);

        // Helm reads the first document, and `dependencies` at its root
        let item = "- name: redis\n  version: ~1.2\n  repository: https://r/x\n";
        for nothing in [
            String::new(),
            "name: app\nversion: 1.0.0\n".into(),
            "dependencies:\n".into(),
            "dependencies: []\n".into(),
            "dependencies: {name: redis, version: ~1.2, repository: https://r/x}\n".into(),
            "dependencies: [redis]\n".into(),
            format!("x:\n  dependencies:\n  {}", item.replace('\n', "\n  ")),
            format!("requirements:\n{item}"),
            item.to_string(),
            format!("name: app\n---\ndependencies:\n{item}"),
        ] {
            assert_eq!(found(&nothing), [], "{nothing:?}");
        }
        let two = format!("dependencies:\n{item}---\ndependencies:\n{item}{item}");
        assert_eq!(deps(&two), [redis(2, "~1.2", "~1.2")]);
        assert!(discover("dependencies: [\n", &aliases()).is_err());
    }

    #[test]
    fn is_deps_file_table() {
        for yes in [
            "Chart.yaml",
            "requirements.yaml",
            "a/b/Chart.yaml",
            "/c/requirements.yaml",
        ] {
            assert!(is_deps_file(Path::new(yes)), "{yes}");
        }
        for no in [
            "Chart.yml",
            "chart.yaml",
            "Chart.lock",
            "requirements.lock",
            "values.yaml",
            "xChart.yaml",
            "Chart.yaml/values.yaml",
            "",
        ] {
            assert!(!is_deps_file(Path::new(no)), "{no}");
        }
    }
}

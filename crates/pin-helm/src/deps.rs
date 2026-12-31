//! `Chart.yaml` and `requirements.yaml`: the dependencies of a chart.
//! Pure: text in, targets out (no network, no files).

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::Path;

use pin_core::edit::{existing_comment, trailing_comment};
use pin_core::helmrepo::{RepoUrl, RepoUrlError};
use pin_core::oci::ChartRef;
use pin_core::oci::chart::is_helm_exact;
use pin_core::plugin::ScanError;
use pin_core::text::LineIndex;
use pin_core::ver::semver::{Constraint, Version};
use pin_core::yaml::{self, Node, PathSeg, ScalarRef, ScanOpts, Style};

use crate::values::{
    Anchors, first_line, is_null, parent_of, part_text, path_of, position, template_text, unquoted,
};

/// Where a dependency comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repo {
    Index(RepoUrl),
    /// The whole chart reference: the repository and the name.
    Oci(ChartRef),
}

/// A dependency with the version token `text[start..end]` (quotes included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dep {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub name: String,
    pub repo: Repo,
    /// The version as written, without quotes.
    pub constraint: Constraint,
    /// The range an exact version was pinned from.
    pub recorded: Option<Constraint>,
}

/// One entry of `dependencies`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepTarget {
    Dep(Dep),
    /// Reported `skipped (<reason>)`, never resolved.
    Skip {
        line: usize,
        start: usize,
        reference: String,
        /// The version token as written, empty without one.
        old: String,
        reason: Cow<'static, str>,
    },
}

impl DepTarget {
    /// What reports and `ignore` patterns name (D736).
    pub fn reference(&self) -> String {
        match self {
            DepTarget::Dep(d) => reference(Some(&d.repo), &d.name, d.constraint.as_str()),
            DepTarget::Skip { reference, .. } => reference.clone(),
        }
    }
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
    let nodes = yaml::scan(text, MASKED)?;
    let lines = LineIndex::new(text);
    let items = Item::of(&nodes);
    let mut versions = vec![0; lines.len()];
    for (line, _) in (items.iter()).filter_map(|i| position(&lines, i.fields[VERSION]?)) {
        versions[line] += 1;
    }
    let file = File {
        text,
        lines,
        anchors: Anchors::of(&nodes),
        aliases,
        versions,
        open_lines: OnceCell::new(),
    };
    let mut found: Vec<DepTarget> = (items.iter())
        .filter_map(|item| file.target(item))
        .chain(aliased_items(&nodes).filter_map(|n| file.aliased(n)))
        .collect();
    found.sort_by_key(|t| match t {
        DepTarget::Dep(Dep { start, .. }) | DepTarget::Skip { start, .. } => *start,
    });
    Ok(found)
}

const MASKED: ScanOpts = ScanOpts {
    mask_templates: true,
};

type Reason = Cow<'static, str>;

const LOCAL: &str = "local chart";
const ALIAS_OR_TAG: &str = "alias or tag";
const TEMPLATED: &str = "templated";

/// The keys of a dependency this plugin reads.
const FIELDS: [&str; 3] = ["name", "version", "repository"];
const NAME: usize = 0;
const VERSION: usize = 1;

/// One entry of `dependencies`.
struct Item<'a> {
    path: &'a [PathSeg],
    /// The last of each of the [`FIELDS`], as Helm takes it.
    fields: [Option<&'a Node>; FIELDS.len()],
    /// A field, or the whole list, is written twice.
    duplicate: bool,
}

/// The nodes of the first document: Helm reads no other.
fn first_document(nodes: &[Node]) -> impl Iterator<Item = &Node> {
    (nodes.iter()).take_while(|n| !matches!(n, Node::Scalar(s) if s.doc > 0))
}

/// The aliases that stand for an item or for all of them.
fn aliased_items(nodes: &[Node]) -> impl Iterator<Item = &Node> {
    first_document(nodes).filter(|n| {
        matches!(n, Node::Alias { .. })
            && matches!(path_of(n), [PathSeg::Key(root)] | [PathSeg::Key(root), PathSeg::Index(_)]
                if root == "dependencies")
    })
}

impl<'a> Item<'a> {
    fn of(nodes: &'a [Node]) -> Vec<Item<'a>> {
        let mut items: BTreeMap<usize, Item<'a>> = BTreeMap::new();
        for n in first_document(nodes) {
            let path = path_of(n);
            let [PathSeg::Key(root), PathSeg::Index(_), PathSeg::Key(key)] = path else {
                continue;
            };
            if let ("dependencies", Some(i)) = (root.as_str(), FIELDS.iter().position(|f| f == key))
            {
                let item = items.entry(parent_of(n)).or_insert(Item {
                    path: &path[..2],
                    fields: [None; FIELDS.len()],
                    duplicate: false,
                });
                item.duplicate |= item.fields[i].replace(n).is_some();
            }
        }
        let mut items: Vec<_> = items.into_values().collect();
        // Helm takes the last of two lists, so no item is surely one it reads
        // (D750). An empty list `[]` has no node.
        let mut seen = HashSet::new();
        let twice = items.iter().any(|item| !seen.insert(item.path))
            || first_document(nodes)
                .any(|n| matches!(path_of(n), [PathSeg::Key(root)] if root == "dependencies"));
        for item in &mut items {
            item.duplicate |= twice;
        }
        items
    }
}

/// What the whole file tells about its items.
struct File<'a> {
    text: &'a str,
    lines: LineIndex,
    anchors: Anchors,
    aliases: &'a BTreeMap<String, String>,
    /// How many dependency versions each line has.
    versions: Vec<usize>,
    /// Per line, whether it ends inside a flow collection.
    open_lines: OnceCell<Vec<bool>>,
}

impl File<'_> {
    /// The row of an alias in place of an item.
    fn aliased(&self, n: &Node) -> Option<DepTarget> {
        let (line, start) = position(&self.lines, n)?;
        let written = self.token(n);
        Some(DepTarget::Skip {
            line,
            start,
            reference: written.to_string(),
            old: written.to_string(),
            reason: ALIAS_OR_TAG.into(),
        })
    }

    /// The target of one item; `None` when it has no position to report at.
    fn target(&self, item: &Item) -> Option<DepTarget> {
        let [name, version, repository] = item.fields;
        let (line, start) = [version, name, repository]
            .into_iter()
            .flatten()
            .find_map(|n| position(&self.lines, n))?;
        let part = |n: Option<&Node>| n.and_then(|n| part_text(self.text, n)).unwrap_or_default();
        let name = part(name);
        let repo = match repository {
            None => Err(LOCAL.into()),
            Some(Node::Scalar(s)) if s.templated => Err(TEMPLATED.into()),
            Some(Node::Scalar(s)) if is_null(s) => Err(LOCAL.into()),
            Some(Node::Scalar(s)) => repo(&s.value, &name, self.aliases),
            Some(_) => Err(ALIAS_OR_TAG.into()),
        };
        let reference = reference(repo.as_ref().ok(), &name, &part(version));
        let old = version.map_or("", |n| first_line(self.token(n)));
        Some(match self.dep(item, name, repo) {
            Ok(dep) => DepTarget::Dep(dep),
            Err(reason) => DepTarget::Skip {
                line,
                start,
                reference,
                old: old.to_string(),
                reason,
            },
        })
    }

    /// A node as written.
    fn token<'n>(&'n self, n: &'n Node) -> &'n str {
        match n {
            Node::Scalar(s) if s.templated => template_text(self.text, s).1,
            Node::Scalar(ScalarRef { span, .. }) | Node::Alias { span, .. } => {
                &self.text[span.clone()]
            }
            Node::Tagged { tag, .. } => tag,
        }
    }

    /// The dependency, or why it is skipped. `name` is the first line of the
    /// written name.
    fn dep(&self, item: &Item, name: String, repo: Result<Repo, Reason>) -> Result<Dep, Reason> {
        let used = || item.fields.iter().flatten();
        if self.anchors.merges(item.path) {
            return Err("merge key".into());
        }
        if item.duplicate {
            return Err("duplicate key".into());
        }
        if used().any(|n| matches!(n, Node::Scalar(s) if s.templated)) {
            return Err(TEMPLATED.into());
        }
        if used().any(|n| !matches!(n, Node::Scalar(_))) {
            return Err(ALIAS_OR_TAG.into());
        }
        if name.is_empty() {
            return Err("no name".into());
        }
        if !matches!(item.fields[NAME], Some(Node::Scalar(s)) if s.value == name) {
            return Err("unparseable reference".into());
        }
        let version = match item.fields[VERSION] {
            Some(Node::Scalar(s)) if !is_null(s) => s,
            _ => return Err("no version".into()),
        };
        if version.anchor.is_some() || self.anchors.aliased(version.parent_anchor) {
            return Err("anchored value".into());
        }
        let token = &self.text[version.span.clone()];
        let value = version.value.as_str();
        if version.style == Style::Block || unquoted(token, version.style) != value {
            return Err("escaped or multi-line version".into());
        }
        if version.style == Style::Plain
            && yaml::is_number(value)
            && !yaml::number_keeps_text(value)
        {
            return Err("unquoted number; quote the version".into());
        }
        let repo = repo?;
        let constraint = Constraint::parse(value).ok_or("unparseable version")?;
        let (line, end) = (version.line, version.span.end);
        let recorded = match current(&repo, &constraint) {
            None => self.comment_place(version).map(|()| None)?,
            Some(v) if self.versions[line] == 1 => recorded(self.text, &self.lines, line, end, &v),
            Some(_) => None,
        };
        Ok(Dep {
            line,
            start: version.span.start,
            end,
            name,
            repo,
            constraint,
            recorded,
        })
    }

    /// Whether the line of `version` can end with the comment that keeps the
    /// range (D731, D732), else why not.
    fn comment_place(&self, version: &ScalarRef) -> Result<(), Reason> {
        let (line, end) = (version.line, version.span.end);
        if self.versions[line] > 1 {
            return Err("several versions on one line".into());
        }
        if trailing_comment(self.text, &self.lines, line, end, "").is_none() {
            let range = &version.value;
            return Err(format!("existing comment; pinning would lose constraint {range}").into());
        }
        // Outside a flow collection the token is the last one on its line.
        let open_lines = || match yaml::flow_spans(self.text, MASKED) {
            Ok(flows) => self.lines.ends_inside(flows),
            Err(_) => vec![true; self.lines.len()],
        };
        if version.in_flow && self.open_lines.get_or_init(open_lines)[line] {
            return Err("no safe place for comment".into());
        }
        Ok(())
    }
}

/// The version of `c` when it names one, so that Helm takes it without
/// looking for others (D728).
fn current(repo: &Repo, c: &Constraint) -> Option<Version> {
    let exact = c.is_exact() || matches!(repo, Repo::Oci(_)) && is_helm_exact(c.as_str());
    let written = c.as_str().trim();
    let version = written.strip_prefix('=').unwrap_or(written);
    exact.then(|| Version::parse(version.trim())).flatten()
}

/// The range `current` was pinned from: the only comment after the token
/// that ends at `end`, if it is a range with `current` in it (D733).
fn recorded(
    text: &str,
    lines: &LineIndex,
    line: usize,
    end: usize,
    current: &Version,
) -> Option<Constraint> {
    let rest = &text[end..lines.line_end(line)?];
    if rest.matches('#').count() != 1 {
        return None;
    }
    let body = existing_comment(text, lines, line, end)?;
    let range = Constraint::parse(&text[body])?;
    (!range.is_exact() && range.matches(current)).then_some(range)
}

impl Dep {
    /// The version, `None` for a range.
    pub fn current(&self) -> Option<Version> {
        current(&self.repo, &self.constraint)
    }
}

/// `{repo}/{name}:{version}`, or `{name}:{version}` when the written
/// repository was not accepted: it is never shown (D737).
fn reference(repo: Option<&Repo>, name: &str, version: &str) -> String {
    let chart = match repo {
        Some(Repo::Oci(c)) => c.canonical(None),
        Some(Repo::Index(url)) if name.is_empty() => url.to_string(),
        Some(Repo::Index(url)) => format!("{url}/{name}"),
        None => name.to_string(),
    };
    match (chart.as_str(), version) {
        (_, "") => chart,
        ("", _) => version.to_string(),
        _ => format!("{chart}:{version}"),
    }
}

/// The repository `written` for the chart `name`: a URL, `oci://`, or one of
/// the `aliases` as `@alias` or `alias:alias`.
fn repo(written: &str, name: &str, aliases: &BTreeMap<String, String>) -> Result<Repo, Reason> {
    let alias = (written.strip_prefix('@')).or_else(|| written.strip_prefix("alias:"));
    let url = match alias {
        Some(a) => aliases.get(a).ok_or("unknown alias")?,
        None => written,
    };
    match RepoUrl::parse(url) {
        // no index has such a chart, and trust would read it as a path (D751)
        Ok(_) if name.contains('/') => Err("unparseable reference".into()),
        Ok(url) => Ok(Repo::Index(url)),
        Err(_) if url.starts_with("file://") => Err(LOCAL.into()),
        Err(RepoUrlError::Unsupported) if url.starts_with("oci://") => oci(url, name),
        Err(e) => Err(e.to_string().into()),
    }
}

/// The chart `name` under the `oci://` URL `url`.
fn oci(url: &str, name: &str) -> Result<Repo, Reason> {
    let chart = |name: &str| {
        let c = ChartRef::parse(&format!("{url}/{name}")).ok()?;
        (c.tag.is_none() && c.digest.is_none()).then_some(c)
    };
    match chart(name) {
        Some(c) => Ok(Repo::Oci(c)),
        // the name is at fault when another one would do
        None if chart("x").is_some() => Err("unparseable reference".into()),
        None => Err(RepoUrlError::Unsupported.to_string().into()),
    }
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
                DepTarget::Dep(d) => {
                    let version = d.constraint.as_str().to_string();
                    let repo = match d.repo {
                        Repo::Index(url) => url.to_string(),
                        Repo::Oci(chart) => chart.to_string(),
                    };
                    (d.line, &text[d.start..d.end], d.name, repo, version)
                }
                DepTarget::Skip { .. } => panic!("{text:?}: {t:?}"),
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
        let flow = "dependencies: [{name: redis, version: 1.2.7, repository: https://r/x}, {repository: https://r/x, version: \"=2.0.0\", name: redis}]\n";
        assert_eq!(
            deps(flow),
            [redis(0, "1.2.7", "1.2.7"), redis(0, "\"=2.0.0\"", "=2.0.0")]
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

    const RANGE_IN_URL: &str = "https://r/x/redis:~1.2";

    /// The items that are skipped: `(item, line in the item, reference, old,
    /// reason)`.
    #[rustfmt::skip]
    const SKIPPED: &[(&str, usize, &str, &str, &str)] = &[
        // the repository
        ("name: redis\nversion: ~1.2\n", 1, "redis:~1.2", "~1.2", "local chart"),
        ("name: redis\nversion: ~1.2\nrepository:\n", 1, "redis:~1.2", "~1.2", "local chart"),
        ("name: redis\nversion: ~1.2\nrepository: \"\"\n", 1, "redis:~1.2", "~1.2", "local chart"),
        ("name: redis\nversion: 1.2.7\nrepository: file://../redis\n", 1, "redis:1.2.7", "1.2.7", "local chart"),
        ("name: redis\nversion: ~1.2\nrepository: git+https://h/x\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: s3://h/x\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: https://h/x?a=b\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: https://h/x#a\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: oci://h.example/p/\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: oci://h.example/p:1\n", 1, "redis:~1.2", "~1.2", "unsupported repository URL"),
        ("name: redis\nversion: ~1.2\nrepository: \"@x\"\n", 1, "redis:~1.2", "~1.2", "unknown alias"),
        ("name: redis\nversion: ~1.2\nrepository: alias:x\n", 1, "redis:~1.2", "~1.2", "unknown alias"),
        ("name: redis\nversion: ~1.2\nrepository: https://u:p@h/x\n", 1, "redis:~1.2", "~1.2", "repository URL must not contain credentials"),
        ("name: redis\nversion: ~1.2\nrepository: oci://u:p@h.example/x\n", 1, "redis:~1.2", "~1.2", "repository URL must not contain credentials"),
        // a missing key
        ("name: redis\nrepository: https://r/x\n", 0, "https://r/x/redis", "", "no version"),
        ("name: redis\nversion: \"\"\nrepository: https://r/x\n", 1, "https://r/x/redis", "\"\"", "no version"),
        ("name: redis\nversion:\nrepository: https://r/x\n", 1, "https://r/x/redis", "", "no version"),
        ("version: ~1.2\nrepository: https://r/x\n", 0, "https://r/x:~1.2", "~1.2", "no name"),
        ("repository: https://r/x\nname: ~\nversion: ~1.2\n", 2, "https://r/x:~1.2", "~1.2", "no name"),
        ("version: ~1.2\n", 0, "~1.2", "~1.2", "no name"),
        ("name: \"redis\\nx\"\nversion: ~1.2\nrepository: https://r/x\n", 1, RANGE_IN_URL, "~1.2", "unparseable reference"),
        // templates, anchors, merge keys
        ("name: redis\nversion: {{ .v }}\nrepository: https://r/x\n", 1, "https://r/x/redis:{{ .v }}", "{{ .v }}", "templated"),
        ("name: redis\nversion: \"{{ .v }}\"\nrepository: https://r/x\n", 1, "https://r/x/redis:{{ .v }}", "\"{{ .v }}\"", "templated"),
        ("name: \"{{ .n }}\"\nversion: ~1.2\nrepository: https://r/x\n", 1, "https://r/x/{{ .n }}:~1.2", "~1.2", "templated"),
        ("name: redis\nversion: ~1.2\nrepository: https://r/{{ .x }}\n", 1, "redis:~1.2", "~1.2", "templated"),
        ("name: redis\nversion: &v ~1.2\nrepository: https://r/x\n", 1, RANGE_IN_URL, "~1.2", "anchored value"),
        ("name: redis\nversion: *a\nrepository: https://r/x\n", 1, "https://r/x/redis:*a", "*a", "alias or tag"),
        ("name: redis\nversion: !x ~1.2\nrepository: https://r/x\n", 0, "https://r/x/redis:!x", "!x", "alias or tag"),
        ("name: redis\nversion: ~1.2\nrepository: *a\n", 1, "redis:~1.2", "~1.2", "alias or tag"),
        ("<<: *m\nname: redis\nversion: ~1.2\nrepository: https://r/x\n", 2, RANGE_IN_URL, "~1.2", "merge key"),
        ("<<: {version: ~1.2}\nname: redis\nrepository: https://r/x\n", 1, "https://r/x/redis", "", "merge key"),
        // a key twice: Helm takes the last one
        ("name: redis\nversion: ~1.2\nversion: ~1.3\nrepository: https://r/x\n", 2, "https://r/x/redis:~1.3", "~1.3", "duplicate key"),
        ("name: redis\nversion: ~1.2\nrepository: https://r/x\nrepository: https://r/y\n", 1, "https://r/y/redis:~1.2", "~1.2", "duplicate key"),
        // the token is not the value
        ("name: redis\nversion: \"~1.2\\nevil: x\"\nrepository: https://r/x\n", 1, RANGE_IN_URL, "\"~1.2\\nevil: x\"", "escaped or multi-line version"),
        ("name: redis\nversion: \"\\x7e1.2\"\nrepository: https://r/x\n", 1, RANGE_IN_URL, "\"\\x7e1.2\"", "escaped or multi-line version"),
        ("name: redis\nversion: \">=1\n  <2\"\nrepository: https://r/x\n", 1, "https://r/x/redis:>=1 <2", "\">=1", "escaped or multi-line version"),
        ("name: redis\nversion: ^1\n  <2\nrepository: https://r/x\n", 1, "https://r/x/redis:^1 <2", "^1", "escaped or multi-line version"),
        ("name: redis\nversion: |-\n  ~1.2\nrepository: https://r/x\n", 2, RANGE_IN_URL, "~1.2", "escaped or multi-line version"),
        // Helm gets another text than the written one
        ("name: redis\nversion: 1.0\nrepository: https://r/x\n", 1, "https://r/x/redis:1.0", "1.0", "unquoted number; quote the version"),
        ("name: redis\nversion: 1.10\nrepository: https://r/x\n", 1, "https://r/x/redis:1.10", "1.10", "unquoted number; quote the version"),
        ("name: redis\nversion: 010\nrepository: https://r/x\n", 1, "https://r/x/redis:010", "010", "unquoted number; quote the version"),
        ("name: redis\nversion: 1e3\nrepository: https://r/x\n", 1, "https://r/x/redis:1e3", "1e3", "unquoted number; quote the version"),
        ("name: redis\nversion: 1.10\nrepository: oci://h.example/p\n", 1, "oci://h.example/p/redis:1.10", "1.10", "unquoted number; quote the version"),
        // the version
        ("name: redis\nversion: foo\nrepository: https://r/x\n", 1, "https://r/x/redis:foo", "foo", "unparseable version"),
        ("name: redis\nversion: 0x10\nrepository: https://r/x\n", 1, "https://r/x/redis:0x10", "0x10", "unparseable version"),
        ("name: redis\nversion: ~1.2 # note\nrepository: https://r/x\n", 1, RANGE_IN_URL, "~1.2", "existing comment; pinning would lose constraint ~1.2"),
        ("name: redis\nversion: \"~1.2\" # ~1.2\nrepository: https://r/x\n", 1, RANGE_IN_URL, "\"~1.2\"", "existing comment; pinning would lose constraint ~1.2"),
        // the chart reference
        ("name: \"app:1.0\"\nversion: ~1.2\nrepository: oci://h.example/p\n", 1, "app:1.0:~1.2", "~1.2", "unparseable reference"),
        ("name: App\nversion: 1.2.7\nrepository: oci://h.example/p\n", 1, "App:1.2.7", "1.2.7", "unparseable reference"),
        ("name: x/redis\nversion: ~1.2\nrepository: https://r\n", 1, "x/redis:~1.2", "~1.2", "unparseable reference"),
    ];

    /// The lines before the first item in [`chart`].
    const HEAD: usize = 3;

    /// A Chart.yaml with one dependency.
    fn chart(item: &str) -> String {
        let item = item.trim_end().replace('\n', "\n  ");
        format!("a: &a x\nm: &m {{alias: y}}\ndependencies:\n- {item}\n")
    }

    #[test]
    fn deps_skip_table() {
        for (item, item_line, reference, old, reason) in SKIPPED {
            let text = chart(item);
            let found = found(&text);
            let [
                DepTarget::Skip {
                    line,
                    start,
                    reference: r,
                    old: o,
                    reason: why,
                },
            ] = &found[..]
            else {
                panic!("{item:?}: {found:?}")
            };
            assert_eq!(
                (r.as_str(), o.as_str(), &**why),
                (*reference, *old, *reason),
                "{item:?}"
            );
            assert_eq!(*line, HEAD + item_line, "{item:?}");
            assert_eq!(text[..*start].matches('\n').count(), *line, "{item:?}");
        }
        // an alias instead of an item, or of all of them
        for (text, line) in [
            ("x: &x 1\ndependencies:\n- *x\n", 2),
            ("x: &x 1\ndependencies: *x\n", 1),
        ] {
            let found = found(text);
            assert!(
                matches!(&found[..], [DepTarget::Skip { line: l, reference, old, reason, .. }]
                    if *l == line && reference == "*x" && old == "*x" && reason == "alias or tag"),
                "{found:?}"
            );
        }
        // an item that another place sees, and `dependencies` twice
        let item = "- name: redis\n  version: ~1.2\n  repository: https://r/x\n";
        let seen = format!("dependencies:\n{}x: *d\n", item.replace("- ", "- &d\n  "));
        let twice = |n, second: &str| {
            let first = item.repeat(n);
            format!("x: &x 1\ndependencies:\n{first}dependencies:{second}\n")
        };
        let list = format!("\n{}", item.trim_end());
        for (text, reasons) in [
            (seen, &["anchored value"][..]),
            // Helm takes the last list, also when it is shorter or empty
            (twice(1, &list), &["duplicate key"; 2][..]),
            (twice(2, &list), &["duplicate key"; 3][..]),
            (twice(2, ""), &["duplicate key"; 2][..]),
            (twice(1, " *x"), &["duplicate key", "alias or tag"][..]),
            // in the order of the file
            (
                format!("x: &x 1\ndependencies:\n- *x\n{item}- *x\n"),
                &["alias or tag", "none", "alias or tag"][..],
            ),
        ] {
            let found = found(&text);
            let why: Vec<_> = (found.iter())
                .map(|t| match t {
                    DepTarget::Skip { reason, .. } => &**reason,
                    DepTarget::Dep(_) => "none",
                })
                .collect();
            assert_eq!(why, reasons, "{text:?}");
        }
        // an exact version keeps its comment
        for version in ["1.2.7 # note", "\"=1.2.7\" # a # b", "v1.2.7 # ~1.2"] {
            let text = chart(&format!(
                "name: redis\nversion: {version}\nrepository: https://r/x\n"
            ));
            assert_eq!(deps(&text).len(), 1, "{version}");
        }
        let oci = chart("name: redis\nversion: 1.2 # note\nrepository: oci://h.example/p\n");
        assert_eq!(deps(&oci).len(), 1);
    }

    /// Where a pin writes the range it replaces: a comment that ends the line
    /// of the version, or nothing is pinned.
    #[test]
    fn comment_place_table() {
        const SEVERAL: &str = "several versions on one line";
        const NO_PLACE: &str = "no safe place for comment";
        let red = "name: redis, repository: https://r/x";
        let rows: &[(String, &[&str])] = &[
            // the line ends after the collection
            (format!("[{{{red}, version: ~1.2}}]\n"), &["ok"]),
            (format!("\n- {{version: ~1.2, {red}}}"), &["ok"]),
            (
                format!("\n- {{version: ~1.2, {red}}} \r\nx: [\r\n ]\r\n"),
                &["ok"],
            ),
            // several versions share the place: only ranges need it
            (
                format!("[{{version: ~1.2, {red}}}, {{version: ~1.3, {red}}}]\n"),
                &[SEVERAL; 2],
            ),
            (
                format!("[{{version: ~1.2, {red}}}, {{version: 1.2.7, {red}}}]\n"),
                &[SEVERAL, "ok"],
            ),
            (
                format!("[{{version: 1.2.7, {red}}}, {{version: 1.2.7, {red}}}]\n"),
                &["ok"; 2],
            ),
            (
                format!("[{{version: ~1.2, {red}}}, {{version: 1.10, {red}}}]\n"),
                &[SEVERAL, "unquoted number; quote the version"],
            ),
            (
                format!("[{{version: ~1.2, {red}}}, {{version: ~1.3, {red}}}] # x\n"),
                &[SEVERAL; 2],
            ),
            // the line ends in an open collection
            (format!("[\n  {{version: ~1.2, {red}}}\n  ]\n"), &[NO_PLACE]),
            (
                format!("[{{version: ~1.2, {red}}},\n  {{version: ~1.3, {red}}}]\n"),
                &[NO_PLACE, "ok"],
            ),
            (format!("\n- {{version: ~1.2,\n   {red}}}\n"), &[NO_PLACE]),
            (format!("\n- {{version: 1.2.7,\n   {red}}}\n"), &["ok"]),
            // a trailing comma leaves the collection open
            (format!("\n- {{version: ~1.2, {red},\n  }}\n"), &[NO_PLACE]),
            (format!("\n- {{version: ~1.2, {red}, }}\n"), &["ok"]),
            // in a string of several lines
            (
                format!("\n- {{{red}, version: ~1.2, alias: \"a\n    b\"}}\n"),
                &[NO_PLACE],
            ),
            (
                format!("\n- {{{red}, version: ~1.2, alias: 'a\n    b'}}\n"),
                &[NO_PLACE],
            ),
            (
                format!("\n- {{{red}, version: ~1.2, alias: a\n    b}}\n"),
                &[NO_PLACE],
            ),
            // and after one
            (
                format!("\n- {{{red}, alias: \"a\n    b\", version: ~1.2}}\n"),
                &["ok"],
            ),
            (
                format!("[{{version: ~1.2, {red}}}] # x\n"),
                &["existing comment; pinning would lose constraint ~1.2"],
            ),
        ];
        for (dependencies, want) in rows {
            let text = format!("dependencies: {dependencies}");
            let got: Vec<String> = (found(&text).into_iter())
                .map(|t| match t {
                    DepTarget::Dep(_) => "ok".to_string(),
                    DepTarget::Skip { reason, .. } => reason.into(),
                })
                .collect();
            assert_eq!(got, *want, "{text:?}");
        }
    }

    /// D733: only a comment that a pin may have written is a range.
    #[test]
    fn recorded_constraint_table() {
        for (rest, want) in [
            ("  # ~1.2", Some("~1.2")),
            (" #~1.2 ", Some("~1.2")),
            ("  # 1", Some("1")),
            ("  # >=1 <2 || ^3", Some(">=1 <2 || ^3")),
            ("", None),
            ("  #", None),
            ("  # note", None),
            ("  # note ~1.2", None),
            ("  # a # ~1.2", None),
            ("  # ~1.2 # a", None),
            // one version, a number, and a range without 1.2.7
            ("  # 1.2.7", None),
            ("  # 42", None),
            ("  # ~1.3", None),
        ] {
            let text = chart(&format!(
                "name: redis\nversion: 1.2.7{rest}\nrepository: https://r/x\n"
            ));
            let found = found(&text);
            let [DepTarget::Dep(d)] = &found[..] else {
                panic!("{found:?}")
            };
            assert_eq!(d.recorded.as_ref().map(Constraint::as_str), want, "{rest}");
        }
        // a line with two versions does not say whose the comment is
        let item = "{name: redis, version: 1.2.7, repository: https://r/x}";
        for (items, want) in [
            (item.to_string(), Some("~1.2")),
            (format!("{item}, {item}"), None),
        ] {
            for t in found(&format!("dependencies: [{items}]  # ~1.2\n")) {
                let DepTarget::Dep(d) = t else {
                    panic!("{t:?}")
                };
                assert_eq!(d.recorded.as_ref().map(Constraint::as_str), want);
            }
        }
    }

    /// D737: a repository that is not accepted is never shown.
    #[test]
    fn skips_never_echo_credentials() {
        let good = "name: redis\nversion: 1.2.7\nrepository: https://r/x\n";
        let items = SKIPPED.iter().map(|r| r.0).chain([good]);
        let mut seen = 0;
        for item in items.filter(|i| i.contains("repository: ")) {
            for url in [
                "https://u:s3cr3t@h/x",
                "https://h/x?token=s3cr3t",
                "https://h/x#s3cr3t",
                "git+https://u:s3cr3t@h/x",
                "oci://u:s3cr3t@h/x",
                "u:s3cr3t@h",
            ] {
                let (before, after) = item.split_once("repository: ").unwrap();
                let rest = after.split_once('\n').map_or("", |(_, rest)| rest);
                let text = chart(&format!("{before}repository: {url}\n{rest}"));
                assert!(text.contains("s3cr3t"));
                for t in found(&text) {
                    assert!(matches!(t, DepTarget::Skip { .. }), "{text:?}: {t:?}");
                    assert!(!format!("{t:?}").contains("s3cr3t"), "{text:?}: {t:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 200, "{seen}");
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

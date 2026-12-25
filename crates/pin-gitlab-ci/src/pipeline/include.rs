//! Header and include entries (V §6.1 Header, Local includes; D300, D317).

use pin_core::follow::{External, FOLLOW_OFF, Refusal, catalog_version};
use pin_core::origin::Skip;
use pin_core::report::ReasonClass;
use pin_core::share::{NAME_MAX, clip};
use pin_core::yaml::{Doc, Tree};

use super::load::Loader;
use super::value::{Map, Value};
use crate::discover::parse_component_ref;
use crate::policy::is_catalog_managed;
use crate::vars::{Computed, Tok, include_var, lex, unsupported_text};

/// Where an include entry points (D300, D301; VD42 labels).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IncTarget {
    /// A file of this repository, as written.
    Local(String),
    /// A map-form `local:` with `*` and `$`: GitLab globs before it expands hash entries
    /// ([W10]), so the pattern is taken literally (checkpoint L5, D335).
    Glob(String),
    /// One file of a `project:` include (one entry per file, D463, D465):
    /// `git_ref` `None` is read at `HEAD`.
    Project {
        project: String,
        git_ref: Option<String>,
        file: String,
    },
    /// A `component:` reference `<host>/<project>/<name>@<version>`.
    Component {
        host: String,
        project: String,
        name: String,
        version: String,
    },
    /// A `component:` that is no literal reference (a `$` in its host, no
    /// version): never read; its label as written.
    Unparsed(String),
    /// A `remote:` URL (VD51: not followed).
    Remote(String),
    /// A `template:` name (VD51: not followed).
    Template(String),
    /// An address over [`FILE_BYTES`] or [`NAME_BYTES`]: never read. `local`:
    /// it was written as a file of the including file's repository.
    TooLong { local: bool },
    /// An entry of no valid form.
    Invalid,
}

/// One include entry: its target, whether `rules:` guard it and its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Include {
    pub target: IncTarget,
    pub conditional: bool,
    pub written: String,
    /// Byte offset of the entry's first scalar in its file: the include's
    /// position (D504).
    pub pos: usize,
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

/// Include entries, each built when it is asked for: an alias repeats a text
/// for a few bytes, and every entry keeps copies (D701).
type Entries<'a> = Box<dyn Iterator<Item = Include> + 'a>;

/// The include entries of a (merged or per-file) configuration, in order.
pub(crate) fn includes(config: &Map) -> impl Iterator<Item = Include> {
    let items = match config.get("include") {
        Some(Value::Seq(items)) => &items[..],
        Some(v) => std::slice::from_ref(v),
        None => &[],
    };
    items.iter().filter(|v| !is_null(v)).flat_map(positioned)
}

/// A null value: GitLab drops it (`Array.wrap(..).compact`, M2).
fn is_null(v: &Value) -> bool {
    matches!(v, Value::Scalar(s) if s.null)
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
        pos: 0,
    }
}

/// The entries of one `include:` item, positioned.
fn positioned(v: &Value) -> Entries<'_> {
    let pos = match v {
        Value::Scalar(s) => s.site.span.start,
        Value::Map(m) => m
            .iter()
            .find_map(|(_, v)| match v {
                Value::Scalar(s) => Some(s.site.span.start),
                _ => None,
            })
            .unwrap_or(0),
        _ => 0,
    };
    Box::new(entry(v).map(move |i| Include { pos, ..i }))
}

fn one(entry: Include) -> Entries<'static> {
    Box::new(std::iter::once(entry))
}

fn invalid(written: String, conditional: bool) -> Entries<'static> {
    one(include(IncTarget::Invalid, conditional, written))
}

/// The most bytes of an include's file path, component reference or URL, and
/// of its host, project and ref (as git's ref names) (D698). An alias repeats
/// a text for a few bytes, and every include keeps copies of its address.
const FILE_BYTES: usize = 1024;
const NAME_BYTES: usize = 255;

fn over_name(s: &str) -> bool {
    s.len() > NAME_BYTES
}

/// Why an address over the limits is not read.
pub(super) const TOO_LONG: &str = "its address is too long";

/// An include whose address is over the limits; its label is cut, so that a
/// reason still says why.
fn too_long(local: bool, conditional: bool, written: &str) -> Entries<'static> {
    let label = clip(written, NAME_MAX);
    one(include(IncTarget::TooLong { local }, conditional, label))
}

/// The entries of one `include:` item: a string or a map (a `project` map
/// gives one entry per file).
fn entry(v: &Value) -> Entries<'_> {
    let Value::Map(m) = v else {
        return match text(Some(v)) {
            Some(s) if s.starts_with("http://") || s.starts_with("https://") => {
                let s = clip(s, FILE_BYTES);
                let written = format!("remote:{s}");
                one(include(IncTarget::Remote(s), false, written))
            }
            Some(s) if s.len() > FILE_BYTES => too_long(true, false, s),
            Some(s) => one(include(IncTarget::Local(s.into()), false, s.into())),
            None => invalid("<entry>".into(), false),
        };
    };
    let conditional = m.get("rules").is_some();
    let keys: Vec<&str> = m
        .iter()
        .map(|(k, _)| k)
        .filter(|k| ["local", "remote", "template", "project", "component"].contains(k))
        .collect();
    match (
        keys.as_slice(),
        text(m.get(keys.first().copied().unwrap_or(""))),
    ) {
        (["local"], Some(p)) if p.len() > FILE_BYTES => too_long(true, conditional, p),
        (["local"], Some(p)) if p.contains('*') && p.contains('$') => {
            one(include(IncTarget::Glob(p.into()), conditional, p.into()))
        }
        (["local"], Some(p)) => one(include(IncTarget::Local(p.into()), conditional, p.into())),
        (["remote"], Some(u)) => {
            let u = clip(u, FILE_BYTES);
            let written = format!("remote:{u}");
            one(include(IncTarget::Remote(u), conditional, written))
        }
        (["template"], Some(t)) => {
            let t = clip(t, FILE_BYTES);
            let written = format!("template:{t}");
            one(include(IncTarget::Template(t), conditional, written))
        }
        (["component"], Some(c)) if c.len() > FILE_BYTES => too_long(false, conditional, c),
        (["component"], Some(c)) => {
            let target = match parse_component_ref(c) {
                Some(p) if over_name(&p.host) || over_name(&p.project) || over_name(&p.version) => {
                    return too_long(false, conditional, c);
                }
                Some(p) => IncTarget::Component {
                    host: p.host,
                    project: p.project,
                    name: p.name,
                    version: p.version,
                },
                None => IncTarget::Unparsed(c.into()),
            };
            one(include(target, conditional, c.into()))
        }
        (["project"], Some(p)) => {
            let git_ref = text(m.get("ref"));
            let at = git_ref.map_or(String::new(), |r| format!("@{}", clip(r, NAME_BYTES)));
            if over_name(p) || git_ref.is_some_and(over_name) {
                let written = format!("{}{at}", clip(p, NAME_BYTES));
                return too_long(false, conditional, &written);
            }
            let files: Vec<&str> = match m.get("file") {
                Some(Value::Seq(xs)) => xs.iter().filter_map(|x| text(Some(x))).collect(),
                f => text(f).into_iter().collect(),
            };
            if files.is_empty() {
                return invalid(format!("project:{p}"), conditional);
            }
            Box::new(files.into_iter().flat_map(move |f| {
                if f.len() > FILE_BYTES {
                    let written = format!("{p}{at}:{}", clip(f, NAME_MAX));
                    return too_long(false, conditional, &written);
                }
                let target = IncTarget::Project {
                    project: p.into(),
                    git_ref: git_ref.map(str::to_owned),
                    file: f.into(),
                };
                one(include(target, conditional, format!("{p}{at}:{f}")))
            }))
        }
        _ => invalid(keys.join("+"), conditional),
    }
}

/// Why an include cannot be followed (D300, D301; the texts of [`render`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    NotFound,
    Read(String),
    Parse(String),
    Empty,
    NotMapping,
    Outside,
    /// A `$NAME` that `Computed` does not know.
    Var(String),
    /// A name whose computed value is a skip.
    Unknown(Skip),
    Unsupported(String),
    Cycle,
    Budget,
    NoMatch,
    /// M-4 (T45): a glob over an incomplete listing, with the files it found;
    /// followed in no mode, its files stay edges (review R-2).
    Incomplete(Vec<String>),
    Invalid,
    /// The tail the follow phase stored (`is not read (…)`, `could not be
    /// read (…)`), rendered `include <label> <tail>` (D467).
    Phase(String),
    /// `follow = false`: no external include is read (D457, row 43c).
    FollowOff,
    /// A `remote:` or `template:` include (VD51, D301's text).
    NotFollowed,
}

/// `CI_SERVER_FQDN` of `computed`, the §6.5 server a run file's `project:`
/// include is addressed to; `Err`: why it cannot be computed.
pub(crate) fn server_of(computed: &Computed) -> Result<String, String> {
    match computed.get("CI_SERVER_FQDN") {
        Some(Ok(host)) => Ok(host),
        Some(Err(skip)) => Err(skip.text.into_owned()),
        None => Err("GitLab host not configured".into()),
    }
}

/// An address piece that holds a variable: includes are read only as written.
const NOT_LITERAL: &str = "its address is not literal (it uses a variable)";
const NOT_COMPONENT: &str = "not a component reference";

impl IncTarget {
    /// The reads this include stands for, in lookup order (D459; VD46): a
    /// `project:` file at the run's §6.5 `server`; a component's
    /// `templates/<name>.yml`, then `templates/<name>/template.yml`, at its
    /// version on its own host; `remote:`/`template:` are never read
    /// (VD51). What cannot be read is one refusal with its reason. Empty:
    /// no external include.
    pub(crate) fn alternatives(&self, server: &Result<String, String>) -> Vec<External> {
        let refuse = |why: &str| vec![External::Refused(Refusal::Unreadable(why.into()))];
        let at =
            |host: &str, project: &str, git_ref: Option<&String>, file: String| External::Project {
                host: host.into(),
                project: project.into(),
                git_ref: git_ref.cloned(),
                file,
            };
        let var = |s: &str| s.contains('$');
        match self {
            IncTarget::Project {
                project,
                git_ref,
                file,
            } => match (server, normalize(file)) {
                (Err(why), _) => refuse(why),
                _ if var(project) || var(file) || git_ref.as_deref().is_some_and(var) => {
                    refuse(NOT_LITERAL)
                }
                (_, Err(Cause::Outside)) => refuse("outside the repository"),
                (_, Err(_)) => refuse("not found"),
                (Ok(host), Ok(rel)) => vec![at(host, project, git_ref.as_ref(), rel)],
            },
            IncTarget::Component {
                host,
                project,
                name,
                version,
            } => {
                if [host, project, name, version].into_iter().any(|s| var(s)) {
                    return refuse(NOT_LITERAL);
                }
                if is_catalog_managed(version) {
                    return refuse(&catalog_version(version));
                }
                let v = Some(version);
                let one = format!("templates/{name}.yml");
                let two = format!("templates/{name}/template.yml");
                vec![at(host, project, v, one), at(host, project, v, two)]
            }
            IncTarget::Unparsed(c) => refuse(if var(c) { NOT_LITERAL } else { NOT_COMPONENT }),
            IncTarget::Remote(_) | IncTarget::Template(_) => {
                vec![External::Refused(Refusal::NotFollowed)]
            }
            IncTarget::TooLong { local: false } => refuse(TOO_LONG),
            IncTarget::Local(_)
            | IncTarget::Glob(_)
            | IncTarget::TooLong { local: true }
            | IncTarget::Invalid => Vec::new(),
        }
    }
}

/// What a glob include with no match does (owner round 9, D348, §F.10): the
/// model half of the `strict-resolution` setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoMatch {
    /// The include cannot be followed: the pipeline is incomplete (D300).
    #[default]
    Strict,
    /// As GitLab: the include adds nothing and the pipeline stays complete.
    GitLab,
}

/// An include that the pipeline cannot follow: its label and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unfollowable {
    pub label: String,
    pub cause: Cause,
}

/// A local path without its leading `/`, `.` and empty segments (N5: lenient).
pub(crate) fn normalize(path: &str) -> Result<String, Cause> {
    let mut segs = Vec::new();
    for seg in path.strip_prefix('/').unwrap_or(path).split('/') {
        match seg {
            "" | "." => {}
            ".." => return Err(Cause::Outside),
            s => segs.push(s),
        }
    }
    if segs.is_empty() {
        return Err(Cause::NotFound);
    }
    Ok(segs.join("/"))
}

/// `path` with `$NAME`, `${NAME}` and `%NAME%` replaced by their computed
/// values (§6.6, L2): CI-file variables never apply.
fn expand(path: &str, computed: &Computed) -> Result<String, Cause> {
    let mut out = String::new();
    for tok in lex(path, true) {
        match tok {
            Tok::Lit(r) => out.push_str(&path[r]),
            Tok::Unsupported(r) => return Err(Cause::Unsupported(path[r].to_owned())),
            Tok::Var { name, .. } => match computed.get(&path[name.clone()]) {
                Some(Ok(v)) => out.push_str(&v),
                Some(Err(skip)) => return Err(Cause::Unknown(skip)),
                None => return Err(Cause::Var(path[name].to_owned())),
            },
        }
    }
    Ok(out)
}

/// The repository files a local include names: the path expanded against
/// `computed` only (§6.6), normalised, and globbed when it has a `*`.
/// A glob drops `includer`, the local file that holds the entry (M3, [G8]);
/// an explicit self-include stays, and the DFS reports its cycle.
pub(crate) fn local_targets(
    path: &str,
    loader: &mut Loader,
    computed: &Computed,
    includer: Option<&str>,
) -> Result<Vec<String>, Cause> {
    glob_targets(&expand(path, computed)?, loader, includer)
}

/// The repository files a path names, taken literally (no expansion): normalised,
/// and globbed when it has a `*`. A glob drops `includer` (M3, [G8]).
pub(crate) fn glob_targets(
    path: &str,
    loader: &mut Loader,
    includer: Option<&str>,
) -> Result<Vec<String>, Cause> {
    let rel = normalize(path)?;
    if !rel.contains('*') {
        return Ok(vec![rel]);
    }
    let found = loader.glob(&rel);
    let mut hits = found.rels.clone();
    if hits.is_empty() && !found.incomplete {
        return Err(Cause::NoMatch);
    }
    hits.retain(|h| Some(h.as_str()) != includer);
    if found.incomplete {
        return Err(Cause::Incomplete(hits));
    }
    Ok(hits)
}

/// The skip of an unfollowable include (class `follow`). `merged` is the
/// merged configuration: it tells a CI-file variable from a settings one (D313).
pub(crate) fn render(u: &Unfollowable, merged: &Map) -> Skip {
    let label = &u.label;
    let msg = match &u.cause {
        Cause::NotFollowed => {
            let text = format!("include {label} is not followed in this version");
            return Skip::new(ReasonClass::Follow, text);
        }
        Cause::FollowOff => {
            return Skip::new(ReasonClass::Follow, format!("include {label} {FOLLOW_OFF}"));
        }
        Cause::Phase(tail) => {
            return Skip::new(ReasonClass::Follow, format!("include {label} {tail}"));
        }
        Cause::NotFound => "not found".to_owned(),
        Cause::Read(m) | Cause::Parse(m) => m.clone(),
        Cause::Empty => "empty file".to_owned(),
        Cause::NotMapping => "not a mapping".to_owned(),
        Cause::Outside => "outside the repository".to_owned(),
        Cause::Unknown(s) => s.text.to_string(),
        Cause::Unsupported(t) => unsupported_text(t).text.into_owned(),
        Cause::Cycle => "include cycle".to_owned(),
        Cause::Budget => "more than 150 includes".to_owned(),
        Cause::NoMatch => "no file matches".to_owned(),
        Cause::Incomplete(_) => "the repository listing is incomplete".to_owned(),
        Cause::Invalid => "not a valid include entry".to_owned(),
        Cause::Var(x) => include_var(x, merged).text.into_owned(),
    };
    Skip::new(
        ReasonClass::Follow,
        format!("include {label} cannot be followed ({msg})"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::value::parse_map;
    use IncTarget::{Glob, Invalid, Local};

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
            .map(|i| (i.target, i.conditional))
            .collect()
    }

    fn local(p: &str) -> (IncTarget, bool) {
        (Local(p.into()), false)
    }

    /// The typed target of a label (`remote:`, `template:`, a project
    /// `p[@ref]:file`, else a component reference).
    fn external(l: &str) -> (IncTarget, bool) {
        let target = if let Some(u) = l.strip_prefix("remote:") {
            IncTarget::Remote(u.into())
        } else if let Some(t) = l.strip_prefix("template:") {
            IncTarget::Template(t.into())
        } else if let Some((at, file)) = l.split_once(':') {
            let (project, git_ref) = match at.split_once('@') {
                Some((p, r)) => (p, Some(r.to_owned())),
                None => (at, None),
            };
            IncTarget::Project {
                project: project.into(),
                git_ref,
                file: file.into(),
            }
        } else {
            match parse_component_ref(l) {
                Some(p) => IncTarget::Component {
                    host: p.host,
                    project: p.project,
                    name: p.name,
                    version: p.version,
                },
                None => IncTarget::Unparsed(l.into()),
            }
        };
        (target, false)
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
    fn map_local_glob_is_literal() {
        // D335: only a map-form `local:` with both `*` and `$` is a literal glob.
        let glob = "ci/$CI_PROJECT_NAME/*.yml";
        assert_eq!(
            forms(&format!("include:\n  - local: {glob}\n")),
            [(Glob(glob.into()), false)]
        );
        assert_eq!(forms(&format!("include: {glob}\n")), [local(glob)]);
        assert_eq!(forms(&format!("include:\n  - {glob}\n")), [local(glob)]);
        assert_eq!(
            forms("include:\n  - local: ci/*.yml\n  - local: ci/$X.yml\n"),
            [local("ci/*.yml"), local("ci/$X.yml")]
        );
    }

    #[test]
    fn include_null_is_none() {
        // [G1]/Array.wrap(..).compact: a null `include:` (only commented items) is no entry.
        assert_eq!(forms("include:\n"), []);
        assert_eq!(forms("include: ~\n"), []);
        assert_eq!(forms("include:\n  # - local: x.yml\n"), []);
    }

    #[test]
    fn include_null_item_dropped() {
        assert_eq!(forms("include:\n  -\n  - a.yml\n  - ~\n"), [local("a.yml")]);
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

    use pin_core::files::MemFiles;

    #[test]
    fn normalize_forms() {
        for p in ["/a/b.yml", "a/./b.yml", "a//b.yml", "a/b.yml"] {
            assert_eq!(normalize(p), Ok("a/b.yml".to_owned()), "{p}");
        }
        assert_eq!(normalize("../x.yml"), Err(Cause::Outside));
        assert_eq!(normalize("a/../x.yml"), Err(Cause::Outside));
        assert_eq!(normalize("/"), Err(Cause::NotFound));
        assert_eq!(normalize(""), Err(Cause::NotFound));
    }

    fn targets(path: &str, files: &MemFiles, computed: &Computed) -> Result<Vec<String>, Cause> {
        local_targets(path, &mut Loader::new(files), computed, None)
    }

    #[test]
    fn local_targets_computed() {
        let files = MemFiles::new();
        let c = Computed::new().with("P", Ok("proj".into()));
        assert_eq!(targets("$P.yml", &files, &c), Ok(vec!["proj.yml".into()]));
        assert_eq!(
            targets("${P}/x.yml", &files, &c),
            Ok(vec!["proj/x.yml".into()])
        );
        assert_eq!(
            targets("$P.yml", &files, &Computed::new()),
            Err(Cause::Var("P".into()))
        );
    }

    #[test]
    fn local_targets_unknown_and_unsupported() {
        let files = MemFiles::new();
        let skip = Skip::new(ReasonClass::UnknownValue, "no value");
        let c = Computed::new().with("P", Err(skip.clone()));
        assert_eq!(targets("$P.yml", &files, &c), Err(Cause::Unknown(skip)));
        assert_eq!(
            targets("${P:-x}.yml", &files, &c),
            Err(Cause::Unsupported("${P:-x}".into()))
        );
    }

    #[test]
    fn local_targets_percent_name() {
        let c = Computed::new().with("P", Ok("proj".into()));
        assert_eq!(
            targets("%P%.yml", &MemFiles::new(), &c),
            Ok(vec!["proj.yml".into()])
        );
    }

    #[test]
    fn local_targets_glob_sorted_and_ignored() {
        let files = MemFiles::new()
            .repo("ci/b.yml", "")
            .repo("ci/a.yml", "")
            .ignored("ci/c.yml", "")
            .repo("ci/sub/d.yml", "");
        assert_eq!(
            targets("/ci/*.yml", &files, &Computed::new()),
            Ok(vec!["ci/a.yml".into(), "ci/b.yml".into()])
        );
    }

    #[test]
    fn glob_targets_no_expansion() {
        let files = MemFiles::new().repo("ci/p/a.yml", "");
        assert_eq!(
            glob_targets("ci/$X/*.yml", &mut Loader::new(&files), None),
            Err(Cause::NoMatch)
        );
        // Guard: `local_targets` still expands first.
        let c = Computed::new().with("X", Ok("p".into()));
        assert_eq!(
            targets("ci/$X/*.yml", &files, &c),
            Ok(vec!["ci/p/a.yml".into()])
        );
    }

    #[test]
    fn local_targets_no_match() {
        let files = MemFiles::new().repo("ci/a.txt", "");
        assert_eq!(
            targets("ci/*.yml", &files, &Computed::new()),
            Err(Cause::NoMatch)
        );
    }

    #[test]
    fn local_targets_huge_glob_no_match() {
        // M1: a pattern too large for a regex matches nothing.
        let files = MemFiles::new().repo("ci/a.yml", "");
        assert_eq!(
            targets(&"a*".repeat(20_000), &files, &Computed::new()),
            Err(Cause::NoMatch)
        );
    }

    #[test]
    fn glob_skips_its_includer() {
        let files = MemFiles::new()
            .repo("ci/all.yml", "")
            .repo("ci/build.yml", "");
        let got = local_targets(
            "ci/*.yml",
            &mut Loader::new(&files),
            &Computed::new(),
            Some("ci/all.yml"),
        );
        assert_eq!(got, Ok(vec!["ci/build.yml".into()]));
    }

    #[test]
    fn explicit_self_include_is_cycle() {
        let files = MemFiles::new().repo("ci/all.yml", "");
        let got = local_targets(
            "ci/all.yml",
            &mut Loader::new(&files),
            &Computed::new(),
            Some("ci/all.yml"),
        );
        assert_eq!(
            got,
            Ok(vec!["ci/all.yml".into()]),
            "kept: the DFS reports the cycle"
        );
    }

    #[test]
    fn render_unsupported_uses_shared_texts() {
        // final L2, D329: rows 31-32 inside the follow wrapper.
        let u = |t: &str| Unfollowable {
            label: "a.yml".into(),
            cause: Cause::Unsupported(t.into()),
        };
        let none = parse_map("job: {}\n");
        for (tok, text) in [
            ("$$", "$$ escape (not modelled)"),
            ("$[[ inputs.a ]]", "$[[ inputs.a ]] interpolation (step 2)"),
        ] {
            let s = render(&u(tok), &none);
            assert_eq!(s.class, ReasonClass::Follow);
            assert_eq!(s.text, format!("include a.yml cannot be followed ({text})"));
        }
    }

    #[test]
    fn render_every_cause() {
        let u = |label: &str, cause| Unfollowable {
            label: label.into(),
            cause,
        };
        let none = parse_map(
            "job: {}
",
        );
        let text = |u: Unfollowable, m: &Map| {
            let s = render(&u, m);
            assert_eq!(s.class, ReasonClass::Follow, "{u:?}");
            s.text
        };
        let cases = [
            (
                Cause::NotFound,
                "include a.yml cannot be followed (not found)",
            ),
            (
                Cause::Read("EACCES".into()),
                "include a.yml cannot be followed (EACCES)",
            ),
            (
                Cause::Parse("bad".into()),
                "include a.yml cannot be followed (bad)",
            ),
            (
                Cause::Empty,
                "include a.yml cannot be followed (empty file)",
            ),
            (
                Cause::NotMapping,
                "include a.yml cannot be followed (not a mapping)",
            ),
            (
                Cause::Outside,
                "include a.yml cannot be followed (outside the repository)",
            ),
            (
                Cause::Unknown(Skip::new(ReasonClass::UnknownValue, "no value")),
                "include a.yml cannot be followed (no value)",
            ),
            (
                Cause::Unsupported("${X:-y}".into()),
                "include a.yml cannot be followed (unsupported expansion ${X:-y})",
            ),
            (
                Cause::Cycle,
                "include a.yml cannot be followed (include cycle)",
            ),
            (
                Cause::Budget,
                "include a.yml cannot be followed (more than 150 includes)",
            ),
            (
                Cause::NoMatch,
                "include a.yml cannot be followed (no file matches)",
            ),
            (
                Cause::Invalid,
                "include a.yml cannot be followed (not a valid include entry)",
            ),
            (
                Cause::Phase("is not read (no local copy; api-includes = false)".into()),
                "include a.yml is not read (no local copy; api-includes = false)",
            ),
            (
                Cause::Phase("could not be read (HTTP 404)".into()),
                "include a.yml could not be read (HTTP 404)",
            ),
            (
                Cause::FollowOff,
                "include a.yml is not followed (follow = false)",
            ),
            (
                Cause::NotFollowed,
                "include a.yml is not followed in this version",
            ),
        ];
        for (cause, want) in cases {
            assert_eq!(text(u("a.yml", cause), &none), want);
        }
        let var = || u("$P.yml", Cause::Var("P".into()));
        assert_eq!(
            text(var(), &parse_map("variables:\n  P: x\n")),
            "include $P.yml cannot be followed ($P in include: (CI-file variables do not apply here; GitLab reads it as empty))"
        );
        assert_eq!(
            text(var(), &none),
            "include $P.yml cannot be followed ($P in include: (a settings or trigger variable))"
        );
    }
}

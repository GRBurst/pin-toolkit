//! The include DFS and the merge of the pipeline (V §6.1 Merge order; D300-D302).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::Rc;

use pin_core::follow::{External, LIMIT, NOT_READ_OFF, TOO_LARGE};
use pin_core::origin::FileId;

use super::budget;
use super::external::reads_of;
use super::include::{
    Cause, IncTarget, Include, NoMatch, TOO_LONG, Unfollowable, glob_targets, includes,
    local_targets, server_of,
};
use super::load::{FileModel, LoadError, Loader};
use super::value::{Map, Scalar, Value, deep_merge};
use crate::vars::Computed;

/// The merged configuration of one root and what the merge learned (D300-D302).
#[derive(Debug)]
pub(crate) struct Pipeline {
    /// The merged top-level mapping, without `include:`.
    pub config: Map,
    /// Every merged file: the root first, then in first-seen DFS order.
    pub files: Vec<FileId>,
    /// The includes that could not be followed, in DFS order.
    pub broken: Vec<Unfollowable>,
    /// Files reached through a `rules:` include, transitively (D302).
    pub conditional: BTreeSet<FileId>,
    /// D379: what the conditional includes override.
    pub shadowed: Shadowed,
}

/// D379: what a pipeline's conditional includes override, read whenever the
/// rule does not match.
#[derive(Debug, Default)]
pub(crate) struct Shadowed {
    /// The replaced scalar sites, with the overriding rel (frozen).
    pub sites: BTreeMap<(FileId, usize), String>,
    /// H-2 (T45): each replaced value, with its top-level key and the
    /// overriding rel, which the values share (D703); the occurrence scan
    /// reads it.
    pub values: Vec<(Rc<str>, Value, Rc<str>)>,
    /// T45 R-1: the first rel that replaces an `extends` or a `!reference`,
    /// whose reads the scan cannot list; the pipeline is gated.
    pub opaque: Option<String>,
    /// R-3 (D383): the scalar sites of the values that replace one.
    pub replaced: HashSet<(FileId, usize)>,
}

/// The most include occurrences one pipeline may expand (GitLab's limit, [G1]).
const MAX_INCLUDES: usize = 150;

/// Merges `root` with its includes: nested includes first, includes in order,
/// the root's own configuration last; maps deep-merge, the rest is replaced.
pub(crate) fn merge_pipeline(
    loader: &mut Loader,
    root: &Rc<FileModel>,
    computed: &Computed,
    no_match: NoMatch,
) -> Pipeline {
    let mut walk = Walk {
        loader,
        computed,
        server: server_of(computed),
        no_match,
        stack: Vec::new(),
        outer: Vec::new(),
        count: 0,
        exhausted: false,
        out: Pipeline {
            config: Map::default(),
            files: vec![root.id],
            broken: Vec::new(),
            conditional: BTreeSet::new(),
            shadowed: Shadowed::default(),
        },
    };
    walk.out.config = walk.expand(root, false);
    walk.out
}

struct Walk<'a, 'f> {
    loader: &'a mut Loader<'f>,
    computed: &'a Computed,
    /// The run's §6.5 server (`CI_SERVER_FQDN`), asked once.
    server: Result<String, String>,
    no_match: NoMatch,
    stack: Vec<FileId>,
    /// T3d: each enclosing level's accumulator when it expands the include
    /// being walked, outermost first.
    outer: Vec<Value>,
    count: usize,
    exhausted: bool,
    out: Pipeline,
}

impl Walk<'_, '_> {
    fn broken(&mut self, label: &str, cause: Cause) {
        let label = label.to_owned();
        self.out.broken.push(Unfollowable { label, cause });
    }

    /// Why an external include is not read (D457, D467, D513; §F.5 "plugin
    /// side"): `follow = false` first, `remote:`/`template:` never followed,
    /// else the tail the phase stored for the last alternative it tried; with
    /// nothing stored, the include limit if the phase reached it (D695) or
    /// one of `api-includes` and `api-sources` is on (D483), else row 82's
    /// text.
    fn external_cause(&self, target: &IncTarget, alts: &[External], nested: bool) -> Cause {
        if !self.loader.follows() {
            return Cause::FollowOff;
        }
        if matches!(target, IncTarget::Remote(_) | IncTarget::Template(_)) {
            return Cause::NotFollowed;
        }
        let l = &self.loader;
        match l.unread_tail(alts, nested) {
            Some(tail) => Cause::Phase(tail),
            None if l.limit_reached() || l.api_includes() || l.api_sources() => {
                Cause::Phase(format!("could not be read ({LIMIT})"))
            }
            None => Cause::Phase(format!("is not read ({NOT_READ_OFF})")),
        }
    }

    /// One include toward `MAX_INCLUDES`; past it, `label` is recorded and the
    /// walk stops. T43 M2: a failed or no-match entry counts too, as GitLab
    /// counts entries; a glob counts once per file it includes.
    fn count(&mut self, label: &str) -> bool {
        self.count += 1;
        if self.count > MAX_INCLUDES && !self.exhausted {
            self.exhausted = true;
            self.broken(label, Cause::Budget);
        }
        !self.exhausted
    }

    /// `m`'s configuration with its includes merged underneath it.
    fn expand(&mut self, m: &Rc<FileModel>, conditional: bool) -> Map {
        let mut own = match &m.config {
            Some(Value::Map(c)) => (**c).clone(),
            _ => Map::default(),
        };
        // [G8]: every local file is a `File::Local` parent, `.gitlab-ci.yml` too.
        let includer = Some(m.rel.as_str());
        let origin = self.loader.origin(m.id);
        self.stack.push(m.id);
        let mut acc = Value::Map(Rc::new(Map::default()));
        for inc in includes(&own) {
            if self.exhausted {
                break;
            }
            // D445: a followed file's includes are read from its own project;
            // D575: their reads are looked up apart from the run files'.
            let (label, alts) = reads_of(&inc, origin.as_ref(), &self.server);
            if !alts.is_empty() {
                let nested = origin.is_some();
                self.external(&inc, (&label, &alts, nested), &mut acc, conditional);
                continue;
            }
            let (path, found) = match inc.target {
                IncTarget::Invalid => {
                    if self.count(&inc.written) {
                        self.broken(&inc.written, Cause::Invalid);
                    }
                    continue;
                }
                // Written in a run file: a followed one's is refused above.
                IncTarget::TooLong { .. } => {
                    if self.count(&inc.written) {
                        let why = format!("could not be read ({TOO_LONG})");
                        self.broken(&inc.written, Cause::Phase(why));
                    }
                    continue;
                }
                IncTarget::Local(path) => {
                    let found = local_targets(&path, self.loader, self.computed, includer);
                    (path, found)
                }
                // D335: a map-form glob with `$` is taken literally.
                IncTarget::Glob(path) => {
                    let found = glob_targets(&path, self.loader, includer);
                    (path, found)
                }
                _ => continue,
            };
            match found {
                // D348, once for the plain and the D335 glob: GitLab includes nothing.
                Err(Cause::NoMatch) if self.no_match == NoMatch::GitLab => {
                    self.count(&path);
                }
                Err(cause) => {
                    if self.count(&path) {
                        self.broken(&path, cause);
                    }
                }
                Ok(rels) => {
                    let label = |rel: &str| {
                        if path.contains('*') {
                            rel.to_owned()
                        } else {
                            path.clone()
                        }
                    };
                    for rel in rels {
                        let c = conditional || inc.conditional;
                        self.outer.push(acc.clone());
                        let sub = self.include(&rel, &label(&rel), c);
                        self.outer.pop();
                        self.fold(&mut acc, sub, &rel, (conditional, c));
                    }
                }
            }
        }
        self.stack.pop();
        own.remove("include");
        match deep_merge(&acc, &Value::Map(Rc::new(own))) {
            Value::Map(m) => Rc::unwrap_or_clone(m),
            _ => Map::default(),
        }
    }

    /// One external include `inc` (`alts` its reads, `nested`: written in a
    /// followed file, D575): the first alternative the phase read is merged
    /// like a local include (D463); else why not.
    fn external(
        &mut self,
        inc: &Include,
        (label, alts, nested): (&str, &[External], bool),
        acc: &mut Value,
        conditional: bool,
    ) {
        if !self.count(label) {
            return;
        }
        let read = self
            .loader
            .follows()
            .then(|| self.loader.load_followed(alts, nested));
        let file = match read.flatten() {
            Some(Ok(file)) => file,
            Some(Err(e)) => return self.broken(label, e.into()),
            None => {
                let cause = self.external_cause(&inc.target, alts, nested);
                return self.broken(label, cause);
            }
        };
        let c = conditional || inc.conditional;
        self.outer.push(acc.clone());
        let sub = self.merge_file(&file, label, c);
        self.outer.pop();
        self.fold(acc, sub, label, (conditional, c));
    }

    /// Merges `sub` (an include's configuration) into `acc`; `rel` names the
    /// include, `c` whether it is conditional, `conditional` its includer.
    fn fold(
        &mut self,
        acc: &mut Value,
        sub: Option<Map>,
        rel: &str,
        (conditional, c): (bool, bool),
    ) {
        let Some(sub) = sub else { return };
        let sub = Value::Map(Rc::new(sub));
        if c {
            // T3d: what the conditional sub replaces may be merged at any
            // enclosing level; under a conditional includer, its own call
            // covers it.
            let base = match conditional {
                true => acc.clone(),
                false => self.context(acc),
            };
            let out = &mut self.out.shadowed;
            overridden(
                &base,
                &sub,
                (&rel.into(), None, ""),
                out,
                &mut HashSet::new(),
            );
        }
        *acc = deep_merge(acc, &sub);
    }

    /// What is merged before an include at this level: every enclosing
    /// level's accumulator, outermost first, then `acc`.
    fn context(&self, acc: &Value) -> Value {
        let Some((first, rest)) = self.outer.split_first() else {
            return acc.clone();
        };
        let levels = rest.iter().chain([acc]);
        levels.fold(first.clone(), |b, o| deep_merge(&b, o))
    }

    /// One include occurrence: its expanded configuration, or `None` after
    /// recording why it is not followed.
    fn include(&mut self, rel: &str, label: &str, conditional: bool) -> Option<Map> {
        if self.exhausted || !self.count(label) {
            return None;
        }
        let file = match self.loader.load(rel) {
            Ok(f) => f,
            Err(e) => {
                self.broken(label, e.into());
                return None;
            }
        };
        self.merge_file(&file, label, conditional)
    }

    /// The expanded configuration of a loaded include `file`, or `None` after
    /// recording why it is not followed.
    fn merge_file(&mut self, file: &Rc<FileModel>, label: &str, conditional: bool) -> Option<Map> {
        if self.stack.contains(&file.id) {
            self.broken(label, Cause::Cycle);
            return None;
        }
        match &file.config {
            None => self.broken(label, Cause::Empty),
            Some(Value::Map(_)) => {
                if conditional {
                    self.out.conditional.insert(file.id);
                }
                if !self.out.files.contains(&file.id) {
                    self.out.files.push(file.id);
                }
                return Some(self.expand(file, conditional));
            }
            Some(_) => self.broken(label, Cause::NotMapping),
        }
        None
    }
}

/// D379: the sites of `base`'s values that `over` replaces, a scalar or the
/// scalars of a replaced map (`NAME: {value: …}`), mapped to `rel`, and every
/// replaced value under its top-level key `top` (H-2, T45). Only common keys
/// are walked, each pair of maps once (aliases share maps).
fn overridden(
    base: &Value,
    over: &Value,
    (rel, top, key): (&Rc<str>, Option<&Rc<str>>, &str),
    out: &mut Shadowed,
    seen: &mut HashSet<(*const Map, *const Map)>,
) {
    let mut put = |s: &Scalar| {
        let key = (s.site.file, s.site.span.start);
        out.sites.entry(key).or_insert_with(|| rel.to_string());
    };
    match (base, over) {
        (Value::Map(b), Value::Map(o)) => {
            if !seen.insert((Rc::as_ptr(b), Rc::as_ptr(o))) {
                return;
            }
            for (k, w) in o.iter() {
                if let Some(v) = b.get(k) {
                    let top = top.map_or_else(|| Rc::from(k), Rc::clone);
                    overridden(v, w, (rel, Some(&top), k), out, seen);
                }
            }
            return;
        }
        (Value::Scalar(s), _) => put(s),
        (Value::Map(b), _) => (b.iter()).for_each(|(_, v)| {
            if let Value::Scalar(s) = v {
                put(s)
            }
        }),
        _ => {}
    }
    let reference = |v: &Value| matches!(v, Value::Reference(..));
    let items = match base {
        Value::Seq(xs) => xs.iter().any(reference),
        _ => false,
    };
    if key == "extends" || reference(base) || items {
        out.opaque.get_or_insert_with(|| rel.to_string());
    }
    if budget::spend(budget::copy_units(0)) {
        if let Value::Scalar(o) = over {
            out.replaced.insert((o.site.file, o.site.span.start));
        }
        let top = top.map_or_else(|| Rc::from(""), Rc::clone);
        out.values.push((top, base.clone(), Rc::clone(rel)));
    }
}

impl From<LoadError> for Cause {
    fn from(e: LoadError) -> Self {
        match e {
            LoadError::NotFound => Cause::NotFound,
            LoadError::Read(m) => Cause::Read(m),
            LoadError::Parse(m) => Cause::Parse(m),
            LoadError::TooLarge => Cause::Phase(format!("could not be read ({TOO_LARGE})")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::files::{MemFiles, ProjectFiles};

    fn merge(files: &MemFiles, root: &str) -> Pipeline {
        let mut loader = Loader::new(files);
        let root = loader.load(root).expect("root loads");
        merge_pipeline(&mut loader, &root, &Computed::new(), NoMatch::Strict)
    }

    /// `variables.<name>` of the merged configuration.
    fn var(p: &Pipeline, name: &str) -> String {
        match p.config.get("variables") {
            Some(Value::Map(v)) => match v.get(name) {
                Some(Value::Scalar(s)) => s.value.clone(),
                other => panic!("{name}: {other:?}"),
            },
            other => panic!("variables: {other:?}"),
        }
    }

    fn defs(include: &str, vars: &str) -> String {
        format!("{include}variables:\n{vars}")
    }

    fn causes(p: &Pipeline) -> Vec<(&str, &Cause)> {
        p.broken
            .iter()
            .map(|u| (u.label.as_str(), &u.cause))
            .collect()
    }

    #[test]
    fn nested_first_then_later_wins_then_root() {
        let files = MemFiles::new()
            .run(
                "root.yml",
                &defs("include: [a.yml, b.yml]\n", "  Z: root\n"),
            )
            .repo("a.yml", &defs("include: [c.yml]\n", "  X: a\n  Y: a\n"))
            .repo("b.yml", "variables:\n  X: b\n  Z: b\n")
            .repo("c.yml", "variables:\n  X: c\n  Y: c\n");
        let p = merge(&files, "root.yml");
        assert_eq!(var(&p, "X"), "b");
        assert_eq!(var(&p, "Y"), "a");
        assert_eq!(var(&p, "Z"), "root");
        assert!(p.config.get("include").is_none());
    }

    #[test]
    fn include_order_permutations() {
        let perms = [
            ["a", "b", "c"],
            ["a", "c", "b"],
            ["b", "a", "c"],
            ["b", "c", "a"],
            ["c", "a", "b"],
            ["c", "b", "a"],
        ];
        for perm in perms {
            let list = perm.map(|n| format!("{n}.yml")).join(", ");
            let mut files = MemFiles::new().run("root.yml", &format!("include: [{list}]\n"));
            for n in ["a", "b", "c"] {
                files = files.repo(&format!("{n}.yml"), &format!("variables:\n  X: {n}\n"));
            }
            let p = merge(&files, "root.yml");
            assert_eq!(var(&p, "X"), perm[2], "{perm:?}");
        }
    }

    #[test]
    fn duplicate_include_last_occurrence_wins() {
        let files = MemFiles::new()
            .run("root.yml", "include: [a.yml, b.yml, a.yml]\n")
            .repo("a.yml", "variables:\n  X: a\n")
            .repo("b.yml", "variables:\n  X: b\n");
        let p = merge(&files, "root.yml");
        assert_eq!(var(&p, "X"), "a");
        assert_eq!(p.files, [FileId(0), FileId(1), FileId(2)]);
        assert!(p.broken.is_empty());
    }

    #[test]
    fn cycle_is_unfollowable() {
        let files = MemFiles::new()
            .run("root.yml", "include: a.yml\n")
            .repo("a.yml", "include: b.yml\nvariables:\n  A: 1\n")
            .repo("b.yml", "include: a.yml\nvariables:\n  B: 1\n");
        let p = merge(&files, "root.yml");
        assert_eq!(causes(&p), [("a.yml", &Cause::Cycle)]);
        assert_eq!((var(&p, "A"), var(&p, "B")), ("1".into(), "1".into()));
        let files = MemFiles::new().run("root.yml", "include: root.yml\n");
        assert_eq!(
            causes(&merge(&files, "root.yml")),
            [("root.yml", &Cause::Cycle)]
        );
    }

    #[test]
    fn budget_150() {
        let with = |n: usize| {
            let list = vec!["x.yml"; n].join(", ");
            let files = MemFiles::new()
                .run("root.yml", &format!("include: [{list}]\n"))
                .repo("x.yml", "variables:\n  X: x\n");
            merge(&files, "root.yml")
        };
        assert!(with(150).broken.is_empty());
        let p = with(151);
        assert_eq!(causes(&p), [("x.yml", &Cause::Budget)]);
        assert_eq!(var(&p, "X"), "x", "the first 150 are merged");
    }

    /// T43 M2 (review: 20k no-match glob includes each listed the repository):
    /// every include entry counts toward `MAX_INCLUDES`, as GitLab counts
    /// entries, a failed or no-match one too.
    #[test]
    fn nomatch_globs_counted() {
        let globs = "  - local: 'none/*.yml'\n".repeat(149);
        let text = format!("include:\n{globs}  - project: g/p\n    file: a.yml\n  - x.yml\n");
        let files = MemFiles::new()
            .run("root.yml", &text)
            .repo("x.yml", "variables:\n  X: x\n");
        let mut loader = Loader::new(&files);
        let root = loader.load("root.yml").unwrap();
        let p = merge_pipeline(&mut loader, &root, &Computed::new(), NoMatch::GitLab);
        let last = causes(&p)
            .last()
            .map(|(l, c)| (l.to_string(), (*c).clone()));
        assert_eq!(last, Some(("x.yml".to_string(), Cause::Budget)));
        assert!(p.config.get("variables").is_none(), "x.yml is not merged");
    }

    /// M-4 (T45): `MemFiles` whose listing is incomplete.
    struct Partial(MemFiles);

    impl ProjectFiles for Partial {
        fn run_files(&self) -> &[pin_core::files::ProjectFile] {
            self.0.run_files()
        }
        fn get(&self, rel: &str) -> Option<&pin_core::files::ProjectFile> {
            self.0.get(rel)
        }
        fn glob(&self, pattern: &str) -> pin_core::files::Globbed {
            let incomplete = true;
            pin_core::files::Globbed {
                incomplete,
                ..self.0.glob(pattern)
            }
        }
        fn file(&self, id: FileId) -> Option<&pin_core::files::ProjectFile> {
            self.0.file(id)
        }
    }

    /// M-4 (T45): a glob over an incomplete listing is followed in neither
    /// mode, though it matches: a missing file may override a variable.
    #[test]
    fn incomplete_glob_is_broken() {
        let files = Partial(
            MemFiles::new()
                .run("root.yml", "include: 'ci/*.yml'\n")
                .repo("ci/a.yml", "variables: {X: a}\n"),
        );
        for mode in [NoMatch::Strict, NoMatch::GitLab] {
            let mut loader = Loader::new(&files);
            let root = loader.load("root.yml").unwrap();
            let p = merge_pipeline(&mut loader, &root, &Computed::new(), mode);
            let got: Vec<_> = causes(&p).into_iter().map(|(_, c)| c.clone()).collect();
            assert_eq!(
                got,
                [Cause::Incomplete(vec!["ci/a.yml".into()])],
                "{mode:?}"
            );
        }
    }

    #[test]
    fn missing_and_unparseable_and_external_recorded() {
        let files = MemFiles::new()
            .run(
                "root.yml",
                "include:\n  - missing.yml\n  - bad.yml\n  - empty.yml\n  - seq.yml\n  - template: T.yml\n  - project: g/p\n    file: f.yml\n  - local: a.yml\n    project: g/p\n  - ci/*.none\n  - ../out.yml\n  - ok.yml\n",
            )
            .repo("bad.yml", "a: [\n")
            .repo("empty.yml", "")
            .repo("seq.yml", "- a\n")
            .repo("ok.yml", "variables:\n  X: ok\n");
        let p = merge(&files, "root.yml");
        let got: Vec<(&str, &str)> = p
            .broken
            .iter()
            .map(|u| {
                let kind = match &u.cause {
                    Cause::NotFound => "not-found",
                    Cause::Parse(_) => "parse",
                    Cause::Empty => "empty",
                    Cause::NotMapping => "not-mapping",
                    Cause::NotFollowed | Cause::Phase(_) => "external",
                    Cause::Invalid => "invalid",
                    Cause::NoMatch => "no-match",
                    Cause::Outside => "outside",
                    other => panic!("{other:?}"),
                };
                (u.label.as_str(), kind)
            })
            .collect();
        assert_eq!(
            got,
            [
                ("missing.yml", "not-found"),
                ("bad.yml", "parse"),
                ("empty.yml", "empty"),
                ("seq.yml", "not-mapping"),
                ("template:T.yml", "external"),
                ("g/p:f.yml", "external"),
                ("local+project", "invalid"),
                ("ci/*.none", "no-match"),
                ("../out.yml", "outside"),
            ]
        );
        assert_eq!(var(&p, "X"), "ok", "the rest still merges");
    }

    #[test]
    fn conditional_is_transitive() {
        let files = MemFiles::new()
            .run(
                "root.yml",
                "include:\n  - local: a.yml\n    rules:\n      - if: $X\n  - plain.yml\n",
            )
            .repo("a.yml", "include: b.yml\n")
            .repo("b.yml", "x: 1\n")
            .repo("plain.yml", "y: 1\n");
        let p = merge(&files, "root.yml");
        assert_eq!(p.conditional, BTreeSet::from([FileId(1), FileId(2)]));
        assert_eq!(p.files, [FileId(0), FileId(1), FileId(2), FileId(3)]);
    }

    /// D379 (T43 M1): the value sites a conditional include overrides, a
    /// scalar and a map-form value; a later plain include overrides nothing
    /// conditionally, and keys the conditional file adds hide nothing.
    #[test]
    fn conditional_override_records_shadowed() {
        let files = MemFiles::new()
            .run(
                "root.yml",
                "include: [{local: base.yml}, {local: over.yml, rules: [{if: $X}]}, last.yml]\n",
            )
            .repo(
                "base.yml",
                "variables: {A: \"1\", B: {value: \"2\"}, C: \"3\"}\n",
            )
            .repo("over.yml", "variables: {A: \"9\", B: \"9\", N: \"9\"}\n")
            .repo("last.yml", "variables: {C: \"8\"}\n");
        let p = merge(&files, "root.yml");
        let at = |text: &str| {
            (
                FileId(1),
                "variables: {A: \"1\", B: {value: \"2\"}, C: \"3\"}\n"
                    .find(text)
                    .unwrap(),
            )
        };
        let want = [at("\"1\""), at("\"2\"")].map(|k| (k, "over.yml".to_string()));
        assert_eq!(p.shadowed.sites, BTreeMap::from(want));
    }

    #[test]
    fn glob_include_does_not_include_itself() {
        let files = MemFiles::new()
            .run("root.yml", "include: ci/all.yml\n")
            .repo("ci/all.yml", "include: 'ci/*.yml'\n")
            .repo("ci/build.yml", "variables:\n  X: b\n");
        let p = merge(&files, "root.yml");
        assert!(p.broken.is_empty(), "{:?}", p.broken);
        assert_eq!(var(&p, "X"), "b");
    }

    #[test]
    fn root_glob_skips_gitlab_ci_yml() {
        // [G8]: the repository config is itself a `File::Local` parent (GitLab's
        // `project_setting.rb`), so a glob skips its match of `.gitlab-ci.yml`.
        let files = MemFiles::new()
            .run(".gitlab-ci.yml", "include: '*.yml'\n")
            .repo("a.yml", "job:\n  script: [x]\n");
        let p = merge(&files, ".gitlab-ci.yml");
        assert!(p.broken.is_empty(), "{:?}", p.broken);
        assert!(p.config.get("job").is_some(), "a.yml merged");
    }
}

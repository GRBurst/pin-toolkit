//! The variable core of the pipeline model: the lexer, `Computed`, bindings,
//! scopes and `compose` (V §6.3-§6.6; D294, D316).
// D314: unused until `evaluate` calls it (T25 removes this line).
#![cfg_attr(not(test), allow(dead_code))]
// D314, test builds: the same pieces, unused outside the tests until T25.
#![cfg_attr(test, allow(dead_code))]

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use pin_core::origin::{DefId, Definition, FileId, Skip};
use pin_core::report::ReasonClass;

use crate::pipeline::structure::KEYWORDS;
use crate::pipeline::value::{Inherit, Map, Scalar, Value, inherit};

/// One token of a value: literal text, a variable (`name` is the NAME, `all`
/// the whole token), or an unsupported form (D294 (3)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    Lit(Range<usize>),
    Var {
        name: Range<usize>,
        all: Range<usize>,
    },
    Unsupported(Range<usize>),
}

/// Splits `s` into tokens. `$NAME` and `${NAME}` are variables; `%NAME%` is
/// one only with `percent` (definition values).
pub(crate) fn lex(s: &str, percent: bool) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut lit = 0;
    let mut i = 0;
    while i < s.len() {
        let tok = match s.as_bytes()[i] {
            b'$' => dollar(s, i),
            b'%' if percent => percent_var(s, i),
            _ => None,
        };
        match tok {
            Some((t, end)) => {
                if lit < i {
                    out.push(Tok::Lit(lit..i));
                }
                out.push(t);
                i = end;
                lit = end;
            }
            None => i += s[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    if lit < s.len() {
        out.push(Tok::Lit(lit..s.len()));
    }
    out
}

/// The end of the NAME (`[A-Za-z0-9_]+`) that starts at `from`.
fn name_end(s: &str, from: usize) -> usize {
    let n = s.as_bytes()[from..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    from + n
}

/// The token of a `$` at `i` and its end.
fn dollar(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let rest = &s[at..];
    if rest.starts_with('{') {
        let end = name_end(s, at + 1);
        if end > at + 1 && s[end..].starts_with('}') {
            let name = at + 1..end;
            return Some((
                Tok::Var {
                    name,
                    all: i..end + 1,
                },
                end + 1,
            ));
        }
        let end = s[i..].find('}').map_or(s.len(), |p| i + p + 1);
        return Some((Tok::Unsupported(i..end), end));
    }
    if rest.starts_with("[[") {
        let end = s[i..].find("]]").map_or(s.len(), |p| i + p + 2);
        return Some((Tok::Unsupported(i..end), end));
    }
    let end = name_end(s, at);
    if end > at {
        return Some((
            Tok::Var {
                name: at..end,
                all: i..end,
            },
            end,
        ));
    }
    let end = at + s[at..].chars().next().map_or(0, char::len_utf8);
    Some((Tok::Unsupported(i..end), end))
}

/// `%NAME%` at `i` and its end, or `None` when `%` is literal.
fn percent_var(s: &str, i: usize) -> Option<(Tok, usize)> {
    let at = i + 1;
    let end = name_end(s, at);
    (end > at && s[end..].starts_with('%')).then(|| {
        (
            Tok::Var {
                name: at..end,
                all: i..end + 1,
            },
            end + 1,
        )
    })
}

/// What a `$NAME` resolves to in a scope (V §6.3): a definition, or why its
/// value cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    Def(DefId),
    Unreadable(Skip),
}

/// Every definition of the run, one `DefId` per (file, `span.start`, name)
/// (D309). `values` keeps the scalar each definition reads.
#[derive(Default)]
pub(crate) struct Defs {
    list: Vec<Definition>,
    values: Vec<Rc<Scalar>>,
    index: HashMap<(FileId, usize, String), DefId>,
}

/// The two reader hooks of V1c (D294 (c)): the conditional freeze of a
/// definition (row 42) and the `f:l` display of a file (row 25).
pub(crate) struct ScopeCtx<'a> {
    pub frozen: &'a dyn Fn(&Scalar, &str) -> Option<Skip>,
    pub display: &'a dyn Fn(FileId) -> String,
}

/// The top-level `variables:` of the merged configuration (§6.3 step 2).
#[derive(Debug, Default)]
pub(crate) struct Globals {
    pub vars: BTreeMap<String, Binding>,
    pub failed: Option<Skip>,
}

/// The variables a job sees, with the failure that makes every use of it
/// skip (VD27).
#[derive(Debug, Default)]
pub(crate) struct Scope {
    pub vars: BTreeMap<String, Binding>,
    pub failed: Option<Skip>,
}

/// The D309 scope string of a definition, from its top-level key.
pub(crate) fn def_scope(top: Option<&str>) -> String {
    match top {
        None | Some("variables" | "image" | "services") => "top-level".to_string(),
        Some("default") => "default".to_string(),
        Some(k) if KEYWORDS.contains(&k) => format!("key {k}"),
        Some(k) if k.starts_with('.') => format!("hidden job {k}"),
        Some(k) => format!("job {k}"),
    }
}

impl Defs {
    /// The definition of `name` written at scalar `s`, created on first
    /// read; a later freeze upgrades it (row 42).
    fn add(&mut self, name: &str, s: &Rc<Scalar>, ctx: &ScopeCtx) -> DefId {
        let frozen = (ctx.frozen)(s, name);
        let key = (s.site.file, s.site.span.start, name.to_string());
        if let Some(&id) = self.index.get(&key) {
            let def = &mut self.list[id.0 as usize];
            if def.frozen.is_none() {
                def.frozen = frozen;
            }
            return id;
        }
        let id = DefId(u32::try_from(self.list.len()).expect("fewer than 2^32 definitions"));
        self.list.push(Definition {
            id,
            name: name.to_string(),
            at: s.site.clone(),
            scope: def_scope(s.top.as_deref()),
            frozen,
        });
        self.values.push(Rc::clone(s));
        self.index.insert(key, id);
        id
    }

    /// The scalar a definition reads.
    pub(crate) fn value(&self, id: DefId) -> &Scalar {
        &self.values[id.0 as usize]
    }
}

/// Reads one `variables:` entry (D294 (2)).
pub(crate) fn read_binding(name: &str, v: &Value, defs: &mut Defs, ctx: &ScopeCtx) -> Binding {
    match v {
        Value::Scalar(s) if !s.null => Binding::Def(defs.add(name, s, ctx)),
        Value::Broken(k) => Binding::Unreadable((**k).clone()),
        _ => Binding::Unreadable(Skip::new(
            ReasonClass::UnknownValue,
            format!("${name} has no string value"),
        )),
    }
}

/// The variables of a map, each read by [`read_binding`].
fn bindings_of(m: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> BTreeMap<String, Binding> {
    m.iter()
        .map(|(k, v)| (k.to_string(), read_binding(k, v, defs, ctx)))
        .collect()
}

/// The top-level `variables:` of `config` (§6.3 step 2, L5).
pub(crate) fn global_bindings(config: &Map, defs: &mut Defs, ctx: &ScopeCtx) -> Globals {
    match config.get("variables") {
        Some(Value::Map(m)) => Globals {
            vars: bindings_of(m, defs, ctx),
            failed: None,
        },
        Some(Value::Broken(s)) => Globals {
            vars: BTreeMap::new(),
            failed: Some((**s).clone()),
        },
        _ => Globals::default(),
    }
}

/// The scope of one job (§6.3 step 3, VD27): `written` is the job as
/// written, `job` the job after `extends` and `!reference`.
pub(crate) fn job_scope(
    name: &str,
    written: Option<&Map>,
    job: &Map,
    global: &Globals,
    defs: &mut Defs,
    ctx: &ScopeCtx,
) -> Scope {
    let mut scope = Scope {
        vars: match inherit(job, "variables") {
            Inherit::All => global.vars.clone(),
            Inherit::Nothing => BTreeMap::new(),
            Inherit::Only(names) => global
                .vars
                .iter()
                .filter(|(k, _)| names.contains(*k))
                .map(|(k, b)| (k.clone(), b.clone()))
                .collect(),
        },
        failed: global.failed.clone(),
    };
    match job.get("variables") {
        Some(Value::Map(m)) => scope.vars.extend(bindings_of(m, defs, ctx)),
        Some(Value::Broken(s)) => scope.failed = Some((**s).clone()),
        _ => {}
    }
    let written_empty = matches!(
        written.and_then(|w| w.get("variables")),
        Some(Value::Map(m)) if m.iter().next().is_none()
    );
    if written_empty {
        scope.failed = Some(Skip::new(
            ReasonClass::UnknownValue,
            format!("job {name} has variables: {{}} (GitLab's docs and source disagree)"),
        ));
    }
    scope
}

/// The values the run computes (`CI_*`, D294 (5)): a name maps to its text
/// or to the skip that explains why there is none.
#[derive(Clone, Debug, Default)]
pub struct Computed(BTreeMap<String, Result<String, Skip>>);

impl Computed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: Result<String, Skip>) -> Self {
        self.0.insert(name.to_string(), value);
        self
    }

    pub fn get(&self, name: &str) -> Option<Result<String, Skip>> {
        self.0.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::report::ReasonClass;

    use crate::pipeline::value::parse_map;

    #[test]
    fn lex_dollar_forms() {
        // a $X - ${Y} b
        assert_eq!(
            lex("a$X-${Y}b", false),
            [
                Tok::Lit(0..1),
                Tok::Var {
                    name: 2..3,
                    all: 1..3
                },
                Tok::Lit(3..4),
                Tok::Var {
                    name: 6..7,
                    all: 4..8
                },
                Tok::Lit(8..9),
            ]
        );
        // NAME keeps its digits
        assert_eq!(
            lex("$X1", false),
            [Tok::Var {
                name: 1..3,
                all: 0..3
            }]
        );
    }

    #[test]
    fn lex_percent_only_in_definitions() {
        assert_eq!(
            lex("%X%", true),
            [Tok::Var {
                name: 1..2,
                all: 0..3
            }]
        );
        assert_eq!(lex("%X%", false), [Tok::Lit(0..3)]);
    }

    #[test]
    fn lex_unsupported() {
        assert_eq!(lex("${X:-y}", false), [Tok::Unsupported(0..7)]);
        assert_eq!(lex("$$", false), [Tok::Unsupported(0..2)]);
        assert_eq!(lex("$[[ inputs.a ]]", false), [Tok::Unsupported(0..15)]);
        assert_eq!(lex("$", false), [Tok::Unsupported(0..1)]);
    }

    fn ctx_none() -> (
        impl Fn(&Scalar, &str) -> Option<Skip>,
        impl Fn(FileId) -> String,
    ) {
        (|_: &Scalar, _: &str| None, |_: FileId| String::new())
    }

    fn scope_of(text: &str, job: &str) -> (Globals, Scope, Defs) {
        let config = parse_map(text);
        let job_map = match config.get(job) {
            Some(Value::Map(m)) => m.clone(),
            other => panic!("{job}: {other:?}"),
        };
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let globals = global_bindings(&config, &mut defs, &cx);
        let scope = job_scope(job, Some(&job_map), &job_map, &globals, &mut defs, &cx);
        (globals, scope, defs)
    }

    fn def_value<'a>(defs: &'a Defs, b: &Binding) -> &'a str {
        match b {
            Binding::Def(id) => &defs.values[id.0 as usize].value,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn job_overrides_global() {
        let (_, scope, defs) = scope_of(
            "variables:\n  IMG: g:1\nbuild:\n  variables:\n    IMG: j:1\n  image: $IMG\n",
            "build",
        );
        assert_eq!(def_value(&defs, &scope.vars["IMG"]), "j:1");
    }

    #[test]
    fn inherit_variables_false_and_list() {
        let (_, scope, _) = scope_of(
            "variables:\n  A: a\n  B: b\nj:\n  inherit:\n    variables: [A]\n  image: x\n",
            "j",
        );
        assert_eq!(scope.vars.keys().collect::<Vec<_>>(), ["A"]);
        let (_, scope, _) = scope_of(
            "variables:\n  A: a\nj:\n  inherit:\n    variables: false\n  image: x\n",
            "j",
        );
        assert!(scope.vars.is_empty());
    }

    #[test]
    fn variables_null_after_extends_keeps_only_global() {
        let (_, scope, _) = scope_of(
            "variables:\n  IMG: g:1\n.base:\n  variables:\n    IMG: b:1\nbuild:\n  extends: .base\n  variables: null\n  image: $IMG\n",
            "build",
        );
        assert!(scope.failed.is_none());
        assert_eq!(scope.vars.keys().collect::<Vec<_>>(), ["IMG"]);
    }

    #[test]
    fn empty_job_variables_fails_scope() {
        let (_, scope, _) = scope_of(
            "variables:\n  IMG: g:1\nbuild:\n  variables: {}\n  image: $IMG\n",
            "build",
        );
        assert_eq!(
            scope.failed,
            Some(Skip::new(
                ReasonClass::UnknownValue,
                "job build has variables: {} (GitLab's docs and source disagree)"
            ))
        );
    }

    #[test]
    fn non_string_value_unreadable() {
        let (_, scope, _) = scope_of(
            "build:\n  variables:\n    A: [1]\n    B:\n  image: x\n",
            "build",
        );
        for name in ["A", "B"] {
            assert_eq!(
                scope.vars[name],
                Binding::Unreadable(Skip::new(
                    ReasonClass::UnknownValue,
                    format!("${name} has no string value")
                ))
            );
        }
    }

    #[test]
    fn def_ids_per_site_and_name() {
        let config = parse_map("variables:\n  A: a\n  B: b\n");
        let (frozen, display) = ctx_none();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let mut defs = Defs::default();
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let first = read_binding("A", &a, &mut defs, &cx);
        let again = read_binding("A", &a, &mut defs, &cx);
        assert_eq!(first, again);
        assert_eq!(defs.list.len(), 1);
        let other = read_binding("B", &a, &mut defs, &cx);
        assert_ne!(first, other);
        assert_eq!(defs.list.len(), 2);
        assert_eq!(defs.list[0].id, DefId(0));
    }

    #[test]
    fn def_scope_strings() {
        assert_eq!(def_scope(None), "top-level");
        assert_eq!(def_scope(Some("variables")), "top-level");
        assert_eq!(def_scope(Some("image")), "top-level");
        assert_eq!(def_scope(Some("default")), "default");
        assert_eq!(def_scope(Some("stages")), "key stages");
        assert_eq!(def_scope(Some(".tpl")), "hidden job .tpl");
        assert_eq!(def_scope(Some("build")), "job build");
    }

    #[test]
    fn def_frozen_upgrade() {
        let config = parse_map("variables:\n  A: a\n");
        let frozen = |_: &Scalar, _: &str| Some(Skip::new(ReasonClass::Frozen, "f"));
        let display = |_: FileId| String::new();
        let cx = ScopeCtx {
            frozen: &frozen,
            display: &display,
        };
        let (plain, _) = ctx_none();
        let plain_cx = ScopeCtx {
            frozen: &plain,
            display: &display,
        };
        let mut defs = Defs::default();
        let a = match config.get("variables") {
            Some(Value::Map(m)) => m.get("A").unwrap().clone(),
            _ => unreachable!(),
        };
        let id = read_binding("A", &a, &mut defs, &plain_cx);
        assert_eq!(read_binding("A", &a, &mut defs, &cx), id);
        assert!(defs.list[0].frozen.is_some());
    }

    #[test]
    fn global_variables_broken_fails_every_scope() {
        let (globals, scope, _) = scope_of(
            "variables: !reference .x\nbuild:\n  variables:\n    A: a\n  image: $A\n",
            "build",
        );
        assert!(globals.failed.is_some());
        assert_eq!(scope.failed, globals.failed);
    }

    #[test]
    fn global_variables_non_map_no_bindings() {
        let (globals, scope, _) = scope_of("variables: [A]\nbuild:\n  image: x\n", "build");
        assert!(globals.vars.is_empty() && globals.failed.is_none());
        assert!(scope.vars.is_empty() && scope.failed.is_none());
    }

    #[test]
    fn computed_get() {
        let c = Computed::new()
            .with("A", Ok("1".to_string()))
            .with("B", Err(Skip::new(ReasonClass::UnknownValue, "no")));
        assert_eq!(c.get("A"), Some(Ok("1".to_string())));
        assert!(matches!(c.get("B"), Some(Err(_))));
        assert_eq!(c.get("C"), None);
    }
}

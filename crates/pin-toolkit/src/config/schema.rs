//! `pin-toolkit config schema [--global|--repo]` (O10, D115): the JSON
//! Schema of a config file. The structure comes from the serde types of
//! [`super::global`] and [`super::repo`] (schemars derives: field names,
//! `deny_unknown_fields`, the tagged `[hosts]` bindings); the metadata of
//! each key (description, default, bounds, enum, `x-pin-*`) comes from its
//! registry row in [`pin_core::keys::KEYS`].

use pin_core::keys::{Class, Dflt, KEYS, Key, Kind, Layers, Merge};
use pin_core::policy::remote_gate::REMOTE_READ_SWITCHES;
use schemars::generate::SchemaSettings;
use schemars::transform::transform_subschemas;
use schemars::{Schema, SchemaGenerator, json_schema};
use serde_json::{Map, Value, json};

use super::value::{ENV_NAME_MAX, HOST_PATTERN, REGISTRY_HOST_PATTERN, SECRET_PREFIXES};

/// Which config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Repo,
}

impl Scope {
    /// `k` may be set in this file: the repository schema describes
    /// `.pin-toolkit.toml` in both roles, repository and group (D525).
    fn holds(self, k: &Key) -> bool {
        match self {
            Scope::Global => k.layers.has(Layers::GLOBAL),
            Scope::Repo => k.layers.has(Layers::REPO) || k.layers.has(Layers::GROUP),
        }
    }
}

/// The schema of `scope`'s file as pretty JSON, ending in a newline.
pub fn render(scope: Scope) -> String {
    let mut text = serde_json::to_string_pretty(&generate(scope)).expect("a schema is JSON");
    text.push('\n');
    text
}

/// The serde structure, annotated with every key the file may set.
fn generate(scope: Scope) -> Value {
    let g = SchemaSettings::draft2020_12()
        .with_transform(structure_only)
        .into_generator();
    let mut root = match scope {
        Scope::Global => super::global::schema(g),
        Scope::Repo => super::repo::schema(g),
    }
    .to_value();
    for k in KEYS.iter().filter(|k| scope.holds(k)) {
        annotate(&mut root, k);
    }
    root
}

/// Writes `k`'s registry metadata into each of its schemas.
fn annotate(root: &mut Value, k: &Key) {
    for ptr in resolve(root, k.name) {
        if let Some(Value::Object(s)) = root.pointer_mut(&ptr) {
            s.extend(metadata(k));
        }
    }
}

fn metadata(k: &Key) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("description".into(), k.doc.into());
    let default = match k.default {
        Dflt::Bool(b) => Some(json!(b)),
        Dflt::Int(i) => Some(json!(i)),
        Dflt::Str(s) => Some(json!(s)),
        Dflt::Empty => Some(json!([])),
        Dflt::Unset | Dflt::Doc(_) => None,
    };
    if let Some(d) = default {
        m.insert("default".into(), d);
    }
    match k.kind {
        Kind::Int { min, max } => {
            m.insert("minimum".into(), min.into());
            m.insert("maximum".into(), max.into());
        }
        Kind::Enum(values) => {
            m.insert("enum".into(), json!(values));
        }
        // P §9.10, D271: the entry table; `reads` names the switches, and
        // neither `reads` nor `hosts` is an empty list.
        Kind::Entries => {
            m.insert("items".into(), entry_items());
        }
        // `pattern`s mirror value::env_name and the ca-file check (security
        // review N5), so editors flag what the parser rejects.
        Kind::EnvName => {
            m.insert("pattern".into(), "^[A-Za-z_][A-Za-z0-9_]*$".into());
            m.insert("maxLength".into(), ENV_NAME_MAX.into());
            m.insert("x-pin-secret-prefixes".into(), json!(SECRET_PREFIXES));
        }
        Kind::AbsPath => {
            m.insert("pattern".into(), "^/".into());
        }
        // K final review N3: the host grammar and the secret prefixes of
        // value::host.
        Kind::Host => {
            m.insert("pattern".into(), HOST_PATTERN.into());
            m.insert("x-pin-secret-prefixes".into(), json!(SECRET_PREFIXES));
        }
        // D212: `HostName::parse`'s grammar (IPv6 literals too) and the
        // secret prefixes of value::registry_host.
        Kind::RegistryHost => {
            m.insert("pattern".into(), REGISTRY_HOST_PATTERN.into());
            m.insert("x-pin-secret-prefixes".into(), json!(SECRET_PREFIXES));
        }
        _ => {}
    }
    if let Some(env) = k.env {
        m.insert("x-pin-env".into(), env.into());
    }
    m.insert("x-pin-flags".into(), json!(k.flags));
    let layers = [
        (Layers::GLOBAL, "global"),
        (Layers::GROUP, "group"),
        (Layers::REPO, "repo"),
        (Layers::ENV, "env"),
        (Layers::CLI, "cli"),
    ];
    let layers = layers.iter().filter(|(l, _)| k.layers.has(*l));
    let layers: Vec<_> = layers.map(|(_, n)| *n).collect();
    m.insert("x-pin-layers".into(), json!(layers));
    let class = match k.class {
        Class::None => "none",
        Class::Resource => "resource",
        Class::Credential => "credential",
        Class::Trust => "trust",
        Class::Leak => "leak",
        Class::Guard => "guard",
    };
    m.insert("x-pin-class".into(), class.into());
    let merge = match k.merge {
        Merge::Last => "last",
        Merge::Replace => "replace",
        Merge::Concat => "concat",
        Merge::ConcatDedup => "concat-dedup",
        Merge::Nearest => "nearest",
        Merge::NearestDedup => "nearest-dedup",
        Merge::Never => "never",
    };
    m.insert("x-pin-merge".into(), merge.into());
    m
}

/// The schema of one `repo-remote-reads` entry (P §9.10, D271, D272).
fn entry_items() -> Value {
    let switches: Vec<&str> = REMOTE_READ_SWITCHES.iter().map(|r| r.name).collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["root"],
        "properties": {
            "root": { "type": "string", "pattern": "^/" },
            "origin": { "type": "string" },
            "reads": {
                "type": "array",
                "minItems": 1,
                "uniqueItems": true,
                "items": { "enum": switches }
            },
            "hosts": {
                "type": "array",
                "minItems": 1,
                "items": { "type": "string", "pattern": REGISTRY_HOST_PATTERN }
            }
        }
    })
}

/// The JSON pointers of key `name`'s schemas: follows `properties`, a
/// `$ref` into `$defs`, every `oneOf` branch; a `<template>` segment
/// takes the `additionalProperties` schema, else every property.
fn resolve(root: &Value, name: &str) -> Vec<String> {
    let segs: Vec<&str> = name.split('.').collect();
    let mut out = Vec::new();
    walk(root, String::new(), &segs, &mut out);
    out
}

fn walk(root: &Value, ptr: String, segs: &[&str], out: &mut Vec<String>) {
    let Some((seg, rest)) = segs.split_first() else {
        out.push(ptr);
        return;
    };
    let Some(node) = root.pointer(&ptr) else {
        return;
    };
    let ptr = match node.get("$ref").and_then(Value::as_str) {
        Some(r) => r.trim_start_matches('#').to_string(),
        None => ptr,
    };
    let Some(node) = root.pointer(&ptr) else {
        return;
    };
    if let Some(branches) = node.get("oneOf").and_then(Value::as_array) {
        for i in 0..branches.len() {
            walk(root, format!("{ptr}/oneOf/{i}"), segs, out);
        }
        return;
    }
    let props = node.get("properties").and_then(Value::as_object);
    let names: Vec<&String> = props.into_iter().flat_map(|p| p.keys()).collect();
    let escape = |n: &str| n.replace('~', "~0").replace('/', "~1");
    if !seg.starts_with('<') {
        if names.iter().any(|n| n == seg) {
            walk(root, format!("{ptr}/properties/{}", escape(seg)), rest, out);
        }
    } else if node
        .get("additionalProperties")
        .is_some_and(Value::is_object)
    {
        walk(root, format!("{ptr}/additionalProperties"), rest, out);
    } else {
        for n in names {
            walk(root, format!("{ptr}/properties/{}", escape(n)), rest, out);
        }
    }
}

/// The structure only: the Rust doc comments and serde defaults are not
/// the user's docs (the registry's are, see [`annotate`]); and TOML has no
/// null: an unset key is absent, so `Option<T>` is `T`'s schema (no
/// `"null"` type, no `{"type": "null"}` branch).
fn structure_only(schema: &mut Schema) {
    schema.remove("description");
    schema.remove("default");
    let not_null = |v: &Value| v != "null" && v.get("type").is_none_or(|t| t != "null");
    if let Some(Value::Array(types)) = schema.get_mut("type") {
        types.retain(not_null);
        if let [one] = types.as_slice() {
            let one = one.clone();
            schema.insert("type".into(), one);
        }
    }
    if let Some(Value::Array(any)) = schema.get_mut("anyOf") {
        any.retain(not_null);
        if let [Value::Object(one)] = any.as_slice() {
            let one = one.clone();
            schema.remove("anyOf");
            schema
                .as_object_mut()
                .into_iter()
                .for_each(|o| o.extend(one.clone()));
        }
    }
    transform_subschemas(&mut structure_only, schema);
}

/// `version` (an `IgnoredAny` to serde, checked by the pre-pass): the
/// integer 1.
pub(super) fn version_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "const": 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const SCOPES: [Scope; 2] = [Scope::Global, Scope::Repo];

    /// The registry keys `scope`'s file may set.
    fn file_keys(scope: Scope) -> impl Iterator<Item = &'static Key> {
        KEYS.iter().filter(move |k| scope.holds(k))
    }

    /// Every leaf of the schema below `v` as a dotted path: `*` for an
    /// `additionalProperties` schema, each `oneOf` branch walked.
    fn leaves(root: &Value, v: &Value, path: &str, out: &mut Vec<String>) {
        let v = deref(root, v);
        let join = |s: &str| match path {
            "" => s.to_string(),
            p => format!("{p}.{s}"),
        };
        if let Some(branches) = v.get("oneOf").and_then(Value::as_array) {
            branches.iter().for_each(|b| leaves(root, b, path, out));
        } else if let Some(ps) = v.get("properties").and_then(Value::as_object) {
            ps.iter().for_each(|(n, p)| leaves(root, p, &join(n), out));
        } else if let Some(a @ Value::Object(_)) = v.get("additionalProperties") {
            leaves(root, a, &join("*"), out);
        } else {
            out.push(path.to_string());
        }
    }

    /// Registry `name` covers schema leaf `path` (a `<template>` segment
    /// stands for any name).
    fn covers(name: &str, path: &str) -> bool {
        let (n, p): (Vec<_>, Vec<_>) = (name.split('.').collect(), path.split('.').collect());
        n.len() == p.len() && n.iter().zip(&p).all(|(n, p)| n.starts_with('<') || n == p)
    }

    /// K.T18 (M5): ∀ schema leaf ∃ a registry key of the scope's file
    /// layer with that name; ∀ such key its schema resolves.
    #[test]
    fn schema_leaves_are_registry_keys() {
        let mut n = 0;
        for scope in SCOPES {
            let root = schema(scope);
            let mut paths = Vec::new();
            leaves(&root, &root, "", &mut paths);
            for p in &paths {
                let known = file_keys(scope).any(|k| covers(k.name, p));
                assert!(
                    known,
                    "{scope:?}: schema leaf {p} is no registry key of this file"
                );
            }
            for k in file_keys(scope) {
                let found = paths.iter().any(|p| covers(k.name, p));
                assert!(found, "{scope:?}: {} is no schema leaf", k.name);
                let at = resolve(&root, k.name);
                assert!(!at.is_empty(), "{scope:?}: {} does not resolve", k.name);
            }
            n += paths.len();
        }
        assert!(n >= 25, "{n} schema leaves");
    }

    /// The schema `default` of `k`: none when unset or described in words.
    fn default_of(k: &Key) -> Option<Value> {
        match k.default {
            Dflt::Bool(b) => Some(json!(b)),
            Dflt::Int(i) => Some(json!(i)),
            Dflt::Str(s) => Some(json!(s)),
            Dflt::Empty => Some(json!([])),
            Dflt::Unset | Dflt::Doc(_) => None,
        }
    }

    /// Registry hosts the `hosts.<host>.registry` pattern must judge as
    /// `HostName::parse` does (D212).
    const REGISTRY_HOST_SAMPLES: &[&str] = &[
        "r.example.com",
        "R.example.com:5050",
        "[::1]:5000",
        "r.example.com:0",
        "-r.example.com",
        "r..example.com",
        "r.example.com/x",
        "https://r.example.com",
    ];

    /// Hosts the `gitlab-host` pattern must judge as `valid_gitlab_host`
    /// does (both outcomes, every port bound).
    const HOST_SAMPLES: &[&str] = &[
        "gitlab.com",
        "GitLab.Example.com:8443",
        "localhost",
        "1.2.3.4",
        "a",
        "a-b.c",
        "h:1",
        "h:9999",
        "h:10000",
        "h:59999",
        "h:60000",
        "h:64999",
        "h:65000",
        "h:65499",
        "h:65500",
        "h:65529",
        "h:65530",
        "h:65535",
        "h:065535",
        "h:0080",
        "h:0",
        "h:000",
        "h:65536",
        "h:70000",
        "h:99999",
        "h:",
        "h:+80",
        "h:1:2",
        "https://gitlab.com",
        "gitlab.com/",
        "-a.com",
        "a-.com",
        "a..b",
        "a.",
        ".a",
        "",
        "a b",
        "a_b.com",
        "\u{e4}.com",
        "user@gitlab.com",
    ];

    /// K.T18 (D115, M6): ∀ resolved key: description, default, bounds,
    /// enum and the `x-pin-*` fields come from its registry row; `*-env`
    /// names carry the secret check of `value.rs`.
    #[test]
    fn schema_carries_registry_metadata() {
        let mut n = 0;
        for scope in SCOPES {
            let root = schema(scope);
            for k in file_keys(scope) {
                for ptr in resolve(&root, k.name) {
                    let s = root.pointer(&ptr).unwrap();
                    let at = format!("{scope:?} {} at {ptr}: {s}", k.name);
                    assert_eq!(s["description"], k.doc, "{at}");
                    assert_eq!(s.get("default"), default_of(k).as_ref(), "{at}");
                    if let Kind::Int { min, max } = k.kind {
                        assert_eq!(
                            (&s["minimum"], &s["maximum"]),
                            (&json!(min), &json!(max)),
                            "{at}"
                        );
                    }
                    if let Kind::Enum(values) = k.kind {
                        assert_eq!(s["enum"], json!(values), "{at}");
                    }
                    assert_eq!(s.get("x-pin-env"), k.env.map(Value::from).as_ref(), "{at}");
                    assert_eq!(s["x-pin-flags"], json!(k.flags), "{at}");
                    let layers = [
                        (Layers::GLOBAL, "global"),
                        (Layers::GROUP, "group"),
                        (Layers::REPO, "repo"),
                        (Layers::ENV, "env"),
                        (Layers::CLI, "cli"),
                    ];
                    let layers: Vec<_> = layers
                        .iter()
                        .filter(|(l, _)| k.layers.has(*l))
                        .map(|(_, n)| n)
                        .collect();
                    assert_eq!(s["x-pin-layers"], json!(layers), "{at}");
                    let class = match k.class {
                        Class::None => "none",
                        Class::Resource => "resource",
                        Class::Credential => "credential",
                        Class::Trust => "trust",
                        Class::Leak => "leak",
                        Class::Guard => "guard",
                    };
                    assert_eq!(s["x-pin-class"], class, "{at}");
                    let merge = match k.merge {
                        Merge::Last => "last",
                        Merge::Replace => "replace",
                        Merge::Concat => "concat",
                        Merge::ConcatDedup => "concat-dedup",
                        Merge::Nearest => "nearest",
                        Merge::NearestDedup => "nearest-dedup",
                        Merge::Never => "never",
                    };
                    assert_eq!(s["x-pin-merge"], merge, "{at}");
                    if k.kind == Kind::EnvName {
                        assert_eq!(s["maxLength"], 64, "{at}");
                        assert_eq!(s["x-pin-secret-prefixes"], json!(SECRET_PREFIXES), "{at}");
                    }
                    // Security review N5: editors flag what the parser rejects.
                    let pattern = |v: &str| {
                        let p = s["pattern"].as_str().expect(&at);
                        regex::Regex::new(p).unwrap().is_match(v)
                    };
                    if k.kind == Kind::EnvName {
                        for v in ["GITLAB_TOKEN", "_x9", "9X", "A-B", "", "A B"] {
                            let ok = super::super::value::env_name("k", v).is_ok();
                            assert_eq!(pattern(v), ok, "{at}: {v:?}");
                        }
                    }
                    if k.kind == Kind::AbsPath {
                        for (v, ok) in [("/etc/ca.pem", true), ("ca.pem", false), ("", false)] {
                            assert_eq!(pattern(v), ok, "{at}: {v:?}");
                        }
                    }
                    // K final review N3: `gitlab-host` is `name[:port]`.
                    if k.kind == Kind::Host {
                        assert_eq!(s["x-pin-secret-prefixes"], json!(SECRET_PREFIXES), "{at}");
                        for v in HOST_SAMPLES {
                            let ok = pin_core::run::valid_gitlab_host(v);
                            assert_eq!(pattern(v), ok, "{at}: {v:?}");
                        }
                    }
                    // M-C.T25b (D212): `[hosts.h] registry` is `HostName`.
                    // M-R.T10 (D271): the entry items name the switches and
                    // forbid empty `reads`/`hosts`.
                    if k.kind == Kind::Entries {
                        let item = &s["items"]["properties"];
                        let switches: Vec<&str> =
                            REMOTE_READ_SWITCHES.iter().map(|r| r.name).collect();
                        assert_eq!(item["reads"]["items"]["enum"], json!(switches), "{at}");
                        assert_eq!(item["reads"]["minItems"], 1, "{at}");
                        assert_eq!(item["hosts"]["minItems"], 1, "{at}");
                        // M-R.T36 (N7, D212): `hosts` takes `host_key`'s
                        // form, bracketed IPv6 literals included.
                        let hosts = item["hosts"]["items"]["pattern"].as_str().unwrap();
                        let hosts = regex::Regex::new(hosts).unwrap();
                        for v in REGISTRY_HOST_SAMPLES {
                            let ok = pin_core::registry_host::HostName::parse(v).is_some();
                            assert_eq!(hosts.is_match(v), ok, "{at}: {v:?}");
                        }
                        assert_eq!(s["items"]["required"], json!(["root"]), "{at}");
                    }
                    if k.kind == Kind::RegistryHost {
                        assert_eq!(s["x-pin-secret-prefixes"], json!(SECRET_PREFIXES), "{at}");
                        for v in REGISTRY_HOST_SAMPLES {
                            let ok = pin_core::registry_host::HostName::parse(v).is_some();
                            assert_eq!(pattern(v), ok, "{at}: {v:?}");
                        }
                    }
                    n += 1;
                }
            }
        }
        assert!(n >= 25, "{n} annotated schemas");
    }

    /// K.T18: ∀ integer key of a file, the file parser (what `config check`
    /// runs) accepts the schema's `minimum` and `maximum` and rejects one
    /// beyond either.
    #[test]
    fn schema_bounds_match_the_parser() {
        let parse = |scope: Scope, text: &str| match scope {
            Scope::Global => super::super::global::parse(Path::new("g.toml"), text).map(drop),
            Scope::Repo => super::super::repo::parse(Path::new("r.toml"), text).map(drop),
        };
        let mut n = 0;
        for scope in SCOPES {
            let root = schema(scope);
            for k in file_keys(scope).filter(|k| matches!(k.kind, Kind::Int { .. })) {
                for ptr in resolve(&root, k.name) {
                    let s = root.pointer(&ptr).unwrap();
                    let (min, max) = (
                        s["minimum"].as_u64().unwrap(),
                        s["maximum"].as_u64().unwrap(),
                    );
                    let file = |v: u64| format!("version = 1\n{} = {v}\n", k.name);
                    let at = format!("{scope:?} {}", k.name);
                    assert!(parse(scope, &file(min)).is_ok(), "{at} = {min} rejected");
                    assert!(parse(scope, &file(max)).is_ok(), "{at} = {max} rejected");
                    assert!(
                        parse(scope, &file(max + 1)).is_err(),
                        "{at} = {} accepted",
                        max + 1
                    );
                    if min > 0 {
                        assert!(
                            parse(scope, &file(min - 1)).is_err(),
                            "{at} = {} accepted",
                            min - 1
                        );
                    }
                    n += 1;
                }
            }
        }
        assert!(n >= 12, "{n} integer keys");
    }

    fn schema(scope: Scope) -> Value {
        serde_json::from_str(&render(scope)).unwrap()
    }

    /// `v`, or the definition its `$ref` names.
    fn deref<'a>(root: &'a Value, v: &'a Value) -> &'a Value {
        match v.get("$ref").and_then(Value::as_str) {
            Some(r) => root.pointer(r.trim_start_matches('#')).unwrap(),
            None => v,
        }
    }

    fn props(v: &Value) -> Vec<&str> {
        let names = v["properties"].as_object().into_iter().flatten();
        names.map(|(k, _)| k.as_str()).collect()
    }

    /// K.T17: the top-level tables, closed objects (`deny_unknown_fields`),
    /// `version = 1`, and the three `[hosts]` binding shapes.
    #[test]
    fn schema_has_structure() {
        let g = schema(Scope::Global);
        let names = props(&g);
        for k in [
            "version",
            "json",
            "concurrency",
            "gitlab-host",
            "walk",
            "limits",
            "hosts",
        ] {
            assert!(names.contains(&k), "global: {k} not in {names:?}");
        }
        assert_eq!(g["additionalProperties"], false, "global");
        assert_eq!(g["properties"]["version"]["const"], 1, "global version");
        let hosts = deref(&g, &g["properties"]["hosts"]);
        let binding = deref(&g, &hosts["additionalProperties"]);
        let shapes = binding["oneOf"].as_array().cloned().unwrap_or_default();
        let kinds: Vec<&Value> = shapes
            .iter()
            .map(|b| &deref(&g, b)["properties"]["kind"]["const"])
            .collect();
        assert_eq!(kinds, ["gitlab", "helm-repo", "oci"], "{binding}");

        let r = schema(Scope::Repo);
        let names = props(&r);
        for k in ["version", "pin", "moved-tags", "plugins", "walk"] {
            assert!(names.contains(&k), "repo: {k} not in {names:?}");
        }
        assert_eq!(r["additionalProperties"], false, "repo");
        assert_eq!(r["properties"]["version"]["const"], 1, "repo version");
        for table in ["pin", "moved-tags", "plugins", "walk"] {
            let t = deref(&r, &r["properties"][table]);
            assert_eq!(t["additionalProperties"], false, "repo {table}: {t}");
        }
    }
}

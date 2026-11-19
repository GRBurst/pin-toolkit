//! `pin-toolkit config schema [--global|--repo]` (O10, D115): the JSON
//! Schema of a config file. The structure comes from the serde types of
//! [`super::global`] and [`super::repo`] (schemars derives: field names,
//! `deny_unknown_fields`, the tagged `[hosts]` bindings).

use schemars::generate::SchemaSettings;
use schemars::transform::transform_subschemas;
use schemars::{Schema, SchemaGenerator, json_schema};
use serde_json::Value;

/// Which config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Repo,
}

/// The schema of `scope`'s file as pretty JSON, ending in a newline.
pub fn render(scope: Scope) -> String {
    let settings = SchemaSettings::draft2020_12().with_transform(no_null);
    let g = settings.into_generator();
    let schema = match scope {
        Scope::Global => super::global::schema(g),
        Scope::Repo => super::repo::schema(g),
    };
    let mut text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
    text.push('\n');
    text
}

/// TOML has no null: an unset key is absent, so `Option<T>` is `T`'s
/// schema (no `"null"` type, no `{"type": "null"}` branch).
fn no_null(schema: &mut Schema) {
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
    transform_subschemas(&mut no_null, schema);
}

/// `version` (an `IgnoredAny` to serde, checked by the pre-pass): the
/// integer 1.
pub(super) fn version_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "const": 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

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

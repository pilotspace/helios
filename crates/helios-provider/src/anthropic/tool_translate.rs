//! D-12 — Anthropic `tools[]` body is direct passthrough of [`ToolSchema`].
//!
//! Wire format: `[{name, description, input_schema}]` — identical to
//! [`helios_core::tool::ToolSchema`] field shape. `description` is always a
//! string (possibly empty) because the core type models it as `String`, not
//! `Option<String>`. Callers that want to skip an empty description must
//! filter before handing the schema to the adapter; we do not second-guess
//! the caller by dropping fields.

use helios_core::tool::ToolSchema;
use serde_json::{Map, Value};

/// Translate [`ToolSchema`] entries into the Anthropic `tools[]` JSON array.
///
/// Passthrough — field names match the Anthropic Messages API verbatim.
///
/// # Example
///
/// ```ignore
/// # use helios_core::tool::ToolSchema;
/// # use helios_provider::anthropic::tool_translate::translate_tools;
/// let schemas = vec![ToolSchema {
///     name: "Bash".into(),
///     description: "Run a shell command".into(),
///     input_schema: serde_json::json!({ "type": "object" }),
/// }];
/// let json = translate_tools(&schemas);
/// assert!(json.is_array());
/// ```
#[must_use]
pub fn translate_tools(schemas: &[ToolSchema]) -> Value {
    Value::Array(schemas.iter().map(translate_one).collect())
}

fn translate_one(s: &ToolSchema) -> Value {
    let mut obj: Map<String, Value> = Map::new();
    obj.insert("name".into(), Value::String(s.name.clone()));
    obj.insert("description".into(), Value::String(s.description.clone()));
    obj.insert("input_schema".into(), s.input_schema.clone());
    Value::Object(obj)
}

#[cfg(test)]
mod tests {
    use super::translate_tools;
    use helios_core::tool::ToolSchema;
    use serde_json::json;

    fn bash_schema() -> ToolSchema {
        ToolSchema {
            name: "Bash".into(),
            description: "Run a shell command".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "cmd": { "type": "string" } },
                "required": ["cmd"],
            }),
        }
    }

    #[test]
    fn translate_empty_schemas_produces_empty_array() {
        let v = translate_tools(&[]);
        let arr = v.as_array().expect("array");
        assert!(arr.is_empty(), "expected empty array, got {v}");
    }

    #[test]
    fn translate_single_schema_passthrough_d12() {
        // D-12: field names are passthrough — `name`, `description`,
        // `input_schema`. No wrapping envelope.
        let v = translate_tools(&[bash_schema()]);
        let arr = v.as_array().expect("array");
        assert_eq!(arr.len(), 1);
        let entry = &arr[0];
        assert_eq!(entry["name"], json!("Bash"));
        assert_eq!(entry["description"], json!("Run a shell command"));
        // input_schema forwards the caller's JSON verbatim.
        assert_eq!(entry["input_schema"]["type"], json!("object"));
        assert_eq!(
            entry["input_schema"]["properties"]["cmd"]["type"],
            json!("string")
        );
    }

    #[test]
    fn translate_preserves_input_schema_verbatim_d12() {
        // Hostile input: weird nested shape. Adapter must not mutate or
        // normalize the schema — passthrough is load-bearing because the
        // model consumes JSON Schema verbatim.
        let schema = ToolSchema {
            name: "Fancy".into(),
            description: String::new(),
            input_schema: json!({
                "type": "array",
                "items": { "oneOf": [{"type": "string"}, {"type": "number"}] },
                "x-custom-ext": [1, 2, 3],
            }),
        };
        let v = translate_tools(&[schema]);
        let entry = &v.as_array().expect("array")[0];
        assert_eq!(entry["input_schema"]["x-custom-ext"], json!([1, 2, 3]));
        assert_eq!(
            entry["input_schema"]["items"]["oneOf"][0]["type"],
            json!("string")
        );
    }

    #[test]
    fn translate_empty_description_becomes_empty_string() {
        // ToolSchema.description is String (not Option<String>). Empty
        // string must still be emitted — we do not drop the field silently.
        let schema = ToolSchema {
            name: "T".into(),
            description: String::new(),
            input_schema: json!({}),
        };
        let v = translate_tools(&[schema]);
        let entry = &v.as_array().expect("array")[0];
        assert_eq!(entry["description"], json!(""));
        assert!(
            entry.get("description").is_some(),
            "description key must be present even when empty"
        );
    }

    #[test]
    fn translate_multiple_schemas_preserves_order() {
        let schemas = vec![
            ToolSchema {
                name: "A".into(),
                description: "a".into(),
                input_schema: json!({}),
            },
            ToolSchema {
                name: "B".into(),
                description: "b".into(),
                input_schema: json!({}),
            },
            ToolSchema {
                name: "C".into(),
                description: "c".into(),
                input_schema: json!({}),
            },
        ];
        let v = translate_tools(&schemas);
        let arr = v.as_array().expect("array");
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["name"], json!("A"));
        assert_eq!(arr[1]["name"], json!("B"));
        assert_eq!(arr[2]["name"], json!("C"));
    }
}

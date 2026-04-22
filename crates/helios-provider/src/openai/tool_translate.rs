//! D-12 — `OpenAI` wraps `ToolSchema` as `{type:"function", function:{name,
//! description, parameters}}`. [`ToolSchema::input_schema`] maps to
//! `function.parameters` (JSON Schema body identical; field name differs).
//!
//! `ToolSchema::description` is a `String` (always present, possibly empty)
//! — `OpenAI` requires a string here so empty descriptions pass through
//! verbatim as `""`.

use helios_core::tool::ToolSchema;
use serde_json::{Value, json};

/// Translate a slice of [`ToolSchema`]s into an `OpenAI` `tools[]` JSON
/// array (D-12 wrap).
///
/// Returns an empty JSON array when `schemas` is empty — callers typically
/// omit the `tools` field entirely from the request body in that case.
#[must_use]
pub fn translate_tools(schemas: &[ToolSchema]) -> Value {
    Value::Array(schemas.iter().map(translate_one).collect())
}

/// Wrap a single [`ToolSchema`] in the `OpenAI` function envelope.
fn translate_one(s: &ToolSchema) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": s.name,
            // D-12: `OpenAI` requires a string; empty strings pass through
            // verbatim. `ToolSchema.description` is `String`, not
            // `Option<String>`, so no unwrap needed.
            "description": s.description,
            "parameters": s.input_schema,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::translate_tools;
    use helios_core::tool::ToolSchema;
    use serde_json::json;

    #[test]
    fn test_translate_tools_wraps_in_function_envelope() {
        let schemas = vec![ToolSchema {
            name: "Bash".to_owned(),
            description: "Run a shell command".to_owned(),
            input_schema: json!({"type":"object","properties":{"cmd":{"type":"string"}}}),
        }];
        let out = translate_tools(&schemas);
        let arr = out.as_array().expect("array");
        assert_eq!(arr.len(), 1);
        let entry = &arr[0];
        assert_eq!(
            entry.get("type").and_then(serde_json::Value::as_str),
            Some("function")
        );
        let func = entry.get("function").expect("function field");
        assert_eq!(
            func.get("name").and_then(serde_json::Value::as_str),
            Some("Bash")
        );
        assert_eq!(
            func.get("description").and_then(serde_json::Value::as_str),
            Some("Run a shell command")
        );
        // Load-bearing: `input_schema` → `parameters` rename.
        let params = func.get("parameters").expect("parameters field");
        assert_eq!(
            params.get("type").and_then(serde_json::Value::as_str),
            Some("object")
        );
        assert!(
            func.get("input_schema").is_none(),
            "must not emit `input_schema` — D-12 renames to `parameters`"
        );
    }

    #[test]
    fn test_translate_tools_empty_description_passes_through_as_empty_string() {
        let schemas = vec![ToolSchema {
            name: "x".to_owned(),
            description: String::new(),
            input_schema: json!({"type":"object"}),
        }];
        let out = translate_tools(&schemas);
        let arr = out.as_array().expect("array");
        assert_eq!(arr.len(), 1);
        let desc = arr[0]
            .get("function")
            .and_then(|f| f.get("description"))
            .and_then(serde_json::Value::as_str)
            .expect("description must be present even when empty");
        assert!(
            desc.is_empty(),
            "D-12: empty `description` passes through verbatim as empty string (got {desc:?})"
        );
    }

    #[test]
    fn test_translate_tools_empty_input_produces_empty_array() {
        let out = translate_tools(&[]);
        let arr = out.as_array().expect("array");
        assert!(arr.is_empty(), "empty input → empty array");
    }

    #[test]
    fn test_translate_tools_preserves_schema_structure() {
        let schemas = vec![ToolSchema {
            name: "Read".to_owned(),
            description: "Read a file".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type":"string","description":"absolute path"}
                },
                "required": ["path"]
            }),
        }];
        let out = translate_tools(&schemas);
        let params = out
            .as_array()
            .and_then(|a| a.first())
            .and_then(|e| e.get("function"))
            .and_then(|f| f.get("parameters"))
            .expect("parameters must exist");
        // Full round-trip of the JSON Schema body.
        assert_eq!(
            params
                .get("properties")
                .and_then(|p| p.get("path"))
                .and_then(|p| p.get("type"))
                .and_then(serde_json::Value::as_str),
            Some("string")
        );
        assert_eq!(
            params
                .get("required")
                .and_then(|r| r.as_array())
                .map(Vec::len),
            Some(1)
        );
    }

    #[test]
    fn test_translate_tools_multiple_schemas_preserves_order() {
        let schemas = vec![
            ToolSchema {
                name: "first".to_owned(),
                description: "first tool".to_owned(),
                input_schema: json!({"type":"object"}),
            },
            ToolSchema {
                name: "second".to_owned(),
                description: "second tool".to_owned(),
                input_schema: json!({"type":"object"}),
            },
        ];
        let out = translate_tools(&schemas);
        let arr = out.as_array().expect("array");
        assert_eq!(arr.len(), 2);
        assert_eq!(
            arr[0]
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(serde_json::Value::as_str),
            Some("first")
        );
        assert_eq!(
            arr[1]
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(serde_json::Value::as_str),
            Some("second")
        );
    }
}

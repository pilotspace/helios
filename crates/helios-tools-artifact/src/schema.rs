//! JSON Schema draft-07 constants and validators for the 5 artifact tools.
//!
//! Follows the `OnceLock<Validator>` pattern from `helios_tools::schema`.
//! Each schema is compiled at most once per process. The `validate` function
//! is re-exported from `helios_tools::schema` for consistency.

use std::sync::OnceLock;

use helios_core::error::HeliosResult;
use jsonschema::Validator;
use serde_json::Value;

// Re-export the shared validate function.
pub use helios_tools::schema::validate;

// --- Schema source strings (draft-07) ----------------------------------------

/// `ArtifactCreate` — `{kind, title, content}`.
pub const SCHEMA_ARTIFACT_CREATE_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "required": ["kind", "title", "content"],
    "properties": {
        "kind": {
            "type": "string",
            "enum": ["code", "markdown", "html", "react", "svg", "mermaid", "python", "json", "csv"]
        },
        "title": { "type": "string", "minLength": 1, "maxLength": 255 },
        "content": { "type": "string", "maxLength": 1048576 }
    }
}"#;

/// `ArtifactUpdate` — `{artifact_id, content, description?}`.
pub const SCHEMA_ARTIFACT_UPDATE_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "required": ["artifact_id", "content"],
    "properties": {
        "artifact_id": { "type": "string", "minLength": 1 },
        "content": { "type": "string", "maxLength": 1048576 },
        "description": { "type": "string", "maxLength": 500 }
    }
}"#;

/// `ArtifactGet` — `{artifact_id, at?}`.
pub const SCHEMA_ARTIFACT_GET_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "required": ["artifact_id"],
    "properties": {
        "artifact_id": { "type": "string", "minLength": 1 },
        "at": {
            "type": "object",
            "properties": {
                "wall_ms": { "type": "integer" },
                "counter": { "type": "integer" },
                "node_id": { "type": "integer" }
            }
        }
    }
}"#;

/// `ArtifactList` — `{session_id?, limit?}`.
pub const SCHEMA_ARTIFACT_LIST_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "properties": {
        "session_id": { "type": "string" },
        "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20 }
    }
}"#;

/// `ArtifactDiff` — `{artifact_id, from_version, to_version}`.
pub const SCHEMA_ARTIFACT_DIFF_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "required": ["artifact_id", "from_version", "to_version"],
    "properties": {
        "artifact_id": { "type": "string", "minLength": 1 },
        "from_version": { "type": "string", "minLength": 1 },
        "to_version": { "type": "string", "minLength": 1 }
    }
}"#;

// --- Compile helper -----------------------------------------------------------

fn compile(src: &str) -> Validator {
    let value: Value = serde_json::from_str(src).expect("SCHEMA_ARTIFACT_*_SRC must be valid JSON");
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft7)
        .build(&value)
        .expect("SCHEMA_ARTIFACT_*_SRC must be a valid draft-07 schema")
}

// --- OnceLock validators ------------------------------------------------------

static SCHEMA_ARTIFACT_CREATE: OnceLock<Validator> = OnceLock::new();
static SCHEMA_ARTIFACT_UPDATE: OnceLock<Validator> = OnceLock::new();
static SCHEMA_ARTIFACT_GET: OnceLock<Validator> = OnceLock::new();
static SCHEMA_ARTIFACT_LIST: OnceLock<Validator> = OnceLock::new();
static SCHEMA_ARTIFACT_DIFF: OnceLock<Validator> = OnceLock::new();

/// Return the compiled draft-07 [`Validator`] for the `ArtifactCreate` tool.
#[must_use]
pub fn schema_artifact_create() -> &'static Validator {
    SCHEMA_ARTIFACT_CREATE.get_or_init(|| compile(SCHEMA_ARTIFACT_CREATE_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `ArtifactUpdate` tool.
#[must_use]
pub fn schema_artifact_update() -> &'static Validator {
    SCHEMA_ARTIFACT_UPDATE.get_or_init(|| compile(SCHEMA_ARTIFACT_UPDATE_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `ArtifactGet` tool.
#[must_use]
pub fn schema_artifact_get() -> &'static Validator {
    SCHEMA_ARTIFACT_GET.get_or_init(|| compile(SCHEMA_ARTIFACT_GET_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `ArtifactList` tool.
#[must_use]
pub fn schema_artifact_list() -> &'static Validator {
    SCHEMA_ARTIFACT_LIST.get_or_init(|| compile(SCHEMA_ARTIFACT_LIST_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `ArtifactDiff` tool.
#[must_use]
pub fn schema_artifact_diff() -> &'static Validator {
    SCHEMA_ARTIFACT_DIFF.get_or_init(|| compile(SCHEMA_ARTIFACT_DIFF_SRC))
}

/// Validate `input` against a compiled artifact schema.
///
/// Convenience wrapper that delegates to [`helios_tools::schema::validate`].
///
/// # Errors
///
/// Returns [`HeliosError::Tool(ToolError::SchemaInvalid)`] if validation fails.
pub fn validate_artifact(schema: &Validator, input: &Value) -> HeliosResult<()> {
    validate(schema, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_all_artifact_schemas_compile_as_draft7() {
        // If any const is invalid draft-07 JSON, the accessor panics.
        let _ = schema_artifact_create();
        let _ = schema_artifact_update();
        let _ = schema_artifact_get();
        let _ = schema_artifact_list();
        let _ = schema_artifact_diff();
    }

    #[test]
    fn test_schema_create_validates_happy_and_sad() {
        // Happy path
        let valid = json!({"kind": "code", "title": "hello", "content": "fn main() {}"});
        validate(schema_artifact_create(), &valid).expect("valid create input");

        // All 9 kinds
        for kind in [
            "code", "markdown", "html", "react", "svg", "mermaid", "python", "json", "csv",
        ] {
            let input = json!({"kind": kind, "title": "t", "content": "c"});
            validate(schema_artifact_create(), &input)
                .unwrap_or_else(|e| panic!("kind '{kind}' should be valid: {e}"));
        }

        // Sad: missing required field
        let missing_kind = json!({"title": "t", "content": "c"});
        validate(schema_artifact_create(), &missing_kind).expect_err("missing kind should fail");

        // Sad: invalid kind
        let bad_kind = json!({"kind": "unknown", "title": "t", "content": "c"});
        validate(schema_artifact_create(), &bad_kind).expect_err("bad kind should fail");

        // Sad: empty title
        let empty_title = json!({"kind": "code", "title": "", "content": "c"});
        validate(schema_artifact_create(), &empty_title).expect_err("empty title should fail");
    }

    #[test]
    fn test_schema_update_validates_happy_and_sad() {
        // Happy
        let valid = json!({"artifact_id": "art_123", "content": "new content"});
        validate(schema_artifact_update(), &valid).expect("valid update input");

        let with_desc = json!({"artifact_id": "art_123", "content": "c", "description": "fix"});
        validate(schema_artifact_update(), &with_desc).expect("valid with description");

        // Sad: missing artifact_id
        let missing = json!({"content": "c"});
        validate(schema_artifact_update(), &missing).expect_err("missing artifact_id");

        // Sad: missing content
        let no_content = json!({"artifact_id": "art_123"});
        validate(schema_artifact_update(), &no_content).expect_err("missing content");
    }
}

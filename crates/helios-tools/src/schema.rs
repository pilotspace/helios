//! JSON-Schema draft-07 validation cache per CONTEXT §D-02 / §D-03.
//!
//! Every builtin tool (`Read` / `Write` / `Edit` / `Grep` / `Bash`) carries
//! a draft-07 JSON Schema describing its input. The dispatcher validates
//! tool input against the compiled schema BEFORE invoking the tool body
//! (CONTEXT §D-03: centralized validation gate). Compiling a schema is
//! non-trivial (parses JSON, builds validation tree), so each schema is
//! compiled at most once per process via [`std::sync::OnceLock`].
//!
//! Net-new pattern: there is no prior `OnceLock<Validator>` usage in Helios.
//! Established here; reused by Plans 04-03 and 04-04 when tool bodies wire
//! up `Tool::schema()`.

use std::sync::OnceLock;

use helios_core::error::{HeliosError, HeliosResult, ToolError};
use jsonschema::Validator;
use serde_json::Value;

// --- Per-tool schema source strings -----------------------------------------
//
// Draft-07 JSON Schema literals. Parsed once into `serde_json::Value`, then
// compiled into a `Validator` via `jsonschema::validator_for`. The strings
// are crate-internal consts — if one fails to compile that's a programmer
// error and the `compile` helper panics (controlled panic with diagnostic
// context; can only trip during `cargo test` since no user input reaches
// these sources).

/// Read — `{path, offset?, limit?}` per CONTEXT §D-04.
pub const SCHEMA_READ_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["path"],
    "properties": {
        "path":   { "type": "string", "minLength": 1 },
        "offset": { "type": "integer", "minimum": 1, "default": 1 },
        "limit":  { "type": "integer", "minimum": 1, "maximum": 100000, "default": 2000 }
    }
}"#;

/// Write — `{path, content}` per CONTEXT §D-05.
pub const SCHEMA_WRITE_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["path", "content"],
    "properties": {
        "path":    { "type": "string", "minLength": 1 },
        "content": { "type": "string" }
    }
}"#;

/// Edit — `{path, old_string, new_string, replace_all?}` per CONTEXT §D-05 + R-01.
pub const SCHEMA_EDIT_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["path", "old_string", "new_string"],
    "properties": {
        "path":        { "type": "string", "minLength": 1 },
        "old_string":  { "type": "string" },
        "new_string":  { "type": "string" },
        "replace_all": { "type": "boolean", "default": false }
    }
}"#;

/// Grep — `{pattern, path?, glob?, output_mode?, -A?, -B?, -C?, -i?, -n?}`
/// per CONTEXT §D-06.
pub const SCHEMA_GREP_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["pattern"],
    "properties": {
        "pattern":     { "type": "string", "minLength": 1 },
        "path":        { "type": "string" },
        "glob":        { "type": "string" },
        "output_mode": { "type": "string", "enum": ["files", "content", "count"], "default": "files" },
        "-A":          { "type": "integer", "minimum": 0 },
        "-B":          { "type": "integer", "minimum": 0 },
        "-C":          { "type": "integer", "minimum": 0 },
        "-i":          { "type": "boolean" },
        "-n":          { "type": "boolean", "default": true }
    }
}"#;

/// Bash — `{command, timeout_ms?, cwd?, description?, run_in_background?}`
/// per CONTEXT §D-07.
pub const SCHEMA_BASH_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["command"],
    "properties": {
        "command":           { "type": "string", "minLength": 1 },
        "timeout_ms":        { "type": "integer", "minimum": 1, "maximum": 300000, "default": 120000 },
        "cwd":               { "type": "string" },
        "description":       { "type": "string" },
        "run_in_background": { "type": "boolean", "default": false }
    }
}"#;

/// `WebFetch` — `{url, max_length?}` for HTTP content retrieval.
pub const SCHEMA_WEB_FETCH_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["url"],
    "properties": {
        "url":        { "type": "string", "minLength": 1 },
        "max_length": { "type": "integer", "minimum": 1, "maximum": 100000, "default": 100000 }
    }
}"#;

/// `FileOutline` — `{path}` — returns symbol outline for a source file.
pub const SCHEMA_FILE_OUTLINE_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["path"],
    "properties": {
        "path": { "type": "string", "minLength": 1 }
    }
}"#;

/// `WebSearch` — `{query, num_results?}` for web search.
pub const SCHEMA_WEB_SEARCH_SRC: &str = r#"{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "type": "object",
    "additionalProperties": false,
    "required": ["query"],
    "properties": {
        "query":       { "type": "string", "minLength": 1 },
        "num_results": { "type": "integer", "minimum": 1, "maximum": 20, "default": 10 }
    }
}"#;

// --- Compile helpers --------------------------------------------------------

fn compile(src: &str) -> Validator {
    // Parse-then-compile. Panic message includes the source literal slice so
    // if a future edit breaks a schema the test output is actionable. Can
    // only fire on programmer error (const sources), not runtime input.
    let value: Value = serde_json::from_str(src).expect("SCHEMA_*_SRC must be valid JSON");
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft7)
        .build(&value)
        .expect("SCHEMA_*_SRC must be a valid draft-07 schema")
}

static SCHEMA_READ: OnceLock<Validator> = OnceLock::new();
static SCHEMA_WRITE: OnceLock<Validator> = OnceLock::new();
static SCHEMA_EDIT: OnceLock<Validator> = OnceLock::new();
static SCHEMA_GREP: OnceLock<Validator> = OnceLock::new();
static SCHEMA_BASH: OnceLock<Validator> = OnceLock::new();
static SCHEMA_WEB_FETCH: OnceLock<Validator> = OnceLock::new();
static SCHEMA_WEB_SEARCH: OnceLock<Validator> = OnceLock::new();
static SCHEMA_FILE_OUTLINE: OnceLock<Validator> = OnceLock::new();

/// Return the compiled draft-07 [`Validator`] for the `Read` tool. Compiles
/// once per process.
#[must_use]
pub fn schema_read() -> &'static Validator {
    SCHEMA_READ.get_or_init(|| compile(SCHEMA_READ_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `Write` tool.
#[must_use]
pub fn schema_write() -> &'static Validator {
    SCHEMA_WRITE.get_or_init(|| compile(SCHEMA_WRITE_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `Edit` tool.
#[must_use]
pub fn schema_edit() -> &'static Validator {
    SCHEMA_EDIT.get_or_init(|| compile(SCHEMA_EDIT_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `Grep` tool.
#[must_use]
pub fn schema_grep() -> &'static Validator {
    SCHEMA_GREP.get_or_init(|| compile(SCHEMA_GREP_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `Bash` tool.
#[must_use]
pub fn schema_bash() -> &'static Validator {
    SCHEMA_BASH.get_or_init(|| compile(SCHEMA_BASH_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `WebFetch` tool.
#[must_use]
pub fn schema_web_fetch() -> &'static Validator {
    SCHEMA_WEB_FETCH.get_or_init(|| compile(SCHEMA_WEB_FETCH_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `WebSearch` tool.
#[must_use]
pub fn schema_web_search() -> &'static Validator {
    SCHEMA_WEB_SEARCH.get_or_init(|| compile(SCHEMA_WEB_SEARCH_SRC))
}

/// Return the compiled draft-07 [`Validator`] for the `FileOutline` tool.
#[must_use]
pub fn schema_file_outline() -> &'static Validator {
    SCHEMA_FILE_OUTLINE.get_or_init(|| compile(SCHEMA_FILE_OUTLINE_SRC))
}

/// Validate `input` against `schema`. On failure returns
/// [`ToolError::SchemaInvalid`] wrapped in [`HeliosError::Tool`], with `detail`
/// containing the newline-joined list of validation errors.
///
/// Uses `jsonschema::Validator::iter_errors` to enumerate every violation
/// rather than just the first, so models can fix all errors in one round-trip.
///
/// # Errors
///
/// Returns [`HeliosError::Tool`] wrapping [`ToolError::SchemaInvalid`] if
/// `input` does not satisfy `schema`.
pub fn validate(schema: &Validator, input: &Value) -> HeliosResult<()> {
    if schema.is_valid(input) {
        return Ok(());
    }
    let detail = schema
        .iter_errors(input)
        .map(|e| format!("{}: {}", e.instance_path(), e))
        .collect::<Vec<_>>()
        .join("\n");
    Err(HeliosError::Tool(ToolError::SchemaInvalid { detail }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_schema_read_compiles_once() {
        let a = schema_read();
        let b = schema_read();
        // Pointer equality: OnceLock guarantees a single allocation per key.
        assert!(std::ptr::eq(a, b), "schema_read must cache via OnceLock");
    }

    #[test]
    fn test_schema_read_validates_valid_input() {
        let v = json!({"path": "src/main.rs", "offset": 1, "limit": 500});
        validate(schema_read(), &v).expect("valid Read input");
    }

    #[test]
    fn test_schema_read_rejects_missing_path() {
        let v = json!({});
        let err = validate(schema_read(), &v).expect_err("missing path must fail");
        match err {
            HeliosError::Tool(ToolError::SchemaInvalid { detail }) => {
                assert!(!detail.is_empty(), "detail must be populated");
            },
            other => panic!("expected SchemaInvalid, got {other:?}"),
        }
    }

    #[test]
    fn test_schema_read_rejects_wrong_type() {
        let v = json!({"path": 42});
        let err = validate(schema_read(), &v).expect_err("wrong type must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_schema_write_validates() {
        validate(schema_write(), &json!({"path": "x", "content": "y"})).expect("valid Write input");
        let err =
            validate(schema_write(), &json!({"path": "x"})).expect_err("missing content must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_schema_edit_validates() {
        validate(
            schema_edit(),
            &json!({"path": "x", "old_string": "a", "new_string": "b"}),
        )
        .expect("valid Edit input (replace_all default)");
        validate(
            schema_edit(),
            &json!({"path": "x", "old_string": "a", "new_string": "b", "replace_all": true}),
        )
        .expect("valid Edit input with replace_all=true");
        let err = validate(schema_edit(), &json!({"path": "x", "old_string": "a"}))
            .expect_err("missing new_string must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_schema_grep_validates() {
        validate(schema_grep(), &json!({"pattern": "TODO"})).expect("valid Grep input (defaults)");
        let err = validate(
            schema_grep(),
            &json!({"pattern": "TODO", "output_mode": "bogus"}),
        )
        .expect_err("bad output_mode must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn test_schema_bash_validates() {
        validate(schema_bash(), &json!({"command": "echo hi"})).expect("valid Bash input");
        let err = validate(
            schema_bash(),
            &json!({"command": "echo", "timeout_ms": 400_000}),
        )
        .expect_err("timeout_ms > 300_000 must fail");
        assert!(matches!(
            err,
            HeliosError::Tool(ToolError::SchemaInvalid { .. })
        ));
    }

    /// B3 invariant — every builtin schema const is a valid draft-07 document.
    /// Because `schema_*()` wraps `compile(..).expect(..)`, a bad const would
    /// panic on first access. Exercising each accessor here ensures all 5
    /// ship valid draft-07 documents before Plans 04-03 / 04-04 wire them
    /// into tool bodies.
    #[test]
    fn test_all_builtin_schemas_compile_as_draft7() {
        let _ = schema_read();
        let _ = schema_write();
        let _ = schema_edit();
        let _ = schema_grep();
        let _ = schema_bash();
    }
}

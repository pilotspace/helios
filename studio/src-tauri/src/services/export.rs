//! Session export service — Markdown and JSON formatters.
//!
//! Provides [`SessionExporter`] with two output formats:
//! - [`ExportFormat::Markdown`]: YAML frontmatter + H2-blocked messages
//! - [`ExportFormat::Json`]: structured JSON with session metadata + messages array
//!
//! The IPC command [`crate::ipc::session::session_export`] calls
//! [`SessionExporter::export`] and returns the [`ExportResult`] to
//! the frontend, which handles file save / clipboard via tauri-plugin-fs.

use serde::{Deserialize, Serialize};

use crate::app_state::{SessionMeta, StoredMessage};

/// Export format selector.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub enum ExportFormat {
    /// YAML frontmatter + H2-blocked messages in Markdown.
    Markdown,
    /// Structured JSON with session_id, created_at, messages, artifacts arrays.
    Json,
}

/// Result of a session export operation.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ExportResult {
    /// The formatted export content (Markdown text or JSON string).
    pub content: String,
    /// Suggested filename including extension, e.g. `"my-chat-2026-04-26.md"`.
    pub filename_hint: String,
    /// MIME type for downstream handling: `"text/markdown"` or `"application/json"`.
    pub mime_type: String,
}

/// Stateless session export formatter.
pub struct SessionExporter;

impl SessionExporter {
    /// Export a session to the given format.
    ///
    /// - `session`: metadata for the session being exported
    /// - `messages`: ordered messages (ascending by `created_at`)
    /// - `format`: target export format
    ///
    /// Returns an [`ExportResult`] with the formatted content and file hints.
    pub fn export(
        session: &SessionMeta,
        messages: &[StoredMessage],
        format: ExportFormat,
    ) -> ExportResult {
        match format {
            ExportFormat::Markdown => Self::markdown_export(session, messages),
            ExportFormat::Json => Self::json_export(session, messages),
        }
    }

    fn markdown_export(session: &SessionMeta, messages: &[StoredMessage]) -> ExportResult {
        let created_at_str = ms_to_rfc3339(session.created_at);
        let exported_at_str = ms_to_rfc3339(chrono::Utc::now().timestamp_millis());
        let title = if session.title.is_empty() {
            "Untitled"
        } else {
            &session.title
        };

        let mut out = String::new();
        // YAML frontmatter
        out.push_str("---\n");
        out.push_str(&format!("session_id: {}\n", session.id));
        out.push_str(&format!("title: {title}\n"));
        out.push_str(&format!("created_at: {created_at_str}\n"));
        out.push_str(&format!("exported_at: {exported_at_str}\n"));
        out.push_str("---\n");

        // Sort messages by created_at ascending
        let mut sorted: Vec<&StoredMessage> = messages.iter().collect();
        sorted.sort_by_key(|m| m.created_at);

        for msg in sorted {
            out.push('\n');
            let role_label = if msg.role == "assistant" {
                "Assistant"
            } else {
                "User"
            };
            out.push_str(&format!("## {role_label}\n\n"));
            out.push_str(&msg.content);
            out.push('\n');
        }

        let filename_hint = build_filename_hint(&session.title, session.created_at, "md");
        ExportResult {
            content: out,
            filename_hint,
            mime_type: "text/markdown".to_string(),
        }
    }

    fn json_export(session: &SessionMeta, messages: &[StoredMessage]) -> ExportResult {
        let title = if session.title.is_empty() {
            "Untitled".to_string()
        } else {
            session.title.clone()
        };

        let messages_json: Vec<serde_json::Value> = messages
            .iter()
            .map(|m| {
                serde_json::json!({
                    "role": m.role,
                    "content": m.content,
                    "created_at": ms_to_rfc3339(m.created_at),
                })
            })
            .collect();

        let export_doc = serde_json::json!({
            "session_id": session.id,
            "title": title,
            "created_at": ms_to_rfc3339(session.created_at),
            "messages": messages_json,
            "artifacts": [],
        });

        let content =
            serde_json::to_string_pretty(&export_doc).unwrap_or_else(|_| "{}".to_string());

        let filename_hint = build_filename_hint(&session.title, session.created_at, "json");
        ExportResult {
            content,
            filename_hint,
            mime_type: "application/json".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Convert Unix millisecond timestamp to RFC 3339 string.
///
/// Returns the epoch start on invalid input rather than panicking.
fn ms_to_rfc3339(ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339()
}

/// Build a filename hint from session title, creation timestamp, and extension.
///
/// Example: `"My Chat"`, ts=2026-04-26, ext="md" → `"my-chat-2026-04-26.md"`.
fn build_filename_hint(title: &str, created_at_ms: i64, ext: &str) -> String {
    let slug = slugify(title);
    let date_str = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(created_at_ms)
        .unwrap_or_default()
        .format("%Y-%m-%d")
        .to_string();
    if slug.is_empty() {
        format!("session-{date_str}.{ext}")
    } else {
        format!("{slug}-{date_str}.{ext}")
    }
}

/// Convert a title string to a URL/filename-safe slug.
///
/// Lowercases, replaces spaces with `-`, strips non-alphanumeric non-hyphen characters.
fn slugify(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .collect::<String>()
        // Collapse multiple consecutive hyphens
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_session(title: &str) -> SessionMeta {
        SessionMeta {
            id: "sess-001".to_string(),
            title: title.to_string(),
            pinned: false,
            created_at: 1_745_712_000_000, // 2026-04-26T12:00:00Z approx
            updated_at: 1_745_712_000_000,
            project_id: None,
            parent_session_id: None,
            titled: false,
            messages: Vec::new(),
        }
    }

    fn make_message(role: &str, content: &str, offset_ms: i64) -> StoredMessage {
        StoredMessage {
            id: uuid::Uuid::new_v4().to_string(),
            role: role.to_string(),
            content: content.to_string(),
            model: None,
            created_at: 1_745_712_000_000 + offset_ms,
            parent_id: None,
            sibling_ids: None,
        }
    }

    // -----------------------------------------------------------------------
    // Markdown tests
    // -----------------------------------------------------------------------

    /// Test 1: empty session → output starts with YAML frontmatter block only.
    #[test]
    fn markdown_export_empty_session_returns_frontmatter_only() {
        let session = make_session("Empty Chat");
        let result = SessionExporter::export(&session, &[], ExportFormat::Markdown);
        assert!(
            result.content.starts_with("---\n"),
            "must start with YAML frontmatter: {:?}",
            result.content
        );
        assert!(
            result.content.contains("session_id: sess-001"),
            "frontmatter must contain session_id"
        );
        assert!(
            result.content.contains("\n---\n"),
            "frontmatter must be closed with ---"
        );
    }

    /// Test 2: one user message → "## User\n\n{content}\n" block present.
    #[test]
    fn markdown_export_user_message_becomes_h2_user_block() {
        let session = make_session("My Chat");
        let msg = make_message("user", "Hello world", 0);
        let result = SessionExporter::export(&session, &[msg], ExportFormat::Markdown);
        assert!(
            result.content.contains("## User\n\nHello world\n"),
            "user message block missing: {:?}",
            result.content
        );
    }

    /// Test 3: one assistant message → rendered as-is under "## Assistant".
    #[test]
    fn markdown_export_assistant_message_becomes_h2_assistant_block() {
        let session = make_session("My Chat");
        let msg = make_message("assistant", "Here is my **response**.", 0);
        let result = SessionExporter::export(&session, &[msg], ExportFormat::Markdown);
        assert!(
            result
                .content
                .contains("## Assistant\n\nHere is my **response**.\n"),
            "assistant message block missing: {:?}",
            result.content
        );
    }

    /// Test 4: two messages with different timestamps → user (earlier) first.
    #[test]
    fn markdown_export_multiple_messages_ordered_by_created_at() {
        let session = make_session("Ordered Chat");
        let user_msg = make_message("user", "First message", 0);
        let asst_msg = make_message("assistant", "Second message", 1000);
        // Pass assistant first to verify sorting
        let result =
            SessionExporter::export(&session, &[asst_msg, user_msg], ExportFormat::Markdown);
        let user_pos = result.content.find("## User").unwrap_or(usize::MAX);
        let asst_pos = result.content.find("## Assistant").unwrap_or(usize::MAX);
        assert!(
            user_pos < asst_pos,
            "user message (earlier timestamp) must appear before assistant: {:?}",
            result.content
        );
    }

    /// Test 9: assistant message with code block preserved verbatim.
    #[test]
    fn markdown_export_code_in_assistant_message_preserved() {
        let session = make_session("Code Chat");
        let code_content = "Here:\n```rust\nfn main() {}\n```\nDone.";
        let msg = make_message("assistant", code_content, 0);
        let result = SessionExporter::export(&session, &[msg], ExportFormat::Markdown);
        assert!(
            result.content.contains("```rust\nfn main() {}\n```"),
            "code block must be preserved verbatim: {:?}",
            result.content
        );
    }

    // -----------------------------------------------------------------------
    // JSON tests
    // -----------------------------------------------------------------------

    /// Test 5: JSON output contains required top-level keys.
    #[test]
    fn json_export_structure_contains_required_fields() {
        let session = make_session("JSON Chat");
        let result = SessionExporter::export(&session, &[], ExportFormat::Json);
        let parsed: serde_json::Value =
            serde_json::from_str(&result.content).expect("must be valid JSON");
        assert!(parsed["session_id"].is_string(), "missing session_id");
        assert!(parsed["created_at"].is_string(), "missing created_at");
        assert!(parsed["messages"].is_array(), "missing messages array");
        assert!(parsed["artifacts"].is_array(), "missing artifacts array");
    }

    /// Test 6: message array preserves role and content.
    #[test]
    fn json_export_message_array_preserves_role_and_content() {
        let session = make_session("Role Test");
        let msg = make_message("user", "test content", 0);
        let result = SessionExporter::export(&session, &[msg], ExportFormat::Json);
        let parsed: serde_json::Value =
            serde_json::from_str(&result.content).expect("must be valid JSON");
        let messages = parsed["messages"]
            .as_array()
            .expect("messages must be array");
        assert_eq!(messages.len(), 1, "expected one message");
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[0]["content"], "test content");
    }

    /// Test 7: created_at field is valid RFC 3339 / ISO 8601.
    #[test]
    fn json_export_created_at_is_iso8601() {
        let session = make_session("Timestamp Test");
        let result = SessionExporter::export(&session, &[], ExportFormat::Json);
        let parsed: serde_json::Value =
            serde_json::from_str(&result.content).expect("must be valid JSON");
        let created_at = parsed["created_at"]
            .as_str()
            .expect("created_at must be a string");
        chrono::DateTime::parse_from_rfc3339(created_at)
            .expect("created_at must parse as RFC 3339");
    }

    /// Test 10: artifacts array always present even with no artifacts.
    #[test]
    fn json_export_empty_artifacts_array_present() {
        let session = make_session("No Artifacts");
        let result = SessionExporter::export(&session, &[], ExportFormat::Json);
        let parsed: serde_json::Value =
            serde_json::from_str(&result.content).expect("must be valid JSON");
        let artifacts = parsed["artifacts"]
            .as_array()
            .expect("artifacts must be present as array");
        assert!(
            artifacts.is_empty(),
            "artifacts must be empty array when none present"
        );
    }

    // -----------------------------------------------------------------------
    // Filename hint tests
    // -----------------------------------------------------------------------

    /// Test 8: markdown export with session title "My Chat" → filename contains "my-chat".
    #[test]
    fn export_result_contains_filename_suggestion() {
        let session = make_session("My Chat");
        let result = SessionExporter::export(&session, &[], ExportFormat::Markdown);
        assert!(
            result.filename_hint.contains("my-chat"),
            "filename_hint must contain slugified title: {:?}",
            result.filename_hint
        );
        assert!(
            result.filename_hint.ends_with(".md"),
            "markdown export must have .md extension: {:?}",
            result.filename_hint
        );
    }

    // -----------------------------------------------------------------------
    // slugify helper tests (REFACTOR: extracted helper)
    // -----------------------------------------------------------------------

    #[test]
    fn slugify_lowercases_and_replaces_spaces() {
        assert_eq!(slugify("My Chat Title"), "my-chat-title");
    }

    #[test]
    fn slugify_strips_special_characters() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
    }

    #[test]
    fn slugify_collapses_multiple_hyphens() {
        assert_eq!(slugify("Hello  World"), "hello-world");
    }

    #[test]
    fn slugify_empty_string_returns_empty() {
        assert!(slugify("").is_empty());
    }
}

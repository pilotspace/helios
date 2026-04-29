//! `DocxReadTool` + `DocxWriteTool` — DOCX parse/write via `docx-rs`.
//!
//! # `DocxReadTool`
//!
//! Parses a DOCX file and extracts a typed JSON tree containing:
//! - headings (level + text)
//! - paragraphs (text, alignment style)
//! - tables (rows × cells)
//! - lists (items with level)
//!
//! Size limit: 10 MB (enforced by [`super::size_guard`]).
//!
//! # `DocxWriteTool`
//!
//! Accepts the same JSON tree shape produced by `DocxReadTool` and emits a
//! valid `.docx` file. The output path is written to the filesystem; the
//! tool returns the byte count of the produced file.
//!
//! # Limitations (Phase 18)
//!
//! - Track-changes / revision marks are ignored (deferred).
//! - Only headings, paragraphs, tables, and lists are extracted. Complex
//!   OOXML constructs (drawing objects, equations) are silently skipped.

use async_trait::async_trait;
use docx_rs::{Docx, Paragraph, Run, Table, TableCell, TableRow, read_docx};
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::size_guard::{self, OfficeFormat};
use crate::path::resolve_under;

// ---------------------------------------------------------------------------
// Typed document tree
// ---------------------------------------------------------------------------

/// A single element in a parsed DOCX document tree.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocxElement {
    /// A heading block.
    Heading {
        /// Heading level (1–6).
        level: u8,
        /// Text content.
        text: String,
    },
    /// A body paragraph.
    Paragraph {
        /// Text content.
        text: String,
    },
    /// A list item.
    ListItem {
        /// Nesting level (0-based).
        level: u8,
        /// Item text.
        text: String,
    },
    /// A table row (each `cells` entry is cell text).
    TableRow {
        /// Ordered cell text values.
        cells: Vec<String>,
    },
}

// ---------------------------------------------------------------------------
// Input schema raw JSON
// ---------------------------------------------------------------------------

const SCHEMA_DOCX_READ: &str = r#"{
  "type": "object",
  "required": ["path"],
  "properties": {
    "path": { "type": "string", "description": "Path to the .docx file to read." }
  },
  "additionalProperties": false
}"#;

const SCHEMA_DOCX_WRITE: &str = r#"{
  "type": "object",
  "required": ["path", "elements"],
  "properties": {
    "path": { "type": "string", "description": "Output path for the .docx file." },
    "elements": {
      "type": "array",
      "description": "Ordered document elements (headings, paragraphs, list items, table rows).",
      "items": { "type": "object" }
    }
  },
  "additionalProperties": false
}"#;

// ---------------------------------------------------------------------------
// Read input
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ReadInput {
    path: String,
}

// ---------------------------------------------------------------------------
// DocxReadTool
// ---------------------------------------------------------------------------

/// DOCX reader — extracts a typed element tree from a `.docx` file.
pub struct DocxReadTool;

#[async_trait]
impl Tool for DocxReadTool {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "DocxRead"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "DocxRead".into(),
            description: "Parse a .docx file and extract headings, paragraphs, tables, and list items as a JSON tree. Size limit: 10 MB.".into(),
            input_schema: serde_json::from_str(SCHEMA_DOCX_READ)
                .expect("SCHEMA_DOCX_READ must be valid JSON"),
        }
    }

    fn is_concurrency_safe(&self, _input: &Value) -> bool {
        true
    }

    fn is_read_only(&self, _input: &Value) -> bool {
        true
    }

    async fn run(&self, input: Value, ctx: ToolCtx) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = ctx.call_id.unwrap_or_default();
        let started = ToolEvent::Started { call_id };

        let finished = match docx_read_body(input, &ctx).await {
            Ok(elements) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "elements": elements }),
                },
            },
            Err(e) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: true,
                    output: serde_json::json!({ "error": e.to_string() }),
                },
            },
        };
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

async fn docx_read_body(input: Value, ctx: &ToolCtx) -> HeliosResult<Vec<DocxElement>> {
    let args: ReadInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    size_guard::check(&resolved, OfficeFormat::Docx).await?;

    // Parse is blocking (docx-rs is sync); run in blocking thread pool.
    let path_buf = resolved.clone();
    let doc = tokio::task::spawn_blocking(move || {
        let bytes =
            std::fs::read(&path_buf).map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;
        parse_docx_bytes(&bytes)
    })
    .await
    .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}"))))??;

    Ok(doc)
}

/// Parse raw DOCX bytes into a typed element tree.
///
/// This function is sync (docx-rs API is sync) and is called from
/// `tokio::task::spawn_blocking`.
pub(crate) fn parse_docx_bytes(bytes: &[u8]) -> HeliosResult<Vec<DocxElement>> {
    let doc = read_docx(bytes)
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("docx parse: {e:?}"))))?;

    let mut elements = Vec::new();

    for child in &doc.document.children {
        match child {
            docx_rs::DocumentChild::Paragraph(p) => {
                let text = extract_paragraph_text(p);
                if text.trim().is_empty() {
                    continue;
                }
                // Detect heading style from numbering / style.
                if let Some(level) = detect_heading_level(p) {
                    elements.push(DocxElement::Heading { level, text });
                } else if let Some(level) = detect_list_level(p) {
                    elements.push(DocxElement::ListItem { level, text });
                } else {
                    elements.push(DocxElement::Paragraph { text });
                }
            },
            docx_rs::DocumentChild::Table(t) => {
                for child in &t.rows {
                    let docx_rs::TableChild::TableRow(row) = child;
                    let cells = extract_table_row(row);
                    elements.push(DocxElement::TableRow { cells });
                }
            },
            _ => {
                // Skip sdt, bookmarks, etc.
            },
        }
    }

    Ok(elements)
}

fn extract_paragraph_text(p: &docx_rs::Paragraph) -> String {
    let mut out = String::new();
    for child in &p.children {
        if let docx_rs::ParagraphChild::Run(r) = child {
            for rc in &r.children {
                if let docx_rs::RunChild::Text(t) = rc {
                    out.push_str(&t.text);
                }
            }
        }
    }
    out
}

fn detect_heading_level(p: &docx_rs::Paragraph) -> Option<u8> {
    let style = p.property.style.as_ref()?.val.to_lowercase();
    if style.starts_with("heading") {
        // "heading1" → level 1, "heading 1" → level 1
        let rest = style.trim_start_matches("heading").trim();
        rest.parse::<u8>().ok()
    } else {
        None
    }
}

fn detect_list_level(p: &docx_rs::Paragraph) -> Option<u8> {
    p.property.numbering_property.as_ref().map(|np| {
        np.level
            .as_ref()
            .and_then(|lvl| lvl.val.try_into().ok())
            .unwrap_or(0)
    })
}

fn extract_table_row(row: &docx_rs::TableRow) -> Vec<String> {
    row.cells
        .iter()
        .map(|cell| match cell {
            docx_rs::TableRowChild::TableCell(tc) => tc
                .children
                .iter()
                .filter_map(|tcc| match tcc {
                    docx_rs::TableCellContent::Paragraph(p) => Some(extract_paragraph_text(p)),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Write input
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct WriteInput {
    path: String,
    elements: Vec<DocxElement>,
}

// ---------------------------------------------------------------------------
// DocxWriteTool
// ---------------------------------------------------------------------------

/// DOCX writer — produces a `.docx` file from a typed element tree.
pub struct DocxWriteTool;

#[async_trait]
impl Tool for DocxWriteTool {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "DocxWrite"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "DocxWrite".into(),
            description: "Write a .docx file from a typed element tree (headings, paragraphs, tables, list items).".into(),
            input_schema: serde_json::from_str(SCHEMA_DOCX_WRITE)
                .expect("SCHEMA_DOCX_WRITE must be valid JSON"),
        }
    }

    fn is_concurrency_safe(&self, _input: &Value) -> bool {
        false
    }

    fn is_read_only(&self, _input: &Value) -> bool {
        false
    }

    async fn run(&self, input: Value, ctx: ToolCtx) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = ctx.call_id.unwrap_or_default();
        let started = ToolEvent::Started { call_id };

        let finished = match docx_write_body(input, &ctx).await {
            Ok(bytes_written) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "bytes_written": bytes_written }),
                },
            },
            Err(e) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: true,
                    output: serde_json::json!({ "error": e.to_string() }),
                },
            },
        };
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

async fn docx_write_body(input: Value, ctx: &ToolCtx) -> HeliosResult<usize> {
    let args: WriteInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    let elements = args.elements;

    let bytes = tokio::task::spawn_blocking(move || build_docx_bytes(&elements))
        .await
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}"))))??;

    let len = bytes.len();
    tokio::fs::write(&resolved, &bytes)
        .await
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;

    Ok(len)
}

/// Build a DOCX file from the element tree and return raw bytes.
pub(crate) fn build_docx_bytes(elements: &[DocxElement]) -> HeliosResult<Vec<u8>> {
    let mut doc = Docx::new();

    for elem in elements {
        match elem {
            DocxElement::Heading { level, text } => {
                let style = format!("Heading{level}");
                let p = Paragraph::new()
                    .add_run(Run::new().add_text(text.as_str()))
                    .style(&style);
                doc = doc.add_paragraph(p);
            },
            DocxElement::Paragraph { text } => {
                let p = Paragraph::new().add_run(Run::new().add_text(text.as_str()));
                doc = doc.add_paragraph(p);
            },
            DocxElement::ListItem { text, .. } => {
                // Simple list item — no numbering property set (deferred to v1.2).
                let p = Paragraph::new().add_run(Run::new().add_text(text.as_str()));
                doc = doc.add_paragraph(p);
            },
            DocxElement::TableRow { cells } => {
                let row = TableRow::new(
                    cells
                        .iter()
                        .map(|c| {
                            TableCell::new().add_paragraph(
                                Paragraph::new().add_run(Run::new().add_text(c.as_str())),
                            )
                        })
                        .collect(),
                );
                doc = doc.add_table(Table::new(vec![row]));
            },
        }
    }

    let mut buf = std::io::Cursor::new(Vec::new());
    doc.build()
        .pack(&mut buf)
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("docx build: {e:?}"))))?;
    Ok(buf.into_inner())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use helios_core::permission::PermissionMode;
    use helios_core::tool::SessionSnapshot;
    use helios_core::traits::CancellationToken;
    use tempfile::TempDir;

    async fn temp_ctx() -> (TempDir, ToolCtx) {
        let tmp = TempDir::new().expect("tempdir");
        let cwd = tokio::fs::canonicalize(tmp.path())
            .await
            .expect("canonicalize");
        let session = SessionSnapshot {
            id: helios_core::id::SessionId::new(),
            cwd: cwd.clone(),
            permission_mode: PermissionMode::Default,
            depth: 0,
        };
        (tmp, ToolCtx::for_test(session, CancellationToken::new()))
    }

    async fn run_read(input: Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = DocxReadTool.run(input, ctx).await.expect("run ok");
        let mut events = vec![];
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    async fn run_write(input: Value, ctx: ToolCtx) -> ToolResult {
        let mut stream = DocxWriteTool.run(input, ctx).await.expect("run ok");
        let mut events = vec![];
        while let Some(ev) = stream.next().await {
            events.push(ev);
        }
        match events.last() {
            Some(ToolEvent::Finished { result, .. }) => result.clone(),
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn docx_write_produces_parseable_output() {
        let (_tmp, ctx) = temp_ctx().await;
        let elements = vec![
            DocxElement::Heading {
                level: 1,
                text: "Title".into(),
            },
            DocxElement::Paragraph {
                text: "Body text here.".into(),
            },
            DocxElement::Paragraph {
                text: "Second paragraph.".into(),
            },
        ];
        let result = run_write(
            serde_json::json!({
                "path": "out.docx",
                "elements": elements
            }),
            ctx.clone(),
        )
        .await;
        assert!(!result.is_error, "write failed: {}", result.output);
        let bytes_written = result.output["bytes_written"].as_u64().unwrap();
        assert!(bytes_written > 0, "must produce non-empty output");

        // The produced file must be parseable back.
        let docx_path = ctx.cwd.join("out.docx");
        let bytes = tokio::fs::read(&docx_path).await.expect("read back");
        let parsed = parse_docx_bytes(&bytes).expect("re-parse");
        assert!(
            parsed
                .iter()
                .any(|e| matches!(e, DocxElement::Heading { level: 1, .. })),
            "round-trip must preserve Heading level=1"
        );
    }

    #[tokio::test]
    async fn docx_read_round_trips_headings_and_paragraphs() {
        let (_tmp, ctx) = temp_ctx().await;

        // Write a known document.
        let elements = vec![
            DocxElement::Heading {
                level: 1,
                text: "Intro".into(),
            },
            DocxElement::Heading {
                level: 2,
                text: "Sub".into(),
            },
            DocxElement::Paragraph {
                text: "Hello world".into(),
            },
        ];
        let bytes = build_docx_bytes(&elements).expect("build");
        let docx_path = ctx.cwd.join("test.docx");
        tokio::fs::write(&docx_path, &bytes).await.expect("write");

        let result = run_read(serde_json::json!({ "path": "test.docx" }), ctx).await;
        assert!(!result.is_error, "read failed: {}", result.output);

        let parsed: Vec<DocxElement> =
            serde_json::from_value(result.output["elements"].clone()).expect("parse elements");
        assert!(
            parsed
                .iter()
                .any(|e| matches!(e, DocxElement::Heading { level: 1, text } if text == "Intro")),
            "must contain Heading level=1 'Intro'"
        );
        assert!(
            parsed
                .iter()
                .any(|e| matches!(e, DocxElement::Paragraph { text } if text == "Hello world")),
            "must contain Paragraph 'Hello world'"
        );
    }

    #[tokio::test]
    async fn docx_read_tables_extracted_as_rows() {
        let (_tmp, ctx) = temp_ctx().await;

        let elements = vec![
            DocxElement::TableRow {
                cells: vec!["A".into(), "B".into()],
            },
            DocxElement::TableRow {
                cells: vec!["C".into(), "D".into()],
            },
        ];
        let bytes = build_docx_bytes(&elements).expect("build");
        let docx_path = ctx.cwd.join("table.docx");
        tokio::fs::write(&docx_path, &bytes).await.expect("write");

        let result = run_read(serde_json::json!({ "path": "table.docx" }), ctx).await;
        assert!(!result.is_error, "read failed: {}", result.output);

        let parsed: Vec<DocxElement> =
            serde_json::from_value(result.output["elements"].clone()).expect("parse elements");
        let rows: Vec<_> = parsed
            .iter()
            .filter(|e| matches!(e, DocxElement::TableRow { .. }))
            .collect();
        assert!(!rows.is_empty(), "must extract at least one table row");
    }

    #[tokio::test]
    async fn docx_read_over_size_limit_returns_error() {
        let (_tmp, ctx) = temp_ctx().await;

        // Create a file whose metadata length exceeds DOCX limit.
        // We write a sparse file by seeking past the limit then writing one byte.
        let docx_path = ctx.cwd.join("huge.docx");
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut f = std::fs::File::create(&docx_path).expect("create");
            f.seek(SeekFrom::Start(super::super::size_guard::limits::DOCX + 1))
                .expect("seek");
            f.write_all(b"\0").expect("write");
        }

        let result = run_read(serde_json::json!({ "path": "huge.docx" }), ctx).await;
        assert!(result.is_error, "must reject oversized file");
        let msg = result.output["error"].as_str().expect("error msg");
        assert!(
            msg.contains("too large") || msg.contains("exceeds"),
            "got: {msg}"
        );
    }
}

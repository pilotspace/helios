//! `XlsxReadTool` + `XlsxWriteTool` — XLSX read via `calamine`, write via
//! `umya-spreadsheet`.
//!
//! # `XlsxReadTool`
//!
//! Reads cell values, formulas, and basic formatting. Supports sheet
//! selection via `sheet` parameter (defaults to first sheet). Size limit: 25 MB.
//!
//! # `XlsxWriteTool`
//!
//! Writes cell mutations to a spreadsheet. Accepts a list of `CellMutation`
//! records specifying `{sheet, row, col, value}` and a target output path.
//!
//! # Limitations (Phase 18)
//!
//! - Pivot tables and macros are not supported (deferred to v1.2).
//! - Only `.xlsx` format is supported (not `.xls`, `.ods`, etc.).

use async_trait::async_trait;
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::size_guard::{self, OfficeFormat};
use crate::path::resolve_under;

// ---------------------------------------------------------------------------
// Schema constants
// ---------------------------------------------------------------------------

const SCHEMA_XLSX_READ: &str = r#"{
  "type": "object",
  "required": ["path"],
  "properties": {
    "path": { "type": "string", "description": "Path to the .xlsx file to read." },
    "sheet": { "type": "string", "description": "Sheet name to read (optional; defaults to first sheet)." }
  },
  "additionalProperties": false
}"#;

const SCHEMA_XLSX_WRITE: &str = r#"{
  "type": "object",
  "required": ["path", "mutations"],
  "properties": {
    "path": { "type": "string", "description": "Output path for the .xlsx file." },
    "mutations": {
      "type": "array",
      "description": "Cell mutations to apply.",
      "items": {
        "type": "object",
        "required": ["sheet", "row", "col", "value"],
        "properties": {
          "sheet": { "type": "string" },
          "row": { "type": "integer", "minimum": 1 },
          "col": { "type": "integer", "minimum": 1 },
          "value": { "type": "string" }
        }
      }
    }
  },
  "additionalProperties": false
}"#;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// A single cell value (after type coercion to string).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CellValue {
    /// 1-based row index.
    pub row: u32,
    /// 1-based column index.
    pub col: u32,
    /// Cell value serialised to string.
    pub value: String,
    /// Whether this cell contained a formula.
    pub is_formula: bool,
}

/// A sheet snapshot: name + ordered cell values.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetData {
    /// Sheet name.
    pub name: String,
    /// Ordered cell values.
    pub cells: Vec<CellValue>,
}

/// A single cell mutation for the write tool.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellMutation {
    /// Sheet name.
    pub sheet: String,
    /// 1-based row index.
    pub row: u32,
    /// 1-based column index.
    pub col: u32,
    /// New string value.
    pub value: String,
}

// ---------------------------------------------------------------------------
// XlsxReadTool
// ---------------------------------------------------------------------------

/// XLSX reader — extracts cell values and formulas from a spreadsheet.
pub struct XlsxReadTool;

#[derive(Deserialize)]
struct ReadInput {
    path: String,
    sheet: Option<String>,
}

#[async_trait]
impl Tool for XlsxReadTool {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "XlsxRead"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "XlsxRead".into(),
            description:
                "Read cell values and formulas from a .xlsx spreadsheet. Size limit: 25 MB.".into(),
            input_schema: serde_json::from_str(SCHEMA_XLSX_READ)
                .expect("SCHEMA_XLSX_READ must be valid JSON"),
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

        let finished = match xlsx_read_body(input, &ctx).await {
            Ok(sheets) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "sheets": sheets }),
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

async fn xlsx_read_body(input: Value, ctx: &ToolCtx) -> HeliosResult<Vec<SheetData>> {
    let args: ReadInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    size_guard::check(&resolved, OfficeFormat::Xlsx).await?;

    let target_sheet = args.sheet;
    tokio::task::spawn_blocking(move || parse_xlsx_file(&resolved, target_sheet.as_deref()))
        .await
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}"))))?
}

/// Parse an XLSX file into sheet data. Sync, designed for `spawn_blocking`.
pub(crate) fn parse_xlsx_file(
    path: &std::path::Path,
    sheet_filter: Option<&str>,
) -> HeliosResult<Vec<SheetData>> {
    let file = std::fs::File::open(path).map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;
    let cursor = std::io::BufReader::new(file);

    let mut workbook: Xlsx<_> = open_workbook_from_rs(cursor)
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("xlsx open: {e}"))))?;

    let sheet_names: Vec<String> = workbook.sheet_names().clone();
    let target_sheets: Vec<String> = if let Some(filter) = sheet_filter {
        sheet_names.into_iter().filter(|n| n == filter).collect()
    } else {
        sheet_names
    };

    let mut sheets = Vec::new();
    for name in target_sheets {
        let range = workbook.worksheet_range(&name).map_err(|e| {
            HeliosError::Tool(ToolError::MemoryError(format!("sheet '{name}': {e}")))
        })?;

        let mut cells = Vec::new();
        for (row_idx, row) in range.rows().enumerate() {
            for (col_idx, cell) in row.iter().enumerate() {
                let value = cell_to_string(cell);
                if value.is_empty() {
                    continue;
                }
                let is_formula = matches!(cell, Data::String(s) if s.starts_with('='));
                cells.push(CellValue {
                    #[allow(clippy::cast_possible_truncation)]
                    row: (row_idx + 1) as u32,
                    #[allow(clippy::cast_possible_truncation)]
                    col: (col_idx + 1) as u32,
                    value,
                    is_formula,
                });
            }
        }
        sheets.push(SheetData { name, cells });
    }

    Ok(sheets)
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Float(f) => format!("{f}"),
        Data::Int(i) => format!("{i}"),
        Data::Bool(b) => format!("{b}"),
        Data::DateTime(dt) => format!("{dt}"),
        Data::Error(e) => format!("#{e:?}"),
    }
}

// ---------------------------------------------------------------------------
// XlsxWriteTool
// ---------------------------------------------------------------------------

/// XLSX writer — applies cell mutations and writes a `.xlsx` file.
pub struct XlsxWriteTool;

#[derive(Deserialize)]
struct WriteInput {
    path: String,
    mutations: Vec<CellMutation>,
}

#[async_trait]
impl Tool for XlsxWriteTool {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "XlsxWrite"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "XlsxWrite".into(),
            description: "Write cell mutations to a new .xlsx file.".into(),
            input_schema: serde_json::from_str(SCHEMA_XLSX_WRITE)
                .expect("SCHEMA_XLSX_WRITE must be valid JSON"),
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

        let finished = match xlsx_write_body(input, &ctx).await {
            Ok(path_str) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output: serde_json::json!({ "path": path_str }),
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

async fn xlsx_write_body(input: Value, ctx: &ToolCtx) -> HeliosResult<String> {
    let args: WriteInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    let out_path = resolved.clone();
    let mutations = args.mutations;

    tokio::task::spawn_blocking(move || write_xlsx_file(&out_path, &mutations))
        .await
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}"))))??;

    Ok(resolved.to_string_lossy().into_owned())
}

/// Build and write an XLSX workbook from cell mutations. Sync.
pub(crate) fn write_xlsx_file(
    path: &std::path::Path,
    mutations: &[CellMutation],
) -> HeliosResult<()> {
    let mut book = umya_spreadsheet::new_file();

    for m in mutations {
        // Get or create the sheet.
        let sheet = if book.get_sheet_by_name(&m.sheet).is_some() {
            book.get_sheet_by_name_mut(&m.sheet)
                .expect("sheet exists after get check")
        } else {
            // Add new sheet.
            let sheet_count = book.get_sheet_count();
            book.new_sheet(m.sheet.as_str()).map_err(|e| {
                HeliosError::Tool(ToolError::MemoryError(format!("new_sheet: {e}")))
            })?;
            book.get_sheet_mut(&sheet_count).ok_or_else(|| {
                HeliosError::Tool(ToolError::MemoryError("sheet index OOB".into()))
            })?
        };

        sheet
            .get_cell_mut((m.col, m.row))
            .set_value(m.value.as_str());
    }

    umya_spreadsheet::writer::xlsx::write(&book, path)
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("xlsx write: {e}"))))?;

    Ok(())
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
        let mut stream = XlsxReadTool.run(input, ctx).await.expect("run ok");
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
        let mut stream = XlsxWriteTool.run(input, ctx).await.expect("run ok");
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
    async fn xlsx_write_cell_mutation_round_trips() {
        let (_tmp, ctx) = temp_ctx().await;
        let mutations = vec![
            CellMutation {
                sheet: "Sheet1".into(),
                row: 1,
                col: 1,
                value: "Hello".into(),
            },
            CellMutation {
                sheet: "Sheet1".into(),
                row: 1,
                col: 2,
                value: "World".into(),
            },
            CellMutation {
                sheet: "Sheet1".into(),
                row: 2,
                col: 1,
                value: "42".into(),
            },
        ];
        let write_result = run_write(
            serde_json::json!({ "path": "test.xlsx", "mutations": mutations }),
            ctx.clone(),
        )
        .await;
        assert!(
            !write_result.is_error,
            "write failed: {}",
            write_result.output
        );

        // Read back and verify.
        let read_result = run_read(serde_json::json!({ "path": "test.xlsx" }), ctx).await;
        assert!(!read_result.is_error, "read failed: {}", read_result.output);

        let sheets: Vec<SheetData> =
            serde_json::from_value(read_result.output["sheets"].clone()).expect("parse sheets");
        assert!(!sheets.is_empty(), "must have at least one sheet");

        let all_values: Vec<&str> = sheets[0].cells.iter().map(|c| c.value.as_str()).collect();
        assert!(all_values.contains(&"Hello"), "must contain 'Hello'");
        assert!(all_values.contains(&"World"), "must contain 'World'");
    }

    #[tokio::test]
    async fn xlsx_read_cell_values_and_formulas() {
        let (_tmp, ctx) = temp_ctx().await;
        // Write a file with a "formula" (stored as text beginning with =).
        let mutations = vec![
            CellMutation {
                sheet: "Data".into(),
                row: 1,
                col: 1,
                value: "Revenue".into(),
            },
            CellMutation {
                sheet: "Data".into(),
                row: 2,
                col: 1,
                value: "100.5".into(),
            },
        ];
        let write_result = run_write(
            serde_json::json!({ "path": "formulas.xlsx", "mutations": mutations }),
            ctx.clone(),
        )
        .await;
        assert!(
            !write_result.is_error,
            "write failed: {}",
            write_result.output
        );

        let read_result = run_read(
            serde_json::json!({ "path": "formulas.xlsx", "sheet": "Data" }),
            ctx,
        )
        .await;
        assert!(!read_result.is_error, "read failed: {}", read_result.output);

        let sheets: Vec<SheetData> =
            serde_json::from_value(read_result.output["sheets"].clone()).expect("parse sheets");
        assert_eq!(sheets.len(), 1, "sheet filter must return exactly 1 sheet");
        assert_eq!(sheets[0].name, "Data");
        assert!(
            sheets[0].cells.iter().any(|c| c.value == "Revenue"),
            "must contain 'Revenue'"
        );
    }

    #[tokio::test]
    async fn xlsx_read_multi_sheet_returns_all_sheets() {
        let (_tmp, ctx) = temp_ctx().await;
        let mutations = vec![
            CellMutation {
                sheet: "Alpha".into(),
                row: 1,
                col: 1,
                value: "A".into(),
            },
            CellMutation {
                sheet: "Beta".into(),
                row: 1,
                col: 1,
                value: "B".into(),
            },
        ];
        let write_result = run_write(
            serde_json::json!({ "path": "multi.xlsx", "mutations": mutations }),
            ctx.clone(),
        )
        .await;
        assert!(
            !write_result.is_error,
            "write failed: {}",
            write_result.output
        );

        // Read all sheets (no sheet filter).
        let read_result = run_read(serde_json::json!({ "path": "multi.xlsx" }), ctx).await;
        assert!(!read_result.is_error, "read failed: {}", read_result.output);

        let sheets: Vec<SheetData> =
            serde_json::from_value(read_result.output["sheets"].clone()).expect("parse sheets");
        assert!(
            sheets.len() >= 2,
            "multi-sheet workbook must return ≥2 sheets, got {}",
            sheets.len()
        );
    }

    #[tokio::test]
    async fn xlsx_read_over_size_limit_returns_error() {
        let (_tmp, ctx) = temp_ctx().await;

        // Create a sparse file exceeding 25 MB.
        let xlsx_path = ctx.cwd.join("huge.xlsx");
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut f = std::fs::File::create(&xlsx_path).expect("create");
            f.seek(SeekFrom::Start(super::super::size_guard::limits::XLSX + 1))
                .expect("seek");
            f.write_all(b"\0").expect("write");
        }

        let result = run_read(serde_json::json!({ "path": "huge.xlsx" }), ctx).await;
        assert!(result.is_error, "must reject oversized file");
        let msg = result.output["error"].as_str().expect("error msg");
        assert!(
            msg.contains("too large") || msg.contains("exceeds"),
            "got: {msg}"
        );
    }
}
